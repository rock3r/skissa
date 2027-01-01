mod cli;
mod engine;
mod outcome;
mod preview_stage;
mod queue_table;
mod save_plan;
mod settings_dialog;
mod state;
mod theme_ext;
mod ui;
mod vector_raster;

use rune::{AppSpec, Chrome};
use ruwel_app::tasks;
use ruwel_app_core::tasks::connect;
use state::SkissaApp;
use std::path::PathBuf;
use std::sync::Mutex;

static INITIAL_GUI_PATHS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn init_gui_app() -> SkissaApp {
    let mut app = SkissaApp::new();
    if let Ok(mut guard) = INITIAL_GUI_PATHS.lock() {
        let paths = std::mem::take(&mut *guard);
        if !paths.is_empty() {
            app.add_paths(&paths);
        }
    }
    app
}

fn poll_app(app: &mut SkissaApp, clock: f64, tx: &mut rune::Tx) -> bool {
    let t_changed = tasks::poll(app, tx, |a| &mut a.background);
    let tip_style = ruwel::Theme::light().tooltip;
    let presses = app.ix.presses;
    let tips_changed = app.tips.poll(&tip_style, clock, presses, tx);
    t_changed || tips_changed
}

fn app_spec(initial_paths: Vec<PathBuf>) -> AppSpec<SkissaApp> {
    if let Ok(mut guard) = INITIAL_GUI_PATHS.lock() {
        *guard = initial_paths;
    }
    let mut spec = AppSpec::new("Skissa", (720.0, 480.0), init_gui_app, ui::view);
    spec.min_size = Some((540.0, 380.0));
    spec.setup = Some(|app: &mut SkissaApp, waker| app.register_waker(waker));
    spec.poll = Some(poll_app);
    spec
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse_args(&raw_args) {
        Ok(cli::CliAction::LaunchGui(initial_paths)) => {
            let app = ruwel::fonts::app(app_spec(initial_paths))
                .on_open_files(|a: &mut SkissaApp, paths, _| a.add_paths(paths))
                .chrome(Chrome {
                    full_size_content: true,
                    traffic_lights: Some((14.0, 13.0)),
                    drag_regions: true,
                });
            connect(&app, |a| &mut a.background.tasks);
            app.run();
        }
        Ok(cli::CliAction::PrintAndExit(text)) => {
            print!("{text}");
        }
        Ok(cli::CliAction::Run(opts)) => {
            let (code, stdout, stderr) = cli::execute_cli(&opts);
            if !stdout.is_empty() {
                print!("{stdout}");
            }
            if !stderr.is_empty() {
                eprint!("{stderr}");
            }
            if code != 0 {
                std::process::exit(code);
            }
        }
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{
        Effort, ImageFormat, MetadataFlags, OptimizeConfig, OptimizeMode, OutputFormat,
        optimize_bytes,
    };
    use crate::state::{ItemStatus, ThemeChoice};
    use ruwel_test::{TestWindow, role, text};

    /// Test-only fixture loader — the desktop binary itself ships zero sample images.
    fn load_bundled_sample(name: &str) -> Result<Vec<u8>, String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../web/public/samples")
            .join(name);
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }

    #[test]
    fn blood_staticlib_compresses_png_apng_and_gif_in_process() {
        let ui_png = load_bundled_sample("ui-menus-dark.png").expect("sample png");
        let out = optimize_bytes(
            &ui_png,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Same,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("png optimize");
        assert_eq!(out.out_format, ImageFormat::Png);
        assert!(
            out.bytes.len() < ui_png.len() / 2,
            "expected >50% savings on Retina UI PNG, got {} -> {}",
            ui_png.len(),
            out.bytes.len()
        );

        let gif = load_bundled_sample("pixel-font.gif").expect("sample gif");
        let gif_out = optimize_bytes(
            &gif,
            OptimizeConfig {
                mode: OptimizeMode::Lossless,
                effort: Effort::Max,
                out_fmt: OutputFormat::Same,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("gif optimize");
        assert_eq!(gif_out.out_format, ImageFormat::Gif);
        assert!(gif_out.bytes.len() < gif.len() / 2);

        let apng_from_gif = optimize_bytes(
            &gif,
            OptimizeConfig {
                mode: OptimizeMode::Lossless,
                effort: Effort::Fast,
                out_fmt: OutputFormat::PngApng,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("gif->apng");
        assert_eq!(apng_from_gif.out_format, ImageFormat::Apng);
        assert!(apng_from_gif.bytes.len() < gif_out.bytes.len());

        // PNG -> WebP & PNG -> JPEG
        let webp = optimize_bytes(
            &ui_png,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Webp,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("png->webp");
        assert_eq!(webp.out_format, ImageFormat::Webp);
        assert!(webp.bytes.len() < ui_png.len());

        let jpeg = optimize_bytes(
            &ui_png,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Jpeg,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("png->jpeg");
        assert_eq!(jpeg.out_format, ImageFormat::Jpeg);
        assert!(jpeg.bytes.len() < ui_png.len());

        // SVG optimization + SVG -> AVD -> SVG roundtrip
        let raw_svg = br##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24.000 24.000"><metadata>junk</metadata><path d="M 2.000 12.000 L 22.000 12.000 L 22.000 16.000 L 2.000 16.000 Z" fill="#ffffff" opacity="1.0"/></svg>"##;
        let opt_svg = optimize_bytes(
            raw_svg,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Same,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("svg opt");
        assert_eq!(opt_svg.out_format, ImageFormat::Svg);
        assert!(opt_svg.bytes.len() < raw_svg.len());

        let avd = optimize_bytes(
            &opt_svg.bytes,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Avd,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("svg->avd");
        assert_eq!(avd.out_format, ImageFormat::Avd);

        let back_svg = optimize_bytes(
            &avd.bytes,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Svg,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("avd->svg");
        assert_eq!(back_svg.out_format, ImageFormat::Svg);

        // Animated SVG (CSS @keyframes + SMIL) -> APNG, Animated GIF & Animated WebP via upstream rune-svg!
        let anim_svg = load_bundled_sample("anim-press.svg").expect("anim-press.svg");
        assert_eq!(
            crate::engine::inspect_header(&anim_svg).0,
            ImageFormat::AnimatedSvg
        );
        let anim_apng = optimize_bytes(
            &anim_svg,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::PngApng,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("anim svg -> apng");
        assert_eq!(anim_apng.out_format, ImageFormat::Apng);
        assert!(anim_apng.bytes.len() > 1000);

        let anim_gif = optimize_bytes(
            &anim_svg,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Gif,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("anim svg -> gif");
        assert_eq!(anim_gif.out_format, ImageFormat::Gif);
        assert!(anim_gif.bytes.len() > 1000);

        let anim_webp = optimize_bytes(
            &anim_svg,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::Webp,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("anim svg -> webp");
        assert_eq!(anim_webp.out_format, ImageFormat::AnimatedWebp);
        assert_eq!(&anim_webp.bytes[12..16], b"VP8X");

        // Android <animated-vector> -> SMIL SVG -> APNG via rune-svg + Blood!
        let anim_avd = br##"<animated-vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt">
  <aapt:attr name="android:drawable">
    <vector android:width="48dp" android:height="48dp" android:viewportWidth="48" android:viewportHeight="48">
      <group android:name="spinner" android:pivotX="24" android:pivotY="24">
        <path android:name="bar" android:fillColor="#FF623AED" android:pathData="M20,6 L28,6 L28,42 L20,42 Z"/>
      </group>
    </vector>
  </aapt:attr>
  <target android:name="spinner">
    <aapt:attr name="android:animation">
      <objectAnimator android:propertyName="rotation" android:duration="1000" android:valueFrom="0" android:valueTo="360" android:repeatCount="-1"/>
    </aapt:attr>
  </target>
</animated-vector>"##;
        assert_eq!(
            crate::engine::inspect_header(anim_avd).0,
            ImageFormat::AnimatedAvd
        );
        let avd_apng = optimize_bytes(
            anim_avd,
            OptimizeConfig {
                mode: OptimizeMode::UiSmart,
                effort: Effort::Fast,
                out_fmt: OutputFormat::PngApng,
                meta: MetadataFlags::STRIP_ALL,
            },
        )
        .expect("anim avd -> apng");
        assert_eq!(avd_apng.out_format, ImageFormat::Apng);
        assert!(avd_apng.bytes.len() > 500);
        println!(
            "Animated SVG -> APNG: {} B | GIF: {} B | Anim WebP: {} B | Animated AVD -> APNG: {} B",
            anim_apng.bytes.len(),
            anim_gif.bytes.len(),
            anim_webp.bytes.len(),
            avd_apng.bytes.len()
        );
    }

    fn mk_item(id: u64, name: &str, bytes: Vec<u8>, fmt: ImageFormat, w: u32, h: u32) -> crate::state::QueueItem {
        crate::state::QueueItem {
            id,
            name: name.to_owned(),
            source_path: None,
            source_stamp: None,
            backup_path: None,
            orig_bytes: std::sync::Arc::from(bytes),
            orig_format: fmt,
            width: w,
            height: h,
            target_fmt: None,
            status: ItemStatus::Queued,
            generation: 1,
            saved_to: None,
        }
    }

    #[test]
    fn empty_state_has_icon_bottom_bar_no_again_no_dots_no_samples() {
        for dark in [false, true] {
            let mut app = SkissaApp::new();
            app.theme_choice = if dark {
                ThemeChoice::Dark
            } else {
                ThemeChoice::Light
            };
            let builder = TestWindow::new(720.0, 480.0);
            let mut ui = if dark {
                builder.dark().open(app, ui::view)
            } else {
                builder.open(app, ui::view)
            };
            ui.allow_endless_motion(true);

            assert!(ui.has("auto_drop_canvas"));
            assert!(ui.has("drop_icon_stack"));
            assert!(ui.has(text("Drop images to optimize")));
            // Icon buttons on bottom bar
            assert!(ui.has("add_files"));
            assert!(ui.has("clear_all"));
            assert!(ui.has("toggle_inspector"));
            assert!(ui.has("open_settings"));
            // Removed clutter: no Again, no ···, no Samples, no top toolbar
            assert!(!ui.has(role("button", "Again")));
            assert!(!ui.has(role("button", "···")));
            assert!(!ui.has(role("button", "Samples")));
            assert!(!ui.has("advanced_toolbar"));
        }
    }

    #[test]
    fn settings_dialog_tabs_pass_layout_lint_light_and_dark() {
        for dark in [false, true] {
            let mut app = SkissaApp::new();
            app.theme_choice = if dark {
                ThemeChoice::Dark
            } else {
                ThemeChoice::Light
            };
            let builder = TestWindow::new(720.0, 480.0);
            let mut ui = if dark {
                builder.dark().open(app, ui::view)
            } else {
                builder.open(app, ui::view)
            };
            ui.allow_endless_motion(true);

            ui.click("open_settings");
            assert!(ui.rt.state.settings_open);
            assert!(ui.has(text("Skissa Settings")));
            assert!(ui.has(text("Save optimized files in-place automatically")));
            assert!(ui.has(text("Keep backup copies of originals in /tmp")));

            // Toggle opt-out /tmp backup checkbox
            ui.click("opt_backup_tmp");
            assert!(!ui.rt.state.backup_originals_to_tmp);
            ui.click("opt_backup_tmp");
            assert!(ui.rt.state.backup_originals_to_tmp);

            // Switch tabs
            ui.click(text("Quality"));
            assert!(ui.has(text("Compression mode")));
            ui.click(text("Optimization"));
            assert!(ui.has(text("Optimization level")));
            ui.click("settings_done");
            assert!(!ui.rt.state.settings_open);
        }
    }

    #[test]
    fn save_in_place_default_backs_up_to_tmp_opt_out_and_restores_original() {
        let tmp_root = std::env::temp_dir().join(format!(
            "skissa-inplace-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_root);
        std::fs::create_dir_all(&tmp_root).unwrap();

        let orig_png = load_bundled_sample("ui-menus-dark.png").unwrap();
        let file_a = tmp_root.join("ui-menus-dark.png");
        std::fs::write(&file_a, &orig_png).unwrap();

        // 1. Default: save_in_place = true, backup_originals_to_tmp = true
        let mut app = SkissaApp::new();
        app.backup_dir = tmp_root.join("backups");
        app.config.effort = Effort::Fast;
        assert!(app.save_in_place);
        assert!(app.backup_originals_to_tmp);

        let mut item = mk_item(1, "ui-menus-dark.png", orig_png.clone(), ImageFormat::Png, 1440, 840);
        item.source_path = Some(file_a.clone());
        item.source_stamp = crate::save_plan::capture_source_stamp(&file_a);
        app.items.push(item);
        app.compress_all_blocking();

        let disk_after = std::fs::read(&file_a).unwrap();
        assert!(
            disk_after.len() < orig_png.len(),
            "in-place default should shrink file on disk"
        );
        let backup_path = app.items[0]
            .backup_path
            .clone()
            .expect("original should be backed up to /tmp dir");
        assert_eq!(
            std::fs::read(&backup_path).unwrap(),
            orig_png,
            "backup copy must match untouched original byte-for-byte"
        );

        // 2. Restore original brings exact bytes back to disk
        app.restore_original(1);
        assert_eq!(std::fs::read(&file_a).unwrap(), orig_png);
        assert!(app.items[0].saved_to.is_none());

        // 3. Opt-out: backup_originals_to_tmp = false writes in-place with NO backup
        let file_b = tmp_root.join("no-backup.png");
        std::fs::write(&file_b, &orig_png).unwrap();
        let mut app2 = SkissaApp::new();
        app2.backup_dir = tmp_root.join("backups-disabled");
        app2.backup_originals_to_tmp = false;
        app2.config.effort = Effort::Fast;
        let mut item2 = mk_item(1, "no-backup.png", orig_png.clone(), ImageFormat::Png, 1440, 840);
        item2.source_path = Some(file_b.clone());
        item2.source_stamp = crate::save_plan::capture_source_stamp(&file_b);
        app2.items.push(item2);
        app2.compress_all_blocking();
        assert!(std::fs::read(&file_b).unwrap().len() < orig_png.len());
        assert!(app2.items[0].backup_path.is_none());
        assert!(!app2.backup_dir.exists());

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn transcode_from_original_uses_untouched_bytes_and_writes_sibling() {
        let tmp_root = std::env::temp_dir().join(format!(
            "skissa-transcode-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_root);
        std::fs::create_dir_all(&tmp_root).unwrap();

        let orig_png = load_bundled_sample("ui-menus-dark.png").unwrap();
        let src_file = tmp_root.join("screenshot.png");
        std::fs::write(&src_file, &orig_png).unwrap();

        let mut app = SkissaApp::new();
        app.backup_dir = tmp_root.join("backups");
        app.config.mode = OptimizeMode::UiSmart;
        app.config.effort = Effort::Fast;

        let mut item = mk_item(1, "screenshot.png", orig_png.clone(), ImageFormat::Png, 1440, 840);
        item.source_path = Some(src_file.clone());
        item.source_stamp = crate::save_plan::capture_source_stamp(&src_file);
        app.items.push(item);
        app.compress_all_blocking();

        // Now trigger transcode from original -> WebP (using a distinct item id)
        let src_orig_ptr = app.items[0].orig_bytes.clone();
        app.next_id = 2;
        let new_id = app.next_id;
        app.next_id += 1;
        app.items.insert(
            1,
            crate::state::QueueItem {
                id: new_id,
                name: "screenshot.png".to_owned(),
                source_path: Some(src_file.clone()),
                source_stamp: None,
                backup_path: None,
                orig_bytes: src_orig_ptr,
                orig_format: ImageFormat::Png,
                width: 1440,
                height: 840,
                target_fmt: Some(OutputFormat::Webp),
                status: ItemStatus::Queued,
                generation: 1,
                saved_to: None,
            },
        );
        app.compress_all_blocking();

        assert_eq!(app.items[1].orig_bytes.as_ref(), orig_png.as_slice());
        assert!(matches!(
            app.items[1].status,
            ItemStatus::Done {
                out_format: ImageFormat::Webp,
                ..
            }
        ));
        let sibling = app.items[1]
            .saved_to
            .clone()
            .expect("transcoded sibling file saved");
        assert_eq!(sibling.extension().and_then(|e| e.to_str()), Some("webp"));
        assert!(sibling.exists());

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn narrow_540x380_table_and_840x560_inspector_pass_layout_lint_light_and_dark() {
        let png = load_bundled_sample("ui-menus-dark.png").unwrap();
        let svg = load_bundled_sample("skissa-badge.svg").unwrap();
        let (svg_fmt, sw, sh) = crate::engine::inspect_header(&svg);
        assert_eq!(svg_fmt, ImageFormat::Svg);
        assert_eq!((sw, sh), (128, 128));

        for dark in [false, true] {
            // 1. Compact table at 540x380
            let mut app = SkissaApp::new();
            app.theme_choice = if dark { ThemeChoice::Dark } else { ThemeChoice::Light };
            app.config.effort = Effort::Fast;
            app.items.push(mk_item(
                1,
                "ic_onboarding_hero_illustration_dark_xhdpi_v3_final.png",
                png.clone(),
                ImageFormat::Png,
                1440,
                840,
            ));
            app.compress_all_blocking();
            app.drop_hovered = true;

            let b = TestWindow::new(540.0, 380.0);
            let ui = if dark { b.dark().open(app, ui::view) } else { b.open(app, ui::view) };
            assert!(ui.has("queue_table"));
            assert!(ui.has("skissa_drop_overlay"));

            // 2. Inspector split at 840x560 with wrapped error card
            let mut app2 = SkissaApp::new();
            app2.theme_choice = if dark { ThemeChoice::Dark } else { ThemeChoice::Light };
            app2.show_inspector = true;
            app2.config.effort = Effort::Fast;
            app2.items.push(mk_item(
                1,
                "ic_onboarding_hero_illustration_dark_xhdpi_v3_final.png",
                png.clone(),
                ImageFormat::Png,
                1440,
                840,
            ));
            app2.items.push(mk_item(2, "skissa-badge.svg", svg.clone(), svg_fmt, sw, sh));
            app2.compress_all_blocking();
            app2.items[0].status = ItemStatus::Error(
                "Could not decode file: extremely long diagnostic message that must wrap cleanly inside the preview card without escaping its bounds".to_owned(),
            );
            app2.sync_list_items();

            // Open at 840x560 WITH layout linter ENABLED!
            let b2 = TestWindow::new(840.0, 560.0);
            let mut ui2 = if dark { b2.dark().open(app2, ui::view) } else { b2.open(app2, ui::view) };
            assert!(ui2.has("inspector_active"));
            ui2.press("Tab");
            ui2.press("Tab");
        }
    }

    #[test]
    fn title_bar_clears_traffic_lights_and_hover_tooltips_and_right_click_work() {
        let png = load_bundled_sample("ui-menus-dark.png").unwrap();
        let mut app = SkissaApp::new();
        app.config.effort = Effort::Fast;
        app.items.push(mk_item(1, "ui-menus-dark.png", png, ImageFormat::Png, 1440, 840));
        app.compress_all_blocking();

        let mut ui = TestWindow::new(720.0, 480.0).open(app, ui::view);

        // 1. Title bar sits at top (>= 38pt) so table header never collides with macOS traffic lights
        let els = ui.rt.elements();
        let bar = els
            .iter()
            .find(|e| e.key.as_deref() == Some("skissa_title_bar"))
            .expect("skissa_title_bar present");
        let hdr = els
            .iter()
            .find(|e| e.key.as_deref() == Some("queue_table_header"))
            .expect("queue_table_header present");
        assert!(bar.rect[3] >= 38.0, "title bar height too small: {:?}", bar.rect);
        assert!(
            hdr.rect[1] >= bar.rect[3],
            "table header y={} overlaps title bar h={}",
            hdr.rect[1],
            bar.rect[3]
        );

        // 2. Hovering Settings icon button shows real tooltip after show delay
        let (sx, sy) = ui.rt.find("open_settings").expect("open_settings present");
        ui.rt.pointer_move(sx, sy);
        for _ in 0..25 {
            ui.advance(0.05);
            ui.update(|app, tx| {
                poll_app(app, tx.clock(), tx);
            });
        }
        assert!(
            ui.has("tip_open_settings"),
            "hovering open_settings did not show tooltip!"
        );

        // 3. Right-clicking on the filename area of row 1 opens context menu & Inspect works
        let row_rect = ui
            .rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("queue_row_1"))
            .expect("queue_row_1 present")
            .rect;
        let rx = row_rect[0] + 90.0; // right on top of the filename text!
        let ry = row_rect[1] + row_rect[3] * 0.5;
        ui.rt.pointer_move(rx, ry);
        ui.advance(0.05);
        ui.rt.button_down(rx, ry, rune::PointerButton::Secondary);
        ui.rt.button_up(rx, ry, rune::PointerButton::Secondary);
        ui.advance(0.05);
        assert!(ui.has("row_context_menu"), "right-click on filename text did not open context menu!");
        ui.click("ctx_inspect");
        assert!(ui.rt.state.show_inspector, "clicking Inspect Preview in context menu did not open inspector!");
        assert!(ui.rt.state.row_ctx.is_none(), "context menu did not close after clicking item!");
    }

    #[test]
    #[ignore]
    fn capture_redesign_shots() {
        use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
        use std::path::Path;

        let dir = Path::new("/tmp/skissa-redesign");
        std::fs::create_dir_all(dir).unwrap();
        let gpu = Gpu::headless();

        let snap = |gpu: &Gpu, ui: &mut ruwel_test::Ui<SkissaApp>, name: &str| {
            for _ in 0..24 {
                let orig_done = !matches!(
                    ui.rt.state.orig_preview.slot().state(),
                    ruwel::image::ImageState::Loading { .. }
                );
                let opt_done = !matches!(
                    ui.rt.state.opt_preview.slot().state(),
                    ruwel::image::ImageState::Loading { .. }
                );
                ui.advance(0.05);
                if ui.rt.state.items.is_empty() || !ui.rt.state.show_inspector || (orig_done && opt_done) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            ui.advance(0.05);
            let rt = &mut ui.rt;
            let (w, h) = (
                (rt.viewport.0 * rt.env.scale).round() as u32,
                (rt.viewport.1 * rt.env.scale).round() as u32,
            );
            let format = if rt.srgb_blend() {
                OFFSCREEN_FORMAT.remove_srgb_suffix()
            } else {
                OFFSCREEN_FORMAT
            };
            let mut renderer = Renderer::new(&gpu.device, format);
            renderer.set_srgb_blend(rt.srgb_blend());
            let target = Offscreen::with_format(&gpu.device, w, h, format);
            renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
            renderer.set_spatial_nodes(rt.spatial_nodes());
            renderer.prepare(
                &gpu.device,
                &gpu.queue,
                &mut rt.text.atlas,
                &rt.instances,
                (w, h),
            );
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            renderer.draw(&mut enc, &target.view, rt.clear_color());
            target.copy(&mut enc);
            renderer.submit(&gpu.queue, enc);
            let rgba = target.read(&gpu.device);
            write_png(&dir.join(name), w, h, &rgba).expect("write png");
        };

        let make_queue = |dark: bool, show_inspector: bool| {
            let mut app = SkissaApp::new();
            app.show_inspector = show_inspector;
            app.theme_choice = if dark { ThemeChoice::Dark } else { ThemeChoice::Light };
            let fixtures = [
                "ui-menus-dark.png",
                "skissa-badge.svg",
                "anim-patches.apng",
                "pixel-font.gif",
                "anim-press.svg",
            ];
            for (idx, fname) in fixtures.into_iter().enumerate() {
                let bytes = load_bundled_sample(fname).unwrap();
                let (fmt, w, h) = crate::engine::inspect_header(&bytes);
                app.items.push(mk_item((idx + 1) as u64, fname, bytes, fmt, w, h));
            }
            app.compress_all_blocking();
            app
        };

        let add_mixed_rows = |app: &mut SkissaApp| {
            let mut err_item = mk_item(90, "corrupt-upload.png", vec![0u8; 42_100], ImageFormat::Png, 0, 0);
            err_item.status = ItemStatus::Error("Could not decode PNG stream".to_owned());
            app.items.push(err_item);

            let mut run_item = mk_item(91, "hero-banner-4k.png", vec![0u8; 612_000], ImageFormat::Png, 3840, 2160);
            run_item.status = ItemStatus::Running;
            app.items.push(run_item);

            let mut unch_item = mk_item(92, "already-tiny-icon.png", vec![0u8; 1_240], ImageFormat::Png, 32, 32);
            unch_item.status = ItemStatus::Done {
                out_bytes: std::sync::Arc::from(vec![0u8; 1_240]),
                out_format: ImageFormat::Png,
                out_name: "already-tiny-icon.png".to_owned(),
                elapsed_ms: 8,
            };
            app.items.push(unch_item);
            app.sync_list_items();
        };

        // 1 & 2. Empty state Light & Dark (720x480) — centered drop arrow + icon bottom bar
        {
            let mut app = SkissaApp::new();
            app.theme_choice = ThemeChoice::Light;
            let mut ui = TestWindow::new(720.0, 480.0).open(app, ui::view);
            ui.allow_endless_motion(true);
            snap(&gpu, &mut ui, "01_empty_light.png");
        }
        {
            let mut app = SkissaApp::new();
            app.theme_choice = ThemeChoice::Dark;
            let mut ui = TestWindow::new(720.0, 480.0).dark().open(app, ui::view);
            ui.allow_endless_motion(true);
            snap(&gpu, &mut ui, "02_empty_dark.png");
        }

        // 3 & 4. Rich Table Light & Dark (720x480)
        {
            let mut ui = TestWindow::new(720.0, 480.0).open(make_queue(false, false), ui::view);
            ui.allow_endless_motion(true);
            ui.update(|app, _| add_mixed_rows(app));
            snap(&gpu, &mut ui, "03_table_light.png");
        }
        {
            let mut ui = TestWindow::new(720.0, 480.0).dark().open(make_queue(true, false), ui::view);
            ui.allow_endless_motion(true);
            ui.update(|app, _| add_mixed_rows(app));
            snap(&gpu, &mut ui, "04_table_dark.png");
        }

        // 5. Right-click Context Menu on row (Dark, 720x480)
        {
            let mut app = make_queue(true, false);
            app.items[0].source_path = Some(std::path::PathBuf::from("/tmp/ui-menus-dark.png"));
            app.items[0].saved_to = Some(std::path::PathBuf::from("/tmp/ui-menus-dark.png"));
            let mut ui = TestWindow::new(720.0, 480.0).dark().open(app, ui::view);
            ui.update(|app, _| app.open_row_context_menu(1, (220.0, 62.0)));
            snap(&gpu, &mut ui, "05_context_menu_dark.png");
        }

        // 6 & 7. Settings Dialog (General Light & Quality Dark)
        {
            let app = make_queue(false, false);
            let mut ui = TestWindow::new(720.0, 520.0).open(app, ui::view);
            ui.click("open_settings");
            snap(&gpu, &mut ui, "06_settings_general_light.png");
        }
        {
            let app = make_queue(true, false);
            let mut ui = TestWindow::new(720.0, 520.0).dark().open(app, ui::view);
            ui.click("open_settings");
            ui.click(text("Quality"));
            snap(&gpu, &mut ui, "07_settings_quality_dark.png");
        }

        // 8. Split Preview Inspector toggled ON (Dark, 1080x660) — zero toolbar clutter!
        {
            let app = make_queue(true, true);
            let mut ui = TestWindow::new(1080.0, 660.0).dark().open(app, ui::view);
            snap(&gpu, &mut ui, "08_inspector_split_dark.png");
        }
    }
}
