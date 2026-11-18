//! Backend registry and the single-IR boundary.
//!
//! Purpose: every format backend consumes the anchored-document IR alone
//! (`ai_single_ir`) and publishes a profile whose audit parser recovers the
//! claim fields.
//!
//! Responsibilities: define the `Backend` trait, the format registry, and the
//! claim-field comparison that turns a parsed artifact into named drift.
//!
//! Rationale: keeping the comparison here means every profile audits through
//! one canonicalizer instead of forking drift handling per backend.

pub mod html;
pub mod md;
pub mod org;
pub mod pdf;

use crate::audit::{Drift, DriftClass, DriftReport};
use crate::envelope::WeaveError;
use crate::ir::Ir;
use crate::manifest::{Claim, Manifest};
use crate::stamp::RenderStamp;
use std::collections::BTreeMap;

/// One format backend: emits the IR and parses its own profile back.
pub trait Backend {
    /// Format identifier used by the closed format set.
    fn id(&self) -> &'static str;
    /// Profile version stamped into the artifact.
    fn profile_version(&self) -> &'static str;
    /// Emit the IR as this profile's artifact, stamp included.
    fn render(&self, ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError>;
    /// Parse the artifact and report field-level drift against the manifest.
    fn audit(&self, artifact: &[u8], manifest: &Manifest) -> Result<DriftReport, WeaveError>;
}

/// Resolve the closed format set to a backend.
pub fn backend_for(format: &str) -> Option<Box<dyn Backend>> {
    match format {
        "md" => Some(Box::new(md::MdBackend)),
        "html" => Some(Box::new(html::HtmlBackend)),
        "org" => Some(Box::new(org::OrgBackend)),
        "pdf" => Some(Box::new(pdf::PdfBackend)),
        _ => None,
    }
}

/// The client-visible field set compared by every audit.
pub const AUDIT_FIELDS: [&str; 7] = [
    "status",
    "text",
    "evidence",
    "lineage",
    "locator",
    "hedges",
    "provenance",
];

/// One claim's comparable field values, in the profile's published vocabulary.
pub fn claim_fields(claim: &Claim) -> BTreeMap<String, String> {
    let evidence = match &claim.evidence_span {
        crate::manifest::EvidenceSpan::Present { episode_id, text } => {
            format!("present|{episode_id}|{text}")
        }
        crate::manifest::EvidenceSpan::Absent { reason } => format!("absent|{reason}"),
    };
    BTreeMap::from([
        ("status".to_string(), claim.status.clone()),
        ("text".to_string(), claim.text.clone()),
        ("evidence".to_string(), evidence),
        ("lineage".to_string(), claim.episode_lineage.join("\u{1f}")),
        (
            "locator".to_string(),
            format!("{}|{}", claim.locator.scheme, claim.locator.selector),
        ),
        ("hedges".to_string(), claim.hedges.join("\u{1f}")),
        (
            "provenance".to_string(),
            format!(
                "{}|{}|{}",
                claim.provenance.extractor_version,
                claim.provenance.adopting_actor,
                claim.provenance.adoption_time
            ),
        ),
    ])
}

/// Compare a parsed artifact's claims against the manifest's claims.
///
/// The report is deterministic: an absent claim is missing from `observed`,
/// an added claim is only in `observed`, and a mutated field names the field
/// with expected and actual values.
pub fn compare_claims(
    manifest: &Manifest,
    observed: &BTreeMap<String, BTreeMap<String, String>>,
) -> DriftReport {
    let mut drifts = Vec::new();
    for claim in &manifest.claims {
        drifts.extend(compare_one_claim(claim, observed));
    }
    drifts.extend(added_claims(manifest, observed));
    DriftReport::new(drifts)
}

/// Drift for one manifest claim: absence or per-field mutation.
fn compare_one_claim(
    claim: &Claim,
    observed: &BTreeMap<String, BTreeMap<String, String>>,
) -> Vec<Drift> {
    let Some(found) = observed.get(&claim.claim_key) else {
        return vec![Drift {
            claim_key: claim.claim_key.clone(),
            field: "claim".to_string(),
            expected: "present".to_string(),
            actual: "absent".to_string(),
            class: DriftClass::AbsentClaim,
        }];
    };
    let expected = claim_fields(claim);
    AUDIT_FIELDS
        .iter()
        .filter_map(|field| {
            let want = expected.get(*field).cloned().unwrap_or_default();
            let have = found.get(*field).cloned().unwrap_or_default();
            (want != have).then(|| Drift {
                claim_key: claim.claim_key.clone(),
                field: field.to_string(),
                expected: want,
                actual: have,
                class: DriftClass::MutatedSpan,
            })
        })
        .collect()
}

/// Claims the artifact carries that the manifest does not.
fn added_claims(
    manifest: &Manifest,
    observed: &BTreeMap<String, BTreeMap<String, String>>,
) -> Vec<Drift> {
    observed
        .keys()
        .filter(|key| !manifest.claims.iter().any(|claim| &claim.claim_key == *key))
        .map(|key| Drift {
            claim_key: key.clone(),
            field: "claim".to_string(),
            expected: "absent".to_string(),
            actual: "present".to_string(),
            class: DriftClass::AddedClaim,
        })
        .collect()
}
