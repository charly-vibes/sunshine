//! The pdf/1 emitter — deterministic PDF-1.4 bytes.
//!
//! Purpose: render the anchored document as the pdf/1 profile
//! (`render.backends.bk_pdf_annotations`, `bk_pdf_annex`,
//! `rb_deterministic_pdf`): highlight annotations keyed by claim key, the
//! manifest embedded as an attachment, the stamp as XMP, and a visible annex
//! page for unordered and unanchored claims.
//!
//! Responsibilities: write objects in the published fixed order (1 catalog,
//! 2 pages, 3 page dict, 4 page content stream, then the highlight
//! annotations sorted by rect start then claim keys, then — only when
//! unordered or unanchored records exist — the annex page dict and its
//! content stream, then the embedded-file dict and its uncompressed
//! `manifest.json` stream, the name tree, the XMP metadata stream, the font,
//! and the info dict), compute the xref table from the exact byte offsets it
//! wrote, and derive every nondeterministic-looking value (`/ID`) from the
//! manifest digest.
//!
//! Rationale: the audit contract depends on parsing emitted files
//! deterministically, so there is no wall clock, no random source, and no
//! date anywhere in these bytes; the trailer `/ID` reuses the manifest digest
//! hex because `rb_deterministic_pdf` derives every such value from it. The
//! content stream is a pure function of the wrapped text
//! ([`content_stream`]), which is exactly what the audit recomputes to prove
//! annotations never touch the page.

use super::layout::{self, PAGE_HEIGHT, PAGE_WIDTH};
use crate::envelope::WeaveError;
use crate::ir::{Anchor, Ir};
use crate::stamp::RenderStamp;

/// The fixed 15-byte pdf/1 header: version comment plus the conventional
/// binary marker, so downstream tools know the artifact may carry binary.
pub(crate) const HEADER: &[u8] = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n";

/// One annotation: the space-joined claim keys and its published rect.
struct Highlight {
    keys: String,
    rect: [f64; 4],
}

/// Object bodies in written order; object number is position + 1.
enum Body {
    Plain(String),
    Stream {
        entries: String,
        payload: Vec<u8>,
    },
}

/// The object numbers that depend on the annotation and annex counts.
struct Numbers {
    annex_page: usize,
    annex_content: usize,
    filespec: usize,
    file: usize,
    names: usize,
    metadata: usize,
    font: usize,
    info: usize,
}

/// Emit the IR as deterministic pdf/1 bytes stamped with `stamp`.
pub fn emit(ir: &Ir, stamp: &RenderStamp) -> Result<Vec<u8>, WeaveError> {
    ir.validate()?;
    let mut buf = HEADER.to_vec();
    let mut offsets = vec![0usize];
    for (index, body) in objects(ir, stamp).iter().enumerate() {
        write(&mut buf, &mut offsets, index + 1, body);
    }
    trailer(&mut buf, &offsets, stamp);
    Ok(buf)
}

/// Every object body in the published order; the number of object `i + 1`.
fn objects(ir: &Ir, stamp: &RenderStamp) -> Vec<Body> {
    let highlights = highlights(ir);
    let annex = annex_text(ir);
    let numbers = Numbers::new(highlights.len(), annex.is_some());
    let mut bodies = vec![
        catalog(&numbers),
        pages(&numbers, annex.is_some()),
        page_dict(&numbers, &highlights),
        Body::Stream {
            entries: String::new(),
            payload: content_stream(&layout::lines(&ir.text)).into_bytes(),
        },
    ];
    for highlight in &highlights {
        bodies.push(highlight_dict(highlight));
    }
    if let Some(text) = &annex {
        push_annex(&mut bodies, &numbers, text);
    }
    bodies.extend(tail_objects(ir, &numbers, stamp));
    bodies
}

/// The annex page dict plus its content stream, appended when records exist.
fn push_annex(bodies: &mut Vec<Body>, numbers: &Numbers, text: &str) {
    bodies.push(annex_dict(numbers));
    bodies.push(Body::Stream {
        entries: String::new(),
        payload: content_stream(&layout::lines(text)).into_bytes(),
    });
}

/// Attachment, name tree, XMP, font, and info — the fixed tail of the file.
fn tail_objects(ir: &Ir, numbers: &Numbers, stamp: &RenderStamp) -> Vec<Body> {
    let filespec = format!(
        "<< /Type /Filespec /F (manifest.json) /EF << /F {} 0 R >> /Desc (claim anchors) >>",
        numbers.file
    );
    vec![
        Body::Plain(filespec),
        Body::Stream {
            entries: "/Type /EmbeddedFile".to_string(),
            payload: serde_json::to_vec(&ir.manifest).expect("the canonical manifest serializes"),
        },
        Body::Plain(format!("<< /Names [(manifest.json) {} 0 R] >>", numbers.filespec)),
        Body::Stream {
            entries: "/Type /Metadata /Subtype /XML".to_string(),
            payload: xmp(stamp).into_bytes(),
        },
        Body::Plain("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string()),
        Body::Plain(info_dict(stamp)),
    ]
}

impl Numbers {
    /// Assign the tail numbers from the annotation count and annex presence.
    fn new(highlights: usize, annex: bool) -> Self {
        let after = 5 + highlights;
        let (annex_page, annex_content, shift) = if annex {
            (after, after + 1, 2)
        } else {
            (0, 0, 0)
        };
        let filespec = after + shift;
        Self {
            annex_page,
            annex_content,
            filespec,
            file: filespec + 1,
            names: filespec + 2,
            metadata: filespec + 3,
            font: filespec + 4,
            info: filespec + 5,
        }
    }
}

fn catalog(numbers: &Numbers) -> Body {
    Body::Plain(format!(
        "<< /Type /Catalog /Pages 2 0 R /Metadata {} 0 R /Names {} 0 R >>",
        numbers.metadata, numbers.names
    ))
}

fn pages(numbers: &Numbers, annex: bool) -> Body {
    let kids = if annex {
        format!("[3 0 R {} 0 R]", numbers.annex_page)
    } else {
        "[3 0 R]".to_string()
    };
    Body::Plain(format!(
        "<< /Type /Pages /Kids {kids} /Count {} >>",
        if annex { 2 } else { 1 }
    ))
}

fn page_dict(numbers: &Numbers, highlights: &[Highlight]) -> Body {
    let annots = if highlights.is_empty() {
        String::new()
    } else {
        let refs: Vec<String> = (0..highlights.len())
            .map(|index| format!("{} 0 R", 5 + index))
            .collect();
        format!(" /Annots [{}]", refs.join(" "))
    };
    Body::Plain(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
         /Resources << /Font << /F1 {} 0 R >> >> /Contents 4 0 R{annots} >>",
        numbers.font
    ))
}

fn annex_dict(numbers: &Numbers) -> Body {
    Body::Plain(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
         /Resources << /Font << /F1 {} 0 R >> >> /Contents {} 0 R >>",
        numbers.font, numbers.annex_content
    ))
}

fn highlight_dict(highlight: &Highlight) -> Body {
    let [x1, y1, x2, y2] = highlight.rect;
    Body::Plain(format!(
        "<< /Type /Annot /Subtype /Highlight /Rect [{x1} {y1} {x2} {y2}] \
         /Contents ({}) /F 4 /Border [0 0 0] >>",
        escape(&highlight.keys)
    ))
}

fn info_dict(stamp: &RenderStamp) -> String {
    let tool = escape(&stamp.tool);
    format!(
        "<< /Producer ({tool}) /Creator ({tool} {}) >>",
        escape(&stamp.tool_version)
    )
}

/// Write one object, recording its exact byte offset for the xref table.
fn write(buf: &mut Vec<u8>, offsets: &mut Vec<usize>, number: usize, body: &Body) {
    offsets.push(buf.len());
    buf.extend(format!("{number} 0 obj\n").into_bytes());
    match body {
        Body::Plain(dict) => {
            buf.extend(dict.as_bytes());
            buf.extend(b"\nendobj\n");
        }
        Body::Stream { entries, payload } => {
            buf.extend(format!("<<{entries} /Length {} >>\nstream\n", payload.len()).into_bytes());
            buf.extend(payload);
            buf.extend(b"\nendstream\nendobj\n");
        }
    }
}

/// Append the xref table, trailer, and startxref pointer.
fn trailer(buf: &mut Vec<u8>, offsets: &[usize], stamp: &RenderStamp) {
    let hex = stamp
        .manifest_digest
        .strip_prefix("sha256:")
        .unwrap_or(&stamp.manifest_digest);
    let at = buf.len();
    buf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).into_bytes());
    for offset in &offsets[1..] {
        buf.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    buf.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R /ID [{hex} {hex}] >>",
            offsets.len(),
            offsets.len() - 1
        )
        .into_bytes(),
    );
    buf.extend(format!("\nstartxref\n{at}\n%%EOF\n").into_bytes());
}

/// One highlight per touched line of every anchor, sorted by rect start then
/// claim keys, so the same IR always emits the same object order.
fn highlights(ir: &Ir) -> Vec<Highlight> {
    let mut highlights = Vec::new();
    for anchor in &ir.anchors {
        for (line, start, end) in touched(anchor) {
            highlights.push(Highlight {
                keys: anchor.claim_keys.join(" "),
                rect: layout::line_rect(line, start, end),
            });
        }
    }
    highlights.sort_by(|left, right| {
        left.rect[0]
            .total_cmp(&right.rect[0])
            .then(left.keys.cmp(&right.keys))
            .then(left.rect[1].total_cmp(&right.rect[1]))
    });
    highlights
}

/// Clip one anchor to every line it touches: half-open char ranges per line.
fn touched(anchor: &Anchor) -> Vec<(usize, usize, usize)> {
    let first = anchor.start / layout::CHARS_PER_LINE;
    let last = (anchor.end - 1) / layout::CHARS_PER_LINE;
    (first..=last)
        .map(|line| {
            let base = line * layout::CHARS_PER_LINE;
            (
                line,
                anchor.start - base,
                anchor.end.min(base + layout::CHARS_PER_LINE) - base,
            )
        })
        .collect()
}

/// The published content stream: one parenthesized, escaped line per
/// [`layout::LineBox`], `T*` between lines. This exact byte string is what
/// the audit recomputes.
pub fn content_stream(lines: &[layout::LineBox]) -> String {
    let mut out = String::from("BT\n/F1 10 Tf\n12 TL\n36 756 Td\n");
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            out.push_str("T*\n");
        }
        out.push_str(&format!("({}) Tj\n", escape(&line.text)));
    }
    out.push_str("ET\n");
    out
}

/// The annex page text: one `key | reason | detail` record per unordered and
/// unanchored entry. `None` renders no annex page at all.
fn annex_text(ir: &Ir) -> Option<String> {
    let mut records = Vec::new();
    for record in &ir.unordered {
        records.push(format!(
            "{} | {} | {}",
            record.claim_key, record.reason, record.fallback
        ));
    }
    for record in &ir.unanchored {
        records.push(format!(
            "{} | {} | {}",
            record.claim_key,
            record.reason,
            record.detail.as_deref().unwrap_or("")
        ));
    }
    (!records.is_empty()).then(|| records.join("\n"))
}

/// The stamp as XMP: every stamp field in its published order, no dates.
fn xmp(stamp: &RenderStamp) -> String {
    let fields = [
        ("manifest_digest", &stamp.manifest_digest),
        ("descriptor_id", &stamp.descriptor_id),
        ("descriptor_version", &stamp.descriptor_version),
        ("tool", &stamp.tool),
        ("tool_version", &stamp.tool_version),
        ("backend_id", &stamp.backend_id),
        ("profile_version", &stamp.profile_version),
    ];
    let mut out = String::from(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n \
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
         <rdf:Description rdf:about=\"\" xmlns:sun=\"urn:sunshine:stamp:1\">\n",
    );
    for (field, value) in fields {
        out.push_str(&format!("   <sun:{field}>{}</sun:{field}>\n", xml(value)));
    }
    out.push_str("  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n");
    out
}

/// Escape the three characters a PDF literal string cannot carry raw.
fn escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for character in raw.chars() {
        if matches!(character, '\\' | '(' | ')') {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

/// Escape the three characters XML cannot carry raw.
fn xml(raw: &str) -> String {
    raw.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
