//! The T2 LLM tier: three Quick tasks — 文风描述、叙事弧线、主题提取 — and,
//! behind the `deep` 档位, five more — 角色弧线、冲突分析、情节线提取、关键
//! 建议、关注点生成.
//!
//! The statistical analysis never waits for this module and this module never
//! changes it: the tasks run only when the user asks (`run_ai_analysis`),
//! their results sit in their own cache dimensions (`voice-ai` / `arc-ai` /
//! `theme-ai` / `char-ai` / `conflict-ai` / `plot-ai` / `advice-ai` /
//! `concerns-ai`) with `score` NULL, and every answer is tagged
//! `ok | skipped | error` — one task failing cannot darken the others, and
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
    advice_ai_prompt, arc_ai_prompt, char_arc_ai_prompt, concerns_ai_prompt, conflict_ai_prompt,
    document_hash, plotline_ai_prompt, run_assessment, run_cliche_analysis, run_conflict_analysis,
    run_dialogue_analysis, run_explicit_analysis, run_pacing_analysis, run_plot_analysis,
    run_review_checklist, run_setting_analysis, run_structure_analysis, run_theme_analysis,
    run_timeline_analysis, run_t0_analysis, run_t1_analysis, run_voice_analysis, theme_ai_prompt,
    voice_ai_prompt, ADVICE_AI_PROMPT_VERSION, AI_PROMPT_VERSION, ARC_AI_PROMPT_VERSION,
    CHAR_AI_PROMPT_VERSION, CONCERNS_AI_PROMPT_VERSION, CONFLICT_AI_PROMPT_VERSION,
    ChecklistSource, PLOTLINE_AI_PROMPT_VERSION, THEME_AI_PROMPT_VERSION,
};
use studio_storage::{load_result, save_result};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::commands::analyze::load_project_document;
use crate::llm::{self, LlmConfig};
use crate::AppState;

// The eight AI cache dimensions. Same rule as the statistical ones: the
// frontend's `analysis-shape.ts` treats the matching `*_ai` fields as optional
// — a cache written before a tier simply lacks them, which is not a bad
// shape.
pub const D_VOICE_AI: &str = "voice-ai";
pub const D_ARC_AI: &str = "arc-ai";
pub const D_THEME_AI: &str = "theme-ai";
/// The five Deep-tier dimensions. A Quick-tier cache simply has no rows here.
pub const D_CHAR_AI: &str = "char-ai";
pub const D_CONFLICT_AI: &str = "conflict-ai";
pub const D_PLOTLINE_AI: &str = "plot-ai";
pub const D_ADVICE_AI: &str = "advice-ai";
pub const D_CONCERNS_AI: &str = "concerns-ai";

/// Every dimension, Quick first: the order cache reads and the bundle maps.
const ALL_DIMENSIONS: [&str; 8] = [
    D_VOICE_AI,
    D_ARC_AI,
    D_THEME_AI,
    D_CHAR_AI,
    D_CONFLICT_AI,
    D_PLOTLINE_AI,
    D_ADVICE_AI,
    D_CONCERNS_AI,
];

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

/// The AI tier as one page bundle: each task's cached-or-fresh verdict.
/// The five Deep fields are simply absent on a Quick-tier cache — optional
/// on the frontend, `None` here.
#[derive(Debug, Clone, Serialize)]
pub struct AiAnalysis {
    pub voice_ai: Option<AiTask>,
    pub arc_ai: Option<AiTask>,
    pub theme_ai: Option<AiTask>,
    pub char_ai: Option<AiTask>,
    pub conflict_ai: Option<AiTask>,
    pub plotline_ai: Option<AiTask>,
    pub advice_ai: Option<AiTask>,
    pub concerns_ai: Option<AiTask>,
}

/// Progress events for the tasks, in the shape `import-progress` uses.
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

/// Build the five Deep-tier prompts on top of the Quick three. The extra
/// statistical passes are the same pure functions the analysis pipeline runs —
/// recomputing them beats deserializing cached payloads to rebuild prompts,
/// and a Deep run is a Deep run: the machine agreed to spend the tokens.
fn deep_specs(doc: &studio_core::document::DocumentData) -> Result<Vec<TaskSpec>, String> {
    let mut specs = quick_specs(doc)?;

    let t0 = run_t0_analysis(doc).map_err(|e| e.to_string())?;
    let t1 = run_t1_analysis(doc).map_err(|e| e.to_string())?;
    let plot = run_plot_analysis(doc).map_err(|e| e.to_string())?;
    let conflict = run_conflict_analysis(doc).map_err(|e| e.to_string())?;

    let (char_prompt, char_skip) = gated(char_arc_ai_prompt(&t1, doc), || {
        "没有人物实体：没有可追踪出场轨迹的人。".to_string()
    });
    let (conflict_prompt, conflict_skip) = gated(conflict_ai_prompt(&conflict, doc), || {
        "没有一处冲突词汇命中：无冲突，不硬造。".to_string()
    });
    let plotline_gate = if plot.readable {
        gated(plotline_ai_prompt(&plot, doc), || {
            "读不出可追踪的线索。".to_string()
        })
    } else {
        (
            None,
            Some(if plot.note.is_empty() {
                "这条线读不到：文本里没有可追踪的线索。".to_string()
            } else {
                plot.note.clone()
            }),
        )
    };
    let (plotline_prompt, plotline_skip) = plotline_gate;

    // The advice and concerns prompts read the roll-up: one checklist run
    // feeds both, and the checklist itself reads every dimension's result.
    let pacing = run_pacing_analysis(doc).map_err(|e| e.to_string())?;
    let structure = run_structure_analysis(doc, &pacing, &plot).map_err(|e| e.to_string())?;
    let setting = run_setting_analysis(doc).map_err(|e| e.to_string())?;
    let cliche = run_cliche_analysis(doc).map_err(|e| e.to_string())?;
    let dialogue = run_dialogue_analysis(doc).map_err(|e| e.to_string())?;
    let explicit = run_explicit_analysis(doc).map_err(|e| e.to_string())?;
    let timeline = run_timeline_analysis(doc).map_err(|e| e.to_string())?;
    let voice = run_voice_analysis(doc).map_err(|e| e.to_string())?;
    let checklist = run_review_checklist(&ChecklistSource {
        t0: &t0,
        plot: &plot,
        pacing: &pacing,
        conflict: &conflict,
        setting: &setting,
        cliche: &cliche,
        dialogue: &dialogue,
        explicit: &explicit,
        structure: &structure,
        timeline: &timeline,
        voice: &voice,
    });
    let assessment = run_assessment(&t0, &t1);

    let (advice_prompt, advice_skip) = gated(advice_ai_prompt(&assessment, &checklist), || {
        "没有维度被打过分：无可排序的东西。".to_string()
    });
    let (concerns_prompt, concerns_skip) = gated(concerns_ai_prompt(&checklist, doc), || {
        "待确认清单为空：没有规则拿到可指认的数字。".to_string()
    });

    specs.extend([
        TaskSpec {
            dimension: D_CHAR_AI,
            name: "角色弧线",
            prompt: char_prompt,
            skip_reason: char_skip,
            version: CHAR_AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_CONFLICT_AI,
            name: "冲突分析",
            prompt: conflict_prompt,
            skip_reason: conflict_skip,
            version: CONFLICT_AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_PLOTLINE_AI,
            name: "情节线提取",
            prompt: plotline_prompt,
            skip_reason: plotline_skip,
            version: PLOTLINE_AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_ADVICE_AI,
            name: "关键建议",
            prompt: advice_prompt,
            skip_reason: advice_skip,
            version: ADVICE_AI_PROMPT_VERSION,
        },
        TaskSpec {
            dimension: D_CONCERNS_AI,
            name: "关注点",
            prompt: concerns_prompt,
            skip_reason: concerns_skip,
            version: CONCERNS_AI_PROMPT_VERSION,
        },
    ]);
    Ok(specs)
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

/// Run (or reuse) the AI tasks for one project: `tier` selects `quick` (3
/// tasks, the default) or `deep` (8 tasks — the Quick three plus five more).
///
/// The network calls all go out together; each one's completion is announced
/// as it happens through `ai-progress`, and each one's failure lands only in
/// its own tagged `error`. Nothing here can change what the statistical
/// analysis returns: this command writes dimensions the statistical bundle
/// never reads.
#[tauri::command]
pub(crate) async fn run_ai_analysis(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    force: Option<bool>,
    tier: Option<String>,
) -> Result<AiAnalysis, String> {
    let force = force.unwrap_or(false);
    let tier = tier.unwrap_or_else(|| "quick".to_string());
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
        let specs = match tier.as_str() {
            "quick" => quick_specs(&doc)?,
            "deep" => deep_specs(&doc)?,
            other => return Err(format!("未知 AI 档位: {other}（可用：quick / deep）")),
        };
        let mut cached: Vec<Option<AiTask>> = Vec::with_capacity(specs.len());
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
    // Every task goes out at once: the Quick tier's ~20 s is one round trip,
    // and the Deep tier's eight are eight round trips in parallel, each with
    // its own timeout and verdict. Each branch emits as its own task settles;
    // results map back by dimension, so completion order cannot matter.
    let count = specs.len();
    let mut set = tokio::task::JoinSet::new();
    for (spec, cached) in specs.into_iter().zip(cached) {
        let config = Arc::clone(&config);
        let app = app.clone();
        set.spawn(async move { run_task(config, app, &spec, cached).await });
    }
    let mut results: Vec<(&'static str, Option<AiTask>)> = Vec::with_capacity(count);
    while let Some(joined) = set.join_next().await {
        let (dimension, task) = joined.map_err(|e| format!("AI 任务线程失败：{e}"))?;
        results.push((dimension, Some(task)));
    }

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

/// The AI tier as it stands in the cache — read-only, never outbound.
///
/// The compare view reads the two books' 文风描述 through this path: 对比绝不
/// 出网, a book that never generated one simply shows `None` and the page
/// renders 「未生成」. A Deep-tier read simply finds no rows in the five extra
/// dimensions on a machine that only ever ran Quick.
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
    let mut results = Vec::with_capacity(ALL_DIMENSIONS.len());
    for dimension in ALL_DIMENSIONS {
        results.push((dimension, cached_task(conn, pid, dimension, &input_hash)?));
    }
    bundle_from(results)
}

/// One task end to end: run (or reuse) it, then announce it. The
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
    let mut char_ai = None;
    let mut conflict_ai = None;
    let mut plotline_ai = None;
    let mut advice_ai = None;
    let mut concerns_ai = None;
    for (dimension, task) in results {
        match dimension {
            D_VOICE_AI => voice_ai = task,
            D_ARC_AI => arc_ai = task,
            D_THEME_AI => theme_ai = task,
            D_CHAR_AI => char_ai = task,
            D_CONFLICT_AI => conflict_ai = task,
            D_PLOTLINE_AI => plotline_ai = task,
            D_ADVICE_AI => advice_ai = task,
            D_CONCERNS_AI => concerns_ai = task,
            other => return Err(format!("未知 AI 维度: {other}")),
        }
    }
    Ok(AiAnalysis {
        voice_ai,
        arc_ai,
        theme_ai,
        char_ai,
        conflict_ai,
        plotline_ai,
        advice_ai,
        concerns_ai,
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
    fn the_deep_dimensions_land_in_their_own_fields_too() {
        // Same mapping, eight dimensions: a Deep-tier cache read must not
        // drop any of the five extra verdicts on the floor.
        let mut results: Vec<(&'static str, Option<AiTask>)> =
            ALL_DIMENSIONS.iter().map(|d| (*d, None)).collect();
        results[3] = (D_CHAR_AI, Some(ok_task()));
        results[7] = (D_CONCERNS_AI, Some(AiTask::Skipped { reason: "r".into() }));
        let bundle = bundle_from(results).unwrap();
        assert!(matches!(bundle.char_ai, Some(AiTask::Ok { .. })));
        assert!(matches!(bundle.concerns_ai, Some(AiTask::Skipped { .. })));
        assert!(bundle.conflict_ai.is_none());
        assert!(bundle.advice_ai.is_none());
    }

    #[test]
    fn the_quick_three_are_the_first_three_of_eight() {
        // 档位切换不能错位：Deep 是 Quick 三个任务加五个，顺序同一套。
        assert_eq!(
            &ALL_DIMENSIONS[..3],
            &[D_VOICE_AI, D_ARC_AI, D_THEME_AI]
        );
        assert_eq!(ALL_DIMENSIONS.len(), 8);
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
