//! The T2 LLM tier as the Tauri surface: `run_ai_analysis` / `get_ai_analysis`
//! commands plus the `ai-progress` event shape. The orchestration itself —
//! eight dimensions, specs, cache, parallel execution — lives in
//! [`studio_pipeline::ai`], shared with the API-server face; what stays here
//! is the desktop shell: storage-lock timing and Tauri event emission.
//!
//! 铁律 unchanged: an AI answer is a description, not a measurement — it
//! enters no score and no checklist, and every answer is tagged
//! `ok | skipped | error`.

use serde::Serialize;
use studio_pipeline::{
    self, execute_ai_tasks, get_ai_analysis as pipeline_get_ai_analysis, persist_ai_results,
    prepare_ai,
};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::AppState;

// The types ride along from the pipeline so existing call sites
// (`crate::commands::ai::{AiTask, cached_ai_bundle}`) keep their paths.
use studio_pipeline::AiAnalysis;

pub(crate) use studio_pipeline::cached_ai_bundle;

/// Progress events for the tasks, in the shape `import-progress` uses.
#[derive(Clone, Serialize)]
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

    let prepared = {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        prepare_ai(&conn, pid, force, &tier)?
    };

    // The awaits below must not hold the storage lock, or the whole app waits
    // on the LLM: every task settles through this callback, which turns each
    // into the `ai-progress` event the page streams on.
    let app_emit = app.clone();
    let results = execute_ai_tasks(&prepared, move |task: &str, dimension: &str, status: &str| {
        let _ = app_emit.emit(
            "ai-progress",
            AiProgress::Task {
                task: task.to_string(),
                dimension: dimension.to_string(),
                status: status.to_string(),
            },
        );
    })
    .await?;

    // Persist in one short lock: ok and skipped verdicts stay, errors do not.
    {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        persist_ai_results(&conn, pid, &prepared.input_hash, &results)?;
    }

    let _ = app.emit("ai-progress", AiProgress::Done);
    studio_pipeline::bundle_from(
        results
            .into_iter()
            .map(|(dimension, task)| (dimension, Some(task)))
            .collect(),
    )
}

/// The AI tier as it stands in the cache — read-only, never outbound. 对比绝不
/// 出网：没生成过的书就是 `None`，页面渲染「未生成」。
#[tauri::command]
pub(crate) fn get_ai_analysis(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<AiAnalysis, String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    pipeline_get_ai_analysis(&conn, pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_pipeline::AiTask;
    use studio_pipeline::{ALL_DIMENSIONS, D_CHAR_AI, D_CONCERNS_AI, D_THEME_AI};

    fn ok_task() -> AiTask {
        AiTask::Ok {
            text: "长句为主，逗号密集。".to_string(),
            model: "m".to_string(),
            prompt_version: studio_analysis::AI_PROMPT_VERSION.to_string(),
            generated_at: "2026-01-01T00:00:00Z".to_string(),
            usage: None,
        }
    }

    #[test]
    fn the_shell_maps_tasks_back_by_dimension() {
        // 命令把执行相位的结果映射回 bundle——维度顺序错了任务就落错面板。
        let results = vec![
            ("voice-ai", Some(ok_task())),
            ("arc-ai", None),
            (D_THEME_AI, Some(AiTask::Skipped { reason: "r".into() })),
        ];
        let bundle = studio_pipeline::bundle_from(results).unwrap();
        assert!(matches!(bundle.voice_ai, Some(AiTask::Ok { .. })));
        assert!(bundle.arc_ai.is_none());
        assert!(matches!(bundle.theme_ai, Some(AiTask::Skipped { .. })));
    }

    #[test]
    fn the_pipeline_dimensions_are_the_eight_we_bill() {
        assert_eq!(ALL_DIMENSIONS.len(), 8);
        assert!(ALL_DIMENSIONS.contains(&D_CHAR_AI));
        assert!(ALL_DIMENSIONS.contains(&D_CONCERNS_AI));
    }

    /// 端到端验收：真库真端点八任务全落地。
    ///
    /// 跑法（默认 ignored，不吃日常 CI 时间）：
    ///   cargo test -p studio-app --lib test_deep_tier_end_to_end -- --ignored --nocapture
    /// 加 `DEEP_E2E_FORCE=1` 环境变量则首轮忽略缓存全部重新出网（换端点/
    /// 模型后重写八维描述用），后续轮次回到缓存感知只补缺的维度。
    /// 前提：端点可达（设置页配的那个），应用本体没开着（否则锁库）。
    #[allow(unused_imports)]
    use studio_pipeline::load_project_document;

    #[tokio::test]
    #[ignore]
    async fn test_deep_tier_end_to_end() {
        use studio_storage::run_migrations;

        let mut db = std::path::PathBuf::from(
            std::env::var("HOME").expect("HOME"),
        );
        db.push("Library/Application Support/com.narrativeos.studio");
        db.push("narrative_studio.duckdb");
        let conn = duckdb::Connection::open(&db).expect("open app database");
        run_migrations(&conn).expect("migrations");

        // 端点配置不写死在测试里：读的就是设置页存的那份（用户可能换过）。
        let config = studio_llm::require_config(&conn).expect("config");
        println!("端点 {} · 模型 {}", config.endpoint, config.model);

        // 真库里的真项目：任选一个，八个任务都跑它的文档。
        let projects = studio_storage::list(&conn).expect("projects");
        assert!(!projects.is_empty(), "库里至少有一个项目");
        let project = projects
            .iter()
            .max_by_key(|p| p.created_at)
            .expect("latest project");
        let pid = project.project_id;
        println!("项目：{} ({})", project.name, pid);

        let doc = load_project_document(&conn, pid).expect("load document");
        let specs: Vec<studio_pipeline::TaskSpec> =
            studio_pipeline::deep_specs(&doc).expect("deep specs");
        assert_eq!(specs.len(), 8, "Deep 档恰好八个任务");
        println!("\n文档 {} 字，八任务 prompt 就绪：", doc.total_char_count);

        // 与命令同一条口径：prepare → execute → persist。首轮 force 与否由
        // DEEP_E2E_FORCE 决定；之后各轮缓存感知，只补缺的维度——这正是设置页
        // 「重试」按钮的语义，多跑到八维全落地为止。
        let force_first = std::env::var("DEEP_E2E_FORCE").is_ok();
        let mut all: Vec<(&'static str, AiTask)> = Vec::new();
        for attempt in 1..=8 {
            let force = force_first && attempt == 1;
            let prepared =
                studio_pipeline::prepare_ai(&conn, pid, force, "deep").expect("prepare");
            let results = studio_pipeline::execute_ai_tasks(&prepared, |_task, _dim, _status| {})
                .await
                .expect("execute");
            studio_pipeline::persist_ai_results(&conn, pid, &prepared.input_hash, &results)
                .expect("persist");
            for (dimension, task) in results {
                if let Some(slot) = all.iter_mut().find(|(d, _)| *d == dimension) {
                    *slot = (dimension, task);
                } else {
                    all.push((dimension, task));
                }
            }
            let bundle = cached_ai_bundle(&conn, pid).expect("bundle");
            let landed = [
                bundle.voice_ai.is_some() as usize,
                bundle.arc_ai.is_some() as usize,
                bundle.theme_ai.is_some() as usize,
                bundle.char_ai.is_some() as usize,
                bundle.conflict_ai.is_some() as usize,
                bundle.plotline_ai.is_some() as usize,
                bundle.advice_ai.is_some() as usize,
                bundle.concerns_ai.is_some() as usize,
            ]
            .iter()
            .sum::<usize>();
            println!(
                "第 {attempt} 轮{}：{}/8 维已落地",
                if force && attempt == 1 { "（force 重写）" } else { "" },
                landed
            );
            if landed == 8 {
                break;
            }
            assert!(attempt < 8, "八轮之后仍有任务未落地，端点太慢或失败面太大");
        }
        all.sort_by_key(|(dimension, _)| {
            studio_pipeline::ALL_DIMENSIONS
                .iter()
                .position(|d| d == dimension)
                .unwrap()
        });

        println!("\n维度             状态       内容摘要");
        println!("------------------------------------------------------------------------");
        for (dimension, task) in &all {
            let (status, summary) = match task {
                AiTask::Ok {
                    text,
                    model,
                    prompt_version,
                    generated_at,
                    usage,
                } => (
                    "ok",
                    format!(
                        "{} 字 · {model} · {prompt_version} · {generated_at} · 用量 {}",
                        text.chars().count(),
                        usage.map_or_else(
                            || "端点未报".to_string(),
                            |u| format!("{}+{} tokens", u.prompt_tokens, u.completion_tokens),
                        ),
                    ),
                ),
                AiTask::Skipped { reason } => ("skipped", reason.clone()),
                AiTask::Error { message } => ("error", message.clone()),
            };
            println!("{dimension:<15} {status:<10} {summary}");
            assert!(!matches!(task, AiTask::Error { .. }), "{dimension} 未落地");
        }
        println!("\n八任务全部验收：真端点出网、真库落盘、读回一致。");

        // R1 的测量产物：分档 token 合计——Quick 三任务与 Deep 八任务
        // 各是多少，回填 §6.5.4 的预估列用。
        let QUICK = [
            studio_pipeline::D_VOICE_AI,
            studio_pipeline::D_ARC_AI,
            studio_pipeline::D_THEME_AI,
        ];
        let mut quick = (0u64, 0u64);
        let mut deep = (0u64, 0u64);
        for (dimension, task) in &all {
            if let AiTask::Ok { usage: Some(u), .. } = task {
                let acc = if QUICK.contains(dimension) { &mut quick } else { &mut deep };
                acc.0 += u.prompt_tokens;
                acc.1 += u.completion_tokens;
            }
        }
        println!(
            "用量合计：Quick 三任务 {}+{} tokens · Deep 另五任务 {}+{} tokens · Deep 全八 {}+{} tokens",
            quick.0, quick.1, deep.0, deep.1,
            quick.0 + deep.0, quick.1 + deep.1
        );
    }
}