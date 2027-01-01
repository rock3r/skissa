//! Skissa-local Jewel/Int UI theme overrides (UXR Panel M03 / RC3).
//!
//! All adjustments live strictly inside Skissa so sibling `ruwel` keeps exact
//! JetBrains Jewel parity.

use rune::Color;
use ruwel::Theme;

/// Returns Skissa's theme for `dark` mode, starting from Ruwel's stock Int UI
/// theme and applying local contrast and selection-visibility overrides:
///
/// - **Dark unfocused list selection**: elevates `simple_list_item.colors.background_selected`
///   from `gray(2)` (`#2B2D30`, identical to `panel_background`) to `gray(4)` (`#43454A`,
///   matching Ruwel's `LazyTreeStyle::dark`), keeping it distinct from focused active
///   selection (`blue(2)`, `#2E436E`).
/// - **Muted/info text (`text.info`)**: meets WCAG AA (>= 4.5:1) against
///   `panel_background`, inactive selection background, and active selection background
///   in both Dark (`#B4B8BF`, `gray(10)`) and Light (`#5A5D6B`, `gray(5)`).
/// - **Error text (`text.error`)**: meets WCAG AA (>= 4.5:1) against `panel_background`
///   in both Dark (`#E37774`, `red(8)`) and Light (`#BC303E`, `red(2)`).
/// - **Segmented-control selected indicator**: meets WCAG non-text contrast (>= 3.0:1)
///   for selected borders against adjacent backgrounds in both Dark and Light.
pub fn skissa_theme(dark: bool) -> Theme {
    let mut theme = if dark {
        Theme::dark()
    } else {
        Theme::light_with_light_header()
    };

    if dark {
        // Dark gray(4) #43454A: crisp separation from panel_background (#2B2D30),
        // distinct from focused active selection blue(2) (#2E436E).
        theme.simple_list_item.colors.background_selected = Some(Color::srgb(0x43454A));

        // Dark gray(10) #B4B8BF: >= 4.5:1 against panel_background (#2B2D30),
        // inactive selection (#43454A), and active selection (#2E436E).
        theme.global_colors.text.info = Color::srgb(0xB4B8BF);

        // Dark red(8) #E37774: >= 4.5:1 against panel_background (#2B2D30).
        theme.global_colors.text.error = Color::srgb(0xE37774);

        // Strengthen selected segmented-control fill & border (>= 3.0:1 non-text contrast).
        theme.segmented_control_button.colors.background_selected = Color::srgb(0x43454A);
        theme.segmented_control_button.colors.border_selected = Color::srgb(0x9DA0A8); // gray(9)
        theme.segmented_control_button.colors.border_selected_focused = Color::srgb(0x83ACFC); // blue(10)
    } else {
        // Light gray(5) #5A5D6B: >= 4.5:1 against panel_background (#F7F8FA),
        // inactive selection (#DFE1E5), and active selection (#D4E2FF).
        theme.global_colors.text.info = Color::srgb(0x5A5D6B);

        // Light red(2) #BC303E: >= 4.5:1 against panel_background (#F7F8FA).
        theme.global_colors.text.error = Color::srgb(0xBC303E);

        // Strengthen selected segmented-control border (>= 3.0:1 non-text contrast).
        theme.segmented_control_button.colors.border_selected = Color::srgb(0x6C707E); // gray(6)
        theme.segmented_control_button.colors.border_selected_focused = Color::srgb(0x3574F0); // blue(4)
    }

    theme
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.x relative luminance for `rune::Color`.
    ///
    /// Note: `rune::Color` stores channels in **linear sRGB** (already gamma-decoded
    /// by `Color::srgb` / `rune::color::hex`), so no second sRGB transfer decode is applied.
    fn relative_luminance(c: Color) -> f32 {
        let r = c.r.clamp(0.0, 1.0);
        let g = c.g.clamp(0.0, 1.0);
        let b = c.b.clamp(0.0, 1.0);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2.x contrast ratio `(L_lighter + 0.05) / (L_darker + 0.05)`.
    fn contrast_ratio(a: Color, b: Color) -> f32 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn dark_inactive_selection_differs_from_panel_and_active_selection() {
        let t = skissa_theme(true);
        let panel = t.global_colors.panel_background;
        let inactive = t
            .simple_list_item
            .colors
            .background_selected
            .expect("dark inactive selection background");
        let active = t
            .simple_list_item
            .colors
            .background_selected_active
            .expect("dark active selection background");

        assert_ne!(inactive, panel, "inactive selection must not match panel background");
        assert_ne!(inactive, active, "inactive selection must stay distinct from focused blue selection");

        let cr_vs_panel = contrast_ratio(inactive, panel);
        assert!(
            cr_vs_panel > 1.35,
            "dark inactive selection vs panel contrast too weak: {cr_vs_panel:.2}:1"
        );
    }

    #[test]
    fn text_info_meets_wcag_aa_on_panel_and_selection_surfaces() {
        for (name, dark) in [("dark", true), ("light", false)] {
            let t = skissa_theme(dark);
            let info = t.global_colors.text.info;
            let panel = t.global_colors.panel_background;
            let inactive = t
                .simple_list_item
                .colors
                .background_selected
                .expect("inactive selection background");
            let active = t
                .simple_list_item
                .colors
                .background_selected_active
                .expect("active selection background");

            let cr_panel = contrast_ratio(info, panel);
            let cr_inactive = contrast_ratio(info, inactive);
            let cr_active = contrast_ratio(info, active);

            assert!(
                cr_panel >= 4.5,
                "{name} text.info vs panel_background = {cr_panel:.2}:1 (< 4.5)"
            );
            assert!(
                cr_inactive >= 4.5,
                "{name} text.info vs inactive selection = {cr_inactive:.2}:1 (< 4.5)"
            );
            assert!(
                cr_active >= 4.5,
                "{name} text.info vs active selection = {cr_active:.2}:1 (< 4.5)"
            );
        }
    }

    #[test]
    fn text_error_meets_wcag_aa_on_panel_background() {
        for (name, dark) in [("dark", true), ("light", false)] {
            let t = skissa_theme(dark);
            let cr = contrast_ratio(t.global_colors.text.error, t.global_colors.panel_background);
            assert!(
                cr >= 4.5,
                "{name} text.error vs panel_background = {cr:.2}:1 (< 4.5)"
            );
        }
    }

    #[test]
    fn selected_segmented_control_border_meets_3_to_1_contrast() {
        for (name, dark) in [("dark", true), ("light", false)] {
            let t = skissa_theme(dark);
            let panel = t.global_colors.panel_background;
            let sc = &t.segmented_control_button.colors;

            let cr_sel_panel = contrast_ratio(sc.border_selected, panel);
            let cr_sel_fill = contrast_ratio(sc.border_selected, sc.background_selected);
            let cr_foc_fill = contrast_ratio(sc.border_selected_focused, sc.background_selected_focused);

            assert!(
                cr_sel_panel >= 3.0,
                "{name} seg border_selected vs panel = {cr_sel_panel:.2}:1 (< 3.0)"
            );
            assert!(
                cr_sel_fill >= 3.0,
                "{name} seg border_selected vs background_selected = {cr_sel_fill:.2}:1 (< 3.0)"
            );
            assert!(
                cr_foc_fill >= 3.0,
                "{name} seg border_selected_focused vs background_selected_focused = {cr_foc_fill:.2}:1 (< 3.0)"
            );
        }
    }
}
