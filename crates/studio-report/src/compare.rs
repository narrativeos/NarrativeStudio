//! Markdown rendering for the multi-project comparison report.
//!
//! Same contract as [`crate::render_markdown`]: a pure function of its input,
//! so the file always matches the Compare page and can be tested against
//! expected strings. The input is a small view model rather than the analysis
//! structs — the page already knows which numbers it compares, and the
//! renderer should not re-derive which fields those are.

use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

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
    pub overall: f64,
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
    out
}

/// The header cells every table shares: 指标/维度/词 plus one column per project.
fn header(first: &str, projects: &[CompareProject]) -> String {
    let mut row = format!("| {first} |");
    for p in projects {
        row.push_str(&format!(" {} |", esc(p.name)));
    }
    format!("{row}\n| --- |{}|\n", vec!["---:"; projects.len()].join("|"))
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
            .map(|p| if p.measured { fmt_int(get(p)) } else { "未测量".into() })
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
                .map(|p| if p.entities_measured { fmt_int(p.entities) } else { "未测量".into() })
                .collect(),
        ),
        ("名词信号", ints(|p| p.noun_signals)),
        ("平均句长", projects.iter().map(|p| format!("{:.1}", p.avg_sentence_length)).collect()),
        ("句长离散", projects.iter().map(|p| format!("{:.2}", p.sentence_cv)).collect()),
        (
            "每句子句数",
            projects.iter().map(|p| format!("{:.2}", p.clauses_per_sentence)).collect(),
        ),
        (
            "第一人称占比",
            projects.iter().map(|p| format!("{:.0}%", p.first_share * 100.0)).collect(),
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
            projects.iter().map(|p| format!("{:.0}%", p.dialogue_share * 100.0)).collect(),
        ),
        (
            "最长对话单元",
            projects.iter().map(|p| fmt_int(p.longest_dialogue_unit as u64)).collect(),
        ),
        ("陈词命中", projects.iter().map(|p| fmt_int(p.cliche_hits as u64)).collect()),
        ("冲突密度", projects.iter().map(|p| format!("{:.1}", p.conflict_density)).collect()),
        ("张力离散", projects.iter().map(|p| format!("{:.1}", p.tension_stdev)).collect()),
        ("节奏评分", projects.iter().map(|p| format!("{:.1}", p.pace_score)).collect()),
        ("剧情连贯", projects.iter().map(|p| format!("{:.1}", p.coherence_score)).collect()),
        ("场景密度", projects.iter().map(|p| format!("{:.1}", p.env_density)).collect()),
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
            (label, counts, counts.iter().filter_map(|c| *c).max().unwrap_or(0))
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
        if i > 0 && (digits.len() - i) % 3 == 0 {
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
            overall: 82.8,
            dimensions: vec![("conflict".into(), "冲突".into(), 70.0)],
            top_words: vec![("的".into(), 7916), ("出版".into(), 6207)],
            top_punctuation: vec![("，".into(), 8428)],
        }
    }

    #[test]
    fn renders_scores_metrics_and_union_tables() {
        let mut b = project("书B");
        b.overall = 90.4;
        b.dimensions = vec![("dialogue".into(), "对话".into(), 80.0)];
        b.top_words = vec![("的".into(), 10476), ("sub".into(), 1193)];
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
