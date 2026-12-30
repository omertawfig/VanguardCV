use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::ai::cv_builder::{MAX_CRAFT_IMAGES, format_attachment_size};
use crate::ai::cv_translator::TranslateDestination;
use crate::contracts::{AiProviderKind, CvDocument, CvLanguage, DocumentId};
use crate::db::lineage_diff::{ChangeKind, DiffSpanKind};
use crate::pdf::exporter;
use crate::ui::components::ui::{
    BadgeShape, ButtonVariant, IconName, SegmentedOption, SegmentedSize, el_id, render_button,
    render_empty_state, render_icon, render_icon_button, render_input_box,
    render_multiline_input_box, render_pill_badge, render_segmented_switch_with_disabled,
    render_selectable_pill,
};
use crate::ui::theme::{RADIUS_MD, RADIUS_SM, TEXT_MD, TEXT_SM, Theme};
use crate::ui::workspace::{ExportFormat, NewMasterMode, WorkspaceView, WorkspaceViewPage};

use super::modal_frame;
pub(super) fn render_new_master_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let mode = workspace.new_master_mode;
    let is_ai_mode = mode == NewMasterMode::AiPrompt;
    let selected_lang = workspace.new_master_language;
    let is_loading = workspace.master_craft_loading;
    let ai_configured = workspace.is_ai_configured();
    let provider_name = workspace.active_provider_name();
    let model_label = workspace.active_model_display_name();
    let attachment_count = workspace.master_prompt_attachments.len();
    let has_craft_input = workspace.master_prompt_has_text || attachment_count > 0;
    let craft_error = workspace.master_craft_error.clone();

    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Creation mode switcher: Starter template vs Craft with AI
        .child(render_segmented_switch_with_disabled(
            [
                SegmentedOption::new(
                    "new-master-mode-template",
                    "Starter template",
                    NewMasterMode::Template,
                ),
                SegmentedOption::new(
                    "new-master-mode-ai",
                    "Craft with AI",
                    NewMasterMode::AiPrompt,
                ),
            ],
            mode,
            SegmentedSize::LargeEqual,
            is_loading,
            theme,
            cx,
            |this, next_mode, _, cx| {
                this.set_new_master_mode(next_mode, cx);
                cx.notify();
            },
        ))
        // Master CV name
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child("Master CV name"),
                        )
                        .when(is_ai_mode, |row| {
                            row.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted)
                                    .child("Optional"),
                            )
                        }),
                )
                .child(render_input_box(
                    workspace.master_title_input.clone(),
                    36.0,
                    theme,
                    cx,
                )),
        )
        // Language & template
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Language & template"),
                )
                .child(render_segmented_switch_with_disabled(
                    [
                        SegmentedOption::new(
                            "new-master-lang-en",
                            "English · Classic Serif",
                            CvLanguage::English,
                        ),
                        SegmentedOption::new(
                            "new-master-lang-ar",
                            "العربية · Classic RTL",
                            CvLanguage::Arabic,
                        ),
                    ],
                    selected_lang,
                    SegmentedSize::LargeEqual,
                    is_loading,
                    theme,
                    cx,
                    |this, lang, _, cx| {
                        this.set_new_master_language(lang, cx);
                        cx.notify();
                    },
                )),
        );

    if is_ai_mode {
        // Notes / WhatsApp messages prompt box
        body = body
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.secondary)
                                    .child("Notes, WhatsApp messages, or details"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted)
                                    .child("Roles, education, skills, or courses"),
                            ),
                    )
                    .child(render_multiline_input_box(
                        workspace.master_prompt_input.clone(),
                        112.0,
                        theme,
                        cx,
                    )),
            )
            // Attached photos & certificates strip (single container, hairline rows)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .rounded(px(RADIUS_MD))
                    .bg(theme.input)
                    .border_1()
                    .border_color(theme.border_soft)
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap(px(8.0))
                            .px(px(12.0))
                            .py(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .min_w_0()
                                    .child(render_icon(IconName::Image, 15.0, theme.secondary))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text)
                                            .child("Photos & certificates"),
                                    )
                                    .when(attachment_count > 0, |row| {
                                        row.child(
                                            div()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .rounded(px(RADIUS_SM))
                                                .bg(theme.surface)
                                                .border_1()
                                                .border_color(theme.border)
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.secondary)
                                                .child(format!(
                                                    "{attachment_count} / {MAX_CRAFT_IMAGES}"
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when(attachment_count > 0, |row| {
                                        row.child(render_button(
                                            "clear-craft-photos-btn",
                                            "Clear",
                                            None,
                                            ButtonVariant::Ghost,
                                            is_loading,
                                            theme,
                                            cx.listener(|this, _, _, cx| {
                                                this.clear_master_prompt_attachments();
                                                cx.notify();
                                            }),
                                        ))
                                    })
                                    .child(render_button(
                                        "attach-craft-photos-btn",
                                        "Attach photos",
                                        Some(IconName::Plus),
                                        ButtonVariant::Secondary,
                                        is_loading || attachment_count >= MAX_CRAFT_IMAGES,
                                        theme,
                                        cx.listener(|this, _, _, cx| {
                                            this.attach_master_prompt_images(cx);
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .when(attachment_count == 0, |box_el| {
                        box_el.child(
                            div()
                                .px(px(12.0))
                                .pb(px(10.0))
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(theme.muted)
                                .child("Attach PNG, JPG, or WebP photos of certificates, diplomas, badges, or chat screenshots (up to 8 photos, 10 MB each)."),
                        )
                    })
                    .when(attachment_count > 0, |box_el| {
                        box_el.child(
                            div()
                                .flex()
                                .flex_col()
                                .border_t_1()
                                .border_color(theme.border_soft)
                                .children(workspace.master_prompt_attachments.iter().enumerate().map(
                                    |(idx, item)| {
                                        let item_id = item.id;
                                        let name = item.attachment.file_name.clone();
                                        let size_label =
                                            format_attachment_size(item.attachment.size_bytes);
                                        let is_last = idx + 1 == attachment_count;
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(10.0))
                                            .px(px(12.0))
                                            .py(px(6.0))
                                            .when(!is_last, |row| {
                                                row.border_b_1().border_color(theme.border_soft)
                                            })
                                            .hover(|s| s.bg(theme.hover))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(render_icon(
                                                        IconName::Image,
                                                        13.0,
                                                        theme.secondary,
                                                    ))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_size(px(12.0))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(theme.text)
                                                            .truncate()
                                                            .child(name),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_size(px(11.0))
                                                            .text_color(theme.muted)
                                                            .child(size_label),
                                                    ),
                                            )
                                            .child(render_icon_button(
                                                format!("remove-craft-photo-{item_id}"),
                                                IconName::Close,
                                                "Remove photo",
                                                is_loading,
                                                theme,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.remove_master_prompt_attachment(item_id);
                                                    cx.notify();
                                                }),
                                            ))
                                    },
                                )),
                        )
                    }),
            )
            // AI provider readiness strip
            .child(if ai_configured {
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.input)
                    .border_1()
                    .border_color(theme.border_soft)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(render_icon(IconName::Sparkles, 14.0, theme.accent_icon))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .text_color(theme.secondary)
                                    .truncate()
                                    .child(format!("Using {provider_name} · {model_label}")),
                            ),
                    )
                    .child(render_button(
                        "craft-ai-settings-btn",
                        "Settings",
                        Some(IconName::Settings),
                        ButtonVariant::Ghost,
                        is_loading,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.close_dialog();
                            this.navigate_to(WorkspaceViewPage::Settings, cx);
                            cx.notify();
                        }),
                    ))
            } else {
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(10.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.del_bg)
                    .border_1()
                    .border_color(theme.accent_border)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(theme.del_text)
                            .child("Connect ChatGPT or add a Google Gemini API key in Settings to craft a CV with AI."),
                    )
                    .child(render_button(
                        "craft-open-settings-btn",
                        "Open Settings",
                        Some(IconName::Settings),
                        ButtonVariant::Secondary,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.close_dialog();
                            this.navigate_to(WorkspaceViewPage::Settings, cx);
                            cx.notify();
                        }),
                    ))
            })
            // Live progress indicator while crafting
            .when(is_loading, |el| {
                el.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.accent_soft)
                        .border_1()
                        .border_color(theme.accent_border)
                        .child(render_icon(IconName::Sparkles, 15.0, theme.accent_icon))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.accent_text)
                                .child(if attachment_count > 0 {
                                    format!(
                                        "Crafting your master CV with {provider_name} ({model_label}) and reading {attachment_count} attached {}…",
                                        if attachment_count == 1 { "photo" } else { "photos" }
                                    )
                                } else {
                                    format!(
                                        "Crafting your master CV with {provider_name} ({model_label})…"
                                    )
                                }),
                        ),
                )
            })
            // Inline recoverable error banner
            .when_some(craft_error, |el, err_msg| {
                let show_settings_cta = crate::ai::is_ai_limit_error(&err_msg)
                    || err_msg.contains("Settings")
                    || err_msg.contains("reauthorize");
                el.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(10.0))
                        .p(px(12.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.del_bg)
                        .border_1()
                        .border_color(theme.accent_border)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(theme.del_text)
                                .child(err_msg),
                        )
                        .when(show_settings_cta, |row| {
                            row.child(render_button(
                                "craft-error-settings-btn",
                                "Open Settings",
                                Some(IconName::Settings),
                                ButtonVariant::Secondary,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.close_dialog();
                                    this.navigate_to(WorkspaceViewPage::Settings, cx);
                                    cx.notify();
                                }),
                            ))
                        }),
                )
            })
            // Zero-Trust privacy disclosure
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .p(px(12.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.input)
                    .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                        IconName::Shield,
                        16.0,
                        theme.accent_icon,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(theme.secondary)
                            .child(if attachment_count > 0 {
                                "Stray emails, phone numbers, and URLs are scrubbed from notes before sending. Attached photos are sent directly to your selected AI provider; avoid uploading IDs or private documents. Contact details stay local in Personal info."
                            } else {
                                "Stray emails, phone numbers, and URLs are scrubbed from notes before sending to AI. Personal contact details stay local in Personal info."
                            }),
                    ),
            )
            // Footer buttons (Craft with AI)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(6.0))
                    .child(render_button(
                        "cancel-master-btn",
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
                        "craft-master-btn",
                        if is_loading {
                            "Crafting CV…"
                        } else {
                            "Craft master CV"
                        },
                        Some(if is_loading {
                            IconName::Refresh
                        } else {
                            IconName::Sparkles
                        }),
                        ButtonVariant::Primary,
                        is_loading || !ai_configured || !has_craft_input,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.craft_master_from_prompt(cx);
                            cx.notify();
                        }),
                    )),
            );
    } else {
        body = body
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .p(px(12.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.input)
                    .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                        IconName::Shield,
                        16.0,
                        theme.accent_icon,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(theme.secondary)
                            .child("Your master CV stays protected — AI edits require your approval, with automatic recovery snapshots."),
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
                        "cancel-master-btn",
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
                        "submit-master-btn",
                        "Create master CV",
                        Some(IconName::Plus),
                        ButtonVariant::Primary,
                        false,
                        theme,
                        cx.listener(move |this, _, _, cx| {
                            this.create_master_from_dialog(cx);
                            cx.notify();
                        }),
                    )),
            );
    }

    let modal_desc = if is_ai_mode {
        "Paste notes or WhatsApp messages and attach certificate photos to build a structured master CV."
    } else {
        "Build a complete career record. Tailored variations will branch from this source."
    };

    modal_frame(
        workspace,
        "Create a master CV",
        Some(modal_desc),
        is_ai_mode,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_translate_cv_modal(
    workspace: &WorkspaceView,
    source_doc_id: DocumentId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let Some(source_doc) = workspace.find_document(source_doc_id) else {
        return modal_frame(
            workspace,
            "Translate CV with AI",
            None,
            false,
            theme,
            cx,
            render_empty_state(
                IconName::Languages,
                "Source CV unavailable",
                "Select a CV from your library and try again.",
                theme,
            ),
        );
    };

    let source_title = source_doc.title.clone();
    let source_lang = source_doc.body.language;
    let source_sections = source_doc.body.sections.len();
    let parent_title = source_doc
        .parent_id
        .and_then(|pid| workspace.find_document(pid))
        .map(|p| p.title.clone());
    let target_lang = workspace.translate_target_language;
    let destination = workspace.translate_destination;
    let is_loading = workspace.translate_loading;
    let ai_configured = workspace.is_ai_configured();
    let provider_name = workspace.active_provider_name();
    let model_label = workspace.active_model_display_name();
    let translate_error = workspace.translate_error.clone();

    let destination_hint = match destination {
        TranslateDestination::Variation => {
            if let Some(parent) = parent_title {
                format!(
                    "Saves as a linked variation under \"{parent}\" with your original CV untouched."
                )
            } else {
                format!(
                    "Saves as a linked variation under \"{source_title}\" so your original master CV stays unchanged."
                )
            }
        }
        TranslateDestination::NewMaster => format!(
            "Saves as a standalone {} master CV that you can edit independently or branch future variations from.",
            target_lang.display_name()
        ),
    };

    let primary_cta_label = if is_loading {
        "Translating CV…"
    } else {
        match destination {
            TranslateDestination::Variation => "Translate as variation",
            TranslateDestination::NewMaster => "Translate as master CV",
        }
    };

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Source -> Target summary strip
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .overflow_hidden()
                        .child(render_icon(IconName::File, 15.0, theme.accent_icon))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .truncate()
                                .child(source_title),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_pill_badge(
                            source_lang.display_name(),
                            BadgeShape::Tag,
                            theme.surface,
                            theme.secondary,
                            theme.border,
                        ))
                        .child(render_icon(IconName::Arrow, 12.0, theme.muted))
                        .child(render_pill_badge(
                            target_lang.display_name(),
                            BadgeShape::Tag,
                            theme.accent_soft,
                            theme.accent_text,
                            theme.accent_border,
                        )),
                ),
        )
        // Target language switch
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Target language & template"),
                )
                .child(render_segmented_switch_with_disabled(
                    [
                        SegmentedOption::new(
                            "translate-lang-en",
                            "English · Classic Serif",
                            CvLanguage::English,
                        ),
                        SegmentedOption::new(
                            "translate-lang-ar",
                            "العربية · Classic RTL",
                            CvLanguage::Arabic,
                        ),
                    ],
                    target_lang,
                    SegmentedSize::LargeEqual,
                    is_loading,
                    theme,
                    cx,
                    |this, lang, _, cx| {
                        this.set_translate_target_language(lang, cx);
                        cx.notify();
                    },
                )),
        )
        // Destination switch: Variation vs New Master CV
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Save translated CV as"),
                )
                .child(render_segmented_switch_with_disabled(
                    [
                        SegmentedOption::new(
                            "translate-dest-variation",
                            "Variation",
                            TranslateDestination::Variation,
                        ),
                        SegmentedOption::new(
                            "translate-dest-master",
                            "New master CV",
                            TranslateDestination::NewMaster,
                        ),
                    ],
                    destination,
                    SegmentedSize::LargeEqual,
                    is_loading,
                    theme,
                    cx,
                    |this, dest, _, cx| {
                        this.set_translate_destination(dest);
                        cx.notify();
                    },
                ))
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(theme.muted)
                        .child(destination_hint),
                ),
        )
        // Translated CV name
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child("New CV title"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted)
                                .child("Optional"),
                        ),
                )
                .child(render_input_box(
                    workspace.translate_title_input.clone(),
                    36.0,
                    theme,
                    cx,
                )),
        )
        // Optional translation style note
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child("Translation instructions"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted)
                                .child("Optional"),
                        ),
                )
                .child(render_input_box(
                    workspace.translate_notes_input.clone(),
                    36.0,
                    theme,
                    cx,
                )),
        )
        // AI provider readiness strip
        .child(if ai_configured {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.input)
                .border_1()
                .border_color(theme.border_soft)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_icon(IconName::Sparkles, 14.0, theme.accent_icon))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(theme.secondary)
                                .truncate()
                                .child(format!("Using {provider_name} · {model_label}")),
                        ),
                )
                .child(render_button(
                    "translate-ai-settings-btn",
                    "Settings",
                    Some(IconName::Settings),
                    ButtonVariant::Ghost,
                    is_loading,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        this.navigate_to(WorkspaceViewPage::Settings, cx);
                        cx.notify();
                    }),
                ))
        } else {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(10.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.del_bg)
                .border_1()
                .border_color(theme.accent_border)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .text_size(px(12.0))
                        .line_height(px(17.0))
                        .text_color(theme.del_text)
                        .child("Connect ChatGPT or add a Google Gemini API key in Settings to translate CVs with AI."),
                )
                .child(render_button(
                    "translate-open-settings-btn",
                    "Open Settings",
                    Some(IconName::Settings),
                    ButtonVariant::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        this.navigate_to(WorkspaceViewPage::Settings, cx);
                        cx.notify();
                    }),
                ))
        })
        // Live progress banner while translating
        .when(is_loading, |el| {
            el.child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.accent_soft)
                    .border_1()
                    .border_color(theme.accent_border)
                    .child(render_icon(IconName::Languages, 15.0, theme.accent_icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent_text)
                            .child(format!(
                                "Translating {source_sections} {} to {} with {provider_name} ({model_label})…",
                                if source_sections == 1 {
                                    "section"
                                } else {
                                    "sections"
                                },
                                target_lang.display_name()
                            )),
                    ),
            )
        })
        // Inline recoverable error banner
        .when_some(translate_error, |el, err_msg| {
            let show_settings_cta = crate::ai::is_ai_limit_error(&err_msg)
                || err_msg.contains("Settings")
                || err_msg.contains("reauthorize");
            el.child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_start()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(10.0))
                    .p(px(12.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.del_bg)
                    .border_1()
                    .border_color(theme.accent_border)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(theme.del_text)
                            .child(err_msg),
                    )
                    .when(show_settings_cta, |row| {
                        row.child(render_button(
                            "translate-error-settings-btn",
                            "Open Settings",
                            Some(IconName::Settings),
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.close_dialog();
                                this.navigate_to(WorkspaceViewPage::Settings, cx);
                                cx.notify();
                            }),
                        ))
                    }),
            )
        })
        // Zero-Trust privacy disclosure
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(10.0))
                .p(px(12.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.input)
                .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                    IconName::Shield,
                    16.0,
                    theme.accent_icon,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .line_height(px(17.0))
                        .text_color(theme.secondary)
                        .child("Your personal contact details stay strictly local and are copied directly onto the translated CV. Any stray PII in the CV body is scrubbed before sending to AI."),
                ),
        )
        // Footer buttons
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .flex_wrap()
                .gap(px(8.0))
                .pt(px(6.0))
                .child(render_button(
                    "cancel-translate-cv-btn",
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
                    "submit-translate-cv-btn",
                    primary_cta_label,
                    Some(if is_loading {
                        IconName::Refresh
                    } else {
                        IconName::Languages
                    }),
                    ButtonVariant::Primary,
                    is_loading || !ai_configured || source_sections == 0,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.submit_translate_cv_dialog(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Translate CV with AI",
        Some("Translate every section between English and Arabic while keeping structure and dates intact."),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_new_variation_modal(
    workspace: &WorkspaceView,
    root_id: DocumentId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let roots: Vec<&CvDocument> = workspace
        .documents
        .iter()
        .filter(|d| d.parent_id.is_none())
        .collect();
    let skills = workspace.active_skills();
    let ai_configured = workspace.is_ai_configured();
    let active_provider = workspace.active_provider;
    let provider_name = workspace.active_provider_name();
    let selected_model = workspace.active_model_id().to_string();
    let active_model_label = workspace.active_model_display_name();
    let available_models = workspace.available_models.clone();
    let models_loading = workspace.models_loading;

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        // Source Master selector pills
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Source master CV"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(roots.iter().map(|root| {
                            let rid = root.id;
                            let is_sel = root.id == root_id;
                            div()
                                .id(el_id(format!("wizard-root-{}", root.id)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(if is_sel {
                                    theme.accent_soft
                                } else {
                                    theme.input
                                })
                                .border_1()
                                .border_color(if is_sel {
                                    theme.accent_border
                                } else {
                                    theme.border_control
                                })
                                .hover(|s| s.border_color(theme.accent_border))
                                .text_size(px(13.0))
                                .font_weight(if is_sel {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_sel {
                                    theme.accent_text
                                } else {
                                    theme.text
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.select_variation_root(rid);
                                    cx.notify();
                                }))
                                .child(render_icon(
                                    IconName::Shield,
                                    12.0,
                                    if is_sel { theme.accent_icon } else { theme.muted },
                                ))
                                .child(root.title.clone())
                        })),
                ),
        )
        // Company & Role pair
        .child(
            div()
                .flex()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child("Company"),
                        )
                        .child(render_input_box(
                            workspace.variation_company_input.clone(),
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
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child("Target role"),
                        )
                        .child(render_input_box(
                            workspace.variation_role_input.clone(),
                            34.0,
                            theme,
                            cx,
                        )),
                ),
        )
        // Job description
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Job description"),
                )
                .child(render_multiline_input_box(
                    workspace.variation_jd_input.clone(),
                    120.0,
                    theme,
                    cx,
                )),
        )
        // Skills checkboxes
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Skills to apply"),
                )
                .when(skills.is_empty(), |col| {
                    col.child(
                        div()
                            .p(px(8.0))
                            .rounded(px(4.0))
                            .bg(theme.input)
                            .text_size(px(12.0))
                            .text_color(theme.muted)
                            .child("No AI skills installed. Add or restore skills in the AI skills tab."),
                    )
                })
                .when(!skills.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(skills.iter().map(|skill| {
                                let skill_id = skill.id.clone();
                                let is_selected = workspace.variation_skills.contains(&skill.id);
                                render_selectable_pill(
                                    format!("wizard-skill-{}", skill.id),
                                    skill.name.clone(),
                                    Some(if is_selected {
                                        IconName::Check
                                    } else {
                                        IconName::Sparkles
                                    }),
                                    is_selected,
                                    theme,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_variation_skill(&skill_id);
                                        cx.notify();
                                    }),
                                )
                            })),
                    )
                }),
        )
        // ChatGPT Model Selector (when signed in with ChatGPT plan usage enabled)
        .when(ai_configured, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.secondary)
                                            .child(match active_provider {
                                                AiProviderKind::ChatGpt => "ChatGPT model",
                                                AiProviderKind::GeminiApi => "Gemini model",
                                            }),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(theme.input)
                                            .border_1()
                                            .border_color(theme.border_soft)
                                            .text_size(px(11.0))
                                            .text_color(theme.muted)
                                            .child(format!("Using {provider_name}")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(theme.muted)
                                            .child(if models_loading && available_models.is_empty() {
                                                "Loading available models…".to_string()
                                            } else {
                                                selected_model.clone()
                                            }),
                                    )
                                    .when(active_provider == AiProviderKind::ChatGpt, |row| {
                                        row.child(render_button(
                                            "wizard-manage-usage-btn",
                                            "Manage usage",
                                            None,
                                            ButtonVariant::Ghost,
                                            false,
                                            theme,
                                            cx.listener(|this, _, _, cx| {
                                                this.open_chatgpt_usage_settings();
                                                cx.notify();
                                            }),
                                        ))
                                    }),
                            ),
                    )
                    .when(!available_models.is_empty(), |col| {
                        let model_count = available_models.len();
                        col.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id("wizard-models-list")
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(6.0))
                                        .p(px(6.0))
                                        .rounded(px(RADIUS_MD))
                                        .bg(theme.surface_soft)
                                        .border_1()
                                        .border_color(theme.border_soft)
                                        .max_h(px(120.0))
                                        .overflow_y_scroll()
                                        .children(available_models.iter().map(|model| {
                                            let model_id = model.id.clone();
                                            let is_selected = model.id == selected_model;
                                            div()
                                                .id(el_id(format!("wizard-model-{}", model.id)))
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(px(4.0))
                                                .bg(if is_selected {
                                                    theme.accent_soft
                                                } else {
                                                    theme.input
                                                })
                                                .border_1()
                                                .border_color(if is_selected {
                                                    theme.accent_border
                                                } else {
                                                    theme.border_control
                                                })
                                                .hover(|s| s.border_color(theme.accent_border))
                                                .text_size(px(12.0))
                                                .font_weight(if is_selected {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if is_selected {
                                                    theme.accent_text
                                                } else {
                                                    theme.secondary
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.select_model(&model_id, false, cx);
                                                    cx.notify();
                                                }))
                                                .when(is_selected, |pill| {
                                                    pill.child(render_icon(
                                                        IconName::Check,
                                                        11.0,
                                                        theme.accent_icon,
                                                    ))
                                                })
                                                .child(model.display_name.clone())
                                        })),
                                )
                                .when(model_count > 6, |wrap| {
                                    wrap.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(theme.muted)
                                            .child(format!(
                                                "Showing {model_count} models — scroll box to view all"
                                            )),
                                    )
                                }),
                        )
                    }),
            )
        })
        // Note
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(8.0))
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .child(
                    div()
                        .flex_shrink_0()
                        .pt(px(1.5))
                        .child(render_icon(
                            if ai_configured {
                                IconName::Sparkles
                            } else {
                                IconName::Lock
                            },
                            15.0,
                            theme.accent_icon,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .line_height(px(17.0))
                        .text_color(theme.secondary)
                        .child(if ai_configured {
                            format!(
                                "Branches an independent variation and streams zero-trust proposals from {provider_name} ({active_model_label}) using your selected skills."
                            )
                        } else {
                            "No AI provider is configured yet — this will branch a manual copy. Connect ChatGPT or Google Gemini API in Settings anytime to run AI tailoring.".to_string()
                        }),
                ),
        )
        // Buttons
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(6.0))
                .child(render_button(
                    "cancel-var-btn",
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
                    "submit-var-btn",
                    if ai_configured {
                        "Create & tailor with AI"
                    } else {
                        "Create variation"
                    },
                    Some(if ai_configured {
                        IconName::Sparkles
                    } else {
                        IconName::Branch
                    }),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.create_variation_from_dialog(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "A CV for your next opportunity",
        Some("Start from a master. Make it relevant. Keep the original intact."),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_compare_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let Some(doc) = workspace.active_document() else {
        return modal_frame(
            workspace,
            "Compare with master",
            None,
            false,
            theme,
            cx,
            render_empty_state(
                IconName::Branch,
                "No CV selected",
                "Select a variation from CV library to compare it with its master.",
                theme,
            ),
        );
    };
    let changes = workspace.calculate_lineage_changes();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .when(changes.is_empty(), |el| {
            el.child(render_empty_state(
                IconName::Branch,
                "No differences yet",
                "This variation currently matches its source. Edits will appear here as you make them.",
                theme,
            ))
        })
        .when(!changes.is_empty(), |el| {
            let mut list = div().flex().flex_col().gap(px(12.0));
            for change in &changes {
                let (badge_label, badge_bg, badge_fg) = match change.change_kind {
                    ChangeKind::Added => ("ADDED", theme.add_bg, theme.add_text),
                    ChangeKind::Removed => ("REMOVED", theme.del_bg, theme.del_text),
                    ChangeKind::Modified => ("MODIFIED", theme.accent_soft, theme.accent_text),
                    ChangeKind::Disabled => ("HIDDEN", theme.del_bg, theme.del_text),
                    ChangeKind::Enabled => ("SHOWN", theme.add_bg, theme.add_text),
                    ChangeKind::Reordered => ("REORDERED", theme.input, theme.secondary),
                };

                let mut card = div()
                    .flex()
                    .flex_col()
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.input)
                    .border_1()
                    .border_color(theme.border_soft)
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(change.location.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(badge_bg)
                                    .text_color(badge_fg)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(badge_label),
                            ),
                    );

                if !change.text_diff.is_empty() {
                    let mut combined = String::new();
                    let mut highlights = Vec::new();
                    for span in &change.text_diff {
                        let start = combined.len();
                        combined.push_str(&span.text);
                        let end = combined.len();
                        if start < end {
                            match span.kind {
                                DiffSpanKind::Added => highlights.push((
                                    start..end,
                                    HighlightStyle {
                                        color: Some(theme.add_text.into()),
                                        background_color: Some(theme.add_bg.into()),
                                        font_weight: Some(FontWeight::MEDIUM),
                                        ..Default::default()
                                    },
                                )),
                                DiffSpanKind::Removed => highlights.push((
                                    start..end,
                                    HighlightStyle {
                                        color: Some(theme.del_text.into()),
                                        background_color: Some(theme.del_bg.into()),
                                        strikethrough: Some(StrikethroughStyle {
                                            thickness: px(1.0),
                                            color: Some(theme.del_text.into()),
                                        }),
                                        ..Default::default()
                                    },
                                )),
                                DiffSpanKind::Unchanged => {}
                            }
                        }
                    }
                    let styled = if highlights.is_empty() {
                        StyledText::new(combined)
                    } else {
                        StyledText::new(combined).with_highlights(highlights)
                    };
                    let spans_row = div()
                        .w_full()
                        .min_w_0()
                        .p(px(8.0))
                        .rounded(px(4.0))
                        .bg(theme.surface)
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(theme.text)
                        .child(styled);
                    card = card.child(spans_row);
                } else if let Some(parent_t) = &change.parent_text {
                    card = card.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.secondary)
                            .child(parent_t.clone()),
                    );
                } else if let Some(child_t) = &change.child_text {
                    card = card.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text)
                            .child(child_t.clone()),
                    );
                }

                list = list.child(card);
            }
            el.child(list)
        })
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .pt(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(theme.muted)
                        .child(format!(
                            "{} {} tracked via lineage IDs",
                            changes.len(),
                            if changes.len() == 1 {
                                "difference"
                            } else {
                                "differences"
                            }
                        )),
                )
                .child(render_button(
                    "done-compare-btn",
                    "Done",
                    None,
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.close_dialog();
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Compare with master",
        Some(&format!(
            "Changes in {}. Your master record has not been overwritten.",
            doc.title
        )),
        true,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_export_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let Some(doc) = workspace.active_document() else {
        return modal_frame(
            workspace,
            "Export your CV",
            None,
            false,
            theme,
            cx,
            render_empty_state(
                IconName::File,
                "No CV selected",
                "Select a CV from CV library before exporting.",
                theme,
            ),
        );
    };

    let format = workspace.export_format;
    let is_pdf = format == ExportFormat::Pdf;
    let is_docx = format == ExportFormat::Docx;
    let filename = if is_pdf {
        exporter::export_filename(doc)
    } else {
        exporter::export_docx_filename(doc)
    };

    let render_format_option = |id: &'static str,
                                title: &'static str,
                                subtitle: &'static str,
                                selected: bool,
                                target: ExportFormat,
                                cx: &mut Context<WorkspaceView>| {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .p(px(12.0))
            .rounded(px(6.0))
            .bg(if selected {
                theme.accent_soft
            } else {
                theme.input
            })
            .border_1()
            .border_color(if selected {
                theme.accent_border
            } else {
                theme.border_control
            })
            .hover(|s| s.border_color(theme.accent_border))
            .active(|s| s.opacity(0.9))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_export_format(target);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if selected {
                                theme.accent_text
                            } else {
                                theme.text
                            })
                            .child(title),
                    )
                    .when(selected, |el| {
                        el.child(render_icon(IconName::Check, 13.0, theme.accent_icon))
                    }),
            )
            .child(
                div()
                    .text_size(px(TEXT_SM))
                    .line_height(px(16.0))
                    .text_color(theme.secondary)
                    .child(subtitle),
            )
    };

    let template_name = match doc.body.language {
        CvLanguage::English => "Classic Serif",
        CvLanguage::Arabic => "Classic RTL",
    };

    let body = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(14.0))
                .p(px(14.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.input)
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(40.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.surface)
                        .child(render_icon(IconName::File, 22.0, theme.accent_icon)),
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
                                .w_full()
                                .truncate()
                                .text_size(px(TEXT_MD))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(doc.title.clone()),
                        )
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_size(px(TEXT_SM))
                                .text_color(theme.secondary)
                                .child(format!("A4 · {template_name} · {filename}")),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("Export format"),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .gap(px(10.0))
                        .child(render_format_option(
                            "export-format-pdf",
                            "PDF (.pdf)",
                            "Print-ready A4 layout via Typst",
                            is_pdf,
                            ExportFormat::Pdf,
                            cx,
                        ))
                        .child(render_format_option(
                            "export-format-docx",
                            "Word (.docx)",
                            "Editable document, same A4 layout",
                            is_docx,
                            ExportFormat::Docx,
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .text_size(px(TEXT_SM))
                .line_height(px(18.0))
                .text_color(theme.secondary)
                .child(if is_pdf {
                    format!("Compiles your CV with the embedded Typst engine using the {template_name} A4 layout.")
                } else {
                    format!("Generates an editable Word (.docx) document formatted to match the {template_name} A4 PDF layout.")
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(8.0))
                .child(render_button(
                    "cancel-export-btn",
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
                    "confirm-export-btn",
                    if workspace.is_exporting {
                        "Exporting…"
                    } else if is_pdf {
                        "Save PDF"
                    } else {
                        "Save DOCX"
                    },
                    Some(IconName::Download),
                    ButtonVariant::Primary,
                    workspace.is_exporting,
                    theme,
                    cx.listener(|this, _, window, cx| {
                        this.execute_export(window, cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Export your CV",
        Some("Save your CV as a print-ready PDF or an editable Word document."),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_promote_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let Some(doc) = workspace.active_document() else {
        return modal_frame(
            workspace,
            "Promote to Master CV",
            None,
            false,
            theme,
            cx,
            render_empty_state(
                IconName::Shield,
                "No CV selected",
                "Select a variation from CV library first.",
                theme,
            ),
        );
    };
    let parent = doc.parent_id.and_then(|pid| workspace.find_document(pid));
    let promote_target = workspace.describe_promote_target();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(14.0))
                .rounded(px(6.0))
                .bg(theme.input)
                .child(div().flex_shrink_0().child(render_icon(
                    IconName::Shield,
                    20.0,
                    theme.accent_icon,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted)
                                .child("DESTINATION MASTER"),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(
                                    parent
                                        .map(|p| p.title.clone())
                                        .unwrap_or_else(|| "Master CV".to_string()),
                                ),
                        ),
                ),
        )
        .when_some(promote_target, |el, desc| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.surface_soft)
                    .border_1()
                    .border_color(theme.border_soft)
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted)
                            .child("ITEM TO PROMOTE"),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .text_color(theme.text)
                            .child(desc),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(10.0))
                .child(render_button(
                    "cancel-promote-btn",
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
                    "confirm-promote-btn",
                    "Promote item",
                    Some(IconName::Up),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.execute_promote(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Promote to master CV?",
        Some(
            "Only the selected item will be copied or updated in your master career record. Other variation changes stay separate.",
        ),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_rename_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.secondary)
                        .child("CV name"),
                )
                .child(render_input_box(
                    workspace.rename_title_input.clone(),
                    34.0,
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
                .pt(px(10.0))
                .child(render_button(
                    "cancel-rename-btn",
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
                    "confirm-rename-btn",
                    "Save name",
                    Some(IconName::Check),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.save_rename(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(workspace, "Rename CV", None, false, theme, cx, body)
}

pub(super) fn render_confirm_delete_cv_modal(
    workspace: &WorkspaceView,
    doc_id: DocumentId,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let Some(doc) = workspace.find_document(doc_id) else {
        return modal_frame(
            workspace,
            "Delete CV",
            None,
            false,
            theme,
            cx,
            render_empty_state(
                IconName::Trash,
                "CV not found",
                "This CV may have already been removed.",
                theme,
            ),
        );
    };

    let is_variation = doc.parent_id.is_some();
    let child_count = workspace
        .documents
        .iter()
        .filter(|d| d.parent_id == Some(doc_id))
        .count();

    let warning_text = if is_variation {
        "This tailored variation and its local snapshots will be permanently deleted. Your Master CV will remain untouched."
            .to_string()
    } else if child_count > 0 {
        format!(
            "This Master CV has {child_count} linked {}. Deleting it will permanently remove the master, all linked {}, and their recovery snapshots from local SQLite.",
            if child_count == 1 {
                "variation"
            } else {
                "variations"
            },
            if child_count == 1 {
                "variation"
            } else {
                "variations"
            }
        )
    } else {
        "This Master CV and its recovery snapshots will be permanently deleted from your local SQLite workspace."
            .to_string()
    };

    let confirm_label = if child_count > 0 {
        format!(
            "Delete master & {child_count} {}",
            if child_count == 1 {
                "variation"
            } else {
                "variations"
            }
        )
    } else if is_variation {
        "Delete variation".to_string()
    } else {
        "Delete master CV".to_string()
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
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(doc.title.clone()),
                        )
                        .child(div().text_size(px(12.0)).text_color(theme.secondary).child(
                            if is_variation {
                                "Tailored variation".to_string()
                            } else {
                                format!(
                                    "Master CV · {} {} · {} {}",
                                    doc.body.sections.len(),
                                    if doc.body.sections.len() == 1 {
                                        "section"
                                    } else {
                                        "sections"
                                    },
                                    child_count,
                                    if child_count == 1 {
                                        "variation"
                                    } else {
                                        "variations"
                                    }
                                )
                            },
                        )),
                ),
        )
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(18.5))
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
                    "cancel-delete-cv-btn",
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
                    "confirm-delete-cv-btn",
                    confirm_label,
                    Some(IconName::Trash),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.delete_document(doc_id, cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        if is_variation {
            "Delete variation?"
        } else {
            "Delete master CV?"
        },
        Some("This action cannot be undone."),
        false,
        theme,
        cx,
        body,
    )
}

pub(super) fn render_confirm_reset_app_modal(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let doc_count = workspace.documents.len();
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .p(px(14.0))
                .rounded(px(6.0))
                .bg(theme.del_bg)
                .border_1()
                .border_color(theme.del_text)
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.0))
                        .rounded(px(6.0))
                        .bg(theme.surface)
                        .child(render_icon(IconName::Trash, 17.0, theme.del_text)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.del_text)
                                .child("Everything in VanguardCV will be permanently deleted"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(17.5))
                                .text_color(theme.text)
                                .child(format!(
                                    "This will delete all {} saved {}, variations, recovery snapshots, saved job search keywords, workspace settings, custom AI skills, and your ChatGPT sign-in & Gemini API key.",
                                    doc_count,
                                    if doc_count == 1 { "CV" } else { "CVs" }
                                )),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(theme.secondary)
                .child("Only the bundled default AI skills will be restored and kept. Your CV library will start completely empty. Export a .vanguard archive first if you want a backup."),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(6.0))
                .child(render_button(
                    "cancel-reset-app-btn",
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
                    "confirm-reset-app-btn",
                    "Yes, reset everything",
                    Some(IconName::Trash),
                    ButtonVariant::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.reset_application_all(cx);
                        cx.notify();
                    }),
                )),
        );

    modal_frame(
        workspace,
        "Reset application?",
        Some("This factory reset cannot be undone."),
        false,
        theme,
        cx,
        body,
    )
}
