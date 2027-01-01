# Skissa Desktop (`skissa-ruwel`)

Native desktop app for [Skissa](https://skissa.sebastiano.dev), built with [Ruwel](https://github.com/rock3r/ruwel) (Int UI on Rune) and linking the multi-core Pure-Blood compression engine (`../engine`) directly in-process as `libskissa_png.a`.

## Features

- **Auto-first, zero-clutter UI:** Drop PNG, APNG, GIF, JPEG, WebP, SVG, or Android Vector Drawable (AVD) files onto the window; sensible pixel-identical **Lossless + Balanced + Keep Color** defaults run immediately across all CPU cores.
- **Rich queue table:** Status icons & live progress spinners, format pills, before → after sizes, WCAG AA savings/status badges, keyboard navigation (`↑`/`↓`/`Enter`), and native scrolling.
- **Save in-place + `/tmp` backups:** Automatically replaces disk files atomically while keeping untouched backups in `/tmp/skissa-backups/session-<pid>/` (opt-out in Settings → General) with one-click **Restore Original**.
- **Right-click transcoding from originals:** Right-click any row to transcode directly from the untouched original bytes (PNG/APNG, WebP/Animated WebP, JPEG, GIF, SVG, AVD) into a non-clobbering sibling file.
- **On-demand Preview Inspector & Settings:** Toggle the side-by-side preview inspector (with live animated APNG/GIF/WebP/SVG/AVD playback) or open the 3-tab Settings dialog (`General` · `Quality` · `Optimization`) from the icon-only bottom bar.

## Building

Requires a sibling checkout of `rock3r/ruwel` (`../../ruwel` relative to `desktop/`, initialized with `./setup.sh`) and the `blood` compiler on `PATH` or `~/.blood/bin/blood`.

```bash
cd desktop
cargo run --release
```

## Testing

```bash
cd desktop
cargo test
cargo clippy --no-deps --all-targets -- -D warnings
```
