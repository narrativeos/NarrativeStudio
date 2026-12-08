//! studio-pipeline: the orchestration layer both faces share.
//!
//! LangFixer's shape — engine crates under a desktop face and an API server
//! face — needs exactly one seam here: every orchestration step that reads
//! or writes the database, split so the caller controls when the storage lock
//! is held. Each pipeline answers in phases:
//!
//! - **prepare** — under the storage lock: config, document, input hash,
//!   cached verdicts. Everything the run needs, moved out.
//! - **execute** — no storage: pure computation or network, as long as it
//!   takes. The desktop face emits progress here; the API face passes a no-op.
//! - **persist** — under the storage lock again: ok/skipped verdicts only.
//!
//! Both faces call these same phases, so 同库同哈希 holds by construction: a
//! result computed by either face is byte-identical to what the other reads,
//! because the cache semantics live in exactly one place.

pub mod ai;
pub mod analysis;
pub mod import;
pub mod report;

pub use ai::{
    bundle_from, cached_ai_bundle, cached_task, deep_specs, execute_ai_tasks, get_ai_analysis,
    persist_ai_results, prepare_ai, quick_specs, run_one_task, task_status, AiAnalysis,
    AiPrepared, AiTask, TaskSpec, AI_TIER, ALL_DIMENSIONS, D_ADVICE_AI, D_ARC_AI, D_CHAR_AI,
    D_CONCERNS_AI, D_CONFLICT_AI, D_PLOTLINE_AI, D_THEME_AI, D_VOICE_AI,
};
pub use analysis::{
    compute_analysis, load_project_document, persist_analysis, prepare_analysis, Prepared,
    ProjectAnalysis,
};
pub use import::import_text_file;