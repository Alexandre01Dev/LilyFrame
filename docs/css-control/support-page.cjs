'use strict';
// Writes the comparison page from MDN's table, Edge's answers and ours to the questions of support-questions.js:
//   node support-page.cjs <data.json> <edge.json> <here.json> <where to write>     (support.py runs it)
// Two files: the one named (properties, selectors, rules, functions) and, beside it, <name>-values.md (each property's values).
const fs = require('node:fs'), path = require('node:path');
const [, , data, edgeFile, hereFile, to] = process.argv;
const read = (f) => JSON.parse(fs.readFileSync(f, 'utf8'));
const table = read(data), css = table.css, edge = read(edgeFile), here = read(hereFile);
global.window = {};
require('./support-questions.js');
const asked = new Map(window.QUESTIONS.map(([at, ...q], i) => [at, { q, edge: edge.answers[i], here: here.answers[i] }]));
const current = (b) => Object.entries(table.browsers[b].releases).filter(([, r]) => r.status === 'current').map(([v]) => v).pop();
const BROWSERS = ['chrome', 'safari', 'firefox'];

// Selectors our engine reads and that no element ever matches in a style sheet (features.py, `never`).
const features = fs.existsSync(path.join(__dirname, 'features.json')) ? read(path.join(__dirname, 'features.json')) : {};
const never = new Set((features.pseudo_classes || []).filter((s) => s.never).map((s) => s.name.replace(/^:+/, '').replace(/\(.*/, '')));

/** What MDN says of a browser: {text, has}. */
function said(support) {
  if (!support) return { text: '?', has: null };
  const list = [].concat(support).filter((s) => s.version_added && s.version_added !== 'preview' && !s.version_removed);
  const plain = (s) => !s.flags && !s.prefix && !s.alternative_name;
  const whole = list.find((s) => plain(s) && !s.partial_implementation);
  if (whole) return { text: String(whole.version_added), has: true };
  const part = list.find((s) => plain(s) && s.partial_implementation);
  if (part) return { text: `${part.version_added} (part)`, has: true };
  const other = list.find((s) => !s.flags);
  if (other) return { text: `${other.version_added} (\`${other.prefix || other.alternative_name}\`)`, has: false };
  return { text: list.length ? 'flag' : '–', has: false };
}
/** What our engine answers: yes, none (read, does nothing), no, or null where nothing proves it. */
function ours(at, compat) {
  const a = asked.get(at);
  if (!a) return null;
  const parts = at.split('.'), whole = parts[0] === 'properties' && parts.length === 2;
  if (parts[0] === 'selectors' && parts.length === 2 && never.has(parts[1])) return a.here === '1' ? 'none' : 'no';
  const chromium = said(compat.support.chrome).has || said(compat.support.edge).has;
  if (!whole && chromium !== (a.edge === '1')) return null; // (The question is not a good one.)
  if (a.here === '1') return 'yes';
  if (a.here === '2') return 'none';
  // (A value of a property that is read and does nothing: the generator of the control page has it read as Edge reads it.)
  if (parts[0] === 'properties' && !whole && asked.get(parts.slice(0, 2).join('.'))?.here === '2') return 'none';
  return a.here === '0' ? 'no' : null;
}
const WORDS = { yes: '**yes**', none: 'read, no effect', no: 'no' };
const entries = [];
const walk = (o, at) => {
  for (const k in o) {
    if (k === '__compat' || !o[k] || typeof o[k] !== 'object') continue;
    const here = [...at, k], c = o[k].__compat;
    if (c) entries.push({ at: here.join('.'), parts: here, c, ours: ours(here.join('.'), c), theirs: BROWSERS.map((b) => said(c.support[b])), old: !!(c.status?.deprecated || c.status?.standard_track === false) });
    walk(o[k], here);
  }
};
walk(css, []);

const out = [], values = [];
const cell = (s) => String(s).replace(/\|/g, '\\|');
const line = (w, name, e) => w.push(`| ${name}${e.old ? ' †' : ''} | ${e.ours ? WORDS[e.ours] : 'not tested'} | ${e.theirs.map((t) => cell(t.text)).join(' | ')} |`);
const head = (w, name) => w.push(`| ${name} | here | Chrome | Safari | Firefox |`, '|---|---|---|---|---|');
const GROUPS = [
  ['Properties', (e) => e.parts[0] === 'properties' && e.parts.length === 2], ['Values of properties', (e) => e.parts[0] === 'properties' && e.parts.length > 2],
  ['Selectors', (e) => e.parts[0] === 'selectors'], ['Rules, descriptors, media features', (e) => e.parts[0] === 'at-rules'], ['Functions, units, types', (e) => e.parts[0] === 'types'],
];
const day = new Date().toISOString().slice(0, 10), of = (list, f) => list.filter(f).length;
out.push('# What we take of CSS, beside Chrome, Safari and Firefox', '');
out.push(`Made by [\`css-control/support.py\`](css-control/support.py) on ${day}; to be made again, never edited by hand. Every CSS entry of MDN's table of browsers is in it: ${entries.length}.`, '');
out.push(`- **here**: what our engine answers when asked, entry by entry, on Windows. \`yes\`: it takes it, and claims to do something with it. \`read, no effect\`: a page gets back what it wrote, nothing is done with it. \`no\`: refused. \`not tested\`: no question could be asked by a program, or Edge, asked the same, answered otherwise than MDN says of it.`);
out.push(`- **Chrome, Safari, Firefox**: the version each has it since, from MDN's [browser-compat-data](https://github.com/mdn/browser-compat-data) ${table.__meta.version} (${table.__meta.timestamp.slice(0, 10)}), for which the current versions are Chrome ${current('chrome')}, Safari ${current('safari')} and Firefox ${current('firefox')}. They were not measured here. \`–\`: does not have it. \`flag\`: only when switched on. \`(part)\`: in part. A name in brackets: under that prefix or name alone.`);
out.push('- **†**: deprecated, or in no standard.', '');
out.push('`yes` does not say that every pixel is the same as in Edge. That is what the [control page](css-control.md) checks, value by value.', '');
out.push('## In short', '', 'Of the entries our engine was asked, those each browser has without a prefix or a flag:', '');
out.push('| | asked | here | Chrome | Safari | Firefox | here, read with no effect | not tested |', '|---|---:|---:|---:|---:|---:|---:|---:|');
const count = (name, list) => {
  const t = list.filter((e) => e.ours), share = (n) => `${n} (${t.length ? Math.round((n * 100) / t.length) : 0}%)`;
  out.push(`| ${name} | ${t.length} | ${share(of(t, (e) => e.ours === 'yes'))} | ${BROWSERS.map((_, b) => share(of(t, (e) => e.theirs[b].has))).join(' | ')} | ${of(t, (e) => e.ours === 'none')} | ${list.length - t.length} |`);
};
for (const [name, f] of GROUPS) count(name, entries.filter(f));
count('**All**', entries); count('All, but † left out', entries.filter((e) => !e.old));

const name = (e) => {
  const [kind, a, ...rest] = e.parts;
  if (kind === 'properties') return `\`${a}\`${rest.length ? `: ${rest.map((r) => (r.includes('_') ? r.replaceAll('_', ' ') : `\`${r}\``)).join(', ')}` : ''}`;
  if (kind === 'at-rules') return `\`@${a}\`${rest.length ? ` ${rest.map((r) => (r.includes('_') ? r.replaceAll('_', ' ') : `\`${r}\``)).join(': ')}` : ''}`;
  if (kind === 'selectors') { const q = asked.get(`selectors.${a}`)?.q; const n = q && q[0] === 's' ? q[1] : q ? `:${a}` : a; return `\`${n}\`${rest.length ? ` ${rest.map((r) => r.replaceAll('_', ' ')).join(', ')}` : ''}`; }
  return `\`${a}\`${rest.length ? ` ${rest.map((r) => (r.includes('_') ? r.replaceAll('_', ' ') : `\`${r}\``)).join(', ')}` : ''}`;
};
const listed = (title, words, f) => {
  const list = entries.filter((e) => !e.old && f(e));
  out.push('', `## ${title}`, '', `${words} ${list.length} entries.`, '');
  // (A property that is in the list has its values with it.)
  const whole = new Set(list.filter((e) => e.parts.length === 2).map((e) => e.at)), by = new Map();
  for (const e of list) { const up = e.parts.slice(0, 2).join('.'); if (e.parts.length > 2 && whole.has(up)) continue; const kind = GROUPS.find(([, g]) => g(e))[0]; by.set(kind, [...(by.get(kind) || []), name(e)]); }
  for (const [kind, names] of by) out.push(`- **${kind}** (${names.length}): ${names.join(', ')}`);
};
listed('Here, and in neither Safari nor Firefox', 'Our engine and Chrome have these (a property stands for its values too):', (e) => e.ours === 'yes' && e.theirs[0].has && !e.theirs[1].has && !e.theirs[2].has);
listed('In all three, and not here', 'What sites may count on, and that we refuse or do nothing with:', (e) => (e.ours === 'no' || e.ours === 'none') && e.theirs.every((t) => t.has));
listed('In Chrome alone, and not here', 'Newer, rarely used yet:', (e) => (e.ours === 'no' || e.ours === 'none') && e.theirs[0].has && !e.theirs.every((t) => t.has));
const beside = `${path.basename(to, '.md')}-values.md`;
out.push('', '## Properties', '', `Their values are in [${beside}](${beside}).`, ''); head(out, 'property');
for (const e of entries.filter(GROUPS[0][1])) line(out, name(e), e);
for (const [title, f] of GROUPS.slice(2)) { out.push('', `## ${title}`, ''); head(out, 'entry'); for (const e of entries.filter(f)) line(out, name(e), e); }
values.push('# The values of each property, beside Chrome, Safari and Firefox', '', `Made with [${path.basename(to)}](${path.basename(to)}), which says what the words mean.`, ''); head(values, 'value');
for (const e of entries.filter(GROUPS[1][1])) line(values, name(e), e);
fs.writeFileSync(to, out.join('\n') + '\n');
fs.writeFileSync(path.join(path.dirname(to), beside), values.join('\n') + '\n');
console.log(out.slice(12, 24).join('\n'));
