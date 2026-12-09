//! Pure-Rust OOXML (`.docx`) CV compiler matching the Classic Serif PDF layout
//! (both English LTR and Arabic RTL templates).
//!
//! Produces a strict, ATS-friendly WordprocessingML (`.docx`) package whose
//! page geometry, typography, hierarchy, section dividers, flush-opposite date
//! rows, bullet hanging indents, and filtering rules mirror
//! `assets/templates/classic_serif.typ`, `assets/templates/classic_arabic.typ`,
//! and [`crate::pdf::typst_compiler`]:
//!
//! - **Page:** A4 (`210mm × 297mm` = `11906 × 16838` twips)
//! - **Margins:** `0.6in` (`864` twips) top/bottom, `0.65in` (`936` twips) left/right
//! - **Typography:** `Libertinus Serif` (English, fallback `Times New Roman`) and
//!   `Amiri` (Arabic / complex script, fallback `Traditional Arabic`), pure black (`#000000`)
//! - **Header:** Centered `18pt` bold name, `11.5pt` bold headline, `9.5pt`
//!   pipe-separated contacts (in user-configured order with LTR isolation for
//!   emails/phones/URLs inside RTL headers) and clickable black links
//! - **Sections:** Bold headings (`keepNext`, `outlineLvl=0`) with a full-width
//!   `0.625pt` (`5/8 pt`) solid black bottom border
//! - **Timeline rows:** Leading-edge bold organization + opposite-edge bold date
//!   range at the exact content margin (`10034` twips) via tab stop (zero
//!   layout tables for maximum ATS compatibility), followed by bold role title
//!   and native Word bullet items with a `12pt` (`240` twips) hanging indent

use std::fmt::Write as FmtWrite;
use std::io::{Cursor, Write as IoWrite};

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::contracts::{CvLanguage, CvSection, PiiContactHeader, SanitizedCvBody, SectionKind};
use crate::pdf::typst_compiler::normalize_link_url;

// ---------------------------------------------------------------------------
// Classic Serif layout constants (exact 1:1 equivalents of Typst templates)
// ---------------------------------------------------------------------------

/// A4 width in twips (`210mm` ≈ `8.2677in × 1440`).
const A4_WIDTH_TWIPS: u32 = 11_906;
/// A4 height in twips (`297mm` ≈ `11.6929in × 1440`).
const A4_HEIGHT_TWIPS: u32 = 16_838;
/// Top and bottom page margins (`0.6in × 1440`).
const MARGIN_TB_TWIPS: u32 = 864;
/// Left and right page margins (`0.65in × 1440`).
const MARGIN_LR_TWIPS: u32 = 936;
/// Usable printable line width (`11906 - 2 × 936 = 10034` twips = `501.7pt`).
const CONTENT_WIDTH_TWIPS: u32 = A4_WIDTH_TWIPS - 2 * MARGIN_LR_TWIPS;

/// Bullet column width & hanging indent (`12pt × 20` = `240` twips).
const BULLET_INDENT_TWIPS: u32 = 240;

/// Primary Latin typeface (mirrors Typst's embedded Libertinus Serif).
const PRIMARY_FONT_LATIN: &str = "Libertinus Serif";
/// Fallback Latin serif typeface declared in `word/fontTable.xml`.
const FALLBACK_FONT_LATIN: &str = "Times New Roman";

/// Primary Arabic Naskh serif typeface (mirrors Typst's embedded Amiri).
const PRIMARY_FONT_ARABIC: &str = "Amiri";
/// Fallback Arabic serif typeface declared in `word/fontTable.xml`.
const FALLBACK_FONT_ARABIC: &str = "Traditional Arabic";

/// Base line spacing (`1.10×` for English, `1.20×` for Arabic Naskh ascenders).
const BODY_LINE_SPACING_LTR: u32 = 264;
const BODY_LINE_SPACING_RTL: u32 = 288;
/// Tight line spacing for centered headers & section titles (`1.00×`).
const TIGHT_LINE_SPACING: u32 = 240;

/// Font sizes in OOXML half-points (`pt × 2`).
const SZ_NAME_HP: u32 = 36; // 18pt
const SZ_HEADLINE_HP: u32 = 23; // 11.5pt
const SZ_SECTION_HP_LTR: u32 = 22; // 11pt
const SZ_SECTION_HP_RTL: u32 = 23; // 11.5pt
const SZ_BODY_HP_LTR: u32 = 20; // 10pt
const SZ_BODY_HP_RTL: u32 = 21; // 10.5pt
const SZ_CONTACT_HP: u32 = 19; // 9.5pt

/// Compiles the PII contact header and CV body into a complete `.docx` file.
pub fn compile_to_docx(pii: &PiiContactHeader, body: &SanitizedCvBody) -> Result<Vec<u8>> {
    let mut builder = DocxBuilder::new(body.language);
    builder.build_header(pii);
    builder.build_sections(body);
    builder.finish(pii)
}

// ---------------------------------------------------------------------------
// Document XML + Relationships Builder
// ---------------------------------------------------------------------------

struct DocxBuilder {
    language: CvLanguage,
    body_xml: String,
    hyperlinks: Vec<(String, String)>, // (rId, url)
    paragraph_count: usize,
}

impl DocxBuilder {
    fn new(language: CvLanguage) -> Self {
        Self {
            language,
            body_xml: String::with_capacity(16 * 1024),
            hyperlinks: Vec::new(),
            paragraph_count: 0,
        }
    }

    fn is_rtl(&self) -> bool {
        self.language.is_rtl()
    }

    fn body_font_hp(&self) -> u32 {
        if self.is_rtl() {
            SZ_BODY_HP_RTL
        } else {
            SZ_BODY_HP_LTR
        }
    }

    fn section_font_hp(&self) -> u32 {
        if self.is_rtl() {
            SZ_SECTION_HP_RTL
        } else {
            SZ_SECTION_HP_LTR
        }
    }

    fn body_line_spacing(&self) -> u32 {
        if self.is_rtl() {
            BODY_LINE_SPACING_RTL
        } else {
            BODY_LINE_SPACING_LTR
        }
    }

    fn register_hyperlink(&mut self, url: String) -> String {
        // rId1..=rId4 are reserved for styles, numbering, settings, fontTable.
        let id = format!("rId{}", self.hyperlinks.len() + 5);
        self.hyperlinks.push((id.clone(), url));
        id
    }

    fn build_header(&mut self, pii: &PiiContactHeader) {
        let name = pii.full_name.trim();
        let headline = pii
            .headline_job_title
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        let contacts = pii.contact_display_items();
        let links: Vec<(&str, Option<String>)> = pii
            .social_links
            .iter()
            .filter(|link| {
                link.enabled
                    && (!link.url.trim().is_empty() || !link.display_text.trim().is_empty())
            })
            .map(|link| {
                let display = if link.display_text.trim().is_empty() {
                    link.url.trim()
                } else {
                    link.display_text.trim()
                };
                (display, normalize_link_url(&link.url))
            })
            .collect();

        let has_headline = headline.is_some();
        let has_contacts = !contacts.is_empty();
        let has_links = !links.is_empty();

        if !name.is_empty() {
            let after = if has_headline || has_contacts || has_links {
                30
            } else {
                60
            };
            self.begin_paragraph(ParagraphOpts {
                align_center: true,
                space_before: 0,
                space_after: after,
                line: TIGHT_LINE_SPACING,
                ..Default::default()
            });
            self.push_run(name, SZ_NAME_HP, true, false, false);
            self.end_paragraph();
        }

        if let Some(headline_text) = headline {
            let after = if has_contacts || has_links { 30 } else { 60 };
            self.begin_paragraph(ParagraphOpts {
                align_center: true,
                space_before: 0,
                space_after: after,
                line: TIGHT_LINE_SPACING,
                ..Default::default()
            });
            self.push_run(headline_text, SZ_HEADLINE_HP, true, false, false);
            self.end_paragraph();
        }

        if has_contacts {
            let after = if has_links { 20 } else { 60 };
            self.begin_paragraph(ParagraphOpts {
                align_center: true,
                space_before: 0,
                space_after: after,
                line: TIGHT_LINE_SPACING,
                ..Default::default()
            });
            if self.is_rtl() {
                for (idx, item) in contacts.iter().enumerate() {
                    if idx > 0 {
                        self.push_run(" | ", SZ_CONTACT_HP, false, false, false);
                    }
                    self.push_run(&item.text, SZ_CONTACT_HP, false, false, item.force_ltr);
                }
            } else {
                let joined = contacts
                    .iter()
                    .map(|c| c.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ");
                self.push_run(&joined, SZ_CONTACT_HP, false, false, false);
            }
            self.end_paragraph();
        }

        if has_links {
            self.begin_paragraph(ParagraphOpts {
                align_center: true,
                space_before: 0,
                space_after: 60,
                line: TIGHT_LINE_SPACING,
                ..Default::default()
            });
            for (idx, (display, normalized_url)) in links.into_iter().enumerate() {
                if idx > 0 {
                    self.push_run(" | ", SZ_CONTACT_HP, false, false, false);
                }
                let force_ltr = self.is_rtl() && !CvLanguage::contains_arabic(display);
                if let Some(url) = normalized_url {
                    let rid = self.register_hyperlink(url);
                    let _ = write!(self.body_xml, r#"<w:hyperlink r:id="{rid}" w:history="1">"#);
                    self.push_run(display, SZ_CONTACT_HP, false, true, force_ltr);
                    self.body_xml.push_str("</w:hyperlink>");
                } else {
                    self.push_run(display, SZ_CONTACT_HP, false, false, force_ltr);
                }
            }
            self.end_paragraph();
        }
    }

    fn build_sections(&mut self, body: &SanitizedCvBody) {
        for section in body.sections.iter().filter(|s| s.enabled) {
            self.build_section(section);
        }
    }

    fn build_section(&mut self, section: &CvSection) {
        let body_hp = self.body_font_hp();
        let body_line = self.body_line_spacing();

        match &section.kind {
            SectionKind::Summary { text } => {
                if text.trim().is_empty() {
                    return;
                }
                self.push_section_heading(&section.title);
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                let blocks: Vec<&str> = normalized
                    .split("\n\n")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                for (idx, block) in blocks.iter().enumerate() {
                    let after = if idx + 1 < blocks.len() { 80 } else { 40 };
                    self.begin_paragraph(ParagraphOpts {
                        space_before: 0,
                        space_after: after,
                        line: body_line,
                        ..Default::default()
                    });
                    self.push_run(block, body_hp, false, false, false);
                    self.end_paragraph();
                }
            }
            SectionKind::TimelineEntries { entries } => {
                let enabled_entries: Vec<_> = entries.iter().filter(|e| e.enabled).collect();
                if enabled_entries.is_empty() {
                    return;
                }
                self.push_section_heading(&section.title);

                for (entry_idx, entry) in enabled_entries.iter().enumerate() {
                    let is_last_entry = entry_idx + 1 == enabled_entries.len();
                    let dates = entry.date_range_for(self.language);
                    let dates_trimmed = dates.trim();
                    let secondary = entry
                        .secondary_heading
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let enabled_bullets: Vec<&str> = entry
                        .bullets
                        .iter()
                        .filter(|b| b.enabled && !b.text.trim().is_empty())
                        .map(|b| b.text.as_str())
                        .collect();

                    // Row 1: Primary heading (leading edge, bold) + Dates (opposite edge, bold)
                    let row1_before = if entry_idx == 0 { 0 } else { 40 };
                    let row1_after = if secondary.is_some() {
                        10
                    } else if !enabled_bullets.is_empty() {
                        40
                    } else if !is_last_entry {
                        100
                    } else {
                        40
                    };

                    self.begin_paragraph(ParagraphOpts {
                        keep_next: secondary.is_some() || !enabled_bullets.is_empty(),
                        keep_lines: true,
                        right_tab_pos: (!dates_trimmed.is_empty()).then_some(CONTENT_WIDTH_TWIPS),
                        space_before: row1_before,
                        space_after: row1_after,
                        line: body_line,
                        ..Default::default()
                    });
                    if !entry.primary_heading.is_empty() {
                        self.push_run(&entry.primary_heading, body_hp, true, false, false);
                    }
                    if !dates_trimmed.is_empty() {
                        self.body_xml.push_str("<w:r><w:tab/></w:r>");
                        self.push_run(dates_trimmed, body_hp, true, false, false);
                    }
                    self.end_paragraph();

                    // Row 2: Secondary heading / role / degree (bold, matching Typst template)
                    if let Some(sec_heading) = secondary {
                        let row2_after = if !enabled_bullets.is_empty() {
                            40
                        } else if !is_last_entry {
                            100
                        } else {
                            40
                        };
                        self.begin_paragraph(ParagraphOpts {
                            keep_next: !enabled_bullets.is_empty(),
                            keep_lines: true,
                            space_before: 0,
                            space_after: row2_after,
                            line: body_line,
                            ..Default::default()
                        });
                        self.push_run(sec_heading, body_hp, true, false, false);
                        self.end_paragraph();
                    }

                    // Entry bullets
                    for (b_idx, bullet_text) in enabled_bullets.iter().enumerate() {
                        let is_last_bullet = b_idx + 1 == enabled_bullets.len();
                        let bullet_after = if is_last_bullet && !is_last_entry {
                            100
                        } else {
                            36
                        };
                        self.push_bullet_paragraph(bullet_text, bullet_after);
                    }
                }
            }
            SectionKind::CategorizedInlineList { categories } => {
                let active_cats: Vec<_> = categories
                    .iter()
                    .filter(|cat| {
                        cat.enabled
                            && (!cat.category_label.trim().is_empty()
                                || cat.items.iter().any(|i| !i.trim().is_empty()))
                    })
                    .collect();
                if active_cats.is_empty() {
                    return;
                }
                self.push_section_heading(&section.title);

                for (idx, cat) in active_cats.iter().enumerate() {
                    let separator = if cat.separator.trim().is_empty() {
                        if self.is_rtl() { "، " } else { ", " }
                    } else {
                        cat.separator.as_str()
                    };
                    let items: Vec<&str> = cat
                        .items
                        .iter()
                        .map(|item| item.as_str())
                        .filter(|item| !item.trim().is_empty())
                        .collect();
                    let after = if idx + 1 < active_cats.len() { 48 } else { 40 };

                    self.begin_paragraph(ParagraphOpts {
                        space_before: 0,
                        space_after: after,
                        line: body_line,
                        ..Default::default()
                    });
                    self.push_run("• ", body_hp, false, false, false);
                    let label = cat.category_label.trim();
                    if !label.is_empty() {
                        self.push_run(&format!("{label}:"), body_hp, true, false, false);
                        if !items.is_empty() {
                            self.push_run(
                                &format!(" {}", items.join(separator)),
                                body_hp,
                                false,
                                false,
                                false,
                            );
                        }
                    } else if !items.is_empty() {
                        self.push_run(&items.join(separator), body_hp, false, false, false);
                    }
                    self.end_paragraph();
                }
            }
            SectionKind::SimpleBulletList { items } => {
                let active_items: Vec<&str> = items
                    .iter()
                    .filter(|item| item.enabled && !item.text.trim().is_empty())
                    .map(|item| item.text.as_str())
                    .collect();
                if active_items.is_empty() {
                    return;
                }
                self.push_section_heading(&section.title);

                for item_text in active_items {
                    self.push_bullet_paragraph(item_text, 36);
                }
            }
        }
    }

    fn push_section_heading(&mut self, title: &str) {
        let sec_hp = self.section_font_hp();
        self.begin_paragraph(ParagraphOpts {
            style: Some("SectionHeading"),
            keep_next: true,
            keep_lines: true,
            bottom_border: true,
            space_before: 180, // 9pt above
            space_after: 60,   // 3pt below
            line: TIGHT_LINE_SPACING,
            ..Default::default()
        });
        let display_title = if self.is_rtl() {
            title.to_string()
        } else {
            title.to_uppercase()
        };
        self.push_run(&display_title, sec_hp, true, false, false);
        self.end_paragraph();
    }

    fn push_bullet_paragraph(&mut self, text: &str, space_after: u32) {
        let body_hp = self.body_font_hp();
        let body_line = self.body_line_spacing();
        self.begin_paragraph(ParagraphOpts {
            style: Some("CvBullet"),
            bullet_list: true,
            space_before: 0,
            space_after,
            line: body_line,
            ..Default::default()
        });
        self.push_run(text, body_hp, false, false, false);
        self.end_paragraph();
    }

    fn begin_paragraph(&mut self, opts: ParagraphOpts<'_>) {
        self.paragraph_count += 1;
        self.body_xml.push_str("<w:p><w:pPr>");

        // Strictly follows ECMA-376 CT_PPrBase element ordering:
        // pStyle -> keepNext -> keepLines -> numPr -> pBdr -> tabs -> bidi -> spacing -> ind -> jc
        if let Some(style) = opts.style {
            let _ = write!(self.body_xml, r#"<w:pStyle w:val="{style}"/>"#);
        }
        if opts.keep_next {
            self.body_xml.push_str("<w:keepNext/>");
        }
        if opts.keep_lines {
            self.body_xml.push_str("<w:keepLines/>");
        }
        if opts.bullet_list {
            self.body_xml
                .push_str(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#);
        }
        if opts.bottom_border {
            // sz="5" = 5/8 pt = 0.625pt solid black rule (matches Typst stroke: 0.6pt)
            self.body_xml.push_str(
                r#"<w:pBdr><w:bottom w:val="single" w:sz="5" w:space="1" w:color="000000"/></w:pBdr>"#,
            );
        }
        if let Some(tab_pos) = opts.right_tab_pos {
            let _ = write!(
                self.body_xml,
                r#"<w:tabs><w:tab w:val="right" w:pos="{tab_pos}"/></w:tabs>"#
            );
        }
        if self.is_rtl() {
            self.body_xml.push_str("<w:bidi/>");
        }
        let _ = write!(
            self.body_xml,
            r#"<w:spacing w:before="{}" w:after="{}" w:line="{}" w:lineRule="auto"/>"#,
            opts.space_before, opts.space_after, opts.line
        );
        if opts.bullet_list {
            let _ = write!(
                self.body_xml,
                r#"<w:ind w:left="{BULLET_INDENT_TWIPS}" w:hanging="{BULLET_INDENT_TWIPS}"/>"#
            );
        }
        if opts.align_center {
            self.body_xml.push_str(r#"<w:jc w:val="center"/>"#);
        }

        self.body_xml.push_str("</w:pPr>");
    }

    fn end_paragraph(&mut self) {
        self.body_xml.push_str("</w:p>");
    }

    fn push_run(
        &mut self,
        text: &str,
        half_pts: u32,
        bold: bool,
        hyperlink: bool,
        force_ltr: bool,
    ) {
        let (ascii_font, cs_font) = if self.is_rtl() {
            (PRIMARY_FONT_ARABIC, PRIMARY_FONT_ARABIC)
        } else {
            (PRIMARY_FONT_LATIN, PRIMARY_FONT_ARABIC)
        };

        self.body_xml.push_str("<w:r><w:rPr>");
        // Strictly follows ECMA-376 CT_RPr element ordering:
        // rStyle -> rFonts -> b -> bCs -> color -> sz -> szCs -> u -> rtl
        if hyperlink {
            self.body_xml.push_str(r#"<w:rStyle w:val="Hyperlink"/>"#);
        }
        let _ = write!(
            self.body_xml,
            r#"<w:rFonts w:ascii="{ascii_font}" w:hAnsi="{ascii_font}" w:cs="{cs_font}" w:eastAsia="{ascii_font}"/>"#
        );
        if bold {
            self.body_xml.push_str("<w:b/><w:bCs/>");
        }
        self.body_xml.push_str(r#"<w:color w:val="000000"/>"#);
        let _ = write!(
            self.body_xml,
            r#"<w:sz w:val="{half_pts}"/><w:szCs w:val="{half_pts}"/>"#
        );
        if hyperlink {
            self.body_xml.push_str(r#"<w:u w:val="none"/>"#);
        }
        if self.is_rtl() {
            if force_ltr {
                self.body_xml.push_str(r#"<w:rtl w:val="0"/>"#);
            } else {
                self.body_xml.push_str("<w:rtl/>");
            }
        }
        self.body_xml.push_str("</w:rPr>");

        // Emit explicit <w:br/> for embedded newlines so Word never collapses them.
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines = normalized.split('\n').peekable();
        while let Some(segment) = lines.next() {
            if !segment.is_empty() {
                self.body_xml.push_str(r#"<w:t xml:space="preserve">"#);
                push_xml_escaped(&mut self.body_xml, segment);
                self.body_xml.push_str("</w:t>");
            }
            if lines.peek().is_some() {
                self.body_xml.push_str("<w:br/>");
            }
        }

        self.body_xml.push_str("</w:r>");
    }

    fn finish(mut self, pii: &PiiContactHeader) -> Result<Vec<u8>> {
        // OOXML requires at least one paragraph before <w:sectPr>.
        if self.paragraph_count == 0 {
            self.body_xml.push_str("<w:p/>");
        }

        let sect_bidi = if self.is_rtl() { "<w:bidi/>" } else { "" };

        let document_xml = format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
                r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                r#"<w:body>{body}"#,
                r#"<w:sectPr>"#,
                r#"<w:pgSz w:w="{w}" w:h="{h}" w:code="9"/>"#,
                r#"<w:pgMar w:top="{tb}" w:right="{lr}" w:bottom="{tb}" w:left="{lr}" w:header="360" w:footer="360" w:gutter="0"/>"#,
                r#"{sect_bidi}"#,
                r#"</w:sectPr></w:body></w:document>"#,
            ),
            body = self.body_xml,
            w = A4_WIDTH_TWIPS,
            h = A4_HEIGHT_TWIPS,
            tb = MARGIN_TB_TWIPS,
            lr = MARGIN_LR_TWIPS,
            sect_bidi = sect_bidi,
        );

        let document_rels_xml = build_document_rels_xml(&self.hyperlinks);
        let core_xml = build_core_props_xml(pii);

        let mut cursor = Cursor::new(Vec::with_capacity(16 * 1024));
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

            write_zip_xml(&mut zip, "[Content_Types].xml", CONTENT_TYPES_XML, opts)?;
            write_zip_xml(&mut zip, "_rels/.rels", ROOT_RELS_XML, opts)?;
            write_zip_xml(
                &mut zip,
                "word/_rels/document.xml.rels",
                &document_rels_xml,
                opts,
            )?;
            write_zip_xml(&mut zip, "word/document.xml", &document_xml, opts)?;
            write_zip_xml(
                &mut zip,
                "word/styles.xml",
                &build_styles_xml(self.language),
                opts,
            )?;
            write_zip_xml(
                &mut zip,
                "word/numbering.xml",
                &build_numbering_xml(self.language),
                opts,
            )?;
            write_zip_xml(&mut zip, "word/settings.xml", SETTINGS_XML, opts)?;
            write_zip_xml(
                &mut zip,
                "word/fontTable.xml",
                &build_font_table_xml(),
                opts,
            )?;
            write_zip_xml(&mut zip, "docProps/core.xml", &core_xml, opts)?;
            write_zip_xml(&mut zip, "docProps/app.xml", APP_PROPS_XML, opts)?;

            zip.finish().context("finalizing .docx archive")?;
        }

        Ok(cursor.into_inner())
    }
}

#[derive(Default, Clone, Copy)]
struct ParagraphOpts<'a> {
    style: Option<&'a str>,
    align_center: bool,
    keep_next: bool,
    keep_lines: bool,
    bullet_list: bool,
    bottom_border: bool,
    right_tab_pos: Option<u32>,
    space_before: u32,
    space_after: u32,
    line: u32,
}

fn write_zip_xml(
    zip: &mut ZipWriter<&mut Cursor<Vec<u8>>>,
    path: &str,
    content: &str,
    opts: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(path, opts)
        .with_context(|| format!("creating ZIP entry {path}"))?;
    zip.write_all(content.as_bytes())
        .with_context(|| format!("writing ZIP entry {path}"))?;
    Ok(())
}

/// Escapes XML 1.0 special characters and strips forbidden control characters.
fn push_xml_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Strip illegal XML 1.0 control characters and non-characters.
            c if (c < '\u{20}' && !matches!(c, '\t' | '\n' | '\r'))
                || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_xml_escaped(&mut out, text);
    out
}

// ---------------------------------------------------------------------------
// Static & parameterized OOXML package parts
// ---------------------------------------------------------------------------

const CONTENT_TYPES_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
    r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
    r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#,
    r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
    r#"<Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>"#,
    r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
    r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#,
    r#"</Types>"#,
);

const ROOT_RELS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>"#,
    r#"</Relationships>"#,
);

const SETTINGS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:zoom w:percent="100"/>"#,
    r#"<w:defaultTabStop w:val="720"/>"#,
    r#"<w:compat>"#,
    r#"<w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/>"#,
    r#"</w:compat>"#,
    r#"</w:settings>"#,
);

const APP_PROPS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
    r#"<Application>VanguardCV</Application>"#,
    r#"</Properties>"#,
);

fn build_document_rels_xml(hyperlinks: &[(String, String)]) -> String {
    let mut xml = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>"#,
    ));
    for (rid, url) in hyperlinks {
        let escaped_url = xml_escape(url);
        let _ = write!(
            xml,
            r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{escaped_url}" TargetMode="External"/>"#
        );
    }
    xml.push_str("</Relationships>");
    xml
}

fn build_styles_xml(language: CvLanguage) -> String {
    let is_rtl = language.is_rtl();
    let ascii_font = if is_rtl {
        PRIMARY_FONT_ARABIC
    } else {
        PRIMARY_FONT_LATIN
    };
    let cs_font = PRIMARY_FONT_ARABIC;
    let body_sz = if is_rtl {
        SZ_BODY_HP_RTL
    } else {
        SZ_BODY_HP_LTR
    };
    let sec_sz = if is_rtl {
        SZ_SECTION_HP_RTL
    } else {
        SZ_SECTION_HP_LTR
    };
    let line = if is_rtl {
        BODY_LINE_SPACING_RTL
    } else {
        BODY_LINE_SPACING_LTR
    };
    let lang_tag = r#"<w:lang w:val="en-US" w:bidi="ar-SA"/>"#;
    let p_bidi = if is_rtl { "<w:bidi/>" } else { "" };

    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults>"#,
            r#"<w:rPrDefault><w:rPr>"#,
            r#"<w:rFonts w:ascii="{ascii_font}" w:hAnsi="{ascii_font}" w:cs="{cs_font}" w:eastAsia="{ascii_font}"/>"#,
            r#"<w:color w:val="000000"/>"#,
            r#"<w:sz w:val="{body_sz}"/><w:szCs w:val="{body_sz}"/>"#,
            r#"{lang_tag}"#,
            r#"</w:rPr></w:rPrDefault>"#,
            r#"<w:pPrDefault><w:pPr>"#,
            r#"{p_bidi}"#,
            r#"<w:spacing w:before="0" w:after="0" w:line="{line}" w:lineRule="auto"/>"#,
            r#"</w:pPr></w:pPrDefault>"#,
            r#"</w:docDefaults>"#,
            // Normal
            r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal">"#,
            r#"<w:name w:val="Normal"/><w:qFormat/>"#,
            r#"</w:style>"#,
            // SectionHeading (bold + full-width 0.625pt rule + outlineLvl=0)
            r#"<w:style w:type="paragraph" w:styleId="SectionHeading">"#,
            r#"<w:name w:val="Section Heading"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/>"#,
            r#"<w:pPr>"#,
            r#"<w:keepNext/><w:keepLines/>"#,
            r#"<w:pBdr><w:bottom w:val="single" w:sz="5" w:space="1" w:color="000000"/></w:pBdr>"#,
            r#"{p_bidi}"#,
            r#"<w:spacing w:before="180" w:after="60" w:line="{tight}" w:lineRule="auto"/>"#,
            r#"<w:outlineLvl w:val="0"/>"#,
            r#"</w:pPr>"#,
            r#"<w:rPr>"#,
            r#"<w:rFonts w:ascii="{ascii_font}" w:hAnsi="{ascii_font}" w:cs="{cs_font}" w:eastAsia="{ascii_font}"/>"#,
            r#"<w:b/><w:bCs/><w:color w:val="000000"/>"#,
            r#"<w:sz w:val="{sec_sz}"/><w:szCs w:val="{sec_sz}"/>"#,
            r#"</w:rPr>"#,
            r#"</w:style>"#,
            // CvBullet (native bullet list with 12pt hanging indent)
            r#"<w:style w:type="paragraph" w:styleId="CvBullet">"#,
            r#"<w:name w:val="CV Bullet"/><w:basedOn w:val="Normal"/><w:next w:val="CvBullet"/>"#,
            r#"<w:pPr>"#,
            r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#,
            r#"{p_bidi}"#,
            r#"<w:spacing w:before="0" w:after="36" w:line="{line}" w:lineRule="auto"/>"#,
            r#"<w:ind w:left="{indent}" w:hanging="{indent}"/>"#,
            r#"</w:pPr>"#,
            r#"</w:style>"#,
            // Hyperlink (pure black, no underline — matches Classic Serif PDF)
            r#"<w:style w:type="character" w:styleId="Hyperlink">"#,
            r#"<w:name w:val="Hyperlink"/>"#,
            r#"<w:rPr><w:color w:val="000000"/><w:u w:val="none"/></w:rPr>"#,
            r#"</w:style>"#,
            r#"</w:styles>"#,
        ),
        ascii_font = ascii_font,
        cs_font = cs_font,
        body_sz = body_sz,
        sec_sz = sec_sz,
        line = line,
        tight = TIGHT_LINE_SPACING,
        indent = BULLET_INDENT_TWIPS,
        lang_tag = lang_tag,
        p_bidi = p_bidi,
    )
}

fn build_numbering_xml(language: CvLanguage) -> String {
    let is_rtl = language.is_rtl();
    let font = if is_rtl {
        PRIMARY_FONT_ARABIC
    } else {
        PRIMARY_FONT_LATIN
    };
    let body_sz = if is_rtl {
        SZ_BODY_HP_RTL
    } else {
        SZ_BODY_HP_LTR
    };
    let lvl_jc = if is_rtl { "right" } else { "left" };
    let p_bidi = if is_rtl { "<w:bidi/>" } else { "" };

    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:abstractNum w:abstractNumId="0">"#,
            r#"<w:multiLevelType w:val="singleLevel"/>"#,
            r#"<w:lvl w:ilvl="0">"#,
            r#"<w:start w:val="1"/>"#,
            r#"<w:numFmt w:val="bullet"/>"#,
            r#"<w:lvlText w:val="•"/>"#,
            r#"<w:lvlJc w:val="{lvl_jc}"/>"#,
            r#"<w:pPr>"#,
            r#"<w:tabs><w:tab w:val="num" w:pos="{indent}"/></w:tabs>"#,
            r#"{p_bidi}"#,
            r#"<w:ind w:left="{indent}" w:hanging="{indent}"/>"#,
            r#"</w:pPr>"#,
            r#"<w:rPr>"#,
            r#"<w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{cs_font}" w:eastAsia="{font}"/>"#,
            r#"<w:color w:val="000000"/>"#,
            r#"<w:sz w:val="{body_sz}"/><w:szCs w:val="{body_sz}"/>"#,
            r#"</w:rPr>"#,
            r#"</w:lvl>"#,
            r#"</w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
            r#"</w:numbering>"#,
        ),
        indent = BULLET_INDENT_TWIPS,
        font = font,
        cs_font = PRIMARY_FONT_ARABIC,
        body_sz = body_sz,
        lvl_jc = lvl_jc,
        p_bidi = p_bidi,
    )
}

fn build_font_table_xml() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:font w:name="{primary_latin}">"#,
            r#"<w:altName w:val="{fallback_latin}"/>"#,
            r#"<w:panose1 w:val="02020603050405020304"/>"#,
            r#"<w:charset w:val="00"/>"#,
            r#"<w:family w:val="roman"/>"#,
            r#"<w:pitch w:val="variable"/>"#,
            r#"</w:font>"#,
            r#"<w:font w:name="{fallback_latin}">"#,
            r#"<w:panose1 w:val="02020603050405020304"/>"#,
            r#"<w:charset w:val="00"/>"#,
            r#"<w:family w:val="roman"/>"#,
            r#"<w:pitch w:val="variable"/>"#,
            r#"</w:font>"#,
            r#"<w:font w:name="{primary_arabic}">"#,
            r#"<w:altName w:val="{fallback_arabic}"/>"#,
            r#"<w:charset w:val="B2"/>"#,
            r#"<w:family w:val="roman"/>"#,
            r#"<w:pitch w:val="variable"/>"#,
            r#"</w:font>"#,
            r#"<w:font w:name="{fallback_arabic}">"#,
            r#"<w:charset w:val="B2"/>"#,
            r#"<w:family w:val="roman"/>"#,
            r#"<w:pitch w:val="variable"/>"#,
            r#"</w:font>"#,
            r#"</w:fonts>"#,
        ),
        primary_latin = PRIMARY_FONT_LATIN,
        fallback_latin = FALLBACK_FONT_LATIN,
        primary_arabic = PRIMARY_FONT_ARABIC,
        fallback_arabic = FALLBACK_FONT_ARABIC,
    )
}

fn build_core_props_xml(pii: &PiiContactHeader) -> String {
    let title = if pii.full_name.trim().is_empty() {
        "Curriculum Vitae".to_string()
    } else {
        format!("{} - CV", pii.full_name.trim())
    };
    let creator = if pii.full_name.trim().is_empty() {
        "VanguardCV"
    } else {
        pii.full_name.trim()
    };
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
            r#"<dc:title>{title}</dc:title>"#,
            r#"<dc:creator>{creator}</dc:creator>"#,
            r#"</cp:coreProperties>"#,
        ),
        title = xml_escape(&title),
        creator = xml_escape(creator),
    )
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use roxmltree::Document;
    use zip::ZipArchive;

    use super::*;
    use crate::contracts::{
        BulletItem, ContactFieldKey, CustomHeaderField, CvRepository, SkillCategoryItem,
        SocialLink, TimelineEntry,
    };
    use crate::db::repository::SqliteRepository;
    use crate::db::seed;
    use crate::importer::ImportDraft;
    use crate::mocks::sample_root_document;

    fn read_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> String {
        let mut f = archive
            .by_name(name)
            .unwrap_or_else(|e| panic!("missing ZIP entry {name}: {e}"));
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        s
    }

    #[test]
    fn compiles_valid_ooxml_package_matching_classic_serif_geometry() {
        let doc = sample_root_document();
        let bytes = compile_to_docx(&doc.pii_header, &doc.body).unwrap();
        assert!(
            bytes.starts_with(b"PK\x03\x04"),
            "must be a valid ZIP/.docx"
        );

        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/_rels/document.xml.rels",
            "word/document.xml",
            "word/styles.xml",
            "word/numbering.xml",
            "word/settings.xml",
            "word/fontTable.xml",
            "docProps/core.xml",
            "docProps/app.xml",
        ] {
            let xml = read_entry(&mut archive, part);
            Document::parse(&xml).unwrap_or_else(|e| panic!("invalid XML in {part}: {e}\n{xml}"));
        }

        let document_xml = read_entry(&mut archive, "word/document.xml");
        assert!(
            document_xml.contains(r#"w:w="11906" w:h="16838""#),
            "must use exact A4 dimensions"
        );
        assert!(
            document_xml.contains(r#"w:top="864" w:right="936" w:bottom="864" w:left="936""#),
            "must match Classic Serif 0.6in/0.65in margins"
        );
        assert!(
            document_xml.contains(r#"w:tab w:val="right" w:pos="10034""#),
            "timeline date rows must right-align at the exact content edge"
        );
        assert!(
            document_xml
                .contains(r#"w:bottom w:val="single" w:sz="5" w:space="1" w:color="000000""#),
            "section headings must include the 0.625pt black rule"
        );
        assert!(
            document_xml.contains("PROFESSIONAL EXPERIENCE"),
            "section titles must be uppercased"
        );
    }

    #[test]
    fn compiles_arabic_rtl_docx_with_bidi_and_custom_header_order() {
        let pii = PiiContactHeader {
            full_name: "سارة العلي".to_string(),
            headline_job_title: Some("مهندسة برمجيات أولى".to_string()),
            email: Some("sara@example.sa".to_string()),
            phone: Some("+966 50 987 6543".to_string()),
            location: Some("جدة، السعودية".to_string()),
            contact_field_order: vec![
                ContactFieldKey::Location,
                ContactFieldKey::Phone,
                ContactFieldKey::Email,
            ],
            social_links: vec![SocialLink {
                id: uuid::Uuid::new_v4(),
                platform: "GitHub".to_string(),
                display_text: "github.com/sara-dev".to_string(),
                url: "https://github.com/sara-dev".to_string(),
                enabled: true,
            }],
            custom_fields: Vec::new(),
        };

        let mut exp = TimelineEntry::new("شركة التقنية الحديثة", "يناير 2023");
        exp.secondary_heading = Some("مهندسة برمجيات أولى".to_string());
        exp.is_current = true;
        exp.bullets = vec![BulletItem::new(
            "تصميم خدمات مصغرة عالية الأداء بلغة Rust وPostgreSQL.",
        )];

        let body = SanitizedCvBody {
            language: CvLanguage::Arabic,
            sections: vec![
                CvSection {
                    id: uuid::Uuid::new_v4(),
                    origin_item_id: None,
                    title: "الملخص المهني".to_string(),
                    enabled: true,
                    kind: SectionKind::Summary {
                        text: "مهندسة برمجيات متخصصة في الأنظمة الموزعة.".to_string(),
                    },
                },
                CvSection {
                    id: uuid::Uuid::new_v4(),
                    origin_item_id: None,
                    title: "الخبرات المهنية".to_string(),
                    enabled: true,
                    kind: SectionKind::TimelineEntries { entries: vec![exp] },
                },
                CvSection {
                    id: uuid::Uuid::new_v4(),
                    origin_item_id: None,
                    title: "المهارات وغيرها".to_string(),
                    enabled: true,
                    kind: SectionKind::CategorizedInlineList {
                        categories: vec![SkillCategoryItem {
                            id: uuid::Uuid::new_v4(),
                            origin_item_id: None,
                            enabled: true,
                            category_label: "المهارات التقنية".to_string(),
                            separator: "، ".to_string(),
                            items: vec!["Rust".to_string(), "PostgreSQL".to_string()],
                        }],
                    },
                },
            ],
        };

        let bytes = compile_to_docx(&pii, &body).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();

        let document_xml = read_entry(&mut archive, "word/document.xml");
        let styles_xml = read_entry(&mut archive, "word/styles.xml");
        let numbering_xml = read_entry(&mut archive, "word/numbering.xml");
        let font_table_xml = read_entry(&mut archive, "word/fontTable.xml");

        Document::parse(&document_xml).expect("Arabic document.xml must be valid XML");
        Document::parse(&styles_xml).expect("Arabic styles.xml must be valid XML");
        Document::parse(&numbering_xml).expect("Arabic numbering.xml must be valid XML");
        Document::parse(&font_table_xml).expect("fontTable.xml must be valid XML");

        assert!(document_xml.contains("<w:bidi/>"));
        assert!(document_xml.contains("<w:rtl/>"));
        assert!(document_xml.contains(r#"<w:rtl w:val="0"/>"#));
        assert!(document_xml.contains("Amiri"));
        assert!(document_xml.contains("(حالياً)"));
        assert!(numbering_xml.contains(r#"w:lvlJc w:val="right""#));
        assert!(font_table_xml.contains("Traditional Arabic"));

        // Verify custom header order: Location -> Phone -> Email
        let loc_pos = document_xml.find("جدة، السعودية").unwrap();
        let phone_pos = document_xml.find("+966 50 987 6543").unwrap();
        let email_pos = document_xml.find("sara@example.sa").unwrap();
        assert!(loc_pos < phone_pos && phone_pos < email_pos);
    }

    #[test]
    fn escapes_xml_special_chars_and_handles_hyperlinks_cleanly() {
        let mut doc = sample_root_document();
        doc.pii_header.full_name = "Zoë & \"Zed\" <O'Conner>\x07".to_string();
        doc.pii_header.social_links = vec![
            SocialLink {
                id: uuid::Uuid::new_v4(),
                platform: "Portfolio".to_string(),
                display_text: "example.test/zoe?a=1&b=2".to_string(),
                url: "example.test/zoe?a=1&b=2".to_string(), // schemeless + query &
                enabled: true,
            },
            SocialLink {
                id: uuid::Uuid::new_v4(),
                platform: "Broken".to_string(),
                display_text: "Broken Link".to_string(),
                url: "not a valid :::// url".to_string(),
                enabled: true,
            },
            SocialLink {
                id: uuid::Uuid::new_v4(),
                platform: "Disabled".to_string(),
                display_text: "SHOULD_NOT_APPEAR".to_string(),
                url: "https://hidden.example.test".to_string(),
                enabled: false,
            },
        ];
        doc.pii_header.custom_fields.push(CustomHeaderField {
            id: uuid::Uuid::new_v4(),
            label: "Hidden".to_string(),
            value: "SECRET_DISABLED_FIELD".to_string(),
            enabled: false,
        });
        doc.body.sections.push(CvSection {
            id: uuid::Uuid::new_v4(),
            origin_item_id: None,
            title: "Summary".to_string(),
            enabled: true,
            kind: SectionKind::Summary {
                text: "Line 1 with <tag> & \"quotes\"\nLine 2\n\nSecond paragraph".to_string(),
            },
        });

        let bytes = compile_to_docx(&doc.pii_header, &doc.body).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();

        let document_xml = read_entry(&mut archive, "word/document.xml");
        let rels_xml = read_entry(&mut archive, "word/_rels/document.xml.rels");
        Document::parse(&document_xml).expect("escaped document.xml must parse cleanly");
        Document::parse(&rels_xml).expect("escaped document.xml.rels must parse cleanly");

        assert!(rels_xml.contains("https://example.test/zoe?a=1&amp;b=2"));
        assert!(!rels_xml.contains("hidden.example.test"));
        assert!(!document_xml.contains("SHOULD_NOT_APPEAR"));
        assert!(!document_xml.contains("SECRET_DISABLED_FIELD"));
        assert!(document_xml.contains("Broken Link"));
        assert!(document_xml.contains("<w:br/>"));
    }

    #[test]
    fn excludes_disabled_sections_entries_and_bullets() {
        let mut doc = sample_root_document();
        doc.body.sections.push(CvSection {
            id: uuid::Uuid::new_v4(),
            origin_item_id: None,
            title: "HIDDEN SECTION".to_string(),
            enabled: false,
            kind: SectionKind::SimpleBulletList {
                items: vec![BulletItem::new("NEVER_RENDER_SECTION")],
            },
        });
        if let Some(SectionKind::TimelineEntries { entries }) = doc
            .body
            .sections
            .iter_mut()
            .find_map(|s| match &mut s.kind {
                SectionKind::TimelineEntries { .. } => Some(&mut s.kind),
                _ => None,
            })
        {
            entries[0].bullets[0].enabled = false;
            entries[0].bullets[0].text = "NEVER_RENDER_BULLET".to_string();
        }

        let bytes = compile_to_docx(&doc.pii_header, &doc.body).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        let document_xml = read_entry(&mut archive, "word/document.xml");

        assert!(!document_xml.contains("HIDDEN SECTION"));
        assert!(!document_xml.contains("NEVER_RENDER_SECTION"));
        assert!(!document_xml.contains("NEVER_RENDER_BULLET"));
    }

    #[test]
    fn empty_document_still_produces_valid_docx() {
        let bytes =
            compile_to_docx(&PiiContactHeader::default(), &SanitizedCvBody::default()).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        let document_xml = read_entry(&mut archive, "word/document.xml");
        Document::parse(&document_xml).expect("empty document.xml must remain valid OOXML");
        assert!(document_xml.contains("<w:p/>"));
    }

    #[test]
    fn roundtrips_vanguardcv_exported_docx_and_excludes_pii_header() {
        let repo = SqliteRepository::in_memory().unwrap();
        seed::seed(&repo).unwrap();
        let root_id = repo.list_roots().unwrap()[0].id;
        let seeded_doc = repo.load(root_id).unwrap();

        let docx_bytes = compile_to_docx(&seeded_doc.pii_header, &seeded_doc.body)
            .expect("DOCX exporter should compile seeded CV cleanly");

        let draft = ImportDraft::from_docx_bytes("VanguardCV_Export.docx", &docx_bytes)
            .expect("DOCX importer should parse VanguardCV's exported .docx cleanly");

        let imported = draft.build_master_document("Reimported DOCX Master");
        assert!(
            imported.pii_header.is_empty(),
            "Personal info header must NOT be populated on import"
        );
        let body_json = serde_json::to_string(&imported.body).unwrap();
        assert!(
            !body_json.contains("Jordan Blake")
                && !body_json.contains("jordan.blake@protonmail.com")
                && !body_json.contains("847-2991"),
            "PII header lines must remain skipped; leaked into body: {body_json}"
        );
        assert!(
            draft.detected_vanguard_format,
            "Importer should recognize VanguardCV's exported .docx layout"
        );
        assert_eq!(
            imported.body.sections.len(),
            5,
            "Expected all 5 seeded sections from VanguardCV DOCX, got {:?}",
            imported
                .body
                .sections
                .iter()
                .map(|s| (&s.title, s.kind_name()))
                .collect::<Vec<_>>()
        );

        match &imported.body.sections[0].kind {
            SectionKind::TimelineEntries { entries } => {
                assert_eq!(entries.len(), 3);
                assert_eq!(
                    entries[0].primary_heading,
                    "Independent Bug Bounty Research"
                );
                assert_eq!(
                    entries[0].secondary_heading.as_deref(),
                    Some("Security Researcher")
                );
                assert!(entries[0].is_current);
                assert_eq!(entries[0].bullets.len(), 3);
                assert_eq!(entries[1].primary_heading, "CrowdStrike");
                assert_eq!(entries[1].bullets.len(), 2);
                assert_eq!(entries[2].primary_heading, "SecureWave Labs");
                assert_eq!(entries[2].bullets.len(), 2);
            }
            other => panic!("expected TimelineEntries for experience, got {other:?}"),
        }

        match &imported.body.sections[2].kind {
            SectionKind::CategorizedInlineList { categories } => {
                assert_eq!(categories.len(), 3);
                assert_eq!(categories[0].category_label, "Soft skills");
                assert_eq!(categories[1].category_label, "Technical skills");
                assert_eq!(categories[2].category_label, "Languages");
            }
            other => panic!("expected CategorizedInlineList for skills, got {other:?}"),
        }
    }
}
