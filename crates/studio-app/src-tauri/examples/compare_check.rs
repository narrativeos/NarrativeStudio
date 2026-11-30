//! Validate the multi-project comparison headlessly, the way `analyze_projects`
//! runs it: import two real TraceView folders into a throwaway DuckDB, run the
//! full analysis bundle for each, and print the table the Compare page shows
//! plus the top-word side-by-side.
//!
//! Usage: cargo run -p studio-app --example compare_check [folder_a] [folder_b]

use std::path::Path;
use std::time::Instant;

use studio_analysis::{
    run_assessment, run_cliche_analysis, run_conflict_analysis, run_dialogue_analysis,
    run_explicit_analysis, run_pacing_analysis, run_plot_analysis, run_review_checklist,
    run_setting_analysis, run_structure_analysis, run_t0_analysis, run_t1_analysis,
    run_theme_analysis, run_timeline_analysis, run_voice_analysis, Assessment, ChecklistSource,
    ClicheStats, ConflictStats, DialogueStats, ExplicitStats, PacingStats, PlotStats, SettingStats,
    StructureStats, T0Stats, T1Stats, ThemeStats, TimelineStats, VoiceStats,
};
use studio_core::project::Project;
use studio_import::parse_semantic_result_enriched;
use studio_storage::{create, load_project_documents, run_migrations, save_document};
use uuid::Uuid;

fn analyze_folder(conn: &duckdb::Connection, pid: Uuid, name: &str) -> Bundle {
    let docs = load_project_documents(conn, pid).expect("load documents");
    let mut merged = studio_core::document::DocumentData {
        doc_id: Uuid::new_v4(),
        title: String::new(),
        blocks: Vec::new(),
        total_word_count: 0,
        total_char_count: 0,
    };
    for doc in docs {
        merged.total_word_count += doc.total_word_count;
        merged.total_char_count += doc.total_char_count;
        merged.blocks.extend(doc.blocks);
    }

    let t = Instant::now();
    let t0 = run_t0_analysis(&merged).expect("t0");
    let t1 = run_t1_analysis(&merged).expect("t1");
    let plot = run_plot_analysis(&merged).expect("plot");
    let pacing = run_pacing_analysis(&merged).expect("pacing");
    let conflict = run_conflict_analysis(&merged).expect("conflict");
    let theme = run_theme_analysis(&merged).expect("theme");
    let setting = run_setting_analysis(&merged).expect("setting");
    let cliche = run_cliche_analysis(&merged).expect("cliche");
    let dialogue = run_dialogue_analysis(&merged).expect("dialogue");
    let explicit = run_explicit_analysis(&merged).expect("explicit");
    let structure = run_structure_analysis(&merged, &pacing, &plot).expect("structure");
    let timeline = run_timeline_analysis(&merged).expect("timeline");
    let voice = run_voice_analysis(&merged).expect("voice");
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
    println!(
        "[analyze] {}: full bundle in {:.1}s ({} checklist items, overall {:.1})",
        name,
        t.elapsed().as_secs_f64(),
        checklist.items.len(),
        assessment.overall
    );
    Bundle {
        t0,
        t1,
        plot,
        pacing,
        conflict,
        theme,
        setting,
        cliche,
        dialogue,
        explicit,
        structure,
        timeline,
        voice,
        assessment,
    }
}

fn entity_total(t0: &T0Stats) -> u64 {
    t0.entity_counts.iter().map(|(_, c)| *c as u64).sum()
}

/// A display name short enough to keep the table columns aligned.
fn truncate(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 6 {
        s.to_string()
    } else {
        chars[..6].iter().collect()
    }
}

/// Import one TraceView folder into `conn` exactly as `run_import` does: parse
/// the semantic result with its popo TOC and term enrichments, create the
/// project row, and write the document. Returns (id, name).
fn import_folder(conn: &duckdb::Connection, dir: &Path) -> (Uuid, String) {
    let semantic = std::fs::read_to_string(dir.join("semantic/semantic_result.json"))
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let popo = std::fs::read_to_string(dir.join("popo/popo_result.json")).ok();
    let term = std::fs::read_to_string(dir.join("semantic/term_result.json")).ok();

    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("project.json")).unwrap()).unwrap();
    let name = meta
        .get("ProjectName")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported Project")
        .to_string();

    let t = Instant::now();
    let doc = parse_semantic_result_enriched(&semantic, popo.as_deref(), term.as_deref())
        .unwrap_or_else(|e| panic!("{}: parse failed: {e}", dir.display()));
    println!(
        "[import] {}: {} blocks, {} chars, parsed in {:.1}s",
        name,
        doc.blocks.len(),
        doc.total_char_count,
        t.elapsed().as_secs_f64()
    );

    let mut project = Project::new(&name);
    project.source_path = Some(dir.display().to_string());
    let project = create(conn, &project).expect("create project");
    let t = Instant::now();
    save_document(conn, project.project_id, &doc, None).expect("save document");
    println!(
        "[import] {} saved in {:.1}s",
        name,
        t.elapsed().as_secs_f64()
    );
    (project.project_id, name)
}

/// Every pass `analyze_project_inner` runs, minus the cache (a fresh database
/// can only miss it).
struct Bundle {
    t0: T0Stats,
    t1: T1Stats,
    #[allow(dead_code)]
    plot: PlotStats,
    #[allow(dead_code)]
    pacing: PacingStats,
    #[allow(dead_code)]
    conflict: ConflictStats,
    #[allow(dead_code)]
    theme: ThemeStats,
    #[allow(dead_code)]
    setting: SettingStats,
    #[allow(dead_code)]
    cliche: ClicheStats,
    #[allow(dead_code)]
    dialogue: DialogueStats,
    #[allow(dead_code)]
    explicit: ExplicitStats,
    #[allow(dead_code)]
    structure: StructureStats,
    #[allow(dead_code)]
    timeline: TimelineStats,
    voice: VoiceStats,
    assessment: Assessment,
}
fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let defaults = [
        "/Users/futuremeng/.TraceView/出版学基础教程-合稿3.0".to_string(),
        "/Users/futuremeng/.TraceView/出版学基础正文_2".to_string(),
    ];
    let dirs: Vec<&str> = if given.is_empty() {
        defaults.iter().map(String::as_str).collect()
    } else {
        given.iter().map(String::as_str).collect()
    };
    assert!(dirs.len() >= 2, "need two project folders");

    let db_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/tmp/compare_check.duckdb");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&db_path);
    let conn = duckdb::Connection::open(&db_path).expect("open temp duckdb");
    run_migrations(&conn).expect("migrations");

    let mut books = Vec::new();
    for dir in dirs {
        let (pid, name) = import_folder(&conn, Path::new(dir));
        let bundle = analyze_folder(&conn, pid, &name);
        books.push((name, bundle));
    }

    // The Compare page's metric table, side by side.
    println!("\n== 多项目对比（Compare 页同款指标）==");
    println!(
        "{:<10}{}",
        "",
        books
            .iter()
            .map(|(n, _)| format!("{:>14}", truncate(n)))
            .collect::<Vec<_>>()
            .join("")
    );
    let rows: Vec<(&str, Vec<String>)> = vec![
        (
            "词数",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", b.t0.word_count))
                .collect(),
        ),
        (
            "标点",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", b.t0.punctuation_count))
                .collect(),
        ),
        (
            "文本块",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", b.t0.block_count))
                .collect(),
        ),
        (
            "段落数",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", b.t1.section_count))
                .collect(),
        ),
        (
            "实体",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", entity_total(&b.t0)))
                .collect(),
        ),
        (
            "名词信号",
            books
                .iter()
                .map(|(_, b)| format!("{:>14}", b.t0.noun_signal_count))
                .collect(),
        ),
        (
            "平均句长",
            books
                .iter()
                .map(|(_, b)| format!("{:>14.1}", b.t0.avg_sentence_length))
                .collect(),
        ),
        (
            "句长离散",
            books
                .iter()
                .map(|(_, b)| format!("{:>14.2}", b.voice.sentence_cv))
                .collect(),
        ),
        (
            "每句子句数",
            books
                .iter()
                .map(|(_, b)| format!("{:>14.2}", b.voice.clauses_per_sentence))
                .collect(),
        ),
        (
            "第一人称占比",
            books
                .iter()
                .map(|(_, b)| format!("{:>13.0}%", b.voice.pronouns.first_share * 100.0))
                .collect(),
        ),
        (
            "综合评估",
            books
                .iter()
                .map(|(_, b)| format!("{:>14.1}", b.assessment.overall))
                .collect(),
        ),
    ];
    for (label, values) in &rows {
        println!("{:<10}{}", label, values.join(""));
    }

    // Top-word comparison, the same union-by-max the page builds (top_words
    // is truncated to 50 per book, so a word a book did not report is not a
    // zero — it ranked below that book's cut, and prints as “—”).
    let mut freq: std::collections::HashMap<String, Vec<Option<u32>>> =
        std::collections::HashMap::new();
    for (bi, (_, b)) in books.iter().enumerate() {
        for (w, c) in &b.t0.top_words {
            let e = freq
                .entry(w.clone())
                .or_insert_with(|| vec![None; books.len()]);
            e[bi] = Some(*c);
        }
    }
    let max_of = |cs: &[Option<u32>]| cs.iter().filter_map(|c| *c).max().unwrap_or(0);
    let mut words: Vec<_> = freq.into_iter().collect();
    words.sort_by(|a, b| max_of(&b.1).cmp(&max_of(&a.1)).then_with(|| a.0.cmp(&b.0)));
    println!("\n== 高频词 Top 20（各书计数；— = 未进该书前列）==");
    for (w, cs) in words.iter().take(20) {
        let line = cs
            .iter()
            .map(|c| match c {
                Some(c) => format!("{c:>14}"),
                None => format!("{:>14}", "—"),
            })
            .collect::<Vec<_>>()
            .join("");
        println!("{w:<12}{line}");
    }

    // Punctuation, counted apart from the words above.
    for (name, b) in &books {
        let top =
            b.t0.top_punctuation
                .iter()
                .take(8)
                .map(|(p, c)| format!("{p}({c})"))
                .collect::<Vec<_>>()
                .join(" ");
        println!(
            "\n== 标点（{name}）== 共 {} 处: {top}",
            b.t0.punctuation_count
        );
    }

    let mut pfreq: std::collections::HashMap<String, Vec<Option<u32>>> =
        std::collections::HashMap::new();
    for (bi, (_, b)) in books.iter().enumerate() {
        for (p, c) in &b.t0.top_punctuation {
            let e = pfreq
                .entry(p.clone())
                .or_insert_with(|| vec![None; books.len()]);
            e[bi] = Some(*c);
        }
    }
    let mut marks: Vec<_> = pfreq.into_iter().collect();
    marks.sort_by(|a, b| max_of(&b.1).cmp(&max_of(&a.1)).then_with(|| a.0.cmp(&b.0)));
    println!("\n== 高频标点 Top 12（各书计数）==");
    for (p, cs) in marks.iter().take(12) {
        let line = cs
            .iter()
            .map(|c| match c {
                Some(c) => format!("{c:>14}"),
                None => format!("{:>14}", "—"),
            })
            .collect::<Vec<_>>()
            .join("");
        println!("{p:<12}{line}");
    }

    let _ = std::fs::remove_file(&db_path);
    println!("\nOK: two-book compare pipeline passed.");
}
