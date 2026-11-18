//! Org backend — the strict org profile and its paired audit parser.
//!
//! Purpose: emit the anchored document as the org profile
//! (`specs/render-backends.md`, `bk_org_subset`) and parse that profile back
//! into the claim field map the audit contract compares
//! (`specs/audit-contract.md`, `bk_audit_pairing`).
//!
//! Responsibilities: profile-gated emission — a stamp keyword line, escaped
//! verbatim text with inline `[[claim:…]]` custom links at anchor boundaries,
//! one heading and `:PROPERTIES:` drawer per claim, and an annex carrying
//! unanchored keys with their reasons; then a deterministic parser that
//! unescapes the stamp, verifies identity and profile, and rebuilds the
//! seven audited fields from headings, drawers, and inline links.
//!
//! Rationale: the profile grammar is deliberately small — no babel, no
//! tables, no export blocks, no file links — so the parser stays exact and a
//! human edit either canonicalizes away (property order, whitespace, link
//! spelling) or drifts by name. Locators ride property drawers as data; this
//! backend never renders geometry (`bk_geometry_carrier`).

use super::{claim_fields, compare_claims, Backend};
use crate::audit::{check_manifest_identity, check_profile, unparseable, DriftReport};
use crate::envelope::WeaveError;
use crate::ir::{Anchor, Ir, Unanchored};
use crate::manifest::{Claim, Manifest};
use crate::stamp::RenderStamp;
use std::collections::{BTreeMap, BTreeSet};

/// The org profile version carried by the render stamp (`bk_profile`).
pub const PROFILE_VERSION: &str = "org/1";
const BACKEND_ID: &str = "org";
const STAMP_KEYWORD: &str = "#+SUNSHINE_STAMP:";
const CLAIM_HEADING: &str = "* Claim ";
const DRAWER_OPEN: &str = ":PROPERTIES:";
const DRAWER_CLOSE: &str = ":END:";
const LINK_PREFIX: &str = "[[claim:";

/// The org backend: emission and audit over one IR.
pub struct OrgBackend;

impl Backend for OrgBackend {
    fn id(&self) -> &'static str {
        BACKEND_ID
    }

    fn profile_version(&self) -> &'static str {
        PROFILE_VERSION
    }

    fn render(&self, ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
        let mut out = String::from("#+TITLE: Sunshine anchored claims\n");
        out.push_str(STAMP_KEYWORD);
        out.push(' ');
        out.push_str(&escape_text(&stamp_json(stamp)?));
        out.push_str("\n\n");
        out.push_str(&render_body(ir));
        out.push_str("\n* Claims\n");
        for claim in &ir.manifest.claims {
            write_claim(&mut out, ir, claim);
        }
        out.push_str("\n* Claims Annex\n");
        for record in &ir.unanchored {
            write_annex(&mut out, record);
        }
        Ok(out.into_bytes())
    }

    fn audit(&self, artifact: &[u8], manifest: &Manifest) -> Result<DriftReport, WeaveError> {
        let text = std::str::from_utf8(artifact)
            .map_err(|err| unparseable(format!("artifact is not valid UTF-8: {err}")))?;
        let stamp = stamp_of(text)?;
        check_manifest_identity(&stamp.manifest_digest, manifest)?;
        check_profile(&stamp.profile_version, &[PROFILE_VERSION])?;
        Ok(compare_claims(manifest, &parse_claims(text)?))
    }
}

/// Canonical stamp JSON as UTF-8; the stamp serializer cannot fail on its own
/// field set, but refusal still beats a panic.
fn stamp_json(stamp: &RenderStamp) -> Result<String, WeaveError> {
    String::from_utf8(stamp.to_bytes()).map_err(|_| {
        WeaveError::new(
            "E_STAMP_ENCODING",
            "the render stamp did not serialize to UTF-8",
            "rebuild the stamp with render_stamp from decoded inputs",
        )
    })
}

/// Escape the documented org markup characters where they would open or close
/// emphasis, plus every backslash so escaping stays reversible.
fn escape_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (index, ch) in chars.iter().enumerate() {
        let prev = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
        let next = chars.get(index + 1).copied();
        push_text_char(&mut out, *ch, prev, next);
    }
    out
}

/// One text character with the same boundary rule [`escape_text`] applies.
fn push_text_char(out: &mut String, ch: char, prev: Option<char>, next: Option<char>) {
    if ch == '\\' || (is_markup(ch) && (boundary(prev) || boundary(next))) {
        out.push('\\');
    }
    out.push(ch);
}

/// Undo [`escape_text`]: a backslash always consumes the character after it.
fn unescape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_markup(ch: char) -> bool {
    matches!(ch, '*' | '=' | '~' | '+' | '/')
}

/// Org emphasis boundaries: line ends, whitespace, and the published
/// pre/post punctuation sets.
fn boundary(ch: Option<char>) -> bool {
    ch.map_or(true, |ch| ch.is_whitespace() || "-({'\"),.:;!?[}]".contains(ch))
}

/// Encode one drawer value: newlines, carriage returns, and boundary spaces
/// get backslash forms so a line-oriented drawer round-trips exactly.
fn encode_value(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let last = chars.len().saturating_sub(1);
    let mut out = String::with_capacity(value.len());
    for (index, ch) in chars.into_iter().enumerate() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ' ' if index == 0 || index == last => out.push_str("\\s"),
            _ => out.push(ch),
        }
    }
    out
}

fn decode_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('s') => out.push(' '),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Every anchor keyed by its end boundary, in IR order.
fn anchors_by_end(anchors: &[Anchor]) -> BTreeMap<usize, Vec<&Anchor>> {
    let mut map: BTreeMap<usize, Vec<&Anchor>> = BTreeMap::new();
    for anchor in anchors {
        map.entry(anchor.end).or_default().push(anchor);
    }
    map
}

fn inline_link(anchor: &Anchor) -> String {
    format!("[[claim:{}]]", anchor.claim_keys.join(","))
}

/// Verbatim IR text with escapes and inline links at anchor end boundaries.
fn render_body(ir: &Ir) -> String {
    let ends = anchors_by_end(&ir.anchors);
    let chars: Vec<char> = ir.text.chars().collect();
    let mut out = String::with_capacity(ir.text.len());
    let mut line_start = true;
    for (index, ch) in chars.iter().enumerate() {
        let prev = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
        let next = chars.get(index + 1).copied();
        if line_start && (*ch == '|' || *ch == '#') {
            out.push('\\');
        }
        push_text_char(&mut out, *ch, prev, next);
        line_start = *ch == '\n';
        if let Some(records) = ends.get(&(index + 1)) {
            for anchor in records {
                out.push_str(&inline_link(anchor));
            }
        }
    }
    out
}

/// The placement role and frame (IR char range) of one claim.
fn placement(ir: &Ir, key: &str) -> (&'static str, String) {
    if let Some(anchor) = ir
        .anchors
        .iter()
        .find(|anchor| anchor.claim_keys.iter().any(|candidate| candidate.as_str() == key))
    {
        return ("anchored", format!("{}-{}", anchor.start, anchor.end));
    }
    if ir.unordered.iter().any(|record| record.claim_key.as_str() == key) {
        return ("unordered", "unordered".to_string());
    }
    ("unanchored", "unanchored".to_string())
}

fn field<'a>(fields: &'a BTreeMap<String, String>, name: &str) -> &'a str {
    fields.get(name).map(String::as_str).unwrap_or("")
}

fn write_property(out: &mut String, name: &str, value: &str) {
    out.push(':');
    out.push_str(name);
    out.push_str(": ");
    out.push_str(&encode_value(value));
    out.push('\n');
}

/// One claim heading with the full drawer: frame, roles, and the seven
/// audited claim fields, locator split into its org-noter-compatible halves.
fn write_claim(out: &mut String, ir: &Ir, claim: &Claim) {
    let fields = claim_fields(claim);
    let (roles, frame) = placement(ir, &claim.claim_key);
    out.push_str("\n");
    out.push_str(CLAIM_HEADING);
    out.push_str(&escape_text(&claim.claim_key));
    out.push('\n');
    out.push_str(DRAWER_OPEN);
    out.push('\n');
    write_property(out, "CLAIM_KEY", &claim.claim_key);
    write_property(out, "FRAME", &frame);
    write_property(out, "ROLES", roles);
    write_property(out, "STATUS", field(&fields, "status"));
    write_property(out, "TEXT", field(&fields, "text"));
    write_property(out, "EVIDENCE", field(&fields, "evidence"));
    write_property(out, "LINEAGE", field(&fields, "lineage"));
    write_property(out, "LOCATOR_SCHEME", &claim.locator.scheme);
    write_property(out, "LOCATOR", &claim.locator.selector);
    write_property(out, "HEDGES", field(&fields, "hedges"));
    write_property(out, "PROVENANCE", field(&fields, "provenance"));
    out.push_str(DRAWER_CLOSE);
    out.push('\n');
}

fn write_annex(out: &mut String, record: &Unanchored) {
    out.push_str("- ");
    out.push_str(LINK_PREFIX);
    out.push_str(&record.claim_key);
    out.push_str("]] reason=");
    out.push_str(&encode_value(&record.reason));
    out.push_str(" detail=");
    match &record.detail {
        Some(detail) => out.push_str(&encode_value(detail)),
        None => out.push('-'),
    }
    out.push('\n');
}

/// Parse the stamp keyword line back into the render stamp.
fn stamp_of(artifact: &str) -> Result<RenderStamp, WeaveError> {
    let raw = artifact
        .lines()
        .find_map(|line| line.trim().strip_prefix(STAMP_KEYWORD))
        .ok_or_else(|| unparseable("artifact carries no #+SUNSHINE_STAMP: keyword line"))?;
    serde_json::from_str(&unescape_text(raw.trim()))
        .map_err(|err| unparseable(format!("render stamp is not valid JSON: {err}")))
}

/// Rebuild the observed claim records from headings, drawers, and links.
fn parse_claims(artifact: &str) -> Result<BTreeMap<String, BTreeMap<String, String>>, WeaveError> {
    let lines: Vec<&str> = artifact.lines().collect();
    let mut observed = BTreeMap::new();
    let mut drawers: BTreeSet<String> = BTreeSet::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim();
        if trimmed.starts_with(CLAIM_HEADING) {
            let (key, fields, next) = parse_drawer(&lines, index + 1)?;
            if !drawers.insert(key.clone()) {
                return Err(unparseable(format!(
                    "claim `{key}` appears in more than one property drawer"
                )));
            }
            observed.insert(key, fields);
            index = next;
            continue;
        }
        for key in inline_link_keys(trimmed) {
            observed.entry(key).or_default();
        }
        index += 1;
    }
    Ok(observed)
}

/// Parse the drawer that must immediately follow a claim heading.
fn parse_drawer(
    lines: &[&str],
    start: usize,
) -> Result<(String, BTreeMap<String, String>, usize), WeaveError> {
    if lines.get(start).map(|line| line.trim()) != Some(DRAWER_OPEN) {
        return Err(unparseable("a claim heading is not followed by :PROPERTIES:"));
    }
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, line)| line.trim() == DRAWER_CLOSE)
        .map(|(index, _)| index)
        .ok_or_else(|| unparseable("a :PROPERTIES: drawer is missing its :END:"))?;
    let mut properties = BTreeMap::new();
    for line in &lines[start + 1..end] {
        let (name, value) = read_property(line)?;
        if properties.insert(name.clone(), value).is_some() {
            return Err(unparseable(format!(
                "duplicate property `{name}` in a claim drawer"
            )));
        }
    }
    let key = properties
        .remove("CLAIM_KEY")
        .ok_or_else(|| unparseable("a claim property drawer carries no :CLAIM_KEY:"))?;
    Ok((key, claim_map(properties), end + 1))
}

fn read_property(line: &str) -> Result<(String, String), WeaveError> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix(':')
        .ok_or_else(|| unparseable(format!("malformed property line `{trimmed}`")))?;
    let (name, value) = rest
        .split_once(':')
        .ok_or_else(|| unparseable(format!("malformed property line `{trimmed}`")))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(unparseable("a property line carries an empty name"));
    }
    Ok((name.to_string(), decode_value(value.trim())))
}

/// Project drawer properties into the field vocabulary `claim_fields` uses.
fn claim_map(mut properties: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let scheme = properties.remove("LOCATOR_SCHEME").unwrap_or_default();
    let selector = properties.remove("LOCATOR").unwrap_or_default();
    BTreeMap::from([
        ("status".to_string(), take(&mut properties, "STATUS")),
        ("text".to_string(), take(&mut properties, "TEXT")),
        ("evidence".to_string(), take(&mut properties, "EVIDENCE")),
        ("lineage".to_string(), take(&mut properties, "LINEAGE")),
        ("locator".to_string(), format!("{scheme}|{selector}")),
        ("hedges".to_string(), take(&mut properties, "HEDGES")),
        (
            "provenance".to_string(),
            take(&mut properties, "PROVENANCE"),
        ),
    ])
}

fn take(properties: &mut BTreeMap<String, String>, name: &str) -> String {
    properties.remove(name).unwrap_or_default()
}

/// Every claim key bound by an inline custom link on this line.
fn inline_link_keys(line: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(LINK_PREFIX) {
        let after = &rest[start + LINK_PREFIX.len()..];
        let Some(end) = after.find("]]") else { break };
        for key in after[..end].split(',') {
            let key = key.trim();
            if !key.is_empty() {
                keys.push(key.to_string());
            }
        }
        rest = &after[end + 2..];
    }
    keys
}