'use strict';
// scalpel's languages: English, the source, and four more (French, Spanish, German, Portuguese).
//
// The interface's words are written in English where they are made (tools/scalpel-ui.cjs, scalpel-hardware.cjs, the
// window's page) and passed through tr(): the English text is the key, its {name} placeholders filled from `vars`.
// tools/scalpel-strings.cjs holds the translations, a row a text: the English first, then each language in LANGS'
// order, so that a text and its translations are written, and read, together.
//
// The language is the model's (state.lang: --lang, L to change it, the window's picker): view(), update() and
// renderText() run within it, so that whatever they call says its words in it, and everything else (a test calling a
// function by itself, scalpel's own printout and JSON) stays in English. What is not translated is what names
// something: process roles, macOS's memory categories, V8's spaces, a frame's stages, units, programs.

const LANGS = ['en', 'fr', 'es', 'de', 'pt'];
const NAMES = { en: 'English', fr: 'Français', es: 'Español', de: 'Deutsch', pt: 'Português' };

const ROWS = require('./scalpel-strings.cjs');

/** Each language's translations, by English text. */
const DICTS = Object.fromEntries(LANGS.slice(1).map((lang, i) => [lang, Object.fromEntries(ROWS.map((row) => [row[0], row[i + 1]]))]));

let current = 'en';
/** While a test records (record()): every text asked, and the ones the language had no translation of. */
let asked = null;
let missed = null;

const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
const langOf = (lang) => (LANGS.includes(lang) ? lang : 'en');

/** A text's {name} placeholders filled from `vars` (one `vars` does not have is left as it is). */
function fill(text, vars) {
  return vars ? String(text).replace(/\{(\w+)\}/g, (m, k) => (has(vars, k) ? String(vars[k]) : m)) : String(text);
}

/** An English text in the current language, its placeholders filled; the English where it has no translation. */
function tr(text, vars) {
  if (asked) asked.add(text);
  let out = text;
  if (current !== 'en') {
    const d = DICTS[current];
    if (has(d, text)) out = d[text];
    else if (missed) missed.add(text);
  }
  return fill(out, vars);
}

/** One of two texts, for one and for any other number, `n` given to it as {n}. */
function trn(n, one, many, vars = {}) {
  return tr(n === 1 ? one : many, { n, ...vars });
}

/** `fn` run with the language set to `lang`, the one before put back after (on a throw too). */
function within(lang, fn) {
  const was = current;
  current = langOf(lang);
  try {
    return fn();
  } finally {
    current = was;
  }
}

/** What goes between a label and what it says: French puts an unbreakable space before its colon. */
const colon = () => (current === 'fr' ? '\u00a0: ' : ': ');

/** The language after `lang`, in LANGS' order (L's). */
const nextLang = (lang) => LANGS[(LANGS.indexOf(langOf(lang)) + 1) % LANGS.length];

/** A language's translations by English text, for the window's page: none for English. */
const dictionary = (lang) => (langOf(lang) === 'en' ? {} : DICTS[lang]);

/** For the tests: the texts asked and missed while `fn` ran. */
function record(fn) {
  const was = [asked, missed];
  asked = new Set();
  missed = new Set();
  try {
    fn();
    return { asked, missed };
  } finally {
    [asked, missed] = was;
  }
}

module.exports = { LANGS, NAMES, ROWS, DICTS, tr, trn, fill, colon, within, langOf, nextLang, dictionary, record, current: () => current };
