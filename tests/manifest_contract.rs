//! Anchor-manifest contract tests: strict parsing and the claim field set.
//!
//! These bind `p_schema_version`, `p_strict_parse`, `p_claim_fields`, and
//! `p_semantic_locator` through their `.espectacular` contract TOMLs.

mod common;

use common::*;
use serde_json::json;
use sunshine::manifest::{EvidenceSpan, Manifest};

#[test]
fn schema_version_accepts_published_version() {
    let parsed = parse(&manifest(vec![claim("a")])).expect("0.1 is published");
    assert_eq!(parsed.schema_version, "0.1");
}

#[test]
fn schema_version_refuses_unknown_version_naming_supported_set() {
    let mut future = manifest(vec![claim("a")]);
    future.schema_version = "9.9".to_string();
    let err = parse(&future).expect_err("9.9 is not published");
    assert_eq!(err.code, "E_SCHEMA_VERSION");
    assert!(
        err.message.contains("0.1") && err.message.contains("9.9"),
        "refusal names both the supported set and the offending version: {}",
        err.message
    );
}

#[test]
fn unknown_field_refuses_naming_the_field() {
    let mut top = claim_value(&manifest(vec![claim("a")]));
    top["extra"] = json!(true);
    let err = Manifest::parse_str(&top.to_string()).expect_err("unknown top-level field");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("extra"), "{}", err.message);

    let mut nested = claim_value(&manifest(vec![claim("a")]));
    nested["claims"][0]["confidence"] = json!(0.94);
    let err = Manifest::parse_str(&nested.to_string()).expect_err("unknown claim field");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("confidence"), "{}", err.message);
}

#[test]
fn duplicate_claim_keys_refuse() {
    let duplicated = manifest(vec![claim("same"), claim("same")]);
    let err = parse(&duplicated).expect_err("one record per claim");
    assert_eq!(err.code, "E_DUPLICATE_CLAIM_KEY");
    assert!(err.message.contains("same"), "{}", err.message);
}

#[test]
fn duplicate_json_keys_refuse() {
    let err = Manifest::parse_str(
        r#"{"schema_version":"0.1","schema_version":"9.9","claims":[],"digest":"sha256:x"}"#,
    )
    .expect_err("a duplicate top-level key is not a last-wins field");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(
        err.message.contains("duplicate key `schema_version`"),
        "{}",
        err.message
    );

    let duplicated_text = GOLDEN_MANIFEST.replace(
        r#""text":"evidence b""#,
        r#""text":"evidence b","text":"shadow""#,
    );
    assert_ne!(duplicated_text, GOLDEN_MANIFEST, "the payload was mutated");
    let err = Manifest::parse_str(&duplicated_text).expect_err("duplicate evidence key");
    assert!(
        err.message.contains("duplicate key `text`"),
        "{}",
        err.message
    );
}

#[test]
fn duplicate_evidence_field_refuses() {
    let err = serde_json::from_str::<EvidenceSpan>(
        r#"{"state":"present","episode_id":"ep-1","text":"a","text":"b"}"#,
    )
    .expect_err("the span type refuses duplicate fields on its own");
    assert!(err.to_string().contains("duplicate field `text`"), "{err}");
}

#[test]
fn unknown_field_in_evidence_span_refuses() {
    let mut value = claim_value(&golden());
    value["claims"][0]["evidence_span"] = json!({
        "state": "present",
        "episode_id": "ep-2",
        "text": "t",
        "episode": "ep-2"
    });
    let err = Manifest::parse_str(&value.to_string()).expect_err("unknown evidence field");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("episode"), "{}", err.message);
}

#[test]
fn claim_missing_required_field_refuses() {
    let fields = [
        "claim_key",
        "status",
        "text",
        "evidence_span",
        "episode_lineage",
        "locator",
        "hedges",
        "provenance",
    ];
    for field in fields {
        let mut value = claim_value(&manifest(vec![claim("a")]));
        value["claims"][0]
            .as_object_mut()
            .expect("claim is an object")
            .remove(field);
        let err =
            Manifest::parse_str(&value.to_string()).expect_err("every published field is required");
        assert_eq!(
            err.code, "E_MANIFEST_STRICT",
            "dropping `{field}` must refuse, got {err:?}"
        );
        assert!(
            err.message.contains(field),
            "refusal for missing `{field}` names it: {}",
            err.message
        );
    }
}

#[test]
fn claim_with_extra_field_refuses() {
    let mut value = claim_value(&manifest(vec![claim("a")]));
    value["claims"][0]["embedding"] = json!([0.1, 0.2]);
    let err = Manifest::parse_str(&value.to_string()).expect_err("unknown claim field");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("embedding"), "{}", err.message);
}

#[test]
fn multi_episode_claim_keeps_one_primary_span_and_full_lineage() {
    let mut multi = claim("a");
    multi.episode_lineage = vec!["ep-1".to_string(), "ep-2".to_string()];
    let parsed = parse(&manifest(vec![multi])).expect("multi-episode claims parse");
    let parsed_claim = &parsed.claims[0];
    assert_eq!(parsed_claim.episode_lineage, vec!["ep-1", "ep-2"]);
    assert_eq!(
        parsed_claim.evidence_span,
        EvidenceSpan::Present {
            episode_id: "ep-1".to_string(),
            text: "verbatim evidence".to_string()
        }
    );
    let record = serde_json::to_value(parsed_claim).expect("claim serializes");
    let mut keys: Vec<&str> = record
        .as_object()
        .expect("claim is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "claim_key",
            "episode_lineage",
            "evidence_span",
            "hedges",
            "locator",
            "provenance",
            "status",
            "text"
        ]
    );
}

#[test]
fn absent_marker_parses_and_canonicalizes() {
    let parsed = golden();
    let absent = parsed
        .claims
        .iter()
        .find(|claim| claim.claim_key == "a")
        .expect("golden carries the absent-marked claim");
    assert_eq!(
        absent.evidence_span,
        EvidenceSpan::Absent {
            reason: "span failed containment".to_string()
        }
    );
    let canonical = String::from_utf8(parsed.canonical_bytes()).expect("canonical form is utf-8");
    assert!(
        canonical
            .contains(r#""evidence_span":{"state":"absent","reason":"span failed containment"}"#),
        "{canonical}"
    );
}

#[test]
fn absent_marker_carrying_span_fields_refuses() {
    let mut value = claim_value(&golden());
    value["claims"][1]["evidence_span"] = json!({
        "state": "absent",
        "reason": "r",
        "text": "x"
    });
    let err = Manifest::parse_str(&value.to_string())
        .expect_err("the absent marker carries no span text");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(
        err.message.contains("exactly: state, reason"),
        "{}",
        err.message
    );
}

#[test]
fn absent_marker_missing_reason_refuses() {
    let mut value = claim_value(&golden());
    value["claims"][1]["evidence_span"] = json!({ "state": "absent" });
    let err =
        Manifest::parse_str(&value.to_string()).expect_err("the absent marker names its reason");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("reason"), "{}", err.message);
}

#[test]
fn locator_parses_as_scheme_plus_selector() {
    let parsed = parse(&manifest(vec![claim("a")])).expect("semantic locator parses");
    assert_eq!(parsed.claims[0].locator.scheme, "text-range");
    assert_eq!(parsed.claims[0].locator.selector, "local:issue-1");
    let record = serde_json::to_value(&parsed.claims[0].locator).expect("locator serializes");
    let mut keys: Vec<&str> = record
        .as_object()
        .expect("locator is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["scheme", "selector"]);
}

#[test]
fn device_coordinate_locator_refuses() {
    let mut value = claim_value(&manifest(vec![claim("a")]));
    value["claims"][0]["locator"] =
        json!({ "scheme": "pdf", "selector": "local:issue-1", "x": 12.5, "y": 99.0 });
    let err = Manifest::parse_str(&value.to_string())
        .expect_err("device coordinates are not locator fields");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains('x'), "{}", err.message);

    let mut value = claim_value(&manifest(vec![claim("a")]));
    value["claims"][0]["locator"] = json!({ "scheme": "pdf", "selector": { "x": 12.5 } });
    let err = Manifest::parse_str(&value.to_string()).expect_err("a selector is a profile string");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
}

#[test]
fn blank_locator_component_refuses() {
    let mut mutated = manifest(vec![claim("a")]);
    mutated.claims[0].locator.scheme = "  ".to_string();
    let err = parse(&mutated).expect_err("a blank scheme is not a scheme");
    assert_eq!(err.code, "E_LOCATOR_INVALID");
    assert!(err.message.contains("scheme"), "{}", err.message);

    let mut mutated = manifest(vec![claim("a")]);
    mutated.claims[0].locator.selector = " ".to_string();
    let err = parse(&mutated).expect_err("a blank selector is not a selector");
    assert_eq!(err.code, "E_LOCATOR_INVALID");
    assert!(err.message.contains("selector"), "{}", err.message);
}

#[test]
fn whitespace_claim_key_refuses() {
    let mut mutated = manifest(vec![claim("a")]);
    mutated.claims[0].claim_key = "   ".to_string();
    let err = parse(&mutated).expect_err("a whitespace key identifies nothing");
    assert_eq!(err.code, "E_CLAIM_KEY_INVALID");
    assert!(err.message.contains("claims[0]"), "{}", err.message);
}

#[test]
fn empty_episode_lineage_refuses() {
    let mut mutated = manifest(vec![claim("a")]);
    mutated.claims[0].episode_lineage.clear();
    let err = parse(&mutated).expect_err("a claim names at least one episode");
    assert_eq!(err.code, "E_CLAIM_LINEAGE_EMPTY");
    assert!(err.message.contains("claims[0]"), "{}", err.message);
}
