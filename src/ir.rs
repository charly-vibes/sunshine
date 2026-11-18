//! Anchored document — the join of a manifest and a descriptor.
//!
//! Purpose: build the anchored-document intermediate representation
//! (`specs/anchored-ir.md`) that every render backend consumes alone: the
//! descriptor's text in reading order, with claim anchors as half-open char
//! ranges.
//!
//! Responsibilities: parse the v1 descriptor strictly (a documented projection
//! of sunset's DSC logical-structure layer — sunset owns the full DSC, this
//! module owns only the fields the join reads), refuse absent descriptor input
//! and absent episodes, locate present spans under the fleet whitespace rule
//! (`am_verbatim_span`), map collapsed matches back to verbatim positions,
//! fuse identical ranges into one anchor carrying every claim key, carry
//! unordered spans and unanchored claims as typed records, and join in
//! claim-key order so the same inputs always yield an identical `Ir`.
//!
//! Rationale: ordering belongs to the descriptor and text belongs to the
//! source, so the join never invents either; a gap is carried as a declared
//! marker instead of a guessed position, and fusion stays a list so an audit
//! can split an anchor back into the claims that produced it.

use crate::envelope::WeaveError;
use crate::manifest::{Claim, EvidenceSpan, Manifest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Machine-readable reason carried by a span that locates in its episode but
/// lies outside every declared `order` entry. The published fallback is the
/// end of the document (`ai_reading_order`).
pub const UNORDERED_REASON: &str = "descriptor_order_missing";
/// The declared render fallback for an unordered span.
pub const UNORDERED_FALLBACK: &str = "end_of_document";
/// Machine-readable reason carried by a present span whose normalized text is
/// not contained in its episode. No fuzzy match is ever attempted.
pub const UNANCHORED_MISS: &str = "evidence_not_contained";
/// Machine-readable reason carried by a typed absent marker; the exporter's
/// prose rides `Unanchored::detail` instead of the reason.
pub const UNANCHORED_ABSENT: &str = "absent_marker";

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

impl Descriptor {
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

/// One anchor: a half-open character range over `Ir::text` carrying every
/// claim key whose evidence maps there (`ai_charrange_anchor`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub start: usize,
    pub end: usize,
    pub claim_keys: Vec<String>,
}

/// A span that located in its episode but no `order` entry contains. It is
/// declared, never guessed: the published fallback is the end of the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unordered {
    pub claim_key: String,
    pub episode_id: String,
    pub span_start: usize,
    pub span_end: usize,
    pub reason: String,
    pub fallback: String,
}

/// A claim carried without an anchor: a typed absent marker or a span that
/// did not locate. It renders in the claims annex with its reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unanchored {
    pub claim_key: String,
    pub reason: String,
    /// The exporter's absent-marker prose; `None` for a containment miss.
    pub detail: Option<String>,
}

/// The published anchored document (`ai_ir_schema`): verbatim text in reading
/// order, fused anchors, and the two typed annexes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ir {
    pub text: String,
    pub anchors: Vec<Anchor>,
    pub unordered: Vec<Unordered>,
    pub unanchored: Vec<Unanchored>,
}

impl Ir {
    /// Refuse inverted, out-of-bounds, and keyless anchors.
    pub fn validate(&self) -> Result<(), WeaveError> {
        let width = self.text.chars().count();
        let impossible = self.anchors.iter().enumerate().find(|(_, anchor)| {
            anchor.start >= anchor.end || anchor.end > width || anchor.claim_keys.is_empty()
        });
        if let Some((index, anchor)) = impossible {
            return Err(WeaveError::new(
                "E_IR_INVALID",
                format!("anchors[{index}] {}..{} is not a non-empty in-bounds anchor carrying claim keys in the text's {width} characters", anchor.start, anchor.end),
                "regenerate the anchored document; an anchor names a non-empty in-bounds range with claim keys",
            ));
        }
        Ok(())
    }

    /// Parse the published model and refuse impossible anchors; serde still
    /// refuses unknown fields.
    pub fn parse_str(raw: &str) -> Result<Ir, WeaveError> {
        let ir: Ir = serde_json::from_str(raw).map_err(|err| WeaveError::new(
            "E_IR_INVALID",
            format!("ir does not satisfy the published schema: {err}"),
            "regenerate the anchored document; the published model refuses unknown fields",
        ))?;
        ir.validate()?;
        Ok(ir)
    }
}

/// Join a manifest and a descriptor into the anchored document.
///
/// Claims are processed in claim-key order, so shuffled manifest claim order
/// yields an identical `Ir` (`ai_deterministic_join`). Nothing is filtered,
/// ranked, or re-worded (`ai_no_semantics`).
pub fn join(manifest: &Manifest, descriptor: &Descriptor) -> Result<Ir, WeaveError> {
    descriptor.validate("descriptor")?;
    let mut claims: Vec<&Claim> = manifest.claims.iter().collect();
    claims.sort_by(|left, right| left.claim_key.cmp(&right.claim_key));
    check_lineage(&claims, descriptor)?;
    let (text, bases) = compose_text(descriptor)?;
    let mut normalized: BTreeMap<String, Normalized> = BTreeMap::new();
    let mut fused: BTreeMap<(usize, usize), BTreeSet<String>> = BTreeMap::new();
    let mut unordered = Vec::new();
    let mut unanchored = Vec::new();
    for claim in &claims {
        match place_claim(claim, descriptor, &bases, &mut normalized)? {
            Placement::Anchored { start, end } => {
                fused.entry((start, end)).or_default().insert(claim.claim_key.clone());
            }
            Placement::Unordered(record) => unordered.push(record),
            Placement::Unanchored(record) => unanchored.push(record),
        }
    }
    let anchors = fuse(fused);
    unordered.sort_by(|left, right| left.claim_key.cmp(&right.claim_key));
    unanchored.sort_by(|left, right| left.claim_key.cmp(&right.claim_key));
    Ok(Ir { text, anchors, unordered, unanchored })
}

/// Where one claim landed in the join.
enum Placement {
    Anchored { start: usize, end: usize },
    Unordered(Unordered),
    Unanchored(Unanchored),
}

/// Every episode the manifest names must be carried by the descriptor; an
/// absent episode is a refusal, never an unanchored fallback.
fn check_lineage(claims: &[&Claim], descriptor: &Descriptor) -> Result<(), WeaveError> {
    for claim in claims {
        for episode_id in &claim.episode_lineage {
            if descriptor.episode(episode_id).is_none() {
                return Err(episode_absent(episode_id));
            }
        }
    }
    Ok(())
}

/// Concatenate the ordered slices verbatim, recording each entry's IR base.
fn compose_text(descriptor: &Descriptor) -> Result<(String, Vec<usize>), WeaveError> {
    let mut text = String::new();
    let mut bases = Vec::with_capacity(descriptor.order.len());
    let mut base = 0usize;
    for entry in &descriptor.order {
        let Some(episode) = descriptor.episode(&entry.episode_id) else {
            return Err(strict("descriptor", format!("orders episode `{}` it does not carry", entry.episode_id)));
        };
        bases.push(base);
        text.extend(episode.text.chars().skip(entry.start).take(entry.end - entry.start));
        base += entry.end - entry.start;
    }
    Ok((text, bases))
}

/// Place one claim: locate its span, map it through order, or record why not.
fn place_claim(
    claim: &Claim, descriptor: &Descriptor, bases: &[usize],
    cache: &mut BTreeMap<String, Normalized>,
) -> Result<Placement, WeaveError> {
    let key = claim.claim_key.clone();
    match &claim.evidence_span {
        EvidenceSpan::Absent { reason } => Ok(Placement::Unanchored(Unanchored {
            claim_key: key, reason: UNANCHORED_ABSENT.to_string(), detail: Some(reason.clone()),
        })),
        EvidenceSpan::Present { episode_id, text } => {
            place_present(key, episode_id, text, descriptor, bases, cache)
        }
    }
}

/// Place a present span: anchor it through the containing order entry, or
/// carry it as unordered (located outside order) or unanchored (no match).
fn place_present(
    claim_key: String, episode_id: &str, span_text: &str, descriptor: &Descriptor, bases: &[usize],
    cache: &mut BTreeMap<String, Normalized>,
) -> Result<Placement, WeaveError> {
    let Some(episode) = descriptor.episode(episode_id) else { return Err(episode_absent(episode_id)); };
    let episode = cache
        .entry(episode_id.to_string())
        .or_insert_with(|| normalize_mapped(&episode.text));
    let Some((start, end)) = locate(episode, span_text) else {
        return Ok(Placement::Unanchored(Unanchored {
            claim_key, reason: UNANCHORED_MISS.to_string(), detail: None,
        }));
    };
    if let Some((base, entry)) = find_entry(descriptor, bases, episode_id, (start, end)) {
        return Ok(Placement::Anchored { start: base + start - entry.start, end: base + end - entry.start });
    }
    Ok(Placement::Unordered(Unordered {
        claim_key, episode_id: episode_id.to_string(), span_start: start, span_end: end,
        reason: UNORDERED_REASON.to_string(), fallback: UNORDERED_FALLBACK.to_string(),
    }))
}

/// The first declared order entry (in reading order) containing the span.
fn find_entry<'a>(
    descriptor: &'a Descriptor,
    bases: &[usize],
    episode_id: &str,
    (start, end): (usize, usize),
) -> Option<(usize, &'a OrderEntry)> {
    descriptor.order.iter().enumerate().find_map(|(index, entry)| {
        let contains = entry.episode_id == episode_id && entry.start <= start && end <= entry.end;
        contains.then_some((bases[index], entry))
    })
}

/// Fuse identical ranges and order distinct ones by the published total order
/// (start, length, first claim key). Overlaps are kept, never truncated.
fn fuse(fused: BTreeMap<(usize, usize), BTreeSet<String>>) -> Vec<Anchor> {
    let mut anchors: Vec<Anchor> = fused
        .into_iter()
        .map(|((start, end), claim_keys)| Anchor { start, end, claim_keys: claim_keys.into_iter().collect() })
        .collect();
    anchors.sort_by(|left, right| {
        (left.start, left.end - left.start, left.claim_keys.first())
            .cmp(&(right.start, right.end - right.start, right.claim_keys.first()))
    });
    anchors
}

/// A normalized string plus, per normalized char, the verbatim source range; indices are character offsets, never bytes.
struct Normalized { text: String, map: Vec<(usize, usize)> }

/// Apply the fleet whitespace rule to the episode (NFC per grapheme cluster,
/// whitespace runs collapsed to one space, ends trimmed) while recording the
/// verbatim range behind every normalized character.
fn normalize_mapped(text: &str) -> Normalized {
    let mut normalized = Normalized { text: String::new(), map: Vec::new() };
    let mut pending: Option<(usize, usize)> = None;
    let mut offset = 0usize;
    for grapheme in text.graphemes(true) {
        let start = offset;
        offset += grapheme.chars().count();
        let cluster: String = grapheme.nfc().collect();
        if cluster.chars().all(char::is_whitespace) {
            if !normalized.text.is_empty() {
                pending = Some(pending.map_or((start, offset), |(first, _)| (first, offset)));
            }
            continue;
        }
        if let Some(range) = pending.take() {
            normalized.text.push(' ');
            normalized.map.push(range);
        }
        for character in cluster.chars() {
            normalized.text.push(character); normalized.map.push((start, offset));
        }
    }
    normalized
}

/// Locate the first occurrence of the normalized span in the cached normalized
/// episode, then map that match back to verbatim char offsets. Empty spans
/// never locate.
fn locate(episode: &Normalized, span: &str) -> Option<(usize, usize)> {
    let span = normalize_mapped(span).text;
    if span.is_empty() { return None; }
    let byte = episode.text.find(&span)?;
    let start = episode.text[..byte].chars().count();
    let end = start + span.chars().count();
    Some((episode.map[start].0, episode.map[end - 1].1))
}

/// A strictness refusal naming the descriptor input.
fn strict(name: &str, detail: String) -> WeaveError {
    WeaveError::new(
        "E_DESCRIPTOR_STRICT",
        format!("descriptor `{name}` {detail}"),
        "fix the descriptor input; v1 refuses unknown fields, duplicate episodes and order entries, and out-of-bounds offsets",
    )
}

/// A refusal naming the episode the manifest requires and the descriptor lacks (`ai_episode_presence`).
fn episode_absent(episode_id: &str) -> WeaveError {
    WeaveError::new(
        "E_EPISODE_ABSENT",
        format!("manifest names episode `{episode_id}` that the descriptor does not carry"),
        "supply the descriptor that carries this episode, or re-export the manifest against the descriptor's episode set",
    )
}
