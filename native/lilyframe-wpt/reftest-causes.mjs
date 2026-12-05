// The reftests that fail by picture, sorted into families: one family, one fix, N pages.
//
//   node reftest-causes.mjs --reftests <reftests.json> --boxes <lilyframe-wpt results.json> --wpt <checkout>
//                           --notes <folder> [--map domains.json] [--top 20]
//
// A failure is first crossed with the box bench (the same page, the same compiler and core): when its boxes differ from
// Edge's too, its family is where the boxes start to differ (layout: "<div> (block) in <div> (flex): width"). When the
// boxes are Edge's, the picture differs by its paint, and the family is what the test uses that its reference does not
// (a CSS property, a pseudo-class or pseudo-element, an element: `text-decoration`, `:lang`, `<img>`), chosen greedily by
// domain: the feature that covers the most failures first. Each family says what diffreport.mjs saw (its hints) and gives
// pages, and the masks kept. Writes one note a group of domains, wpt-reftests-<group>.md.
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf('--' + name); return i < 0 ? fallback : args[i + 1]; };
const WPT = path.resolve(opt('wpt'));
const NOTES = path.resolve(opt('notes'));
const TOP = Number(opt('top', 20));
const reftests = JSON.parse(fs.readFileSync(opt('reftests'), 'utf8'));
const boxes = new Map(JSON.parse(fs.readFileSync(opt('boxes'), 'utf8')).pages.map(p => [p.page, p]));
// Domains to the session that owns them (a domain no session owns goes to "autres").
const GROUPS = opt('map') ? JSON.parse(fs.readFileSync(opt('map'), 'utf8')) : {
  'flex-sizing': ['css/css-flexbox', 'css/css-sizing', 'css/css-display', 'css/css-box'],
  'grilles': ['css/css-grid', 'css/css-align'],
  'tableaux': ['css/css-tables', 'css/CSS2/tables'],
  'flux-position': ['css/CSS2/normal-flow', 'css/CSS2/floats', 'css/CSS2/floats-clear', 'css/CSS2/positioning', 'css/CSS2/abspos', 'css/css-position', 'css/css-overflow', 'css/CSS2/visudet', 'css/CSS2/visuren', 'css/CSS2/margin-padding-clear', 'css/CSS2/box-display', 'css/CSS2/box'],
  'texte-inline': ['css/css-text', 'css/css-inline', 'css/css-writing-modes', 'css/CSS2/text', 'css/CSS2/linebox', 'css/CSS2/bidi-text', 'css/css-fonts', 'css/CSS2/fonts'],
  'multicol-break': ['css/css-multicol', 'css/css-break', 'css/CSS2/pagination'],
};
const groupOf = d => Object.keys(GROUPS).find(g => GROUPS[g].includes(d)) || 'autres';

// What a page uses: property names, pseudo-classes and pseudo-elements, element names; from its markup, its <style>
// elements, its style attributes and the local style sheets it links (one level).
const cache = new Map();
function features(page) {
  if (cache.has(page)) return cache.get(page);
  const out = new Set();
  let html = '';
  try { html = fs.readFileSync(path.join(WPT, page), 'utf8'); } catch { cache.set(page, out); return out; }
  let css = [...html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/gi)].map(m => m[1]).join('\n');
  css += '\n' + [...html.matchAll(/\sstyle\s*=\s*(["'])([\s\S]*?)\1/gi)].map(m => `x{${m[2]}}`).join('\n');
  for (const m of html.matchAll(/<link[^>]+href\s*=\s*["']([^"']+\.css)["']/gi)) {
    const href = m[1].split(/[?#]/)[0];
    const file = href.startsWith('/') ? path.join(WPT, href) : path.join(WPT, path.dirname(page), href);
    if (!/support|resources|fonts/.test(href) || href.includes('support')) try { css += '\n' + fs.readFileSync(file, 'utf8'); } catch { }
  }
  css = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of css.matchAll(/([a-z-]+)\s*:\s*([^;{}]+)/gi)) {
    const name = m[1].toLowerCase(), value = m[2].trim().toLowerCase();
    if (name.startsWith('--') || /^(color|background|background-color|font-family|margin|padding|width|height|display|position|top|left|font-size|line-height|font)$/.test(name)) {
      // Common properties count only with an unusual value (a keyword), not as such.
      if (/^(display|position)$/.test(name)) out.add(`${name}: ${value.split(/\s+/)[0]}`);
      continue;
    }
    if (/^[a-z-]+$/.test(name) && name.length > 2) out.add(name);
  }
  for (const m of css.matchAll(/(::?[a-z-]+)(?:\(|[\s,{.#\[:>+~]|$)/gi)) {
    const p = m[1].toLowerCase();
    if (!/^:(root|not|is|where|nth-child|first-child|last-child|hover|active|focus)$/.test(p)) out.add(p);
  }
  for (const m of html.matchAll(/<(img|svg|canvas|video|iframe|object|embed|input|button|select|textarea|table|math|ruby|br|wbr|bdo|bdi|marquee|fieldset|legend|details|summary|ol|ul|li|hr)\b/gi)) out.add(`<${m[1].toLowerCase()}>`);
  if (/^\s*(<!--[\s\S]*?-->\s*)*(?!<!doctype html)/i.test(html) && !/<!doctype html/i.test(html) && !/\.xht/.test(page)) out.add('mode quirks');
  cache.set(page, out);
  return out;
}

const generalize = s => String(s || '').replace(/-?\d+(\.\d+)?/g, '<n>');
const failures = reftests.pages.filter(p => p.status === 'fail');
const byDomain = new Map();
for (const f of failures) {
  const b = boxes.get(f.page);
  const hint = generalize(f.regions?.[0]?.hint || f.signature || '');
  const item = { page: f.page, domain: f.domain, hint, mask: f.mask, differing: f.differing, box: b?.status };
  if (b?.status === 'fail') {
    item.layout = true;
    item.family = `mise en page — ${b.signature || 'les boîtes diffèrent'}`;
  } else {
    item.layout = false;
    const mine = features(f.page), ref = features(f.reference);
    item.distinct = [...mine].filter(x => !ref.has(x));
  }
  (byDomain.get(f.domain) || byDomain.set(f.domain, []).get(f.domain)).push(item);
}

// Paint families, greedily by domain.
for (const list of byDomain.values()) {
  let left = list.filter(i => !i.layout);
  while (left.length) {
    const count = new Map();
    for (const i of left) for (const x of i.distinct) count.set(x, (count.get(x) || 0) + 1);
    const best = [...count].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))[0];
    if (!best || best[1] < 2) {
      for (const i of left) i.family = i.distinct.length ? `peinture — ${i.distinct.slice(0, 3).join(', ')}` : 'peinture — le test n\'emploie rien que sa référence n\'emploie pas';
      break;
    }
    for (const i of left) if (i.distinct.includes(best[0])) i.family = `peinture — ${best[0]}`;
    left = left.filter(i => !i.family);
  }
}

fs.mkdirSync(NOTES, { recursive: true });
const date = new Date().toISOString().slice(0, 10);
const written = [];
const judged = new Map();
for (const p of reftests.pages) if (p.status !== 'skipped') judged.set(p.domain, (judged.get(p.domain) || 0) + 1);
const passed = new Map();
for (const p of reftests.pages) if (p.status === 'pass') passed.set(p.domain, (passed.get(p.domain) || 0) + 1);
for (const group of [...Object.keys(GROUPS), 'autres']) {
  const domains = [...byDomain.keys()].filter(d => groupOf(d) === group).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  if (!domains.length) continue;
  let md = `# Reftests par image — échecs par cause, ${group} (${date})\n\n`;
  md += `Source : \`reftest.mjs\` (lily/wpt-rust-driver), passe sur origin/main 2663499 : FrogLight dessine le test et sa référence (800×600), ils doivent être identiques à la tolérance \`fuzzy\` près. Note générale : \`reftests-par-image-2026-11-26.md\`. Données : \`C:\\lf-build\\wpt-rust-driver\\reftest1\\reftests.json\` ; masques : tableau de bord, section « Reftests par image ».\n\n`;
  md += `Comment lire une famille. « mise en page » : les boîtes de la page diffèrent aussi de celles d'Edge (banc des boîtes, même arbre) ; la famille est l'endroit où elles commencent à différer, et corriger la mise en page devrait suffire. « peinture » : les boîtes sont celles d'Edge, l'image diffère ; la famille est ce que le test emploie et que sa référence n'emploie pas (une propriété, une pseudo-classe, un élément), le premier qui couvre le plus d'échecs. Une famille est une hypothèse à vérifier sur ses masques, pas un diagnostic. Indices : ce que diffreport.mjs voit dans la plus grande région (A = la référence, B = le test).\n\n`;
  md += `| Domaine | Jugés | Réussis | Échoués | dont mise en page | dont peinture |\n|---|---|---|---|---|---|\n`;
  for (const d of domains) { const l = byDomain.get(d); md += `| ${d} | ${judged.get(d) || 0} | ${passed.get(d) || 0} | ${l.length} | ${l.filter(i => i.layout).length} | ${l.filter(i => !i.layout).length} |\n`; }
  for (const d of domains) {
    const l = byDomain.get(d);
    const fam = new Map();
    for (const i of l) (fam.get(i.family) || fam.set(i.family, []).get(i.family)).push(i);
    md += `\n## ${d} : ${l.length} échecs, les ${Math.min(TOP, fam.size)} plus grosses familles sur ${fam.size}\n\n| Pages | Famille | Indices de diffreport | Pages (jusqu'à 8) |\n|---|---|---|---|\n`;
    for (const [name, items] of [...fam].sort((a, b) => b[1].length - a[1].length).slice(0, TOP)) {
      const hints = new Map();
      for (const i of items) hints.set(i.hint, (hints.get(i.hint) || 0) + 1);
      const h = [...hints].sort((a, b) => b[1] - a[1]).slice(0, 2).map(([k, n]) => `${n} × ${k}`).join(' ; ');
      md += `| ${items.length} | ${name.replace(/\|/g, '\\|')} | ${h.replace(/\|/g, '\\|')} | ${items.slice(0, 8).map(i => `\`${i.page.replace(d + '/', '')}\`${i.mask ? ' (masque)' : ''}`).join(', ')} |\n`;
    }
    md += `\nListe complète : \`${path.basename(NOTES)}\\wpt-reftests-${group}.tsv\`.\n`;
  }
  const file = path.join(NOTES, `wpt-reftests-${group}.md`);
  fs.writeFileSync(file, md);
  fs.writeFileSync(path.join(NOTES, `wpt-reftests-${group}.tsv`), 'domaine\tpage\tfamille\tindice\tboîtes\n' + domains.flatMap(d => byDomain.get(d).map(i => `${d}\t${i.page}\t${i.family}\t${i.hint}\t${i.box || ''}`)).join('\n') + '\n');
  written.push([group, file, domains.reduce((n, d) => n + byDomain.get(d).length, 0)]);
}
const layout = failures.length ? [...byDomain.values()].flat().filter(i => i.layout).length : 0;
console.log(`${failures.length} failures: ${layout} with their boxes wrong too (layout), ${failures.length - layout} with Edge's boxes (paint).`);
for (const [g, f, n] of written) console.log(`  ${g}: ${n} failures -> ${f}`);
