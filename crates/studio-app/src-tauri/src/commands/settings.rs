//! LLM settings commands: what the settings page reads and writes for the
//! optional T2 Quick tier.
//!
//! The read path returns a `LlmConfigView`, which has no key field by
//! construction — the page learns *whether* a key is stored, never the key.
//! The write path treats a missing `api_key` argument as "leave the stored one
//! alone", so the form can send the endpoint and model without ever having
//! held the secret.

use tauri::State;

use crate::llm::{self, LlmConfigView};
use crate::AppState;

/// Current LLM configuration, minus the secret.
#[tauri::command]
pub(crate) fn get_llm_config(state: State<AppState>) -> Result<LlmConfigView, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    Ok(llm::config_view(&storage.conn))
}

/// Store the configuration. `api_key: None` keeps whatever is stored; an empty
/// string clears it. Returns the resulting view so the form can refresh the
/// "已保存" state in one round-trip.
#[tauri::command]
pub(crate) fn set_llm_config(
    state: State<AppState>,
    endpoint: String,
    model: String,
    api_key: Option<String>,
) -> Result<LlmConfigView, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    llm::save_config(&storage.conn, &endpoint, &model, api_key.as_deref())?;
    Ok(llm::config_view(&storage.conn))
}
