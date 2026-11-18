//! Anchored-IR contract tests: determinism, verbatim text, claim-set
//! fidelity, the published model, and episode presence.
//!
//! Purpose: bind `p_deterministic_join`, `p_verbatim_text`, `p_no_semantics`,
//! `p_ir_schema`, and `p_episode_presence` through their `.espectacular`
//! contract TOMLs.
//!
//! Responsibilities: prove shuffled claim order yields an identical IR,
//! collapsed matches map back to verbatim chars while emission stays
//! verbatim, the claim set survives untouched, the published model
//! round-trips, and an absent episode refuses at join naming it.
//!
//! Rationale: these are the properties an audit relies on across re-renders,
//! so they are proven from outside the crate against the public API.

use serde_json::{json, Value};
use sunshine::ir::{join, Descriptor, Ir};
use sunshine::manifest::Manifest;

fn present(episode_id: &str, text: &str) -> Value {
    json!({ "state": "present", "episode_id": episode_id, "text": text })
}

fn absent(reason: &str) -> Value {
    json!({ "state": "absent", "reason": reason })
}

fn claim_with_status(key: &str, status: &str, span: Value) -> Value {
    json!({
        "claim_key": key,
        "status": status,
        "text": format!("claim {key}"),
        "evidence_span": span,
        "episode_lineage": ["ep-1"],
        "locator": { "scheme": "text-range", "selector": "local:ep-1" },
        "hedges": [],
        "provenance": {
            "extractor_version": "extract-1",
            "adopting_actor": "actor",
            "adoption_time": "2026-11-18T00:00:00Z"
        }
    })
}

fn claim(key: &str, span: Value) -> Value {
    claim_with_status(key, "active", span)
}

fn manifest(claims: &[Value]) -> Manifest {
    let document = json!({ "schema_version": "0.1", "claims": claims, "digest": "" });
    Manifest::parse_str(&document.to_string()).expect("test manifest parses")
}

fn descriptor(episodes: &[(&str, &str)], order: &[(&str, usize, usize)]) -> Descriptor {
    let episodes: Vec<Value> = episodes
        .iter()
        .map(|(id, text)| json!({ "episode_id": id, "text": text }))
        .collect();
    let order: Vec<Value> = order
        .iter()
        .map(|(id, start, end)| json!({ "episode_id": id, "start": start, "end": end }))
        .collect();
    let document = json!({ "episodes": episodes, "order": order });
    Descriptor::parse_str(&document.to_string()).expect("test descriptor parses")
}

fn anchored_slice(ir: &Ir) -> (String, (usize, usize)) {
    let anchor = &ir.anchors[0];
    let text: String = ir.text.chars().skip(anchor.start).take(anchor.end - anchor.start).collect();
    (text, (anchor.start, anchor.end))
}

/// Join one episode/span pair and return the whole IR plus the anchored slice.
fn located(episode: &str, span: &str) -> (Ir, String, (usize, usize)) {
    let width = episode.chars().count();
    let desc = descriptor(&[("ep-1", episode)], &[("ep-1", 0, width)]);
    let document = manifest(&[claim("k", present("ep-1", span))]);
    let ir = join(&document, &desc).expect("span locates under the fleet whitespace rule");
    let (slice, range) = anchored_slice(&ir);
    (ir, slice, range)
}

#[test]
fn joined_ir_is_identical_under_claim_shuffle() {
    let desc = descriptor(&[("ep-1", "alpha beta gamma")], &[("ep-1", 0, 16)]);
    let first = manifest(&[
        claim("c-gamma", present("ep-1", "gamma")),
        claim("a-alpha", present("ep-1", "alpha")),
        claim("b-miss", present("ep-1", "zulu")),
    ]);
    let second = manifest(&[
        claim("b-miss", present("ep-1", "zulu")),
        claim("c-gamma", present("ep-1", "gamma")),
        claim("a-alpha", present("ep-1", "alpha")),
    ]);
    let left = join(&first, &desc).expect("first order joins");
    let right = join(&second, &desc).expect("shuffled order joins");
    assert_eq!(left, right, "shuffled claim order yields an identical IR");
    let fused: Vec<&str> = left.anchors.iter().map(|anchor| anchor.claim_keys[0].as_str()).collect();
    assert_eq!(fused, vec!["a-alpha", "c-gamma"]);
    assert_eq!(left.unanchored[0].claim_key, "b-miss");
}

#[test]
fn overlapping_anchors_follow_published_total_order() {
    let desc = descriptor(&[("ep-1", "abcdef")], &[("ep-1", 0, 6)]);
    let document = manifest(&[
        claim("a-long", present("ep-1", "abc")),
        claim("b-short", present("ep-1", "ab")),
        claim("c-overlap", present("ep-1", "bcd")),
    ]);
    let ir = join(&document, &desc).expect("overlapping spans all locate");
    let order: Vec<(usize, usize)> =
        ir.anchors.iter().map(|anchor| (anchor.start, anchor.end)).collect();
    assert_eq!(order, vec![(0, 2), (0, 3), (1, 4)], "ordered by start, then length");
    assert_eq!(ir.anchors.len(), 3, "overlaps are kept, never truncated");
}

#[test]
fn whitespace_collapsed_match_maps_back_to_verbatim_positions() {
    let (ir, slice, range) = located("The  quick\n\tbrown   fox", "quick brown");
    assert_eq!(ir.text, "The  quick\n\tbrown   fox");
    assert_eq!(slice, "quick\n\tbrown");
    assert_eq!(range, (5, 17));

    let decomposed = "Cafe\u{301}  noir";
    let (ir, slice, range) = located(decomposed, "Café noir");
    assert_eq!(ir.text, decomposed);
    assert_eq!(slice, decomposed, "the match maps back across the whole verbatim span");
    assert_eq!(range, (0, decomposed.chars().count()));
}

#[test]
fn emission_text_is_verbatim() {
    let episode = "  padded\ttext \u{00a0} here  ";
    let (ir, slice, _) = located(episode, "padded text here");
    assert_eq!(ir.text, episode, "no trimming, collapsing, or NFC on emission");
    assert_eq!(ir.text.as_bytes(), episode.as_bytes());
    assert_eq!(slice, "padded\ttext \u{00a0} here");

    let decomposed = "Cafe\u{301}  noir";
    let (ir, _, _) = located(decomposed, "Café noir");
    assert!(ir.text.contains('\u{301}'), "decomposed episode text stays decomposed");
    assert_ne!(ir.text, "Café noir");
}

#[test]
fn ir_claim_set_equals_manifest_claim_set() {
    let desc = descriptor(&[("ep-1", "alpha beta gamma")], &[("ep-1", 0, 5)]);
    let document = manifest(&[
        claim_with_status("a-active", "active", present("ep-1", "alpha")),
        claim_with_status("b-proposed", "proposed", present("ep-1", "beta")),
        claim_with_status("c-rejected", "rejected", present("ep-1", "zulu")),
        claim_with_status("d-draft", "draft", absent("no span")),
        claim_with_status("e-retired", "retired", present("ep-1", "delta")),
    ]);
    let ir = join(&document, &desc).expect("status never gates the join");
    let mut carried: Vec<&str> = ir
        .anchors
        .iter()
        .flat_map(|anchor| anchor.claim_keys.iter().map(String::as_str))
        .chain(ir.unordered.iter().map(|record| record.claim_key.as_str()))
        .chain(ir.unanchored.iter().map(|record| record.claim_key.as_str()))
        .collect();
    carried.sort_unstable();
    carried.dedup();
    let expected = vec!["a-active", "b-proposed", "c-rejected", "d-draft", "e-retired"];
    assert_eq!(carried, expected, "nothing filtered, ranked, or re-worded");
}

fn sample_ir() -> Ir {
    let desc = descriptor(&[("ep-1", "alpha beta gamma")], &[("ep-1", 0, 5)]);
    let document = manifest(&[
        claim("a-alpha", present("ep-1", "alpha")),
        claim("b-gamma", present("ep-1", "gamma")),
        claim("c-zulu", present("ep-1", "zulu")),
    ]);
    join(&document, &desc).expect("sample joins")
}

fn assert_schema_fields(value: &Value) {
    let missing: Vec<String> = [
        missing_fields(
            "ir",
            value,
            &["text", "anchors", "unordered", "unanchored", "manifest"],
        ),
        missing_fields("anchor", &value["anchors"][0], &["start", "end", "claim_keys"]),
        missing_fields(
            "unordered",
            &value["unordered"][0],
            &["claim_key", "episode_id", "span_start", "span_end", "reason", "fallback"],
        ),
        missing_fields("unanchored", &value["unanchored"][0], &["claim_key", "reason", "detail"]),
    ]
    .concat();
    assert!(
        missing.is_empty(),
        "published schema omits fields: {missing:?}"
    );
}

/// Name every field in `fields` that `object` does not carry, scoped by
/// `level` so one equality assertion can report all omissions at once.
fn missing_fields(level: &str, object: &Value, fields: &[&str]) -> Vec<String> {
    fields
        .iter()
        .filter(|field| object.get(*field).is_none())
        .map(|field| format!("{level}.{field}"))
        .collect()
}

#[test]
fn published_ir_model_round_trips() {
    let ir = sample_ir();
    assert!(!ir.anchors.is_empty() && !ir.unordered.is_empty() && !ir.unanchored.is_empty());
    let json = serde_json::to_string(&ir).expect("IR serializes");
    let value: Value = serde_json::from_str(&json).expect("IR serializes as JSON");
    assert_schema_fields(&value);
    let back: Ir = serde_json::from_str(&json).expect("published model deserializes");
    assert_eq!(back, ir);

    let mut tampered = value.clone();
    tampered["style"] = json!("bold");
    assert!(serde_json::from_value::<Ir>(tampered).is_err(), "unknown fields refuse");

    let empty_manifest = Manifest::parse_str(
        r#"{"schema_version":"0.1","claims":[],"digest":"sha256:empty"}"#,
    )
    .expect("the empty manifest parses");
    let empty = Ir {
        text: String::new(),
        anchors: vec![],
        unordered: vec![],
        unanchored: vec![],
        manifest: empty_manifest,
    };
    let round = serde_json::from_str::<Ir>(&serde_json::to_string(&empty).unwrap());
    assert_eq!(round.expect("empty IR round-trips"), empty);
}

#[test]
fn published_ir_model_rejects_impossible_anchor() {
    let ir = sample_ir();
    let width = ir.text.chars().count().to_string();
    let mut value = serde_json::to_value(&ir).expect("IR serializes");
    for (anchor, range) in [
        (json!({ "start": 5, "end": 2, "claim_keys": ["k"] }), "5..2"),
        (json!({ "start": 0, "end": 999, "claim_keys": ["k"] }), "0..999"),
        (json!({ "start": 0, "end": 1, "claim_keys": [] }), "0..1"),
    ] {
        value["anchors"] = json!([anchor]);
        let error = Ir::parse_str(&value.to_string()).expect_err("impossible anchors refuse");
        assert_eq!(error.code, "E_IR_INVALID", "{range}");
        assert!(
            error.message.contains(range) && error.message.contains(width.as_str()),
            "names the range and the text width: {}",
            error.message
        );
    }
}

#[test]
fn absent_episode_refuses_naming_it() {
    let desc = descriptor(&[("ep-1", "alpha")], &[("ep-1", 0, 5)]);
    let mut incomplete = claim("k", present("ep-1", "alpha"));
    incomplete["episode_lineage"] = json!(["ep-1", "ep-9"]);
    let raw = json!({ "schema_version": "0.1", "claims": [incomplete], "digest": "" }).to_string();
    let document = Manifest::parse_str(&raw).expect("presence is never checked at parse time");

    let error = join(&document, &desc).expect_err("ep-9 is absent from the descriptor");
    assert_eq!(error.code, "E_EPISODE_ABSENT", "{}", error.message);
    assert!(error.message.contains("ep-9"), "names the absent episode: {}", error.message);
    assert!(!error.remediation.trim().is_empty());

    let mut foreign = claim("f", present("ep-9", "alpha"));
    foreign["episode_lineage"] = json!(["ep-1"]);
    let error = join(&manifest(&[foreign]), &desc).expect_err("present span names absent episode");
    assert_eq!(error.code, "E_EPISODE_ABSENT");
    assert!(error.message.contains("ep-9"), "{}", error.message);
}