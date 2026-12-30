import { buildZip } from './zip.js';

const WASM_URL = new URL('./skissa_png.wasm', import.meta.url).href;
const WORKER_URL = new URL('./worker.js', import.meta.url).href;

// App state
const state = {
  mode: 1,       // 0 = lossless, 1 = UI smart auto-index, 2 = lossy
  effort: 0,     // 0 = fast, 1 = balanced, 2 = max
  outFmt: 0,     // 0 = same, 1 = PNG/APNG, 2 = GIF
  keepColor: 1,  // 1 = preserve color profile, 0 = strip
  items: [],     // { id, name, origBytes, origUrl, optBytes, optUrl, optName, width, height, status, error, elapsedMs, gen, inputFmt, outFmtUsed }
  selectedId: null,
  splitPct: 50,
  backdrop: 'checker',
  zoom: 'fit',
  nextItemId: 1,
  nextJobId: 1,
  settingsGen: 1,
};

// DOM refs
const $ = (id) => document.getElementById(id);
const engineStatus = $('engineStatus');
const dropEmpty = $('dropEmpty');
const dropZone = $('dropZone');
const inspector = $('inspector');
const fileInput = $('fileInput');
const chooseFilesBtn = $('chooseFilesBtn');
const addMoreBtn = $('addMoreBtn');
const keepColorToggle = $('keepColorToggle');
const themeBtn = $('themeBtn');
const dragOverlay = $('dragOverlay');
const toastEl = $('toast');

const inspName = $('inspName');
const inspMeta = $('inspMeta');
const inspDelta = $('inspDelta');
const inspDownloadBtn = $('inspDownloadBtn');
const loupeViewport = $('loupeViewport');
const loupeFrame = $('loupeFrame');
const loupeOrig = $('loupeOrig');
const loupeOpt = $('loupeOpt');
const loupeDivider = $('loupeDivider');
const loupeWorking = $('loupeWorking');
const loupeWorkingLabel = $('loupeWorkingLabel');
const badgeOrigSize = $('badgeOrigSize');
const badgeOptSize = $('badgeOptSize');
const badgeOptTag = $('badgeOptTag');

const ledgerCount = $('ledgerCount');
const totalsBytes = $('totalsBytes');
const totalsPct = $('totalsPct');
const ledgerList = $('ledgerList');
const ledgerEmpty = $('ledgerEmpty');
const downloadAllBtn = $('downloadAllBtn');
const rerunAllBtn = $('rerunAllBtn');
const clearAllBtn = $('clearAllBtn');

// Utilities
function fmtBytes(n) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

function detectFormat(bytes) {
  if (bytes.length >= 6 && bytes[0] === 71 && bytes[1] === 73 && bytes[2] === 70) return 'GIF';
  if (bytes.length >= 8 && bytes[0] === 137 && bytes[1] === 80 && bytes[2] === 78 && bytes[3] === 71) {
    // Scan briefly for acTL chunk to detect APNG
    let pos = 8;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    while (pos + 12 <= bytes.length) {
      const len = view.getUint32(pos, false);
      const tag = String.fromCharCode(bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]);
      if (tag === 'acTL') return 'APNG';
      if (tag === 'IDAT' || tag === 'IEND') break;
      pos += 12 + len;
    }
    return 'PNG';
  }
  return 'UNKNOWN';
}

function outputFileName(origName, outBytes) {
  const fmt = detectFormat(outBytes);
  const base = origName.replace(/\.(png|apng|gif)$/i, '');
  if (fmt === 'GIF') return `${base}.gif`;
  if (fmt === 'APNG' && /\.gif$/i.test(origName)) return `${base}.png`;
  return `${base}.png`;
}

function mimeForBytes(bytes) {
  return detectFormat(bytes) === 'GIF' ? 'image/gif' : 'image/png';
}

let toastTimer = null;
function showToast(msg) {
  toastEl.textContent = msg;
  toastEl.classList.add('is-visible');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toastEl.classList.remove('is-visible'), 2400);
}

// =========================================================================
// Web Worker Pool
// =========================================================================
const POOL_SIZE = Math.min(6, Math.max(2, navigator.hardwareConcurrency || 4));
const workers = [];
const jobQueue = [];
const inflightJobs = new Map(); // jobId -> { item, gen, worker }
let readyWorkers = 0;

function initWorkerPool() {
  for (let i = 0; i < POOL_SIZE; i++) {
    const w = new Worker(WORKER_URL);
    const slot = { worker: w, busy: false, ready: false };
    w.onmessage = (ev) => {
      const msg = ev.data;
      if (msg.type === 'ready') {
        slot.ready = true;
        readyWorkers++;
        if (readyWorkers === 1) {
          engineStatus.dataset.state = 'ready';
          engineStatus.querySelector('.status-text').textContent = `WASM ready · ${POOL_SIZE} workers`;
        }
        pumpQueue();
        return;
      }
      if (msg.type === 'init-error') {
        engineStatus.dataset.state = 'error';
        engineStatus.querySelector('.status-text').textContent = 'WASM failed';
        showToast(msg.error);
        return;
      }
      const meta = inflightJobs.get(msg.jobId);
      inflightJobs.delete(msg.jobId);
      slot.busy = false;
      if (meta) handleJobDone(meta, msg);
      pumpQueue();
    };
    w.onerror = (err) => {
      slot.busy = false;
      engineStatus.dataset.state = 'error';
      engineStatus.querySelector('.status-text').textContent = 'Worker error';
      showToast(err.message || 'Worker crashed');
      pumpQueue();
    };
    workers.push(slot);
    w.postMessage({ type: 'init', wasmUrl: WASM_URL });
  }
}

function enqueueItem(item) {
  item.status = 'queued';
  item.error = null;
  item.gen = state.settingsGen;
  jobQueue.push({
    item,
    gen: state.settingsGen,
    outFmt: state.outFmt,
    autoIndex: state.mode,
    effort: state.effort,
    keepColor: state.keepColor,
  });
  pumpQueue();
}

function pumpQueue() {
  for (const slot of workers) {
    if (slot.busy || !slot.ready) continue;
    while (jobQueue.length > 0) {
      const job = jobQueue.shift();
      // Skip stale jobs if item was removed or superseded by newer settings
      if (!state.items.includes(job.item) || job.gen !== job.item.gen) continue;
      slot.busy = true;
      job.item.status = 'running';
      const jobId = state.nextJobId++;
      inflightJobs.set(jobId, { item: job.item, gen: job.gen, slot });
      // Copy input buffer for transfer so original stays intact for future re-runs
      const copy = job.item.origBytes.slice();
      slot.worker.postMessage(
        {
          type: 'optimize',
          jobId,
          wasmUrl: WASM_URL,
          buffer: copy.buffer,
          outFmt: job.outFmt,
          autoIndex: job.autoIndex,
          effort: job.effort,
          keepColor: job.keepColor,
        },
        [copy.buffer]
      );
      render();
      break;
    }
  }
}

function handleJobDone(meta, msg) {
  const { item, gen } = meta;
  if (!state.items.includes(item) || gen !== item.gen) return;

  if (msg.type === 'error') {
    item.status = 'error';
    item.error = msg.error;
    render();
    return;
  }

  const outBytes = new Uint8Array(msg.buffer);
  if (item.optUrl) URL.revokeObjectURL(item.optUrl);
  item.optBytes = outBytes;
  item.optName = outputFileName(item.name, outBytes);
  item.outFmtUsed = detectFormat(outBytes);
  item.optUrl = URL.createObjectURL(new Blob([outBytes], { type: mimeForBytes(outBytes) }));
  item.elapsedMs = msg.elapsedMs;
  item.status = 'done';
  render();
}

// =========================================================================
// File Ingestion (Drop, Picker, Clipboard, Bundled Samples)
// =========================================================================
async function addBytesAsItem(name, bytes) {
  const fmt = detectFormat(bytes);
  if (fmt === 'UNKNOWN') {
    showToast(`Skipped ${name} — PNG, APNG, or GIF only`);
    return;
  }
  const origBlob = new Blob([bytes], { type: fmt === 'GIF' ? 'image/gif' : 'image/png' });
  const origUrl = URL.createObjectURL(origBlob);

  const item = {
    id: state.nextItemId++,
    name,
    origBytes: bytes,
    origUrl,
    optBytes: null,
    optUrl: null,
    optName: name,
    width: 0,
    height: 0,
    status: 'queued',
    error: null,
    elapsedMs: 0,
    gen: state.settingsGen,
    inputFmt: fmt,
    outFmtUsed: fmt,
  };

  // Probe natural image dimensions cleanly
  const probe = new Image();
  probe.onload = () => {
    item.width = probe.naturalWidth;
    item.height = probe.naturalHeight;
    render();
  };
  probe.src = origUrl;

  state.items.push(item);
  if (state.selectedId === null) {
    state.selectedId = item.id;
  }
  enqueueItem(item);
  render();
}

async function addFileList(files) {
  const arr = Array.from(files || []);
  let added = 0;
  for (const file of arr) {
    const buf = await file.arrayBuffer();
    await addBytesAsItem(file.name || 'pasted.png', new Uint8Array(buf));
    added++;
  }
  if (added > 0 && state.items.length > 0 && state.selectedId === null) {
    state.selectedId = state.items[0].id;
  }
}

async function collectDroppedFiles(dataTransfer) {
  const files = [];
  const items = dataTransfer.items ? Array.from(dataTransfer.items) : [];
  const entries = items
    .map((it) => (typeof it.webkitGetAsEntry === 'function' ? it.webkitGetAsEntry() : null))
    .filter(Boolean);

  if (entries.length > 0) {
    async function walk(entry) {
      if (entry.isFile) {
        await new Promise((res) => entry.file((f) => { files.push(f); res(); }, () => res()));
      } else if (entry.isDirectory) {
        const reader = entry.createReader();
        const batch = await new Promise((res) => reader.readEntries(res, () => res([])));
        for (const child of batch) await walk(child);
      }
    }
    for (const e of entries) await walk(e);
    return files;
  }
  return Array.from(dataTransfer.files || []);
}

// =========================================================================
// Segmented Controls (Emil Kowalski clip-path synced active copy)
// =========================================================================
function updateSegmentedClip(segEl, instant = false) {
  const track = segEl.querySelector('.segmented-track');
  const copy = segEl.querySelector('.segmented-active-copy');
  const active = track.querySelector('.seg-btn[aria-checked="true"]');
  if (!active || !copy) return;

  const trackW = track.offsetWidth;
  if (trackW === 0) return;
  const left = active.offsetLeft;
  const right = Math.max(0, trackW - (left + active.offsetWidth));

  if (instant) copy.classList.add('no-anim');
  copy.style.clipPath = `inset(0 ${right}px 0 ${left}px round 6px)`;
  if (instant) {
    copy.getBoundingClientRect();
    copy.classList.remove('no-anim');
  }
}

function initSegmentedControls() {
  document.querySelectorAll('.segmented').forEach((segEl) => {
    const key = segEl.dataset.segmented;
    const btns = Array.from(segEl.querySelectorAll('.seg-btn'));
    btns.forEach((btn) => {
      btn.addEventListener('click', () => {
        const val = Number(btn.dataset.value);
        if (state[key] === val) return;
        state[key] = val;
        btns.forEach((b) => b.setAttribute('aria-checked', b === btn ? 'true' : 'false'));
        updateSegmentedClip(segEl, false);
        rerunAllItems();
      });
    });
    updateSegmentedClip(segEl, true);
  });

  window.addEventListener('resize', () => {
    document.querySelectorAll('.segmented').forEach((el) => updateSegmentedClip(el, true));
  });
}

function rerunAllItems() {
  if (state.items.length === 0) return;
  state.settingsGen++;
  for (const item of state.items) {
    enqueueItem(item);
  }
  render();
}

// =========================================================================
// Split-Wipe Comparison Loupe (1:1 pointer tracking + pointer capture)
// =========================================================================
function setSplitPct(pct) {
  state.splitPct = Math.max(0, Math.min(100, pct));
  loupeOpt.style.clipPath = `inset(0 0 0 ${state.splitPct}%)`;
  loupeDivider.style.left = `${state.splitPct}%`;
  loupeDivider.setAttribute('aria-valuenow', String(Math.round(state.splitPct)));
}

let activePointerId = null;

function pointerToPct(clientX) {
  const rect = loupeFrame.getBoundingClientRect();
  if (rect.width <= 0) return 50;
  return ((clientX - rect.left) / rect.width) * 100;
}

loupeDivider.addEventListener('pointerdown', (e) => {
  if (activePointerId !== null) return;
  activePointerId = e.pointerId;
  loupeDivider.setPointerCapture(e.pointerId);
  setSplitPct(pointerToPct(e.clientX));
  e.preventDefault();
});

loupeFrame.addEventListener('pointerdown', (e) => {
  if (e.target === loupeDivider || loupeDivider.contains(e.target)) return;
  if (activePointerId !== null) return;
  activePointerId = e.pointerId;
  loupeFrame.setPointerCapture(e.pointerId);
  setSplitPct(pointerToPct(e.clientX));
});

function onPointerMove(e) {
  if (e.pointerId !== activePointerId) return;
  setSplitPct(pointerToPct(e.clientX));
}

function onPointerUp(e) {
  if (e.pointerId !== activePointerId) return;
  activePointerId = null;
}

loupeDivider.addEventListener('pointermove', onPointerMove);
loupeDivider.addEventListener('pointerup', onPointerUp);
loupeDivider.addEventListener('pointercancel', onPointerUp);
loupeFrame.addEventListener('pointermove', onPointerMove);
loupeFrame.addEventListener('pointerup', onPointerUp);
loupeFrame.addEventListener('pointercancel', onPointerUp);

loupeDivider.addEventListener('keydown', (e) => {
  const step = e.shiftKey ? 10 : 2;
  if (e.key === 'ArrowLeft') { setSplitPct(state.splitPct - step); e.preventDefault(); }
  else if (e.key === 'ArrowRight') { setSplitPct(state.splitPct + step); e.preventDefault(); }
  else if (e.key === 'Home') { setSplitPct(0); e.preventDefault(); }
  else if (e.key === 'End') { setSplitPct(100); e.preventDefault(); }
});

// Backdrop & Zoom controls
document.querySelectorAll('[data-backdrop]').forEach((btn) => {
  btn.addEventListener('click', () => {
    state.backdrop = btn.dataset.backdrop;
    document.querySelectorAll('[data-backdrop]').forEach((b) => b.classList.toggle('is-active', b === btn));
    loupeViewport.classList.remove('backdrop-checker', 'backdrop-light', 'backdrop-dark');
    loupeViewport.classList.add(`backdrop-${state.backdrop}`);
  });
});

document.querySelectorAll('[data-zoom]').forEach((btn) => {
  btn.addEventListener('click', () => {
    state.zoom = btn.dataset.zoom;
    document.querySelectorAll('[data-zoom]').forEach((b) => b.classList.toggle('is-active', b === btn));
    applyZoom();
  });
});

function applyZoom() {
  const item = state.items.find((x) => x.id === state.selectedId);
  if (!item || state.zoom === 'fit' || !item.width) {
    loupeFrame.classList.remove('is-zoomed');
    loupeOrig.style.width = '';
    loupeOrig.style.height = '';
    return;
  }
  const scale = Number(state.zoom);
  loupeFrame.classList.add('is-zoomed');
  loupeOrig.style.width = `${item.width * scale}px`;
  loupeOrig.style.height = `${item.height * scale}px`;
}

// =========================================================================
// Downloads (Single & Zero-Dep Batch ZIP)
// =========================================================================
function triggerDownload(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function downloadItem(item) {
  if (!item || !item.optBytes) return;
  const blob = new Blob([item.optBytes], { type: mimeForBytes(item.optBytes) });
  triggerDownload(blob, item.optName);
}

function downloadAllZip() {
  const ready = state.items.filter((i) => i.status === 'done' && i.optBytes);
  if (ready.length === 0) return;
  if (ready.length === 1) {
    downloadItem(ready[0]);
    return;
  }
  // Deduplicate filenames inside the ZIP
  const used = new Map();
  const entries = ready.map((item) => {
    let name = item.optName;
    if (used.has(name)) {
      const n = used.get(name) + 1;
      used.set(name, n);
      name = name.replace(/(\.[^.]+)$/, `-${n}$1`);
    } else {
      used.set(name, 1);
    }
    return { name, bytes: item.optBytes };
  });
  const zipBlob = buildZip(entries);
  triggerDownload(zipBlob, `skissa-batch-${ready.length}.zip`);
  showToast(`Downloaded ${ready.length} files in ZIP`);
}

// =========================================================================
// Rendering
// =========================================================================
function render() {
  const hasItems = state.items.length > 0;
  dropEmpty.hidden = hasItems;
  inspector.hidden = !hasItems;
  ledgerEmpty.hidden = hasItems;

  // Ensure selectedId points to a valid item
  if (hasItems && !state.items.some((i) => i.id === state.selectedId)) {
    state.selectedId = state.items[0].id;
  }

  // Ledger totals
  const count = state.items.length;
  ledgerCount.textContent = count === 1 ? '1 file' : `${count} files`;

  const doneItems = state.items.filter((i) => i.status === 'done' && i.optBytes);
  const totalOrig = state.items.reduce((s, i) => s + i.origBytes.length, 0);
  const doneOrig = doneItems.reduce((s, i) => s + i.origBytes.length, 0);
  const doneOpt = doneItems.reduce((s, i) => s + i.optBytes.length, 0);

  if (!hasItems) {
    totalsBytes.textContent = 'Drop files to begin';
    totalsPct.textContent = '';
  } else if (doneItems.length === 0) {
    totalsBytes.textContent = `${fmtBytes(totalOrig)} queued…`;
    totalsPct.textContent = '';
  } else {
    const diff = doneOrig - doneOpt;
    const pct = doneOrig > 0 ? (diff / doneOrig) * 100 : 0;
    totalsBytes.textContent = `${fmtBytes(doneOrig)} → ${fmtBytes(doneOpt)}`;
    totalsPct.textContent = diff > 0 ? `−${pct.toFixed(1)}%` : diff === 0 ? '0.0%' : `+${Math.abs(pct).toFixed(1)}%`;
    totalsPct.style.color = diff >= 0 ? 'var(--accent)' : 'var(--warn)';
  }

  downloadAllBtn.disabled = doneItems.length === 0;
  downloadAllBtn.lastChild.textContent = doneItems.length === 1 ? ' Download file' : ' Download ZIP';
  rerunAllBtn.disabled = !hasItems;
  clearAllBtn.disabled = !hasItems;

  // Render selected item in Split-Wipe Inspector
  const sel = state.items.find((i) => i.id === state.selectedId);
  if (sel) {
    inspName.textContent = sel.status === 'done' ? sel.optName : sel.name;
    const dims = sel.width ? `${sel.width} × ${sel.height}` : '…';
    const fmtLabel = sel.status === 'done' && sel.outFmtUsed !== sel.inputFmt
      ? `${sel.inputFmt} → ${sel.outFmtUsed}`
      : sel.inputFmt;
    inspMeta.textContent = `${dims} · ${fmtLabel}`;

    if (loupeOrig.src !== sel.origUrl) {
      loupeOrig.src = sel.origUrl;
    }
    const targetOptUrl = sel.optUrl || sel.origUrl;
    if (loupeOpt.src !== targetOptUrl) {
      loupeOpt.src = targetOptUrl;
    }
    applyZoom();

    badgeOrigSize.textContent = fmtBytes(sel.origBytes.length);
    if (sel.status === 'done' && sel.optBytes) {
      badgeOptTag.textContent = sel.outFmtUsed === sel.inputFmt ? 'Optimized' : sel.outFmtUsed;
      badgeOptSize.textContent = fmtBytes(sel.optBytes.length);
      const saved = sel.origBytes.length - sel.optBytes.length;
      const pct = sel.origBytes.length > 0 ? (saved / sel.origBytes.length) * 100 : 0;
      if (saved > 0) {
        inspDelta.textContent = `Saved ${fmtBytes(saved)} (−${pct.toFixed(1)}%) · ${sel.elapsedMs} ms`;
        inspDelta.style.color = 'var(--accent)';
      } else if (saved === 0) {
        inspDelta.textContent = `Already optimal (0 B) · ${sel.elapsedMs} ms`;
        inspDelta.style.color = 'var(--ink-2)';
      } else {
        inspDelta.textContent = `+${fmtBytes(-saved)} (${sel.inputFmt} → ${sel.outFmtUsed}) · ${sel.elapsedMs} ms`;
        inspDelta.style.color = 'var(--warn)';
      }
      inspDownloadBtn.disabled = false;
      loupeWorking.hidden = true;
    } else if (sel.status === 'error') {
      badgeOptTag.textContent = 'Error';
      badgeOptSize.textContent = '—';
      inspDelta.textContent = sel.error || 'Compression failed';
      inspDelta.style.color = 'var(--warn)';
      inspDownloadBtn.disabled = true;
      loupeWorking.hidden = true;
    } else {
      badgeOptTag.textContent = sel.status === 'running' ? 'Working' : 'Queued';
      badgeOptSize.textContent = '…';
      inspDelta.textContent = '';
      inspDownloadBtn.disabled = true;
      loupeWorkingLabel.textContent = sel.status === 'running' ? 'Compressing in WebAssembly…' : 'Queued for worker…';
      loupeWorking.hidden = false;
    }
  }

  // Render ledger rows cleanly (reuse/rebuild lightweight list)
  const existingRows = Array.from(ledgerList.querySelectorAll('.ledger-row'));
  existingRows.forEach((el) => el.remove());

  for (const item of state.items) {
    const row = document.createElement('div');
    row.className = `ledger-row${item.id === state.selectedId ? ' is-selected' : ''}`;
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', item.id === state.selectedId ? 'true' : 'false');
    row.tabIndex = 0;

    let statsHtml = '';
    if (item.status === 'done' && item.optBytes) {
      const saved = item.origBytes.length - item.optBytes.length;
      const pct = item.origBytes.length > 0 ? (saved / item.origBytes.length) * 100 : 0;
      const pillClass = saved > 0 ? '' : saved === 0 ? ' is-neutral' : ' is-warn';
      const pillText = saved > 0 ? `−${pct.toFixed(1)}%` : saved === 0 ? '0%' : `+${Math.abs(pct).toFixed(1)}%`;
      statsHtml = `
        <span class="mono">${fmtBytes(item.origBytes.length)} → ${fmtBytes(item.optBytes.length)}</span>
        <span class="savings-pill${pillClass}">${pillText}</span>
        <span class="mono">${item.elapsedMs}ms</span>
      `;
    } else if (item.status === 'error') {
      statsHtml = `<span class="savings-pill is-warn">Error</span><span>${item.error || 'Failed'}</span>`;
    } else {
      statsHtml = `
        <span class="mono">${fmtBytes(item.origBytes.length)}</span>
        <span class="savings-pill is-neutral">${item.status === 'running' ? 'Compressing…' : 'Queued'}</span>
      `;
    }

    row.innerHTML = `
      <img class="row-thumb" src="${item.optUrl || item.origUrl}" alt="">
      <div class="row-info">
        <div class="row-name" title="${item.name.replace(/"/g, '&quot;')}">${item.status === 'done' ? item.optName : item.name}</div>
        <div class="row-stats">${statsHtml}</div>
      </div>
      <div class="row-actions">
        <button type="button" class="row-btn" data-act="dl" title="Download" aria-label="Download ${item.name}" ${item.status !== 'done' ? 'disabled' : ''}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none">
            <path d="M12 4v11m0 0l-4-4m4 4l4-4M5 19h14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
          </svg>
        </button>
        <button type="button" class="row-btn" data-act="rm" title="Remove" aria-label="Remove ${item.name}">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none">
            <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>
          </svg>
        </button>
      </div>
    `;

    row.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-act]');
      if (btn) {
        e.stopPropagation();
        if (btn.dataset.act === 'dl') downloadItem(item);
        else if (btn.dataset.act === 'rm') removeItem(item.id);
        return;
      }
      state.selectedId = item.id;
      render();
    });

    row.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        state.selectedId = item.id;
        render();
        e.preventDefault();
      }
    });

    ledgerList.appendChild(row);
  }
}

function removeItem(id) {
  const idx = state.items.findIndex((i) => i.id === id);
  if (idx < 0) return;
  const [removed] = state.items.splice(idx, 1);
  if (removed.origUrl) URL.revokeObjectURL(removed.origUrl);
  if (removed.optUrl) URL.revokeObjectURL(removed.optUrl);
  if (state.selectedId === id) {
    state.selectedId = state.items[Math.min(idx, state.items.length - 1)]?.id ?? null;
  }
  render();
}

function clearAllItems() {
  for (const item of state.items) {
    if (item.origUrl) URL.revokeObjectURL(item.origUrl);
    if (item.optUrl) URL.revokeObjectURL(item.optUrl);
  }
  state.items = [];
  state.selectedId = null;
  render();
}

// =========================================================================
// Event Wiring
// =========================================================================
chooseFilesBtn.addEventListener('click', (e) => {
  e.stopPropagation();
  fileInput.click();
});
addMoreBtn.addEventListener('click', () => fileInput.click());

dropZone.addEventListener('click', (e) => {
  if (e.target.closest('.sample-chip') || e.target.closest('button')) return;
  fileInput.click();
});
dropZone.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' || e.key === ' ') {
    if (e.target === dropZone) {
      fileInput.click();
      e.preventDefault();
    }
  }
});

fileInput.addEventListener('change', async () => {
  if (fileInput.files && fileInput.files.length > 0) {
    await addFileList(fileInput.files);
    fileInput.value = '';
  }
});

// Bundled real 1-click samples
document.querySelectorAll('.sample-chip').forEach((btn) => {
  btn.addEventListener('click', async (e) => {
    e.stopPropagation();
    const url = btn.dataset.sample;
    const name = btn.dataset.name;
    try {
      const resp = await fetch(url);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const buf = await resp.arrayBuffer();
      await addBytesAsItem(name, new Uint8Array(buf));
    } catch (err) {
      showToast(`Could not load sample: ${err.message}`);
    }
  });
});

// Full-window drag & drop
let dragDepth = 0;
window.addEventListener('dragenter', (e) => {
  if (!e.dataTransfer || !Array.from(e.dataTransfer.types).includes('Files')) return;
  e.preventDefault();
  dragDepth++;
  dragOverlay.classList.add('is-visible');
});
window.addEventListener('dragover', (e) => {
  if (!e.dataTransfer || !Array.from(e.dataTransfer.types).includes('Files')) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'copy';
});
window.addEventListener('dragleave', () => {
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) dragOverlay.classList.remove('is-visible');
});
window.addEventListener('drop', async (e) => {
  e.preventDefault();
  dragDepth = 0;
  dragOverlay.classList.remove('is-visible');
  const files = await collectDroppedFiles(e.dataTransfer);
  if (files.length > 0) await addFileList(files);
});

// Clipboard paste (Cmd/Ctrl+V)
window.addEventListener('paste', async (e) => {
  const items = Array.from(e.clipboardData?.items || []);
  const files = [];
  for (const it of items) {
    if (it.kind === 'file' && (it.type === 'image/png' || it.type === 'image/gif')) {
      const f = it.getAsFile();
      if (f) files.push(f);
    }
  }
  if (files.length > 0) {
    e.preventDefault();
    await addFileList(files);
    showToast(`Pasted ${files.length} image${files.length > 1 ? 's' : ''}`);
  }
});

keepColorToggle.addEventListener('change', () => {
  state.keepColor = keepColorToggle.checked ? 1 : 0;
  rerunAllItems();
});

inspDownloadBtn.addEventListener('click', () => {
  const sel = state.items.find((i) => i.id === state.selectedId);
  downloadItem(sel);
});
downloadAllBtn.addEventListener('click', downloadAllZip);
rerunAllBtn.addEventListener('click', rerunAllItems);
clearAllBtn.addEventListener('click', clearAllItems);

// Theme toggle
themeBtn.addEventListener('click', () => {
  const root = document.documentElement;
  const cur = root.getAttribute('data-theme');
  const sysDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const next = cur ? (cur === 'dark' ? 'light' : 'dark') : (sysDark ? 'light' : 'dark');
  root.setAttribute('data-theme', next);
  try { localStorage.setItem('skissa-theme', next); } catch {}
});

// Restore saved theme
try {
  const saved = localStorage.getItem('skissa-theme');
  if (saved === 'light' || saved === 'dark') {
    document.documentElement.setAttribute('data-theme', saved);
  }
} catch {}

// Boot
initSegmentedControls();
setSplitPct(50);
initWorkerPool();
render();
