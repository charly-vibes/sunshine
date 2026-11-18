//! Anchor-manifest contract tests: canonical form and digest.
//!
//! These bind `p_deterministic_export` and `p_digest` through their
//! `.espectacular` contract TOMLs.

mod common;

use common::*;
use serde_json::Value;
use sunshine::manifest::{EvidenceSpan, Manifest};

#[test]
fn canonical_bytes_are_identical_across_claim_order() {
    let forward = manifest(vec![claim("a"), claim("b"), claim("c")]);
    let reversed = manifest(vec![claim("c"), claim("b"), claim("a")]);
    assert_eq!(forward.canonical_bytes(), reversed.canonical_bytes());
    assert_eq!(forward.computed_digest(), reversed.computed_digest());
}

#[test]
fn canonical_bytes_are_stable_across_runs() {
    let direct = golden();
    // Independent serialization of the same document: serde_json's default
    // map is a BTreeMap, so re-serializing sorts object keys differently
    // from the golden text. The canonical form must not care.
    let value: Value = serde_json::from_str(GOLDEN_MANIFEST).expect("golden is json");
    let rewritten = value.to_string();
    assert_ne!(rewritten, GOLDEN_MANIFEST, "re-serialization reorders keys");
    let reparsed = Manifest::parse_str(&rewritten).expect("key order is not significant");
    assert_eq!(direct.canonical_bytes(), reparsed.canonical_bytes());
    assert_eq!(
        String::from_utf8(reparsed.canonical_bytes()).expect("canonical form is utf-8"),
        GOLDEN_CANONICAL
    );
    assert_eq!(direct.computed_digest(), reparsed.computed_digest());
}

#[test]
fn digest_is_sha256_of_canonical_form_without_digest_field() {
    let parsed = golden();
    assert_eq!(
        String::from_utf8(parsed.canonical_bytes()).expect("canonical form is utf-8"),
        GOLDEN_CANONICAL
    );
    assert_eq!(parsed.computed_digest(), GOLDEN_DIGEST);
    parsed.verify_digest().expect("golden digest verifies");

    let rewritten = GOLDEN_MANIFEST.replace(GOLDEN_DIGEST, "sha256:ignored");
    let tampered = Manifest::parse_str(&rewritten).expect("digest is a field, not a check");
    assert_eq!(tampered.canonical_bytes(), parsed.canonical_bytes());
    assert_eq!(tampered.computed_digest(), GOLDEN_DIGEST);
    let err = tampered
        .verify_digest()
        .expect_err("a digest that does not cover the content is refused");
    assert_eq!(err.code, "E_DIGEST_MISMATCH");
}

/// Mutations of the values that live directly on the claim record.
fn record_mutations(original: &Manifest) -> Vec<Manifest> {
    let mut mutations = Vec::new();
    let mut mutated = original.clone();
    mutated.claims[0].claim_key = "z".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].status = "rejected".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].text = "different text".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].episode_lineage.push("ep-3".to_string());
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].hedges.push("maybe".to_string());
    mutations.push(mutated);
    mutations
}

/// Mutations of the evidence span in both of its published variants.
fn evidence_mutations(original: &Manifest) -> Vec<Manifest> {
    let mut mutations = Vec::new();
    let mut mutated = original.clone();
    mutated.claims[0].evidence_span = EvidenceSpan::Present {
        episode_id: "ep-2".to_string(),
        text: "evidence b!".to_string(),
    };
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].evidence_span = EvidenceSpan::Present {
        episode_id: "ep-9".to_string(),
        text: "evidence b".to_string(),
    };
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[1].evidence_span = EvidenceSpan::Absent {
        reason: "span failed containment!".to_string(),
    };
    mutations.push(mutated);
    mutations
}

/// Mutations of the locator and provenance records.
fn locator_provenance_mutations(original: &Manifest) -> Vec<Manifest> {
    let mut mutations = Vec::new();
    let mut mutated = original.clone();
    mutated.claims[0].locator.scheme = "pdf-area".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].locator.selector = "local:ep-9".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].provenance.extractor_version = "extract-2".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].provenance.adopting_actor = "other".to_string();
    mutations.push(mutated);
    let mut mutated = original.clone();
    mutated.claims[0].provenance.adoption_time = "2026-11-19T00:00:00Z".to_string();
    mutations.push(mutated);
    mutations
}

#[test]
fn other_field_mutation_changes_digest() {
    let original = golden();
    let baseline = original.computed_digest();
    let mutations: Vec<Manifest> = record_mutations(&original)
        .into_iter()
        .chain(evidence_mutations(&original))
        .chain(locator_provenance_mutations(&original))
        .chain(std::iter::once({
            let mut removed = original.clone();
            removed.claims.pop();
            removed
        }))
        .collect();

    for (index, mutated) in mutations.iter().enumerate() {
        assert_ne!(
            baseline,
            mutated.computed_digest(),
            "mutation {index} left the digest unchanged"
        );
    }
    let stale = &mutations[2];
    let err = stale
        .verify_digest()
        .expect_err("stale digest no longer covers content");
    assert_eq!(err.code, "E_DIGEST_MISMATCH");
}

#[test]
fn digest_field_mutation_alone_keeps_hashed_form() {
    let original = golden();
    let mut mutated = original.clone();
    mutated.digest = "sha256:0000".to_string();
    assert_eq!(original.canonical_bytes(), mutated.canonical_bytes());
    assert_eq!(original.computed_digest(), mutated.computed_digest());
}
