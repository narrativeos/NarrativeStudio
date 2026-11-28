//! Mapping from studio-analysis stats to the contract's `/metrics` wire shape.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use studio_analysis::{run_pacing_analysis, run_voice_analysis, PacingStats, VoiceStats};
use studio_core::error::Result as StudioResult;
use studio_import::{parse_plain_text, TextFormat};

use crate::contract;

pub const SIDECAR_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CAPABILITIES: &[&str] = &["doc-metrics", "diff-report", "reference"];

/// Note served for ids the contract marks as planned (null value, gaps list).
const PLANNED_NOTE: &str = "planned: not measured in contract v1";

#[derive(Debug, thiserror::Error)]
pub enum MetricsError {
    #[error(transparent)]
    Analysis(#[from] studio_core::error::StudioError),
    #[error("{0}")]
    Request(String),
}

pub type MetricsResult<T> = std::result::Result<T, MetricsError>;

pub fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Wire `format` field to the importer's format. Absent means markdown, the
/// contract default; anything unknown is a request error, not a silent guess.
pub fn text_format(format: Option<&str>) -> std::result::Result<TextFormat, String> {
    match format.unwrap_or("markdown") {
        "markdown" | "md" => Ok(TextFormat::Markdown),
        "txt" | "text" | "plain" => Ok(TextFormat::Txt),
        other => Err(format!("unknown format: {other}")),
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn num(x: f64) -> Value {
    json!(round2(x))
}

#[derive(Clone)]
struct ComputedMetric {
    value: Value,
    note: Option<String>,
}

fn computed(value: Value) -> ComputedMetric {
    ComputedMetric { value, note: None }
}

fn planned(note: &str) -> ComputedMetric {
    ComputedMetric {
        value: Value::Null,
        note: Some(note.to_string()),
    }
}

pub struct Computed {
    /// Map of metric id -> MetricValue, studio slice only.
    pub metrics: Value,
    pub measured: usize,
    pub planned_count: usize,
}

/// Compute the studio-owned slice of the contract for one plain text.
pub fn compute(text: &str, format: TextFormat) -> StudioResult<Computed> {
    let doc = parse_plain_text("sidecar", text, format)?;
    let voice = run_voice_analysis(&doc)?;
    let pacing = run_pacing_analysis(&doc)?;

    // Computed per contract id. Contract metadata is echoed from the contract
    // below; this map only decides the `value` and an optional extra note.
    let mut raw: BTreeMap<&'static str, ComputedMetric> = BTreeMap::new();

    raw.insert("sentence.len_cv", computed(num(voice.sentence_cv)));
    raw.insert("sentence.len_sd", computed(num(voice.sentence_stdev)));
    raw.insert(
        "sentence.avg_chars",
        computed(num(voice.avg_sentence_chars)),
    );
    raw.insert(
        "sentence.min_chars",
        computed(json!(voice.shortest_sentence)),
    );
    raw.insert(
        "sentence.max_chars",
        computed(json!(voice.longest_sentence)),
    );
    raw.insert("sentence.band_share", planned(PLANNED_NOTE));
    raw.insert("clause.len_sd", planned(PLANNED_NOTE));

    raw.insert("paragraph.len_sd", computed(num(voice.paragraph_stdev)));
    raw.insert(
        "paragraph.avg_chars",
        computed(num(voice.avg_paragraph_chars)),
    );
    raw.insert(
        "paragraph.single_share",
        if voice.paragraph_count > 0 {
            computed(num(
                voice.single_sentence_paragraphs as f64 / voice.paragraph_count as f64
            ))
        } else {
            planned("no paragraphs in this text")
        },
    );

    raw.insert(
        "section.count",
        ComputedMetric {
            value: json!(pacing.segment_count),
            note: pacing
                .chunked
                .then(|| "chunked: too few sections; segments are block chunks".to_string()),
        },
    );
    raw.insert("section.len_cv", section_len_cv(&pacing));

    raw.insert("lexical.mtld", planned(PLANNED_NOTE));
    raw.insert("lexical.mattr", planned(PLANNED_NOTE));

    // Punctuation rates come from voice.marks: on a text-only import the t0
    // token-derived counts are unmeasured (token_source: "none"), so t0 is
    // deliberately not consulted for any number on this surface.
    raw.insert("punct.dash_per_1k", mark_per_1k(&voice, '—'));
    raw.insert("punct.dunhao_per_1k", mark_per_1k(&voice, '、'));
    raw.insert("punct.semicolon_per_1k", mark_per_1k(&voice, '；'));
    raw.insert("punct.colon_per_1k", mark_per_1k(&voice, '：'));
    raw.insert("punct.quote_per_1k", mark_per_1k(&voice, '\u{201c}'));
    raw.insert("punct.all_per_1k", all_marks_per_1k(&voice));

    raw.insert("x.number_density", planned(PLANNED_NOTE));
    // Sentence-length dispersion of this text. The contract's own note already
    // warns that measured before/after difference showed no effect; this value
    // must never reach a findings path (report_only in the contract echoes it).
    raw.insert("x.rhythm_artificiality", computed(num(voice.sentence_cv)));

    let contract = contract::contract();
    let defs = contract["metrics"]
        .as_object()
        .expect("contract metrics is an object");

    let mut out = Map::new();
    let mut measured = 0usize;
    let mut planned_count = 0usize;
    for (id, def) in defs {
        // Owner rule: langfixer-owned ids never appear on this surface.
        if def.get("owner").and_then(Value::as_str) != Some("studio") {
            continue;
        }
        let entry = raw
            .get(id.as_str())
            .cloned()
            .unwrap_or_else(|| planned("planned: no source in this build"));
        if entry.value.is_null() {
            planned_count += 1;
        } else {
            measured += 1;
        }
        let mut obj = Map::new();
        obj.insert("value".to_string(), entry.value);
        obj.insert(
            "unit".to_string(),
            def.get("unit")
                .cloned()
                .unwrap_or_else(|| json!(default_unit(id))),
        );
        obj.insert(
            "formula_rev".to_string(),
            def.get("formula_rev").cloned().unwrap_or(json!(1)),
        );
        obj.insert(
            "grade".to_string(),
            def.get("grade").cloned().unwrap_or(Value::Null),
        );
        obj.insert("owner".to_string(), json!("studio"));
        obj.insert(
            "report_only".to_string(),
            def.get("report_only").cloned().unwrap_or(json!(true)),
        );
        obj.insert(
            "human_ref".to_string(),
            def.get("human_ref")
                .cloned()
                .unwrap_or_else(|| json!({ "value": null, "round": null, "status": "pending" })),
        );
        let note = join_notes(
            def.get("note").and_then(Value::as_str),
            entry.note.as_deref(),
        );
        if let Some(n) = note {
            obj.insert("note".to_string(), json!(n));
        }
        out.insert(id.clone(), Value::Object(obj));
    }

    Ok(Computed {
        metrics: Value::Object(out),
        measured,
        planned_count,
    })
}

/// `/metrics` response for one text. A client-supplied `digest`, when present,
/// must equal the server-side sha256 of `text` or the request is rejected;
/// the digest is always the server's own computation.
pub fn metrics_response(
    text: &str,
    format: Option<&str>,
    digest: Option<&str>,
) -> MetricsResult<Value> {
    let format = text_format(format).map_err(MetricsError::Request)?;
    let computed = compute(text, format)?;
    let text_digest = sha256_hex(text);
    if let Some(want) = digest {
        if want != text_digest {
            return Err(MetricsError::Request(
                "digest does not match the text".to_string(),
            ));
        }
    }
    Ok(json!({
        "contract_version": contract::contract_version(),
        "sidecar_version": SIDECAR_VERSION,
        "text_digest": text_digest,
        "coverage": {
            "studio_total": computed.measured + computed.planned_count,
            "measured": computed.measured,
            "planned": computed.planned_count,
        },
        "metrics": computed.metrics,
    }))
}

/// CV of section character counts — the contract derives this from
/// pacing.points rather than measuring it in studio-analysis.
fn section_len_cv(pacing: &PacingStats) -> ComputedMetric {
    let lens: Vec<f64> = pacing.points.iter().map(|p| p.char_count as f64).collect();
    if lens.len() < 2 {
        return planned("derived: needs at least two sections");
    }
    let mean = lens.iter().sum::<f64>() / lens.len() as f64;
    if mean <= 0.0 {
        return planned("derived: sections carry no characters");
    }
    let variance = lens.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / lens.len() as f64;
    computed(num(variance.sqrt() / mean))
}

fn mark_per_1k(voice: &VoiceStats, mark: char) -> ComputedMetric {
    match voice.marks.iter().find(|m| m.mark.starts_with(mark)) {
        Some(m) => computed(json!(round2(m.per_1000))),
        None => planned("mark missing from this build's mark set"),
    }
}

/// Total of the 14 mark classes over visible characters, per thousand.
fn all_marks_per_1k(voice: &VoiceStats) -> ComputedMetric {
    if voice.char_count == 0 {
        return planned("no visible characters");
    }
    let total: u64 = voice.marks.iter().map(|m| m.count as u64).sum();
    computed(num(total as f64 * 1000.0 / voice.char_count as f64))
}

/// The contract draft leaves unit off two studio ids; wireRules still require
/// one, so they carry a stated default until the contract assigns one.
fn default_unit(id: &str) -> &'static str {
    match id {
        "x.rhythm_artificiality" => "ratio",
        "x.number_density" => "per_1000",
        _ => "count",
    }
}

fn join_notes(contract_note: Option<&str>, computed_note: Option<&str>) -> Option<String> {
    match (contract_note, computed_note) {
        (Some(a), Some(b)) => Some(format!("{a}; {b}")),
        (Some(a), None) => Some(a.to_string()),
        (None, Some(b)) => Some(b.to_string()),
        (None, None) => None,
    }
}
