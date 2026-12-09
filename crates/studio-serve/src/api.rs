//! 命令面：Web 端与任何 HTTP 客户端够得着的同一套能力。
//!
//! 桌面端走 Tauri IPC，这一面走 JSON over HTTP——底下的编排是同一个
//! [`studio_pipeline`]，同库同哈希，两面读到的永远是同一份结果。锁的时机
//! 与桌面端同一套相位：prepare/读/写在锁内，计算在锁外（计算跑在 axum
//! 的 worker 线程上，单用户本地服务不需要把这点也藏起来）。
//!
//! 既有四条 sidecar 路由（/healthz /reference /metrics /diff-report）不在这
//! 里也不因它而变——那是 LangFixer 调用的测量面，与命令面互不相干。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{Multipart, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use uuid::Uuid;

use studio_pipeline::{self, execute_ai_tasks, get_ai_analysis, persist_ai_results, prepare_ai};

/// 一个 API 实例的全部状态：真库的一个连接。锁只在 prepare/读/写的短段
/// 里持有——计算相位拿着 `Prepared` 里搬出来的数据跑，连接空闲。
///
/// 锁是 `Arc<Mutex<Connection>>`：桌面端把同一把锁交给这个状态，于是
/// 命令与 API 两个面共用一把锁、同一个连接——不存在两把锁护着
/// 一个 Connection 的假安全。
pub struct ApiState {
    pub conn: Arc<Mutex<duckdb::Connection>>,
    pub db_path: PathBuf,
}

pub type ApiResult<T> = Result<Json<T>, ApiError>;

/// 一律 400 带原话：单人本地服务，用户要的是「哪一步、为什么」，
/// 不是状态码分类学。锁失败（中毒）也是同一句话——单人服务里它
/// 不该发生，发生了也不值得换个状态码。
pub struct ApiError(String);

impl From<String> for ApiError {
    fn from(s: String) -> Self {
        ApiError(s)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(json!({ "error": self.0 }))).into_response()
    }
}

fn with<T>(
    state: &ApiState,
    f: impl FnOnce(&duckdb::Connection) -> Result<T, String>,
) -> Result<T, ApiError> {
    let guard = state
        .conn
        .lock()
        .map_err(|_| ApiError("数据库锁中毒".into()))?;
    f(&guard).map_err(ApiError)
}

fn parse_pid(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|e| ApiError(format!("项目 id 不合法：{e}")))
}

/// The API surface, mounted onto the sidecar router by main.
pub fn routes() -> Router<Arc<ApiState>> {
    Router::new()
        .route("/api/projects", get(list_projects).post(import_project))
        // 删除住在自己的路径上——S5 把它挂在 /api/projects 而处理器
        // 要 Path(id)，Web 面的删除其实从未通过；路由表里每一条都该
        // 有集成断言看着，今天这条 404 就是欠账的利息。
        .route("/api/projects/{id}", delete(delete_project))
        .route("/api/projects/{id}/analysis", get(project_analysis))
        .route("/api/projects/{id}/ai", get(project_ai))
        .route("/api/projects/{id}/ai/run", post(run_ai))
        .route("/api/projects/{id}/report", get(project_report))
        .route("/api/render", post(render))
        .route("/api/compare", post(compare_report))
        .route("/api/llm/config", get(llm_config).post(set_llm_config))
}

// ---------- projects ----------

async fn list_projects(State(state): State<Arc<ApiState>>) -> ApiResult<Value> {
    let list = with(&state, |conn| studio_storage::list(conn).map_err(|e| e.to_string()))?;
    Ok(Json(json!(list.iter().map(|p| json!({
        "project_id": p.project_id.to_string(),
        "name": p.name,
        "genre": p.genre,
        "word_count": p.word_count,
        "chapter_count": p.chapter_count,
        "created_at": p.created_at.to_rfc3339(),
        "updated_at": p.updated_at.to_rfc3339(),
    })).collect::<Vec<_>>())))
}

/// 浏览器里的导入：multipart 的文件字节 + 可选项目名，解析与落库走
/// `studio_pipeline::import_text_file`——与桌面 `import_text_file` 同一套
/// 解析，同一份字节进来，分析逐字节一致。解析放 spawn_blocking：
/// 72 万字的稿子切块要几秒，工作线程不该被它占着。
///
/// 进度事件没有 HTTP 桥（Web 面轮询是 R5 的事）——上传态由前端自己的
/// 请求状态表达，这里只回成败与原话。
async fn import_project(
    State(state): State<Arc<ApiState>>,
    mut multipart: Multipart,
) -> ApiResult<Value> {
    let mut file_name: Option<String> = None;
    let mut bytes: Option<Vec<u8>> = None;
    let mut project_name: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError(format!("multipart 解析失败：{e}")))?
    {
        match field.name().unwrap_or("") {
            "file" => {
                file_name = field.file_name().map(String::from);
                bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|e| ApiError(format!("读文件字段失败：{e}")))?
                        .to_vec(),
                );
            }
            "name" => {
                project_name = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| ApiError(format!("读项目名字段失败：{e}")))?
                        .to_string(),
                );
            }
            _ => {}
        }
    }

    let file_name = file_name.filter(|n| !n.is_empty()).ok_or_else(|| {
        ApiError("multipart 里没有 file 字段（或字段没有文件名）".into())
    })?;
    let bytes = bytes.ok_or_else(|| ApiError("multipart 里没有 file 字段".into()))?;
    let project_name = project_name.filter(|n| !n.is_empty());

    let conn = Arc::clone(&state.conn);
    let (project_id, name) = tokio::task::spawn_blocking(move || {
        let mut guard = conn.lock().unwrap_or_else(|e| e.into_inner());
        studio_pipeline::import_text_file(&mut guard, &file_name, &bytes, project_name.as_deref())
            .map(|p| (p.project_id.to_string(), p.name))
            .map_err(ApiError)
    })
    .await
    .map_err(|e| ApiError(format!("导入任务失败：{e}")))??;

    Ok(Json(json!({
        "project_id": project_id,
        "name": name,
    })))
}

/// 与桌面端 `delete_project` 同一句话：删的是项目行，文档行跟着外键走。
/// 桌面端删前弹确认框；Web 面的确认在按钮上，不在这里。
async fn delete_project(
    State(state): State<Arc<ApiState>>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let pid = parse_pid(&id)?;
    with(&state, |conn| studio_storage::delete(conn, pid).map_err(|e| e.to_string()))?;
    Ok(Json(json!({ "deleted": id })))
}

// ---------- analysis ----------

/// 与桌面 `analyze_project` 同一套相位：prepare（锁内）→ compute（锁外）→
/// persist（锁内，写失败只警告不丢结果）。`?force=true` 对应「重新分析」。
async fn project_analysis(
    State(state): State<Arc<ApiState>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let pid = parse_pid(&id)?;
    let force = query.get("force").map(|v| v == "true").unwrap_or(false);
    let prepared = with(&state, |conn| {
        studio_pipeline::prepare_analysis(conn, pid, force)
    })?;
    let analysis = match prepared.cached {
        Some(cached) => cached,
        None => {
            let analysis = studio_pipeline::compute_analysis(&prepared)?;
            with(&state, |conn| {
                if let Err(e) = studio_pipeline::persist_analysis(
                    conn,
                    pid,
                    &prepared.input_hash,
                    &analysis,
                ) {
                    eprintln!("分析结果写入缓存失败（本次结果仍已返回）: {e}");
                }
                Ok(())
            })?;
            analysis
        }
    };
    Ok(Json(
        serde_json::to_value(&analysis).map_err(|e| ApiError(e.to_string()))?,
    ))
}

// ---------- AI ----------

async fn project_ai(
    State(state): State<Arc<ApiState>>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let pid = parse_pid(&id)?;
    let bundle = with(&state, |conn| get_ai_analysis(conn, pid))?;
    Ok(Json(
        serde_json::to_value(&bundle).map_err(|e| ApiError(e.to_string()))?,
    ))
}

/// 与桌面 `run_ai_analysis` 同一套相位；进度回调在 HTTP 面是 no-op——
/// 流式进度（SSE）等 Web 面验收后另议，命令面先立住。
async fn run_ai(
    State(state): State<Arc<ApiState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let pid = parse_pid(&id)?;
    let force = body.get("force").and_then(Value::as_bool).unwrap_or(false);
    let tier = body
        .get("tier")
        .and_then(Value::as_str)
        .unwrap_or("quick")
        .to_string();
    let prepared = with(&state, |conn| prepare_ai(conn, pid, force, &tier))?;
    let results = execute_ai_tasks(&prepared, |_task, _dimension, _status| {}).await?;
    with(&state, |conn| {
        persist_ai_results(conn, pid, &prepared.input_hash, &results)
    })?;
    let bundle = pipeline_bundle(results)?;
    Ok(Json(
        serde_json::to_value(&bundle).map_err(|e| ApiError(e.to_string()))?,
    ))
}

fn pipeline_bundle(
    results: Vec<(&'static str, studio_pipeline::AiTask)>,
) -> Result<studio_pipeline::AiAnalysis, ApiError> {
    studio_pipeline::bundle_from(
        results
            .into_iter()
            .map(|(dimension, task)| (dimension, Some(task)))
            .collect(),
    )
    .map_err(ApiError)
}

// ---------- report ----------

/// 与桌面 `report_generate` 同一份渲染：`render_project_report` 在
/// pipeline 里，导出逐字节同源。这一面同样把报告存进 reports 表——
/// 同库同哈希，桌面端打开历史报告看到的就是这份。
async fn project_report(
    State(state): State<Arc<ApiState>>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let pid = parse_pid(&id)?;
    let (report_id, title, created_at, markdown) = with(&state, |conn| {
        let prepared = studio_pipeline::prepare_analysis(conn, pid, false)?;
        let analysis = match prepared.cached {
            Some(cached) => cached,
            None => {
                let analysis = studio_pipeline::compute_analysis(&prepared)?;
                if let Err(e) = studio_pipeline::persist_analysis(
                    conn,
                    pid,
                    &prepared.input_hash,
                    &analysis,
                ) {
                    eprintln!("分析结果写入缓存失败（本次结果仍已返回）: {e}");
                }
                analysis
            }
        };
        let (title, created_at, markdown) =
            studio_pipeline::report::render_project_report(
                &analysis,
                &studio_pipeline::cached_ai_bundle(conn, pid)?,
            );
        let report_id = Uuid::new_v4();
        studio_storage::save_report(
            conn,
            &studio_storage::StoredReport {
                report_id,
                project_id: pid,
                title: Some(title.clone()),
                markdown: markdown.clone(),
                exported_path: None,
                created_at,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok((report_id.to_string(), title, created_at.to_rfc3339(), markdown))
    })?;
    Ok(Json(json!({
        "report_id": report_id,
        "project_id": id,
        "title": title,
        "created_at": created_at,
        "markdown": markdown,
        "exported_path": null,
    })))
}

// ---------- render ----------

/// 把现成的 Markdown 渲染成打印产物——单项目报告的 PDF/HTML 与对比
/// 报告的同一套排版，Web 面的保存靠它：浏览器里没有 typst 文件系统，
/// 渲染发生在服务端，字节走 Content-Disposition 下载。md 不经这里：
/// 前端直接 Blob 下载，省一次往返。
async fn render(Json(body): Json<Value>) -> Response {
    let Some(markdown) = body.get("markdown").and_then(Value::as_str) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "markdown 缺失" }))).into_response();
    };
    let format = body.get("format").and_then(Value::as_str).unwrap_or("pdf");
    match format {
        "pdf" => match studio_report::render_pdf(markdown) {
            Ok(bytes) => (
                [(axum::http::header::CONTENT_TYPE, "application/pdf")],
                bytes,
            )
                .into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
        },
        "html" => (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            studio_report::render_html(markdown),
        )
            .into_response(),
        other => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("未知渲染格式: {other}（可用：pdf / html）") })),
        )
            .into_response(),
    }
}

// ---------- compare ----------

/// 与桌面对比页同一口径：对比绝不出网（只读缓存里的 AI 描述），分析不
/// 出的项目点名进文件而不是悄悄掉书；少于两份可用分析就是错误。
async fn compare_report(
    State(state): State<Arc<ApiState>>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let ids: Vec<String> = body
        .get("project_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .ok_or_else(|| ApiError("project_ids 缺失或不是字符串数组".into()))?;
    if ids.len() < 2 {
        return Err(ApiError("至少需要两个项目".into()));
    }

    let mut analyses: Vec<studio_pipeline::ProjectAnalysis> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut bundles = Vec::new();
    for id in &ids {
        let pid = match parse_pid(id) {
            Ok(pid) => pid,
            Err(e) => {
                failed.push(format!("{id}：{}", &e.0));
                continue;
            }
        };
        let result = with(&state, |conn| {
            let prepared = studio_pipeline::prepare_analysis(conn, pid, false)?;
            let analysis = match prepared.cached {
                Some(cached) => cached,
                None => studio_pipeline::compute_analysis(&prepared)?,
            };
            Ok((analysis, studio_pipeline::cached_ai_bundle(conn, pid)?))
        });
        match result {
            Ok((analysis, bundle)) => {
                analyses.push(analysis);
                bundles.push(bundle);
            }
            Err(e) => failed.push(format!("{id}：{}", e.0)),
        }
    }
    if analyses.len() < 2 {
        return Err(ApiError("至少需要两个项目分析成功才能生成对比报告".into()));
    }

    let mut projects: Vec<_> = analyses
        .iter()
        .map(studio_pipeline::report::compare_entry)
        .collect();
    for (project, bundle) in projects.iter_mut().zip(bundles) {
        project.voice_ai = studio_pipeline::report::ok_description(bundle.voice_ai);
        project.arc_ai = studio_pipeline::report::ok_description(bundle.arc_ai);
        project.theme_ai = studio_pipeline::report::ok_description(bundle.theme_ai);
        project.char_ai = studio_pipeline::report::ok_description(bundle.char_ai);
        project.conflict_ai = studio_pipeline::report::ok_description(bundle.conflict_ai);
        project.plotline_ai = studio_pipeline::report::ok_description(bundle.plotline_ai);
        project.advice_ai = studio_pipeline::report::ok_description(bundle.advice_ai);
        project.concerns_ai = studio_pipeline::report::ok_description(bundle.concerns_ai);
    }
    let generated_at = chrono::Utc::now();
    let markdown = studio_report::render_compare_markdown(&studio_report::CompareInput {
        generated_at,
        projects,
        failed,
    });
    Ok(Json(json!({
        "title": format!("多项目对比报告 {}", generated_at.format("%Y-%m-%d")),
        "markdown": markdown,
    })))
}

// ---------- settings ----------

async fn llm_config(State(state): State<Arc<ApiState>>) -> ApiResult<Value> {
    let view = with(&state, |conn| Ok(studio_llm::config_view(conn)))?;
    Ok(Json(
        serde_json::to_value(&view).map_err(|e| ApiError(e.to_string()))?,
    ))
}

async fn set_llm_config(
    State(state): State<Arc<ApiState>>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let endpoint = body
        .get("endpoint")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError("endpoint 缺失".into()))?;
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError("model 缺失".into()))?;
    let api_key = body.get("api_key").and_then(Value::as_str);
    with(&state, |conn| {
        studio_llm::save_config(conn, endpoint, model, api_key)
    })?;
    let view = with(&state, |conn| Ok(studio_llm::config_view(conn)))?;
    Ok(Json(
        serde_json::to_value(&view).map_err(|e| ApiError(e.to_string()))?,
    ))
}

// ---------- startup ----------

/// 数据库位置这句话住在 studio-storage（三面同一个答案）；
/// 这里只是给它一个 API 面的出口。
pub fn resolve_db_path() -> PathBuf {
    studio_storage::default_db_path()
}

/// Open the database for the API face: migrations, then a ready state.
pub fn open_state() -> Result<Arc<ApiState>, String> {
    let db_path = studio_storage::default_db_path();
    let conn = studio_storage::open_default()?;
    Ok(Arc::new(ApiState {
        conn: Arc::new(Mutex::new(conn)),
        db_path,
    }))
}