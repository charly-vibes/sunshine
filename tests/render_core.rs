//! Render-core contract tests: the render stamp and the atomic write.
//!
//! Purpose: bind `p_stamp`, `p_atomic_write`, and `p_purity` from
//! `specs/render-contract.md` through their `.espectacular` TOMLs.
//!
//! Responsibilities: prove the stamp publishes exactly the field set with
//! values drawn from the inputs, that a write replaces its destination wholly,
//! that an injected failure leaves the old bytes or nothing and no temp file,
//! and that repeated runs serialize and write identical bytes.
//!
//! Rationale: the contracts are observable-behavior contracts, so each test
//! drives the public surface and inspects files, not internals. The purity
//! test asserts determinism by building two independent stamps from the same
//! inputs — there is no clock or random source in the module to fake.

mod common;

use common::{claim, manifest};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use sunshine::stamp::{atomic_write, atomic_write_with, render_stamp, RenderStamp};

/// A fresh scratch directory per test, under cargo's per-target temp root.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render-core")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch directory is creatable");
    dir
}

/// Entry names in the directory, so a leftover temporary file is visible.
fn entries(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .expect("scratch directory is readable")
        .map(|entry| {
            entry
                .expect("entry is readable")
                .file_name()
                .into_string()
                .expect("utf-8 name")
        })
        .collect()
}

/// A stamp over fixed inputs, built through the public constructor.
fn stamp() -> RenderStamp {
    render_stamp(&manifest(vec![claim("a")]), "dsc-1", "0.1", "md", "0.1")
}

#[test]
fn stamp_carries_every_published_field() {
    let value = serde_json::to_value(stamp()).expect("stamp serializes");
    let fields: BTreeSet<&str> = value
        .as_object()
        .expect("stamp is an object")
        .keys()
        .map(String::as_str)
        .collect();
    let published: BTreeSet<&str> = [
        "manifest_digest",
        "descriptor_id",
        "descriptor_version",
        "tool",
        "tool_version",
        "backend_id",
        "profile_version",
    ]
    .into_iter()
    .collect();
    assert_eq!(fields, published);
    assert_eq!(value["tool"], "sunshine");
    assert_eq!(value["tool_version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn stamp_values_come_from_inputs() {
    let first_manifest = manifest(vec![claim("a")]);
    let second_manifest = manifest(vec![claim("b")]);
    let first = render_stamp(&first_manifest, "dsc-alpha", "0.1", "md", "0.1");
    assert_eq!(first.manifest_digest, first_manifest.computed_digest());
    assert_eq!(first.descriptor_id, "dsc-alpha");
    assert_eq!(first.descriptor_version, "0.1");
    assert_eq!(first.backend_id, "md");
    assert_eq!(first.profile_version, "0.1");

    let other_manifest = render_stamp(&second_manifest, "dsc-alpha", "0.1", "md", "0.1");
    assert_ne!(other_manifest.manifest_digest, first.manifest_digest);
    let other_descriptor = render_stamp(&first_manifest, "dsc-beta", "0.1", "md", "0.1");
    assert_ne!(other_descriptor.descriptor_id, first.descriptor_id);
    assert_eq!(other_descriptor.manifest_digest, first.manifest_digest);
    assert_eq!(
        serde_json::from_slice::<RenderStamp>(&first.to_bytes()).expect("stamp parses back"),
        first
    );
}

#[test]
fn atomic_write_replaces_destination_wholly() {
    let dir = scratch("replace");
    let dest = dir.join("artifact.md");
    fs::write(&dest, [b'x'; 64]).expect("seed a longer destination");
    atomic_write(&dest, b"new").expect("the write succeeds");
    let bytes = fs::read(&dest).expect("destination is readable");
    assert_eq!(bytes, b"new", "the old bytes are gone");
    assert_eq!(bytes.len(), 3, "the destination carries exactly the new length");
    assert_eq!(entries(&dir), vec!["artifact.md".to_string()]);

    let created = dir.join("created.md");
    atomic_write(&created, b"new file").expect("the write succeeds");
    assert_eq!(fs::read(&created).expect("created file is readable"), b"new file");
}

#[test]
fn atomic_write_failure_leaves_no_partial_file() {
    let dir = scratch("failure");
    let dest = dir.join("artifact.md");
    fs::write(&dest, b"old").expect("seed destination");
    let err = atomic_write_with(&dest, |_| Err(io::Error::new(io::ErrorKind::Other, "disk full")))
        .expect_err("the injected failure refuses");
    assert_eq!(err.code, "E_WRITE_FAILED");
    assert!(!err.remediation.trim().is_empty(), "every refusal carries remediation");
    assert_eq!(fs::read(&dest).expect("destination is readable"), b"old");
    assert_eq!(entries(&dir), vec!["artifact.md".to_string()]);

    let partial_temp = RefCell::new(PathBuf::new());
    let err = atomic_write_with(&dest, |temp| {
        *partial_temp.borrow_mut() = temp.to_path_buf();
        fs::write(temp, b"half an artifact")?;
        assert_eq!(fs::read(temp).expect("temp is readable"), b"half an artifact");
        Err(io::Error::new(io::ErrorKind::Other, "disk full"))
    })
    .expect_err("a half-written temp file is not a destination");
    assert_eq!(err.code, "E_WRITE_FAILED");
    assert_eq!(
        fs::read(&dest).expect("destination is readable"),
        b"old",
        "a failed write leaves the previous bytes untouched"
    );
    let partial_temp = partial_temp.into_inner();
    assert!(!partial_temp.exists(), "the half-written temp file is removed");
    assert_eq!(entries(&dir), vec!["artifact.md".to_string()]);

    let absent = dir.join("absent.md");
    let err = atomic_write_with(&absent, |_| Err(io::Error::new(io::ErrorKind::Other, "disk full")))
        .expect_err("the injected failure refuses");
    assert_eq!(err.code, "E_WRITE_FAILED");
    assert!(!absent.exists(), "a failed write creates no destination");
    assert_eq!(entries(&dir), vec!["artifact.md".to_string()]);
}

#[test]
fn atomic_write_rename_failure_keeps_destination_directory() {
    let dir = scratch("rename-failure");
    let dest = dir.join("artifact");
    fs::create_dir(&dest).expect("destination directory exists");
    let err = atomic_write(&dest, b"payload").expect_err("a directory cannot be replaced by rename");
    assert_eq!(err.code, "E_WRITE_FAILED");
    assert!(dest.is_dir(), "the destination directory is intact");
    assert_eq!(entries(&dir), vec!["artifact".to_string()], "no temp file remains");
}

#[test]
fn concurrent_writes_use_distinct_temporary_paths() {
    let dir = scratch("concurrent");
    let dest = dir.join("artifact.md");
    let first_temp = RefCell::new(PathBuf::new());
    atomic_write_with(&dest, |temp| {
        *first_temp.borrow_mut() = temp.to_path_buf();
        fs::write(temp, b"first payload")
    })
    .expect("the first write succeeds");
    let second_temp = RefCell::new(PathBuf::new());
    atomic_write_with(&dest, |temp| {
        *second_temp.borrow_mut() = temp.to_path_buf();
        fs::write(temp, b"second payload")
    })
    .expect("the second write succeeds");

    let first_temp = first_temp.into_inner();
    let second_temp = second_temp.into_inner();
    assert_ne!(first_temp, second_temp, "each invocation picks its own temp path");
    assert!(!first_temp.exists(), "the first temp file is gone");
    assert!(!second_temp.exists(), "the second temp file is gone");
    assert_eq!(
        fs::read(&dest).expect("destination is readable"),
        b"second payload",
        "the destination ends with one complete payload, never a splice"
    );
    assert_eq!(entries(&dir), vec!["artifact.md".to_string()]);
}

#[test]
fn atomic_write_refuses_absent_destination_directory() {
    let dir = scratch("absent-parent");
    let dest = dir.join("missing").join("artifact.md");
    let err = atomic_write_with(&dest, |_| panic!("no write when the directory is absent"))
        .expect_err("the absent directory refuses before any write");
    assert_eq!(err.code, "E_WRITE_FAILED");
    assert!(!err.remediation.trim().is_empty(), "every refusal carries remediation");
    assert!(!dest.parent().expect("destination has a parent").exists());
}

#[test]
fn stamp_and_write_are_byte_identical_across_runs() {
    let source_manifest = manifest(vec![claim("a")]);
    let first = render_stamp(&source_manifest, "dsc", "0.1", "md", "0.1");
    let second = render_stamp(&source_manifest, "dsc", "0.1", "md", "0.1");
    assert_eq!(first, second);
    let stamp_bytes = first.to_bytes();
    assert_eq!(stamp_bytes, second.to_bytes(), "independent stamps serialize identically");

    let dir = scratch("purity");
    let left = dir.join("left.md");
    let right = dir.join("right.md");
    atomic_write(&left, &stamp_bytes).expect("first write succeeds");
    atomic_write(&right, &stamp_bytes).expect("second write succeeds");
    let first_output = fs::read(&left).expect("first output is readable");
    let second_output = fs::read(&right).expect("second output is readable");
    assert_eq!(first_output, stamp_bytes, "the output is exactly the stamp bytes");
    assert_eq!(second_output, stamp_bytes, "the second output is exactly the stamp bytes");
}