//! Structural hierarchy conversion operations for CV documents.
//!
//! Lets users promote an internal bullet point to a timeline entry header or
//! top-level section header, and conversely demote a section header or entry
//! header down to a lower level — without losing text, dates, or child bullets.
//! All mutations are pure transforms on [`SanitizedCvBody`] so the workspace
//! undo/redo history records and reverses every step cleanly.

use uuid::Uuid;

use crate::contracts::{
    BulletItem, CvLanguage, CvSection, ItemId, SanitizedCvBody, SectionKind, SkillCategoryItem,
    TimelineEntry,
};

/// Structural hierarchy level of an editable CV item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemHierarchyLevel {
    /// Top-level CV section heading (e.g., "PROFESSIONAL EXPERIENCE").
    SectionHeader,
    /// Mid-level timeline entry heading (organization, role, dates).
    EntryHeader,
    /// Leaf bullet point / internal achievement.
    #[default]
    BulletPoint,
}

/// Summary returned after a hierarchy promotion or demotion so the UI can
/// expand newly created containers and report what changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HierarchyChangeOutcome {
    pub created_section_id: Option<ItemId>,
    pub created_entry_id: Option<ItemId>,
    pub summary: String,
}

/// Returns the user-facing tooltip/label when `section_id` can be demoted into
/// the immediately preceding section, or `None` if it cannot be demoted.
pub fn demote_section_target_label(
    body: &SanitizedCvBody,
    section_id: ItemId,
) -> Option<&'static str> {
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    if sec_idx == 0 {
        return None;
    }
    match &body.sections[sec_idx - 1].kind {
        SectionKind::TimelineEntries { .. } => Some("Demote section to entry header"),
        SectionKind::SimpleBulletList { .. } => Some("Demote section to bullet point"),
        SectionKind::CategorizedInlineList { .. } => Some("Demote section to skill category"),
        SectionKind::Summary { .. } => None,
    }
}

/// Returns the user-facing tooltip/label when `entry_id` can be demoted into a
/// bullet point, or `None` when there is no valid parent to demote into.
pub fn demote_entry_target_label(
    body: &SanitizedCvBody,
    section_id: ItemId,
    entry_id: ItemId,
) -> Option<&'static str> {
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    let SectionKind::TimelineEntries { entries } = &body.sections[sec_idx].kind else {
        return None;
    };
    let entry_idx = entries.iter().position(|e| e.id == entry_id)?;

    if entry_idx > 0 || entries.len() == 1 {
        return Some("Demote entry to bullet point");
    }
    if sec_idx > 0 {
        match &body.sections[sec_idx - 1].kind {
            SectionKind::TimelineEntries { entries: prev } if !prev.is_empty() => {
                return Some("Demote entry to bullet point");
            }
            SectionKind::SimpleBulletList { .. } => {
                return Some("Demote entry to bullet point");
            }
            _ => {}
        }
    }
    None
}

/// Returns the user-facing tooltip/label for promoting a bullet one level up.
pub fn promote_bullet_target_label(entry_id: Option<ItemId>) -> &'static str {
    if entry_id.is_some() {
        "Promote bullet to entry header"
    } else {
        "Promote item to section header"
    }
}

/// Formats a [`TimelineEntry`] header into a single lossless bullet string.
pub fn format_entry_as_bullet_text(entry: &TimelineEntry, language: CvLanguage) -> String {
    let primary = entry.primary_heading.trim();
    let secondary = entry
        .secondary_heading
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let dates = entry.date_range_for(language);
    let dates_trimmed = dates.trim();

    let mut text = match (primary.is_empty(), secondary) {
        (false, Some(sec)) => format!("{primary} — {sec}"),
        (false, None) => primary.to_string(),
        (true, Some(sec)) => sec.to_string(),
        (true, None) => String::new(),
    };
    if !dates_trimmed.is_empty() {
        if text.is_empty() {
            text = dates_trimmed.to_string();
        } else {
            text.push_str(&format!(" ({dates_trimmed})"));
        }
    }
    text
}

/// Promotes a bullet inside a [`TimelineEntry`] up to a new [`TimelineEntry`]
/// immediately below its parent entry, adopting any trailing bullets that
/// appeared after it so promote ↔ demote round-trips cleanly.
pub fn promote_bullet_to_entry(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
    entry_id: ItemId,
    bullet_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let sec = body.sections.iter_mut().find(|s| s.id == section_id)?;
    let SectionKind::TimelineEntries { entries } = &mut sec.kind else {
        return None;
    };
    let entry_idx = entries.iter().position(|e| e.id == entry_id)?;
    let bullet_idx = entries[entry_idx]
        .bullets
        .iter()
        .position(|b| b.id == bullet_id)?;

    let bullet = entries[entry_idx].bullets.remove(bullet_idx);
    let tail_bullets = entries[entry_idx].bullets.split_off(bullet_idx);

    let new_entry_id = Uuid::new_v4();
    let new_entry = TimelineEntry {
        id: new_entry_id,
        origin_item_id: None,
        enabled: bullet.enabled,
        primary_heading: bullet.text,
        secondary_heading: None,
        start_date: String::new(),
        end_date: None,
        is_current: false,
        bullets: tail_bullets,
        tags: Vec::new(),
    };

    entries.insert(entry_idx + 1, new_entry);
    Some(HierarchyChangeOutcome {
        created_section_id: None,
        created_entry_id: Some(new_entry_id),
        summary: "Promoted bullet to entry header.".to_string(),
    })
}

/// Promotes a bullet (inside either a `TimelineEntries` entry or a
/// `SimpleBulletList` section) directly up to a new top-level [`CvSection`]
/// inserted right after its current section.
pub fn promote_bullet_to_section(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
    entry_id: Option<ItemId>,
    bullet_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;

    let (title, enabled, new_kind) = match (&mut body.sections[sec_idx].kind, entry_id) {
        (SectionKind::SimpleBulletList { items }, None) => {
            let bullet_idx = items.iter().position(|b| b.id == bullet_id)?;
            let bullet = items.remove(bullet_idx);
            let tail_items = items.split_off(bullet_idx);
            (
                bullet.text,
                bullet.enabled,
                SectionKind::SimpleBulletList { items: tail_items },
            )
        }
        (SectionKind::TimelineEntries { entries }, Some(eid)) => {
            let entry_idx = entries.iter().position(|e| e.id == eid)?;
            let bullet_idx = entries[entry_idx]
                .bullets
                .iter()
                .position(|b| b.id == bullet_id)?;
            let bullet = entries[entry_idx].bullets.remove(bullet_idx);
            let tail_bullets = entries[entry_idx].bullets.split_off(bullet_idx);
            let tail_entries = entries.split_off(entry_idx + 1);

            let kind = if !tail_entries.is_empty() {
                if !tail_bullets.is_empty() {
                    entries[entry_idx].bullets.extend(tail_bullets);
                }
                SectionKind::TimelineEntries {
                    entries: tail_entries,
                }
            } else if !tail_bullets.is_empty() {
                SectionKind::SimpleBulletList {
                    items: tail_bullets,
                }
            } else {
                SectionKind::TimelineEntries {
                    entries: Vec::new(),
                }
            };
            (bullet.text, bullet.enabled, kind)
        }
        _ => return None,
    };

    let new_sec_id = Uuid::new_v4();
    let new_section = CvSection {
        id: new_sec_id,
        origin_item_id: None,
        title,
        enabled,
        kind: new_kind,
    };
    body.sections.insert(sec_idx + 1, new_section);

    Some(HierarchyChangeOutcome {
        created_section_id: Some(new_sec_id),
        created_entry_id: None,
        summary: "Promoted item to section header.".to_string(),
    })
}

/// Promotes a [`TimelineEntry`] header up to a new top-level [`CvSection`]
/// immediately below its parent section without losing its role, dates, bullets,
/// or trailing entries.
pub fn promote_entry_to_section(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
    entry_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    let SectionKind::TimelineEntries { entries } = &mut body.sections[sec_idx].kind else {
        return None;
    };
    let entry_idx = entries.iter().position(|e| e.id == entry_id)?;
    let entry = entries.remove(entry_idx);
    let tail_entries = entries.split_off(entry_idx);

    let has_secondary = entry
        .secondary_heading
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_dates = !entry.start_date.trim().is_empty()
        || entry
            .end_date
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        || entry.is_current;

    let mut created_entry_id = None;
    let new_kind = if !has_secondary && !has_dates && tail_entries.is_empty() && !entry.bullets.is_empty() {
        // Pure heading + bullets promotes cleanly into a SimpleBulletList section
        // (exact inverse of demoting a SimpleBulletList section into a TimelineEntry).
        SectionKind::SimpleBulletList {
            items: entry.bullets,
        }
    } else if has_secondary || has_dates || !entry.bullets.is_empty() {
        let preserved_id = Uuid::new_v4();
        created_entry_id = Some(preserved_id);
        let preserved_heading = entry
            .secondary_heading
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| entry.primary_heading.clone());
        let mut new_entries = Vec::with_capacity(1 + tail_entries.len());
        new_entries.push(TimelineEntry {
            id: preserved_id,
            origin_item_id: None,
            enabled: entry.enabled,
            primary_heading: preserved_heading,
            secondary_heading: None,
            start_date: entry.start_date,
            end_date: entry.end_date,
            is_current: entry.is_current,
            bullets: entry.bullets,
            tags: entry.tags,
        });
        new_entries.extend(tail_entries);
        SectionKind::TimelineEntries {
            entries: new_entries,
        }
    } else {
        SectionKind::TimelineEntries {
            entries: tail_entries,
        }
    };

    let new_sec_id = Uuid::new_v4();
    let new_section = CvSection {
        id: new_sec_id,
        origin_item_id: None,
        title: entry.primary_heading,
        enabled: entry.enabled,
        kind: new_kind,
    };
    body.sections.insert(sec_idx + 1, new_section);

    Some(HierarchyChangeOutcome {
        created_section_id: Some(new_sec_id),
        created_entry_id,
        summary: "Promoted entry to section header.".to_string(),
    })
}

/// Promotes a [`SkillCategoryItem`] up to its own top-level `SimpleBulletList` section.
pub fn promote_category_to_section(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
    category_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    let SectionKind::CategorizedInlineList { categories } = &mut body.sections[sec_idx].kind else {
        return None;
    };
    let cat_idx = categories.iter().position(|c| c.id == category_id)?;
    let cat = categories.remove(cat_idx);

    let items: Vec<BulletItem> = cat
        .items
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(BulletItem::new)
        .collect();

    let new_sec_id = Uuid::new_v4();
    body.sections.insert(
        sec_idx + 1,
        CvSection {
            id: new_sec_id,
            origin_item_id: None,
            title: cat.category_label,
            enabled: cat.enabled,
            kind: SectionKind::SimpleBulletList { items },
        },
    );

    Some(HierarchyChangeOutcome {
        created_section_id: Some(new_sec_id),
        created_entry_id: None,
        summary: "Promoted skill category to section header.".to_string(),
    })
}

/// Demotes a [`TimelineEntry`] header down into a bullet point inside the
/// preceding entry (or converts a single-entry section into a `SimpleBulletList`,
/// or appends to the preceding section when at index 0).
pub fn demote_entry_to_bullet(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
    entry_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let language = body.language;
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    let (entry_idx, entry_count) = match &body.sections[sec_idx].kind {
        SectionKind::TimelineEntries { entries } => {
            (entries.iter().position(|e| e.id == entry_id)?, entries.len())
        }
        _ => return None,
    };

    if entry_idx > 0 {
        let SectionKind::TimelineEntries { entries } = &mut body.sections[sec_idx].kind else {
            return None;
        };
        let entry = entries.remove(entry_idx);
        let bullet_text = format_entry_as_bullet_text(&entry, language);
        let target_bullets = &mut entries[entry_idx - 1].bullets;
        if !bullet_text.is_empty() {
            target_bullets.push(BulletItem {
                id: Uuid::new_v4(),
                origin_item_id: None,
                enabled: entry.enabled,
                text: bullet_text,
            });
        }
        target_bullets.extend(entry.bullets);
        return Some(HierarchyChangeOutcome {
            created_section_id: None,
            created_entry_id: None,
            summary: "Demoted entry header to bullet point.".to_string(),
        });
    }

    if entry_count == 1 {
        let SectionKind::TimelineEntries { entries } = &mut body.sections[sec_idx].kind else {
            return None;
        };
        let entry = entries.remove(0);
        let bullet_text = format_entry_as_bullet_text(&entry, language);
        let mut items = Vec::with_capacity(1 + entry.bullets.len());
        if !bullet_text.is_empty() {
            items.push(BulletItem {
                id: Uuid::new_v4(),
                origin_item_id: None,
                enabled: entry.enabled,
                text: bullet_text,
            });
        }
        items.extend(entry.bullets);
        body.sections[sec_idx].kind = SectionKind::SimpleBulletList { items };
        return Some(HierarchyChangeOutcome {
            created_section_id: None,
            created_entry_id: None,
            summary: "Demoted entry header to bullet point.".to_string(),
        });
    }

    // entry_idx == 0 and entry_count > 1: demote into end of preceding section if compatible.
    if sec_idx == 0 {
        return None;
    }
    let prev_compatible = matches!(
        &body.sections[sec_idx - 1].kind,
        SectionKind::TimelineEntries { entries } if !entries.is_empty()
    ) || matches!(
        &body.sections[sec_idx - 1].kind,
        SectionKind::SimpleBulletList { .. }
    );
    if !prev_compatible {
        return None;
    }

    let entry = match &mut body.sections[sec_idx].kind {
        SectionKind::TimelineEntries { entries } => entries.remove(0),
        _ => return None,
    };
    let bullet_text = format_entry_as_bullet_text(&entry, language);
    let mut flattened = Vec::with_capacity(1 + entry.bullets.len());
    if !bullet_text.is_empty() {
        flattened.push(BulletItem {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: entry.enabled,
            text: bullet_text,
        });
    }
    flattened.extend(entry.bullets);

    match &mut body.sections[sec_idx - 1].kind {
        SectionKind::TimelineEntries { entries } => {
            if let Some(last) = entries.last_mut() {
                last.bullets.extend(flattened);
            }
        }
        SectionKind::SimpleBulletList { items } => {
            items.extend(flattened);
        }
        _ => return None,
    }

    Some(HierarchyChangeOutcome {
        created_section_id: None,
        created_entry_id: None,
        summary: "Demoted entry header to bullet point.".to_string(),
    })
}

/// Flattens a section's contents into plain bullet items (preserving every non-empty string).
fn flatten_section_to_bullets(sec: CvSection, language: CvLanguage) -> Vec<BulletItem> {
    let mut out = Vec::new();
    let title = sec.title.trim().to_string();
    if !title.is_empty() {
        out.push(BulletItem {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: sec.enabled,
            text: title,
        });
    }
    match sec.kind {
        SectionKind::Summary { text } => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                out.push(BulletItem::new(trimmed));
            }
        }
        SectionKind::SimpleBulletList { items } => {
            out.extend(items);
        }
        SectionKind::TimelineEntries { entries } => {
            for entry in entries {
                let heading = format_entry_as_bullet_text(&entry, language);
                if !heading.is_empty() {
                    out.push(BulletItem {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        enabled: entry.enabled,
                        text: heading,
                    });
                }
                out.extend(entry.bullets);
            }
        }
        SectionKind::CategorizedInlineList { categories } => {
            for cat in categories {
                let joined = cat.joined_items();
                let line = match (cat.category_label.trim().is_empty(), joined.is_empty()) {
                    (false, false) => format!("{}: {joined}", cat.category_label.trim()),
                    (false, true) => cat.category_label.trim().to_string(),
                    (true, false) => joined,
                    (true, true) => continue,
                };
                out.push(BulletItem {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    enabled: cat.enabled,
                    text: line,
                });
            }
        }
    }
    out
}

/// Demotes a top-level [`CvSection`] into the immediately preceding section:
/// - Preceding `TimelineEntries` -> converts section into a [`TimelineEntry`] header (preserving child bullets/entries).
/// - Preceding `SimpleBulletList` -> flattens section header + children into bullets.
/// - Preceding `CategorizedInlineList` -> converts section into a [`SkillCategoryItem`].
pub fn demote_section(
    body: &mut SanitizedCvBody,
    section_id: ItemId,
) -> Option<HierarchyChangeOutcome> {
    let language = body.language;
    let sec_idx = body.sections.iter().position(|s| s.id == section_id)?;
    if sec_idx == 0 {
        return None;
    }

    enum PrevTarget {
        Timeline,
        Bullets,
        Categories,
    }
    let target = match &body.sections[sec_idx - 1].kind {
        SectionKind::TimelineEntries { .. } => PrevTarget::Timeline,
        SectionKind::SimpleBulletList { .. } => PrevTarget::Bullets,
        SectionKind::CategorizedInlineList { .. } => PrevTarget::Categories,
        SectionKind::Summary { .. } => return None,
    };

    let sec = body.sections.remove(sec_idx);
    match target {
        PrevTarget::Timeline => {
            let new_entry_id = Uuid::new_v4();
            let mut appended_entries = Vec::new();
            match sec.kind {
                SectionKind::SimpleBulletList { items } => {
                    appended_entries.push(TimelineEntry {
                        id: new_entry_id,
                        origin_item_id: None,
                        enabled: sec.enabled,
                        primary_heading: sec.title,
                        secondary_heading: None,
                        start_date: String::new(),
                        end_date: None,
                        is_current: false,
                        bullets: items,
                        tags: Vec::new(),
                    });
                }
                SectionKind::Summary { text } => {
                    let bullets = if text.trim().is_empty() {
                        Vec::new()
                    } else {
                        vec![BulletItem::new(text.trim())]
                    };
                    appended_entries.push(TimelineEntry {
                        id: new_entry_id,
                        origin_item_id: None,
                        enabled: sec.enabled,
                        primary_heading: sec.title,
                        secondary_heading: None,
                        start_date: String::new(),
                        end_date: None,
                        is_current: false,
                        bullets,
                        tags: Vec::new(),
                    });
                }
                SectionKind::CategorizedInlineList { categories } => {
                    let bullets = categories
                        .into_iter()
                        .filter_map(|cat| {
                            let joined = cat.joined_items();
                            let label = cat.category_label.trim();
                            let text = match (label.is_empty(), joined.is_empty()) {
                                (false, false) => format!("{label}: {joined}"),
                                (false, true) => label.to_string(),
                                (true, false) => joined,
                                (true, true) => return None,
                            };
                            Some(BulletItem {
                                id: Uuid::new_v4(),
                                origin_item_id: None,
                                enabled: cat.enabled,
                                text,
                            })
                        })
                        .collect();
                    appended_entries.push(TimelineEntry {
                        id: new_entry_id,
                        origin_item_id: None,
                        enabled: sec.enabled,
                        primary_heading: sec.title,
                        secondary_heading: None,
                        start_date: String::new(),
                        end_date: None,
                        is_current: false,
                        bullets,
                        tags: Vec::new(),
                    });
                }
                SectionKind::TimelineEntries { entries } => {
                    appended_entries.push(TimelineEntry {
                        id: new_entry_id,
                        origin_item_id: None,
                        enabled: sec.enabled,
                        primary_heading: sec.title,
                        secondary_heading: None,
                        start_date: String::new(),
                        end_date: None,
                        is_current: false,
                        bullets: Vec::new(),
                        tags: Vec::new(),
                    });
                    appended_entries.extend(entries);
                }
            }
            if let SectionKind::TimelineEntries { entries } = &mut body.sections[sec_idx - 1].kind {
                entries.extend(appended_entries);
            }
            Some(HierarchyChangeOutcome {
                created_section_id: None,
                created_entry_id: Some(new_entry_id),
                summary: "Demoted section to entry header.".to_string(),
            })
        }
        PrevTarget::Bullets => {
            let bullets = flatten_section_to_bullets(sec, language);
            if let SectionKind::SimpleBulletList { items } = &mut body.sections[sec_idx - 1].kind {
                items.extend(bullets);
            }
            Some(HierarchyChangeOutcome {
                created_section_id: None,
                created_entry_id: None,
                summary: "Demoted section to bullet points.".to_string(),
            })
        }
        PrevTarget::Categories => {
            let default_sep = match language {
                CvLanguage::English => ", ",
                CvLanguage::Arabic => "، ",
            };
            let title = sec.title.clone();
            let enabled = sec.enabled;
            let items: Vec<String> = match sec.kind {
                SectionKind::SimpleBulletList { items } => items
                    .into_iter()
                    .map(|b| b.text.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                SectionKind::Summary { text } => text
                    .split([',', '،', '\n'])
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                other => {
                    let temp = CvSection {
                        id: sec.id,
                        origin_item_id: None,
                        title: String::new(),
                        enabled,
                        kind: other,
                    };
                    flatten_section_to_bullets(temp, language)
                        .into_iter()
                        .map(|b| b.text)
                        .collect()
                }
            };
            if let SectionKind::CategorizedInlineList { categories } =
                &mut body.sections[sec_idx - 1].kind
            {
                categories.push(SkillCategoryItem {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    enabled,
                    category_label: title,
                    separator: default_sep.to_string(),
                    items,
                });
            }
            Some(HierarchyChangeOutcome {
                created_section_id: None,
                created_entry_id: None,
                summary: "Demoted section to skill category.".to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_timeline_body() -> (SanitizedCvBody, ItemId, ItemId, [ItemId; 3]) {
        let b0 = BulletItem::new("Led core security audits.");
        let b1 = BulletItem::new("CrowdStrike");
        let b2 = BulletItem::new("Authored 15+ Splunk detection rules.");
        let ids = [b0.id, b1.id, b2.id];
        let entry = TimelineEntry {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: true,
            primary_heading: "Independent Research".to_string(),
            secondary_heading: Some("Security Researcher".to_string()),
            start_date: "Mar 2021".to_string(),
            end_date: None,
            is_current: true,
            bullets: vec![b0, b1, b2],
            tags: Vec::new(),
        };
        let entry_id = entry.id;
        let sec = CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: "Professional Experience".to_string(),
            enabled: true,
            kind: SectionKind::TimelineEntries {
                entries: vec![entry],
            },
        };
        let sec_id = sec.id;
        let body = SanitizedCvBody {
            language: CvLanguage::English,
            sections: vec![sec],
        };
        (body, sec_id, entry_id, ids)
    }

    #[test]
    fn promote_bullet_to_entry_and_demote_back_roundtrips_without_losing_bullets() {
        let (mut body, sec_id, entry_id, [_b0, b1, _b2]) = sample_timeline_body();

        let out = promote_bullet_to_entry(&mut body, sec_id, entry_id, b1).expect("promote");
        let new_entry_id = out.created_entry_id.expect("new entry id");

        let SectionKind::TimelineEntries { entries } = &body.sections[0].kind else {
            panic!("expected timeline");
        };
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].bullets.len(), 1);
        assert_eq!(entries[0].bullets[0].text, "Led core security audits.");
        assert_eq!(entries[1].primary_heading, "CrowdStrike");
        assert_eq!(entries[1].bullets.len(), 1);
        assert_eq!(
            entries[1].bullets[0].text,
            "Authored 15+ Splunk detection rules."
        );

        // Demoting the new entry back restores the exact 3 bullets under entry 0.
        assert!(demote_entry_target_label(&body, sec_id, new_entry_id).is_some());
        demote_entry_to_bullet(&mut body, sec_id, new_entry_id).expect("demote back");

        let SectionKind::TimelineEntries { entries } = &body.sections[0].kind else {
            panic!("expected timeline");
        };
        assert_eq!(entries.len(), 1);
        let texts: Vec<&str> = entries[0].bullets.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "Led core security audits.",
                "CrowdStrike",
                "Authored 15+ Splunk detection rules.",
            ]
        );
    }

    #[test]
    fn promote_bullet_to_section_and_demote_section_to_entry_preserve_all_items() {
        let (mut body, sec_id, entry_id, [_b0, b1, _b2]) = sample_timeline_body();

        // Promote b1 ("CrowdStrike") directly to a Section header -> trailing b2 moves with it.
        let out = promote_bullet_to_section(&mut body, sec_id, Some(entry_id), b1)
            .expect("promote bullet to section");
        let new_sec_id = out.created_section_id.expect("new section id");
        assert_eq!(body.sections.len(), 2);
        assert_eq!(body.sections[1].title, "CrowdStrike");
        match &body.sections[1].kind {
            SectionKind::SimpleBulletList { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].text, "Authored 15+ Splunk detection rules.");
            }
            other => panic!("expected simple bullet list, got {other:?}"),
        }

        // Now demote that section back into the preceding TimelineEntries section -> becomes Entry header!
        assert_eq!(
            demote_section_target_label(&body, new_sec_id),
            Some("Demote section to entry header")
        );
        let demoted = demote_section(&mut body, new_sec_id).expect("demote section");
        assert!(demoted.created_entry_id.is_some());
        assert_eq!(body.sections.len(), 1);
        match &body.sections[0].kind {
            SectionKind::TimelineEntries { entries } => {
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[1].primary_heading, "CrowdStrike");
                assert_eq!(entries[1].bullets.len(), 1);
            }
            _ => panic!("expected timeline"),
        }
    }

    #[test]
    fn promote_entry_to_section_preserves_role_dates_and_bullets() {
        let (mut body, sec_id, entry_id, _) = sample_timeline_body();

        let out = promote_entry_to_section(&mut body, sec_id, entry_id).expect("promote entry");
        let new_sec_id = out.created_section_id.expect("new sec id");
        assert_eq!(body.sections.len(), 2);
        assert_eq!(body.sections[1].id, new_sec_id);
        assert_eq!(body.sections[1].title, "Independent Research");
        match &body.sections[1].kind {
            SectionKind::TimelineEntries { entries } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].primary_heading, "Security Researcher");
                assert_eq!(entries[0].start_date, "Mar 2021");
                assert!(entries[0].is_current);
                assert_eq!(entries[0].bullets.len(), 3);
            }
            other => panic!("expected timeline entries preserving role/dates, got {other:?}"),
        }
    }

    #[test]
    fn demote_sole_entry_converts_section_to_simple_bullet_list() {
        let (mut body, sec_id, entry_id, _) = sample_timeline_body();

        assert!(demote_entry_target_label(&body, sec_id, entry_id).is_some());
        demote_entry_to_bullet(&mut body, sec_id, entry_id).expect("demote sole entry");

        match &body.sections[0].kind {
            SectionKind::SimpleBulletList { items } => {
                assert_eq!(items.len(), 4);
                assert_eq!(
                    items[0].text,
                    "Independent Research — Security Researcher (Mar 2021 - (Currently))"
                );
                assert_eq!(items[1].text, "Led core security audits.");
            }
            other => panic!("expected SimpleBulletList, got {other:?}"),
        }
    }

    #[test]
    fn promote_category_to_section_and_demote_back_to_category() {
        let cat = SkillCategoryItem {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: true,
            category_label: "Languages".to_string(),
            separator: ", ".to_string(),
            items: vec!["Rust".to_string(), "Python".to_string()],
        };
        let cat_id = cat.id;
        let sec = CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: "Skills".to_string(),
            enabled: true,
            kind: SectionKind::CategorizedInlineList {
                categories: vec![cat],
            },
        };
        let sec_id = sec.id;
        let mut body = SanitizedCvBody {
            language: CvLanguage::English,
            sections: vec![sec],
        };

        let out = promote_category_to_section(&mut body, sec_id, cat_id).expect("promote cat");
        let new_sec_id = out.created_section_id.expect("new sec");
        assert_eq!(body.sections.len(), 2);
        assert_eq!(body.sections[1].title, "Languages");

        assert_eq!(
            demote_section_target_label(&body, new_sec_id),
            Some("Demote section to skill category")
        );
        demote_section(&mut body, new_sec_id).expect("demote back to category");
        assert_eq!(body.sections.len(), 1);
        match &body.sections[0].kind {
            SectionKind::CategorizedInlineList { categories } => {
                assert_eq!(categories.len(), 1);
                assert_eq!(categories[0].category_label, "Languages");
                assert_eq!(categories[0].items, vec!["Rust", "Python"]);
            }
            _ => panic!("expected categorized inline list"),
        }
    }
}
