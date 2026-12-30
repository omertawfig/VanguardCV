use super::*;

pub fn drag_crossed_threshold(
    from_idx: usize,
    to_idx: usize,
    mouse_pos: Point<Pixels>,
    target_bounds: Bounds<Pixels>,
    axis: DragAxis,
) -> bool {
    match axis {
        DragAxis::Vertical => {
            let target_h = f32::from(target_bounds.size.height);
            // Directional hysteresis + clamped threshold prevents oscillation across unequal row heights.
            let threshold = px((target_h * 0.40).clamp(12.0, 44.0));
            if from_idx < to_idx {
                mouse_pos.y >= target_bounds.top() + threshold
            } else {
                mouse_pos.y <= target_bounds.bottom() - threshold
            }
        }
        DragAxis::Horizontal { is_rtl } => {
            let target_w = f32::from(target_bounds.size.width);
            let threshold = px((target_w * 0.35).clamp(8.0, 36.0));
            let moving_right = if is_rtl {
                from_idx > to_idx
            } else {
                from_idx < to_idx
            };
            if moving_right {
                mouse_pos.x >= target_bounds.left() + threshold
            } else {
                mouse_pos.x <= target_bounds.right() - threshold
            }
        }
    }
}

impl WorkspaceView {
    // -----------------------------------------------------------------------
    // Editor CRUD: Rename CV, Sections, Summary, Entries, Bullets, Categories
    // -----------------------------------------------------------------------

    pub fn active_doc_is_rtl(&self) -> bool {
        self.active_document()
            .map(|d| d.body.language.is_rtl())
            .unwrap_or(false)
    }

    pub fn sync_editor_input_rtl(&self, is_rtl: bool, cx: &mut Context<Self>) {
        let inputs: [(&Entity<TextInput>, &'static str); 18] = [
            (&self.rename_title_input, placeholders::rename_cv(is_rtl)),
            (&self.sec_title_input, placeholders::section_title(is_rtl)),
            (&self.rename_section_input, placeholders::rename_section(is_rtl)),
            (&self.summary_text_input, placeholders::summary_text(is_rtl)),
            (&self.entry_org_input, placeholders::entry_org(is_rtl)),
            (&self.entry_role_input, placeholders::entry_role(is_rtl)),
            (&self.entry_start_input, placeholders::entry_start(is_rtl)),
            (&self.entry_end_input, placeholders::entry_end(is_rtl)),
            (&self.bullet_text_input, placeholders::bullet_text(is_rtl)),
            (&self.cat_label_input, placeholders::cat_label(is_rtl)),
            (&self.cat_items_input, placeholders::cat_items(is_rtl)),
            (&self.pii_name_input, placeholders::pii_name(is_rtl)),
            (&self.pii_headline_input, placeholders::pii_headline(is_rtl)),
            (&self.pii_location_input, placeholders::pii_location(is_rtl)),
            (&self.social_platform_input, placeholders::social_platform(is_rtl)),
            (&self.custom_field_label_input, placeholders::custom_field_label(is_rtl)),
            (&self.custom_field_value_input, placeholders::custom_field_value(is_rtl)),
            (&self.proposal_edit_input, placeholders::proposal_edit(is_rtl)),
        ];
        for (input, placeholder) in inputs {
            input.update(cx, |i, cx| {
                i.set_rtl(is_rtl);
                i.set_placeholder(placeholder);
                cx.notify();
            });
        }
    }

    pub fn open_rename_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(title) = self.active_document().map(|d| d.title.clone()) else {
            return;
        };
        let is_rtl = self.active_doc_is_rtl();
        self.rename_title_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(title);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::RenameCv);
    }

    pub fn save_rename(&mut self, cx: &mut Context<Self>) {
        let new_title = self.rename_title_input.read(cx).text().trim().to_string();
        if !new_title.is_empty() {
            if let Some(doc) = self
                .documents
                .iter_mut()
                .find(|d| Some(d.id) == self.active_doc_id)
            {
                doc.title = new_title;
            }
            self.persist_active_doc(cx);
            self.notify("CV renamed.");
        }
        self.active_dialog = None;
    }

    pub fn open_add_section_dialog(&mut self, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.sec_title_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.sec_type_selection = "Timeline entries".to_string();
        self.active_dialog = Some(Dialog::AddSection);
    }

    pub fn execute_add_section(&mut self, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        let title = self.sec_title_input.read(cx).text().trim().to_string();
        let final_title = if title.is_empty() {
            if is_rtl {
                "قسم جديد".to_string()
            } else {
                "New Section".to_string()
            }
        } else {
            title
        };

        let kind = match self.sec_type_selection.as_str() {
            "Paragraph summary" => SectionKind::Summary {
                text: String::new(),
            },
            "Categorized skills" => SectionKind::CategorizedInlineList {
                categories: Vec::new(),
            },
            "Bullet list" => SectionKind::SimpleBulletList { items: Vec::new() },
            _ => SectionKind::TimelineEntries {
                entries: Vec::new(),
            },
        };

        let new_sec = CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: final_title.clone(),
            enabled: true,
            kind,
        };
        let sec_id = new_sec.id;

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            doc.body.sections.push(new_sec);
        }
        self.expanded_sections.insert(sec_id, true);
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(format!("Added section \"{final_title}\"."));
    }

    pub fn open_rename_section_dialog(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        let current = self
            .active_document()
            .and_then(|doc| doc.body.sections.iter().find(|s| s.id == section_id))
            .map(|s| s.title.clone())
            .unwrap_or_default();
        self.rename_section_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(current);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::RenameSection { section_id });
    }

    pub fn save_rename_section(&mut self, cx: &mut Context<Self>) {
        let section_id = match self.active_dialog {
            Some(Dialog::RenameSection { section_id }) => section_id,
            _ => return,
        };
        let new_title = self.rename_section_input.read(cx).text().trim().to_string();
        if !new_title.is_empty() {
            if let Some(doc) = self
                .documents
                .iter_mut()
                .find(|d| Some(d.id) == self.active_doc_id)
                && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            {
                sec.title = new_title;
            }
            self.persist_active_doc(cx);
            self.notify("Section renamed.");
        }
        self.active_dialog = None;
    }

    pub fn open_confirm_delete_section_dialog(&mut self, section_id: ItemId) {
        self.active_dialog = Some(Dialog::ConfirmDeleteSection { section_id });
    }

    pub fn delete_section(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            doc.body.sections.retain(|s| s.id != section_id);
        }
        self.expanded_sections.remove(&section_id);
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Section removed.");
    }

    pub fn open_edit_summary_dialog(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        let current = self
            .active_document()
            .and_then(|doc| doc.body.sections.iter().find(|s| s.id == section_id))
            .and_then(|s| match &s.kind {
                SectionKind::Summary { text } => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default();
        self.summary_text_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(current);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditSummary { section_id });
    }

    pub fn save_summary_from_dialog(&mut self, cx: &mut Context<Self>) {
        let section_id = match self.active_dialog {
            Some(Dialog::EditSummary { section_id }) => section_id,
            _ => return,
        };
        let new_text = self.summary_text_input.read(cx).text().trim().to_string();
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::Summary { text } = &mut sec.kind
        {
            *text = new_text;
        }
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Summary updated.");
    }

    pub fn open_add_entry_dialog(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.editing_entry_id = None;
        self.entry_is_current = false;
        self.entry_dialog_level = ItemHierarchyLevel::EntryHeader;
        self.entry_org_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.entry_role_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.entry_start_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.entry_end_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditEntry {
            section_id,
            is_new: true,
        });
    }

    pub fn open_edit_entry_dialog(
        &mut self,
        section_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        let Some((org, role, start, end, is_current)) = self
            .active_document()
            .and_then(|doc| doc.body.sections.iter().find(|s| s.id == section_id))
            .and_then(|sec| match &sec.kind {
                SectionKind::TimelineEntries { entries } => entries.iter().find(|e| e.id == entry_id),
                _ => None,
            })
            .map(|entry| {
                (
                    entry.primary_heading.clone(),
                    entry.secondary_heading.clone().unwrap_or_default(),
                    entry.start_date.clone(),
                    entry.end_date.clone().unwrap_or_default(),
                    entry.is_current,
                )
            })
        else {
            return;
        };

        let is_rtl = self.active_doc_is_rtl();
        self.editing_entry_id = Some(entry_id);
        self.entry_is_current = is_current;
        self.entry_dialog_level = ItemHierarchyLevel::EntryHeader;
        self.entry_org_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(org);
            cx.notify();
        });
        self.entry_role_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(role);
            cx.notify();
        });
        self.entry_start_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(start);
            cx.notify();
        });
        self.entry_end_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(end);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditEntry {
            section_id,
            is_new: false,
        });
    }

    pub fn save_entry_from_dialog(&mut self, cx: &mut Context<Self>) {
        let (section_id, is_new) = match self.active_dialog {
            Some(Dialog::EditEntry { section_id, is_new }) => (section_id, is_new),
            _ => return,
        };

        let org = self.entry_org_input.read(cx).text().trim().to_string();
        let role = self.entry_role_input.read(cx).text().trim().to_string();
        let start = self.entry_start_input.read(cx).text().trim().to_string();
        let end = self.entry_end_input.read(cx).text().trim().to_string();
        let is_current = self.entry_is_current;

        if org.is_empty() {
            self.notify_error("Organization or institution name is required.");
            return;
        }

        let secondary = if role.is_empty() { None } else { Some(role) };
        let end_date = if is_current || end.is_empty() {
            None
        } else {
            Some(end)
        };
        let target_level = self.entry_dialog_level;
        let mut created_sec_id = None;
        let mut created_entry_id = None;
        let mut notice = if is_new {
            "Entry added.".to_string()
        } else {
            "Entry updated.".to_string()
        };

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            let language = doc.body.language;
            match target_level {
                ItemHierarchyLevel::EntryHeader => {
                    if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                        && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                    {
                        if is_new {
                            let mut entry = TimelineEntry::new(org, start);
                            entry.secondary_heading = secondary;
                            entry.end_date = end_date;
                            entry.is_current = is_current;
                            created_entry_id = Some(entry.id);
                            entries.push(entry);
                        } else if let Some(eid) = self.editing_entry_id
                            && let Some(existing) = entries.iter_mut().find(|e| e.id == eid)
                        {
                            existing.primary_heading = org;
                            existing.secondary_heading = secondary;
                            existing.start_date = start;
                            existing.end_date = end_date;
                            existing.is_current = is_current;
                        }
                    }
                }
                ItemHierarchyLevel::SectionHeader => {
                    if is_new {
                        if let Some(sec_idx) =
                            doc.body.sections.iter().position(|s| s.id == section_id)
                        {
                            let new_sec_id = Uuid::new_v4();
                            created_sec_id = Some(new_sec_id);
                            let has_extra = secondary.is_some()
                                || !start.is_empty()
                                || end_date.is_some()
                                || is_current;
                            let kind = if has_extra {
                                let mut sub = TimelineEntry::new(
                                    secondary.unwrap_or_else(|| org.clone()),
                                    start,
                                );
                                sub.end_date = end_date;
                                sub.is_current = is_current;
                                created_entry_id = Some(sub.id);
                                SectionKind::TimelineEntries { entries: vec![sub] }
                            } else {
                                SectionKind::TimelineEntries {
                                    entries: Vec::new(),
                                }
                            };
                            doc.body.sections.insert(
                                sec_idx + 1,
                                CvSection {
                                    id: new_sec_id,
                                    origin_item_id: None,
                                    title: org,
                                    enabled: true,
                                    kind,
                                },
                            );
                            notice = "Added as section header.".to_string();
                        }
                    } else if let Some(eid) = self.editing_entry_id {
                        if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                            && let Some(existing) = entries.iter_mut().find(|e| e.id == eid)
                        {
                            existing.primary_heading = org;
                            existing.secondary_heading = secondary;
                            existing.start_date = start;
                            existing.end_date = end_date;
                            existing.is_current = is_current;
                        }
                        if let Some(outcome) =
                            promote_entry_to_section(&mut doc.body, section_id, eid)
                        {
                            created_sec_id = outcome.created_section_id;
                            created_entry_id = outcome.created_entry_id;
                            notice = outcome.summary;
                        }
                    }
                }
                ItemHierarchyLevel::BulletPoint => {
                    if is_new {
                        let mut temp = TimelineEntry::new(org, start);
                        temp.secondary_heading = secondary;
                        temp.end_date = end_date;
                        temp.is_current = is_current;
                        let bullet_text = format_entry_as_bullet_text(&temp, language);
                        if !bullet_text.is_empty()
                            && let Some(sec) =
                                doc.body.sections.iter_mut().find(|s| s.id == section_id)
                            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                            && let Some(last_entry) = entries.last_mut()
                        {
                            last_entry.bullets.push(BulletItem::new(bullet_text));
                            notice = "Added as bullet point.".to_string();
                        }
                    } else if let Some(eid) = self.editing_entry_id {
                        if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                            && let Some(existing) = entries.iter_mut().find(|e| e.id == eid)
                        {
                            existing.primary_heading = org;
                            existing.secondary_heading = secondary;
                            existing.start_date = start;
                            existing.end_date = end_date;
                            existing.is_current = is_current;
                        }
                        if let Some(outcome) =
                            demote_entry_to_bullet(&mut doc.body, section_id, eid)
                        {
                            notice = outcome.summary;
                        }
                    }
                }
            }
        }

        if let Some(sec_id) = created_sec_id {
            self.expanded_sections.insert(sec_id, true);
        }
        if let Some(eid) = created_entry_id {
            self.expanded_entries.insert(eid, true);
        }
        self.interactive_pages_cache.borrow_mut().take();
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(notice);
    }

    pub fn delete_current_entry(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::EditEntry { section_id, .. }) = self.active_dialog else {
            return;
        };
        let Some(eid) = self.editing_entry_id.take() else {
            return;
        };
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
        {
            entries.retain(|e| e.id != eid);
        }
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Entry deleted.");
    }

    pub fn open_add_bullet_dialog(
        &mut self,
        section_id: ItemId,
        entry_id: Option<ItemId>,
        cx: &mut Context<Self>,
    ) {
        let is_rtl = self.active_doc_is_rtl();
        self.editing_bullet_id = None;
        self.bullet_dialog_level = ItemHierarchyLevel::BulletPoint;
        self.bullet_text_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditBullet {
            section_id,
            entry_id,
            is_new: true,
        });
    }

    pub fn open_edit_bullet_dialog(
        &mut self,
        section_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self
            .active_document()
            .and_then(|doc| doc.body.sections.iter().find(|s| s.id == section_id))
            .and_then(|sec| match (&sec.kind, entry_id) {
                (SectionKind::TimelineEntries { entries }, Some(eid)) => entries
                    .iter()
                    .find(|e| e.id == eid)
                    .and_then(|e| e.bullets.iter().find(|b| b.id == bullet_id)),
                (SectionKind::SimpleBulletList { items }, None) => {
                    items.iter().find(|b| b.id == bullet_id)
                }
                _ => None,
            })
            .map(|b| b.text.clone())
        else {
            return;
        };

        let is_rtl = self.active_doc_is_rtl();
        self.editing_bullet_id = Some(bullet_id);
        self.bullet_dialog_level = ItemHierarchyLevel::BulletPoint;
        self.bullet_text_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(text);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditBullet {
            section_id,
            entry_id,
            is_new: false,
        });
    }

    pub fn save_bullet_from_dialog(&mut self, cx: &mut Context<Self>) {
        let (section_id, entry_id, is_new) = match self.active_dialog {
            Some(Dialog::EditBullet {
                section_id,
                entry_id,
                is_new,
            }) => (section_id, entry_id, is_new),
            _ => return,
        };

        let text = self.bullet_text_input.read(cx).text().trim().to_string();
        if text.is_empty() {
            self.notify_error("Text cannot be empty.");
            return;
        }

        let target_level = self.bullet_dialog_level;
        let mut created_sec_id = None;
        let mut created_entry_id = None;
        let mut notice = if is_new {
            "Achievement added.".to_string()
        } else {
            "Achievement updated.".to_string()
        };

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            match target_level {
                ItemHierarchyLevel::BulletPoint => {
                    if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id) {
                        match &mut sec.kind {
                            SectionKind::TimelineEntries { entries } => {
                                if let Some(eid) = entry_id
                                    && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                                {
                                    if is_new {
                                        entry.bullets.push(BulletItem::new(text));
                                    } else if let Some(bid) = self.editing_bullet_id
                                        && let Some(b) =
                                            entry.bullets.iter_mut().find(|b| b.id == bid)
                                    {
                                        b.text = text;
                                    }
                                }
                            }
                            SectionKind::SimpleBulletList { items } => {
                                if is_new {
                                    items.push(BulletItem::new(text));
                                } else if let Some(bid) = self.editing_bullet_id
                                    && let Some(b) = items.iter_mut().find(|b| b.id == bid)
                                {
                                    b.text = text;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                ItemHierarchyLevel::EntryHeader => {
                    if is_new {
                        if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                        {
                            let new_entry = TimelineEntry::new(text, "");
                            created_entry_id = Some(new_entry.id);
                            let insert_pos = entry_id
                                .and_then(|eid| entries.iter().position(|e| e.id == eid))
                                .map(|idx| idx + 1)
                                .unwrap_or(entries.len());
                            entries.insert(insert_pos, new_entry);
                            notice = "Added as entry header.".to_string();
                        }
                    } else if let (Some(eid), Some(bid)) = (entry_id, self.editing_bullet_id) {
                        if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
                            && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                            && let Some(b) = entry.bullets.iter_mut().find(|b| b.id == bid)
                        {
                            b.text = text;
                        }
                        if let Some(outcome) =
                            promote_bullet_to_entry(&mut doc.body, section_id, eid, bid)
                        {
                            created_entry_id = outcome.created_entry_id;
                            notice = outcome.summary;
                        }
                    }
                }
                ItemHierarchyLevel::SectionHeader => {
                    if is_new {
                        if let Some(sec_idx) =
                            doc.body.sections.iter().position(|s| s.id == section_id)
                        {
                            let new_sec_id = Uuid::new_v4();
                            created_sec_id = Some(new_sec_id);
                            let new_kind = match &doc.body.sections[sec_idx].kind {
                                SectionKind::TimelineEntries { .. } => {
                                    SectionKind::TimelineEntries {
                                        entries: Vec::new(),
                                    }
                                }
                                _ => SectionKind::SimpleBulletList { items: Vec::new() },
                            };
                            doc.body.sections.insert(
                                sec_idx + 1,
                                CvSection {
                                    id: new_sec_id,
                                    origin_item_id: None,
                                    title: text,
                                    enabled: true,
                                    kind: new_kind,
                                },
                            );
                            notice = "Added as section header.".to_string();
                        }
                    } else if let Some(bid) = self.editing_bullet_id {
                        if let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
                        {
                            match (&mut sec.kind, entry_id) {
                                (SectionKind::TimelineEntries { entries }, Some(eid)) => {
                                    if let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                                        && let Some(b) =
                                            entry.bullets.iter_mut().find(|b| b.id == bid)
                                    {
                                        b.text = text;
                                    }
                                }
                                (SectionKind::SimpleBulletList { items }, None) => {
                                    if let Some(b) = items.iter_mut().find(|b| b.id == bid) {
                                        b.text = text;
                                    }
                                }
                                _ => {}
                            }
                        }
                        if let Some(outcome) =
                            promote_bullet_to_section(&mut doc.body, section_id, entry_id, bid)
                        {
                            created_sec_id = outcome.created_section_id;
                            notice = outcome.summary;
                        }
                    }
                }
            }
        }

        if let Some(sec_id) = created_sec_id {
            self.expanded_sections.insert(sec_id, true);
        }
        if let Some(eid) = created_entry_id {
            self.expanded_entries.insert(eid, true);
        }
        self.interactive_pages_cache.borrow_mut().take();
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(notice);
    }

    // -----------------------------------------------------------------------
    // Hierarchy Level Conversions (Promote Point -> Header / Demote Header -> Point)
    // -----------------------------------------------------------------------

    fn finish_hierarchy_change(&mut self, outcome: HierarchyChangeOutcome, cx: &mut Context<Self>) {
        if let Some(sec_id) = outcome.created_section_id {
            self.expanded_sections.insert(sec_id, true);
        }
        if let Some(entry_id) = outcome.created_entry_id {
            self.expanded_entries.insert(entry_id, true);
        }
        self.interactive_pages_cache.borrow_mut().take();
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.notify(outcome.summary);
    }

    pub fn promote_bullet_level(
        &mut self,
        section_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let outcome = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            .and_then(|doc| match entry_id {
                Some(eid) => promote_bullet_to_entry(&mut doc.body, section_id, eid, bullet_id),
                None => promote_bullet_to_section(&mut doc.body, section_id, None, bullet_id),
            });
        if let Some(out) = outcome {
            self.finish_hierarchy_change(out, cx);
        }
    }

    pub fn promote_entry_level(
        &mut self,
        section_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let outcome = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            .and_then(|doc| promote_entry_to_section(&mut doc.body, section_id, entry_id));
        if let Some(out) = outcome {
            self.finish_hierarchy_change(out, cx);
        }
    }

    pub fn promote_category_level(
        &mut self,
        section_id: ItemId,
        category_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let outcome = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            .and_then(|doc| promote_category_to_section(&mut doc.body, section_id, category_id));
        if let Some(out) = outcome {
            self.finish_hierarchy_change(out, cx);
        }
    }

    pub fn demote_entry_level(
        &mut self,
        section_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        let outcome = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            .and_then(|doc| demote_entry_to_bullet(&mut doc.body, section_id, entry_id));
        if let Some(out) = outcome {
            self.finish_hierarchy_change(out, cx);
        }
    }

    pub fn demote_section_level(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        let outcome = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            .and_then(|doc| demote_section(&mut doc.body, section_id));
        if let Some(out) = outcome {
            if matches!(self.active_dialog, Some(Dialog::RenameSection { .. })) {
                self.active_dialog = None;
            }
            self.finish_hierarchy_change(out, cx);
        }
    }

    pub fn delete_current_bullet(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::EditBullet {
            section_id,
            entry_id,
            ..
        }) = self.active_dialog
        else {
            return;
        };
        let Some(bid) = self.editing_bullet_id.take() else {
            return;
        };

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
        {
            match &mut sec.kind {
                SectionKind::TimelineEntries { entries } => {
                    if let Some(eid) = entry_id
                        && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                    {
                        entry.bullets.retain(|b| b.id != bid);
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    items.retain(|b| b.id != bid);
                }
                _ => {}
            }
        }

        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Achievement deleted.");
    }

    pub fn open_add_category_dialog(&mut self, section_id: ItemId, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.editing_category_id = None;
        self.cat_separator = if is_rtl { "، " } else { ", " }.to_string();
        self.cat_label_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.cat_items_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditCategory {
            section_id,
            is_new: true,
        });
    }

    pub fn open_edit_category_dialog(
        &mut self,
        section_id: ItemId,
        category_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        let is_rtl = self.active_doc_is_rtl();
        let default_sep = if is_rtl { "، " } else { ", " };
        let Some((label, items_joined, separator)) = self
            .active_document()
            .and_then(|doc| doc.body.sections.iter().find(|s| s.id == section_id))
            .and_then(|sec| match &sec.kind {
                SectionKind::CategorizedInlineList { categories } => {
                    categories.iter().find(|c| c.id == category_id)
                }
                _ => None,
            })
            .map(|cat| {
                let sep = if cat.separator.is_empty() {
                    default_sep.to_string()
                } else {
                    cat.separator.clone()
                };
                (cat.category_label.clone(), cat.items.join(default_sep), sep)
            })
        else {
            return;
        };

        self.editing_category_id = Some(category_id);
        self.cat_separator = separator;
        self.cat_label_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(label);
            cx.notify();
        });
        self.cat_items_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(items_joined);
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditCategory {
            section_id,
            is_new: false,
        });
    }

    pub fn save_category_from_dialog(&mut self, cx: &mut Context<Self>) {
        let (section_id, is_new) = match self.active_dialog {
            Some(Dialog::EditCategory { section_id, is_new }) => (section_id, is_new),
            _ => return,
        };

        let label = self.cat_label_input.read(cx).text().trim().to_string();
        let items_raw = self.cat_items_input.read(cx).text().to_string();
        if label.is_empty() {
            self.notify_error("Category name is required.");
            return;
        }
        let items: Vec<String> = items_raw
            .split([',', '،', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let separator = self.cat_separator.clone();

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
        {
            if is_new {
                categories.push(SkillCategoryItem {
                    id: Uuid::new_v4(),
                    origin_item_id: None,
                    enabled: true,
                    category_label: label,
                    separator,
                    items,
                });
            } else if let Some(cid) = self.editing_category_id
                && let Some(existing) = categories.iter_mut().find(|c| c.id == cid)
            {
                existing.category_label = label;
                existing.separator = separator;
                existing.items = items;
            }
        }

        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(if is_new {
            "Skill category added."
        } else {
            "Skill category updated."
        });
    }

    pub fn delete_current_category(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::EditCategory { section_id, .. }) = self.active_dialog else {
            return;
        };
        let Some(cid) = self.editing_category_id.take() else {
            return;
        };
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
        {
            categories.retain(|c| c.id != cid);
        }
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Skill category deleted.");
    }

    pub fn toggle_category_enabled(
        &mut self,
        section_id: ItemId,
        category_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == section_id)
            && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
            && let Some(cat) = categories.iter_mut().find(|c| c.id == category_id)
        {
            cat.enabled = !cat.enabled;
        }
        self.persist_active_doc(cx);
    }

    // -----------------------------------------------------------------------
    // Personal Info (PII Header) CRUD
    // -----------------------------------------------------------------------

    pub fn open_edit_contact_dialog(&mut self, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        let Some(h) = self.active_document().map(|d| d.pii_header.clone()) else {
            return;
        };
        self.pii_name_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(h.full_name);
            cx.notify();
        });
        self.pii_headline_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(h.headline_job_title.unwrap_or_default());
            cx.notify();
        });
        self.pii_email_input.update(cx, |i, cx| {
            i.set_rtl(false);
            i.set_value(h.email.unwrap_or_default());
            cx.notify();
        });
        self.pii_phone_input.update(cx, |i, cx| {
            i.set_rtl(false);
            i.set_value(h.phone.unwrap_or_default());
            cx.notify();
        });
        self.pii_location_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(h.location.unwrap_or_default());
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditContact);
    }

    pub fn save_contact_from_dialog(&mut self, cx: &mut Context<Self>) {
        let full_name = self.pii_name_input.read(cx).text().trim().to_string();
        let headline = self.pii_headline_input.read(cx).text().trim().to_string();
        let email = self.pii_email_input.read(cx).text().trim().to_string();
        let phone = self.pii_phone_input.read(cx).text().trim().to_string();
        let location = self.pii_location_input.read(cx).text().trim().to_string();

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            doc.pii_header.full_name = full_name;
            doc.pii_header.headline_job_title = (!headline.is_empty()).then_some(headline);
            doc.pii_header.email = (!email.is_empty()).then_some(email);
            doc.pii_header.phone = (!phone.is_empty()).then_some(phone);
            doc.pii_header.location = (!location.is_empty()).then_some(location);
        }
        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify("Contact header updated locally.");
    }

    pub fn open_add_social_dialog(&mut self, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.social_platform_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.social_display_input.update(cx, |i, cx| {
            i.set_value("");
            cx.notify();
        });
        self.social_url_input.update(cx, |i, cx| {
            i.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditSocialLink { link_id: None });
    }

    pub fn open_edit_social_dialog(&mut self, link: &SocialLink, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.social_platform_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(link.platform.clone());
            cx.notify();
        });
        self.social_display_input.update(cx, |i, cx| {
            i.set_value(link.display_text.clone());
            cx.notify();
        });
        self.social_url_input.update(cx, |i, cx| {
            i.set_value(link.url.clone());
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditSocialLink {
            link_id: Some(link.id),
        });
    }

    pub fn save_social_link_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::EditSocialLink { link_id }) = self.active_dialog else {
            return;
        };
        let platform = self
            .social_platform_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        let display = self.social_display_input.read(cx).text().trim().to_string();
        let url = self.social_url_input.read(cx).text().trim().to_string();

        if platform.is_empty() && url.is_empty() {
            self.notify_error("Provide at least a platform name and URL.");
            return;
        }
        let final_platform = if platform.is_empty() {
            "Link".to_string()
        } else {
            platform
        };
        let final_display = if display.is_empty() {
            url.clone()
        } else {
            display
        };
        let final_url = if url.is_empty() {
            final_display.clone()
        } else {
            url
        };

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            if let Some(id) = link_id {
                if let Some(existing) = doc.pii_header.social_links.iter_mut().find(|l| l.id == id)
                {
                    existing.platform = final_platform;
                    existing.display_text = final_display;
                    existing.url = final_url;
                }
            } else {
                doc.pii_header.social_links.push(SocialLink {
                    id: Uuid::new_v4(),
                    platform: final_platform,
                    display_text: final_display,
                    url: final_url,
                    enabled: true,
                });
            }
        }

        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(if link_id.is_some() {
            "Social link updated."
        } else {
            "Social link added."
        });
    }

    pub fn toggle_social_link_enabled(&mut self, link_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(link) = doc
                .pii_header
                .social_links
                .iter_mut()
                .find(|l| l.id == link_id)
        {
            link.enabled = !link.enabled;
        }
        self.persist_active_doc(cx);
    }

    pub fn delete_social_link(&mut self, link_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            doc.pii_header.social_links.retain(|l| l.id != link_id);
        }
        self.persist_active_doc(cx);
        self.notify("Social link removed.");
    }

    pub fn open_add_custom_field_dialog(&mut self, cx: &mut Context<Self>) {
        let is_rtl = self.active_doc_is_rtl();
        self.custom_field_label_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.custom_field_value_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditCustomField { field_id: None });
    }

    pub fn open_edit_custom_field_dialog(
        &mut self,
        field: &CustomHeaderField,
        cx: &mut Context<Self>,
    ) {
        let is_rtl = self.active_doc_is_rtl();
        self.custom_field_label_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(field.label.clone());
            cx.notify();
        });
        self.custom_field_value_input.update(cx, |i, cx| {
            i.set_rtl(is_rtl);
            i.set_value(field.value.clone());
            cx.notify();
        });
        self.active_dialog = Some(Dialog::EditCustomField {
            field_id: Some(field.id),
        });
    }

    pub fn save_custom_field_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::EditCustomField { field_id }) = self.active_dialog else {
            return;
        };
        let label = self
            .custom_field_label_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        let value = self
            .custom_field_value_input
            .read(cx)
            .text()
            .trim()
            .to_string();

        if label.is_empty() || value.is_empty() {
            self.notify_error("Both label and value are required.");
            return;
        }

        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            if let Some(id) = field_id {
                if let Some(existing) = doc.pii_header.custom_fields.iter_mut().find(|f| f.id == id)
                {
                    existing.label = label;
                    existing.value = value;
                }
            } else {
                doc.pii_header.custom_fields.push(CustomHeaderField {
                    id: Uuid::new_v4(),
                    label,
                    value,
                    enabled: true,
                });
            }
        }

        self.persist_active_doc(cx);
        self.active_dialog = None;
        self.notify(if field_id.is_some() {
            "Custom field updated."
        } else {
            "Custom field added."
        });
    }

    pub fn toggle_custom_field_enabled(&mut self, field_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(field) = doc
                .pii_header
                .custom_fields
                .iter_mut()
                .find(|f| f.id == field_id)
        {
            field.enabled = !field.enabled;
        }
        self.persist_active_doc(cx);
    }

    pub fn delete_custom_field(&mut self, field_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
        {
            doc.pii_header.custom_fields.retain(|f| f.id != field_id);
        }
        self.persist_active_doc(cx);
        self.notify("Custom field removed.");
    }


    // -----------------------------------------------------------------------
    // Editor Section / Entry / Bullet Toggles & Reordering
    // -----------------------------------------------------------------------

    pub fn toggle_section_expand(&mut self, sec_id: ItemId) {
        let current = self
            .expanded_sections
            .get(&sec_id)
            .copied()
            .unwrap_or_else(|| {
                self.active_document()
                    .and_then(|doc| doc.body.sections.iter().find(|s| s.id == sec_id))
                    .map(|s| match &s.kind {
                        SectionKind::Summary { .. } => true,
                        SectionKind::TimelineEntries { .. } => {
                            let lower = s.title.to_lowercase();
                            lower.contains("experience")
                                || s.title.contains("الخبر")
                                || s.title.contains("خبر")
                        }
                        _ => false,
                    })
                    .unwrap_or(false)
            });
        self.expanded_sections.insert(sec_id, !current);
    }

    pub fn toggle_entry_expand(&mut self, entry_id: ItemId) {
        let current = self
            .expanded_entries
            .get(&entry_id)
            .copied()
            .unwrap_or(true);
        self.expanded_entries.insert(entry_id, !current);
    }


    /// Switches the active CV's document language & PDF/DOCX template direction
    /// (`English` LTR vs `Arabic` RTL) and immediately re-renders the live PDF.
    pub fn set_active_document_language(&mut self, language: CvLanguage, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let mut changed = false;
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id)
            && doc.body.language != language
        {
            doc.body.language = language;
            changed = true;
        }
        if changed {
            self.sync_editor_input_rtl(language.is_rtl(), cx);
            self.persist_active_doc(cx);
            self.trigger_pdf_preview_render(cx);
            self.notify(format!("Template switched to {}.", language.template_label()));
        }
    }

    pub fn toggle_section_enabled(&mut self, sec_id: ItemId, cx: &mut Context<Self>) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == sec_id)
        {
            sec.enabled = !sec.enabled;
        }
        self.persist_active_doc(cx);
    }

    pub fn active_drag_slide(&self, item_id: ItemId) -> Option<DragSlideEntry> {
        let slide = self.drag_slides.get(&item_id).copied()?;
        if slide.started_at.elapsed() < Duration::from_millis(240) {
            Some(slide)
        } else {
            None
        }
    }

    pub fn begin_editor_drag(&mut self, kind: EditorDragKind) {
        self.end_preview_pan();
        self.active_drag_item = Some(kind);
        self.drag_did_reorder = false;
        self.active_drag_extent = None;
        self.last_drag_swap_at = None;
        self.drag_slides
            .retain(|_, s| s.started_at.elapsed() < Duration::from_millis(240));
    }

    pub fn handle_editor_drag_move(
        &mut self,
        dragged: &EditorDragKind,
        target: &EditorDragKind,
        mouse_pos: Point<Pixels>,
        target_bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.handle_editor_drag_move_with_axis(
            dragged,
            target,
            mouse_pos,
            target_bounds,
            DragAxis::Vertical,
            cx,
        );
    }

    pub fn handle_editor_drag_move_with_axis(
        &mut self,
        dragged: &EditorDragKind,
        target: &EditorDragKind,
        mouse_pos: Point<Pixels>,
        target_bounds: Bounds<Pixels>,
        axis: DragAxis,
        cx: &mut Context<Self>,
    ) {
        let target_span = match axis {
            DragAxis::Vertical => f32::from(target_bounds.size.height),
            DragAxis::Horizontal { .. } => f32::from(target_bounds.size.width),
        };
        if dragged == target {
            if target_span > 0.0 {
                self.active_drag_extent = Some(target_span);
            }
            return;
        }
        if !target_bounds.contains(&mouse_pos) {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(last) = self.last_drag_swap_at
            && now.duration_since(last) < Duration::from_millis(65)
        {
            return;
        }
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) else {
            return;
        };
        let Some((from_idx, to_idx)) = drag_item_index_pair_in_doc(doc, dragged, target) else {
            return;
        };
        if !drag_crossed_threshold(from_idx, to_idx, mouse_pos, target_bounds, axis) {
            return;
        }

        let displaced_info = displaced_item_ids_in_doc(doc, dragged, target);
        if reorder_item_in_doc(doc, dragged, target) {
            self.interactive_pages_cache.borrow_mut().take();
            if let Some((dragged_id, displaced_ids, moved_forward)) = displaced_info {
                let gap = drag_kind_gap_px(dragged);
                let dragged_span = self.active_drag_extent.unwrap_or(target_span);
                let (min_step, max_sib, max_self) = match axis {
                    DragAxis::Vertical => (26.0, 160.0, 180.0),
                    DragAxis::Horizontal { .. } => (20.0, 140.0, 160.0),
                };
                let sibling_step = (dragged_span + gap).clamp(min_step, max_sib);
                let count = displaced_ids.len().max(1) as f32;
                let self_step = ((target_span + gap) * count).clamp(min_step, max_self);

                self.drag_slides
                    .retain(|_, s| now.duration_since(s.started_at) < Duration::from_millis(240));
                self.drag_slide_seq = self.drag_slide_seq.wrapping_add(1);
                let seq = self.drag_slide_seq;

                let (sib_dx, sib_dy, self_dx, self_dy) = match axis {
                    DragAxis::Vertical => {
                        let sib = if moved_forward {
                            sibling_step
                        } else {
                            -sibling_step
                        };
                        let me = if moved_forward { -self_step } else { self_step };
                        (0.0, sib, 0.0, me)
                    }
                    DragAxis::Horizontal { is_rtl } => {
                        let dir = if is_rtl { -1.0 } else { 1.0 };
                        let sib = dir
                            * if moved_forward {
                                sibling_step
                            } else {
                                -sibling_step
                            };
                        let me = dir * if moved_forward { -self_step } else { self_step };
                        (sib, 0.0, me, 0.0)
                    }
                };

                for sib_id in displaced_ids {
                    self.drag_slides.insert(
                        sib_id,
                        DragSlideEntry {
                            initial_offset_x: sib_dx,
                            initial_offset_y: sib_dy,
                            seq,
                            started_at: now,
                        },
                    );
                }
                self.drag_slides.insert(
                    dragged_id,
                    DragSlideEntry {
                        initial_offset_x: self_dx,
                        initial_offset_y: self_dy,
                        seq,
                        started_at: now,
                    },
                );
            }

            self.active_drag_item = Some(dragged.clone());
            self.drag_did_reorder = true;
            self.last_drag_swap_at = Some(now);
            cx.notify();
        }
    }

    pub fn finish_editor_drag(&mut self, cx: &mut Context<Self>) {
        let did_reorder = self.drag_did_reorder;
        self.active_drag_item = None;
        self.drag_did_reorder = false;
        self.active_drag_extent = None;
        self.last_drag_swap_at = None;
        if did_reorder {
            self.interactive_pages_cache.borrow_mut().take();
            self.persist_active_doc(cx);
        }
        cx.notify();
    }

    pub fn toggle_entry_enabled(
        &mut self,
        sec_id: ItemId,
        entry_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == sec_id)
            && let SectionKind::TimelineEntries { entries } = &mut sec.kind
            && let Some(entry) = entries.iter_mut().find(|e| e.id == entry_id)
        {
            entry.enabled = !entry.enabled;
        }
        self.persist_active_doc(cx);
    }

    pub fn toggle_bullet_enabled(
        &mut self,
        sec_id: ItemId,
        entry_id: Option<ItemId>,
        bullet_id: ItemId,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self
            .documents
            .iter_mut()
            .find(|d| Some(d.id) == self.active_doc_id)
            && let Some(sec) = doc.body.sections.iter_mut().find(|s| s.id == sec_id)
        {
            match &mut sec.kind {
                SectionKind::TimelineEntries { entries } => {
                    if let Some(eid) = entry_id
                        && let Some(entry) = entries.iter_mut().find(|e| e.id == eid)
                        && let Some(b) = entry.bullets.iter_mut().find(|b| b.id == bullet_id)
                    {
                        b.enabled = !b.enabled;
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    if let Some(b) = items.iter_mut().find(|b| b.id == bullet_id) {
                        b.enabled = !b.enabled;
                    }
                }
                _ => {}
            }
        }
        self.persist_active_doc(cx);
    }

    pub fn toggle_variation_skill(&mut self, skill_id: &str) {
        if self.variation_skills.contains(skill_id) {
            self.variation_skills.remove(skill_id);
        } else {
            self.variation_skills.insert(skill_id.to_string());
        }
    }

    pub fn toggle_master_collapse(&mut self, root_id: DocumentId) {
        if self.collapsed_masters.contains(&root_id) {
            self.collapsed_masters.remove(&root_id);
        } else {
            self.collapsed_masters.insert(root_id);
        }
    }

    pub fn set_masters_collapsed(&mut self, root_ids: &[DocumentId], collapsed: bool) {
        if collapsed {
            self.collapsed_masters.extend(root_ids.iter().copied());
        } else {
            for id in root_ids {
                self.collapsed_masters.remove(id);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Typst Live Preview Rasterization
    // -----------------------------------------------------------------------

    pub(super) fn clear_rendered_preview(&mut self) {
        self.rendered_images.clear();
        self.rendered_doc_id = None;
        self.rendered_page_layout = None;
        self.rendered_layout_revision = self.rendered_layout_revision.wrapping_add(1);
        self.preview_error = None;
    }

    pub fn rendered_page_count_for(&self, doc_id: DocumentId) -> usize {
        if self.rendered_doc_id != Some(doc_id) {
            return 0;
        }
        self.rendered_page_layout
            .as_ref()
            .map(|layout| layout.page_count)
            .unwrap_or(self.rendered_images.len())
    }

    pub fn trigger_pdf_preview_render(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.active_document().cloned() else {
            self.is_rendering_pdf = false;
            self.clear_rendered_preview();
            return;
        };
        let doc_id = doc.id;
        let pdf_engine = self.services.pdf.clone();
        self.pdf_render_generation = self.pdf_render_generation.wrapping_add(1);
        let generation = self.pdf_render_generation;

        self.is_rendering_pdf = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    pdf_engine.render_preview_with_layout(&doc.pii_header, &doc.body, 10)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.pdf_render_generation != generation {
                    return;
                }
                view.is_rendering_pdf = false;
                match result {
                    Ok(preview) => {
                        view.rendered_images = preview
                            .pages
                            .into_iter()
                            .filter_map(|p| rendered_page_to_image(&p))
                            .collect();
                        view.rendered_doc_id = Some(doc_id);
                        view.rendered_page_layout = preview.layout;
                        view.rendered_layout_revision =
                            view.rendered_layout_revision.wrapping_add(1);
                        view.preview_error = None;
                    }
                    Err(err) => {
                        view.clear_rendered_preview();
                        view.preview_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

}