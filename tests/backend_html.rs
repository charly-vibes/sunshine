//! HTML backend contract tests: self-containment, manifest round-trip, and
//! audit behavior through `.espectacular/render-backends/p-html-selfcontained`.
//!
//! Purpose: bind `p_html_selfcontained` (`bk_html_selfcontained`) — one
//! self-contained document, the manifest embedded as JSON that parses back,
//! and an audit that is clean unmodified, names drift on claim edits, and
//! refuses unreadable, foreign, and unknown-profile artifacts.
//!
//! Responsibilities: drive the backend only through its public surface —
//! `Backend::render`, `Backend::audit`, and the strict manifest seam.
//!
//! Rationale: the profile is a parser contract, so every assertion reads the
//! emitted bytes or the drift report, never backend internals.

use serde_json::{json, Value};
use sunshine::audit::{DriftClass, DriftReport};
use sunshine::backends::{backend_for, Backend};
use sunshine::envelope::WeaveError;
use sunshine::ir::{join, Descriptor, Ir};
use sunshine::manifest::{Claim, EvidenceSpan, Locator, Manifest, Provenance};
use sunshine::stamp::render_stamp;

const EPISODE: &str = "Alpha evidence opens the record. Beta closes it.";
const SCRIPT_OPEN: &str = "id=\"sunshine-manifest\">";

fn claim_with(key: &str, evidence: EvidenceSpan) -> Claim {
    Claim {
        claim_key: key.to_string(),
        status: "active".to_string(),
        text: format!("claim {key}"),
        evidence_span: evidence,
        episode_lineage: vec!["ep-1".to_string()],
        locator: Locator {
            scheme: "text-range".to_string(),
            selector: "local:ep-1".to_string(),
        },
        hedges: vec![],
        provenance: Provenance {
            extractor_version: "extract-1".to_string(),
            adopting_actor: "actor".to_string(),
            adoption_time: "2026-11-18T00:00:00Z".to_string(),
        },
    }
}

fn present(text: &str) -> EvidenceSpan {
    EvidenceSpan::Present {
        episode_id: "ep-1".to_string(),
        text: text.to_string(),
    }
}

fn absent(reason: &str) -> EvidenceSpan {
    EvidenceSpan::Absent {
        reason: reason.to_string(),
    }
}

fn sealed(claims: Vec<Claim>) -> Manifest {
    let mut manifest = Manifest {
        schema_version: "0.1".to_string(),
        claims,
        relations: None,
        digest: String::new(),
    };
    manifest.digest = manifest.computed_digest();
    manifest
}

fn fixture() -> Manifest {
    sealed(vec![
        claim_with("c1", present("Alpha evidence")),
        claim_with("c2", absent("evidence_not_contained")),
    ])
}

fn description() -> Descriptor {
    let document = json!({
        "episodes": [{ "episode_id": "ep-1", "text": EPISODE }],
        "order": [{ "episode_id": "ep-1", "start": 0, "end": EPISODE.chars().count() }],
    });
    Descriptor::parse_str(&document.to_string()).expect("fixture descriptor parses")
}

fn anchored(manifest: &Manifest) -> Ir {
    join(manifest, &description()).expect("fixture joins")
}

fn backend() -> Box<dyn Backend> {
    backend_for("html").expect("html is in the closed format set")
}

fn html(manifest: &Manifest) -> String {
    let backend = backend();
    let ir = anchored(manifest);
    let stamp = render_stamp(manifest, "dsc-1", "0.1", backend.id(), backend.profile_version());
    let bytes = backend.render(&ir, &stamp).expect("html renders");
    String::from_utf8(bytes).expect("html is UTF-8")
}

fn audit(document: &str, manifest: &Manifest) -> Result<DriftReport, WeaveError> {
    backend().audit(document.as_bytes(), manifest)
}

fn script_body(document: &str) -> &str {
    let open = document.find(SCRIPT_OPEN).expect("manifest script block") + SCRIPT_OPEN.len();
    let close = document[open..].find("</script>").expect("script close tag") + open;
    &document[open..close]
}

fn rewrite_manifest<F: FnOnce(&mut Value)>(document: &str, edit: F) -> String {
    let body = script_body(document);
    let mut value: Value = serde_json::from_str(body).expect("embedded manifest is JSON");
    edit(&mut value);
    document.replacen(body, &value.to_string(), 1)
}

fn swap_span_attributes(document: &str) -> String {
    const FROM: &str = "<span class=\"claim\" data-claim-keys=\"";
    let mut out = String::new();
    let mut rest = document;
    while let Some(start) = rest.find(FROM) {
        out.push_str(&rest[..start]);
        let tail = &rest[start + FROM.len()..];
        let close = tail.find("\">").expect("claim span attributes close");
        out.push_str("<span data-claim-keys=\"");
        out.push_str(&tail[..close]);
        out.push_str("\" class=\"claim\">");
        rest = &tail[close + 2..];
    }
    out.push_str(rest);
    out
}

#[test]
fn html_is_self_contained() {
    let manifest = fixture();
    let document = html(&manifest);
    let lowered = document.to_ascii_lowercase();
    for forbidden in ["http://", "https://", "src=", "href=", "<link", "<img", "<iframe", "@import"] {
        assert!(!lowered.contains(forbidden), "html must not reference `{forbidden}`");
    }
    assert!(document.starts_with("<!DOCTYPE html>"));
    assert!(document.contains("<meta name=\"sunshine-stamp\""));
    assert!(document.contains(SCRIPT_OPEN));
}

#[test]
fn html_embedded_manifest_round_trips() {
    let manifest = fixture();
    let document = html(&manifest);
    let parsed = Manifest::parse_str(script_body(&document)).expect("embedded manifest parses strictly");
    assert_eq!(parsed, manifest);
    assert_eq!(parsed.computed_digest(), manifest.computed_digest());
}

#[test]
fn html_audit_is_clean_for_unmodified_artifact() {
    let manifest = fixture();
    let document = html(&manifest);
    let report = audit(&document, &manifest).expect("unmodified artifact parses");
    assert!(report.is_clean(), "drifts: {:?}", report.drifts());

    let presented = swap_span_attributes(&document)
        .replace("<body>\n", "<body>\n<!-- reviewed copy -->\n")
        .replace("</span>", "\n   </span>")
        .replace("</li>", "\n  </li>");
    let report = audit(&presented, &manifest).expect("presentation-only edits still parse");
    assert!(report.is_clean(), "drifts: {:?}", report.drifts());
}

#[test]
fn html_audit_reports_content_drift() {
    let manifest = fixture();
    let document = html(&manifest);

    let edited = document.replace(">Alpha evidence</span>", ">Altered evidence</span>");
    let report = audit(&edited, &manifest).expect("edited visible text still parses");
    let mutated = report.drifts().iter().any(|drift| {
        drift.claim_key == "c1" && drift.field == "evidence" && drift.class == DriftClass::MutatedSpan
    });
    assert!(mutated, "drifts: {:?}", report.drifts());

    let edited = document.replace("\"status\":\"active\"", "\"status\":\"retired\"");
    let report = audit(&edited, &manifest).expect("edited embedded manifest still parses");
    let mutated = report.drifts().iter().any(|drift| {
        drift.field == "status" && drift.class == DriftClass::MutatedSpan
    });
    assert!(mutated, "drifts: {:?}", report.drifts());

    let dropped = rewrite_manifest(&document, |value| {
        let claims = value["claims"].as_array_mut().expect("claims array");
        claims.retain(|claim| claim["claim_key"] != "c2");
    });
    let report = audit(&dropped, &manifest).expect("dropped claim still parses");
    let absent = report.drifts().iter().any(|drift| {
        drift.claim_key == "c2" && drift.class == DriftClass::AbsentClaim
    });
    assert!(absent, "drifts: {:?}", report.drifts());

    let extra = rewrite_manifest(&document, |value| {
        let claims = value["claims"].as_array_mut().expect("claims array");
        let mut added = claims[0].clone();
        added["claim_key"] = Value::String("c9".to_string());
        claims.push(added);
    });
    let report = audit(&extra, &manifest).expect("added claim still parses");
    let added = report.drifts().iter().any(|drift| drift.class == DriftClass::AddedClaim);
    assert!(added, "drifts: {:?}", report.drifts());
}

#[test]
fn html_zero_claim_renders_stamped_no_op() {
    let manifest = sealed(Vec::new());
    let document = html(&manifest);
    assert!(document.contains("<meta name=\"sunshine-stamp\""));
    assert!(document.contains(SCRIPT_OPEN));
    assert!(!document.contains("data-claim-key"));
    let report = audit(&document, &manifest).expect("stamped empty artifact parses");
    assert!(report.drifts().is_empty(), "drifts: {:?}", report.drifts());
}

#[test]
fn html_audit_refuses_unreadable_foreign_and_unknown() {
    let manifest = fixture();
    let document = html(&manifest);

    let garbage = audit("<html><body>no stamp</body></html>", &manifest).expect_err("no stamp refuses");
    assert_eq!(garbage.code, "E_ARTIFACT_UNPARSEABLE");

    let stripped = document.replace("id=\"sunshine-manifest\"", "id=\"other-block\"");
    let missing = audit(&stripped, &manifest).expect_err("missing embedded manifest refuses");
    assert_eq!(missing.code, "E_ARTIFACT_UNPARSEABLE");

    let other = sealed(vec![claim_with("c1", absent("held by another manifest"))]);
    let foreign = audit(&document, &other).expect_err("foreign manifest refuses");
    assert_eq!(foreign.code, "E_FOREIGN_MANIFEST");

    let unknown = document.replace("html/1", "html/9");
    let refused = audit(&unknown, &manifest).expect_err("unknown profile refuses");
    assert_eq!(refused.code, "E_PROFILE_UNSUPPORTED");
}