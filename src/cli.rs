//! Executable CLI surface — the render and audit commands behind the binary.
//!
//! Purpose: keep the binary a thin argument parser while exposing the
//! command bodies to integration tests through the library.
//!
//! Responsibilities: dispatch-level checks (closed format set, input
//! presence), manifest/descriptor sealing, backend rendering, the audit
//! round-trip, and the envelope/exit-code mapping.
//!
//! Rationale: `specs/render-contract.md` and `specs/audit-contract.md`
//! describe behaviour, not process layout; integration tests exercise the
//! same entry points the binary calls.

use crate::audit::{unparseable, DriftReport};
use crate::backends::{backend_for, Backend};
use crate::envelope::{
    ok_envelope, Envelope, EnvelopeKind, WeaveError, CLI_VERSION, ENVELOPE_VERSION,
};
use crate::ir::{self, Descriptor};
use crate::manifest::Manifest;
use crate::stamp::{atomic_write, render_stamp, RenderStamp};
use std::path::Path;
use std::process::ExitCode;

/// Remediation for a render invocation whose manifest path is absent.
const MANIFEST_REMEDIATION: &str =
    "pass --manifest with a bajan-exported claim anchor manifest";

/// Remediation for an audit invocation whose manifest path is absent.
const AGAINST_REMEDIATION: &str =
    "pass --against with the manifest the artifact was rendered from";

/// Print the outcome as an envelope — refusals print their error envelope —
/// and map it to the process exit code: anything not `ok` exits nonzero.
pub fn report(result: Result<Envelope, WeaveError>) -> ExitCode {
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
/// (manifest, descriptor, source), dispatched through the closed format set.
pub fn render(
    manifest: &Path,
    dsc: &Path,
    format: &str,
    out: &Path,
    force: bool,
) -> Result<Envelope, WeaveError> {
    // rc_closed_formats: the format set is closed and enumerated.
    check_format(format)?;
    // rc_input_present: refuse missing inputs loudly, before any work.
    let parsed = require_manifest(manifest, MANIFEST_REMEDIATION)?;
    // rc_out_exists: never replace a human-edited artifact without consent.
    require_fresh_output(out, force)?;
    let descriptor = read_descriptor(dsc)?;
    let ir = ir::join(&parsed, &descriptor)?;
    let backend = backend_for(format).ok_or_else(|| unknown_backend(format))?;
    let stamp = stamp_for(&parsed, &descriptor, backend.as_ref());
    let bytes = backend.render(&ir, &stamp)?;
    // rc_atomic_write: whole artifact or nothing.
    atomic_write(out, &bytes)?;
    Ok(render_envelope(
        &parsed,
        &descriptor,
        format,
        out,
        backend.as_ref(),
    ))
}

/// `ai_descriptor_required`: rendering from a manifest alone is impossible.
pub fn read_descriptor(dsc: &Path) -> Result<Descriptor, WeaveError> {
    let raw = std::fs::read_to_string(dsc).map_err(|err| descriptor_missing(dsc, &err))?;
    Descriptor::parse_named(&raw, &dsc.display().to_string())
}

/// `rc_closed_formats`: v1 renders only this closed, enumerated format set;
/// anything else refuses naming the whole set.
pub fn check_format(format: &str) -> Result<(), WeaveError> {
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
pub fn read_manifest(manifest: &Path) -> Result<Manifest, WeaveError> {
    let raw = std::fs::read_to_string(manifest)
        .map_err(|err| unreadable_manifest(manifest, &err))?;
    let parsed = Manifest::parse_str(&raw)?;
    parsed.verify_digest()?;
    Ok(parsed)
}

/// `specs/audit-contract.md` (`ac_roundtrip`): audit(render(m)) == m under
/// published canonicalization. The artifact names its own profile, so the
/// auditor asks each registered backend in turn and reports the first parse.
pub fn audit(artifact: &Path, against: &Path) -> Result<Envelope, WeaveError> {
    let manifest = require_manifest(against, AGAINST_REMEDIATION)?;
    let bytes = read_artifact(artifact)?;
    audit_bytes(&bytes, &manifest)
}

/// `ac_exit_mirror`: a drifting report answers `ok: false`; a clean one `ok: true`.
pub fn audit_envelope(report: DriftReport) -> Envelope {
    let clean = report.is_clean();
    Envelope {
        ok: clean,
        envelope_version: ENVELOPE_VERSION,
        cli_version: CLI_VERSION,
        envelope_kind: EnvelopeKind::Audit.as_str(),
        data: serde_json::json!({ "clean": clean, "drifts": report }),
    }
}

/// `rc_input_present`: an absent manifest refuses before any parsing work;
/// a present one is read and sealed immediately.
fn require_manifest(manifest: &Path, remediation: &str) -> Result<Manifest, WeaveError> {
    if !manifest.exists() {
        return Err(missing_manifest(manifest, remediation));
    }
    read_manifest(manifest)
}

/// `rc_out_exists`: replacing a human-edited artifact needs explicit consent.
fn require_fresh_output(out: &Path, force: bool) -> Result<(), WeaveError> {
    if out.exists() && !force {
        return Err(out_exists(out));
    }
    Ok(())
}

/// `rc_input_present`: a missing manifest refuses before any parsing work.
fn missing_manifest(path: &Path, remediation: &str) -> WeaveError {
    WeaveError::new(
        "E_MANIFEST_MISSING",
        format!("manifest not found: {}", path.display()),
        remediation,
    )
}

/// `rc_out_exists`: an existing artifact needs explicit `--force` consent.
fn out_exists(out: &Path) -> WeaveError {
    WeaveError::new(
        "E_OUT_EXISTS",
        format!("output path already exists: {}", out.display()),
        "pass --force to replace it, or choose a new --out path",
    )
}

/// `rc_closed_formats`: the format was accepted by the gate but has no backend.
fn unknown_backend(format: &str) -> WeaveError {
    WeaveError::new(
        "E_FORMAT",
        format!("no backend is registered for `{format}`"),
        "use one of: pdf, md, org, html",
    )
}

/// `ai_descriptor_required`: an unreadable descriptor names the missing seam.
fn descriptor_missing(dsc: &Path, err: &std::io::Error) -> WeaveError {
    WeaveError::new(
        "E_DESCRIPTOR_MISSING",
        format!("descriptor not found or unreadable: {}: {err}", dsc.display()),
        "pass --dsc with the descriptor that owns the episode text and reading order",
    )
}

/// `am_strict_parse` seam: an unreadable manifest is distinct from an invalid one.
fn unreadable_manifest(manifest: &Path, err: &std::io::Error) -> WeaveError {
    WeaveError::new(
        "E_MANIFEST_UNREADABLE",
        format!("cannot read manifest {}: {err}", manifest.display()),
        "pass a readable bajan-exported claim anchor manifest",
    )
}

/// Read the artifact bytes; an unreadable artifact is a drift refusal.
fn read_artifact(artifact: &Path) -> Result<Vec<u8>, WeaveError> {
    std::fs::read(artifact).map_err(|err| {
        unparseable(&format!(
            "cannot read artifact {}: {err}",
            artifact.display()
        ))
    })
}

/// Ask each registered profile in turn; the first parse wins, and an
/// unrecognized artifact reports the last unparseable refusal.
fn audit_bytes(bytes: &[u8], manifest: &Manifest) -> Result<Envelope, WeaveError> {
    let mut unparsed = None;
    for format in ["md", "html", "org", "pdf"] {
        let backend = backend_for(format).expect("registered format has a backend");
        match backend.audit(bytes, manifest) {
            Ok(report) => return Ok(audit_envelope(report)),
            Err(err) if err.code == "E_ARTIFACT_UNPARSEABLE" => unparsed = Some(err),
            Err(err) => return Err(err),
        }
    }
    Err(unparsed.unwrap_or_else(|| {
        unparseable("no registered profile recognized the artifact")
    }))
}

/// Stamp the manifest identity, descriptor identity, and backend profile.
fn stamp_for(
    manifest: &Manifest,
    descriptor: &Descriptor,
    backend: &dyn Backend,
) -> RenderStamp {
    render_stamp(
        manifest,
        &descriptor.identity(),
        ir::DESCRIPTOR_VERSION,
        backend.id(),
        backend.profile_version(),
    )
}

/// `rc_envelope`: the render answer names the artifact and its provenance.
fn render_envelope(
    parsed: &Manifest,
    descriptor: &Descriptor,
    format: &str,
    out: &Path,
    backend: &dyn Backend,
) -> Envelope {
    ok_envelope(
        EnvelopeKind::Render,
        serde_json::json!({
            "artifact": out.display().to_string(),
            "format": format,
            "backend": backend.id(),
            "profile_version": backend.profile_version(),
            "manifest_digest": parsed.computed_digest(),
            "descriptor_id": descriptor.identity(),
        }),
    )
}