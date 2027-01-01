//! Bounded preview stage, sRGB backdrop colors, and foreground drop overlay
//! (UXR Panel M05 / RC4, F01, F12, N3 / RC6).

use crate::state::Backdrop;
use rune::{Color, El, col, el, text};
use ruwel::{Theme, info_text};

const CARD_CORNER_RADIUS: f32 = 6.0;
const ERROR_CORNER_RADIUS: f32 = 4.0;
const FRAME_BORDER_WIDTH: f32 = 1.0;

/// Returns the true linear sRGB backdrop color for preview canvases.
///
/// Fixes F12 where `Color { r: 0.17, g: 0.18, b: 0.19, a: 1.0 }` treated sRGB values
/// as linear, washing Dark Panel `#2B2E30` out to `#727679`, Dark `#141618` out to
/// `#505257`, and Light Panel `#F0F2F5` out to `#F8F9FA`.
pub fn backdrop_color(backdrop: Backdrop, theme: &Theme, dark: bool) -> Color {
    let _ = theme;
    match backdrop {
        Backdrop::Surface if dark => Color::srgb(0x2B2E30),
        Backdrop::Surface => Color::srgb(0xF0F2F5),
        Backdrop::Light => Color::srgb(0xFFFFFF),
        Backdrop::Dark => Color::srgb(0x141618),
    }
}

/// Visible, bounded, wrapped loading indicator for preview slots.
///
/// Never renders an empty `el()`, so in-flight decoding or optimization is always
/// distinguishable from a blank image.
pub fn preview_loading_view(t: &Theme, scale: f32, msg: &str) -> El {
    let display = if msg.trim().is_empty() {
        "Loading preview…"
    } else {
        msg
    };

    col()
        .w_full()
        .min_w(0.0)
        .min_h(0.0)
        .grow(1.0)
        .px(16.0)
        .py(16.0)
        .gap(6.0)
        .center()
        .clip_rounded(0.0)
        .child(info_text(t, scale, display).w_full().min_w(0.0))
}

/// Bounded, wrapped error view for failed preview decode or optimization.
///
/// Wraps arbitrarily long messages (including unbreakable file paths) inside a padded,
/// clipped container so errors never bleed across sibling preview cards or off-window.
pub fn preview_error_view(t: &Theme, scale: f32, msg: &str) -> El {
    let display = if msg.trim().is_empty() {
        "Could not render preview."
    } else {
        msg
    };

    col()
        .w_full()
        .min_w(0.0)
        .min_h(0.0)
        .grow(1.0)
        .px(12.0)
        .py(12.0)
        .center()
        .clip_rounded(0.0)
        .child(
            col()
                .w_full()
                .min_w(0.0)
                .min_h(0.0)
                .px(12.0)
                .py(10.0)
                .gap(4.0)
                .items_start()
                .radius(ERROR_CORNER_RADIUS)
                .fill(t.global_colors.panel_background)
                .border(FRAME_BORDER_WIDTH, t.global_colors.text.error.alpha(0.55))
                .clip_rounded(ERROR_CORNER_RADIUS)
                .child(info_text(t, scale, "Preview error").w_full().min_w(0.0))
                .child(
                    text(display)
                        .font(t.body())
                        .color(t.global_colors.text.error)
                        .wrap()
                        .wrap_anywhere()
                        .w_full()
                        .min_w(0.0),
                ),
        )
}

/// Bounded preview card containing a title line and clipped, framed canvas viewport.
///
/// - Enforces `.min_w(0.0)`, `.min_h(0.0)`, and `.clip_rounded(..)` on the inner viewport
///   so neither oversized images nor long error messages can escape the card.
/// - Paints a crisp 1pt image-bounds border (F01) around the canvas so dark screenshots
///   never dissolve into a dark panel or dark backdrop.
pub fn bounded_preview_card(
    t: &Theme,
    scale: f32,
    title: &str,
    canvas_bg: Color,
    dark: bool,
    body: El,
) -> El {
    let frame_border = if dark || canvas_bg.luminance() < 0.2 {
        // Jewel Dark gray(5) #4E5157: subtle crisp edge against #2B2E30 and #141618.
        Color::srgb(0x4E5157)
    } else {
        // Jewel Light gray(9) #C9CCD6: subtle crisp edge against #F0F2F5 and #FFFFFF.
        Color::srgb(0xC9CCD6)
    };

    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .gap(6.0)
        .child(info_text(t, scale, title).w_full().min_w(0.0))
        .child(
            col()
                .w_full()
                .min_w(0.0)
                .grow(1.0)
                .min_h(0.0)
                .px(8.0)
                .py(8.0)
                .radius(CARD_CORNER_RADIUS)
                .fill(canvas_bg)
                .border(FRAME_BORDER_WIDTH, frame_border)
                .clip_rounded(CARD_CORNER_RADIUS)
                .child(body),
        )
}

/// Full-window 4-edge drop target highlight painted as the LAST child of the root layout.
///
/// Pinned to all four edges with an inset border so toolbar and status-bar fills never
/// obscure the top or bottom edges (N3 / F11), while `.inert()` and `.a11y_hidden()`
/// guarantee drop/pointer events pass straight through and assistive tools ignore it.
pub fn foreground_drop_overlay(t: &Theme) -> El {
    el()
        .key("skissa_drop_overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .border(
            t.global_metrics.outline_width.max(2.0),
            t.global_colors.outlines.focused,
        )
        .inert()
        .a11y_hidden()
}
