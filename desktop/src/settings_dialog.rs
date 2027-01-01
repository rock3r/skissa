use crate::engine::{Effort, OptimizeMode};
use crate::state::{SettingsTab, SkissaApp, ThemeChoice};
use rune::{Color, Cx, El, col, el, row, text};
use ruwel::button::{ButtonKind, button_tx};
use ruwel::checkbox::checkbox;
use ruwel::dialog::{DialogSpec, dialog};
use ruwel::info_text::info_text;
use ruwel::segmented_control::segmented_control;
use ruwel::theme::Theme;

/// Clean ImageOptim-inspired modal Settings dialog with `General`, `Quality`, and `Optimization` tabs.
pub fn settings_dialog(
    app: &SkissaApp,
    cx: &Cx<SkissaApp>,
    t: &Theme,
    dark: bool,
    scale: f32,
) -> Option<El> {
    if !app.settings_open {
        return None;
    }

    let tabs = segmented_control(
        app,
        t,
        "settings_tabs",
        &[
            ("general", "General"),
            ("quality", "Quality"),
            ("optimization", "Optimization"),
        ],
        app.settings_tab.index(),
        true,
        |a: &mut SkissaApp, idx| a.settings_tab = SettingsTab::from_index(idx),
    );

    let tab_body = match app.settings_tab {
        SettingsTab::General => general_tab(app, t, dark, scale).key("settings_tab_general"),
        SettingsTab::Quality => quality_tab(app, t, dark, scale).key("settings_tab_quality"),
        SettingsTab::Optimization => {
            optimization_tab(app, t, dark, scale).key("settings_tab_optimization")
        }
    };

    let body = col()
        .w_full()
        .gap(12.0)
        .child(row().w_full().center().child(tabs))
        .child(tab_body);

    let done_btn = button_tx(
        app,
        t,
        "settings_done",
        "Done",
        ButtonKind::Default,
        true,
        |a: &mut SkissaApp, tx| a.close_settings(tx),
    )
    .default_button();

    Some(dialog(
        cx,
        t,
        DialogSpec::new("settings_dialog", "Skissa Settings", 480.0),
        |a: &mut SkissaApp, tx| a.close_settings(tx),
        || body,
        || vec![done_btn],
    ))
}

fn section_card(t: &Theme, dark: bool, heading: &str, content: El) -> El {
    let card_bg = if dark {
        Color::srgb(0x313338)
    } else {
        Color::srgb(0xF3F4F6)
    };
    let card_border = if dark {
        Color::srgb(0x43464D)
    } else {
        Color::srgb(0xDFE2E8)
    };
    col()
        .w_full()
        .gap(6.0)
        .child(
            text(heading.to_owned())
                .font(t.typography.label_text_style.to_rune())
                .color(t.global_colors.text.normal),
        )
        .child(
            col()
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(8.0)
                .radius(6.0)
                .fill(card_bg)
                .outline(1.0, -0.5, card_border)
                .child(content),
        )
}

fn general_tab(app: &SkissaApp, t: &Theme, dark: bool, scale: f32) -> El {
    let save_in_place_cb = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "opt_save_in_place",
        "Save optimized files in-place automatically",
        app.save_in_place,
        true,
        |a: &mut SkissaApp| a.save_in_place = !a.save_in_place,
    );
    let backup_tmp_cb = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "opt_backup_tmp",
        "Keep backup copies of originals in /tmp",
        app.backup_originals_to_tmp,
        app.save_in_place,
        |a: &mut SkissaApp| a.backup_originals_to_tmp = !a.backup_originals_to_tmp,
    );

    let saving_section = section_card(
        t,
        dark,
        "Writing files to disk",
        col()
            .w_full()
            .gap(6.0)
            .child(save_in_place_cb)
            .child(backup_tmp_cb)
            .child(
                info_text(
                    t,
                    scale,
                    "Right-click any file in the list to restore its original or transcode from the untouched original.",
                )
                .w_full()
                .wrap(),
            ),
    );

    let keep_color = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "keep_color",
        "Keep color profiles (ICC, sRGB, gamma)",
        app.config.meta.color,
        true,
        |a: &mut SkissaApp| a.toggle_meta_color(),
    );
    let keep_camera = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "keep_camera",
        "Keep camera EXIF (lens, exposure, date)",
        app.config.meta.camera,
        true,
        |a: &mut SkissaApp| a.toggle_meta_camera(),
    );
    let keep_gps = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "keep_gps",
        "Keep GPS location & orientation",
        app.config.meta.gps,
        true,
        |a: &mut SkissaApp| a.toggle_meta_gps(),
    );
    let keep_other = checkbox(
        app,
        t,
        &app.icons,
        scale,
        "keep_other",
        "Keep other metadata (XMP, IPTC, comments)",
        app.config.meta.other,
        true,
        |a: &mut SkissaApp| a.toggle_meta_other(),
    );

    let metadata_section = section_card(
        t,
        dark,
        "Metadata & color profiles",
        col()
            .w_full()
            .gap(6.0)
            .child(keep_color)
            .child(keep_camera)
            .child(keep_gps)
            .child(keep_other),
    );

    let theme_idx = match app.theme_choice {
        ThemeChoice::System => 0,
        ThemeChoice::Light => 1,
        ThemeChoice::Dark => 2,
    };
    let theme_seg = segmented_control(
        app,
        t,
        "settings_theme",
        &[("sys", "System"), ("light", "Light"), ("dark", "Dark")],
        theme_idx,
        true,
        |a: &mut SkissaApp, idx| {
            a.theme_choice = match idx {
                1 => ThemeChoice::Light,
                2 => ThemeChoice::Dark,
                _ => ThemeChoice::System,
            };
        },
    );
    let appearance_row = row()
        .w_full()
        .items_center()
        .gap(10.0)
        .child(text("Appearance").color(t.global_colors.text.normal))
        .child(el().grow(1.0))
        .child(theme_seg);

    col()
        .w_full()
        .gap(10.0)
        .child(saving_section)
        .child(metadata_section)
        .child(appearance_row)
}

fn quality_tab(app: &SkissaApp, t: &Theme, dark: bool, scale: f32) -> El {
    let mode_seg = segmented_control(
        app,
        t,
        "mode_seg",
        &[
            ("lossless", "Lossless"),
            ("ui", "UI Smart"),
            ("lossy", "Lossy"),
        ],
        app.config.mode.index(),
        true,
        |a: &mut SkissaApp, idx| a.set_mode(OptimizeMode::from_index(idx)),
    );

    let mode_desc = match app.config.mode {
        OptimizeMode::Lossless => {
            "Pixel-identical output. Removes overhead and optimizes encoding without changing any pixels."
        }
        OptimizeMode::UiSmart => {
            "Automatically indexes flat UI graphics & icons into tiny palettes while keeping sharp edges."
        }
        OptimizeMode::Lossy => {
            "Smallest files for photos and web assets. May subtly alter pixels to save more bytes."
        }
    };

    section_card(
        t,
        dark,
        "Compression mode",
        col()
            .w_full()
            .gap(10.0)
            .child(mode_seg)
            .child(info_text(t, scale, mode_desc).w_full().wrap()),
    )
}

fn optimization_tab(app: &SkissaApp, t: &Theme, dark: bool, scale: f32) -> El {
    let effort_seg = segmented_control(
        app,
        t,
        "effort_seg",
        &[("fast", "Fast"), ("balanced", "Balanced"), ("max", "Max")],
        app.config.effort.index(),
        true,
        |a: &mut SkissaApp, idx| a.set_effort(Effort::from_index(idx)),
    );

    let effort_desc = match app.config.effort {
        Effort::Fast => "Quick single-pass compression for instant feedback on large batches.",
        Effort::Balanced => {
            "Recommended default. Strong multi-core compression with fast turnaround."
        }
        Effort::Max => {
            "Exhaustive multi-core search across all CPU threads for the smallest possible files."
        }
    };

    section_card(
        t,
        dark,
        "Optimization level",
        col()
            .w_full()
            .gap(10.0)
            .child(effort_seg)
            .child(info_text(t, scale, effort_desc).w_full().wrap()),
    )
}
