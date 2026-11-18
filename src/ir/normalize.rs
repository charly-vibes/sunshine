//! Verbatim-safe normalization for span location.
//!
//! Purpose: apply the fleet whitespace rule (NFC per grapheme cluster,
//! whitespace runs collapsed to one space, ends trimmed) while recording the
//! verbatim source range behind every normalized character.
//!
//! Responsibilities: `normalize_mapped` builds the normalized text plus its
//! verbatim map; `locate` finds a normalized span inside a normalized text.
//!
//! Rationale: emission stays verbatim, so the map — not the normalized text —
//! is what anchors are built from; per-grapheme NFC keeps the map exact.

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// A normalized string plus, per normalized char, the verbatim source range; indices are character offsets, never bytes.
pub(crate) struct Normalized { text: String, map: Vec<(usize, usize)> }

/// Apply the fleet whitespace rule to the episode (NFC per grapheme cluster,
/// whitespace runs collapsed to one space, ends trimmed) while recording the
/// verbatim range behind every normalized character.
pub(crate) fn normalize_mapped(text: &str) -> Normalized {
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
pub(crate) fn locate(episode: &Normalized, span: &str) -> Option<(usize, usize)> {
    let span = normalize_mapped(span).text;
    if span.is_empty() { return None; }
    let byte = episode.text.find(&span)?;
    let start = episode.text[..byte].chars().count();
    let end = start + span.chars().count();
    Some((episode.map[start].0, episode.map[end - 1].1))
}
