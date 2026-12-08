//! Application settings — a small key/value table for configuration that must
//! survive restarts: the LLM endpoint, model and API key behind the optional
//! T2 Quick tier.
//!
//! Values are plain text. Whatever the app stores under an `llm.` key is
//! configuration, and the value under `llm.api_key` is a secret: repositories
//! here only read and write it — keeping it out of logs, reports and returned
//! views is the callers' job (see `studio_app::llm`).

use duckdb::{params, Connection, OptionalExt};

use crate::Result;

/// Read one setting; `None` when the key was never written.
pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(|e| crate::StudioError::Database(e.to_string()))
}

/// Write one setting, replacing any previous value. An empty string is a
/// legitimate value — the app uses it to mean "cleared" — so clearing goes
/// through here rather than a delete path.
pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, chrono::Utc::now().to_rfc3339()],
    )
    .map_err(|e| crate::StudioError::Database(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_migrations;

    #[test]
    fn unset_key_reads_as_none() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        assert_eq!(get_setting(&conn, "llm.endpoint").unwrap(), None);
    }

    #[test]
    fn write_then_overwrite_then_clear() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        set_setting(&conn, "llm.endpoint", "https://a.example/v1").unwrap();
        assert_eq!(
            get_setting(&conn, "llm.endpoint").unwrap().as_deref(),
            Some("https://a.example/v1")
        );

        set_setting(&conn, "llm.endpoint", "https://b.example/v1").unwrap();
        assert_eq!(
            get_setting(&conn, "llm.endpoint").unwrap().as_deref(),
            Some("https://b.example/v1"),
            "an upsert must replace, not append a second row"
        );

        set_setting(&conn, "llm.api_key", "").unwrap();
        assert_eq!(
            get_setting(&conn, "llm.api_key").unwrap().as_deref(),
            Some(""),
            "the cleared marker must read back as an empty value, not None"
        );
    }
}
