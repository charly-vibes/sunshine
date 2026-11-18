//! The published pdf/1 flow layout.
//!
//! Purpose: define the one deterministic geometry formula the pdf/1 profile
//! publishes, so emitter and audit parser compute identical rects
//! (`render.backends.bk_pdf_annotations`).
//!
//! Responsibilities: wrap verbatim text into fixed-width line boxes, place
//! them on a 612×792 pt page with 36 pt margins, 10 pt Helvetica at 12 pt
//! leading, and publish the (line, char range) → rect formula both halves of
//! the backend share.
//!
//! Rationale: the v1 descriptor projection carries no page geometry — sunset
//! owns the full DSC and locator values come from descriptors
//! (`fleet.boundaries.fb_geometry_owner`) — so pdf/1's flow layout is this
//! published, deterministic profile formula rather than sourced geometry: the
//! boundary stays honest because nothing here reads a descriptor, a source
//! document, or an extraction engine, and every rect follows from character
//! positions in the wrapped text alone. Both emitter and parser call these
//! functions, so an artifact whose rects leave the formula is not a pdf/1
//! artifact at all.

/// Characters per wrapped line, measured in `char`s, not bytes.
pub const CHARS_PER_LINE: usize = 76;
/// Page width in points (US Letter).
pub const PAGE_WIDTH: f64 = 612.0;
/// Page height in points (US Letter).
pub const PAGE_HEIGHT: f64 = 792.0;
/// Left margin; every line starts here.
pub const MARGIN: f64 = 36.0;
/// The first baseline, at the top margin.
pub const FIRST_BASELINE: f64 = 756.0;
/// Leading between baselines.
pub const LEADING: f64 = 12.0;
/// Height of the highlight band above the baseline.
pub const ASCENT: f64 = 10.0;
/// Depth of the highlight band below the baseline.
pub const DESCENT: f64 = 2.0;
/// Published advance per character; the profile never measures glyphs.
pub const CHAR_ADVANCE: f64 = 6.0;

/// One wrapped line: its verbatim text and its zero-based line index.
pub struct LineBox {
    pub text: String,
    pub index: usize,
}

/// Wrap the verbatim text: pure `chars().chunks(CHARS_PER_LINE)` chunking, so
/// no hyphenation, no collapsing, no measurement — the concatenation of every
/// line's chars is exactly the input text, which is what makes the audit's
/// reconstruction lossless.
pub fn lines(text: &str) -> Vec<LineBox> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(CHARS_PER_LINE)
        .enumerate()
        .map(|(index, chunk)| LineBox {
            text: chunk.iter().collect(),
            index,
        })
        .collect()
}

/// The published rect for a half-open char range on one line:
/// `[x1, y1, x2, y2]` with `y1 = 756 − 12·line − 2`, `y2 = y1 + 10`,
/// `x1 = 36 + 6·start`, `x2 = 36 + 6·end`.
pub fn line_rect(line_index: usize, start_char: usize, end_char: usize) -> [f64; 4] {
    let y1 = FIRST_BASELINE - LEADING * line_index as f64 - DESCENT;
    [
        MARGIN + CHAR_ADVANCE * start_char as f64,
        y1,
        MARGIN + CHAR_ADVANCE * end_char as f64,
        y1 + ASCENT,
    ]
}
