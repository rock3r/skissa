import { buildZip } from './zip.js';

const $ = id => document.getElementById(id);
const wasmUrl = new URL('./skissa_png.wasm', import.meta.url).href;
const svgWasmUrl = new URL('./skissa_svg.wasm', import.meta.url).href;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const settings = $('settings');
const canvas = $('canvas');
const press = $('press');
const items = new Set();
const workers = [];
const pending = [];
let selected = null;
let nextJob = 0;
let session = 0;
let loading = 0;
let toastTimer;

function notify(text) {
  $('toast').textContent = text;
  $('toast').classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('toast').classList.remove('show'), 3400);
}

function size(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1048576).toFixed(2)} MB`;
}

function format(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (view.byteLength >= 10 && view.getUint32(0) === 0x47494638) return 'GIF';
  if (view.byteLength >= 24 && view.getUint32(0) === 0x89504e47 && view.getUint32(4) === 0x0d0a1a0a) {
    for (let pos = 8; pos + 12 <= bytes.length; pos += view.getUint32(pos) + 12) {
      const chunk = view.getUint32(pos + 4);
      if (chunk === 0x6163544c) return 'APNG';
      if (chunk === 0x49444154) break;
    }
    return 'PNG';
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return 'JPEG';
  if (bytes.length >= 12 && view.getUint32(0) === 0x52494646 && view.getUint32(8) === 0x57454250) return 'WebP';
  if (bytes.length >= 12) {
    const head = new TextDecoder('utf-8', { fatal: false }).decode(bytes.subarray(0, 2048)).toLowerCase();
    if (head.includes('<svg')) return 'SVG';
    if ((head.includes('<vector') || head.includes('<animated-vector')) && head.includes('android')) return 'AVD';
  }
  return null;
}

function mimeFor(fmt) {
  switch (fmt) {
    case 'GIF': return 'image/gif';
    case 'JPEG': return 'image/jpeg';
    case 'WebP': return 'image/webp';
    case 'SVG': return 'image/svg+xml';
    case 'AVD': return 'application/xml';
    default: return 'image/png';
  }
}

function extFor(fmt) {
  switch (fmt) {
    case 'GIF': return '.gif';
    case 'JPEG': return '.jpg';
    case 'WebP': return '.webp';
    case 'SVG': return '.svg';
    case 'AVD': return '.xml';
    default: return '.png';
  }
}

function imageUrl(bytes, fmt) {
  return URL.createObjectURL(new Blob([bytes], { type: mimeFor(fmt) }));
}

function options() {
  const keepMeta =
    (settings.elements.metaColor.checked ? 1 : 0) |
    (settings.elements.metaCamera.checked ? 2 : 0) |
    (settings.elements.metaGps.checked ? 4 : 0) |
    (settings.elements.metaOther.checked ? 8 : 0);
  return {
    autoIndex: Number(settings.elements.autoIndex.value),
    effort: Number(settings.elements.effort.value),
    outFmt: Number(settings.elements.outFmt.value),
    keepMeta,
  };
}

const MAX_FILE_BYTES = 64 * 1024 * 1024;
const MAX_BATCH_FILES = 500;
const MAX_DROP_DEPTH = 32;
const WORKER_TIMEOUT_MS = 60_000;

// A slot owns at most one transfer. Only the newest job can publish a result.
function pump() {
  for (const slot of workers) {
    if (!slot.ready || slot.job) continue;
    if (!pending.length) break;
    const item = pending.shift();
    const buffer = item.bytes.slice().buffer;
    const timer = setTimeout(() => {
      if (slot.job?.id !== item.jobId) return;
      slot.worker.onmessage = slot.worker.onerror = null;
      slot.worker.terminate();
      workers.splice(workers.indexOf(slot), 1);
      if (items.has(item) && item.jobId === slot.job.id) {
        fail(item, 'This took over a minute. Try Fast or a smaller image.');
      }
      startWorker();
    }, WORKER_TIMEOUT_MS);
    slot.job = { item, id: item.jobId, timer };
    item.status = 'Squeezing…';
    updateRow(item);
    if (item === selected) startPress();
    slot.worker.postMessage({ type: 'optimize', jobId: item.jobId, wasmUrl, svgWasmUrl, buffer, ...options() }, [buffer]);
  }
}

function startWorker() {
  const worker = new Worker(new URL('./worker.js', import.meta.url));
  const slot = { worker, ready: false, job: null };
  workers.push(slot);
  worker.onmessage = ({ data }) => {
    if (data.type === 'init-error') return failed();
    if (data.type === 'ready') {
      slot.ready = true;
      $('engineStatus').textContent = `Press ready · Running on this device`;
    } else if (slot.job?.id === data.jobId) {
      const { item, timer } = slot.job;
      clearTimeout(timer);
      slot.job = null;
      if (items.has(item) && item.jobId === data.jobId) finish(item, data);
    }
    pump();
  };
  function failed() {
    clearTimeout(slot.job?.timer);
    worker.terminate();
    slot.ready = false;
    slot.failed = true;
    if (slot.job && items.has(slot.job.item) && slot.job.item.jobId === slot.job.id) {
      fail(slot.job.item, 'The press stopped. Run the batch again.');
    }
    slot.job = null;
    if (workers.every(s => s.failed)) {
      $('engineStatus').textContent = 'The press couldn’t start';
      notify('Skissa couldn’t start. Reload this tab.');
      pending.splice(0).forEach(item => fail(item, 'The press didn’t start. Reload this tab.'));
    }
    pump();
  }
  worker.onerror = failed;
  worker.postMessage({ type: 'init', wasmUrl });
}

function enqueue(item) {
  item.jobId = ++nextJob;
  if (item.url) URL.revokeObjectURL(item.url);
  if (item.previewOutUrl) URL.revokeObjectURL(item.previewOutUrl);
  item.url = item.previewOutUrl = item.output = item.error = null;
  if (!workers.some(s => !s.failed)) return fail(item, 'The press didn’t start. Reload this tab.');
  item.status = 'Waiting…';
  pending.push(item);
  updateRow(item);
}

// WASM is synchronous inside the worker. Retire a superseded run rather
// than queue new settings behind a potentially expensive Max pass.
function cancelObsolete() {
  for (const slot of [...workers]) {
    if (!slot.job || (items.has(slot.job.item) && slot.job.id === slot.job.item.jobId)) continue;
    clearTimeout(slot.job.timer);
    slot.worker.onmessage = slot.worker.onerror = null;
    slot.worker.terminate();
    workers.splice(workers.indexOf(slot), 1);
    startWorker();
  }
}
function rerun() {
  $('modeHelp').textContent = [
    'Keep every pixel in lossless formats.',
    'Keep flat colors crisp in screenshots.',
    'Trim color detail for a smaller file.',
  ][options().autoIndex];
  pending.length = 0;
  items.forEach(enqueue);
  cancelObsolete();
  if (selected) {
    inspect();
    updateTotals();
    pump();
  }
}
settings.addEventListener('change', rerun);
// Let the native form reset finish restoring the checked controls first.
settings.addEventListener('reset', () => setTimeout(rerun, 0));
$('rerun').onclick = rerun;

function fail(item, message) {
  item.error = message;
  item.status = 'Failed';
  updateRow(item);
  updateTotals();
  if (item === selected) inspect();
}

function finish(item, data) {
  if (data.type === 'error') {
    return fail(item, data.error.includes('memory') ? 'Out of memory. Try a smaller image.' : 'Skissa couldn’t squeeze this image. Check the file or set Output format to Same.');
  }
  const result = new Uint8Array(data.buffer);
  item.target = format(result);
  if (!item.target) return fail(item, 'Skissa couldn’t read the result. Try another format.');
  item.output = item.target === item.fmt && result.length > item.bytes.length ? item.bytes : result;
  item.url = imageUrl(item.output, item.target);
  if (data.origPreviewSvg && !item.origPreviewBytes) {
    item.origPreviewBytes = new Uint8Array(data.origPreviewSvg);
    const thumbUrl = imageUrl(item.origPreviewBytes, 'SVG');
    URL.revokeObjectURL(item.original);
    item.original = thumbUrl;
    const thumb = item.row.querySelector('.thumb');
    thumb.replaceChildren();
    const img = new Image();
    img.alt = '';
    img.draggable = false;
    img.src = thumbUrl;
    thumb.append(img);
  }
  if (data.outPreviewSvg) {
    item.previewOutUrl = imageUrl(new Uint8Array(data.outPreviewSvg), 'SVG');
  }
  item.outputName = item.name.replace(/\.(png|apng|gif|jpe?g|webp|svg|xml)$/i, '') + extFor(item.target);
  item.ms = data.elapsedMs;
  item.status = 'Done';
  updateRow(item);
  updateTotals();
  if (item === selected) inspect();
}

// File intake. Don't retain unsupported data, or let a cleared batch reappear.
async function intake(readFiles) {
  const token = session;
  loading++;
  updateTotals();
  let first = true;
  let skipped = 0;
  let limit = false;
  try {
    const files = await readFiles();
    for (const file of files) {
      if (token !== session) return;
      if (
        !/\.(png|apng|gif|jpe?g|webp|svg|xml)$/i.test(file.name) &&
        !/^(image\/(png|apng|gif|jpeg|webp|svg\+xml)|(application|text)\/xml)$/.test(file.type)
      ) {
        skipped++;
        continue;
      }
      if (file.size > MAX_FILE_BYTES) {
        limit = true;
        skipped++;
        continue;
      }
      if (items.size >= MAX_BATCH_FILES) {
        limit = true;
        skipped++;
        continue;
      }
      let bytes;
      try { bytes = new Uint8Array(await file.arrayBuffer()); }
      catch { skipped++; continue; }
      if (token !== session) return;
      if (bytes.length > MAX_FILE_BYTES) { skipped++; continue; }
      const fmt = format(bytes);
      if (!fmt) { skipped++; continue; }
      const name = (file.name || 'pasted.png').replace(/[/\\]/g, '_');
      const item = { name, bytes, fmt, original: imageUrl(bytes, fmt) };
      items.add(item);
      createRow(item);
      enqueue(item);
      if (first) {
        select(item);
        first = false;
      }
      updateTotals();
      pump();
    }
    if (token === session && (skipped || !files.length)) {
      const reason = limit ? 'Use up to 500 images, 64 MB each.' : 'Choose PNG, APNG, GIF, JPEG, WebP, SVG or Android AVD XML.';
      notify(`${skipped ? `Skipped ${skipped} file${skipped === 1 ? '' : 's'}.` : 'No images found.'} ${reason}`);
    }
  } catch {
    notify('Skissa couldn’t open those files. Try the file picker.');
  } finally {
    if (token === session) { loading--; updateTotals(); }
  }
}

async function collectDrop(transfer) {
  // DataTransfer access expires at the first await. Directory readers are paged.
  const files = [];
  const entries = Array.from(transfer.items || [], i => i.webkitGetAsEntry?.()).filter(Boolean);
  if (!entries.length) return [...transfer.files].slice(0, MAX_BATCH_FILES);
  const stack = entries.reverse().map(entry => ({ entry, depth: 0 }));
  while (stack.length && files.length < MAX_BATCH_FILES) {
    const { entry, depth } = stack.pop();
    if (depth > MAX_DROP_DEPTH) continue;
    if (entry.isFile) {
      const file = await new Promise(resolve => entry.file(resolve, () => resolve(null)));
      if (file) files.push(file);
    } else if (entry.isDirectory) {
      const reader = entry.createReader();
      while (files.length < MAX_BATCH_FILES) {
        const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
        if (!batch.length) break;
        for (let i = batch.length - 1; i >= 0; i--) {
          stack.push({ entry: batch[i], depth: depth + 1 });
        }
      }
    }
  }
  return files;
}

let depth = 0;
window.addEventListener('dragenter', e => {
  if (!e.dataTransfer.types.includes('Files')) return;
  e.preventDefault();
  depth++;
  $('drag').hidden = false;
});
window.addEventListener('dragover', e => {
  if (!e.dataTransfer.types.includes('Files')) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'copy';
});
window.addEventListener('dragleave', () => {
  depth = Math.max(0, depth - 1);
  if (!depth) $('drag').hidden = true;
});
window.addEventListener('drop', e => {
  e.preventDefault();
  depth = 0;
  $('drag').hidden = true;
  intake(() => collectDrop(e.dataTransfer));
});
window.addEventListener('paste', e => {
  const files = Array.from(e.clipboardData?.files || []);
  if (!files.length) return;
  e.preventDefault();
  intake(() => files);
});
$('add').onclick = $('dropZone').onclick = () => $('fileInput').click();
$('fileInput').onchange = e => {
  const files = [...e.target.files];
  e.target.value = '';
  if (files.length) intake(() => files);
};
if (/Mac|iPhone|iPad/.test(navigator.platform)) $('modifier').textContent = 'Cmd';
for (const button of document.querySelectorAll('.samples button')) {
  const sample = button.querySelector('img');
  // Only the shelf gets stills. Opening a sample always uses its original bytes.
  const freeze = () => {
    if (!reduced.matches || !sample.naturalWidth || sample.nextElementSibling.matches('canvas')) return;
    const still = document.createElement('canvas');
    still.setAttribute('aria-hidden', 'true');
    still.width = 240;
    still.height = Math.round(240 * sample.naturalHeight / sample.naturalWidth);
    still.getContext('2d').drawImage(sample, 0, 0, still.width, still.height);
    sample.after(still);
  };
  sample.addEventListener('load', freeze);
  reduced.addEventListener('change', freeze);
  freeze();
  button.onclick = () => intake(async () => {
    const url = sample.src;
    const response = await fetch(url);
    if (!response.ok) throw new Error('Sample unavailable');
    return [new File([await response.blob()], url.split('/').pop())];
  });
}

// Keep row identity, thumbnail playback and keyboard focus through worker replies.
function createRow(item) {
  const row = $('row').content.firstElementChild.cloneNode(true);
  item.row = row;
  const img = new Image();
  img.alt = '';
  img.draggable = false;
  img.onerror = () => img.remove();
  img.onload = () => {
    item.width = img.naturalWidth;
    item.height = img.naturalHeight;
    if (item === selected) { updateMeta(); placeImages(); }
  };
  img.src = item.original;
  row.querySelector('.thumb').append(img);
  row.querySelector('b').textContent = item.name;
  row.querySelector('b').title = item.name;
  row.querySelector('.select').onclick = () => select(item);
  row.querySelector('.download').onclick = () => download(item.url, item.outputName);
  row.querySelector('.remove').onclick = () => remove(item);
  row.querySelector('.download').setAttribute('aria-label', `Download ${item.name}`);
  row.querySelector('.remove').setAttribute('aria-label', `Remove ${item.name}`);
  $('rows').append(row);
}

function delta(node, item) {
  const saved = item.bytes.length - item.output.length;
  node.dataset.trend = saved < 0 ? 'grew' : saved ? 'saved' : 'same';
  node.textContent = saved ? `${saved > 0 ? '−' : '+'}${(100 * Math.abs(saved) / item.bytes.length).toFixed(1)}%` : '0%';
  node.title = saved === 0 ? 'Same file size' : `${size(Math.abs(saved))} ${saved < 0 ? 'larger' : 'saved'}`;
}
function conversion(item) {
  return item.output && item.fmt !== item.target ? `${item.fmt} → ${item.target}` : item.fmt;
}
function updateRow(item) {
  const { row, bytes, output } = item;
  row.querySelector('.format').textContent = conversion(item);
  row.querySelector('.download').disabled = !output;
  row.querySelector('small').textContent = `${size(bytes.length)} ${output ? `→ ${size(output.length)}` : `· ${item.status}`}`;
  const badge = row.querySelector('strong');
  if (output) delta(badge, item);
  else badge.textContent = '';
  const fraction = output ? Math.max(0, 1 - output.length / bytes.length) : 0;
  row.querySelector('.meter i').style.transform = `scaleX(${fraction})`;
}
function updateTotals() {
  const empty = !items.size;
  $('queue').hidden = $('inspector').hidden = empty;
  $('dropZone').hidden = !empty;
  if (empty) return;
  let before = 0, after = 0, done = 0, errors = 0;
  for (const item of items) {
    if (item.error) errors++;
    if (!item.output) continue;
    before += item.bytes.length;
    after += item.output.length;
    done++;
  }
  const busy = loading || done + errors < items.size;
  $('count').textContent = items.size;
  $('zip').disabled = !done || busy;
  $('zip').title = `Download ${done} successful result${done === 1 ? '' : 's'}`;
  const change = before === after ? 'Same size' : `${size(Math.abs(before - after))} ${before > after ? 'saved' : 'larger'}`;
  const total = busy ? `${done} of ${items.size} ready` : done ? `${size(before)} → ${size(after)} · ${change}` : 'Nothing to download';
  $('total').textContent = errors ? `${total} · ${errors} failed` : total;
}
function select(item) {
  stopPress();
  selected?.row.querySelector('.select').removeAttribute('aria-current');
  selected = item;
  updateTotals();
  if (!selected) {
    clearImages();
    $('dropZone').prepend(press);
    $('chooseFilesBtn').focus({ preventScroll: true });
    return;
  }
  item.row.querySelector('.select').setAttribute('aria-current', 'true');
  setZoom('fit');
  setSplit(50);
  inspect();
  if (canvas.getBoundingClientRect().top < 0) $('inspector').scrollIntoView({ block: 'center' });
}
function discard(item) {
  items.delete(item);
  item.row.remove();
  URL.revokeObjectURL(item.original);
  if (item.url) URL.revokeObjectURL(item.url);
  if (item.previewOutUrl) URL.revokeObjectURL(item.previewOutUrl);
}
function remove(item) {
  const index = pending.indexOf(item);
  if (index !== -1) pending.splice(index, 1);
  discard(item);
  cancelObsolete();
  if (item === selected) select(items.values().next().value || null);
  else updateTotals();
}
$('clear').onclick = () => {
  session++;
  loading = 0;
  pending.length = 0;
  items.forEach(discard);
  cancelObsolete();
  select(null);
};

// The press closes as a job starts, releases on its result, never delays saving.
const working = $('working');
let releaseTimer, hideTimer, startTime, clock;
function stopPress() {
  clearInterval(clock);
  clearTimeout(releaseTimer);
  clearTimeout(hideTimer);
  if (working.classList.contains('released')) press.getAnimations({ subtree: true }).forEach(a => a.cancel());
  working.classList.remove('squeezing', 'released');
  working.hidden = true;
}
function startPress() {
  stopPress();
  $('eyes').style.transform = '';
  working.prepend(press);
  working.hidden = false;
  $('workingText').textContent = selected.error || selected.status;
  startTime = performance.now();
  $('runtime').textContent = '';
  if (!selected.error && !pending.includes(selected)) {
    const bytes = size(selected.bytes.length);
    $('runtime').textContent = bytes;
    clock = setInterval(() => {
      const seconds = ((performance.now() - startTime) / 1000).toFixed(1);
      $('runtime').textContent = `${bytes} · ${seconds} s`;
    }, 100);
    working.classList.add('squeezing');
  }
}
function celebrate() {
  const colors = ['#ff688a', '#704aff', '#ffbc00', '#20c9a0'];
  for (let i = 0; i < 10; i++) {
    const angle = Math.PI * i / 5;
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const star = document.createElementNS(svg.namespaceURI, 'use');
    svg.classList.add('burst');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('fill', colors[i % colors.length]);
    star.setAttribute('href', '#star');
    svg.append(star);
    $('delta').append(svg);
    const pos = n => `translate(${Math.cos(angle) * n}px,${Math.sin(angle) * n * .65}px)`;
    svg.animate([{ transform: pos(20) }, { transform: pos(68), opacity: 0 }], {
      duration: 280, easing: getComputedStyle(svg).getPropertyValue('--ease-out'),
    }).onfinish = () => svg.remove();
  }
}
function releasePress() {
  clearInterval(clock);
  if (working.hidden || reduced.matches || !working.classList.contains('squeezing')) return stopPress();
  const saved = selected.bytes.length - selected.output.length;
  $('workingText').textContent = saved > 0 ? `${size(saved)} saved!` : 'Ready';
  $('runtime').textContent = `${size(selected.bytes.length)} → ${size(selected.output.length)}`;
  if (saved > 0) {
    celebrate();
    // Roll the printed percentage, not the live text or its layout.
    const badge = $('delta');
    const roll = document.createElement('span');
    roll.className = 'roll';
    const reading = document.createElement('span');
    reading.textContent = badge.firstChild.data;
    reading.dataset.half = `−${(50 * saved / selected.bytes.length).toFixed(1)}%`;
    roll.append(reading);
    badge.firstChild.replaceWith(roll);
  }
  releaseTimer = setTimeout(() => {
    // Freeze the current stroke before springing back, even mid-cycle.
    const parts = [press.querySelector('.jaw'), press.querySelector('.squishy'), $('sparks')];
    const poses = Array.from(parts, part => getComputedStyle(part).transform);
    working.classList.replace('squeezing', 'released');
    parts.forEach((part, i) => {
      const overshoot = ['translateY(-7px)', 'scale(.94,1.08)', 'scale(1.13)'][i];
      part.animate([{ transform: poses[i] }, { transform: overshoot, offset: .6 },
        { transform: 'none' }], { duration: 280, easing: 'ease-out' });
    });
    hideTimer = setTimeout(stopPress, 320);
  }, Math.max(0, 220 - (performance.now() - startTime)));
}
reduced.addEventListener('change', () => {
  if (!reduced.matches) return;
  if (selected?.output) stopPress();
  $('eyes').style.transform = '';
  $('delta').querySelectorAll('.burst').forEach(star => star.remove());
});
$('dropZone').addEventListener('pointermove', e => {
  if (reduced.matches || e.pointerType !== 'mouse') return;
  const rect = press.getBoundingClientRect();
  const x = e.clientX - rect.x - rect.width / 2;
  const y = e.clientY - rect.y - rect.height / 2;
  const distance = Math.max(80, Math.hypot(x, y));
  $('eyes').style.transform = `translate(${x * 6 / distance}px,${y * 6 / distance}px)`;
});
$('dropZone').onpointerleave = () => { $('eyes').style.transform = ''; };

// Clip BOTH layers: a transparent pixel on the right must never reveal the input.
const divider = $('divider');
let split = 50;
let zoom = 'fit';
let panX = 0, panY = 0;
let drag = null;
let peekPointer = null;
let previewUrl;
const clamp = (n, min, max) => Math.min(max, Math.max(min, n));
function setSplit(value) {
  split = clamp(value, 0, 100);
  // Move two overflow windows across stationary proofs. The inner carrier
  // cancels the window translation independently of zoom and pan.
  const width = canvas.clientWidth;
  const x = width * split / 100;
  for (const [layer, offset] of [[$('original'), x - width], [$('result'), x]]) {
    layer.style.transform = `translate3d(${offset}px,0,0)`;
    if (layer.firstChild) layer.firstChild.style.transform = `translate3d(${-offset}px,0,0)`;
  }
  divider.style.transform = `translate3d(${x}px,0,0)`;
  divider.setAttribute('aria-valuenow', Math.round(split));
  divider.setAttribute('aria-valuetext', `${Math.round(split)}% original`);
}
function placeImages() {
  if (!selected?.width && zoom !== 'fit') return;
  const width = (selected?.width || 0) * (Number(zoom) || 0);
  const height = (selected?.height || 0) * (Number(zoom) || 0);
  const maxX = Math.max(0, (width - canvas.clientWidth) / 2);
  const maxY = Math.max(0, (height - canvas.clientHeight) / 2);
  panX = clamp(panX, -maxX, maxX);
  panY = clamp(panY, -maxY, maxY);
  // Snap zoomed origins to CSS pixels even for odd-width viewports.
  const left = Math.round((canvas.clientWidth - width) / 2 + panX);
  const top = Math.round((canvas.clientHeight - height) / 2 + panY);
  for (const img of canvas.querySelectorAll('img')) {
    img.style.width = zoom === 'fit' ? '' : `${width}px`;
    img.style.height = zoom === 'fit' ? '' : `${height}px`;
    img.style.inset = '0 auto auto 0';
    img.style.transform = zoom === 'fit' ? '' : `translate(${left}px,${top}px)`;
  }
}
function setZoom(value) {
  zoom = value;
  panX = panY = 0;
  canvas.classList.toggle('detail', zoom !== 'fit');
  document.querySelectorAll('[data-zoom]').forEach(btn => btn.setAttribute('aria-pressed', btn.dataset.zoom === zoom));
  placeImages();
}
for (const btn of document.querySelectorAll('[data-zoom]')) btn.onclick = () => setZoom(btn.dataset.zoom);
const swatches = document.querySelectorAll('[data-backdrop]');
for (const btn of swatches) btn.onclick = () => {
  for (const swatch of swatches) {
    canvas.classList.toggle(swatch.dataset.backdrop, btn === swatch);
    swatch.setAttribute('aria-pressed', btn === swatch);
  }
};
new ResizeObserver(() => { setSplit(split); placeImages(); }).observe(canvas);
function clearImages() {
  $('original').replaceChildren();
  $('result').replaceChildren();
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = null;
}
function updateMeta() {
  const it = selected;
  const dims = it.width ? `${it.width} × ${it.height} · ` : '';
  $('metadata').textContent = `${dims}${conversion(it)}${it.output ? ` · ${it.ms} ms` : ''}`;
}
function inspect() {
  const it = selected;
  canvas.classList.remove('tracking');
  drag = null;
  peek(false);
  clearImages();
  $('filename').textContent = $('filename').title = it.output ? it.outputName : it.name;
  updateMeta();
  $('delta').hidden = !it.output;
  $('save').disabled = $('peek').disabled = !it.output;
  divider.hidden = !it.output;
  $('before').textContent = `Original · ${size(it.bytes.length)}`;
  if (!it.output) return startPress();
  delta($('delta'), it);
  $('after').textContent = `Result · ${size(it.output.length)}`;
  // Fresh object URLs start both animations together; use SVG preview bytes for Android AVDs.
  previewUrl = it.origPreviewBytes ? imageUrl(it.origPreviewBytes, 'SVG') : imageUrl(it.bytes, it.fmt);
  const resultSrc = it.previewOutUrl || it.url;
  for (const [layer, src] of [['original', previewUrl], ['result', resultSrc]]) {
    const img = new Image();
    img.alt = layer === 'original' ? it.name : it.outputName;
    img.draggable = false;
    img.onerror = () => { img.remove(); notify('This browser can’t show the preview. You can still download the file.'); };
    img.src = src;
    const carrier = document.createElement('div');
    carrier.append(img);
    $(layer).append(carrier);
  }
  placeImages();
  setSplit(split);
  releasePress();
  if (document.activeElement.matches('.samples button,.select')) divider.focus({ preventScroll: true });
}
function track(e) {
  if (drag?.id !== e.pointerId) return;
  if (drag.pan) {
    panX = drag.panX + e.clientX - drag.x;
    panY = drag.panY + e.clientY - drag.y;
    placeImages();
  } else {
    const rect = canvas.getBoundingClientRect();
    setSplit((e.clientX - rect.left - drag.offset) / rect.width * 100);
  }
}
canvas.onpointerdown = e => {
  if (!selected?.output || drag || !e.isPrimary || e.button !== 0 || peekPointer !== null) return;
  stopPress();
  divider.focus({ preventScroll: true });
  canvas.setPointerCapture(e.pointerId);
  const offset = divider.contains(e.target) ? e.clientX - canvas.getBoundingClientRect().left - canvas.clientWidth * split / 100 : 0;
  canvas.classList.add('tracking');
  drag = { offset, id: e.pointerId, pan: zoom !== 'fit' && !divider.contains(e.target), x: e.clientX, y: e.clientY, panX, panY, split };
  track(e);
};
canvas.onpointermove = track;
canvas.onpointerup = canvas.onpointercancel = canvas.onlostpointercapture = e => {
  if (drag?.id !== e.pointerId) return;
  if (e.type === 'pointercancel') {
    setSplit(drag.split);
    ({ panX, panY } = drag);
    placeImages();
  }
  canvas.classList.remove('tracking');
  drag = null;
};
function peek(on) {
  if (on) stopPress();
  else peekPointer = null;
  canvas.classList.toggle('peeking', on);
  $('peek').setAttribute('aria-pressed', on);
}
$('peek').onpointerdown = e => {
  if (!selected?.output || !e.isPrimary || e.button !== 0 || peekPointer !== null || drag) return;
  peekPointer = e.pointerId;
  $('peek').setPointerCapture(e.pointerId);
  peek(true);
};
$('peek').onpointerup = $('peek').onpointercancel = $('peek').onlostpointercapture = e => {
  if (peekPointer === e.pointerId) peek(false);
};
window.addEventListener('keydown', e => {
  if (!selected?.output || e.altKey || e.ctrlKey || e.metaKey || ($('help').hidePopover && $('help').matches(':popover-open'))) return;
  if (e.target.closest('button:not(#peek),input,textarea,select,[contenteditable]')) return;
  if (e.code === 'Space') {
    e.preventDefault();
    peek(true);
    return;
  }
  const step = e.shiftKey ? 10 : 2;
  if (e.key === 'ArrowLeft') setSplit(split - step);
  else if (e.key === 'ArrowRight') setSplit(split + step);
  else if (e.target === divider && e.key === 'Home') setSplit(0);
  else if (e.target === divider && e.key === 'End') setSplit(100);
  else return;
  stopPress();
  e.preventDefault();
});
window.addEventListener('keyup', e => { if (e.code === 'Space') peek(false); });
window.addEventListener('blur', () => { peek(false); canvas.classList.remove('tracking'); drag = null; });

function download(url, name) {
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
}
$('save').onclick = () => download(selected.url, selected.outputName);
$('zip').onclick = () => {
  const used = new Set();
  const entries = [];
  for (const item of items) {
    if (!item.output) continue;
    let name = item.outputName;
    for (let n = 2; used.has(name.toLowerCase()); n++) {
      name = item.outputName.replace(/(\.[^.]+)$/, `-${n}$1`);
    }
    used.add(name.toLowerCase());
    entries.push({ name, bytes: item.output });
  }
  if (entries.length > 65535 || entries.reduce((sum, entry) => sum + entry.bytes.length + 76 + 8 * entry.name.length, 22) >= 2 ** 32) {
    return notify('These files won’t fit in one ZIP. Download in smaller batches.');
  }
  try {
    const url = URL.createObjectURL(buildZip(entries));
    download(url, `skissa-${entries.length}.zip`);
    setTimeout(() => URL.revokeObjectURL(url), 30000);
  } catch { notify('Skissa couldn’t pack the ZIP. Try fewer files.'); }
};
$('themeBtn').onclick = () => window.__skissaTheme?.toggle();

rerun();
const poolSize = Math.min(6, Math.max(2, navigator.hardwareConcurrency || 4));
for (let i = 0; i < poolSize; i++) startWorker();
