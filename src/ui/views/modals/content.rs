use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::contracts::{AiEditScope, ItemId, SectionKind};
use crate::ui::components::ui::{
    ButtonVariant, IconName, SegmentedOption, SegmentedSize, render_button, render_icon,
    render_input_box, render_multiline_input_box, render_segmented_switch, render_selectable_pill,
    render_toggle,
};
use crate::ui::theme::Theme;
use crate::ui::workspace::{
    ItemHierarchyLevel, WorkspaceView, demote_entry_target_label, demote_section_target_label,
};

use super::modal_frame;

fn render_field_label(label: &'static str, is_rtl: bool, theme: &Theme) -> Div {
    div()
        .w_full()
        .when(is_rtl, |d| d.text_right())
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.secondary)
        .child(label)
}

pub(super) fn render_edit_summary_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label("Summary paragraph", is_rtl, theme))
                .child(render_multiline_input_box(
                    workspace.summary_text_input.clone(),
                    180.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(8.0))
                .child(render_button(
                    "cancel-summary-btn",
                    "Cancel",
                    None,
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                ))
                .child(render_button(
                    "save-summary-btn",
                    "Save summary",
                    Some(IconName::Check),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.save_summary_from_dialog(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Edit summary",
        Some("Keep your opening summary concise, factual, and tailored to your strengths."),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_rename_section_modal(
    workspace: &WorkspaceView,
    section_id: ItemId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let demote_tip = workspace
        .active_document()
        .and_then(|d| demote_section_target_label(&d.body, section_id));
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label("Section title", is_rtl, theme))
                .child(render_input_box(
                    workspace.rename_section_input.clone(),
                    34.0,
                    theme,
                    cx,
                )),
        )
        .when_some(demote_tip, |el, tip| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(theme.input)
                    .border_1()
                    .border_color(theme.border_soft)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .text_size(px(12.0))
                            .text_color(theme.secondary)
                            .child("Lower this section into the section above it without losing its items."),
                    )
                    .child(render_button(
                        "demote-sec-modal-btn",
                        tip,
                        Some(IconName::LevelDown),
                        ButtonVariant::Secondary,
                        false,
                        theme,
                        cx.listener(move |this, _, _, cx| {
                            this.demote_section_level(section_id, cx);
                            cx.notify();
                        }),
                    )),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .pt(px(10.0))
                .child(render_button(
                    "del-sec-modal-btn",
                    "Delete section",
                    Some(IconName::Trash),
                    ButtonVariant::Ghost,
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.open_confirm_delete_section_dialog(section_id);
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_button(
                            "cancel-rename-sec-btn",
                            "Cancel",
                            None,
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_dialog();
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "save-rename-sec-btn",
                            "Save title",
                            Some(IconName::Check),
                            ButtonVariant::Primary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.save_rename_section(cx);
                                cx.notify();
                            }),
                        )),
                ),
        );

    let subtitle = if is_rtl {
        "Displayed as the section heading in your Arabic PDF."
    } else {
        "Rendered uppercase as the section heading in your PDF."
    };
    modal_frame(
        workspace,
        "Rename section",
        Some(subtitle),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_edit_entry_modal(
    workspace: &WorkspaceView,
    section_id: ItemId,
    is_new: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let level = workspace.entry_dialog_level;
    let can_be_bullet = workspace
        .active_document()
        .map(|doc| {
            if is_new {
                doc.body
                    .sections
                    .iter()
                    .find(|s| s.id == section_id)
                    .is_some_and(|sec| {
                        matches!(&sec.kind, SectionKind::TimelineEntries { entries } if !entries.is_empty())
                    })
            } else {
                workspace
                    .editing_entry_id
                    .and_then(|eid| demote_entry_target_label(&doc.body, section_id, eid))
                    .is_some()
            }
        })
        .unwrap_or(false);

    let mut level_options = vec![
        SegmentedOption::new(
            "entry-level-entry",
            "Entry header",
            ItemHierarchyLevel::EntryHeader,
        ),
        SegmentedOption::new(
            "entry-level-section",
            "Section header",
            ItemHierarchyLevel::SectionHeader,
        ),
    ];
    if can_be_bullet {
        level_options.push(SegmentedOption::new(
            "entry-level-bullet",
            "Bullet point",
            ItemHierarchyLevel::BulletPoint,
        ));
    }

    let current_hint = if is_rtl {
        "Current role (renders '(حالياً)' in PDF)"
    } else {
        "Current role (renders '(Currently)' in PDF)"
    };
    let save_label = match level {
        ItemHierarchyLevel::EntryHeader => "Save entry",
        ItemHierarchyLevel::SectionHeader => "Save as section header",
        ItemHierarchyLevel::BulletPoint => "Save as bullet point",
    };

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label("Item level", is_rtl, theme))
                .child(render_segmented_switch(
                    level_options,
                    level,
                    SegmentedSize::LargeEqual,
                    theme,
                    cx,
                    |this, next_level, _, cx| {
                        this.entry_dialog_level = next_level;
                        cx.notify();
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label(
                    match level {
                        ItemHierarchyLevel::SectionHeader => "Section title",
                        ItemHierarchyLevel::BulletPoint => "Main text / Organization",
                        ItemHierarchyLevel::EntryHeader => "Organization",
                    },
                    is_rtl,
                    theme,
                ))
                .child(render_input_box(
                    workspace.entry_org_input.clone(),
                    34.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label("Role or qualification", is_rtl, theme))
                .child(render_input_box(
                    workspace.entry_role_input.clone(),
                    34.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .when(is_rtl, |d| d.flex_row_reverse())
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(render_field_label("Start date", is_rtl, theme))
                        .child(render_input_box(
                            workspace.entry_start_input.clone(),
                            34.0,
                            theme,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .when(workspace.entry_is_current, |d| d.opacity(0.45))
                        .child(render_field_label(
                            if workspace.entry_is_current {
                                "End date (ignored while current)"
                            } else {
                                "End date"
                            },
                            is_rtl,
                            theme,
                        ))
                        .child(render_input_box(
                            workspace.entry_end_input.clone(),
                            34.0,
                            theme,
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .when(is_rtl, |d| d.flex_row_reverse())
                .items_center()
                .justify_between()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text)
                        .child(current_hint),
                )
                .child(render_toggle(
                    "entry-is-current-toggle",
                    workspace.entry_is_current,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.entry_is_current = !this.entry_is_current;
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .pt(px(10.0))
                .child(div().when(!is_new, |el| {
                    el.child(render_button(
                        "del-entry-btn",
                        "Delete entry",
                        Some(IconName::Trash),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.delete_current_entry(cx);
                            cx.notify();
                        }),
                    ))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_button(
                            "cancel-entry-btn",
                            "Cancel",
                            None,
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_dialog();
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "save-entry-btn",
                            save_label,
                            Some(IconName::Check),
                            ButtonVariant::Primary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.save_entry_from_dialog(cx);
                                cx.notify();
                            }),
                        )),
                ),
        );

    modal_frame(
        workspace,
        if is_new { "Add entry" } else { "Edit entry" },
        Some("Keep your career history factual and structured."),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_edit_bullet_modal(
    workspace: &WorkspaceView,
    _section_id: ItemId,
    entry_id: Option<ItemId>,
    is_new: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let level = workspace.bullet_dialog_level;
    let in_timeline = entry_id.is_some();

    let mut level_options = vec![SegmentedOption::new(
        "bullet-level-point",
        "Bullet point",
        ItemHierarchyLevel::BulletPoint,
    )];
    if in_timeline {
        level_options.push(SegmentedOption::new(
            "bullet-level-entry",
            "Entry header",
            ItemHierarchyLevel::EntryHeader,
        ));
    }
    level_options.push(SegmentedOption::new(
        "bullet-level-section",
        "Section header",
        ItemHierarchyLevel::SectionHeader,
    ));

    let field_label = match level {
        ItemHierarchyLevel::BulletPoint => "Achievement",
        ItemHierarchyLevel::EntryHeader => "Entry header",
        ItemHierarchyLevel::SectionHeader => "Section title",
    };
    let save_label = match level {
        ItemHierarchyLevel::BulletPoint => "Save achievement",
        ItemHierarchyLevel::EntryHeader => "Save as entry header",
        ItemHierarchyLevel::SectionHeader => "Save as section header",
    };
    let level_hint = match (is_new, level) {
        (false, ItemHierarchyLevel::EntryHeader) => Some(
            "Promotes this point to a new entry header below; any points after it move under the new entry.",
        ),
        (false, ItemHierarchyLevel::SectionHeader) => {
            Some("Promotes this point to a new section header below this section.")
        }
        (true, ItemHierarchyLevel::EntryHeader) => {
            Some("Creates a new entry header right below the current entry.")
        }
        (true, ItemHierarchyLevel::SectionHeader) => {
            Some("Creates a new top-level section header below this section.")
        }
        _ => None,
    };

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label("Item level", is_rtl, theme))
                .child(render_segmented_switch(
                    level_options,
                    level,
                    SegmentedSize::LargeEqual,
                    theme,
                    cx,
                    |this, next_level, _, cx| {
                        this.bullet_dialog_level = next_level;
                        cx.notify();
                    },
                ))
                .when_some(level_hint, |el, hint| {
                    el.child(
                        div()
                            .when(is_rtl, |d| d.text_right())
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(theme.muted)
                            .child(hint),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label(field_label, is_rtl, theme))
                .child(render_multiline_input_box(
                    workspace.bullet_text_input.clone(),
                    140.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .pt(px(10.0))
                .child(div().when(!is_new, |el| {
                    el.child(render_button(
                        "del-bullet-btn",
                        "Delete",
                        Some(IconName::Trash),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.delete_current_bullet(cx);
                            cx.notify();
                        }),
                    ))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_button(
                            "cancel-bullet-btn",
                            "Cancel",
                            None,
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_dialog();
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "save-bullet-btn",
                            save_label,
                            Some(IconName::Check),
                            ButtonVariant::Primary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.save_bullet_from_dialog(cx);
                                cx.notify();
                            }),
                        )),
                ),
        );

    modal_frame(
        workspace,
        if is_new {
            "Add achievement"
        } else {
            "Edit achievement"
        },
        Some("Describe what you did and the measurable impact it had."),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_edit_category_modal(
    workspace: &WorkspaceView,
    is_new: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let separators: Vec<(&'static str, &'static str)> = if is_rtl {
        vec![
            ("، ", "Arabic comma (، )"),
            (", ", "Comma (, )"),
            (" · ", "Dot ( · )"),
            (" - ", "Dash ( - )"),
        ]
    } else {
        vec![
            (", ", "Comma (, )"),
            (" · ", "Dot ( · )"),
            (" - ", "Dash ( - )"),
        ]
    };
    let current_sep = workspace.cat_separator.clone();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label("Category name", is_rtl, theme))
                .child(render_input_box(
                    workspace.cat_label_input.clone(),
                    34.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label(
                    "Skills (comma or newline separated)",
                    is_rtl,
                    theme,
                ))
                .child(render_multiline_input_box(
                    workspace.cat_items_input.clone(),
                    96.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label("PDF separator style", is_rtl, theme))
                .child(
                    div()
                        .flex()
                        .when(is_rtl, |d| d.flex_row_reverse())
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(separators.iter().map(|&(sep, label)| {
                            let is_sel = current_sep == sep;
                            render_selectable_pill(
                                format!("cat-sep-{label}"),
                                label,
                                None,
                                is_sel,
                                theme,
                                cx.listener(move |this, _, _, cx| {
                                    this.cat_separator = sep.to_string();
                                    cx.notify();
                                }),
                            )
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt(px(10.0))
                .child(div().when(!is_new, |el| {
                    el.child(render_button(
                        "del-cat-btn",
                        "Delete category",
                        Some(IconName::Trash),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.delete_current_category(cx);
                            cx.notify();
                        }),
                    ))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_button(
                            "cancel-cat-btn",
                            "Cancel",
                            None,
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_dialog();
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "save-cat-btn",
                            "Save category",
                            Some(IconName::Check),
                            ButtonVariant::Primary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.save_category_from_dialog(cx);
                                cx.notify();
                            }),
                        )),
                ),
        );

    modal_frame(
        workspace,
        if is_new {
            "Add skill category"
        } else {
            "Edit skill category"
        },
        None,
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_add_section_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let types = [
        "Timeline entries",
        "Paragraph summary",
        "Categorized skills",
        "Bullet list",
    ];
    let current_type = workspace.sec_type_selection.clone();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label("Section title", is_rtl, theme))
                .child(render_input_box(
                    workspace.sec_title_input.clone(),
                    34.0,
                    theme,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label("Content structure", is_rtl, theme))
                .child(
                    div()
                        .flex()
                        .when(is_rtl, |d| d.flex_row_reverse())
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(types.iter().map(|&t| {
                            let is_sel = current_type == t;
                            render_selectable_pill(
                                format!("sec-type-{t}"),
                                t,
                                None,
                                is_sel,
                                theme,
                                cx.listener(move |this, _, _, cx| {
                                    this.sec_type_selection = t.to_string();
                                    cx.notify();
                                }),
                            )
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(10.0))
                .child(render_button(
                    "cancel-sec-btn",
                    "Cancel",
                    None,
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                ))
                .child(render_button(
                    "confirm-sec-btn",
                    "Add section",
                    Some(IconName::Plus),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.execute_add_section(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Add a section",
        Some("Choose a title and structure for this part of your CV."),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_rewrite_bullet_modal(
    workspace: &WorkspaceView,
    section_id: ItemId,
    bullet_id: ItemId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let is_rtl = workspace.active_doc_is_rtl();
    let bullet_text = workspace
        .find_bullet_text(section_id, bullet_id)
        .unwrap_or_else(|| "(Achievement not found)".to_string());
    let enabled_skills: Vec<_> = workspace
        .active_skills()
        .into_iter()
        .filter(|s| s.enabled)
        .collect();
    let selected_count = workspace.rewrite_selected_skills.len();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Bullet preview
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .p(px(12.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted)
                        .child("ACHIEVEMENT TO REWRITE"),
                )
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(theme.text)
                        .child(bullet_text),
                ),
        )
        // Per-bullet skill picker
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Skills to apply"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted)
                                .child(if selected_count == 0 {
                                    "None selected · default prompt".to_string()
                                } else {
                                    format!(
                                        "{selected_count} {} active",
                                        if selected_count == 1 {
                                            "skill"
                                        } else {
                                            "skills"
                                        }
                                    )
                                }),
                        ),
                )
                .when(enabled_skills.is_empty(), |col| {
                    col.child(
                        div()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(theme.input)
                            .text_size(px(12.0))
                            .text_color(theme.muted)
                            .child("No enabled AI skills found. Enable or create skills in the AI skills tab, or run with the default rewrite prompt."),
                    )
                })
                .when(!enabled_skills.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(enabled_skills.iter().map(|skill| {
                                let skill_id = skill.id.clone();
                                let is_selected =
                                    workspace.rewrite_selected_skills.contains(&skill.id);
                                render_selectable_pill(
                                    format!("rewrite-skill-{}", skill.id),
                                    skill.name.clone(),
                                    Some(if is_selected {
                                        IconName::Check
                                    } else {
                                        IconName::Sparkles
                                    }),
                                    is_selected,
                                    theme,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_rewrite_skill(&skill_id);
                                        cx.notify();
                                    }),
                                )
                            })),
                    )
                }),
        )
        // Optional custom instruction
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Custom instruction (optional)"),
                )
                .child(
                    render_multiline_input_box(workspace.rewrite_instruction_input.clone(), 88.0, theme, cx),
                ),
        )
        // Privacy reminder
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(div().flex_shrink_0().child(render_icon(
                    IconName::Lock,
                    13.0,
                    theme.accent_icon,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(theme.secondary)
                        .child("Zero-trust PII air-gap active · Suggested rewrite will appear inline for your approval."),
                ),
        )
        // Footer buttons
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(6.0))
                .child(render_button(
                    "cancel-rewrite-bullet-btn",
                    "Cancel",
                    None,
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                ))
                .child(render_button(
                    "submit-rewrite-bullet-btn",
                    "Rewrite with AI",
                    Some(IconName::Sparkles),
                    ButtonVariant::Primary,
                    workspace.ai_state.is_running,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.submit_bullet_rewrite_dialog(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Rewrite achievement with AI",
        Some("Choose which SKILL.md rules and optional guidance to apply to this bullet."),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_ai_prompt_edit_modal(
    workspace: &WorkspaceView,
    scope: &AiEditScope,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let doc = workspace.active_document();
    let is_rtl = workspace.active_doc_is_rtl();
    let is_master = doc.map(|d| d.parent_id.is_none()).unwrap_or(false);
    let enabled_skills: Vec<_> = workspace
        .services
        .skills
        .list()
        .into_iter()
        .filter(|s| s.enabled)
        .collect();
    let selected_count = workspace.rewrite_selected_skills.len();

    let (modal_title, modal_desc, scope_eyebrow, scope_heading, scope_meta) = match scope {
        AiEditScope::WholeCv => {
            let cv_title = doc
                .map(|d| d.title.clone())
                .unwrap_or_else(|| "Active CV".to_string());
            let sec_count = doc
                .map(|d| d.body.sections.iter().filter(|s| s.enabled).count())
                .unwrap_or(0);
            (
                "Edit CV with AI",
                "Apply a custom prompt across your whole CV directly, or branch a new variation first.",
                "TARGET CV",
                cv_title,
                format!(
                    "{sec_count} active {} · {}",
                    if sec_count == 1 { "section" } else { "sections" },
                    if is_master { "Master CV" } else { "Variation" }
                ),
            )
        }
        AiEditScope::Section { section_id } => {
            let sec = doc.and_then(|d| d.body.section(*section_id));
            let title = sec
                .map(|s| s.title.clone())
                .unwrap_or_else(|| "Selected section".to_string());
            let detail = sec
                .map(|s| match &s.kind {
                    SectionKind::Summary { .. } => "Summary paragraph".to_string(),
                    SectionKind::TimelineEntries { entries } => {
                        let bullets: usize = entries.iter().map(|e| e.bullets.len()).sum();
                        format!("{} entries · {bullets} achievements", entries.len())
                    }
                    SectionKind::CategorizedInlineList { categories } => {
                        format!("{} skill categories", categories.len())
                    }
                    SectionKind::SimpleBulletList { items } => {
                        format!("{} items", items.len())
                    }
                })
                .unwrap_or_default();
            (
                "Improve section with AI",
                "Run AI across this entire section. Every proposed change appears inline for your approval.",
                "TARGET SECTION",
                title,
                detail,
            )
        }
        AiEditScope::Entry {
            section_id,
            entry_id,
        } => {
            let sec = doc.and_then(|d| d.body.section(*section_id));
            let entry = sec.and_then(|s| match &s.kind {
                SectionKind::TimelineEntries { entries } => {
                    entries.iter().find(|e| e.id == *entry_id)
                }
                _ => None,
            });
            let heading = entry
                .map(|e| match e.secondary_heading.as_deref() {
                    Some(role) if !role.trim().is_empty() => {
                        format!("{} — {}", e.primary_heading, role.trim())
                    }
                    _ => e.primary_heading.clone(),
                })
                .unwrap_or_else(|| "Selected entry".to_string());
            let detail = entry
                .map(|e| {
                    let count = e.bullets.len();
                    format!(
                        "{count} {}",
                        if count == 1 {
                            "achievement"
                        } else {
                            "achievements"
                        }
                    )
                })
                .unwrap_or_default();
            (
                "Improve role with AI",
                "Run AI across this entire timeline entry and all of its achievements.",
                "TARGET ROLE / ENTRY",
                heading,
                detail,
            )
        }
    };

    let is_whole_cv = matches!(scope, AiEditScope::WholeCv);
    let create_var = workspace.ai_prompt_create_variation;

    let presets: [(&'static str, &'static str, &'static str, Option<&'static str>); 4] = [
        (
            "preset-compress-1p",
            "Compress to 1 page",
            "Compress this CV to fit cleanly on 1 A4 page by tightening verbose bullets and hiding redundant or low-impact items while preserving all facts and key metrics.",
            Some("page_compressor"),
        ),
        (
            "preset-executive-tone",
            "Executive tone",
            "Shift the overall tone across the summary and bullets to concise, senior executive language emphasizing ownership, architecture, and measurable outcomes.",
            None,
        ),
        (
            "preset-tighten-impact",
            "Tighten & quantify",
            "Make bullets sharper and more impact-focused using action-result structure without inventing any new numbers or claims.",
            None,
        ),
        (
            "preset-polish-clarity",
            "Grammar & clarity",
            "Polish grammar, phrasing consistency, and readability across the entire CV while keeping structure and facts intact.",
            None,
        ),
    ];

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Target preview box
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(12.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted)
                        .child(scope_eyebrow),
                )
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(scope_heading),
                )
                .when(!scope_meta.is_empty(), |el| {
                    el.child(
                        div()
                            .when(is_rtl, |d| d.text_right())
                            .text_size(px(12.0))
                            .text_color(theme.secondary)
                            .child(scope_meta),
                    )
                }),
        )
        // Quick presets for Whole-CV editing
        .when(is_whole_cv, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Quick prompts"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(presets.into_iter().map(
                                |(id, label, prompt_text, skill_opt)| {
                                    render_selectable_pill(
                                        id,
                                        label,
                                        Some(IconName::Sparkles),
                                        false,
                                        theme,
                                        cx.listener(move |this, _, _, cx| {
                                            this.apply_ai_prompt_preset(
                                                prompt_text,
                                                skill_opt,
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                },
                            )),
                    ),
            )
        })
        // Prompt textarea
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .when(is_rtl, |d| d.text_right())
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(if is_whole_cv {
                            "What should AI change?"
                        } else {
                            "Custom instruction (optional)"
                        }),
                )
                .child(render_multiline_input_box(
                    workspace.rewrite_instruction_input.clone(),
                    104.0,
                    theme,
                    cx,
                )),
        )
        // Skill picker
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Skills to apply"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted)
                                .child(if selected_count == 0 {
                                    "None selected · prompt only".to_string()
                                } else {
                                    format!(
                                        "{selected_count} {} active",
                                        if selected_count == 1 {
                                            "skill"
                                        } else {
                                            "skills"
                                        }
                                    )
                                }),
                        ),
                )
                .when(enabled_skills.is_empty(), |col| {
                    col.child(
                        div()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(theme.input)
                            .text_size(px(12.0))
                            .text_color(theme.muted)
                            .child("No enabled AI skills found. Enable or create skills in the AI skills tab, or run with your prompt alone."),
                    )
                })
                .when(!enabled_skills.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(enabled_skills.iter().map(|skill| {
                                let skill_id = skill.id.clone();
                                let is_selected =
                                    workspace.rewrite_selected_skills.contains(&skill.id);
                                render_selectable_pill(
                                    format!("ai-prompt-skill-{}", skill.id),
                                    skill.name.clone(),
                                    Some(if is_selected {
                                        IconName::Check
                                    } else {
                                        IconName::Sparkles
                                    }),
                                    is_selected,
                                    theme,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_rewrite_skill(&skill_id);
                                        cx.notify();
                                    }),
                                )
                            })),
                    )
                }),
        )
        // Optional variation toggle (default OFF = edit active CV directly!)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child("Create a new variation first"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted)
                                        .child(if create_var {
                                            "Branches a copy of this CV before applying AI proposals."
                                        } else {
                                            "Off — proposals apply directly to this CV after your review."
                                        }),
                                ),
                        )
                        .child(render_toggle(
                            "ai-prompt-create-variation-toggle",
                            create_var,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.ai_prompt_create_variation = !this.ai_prompt_create_variation;
                                cx.notify();
                            }),
                        )),
                )
                .when(create_var, |el| {
                    el.child(render_input_box(
                        workspace.ai_prompt_variation_title_input.clone(),
                        34.0,
                        theme,
                        cx,
                    ))
                }),
        )
        // Privacy & safety reminder
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(div().flex_shrink_0().child(render_icon(
                    IconName::Lock,
                    13.0,
                    theme.accent_icon,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(theme.secondary)
                        .child("Zero-trust PII air-gap active · Changes appear inline for approval with an automatic pre-AI snapshot."),
                ),
        )
        // Footer buttons
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(6.0))
                .child(render_button(
                    "cancel-ai-prompt-btn",
                    "Cancel",
                    None,
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                ))
                .child(render_button(
                    "submit-ai-prompt-btn",
                    if create_var {
                        "Create variation & run AI"
                    } else {
                        "Run AI"
                    },
                    Some(IconName::Sparkles),
                    ButtonVariant::Primary,
                    workspace.ai_state.is_running,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.submit_ai_prompt_dialog(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        modal_title,
        Some(modal_desc),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_confirm_delete_section_modal(
    workspace: &WorkspaceView,
    section_id: ItemId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let doc_info = workspace.active_document().and_then(|doc| {
        let sec = doc.body.sections.iter().find(|s| s.id == section_id)?;
        let item_summary = match &sec.kind {
            SectionKind::Summary { .. } => "Summary paragraph".to_string(),
            SectionKind::TimelineEntries { entries } => {
                let bullets: usize = entries.iter().map(|e| e.bullets.len()).sum();
                format!(
                    "{} {} · {} {}",
                    entries.len(),
                    if entries.len() == 1 {
                        "entry"
                    } else {
                        "entries"
                    },
                    bullets,
                    if bullets == 1 {
                        "achievement"
                    } else {
                        "achievements"
                    }
                )
            }
            SectionKind::CategorizedInlineList { categories } => format!(
                "{} {}",
                categories.len(),
                if categories.len() == 1 {
                    "skill category"
                } else {
                    "skill categories"
                }
            ),
            SectionKind::SimpleBulletList { items } => format!(
                "{} {}",
                items.len(),
                if items.len() == 1 { "item" } else { "items" }
            ),
        };
        Some((sec.title.clone(), item_summary, doc.parent_id.is_some()))
    });

    let Some((sec_title, item_summary, is_variation)) = doc_info else {
        return modal_frame(
            workspace,
            "Delete section",
            None,
            false,
            theme,
            cx,
            crate::ui::components::ui::render_empty_state(
                IconName::Trash,
                "Section not found",
                "This section may have already been removed.",
                theme,
            ),
        );
    };

    let warning_text = if is_variation {
        "This section and its contents will be permanently removed from this tailored variation (your Master CV stays unchanged). If you only want to omit it from this PDF, use the section switch instead."
    } else {
        "This permanently removes the section and its contents from your Master CV. If you only want to omit it from exported PDFs temporarily, use the section switch instead."
    };

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(14.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.0))
                        .rounded(px(6.0))
                        .bg(theme.del_bg)
                        .child(render_icon(IconName::Trash, 17.0, theme.del_text)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(sec_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.secondary)
                                .child(item_summary),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.0))
                .text_color(theme.secondary)
                .child(warning_text),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(8.0))
                .child(render_button(
                    "cancel-delete-section-btn",
                    "Cancel",
                    None,
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                ))
                .child(render_button(
                    "confirm-delete-section-btn",
                    "Delete section",
                    Some(IconName::Trash),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.delete_section(section_id, cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Delete section?",
        Some("Confirm permanent removal from this CV."),
        false,
        theme,
        cx,
        body,
    )
}
