// Updates an older copy of the app to the files in a folder, the way it happens on a user's computer:
//   node tools/release/try-update.mjs build <target>            builds the app as version 0.0.1
//   node tools/release/try-update.mjs update <target> <folder>  installs that, waits until it has downloaded
//       the new version by itself, closes it, and checks what is installed then
// The old copy gets a key and an address of its own, so this needs no secrets. It replaces an installed
// Piaz Sweep, so it only runs on the machines of GitHub Actions.
import { execFileSync, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { FILES, tauri, writeManifest } from './latest-json.mjs';

if (!process.env.GITHUB_ACTIONS) throw new Error('this would replace the installed Piaz Sweep');
const [step, target, dist] = process.argv.slice(2), root = fileURLToPath(new URL('../..', import.meta.url));
const windows = process.platform === 'win32', PORT = 47811, base = `http://127.0.0.1:${PORT}`;
const dir = join(root, 'target/try-update'), key = join(dir, 'key'), old = join(dir, windows ? 'old-setup.exe' : 'Old.app');

if (step === 'build') {
  mkdirSync(dir, { recursive: true });
  tauri(['signer', 'generate', '--ci', '-w', key, '-p', 'test']);
  const updater = { pubkey: readFileSync(key + '.pub', 'utf8').trim(), endpoints: [`${base}/latest.json`], dangerousInsecureTransportProtocol: true };
  const config = join(dir, 'old.json');
  writeFileSync(config, JSON.stringify({ version: '0.0.1', plugins: { updater } }));
  tauri(['build', '--target', target, '--bundles', windows ? 'nsis' : 'app', '--config', config, '--', '--locked'], { cwd: join(root, 'crates/app'), stdio: 'inherit' });
  // Moved away, so it can never end up among the files of the release.
  renameSync(join(root, 'target', target, 'release/bundle', windows ? 'nsis/Piaz Sweep_0.0.1_x64-setup.exe' : 'macos/Piaz Sweep.app'), old);
  process.exit();
}

const version = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version = "(.*)"/m)[1];
const sleep = ms => new Promise(r => setTimeout(r, ms));
const run = (cmd, args, options) => String(execFileSync(cmd, args, { encoding: 'utf8', ...options }) ?? '').trim();
const until = async (what, seconds, test) => {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(500)) if (await test()) return console.log('ok: ' + what);
  throw new Error(`not within ${seconds} s: ${what}`);
};

// The release, as the old copy finds it.
const file = FILES[windows ? 'windows-x86_64' : 'darwin-aarch64'], www = join(dir, 'www');
mkdirSync(www);
copyFileSync(join(dist, file), join(www, file));
Object.assign(process.env, { TAURI_SIGNING_PRIVATE_KEY_PATH: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: 'test' });
writeManifest(www, version, base, readFileSync(key + '.pub', 'utf8').trim());
const served = new Map(['latest.json', file].map(name => ['/' + name, readFileSync(join(www, name))]));
let downloaded = false;
const server = createServer((req, res) => {
  console.log('asked for ' + req.url);
  if (!served.has(req.url)) return res.writeHead(404).end();
  res.on('finish', () => { downloaded ||= req.url === '/' + file; });
  res.end(served.get(req.url));
});
await new Promise(r => server.listen(PORT, '127.0.0.1', r));

// GitHub's Windows machines run everything as administrator, where the app leaves updates alone. So there the
// old copy belongs to an ordinary user, made for this.
const user = 'sweep-user', password = 'Aa1!' + randomBytes(5).toString('hex');
const asUser = (path, args) => run('pwsh', ['-NoProfile', '-NonInteractive', '-Command',
  `$c = New-Object PSCredential('.\\${user}', (ConvertTo-SecureString $env:SWEEP_PASSWORD -AsPlainText -Force)); `
  + `Start-Process '${path}' ${args ? `-ArgumentList '${args}'` : ''} -Credential $c -LoadUserProfile -UseNewEnvironment -WorkingDirectory C:\\`],
{ env: { ...process.env, SWEEP_PASSWORD: password } });

// The old copy.
const app = windows ? `C:\\Users\\${user}\\AppData\\Local\\Piaz Sweep` : join(homedir(), 'Applications/Piaz Sweep.app');
const exe = join(app, windows ? 'piaz-sweep-app.exe' : 'Contents/MacOS/piaz-sweep-app');
if (windows) {
  run('net', ['user', user, password, '/add']);
  const setup = 'C:\\Users\\Public\\old-setup.exe'; // where that user can read it
  copyFileSync(old, setup);
  asUser(setup, '/S');
} else run('ditto', [old, app]);
const installed = () => {
  if (!existsSync(exe)) return '';
  return windows ? run('pwsh', ['-NoProfile', '-Command', `(Get-Item '${exe}').VersionInfo.ProductVersion`])
    : run('plutil', ['-extract', 'CFBundleShortVersionString', 'raw', join(app, 'Contents/Info.plist')]);
};
const running = () => {
  try { return run(...(windows ? ['tasklist', ['/NH', '/FI', 'IMAGENAME eq piaz-sweep-app.exe']] : ['pgrep', ['-lf', exe]])).includes('piaz-sweep-app'); } catch { return false; }
};
await until('version 0.0.1 is installed', 60, () => installed() === '0.0.1' && (!windows || existsSync(join(app, 'uninstall.exe'))));
if (windows) asUser(exe);
else spawn('open', [app], { stdio: 'ignore' });
await until('it runs', 30, running);
await until('it downloaded the new version by itself', 60, () => downloaded);
await sleep(3000); // time to check the signature
if (installed() !== '0.0.1') throw new Error('it was replaced while in use');
if (windows) run('taskkill', ['/IM', 'piaz-sweep-app.exe']);
else run('osascript', ['-e', 'tell application "Piaz Sweep" to quit']);
await until(`version ${version} is in place after closing it`, 60, () => installed() === version && !running());
if (!windows) run('codesign', ['--verify', '--deep', '--strict', app]);

// What is there now has to start and work.
const report = join(dir, 'check.json');
run(exe, [], { env: { ...process.env, PIAZ_SWEEP_PERF: report, PIAZ_SWEEP_PERF_ROOT: join(root, 'crates') }, timeout: 120e3, stdio: 'ignore' });
const { error, files } = JSON.parse(readFileSync(report));
if (error || !files) throw new Error('the new version does not work: ' + error);
console.log('ok: the new version starts and scans');
server.close();
rmSync(dir, { recursive: true, force: true });
