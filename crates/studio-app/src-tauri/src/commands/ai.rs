//! The T2 Quick tier: three LLM tasks — 文风描述、叙事弧线、主题提取.
//!
//! The statistical analysis never waits for this module and this module never
//! changes it: the three tasks run only when the user asks (`run_ai_analysis`),
//! their results sit in three own cache dimensions (`voice-ai` / `arc-ai` /
//! `theme-ai`) with `score` NULL, and every answer is tagged
//! `ok | skipped | error` — one task failing cannot darken the other two, and
//! no task can darken the measured panels. The 铁律: an AI answer is a
//! description, not a measurement — it enters no score and no checklist, and
//! the UI and the report must label it 「AI 生成，非测量」.
//!
//! Network calls live here and in [`crate::llm`], never in `studio-analysis`;
//! the prompts are pure builders there, so a cached task can always be
//! attributed: its payload carries the model id and the prompt version.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use studio_analysis::{
    arc_ai_prompt, document_hash, run_pacing_analysis, run_plot_analysis, run_structure_analysis,
    run_theme_analysis, run_voice_analysis, theme_ai_prompt, voice_ai_prompt, AI_PROMPT_VERSION,
    ARC_AI_PROMPT_VERSION, THEME_AI_PROMPT_VERSION,
};
use studio_storage::{load_result, save_result};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::commands::analyze::load_project_document;
use crate::llm::{self, LlmConfig};
use crate::AppState;

// The three extra cache dimensions. Same rule as the statistical ones: the
// frontend's `analysis-shape.ts` treats the matching `*_ai` fields as optional
// — a cache written before this tier simply lacks them, which is not a bad
// shape.
pub const D_VOICE_AI: &str = "voice-ai";
pub const D_ARC_AI: &str = "arc-ai";
pub const D_THEME_AI: &str = "theme-ai";

/// The tier label these rows carry: a T2 table entry that no statistical
/// history query should mix into a T0/T1 series.
const AI_TIER: &str = "t2-ai";

/// One task's tagged outcome, exactly as it is cached and returned.
///
/// Only `Ok` and `Skipped` are ever written to the cache: an `Error` is a
/// transient world-state (network, endpoint), not a fact about the document,
/// so the next run retries it while an ok/skipped verdict stays put until
/// `force` asks for a fresh generation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum AiTask {
    Ok {
        text: String,
        model: String,
        prompt_version: String,
        generated_at: String,
    },
    Skipped {
        reason: String,
    },
    Error {
        message: String,
    },
}

/// The Quick tier as one page bundle: each task's cached-or-fresh verdict.
#[derive(Debug, Clone, Serialize)]
pub struct AiAnalysis {
    pub voice_ai: Option<AiTask>,
    pub arc_ai: Option<AiTask>,
    pub theme_ai: Option<AiTask>,
}

/// Progress events for the three tasks, in the shape `import-progress` uses.
#[derive(Clone, Serialize)]
#[serde(tag = "type")]
pub enum AiProgress {
    #[serde(rename = "task")]
    Task {
        task: String,
        dimension: String,
        status: String,
    },
    #[serde(rename = "done")]
    Done,
}

/// What one task will do: the prompt to send, or why it will not send one.
struct TaskSpec {
    dimension: &'static str,
    name: &'static str,
    prompt: Option<String>,
    skip_reason: Option<String>,
    version: &'static str,
}

/// A prompt plus the gate that produced it, so the builder and its honest
/// 读不到就不猜 reason stay written side by side.
fn gated(
    prompt: Option<String>,
    reason: impl FnOnce() -> String,
) -> (Option<String>, Option<String>) {
    match prompt {
        Some(p) => (Some(p), None),
        None => (None, Some(reason())),
    }
}

/// Build the three prompts and their skip reasons from freshly recomputed
/// statistical passes. The passes are pure and fast — recomputing them beats
/// deserializing three cached payloads to rebuild prompts.
fn quick_specs(doc: &studio_core::document::DocumentData) -> Result<Vec<TaskSpec>, String> {
    let voice = run_voice_analysis(doc).map_err(|e| e.to_string())?;
    let plot = run_plot_analysis(doc).map_err(|e| e.to_string())?;
    let pacing = run_pacing_analysis(doc).map_err(|e| e.to_string())?;
    let structure = run_structure_analysis(doc, &pacing, &plot).map_err(|e| e.to_string())?;
    let theme = run_theme_analysis(doc).map_err(|e| e.to_string())?;

    let (voice_prompt, voice_skip) = gated(voice_ai_prompt(&voice, doc), || {
        "正文太短：不足统计侧的最低样本量，读不出稳定的文风。".to_string()
    });
    let arc_gate = if plot.readable {
        gated(arc_ai_prompt(&structure, &plot, doc), || {
            "读不出可追踪的线索与转折。".to_string()
        })
    } else {
        (
            None,
            Some(if plot.note.is_empty() {
                "这条弧线读不到：文本里没有可追踪的线索。".to_string()
            } else {
                plot.note.clone()
            }),
        )
    };
    let (arc_prompt, arc_skip) = arc_gate;
    let theme_gate = if theme.source == "none" {
        (
            None,
            Some("没有可用的主题词表：读不到主题，就不猜。".to_string()),
        )
    } else {
        gated(theme_ai_prompt(&theme, doc), || {
            "主题聚类为空：没有能承载主题的词。".to_string()
        })
    };
    let (theme_prompt, theme_skip) = theme_gate;

    Ok(vec![
        TaskSpec {
            dimension: D_VOICE_AI,
            name: "文风描述",
            prompt: voice_prompt,
            skip_reason: voice_skip,
            version: AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_ARC_AI,
            name: "叙事弧线",
            prompt: arc_prompt,
            skip_reason: arc_skip,
            version: ARC_AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_THEME_AI,
            name: "主题提取",
            prompt: theme_prompt,
            skip_reason: theme_skip,
            version: THEME_AI_PROMPT_VERSION,
        },
    ])
}

fn cached_task(
    conn: &duckdb::Connection,
    pid: Uuid,
    dimension: &str,
    input_hash: &str,
) -> Result<Option<AiTask>, String> {
    Ok(load_result(conn, pid, dimension, input_hash)
        .map_err(|e| e.to_string())?
        .and_then(|row| serde_json::from_str(&row.data).ok()))
}

/// Run (or reuse) the three Quick tasks for one project.
///
/// The three network calls go out together; each one's completion is announced
/// as it happens through `ai-progress`, and each one's failure lands only in
/// its own tagged `error`. Nothing here can change what the statistical
/// analysis returns: this command writes three dimensions the statistical
/// bundle never reads.
#[tauri::command]
pub(crate) async fn run_ai_analysis(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    force: Option<bool>,
) -> Result<AiAnalysis, String> {
    let force = force.unwrap_or(false);
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    // Config first: an unconfigured machine answers with the sentence that
    // names what is missing, before any task burns a request or a cache row.
    let config = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        llm::require_config(&storage.conn)?
    };

    // Documents, hash, prompts and cached rows — under the lock, then dropped:
    // the awaits below must not hold it, or the whole app waits on the LLM.
    let (specs, cached, input_hash) = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        let doc = load_project_document(&storage.conn, pid)?;
        let input_hash = document_hash(&doc).map_err(|e| e.to_string())?;
        let specs = quick_specs(&doc)?;
        let mut cached: Vec<Option<AiTask>> = Vec::with_capacity(3);
        for spec in &specs {
            cached.push(if force {
                None
            } else {
                cached_task(&storage.conn, pid, spec.dimension, &input_hash)?
            });
        }
        (specs, cached, input_hash)
    };

    let config = Arc::new(config);
    // Three futures, joined: the Quick tier's ~20 s is one round trip, not
    // three in a row. Each branch emits as its own task settles. `quick_specs`
    // always returns the three tasks in this order.
    let voice_future = run_task(
        Arc::clone(&config),
        app.clone(),
        &specs[0],
        cached[0].clone(),
    );
    let arc_future = run_task(
        Arc::clone(&config),
        app.clone(),
        &specs[1],
        cached[1].clone(),
    );
    let theme_future = run_task(
        Arc::clone(&config),
        app.clone(),
        &specs[2],
        cached[2].clone(),
    );
    let (voice, arc, theme) = tokio::join!(voice_future, arc_future, theme_future);
    let results: Vec<(&'static str, Option<AiTask>)> = vec![
        (voice.0, Some(voice.1)),
        (arc.0, Some(arc.1)),
        (theme.0, Some(theme.1)),
    ];

    // Persist in one short lock: ok and skipped verdicts stay, errors do not.
    {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        for (dimension, task) in &results {
            match task {
                Some(AiTask::Error { .. }) | None => {}
                Some(other) => {
                    let data = serde_json::to_string(other).map_err(|e| e.to_string())?;
                    save_result(
                        &storage.conn,
                        pid,
                        dimension,
                        AI_TIER,
                        &input_hash,
                        None,
                        &data,
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }
    }

    let _ = app.emit("ai-progress", AiProgress::Done);
    bundle_from(results)
}

/// The Quick tier as it stands in the cache — read-only, never outbound.
///
/// The compare view reads the two books' 文风描述 through this path: 对比绝不
/// 出网, a book that never generated one simply shows `None` and the page
/// renders 「未生成」.
#[tauri::command]
pub(crate) fn get_ai_analysis(
    state: State<AppState>,
    project_id: String,
) -> Result<AiAnalysis, String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    cached_ai_bundle(&storage.conn, pid)
}

/// The cache-read behind [`get_ai_analysis`], split out so the report export
/// can reuse it inside a single storage lock instead of calling the command
/// and locking twice.
pub(crate) fn cached_ai_bundle(conn: &duckdb::Connection, pid: Uuid) -> Result<AiAnalysis, String> {
    let doc = load_project_document(conn, pid)?;
    let input_hash = document_hash(&doc).map_err(|e| e.to_string())?;
    let mut results = Vec::with_capacity(3);
    for dimension in [D_VOICE_AI, D_ARC_AI, D_THEME_AI] {
        results.push((dimension, cached_task(conn, pid, dimension, &input_hash)?));
    }
    bundle_from(results)
}

/// The one book's generated 文风描述, if it has one: cache-read only, for the
/// compare paths (page and export), which must never put text on the wire. A
/// book that never generated one — or generated a skipped/error verdict — is
/// `None`, and the compare renders 「未生成」.
pub(crate) fn cached_voice_text(
    conn: &duckdb::Connection,
    pid: Uuid,
) -> Result<Option<String>, String> {
    let doc = load_project_document(conn, pid)?;
    let input_hash = document_hash(&doc).map_err(|e| e.to_string())?;
    match cached_task(conn, pid, D_VOICE_AI, &input_hash)? {
        Some(AiTask::Ok { text, .. }) => Ok(Some(text)),
        _ => Ok(None),
    }
}

/// One Quick task end to end: run (or reuse) it, then announce it. The
/// announcement fires as this branch settles, so the UI sees 文风描述 land
/// while 叙事弧线 is still in flight.
async fn run_task(
    config: Arc<LlmConfig>,
    app: AppHandle,
    spec: &TaskSpec,
    cached: Option<AiTask>,
) -> (&'static str, AiTask) {
    let task = run_one_task(
        &config,
        spec.prompt.clone(),
        spec.skip_reason.clone(),
        cached,
        spec.version,
    )
    .await;
    let _ = app.emit(
        "ai-progress",
        AiProgress::Task {
            task: spec.name.to_string(),
            dimension: spec.dimension.to_string(),
            status: task_status(&task).to_string(),
        },
    );
    (spec.dimension, task)
}

async fn run_one_task(
    config: &LlmConfig,
    prompt: Option<String>,
    skip_reason: Option<String>,
    cached: Option<AiTask>,
    version: &str,
) -> AiTask {
    if let Some(task) = cached {
        return task;
    }
    let Some(prompt) = prompt else {
        return AiTask::Skipped {
            reason: skip_reason.unwrap_or_else(|| "这个任务没有可发给端点的内容。".to_string()),
        };
    };
    match llm::chat_completion(config, &prompt).await {
        Ok(text) => AiTask::Ok {
            text,
            model: config.model.clone(),
            prompt_version: version.to_string(),
            generated_at: Utc::now().to_rfc3339(),
        },
        Err(message) => AiTask::Error { message },
    }
}

fn task_status(task: &AiTask) -> &'static str {
    match task {
        AiTask::Ok { .. } => "ok",
        AiTask::Skipped { .. } => "skipped",
        AiTask::Error { .. } => "error",
    }
}

fn bundle_from(results: Vec<(&'static str, Option<AiTask>)>) -> Result<AiAnalysis, String> {
    let mut voice_ai = None;
    let mut arc_ai = None;
    let mut theme_ai = None;
    for (dimension, task) in results {
        match dimension {
            D_VOICE_AI => voice_ai = task,
            D_ARC_AI => arc_ai = task,
            D_THEME_AI => theme_ai = task,
            other => return Err(format!("未知 AI 维度: {other}")),
        }
    }
    Ok(AiAnalysis {
        voice_ai,
        arc_ai,
        theme_ai,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_task() -> AiTask {
        AiTask::Ok {
            text: "长句为主，逗号密集。".to_string(),
            model: "m".to_string(),
            prompt_version: AI_PROMPT_VERSION.to_string(),
            generated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn every_task_lands_in_its_own_field() {
        let bundle = bundle_from(vec![
            (D_VOICE_AI, Some(ok_task())),
            (D_ARC_AI, None),
            (D_THEME_AI, Some(AiTask::Skipped { reason: "r".into() })),
        ])
        .unwrap();
        assert!(matches!(bundle.voice_ai, Some(AiTask::Ok { .. })));
        assert!(bundle.arc_ai.is_none());
        assert!(matches!(bundle.theme_ai, Some(AiTask::Skipped { .. })));
    }

    #[test]
    fn an_unknown_dimension_is_refused_not_dropped() {
        // bundle_from is the only place the three dimensions map to fields; a
        // typo there must surface as an error, never as a silently missing task.
        assert!(bundle_from(vec![("voice-aii", Some(ok_task()))]).is_err());
    }

    #[test]
    fn a_cached_task_survives_its_json_round_trip() {
        // The cache stores exactly this JSON; a shape drift here would make
        // every cached row deserialize to None and silently re-bill the endpoint.
        for task in [
            ok_task(),
            AiTask::Skipped {
                reason: "太短".into(),
            },
            AiTask::Error {
                message: "x".into(),
            },
        ] {
            let json = serde_json::to_string(&task).unwrap();
            let back: AiTask = serde_json::from_str(&json).unwrap();
            assert_eq!(task_status(&task), task_status(&back));
        }
    }

    #[test]
    fn gated_picks_exactly_one_side() {
        let (prompt, reason) = gated(Some("p".to_string()), || "r".to_string());
        assert_eq!(prompt.as_deref(), Some("p"));
        assert!(reason.is_none());
        let (prompt, reason) = gated(None, || "r".to_string());
        assert!(prompt.is_none());
        assert_eq!(reason.as_deref(), Some("r"));
    }
}
