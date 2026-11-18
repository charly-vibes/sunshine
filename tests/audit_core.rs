//! Audit-core contract tests: drift records and the pre-parse refusals.
//!
//! Purpose: prove the audit vocabulary of `specs/audit-contract.md` —
//! `ac_named_drift` classes and fields, `ac_deterministic` report ordering,
//! `ac_manifest_identity`, `ac_profile_match`, and `ac_unparseable` — at the
//! module surface the commands will call.
//!
//! Responsibilities: check the drift classes serialize snake_case, that a
//! report orders by (class, claim key, field, expected, actual) independent of
//! insertion order, that `is_clean` agrees with emptiness, and that each
//! refusal carries its published code, a message naming the offending input,
//! and non-empty remediation.
//!
//! Rationale: these are output types, so the tests compare serialized bytes
//! and ordered slices; nothing here asserts CLI behavior, envelope shape, or
//! exit status, which belong to the command.

mod common;

use common::{claim, manifest};
use serde_json::json;
use sunshine::audit::{
    check_manifest_identity, check_profile, unparseable, Drift, DriftClass, DriftReport,
};

/// One drift with the published field set.
fn drift(class: DriftClass, key: &str, field: &str) -> Drift {
    Drift {
        claim_key: key.to_string(),
        field: field.to_string(),
        expected: "manifest".to_string(),
        actual: "artifact".to_string(),
        class,
    }
}

#[test]
fn drift_classes_serialize_snake_case() {
    assert_eq!(
        serde_json::to_value(DriftClass::AbsentClaim).expect("class serializes"),
        json!("absent_claim")
    );
    assert_eq!(
        serde_json::to_value(DriftClass::AddedClaim).expect("class serializes"),
        json!("added_claim")
    );
    assert_eq!(
        serde_json::to_value(DriftClass::MutatedSpan).expect("class serializes"),
        json!("mutated_span")
    );
}

#[test]
fn drift_record_carries_published_fields() {
    let value = serde_json::to_value(drift(DriftClass::MutatedSpan, "a", "text"))
        .expect("drift serializes");
    assert_eq!(
        value,
        json!({
            "claim_key": "a",
            "field": "text",
            "expected": "manifest",
            "actual": "artifact",
            "class": "mutated_span",
        })
    );
}

#[test]
fn drift_report_orders_by_class_key_and_field() {
    let report = DriftReport::new(vec![
        drift(DriftClass::MutatedSpan, "a", "text"),
        drift(DriftClass::AddedClaim, "m", "text"),
        drift(DriftClass::MutatedSpan, "a", "evidence"),
        drift(DriftClass::AbsentClaim, "z", "text"),
    ]);
    let ordered: Vec<(DriftClass, &str, &str)> = report
        .drifts()
        .iter()
        .map(|item| (item.class, item.claim_key.as_str(), item.field.as_str()))
        .collect();
    assert_eq!(
        ordered,
        vec![
            (DriftClass::AbsentClaim, "z", "text"),
            (DriftClass::AddedClaim, "m", "text"),
            (DriftClass::MutatedSpan, "a", "evidence"),
            (DriftClass::MutatedSpan, "a", "text"),
        ]
    );
    assert!(!report.is_clean(), "a report with drifts is not clean");
    assert!(DriftReport::new(vec![]).is_clean());
}

#[test]
fn drift_report_bytes_ignore_insertion_order() {
    let ordered = DriftReport::new(vec![
        drift(DriftClass::AbsentClaim, "a", "text"),
        drift(DriftClass::MutatedSpan, "b", "text"),
    ]);
    let reversed = DriftReport::new(vec![
        drift(DriftClass::MutatedSpan, "b", "text"),
        drift(DriftClass::AbsentClaim, "a", "text"),
    ]);
    assert_eq!(
        serde_json::to_vec(&ordered).expect("report serializes"),
        serde_json::to_vec(&reversed).expect("report serializes")
    );
}

#[test]
fn drift_report_breaks_ties_on_expected_and_actual() {
    let mut first = drift(DriftClass::MutatedSpan, "a", "text");
    first.expected = "expected-alpha".to_string();
    first.actual = "actual-alpha".to_string();
    let mut second = drift(DriftClass::MutatedSpan, "a", "text");
    second.expected = "expected-beta".to_string();
    second.actual = "actual-beta".to_string();

    let ordered = DriftReport::new(vec![first.clone(), second.clone()]);
    let reversed = DriftReport::new(vec![second, first]);
    assert_eq!(ordered.drifts()[0].expected, "expected-alpha");
    assert_eq!(
        serde_json::to_vec(&ordered).expect("report serializes"),
        serde_json::to_vec(&reversed).expect("report serializes")
    );
}

#[test]
fn manifest_identity_accepts_the_stamped_manifest() {
    let against = manifest(vec![claim("a")]);
    let verdict = check_manifest_identity(&against.computed_digest(), &against);
    assert!(
        verdict.is_ok(),
        "the manifest the artifact was stamped against is accepted: {verdict:?}"
    );
}

#[test]
fn manifest_identity_refuses_a_foreign_manifest() {
    let stamped = manifest(vec![claim("a")]).computed_digest();
    let under_audit = manifest(vec![claim("b")]);
    let err = check_manifest_identity(&stamped, &under_audit)
        .expect_err("a different manifest content is foreign");
    assert_eq!(err.code, "E_FOREIGN_MANIFEST");
    assert!(
        err.message.contains(stamped.as_str())
            && err.message.contains(under_audit.computed_digest().as_str()),
        "the refusal names both digests: {}",
        err.message
    );
    assert!(!err.remediation.trim().is_empty(), "every refusal carries remediation");
}

#[test]
fn profile_check_accepts_supported_and_refuses_unknown() {
    check_profile("0.1", &["0.1", "0.2"]).expect("a published profile is accepted");
    let err = check_profile("9.9", &["0.1", "0.2"]).expect_err("an unpublished profile refuses");
    assert_eq!(err.code, "E_PROFILE_UNSUPPORTED");
    assert!(
        err.message.contains("9.9") && err.message.contains("0.1, 0.2"),
        "the refusal names the offending and supported profiles: {}",
        err.message
    );
    assert!(!err.remediation.trim().is_empty(), "every refusal carries remediation");
}

#[test]
fn unparseable_names_the_reason_and_a_remediation() {
    let err = unparseable("render stamp missing");
    assert_eq!(err.code, "E_ARTIFACT_UNPARSEABLE");
    assert!(
        err.message.contains("render stamp missing"),
        "the refusal carries the reason: {}",
        err.message
    );
    assert!(!err.remediation.trim().is_empty(), "every refusal carries remediation");
}