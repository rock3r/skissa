use crate::engine::{format_bytes, output_filename};
use crate::outcome::compact_batch_summary;
use crate::preview_stage::{
    backdrop_color, bounded_preview_card, foreground_drop_overlay, preview_error_view,
    preview_loading_view,
};
use crate::queue_table::{queue_table, row_context_menu};
use crate::settings_dialog::settings_dialog;
use crate::state::{Backdrop, ItemStatus, PreviewMode, SkissaApp, ThemeChoice};
use crate::theme_ext::skissa_theme;
use rune::{Beat, Cx, El, FileDialogOptions, LoopSpec, Sequence, col, el, row, text};
use ruwel::button::{ButtonKind, button_tx};
use ruwel::divider::{Orientation, divider};
use ruwel::icon_button::{IconButton, IconButtonKind, icon_action_tooltip_placement};
use ruwel::icons::AllIconsKeys;
use ruwel::image::{ContentScale, async_image};
use ruwel::info_text::info_text;
use ruwel::interaction::track_window_activation;
use ruwel::segmented_control::segmented_control;
use ruwel::split_layout::{Panes, SplitKeys, horizontal_split_layout};
use ruwel::theme::Theme;
use ruwel::title_bar::title_bar;
use ruwel::tooltip::{tooltip_area, tooltip_popup, tooltip_text};
use ruwel_app::tasks::{task_indicator, task_popup};

/// Calm occasional nudge for the centered empty-state drop arrow (~every 5s, holds still under Reduce Motion).
static DROP_ARROW_BEATS: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(3.8),
    Beat::new(4.15).translate(0.0, 5.0),
    Beat::new(4.55).translate(0.0, -1.5),
    Beat::new(4.85),
];

fn open_files_dialog(_: &mut SkissaApp, tx: &mut rune::Tx) {
    let opts = FileDialogOptions {
        title: "Select images to optimize".to_owned(),
        filters: vec![(
            "Images & Vectors".to_owned(),
            vec![
                "png".into(),
                "apng".into(),
                "gif".into(),
                "jpg".into(),
                "jpeg".into(),
                "webp".into(),
                "svg".into(),
                "xml".into(),
            ],
        )],
        ..FileDialogOptions::default()
    };
    tx.open_files(opts, |a: &mut SkissaApp, res, _| {
        if let Ok(Some(paths)) = res {
            a.add_paths(&paths);
        }
    });
}

fn export_folder_dialog(_: &mut SkissaApp, tx: &mut rune::Tx) {
    let opts = FileDialogOptions {
        title: "Choose destination folder for exported copies".to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_folder(opts, |a: &mut SkissaApp, res, tx| {
        if let Ok(Some(folder)) = res {
            a.export_batch_to_folder(folder, tx);
        }
    });
}

pub fn view(app: &SkissaApp, cx: &mut Cx<SkissaApp>) -> El {
    let dark = match app.theme_choice {
        ThemeChoice::System => cx.env().system_dark,
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
    };
    let theme = skissa_theme(dark);
    let scale = cx.env().scale;

    let has_items = !app.items.is_empty();
    let has_done = app
        .items
        .iter()
        .any(|it| matches!(it.status, ItemStatus::Done { .. }));
    let has_running = app
        .items
        .iter()
        .any(|it| matches!(it.status, ItemStatus::Queued | ItemStatus::Running));

    // Native Ruwel title bar: gives macOS traffic lights their own clean 40pt chrome band,
    // supports window dragging, and dims subtly when inactive.
    let insets = cx.chrome_insets();
    let top_chrome = title_bar(
        &theme,
        "skissa_title_bar",
        app.ix.window_active,
        None,
        |tb| {
            let side_pad = insets.leading.max(insets.trailing).max(16.0);
            row()
                .w_full()
                .h_full()
                .pl(side_pad)
                .pr(side_pad)
                .center()
                .child(
                    text("Skissa")
                        .font(theme.typography.h4_text_style.to_rune())
                        .color(tb.content),
                )
        },
    );

    // Main content: calm drop target when empty, rich table when populated,
    // or clean split table + side-by-side Preview Inspector when toggled on.
    let main_content = if !has_items {
        build_empty_drop_canvas(app, &theme, dark, scale)
    } else if app.show_inspector {
        let left = queue_table(app, cx, &theme, dark, scale, true);
        let right = build_inspector_pane(app, &theme, dark, scale);
        horizontal_split_layout(
            cx,
            &theme,
            scale,
            SplitKeys {
                container: "main_split",
                handle: "main_split_handle",
                label: "Queue and preview split",
            },
            app.split_fraction,
            |a: &mut SkissaApp, f| a.split_fraction = f,
            Panes {
                first: left,
                second: right,
                first_min: Some(240.0),
                second_min: Some(420.0),
            },
        )
        .w_full()
        .grow(1.0)
        .min_h(0.0)
    } else {
        col()
            .key("auto_queue_canvas")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(queue_table(app, cx, &theme, dark, scale, false))
    };

    // Single crisp icon-driven bottom bar with real hover tooltips on every icon button.
    let add_btn = tooltip_area(
        &theme.tooltip,
        |a: &mut SkissaApp| &mut a.tips.add,
        IconButton::new("add_files", "Add files")
            .icon(AllIconsKeys::General::Add)
            .on_click_tx(open_files_dialog)
            .view(app, &theme, &app.icons, scale),
    );

    let (done_n, fail_n, tot_orig, tot_opt) = app.totals();
    let bottom_text = if !has_running && (done_n > 0 || fail_n > 0) {
        compact_batch_summary(done_n, fail_n, 0, tot_orig, tot_opt)
    } else {
        app.status_line.clone()
    };

    // When a background job is running, show the compact Ruwel task indicator IN PLACE of
    // bottom_text (never duplicating status text or pushing the right-side icon buttons!).
    let center_status = match task_indicator(
        app,
        cx,
        &theme,
        &app.icons,
        |a: &SkissaApp| &a.background,
        |a: &mut SkissaApp| &mut a.background,
    ) {
        Some(ind) => row()
            .key("bottom_task_slot")
            .min_w(0.0)
            .grow(1.0)
            .items_center()
            .child(ind),
        None => row()
            .key("bottom_status_slot")
            .min_w(0.0)
            .grow(1.0)
            .items_center()
            .child(
                info_text(&theme, scale, &bottom_text)
                    .min_w(0.0)
                    .grow(1.0)
                    .truncate(),
            ),
    };

    let export_btn = (!app.save_in_place && has_done).then(|| {
        tooltip_area(
            &theme.tooltip,
            |a: &mut SkissaApp| &mut a.tips.export,
            IconButton::new("export_all", "Export all optimized copies")
                .icon(AllIconsKeys::Actions::MenuSaveall)
                .on_click_tx(export_folder_dialog)
                .view(app, &theme, &app.icons, scale),
        )
    });

    let clear_btn = tooltip_area(
        &theme.tooltip,
        |a: &mut SkissaApp| &mut a.tips.clear,
        IconButton::new("clear_all", "Clear list")
            .icon(AllIconsKeys::General::Delete)
            .enabled(has_items)
            .on_click(|a: &mut SkissaApp| a.clear_all())
            .view(app, &theme, &app.icons, scale),
    );

    let inspector_btn = tooltip_area(
        &theme.tooltip,
        |a: &mut SkissaApp| &mut a.tips.inspector,
        IconButton::new("toggle_inspector", "Toggle preview inspector")
            .icon(AllIconsKeys::Actions::Preview)
            .kind(IconButtonKind::Toggleable(app.show_inspector))
            .enabled(has_items)
            .on_click(|a: &mut SkissaApp| a.toggle_inspector())
            .view(app, &theme, &app.icons, scale),
    );

    let settings_btn = tooltip_area(
        &theme.tooltip,
        |a: &mut SkissaApp| &mut a.tips.settings,
        IconButton::new("open_settings", "Settings")
            .icon(AllIconsKeys::General::Settings)
            .kind(IconButtonKind::Toggleable(app.settings_open))
            .on_click(|a: &mut SkissaApp| a.open_settings())
            .view(app, &theme, &app.icons, scale),
    );

    let bottom_bar = row()
        .key("auto_bottom_bar")
        .w_full()
        .h(38.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .fill(theme.global_colors.panel_background)
        .child(add_btn)
        .child(center_status)
        .children(export_btn)
        .child(clear_btn)
        .child(inspector_btn)
        .child(settings_btn);

    let tip_place = icon_action_tooltip_placement();
    let tip_popups: Vec<El> = [
        ("add_files", "tip_add_files", &app.tips.add, "Add files…"),
        (
            "export_all",
            "tip_export_all",
            &app.tips.export,
            "Export optimized copies…",
        ),
        ("clear_all", "tip_clear_all", &app.tips.clear, "Clear list"),
        (
            "toggle_inspector",
            "tip_toggle_inspector",
            &app.tips.inspector,
            "Toggle preview inspector",
        ),
        ("open_settings", "tip_open_settings", &app.tips.settings, "Settings"),
    ]
    .into_iter()
    .filter_map(|(area, key, st, label)| {
        tooltip_popup(app, cx, &theme.tooltip, &tip_place, area, key, st, || {
            tooltip_text(&theme, &theme.tooltip, scale, label)
        })
    })
    .collect();

    let mut root = col()
        .key("skissa_root")
        .w_full()
        .h_full()
        .fill(theme.global_colors.panel_background)
        .on_drop_hover(|a: &mut SkissaApp, hovered, _| a.drop_hovered = hovered)
        .on_drop_files(|a: &mut SkissaApp, paths, _| {
            a.drop_hovered = false;
            a.add_paths(paths);
        })
        .child(top_chrome)
        .child(main_content)
        .child(divider(&theme, Orientation::Horizontal).w_full())
        .child(bottom_bar)
        .children(tip_popups)
        .children(row_context_menu(app, cx, &theme))
        .children(settings_dialog(app, cx, &theme, dark, scale))
        .children(task_popup(
            app,
            cx,
            &theme,
            &app.icons,
            |a: &SkissaApp| &a.background,
            |a: &mut SkissaApp| &mut a.background,
        ));

    if app.drop_hovered {
        root = root.child(foreground_drop_overlay(&theme));
    }
    track_window_activation::<SkissaApp>(root)
}

fn build_empty_drop_canvas(app: &SkissaApp, theme: &Theme, dark: bool, scale: f32) -> El {
    let box_glyph = app
        .icons
        .icon("skissa/drop_box.svg", dark, 96.0, scale)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let arrow_glyph = app
        .icons
        .icon("skissa/drop_arrow.svg", dark, 96.0, scale)
        .key("drop_arrow_glyph")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .looping(LoopSpec::sequence(Sequence::new(DROP_ARROW_BEATS)));

    let icon_stack = el()
        .key("drop_icon_stack")
        .w(96.0)
        .h(96.0)
        .child(box_glyph)
        .child(arrow_glyph);

    col()
        .key("auto_drop_canvas")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(12.0)
        .px(24.0)
        .child(icon_stack)
        .child(
            text("Drop images to optimize")
                .font(theme.typography.h4_text_style.to_rune())
                .color(theme.global_colors.text.normal),
        )
        .child(info_text(
            theme,
            scale,
            "PNG, APNG, GIF, JPEG, WebP, SVG, or AVD",
        ))
}

fn build_inspector_pane(app: &SkissaApp, t: &Theme, dark: bool, scale: f32) -> El {
    let Some(item) = app.selected_item() else {
        return col()
            .key("inspector_empty")
            .w_full()
            .h_full()
            .center()
            .gap(8.0)
            .px(24.0)
            .child(
                text("No file selected")
                    .font(t.typography.h4_text_style.to_rune())
                    .color(t.global_colors.text.normal),
            );
    };

    let prev_seg = segmented_control(
        app,
        t,
        "preview_mode",
        &[
            ("side", "Split"),
            ("opt", "Optimized"),
            ("orig", "Original"),
        ],
        app.preview_mode.index(),
        true,
        |a: &mut SkissaApp, i| a.preview_mode = PreviewMode::from_index(i),
    );

    let bg_seg = segmented_control(
        app,
        t,
        "backdrop_mode",
        &[("surface", "Panel"), ("light", "Light"), ("dark", "Dark")],
        app.backdrop.index(),
        true,
        |a: &mut SkissaApp, i| a.backdrop = Backdrop::from_index(i),
    );

    let can_save = matches!(item.status, ItemStatus::Done { .. });
    let suggested = match &item.status {
        ItemStatus::Done { out_format, .. } => output_filename(&item.name, *out_format),
        _ => item.name.clone(),
    };
    let save_as_btn = button_tx(
        app,
        t,
        "save_as",
        "Save Copy…",
        ButtonKind::SlimOutlined,
        can_save,
        move |_, tx| {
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
    );

    let dims_str = if item.width > 0 && item.height > 0 {
        format!(
            "{} × {} · {}",
            item.width,
            item.height,
            item.orig_format.label()
        )
    } else {
        item.orig_format.label().to_owned()
    };
    let header_top = row()
        .key("insp_header_top")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(format!("{} ({dims_str})", item.name))
                .color(t.global_colors.text.normal)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .elide_middle(),
        )
        .child(save_as_btn);

    let header_controls = row()
        .key("insp_header_controls")
        .w_full()
        .gap(10.0)
        .items_center()
        .child(prev_seg)
        .child(bg_seg)
        .child(el().grow(1.0));

    let canvas_bg = backdrop_color(app.backdrop, t, dark);

    let orig_is_vec = matches!(
        item.orig_format,
        crate::engine::ImageFormat::Svg | crate::engine::ImageFormat::Avd
    );
    let orig_req = SkissaApp::request_for_bytes(
        format!("orig_{}", item.id),
        SkissaApp::preview_bytes_for(&item.orig_bytes, item.orig_format),
        item.orig_format.is_animated(),
        orig_is_vec,
    );
    let orig_img = async_image(&app.image_loader, &app.orig_preview, &orig_req)
        .content_scale(ContentScale::Fit)
        .placeholder(preview_loading_view(t, scale, "Decoding original preview…"))
        .error(preview_error_view(
            t,
            scale,
            "Could not decode original preview",
        ))
        .build()
        .w_full()
        .grow(1.0);

    let opt_view = match &item.status {
        ItemStatus::Done {
            out_bytes,
            out_format,
            ..
        } => {
            let opt_is_vec = matches!(
                out_format,
                crate::engine::ImageFormat::Svg | crate::engine::ImageFormat::Avd
            );
            let opt_req = SkissaApp::request_for_bytes(
                format!("opt_{}_{}", item.id, item.generation),
                SkissaApp::preview_bytes_for(out_bytes, *out_format),
                out_format.is_animated(),
                opt_is_vec,
            );
            async_image(&app.image_loader, &app.opt_preview, &opt_req)
                .content_scale(ContentScale::Fit)
                .placeholder(preview_loading_view(
                    t,
                    scale,
                    "Decoding optimized preview…",
                ))
                .error(preview_error_view(
                    t,
                    scale,
                    "Could not decode optimized output",
                ))
                .build()
                .w_full()
                .grow(1.0)
        }
        ItemStatus::Queued => preview_loading_view(t, scale, "Queued for compression…"),
        ItemStatus::Running => preview_loading_view(t, scale, "Optimizing in Blood native engine…"),
        ItemStatus::Error(err) => preview_error_view(t, scale, err),
    };

    let outcome = item.outcome();
    let opt_card_title = outcome.inspector_card_title();

    let preview_stage = match app.preview_mode {
        PreviewMode::SideBySide => row()
            .w_full()
            .min_w(0.0)
            .grow(1.0)
            .min_h(0.0)
            .gap(10.0)
            .child(bounded_preview_card(
                t,
                scale,
                &format!("Original · {}", format_bytes(item.orig_bytes.len())),
                canvas_bg,
                dark,
                orig_img,
            ))
            .child(bounded_preview_card(
                t,
                scale,
                &opt_card_title,
                canvas_bg,
                dark,
                opt_view,
            )),
        PreviewMode::Optimized => {
            bounded_preview_card(t, scale, &opt_card_title, canvas_bg, dark, opt_view)
        }
        PreviewMode::Original => bounded_preview_card(
            t,
            scale,
            &format!("Original · {}", format_bytes(item.orig_bytes.len())),
            canvas_bg,
            dark,
            orig_img,
        ),
    };

    let mut metrics_line = outcome.inspector_metrics_line(
        app.config.mode.label(),
        app.config.effort.label(),
    );
    if let Some(dest) = &item.saved_to {
        metrics_line.push_str(&format!(" · Saved to {}", dest.display()));
    }

    col()
        .key("inspector_active")
        .w_full()
        .h_full()
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .child(header_top)
        .child(header_controls)
        .child(divider(t, Orientation::Horizontal).w_full())
        .child(preview_stage)
        .child(
            info_text(t, scale, &metrics_line)
                .w_full()
                .min_w(0.0)
                .truncate(),
        )
}
