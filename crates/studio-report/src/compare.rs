//! Markdown rendering for the multi-project comparison report.
//!
//! Same contract as [`crate::render_markdown`]: a pure function of its input,
//! so the file always matches the Compare page and can be tested against
//! expected strings. The input is a small view model rather than the analysis
//! structs — the page already knows which numbers it compares, and the
//! renderer should not re-derive which fields those are.

use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

/// One segment of a dimension curve, as the Compare page overlays them.
#[derive(Debug, Clone, Default)]
pub struct CurvePoint {
    pub char_count: u64,
    /// On the curve's own scale: 0-100 for tension and conflict, 0-1 for
    /// the dialogue share. The table says which one it is printing.
    pub value: f64,
}

/// One project's compared numbers, exactly as the Compare page shows them.
#[derive(Debug, Clone, Default)]
pub struct CompareProject<'a> {
    pub name: &'a str,
    /// False on a text-only import: word-level counts are gaps in the input,
    /// not measurements, and must not print as counts.
    pub measured: bool,
    pub word_count: u64,
    pub punctuation_count: u64,
    pub block_count: u64,
    pub section_count: u64,
    pub entities: u64,
    pub entities_measured: bool,
    pub noun_signals: u64,
    pub avg_sentence_length: f64,
    pub sentence_cv: f64,
    pub clauses_per_sentence: f64,
    pub first_share: f64,
    // The narrative group the page's 叙事 rows show: what the story is made
    // of, not how it is written.
    pub dialogue_share: f64,
    pub longest_dialogue_unit: u32,
    pub cliche_hits: u32,
    pub conflict_density: f64,
    pub tension_stdev: f64,
    pub pace_score: f64,
    pub coherence_score: f64,
    pub env_density: f64,
    pub dialogue_units: u32,
    pub quoted_units: u32,
    pub dash_units: u32,
    pub avg_unit_chars: f64,
    pub cliche_distinct: u32,
    pub conflict_hits: u32,
    pub conflict_peak_position: f64,
    pub scene_count: u32,
    pub recurring_places: u32,
    /// False when the project had no place vocabulary to count recurrence over.
    pub recurring_measured: bool,
    pub unanchored_share: f64,
    pub thread_count: u32,
    pub turning_points: u32,
    pub explicit_hits: u32,
    /// The best-fitting shape named with its fit in words — a verdict, not a
    /// count, so the export shows the words, no number to bar.
    pub structure_model: String,
    pub structure_landmarks: u32,
    pub structure_acts: u32,
    pub structure_turns: u32,
    pub structure_issues: u32,
    pub timeline_markers: u32,
    pub timeline_vague: u32,
    pub timeline_span_days: i64,
    pub backsteps: u32,
    pub jumps: u32,
    /// The other vocabularies with union tables, as `(label, count)`.
    pub themes: Vec<(String, u32)>,
    pub cliche_phrases: Vec<(String, u32)>,
    pub explicit_terms: Vec<(String, u32)>,
    /// The curves the page overlays, as raw segment points.
    pub pacing_curve: Vec<CurvePoint>,
    pub dialogue_curve: Vec<CurvePoint>,
    pub conflict_curve: Vec<CurvePoint>,
    pub overall: f64,
    /// The generated descriptions of this book, for the side-by-side sections:
    /// descriptions, never measurements, and cache-read only — a comparison
    /// never asks a model anything. `None` renders as 未生成.
    pub voice_ai: Option<String>,
    pub arc_ai: Option<String>,
    pub theme_ai: Option<String>,
    /// The five Deep-tier descriptions, same stance: cache-read only, `None`
    /// renders as 未生成. A Quick-only book has all five as `None`.
    pub char_ai: Option<String>,
    pub conflict_ai: Option<String>,
    pub plotline_ai: Option<String>,
    pub advice_ai: Option<String>,
    pub concerns_ai: Option<String>,
    /// `(key, label, score)` — keys align one project's dimensions to the
    /// first project's axes, the same way the overlaid radar aligns them.
    pub dimensions: Vec<(String, String, f64)>,
    pub top_words: Vec<(String, u32)>,
    pub top_punctuation: Vec<(String, u32)>,
}

#[derive(Debug, Clone, Default)]
pub struct CompareInput<'a> {
    pub generated_at: DateTime<Utc>,
    pub projects: Vec<CompareProject<'a>>,
    /// Projects that could not be analyzed, named, so the file says what the
    /// comparison is missing instead of quietly dropping it.
    pub failed: Vec<String>,
}

const MAX_WORDS: usize = 20;
const MAX_PUNCTUATION: usize = 12;
const MAX_THEMES: usize = 15;
const MAX_PHRASES: usize = 12;

/// Render the comparison report.
pub fn render_compare_markdown(input: &CompareInput) -> String {
    let mut out = String::new();
    out.push_str("# 多项目对比报告\n\n");
    out.push_str(&format!(
        "- 生成时间：{}\n",
        input.generated_at.format("%Y-%m-%d %H:%M UTC")
    ));
    let names: Vec<&str> = input.projects.iter().map(|p| p.name).collect();
    out.push_str(&format!("- 项目：{}\n\n", names.join("、")));
    if !input.failed.is_empty() {
        out.push_str(&format!(
            "> 以下项目未能完成分析，未纳入对比：{}\n\n",
            input.failed.join("；")
        ));
    }
    write_assessment(&mut out, &input.projects);
    write_metrics(&mut out, &input.projects);
    write_narrative(&mut out, &input.projects);
    write_structure(&mut out, &input.projects);
    write_curve(
        &mut out,
        "张力曲线",
        "按全书篇幅十分位取字符加权平均，与页面上的叠加曲线同一套对齐方式；“—”表示该段进度内无内容。",
        &input.projects,
        |p| &p.pacing_curve,
        |v| format!("{:.0}", v),
    );
    write_curve(
        &mut out,
        "对话占比曲线",
        "按全书篇幅十分位取字符加权平均；“—”表示该段进度内无内容。",
        &input.projects,
        |p| &p.dialogue_curve,
        |v| format!("{:.0}%", v * 100.0),
    );
    write_curve(
        &mut out,
        "冲突强度曲线",
        "按全书篇幅十分位取字符加权平均；“—”表示该段进度内无内容。",
        &input.projects,
        |p| &p.conflict_curve,
        |v| format!("{:.0}", v),
    );
    write_ai_sections(&mut out, &input.projects);
    write_union(
        &mut out,
        "高频词",
        MAX_WORDS,
        &input.projects,
        |p| &p.top_words,
        "计数来自各项目自己的高频词表；“—”表示该词未进入该项目的前列，并非没有使用。",
    );
    write_union(
        &mut out,
        "高频标点",
        MAX_PUNCTUATION,
        &input.projects,
        |p| &p.top_punctuation,
        "标点已从词频中分出单独统计；“—”表示该项目未报告此标点。",
    );
    write_union(
        &mut out,
        "主题（按提及次数）",
        MAX_THEMES,
        &input.projects,
        |p| &p.themes,
        "主题以各自最活跃的词命名；“—”表示该项目未识别出此主题。同一本书的不同版本之间，这一表最能读出改动。",
    );
    write_union(
        &mut out,
        "陈词短语",
        MAX_PHRASES,
        &input.projects,
        |p| &p.cliche_phrases,
        "计数为该短语在全文的出现次数；“—”表示该项目未报告此短语。",
    );
    write_union(
        &mut out,
        "直白用语",
        MAX_PHRASES,
        &input.projects,
        |p| &p.explicit_terms,
        "“—”表示该项目未报告此用语。",
    );
    out
}

/// The header cells every table shares: 指标/维度/词 plus one column per project.
fn header(first: &str, projects: &[CompareProject]) -> String {
    let mut row = format!("| {first} |");
    for p in projects {
        row.push_str(&format!(" {} |", esc(p.name)));
    }
    format!(
        "{row}\n| --- |{}|\n",
        vec!["---:"; projects.len()].join("|")
    )
}

fn write_assessment(out: &mut String, projects: &[CompareProject]) {
    out.push_str("## 综合评估\n\n");
    out.push_str(&header("维度", projects));
    let mut row = String::from("| 综合评分 |");
    for p in projects {
        row.push_str(&format!(" {:.1} |", p.overall));
    }
    out.push_str(&row);
    out.push('\n');
    // Axes come from the first project; every other one is aligned by key, so
    // a differing dimension set reads as a gap, not a shifted row.
    for (key, label, _) in &projects[0].dimensions {
        out.push_str(&format!("| {label} |"));
        for p in projects {
            match p.dimensions.iter().find(|(k, _, _)| k == key) {
                Some((_, _, score)) => out.push_str(&format!(" {:.1} |", score)),
                None => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    out.push('\n');
}

fn write_metrics(out: &mut String, projects: &[CompareProject]) {
    out.push_str("## 核心指标\n\n");
    out.push_str(&header("指标", projects));
    let ints = |get: fn(&CompareProject) -> u64| {
        projects.iter().map(|p| fmt_int(get(p))).collect::<Vec<_>>()
    };
    let measured_ints = |get: fn(&CompareProject) -> u64| {
        projects
            .iter()
            .map(|p| {
                if p.measured {
                    fmt_int(get(p))
                } else {
                    "未测量".into()
                }
            })
            .collect::<Vec<_>>()
    };
    let rows: Vec<(&str, Vec<String>)> = vec![
        ("词数", measured_ints(|p| p.word_count)),
        ("标点", measured_ints(|p| p.punctuation_count)),
        ("文本块", ints(|p| p.block_count)),
        ("段落数", ints(|p| p.section_count)),
        (
            "实体",
            projects
                .iter()
                .map(|p| {
                    if p.entities_measured {
                        fmt_int(p.entities)
                    } else {
                        "未测量".into()
                    }
                })
                .collect(),
        ),
        ("名词信号", ints(|p| p.noun_signals)),
        (
            "平均句长",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.avg_sentence_length))
                .collect(),
        ),
        (
            "句长离散",
            projects
                .iter()
                .map(|p| format!("{:.2}", p.sentence_cv))
                .collect(),
        ),
        (
            "每句子句数",
            projects
                .iter()
                .map(|p| format!("{:.2}", p.clauses_per_sentence))
                .collect(),
        ),
        (
            "第一人称占比",
            projects
                .iter()
                .map(|p| format!("{:.0}%", p.first_share * 100.0))
                .collect(),
        ),
    ];
    for (label, cells) in rows {
        out.push_str(&format!("| {label} |"));
        for cell in cells {
            out.push_str(&format!(" {cell} |"));
        }
        out.push('\n');
    }
    out.push('\n');
}

/// The narrative group, its own table like the page's own 叙事 group: these
/// measure what a story is made of, and mixing them into the core-metric
/// table would bury the 体量/笔法 rows the export started with.
fn write_narrative(out: &mut String, projects: &[CompareProject]) {
    out.push_str("## 叙事指标\n\n");
    out.push_str(&header("指标", projects));
    let rows: Vec<(&str, Vec<String>)> = vec![
        (
            "对话占比",
            projects
                .iter()
                .map(|p| format!("{:.0}%", p.dialogue_share * 100.0))
                .collect(),
        ),
        (
            "最长对话单元",
            projects
                .iter()
                .map(|p| fmt_int(p.longest_dialogue_unit as u64))
                .collect(),
        ),
        (
            "陈词命中",
            projects
                .iter()
                .map(|p| fmt_int(p.cliche_hits as u64))
                .collect(),
        ),
        (
            "冲突密度",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.conflict_density))
                .collect(),
        ),
        (
            "张力离散",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.tension_stdev))
                .collect(),
        ),
        (
            "节奏评分",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.pace_score))
                .collect(),
        ),
        (
            "剧情连贯",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.coherence_score))
                .collect(),
        ),
        (
            "场景密度",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.env_density))
                .collect(),
        ),
        (
            "对话单元数",
            projects
                .iter()
                .map(|p| fmt_int(p.dialogue_units as u64))
                .collect(),
        ),
        (
            "引号式对话单元",
            projects
                .iter()
                .map(|p| fmt_int(p.quoted_units as u64))
                .collect(),
        ),
        (
            "破折号式对话单元",
            projects
                .iter()
                .map(|p| fmt_int(p.dash_units as u64))
                .collect(),
        ),
        (
            "平均对话单元长度",
            projects
                .iter()
                .map(|p| format!("{:.1}", p.avg_unit_chars))
                .collect(),
        ),
        (
            "陈词短语种数",
            projects
                .iter()
                .map(|p| fmt_int(p.cliche_distinct as u64))
                .collect(),
        ),
        (
            "冲突总数",
            projects
                .iter()
                .map(|p| fmt_int(p.conflict_hits as u64))
                .collect(),
        ),
        (
            "冲突峰值位置",
            projects
                .iter()
                .map(|p| format!("{:.0}%", p.conflict_peak_position * 100.0))
                .collect(),
        ),
        (
            "场景数",
            projects
                .iter()
                .map(|p| fmt_int(p.scene_count as u64))
                .collect(),
        ),
        (
            "重复场景数",
            projects
                .iter()
                .map(|p| {
                    if p.recurring_measured {
                        fmt_int(p.recurring_places as u64)
                    } else {
                        "未测量".into()
                    }
                })
                .collect(),
        ),
        (
            "未锚定场景占比",
            projects
                .iter()
                .map(|p| format!("{:.0}%", p.unanchored_share * 100.0))
                .collect(),
        ),
        (
            "剧情线数",
            projects
                .iter()
                .map(|p| fmt_int(p.thread_count as u64))
                .collect(),
        ),
        (
            "剧情转折点数",
            projects
                .iter()
                .map(|p| fmt_int(p.turning_points as u64))
                .collect(),
        ),
        (
            "直白内容命中",
            projects
                .iter()
                .map(|p| fmt_int(p.explicit_hits as u64))
                .collect(),
        ),
    ];
    for (label, cells) in rows {
        out.push_str(&format!("| {label} |"));
        for cell in cells {
            out.push_str(&format!(" {cell} |"));
        }
        out.push('\n');
    }
    out.push('\n');
}

/// Shape and chronology. The structure rows are verdicts, not counts, so
/// they print as words; the timeline rows mark a gap as 未测量 exactly where
/// the page does — a span needs two resolvable dates to be a measurement.
fn write_structure(out: &mut String, projects: &[CompareProject]) {
    out.push_str("## 结构与时间线\n\n");
    out.push_str(&header("指标", projects));
    let rows: Vec<(&str, Vec<String>)> = vec![
        (
            "结构模型（拟合）",
            projects.iter().map(|p| esc(&p.structure_model)).collect(),
        ),
        (
            "结构地标数",
            projects
                .iter()
                .map(|p| fmt_int(p.structure_landmarks as u64))
                .collect(),
        ),
        (
            "幕数",
            projects
                .iter()
                .map(|p| fmt_int(p.structure_acts as u64))
                .collect(),
        ),
        (
            "结构转折点数",
            projects
                .iter()
                .map(|p| fmt_int(p.structure_turns as u64))
                .collect(),
        ),
        (
            "结构问题数",
            projects
                .iter()
                .map(|p| fmt_int(p.structure_issues as u64))
                .collect(),
        ),
        (
            "时间标记数",
            projects
                .iter()
                .map(|p| fmt_int(p.timeline_markers as u64))
                .collect(),
        ),
        (
            "模糊标记占比",
            projects
                .iter()
                .map(|p| {
                    if p.timeline_markers == 0 {
                        "未测量".into()
                    } else {
                        format!(
                            "{:.0}%",
                            p.timeline_vague as f64 * 100.0 / p.timeline_markers as f64
                        )
                    }
                })
                .collect(),
        ),
        (
            "时间跨度（天）",
            projects
                .iter()
                .map(|p| {
                    if p.timeline_markers < 2 {
                        "未测量".into()
                    } else {
                        p.timeline_span_days.to_string()
                    }
                })
                .collect(),
        ),
        (
            "时间倒叙次数",
            projects
                .iter()
                .map(|p| fmt_int(p.backsteps as u64))
                .collect(),
        ),
        (
            "时间跳跃次数",
            projects.iter().map(|p| fmt_int(p.jumps as u64)).collect(),
        ),
    ];
    for (label, cells) in rows {
        out.push_str(&format!("| {label} |"));
        for cell in cells {
            out.push_str(&format!(" {cell} |"));
        }
        out.push('\n');
    }
    out.push('\n');
}

/// A curve's tabular twin: ten progress deciles, each cell the character-
/// weighted mean of the segments whose midpoint falls in that decile — the
/// same placement the page's `normalizeCurve` gives the overlay. A decile no
/// segment lands in prints “—”: no content there, not a reading of zero.
/// The three AI descriptions side by side, in the order the projects are
/// listed. AI text is a description, never a measurement: each section is
/// labelled, no score in this file reads it, and a book that never generated
/// one prints 未生成 rather than being dropped — the comparison reads caches
/// only and never asks a model.
fn write_ai_sections(out: &mut String, projects: &[CompareProject]) {
    write_ai_section(out, "AI 文风描述", projects, |p| &p.voice_ai);
    write_ai_section(out, "AI 叙事弧线识别", projects, |p| &p.arc_ai);
    write_ai_section(out, "AI 主题提取", projects, |p| &p.theme_ai);
    write_ai_section(out, "AI 角色弧线", projects, |p| &p.char_ai);
    write_ai_section(out, "AI 冲突分析", projects, |p| &p.conflict_ai);
    write_ai_section(out, "AI 情节线提取", projects, |p| &p.plotline_ai);
    write_ai_section(out, "AI 关键建议", projects, |p| &p.advice_ai);
    write_ai_section(out, "AI 关注点", projects, |p| &p.concerns_ai);
}

fn write_ai_section<'a>(
    out: &mut String,
    title: &str,
    projects: &'a [CompareProject<'a>],
    pick: impl Fn(&'a CompareProject<'a>) -> &'a Option<String>,
) {
    out.push_str(&format!("## {title}（AI 生成，非测量）\n\n"));
    out.push_str("> 以下为 AI 读稿生成的描述，不参与评分与清单。\n\n");
    for p in projects {
        out.push_str(&format!("### {}\n\n", p.name));
        match pick(p) {
            Some(text) => out.push_str(&format!("{}\n\n", text.trim())),
            None => out.push_str("未生成\n\n"),
        }
    }
}

fn write_curve<'a>(
    out: &mut String,
    title: &str,
    note: &str,
    projects: &'a [CompareProject<'a>],
    curve: impl Fn(&'a CompareProject<'a>) -> &'a [CurvePoint],
    fmt: impl Fn(f64) -> String,
) {
    if projects.iter().all(|p| curve(p).is_empty()) {
        return; // no curve anywhere: nothing to say
    }
    out.push_str(&format!("## {title}\n\n"));
    out.push_str(&header("进度", projects));
    for d in 0..10 {
        out.push_str(&format!("| {}–{}% |", d * 10, (d + 1) * 10));
        for p in projects {
            let points = curve(p);
            let total: u64 = points.iter().map(|c| c.char_count).sum();
            let mut sum = 0.0;
            let mut weight = 0.0;
            if total > 0 {
                let mut cum = 0u64;
                for c in points {
                    let x = (cum as f64 + c.char_count as f64 / 2.0) / total as f64;
                    cum += c.char_count;
                    if c.char_count > 0 && (x * 10.0).min(9.999) as usize == d {
                        sum += c.value * c.char_count as f64;
                        weight += c.char_count as f64;
                    }
                }
            }
            if weight > 0.0 {
                out.push_str(&format!(" {} |", fmt(sum / weight)));
            } else {
                out.push_str(" — |");
            }
        }
        out.push('\n');
    }
    out.push_str(&format!("\n{note}\n\n"));
}

/// Union of the projects' own top-N lists, one column each. A project that
/// never reported a label prints “—”, not 0: absence here means “below this
/// project's own cut”, which is a different fact from “unused”.
fn write_union<'a>(
    out: &mut String,
    title: &str,
    limit: usize,
    projects: &'a [CompareProject<'a>],
    list: impl Fn(&'a CompareProject<'a>) -> &'a [(String, u32)],
    note: &str,
) {
    let mut table: BTreeMap<&'a str, Vec<Option<u32>>> = BTreeMap::new();
    for (i, p) in projects.iter().enumerate() {
        for (label, count) in list(p) {
            let row = table
                .entry(label.as_str())
                .or_insert_with(|| vec![None; projects.len()]);
            row[i] = Some(*count);
        }
    }
    let mut rows: Vec<(&&str, &Vec<Option<u32>>, u32)> = table
        .iter()
        .map(|(label, counts)| {
            (
                label,
                counts,
                counts.iter().filter_map(|c| *c).max().unwrap_or(0),
            )
        })
        .collect();
    // Largest count first; ties by label in code-point order — the same rule
    // the page's unionCounts uses, so file and screen agree on the order.
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(b.0)));
    out.push_str(&format!("## {title}（跨项目 Top {limit}）\n\n"));
    out.push_str(&header(title, projects));
    for (label, counts, _) in rows.iter().take(limit) {
        out.push_str(&format!("| {} |", esc(label)));
        for c in *counts {
            match c {
                Some(c) => out.push_str(&format!(" {} |", fmt_int(*c as u64))),
                None => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    out.push_str(&format!("\n{note}\n\n"));
}

fn fmt_int(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-01T08:30:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn project(name: &str) -> CompareProject<'static> {
        CompareProject {
            name: Box::leak(name.to_string().into_boxed_str()),
            measured: true,
            word_count: 137209,
            punctuation_count: 30568,
            block_count: 2272,
            section_count: 77,
            entities: 5483,
            entities_measured: true,
            noun_signals: 43181,
            avg_sentence_length: 60.4,
            sentence_cv: 1.17,
            clauses_per_sentence: 3.16,
            first_share: 0.54,
            dialogue_share: 0.18,
            longest_dialogue_unit: 420,
            cliche_hits: 37,
            conflict_density: 4.2,
            tension_stdev: 12.5,
            pace_score: 71.3,
            coherence_score: 88.0,
            env_density: 9.6,
            dialogue_units: 640,
            quoted_units: 600,
            dash_units: 40,
            avg_unit_chars: 52.4,
            cliche_distinct: 21,
            conflict_hits: 512,
            conflict_peak_position: 0.72,
            scene_count: 88,
            recurring_places: 12,
            recurring_measured: true,
            unanchored_share: 0.15,
            thread_count: 4,
            turning_points: 9,
            explicit_hits: 0,
            structure_model: "three_act（matched）".to_string(),
            structure_landmarks: 5,
            structure_acts: 3,
            structure_turns: 4,
            structure_issues: 1,
            timeline_markers: 6,
            timeline_vague: 2,
            timeline_span_days: 300,
            backsteps: 3,
            jumps: 1,
            themes: vec![("家".into(), 40)],
            cliche_phrases: vec![("心中一凛".into(), 7)],
            explicit_terms: vec![],
            pacing_curve: vec![
                CurvePoint {
                    char_count: 1000,
                    value: 20.0,
                },
                CurvePoint {
                    char_count: 3000,
                    value: 80.0,
                },
            ],
            dialogue_curve: vec![],
            conflict_curve: vec![],
            overall: 82.8,
            dimensions: vec![("conflict".into(), "冲突".into(), 70.0)],
            top_words: vec![("的".into(), 7916), ("出版".into(), 6207)],
            top_punctuation: vec![("，".into(), 8428)],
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

    #[test]
    fn renders_scores_metrics_and_union_tables() {
        let mut b = project("书B");
        b.overall = 90.4;
        b.dimensions = vec![("dialogue".into(), "对话".into(), 80.0)];
        b.top_words = vec![("的".into(), 10476), ("sub".into(), 1193)];
        b.themes = vec![];
        b.pacing_curve = vec![];
        let md = render_compare_markdown(&CompareInput {
            generated_at: at(),
            projects: vec![project("书A"), b],
            failed: vec![],
        });
        assert!(md.contains("| 综合评分 | 82.8 | 90.4 |"), "{md}");
        // 书A never reported `sub` and 书B never reported `出版`: both are
        // gaps in a top-N list, so they print as —, never as 0.
        assert!(md.contains("| 出版 | 6,207 | — |"), "{md}");
        assert!(md.contains("| sub | — | 1,193 |"), "{md}");
        // 的 appears in both lists with the largest counts, so it leads.
        let de = md.find("| 的 | 7,916 | 10,476 |").unwrap();
        let pub_row = md.find("| 出版 |").unwrap();
        assert!(de < pub_row);
        // Dimensions align by key: 书B lacks the conflict axis.
        assert!(md.contains("| 冲突 | 70.0 | — |"), "{md}");
        // The narrative group renders too.
        assert!(md.contains("## 叙事指标"), "{md}");
        assert!(md.contains("| 对话占比 | 18% | 18% |"), "{md}");
        // Structure rows print their verdicts; 书B dropped the 家 theme from
        // its table, which reads as a gap, not as zero mentions.
        assert!(md.contains("## 结构与时间线"), "{md}");
        assert!(
            md.contains("| 结构模型（拟合） | three_act（matched） | three_act（matched） |"),
            "{md}"
        );
        assert!(md.contains("| 家 | 40 | — |"), "{md}");
        // Curves arrive as deciles: 书A's two segments land at the 12.5% and
        // 62.5% points; everywhere else — and all of 书B, which has no curve
        // at all — is a gap, not a zero.
        assert!(md.contains("## 张力曲线"), "{md}");
        assert!(md.contains("| 10–20% | 20 | — |"), "{md}");
        assert!(md.contains("| 60–70% | 80 | — |"), "{md}");
        assert!(md.contains("| 0–10% | — | — |"), "{md}");
        // No dialogue or conflict curves anywhere: those tables are skipped.
        assert!(!md.contains("## 对话占比曲线"), "{md}");
    }

    #[test]
    fn carries_the_three_ai_descriptions_side_by_side() {
        let mut a = project("书A");
        a.arc_ai = Some("A 的弧线在第三分册转向。".into());
        let mut b = project("书B");
        b.voice_ai = Some("B 的句子更短。".into());
        let md = render_compare_markdown(&CompareInput {
            generated_at: at(),
            projects: vec![a, b],
            failed: vec![],
        });
        assert!(md.contains("## AI 叙事弧线识别（AI 生成，非测量）"));
        assert!(md.contains("A 的弧线在第三分册转向。"));
        assert!(md.contains("B 的句子更短。"));
        // 书B never generated an arc: the section says 未生成 under its own
        // name instead of dropping it, while 书A's description stands.
        let arc = md
            .split("## AI 叙事弧线识别")
            .nth(1)
            .unwrap()
            .split("## AI 主题提取")
            .next()
            .unwrap();
        assert!(!arc.contains("书A\n\n未生成"));
    }

    #[test]
    fn the_deep_dimensions_ride_along_too() {
        // 书A ran the Deep tier and landed 角色弧线; 书B is Quick-only, so
        // its five Deep rows all print 未生成 — the file says what the page
        // says, and neither book is dropped from the comparison.
        let mut a = project("书A");
        a.char_ai = Some("A 的主角在第三分册转变。".into());
        let md = render_compare_markdown(&CompareInput {
            generated_at: at(),
            projects: vec![a, project("书B")],
            failed: vec![],
        });
        let char_section = md
            .split("## AI 角色弧线")
            .nth(1)
            .unwrap()
            .split("## AI 冲突分析")
            .next()
            .unwrap();
        assert!(char_section.contains("A 的主角在第三分册转变。"));
        assert!(char_section.contains("书B\n\n未生成"));
        assert!(!char_section.contains("书A\n\n未生成"));
        for title in [
            "AI 角色弧线",
            "AI 冲突分析",
            "AI 情节线提取",
            "AI 关键建议",
            "AI 关注点",
        ] {
            assert!(md.contains(&format!("## {title}（AI 生成，非测量）")));
        }
    }

    #[test]
    fn names_failed_projects_and_unmeasured_gaps() {
        let mut b = project("书B");
        b.measured = false;
        let md = render_compare_markdown(&CompareInput {
            generated_at: at(),
            projects: vec![project("书A"), b],
            failed: vec!["书C：读取失败".into()],
        });
        assert!(md.contains("以下项目未能完成分析"), "{md}");
        assert!(md.contains("书C：读取失败"), "{md}");
        assert!(md.contains("未测量"), "{md}");
    }
}
