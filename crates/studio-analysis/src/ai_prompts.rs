//! Prompt builders for the T2 Quick tier — the part of the engine that asks an
//! LLM instead of measuring.
//!
//! This module is a **prompt builder, not a measurement**: it formats numbers
//! that other modules already counted, picks text samples by fixed rules, and
//! never reads a document's meaning. Same input → byte-identical output, so the
//! result stays cacheable under `(project_id, dimension, input_hash)` and the
//! prompt text itself never drifts between runs.
//!
//! The three Quick tasks (voice / arc / theme) live here as they are specified.
//! Each builder returns `None` with its own honest gate rather than sending the
//! LLM a prompt built from numbers the engine could not measure — the same
//! stance the statistical side takes when a signal is missing: 读不到就不猜.

use studio_core::document::DocumentData;

use crate::assessment::Assessment;
use crate::checklist::ReviewChecklist;
use crate::conflict::ConflictStats;
use crate::plot::PlotStats;
use crate::structure::StructureStats;
use crate::t1::T1Stats;
use crate::text::visible_char_count;
use crate::theme::ThemeStats;
use crate::voice::{VoiceStats, MIN_CHARS_FOR_FINDINGS};

/// Bumping this whenever any prompt text changes is what makes a cached AI
/// description attributable: the payload stores it next to the model id.
pub const AI_PROMPT_VERSION: &str = "voice-ai-v1";

/// Version stamp for the 叙事弧线 prompt; text changes bump it.
pub const ARC_AI_PROMPT_VERSION: &str = "arc-ai-v1";
/// Version stamp for the 主题提取 prompt; text changes bump it.
pub const THEME_AI_PROMPT_VERSION: &str = "theme-ai-v1";
/// Version stamps for the five Deep-tier prompts; text changes bump them.
pub const CHAR_AI_PROMPT_VERSION: &str = "char-ai-v1";
pub const CONFLICT_AI_PROMPT_VERSION: &str = "conflict-ai-v1";
pub const PLOTLINE_AI_PROMPT_VERSION: &str = "plot-ai-v1";
pub const ADVICE_AI_PROMPT_VERSION: &str = "advice-ai-v1";
pub const CONCERNS_AI_PROMPT_VERSION: &str = "concerns-ai-v1";

/// Visible characters kept from each sampled paragraph, so three samples cost
/// about 500 characters and the whole prompt stays near the 2K tokens the
/// design doc budgets for a Quick task.
const SAMPLE_CHARS: usize = 160;
/// A paragraph shorter than this shows no rhythm; it cannot stand in as a
/// sample of how the text runs.
const MIN_SAMPLE_CHARS: usize = 40;

/// The 文风描述 prompt: seven groups of voice numbers, three fixed-position
/// samples, and the instructions that keep the answer about *how* the text is
/// written.
///
/// Returns `None` below [`MIN_CHARS_FOR_FINDINGS`] visible characters — one
/// page can hold any style, and the same gate already silences the statistical
/// findings, so the description stays silent for the same reason.
pub fn voice_ai_prompt(stats: &VoiceStats, doc: &DocumentData) -> Option<String> {
    if stats.char_count < MIN_CHARS_FOR_FINDINGS {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是文风分析助手。下面是一部作品「怎么写」的测量数字与原文样本，\
         请用 200—400 个汉字（一到两段连续中文）描述这部作品的文风习惯。\n\n\
         要求：\n\
         - 只描述写法（句子节奏、小句、段落、标点、功能词、人称视角、犹疑与断言），\
           不评价好坏，不推测题材、情节与优劣；\n\
         - 引用的数字必须来自下面的测量，不要自己发明或换算数字；\n\
         - 「读得到的习惯」是引擎按固定阈值命名的，可以在它的基础上归纳，但不要另起炉灶；\n\
         - 数字口径的注意事项在「口径」一行里，描述时不要越过它。\n\n",
    );

    prompt.push_str("【测量】\n");
    prompt.push_str(&format!(
        "- 全文 {} 字，{} 句；平均句长 {} 字（标准差 {}，变异系数 {:.2}；最短 {} 字，最长 {} 字）\n",
        stats.char_count,
        stats.sentence_count,
        f1(stats.avg_sentence_chars),
        f1(stats.sentence_stdev),
        stats.sentence_cv,
        stats.shortest_sentence,
        stats.longest_sentence,
    ));
    prompt.push_str(&format!(
        "- 每句平均被逗号一类切开 {:.2} 次，每个小句约 {} 字\n",
        stats.clauses_per_sentence,
        f1(stats.avg_clause_chars),
    ));
    prompt.push_str(&format!(
        "- 段落 {} 段，平均一段约 {} 字；其中 {} 段只有一句话\n",
        stats.paragraph_count,
        f1(stats.avg_paragraph_chars),
        stats.single_sentence_paragraphs,
    ));
    let marks: Vec<String> = stats
        .marks
        .iter()
        .filter(|m| m.count > 0)
        .map(|m| format!("{} {:.2}", m.label, m.per_1000))
        .collect();
    prompt.push_str(&format!(
        "- 标点（每千字次数）：{}\n",
        if marks.is_empty() {
            "无明显标点偏好".to_string()
        } else {
            marks.join("、")
        }
    ));
    let words: Vec<String> = stats
        .function_words
        .iter()
        .map(|g| format!("{} {:.2}", g.group, g.per_1000))
        .collect();
    prompt.push_str(&format!("- 功能词（每千字次数）：{}\n", words.join("、")));
    prompt.push_str(&format!(
        "- 人称：我系 {} 次（占 {:.0}%）、你系 {} 次（占 {:.0}%）、他系 {} 次（占 {:.0}%），共 {} 处\n",
        stats.pronouns.first,
        stats.pronouns.first_share * 100.0,
        stats.pronouns.second,
        stats.pronouns.second_share * 100.0,
        stats.pronouns.third,
        stats.pronouns.third_share * 100.0,
        stats.pronouns.total,
    ));
    prompt.push_str(&format!(
        "- 立场：犹疑词 {} 处（每万字 {:.1}），断言词 {} 处（每万字 {:.1}），整体偏{}\n",
        stats.stance.hedging,
        stats.stance.hedging_per_10k,
        stats.stance.assertive,
        stats.stance.assertive_per_10k,
        stance_label(&stats.stance.verdict),
    ));
    prompt.push_str("- 口径：功能词与人称按**单字**计数（「了解」记一个「了」、「其他」记一个「他」）；所有密度按可见字符每千字计。\n");
    if !stats.issues.is_empty() {
        prompt.push_str("- 读得到的习惯：\n");
        for issue in &stats.issues {
            prompt.push_str(&format!("  · {}：{}\n", issue.kind, issue.detail));
        }
    } else {
        prompt.push_str("- 读得到的习惯：这一次没有命名出任何习惯，各指标都在常态区间。\n");
    }

    prompt.push_str("\n【样本】\n");
    for (i, sample) in pick_samples(doc).iter().enumerate() {
        prompt.push_str(&format!("{}. {}\n", i + 1, sample));
    }

    Some(prompt)
}

/// One paragraph sample per third of the document: first, middle, last, in that
/// order, deduplicated. Paragraph blocks are preferred; a document whose prose
/// is not tagged as paragraphs falls back to any block long enough to show a
/// rhythm. Fixed rules, so the prompt stays a function of the input alone.
fn pick_samples(doc: &DocumentData) -> Vec<String> {
    let long_enough = |c: &str| visible_char_count(c) >= MIN_SAMPLE_CHARS;
    let mut idx: Vec<usize> = doc
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| b.block_type == "paragraph" && long_enough(&b.content))
        .map(|(i, _)| i)
        .collect();
    if idx.is_empty() {
        idx = doc
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| long_enough(&b.content))
            .map(|(i, _)| i)
            .collect();
    }

    let n = idx.len();
    let picks: Vec<usize> = match n {
        0 => return Vec::new(),
        1 | 2 => idx,
        _ => vec![idx[0], idx[n / 2], idx[n - 1]],
    };
    let mut seen: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for i in picks {
        if seen.contains(&i) {
            continue;
        }
        seen.push(i);
        out.push(truncate_chars(doc.blocks[i].content.trim(), SAMPLE_CHARS));
    }
    out
}

/// First `max` characters, with an ellipsis when the cut bit. Character-based,
/// so a cut never lands inside a multibyte character.
fn truncate_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}……", cut)
}

fn stance_label(verdict: &str) -> &'static str {
    match verdict {
        "hedging" => "犹疑",
        "assertive" => "断言",
        _ => "中性",
    }
}

/// One decimal, fixed: the summary must not wobble with locale or precision.
fn f1(v: f64) -> String {
    format!("{:.1}", v)
}

/// Percent with no decimals, for coverage and share figures (0-1 in).
fn pct(v: f64) -> String {
    format!("{:.0}%", v * 100.0)
}

/// A chapter digest: its name and the opening sample the prompt shows.
struct Chapter {
    name: String,
    sample: Option<String>,
}

/// A section list longer than this is sampled rather than listed whole, so the
/// prompt stays near the ~2K-token budget a Quick task carries.
const MAX_CHAPTERS: usize = 12;

/// One digest per distinct section path, in order of first appearance; a
/// document whose blocks carry no sections at all reads as a single 全文.
/// Beyond [`MAX_CHAPTERS`] a fixed spread is kept — first, quarters, last — so
/// the digest stays a function of the document alone.
fn chapter_digests(doc: &DocumentData) -> Vec<Chapter> {
    let mut names: Vec<String> = Vec::new();
    for block in &doc.blocks {
        let name = block.section_path.trim();
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    let total = names.len();
    let picked: Vec<usize> = if total <= MAX_CHAPTERS {
        (0..total).collect()
    } else {
        let mut v = vec![0, total / 4, total / 2, total * 3 / 4, total - 1];
        v.dedup();
        v.sort_unstable();
        v
    };
    picked
        .into_iter()
        .map(|i| Chapter {
            name: names[i].clone(),
            sample: chapter_sample(doc, &names[i]),
        })
        .collect()
}

/// The first block of a chapter long enough to show a rhythm, truncated by the
/// same rule as the voice samples.
fn chapter_sample(doc: &DocumentData, name: &str) -> Option<String> {
    doc.blocks
        .iter()
        .filter(|b| b.section_path.trim() == name)
        .map(|b| b.content.trim())
        .find(|c| visible_char_count(c) >= MIN_SAMPLE_CHARS)
        .map(|c| truncate_chars(c, SAMPLE_CHARS))
}

/// The section name as the prompts cite it: the 章节名 form the answers must
/// echo, so the UI can jump an answer's evidence back to its chapter.
fn cite(section: &str) -> String {
    let name = section.trim();
    if name.is_empty() {
        "【全文】".to_string()
    } else {
        format!("【{name}】")
    }
}

/// The chapter digest block both arc and theme prompts hand to the model as
/// their citation vocabulary.
fn push_chapter_digests(prompt: &mut String, doc: &DocumentData) {
    let digests = chapter_digests(doc);
    prompt.push_str(&format!(
        "\n【章节清单】（共 {} 章，以下列出 {} 章）\n",
        chapter_count(doc),
        digests.len()
    ));
    for (i, c) in digests.iter().enumerate() {
        let name = if c.name.is_empty() { "全文" } else { &c.name };
        match &c.sample {
            Some(sample) => prompt.push_str(&format!("{}. 【{}】{}\n", i + 1, name, sample)),
            None => prompt.push_str(&format!("{}. 【{}】（开篇无合适样本）\n", i + 1, name)),
        }
    }
}

/// Distinct section paths in the document — the total the digest header names.
fn chapter_count(doc: &DocumentData) -> usize {
    let mut names: Vec<&str> = Vec::new();
    for block in &doc.blocks {
        let name = block.section_path.trim();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.len().max(1)
}

/// The 叙事弧线 prompt: threads and their shapes, turning points, the
/// structure's own landmarks, and the chapter digest — the numbers the plot and
/// structure passes already counted.
///
/// Returns `None` when the arc cannot be read at all: the statistical side
/// already said why through [`PlotStats::note`] (a text-only import carries no
/// traceable thread), and a prompt built from that absence would only invite
/// the LLM to invent an arc.
pub fn arc_ai_prompt(
    structure: &StructureStats,
    plot: &PlotStats,
    doc: &DocumentData,
) -> Option<String> {
    if !plot.readable || (plot.plotlines.is_empty() && plot.turning_points.is_empty()) {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是叙事弧线分析助手。下面是一部作品的线索、转折与结构测量数字和章节样本，\
         请用 200—400 个汉字（一到两段连续中文）描述这部作品的叙事弧线。\n\n\
         要求：\n\
         - 只描述线索如何铺开、推进、转折与收束，不评价好坏，不补写原文里没有的剧情；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单或其变体，不要自创；\n\
         - 数字只能来自下面的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str(&format!(
        "- 线索总数 {} 条；主线：{}；支线：{}\n",
        plot.thread_count,
        join_or_none(&plot.main_plotlines),
        join_or_none(&plot.sub_plotlines),
    ));
    if !plot.plotlines.is_empty() {
        prompt.push_str("【线索】\n");
        for p in &plot.plotlines {
            prompt.push_str(&format!(
                "- {}（{}）：{} 次，覆盖 {}，{} → {}，形状 {}\n",
                p.subject,
                p.kind,
                p.mentions,
                pct(p.coverage),
                cite(&p.first_section),
                cite(&p.last_section),
                p.shape,
            ));
        }
    }
    if !plot.turning_points.is_empty() {
        prompt.push_str("【转折点】\n");
        for t in &plot.turning_points {
            prompt.push_str(&format!(
                "- {}（变化 {:.2}）：出现 {}；淡出 {}\n",
                cite(&t.section),
                t.change,
                join_or_none(&t.appeared),
                join_or_none(&t.dropped),
            ));
        }
    }
    if !plot.unresolved_threads.is_empty() {
        prompt.push_str(&format!(
            "- 只出现一章的线索：{}\n",
            join_or_none(&plot.unresolved_threads)
        ));
    }
    if !plot.late_arrivals.is_empty() {
        prompt.push_str(&format!(
            "- 最后五分之一才出现的线索：{}\n",
            join_or_none(&plot.late_arrivals)
        ));
    }
    if !structure.landmarks.is_empty() {
        prompt.push_str("【结构地标】\n");
        for l in &structure.landmarks {
            prompt.push_str(&format!(
                "- {} @ {}（位置 {}）：{}\n",
                l.kind,
                cite(&l.section),
                pct(l.position),
                l.detail,
            ));
        }
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

/// The 主题提取 prompt: the themes the theme pass already clustered — with
/// where they sit — and the chapter digest for citation. Same stance as the
/// statistical side: `source: "none"` means there was no usable vocabulary to
/// read a subject from, and guessing one is not what this engine does.
pub fn theme_ai_prompt(stats: &ThemeStats, doc: &DocumentData) -> Option<String> {
    if stats.source == "none" || stats.themes.is_empty() {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是主题分析助手。下面是一部作品按固定规则聚出的主题分布数字和章节样本，\
         请用 200—400 个汉字（一到两段连续中文）描述这部作品的主题与它们的分布。\n\n\
         要求：\n\
         - 只描述主题是什么、在哪里密集在哪里稀疏，不评价好坏，不引申寓意或价值判断；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单，不要自创；\n\
         - 主题与数字都以下面的聚类为准，不要自己发明主题。\n\n",
    );

    prompt.push_str(&format!(
        "- 词表来源：{}；提及总数 {}，主题候选 {} 个\n",
        stats.source, stats.total_mentions, stats.candidate_count,
    ));
    prompt.push_str(&format!(
        "- 集中度：最大主题占 {}，前三合计占 {}，只被提及一次的词占 {}\n",
        pct(stats.top_share),
        pct(stats.top3_share),
        pct(stats.singleton_share),
    ));
    prompt.push_str("【主题】\n");
    for t in stats.themes.iter().take(50) {
        prompt.push_str(&format!(
            "- {}：{} 次（占 {}），覆盖 {}，{} → {}，形态 {}，位置 {}\n",
            t.term,
            t.mentions,
            pct(t.share),
            pct(t.coverage),
            cite(&t.first_section),
            cite(&t.last_section),
            t.reach,
            t.concentration,
        ));
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

fn join_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "无".to_string()
    } else {
        items.join("、")
    }
}

/// Deep 档的任务预算比 Quick 宽一档（~3—4K tokens），但截断纪律同一套。
/// 超过这个数的人物 / 冲突家族 / 线索改列计数不列清单——与 checklist 对
/// 例子的态度一致：点名最重的，其余数出来。
const MAX_CHARACTERS: usize = 12;
const MAX_TYPES: usize = 8;
const MAX_PLOTLINES: usize = 12;
/// 每条线索最多列几段阶段行；超出部分只报总数。
const MAX_STAGES: usize = 12;

/// The 角色弧线 prompt: how often each PERSON entity appeared, across what
/// span, and with whom they share blocks — the 出场轨迹 T1 already counted,
/// and nothing it did not.
///
/// Returns `None` when the document carries no PERSON entities at all: a
/// text-only import has no character to trace, and the same absence already
/// empties the statistical 角色面板.
pub fn char_arc_ai_prompt(t1: &T1Stats, doc: &DocumentData) -> Option<String> {
    if t1.characters.is_empty() {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是角色弧线分析助手。下面是一部作品中人物（PERSON 实体）的出现测量数字和章节样本，\
         请用 200—400 个汉字（一到两段连续中文）描述主要人物的出场轨迹。\n\n\
         要求：\n\
         - 只描述出场密度、出场跨度与同块同现关系，不评价好坏，不补写测量里没有的动机与关系；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单或其变体，不要自创；\n\
         - 数字只能来自下面的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str(&format!("- 人物（PERSON 实体）共 {} 个\n", t1.characters.len()));
    prompt.push_str("【人物】\n");
    for c in t1.characters.iter().take(MAX_CHARACTERS) {
        let co: Vec<String> = c
            .top_cooccurrences
            .iter()
            .take(5)
            .map(|(name, n)| format!("{name} ×{n}"))
            .collect();
        let co_text = if co.is_empty() { "无".to_string() } else { co.join("、") };
        prompt.push_str(&format!(
            "- {}：{} 次，覆盖 {}，{} → {}，同现：{}\n",
            c.name,
            c.mentions,
            pct(c.span_ratio),
            cite(&c.first_section),
            cite(&c.last_section),
            co_text,
        ));
    }
    if t1.characters.len() > MAX_CHARACTERS {
        prompt.push_str(&format!(
            "- 其余 {} 个更次要的人物未列出\n",
            t1.characters.len() - MAX_CHARACTERS
        ));
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

fn conflict_kind_label(kind: &str) -> &str {
    match kind {
        "interpersonal" => "人际",
        "internal" => "内心",
        "societal" => "社会",
        "survival" => "生存",
        _ => "未知",
    }
}

fn severity_label(severity: &str) -> &str {
    match severity {
        "high" => "高",
        "medium" => "中",
        "low" => "低",
        _ => "未分级",
    }
}

/// The 冲突 prompt: which families the conflict vocabulary belongs to, where
/// the curve peaks, and where it goes quiet — the distribution the conflict
/// pass already counted.
///
/// Returns `None` when not one hit was found: a text without a single piece
/// of conflict vocabulary has no conflict to describe, and grading that
/// silence either way is not this engine's job.
pub fn conflict_ai_prompt(stats: &ConflictStats, doc: &DocumentData) -> Option<String> {
    if stats.total_hits == 0 {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是冲突分析助手。下面是一部作品的冲突词汇分布测量和章节样本，\
         请用 200—400 个汉字（一到两段连续中文）描述这部作品的冲突类型分布、强度与分布位置。\n\n\
         要求：\n\
         - 只描述冲突在哪里密集在哪里稀疏、以哪些家族为主，不评价好坏，不补写测量里没有的情节；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单或其变体，不要自创；\n\
         - 数字只能来自下面的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str(&format!(
        "- 冲突词汇共 {} 处，每千字 {:.1} 处；引擎评级：{}；评分 {}\n",
        stats.total_hits,
        stats.density,
        conflict_verdict_label(&stats.verdict),
        match stats.conflict_score {
            Some(s) => format!("{s:.0}"),
            None => "无".to_string(),
        },
    ));
    if !stats.types.is_empty() {
        prompt.push_str("【冲突家族】\n");
        for t in stats.types.iter().take(MAX_TYPES) {
            let terms: Vec<String> = t
                .top_terms
                .iter()
                .take(5)
                .map(|(term, n)| format!("{term}×{n}"))
                .collect();
            let terms_text = if terms.is_empty() { "无".to_string() } else { terms.join("、") };
            prompt.push_str(&format!(
                "- {}：{} 处（占 {}，每千字 {:.1}）高频词：{}\n",
                conflict_kind_label(&t.kind),
                t.hits,
                pct(t.share),
                t.density,
                terms_text,
            ));
        }
    }
    if !stats.peak_section.is_empty() && stats.peak_intensity > 0.0 {
        prompt.push_str(&format!(
            "- 峰值：{}（强度 {:.0}，位置 {}）\n",
            cite(&stats.peak_section),
            stats.peak_intensity,
            pct(stats.peak_position),
        ));
    }
    prompt.push_str(&format!(
        "- 收尾（末三分之一平均强度）：{:.0}——build 起来的东西在结尾还立着吗；\
         集中度：最忙一段占全部命中的 {}\n",
        stats.tail_intensity,
        pct(stats.concentration),
    ));
    if !stats.absent_runs.is_empty() {
        prompt.push_str("【静区】（连续无冲突词汇的段）\n");
        for a in &stats.absent_runs {
            prompt.push_str(&format!(
                "- {} → {}：连续 {} 段（共 {} 字）\n",
                cite(&a.from_section),
                cite(&a.to_section),
                a.sections,
                a.char_count,
            ));
        }
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

fn conflict_verdict_label(verdict: &str) -> &'static str {
    match verdict {
        "none" => "未发现冲突词汇",
        "thin" => "稀薄",
        "present" => "存在",
        "heavy" => "浓重",
        _ => "未知",
    }
}

/// The 情节线 prompt: each thread with its stages, gaps and shape — the
/// 主线与支线 the plot pass already extracted, stage by stage this time
/// rather than as turning points (the 叙事弧线 task's angle).
///
/// Same gate as the arc prompt: unreadable import or no threads, nothing to
/// reconstruct.
pub fn plotline_ai_prompt(plot: &PlotStats, doc: &DocumentData) -> Option<String> {
    if !plot.readable || plot.plotlines.is_empty() {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是情节线提取助手。下面是一部作品的线索测量（含逐章阶段）和章节样本，\
         请用 200—400 个汉字（一到两段连续中文）描述这部作品的主线与支线及其推进。\n\n\
         要求：\n\
         - 只描述线索的阶段、空窗与形状，不评价好坏，不补写测量里没有的剧情；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单或其变体，不要自创；\n\
         - 数字只能来自下面的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str(&format!(
        "- 线索总数 {} 条；主线：{}；支线：{}；完整度 {:.0}\n",
        plot.thread_count,
        join_or_none(&plot.main_plotlines),
        join_or_none(&plot.sub_plotlines),
        plot.coherence_score,
    ));
    prompt.push_str("【线索】\n");
    for p in plot.plotlines.iter().take(MAX_PLOTLINES) {
        let main = if p.is_main { "主线" } else { "支线" };
        prompt.push_str(&format!(
            "- {}（{}，{}，{}）：{} 次，覆盖 {}，{} → {}，最长空窗 {} 段\n",
            p.subject,
            p.kind,
            main,
            p.shape,
            p.mentions,
            pct(p.coverage),
            cite(&p.first_section),
            cite(&p.last_section),
            p.longest_gap,
        ));
        if !p.stages.is_empty() {
            let stages: Vec<String> = p
                .stages
                .iter()
                .take(MAX_STAGES)
                .map(|s| format!("{}×{}", s.section.trim(), s.mentions))
                .collect();
            let rest = p.stages.len().saturating_sub(MAX_STAGES);
            prompt.push_str(&format!(
                "  阶段：{}{}\n",
                stages.join("、"),
                if rest > 0 {
                    format!("……（其余 {rest} 段未列）")
                } else {
                    String::new()
                },
            ));
        }
    }
    if plot.plotlines.len() > MAX_PLOTLINES {
        prompt.push_str(&format!(
            "- 其余 {} 条更次要的线索未列出\n",
            plot.plotlines.len() - MAX_PLOTLINES
        ));
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

/// The 关键建议 prompt: dimension scores, rule-engine recommendations and the
/// 待确认清单 roll-up — the T0/T1 摘要 the advice task is asked to rank.
///
/// No chapter digest: advice points at dimensions and counts, not places, so
/// the digest would only spend tokens. Returns `None` when no dimension was
/// scored at all — nothing to rank.
pub fn advice_ai_prompt(assessment: &Assessment, checklist: &ReviewChecklist) -> Option<String> {
    if assessment.dimensions.is_empty() {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是手稿顾问助手。下面是一部作品 T0/T1 统计分析的维度分数、规则引擎建议\
         与待确认清单汇总，请用 200—400 个汉字给出 3—5 条按优先级排序的建议。\n\n\
         要求：\n\
         - 建议只能基于下面的分数、建议项与待确认项，不发明新问题，不评价作者本人；\n\
         - 每条建议注明对应哪个维度或哪类待确认项；\n\
         - 「需要确认」不是「有错」：措辞是建议而非判决；\n\
         - 数字只能来自下面的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str(&format!("- 统计概览均值：{:.0}（五个维度的等权均值）\n", assessment.overall));
    prompt.push_str("【维度分数】\n");
    for d in &assessment.dimensions {
        prompt.push_str(&format!("- {} {:.0} 分 — {}\n", d.label, d.score, d.detail));
    }
    if !assessment.recommendations.is_empty() {
        prompt.push_str("【规则引擎建议】\n");
        for r in &assessment.recommendations {
            prompt.push_str(&format!(
                "- {}优先 / {}：{} — {}\n",
                severity_label(&r.severity),
                r.dimension,
                r.title,
                r.detail,
            ));
        }
    }
    if checklist.is_empty() {
        prompt.push_str("【待确认清单】这一次是空的：没有规则拿到可指认的数字。\n");
    } else {
        prompt.push_str(&format!("【待确认清单】（共 {} 项）\n", checklist.items.len()));
        for it in &checklist.items {
            prompt.push_str(&format!(
                "- [{} / {}] {}：{}\n",
                severity_label(&it.severity),
                it.group,
                it.label,
                it.detail,
            ));
        }
    }

    Some(prompt)
}

/// The 关注点 prompt: the 待确认清单 the anomaly rules raised — each item's
/// number, group and severity — plus the chapter digest for citation.
///
/// Returns `None` when the checklist came back empty: the rules had no number
/// to point at, and an LLM asked to name concerns from silence only invents.
pub fn concerns_ai_prompt(checklist: &ReviewChecklist, doc: &DocumentData) -> Option<String> {
    if checklist.is_empty() {
        return None;
    }

    let mut prompt = String::new();
    prompt.push_str(
        "你是关注点生成助手。下面是规则引擎按异常检测挑出的待确认清单和章节样本，\
         请用 200—400 个汉字描述这部作品最值得作者确认的问题与它们的位置。\n\n\
         要求：\n\
         - 只覆盖下面的清单项，不发明新问题；「需要确认」不是「有错」，按严重度排序措辞；\n\
         - 引用证据用【章节名】，章节名必须出自下方章节清单或其变体，不要自创；\n\
         - 数字只能来自每项 detail 里给出的测量，不要自己发明或换算。\n\n",
    );

    prompt.push_str("【待确认清单】\n");
    for it in &checklist.items {
        prompt.push_str(&format!(
            "- [{} / {}] {}：{}\n",
            severity_label(&it.severity),
            it.group,
            it.label,
            it.detail,
        ));
    }

    push_chapter_digests(&mut prompt, doc);
    Some(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::{PlotStats, TurningPoint};
    use crate::theme::{Theme, ThemeStats};
    use crate::voice::run_voice_analysis;
    use studio_core::document::{DocumentData, SemanticBlock};
    use uuid::Uuid;

    fn block(content: &str, block_type: &str) -> SemanticBlock {
        SemanticBlock {
            source_block_id: "blk-test".into(),
            content: content.into(),
            section_path: "第一章".into(),
            block_type: block_type.into(),
            title: None,
            tokens: vec![],
            entities: vec![],
            noun_signals: vec![],
        }
    }

    fn doc_of(parts: &[String]) -> DocumentData {
        DocumentData {
            doc_id: Uuid::nil(),
            title: "Test".into(),
            blocks: parts.iter().map(|p| block(p, "paragraph")).collect(),
            total_word_count: 0,
            total_char_count: 0,
        }
    }

    fn sentence(len: usize, seed: char) -> String {
        (0..len).map(|_| seed).collect()
    }

    fn paragraphs(count: usize, len: usize, seed: char) -> Vec<String> {
        (0..count).map(|_| sentence(len, seed)).collect()
    }

    #[test]
    fn a_long_enough_text_gets_a_prompt() {
        let doc = doc_of(&paragraphs(20, 60, '字'));
        let stats = run_voice_analysis(&doc).unwrap();
        let prompt = voice_ai_prompt(&stats, &doc).expect("600+ chars must get a prompt");
        // The gate is the statistical one: at least the findings' floor.
        assert!(stats.char_count >= MIN_CHARS_FOR_FINDINGS);
        assert!(prompt.contains("【测量】"));
        assert!(prompt.contains("【样本】"));
    }

    #[test]
    fn a_page_too_short_says_nothing_to_an_llm_either() {
        let doc = doc_of(&["他走了。她留下了。".to_string()]);
        let stats = run_voice_analysis(&doc).unwrap();
        assert!(voice_ai_prompt(&stats, &doc).is_none());
    }

    #[test]
    fn the_same_document_always_builds_the_same_prompt() {
        let doc = doc_of(&paragraphs(24, 55, '山'));
        let stats = run_voice_analysis(&doc).unwrap();
        let first = voice_ai_prompt(&stats, &doc).unwrap();
        let second = voice_ai_prompt(&stats, &doc).unwrap();
        assert_eq!(first, second, "the prompt must be a pure function of input");
    }

    #[test]
    fn the_sample_takes_first_middle_and_last_and_cuts_them() {
        let mut parts: Vec<String> = Vec::new();
        for i in 0..9 {
            // Three distinct thirds so the picks are recognisably the picks.
            let seed = ['甲', '乙', '丙'][i / 3];
            parts.push(sentence(80, seed));
        }
        let doc = doc_of(&parts);
        let stats = run_voice_analysis(&doc).unwrap();
        let prompt = voice_ai_prompt(&stats, &doc).unwrap();
        let samples: Vec<&str> = prompt.split("【样本】\n").nth(1).unwrap().lines().collect();
        assert_eq!(samples.len(), 3);
        assert!(samples[0].starts_with("1. 甲"));
        assert!(samples[1].starts_with("2. 乙"));
        assert!(samples[2].starts_with("3. 丙"));
        // 80-char sentences stay whole; the ellipsis only shows when cut bit.
        assert!(!samples[0].contains("……"));

        let long = doc_of(&vec![sentence(400, '长'); 9]);
        let stats = run_voice_analysis(&long).unwrap();
        let prompt = voice_ai_prompt(&stats, &long).unwrap();
        assert!(prompt.contains("……"), "a 400-char sample must be cut");
    }

    #[test]
    fn number_groups_appear_once_each() {
        let mut parts = paragraphs(12, 60, '字');
        parts.push("我来了。你又走了。".to_string());
        let doc = doc_of(&parts);
        let stats = run_voice_analysis(&doc).unwrap();
        let prompt = voice_ai_prompt(&stats, &doc).unwrap();
        for line in [
            "全文 ",
            "每句平均被逗号一类切开",
            "段落 ",
            "标点（每千字次数）",
            "功能词（每千字次数）",
            "人称：",
            "立场：",
            "口径：",
        ] {
            assert_eq!(
                prompt.matches(line).count(),
                1,
                "each measurement group must appear exactly once: {line}"
            );
        }
    }

    #[test]
    fn an_unreadable_arc_stays_silent_like_the_plot_pass() {
        // The test blocks carry no entities or noun signals — the text-only
        // import case where there is no thread to trace.
        let doc = doc_of(&paragraphs(20, 60, '字'));
        let plot = crate::plot::run_plot_analysis(&doc).unwrap();
        assert!(!plot.readable, "precondition: this import is unreadable");
        let structure = crate::structure::run_structure_analysis(
            &doc,
            &crate::pacing::run_pacing_analysis(&doc).unwrap(),
            &plot,
        )
        .unwrap();
        assert!(arc_ai_prompt(&structure, &plot, &doc).is_none());
    }

    #[test]
    fn a_readable_arc_lists_threads_turns_and_chapters() {
        let plot = PlotStats {
            plotlines: vec![plotline("信", 12, "第一章", "第九章", "sustained")],
            thread_count: 1,
            main_plotlines: vec!["信".into()],
            sub_plotlines: vec![],
            turning_points: vec![TurningPoint {
                section: "第五章".into(),
                change: 0.62,
                appeared: vec!["信".into()],
                dropped: vec!["雨".into()],
            }],
            unresolved_threads: vec!["旧地图".into()],
            late_arrivals: vec![],
            coherence_score: 80.0,
            section_count: 9,
            readable: true,
            note: String::new(),
        };
        let doc = doc_of(&paragraphs(9, 60, '字'));
        let prompt = arc_ai_prompt(&empty_structure(), &plot, &doc).unwrap();
        assert!(prompt.contains("【线索】"));
        assert!(prompt.contains("【转折点】"));
        assert!(prompt.contains("【第五章】"));
        assert!(prompt.contains("旧地图"), "unresolved setup is named");
        assert!(prompt.contains("【章节清单】"));
    }

    #[test]
    fn the_arc_prompt_is_a_pure_function_of_its_input() {
        let plot = PlotStats {
            plotlines: vec![plotline("信", 12, "第一章", "第九章", "sustained")],
            thread_count: 1,
            main_plotlines: vec!["信".into()],
            sub_plotlines: vec![],
            turning_points: vec![],
            unresolved_threads: vec![],
            late_arrivals: vec![],
            coherence_score: 80.0,
            section_count: 9,
            readable: true,
            note: String::new(),
        };
        let doc = doc_of(&paragraphs(9, 60, '字'));
        assert_eq!(
            arc_ai_prompt(&empty_structure(), &plot, &doc).unwrap(),
            arc_ai_prompt(&empty_structure(), &plot, &doc).unwrap(),
        );
    }

    #[test]
    fn a_vocabularyless_theme_stays_silent_like_the_theme_pass() {
        let doc = doc_of(&paragraphs(20, 60, '字'));
        let stats = crate::theme::run_theme_analysis(&doc).unwrap();
        // The test blocks have no tokens and no noun signals.
        assert_eq!(stats.source, "none");
        assert!(theme_ai_prompt(&stats, &doc).is_none());
    }

    #[test]
    fn a_theme_prompt_lists_clusters_with_citable_sections() {
        let stats = ThemeStats {
            themes: vec![Theme {
                term: "雨".into(),
                members: vec![("雨".into(), 9), ("雨水".into(), 2)],
                mentions: 11,
                sections_touched: 4,
                coverage: 0.44,
                share: 0.3,
                first_section: "第二章".into(),
                last_section: "第七章".into(),
                reach: "recurring".into(),
                longest_gap: 2,
                concentration: "spread".into(),
                curve: vec![0, 3, 0, 2],
            }],
            candidate_count: 1,
            total_mentions: 36,
            source: "noun_signals".into(),
            top_share: 0.3,
            top3_share: 0.55,
            singleton_share: 0.1,
            dominant_terms: vec!["雨".into()],
            section_count: 9,
            theme_score: Some(70.0),
        };
        let doc = doc_of(&paragraphs(9, 60, '字'));
        let prompt = theme_ai_prompt(&stats, &doc).unwrap();
        assert!(prompt.contains("【主题】"));
        assert!(prompt.contains("雨：11 次"));
        assert!(
            prompt.contains("【第二章】"),
            "clusters cite citable sections"
        );
        assert!(prompt.contains("词表来源：noun_signals"));
    }

    #[test]
    fn a_long_chapter_list_is_sampled_not_dumped() {
        let mut doc = doc_of(&paragraphs(15, 60, '字'));
        // Give each prose block its own chapter path.
        for (i, b) in doc.blocks.iter_mut().enumerate() {
            b.section_path = format!("第{i}章");
        }
        let plot = PlotStats {
            plotlines: vec![plotline("信", 12, "第0章", "第14章", "sustained")],
            thread_count: 1,
            main_plotlines: vec!["信".into()],
            sub_plotlines: vec![],
            turning_points: vec![],
            unresolved_threads: vec![],
            late_arrivals: vec![],
            coherence_score: 80.0,
            section_count: 15,
            readable: true,
            note: String::new(),
        };
        let prompt = arc_ai_prompt(&empty_structure(), &plot, &doc).unwrap();
        assert!(prompt.contains("共 15 章"), "the total is stated");
        assert!(prompt.contains("【第0章】"));
        assert!(prompt.contains("【第14章】"), "the last chapter is kept");
        // A fixed spread is listed, not the whole 15 — the unsampled middle drops out.
        assert!(prompt.contains("【第3章】"), "a quarter mark is kept");
        assert!(!prompt.contains("【第6章】"));
    }

    fn plotline(
        subject: &str,
        mentions: u32,
        first: &str,
        last: &str,
        shape: &str,
    ) -> crate::plot::Plotline {
        crate::plot::Plotline {
            subject: subject.into(),
            kind: "SIGNAL".into(),
            mentions,
            sections_touched: 5,
            coverage: 0.5,
            first_section: first.into(),
            last_section: last.into(),
            stages: vec![],
            longest_gap: 2,
            shape: shape.into(),
            is_main: true,
        }
    }

    fn empty_structure() -> crate::structure::StructureStats {
        crate::structure::StructureStats {
            landmarks: vec![],
            acts: vec![],
            models: vec![],
            issues: vec![],
            segment_count: 9,
            chunked: false,
            char_count: 540,
            turn_count: 0,
            readable: true,
            note: String::new(),
        }
    }

    // ---- Deep 档五个任务的门与内容 ----

    fn t1_base() -> crate::t1::T1Stats {
        crate::t1::T1Stats {
            sections: vec![],
            section_count: 9,
            title_blocks: 0,
            paragraph_blocks: 9,
            list_blocks: 0,
            block_type_distribution: vec![],
            longest_section: None,
            shortest_section: None,
            characters: vec![],
            arc: crate::t1::NarrativeArc {
                points: vec![],
                shape: "steady".into(),
            },
            entity_cooccurrences: vec![],
        }
    }

    fn empty_checklist() -> crate::checklist::ReviewChecklist {
        crate::checklist::ReviewChecklist {
            items: vec![],
            groups: vec![("结构".into(), 0)],
        }
    }

    #[test]
    fn a_text_without_persons_stays_silent_like_t1() {
        let doc = doc_of(&paragraphs(20, 60, '字'));
        let t1 = crate::t1::run_t1_analysis(&doc).unwrap();
        assert!(t1.characters.is_empty(), "precondition: no PERSON entities");
        assert!(char_arc_ai_prompt(&t1, &doc).is_none());
    }

    #[test]
    fn a_char_prompt_lists_profiles_with_citable_sections() {
        let mut t1 = t1_base();
        t1.characters = vec![crate::t1::CharacterProfile {
            name: "林冲".into(),
            mentions: 42,
            first_section: "第一章".into(),
            last_section: "第九章".into(),
            span_ratio: 0.38,
            top_cooccurrences: vec![("鲁智深".into(), 7)],
        }];
        let doc = doc_of(&paragraphs(9, 60, '字'));
        let first = char_arc_ai_prompt(&t1, &doc).unwrap();
        let prompt = char_arc_ai_prompt(&t1, &doc).unwrap();
        assert_eq!(first, prompt, "the prompt must be a pure function of input");
        assert!(prompt.contains("林冲"));
        assert!(prompt.contains("【第一章】"));
        assert!(prompt.contains("鲁智深 ×7"));
        assert!(prompt.contains("【章节清单】"));
    }

    #[test]
    fn a_conflict_free_text_says_nothing() {
        let doc = doc_of(&paragraphs(12, 60, '字'));
        let stats = crate::conflict::run_conflict_analysis(&doc).unwrap();
        assert_eq!(stats.total_hits, 0, "precondition: no conflict vocabulary");
        assert!(conflict_ai_prompt(&stats, &doc).is_none());
    }

    #[test]
    fn a_conflict_prompt_carries_families_peaks_and_chapters() {
        let mut parts = paragraphs(9, 60, '字');
        parts.push(
            "他们争吵着扑向对方，冲突在雨夜里到达顶点，追杀与复仇纠缠不清。".to_string(),
        );
        let doc = doc_of(&parts);
        let stats = crate::conflict::run_conflict_analysis(&doc).unwrap();
        assert!(stats.total_hits > 0);
        let prompt = conflict_ai_prompt(&stats, &doc).unwrap();
        assert!(prompt.contains("【测量】") || prompt.contains("冲突词汇共"));
        assert!(prompt.contains("冲突家族") || prompt.contains("人际"));
        assert!(prompt.contains("【章节清单】"));
    }

    #[test]
    fn a_plotline_prompt_lists_threads_with_their_stages() {
        let mut p = plotline("信", 12, "第一章", "第九章", "sustained");
        p.stages = vec![
            crate::plot::PlotlineStage {
                section: "第一章".into(),
                mentions: 3,
                gap_before: 0,
            },
            crate::plot::PlotlineStage {
                section: "第五章".into(),
                mentions: 5,
                gap_before: 3,
            },
        ];
        let plot = PlotStats {
            plotlines: vec![p],
            thread_count: 1,
            main_plotlines: vec!["信".into()],
            sub_plotlines: vec![],
            turning_points: vec![],
            unresolved_threads: vec![],
            late_arrivals: vec![],
            coherence_score: 80.0,
            section_count: 9,
            readable: true,
            note: String::new(),
        };
        let doc = doc_of(&paragraphs(9, 60, '字'));
        let prompt = plotline_ai_prompt(&plot, &doc).unwrap();
        assert!(prompt.contains("【线索】"));
        assert!(prompt.contains("第一章×3"));
        assert!(prompt.contains("第五章×5"));
        assert!(prompt.contains("主线"));
        assert!(prompt.contains("【章节清单】"));
    }

    #[test]
    fn advice_needs_a_dimension_to_point_at() {
        let a = crate::assessment::Assessment {
            overall: 0.0,
            dimensions: vec![],
            recommendations: vec![],
        };
        assert!(advice_ai_prompt(&a, &empty_checklist()).is_none());
    }

    #[test]
    fn an_advice_prompt_lists_scores_recommendations_and_the_checklist() {
        let a = crate::assessment::Assessment {
            overall: 58.0,
            dimensions: vec![crate::assessment::DimensionScore {
                key: "readability".into(),
                label: "可读性".into(),
                score: 54.0,
                detail: "等级「偏难读」".into(),
            }],
            recommendations: vec![crate::assessment::Recommendation {
                severity: "high".into(),
                dimension: "readability".into(),
                title: "可读性偏低".into(),
                detail: "拆分长句".into(),
            }],
        };
        let checklist = crate::checklist::ReviewChecklist {
            items: vec![crate::checklist::ChecklistItem {
                id: "long_section".into(),
                group: "结构".into(),
                label: "长段落未分节".into(),
                detail: "12 段超过 3000 字".into(),
                severity: "high".into(),
            }],
            groups: vec![("结构".into(), 1)],
        };
        let prompt = advice_ai_prompt(&a, &checklist).unwrap();
        assert!(prompt.contains("可读性 54 分"));
        assert!(prompt.contains("拆分长句"));
        assert!(prompt.contains("长段落未分节"));
        assert!(
            !prompt.contains("【章节清单】"),
            "advice points at dimensions, not places"
        );
    }

    #[test]
    fn an_empty_checklist_has_no_concerns_to_name() {
        let doc = doc_of(&paragraphs(9, 60, '字'));
        assert!(concerns_ai_prompt(&empty_checklist(), &doc).is_none());
    }

    #[test]
    fn a_concerns_prompt_lists_items_with_chapters() {
        let checklist = crate::checklist::ReviewChecklist {
            items: vec![crate::checklist::ChecklistItem {
                id: "long_section".into(),
                group: "结构".into(),
                label: "长段落未分节".into(),
                detail: "12 段超过 3000 字".into(),
                severity: "high".into(),
            }],
            groups: vec![("结构".into(), 1)],
        };
        let doc = doc_of(&paragraphs(9, 60, '字'));
        let prompt = concerns_ai_prompt(&checklist, &doc).unwrap();
        assert!(prompt.contains("长段落未分节"));
        assert!(prompt.contains("12 段"));
        assert!(prompt.contains("【章节清单】"));
    }
}
