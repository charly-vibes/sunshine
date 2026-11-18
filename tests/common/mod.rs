//! Shared fixtures for the anchor-manifest contract tests.
#![allow(dead_code)]

use serde_json::Value;
use sunshine::envelope::WeaveError;
use sunshine::manifest::{Claim, EvidenceSpan, Locator, Manifest, Provenance};

/// Golden vector computed independently (Python json.dumps + hashlib.sha256)
/// from the published layout: claims sorted by claim key, published field
/// order, no whitespace, digest field excluded. Pins the byte layout bajan's
/// exporter must reproduce.
pub const GOLDEN_MANIFEST: &str = r#"{"schema_version":"0.1","claims":[{"claim_key":"b","status":"active","text":"beta text","evidence_span":{"state":"present","episode_id":"ep-2","text":"evidence b"},"episode_lineage":["ep-2"],"locator":{"scheme":"text-range","selector":"local:ep-2"},"hedges":["hedged"],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}},{"claim_key":"a","status":"proposed","text":"alpha text","evidence_span":{"state":"absent","reason":"span failed containment"},"episode_lineage":["ep-1"],"locator":{"scheme":"text-range","selector":"local:ep-1"},"hedges":[],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}}],"digest":"sha256:05788ac376887fb8b4d52366dc79323ae5cac88056d1f800eb789de65b3ec69f"}"#;
pub const GOLDEN_CANONICAL: &str = r#"{"schema_version":"0.1","claims":[{"claim_key":"a","status":"proposed","text":"alpha text","evidence_span":{"state":"absent","reason":"span failed containment"},"episode_lineage":["ep-1"],"locator":{"scheme":"text-range","selector":"local:ep-1"},"hedges":[],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}},{"claim_key":"b","status":"active","text":"beta text","evidence_span":{"state":"present","episode_id":"ep-2","text":"evidence b"},"episode_lineage":["ep-2"],"locator":{"scheme":"text-range","selector":"local:ep-2"},"hedges":["hedged"],"provenance":{"extractor_version":"extract-1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}}]}"#;
pub const GOLDEN_DIGEST: &str =
    "sha256:05788ac376887fb8b4d52366dc79323ae5cac88056d1f800eb789de65b3ec69f";

pub fn claim(key: &str) -> Claim {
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
pub fn manifest(claims: Vec<Claim>) -> Manifest {
    let mut manifest = Manifest {
        schema_version: "0.1".to_string(),
        claims,
        relations: None,
        digest: String::new(),
    };
    manifest.digest = manifest.computed_digest();
    manifest
}

pub fn as_json(manifest: &Manifest) -> String {
    serde_json::to_string(manifest).expect("manifest serializes")
}

pub fn parse(manifest: &Manifest) -> Result<Manifest, WeaveError> {
    Manifest::parse_str(&as_json(manifest))
}

pub fn claim_value(manifest: &Manifest) -> Value {
    serde_json::to_value(manifest).expect("manifest serializes")
}

pub fn golden() -> Manifest {
    Manifest::parse_str(GOLDEN_MANIFEST).expect("golden manifest parses")
}
