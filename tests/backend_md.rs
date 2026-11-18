//! Markdown backend contract tests: both flavors and the audit round-trip.
//!
//! Purpose: bind `p_md_spans` (`render.backends.bk_md_spans`) and
//! `p_degrade` (`render.backends.bk_degrade`) through their `.espectacular`
//! TOMLs.
//!
//! Responsibilities: prove pandoc spans carry every fused claim key, the
//! commonmark flavor moves bindings into comments, the claims section round-
//! trips into clean audits (and refuses foreign, unsupported, and unreadable
//! artifacts), named drift appears for content edits, a zero-claim manifest
//! renders a stamped no-op, and stripping profile syntax leaves the prose.
//!
//! Rationale: the audit contract is observable behavior, so every test drives
//! the public `Backend` surface over a real IR produced by the join.

mod common;

use common::{claim, manifest};
use serde_json::json;
use sunshine::backends::md::{Flavor, MdBackend, PROFILE_VERSION};
use sunshine::backends::Backend;
use sunshine::ir::{join, Descriptor, Ir};
use sunshine::manifest::{EvidenceSpan, Manifest};
use sunshine::stamp::{render_stamp, RenderStamp};

const EPISODE: &str = "Alpha evidence and beta evidence.";

/// Two claims fused onto the same evidence span, so the anchor carries both
/// keys and the span text is a direct slice of the narrative; a third claim
/// carries a typed absent marker, so the annex is populated too.
fn fixture() -> Manifest {
    let mut alpha = claim("a");
    alpha.evidence_span = EvidenceSpan::Present {
        episode_id: "ep-1".to_string(),
        text: "Alpha evidence".to_string(),
    };
    let mut beta = claim("b");
    beta.text = "claim b text".to_string();
    beta.evidence_span = EvidenceSpan::Present {
        episode_id: "ep-1".to_string(),
        text: "Alpha evidence".to_string(),
    };
    let mut gamma = claim("c");
    gamma.evidence_span = EvidenceSpan::Absent {
        reason: "no evidence span".to_string(),
    };
    manifest(vec![alpha, beta, gamma])
}

fn descriptor(text: &str) -> Descriptor {
    let order = if text.is_empty() {
        json!([])
    } else {
        json!([{ "episode_id": "ep-1", "start": 0, "end": text.chars().count() }])
    };
    let document = json!({
        "episodes": [{ "episode_id": "ep-1", "text": text }],
        "order": order,
    });
    Descriptor::parse_str(&document.to_string()).expect("descriptor parses")
}

fn joined() -> Ir {
    join(&fixture(), &descriptor(EPISODE)).expect("fixture joins")
}

fn stamp(ir: &Ir) -> RenderStamp {
    render_stamp(&ir.manifest, "dsc-1", "v1", "md", PROFILE_VERSION)
}

fn render(ir: &Ir) -> Vec<u8> {
    MdBackend
        .render(ir, &stamp(ir))
        .expect("pandoc render succeeds")
}

/// Remove one claims-section record and its field lines.
fn drop_claim(artifact: &str, key: &str) -> String {
    let marker = format!("### `{key}`");
    let start = artifact.find(&marker).expect("claim record is present");
    let after = start + marker.len();
    let rest = &artifact[after..];
    let end = match rest.find("\n### ") {
        Some(offset) => after + offset,
        None => rest.find("\n## ").map(|offset| after + offset).unwrap_or(artifact.len()),
    };
    format!("{}{}", &artifact[..start], &artifact[end..])
}

#[test]
fn md_pandoc_spans_carry_claim_keys() {
    let artifact = String::from_utf8(render(&joined())).expect("artifact is UTF-8");
    assert!(
        artifact.contains("[Alpha evidence]{.claim key=\"a b\"}"),
        "the fused anchor carries both claim keys: {artifact}"
    );
    assert!(
        artifact.contains("and beta evidence."),
        "unanchored narrative text is emitted verbatim"
    );
    assert!(
        artifact.contains("- `c` — `absent_marker` — no evidence span"),
        "the unanchored annex names the key, reason, and detail"
    );
}

#[test]
fn md_commonmark_moves_bindings_to_comments() {
    let ir = joined();
    let artifact = MdBackend
        .render_as(&ir, &stamp(&ir), Flavor::Commonmark)
        .expect("commonmark render succeeds");
    let text = String::from_utf8(artifact.clone()).expect("artifact is UTF-8");
    assert!(
        text.contains("<!-- claim: a b -->Alpha evidence"),
        "commonmark binds claims in comments before the text: {text}"
    );
    assert!(
        !text.contains("{.claim"),
        "the commonmark flavor carries no pandoc span attributes"
    );
    let report = MdBackend
        .audit(&artifact, &fixture())
        .expect("commonmark artifact audits");
    assert!(report.is_clean(), "both flavors parse to identical claim fields");
    let respelled = text
        .replace("<!-- claim: a b -->", "<!--claim:a b-->")
        .replace("\n## ", "\n\n## ");
    let report = MdBackend
        .audit(respelled.as_bytes(), &fixture())
        .expect("respelled comments still audit");
    assert!(report.is_clean(), "comment marker spelling is presentation-only");
}

#[test]
fn md_claims_section_round_trips() {
    let ir = joined();
    let artifact = render(&ir);
    let text = String::from_utf8(artifact.clone()).expect("artifact is UTF-8");
    for field in ["status", "text", "evidence", "lineage", "locator", "hedges", "provenance"] {
        assert!(text.contains(&format!("- {field}: \"")), "claims carry `{field}`");
    }
    let report = MdBackend
        .audit(&artifact, &fixture())
        .expect("rendered artifact audits");
    assert!(report.is_clean(), "render then audit is clean");
    let read = MdBackend::read_stamp(&artifact).expect("stamp parses");
    assert_eq!(read, stamp(&ir), "the render stamp round-trips from the artifact");
    let foreign = MdBackend
        .audit(&artifact, &manifest(vec![claim("z")]))
        .expect_err("a foreign manifest is refused");
    assert_eq!(foreign.code, "E_FOREIGN_MANIFEST");
    let newer = text.replace("profile_version: \"md/1\"", "profile_version: \"md/9\"");
    let profile = MdBackend
        .audit(newer.as_bytes(), &fixture())
        .expect_err("an unknown profile is refused");
    assert_eq!(profile.code, "E_PROFILE_UNSUPPORTED");
    for garbage in [&b""[..], &b"---\n"[..], &b"not markdown at all"[..]] {
        let refused = MdBackend
            .audit(garbage, &fixture())
            .expect_err("unreadable artifacts refuse, never panic");
        assert_eq!(refused.code, "E_ARTIFACT_UNPARSEABLE");
    }
}

#[test]
fn md_audit_reports_named_drift() {
    let text = String::from_utf8(render(&joined())).expect("artifact is UTF-8");
    let mutated = text.replace("- text: \"claim b text\"", "- text: \"claim b text EDITED\"");
    let report = MdBackend
        .audit(mutated.as_bytes(), &fixture())
        .expect("mutated artifact still parses");
    let names = format!("{:?}", report.drifts());
    assert!(names.contains("MutatedSpan"), "an edited text drifts: {names}");
    assert!(names.contains("claim_key: \"b\""), "the drift names claim b");
    assert!(names.contains("field: \"text\""), "the drift names the text field");
    let dropped = drop_claim(&text, "b");
    let report = MdBackend
        .audit(dropped.as_bytes(), &fixture())
        .expect("dropped claim still parses");
    let names = format!("{:?}", report.drifts());
    assert!(names.contains("AbsentClaim"), "a removed claim drifts: {names}");
    assert!(names.contains("claim_key: \"b\""), "the absent drift names claim b");
    let added = format!("{text}\n### `ghost`\n\n- status: \"active\"\n");
    let report = MdBackend
        .audit(added.as_bytes(), &fixture())
        .expect("added claim still parses");
    let names = format!("{:?}", report.drifts());
    assert!(names.contains("AddedClaim"), "an extra claim drifts: {names}");
    assert!(names.contains("claim_key: \"ghost\""), "the added drift names ghost");
}

#[test]
fn md_zero_claim_renders_stamped_no_op() {
    let empty = manifest(vec![]);
    let ir = join(&empty, &descriptor("")).expect("zero-claim join succeeds");
    let artifact = MdBackend
        .render(&ir, &stamp(&ir))
        .expect("a zero-claim manifest renders");
    let text = String::from_utf8(artifact.clone()).expect("artifact is UTF-8");
    assert!(text.starts_with("---\n"), "the no-op still opens with frontmatter");
    assert!(text.contains("claims: []"), "the claims section is present and empty");
    assert!(text.contains("profile_version: \"md/1\""), "the stamp names the profile");
    let report = MdBackend
        .audit(&artifact, &empty)
        .expect("the no-op audits");
    assert!(report.is_clean(), "a zero-claim render is a valid stamped no-op");
}

#[test]
fn md_stripped_text_keeps_prose() {
    let ir = joined();
    let artifact = MdBackend
        .render_as(&ir, &stamp(&ir), Flavor::Commonmark)
        .expect("commonmark render succeeds");
    let text = String::from_utf8(artifact).expect("artifact is UTF-8");
    let body = text.split_once("\n---\n\n").expect("frontmatter closes").1;
    let stripped = body.replace("<!-- claim: a b -->", "");
    assert!(stripped.contains(EPISODE), "narrative prose survives stripping");
    assert!(stripped.contains("claim b text"), "claim prose survives stripping");
    assert!(
        !stripped.contains("manifest_digest"),
        "profile metadata stays in the frontmatter a plain reader may ignore"
    );
}