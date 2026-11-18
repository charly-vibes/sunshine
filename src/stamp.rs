//! Render stamp and whole-artifact write helper.
//!
//! Purpose: carry the provenance of a rendered artifact inside the artifact
//! (`specs/render-contract.md`, `rc_stamp`) and land its bytes whole or not at
//! all (`rc_atomic_write`), as a pure function of explicit inputs
//! (`rc_purity`).
//!
//! Responsibilities: publish [`RenderStamp`] with exactly the stamp field set
//! and a fixed serialization order; build it from manifest and descriptor
//! identities passed in by the caller; write output through a same-directory
//! temporary file plus rename, leaving the destination untouched until the
//! rename and removing the temporary file on every failure path.
//!
//! Rationale: an artifact is evidence, so a stamp must be reproducible
//! byte-for-byte — every value arrives through a parameter, the tool version
//! is a compile-time constant, and nothing consults a clock, a random source,
//! or ambient state. A temp file in the destination directory keeps the
//! rename atomic on one filesystem, so a failed render can never leave a
//! half-written artifact for an audit to misread.

use crate::envelope::WeaveError;
use crate::manifest::Manifest;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Separates temporary names chosen by different invocations in this process.
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The tool name every stamp carries (`rc_stamp`).
pub const TOOL_NAME: &str = "sunshine";
/// The tool version every stamp carries; a compile-time constant, never read
/// from the environment at run time.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The provenance block a backend embeds in its profile — XMP metadata for
/// pdf, frontmatter for md/org, a drawer or document meta block for html. An
/// output without one is a defect (`rc_stamp`).
///
/// Field order is the serialized order and is part of the contract, so the
/// same inputs always produce the same bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderStamp {
    /// Digest of the manifest's canonical content, not of its carried field.
    pub manifest_digest: String,
    /// Descriptor identity. The v1 descriptor carries no id field, so the
    /// caller names the document it read.
    pub descriptor_id: String,
    pub descriptor_version: String,
    pub tool: String,
    pub tool_version: String,
    pub backend_id: String,
    pub profile_version: String,
}

impl RenderStamp {
    /// Canonical bytes: field order as declared, no whitespace, no map whose
    /// key order could vary. Serialization cannot fail — every field is a
    /// string.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("render stamp is a flat struct of strings")
    }
}

/// Build the stamp for one render. Every value comes from the inputs; the
/// manifest digest is derived from the manifest's canonical form so a stale
/// carried `digest` field cannot masquerade as this manifest's identity.
pub fn render_stamp(
    manifest: &Manifest,
    descriptor_id: &str,
    descriptor_version: &str,
    backend_id: &str,
    profile_version: &str,
) -> RenderStamp {
    RenderStamp {
        manifest_digest: manifest.computed_digest(),
        descriptor_id: descriptor_id.to_string(),
        descriptor_version: descriptor_version.to_string(),
        tool: TOOL_NAME.to_string(),
        tool_version: TOOL_VERSION.to_string(),
        backend_id: backend_id.to_string(),
        profile_version: profile_version.to_string(),
    }
}

/// Write `bytes` to `path` atomically: same-directory temporary file, then
/// rename. The destination is never opened for writing, so a failure leaves
/// either its previous bytes or nothing at all.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), WeaveError> {
    atomic_write_with(path, |temp| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
        file.write_all(bytes)
    })
}

/// Test seam: [`atomic_write`] with the write step injected, so tests can fail
/// between "temp file exists" and "rename" without a real disk fault. `write`
/// is handed the temporary path and must create and write the artifact there.
///
/// This seam exists for the contract tests and may change without notice;
/// [`atomic_write`] is the public contract. Each invocation tries a fresh
/// `<file name>.<pid>.<n>.tmp`, retrying once when `create_new` reports that
/// the name is already taken; `write` is therefore called again only on that
/// collision. Only a name this invocation created is removed on failure.
#[doc(hidden)]
pub fn atomic_write_with<F>(path: &Path, mut write: F) -> Result<(), WeaveError>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    let (parent, name) = destination_parts(path)?;
    write_beside_destination(path, parent, name, &mut write)
}

/// Refuse an absent destination directory before any temporary name is chosen.
fn write_beside_destination<F>(
    path: &Path,
    parent: &Path,
    name: &OsStr,
    write: &mut F,
) -> Result<(), WeaveError>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    if !parent.is_dir() {
        return Err(write_refusal(
            path,
            &format!("destination directory `{}` does not exist", parent.display()),
        ));
    }
    write_with_retry(path, parent, name, write)
}

/// One attempt, with the retry decision kept in its own small helper.
fn write_with_retry<F>(
    path: &Path,
    parent: &Path,
    name: &OsStr,
    write: &mut F,
) -> Result<(), WeaveError>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    match prepare_temp(parent, name, write) {
        Ok(temp) => rename_into_place(&temp, path),
        Err(err) => retry_or_refuse(path, parent, name, write, err),
    }
}

/// A `create_new` collision retries exactly once with a fresh name; any other
/// failure is refused.
fn retry_or_refuse<F>(
    path: &Path,
    parent: &Path,
    name: &OsStr,
    write: &mut F,
    err: io::Error,
) -> Result<(), WeaveError>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    if err.kind() == io::ErrorKind::AlreadyExists {
        return retry_temp(path, parent, name, write);
    }
    Err(write_failure(path, err))
}

/// The single retry: a second collision is a refusal, never a third attempt.
fn retry_temp<F>(
    path: &Path,
    parent: &Path,
    name: &OsStr,
    write: &mut F,
) -> Result<(), WeaveError>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    match prepare_temp(parent, name, write) {
        Ok(temp) => rename_into_place(&temp, path),
        Err(err) => Err(write_failure(path, err)),
    }
}

/// Choose one fresh temporary path and write through the caller's closure.
fn prepare_temp<F>(parent: &Path, name: &OsStr, write: &mut F) -> io::Result<PathBuf>
where
    F: FnMut(&Path) -> io::Result<()>,
{
    let temp = temporary_path(parent, name);
    match write(&temp) {
        Ok(()) => Ok(temp),
        Err(err) => Err(cleanup_failed_temp(&temp, err)),
    }
}

/// Remove a temp this invocation created; an `AlreadyExists` collision names
/// another writer's file, which must survive.
fn cleanup_failed_temp(temp: &Path, err: io::Error) -> io::Error {
    if err.kind() != io::ErrorKind::AlreadyExists {
        let _ = fs::remove_file(temp);
    }
    err
}

/// Rename the completed temporary file into place, removing it when the
/// rename fails so no partial artifact outlives the attempt.
fn rename_into_place(temp: &Path, path: &Path) -> Result<(), WeaveError> {
    fs::rename(temp, path).map_err(|err| {
        let _ = fs::remove_file(temp);
        write_refusal(path, &format!("renaming the temporary file into place failed: {err}"))
    })
}

/// One refusal shape for a failed write, naming the destination and cause.
fn write_failure(path: &Path, err: io::Error) -> WeaveError {
    write_refusal(path, &format!("writing the temporary file failed: {err}"))
}

/// The destination's directory and file name. A path with no file name (`/`,
/// `..`, empty) cannot be an output file.
fn destination_parts(path: &Path) -> Result<(&Path, &OsStr), WeaveError> {
    let Some(name) = path.file_name() else {
        return Err(write_refusal(path, "the path has no file name"));
    };
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    Ok((parent, name))
}

/// A per-invocation temporary path beside the destination: the process id
/// separates processes and the counter separates invocations in one process,
/// so two writers never share a temporary file.
fn temporary_path(parent: &Path, name: &OsStr) -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(".{}.{sequence}.tmp", std::process::id()));
    parent.join(temp_name)
}

/// One refusal class for every write failure (`rc_atomic_write`): the
/// destination is named, the cause is stated, and the remediation says what
/// the caller can check.
fn write_refusal(path: &Path, detail: &str) -> WeaveError {
    WeaveError::new(
        "E_WRITE_FAILED",
        format!("cannot write `{}`: {detail}", path.display()),
        "check that the destination directory exists and is writable; a failed render writes no partial file",
    )
}