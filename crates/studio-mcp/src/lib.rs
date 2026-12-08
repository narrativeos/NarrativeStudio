//! studio-mcp：把 NarrativeStudio 的分析/缓存/报告/对比面交给 agent 用。
//!
//! 同一套 pipeline、同一把锁、同一份缓存语义——六个工具只读与分析，
//! 保存导出留给桌面与 Web 面（agent 拿到的是描述与数字，不是文件）。
//! 传输走 stdio：MCP 客户端拉起子进程的标准形态。
//!
//! 工具清单：
//! - `list_projects`      库里有谁（只读）
//! - `analyze_project`    统计+清单分析（缓存感知，force 重写）
//! - `get_ai_analysis`    只读缓存里的 AI 描述（绝不为它出网）
//! - `run_ai_analysis`    生成 AI 描述（quick 三任务 / deep 八任务）
//! - `report_markdown`    单项目报告（与桌面导出逐字节同源，存进同一张表）
//! - `compare_report`     多项目对比（绝不出网，掉书点名不悄悄掉）

use std::sync::{Arc, Mutex};

use duckdb::Connection;
use rmcp::schemars::JsonSchema;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{model::ErrorData, tool, tool_router};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

/// 与桌面/Web 面共用同一把锁、同一个连接的服务器面。
///
/// 锁在这里的用法与其他两面一致：prepare（锁内）→ compute/execute（锁外）→
/// persist（锁内）。计算再久也不占着 DuckDB 的写锁。
#[derive(Clone)]
pub struct StudioTools {
    pub state: Arc<Mutex<Connection>>,
}

impl StudioTools {
    pub fn new(state: Arc<Mutex<Connection>>) -> Self {
        Self { state }
    }
}

/// 工具返回统一走 JSON 文本——rmcp 3 的 IntoContents 只认 String，
/// 结构化返回值在这里手动序列化；agent 拿到的仍是可解析的 JSON。
type ToolResult = Result<String, ErrorData>;

fn ok_json<T: serde::Serialize>(value: &T) -> ToolResult {
    serde_json::to_string(value).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

/// 锁中毒不等于数据库坏了——恢复而非 panic：agent 面不该因为别人 panic 就哑掉。
fn with<T>(
    state: &Arc<Mutex<Connection>>,
    f: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, ErrorData> {
    let mut conn = state.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut conn).map_err(|e| ErrorData::internal_error(e, None))
}

fn bad(message: impl Into<String>) -> ErrorData {
    ErrorData::invalid_params(message.into(), None)
}

fn parse_pid(raw: &str) -> Result<Uuid, ErrorData> {
    Uuid::parse_str(raw)
        .map_err(|e| ErrorData::invalid_params(format!("project_id 不是 UUID（{raw}）：{e}"), None))
}

/// 分析相位：prepare（锁内）→ 缓存命中即返 → compute（锁外）→ persist（锁内，
/// 写失败只警告不丢结果）。与 `studio_serve::api::project_analysis` 同一套。
fn analysis_phases(
    state: &Arc<Mutex<Connection>>,
    pid: Uuid,
    force: bool,
) -> Result<studio_pipeline::ProjectAnalysis, ErrorData> {
    let prepared = with(state, |conn| studio_pipeline::prepare_analysis(conn, pid, force))?;
    if let Some(cached) = prepared.cached {
        return Ok(cached);
    }
    let analysis = studio_pipeline::compute_analysis(&prepared)
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    with(state, |conn| {
        if let Err(e) =
            studio_pipeline::persist_analysis(conn, pid, &prepared.input_hash, &analysis)
        {
            eprintln!("分析结果写入缓存失败（本次结果仍已返回）: {e}");
        }
        Ok(())
    })?;
    Ok(analysis)
}

// ---------- 参数 ----------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProjectArg {
    /// 项目 UUID
    pub project_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AnalyzeArg {
    /// 项目 UUID
    pub project_id: String,
    /// 忽略缓存强制重算（默认 false，缓存感知）
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RunAiArg {
    /// 项目 UUID
    pub project_id: String,
    /// 档位："quick"（三任务）或 "deep"（八任务全量）
    #[serde(default)]
    pub tier: Option<String>,
    /// 忽略缓存强制重写（默认 false）
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CompareArg {
    /// 参与对比的项目 UUID 列表（至少两个）
    pub project_ids: Vec<String>,
}

/// 六个工具一个路由。`server_handler` 让宏顺带生成
/// `impl ServerHandler`（get_info 从包名版本来），不用手写握手。
#[tool_router(server_handler)]
impl StudioTools {
    /// 列出库中全部项目：UUID、名称、类型、字数、章节数、时间戳。
    #[tool(annotations(read_only_hint = true))]
    pub async fn list_projects(&self) -> ToolResult {
        let list = with(&self.state, |conn| studio_storage::list(conn).map_err(|e| e.to_string()))?;
        let projects = list
            .iter()
            .map(|p| json!({
                "project_id": p.project_id.to_string(),
                "name": p.name,
                "genre": p.genre,
                "word_count": p.word_count,
                "chapter_count": p.chapter_count,
                "created_at": p.created_at.to_rfc3339(),
                "updated_at": p.updated_at.to_rfc3339(),
            }))
            .collect::<Vec<_>>();
        ok_json(&projects)
    }

    /// 对一个项目做统计与清单分析（可读性、节奏、实体、情节线等八个维度）。
    /// 缓存感知：分析过就直接读缓存；force=true 强制重算。
    #[tool]
    pub async fn analyze_project(&self, Parameters(args): Parameters<AnalyzeArg>) -> ToolResult {
        let pid = parse_pid(&args.project_id)?;
        let analysis = analysis_phases(&self.state, pid, args.force)?;
        ok_json(&analysis)
    }

    /// 读一个项目的 AI 描述缓存（八维：文风/弧线/主题/人物/冲突/情节线/建议/关切）。
    /// 只读缓存，绝不为它出网——没生成就报「未生成」。
    #[tool(annotations(read_only_hint = true))]
    pub async fn get_ai_analysis(&self, Parameters(args): Parameters<ProjectArg>) -> ToolResult {
        let pid = parse_pid(&args.project_id)?;
        let bundle = with(&self.state, |conn| {
            studio_pipeline::cached_ai_bundle(conn, pid).map_err(|e| e.to_string())
        })?;
        ok_json(&bundle)
    }

    /// 生成 AI 描述：quick 档三个任务（文风/建议/关切），deep 档八个任务全量。
    /// 需要设置页配好端点（llm.endpoint / llm.model / llm.api_key）。
    /// 八维描述是 AI 的描述而非测量——不进评分、不进清单。
    #[tool]
    pub async fn run_ai_analysis(&self, Parameters(args): Parameters<RunAiArg>) -> ToolResult {
        let pid = parse_pid(&args.project_id)?;
        let tier = args.tier.unwrap_or_else(|| "quick".to_string());
        if tier != "quick" && tier != "deep" {
            return Err(bad(format!("未知档位: {tier}（可用：quick / deep）")));
        }
        let prepared = with(&self.state, |conn| {
            studio_pipeline::prepare_ai(conn, pid, args.force, &tier).map_err(|e| e.to_string())
        })?;
        let results = studio_pipeline::execute_ai_tasks(&prepared, |_task, _dimension, _status| {})
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        with(&self.state, |conn| {
            studio_pipeline::persist_ai_results(conn, pid, &prepared.input_hash, &results)
                .map_err(|e| e.to_string())
        })?;
        let bundle = studio_pipeline::bundle_from(
            results
                .into_iter()
                .map(|(dimension, task)| (dimension, Some(task)))
                .collect(),
        )
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        ok_json(&bundle)
    }

    /// 生成单项目叙事分析报告（Markdown，与桌面端导出逐字节同源）。
    /// 报告存进同一张 reports 表——桌面端历史报告里看到的就是这份。
    /// 前提是统计分析与 AI 描述已生成（AI 缺失时该节标「未生成」）。
    #[tool]
    pub async fn report_markdown(&self, Parameters(args): Parameters<ProjectArg>) -> ToolResult {
        let pid = parse_pid(&args.project_id)?;
        let (report_id, title, created_at, markdown) = with(&self.state, |conn| {
            // 闭包已经握着锁——相位走不收锁的 analysis_phases_in，不再重入。
            let analysis = analysis_phases_in(conn, pid, false).map_err(|e| e.to_string())?;
            let (title, created_at, markdown) = studio_pipeline::report::render_project_report(
                &analysis,
                &studio_pipeline::cached_ai_bundle(conn, pid).map_err(|e| e.to_string())?,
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
        ok_json(&json!({
            "report_id": report_id,
            "project_id": args.project_id,
            "title": title,
            "created_at": created_at,
            "markdown": markdown,
        }))
    }

    /// 生成多项目对比报告（Markdown）。对比绝不出网：AI 描述只读缓存，
    /// 没生成的维度标「未生成」，分析不出的项目点名进文件而不是悄悄掉书。
    #[tool]
    pub async fn compare_report(&self, Parameters(args): Parameters<CompareArg>) -> ToolResult {
        if args.project_ids.len() < 2 {
            return Err(bad("至少需要两个项目"));
        }
        let mut analyses: Vec<studio_pipeline::ProjectAnalysis> = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        let mut bundles = Vec::new();
        for id in &args.project_ids {
            let pid = match parse_pid(id) {
                Ok(pid) => pid,
                Err(e) => {
                    failed.push(format!("{id}：{}", e.message));
                    continue;
                }
            };
            let result = with(&self.state, |conn| {
                let analysis = analysis_phases_in(conn, pid, false).map_err(|e| e.to_string())?;
                Ok((
                    analysis,
                    studio_pipeline::cached_ai_bundle(conn, pid).map_err(|e| e.to_string())?,
                ))
            });
            match result {
                Ok((analysis, bundle)) => {
                    analyses.push(analysis);
                    bundles.push(bundle);
                }
                Err(e) => failed.push(format!("{id}：{}", e.message)),
            }
        }
        if analyses.len() < 2 {
            return Err(bad("至少需要两个项目分析成功才能生成对比报告"));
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
        ok_json(&json!({
            "title": format!("多项目对比报告 {}", generated_at.format("%Y-%m-%d")),
            "markdown": markdown,
        }))
    }
}

/// `report_markdown` 在锁的闭包里还要走一次分析相位——那里面已经有
/// `&mut Connection`，不能再过 `with()`。这个闭包版本不收锁。
fn analysis_phases_in(
    conn: &mut Connection,
    pid: Uuid,
    force: bool,
) -> Result<studio_pipeline::ProjectAnalysis, ErrorData> {
    let prepared = studio_pipeline::prepare_analysis(conn, pid, force)
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    if let Some(cached) = prepared.cached {
        return Ok(cached);
    }
    let analysis = studio_pipeline::compute_analysis(&prepared)
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    if let Err(e) = studio_pipeline::persist_analysis(conn, pid, &prepared.input_hash, &analysis) {
        eprintln!("分析结果写入缓存失败（本次结果仍已返回）: {e}");
    }
    Ok(analysis)
}