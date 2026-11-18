//! Integration tests for the public CLI execution surface (`sunshine::cli`).
//!
//! Every case here is the binary's contract exercised through the library:
//! the same entry points `main` dispatches to, with the same envelopes,
//! refusal codes, remediation text, and exit mapping.

use std::path::{Path, PathBuf};

use sunshine::cli::{audit, render};
use sunshine::manifest::{Claim, EvidenceSpan, Locator, Manifest, Provenance};

#[test]
fn unknown_format_is_refused_with_remediation() {
    let err = render(
        Path::new("/nonexistent"),
        Path::new("/nonexistent"),
        "rst",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("rst is not in the closed format set");
    assert_eq!(err.code, "E_FORMAT");
    assert!(
        err.remediation.contains("pdf"),
        "remediation names the closed set"
    );
}

#[test]
fn missing_manifest_refused_before_format_work() {
    let err = render(
        Path::new("/nonexistent"),
        Path::new("/nonexistent"),
        "md",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("missing manifest must refuse");
    assert_eq!(err.code, "E_MANIFEST_MISSING");
}

fn sealed_manifest() -> Manifest {
    let mut manifest = Manifest {
        schema_version: "0.1".to_string(),
        claims: vec![Claim {
            claim_key: "a".to_string(),
            status: "active".to_string(),
            text: "claim text".to_string(),
            evidence_span: EvidenceSpan::Present {
                episode_id: "ep-1".to_string(),
                text: "evidence".to_string(),
            },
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
        }],
        relations: None,
        digest: String::new(),
    };
    manifest.digest = manifest.computed_digest();
    manifest
}

fn temp_manifest(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sunshine-{}-{name}.json", std::process::id()));
    std::fs::write(&path, body).expect("temp manifest writes");
    path
}

#[test]
fn render_refuses_a_missing_descriptor_before_backend_work() {
    let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
    let path = temp_manifest("valid", &body);
    let err = render(
        &path,
        Path::new("/nonexistent"),
        "md",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("a missing descriptor refuses");
    assert_eq!(err.code, "E_DESCRIPTOR_MISSING");
    std::fs::remove_file(&path).expect("temp manifest removed");
}

#[test]
fn render_refuses_a_tampered_manifest() {
    let mut manifest = sealed_manifest();
    manifest.claims[0].text = "tampered".to_string();
    let body = serde_json::to_string(&manifest).expect("manifest serializes");
    let path = temp_manifest("tampered", &body);
    let err = render(
        &path,
        Path::new("/nonexistent"),
        "md",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("a stale digest refuses before any backend work");
    assert_eq!(err.code, "E_DIGEST_MISMATCH");
    std::fs::remove_file(&path).expect("temp manifest removed");
}

#[test]
fn render_refuses_an_unknown_field() {
    let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
    let with_extra = format!("{{\"extra\":true,{}", &body[1..]);
    let path = temp_manifest("unknown-field", &with_extra);
    let err = render(
        &path,
        Path::new("/nonexistent"),
        "md",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("unknown fields refuse at the seam");
    assert_eq!(err.code, "E_MANIFEST_STRICT");
    assert!(err.message.contains("extra"), "{}", err.message);
    std::fs::remove_file(&path).expect("temp manifest removed");
}

#[test]
fn render_refuses_an_unreadable_manifest() {
    let directory = std::env::temp_dir();
    let err = render(
        &directory,
        Path::new("/nonexistent"),
        "md",
        Path::new("/tmp/out"),
        false,
    )
    .expect_err("a directory is not a readable manifest");
    assert_eq!(err.code, "E_MANIFEST_UNREADABLE");
}

fn temp_path(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sunshine-{}-{name}", std::process::id()));
    std::fs::write(&path, body).expect("temp file writes");
    path
}

#[test]
fn render_then_audit_round_trips_for_md() {
    let manifest_body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
    let manifest = temp_manifest("e2e-manifest", &manifest_body);
    let descriptor = temp_path(
        "e2e-descriptor.json",
        r#"{"episodes":[{"episode_id":"ep-1","text":"evidence here"}],"order":[{"episode_id":"ep-1","start":0,"end":8}]}"#,
    );
    let out = std::env::temp_dir().join(format!("sunshine-{}-e2e.md", std::process::id()));
    let rendered = render(&manifest, &descriptor, "md", &out, true).expect("render succeeds");
    assert!(rendered.ok, "render answers ok: {:?}", rendered.data);
    let artifact = std::fs::read_to_string(&out).expect("artifact exists");
    assert!(
        artifact.contains("claim text"),
        "claim text reaches the artifact"
    );

    let audited = audit(&out, &manifest).expect("audit runs");
    assert!(
        audited.ok,
        "unmodified artifact audits clean: {:?}",
        audited.data
    );

    std::fs::remove_file(&manifest).expect("manifest removed");
    std::fs::remove_file(&descriptor).expect("descriptor removed");
    std::fs::remove_file(&out).expect("artifact removed");
}

#[test]
fn render_refuses_existing_out_without_force() {
    let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
    let manifest = temp_manifest("out-exists-manifest", &body);
    let out = temp_manifest("out-exists-target", "stale");
    let err = render(&manifest, Path::new("/nonexistent"), "md", &out, false)
        .expect_err("an existing output refuses without --force");
    assert_eq!(err.code, "E_OUT_EXISTS");
    assert!(err.message.contains("out-exists-target"), "{}", err.message);
    assert_eq!(
        std::fs::read_to_string(&out).expect("output readable"),
        "stale",
        "the existing artifact is untouched"
    );
    std::fs::remove_file(&manifest).expect("manifest removed");
    std::fs::remove_file(&out).expect("output removed");
}

#[test]
fn render_with_force_proceeds_past_the_existing_output() {
    let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
    let manifest = temp_manifest("force-manifest", &body);
    let out = temp_manifest("force-target", "stale");
    let err = render(&manifest, Path::new("/nonexistent"), "md", &out, true)
        .expect_err("the descriptor is still missing");
    assert_eq!(err.code, "E_DESCRIPTOR_MISSING");
    std::fs::remove_file(&manifest).expect("manifest removed");
    std::fs::remove_file(&out).expect("output removed");
}