//! Pdf backend contract tests: annotations, attachment, XMP, annex, and the
//! audit round-trip.
//!
//! Purpose: bind `p_pdf_annotations`, `p_pdf_annex`, and
//! `rb_deterministic_pdf` through their `.espectacular` TOMLs.
//!
//! Responsibilities: prove one highlight annotation per claim key with rects
//! from the published layout formula, the manifest attachment round-trip, the
//! XMP stamp, a page content stream untouched by annotations, annex records
//! for unanchored claims, byte-identical renders, named drift for a mutated
//! embedded manifest, and the zero-claim stamped no-op.
//!
//! Rationale: the audit contract is observable behavior, so every test drives
//! the public `Backend` surface over a real IR produced by the join, never
//! over struct literals.

mod common;

use common::{as_json, claim, manifest};
use sunshine::audit::DriftClass;
use sunshine::backends::pdf::{emit, layout, parse, PdfBackend, BACKEND_ID, PROFILE_VERSION};
use sunshine::backends::Backend;
use sunshine::ir::{join, Anchor, Descriptor, Ir};
use sunshine::manifest::{Claim, EvidenceSpan, Manifest};
use sunshine::stamp::{render_stamp, RenderStamp};

const EPISODE: &str = "Alpha evidence and beta evidence.";
const ALPHA: &str = "Alpha evidence";
const BETA: &str = "beta evidence";

fn present(key: &str, text: &str) -> Claim {
    let mut record = claim(key);
    record.evidence_span = EvidenceSpan::Present {
        episode_id: "ep-1".to_string(),
        text: text.to_string(),
    };
    record
}

fn absent(key: &str) -> Claim {
    let mut record = claim(key);
    record.evidence_span = EvidenceSpan::Absent {
        reason: "no evidence span".to_string(),
    };
    record
}

fn full_descriptor() -> String {
    serde_json::json!({
        "episodes": [{ "episode_id": "ep-1", "text": EPISODE }],
        "order": [{ "episode_id": "ep-1", "start": 0, "end": EPISODE.chars().count() }],
    })
    .to_string()
}

/// Order covers only claim a's span, so claim b's evidence lands outside it
/// and must ride the annex as `descriptor_order_missing`.
fn partial_descriptor() -> String {
    serde_json::json!({
        "episodes": [{ "episode_id": "ep-1", "text": EPISODE }],
        "order": [{ "episode_id": "ep-1", "start": 0, "end": ALPHA.chars().count() }],
    })
    .to_string()
}

fn parsed_manifest(claims: Vec<Claim>) -> Manifest {
    Manifest::parse_str(&as_json(&manifest(claims))).expect("manifest parses")
}

/// The normal fixture: claims a and b anchor, nothing is unanchored.
fn joined() -> Ir {
    join(
        &parsed_manifest(vec![present("a", ALPHA), present("b", BETA)]),
        &Descriptor::parse_str(&full_descriptor()).expect("descriptor parses"),
    )
    .expect("fixture joins")
}

/// The mixed fixture: a anchors, b is unordered, c carries an absent marker.
fn annexed() -> Ir {
    join(
        &parsed_manifest(vec![present("a", ALPHA), present("b", BETA), absent("c")]),
        &Descriptor::parse_str(&partial_descriptor()).expect("descriptor parses"),
    )
    .expect("fixture joins")
}

fn stamp(ir: &Ir) -> RenderStamp {
    render_stamp(&ir.manifest, "dsc-1", "v1", BACKEND_ID, PROFILE_VERSION)
}

fn render(ir: &Ir) -> Vec<u8> {
    PdfBackend.render(ir, &stamp(ir)).expect("pdf render succeeds")
}

/// Same-length byte surgery: offsets and stream lengths stay provable.
fn replace_once(artifact: &[u8], from: &str, to: &str) -> Vec<u8> {
    let at = artifact
        .windows(from.len())
        .position(|window| window == from.as_bytes())
        .expect("marker is present in the artifact");
    let mut forged = artifact.to_vec();
    forged.splice(at..at + from.len(), to.as_bytes().to_vec());
    forged
}

/// The rects the published formula predicts: one per touched line per anchor,
/// sorted as the emitter sorts them.
fn expected_rects(ir: &Ir) -> Vec<(String, [f64; 4])> {
    let lines = layout::lines(&ir.text);
    let mut expected: Vec<_> = ir
        .anchors
        .iter()
        .flat_map(|anchor| anchor_rects(anchor, &lines))
        .collect();
    expected.sort_by(|left, right| {
        left.1[0]
            .total_cmp(&right.1[0])
            .then(left.0.cmp(&right.0))
            .then(left.1[1].total_cmp(&right.1[1]))
    });
    expected
}

/// One rect per line an anchor touches, keys joined for /Contents.
fn anchor_rects(anchor: &Anchor, lines: &[layout::LineBox]) -> Vec<(String, [f64; 4])> {
    let keys = anchor.claim_keys.join(" ");
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let base = index * layout::CHARS_PER_LINE;
            let start = anchor.start.saturating_sub(base);
            let end = anchor.end.min(base + line.text.chars().count()).saturating_sub(base);
            (start < end).then(|| (keys.clone(), layout::line_rect(index, start, end)))
        })
        .collect()
}

#[test]
fn pdf_annotations_per_claim_key() {
    let ir = joined();
    let artifact = render(&ir);
    let highlights = parse::highlights(&artifact).expect("annotations parse");
    assert_eq!(highlights.len(), 2, "one annotation per anchored claim key");
    for highlight in &highlights {
        assert_eq!(highlight.claim_keys.len(), 1, "unfused claims bind one key");
        let [x1, y1, x2, y2] = highlight.rect;
        assert!(x1 < x2 && y1 < y2, "the rect is a well-formed box: {highlight:?}");
        assert!(x1 >= layout::MARGIN, "the rect starts at the page margin or beyond");
    }
    let keys: Vec<String> = highlights.iter().flat_map(|h| h.claim_keys.clone()).collect();
    assert_eq!(keys, ["a", "b"], "each claim key carries its own annotation");
    let report = PdfBackend
        .audit(&artifact, &parsed_manifest(vec![present("a", ALPHA), present("b", BETA)]))
        .expect("render audits");
    assert!(report.is_clean(), "render then audit is clean: {:?}", report.drifts());
}

#[test]
fn pdf_annotation_rects_match_the_published_layout() {
    let ir = joined();
    let artifact = render(&ir);
    let observed: Vec<(String, [f64; 4])> = parse::highlights(&artifact)
        .expect("annotations parse")
        .into_iter()
        .map(|highlight| (highlight.claim_keys.join(" "), highlight.rect))
        .collect();
    assert_eq!(
        observed,
        expected_rects(&ir),
        "every annotation rect is exactly the published formula's rect"
    );
}

#[test]
fn pdf_attachment_round_trips_manifest() {
    let ir = joined();
    let artifact = render(&ir);
    let json = parse::embedded_manifest_json(&artifact).expect("attachment reads");
    let carried = Manifest::parse_str(&json).expect("the embedded manifest.json parses");
    assert_eq!(carried, ir.manifest, "the attachment carries exactly the source manifest");
    let foreign = PdfBackend
        .audit(&artifact, &parsed_manifest(vec![claim("z")]))
        .expect_err("a foreign manifest is refused");
    assert_eq!(foreign.code, "E_FOREIGN_MANIFEST");
    assert!(!foreign.remediation.is_empty(), "the refusal carries remediation");
}

#[test]
fn pdf_xmp_carries_the_stamp() {
    let ir = joined();
    let artifact = render(&ir);
    let xmp = parse::xmp(&artifact).expect("the xmp reads");
    for carried in [stamp(&ir).manifest_digest.as_str(), "sunshine", BACKEND_ID, PROFILE_VERSION] {
        assert!(xmp.contains(carried), "the xmp carries `{carried}`: {xmp}");
    }
    let forged = replace_once(
        &artifact,
        "<sun:profile_version>pdf/1<",
        "<sun:profile_version>pdf/9<",
    );
    let refused = PdfBackend
        .audit(&forged, &parsed_manifest(vec![present("a", ALPHA), present("b", BETA)]))
        .expect_err("an unknown profile is refused");
    assert_eq!(refused.code, "E_PROFILE_UNSUPPORTED");
}

#[test]
fn pdf_content_stream_is_untouched_by_annotations() {
    let ir = joined();
    let artifact = render(&ir);
    let carried = parse::page_content_stream(&artifact).expect("the content stream reads");
    assert_eq!(
        carried,
        emit::content_stream(&layout::lines(&ir.text)).into_bytes(),
        "the page content stream is exactly the fresh emission of the wrapped text"
    );
}

#[test]
fn pdf_annex_page_carries_unanchored_claims() {
    let ir = annexed();
    let artifact = render(&ir);
    let annex = parse::annex_lines(&artifact).expect("the annex page reads").concat();
    assert!(
        annex.contains("b | descriptor_order_missing | end_of_document"),
        "the unordered claim carries key, reason, and fallback: {annex}"
    );
    assert!(
        annex.contains("c | absent_marker | no evidence span"),
        "the absent marker carries key, reason, and detail: {annex}"
    );
    let keys: Vec<String> = parse::highlights(&artifact)
        .expect("annotations parse")
        .into_iter()
        .flat_map(|highlight| highlight.claim_keys)
        .collect();
    assert!(!keys.contains(&"b".to_string()), "an unordered claim renders no highlight");
    let fixture = parsed_manifest(vec![present("a", ALPHA), present("b", BETA), absent("c")]);
    let report = PdfBackend
        .audit(&artifact, &fixture)
        .expect("the annex render audits");
    assert!(report.is_clean(), "unanchored claims ride the annex, never drift");
}

#[test]
fn pdf_is_byte_identical_across_runs() {
    let ir = joined();
    let first = render(&ir);
    let second = render(&ir);
    assert_eq!(first, second, "two renders of the same IR are byte-identical");
    let text = String::from_utf8_lossy(&first);
    assert!(!text.contains("/CreationDate"), "no wall clock reaches the bytes");
    let fixture = parsed_manifest(vec![present("a", ALPHA), present("b", BETA)]);
    let refused = PdfBackend
        .audit(&first[..first.len() - 16], &fixture)
        .expect_err("truncated bytes are refused");
    assert_eq!(refused.code, "E_ARTIFACT_UNPARSEABLE");
}

#[test]
fn pdf_audit_reports_named_drift() {
    let ir = joined();
    let artifact = render(&ir);
    let mutated = replace_once(&artifact, "\"claim a text\"", "\"claim 4 text\"");
    let report = PdfBackend
        .audit(&mutated, &parsed_manifest(vec![present("a", ALPHA), present("b", BETA)]))
        .expect("same-length surgery stays parseable");
    let drift = report
        .drifts()
        .iter()
        .find(|drift| drift.claim_key == "a" && drift.field == "text")
        .expect("the mutation names drift");
    assert_eq!(drift.class, DriftClass::MutatedSpan, "text edits report as mutated_span");
    assert_eq!(drift.expected, "claim a text");
    assert_eq!(drift.actual, "claim 4 text");
}

#[test]
fn pdf_zero_claim_renders_stamped_no_op() {
    let ir = join(
        &parsed_manifest(vec![]),
        &Descriptor::parse_str(&full_descriptor()).expect("descriptor parses"),
    )
    .expect("fixture joins");
    assert!(
        ir.anchors.is_empty() && ir.unanchored.is_empty() && ir.unordered.is_empty(),
        "the zero-claim IR carries no anchors"
    );
    let artifact = render(&ir);
    assert!(
        parse::highlights(&artifact).expect("annotations parse").is_empty(),
        "a zero-claim page renders no annotations"
    );
    assert!(
        parse::annex_lines(&artifact).expect("annex reads").is_empty(),
        "no annex page exists without unanchored claims"
    );
    let xmp = parse::xmp(&artifact).expect("the xmp reads");
    assert!(xmp.contains(&stamp(&ir).manifest_digest), "the empty page still carries the stamp");
    let report = PdfBackend.audit(&artifact, &parsed_manifest(vec![])).expect("the no-op audits");
    assert!(report.is_clean(), "a zero-claim render audits clean");
}
