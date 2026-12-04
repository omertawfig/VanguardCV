//! Pure-Rust `.pdf` text & line extractor for Master CV imports.
//!
//! Uses `pdf-extract`'s [`pdf_extract::OutputDev`] interface to read every glyph
//! with its exact `(x, y)` page coordinates and font size, clusters glyphs into
//! true top-to-bottom visual lines (fixing `PlainTextOutput`'s broken RTL line
//! breaks and stream-order scrambling), keeps contiguous `TJ` kerning runs in
//! stream order so negative kerning on zero-width CID fonts never reorders
//! letters, normalizes Arabic presentation forms and visually-reversed RTL
//! lines, separates glued section headers / inline bullets, stitches standalone
//! bullet glyphs, filters standalone page numbers (English and Arabic), and
//! rejoins mid-sentence line wraps cleanly.

use std::panic::AssertUnwindSafe;

use anyhow::{Result, anyhow, bail};
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};

use super::arabic::{digits_to_ascii, normalize_pdf_arabic_document};
use super::classifier::{
    is_known_section_heading_text, line_contains_date_range, split_known_section_heading_prefix,
};
use super::{ExtractedLine, normalize_line_text, strip_leading_bullet_marker};

/// Extracts cleaned, logical lines from raw `.pdf` bytes.
pub fn extract_pdf_lines(bytes: &[u8]) -> Result<(Vec<ExtractedLine>, Vec<String>)> {
    if bytes.len() < 5 || !bytes.starts_with(b"%PDF-") {
        bail!("File does not start with a valid %PDF- header.");
    }

    let raw_text = std::panic::catch_unwind(AssertUnwindSafe(|| extract_layout_text(bytes)))
        .map_err(|_| {
            anyhow!(
                "PDF parser encountered an unsupported PDF structure. Try exporting the CV as .docx or re-saving the PDF."
            )
        })?
        .map_err(|err| anyhow!("Could not extract text from PDF: {err}"))?;

    let lines = split_and_clean_pdf_text(&raw_text);
    if lines.is_empty() {
        bail!(
            "No selectable text was found in this PDF (it may be a scanned image). Please use a text-based PDF or .docx file."
        );
    }

    let mut warnings = Vec::new();
    if lines.len() < 4 {
        warnings.push(
            "Very little text was extracted from this PDF. Verify all lines carefully or try importing a .docx copy."
                .to_string(),
        );
    }

    Ok((lines, warnings))
}

// ---------------------------------------------------------------------------
// Coordinate-aware PDF OutputDev (fixes RTL line ordering & CID zero widths)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct PdfGlyph {
    x: f64,
    y: f64,
    width: f64,
    font_size: f64,
    text: String,
    stream_seq: usize,
}

struct LayoutOutputDev {
    pages: Vec<Vec<PdfGlyph>>,
    current_page: Vec<PdfGlyph>,
    page_height: f64,
    next_seq: usize,
}

impl LayoutOutputDev {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            current_page: Vec::new(),
            page_height: 842.0,
            next_seq: 0,
        }
    }
}

impl OutputDev for LayoutOutputDev {
    fn begin_page(
        &mut self,
        _page_num: u32,
        media_box: &MediaBox,
        _art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.page_height = (media_box.ury - media_box.lly).abs().max(1.0);
        self.current_page.clear();
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        if !self.current_page.is_empty() {
            self.pages.push(std::mem::take(&mut self.current_page));
        }
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        ch: &str,
    ) -> Result<(), OutputError> {
        if ch.is_empty() {
            return Ok(());
        }
        let sx = (trm.m11 * trm.m11 + trm.m12 * trm.m12).sqrt();
        let sy = (trm.m21 * trm.m21 + trm.m22 * trm.m22).sqrt();
        let transformed_fs = (font_size * (sx * sy).sqrt()).abs();
        let fs = if transformed_fs.is_finite() && transformed_fs >= 1.0 {
            transformed_fs
        } else {
            font_size.abs().max(8.0)
        };

        let x = trm.m31;
        let y = self.page_height - trm.m32;
        if !x.is_finite() || !y.is_finite() {
            return Ok(());
        }

        let advance = (width * fs).abs();
        let seq = self.next_seq;
        self.next_seq += 1;

        self.current_page.push(PdfGlyph {
            x,
            y,
            width: if advance.is_finite() { advance } else { 0.0 },
            font_size: fs,
            text: ch.to_string(),
            stream_seq: seq,
        });
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

fn extract_layout_text(bytes: &[u8]) -> Result<String> {
    let doc = match Document::load_mem(bytes) {
        Ok(d) => d,
        Err(_) => {
            return pdf_extract::extract_text_from_mem(bytes).map_err(|e| anyhow!("{e}"));
        }
    };

    let mut dev = LayoutOutputDev::new();
    if pdf_extract::output_doc(&doc, &mut dev).is_err() {
        return pdf_extract::extract_text_from_mem(bytes).map_err(|e| anyhow!("{e}"));
    }
    if !dev.current_page.is_empty() {
        dev.pages.push(std::mem::take(&mut dev.current_page));
    }

    let mut out_lines: Vec<String> = Vec::new();
    for page in dev.pages {
        assemble_page_lines(page, &mut out_lines);
    }

    Ok(out_lines.join("\n"))
}

/// Groups a page's glyphs into top-to-bottom visual lines and assembles each line
/// cleanly in visual left-to-right order (which `normalize_pdf_arabic_document`
/// then converts to logical order if the document is visually-reversed Arabic).
fn assemble_page_lines(mut glyphs: Vec<PdfGlyph>, out: &mut Vec<String>) {
    if glyphs.is_empty() {
        return;
    }

    // Sort strictly top-to-bottom by visual Y (tie-break by stream order).
    glyphs.sort_by(|a, b| {
        a.y.total_cmp(&b.y)
            .then_with(|| a.stream_seq.cmp(&b.stream_seq))
    });

    // Cluster into visual lines sharing the same baseline (within ±0.42 * font_size).
    let mut lines: Vec<(f64, f64, Vec<PdfGlyph>)> = Vec::new();
    for g in glyphs {
        if let Some((line_y, line_fs, line_glyphs)) = lines.last_mut() {
            let tol = line_fs.max(g.font_size) * 0.42;
            if (g.y - *line_y).abs() <= tol {
                *line_fs = line_fs.max(g.font_size);
                line_glyphs.push(g);
                continue;
            }
        }
        let y = g.y;
        let fs = g.font_size;
        lines.push((y, fs, vec![g]));
    }

    for (_y, line_fs, line_glyphs) in lines {
        let line_text = assemble_visual_line(line_glyphs, line_fs);
        let trimmed = line_text.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }
}

/// Estimates a glyph's horizontal advance in `em` units when a subsetted CID
/// font reports `width == 0.0` in `pdf-extract`.
fn estimate_glyph_em_width(text: &str) -> f64 {
    let mut total = 0.0f64;
    for ch in text.chars() {
        total += match ch {
            // Combining Arabic diacritics & marks have zero horizontal advance
            '\u{064B}'..='\u{065F}' | '\u{0670}' => 0.0,
            ' ' => 0.28,
            'i' | 'l' | 'I' | 'j' | 't' | 'f' | 'r' | '.' | ',' | ':' | ';' | '|' | '!' | '\''
            | '`' | '(' | ')' | '[' | ']' | 'ا' | 'أ' | 'إ' | 'آ' | 'ل' | 'ر' | 'ز' | 'د' | 'ذ'
            | 'و' | 'ؤ' | '،' | '؛' => 0.30,
            'M' | 'W' => 0.85,
            'A'..='Z' => 0.68,
            'm' | 'w' | 'ش' | 'س' | 'ص' | 'ض' | 'ط' | 'ظ' => 0.62,
            _ => 0.48,
        };
    }
    total
}

/// Assembles a single visual horizontal line from positioned PDF glyphs.
///
/// Key subtlety: in subsetted CID fonts (Typst/HarfBuzz/Skia), `pdf-extract`
/// often reports `width == 0.0`, so small positive `TJ` kerning adjustments can
/// shift the next glyph's `x` slightly *left* of the preceding glyph's anchor.
/// Sorting individual glyphs by `x` would scramble kerning pairs (`"Rust"` →
/// `"ustR"`, `"شركة"` → `"كةشر"`). Instead, we first group consecutive glyphs
/// in `stream_seq` order into contiguous horizontal chunks, preserving exact
/// stream order inside each chunk, and only sort *distinct* chunks left-to-right
/// by their `x_start` coordinate (e.g. separate columns on the same baseline).
fn assemble_visual_line(mut glyphs: Vec<PdfGlyph>, line_fs: f64) -> String {
    glyphs.sort_by_key(|g| g.stream_seq);

    struct LineChunk {
        x_start: f64,
        x_end: f64,
        first_seq: usize,
        has_exact_end: bool,
        text: String,
    }

    let mut chunks: Vec<LineChunk> = Vec::new();
    let mut cur_x_start = 0.0f64;
    let mut cur_x_end = 0.0f64;
    let mut cur_anchor_x = 0.0f64;
    let mut cur_first_seq = 0usize;
    let mut cur_has_exact_end = false;
    let mut cur_text = String::new();

    for g in glyphs {
        let g_has_exact = g.width > 0.01;
        let effective_w = if g_has_exact {
            g.width
        } else {
            estimate_glyph_em_width(&g.text) * g.font_size
        };

        if cur_text.is_empty() {
            cur_x_start = g.x;
            cur_anchor_x = g.x;
            cur_x_end = g.x + effective_w;
            cur_first_seq = g.stream_seq;
            cur_has_exact_end = g_has_exact;
            cur_text.push_str(&g.text);
            continue;
        }

        // Decide whether `g` continues the current stream chunk or starts a new
        // horizontally-displaced chunk (e.g. a different table/grid column or
        // a jump backward to an earlier x position on the same baseline).
        let jumped_far_left = g.x < cur_anchor_x - line_fs * 0.9;
        let forward_gap = g.x - cur_x_end;
        let col_gap_thresh = if cur_has_exact_end {
            line_fs * 1.4
        } else {
            line_fs * 3.5
        };
        let jumped_far_right = forward_gap > col_gap_thresh;

        if jumped_far_left || jumped_far_right {
            chunks.push(LineChunk {
                x_start: cur_x_start,
                x_end: cur_x_end,
                first_seq: cur_first_seq,
                has_exact_end: cur_has_exact_end,
                text: std::mem::take(&mut cur_text),
            });
            cur_x_start = g.x;
            cur_anchor_x = g.x;
            cur_x_end = g.x + effective_w;
            cur_first_seq = g.stream_seq;
            cur_has_exact_end = g_has_exact;
            cur_text.push_str(&g.text);
            continue;
        }

        // Same contiguous chunk — preserve exact stream_seq order!
        let space_thresh = if cur_has_exact_end {
            line_fs * 0.22
        } else {
            line_fs * 0.70
        };
        if forward_gap > space_thresh
            && !cur_text.ends_with(char::is_whitespace)
            && !g.text.starts_with(char::is_whitespace)
        {
            cur_text.push(' ');
        }

        cur_text.push_str(&g.text);
        cur_x_start = cur_x_start.min(g.x);
        if g.x > cur_anchor_x + 0.01 {
            cur_anchor_x = g.x;
        }
        cur_x_end = if !g_has_exact && g.x <= cur_x_end + 0.01 {
            cur_x_end + effective_w
        } else {
            cur_x_end.max(g.x + effective_w)
        };
        cur_has_exact_end = g_has_exact;
    }

    if !cur_text.is_empty() {
        chunks.push(LineChunk {
            x_start: cur_x_start,
            x_end: cur_x_end,
            first_seq: cur_first_seq,
            has_exact_end: cur_has_exact_end,
            text: cur_text,
        });
    }

    // Sort distinct horizontal chunks visually left-to-right.
    chunks.sort_by(|a, b| {
        a.x_start
            .total_cmp(&b.x_start)
            .then_with(|| a.first_seq.cmp(&b.first_seq))
    });

    let mut out = String::new();
    let mut prev_end: Option<(f64, bool)> = None;
    for chunk in chunks {
        if let Some((pe, pe_exact)) = prev_end {
            let gap = chunk.x_start - pe;
            let col_thresh = if pe_exact {
                line_fs * 1.4
            } else {
                line_fs * 3.5
            };
            let space_thresh = if pe_exact {
                line_fs * 0.20
            } else {
                line_fs * 0.45
            };
            if gap > col_thresh {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push_str("   ");
            } else if gap > space_thresh
                && !out.ends_with(char::is_whitespace)
                && !chunk.text.starts_with(char::is_whitespace)
            {
                out.push(' ');
            }
        }
        out.push_str(&chunk.text);
        prev_end = Some((chunk.x_end, chunk.has_exact_end));
    }

    out
}

/// Converts raw extracted PDF text into clean logical `ExtractedLine` items.
pub(crate) fn split_and_clean_pdf_text(raw: &str) -> Vec<ExtractedLine> {
    // 0. Recover Arabic PDF presentation forms and visually reversed RTL lines.
    let arabic_recovered = normalize_pdf_arabic_document(raw);

    // 1. Pre-normalize line breaks, filter page numbers, and split glued PDF
    //    structures (e.g. `PROFESSIONAL EXPERIENCEIndependent...` or `Role• Bullet`).
    let mut raw_lines: Vec<String> = Vec::new();
    for part in arabic_recovered
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
    {
        let cleaned = normalize_line_text(part);
        if cleaned.is_empty() || is_page_number_artifact(&cleaned) {
            continue;
        }
        expand_glued_pdf_line(&cleaned, &mut raw_lines);
    }

    // 2. Stitch standalone bullet glyphs ("•", "-", "▪", etc.) onto the following line.
    let mut stitched: Vec<(String, bool)> = Vec::with_capacity(raw_lines.len());
    let mut pending_bullet = false;

    for line in raw_lines {
        if is_standalone_bullet_glyph(&line) {
            pending_bullet = true;
            continue;
        }

        let (stripped, had_bullet) = strip_leading_bullet_marker(&line);
        if had_bullet {
            pending_bullet = false;
            if !stripped.is_empty() {
                stitched.push((stripped, true));
            }
        } else if pending_bullet {
            pending_bullet = false;
            stitched.push((line, true));
        } else {
            stitched.push((line, false));
        }
    }

    // 3. Rejoin obvious mid-sentence PDF line wraps for bullet items and long
    //    body paragraphs, without merging section headers, date rows, or new bullets.
    let mut merged: Vec<(String, bool)> = Vec::with_capacity(stitched.len());
    for (text, is_bullet) in stitched {
        let should_merge_with_prev = if is_bullet {
            false
        } else if let Some((prev_text, prev_is_bullet)) = merged.last() {
            should_rejoin_wrapped_line(prev_text, *prev_is_bullet, &text)
        } else {
            false
        };

        if should_merge_with_prev {
            if let Some((prev_text, _)) = merged.last_mut() {
                if prev_text.ends_with('-') && !prev_text.ends_with(" -") {
                    // Preserve hyphen in compound words like "Cross-functional" when the
                    // hyphenated word is wrapped across lines, or join cleanly.
                    prev_text.push_str(&text);
                } else {
                    prev_text.push(' ');
                    prev_text.push_str(&text);
                }
            }
        } else {
            merged.push((text, is_bullet));
        }
    }

    merged
        .into_iter()
        .map(|(text, is_list_item)| {
            ExtractedLine::from_text(text, false, false, is_list_item, false, None, false)
        })
        .collect()
}

/// Splits PDF lines where tight vertical spacing caused a section heading or a
/// bullet item (`•`) to be concatenated onto the previous element on the same line.
fn expand_glued_pdf_line(line: &str, out: &mut Vec<String>) {
    let mut current = line.trim();
    if current.is_empty() {
        return;
    }

    // 1. Peel off a glued known section heading prefix (e.g.
    //    `PROFESSIONAL EXPERIENCEIndependent Bug Bounty...` or
    //    `HONORS AND AWARDS: • Top 1%...` or `الخبرات المهنية: شركة...`).
    if let Some((heading, rest)) = split_known_section_heading_prefix(current) {
        out.push(heading.to_string());
        current = rest.trim();
        if current.is_empty() {
            return;
        }
    }

    // 2. Split glued inline bullet glyphs `•` (e.g. `Security Researcher• Reported...`
    //    or `...working knowledge)•  Languages: English`).
    //    Avoid splitting short inline skill separators like `Rust • Python • Go` when
    //    the bullet is surrounded by spaces AND the right side isn't a new `Label:` or sentence.
    let mut start = 0usize;
    let bytes = current.as_bytes();
    for (idx, ch) in current.char_indices() {
        if ch == '•' && idx > start {
            let before = current[start..idx].trim();
            let after = current[idx + ch.len_utf8()..].trim();
            let glued_left = idx > 0 && !bytes[idx - 1].is_ascii_whitespace();
            let after_is_category = looks_like_skill_category_line(after);
            let after_is_sentence = after.chars().count() >= 28 || after.ends_with('.');
            let before_ends_clause =
                before.ends_with(':') || before.ends_with('.') || before.ends_with(')');

            if !before.is_empty()
                && !after.is_empty()
                && (glued_left || after_is_category || after_is_sentence || before_ends_clause)
            {
                out.push(before.to_string());
                start = idx;
            }
        }
    }

    let tail = current[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
}

fn is_standalone_bullet_glyph(s: &str) -> bool {
    matches!(
        s.trim(),
        "•" | "·"
            | "▪"
            | "▫"
            | "◦"
            | "‣"
            | "●"
            | "○"
            | "▸"
            | "▹"
            | "-"
            | "–"
            | "—"
            | "*"
            | "\u{F0B7}"
    )
}

fn is_page_number_artifact(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return true;
    }
    let ascii_digits = digits_to_ascii(trimmed);
    let lower = ascii_digits.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("page ") {
        let compact: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.chars().all(|c| c.is_ascii_digit() || c == '/')
            || rest
                .split_whitespace()
                .all(|tok| tok == "of" || tok.chars().all(|c| c.is_ascii_digit()))
        {
            return true;
        }
    }
    if let Some(rest) = ascii_digits.strip_prefix("صفحة ") {
        let compact: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.chars().all(|c| c.is_ascii_digit() || c == '/')
            || rest
                .split_whitespace()
                .all(|tok| tok == "من" || tok.chars().all(|c| c.is_ascii_digit()))
        {
            return true;
        }
    }
    ascii_digits.chars().count() <= 5
        && ascii_digits
            .chars()
            .all(|c| c.is_ascii_digit() || c == '/' || c.is_whitespace())
        && ascii_digits.chars().any(|c| c.is_ascii_digit())
}

fn should_rejoin_wrapped_line(prev: &str, prev_is_bullet: bool, next: &str) -> bool {
    let next_trim = next.trim();
    if next_trim.is_empty() {
        return false;
    }
    if is_known_section_heading_text(next_trim)
        || is_all_caps_heading_candidate(next_trim)
        || line_contains_date_range(next_trim)
        || next_trim.contains(" | ")
        || looks_like_skill_category_line(next_trim)
    {
        return false;
    }
    if is_known_section_heading_text(prev)
        || is_all_caps_heading_candidate(prev)
        || line_contains_date_range(prev)
        || prev.contains(" | ")
    {
        return false;
    }

    let prev_chars = prev.chars().count();
    let next_chars = next_trim.chars().count();
    let first_char = next_trim.chars().next();
    let starts_lowercase = first_char.is_some_and(|c| c.is_lowercase());
    let prev_ends_sentence =
        prev.ends_with('.') || prev.ends_with('!') || prev.ends_with('?') || prev.ends_with('؟');
    let prev_ends_continuation = prev.ends_with(',')
        || prev.ends_with('،')
        || prev.ends_with(';')
        || prev.ends_with('؛')
        || prev.ends_with(':')
        || prev.ends_with('-')
        || prev.ends_with('/')
        || prev.ends_with(" and")
        || prev.ends_with(" or")
        || prev.ends_with(" of")
        || prev.ends_with(" to")
        || prev.ends_with(" in")
        || prev.ends_with(" for")
        || prev.ends_with(" with")
        || prev.ends_with(" و")
        || prev.ends_with(" في")
        || prev.ends_with(" من")
        || prev.ends_with(" على")
        || prev.ends_with(" إلى")
        || prev.ends_with(" مع");

    if prev_is_bullet {
        if starts_lowercase || prev_ends_continuation {
            return true;
        }
        if !prev_ends_sentence && prev_chars >= 44 {
            return true;
        }
        return false;
    }

    if starts_lowercase && prev_chars >= 35 {
        return true;
    }
    if prev_ends_continuation && prev_chars >= 38 {
        return true;
    }
    if !prev_ends_sentence && prev_chars >= 60 && next_chars >= 12 {
        return true;
    }
    false
}

fn is_all_caps_heading_candidate(s: &str) -> bool {
    let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 3 && s.chars().count() <= 52 && letters.iter().all(|c| c.is_uppercase())
}

fn looks_like_skill_category_line(s: &str) -> bool {
    let Some((label, rest)) = s.split_once(':') else {
        return false;
    };
    let label = label.trim();
    let rest = rest.trim();
    !label.is_empty()
        && label.chars().count() <= 40
        && !label.contains("http")
        && !rest.is_empty()
        && label.split_whitespace().count() <= 5
}
