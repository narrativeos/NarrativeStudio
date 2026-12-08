//! Binary: the sidecar's HTTP surface. Binds 127.0.0.1:4808 by default;
//! STUDIO_SIDECAR_PORT / STUDIO_SIDECAR_BIND override. Port 4808 is chosen
//! because 4801-4807 are already taken by LangFixer's own services (see that
//! repo's docs/OPERATIONS.md port table).

use axum::extract::DefaultBodyLimit;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

async fn healthz() -> Json<Value> {
    Json(json!({
        "contract_version": studio_serve::contract::contract_version(),
        "version": studio_serve::metrics::SIDECAR_VERSION,
        "capabilities": studio_serve::metrics::CAPABILITIES,
    }))
}

async fn reference() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        studio_serve::contract::CONTRACT_JSON,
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

fn metrics_error(e: studio_serve::metrics::MetricsError) -> Response {
    match e {
        studio_serve::metrics::MetricsError::Request(msg) => bad_request(&msg),
        other => internal(&other.to_string()),
    }
}

async fn metrics_endpoint(Json(body): Json<Value>) -> Response {
    let Some(text) = body.get("text").and_then(Value::as_str) else {
        return bad_request("text is required");
    };
    let format = body.get("format").and_then(Value::as_str);
    let digest = body.get("digest").and_then(Value::as_str);
    match studio_serve::metrics::metrics_response(text, format, digest) {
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
    match studio_serve::report::diff_markdown(before, after, format, findings) {
        Ok(markdown) => Json(json!({ "markdown": markdown, "html": Value::Null })).into_response(),
        Err(e) => metrics_error(e),
    }
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("STUDIO_SIDECAR_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4808);
    let bind = std::env::var("STUDIO_SIDECAR_BIND").unwrap_or_else(|_| "127.0.0.1".to_string());
    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/reference", get(reference))
        .route("/metrics", post(metrics_endpoint))
        .route("/diff-report", post(diff_report_endpoint));

    // 命令面（Web 端的后端）：数据库可用就挂上，不可用就警告后继续当
    // 纯测量 sidecar——LangFixer 的集成不因它而断。桌面端开着时锁库，
    // 命令面挂不上属正常（用 STUDIO_DB_PATH 另开一个库）。eprintln!
    let app = match studio_serve::api::open_state() {
        Ok(state) => {
            eprintln!("命令面已挂载（库：{}）", state.db_path.display());
            app.merge(studio_serve::api::routes().with_state(state))
        }
        Err(e) => {
            eprintln!("命令面未挂载（仅测量 sidecar）：{e}");
            app
        }
    };
    // Web 面：React 前端构建产物直接兜底托管——/api 路由先行，其余
    // 路径落 index.html。目录不存在（没 build 过）就不挂，测量面照旧。
    let app = {
        let web_dir = std::env::var("STUDIO_WEB_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("crates/studio-app/dist"));
        if web_dir.join("index.html").exists() {
            eprintln!("Web 面静态目录：{}", web_dir.display());
            app.fallback_service(tower_http::services::ServeDir::new(web_dir))
        } else {
            app
        }
    };
    let app = app
        // Documents, not requests per byte: give the text field room.
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024));

    let listener = match tokio::net::TcpListener::bind((bind.as_str(), port)).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("studio sidecar cannot bind {bind}:{port}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!(
        "studio sidecar {} listening on http://{bind}:{port}",
        studio_serve::metrics::SIDECAR_VERSION
    );
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("studio sidecar server error: {e}");
        std::process::exit(1);
    }
}
