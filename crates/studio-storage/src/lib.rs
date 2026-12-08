//! studio-storage: Data persistence layer for NarrativeStudio.
//!
//! Manages DuckDB connections, migrations, and repository patterns.

pub use studio_core::error::{Result, StudioError};

mod analysis_repo;
mod document_repo;
mod entity_registry;
mod migration;
mod project_repo;
mod report_repo;
mod settings_repo;

pub use analysis_repo::{
    invalidate_project, list_concerns, load_cached, load_result, load_results_for_hash,
    save_analysis_bundle, save_concerns, save_result, DimensionRow, StoredResult,
};
pub use document_repo::{load_document, load_project_documents, save_document};
pub use entity_registry::{entity_stats_for_project, resolve_or_insert, stable_id_for};
pub use migration::run_migrations;
pub use project_repo::{create, delete, get, list};
pub use report_repo::{get_report, latest_report, mark_exported, save_report, StoredReport};
pub use settings_repo::{get_setting, set_setting};

// ---------- 默认库的位置与打开 ----------
//
// 数据库住在哪一句话，桌面/API/MCP 三面必须同一个答案——所以这句话
// 住在存储层，不住在任何一面的进程里。

/// 数据库缺省位置：`STUDIO_DB_PATH` 覆盖，缺省与桌面端同一个库。
/// 命令面/agent 面的意义就是同一份结果，不同库就失去了这句话。
pub fn default_db_path() -> std::path::PathBuf {
    if let Ok(path) = std::env::var("STUDIO_DB_PATH") {
        return std::path::PathBuf::from(path);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    if cfg!(target_os = "macos") {
        std::path::PathBuf::from(home)
            .join("Library/Application Support/com.narrativeos.studio")
            .join("narrative_studio.duckdb")
    } else {
        std::path::PathBuf::from(home)
            .join(".local/share/com.narrativeos.studio")
            .join("narrative_studio.duckdb")
    }
}

/// 打开缺省库：建目录、连接、迁移，一步到位。API 面与 MCP 面共用。
pub fn open_default() -> std::result::Result<duckdb::Connection, String> {
    let db_path = default_db_path();
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建数据目录失败：{e}"))?;
    }
    let conn = duckdb::Connection::open(&db_path)
        .map_err(|e| format!("打开数据库失败（{}）：{e}", db_path.display()))?;
    run_migrations(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}
