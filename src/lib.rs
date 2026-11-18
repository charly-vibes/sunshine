//! sunshine library surface.
//!
//! Purpose: expose the published seam types and shared answer shape to the
//! binary and to contract tests.
//!
//! Responsibilities: `envelope` (the suite's single answer shape),
//! `manifest` (the strict consumer of the anchor manifest), `stamp` (the
//! render provenance block and atomic write), and `audit` (drift records and
//! audit refusals).
//!
//! Rationale: the binary is a thin CLI around these modules, and integration
//! tests exercise the contract through the public surface rather than through
//! `#[cfg(test)]` internals.

pub mod audit;
pub mod backends;
pub mod cli;
pub mod envelope;
pub mod ir;
pub mod manifest;
pub mod stamp;
