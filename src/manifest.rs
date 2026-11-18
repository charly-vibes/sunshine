//! Anchor manifest — the strict consumer side of the bajan/sunshine seam.
//!
//! Purpose: parse and canonicalize the published claim-anchor manifest
//! (`specs/anchor-manifest.md`) so a manifest that leaves the seam is either
//! exactly the published shape or a named refusal.
//!
//! Responsibilities: enforce `schema_version` against the supported set,
//! refuse unknown fields and duplicate keys, keep the claim field set exact,
//! model evidence as a present span or a typed absent marker, model locators
//! as scheme plus selector (never device coordinates), model the optional
//! inter-claim relations section against a closed type vocabulary and
//! existing claim keys, derive the canonical byte form under stable claim-key
//! and relation ordering, and compute/verify the sha256 content digest over
//! that form with the digest field excluded.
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

/// The closed relation vocabulary (`am_relations`). A relation naming any
/// other type refuses; the schema publishes no extension mechanism.
pub const RELATION_TYPES: &[&str] = &["supports", "contradicts"];

/// The published manifest shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: String,
    pub claims: Vec<Claim>,
    /// Optional inter-claim relations (`am_relations`). Absent is valid; a
    /// present section must be an array and is validated against the closed
    /// type vocabulary and the claim keys this manifest carries. An explicit
    /// `null` refuses, because the published schema publishes no null shape.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "absent_or_array"
    )]
    pub relations: Option<Vec<Relation>>,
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

/// One inter-claim relation: a published type plus the two claim keys it
/// connects (`am_relations`). The field set is exact — an unknown relation
/// field refuses like any other record at this seam.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relation {
    #[serde(rename = "type")]
    pub relation_type: String,
    pub from: String,
    pub to: String,
}

/// Canonical form: `schema_version` plus claims sorted by claim key, an
/// optional relations section sorted by (type, from, to), and the digest
/// field deliberately absent (`am_digest` hashes this form).
#[derive(Serialize)]
struct CanonicalManifest<'a> {
    schema_version: &'a str,
    claims: Vec<&'a Claim>,
    #[serde(skip_serializing_if = "Option::is_none")]
    relations: Option<Vec<&'a Relation>>,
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
        self.validate_relations(&seen)
    }

    /// Check the optional relations section against `am_relations`. An absent
    /// section is valid and validates as nothing.
    fn validate_relations(&self, keys: &BTreeSet<&str>) -> Result<(), WeaveError> {
        let Some(relations) = self.relations.as_ref() else {
            return Ok(());
        };
        for (index, relation) in relations.iter().enumerate() {
            check_relation_type_and_edges(index, relation)?;
            check_relation_endpoints(index, relation, keys)?;
        }
        Ok(())
    }

    /// Canonical byte form: no whitespace, published field order, claims
    /// sorted by claim key, relations (when present) sorted by (type, from,
    /// to), digest field excluded. Preserves `am_verbatim_span`'s "one
    /// normalization" rule by performing none here.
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
            relations: self.canonical_relations(),
        };
        serde_json::to_vec(&canonical).expect("canonical manifest form serializes")
    }

    /// Relations ordered by (type, from, to) when the section is present and
    /// non-empty; `None` and `Some(vec![])` both stay `None`, so an empty
    /// section keeps the exact canonical bytes and digest of an absent one
    /// (`am_relations`, `am_digest`).
    fn canonical_relations(&self) -> Option<Vec<&Relation>> {
        let relations = self.relations.as_ref().filter(|relations| !relations.is_empty())?;
        let mut ordered: Vec<&Relation> = relations.iter().collect();
        ordered.sort_by(|left, right| {
            (
                left.relation_type.as_str(),
                left.from.as_str(),
                left.to.as_str(),
            )
                .cmp(&(
                    right.relation_type.as_str(),
                    right.from.as_str(),
                    right.to.as_str(),
                ))
        });
        Some(ordered)
    }

    /// The content digest of the canonical form (`am_digest`).
    pub fn computed_digest(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.canonical_bytes());
        format!("sha256:{}", hex_digest(&hasher.finalize()))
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

/// Absent leaves the default `None`; a present value must be an array. serde's
/// `Option` would read an explicit `null` as "absent", which the published
/// schema does not allow.
fn absent_or_array<'de, D>(deserializer: D) -> Result<Option<Vec<Relation>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match Option::<Vec<Relation>>::deserialize(deserializer)? {
        Some(relations) => Ok(Some(relations)),
        None => Err(serde::de::Error::custom(
            "`relations` must be an array when present; null is not a published shape",
        )),
    }
}

/// Check one relation record against `am_relations`: the type comes from the
/// published vocabulary, and the two endpoints name distinct claims — an
/// inter-claim relation cannot be a self-edge.
fn check_relation_type_and_edges(index: usize, relation: &Relation) -> Result<(), WeaveError> {
    if !RELATION_TYPES.contains(&relation.relation_type.as_str()) {
        return Err(WeaveError::new(
            "E_RELATION_TYPE",
            format!(
                "relations[{index}] names relation type `{}`; published types: {}",
                relation.relation_type,
                RELATION_TYPES.join(", ")
            ),
            "fix the exporter; the relation vocabulary is closed",
        ));
    }
    if relation.from == relation.to {
        return Err(WeaveError::new(
            "E_RELATION_SELF",
            format!(
                "relations[{index}] relates claim key `{}` to itself",
                relation.from
            ),
            "fix the exporter; an inter-claim relation cannot be a self-edge",
        ));
    }
    Ok(())
}

/// Both endpoints must name claim keys this manifest carries; a reference to
/// any other key is dangling, not a to-be-resolved-elsewhere pointer.
fn check_relation_endpoints(
    index: usize,
    relation: &Relation,
    keys: &BTreeSet<&str>,
) -> Result<(), WeaveError> {
    for (side, key) in [("from", &relation.from), ("to", &relation.to)] {
        if !keys.contains(key.as_str()) {
            return Err(WeaveError::new(
                "E_RELATION_DANGLING",
                format!(
                    "relations[{index}].{side} references claim key `{key}`, \
                     which no claim in this manifest carries"
                ),
                "fix the exporter; a relation connects claims this manifest carries",
            ));
        }
    }
    Ok(())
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
pub fn hex_digest(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).expect("nibble is hex"));
        out.push(char::from_digit((byte & 0x0f) as u32, 16).expect("nibble is hex"));
    }
    out
}
