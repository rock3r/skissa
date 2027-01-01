use crate::engine::{ImageFormat, OutputFormat, format_bytes, output_filename};
use crate::outcome::OutcomeKind;
use crate::state::{ItemStatus, QueueItem, SkissaApp};
use rune::{Color, Cx, El, FileDialogOptions, Key, col, el, row, text};
use ruwel::circular_progress::circular_progress_indicator;
use ruwel::context_menu::{context_menu, context_menu_area};
use ruwel::divider::{Orientation, divider};
use ruwel::interaction::track_hover;
use ruwel::menu::{MenuEntry, MenuItem, MenuProps, Submenu, menu_state, menu_state_mut};
use ruwel::menu_position::HorizontalAlignment;
use ruwel::scrollable_container::{ScrollKeys, vertically_scrollable_container};
use ruwel::theme::Theme;
use ruwel::{HasIx, UiKey};
use std::rc::Rc;

/// Rich, column-aligned queue table for both Auto (full-width 5-column) and Advanced (compact 4-column).
pub fn queue_table(
    app: &SkissaApp,
    cx: &Cx<SkissaApp>,
    t: &Theme,
    dark: bool,
    scale: f32,
    compact: bool,
) -> El {
    let header_bg = if dark {
        Color::srgb(0x25272A)
    } else {
        Color::srgb(0xF1F2F5)
    };
    let header_fg = t.global_colors.text.info;
    let header_font = t.typography.small.to_rune();

    let has_cross_fmt = app.items.iter().any(|it| {
        let out = it.outcome();
        out.out_format.is_some_and(|of| of != out.orig_format)
    });
    let fmt_col_w = if has_cross_fmt { 76.0 } else { 50.0 };
    let size_col_w = if compact { 60.0 } else { 138.0 };
    let savings_col_w = 72.0;

    let mut hdr = row()
        .key("queue_table_header")
        .w_full()
        .h(26.0)
        .px(12.0)
        .gap(10.0)
        .items_center()
        .fill(header_bg)
        .child(el().w(20.0))
        .child(
            text("File")
                .font(header_font)
                .color(header_fg)
                .grow(1.0)
                .min_w(0.0),
        );

    if !compact {
        hdr = hdr.child(
            row()
                .w(fmt_col_w)
                .items_center()
                .child(text("Format").font(header_font).color(header_fg)),
        );
    }

    hdr = hdr
        .child(
            row()
                .w(size_col_w)
                .items_center()
                .child(el().grow(1.0))
                .child(text("Size").font(header_font).color(header_fg)),
        )
        .child(
            row()
                .w(savings_col_w)
                .items_center()
                .child(el().grow(1.0))
                .child(text("Savings").font(header_font).color(header_fg)),
        );

    let selected_idx = app.selected_index();
    let table_focused = app.ix().state("queue_table", true).focused;

    let mut rows_col = col().w_full();
    for (idx, item) in app.items.iter().enumerate() {
        let is_selected = selected_idx == Some(idx);
        rows_col = rows_col.child(build_row(
            app,
            cx,
            t,
            dark,
            scale,
            item,
            idx,
            is_selected,
            table_focused,
            compact,
            fmt_col_w,
            size_col_w,
            savings_col_w,
        ));
        if idx + 1 < app.items.len() {
            rows_col = rows_col.child(divider(t, Orientation::Horizontal).w_full());
        }
    }

    let scroll_style = t.scrollbar.system_style(cx);
    let body = vertically_scrollable_container(
        app,
        cx,
        t,
        scale,
        ScrollKeys {
            container: UiKey::lit("queue_table_scroll"),
            content: UiKey::lit("queue_table_content"),
            scrollbar: UiKey::lit("queue_table_scrollbar"),
        },
        &scroll_style,
        rows_col,
    )
    .w_full()
    .grow(1.0)
    .min_h(0.0);

    col()
        .key("queue_table")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .on_key(|a: &mut SkissaApp, k, _| match k.key {
            Key::Up => {
                a.move_selection(-1);
                true
            }
            Key::Down => {
                a.move_selection(1);
                true
            }
            Key::Home => {
                a.select_index(0);
                true
            }
            Key::End => {
                if !a.items.is_empty() {
                    a.select_index(a.items.len() - 1);
                }
                true
            }
            Key::Enter if !a.items.is_empty() => {
                a.toggle_inspector();
                true
            }
            _ => false,
        })
        .child(hdr)
        .child(divider(t, Orientation::Horizontal).w_full())
        .child(body)
}

#[allow(clippy::too_many_arguments)]
fn build_row(
    app: &SkissaApp,
    cx: &Cx<SkissaApp>,
    t: &Theme,
    dark: bool,
    scale: f32,
    item: &QueueItem,
    idx: usize,
    selected: bool,
    table_focused: bool,
    compact: bool,
    fmt_col_w: f32,
    size_col_w: f32,
    savings_col_w: f32,
) -> El {
    let outcome = item.outcome();
    let base_font = t.typography.label_text_style.to_rune();
    let small_font = t.typography.small.to_rune();
    let row_key = format!("queue_row_{}", item.id);
    let hover_key = format!("queue_row_hover_{}", item.id);
    let hovered = app.ix().state(&hover_key, true).hovered;

    let sel_inactive = t
        .simple_list_item
        .colors
        .background_selected
        .unwrap_or(t.global_colors.panel_background);
    let sel_active = t
        .simple_list_item
        .colors
        .background_selected_active
        .unwrap_or(sel_inactive);

    let row_bg = if selected {
        if table_focused { sel_active } else { sel_inactive }
    } else if hovered {
        if dark {
            Color::srgb(0x35383E)
        } else {
            Color::srgb(0xEEF0F4)
        }
    } else if idx % 2 == 1 {
        if dark {
            Color::srgb(0x2F3135)
        } else {
            Color::srgb(0xFAFAFC)
        }
    } else {
        t.global_colors.panel_background
    };

    let primary_fg = if selected && table_focused {
        t.simple_list_item
            .colors
            .content_selected_active
            .unwrap_or(Color::WHITE)
    } else {
        t.global_colors.text.normal
    };
    let muted_fg = if selected && table_focused {
        t.simple_list_item
            .colors
            .content_selected_active
            .unwrap_or(Color::WHITE)
    } else {
        t.global_colors.text.info
    };

    // 1. Rich Status Glyph (crisp bundled SVG status icons + live native Jewel spinner)
    let status_el = match &outcome.kind {
        OutcomeKind::Saved { .. } => app.icons.icon("skissa/status_ok.svg", dark, 16.0, scale),
        OutcomeKind::Unchanged => app
            .icons
            .icon("skissa/status_unchanged.svg", dark, 16.0, scale),
        OutcomeKind::Grew { .. } => app.icons.icon("skissa/status_warn.svg", dark, 16.0, scale),
        OutcomeKind::Failed(_) => app.icons.icon("skissa/status_error.svg", dark, 16.0, scale),
        OutcomeKind::Running => circular_progress_indicator(t),
        OutcomeKind::Queued => app.icons.icon("skissa/status_queued.svg", dark, 16.0, scale),
    };
    let status_cell = row().w(20.0).center().child(status_el);

    // 2. File cell (middle-elided crisp filename)
    let file_cell = text(item.name.clone())
        .font(base_font)
        .color(primary_fg)
        .grow(1.0)
        .min_w(0.0)
        .truncate()
        .elide_middle();

    // 3. Format pill cell (full-width Auto mode)
    let format_badge = if !compact {
        let fmt_label = match outcome.out_format {
            Some(out_fmt) if out_fmt != outcome.orig_format => {
                format!("{}→{}", short_fmt(outcome.orig_format), short_fmt(out_fmt))
            }
            _ => short_fmt(outcome.orig_format).to_owned(),
        };
        let pill_bg = if selected && table_focused {
            Color::srgba(0xFFFFFF29)
        } else if dark {
            Color::srgb(0x3A3D43)
        } else {
            Color::srgb(0xE8EAEE)
        };
        let pill_fg = if selected && table_focused {
            primary_fg
        } else if dark {
            Color::srgb(0xC9CDD6)
        } else {
            Color::srgb(0x474C57)
        };
        Some(
            row().w(fmt_col_w).items_center().child(
                row()
                    .px(6.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(pill_bg)
                    .child(text(fmt_label).font(small_font).color(pill_fg).truncate()),
            ),
        )
    } else {
        None
    };

    // 4. Size cell (right-aligned: "105.9 KB → 72.4 KB" in Auto, "72.4 KB" in compact)
    let size_text = match (&outcome.kind, outcome.out_bytes) {
        (OutcomeKind::Saved { .. } | OutcomeKind::Grew { .. }, Some(opt)) if !compact => {
            format!("{} → {}", format_bytes(outcome.orig_bytes), format_bytes(opt))
        }
        (
            OutcomeKind::Saved { .. } | OutcomeKind::Unchanged | OutcomeKind::Grew { .. },
            Some(opt),
        ) => format_bytes(opt),
        _ => format_bytes(outcome.orig_bytes),
    };
    let size_cell = row()
        .w(size_col_w)
        .items_center()
        .child(el().grow(1.0))
        .child(
            text(size_text)
                .font(base_font)
                .color(if matches!(outcome.kind, OutcomeKind::Saved { .. }) {
                    primary_fg
                } else {
                    muted_fg
                })
                .truncate(),
        );

    // 5. Rich Savings / Status pill cell (right-aligned, WCAG AA tinted badges)
    let savings_badge = build_savings_pill(t, dark, selected && table_focused, &outcome);
    let savings_cell = row()
        .w(savings_col_w)
        .items_center()
        .child(el().grow(1.0))
        .child(savings_badge);

    let mut inner = row()
        .key(hover_key.clone())
        .w_full()
        .h(34.0)
        .px(12.0)
        .gap(10.0)
        .items_center()
        .fill(row_bg)
        .on_press(move |a: &mut SkissaApp, tx: &mut rune::Tx| {
            a.select_index(idx);
            tx.focus("queue_table", false);
        })
        .child(status_cell)
        .child(file_cell);

    if let Some(fmt_cell) = format_badge {
        inner = inner.child(fmt_cell);
    }
    let inner = track_hover::<SkissaApp>(inner.child(size_cell).child(savings_cell), hover_key);
    let item_id = item.id;
    context_menu_area(
        cx,
        app,
        el().w_full().h(34.0).child(inner),
        row_key,
        move |a: &mut SkissaApp, at| a.open_row_context_menu(item_id, at),
    )
}

/// Native right-click context menu for any queue table row: transcode directly from the
/// untouched original, inspect preview, save copy, restore original, or remove.
pub fn row_context_menu(app: &SkissaApp, cx: &Cx<SkissaApp>, t: &Theme) -> Option<El> {
    let ctx = app.row_ctx.as_ref()?;
    let item = app.items.iter().find(|it| it.id == ctx.item_id)?;
    let item_id = item.id;
    let at = ctx.at;
    let anchor_key = format!("queue_row_{item_id}");

    let is_vector = matches!(
        item.orig_format,
        ImageFormat::Svg | ImageFormat::AnimatedSvg | ImageFormat::Avd | ImageFormat::AnimatedAvd
    );
    let is_anim = item.orig_format.is_animated();
    let png_label = if is_anim { "APNG" } else { "PNG" };
    let webp_label = if is_anim { "Animated WebP" } else { "WebP" };

    let mut transcode_entries: Vec<MenuEntry<SkissaApp>> = vec![
        MenuEntry::Item(MenuItem::new(
            "ctx_tx_png",
            png_label,
            move |a: &mut SkissaApp| a.transcode_from_original(item_id, OutputFormat::PngApng),
        )),
        MenuEntry::Item(MenuItem::new(
            "ctx_tx_webp",
            webp_label,
            move |a: &mut SkissaApp| a.transcode_from_original(item_id, OutputFormat::Webp),
        )),
        MenuEntry::Item(
            MenuItem::new("ctx_tx_jpeg", "JPEG", move |a: &mut SkissaApp| {
                a.transcode_from_original(item_id, OutputFormat::Jpeg)
            })
            .enabled(!is_anim),
        ),
        MenuEntry::Item(MenuItem::new("ctx_tx_gif", "GIF", move |a: &mut SkissaApp| {
            a.transcode_from_original(item_id, OutputFormat::Gif)
        })),
    ];
    if is_vector {
        transcode_entries.push(MenuEntry::Separator);
        transcode_entries.push(MenuEntry::Item(MenuItem::new(
            "ctx_tx_svg",
            "SVG",
            move |a: &mut SkissaApp| a.transcode_from_original(item_id, OutputFormat::Svg),
        )));
        transcode_entries.push(MenuEntry::Item(MenuItem::new(
            "ctx_tx_avd",
            "Android Vector (AVD)",
            move |a: &mut SkissaApp| a.transcode_from_original(item_id, OutputFormat::Avd),
        )));
    }

    let can_save = matches!(item.status, ItemStatus::Done { .. });
    let suggested = match &item.status {
        ItemStatus::Done { out_format, .. } => output_filename(&item.name, *out_format),
        _ => item.name.clone(),
    };
    let can_restore = item.source_path.is_some()
        && item.saved_to.is_some()
        && item.target_fmt.is_none();

    let inspect_label = if app.show_inspector {
        "Hide Preview Inspector"
    } else {
        "Inspect Preview"
    };

    let entries: Vec<MenuEntry<SkissaApp>> = vec![
        MenuEntry::Submenu(Submenu::new(
            "ctx_transcode_sub",
            "ctx_transcode_sub_popup",
            "Transcode from Original",
            transcode_entries,
        )),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new(
            "ctx_inspect",
            inspect_label,
            |a: &mut SkissaApp| a.toggle_inspector(),
        )),
        MenuEntry::Item(
            MenuItem::with_tx(
                "ctx_save_as",
                "Save Copy As…",
                move |_: &mut SkissaApp, tx: &mut rune::Tx| {
                    let opts = FileDialogOptions {
                        title: "Save optimized copy".to_owned(),
                        file_name: Some(suggested.clone()),
                        ..FileDialogOptions::default()
                    };
                    tx.save_file(opts, |a: &mut SkissaApp, res, tx| {
                        if let Ok(Some(path)) = res {
                            a.save_selected_to(path, tx);
                        }
                    });
                },
            )
            .enabled(can_save),
        ),
        MenuEntry::Item(
            MenuItem::new(
                "ctx_restore_orig",
                "Restore Original",
                move |a: &mut SkissaApp| a.restore_original(item_id),
            )
            .enabled(can_restore),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new(
            "ctx_remove",
            "Remove from List",
            move |a: &mut SkissaApp| a.remove_item(item_id),
        )),
    ];

    let props = MenuProps {
        key: UiKey::lit("row_context_menu"),
        anchor: UiKey::from(anchor_key),
        alignment: HorizontalAlignment::START,
        focus_anchor_on_close: false,
        container_key: None,
        state: menu_state(|a: &SkissaApp| &a.row_ctx_menu),
        state_mut: menu_state_mut(|a: &mut SkissaApp| &mut a.row_ctx_menu),
        on_dismiss: Rc::new(|a: &mut SkissaApp, _, tx: &mut rune::Tx| {
            a.close_row_context_menu(tx);
        }),
    };

    Some(context_menu(cx, app, t, &app.icons, props, at, entries))
}

fn build_savings_pill(
    t: &Theme,
    dark: bool,
    on_focused_sel: bool,
    outcome: &crate::outcome::ItemOutcome,
) -> El {
    let font = t.typography.small.to_rune();

    let (label, bg, fg) = match &outcome.kind {
        OutcomeKind::Saved { pct, .. } => {
            let txt = format!("-{pct:.1}%");
            if on_focused_sel {
                (txt, Color::srgba(0xFFFFFF38), Color::WHITE)
            } else if dark {
                (txt, Color::srgb(0x1E3A2B), Color::srgb(0x74E3A3))
            } else {
                (txt, Color::srgb(0xE3F5EB), Color::srgb(0x11693F))
            }
        }
        OutcomeKind::Unchanged => {
            let txt = "0%".to_owned();
            if on_focused_sel {
                (txt, Color::srgba(0xFFFFFF29), Color::WHITE)
            } else if dark {
                (txt, Color::srgb(0x383B40), Color::srgb(0xB8BDC7))
            } else {
                (txt, Color::srgb(0xECEDF0), Color::srgb(0x525761))
            }
        }
        OutcomeKind::Grew { pct, factor, .. } => {
            let txt = if *factor >= 2.0 {
                if *factor >= 10.0 {
                    format!("{factor:.0}×")
                } else {
                    format!("{factor:.1}×")
                }
            } else {
                format!("+{pct:.1}%")
            };
            if on_focused_sel {
                (txt, Color::srgba(0xFFFFFF33), Color::WHITE)
            } else if dark {
                (txt, Color::srgb(0x3E311B), Color::srgb(0xF5BE68))
            } else {
                (txt, Color::srgb(0xFDF1DA), Color::srgb(0x8A5000))
            }
        }
        OutcomeKind::Running => (
            "Working…".to_owned(),
            Color::TRANSPARENT,
            if on_focused_sel {
                Color::WHITE
            } else {
                t.global_colors.text.info
            },
        ),
        OutcomeKind::Queued => (
            "Queued".to_owned(),
            Color::TRANSPARENT,
            if on_focused_sel {
                Color::WHITE
            } else {
                t.global_colors.text.info
            },
        ),
        OutcomeKind::Failed(_) => {
            let txt = "Failed".to_owned();
            if on_focused_sel {
                (txt, Color::srgba(0xFFFFFF33), Color::WHITE)
            } else if dark {
                (txt, Color::srgb(0x432225), Color::srgb(0xFF9492))
            } else {
                (txt, Color::srgb(0xFCE7E7), Color::srgb(0xB82424))
            }
        }
    };

    if bg == Color::TRANSPARENT {
        text(label).font(font).color(fg)
    } else {
        row()
            .px(7.0)
            .py(2.0)
            .radius(10.0)
            .fill(bg)
            .child(text(label).font(font).color(fg))
    }
}

fn short_fmt(fmt: crate::engine::ImageFormat) -> &'static str {
    match fmt {
        crate::engine::ImageFormat::Png => "PNG",
        crate::engine::ImageFormat::Apng => "APNG",
        crate::engine::ImageFormat::Gif => "GIF",
        crate::engine::ImageFormat::Jpeg => "JPEG",
        crate::engine::ImageFormat::Webp => "WebP",
        crate::engine::ImageFormat::AnimatedWebp => "WebP",
        crate::engine::ImageFormat::Svg => "SVG",
        crate::engine::ImageFormat::AnimatedSvg => "SVG*",
        crate::engine::ImageFormat::Avd => "AVD",
        crate::engine::ImageFormat::AnimatedAvd => "AVD*",
        crate::engine::ImageFormat::Unknown => "?",
    }
}


#[cfg(test)]
mod tests {
    use crate::engine::{Effort, ImageFormat};
    use crate::state::{ItemStatus, SkissaApp};
    use crate::ui;
    use rune::PointerButton;
    use ruwel_test::TestWindow;

    #[test]
    fn right_click_on_row_opens_context_menu() {
        let mut app = SkissaApp::new();
        app.config.effort = Effort::Fast;
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../web/public/samples/ui-menus-dark.png");
        let bytes = std::fs::read(&sample).unwrap();
        app.items.push(crate::state::QueueItem {
            id: 1,
            name: "ui-menus-dark.png".to_owned(),
            source_path: None,
            source_stamp: None,
            backup_path: None,
            orig_bytes: std::sync::Arc::from(bytes),
            orig_format: ImageFormat::Png,
            width: 1440,
            height: 840,
            target_fmt: None,
            status: ItemStatus::Queued,
            generation: 1,
            saved_to: None,
        });
        app.compress_all_blocking();

        let mut ui = TestWindow::new(720.0, 480.0).open(app, ui::view);
        let (x, y) = ui.rt.find("queue_row_1").expect("queue_row_1 present");
        ui.rt.pointer_move(x, y);
        ui.advance(0.05);
        ui.rt.button_down(x, y, PointerButton::Secondary);
        ui.rt.button_up(x, y, PointerButton::Secondary);
        ui.advance(0.05);
        assert!(
            ui.rt.state.row_ctx.is_some(),
            "right-clicking queue_row_1 at ({x}, {y}) did NOT open row_ctx!"
        );
        assert!(ui.has("row_context_menu"), "row_context_menu popup did not render!");
    }
}
