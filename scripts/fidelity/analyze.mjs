// Aggregates report/corpus/site-*/ (summary.txt, pixels.json, bench.log) into report/corpus/bench-data.json and the
// generated part of BENCH.md (report/corpus/BENCH-generated.md): node analyze.mjs <conformance-data>
import fs from 'node:fs';
import path from 'node:path';
import { metaFor } from './corpusmeta.mjs';
const R = process.argv[2], OUT = path.join(R, 'report', process.env.BENCH_OUT || 'corpus');
const norm = r => r.replace(/\s*\(::(before|after|marker)\)/g, '').replace(/\s*\((-?[\d.]+(px|em|%)?|[\d.]+px)\)/g, '').replace(/\s+\(.*?\.css:[\s\S]*$/, '').replace(/\s+/g, ' ').trim();
const sites = [];
for (const d of fs.readdirSync(OUT).filter(n => n.startsWith('site-')).sort()) {
  const name = d.slice(5), dir = path.join(OUT, d), s = { name, category: metaFor(name)[0], reasons: {}, page: [], notDrawn: {}, causes: {}, invalid: [], status: [] };
  const sumFile = path.join(dir, 'summary.txt');
  const log = fs.existsSync(path.join(dir, 'bench.log')) ? fs.readFileSync(path.join(dir, 'bench.log'), 'utf8') : '';
  if (!fs.existsSync(sumFile)) { s.status.push('no summary: ' + (log.split(/\r?\n/).find(l => /exception|error|Unhandled/i.test(l)) || log.trim().split(/\r?\n/).pop() || 'bench gave nothing').slice(0, 160)); sites.push(s); continue; }
  const t = fs.readFileSync(sumFile, 'utf8');
  let m;
  if ((m = t.match(/: (\d+) elements in the body, compiled best effort in ([\d.]+) ms, laid out by the core in ([\d.]+) ms/))) [s.elements, s.compileMs, s.layoutMs] = [+m[1], +m[2], +m[3]];
  if ((m = t.match(/Compiled exactly[^:]*: (\d+) \(([\d.]+)%\)/))) s.exact = +m[2];
  let section = null;
  for (const line of t.split(/\r?\n/)) {
    if (line.startsWith('What the compiler approximated')) { section = 'r'; continue; }
    if (line.startsWith('What the host does not draw')) { section = 'n'; continue; }
    if (line.startsWith('Elements whose box differs from Edge')) { section = 'c'; continue; }
    if (line.startsWith('The first of them')) { section = null; continue; }
    if (line.startsWith('CSS dropped as invalid')) { section = 'i'; continue; }
    if (/^Boxes|^Elements whose box matches|^Rendered by|^Edge's screenshots|^Edge wrote/.test(line)) section = section === 'i' ? null : section;
    let x;
    if (section === 'r' && (x = line.match(/^\s+(\d+)\s+(.+)$/))) { const k = norm(x[2]); s.reasons[k] = (s.reasons[k] || 0) + +x[1]; }
    else if (section === 'r' && (x = line.match(/^\s+page\s+(.+)$/))) s.page.push(norm(x[1]));
    else if (section === 'n' && (x = line.match(/^\s+(\d+)\s+(.+)$/))) { const k = norm(x[2].replace(/\s*\(.*\)$/, '')); s.notDrawn[k] = (s.notDrawn[k] || 0) + +x[1]; }
    else if (section === 'c' && (x = line.match(/^\s+(\d+)\s+(.+)$/))) {
      const inContent = x[2].startsWith('in its content: ');
      for (const part of x[2].replace('in its content: ', '').split(' + ')) { const k = (inContent ? 'content: ' : '') + norm(part); s.causes[k] = (s.causes[k] || 0) + +x[1]; }
    } else if (section === 'i' && (x = line.match(/^\s+ignored, invalid CSS: ([\w-]+)\s*:/))) s.invalid.push(x[1]);
  }
  if ((m = t.match(/Boxes against Edge: (\d+) elements rendered on both; (\d+) within [\d,.]+ px \(([\d.]+)%\), (\d+) within 4 px \(([\d.]+)%\); the largest difference ([\d.]+) px/))) [s.both, s.abs05, s.abs4, s.worst] = [+m[1], +m[3], +m[5], +m[6]];
  if ((m = t.match(/relative to their parent[^:]*: (\d+) \(([\d.]+)%\); within 4 px: (\d+) \(([\d.]+)%\)/))) [s.rel05, s.rel4] = [+m[2], +m[4]];
  if ((m = t.match(/Rendered by Edge only: (\d+); by the core only: (\d+)/))) [s.edgeOnly, s.coreOnly] = [+m[1], +m[2]];
  if ((m = t.match(/Boxes: (\d+) elements against Edge's (\d+): the documents differ/))) s.status.push(`documents differ (${m[1]} against Edge's ${m[2]})`);
  const px = fs.existsSync(path.join(dir, 'pixels.json')) ? JSON.parse(fs.readFileSync(path.join(dir, 'pixels.json'), 'utf8')) : [];
  const ok = px.filter(p => p.identical != null);
  if (ok.length) { s.shots = ok.length; s.identical = ok.reduce((a, p) => a + p.identical, 0) / ok.length; s.within8 = ok.reduce((a, p) => a + p.within8, 0) / ok.length; s.within8top = ok[0].within8; }
  for (const p of px.filter(p => p.error)) s.status.push(`shot at ${p.scroll}: ${p.error}`);
  if (/Unhandled exception|Stack overflow/i.test(log)) s.status.push('bench crashed: ' + (log.match(/(Unhandled exception[^\n]*|Stack overflow[^\n]*)/) || [])[1]?.slice(0, 140));
  const nlog = fs.existsSync(path.join(dir, 'native.log')) ? fs.readFileSync(path.join(dir, 'native.log'), 'utf8') : '';
  if (/Unhandled exception/i.test(nlog)) s.status.push('native capture crashed: ' + nlog.match(/Unhandled exception[^\n]*/)[0].slice(0, 160));
  sites.push(s);
}
fs.writeFileSync(path.join(OUT, 'bench-data.json'), JSON.stringify(sites, null, 1));
// Rankings.
// Earlier runs as extra columns: node analyze.mjs <conformance-data> [<bench-data.json> <label>]... (oldest first); NOW_LABEL in the
// environment names the current run's column (default « maintenant »).
const PREV = [];
for (let i = 3; i + 1 < process.argv.length; i += 2) if (fs.existsSync(process.argv[i])) PREV.push({ data: JSON.parse(fs.readFileSync(process.argv[i], 'utf8')), label: process.argv[i + 1] });
const NOW = process.env.NOW_LABEL || 'maintenant';
for (const p of PREV) p.map = new Map(p.data.map(s => [s.name, s]));
const LAST = PREV[PREV.length - 1] || null;
const rankOf = (data, pick) => { const m = new Map(); for (const s of data) for (const [k, v] of Object.entries(pick(s) || {})) { const e = m.get(k) || { sites: 0, n: 0, list: [] }; e.sites++; e.n += v; e.list.push(s.name); m.set(k, e); } return m; };
const invPick = s => Object.fromEntries([...new Set(s.invalid)].map(k => [k, s.invalid.filter(x => x === k).length]));
const pagePick = s => Object.fromEntries([...new Set(s.page)].map(k => [k, 1]));
const picks = { reasons: s => s.reasons, notDrawn: s => s.notDrawn, invalid: invPick, page: pagePick };
const nowM = Object.fromEntries(Object.entries(picks).map(([k, p]) => [k, rankOf(sites, p)]));
for (const p of PREV) p.m = Object.fromEntries(Object.entries(picks).map(([k, f]) => [k, rankOf(p.data, f)]));
const causesM = rankOf(sites, s => s.causes), causes = [...causesM].sort((a, b) => b[1].sites - a[1].sites || b[1].n - a[1].n);
// Union of keys over every run, so a cause gone since shows with 0 now.
const merged = kind => { const keys = new Set([...nowM[kind].keys(), ...PREV.flatMap(p => [...p.m[kind].keys()])]);
  return [...keys].map(k => [k, nowM[kind].get(k) || { sites: 0, n: 0, list: [] }, PREV.map(p => p.m[kind].get(k) || null)])
    .sort((a, b) => b[1].sites - a[1].sites || (b[2].at(-1)?.sites || 0) - (a[2].at(-1)?.sites || 0) || b[1].n - a[1].n); };
const reasons = merged('reasons'), notDrawn = merged('notDrawn'), invalid = merged('invalid'), page = merged('page');
// The JS apps benched with scripts off are nearly empty pages: left out of the corpus-wide numbers.
const sel = data => { const real = data.filter(s => s.category !== 'Apps JavaScript'); return { real, measured: real.filter(s => s.both != null), shot: real.filter(s => s.within8 != null) }; };
const { real, measured, shot } = sel(sites);
for (const p of PREV) p.sel = sel(p.data);
const avg = (a, k) => { const v = a.filter(s => s[k] != null); return v.length ? v.reduce((x, s) => x + s[k], 0) / v.length : null; };
const median = (a, k) => { const v = a.map(s => s[k]).filter(x => x != null).sort((x, y) => x - y); return v.length ? v[Math.floor(v.length / 2)] : null; };
const f = (v, d = 1) => v == null ? '–' : v.toFixed(d).replace('.', ',');
const L = [];
const failing = data => data.filter(s => s.category !== 'Apps JavaScript' && s.status.length).length;
const runsTxt = (fn) => PREV.map(p => `${p.label} : ${fn(p.data, p.sel)}`).join(', ');
L.push(`Sites benchés : ${sites.length} (dont ${sites.length - real.length} apps JS sans leurs scripts, hors des moyennes ci-dessous) ; boîtes comparées sur ${measured.length}${PREV.length ? ` (${runsTxt((d, s) => s.measured.length)})` : ''} ; pixels comparés sur ${shot.length}${PREV.length ? ` (${runsTxt((d, s) => s.shot.length)})` : ''} (${shot.reduce((a, s) => a + s.shots, 0)} captures) ; en échec ou incomplets : ${failing(sites)}${PREV.length ? ` (${runsTxt(d => failing(d))})` : ''}.`);
L.push('');
const cols = [...PREV.map(p => p.label), NOW];
const row = (label, k, set) => `| ${label} | ${[...PREV.map(p => set(p.sel)), set(sel(sites))].map(a => `${f(avg(a, k))} % / ${f(median(a, k))} %`).join(' | ')} |`;
L.push(`| mesure (moyenne / médiane sur les pages mesurées) | ${cols.join(' | ')} |`, `|${['', ...cols].map(() => '---').join('|')}|`);
L.push(row('éléments compilés exactement', 'exact', x => x.real));
L.push(row("boîtes à 0,5 px d'Edge relativement au parent", 'rel05', x => x.measured));
L.push(row("boîtes à 4 px d'Edge relativement au parent", 'rel4', x => x.measured));
L.push(row("boîtes à 4 px d'Edge sur la page (position absolue)", 'abs4', x => x.measured));
L.push(row('pixels identiques à Edge (moyenne des captures)', 'identical', x => x.shot));
L.push(row('pixels à 8 près (canal max)', 'within8', x => x.shot));
L.push(`| compilation / mise en page par le cœur (moyenne) | ${[...PREV.map(p => p.sel.measured), measured].map(a => `${f(avg(a, 'compileMs'), 0)} ms / ${f(avg(a, 'layoutMs'), 0)} ms`).join(' | ')} |`);
if (PREV.length) {
  // The pages measured in every run, so the means compare like with like.
  const common = k => real.filter(s => s[k] != null && PREV.every(p => p.map.get(s.name)?.[k] != null));
  const line = (label, k) => { const a = common(k); return `| ${label}, mêmes ${a.length} pages dans chaque passage (moyenne) | ${[...PREV.map(p => a.reduce((x, s) => x + p.map.get(s.name)[k], 0) / Math.max(1, a.length)), a.reduce((x, s) => x + s[k], 0) / Math.max(1, a.length)].map(v => f(v) + ' %').join(' | ')} |`; };
  L.push(line('boîtes à 4 px relativement au parent', 'rel4'), line('pixels à 8 près', 'within8'), line('pixels identiques', 'identical'));
}
L.push('');
const table = (title, rows, colsT, n = 40) => { L.push(`### ${title}`, '', `| ${colsT.join(' | ')} |`, `|${colsT.map(() => '---').join('|')}|`); for (const r of rows.slice(0, n)) L.push(`| ${r.join(' | ')} |`); L.push(''); };
const boxesOff = k => (causes.find(([c]) => c === k)?.[1].n || 0), boxesIn = k => (causes.find(([c]) => c === 'content: ' + k)?.[1].n || 0);
const prevSites = b => b.map(x => x ? x.sites : 0);
const ph = label => PREV.map(p => `${label} ${p.label}`);
table('Approximations du compilateur (ce qui n\'est pas compilé exactement), par nombre de pages', reasons.map(([k, v, b]) => [k, ...prevSites(b), v.sites, v.n, boxesOff(k), boxesIn(k), v.list.slice(0, 4).join(', ')]),
  ['raison', ...ph('pages'), `pages ${NOW}`, 'éléments', 'boîtes fausses (sur l\'élément)', 'boîtes fausses (dans le contenu)', 'exemples'], 45);
table('Boîtes fausses sans approximation signalée (« nothing reported » : la mise en page du cœur)', causes.filter(([k]) => k.startsWith('nothing reported')).map(([k, v]) => [k, ...PREV.map(p => `${p.data.filter(s => s.causes[k]).length} / ${p.data.reduce((a, s) => a + (s.causes[k] || 0), 0)}`), `${v.sites} / ${v.n}`, v.list.slice(0, 8).join(', ')]),
  ['cause', ...PREV.map(p => `pages / éléments ${p.label}`), `pages / éléments ${NOW}`, 'exemples']);
table('Ce que l\'hôte ne dessine pas encore, par nombre de pages', notDrawn.map(([k, v, b]) => [k, ...prevSites(b), v.sites, v.n, v.list.slice(0, 5).join(', ')]), ['sorte', ...ph('pages'), `pages ${NOW}`, 'éléments', 'exemples']);
table('Règles approximées à l\'échelle de la page (sélecteurs, at-rules)', page.map(([k, v, b]) => [k.slice(0, 90), ...prevSites(b), v.sites, v.list.slice(0, 5).join(', ')]), ['règle', ...ph('pages'), `pages ${NOW}`, 'exemples'], 30);
table('CSS refusé comme invalide par l\'hôte (propriétés)', invalid.map(([k, v, b]) => [k, ...prevSites(b), v.sites, v.n, v.list.slice(0, 5).join(', ')]), ['propriété', ...ph('pages'), `pages ${NOW}`, 'déclarations', 'exemples'], 40);
const bad = sites.filter(s => s.status.length);
table('Échecs et mesures incomplètes', bad.map(s => [s.name, s.status.join(' ; ').replace(/\|/g, '/'), ...PREV.map(p => p.map.get(s.name)?.status.length ? 'en échec' : 'mesurée')]), ['page', 'ce qui s\'est passé', ...PREV.map(p => p.label)], 100);
if (LAST) {
  const fixed = LAST.data.filter(b => b.status.length && !(sites.find(s => s.name === b.name)?.status.length));
  table(`Réparées depuis ${LAST.label} (en échec alors, mesurées entièrement maintenant)`, fixed.map(b => [b.name, b.status.join(' ; ').replace(/\|/g, '/').slice(0, 160)]), ['page', `ce qui se passait sur ${LAST.label}`], 100);
}
const top2 = o => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, 2).map(([k, v]) => `${k} ${v}`).join(', ');
table('Les 30 pages les plus loin d\'Edge en pixels (à 8 près, moyenne des captures)', [...shot].sort((a, b) => a.within8 - b.within8).map(s => [s.name, s.category, ...PREV.map(p => f(p.map.get(s.name)?.within8)), f(s.within8), f(s.identical), f(s.rel4), top2(s.notDrawn), top2(s.reasons)]),
  ['page', 'catégorie', ...ph('pixels à 8 (%)'), `pixels à 8 (%) ${NOW}`, 'identiques (%)', 'boîtes rel. 4 px (%)', 'non dessiné (principal)', 'approximé (principal)'], 30);
const cats = [...new Set(sites.map(s => s.category))];
const catRow = (data, c) => { const a = data.filter(s => s.category === c); return { a, m: a.filter(s => s.both != null), p: a.filter(s => s.within8 != null) }; };
table('Par catégorie', cats.map(c => { const n = catRow(sites, c), b = PREV.map(p => catRow(p.data, c)); return [c, n.a.length, f(avg(n.a, 'exact')), ...b.map(x => f(avg(x.m, 'rel4'))), f(avg(n.m, 'rel4')), ...b.map(x => f(avg(x.p, 'within8'))), f(avg(n.p, 'within8'))]; })
  .sort((x, y) => (Number.parseFloat(String(x[x.length - 1]).replace(',', '.')) || 0) - (Number.parseFloat(String(y[y.length - 1]).replace(',', '.')) || 0)),
  ['catégorie', 'pages', 'exact (%)', ...ph('boîtes rel. 4 px (%)'), `boîtes rel. 4 px (%) ${NOW}`, ...ph('pixels à 8 (%)'), `pixels à 8 (%) ${NOW}`], 40);
table('Toutes les pages', sites.map(s => [s.name, s.category, s.elements ?? '–', f(s.exact), ...PREV.map(p => f(p.map.get(s.name)?.rel4)), f(s.rel4), s.shots ?? 0, ...PREV.map(p => f(p.map.get(s.name)?.within8)), f(s.within8), f(s.identical), s.status.length ? '⚠' : '']),
  ['page', 'catégorie', 'éléments', 'exact (%)', ...ph('rel. 4 px (%)'), `rel. 4 px (%) ${NOW}`, 'captures', ...ph('pixels à 8 (%)'), `pixels à 8 (%) ${NOW}`, 'pixels identiques (%)', ''], 400);
fs.writeFileSync(path.join(OUT, 'BENCH-generated.md'), L.join('\n') + '\n');
console.log(L.slice(0, 16).join('\n'));
const tr = b => b.map(x => x?.sites ?? 0).join('->');
console.log('\nTop reasons:', reasons.slice(0, 18).map(([k, v, b]) => `${k} (${tr(b)}->${v.sites}, ${v.n})`).join('; '));
console.log('\nTop not drawn:', notDrawn.slice(0, 16).map(([k, v, b]) => `${k} (${tr(b)}->${v.sites}, ${v.n})`).join('; '));
console.log('\nTop invalid:', invalid.slice(0, 20).map(([k, v, b]) => `${k} (${tr(b)}->${v.sites})`).join('; '));
console.log('\nTop page:', page.slice(0, 12).map(([k, v, b]) => `${k.slice(0, 60)} (${tr(b)}->${v.sites})`).join('; '));
console.log('\nNothing reported:', causes.filter(([k]) => k.startsWith('nothing')).map(([k, v]) => `${v.sites} sites, ${v.n}`).join('; '));
console.log('\nFailures:', bad.map(s => s.name + ': ' + s.status.join('; ').slice(0, 150)).join('\n  '));
