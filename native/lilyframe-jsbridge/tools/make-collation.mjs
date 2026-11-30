// Generates the collation table of src/dom/js/015-intl.js (the Intl the bridge gives an engine without one) from ICU's
// root collation, as node's Intl has it: node tools/make-collation.mjs. It rewrites the lines between the file's
// `<collation-table>` markers, and prints what it measured. The table's form is described where it is used.
//
// ICU gives no sort keys, only comparisons: the table is what the comparisons show. A character's primary is its rank
// among the base-sensitivity classes; a mark's secondary its rank among the marks (after 'a'); a letter that differs
// from its class's first at the accent level gets a pseudo-mark (a secondary-only element after it) whose weight is
// where it falls among the marks; tertiaries are ranks among a class's members of one secondary, lowercase at 2 and
// uppercase at 8 as ICU's are; an expansion (æ = a e, ½ = 1 ⁄ 2) is its letters' elements, a pseudo-mark and a tertiary.
import { readFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const compare = (o) => new Intl.Collator('en', o).compare;
const V = compare({}), A = compare({ sensitivity: 'accent' }), B = compare({ sensitivity: 'base' });
const IP = compare({ ignorePunctuation: true });
// The blocks the table covers (a character of them it does not list is ignorable): Latin (with the IPA, the spacing
// modifiers and the combining marks), Greek, Cyrillic, Latin Extended Additional, the general punctuation, super- and
// subscripts, the currency signs, the letterlike symbols, the number forms and the fullwidth ASCII and signs. Past
// them, 015-intl.js orders by kind.
const RANGES = [[0, 0x36f], [0x370, 0x3ff], [0x400, 0x52f], [0x1e00, 0x1eff], [0x2000, 0x20c0], [0x2100, 0x218f], [0xff01, 0xff5e], [0xffe0, 0xffe6]];
const isUpper = (c) => c !== c.toLowerCase();

const atoms = [];
for (const [lo, hi] of RANGES) {
  for (let cp = lo; cp <= hi; cp++) {
    const c = String.fromCodePoint(cp);
    if (!/\p{Assigned}/u.test(c) || c.normalize('NFD') !== c || V(c, '') === 0) continue;
    atoms.push(c);
  }
}
// Secondary-only marks: 'a' and a mark are base-equal to 'a'.
const marks = atoms.filter((c) => /\p{M}/u.test(c) && B('a' + c, 'a') === 0).sort((x, y) => A('a' + x, 'a' + y));
const markGroups = [];
for (const m of marks) {
  const g = markGroups[markGroups.length - 1];
  if (g && A('a' + g[0], 'a' + m) === 0) g.push(m); else markGroups.push([m]);
}
const isMark = new Set(marks);
// A pseudo-mark's weight: where `x` falls among `pre` + a mark + `post` at the accent level (even: a mark's own).
function pseudo(x, pre, post) {
  if (A(x, pre + post) === 0) return 0;
  for (let k = 0; k < markGroups.length; k++) {
    const r = A(x, pre + markGroups[k][0] + post);
    if (r === 0) return 4 + 2 * k;
    if (r < 0) return 3 + 2 * k;
  }
  return 5 + 2 * markGroups.length;
}
const alnum = '0123456789abcdefghijklmnopqrstuvwxyz';
const pairs = [];
for (const x of alnum) for (const y of alnum) pairs.push(x + y);
const rest = atoms.filter((c) => !isMark.has(c));
const expansions = new Map();
for (const c of rest) {
  const k = c.normalize('NFKD');
  if (k !== c && [...k].length > 1 && B(c, k) === 0) {
    expansions.set(c, k.normalize('NFD'));
    continue;
  }
  if (/\p{L}/u.test(c)) {
    const p = pairs.find((q) => B(c, q) === 0);
    if (p) expansions.set(c, isUpper(c) ? p.toUpperCase() : p);
  }
}
const classes = [];
for (const c of rest.filter((x) => !expansions.has(x)).sort(B)) {
  const g = classes[classes.length - 1];
  if (g && B(g[0], c) === 0) g.push(c); else classes.push([c]);
}

const MOD_TERTIARY = 0xe000, MOD_SECONDARY = 0xe100, SEPARATOR = '';
const mod = (base, n) => String.fromCharCode(base + n);
const classText = [];
for (const g of classes) {
  g.sort(V);
  const first = g[0];
  const sec = new Map(g.map((m) => [m, pseudo(m, first, '')]));
  const tert = new Map();
  const bySec = new Map();
  for (const m of g) {
    const s = sec.get(m);
    if (!bySec.has(s)) bySec.set(s, []);
    bySec.get(s).push(m);
  }
  for (const list of bySec.values()) {
    list.sort(V);
    const upperAt = list.findIndex(isUpper);
    let t = 2;
    list.forEach((m, i) => {
      if (i === 0) t = isUpper(m) ? 8 : 2;
      else if (i === upperAt && t < 8) t = 8;
      else t += 1;
      tert.set(m, t);
    });
  }
  classText.push(g.map((m) => m + (sec.get(m) ? mod(MOD_SECONDARY, sec.get(m)) : '')
    + (tert.get(m) !== (isUpper(m) ? 8 : 2) ? mod(MOD_TERTIARY, tert.get(m)) : '')).join(''));
}
const expansionText = [];
for (const [c, k] of expansions) {
  const ks = [...k];
  const w = pseudo(c, ks[0], ks.slice(1).join(''));
  let t = 0;
  if (w % 2 === 0) {
    const base = w ? ks[0] + markGroups[(w - 4) / 2][0] + ks.slice(1).join('') : k;
    const r = V(c, base);
    if (r > 0) t = isUpper(c) || V(c, base.toUpperCase()) > 0 ? 10 : 4;
    else if (r < 0) t = 1;
  }
  expansionText.push(c + k + (w ? mod(MOD_SECONDARY, w) : '') + (t ? mod(MOD_TERTIARY, t) : ''));
}
// Spaces and punctuation, which ignorePunctuation ignores: a prefix of the classes.
const variable = classes.findIndex((g) => IP('a' + g[0] + 'b', 'ab') !== 0);
if (classes.slice(variable).some((g) => IP('a' + g[0] + 'b', 'ab') === 0)) throw new Error('the variable classes are not a prefix');
const digits = classes.findIndex((g) => g[0] === '0');
for (let d = 1; d <= 9; d++) if (classes[digits + d][0] !== String(d)) throw new Error('the digits are not consecutive');
const currency = classes.findIndex((g) => /\p{Sc}/u.test(g[0]));

// A string literal of the source: printable characters as they are, the rest escaped.
const literal = (s) => "'" + [...s].map((c) => {
  const cp = c.codePointAt(0);
  if (c === "'" || c === '\\' || cp >= 0xe000 && cp <= 0xf8ff || /[\p{C}\p{Z}]/u.test(c) && c !== ' ') {
    return '\\u' + cp.toString(16).padStart(4, '0');
  }
  return c;
}).join('') + "'";
const versions = `ICU ${process.versions.icu}, CLDR ${process.versions.cldr}, Unicode ${process.versions.unicode}`;
const table = `    // <collation-table> Generated by tools/make-collation.mjs from ${versions}: do not edit.
    const COLLATION = {
      marks: ${literal(markGroups.map((g) => g.join('')).join(SEPARATOR))},
      classes: ${literal(classText.join(SEPARATOR))},
      expansions: ${literal(expansionText.join(SEPARATOR))},
      ranges: ${JSON.stringify(RANGES)},
      variable: ${variable}, digits: ${digits}, currency: ${currency},
    };
    // </collation-table>`;
const file = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'dom', 'js', '015-intl.js');
const source = readFileSync(file, 'utf8');
const start = source.indexOf('    // <collation-table>'), end = source.indexOf('// </collation-table>');
if (start < 0 || end < 0) throw new Error('015-intl.js has no <collation-table> markers');
writeFileSync(file, source.slice(0, start) + table + source.slice(end + '// </collation-table>'.length));
console.log(`${versions}: ${markGroups.length} mark weights, ${classes.length} primaries (${variable} variable, digits at ${digits}, currency at ${currency}), ${expansions.size} expansions, ${table.length} bytes`);
