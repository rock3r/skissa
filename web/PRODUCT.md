# Skissa

**Squish Kilobytes In Stills, Sprites & Animations.**

Skissa is a browser-native, zero-upload image compression workbench powered by a 267 KB gzipped WebAssembly engine compiled from Blood (`skissa_png.wasm`).

## Audience & Task
- Developers, designers, and technical writers optimizing PNG screenshots, icons, animated APNGs, and animated GIFs before shipping to the web, docs, or GitHub PRs.
- Primary task: drop (or paste) one or many PNG/APNG/GIF files, inspect exact visual fidelity and byte savings live, adjust compression mode or target format, and download optimized files individually or as a ZIP.

## Core Guarantees
- **100% local in-browser:** files never leave the user's device; compression runs in a parallel Web Worker pool.
- **Same-format never-grow rule:** optimizing PNG→PNG, APNG→APNG, or GIF→GIF never writes a larger file than the input.
- **Perceptually-gated UI Auto-Index:** pins dominant flat UI colors verbatim and checks global Oklab RMSE + worst 8×8 local-patch error before converting 24/32bpp PNGs to indexed palettes.
- **Inter-frame APNG & GIF magic:** frame dedup, dirty bounding boxes, lookahead disposal, wildcard-pixel LZW, delta-scoped power-of-2 palettes, and lossless GIF ↔ APNG conversion.
