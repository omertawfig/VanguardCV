use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::contracts::{CvDocument, DocumentId};
use crate::ui::components::ui::{
    IconName, el_id, render_brand_logo_badge, render_icon, tooltip_view,
};
use crate::ui::theme::{RADIUS_MD, TEXT_SM, TEXT_XS, Theme};
use crate::ui::workspace::{WorkspaceView, WorkspaceViewPage};
use crate::updater::UpdateStatus;

const COLLAPSED_SIDEBAR_W: f32 = 56.0;

pub fn render_sidebar(workspace: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> AnyElement {
    let theme = &workspace.theme;
    let expanded = workspace.is_sidebar_visible();
    let expanded_w = workspace.expanded_sidebar_width();
    let anim_gen = workspace.sidebar_anim_gen;
    let current_view = workspace.current_view;
    let total_docs = workspace.documents.len();
    let pending_proposals = workspace.active_proposals_slice().len();
    let enabled_skills = workspace.enabled_skills_count();
    let ai_running = workspace.ai_state.is_running;
    let is_compact = workspace.viewport_width < 1020.0;
    let brand_cv_accent = theme.brand_badge_accent;

    let open_docs = workspace.open_documents();
    let on_cv_view = matches!(
        current_view,
        WorkspaceViewPage::Editor | WorkspaceViewPage::Preview | WorkspaceViewPage::Privacy
    );
    let library_active = current_view == WorkspaceViewPage::Library
        || (on_cv_view && open_docs.is_empty());

    let header = if expanded {
        div()
            .flex_shrink_0()
            .w(px(expanded_w))
            .h(px(54.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .id("brand-btn")
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(if is_compact { px(8.0) } else { px(10.0) })
                    .px(px(4.0))
                    .py(px(4.0))
                    .rounded(px(RADIUS_MD))
                    .hover(|s| s.bg(theme.hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate_to(WorkspaceViewPage::Library, cx);
                        cx.notify();
                    }))
                    .child(render_brand_logo_badge(32.0, 27.0, 8.0, theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_size(if is_compact { px(14.5) } else { px(15.5) })
                                    .line_height(px(18.0))
                                    .text_color(theme.text)
                                    .child("Vanguard")
                                    .child(div().text_color(brand_cv_accent).child("CV")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.secondary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child("Career workspace"),
                            ),
                    ),
            )
            .child(render_sidebar_toggle_button(true, anim_gen, theme, cx))
            .into_any_element()
    } else {
        div()
            .flex_shrink_0()
            .w_full()
            .h(px(54.0))
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(COLLAPSED_SIDEBAR_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(render_sidebar_toggle_button(false, anim_gen, theme, cx)),
            )
            .into_any_element()
    };

    let body: AnyElement = if expanded {
        let content = div()
            .id("sidebar")
            .flex_1()
            .min_h_0()
            .w(px(expanded_w))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .pt(px(14.0))
            .pb(px(18.0))
            .px(px(14.0))
            // Workspace section label
            .child(
                div()
                    .pb(px(6.0))
                    .px(px(6.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child("WORKSPACE"),
            )
            .child(render_nav_item(
                "nav-library",
                "CV library",
                IconName::Folder,
                library_active,
                Some(total_docs),
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Library, cx);
                    cx.notify();
                }),
            ))
            .when(!open_docs.is_empty(), |el| {
                el.child(
                    div()
                        .ml(px(14.0))
                        .pl(px(8.0))
                        .my(px(4.0))
                        .border_l_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(open_docs.iter().map(|doc| {
                            let is_active_doc =
                                on_cv_view && workspace.active_doc_id == Some(doc.id);
                            render_open_doc_nav_item(doc, is_active_doc, theme, cx)
                        })),
                )
            })
            .child(render_nav_item(
                "nav-jobs",
                "Job discovery",
                IconName::Briefcase,
                current_view == WorkspaceViewPage::Jobs,
                (!workspace.job_listings.is_empty()).then_some(workspace.job_listings.len()),
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Jobs, cx);
                    cx.notify();
                }),
            ))
            // Tools section label
            .child(
                div()
                    .pt(px(20.0))
                    .pb(px(6.0))
                    .px(px(6.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child("TOOLS"),
            )
            .child(render_nav_item(
                "nav-skills",
                "AI skills",
                IconName::Sparkles,
                current_view == WorkspaceViewPage::Skills,
                Some(enabled_skills),
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Skills, cx);
                    cx.notify();
                }),
            ))
            // Conditional AI status pills
            .when(ai_running || pending_proposals > 0, |el| {
                el.child(
                    div()
                        .mt(px(16.0))
                        .pt(px(14.0))
                        .border_t_1()
                        .border_color(theme.border_soft)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .when(pending_proposals > 0 && !ai_running, |el| {
                            el.child(
                                div()
                                    .id("sidebar-pending-proposals")
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(theme.accent_soft)
                                    .border_1()
                                    .border_color(theme.accent_border)
                                    .hover(|s| s.border_color(theme.focus_ring))
                                    .text_size(px(TEXT_XS))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent_text)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let target = this.primary_cv_view();
                                        this.navigate_to(target, cx);
                                        cx.notify();
                                    }))
                                    .child(render_icon(IconName::Sparkles, 12.0, theme.accent_icon))
                                    .child(format!(
                                        "{pending_proposals} AI {} to review",
                                        if pending_proposals == 1 {
                                            "edit"
                                        } else {
                                            "edits"
                                        }
                                    )),
                            )
                        })
                        .when(ai_running, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(theme.accent_soft)
                                    .border_1()
                                    .border_color(theme.accent_border)
                                    .text_size(px(TEXT_XS))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent_text)
                                    .child(render_icon(IconName::Sparkles, 12.0, theme.accent_icon))
                                    .child("AI tailoring running…"),
                            )
                        }),
                )
            })
            // Spacer
            .child(div().flex_1())
            // Footer: Update badge, Settings & Inspect payload
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when(workspace.should_show_update_notification(), |el| {
                        el.child(render_sidebar_update_notice(workspace, theme, cx))
                    })
                    .child(render_nav_item(
                        "nav-settings",
                        "Settings",
                        IconName::Settings,
                        current_view == WorkspaceViewPage::Settings,
                        None,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to(WorkspaceViewPage::Settings, cx);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .id("inspect-payload-btn")
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .p(px(8.0))
                            .rounded(px(6.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .hover(|s| s.bg(theme.hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_payload_dialog();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().flex_shrink_0().child(render_icon(
                                        IconName::Lock,
                                        14.0,
                                        theme.accent_icon,
                                    )))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text)
                                                    .child("Inspect payload"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(theme.muted)
                                                    .child("PII air-gap active"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_soft)
                                    .text_color(theme.accent_text)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("SAFE"),
                            ),
                    ),
            );

        if anim_gen > 0 {
            content
                .with_animation(
                    el_id(format!("sidebar-body-fade-{anim_gen}")),
                    Animation::new(Duration::from_millis(200))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    |el, delta| el.opacity(0.35 + 0.65 * delta),
                )
                .into_any_element()
        } else {
            content.into_any_element()
        }
    } else {
        // Retracted 56px slim icon rail
        let jobs_tip: SharedString = if workspace.job_listings.is_empty() {
            "Job discovery".into()
        } else {
            format!("Job discovery ({})", workspace.job_listings.len()).into()
        };
        let lib_tip: SharedString = format!("CV library ({total_docs})").into();
        let skills_tip: SharedString = format!("AI skills ({enabled_skills})").into();

        let rail = div()
            .id("sidebar-collapsed")
            .flex_1()
            .min_h_0()
            .w(px(COLLAPSED_SIDEBAR_W))
            .flex()
            .flex_col()
            .items_center()
            .overflow_y_scroll()
            .py(px(12.0))
            .px(px(10.0))
            .gap(px(6.0))
            .child(render_rail_nav_icon(
                "rail-nav-library",
                IconName::Folder,
                library_active,
                lib_tip,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Library, cx);
                    cx.notify();
                }),
            ))
            .when(!open_docs.is_empty(), |el| {
                el.children(open_docs.iter().map(|doc| {
                    let doc_id = doc.id;
                    let is_active_doc = on_cv_view && workspace.active_doc_id == Some(doc_id);
                    let icon = if doc.is_child() {
                        IconName::Branch
                    } else {
                        IconName::File
                    };
                    let tip: SharedString = format!("Open CV: {}", doc.title).into();
                    render_rail_open_doc_icon(doc_id, icon, is_active_doc, tip, theme, cx)
                }))
            })
            .child(render_rail_nav_icon(
                "rail-nav-jobs",
                IconName::Briefcase,
                current_view == WorkspaceViewPage::Jobs,
                jobs_tip,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Jobs, cx);
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .w(px(24.0))
                    .h(px(1.0))
                    .my(px(4.0))
                    .bg(theme.border_soft),
            )
            .child(render_rail_nav_icon(
                "rail-nav-skills",
                IconName::Sparkles,
                current_view == WorkspaceViewPage::Skills,
                skills_tip,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Skills, cx);
                    cx.notify();
                }),
            ))
            .when(ai_running || pending_proposals > 0, |el| {
                let ai_tip: SharedString = if ai_running {
                    "AI tailoring running…".into()
                } else {
                    format!(
                        "{pending_proposals} AI {} to review",
                        if pending_proposals == 1 {
                            "edit"
                        } else {
                            "edits"
                        }
                    )
                    .into()
                };
                el.child(
                    div()
                        .id("rail-ai-status")
                        .cursor_pointer()
                        .w(px(36.0))
                        .h(px(36.0))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.accent_soft)
                        .border_1()
                        .border_color(theme.accent_border)
                        .hover(|s| s.border_color(theme.focus_ring))
                        .flex()
                        .items_center()
                        .justify_center()
                        .tooltip(move |_window, cx| tooltip_view(ai_tip.clone(), cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_state.is_running {
                                let target = this.primary_cv_view();
                                this.navigate_to(target, cx);
                                cx.notify();
                            }
                        }))
                        .child(render_icon(IconName::Sparkles, 15.0, theme.accent_icon)),
                )
            })
            .child(div().flex_1())
            .when(workspace.should_show_update_notification(), |el| {
                el.child(render_rail_update_button(workspace, theme, cx))
            })
            .child(render_rail_nav_icon(
                "rail-nav-settings",
                IconName::Settings,
                current_view == WorkspaceViewPage::Settings,
                "Settings".into(),
                theme,
                cx.listener(|this, _, _, cx| {
                    this.navigate_to(WorkspaceViewPage::Settings, cx);
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .id("rail-inspect-payload-btn")
                    .cursor_pointer()
                    .w(px(36.0))
                    .h(px(36.0))
                    .rounded(px(RADIUS_MD))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .hover(|s| s.bg(theme.hover))
                    .active(|s| s.bg(theme.surface_elevated))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(|_window, cx| {
                        tooltip_view("Inspect outbound AI payload (PII air-gap active)", cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_payload_dialog();
                        cx.notify();
                    }))
                    .child(render_icon(IconName::Lock, 15.0, theme.accent_icon)),
            );

        if anim_gen > 0 {
            rail.with_animation(
                el_id(format!("sidebar-rail-fade-{anim_gen}")),
                Animation::new(Duration::from_millis(200)).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                |el, delta| el.opacity(0.35 + 0.65 * delta),
            )
            .into_any_element()
        } else {
            rail.into_any_element()
        }
    };

    let shell = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h_full()
        .overflow_hidden()
        .bg(theme.surface_soft)
        .border_r_1()
        .border_color(theme.border)
        .child(header)
        .child(body);

    if anim_gen > 0 {
        let (from_w, to_w) = if expanded {
            (COLLAPSED_SIDEBAR_W, expanded_w)
        } else {
            (expanded_w, COLLAPSED_SIDEBAR_W)
        };
        shell
            .with_animation(
                el_id(format!("sidebar-width-anim-{anim_gen}")),
                Animation::new(Duration::from_millis(210)).with_easing(|t| 1.0 - (1.0 - t).powi(4)),
                move |el, delta| el.w(px(from_w + (to_w - from_w) * delta)),
            )
            .into_any_element()
    } else {
        let target_w = if expanded {
            expanded_w
        } else {
            COLLAPSED_SIDEBAR_W
        };
        shell.w(px(target_w)).into_any_element()
    }
}

fn render_sidebar_toggle_button(
    expanded: bool,
    anim_gen: u64,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let (icon, tip, start_dx) = if expanded {
        (IconName::PanelLeftClose, "Collapse sidebar", 4.0_f32)
    } else {
        (IconName::PanelLeftOpen, "Expand sidebar", -4.0_f32)
    };
    let btn_size = 32.0_f32;
    let icon_size = 16.0_f32;

    let icon_wrap = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .child(render_icon(icon, icon_size, theme.secondary));

    let animated_icon: AnyElement = if anim_gen > 0 {
        icon_wrap
            .with_animation(
                el_id(format!("sidebar-toggle-icon-{anim_gen}")),
                Animation::new(Duration::from_millis(220)).with_easing(|t| 1.0 - (1.0 - t).powi(4)),
                move |el, delta| {
                    el.left(px(start_dx * (1.0 - delta)))
                        .opacity(0.35 + 0.65 * delta)
                },
            )
            .into_any_element()
    } else {
        icon_wrap.into_any_element()
    };

    div()
        .id("toggle-sidebar-btn")
        .cursor_pointer()
        .flex_shrink_0()
        .w(px(btn_size))
        .h(px(btn_size))
        .rounded(px(RADIUS_MD))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.transparent)
        .hover(|s| s.bg(theme.hover))
        .active(|s| s.bg(theme.surface_elevated))
        .tooltip(move |_window, cx| tooltip_view(tip, cx))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_sidebar();
            cx.notify();
        }))
        .child(animated_icon)
}

fn render_rail_nav_icon(
    id: &'static str,
    icon: IconName,
    is_active: bool,
    tooltip_text: SharedString,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .w(px(36.0))
        .h(px(36.0))
        .rounded(px(RADIUS_MD))
        .flex()
        .items_center()
        .justify_center()
        .bg(if is_active {
            theme.hover
        } else {
            theme.transparent
        })
        .hover(|s| s.bg(theme.hover))
        .active(|s| s.bg(theme.surface_elevated))
        .tooltip(move |_window, cx| tooltip_view(tooltip_text.clone(), cx))
        .on_click(on_click)
        .child(render_icon(
            icon,
            16.0,
            if is_active {
                theme.accent_icon
            } else {
                theme.secondary
            },
        ))
}

fn render_rail_open_doc_icon(
    doc_id: DocumentId,
    icon: IconName,
    is_active: bool,
    tooltip_text: SharedString,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let focus_ring = theme.focus_ring;
    let hover_bg = theme.hover;
    let active_bg = theme.surface_elevated;

    div()
        .id(el_id(format!("rail-open-doc-{doc_id}")))
        .cursor_pointer()
        .w(px(32.0))
        .h(px(30.0))
        .rounded(px(RADIUS_MD))
        .flex()
        .items_center()
        .justify_center()
        .bg(if is_active {
            theme.accent_soft
        } else {
            theme.surface
        })
        .border_1()
        .border_color(if is_active {
            theme.accent_border
        } else {
            theme.border_soft
        })
        .when(is_active, |el| {
            el.hover(move |s| s.border_color(focus_ring))
        })
        .when(!is_active, |el| el.hover(move |s| s.bg(hover_bg)))
        .active(move |s| s.bg(active_bg))
        .tooltip(move |_window, cx| tooltip_view(tooltip_text.clone(), cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.switch_to_open_document(doc_id, cx);
            cx.notify();
        }))
        .child(render_icon(
            icon,
            14.0,
            if is_active {
                theme.accent_icon
            } else {
                theme.secondary
            },
        ))
}

fn render_open_doc_nav_item(
    doc: &CvDocument,
    is_active: bool,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let doc_id = doc.id;
    let close_doc_id = doc.id;
    let icon = if doc.is_child() {
        IconName::Branch
    } else {
        IconName::File
    };
    let title_tip: SharedString = doc.title.clone().into();
    let hover_bg = theme.hover;
    let close_hover_bg = theme.del_bg;
    let close_hover_border = theme.accent_border;
    let close_active_bg = theme.surface_elevated;
    let close_icon_fg = if is_active {
        theme.secondary
    } else {
        theme.muted
    };

    div()
        .id(el_id(format!("nav-open-doc-{doc_id}")))
        .cursor_pointer()
        .w_full()
        .min_w_0()
        .h(px(32.0))
        .pl(px(7.0))
        .pr(px(4.0))
        .rounded(px(RADIUS_MD))
        .bg(if is_active {
            theme.hover
        } else {
            theme.transparent
        })
        .hover(move |s| s.bg(hover_bg))
        .active(|s| s.bg(theme.surface_elevated))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .tooltip(move |_window, cx| tooltip_view(title_tip.clone(), cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.switch_to_open_document(doc_id, cx);
            cx.notify();
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(7.0))
                .overflow_hidden()
                .child(div().flex_shrink_0().child(render_icon(
                    icon,
                    13.0,
                    if is_active {
                        theme.accent_icon
                    } else {
                        theme.secondary
                    },
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(TEXT_SM))
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.text
                        } else {
                            theme.secondary
                        })
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(doc.title.clone()),
                ),
        )
        .child(
            div()
                .id(el_id(format!("nav-open-doc-close-{close_doc_id}")))
                .cursor_pointer()
                .flex_shrink_0()
                .size(px(24.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(theme.transparent)
                .flex()
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(close_hover_bg).border_color(close_hover_border))
                .active(move |s| s.bg(close_active_bg))
                .tooltip(|_window, cx| tooltip_view("Close document", cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_open_document(close_doc_id, cx);
                    cx.notify();
                }))
                .child(render_icon(IconName::Close, 12.0, close_icon_fg)),
        )
}

fn render_nav_item(
    id: &'static str,
    label: &'static str,
    icon: IconName,
    is_active: bool,
    count: Option<usize>,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .h(px(34.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .bg(if is_active {
            theme.hover
        } else {
            theme.transparent
        })
        .hover(|s| s.bg(theme.hover))
        .active(|s| s.bg(theme.surface_elevated))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.0))
                .child(render_icon(
                    icon,
                    15.0,
                    if is_active {
                        theme.accent_icon
                    } else {
                        theme.secondary
                    },
                ))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.text
                        } else {
                            theme.secondary
                        })
                        .child(label),
                ),
        )
        .when_some(count, |el, c| {
            el.child(
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(if is_active {
                        theme.surface
                    } else {
                        theme.input
                    })
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_active { theme.text } else { theme.muted })
                    .child(c.to_string()),
            )
        })
}

fn render_sidebar_update_notice(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> AnyElement {
    let version_label = workspace
        .update_release
        .as_ref()
        .map(|r| format!("v{}", r.version))
        .unwrap_or_else(|| "new".to_string());

    match workspace.update_status {
        UpdateStatus::Available => {
            let accent_hover = theme.accent_hover;
            let hover_bg = theme.hover;
            let text_fg = theme.text;
            div()
                .id("sidebar-update-pill")
                .flex()
                .flex_col()
                .gap(px(7.0))
                .p(px(8.0))
                .rounded(px(RADIUS_MD))
                .bg(theme.accent_soft)
                .border_1()
                .border_color(theme.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_shrink_0().child(render_icon(
                            IconName::Download,
                            13.0,
                            theme.accent_icon,
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(TEXT_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.accent_text)
                                .child(format!("Update {version_label} available")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("sidebar-update-install-btn")
                                .cursor_pointer()
                                .flex_1()
                                .h(px(24.0))
                                .rounded(px(4.0))
                                .bg(theme.accent)
                                .hover(move |s| s.bg(accent_hover))
                                .active(|s| s.opacity(0.88))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.on_accent)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.install_available_update(cx);
                                }))
                                .child("Install"),
                        )
                        .child(
                            div()
                                .id("sidebar-update-skip-btn")
                                .cursor_pointer()
                                .h(px(24.0))
                                .px(px(9.0))
                                .rounded(px(4.0))
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .hover(move |s| s.bg(hover_bg).text_color(text_fg))
                                .active(|s| s.opacity(0.88))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.secondary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.skip_available_update();
                                    cx.notify();
                                }))
                                .child("Skip"),
                        ),
                )
                .into_any_element()
        }
        UpdateStatus::Downloading => div()
            .id("sidebar-update-pill")
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(8.0))
            .py(px(7.0))
            .rounded(px(RADIUS_MD))
            .bg(theme.accent_soft)
            .border_1()
            .border_color(theme.accent_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().flex_shrink_0().child(render_icon(
                        IconName::Download,
                        13.0,
                        theme.accent_icon,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(TEXT_SM))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent_text)
                            .child(format!("Downloading {version_label}…")),
                    ),
            )
            .child(
                div()
                    .text_size(px(TEXT_XS))
                    .text_color(theme.secondary)
                    .child(if workspace.update_install_after_download {
                        "Will install once verified"
                    } else {
                        "Preparing update in background"
                    }),
            )
            .into_any_element(),
        UpdateStatus::ReadyToInstall => div()
            .id("sidebar-update-pill")
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(8.0))
            .py(px(7.0))
            .rounded(px(RADIUS_MD))
            .bg(theme.add_bg)
            .border_1()
            .border_color(theme.add_text)
            .hover(|s| s.opacity(0.9))
            .active(|s| s.opacity(0.82))
            .on_click(cx.listener(|this, _, _, cx| {
                this.apply_downloaded_update(cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().flex_shrink_0().child(render_icon(
                        IconName::Download,
                        13.0,
                        theme.add_text,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(TEXT_SM))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.add_text)
                            .child(format!("Install update {version_label}")),
                    ),
            )
            .child(
                div()
                    .text_size(px(TEXT_XS))
                    .text_color(theme.secondary)
                    .child(if workspace.auto_update_enabled {
                        "Click to install · or on close"
                    } else {
                        "Click to install & restart"
                    }),
            )
            .into_any_element(),
        UpdateStatus::Installing => div()
            .id("sidebar-update-pill")
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(7.0))
            .rounded(px(RADIUS_MD))
            .bg(theme.add_bg)
            .border_1()
            .border_color(theme.add_text)
            .child(div().flex_shrink_0().child(render_icon(
                IconName::Download,
                13.0,
                theme.add_text,
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.add_text)
                    .child(format!("Installing {version_label}…")),
            )
            .into_any_element(),
        _ => div().into_any_element(),
    }
}

fn render_rail_update_button(
    workspace: &WorkspaceView,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> Stateful<Div> {
    let version_label = workspace
        .update_release
        .as_ref()
        .map(|r| format!("v{}", r.version))
        .unwrap_or_else(|| "new".to_string());
    let is_ready = matches!(
        workspace.update_status,
        UpdateStatus::ReadyToInstall | UpdateStatus::Installing
    );
    let is_clickable = matches!(
        workspace.update_status,
        UpdateStatus::Available | UpdateStatus::ReadyToInstall
    );
    let tip: SharedString = match workspace.update_status {
        UpdateStatus::Available => format!("Install update {version_label}").into(),
        UpdateStatus::Downloading => format!("Downloading update {version_label}…").into(),
        UpdateStatus::ReadyToInstall => {
            if workspace.auto_update_enabled {
                format!("Install update {version_label} now (or on close)").into()
            } else {
                format!("Install update {version_label} & restart").into()
            }
        }
        UpdateStatus::Installing => format!("Installing update {version_label}…").into(),
        _ => "Software update".into(),
    };

    let mut btn = div()
        .id("rail-update-pill")
        .w(px(36.0))
        .h(px(36.0))
        .rounded(px(RADIUS_MD))
        .bg(if is_ready {
            theme.add_bg
        } else {
            theme.accent_soft
        })
        .border_1()
        .border_color(if is_ready {
            theme.add_text
        } else {
            theme.accent_border
        })
        .flex()
        .items_center()
        .justify_center()
        .tooltip(move |_window, cx| tooltip_view(tip.clone(), cx))
        .child(render_icon(
            IconName::Download,
            15.0,
            if is_ready {
                theme.add_text
            } else {
                theme.accent_icon
            },
        ));

    if is_clickable {
        btn = btn
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .active(|s| s.opacity(0.82))
            .on_click(cx.listener(|this, _, _, cx| {
                this.install_available_update(cx);
            }));
    }

    btn
}
