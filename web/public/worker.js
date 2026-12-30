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
    const { jobId, wasmUrl, buffer, outFmt, autoIndex, effort, keepColor } = msg;
    try {
      const ex = await ensureWasm(wasmUrl);
      const input = new Uint8Array(buffer);
      const inLen = input.length;

      const t0 = performance.now();
      let outCap = Math.max(inLen * 2 + 65536, 262144);
      let written = -2;
      let outCopy = null;

      for (let attempt = 0; attempt < 3; attempt++) {
        const inPtr = ex.blood_alloc(inLen, 8) >>> 0;
        const outPtr = ex.blood_alloc(outCap, 8) >>> 0;
        try {
          // Always re-read ex.memory.buffer after allocations in case memory grew
          new Uint8Array(ex.memory.buffer, inPtr, inLen).set(input);
          written = Number(
            ex.skissa_optimize(inPtr, inLen, outFmt, autoIndex, effort, keepColor, outPtr, outCap)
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

      const elapsedMs = Math.round(performance.now() - t0);
      if (written < 0 || !outCopy) {
        self.postMessage({
          type: 'error',
          jobId,
          error: written === -2 ? 'Output exceeded memory limit' : 'Could not decode image (valid PNG, APNG, or GIF required)',
        });
        return;
      }

      self.postMessage(
        {
          type: 'result',
          jobId,
          buffer: outCopy.buffer,
          elapsedMs,
        },
        [outCopy.buffer]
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
