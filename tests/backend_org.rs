//! Org backend contract tests: profile grammar, drawers, and audit pairing.
//!
//! Purpose: bind `p_org_subset` (`specs/render-backends.md`) and the paired
//! round-trip obligations of `specs/audit-contract.md` for the org profile.
//!
//! Responsibilities: prove emission stays inside the strict org grammar (no
//! babel, tables, export blocks, or file links), the per-claim drawer carries
//! the full audited field set plus its frame, an unmodified artifact audits
//! clean while presentation-only edits canonicalize away, content edits drift
//! by named class, a zero-claim manifest renders a stamped no-op, and the
//! identity/profile/unparseable refusals fire before comparison.
//!
//! Rationale: the backend consumes the IR alone (`ai_single_ir`) and its
//! parser is the only way an org artifact is verified, so the tests drive the
//! public `Backend` surface end to end from a joined IR rather than poking at
//! private helpers.

use serde_json::{json, Value};
use sunshine::audit::{DriftClass, DriftReport};
use sunshine::backends::org::OrgBackend;
use sunshine::backends::Backend;
use sunshine::ir::{join, Descriptor, Ir};
use sunshine::manifest::Manifest;
use sunshine::stamp::{render_stamp, RenderStamp};

const EPISODE: &str = "alpha evidence and beta evidence";

fn claim_doc(key: &str, text: &str, span: &str) -> Value {
    json!({
        "claim_key": key,
        "status": "active",
        "text": text,
        "evidence_span": { "state": "present", "episode_id": "ep-1", "text": span },
        "episode_lineage": ["ep-1"],
        "locator": { "scheme": "text-range", "selector": "local:ep-1" },
        "hedges": ["hedged"],
        "provenance": {
            "extractor_version": "extract-1",
            "adopting_actor": "actor",
            "adoption_time": "2026-11-18T00:00:00Z"
        }
    })
}

fn absent_claim_doc(key: &str) -> Value {
    json!({
        "claim_key": key,
        "status": "proposed",
        "text": format!("claim {key} text"),
        "evidence_span": { "state": "absent", "reason": "span failed containment" },
        "episode_lineage": ["ep-1"],
        "locator": { "scheme": "text-range", "selector": "local:ep-1" },
        "hedges": [],
        "provenance": {
            "extractor_version": "extract-1",
            "adopting_actor": "actor",
            "adoption_time": "2026-11-18T00:00:00Z"
        }
    })
}

fn manifest_of(claims: &[Value]) -> Manifest {
    let document = json!({ "schema_version": "0.1", "claims": claims, "digest": "" });
    Manifest::parse_str(&document.to_string()).expect("test manifest parses")
}

fn descriptor() -> Descriptor {
    let width = EPISODE.chars().count();
    let document = json!({
        "episodes": [{ "episode_id": "ep-1", "text": EPISODE }],
        "order": [{ "episode_id": "ep-1", "start": 0, "end": width }],
    });
    Descriptor::parse_str(&document.to_string()).expect("test descriptor parses")
}

fn fixture() -> (Ir, RenderStamp, Manifest) {
    let manifest = manifest_of(&[
        claim_doc("a", "claim a text", "alpha evidence"),
        claim_doc("b", "claim b text", "beta evidence"),
        absent_claim_doc("c"),
    ]);
    let ir = join(&manifest, &descriptor()).expect("the fixture joins");
    let stamp = render_stamp(&manifest, "dsc-test", "v1", "org", "org/1");
    (ir, stamp, manifest)
}

fn render(ir: &Ir, stamp: &RenderStamp) -> String {
    let bytes = OrgBackend.render(ir, stamp).expect("render succeeds");
    String::from_utf8(bytes).expect("artifact is UTF-8")
}

fn audit(artifact: &str, manifest: &Manifest) -> DriftReport {
    OrgBackend
        .audit(artifact.as_bytes(), manifest)
        .expect("audit parses the artifact")
}

fn forbidden_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with('|')
        || ["#+BEGIN_", "#+ATTR_", "#+HTML:"]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
}

fn forbidden(artifact: &str) -> Vec<&str> {
    artifact.lines().filter(|line| forbidden_line(line)).collect()
}

fn drawer_for(artifact: &str, key: &str) -> String {
    let marker = format!("\n* Claim {key}\n:PROPERTIES:\n");
    let start = artifact.find(&marker).expect("the claim heading exists") + marker.len();
    let end = start + artifact[start..].find(":END:").expect("the drawer closes");
    artifact[start..end].to_string()
}

fn has_drift(report: &DriftReport, class: DriftClass, key: &str, field: &str) -> bool {
    report
        .drifts()
        .iter()
        .any(|drift| drift.class == class && drift.claim_key == key && drift.field == field)
}

/// Remove one claim's heading, drawer, and inline link from an artifact.
fn drop_claim(artifact: &str, key: &str) -> String {
    let without_block = without_claim_block(artifact, key);
    without_links(&without_block, key)
}

/// Cut the `\n* Claim <key>` block through its closing `:END:` newline.
fn without_claim_block(artifact: &str, key: &str) -> String {
    let heading = format!("\n* Claim {key}\n");
    let Some(start) = artifact.find(&heading) else {
        return artifact.to_string();
    };
    let rest = &artifact[start + heading.len()..];
    let end = rest.find(":END:\n").map_or(rest.len(), |at| at + ":END:\n".len());
    format!("{}{}", &artifact[..start], &rest[end..])
}

/// Drop every inline link binding this claim key.
fn without_links(artifact: &str, key: &str) -> String {
    artifact.replace(&format!("[[claim:{key}]]"), "")
}

#[test]
fn org_emission_stays_inside_profile() {
    let (ir, stamp, _) = fixture();
    let artifact = render(&ir, &stamp);
    assert!(
        forbidden(&artifact).is_empty(),
        "forbidden constructs: {:?}",
        forbidden(&artifact)
    );
    assert!(artifact.contains("#+SUNSHINE_STAMP: "), "the stamp keyword is present");
    assert!(artifact.contains(":PROPERTIES:"), "claim drawers are present");
    assert!(!artifact.contains("[[file:"), "the profile emits no file links");
}

#[test]
fn org_property_drawer_carries_claim_fields() {
    let (ir, stamp, _) = fixture();
    let artifact = render(&ir, &stamp);
    let drawer = drawer_for(&artifact, "a");
    assert!(drawer.contains(":FRAME: 0-14"), "frame is the IR char range: {drawer}");
    assert!(drawer.contains(":STATUS: active"));
    assert!(drawer.contains(":TEXT: claim a text"));
    assert!(drawer.contains(":EVIDENCE: present|ep-1|alpha evidence"));
    assert!(drawer.contains(":LINEAGE: ep-1"));
    assert!(drawer.contains(":LOCATOR_SCHEME: text-range"));
    assert!(drawer.contains(":LOCATOR: local:ep-1"));
    assert!(drawer.contains(":HEDGES: hedged"));
    assert!(drawer.contains(":PROVENANCE: extract-1|actor|2026-11-18T00:00:00Z"));
    assert!(
        artifact.contains("[[claim:c]] reason=absent_marker detail=span failed containment"),
        "unanchored claims ride the claims annex"
    );
}

#[test]
fn org_audit_is_clean_for_unmodified_artifact() {
    let (ir, stamp, manifest) = fixture();
    let artifact = render(&ir, &stamp);
    assert!(
        audit(&artifact, &manifest).is_clean(),
        "an unmodified artifact audits clean"
    );
    let presentation = artifact
        .replace(
            ":STATUS: active\n:TEXT: claim a text",
            ":TEXT: claim a text\n  :STATUS: active  ",
        )
        .replace("[[claim:a]]", "[[claim: a ]]");
    assert!(
        audit(&presentation, &manifest).is_clean(),
        "property order, whitespace, and link spelling are presentation only"
    );
}

#[test]
fn org_audit_reports_named_drift() {
    let (ir, stamp, manifest) = fixture();
    let artifact = render(&ir, &stamp);
    let mutated = artifact.replace(":TEXT: claim a text", ":TEXT: edited text");
    let added = format!("{artifact}\n[[claim:ghost]]\n");
    let removed = drop_claim(&artifact, "b");
    assert!(has_drift(
        &audit(&mutated, &manifest),
        DriftClass::MutatedSpan,
        "a",
        "text"
    ));
    assert!(has_drift(
        &audit(&added, &manifest),
        DriftClass::AddedClaim,
        "ghost",
        "claim"
    ));
    assert!(has_drift(
        &audit(&removed, &manifest),
        DriftClass::AbsentClaim,
        "b",
        "claim"
    ));
}

#[test]
fn org_zero_claim_renders_stamped_no_op() {
    let manifest = manifest_of(&[]);
    let ir = join(&manifest, &descriptor()).expect("an empty manifest still joins");
    let stamp = render_stamp(&manifest, "dsc-test", "v1", "org", "org/1");
    let artifact = render(&ir, &stamp);
    assert!(artifact.contains("#+SUNSHINE_STAMP: "), "the no-op is stamped");
    assert!(artifact.contains("* Claims"), "the empty claims section is present");
    assert!(!artifact.contains(":PROPERTIES:"), "no claim drawer is emitted");
    assert!(!artifact.contains("[[claim:"), "no claim link is emitted");
    assert!(audit(&artifact, &manifest).is_clean(), "the no-op audits clean");
}

#[test]
fn org_audit_refuses_foreign_manifest_and_profile() {
    let (ir, stamp, manifest) = fixture();
    let artifact = render(&ir, &stamp);
    let foreign = manifest_of(&[claim_doc("a", "claim a text", "alpha evidence")]);
    let foreign_err = OrgBackend
        .audit(artifact.as_bytes(), &foreign)
        .expect_err("a foreign manifest is refused");
    assert_eq!(foreign_err.code, "E_FOREIGN_MANIFEST");
    let wrong_profile = artifact.replace(
        "\"profile_version\":\"org/1\"",
        "\"profile_version\":\"org/9\"",
    );
    let profile_err = OrgBackend
        .audit(wrong_profile.as_bytes(), &manifest)
        .expect_err("an unpublished profile is refused");
    assert_eq!(profile_err.code, "E_PROFILE_UNSUPPORTED");
    let garbage = OrgBackend
        .audit(b"not an org artifact", &manifest)
        .expect_err("garbage is unparseable");
    assert_eq!(garbage.code, "E_ARTIFACT_UNPARSEABLE");
}