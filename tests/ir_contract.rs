//! Anchored-IR contract tests: descriptor refusal, reading order, annexes,
//! and anchor geometry.
//!
//! Purpose: bind `p_descriptor_required`, `p_reading_order`, `p_unanchored`,
//! and `p_charrange_anchor` through their `.espectacular` contract TOMLs.
//!
//! Responsibilities: prove each property's observable behavior over the
//! public `sunshine::ir` surface — refusals name their input, text follows
//! descriptor order, annex records carry typed reasons, and anchors are
//! half-open in-bounds ranges.
//!
//! Rationale: backends consume the IR from outside the crate, so the join
//! contract is proven there too, not through private internals.

use serde_json::{json, Value};
use sunshine::envelope::WeaveError;
use sunshine::ir::{
    join, Anchor, Descriptor, Unanchored, UNANCHORED_ABSENT, UNANCHORED_MISS, UNORDERED_FALLBACK,
    UNORDERED_REASON,
};
use sunshine::manifest::Manifest;

fn present(episode_id: &str, text: &str) -> Value {
    json!({ "state": "present", "episode_id": episode_id, "text": text })
}

fn absent(reason: &str) -> Value {
    json!({ "state": "absent", "reason": reason })
}

fn claim(key: &str, lineage: &[&str], span: Value) -> Value {
    json!({
        "claim_key": key,
        "status": "active",
        "text": format!("claim {key}"),
        "evidence_span": span,
        "episode_lineage": lineage,
        "locator": { "scheme": "text-range", "selector": "local:ep-1" },
        "hedges": [],
        "provenance": {
            "extractor_version": "extract-1",
            "adopting_actor": "actor",
            "adoption_time": "2026-11-18T00:00:00Z"
        }
    })
}

fn manifest(claims: &[Value]) -> Manifest {
    let document = json!({ "schema_version": "0.1", "claims": claims, "digest": "" });
    Manifest::parse_str(&document.to_string()).expect("test manifest parses")
}

fn descriptor_doc(episodes: &[(&str, &str)], order: &[(&str, usize, usize)]) -> String {
    let episodes: Vec<Value> = episodes
        .iter()
        .map(|(id, text)| json!({ "episode_id": id, "text": text }))
        .collect();
    let order: Vec<Value> = order
        .iter()
        .map(|(id, start, end)| json!({ "episode_id": id, "start": start, "end": end }))
        .collect();
    json!({ "episodes": episodes, "order": order }).to_string()
}

fn descriptor(episodes: &[(&str, &str)], order: &[(&str, usize, usize)]) -> Descriptor {
    Descriptor::parse_str(&descriptor_doc(episodes, order)).expect("test descriptor parses")
}

fn assert_refusal(error: &WeaveError, code: &str, needle: &str) {
    assert_eq!(error.code, code, "{}", error.message);
    assert!(error.message.contains(needle), "refusal names `{needle}`: {}", error.message);
    assert!(!error.remediation.trim().is_empty(), "every refusal carries remediation");
}

#[test]
fn missing_descriptor_refuses_naming_the_input() {
    let error = Descriptor::parse_input(None, "issue-42.descriptor.json")
        .expect_err("no descriptor input means no join");
    assert_refusal(&error, "E_DESCRIPTOR_MISSING", "issue-42.descriptor.json");

    let raw = descriptor_doc(&[("ep-1", "alpha beta")], &[("ep-1", 0, 10)]);
    let parsed = Descriptor::parse_input(Some(raw.as_str()), "issue-42.descriptor.json")
        .expect("a valid descriptor joins");
    let document = manifest(&[claim("k", &["ep-1"], present("ep-1", "alpha"))]);
    let ir = join(&document, &parsed).expect("join succeeds with a supplied descriptor");
    assert_eq!(ir.text, "alpha beta");
    assert_eq!(ir.anchors, vec![Anchor { start: 0, end: 5, claim_keys: vec!["k".into()] }]);
}

#[test]
fn corrupt_descriptor_refuses_naming_the_input() {
    let malformed = Descriptor::parse_input(Some("{\"episodes\": "), "notes.descriptor.json")
        .expect_err("truncated JSON is not a descriptor");
    assert_refusal(&malformed, "E_DESCRIPTOR_STRICT", "notes.descriptor.json");

    let out_of_bounds = descriptor_doc(&[("ep-1", "alpha")], &[("ep-1", 0, 999)]);
    let error = Descriptor::parse_named(&out_of_bounds, "notes.descriptor.json")
        .expect_err("offsets past the episode refuse");
    assert_refusal(&error, "E_DESCRIPTOR_STRICT", "notes.descriptor.json");
    assert!(error.message.contains("999"), "names the offending offset: {}", error.message);
}

#[test]
fn ordered_spans_follow_descriptor_order() {
    let source = "alpha beta gamma delta";
    let desc = descriptor(&[("ep-1", source)], &[("ep-1", 11, 16), ("ep-1", 0, 5)]);
    let document = manifest(&[
        claim("a-alpha", &["ep-1"], present("ep-1", "alpha")),
        claim("g-gamma", &["ep-1"], present("ep-1", "gamma")),
    ]);
    let ir = join(&document, &desc).expect("both spans are ordered");
    assert_eq!(ir.text, "gammaalpha", "text follows descriptor order, not source order");
    assert_eq!(
        ir.anchors,
        vec![
            Anchor { start: 0, end: 5, claim_keys: vec!["g-gamma".into()] },
            Anchor { start: 5, end: 10, claim_keys: vec!["a-alpha".into()] },
        ]
    );
    assert!(ir.unordered.is_empty() && ir.unanchored.is_empty());
}

#[test]
fn unordered_span_carries_typed_marker_at_declared_fallback() {
    let desc = descriptor(&[("ep-1", "alpha beta gamma")], &[("ep-1", 0, 5)]);
    let document = manifest(&[claim("k-gamma", &["ep-1"], present("ep-1", "gamma"))]);
    let ir = join(&document, &desc).expect("an unordered span is carried, not refused");
    assert_eq!(ir.text, "alpha");
    assert!(ir.anchors.is_empty(), "order is never invented");
    assert_eq!(ir.unordered.len(), 1);
    let record = &ir.unordered[0];
    assert_eq!(record.claim_key, "k-gamma");
    assert_eq!((record.span_start, record.span_end), (11, 16));
    assert_eq!(record.reason, UNORDERED_REASON);
    assert_eq!(record.fallback, UNORDERED_FALLBACK);
    assert_eq!(record.fallback, "end_of_document");
    assert!(ir.unanchored.is_empty());
}

#[test]
fn unlocatable_claim_appears_in_annex_with_reason() {
    let desc = descriptor(&[("ep-1", "alpha beta")], &[("ep-1", 0, 10)]);
    let document = manifest(&[
        claim("b-located", &["ep-1"], present("ep-1", "beta")),
        claim("c-missing", &["ep-1"], present("ep-1", "zulu")),
        claim("a-absent", &["ep-1"], absent("span failed containment")),
    ]);
    let ir = join(&document, &desc).expect("missing evidence is an annex record, not a refusal");
    assert_eq!(ir.anchors.len(), 1);
    assert_eq!(ir.anchors[0].claim_keys, vec!["b-located"]);
    assert_eq!(
        ir.unanchored,
        vec![
            Unanchored {
                claim_key: "a-absent".into(),
                reason: UNANCHORED_ABSENT.into(),
                detail: Some("span failed containment".into()),
            },
            Unanchored { claim_key: "c-missing".into(), reason: UNANCHORED_MISS.into(), detail: None },
        ]
    );
    assert_eq!(ir.unanchored[0].reason, "absent_marker");
    assert_eq!(ir.unanchored[0].detail.as_deref(), Some("span failed containment"));
    assert!(ir.unordered.is_empty());
}

#[test]
fn no_fuzzy_match_for_near_miss() {
    let desc = descriptor(&[("ep-1", "the quick brown fox")], &[("ep-1", 0, 19)]);
    let document = manifest(&[
        claim("a-case", &["ep-1"], present("ep-1", "The Quick Brown Fox")),
        claim("b-word", &["ep-1"], present("ep-1", "the quick brown cat")),
    ]);
    let ir = join(&document, &desc).expect("near misses stay unanchored");
    assert!(ir.anchors.is_empty(), "no case-insensitive or edit-distance match");
    let keys: Vec<&str> = ir.unanchored.iter().map(|record| record.claim_key.as_str()).collect();
    assert_eq!(keys, vec!["a-case", "b-word"]);
    assert!(ir.unanchored.iter().all(|record| record.reason == UNANCHORED_MISS && record.detail.is_none()));
    assert!(ir.unordered.is_empty());
}

#[test]
fn anchors_are_half_open_in_bounds_ranges() {
    let desc = descriptor(&[("ep-1", "alpha beta gamma")], &[("ep-1", 0, 16)]);
    let document = manifest(&[claim("k-beta", &["ep-1"], present("ep-1", "beta"))]);
    let ir = join(&document, &desc).expect("span is ordered");
    let width = ir.text.chars().count();
    for anchor in &ir.anchors {
        assert!(anchor.start < anchor.end, "ranges are non-empty and half-open");
        assert!(anchor.end <= width, "end stays in bounds");
    }
    let anchor = &ir.anchors[0];
    let covered: String =
        ir.text.chars().skip(anchor.start).take(anchor.end - anchor.start).collect();
    assert_eq!(covered, "beta");
    assert_eq!(ir.text.chars().nth(anchor.end), Some(' '), "the end offset is exclusive");
}

#[test]
fn fused_span_carries_every_claim_key() {
    let desc = descriptor(&[("ep-1", "alpha beta")], &[("ep-1", 0, 10)]);
    let document = manifest(&[
        claim("z-key", &["ep-1"], present("ep-1", "alpha")),
        claim("a-key", &["ep-1"], present("ep-1", "alpha")),
    ]);
    let ir = join(&document, &desc).expect("both claims locate");
    assert_eq!(ir.anchors.len(), 1, "identical ranges fuse into one anchor");
    assert_eq!(ir.anchors[0].claim_keys, vec!["a-key", "z-key"], "every key, sorted");
    assert_eq!((ir.anchors[0].start, ir.anchors[0].end), (0, 5));
    assert!(ir.unordered.is_empty() && ir.unanchored.is_empty());
}

#[test]
fn duplicate_episode_id_refuses() {
    let raw = descriptor_doc(&[("ep-1", "alpha"), ("ep-1", "beta")], &[]);
    let error = Descriptor::parse_str(&raw).expect_err("duplicate episode ids refuse");
    assert_eq!(error.code, "E_DESCRIPTOR_STRICT", "{}", error.message);
    assert!(error.message.contains("ep-1"), "names the duplicate id: {}", error.message);
}

#[test]
fn order_entry_for_absent_episode_refuses() {
    let raw = descriptor_doc(&[("ep-1", "alpha")], &[("ep-9", 0, 1)]);
    let error = Descriptor::parse_str(&raw).expect_err("an order entry names an absent episode");
    assert_eq!(error.code, "E_DESCRIPTOR_STRICT", "{}", error.message);
    assert!(error.message.contains("ep-9"), "names the absent episode: {}", error.message);
}

#[test]
fn duplicate_order_entry_refuses() {
    let raw = descriptor_doc(&[("ep-1", "alpha beta")], &[("ep-1", 0, 5), ("ep-1", 0, 5)]);
    let error = Descriptor::parse_str(&raw).expect_err("duplicate order entries refuse");
    assert_eq!(error.code, "E_DESCRIPTOR_STRICT", "{}", error.message);
    assert!(error.message.contains("0..5"), "names the duplicate range: {}", error.message);
}

#[test]
fn inverted_order_span_refuses() {
    let raw = descriptor_doc(&[("ep-1", "alpha beta")], &[("ep-1", 5, 2)]);
    let error = Descriptor::parse_str(&raw).expect_err("inverted order spans refuse");
    assert_eq!(error.code, "E_DESCRIPTOR_STRICT", "{}", error.message);
    assert!(error.message.contains("5..2"), "names the inverted range: {}", error.message);
}