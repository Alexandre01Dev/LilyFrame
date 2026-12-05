// Writes docs/fidelity.md (plan L9: layout to 0.5 px, pixels with a tolerance per case, text ink line by line).
// node generate.mjs <conformance-data> <run> <out.md> <run.json>
// run.json: { "date", "csHost", "core", "froglight", "edge", "machine", "notes": [] }
// Inputs: report/<run>/bench-data.json (analyze.mjs: boxes, approximations, what is not drawn), report/<run>/fidelity-data.json
// (compare.mjs: pixels and text ink per host), tolerances.json beside this script.
import fs from 'node:fs';
import path from 'node:path';
const [R, RUN, OUTMD, RUNJSON] = process.argv.slice(2);
const HERE = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const bench = JSON.parse(fs.readFileSync(path.join(R, 'report', RUN, 'bench-data.json'), 'utf8'));
const fid = JSON.parse(fs.readFileSync(path.join(R, 'report', RUN, 'fidelity-data.json'), 'utf8'));
const tol = JSON.parse(fs.readFileSync(path.join(HERE, 'tolerances.json'), 'utf8'));
const run = JSON.parse(fs.readFileSync(RUNJSON, 'utf8'));
const f = (v, d = 1) => v == null || Number.isNaN(v) ? '–' : v.toFixed(d);
const pct = v => v == null ? '–' : f(v) + ' %';
const mean = a => { const v = a.filter(x => x != null); return v.length ? v.reduce((s, x) => s + x, 0) / v.length : null; };
const median = a => { const v = a.filter(x => x != null).sort((x, y) => x - y); return v.length ? v[Math.floor(v.length / 2)] : null; };

// Known causes: what the bench reports on a page, the gap it is, and who has it.
const CAUSES = [
  [/word-wrap|overflow-wrap|word-break/, 'long words not broken (`overflow-wrap`, `word-break: break-word`)', 'core: line breaking'],
  [/^transform/, '2D transforms approximated', 'core: transforms in the display list and hit-testing; hosts: drawing'],
  [/^(width|height|left|top|bottom|right|max-width|min-width|max-height|min-height|text-indent|column-width|font-size|margin[\w-]*|padding[\w-]*|gap): <value>/, '`calc()`/`min()`/`max()`/`clamp()` lengths', 'core: computed lengths at layout'],
  [/position: sticky/, '`position: sticky`', 'core'],
  [/overflow-x|overflow-y/, 'overflow per axis', 'core'],
  [/(?:^<svg>)|(?:inline <svg> pictures)/, 'inline SVG (size, `symbol`/`use`, drawing)', 'C# host LilySvg, FrogLight svg.rs'],
  [/background gradient/, 'CSS gradients not drawn', 'hosts: drawing'],
  [/^opacity/, 'group opacity', 'hosts; engine: layers faded twice under Edge text (local_f88054da)'],
  [/list-item markers|list-style-image/, 'list markers', 'core marker boxes, hosts drawing'],
  [/font: var|var\(/, '`var()` in shorthands', 'C# compiler cascade (and its Rust port)'],
  [/-webkit-|text-align: -webkit/, "Chromium's prefixed aliases", 'compiler'],
  [/filter|text-shadow|backdrop|clip-path|mask|line-through|dashed on rounded|differ per side/, 'effects not drawn', 'display list + hosts'],
  [/:has\(|:indeterminate|:invalid|:placeholder-shown|:checked/, 'state selectors approximated', 'compiler'],
  [/block inside an inline/, 'a block inside an inline box', 'core (CSS 2.1 §9.2.1.1)'],
  [/declarative shadow DOM|template shadowrootmode/, 'declarative shadow DOM', 'HTML reader (C# and Rust)'],
  [/<canvas>/, '`<canvas>` (drawn by scripts)', 'JS bridge'],
  [/^<(input|select|textarea|progress|meter|button|img|picture|video|iframe|math)>/, 'replaced or form element approximated', 'compiler/hosts'],
  [/::first-letter|::first-line/, '`::first-letter`/`::first-line`', 'compiler'],
  [/^columns|^column-/, 'multicolumn values approximated', 'core'],
  [/word-spacing/, '`word-spacing`', 'core: text'],
  [/border-(start|end)-(start|end)-radius/, 'logical corner radii', 'compiler'],
  [/::marker content/, '`::marker` content', 'compiler/core'],
  [/hyphens: auto/, 'automatic hyphenation', 'core: text'],
  [/images that may not load/, 'images missing from the saved page', 'corpus (not a host gap)'],
  [/^translate|^rotate|^scale/, '2D transforms approximated', 'core: transforms in the display list and hit-testing; hosts: drawing'],
  [/mix-blend-mode|elliptical border-radius/, 'effects not drawn', 'display list + hosts'],
  [/list-style-position/, 'list markers', 'core marker boxes, hosts drawing'],
  [/shape-outside/, '`shape-outside`', 'core: floats'],
  [/^generated content/, 'generated content (quotes, counters, images)', 'compiler'],
  [/^grid-template/, 'grid track values', 'core'],
  [/^container/, 'container queries (`container`, `container-type`)', 'core: container sizes; compiler'],
  [/border-image|dotted on rounded|box-decoration-break/, 'effects not drawn', 'display list + hosts'],
  [/image-set/, '`image-set()` backgrounds', 'compiler'],
  [/^text-|^line-break|^font-stretch|^font:|^text-decoration/, 'other text properties', 'core text / compiler'],
  [/^transition/, null, null], // shown at rest: no gap on a capture at rest
];
const causeOf = k => { for (const [re, label, who] of CAUSES) if (re.test(k)) return label ? { label, who } : null; return { label: k, who: 'not classified yet' }; };
function gaps(s) {
  const m = new Map();
  for (const [k, v] of [...Object.entries(s.reasons || {}), ...Object.entries(s.notDrawn || {})]) {
    const c = causeOf(k); if (!c) continue;
    const e = m.get(c.label) || { ...c, n: 0 }; e.n += v; m.set(c.label, e);
  }
  for (const p of s.page || []) { const c = causeOf(p); if (c) { const e = m.get(c.label) || { ...c, n: 0 }; e.n += 1; m.set(c.label, e); } }
  if (s.status?.some(x => /documents differ/.test(x))) m.set('walks differ', { label: 'the walks differ: no box compared', who: 'bench/HTML reader', n: 1e6 });
  return [...m.values()].sort((a, b) => b.n - a.n);
}
const CAT_EN = { 'Landing pages': 'Landing pages', 'Blogs et articles longs': 'Blogs and long articles', 'Docs techniques': 'Technical docs',
  'E-commerce': 'E-commerce', 'Tableaux de bord et admin': 'Dashboards and admin', 'Portfolios et galeries': 'Portfolios and galleries',
  'Actualités': 'News', 'Wiki': 'Wiki', 'Forums': 'Forums', 'Mail et chat': 'Mail and chat', 'Formulaires': 'Forms', 'Tarifs': 'Pricing',
  "Pages d'erreur": 'Error pages', 'E-mails HTML': 'HTML e-mails', 'Pages de framework': 'Framework pages', 'Mise en page': 'Layout',
  'Typographie': 'Typography', 'Médias': 'Media', 'Effets CSS': 'CSS effects', 'Très gros sites': 'Very big sites',
  'Apps JavaScript': 'JavaScript apps', 'Tests unitaires (existants)': 'Unit test pages' };
const en = c => CAT_EN[c] || c;
const thresholds = (name, cat) => ({ ...tol.defaults, ...(tol.categories[cat] || {}), ...(tol.pages[name] || {}) });

const rows = [];
for (const s of bench) {
  const p = fid[s.name] || { hosts: {} }, th = thresholds(s.name, s.category);
  const cs = p.hosts.cs, fl = p.hosts.fl;
  const boxes = s.rel05 ?? null;
  const verdict = h => {
    if (!h) return null;
    const v = { boxes: boxes == null ? null : boxes >= th.boxes, pixels: h.within8 >= th.pixels, text: h.linesMatch == null ? null : h.linesMatch >= th.text };
    v.all = v.boxes !== false && v.pixels && v.text !== false && v.boxes !== null;
    return v;
  };
  // A cause found in the pictures (run.json findings[].pageList) heads the page's gaps.
  const g = gaps(s);
  for (const x of run.findings || []) if ((x.pageList || []).includes(s.name)) g.unshift({ label: x.short || x.gap, who: x.who, n: 2e6 });
  rows.push({ s, p, th, cs, fl, boxes, vcs: verdict(cs), vfl: verdict(fl), gaps: g });
}
const real = rows.filter(r => r.s.category !== 'Apps JavaScript');
const L = [];
L.push('# Fidelity: LilyFrame native against Chromium (Edge 158)', '');
L.push(`Generated by \`scripts/fidelity/generate.mjs\` on ${run.date} from the site corpus bench (plan milestone **L9**: layout to 0.5 px, pixels`,
  'with a tolerance per case, text compared by its ink line by line). Do not edit by hand: change the corpus, the tolerances',
  '(`scripts/fidelity/tolerances.json`) or the hosts, and generate it again.', '');
L.push('| | |', '|---|---|',
  `| C# host (FrogEngine-Csharp) | \`${run.csHost}\` |`, `| Core (\`lilyframe_ui\`) | \`${run.core}\` |`, `| FrogLight | \`${run.froglight}\` |`,
  `| Reference | ${run.edge} |`, `| Pages | ${rows.length} (${real.length} static pages + ${rows.length - real.length} JavaScript apps measured without their scripts) |`,
  `| Machine | ${run.machine} |`, '');
L.push('## How it is measured', '');
L.push(`- **Corpus**: \`conformance-data/sites\` (${rows.length} real-world pages: permissive templates made self-contained, original pages, very big saved`,
  '  pages, JavaScript apps; index `sites/CORPUS.md`). Nothing loads from outside a page\'s folder.',
  '- **Layout**: `LilyFrameConformance --site` compiles each page best effort, lays it out with the core and compares every element\'s box',
  '  with Edge\'s (headless, scripts blocked, 1000×1000 frame). *Boxes* is the share of elements whose box relative to its parent (position in',
  '  it and size) is Edge\'s within **0.5 px**. FrogLight compiles and lays out the same document (its compiler is byte-identical to the C#',
  '  one and both use the same core): the boxes are the same for both hosts.',
  '- **Pixels**: the native window captured hidden at the bench\'s scrolls (the top of the page, then the top of each section) — the C# host',
  '  with `LilyFrameDesktop --site … --size 1000x1000 --scroll y --capture`, FrogLight from the page\'s bundle (`LilyFrameDesktop --bundle`,',
  '  since FrogLight\'s own `--site` does not decode images yet) — against **Edge 158 drawn by the GPU** (the site bench\'s own screenshots',
  '  use `--disable-gpu`, whose CPU text raster is not what users see). *Pixels* is the share of pixels within 8 of Edge\'s on their most',
  '  distant channel, averaged over the captures.',
  '- **Text**: every text line Edge lays out (`Range.getClientRects` per text node, at each capture) is looked at in both pictures. Its ink is',
  '  every pixel further than 48 from the line\'s background; a line *matches* when its ink\'s bounding box is Edge\'s within 1 px on every side',
  '  and 90 % of its pixels are within 8. *Text* is the share of matching lines.',
  '- **Tolerances per case** (`scripts/fidelity/tolerances.json`): defaults ' + `boxes ≥ ${tol.defaults.boxes} %, pixels ≥ ${tol.defaults.pixels} %, text ≥ ${tol.defaults.text} %` + ';',
  '  stricter for the hand-written test pages, looser for very big pages, media and a few named pages, each with its reason. A page whose',
  '  boxes could not be compared is *not measured* for boxes, never passed.');
for (const n of run.notes || []) L.push(`- ${n}`);
L.push('');
// Summary.
const hostSummary = (key, vkey, label) => {
  const set = real.filter(r => r[key]);
  const m = k => mean(set.map(r => r[key][k])), md = k => median(set.map(r => r[key][k]));
  const pass = c => set.filter(r => r[vkey]?.[c]).length;
  return `| ${label} | ${set.length} | ${pass('boxes')} | ${pass('pixels')} | ${pass('text')} | ${pass('all')} | ${pct(m('within8'))} / ${pct(md('within8'))} | ${pct(m('identical'))} | ${pct(m('linesMatch'))} / ${pct(md('linesMatch'))} | ${pct(m('linesInk1'))} | ${pct(m('linesDrawn'))} |`;
};
const measuredBoxes = real.filter(r => r.boxes != null);
L.push('## Summary', '');
L.push(`Layout, both hosts: boxes measured on ${measuredBoxes.length} of ${real.length} static pages; share of boxes within 0.5 px relative to the parent: mean ${pct(mean(measuredBoxes.map(r => r.boxes)))}, median ${pct(median(measuredBoxes.map(r => r.boxes)))}; within 4 px: mean ${pct(mean(measuredBoxes.map(r => r.s.rel4)))}.`, '');
L.push('| host | pages captured | pass boxes | pass pixels | pass text | pass all three | pixels within 8 (mean / median) | identical pixels | text lines matching (mean / median) | ink box within 1 px | text drawn like Edge once aligned |',
  '|---|---|---|---|---|---|---|---|---|---|---|', hostSummary('cs', 'vcs', 'C# (LilyFrameDesktop)'), hostSummary('fl', 'vfl', 'FrogLight'), '');
const par = real.filter(r => r.p.parity);
if (par.length) {
  const same = par.filter(r => r.p.parity.identical >= 99.99).length;
  const diff = par.filter(r => r.p.parity.within8 < 99).sort((a, b) => a.p.parity.within8 - b.p.parity.within8);
  L.push(`**Host parity** (FrogLight's picture against the C# host's, same captures): ${same} of ${par.length} pages identical to the pixel; mean ${pct(mean(par.map(r => r.p.parity.within8)))} of pixels within 8.` +
    (diff.length ? ` Pages where they part by more than 1 %: ${diff.slice(0, 20).map(r => `\`${r.s.name}\` (${f(r.p.parity.within8)} %)`).join(', ')}${diff.length > 20 ? '…' : ''}.` : ''), '');
}
// Group opacity under Edge text.
const og = real.filter(r => (r.p.groupOpacity || 0) > 0);
const ogGray = og.filter(r => r.p.hosts.csgray);
L.push('## Group opacity under Edge text (engine bug)', '');
L.push(`With the engine's Edge text (the default, \`FROG_TEXT_RENDERING=edge\`) the layers of group opacity are faded twice: a bug of the engine, being fixed by the Direct3D session (\`local_f88054da\`). ${og.length} static pages have at least one element of group opacity below 1 in Edge.` +
  (ogGray.length ? ` They were captured again under \`FROG_TEXT_RENDERING=grayscale\`:` : ''), '');
if (ogGray.length) {
  L.push('| page | elements of group opacity | C# pixels, Edge text | C# pixels, grayscale text | FrogLight pixels, Edge text | FrogLight pixels, grayscale text |', '|---|---|---|---|---|---|');
  for (const r of ogGray.sort((a, b) => (b.p.hosts.csgray.within8 - b.cs?.within8) - (a.p.hosts.csgray.within8 - a.cs?.within8)))
    L.push(`| \`${r.s.name}\` | ${r.p.groupOpacity} | ${pct(r.cs?.within8)} | ${pct(r.p.hosts.csgray.within8)} | ${pct(r.fl?.within8)} | ${pct(r.p.hosts.flgray?.within8)} |`);
  L.push('', 'Grayscale text costs pixels on every line of text (Edge draws ClearType), so a page that gains under grayscale is one where the doubled fade costs more than the text.', '');
}
// By category.
L.push('## By category', '');
L.push('| category | pages | boxes within 0.5 px | C# pixels within 8 | FrogLight pixels within 8 | C# text lines matching | pass all (C#) |', '|---|---|---|---|---|---|---|');
const cats = [...new Set(rows.map(r => r.s.category))];
for (const c of cats.map(c => [c, rows.filter(r => r.s.category === c)]).sort((a, b) => (mean(a[1].map(r => r.cs?.within8)) ?? 0) - (mean(b[1].map(r => r.cs?.within8)) ?? 0)).map(x => x[0])) {
  const a = rows.filter(r => r.s.category === c);
  L.push(`| ${en(c)} | ${a.length} | ${pct(mean(a.map(r => r.boxes)))} | ${pct(mean(a.map(r => r.cs?.within8)))} | ${pct(mean(a.map(r => r.fl?.within8)))} | ${pct(mean(a.map(r => r.cs?.linesMatch)))} | ${a.filter(r => r.vcs?.all).length} / ${a.length} |`);
}
L.push('');
// Causes found by looking at the pictures (the bench reports nothing on them).
if ((run.findings || []).length) {
  L.push('## Causes found in the pictures', '', "Gaps the bench does not report on any element, found by comparing the captures with Edge's by eye and with the text measure.", '');
  L.push('| gap | pages | who | evidence |', '|---|---|---|---|');
  for (const x of run.findings) L.push(`| ${x.gap} | ${x.pages} | ${x.who} | ${x.evidence} |`);
  L.push('');
}
// Gaps across the corpus.
const gm = new Map();
for (const r of real) for (const g of r.gaps.filter(g => g.n < 2e6)) { const e = gm.get(g.label) || { label: g.label, who: g.who, pages: 0, n: 0, list: [] }; e.pages++; e.n += g.n >= 1e6 ? 0 : g.n; e.list.push(r.s.name); gm.set(g.label, e); }
L.push('## Main gaps and their known causes', '', 'Counted over the static pages, from what the bench reports on each page (elements approximated by the compiler, or not drawn by the host).', '');
L.push('| gap | pages | elements | who | examples |', '|---|---|---|---|---|');
for (const g of [...gm.values()].sort((a, b) => b.pages - a.pages || b.n - a.n)) L.push(`| ${g.label} | ${g.pages} | ${g.n || '–'} | ${g.who} | ${g.list.slice(0, 5).map(x => '`' + x + '`').join(', ')} |`);
L.push('');
// Per page.
const mark = v => v == null ? '–' : v ? '✓' : '✗';
L.push('## Pages', '', 'Thresholds are *boxes / pixels / text*; a verdict is ✓ when the page reaches its thresholds on all three for that host (– : not measured).', '');
L.push('| page | category | boxes within 0.5 px | C# pixels | FrogLight pixels | C# text | FrogLight text | thresholds | C# | FrogLight | main gaps (known cause) |', '|---|---|---|---|---|---|---|---|---|---|---|');
for (const r of rows.sort((a, b) => a.s.category.localeCompare(b.s.category) || a.s.name.localeCompare(b.s.name))) {
  const why = (tol.pages[r.s.name] || {}).why;
  L.push(`| \`${r.s.name}\` | ${en(r.s.category)} | ${pct(r.boxes)} | ${pct(r.cs?.within8)} | ${pct(r.fl?.within8)} | ${pct(r.cs?.linesMatch)} | ${pct(r.fl?.linesMatch)} | ${r.th.boxes} / ${r.th.pixels} / ${r.th.text}${why ? ' ¹' : ''} | ${mark(r.vcs?.all ?? null)} | ${mark(r.vfl?.all ?? null)} | ${r.gaps.slice(0, 3).map(g => g.label).join('; ') || '–'} |`);
}
L.push('', '¹ A tolerance of its own: ' + Object.entries(tol.pages).map(([k, v]) => `\`${k}\`: ${v.why}`).join('; ') + '.', '');
const bad = rows.filter(r => r.s.status?.length);
if (bad.length) { L.push('## Not fully measured', ''); for (const r of bad) L.push(`- \`${r.s.name}\`: ${r.s.status.join('; ')}`); L.push(''); }
fs.mkdirSync(path.dirname(OUTMD), { recursive: true });
fs.writeFileSync(OUTMD, L.join('\n') + '\n');
const sumLine = h => { const set = real.filter(r => r[h]); return `${h}: ${set.length} pages, pass all ${set.filter(r => r['v' + h]?.all).length}, pixels ${f(mean(set.map(r => r[h].within8)))} %, text ${f(mean(set.map(r => r[h].linesMatch)))} %`; };
console.log(`boxes within 0.5 px: mean ${f(mean(measuredBoxes.map(r => r.boxes)))} % on ${measuredBoxes.length} pages; ${sumLine('cs')}; ${sumLine('fl')}`);
