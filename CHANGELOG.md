# Changelog

All notable changes to Skissa are documented here.

## 0.1.0

- **Native Desktop App (`desktop/`):** Built with Ruwel (Int UI on Rune), linking the Pure-Blood compression engine directly in-process.
  - Auto-first drop canvas with centered, gently animated drop glyph and zero top-toolbar clutter.
  - Rich 5-column queue table with status icons, live progress spinners, format pills, before → after sizes, and WCAG AA savings pills.
  - Safe in-place saving by default with opt-out `/tmp` original backups and one-click **Restore Original**.
  - Right-click **Transcode from Original** context menu (PNG/APNG, WebP/Animated WebP, JPEG, GIF, SVG, Android Vector Drawable).
  - 3-tab **Skissa Settings** modal (`General`, `Quality`, `Optimization`) and toggleable side-by-side **Preview Inspector** with live animated playback.
  - Apple Icon Composer (`AppIcon.icon`) macOS icon with Liquid Glass layers.
- **Unified CLI & On-Demand Agent Guide:** Same `skissa` binary supports headless CLI optimization, transcoding (`--to`), `--dry-run`, `--json`, `/tmp` backups, closest-match error suggestions, and `skissa guide [topic]`.
- **Portable Agent Plugin & Skill:** Ships `.claude-plugin/`, `.codex-plugin/`, `.agents/plugins/`, and `skills/skissa/SKILL.md`.
- **Pure-Blood Core (`engine/`) & Web Workbench (`web/`):** Multi-core PNG, 16-bit PNG, APNG, Animated GIF, JPEG, WebP, Animated WebP (`VP8X/ANIM/ANMF`), SVG, and Android Vector Drawable (AVD) optimization and conversion, with 4-bit independent metadata filtering (`Color`, `Camera`, `GPS`, `Other`).
