//! server: 路由组装。测量面四条路由永远在；命令面与 Web 面静态托管
//! 按可用性挂载。桌面端进程与独立 sidecar 进程调的是这同一个函数——
//! 三张面的 HTTP 形态逐字节同源。

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::api;

async fn healthz() -> Json<Value> {
    Json(json!({
        "contract_version": crate::contract::contract_version(),
        "version": crate::metrics::SIDECAR_VERSION,
        "capabilities": crate::metrics::CAPABILITIES,
    }))
}

async fn reference() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        crate::contract::CONTRACT_JSON,
    )
}

fn bad_request(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
}

fn internal(msg: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": msg })),
    )
        .into_response()
}

fn metrics_error(e: crate::metrics::MetricsError) -> Response {
    match e {
        crate::metrics::MetricsError::Request(msg) => bad_request(&msg),
        other => internal(&other.to_string()),
    }
}

async fn metrics_endpoint(Json(body): Json<Value>) -> Response {
    let Some(text) = body.get("text").and_then(Value::as_str) else {
        return bad_request("text is required");
    };
    let format = body.get("format").and_then(Value::as_str);
    let digest = body.get("digest").and_then(Value::as_str);
    match crate::metrics::metrics_response(text, format, digest) {
        Ok(response) => Json(response).into_response(),
        Err(e) => metrics_error(e),
    }
}

async fn diff_report_endpoint(Json(body): Json<Value>) -> Response {
    let before = body.get("before").and_then(Value::as_str);
    let after = body.get("after").and_then(Value::as_str);
    let (Some(before), Some(after)) = (before, after) else {
        return bad_request("before and after are required");
    };
    let format = body.get("format").and_then(Value::as_str);
    let findings = body.get("findings");
    match crate::report::diff_markdown(before, after, format, findings) {
        Ok(markdown) => Json(json!({ "markdown": markdown, "html": Value::Null })).into_response(),
        Err(e) => metrics_error(e),
    }
}


/// 组装并监听：测量面 + （可用时）命令面 + （dist 存在时）Web 静态托管。
/// `api_state` 为 `None` 时是纯测量 sidecar——桌面端开着锁库的降级形态。
pub async fn run(bind: &str, port: u16, api_state: Option<Arc<api::ApiState>>) -> std::io::Result<()> {
    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/reference", get(reference))
        .route("/metrics", post(metrics_endpoint))
        .route("/diff-report", post(diff_report_endpoint));

    // Web 面：React 前端构建产物直接兜底托管——/api 路由先行，其余
    // 路径落 index.html。目录不存在（没 build 过）就不挂，测量面照旧。
    let app = {
        let web_dir = std::env::var("STUDIO_WEB_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("crates/studio-app/dist"));
        if web_dir.join("index.html").exists() {
            app.fallback_service(tower_http::services::ServeDir::new(web_dir))
        } else {
            app
        }
    };
    let app = match api_state {
        Some(state) => app.merge(api::routes().with_state(state)),
        None => app,
    };
    let app = app
        // Documents, not requests per byte: give the text field room.
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024));

    let listener = tokio::net::TcpListener::bind((bind, port)).await?;
    eprintln!(
        "studio server {} listening on http://{bind}:{port}",
        crate::metrics::SIDECAR_VERSION
    );
    axum::serve(listener, app).await
}
