use super::*;

/// User-configurable preferred CV editing workflow persisted in `ui.preferences`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreferredEditMode {
    /// Default: structured CV editor with switchable edit-on-page / print PDF preview.
    #[default]
    Both,
    /// Structured CV editor only; the side panel and full preview stay read-only PDF preview.
    StandardEditorOnly,
    /// Full-page interactive PDF editor only; CVs open directly into full-page on-page editing.
    PdfEditorOnly,
}

impl PreferredEditMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::StandardEditorOnly => "standard_editor_only",
            Self::PdfEditorOnly => "pdf_editor_only",
        }
    }

    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" | "standard_only" | "standard_editor_only" | "normal" | "normal_only" => {
                Self::StandardEditorOnly
            }
            "pdf" | "pdf_only" | "pdf_editor_only" => Self::PdfEditorOnly,
            _ => Self::Both,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Both => "Both editors",
            Self::StandardEditorOnly => "Standard editor only",
            Self::PdfEditorOnly => "PDF editor only",
        }
    }

    /// Returns `true` when in-place editing on the A4 sheet is enabled.
    pub fn allows_on_page_editing(self) -> bool {
        !matches!(self, Self::StandardEditorOnly)
    }

    /// Returns `true` when the structured card editor view is enabled.
    pub fn allows_standard_editor(self) -> bool {
        !matches!(self, Self::PdfEditorOnly)
    }

    /// Primary workspace page opened when launching or returning to a CV.
    pub fn primary_cv_view(self) -> WorkspaceViewPage {
        match self {
            Self::PdfEditorOnly => WorkspaceViewPage::Preview,
            Self::Both | Self::StandardEditorOnly => WorkspaceViewPage::Editor,
        }
    }

    /// Default A4 preview surface mode when opening a CV under this preference.
    pub fn default_preview_mode(self) -> PreviewMode {
        match self {
            Self::StandardEditorOnly => PreviewMode::PdfPrint,
            Self::Both | Self::PdfEditorOnly => PreviewMode::Interactive,
        }
    }

    /// Coerces a requested preview mode to satisfy this edit-mode preference.
    pub fn coerce_preview_mode(self, requested: PreviewMode) -> PreviewMode {
        if self.allows_on_page_editing() {
            requested
        } else {
            PreviewMode::PdfPrint
        }
    }
}

/// Parses persisted `ui.preferences` JSON (or legacy bare theme string) into
/// `(ThemeMode, PreferredEditMode)` with safe defaults.
pub fn parse_ui_preferences(raw: &str) -> (ThemeMode, PreferredEditMode) {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
        let theme = value
            .get("theme")
            .and_then(|t| t.as_str())
            .map(|val| {
                if val.eq_ignore_ascii_case("light") {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                }
            })
            .unwrap_or(ThemeMode::Dark);
        let edit_mode = value
            .get("edit_mode")
            .and_then(|m| m.as_str())
            .map(PreferredEditMode::from_setting)
            .unwrap_or_default();
        return (theme, edit_mode);
    }

    let theme = if raw.trim().eq_ignore_ascii_case("light") {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    (theme, PreferredEditMode::default())
}

/// Serializes UI preferences cleanly for `settings_keys::UI_PREFERENCES`.
pub fn serialize_ui_preferences(theme: ThemeMode, edit_mode: PreferredEditMode) -> String {
    serde_json::json!({
        "theme": match theme {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        },
        "edit_mode": edit_mode.as_str(),
    })
    .to_string()
}

/// Display and interaction mode for the A4 CV preview surface (shared across
/// both the Editor split preview pane and the standalone PDF preview page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    /// Structured A4 template sheet where every text slot is editable in-place
    /// while strictly preserving CV structure, margins, rules, and typography.
    #[default]
    Interactive,
    /// Pixel-exact rasterized Typst A4 PDF bitmap pages for print verification.
    PdfPrint,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteractivePaperMetrics {
    /// Typography and control scale factor (1.0 at 100% zoom on comfortable widths;
    /// never shrinks readable print text and never inflates text when the sheet widens).
    pub scale: f32,
    /// Horizontal white paper margin (left and right padding inside the sheet).
    pub pad_x: f32,
    /// Vertical white paper margin (top and bottom padding inside the sheet).
    pub pad_y: f32,
    /// Grounded minimum height so short CVs feel like a substantial sheet without
    /// stretching into an artificially tall blank tower.
    pub min_height: f32,
}

/// Computes balanced split-preview pane width in WorkspaceViewPage::Editor so both
/// the interactive editable sheet and print PDF preview share the same generous
/// horizontal width while keeping comfortable width (>= 500px) for the left cards.
pub fn compute_split_preview_pane_width(content_width: f32) -> f32 {
    let max_for_preview = (content_width - 500.0).max(400.0);
    (content_width * 0.52).clamp(400.0, max_for_preview.min(780.0))
}

/// Computes balanced interactive paper geometry: wide horizontal measure + generous
/// left/right white margins + compact vertical rhythm so the editable template looks
/// balanced rather than excessively tall, without shrinking font sizes or altering
/// exported PDF/DOCX formatting.
pub fn compute_interactive_paper_metrics(
    target_width: f32,
    zoom: u32,
    is_split: bool,
) -> InteractivePaperMetrics {
    let zoom_factor = (zoom as f32 / 100.0).clamp(0.70, 1.50);
    let width_adapt = (target_width / 640.0).clamp(0.88, 1.0);
    let scale = zoom_factor * width_adapt;

    let pad_x = if is_split {
        (target_width * 0.068).clamp(28.0, 54.0 * zoom_factor)
    } else {
        (target_width * 0.072).clamp(36.0, 72.0 * zoom_factor)
    };
    let pad_y = (28.0 * scale).clamp(20.0, 40.0);
    let min_height = (target_width * 0.68).round();

    InteractivePaperMetrics {
        scale,
        pad_x,
        pad_y,
        min_height,
    }
}

/// Atomic flow element placed onto a paginated interactive A4 sheet so multi-page CVs
/// render as discrete A4 pages while every inline text slot remains fully editable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractiveFlowItem {
    Header,
    SectionHeader {
        section_id: ItemId,
    },
    SummaryBody {
        section_id: ItemId,
    },
    EmptySectionPrompt {
        section_id: ItemId,
    },
    EntryHeader {
        section_id: ItemId,
        entry_id: ItemId,
        is_first_in_section: bool,
    },
    Bullet {
        section_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
    },
    SkillCategory {
        section_id: ItemId,
        category_id: ItemId,
    },
    FooterAddSection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractivePage {
    pub items: Vec<InteractiveFlowItem>,
}

/// Usable content width of an A4 PDF page (595.28pt minus 0.65in left & right margins),
/// matching `assets/templates/classic_serif.typ` and `classic_arabic.typ`.
const PDF_CONTENT_WIDTH_PT: f32 = 501.68;
/// Usable content height of an A4 PDF page (841.89pt minus 0.60in top & bottom margins),
/// matching `assets/templates/classic_serif.typ` and `classic_arabic.typ`.
const PDF_CONTENT_HEIGHT_PT: f32 = 755.49;

fn estimate_wrapped_lines(text: &str, max_width: f32, avg_char_w: f32) -> usize {
    let chars_per_line = (max_width / avg_char_w.max(3.0)).floor().max(12.0) as usize;
    let mut total_lines = 0usize;
    for raw_line in text.split('\n') {
        let len = raw_line.chars().count();
        if len == 0 {
            total_lines += 1;
        } else {
            total_lines += len.div_ceil(chars_per_line);
        }
    }
    total_lines.max(1)
}

fn estimate_pdf_header_height_pt(doc: &CvDocument) -> f32 {
    let header = &doc.pii_header;
    let is_rtl = doc.body.language.is_rtl();
    let mut h = if is_rtl { 24.0_f32 } else { 22.0_f32 }; // 18pt bold name

    if header
        .headline_job_title
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        h += if is_rtl { 18.0 } else { 15.5 }; // 11.5pt bold headline
    }

    let contact_items = header.contact_display_items();
    if !contact_items.is_empty() {
        let joined_len: usize = contact_items
            .iter()
            .map(|it| it.text.chars().count())
            .sum::<usize>()
            + contact_items.len().saturating_sub(1) * 3;
        let rows = ((joined_len as f32 * 4.1) / PDF_CONTENT_WIDTH_PT)
            .ceil()
            .clamp(1.0, 4.0);
        h += rows * if is_rtl { 16.0 } else { 13.5 };
    }

    let enabled_links: Vec<&str> = header
        .social_links
        .iter()
        .filter(|l| l.enabled && (!l.url.trim().is_empty() || !l.display_text.trim().is_empty()))
        .map(|l| {
            let d = l.display_text.trim();
            if !d.is_empty() { d } else { l.url.trim() }
        })
        .collect();
    if !enabled_links.is_empty() {
        let joined_len: usize = enabled_links
            .iter()
            .map(|s| s.chars().count())
            .sum::<usize>()
            + enabled_links.len().saturating_sub(1) * 3;
        let rows = ((joined_len as f32 * 4.1) / PDF_CONTENT_WIDTH_PT)
            .ceil()
            .clamp(1.0, 4.0);
        h += rows * if is_rtl { 16.0 } else { 13.5 };
    }

    h + 6.0
}

/// Estimates the rendered height of `item` in Typst A4 PDF points (independent of
/// desktop viewport width, zoom, or inline edit controls) so each interactive page
/// spans the exact content of one compiled PDF page.
fn estimate_pdf_item_height_pt(
    doc: &CvDocument,
    item: &InteractiveFlowItem,
    is_first_on_page: bool,
) -> f32 {
    let is_rtl = doc.body.language.is_rtl();
    let (line_h, line_step, block_gap, avg_char_w) = if is_rtl {
        (13.0_f32, 19.5_f32, 6.8_f32, 4.30_f32)
    } else {
        (9.5_f32, 14.5_f32, 6.0_f32, 4.25_f32)
    };

    match item {
        InteractiveFlowItem::Header => estimate_pdf_header_height_pt(doc),
        InteractiveFlowItem::SectionHeader { .. } => {
            let above = if is_first_on_page { 0.0 } else { 9.0 };
            let title_and_rule = if is_rtl { 18.5 } else { 15.5 };
            above + title_and_rule
        }
        InteractiveFlowItem::SummaryBody { section_id } => {
            let text = doc
                .body
                .sections
                .iter()
                .find(|s| s.id == *section_id)
                .and_then(|s| match &s.kind {
                    SectionKind::Summary { text } => Some(text.as_str()),
                    _ => None,
                })
                .unwrap_or("");
            if text.trim().is_empty() {
                return 0.0;
            }
            let lines = estimate_wrapped_lines(text, PDF_CONTENT_WIDTH_PT, avg_char_w);
            line_h + (lines - 1) as f32 * line_step + block_gap
        }
        InteractiveFlowItem::EmptySectionPrompt { .. } | InteractiveFlowItem::FooterAddSection => {
            0.0
        }
        InteractiveFlowItem::EntryHeader {
            section_id,
            entry_id,
            is_first_in_section,
        } => {
            let top = if is_first_on_page || *is_first_in_section {
                0.0
            } else {
                8.0
            };
            let entry = find_entry(doc, *section_id, *entry_id);
            let primary_text = entry.map(|e| e.primary_heading.as_str()).unwrap_or("");
            let secondary_text = entry
                .and_then(|e| e.secondary_heading.as_deref())
                .unwrap_or("")
                .trim();
            let p_lines = estimate_wrapped_lines(primary_text, 376.0, avg_char_w * 1.07);
            let mut h = top + line_h + (p_lines - 1) as f32 * line_step;
            if !secondary_text.is_empty() {
                let s_lines =
                    estimate_wrapped_lines(secondary_text, PDF_CONTENT_WIDTH_PT, avg_char_w * 1.05);
                h += block_gap * 0.65 + line_h + (s_lines - 1) as f32 * line_step;
            }
            h + block_gap
        }
        InteractiveFlowItem::Bullet {
            section_id,
            entry_id,
            bullet_id,
        } => {
            let text = find_bullet(doc, *section_id, *entry_id, *bullet_id)
                .map(|b| b.text.as_str())
                .unwrap_or("");
            if text.trim().is_empty() {
                return line_h + block_gap;
            }
            let lines = estimate_wrapped_lines(text, PDF_CONTENT_WIDTH_PT - 12.0, avg_char_w);
            line_h + (lines - 1) as f32 * line_step + block_gap
        }
        InteractiveFlowItem::SkillCategory {
            section_id,
            category_id,
        } => {
            let Some(cat) = find_category(doc, *section_id, *category_id) else {
                return 0.0;
            };
            let joined = cat.joined_items();
            let combined = format!("• {}: {}", cat.category_label, joined);
            let lines = estimate_wrapped_lines(&combined, PDF_CONTENT_WIDTH_PT, avg_char_w);
            line_h + (lines - 1) as f32 * line_step + block_gap
        }
    }
}

fn pack_groups_with_budget(
    doc: &CvDocument,
    groups: &[Vec<InteractiveFlowItem>],
    budget_pt: f32,
) -> Vec<InteractivePage> {
    let mut pages: Vec<InteractivePage> = Vec::new();
    let mut current_items: Vec<InteractiveFlowItem> = Vec::new();
    let mut current_h: f32 = 0.0;

    for group in groups {
        let mut group_h = 0.0_f32;
        for (i, item) in group.iter().enumerate() {
            let is_first = current_items.is_empty() && i == 0;
            group_h += estimate_pdf_item_height_pt(doc, item, is_first);
        }

        if !current_items.is_empty() && current_h + group_h > budget_pt {
            pages.push(InteractivePage {
                items: std::mem::take(&mut current_items),
            });
            current_h = 0.0;
            group_h = 0.0;
            for (i, item) in group.iter().enumerate() {
                group_h += estimate_pdf_item_height_pt(doc, item, i == 0);
            }
        }

        current_items.extend(group.iter().copied());
        current_h += group_h;
    }

    if !current_items.is_empty() || pages.is_empty() {
        pages.push(InteractivePage {
            items: current_items,
        });
    }

    pages
}

fn flow_item_pdf_key(item: &InteractiveFlowItem) -> Option<PdfFlowItemKey> {
    match item {
        InteractiveFlowItem::SectionHeader { section_id } => {
            Some(PdfFlowItemKey::SectionHeader(*section_id))
        }
        InteractiveFlowItem::SummaryBody { section_id } => {
            Some(PdfFlowItemKey::SummaryBody(*section_id))
        }
        InteractiveFlowItem::EntryHeader { entry_id, .. } => {
            Some(PdfFlowItemKey::EntryHeader(*entry_id))
        }
        InteractiveFlowItem::Bullet { bullet_id, .. } => Some(PdfFlowItemKey::Bullet(*bullet_id)),
        InteractiveFlowItem::SkillCategory { category_id, .. } => {
            Some(PdfFlowItemKey::SkillCategory(*category_id))
        }
        InteractiveFlowItem::Header
        | InteractiveFlowItem::EmptySectionPrompt { .. }
        | InteractiveFlowItem::FooterAddSection => None,
    }
}

/// Maps document-ordered interactive items directly onto the exact 0-based PDF
/// pages reported by Typst's layout introspector.
///
/// Uncompiled empty drafts (e.g. a newly added blank bullet or empty section)
/// stay attached to their parent/preceding item's page so in-place editing
/// remains uninterrupted. Returns `None` if `layout` has no matching items or
/// is out of order relative to a freshly reordered document, allowing a clean
/// fallback until the next background Typst compile completes.
fn try_partition_from_pdf_layout(
    items: &[InteractiveFlowItem],
    layout: &PdfPageLayout,
) -> Option<Vec<InteractivePage>> {
    if layout.page_count == 0 {
        return None;
    }
    if layout.page_count == 1 {
        return Some(vec![InteractivePage {
            items: items.to_vec(),
        }]);
    }

    let mut pages: Vec<InteractivePage> = (0..layout.page_count)
        .map(|_| InteractivePage { items: Vec::new() })
        .collect();
    let mut current_page = 0usize;
    let mut matched_items = 0usize;

    for &item in items {
        if matches!(item, InteractiveFlowItem::Header) {
            pages[0].items.push(item);
            continue;
        }
        if let Some(key) = flow_item_pdf_key(&item)
            && let Some(&pdf_page) = layout.item_pages.get(&key)
        {
            let clamped_page = pdf_page.min(layout.page_count - 1);
            if clamped_page < current_page {
                // Layout is stale across a recent section/entry reorder.
                return None;
            }
            matched_items += 1;
            current_page = clamped_page;
        }
        pages[current_page].items.push(item);
    }

    if matched_items == 0 {
        return None;
    }

    pages.retain(|p| !p.items.is_empty());
    Some(pages)
}

/// Partitions the interactive CV sheet into discrete pages whose content matches
/// the compiled A4 PDF 1-to-1 (independent of desktop window width or zoom) while
/// preserving full in-place text editing.
///
/// When `pdf_layout` is available from the live Typst compiler, every rendered
/// section header, summary, timeline entry, bullet, and skill category is placed
/// on the exact 0-based page Typst assigned it. Before the first compile finishes
/// (or if compilation fails), falls back to a PDF-point height estimate with
/// keep-with-next anti-orphan grouping.
pub fn partition_interactive_pages(
    doc: &CvDocument,
    pdf_layout: Option<&PdfPageLayout>,
) -> Vec<InteractivePage> {
    // Build atomic keep-with-next groups in exact document order.
    let mut groups: Vec<Vec<InteractiveFlowItem>> = Vec::new();
    groups.push(vec![InteractiveFlowItem::Header]);

    for sec in doc.body.sections.iter().filter(|s| s.enabled) {
        let sec_header = InteractiveFlowItem::SectionHeader { section_id: sec.id };
        match &sec.kind {
            SectionKind::Summary { .. } => {
                groups.push(vec![
                    sec_header,
                    InteractiveFlowItem::SummaryBody { section_id: sec.id },
                ]);
            }
            SectionKind::TimelineEntries { entries } => {
                let active_entries: Vec<&TimelineEntry> =
                    entries.iter().filter(|e| e.enabled).collect();
                if active_entries.is_empty() {
                    groups.push(vec![
                        sec_header,
                        InteractiveFlowItem::EmptySectionPrompt { section_id: sec.id },
                    ]);
                } else {
                    for (entry_idx, entry) in active_entries.iter().enumerate() {
                        let active_bullets: Vec<&BulletItem> =
                            entry.bullets.iter().filter(|b| b.enabled).collect();
                        let mut head_group = Vec::new();
                        if entry_idx == 0 {
                            head_group.push(sec_header);
                        }
                        head_group.push(InteractiveFlowItem::EntryHeader {
                            section_id: sec.id,
                            entry_id: entry.id,
                            is_first_in_section: entry_idx == 0,
                        });
                        if let Some(first_bullet) = active_bullets.first() {
                            head_group.push(InteractiveFlowItem::Bullet {
                                section_id: sec.id,
                                entry_id: Some(entry.id),
                                bullet_id: first_bullet.id,
                            });
                        }
                        groups.push(head_group);
                        for bullet in active_bullets.iter().skip(1) {
                            groups.push(vec![InteractiveFlowItem::Bullet {
                                section_id: sec.id,
                                entry_id: Some(entry.id),
                                bullet_id: bullet.id,
                            }]);
                        }
                    }
                }
            }
            SectionKind::CategorizedInlineList { categories } => {
                let active_cats: Vec<&SkillCategoryItem> =
                    categories.iter().filter(|c| c.enabled).collect();
                if active_cats.is_empty() {
                    groups.push(vec![
                        sec_header,
                        InteractiveFlowItem::EmptySectionPrompt { section_id: sec.id },
                    ]);
                } else {
                    for (cat_idx, cat) in active_cats.iter().enumerate() {
                        let mut grp = Vec::new();
                        if cat_idx == 0 {
                            grp.push(sec_header);
                        }
                        grp.push(InteractiveFlowItem::SkillCategory {
                            section_id: sec.id,
                            category_id: cat.id,
                        });
                        groups.push(grp);
                    }
                }
            }
            SectionKind::SimpleBulletList { items } => {
                let active_items: Vec<&BulletItem> = items.iter().filter(|i| i.enabled).collect();
                if active_items.is_empty() {
                    groups.push(vec![
                        sec_header,
                        InteractiveFlowItem::EmptySectionPrompt { section_id: sec.id },
                    ]);
                } else {
                    for (item_idx, item) in active_items.iter().enumerate() {
                        let mut grp = Vec::new();
                        if item_idx == 0 {
                            grp.push(sec_header);
                        }
                        grp.push(InteractiveFlowItem::Bullet {
                            section_id: sec.id,
                            entry_id: None,
                            bullet_id: item.id,
                        });
                        groups.push(grp);
                    }
                }
            }
        }
    }

    let mut pages = if groups.len() <= 1 {
        vec![InteractivePage {
            items: groups.into_iter().flatten().collect(),
        }]
    } else if let Some(layout) = pdf_layout
        && let Some(exact) = try_partition_from_pdf_layout(
            &groups.iter().flatten().copied().collect::<Vec<_>>(),
            layout,
        )
    {
        exact
    } else {
        pack_groups_with_budget(doc, &groups, PDF_CONTENT_HEIGHT_PT)
    };

    if let Some(last) = pages.last_mut() {
        last.items.push(InteractiveFlowItem::FooterAddSection);
    } else {
        pages.push(InteractivePage {
            items: vec![InteractiveFlowItem::FooterAddSection],
        });
    }

    pages
}
/// Identifies a single bounded text slot inside the structured CV template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewEditTarget {
    FullName,
    Headline,
    ContactField(ContactFieldKey),
    SocialLinkDisplay {
        link_id: ItemId,
    },
    CustomFieldLabel {
        field_id: ItemId,
    },
    CustomFieldValue {
        field_id: ItemId,
    },
    SectionTitle {
        section_id: ItemId,
    },
    SummaryText {
        section_id: ItemId,
    },
    EntryPrimary {
        section_id: ItemId,
        entry_id: ItemId,
    },
    EntrySecondary {
        section_id: ItemId,
        entry_id: ItemId,
    },
    EntryStartDate {
        section_id: ItemId,
        entry_id: ItemId,
    },
    EntryEndDate {
        section_id: ItemId,
        entry_id: ItemId,
    },
    BulletText {
        section_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
    },
    CategoryLabel {
        section_id: ItemId,
        category_id: ItemId,
    },
    CategoryItems {
        section_id: ItemId,
        category_id: ItemId,
    },
}

#[derive(Debug, Clone)]
pub struct PreviewSlotConfig {
    pub multiline: bool,
    pub auto_grow: bool,
    pub centered: bool,
    pub rtl: bool,
    pub submit_on_enter: bool,
    pub placeholder: String,
}

/// Reads the current raw string for `target` from `doc`.
pub fn read_preview_target_value(doc: &CvDocument, target: &PreviewEditTarget) -> Option<String> {
    let language = doc.body.language;
    let is_rtl = language.is_rtl();
    match target {
        PreviewEditTarget::FullName => Some(doc.pii_header.full_name.clone()),
        PreviewEditTarget::Headline => Some(
            doc.pii_header
                .headline_job_title
                .clone()
                .unwrap_or_default(),
        ),
        PreviewEditTarget::ContactField(field) => {
            let val = match field {
                ContactFieldKey::Email => doc.pii_header.email.clone(),
                ContactFieldKey::Phone => doc.pii_header.phone.clone(),
                ContactFieldKey::Location => doc.pii_header.location.clone(),
            };
            Some(val.unwrap_or_default())
        }
        PreviewEditTarget::SocialLinkDisplay { link_id } => doc
            .pii_header
            .social_links
            .iter()
            .find(|l| l.id == *link_id)
            .map(|l| {
                if !l.display_text.is_empty() {
                    l.display_text.clone()
                } else {
                    l.url.clone()
                }
            }),
        PreviewEditTarget::CustomFieldLabel { field_id } => doc
            .pii_header
            .custom_fields
            .iter()
            .find(|f| f.id == *field_id)
            .map(|f| f.label.clone()),
        PreviewEditTarget::CustomFieldValue { field_id } => doc
            .pii_header
            .custom_fields
            .iter()
            .find(|f| f.id == *field_id)
            .map(|f| f.value.clone()),
        PreviewEditTarget::SectionTitle { section_id } => doc
            .body
            .sections
            .iter()
            .find(|s| s.id == *section_id)
            .map(|s| s.title.clone()),
        PreviewEditTarget::SummaryText { section_id } => doc
            .body
            .sections
            .iter()
            .find(|s| s.id == *section_id)
            .and_then(|s| match &s.kind {
                SectionKind::Summary { text } => Some(text.clone()),
                _ => None,
            }),
        PreviewEditTarget::EntryPrimary {
            section_id,
            entry_id,
        } => find_entry(doc, *section_id, *entry_id).map(|e| e.primary_heading.clone()),
        PreviewEditTarget::EntrySecondary {
            section_id,
            entry_id,
        } => find_entry(doc, *section_id, *entry_id)
            .map(|e| e.secondary_heading.clone().unwrap_or_default()),
        PreviewEditTarget::EntryStartDate {
            section_id,
            entry_id,
        } => find_entry(doc, *section_id, *entry_id).map(|e| e.start_date.clone()),
        PreviewEditTarget::EntryEndDate {
            section_id,
            entry_id,
        } => find_entry(doc, *section_id, *entry_id).map(|e| {
            if e.is_current {
                language.currently_label().to_string()
            } else {
                e.end_date.clone().unwrap_or_default()
            }
        }),
        PreviewEditTarget::BulletText {
            section_id,
            entry_id,
            bullet_id,
        } => find_bullet(doc, *section_id, *entry_id, *bullet_id).map(|b| b.text.clone()),
        PreviewEditTarget::CategoryLabel {
            section_id,
            category_id,
        } => find_category(doc, *section_id, *category_id).map(|c| c.category_label.clone()),
        PreviewEditTarget::CategoryItems {
            section_id,
            category_id,
        } => find_category(doc, *section_id, *category_id).map(|c| {
            let default_sep = if is_rtl { "، " } else { ", " };
            let sep = if c.separator.is_empty() {
                default_sep
            } else {
                c.separator.as_str()
            };
            c.items.join(sep)
        }),
    }
}

/// Returns the `TextInput` layout and placeholder behavior for `target`.
pub fn preview_target_config(doc: &CvDocument, target: &PreviewEditTarget) -> PreviewSlotConfig {
    let is_rtl = doc.body.language.is_rtl();
    match target {
        PreviewEditTarget::FullName => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: true,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "الاسم الكامل".to_string()
            } else {
                "Your Full Name".to_string()
            },
        },
        PreviewEditTarget::Headline => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: true,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "المسمى الوظيفي / التخصص المهني".to_string()
            } else {
                "Professional Headline / Target Role".to_string()
            },
        },
        PreviewEditTarget::ContactField(field) => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl && !field.force_ltr_in_rtl(),
            submit_on_enter: true,
            placeholder: match (field, is_rtl) {
                (ContactFieldKey::Email, _) => "name@example.com".to_string(),
                (ContactFieldKey::Phone, true) => "+966 50 000 0000".to_string(),
                (ContactFieldKey::Phone, false) => "+1 (555) 000-0000".to_string(),
                (ContactFieldKey::Location, true) => "المدينة، الدولة".to_string(),
                (ContactFieldKey::Location, false) => "City, Country".to_string(),
            },
        },
        PreviewEditTarget::SocialLinkDisplay { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: false,
            submit_on_enter: true,
            placeholder: "linkedin.com/in/handle".to_string(),
        },
        PreviewEditTarget::CustomFieldLabel { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "العنوان".to_string()
            } else {
                "Label".to_string()
            },
        },
        PreviewEditTarget::CustomFieldValue { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "القيمة".to_string()
            } else {
                "Value".to_string()
            },
        },
        PreviewEditTarget::SectionTitle { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "عنوان القسم".to_string()
            } else {
                "SECTION TITLE".to_string()
            },
        },
        PreviewEditTarget::SummaryText { .. } => PreviewSlotConfig {
            multiline: true,
            auto_grow: true,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: false,
            placeholder: if is_rtl {
                "اكتب ملخصاً مهنياً موجزاً يبرز خبراتك وإنجازاتك…".to_string()
            } else {
                "Write a concise summary highlighting your core expertise and impact…".to_string()
            },
        },
        PreviewEditTarget::EntryPrimary { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "اسم الشركة أو المؤسسة".to_string()
            } else {
                "Organization or University".to_string()
            },
        },
        PreviewEditTarget::EntrySecondary { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "المسمى الوظيفي أو الدرجة العلمية".to_string()
            } else {
                "Role or Qualification".to_string()
            },
        },
        PreviewEditTarget::EntryStartDate { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "تاريخ البدء".to_string()
            } else {
                "Start date".to_string()
            },
        },
        PreviewEditTarget::EntryEndDate { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "تاريخ الانتهاء أو حالياً".to_string()
            } else {
                "End date or Present".to_string()
            },
        },
        PreviewEditTarget::BulletText { .. } => PreviewSlotConfig {
            multiline: true,
            auto_grow: true,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "صف الإنجاز والأثر القابل للقياس…".to_string()
            } else {
                "Describe your achievement and measurable impact…".to_string()
            },
        },
        PreviewEditTarget::CategoryLabel { .. } => PreviewSlotConfig {
            multiline: false,
            auto_grow: false,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "التصنيف".to_string()
            } else {
                "Category".to_string()
            },
        },
        PreviewEditTarget::CategoryItems { .. } => PreviewSlotConfig {
            multiline: true,
            auto_grow: true,
            centered: false,
            rtl: is_rtl,
            submit_on_enter: true,
            placeholder: if is_rtl {
                "مهارات مفصولة بفواصل…".to_string()
            } else {
                "Comma-separated skills…".to_string()
            },
        },
    }
}

/// Applies a live keystroke update to `doc` for `target`. Returns `true` if `doc` changed.
pub fn apply_preview_target_live(
    doc: &mut CvDocument,
    target: &PreviewEditTarget,
    raw_text: &str,
) -> bool {
    match target {
        PreviewEditTarget::FullName => {
            if doc.pii_header.full_name != raw_text {
                doc.pii_header.full_name = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::Headline => {
            let next = if raw_text.is_empty() {
                None
            } else {
                Some(raw_text.to_string())
            };
            if doc.pii_header.headline_job_title != next {
                doc.pii_header.headline_job_title = next;
                return true;
            }
        }
        PreviewEditTarget::ContactField(field) => {
            let next = if raw_text.is_empty() {
                None
            } else {
                Some(raw_text.to_string())
            };
            let slot = match field {
                ContactFieldKey::Email => &mut doc.pii_header.email,
                ContactFieldKey::Phone => &mut doc.pii_header.phone,
                ContactFieldKey::Location => &mut doc.pii_header.location,
            };
            if *slot != next {
                *slot = next;
                return true;
            }
        }
        PreviewEditTarget::SocialLinkDisplay { link_id } => {
            if let Some(link) = doc
                .pii_header
                .social_links
                .iter_mut()
                .find(|l| l.id == *link_id)
                && link.display_text != raw_text
            {
                link.display_text = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::CustomFieldLabel { field_id } => {
            if let Some(field) = doc
                .pii_header
                .custom_fields
                .iter_mut()
                .find(|f| f.id == *field_id)
                && field.label != raw_text
            {
                field.label = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::CustomFieldValue { field_id } => {
            if let Some(field) = doc
                .pii_header
                .custom_fields
                .iter_mut()
                .find(|f| f.id == *field_id)
                && field.value != raw_text
            {
                field.value = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::SectionTitle { section_id } => {
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == *section_id)
                && sec.title != raw_text
            {
                sec.title = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::SummaryText { section_id } => {
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == *section_id)
                && let SectionKind::Summary { text } = &mut sec.kind
                && *text != raw_text
            {
                *text = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::EntryPrimary {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id)
                && entry.primary_heading != raw_text
            {
                entry.primary_heading = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::EntrySecondary {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id) {
                let next = if raw_text.is_empty() {
                    None
                } else {
                    Some(raw_text.to_string())
                };
                if entry.secondary_heading != next {
                    entry.secondary_heading = next;
                    return true;
                }
            }
        }
        PreviewEditTarget::EntryStartDate {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id)
                && entry.start_date != raw_text
            {
                entry.start_date = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::EntryEndDate {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id) {
                if is_current_keyword(raw_text) {
                    if !entry.is_current || entry.end_date.is_some() {
                        entry.is_current = true;
                        entry.end_date = None;
                        return true;
                    }
                } else {
                    let next = if raw_text.is_empty() {
                        None
                    } else {
                        Some(raw_text.to_string())
                    };
                    if entry.is_current || entry.end_date != next {
                        entry.is_current = false;
                        entry.end_date = next;
                        return true;
                    }
                }
            }
        }
        PreviewEditTarget::BulletText {
            section_id,
            entry_id,
            bullet_id,
        } => {
            if let Some(bullet) = find_bullet_mut(doc, *section_id, *entry_id, *bullet_id)
                && bullet.text != raw_text
            {
                bullet.text = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::CategoryLabel {
            section_id,
            category_id,
        } => {
            if let Some(cat) = find_category_mut(doc, *section_id, *category_id)
                && cat.category_label != raw_text
            {
                cat.category_label = raw_text.to_string();
                return true;
            }
        }
        PreviewEditTarget::CategoryItems {
            section_id,
            category_id,
        } => {
            if let Some(cat) = find_category_mut(doc, *section_id, *category_id) {
                let parsed = parse_skill_items(raw_text, &cat.separator);
                if cat.items != parsed {
                    cat.items = parsed;
                    return true;
                }
            }
        }
    }
    false
}

/// Finalizes `target` when inline editing finishes (trims whitespace and enforces
/// template structural fallbacks so required headings/slots can never be erased
/// into unclickable blank space).
pub fn finalize_preview_target(doc: &mut CvDocument, target: &PreviewEditTarget) -> bool {
    let is_rtl = doc.body.language.is_rtl();
    let mut changed = false;

    match target {
        PreviewEditTarget::FullName => {
            let trimmed = doc.pii_header.full_name.trim().to_string();
            let next = if trimmed.is_empty() {
                if is_rtl {
                    "الاسم الكامل".to_string()
                } else {
                    "Your Full Name".to_string()
                }
            } else {
                trimmed
            };
            if doc.pii_header.full_name != next {
                doc.pii_header.full_name = next;
                changed = true;
            }
        }
        PreviewEditTarget::Headline => {
            let next = doc
                .pii_header
                .headline_job_title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if doc.pii_header.headline_job_title != next {
                doc.pii_header.headline_job_title = next;
                changed = true;
            }
        }
        PreviewEditTarget::ContactField(field) => {
            let slot = match field {
                ContactFieldKey::Email => &mut doc.pii_header.email,
                ContactFieldKey::Phone => &mut doc.pii_header.phone,
                ContactFieldKey::Location => &mut doc.pii_header.location,
            };
            let next = slot
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if *slot != next {
                *slot = next;
                changed = true;
            }
        }
        PreviewEditTarget::SocialLinkDisplay { link_id } => {
            if let Some(link) = doc
                .pii_header
                .social_links
                .iter_mut()
                .find(|l| l.id == *link_id)
            {
                let trimmed = link.display_text.trim().to_string();
                let next_display = if trimmed.is_empty() {
                    if !link.url.trim().is_empty() {
                        link.url.trim().to_string()
                    } else {
                        "linkedin.com/in/your-handle".to_string()
                    }
                } else {
                    trimmed
                };
                if link.display_text != next_display {
                    link.display_text = next_display.clone();
                    changed = true;
                }
                if link.url.trim().is_empty() || link.url.contains("your-handle") {
                    let next_url = if next_display.starts_with("http://")
                        || next_display.starts_with("https://")
                    {
                        next_display
                    } else {
                        format!("https://{next_display}")
                    };
                    if link.url != next_url {
                        link.url = next_url;
                        changed = true;
                    }
                }
            }
        }
        PreviewEditTarget::CustomFieldLabel { field_id } => {
            if let Some(field) = doc
                .pii_header
                .custom_fields
                .iter_mut()
                .find(|f| f.id == *field_id)
            {
                let trimmed = field.label.trim().to_string();
                if field.label != trimmed {
                    field.label = trimmed;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::CustomFieldValue { field_id } => {
            if let Some(field) = doc
                .pii_header
                .custom_fields
                .iter_mut()
                .find(|f| f.id == *field_id)
            {
                let trimmed = field.value.trim().to_string();
                if field.value != trimmed {
                    field.value = trimmed;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::SectionTitle { section_id } => {
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == *section_id) {
                let trimmed = sec.title.trim().to_string();
                let next = if trimmed.is_empty() {
                    default_section_title_for_kind(&sec.kind, is_rtl).to_string()
                } else {
                    trimmed
                };
                if sec.title != next {
                    sec.title = next;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::SummaryText { section_id } => {
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == *section_id)
                && let SectionKind::Summary { text } = &mut sec.kind
            {
                let trimmed = text.trim().to_string();
                if *text != trimmed {
                    *text = trimmed;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::EntryPrimary {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id) {
                let trimmed = entry.primary_heading.trim().to_string();
                let next = if trimmed.is_empty() {
                    if is_rtl {
                        "اسم الجهة أو المؤسسة".to_string()
                    } else {
                        "Organization / Institution".to_string()
                    }
                } else {
                    trimmed
                };
                if entry.primary_heading != next {
                    entry.primary_heading = next;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::EntrySecondary {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id) {
                let next = entry
                    .secondary_heading
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                if entry.secondary_heading != next {
                    entry.secondary_heading = next;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::EntryStartDate {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id) {
                let trimmed = entry.start_date.trim().to_string();
                if entry.start_date != trimmed {
                    entry.start_date = trimmed;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::EntryEndDate {
            section_id,
            entry_id,
        } => {
            if let Some(entry) = find_entry_mut(doc, *section_id, *entry_id)
                && !entry.is_current
            {
                let raw = entry.end_date.clone().unwrap_or_default();
                if is_current_keyword(&raw) {
                    entry.is_current = true;
                    entry.end_date = None;
                    changed = true;
                } else {
                    let next = {
                        let t = raw.trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t.to_string())
                        }
                    };
                    if entry.end_date != next {
                        entry.end_date = next;
                        changed = true;
                    }
                }
            }
        }
        PreviewEditTarget::BulletText {
            section_id,
            entry_id,
            bullet_id,
        } => {
            if let Some(bullet) = find_bullet_mut(doc, *section_id, *entry_id, *bullet_id) {
                let trimmed = bullet.text.trim().to_string();
                let next = if trimmed.is_empty() {
                    if is_rtl {
                        "اكتب الإنجاز أو التفصيل هنا…".to_string()
                    } else {
                        "Click to describe your achievement…".to_string()
                    }
                } else {
                    trimmed
                };
                if bullet.text != next {
                    bullet.text = next;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::CategoryLabel {
            section_id,
            category_id,
        } => {
            if let Some(cat) = find_category_mut(doc, *section_id, *category_id) {
                let trimmed = cat.category_label.trim().to_string();
                let next = if trimmed.is_empty() {
                    if is_rtl {
                        "التصنيف".to_string()
                    } else {
                        "Category".to_string()
                    }
                } else {
                    trimmed
                };
                if cat.category_label != next {
                    cat.category_label = next;
                    changed = true;
                }
            }
        }
        PreviewEditTarget::CategoryItems {
            section_id,
            category_id,
        } => {
            if let Some(cat) = find_category_mut(doc, *section_id, *category_id)
                && cat.items.is_empty()
            {
                cat.items = vec![if is_rtl {
                    "أضف مهارة".to_string()
                } else {
                    "Add skill".to_string()
                }];
                changed = true;
            }
        }
    }

    changed
}

fn default_section_title_for_kind(kind: &SectionKind, is_rtl: bool) -> &'static str {
    match (kind, is_rtl) {
        (SectionKind::Summary { .. }, false) => "Professional summary",
        (SectionKind::Summary { .. }, true) => "الملخص المهني",
        (SectionKind::TimelineEntries { .. }, false) => "Experience",
        (SectionKind::TimelineEntries { .. }, true) => "الخبرات",
        (SectionKind::CategorizedInlineList { .. }, false) => "Skills & others",
        (SectionKind::CategorizedInlineList { .. }, true) => "المهارات وغيرها",
        (SectionKind::SimpleBulletList { .. }, false) => "Certifications & awards",
        (SectionKind::SimpleBulletList { .. }, true) => "الشهادات والجوائز",
    }
}

fn is_current_keyword(raw: &str) -> bool {
    let norm = raw
        .trim()
        .trim_matches(['(', ')'])
        .trim()
        .to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "currently" | "current" | "present" | "now" | "حالياً" | "حاليا" | "حتى الآن"
    )
}

fn parse_skill_items(raw_text: &str, separator: &str) -> Vec<String> {
    let sep_trim = separator.trim();
    if !sep_trim.is_empty() && raw_text.contains(sep_trim) && sep_trim != "," && sep_trim != "،" {
        raw_text
            .split(sep_trim)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    } else {
        raw_text
            .split([',', '،', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }
}

fn find_entry(doc: &CvDocument, section_id: ItemId, entry_id: ItemId) -> Option<&TimelineEntry> {
    doc.body
        .sections
        .iter()
        .find(|s| s.id == section_id)
        .and_then(|sec| match &sec.kind {
            SectionKind::TimelineEntries { entries } => entries.iter().find(|e| e.id == entry_id),
            _ => None,
        })
}

fn find_entry_mut(
    doc: &mut CvDocument,
    section_id: ItemId,
    entry_id: ItemId,
) -> Option<&mut TimelineEntry> {
    doc.body
        .sections
        .iter_mut()
        .find(|s| s.id == section_id)
        .and_then(|sec| match &mut sec.kind {
            SectionKind::TimelineEntries { entries } => {
                entries.iter_mut().find(|e| e.id == entry_id)
            }
            _ => None,
        })
}

fn find_bullet(
    doc: &CvDocument,
    section_id: ItemId,
    entry_id: Option<ItemId>,
    bullet_id: ItemId,
) -> Option<&BulletItem> {
    let sec = doc.body.sections.iter().find(|s| s.id == section_id)?;
    match &sec.kind {
        SectionKind::TimelineEntries { entries } => {
            let eid = entry_id?;
            entries
                .iter()
                .find(|e| e.id == eid)?
                .bullets
                .iter()
                .find(|b| b.id == bullet_id)
        }
        SectionKind::SimpleBulletList { items } => items.iter().find(|b| b.id == bullet_id),
        _ => None,
    }
}

fn find_bullet_mut(
    doc: &mut CvDocument,
    section_id: ItemId,
    entry_id: Option<ItemId>,
    bullet_id: ItemId,
) -> Option<&mut BulletItem> {
    let sec = doc.body.sections.iter_mut().find(|s| s.id == section_id)?;
    match &mut sec.kind {
        SectionKind::TimelineEntries { entries } => {
            let eid = entry_id?;
            entries
                .iter_mut()
                .find(|e| e.id == eid)?
                .bullets
                .iter_mut()
                .find(|b| b.id == bullet_id)
        }
        SectionKind::SimpleBulletList { items } => items.iter_mut().find(|b| b.id == bullet_id),
        _ => None,
    }
}

fn find_category(
    doc: &CvDocument,
    section_id: ItemId,
    category_id: ItemId,
) -> Option<&SkillCategoryItem> {
    doc.body
        .sections
        .iter()
        .find(|s| s.id == section_id)
        .and_then(|sec| match &sec.kind {
            SectionKind::CategorizedInlineList { categories } => {
                categories.iter().find(|c| c.id == category_id)
            }
            _ => None,
        })
}

fn find_category_mut(
    doc: &mut CvDocument,
    section_id: ItemId,
    category_id: ItemId,
) -> Option<&mut SkillCategoryItem> {
    doc.body
        .sections
        .iter_mut()
        .find(|s| s.id == section_id)
        .and_then(|sec| match &mut sec.kind {
            SectionKind::CategorizedInlineList { categories } => {
                categories.iter_mut().find(|c| c.id == category_id)
            }
            _ => None,
        })
}

impl WorkspaceView {
    /// Returns the memoized interactive A4 page partition for `doc`, recomputing
    /// only when the document identity, version/timestamp, or compiled Typst
    /// layout revision changes.
    pub fn cached_interactive_pages(&self, doc: &CvDocument) -> std::rc::Rc<Vec<InteractivePage>> {
        let updated_at_nanos = doc.updated_at.timestamp_nanos_opt().unwrap_or(0);
        let layout = (self.rendered_doc_id == Some(doc.id))
            .then_some(self.rendered_page_layout.as_ref())
            .flatten();
        let layout_revision = layout.map(|_| self.rendered_layout_revision);

        if let Some(cached) = self.interactive_pages_cache.borrow().as_ref()
            && cached.doc_id == doc.id
            && cached.doc_version == doc.version
            && cached.updated_at_nanos == updated_at_nanos
            && cached.layout_revision == layout_revision
        {
            return std::rc::Rc::clone(&cached.pages);
        }
        let pages = std::rc::Rc::new(partition_interactive_pages(doc, layout));
        *self.interactive_pages_cache.borrow_mut() = Some(CachedInteractivePages {
            doc_id: doc.id,
            doc_version: doc.version,
            updated_at_nanos,
            layout_revision,
            pages: std::rc::Rc::clone(&pages),
        });
        pages
    }

    pub fn set_preview_mode(&mut self, mode: PreviewMode, cx: &mut Context<Self>) {
        let effective = self.preferred_edit_mode.coerce_preview_mode(mode);
        if self.preview_mode == effective {
            return;
        }
        self.commit_preview_inline_edit(cx);
        self.preview_mode = effective;
        self.clamp_preview_scroll(true);
        self.clamp_preview_scroll(false);
        if effective == PreviewMode::PdfPrint {
            self.flush_pending_now();
            self.trigger_pdf_preview_render(cx);
        }
        cx.notify();
    }

    pub fn begin_preview_inline_edit(
        &mut self,
        target: PreviewEditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.preferred_edit_mode.allows_on_page_editing() {
            return;
        }
        if self.active_preview_edit.as_ref() == Some(&target) {
            self.preview_inline_input.read(cx).focus(window);
            return;
        }

        // Finalize any previously open slot before focusing the next one.
        self.commit_preview_inline_edit(cx);

        let Some(doc) = self.active_document() else {
            return;
        };
        let active_doc_id = doc.id;
        let Some(initial_value) = read_preview_target_value(doc, &target) else {
            return;
        };
        let cfg = preview_target_config(doc, &target);
        self.doc_history.break_inline_group(active_doc_id);

        let paper_ink = match &target {
            PreviewEditTarget::SocialLinkDisplay { .. } => self.theme.paper_link,
            PreviewEditTarget::Headline => self.theme.paper_secondary,
            PreviewEditTarget::ContactField(_)
            | PreviewEditTarget::CustomFieldLabel { .. }
            | PreviewEditTarget::CustomFieldValue { .. } => self.theme.paper_muted,
            PreviewEditTarget::SummaryText { .. }
            | PreviewEditTarget::BulletText { .. }
            | PreviewEditTarget::CategoryItems { .. } => self.theme.paper_body,
            _ => self.theme.paper_text,
        };
        let paper_placeholder = self.theme.paper_placeholder_ink;
        let paper_selection = self.theme.paper_selection_bg;

        self.active_preview_edit = Some(target);
        self.preview_inline_input.update(cx, |input, cx| {
            input.set_inherit_text_style(true);
            input.set_multiline(cfg.multiline);
            input.set_auto_grow(cfg.auto_grow);
            input.set_centered(cfg.centered);
            input.set_rtl(cfg.rtl);
            input.set_submit_on_enter(cfg.submit_on_enter);
            input.set_placeholder(cfg.placeholder);
            input.set_paper_colors(
                Some(paper_ink),
                Some(paper_placeholder),
                Some(paper_selection),
            );
            input.set_value(initial_value);
            input.focus(window);
            cx.notify();
        });
        cx.notify();
    }

    pub fn apply_preview_inline_change(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(target) = self.active_preview_edit.clone() else {
            return;
        };
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut changed = false;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            changed = apply_preview_target_live(doc, &target, text);
        }
        if changed {
            self.persist_active_doc_with_history(HistoryCommit::CoalesceInline(target), cx);
            cx.notify();
        }
    }

    pub fn commit_preview_inline_edit(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.active_preview_edit.take() else {
            return;
        };
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut changed = false;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            changed = finalize_preview_target(doc, &target);
        }
        if changed {
            self.persist_active_doc_with_history(HistoryCommit::FinalizeInline(target), cx);
        } else {
            self.doc_history.break_inline_group(active_id);
        }
        cx.notify();
    }

    pub fn cancel_or_commit_preview_inline_edit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.active_preview_edit.is_some() {
            self.commit_preview_inline_edit(cx);
            true
        } else {
            false
        }
    }

    // -----------------------------------------------------------------------
    // Structured Template Block Additions & Removals Inside Preview
    // -----------------------------------------------------------------------

    pub fn preview_add_timeline_entry(
        &mut self,
        section_id: ItemId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut new_entry_id = None;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let is_rtl = doc.body.language.is_rtl();
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                && let SectionKind::TimelineEntries { entries } = &mut sec.kind
            {
                let entry = TimelineEntry {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    enabled: true,
                    primary_heading: if is_rtl {
                        "اسم الجهة أو المؤسسة".to_string()
                    } else {
                        "Organization / Institution".to_string()
                    },
                    secondary_heading: Some(if is_rtl {
                        "المسمى الوظيفي أو الدرجة العلمية".to_string()
                    } else {
                        "Role / Qualification".to_string()
                    }),
                    start_date: if is_rtl {
                        "يناير 2024".to_string()
                    } else {
                        "Jan 2024".to_string()
                    },
                    end_date: None,
                    is_current: true,
                    bullets: vec![BulletItem::new(if is_rtl {
                        "اكتب أبرز الإنجازات والأثر المحقق هنا…"
                    } else {
                        "Describe key accomplishments and measurable impact…"
                    })],
                    tags: Vec::new(),
                };
                new_entry_id = Some(entry.id);
                entries.push(entry);
            }
        }
        if let Some(entry_id) = new_entry_id {
            self.expanded_sections.insert(section_id, true);
            self.expanded_entries.insert(entry_id, true);
            self.persist_active_doc(cx);
            self.begin_preview_inline_edit(
                PreviewEditTarget::EntryPrimary {
                    section_id,
                    entry_id,
                },
                window,
                cx,
            );
            self.preview_inline_input.update(cx, |input, cx| {
                input.buffer.select_all();
                cx.notify();
            });
        }
    }

    pub fn preview_delete_timeline_entry(
        &mut self,
        section_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
        {
            entries.retain(|e| e.id != entry_id);
        }
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        cx.notify();
    }

    pub fn preview_toggle_entry_current(
        &mut self,
        section_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let is_rtl = doc.body.language.is_rtl();
            if let Some(entry) = find_entry_mut(doc, section_id, entry_id) {
                entry.is_current = !entry.is_current;
                if entry.is_current {
                    entry.end_date = None;
                } else if entry.end_date.as_deref().unwrap_or("").trim().is_empty() {
                    entry.end_date = Some(if is_rtl {
                        "ديسمبر 2024".to_string()
                    } else {
                        "Dec 2024".to_string()
                    });
                }
            }
        }
        self.persist_active_doc(cx);
        cx.notify();
    }

    pub fn preview_add_bullet(
        &mut self,
        section_id: ItemId,
        entry_id: Option<ItemId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut new_bullet_id = None;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let is_rtl = doc.body.language.is_rtl();
            let placeholder_bullet = BulletItem::new(if is_rtl {
                "اكتب الإنجاز أو التفصيل هنا…"
            } else {
                "Describe your achievement or detail…"
            });
            let bid = placeholder_bullet.id;
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id) {
                match &mut sec.kind {
                    SectionKind::TimelineEntries { entries } => {
                        if let Some(eid) = entry_id
                            && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                        {
                            entry.bullets.push(placeholder_bullet);
                            new_bullet_id = Some(bid);
                        }
                    }
                    SectionKind::SimpleBulletList { items } => {
                        items.push(placeholder_bullet);
                        new_bullet_id = Some(bid);
                    }
                    _ => {}
                }
            }
        }
        if let Some(bullet_id) = new_bullet_id {
            self.persist_active_doc(cx);
            self.begin_preview_inline_edit(
                PreviewEditTarget::BulletText {
                    section_id,
                    entry_id,
                    bullet_id,
                },
                window,
                cx,
            );
            self.preview_inline_input.update(cx, |input, cx| {
                input.buffer.select_all();
                cx.notify();
            });
        }
    }

    pub fn preview_delete_bullet(
        &mut self,
        section_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
        {
            match &mut sec.kind {
                SectionKind::TimelineEntries { entries } => {
                    if let Some(eid) = entry_id
                        && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                    {
                        entry.bullets.retain(|b| b.id != bullet_id);
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    items.retain(|b| b.id != bullet_id);
                }
                _ => {}
            }
        }
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        cx.notify();
    }

    pub fn preview_add_skill_category(
        &mut self,
        section_id: ItemId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut new_cat_id = None;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let is_rtl = doc.body.language.is_rtl();
            if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
            {
                let cat = SkillCategoryItem {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    enabled: true,
                    category_label: if is_rtl {
                        "تصنيف جديد".to_string()
                    } else {
                        "New category".to_string()
                    },
                    separator: if is_rtl { "، " } else { ", " }.to_string(),
                    items: vec![if is_rtl {
                        "مهارة 1".to_string()
                    } else {
                        "Skill 1".to_string()
                    }],
                };
                new_cat_id = Some(cat.id);
                categories.push(cat);
            }
        }
        if let Some(category_id) = new_cat_id {
            self.persist_active_doc(cx);
            self.begin_preview_inline_edit(
                PreviewEditTarget::CategoryLabel {
                    section_id,
                    category_id,
                },
                window,
                cx,
            );
            self.preview_inline_input.update(cx, |input, cx| {
                input.buffer.select_all();
                cx.notify();
            });
        }
    }

    pub fn preview_delete_skill_category(
        &mut self,
        section_id: ItemId,
        category_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
        {
            categories.retain(|c| c.id != category_id);
        }
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        cx.notify();
    }

    pub fn preview_add_social_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut new_link_id = None;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let link = SocialLink {
                id: Uuid::new_v4(),
                platform: "Link".to_string(),
                display_text: "portfolio.example.com".to_string(),
                url: "https://portfolio.example.com".to_string(),
                enabled: true,
            };
            new_link_id = Some(link.id);
            doc.pii_header.social_links.push(link);
        }
        if let Some(link_id) = new_link_id {
            self.persist_active_doc(cx);
            self.begin_preview_inline_edit(
                PreviewEditTarget::SocialLinkDisplay { link_id },
                window,
                cx,
            );
            self.preview_inline_input.update(cx, |input, cx| {
                input.buffer.select_all();
                cx.notify();
            });
        }
    }

    pub fn preview_delete_social_link(&mut self, link_id: ItemId, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            doc.pii_header.social_links.retain(|l| l.id != link_id);
        }
        self.persist_active_doc(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod preview_edit_tests {
    use super::*;
    use crate::contracts::PiiContactHeader;

    fn starter_doc(lang: CvLanguage) -> CvDocument {
        let mut doc = CvDocument::new_root("Starter Test");
        doc.pii_header = PiiContactHeader::starter_for_language(lang);
        doc.body = SanitizedCvBody::starter_for_language(lang);
        doc
    }

    #[core::prelude::v1::test]
    fn preview_targets_mutate_in_place_and_preserve_template_structure_when_cleared() {
        let mut doc = starter_doc(CvLanguage::English);

        // 1. Header fields update live; clearing FullName restores structural fallback on finalize,
        // while optional Headline clears cleanly to None.
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::FullName,
            "   "
        ));
        assert!(finalize_preview_target(
            &mut doc,
            &PreviewEditTarget::FullName
        ));
        assert_eq!(doc.pii_header.full_name, "Your Full Name");

        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::Headline,
            "   "
        ));
        assert!(finalize_preview_target(
            &mut doc,
            &PreviewEditTarget::Headline
        ));
        assert_eq!(doc.pii_header.headline_job_title, None);

        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::ContactField(ContactFieldKey::Email),
            "alex@security.dev"
        ));
        assert_eq!(doc.pii_header.email.as_deref(), Some("alex@security.dev"));

        // 2. Section title cannot be erased to empty string on finalize.
        let exp_sec_id = doc.body.sections[1].id;
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::SectionTitle {
                section_id: exp_sec_id
            },
            ""
        ));
        assert!(finalize_preview_target(
            &mut doc,
            &PreviewEditTarget::SectionTitle {
                section_id: exp_sec_id
            }
        ));
        assert_eq!(doc.body.sections[1].title, "Experience");

        // 3. Timeline entry headings, dates, and bullets update cleanly in place.
        let (entry_id, bullet_id) = match &doc.body.sections[1].kind {
            SectionKind::TimelineEntries { entries } => (entries[0].id, entries[0].bullets[0].id),
            _ => panic!("expected timeline entries"),
        };
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::EntryPrimary {
                section_id: exp_sec_id,
                entry_id,
            },
            "Vanguard Labs"
        ));
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::EntryEndDate {
                section_id: exp_sec_id,
                entry_id,
            },
            "Dec 2025"
        ));
        let entry = find_entry(&doc, exp_sec_id, entry_id).unwrap();
        assert!(!entry.is_current);
        assert_eq!(entry.end_date.as_deref(), Some("Dec 2025"));

        // Typing "Present" switches back to `is_current = true`.
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::EntryEndDate {
                section_id: exp_sec_id,
                entry_id,
            },
            "Present"
        ));
        assert!(find_entry(&doc, exp_sec_id, entry_id).unwrap().is_current);

        // Clearing bullet text restores non-empty placeholder on finalize so the bullet slot stays clickable.
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::BulletText {
                section_id: exp_sec_id,
                entry_id: Some(entry_id),
                bullet_id,
            },
            ""
        ));
        assert!(finalize_preview_target(
            &mut doc,
            &PreviewEditTarget::BulletText {
                section_id: exp_sec_id,
                entry_id: Some(entry_id),
                bullet_id,
            }
        ));
        assert!(
            !find_bullet(&doc, exp_sec_id, Some(entry_id), bullet_id)
                .unwrap()
                .text
                .is_empty()
        );

        // 4. Skills category items parse comma-separated values cleanly.
        let skills_sec_id = doc.body.sections[3].id;
        let cat_id = match &doc.body.sections[3].kind {
            SectionKind::CategorizedInlineList { categories } => categories[0].id,
            _ => panic!("expected skills section"),
        };
        assert!(apply_preview_target_live(
            &mut doc,
            &PreviewEditTarget::CategoryItems {
                section_id: skills_sec_id,
                category_id: cat_id,
            },
            "Rust, GPUI, Typst, SQLite"
        ));
        assert_eq!(
            find_category(&doc, skills_sec_id, cat_id).unwrap().items,
            vec!["Rust", "GPUI", "Typst", "SQLite"]
        );
    }

    #[core::prelude::v1::test]
    fn arabic_preview_slot_configs_use_rtl_for_prose_and_ltr_for_email_phone_and_links() {
        let doc = starter_doc(CvLanguage::Arabic);
        assert!(preview_target_config(&doc, &PreviewEditTarget::FullName).rtl);
        assert!(
            preview_target_config(
                &doc,
                &PreviewEditTarget::ContactField(ContactFieldKey::Location)
            )
            .rtl
        );
        assert!(
            !preview_target_config(
                &doc,
                &PreviewEditTarget::ContactField(ContactFieldKey::Email)
            )
            .rtl
        );
        assert!(
            !preview_target_config(
                &doc,
                &PreviewEditTarget::ContactField(ContactFieldKey::Phone)
            )
            .rtl
        );
        let link_id = doc.pii_header.social_links[0].id;
        assert!(
            !preview_target_config(&doc, &PreviewEditTarget::SocialLinkDisplay { link_id }).rtl
        );
    }

    #[core::prelude::v1::test]
    fn interactive_preview_metrics_widen_horizontal_whitespace_without_shrinking_text_or_starving_editor()
     {
        for cw in [900.0_f32, 1052.0, 1212.0, 1308.0, 1692.0, 2200.0] {
            let preview_w = compute_split_preview_pane_width(cw);
            let editor_w = cw - preview_w;
            assert!(
                (400.0..=780.0).contains(&preview_w),
                "unexpected split preview width {preview_w} at content_width {cw}"
            );
            assert!(
                editor_w >= 500.0,
                "editor pane {editor_w} starved below 500px at content_width {cw}"
            );
        }

        let full = compute_interactive_paper_metrics(940.0, 100, false);
        assert!((full.scale - 1.0).abs() < f32::EPSILON);
        assert!(full.pad_x >= 64.0);
        assert!(full.pad_y <= 30.0);
        assert!(full.min_height < 940.0);

        let split = compute_interactive_paper_metrics(732.0, 100, true);
        assert!((split.scale - 1.0).abs() < f32::EPSILON);
        assert!(split.pad_x >= 48.0);
    }

    #[core::prelude::v1::test]
    fn interactive_page_partition_matches_pdf_items_one_to_one() {
        use crate::contracts::PdfCompiler;
        use crate::pdf::typst_compiler::TypstCompiler;

        let compiler = TypstCompiler::new().expect("bundled fonts load");

        let starter = starter_doc(CvLanguage::English);
        let starter_preview = compiler
            .render_preview_with_layout(&starter.pii_header, &starter.body, 10)
            .expect("starter compiles");
        let starter_layout = starter_preview
            .layout
            .as_ref()
            .expect("Typst provides exact page layout");
        assert_eq!(starter_layout.page_count, 1);

        let starter_pages = partition_interactive_pages(&starter, Some(starter_layout));
        assert_eq!(starter_pages.len(), 1, "starter CV should fit on 1 page");
        assert_eq!(
            partition_interactive_pages(&starter, None).len(),
            1,
            "starter CV fallback estimate should also fit on 1 page"
        );
        assert!(matches!(
            starter_pages[0].items.first(),
            Some(InteractiveFlowItem::Header)
        ));
        assert!(matches!(
            starter_pages[0].items.last(),
            Some(InteractiveFlowItem::FooterAddSection)
        ));

        // Build a long multi-page English CV covering Summary, Timeline, SimpleBulletList,
        // and CategorizedInlineList plus an uncompiled empty draft bullet.
        let mut long_doc = starter_doc(CvLanguage::English);
        let draft_bullet_id = Uuid::new_v4();
        if let SectionKind::TimelineEntries { entries } = &mut long_doc.body.sections[1].kind {
            for role_idx in 0..7 {
                let mut bullets: Vec<BulletItem> = (0..5)
                    .map(|b_idx| {
                        BulletItem::new(format!(
                            "Architected distributed zero-trust telemetry pipeline #{role_idx}-{b_idx} processing 4.2M events/sec across multi-region Kubernetes clusters while cutting p99 latency by 38%."
                        ))
                    })
                    .collect();
                if role_idx == 2 {
                    let mut blank = BulletItem::new("");
                    blank.id = draft_bullet_id;
                    bullets.push(blank);
                }
                entries.push(TimelineEntry {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    primary_heading: format!("Security Engineering Corp #{role_idx}"),
                    secondary_heading: Some(format!("Staff Security Engineer {role_idx}")),
                    start_date: "Jan 2021".to_string(),
                    end_date: Some("Dec 2024".to_string()),
                    is_current: false,
                    bullets,
                    tags: Vec::new(),
                    enabled: true,
                });
            }
        }
        long_doc.body.sections.push(CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: "Certifications".to_string(),
            enabled: true,
            kind: SectionKind::SimpleBulletList {
                items: vec![
                    BulletItem::new("OSCP — Offensive Security Certified Professional"),
                    BulletItem::new("CKS — Certified Kubernetes Security Specialist"),
                ],
            },
        });

        let preview = compiler
            .render_preview_with_layout(&long_doc.pii_header, &long_doc.body, 10)
            .expect("long CV compiles");
        let layout = preview
            .layout
            .as_ref()
            .expect("Typst provides exact page layout");
        assert!(
            layout.page_count >= 2,
            "long CV should compile to >= 2 PDF pages, got {}",
            layout.page_count
        );
        assert_eq!(preview.pages.len(), layout.page_count);

        let synced_pages = partition_interactive_pages(&long_doc, Some(layout));
        assert_eq!(
            synced_pages.len(),
            layout.page_count,
            "interactive editor pages must match compiled PDF page count"
        );

        // Verify exact 1-to-1 item parity: every rendered item is on the EXACT
        // same 0-based page as Typst's compiled PagedDocument.
        let mut verified_keys = 0usize;
        let mut saw_draft_bullet = false;
        for (page_idx, page) in synced_pages.iter().enumerate() {
            assert!(
                !matches!(
                    page.items.last(),
                    Some(InteractiveFlowItem::SectionHeader { .. })
                        | Some(InteractiveFlowItem::EntryHeader { .. })
                ),
                "page {} ended with an orphaned heading: {:?}",
                page_idx + 1,
                page.items.last()
            );
            for item in &page.items {
                if matches!(
                    item,
                    InteractiveFlowItem::Bullet { bullet_id, .. } if *bullet_id == draft_bullet_id
                ) {
                    saw_draft_bullet = true;
                }
                if let Some(key) = flow_item_pdf_key(item)
                    && let Some(&pdf_page) = layout.item_pages.get(&key)
                {
                    assert_eq!(
                        page_idx, pdf_page,
                        "item {key:?} placed on editor page {page_idx}, expected PDF page {pdf_page}"
                    );
                    verified_keys += 1;
                }
            }
        }
        assert!(
            verified_keys >= 40,
            "expected >= 40 matched PDF layout items, got {verified_keys}"
        );
        assert!(
            saw_draft_bullet,
            "empty draft bullet must remain visible and editable on its parent page"
        );

        // Verify Arabic RTL multi-page CV also achieves exact 1-to-1 item parity.
        let mut ar_doc = starter_doc(CvLanguage::Arabic);
        if let SectionKind::TimelineEntries { entries } = &mut ar_doc.body.sections[1].kind {
            for role_idx in 0..7 {
                entries.push(TimelineEntry {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    primary_heading: format!("شركة الأمن السحابي #{role_idx}"),
                    secondary_heading: Some(format!("مهندس أمن سيبراني أول {role_idx}")),
                    start_date: "يناير 2021".to_string(),
                    end_date: Some("ديسمبر 2024".to_string()),
                    is_current: false,
                    bullets: (0..5)
                        .map(|b_idx| {
                            BulletItem::new(format!(
                                "تصميم وتنفيذ منظومة رصد أمني موزعة #{role_idx}-{b_idx} تعالج ملايين الأحداث في الثانية عبر بيئات سحابية متعددة مع تقليص زمن الاستجابة."
                            ))
                        })
                        .collect(),
                    tags: Vec::new(),
                    enabled: true,
                });
            }
        }
        let ar_preview = compiler
            .render_preview_with_layout(&ar_doc.pii_header, &ar_doc.body, 10)
            .expect("Arabic long CV compiles");
        let ar_layout = ar_preview
            .layout
            .as_ref()
            .expect("Typst provides exact Arabic layout");
        assert!(ar_layout.page_count >= 2);
        let ar_pages = partition_interactive_pages(&ar_doc, Some(ar_layout));
        assert_eq!(ar_pages.len(), ar_layout.page_count);
        for (page_idx, page) in ar_pages.iter().enumerate() {
            for item in &page.items {
                if let Some(key) = flow_item_pdf_key(item)
                    && let Some(&pdf_page) = ar_layout.item_pages.get(&key)
                {
                    assert_eq!(
                        page_idx, pdf_page,
                        "Arabic item {key:?} placed on editor page {page_idx}, expected PDF page {pdf_page}"
                    );
                }
            }
        }

        // Verify stale layout after section reorder gracefully falls back without losing items.
        let mut reordered = long_doc.clone();
        reordered.body.sections.reverse();
        let fallback_pages = partition_interactive_pages(&reordered, Some(layout));
        let expected_bullets: usize = reordered
            .body
            .sections
            .iter()
            .filter(|s| s.enabled)
            .map(|s| match &s.kind {
                SectionKind::TimelineEntries { entries } => entries
                    .iter()
                    .filter(|e| e.enabled)
                    .map(|e| e.bullets.iter().filter(|b| b.enabled).count())
                    .sum(),
                SectionKind::SimpleBulletList { items } => {
                    items.iter().filter(|b| b.enabled).count()
                }
                _ => 0,
            })
            .sum();
        let placed_bullets: usize = fallback_pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter(|it| matches!(it, InteractiveFlowItem::Bullet { .. }))
            .count();
        assert_eq!(placed_bullets, expected_bullets);
    }

    #[core::prelude::v1::test]
    fn preferred_edit_mode_enforces_routing_preview_locks_and_persistence_roundtrip() {
        // Mode 1: Both (default)
        let both = PreferredEditMode::default();
        assert_eq!(both, PreferredEditMode::Both);
        assert!(both.allows_on_page_editing());
        assert!(both.allows_standard_editor());
        assert_eq!(both.primary_cv_view(), WorkspaceViewPage::Editor);
        assert_eq!(both.default_preview_mode(), PreviewMode::Interactive);
        assert_eq!(
            both.coerce_preview_mode(PreviewMode::Interactive),
            PreviewMode::Interactive
        );
        assert_eq!(
            both.coerce_preview_mode(PreviewMode::PdfPrint),
            PreviewMode::PdfPrint
        );

        // Mode 2: Standard editor only (read-only PDF preview)
        let standard = PreferredEditMode::StandardEditorOnly;
        assert!(!standard.allows_on_page_editing());
        assert!(standard.allows_standard_editor());
        assert_eq!(standard.primary_cv_view(), WorkspaceViewPage::Editor);
        assert_eq!(standard.default_preview_mode(), PreviewMode::PdfPrint);
        assert_eq!(
            standard.coerce_preview_mode(PreviewMode::Interactive),
            PreviewMode::PdfPrint
        );
        assert_eq!(
            standard.coerce_preview_mode(PreviewMode::PdfPrint),
            PreviewMode::PdfPrint
        );

        // Mode 3: PDF editor only (opens full-page PDF editor directly)
        let pdf_only = PreferredEditMode::PdfEditorOnly;
        assert!(pdf_only.allows_on_page_editing());
        assert!(!pdf_only.allows_standard_editor());
        assert_eq!(pdf_only.primary_cv_view(), WorkspaceViewPage::Preview);
        assert_eq!(pdf_only.default_preview_mode(), PreviewMode::Interactive);
        assert_eq!(
            pdf_only.coerce_preview_mode(PreviewMode::Interactive),
            PreviewMode::Interactive
        );
        assert_eq!(
            pdf_only.coerce_preview_mode(PreviewMode::PdfPrint),
            PreviewMode::PdfPrint
        );

        // Persistence roundtrip across all theme x edit mode combinations
        for theme in [ThemeMode::Dark, ThemeMode::Light] {
            for mode in [
                PreferredEditMode::Both,
                PreferredEditMode::StandardEditorOnly,
                PreferredEditMode::PdfEditorOnly,
            ] {
                let raw = serialize_ui_preferences(theme, mode);
                assert_eq!(parse_ui_preferences(&raw), (theme, mode));
            }
        }

        // Legacy preference formats decode cleanly without losing theme or defaulting wrongly
        assert_eq!(
            parse_ui_preferences(r#"{"theme":"light"}"#),
            (ThemeMode::Light, PreferredEditMode::Both)
        );
        assert_eq!(
            parse_ui_preferences("light"),
            (ThemeMode::Light, PreferredEditMode::Both)
        );
        assert_eq!(
            parse_ui_preferences(r#"{"theme":"dark","edit_mode":"unknown"}"#),
            (ThemeMode::Dark, PreferredEditMode::Both)
        );
    }
}