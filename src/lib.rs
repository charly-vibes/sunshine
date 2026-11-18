//! sunshine library surface.
//!
//! Purpose: expose the published seam types and shared answer shape to the
//! binary and to contract tests.
//!
//! Responsibilities: `envelope` (the suite's single answer shape), `manifest`
//! (the strict consumer of the anchor manifest), and `ir` (the join of a
//! manifest and a descriptor into the anchored document).
//!
//! Rationale: the binary is a thin CLI around these modules, and integration
//! tests exercise their contracts through the public surface rather than
//! through `#[cfg(test)]` internals.

pub mod envelope;
pub mod ir;
pub mod manifest;
