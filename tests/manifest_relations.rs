//! Anchor-manifest contract tests: the optional inter-claim relations section.
//!
//! Purpose: bind `p_relations` — the published relation types parse and
//! canonicalize deterministically, unpublished types, dangling claim-key
//! references, and self-edges refuse, and an absent section leaves the golden
//! canonical bytes and digest untouched.
//!
//! Responsibilities: exercise the relations field only through the public
//! parser, canonical form, and digest; never through a lenient re-parse.
//!
//! Rationale: the relation vocabulary is closed, so a happy-path test alone
//! would leave the refusal half of `am_relations` unpinned.

mod common;

use common::*;
use serde_json::json;
use sunshine::manifest::{Manifest, Relation};

fn relation(relation_type: &str, from: &str, to: &str) -> Relation {
    Relation {
        relation_type: relation_type.to_string(),
        from: from.to_string(),
        to: to.to_string(),
    }
}

/// Two claims (`a`, `b`) with the given relations and a sealing digest.
fn with_relations(relations: Vec<Relation>) -> Manifest {
    let mut sealed = manifest(vec![claim("a"), claim("b")]);
    sealed.relations = Some(relations);
    sealed.digest = sealed.computed_digest();
    sealed
}

#[test]
fn relations_parse_and_are_canonicalized() {
    let without = manifest(vec![claim("a"), claim("b")]);
    let sealed = with_relations(vec![
        relation("supports", "b", "a"),
        relation("contradicts", "a", "b"),
        relation("supports", "a", "b"),
    ]);
    let parsed = parse(&sealed).expect("the published types parse");
    let relations = parsed.relations.as_ref().expect("the section is present");
    assert_eq!(relations.len(), 3, "no relation is dropped or repaired");
    assert_eq!(relations[0].relation_type, "supports", "records keep document order");

    // Canonical order is (type, from, to): contradicts before supports, then
    // by source key, then by target key.
    let canonical = String::from_utf8(parsed.canonical_bytes()).expect("canonical form is utf-8");
    let ordered = concat!(
        r#""relations":[{"type":"contradicts","from":"a","to":"b"},"#,
        r#"{"type":"supports","from":"a","to":"b"},"#,
        r#"{"type":"supports","from":"b","to":"a"}]"#
    );
    assert!(canonical.contains(ordered), "{canonical}");

    let mut reshuffled = sealed.clone();
    reshuffled.relations = Some(vec![
        relation("supports", "b", "a"),
        relation("supports", "a", "b"),
        relation("contradicts", "a", "b"),
    ]);
    let reparsed = parse(&reshuffled).expect("document relation order is not significant");
    assert_eq!(reparsed.canonical_bytes(), parsed.canonical_bytes());
    assert_eq!(reparsed.computed_digest(), parsed.computed_digest());
    assert_eq!(parsed.computed_digest(), sealed.digest);
    assert_ne!(parsed.computed_digest(), without.computed_digest(), "relations change the digest");
}

#[test]
fn dangling_claim_key_refuses() {
    for (from, to, offending) in [("a", "missing", "missing"), ("absent", "b", "absent")] {
        let dangling = with_relations(vec![relation("supports", from, to)]);
        let err = parse(&dangling).expect_err("a relation connects claims this manifest carries");
        assert_eq!(err.code, "E_RELATION_DANGLING");
        assert!(err.message.contains(offending), "{}", err.message);
    }
}

#[test]
fn unknown_relation_type_refuses() {
    let unpublished = with_relations(vec![relation("refines", "a", "b")]);
    let err = parse(&unpublished).expect_err("the relation vocabulary is closed");
    assert_eq!(err.code, "E_RELATION_TYPE");
    assert!(err.message.contains("refines"), "{}", err.message);
    assert!(
        err.message.contains("supports") && err.message.contains("contradicts"),
        "the refusal names the published vocabulary: {}",
        err.message
    );

    // The relation record is closed too: an unpublished field refuses.
    let mut value = claim_value(&with_relations(vec![relation("supports", "a", "b")]));
    value["relations"][0]["strength"] = json!("strong");
    let err = Manifest::parse_str(&value.to_string()).expect_err("relation fields are exact");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("strength"), "{}", err.message);
}

#[test]
fn self_relation_refuses() {
    let self_edge = with_relations(vec![relation("contradicts", "a", "a")]);
    let err = parse(&self_edge).expect_err("an inter-claim relation is not a self-edge");
    assert_eq!(err.code, "E_RELATION_SELF");
    assert!(err.message.contains("`a`"), "{}", err.message);
}

#[test]
fn empty_relations_matches_absent_digest() {
    let absent = manifest(vec![claim("a"), claim("b")]);
    let mut empty = absent.clone();
    empty.relations = Some(vec![]);
    empty.digest = empty.computed_digest();
    let parsed = parse(&empty).expect("an empty relations section parses");
    assert_eq!(parsed.relations, Some(vec![]), "the empty section is not dropped");
    assert_eq!(parsed.canonical_bytes(), absent.canonical_bytes(), "canonical bytes match the absent section");
    assert_eq!(parsed.computed_digest(), absent.computed_digest());
    assert_eq!(parsed.digest, absent.digest);
    let canonical = String::from_utf8(parsed.canonical_bytes()).expect("canonical form is utf-8");
    assert!(!canonical.contains("relations"), "an empty section is omitted: {canonical}");
}

#[test]
fn relations_null_refuses() {
    let mut value = claim_value(&manifest(vec![claim("a"), claim("b")]));
    value["relations"] = json!(null);
    let err = Manifest::parse_str(&value.to_string()).expect_err("null is not a published shape");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("relations"), "{}", err.message);
}

#[test]
fn absent_relations_keeps_golden_digest() {
    let golden = golden();
    assert!(
        golden.relations.is_none(),
        "the golden fixture carries no relations section"
    );
    assert_eq!(
        String::from_utf8(golden.canonical_bytes()).expect("canonical form is utf-8"),
        GOLDEN_CANONICAL
    );
    assert_eq!(golden.computed_digest(), GOLDEN_DIGEST);
    golden.verify_digest().expect("the sealed golden digest verifies");

    let text = as_json(&golden);
    assert!(
        !text.contains("relations"),
        "an absent section is omitted from the document: {text}"
    );
    let resealed = manifest(golden.claims.clone());
    assert_eq!(resealed.computed_digest(), GOLDEN_DIGEST);
}