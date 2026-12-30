# Skissa · The squeeze press

Skissa is a local image compressor for people shipping UI, stills and animations. The first screen is an operable Italian toy press, not a landing page. Feed it an image and the same space becomes a proofing canvas. The press can be loud; the pixels being inspected must stay true.

## Print vocabulary

- **Daylight:** lavender stock `#e8dfff`, cream controls `#fffcf2`, plum ink `#211637` and a purple press bed `#623aed`. **After hours:** aubergine stock `#211737`, violet controls `#352555`, light ink `#fff9eb`, press bed `#5330dc`. Start from the system theme, remember an explicit choice and match the browser chrome.
- **Working inks:** lime `#ccff59` for primary actions and the wipe handle, melon `#ff9ec7` for mode, mango `#ffdc46` for effort, mint `#72edcc` for output. Reuse those three plates in the sample strip. Pair savings with a signed percentage and a meter; growth gets a plus sign and melon, never a success color.
- **Lettering:** self-hosted Lilita One 400 for the tilted wordmark, drop invitation and section headings. Figtree variable 500–900 for controls, names, copy and tabular measurements. Latin and Latin Extended WOFF2 files and OFL licenses live in `public/fonts/`. Prefer 14–17px controls and copy; reserve smaller text for compact measurements.
- **Marks:** `public/mark.svg` is the miniature press and favicon. The full press in `public/index.html` uses a geometric yellow face, pink jaws, registration stripes, halftones and four-point glints. Keep the 2–3px keyline, 16px outer corners and rounded SVG strokes. Photographic substitutes, emoji, badges pretending to be status and ornamental gradients do not belong.

## Operation

The desktop spread pairs the bed with a 350–392px settings column. At 820px and below, the empty stage leads into three real sample prints, then settings. With images loaded, the queue follows the comparison before settings on mobile. Keep safe-area padding, a 100dvh minimum height, native zoom, 44px touch targets and visible keyboard focus.

The file picker, full-window drop (including folders), clipboard and bundled sample buttons feed the same worker pool. All settings apply immediately to the batch from its originals; reset restores UI Smart, Fast, Same and preserved profiles. Retire obsolete work rather than displaying stale outputs. Show real elapsed time while running, never a simulated progress percentage. Keep result downloads independent of animation; only completed files belong in a ZIP.

## Motion and comparison

- The press is the single expressive moment. Eyes track a fine pointer, the top jaw closes and the face widens during compression. Release with the actual byte change. A brief ink burst belongs only to a positive saving.
- `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)` drives 140ms press feedback (`scale(.97)`), 240ms jaws and 260ms savings meters. `--ease-in-out: cubic-bezier(0.77, 0, 0.175, 1)` moves the profile switch. Hover requires both hover capability and a fine pointer. Reduced motion keeps the labels, color states and direct manipulation without animated movement.
- Clip both layers at the same coordinate so transparency never leaks between versions. Capture one pointer, track without easing and cancel safely. Drag anywhere in Fit; at 100% and 200%, drag the image to pan and the handle to wipe. Checker, white, dark and vivid pink are inspection surfaces, independent of the app theme.
- Left/right nudge by 2 percentage points, Shift by 10, Home/End reach the edges on the focused slider. Hold Space or the eye button for the original; release restores the exact split. Preserve native keyboard interaction on form controls.
