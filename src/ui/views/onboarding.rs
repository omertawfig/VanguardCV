use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::contracts::AiProviderKind;
use crate::ui::components::ui::{
    BadgeShape, ButtonVariant, IconName, el_id, render_brand_logo_badge, render_button,
    render_decorated_input_box, render_icon, render_icon_button, render_pill_badge,
};
use crate::ui::theme::{RADIUS_LG, RADIUS_MD, Theme, ThemeMode};
use crate::ui::workspace::{OnboardingStep, PreferredEditMode, WorkspaceView};

pub fn render_onboarding_view(
    workspace: &WorkspaceView,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let theme = &workspace.theme;
    let viewport_w = workspace.viewport_width.max(360.0);
    let pad_x = if viewport_w < 720.0 { 16.0 } else { 32.0 };
    let page_w = viewport_w.min(1080.0);
    let content_w = (page_w - pad_x * 2.0).max(280.0);
    let step = workspace.onboarding_step;
    let is_compact = viewport_w < 760.0;

    div()
        .id("onboarding-scroll-shell")
        .size_full()
        .overflow_y_scroll()
        .bg(theme.canvas)
        .child(
            div()
                .w(px(viewport_w))
                .min_h_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(page_w))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .px(px(pad_x))
                        .pt(px(24.0))
                        .pb(px(48.0))
                        .gap(px(20.0))
                        // Top bar: Brand + Stepper + Theme toggle + Skip setup
                        .child(render_onboarding_header(
                            step,
                            content_w,
                            is_compact,
                            theme,
                            cx,
                        ))
                        // Active Step Body
                        .child(match step {
                            OnboardingStep::EditMode => {
                                render_step_edit_mode(workspace, content_w, theme, cx)
                            }
                            OnboardingStep::ConnectAi => {
                                render_step_connect_ai(workspace, content_w, theme, cx)
                            }
                            OnboardingStep::Ready => {
                                render_step_ready(workspace, content_w, theme, cx)
                            }
                        })
                        // Step Navigation Footer
                        .child(render_onboarding_footer(
                            workspace,
                            step,
                            content_w,
                            theme,
                            cx,
                        )),
                ),
        )
}

fn render_onboarding_header(
    step: OnboardingStep,
    content_w: f32,
    is_compact: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let steps = [
        (OnboardingStep::EditMode, "1", "Editing mode"),
        (OnboardingStep::ConnectAi, "2", "AI connection"),
        (OnboardingStep::Ready, "3", "Start"),
    ];
    let current_idx = step.index();

    div()
        .w(px(content_w))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .w(px(content_w))
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(12.0))
                // Brand
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(render_brand_logo_badge(32.0, 22.0, 8.0, theme))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.text)
                                        .child("VanguardCV"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted)
                                        .child("Workspace setup"),
                                ),
                        ),
                )
                // Step indicator pills (desktop inline)
                .when(!is_compact, |row| {
                    row.child(render_step_pills(&steps, step, current_idx, theme, cx))
                })
                // Right controls: Theme toggle + Skip
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_icon_button(
                            "onboarding-theme-toggle-btn",
                            if theme.mode == ThemeMode::Dark {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            },
                            "Toggle dark/light theme",
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_theme();
                                cx.notify();
                            }),
                        ))
                        .child(render_button(
                            "onboarding-skip-top-btn",
                            "Skip setup",
                            None,
                            ButtonVariant::Ghost,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.complete_onboarding();
                                cx.notify();
                            }),
                        )),
                ),
        )
        .when(is_compact, |col| {
            col.child(render_step_pills(&steps, step, current_idx, theme, cx))
        })
}

fn render_step_pills(
    steps: &[(OnboardingStep, &'static str, &'static str)],
    active: OnboardingStep,
    active_idx: usize,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(6.0))
        .children(steps.iter().enumerate().map(|(idx, (s, num, label))| {
            let target = *s;
            let is_active = target == active;
            let is_done = idx < active_idx;
            div()
                .id(el_id(format!("onboarding-step-pill-{idx}")))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(5.0))
                .rounded_full()
                .bg(if is_active {
                    theme.surface
                } else {
                    theme.transparent
                })
                .border_1()
                .border_color(if is_active {
                    theme.accent_border
                } else {
                    theme.border_soft
                })
                .hover(|st| st.bg(theme.hover))
                .active(|st| st.bg(theme.surface_elevated))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_onboarding_step(target);
                    cx.notify();
                }))
                .child(
                    div()
                        .size(px(18.0))
                        .rounded_full()
                        .bg(if is_active {
                            theme.accent
                        } else if is_done {
                            theme.add_bg
                        } else {
                            theme.input
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if is_active {
                            theme.on_accent
                        } else if is_done {
                            theme.add_text
                        } else {
                            theme.muted
                        })
                        .child(if is_done {
                            render_icon(IconName::Check, 10.0, theme.add_text).into_any_element()
                        } else {
                            (*num).into_any_element()
                        }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_active {
                            theme.text
                        } else {
                            theme.secondary
                        })
                        .child(*label),
                )
        }))
}

// ---------------------------------------------------------------------------
// Step 1: Choose Editing Mode + Live Miniature Editor Tab Preview
// ---------------------------------------------------------------------------

fn render_step_edit_mode(
    workspace: &WorkspaceView,
    content_w: f32,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let active_mode = workspace.preferred_edit_mode;
    let stack_cols = content_w < 840.0;
    let left_w = if stack_cols {
        content_w
    } else {
        (content_w * 0.38).clamp(300.0, 368.0).floor()
    };
    let right_w = if stack_cols {
        content_w
    } else {
        (content_w - left_w - 20.0).max(320.0)
    };

    div()
        .w(px(content_w))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(18.0))
        // Step Title
        .child(
            div()
                .w(px(content_w))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child("Choose how you edit CVs"),
                )
                .child(
                    div()
                        .w(px(content_w.min(680.0)))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(theme.secondary)
                        .child(
                            "Select your preferred editing layout. Preview how your editor tab will look below — you can change this anytime in Settings.",
                        ),
                ),
        )
        // Selector + Live Editor Preview
        .child(
            div()
                .w(px(content_w))
                .flex()
                .when(stack_cols, |d| d.flex_col())
                .when(!stack_cols, |d| d.flex_row().items_start())
                .gap(px(20.0))
                // Left: 3 Editing Mode Cards
                .child(
                    div()
                        .w(px(left_w))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(render_onboarding_mode_card(
                            "onboarding-mode-both",
                            "Both editors",
                            Some("Default"),
                            "Structured cards on the left with a switchable Edit-on-page or Print PDF side panel.",
                            IconName::File,
                            active_mode == PreferredEditMode::Both,
                            left_w,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_preferred_edit_mode(PreferredEditMode::Both, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_onboarding_mode_card(
                            "onboarding-mode-standard",
                            "Standard editor only",
                            None,
                            "Edit inside structured section cards while the side panel stays a read-only Typst PDF preview.",
                            IconName::List,
                            active_mode == PreferredEditMode::StandardEditorOnly,
                            left_w,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_preferred_edit_mode(
                                    PreferredEditMode::StandardEditorOnly,
                                    cx,
                                );
                                cx.notify();
                            }),
                        ))
                        .child(render_onboarding_mode_card(
                            "onboarding-mode-pdf",
                            "PDF editor only",
                            None,
                            "Open CVs straight into the full-page A4 sheet for in-place editing and drag-and-drop reordering.",
                            IconName::Edit,
                            active_mode == PreferredEditMode::PdfEditorOnly,
                            left_w,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_preferred_edit_mode(PreferredEditMode::PdfEditorOnly, cx);
                                cx.notify();
                            }),
                        )),
                )
                // Right: Live Miniature Editor Tab Preview
                .child(render_live_editor_preview_card(active_mode, right_w, theme)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_onboarding_mode_card(
    id: &'static str,
    title: &'static str,
    tag: Option<&'static str>,
    description: &'static str,
    icon: IconName,
    selected: bool,
    width: f32,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(width))
        .flex_shrink_0()
        .cursor_pointer()
        .p(px(14.0))
        .rounded(px(RADIUS_LG))
        .bg(if selected {
            theme.surface_elevated
        } else {
            theme.surface
        })
        .border_1()
        .border_color(if selected {
            theme.accent_border
        } else {
            theme.border
        })
        .hover(|s| s.bg(theme.hover))
        .active(|s| s.bg(theme.surface_elevated))
        .on_click(on_click)
        .flex()
        .items_start()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .mt(px(1.0))
                        .size(px(34.0))
                        .rounded(px(RADIUS_MD))
                        .bg(if selected {
                            theme.accent_soft
                        } else {
                            theme.input
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent_border
                        } else {
                            theme.border_soft
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(render_icon(
                            icon,
                            16.0,
                            if selected {
                                theme.accent_icon
                            } else {
                                theme.secondary
                            },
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
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(title),
                                )
                                .when_some(tag, |row, badge| {
                                    row.child(render_pill_badge(
                                        badge,
                                        BadgeShape::Tag,
                                        theme.input,
                                        theme.secondary,
                                        theme.border_soft,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(theme.secondary)
                                .child(description),
                        ),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .mt(px(2.0))
                .size(px(18.0))
                .rounded_full()
                .bg(if selected {
                    theme.accent
                } else {
                    theme.input
                })
                .border_1()
                .border_color(if selected {
                    theme.accent
                } else {
                    theme.border_control
                })
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |d| {
                    d.child(render_icon(IconName::Check, 11.0, theme.on_accent))
                }),
        )
}

/// Renders a live miniature preview of how the user's Editor tab will look for
/// the selected [`PreferredEditMode`], using real `Theme` tokens for both
/// Dark and Light modes.
fn render_live_editor_preview_card(
    mode: PreferredEditMode,
    card_w: f32,
    theme: &Theme,
) -> Div {
    let inner_w = (card_w - 34.0).max(240.0);
    let (mode_label, caption) = match mode {
        PreferredEditMode::Both => (
            "Editor tab preview · Both editors",
            "Edit sections in structured cards on the left, or flip the wide side panel between Edit on page and Print PDF.",
        ),
        PreferredEditMode::StandardEditorOnly => (
            "Editor tab preview · Standard editor only",
            "Keep all edits in the structured card editor on the left while the side panel renders a read-only A4 Typst PDF.",
        ),
        PreferredEditMode::PdfEditorOnly => (
            "Editor tab preview · PDF editor only",
            "Opens CVs directly in the full-page A4 editor — click any line to edit inline and drag six-dot handles to reorder.",
        ),
    };

    div()
        .w(px(card_w))
        .flex_shrink_0()
        .overflow_hidden()
        .p(px(16.0))
        .rounded(px(RADIUS_LG))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Preview header
        .child(
            div()
                .w(px(inner_w))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(mode_label),
                )
                .child(render_pill_badge(
                    "Live layout",
                    BadgeShape::Tag,
                    theme.input,
                    theme.secondary,
                    theme.border_soft,
                )),
        )
        // Miniature VanguardCV Editor Window Frame
        .child(
            div()
                .w(px(inner_w))
                .overflow_hidden()
                .rounded(px(RADIUS_MD))
                .bg(theme.canvas)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                // Mini Topbar
                .child(
                    div()
                        .w_full()
                        .h(px(28.0))
                        .px(px(10.0))
                        .bg(theme.surface_soft)
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .overflow_hidden()
                                .child(render_icon(IconName::ArrowLeft, 10.0, theme.muted))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(theme.muted)
                                        .child("CV library"),
                                )
                                .child(render_icon(IconName::Chevron, 9.0, theme.muted))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .truncate()
                                        .child("Jordan Blake — Master CV"),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(3.0))
                                        .text_size(px(9.0))
                                        .text_color(theme.muted)
                                        .child(render_icon(IconName::Lock, 9.0, theme.accent_icon))
                                        .child("Saved locally"),
                                )
                                .child(render_icon(IconName::Undo, 10.0, theme.muted))
                                .child(render_icon(IconName::Redo, 10.0, theme.muted))
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(3.0))
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border_soft)
                                        .text_size(px(9.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.text)
                                        .child("Export"),
                                ),
                        ),
                )
                // Mini Workspace Body (Mini Rail + Mode Canvas)
                .child({
                    let show_rail = inner_w >= 380.0;
                    let canvas_w = (inner_w - if show_rail { 34.0 } else { 0.0 }).max(200.0);
                    div()
                        .w_full()
                        .h(px(336.0))
                        .flex()
                        .flex_row()
                        .overflow_hidden()
                        // Mini Icon Rail Sidebar
                        .when(show_rail, |row| {
                            row.child(
                                div()
                                    .w(px(34.0))
                                    .flex_shrink_0()
                                    .h_full()
                                    .py(px(10.0))
                                    .bg(theme.surface_soft)
                                    .border_r_1()
                                    .border_color(theme.border)
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .size(px(20.0))
                                                    .rounded(px(5.0))
                                                    .bg(theme.accent_soft)
                                                    .border_1()
                                                    .border_color(theme.accent_border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(render_icon(
                                                        IconName::Folder,
                                                        10.0,
                                                        theme.accent_icon,
                                                    )),
                                            )
                                            .child(render_icon(
                                                IconName::Briefcase,
                                                10.0,
                                                theme.muted,
                                            ))
                                            .child(render_icon(
                                                IconName::Sparkles,
                                                10.0,
                                                theme.muted,
                                            )),
                                    )
                                    .child(render_icon(IconName::Settings, 10.0, theme.muted)),
                            )
                        })
                        // Mode-Specific Editor Content
                        .child(match mode {
                            PreferredEditMode::Both => {
                                render_mini_split_workspace(true, canvas_w, theme)
                            }
                            PreferredEditMode::StandardEditorOnly => {
                                render_mini_split_workspace(false, canvas_w, theme)
                            }
                            PreferredEditMode::PdfEditorOnly => {
                                render_mini_pdf_only_workspace(theme)
                            }
                        })
                }),
        )
        // Caption
        .child(
            div()
                .w(px(inner_w))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(theme.secondary)
                .child(caption),
        )
}

/// Miniature split workspace for `Both` (interactive side sheet toggle) and
/// `StandardEditorOnly` (read-only Typst PDF side preview).
fn render_mini_split_workspace(allow_on_page_edit: bool, canvas_w: f32, theme: &Theme) -> Div {
    let side_pane_w = (canvas_w * 0.48).clamp(136.0, 248.0).floor();
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_row()
        .overflow_hidden()
        // Left: Structured CV Editor Column
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p(px(12.0))
                .bg(theme.canvas)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .overflow_hidden()
                // Mini Doc Header
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(9.0))
                                .text_color(theme.muted)
                                .child(render_icon(IconName::Shield, 9.0, theme.secondary))
                                .child("Master CV · 5 sections"),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .truncate()
                                .child("Jordan Blake — Master CV"),
                        ),
                )
                // Mini Action Row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(mini_chip("Edit with AI", false, theme))
                        .child(mini_chip("Hide preview", false, theme))
                        .child(mini_chip("+ Variation", true, theme)),
                )
                // Mini Local-only Contact Card
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(render_icon(IconName::Lock, 10.0, theme.accent_icon))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child("Contact header"),
                                ),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(theme.accent_soft)
                                .text_size(px(8.5))
                                .text_color(theme.accent_text)
                                .child("Local only"),
                        ),
                )
                // Mini Section Card (Experience)
                .child(
                    div()
                        .w_full()
                        .p(px(8.0))
                        .rounded(px(6.0))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(render_icon(IconName::Grip, 9.0, theme.muted))
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme.text)
                                                .child("EXPERIENCE"),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(18.0))
                                        .h(px(10.0))
                                        .rounded_full()
                                        .bg(theme.accent)
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .px(px(1.5))
                                        .child(
                                            div()
                                                .size(px(7.0))
                                                .rounded_full()
                                                .bg(theme.on_accent),
                                        ),
                                ),
                        )
                        // Nested Entry Card
                        .child(
                            div()
                                .w_full()
                                .p(px(7.0))
                                .rounded(px(5.0))
                                .bg(theme.section_tray)
                                .border_1()
                                .border_color(theme.border_soft)
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .size(px(10.0))
                                                        .rounded(px(2.5))
                                                        .bg(theme.accent)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(render_icon(
                                                            IconName::CheckboxCheck,
                                                            7.0,
                                                            theme.on_accent,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(theme.text)
                                                        .truncate()
                                                        .child("Acme Security"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(8.5))
                                                .text_color(theme.muted)
                                                .child("2022–Present"),
                                        ),
                                )
                                .child(mini_editor_bullet(
                                    "Led zero-trust architecture reviews across 12 services",
                                    theme,
                                ))
                                .child(mini_editor_bullet(
                                    "Cut incident triage latency by 40% via automation",
                                    theme,
                                )),
                        ),
                )
                // Mini Collapsed Section Card (Education)
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(render_icon(IconName::Grip, 9.0, theme.muted))
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.secondary)
                                        .child("EDUCATION · 1 entry"),
                                ),
                        )
                        .child(render_icon(IconName::Chevron, 9.0, theme.muted)),
                ),
        )
        // Right: Wide Side PDF Pane (Switchable vs Read-Only)
        .child(
            div()
                .w(px(side_pane_w))
                .flex_shrink_0()
                .h_full()
                .bg(theme.surface_soft)
                .border_l_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                // Pane Header Toolbar
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.0))
                        .child(if allow_on_page_edit {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .p(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.input)
                                        .border_1()
                                        .border_color(theme.border_soft)
                                        .flex()
                                        .items_center()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.5))
                                                .rounded(px(3.0))
                                                .bg(theme.surface_elevated)
                                                .text_size(px(8.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text)
                                                .child("Edit on page"),
                                        )
                                        .child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.5))
                                                .text_size(px(8.5))
                                                .text_color(theme.muted)
                                                .child("PDF"),
                                        ),
                                )
                                .child(mini_page_count_tag(theme))
                        } else {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(render_icon(IconName::File, 10.0, theme.accent_icon))
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child("Print PDF"),
                                )
                                .child(mini_page_count_tag(theme))
                        })
                        .child(
                            div()
                                .text_size(px(8.5))
                                .text_color(theme.muted)
                                .child("100%"),
                        ),
                )
                // Miniature A4 Paper Sheet
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p(px(10.0))
                        .flex()
                        .justify_center()
                        .overflow_hidden()
                        .child(render_mini_a4_paper(allow_on_page_edit, false, theme)),
                )
                // Pane Footer
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(5.0))
                        .border_t_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(8.5))
                        .text_color(theme.muted)
                        .child(render_icon(
                            if allow_on_page_edit {
                                IconName::Edit
                            } else {
                                IconName::Lock
                            },
                            8.5,
                            theme.muted,
                        ))
                        .child(if allow_on_page_edit {
                            "Click text on page to edit"
                        } else {
                            "A4 Typst · Read-only preview"
                        }),
                ),
        )
}

/// Miniature full-page interactive PDF editor workspace for `PdfEditorOnly`.
fn render_mini_pdf_only_workspace(theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(12.0))
        .bg(theme.canvas)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .overflow_hidden()
        // Mini Full-Page Header + Action Bar
        .child(
            div()
                .w_full()
                .max_w(px(440.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text)
                                .child("Jordan Blake — Master CV"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(mini_chip("Edit with AI", false, theme))
                                .child(mini_chip("Translate", false, theme))
                                .child(mini_chip("+ Variation", true, theme)),
                        ),
                )
                // Mini Sheet Mode Toolbar
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .p(px(1.5))
                                        .rounded(px(4.0))
                                        .bg(theme.input)
                                        .flex()
                                        .items_center()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .rounded(px(3.0))
                                                .bg(theme.surface_elevated)
                                                .text_size(px(8.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text)
                                                .child("Edit on page"),
                                        )
                                        .child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .text_size(px(8.5))
                                                .text_color(theme.muted)
                                                .child("Print PDF"),
                                        ),
                                )
                                .child(mini_page_count_tag(theme))
                                .child(
                                    div()
                                        .text_size(px(8.5))
                                        .text_color(theme.muted)
                                        .child("Click text · Drag handles"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(8.5))
                                .text_color(theme.muted)
                                .child("- 100% +"),
                        ),
                ),
        )
        // Centered Wide Interactive A4 Paper Sheet
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .max_w(px(370.0))
                .overflow_hidden()
                .child(render_mini_a4_paper(true, true, theme)),
        )
}

fn render_mini_a4_paper(interactive: bool, wide: bool, theme: &Theme) -> Div {
    let pad_x = if wide { 16.0 } else { 10.0 };
    let pad_y = if wide { 12.0 } else { 9.0 };
    let text_xs = if wide { 8.5 } else { 7.5 };

    div()
        .w_full()
        .h_full()
        .px(px(pad_x))
        .py(px(pad_y))
        .rounded(px(3.0))
        .bg(theme.paper_bg)
        .border_1()
        .border_color(theme.paper_border)
        .shadow_md()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(6.0))
        // Paper Name & Contact Header
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(if wide { 12.0 } else { 10.0 }))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.paper_text)
                        .child("JORDAN BLAKE"),
                )
                .child(
                    div()
                        .text_size(px(text_xs))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.paper_secondary)
                        .child("Offensive Security Engineer"),
                )
                .child(
                    div()
                        .text_size(px(if wide { 7.5 } else { 6.5 }))
                        .text_color(theme.paper_muted)
                        .child(if interactive {
                            "Remote  |  +1 555-847-2991  |  jordan@example.com"
                        } else {
                            "Remote · +1 555-847-2991 · jordan@example.com"
                        }),
                ),
        )
        // Paper Section: Experience
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .w_full()
                        .pb(px(2.0))
                        .border_b_1()
                        .border_color(theme.paper_rule)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .when(interactive, |d| {
                                    d.child(render_icon(IconName::Grip, 7.5, theme.paper_divider))
                                })
                                .child(
                                    div()
                                        .text_size(px(text_xs))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.paper_text)
                                        .child("PROFESSIONAL EXPERIENCE"),
                                ),
                        )
                        .when(interactive, |row| {
                            row.child(mini_paper_chip("+ Entry", theme))
                        }),
                )
                // Role Row
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .when(interactive, |d| {
                                    d.child(render_icon(IconName::Grip, 7.5, theme.paper_divider))
                                })
                                .child(
                                    div()
                                        .text_size(px(text_xs))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.paper_text)
                                        .child("Acme Security"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(if wide { 7.5 } else { 6.5 }))
                                .text_color(theme.paper_muted)
                                .child("Mar 2022 – Present"),
                        ),
                )
                // Bullet 1 (Highlighted inline-edit slot when interactive!)
                .child(
                    div()
                        .w_full()
                        .px(px(if interactive { 4.0 } else { 0.0 }))
                        .py(px(if interactive { 2.5 } else { 1.0 }))
                        .rounded(px(2.5))
                        .when(interactive, |d| {
                            d.bg(if wide {
                                theme.paper_slot_active_bg
                            } else {
                                theme.paper_slot_hover_bg
                            })
                            .border_1()
                            .border_color(if wide {
                                theme.accent_border
                            } else {
                                theme.paper_slot_hover_border
                            })
                        })
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .when(interactive, |d| {
                            d.child(render_icon(IconName::Grip, 7.0, theme.paper_divider))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(text_xs))
                                .text_color(theme.paper_body)
                                .truncate()
                                .child("• Led zero-trust architecture reviews across 12 services"),
                        ),
                )
                // Bullet 2
                .child(
                    div()
                        .w_full()
                        .px(px(if interactive { 4.0 } else { 0.0 }))
                        .py(px(1.0))
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .when(interactive, |d| {
                            d.child(render_icon(IconName::Grip, 7.0, theme.paper_divider))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(text_xs))
                                .text_color(theme.paper_body)
                                .truncate()
                                .child("• Built automated triage reducing response time by 40%"),
                        ),
                )
                // Bullet 3
                .child(
                    div()
                        .w_full()
                        .px(px(if interactive { 4.0 } else { 0.0 }))
                        .py(px(1.0))
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .when(interactive, |d| {
                            d.child(render_icon(IconName::Grip, 7.0, theme.paper_divider))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(text_xs))
                                .text_color(theme.paper_body)
                                .truncate()
                                .child("• Authored 15+ custom detection rules for cloud telemetry"),
                        ),
                ),
        )
        // Paper Section: Skills
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .w_full()
                        .pb(px(2.0))
                        .border_b_1()
                        .border_color(theme.paper_rule)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(text_xs))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.paper_text)
                                .child("SKILLS"),
                        )
                        .when(interactive, |row| {
                            row.child(mini_paper_chip("+ Category", theme))
                        }),
                )
                .child(
                    div()
                        .text_size(px(text_xs))
                        .text_color(theme.paper_body)
                        .truncate()
                        .child("Security: Rust · Python · Cloud IAM · Kubernetes · SIEM"),
                ),
        )
}

fn mini_chip(label: &'static str, primary: bool, theme: &Theme) -> Div {
    div()
        .px(px(6.0))
        .py(px(2.5))
        .rounded(px(3.5))
        .bg(if primary { theme.accent } else { theme.surface })
        .border_1()
        .border_color(if primary { theme.accent } else { theme.border })
        .text_size(px(8.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if primary {
            theme.on_accent
        } else {
            theme.secondary
        })
        .child(label)
}

fn mini_page_count_tag(theme: &Theme) -> Div {
    div()
        .px(px(5.0))
        .py(px(1.5))
        .rounded(px(3.0))
        .bg(theme.add_bg)
        .text_size(px(8.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.add_text)
        .child("1 page")
}

fn mini_paper_chip(label: &'static str, theme: &Theme) -> Div {
    div()
        .px(px(4.5))
        .py(px(1.0))
        .rounded(px(2.5))
        .bg(theme.paper_action_bg)
        .border_1()
        .border_color(theme.paper_action_border)
        .text_size(px(7.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.paper_action_text)
        .child(label)
}

fn mini_editor_bullet(text: &'static str, theme: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(5.0))
        .child(render_icon(IconName::Grip, 8.0, theme.muted))
        .child(
            div()
                .size(px(9.0))
                .rounded(px(2.0))
                .bg(theme.checkbox_quiet_bg)
                .border_1()
                .border_color(theme.checkbox_quiet_border)
                .flex()
                .items_center()
                .justify_center()
                .child(render_icon(IconName::CheckboxCheck, 6.5, theme.text)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(9.5))
                .text_color(theme.secondary)
                .truncate()
                .child(text),
        )
}

// ---------------------------------------------------------------------------
// Step 2: Connect AI Provider (Optional)
// ---------------------------------------------------------------------------

fn render_step_connect_ai(
    workspace: &WorkspaceView,
    content_w: f32,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let active_provider = workspace.active_provider;
    let auth = workspace.chatgpt_auth.clone();
    let chatgpt_ready = auth.is_ready_for_inference();
    let gemini_ready = workspace.gemini_key_configured;
    let auth_busy = workspace.auth_in_progress;
    let auth_error = workspace.auth_error.clone();
    let card_w = content_w.min(820.0);
    let inner_w = (card_w - 42.0).max(240.0);
    let stack_providers = inner_w < 540.0;
    let provider_w = if stack_providers {
        inner_w
    } else {
        ((inner_w - 12.0) / 2.0).floor().max(220.0)
    };
    let stack_input = inner_w < 560.0;

    let (cg_label, cg_bg, cg_fg, cg_border) = if chatgpt_ready {
        ("Connected", theme.add_bg, theme.add_text, theme.add_bg)
    } else if auth_busy {
        (
            "Waiting for browser…",
            theme.accent_soft,
            theme.accent_text,
            theme.accent_border,
        )
    } else {
        (
            "Not signed in",
            theme.surface,
            theme.muted,
            theme.border_soft,
        )
    };
    let (gm_label, gm_bg, gm_fg, gm_border) = if gemini_ready {
        ("API key saved", theme.add_bg, theme.add_text, theme.add_bg)
    } else {
        (
            "Not configured",
            theme.surface,
            theme.muted,
            theme.border_soft,
        )
    };

    div()
        .w(px(content_w))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(18.0))
        // Step Title
        .child(
            div()
                .w(px(card_w))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child("Connect an AI provider"),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(theme.secondary)
                        .child(
                            "Optional — connect ChatGPT or Google Gemini to tailor CVs for jobs, craft a CV from notes and photos, or translate between English and Arabic.",
                        ),
                ),
        )
        // Main AI Setup Card
        .child(
            div()
                .w(px(card_w))
                .flex_shrink_0()
                .overflow_hidden()
                .p(px(20.0))
                .rounded(px(RADIUS_LG))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap(px(16.0))
                // Provider Choice Cards
                .child(
                    div()
                        .w(px(inner_w))
                        .flex()
                        .when(stack_providers, |d| d.flex_col())
                        .when(!stack_providers, |d| d.flex_row())
                        .gap(px(12.0))
                        .child(render_onboarding_provider_option(
                            "onboarding-provider-chatgpt",
                            "Sign in with ChatGPT",
                            "Use your ChatGPT plan via official OpenAI OAuth.",
                            cg_label,
                            cg_bg,
                            cg_fg,
                            cg_border,
                            active_provider == AiProviderKind::ChatGpt,
                            provider_w,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_ai_provider(AiProviderKind::ChatGpt, cx);
                                cx.notify();
                            }),
                        ))
                        .child(render_onboarding_provider_option(
                            "onboarding-provider-gemini",
                            "Google Gemini API",
                            "Connect directly with your Google AI Studio API key.",
                            gm_label,
                            gm_bg,
                            gm_fg,
                            gm_border,
                            active_provider == AiProviderKind::GeminiApi,
                            provider_w,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_ai_provider(AiProviderKind::GeminiApi, cx);
                                cx.notify();
                            }),
                        )),
                )
                // Active Provider Action Area
                .child(match active_provider {
                    AiProviderKind::ChatGpt => div()
                        .w(px(inner_w))
                        .pt(px(14.0))
                        .border_t_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .when(!chatgpt_ready, |col| {
                            col.child(
                                div()
                                    .w(px(inner_w))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .flex_wrap()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(200.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text)
                                                    .child("Use your ChatGPT plan"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .line_height(px(17.5))
                                                    .text_color(theme.secondary)
                                                    .child(
                                                        "Opens OpenAI's official sign-in page in your browser and returns here automatically.",
                                                    ),
                                            ),
                                    )
                                    .child(render_button(
                                        "onboarding-chatgpt-signin-btn",
                                        if auth_busy {
                                            "Waiting for browser…"
                                        } else {
                                            "Continue with ChatGPT"
                                        },
                                        Some(IconName::Sparkles),
                                        ButtonVariant::Primary,
                                        auth_busy,
                                        theme,
                                        cx.listener(|this, _, _, cx| {
                                            this.start_chatgpt_sign_in(false, false, cx);
                                            cx.notify();
                                        }),
                                    )),
                            )
                        })
                        .when(chatgpt_ready, |col| {
                            let acct = auth
                                .email
                                .as_deref()
                                .filter(|e| !e.is_empty())
                                .or_else(|| auth.name.as_deref().filter(|n| !n.is_empty()))
                                .unwrap_or("ChatGPT account");
                            col.child(
                                div()
                                    .w(px(inner_w))
                                    .p(px(14.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(theme.add_bg)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(render_icon(
                                                IconName::Check,
                                                16.0,
                                                theme.add_text,
                                            ))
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
                                                            .text_color(theme.add_text)
                                                            .child(format!(
                                                                "Connected as {acct}"
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(theme.add_text)
                                                            .child(format!(
                                                                "Active model: {}",
                                                                workspace.active_model_display_name()
                                                            )),
                                                    ),
                                            ),
                                    )
                                    .child(render_button(
                                        "onboarding-chatgpt-signout-btn",
                                        "Sign out",
                                        None,
                                        ButtonVariant::Ghost,
                                        auth_busy,
                                        theme,
                                        cx.listener(|this, _, _, cx| {
                                            this.sign_out_chatgpt(cx);
                                            cx.notify();
                                        }),
                                    )),
                            )
                        })
                        .when_some(auth_error, |col, err| {
                            col.child(
                                div()
                                    .w(px(inner_w))
                                    .p(px(12.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(theme.del_bg)
                                    .border_1()
                                    .border_color(theme.del_text)
                                    .flex()
                                    .items_start()
                                    .gap(px(8.0))
                                    .child(render_icon(IconName::Shield, 15.0, theme.del_text))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.0))
                                            .line_height(px(17.0))
                                            .text_color(theme.del_text)
                                            .child(err),
                                    ),
                            )
                        }),
                    AiProviderKind::GeminiApi => div()
                        .w(px(inner_w))
                        .pt(px(14.0))
                        .border_t_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w(px(inner_w))
                                .flex()
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(200.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text)
                                                .child("Google Gemini API key"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(theme.secondary)
                                                .child(
                                                    "Paste an API key from Google AI Studio to enable Gemini models.",
                                                ),
                                        ),
                                )
                                .child(render_button(
                                    "onboarding-open-gemini-key-btn",
                                    "Get API key",
                                    Some(IconName::Arrow),
                                    ButtonVariant::Secondary,
                                    false,
                                    theme,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_gemini_api_key_page();
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .w(px(inner_w))
                                .flex()
                                .when(stack_input, |d| d.flex_col())
                                .when(!stack_input, |d| d.flex_row().items_center())
                                .gap(px(8.0))
                                .child(
                                    render_decorated_input_box(
                                        workspace.gemini_api_key_input.clone(),
                                        34.0,
                                        None,
                                        None,
                                        None,
                                        theme,
                                        cx,
                                    )
                                    .when(!stack_input, |d| d.flex_1())
                                    .when(stack_input, |d| d.w(px(inner_w))),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(render_button(
                                            "onboarding-toggle-gemini-vis-btn",
                                            if workspace.gemini_key_visible {
                                                "Hide"
                                            } else {
                                                "Show"
                                            },
                                            None,
                                            ButtonVariant::Secondary,
                                            false,
                                            theme,
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_gemini_key_visibility(cx);
                                                cx.notify();
                                            }),
                                        ))
                                        .child(render_button(
                                            "onboarding-save-gemini-btn",
                                            "Save & load models",
                                            Some(IconName::Check),
                                            ButtonVariant::Primary,
                                            false,
                                            theme,
                                            cx.listener(|this, _, _, cx| {
                                                this.save_gemini_api_key(cx);
                                                cx.notify();
                                            }),
                                        ))
                                        .when(gemini_ready, |row| {
                                            row.child(render_button(
                                                "onboarding-clear-gemini-btn",
                                                "Clear",
                                                Some(IconName::Trash),
                                                ButtonVariant::Ghost,
                                                false,
                                                theme,
                                                cx.listener(|this, _, _, cx| {
                                                    this.clear_gemini_api_key(cx);
                                                    cx.notify();
                                                }),
                                            ))
                                        }),
                                ),
                        )
                        .when(gemini_ready, |col| {
                            col.child(
                                div()
                                    .w(px(inner_w))
                                    .px(px(12.0))
                                    .py(px(10.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(theme.add_bg)
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(render_icon(IconName::Check, 15.0, theme.add_text))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.add_text)
                                            .child(format!(
                                                "Google Gemini ready · Active model: {}",
                                                workspace.active_model_display_name()
                                            )),
                                    ),
                            )
                        }),
                })
                // Privacy callout
                .child(
                    div()
                        .w(px(inner_w))
                        .p(px(12.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.input)
                        .border_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .items_start()
                        .gap(px(10.0))
                        .child(div().flex_shrink_0().pt(px(1.5)).child(render_icon(
                            IconName::Lock,
                            14.0,
                            theme.accent_icon,
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .line_height(px(17.5))
                                .text_color(theme.secondary)
                                .child(
                                    "Credentials are stored only in your OS credential manager (never SQLite). Your personal contact header is scrubbed locally before every AI request.",
                                ),
                        ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_onboarding_provider_option(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    badge: &'static str,
    badge_bg: Rgba,
    badge_fg: Rgba,
    badge_border: Rgba,
    selected: bool,
    width: f32,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(width))
        .flex_shrink_0()
        .cursor_pointer()
        .p(px(14.0))
        .rounded(px(RADIUS_MD))
        .bg(if selected { theme.hover } else { theme.input })
        .border_1()
        .border_color(if selected {
            theme.accent_border
        } else {
            theme.border_soft
        })
        .hover(|s| s.bg(theme.hover))
        .active(|s| s.bg(theme.surface_elevated))
        .on_click(on_click)
        .flex()
        .items_start()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(title),
                        )
                        .child(render_pill_badge(
                            badge,
                            BadgeShape::Pill,
                            badge_bg,
                            badge_fg,
                            badge_border,
                        )),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.5))
                        .text_color(theme.secondary)
                        .child(subtitle),
                ),
        )
        .when(selected, |d| {
            d.child(div().flex_shrink_0().pt(px(2.0)).child(render_icon(
                IconName::Check,
                15.0,
                theme.accent_icon,
            )))
        })
}

// ---------------------------------------------------------------------------
// Step 3: Ready to Start (Summary + Immediate First-Value Actions)
// ---------------------------------------------------------------------------

fn render_step_ready(
    workspace: &WorkspaceView,
    content_w: f32,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let card_w = content_w.min(820.0);
    let inner_w = (card_w - 42.0).max(240.0);
    let ai_ready = workspace.is_ai_configured();
    let mode_name = match workspace.preferred_edit_mode {
        PreferredEditMode::Both => "Both editors (default)",
        PreferredEditMode::StandardEditorOnly => "Standard editor only",
        PreferredEditMode::PdfEditorOnly => "PDF editor only",
    };
    let ai_summary = if ai_ready {
        format!(
            "{} · {}",
            workspace.active_provider_name(),
            workspace.active_model_display_name()
        )
    } else {
        "Not connected (local offline mode)".to_string()
    };

    div()
        .w(px(content_w))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(18.0))
        // Title
        .child(
            div()
                .w(px(card_w))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child("Your workspace is ready"),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(theme.secondary)
                        .child("Review your setup below, then pick how you want to add your first CV."),
                ),
        )
        // Selected Setup Summary Card
        .child(
            div()
                .w(px(card_w))
                .flex_shrink_0()
                .p(px(16.0))
                .rounded(px(RADIUS_LG))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(inner_w))
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(render_icon(IconName::Edit, 15.0, theme.accent_icon))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme.secondary)
                                        .child("Editing mode:"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(mode_name),
                                ),
                        )
                        .child(render_button(
                            "onboarding-change-mode-btn",
                            "Change",
                            None,
                            ButtonVariant::Ghost,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_onboarding_step(OnboardingStep::EditMode);
                                cx.notify();
                            }),
                        )),
                )
                .child(div().w(px(inner_w)).h(px(1.0)).bg(theme.border_soft))
                .child(
                    div()
                        .w(px(inner_w))
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(render_icon(
                                    IconName::Sparkles,
                                    15.0,
                                    if ai_ready {
                                        theme.add_text
                                    } else {
                                        theme.muted
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme.secondary)
                                        .child("AI engine:"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(ai_summary),
                                ),
                        )
                        .child(render_button(
                            "onboarding-change-ai-btn",
                            if ai_ready { "Change" } else { "Connect AI" },
                            None,
                            ButtonVariant::Ghost,
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_onboarding_step(OnboardingStep::ConnectAi);
                                cx.notify();
                            }),
                        )),
                ),
        )
        // First-Action Launch List
        .child(
            div()
                .w(px(card_w))
                .flex_shrink_0()
                .p(px(20.0))
                .rounded(px(RADIUS_LG))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Start your first Master CV"),
                )
                .child(render_launch_action_row(
                    "onboarding-start-import-btn",
                    IconName::Download,
                    "Import existing CV (PDF or DOCX)",
                    "Parse your current resume into structured sections with an interactive review step.",
                    "Import file",
                    inner_w,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.finish_onboarding_with_import(cx);
                        cx.notify();
                    }),
                ))
                .child(render_launch_action_row(
                    "onboarding-start-craft-ai-btn",
                    IconName::Sparkles,
                    "Craft CV from notes or photos with AI",
                    if ai_ready {
                        "Paste messages, bullet notes, or attach certificate photos to draft a complete Master CV."
                    } else {
                        "Requires an AI connection. Click to connect ChatGPT or Google Gemini first."
                    },
                    if ai_ready { "Craft with AI" } else { "Connect AI" },
                    inner_w,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        if ai_ready {
                            this.finish_onboarding_with_craft_ai(cx);
                        } else {
                            this.set_onboarding_step(OnboardingStep::ConnectAi);
                        }
                        cx.notify();
                    }),
                ))
                .child(render_launch_action_row(
                    "onboarding-start-template-btn",
                    IconName::Plus,
                    "Create starter Master CV",
                    "Start from a clean English or Arabic Master CV template and edit every section directly.",
                    "New template",
                    inner_w,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.finish_onboarding_with_template(cx);
                        cx.notify();
                    }),
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_launch_action_row(
    id: &'static str,
    icon: IconName,
    title: &'static str,
    subtitle: &'static str,
    cta: &'static str,
    width: f32,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let stack = width < 520.0;
    div()
        .id(id)
        .w(px(width))
        .flex_shrink_0()
        .cursor_pointer()
        .p(px(14.0))
        .rounded(px(RADIUS_MD))
        .bg(theme.input)
        .border_1()
        .border_color(theme.border_soft)
        .hover(|s| s.bg(theme.hover).border_color(theme.border))
        .active(|s| s.bg(theme.surface_elevated))
        .on_click(on_click)
        .flex()
        .when(stack, |d| d.flex_col().items_start())
        .when(!stack, |d| d.flex_row().items_center().justify_between())
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .mt(px(1.0))
                        .size(px(32.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(render_icon(icon, 15.0, theme.accent_icon)),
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
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.5))
                                .text_color(theme.secondary)
                                .child(subtitle),
                        ),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(5.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border_control)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text)
                .child(cta)
                .child(render_icon(IconName::Arrow, 12.0, theme.secondary)),
        )
}

// ---------------------------------------------------------------------------
// Shared Footer Bar
// ---------------------------------------------------------------------------

fn render_onboarding_footer(
    workspace: &WorkspaceView,
    step: OnboardingStep,
    content_w: f32,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    let footer_w = match step {
        OnboardingStep::EditMode => content_w,
        OnboardingStep::ConnectAi | OnboardingStep::Ready => content_w.min(820.0),
    };
    let ai_ready = workspace.is_ai_configured();

    div()
        .w(px(content_w))
        .flex()
        .justify_center()
        .child(
            div()
                .w(px(footer_w))
                .flex_shrink_0()
                .pt(px(14.0))
                .border_t_1()
                .border_color(theme.border_soft)
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(10.0))
                // Left action: Back (or subtle hint on step 1)
                .child(match step {
                    OnboardingStep::EditMode => div()
                        .text_size(px(12.0))
                        .text_color(theme.muted)
                        .child("You can change editing mode or AI settings anytime.")
                        .into_any_element(),
                    OnboardingStep::ConnectAi => render_button(
                        "onboarding-back-to-mode-btn",
                        "Back",
                        Some(IconName::ArrowLeft),
                        ButtonVariant::Secondary,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.set_onboarding_step(OnboardingStep::EditMode);
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
                    OnboardingStep::Ready => render_button(
                        "onboarding-back-to-ai-btn",
                        "Back",
                        Some(IconName::ArrowLeft),
                        ButtonVariant::Secondary,
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.set_onboarding_step(OnboardingStep::ConnectAi);
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
                })
                // Right action: Skip / Next / Finish
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(step == OnboardingStep::ConnectAi && !ai_ready, |row| {
                            row.child(render_button(
                                "onboarding-skip-ai-btn",
                                "Skip for now",
                                None,
                                ButtonVariant::Ghost,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.set_onboarding_step(OnboardingStep::Ready);
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(match step {
                            OnboardingStep::EditMode => render_button(
                                "onboarding-next-ai-btn",
                                "Continue",
                                Some(IconName::Arrow),
                                ButtonVariant::Primary,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.set_onboarding_step(OnboardingStep::ConnectAi);
                                    cx.notify();
                                }),
                            ),
                            OnboardingStep::ConnectAi => render_button(
                                "onboarding-next-ready-btn",
                                "Continue",
                                Some(IconName::Arrow),
                                ButtonVariant::Primary,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.set_onboarding_step(OnboardingStep::Ready);
                                    cx.notify();
                                }),
                            ),
                            OnboardingStep::Ready => render_button(
                                "onboarding-finish-library-btn",
                                "Go to CV library",
                                Some(IconName::Folder),
                                ButtonVariant::Primary,
                                false,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.complete_onboarding();
                                    cx.notify();
                                }),
                            ),
                        }),
                ),
        )
}
