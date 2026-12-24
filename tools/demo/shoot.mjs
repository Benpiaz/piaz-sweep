// Takes the README screenshots: drives headless Chrome or Edge over its debugging port. No packages needed.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BROWSERS = [
  process.env.CHROME_PATH,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome',
];
const SHOTS = ['suggest', 'map', 'confirm'];
// Opened too, so that a script error on any screen is noticed, but not saved.
const VISITS = ['home', 'scanning', 'stale', 'tree', 'big', 'apps', 'settings', 'look&update=close', 'look&update=download', 'map&by=age'];
const sleep = ms => new Promise(r => setTimeout(r, ms));

export async function shoot(base, root) {
  const browser = BROWSERS.find(p => p && existsSync(p));
  if (!browser) throw new Error('Chrome or Edge not found, set CHROME_PATH');
  const out = join(root, 'docs/screenshots'), profile = mkdtempSync(join(tmpdir(), 'piaz-sweep-shots-'));
  mkdirSync(out, { recursive: true });
  const child = spawn(browser, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  try {
    const port = await new Promise((ok, fail) => {
      let log = '';
      child.stderr.on('data', d => { log += d; const m = log.match(/127\.0\.0\.1:(\d+)\/devtools/); if (m) ok(m[1]); });
      child.on('exit', () => fail(new Error('the browser quit: ' + log)));
    });
    const jobs = SHOTS.flatMap(s => ['light', 'dark'].map(theme => ({ s, theme, lang: 'en', name: `${s}-${theme}` })));
    jobs.push({ s: 'suggest', theme: 'light', lang: 'vi', name: 'suggest-vi-light' }, { s: 'map', theme: 'light', lang: 'vi', name: 'map-vi-light' });
    for (const s of VISITS) jobs.push({ s, theme: 'dark', lang: 'vi' });
    const take = async j => {
      const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
      const ws = new WebSocket(tab.webSocketDebuggerUrl), waiting = new Map(), errors = [];
      await new Promise(r => { ws.onopen = r; });
      let id = 0;
      const send = (method, params = {}) => new Promise(r => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
      ws.onmessage = e => {
        const m = JSON.parse(e.data);
        const done = waiting.get(m.id);
        if (typeof done === 'function') done(m.result);
        else if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
      };
      await send('Runtime.enable');
      await send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 920, deviceScaleFactor: 1.5, mobile: false });
      await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: j.theme }] });
      await send('Page.navigate', { url: `${base}/frame?screen=${j.s}&theme=${j.theme}&lang=${j.lang}` });
      await sleep(j.name ? 2600 : 1600);
      if (j.name) {
        // A page in the background draws no frames, so its fades never start. A first capture makes it draw;
        // then jump to the end of every fade (endless spinners cannot be finished and stay as they are).
        for (let i = 0; i < 2; i++) {
          await send('Page.captureScreenshot', { format: 'jpeg', quality: 1 });
          await send('Runtime.evaluate', { expression: `document.querySelector('iframe').contentDocument.getAnimations().forEach(a => { try { a.finish(); } catch {} })` });
          await sleep(200);
        }
        const shot = await send('Page.captureScreenshot', { format: 'png' });
        writeFileSync(join(out, j.name + '.png'), Buffer.from(shot.data, 'base64'));
      }
      console.log(`${j.name ? j.name + '.png' : 'visited ' + j.s}${errors.length ? '  SCRIPT ERRORS: ' + errors.join(' | ') : ''}`);
      if (errors.length) process.exitCode = 1;
      ws.close();
      await fetch(`http://127.0.0.1:${port}/json/close/${tab.id}`);
    };
    // Four pages at a time: more would only wait for each other.
    await Promise.all(Array.from({ length: 4 }, async () => { while (jobs.length) await take(jobs.shift()); }));
  } finally {
    child.removeAllListeners('exit');
    child.kill();
    await sleep(500);
    try { rmSync(profile, { recursive: true, force: true }); } catch { /* the browser may still hold a file */ }
  }
}
