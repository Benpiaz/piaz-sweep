// Signs the files the app updates itself with and writes latest.json, which every installed copy reads.
//   node tools/release/latest-json.mjs <folder with the files> <version> [address of the files]
// Needs TAURI_SIGNING_PRIVATE_KEY (or …_PATH) and TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
import { execFileSync } from 'node:child_process';
import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const FILES = {
  'windows-x86_64': 'PiazSweep-windows-x64-setup.exe',
  'darwin-aarch64': 'PiazSweep-macos-arm64.app.tar.gz',
  'darwin-x86_64': 'PiazSweep-macos-x64.app.tar.gz',
};
// An exact version, because it handles the signing key.
export const CLI = process.env.TAURI_CLI || '@tauri-apps/cli@2.13.1';
/** Runs the Tauri command line. */
export const tauri = (args, options = {}) => {
  // On Windows npx is a script that only a shell can start, so arguments must need no quoting there.
  const windows = process.platform === 'win32';
  if (windows && args.some(a => /[\s"&|<>^%]/.test(a))) throw new Error('needs quoting: ' + args);
  return execFileSync('npx', ['--yes', CLI, ...args], { stdio: ['ignore', 'ignore', 'inherit'], shell: windows, ...options });
};

const lines = base64 => Buffer.from(base64, 'base64').toString().split('\n');
/** Whether the app, which only knows `pubkey`, will accept the file as this version. If not, no copy could update. */
export function accepted(file, signature, pubkey, version) {
  const key = Buffer.from(lines(pubkey)[1], 'base64'), text = lines(signature), sig = Buffer.from(text[1], 'base64');
  if (!key.subarray(2, 10).equals(sig.subarray(2, 10))) return false;
  const spki = Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]);
  const publicKey = createPublicKey({ key: spki, format: 'der', type: 'spki' });
  // The comment names the version and has a signature of its own.
  const comment = text[2].replace(/^trusted comment: /, '');
  return comment.split('\t').includes('version:' + version)
    && verify(null, createHash('blake2b512').update(file).digest(), publicKey, sig.subarray(10))
    && verify(null, Buffer.concat([sig.subarray(10), Buffer.from(comment)]), publicKey, Buffer.from(text[3], 'base64'));
}

/** Signs those of FILES that are in `dir` and writes `dir`/latest.json. Returns the systems it covers. */
export function writeManifest(dir, version, base, pubkey) {
  const platforms = {};
  for (const [system, name] of Object.entries(FILES)) {
    const path = join(dir, name);
    if (!existsSync(path)) continue;
    // Bound to the version: the app refuses a latest.json that offers an old file as a new version.
    tauri(['signer', 'sign', '--app-version', version, path]);
    const signature = readFileSync(path + '.sig', 'utf8').trim();
    rmSync(path + '.sig');
    if (!accepted(readFileSync(path), signature, pubkey, version)) throw new Error(`${name}: the app would not accept this signature`);
    platforms[system] = { url: `${base}/${name}`, signature };
  }
  writeFileSync(join(dir, 'latest.json'), JSON.stringify({ version, pub_date: new Date().toISOString(), platforms }, null, 2) + '\n');
  return Object.keys(platforms);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [dir, version, base = `https://github.com/Benpiaz/piaz-sweep/releases/download/v${version}`] = process.argv.slice(2);
  const conf = JSON.parse(readFileSync(new URL('../../crates/app/tauri.conf.json', import.meta.url)));
  const done = writeManifest(dir, version, base, conf.plugins.updater.pubkey);
  const missing = Object.keys(FILES).filter(s => !done.includes(s));
  if (missing.length) throw new Error('no file for ' + missing.join(', '));
  console.log(readFileSync(join(dir, 'latest.json'), 'utf8'));
}
