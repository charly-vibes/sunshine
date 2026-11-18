//! Evidence spans — a verbatim span or the typed absent marker.
//!
//! Purpose: publish the two legal `evidence_span` shapes exactly, with no
//! third shape and no silently ignored field.
//!
//! Responsibilities: serialize `present`/`absent` in a fixed field order and
//! refuse duplicate or unknown fields while deserializing.
//!
//! Rationale: this is the only hand-written deserializer in the manifest
//! module, so it is also the only place serde's generated duplicate-field
//! guard does not exist; the guards here keep the same strictness.

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A verbatim evidence span, or the typed marker that replaces it when the
/// span fails export containment. Episode text lives in the descriptor, so
/// containment and episode presence are join-time concerns (sun-llk).
#[derive(Debug, Clone, PartialEq)]
pub enum EvidenceSpan {
    Present { episode_id: String, text: String },
    Absent { reason: String },
}

impl EvidenceSpan {
    /// The field names this shape publishes for the absent marker.
    const ABSENT_FIELDS: [&'static str; 2] = ["state", "reason"];
}

impl Serialize for EvidenceSpan {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            EvidenceSpan::Present { episode_id, text } => {
                let mut map = serializer.serialize_map(Some(3))?;
                map.serialize_entry("state", "present")?;
                map.serialize_entry("episode_id", episode_id)?;
                map.serialize_entry("text", text)?;
                map.end()
            }
            EvidenceSpan::Absent { reason } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("state", "absent")?;
                map.serialize_entry("reason", reason)?;
                map.end()
            }
        }
    }
}

/// Assign a field exactly once; a second occurrence is a refusal.
fn set_once<E: de::Error, T>(slot: &mut Option<T>, value: T, field: &str) -> Result<(), E> {
    if slot.is_some() {
        return Err(de::Error::custom(format!(
            "duplicate field `{field}` in evidence_span"
        )));
    }
    *slot = Some(value);
    Ok(())
}

struct EvidenceSpanVisitor;

impl<'de> Visitor<'de> for EvidenceSpanVisitor {
    type Value = EvidenceSpan;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("an evidence_span object with state present|absent")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut state: Option<String> = None;
        let mut episode_id: Option<String> = None;
        let mut text: Option<String> = None;
        let mut reason: Option<String> = None;

        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "state" => set_once(&mut state, map.next_value()?, "state")?,
                "episode_id" => set_once(&mut episode_id, map.next_value()?, "episode_id")?,
                "text" => set_once(&mut text, map.next_value()?, "text")?,
                "reason" => set_once(&mut reason, map.next_value()?, "reason")?,
                other => {
                    return Err(de::Error::custom(format!(
                        "unknown field `{other}` in evidence_span; expected `state`, `episode_id`, `text` (present) or `state`, `reason` (absent)"
                    )))
                }
            }
        }
        finish(state, episode_id, text, reason)
    }
}

/// Assemble the variant once every field is known.
fn finish<E: de::Error>(
    state: Option<String>,
    episode_id: Option<String>,
    text: Option<String>,
    reason: Option<String>,
) -> Result<EvidenceSpan, E> {
    match state.as_deref() {
        Some("present") => present(episode_id, text, reason),
        Some("absent") => absent(episode_id, text, reason),
        Some(other) => Err(de::Error::custom(format!(
            "evidence_span.state `{other}` is not published; expected one of: present, absent"
        ))),
        None => Err(de::Error::custom(
            "evidence_span is missing required field `state`",
        )),
    }
}

/// The present variant: a span plus the episode it was taken from.
fn present<E: de::Error>(
    episode_id: Option<String>,
    text: Option<String>,
    reason: Option<String>,
) -> Result<EvidenceSpan, E> {
    if reason.is_some() {
        return Err(de::Error::custom(
            "evidence_span state `present` does not carry `reason`",
        ));
    }
    Ok(EvidenceSpan::Present {
        episode_id: episode_id.ok_or_else(|| {
            de::Error::custom(
                "evidence_span state `present` is missing required field `episode_id`",
            )
        })?,
        text: text.ok_or_else(|| {
            de::Error::custom("evidence_span state `present` is missing required field `text`")
        })?,
    })
}

/// The absent variant: a typed marker with the reason containment failed.
fn absent<E: de::Error>(
    episode_id: Option<String>,
    text: Option<String>,
    reason: Option<String>,
) -> Result<EvidenceSpan, E> {
    if episode_id.is_some() || text.is_some() {
        return Err(de::Error::custom(format!(
            "evidence_span state `absent` carries exactly: {}",
            EvidenceSpan::ABSENT_FIELDS.join(", ")
        )));
    }
    Ok(EvidenceSpan::Absent {
        reason: reason.ok_or_else(|| {
            de::Error::custom("evidence_span state `absent` is missing required field `reason`")
        })?,
    })
}

impl<'de> Deserialize<'de> for EvidenceSpan {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(EvidenceSpanVisitor)
    }
}
