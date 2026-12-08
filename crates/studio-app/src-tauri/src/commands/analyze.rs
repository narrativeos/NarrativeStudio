//! Analysis commands: per-file T0/T1 and the full project analysis as the
//! Tauri surface. The orchestration itself — cache read, pure pass sequence,
//! cache write — lives in [`studio_pipeline::analysis`], shared with the
//! API-server face; what stays here is only the desktop shell: when the
//! storage lock is taken, and the command shape the frontend invokes.

use studio_analysis::{run_t0_analysis, run_t1_analysis, T0Stats, T1Stats};
use studio_import::parse_semantic_result;
use studio_pipeline::{self, persist_analysis, prepare_analysis};
// The type rides along from the pipeline so existing call sites
// (`crate::commands::analyze::ProjectAnalysis`) keep their path.
pub(crate) use studio_pipeline::ProjectAnalysis;
use studio_storage::load_document;
use tauri::State;
use uuid::Uuid;

use crate::AppState;

/// Run T0 analysis on a semantic_result.json file.
#[tauri::command]
pub(crate) fn analyze_t0(file_path: String) -> Result<T0Stats, String> {
    let content =
        std::fs::read_to_string(&file_path).map_err(|e| format!("Failed to read file: {e}"))?;
    let doc = parse_semantic_result(&content).map_err(|e| format!("Failed to parse: {e}"))?;
    run_t0_analysis(&doc).map_err(|e| e.to_string())
}

/// Run T1 structural analysis on a semantic_result.json file.
#[tauri::command]
pub(crate) fn analyze_t1(file_path: String) -> Result<T1Stats, String> {
    let content =
        std::fs::read_to_string(&file_path).map_err(|e| format!("Failed to read file: {e}"))?;
    let doc = parse_semantic_result(&content).map_err(|e| format!("Failed to parse: {e}"))?;
    run_t1_analysis(&doc).map_err(|e| e.to_string())
}

/// Core: get the full analysis for a project, from the cache when it is valid.
///
/// The phases run exactly as the pipeline defines them — prepare and persist
/// under the storage lock, compute between them without it — so the frontend
/// never waits on the lock while 70 万字 are being read, and `list_projects`
/// never queues behind an analysis. `force` is the 「重新分析」 button.
///
/// Returns the analysis and the `input_hash` it is keyed on, so a caller that
/// also needs the hash (`export_knowsphere`) does not read and hash the whole
/// document a second time.
pub(crate) fn analyze_project_inner(
    state: &State<'_, AppState>,
    project_id: &str,
    force: bool,
) -> Result<(ProjectAnalysis, String), String> {
    let pid = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let prepared = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        prepare_analysis(&storage.conn, pid, force)?
    };
    if let Some(analysis) = prepared.cached {
        return Ok((analysis, prepared.input_hash));
    }
    let analysis = studio_pipeline::compute_analysis(&prepared)?;
    // A cache-write failure must not lose the analysis the user is waiting for:
    // warn and return the fresh result, which simply costs a recompute next time.
    {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        if let Err(e) =
            persist_analysis(&storage.conn, pid, &prepared.input_hash, &analysis)
        {
            eprintln!("分析结果写入缓存失败（本次结果仍已返回）: {e}");
        }
    }
    Ok((analysis, prepared.input_hash))
}

/// Run T0/T1 analysis on a single project (data loaded from the database).
///
/// Marked `async` so the DB load + T0/T1 analysis run on Tauri's async runtime
/// (a worker thread) rather than the main/UI thread. Keeping this heavy work off
/// the main thread is what prevents the frontend from freezing on large docs.
///
/// `force: true` re-runs the analysis even when a valid cached result exists.
#[tauri::command]
pub(crate) async fn analyze_project(
    state: State<'_, AppState>,
    project_id: String,
    force: Option<bool>,
) -> Result<ProjectAnalysis, String> {
    analyze_project_inner(&state, &project_id, force.unwrap_or(false)).map(|(analysis, _)| analysis)
}

/// One project's outcome of a batch comparison: its analysis, or the reason
/// it failed.
///
/// A batch used to fail as a whole on the first broken project — one stale
/// row hid every column the comparison was about. Carrying the outcome per
/// project lets the page show the columns that can answer and name the one
/// that cannot.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProjectAnalysisOutcome {
    pub project_id: String,
    pub analysis: Option<ProjectAnalysis>,
    pub error: Option<String>,
}

/// Run T0/T1 analysis on multiple projects for cross-project comparison.
///
/// `async` for the same reason as [`analyze_project`]: keep the heavy work off
/// the main/UI thread so the frontend stays responsive. Comparison always reads
/// the cache when it is valid — there is no UI affordance to force it here.
/// Each project answers for itself; one failure does not void the batch.
#[tauri::command]
pub(crate) async fn analyze_projects(
    state: State<'_, AppState>,
    project_ids: Vec<String>,
) -> Result<Vec<ProjectAnalysisOutcome>, String> {
    Ok(project_ids
        .iter()
        .map(|id| match analyze_project_inner(&state, id, false) {
            Ok((analysis, _)) => ProjectAnalysisOutcome {
                project_id: id.clone(),
                analysis: Some(analysis),
                error: None,
            },
            Err(e) => ProjectAnalysisOutcome {
                project_id: id.clone(),
                analysis: None,
                error: Some(e),
            },
        })
        .collect())
}

/// List documents for a project.
#[tauri::command]
pub(crate) fn list_documents(
    state: State<AppState>,
    project_id: String,
) -> Result<Vec<(String, String)>, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    let mut stmt = storage
        .conn
        .prepare(
            "SELECT doc_id, title FROM documents WHERE project_id = ? ORDER BY created_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([project_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut docs = Vec::new();
    for row in rows {
        docs.push(row.map_err(|e| e.to_string())?);
    }
    Ok(docs)
}

/// Load a document by ID.
#[tauri::command]
pub(crate) fn load_document_cmd(
    state: State<AppState>,
    doc_id: String,
) -> Result<studio_core::document::DocumentData, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    let doc_uuid: uuid::Uuid =
        uuid::Uuid::parse_str(&doc_id).map_err(|e: uuid::Error| e.to_string())?;
    load_document(&storage.conn, doc_uuid).map_err(|e| e.to_string())
}