//! Headless CLI & on-demand agent/user guide for `skissa`.
//!
//! Invoking `skissa` with no arguments (or with `--gui`) launches the native desktop app.
//! Passing files, flags, or `guide` runs the multi-core Pure-Blood engine directly from the
//! terminal with deterministic defaults, safe `/tmp` original backups, structured `--json`
//! output, and illustrative error messages.

use crate::engine::{
    Effort, ImageFormat, MetadataFlags, OptimizeConfig, OptimizeMode, OutputFormat, format_bytes,
    inspect_header, optimize_bytes, output_filename,
};
use crate::save_plan::{
    capture_source_stamp, sanitize_filename, stamp_matches, write_new_file_atomic,
    write_replace_atomic,
};
use std::path::{Path, PathBuf};

/// Semantic version stamped at build time (override via `SKISSA_VERSION` env var during releases).
pub fn app_version() -> &'static str {
    option_env!("SKISSA_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Top-level dispatch result from CLI parsing.
#[derive(Debug, PartialEq, Eq)]
pub enum CliAction {
    /// Launch the desktop GUI, optionally pre-loading initial paths.
    LaunchGui(Vec<PathBuf>),
    /// Print text to stdout and exit 0.
    PrintAndExit(String),
    /// Execute headless compression / transcoding.
    Run(CliOptions),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliOptions {
    pub inputs: Vec<PathBuf>,
    pub out: Option<PathBuf>,
    pub config: OptimizeConfig,
    pub backup: bool,
    pub overwrite: bool,
    pub dry_run: bool,
    pub json: bool,
}

#[derive(Clone, Debug)]
pub struct CliFileReport {
    pub input: String,
    pub output: Option<String>,
    pub backup: Option<String>,
    pub orig_format: &'static str,
    pub out_format: Option<&'static str>,
    pub width: u32,
    pub height: u32,
    pub orig_bytes: usize,
    pub out_bytes: Option<usize>,
    pub elapsed_ms: u64,
    pub status: &'static str,
    pub error: Option<String>,
}

const KNOWN_FLAGS: &[&str] = &[
    "--help",
    "-h",
    "--version",
    "-V",
    "--guide",
    "--gui",
    "--mode",
    "--effort",
    "--to",
    "--out",
    "-o",
    "--keep",
    "--no-backup",
    "--overwrite",
    "--dry-run",
    "--json",
];

const GUIDE_TOPICS: &[&str] = &["all", "overview", "formats", "metadata", "safety", "json", "examples"];

pub fn parse_args(args: &[String]) -> Result<CliAction, String> {
    // macOS Finder launches pass `-psn_0_...` — treat as GUI launch.
    let filtered: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with("-psn_"))
        .cloned()
        .collect();

    if filtered.is_empty() {
        return Ok(CliAction::LaunchGui(Vec::new()));
    }

    // Handle subcommand `skissa guide [topic]`
    if filtered[0] == "guide" {
        if filtered.len() > 2 {
            return Err(format!(
                "Error: `skissa guide` accepts at most one topic.\n\n\
                 Valid topics: {}\n\n\
                 Example:\n  skissa guide formats",
                GUIDE_TOPICS.join(", ")
            ));
        }
        let topic = filtered.get(1).map(|s| s.as_str()).unwrap_or("all");
        return render_guide(topic).map(CliAction::PrintAndExit);
    }

    let mut gui = false;
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut out: Option<PathBuf> = None;
    let mut config = OptimizeConfig::default();
    let mut backup = true;
    let mut overwrite = false;
    let mut dry_run = false;
    let mut json = false;
    let mut end_of_flags = false;

    let mut i = 0;
    while i < filtered.len() {
        let arg = &filtered[i];
        if !end_of_flags && arg == "--" {
            end_of_flags = true;
            i += 1;
            continue;
        }
        if !end_of_flags && arg.starts_with('-') {
            match arg.as_str() {
                "-h" | "--help" => return Ok(CliAction::PrintAndExit(render_help())),
                "-V" | "--version" => {
                    return Ok(CliAction::PrintAndExit(format!("{}\n", app_version())));
                }
                "--guide" => {
                    let topic = filtered
                        .get(i + 1)
                        .filter(|s| !s.starts_with('-'))
                        .map(|s| s.as_str())
                        .unwrap_or("all");
                    return render_guide(topic).map(CliAction::PrintAndExit);
                }
                "--gui" => {
                    gui = true;
                    i += 1;
                }
                "--no-backup" => {
                    backup = false;
                    i += 1;
                }
                "--overwrite" => {
                    overwrite = true;
                    i += 1;
                }
                "--dry-run" => {
                    dry_run = true;
                    i += 1;
                }
                "--json" => {
                    json = true;
                    i += 1;
                }
                "--mode" => {
                    let val = require_value(&filtered, i, "--mode", "lossless|ui-smart|lossy")?;
                    config.mode = parse_mode(val)?;
                    i += 2;
                }
                "--effort" => {
                    let val = require_value(&filtered, i, "--effort", "fast|balanced|max")?;
                    config.effort = parse_effort(val)?;
                    i += 2;
                }
                "--to" => {
                    let val = require_value(
                        &filtered,
                        i,
                        "--to",
                        "same|png|apng|gif|webp|jpeg|svg|avd",
                    )?;
                    config.out_fmt = parse_output_format(val)?;
                    i += 2;
                }
                "-o" | "--out" => {
                    let val = require_value(&filtered, i, arg, "<file-or-dir>")?;
                    out = Some(PathBuf::from(val));
                    i += 2;
                }
                "--keep" => {
                    let val = require_value(
                        &filtered,
                        i,
                        "--keep",
                        "color,camera,gps,other|all|none",
                    )?;
                    config.meta = parse_keep(val)?;
                    i += 2;
                }
                other => {
                    // Handle `--flag=value` forms gracefully
                    if let Some((flag, val)) = other.split_once('=') {
                        match flag {
                            "--mode" => {
                                config.mode = parse_mode(val)?;
                                i += 1;
                                continue;
                            }
                            "--effort" => {
                                config.effort = parse_effort(val)?;
                                i += 1;
                                continue;
                            }
                            "--to" => {
                                config.out_fmt = parse_output_format(val)?;
                                i += 1;
                                continue;
                            }
                            "--out" => {
                                out = Some(PathBuf::from(val));
                                i += 1;
                                continue;
                            }
                            "--keep" => {
                                config.meta = parse_keep(val)?;
                                i += 1;
                                continue;
                            }
                            "--guide" => {
                                return render_guide(val).map(CliAction::PrintAndExit);
                            }
                            _ => return Err(unknown_flag_error(flag)),
                        }
                    }
                    return Err(unknown_flag_error(other));
                }
            }
        } else {
            inputs.push(PathBuf::from(arg));
            i += 1;
        }
    }

    if gui {
        return Ok(CliAction::LaunchGui(inputs));
    }

    if inputs.is_empty() {
        return Err(
            "Error: no input files or directories were provided.\n\n\
             Examples:\n  \
               skissa photo.png                      # optimize in-place (with /tmp backup)\n  \
               skissa --to webp hero.png             # transcode to hero.webp\n  \
               skissa --dry-run --json assets/       # measure folder savings as JSON\n  \
               skissa --gui                          # open the desktop window\n\n\
             Run `skissa --guide` for the full CLI & agent guide."
                .to_owned(),
        );
    }

    Ok(CliAction::Run(CliOptions {
        inputs,
        out,
        config,
        backup,
        overwrite,
        dry_run,
        json,
    }))
}

fn require_value<'a>(
    args: &'a [String],
    idx: usize,
    flag: &str,
    expected: &str,
) -> Result<&'a str, String> {
    args.get(idx + 1).map(|s| s.as_str()).ok_or_else(|| {
        format!(
            "Error: `{flag}` requires a value ({expected}).\n\n\
             Example:\n  skissa {flag} {} image.png",
            expected.split('|').next().unwrap_or("value")
        )
    })
}

fn parse_mode(val: &str) -> Result<OptimizeMode, String> {
    match val.to_ascii_lowercase().as_str() {
        "lossless" => Ok(OptimizeMode::Lossless),
        "ui-smart" | "uismart" | "ui" | "auto-index" => Ok(OptimizeMode::UiSmart),
        "lossy" => Ok(OptimizeMode::Lossy),
        _ => Err(format!(
            "Error: invalid value `{val}` for `--mode`.\n\n\
             Valid values:\n  \
               lossless   Pixel-identical optimization (default)\n  \
               ui-smart   Auto-indexes flat UI graphics & icons into tiny palettes\n  \
               lossy      Smaller files for photos & web assets\n\n\
             Example:\n  skissa --mode ui-smart screenshot.png"
        )),
    }
}

fn parse_effort(val: &str) -> Result<Effort, String> {
    match val.to_ascii_lowercase().as_str() {
        "fast" => Ok(Effort::Fast),
        "balanced" | "normal" => Ok(Effort::Balanced),
        "max" | "insane" => Ok(Effort::Max),
        _ => Err(format!(
            "Error: invalid value `{val}` for `--effort`.\n\n\
             Valid values: fast, balanced (default), max\n\n\
             Example:\n  skissa --effort max hero.png"
        )),
    }
}

fn parse_output_format(val: &str) -> Result<OutputFormat, String> {
    match val.to_ascii_lowercase().as_str() {
        "same" => Ok(OutputFormat::Same),
        "png" | "apng" => Ok(OutputFormat::PngApng),
        "gif" => Ok(OutputFormat::Gif),
        "webp" => Ok(OutputFormat::Webp),
        "jpg" | "jpeg" => Ok(OutputFormat::Jpeg),
        "svg" => Ok(OutputFormat::Svg),
        "avd" | "xml" => Ok(OutputFormat::Avd),
        _ => Err(format!(
            "Error: invalid target format `{val}` for `--to`.\n\n\
             Valid formats: same (default), png, apng, gif, webp, jpeg, svg, avd\n\n\
             Examples:\n  \
               skissa --to webp photo.png\n  \
               skissa --to avd icon.svg"
        )),
    }
}

fn parse_keep(val: &str) -> Result<MetadataFlags, String> {
    let lower = val.to_ascii_lowercase();
    if lower == "none" || lower == "strip" {
        return Ok(MetadataFlags::STRIP_ALL);
    }
    if lower == "all" {
        return Ok(MetadataFlags::KEEP_ALL);
    }
    let mut flags = MetadataFlags::STRIP_ALL;
    for part in lower.split(',').filter(|s| !s.is_empty()) {
        match part.trim() {
            "color" | "icc" | "profile" => flags.color = true,
            "camera" | "exif" => flags.camera = true,
            "gps" | "location" => flags.gps = true,
            "other" | "xmp" | "iptc" => flags.other = true,
            unknown => {
                return Err(format!(
                    "Error: unknown metadata group `{unknown}` in `--keep {val}`.\n\n\
                     Valid groups: color, camera, gps, other, all, none (comma-separated)\n\n\
                     Examples:\n  \
                       skissa --keep color photo.jpg          # default: keep ICC, strip EXIF/GPS\n  \
                       skissa --keep color,camera photo.jpg   # keep ICC + camera EXIF, strip GPS\n  \
                       skissa --keep none icon.png            # strip all metadata"
                ));
            }
        }
    }
    Ok(flags)
}

fn unknown_flag_error(flag: &str) -> String {
    let suggestion = closest_match(flag, KNOWN_FLAGS);
    let hint = match suggestion {
        Some(s) => format!("Did you mean `{s}`?\n\n"),
        None => String::new(),
    };
    format!(
        "Error: unknown option `{flag}`.\n\n\
         {hint}\
         Run `skissa --help` for options or `skissa --guide` for the full CLI guide."
    )
}

fn closest_match<'a>(needle: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let mut best: Option<(&str, usize)> = None;
    for &c in candidates {
        let d = levenshtein(needle, c);
        if d <= 3 && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((c, d));
        }
    }
    best.map(|(s, _)| s)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, &ac) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

pub fn render_help() -> String {
    format!(
        "Skissa {} — Squish Kilobytes In Stills, Sprites & Animations\n\
         \n\
         USAGE:\n  \
           skissa                              Open desktop app\n  \
           skissa [OPTIONS] <FILE|DIR>...      Optimize or transcode from CLI\n  \
           skissa guide [TOPIC]                On-demand CLI & agent user guide\n\
         \n\
         OPTIONS:\n  \
           --mode <lossless|ui-smart|lossy>    Compression mode [default: lossless]\n  \
           --effort <fast|balanced|max>        Optimization effort [default: balanced]\n  \
           --to <same|png|apng|gif|webp|jpeg|svg|avd>\n  \
                                               Target output format [default: same]\n  \
           -o, --out <FILE|DIR>                Write output to path or directory\n  \
           --keep <color,camera,gps,other|all|none>\n  \
                                               Metadata groups to preserve [default: color]\n  \
           --no-backup                         Skip /tmp original backups on in-place saves\n  \
           --overwrite                         Allow replacing existing files with -o / --to\n  \
           --dry-run                           Measure savings without writing files\n  \
           --json                              Emit machine-readable JSON summary\n  \
           --gui                               Launch desktop app (pre-loading any files)\n  \
           --guide [TOPIC]                     Print CLI guide (topics: {})\n  \
           -V, --version                       Print version\n  \
           -h, --help                          Print this help\n",
        app_version(),
        GUIDE_TOPICS.join(", ")
    )
}

pub fn render_guide(topic: &str) -> Result<String, String> {
    let lower = topic.to_ascii_lowercase();
    match lower.as_str() {
        "all" => Ok([
            guide_overview(),
            guide_formats(),
            guide_metadata(),
            guide_safety(),
            guide_json(),
            guide_examples(),
        ]
        .join("\n")),
        "overview" => Ok(guide_overview().to_owned()),
        "formats" => Ok(guide_formats().to_owned()),
        "metadata" => Ok(guide_metadata().to_owned()),
        "safety" => Ok(guide_safety().to_owned()),
        "json" => Ok(guide_json().to_owned()),
        "examples" => Ok(guide_examples().to_owned()),
        _ => {
            let suggestion = closest_match(&lower, GUIDE_TOPICS);
            let hint = suggestion
                .map(|s| format!("Did you mean `skissa guide {s}`?\n\n"))
                .unwrap_or_default();
            Err(format!(
                "Error: unknown guide topic `{topic}`.\n\n\
                 {hint}\
                 Valid topics: {}\n\n\
                 Example:\n  skissa guide formats",
                GUIDE_TOPICS.join(", ")
            ))
        }
    }
}

fn guide_overview() -> &'static str {
    "# Skissa CLI Guide — Overview\n\
     \n\
     Skissa runs the multi-core Pure-Blood optimizer locally with deterministic defaults:\n\
       - Mode:   lossless (pixel-identical; never bands gradients)\n\
       - Effort: balanced (all CPU cores)\n\
       - Keep:   color (preserves ICC/sRGB/gamma; strips camera EXIF, GPS, XMP/IPTC)\n\
       - Write:  in-place for same-format saves (with /tmp backup), non-clobbering sibling for --to\n\
     \n\
     Use `skissa guide <topic>` for focused sections: overview, formats, metadata, safety, json, examples.\n"
}

fn guide_formats() -> &'static str {
    "# Formats & Conversions (`--to`)\n\
     \n\
     Supported inputs:  PNG, 16-bit PNG, APNG, GIF, JPEG, WebP, Animated WebP, SVG, Animated SVG, Android Vector Drawable (AVD / animated-vector XML).\n\
     Supported targets: same, png (auto-APNG for animated), apng, gif, webp (auto-VP8X/ANMF for animated), jpeg, svg, avd.\n\
     \n\
     Rules:\n\
       - Same-format optimization never emits a larger file unless metadata was intentionally stripped.\n\
       - Vector -> Vector (`--to avd` or `--to svg`) converts paths, strokes, fills, and groups bidirectionally.\n\
       - Animated SVG / Animated AVD -> `--to png|gif|webp` rasterizes declarative animations.\n\
       - Animated inputs cannot be converted to `--to jpeg` (JPEG is still-only).\n"
}

fn guide_metadata() -> &'static str {
    "# Privacy & Metadata (`--keep`)\n\
     \n\
     Four independent groups (comma-separated, or `all` / `none`):\n\
       color   ICC profiles, sRGB, cHRM, gAMA (kept by default)\n\
       camera  EXIF IFD0 + ExifIFD camera/lens/exposure tags\n\
       gps     GPSInfoIFD coordinates + Orientation\n\
       other   XMP, IPTC, comments, PNG text chunks, SVG editor metadata\n\
     \n\
     JPEG EXIF and PNG eXIf TIFF payloads are rebuilt from scratch so stripped tags never leak.\n"
}

fn guide_safety() -> &'static str {
    "# Safe Writes, Backups & Exit Codes\n\
     \n\
     - Same-format in-place saves verify the file's size+mtime before atomic replacement and copy\n\
       the untouched original to `$TMPDIR/skissa-backups/cli-<pid>/` (opt out with `--no-backup`).\n\
     - Cross-format `--to` writes a non-clobbering sibling file (`hero.png` -> `hero.webp`, or `hero-2.webp`\n\
       if occupied) unless `-o <file>` with `--overwrite` is explicitly passed.\n\
     - Use `--dry-run` to inspect savings without touching disk.\n\
     - Exit codes: 0 = all files succeeded, 1 = one or more files failed, 2 = invalid CLI usage.\n"
}

fn guide_json() -> &'static str {
    "# Machine-Readable Output (`--json`)\n\
     \n\
     Passing `--json` writes one JSON object to stdout:\n\
       {\n\
         \"version\": \"0.1.0\",\n\
         \"dry_run\": false,\n\
         \"ok\": 2, \"failed\": 0, \"unchanged\": 0,\n\
         \"orig_bytes\": 108412, \"out_bytes\": 74120, \"saved_bytes\": 34292,\n\
         \"files\": [{ \"input\", \"output\", \"backup\", \"orig_format\", \"out_format\",\n\
                     \"width\", \"height\", \"orig_bytes\", \"out_bytes\", \"elapsed_ms\",\n\
                     \"status\", \"error\" }]\n\
       }\n"
}

fn guide_examples() -> &'static str {
    "# Examples\n\
     \n\
     # Optimize PNGs/SVGs in-place (lossless, keeps /tmp backup)\n\
     skissa assets/hero.png assets/logo.svg\n\
     \n\
     # Squeeze UI screenshots with perceptual auto-indexing, max effort\n\
     skissa --mode ui-smart --effort max screenshots/\n\
     \n\
     # Transcode PNG or animated SVG to WebP without touching the original\n\
     skissa --to webp banner.png\n\
     \n\
     # Convert SVG icon to Android Vector Drawable XML\n\
     skissa --to avd ic_badge.svg -o res/drawable/ic_badge.xml\n\
     \n\
     # Measure savings across a folder in CI / agent workflows\n\
     skissa --dry-run --json public/images/\n"
}

/// Executes headless CLI optimization/transcoding and returns `(exit_code, stdout, stderr)`.
pub fn execute_cli(opts: &CliOptions) -> (i32, String, String) {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut missing: Vec<String> = Vec::new();

    for input in &opts.inputs {
        if !input.exists() {
            missing.push(input.display().to_string());
        } else if input.is_dir() {
            collect_supported_files(input, &mut files);
        } else {
            files.push(input.clone());
        }
    }

    if !missing.is_empty() {
        return (
            2,
            String::new(),
            format!(
                "Error: input path not found: {}\n\n\
                 Check the path and try again. Example:\n  skissa path/to/image.png\n",
                missing.join(", ")
            ),
        );
    }

    if files.is_empty() {
        return (
            2,
            String::new(),
            "Error: no supported image files found in the given directory.\n\n\
             Supported extensions: .png, .apng, .gif, .jpg, .jpeg, .webp, .svg, .xml (AVD)\n\
             Run `skissa guide formats` for details.\n"
                .to_owned(),
        );
    }

    // Validate `-o` with multiple files: must be a directory (existing or creatable)
    if files.len() > 1
        && let Some(out) = &opts.out
        && out.exists()
        && !out.is_dir()
    {
        return (
            2,
            String::new(),
            format!(
                "Error: `-o {}` is an existing file, but {} inputs were given.\n\n\
                 When processing multiple files, pass a directory to `-o`:\n  \
                   skissa -o optimized/ a.png b.png\n",
                out.display(),
                files.len()
            ),
        );
    }

    let backup_dir = std::env::temp_dir()
        .join("skissa-backups")
        .join(format!("cli-{}", std::process::id()));

    let mut reports: Vec<CliFileReport> = Vec::with_capacity(files.len());
    let mut ok_count = 0usize;
    let mut failed_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut tot_orig = 0usize;
    let mut tot_out = 0usize;

    for (idx, path) in files.iter().enumerate() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_owned();
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(err) => {
                failed_count += 1;
                reports.push(CliFileReport {
                    input: path.display().to_string(),
                    output: None,
                    backup: None,
                    orig_format: "Unknown",
                    out_format: None,
                    width: 0,
                    height: 0,
                    orig_bytes: 0,
                    out_bytes: None,
                    elapsed_ms: 0,
                    status: "failed",
                    error: Some(format!("could not read file: {err}")),
                });
                continue;
            }
        };

        let (orig_fmt, width, height) = inspect_header(&bytes);
        if orig_fmt == ImageFormat::Unknown {
            failed_count += 1;
            reports.push(CliFileReport {
                input: path.display().to_string(),
                output: None,
                backup: None,
                orig_format: "Unknown",
                out_format: None,
                width: 0,
                height: 0,
                orig_bytes: bytes.len(),
                out_bytes: None,
                elapsed_ms: 0,
                status: "failed",
                error: Some(
                    "unsupported file format (expected PNG, APNG, GIF, JPEG, WebP, SVG, or Android Vector XML)"
                        .to_owned(),
                ),
            });
            continue;
        }

        if orig_fmt.is_animated() && opts.config.out_fmt == OutputFormat::Jpeg {
            failed_count += 1;
            reports.push(CliFileReport {
                input: path.display().to_string(),
                output: None,
                backup: None,
                orig_format: orig_fmt.label(),
                out_format: None,
                width,
                height,
                orig_bytes: bytes.len(),
                out_bytes: None,
                elapsed_ms: 0,
                status: "failed",
                error: Some(
                    "JPEG does not support animation; use `--to webp`, `--to apng`, or `--to gif`"
                        .to_owned(),
                ),
            });
            continue;
        }

        let stamp = capture_source_stamp(path);
        match optimize_bytes(&bytes, opts.config) {
            Ok(res) => {
                let same_fmt = res.out_format == orig_fmt && opts.config.out_fmt == OutputFormat::Same;
                let meta_modified = opts.config.meta != MetadataFlags::KEEP_ALL;
                let unchanged = same_fmt && res.bytes.len() == bytes.len() && !meta_modified;

                if opts.dry_run {
                    ok_count += 1;
                    if unchanged {
                        unchanged_count += 1;
                    }
                    tot_orig += bytes.len();
                    tot_out += res.bytes.len();
                    reports.push(CliFileReport {
                        input: path.display().to_string(),
                        output: None,
                        backup: None,
                        orig_format: orig_fmt.label(),
                        out_format: Some(res.out_format.label()),
                        width,
                        height,
                        orig_bytes: bytes.len(),
                        out_bytes: Some(res.bytes.len()),
                        elapsed_ms: res.elapsed_ms,
                        status: if unchanged { "unchanged" } else { "dry-run" },
                        error: None,
                    });
                    continue;
                }

                let write_res: Result<(Option<PathBuf>, Option<PathBuf>, &'static str), String> =
                    (|| {
                        if let Some(out_target) = &opts.out {
                            let dest = if files.len() > 1 || out_target.is_dir() {
                                std::fs::create_dir_all(out_target)
                                    .map_err(|e| format!("could not create output directory: {e}"))?;
                                let fname =
                                    sanitize_filename(&output_filename(&name, res.out_format));
                                out_target.join(fname)
                            } else {
                                if let Some(parent) = out_target.parent()
                                    && !parent.as_os_str().is_empty()
                                {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                out_target.clone()
                            };
                            if opts.overwrite {
                                write_replace_atomic(&dest, &res.bytes)?;
                            } else {
                                write_new_file_atomic(&dest, &res.bytes).map_err(|e| {
                                    format!(
                                        "{e} (pass `--overwrite` to replace `{}`)",
                                        dest.display()
                                    )
                                })?;
                            }
                            Ok((Some(dest), None, if unchanged { "unchanged" } else { "ok" }))
                        } else if same_fmt {
                            if unchanged {
                                return Ok((Some(path.clone()), None, "unchanged"));
                            }
                            if let Some(ref st) = stamp
                                && !stamp_matches(path, st)
                            {
                                return Err(
                                    "source file changed on disk while optimizing; skipped in-place write"
                                        .to_owned(),
                                );
                            }
                            let backup_written = if opts.backup {
                                std::fs::create_dir_all(&backup_dir)
                                    .map_err(|e| format!("could not create backup dir: {e}"))?;
                                let bname = format!("{}_{}", idx + 1, sanitize_filename(&name));
                                let bpath = unique_sibling(&backup_dir, &bname);
                                write_new_file_atomic(&bpath, &bytes)
                                    .map_err(|e| format!("could not write backup: {e}"))?;
                                Some(bpath)
                            } else {
                                None
                            };
                            write_replace_atomic(path, &res.bytes)?;
                            Ok((Some(path.clone()), backup_written, "ok"))
                        } else {
                            let parent = path.parent().unwrap_or_else(|| Path::new("."));
                            let desired =
                                sanitize_filename(&output_filename(&name, res.out_format));
                            let dest = if opts.overwrite {
                                parent.join(desired)
                            } else {
                                unique_sibling(parent, &desired)
                            };
                            if opts.overwrite {
                                write_replace_atomic(&dest, &res.bytes)?;
                            } else {
                                write_new_file_atomic(&dest, &res.bytes)?;
                            }
                            Ok((Some(dest), None, "ok"))
                        }
                    })();

                match write_res {
                    Ok((out_path, backup_path, status)) => {
                        ok_count += 1;
                        if status == "unchanged" {
                            unchanged_count += 1;
                        }
                        tot_orig += bytes.len();
                        tot_out += res.bytes.len();
                        reports.push(CliFileReport {
                            input: path.display().to_string(),
                            output: out_path.map(|p| p.display().to_string()),
                            backup: backup_path.map(|p| p.display().to_string()),
                            orig_format: orig_fmt.label(),
                            out_format: Some(res.out_format.label()),
                            width,
                            height,
                            orig_bytes: bytes.len(),
                            out_bytes: Some(res.bytes.len()),
                            elapsed_ms: res.elapsed_ms,
                            status,
                            error: None,
                        });
                    }
                    Err(err) => {
                        failed_count += 1;
                        reports.push(CliFileReport {
                            input: path.display().to_string(),
                            output: None,
                            backup: None,
                            orig_format: orig_fmt.label(),
                            out_format: Some(res.out_format.label()),
                            width,
                            height,
                            orig_bytes: bytes.len(),
                            out_bytes: Some(res.bytes.len()),
                            elapsed_ms: res.elapsed_ms,
                            status: "failed",
                            error: Some(err),
                        });
                    }
                }
            }
            Err(err) => {
                failed_count += 1;
                reports.push(CliFileReport {
                    input: path.display().to_string(),
                    output: None,
                    backup: None,
                    orig_format: orig_fmt.label(),
                    out_format: None,
                    width,
                    height,
                    orig_bytes: bytes.len(),
                    out_bytes: None,
                    elapsed_ms: 0,
                    status: "failed",
                    error: Some(err),
                });
            }
        }
    }

    let exit_code = if failed_count > 0 { 1 } else { 0 };
    if opts.json {
        let json_out = render_json_report(
            opts.dry_run,
            ok_count,
            failed_count,
            unchanged_count,
            tot_orig,
            tot_out,
            &reports,
        );
        return (exit_code, json_out, String::new());
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    for r in &reports {
        if let Some(err) = &r.error {
            stderr.push_str(&format!("FAIL  {} — {err}\n", r.input));
        } else {
            let ob = r.out_bytes.unwrap_or(r.orig_bytes);
            let delta = ob as i64 - r.orig_bytes as i64;
            let pct = if r.orig_bytes > 0 {
                (delta as f64 / r.orig_bytes as f64) * 100.0
            } else {
                0.0
            };
            let arrow_out = r
                .output
                .as_deref()
                .filter(|o| *o != r.input)
                .map(|o| format!(" -> {o}"))
                .unwrap_or_default();
            let backup_note = r
                .backup
                .as_deref()
                .map(|b| format!(" [backup: {b}]"))
                .unwrap_or_default();
            stdout.push_str(&format!(
                "{:<9} {:>9} -> {:<9} ({:+6.1}%)  {}{}{}\n",
                r.status.to_uppercase(),
                format_bytes(r.orig_bytes),
                format_bytes(ob),
                pct,
                r.input,
                arrow_out,
                backup_note
            ));
        }
    }

    let saved = tot_orig as i64 - tot_out as i64;
    let pct = if tot_orig > 0 {
        (saved as f64 / tot_orig as f64) * 100.0
    } else {
        0.0
    };
    stdout.push_str(&format!(
        "Summary: {ok_count} ok, {failed_count} failed, {unchanged_count} unchanged | {} -> {} ({:+.1}%)\n",
        format_bytes(tot_orig),
        format_bytes(tot_out),
        -pct
    ));

    (exit_code, stdout, stderr)
}

fn collect_supported_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                collect_supported_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "apng" | "gif" | "jpg" | "jpeg" | "webp" | "svg" | "xml"
                )
            }) {
                out.push(p);
            }
        }
    }
}

fn unique_sibling(dir: &Path, filename: &str) -> PathBuf {
    let first = dir.join(filename);
    if std::fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("output");
    let ext = p.extension().and_then(|e| e.to_str());
    for n in 2..=9999u32 {
        let name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}-{n}.{e}"),
            _ => format!("{stem}-{n}"),
        };
        let cand = dir.join(name);
        if std::fs::symlink_metadata(&cand).is_err() {
            return cand;
        }
    }
    dir.join(format!("{stem}-copy"))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_opt_str(v: Option<&str>) -> String {
    v.map(json_escape).unwrap_or_else(|| "null".to_owned())
}

fn render_json_report(
    dry_run: bool,
    ok: usize,
    failed: usize,
    unchanged: usize,
    orig_bytes: usize,
    out_bytes: usize,
    files: &[CliFileReport],
) -> String {
    let saved_bytes = orig_bytes as i64 - out_bytes as i64;
    let mut s = format!(
        "{{\n  \"version\": {},\n  \"dry_run\": {dry_run},\n  \"ok\": {ok},\n  \"failed\": {failed},\n  \"unchanged\": {unchanged},\n  \"orig_bytes\": {orig_bytes},\n  \"out_bytes\": {out_bytes},\n  \"saved_bytes\": {saved_bytes},\n  \"files\": [\n",
        json_escape(app_version())
    );
    for (i, r) in files.iter().enumerate() {
        let out_b = r
            .out_bytes
            .map(|n| n.to_string())
            .unwrap_or_else(|| "null".to_owned());
        let comma = if i + 1 < files.len() { "," } else { "" };
        s.push_str(&format!(
            "    {{\"input\": {}, \"output\": {}, \"backup\": {}, \"orig_format\": {}, \"out_format\": {}, \"width\": {}, \"height\": {}, \"orig_bytes\": {}, \"out_bytes\": {out_b}, \"elapsed_ms\": {}, \"status\": {}, \"error\": {}}}{comma}\n",
            json_escape(&r.input),
            json_opt_str(r.output.as_deref()),
            json_opt_str(r.backup.as_deref()),
            json_escape(r.orig_format),
            json_opt_str(r.out_format),
            r.width,
            r.height,
            r.orig_bytes,
            r.elapsed_ms,
            json_escape(r.status),
            json_opt_str(r.error.as_deref()),
        ));
    }
    s.push_str("  ]\n}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn no_args_or_macos_psn_launches_gui() {
        assert_eq!(parse_args(&[]).unwrap(), CliAction::LaunchGui(vec![]));
        assert_eq!(
            parse_args(&s(&["-psn_0_12345"])).unwrap(),
            CliAction::LaunchGui(vec![])
        );
    }

    #[test]
    fn version_help_and_guide_topics_work() {
        let CliAction::PrintAndExit(ver) = parse_args(&s(&["--version"])).unwrap() else {
            panic!("expected PrintAndExit");
        };
        assert_eq!(ver.trim(), app_version());

        let CliAction::PrintAndExit(help) = parse_args(&s(&["--help"])).unwrap() else {
            panic!("expected PrintAndExit");
        };
        assert!(help.contains("skissa guide"));

        let CliAction::PrintAndExit(guide) = parse_args(&s(&["guide", "formats"])).unwrap() else {
            panic!("expected PrintAndExit");
        };
        assert!(guide.contains("Android Vector Drawable"));

        let CliAction::PrintAndExit(guide_flag) = parse_args(&s(&["--guide"])).unwrap() else {
            panic!("expected PrintAndExit");
        };
        assert!(guide_flag.contains("Machine-Readable Output"));
    }

    #[test]
    fn illustrative_errors_suggest_closest_flag_and_show_examples() {
        let err = parse_args(&s(&["--mod", "lossy", "a.png"])).unwrap_err();
        assert!(err.contains("Did you mean `--mode`?"), "got: {err}");

        let err2 = parse_args(&s(&["--mode", "turbo", "a.png"])).unwrap_err();
        assert!(err2.contains("lossless") && err2.contains("Example:"), "got: {err2}");

        let err3 = parse_args(&s(&["--keep", "bogus", "a.png"])).unwrap_err();
        assert!(err3.contains("color, camera, gps, other"), "got: {err3}");

        let err4 = parse_args(&s(&["guide", "formts"])).unwrap_err();
        assert!(err4.contains("Did you mean `skissa guide formats`?"), "got: {err4}");
    }

    #[test]
    fn cli_runs_dry_run_json_inplace_backup_and_transcode() {
        let tmp = std::env::temp_dir().join(format!("skissa-cli-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../web/public/samples/ui-menus-dark.png");
        let orig = std::fs::read(&sample).unwrap();
        let target = tmp.join("ui.png");
        std::fs::write(&target, &orig).unwrap();

        // 1. Dry-run JSON leaves file untouched
        let CliAction::Run(opts) = parse_args(&s(&[
            "--dry-run",
            "--json",
            "--effort",
            "fast",
            target.to_str().unwrap(),
        ]))
        .unwrap() else {
            panic!("expected Run");
        };
        let (code, out, err) = execute_cli(&opts);
        assert_eq!(code, 0, "stderr: {err}");
        assert!(out.contains("\"dry_run\": true") && out.contains("\"ok\": 1"));
        assert_eq!(std::fs::read(&target).unwrap(), orig);

        // 2. In-place optimization shrinks file and creates /tmp backup
        let CliAction::Run(opts2) =
            parse_args(&s(&["--effort", "fast", target.to_str().unwrap()])).unwrap()
        else {
            panic!("expected Run");
        };
        let (code2, out2, _) = execute_cli(&opts2);
        assert_eq!(code2, 0);
        assert!(out2.contains("[backup:"));
        assert!(std::fs::read(&target).unwrap().len() < orig.len());

        // 3. Transcode to WebP writes sibling without overwriting original
        let CliAction::Run(opts3) = parse_args(&s(&[
            "--to",
            "webp",
            "--effort",
            "fast",
            target.to_str().unwrap(),
        ]))
        .unwrap() else {
            panic!("expected Run");
        };
        let (code3, _, _) = execute_cli(&opts3);
        assert_eq!(code3, 0);
        assert!(tmp.join("ui.webp").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
