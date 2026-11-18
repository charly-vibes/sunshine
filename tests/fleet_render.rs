//! Render-dependent fleet-boundary contract tests.
//!
//! Purpose: bind `p_readonly_view`, `p_no_persistence`, and
//! `p_deletion_test` (`specs/fleet-boundaries.md`) through real render
//! invocations against the md backend.
//!
//! Responsibilities: prove inputs are never mutated, that sunshine keeps no
//! durable state between invocations, and that the capability surface dies
//! with the tool.
//!
//! Rationale: hashes and directory listings are the evidence — no test reads
//! `specs/` text; the deletion test enumerates the binary's own help surface.

use sunshine::cli::{audit, render};
use sunshine::envelope::WeaveError;
use sunshine::manifest::Manifest;

fn sealed_manifest_body() -> String {
    use sunshine::manifest::{Claim, EvidenceSpan, Locator, Manifest, Provenance};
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
    serde_json::to_string(&manifest).expect("manifest serializes")
}

fn descriptor_body() -> &'static str {
    r#"{"episodes":[{"episode_id":"ep-1","text":"evidence here"}],"order":[{"episode_id":"ep-1","start":0,"end":8}]}"#
}

/// One fresh work directory with the sealed manifest and descriptor.
struct WorkDir {
    root: std::path::PathBuf,
    manifest: std::path::PathBuf,
    descriptor: std::path::PathBuf,
}

impl WorkDir {
    fn fresh(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sunshine-evg-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&root).expect("work dir created");
        let manifest = root.join("manifest.json");
        std::fs::write(&manifest, sealed_manifest_body()).expect("manifest written");
        let descriptor = root.join("descriptor.json");
        std::fs::write(&descriptor, descriptor_body()).expect("descriptor written");
        Self { root, manifest, descriptor }
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.root)
            .expect("work dir readable")
            .map(|entry| entry.expect("entry readable").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn digest_of(path: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(std::fs::read(path).expect("file readable"));
    sunshine::manifest::hex_digest(&hasher.finalize())
}

fn render_to(work: &WorkDir, name: &str) -> Result<sunshine::envelope::Envelope, WeaveError> {
    let out = work.root.join(name);
    render(&work.manifest, &work.descriptor, "md", &out, true)
}

#[test]
fn fleet_readonly_view_renders_without_touching_inputs() {
    let work = WorkDir::fresh("readonly");
    let before = (digest_of(&work.manifest), digest_of(&work.descriptor));
    let rendered = render_to(&work, "artifact.md").expect("render succeeds");
    assert!(rendered.ok, "render answers ok: {:?}", rendered.data);
    let after = (digest_of(&work.manifest), digest_of(&work.descriptor));
    assert_eq!(before, after, "input hashes unchanged after render");
    assert_eq!(
        work.entries(),
        vec![
            "artifact.md",
            "descriptor.json",
            "manifest.json",
        ],
        "render writes the artifact and nothing else — no store path"
    );
}

#[test]
fn fleet_no_persistence_outputs_are_rebuildable() {
    let work = WorkDir::fresh("persistence");
    let first = render_to(&work, "first.md").expect("first render succeeds");
    let second = render_to(&work, "second.md").expect("second render succeeds");
    assert_eq!(
        first.data["manifest_digest"], second.data["manifest_digest"],
        "renders answer identically"
    );
    let first_bytes = std::fs::read(work.root.join("first.md")).expect("first artifact");
    let second_bytes = std::fs::read(work.root.join("second.md")).expect("second artifact");
    assert_eq!(first_bytes, second_bytes, "outputs are byte-identical");
    // No state directory was created next to the artifact.
    assert_eq!(work.entries().len(), 4, "manifest, descriptor, two outputs; got {:?}", work.entries());
    // Deleting a previous output never changes a later one.
    std::fs::remove_file(work.root.join("first.md")).expect("first deleted");
    let rebuilt = render_to(&work, "first.md").expect("re-render after deletion");
    assert!(rebuilt.ok);
    let rebuilt_bytes = std::fs::read(work.root.join("first.md")).expect("rebuilt artifact");
    assert_eq!(rebuilt_bytes, second_bytes, "rebuild is byte-identical");
}

#[test]
fn fleet_deletion_test_capability_surface_dies_with_the_tool() {
    // The capability surface is enumerated from the binary's own help: any
    // capability listed here is exercised end-to-end by this suite (render)
    // or the CLI tests (audit), so each one dies with the binary.
    let exe = env!("CARGO_BIN_EXE_sunshine");
    let help = std::process::Command::new(exe)
        .arg("--help")
        .output()
        .expect("help invocation succeeds");
    let text = String::from_utf8(help.stdout).expect("help is utf-8");
    assert!(text.contains("render"), "render is a published capability");
    assert!(text.contains("audit"), "audit is a published capability");
    assert!(
        !text.contains("adopt") && !text.contains("extract"),
        "no claim-extraction or adoption capability is published"
    );
}

#[test]
fn fleet_render_then_audit_round_trip_is_clean() {
    let work = WorkDir::fresh("roundtrip");
    render_to(&work, "artifact.md").expect("render succeeds");
    let audited = audit(&work.root.join("artifact.md"), &work.manifest).expect("audit runs");
    assert!(audited.ok, "unmodified artifact audits clean: {:?}", audited.data);
}
