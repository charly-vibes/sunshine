//! The pdf/1 audit parser — strict read-back of exactly the published layout.
//!
//! Purpose: parse an artifact the emitter could have written, verify it is
//! byte-honest pdf/1, and hand `compare_claims` the observed claim fields
//! (`render.backends.bk_audit_pairing`). The observed-field map itself is
//! built in the backend root.
//!
//! Responsibilities: verify every xref offset against the bytes it names (the
//! byte-identity proof), extract each object, read the stamp from the XMP,
//! read `manifest.json` through [`Manifest::parse_str`], read page-1 content
//! lines back and invert every highlight rect through the published formula,
//! collect annotations per claim key, and read the annex records; refuse
//! anything malformed or truncated via [`unparseable`].
//!
//! Rationale: pdf/1 is a fixed-shape profile, so the parser leans on the
//! published object order (1 catalog, 2 pages, 3 page dict, 4 content stream)
//! and refuses deviation instead of guessing. The embedded manifest is the
//! *observed* record — its stale digest must not refuse the audit, or a
//! mutated manifest would be unreportable rather than named drift.

use super::emit::HEADER;
use super::layout::{self, CHAR_ADVANCE, DESCENT, FIRST_BASELINE, LEADING, MARGIN};
use super::{observed, xmp_field, BACKEND_ID, PROFILE_VERSION};
use crate::audit::{check_manifest_identity, check_profile, unparseable, DriftReport};
use crate::backends::compare_claims;
use crate::envelope::WeaveError;
use crate::manifest::Manifest;
use std::collections::BTreeMap;

/// Claim keys mapped to the char ranges their highlights claim.
type Ranges = BTreeMap<String, Vec<(usize, usize, usize)>>;

/// One highlight annotation: `/Contents` keys, `/Rect`, and the claimed range.
#[derive(Debug)]
pub struct Highlight {
    pub claim_keys: Vec<String>,
    pub rect: [f64; 4],
    pub range: (usize, usize, usize),
}
/// Extracted object bodies (dict plus stream), keyed by object number.
struct Parsed {
    bodies: Vec<String>,
}
/// Audit the artifact: refusals for anything unreadable, drift otherwise.
pub fn audit(artifact: &[u8], manifest: &Manifest) -> Result<DriftReport, WeaveError> {
    let parsed = read(artifact)?;
    let xmp = xmp_of(&parsed)?;
    let field = |n: &str| xmp_field(&xmp, n).ok_or_else(|| unparseable(format!("xmp lacks {n}")));
    for (name, expected) in [("tool", "sunshine"), ("backend_id", BACKEND_ID)] {
        if field(name)? != expected {
            return Err(unparseable(format!(
                "xmp {name} `{}`; not a {expected} {PROFILE_VERSION} artifact",
                field(name)?
            )));
        }
    }
    check_manifest_identity(&field("manifest_digest")?, manifest)?;
    check_profile(&field("profile_version")?, &[PROFILE_VERSION])?;
    let carried = Manifest::parse_str(&embedded_payload(&parsed)?).map_err(|err| {
        unparseable(format!("the embedded manifest.json does not parse: {}", err.message))
    })?;
    let lines = content_lines(&parsed, 3)?;
    let claimed = claimed_ranges(&parsed, &lines)?;
    let annex = annex_records(&parsed)?;
    Ok(compare_claims(manifest, &observed(&carried, &claimed, &lines, &annex)))
}

/// Every highlight annotation, in the emitter's published order.
pub fn highlights(artifact: &[u8]) -> Result<Vec<Highlight>, WeaveError> {
    let parsed = read(artifact)?;
    let lines = content_lines(&parsed, 3)?;
    let mut found = Vec::new();
    for number in annot_refs(&parsed)? {
        found.push(annotation(parsed.body(number)?, &lines)?);
    }
    Ok(found)
}

/// The page-1 content stream payload, verbatim.
pub fn page_content_stream(artifact: &[u8]) -> Result<Vec<u8>, WeaveError> {
    let parsed = read(artifact)?;
    let stream = parsed.body(ref_after(parsed.body(3)?, "/Contents")?)?;
    Ok(stream_payload(stream)?.1.into_bytes())
}

/// The `manifest.json` attachment payload.
pub fn embedded_manifest_json(artifact: &[u8]) -> Result<String, WeaveError> {
    embedded_payload(&read(artifact)?)
}

/// The XMP metadata payload.
pub fn xmp(artifact: &[u8]) -> Result<String, WeaveError> {
    xmp_of(&read(artifact)?)
}

/// The annex page's wrapped lines; empty when no annex page exists.
pub fn annex_lines(artifact: &[u8]) -> Result<Vec<String>, WeaveError> {
    let parsed = read(artifact)?;
    Ok(match annex_page_num(&parsed)? {
        Some(number) => content_lines(&parsed, number)?,
        None => Vec::new(),
    })
}

fn read(artifact: &[u8]) -> Result<Parsed, WeaveError> {
    let body = artifact
        .strip_prefix(HEADER)
        .ok_or_else(|| unparseable("artifact does not start with the pdf/1 header"))?;
    let text = std::str::from_utf8(body)
        .map_err(|err| unparseable(format!("artifact body is not UTF-8: {err}")))?;
    let (size, offsets) = xref_table(text)?;
    let mut bodies = vec![String::new()];
    for number in 1..size {
        bodies.push(object_at(text, number, offsets[number])?);
    }
    Ok(Parsed { bodies })
}

/// Parse the xref table; entry digits start right after the 9-byte keyword.
fn xref_table(text: &str) -> Result<(usize, Vec<usize>), WeaveError> {
    let marker = text.rfind("startxref").ok_or_else(|| unparseable("no startxref; truncated"))?;
    // The trailer is a fixed tail in pdf/1: startxref, the offset digits,
    // and the EOF marker. Anything missing is a truncated artifact.
    let tail = &text[marker..];
    if !tail.ends_with("%%EOF\n") {
        return Err(unparseable("trailer is truncated: the artifact must end with `%%EOF`"));
    }
    let declared = digit_run(&text[marker + 9..])
        .ok_or_else(|| unparseable("startxref names no offset"))?;
    let at = declared.checked_sub(HEADER.len()).unwrap_or(usize::MAX);
    let table = text.get(at..).ok_or_else(|| unparseable("startxref byte is out of range"))?;
    let table = table.strip_prefix("xref\n").ok_or_else(|| unparseable("startxref misses xref"))?;
    let (header, entries) = table.split_once('\n').ok_or_else(|| unparseable("xref truncated"))?;
    let size = header.split_whitespace().nth(1).and_then(|n| n.parse().ok())
        .ok_or_else(|| unparseable("xref header names no size"))?;
    let mut offsets = vec![0usize];
    for index in 1..size {
        let entry = entries.get(index * 20..index * 20 + 20)
            .ok_or_else(|| unparseable("xref table is short"))?;
        offsets.push(xref_offset(entry, index)?);
    }
    Ok((size, offsets))
}

fn xref_offset(entry: &str, index: usize) -> Result<usize, WeaveError> {
    let malformed = || unparseable(format!("xref entry {index} is malformed"));
    if !entry.is_ascii() || !entry[16..].starts_with(" n \n") {
        return Err(malformed());
    }
    entry[..10].parse::<usize>().map_err(|_| malformed())
}

fn object_at(text: &str, number: usize, offset: usize) -> Result<String, WeaveError> {
    let at = offset.checked_sub(HEADER.len()).unwrap_or(usize::MAX);
    let rest = text
        .get(at..)
        .ok_or_else(|| unparseable(format!("object {number}'s xref byte is out of range")))?;
    let head = format!("{number} 0 obj");
    if !rest.strip_prefix(&head).is_some_and(|rest| rest.starts_with('\n')) {
        return Err(unparseable(format!(
            "xref names object {number} at byte {offset}, which does not hold it"
        )));
    }
    let body = &rest[head.len() + 1..];
    let end = body
        .find("\nendobj")
        .ok_or_else(|| unparseable(format!("object {number} has no endobj")))?;
    Ok(body[..end].to_string())
}

impl Parsed {
    /// The raw dict(+stream) of object `number`.
    fn body(&self, number: usize) -> Result<&str, WeaveError> {
        self.bodies.get(number).filter(|body| !body.is_empty()).map(String::as_str)
            .ok_or_else(|| unparseable(format!("object {number} is missing from the artifact")))
    }
}

fn stream_payload(body: &str) -> Result<(String, String), WeaveError> {
    let at = body.find("\nstream\n").ok_or_else(|| unparseable("stream object has no stream"))?;
    let payload = &body[at + 8..];
    let end = payload.rfind("\nendstream").ok_or_else(|| unparseable("stream has no endstream"))?;
    let payload = payload[..end].to_string();
    let declared = digit_run(body[..at].split("/Length").nth(1).unwrap_or(""))
        .ok_or_else(|| unparseable("stream dict carries no /Length"))?;
    if declared != payload.len() {
        return Err(unparseable(format!(
            "stream dict declares /Length {declared} but carries {} bytes",
            payload.len()
        )));
    }
    Ok((body[..at].to_string(), payload))
}

fn after<'a>(text: &'a str, needle: &str) -> Result<&'a str, WeaveError> {
    text.find(needle)
        .map(|at| &text[at + needle.len()..])
        .ok_or_else(|| unparseable(format!("dict carries no {needle}")))
}

fn digit_run(text: &str) -> Option<usize> {
    text.chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// The first `N 0 R` reference after `needle`, as an object number.
fn ref_after(text: &str, needle: &str) -> Result<usize, WeaveError> {
    digit_run(after(text, needle)?)
        .ok_or_else(|| unparseable(format!("{needle} is not a reference")))
}

fn array_after(text: &str, needle: &str) -> Result<String, WeaveError> {
    let rest = after(text, needle)?;
    let open = rest.find('[').ok_or_else(|| unparseable(format!("{needle} names no array")))?;
    let inner = &rest[open + 1..];
    let close = inner
        .find(']')
        .ok_or_else(|| unparseable(format!("{needle} array is unterminated")))?;
    Ok(inner[..close].to_string())
}

fn refs_in(inner: &str) -> Vec<usize> {
    inner
        .split(" 0 R")
        .filter_map(|part| part.split_whitespace().next_back()?.parse().ok())
        .collect()
}

fn literal_after(text: &str, needle: &str) -> Result<String, WeaveError> {
    let rest = after(text, needle)?;
    let open = rest.find('(').ok_or_else(|| unparseable(format!("{needle} names no literal")))?;
    let inner = &rest[open + 1..];
    let close = string_close(inner)
        .ok_or_else(|| unparseable(format!("{needle} literal is unterminated")))?;
    unescape(&inner[..close])
}

fn string_close(inner: &str) -> Option<usize> {
    let mut characters = inner.char_indices();
    while let Some((at, character)) = characters.next() {
        match character {
            '\\' => { characters.next(); }
            ')' => return Some(at),
            _ => {}
        }
    }
    None
}

/// Read one page's content stream back through the published operators.
fn content_lines(parsed: &Parsed, page: usize) -> Result<Vec<String>, WeaveError> {
    let dict = parsed.body(page)?;
    let stream = parsed.body(ref_after(dict, "/Contents")?)?;
    text_lines(&stream_payload(stream)?.1)
}

/// Scan the payload; literals are consumed escape-aware, so raw newlines
/// inside a literal never split it.
fn text_lines(payload: &str) -> Result<Vec<String>, WeaveError> {
    let mut lines = Vec::new();
    let mut rest = payload;
    'scan: while !rest.is_empty() {
        for token in ["BT\n", "/F1 10 Tf\n", "12 TL\n", "36 756 Td\n", "T*\n", "ET\n"] {
            if let Some(next) = rest.strip_prefix(token) {
                rest = next;
                continue 'scan;
            }
        }
        let (line, next) = literal_line(rest)?;
        lines.push(line);
        rest = next;
    }
    Ok(lines)
}

fn literal_line(rest: &str) -> Result<(String, &str), WeaveError> {
    let inner = rest
        .strip_prefix('(')
        .ok_or_else(|| unparseable("content stream is not a pdf/1 literal"))?;
    let close = string_close(inner).ok_or_else(|| unparseable("literal string is unterminated"))?;
    let after = inner[close + 1..]
        .strip_prefix(" Tj\n")
        .ok_or_else(|| unparseable("literal is not a pdf/1 Tj step"))?;
    Ok((unescape(&inner[..close])?, after))
}

fn unescape(raw: &str) -> Result<String, WeaveError> {
    let mut out = String::new();
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some(escaped @ ('\\' | '(' | ')')) => out.push(escaped),
                _ => return Err(unparseable("an escape pdf/1 never writes")),
            },
            other => out.push(other),
        }
    }
    Ok(out)
}

fn annot_refs(parsed: &Parsed) -> Result<Vec<usize>, WeaveError> {
    let page = parsed.body(3)?;
    if !page.contains("/Annots") {
        return Ok(Vec::new());
    }
    Ok(refs_in(&array_after(page, "/Annots")?))
}

fn annotation(body: &str, lines: &[String]) -> Result<Highlight, WeaveError> {
    if !body.contains("/Subtype /Highlight") { return Err(unparseable("not a /Highlight")); }
    if !body.contains("/F 4") { return Err(unparseable("annotation lacks the /F 4 flag")); }
    let rect = rect_of(body)?;
    let contents = literal_after(body, "/Contents")?;
    if contents.is_empty() { return Err(unparseable("annotation carries no claim keys")); }
    let range = claimed_range(rect, lines)?;
    let claim_keys = contents.split_whitespace().map(String::from).collect();
    Ok(Highlight { claim_keys, rect, range })
}

fn rect_of(body: &str) -> Result<[f64; 4], WeaveError> {
    let rect_array = array_after(body, "/Rect")?;
    let mut numbers = rect_array.split_whitespace();
    let mut rect = [0.0; 4];
    for slot in &mut rect {
        *slot = numbers.next().and_then(|value| value.parse().ok())
            .ok_or_else(|| unparseable("annotation /Rect is not four numbers"))?;
    }
    Ok(rect)
}

/// Invert a rect through the published formula and verify it round-trips.
fn claimed_range(rect: [f64; 4], lines: &[String]) -> Result<(usize, usize, usize), WeaveError> {
    let to_char = |value: f64| (value / CHAR_ADVANCE).round() as usize;
    let line = ((FIRST_BASELINE - DESCENT - rect[1]) / LEADING).round() as usize;
    let (start, end) = (to_char(rect[0] - MARGIN), to_char(rect[2] - MARGIN));
    if layout::line_rect(line, start, end) != rect {
        return Err(unparseable(format!(
            "annotation rect {rect:?} does not match the published layout formula"
        )));
    }
    let width = lines.get(line).map(|line| line.chars().count())
        .ok_or_else(|| unparseable("annotation names a line the page does not carry"))?;
    if start >= end || end > width {
        return Err(unparseable(format!(
            "annotation range {start}..{end} is empty or off its {width}-char line"
        )));
    }
    Ok((line, start, end))
}

fn claimed_ranges(parsed: &Parsed, lines: &[String]) -> Result<Ranges, WeaveError> {
    let mut claimed = Ranges::new();
    for number in annot_refs(parsed)? {
        let highlight = annotation(parsed.body(number)?, lines)?;
        for key in &highlight.claim_keys {
            claimed.entry(key.clone()).or_default().push(highlight.range);
        }
    }
    for ranges in claimed.values_mut() { ranges.sort(); }
    Ok(claimed)
}

fn xmp_of(parsed: &Parsed) -> Result<String, WeaveError> {
    let catalog = parsed.body(1)?;
    let metadata = parsed.body(ref_after(catalog, "/Metadata")?)?;
    Ok(stream_payload(metadata)?.1)
}

fn embedded_payload(parsed: &Parsed) -> Result<String, WeaveError> {
    let catalog = parsed.body(1)?;
    let names = parsed.body(ref_after(catalog, "/Names")?)?;
    let filespec = parsed.body(ref_after(names, "(manifest.json)")?)?;
    let ef = filespec.find("/EF").ok_or_else(|| unparseable("filespec carries no /EF"))?;
    let file = parsed.body(ref_after(&filespec[ef..], "/F")?)?;
    Ok(stream_payload(file)?.1)
}

fn annex_page_num(parsed: &Parsed) -> Result<Option<usize>, WeaveError> {
    let kids = refs_in(&array_after(parsed.body(2)?, "/Kids")?);
    match kids.as_slice() {
        [_, annex] => Ok(Some(*annex)),
        [_] => Ok(None),
        _ => Err(unparseable("pages tree carries unexpected kids")),
    }
}

fn annex_records(parsed: &Parsed) -> Result<Vec<String>, WeaveError> {
    match annex_page_num(parsed)? {
        Some(number) => {
            Ok(content_lines(parsed, number)?.concat().split('\n').map(String::from).collect())
        }
        None => Ok(Vec::new()),
    }
}
