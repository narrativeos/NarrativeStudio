//! 命令面的集成测试：真库、真迁移、真种子文档，逐条路由打过去。
//!
//! 不起端口：`Router::oneshot`（tower 的 ServiceExt）直接喂 axum 请求。
//! AI 出网路由（/ai/run）只验形状与缓存路径——真端点的八任务验收在
//! studio-app 的 `test_deep_tier_end_to_end` 里，那才是花钱的地方。

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

use studio_serve::api::{self, ApiState};

fn seeded_state() -> (Arc<ApiState>, String) {
    let db_path = std::env::temp_dir().join(format!("studio-api-test-{}.duckdb", Uuid::new_v4()));
    let conn = duckdb::Connection::open(&db_path).expect("open temp db");
    studio_storage::run_migrations(&conn).expect("migrations");
    let project = studio_core::project::Project::new("API 测试项目");
    let project = studio_storage::create(&conn, &project).expect("create project");
    let text = "从前有座山，山里有座庙。庙里老和尚讲故事：从前有座山……\n\n".repeat(50);
    let doc = studio_import::parse_txt("测试稿", &text).expect("parse txt");
    studio_storage::save_document(&conn, project.project_id, &doc, None).expect("save document");
    let state = Arc::new(ApiState {
        conn: Arc::new(Mutex::new(conn)),
        db_path,
    });
    let pid = project.project_id.to_string();
    (state, pid)
}

async fn get_json(state: &Arc<ApiState>, uri: &str) -> (StatusCode, Value) {
    let response = api::routes()
        .clone()
        .with_state(Arc::clone(state))
        .oneshot(Request::get(uri).body(Body::empty()).expect("request"))
        .await
        .expect("oneshot");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("body");
    (status, serde_json::from_slice(&bytes).expect("json"))
}

#[tokio::test]
async fn the_command_face_answers_over_http() {
    let (state, pid) = seeded_state();

    // 项目列表：种子项目在场，字段是 Web 端要的清单。
    let (status, body) = get_json(&state, "/api/projects").await;
    assert_eq!(status, StatusCode::OK);
    let projects = body.as_array().expect("array");
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["name"].as_str(), Some("API 测试项目"));

    // 分析：首访现算并落缓存，八维数字在场。
    let (status, body) = get_json(&state, &format!("/api/projects/{pid}/analysis")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("t0").is_some(), "分析缺 T0：{}", body);
    // 二访命中缓存：cached 为 true，与桌面端同一缓存语义。
    let (_, body2) = get_json(&state, &format!("/api/projects/{pid}/analysis")).await;
    assert_eq!(body2["cached"].as_bool(), Some(true));

    // AI 缓存读：没跑过就是八字段全空——「未生成」，不是 404。
    let (status, body) = get_json(&state, &format!("/api/projects/{pid}/ai")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["voice_ai"].is_null());

    // 设置读写：key 打码（view 里只有 has_api_key），模型原样可读。
    // 写在 ai/run 之前：prepare_ai 先要配置，没配置的机器该带原话报错。
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post("/api/llm/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"endpoint": "http://127.0.0.1:9/v1/chat/completions", "model": "m1", "api_key": "sk-test"}).to_string(),
                ))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::OK);
    let (status, body) = get_json(&state, "/api/llm/config").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["model"].as_str(), Some("m1"));
    assert_eq!(body["has_api_key"].as_bool(), Some(true));
    assert!(body.get("api_key").is_none(), "key 不进视图");

    // AI 执行（quick）：路由与缓存路径通。短文档可能走「读不到就不猜」
    // 的门 skipped，也可能碰真端点（上面配的是假端点，连接拒绝落在
    // 自己维度的 error）——哪种都不该炸路由。
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post(&format!("/api/projects/{pid}/ai/run"))
                .header("content-type", "application/json")
                .body(Body::from(json!({"tier": "quick"}).to_string()))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("body");
    let ai: Value = serde_json::from_slice(&bytes).expect("json");
    let voice_status = ai["voice_ai"]["status"].as_str().expect("status");
    assert!(
        ["skipped", "ok", "error"].contains(&voice_status),
        "文风任务的裁决应在三态之内：{voice_status}"
    );

    // 报告：渲染 + 落库，标题带项目名，Markdown 带「AI 生成，非测量」。
    let (status, body) = get_json(&state, &format!("/api/projects/{pid}/report")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["title"].as_str(), Some("API 测试项目 分析报告"));
    assert!(body["markdown"].as_str().expect("markdown").contains("分析报告"));

    // 对比：一个项目不够，点名要两个。
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post("/api/compare")
                .header("content-type", "application/json")
                .body(Body::from(json!({"project_ids": [pid]}).to_string()))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // 渲染路由：Web 面的保存在这里——md 不经它，pdf/html 经它。
    for (format, expect_ct) in [("html", "text/html"), ("pdf", "application/pdf")] {
        let response = api::routes()
            .with_state(Arc::clone(&state))
            .oneshot(
                Request::post("/api/render")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"markdown": "# 报告\n\n正文。", "format": format}).to_string(),
                    ))
                    .expect("request"),
            )
            .await
            .expect("oneshot");
        assert_eq!(response.status(), StatusCode::OK, "{format} 渲染");
        let ct = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(ct.starts_with(expect_ct), "{format} 的内容类型：{ct}");
    }
    // 未知格式带原话。
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post("/api/render")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"markdown": "x", "format": "docx"}).to_string(),
                ))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // 导入路由：multipart 的文件字节进同一套解析——浏览器里的保存与
    // 桌面端的导入从此同源。
    let boundary = "----studioboundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"浏览器导讲稿.md\"\r\nContent-Type: text/markdown\r\n\r\n从前有座山，山里有座庙。\n\n\r\n--{boundary}--\r\n"
    );
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post("/api/projects")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::OK, "multipart 导入");
    let imported: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .expect("body"),
    )
    .expect("json");
    assert_eq!(imported["name"].as_str(), Some("浏览器导讲稿"));

    // 导入完列表里有两本项目。
    let (status, body) = get_json(&state, "/api/projects").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().expect("array").len(), 2);

    // 坏后缀带原话拒收。
    let boundary = "----badboundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"书稿.docx\"\r\n\r\n正文\r\n--{boundary}--\r\n"
    );
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::post("/api/projects")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body))
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // 删除没被 GET/POST 的链式挂法吃掉——三面共用一条路由表，
    // 每一面都该在。
    let response = api::routes()
        .with_state(Arc::clone(&state))
        .oneshot(
            Request::delete(format!("/api/projects/{pid}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::OK, "DELETE 在场");
    let (status, body) = get_json(&state, "/api/projects").await;
    assert_eq!(status, StatusCode::OK);
    let remaining = body.as_array().expect("array");
    assert_eq!(remaining.len(), 1, "删掉的该走，导入的还在");
    assert_eq!(remaining[0]["name"].as_str(), Some("浏览器导讲稿"));

    // 坏 id 是 400 带原话，不是 500。
    let (status, body) = get_json(&state, "/api/projects/not-a-uuid/analysis").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().expect("error").contains("项目 id 不合法"));
}