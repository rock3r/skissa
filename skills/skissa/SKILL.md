---
name: skissa
description: Optimize or transcode PNG, APNG, GIF, JPEG, WebP, SVG, and Android Vector Drawable (AVD) assets with the local `skissa` CLI. Use when shrinking repository images, scrubbing EXIF/GPS metadata, converting SVG ↔ AVD, or rasterizing animated vectors.
license: Apache-2.0
compatibility: Requires `skissa` on PATH (or `Skissa.app/Contents/MacOS/skissa` on macOS).
metadata:
  version: "0.1.0"
  author: "Sebastiano Poggi"
---

# Skissa

`skissa` runs Skissa's local multi-core optimizer and transcoder from the terminal. Its built-in `skissa guide` owns
the full format matrix, flags, and JSON schema — query it on demand instead of guessing flags.

## Locating the binary

Use `skissa` if on `PATH`. On macOS without a symlink, invoke `/Applications/Skissa.app/Contents/MacOS/skissa`. Never
invoke `skissa` with zero arguments from a headless agent (no arguments launches the desktop GUI).

## Cheat sheet

```sh
# Lossless in-place optimization (balanced effort, keeps ICC color profile, backs up originals in $TMPDIR)
skissa <file|dir>... [--mode lossless|ui-smart|lossy] [--effort fast|balanced|max] [--no-backup]

# Measure savings without touching disk (parseable JSON for reports and CI)
skissa --dry-run --json <file|dir>...

# Transcode from source into a non-clobbering sibling file (or explicit destination)
skissa --to <same|png|apng|gif|webp|jpeg|svg|avd> <file|dir>... [-o <file|dir>] [--overwrite]

# Control privacy metadata preservation (default: color)
skissa --keep <color,camera,gps,other|all|none> <file|dir>...

# On-demand built-in CLI guide
skissa guide [overview|formats|metadata|safety|json|examples|all]
```

## Rules and gotchas

- **Default to `lossless`.** Only pass `--mode ui-smart` for flat UI screenshots/icons (it can band subtle gradients)
  and `--mode lossy` when the user accepts visual loss.
- **Always transcode from the original file**, never from an already lossy/indexed copy. If an in-place run ran first,
  read the untouched backup path reported in `[backup: ...]` or the JSON `backup` field.
- **Non-clobbering writes:** `-o <path>` refuses to overwrite an existing file unless `--overwrite` is passed; `--to`
  without `-o` writes a unique sibling (`hero.webp`, `hero-2.webp`).
- **Animated inputs cannot target JPEG:** `--to jpeg` fails on APNG, GIF, Animated WebP, Animated SVG, and Animated
  AVD; use `--to webp`, `--to apng`, or `--to gif`.
- **Exit codes:** `0` all succeeded, `1` one or more files failed (check `files[].error` in `--json`), `2` invalid CLI
  usage or missing path.

## Hard shapes

```sh
# Comma-separated metadata groups (spaces inside the value break parsing)
skissa --keep color,camera photo.jpg

# Batch export to a separate directory without modifying originals
skissa -o dist/images/ --mode ui-smart assets/

# Convert SVG icon to Android Vector Drawable at an exact path (replacing existing file)
skissa --to avd ic_badge.svg -o app/src/main/res/drawable/ic_badge.xml --overwrite
```

## Index (`skissa guide <topic>`)

- `overview` — defaults and core workflow
- `formats` — supported input/output formats and vector/animation conversion rules
- `metadata` — `color`, `camera`, `gps`, `other` filtering semantics
- `safety` — atomic writes, `$TMPDIR/skissa-backups/`, staleness checks, exit codes
- `json` — exact `--json` response schema
- `examples` — copy-paste recipes
