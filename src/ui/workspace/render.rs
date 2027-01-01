use super::*;

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        self.viewport_width = f32::from(vp.width);
        self.viewport_height = f32::from(vp.height);

        // If a drag-reorder ended outside a drop target, finalize and persist cleanly.
        if self.active_drag_item.is_some() && !cx.has_active_drag() {
            self.finish_editor_drag(cx);
        }

        // Restore keyboard focus to the workspace shell if focus was left on an
        // unmounted modal or inline input (so Ctrl+Z / Ctrl+Y / shortcuts always work).
        if self.active_dialog.is_none()
            && self.active_preview_edit.is_none()
            && !self.focus_handle.is_focused(window)
        {
            let mounted_input_focused = self.search_input.read(cx).focus_handle(cx).is_focused(window)
                || self.job_query_input.read(cx).focus_handle(cx).is_focused(window)
                || self.model_filter_input.read(cx).focus_handle(cx).is_focused(window)
                || self.gemini_api_key_input.read(cx).focus_handle(cx).is_focused(window)
                || (self.editing_proposal_id.is_some()
                    && self
                        .proposal_edit_input
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window));
            if !mounted_input_focused {
                window.focus(&self.focus_handle);
            }
        }

        // Schedule automatic toast dismissal for any new notification
        if self.notice.is_some() && self.notice_generation != self.scheduled_notice_generation {
            self.scheduled_notice_generation = self.notice_generation;
            let notice_gen = self.notice_generation;
            let timeout = if self.notice_is_error {
                Duration::from_millis(6000)
            } else {
                Duration::from_millis(3500)
            };
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(timeout).await;
                let _ = this.update(cx, |view, cx| {
                    if view.notice_generation == notice_gen && view.notice.is_some() {
                        view.notice = None;
                        view.notice_is_error = false;
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        let theme = self.theme.clone();
        let view = self.current_view;
        let active_doc_info = self
            .active_document()
            .map(|d| (d.title.clone(), d.parent_id));
        let parent_master_info = active_doc_info
            .as_ref()
            .and_then(|(_, parent_id)| *parent_id)
            .and_then(|parent_id| {
                self.find_document(parent_id)
                    .map(|parent| (parent.id, parent.title.clone()))
            });
        let is_dirty = self.debounced_saver.is_dirty();
        let is_compact = self.is_compact();
        let is_narrow = self.is_narrow();
        let toast_max_w = (self.viewport_width - 32.0).clamp(240.0, 440.0);

        div()
            .relative()
            .flex()
            .size_full()
            .font_family("Inter")
            .track_focus(&self.focus_handle)
            .bg(theme.canvas)
            .text_color(theme.text)
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if this.preview_pan_state.is_some() {
                    if this.active_drag_item.is_some() || cx.has_active_drag() {
                        this.end_preview_pan();
                        cx.notify();
                    } else if event.pressed_button == Some(MouseButton::Left) {
                        this.update_preview_pan(event.position, cx);
                    } else {
                        this.end_preview_pan();
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _window, cx| {
                    if this.preview_pan_state.is_some() {
                        this.end_preview_pan();
                        cx.notify();
                    }
                    if this.active_drag_item.is_some() {
                        this.finish_editor_drag(cx);
                    }
                }),
            )
            .on_drop::<EditorDragPayload>(cx.listener(|this, _, _window, cx| {
                this.finish_editor_drag(cx);
            }))
            .on_action(cx.listener(|this, _: &NewVariation, _window, cx| {
                if !this.onboarding_active && this.active_dialog.is_none() {
                    this.open_variation_dialog(None, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ExportPdfShortcut, _window, cx| {
                if !this.onboarding_active && this.active_dialog.is_none() {
                    this.commit_preview_inline_edit(cx);
                    this.open_export_dialog();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleAiPanel, _window, cx| {
                if !this.onboarding_active && this.active_dialog.is_none() {
                    match this.current_view {
                        WorkspaceViewPage::Editor => {
                            this.toggle_split_preview(cx);
                        }
                        WorkspaceViewPage::Preview => {
                            if this.preferred_edit_mode == PreferredEditMode::PdfEditorOnly {
                                let next = match this.preview_mode {
                                    PreviewMode::Interactive => PreviewMode::PdfPrint,
                                    PreviewMode::PdfPrint => PreviewMode::Interactive,
                                };
                                this.set_preview_mode(next, cx);
                            } else {
                                this.navigate_to(WorkspaceViewPage::Editor, cx);
                            }
                        }
                        _ => {
                            if this.active_document().is_some() {
                                this.navigate_to(WorkspaceViewPage::Preview, cx);
                            } else {
                                this.notify("Select a CV from the library to open PDF preview.");
                            }
                        }
                    }
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &AcceptAllProposals, _window, cx| {
                if !this.onboarding_active && this.active_dialog.is_none() {
                    this.accept_all_proposals(cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &UndoEdit, window, cx| {
                if !this.onboarding_active
                    && this.active_dialog.is_none()
                    && matches!(
                        this.current_view,
                        WorkspaceViewPage::Editor
                            | WorkspaceViewPage::Preview
                            | WorkspaceViewPage::Privacy
                    )
                    && this.undo_active_doc(cx)
                {
                    window.focus(&this.focus_handle);
                }
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, window, cx| {
                if !this.onboarding_active
                    && this.active_dialog.is_none()
                    && matches!(
                        this.current_view,
                        WorkspaceViewPage::Editor
                            | WorkspaceViewPage::Preview
                            | WorkspaceViewPage::Privacy
                    )
                    && this.redo_active_doc(cx)
                {
                    window.focus(&this.focus_handle);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseModal, window, cx| {
                if this.active_dialog.is_some() {
                    this.close_dialog();
                    window.focus(&this.focus_handle);
                    cx.notify();
                } else if this.onboarding_active {
                    this.complete_onboarding();
                    window.focus(&this.focus_handle);
                    cx.notify();
                } else if this.current_view == WorkspaceViewPage::Jobs
                    && this.selected_job.is_some()
                {
                    this.close_job_detail();
                    window.focus(&this.focus_handle);
                    cx.notify();
                } else if this.cancel_or_commit_preview_inline_edit(cx) {
                    window.focus(&this.focus_handle);
                    cx.notify();
                }
            }))
            // First-run onboarding studio (replaces main workspace chrome cleanly while active)
            .when(self.onboarding_active, |root| {
                root.child(render_onboarding_view(self, cx))
            })
            // Collapsible sidebar (expands to 228px / 204px, retracts smoothly to a 56px icon rail)
            .when(!self.onboarding_active, |root| {
                root.child(render_sidebar(self, cx))
            })
            // Main shell
            .when(!self.onboarding_active, |root| {
                root.child(
                    div()
                        .flex_1()
                    .flex()
                    .flex_col()
                    .h_full()
                    .min_w_0()
                    .overflow_hidden()
                    // Topbar
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .h(px(54.0))
                            .px(if is_narrow { px(12.0) } else { px(20.0) })
                            .border_b_1()
                            .border_color(theme.border)
                            .bg(theme.surface_soft)
                            // Contextual Back button + Breadcrumb trail
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(13.0))
                                    .overflow_hidden()
                                    .when(
                                        matches!(
                                            view,
                                            WorkspaceViewPage::Editor
                                                | WorkspaceViewPage::Preview
                                                | WorkspaceViewPage::Privacy
                                        ) || (view == WorkspaceViewPage::Jobs
                                            && self.selected_job.is_some()),
                                        |el| {
                                            let is_job_detail = view == WorkspaceViewPage::Jobs
                                                && self.selected_job.is_some();
                                            let is_pdf_only = self.preferred_edit_mode
                                                == PreferredEditMode::PdfEditorOnly;
                                            let (back_target, back_tip) = if is_job_detail {
                                                (WorkspaceViewPage::Jobs, "Back to job results")
                                            } else {
                                                match view {
                                                    WorkspaceViewPage::Editor => (
                                                        WorkspaceViewPage::Library,
                                                        "Back to CV library",
                                                    ),
                                                    WorkspaceViewPage::Preview if is_pdf_only => (
                                                        WorkspaceViewPage::Library,
                                                        "Back to CV library",
                                                    ),
                                                    WorkspaceViewPage::Privacy if is_pdf_only => (
                                                        WorkspaceViewPage::Preview,
                                                        "Back to PDF editor",
                                                    ),
                                                    _ => (
                                                        WorkspaceViewPage::Editor,
                                                        "Back to CV editor",
                                                    ),
                                                }
                                            };
                                            el.child(render_icon_button(
                                                "topbar-back-btn",
                                                IconName::ArrowLeft,
                                                back_tip,
                                                false,
                                                &theme,
                                                cx.listener(move |this, _, _, cx| {
                                                    if is_job_detail {
                                                        this.close_job_detail();
                                                    } else {
                                                        this.navigate_to(back_target, cx);
                                                    }
                                                    cx.notify();
                                                }),
                                            ))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .w(px(1.0))
                                                    .h(px(16.0))
                                                    .bg(theme.border_soft),
                                            )
                                        },
                                    )
                                    .child(render_topbar_breadcrumbs(
                                        view,
                                        self.preferred_edit_mode,
                                        active_doc_info,
                                        parent_master_info,
                                        self.selected_job
                                            .as_ref()
                                            .map(|j| format!("{} — {}", j.company, j.title)),
                                        is_narrow,
                                        &theme,
                                        cx,
                                    )),
                            )
                            // Topbar right
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .when(!is_compact, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .text_size(px(12.0))
                                                .text_color(theme.muted)
                                                .child(render_icon(
                                                    IconName::Lock,
                                                    12.0,
                                                    theme.accent_icon,
                                                ))
                                                .child(if is_dirty {
                                                    "Saving…"
                                                } else {
                                                    "Saved locally"
                                                }),
                                        )
                                        .child(div().w(px(1.0)).h(px(18.0)).bg(theme.border))
                                    })
                                    .when(
                                        matches!(
                                            view,
                                            WorkspaceViewPage::Editor
                                                | WorkspaceViewPage::Preview
                                                | WorkspaceViewPage::Privacy
                                        ) && self.active_doc_id.is_some(),
                                        |el| {
                                            let can_undo = self.can_undo_active();
                                            let can_redo = self.can_redo_active();
                                            el.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .child(render_icon_button(
                                                        "topbar-undo-btn",
                                                        IconName::Undo,
                                                        "Undo (Ctrl+Z)",
                                                        !can_undo,
                                                        &theme,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.undo_active_doc(cx);
                                                        }),
                                                    ))
                                                    .child(render_icon_button(
                                                        "topbar-redo-btn",
                                                        IconName::Redo,
                                                        "Redo (Ctrl+Y)",
                                                        !can_redo,
                                                        &theme,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.redo_active_doc(cx);
                                                        }),
                                                    )),
                                            )
                                            .when(
                                                matches!(
                                                    view,
                                                    WorkspaceViewPage::Editor
                                                        | WorkspaceViewPage::Preview
                                                ),
                                                |d| {
                                                    d.child(
                                                        div()
                                                            .w(px(1.0))
                                                            .h(px(18.0))
                                                            .bg(theme.border),
                                                    )
                                                },
                                            )
                                        },
                                    )
                                    .when(
                                        matches!(
                                            view,
                                            WorkspaceViewPage::Editor | WorkspaceViewPage::Preview
                                        ),
                                        |el| {
                                            el.child(render_button(
                                                "topbar-export-btn",
                                                if self.is_exporting {
                                                    "Exporting…"
                                                } else {
                                                    "Export"
                                                },
                                                Some(IconName::Download),
                                                ButtonVariant::Secondary,
                                                self.is_exporting,
                                                &theme,
                                                cx.listener(|this, _, _, cx| {
                                                    this.open_export_dialog();
                                                    cx.notify();
                                                }),
                                            ))
                                        },
                                    )
                                    .child(render_icon_button(
                                        "theme-toggle-btn",
                                        if theme.mode == ThemeMode::Dark {
                                            IconName::Sun
                                        } else {
                                            IconName::Moon
                                        },
                                        "Toggle dark/light theme",
                                        false,
                                        &theme,
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_theme();
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    // View Content (split live PDF preview in Editor on wide viewports)
                    .child(if self.is_split_preview_active() {
                        let preview_w = self.split_preview_pane_width();
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id(el_id(format!("main-content-scroll-{view:?}")))
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .overflow_y_scroll()
                                    .child(render_editor_view(self, cx)),
                            )
                            .child(render_live_preview_pane(self, preview_w, cx))
                            .into_any_element()
                    } else {
                        let scroll_id = if view == WorkspaceViewPage::Jobs
                            && self.selected_job.is_some()
                        {
                            el_id("main-content-scroll-JobsDetail")
                        } else {
                            el_id(format!("main-content-scroll-{view:?}"))
                        };
                        div()
                            .id(scroll_id)
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            .child(match view {
                                WorkspaceViewPage::Library => render_library_view(self, cx),
                                WorkspaceViewPage::Jobs => render_jobs_view(self, cx),
                                WorkspaceViewPage::Editor => render_editor_view(self, cx),
                                WorkspaceViewPage::Preview => render_preview_view(self, cx),
                                WorkspaceViewPage::Skills => render_skills_view(self, cx),
                                WorkspaceViewPage::Privacy => render_privacy_view(self, cx),
                                WorkspaceViewPage::Settings => render_settings_view(self, cx),
                            })
                            .into_any_element()
                    })
                    // Status Footer
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .h(px(29.0))
                            .px(if is_narrow { px(12.0) } else { px(20.0) })
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.surface_soft)
                            .text_size(px(11.0))
                            .text_color(theme.muted)
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child("VanguardCV")
                                    .child("·")
                                    .child(if is_dirty {
                                        "Syncing to local SQLite…"
                                    } else {
                                        "Saved to local SQLite"
                                    }),
                            )
                            .when(!is_narrow, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(render_icon(IconName::Lock, 11.0, theme.muted))
                                        .child("Zero-Trust PII Air Gap Active"),
                                )
                            }),
                    ),
                )
            })
            // Modal dialog overlay
            .when_some(render_modal_overlay(self, cx), |el, modal| el.child(modal))
            // Toast notification banner (rendered above modals so validation errors stay visible)
            .when_some(self.notice.clone(), |el, notice_text| {
                let is_err = self.notice_is_error;
                el.child(
                    div()
                        .occlude()
                        .absolute()
                        .top(px(16.0))
                        .right(px(16.0))
                        .max_w(px(toast_max_w))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .py(px(10.0))
                        .px(px(14.0))
                        .rounded(px(6.0))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(if is_err { theme.accent_border } else { theme.border })
                        .shadow_lg()
                        .child(render_icon(
                            if is_err {
                                IconName::Shield
                            } else {
                                IconName::Check
                            },
                            16.0,
                            if is_err {
                                theme.del_text
                            } else {
                                theme.add_text
                            },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.0))
                                .text_color(theme.text)
                                .child(notice_text),
                        )
                        .child(render_icon_button(
                            "dismiss-notice-btn",
                            IconName::Close,
                            "Dismiss notice",
                            false,
                            &theme,
                            cx.listener(|this, _, _, cx| {
                                this.clear_notice();
                                cx.notify();
                            }),
                        )),
                )
            })
    }
}

fn move_by_id<T>(
    list: &mut Vec<T>,
    is_from: impl Fn(&T) -> bool,
    is_to: impl Fn(&T) -> bool,
) -> bool {
    let Some(from_idx) = list.iter().position(&is_from) else {
        return false;
    };
    let Some(to_idx) = list.iter().position(&is_to) else {
        return false;
    };
    if from_idx == to_idx {
        return false;
    }
    let item = list.remove(from_idx);
    list.insert(to_idx, item);
    true
}

fn index_pair_by_id<T>(
    list: &[T],
    is_from: impl Fn(&T) -> bool,
    is_to: impl Fn(&T) -> bool,
) -> Option<(usize, usize)> {
    let from_idx = list.iter().position(is_from)?;
    let to_idx = list.iter().position(is_to)?;
    if from_idx == to_idx {
        None
    } else {
        Some((from_idx, to_idx))
    }
}

pub fn drag_item_index_pair(
    body: &SanitizedCvBody,
    dragged: &EditorDragKind,
    target: &EditorDragKind,
) -> Option<(usize, usize)> {
    match (dragged, target) {
        (
            EditorDragKind::Section { section_id: from_id },
            EditorDragKind::Section { section_id: to_id },
        ) => index_pair_by_id(&body.sections, |s| s.id == *from_id, |s| s.id == *to_id),
        (
            EditorDragKind::TimelineEntry {
                section_id: fs,
                entry_id: from_id,
            },
            EditorDragKind::TimelineEntry {
                section_id: ts,
                entry_id: to_id,
            },
        ) if fs == ts => {
            let sec = body.sections.iter().find(|s| s.id == *fs)?;
            let SectionKind::TimelineEntries { entries } = &sec.kind else {
                return None;
            };
            index_pair_by_id(entries, |e| e.id == *from_id, |e| e.id == *to_id)
        }
        (
            EditorDragKind::Bullet {
                section_id: fs,
                entry_id: fe,
                bullet_id: from_id,
            },
            EditorDragKind::Bullet {
                section_id: ts,
                entry_id: te,
                bullet_id: to_id,
            },
        ) if fs == ts && fe == te => {
            let sec = body.sections.iter().find(|s| s.id == *fs)?;
            match (&sec.kind, fe) {
                (SectionKind::TimelineEntries { entries }, Some(eid)) => {
                    let entry = entries.iter().find(|e| e.id == *eid)?;
                    index_pair_by_id(&entry.bullets, |b| b.id == *from_id, |b| b.id == *to_id)
                }
                (SectionKind::SimpleBulletList { items }, None) => {
                    index_pair_by_id(items, |b| b.id == *from_id, |b| b.id == *to_id)
                }
                _ => None,
            }
        }
        (
            EditorDragKind::SkillCategory {
                section_id: fs,
                category_id: from_id,
            },
            EditorDragKind::SkillCategory {
                section_id: ts,
                category_id: to_id,
            },
        ) if fs == ts => {
            let sec = body.sections.iter().find(|s| s.id == *fs)?;
            let SectionKind::CategorizedInlineList { categories } = &sec.kind else {
                return None;
            };
            index_pair_by_id(categories, |c| c.id == *from_id, |c| c.id == *to_id)
        }
        _ => None,
    }
}

pub fn reorder_item_in_body(
    body: &mut SanitizedCvBody,
    dragged: &EditorDragKind,
    target: &EditorDragKind,
) -> bool {
    if dragged == target {
        return false;
    }
    match (dragged, target) {
        (
            EditorDragKind::Section { section_id: from_id },
            EditorDragKind::Section { section_id: to_id },
        ) => move_by_id(&mut body.sections, |s| s.id == *from_id, |s| s.id == *to_id),
        (
            EditorDragKind::TimelineEntry {
                section_id: fs,
                entry_id: from_id,
            },
            EditorDragKind::TimelineEntry {
                section_id: ts,
                entry_id: to_id,
            },
        ) if fs == ts => {
            if let Some(sec) = body.sections.iter_mut().find(|s| s.id == *fs)
                && let SectionKind::TimelineEntries { entries } = &mut sec.kind
            {
                move_by_id(entries, |e| e.id == *from_id, |e| e.id == *to_id)
            } else {
                false
            }
        }
        (
            EditorDragKind::Bullet {
                section_id: fs,
                entry_id: fe,
                bullet_id: from_id,
            },
            EditorDragKind::Bullet {
                section_id: ts,
                entry_id: te,
                bullet_id: to_id,
            },
        ) if fs == ts && fe == te => {
            if let Some(sec) = body.sections.iter_mut().find(|s| s.id == *fs) {
                match (&mut sec.kind, fe) {
                    (SectionKind::TimelineEntries { entries }, Some(eid)) => {
                        if let Some(entry) = entries.iter_mut().find(|e| e.id == *eid) {
                            move_by_id(&mut entry.bullets, |b| b.id == *from_id, |b| b.id == *to_id)
                        } else {
                            false
                        }
                    }
                    (SectionKind::SimpleBulletList { items }, None) => {
                        move_by_id(items, |b| b.id == *from_id, |b| b.id == *to_id)
                    }
                    _ => false,
                }
            } else {
                false
            }
        }
        (
            EditorDragKind::SkillCategory {
                section_id: fs,
                category_id: from_id,
            },
            EditorDragKind::SkillCategory {
                section_id: ts,
                category_id: to_id,
            },
        ) if fs == ts => {
            if let Some(sec) = body.sections.iter_mut().find(|s| s.id == *fs)
                && let SectionKind::CategorizedInlineList { categories } = &mut sec.kind
            {
                move_by_id(categories, |c| c.id == *from_id, |c| c.id == *to_id)
            } else {
                false
            }
        }
        _ => false,
    }
}

pub fn drag_item_index_pair_in_doc(
    doc: &CvDocument,
    dragged: &EditorDragKind,
    target: &EditorDragKind,
) -> Option<(usize, usize)> {
    match (dragged, target) {
        (
            EditorDragKind::SocialLink { link_id: from_id },
            EditorDragKind::SocialLink { link_id: to_id },
        ) => index_pair_by_id(
            &doc.pii_header.social_links,
            |l| l.id == *from_id,
            |l| l.id == *to_id,
        ),
        (
            EditorDragKind::CustomHeaderField { field_id: from_id },
            EditorDragKind::CustomHeaderField { field_id: to_id },
        ) => index_pair_by_id(
            &doc.pii_header.custom_fields,
            |f| f.id == *from_id,
            |f| f.id == *to_id,
        ),
        (
            EditorDragKind::ContactField { field: from_field },
            EditorDragKind::ContactField { field: to_field },
        ) => {
            let ordered = doc.pii_header.ordered_contact_fields();
            index_pair_by_id(&ordered, |f| f == from_field, |f| f == to_field)
        }
        _ => drag_item_index_pair(&doc.body, dragged, target),
    }
}

pub fn reorder_item_in_doc(
    doc: &mut CvDocument,
    dragged: &EditorDragKind,
    target: &EditorDragKind,
) -> bool {
    if dragged == target {
        return false;
    }
    match (dragged, target) {
        (
            EditorDragKind::SocialLink { link_id: from_id },
            EditorDragKind::SocialLink { link_id: to_id },
        ) => move_by_id(
            &mut doc.pii_header.social_links,
            |l| l.id == *from_id,
            |l| l.id == *to_id,
        ),
        (
            EditorDragKind::CustomHeaderField { field_id: from_id },
            EditorDragKind::CustomHeaderField { field_id: to_id },
        ) => move_by_id(
            &mut doc.pii_header.custom_fields,
            |f| f.id == *from_id,
            |f| f.id == *to_id,
        ),
        (
            EditorDragKind::ContactField { field: from_field },
            EditorDragKind::ContactField { field: to_field },
        ) => {
            doc.pii_header.normalize_contact_field_order();
            move_by_id(
                &mut doc.pii_header.contact_field_order,
                |f| f == from_field,
                |f| f == to_field,
            )
        }
        _ => reorder_item_in_body(&mut doc.body, dragged, target),
    }
}

fn displaced_ids_by_id<T>(
    list: &[T],
    from_id: ItemId,
    to_id: ItemId,
    id_of: impl Fn(&T) -> ItemId,
) -> Option<(ItemId, Vec<ItemId>, bool)> {
    let from_idx = list.iter().position(|x| id_of(x) == from_id)?;
    let to_idx = list.iter().position(|x| id_of(x) == to_id)?;
    if from_idx == to_idx {
        return None;
    }
    if from_idx < to_idx {
        let displaced = list[(from_idx + 1)..=to_idx].iter().map(&id_of).collect();
        Some((from_id, displaced, true))
    } else {
        let displaced = list[to_idx..from_idx].iter().map(&id_of).collect();
        Some((from_id, displaced, false))
    }
}

pub fn drag_kind_gap_px(kind: &EditorDragKind) -> f32 {
    match kind {
        EditorDragKind::Section { .. } => 14.0,
        EditorDragKind::TimelineEntry { .. } => 12.0,
        EditorDragKind::SkillCategory { .. } => 10.0,
        EditorDragKind::Bullet { .. } => 3.0,
        EditorDragKind::SocialLink { .. } | EditorDragKind::CustomHeaderField { .. } => 8.0,
        EditorDragKind::ContactField { .. } => 6.0,
    }
}

pub fn displaced_item_ids_in_doc(
    doc: &CvDocument,
    dragged: &EditorDragKind,
    target: &EditorDragKind,
) -> Option<(ItemId, Vec<ItemId>, bool)> {
    match (dragged, target) {
        (
            EditorDragKind::Section { section_id: from_id },
            EditorDragKind::Section { section_id: to_id },
        ) => displaced_ids_by_id(&doc.body.sections, *from_id, *to_id, |s| s.id),
        (
            EditorDragKind::TimelineEntry {
                section_id: fs,
                entry_id: from_id,
            },
            EditorDragKind::TimelineEntry {
                section_id: ts,
                entry_id: to_id,
            },
        ) if fs == ts => {
            let sec = doc.body.sections.iter().find(|s| s.id == *fs)?;
            let SectionKind::TimelineEntries { entries } = &sec.kind else {
                return None;
            };
            displaced_ids_by_id(entries, *from_id, *to_id, |e| e.id)
        }
        (
            EditorDragKind::Bullet {
                section_id: fs,
                entry_id: fe,
                bullet_id: from_id,
            },
            EditorDragKind::Bullet {
                section_id: ts,
                entry_id: te,
                bullet_id: to_id,
            },
        ) if fs == ts && fe == te => {
            let sec = doc.body.sections.iter().find(|s| s.id == *fs)?;
            match (&sec.kind, fe) {
                (SectionKind::TimelineEntries { entries }, Some(eid)) => {
                    let entry = entries.iter().find(|e| e.id == *eid)?;
                    displaced_ids_by_id(&entry.bullets, *from_id, *to_id, |b| b.id)
                }
                (SectionKind::SimpleBulletList { items }, None) => {
                    displaced_ids_by_id(items, *from_id, *to_id, |b| b.id)
                }
                _ => None,
            }
        }
        (
            EditorDragKind::SkillCategory {
                section_id: fs,
                category_id: from_id,
            },
            EditorDragKind::SkillCategory {
                section_id: ts,
                category_id: to_id,
            },
        ) if fs == ts => {
            let sec = doc.body.sections.iter().find(|s| s.id == *fs)?;
            let SectionKind::CategorizedInlineList { categories } = &sec.kind else {
                return None;
            };
            displaced_ids_by_id(categories, *from_id, *to_id, |c| c.id)
        }
        (
            EditorDragKind::SocialLink { link_id: from_id },
            EditorDragKind::SocialLink { link_id: to_id },
        ) => displaced_ids_by_id(&doc.pii_header.social_links, *from_id, *to_id, |l| l.id),
        (
            EditorDragKind::CustomHeaderField { field_id: from_id },
            EditorDragKind::CustomHeaderField { field_id: to_id },
        ) => displaced_ids_by_id(&doc.pii_header.custom_fields, *from_id, *to_id, |f| f.id),
        (
            EditorDragKind::ContactField { field: from_field },
            EditorDragKind::ContactField { field: to_field },
        ) => {
            let ordered = doc.pii_header.ordered_contact_fields();
            displaced_ids_by_id(
                &ordered,
                from_field.stable_drag_id(),
                to_field.stable_drag_id(),
                |f| f.stable_drag_id(),
            )
        }
        _ => None,
    }
}

fn render_crumb_sep(theme: &Theme) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .px(px(1.0))
        .child(render_icon(IconName::Chevron, 11.0, theme.muted))
}

fn render_crumb_link(
    id: &'static str,
    icon: IconName,
    label: impl Into<SharedString>,
    tooltip_text: &'static str,
    max_width: Option<f32>,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut label_el = div()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(label.into());
    if let Some(mw) = max_width {
        label_el = label_el.max_w(px(mw));
    }

    div()
        .id(id)
        .cursor_pointer()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(7.0))
        .rounded(px(6.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.secondary)
        .hover(|s| s.bg(theme.hover).text_color(theme.text))
        .active(|s| s.bg(theme.surface_elevated))
        .tooltip(move |_window, cx| tooltip_view(tooltip_text, cx))
        .on_click(on_click)
        .child(div().flex_shrink_0().child(render_icon(icon, 13.0, theme.secondary)))
        .child(label_el)
}

fn render_crumb_current(
    icon: IconName,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(4.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .overflow_hidden()
        .child(div().flex_shrink_0().child(render_icon(icon, 13.5, theme.secondary)))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.into()),
        )
}

fn render_topbar_breadcrumbs(
    view: WorkspaceViewPage,
    preferred_edit_mode: PreferredEditMode,
    active_doc: Option<(String, Option<DocumentId>)>,
    parent_master: Option<(DocumentId, String)>,
    selected_job_label: Option<String>,
    is_narrow: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let mut trail = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(2.0))
        .overflow_hidden();
    let is_pdf_only = preferred_edit_mode == PreferredEditMode::PdfEditorOnly;

    match view {
        WorkspaceViewPage::Library => {
            trail = trail.child(render_crumb_current(
                IconName::Folder,
                view.display_name(),
                theme,
            ));
        }
        WorkspaceViewPage::Jobs => {
            if let Some(job_label) = selected_job_label {
                if !is_narrow {
                    trail = trail
                        .child(render_crumb_link(
                            "crumb-jobs-list",
                            IconName::Briefcase,
                            view.display_name(),
                            "Return to job results",
                            None,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_job_detail();
                                cx.notify();
                            }),
                        ))
                        .child(render_crumb_sep(theme));
                }
                trail = trail.child(render_crumb_current(IconName::File, job_label, theme));
            } else {
                trail = trail.child(render_crumb_current(
                    IconName::Briefcase,
                    view.display_name(),
                    theme,
                ));
            }
        }
        WorkspaceViewPage::Skills => {
            trail = trail.child(render_crumb_current(
                IconName::Sparkles,
                view.display_name(),
                theme,
            ));
        }
        WorkspaceViewPage::Settings => {
            trail = trail.child(render_crumb_current(
                IconName::Settings,
                view.display_name(),
                theme,
            ));
        }
        WorkspaceViewPage::Editor => {
            if !is_narrow {
                trail = trail
                    .child(render_crumb_link(
                        "crumb-library",
                        IconName::Folder,
                        "CV library",
                        "Return to CV library",
                        None,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to(WorkspaceViewPage::Library, cx);
                            cx.notify();
                        }),
                    ))
                    .child(render_crumb_sep(theme));

                if let Some((parent_id, parent_title)) = parent_master {
                    trail = trail
                        .child(render_crumb_link(
                            "crumb-parent-master",
                            IconName::Shield,
                            parent_title,
                            "Open parent Master CV",
                            Some(190.0),
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                let target = this.primary_cv_view();
                                this.open_document(parent_id, target, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_crumb_sep(theme));
                }
            }

            if let Some((title, parent_id)) = active_doc {
                let doc_icon = if parent_id.is_some() {
                    IconName::Branch
                } else {
                    IconName::Shield
                };
                trail = trail.child(render_crumb_current(doc_icon, title, theme));
            } else {
                trail = trail.child(render_crumb_current(
                    IconName::File,
                    view.display_name(),
                    theme,
                ));
            }
        }
        WorkspaceViewPage::Preview if is_pdf_only => {
            if !is_narrow {
                trail = trail
                    .child(render_crumb_link(
                        "crumb-library",
                        IconName::Folder,
                        "CV library",
                        "Return to CV library",
                        None,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to(WorkspaceViewPage::Library, cx);
                            cx.notify();
                        }),
                    ))
                    .child(render_crumb_sep(theme));

                if let Some((parent_id, parent_title)) = parent_master {
                    trail = trail
                        .child(render_crumb_link(
                            "crumb-parent-master",
                            IconName::Shield,
                            parent_title,
                            "Open parent Master CV",
                            Some(190.0),
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                this.open_document(parent_id, WorkspaceViewPage::Preview, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_crumb_sep(theme));
                }
            }

            if let Some((title, parent_id)) = active_doc {
                let doc_icon = if parent_id.is_some() {
                    IconName::Branch
                } else {
                    IconName::Shield
                };
                trail = trail.child(render_crumb_current(doc_icon, title, theme));
            } else {
                trail = trail.child(render_crumb_current(
                    IconName::File,
                    "PDF editor",
                    theme,
                ));
            }
        }
        WorkspaceViewPage::Preview | WorkspaceViewPage::Privacy => {
            let (leaf_icon, leaf_label) = match view {
                WorkspaceViewPage::Preview => (IconName::File, view.display_name()),
                _ => (IconName::Lock, view.display_name()),
            };

            if !is_narrow {
                trail = trail
                    .child(render_crumb_link(
                        "crumb-library",
                        IconName::Folder,
                        "CV library",
                        "Return to CV library",
                        None,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to(WorkspaceViewPage::Library, cx);
                            cx.notify();
                        }),
                    ))
                    .child(render_crumb_sep(theme));

                if let Some((title, parent_id)) = active_doc {
                    let doc_icon = if parent_id.is_some() {
                        IconName::Branch
                    } else {
                        IconName::Shield
                    };
                    let doc_tip = if is_pdf_only {
                        "Return to PDF editor"
                    } else {
                        "Return to CV editor"
                    };
                    trail = trail
                        .child(render_crumb_link(
                            "crumb-active-doc",
                            doc_icon,
                            title,
                            doc_tip,
                            Some(220.0),
                            theme,
                            cx.listener(|this, _, _, cx| {
                                let target = this.primary_cv_view();
                                this.navigate_to(target, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_crumb_sep(theme));
                }
            }

            trail = trail.child(render_crumb_current(leaf_icon, leaf_label, theme));
        }
    }

    trail
}
