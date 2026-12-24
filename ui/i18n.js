'use strict';
// Texts and number formats in the chosen language. The English text is the key; translations come from
// locales/<code>.json through the backend, so the window and the engine share one file per language.

let STRINGS = {};
// Formatters are created once per language: making one per row is the slowest part of drawing a list.
let nf, NF, df;

function setLanguage(code, strings) {
  STRINGS = strings || {};
  const locale = { en: 'en-US', vi: 'vi-VN' }[code] || code;
  nf = new Intl.NumberFormat(locale);
  NF = [0, 1, 2].map(d => new Intl.NumberFormat(locale, { minimumFractionDigits: d, maximumFractionDigits: d }));
  df = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long', year: 'numeric' });
}

/** Translates `text` and fills in its `{name}` placeholders. */
function t(text, vars) {
  const s = STRINGS[text] ?? text;
  return vars ? s.replace(/\{(\w+)\}/g, (m, k) => k in vars ? vars[k] : m) : s;
}

/** Like `t`, picking the singular or plural text. `{n}` is the formatted number. */
const tn = (n, one, many, vars) => t(n === 1 ? one : many, { n: nf.format(n), ...vars });

/** Fills in the fixed texts of the page: data-t (text), data-t-title, data-t-label. */
function translatePage(root) {
  for (const el of root.querySelectorAll('[data-t]')) el.textContent = t(el.dataset.t);
  for (const el of root.querySelectorAll('[data-t-title]')) el.title = t(el.dataset.tTitle);
  for (const el of root.querySelectorAll('[data-t-label]')) el.setAttribute('aria-label', t(el.dataset.tLabel));
}

if (typeof module !== 'undefined') module.exports = { setLanguage, t, tn };
