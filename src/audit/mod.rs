//! Audit core — drift records and the identity/profile refusals.
//!
//! Purpose: publish the machine-readable vocabulary of an audit
//! (`specs/audit-contract.md`): named drift items (`ac_named_drift`), their
//! deterministic ordering (`ac_deterministic`), and the refusals that run
//! before any claim comparison — foreign manifest (`ac_manifest_identity`),
//! unsupported profile (`ac_profile_match`), and an unparseable artifact
//! (`ac_unparseable`).
//!
//! Responsibilities: model the three drift classes and one drift record with
//! exactly the published field set; order a report by (class, claim key,
//! field, expected, actual) so repeated audits serialize identically; expose
//! `is_clean`; and refuse with `WeaveError` codes `E_FOREIGN_MANIFEST`,
//! `E_PROFILE_UNSUPPORTED`, and `E_ARTIFACT_UNPARSEABLE`.
//!
//! Rationale: these types are the audit's product, so they are output-only
//! and ordered at construction — there is no way to build a report whose byte
//! form depends on the order drifts were discovered. Envelope and exit-status
//! mirroring belongs to the command, and artifact parsing belongs to the
//! profile backends; neither is claimed here.

use crate::envelope::WeaveError;
use crate::manifest::Manifest;
use serde::{Deserialize, Serialize};

/// The distinct machine-readable drift classes (`ac_named_drift`), serialized
/// `snake_case`. Variant order is the primary report ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriftClass {
    /// The manifest claims a record the artifact does not carry.
    AbsentClaim,
    /// The artifact carries a record the manifest does not claim.
    AddedClaim,
    /// The record exists on both sides but a field differs.
    MutatedSpan,
}

/// One named drift: which claim, which field, the manifest's expectation, the
/// artifact's actual value, and the class. For `absent_claim` and
/// `added_claim` the side that does not exist is the empty string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drift {
    pub claim_key: String,
    pub field: String,
    pub expected: String,
    pub actual: String,
    pub class: DriftClass,
}

/// The complete drift list, never truncated (`ac_named_drift`). The field is
/// private so every report passes through [`DriftReport::new`], which applies
/// the published ordering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriftReport {
    drifts: Vec<Drift>,
}

impl DriftReport {
    /// Build a report in the published order: class, then claim key, then
    /// field, then expected and actual values. The full record participates so
    /// two reports of the same drifts serialize identically regardless of
    /// discovery order, even when only a value differs.
    pub fn new(mut drifts: Vec<Drift>) -> Self {
        drifts.sort_by(|left, right| {
            (
                left.class,
                left.claim_key.as_str(),
                left.field.as_str(),
                left.expected.as_str(),
                left.actual.as_str(),
            )
                .cmp(&(
                    right.class,
                    right.claim_key.as_str(),
                    right.field.as_str(),
                    right.expected.as_str(),
                    right.actual.as_str(),
                ))
        });
        Self { drifts }
    }

    /// The ordered drift list.
    pub fn drifts(&self) -> &[Drift] {
        &self.drifts
    }

    /// A report with no drifts is the equivalence verdict.
    pub fn is_clean(&self) -> bool {
        self.drifts.is_empty()
    }
}

/// Refuse an artifact whose stamp names a different manifest than the one
/// under audit, before any claim parsing (`ac_manifest_identity`).
///
/// Identity is the manifest's canonical content digest; a stale carried
/// `digest` field cannot stand in for the content it fails to cover.
pub fn check_manifest_identity(
    stamped_digest: &str,
    manifest: &Manifest,
) -> Result<(), WeaveError> {
    let computed = manifest.computed_digest();
    if stamped_digest == computed.as_str() {
        return Ok(());
    }
    Err(WeaveError::new(
        "E_FOREIGN_MANIFEST",
        format!(
            "artifact is stamped against manifest `{stamped_digest}`, but the manifest under audit digests to `{computed}`"
        ),
        "audit the artifact against the manifest it was rendered from; a foreign manifest is refused, never reported as drift",
    ))
}

/// Refuse an artifact stamped with a profile this build does not publish
/// (`ac_profile_match`); guessing at an unknown or newer profile is not
/// offered.
pub fn check_profile(stamped_profile: &str, supported: &[&str]) -> Result<(), WeaveError> {
    if supported.contains(&stamped_profile) {
        return Ok(());
    }
    Err(WeaveError::new(
        "E_PROFILE_UNSUPPORTED",
        format!(
            "artifact is stamped with profile `{stamped_profile}`; supported profiles: {}",
            supported.join(", ")
        ),
        "audit with a sunshine that publishes this profile, or re-render the artifact at a supported profile",
    ))
}

/// The contract-level refusal for an artifact that cannot be read at all: no
/// render stamp, truncated, wrong shape, or garbage (`ac_unparseable`).
pub fn unparseable(reason: impl Into<String>) -> WeaveError {
    WeaveError::new(
        "E_ARTIFACT_UNPARSEABLE",
        format!("artifact cannot be parsed: {}", reason.into()),
        "audit an artifact sunshine rendered whole; a missing render stamp or broken skeleton is never a drift report",
    )
}