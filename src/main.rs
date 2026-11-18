//! sunshine — compile claim anchor manifests into tagged, auditable documents.
//!
//! The render layer of the charly-vibes fleet: sunset owns geometry (DSC
//! descriptors), bajan owns claims (the claim graph), sunshine owns only
//! the transformation of claim anchors into rendered artifacts — see
//! `specs/fleet-boundaries.md`.

use clap::{Parser, Subcommand};
use std::process::ExitCode;
use sunshine::cli::{audit, render, report};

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