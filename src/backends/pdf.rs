//! Pdf backend — the one geometry-rendering profile, pdf/1.
//!
//! Purpose: emit and audit the pdf profile (`render.backends`
//! `bk_pdf_annotations`, `bk_pdf_annex`, `rb_deterministic_pdf`): highlight
//! annotations keyed by claim key, the manifest embedded as an attachment,
//! the stamp as XMP, and a visible annex page for unordered and unanchored
//! claims.
//!
//! Responsibilities: dispatch `render` to `emit` (deterministic PDF-1.4
//! bytes with an exact-offset xref table) and `audit` to `parse` (strict
//! read-back over exactly this profile), and build the observed field map
//! `compare_claims` audits — the backend's own canonicalizer, kept here to
//! pair with the trait impl it serves.
//!
//! Rationale: the profile's page geometry is the published flow-layout
//! formula in `layout`, never descriptor data — sunset owns source geometry
//! and the v1 descriptor carries none (`fleet.boundaries.fb_geometry_owner`),
//! so the boundary stays honest. The submodules are `pub` so contract tests
//! can recompute the published formula; no re-exports are needed.

pub mod emit;
pub mod layout;
pub mod parse;

use crate::audit::DriftReport;
use crate::backends::claim_fields;
use crate::envelope::WeaveError;
use crate::ir::Ir;
use crate::manifest::{EvidenceSpan, Manifest};
use crate::stamp::RenderStamp;
use std::collections::BTreeMap;
use super::Backend;

/// The format identifier used by the closed format set.
pub const BACKEND_ID: &str = "pdf";
/// The profile version stamped into every pdf artifact.
pub const PROFILE_VERSION: &str = "pdf/1";

/// Claim keys mapped to the char ranges their highlights claim.
type Ranges = BTreeMap<String, Vec<(usize, usize, usize)>>;
/// One claim's comparable field values.
type Fields = BTreeMap<String, String>;

/// The pdf backend; every render input is a parameter.
pub struct PdfBackend;

impl Backend for PdfBackend {
    fn id(&self) -> &'static str {
        BACKEND_ID
    }

    fn profile_version(&self) -> &'static str {
        PROFILE_VERSION
    }

    fn render(&self, ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
        emit::emit(ir, stamp)
    }

    fn audit(&self, artifact: &[u8], manifest: &Manifest) -> Result<DriftReport, WeaveError> {
        parse::audit(artifact, manifest)
    }
}

/// The observed field map `compare_claims` audits. Fields ride the embedded
/// manifest — the artifact's record — except that a present span's evidence
/// is what the page actually renders, and a claim carried nowhere (no
/// annotations, no annex record) is not observed at all, so its absence names
/// drift. Annotation keys the embedded manifest lacks are observed empty so
/// they name added-claim drift.
pub(crate) fn observed(
    carried: &Manifest,
    claimed: &Ranges,
    lines: &[String],
    annex: &[String],
) -> BTreeMap<String, Fields> {
    let mut observed = BTreeMap::new();
    for claim in &carried.claims {
        match (&claim.evidence_span, claimed.get(&claim.claim_key)) {
            (EvidenceSpan::Present { episode_id, text }, Some(ranges)) => {
                let rendered = rendered(ranges, lines);
                let mut fields = claim_fields(claim);
                if rendered != *text {
                    fields.insert(
                        "evidence".to_string(),
                        format!("present|{episode_id}|{rendered}"),
                    );
                }
                observed.insert(claim.claim_key.clone(), fields);
            }
            (EvidenceSpan::Present { .. }, None) | (EvidenceSpan::Absent { .. }, _) => {
                if annex_names(annex, &claim.claim_key) {
                    observed.insert(claim.claim_key.clone(), claim_fields(claim));
                }
            }
        }
    }
    observed.extend(claimed_without_manifest_entry(carried, claimed));
    observed
}

/// Keys the artifact claims that the manifest does not: empty field sets.
fn claimed_without_manifest_entry(
    carried: &Manifest,
    claimed: &Ranges,
) -> BTreeMap<String, Fields> {
    claimed
        .keys()
        .filter(|key| !carried.claims.iter().any(|claim| &claim.claim_key == *key))
        .map(|key| (key.clone(), BTreeMap::new()))
        .collect()
}

/// The rendered evidence for one claim: its claimed char slices, in order.
fn rendered(ranges: &[(usize, usize, usize)], lines: &[String]) -> String {
    let mut out = String::new();
    for &(line, start, end) in ranges {
        out.extend(lines[line].chars().skip(start).take(end - start));
    }
    out
}

/// Does the annex carry a record naming this claim key?
fn annex_names(annex: &[String], key: &str) -> bool {
    annex.iter().any(|record| record.splitn(2, " | ").next() == Some(key))
}

/// One `<sun:field>value</sun:field>` XMP element's value.
pub(crate) fn xmp_field(xmp: &str, field: &str) -> Option<String> {
    let open = format!("<sun:{field}>");
    let close = format!("</sun:{field}>");
    let start = xmp.find(&open)? + open.len();
    let end = xmp[start..].find(&close)?;
    Some(xml_unescape(&xmp[start..start + end]))
}

fn xml_unescape(value: &str) -> String {
    value.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}
