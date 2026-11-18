//! HTML backend — one self-contained anchored document.
//!
//! Purpose: emit and audit `bk_html_selfcontained`: one file with no external
//! assets, visible claim markup over the anchored text, a visible annex for
//! unanchored claims, and the IR's manifest embedded as JSON.
//!
//! Responsibilities: serialize the IR deterministically with the stamp as
//! document meta and the manifest as a JSON script block; read content
//! strictly; refuse unreadable, foreign, and unknown-profile artifacts;
//! report drift through the shared comparison.
//!
//! Rationale: the embedded manifest is the claim source of truth, visible
//! markup is what a human reads, and the anchored text must agree with the
//! evidence it wraps — so disagreement is named drift.

use crate::audit::{self, check_manifest_identity, check_profile, Drift, DriftClass, DriftReport};
use crate::backends::{claim_fields, compare_claims, Backend};
use crate::envelope::WeaveError;
use crate::ir::Ir;
use crate::manifest::{Claim, EvidenceSpan, Manifest};
use crate::stamp::RenderStamp;
use std::collections::{BTreeMap, BTreeSet};

/// The profile version this backend publishes and audits.
pub const PROFILE_VERSION: &str = "html/1";
/// The format identifier the closed format set resolves to this backend.
pub const BACKEND_ID: &str = "html";
/// The document-meta name carrying the render stamp.
pub const STAMP_META: &str = "sunshine-stamp";
/// The JSON script block id carrying the manifest.
pub const MANIFEST_SCRIPT: &str = "sunshine-manifest";

/// The html backend: a self-contained emitter paired with its audit parser.
pub struct HtmlBackend;

impl Backend for HtmlBackend {
    fn id(&self) -> &'static str { BACKEND_ID }

    fn profile_version(&self) -> &'static str { PROFILE_VERSION }

    fn render(&self, ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
        emit(ir, stamp)
    }

    fn audit(&self, artifact: &[u8], manifest: &Manifest) -> Result<DriftReport, WeaveError> {
        let raw = std::str::from_utf8(artifact)
            .map_err(|err| audit::unparseable(format!("artifact is not UTF-8: {err}")))?;
        let parsed = parse(raw)?;
        let stamp_raw = parsed.stamp.as_deref().ok_or_else(|| audit::unparseable(format!("no `<meta name=\"{STAMP_META}\">` render stamp")))?;
        let stamp = serde_json::from_str::<RenderStamp>(stamp_raw)
            .map_err(|err| audit::unparseable(format!("render stamp meta is not a stamp: {err}")))?;
        if stamp.backend_id != BACKEND_ID {
            return Err(WeaveError::new(
                "E_PROFILE_UNSUPPORTED",
                format!("artifact is stamped for backend `{}`; html audits only `{BACKEND_ID}`", stamp.backend_id),
                "audit the artifact with the backend that rendered it",
            ));
        }
        check_profile(&stamp.profile_version, &[PROFILE_VERSION])?;
        check_manifest_identity(&stamp.manifest_digest, manifest)?;
        let embedded_raw = parsed.manifest.as_deref().ok_or_else(|| audit::unparseable(format!("no `{MANIFEST_SCRIPT}` script block")))?;
        let embedded = Manifest::parse_str(embedded_raw)
            .map_err(|err| audit::unparseable(format!("embedded manifest does not parse: {}", err.message)))?;
        let observed: BTreeMap<String, BTreeMap<String, String>> =
            embedded.claims.iter().map(|claim| (claim.claim_key.clone(), claim_fields(claim))).collect();
        let mut drifts = compare_claims(manifest, &observed).drifts().to_vec();
        drifts.extend(key_drifts(&embedded, &parsed));
        drifts.extend(text_drifts(&embedded, &parsed));
        Ok(DriftReport::new(drifts))
    }
}
/// Emit the anchored document as one self-contained html file.
fn emit(ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
    ir.validate()?;
    let mut doc = String::from("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    doc.push_str("<title>sunshine anchored artifact</title>\n");
    doc.push_str(&format!("<meta name=\"{STAMP_META}\" content=\"{}\">\n", escape_attr(&stamp_json(stamp)?)));
    doc.push_str(&["<script type=\"application/json\" id=\"", MANIFEST_SCRIPT, "\">"].concat());
    doc.push_str(&manifest_json(&ir.manifest)?);
    doc.push_str("</script>\n</head>\n<body>\n<main>\n<section class=\"document\">\n");
    doc.push_str(&body_markup(ir));
    doc.push_str("</section>\n");
    push_annex(&mut doc, ir);
    doc.push_str("</main>\n</body>\n</html>\n");
    Ok(doc.into_bytes())
}
/// The anchored text with every fused anchor wrapped in visible claim markup.
fn body_markup(ir: &Ir) -> String {
    let chars: Vec<char> = ir.text.chars().collect();
    let mut edges: BTreeSet<usize> = BTreeSet::from([0, chars.len()]);
    for anchor in &ir.anchors {
        edges.insert(anchor.start.min(chars.len()));
        edges.insert(anchor.end.min(chars.len()));
    }
    let mut out = String::new();
    let edges: Vec<usize> = edges.into_iter().collect();
    for pair in edges.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        for anchor in &ir.anchors {
            if anchor.start <= start && end <= anchor.end {
                keys.extend(anchor.claim_keys.iter().map(String::as_str));
            }
        }
        let text = escape_text(&chars[start..end].iter().collect::<String>());
        if keys.is_empty() {
            out.push_str(&text);
            continue;
        }
        let keys = serde_json::to_string(&keys.into_iter().collect::<Vec<_>>()).expect("claim keys serialize");
        out.push_str(&format!(
            "<span class=\"claim\" data-claim-keys=\"{}\">{text}</span>",
            escape_attr(&keys)
        ));
    }
    out
}
/// The visible annex: every claim the body does not anchor, with its reason.
fn push_annex(out: &mut String, ir: &Ir) {
    let mut items = String::new();
    for record in &ir.unordered {
        items.push_str(&annex_entry(&record.claim_key, &record.reason, Some(record.fallback.as_str())));
    }
    for record in &ir.unanchored {
        items.push_str(&annex_entry(&record.claim_key, &record.reason, record.detail.as_deref()));
    }
    out.push_str("<section class=\"annex\">\n<h2>Claims without an anchor</h2>\n");
    out.push_str(&format!("<ul class=\"annex-claims\">\n{items}</ul>\n</section>\n"));
}
/// One annex row carrying its claim key, reason, and detail visibly.
fn annex_entry(key: &str, reason: &str, detail: Option<&str>) -> String {
    let mut entry = format!(
        "<li class=\"annex-claim\" data-claim-key=\"{}\"><span class=\"annex-key\">{}</span><span class=\"annex-reason\">{}</span>",
        escape_attr(key),
        escape_text(key),
        escape_text(reason)
    );
    if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
        entry.push_str(&format!("<span class=\"annex-detail\">{}</span>", escape_text(detail)));
    }
    entry.push_str("</li>\n");
    entry
}
/// The stamp's canonical JSON: the same bytes it publishes, as a string.
fn stamp_json(stamp: &RenderStamp) -> Result<String, WeaveError> {
    serde_json::to_string(stamp).map_err(|err| {
        WeaveError::new("E_STAMP_INVALID", format!("render stamp does not serialize: {err}"), "build the stamp through stamp::render_stamp")
    })
}
/// Script-safe manifest JSON: `<` is escaped, so no payload ends the block.
fn manifest_json(manifest: &Manifest) -> Result<String, WeaveError> {
    let raw = serde_json::to_string(manifest).map_err(|err| {
        WeaveError::new("E_MANIFEST_SERIALIZE", format!("manifest does not serialize: {err}"), "render from a strictly parsed manifest")
    })?;
    Ok(raw.replace('<', "\\u003c"))
}
/// Escape text content; `&` first so the emitted entities survive.
fn escape_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}
/// Escape an attribute value, quotes included.
fn escape_attr(raw: &str) -> String {
    escape_text(raw).replace('"', "&quot;").replace('\'', "&#39;")
}
/// Decode the entities this profile emits, leaving anything else literal.
fn decode_entities(raw: &str) -> String {
    const NAMED: [(&str, &str); 6] = [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
    ];
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        match NAMED.iter().find(|(pattern, _)| tail.starts_with(pattern)) {
            Some((pattern, value)) => {
                out.push_str(value);
                rest = &tail[pattern.len()..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Claim-set drift: markup and the embedded manifest name the same claims.
fn key_drifts(embedded: &Manifest, parsed: &Parsed) -> Vec<Drift> {
    let expected: BTreeSet<&str> = embedded.claims.iter().map(|claim| claim.claim_key.as_str()).collect();
    let mut visible: BTreeSet<String> = parsed.spans.iter().flat_map(|(keys, _)| keys.iter().cloned()).collect();
    visible.extend(parsed.annex.iter().cloned());
    let mut drifts = Vec::new();
    for key in &expected {
        if !visible.contains(*key) {
            drifts.push(set_drift(key, "present", "absent", DriftClass::AbsentClaim));
        }
    }
    for key in &visible {
        if !expected.contains(key.as_str()) {
            drifts.push(set_drift(key, "absent", "present", DriftClass::AddedClaim));
        }
    }
    drifts
}

/// One claim-set drift: the record exists on one side of the markup only.
fn set_drift(key: &str, expected: &str, actual: &str, class: DriftClass) -> Drift {
    Drift {
        claim_key: key.to_string(),
        field: "claim".to_string(),
        expected: expected.to_string(),
        actual: actual.to_string(),
        class,
    }
}

/// The visible span must match the claim's evidence under the whitespace rule.
fn text_drifts(embedded: &Manifest, parsed: &Parsed) -> Vec<Drift> {
    let visible = visible_texts(parsed);
    let mut drifts = Vec::new();
    for (key, text) in visible {
        let Some(claim) = embedded.claims.iter().find(|claim| claim.claim_key == key) else {
            continue;
        };
        if let Some(drift) = span_drift(claim, &text) {
            drifts.push(drift);
        }
    }
    drifts
}

/// Concatenate every visible chunk carrying the key, in emission order.
fn visible_texts(parsed: &Parsed) -> BTreeMap<String, String> {
    let mut visible: BTreeMap<String, String> = BTreeMap::new();
    for (keys, chunk) in &parsed.spans {
        for key in keys {
            visible.entry(key.clone()).or_default().push_str(chunk);
        }
    }
    visible
}

/// A drift when the visible evidence no longer matches the manifest's span.
fn span_drift(claim: &Claim, text: &str) -> Option<Drift> {
    let (expected, actual) = match &claim.evidence_span {
        EvidenceSpan::Present { episode_id, text: span }
            if !span.split_whitespace().eq(text.split_whitespace()) =>
        {
            (format!("present|{episode_id}|{span}"), format!("present|{episode_id}|{text}"))
        }
        EvidenceSpan::Present { .. } => return None,
        EvidenceSpan::Absent { reason } => (format!("absent|{reason}"), format!("present|{reason}|{text}")),
    };
    Some(Drift {
        claim_key: claim.claim_key.clone(),
        field: "evidence".to_string(),
        expected,
        actual,
        class: DriftClass::MutatedSpan,
    })
}

/// The parsed artifact: stamp meta, embedded manifest, claim markup, annex.
#[derive(Default)]
struct Parsed {
    stamp: Option<String>,
    manifest: Option<String>,
    spans: Vec<(Vec<String>, String)>,
    annex: BTreeSet<String>,
}

/// One html tag's attributes, order-insensitive, and its end offset.
struct Tag {
    attrs: BTreeMap<String, String>,
    end: usize,
}

/// Read the stamp meta, manifest script body, claim spans, and annex keys.
/// Only text inside claim spans is interpreted; presentation is not.
fn parse(raw: &str) -> Result<Parsed, WeaveError> {
    let stamp = match raw.find(&format!("name=\"{STAMP_META}\"")) {
        Some(at) => tag_around(raw, at)?.attrs.get("content").cloned(),
        None => None,
    };
    let manifest = match raw.find(&format!("id=\"{MANIFEST_SCRIPT}\"")) {
        Some(at) => {
            let tag = tag_around(raw, at)?;
            let close = raw[tag.end..].find("</script").map(|offset| tag.end + offset);
            let close = close.ok_or_else(|| audit::unparseable("a script block is not closed"))?;
            Some(raw[tag.end..close].to_string())
        }
        None => None,
    };
    let (spans, annex) = markup(raw)?;
    Ok(Parsed { stamp, manifest, spans, annex })
}

/// Every visible claim span and annex claim key, found by attribute name.
fn markup(raw: &str) -> Result<(Vec<(Vec<String>, String)>, BTreeSet<String>), WeaveError> {
    const PREFIX: &str = "data-claim-";
    let mut spans = Vec::new();
    let mut annex = BTreeSet::new();
    let mut from = 0usize;
    while let Some(offset) = raw[from..].find(PREFIX) {
        let at = from + offset;
        from = at + PREFIX.len();
        let tag = tag_around(raw, at)?;
        if let Some(keys) = tag.attrs.get("data-claim-keys") {
            let close = raw[tag.end..].find("</span>").map(|offset| tag.end + offset);
            let close = close.ok_or_else(|| audit::unparseable("a claim span is not closed"))?;
            let keys = serde_json::from_str(keys)
                .map_err(|err| audit::unparseable(format!("`data-claim-keys` is not a key list: {err}")))?;
            spans.push((keys, decode_entities(&raw[tag.end..close])));
            from = close + "</span>".len();
        } else if let Some(key) = tag.attrs.get("data-claim-key") {
            annex.insert(key.clone());
        }
    }
    Ok((spans, annex))
}

/// The tag containing `at`, ignoring `>` inside quoted values.
fn tag_around(raw: &str, at: usize) -> Result<Tag, WeaveError> {
    let open = raw[..at].rfind('<').ok_or_else(|| audit::unparseable("markup sits outside any tag"))?;
    let mut quote: Option<char> = None;
    let mut close = None;
    for (offset, ch) in raw[open..].char_indices() {
        match (quote, ch) {
            (Some(open_quote), _) if ch == open_quote => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(ch),
            (None, '>') => {
                close = Some(open + offset);
                break;
            }
            (None, _) => {}
        }
    }
    let close = close.ok_or_else(|| audit::unparseable("a tag is not closed"))?;
    let body = raw[open + 1..close].trim_start_matches('/').trim();
    let split = body.find(|ch: char| ch.is_whitespace() || ch == '/').unwrap_or(body.len());
    Ok(Tag { attrs: attributes(&body[split..])?, end: close + 1 })
}

/// Parse attribute pairs in any order; a value may be quoted or bare.
fn attributes(raw: &str) -> Result<BTreeMap<String, String>, WeaveError> {
    let mut attrs = BTreeMap::new();
    let mut rest = raw;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with('/') {
            break;
        }
        let split = rest.find(|ch: char| ch.is_whitespace() || ch == '=' || ch == '/').unwrap_or(rest.len());
        let name = rest[..split].to_ascii_lowercase();
        rest = rest[split..].trim_start();
        let Some(value) = rest.strip_prefix('=') else {
            attrs.insert(name, String::new());
            continue;
        };
        let (parsed_value, used) = attribute_value(value.trim_start())?;
        attrs.insert(name, parsed_value);
        rest = &value.trim_start()[used..];
    }
    Ok(attrs)
}

/// One attribute value: a quoted body (with its quotes) or a bare run.
fn attribute_value(tail: &str) -> Result<(String, usize), WeaveError> {
    match tail.chars().next().filter(|ch| *ch == '"' || *ch == '\'') {
        Some(quote) => {
            let body = &tail[quote.len_utf8()..];
            let close = body.find(quote);
            let close = close.ok_or_else(|| audit::unparseable("a quoted attribute value is not closed"))?;
            Ok((decode_entities(&body[..close]), quote.len_utf8() + close + quote.len_utf8()))
        }
        None => {
            let used = tail.find(|ch: char| ch.is_whitespace() || ch == '/').unwrap_or(tail.len());
            Ok((decode_entities(&tail[..used]), used))
        }
    }
}