//! 报告侧的共享层：AI 描述行、分析 → 视图模型投影、整份报告的渲染。
//!
//! 这一层不碰存储：两面各自决定锁时机（桌面走 `analyze_project_inner` 的
//! 相位，API 面走同样的相位），拿到 `ProjectAnalysis` 与 `AiAnalysis` 之后
//! 在这里合成同一份 Markdown——同库同哈希，两面导出的文件逐字节一致。

use studio_report::{render_markdown, AiTaskReport, CompareProject, CurvePoint, ReportInput};

use crate::ai::{AiAnalysis, AiTask};
use crate::analysis::ProjectAnalysis;

/// A cached description only when the task actually wrote one: never-run,
/// skipped and errored all come out as nothing to hand to the file, and the
/// file prints 未生成 for all three — same as the page.
pub fn ok_description(task: Option<AiTask>) -> Option<String> {
    match task {
        Some(AiTask::Ok { text, .. }) => Some(text),
        _ => None,
    }
}

/// The eight cached AI verdicts as report rows. Only tasks with something to
/// say produce a row: an Error verdict is omitted (its message may name the
/// endpoint) and the section falls back to 「未生成」, so a report never
/// blames the user for an endpoint failure and never leaks configuration.
/// Deep 五维在 Quick 档缓存里不存在，`None` 自然落进「未生成」。
pub fn ai_report_tasks(bundle: &AiAnalysis) -> Vec<AiTaskReport> {
    let tasks = [
        ("文风描述", &bundle.voice_ai),
        ("叙事弧线", &bundle.arc_ai),
        ("主题提取", &bundle.theme_ai),
        ("角色弧线", &bundle.char_ai),
        ("冲突分析", &bundle.conflict_ai),
        ("情节线提取", &bundle.plotline_ai),
        ("关键建议", &bundle.advice_ai),
        ("关注点", &bundle.concerns_ai),
    ];
    let mut out = Vec::with_capacity(tasks.len());
    for (name, task) in tasks {
        let Some(task) = task.as_ref() else { continue };
        let row = match task {
            AiTask::Ok {
                text,
                model,
                prompt_version,
                generated_at,
                ..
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

/// 单项目报告：标题 + 生成时间 + Markdown，一次渲染齐。
pub fn render_project_report(
    analysis: &ProjectAnalysis,
    ai: &AiAnalysis,
) -> (String, chrono::DateTime<chrono::Utc>, String) {
    let title = format!("{} 分析报告", analysis.name);
    let created_at = chrono::Utc::now();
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
        ai: ai_report_tasks(ai),
        checklist: &analysis.checklist,
        assessment: &analysis.assessment,
    });
    (title, created_at, markdown)
}

/// The analysis → view-model projection the compare renderer asks for: only
/// the fields the Compare page actually shows, read straight from the struct.
pub fn compare_entry(a: &ProjectAnalysis) -> CompareProject<'_> {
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
        // Filled by the caller from the AI cache via `ok_description`, never
        // here: the descriptions live outside the statistical analysis on purpose.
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