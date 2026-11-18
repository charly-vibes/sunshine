//! Anchor manifest — the strict consumer side of the bajan/sunshine seam.
//!
//! Purpose: parse and canonicalize the published claim-anchor manifest
//! (`specs/anchor-manifest.md`) so a manifest that leaves the seam is either
//! exactly the published shape or a named refusal.
//!
//! Responsibilities: enforce `schema_version` against the supported set,
//! refuse unknown fields and duplicate claim keys, keep the claim field set
//! exact, model evidence as a present span or a typed absent marker, model
//! locators as scheme plus selector (never device coordinates), derive the
//! canonical byte form under stable claim-key ordering, and compute/verify the
//! sha256 content digest over that form with the digest field excluded.
//!
//! Rationale: silent tolerance at the seam is how provenance dies, so there
//! is no lenient mode and no serde default that repairs a record. The
//! canonical form is defined here — one algorithm consumed by both the
//! exporter and this parser — so a digest means the same bytes everywhere.

use crate::envelope::WeaveError;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt;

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

/// A verbatim evidence span, or the typed marker that replaces it when the
/// span fails export containment. Episode text lives in the descriptor, so
/// containment and episode presence are join-time concerns (sun-llk).
#[derive(Debug, Clone, PartialEq)]
pub enum EvidenceSpan {
    Present { episode_id: String, text: String },
    Absent { reason: String },
}

impl EvidenceSpan {
    /// The field names this shape publishes for the absent marker.
    const ABSENT_FIELDS: [&'static str; 2] = ["state", "reason"];
}

impl Serialize for EvidenceSpan {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            EvidenceSpan::Present { episode_id, text } => {
                let mut map = serializer.serialize_map(Some(3))?;
                map.serialize_entry("state", "present")?;
                map.serialize_entry("episode_id", episode_id)?;
                map.serialize_entry("text", text)?;
                map.end()
            }
            EvidenceSpan::Absent { reason } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("state", "absent")?;
                map.serialize_entry("reason", reason)?;
                map.end()
            }
        }
    }
}

struct EvidenceSpanVisitor;

impl<'de> Visitor<'de> for EvidenceSpanVisitor {
    type Value = EvidenceSpan;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("an evidence_span object with state present|absent")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut state: Option<String> = None;
        let mut episode_id: Option<String> = None;
        let mut text: Option<String> = None;
        let mut reason: Option<String> = None;

        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "state" => {
                    if state.is_some() {
                        return Err(de::Error::custom("duplicate field `state` in evidence_span"));
                    }
                    state = Some(map.next_value()?);
                }
                "episode_id" => {
                    if episode_id.is_some() {
                        return Err(de::Error::custom(
                            "duplicate field `episode_id` in evidence_span",
                        ));
                    }
                    episode_id = Some(map.next_value()?);
                }
                "text" => {
                    if text.is_some() {
                        return Err(de::Error::custom("duplicate field `text` in evidence_span"));
                    }
                    text = Some(map.next_value()?);
                }
                "reason" => {
                    if reason.is_some() {
                        return Err(de::Error::custom("duplicate field `reason` in evidence_span"));
                    }
                    reason = Some(map.next_value()?);
                }
                other => {
                    return Err(de::Error::custom(format!(
                        "unknown field `{other}` in evidence_span; expected `state`, `episode_id`, `text` (present) or `state`, `reason` (absent)"
                    )))
                }
            }
        }

        let state = state
            .ok_or_else(|| de::Error::custom("evidence_span is missing required field `state`"))?;
        match state.as_str() {
            "present" => {
                if reason.is_some() {
                    return Err(de::Error::custom(
                        "evidence_span state `present` does not carry `reason`",
                    ));
                }
                Ok(EvidenceSpan::Present {
                    episode_id: episode_id.ok_or_else(|| {
                        de::Error::custom(
                            "evidence_span state `present` is missing required field `episode_id`",
                        )
                    })?,
                    text: text.ok_or_else(|| {
                        de::Error::custom(
                            "evidence_span state `present` is missing required field `text`",
                        )
                    })?,
                })
            }
            "absent" => {
                if episode_id.is_some() || text.is_some() {
                    return Err(de::Error::custom(format!(
                        "evidence_span state `absent` carries exactly: {}",
                        EvidenceSpan::ABSENT_FIELDS.join(", ")
                    )));
                }
                Ok(EvidenceSpan::Absent {
                    reason: reason.ok_or_else(|| {
                        de::Error::custom(
                            "evidence_span state `absent` is missing required field `reason`",
                        )
                    })?,
                })
            }
            other => Err(de::Error::custom(format!(
                "evidence_span.state `{other}` is not published; expected one of: present, absent"
            ))),
        }
    }
}

impl<'de> Deserialize<'de> for EvidenceSpan {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(EvidenceSpanVisitor)
    }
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

/// A JSON value that refuses duplicate object keys at any depth.
///
/// `serde_json`'s ordinary map deserialization keeps the last occurrence and
/// says nothing, so a document could carry two `schema_version` values and
/// parse by accident. Strict parsing re-reads the raw document through this
/// type first; only a duplicate-free document reaches the typed model.
struct StrictJson(Value);

impl<'de> Deserialize<'de> for StrictJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StrictJsonVisitor)
    }
}

struct StrictJsonVisitor;

impl<'de> Visitor<'de> for StrictJsonVisitor {
    type Value = StrictJson;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Bool(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Number(value.into())))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Number(value.into())))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Number(
            serde_json::Number::from_f64(value)
                .ok_or_else(|| de::Error::custom("unsupported JSON number"))?,
        )))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::String(value.to_owned())))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::String(value)))
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Null))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(StrictJson(Value::Null))
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        StrictJson::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<StrictJson>()? {
            items.push(item.0);
        }
        Ok(StrictJson(Value::Array(items)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(de::Error::custom(format!("duplicate key `{key}`")));
            }
            let value: StrictJson = map.next_value()?;
            object.insert(key, value.0);
        }
        Ok(StrictJson(Value::Object(object)))
    }
}

impl Manifest {
    /// Parse and strictly validate a manifest document.
    ///
    /// The document is first re-read as [`StrictJson`] so duplicate keys in
    /// any object refuse — serde's default map handling would silently keep
    /// the last occurrence, which is exactly the repair this seam forbids.
    pub fn parse_str(raw: &str) -> Result<Self, WeaveError> {
        let value: StrictJson = serde_json::from_str(raw).map_err(|err| {
            WeaveError::new(
                "E_MANIFEST_STRICT",
                format!("manifest does not satisfy the published schema: {err}"),
                "fix the offending field; the schema refuses unknown fields and never repairs records",
            )
        })?;
        let manifest: Manifest = serde_json::from_value(value.0).map_err(|err| {
            WeaveError::new(
                "E_MANIFEST_STRICT",
                format!("manifest does not satisfy the published schema: {err}"),
                "fix the offending field; the schema refuses unknown fields and never repairs records",
            )
        })?;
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
            if claim.locator.scheme.trim().is_empty() {
                return Err(WeaveError::new(
                    "E_LOCATOR_INVALID",
                    format!("claim `{key}` (claims[{index}]) has an empty locator `scheme`"),
                    "fix the exporter; locators are semantic scheme plus selector payload",
                ));
            }
            if claim.locator.selector.trim().is_empty() {
                return Err(WeaveError::new(
                    "E_LOCATOR_INVALID",
                    format!("claim `{key}` (claims[{index}]) has an empty locator `selector`"),
                    "fix the exporter; locators are semantic scheme plus selector payload",
                ));
            }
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

/// Lowercase hex, no separators — the published digest encoding.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).expect("nibble is hex"));
        out.push(char::from_digit((byte & 0x0f) as u32, 16).expect("nibble is hex"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Golden vector computed independently (Python json.dumps +
    /// hashlib.sha256) from the published layout: claims sorted by claim
    /// key, published field order, no whitespace, digest field excluded.
    /// Pins the byte layout bajan's exporter must reproduce.
    const GOLDEN_MANIFEST: &str = r#"{"schema_version":"0.1","claims":[{"claim_key":"b","status":"active","text":"beta text","evidence_span":{"state":"present","episode_id":"ep-2","text":"evidence b"},"episode_lineage":["ep-2"],"locator":{"scheme":"text-range","selector":"local:ep-2"},"hedges":["hedged"],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}},{"claim_key":"a","status":"proposed","text":"alpha text","evidence_span":{"state":"absent","reason":"span failed containment"},"episode_lineage":["ep-1"],"locator":{"scheme":"text-range","selector":"local:ep-1"},"hedges":[],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}}],"digest":"sha256:05788ac376887fb8b4d52366dc79323ae5cac88056d1f800eb789de65b3ec69f"}"#;
    const GOLDEN_CANONICAL: &str = r#"{"schema_version":"0.1","claims":[{"claim_key":"a","status":"proposed","text":"alpha text","evidence_span":{"state":"absent","reason":"span failed containment"},"episode_lineage":["ep-1"],"locator":{"scheme":"text-range","selector":"local:ep-1"},"hedges":[],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}},{"claim_key":"b","status":"active","text":"beta text","evidence_span":{"state":"present","episode_id":"ep-2","text":"evidence b"},"episode_lineage":["ep-2"],"locator":{"scheme":"text-range","selector":"local:ep-2"},"hedges":["hedged"],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}}]}"#;
    const GOLDEN_DIGEST: &str =
        "sha256:05788ac376887fb8b4d52366dc79323ae5cac88056d1f800eb789de65b3ec69f";

    fn claim(key: &str) -> Claim {
        Claim {
            claim_key: key.to_string(),
            status: "active".to_string(),
            text: format!("claim {key} text"),
            evidence_span: EvidenceSpan::Present {
                episode_id: "ep-1".to_string(),
                text: "verbatim evidence".to_string(),
            },
            episode_lineage: vec!["ep-1".to_string()],
            locator: Locator {
                scheme: "text-range".to_string(),
                selector: "local:issue-1".to_string(),
            },
            hedges: vec![],
            provenance: Provenance {
                extractor_version: "extract-1".to_string(),
                adopting_actor: "actor".to_string(),
                adoption_time: "2026-11-18T00:00:00Z".to_string(),
            },
        }
    }

    /// A sealed manifest: digest computed over the canonical form.
    fn manifest(claims: Vec<Claim>) -> Manifest {
        let mut manifest = Manifest {
            schema_version: "0.1".to_string(),
            claims,
            digest: String::new(),
        };
        manifest.digest = manifest.computed_digest();
        manifest
    }

    fn as_json(manifest: &Manifest) -> String {
        serde_json::to_string(manifest).expect("manifest serializes")
    }

    fn parse(manifest: &Manifest) -> Result<Manifest, WeaveError> {
        Manifest::parse_str(&as_json(manifest))
    }

    fn claim_value(manifest: &Manifest) -> Value {
        serde_json::to_value(manifest).expect("manifest serializes")
    }

    fn golden() -> Manifest {
        Manifest::parse_str(GOLDEN_MANIFEST).expect("golden manifest parses")
    }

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
            let err = Manifest::parse_str(&value.to_string())
                .expect_err("every published field is required");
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
        let err =
            Manifest::parse_str(&value.to_string()).expect_err("a selector is a profile string");
        assert_eq!(err.code, "E_MANIFEST_STRICT");
    }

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
        // Independent serialization of the same document: serde_json's
        // default map is a BTreeMap, so re-serializing sorts object keys
        // differently from the golden text. The canonical form must not care.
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

    #[test]
    fn other_field_mutation_changes_digest() {
        let original = golden();
        let baseline = original.computed_digest();
        let mut mutations: Vec<Manifest> = Vec::new();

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
        if let EvidenceSpan::Present { text, .. } = &mut mutated.claims[0].evidence_span {
            text.push('!');
        }
        mutations.push(mutated);
        let mut mutated = original.clone();
        if let EvidenceSpan::Present { episode_id, .. } = &mut mutated.claims[0].evidence_span {
            *episode_id = "ep-9".to_string();
        }
        mutations.push(mutated);
        let mut mutated = original.clone();
        if let EvidenceSpan::Absent { reason } = &mut mutated.claims[1].evidence_span {
            reason.push('!');
        }
        mutations.push(mutated);
        let mut mutated = original.clone();
        mutated.claims[0].episode_lineage.push("ep-3".to_string());
        mutations.push(mutated);
        let mut mutated = original.clone();
        mutated.claims[0].locator.scheme = "pdf-area".to_string();
        mutations.push(mutated);
        let mut mutated = original.clone();
        mutated.claims[0].locator.selector = "local:ep-9".to_string();
        mutations.push(mutated);
        let mut mutated = original.clone();
        mutated.claims[0].hedges.push("maybe".to_string());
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
        let mut mutated = original.clone();
        mutated.claims.pop();
        mutations.push(mutated);

        for (index, mutated) in mutations.iter().enumerate() {
            assert_ne!(
                baseline,
                mutated.computed_digest(),
                "mutation {index} left the digest unchanged"
            );
        }
        let err = mutations[2]
            .verify_digest()
            .expect_err("stale digest no longer covers content");
        assert_eq!(err.code, "E_DIGEST_MISMATCH");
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
        let canonical =
            String::from_utf8(parsed.canonical_bytes()).expect("canonical form is utf-8");
        assert!(
            canonical.contains(
                r#""evidence_span":{"state":"absent","reason":"span failed containment"}"#
            ),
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
        let err = Manifest::parse_str(&value.to_string())
            .expect_err("the absent marker names its reason");
        assert_eq!(err.code, "E_MANIFEST_STRICT");
        assert!(err.message.contains("reason"), "{}", err.message);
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
    fn digest_field_mutation_alone_keeps_hashed_form() {
        let original = manifest(vec![claim("a")]);
        let mut mutated = original.clone();
        mutated.digest = "sha256:0000".to_string();
        assert_eq!(original.canonical_bytes(), mutated.canonical_bytes());
        assert_eq!(original.computed_digest(), mutated.computed_digest());
    }
}
