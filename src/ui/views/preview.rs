use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::contracts::{
    ContactFieldKey, CvDocument, CvLanguage, CvSection, SectionKind, SkillCategoryItem,
    TimelineEntry,
};
use crate::ui::components::ui::{
    ButtonVariant, IconName, SegmentedOption, SegmentedSize, el_id, render_button,
    render_empty_state, render_icon, render_icon_button, render_segmented_switch,
};
use crate::ui::text_input::TextInput;
use crate::ui::theme::Theme;
use crate::ui::workspace::{
    PreviewEditTarget, PreviewMode, WorkspaceView, WorkspaceViewPage,
    compute_interactive_paper_metrics,
};

pub fn render_preview_view(workspace: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> Div {
    let theme = &workspace.theme;
    let Some(doc) = workspace.active_document() else {
        return div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(720.0))
            .mx_auto()
            .px(workspace.page_padding_x())
            .pt(px(48.0))
            .gap(px(16.0))
            .items_center()
            .child(render_empty_state(
                IconName::File,
                "No CV selected",
                "Open a CV from CV library to preview, edit on page, or export as PDF or DOCX.",
                theme,
            ))
            .child(render_button(
                "preview-empty-go-library",
                "Go to CV library",
                Some(IconName::Folder),
                ButtonVariant::Primary,
                false,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Library, cx);
                    cx.notify();
                }),
            ));
    };
    let zoom = workspace.preview_zoom;
    let preview_mode = workspace.preview_mode;
    let page_count = workspace.rendered_images.len();
    let is_rendering = workspace.is_rendering_pdf;
    let is_exporting = workspace.is_exporting;
    let pad_x = workspace.page_padding_x();
    let container_w = workspace.content_width().min(1248.0);
    let avail_paper_w = (container_w - f32::from(pad_x) * 2.0 - 48.0).clamp(280.0, 1120.0);

    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .max_w(px(1248.0))
        .mx_auto()
        .px(pad_x)
        .pt(px(28.0))
        .pb(px(72.0))
        .gap(px(18.0))
        // Page heading
        .child(
            div()
                .flex()
                .w_full()
                .min_w_0()
                .when(workspace.content_width() < 640.0, |el| el.flex_col())
                .when(workspace.content_width() >= 640.0, |el| {
                    el.flex_row().items_start().justify_between()
                })
                .gap(px(12.0))
                .child(
                    div()
                        .when(workspace.content_width() >= 640.0, |el| el.flex_1())
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(24.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child("PDF preview"),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme.secondary)
                                .child(doc.title.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(render_preview_mode_switch(
                            preview_mode,
                            "full-preview-mode",
                            false,
                            theme,
                            cx,
                        ))
                        .child(render_segmented_switch(
                            [
                                SegmentedOption::new(
                                    "preview-lang-en",
                                    "English",
                                    CvLanguage::English,
                                ),
                                SegmentedOption::new(
                                    "preview-lang-ar",
                                    "العربية",
                                    CvLanguage::Arabic,
                                ),
                            ],
                            doc.body.language,
                            SegmentedSize::Medium,
                            theme,
                            cx,
                            |this, lang, _, cx| {
                                this.set_active_document_language(lang, cx);
                                cx.notify();
                            },
                        ))
                        .child(render_button(
                            "preview-refresh-btn",
                            if is_rendering {
                                "Rendering…"
                            } else {
                                "Refresh PDF"
                            },
                            Some(IconName::Sparkles),
                            ButtonVariant::Ghost,
                            is_rendering,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.commit_preview_inline_edit(cx);
                                this.flush_pending_now();
                                this.trigger_pdf_preview_render(cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "preview-back-btn",
                            "Back to editor",
                            Some(IconName::Edit),
                            ButtonVariant::Secondary,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.navigate_to(WorkspaceViewPage::Editor, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "preview-export-btn",
                            if is_exporting {
                                "Exporting…"
                            } else {
                                "Export"
                            },
                            Some(IconName::Download),
                            ButtonVariant::Primary,
                            is_exporting,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.commit_preview_inline_edit(cx);
                                this.open_export_dialog();
                                cx.notify();
                            }),
                        )),
                ),
        )
        // Page overflow warning (when Typst produces > 1 page)
        .when(page_count > 1, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.del_bg)
                    .border_1()
                    .border_color(theme.del_text)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.0))
                            .flex()
                            .items_start()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .pt(px(2.0))
                                    .child(render_icon(IconName::File, 16.0, theme.del_text)),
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
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.del_text)
                                            .child(format!(
                                                "CV spans {page_count} pages (exceeds 1-page target)"
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(theme.secondary)
                                            .child("Enable the Page Compressor AI skill or trim lower-priority bullets directly on the page."),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(render_button(
                                "overflow-compress-btn",
                                if workspace.ai_state.is_running {
                                    "Compressing…"
                                } else if doc.parent_id.is_some() {
                                    "Run Page Compressor"
                                } else {
                                    "Compress via variation"
                                },
                                Some(IconName::Sparkles),
                                ButtonVariant::Primary,
                                workspace.ai_state.is_running,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.commit_preview_inline_edit(cx);
                                    this.run_page_compressor(cx);
                                    cx.notify();
                                }),
                            ))
                            .child(render_button(
                                "overflow-go-editor-btn",
                                "Trim in editor",
                                Some(IconName::Edit),
                                ButtonVariant::Secondary,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.navigate_to(WorkspaceViewPage::Editor, cx);
                                    cx.notify();
                                }),
                            )),
                    ),
            )
        })
        // Typst error banner (if compilation failed)
        .when_some(workspace.preview_error.clone(), |el, err| {
            el.child(
                div()
                    .flex()
                    .items_start()
                    .min_w_0()
                    .gap(px(10.0))
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.del_bg)
                    .border_1()
                    .border_color(theme.del_text)
                    .child(
                        div()
                            .flex_shrink_0()
                            .pt(px(2.0))
                            .child(render_icon(IconName::Shield, 16.0, theme.del_text)),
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
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.del_text)
                                    .child("Typst preview fallback active"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.secondary)
                                    .child(err),
                            ),
                    ),
            )
        })
        // Preview toolbar
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(10.0))
                .p(px(12.0))
                .rounded(px(6.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.0))
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .text_color(theme.text)
                        .child(div().flex_shrink_0().child(render_icon(
                            if preview_mode == PreviewMode::Interactive {
                                IconName::Edit
                            } else {
                                IconName::File
                            },
                            15.0,
                            theme.accent,
                        )))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(doc.body.language.template_label()),
                        )
                        .child(div().text_color(theme.muted).child("·"))
                        .child(div().text_color(theme.secondary).child(
                            if preview_mode == PreviewMode::Interactive {
                                "Click any text on the sheet to edit in place"
                            } else {
                                "A4 Typst print raster"
                            },
                        ))
                        .when(page_count > 0, |el| {
                            el.child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(if page_count == 1 {
                                        theme.add_bg
                                    } else {
                                        theme.del_bg
                                    })
                                    .text_color(if page_count == 1 {
                                        theme.add_text
                                    } else {
                                        theme.del_text
                                    })
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!(
                                        "{page_count} {}",
                                        if page_count == 1 { "page" } else { "pages" }
                                    )),
                            )
                        })
                        .when(is_rendering, |el| {
                            el.child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_soft)
                                    .text_color(theme.accent_text)
                                    .text_size(px(11.0))
                                    .child("Compiling…"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_icon_button(
                            "zoom-out-btn",
                            IconName::Minus,
                            "Zoom out",
                            zoom <= 70,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                if this.preview_zoom > 70 {
                                    this.preview_zoom -= 10;
                                    this.clamp_preview_scroll(false);
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(
                            div()
                                .w(px(46.0))
                                .text_center()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text)
                                .child(format!("{zoom}%")),
                        )
                        .child(render_icon_button(
                            "zoom-in-btn",
                            IconName::Plus,
                            "Zoom in",
                            zoom >= 130,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                if this.preview_zoom < 130 {
                                    this.preview_zoom += 10;
                                    cx.notify();
                                }
                            }),
                        )),
                ),
        )
        // Paper Canvas / Rasterized PDF View
        .child({
            let scale = zoom as f32 / 100.0;
            let max_fit = if preview_mode == PreviewMode::Interactive {
                940.0
            } else {
                750.0
            };
            let base_fit = avail_paper_w.min(max_fit);
            let target_w = (base_fit * scale).max(260.0);
            let target_h = (target_w * std::f32::consts::SQRT_2).round();
            let inner_w = (target_w + 48.0).max(avail_paper_w);
            let is_panning = workspace.preview_pan_state.is_some_and(|p| !p.is_split);
            let h_scroll = workspace.full_preview_scroll.offset();
            let h_max = workspace.full_preview_scroll.max_offset();
            let show_hbar = f32::from(h_max.width) > 1.0;

            div()
                .relative()
                .w_full()
                .min_w_0()
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.border_soft)
                .bg(theme.canvas)
                .overflow_hidden()
                .child(
                    div()
                        .id("preview-paper-canvas")
                        .w_full()
                        .min_w_0()
                        .overflow_x_scroll()
                        .track_scroll(&workspace.full_preview_scroll)
                        .when(show_hbar && !is_panning, |d| d.cursor_grab())
                        .when(is_panning, |d| d.cursor_grabbing())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                this.commit_preview_inline_edit(cx);
                                if f32::from(this.full_preview_scroll.max_offset().width) > 1.0 {
                                    this.begin_preview_pan(false, event.position);
                                    cx.notify();
                                }
                            }),
                        )
                        .on_scroll_wheel(cx.listener(
                            |this, event: &ScrollWheelEvent, _window, cx| {
                                if event.modifiers.shift {
                                    let delta = event.delta.pixel_delta(px(28.0));
                                    if delta.x == px(0.0) && delta.y != px(0.0) {
                                        this.scroll_preview_by(false, delta.y, px(0.0), cx);
                                        cx.stop_propagation();
                                        return;
                                    }
                                }
                                if f32::from(this.full_preview_scroll.max_offset().width) > 1.0
                                    && event.delta.pixel_delta(px(28.0)).x.abs() > px(0.1)
                                {
                                    cx.notify();
                                }
                            },
                        ))
                        .child(
                            div()
                                .w(px(inner_w))
                                .flex_shrink_0()
                                .py(px(24.0))
                                .px(px(24.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(20.0))
                                .when(preview_mode == PreviewMode::Interactive, |el| {
                                    el.child(render_interactive_resume_paper(
                                        workspace, doc, zoom, target_w, false, cx,
                                    ))
                                })
                                .when(
                                    preview_mode == PreviewMode::PdfPrint
                                        && !workspace.rendered_images.is_empty(),
                                    |el| {
                                        let mut list = el;
                                        for img_ref in &workspace.rendered_images {
                                            list = list.child(
                                                div()
                                                    .w(px(target_w))
                                                    .h(px(target_h))
                                                    .flex_shrink_0()
                                                    .rounded(px(3.0))
                                                    .shadow_lg()
                                                    .border_1()
                                                    .border_color(theme.paper_border)
                                                    .overflow_hidden()
                                                    .child(
                                                        img(ImageSource::Render(img_ref.clone()))
                                                            .size_full(),
                                                    ),
                                            );
                                        }
                                        list
                                    },
                                )
                                .when(
                                    preview_mode == PreviewMode::PdfPrint
                                        && workspace.rendered_images.is_empty(),
                                    |el| el.child(render_resume_paper(doc, zoom, target_w, theme)),
                                ),
                        ),
                )
                .when(show_hbar, |el| {
                    let vp_w = f32::from(workspace.full_preview_scroll.bounds().size.width)
                        .max(avail_paper_w);
                    let max_x = f32::from(h_max.width).max(1.0);
                    let track_w = (vp_w - 24.0).max(80.0);
                    let ratio = (vp_w / (vp_w + max_x)).clamp(0.14, 0.92);
                    let thumb_w = (track_w * ratio).max(32.0);
                    let progress = ((-f32::from(h_scroll.x)) / max_x).clamp(0.0, 1.0);
                    let thumb_left = (track_w - thumb_w) * progress;
                    el.child(
                        div()
                            .id("full-preview-hbar")
                            .cursor_pointer()
                            .absolute()
                            .bottom(px(6.0))
                            .left(px(12.0))
                            .right(px(12.0))
                            .h(px(8.0))
                            .rounded(px(4.0))
                            .bg(theme.surface_soft)
                            .border_1()
                            .border_color(theme.border)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                    let bounds = this.full_preview_scroll.bounds();
                                    let rel = (f32::from(event.position.x - bounds.left()) - 12.0)
                                        / (f32::from(bounds.size.width) - 24.0).max(1.0);
                                    let max_w =
                                        f32::from(this.full_preview_scroll.max_offset().width);
                                    let cur = this.full_preview_scroll.offset();
                                    let next_x = px(-(rel.clamp(0.0, 1.0) * max_w));
                                    this.full_preview_scroll.set_offset(point(next_x, cur.y));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .ml(px(thumb_left))
                                    .w(px(thumb_w))
                                    .h_full()
                                    .rounded(px(4.0))
                                    .bg(theme.muted),
                            ),
                    )
                })
        })
        // Footnote
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .flex_wrap()
                .gap(px(6.0))
                .text_size(px(12.0))
                .text_color(theme.muted)
                .child(
                    div()
                        .flex_shrink_0()
                        .child(render_icon(IconName::Lock, 12.0, theme.muted)),
                )
                .child(if preview_mode == PreviewMode::Interactive {
                    "Structured template mode — edit any field in place while margins, dividers, and formatting stay locked."
                } else {
                    "Personal details are combined with your CV only in this local preview."
                }),
        )
}

/// Compact live side-by-side CV preview pane embedded in the CV editor.
pub fn render_live_preview_pane(
    workspace: &WorkspaceView,
    pane_width: f32,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let theme = &workspace.theme;
    let Some(doc) = workspace.active_document() else {
        return div();
    };
    let zoom = workspace.split_preview_zoom;
    let preview_mode = workspace.preview_mode;
    let page_count = workspace.rendered_images.len();
    let is_rendering = workspace.is_rendering_pdf;

    let is_panning = workspace.preview_pan_state.is_some_and(|p| p.is_split);
    let max_paper_fit = if preview_mode == PreviewMode::Interactive {
        732.0
    } else {
        490.0
    };
    let canvas_gutter = if pane_width >= 560.0 { 44.0 } else { 32.0 };
    let base_fit = (pane_width - canvas_gutter).clamp(240.0, max_paper_fit);
    let target_w = (base_fit * (zoom as f32 / 100.0)).max(220.0);
    let target_h = (target_w * std::f32::consts::SQRT_2).round();
    let inner_w = (target_w + canvas_gutter).max(pane_width - 2.0);
    let scroll_offset = workspace.split_preview_scroll.offset();
    let scroll_max = workspace.split_preview_scroll.max_offset();
    let scroll_bounds = workspace.split_preview_scroll.bounds();
    let max_x = f32::from(scroll_max.width);
    let max_y = f32::from(scroll_max.height);
    let show_hbar = max_x > 1.0 || inner_w > pane_width;
    let show_vbar = max_y > 1.0;

    div()
        .w(px(pane_width))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.canvas)
        .overflow_hidden()
        // Pane Header Toolbar
        .child(
            div()
                .flex_shrink_0()
                .w_full()
                .min_w_0()
                .px(px(12.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(theme.border)
                .bg(theme.surface_soft)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .overflow_hidden()
                        .child(render_preview_mode_switch(
                            preview_mode,
                            "split-preview-mode",
                            true,
                            theme,
                            cx,
                        ))
                        .when(is_rendering, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_soft)
                                    .text_color(theme.accent_text)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Compiling…"),
                            )
                        })
                        .when(!is_rendering && page_count > 0, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(if page_count == 1 {
                                        theme.add_bg
                                    } else {
                                        theme.del_bg
                                    })
                                    .text_color(if page_count == 1 {
                                        theme.add_text
                                    } else {
                                        theme.del_text
                                    })
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!(
                                        "{page_count} {}",
                                        if page_count == 1 { "page" } else { "pages" }
                                    )),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(render_icon_button(
                            "split-zoom-out-btn",
                            IconName::Minus,
                            "Zoom out",
                            zoom <= 70,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                if this.split_preview_zoom > 70 {
                                    this.split_preview_zoom -= 10;
                                    this.clamp_preview_scroll(true);
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(
                            div()
                                .w(px(36.0))
                                .text_center()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .child(format!("{zoom}%")),
                        )
                        .child(render_icon_button(
                            "split-zoom-in-btn",
                            IconName::Plus,
                            "Zoom in",
                            zoom >= 150,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                if this.split_preview_zoom < 150 {
                                    this.split_preview_zoom += 10;
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(render_icon_button(
                            "split-refresh-btn",
                            IconName::Sparkles,
                            "Refresh PDF",
                            is_rendering,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.commit_preview_inline_edit(cx);
                                this.flush_pending_now();
                                this.trigger_pdf_preview_render(cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_icon_button(
                            "split-close-btn",
                            IconName::Close,
                            "Hide live preview (Ctrl+P)",
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.commit_preview_inline_edit(cx);
                                this.split_preview_open = false;
                                cx.notify();
                            }),
                        )),
                ),
        )
        // Compact Page Overflow Alert + One-Click Page Compressor
        .when(page_count > 1, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.del_text)
                    .bg(theme.del_bg)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                                IconName::File,
                                13.0,
                                theme.del_text,
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(theme.del_text)
                                    .child(format!(
                                        "CV spans {page_count} pages (exceeds 1-page target)."
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(render_button(
                                "split-run-compressor-btn",
                                if workspace.ai_state.is_running {
                                    "Compressing…"
                                } else if doc.parent_id.is_some() {
                                    "Run Page Compressor"
                                } else {
                                    "Compress via variation"
                                },
                                Some(IconName::Sparkles),
                                ButtonVariant::Primary,
                                workspace.ai_state.is_running,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.commit_preview_inline_edit(cx);
                                    this.run_page_compressor(cx);
                                    cx.notify();
                                }),
                            )),
                    ),
            )
        })
        // Compact Typst Error Banner
        .when_some(workspace.preview_error.clone(), |el, err| {
            el.child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.del_text)
                    .bg(theme.del_bg)
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                        IconName::Shield,
                        13.0,
                        theme.del_text,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_color(theme.secondary)
                            .child(format!("Typst fallback: {err}")),
                    ),
            )
        })
        // Scrollable 2D A4 Paper Viewport (vertical + horizontal scroll, Shift+wheel, drag-to-pan, scrollbars)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .id("editor-split-preview-scroll")
                        .size_full()
                        .overflow_scroll()
                        .track_scroll(&workspace.split_preview_scroll)
                        .when(!is_panning && (show_hbar || show_vbar), |d| d.cursor_grab())
                        .when(is_panning, |d| d.cursor_grabbing())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                this.commit_preview_inline_edit(cx);
                                this.begin_preview_pan(true, event.position);
                                cx.notify();
                            }),
                        )
                        .on_scroll_wheel(cx.listener(
                            |this, event: &ScrollWheelEvent, _window, cx| {
                                if event.modifiers.shift {
                                    let delta = event.delta.pixel_delta(px(28.0));
                                    if delta.x == px(0.0) && delta.y != px(0.0) {
                                        this.scroll_preview_by(true, delta.y, px(0.0), cx);
                                        cx.stop_propagation();
                                        return;
                                    }
                                }
                                let max = this.split_preview_scroll.max_offset();
                                if f32::from(max.width) > 1.0 || f32::from(max.height) > 1.0 {
                                    cx.notify();
                                }
                            },
                        ))
                        .child(
                            div()
                                .w(px(inner_w))
                                .flex_shrink_0()
                                .px(px(canvas_gutter * 0.5))
                                .pt(px(16.0))
                                .pb(px(24.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(14.0))
                                .when(preview_mode == PreviewMode::Interactive, |el| {
                                    el.child(render_interactive_resume_paper(
                                        workspace, doc, zoom, target_w, true, cx,
                                    ))
                                })
                                .when(
                                    preview_mode == PreviewMode::PdfPrint
                                        && !workspace.rendered_images.is_empty(),
                                    |el| {
                                        let mut list = el;
                                        for (idx, img_ref) in
                                            workspace.rendered_images.iter().enumerate()
                                        {
                                            list = list.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .flex_shrink_0()
                                                    .child(
                                                        div()
                                                            .w(px(target_w))
                                                            .h(px(target_h))
                                                            .flex_shrink_0()
                                                            .rounded(px(3.0))
                                                            .shadow_md()
                                                            .border_1()
                                                            .border_color(theme.paper_border)
                                                            .overflow_hidden()
                                                            .child(
                                                                img(ImageSource::Render(
                                                                    img_ref.clone(),
                                                                ))
                                                                .size_full(),
                                                            ),
                                                    )
                                                    .when(page_count > 1, |p| {
                                                        p.child(
                                                            div()
                                                                .text_size(px(11.0))
                                                                .text_color(theme.muted)
                                                                .child(format!(
                                                                    "Page {} of {page_count}",
                                                                    idx + 1
                                                                )),
                                                        )
                                                    }),
                                            );
                                        }
                                        list
                                    },
                                )
                                .when(
                                    preview_mode == PreviewMode::PdfPrint
                                        && workspace.rendered_images.is_empty(),
                                    |el| el.child(render_resume_paper(doc, zoom, target_w, theme)),
                                ),
                        ),
                )
                .when(show_hbar && max_x > 1.0, |el| {
                    let vp_w = f32::from(scroll_bounds.size.width).max(pane_width);
                    let track_w = (vp_w - 26.0).max(60.0);
                    let ratio = (vp_w / (vp_w + max_x)).clamp(0.14, 0.92);
                    let thumb_w = (track_w * ratio).max(28.0);
                    let progress = ((-f32::from(scroll_offset.x)) / max_x).clamp(0.0, 1.0);
                    let thumb_left = (track_w - thumb_w) * progress;
                    el.child(
                        div()
                            .id("split-preview-hbar")
                            .cursor_pointer()
                            .absolute()
                            .bottom(px(5.0))
                            .left(px(10.0))
                            .right(px(16.0))
                            .h(px(8.0))
                            .rounded(px(4.0))
                            .bg(theme.surface_soft)
                            .border_1()
                            .border_color(theme.border)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                    let bounds = this.split_preview_scroll.bounds();
                                    let rel = (f32::from(event.position.x - bounds.left()) - 10.0)
                                        / (f32::from(bounds.size.width) - 26.0).max(1.0);
                                    let max_w =
                                        f32::from(this.split_preview_scroll.max_offset().width);
                                    let cur = this.split_preview_scroll.offset();
                                    let next_x = px(-(rel.clamp(0.0, 1.0) * max_w));
                                    this.split_preview_scroll.set_offset(point(next_x, cur.y));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .ml(px(thumb_left))
                                    .w(px(thumb_w))
                                    .h_full()
                                    .rounded(px(4.0))
                                    .bg(theme.muted),
                            ),
                    )
                })
                .when(show_vbar, |el| {
                    let vp_h = f32::from(scroll_bounds.size.height).max(240.0);
                    let track_h = (vp_h - 28.0).max(60.0);
                    let ratio = (vp_h / (vp_h + max_y)).clamp(0.14, 0.92);
                    let thumb_h = (track_h * ratio).max(28.0);
                    let progress = ((-f32::from(scroll_offset.y)) / max_y).clamp(0.0, 1.0);
                    let thumb_top = (track_h - thumb_h) * progress;
                    el.child(
                        div()
                            .id("split-preview-vbar")
                            .cursor_pointer()
                            .absolute()
                            .top(px(8.0))
                            .bottom(px(20.0))
                            .right(px(4.0))
                            .w(px(7.0))
                            .rounded(px(4.0))
                            .bg(theme.surface_soft)
                            .border_1()
                            .border_color(theme.border)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                    let bounds = this.split_preview_scroll.bounds();
                                    let rel = (f32::from(event.position.y - bounds.top()) - 8.0)
                                        / (f32::from(bounds.size.height) - 28.0).max(1.0);
                                    let max_h =
                                        f32::from(this.split_preview_scroll.max_offset().height);
                                    let cur = this.split_preview_scroll.offset();
                                    let next_y = px(-(rel.clamp(0.0, 1.0) * max_h));
                                    this.split_preview_scroll.set_offset(point(cur.x, next_y));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .mt(px(thumb_top))
                                    .w_full()
                                    .h(px(thumb_h))
                                    .rounded(px(4.0))
                                    .bg(theme.muted),
                            ),
                    )
                }),
        )
        // Compact Footer Strip
        .child(
            div()
                .flex_shrink_0()
                .w_full()
                .min_w_0()
                .px(px(12.0))
                .py(px(7.0))
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.surface_soft)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(11.0))
                        .text_color(theme.muted)
                        .overflow_hidden()
                        .child(div().flex_shrink_0().child(render_icon(
                            if preview_mode == PreviewMode::Interactive {
                                IconName::Edit
                            } else {
                                IconName::Lock
                            },
                            11.0,
                            theme.muted,
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(if preview_mode == PreviewMode::Interactive {
                                    "Click any text on page to edit"
                                } else if show_hbar {
                                    "Drag to pan · Shift+scroll sideways"
                                } else {
                                    "A4 Typst · Print raster view"
                                }),
                        ),
                )
                .child(div().flex_shrink_0().child(render_button(
                    "split-full-preview-btn",
                    "Full view",
                    Some(IconName::File),
                    ButtonVariant::Ghost,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.navigate_to(WorkspaceViewPage::Preview, cx);
                        cx.notify();
                    }),
                ))),
        )
}

fn render_preview_mode_switch(
    active_mode: PreviewMode,
    id_prefix: &str,
    compact: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let pdf_label = if compact { "PDF" } else { "Print PDF" };
    let size = if compact {
        SegmentedSize::Small
    } else {
        SegmentedSize::Medium
    };
    render_segmented_switch(
        [
            SegmentedOption::new(
                format!("{id_prefix}-edit"),
                "Edit on page",
                PreviewMode::Interactive,
            ),
            SegmentedOption::new(format!("{id_prefix}-pdf"), pdf_label, PreviewMode::PdfPrint),
        ],
        active_mode,
        size,
        theme,
        cx,
        |this, mode, _, cx| {
            this.set_preview_mode(mode, cx);
        },
    )
}

// ---------------------------------------------------------------------------
// Interactive Structured A4 Template Sheet (In-Place Editing)
// ---------------------------------------------------------------------------

struct PaperEditCtx {
    active_target: Option<PreviewEditTarget>,
    inline_input: Entity<TextInput>,
    id_scope: &'static str,
    scale: f32,
    language: CvLanguage,
    is_rtl: bool,
    focus_ring: Rgba,
    paper_text: Rgba,
    paper_body: Rgba,
    paper_secondary: Rgba,
    paper_muted: Rgba,
    paper_divider: Rgba,
    paper_link: Rgba,
    paper_rule: Rgba,
    paper_border: Rgba,
    paper_bg: Rgba,
    paper_slot_hover_bg: Rgba,
    paper_slot_hover_border: Rgba,
    paper_slot_active_bg: Rgba,
    paper_placeholder_ink: Rgba,
    paper_action_bg: Rgba,
    paper_action_hover_bg: Rgba,
    paper_action_active_bg: Rgba,
    paper_action_border: Rgba,
    paper_action_text: Rgba,
    paper_delete_icon: Rgba,
    paper_delete_hover_bg: Rgba,
    paper_delete_active_bg: Rgba,
    paper_empty_bg: Rgba,
    paper_footer_rule: Rgba,
    transparent: Rgba,
}

impl PaperEditCtx {
    fn is_editing(&self, target: &PreviewEditTarget) -> bool {
        self.active_target.as_ref() == Some(target)
    }
}

fn render_interactive_resume_paper(
    workspace: &WorkspaceView,
    doc: &CvDocument,
    zoom: u32,
    target_width: f32,
    is_split: bool,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let metrics = compute_interactive_paper_metrics(target_width, zoom, is_split);
    let scale = metrics.scale;
    let language = doc.body.language;
    let is_rtl = language.is_rtl();
    let theme = &workspace.theme;

    let pctx = PaperEditCtx {
        active_target: workspace.active_preview_edit.clone(),
        inline_input: workspace.preview_inline_input.clone(),
        id_scope: if is_split {
            "split-paper"
        } else {
            "full-paper"
        },
        scale,
        language,
        is_rtl,
        focus_ring: theme.focus_ring,
        paper_text: theme.paper_text,
        paper_body: theme.paper_body,
        paper_secondary: theme.paper_secondary,
        paper_muted: theme.paper_muted,
        paper_divider: theme.paper_divider,
        paper_link: theme.paper_link,
        paper_rule: theme.paper_rule,
        paper_border: theme.paper_border,
        paper_bg: theme.paper_bg,
        paper_slot_hover_bg: theme.paper_slot_hover_bg,
        paper_slot_hover_border: theme.paper_slot_hover_border,
        paper_slot_active_bg: theme.paper_slot_active_bg,
        paper_placeholder_ink: theme.paper_placeholder_ink,
        paper_action_bg: theme.paper_action_bg,
        paper_action_hover_bg: theme.paper_action_hover_bg,
        paper_action_active_bg: theme.paper_action_active_bg,
        paper_action_border: theme.paper_action_border,
        paper_action_text: theme.paper_action_text,
        paper_delete_icon: theme.paper_delete_icon,
        paper_delete_hover_bg: theme.paper_delete_hover_bg,
        paper_delete_active_bg: theme.paper_delete_active_bg,
        paper_empty_bg: theme.paper_empty_bg,
        paper_footer_rule: theme.paper_footer_rule,
        transparent: theme.transparent,
    };

    let header = &doc.pii_header;
    let ordered_contacts = header.ordered_contact_fields();
    let enabled_links: Vec<crate::contracts::SocialLink> = header
        .social_links
        .iter()
        .filter(|l| l.enabled)
        .cloned()
        .collect();
    let custom_fields: Vec<crate::contracts::CustomHeaderField> = header
        .custom_fields
        .iter()
        .filter(|f| f.enabled)
        .cloned()
        .collect();

    div()
        .id(el_id(format!("{}-sheet", pctx.id_scope)))
        .w(px(target_width))
        .min_h(px(metrics.min_height))
        .px(px(metrics.pad_x))
        .py(px(metrics.pad_y))
        .bg(pctx.paper_bg)
        .text_color(pctx.paper_text)
        .border_1()
        .border_color(pctx.paper_border)
        .rounded(px(4.0))
        .shadow_sm()
        .overflow_hidden()
        .when(!is_rtl, |el| el.font_family("Libertinus Serif"))
        .when(is_rtl, |el| el.font_family("Amiri"))
        .flex()
        .flex_col()
        .gap(px(10.5 * scale))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.commit_preview_inline_edit(cx);
            }),
        )
        // 1. Personal Information Header (Centered, Zero-Trust local PII)
        .child(render_interactive_header(
            header,
            &ordered_contacts,
            &enabled_links,
            &custom_fields,
            &pctx,
            cx,
        ))
        // 2. Structured Body Sections
        .children(
            doc.body
                .sections
                .iter()
                .filter(|s| s.enabled)
                .map(|sec| render_interactive_section(sec, &pctx, cx)),
        )
        // 3. Quiet Template Footer Action (+ Add section)
        .child(
            div()
                .pt(px(6.0 * scale))
                .border_t_1()
                .border_color(pctx.paper_footer_rule)
                .flex()
                .items_center()
                .justify_center()
                .child(render_paper_chip_button(
                    &pctx,
                    "add-section",
                    "+ Add section",
                    cx.listener(|this, _, _, cx| {
                        this.commit_preview_inline_edit(cx);
                        this.open_add_section_dialog(cx);
                        cx.notify();
                    }),
                )),
        )
}

fn render_interactive_header(
    header: &crate::contracts::PiiContactHeader,
    ordered_contacts: &[ContactFieldKey],
    enabled_links: &[crate::contracts::SocialLink],
    custom_fields: &[crate::contracts::CustomHeaderField],
    pctx: &PaperEditCtx,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let scale = pctx.scale;
    let is_rtl = pctx.is_rtl;

    // Full Name
    let name_empty = header.full_name.trim().is_empty();
    let name_display = if name_empty {
        if is_rtl {
            "الاسم الكامل".to_string()
        } else {
            "YOUR FULL NAME".to_string()
        }
    } else if is_rtl {
        header.full_name.clone()
    } else {
        header.full_name.to_uppercase()
    };

    // Headline
    let headline_raw = header
        .headline_job_title
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    let headline_empty = headline_raw.is_empty();
    let headline_display = if headline_empty {
        if is_rtl {
            "+ أضف المسمى الوظيفي".to_string()
        } else {
            "+ Add professional headline".to_string()
        }
    } else {
        headline_raw.to_string()
    };

    // Contact items in user-configured `ordered_contact_fields()` order
    let mut contact_row = div()
        .w_full()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_center()
        .justify_center()
        .flex_wrap()
        .gap(px(6.0 * scale))
        .text_size(px((11.5 * scale).max(10.0)))
        .line_height(px((14.8 * scale).max(13.0)));

    for (idx, &field) in ordered_contacts.iter().enumerate() {
        if idx > 0 {
            contact_row = contact_row.child(div().text_color(pctx.paper_divider).child("|"));
        }
        let val = match field {
            ContactFieldKey::Email => header.email.as_deref(),
            ContactFieldKey::Phone => header.phone.as_deref(),
            ContactFieldKey::Location => header.location.as_deref(),
        }
        .map(str::trim)
        .unwrap_or("");
        let is_empty = val.is_empty();
        let display = if is_empty {
            match (field, is_rtl) {
                (ContactFieldKey::Email, true) => "+ البريد الإلكتروني",
                (ContactFieldKey::Email, false) => "+ Email",
                (ContactFieldKey::Phone, true) => "+ الهاتف",
                (ContactFieldKey::Phone, false) => "+ Phone",
                (ContactFieldKey::Location, true) => "+ الموقع",
                (ContactFieldKey::Location, false) => "+ Location",
            }
            .to_string()
        } else {
            val.to_string()
        };
        let slot_id = format!("contact-{}", field.label());
        contact_row = contact_row.child(render_inline_paper_slot(
            pctx,
            &slot_id,
            PreviewEditTarget::ContactField(field),
            display,
            is_empty,
            px((165.0 * scale).max(125.0)),
            FontWeight::NORMAL,
            pctx.paper_muted,
            false,
            false,
            cx,
        ));
    }

    // Social links row
    let mut links_row = div()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .flex_wrap()
        .gap(px(6.0 * scale))
        .text_size(px((11.5 * scale).max(10.0)))
        .line_height(px((14.8 * scale).max(13.0)));

    for (idx, link) in enabled_links.iter().enumerate() {
        if idx > 0 {
            links_row = links_row.child(div().text_color(pctx.paper_divider).child("|"));
        }
        let link_id = link.id;
        let link_clone = link.clone();
        let target = PreviewEditTarget::SocialLinkDisplay { link_id };
        let editing_this = pctx.is_editing(&target);
        let text = if !link.display_text.trim().is_empty() {
            link.display_text.clone()
        } else if !link.url.trim().is_empty() {
            link.url.clone()
        } else {
            "+ Link".to_string()
        };
        let slot_id = format!("social-{link_id}");

        let mut item_group =
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .child(render_inline_paper_slot(
                    pctx,
                    &slot_id,
                    target,
                    text,
                    false,
                    px((185.0 * scale).max(135.0)),
                    FontWeight::NORMAL,
                    pctx.paper_link,
                    true,
                    false,
                    cx,
                ));

        if editing_this {
            item_group = item_group
                .child(render_paper_chip_button(
                    pctx,
                    &format!("social-url-{link_id}"),
                    "URL…",
                    cx.listener(move |this, _, _, cx| {
                        this.commit_preview_inline_edit(cx);
                        this.open_edit_social_dialog(&link_clone, cx);
                        cx.notify();
                    }),
                ))
                .child(render_paper_delete_chip(
                    pctx,
                    &format!("social-del-{link_id}"),
                    cx.listener(move |this, _, _, cx| {
                        this.preview_delete_social_link(link_id, cx);
                    }),
                ));
        }

        links_row = links_row.child(item_group);
    }

    links_row = links_row.child(render_paper_chip_button(
        pctx,
        "add-social-link",
        "+ Link",
        cx.listener(|this, _, window, cx| {
            this.preview_add_social_link(window, cx);
        }),
    ));

    let mut header_col = div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.0 * scale))
        // Full Name (centered block slot)
        .child(render_block_paper_slot(
            pctx,
            "full-name",
            PreviewEditTarget::FullName,
            name_display,
            name_empty,
            px((22.0 * scale).max(16.0)),
            px((25.0 * scale).max(19.0)),
            FontWeight::BOLD,
            pctx.paper_text,
            true,
            false,
            cx,
        ))
        // Headline (centered block slot)
        .child(render_block_paper_slot(
            pctx,
            "headline",
            PreviewEditTarget::Headline,
            headline_display,
            headline_empty,
            px((13.5 * scale).max(11.0)),
            px((16.5 * scale).max(14.0)),
            FontWeight::SEMIBOLD,
            pctx.paper_secondary,
            true,
            false,
            cx,
        ))
        // Contact details
        .child(contact_row)
        // Social links
        .child(links_row);

    // Optional Custom Header Fields
    if !custom_fields.is_empty() {
        let mut custom_row = div()
            .w_full()
            .flex()
            .when(is_rtl, |el| el.flex_row_reverse())
            .items_center()
            .justify_center()
            .flex_wrap()
            .gap(px(6.0 * scale))
            .text_size(px((11.0 * scale).max(9.5)))
            .line_height(px((15.5 * scale).max(13.0)));

        for (idx, field) in custom_fields.iter().enumerate() {
            if idx > 0 {
                custom_row = custom_row.child(div().text_color(pctx.paper_divider).child("|"));
            }
            let fid = field.id;
            let lbl_empty = field.label.trim().is_empty();
            let val_empty = field.value.trim().is_empty();
            custom_row = custom_row.child(
                div()
                    .flex()
                    .when(is_rtl, |el| el.flex_row_reverse())
                    .items_center()
                    .child(render_inline_paper_slot(
                        pctx,
                        &format!("custom-lbl-{fid}"),
                        PreviewEditTarget::CustomFieldLabel { field_id: fid },
                        if lbl_empty {
                            "Label".to_string()
                        } else {
                            field.label.clone()
                        },
                        lbl_empty,
                        px((95.0 * scale).max(75.0)),
                        FontWeight::SEMIBOLD,
                        pctx.paper_muted,
                        false,
                        is_rtl,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_shrink_0()
                            .when(!is_rtl, |d| d.pr(px(3.0)))
                            .when(is_rtl, |d| d.pl(px(3.0)))
                            .text_color(pctx.paper_muted)
                            .child(":"),
                    )
                    .child(render_inline_paper_slot(
                        pctx,
                        &format!("custom-val-{fid}"),
                        PreviewEditTarget::CustomFieldValue { field_id: fid },
                        if val_empty {
                            "Value".to_string()
                        } else {
                            field.value.clone()
                        },
                        val_empty,
                        px((125.0 * scale).max(95.0)),
                        FontWeight::NORMAL,
                        pctx.paper_muted,
                        false,
                        is_rtl,
                        cx,
                    )),
            );
        }
        header_col = header_col.child(custom_row);
    }

    header_col
}

fn render_interactive_section(
    sec: &CvSection,
    pctx: &PaperEditCtx,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let scale = pctx.scale;
    let is_rtl = pctx.is_rtl;
    let sec_id = sec.id;

    let title_empty = sec.title.trim().is_empty();
    let title_display = if title_empty {
        if is_rtl {
            "عنوان القسم".to_string()
        } else {
            "SECTION TITLE".to_string()
        }
    } else if is_rtl {
        sec.title.clone()
    } else {
        sec.title.to_uppercase()
    };

    let section_add_chip = match &sec.kind {
        SectionKind::TimelineEntries { .. } => Some(render_paper_chip_button(
            pctx,
            &format!("sec-add-entry-{sec_id}"),
            "+ Entry",
            cx.listener(move |this, _, window, cx| {
                this.preview_add_timeline_entry(sec_id, window, cx);
            }),
        )),
        SectionKind::CategorizedInlineList { .. } => Some(render_paper_chip_button(
            pctx,
            &format!("sec-add-cat-{sec_id}"),
            "+ Category",
            cx.listener(move |this, _, window, cx| {
                this.preview_add_skill_category(sec_id, window, cx);
            }),
        )),
        SectionKind::SimpleBulletList { .. } => Some(render_paper_chip_button(
            pctx,
            &format!("sec-add-item-{sec_id}"),
            "+ Item",
            cx.listener(move |this, _, window, cx| {
                this.preview_add_bullet(sec_id, None, window, cx);
            }),
        )),
        SectionKind::Summary { .. } => None,
    };

    let mut section_div = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.5 * scale))
        // Section title + action chip + full-width bottom rule
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.0 * scale))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .when(is_rtl, |el| el.flex_row_reverse())
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(render_block_paper_slot(
                            pctx,
                            &format!("sec-title-{sec_id}"),
                            PreviewEditTarget::SectionTitle { section_id: sec_id },
                            title_display,
                            title_empty,
                            px((12.5 * scale).max(10.5)),
                            px((15.5 * scale).max(13.5)),
                            FontWeight::BOLD,
                            pctx.paper_text,
                            false,
                            is_rtl,
                            cx,
                        )))
                        .when_some(section_add_chip, |el, chip| el.child(chip)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px((1.0 * scale).max(1.0)))
                        .bg(pctx.paper_rule),
                ),
        );

    match &sec.kind {
        SectionKind::Summary { text } => {
            let empty = text.trim().is_empty();
            let display = if empty {
                if is_rtl {
                    "انقر هنا لكتابة ملخص مهني موجز يبرز خبراتك وإنجازاتك…".to_string()
                } else {
                    "Click here to write a concise summary of your experience and impact…"
                        .to_string()
                }
            } else {
                text.clone()
            };
            section_div = section_div.child(render_block_paper_slot(
                pctx,
                &format!("sec-summary-{sec_id}"),
                PreviewEditTarget::SummaryText { section_id: sec_id },
                display,
                empty,
                px((11.0 * scale).max(10.0)),
                px((15.2 * scale).max(13.5)),
                FontWeight::NORMAL,
                pctx.paper_body,
                false,
                is_rtl,
                cx,
            ));
        }
        SectionKind::TimelineEntries { entries } => {
            let active_entries: Vec<&TimelineEntry> =
                entries.iter().filter(|e| e.enabled).collect();
            if active_entries.is_empty() {
                section_div = section_div.child(render_empty_section_prompt(
                    pctx,
                    &format!("empty-timeline-{sec_id}"),
                    if is_rtl {
                        "+ انقر لإضافة أول خبرة أو مؤهل"
                    } else {
                        "+ Click to add your first timeline entry"
                    },
                    cx.listener(move |this, _, window, cx| {
                        this.preview_add_timeline_entry(sec_id, window, cx);
                    }),
                ));
            } else {
                let mut list = div().w_full().flex().flex_col().gap(px(7.0 * scale));
                for entry in active_entries {
                    list = list.child(render_interactive_entry(sec_id, entry, pctx, cx));
                }
                section_div = section_div.child(list);
            }
        }
        SectionKind::CategorizedInlineList { categories } => {
            let active_cats: Vec<&SkillCategoryItem> =
                categories.iter().filter(|c| c.enabled).collect();
            if active_cats.is_empty() {
                section_div = section_div.child(render_empty_section_prompt(
                    pctx,
                    &format!("empty-skills-{sec_id}"),
                    if is_rtl {
                        "+ انقر لإضافة تصنيف مهارات"
                    } else {
                        "+ Click to add a skill category"
                    },
                    cx.listener(move |this, _, window, cx| {
                        this.preview_add_skill_category(sec_id, window, cx);
                    }),
                ));
            } else {
                let mut list = div().w_full().flex().flex_col().gap(px(2.0 * scale));
                for cat in active_cats {
                    list = list.child(render_interactive_category(sec_id, cat, pctx, cx));
                }
                section_div = section_div.child(list);
            }
        }
        SectionKind::SimpleBulletList { items } => {
            let active_items: Vec<_> = items.iter().filter(|i| i.enabled).collect();
            if active_items.is_empty() {
                section_div = section_div.child(render_empty_section_prompt(
                    pctx,
                    &format!("empty-list-{sec_id}"),
                    if is_rtl {
                        "+ انقر لإضافة عنصر جديد"
                    } else {
                        "+ Click to add an item"
                    },
                    cx.listener(move |this, _, window, cx| {
                        this.preview_add_bullet(sec_id, None, window, cx);
                    }),
                ));
            } else {
                let mut list = div().w_full().flex().flex_col().gap(px(2.0 * scale));
                for item in active_items {
                    list = list.child(render_interactive_bullet_row(sec_id, None, item, pctx, cx));
                }
                section_div = section_div.child(list);
            }
        }
    }

    section_div
}

fn render_interactive_entry(
    sec_id: uuid::Uuid,
    entry: &TimelineEntry,
    pctx: &PaperEditCtx,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let scale = pctx.scale;
    let is_rtl = pctx.is_rtl;
    let entry_id = entry.id;

    let primary_empty = entry.primary_heading.trim().is_empty();
    let primary_display = if primary_empty {
        if is_rtl {
            "اسم الشركة أو المؤسسة".to_string()
        } else {
            "Organization / Institution".to_string()
        }
    } else {
        entry.primary_heading.clone()
    };

    let secondary_raw = entry
        .secondary_heading
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    let secondary_empty = secondary_raw.is_empty();
    let secondary_display = if secondary_empty {
        if is_rtl {
            "+ أضف المسمى الوظيفي أو الدرجة العلمية".to_string()
        } else {
            "+ Add role or qualification".to_string()
        }
    } else {
        secondary_raw.to_string()
    };

    let start_empty = entry.start_date.trim().is_empty();
    let start_display = if start_empty {
        if is_rtl {
            "تاريخ البدء".to_string()
        } else {
            "Start date".to_string()
        }
    } else {
        entry.start_date.clone()
    };

    let end_raw = if entry.is_current {
        pctx.language.currently_label().to_string()
    } else {
        entry
            .end_date
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string()
    };
    let end_empty = end_raw.is_empty();
    let end_display = if end_empty {
        if is_rtl {
            "تاريخ الانتهاء".to_string()
        } else {
            "End date".to_string()
        }
    } else {
        end_raw
    };

    let start_target = PreviewEditTarget::EntryStartDate {
        section_id: sec_id,
        entry_id,
    };
    let end_target = PreviewEditTarget::EntryEndDate {
        section_id: sec_id,
        entry_id,
    };
    let editing_dates = pctx.is_editing(&start_target) || pctx.is_editing(&end_target);

    let dates_cluster = div()
        .flex_shrink_0()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_center()
        .gap(px(4.0 * scale))
        .text_size(px((11.0 * scale).max(9.5)))
        .line_height(px((15.5 * scale).max(13.0)))
        .child(render_inline_paper_slot(
            pctx,
            &format!("entry-start-{entry_id}"),
            start_target,
            start_display,
            start_empty,
            px((82.0 * scale).max(68.0)),
            FontWeight::MEDIUM,
            pctx.paper_text,
            false,
            is_rtl,
            cx,
        ))
        .child(div().text_color(pctx.paper_muted).child("–"))
        .child(render_inline_paper_slot(
            pctx,
            &format!("entry-end-{entry_id}"),
            end_target,
            end_display,
            end_empty,
            px((92.0 * scale).max(76.0)),
            FontWeight::MEDIUM,
            pctx.paper_text,
            false,
            is_rtl,
            cx,
        ))
        .when(editing_dates, |el| {
            let is_current = entry.is_current;
            el.child(render_paper_chip_button(
                pctx,
                &format!("entry-cur-{entry_id}"),
                if is_current { "Current" } else { "Set current" },
                cx.listener(move |this, _, _, cx| {
                    this.preview_toggle_entry_current(sec_id, entry_id, cx);
                }),
            ))
        })
        .child(render_paper_delete_chip(
            pctx,
            &format!("entry-del-{entry_id}"),
            cx.listener(move |this, _, _, cx| {
                this.preview_delete_timeline_entry(sec_id, entry_id, cx);
            }),
        ));

    let primary_row = div()
        .w_full()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_center()
        .justify_between()
        .gap(px(10.0 * scale))
        .child(div().flex_1().min_w_0().child(render_block_paper_slot(
            pctx,
            &format!("entry-primary-{entry_id}"),
            PreviewEditTarget::EntryPrimary {
                section_id: sec_id,
                entry_id,
            },
            primary_display,
            primary_empty,
            px((11.5 * scale).max(10.2)),
            px((15.0 * scale).max(13.5)),
            FontWeight::BOLD,
            pctx.paper_text,
            false,
            is_rtl,
            cx,
        )))
        .child(dates_cluster);

    let secondary_row = div()
        .w_full()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_center()
        .justify_between()
        .gap(px(8.0 * scale))
        .child(div().flex_1().min_w_0().child(render_block_paper_slot(
            pctx,
            &format!("entry-secondary-{entry_id}"),
            PreviewEditTarget::EntrySecondary {
                section_id: sec_id,
                entry_id,
            },
            secondary_display,
            secondary_empty,
            px((11.0 * scale).max(9.8)),
            px((14.5 * scale).max(13.0)),
            FontWeight::BOLD,
            pctx.paper_secondary,
            false,
            is_rtl,
            cx,
        )))
        .child(render_paper_chip_button(
            pctx,
            &format!("entry-add-bullet-{entry_id}"),
            "+ Bullet",
            cx.listener(move |this, _, window, cx| {
                this.preview_add_bullet(sec_id, Some(entry_id), window, cx);
            }),
        ));

    let active_bullets: Vec<_> = entry.bullets.iter().filter(|b| b.enabled).collect();
    let mut entry_col = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(1.5 * scale))
        .child(primary_row)
        .child(secondary_row);

    if !active_bullets.is_empty() {
        let mut bullets_col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(1.5 * scale))
            .pt(px(1.0 * scale))
            .when(!is_rtl, |el| el.pl(px(8.0 * scale)))
            .when(is_rtl, |el| el.pr(px(8.0 * scale)));

        for bullet in active_bullets {
            bullets_col = bullets_col.child(render_interactive_bullet_row(
                sec_id,
                Some(entry_id),
                bullet,
                pctx,
                cx,
            ));
        }
        entry_col = entry_col.child(bullets_col);
    }

    entry_col
}

fn render_interactive_bullet_row(
    sec_id: uuid::Uuid,
    entry_id: Option<uuid::Uuid>,
    bullet: &crate::contracts::BulletItem,
    pctx: &PaperEditCtx,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let scale = pctx.scale;
    let is_rtl = pctx.is_rtl;
    let bullet_id = bullet.id;
    let empty = bullet.text.trim().is_empty();
    let display = if empty {
        if is_rtl {
            "انقر لوصف الإنجاز…".to_string()
        } else {
            "Click to describe achievement…".to_string()
        }
    } else {
        bullet.text.clone()
    };

    div()
        .w_full()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_start()
        .gap(px(5.5 * scale))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px((10.8 * scale).max(9.8)))
                .line_height(px((14.5 * scale).max(13.0)))
                .text_color(pctx.paper_body)
                .child("•"),
        )
        .child(div().flex_1().min_w_0().child(render_block_paper_slot(
            pctx,
            &format!("bullet-{bullet_id}"),
            PreviewEditTarget::BulletText {
                section_id: sec_id,
                entry_id,
                bullet_id,
            },
            display,
            empty,
            px((10.8 * scale).max(9.8)),
            px((14.5 * scale).max(13.0)),
            FontWeight::NORMAL,
            pctx.paper_body,
            false,
            is_rtl,
            cx,
        )))
        .child(render_paper_delete_chip(
            pctx,
            &format!("bullet-del-{bullet_id}"),
            cx.listener(move |this, _, _, cx| {
                this.preview_delete_bullet(sec_id, entry_id, bullet_id, cx);
            }),
        ))
}

fn render_interactive_category(
    sec_id: uuid::Uuid,
    cat: &SkillCategoryItem,
    pctx: &PaperEditCtx,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let scale = pctx.scale;
    let is_rtl = pctx.is_rtl;
    let cat_id = cat.id;

    let label_empty = cat.category_label.trim().is_empty();
    let label_display = if label_empty {
        if is_rtl {
            "التصنيف".to_string()
        } else {
            "Category".to_string()
        }
    } else {
        cat.category_label.clone()
    };

    let joined = cat.joined_items();
    let items_empty = joined.trim().is_empty();
    let items_display = if items_empty {
        if is_rtl {
            "+ أضف مهارات مفصولة بفواصل…".to_string()
        } else {
            "+ Add comma-separated skills…".to_string()
        }
    } else {
        joined
    };

    div()
        .w_full()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_start()
        .gap(px(5.0 * scale))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px((10.8 * scale).max(9.8)))
                .line_height(px((14.5 * scale).max(13.0)))
                .text_color(pctx.paper_text)
                .child("•"),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .when(is_rtl, |el| el.flex_row_reverse())
                .items_center()
                .text_size(px((10.8 * scale).max(9.8)))
                .line_height(px((14.5 * scale).max(13.0)))
                .child(render_inline_paper_slot(
                    pctx,
                    &format!("cat-lbl-{cat_id}"),
                    PreviewEditTarget::CategoryLabel {
                        section_id: sec_id,
                        category_id: cat_id,
                    },
                    label_display,
                    label_empty,
                    px((120.0 * scale).max(95.0)),
                    FontWeight::BOLD,
                    pctx.paper_text,
                    false,
                    is_rtl,
                    cx,
                ))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(pctx.paper_text)
                        .child(":"),
                ),
        )
        .child(div().flex_1().min_w_0().child(render_block_paper_slot(
            pctx,
            &format!("cat-items-{cat_id}"),
            PreviewEditTarget::CategoryItems {
                section_id: sec_id,
                category_id: cat_id,
            },
            items_display,
            items_empty,
            px((10.8 * scale).max(9.8)),
            px((14.5 * scale).max(13.0)),
            FontWeight::NORMAL,
            pctx.paper_body,
            false,
            is_rtl,
            cx,
        )))
        .child(render_paper_delete_chip(
            pctx,
            &format!("cat-del-{cat_id}"),
            cx.listener(move |this, _, _, cx| {
                this.preview_delete_skill_category(sec_id, cat_id, cx);
            }),
        ))
}

/// Full-width or flex-1 bounded template slot (single-line or auto-growing multiline)
/// with zero layout shift between display, hover, and active inline editing states.
fn render_block_paper_slot(
    pctx: &PaperEditCtx,
    slot_key: &str,
    target: PreviewEditTarget,
    display_text: String,
    is_placeholder: bool,
    font_size: Pixels,
    line_height: Pixels,
    font_weight: FontWeight,
    ink_color: Rgba,
    centered: bool,
    rtl_align: bool,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let is_active = pctx.is_editing(&target);
    let id = el_id(format!("{}-{slot_key}", pctx.id_scope));

    if is_active {
        div()
            .id(id)
            .w_full()
            .min_w_0()
            .px(px(3.0))
            .mx(px(-3.0))
            .rounded(px(3.0))
            .bg(pctx.paper_slot_active_bg)
            .border_1()
            .border_color(pctx.focus_ring)
            .text_size(font_size)
            .line_height(line_height)
            .font_weight(font_weight)
            .text_color(ink_color)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(pctx.inline_input.clone())
    } else {
        let target_click = target;
        let hover_bg = pctx.paper_slot_hover_bg;
        let hover_border = pctx.paper_slot_hover_border;
        div()
            .id(id)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_w_0()
            .px(px(3.0))
            .mx(px(-3.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(pctx.transparent)
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .text_size(font_size)
            .line_height(line_height)
            .font_weight(font_weight)
            .text_color(if is_placeholder {
                pctx.paper_placeholder_ink
            } else {
                ink_color
            })
            .when(centered, |el| el.text_center())
            .when(!centered && rtl_align, |el| el.text_right())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.begin_preview_inline_edit(target_click.clone(), window, cx);
                }),
            )
            .child(display_text)
    }
}

/// Inline content-sized template slot (for contact fields, social links, dates,
/// and category labels) that expands to `active_width` while focused.
fn render_inline_paper_slot(
    pctx: &PaperEditCtx,
    slot_key: &str,
    target: PreviewEditTarget,
    display_text: String,
    is_placeholder: bool,
    active_width: Pixels,
    font_weight: FontWeight,
    ink_color: Rgba,
    underline: bool,
    rtl_align: bool,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let is_active = pctx.is_editing(&target);
    let id = el_id(format!("{}-{slot_key}", pctx.id_scope));

    if is_active {
        div()
            .id(id)
            .w(active_width)
            .px(px(4.0))
            .rounded(px(3.0))
            .bg(pctx.paper_slot_active_bg)
            .border_1()
            .border_color(pctx.focus_ring)
            .font_weight(font_weight)
            .text_color(ink_color)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(pctx.inline_input.clone())
    } else {
        let target_click = target;
        let hover_bg = pctx.paper_slot_hover_bg;
        let hover_border = pctx.paper_slot_hover_border;
        div()
            .id(id)
            .cursor(CursorStyle::IBeam)
            .px(px(3.0))
            .mx(px(-2.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(pctx.transparent)
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .font_weight(font_weight)
            .text_color(if is_placeholder {
                pctx.paper_placeholder_ink
            } else {
                ink_color
            })
            .when(underline && !is_placeholder, |el| el.underline())
            .when(rtl_align, |el| el.text_right())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.begin_preview_inline_edit(target_click.clone(), window, cx);
                }),
            )
            .child(display_text)
    }
}

fn render_paper_chip_button(
    pctx: &PaperEditCtx,
    key: &str,
    label: &'static str,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let scale = pctx.scale;
    let hover_bg = pctx.paper_action_hover_bg;
    let hover_fg = pctx.paper_text;
    let active_bg = pctx.paper_action_active_bg;
    div()
        .id(el_id(format!("{}-{key}", pctx.id_scope)))
        .cursor_pointer()
        .flex_shrink_0()
        .font_family("Inter")
        .px(px((5.5 * scale).max(5.0)))
        .py(px(1.0))
        .rounded(px(3.0))
        .bg(pctx.paper_action_bg)
        .border_1()
        .border_color(pctx.paper_action_border)
        .text_size(px((9.5 * scale).clamp(9.0, 10.5)))
        .line_height(px((12.5 * scale).clamp(11.5, 13.5)))
        .font_weight(FontWeight::MEDIUM)
        .text_color(pctx.paper_action_text)
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .active(move |s| s.bg(active_bg))
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
        .child(label)
}

fn render_paper_delete_chip(
    pctx: &PaperEditCtx,
    key: &str,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let scale = pctx.scale;
    let hover_bg = pctx.paper_delete_hover_bg;
    let active_bg = pctx.paper_delete_active_bg;
    div()
        .id(el_id(format!("{}-{key}", pctx.id_scope)))
        .cursor_pointer()
        .flex_shrink_0()
        .size(px((14.0 * scale).clamp(13.0, 14.5)))
        .rounded(px(3.0))
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
        .child(render_icon(
            IconName::Close,
            (9.5 * scale).clamp(8.5, 10.5),
            pctx.paper_delete_icon,
        ))
}

fn render_empty_section_prompt(
    pctx: &PaperEditCtx,
    key: &str,
    prompt: &'static str,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover_bg = pctx.paper_slot_hover_bg;
    let hover_border = pctx.paper_slot_hover_border;
    div()
        .id(el_id(format!("{}-{key}", pctx.id_scope)))
        .cursor_pointer()
        .w_full()
        .px(px(6.0))
        .py(px(4.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(pctx.paper_action_border)
        .bg(pctx.paper_empty_bg)
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .text_size(px((10.5 * pctx.scale).max(9.5)))
        .text_color(pctx.paper_placeholder_ink)
        .when(pctx.is_rtl, |el| el.text_right())
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
        .child(prompt)
}

// ---------------------------------------------------------------------------
// Static Read-Only Paper Fallback (used while Print PDF compiles first frame)
// ---------------------------------------------------------------------------

pub fn render_resume_paper(doc: &CvDocument, zoom: u32, target_width: f32, theme: &Theme) -> Div {
    let scale = (target_width / 750.0).clamp(0.45, zoom as f32 / 100.0 + 0.35);
    let paper_width = target_width;
    let language = doc.body.language;
    let is_rtl = language.is_rtl();

    let header = &doc.pii_header;
    let contact_items = header.contact_items();

    let enabled_links: Vec<&crate::contracts::SocialLink> = header
        .social_links
        .iter()
        .filter(|l| l.enabled && (!l.display_text.is_empty() || !l.url.is_empty()))
        .collect();

    let custom_fields: Vec<&crate::contracts::CustomHeaderField> = header
        .custom_fields
        .iter()
        .filter(|f| f.enabled && !f.value.is_empty())
        .collect();

    div()
        .w(px(paper_width))
        .min_h(px(1060.0 * scale))
        .p(px(44.0 * scale))
        .bg(theme.paper_bg)
        .text_color(theme.paper_text)
        .border_1()
        .border_color(theme.paper_border)
        .rounded(px(3.0))
        .shadow_md()
        .when(!is_rtl, |el| el.font_family("Libertinus Serif"))
        .when(is_rtl, |el| el.font_family("Amiri"))
        .flex()
        .flex_col()
        .gap(px(18.0 * scale))
        // Header
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .gap(px(4.0 * scale))
                .child(
                    div()
                        .text_size(px(22.0 * scale))
                        .font_weight(FontWeight::BOLD)
                        .child(if header.full_name.is_empty() {
                            if is_rtl {
                                "الاسم الكامل".to_string()
                            } else {
                                "YOUR NAME".to_string()
                            }
                        } else if is_rtl {
                            header.full_name.clone()
                        } else {
                            header.full_name.to_uppercase()
                        }),
                )
                .when_some(
                    header
                        .headline_job_title
                        .as_deref()
                        .filter(|s| !s.is_empty()),
                    |el, title| {
                        el.child(
                            div()
                                .text_size(px(13.5 * scale))
                                .text_color(theme.paper_secondary)
                                .child(title.to_string()),
                        )
                    },
                )
                .when(!contact_items.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(11.5 * scale))
                            .text_color(theme.paper_muted)
                            .child(contact_items.join("  |  ")),
                    )
                })
                .when(!enabled_links.is_empty(), |el| {
                    let mut links_row = div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_wrap()
                        .gap(px(8.0 * scale))
                        .text_size(px(11.5 * scale))
                        .text_color(theme.paper_link);

                    for (idx, link) in enabled_links.iter().enumerate() {
                        if idx > 0 {
                            links_row =
                                links_row.child(div().text_color(theme.paper_divider).child("|"));
                        }
                        let text = if !link.display_text.is_empty() {
                            link.display_text.clone()
                        } else {
                            link.url.clone()
                        };
                        links_row = links_row.child(div().underline().child(text));
                    }
                    el.child(links_row)
                })
                .when(!custom_fields.is_empty(), |el| {
                    let custom_line: Vec<String> = custom_fields
                        .iter()
                        .map(|f| format!("{}: {}", f.label, f.value))
                        .collect();
                    el.child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.paper_muted)
                            .child(custom_line.join("  |  ")),
                    )
                }),
        )
        // Body sections
        .children(
            doc.body
                .sections
                .iter()
                .filter(|s| s.enabled)
                .map(|sec| render_paper_section(sec, language, scale, theme)),
        )
}

fn render_paper_section(sec: &CvSection, language: CvLanguage, scale: f32, theme: &Theme) -> Div {
    let is_rtl = language.is_rtl();
    let mut section_div = div().flex().flex_col().gap(px(8.0 * scale));

    // Section title with full-width bottom rule
    section_div = section_div.child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.0 * scale))
            .child(
                div()
                    .text_size(px(12.5 * scale))
                    .font_weight(FontWeight::BOLD)
                    .when(is_rtl, |el| el.text_right())
                    .child(if is_rtl {
                        sec.title.clone()
                    } else {
                        sec.title.to_uppercase()
                    }),
            )
            .child(div().w_full().h(px(1.0 * scale)).bg(theme.paper_rule)),
    );

    match &sec.kind {
        SectionKind::Summary { text } => {
            section_div = section_div.child(
                div()
                    .text_size(px(11.0 * scale))
                    .line_height(px(16.0 * scale))
                    .text_color(theme.paper_body)
                    .when(is_rtl, |el| el.text_right())
                    .child(text.clone()),
            );
        }
        SectionKind::TimelineEntries { entries } => {
            let mut list = div().flex().flex_col().gap(px(10.0 * scale));
            for entry in entries.iter().filter(|e| e.enabled) {
                list = list.child(render_paper_entry(entry, language, scale));
            }
            section_div = section_div.child(list);
        }
        SectionKind::CategorizedInlineList { categories } => {
            let mut list = div().flex().flex_col().gap(px(4.0 * scale));
            for cat in categories.iter().filter(|c| c.enabled) {
                list = list.child(render_paper_category(cat, is_rtl, scale));
            }
            section_div = section_div.child(list);
        }
        SectionKind::SimpleBulletList { items } => {
            let mut list = div().flex().flex_col().gap(px(4.0 * scale));
            for item in items.iter().filter(|i| i.enabled) {
                list = list.child(
                    div()
                        .flex()
                        .when(is_rtl, |el| el.flex_row_reverse())
                        .items_start()
                        .gap(px(6.0 * scale))
                        .text_size(px(10.5 * scale))
                        .line_height(px(15.0 * scale))
                        .child(div().child("•"))
                        .child(
                            div()
                                .flex_1()
                                .when(is_rtl, |el| el.text_right())
                                .child(item.text.clone()),
                        ),
                );
            }
            section_div = section_div.child(list);
        }
    }

    section_div
}

fn render_paper_entry(entry: &TimelineEntry, language: CvLanguage, scale: f32) -> Div {
    let is_rtl = language.is_rtl();
    let mut entry_div = div().flex().flex_col().gap(px(4.0 * scale));

    let header_row = div()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_start()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .when(is_rtl, |el| el.items_end())
                .child(
                    div()
                        .text_size(px(11.5 * scale))
                        .font_weight(FontWeight::BOLD)
                        .child(entry.primary_heading.clone()),
                )
                .when_some(
                    entry.secondary_heading.as_deref().filter(|s| !s.is_empty()),
                    |el, role| el.child(div().text_size(px(11.0 * scale)).child(role.to_string())),
                ),
        )
        .child(
            div()
                .text_size(px(11.0 * scale))
                .font_weight(FontWeight::MEDIUM)
                .child(entry.date_range_for(language)),
        );

    entry_div = entry_div.child(header_row);

    let active_bullets: Vec<_> = entry.bullets.iter().filter(|b| b.enabled).collect();
    if !active_bullets.is_empty() {
        let mut bullets_list = div()
            .flex()
            .flex_col()
            .gap(px(3.0 * scale))
            .when(!is_rtl, |el| el.pl(px(10.0 * scale)))
            .when(is_rtl, |el| el.pr(px(10.0 * scale)));
        for bullet in active_bullets {
            bullets_list = bullets_list.child(
                div()
                    .flex()
                    .when(is_rtl, |el| el.flex_row_reverse())
                    .items_start()
                    .gap(px(6.0 * scale))
                    .text_size(px(10.5 * scale))
                    .line_height(px(15.0 * scale))
                    .child(div().child("•"))
                    .child(
                        div()
                            .flex_1()
                            .when(is_rtl, |el| el.text_right())
                            .child(bullet.text.clone()),
                    ),
            );
        }
        entry_div = entry_div.child(bullets_list);
    }

    entry_div
}

fn render_paper_category(cat: &SkillCategoryItem, is_rtl: bool, scale: f32) -> Div {
    div()
        .flex()
        .when(is_rtl, |el| el.flex_row_reverse())
        .items_start()
        .gap(px(6.0 * scale))
        .text_size(px(10.5 * scale))
        .line_height(px(15.0 * scale))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(format!("{}:", cat.category_label)),
        )
        .child(
            div()
                .flex_1()
                .when(is_rtl, |el| el.text_right())
                .child(cat.joined_items()),
        )
}
