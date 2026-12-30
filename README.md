# Skissa

**Squish Kilobytes In Stills, Sprites & Animations.** *(Veneto for "squeeze".)*

Skissa is an experimental, cross-platform **PNG, 16-bit PNG, APNG, and Animated GIF** optimizer written in [Blood](https://github.com/anomalyco/blood), compiling cleanly to both a multi-core native CLI and a **zero-import 267 KB gzipped WebAssembly** browser workbench.

---

## Highlights

- **Lossless PNG & 16-bit PNG (`engine/`):**
  - Full color-type & bit-depth reductions (`1/2/4/8bpp` indexed & grayscale, `RGB + 6-byte tRNS`, `Gray + 2-byte tRNS`, true `16-bit` preservation, dirty-alpha zeroing & neighbor fill).
  - **Spatial Adjacency Palette Sorting** (2D pixel-co-occurrence TSP + 2-opt) so PNG row filters see tiny deltas on indexed images.
  - **11 scanline filter strategies** (`None..Paeth`, `MinSum`, `Entropy`, `Bigrams`, `BigEnt`, `LzCost`, and `BruteDeflate`).
  - Pure-Blood **Zopfli-inspired optimal-parsing DEFLATE** (`engine/deflate_opt.blood`): exact Package-Merge length-limited Huffman, period-1 & period-3 RGB run-length hash chains, PNG-stride-aware LZ77 probes, dynamic multi-block splitting, and `OptimizeHuffmanForRle`.
  - **Same-format never-grow rule:** compares against metadata-stripped original `IDAT` and never writes an output larger than the input.
- **Perceptually-Gated UI Auto-Index (`--auto-index`):**
  - Detects flat UI fills and pins dominant brand/background colors verbatim.
  - 4D Oklab + Alpha weighted variance-splitting + K-Means across `[256, 128, 64, 32, 16]` colors with selective, zero-flat-speckle dithering.
  - Gated on **global Oklab RMSE + worst 8×8 local-patch ΔE + p99.9 ΔE** (alpha composited over both light and dark backgrounds), automatically falling back to lossless on continuous-tone photos and smooth gradients.
- **Animated PNG (APNG) Inter-Frame Optimization (`engine/apng.blood`):**
  - Exact rational frame deduplication, minimal dirty bounding boxes, 1-step lookahead `dispose_op` (`NONE` / `BACKGROUND` / `PREVIOUS`), filter-aware wildcard masking under `BLEND_OP_OVER`, global `RGB + tRNS` (3bpp delta masking), Cross-Frame Spatial Palette TSP, and zero-boil auto-indexing.
- **Multi-Pass Animated GIF & GIF ↔ APNG (`engine/gif.blood`):**
  - Frame deduplication, lookahead disposal with 1-bit alpha safety, Global + delta-scoped power-of-2 Local Color Tables, **Wildcard-Pixel ("don't-care") LZW** with deferred `CLEAR`, and lossless `GIF → APNG` / zero-boil `APNG → GIF` cross-conversion.
- **Multi-Core Native + Zero-Import WASM:**
  - Uses Blood's `std.tasks.PoolTasks` (scales automatically to available CPU cores natively; runs inline on `wasm32`).
  - Ships a self-contained browser workbench in `web/` running `skissa_png.wasm` inside a parallel Web Worker pool with a 1:1 split-wipe comparison loupe, drag-and-drop folders, clipboard paste, and zero-dependency ZIP batch download.

---

## Repository Layout

```text
engine/   Pure-Blood optimizer core, CLI (main.blood), and WASM ABI (wasm_api.blood)
web/      Static browser workbench (HTML/CSS/JS + Web Workers + wrangler.jsonc)
```

---

## Benchmarks (Summary)

Measured on Linux x86-64 with `--strip --verify` (every lossless output verified pixel-exact + standard `zlib`/`ffmpeg` decode):

- **289 canonical PNGs** *(all 24 Kodak photos, all 162 official PngSuite, 31 UI screenshots, 28 `oxipng` spec incl. 16-bit, 23 icons/alpha, 21 sprites/illustrations; 22.4 MB)*:
  - Lossless total: **`20,034,981 B`** vs `oxipng -o max` **`20,104,678 B` (−0.35%, beating `oxipng` on 195/289 files)** and within **+0.33%** of `oxipng -o max -Z` (Zopfli).
  - UI Auto-Index beat `pngquant 70-95` on **38/49** accepted images while keeping continuous-tone photos lossless.
- **58 unseen Wikimedia Commons messy/glossy PNGs** *(Windows Vista/7 Aero, Compiz glass, KDE 5/6, Android 1080p, GIMP, LibreOffice, Blender 3D, Stable Diffusion UI, maps; 32.5 MB)*:
  - Lossless within **+0.57%** of `oxipng -o max` (27/58 wins, **0** files larger than input).
- **13 APNGs** *(W3C WPT conformance tests + real UI/sprite animations)*: **−29.2%** smaller lossless than `oxipng -o max -Z --strip safe`.
- **14 real-world Animated GIFs**: **−20.3%** lossless GIF savings; **−39.2%** lossless `GIF → APNG`.

---

## Usage

### Build & test the Blood engine (native + WASM)

Requires [Blood](https://blood-lang.org) (`0.0.28+`) and `clang` + `wasm-ld` (`lld`).

```sh
./build-wasm.sh
```

Run the CLI:

```sh
# Lossless PNG / APNG / GIF optimization (with roundtrip verification)
./engine/skissa_png input.png output.png --max --verify

# UI-safe perceptually-gated auto-index
./engine/skissa_png screenshot.png output.png --auto-index --max

# Lossless GIF -> APNG (or APNG -> GIF) selected by output extension
./engine/skissa_png anim.gif anim.apng --max
./engine/skissa_png anim.apng anim.gif --max
```

### Run or deploy the Web Workbench

`web/public/` is pure static files with `skissa_png.wasm` prebuilt:

```sh
# Local preview
python3 -m http.server 8000 -d web/public

# Deploy to Cloudflare Workers Static Assets
cd web && npx wrangler@latest deploy
```

---

## License

Apache License 2.0 — see [LICENSE](LICENSE).
