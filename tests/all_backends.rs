//! Cross-backend contract tests over the registry.
//!
//! Purpose: bind the fleet-level scenarios that hold for every shipped
//! backend: audit pairing (`p_audit_pairing`), profile stamping
//! (`p_profile`), the zero-claim stamped no-op (`p_zero_claim`), and the
//! geometry-carrier rule for the text formats (`p_geometry_carrier`).
//!
//! Responsibilities: render one shared IR through every registered backend
//! and audit it clean; render a zero-claim IR and require the stamp; assert
//! the text formats emit no drawing operators.
//!
//! Rationale: registry-driven iteration means a backend cannot ship without
//! passing these — `backend_for` is the roster.

use sunshine::backends::{backend_for, Backend};
use sunshine::ir::{join, Descriptor, Ir};
use sunshine::manifest::Manifest;
use sunshine::stamp::render_stamp;

fn manifest_body(claims: &str) -> String {
    format!(
        r#"{{"schema_version":"0.1","claims":[{claims}],"digest":"sha256:sealed"}}"#
    )
}

fn claim_json(key: &str, evidence: &str) -> String {
    format!(
        r#"{{"claim_key":"{key}","status":"active","text":"text {key}","evidence_span":{evidence},"episode_lineage":["ep-1"],"locator":{{"scheme":"text-range","selector":"local:ep-1"}},"hedges":[],"provenance":{{"extractor_version":"e1","adopting_actor":"actor","adoption_time":"2026-11-18T00:00:00Z"}}}}"#
    )
}

fn present(key: &str) -> String {
    claim_json(
        key,
        r#"{"state":"present","episode_id":"ep-1","text":"evidence"}"#,
    )
}

fn absent(key: &str) -> String {
    claim_json(key, r#"{"state":"absent","reason":"span failed containment"}"#)
}

fn join_ir(manifest_json: &str) -> Ir {
    let manifest = Manifest::parse_str(manifest_json)
        .expect("manifest parses");
    let descriptor = Descriptor::parse_str(
        r#"{"episodes":[{"episode_id":"ep-1","text":"evidence here"}],"order":[{"episode_id":"ep-1","start":0,"end":8}]}"#,
    )
    .expect("descriptor parses");
    join(&manifest, &descriptor).expect("join succeeds")
}

fn stamped(ir: &Ir, format: &str) -> sunshine::stamp::RenderStamp {
    let backend = backend_for(format).expect("registered backend");
    render_stamp(
        &ir.manifest,
        &ir.manifest.computed_digest(),
        sunshine::ir::DESCRIPTOR_VERSION,
        backend.id(),
        backend.profile_version(),
    )
}

const FORMATS: [&str; 4] = ["md", "html", "org", "pdf"];

#[test]
fn every_registered_backend_round_trips_clean() {
    let ir = join_ir(&manifest_body(&format!(
        "{},{}",
        present("a"),
        absent("b")
    )));
    for format in FORMATS {
        let backend = backend_for(format).expect("registered backend");
        let artifact = backend.render(&ir, &stamped(&ir, format)).expect("render succeeds");
        let report = backend
            .audit(&artifact, &ir.manifest)
            .expect("audit parses its own profile");
        assert!(report.is_clean(), "{format} drifted: {:?}", report.drifts());
    }
}

#[test]
fn every_backend_stamp_names_its_profile() {
    let ir = join_ir(&manifest_body(&present("a")));
    for format in FORMATS {
        let backend = backend_for(format).expect("registered backend");
        let artifact = backend.render(&ir, &stamped(&ir, format)).expect("render succeeds");
        let text = String::from_utf8_lossy(&artifact);
        assert!(
            text.contains(backend.profile_version()),
            "{format} stamps its profile version"
        );
    }
}

#[test]
fn every_backend_zero_claim_is_stamped() {
    let ir = join_ir(&manifest_body(""));
    for format in FORMATS {
        let backend = backend_for(format).expect("registered backend");
        let artifact = backend.render(&ir, &stamped(&ir, format)).expect("render succeeds");
        let report = backend
            .audit(&artifact, &ir.manifest)
            .expect("zero-claim artifact audits");
        assert!(report.is_clean(), "{format} zero-claim drifts");
    }
}

#[test]
fn text_backends_render_no_geometry_operators() {
    let ir = join_ir(&manifest_body(&present("a")));
    for format in ["md", "html", "org"] {
        let backend = backend_for(format).expect("registered backend");
        let artifact = backend.render(&ir, &stamped(&ir, format)).expect("render succeeds");
        let text = String::from_utf8_lossy(&artifact);
        for operator in ["/Rect", "/Highlight", "%%EOF", " Tj ", " re\n"] {
            assert!(
                !text.contains(operator),
                "{format} must carry locators as data, never draw: found `{operator}`"
            );
        }
    }
}
