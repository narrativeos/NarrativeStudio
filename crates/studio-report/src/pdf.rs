//! PDF for a stored Markdown report — typeset by typst, one click to `.pdf`.
//!
//! Like `html.rs` this is a rendering of the *stored Markdown*, not a second
//! renderer over the analysis: `render_typst` covers exactly the Markdown
//! `markdown.rs` emits, so the PDF and the Markdown file can never disagree
//! about a number, and the wording lives in one place.
//!
//! typst is what lets the export produce a real `.pdf` with one click on every
//! platform: it is a pure-Rust typesetting engine, so no browser and no print
//! dialog is involved. Latin glyphs come from the fonts embedded through
//! `typst-assets`; CJK glyphs fall back to a CJK-capable system font, which
//! typst picks automatically from the fonts loaded by fontdb. The page setup
//! mirrors the print HTML (A4, same margins) so the two exports read as the
//! same document.

use chrono::{DateTime, Datelike, Timelike, Utc};
use studio_core::error::{Result, StudioError};
use typst::diag::FileError;
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::html::{parse_blocks, Align, Block};

/// Render the report Markdown as typst markup: the intermediate the PDF is
/// compiled from. Deterministic — same Markdown, same bytes.
pub fn render_typst(markdown: &str) -> String {
    let blocks = parse_blocks(markdown);

    // Same title choice the print HTML makes: the report's own H1.
    let title = blocks.iter().find_map(|block| match block {
        Block::Heading(1, text) => Some(escape_string(text)),
        _ => None,
    });

    let mut out = String::new();
    match title {
        Some(title) => out.push_str(&format!("#set document(title: \"{title}\")\n")),
        None => out.push_str("#set document(title: \"NarrativeStudio 分析报告\")\n"),
    }
    out.push_str(PREAMBLE);

    for block in &blocks {
        match block {
            Block::Heading(level, text) => {
                out.push_str(&format!(
                    "{} {}\n\n",
                    "=".repeat(*level),
                    inline_typst(text)
                ));
            }
            Block::Paragraph(text) => {
                // Consecutive plain lines stay separate visual lines: a report
                // writes one sentence per line, and joining them with a space
                // would insert one in the middle of Chinese text. A trailing
                // backslash is typst's forced line break.
                let lines: Vec<String> = text.lines().map(inline_typst).collect();
                out.push_str(&lines.join("\\\n"));
                out.push_str("\n\n");
            }
            Block::List(items) => {
                for item in items {
                    out.push_str(&format!("- {}\n", inline_typst(item)));
                }
                out.push('\n');
            }
            Block::Table {
                header,
                align,
                rows,
            } => {
                out.push_str("#table(\n  columns: (");
                for _ in 0..header.len() {
                    out.push_str("auto, ");
                }
                out.push_str("),\n  align: (");
                for alignment in align.iter().take(header.len()) {
                    out.push_str(&format!("{}, ", align_typst(alignment)));
                }
                out.push_str("),\n  table.header(");
                for cell in header {
                    out.push_str(&format!("{}, ", header_cell(cell)));
                }
                out.push_str("),\n");
                for row in rows {
                    for index in 0..header.len() {
                        // A short row is padded rather than shifted: a missing
                        // cell must read as empty, not move the columns left.
                        let cell = row.get(index).copied().unwrap_or("");
                        out.push_str(&format!("  {}, ", cell_content(cell)));
                    }
                    out.push('\n');
                }
                out.push_str(")\n\n");
            }
            Block::Divider => out.push_str("#line(length: 100%, stroke: 0.6pt + gray)\n\n"),
        }
    }

    out
}

/// Compile the report Markdown straight to PDF bytes.
pub fn render_pdf(markdown: &str) -> Result<Vec<u8>> {
    let world = ReportWorld::new(&render_typst(markdown));
    let outcome = typst::compile::<PagedDocument>(&world);
    let document = outcome.output.map_err(|errors| {
        let messages: Vec<String> = errors
            .into_iter()
            .map(|diagnostic| diagnostic.message.to_string())
            .collect();
        StudioError::Validation(format!("typst 编译失败：\n{}", messages.join("\n")))
    })?;
    typst_pdf::pdf(&document, &PdfOptions::default()).map_err(|diagnostics| {
        let messages: Vec<String> = diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message.to_string())
            .collect();
        StudioError::Validation(format!("PDF 生成失败：\n{}", messages.join("\n")))
    })
}

fn align_typst(align: &Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

fn cell_content(text: &str) -> String {
    let inline = inline_typst(text);
    if inline.is_empty() {
        "[]".to_string()
    } else {
        format!("[{inline}]")
    }
}

fn header_cell(text: &str) -> String {
    let inline = inline_typst(text);
    if inline.is_empty() {
        "[]".to_string()
    } else {
        format!("[*{inline}*]")
    }
}

/// Inline Markdown → inline typst markup: the report's `` `code` ``,
/// `**strong**` and `_em_` map onto the same typst constructs; everything
/// else is escaped, so an analysed document can never reach the file as
/// typst code.
fn inline_typst(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut index = 0;

    while index < chars.len() {
        match chars[index] {
            '\\' if chars.get(index + 1) == Some(&'|') => {
                // A literal pipe from a table cell: typst needs it escaped.
                out.push_str("\\|");
                index += 2;
            }
            '`' => match find_char(&chars, index + 1, '`') {
                Some(end) => {
                    out.push('`');
                    out.extend(&chars[index + 1..end]);
                    out.push('`');
                    index = end + 1;
                }
                None => {
                    out.push_str("\\`");
                    index += 1;
                }
            },
            '*' if chars.get(index + 1) == Some(&'*') => match find_pair(&chars, index + 2, '*') {
                Some(end) => {
                    out.push('*');
                    out.push_str(&inline_typst(
                        &chars[index + 2..end].iter().collect::<String>(),
                    ));
                    out.push('*');
                    index = end + 2;
                }
                None => {
                    out.push_str("\\*");
                    index += 1;
                }
            },
            '_' if is_emphasis_open(&chars, index) => {
                match find_emphasis_close(&chars, index + 1) {
                    Some(end) => {
                        out.push('_');
                        out.push_str(&inline_typst(
                            &chars[index + 1..end].iter().collect::<String>(),
                        ));
                        out.push('_');
                        index = end + 1;
                    }
                    None => {
                        out.push_str("\\_");
                        index += 1;
                    }
                }
            }
            other => {
                escape_char(other, &mut out);
                index += 1;
            }
        }
    }

    out
}

/// Characters typst's markup gives a meaning to. Escaping any of them is
/// always safe, so that is what every other occurrence becomes.
fn escape_char(c: char, out: &mut String) {
    if matches!(
        c,
        '\\' | '#'
            | '$'
            | '%'
            | '&'
            | '*'
            | '_'
            | '`'
            | '<'
            | '>'
            | '@'
            | '|'
            | '['
            | ']'
            | '{'
            | '}'
            | '"'
    ) {
        out.push('\\');
    }
    out.push(c);
}

/// Escape for the inside of a typst *string* literal (the document title).
fn escape_string(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        escape_char(c, &mut out);
    }
    out
}

fn is_emphasis_open(chars: &[char], index: usize) -> bool {
    let before_ok = index == 0 || !is_word(chars[index - 1]);
    let next_ok = chars
        .get(index + 1)
        .is_some_and(|c| !c.is_whitespace() && *c != '_');
    before_ok && next_ok
}

fn find_emphasis_close(chars: &[char], from: usize) -> Option<usize> {
    (from..chars.len())
        .find(|&i| chars[i] == '_' && (i + 1 >= chars.len() || !is_word(chars[i + 1])))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '`'
}

fn find_char(chars: &[char], from: usize, target: char) -> Option<usize> {
    (from..chars.len()).find(|&i| chars[i] == target)
}

fn find_pair(chars: &[char], from: usize, target: char) -> Option<usize> {
    (from..chars.len().saturating_sub(1)).find(|&i| chars[i] == target && chars[i + 1] == target)
}

/// A4 with the print HTML's margins, a CJK-capable font stack, and a type
/// size chosen to read like the printed report. Latin glyphs come from the
/// embedded fonts; CJK glyphs fall back to whatever CJK font the machine has.
const PREAMBLE: &str = r#"#set page(paper: "a4", margin: (top: 16mm, x: 14mm, bottom: 18mm))
#set text(
  font: ("Noto Serif CJK SC", "Noto Serif SC", "Source Han Serif SC", "Songti SC", "PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC"),
  size: 10.5pt,
  lang: "zh",
)
#set par(leading: 0.7em, justify: false)
#set heading(numbering: none)
#show raw: set text(size: 9pt)
#show table: set text(size: 9.5pt)
#show table: set par(leading: 0.55em)

"#;

/// The CJK families worth copying out of the system font database: the
/// Simplified-Chinese faces of each platform's default fonts, plus the
/// pan-CJK ones Linux ships.
const CJK_FAMILIES: &[&str] = &[
    "PingFang SC",
    "Songti SC",
    "Heiti SC",
    "STHeiti",
    "Hiragino Sans GB",
    "Microsoft YaHei",
    "SimSun",
    "SimHei",
    "Noto Sans CJK SC",
    "Noto Serif CJK SC",
    "Noto Sans SC",
    "Noto Serif SC",
    "Source Han Sans SC",
    "Source Han Serif SC",
    "WenQuanYi Micro Hei",
    "Sarasa Gothic SC",
    "Droid Sans Fallback",
];

/// The smallest `World` typst accepts: one in-memory source, the embedded
/// fonts, no filesystem and no network. The report export never imports a
/// file, so nothing else is reachable from the document.
struct ReportWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: FileId,
    source: Source,
}

impl ReportWorld {
    fn new(markup: &str) -> Self {
        // The embedded Latin fonts are deterministic; CJK glyphs come from
        // whatever CJK-capable font the machine has (typst falls back to any
        // loaded font that covers a glyph), so Chinese renders on every
        // platform even though typst itself stopped bundling CJK fonts. Only
        // the CJK families are copied out of the system database — the rest
        // would be hundreds of irrelevant megabytes.
        let mut fonts: Vec<Font> = typst_assets::fonts()
            .filter_map(|data| Font::new(Bytes::new(data), 0))
            .collect();
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        for info in db.faces() {
            if !info
                .families
                .iter()
                .any(|(family, _)| CJK_FAMILIES.contains(&family.as_str()))
            {
                continue;
            }
            if let Some((data, index)) =
                db.with_face_data(info.id, |data, index| (data.to_vec(), index))
            {
                fonts.extend(Font::new(Bytes::new(data), index));
            }
        }
        let main = FileId::new(RootedPath::new(
            VirtualRoot::Project,
            // A constant, well-formed path: parsing cannot fail here.
            VirtualPath::new("main.typ").expect("valid virtual path"),
        ));
        Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            main,
            source: Source::new(main, markup.to_string()),
        }
    }
}

impl World for ReportWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> std::result::Result<Source, FileError> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(std::path::PathBuf::from(
                id.vpath().get_with_slash(),
            )))
        }
    }

    fn file(&self, id: FileId) -> std::result::Result<Bytes, FileError> {
        if id == self.main {
            Ok(Bytes::from_string(self.source.text().to_string()))
        } else {
            Err(FileError::NotFound(std::path::PathBuf::from(
                id.vpath().get_with_slash(),
            )))
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        let now: DateTime<Utc> = Utc::now();
        Datetime::from_ymd_hms(
            now.year(),
            now.month() as u8,
            now.day() as u8,
            now.hour() as u8,
            now.minute() as u8,
            now.second() as u8,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> String {
        "# 测试 分析报告\n\n字数：1234。\n\n## 概览\n\n- 章节：3\n- 块：42\n\n| 指标 | 值 |\n| --- | ---: |\n| 字数 | 1234 |\n\n---\n\n**建议**：见 `checklist`。\n"
            .to_string()
    }

    #[test]
    fn typst_is_deterministic() {
        // Same Markdown, same markup: what lets a re-export be trusted to be
        // the same document the earlier export produced.
        assert_eq!(render_typst(&sample()), render_typst(&sample()));
    }

    #[test]
    fn comparison_markdown_lays_out_as_pdf() {
        // The Compare export pipes the compare renderer straight into this
        // renderer; its tables — including the — gap cells — must survive
        // typst the same way the single-project report's do.
        use crate::compare::{render_compare_markdown, CompareInput, CompareProject};
        let a = CompareProject {
            name: "书A",
            top_words: vec![("的".into(), 7916), ("出版".into(), 6207)],
            ..Default::default()
        };
        let b = CompareProject {
            name: "书B",
            top_words: vec![("的".into(), 10476), ("sub".into(), 1193)],
            ..Default::default()
        };
        let md = render_compare_markdown(&CompareInput {
            generated_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T08:30:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            projects: vec![a, b],
            failed: vec![],
        });
        let pdf = render_pdf(&md).expect("comparison PDF");
        assert!(pdf.starts_with(b"%PDF"));
    }

    #[test]
    fn typst_maps_the_report_markdown() {
        let out = render_typst(&sample());
        assert!(
            out.starts_with("#set document(title: \"测试 分析报告\")"),
            "{out}"
        );
        assert!(out.contains("= 测试 分析报告"));
        assert!(out.contains("== 概览"));
        assert!(out.contains("- 章节：3"));
        assert!(out.contains("columns: (auto, auto, )"));
        assert!(out.contains("align: (left, right, )"));
        assert!(out.contains("[*指标*]"));
        assert!(out.contains("#line(length: 100%"));
        assert!(out.contains("*建议*：见 `checklist`。"), "{out}");
    }

    #[test]
    fn pdf_compiles_with_cjk() {
        let bytes = render_pdf(&sample()).expect("the sample report compiles");
        assert!(
            bytes.starts_with(b"%PDF"),
            "not a PDF: {:?}",
            &bytes[..bytes.len().min(16)]
        );
        assert!(
            bytes.len() > 5_000,
            "suspiciously small for a PDF with embedded glyphs: {}",
            bytes.len()
        );
    }

    #[test]
    fn markup_escapes_text_that_looks_like_code() {
        // Analysed text is content, never typst code: a line quoting a
        // typst-looking snippet must survive as literal text.
        let out = render_typst("# 报告\n\n这里写了 #table(columns: 1) 和 <tag> 与 [x]。\n");
        assert!(out.contains("\\#table(columns: 1)"), "{out}");
        assert!(out.contains("\\<tag\\>"));
        assert!(out.contains("\\[x\\]"));
        // And it still compiles — the escapes kept it out of code mode.
        assert!(render_pdf("# 报告\n\n这里写了 #table(columns: 1)。\n").is_ok());
    }
}
