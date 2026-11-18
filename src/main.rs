//! sunshine — compile claim anchor manifests into tagged, auditable documents.
//!
//! The render layer of the charly-vibes fleet: sunset owns geometry (DSC
//! descriptors), bajan owns claims (the claim graph), sunshine owns only
//! the transformation of claim anchors into rendered artifacts — see
//! `specs/fleet-boundaries.md`.

use clap::{Parser, Subcommand};
use sunshine::envelope::{ok_envelope, Envelope, EnvelopeKind, WeaveError};
use sunshine::manifest::Manifest;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "sunshine",
    about = "Compile claim anchor manifests into tagged, auditable documents",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a manifest + DSC descriptor into a tagged document
    Render {
        /// Claim anchor manifest (JSON) exported from bajan
        #[arg(long)]
        manifest: std::path::PathBuf,
        /// DSC descriptor (JSON) describing document structure
        #[arg(long)]
        dsc: std::path::PathBuf,
        /// Output format (closed set in v1: pdf, md, org, html)
        #[arg(long)]
        format: String,
        /// Output path
        #[arg(long)]
        out: std::path::PathBuf,
        /// Replace an existing output path (render refuses otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Re-parse a rendered artifact and diff it against its manifest
    Audit {
        /// The rendered artifact to audit
        artifact: std::path::PathBuf,
        /// The manifest the artifact must round-trip to
        #[arg(long)]
        against: std::path::PathBuf,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Render {
            manifest,
            dsc,
            format,
            out,
            force,
        } => render(&manifest, &dsc, &format, &out, force),
        Command::Audit { artifact, against } => audit(&artifact, &against),
    };
    report(result)
}

/// Print the outcome as an envelope — refusals print their error envelope —
/// and map it to the process exit code: anything not `ok` exits nonzero.
fn report(result: Result<Envelope, WeaveError>) -> ExitCode {
    let (envelope, code) = match result {
        Ok(env) if env.ok => (env, ExitCode::SUCCESS),
        Ok(env) => (env, ExitCode::FAILURE),
        Err(err) => (err.to_envelope(), ExitCode::FAILURE),
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&envelope).expect("envelope serializes")
    );
    code
}

/// `specs/render-contract.md` (`rc_purity`): render is a pure function of
/// (manifest, descriptor, source). v1 wires the contract surface; the
/// backends land spec-first (roadmap in `.beads/issues.jsonl`).
fn render(
    manifest: &std::path::Path,
    _dsc: &std::path::Path,
    format: &str,
    out: &std::path::Path,
    force: bool,
) -> Result<Envelope, WeaveError> {
    // rc_closed_formats: the format set is closed and enumerated.
    check_format(format)?;
    // rc_input_present: refuse missing inputs loudly, before any work.
    if !manifest.exists() {
        return Err(WeaveError::new(
            "E_MANIFEST_MISSING",
            format!("manifest not found: {}", manifest.display()),
            "pass --manifest with a bajan-exported claim anchor manifest",
        ));
    }
    read_manifest(manifest)?;
    // rc_out_exists: never replace a human-edited artifact without consent.
    if out.exists() && !force {
        return Err(WeaveError::new(
            "E_OUT_EXISTS",
            format!("output path already exists: {}", out.display()),
            "pass --force to replace it, or choose a new --out path",
        ));
    }
    Err(WeaveError::new(
        "E_UNIMPLEMENTED",
        "backend not yet implemented (v0.1 wires the contract surface)",
        "track roadmap issues in .beads/issues.jsonl; start with the anchor.manifest spec",
    ))
}

/// `rc_closed_formats`: v1 renders only this closed, enumerated format set;
/// anything else refuses naming the whole set.
fn check_format(format: &str) -> Result<(), WeaveError> {
    const FORMATS: [&str; 4] = ["pdf", "md", "org", "html"];
    if FORMATS.contains(&format) {
        return Ok(());
    }
    Err(WeaveError::new(
        "E_FORMAT",
        format!("unknown format: {format}"),
        format!("use one of: {}", FORMATS.join(", ")),
    ))
}

/// Read and seal the manifest before any backend work.
///
/// Responsibilities: surface an unreadable file distinctly, then enforce
/// strict parsing (`am_strict_parse`) and the digest (`am_digest`), so an
/// invalid or tampered manifest never reaches a renderer.
fn read_manifest(manifest: &std::path::Path) -> Result<Manifest, WeaveError> {
    let raw = std::fs::read_to_string(manifest).map_err(|err| {
        WeaveError::new(
            "E_MANIFEST_UNREADABLE",
            format!("cannot read manifest {}: {err}", manifest.display()),
            "pass a readable bajan-exported claim anchor manifest",
        )
    })?;
    let parsed = Manifest::parse_str(&raw)?;
    parsed.verify_digest()?;
    Ok(parsed)
}

/// `specs/audit-contract.md` (`ac_roundtrip`): audit(render(m)) == m under
/// published canonicalization. v0.1 refuses artifacts it has no parser for.
fn audit(
    _artifact: &std::path::Path,
    against: &std::path::Path,
) -> Result<Envelope, WeaveError> {
    if !against.exists() {
        return Err(WeaveError::new(
            "E_MANIFEST_MISSING",
            format!("manifest not found: {}", against.display()),
            "pass --against with the manifest the artifact was rendered from",
        ));
    }
    Err(WeaveError::new(
        "E_UNIMPLEMENTED",
        "audit parser not yet implemented (v0.1 wires the contract surface)",
        "track roadmap issues in .beads/issues.jsonl; every backend ships with its audit parser or does not ship",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_format_is_refused_with_remediation() {
        let err = render(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "rst",
            std::path::Path::new("/tmp/out"),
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
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "md",
            std::path::Path::new("/tmp/out"),
            false,
        )
        .expect_err("missing manifest must refuse");
        assert_eq!(err.code, "E_MANIFEST_MISSING");
    }

    fn sealed_manifest() -> sunshine::manifest::Manifest {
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
        manifest
    }

    fn temp_manifest(name: &str, body: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("sunshine-{}-{name}.json", std::process::id()));
        std::fs::write(&path, body).expect("temp manifest writes");
        path
    }

    #[test]
    fn render_parses_a_valid_manifest_then_reports_unimplemented() {
        let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
        let path = temp_manifest("valid", &body);
        let err = render(
            &path,
            std::path::Path::new("/nonexistent"),
            "md",
            std::path::Path::new("/tmp/out"),
            false,
        )
        .expect_err("backends are still unimplemented");
        assert_eq!(err.code, "E_UNIMPLEMENTED");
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
            std::path::Path::new("/nonexistent"),
            "md",
            std::path::Path::new("/tmp/out"),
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
            std::path::Path::new("/nonexistent"),
            "md",
            std::path::Path::new("/tmp/out"),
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
            std::path::Path::new("/nonexistent"),
            "md",
            std::path::Path::new("/tmp/out"),
            false,
        )
        .expect_err("a directory is not a readable manifest");
        assert_eq!(err.code, "E_MANIFEST_UNREADABLE");
    }

    #[test]
    fn render_refuses_existing_out_without_force() {
        let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
        let manifest = temp_manifest("out-exists-manifest", &body);
        let out = temp_manifest("out-exists-target", "stale");
        let err = render(
            &manifest,
            std::path::Path::new("/nonexistent"),
            "md",
            &out,
            false,
        )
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
    fn render_with_force_reaches_the_backend_stub() {
        let body = serde_json::to_string(&sealed_manifest()).expect("manifest serializes");
        let manifest = temp_manifest("force-manifest", &body);
        let out = temp_manifest("force-target", "stale");
        let err = render(
            &manifest,
            std::path::Path::new("/nonexistent"),
            "md",
            &out,
            true,
        )
        .expect_err("no backend exists yet");
        assert_eq!(err.code, "E_UNIMPLEMENTED");
        std::fs::remove_file(&manifest).expect("manifest removed");
        std::fs::remove_file(&out).expect("output removed");
    }
}
