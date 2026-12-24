'use strict';
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// ---------------------------------------------------------------- helpers
const $ = (s, r = document) => r.querySelector(s);
const ESC = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const esc = s => {
  s = String(s ?? '');
  return /[&<>"']/.test(s) ? s.replace(/[&<>"']/g, c => ESC[c]) : s;
};
const ic = (n, c = '') => `<svg class="ic ${c}" viewBox="0 0 24 24"><use href="#i-${n}"/></svg>`;
const low = p => p.toLowerCase();
const DAY = 86400, MB = 1024 ** 2, GB = 1024 ** 3;
const RING = 364.42;
const PAL = ['#0a84ff', '#bf5af2', '#ff375f', '#ff9f0a', '#30d158', '#64d2ff', '#5e5ce6', '#ffd60a'];
const UNITS = ['KB', 'MB', 'GB', 'TB'];

function fmtSize(b) {
  if (!b || b < 0) return '0 B';
  // 1 GB is 1000³ bytes on macOS (like Finder) and 1024³ on Windows (like Explorer).
  const k = OS.name === 'macos' ? 1000 : 1024;
  if (b < k) return b + ' B';
  let v = b / k, i = 0;
  while (v >= k && i < 3) { v /= k; i++; }
  return NF[v >= 100 ? 0 : v >= 10 ? 1 : i >= 2 ? 2 : 1].format(v) + ' ' + UNITS[i];
}
const ageDays = ts => (Date.now() / 1000 - ts) / DAY;
function fmtAge(ts) {
  if (!ts) return '';
  const d = ageDays(ts);
  if (d < 1) return t('today');
  if (d < 2) return t('yesterday');
  if (d < 60) return t('{n} days ago', { n: Math.floor(d) });
  if (d < 730) return t('{n} months ago', { n: Math.floor(d / 30.44) });
  return t('{n} years ago', { n: Math.floor(d / 365.25) });
}
const fmtDate = ts => ts ? df.format(new Date(ts * 1000)) : '';
const ageCls = ts => !ts ? '' : ageDays(ts) > 365 ? 'very' : ageDays(ts) > 90 ? 'old' : '';
function fmtDur(ms) {
  const s = ms / 1000;
  if (s < 60) return t('{n} s', { n: s < 10 ? NF[1].format(s) : Math.round(s) });
  return t('{m} min {s} s', { m: Math.floor(s / 60), s: Math.round(s % 60) });
}
const heat = freePct => freePct < 5 ? 'hot' : freePct < 15 ? 'warm' : '';

let toastTimer;
function toast(msg, err = false) {
  const el = $('#toast');
  el.textContent = String(msg);
  el.className = 'show' + (err ? ' err' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), err ? 6500 : 3200);
}

// ---------------------------------------------------------------- operating system
// Filled in at start-up. `start`: where to look for the first separator after the root ("c:\" or "/").
const OS = { name: 'windows', sep: '\\', start: 3 };
const isMac = () => OS.name === 'macos';
const dname = d => !d ? '' : OS.name === 'windows' ? t('Drive {name}', { name: d.name }) : d.name;
const binName = () => isMac() ? t('Trash') : t('Recycle Bin');
const trimSep = p => low(p).replace(/[\\/]+$/, '');
const sameRoot = (a, b) => trimSep(a) === trimSep(b);
/** The drive that holds a path: the one with the longest matching root. */
function driveFor(path) {
  const lp = trimSep(path) + OS.sep;
  let best = null;
  for (const d of S.init.drives) {
    const r = trimSep(d.root) + OS.sep;
    if (lp.startsWith(r) && (!best || d.root.length > best.root.length)) best = d;
  }
  return best;
}
const isVolumeRoot = p => S.init.drives.some(d => sameRoot(d.root, p));
const volLabel = p => dname(driveFor(p)) || p;
const volRoot = p => (driveFor(p) || {}).root || p;

// ---------------------------------------------------------------- state
const S = { init: null, root: null, sum: null, screen: 'home', tab: 'suggest', sel: new Map(), selVer: 0, mode: localStorage.getItem('mode') || 'trash', del: null };

const V = {
  suggest: { label: 'Suggestions', icon: 'spark', rowH: 52 },
  map: { label: 'Space map', icon: 'map', rowH: 30, path: '', trail: [], by: 'folder' },
  stale: { label: 'Unused', icon: 'clock', rowH: 48, f: { min: GB, days: 30, appdata: false } },
  tree: { label: 'All folders', icon: 'tree', rowH: 30 },
  big: { label: 'Largest files', icon: 'doc', rowH: 48, f: { kind: 'all', days: 0 } },
  apps: { label: 'Apps', icon: 'app', rowH: 52 },
};
const TABS = Object.keys(V);
function resetViews() {
  for (const v of Object.values(V)) { v.nodes = []; v.flat = []; v.loaded = false; v.total = 0; }
  V.map.path = '';
  V.map.root = null;
}
resetViews();
const cur = () => V[S.tab];

function setBar(title, sub = '') {
  $('#bar-t').textContent = title;
  $('#bar-s').textContent = sub;
}

function showScreen(name) {
  S.screen = name;
  for (const id of ['home', 'scanning', 'result']) $('#' + id).classList.toggle('on', id === name);
  $('#btn-rescan').hidden = name !== 'result';
  $('#btn-settings').classList.toggle('dim', name === 'scanning');
  $('#row-custom').classList.toggle('on', name === 'home');
  if (name !== 'result') $('#bar').classList.remove('scrolled');
  if (name === 'home') setBar('Piaz Sweep', t('Pick a drive or folder to scan'));
  renderTabs();
  updateBasket();
}

// ---------------------------------------------------------------- drives
function renderDrives() {
  const curRoot = S.sum && S.sum.is_drive ? S.sum.root : null;
  const rows = [], tiles = [];
  for (const d of S.init.drives) {
    const pct = d.total ? (d.total - d.free) / d.total * 100 : 0;
    const cls = heat(100 - pct), name = esc(dname(d)), root = esc(d.root);
    const isCur = curRoot != null && sameRoot(curRoot, d.root);
    const sub = [d.label, d.fs, fmtSize(d.total)].filter(Boolean).map(esc).join(' · ');
    rows.push(`<button class="srow drive ${isCur ? 'current' : ''}" data-root="${root}" title="${isCur ? t('Showing now') : t('Scan {name}', { name })}">${ic('disk')}
      <div class="sr-col"><div class="sr-line"><span class="sr-t">${name}</span><span class="sr-b">${t('{size} free', { size: fmtSize(d.free) })}</span></div>
      <div class="cap"><i class="${cls}" style="width:${pct.toFixed(1)}%"></i></div></div></button>`);
    tiles.push(`<button class="tile" data-root="${root}">
      <div class="tile-top"><div class="tile-glyph">${ic('disk')}</div>
        <div style="min-width:0"><div class="tile-name">${name}</div><div class="tile-sub">${sub}</div></div>
        <span class="tile-go">${t('Scan')}</span></div>
      <div class="cap"><i class="${cls}" style="width:${pct.toFixed(1)}%"></i></div>
      <div class="tile-foot"><span class="${cls === 'hot' ? 'hot' : ''}">${t('{size} free', { size: `<b>${fmtSize(d.free)}</b>` })}</span><span>${t('{pct}% used', { pct: Math.round(pct) })}</span></div>
    </button>`);
  }
  $('#drive-list').innerHTML = rows.join('');
  $('#drives').innerHTML = tiles.join('');
}
async function refreshDrives() {
  S.init = await invoke('init', { lang: S.init.lang });
  renderDrives();
}
function pickRoot(root) {
  if (S.screen === 'scanning') return;
  if (S.sum && sameRoot(S.sum.root, root)) return showResult();
  startScan(root);
}

// ---------------------------------------------------------------- scanning
async function startScan(root) {
  S.root = root;
  S.sum = null;
  S.sel.clear();
  S.selVer++;
  resetViews();
  $('#views').hidden = true;
  $('#bin').hidden = true;
  $('#scaninfo').hidden = true;
  const whole = isVolumeRoot(root);
  $('#sc-root').textContent = whole ? volLabel(root) : root;
  $('#sc-files').textContent = '0';
  $('#sc-dirs').textContent = '0';
  $('#sc-bytes').textContent = '0 GB';
  $('#sc-time').textContent = fmtDur(0);
  $('#sc-pct').textContent = '0';
  $('#sc-arc').style.strokeDashoffset = RING;
  $('#sc-cur').textContent = '';
  $('#sc-ring').classList.toggle('indet', !whole);
  S.scanDrive = whole ? driveFor(root) : null;
  setBar(t('Scanning'), root);
  renderDrives();
  showScreen('scanning');
  try {
    await invoke('start_scan', { path: root });
  } catch (e) {
    toast(e, true);
    showScreen('home');
  }
}

listen('scan-progress', e => {
  const p = e.payload;
  $('#sc-files').textContent = nf.format(p.files);
  $('#sc-dirs').textContent = nf.format(p.dirs);
  $('#sc-bytes').textContent = fmtSize(p.bytes);
  $('#sc-time').textContent = fmtDur(p.elapsed_ms);
  $('#sc-cur').textContent = p.current;
  const d = S.scanDrive;
  if (d) {
    const frac = Math.min(0.99, p.bytes / Math.max(1, d.total - d.free));
    $('#sc-arc').style.strokeDashoffset = RING * (1 - frac);
    $('#sc-pct').textContent = Math.floor(frac * 100);
  }
});

listen('scan-done', async e => {
  S.sum = e.payload;
  S.root = S.sum.root;
  S.tab = 'suggest';
  syncDriveFromSummary();
  renderScanInfo();
  refreshBin();
  $('#views').hidden = false;
  showScreen('result');
  await openTab('suggest');
  if (S.init.perf_root) perfRun();
});

listen('scan-error', e => {
  toast(e.payload, e.payload !== t('Scan cancelled'));
  refreshDrives();
  showScreen('home');
});

/** Updates the scanned drive's figures in the sidebar without asking the system again. */
function syncDriveFromSummary() {
  const s = S.sum, d = driveFor(s.root);
  if (d) { d.free = s.free; d.total = s.total; }
  renderDrives();
}

function renderScanInfo() {
  const s = S.sum;
  let h = t('Scanned {files} files and {folders} folders in {time}.', { files: `<b>${nf.format(s.files)}</b>`, folders: `<b>${nf.format(s.dirs)}</b>`, time: `<b>${fmtDur(s.elapsed_ms)}</b>` });
  const gap = s.is_drive ? s.total - s.free - s.size : 0;
  const why = isMac()
    ? t('Allow Full Disk Access for Piaz Sweep in System Settings → Privacy & Security to see everything.')
    : S.init.admin ? t('Restore points and private system data.') : t('Administrator rights are needed to see it.');
  if (gap > 2 * GB) h += ` <span class="w">${t('{size} could not be read.', { size: fmtSize(gap) })}</span> ${why}`;
  else if (s.denied && !S.init.admin) h += ` <span class="w">${tn(s.denied, '{n} folder could not be read.', '{n} folders could not be read.')}</span> ${why}`;
  const el = $('#scaninfo');
  el.innerHTML = h;
  el.hidden = false;
}

async function refreshSummary() {
  S.sum = await invoke('summary');
  syncDriveFromSummary();
  renderScanInfo();
}

async function refreshBin() {
  const root = volRoot(S.root);
  const b = await invoke('recycle', { root });
  const el = $('#bin');
  el.hidden = !b.items;
  if (!b.items) return;
  el.innerHTML = `${tn(b.items, 'The {bin} of {drive} holds {size} in {n} item.', 'The {bin} of {drive} holds {size} in {n} items.', { bin: binName(), drive: esc(volLabel(root)), size: `<b>${fmtSize(b.bytes)}</b>` })}
    <button class="btn" id="bin-empty">${ic('trash')}${t('Empty {bin}', { bin: binName() })}</button>`;
  $('#bin-empty').onclick = confirmEmptyBin;
}

function confirmEmptyBin() {
  const root = volRoot(S.root);
  modal(`<h2>${t('Empty the {bin} of {drive}?', { bin: binName(), drive: esc(volLabel(root)) })}</h2>
    <p>${t('Everything in it will be deleted for good and cannot be recovered.')}</p>
    <div class="mfoot"><button class="btn" data-x="close">${t('Cancel')}</button><button class="btn danger" data-x="ok">${t('Empty {bin}', { bin: binName() })}</button></div>`,
  {
    narrow: true,
    on: {
      ok: async () => {
        closeModal();
        const before = S.sum.free;
        await invoke('empty_recycle', { root });
        await refreshSummary();
        refreshBin();
        V.tree.loaded = false;
        V.map.loaded = false;
        if ((S.tab === 'tree' || S.tab === 'map') && S.screen === 'result') openTab(S.tab);
        else if (S.screen === 'result') renderHead();
        toast(t('Emptied, {size} more free space', { size: fmtSize(Math.max(0, S.sum.free - before)) }));
      },
    },
  });
}

// ---------------------------------------------------------------- data of each tab
const itemNode = (r, parent) => ({ type: 'item', row: r, size: r.size, parent, kids: null, open: false, lazy: r.expandable && r.id != null, lp: low(r.path) });
function groupNode(g) {
  const n = { type: 'group', g, size: g.total, parent: null, open: false, kids: null };
  n.kids = g.items.map(r => itemNode(r, n));
  n.pickable = n.kids.filter(k => k.row.prot < 2 && k.row.kind !== 'rest');
  return n;
}
const safeGroups = () => V.suggest.nodes.filter(n => n.g.risk === 0);
const sumSafe = () => safeGroups().reduce((a, n) => a + n.size, 0);

async function loadView(name) {
  const v = V[name];
  if (name === 'suggest') {
    v.nodes = (await invoke('suggestions')).map(groupNode);
    v.total = sumSafe();
    v.emptyText = t('Nothing to suggest here. Try the tabs “Unused” or “All folders”.');
  } else if (name === 'stale') {
    v.nodes = (await invoke('stale', v.f)).map(r => itemNode(r, null));
    v.emptyText = t('Nothing matches. Try a smaller size or a shorter time.');
  } else if (name === 'tree') {
    v.nodes = (await invoke('children', { id: 0 })).map(r => itemNode(r, null));
  } else if (name === 'big') {
    v.nodes = (await invoke('big_files', v.f)).map(r => itemNode(r, null));
    v.emptyText = t('No file matches the filter.');
  } else if (name === 'apps') {
    v.nodes = (await invoke('apps')).map(groupNode);
  }
  v.loaded = true;
}

function renderTabs() {
  const mod = isMac() ? '⌘' : 'Ctrl+';
  $('#tabs').innerHTML = TABS.map((k, i) => {
    const v = V[k];
    const badge = k === 'suggest' && v.total ? `<span class="sr-b">${fmtSize(v.total)}</span>` : '';
    return `<button class="srow ${S.screen === 'result' && k === S.tab ? 'on' : ''}" data-tab="${k}" title="${t(v.label)} (${mod}${i + 1})">${ic(v.icon)}<span class="sr-t">${t(v.label)}</span>${badge}</button>`;
  }).join('');
}

function barForTab() {
  const v = cur(), s = S.sum;
  const where = s.is_drive ? volLabel(s.root) : s.root;
  let sub = where;
  if (v.loaded) {
    if (S.tab === 'suggest') sub = `${where} · ${tn(v.nodes.filter(n => n.g.risk < 2).length, '{n} group', '{n} groups')}`;
    else if (S.tab === 'stale') sub = `${tn(v.nodes.length, '{n} item', '{n} items')} · ${fmtSize(v.nodes.reduce((a, n) => a + n.size, 0))}`;
    else if (S.tab === 'tree' || S.tab === 'map') sub = `${s.root} · ${fmtSize(s.size)}`;
    else if (S.tab === 'big') sub = tn(v.nodes.length, '{n} file of 16 MB or more', '{n} files of 16 MB or more');
    else sub = tn(v.nodes.length, '{n} app', '{n} apps');
  }
  setBar(t(v.label), sub);
}

async function showResult() {
  showScreen('result');
  await openTab(S.tab);
}

async function openTab(name, animate = true) {
  S.tab = name;
  const v = V[name];
  document.documentElement.style.setProperty('--rh', v.rowH + 'px');
  renderTabs();
  barForTab();
  const list = $('#list'), isMap = name === 'map';
  list.hidden = isMap;
  $('#map').hidden = !isMap;
  if (isMap) return openMap(animate);
  if (!v.loaded) {
    renderHead();
    v.flat = [];
    $('#spacer').style.height = '0px';
    $('#rows').innerHTML = '';
    drawn.a = -1;
    $('#empty').hidden = false;
    $('#empty').textContent = t('Loading…');
    try {
      await loadView(name);
    } catch (e) {
      toast(e, true);
      return;
    }
    if (S.tab !== name) return;
    renderTabs();
    barForTab();
  }
  renderHead();
  list.scrollTop = 0;
  reflow();
  if (animate) list.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 170, easing: 'ease-out' });
}

const select = (key, opts, val) =>
  `<select data-f="${key}">${opts.map(([v, l]) => `<option value="${v}" ${String(v) === String(val) ? 'selected' : ''}>${l}</option>`).join('')}</select>`;

function storageHtml() {
  const s = S.sum;
  const top = s.top.filter(r => r.kind !== 'rest').slice(0, 6);
  const used = s.is_drive ? s.total - s.free : s.size;
  const seg = top.map((r, i) => ({ name: r.name, size: r.size, color: PAL[i], path: r.kind === 'dir' ? r.path : null }));
  const other = used - top.reduce((a, r) => a + r.size, 0);
  if (other > used * 0.004) seg.push({ name: t('Everything else'), size: other, color: '#8e8e93', path: null });
  V.suggest.ov = seg;
  const bar = seg.map((x, i) => `<i style="flex:${Math.max(1, Math.round(x.size / MB))} 1 0;background:${x.color}" ${x.path ? `data-go="${i}"` : ''} title="${esc(x.name)} · ${fmtSize(x.size)}"></i>`).join('') +
    (s.is_drive ? `<i class="free" style="flex:${Math.max(1, Math.round(s.free / MB))} 1 0"></i>` : '');
  const leg = seg.map((x, i) => `<button ${x.path ? `data-go="${i}" title="${t('Show in All folders')}"` : 'disabled'}><i style="background:${x.color}"></i>${esc(x.name)} <b>${fmtSize(x.size)}</b></button>`).join('');
  const title = s.is_drive
    ? `<span>${t('{used} of {total} used on {drive}', { drive: esc(volLabel(s.root)), used: `<b>${fmtSize(used)}</b>`, total: fmtSize(s.total) })}</span><span>${t('{size} free', { size: `<b>${fmtSize(s.free)}</b>` })}</span>`
    : `<span>${esc(s.root)}</span><span><b>${fmtSize(s.size)}</b></span>`;
  return `<div class="st-title">${title}</div><div class="st-bar">${bar}</div><div class="st-leg">${leg}</div>`;
}

function renderHead() {
  const v = cur();
  let h = '';
  if (S.tab === 'suggest') {
    if (v.loaded) {
      const [num, unit] = fmtSize(v.total).split(' ');
      const n = safeGroups().length;
      h = `<div class="hero"><div>
          <div class="hero-num"><b>${num}</b><span>${unit}</span></div>
          <div class="hero-cap">${n ? tn(n, 'safe to delete, in {n} group', 'safe to delete, in {n} groups') : t('nothing that is safe to delete')}</div>
          <button class="btn lg" id="pick-safe" ${n ? '' : 'disabled'}></button>
        </div><div>${storageHtml()}</div></div>`;
    }
  } else if (S.tab === 'stale') {
    h = `<p>${t('Large folders and files in which nothing has changed for the time you pick. Installed programs rarely change even when you use them, so look at the name before deleting.')}</p>
      <div class="filters">
        <label>${t('Larger than')} ${select('min', [[100 * MB, '100 MB'], [500 * MB, '500 MB'], [GB, '1 GB'], [5 * GB, '5 GB'], [20 * GB, '20 GB']], v.f.min)}</label>
        <label>${t('Unchanged for')} ${select('days', [[30, t('1 month')], [90, t('3 months')], [180, t('6 months')], [365, t('1 year')], [730, t('2 years')]], v.f.days)}</label>
        <label class="sw"><input type="checkbox" data-f="appdata" ${v.f.appdata ? 'checked' : ''}><i></i>${t('Include app data ({folder})', { folder: isMac() ? 'Library' : 'AppData' })}</label>
      </div>`;
  } else if (S.tab === 'tree') {
    h = `<p>${t('Click a folder to open it; the largest comes first. Sizes are what you get back by deleting that item alone. Items with a lock belong to the system and cannot be deleted here.')}</p>`;
  } else if (S.tab === 'big') {
    h = `<p>${t('Single files across the whole drive, largest first.')}</p>
      <div class="filters">
        <label>${t('Kind')} ${select('kind', [['all', t('All')], ['media', t('Video, audio, graphics')], ['pack', t('Archives and installers')], ['disk', t('Virtual disks and images')], ['model', t('AI models')], ['other', t('Other')]], v.f.kind)}</label>
        <label>${t('Unchanged for')} ${select('days', [[0, t('Any time')], [30, t('1 month')], [180, t('6 months')], [365, t('1 year')], [730, t('2 years')]], v.f.days)}</label>
      </div>`;
  } else if (isMac()) {
    h = `<p>${t('Space per app, added up over Applications and Library. Deleting an .app file uninstalls it; its data in Library stays and is listed here. Good for clearing what removed or unused apps left behind.')}</p>`;
  } else {
    h = `<p>${t('Space per app, added up over Program Files, ProgramData and AppData. To uninstall an app, use Settings → Apps in Windows. Good for clearing what removed or unused apps left behind.')}</p>`;
  }
  $('#head').innerHTML = h;
  syncPickSafe();
}

$('#head').addEventListener('change', e => {
  const k = e.target.dataset.f;
  if (!k) return;
  const v = cur();
  v.f[k] = e.target.type === 'checkbox' ? e.target.checked : k === 'kind' ? e.target.value : Number(e.target.value);
  v.loaded = false;
  openTab(S.tab, false);
});
$('#head').addEventListener('click', e => {
  if (e.target.closest('#pick-safe')) return pickSafe();
  const i = e.target.closest('[data-go]')?.dataset.go;
  const seg = i != null && V.suggest.ov && V.suggest.ov[+i];
  if (seg && seg.path) gotoTree(seg.path);
});

async function gotoTree(path) {
  await openTab('tree');
  const v = V.tree;
  const n = v.nodes.find(x => x.lp === low(path));
  if (!n) return;
  if (!n.open) await toggleOpen(n);
  $('#list').scrollTop = Math.max(0, v.flat.indexOf(n) * v.rowH + view.off - 90);
}

// ---------------------------------------------------------------- the list (draws only what is visible)
// Only the rows around the visible part exist in the DOM. While scrolling they are rebuilt only when
// the visible part crosses a mark every CHUNK rows; for all other frames the browser just moves them
// and no script builds a row.
const CHUNK = 6, OVER = 10;
const view = { off: 0, h: 0 };
const drawn = { a: -1, b: -1, v: null };

/** Measures position and height of the list again. Only call when the layout really changed. */
function measure() {
  view.off = $('#spacer').offsetTop;
  view.h = $('#list').clientHeight;
}

function reflow() {
  const v = cur();
  const flat = v.flat = [];
  const walk = (arr, d, inCard) => {
    for (const n of arr) {
      n.depth = d;
      n.card = n.type === 'group' ? 'grp' : inCard ? 'sub' : 'flat';
      flat.push(n);
      if (n.type === 'group' && n.kmax == null) n.kmax = n.kids.reduce((m, k) => Math.max(m, k.size), 0);
      if (n.open && n.kids) walk(n.kids, d + 1, inCard || n.type === 'group');
    }
  };
  walk(v.nodes, 0, false);
  for (let i = 0; i < flat.length; i++) {
    flat[i].last = flat[i].card === 'sub' && (i + 1 === flat.length || flat[i + 1].card !== 'sub');
  }
  v.max = v.nodes.reduce((m, n) => Math.max(m, n.size), 0);
  $('#spacer').style.height = flat.length * v.rowH + 'px';
  $('#empty').hidden = flat.length > 0;
  $('#empty').textContent = v.emptyText || t('Nothing here.');
  measure();
  draw();
}

/** `force = false`: called while scrolling, does nothing if the same rows are still needed. */
function draw(force = true) {
  const v = cur();
  const first = Math.floor(($('#list').scrollTop - view.off) / v.rowH);
  const a = Math.max(0, Math.floor((first - OVER) / CHUNK) * CHUNK);
  const b = Math.min(v.flat.length, a + Math.ceil(view.h / v.rowH) + 2 * OVER + CHUNK);
  if (!force && drawn.v === v && drawn.a === a && drawn.b === b) return;
  drawn.v = v; drawn.a = a; drawn.b = b;
  const two = v.rowH > 40, flat = v.flat;
  let h = '';
  for (let i = a; i < b; i++) h += rowHtml(flat[i], i, v, two);
  const el = $('#rows');
  el.style.transform = `translateY(${a * v.rowH}px)`;
  el.innerHTML = h;
}
let raf = 0;
$('#list').addEventListener('scroll', () => {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    $('#bar').classList.toggle('scrolled', $('#list').scrollTop > 2);
    draw(false);
  });
}, { passive: true });
window.addEventListener('resize', () => {
  if (S.screen !== 'result') return;
  if (S.tab === 'map') return drawMap(true);
  measure();
  draw();
});

const RISK = [['ok', 'Safe'], ['warn', 'Think first'], ['', 'View only']];
const riskTag = i => `<span class="tag ${RISK[i][0]}">${t(RISK[i][1])}</span>`;

function rowHtml(n, i, v, two) {
  if (n.type === 'group') {
    const g = n.g, st = groupState(n);
    return `<div class="row grp${n.open ? ' open' : ''}" data-i="${i}"><i class="chk ${st}" data-a="gsel"></i><div class="main" data-a="open"><i class="gi chev${n.open ? ' open' : ''}"></i><div class="tx"><div class="t"><span class="nm">${esc(g.title)}</span>${S.tab === 'suggest' ? riskTag(g.risk) : ''}<span class="cntp">${tn(n.kids.length, '{n} item', '{n} items')}</span></div><div class="s">${esc(g.desc)}</div></div></div><div class="mid">${g.aged ? `<button class="mini" data-a="gold" title="${t('Tick the items that have not changed for more than 30 days')}">${t('Select items older than 30 days')}</button>` : ''}</div><div class="sz"><b>${n.fs ??= fmtSize(n.size)}</b></div><span></span></div>`;
  }
  const r = n.row, st = selState(n);
  const canOpen = n.lazy || (n.kids && n.kids.length);
  const base = n.parent ? (n.parent.type === 'group' ? n.parent.kmax : n.parent.size) : S.tab === 'tree' ? S.sum.size : v.max;
  const pct = base > 0 ? Math.min(100, n.size / base * 100) : 0;
  // The text of a row does not change between draws, so it is built once per node.
  if (n.tx == null) {
    let tags = '';
    if (r.tag) tags += `<span class="tag">${esc(r.tag)}</span>`;
    if (r.prot === 1) tags += `<span class="tag warn" title="${esc(r.why)}">${t('Think first')}</span>`;
    if (r.denied) tags += `<span class="tag bad" title="${t('Permission is missing, so its contents could not be counted.')}">${t('Not readable')}</span>`;
    if (r.kind === 'file' && r.hard) {
      tags += `<span class="tag hl" title="${t('This file has a hard link elsewhere. Deleting only this copy frees no space.')}"><i class="gi link"></i>${t('hard link')}</span>`;
    } else if (r.hard > 50 * MB && r.hard > r.size * 0.05) {
      tags += `<span class="tag hl" title="${t('Another {size} is shared with other places through hard links and is not part of the size shown.', { size: fmtSize(r.hard) })}"><i class="gi link"></i>${fmtSize(r.hard)}</span>`;
    }
    n.tx = `<div class="t"><span class="nm">${esc(r.name)}</span>${tags}</div>`;
    n.sub = `<div class="s">${esc(r.prot === 2 && r.why ? r.why : r.path + (r.why ? ' · ' + r.why : ''))}</div>`;
    n.tip = esc(r.path + (r.why ? '\n' + r.why : ''));
    n.age = `<div class="age ${ageCls(r.mtime)}">${fmtAge(r.mtime)}</div><div class="cnt">${r.kind === 'dir' && r.files ? nf.format(r.files) : ''}</div>`;
  }
  const chev = n.loading ? '<i class="spin"></i>' : `<i class="gi chev${canOpen ? '' : ' none'}${n.open ? ' open' : ''}"></i>`;
  return `<div class="row ${n.card}${n.last ? ' last' : ''} ${st}${r.prot === 2 ? ' locked' : ''}${n.fresh != null ? ' in" style="--i:' + n.fresh + ';' : '" style="'}--d:${n.depth}" data-i="${i}"><i class="chk ${st}" data-a="sel"></i><div class="main" data-a="open" title="${n.tip}">${chev}<i class="fi ${r.kind}"></i><div class="tx">${n.tx}${two ? n.sub : ''}</div></div>${n.age}<div class="sz"><b>${n.fs ??= fmtSize(n.size)}</b><i class="bar" style="--p:${pct.toFixed(1)}%"></i></div>${r.kind === 'rest' ? '<span></span>' : '<button class="act" data-a="reveal"></button>'}</div>`;
}

/** Marks rows that just appeared, so they come in staggered once, then clears the mark. */
function markFresh(kids) {
  const some = kids.slice(0, 14);
  some.forEach((k, i) => { k.fresh = i; });
  requestAnimationFrame(() => some.forEach(k => { delete k.fresh; }));
}

async function toggleOpen(n) {
  if (n.type === 'item' && !n.lazy && !(n.kids && n.kids.length)) return;
  if (!n.open && n.kids == null) {
    n.loading = true;
    draw();
    try {
      n.kids = (await invoke('children', { id: n.row.id })).map(r => itemNode(r, n));
    } catch (e) {
      toast(e, true);
      n.kids = [];
    }
    n.loading = false;
  }
  n.open = !n.open;
  if (n.open) markFresh(n.kids);
  reflow();
}

const rowsEl = $('#rows');
rowsEl.addEventListener('click', e => {
  const rowEl = e.target.closest('.row');
  if (!rowEl) return;
  const n = cur().flat[+rowEl.dataset.i];
  if (!n) return;
  const a = e.target.closest('[data-a]')?.dataset.a;
  if (a === 'sel') toggleSel(n);
  else if (a === 'gsel') toggleGroup(n);
  else if (a === 'gold') selectOld(n);
  else if (a === 'reveal') invoke('reveal', { path: n.row.path });
  else if (a === 'open') {
    if (n.type === 'group' || n.lazy || (n.kids && n.kids.length)) toggleOpen(n);
    else if (n.row.prot < 2 && n.row.kind !== 'rest') toggleSel(n);
  }
});
// The exact date and the button's name are only attached when the pointer gets there, not to every row.
rowsEl.addEventListener('mouseover', e => {
  const el = e.target;
  if (el.title) return;
  if (el.classList.contains('age')) {
    const n = cur().flat[+el.parentElement.dataset.i];
    if (n && n.row) el.title = fmtDate(n.row.mtime);
  } else if (el.classList.contains('act')) {
    el.title = isMac() ? t('Show in Finder') : t('Show in Explorer');
  }
});

// ---------------------------------------------------------------- space map
// The map is one canvas. `M.boxes` is its current layout, `M.hot` the box under the pointer and `M.sel`
// the one that was clicked, which the bar below describes and acts on.
const M = { boxes: [], hot: null, sel: null, w: 0, h: 0 };
const AGES = [30, 90, 365, 730, Infinity];
const canvas = $('#map-canvas'), cctx = canvas.getContext('2d');
const css = name => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const darkMode = matchMedia('(prefers-color-scheme: dark)');
darkMode.addEventListener('change', () => { if (S.tab === 'map' && S.screen === 'result') drawMap(); });

async function openMap(animate) {
  const v = V.map;
  if (!v.loaded) {
    try {
      v.root = await invoke('map', { path: v.path });
    } catch (e) {
      // The folder on show was deleted: go back to the whole scan.
      if (!v.path) return toast(e, true);
      v.path = '';
      return openMap(animate);
    }
    const lower = n => { n.lp = low(n.path); n.kids.forEach(lower); };
    lower(v.root);
    v.loaded = true;
    if (S.tab !== 'map') return;
  }
  M.sel = M.hot = null;
  barForTab();
  renderCrumbs();
  drawMap(true);
  if (animate) canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 170, easing: 'ease-out' });
}

/** Shows folder `path`; `from` is the box that was opened, so the view can grow out of it. */
async function zoomMap(path, from) {
  V.map.path = sameRoot(path, S.sum.root) ? '' : path;
  V.map.loaded = false;
  const { w, h } = M;
  await openMap(!from);
  if (from && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
    canvas.animate([
      { transformOrigin: '0 0', transform: `translate(${from.x}px, ${from.y}px) scale(${from.w / w}, ${from.h / h})`, opacity: 0.3 },
      { transformOrigin: '0 0', transform: 'none', opacity: 1 },
    ], { duration: 280, easing: 'cubic-bezier(0.23, 1, 0.32, 1)' });
  }
}

/** The folders from the scanned root down to the one on show: [name, path]. */
function mapTrail() {
  const root = S.sum.root, out = [[S.sum.is_drive ? volLabel(root) : root, root]];
  if (!V.map.path) return out;
  let at = root.replace(/[\\/]+$/, '');
  for (const part of V.map.path.slice(at.length).split(OS.sep).filter(Boolean)) {
    at += OS.sep + part;
    out.push([part, at]);
  }
  return out;
}

function renderCrumbs() {
  const trail = mapTrail(), v = V.map;
  $('#crumbs').innerHTML = trail.map(([name, path], i) =>
    `<button data-path="${esc(path)}" ${i === trail.length - 1 ? 'aria-current="page"' : ''}>${esc(name)}</button>`).join('<i class="gi chev"></i>');
  $('#map-by').dataset.v = v.by;
  for (const b of $('#map-by').children) b.classList.toggle('on', b.dataset.by === v.by);
  const labels = [t('1 month'), t('3 months'), t('1 year'), t('2 years')];
  $('#map-legend').innerHTML = v.by === 'age'
    ? `<span>${t('Unchanged for')}</span>` + AGES.map((_, i) => `<span><i style="background:${ageColor(i)}"></i>${i < 4 ? '< ' + labels[i] : t('longer')}</span>`).join('')
    : `<span><i style="background:${css('--map-lock')}"></i>${t('Protected')}</span>`;
}

const ageColor = i => css(`--map-age${i}`);

function drawMap(resize = false) {
  const root = V.map.root;
  if (!root) return;
  const dpr = devicePixelRatio || 1;
  if (resize) {
    // Not getBoundingClientRect: it would include the scale of a screen that is still coming in.
    M.w = canvas.parentElement.clientWidth;
    M.h = canvas.parentElement.clientHeight;
    canvas.width = M.w * dpr;
    canvas.height = M.h * dpr;
    canvas.style.width = M.w + 'px';
    canvas.style.height = M.h + 'px';
    M.boxes = layoutMap(root, M.w, M.h);
    const keep = b => b && (M.boxes.find(x => x.node === b.node) || null);
    M.sel = keep(M.sel);
    M.hot = null;
  }
  const c = cctx, dark = darkMode.matches, age = V.map.by === 'age';
  const now = Date.now() / 1000, ink = css('--map-ink'), lock = css('--map-lock'), accent = css('--accent'), page = css('--content');
  const ages = AGES.map((_, i) => ageColor(i));
  const family = getComputedStyle(document.body).fontFamily;
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  c.clearRect(0, 0, M.w, M.h);
  c.textBaseline = 'middle';
  for (const b of M.boxes) {
    const n = b.node, open = n.kids.length > 0 && b.w >= 26 && b.h >= 26;
    const x = b.x + 0.5, y = b.y + 0.5, w = Math.max(1, b.w - 1), h = Math.max(1, b.h - 1);
    const base = !open && n.prot === 2 ? lock
      : age ? ages[AGES.findIndex(d => !n.mtime || (now - n.mtime) / DAY < d)]
      : b.hue < 0 ? lock : PAL[b.hue % PAL.length];
    c.beginPath();
    c.roundRect(x, y, w, h, Math.min(5, w / 4, h / 4));
    // An opaque base first: nested translucent boxes would otherwise add up to mud.
    c.globalAlpha = 1;
    c.fillStyle = page;
    c.fill();
    c.globalAlpha = open ? (dark ? 0.16 : 0.13) + 0.05 * Math.min(b.depth, 3) : dark ? 0.55 : 0.42;
    c.fillStyle = base;
    c.fill();
    const picked = n.prot < 2 && (S.sel.has(n.lp) || hasAncestor(S.sel, n.lp));
    if (picked) {
      c.globalAlpha = 0.5;
      c.fillStyle = accent;
      c.fill();
    }
    c.globalAlpha = 1;
    if (S.sel.has(n.lp)) outline(c, x, y, w, h, accent, 2);
    if (w < 44 || h < 15) continue;
    c.fillStyle = ink;
    const text = (s, ty, weight, size, alpha) => {
      c.font = `${weight} ${size}px ${family}`;
      c.globalAlpha = alpha;
      c.fillText(clip(c, s, w - 12), x + 6, ty);
    };
    if (open) {
      if (b.head) text(`${n.name}  ${fmtSize(n.size)}`, y + b.head / 2 + 0.5, 600, 11, 0.85);
    } else {
      text(n.name, y + (h < 30 ? h / 2 : 11), 500, 11, 0.92);
      if (h >= 30) text(fmtSize(n.size), y + 25, 400, 10.5, 0.7);
    }
    c.globalAlpha = 1;
  }
  if (M.hot && M.hot !== M.sel) outline(c, M.hot.x + 0.5, M.hot.y + 0.5, M.hot.w - 1, M.hot.h - 1, ink, 1.5);
  if (M.sel) outline(c, M.sel.x + 1, M.sel.y + 1, M.sel.w - 2, M.sel.h - 2, ink, 2.5);
  renderMapInfo();
}

function outline(c, x, y, w, h, color, width) {
  c.beginPath();
  c.roundRect(x, y, Math.max(1, w), Math.max(1, h), Math.min(5, w / 4, h / 4));
  c.strokeStyle = color;
  c.lineWidth = width;
  c.stroke();
}

/** Shortens a text with an ellipsis until it fits. */
function clip(c, s, max) {
  if (c.measureText(s).width <= max) return s;
  let lo = 0, hi = s.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (c.measureText(s.slice(0, mid) + '…').width <= max) lo = mid;
    else hi = mid - 1;
  }
  return lo ? s.slice(0, lo) + '…' : '';
}

/** The bar below the map: what the box is, and what can be done with it. */
function renderMapInfo() {
  const b = M.hot || M.sel, el = $('#map-info');
  if (!b) {
    el.innerHTML = `<span class="mi-hint">${t('The bigger the box, the more space it takes. Click a box to choose it, double-click a folder to open it.')}</span>`;
    return;
  }
  const n = b.node, st = selState({ row: n, lp: n.lp });
  const sub = [fmtSize(n.size), n.mtime ? t('changed {when}', { when: fmtAge(n.mtime) }) : '', n.why].filter(Boolean).join(' · ');
  const pick = st === 'on' ? t('Deselect') : t('Select');
  // The buttons belong to the chosen box; while the pointer rests on another one they would mislead.
  const acts = b === M.sel
    ? `${n.kids.length ? `<button class="btn" data-m="open">${t('Open')}</button>` : ''}<button class="btn" data-m="reveal">${isMac() ? t('Show in Finder') : t('Show in Explorer')}</button><button class="btn ${st === 'on' ? '' : 'primary'}" data-m="pick" ${st === 'lock' || st === 'cov' ? 'disabled' : ''}>${pick}</button>`
    : '';
  el.innerHTML = `<i class="fi ${n.kind}"></i><div class="mi-t"><div><b>${esc(n.name || n.path)}</b> <span>${esc(sub)}</span></div><small>${esc(n.path)}</small></div>${acts}`;
}

canvas.addEventListener('pointermove', e => {
  const b = boxAt(M.boxes, e.offsetX, e.offsetY);
  if (b === M.hot) return;
  M.hot = b;
  drawMap();
});
canvas.addEventListener('pointerleave', () => { M.hot = null; drawMap(); });
canvas.addEventListener('click', e => {
  M.sel = boxAt(M.boxes, e.offsetX, e.offsetY);
  drawMap();
});
canvas.addEventListener('dblclick', e => {
  let b = boxAt(M.boxes, e.offsetX, e.offsetY);
  // A file has nothing inside: open the folder that holds it.
  while (b && !b.node.kids.length) b = b.parent;
  if (b) zoomMap(b.node.path, b);
});
$('#map-info').addEventListener('click', e => {
  const a = e.target.closest('[data-m]')?.dataset.m, b = M.sel;
  if (!a || !b) return;
  if (a === 'open') zoomMap(b.node.path, b);
  else if (a === 'reveal') invoke('reveal', { path: b.node.path });
  else if (a === 'pick') toggleSel({ row: b.node, lp: b.node.lp, size: b.node.size });
});
$('#crumbs').addEventListener('click', e => {
  const path = e.target.closest('button')?.dataset.path;
  if (path && !e.target.closest('[aria-current]')) zoomMap(path);
});
$('#map-by').addEventListener('click', e => {
  const by = e.target.closest('[data-by]')?.dataset.by;
  if (!by || by === V.map.by) return;
  V.map.by = by;
  renderCrumbs();
  drawMap();
});

/** Keyboard on the map: arrows move to the nearest box, Enter opens, Space selects, Backspace goes up. */
function mapKey(e) {
  if (e.target.closest('button, input, select') || e.ctrlKey || e.metaKey || e.altKey) return false;
  const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
  if (dir) {
    M.hot = null;
    M.sel = M.sel ? nextBox(M.sel, dir) || M.sel : M.boxes[0];
    drawMap();
  } else if (e.key === 'Enter' && M.sel && M.sel.node.kids.length) zoomMap(M.sel.node.path, M.sel);
  else if (e.key === ' ' && M.sel) toggleSel({ row: M.sel.node, lp: M.sel.node.lp, size: M.sel.node.size });
  else if (e.key === 'Backspace' && V.map.path) zoomMap(mapTrail().at(-2)[1]);
  else return false;
  return true;
}
/** The closest box on the same level in a direction. */
function nextBox(from, [dx, dy]) {
  const mid = b => [b.x + b.w / 2, b.y + b.h / 2], [fx, fy] = mid(from);
  let best = null, score = Infinity;
  for (const b of M.boxes) {
    if (b === from || b.depth !== from.depth) continue;
    const [x, y] = mid(b), along = (x - fx) * dx + (y - fy) * dy, off = Math.abs((x - fx) * dy) + Math.abs((y - fy) * dx);
    if (along > 1 && along + 2 * off < score) { score = along + 2 * off; best = b; }
  }
  return best;
}

// ---------------------------------------------------------------- selection
/** Whether any parent folder of `lp` is in `set`. */
function hasAncestor(set, lp) {
  if (!set.size) return false;
  const sep = OS.sep;
  for (let i = lp.indexOf(sep, OS.start); i > 0; i = lp.indexOf(sep, i + 1)) if (set.has(lp.slice(0, i))) return true;
  return false;
}
function selState(n) {
  const r = n.row;
  if (r.prot === 2 || r.kind === 'rest') return 'lock';
  return S.sel.has(n.lp) ? 'on' : hasAncestor(S.sel, n.lp) ? 'cov' : '';
}
const pick = n => ({ path: n.row.path, name: n.row.name, size: n.size, kind: n.row.kind, prot: n.row.prot, why: n.row.why });
function afterSel() {
  // An item inside a selected folder does not have to be kept separately.
  for (const k of [...S.sel.keys()]) if (hasAncestor(S.sel, k)) S.sel.delete(k);
  S.selVer++;
  updateBasket();
  syncPickSafe();
  if (S.tab === 'map') drawMap();
  else draw();
}
function toggleSel(n) {
  const st = selState(n);
  if (st === 'lock') return toast(n.row.why || t('This item is protected and cannot be deleted here.'));
  if (st === 'cov') return toast(t('The folder that contains it is already selected.'));
  if (st === 'on') S.sel.delete(n.lp);
  else S.sel.set(n.lp, pick(n));
  afterSel();
}
/** State of a group's checkbox, remembered until the selection changes. */
function groupState(n) {
  if (n.stVer === S.selVer) return n.st;
  const items = n.pickable;
  let c = 0;
  if (S.sel.size) for (const k of items) if (S.sel.has(k.lp)) c++;
  n.stVer = S.selVer;
  return n.st = !items.length ? 'lock' : c === 0 ? '' : c === items.length ? 'on' : 'part';
}
function toggleGroup(n) {
  const items = n.pickable;
  if (!items.length) return toast(t('This group is view only and cannot be deleted here.'));
  const all = items.every(k => S.sel.has(k.lp));
  for (const k of items) {
    if (all) S.sel.delete(k.lp);
    else S.sel.set(k.lp, pick(k));
  }
  afterSel();
}
function selectOld(n) {
  const cut = Date.now() / 1000 - 30 * DAY;
  let c = 0;
  for (const k of n.pickable) {
    if (k.row.mtime && k.row.mtime < cut) { S.sel.set(k.lp, pick(k)); c++; }
  }
  if (!c) return toast(t('Nothing in this group is older than 30 days.'));
  if (!n.open) { n.open = true; markFresh(n.kids); reflow(); }
  afterSel();
}
const safeItems = () => safeGroups().flatMap(n => n.pickable);
const allSafePicked = () => {
  const items = safeItems();
  return items.length > 0 && items.every(k => S.sel.has(k.lp));
};
function pickSafe() {
  const items = safeItems(), all = allSafePicked();
  for (const k of items) {
    if (all) S.sel.delete(k.lp);
    else S.sel.set(k.lp, pick(k));
  }
  afterSel();
}
function syncPickSafe() {
  const b = $('#pick-safe');
  if (!b) return;
  const all = allSafePicked();
  b.classList.toggle('primary', !all);
  b.textContent = all ? t('Deselect safe items') : t('Select all safe items');
}

function updateBasket() {
  let total = 0, warn = 0;
  for (const x of S.sel.values()) { total += x.size; if (x.prot === 1) warn++; }
  const show = S.screen === 'result' && S.sel.size > 0;
  $('#basket').classList.toggle('show', show);
  $('#main').classList.toggle('has-basket', show);
  if (!S.sel.size) return;
  $('#b-count').textContent = tn(S.sel.size, '{n} item selected', '{n} items selected');
  $('#b-size').textContent = fmtSize(total);
  $('#b-warn').textContent = warn ? tn(warn, '{n} to think about', '{n} to think about') : '';
}

// ---------------------------------------------------------------- dialogs
let modalOn = {}, modalClosable = true;
function modal(html, { narrow = false, closable = true, on = {} } = {}) {
  const box = $('#modal-box');
  box.className = narrow ? 'narrow' : '';
  box.innerHTML = html;
  modalOn = on;
  modalClosable = closable;
  $('#modal').classList.add('open');
}
function closeModal() {
  // Keep the content, so the dialog fades out together with it.
  $('#modal').classList.remove('open');
  modalOn = {};
}
const modalOpen = () => $('#modal').classList.contains('open');
$('#modal').addEventListener('click', e => {
  const x = e.target.closest('[data-x]')?.dataset.x;
  if (!x) return;
  if (x === 'close') closeModal();
  else if (modalOn[x]) modalOn[x](e);
});

// ---------------------------------------------------------------- deleting
function openConfirm() {
  const items = [...S.sel.values()].sort((a, b) => b.size - a.size);
  if (!items.length) return;
  const total = items.reduce((a, x) => a + x.size, 0);
  const warn = items.filter(x => x.prot === 1).length;
  const MAX = 300;
  const list = items.slice(0, MAX).map(x =>
    `<div class="mi"><i class="fi ${x.kind === 'file' ? 'file' : 'dir'}"></i><div class="p"><div>${esc(x.name)}</div><small class="path" title="${esc(x.path)}">${esc(x.path)}</small>${x.prot === 1 ? `<small class="wn">${esc(x.why || t('Think first'))}</small>` : ''}</div><b>${fmtSize(x.size)}</b></div>`
  ).join('') + (items.length > MAX ? `<div class="mi"><div class="p"><small>${t('… and {n} more', { n: nf.format(items.length - MAX) })}</small></div></div>` : '');

  const sync = () => {
    const perm = S.mode === 'perm', seg = $('#modal .seg');
    seg.dataset.v = S.mode;
    for (const b of seg.children) b.classList.toggle('on', b.dataset.x === S.mode);
    $('#seg-hint').textContent = perm ? t('Frees the space at once. Cannot be undone.') : t('Can be restored. The space is only freed once you empty the {bin}.', { bin: binName() });
    const go = $('#go');
    go.className = 'btn ' + (perm ? 'danger' : 'primary');
    go.innerHTML = ic('trash') + (perm ? t('Delete permanently') : t('Move to {bin}', { bin: binName() }));
  };
  const setMode = m => {
    S.mode = m;
    localStorage.setItem('mode', m);
    sync();
  };
  modal(`<h2>${tn(items.length, 'Delete {n} item?', 'Delete {n} items?')}</h2>
    <p>${t('{size} in total. Nothing is deleted until you press the button below.', { size: `<b>${fmtSize(total)}</b>` })}</p>
    <div class="mlist">${list}</div>
    ${warn ? `<div class="note">${ic('warn')}<span>${tn(warn, '{n} item is marked “Think first”: deleting it may lose data or settings of an app. Make sure you no longer need it.', '{n} items are marked “Think first”: deleting them may lose data or settings of an app. Make sure you no longer need them.')}</span></div>` : ''}
    <div class="seg"><button data-x="trash">${t('Move to {bin}', { bin: binName() })}</button><button data-x="perm">${t('Delete permanently')}</button></div>
    <p class="seg-hint" id="seg-hint"></p>
    <div class="mfoot"><button class="btn" data-x="close">${t('Cancel')}</button><button class="btn" id="go" data-x="go"></button></div>`,
  { on: { trash: () => setMode('trash'), perm: () => setMode('perm'), go: () => runDelete(items, total) } });
  sync();
}

async function runDelete(items, total) {
  const perm = S.mode === 'perm';
  S.del = { total };
  modal(`<h2>${perm ? t('Deleting…') : t('Moving to the {bin}…', { bin: binName() })}</h2>
    <div class="bignum" id="p-num">0 B</div>
    <div class="pbar"><i id="p-fill"></i></div>
    <div class="pcur" id="p-cur"></div>
    <div class="mfoot"><span class="grow" id="p-count">${t('{done} of {total} items', { done: 0, total: nf.format(items.length) })}</span><button class="btn" data-x="stop">${t('Stop')}</button></div>`,
  { narrow: true, closable: false, on: { stop: () => invoke('cancel_delete') } });
  try {
    await invoke('start_delete', { items: items.map(x => ({ path: x.path, size: x.size })), permanent: perm });
  } catch (e) {
    S.del = null;
    closeModal();
    toast(e, true);
  }
}

listen('delete-progress', e => {
  const p = e.payload;
  if (!S.del || !$('#p-num')) return;
  const frac = S.del.total ? p.bytes / S.del.total : 0;
  $('#p-num').textContent = fmtSize(p.bytes);
  $('#p-fill').style.width = Math.min(100, Math.max(frac, p.done / Math.max(1, p.total)) * 100).toFixed(1) + '%';
  $('#p-count').textContent = t('{done} of {total} items', { done: nf.format(p.done), total: nf.format(p.total) });
  $('#p-cur').textContent = p.current;
});

/** Removes deleted items from the open list, keeping what is expanded expanded. */
function prune(v, gone) {
  const walk = arr => {
    let removed = 0;
    for (let i = arr.length - 1; i >= 0; i--) {
      const n = arr[i];
      if (n.type === 'item' && (gone.has(n.lp) || hasAncestor(gone, n.lp))) {
        removed += n.size;
        arr.splice(i, 1);
      } else if (n.kids) {
        const r = walk(n.kids);
        if (r) {
          n.size = Math.max(0, n.size - r);
          n.fs = null;
          n.kmax = null;
          if (n.type === 'group') n.pickable = n.kids.filter(k => k.row.prot < 2 && k.row.kind !== 'rest');
        }
        removed += r;
        if (n.type === 'group' && !n.kids.length) arr.splice(i, 1);
      }
    }
    return removed;
  };
  walk(v.nodes);
}

listen('delete-done', async e => {
  const p = e.payload;
  S.del = null;
  const gone = new Set(p.ok.map(low));
  for (const k of gone) S.sel.delete(k);
  S.selVer++;
  // The open tab is corrected in place. The others load again when opened.
  for (const [k, v] of Object.entries(V)) {
    if (k === S.tab && v.loaded && k !== 'map') prune(v, gone);
    else v.loaded = false;
  }
  await refreshSummary();
  refreshBin();
  updateBasket();
  if (S.tab === 'suggest') V.suggest.total = sumSafe();
  else loadView('suggest').then(renderTabs).catch(() => {});
  renderTabs();
  if (S.tab === 'map') {
    await openTab('map', false);
  } else {
    barForTab();
    renderHead();
    reflow();
  }
  showDone(p);
});

function showDone(p) {
  const drive = esc(volLabel(S.root));
  const freed = Math.max(0, p.free_after - p.free_before);
  let h;
  if (p.permanent) {
    h = `<h2>${p.cancelled ? t('Stopped') : t('Deleted')}</h2>
      <div class="bignum good">+${fmtSize(freed)}</div>
      <p>${tn(p.ok.length, '{n} item deleted. {drive} now has {after} free, up from {before}.', '{n} items deleted. {drive} now has {after} free, up from {before}.', { drive, after: fmtSize(p.free_after), before: fmtSize(p.free_before) })}</p>`;
  } else {
    h = `<h2>${p.cancelled ? t('Stopped') : t('Moved to the {bin}', { bin: binName() })}</h2>
      <div class="bignum">${fmtSize(p.bytes)}</div>
      <p>${tn(p.ok.length, '{n} item is in the {bin}. {drive} gets the space back once you empty it ({free} free now).', '{n} items are in the {bin}. {drive} gets the space back once you empty it ({free} free now).', { bin: binName(), drive, free: fmtSize(p.free_after) })}</p>`;
  }
  if (p.failed.length) {
    h += `<div class="mlist">${p.failed.map(f => `<div class="mi"><div class="p"><div>${esc(f.path)}</div><small class="e">${esc(f.error)}</small></div></div>`).join('')}</div>
      <p>${tn(p.failed.length, '{n} item could not be deleted and is still selected.', '{n} items could not be deleted and are still selected.')} ${S.init.can_elevate && !S.init.admin ? t('Close the apps that use them or restart as administrator, then try again.') : t('Close the apps that use them, then try again.')}</p>`;
  }
  const bin = !p.permanent && p.ok.length;
  h += `<div class="mfoot">${bin ? `<button class="btn" data-x="bin">${t('Empty {bin} now', { bin: binName() })}</button>` : ''}<button class="btn primary" data-x="close">${t('Done')}</button></div>`;
  modal(h, { narrow: !p.failed.length, on: { bin: () => { closeModal(); setTimeout(confirmEmptyBin, 180); } } });
}

// ---------------------------------------------------------------- buttons
$('#drives').addEventListener('click', e => {
  const d = e.target.closest('.tile');
  if (d) pickRoot(d.dataset.root);
});
$('#drive-list').addEventListener('click', e => {
  const d = e.target.closest('.drive');
  if (d) pickRoot(d.dataset.root);
});
$('#row-custom').onclick = () => {
  if (S.screen === 'scanning') return;
  showScreen('home');
  $('#custom-path').focus();
};
$('#custom').addEventListener('submit', e => {
  e.preventDefault();
  const p = $('#custom-path').value.trim();
  if (p) startScan(p);
});
$('#tabs').addEventListener('click', e => {
  const tab = e.target.closest('[data-tab]')?.dataset.tab;
  if (!tab || !S.sum) return;
  if (S.screen !== 'result') { S.tab = tab; showResult(); }
  else if (tab !== S.tab) openTab(tab);
});
$('#sc-cancel').onclick = () => invoke('cancel_scan');
$('#btn-rescan').onclick = () => startScan(S.sum.root);
$('#b-clear').onclick = () => { S.sel.clear(); afterSel(); };
$('#b-go').onclick = openConfirm;
$('#btn-admin').onclick = async () => {
  if (!(await invoke('relaunch_admin'))) toast(t('Could not restart as administrator.'), true);
};

// Window buttons (Windows; macOS draws its own).
const appWin = window.__TAURI__.window.getCurrentWindow();
$('.lights').addEventListener('click', e => {
  const a = e.target.closest('[data-win]')?.dataset.win;
  if (a === 'close') appWin.close();
  else if (a === 'min') appWin.minimize();
  else if (a === 'zoom') appWin.toggleMaximize();
});
window.addEventListener('blur', () => document.body.classList.add('inactive'));
window.addEventListener('focus', () => document.body.classList.remove('inactive'));

// Shortcuts: actions from the keyboard are not animated.
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && modalOpen() && modalClosable) return closeModal();
  if (S.tab === 'map' && S.screen === 'result' && !modalOpen() && mapKey(e)) return e.preventDefault();
  const mod = isMac() ? e.metaKey : e.ctrlKey;
  if (e.key === 'F5' || (mod && low(e.key) === 'r')) {
    e.preventDefault();
    if (S.screen === 'result' && !modalOpen()) startScan(S.sum.root);
    return;
  }
  if (mod && !e.altKey && e.key >= '1' && e.key <= '6' && S.sum && S.screen !== 'scanning' && !modalOpen()) {
    e.preventDefault();
    const name = TABS[+e.key - 1];
    if (S.screen !== 'result') { S.tab = name; showScreen('result'); }
    openTab(name, false);
  }
});
document.addEventListener('contextmenu', e => e.preventDefault());

/** Everything on screen that depends on the language. */
function applyLanguage() {
  setLanguage(S.init.lang, S.init.strings);
  document.documentElement.lang = S.init.lang;
  translatePage(document);
  $('#btn-rescan').title = `${t('Scan again')} (${isMac() ? '⌘R' : 'Ctrl+R'})`;
  $('#custom-path').placeholder = t('Or paste the path of a folder, for example {example}', { example: isMac() ? '~/Downloads' : 'C:\\Users\\you\\Downloads' });
  renderDrives();
  renderUpdate();
}

async function changeLanguage(lang) {
  localStorage.setItem('lang', lang);
  S.init = await invoke('init', { lang });
  applyLanguage();
  // Texts that came from the engine are loaded again in the new language.
  for (const v of Object.values(V)) v.loaded = false;
  if (S.sum) {
    renderScanInfo();
    refreshBin();
  }
  if (S.screen === 'home') showScreen('home');
  else if (S.screen === 'result') await openTab(S.tab, false);
}

// ---------------------------------------------------------------- updates
const LOOK_EVERY = 6 * 3600e3;
const autoUpdate = () => localStorage.getItem('autoUpdate') !== 'off';
/** The newer version on offer, or null. `how`: 'close', 'restart' or 'download', see update.rs. */
let update = null;

/** Asks for a newer version. When this copy can install it, it is downloaded before this returns. */
async function lookForUpdate() {
  update = await invoke('look_for_update');
  renderUpdate();
}
const updateText = version => update.how === 'download' ? t('Version {version} is out.', { version })
  : update.how === 'close' && autoUpdate() ? t('Version {version} is ready. It installs itself when you close the app.', { version })
  : t('Version {version} is ready to install.', { version });
const updateAction = () => update.how === 'download' ? t('Download') : t('Restart now');

function renderUpdate() {
  const el = $('#update');
  el.hidden = !update;
  if (!update) return;
  el.innerHTML = `${updateText(`<b>${esc(update.version)}</b>`)}<button class="btn" id="update-go">${updateAction()}</button>`;
  $('#update-go').onclick = () => S.sum ? offerUpdate() : installUpdate(update);
}

async function installUpdate({ version, how }) {
  if (how === 'download') return invoke('open_page', { page: 'releases' });
  modal(`<h2>${t('Installing version {version}…', { version: esc(version) })}</h2>
    <p>${t('Piaz Sweep closes and opens again by itself in a moment.')}</p>`, { narrow: true, closable: false });
  try {
    await invoke('install_update');
  } catch (e) {
    closeModal();
    toast(e, true);
  }
}

/** The button in Settings: always answers, also when there is nothing new. */
async function lookNow() {
  // Found anew each time: Settings is drawn again when the language changes, or may be closed by then.
  const show = (text, disabled) => {
    const b = $('#modal [data-x="look"]');
    if (b) Object.assign(b, { textContent: text, disabled });
    return b && modalOpen();
  };
  show(t('Looking…'), true);
  try {
    await lookForUpdate();
  } catch (e) {
    toast(e, true);
    show(t('Look for a new version'), false);
    return;
  }
  if (!update) show(t('You have the latest version'), true);
  else if (show(t('Look for a new version'), false)) offerUpdate();
}

function offerUpdate() {
  // This version, even if a look in the background finds another one while the dialog is open.
  const offer = update, version = esc(offer.version);
  modal(`<h2>${offer.how === 'download' ? t('Version {version} is out.', { version }) : t('Version {version} is ready to install.', { version })}</h2>
    ${S.sum && offer.how !== 'download' ? `<p>${t('Your scan results are not kept when the app restarts.')}</p>` : ''}
    <div class="mfoot"><button class="btn quiet" data-x="news">${t('What is new')}</button><span class="grow"></span><button class="btn" data-x="close">${t('Later')}</button><button class="btn primary" data-x="go">${updateAction()}</button></div>`,
  { narrow: true, on: { go: () => installUpdate(offer), news: () => invoke('open_page', { page: 'releases' }) } });
}

function setAutoUpdate(on) {
  localStorage.setItem('autoUpdate', on ? 'on' : 'off');
  invoke('set_auto_update', { on });
  renderUpdate();
  if (on) lookQuietly();
}
/** In the background: no internet, or GitHub not answering, is nobody's concern. */
const lookQuietly = () => { if (autoUpdate()) lookForUpdate().catch(() => {}); };

function startUpdates() {
  const before = localStorage.getItem('version'), now = S.init.version;
  if (before && before !== now) toast(t('Piaz Sweep was updated to version {version}.', { version: now }));
  localStorage.setItem('version', now);
  invoke('set_auto_update', { on: autoUpdate() });
  // Another window of the app shares the settings, but not what its engine was told.
  addEventListener('storage', e => {
    if (e.key !== 'autoUpdate') return;
    invoke('set_auto_update', { on: autoUpdate() });
    renderUpdate();
  });
  setTimeout(lookQuietly, 4000);
  setInterval(lookQuietly, LOOK_EVERY);
}

/** `theme`: 'light', 'dark' or '' to follow the system. */
function applyTheme(theme) {
  localStorage.setItem('theme', theme);
  appWin.setTheme(theme || null).catch(() => {});
}

function openSettings() {
  const theme = localStorage.getItem('theme') || '';
  const langs = S.init.langs.map(([code, name]) => `<option value="${code}" ${code === S.init.lang ? 'selected' : ''}>${esc(name)}</option>`).join('');
  const themes = [['', t('Same as system')], ['light', t('Light')], ['dark', t('Dark')]]
    .map(([v, l]) => `<option value="${v}" ${v === theme ? 'selected' : ''}>${l}</option>`).join('');
  modal(`<h2>${t('Settings')}</h2>
    <div class="set">
      <label><span>${t('Language')}</span><select id="set-lang">${langs}</select></label>
      <label><span>${t('Appearance')}</span><select id="set-theme">${themes}</select></label>
      <label class="sw"><span>${S.init.can_update ? t('Update automatically') : t('Tell me about new versions')}</span><input type="checkbox" id="set-update" ${autoUpdate() ? 'checked' : ''}><i></i></label>
      <div><span>${t('Version {version}', { version: esc(S.init.version) })}</span><button class="btn" data-x="look">${t('Look for a new version')}</button></div>
    </div>
    <p>${t('Piaz Sweep is free and open source. No account, no tracking. It only uses the internet to get new versions from GitHub.')}</p>
    <div class="mfoot"><button class="btn quiet" data-x="repo">GitHub</button><button class="btn quiet" data-x="issues">${t('Report a problem')}</button><span class="grow"></span><button class="btn primary" data-x="close">${t('Done')}</button></div>`,
  {
    narrow: true,
    on: {
      repo: () => invoke('open_page', { page: 'repo' }),
      issues: () => invoke('open_page', { page: 'issues' }),
      look: lookNow,
    },
  });
  $('#set-theme').onchange = e => applyTheme(e.target.value);
  $('#set-update').onchange = e => setAutoUpdate(e.target.checked);
  $('#set-lang').onchange = async e => {
    await changeLanguage(e.target.value);
    openSettings();
  };
}
$('#btn-settings').onclick = () => { if (S.screen !== 'scanning') openSettings(); };

(async function boot() {
  // Without a saved choice: Vietnamese if the system lists it among the user's languages, else English.
  const lang = localStorage.getItem('lang') || (navigator.languages.some(l => l.startsWith('vi')) ? 'vi' : 'en');
  S.init = await invoke('init', { lang });
  OS.name = S.init.os;
  OS.sep = S.init.sep;
  OS.start = OS.name === 'windows' ? 3 : 1;
  document.documentElement.classList.toggle('mac', isMac());
  if (localStorage.getItem('theme')) applyTheme(localStorage.getItem('theme'));
  applyLanguage();
  $('#btn-admin').hidden = S.init.admin || !S.init.can_elevate;
  $('#admin-on').hidden = !S.init.admin;
  showScreen('home');
  // Measuring must not depend on the network, or on what has been released since.
  if (S.init.perf_root) startScan(S.init.perf_root);
  else startUpdates();
})();

// ---------------------------------------------------------------- measurement mode
// Runs when the app was started with PIAZ_SWEEP_PERF: scan, open the lists, scroll, report the numbers.
const nextFrame = () => new Promise(res => {
  let done = false;
  const fin = v => { if (!done) { done = true; res(v); } };
  requestAnimationFrame(() => fin(true));
  setTimeout(() => fin(false), 300);
});
async function perfRun() {
  const rep = { os: OS.name, dpr: devicePixelRatio, viewport: innerWidth + 'x' + innerHeight, visible: document.visibilityState, scanMs: S.sum.elapsed_ms, files: S.sum.files, dirs: S.sum.dirs };
  try {
    for (const n of V.suggest.nodes.slice(0, 5)) if (!n.open) await toggleOpen(n);
    await nextFrame();
    const v = cur(), list = $('#list');
    const max = Math.max(1, list.scrollHeight - list.clientHeight);
    rep.rows = v.flat.length;
    // Cost of rebuilding everything visible (layout included), the worst case for one frame.
    const N = 200;
    let t0 = performance.now();
    for (let i = 0; i < N; i++) { list.scrollTop = (i * 137) % max; measure(); draw(); }
    rep.drawMs = +((performance.now() - t0) / N).toFixed(3);
    // Really scroll for 240 frames, 60 px each.
    list.scrollTop = 0;
    await nextFrame();
    const gaps = [];
    let last = performance.now(), stalled = 0;
    for (let i = 0; i < 240; i++) {
      list.scrollTop += 60;
      if (!(await nextFrame())) stalled++;
      const now = performance.now();
      gaps.push(now - last);
      last = now;
    }
    gaps.sort((a, b) => a - b);
    Object.assign(rep, { frameP50: +gaps[120].toFixed(1), frameP95: +gaps[228].toFixed(1), frameMax: +gaps[239].toFixed(1), framesStalled: stalled, rowsInDom: document.querySelectorAll('#rows .row').length });
    // Time to switch tabs, including the first load of the data.
    rep.tabs = {};
    for (const name of ['map', 'stale', 'tree', 'big', 'apps', 'suggest']) {
      t0 = performance.now();
      await openTab(name, false);
      await nextFrame();
      rep.tabs[name] = +(performance.now() - t0).toFixed(1);
    }
    // Every language loads and redraws; the user's own choice is put back.
    const chosen = localStorage.getItem('lang'), using = S.init.lang;
    rep.langs = [];
    for (const [code] of S.init.langs) {
      await changeLanguage(code);
      rep.langs.push(`${code}: ${$('#bar-t').textContent}`);
    }
    await changeLanguage(using);
    if (chosen) localStorage.setItem('lang', chosen);
    else localStorage.removeItem('lang');
    rep.groups = V.suggest.nodes.map(n => [n.g.id, n.kids.length, Math.round(n.size / MB)]);
  } catch (e) {
    rep.error = String(e && e.stack || e);
  }
  await invoke('perf_report', { report: JSON.stringify(rep) });
}
