//! Descriptor — the v1 projection of sunset's DSC logical structure.
//!
//! Purpose: carry exactly the fields the join reads (episode text and
//! reading-order slices) and refuse anything else, so a malformed descriptor
//! is a named refusal, never a guessed interpretation.
//!
//! Responsibilities: parse and validate the published JSON shape, name the
//! offending input in every refusal, and expose episode lookup plus the
//! content identity the render stamp records.
//!
//! Rationale: the full DSC logical structure is sunset's to own; this module
//! owns only the projection, and strictness here is what keeps rendering from
//! inventing order or text.

use crate::envelope::WeaveError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// One episode's verbatim text. Episode text lives here, not in the manifest
/// (`ai_episode_presence`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DescriptorEpisode {
    pub episode_id: String,
    pub text: String,
}

/// One ordered slice of an episode: char offsets `start..end` (half-open) in
/// reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderEntry {
    pub episode_id: String,
    pub start: usize,
    pub end: usize,
}

/// The v1 descriptor: episodes plus their reading-order slices. `order`
/// entries are in reading order and may cover a subset of each episode; the
/// full DSC logical structure is sunset's to own, this projection carries only
/// what the join reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    pub episodes: Vec<DescriptorEpisode>,
    pub order: Vec<OrderEntry>,
}

/// The v1 descriptor projection's published version (rides the render stamp).
pub const DESCRIPTOR_VERSION: &str = "v1";

impl Descriptor {
    /// Content identity of the descriptor: sha256 over its canonical JSON.
    ///
    /// The v1 projection carries no id field; the digest is the identity the
    /// render stamp records, so a changed descriptor is visible downstream.
    pub fn identity(&self) -> String {
        let bytes = serde_json::to_vec(self).expect("descriptor serializes");
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        format!("sha256:{}", crate::manifest::hex_digest(&hasher.finalize()))
    }

    /// Parse the published descriptor shape; refusals name the input.
    pub fn parse_str(raw: &str) -> Result<Self, WeaveError> {
        Self::parse_named(raw, "descriptor")
    }

    /// Parse with an explicit input name so a refusal can name the document
    /// that failed (`ai_descriptor_required`).
    pub fn parse_named(raw: &str, name: &str) -> Result<Self, WeaveError> {
        let descriptor: Descriptor = serde_json::from_str(raw)
            .map_err(|err| strict(name, format!("does not satisfy the v1 schema: {err}")))?;
        descriptor.validate(name)?;
        Ok(descriptor)
    }

    /// Require descriptor input: absence refuses naming the input, because
    /// rendering from a manifest alone is impossible.
    pub fn parse_input(input: Option<&str>, name: &str) -> Result<Self, WeaveError> {
        let Some(raw) = input else {
            return Err(WeaveError::new(
                "E_DESCRIPTOR_MISSING",
                format!("descriptor `{name}` was not provided"),
                "supply the descriptor document; a manifest alone cannot carry episode text or reading order",
            ));
        };
        Self::parse_named(raw, name)
    }

    /// Look up one episode's verbatim text.
    pub fn episode(&self, episode_id: &str) -> Option<&DescriptorEpisode> {
        self.episodes.iter().find(|episode| episode.episode_id == episode_id)
    }

    /// Refuse duplicate episode ids, order entries naming absent episodes,
    /// duplicate order entries, and offsets outside the episode's characters.
    pub fn validate(&self, name: &str) -> Result<(), WeaveError> {
        let mut widths: BTreeMap<&str, usize> = BTreeMap::new();
        for episode in &self.episodes {
            let width = episode.text.chars().count();
            if widths.insert(episode.episode_id.as_str(), width).is_some() {
                return Err(strict(name, format!("duplicates episode_id `{}`", episode.episode_id)));
            }
        }
        let mut seen: BTreeSet<(&str, usize, usize)> = BTreeSet::new();
        for entry in &self.order {
            let Some(&width) = widths.get(entry.episode_id.as_str()) else {
                return Err(strict(name, format!("orders episode `{}` it does not carry", entry.episode_id)));
            };
            if entry.start > entry.end || entry.end > width {
                return Err(strict(name, format!("order entry `{}` {}..{} is outside the episode's {width} characters", entry.episode_id, entry.start, entry.end)));
            }
            let key = (entry.episode_id.as_str(), entry.start, entry.end);
            if !seen.insert(key) {
                return Err(strict(name, format!("duplicates order entry `{}` {}..{}", entry.episode_id, entry.start, entry.end)));
            }
        }
        Ok(())
    }
}

/// A refusal naming the episode the manifest requires and the descriptor lacks (`ai_episode_presence`).
pub(crate) fn episode_absent(episode_id: &str) -> WeaveError {
    WeaveError::new(
        "E_EPISODE_ABSENT",
        format!("manifest names episode `{episode_id}` that the descriptor does not carry"),
        "supply the descriptor that carries this episode, or re-export the manifest against the descriptor's episode set",
    )
}

/// A strictness refusal naming the descriptor input.
pub(crate) fn strict(name: &str, detail: String) -> WeaveError {
    WeaveError::new(
        "E_DESCRIPTOR_STRICT",
        format!("descriptor `{name}` {detail}"),
        "fix the descriptor input; v1 refuses unknown fields, duplicate episodes and order entries, and out-of-bounds offsets",
    )
}
