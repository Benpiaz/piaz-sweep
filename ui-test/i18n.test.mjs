// Every text of the app has a translation in every locale file, and no locale file holds leftovers.
// Run `node ui-test/i18n.test.mjs --missing vi` to list what a language still lacks.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = path => readFileSync(root + path, 'utf8');
const files = (dir, ext) =>
  readdirSync(root + dir, { recursive: true, withFileTypes: true })
    .filter(f => f.isFile() && f.name.endsWith(ext))
    .map(f => `${f.parentPath}/${f.name}`);

/** All texts the sources ask for. */
function wanted() {
  const out = new Set();
  // Rust: tr!("…"). The escapes used there (\\ and \") mean the same in JSON.
  for (const path of files('crates', '.rs')) {
    const src = readFileSync(path, 'utf8').split('#[cfg(test)]')[0];
    for (const m of src.matchAll(/\btr!\(\s*"((?:[^"\\]|\\.)*)"\s*\)/g)) out.add(JSON.parse(`"${m[1]}"`));
  }
  const js = read('ui/app.js');
  for (const m of js.matchAll(/\bt\('((?:[^'\\]|\\.)*)'/g)) out.add(m[1]);
  for (const m of js.matchAll(/\btn\([^']*?'([^']*)', '([^']*)'/g)) out.add(m[1]).add(m[2]);
  // Texts kept in tables and translated where they are shown.
  for (const m of js.matchAll(/\blabel: '([^']*)'/g)) out.add(m[1]);
  for (const m of js.match(/const RISK = .*/)[0].matchAll(/, '([^']*)'\]/g)) out.add(m[1]);
  for (const m of read('ui/index.html').matchAll(/ data-t(?:-title|-label)?="([^"]*)"/g)) out.add(m[1]);
  return out;
}

const locales = readdirSync(root + 'locales').filter(f => f.endsWith('.json'));
const at = process.argv.indexOf('--missing');
if (at > 0) {
  const have = JSON.parse(read(`locales/${process.argv[at + 1]}.json`));
  console.log([...wanted()].filter(k => !(k in have)).map(k => JSON.stringify(k)).join('\n'));
} else {
  test('the scripts and pages ask for a sensible number of texts', () => assert.ok(wanted().size > 200));

  for (const file of locales) {
    test(`${file} is complete and has no leftovers`, () => {
      const have = Object.keys(JSON.parse(read(`locales/${file}`))), want = wanted();
      assert.deepEqual([...want].filter(k => !have.includes(k)), [], 'missing translations');
      assert.deepEqual(have.filter(k => !want.has(k)), [], 'translations nothing uses');
    });
  }

  test('placeholders and plurals are filled in', () => {
    const { setLanguage, t, tn } = createRequire(import.meta.url)('../ui/i18n.js');
    setLanguage('en');
    assert.equal(t('{a} of {b}', { a: 1, b: 'two' }), '1 of two');
    assert.equal(tn(1, '{n} item', '{n} items'), '1 item');
    assert.equal(tn(12345, '{n} item', '{n} items'), '12,345 items');
    setLanguage('vi', { '{n} items': '{n} mục' });
    assert.equal(tn(12345, '{n} item', '{n} items'), '12.345 mục');
    assert.equal(t('not translated'), 'not translated');
  });
}
