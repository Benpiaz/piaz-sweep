'use strict';
// Stands in for the Rust side on the demo page: answers the same commands about the sample computer.
// Only a rough copy of the real rules, good enough to work on the interface without building the app.
(() => {
  const GB = 1024 ** 3, DAY = 86400, now = Math.floor(Date.now() / 1000);
  const param = new URLSearchParams(location.search), listeners = {};
  const CACHE = /^(cache|code cache|cacheddata|temp)$/i, SYSTEM = /^C:\\(Windows|pagefile\.sys|hiberfil\.sys)/i;
  const TOP = /^C:\\(Users(\\alex(\\(AppData(\\(Local|Roaming)(\\(Temp|Packages|Programs))?)?|Documents|Downloads|Pictures|Videos|Music))?)?|Program Files( \(x86\))?|ProgramData)?$/i;
  const nodes = [];

  const tree = (src, parent) => {
    const n = { id: nodes.length, name: src.name, parent, path: !parent ? src.name : parent.path.replace(/\\$/, '') + '\\' + src.name, file: !!src.file, own: 0, kids: [] };
    nodes.push(n);
    n.size = src.file ? src.size * GB : 0;
    n.files = src.file ? 1 : 0;
    n.mtime = now - (src.age + 0.3) * DAY;
    for (const k of src.kids || []) {
      if (typeof k === 'number') {
        n.own += k * GB;
        n.files += Math.round(k * 830 + 7);
        continue;
      }
      const c = tree(k, n);
      n.kids.push(c);
      n.size += c.size;
      n.files += c.files;
    }
    n.size += n.own;
    n.kids.sort((a, b) => b.size - a.size);
    return n;
  };
  const root = tree(SAMPLE, null);
  const total = 512 * GB, used = root.size;

  const guard = p => {
    if (TOP.test(p)) return [2, tr('Important top-level folder, pick something inside it instead')];
    if (/^C:\\Windows\\SoftwareDistribution\\Download\\/i.test(p)) return [1, tr('Temporary system file, needs administrator rights to delete')];
    if (SYSTEM.test(p)) return [2, tr(/sys$/i.test(p) ? 'Windows system file' : 'Windows folder')];
    if (/^C:\\Program/i.test(p)) return [1, tr(/^C:\\ProgramData/i.test(p) ? 'Data shared by apps' : 'Installed app, better uninstalled in Settings → Apps')];
    if (/\\AppData\\/i.test(p)) return p.split('\\').some(c => CACHE.test(c)) ? [0, ''] : [1, tr('App data: deleting it may lose settings or sign-ins')];
    if (/^C:\\Users\\alex\\\./i.test(p)) return [1, tr('Tool folder: may hold settings, sign-ins or projects')];
    return [0, ''];
  };
  let strings = {};
  const tr = s => strings[s] ?? s;
  const row = (n, over = {}) => {
    const [prot, why] = guard(n.path);
    return { path: n.path, name: n.name, kind: n.file ? 'file' : 'dir', id: n.file ? null : n.id, size: n.size, hard: 0, files: n.files, mtime: n.mtime, expandable: !n.file && (n.kids.length > 0 || n.own > 0), prot, why, denied: false, tag: n.file ? n.name.split('.').pop().toUpperCase() : '', ...over };
  };
  const at = p => nodes.find(n => n.path.toLowerCase() === p.toLowerCase());
  const small = n => n.own ? [{ ...row({ ...n, path: n.path + '\\…', file: true }), name: tr('… and {n} smaller items').replace('{n}', Math.round(n.own / GB * 830 + 7)), kind: 'rest', size: n.own, prot: 2, why: '', tag: '' }] : [];
  const gone = n => { for (let x = n; x; x = x.parent) if (x.gone) return true; return false; };
  const group = (id, title, desc, risk, aged, items) => ({ id, title: tr(title), desc: tr(desc), risk, aged, total: items.reduce((a, r) => a + r.size, 0), items: items.sort((a, b) => b.size - a.size) });
  const find = (test, over) => nodes.filter(n => !gone(n) && test(n)).map(n => row(n, over(n)));
  const parentName = n => ({ name: n.parent.name, tag: n.name, why: '' });
  const summary = () => ({ root: 'C:\\', is_drive: true, size: root.size, files: root.files, dirs: nodes.length * 97, denied: 0, elapsed_ms: 8400, total, free: total - root.size, top: root.kids.filter(n => !n.gone).map(n => row(n)) });

  const commands = {
    init: async ({ lang }) => {
      strings = lang === 'en' ? {} : await (await fetch(`/locales/${lang}.json`)).json();
      return { drives: [{ root: 'C:\\', name: 'C:', label: 'System', fs: 'NTFS', total, free: total - root.size }, { root: 'D:\\', name: 'D:', label: 'Data', fs: 'NTFS', total: 1863 * GB, free: 1204 * GB }], admin: false, can_elevate: true, can_update: param.get('update') !== 'download', os: 'windows', sep: '\\', home: 'C:\\Users\\alex', perf_root: '', version: param.get('version') || 'demo', lang, langs: [['en', 'English'], ['vi', 'Tiếng Việt']], strings: lang === 'en' ? null : strings };
    },
    start_scan: async () => {
      const hold = param.get('screen') === 'scanning', steps = param.has('screen') && !hold ? 1 : 14;
      for (let i = 1; i <= (hold ? 9 : steps); i++) {
        await new Promise(r => setTimeout(r, steps === 1 ? 0 : 130));
        emit('scan-progress', { files: Math.round(root.files * i / steps), dirs: Math.round(nodes.length * 97 * i / steps), bytes: used * i / steps, current: nodes[(i * 9) % nodes.length].path, elapsed_ms: 8400 * i / steps });
      }
      if (!hold) emit('scan-done', summary());
    },
    summary, children: ({ id }) => [...nodes[id].kids.filter(n => !n.gone).map(n => row(n)), ...small(nodes[id])],
    suggestions: () => [
      group('temp', 'Temporary files', 'Left behind by the system and apps, unchanged for more than a day.', 0, false, find(n => n.parent?.name === 'Temp', () => ({ prot: 0, why: '' }))),
      group('appcache', 'App and browser caches', 'Apps recreate these when needed. Close the app first; open files are skipped.', 0, false, find(n => CACHE.test(n.name) && /AppData/.test(n.path) && n.name !== 'Temp' && n.parent.name !== 'pip', n => ({ name: n.path.split('\\')[5], tag: n.name }))),
      group('devcache', 'Developer tool caches', 'npm, pnpm, uv, pip, cargo, Playwright… The tools download these again when needed.', 0, false, find(n => /\\(npm-cache|pip\\cache|ms-playwright|\.cargo\\registry)$/.test(n.path), n => ({ prot: 0, why: '', name: { registry: tr('Cargo registry (downloaded crates)'), cache: 'pip cache', 'npm-cache': 'npm cache' }[n.name] || 'Playwright' }))),
      group('build', 'Build folders', 'Rust target, .next, .turbo, DerivedData… Recreated by the next build. The date is when the project last changed.', 0, true, find(n => /^(target|\.next)$/.test(n.name), parentName)),
      group('deps', 'node_modules', 'Reinstall with npm, pnpm or bun install. The date is when the project last changed.', 0, true, find(n => n.name === 'node_modules', parentName)),
      group('models', 'Downloaded AI models', 'Hugging Face, Ollama, LM Studio, Torch. Can be downloaded again, slowly.', 1, true, find(n => n.name.startsWith('models--'), () => ({ prot: 1, why: '', tag: 'HuggingFace' }))),
      group('installers', 'Old installers in Downloads', 'exe, msi, dmg, pkg and iso files downloaded more than 30 days ago.', 1, true, find(n => /\\Downloads\\.*\.(exe|iso)$/.test(n.path), () => ({ prot: 1 }))),
      group('info', 'View only: system files and virtual disks', 'These cannot be deleted here. The note on each item says how to shrink it.', 2, false, find(n => /\.(sys|vhdx)$/.test(n.name), () => ({ prot: 2 }))),
    ].filter(g => g.items.length).sort((a, b) => (a.risk === 2) - (b.risk === 2) || b.total - a.total),
    stale: ({ min, days, appdata }) => {
      const out = [], walk = n => {
        if (n.gone || n.size < min || (!appdata && n.name === 'AppData') || SYSTEM.test(n.path)) return;
        const newest = Math.max(n.mtime, ...n.kids.map(k => k.mtime));
        if (n.parent && newest < now - days * DAY && guard(n.path)[0] < 2) return out.push(row(n));
        n.kids.forEach(walk);
      };
      walk(root);
      return out.sort((a, b) => b.size - a.size);
    },
    big_files: ({ kind, days }) => {
      const is = { media: /mov|mkv|mp4/, pack: /iso|exe|zip/, disk: /vhdx/, model: /^$/, other: /sys/ }[kind];
      return find(n => n.file && (kind === 'all' || is.test(n.name.split('.').pop())) && n.mtime < now - days * DAY, () => ({})).sort((a, b) => b.size - a.size);
    },
    apps: () => ['Google', 'Docker', 'Code', 'Slack', 'Video Editor', 'Photo Studio', 'Office', 'Games'].map(name => {
      const items = find(n => n.name === name, n => ({ tag: n.path.split('\\').slice(1, -1).slice(-2).join('\\') }));
      return { ...group(name, name, '', 1, false, items), desc: items.map(i => i.tag).join(' · ') };
    }).sort((a, b) => b.total - a.total),
    map: ({ path }) => {
      const tile = n => ({ ...row(n), kids: n.kids.filter(k => !k.gone).map(tile) });
      return tile(path ? at(path) : root);
    },
    start_delete: async ({ items, permanent }) => {
      const before = total - root.size;
      let bytes = 0;
      for (const [i, it] of items.entries()) {
        await new Promise(r => setTimeout(r, 260));
        const n = at(it.path);
        n.gone = true;
        for (let x = n.parent; x; x = x.parent) x.size -= n.size;
        bytes += n.size;
        emit('delete-progress', { done: i + 1, total: items.length, bytes, current: it.path });
      }
      emit('delete-done', { ok: items.map(i => i.path), failed: [], bytes, free_before: before, free_after: permanent ? total - root.size : before, permanent, cancelled: false });
    },
    // ?update=close|restart|download offers a newer version in that way.
    look_for_update: () => param.has('update') ? { version: '9.9.9', how: param.get('update') } : null,
    recycle: () => ({ bytes: 4.2 * GB, items: 37 }), empty_recycle: () => ({ bytes: 0, items: 0 }),
  };
  const emit = (name, payload) => listeners[name]?.({ payload });
  window.__TAURI__ = {
    core: { invoke: async (name, args = {}) => commands[name]?.(args) },
    event: { listen: (name, fn) => { listeners[name] = fn; } },
    window: { getCurrentWindow: () => ({ close() {}, minimize() {}, toggleMaximize() {}, setTheme: async () => {} }) },
  };

  // ?screen=home|scanning|suggest|map|stale|tree|big|apps|confirm|settings|look opens the page in that state.
  const screen = param.get('screen');
  if (param.get('lang')) localStorage.setItem('lang', param.get('lang'));
  const click = async sel => { document.querySelector(sel)?.click(); await new Promise(r => setTimeout(r, 120)); };
  addEventListener('load', async () => {
    await new Promise(r => setTimeout(r, 200));
    if (!screen || screen === 'home') return;
    if (screen === 'settings') return click('#btn-settings');
    if (screen === 'look') { await click('#btn-settings'); return click('[data-x="look"]'); }
    await click('.tile');
    if (screen === 'scanning') return;
    await new Promise(r => setTimeout(r, 300));
    if (screen === 'suggest' || screen === 'confirm') {
      await click('.row.grp[data-i="2"] .main');
      await click('#pick-safe');
      if (screen === 'confirm') await click('#b-go');
      return;
    }
    await click(`[data-tab="${screen}"]`);
    if (screen === 'map' && param.get('by')) await click(`[data-by="${param.get('by')}"]`);
    if (screen === 'map') {
      M.sel = M.boxes.find(b => b.node.name === 'target') || null;
      drawMap();
    }
    if (screen === 'tree') { await click('.row .main'); await click('.row[data-i="1"] .main'); }
  });
})();
