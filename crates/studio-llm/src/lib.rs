//! The optional LLM client for the T2 Quick tier: one call shape — an
//! OpenAI-compatible chat completion — against an endpoint the user configured.
//!
//! The endpoint, model and API key live in the settings table under
//! `llm.endpoint` / `llm.model` / `llm.api_key`. The key is a secret in the
//! strictest sense used here: it goes into exactly one request header, and it
//! is assembled into no return value, no log line and no error string. Errors
//! quote at most a truncated response body — which echoes the request, not the
//! Authorization header — so nothing in the failure path can carry the key out.

use serde::Serialize;
use serde_json::{json, Value};
use studio_storage::{get_setting, set_setting};

pub const KEY_ENDPOINT: &str = "llm.endpoint";
pub const KEY_MODEL: &str = "llm.model";
pub const KEY_API_KEY: &str = "llm.api_key";

/// Cap on one completion call. The task-tier contract budgets 5–60s for a T2
/// task; a call still running past the far end is treated as dead, not slow.
pub const CALL_TIMEOUT_SECS: u64 = 60;

/// Longest response-body excerpt quoted into an error message, in chars.
const ERROR_BODY_CHARS: usize = 300;

/// A complete, usable LLM configuration: all three fields present and the
/// endpoint non-empty.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

/// What the settings page may see. Deliberately has no key field at all — the
/// boolean says whether one is stored, which is all the form needs to decide
/// between "已保存（留空则不修改）" and "未设置".
#[derive(Debug, Clone, Serialize)]
pub struct LlmConfigView {
    pub endpoint: String,
    pub model: String,
    pub has_api_key: bool,
}

/// Read the stored configuration as the settings-page view. Never fails: a
/// missing table row simply reads as unset.
pub fn config_view(conn: &duckdb::Connection) -> LlmConfigView {
    let endpoint = get_setting(conn, KEY_ENDPOINT)
        .ok()
        .flatten()
        .unwrap_or_default();
    let model = get_setting(conn, KEY_MODEL)
        .ok()
        .flatten()
        .unwrap_or_default();
    let has_api_key = matches!(
        get_setting(conn, KEY_API_KEY).ok().flatten(),
        Some(key) if !key.is_empty()
    );
    LlmConfigView {
        endpoint,
        model,
        has_api_key,
    }
}

/// The configuration only when it is actually usable, naming what is missing —
/// so an unconfigured machine fails with a sentence, not a connection error.
pub fn require_config(conn: &duckdb::Connection) -> Result<LlmConfig, String> {
    let view = config_view(conn);
    if view.endpoint.is_empty() {
        return Err("未配置 LLM 端点：请在设置页填写后再运行 AI 分析。".to_string());
    }
    if view.model.is_empty() {
        return Err("未配置 LLM 模型名：请在设置页填写后再运行 AI 分析。".to_string());
    }
    // An absent key row and a stored empty string are the same thing here.
    let api_key = get_setting(conn, KEY_API_KEY)
        .ok()
        .flatten()
        .unwrap_or_default();
    Ok(LlmConfig {
        endpoint: view.endpoint,
        model: view.model,
        api_key,
    })
}

/// Persist the settings-page form. `api_key: None` leaves the stored key
/// untouched (the form never echoes it back); `Some(text)` replaces it, empty
/// text clearing it.
pub fn save_config(
    conn: &duckdb::Connection,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
) -> Result<(), String> {
    set_setting(conn, KEY_ENDPOINT, endpoint.trim()).map_err(|e| e.to_string())?;
    set_setting(conn, KEY_MODEL, model.trim()).map_err(|e| e.to_string())?;
    if let Some(key) = api_key {
        set_setting(conn, KEY_API_KEY, key.trim()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The chat-completions request body. Low temperature: the description should
/// stick to the measurements it was handed, and a creative writer voice is the
/// one failure mode the prompt cannot phrase away.
pub fn request_body(model: &str, prompt: &str) -> Value {
    json!({
        "model": model,
        "temperature": 0.3,
        "messages": [{ "role": "user", "content": prompt }],
    })
}

/// 一次 completion 的用量：OpenAI 形状响应里的 `usage` 字段。端点不给
/// 就是 None——用量是测量的副产品，不是裁决的一部分，缺了不报错。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

fn parse_usage(body: &Value) -> Option<Usage> {
    Some(Usage {
        prompt_tokens: body["usage"]["prompt_tokens"].as_u64()?,
        completion_tokens: body["usage"]["completion_tokens"].as_u64()?,
    })
}

/// 一次出网的完整结果：文本 + 用量（能拿到的话）。
pub struct Completion {
    pub text: String,
    pub usage: Option<Usage>,
}

/// Pull the completion text out of an OpenAI-shaped response. Every failure
/// quotes only status-shaped facts and a truncated body — never the request.
pub fn parse_completion(status: u16, body: &Value) -> Result<String, String> {
    if !(200..300).contains(&status) {
        let raw = body
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| body.to_string());
        let excerpt: String = raw.chars().take(ERROR_BODY_CHARS).collect();
        return Err(format!("端点返回 HTTP {status}：{excerpt}"));
    }
    body["choices"]
        .get(0)
        .and_then(|c| c["message"]["content"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            "端点响应里没有 completion 文本（不是 OpenAI 兼容的 /chat/completions 形状？）"
                .to_string()
        })
}

/// One chat completion round-trip. Async because the Tauri runtime runs
/// commands on tokio; blocking here would hold a worker for a whole minute.
pub async fn chat_completion(config: &LlmConfig, prompt: &str) -> Result<Completion, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(CALL_TIMEOUT_SECS))
        .build()
        .map_err(|e| format!("HTTP 客户端构建失败: {e}"))?;

    let mut request = client
        .post(&config.endpoint)
        .json(&request_body(&config.model, prompt));
    if !config.api_key.is_empty() {
        request = request.bearer_auth(&config.api_key);
    }

    let response = request
        .send()
        .await
        .map_err(|e| format!("无法连接所配置的 LLM 端点: {e}"))?;
    let status = response.status().as_u16();

    // Ask for JSON first; a non-JSON body (an HTML error page from a proxy,
    // say) is wrapped so parse_completion can still name the status honestly.
    let body = match response.json::<Value>().await {
        Ok(body) => body,
        Err(_) => json!("（响应不是 JSON）"),
    };
    Ok(Completion {
        text: parse_completion(status, &body)?,
        usage: parse_usage(&body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_rides_along_when_the_endpoint_offers_it() {
        let body = json!({
            "choices": [{"message": {"content": "x"}}],
            "usage": {"prompt_tokens": 1234, "completion_tokens": 56}
        });
        let usage = parse_usage(&body).expect("usage");
        assert_eq!(usage.prompt_tokens, 1234);
        assert_eq!(usage.completion_tokens, 56);
        // 缺了就是 None：用量是测量的副产品，不是裁决的一部分。
        assert!(parse_usage(&json!({"choices": []})).is_none());
    }

    #[test]
    fn request_body_asks_for_one_low_temperature_turn() {
        let body = request_body("some-model", "测量数字…");
        assert_eq!(body["model"], "some-model");
        assert_eq!(body["temperature"], 0.3);
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"], "测量数字…");
    }

    #[test]
    fn a_shaped_answer_comes_back_trimmed() {
        let body = json!({"choices": [{"message": {"content": "  长句为主，逗号密集。  "}}]});
        assert_eq!(
            parse_completion(200, &body).unwrap(),
            "长句为主，逗号密集。"
        );
    }

    #[test]
    fn a_bad_status_quotes_the_body_but_cannot_quote_the_key() {
        // An error body is whatever the server says; the truncation is so a
        // kilobyte HTML page does not become a kilobyte error line.
        let body = json!("Invalid API key provided");
        let err = parse_completion(401, &body).unwrap_err();
        assert!(err.contains("401"));
        assert!(err.contains("Invalid API key"));
        let long = json!("x".repeat(5000));
        let err = parse_completion(500, &long).unwrap_err();
        assert!(
            err.chars().count() < ERROR_BODY_CHARS + 40,
            "must stay truncated: {} chars",
            err.chars().count()
        );
    }

    #[test]
    fn a_response_without_a_completion_names_the_shape_problem() {
        for body in [
            json!({"choices": []}),
            json!({"data": "ok"}),
            json!({"choices": [{"message": {"content": ""}}]}),
        ] {
            assert!(
                parse_completion(200, &body).is_err(),
                "must not accept: {body}"
            );
        }
    }
}
