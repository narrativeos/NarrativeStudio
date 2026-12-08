//! Report generation, Markdown and print-HTML export, and the Knowsphere
//! export — the machine-readable product consumed by NarratSphere.

use serde::Serialize;
use studio_report::{
    render_compare_markdown, render_html, render_knowsphere, render_markdown, render_pdf,
    AiTaskReport, CompareInput, CompareProject, CurvePoint, KnowsphereInput, ReportInput,
};
use studio_storage::{
    entity_stats_for_project, get_report, mark_exported, save_report, StoredReport,
};
use tauri::State;
use uuid::Uuid;

use crate::commands::ai::{cached_ai_bundle, AiTask};
use crate::commands::analyze::analyze_project_inner;
use crate::AppState;

/// A generated report: metadata plus the rendered Markdown, so the UI can name
/// the file sensibly and show what it is about to save.
#[derive(Debug, Clone, Serialize)]
pub struct ReportMeta {
    pub report_id: String,
    pub project_id: String,
    pub title: String,
    pub created_at: String,
    pub markdown: String,
    pub exported_path: Option<String>,
}

/// A cached description only when the task actually wrote one: never-run,
/// skipped and errored all come out as nothing to hand to the file, and the
/// file prints 未生成 for all three — same as the page.
fn ok_description(task: Option<AiTask>) -> Option<String> {
    match task {
        Some(AiTask::Ok { text, .. }) => Some(text),
        _ => None,
    }
}

/// The cached AI verdicts as report rows. Only tasks with something to say
/// produce a row: an Error verdict is omitted (its message may name the
/// endpoint) and the section falls back to 「未生成」, so a report never
/// blames the user for an endpoint failure and never leaks configuration.
fn ai_report_tasks(bundle: &crate::commands::ai::AiAnalysis) -> Vec<AiTaskReport> {
    use crate::commands::ai::AiTask;
    let tasks = [
        ("文风描述", &bundle.voice_ai),
        ("叙事弧线", &bundle.arc_ai),
        ("主题提取", &bundle.theme_ai),
    ];
    let mut out = Vec::with_capacity(3);
    for (name, task) in tasks {
        let Some(task) = task.as_ref() else { continue };
        let row = match task {
            AiTask::Ok {
                text,
                model,
                prompt_version,
                generated_at,
            } => AiTaskReport {
                name: name.to_string(),
                text: Some(text.clone()),
                attribution: Some(format!("{model} · {generated_at} · {prompt_version}")),
                reason: None,
            },
            AiTask::Skipped { reason } => AiTaskReport {
                name: name.to_string(),
                text: None,
                attribution: None,
                reason: Some(reason.clone()),
            },
            AiTask::Error { .. } => AiTaskReport {
                name: name.to_string(),
                text: None,
                attribution: None,
                reason: None,
            },
        };
        out.push(row);
    }
    out
}

/// Build the Markdown report for a project and store it.
///
/// The numbers come from [`analyze_project_inner`], i.e. from the cache when it is
/// valid: a report always matches what the analysis page shows, and generating one
/// never pays for a recompute the UI already triggered.
#[tauri::command]
pub(crate) async fn report_generate(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ReportMeta, String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let analysis =
        analyze_project_inner(&state, &project_id, false).map(|(analysis, _)| analysis)?;

    let title = format!("{} 分析报告", analysis.name);
    let created_at = chrono::Utc::now();
    // AI rows ride the cache only, read under one short lock; the analysis
    // above already released the connection, so this cannot deadlock against it.
    let ai = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        ai_report_tasks(&cached_ai_bundle(&storage.conn, pid)?)
    };
    let markdown = render_markdown(&ReportInput {
        project_name: &analysis.name,
        generated_at: created_at,
        t0: &analysis.t0,
        t1: &analysis.t1,
        plot: &analysis.plot,
        pacing: &analysis.pacing,
        conflict: &analysis.conflict,
        theme: &analysis.theme,
        setting: &analysis.setting,
        cliche: &analysis.cliche,
        dialogue: &analysis.dialogue,
        explicit: &analysis.explicit,
        structure: &analysis.structure,
        timeline: &analysis.timeline,
        voice: &analysis.voice,
        ai,
        checklist: &analysis.checklist,
        assessment: &analysis.assessment,
    });

    let report = StoredReport {
        report_id: Uuid::new_v4(),
        project_id: pid,
        title: Some(title.clone()),
        markdown: markdown.clone(),
        exported_path: None,
        created_at,
    };
    // The connection is only taken after the analysis above released it, so
    // generating a report cannot deadlock against the analysis path.
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    save_report(&storage.conn, &report).map_err(|e| e.to_string())?;

    Ok(ReportMeta {
        report_id: report.report_id.to_string(),
        project_id: pid.to_string(),
        title,
        created_at: created_at.to_rfc3339(),
        markdown,
        exported_path: None,
    })
}

/// Write a stored report to the path the user picked, then remember that path.
///
/// The file is written here rather than through the frontend FS plugin on purpose:
/// the dialog only needs to hand back a path, and no filesystem scope has to be
/// granted to the webview.
#[tauri::command]
pub(crate) async fn report_export(
    state: State<'_, AppState>,
    report_id: String,
    path: String,
) -> Result<String, String> {
    let rid = Uuid::parse_str(&report_id).map_err(|e| e.to_string())?;
    let markdown = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        get_report(&storage.conn, rid)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("报告不存在：{report_id}"))?
            .markdown
    };

    std::fs::write(&path, markdown).map_err(|e| format!("写入报告失败：{e}"))?;

    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    mark_exported(&storage.conn, rid, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Write the print-ready HTML of a stored report — the file the user prints to
/// PDF.
///
/// The HTML is rendered from the **stored Markdown** rather than stored beside
/// it: `render_html` is a pure function of that text, so a second column would
/// only be a second copy that can rot. The numbers in the printed file are
/// therefore still the ones persisted when the report was generated — printing
/// after a re-analysis cannot quietly pick up new ones.
#[tauri::command]
pub(crate) async fn report_export_html(
    state: State<'_, AppState>,
    report_id: String,
    path: String,
) -> Result<String, String> {
    let rid = Uuid::parse_str(&report_id).map_err(|e| e.to_string())?;
    let markdown = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        get_report(&storage.conn, rid)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("报告不存在：{report_id}"))?
            .markdown
    };

    std::fs::write(&path, render_html(&markdown)).map_err(|e| format!("写入报告失败：{e}"))?;

    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    mark_exported(&storage.conn, rid, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Write a real PDF of a stored report — typeset by typst, so the export is
/// one click with no browser and no print dialog. Latin glyphs come from the
/// embedded fonts; CJK glyphs fall back to a CJK-capable system font.
///
/// Like `report_export_html` the PDF is rendered from the **stored Markdown**:
/// one wording, one set of numbers, whatever format the user picks. The
/// typesetting runs on the blocking pool because compiling a document is CPU
/// work, not I/O.
#[tauri::command]
pub(crate) async fn report_export_pdf(
    state: State<'_, AppState>,
    report_id: String,
    path: String,
) -> Result<String, String> {
    let rid = Uuid::parse_str(&report_id).map_err(|e| e.to_string())?;
    let markdown = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        get_report(&storage.conn, rid)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("报告不存在：{report_id}"))?
            .markdown
    };

    let bytes = tauri::async_runtime::spawn_blocking(move || render_pdf(&markdown))
        .await
        .map_err(|e| format!("PDF 排版任务失败：{e}"))?
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("写入报告失败：{e}"))?;

    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    mark_exported(&storage.conn, rid, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Write a `.knowsphere.json` file for a project — the export consumed by
/// NarratSphere.
///
/// The analysis comes from the same cache the analysis page reads, so the
/// file matches what the user saw; entity nodes carry registry-issued stable
/// ids so a re-export merges into hand-edited knowledge spheres by identity.
/// The document is validated against the schema contract *before* anything is
/// written: NarratSphere never receives a file this side already knows is
/// broken.
#[tauri::command]
pub(crate) async fn export_knowsphere(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<String, String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    // The analysis already reads the document and computes its content hash,
    // so it returns the hash: this command no longer reads and hashes the
    // whole document a second time just to stamp the export.
    let (analysis, source_hash) = analyze_project_inner(&state, &project_id, false)?;

    // Entity identities come straight from the database.
    let entities = {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        entity_stats_for_project(&storage.conn, pid).map_err(|e| e.to_string())?
    };

    let doc = render_knowsphere(&KnowsphereInput {
        project_name: &analysis.name,
        project_id: &project_id,
        generated_at: chrono::Utc::now(),
        source_hash: &source_hash,
        t1: &analysis.t1,
        plot: &analysis.plot,
        theme: &analysis.theme,
        setting: &analysis.setting,
        timeline: &analysis.timeline,
        assessment: &analysis.assessment,
        entities: &entities,
    })
    .map_err(|e| e.to_string())?;

    let issues = doc.validate();
    if !issues.is_empty() {
        return Err(format!(
            "知识球导出未通过 schema 自检，已停止写入：\n{}",
            issues.join("\n")
        ));
    }

    std::fs::write(&path, doc.serialize()).map_err(|e| format!("写入知识球文件失败：{e}"))?;
    Ok(path)
}

/// A generated comparison: enough for the UI to name the file sensibly and
/// show what it is about to save.
#[derive(Debug, Clone, Serialize)]
pub struct CompareReportMeta {
    pub title: String,
    pub markdown: String,
}

/// Generate the Markdown of a cross-project comparison.
///
/// Not persisted: the reports table belongs to one project, and a comparison
/// is a view over several. The numbers come from the same cached analyses the
/// Compare page reads, so the file matches the screen; a project that cannot
/// be analyzed is named inside the file rather than silently dropped, and
/// fewer than two usable analyses is an error, not a one-column report.
#[tauri::command]
pub(crate) async fn compare_report_generate(
    state: State<'_, AppState>,
    project_ids: Vec<String>,
) -> Result<CompareReportMeta, String> {
    let mut analyses = Vec::new();
    let mut pids = Vec::new();
    let mut failed = Vec::new();
    for id in &project_ids {
        match analyze_project_inner(&state, id, false) {
            Ok((analysis, _)) => {
                pids.push(Uuid::parse_str(id).map_err(|e| e.to_string())?);
                analyses.push(analysis);
            }
            Err(e) => failed.push(format!("{id}：{e}")),
        }
    }
    if analyses.len() < 2 {
        return Err("至少需要两个项目分析成功才能生成对比报告".into());
    }
    let generated_at = chrono::Utc::now();
    let mut projects: Vec<_> = analyses.iter().map(compare_entry).collect();
    // The AI descriptions ride along under one lock: cache-read only — a
    // comparison never puts text on the wire. One cache read per book: the
    // bundle carries all three verdicts, and only what actually landed
    // travels into the file. A book that never generated stays None and
    // prints 未生成, matching what the Compare page shows.
    {
        let storage = state.storage.lock().map_err(|e| e.to_string())?;
        for (pid, project) in pids.iter().zip(projects.iter_mut()) {
            let bundle = cached_ai_bundle(&storage.conn, *pid)?;
            project.voice_ai = ok_description(bundle.voice_ai);
            project.arc_ai = ok_description(bundle.arc_ai);
            project.theme_ai = ok_description(bundle.theme_ai);
            project.char_ai = ok_description(bundle.char_ai);
            project.conflict_ai = ok_description(bundle.conflict_ai);
            project.plotline_ai = ok_description(bundle.plotline_ai);
            project.advice_ai = ok_description(bundle.advice_ai);
            project.concerns_ai = ok_description(bundle.concerns_ai);
        }
    }
    let markdown = render_compare_markdown(&CompareInput {
        generated_at,
        projects,
        failed,
    });
    Ok(CompareReportMeta {
        title: format!("多项目对比报告 {}", generated_at.format("%Y-%m-%d")),
        markdown,
    })
}

/// The analysis → view-model projection the compare renderer asks for: only
/// the fields the Compare page actually shows, read straight from the struct.
fn compare_entry(a: &crate::commands::analyze::ProjectAnalysis) -> CompareProject<'_> {
    CompareProject {
        name: &a.name,
        measured: a.t0.token_source != "none",
        word_count: a.t0.word_count,
        punctuation_count: a.t0.punctuation_count as u64,
        block_count: a.t0.block_count as u64,
        section_count: a.t1.section_count as u64,
        entities: a.t0.entity_counts.iter().map(|(_, c)| *c as u64).sum(),
        entities_measured: a.setting.places_measured,
        noun_signals: a.t0.noun_signal_count as u64,
        avg_sentence_length: a.t0.avg_sentence_length,
        sentence_cv: a.voice.sentence_cv,
        clauses_per_sentence: a.voice.clauses_per_sentence,
        first_share: a.voice.pronouns.first_share,
        dialogue_share: a.dialogue.dialogue_share,
        longest_dialogue_unit: a.dialogue.longest_unit,
        cliche_hits: a.cliche.total_hits,
        conflict_density: a.conflict.density,
        tension_stdev: a.pacing.tension_stdev,
        pace_score: a.pacing.pace_score,
        coherence_score: a.plot.coherence_score,
        env_density: a.setting.env_density,
        dialogue_units: a.dialogue.unit_count,
        quoted_units: a.dialogue.quoted_units,
        dash_units: a.dialogue.dash_units,
        avg_unit_chars: a.dialogue.avg_unit_chars,
        cliche_distinct: a.cliche.distinct_phrases,
        conflict_hits: a.conflict.total_hits,
        conflict_peak_position: a.conflict.peak_position,
        scene_count: a.setting.scene_count,
        recurring_places: a.setting.recurring_places,
        recurring_measured: a.setting.places_measured,
        unanchored_share: a.setting.unanchored_share,
        thread_count: a.plot.thread_count,
        turning_points: a.plot.turning_points.len() as u32,
        explicit_hits: a.explicit.total_hits,
        structure_model: a
            .structure
            .models
            .iter()
            .min_by_key(|m| (m.missing, m.displaced, std::cmp::Reverse(m.found)))
            .map(|m| format!("{}（{}）", m.model, m.fit))
            .unwrap_or_else(|| "未测量".into()),
        structure_landmarks: a.structure.landmarks.len() as u32,
        structure_acts: a.structure.acts.len() as u32,
        structure_turns: a.structure.turn_count,
        structure_issues: a.structure.issues.len() as u32,
        timeline_markers: a.timeline.absolute_count
            + a.timeline.partial_count
            + a.timeline.relative_count
            + a.timeline.vague_count,
        timeline_vague: a.timeline.vague_count,
        timeline_span_days: a.timeline.span_days,
        backsteps: a.timeline.backsteps.len() as u32,
        jumps: a.timeline.jumps.len() as u32,
        themes: a
            .theme
            .themes
            .iter()
            .map(|t| (t.term.clone(), t.mentions))
            .collect(),
        cliche_phrases: a
            .cliche
            .phrases
            .iter()
            .map(|p| (p.phrase.clone(), p.count))
            .collect(),
        explicit_terms: a
            .explicit
            .terms
            .iter()
            .map(|t| (t.term.clone(), t.count))
            .collect(),
        pacing_curve: a
            .pacing
            .points
            .iter()
            .map(|c| CurvePoint {
                char_count: c.char_count,
                value: c.tension,
            })
            .collect(),
        dialogue_curve: a
            .dialogue
            .points
            .iter()
            .map(|c| CurvePoint {
                char_count: c.char_count,
                value: c.share,
            })
            .collect(),
        conflict_curve: a
            .conflict
            .points
            .iter()
            .map(|c| CurvePoint {
                char_count: c.char_count,
                value: c.intensity,
            })
            .collect(),
        overall: a.assessment.overall,
        dimensions: a
            .assessment
            .dimensions
            .iter()
            .map(|d| (d.key.clone(), d.label.clone(), d.score))
            .collect(),
        top_words: a.t0.top_words.clone(),
        top_punctuation: a.t0.top_punctuation.clone(),
        // Filled by compare_report_generate from the AI cache, never here:
        // the descriptions live outside the statistical analysis on purpose.
        voice_ai: None,
        arc_ai: None,
        theme_ai: None,
        char_ai: None,
        conflict_ai: None,
        plotline_ai: None,
        advice_ai: None,
        concerns_ai: None,
    }
}

/// Write plain text the UI already rendered — the save step for products that
/// are not persisted reports, like the comparison Markdown.
#[tauri::command]
pub(crate) async fn write_text_file(path: String, contents: String) -> Result<String, String> {
    std::fs::write(&path, contents).map_err(|e| format!("写入文件失败：{e}"))?;
    Ok(path)
}

/// Lay out Markdown as a PDF and write it — the PDF save step for products
/// that are not persisted reports, like the comparison report.
///
/// The typesetting is the same `render_pdf` the single-project export uses,
/// so a comparison PDF looks like any other report; it runs on the blocking
/// pool because typst compilation is the heaviest thing this app does.
#[tauri::command]
pub(crate) async fn write_pdf_file(path: String, markdown: String) -> Result<String, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || render_pdf(&markdown))
        .await
        .map_err(|e| format!("PDF 排版任务失败：{e}"))?
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("写入 PDF 失败：{e}"))?;
    Ok(path)
}
