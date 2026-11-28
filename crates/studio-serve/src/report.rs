//! Before/after diff report in the contract's `POST /diff-report` shape.
//!
//! The sidecar lays the two sides' numbers side by side and echoes whatever
//! host findings the request carries; it authors no verdict of its own.

use serde_json::Value;
use studio_import::TextFormat;

use crate::{contract, metrics};

/// How a value prints in the report. Null prints as a plain dash.
pub fn fmt_value(v: &Value) -> String {
    match v {
        Value::Null => "-".to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn fmt_num(x: f64) -> String {
    let s = format!("{:.4}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

pub fn diff_markdown(
    before: &str,
    after: &str,
    format: Option<&str>,
    findings: Option<&Value>,
) -> metrics::MetricsResult<String> {
    let format: TextFormat =
        metrics::text_format(format).map_err(metrics::MetricsError::Request)?;
    let a = metrics::compute(before, format)?;
    let b = metrics::compute(after, format)?;

    let mut lines = vec![
        "# Studio sidecar diff report".to_string(),
        String::new(),
        format!("- contract_version: {}", contract::contract_version()),
        format!("- sidecar_version: {}", metrics::SIDECAR_VERSION),
        format!("- before digest: {}", metrics::sha256_hex(before)),
        format!("- after digest: {}", metrics::sha256_hex(after)),
        String::new(),
        "| metric | unit | before | after | delta |".to_string(),
        "| --- | --- | ---: | ---: | ---: |".to_string(),
    ];

    let am = a.metrics.as_object().expect("metrics object");
    for (id, mv) in am {
        let va = &mv["value"];
        let vb = b.metrics.get(id).and_then(|m| m.get("value"));
        let delta = match (va, vb) {
            (Value::Number(x), Some(Value::Number(y))) => match (x.as_f64(), y.as_f64()) {
                (Some(x), Some(y)) => fmt_num(y - x),
                _ => "-".to_string(),
            },
            _ => "-".to_string(),
        };
        lines.push(format!(
            "| {} | {} | {} | {} | {} |",
            id,
            mv["unit"].as_str().unwrap_or("-"),
            fmt_value(va),
            fmt_value(vb.unwrap_or(&Value::Null)),
            delta
        ));
    }

    if let Some(Value::Array(items)) = findings {
        if !items.is_empty() {
            lines.push(String::new());
            lines.push("## Host findings (echoed unchanged)".to_string());
            for item in items {
                match item {
                    Value::String(s) => lines.push(format!("- {s}")),
                    other => lines.push(format!("- {other}")),
                }
            }
        }
    }

    Ok(lines.join("\n") + "\n")
}
