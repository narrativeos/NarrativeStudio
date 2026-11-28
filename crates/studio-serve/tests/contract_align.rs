//! Contract alignment: every number the sidecar serves must agree with the
//! vendored contract in `crates/studio-serve/contract/metrics.v1.json` — the
//! same file the LangFixer host's mirror test reads, so a drift on either
//! side fails a test here or there before it can ship.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use studio_import::TextFormat;
use studio_serve::{contract, metrics, report};

/// Two sections, 24 sentences, and every mark class the contract counts
/// (、 ； ： — “ ”). Long enough that voice never treats it as unformed.
const BEFORE: &str = r#"# 清晨的交通

## 第一节

那天早会的结论其实并不意外。
他沉默了一会儿，才补上一句。
会议室只有六个人，没有人看手机。
白板上写着三个词：节奏、密度、克制。
她把报告推过去，纸页蹭过桌面。
数据不算差；也不算好。
没有人鼓掌，也没有人反对。
散会时走廊的灯已经亮了。
电梯里遇见老周，他只点了点头。
楼下咖啡馆排着长队。
他点了一杯美式，站在窗边喝完。
手机里躺着十七条未读消息。

## 第二节

第二天他把上一版稿子里所有破折号都换成了句号——效果并没有想象中那么戏剧化，只是读起来慢了一点。
老周发来消息，说评审意见集中在三处：开头太绕、中段太顺、结尾太急。
他逐条改完，把改坏的段落删掉，又把删掉的段落改完，来回折腾到后半夜。
窗外的雨不知什么时候停了，楼下的早餐摊升起白汽，整条街慢慢有了声音。
他忽然想起编辑说过的话：“节奏不是快慢，是读者愿不愿意等你。”
这句话他抄在笔记本扉页上，已经三年没有擦掉。
交稿前的最后一个晚上，他把全文朗读了一遍，录下音，第二天早上再听。
有些地方读起来顺，有些地方拗口，拗口的地方多半是他自己舍不得删的。
他把舍不得的都删了，稿子短了两千字，读起来反而像一篇文章了。
老周回得很快，只有四个字：可以付印。
他盯着屏幕坐了很久，起身把白板上的三个词擦掉，重新写上：改，删，再改。
那天晚上他睡得很好，梦里没有会议，也没有未读消息。
"#;

/// A rewrite of one section's worth of material: different shape, so the
/// diff report must show different numbers on both sides.
const AFTER: &str = r#"# 清晨的交通

## 第一节

结论并不意外。
他补上一句。
六个人，没人看手机。
白板上是三个词：节奏、密度、克制。
报告被推过桌面。
数据不算差，也不算好。
没人鼓掌，没人反对。
"#;

fn metrics_response() -> Value {
    metrics::metrics_response(BEFORE, None, None).expect("fixture parses")
}

fn contract_metrics() -> Value {
    contract::contract()["metrics"].clone()
}

#[test]
fn every_studio_owned_id_is_served_and_echoes_contract_metadata() {
    let served = metrics_response();
    let served = served["metrics"].as_object().expect("metrics map");
    let defs = contract_metrics();
    let mut studio_total = 0;
    for (id, def) in defs.as_object().expect("contract metrics map") {
        if def["owner"].as_str() != Some("studio") {
            continue;
        }
        studio_total += 1;
        let mv = served
            .get(id)
            .unwrap_or_else(|| panic!("{id} is owned by the sidecar but missing from /metrics"));
        assert_eq!(mv["owner"], json!("studio"), "{id} owner");
        for field in ["unit", "formula_rev", "grade", "report_only"] {
            match def.get(field) {
                Some(want) => assert_eq!(&mv[field], want, "{id}.{field} must echo the contract"),
                // wireRules still demand unit/formula_rev on the wire, so a
                // draft entry that omits them must not make the sidecar omit
                // them too.
                None => assert!(
                    !mv[field].is_null(),
                    "{id} must carry {field} even where the contract draft omits it"
                ),
            }
        }
        let hr = &mv["human_ref"];
        assert!(
            hr.get("value").is_some() && hr.get("round").is_some(),
            "{id} human_ref shape"
        );
        assert_eq!(
            hr["status"].as_str(),
            Some("pending"),
            "{id} human_ref pending until the paired-corpus experiment lands"
        );
    }
    assert_eq!(
        served.len(),
        studio_total,
        "the surface is exactly the studio slice of the contract"
    );
}

#[test]
fn langfixer_owned_ids_never_appear_on_the_wire() {
    let served = metrics_response();
    let served = served["metrics"].as_object().expect("metrics map");
    for (id, def) in contract_metrics().as_object().expect("map") {
        if def["owner"].as_str() == Some("langfixer") {
            assert!(
                !served.contains_key(id),
                "{id} is langfixer-owned and must not be served"
            );
        }
    }
}

#[test]
fn planned_ids_are_null_with_a_note() {
    let served = metrics_response();
    let served = served["metrics"].as_object().expect("metrics map");
    for id in [
        "sentence.band_share",
        "clause.len_sd",
        "lexical.mtld",
        "lexical.mattr",
        "x.number_density",
    ] {
        let mv = &served[id];
        assert!(
            mv["value"].is_null(),
            "{id} must be null until it is measured"
        );
        assert!(mv["note"].is_string(), "{id} must explain why it is null");
    }
    // Every gaps entry that names a contract id must come back null.
    let gaps = contract::contract()["gaps"]
        .as_array()
        .expect("gaps")
        .clone();
    for gap in gaps {
        if let Some(id) = gap
            .as_str()
            .filter(|g| contract_metrics().get(*g).is_some())
        {
            assert!(
                served[id]["value"].is_null(),
                "gaps entry {id} must be null"
            );
        }
    }
}

#[test]
fn served_objects_stay_inside_the_contract_shape() {
    const ALLOWED: [&str; 8] = [
        "value",
        "unit",
        "formula_rev",
        "grade",
        "owner",
        "report_only",
        "human_ref",
        "note",
    ];
    let response = metrics_response();
    for key in response.as_object().expect("envelope").keys() {
        assert!(
            [
                "contract_version",
                "sidecar_version",
                "text_digest",
                "coverage",
                "metrics"
            ]
            .contains(&key.as_str()),
            "envelope carries undeclared field {key}"
        );
    }
    for (id, mv) in response["metrics"].as_object().expect("map") {
        for key in mv.as_object().expect("metric object").keys() {
            assert!(
                ALLOWED.contains(&key.as_str()),
                "{id} carries undeclared field {key}"
            );
        }
    }
}

#[test]
fn digest_contract_and_coverage_match_the_text() {
    let response = metrics_response();
    let mut hasher = Sha256::new();
    hasher.update(BEFORE.as_bytes());
    let want: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        response["text_digest"],
        json!(want),
        "text_digest is the server-side sha256"
    );
    assert_eq!(
        response["contract_version"],
        contract::contract()["contract_version"]
    );

    let metrics_map = response["metrics"].as_object().expect("map");
    let non_null = metrics_map
        .values()
        .filter(|mv| !mv["value"].is_null())
        .count();
    assert_eq!(response["coverage"]["measured"], json!(non_null));
    assert_eq!(
        response["coverage"]["studio_total"],
        json!(metrics_map.len())
    );
    assert_eq!(
        response["coverage"]["planned"],
        json!(metrics_map.len() - non_null)
    );
}

#[test]
fn a_supplied_digest_must_match_the_text() {
    let err = metrics::metrics_response(
        BEFORE,
        None,
        Some("0000000000000000000000000000000000000000000000000000000000000000"),
    )
    .expect_err("a wrong digest must be rejected");
    assert!(err.to_string().contains("digest"), "{err}");
    let ok = metrics::metrics_response(BEFORE, None, Some(&metrics::sha256_hex(BEFORE)))
        .expect("a matching digest is accepted");
    assert_eq!(ok["text_digest"], json!(metrics::sha256_hex(BEFORE)));
}

#[test]
fn computed_numbers_are_plausible_for_the_fixture() {
    let served = metrics_response();
    let m = &served["metrics"];
    for id in [
        "punct.dunhao_per_1k",
        "punct.semicolon_per_1k",
        "punct.dash_per_1k",
        "punct.quote_per_1k",
        "punct.all_per_1k",
    ] {
        assert!(
            m[id]["value"].as_f64().unwrap_or(0.0) > 0.0,
            "{id} should count the fixture's marks"
        );
    }
    assert!(m["sentence.len_cv"]["value"].as_f64().unwrap() > 0.0);
    assert!(
        m["sentence.min_chars"]["value"].as_u64().unwrap()
            < m["sentence.max_chars"]["value"].as_u64().unwrap()
    );
    assert!(
        !m["section.count"]["value"].is_null(),
        "section count is a number even when pacing chunks"
    );
    assert_eq!(
        m["x.rhythm_artificiality"]["value"], m["sentence.len_cv"]["value"],
        "rhythm_artificiality is the sentence-length CV, and stays report_only"
    );
    assert_eq!(m["x.rhythm_artificiality"]["report_only"], json!(true));
    assert!(
        m["x.rhythm_artificiality"]["note"].is_string(),
        "the contract's warning note rides along"
    );
}

#[test]
fn diff_report_shows_contract_version_and_both_sides_of_every_number() {
    let findings = json!(["host finding: 开头太绕"]);
    let md = report::diff_markdown(BEFORE, AFTER, Some("markdown"), Some(&findings))
        .expect("both texts parse");
    assert!(
        md.contains(&contract::contract_version()),
        "report names the contract version"
    );
    assert!(
        md.contains(&metrics::sha256_hex(BEFORE)),
        "report carries the before digest"
    );
    assert!(
        md.contains(&metrics::sha256_hex(AFTER)),
        "report carries the after digest"
    );
    assert!(
        md.contains("host finding: 开头太绕"),
        "host findings are echoed unchanged"
    );

    let before_shape = metrics::compute(BEFORE, TextFormat::Markdown).expect("before");
    let after_shape = metrics::compute(AFTER, TextFormat::Markdown).expect("after");
    let row = md
        .lines()
        .find(|l| l.starts_with("| sentence.avg_chars |"))
        .expect("a row for every metric");
    assert!(
        row.contains(&report::fmt_value(
            &before_shape.metrics["sentence.avg_chars"]["value"]
        )),
        "the before number must appear on its row: {row}"
    );
    assert!(
        row.contains(&report::fmt_value(
            &after_shape.metrics["sentence.avg_chars"]["value"]
        )),
        "the after number must appear on its row: {row}"
    );
}

#[test]
fn plain_txt_without_headings_reports_chunked_sections() {
    // A txt import has no headings: pacing falls back to block chunks, and
    // section.count must carry the chunked note so the host knows the
    // segments are not real sections.
    let text: String = BEFORE
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    let response = metrics::metrics_response(&text, Some("txt"), None).expect("txt parses");
    let count = &response["metrics"]["section.count"];
    assert!(
        count["value"].is_number(),
        "chunk segments still count: {count}"
    );
    assert!(
        count["note"]
            .as_str()
            .is_some_and(|n| n.contains("chunked")),
        "fallback chunks must be flagged: {count}"
    );
}

#[test]
fn unknown_formats_are_requests_errors_not_guesses() {
    let err =
        metrics::metrics_response(BEFORE, Some("docx"), None).expect_err("docx is not supported");
    assert!(err.to_string().contains("docx"), "{err}");
}
