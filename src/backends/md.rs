//! Markdown backend: pandoc spans and the commonmark flavor.
//!
//! Purpose: emit and audit the md profile (`render.backends.bk_md_spans`).
//! Responsibilities: write the stamp and claim registry, bind anchors as
//! pandoc spans or commonmark comments, list the annexes, and parse the
//! claims section back into the field map `compare_claims` audits.
//! Rationale: frontmatter is the machine-readable half and the body stays
//! legible (`bk_degrade`); both flavors carry identical claim fields.

use super::{claim_fields, compare_claims, Backend, AUDIT_FIELDS};
use crate::audit::{self, DriftReport};
use crate::envelope::WeaveError;
use crate::ir::{Anchor, Ir};
use crate::manifest::Claim;
use crate::stamp::RenderStamp;
use std::collections::{BTreeMap, BTreeSet};

/// The profile version stamped into every md artifact.
pub const PROFILE_VERSION: &str = "md/1";
const STAMP_FIELDS: [&str; 7] = [
    "manifest_digest",
    "descriptor_id",
    "descriptor_version",
    "tool",
    "tool_version",
    "backend_id",
    "profile_version",
];

/// How claim bindings are written: pandoc spans (default) or html comments.
/// Both flavors write the same claims-section fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// `[text]{.claim key="k1 k2"}`.
    Pandoc,
    /// `<!-- claim: k1 k2 -->text`.
    Commonmark,
}

impl Flavor {
    fn name(self) -> &'static str {
        match self {
            Self::Pandoc => "pandoc",
            Self::Commonmark => "commonmark",
        }
    }

    fn parse(raw: &str) -> Result<Self, WeaveError> {
        match raw {
            "pandoc" => Ok(Self::Pandoc),
            "commonmark" => Ok(Self::Commonmark),
            other => Err(audit::unparseable(format!(
                "frontmatter names unknown md flavor `{other}`; supported: pandoc, commonmark"
            ))),
        }
    }
}

/// The md backend; every render input is a parameter.
pub struct MdBackend;

impl Backend for MdBackend {
    fn id(&self) -> &'static str {
        "md"
    }

    fn profile_version(&self) -> &'static str {
        PROFILE_VERSION
    }

    fn render(&self, ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
        self.render_as(ir, stamp, Flavor::Pandoc)
    }

    fn audit(&self, artifact: &[u8], manifest: &crate::manifest::Manifest) -> Result<DriftReport, WeaveError> {
        let (front, body) = parse_sections(artifact)?;
        let stamp = parse_frontmatter(&front)?;
        audit::check_manifest_identity(&stamp.manifest_digest, manifest)?;
        audit::check_profile(&stamp.profile_version, &[PROFILE_VERSION])?;
        Ok(compare_claims(manifest, &observed(&parse_claims_section(&body)?)?))
    }
}

impl MdBackend {
    /// Emit in the selected flavor; the trait's `render` is the pandoc default.
    pub fn render_as(&self, ir: &Ir, stamp: &RenderStamp, flavor: Flavor) -> Result<Vec<u8>, WeaveError> {
        ir.validate()?;
        let mut out = String::from("---\n");
        out.push_str(&frontmatter(ir, stamp, flavor));
        out.push_str("---\n\n");
        out.push_str(&emit_anchored(&ir.text, &ir.anchors, flavor));
        out.push_str("\n\n");
        out.push_str(&annex(ir));
        out.push('\n');
        out.push_str(&claims_section(&ir.manifest.claims));
        Ok(out.into_bytes())
    }

    /// Read the render stamp back from an artifact without auditing it.
    pub fn read_stamp(artifact: &[u8]) -> Result<RenderStamp, WeaveError> {
        parse_frontmatter(&parse_sections(artifact)?.0)
    }
}

/// Frontmatter: flavor, the stamp, and the claim-key registry. Fields live in
/// the body claims section.
fn frontmatter(ir: &Ir, stamp: &RenderStamp, flavor: Flavor) -> String {
    let mut out = format!("flavor: {}\nstamp:\n", json_value(flavor.name()));
    let fields = [
        ("manifest_digest", &stamp.manifest_digest),
        ("descriptor_id", &stamp.descriptor_id),
        ("descriptor_version", &stamp.descriptor_version),
        ("tool", &stamp.tool),
        ("tool_version", &stamp.tool_version),
        ("backend_id", &stamp.backend_id),
        ("profile_version", &stamp.profile_version),
    ];
    for (name, value) in fields {
        out.push_str(&format!("  {name}: {}\n", json_value(value)));
    }
    if ir.manifest.claims.is_empty() {
        out.push_str("claims: []\n");
        return out;
    }
    out.push_str("claims:\n");
    for claim in &ir.manifest.claims {
        out.push_str(&format!("  - claim_key: {}\n", json_value(&claim.claim_key)));
    }
    out
}

/// Bind each segment between anchor boundaries to every key covering it.
fn emit_anchored(text: &str, anchors: &[Anchor], flavor: Flavor) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut bounds: BTreeSet<usize> = BTreeSet::from([0, chars.len()]);
    for anchor in anchors {
        bounds.insert(anchor.start);
        bounds.insert(anchor.end);
    }
    let bounds: Vec<usize> = bounds.into_iter().collect();
    let mut out = String::new();
    for pair in bounds.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let keys: BTreeSet<&str> = anchors
            .iter()
            .filter(|anchor| anchor.start <= start && end <= anchor.end)
            .flat_map(|anchor| anchor.claim_keys.iter().map(String::as_str))
            .collect();
        let segment: String = chars[start..end].iter().collect();
        out.push_str(&bind(&segment, &keys, flavor));
    }
    out
}

/// One segment with its binding: a pandoc span or a leading comment.
fn bind(segment: &str, keys: &BTreeSet<&str>, flavor: Flavor) -> String {
    if keys.is_empty() {
        return segment.to_string();
    }
    let keys = keys.iter().copied().collect::<Vec<_>>().join(" ");
    match flavor {
        Flavor::Pandoc => format!("[{segment}]{{.claim key=\"{keys}\"}}"),
        Flavor::Commonmark => format!("<!-- claim: {keys} -->{segment}"),
    }
}

/// The unanchored (key, reason, detail) and unordered (fallback) annexes.
fn annex(ir: &Ir) -> String {
    let mut out = String::from("## Unanchored claims\n\n");
    for claim in &ir.unanchored {
        let detail = claim.detail.as_deref().unwrap_or("");
        out.push_str(&format!("- `{}` — `{}` — {detail}\n", claim.claim_key, claim.reason));
    }
    out.push_str("\n## Unordered claims\n\n");
    for claim in &ir.unordered {
        out.push_str(&format!(
            "- `{}` — `{}` — fallback: {}\n",
            claim.claim_key, claim.reason, claim.fallback
        ));
    }
    out
}

/// Every published claim field, JSON-quoted so arbitrary text parses back.
fn claims_section(claims: &[Claim]) -> String {
    let mut out = String::from("## Claims\n\n");
    for claim in claims {
        out.push_str(&format!("### `{}`\n\n", claim.claim_key));
        let fields = claim_fields(claim);
        for field in AUDIT_FIELDS {
            let value = fields.get(field).map(String::as_str).unwrap_or("");
            out.push_str(&format!("- {field}: {}\n", json_value(value)));
        }
        out.push('\n');
    }
    out
}

/// A JSON string value; string serialization is infallible.
fn json_value(value: &str) -> String {
    serde_json::to_string(value).expect("a string always serializes as a JSON string")
}

/// Parse the artifact's two halves: frontmatter skeleton and body lines; an
/// unreadable artifact refuses as unparseable, never as a drift report.
fn parse_sections(artifact: &[u8]) -> Result<(Vec<&str>, Vec<&str>), WeaveError> {
    let text = std::str::from_utf8(artifact)
        .map_err(|err| audit::unparseable(format!("artifact is not UTF-8: {err}")))?;
    artifact_sections(text)
}

/// Split the artifact at its `---` fences: frontmatter and body lines.
fn artifact_sections(text: &str) -> Result<(Vec<&str>, Vec<&str>), WeaveError> {
    let mut lines = text.lines();
    let first = loop {
        match lines.next() {
            Some(line) if line.trim().is_empty() => continue,
            Some(line) => break line,
            None => return Err(audit::unparseable("artifact is empty")),
        }
    };
    if first.trim() != "---" {
        return Err(audit::unparseable("artifact does not open with a frontmatter fence"));
    }
    let mut front = Vec::new();
    loop {
        match lines.next() {
            Some(line) if line.trim() == "---" => return Ok((front, lines.collect())),
            Some(line) => front.push(line),
            None => return Err(audit::unparseable("frontmatter is not closed by `---`")),
        }
    }
}

/// Parse the stamp skeleton and claim registry; keys decide, not indentation.
fn parse_frontmatter(lines: &[&str]) -> Result<RenderStamp, WeaveError> {
    let mut flavor = None;
    let mut stamp = BTreeMap::new();
    let mut stamp_seen = false;
    let mut claims_seen = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = split_entry(trimmed) else {
            continue;
        };
        match key {
            "flavor" => flavor = Some(Flavor::parse(&decode(value)?)?),
            "stamp" => stamp_seen = true,
            "claims" => claims_seen = true,
            field if STAMP_FIELDS.contains(&field) => {
                stamp.insert(field.to_string(), decode(value)?);
            }
            _ => {}
        }
    }
    check_skeleton(flavor, stamp_seen, claims_seen)?;
    build_stamp(&stamp)
}

/// Refuse a missing flavor, stamp block, or claim registry.
fn check_skeleton(
    flavor: Option<Flavor>,
    stamp_seen: bool,
    claims_seen: bool,
) -> Result<(), WeaveError> {
    flavor.ok_or_else(|| audit::unparseable("frontmatter lacks a flavor"))?;
    if !stamp_seen {
        return Err(audit::unparseable("frontmatter lacks a render stamp"));
    }
    if !claims_seen {
        return Err(audit::unparseable("frontmatter lacks a claim registry"));
    }
    Ok(())
}

fn build_stamp(stamp: &BTreeMap<String, String>) -> Result<RenderStamp, WeaveError> {
    Ok(RenderStamp {
        manifest_digest: stamp_field(stamp, "manifest_digest")?,
        descriptor_id: stamp_field(stamp, "descriptor_id")?,
        descriptor_version: stamp_field(stamp, "descriptor_version")?,
        tool: stamp_field(stamp, "tool")?,
        tool_version: stamp_field(stamp, "tool_version")?,
        backend_id: stamp_field(stamp, "backend_id")?,
        profile_version: stamp_field(stamp, "profile_version")?,
    })
}

fn stamp_field(stamp: &BTreeMap<String, String>, name: &str) -> Result<String, WeaveError> {
    stamp
        .get(name)
        .cloned()
        .ok_or_else(|| audit::unparseable(format!("render stamp lacks the `{name}` field")))
}

/// Parse the body claims section into one field map per claim heading.
fn parse_claims_section(lines: &[&str]) -> Result<Vec<BTreeMap<String, String>>, WeaveError> {
    let mut found = false;
    let mut records: Vec<BTreeMap<String, String>> = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "## Claims" {
            found = true;
            continue;
        }
        if !found {
            continue;
        }
        if trimmed.starts_with("## ") {
            break;
        }
        claim_line(&mut records, trimmed)?;
    }
    if !found {
        return Err(audit::unparseable("artifact lacks a claims section"));
    }
    Ok(records)
}

/// One claims-section line: a claim heading or a field bullet.
fn claim_line(
    records: &mut Vec<BTreeMap<String, String>>,
    trimmed: &str,
) -> Result<(), WeaveError> {
    if let Some(key) = record_key(trimmed) {
        records.push(BTreeMap::from([("claim_key".to_string(), key)]));
        return Ok(());
    }
    let Some(raw) = trimmed.strip_prefix("- ") else {
        return Ok(());
    };
    let Some(record) = records.last_mut() else {
        return Err(audit::unparseable(
            "claims section has a field before its first claim heading",
        ));
    };
    insert_entry(record, raw)
}

/// A claim heading is `### \`claim-key\``; the backticked span is the key.
fn record_key(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("### ")?.strip_prefix('`')?;
    rest.find('`').map(|end| rest[..end].to_string())
}

/// Split `key: value` and store the decoded value.
fn insert_entry(map: &mut BTreeMap<String, String>, raw: &str) -> Result<(), WeaveError> {
    let Some((key, value)) = split_entry(raw) else {
        return Ok(());
    };
    map.insert(key.to_string(), decode(value)?);
    Ok(())
}

fn split_entry(raw: &str) -> Option<(&str, &str)> {
    let (key, value) = raw.split_once(':')?;
    let key = key.trim();
    (!key.is_empty()).then(|| (key, value.trim()))
}

/// Decode a JSON string value; a bare token is accepted as itself.
fn decode(raw: &str) -> Result<String, WeaveError> {
    if raw.starts_with('"') {
        return serde_json::from_str::<String>(raw).map_err(|err| {
            audit::unparseable(format!("frontmatter value is not a JSON string: {err}"))
        });
    }
    Ok(raw.to_string())
}

/// The parsed claim records keyed by claim key, ready for `compare_claims`.
fn observed(
    claims: &[BTreeMap<String, String>],
) -> Result<BTreeMap<String, BTreeMap<String, String>>, WeaveError> {
    let mut out = BTreeMap::new();
    for record in claims {
        let key = record
            .get("claim_key")
            .cloned()
            .ok_or_else(|| audit::unparseable("claims entry lacks a `claim_key`"))?;
        out.insert(key, record.clone());
    }
    Ok(out)
}