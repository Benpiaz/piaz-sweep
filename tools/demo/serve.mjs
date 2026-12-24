// Shows the interface in a browser with a made-up computer behind it. No build needed:
//   node tools/demo/serve.mjs            then open the printed address
//   node tools/demo/serve.mjs --shots    writes the README screenshots with headless Chrome or Edge
import { existsSync, readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.json': 'application/json', '.woff2': 'font/woff2', '.png': 'image/png' };

/** The real page, with the sample engine loaded in front of its scripts. */
const demoPage = () => readFileSync(join(root, 'ui/index.html'), 'utf8')
  .replace('<head>', '<head>\n  <base href="/ui/">')
  .replace('<script src="i18n.js">', '<script src="/tools/demo/sample.js"></script>\n<script src="/tools/demo/engine.js"></script>\n<script src="i18n.js">');

/** The app as a window on a desktop, for screenshots. */
const framePage = query => {
  const q = new URLSearchParams(query), dark = q.get('theme') === 'dark';
  const wall = dark ? 'linear-gradient(135deg,#1b2a4a,#23365f 45%,#3a2f63)' : 'linear-gradient(135deg,#bcd9ff,#d7e4ff 45%,#e9dcff)';
  return `<!doctype html><style>body{margin:0;height:100vh;display:grid;place-items:center;background:${wall}}
    iframe{width:1280px;height:800px;border:0;border-radius:12px;background:${dark ? '#26272b' : '#f1f2f5'};color-scheme:${dark ? 'dark' : 'light'};
    box-shadow:0 0 0 1px rgba(${dark ? '255,255,255,.12' : '0,0,0,.1'}),0 30px 80px rgba(0,0,0,${dark ? 0.5 : 0.28})}</style><iframe src="/?${q}"></iframe>`;
};

const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost');
  const send = (type, body) => res.writeHead(200, { 'content-type': type + '; charset=utf-8', 'cache-control': 'no-store' }).end(body);
  if (url.pathname === '/') return send('text/html', demoPage());
  if (url.pathname === '/frame') return send('text/html', framePage(url.search));
  const path = normalize(join(root, decodeURIComponent(url.pathname)));
  const allowed = ['ui', 'locales', 'tools'].some(dir => path.startsWith(join(root, dir)));
  if (!allowed || !existsSync(path) || !statSync(path).isFile()) return res.writeHead(404).end();
  send(TYPES[extname(path)] || 'application/octet-stream', readFileSync(path));
});

const shots = process.argv.includes('--shots');
server.listen(shots ? 0 : 4173, '127.0.0.1', async () => {
  const base = `http://127.0.0.1:${server.address().port}`;
  if (!shots) return console.log(`${base}/  (try ?screen=map, ?screen=suggest, ?lang=vi)`);
  const { shoot } = await import('./shoot.mjs');
  await shoot(base, root);
  server.close();
});
