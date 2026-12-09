use std::sync::atomic::{AtomicU8, Ordering};

use gpui::*;

// Shared typography scale (minimum 11px for desktop readability)
pub const TEXT_XS: f32 = 11.0;
pub const TEXT_SM: f32 = 12.0;
pub const TEXT_BASE: f32 = 13.0;
pub const TEXT_MD: f32 = 14.0;
pub const TEXT_LG: f32 = 16.0;

// Shared corner-radius scale
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 8.0;

// Cross-platform monospace family
pub const FONT_MONO: &str = "monospace";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

static ACTIVE_THEME_MODE: AtomicU8 = AtomicU8::new(0);

/// Sets the active UI theme mode globally so standalone entities like
/// [`crate::ui::text_input::TextInput`] automatically adapt to dark/light mode.
pub fn set_active_theme_mode(mode: ThemeMode) {
    ACTIVE_THEME_MODE.store(
        match mode {
            ThemeMode::Dark => 0,
            ThemeMode::Light => 1,
        },
        Ordering::Relaxed,
    );
}

/// Returns the currently active UI theme mode.
pub fn active_theme_mode() -> ThemeMode {
    match ACTIVE_THEME_MODE.load(Ordering::Relaxed) {
        1 => ThemeMode::Light,
        _ => ThemeMode::Dark,
    }
}

/// Returns the [`Theme`] palette matching the currently active UI theme mode.
pub fn active_theme() -> Theme {
    match active_theme_mode() {
        ThemeMode::Dark => Theme::dark(),
        ThemeMode::Light => Theme::light(),
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub mode: ThemeMode,
    pub canvas: Rgba,
    pub surface: Rgba,
    /// Stepped-up header surface for expanded top-level chapter cards.
    pub surface_elevated: Rgba,
    pub surface_soft: Rgba,
    /// Deeply recessed tray inside an expanded Level 1 section card so Level 2
    /// role/category cards float with unmistakable contrast.
    pub section_tray: Rgba,
    /// Gently recessed sub-tray inside an expanded Level 2 timeline entry for
    /// borderless Level 3 achievement rows.
    pub entry_tray: Rgba,
    pub input: Rgba,
    pub hover: Rgba,
    pub border: Rgba,
    pub border_soft: Rgba,
    /// Higher-contrast border (>= 3:1 WCAG 1.4.11) for interactive controls
    /// such as inputs, secondary buttons, checkboxes, and toggles.
    pub border_control: Rgba,
    /// Tailored neutral fill & border for checked Level 3 (`CheckboxTone::Quiet`)
    /// checkboxes so leaf points look crisp and intentional without crimson noise.
    pub checkbox_quiet_bg: Rgba,
    pub checkbox_quiet_border: Rgba,
    /// High-contrast focus indicator for active text inputs.
    pub focus_ring: Rgba,
    /// Soft translucent outer focus halo around active text inputs.
    pub focus_halo: Rgba,
    pub text: Rgba,
    /// Comfortable high-contrast prose foreground for leaf bullet points
    /// (WCAG AAA on `entry_tray` & `surface`, subtly calmer than bold titles).
    pub body_text: Rgba,
    pub secondary: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Rgba,
    /// Semantic >= 3:1 accent border for active drag slots, selected cards, and inline AI proposals.
    pub accent_border: Rgba,
    /// Semantic >= 3:1 accent icon foreground for icons rendered on `surface`, `input`, and `accent_soft`.
    pub accent_icon: Rgba,
    pub accent_text: Rgba,
    /// Foreground color used directly on solid `accent` fills.
    pub on_accent: Rgba,
    pub add_bg: Rgba,
    pub add_text: Rgba,
    pub del_bg: Rgba,
    pub del_text: Rgba,
    /// Code / JSON payload viewer surface & foreground (both themes >= 7:1).
    pub code_bg: Rgba,
    pub code_text: Rgba,
    /// Modal overlay backdrop scrim.
    pub backdrop: Rgba,
    /// Text selection highlight inside `TextInput`.
    pub selection_bg: Rgba,
    /// Brand emblem badge tokens.
    pub brand_badge_bg: Rgba,
    pub brand_badge_border: Rgba,
    pub brand_badge_accent: Rgba,
    /// A4 paper preview sheet & ink tokens (always white sheet + print ink in both modes).
    pub paper_bg: Rgba,
    pub paper_text: Rgba,
    pub paper_body: Rgba,
    pub paper_secondary: Rgba,
    pub paper_muted: Rgba,
    pub paper_divider: Rgba,
    pub paper_link: Rgba,
    pub paper_rule: Rgba,
    pub paper_border: Rgba,
    /// Interactive template slot & action tokens on the white A4 paper sheet.
    pub paper_slot_hover_bg: Rgba,
    pub paper_slot_hover_border: Rgba,
    pub paper_slot_active_bg: Rgba,
    pub paper_placeholder_ink: Rgba,
    pub paper_selection_bg: Rgba,
    pub paper_action_bg: Rgba,
    pub paper_action_hover_bg: Rgba,
    pub paper_action_active_bg: Rgba,
    pub paper_action_border: Rgba,
    pub paper_action_text: Rgba,
    pub paper_delete_icon: Rgba,
    pub paper_delete_hover_bg: Rgba,
    pub paper_delete_active_bg: Rgba,
    pub paper_empty_bg: Rgba,
    pub paper_footer_rule: Rgba,
    pub transparent: Rgba,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            canvas: rgb(0x101010),
            surface: rgb(0x1c1c1e),
            surface_elevated: rgb(0x222226),
            surface_soft: rgb(0x151515),
            section_tray: rgb(0x121214),
            entry_tray: rgb(0x161618),
            input: rgb(0x252528),
            hover: rgb(0x242428),
            border: rgb(0x2e2e32),
            border_soft: rgb(0x242428),
            border_control: rgb(0x6f6f76),
            checkbox_quiet_bg: rgb(0x26262c),
            checkbox_quiet_border: rgb(0x6e6e78),
            focus_ring: rgb(0xe44b5a),
            focus_halo: rgba(0xe44b5a36),
            text: rgb(0xeeeeef),
            body_text: rgb(0xdadadf),
            secondary: rgb(0xaaaab0),
            muted: rgb(0x8b8b93),
            accent: rgb(0x840010),
            accent_hover: rgb(0xa80016),
            accent_soft: rgb(0x2a1215),
            accent_border: rgb(0xd44658),
            accent_icon: rgb(0xe44b5a),
            accent_text: rgb(0xe4a0aa),
            on_accent: rgb(0xffffff),
            add_bg: rgb(0x132e1e),
            add_text: rgb(0x7dcea1),
            del_bg: rgb(0x301418),
            del_text: rgb(0xf29aa3),
            code_bg: rgb(0x111315),
            code_text: rgb(0x8be0b0),
            backdrop: rgba(0x000000b0),
            selection_bg: rgba(0xb5001844),
            brand_badge_bg: rgb(0x231a1c),
            brand_badge_border: rgba(0xd9384858),
            brand_badge_accent: rgb(0xe44b5a),
            paper_bg: rgb(0xffffff),
            paper_text: rgb(0x1a1a1a),
            paper_body: rgb(0x333333),
            paper_secondary: rgb(0x444444),
            paper_muted: rgb(0x555555),
            paper_divider: rgb(0x888888),
            paper_link: rgb(0x1a4575),
            paper_rule: rgb(0x222222),
            paper_border: rgb(0x3a3a3a),
            paper_slot_hover_bg: rgba(0x8400100d),
            paper_slot_hover_border: rgba(0x84001036),
            paper_slot_active_bg: rgba(0xfff8f9ff),
            paper_placeholder_ink: rgba(0x6e6e78ff),
            paper_selection_bg: rgba(0xa3001429),
            paper_action_bg: rgba(0xf4f4f6ff),
            paper_action_hover_bg: rgba(0xe9e9eeff),
            paper_action_active_bg: rgba(0xdcdce6ff),
            paper_action_border: rgba(0xd8d8dfff),
            paper_action_text: rgba(0x4b4b54ff),
            paper_delete_icon: rgba(0x70707cff),
            paper_delete_hover_bg: rgba(0xffefefff),
            paper_delete_active_bg: rgba(0xfadcdfff),
            paper_empty_bg: rgba(0xfafafcff),
            paper_footer_rule: rgba(0xe8e8eeff),
            transparent: rgba(0x00000000),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            canvas: rgb(0xf6f6f6),
            surface: rgb(0xfcfcfd),
            surface_elevated: rgb(0xffffff),
            surface_soft: rgb(0xf0f0f0),
            section_tray: rgb(0xefeff2),
            entry_tray: rgb(0xf8f8fa),
            input: rgb(0xf0f0f2),
            hover: rgb(0xefeff3),
            border: rgb(0xe0e0e4),
            border_soft: rgb(0xe8e8ec),
            border_control: rgb(0x82828a),
            checkbox_quiet_bg: rgb(0xececf1),
            checkbox_quiet_border: rgb(0x72727c),
            focus_ring: rgb(0xa30014),
            focus_halo: rgba(0xa3001426),
            text: rgb(0x252528),
            body_text: rgb(0x35353b),
            secondary: rgb(0x63636a),
            muted: rgb(0x6b6b73),
            accent: rgb(0x840010),
            accent_hover: rgb(0xa30014),
            accent_soft: rgb(0xfdecee),
            accent_border: rgb(0xb32437),
            accent_icon: rgb(0x840010),
            accent_text: rgb(0x9c2539),
            on_accent: rgb(0xffffff),
            add_bg: rgb(0xe6f6eb),
            add_text: rgb(0x2b7247),
            del_bg: rgb(0xffefef),
            del_text: rgb(0xae3444),
            code_bg: rgb(0xf4f6f5),
            code_text: rgb(0x1d5c38),
            backdrop: rgba(0x0000007a),
            selection_bg: rgba(0xa3001433),
            brand_badge_bg: rgb(0xfdecee),
            brand_badge_border: rgba(0x84001038),
            brand_badge_accent: rgb(0x840010),
            paper_bg: rgb(0xffffff),
            paper_text: rgb(0x1a1a1a),
            paper_body: rgb(0x333333),
            paper_secondary: rgb(0x444444),
            paper_muted: rgb(0x555555),
            paper_divider: rgb(0x888888),
            paper_link: rgb(0x1a4575),
            paper_rule: rgb(0x222222),
            paper_border: rgb(0xd0d0d0),
            paper_slot_hover_bg: rgba(0x8400100d),
            paper_slot_hover_border: rgba(0x84001036),
            paper_slot_active_bg: rgba(0xfff8f9ff),
            paper_placeholder_ink: rgba(0x6e6e78ff),
            paper_selection_bg: rgba(0xa3001429),
            paper_action_bg: rgba(0xf4f4f6ff),
            paper_action_hover_bg: rgba(0xe9e9eeff),
            paper_action_active_bg: rgba(0xdcdce6ff),
            paper_action_border: rgba(0xd8d8dfff),
            paper_action_text: rgba(0x4b4b54ff),
            paper_delete_icon: rgba(0x70707cff),
            paper_delete_hover_bg: rgba(0xffefefff),
            paper_delete_active_bg: rgba(0xfadcdfff),
            paper_empty_bg: rgba(0xfafafcff),
            paper_footer_rule: rgba(0xe8e8eeff),
            transparent: rgba(0x00000000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Rgba) -> f32 {
        fn channel(v: f32) -> f32 {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
        (lighter + 0.05) / (darker + 0.05)
    }

    #[::core::prelude::v1::test]
    fn paper_sheet_stays_white_across_dark_and_light_modes() {
        for (name, t) in [("dark", Theme::dark()), ("light", Theme::light())] {
            assert_eq!(
                t.paper_bg,
                rgb(0xffffff),
                "{name}: CV paper sheet must always remain pure white"
            );
            assert!(
                relative_luminance(t.paper_text) < 0.05,
                "{name}: CV paper ink must remain dark print ink on white paper"
            );
            assert_eq!(
                t.paper_slot_active_bg,
                rgba(0xfff8f9ff),
                "{name}: active inline paper slot background must stay light print tint"
            );
            assert!(
                contrast_ratio(t.paper_placeholder_ink, t.paper_bg) >= 4.5,
                "{name}: paper_placeholder_ink must achieve >= 4.5:1 WCAG AA on white paper"
            );
            assert!(
                contrast_ratio(t.paper_delete_icon, t.paper_bg) >= 3.5,
                "{name}: paper_delete_icon must achieve >= 3.5:1 on white paper"
            );
        }
    }

    #[::core::prelude::v1::test]
    fn editor_hierarchy_surfaces_preserve_depth_and_wcag_contrast() {
        for (name, t) in [("dark", Theme::dark()), ("light", Theme::light())] {
            assert!(
                relative_luminance(t.section_tray) < relative_luminance(t.entry_tray),
                "{name}: section_tray must sit deeper than entry_tray"
            );
            assert!(
                relative_luminance(t.entry_tray) < relative_luminance(t.surface),
                "{name}: entry_tray must sit gently recessed beneath Level 2 surface"
            );
            assert!(
                relative_luminance(t.surface) < relative_luminance(t.surface_elevated),
                "{name}: surface_elevated must step above base surface"
            );
            assert!(
                contrast_ratio(t.body_text, t.entry_tray) >= 7.0,
                "{name}: body_text must achieve WCAG AAA (>= 7:1) on entry_tray"
            );
            assert!(
                contrast_ratio(t.text, t.surface) >= 7.0,
                "{name}: primary text must achieve WCAG AAA (>= 7:1) on surface"
            );
            assert!(
                contrast_ratio(t.muted, t.entry_tray) >= 4.5
                    && contrast_ratio(t.muted, t.surface) >= 4.5,
                "{name}: hidden-item muted text must stay >= 4.5:1 WCAG AA without opacity stacking"
            );
            assert!(
                contrast_ratio(t.accent_border, t.accent_soft) >= 3.0
                    && contrast_ratio(t.accent_border, t.surface) >= 3.0
                    && contrast_ratio(t.accent_border, t.input) >= 3.0,
                "{name}: accent_border must achieve >= 3:1 control contrast"
            );
            assert!(
                contrast_ratio(t.accent_icon, t.surface) >= 3.0
                    && contrast_ratio(t.accent_icon, t.surface_elevated) >= 3.0
                    && contrast_ratio(t.accent_icon, t.input) >= 3.0
                    && contrast_ratio(t.accent_icon, t.accent_soft) >= 3.0,
                "{name}: accent_icon must achieve >= 3:1 WCAG 1.4.11 contrast on UI surfaces"
            );
            assert!(
                contrast_ratio(t.checkbox_quiet_border, t.entry_tray) >= 3.0
                    && contrast_ratio(t.body_text, t.checkbox_quiet_bg) >= 7.0,
                "{name}: quiet checkbox border (>= 3:1) and checkmark (>= 7:1) must stay crisp"
            );
        }
    }
}
