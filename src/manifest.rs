//! Anchor manifest — the strict consumer side of the bajan/sunshine seam.
//!
//! Purpose: parse and canonicalize the published claim-anchor manifest
//! (`specs/anchor-manifest.md`) so a manifest that leaves the seam is either
//! exactly the published shape or a named refusal.
//!
//! Responsibilities: enforce `schema_version` against the supported set,
//! refuse unknown fields and duplicate keys, keep the claim field set exact,
//! model evidence as a present span or a typed absent marker, model locators
//! as scheme plus selector (never device coordinates), derive the canonical
//! byte form under stable claim-key ordering, and compute/verify the sha256
//! content digest over that form with the digest field excluded.
//!
//! Rationale: silent tolerance at the seam is how provenance dies, so there
//! is no lenient mode and no serde default that repairs a record. The
//! canonical form is defined here — one algorithm consumed by both the
//! exporter and this parser — so a digest means the same bytes everywhere.

mod evidence;
mod strict_json;

use crate::envelope::WeaveError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use strict_json::StrictJson;

pub use evidence::EvidenceSpan;

/// Manifest schema versions this consumer publishes support for. A manifest
/// carrying any other version refuses with a refusal naming this set.
pub const SUPPORTED_SCHEMA_VERSIONS: &[&str] = &["0.1"];

/// The published manifest shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: String,
    pub claims: Vec<Claim>,
    pub digest: String,
}

/// One claim record: exactly the published field set, nothing more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub claim_key: String,
    pub status: String,
    pub text: String,
    pub evidence_span: EvidenceSpan,
    pub episode_lineage: Vec<String>,
    pub locator: Locator,
    pub hedges: Vec<String>,
    pub provenance: Provenance,
}

/// A semantic locator: a scheme plus its selector payload in the descriptor's
/// selector vocabulary. Device coordinates have no field here, so a
/// coordinate payload cannot parse (`am_semantic_locator`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locator {
    pub scheme: String,
    pub selector: String,
}

/// Where the claim came from: extractor identity, adopting actor, adoption
/// time. Confidence scores and embeddings never appear (`am_claim_fields`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub extractor_version: String,
    pub adopting_actor: String,
    pub adoption_time: String,
}

/// Canonical form: `schema_version` plus claims sorted by claim key, the
/// digest field deliberately absent (`am_digest` hashes this form).
#[derive(Serialize)]
struct CanonicalManifest<'a> {
    schema_version: &'a str,
    claims: Vec<&'a Claim>,
}

impl Manifest {
    /// Parse and strictly validate a manifest document.
    ///
    /// The document is first re-read as [`StrictJson`] so duplicate keys in
    /// any object refuse — serde's default map handling would silently keep
    /// the last occurrence, which is exactly the repair this seam forbids.
    pub fn parse_str(raw: &str) -> Result<Self, WeaveError> {
        let value: StrictJson = serde_json::from_str(raw).map_err(strict_refusal)?;
        let manifest: Manifest = serde_json::from_value(value.0).map_err(strict_refusal)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validate the invariants that are decidable without a descriptor.
    fn validate(&self) -> Result<(), WeaveError> {
        if !SUPPORTED_SCHEMA_VERSIONS.contains(&self.schema_version.as_str()) {
            return Err(WeaveError::new(
                "E_SCHEMA_VERSION",
                format!(
                    "unsupported manifest schema_version `{}`; supported: {}",
                    self.schema_version,
                    SUPPORTED_SCHEMA_VERSIONS.join(", ")
                ),
                "re-export with a supported schema_version, or upgrade sunshine",
            ));
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for (index, claim) in self.claims.iter().enumerate() {
            validate_claim(index, claim, &mut seen)?;
        }
        Ok(())
    }

    /// Canonical byte form: no whitespace, published field order, claims
    /// sorted by claim key, digest field excluded. Preserves
    /// `am_verbatim_span`'s "one normalization" rule by performing none here.
    ///
    /// The serialization cannot fail: every field is a string, a sequence of
    /// strings, or a struct of those — no map with non-string keys and no
    /// float. A schema addition that breaks that invariant must revisit this
    /// `expect`, so the seam never panics on shape it claims to refuse.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut claims: Vec<&Claim> = self.claims.iter().collect();
        claims.sort_by(|left, right| left.claim_key.cmp(&right.claim_key));
        let canonical = CanonicalManifest {
            schema_version: &self.schema_version,
            claims,
        };
        serde_json::to_vec(&canonical).expect("canonical manifest form serializes")
    }

    /// The content digest of the canonical form (`am_digest`).
    pub fn computed_digest(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.canonical_bytes());
        format!("sha256:{}", hex(&hasher.finalize()))
    }

    /// Refuse a manifest whose carried digest does not cover its content.
    pub fn verify_digest(&self) -> Result<(), WeaveError> {
        let computed = self.computed_digest();
        if self.digest != computed {
            return Err(WeaveError::new(
                "E_DIGEST_MISMATCH",
                format!(
                    "manifest digest `{}` does not match its canonical content `{computed}`",
                    self.digest
                ),
                "re-export the manifest; a digest that does not cover the content is not provenance",
            ));
        }
        Ok(())
    }
}

/// One strictness refusal: the schema names the field, never repairs it.
fn strict_refusal(err: serde_json::Error) -> WeaveError {
    WeaveError::new(
        "E_MANIFEST_STRICT",
        format!("manifest does not satisfy the published schema: {err}"),
        "fix the offending field; the schema refuses unknown fields and never repairs records",
    )
}

/// Check one claim record against `am_claim_fields`, `am_claim_key_canon`'s
/// nonempty rule, and `am_semantic_locator`.
fn validate_claim<'a>(
    index: usize,
    claim: &'a Claim,
    seen: &mut BTreeSet<&'a str>,
) -> Result<(), WeaveError> {
    let key = claim.claim_key.as_str();
    if key.trim().is_empty() {
        return Err(WeaveError::new(
            "E_CLAIM_KEY_INVALID",
            format!("claims[{index}].claim_key is empty or whitespace-only"),
            "fix the exporting store; an empty key cannot identify a claim",
        ));
    }
    if !seen.insert(key) {
        return Err(WeaveError::new(
            "E_DUPLICATE_CLAIM_KEY",
            format!("duplicate claim_key `{key}` at claims[{index}]"),
            "fix the exporter; one manifest carries one record per claim",
        ));
    }
    if claim.episode_lineage.is_empty() {
        return Err(WeaveError::new(
            "E_CLAIM_LINEAGE_EMPTY",
            format!("claim `{key}` (claims[{index}]) carries an empty episode lineage"),
            "fix the exporter; a claim names at least one supporting episode",
        ));
    }
    check_locator(index, claim)
}

/// A locator is a scheme plus a selector; a blank half is not a locator.
fn check_locator(index: usize, claim: &Claim) -> Result<(), WeaveError> {
    for (field, value) in [
        ("scheme", claim.locator.scheme.as_str()),
        ("selector", claim.locator.selector.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(WeaveError::new(
                "E_LOCATOR_INVALID",
                format!(
                    "claim `{}` (claims[{index}]) has an empty locator `{field}`",
                    claim.claim_key
                ),
                "fix the exporter; locators are semantic scheme plus selector payload",
            ));
        }
    }
    Ok(())
}

/// Lowercase hex, no separators — the published digest encoding.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).expect("nibble is hex"));
        out.push(char::from_digit((byte & 0x0f) as u32, 16).expect("nibble is hex"));
    }
    out
}
