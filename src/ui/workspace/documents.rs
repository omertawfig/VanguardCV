use super::*;

/// Removes `closing_id` from `open_ids` and returns the adjacent document that
/// should become active next (if any open documents remain).
pub fn next_open_doc_after_close(
    open_ids: &mut Vec<DocumentId>,
    closing_id: DocumentId,
) -> Option<DocumentId> {
    let removed_pos = open_ids.iter().position(|doc_id| *doc_id == closing_id);
    open_ids.retain(|doc_id| *doc_id != closing_id);
    if open_ids.is_empty() {
        None
    } else {
        let idx = removed_pos
            .unwrap_or(open_ids.len())
            .min(open_ids.len() - 1);
        Some(open_ids[idx])
    }
}

impl WorkspaceView {
    // -----------------------------------------------------------------------
    // Persistence & Live Preview Helpers
    // -----------------------------------------------------------------------

    /// Marks the active document dirty, records a discrete undo checkpoint,
    /// schedules a debounced SQLite flush, and schedules a Typst PDF preview refresh.
    pub fn persist_active_doc(&mut self, cx: &mut Context<Self>) {
        self.persist_active_doc_with_history(HistoryCommit::Discrete, cx);
    }

    pub fn persist_active_doc_with_history(
        &mut self,
        commit: HistoryCommit,
        cx: &mut Context<Self>,
    ) {
        if let Some(active_id) = self.active_doc_id
            && let Some(doc) = self.documents.iter().find(|d| d.id == active_id)
        {
            self.doc_history.record_commit(doc, commit);
        }
        self.persist_active_doc_without_history(cx);
    }

    fn persist_active_doc_without_history(&mut self, cx: &mut Context<Self>) {
        let Some(active_id) = self.active_doc_id else {
            return;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            doc.version += 1;
            doc.updated_at = Utc::now();
            self.debounced_saver.schedule(doc.clone());
        }

        self.save_generation = self.save_generation.wrapping_add(1);
        let generation = self.save_generation;
        let saver = self.debounced_saver.clone();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;

            let still_latest = this
                .read_with(cx, |view, _| view.save_generation == generation)
                .unwrap_or(false);
            if !still_latest {
                return;
            }

            let flush_result = cx
                .background_executor()
                .spawn(async move { saver.flush() })
                .await;

            let _ = this.update(cx, |view, cx| {
                if let Err(err) = flush_result {
                    view.notify_error(format!("Failed to save changes: {err}"));
                }
                view.trigger_pdf_preview_render(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn can_undo_active(&self) -> bool {
        self.active_doc_id
            .is_some_and(|id| self.doc_history.can_undo(id))
    }

    pub fn can_redo_active(&self) -> bool {
        self.active_doc_id
            .is_some_and(|id| self.doc_history.can_redo(id))
    }

    pub fn undo_active_doc(&mut self, cx: &mut Context<Self>) -> bool {
        self.apply_history_step(false, cx)
    }

    pub fn redo_active_doc(&mut self, cx: &mut Context<Self>) -> bool {
        self.apply_history_step(true, cx)
    }

    fn apply_history_step(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let Some(active_id) = self.active_doc_id else {
            return false;
        };
        self.active_preview_edit = None;
        let mut restored_rtl = None;
        let applied = if let Some(doc) = self.documents.iter_mut().find(|d| d.id == active_id) {
            let ok = if redo {
                self.doc_history.redo(doc)
            } else {
                self.doc_history.undo(doc)
            };
            if ok {
                restored_rtl = Some(doc.body.language.is_rtl());
            }
            ok
        } else {
            false
        };
        if !applied {
            return false;
        }
        if let Some(is_rtl) = restored_rtl {
            self.sync_editor_input_rtl(is_rtl, cx);
        }
        self.interactive_pages_cache.borrow_mut().take();
        self.prune_orphaned_proposals_for_active();
        self.persist_active_doc_without_history(cx);
        self.trigger_pdf_preview_render(cx);
        cx.notify();
        true
    }

    /// Synchronously flushes any pending debounced edits to SQLite right now.
    pub fn flush_pending_now(&mut self) {
        if let Err(err) = self.debounced_saver.flush() {
            tracing::error!("Failed to flush pending edits to SQLite: {err}");
            self.notify_error(format!("Could not save pending changes: {err}"));
        }
    }

    /// Reloads all documents from SQLite, preserving `active_doc_id` if still present.
    pub fn reload_documents_from_db(&mut self, cx: &mut Context<Self>) {
        self.active_preview_edit = None;
        self.documents = load_all_documents(&self.services);
        let existing_ids: HashSet<DocumentId> = self.documents.iter().map(|d| d.id).collect();
        self.open_doc_ids.retain(|id| existing_ids.contains(id));
        self.open_doc_views.retain(|id, _| existing_ids.contains(id));
        self.doc_history.retain_ids(&existing_ids);
        if let Some(active_id) = self.active_doc_id
            && !existing_ids.contains(&active_id)
        {
            self.active_doc_id = None;
            self.clear_rendered_preview();
        }
        self.refresh_snapshots();
        if self.active_doc_id.is_some() {
            self.trigger_pdf_preview_render(cx);
        }
    }

    pub fn refresh_snapshots(&mut self) {
        let Some(active_id) = self.active_doc_id else {
            self.snapshots.clear();
            return;
        };
        let mut list = self
            .services
            .repository
            .list_snapshots(active_id)
            .unwrap_or_default();
        list.reverse(); // newest first for UI display
        self.snapshots = list;
    }

    // -----------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------

    pub fn active_document(&self) -> Option<&CvDocument> {
        let active_id = self.active_doc_id?;
        self.documents.iter().find(|d| d.id == active_id)
    }

    pub fn find_document(&self, id: DocumentId) -> Option<&CvDocument> {
        self.documents.iter().find(|d| d.id == id)
    }

    /// Currently open CV documents in session tab order (excluding any deleted IDs).
    pub fn open_documents(&self) -> Vec<&CvDocument> {
        self.open_doc_ids
            .iter()
            .filter_map(|id| self.find_document(*id))
            .collect()
    }

    pub fn is_document_open(&self, id: DocumentId) -> bool {
        self.open_doc_ids.contains(&id)
    }

    pub fn mark_document_open(&mut self, id: DocumentId, view: WorkspaceViewPage) {
        if !self.open_doc_ids.contains(&id) {
            self.open_doc_ids.push(id);
        }
        if matches!(
            view,
            WorkspaceViewPage::Editor | WorkspaceViewPage::Preview | WorkspaceViewPage::Privacy
        ) {
            self.open_doc_views.insert(id, view);
        }
        if let Some(doc) = self.documents.iter().find(|d| d.id == id) {
            self.doc_history.ensure_baseline(doc);
        }
    }

    pub fn resolved_view_for_open_doc(&self, id: DocumentId) -> WorkspaceViewPage {
        let saved = self
            .open_doc_views
            .get(&id)
            .copied()
            .unwrap_or_else(|| self.primary_cv_view());
        if saved == WorkspaceViewPage::Editor && !self.preferred_edit_mode.allows_standard_editor()
        {
            WorkspaceViewPage::Preview
        } else {
            saved
        }
    }

    /// Opens `id` in the user's primary CV view, or returns straight to its
    /// remembered page when the document is already open in the current session.
    pub fn open_or_focus_document(&mut self, id: DocumentId, cx: &mut Context<Self>) {
        if self.is_document_open(id) {
            self.switch_to_open_document(id, cx);
        } else {
            let target = self.primary_cv_view();
            self.open_document(id, target, cx);
        }
    }
    pub fn switch_to_open_document(&mut self, id: DocumentId, cx: &mut Context<Self>) {
        if self.find_document(id).is_none() {
            self.open_doc_ids.retain(|doc_id| *doc_id != id);
            self.open_doc_views.remove(&id);
            return;
        }
        let target_view = self.resolved_view_for_open_doc(id);
        if self.active_doc_id == Some(id) {
            self.navigate_to(target_view, cx);
        } else {
            self.open_document(id, target_view, cx);
        }
    }

    /// Closes an open CV document, removing it from the sidebar open list and switching
    /// to an adjacent remaining open document (or CV library when none remain).
    pub fn close_open_document(&mut self, id: DocumentId, cx: &mut Context<Self>) {
        let closing_active = self.active_doc_id == Some(id);
        if closing_active {
            self.commit_preview_inline_edit(cx);
            self.flush_pending_now();
        }

        let next_open_id = next_open_doc_after_close(&mut self.open_doc_ids, id);
        self.open_doc_views.remove(&id);
        self.doc_history.remove(id);

        if !closing_active {
            return;
        }

        self.editing_proposal_id = None;

        let on_cv_view = matches!(
            self.current_view,
            WorkspaceViewPage::Editor | WorkspaceViewPage::Preview | WorkspaceViewPage::Privacy
        );

        if let Some(next_id) = next_open_id {
            self.active_doc_id = Some(next_id);
            self.sync_editor_input_rtl(self.active_doc_is_rtl(), cx);
            self.refresh_snapshots();
            if on_cv_view {
                let target_view = self.resolved_view_for_open_doc(next_id);
                if self.preferred_edit_mode != PreferredEditMode::Both {
                    self.preview_mode = self.preferred_edit_mode.default_preview_mode();
                }
                self.current_view = target_view;
            }
            self.trigger_pdf_preview_render(cx);
        } else {
            self.active_doc_id = None;
            self.clear_rendered_preview();
            self.snapshots.clear();
            if on_cv_view {
                self.current_view = WorkspaceViewPage::Library;
            }
        }
    }

    pub fn close_active_document(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.active_doc_id {
            self.close_open_document(id, cx);
        }
    }

    pub fn active_proposals_slice(&self) -> &[UiProposal] {
        self.active_doc_id
            .and_then(|id| self.proposals.get(&id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn active_ats_score(&self) -> Option<&AtsScore> {
        self.active_doc_id.and_then(|id| self.ats_scores.get(&id))
    }

    pub fn active_ai_summary(&self) -> Option<&str> {
        self.active_doc_id
            .and_then(|id| self.ai_summaries.get(&id))
            .map(String::as_str)
    }

    pub fn dismiss_active_ai_summary(&mut self) {
        if let Some(id) = self.active_doc_id {
            self.ai_summaries.remove(&id);
        }
    }

    /// Scrolls the Settings available-models list vertically, returning `true`
    /// when the scroll offset actually moved (so nested scroll handlers know
    /// whether to stop propagation to the outer Settings page).
    pub fn scroll_models_list_by(&mut self, dy: Pixels, cx: &mut Context<Self>) -> bool {
        let cur = self.models_list_scroll.offset();
        let max_y = self.models_list_scroll.max_offset().height;
        if max_y <= px(0.5) {
            return false;
        }
        let next_y = (cur.y + dy).clamp(-max_y, px(0.0));
        if (next_y - cur.y).abs() > px(0.1) {
            self.models_list_scroll.set_offset(point(cur.x, next_y));
            cx.notify();
            true
        } else {
            false
        }
    }

    pub fn reset_models_list_scroll(&self) {
        self.models_list_scroll.set_offset(point(px(0.0), px(0.0)));
    }

    pub fn find_proposal_for_item(&self, item_id: ItemId) -> Option<&UiProposal> {
        let active_id = self.active_doc_id?;
        self.proposals
            .get(&active_id)?
            .iter()
            .find(|p| p.target_item_id == item_id)
    }

    pub fn active_skills(&self) -> Vec<SkillManifest> {
        self.services.skills.list()
    }

    pub fn enabled_skills_count(&self) -> usize {
        self.services.skills.enabled_count()
    }

    pub fn is_user_owned_skill(&self, skill: &SkillManifest) -> bool {
        let Some(src) = skill.source_path.as_ref() else {
            return false;
        };
        let user_dir = self.services.skills.skills_dir();
        let canon_user = user_dir.canonicalize().unwrap_or(user_dir);
        let canon_src = src.canonicalize().unwrap_or_else(|_| src.clone());
        canon_src.starts_with(&canon_user)
    }

    pub fn is_ai_configured(&self) -> bool {
        self.services.ai.is_configured()
    }

    pub fn active_model_id(&self) -> &str {
        match self.active_provider {
            AiProviderKind::ChatGpt => self.selected_model.as_str(),
            AiProviderKind::GeminiApi => self.selected_gemini_model.as_str(),
        }
    }

    pub fn active_provider_name(&self) -> &'static str {
        self.active_provider.display_name()
    }

    pub fn is_sidebar_visible(&self) -> bool {
        self.sidebar_user_toggle
            .unwrap_or(self.viewport_width >= 860.0)
    }

    pub fn expanded_sidebar_width(&self) -> f32 {
        if self.viewport_width < 1020.0 {
            204.0
        } else {
            228.0
        }
    }

    pub fn sidebar_width(&self) -> f32 {
        if self.is_sidebar_visible() {
            self.expanded_sidebar_width()
        } else {
            56.0
        }
    }

    pub fn toggle_sidebar(&mut self) {
        let currently_visible = self.is_sidebar_visible();
        self.sidebar_user_toggle = Some(!currently_visible);
        self.sidebar_anim_gen = self.sidebar_anim_gen.wrapping_add(1).max(1);
    }

    pub fn is_compact(&self) -> bool {
        self.viewport_width < 920.0
    }

    pub fn is_narrow(&self) -> bool {
        self.viewport_width < 700.0
    }

    pub fn content_width(&self) -> f32 {
        (self.viewport_width - self.sidebar_width()).max(320.0)
    }

    pub fn page_padding_x(&self) -> Pixels {
        if self.viewport_width < 680.0 {
            px(14.0)
        } else if self.viewport_width < 960.0 {
            px(24.0)
        } else {
            px(40.0)
        }
    }

    pub fn can_show_split_preview(&self) -> bool {
        self.content_width() >= 900.0
    }

    pub fn is_split_preview_active(&self) -> bool {
        self.current_view == WorkspaceViewPage::Editor
            && self.active_document().is_some()
            && self.split_preview_open
            && self.can_show_split_preview()
    }

    pub fn split_preview_pane_width(&self) -> f32 {
        compute_split_preview_pane_width(self.content_width())
    }

    pub fn editor_pane_width(&self) -> f32 {
        if self.is_split_preview_active() {
            (self.content_width() - self.split_preview_pane_width()).max(360.0)
        } else {
            self.content_width()
        }
    }

    pub fn editor_padding_x(&self) -> Pixels {
        if self.is_split_preview_active() {
            let w = self.editor_pane_width();
            if w < 560.0 {
                px(16.0)
            } else if w < 740.0 {
                px(22.0)
            } else {
                px(32.0)
            }
        } else {
            self.page_padding_x()
        }
    }

    pub fn toggle_split_preview(&mut self, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        if self.can_show_split_preview() {
            self.split_preview_open = !self.split_preview_open;
            if self.split_preview_open {
                self.flush_pending_now();
                self.trigger_pdf_preview_render(cx);
            }
        } else {
            self.navigate_to(WorkspaceViewPage::Preview, cx);
        }
    }

    pub fn preview_scroll_handle(&self, is_split: bool) -> &ScrollHandle {
        if is_split {
            &self.split_preview_scroll
        } else {
            &self.full_preview_scroll
        }
    }

    pub fn begin_preview_pan(&mut self, is_split: bool, mouse_pos: Point<Pixels>) {
        let start_offset = self.preview_scroll_handle(is_split).offset();
        self.preview_pan_state = Some(PreviewPanState {
            is_split,
            start_mouse: mouse_pos,
            start_offset,
        });
    }

    pub fn update_preview_pan(&mut self, mouse_pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pan) = self.preview_pan_state else {
            return;
        };
        let handle = self.preview_scroll_handle(pan.is_split);
        let max = handle.max_offset();
        let dx = mouse_pos.x - pan.start_mouse.x;
        let dy = mouse_pos.y - pan.start_mouse.y;
        let next_x = (pan.start_offset.x + dx).clamp(-max.width, px(0.0));
        let next_y = (pan.start_offset.y + dy).clamp(-max.height, px(0.0));
        handle.set_offset(point(next_x, next_y));
        cx.notify();
    }

    pub fn end_preview_pan(&mut self) {
        self.preview_pan_state = None;
    }

    pub fn scroll_preview_by(
        &mut self,
        is_split: bool,
        dx: Pixels,
        dy: Pixels,
        cx: &mut Context<Self>,
    ) {
        let handle = self.preview_scroll_handle(is_split);
        let cur = handle.offset();
        let max = handle.max_offset();
        let next_x = (cur.x + dx).clamp(-max.width, px(0.0));
        let next_y = (cur.y + dy).clamp(-max.height, px(0.0));
        if next_x != cur.x || next_y != cur.y {
            handle.set_offset(point(next_x, next_y));
            cx.notify();
        }
    }

    pub fn clamp_preview_scroll(&self, is_split: bool) {
        let handle = self.preview_scroll_handle(is_split);
        let cur = handle.offset();
        let max = handle.max_offset();
        let clamped_x = cur.x.clamp(-max.width, px(0.0));
        let clamped_y = cur.y.clamp(-max.height, px(0.0));
        handle.set_offset(point(clamped_x, clamped_y));
    }

    // -----------------------------------------------------------------------
    // Notifications & Navigation
    // -----------------------------------------------------------------------

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.notice = Some(msg.into());
        self.notice_is_error = false;
        self.notice_generation = self.notice_generation.wrapping_add(1);
    }

    pub fn notify_error(&mut self, msg: impl Into<String>) {
        self.notice = Some(msg.into());
        self.notice_is_error = true;
        self.notice_generation = self.notice_generation.wrapping_add(1);
    }

    pub fn clear_notice(&mut self) {
        self.notice = None;
        self.notice_is_error = false;
        self.notice_generation = self.notice_generation.wrapping_add(1);
    }

    pub fn primary_cv_view(&self) -> WorkspaceViewPage {
        self.preferred_edit_mode.primary_cv_view()
    }

    pub fn navigate_to(&mut self, page: WorkspaceViewPage, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        if page == WorkspaceViewPage::Jobs
            && self.current_view == WorkspaceViewPage::Jobs
            && self.selected_job.is_some()
        {
            self.selected_job = None;
        }
        let target_page = if page == WorkspaceViewPage::Editor
            && !self.preferred_edit_mode.allows_standard_editor()
        {
            WorkspaceViewPage::Preview
        } else {
            page
        };
        if target_page == WorkspaceViewPage::Preview {
            if !self.preferred_edit_mode.allows_on_page_editing() {
                self.preview_mode = PreviewMode::PdfPrint;
            } else if self.preferred_edit_mode == PreferredEditMode::PdfEditorOnly
                && self.current_view != WorkspaceViewPage::Preview
            {
                self.preview_mode = PreviewMode::Interactive;
            }
            self.flush_pending_now();
            self.trigger_pdf_preview_render(cx);
        } else if target_page == WorkspaceViewPage::Editor && self.split_preview_open {
            if !self.preferred_edit_mode.allows_on_page_editing() {
                self.preview_mode = PreviewMode::PdfPrint;
            }
            if self.current_view == WorkspaceViewPage::Privacy {
                self.flush_pending_now();
                self.trigger_pdf_preview_render(cx);
            } else if self.rendered_images.is_empty() || self.rendered_doc_id != self.active_doc_id
            {
                self.trigger_pdf_preview_render(cx);
            }
        } else if target_page == WorkspaceViewPage::Settings {
            self.refresh_snapshots();
            if self.available_models.is_empty() && !self.models_loading && self.is_ai_configured() {
                self.fetch_available_models(false, cx);
            }
        } else if target_page == WorkspaceViewPage::Jobs {
            self.sync_job_source_and_cached_profiles(cx);
        }
        self.job_country_dropdown_open = false;
        self.current_view = target_page;
        if let Some(active_id) = self.active_doc_id
            && matches!(
                target_page,
                WorkspaceViewPage::Editor | WorkspaceViewPage::Preview | WorkspaceViewPage::Privacy
            )
        {
            self.mark_document_open(active_id, target_page);
        }
    }

    pub fn open_document(
        &mut self,
        id: DocumentId,
        page: WorkspaceViewPage,
        cx: &mut Context<Self>,
    ) {
        self.commit_preview_inline_edit(cx);
        self.flush_pending_now();
        self.active_doc_id = Some(id);
        self.sync_editor_input_rtl(self.active_doc_is_rtl(), cx);
        let target_page = if page == WorkspaceViewPage::Editor
            && !self.preferred_edit_mode.allows_standard_editor()
        {
            WorkspaceViewPage::Preview
        } else {
            page
        };
        if self.preferred_edit_mode != PreferredEditMode::Both {
            self.preview_mode = self.preferred_edit_mode.default_preview_mode();
        }
        self.current_view = target_page;
        self.mark_document_open(id, target_page);
        self.refresh_snapshots();
        self.trigger_pdf_preview_render(cx);
    }

    pub fn select_document(&mut self, id: DocumentId, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        self.flush_pending_now();
        self.active_doc_id = Some(id);
        if let Some(doc) = self.documents.iter().find(|d| d.id == id) {
            self.doc_history.ensure_baseline(doc);
        }
        self.sync_editor_input_rtl(self.active_doc_is_rtl(), cx);
        self.editing_proposal_id = None;
        self.refresh_snapshots();
        self.trigger_pdf_preview_render(cx);
    }

    pub(super) fn save_ui_preferences(&self) {
        let serialized = serialize_ui_preferences(self.theme.mode, self.preferred_edit_mode);
        let _ = self
            .services
            .repository
            .save_setting(settings_keys::UI_PREFERENCES, &serialized);
    }

    pub fn set_preferred_edit_mode(&mut self, mode: PreferredEditMode, cx: &mut Context<Self>) {
        if self.preferred_edit_mode == mode {
            return;
        }
        self.commit_preview_inline_edit(cx);
        self.preferred_edit_mode = mode;
        self.save_ui_preferences();

        match mode {
            PreferredEditMode::Both => {
                self.notify("Edit mode set to Both editors (default).");
            }
            PreferredEditMode::StandardEditorOnly => {
                self.preview_mode = PreviewMode::PdfPrint;
                self.clamp_preview_scroll(true);
                self.clamp_preview_scroll(false);
                if self.active_doc_id.is_some() {
                    self.flush_pending_now();
                    self.trigger_pdf_preview_render(cx);
                }
                self.notify(
                    "Edit mode set to Standard editor only — preview panels are now read-only PDF.",
                );
            }
            PreferredEditMode::PdfEditorOnly => {
                self.preview_mode = PreviewMode::Interactive;
                if self.current_view == WorkspaceViewPage::Editor {
                    self.current_view = WorkspaceViewPage::Preview;
                    if let Some(active_id) = self.active_doc_id {
                        self.open_doc_views
                            .insert(active_id, WorkspaceViewPage::Preview);
                    }
                }
                self.notify(
                    "Edit mode set to PDF editor only — CVs now open directly in the full-page PDF editor.",
                );
            }
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme = match mode {
            ThemeMode::Dark => Theme::dark(),
            ThemeMode::Light => Theme::light(),
        };
        theme::set_active_theme_mode(mode);
        self.save_ui_preferences();
    }

    pub fn toggle_theme(&mut self) {
        let next = match self.theme.mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.set_theme_mode(next);
    }

    pub fn close_dialog(&mut self) {
        if matches!(self.active_dialog, Some(Dialog::ImportCv)) {
            self.import_draft = None;
        }
        if matches!(self.active_dialog, Some(Dialog::NewMaster)) {
            self.reset_master_craft_state();
        }
        if matches!(self.active_dialog, Some(Dialog::TranslateCv { .. })) {
            self.reset_translate_state();
        }
        self.active_dialog = None;
    }

    pub fn reset_master_craft_state(&mut self) {
        self.master_craft_generation = self.master_craft_generation.wrapping_add(1);
        self.master_craft_loading = false;
        self.master_craft_error = None;
        self.master_prompt_attachments.clear();
        self.master_prompt_has_text = false;
    }

    pub fn reset_translate_state(&mut self) {
        self.translate_generation = self.translate_generation.wrapping_add(1);
        self.translate_loading = false;
        self.translate_error = None;
    }

    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.library_query.clear();
        self.search_input.update(cx, |input, cx| {
            input.set_value("");
            cx.notify();
        });
    }

    // -----------------------------------------------------------------------
    // Library & Master / Variation Creation
    // -----------------------------------------------------------------------

    pub fn set_master_craft_inputs_read_only(&self, read_only: bool, cx: &mut Context<Self>) {
        self.master_title_input.update(cx, |input, cx| {
            input.set_read_only(read_only, cx);
            cx.notify();
        });
        self.master_prompt_input.update(cx, |input, cx| {
            input.set_read_only(read_only, cx);
            cx.notify();
        });
    }

    pub fn open_onboarding(&mut self) {
        self.active_dialog = None;
        self.onboarding_step = OnboardingStep::EditMode;
        self.onboarding_active = true;
    }

    pub fn set_onboarding_step(&mut self, step: OnboardingStep) {
        self.onboarding_step = step;
    }

    pub fn complete_onboarding(&mut self) {
        self.onboarding_active = false;
        let _ = self
            .services
            .repository
            .save_setting(settings_keys::ONBOARDING_COMPLETED, "true");
    }

    pub fn finish_onboarding_with_template(&mut self, cx: &mut Context<Self>) {
        self.complete_onboarding();
        self.current_view = WorkspaceViewPage::Library;
        self.open_new_master_dialog(cx);
    }

    pub fn finish_onboarding_with_craft_ai(&mut self, cx: &mut Context<Self>) {
        self.complete_onboarding();
        self.current_view = WorkspaceViewPage::Library;
        self.open_new_master_dialog(cx);
        self.set_new_master_mode(NewMasterMode::AiPrompt, cx);
    }

    pub fn finish_onboarding_with_import(&mut self, cx: &mut Context<Self>) {
        self.complete_onboarding();
        self.current_view = WorkspaceViewPage::Library;
        self.open_import_cv_picker(cx);
    }

    pub fn open_new_master_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        self.new_master_mode = NewMasterMode::Template;
        self.new_master_language = CvLanguage::English;
        self.reset_master_craft_state();
        self.master_title_input.update(cx, |input, cx| {
            input.set_read_only(false, cx);
            input.set_rtl(false);
            input.set_placeholder(placeholders::master_title(false));
            input.set_value("");
            cx.notify();
        });
        self.master_prompt_input.update(cx, |input, cx| {
            input.set_read_only(false, cx);
            input.set_rtl(false);
            input.set_placeholder(placeholders::master_craft_prompt(false));
            input.set_value("");
            cx.notify();
        });
        self.active_dialog = Some(Dialog::NewMaster);
    }

    pub fn set_new_master_mode(&mut self, mode: NewMasterMode, cx: &mut Context<Self>) {
        if self.master_craft_loading || self.new_master_mode == mode {
            return;
        }
        self.new_master_mode = mode;
        self.master_craft_error = None;
        let is_rtl = self.new_master_language.is_rtl();
        let placeholder = match mode {
            NewMasterMode::Template => placeholders::master_title(is_rtl),
            NewMasterMode::AiPrompt => placeholders::master_title_optional(is_rtl),
        };
        self.master_title_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder);
            cx.notify();
        });
        if mode == NewMasterMode::AiPrompt
            && self.available_models.is_empty()
            && !self.models_loading
            && self.is_ai_configured()
        {
            self.fetch_available_models(false, cx);
        }
    }

    pub fn set_new_master_language(&mut self, language: CvLanguage, cx: &mut Context<Self>) {
        if self.master_craft_loading {
            return;
        }
        self.new_master_language = language;
        let is_rtl = language.is_rtl();
        let title_placeholder = match self.new_master_mode {
            NewMasterMode::Template => placeholders::master_title(is_rtl),
            NewMasterMode::AiPrompt => placeholders::master_title_optional(is_rtl),
        };
        self.master_title_input.update(cx, |input, cx| {
            input.set_rtl(is_rtl);
            input.set_placeholder(title_placeholder);
            cx.notify();
        });
        self.master_prompt_input.update(cx, |input, cx| {
            input.set_rtl(is_rtl);
            input.set_placeholder(placeholders::master_craft_prompt(is_rtl));
            cx.notify();
        });
    }

    pub fn attach_master_prompt_images(&mut self, cx: &mut Context<Self>) {
        use crate::ai::cv_builder::{
            MAX_CRAFT_IMAGES, MAX_TOTAL_IMAGE_BYTES, format_attachment_size, load_image_attachment,
        };
        use crate::platform::{FileDialogFilter, OpenFileRequest};

        if self.master_craft_loading {
            return;
        }
        if self.master_prompt_attachments.len() >= MAX_CRAFT_IMAGES {
            self.master_craft_error = Some(format!(
                "Maximum of {MAX_CRAFT_IMAGES} photos attached. Remove an image before adding more."
            ));
            return;
        }

        let dialog_gen = self.master_craft_generation;
        let rx = Self::prompt_open_multiple_files(
            OpenFileRequest {
                title: "Attach photos (certificates, diplomas, or screenshots)".to_string(),
                initial_dir: Some(Self::initial_save_dir()),
                filters: vec![
                    FileDialogFilter {
                        label: "Images (*.png, *.jpg, *.jpeg, *.webp)",
                        extensions: &["png", "jpg", "jpeg", "webp"],
                    },
                    FileDialogFilter {
                        label: "PNG Images (*.png)",
                        extensions: &["png"],
                    },
                    FileDialogFilter {
                        label: "JPEG Images (*.jpg, *.jpeg)",
                        extensions: &["jpg", "jpeg"],
                    },
                    FileDialogFilter {
                        label: "WebP Images (*.webp)",
                        extensions: &["webp"],
                    },
                ],
            },
            cx,
        );

        cx.spawn(async move |this, cx| {
            let paths = match rx.await {
                Ok(Ok(paths)) if !paths.is_empty() => paths,
                Ok(Ok(_)) | Err(_) => return,
                Ok(Err(err)) => {
                    let _ = this.update(cx, |view, cx| {
                        if view.master_craft_generation == dialog_gen {
                            view.master_craft_error =
                                Some(format!("Could not open file picker: {err}"));
                            cx.notify();
                        }
                    });
                    return;
                }
            };

            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let mut ok_items = Vec::new();
                    let mut errors = Vec::new();
                    for path in paths {
                        match load_image_attachment(&path) {
                            Ok(att) => ok_items.push(att),
                            Err(err) => errors.push(err.to_string()),
                        }
                    }
                    (ok_items, errors)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.master_craft_generation != dialog_gen
                    || !matches!(view.active_dialog, Some(Dialog::NewMaster))
                {
                    return;
                }
                let (ok_items, mut errors) = loaded;
                let mut total_bytes: usize = view
                    .master_prompt_attachments
                    .iter()
                    .map(|item| item.attachment.size_bytes)
                    .sum();

                for att in ok_items {
                    if view.master_prompt_attachments.len() >= MAX_CRAFT_IMAGES {
                        errors.push(format!(
                            "Skipped \"{}\": limit of {MAX_CRAFT_IMAGES} attached photos reached.",
                            att.file_name
                        ));
                        continue;
                    }
                    if total_bytes.saturating_add(att.size_bytes) > MAX_TOTAL_IMAGE_BYTES {
                        errors.push(format!(
                            "Skipped \"{}\": exceeds the {} combined image size limit.",
                            att.file_name,
                            format_attachment_size(MAX_TOTAL_IMAGE_BYTES)
                        ));
                        continue;
                    }
                    total_bytes += att.size_bytes;
                    view.master_prompt_attachments.push(CraftPhotoAttachment {
                        id: Uuid::new_v4(),
                        attachment: att,
                    });
                }

                if errors.is_empty() {
                    view.master_craft_error = None;
                } else {
                    view.master_craft_error = Some(errors.join(" "));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_master_prompt_attachment(&mut self, id: Uuid) {
        if self.master_craft_loading {
            return;
        }
        self.master_prompt_attachments.retain(|item| item.id != id);
        self.master_craft_error = None;
    }

    pub fn clear_master_prompt_attachments(&mut self) {
        if self.master_craft_loading {
            return;
        }
        self.master_prompt_attachments.clear();
        self.master_craft_error = None;
    }

    pub fn craft_master_from_prompt(&mut self, cx: &mut Context<Self>) {
        if self.master_craft_loading {
            return;
        }
        if !self.is_ai_configured() {
            self.master_craft_error = Some(
                "No AI provider is connected. Sign in with ChatGPT or add a Google Gemini API key in Settings."
                    .to_string(),
            );
            return;
        }

        let raw_notes = self.master_prompt_input.read(cx).text().to_string();
        let title_input = self.master_title_input.read(cx).text().trim().to_string();
        let images: Vec<PromptImageAttachment> = self
            .master_prompt_attachments
            .iter()
            .map(|item| item.attachment.clone())
            .collect();

        if raw_notes.trim().is_empty() && images.is_empty() {
            self.master_craft_error = Some(
                "Paste notes or WhatsApp messages, or attach at least one photo before crafting."
                    .to_string(),
            );
            return;
        }

        self.commit_preview_inline_edit(cx);
        self.master_craft_loading = true;
        self.set_master_craft_inputs_read_only(true, cx);
        self.master_craft_error = None;
        self.master_craft_generation = self.master_craft_generation.wrapping_add(1);
        let generation = self.master_craft_generation;
        let language = self.new_master_language;
        let ai = self.services.ai.clone();
        let privacy = self.services.privacy.clone();
        let title_hint = if title_input.is_empty() {
            None
        } else {
            Some(title_input.clone())
        };

        let (tx, rx) = tokio::sync::oneshot::channel();
        crate::runtime::handle().spawn(async move {
            let outcome = crate::ai::cv_builder::craft_cv_from_prompt(
                ai.as_ref(),
                privacy.as_ref(),
                language,
                title_hint.as_deref(),
                &raw_notes,
                images,
            )
            .await;
            let _ = tx.send(outcome);
        });

        cx.spawn(async move |this, cx| {
            let Ok(outcome) = rx.await else {
                let _ = this.update(cx, |view, cx| {
                    if view.master_craft_generation == generation {
                        view.master_craft_loading = false;
                        view.set_master_craft_inputs_read_only(false, cx);
                        view.master_craft_error = Some(
                            "CV crafting task stopped unexpectedly. Please try again.".to_string(),
                        );
                        cx.notify();
                    }
                });
                return;
            };

            let _ = this.update(cx, |view, cx| {
                if view.master_craft_generation != generation
                    || !matches!(view.active_dialog, Some(Dialog::NewMaster))
                {
                    return;
                }
                view.master_craft_loading = false;
                view.set_master_craft_inputs_read_only(false, cx);

                match outcome {
                    Ok(crafted) => {
                        let final_title = if !title_input.is_empty() {
                            title_input
                        } else if let Some(suggested) = crafted.suggested_title {
                            suggested
                        } else {
                            match language {
                                CvLanguage::English => "Crafted Master CV".to_string(),
                                CvLanguage::Arabic => "سيرة ذاتية رئيسية".to_string(),
                            }
                        };

                        let mut pii = PiiContactHeader::starter_for_language(language);
                        if let Some(existing) =
                            view.active_document().or_else(|| view.documents.first())
                        {
                            pii.contact_field_order = existing.pii_header.ordered_contact_fields();
                        }
                        if let Some(headline) = crafted.suggested_headline
                            && view
                                .services
                                .privacy
                                .scan(&headline, &PiiContactHeader::default())
                                .is_empty()
                        {
                            pii.headline_job_title = Some(headline);
                        }

                        let section_count = crafted.body.sections.len();
                        let redactions = crafted.text_redactions;
                        match view
                            .services
                            .repository
                            .create_root(&final_title, pii, crafted.body)
                        {
                            Ok(doc) => {
                                let doc_id = doc.id;
                                for sec in &doc.body.sections {
                                    view.expanded_sections.insert(sec.id, true);
                                    if let SectionKind::TimelineEntries { entries } = &sec.kind {
                                        for entry in entries {
                                            view.expanded_entries.insert(entry.id, true);
                                        }
                                    }
                                }
                                view.documents.push(doc);
                                view.active_doc_id = Some(doc_id);
                                view.preview_mode = view.preferred_edit_mode.default_preview_mode();
                                view.split_preview_open = true;
                                view.sync_editor_input_rtl(language.is_rtl(), cx);
                                let target_view = view.primary_cv_view();
                                view.current_view = target_view;
                                view.mark_document_open(doc_id, target_view);
                                view.reset_master_craft_state();
                                view.active_dialog = None;
                                view.refresh_snapshots();
                                view.trigger_pdf_preview_render(cx);

                                let pii_note = if redactions > 0 {
                                    format!(" ({redactions} stray PII item(s) scrubbed from notes)")
                                } else {
                                    String::new()
                                };
                                view.notify(format!(
                                    "Master CV \"{final_title}\" crafted with {section_count} section{}{pii_note}. Add your contact details in Personal info.",
                                    if section_count == 1 { "" } else { "s" }
                                ));
                            }
                            Err(err) => {
                                view.master_craft_error =
                                    Some(format!("Could not save crafted Master CV: {err}"));
                            }
                        }
                    }
                    Err(err) => {
                        view.master_craft_error = Some(format!("{err:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn create_master_from_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_preview_inline_edit(cx);
        let language = self.new_master_language;
        let title = self.master_title_input.read(cx).text().trim().to_string();
        let final_title = if title.is_empty() {
            match language {
                CvLanguage::English => "Untitled Master CV".to_string(),
                CvLanguage::Arabic => "سيرة ذاتية رئيسية".to_string(),
            }
        } else {
            title
        };

        let mut pii = PiiContactHeader::starter_for_language(language);
        if let Some(existing) = self.active_document().or_else(|| self.documents.first()) {
            pii.contact_field_order = existing.pii_header.ordered_contact_fields();
        }
        let body = SanitizedCvBody::starter_for_language(language);

        match self
            .services
            .repository
            .create_root(&final_title, pii, body)
        {
            Ok(doc) => {
                let doc_id = doc.id;
                for sec in &doc.body.sections {
                    self.expanded_sections.insert(sec.id, true);
                    if let SectionKind::TimelineEntries { entries } = &sec.kind {
                        for entry in entries {
                            self.expanded_entries.insert(entry.id, true);
                        }
                    }
                }
                self.documents.push(doc);
                self.active_doc_id = Some(doc_id);
                self.preview_mode = self.preferred_edit_mode.default_preview_mode();
                self.split_preview_open = true;
                self.sync_editor_input_rtl(language.is_rtl(), cx);
                let target_view = self.primary_cv_view();
                self.current_view = target_view;
                self.mark_document_open(doc_id, target_view);
                self.active_dialog = None;
                self.refresh_snapshots();
                self.trigger_pdf_preview_render(cx);
                let msg = if self.preferred_edit_mode.allows_on_page_editing() {
                    format!(
                        "Master CV \"{final_title}\" created — click any text on the page to edit."
                    )
                } else {
                    format!("Master CV \"{final_title}\" created.")
                };
                self.notify(msg);
            }
            Err(err) => {
                self.notify_error(format!("Failed to create Master CV: {err}"));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Full-CV AI Translation (English <-> Arabic -> Variation or New Master)
    // -----------------------------------------------------------------------

    pub fn set_translate_inputs_read_only(&self, read_only: bool, cx: &mut Context<Self>) {
        self.translate_title_input.update(cx, |input, cx| {
            input.set_read_only(read_only, cx);
            cx.notify();
        });
        self.translate_notes_input.update(cx, |input, cx| {
            input.set_read_only(read_only, cx);
            cx.notify();
        });
    }

    pub fn open_translate_cv_dialog(&mut self, cx: &mut Context<Self>) {
        use crate::ai::cv_translator::default_translated_title;

        self.commit_preview_inline_edit(cx);
        let Some((source_doc_id, source_title, source_lang)) = self
            .active_document()
            .map(|d| (d.id, d.title.clone(), d.body.language))
        else {
            self.notify_error("Open a CV first to translate it.");
            return;
        };

        let target_lang = match source_lang {
            CvLanguage::English => CvLanguage::Arabic,
            CvLanguage::Arabic => CvLanguage::English,
        };
        let is_rtl = target_lang.is_rtl();
        let suggested_title = default_translated_title(&source_title, target_lang);

        self.reset_translate_state();
        self.translate_target_language = target_lang;
        self.translate_destination = TranslateDestination::Variation;
        self.translate_title_input.update(cx, |input, cx| {
            input.set_read_only(false, cx);
            input.set_rtl(is_rtl);
            input.set_placeholder(placeholders::translate_title(is_rtl));
            input.set_value(suggested_title);
            cx.notify();
        });
        self.translate_notes_input.update(cx, |input, cx| {
            input.set_read_only(false, cx);
            input.set_rtl(is_rtl);
            input.set_placeholder(placeholders::translate_notes(is_rtl));
            input.set_value("");
            cx.notify();
        });
        if self.available_models.is_empty() && !self.models_loading && self.is_ai_configured() {
            self.fetch_available_models(false, cx);
        }
        self.active_dialog = Some(Dialog::TranslateCv { source_doc_id });
    }

    pub fn set_translate_target_language(&mut self, language: CvLanguage, cx: &mut Context<Self>) {
        use crate::ai::cv_translator::default_translated_title;

        if self.translate_loading || self.translate_target_language == language {
            return;
        }
        let prev_lang = self.translate_target_language;
        self.translate_target_language = language;
        self.translate_error = None;

        let is_rtl = language.is_rtl();
        let source_title = match self.active_dialog {
            Some(Dialog::TranslateCv { source_doc_id }) => self
                .find_document(source_doc_id)
                .map(|d| d.title.clone()),
            _ => None,
        };
        let current_title = self.translate_title_input.read(cx).text().trim().to_string();
        let should_refresh_default = source_title.as_deref().is_some_and(|src| {
            current_title.is_empty() || current_title == default_translated_title(src, prev_lang)
        });

        self.translate_title_input.update(cx, |input, cx| {
            input.set_rtl(is_rtl);
            input.set_placeholder(placeholders::translate_title(is_rtl));
            if should_refresh_default
                && let Some(src) = source_title.as_deref()
            {
                input.set_value(default_translated_title(src, language));
            }
            cx.notify();
        });
        self.translate_notes_input.update(cx, |input, cx| {
            input.set_rtl(is_rtl);
            input.set_placeholder(placeholders::translate_notes(is_rtl));
            cx.notify();
        });
    }

    pub fn set_translate_destination(&mut self, dest: TranslateDestination) {
        if self.translate_loading {
            return;
        }
        self.translate_destination = dest;
        self.translate_error = None;
    }

    pub fn submit_translate_cv_dialog(&mut self, cx: &mut Context<Self>) {
        use crate::ai::cv_translator::{
            apply_translated_body_to_branched_child, default_translated_title, rekey_body_fresh,
            translate_cv_with_ai,
        };

        if self.translate_loading {
            return;
        }
        let Some(Dialog::TranslateCv { source_doc_id }) = self.active_dialog else {
            return;
        };
        if !self.is_ai_configured() {
            self.translate_error = Some(
                "No AI provider is connected. Sign in with ChatGPT or add a Google Gemini API key in Settings."
                    .to_string(),
            );
            return;
        }
        let Some(source_doc) = self.find_document(source_doc_id).cloned() else {
            self.translate_error = Some("Source CV is no longer available.".to_string());
            return;
        };
        if source_doc.body.sections.is_empty() {
            self.translate_error = Some("Add at least one section before translating this CV.".to_string());
            return;
        }

        self.commit_preview_inline_edit(cx);
        self.flush_pending_now();

        let title_input = self.translate_title_input.read(cx).text().trim().to_string();
        let extra_notes = self.translate_notes_input.read(cx).text().trim().to_string();
        let target_language = self.translate_target_language;
        let destination = self.translate_destination;

        self.translate_loading = true;
        self.set_translate_inputs_read_only(true, cx);
        self.translate_error = None;
        self.translate_generation = self.translate_generation.wrapping_add(1);
        let generation = self.translate_generation;

        let ai = self.services.ai.clone();
        let privacy = self.services.privacy.clone();
        let source_for_task = source_doc.clone();
        let notes_opt = (!extra_notes.is_empty()).then_some(extra_notes);

        let (tx, rx) = tokio::sync::oneshot::channel();
        crate::runtime::handle().spawn(async move {
            let outcome = translate_cv_with_ai(
                ai.as_ref(),
                privacy.as_ref(),
                &source_for_task,
                target_language,
                notes_opt.as_deref(),
            )
            .await;
            let _ = tx.send(outcome);
        });

        cx.spawn(async move |this, cx| {
            let Ok(outcome) = rx.await else {
                let _ = this.update(cx, |view, cx| {
                    if view.translate_generation == generation {
                        view.translate_loading = false;
                        view.set_translate_inputs_read_only(false, cx);
                        view.translate_error = Some(
                            "CV translation task stopped unexpectedly. Please try again."
                                .to_string(),
                        );
                        cx.notify();
                    }
                });
                return;
            };

            let _ = this.update(cx, |view, cx| {
                if view.translate_generation != generation
                    || !matches!(view.active_dialog, Some(Dialog::TranslateCv { .. }))
                {
                    return;
                }
                view.translate_loading = false;
                view.set_translate_inputs_read_only(false, cx);

                match outcome {
                    Ok(translated) => {
                        let final_title = if !title_input.is_empty() {
                            title_input
                        } else if let Some(ai_title) = translated.translated_title {
                            ai_title
                        } else {
                            default_translated_title(&source_doc.title, target_language)
                        };

                        let mut local_pii = source_doc.pii_header.clone();
                        if let Some(headline) = translated.translated_headline {
                            local_pii.headline_job_title = Some(headline);
                        }

                        let save_result: anyhow::Result<CvDocument> = match destination {
                            TranslateDestination::NewMaster => {
                                let detached_body = rekey_body_fresh(&translated.body, false);
                                view.services.repository.create_root(
                                    &final_title,
                                    local_pii,
                                    detached_body,
                                )
                            }
                            TranslateDestination::Variation => {
                                let root_id = source_doc.parent_id.unwrap_or(source_doc.id);
                                let mut job_ctx =
                                    source_doc.job_context.clone().unwrap_or_default();
                                if job_ctx.target_role.trim().is_empty()
                                    && job_ctx.company_name.trim().is_empty()
                                {
                                    job_ctx.target_role =
                                        format!("{} translation", target_language.display_name());
                                }
                                view.services
                                    .repository
                                    .branch_sub_variation(root_id, &final_title, job_ctx)
                                    .and_then(|mut child| {
                                        if source_doc.is_root() {
                                            apply_translated_body_to_branched_child(
                                                &mut child.body,
                                                &translated.body,
                                            );
                                        } else {
                                            child.body = rekey_body_fresh(&translated.body, true);
                                        }
                                        child.pii_header = local_pii;
                                        child.updated_at = Utc::now();
                                        view.services.repository.save(&child)?;
                                        Ok(child)
                                    })
                            }
                        };

                        match save_result {
                            Ok(new_doc) => {
                                let new_doc_id = new_doc.id;
                                for sec in &new_doc.body.sections {
                                    view.expanded_sections.insert(sec.id, true);
                                    if let SectionKind::TimelineEntries { entries } = &sec.kind {
                                        for entry in entries {
                                            view.expanded_entries.insert(entry.id, true);
                                        }
                                    }
                                }
                                view.documents.push(new_doc);
                                view.active_doc_id = Some(new_doc_id);
                                view.preview_mode = view.preferred_edit_mode.default_preview_mode();
                                view.split_preview_open = true;
                                view.sync_editor_input_rtl(target_language.is_rtl(), cx);
                                let target_view = view.primary_cv_view();
                                view.current_view = target_view;
                                view.mark_document_open(new_doc_id, target_view);
                                view.reset_translate_state();
                                view.active_dialog = None;
                                view.interactive_pages_cache.borrow_mut().take();
                                view.refresh_snapshots();
                                view.trigger_pdf_preview_render(cx);

                                let kind_label = match destination {
                                    TranslateDestination::Variation => "variation",
                                    TranslateDestination::NewMaster => "master CV",
                                };
                                let pii_note = if translated.text_redactions > 0 {
                                    format!(
                                        " ({} stray PII item(s) scrubbed before AI translation)",
                                        translated.text_redactions
                                    )
                                } else {
                                    String::new()
                                };
                                view.notify(format!(
                                    "Translated to {} and saved as {kind_label} \"{final_title}\"{pii_note}.",
                                    target_language.display_name(),
                                ));
                            }
                            Err(err) => {
                                view.translate_error =
                                    Some(format!("Could not save translated CV: {err}"));
                            }
                        }
                    }
                    Err(err) => {
                        view.translate_error = Some(format!("{err:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
