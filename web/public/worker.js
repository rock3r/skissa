// Skissa WebAssembly Worker — runs Blood-compiled skissa_png.wasm (+ lazy-loaded rune-svg
// skissa_svg.wasm for static & declarative animated SVG / Android <animated-vector> rasterization)
// off the main UI thread.
let wasmExports = null;
let wasmInitPromise = null;
let svgWasmExports = null;
let svgWasmPromise = null;

async function ensureWasm(wasmUrl) {
  if (wasmExports) return wasmExports;
  if (!wasmInitPromise) {
    wasmInitPromise = (async () => {
      const resp = await fetch(wasmUrl);
      if (!resp.ok) throw new Error(`Failed to load WASM (${resp.status})`);
      const bytes = await resp.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(bytes, {});
      const ex = instance.exports;
      if (typeof ex.__wasm_call_ctors === 'function') {
        ex.__wasm_call_ctors();
      }
      wasmExports = ex;
      return ex;
    })();
  }
  return wasmInitPromise;
}

async function ensureSvgWasm(svgWasmUrl) {
  if (svgWasmExports) return svgWasmExports;
  if (!svgWasmPromise) {
    svgWasmPromise = (async () => {
      const resp = await fetch(svgWasmUrl);
      if (!resp.ok) throw new Error(`Failed to load SVG WASM (${resp.status})`);
      const bytes = await resp.arrayBuffer();
      const noop = new Proxy({}, { get: () => () => 0 });
      const { instance } = await WebAssembly.instantiate(bytes, {
        __wbindgen_externref_xform__: noop,
        __wbindgen_placeholder__: noop,
      });
      svgWasmExports = instance.exports;
      return svgWasmExports;
    })();
  }
  return svgWasmPromise;
}

function runSkissa(ex, input, outFmt, autoIndex, effort, keepMeta) {
  const inLen = input.length;
  let outCap = Math.max(inLen * 2 + 65536, 262144);
  let written = -2;
  let outCopy = null;

  for (let attempt = 0; attempt < 3; attempt++) {
    const inPtr = ex.blood_alloc(inLen, 8) >>> 0;
    const outPtr = ex.blood_alloc(outCap, 8) >>> 0;
    try {
      new Uint8Array(ex.memory.buffer, inPtr, inLen).set(input);
      written = Number(
        ex.skissa_optimize(inPtr, inLen, outFmt, autoIndex, effort, keepMeta, outPtr, outCap)
      );
      if (written >= 0) {
        outCopy = new Uint8Array(written);
        outCopy.set(new Uint8Array(ex.memory.buffer, outPtr, written));
      }
    } finally {
      ex.blood_free(inPtr, inLen, 8);
      ex.blood_free(outPtr, outCap, 8);
    }
    if (written !== -2) break;
    outCap *= 3;
  }
  return { written, outCopy };
}

function rasterizeSvgWithRune(sx, svgOrAnimAvd, maxSide, fps) {
  const inLen = svgOrAnimAvd.length;
  let outCap = 12 * 1024 * 1024;
  for (let attempt = 0; attempt < 2; attempt++) {
    const inPtr = sx.svg_alloc(inLen) >>> 0;
    const outPtr = sx.svg_alloc(outCap) >>> 0;
    try {
      new Uint8Array(sx.memory.buffer, inPtr, inLen).set(svgOrAnimAvd);
      const written = sx.svg_rasterize_to_apng(inPtr, inLen, maxSide, fps, outPtr, outCap);
      if (written >= 0) {
        return new Uint8Array(sx.memory.buffer, outPtr, written).slice();
      }
      if (written !== -2) return null;
    } finally {
      sx.svg_free(inPtr, inLen);
      sx.svg_free(outPtr, outCap);
    }
    outCap *= 2;
  }
  return null;
}

function convertAnimAvdToSvgWithRune(sx, avdBytes) {
  const inLen = avdBytes.length;
  const outCap = Math.max(inLen * 4 + 4096, 65536);
  const inPtr = sx.svg_alloc(inLen) >>> 0;
  const outPtr = sx.svg_alloc(outCap) >>> 0;
  try {
    new Uint8Array(sx.memory.buffer, inPtr, inLen).set(avdBytes);
    const written = sx.avd_anim_to_svg(inPtr, inLen, outPtr, outCap);
    if (written > 0) return new Uint8Array(sx.memory.buffer, outPtr, written).slice();
    return null;
  } finally {
    sx.svg_free(inPtr, inLen);
    sx.svg_free(outPtr, outCap);
  }
}

function headLower(bytes) {
  return new TextDecoder('utf-8', { fatal: false }).decode(bytes.subarray(0, 2048)).toLowerCase();
}
function looksLikeSvg(bytes) { return headLower(bytes).includes('<svg'); }
function looksLikeAnimAvd(bytes) {
  const h = headLower(bytes);
  return h.includes('<animated-vector') && h.includes('android');
}
function looksLikeAvd(bytes) {
  const h = headLower(bytes);
  return (h.includes('<vector') || h.includes('<animated-vector')) && h.includes('android');
}

self.onmessage = async (ev) => {
  const msg = ev.data;
  if (msg.type === 'init') {
    try {
      await ensureWasm(msg.wasmUrl);
      self.postMessage({ type: 'ready' });
    } catch (err) {
      self.postMessage({ type: 'init-error', error: String(err) });
    }
    return;
  }

  if (msg.type === 'optimize') {
    const { jobId, wasmUrl, svgWasmUrl, buffer, outFmt, autoIndex, effort, keepMeta } = msg;
    try {
      const ex = await ensureWasm(wasmUrl);
      const input = new Uint8Array(buffer);
      const t0 = performance.now();

      const isSvg = looksLikeSvg(input);
      const isAnimAvd = looksLikeAnimAvd(input);
      const isAvd = !isAnimAvd && looksLikeAvd(input);
      const wantsRaster = outFmt === 1 || outFmt === 2 || outFmt === 3 || outFmt === 4;

      let workInput = input;
      let workOutFmt = outFmt;

      if (isAnimAvd && (outFmt === 0 || outFmt === 5)) {
        // Translate Android <animated-vector> -> SMIL SVG via rune-svg WASM!
        const sx = await ensureSvgWasm(svgWasmUrl);
        const smilSvg = convertAnimAvdToSvgWithRune(sx, input);
        if (smilSvg) {
          workInput = smilSvg;
          workOutFmt = 0;
        }
      } else if ((isSvg || isAvd || isAnimAvd) && wantsRaster) {
        // Rasterize static/animated SVG or AVD via upstream rune-svg WASM (`animated`)!
        const sx = await ensureSvgWasm(svgWasmUrl);
        let vecBytes = input;
        if (isAvd) {
          const prev = runSkissa(ex, input, 5, 0, 0, 0);
          if (prev.written > 0 && prev.outCopy) vecBytes = prev.outCopy;
        }
        const inPtr = sx.svg_alloc(vecBytes.length) >>> 0;
        new Uint8Array(sx.memory.buffer, inPtr, vecBytes.length).set(vecBytes);
        const isAnim = sx.svg_is_animated(inPtr, vecBytes.length) === 1;
        sx.svg_free(inPtr, vecBytes.length);

        const maxSide = isAnim ? 256 : 512;
        const fps = outFmt === 2 ? 16 : 20;
        const rawPngOrApng = rasterizeSvgWithRune(sx, vecBytes, maxSide, fps);
        if (!rawPngOrApng) {
          self.postMessage({ type: 'error', jobId, error: 'Could not rasterize vector file' });
          return;
        }
        workInput = rawPngOrApng;
      }

      const { written, outCopy } = runSkissa(ex, workInput, workOutFmt, autoIndex, effort, keepMeta);
      const elapsedMs = Math.round(performance.now() - t0);

      if (written < 0 || !outCopy) {
        self.postMessage({
          type: 'error',
          jobId,
          error:
            written === -2
              ? 'Output exceeded memory limit'
              : 'Could not decode file (PNG, APNG, GIF, JPEG, WebP, SVG, or Android AVD XML required)',
        });
        return;
      }

      // Generate live SVG preview bytes for Android Vector Drawables (static or animated!)
      let origPreviewSvg = null;
      let outPreviewSvg = null;
      if (isAnimAvd) {
        const sx = await ensureSvgWasm(svgWasmUrl);
        const s = convertAnimAvdToSvgWithRune(sx, input);
        if (s) origPreviewSvg = s.buffer;
      } else if (isAvd) {
        const prev = runSkissa(ex, input, 5, 0, 0, 0);
        if (prev.written > 0 && prev.outCopy) origPreviewSvg = prev.outCopy.buffer;
      }
      if (looksLikeAvd(outCopy)) {
        const prev = runSkissa(ex, outCopy, 5, 0, 0, 0);
        if (prev.written > 0 && prev.outCopy) outPreviewSvg = prev.outCopy.buffer;
      }

      const transfers = [outCopy.buffer];
      if (origPreviewSvg) transfers.push(origPreviewSvg);
      if (outPreviewSvg) transfers.push(outPreviewSvg);

      self.postMessage(
        {
          type: 'result',
          jobId,
          buffer: outCopy.buffer,
          origPreviewSvg,
          outPreviewSvg,
          elapsedMs,
        },
        transfers
      );
    } catch (err) {
      self.postMessage({
        type: 'error',
        jobId,
        error: err && err.message ? err.message : String(err),
      });
    }
  }
};
