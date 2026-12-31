// Skissa WebAssembly Worker — runs Blood-compiled skissa_png.wasm off the main UI thread.
let wasmExports = null;
let wasmInitPromise = null;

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

function looksLikeAvd(bytes) {
  const head = new TextDecoder('utf-8', { fatal: false }).decode(bytes.subarray(0, 1024)).toLowerCase();
  return head.includes('<vector') && head.includes('android');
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
    const { jobId, wasmUrl, buffer, outFmt, autoIndex, effort, keepMeta } = msg;
    try {
      const ex = await ensureWasm(wasmUrl);
      const input = new Uint8Array(buffer);

      const t0 = performance.now();
      const { written, outCopy } = runSkissa(ex, input, outFmt, autoIndex, effort, keepMeta);
      const elapsedMs = Math.round(performance.now() - t0);

      if (written < 0 || !outCopy) {
        self.postMessage({
          type: 'error',
          jobId,
          error:
            written === -2
              ? 'Output exceeded memory limit'
              : 'Could not decode file (valid PNG, APNG, GIF, JPEG, WebP, SVG, or AVD XML required)',
        });
        return;
      }

      // If input or output is an Android Vector Drawable, generate fast SVG preview bytes so
      // browsers can render AVDs live in thumbnails and the comparison loupe!
      let origPreviewSvg = null;
      let outPreviewSvg = null;
      if (looksLikeAvd(input)) {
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
