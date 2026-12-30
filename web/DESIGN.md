# Skissa Web — Design System (`DESIGN.md`)

## Mode & Surface Direction
- **Mode:** Operate (daily-use precision compression bench; interface recedes behind the image and byte ledger).
- **Color strategy:** Restrained studio workbench — warm-stone daylight surface (`#f4f3ef` ground, `#ffffff` elevated bench, `#161614` ink, deep press-emerald `#0f6d4a` reserved strictly for primary actions and verified byte savings, `#b5451b` for errors/size growth), with automatic darkroom inversion (`#111214` / `#181a1d` / `#2db87d`).
- **Elevation:** Single declaration via 1px hairline borders (`--border`), reserving soft shadow (`--shadow-md`) exclusively for floating overlays (loupe frame, working pill, drag overlay, toast).

## Typography
- **UI:** System humanist sans (`-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, system-ui, sans-serif`), fixed rem/px scale (`12px` metadata, `13–14px` UI, `20px` empty-state heading, tracking floor `-0.025em`).
- **Measurements:** `ui-monospace` with `font-variant-numeric: tabular-nums` exclusively for byte sizes, dimensions, percentages, and timings. Minimum functional text size: `11px`.

## Motion & Touch Grammar (Emil Kowalski / Mobile-Native)
- **Curves:** `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)` for press/enter/exit; `--ease-in-out: cubic-bezier(0.77, 0, 0.175, 1)` for on-screen segmented indicator movement.
- **Segmented Controls:** Synced `clip-path` active-copy overlay (`220ms var(--ease-in-out)`) so background and text color transition as one surface.
- **Split-Wipe Loupe:** Direct `clip-path: inset(0 0 0 X%)` tracked 1:1 via Pointer Capture (`setPointerCapture`) with multi-touch guard, zero drag transition, and keyboard `←`/`→` support.
- **Mobile-Native Layer:** `100dvh` app shell, `viewport-fit=cover` + `env(safe-area-inset-*)`, `overscroll-behavior: none`, `-webkit-tap-highlight-color: transparent` paired with `scale(0.97)` `:active` press states, hover effects strictly gated under `@media (hover: hover) and (pointer: fine)`, and `prefers-reduced-motion: reduce` fallbacks.
