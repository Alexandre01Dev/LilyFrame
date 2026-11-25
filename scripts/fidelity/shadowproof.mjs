// The audit's proof, page by page, for the pages where FrogLight with box-shadow scores lower than at the start:
// (1) with box-shadow off (LILYFRAME_NO_BOX_SHADOW=1) FrogLight's score is back at its starting one within 0.1 point;
// (2) a box that carries a shadow is laid out elsewhere or at another size than in Edge 158 (more than 0.5 px).
// node proof.mjs <start.json> <on.json> <off.json> <fl-boxes.json> <edge-boxes.json> page...
import fs from 'fs';
const [startF, onF, offF, flF, edgeF, ...pages] = process.argv.slice(2);
const read = (f) => JSON.parse(fs.readFileSync(f, 'utf8'));
const start = read(startF), on = read(onF), off = read(offF), fl = read(flF), edge = read(edgeF);
const get = (t, p) => t[p] ?? t['corpus/' + p];
const rows = [];
for (const p of pages) {
  const s = get(start, p).fl, n = get(on, p).fl, o = get(off, p).fl;
  const cond1 = Math.abs(o - s) <= 0.1;
  // Element boxes with shadows, in document order, FrogLight's at scroll 0 (its first shot) and Edge's; pseudo-elements
  // left out on both sides (Edge gives them no box).
  const ours = (fl['corpus/' + p] || []).filter((b) => b.shot === 0 && !b.name.startsWith('::'));
  const theirs = (Array.isArray(edge[p]) ? edge[p] : []).filter((b) => !b.pseudo);
  let worst = null;
  const count = Math.min(ours.length, theirs.length);
  let tagsAgree = ours.length === theirs.length;
  for (let i = 0; i < count; i++) {
    const a = ours[i], b = theirs[i];
    if (a.tag !== b.tag) tagsAgree = false;
    const d = Math.max(...a.box.map((v, k) => Math.abs(v - b.box[k])));
    const area = b.box[2] * b.box[3];
    // The worst: the largest box among those more than half a pixel off.
    if (d > 0.5 && (!worst || area > worst.area)) worst = { i, d, area, tag: b.tag, id: b.id, cls: b.cls, ours: a.box, edge: b.box };
  }
  const cond2 = worst !== null;
  rows.push({ page: p, start: s, on: n, off: o, cond1, cond2, tagsAgree, counts: [ours.length, theirs.length], worst });
}
const f = (v) => v.toFixed(2);
const r = (b) => '[' + b.map((v) => Math.round(v * 10) / 10).join(', ') + ']';
console.log('| Page | Départ (b039dbd) | Ombres | Sans ombres | (1) | (2) | Boîte fautive (FrogLight contre Edge, x y l h) |');
console.log('|---|---|---|---|---|---|---|');
for (const x of rows) {
  const w = x.worst;
  const what = w ? `${w.tag}${w.id ? '#' + w.id : ''}${w.cls ? '.' + w.cls.trim().split(/\s+/).slice(0, 2).join('.') : ''} : ${r(w.ours)} contre ${r(w.edge)} (écart ${f(w.d)} px)` : 'aucune';
  console.log(`| ${x.page} | ${f(x.start)} | ${f(x.on)} | ${f(x.off)} | ${x.cond1 ? 'oui' : 'NON'} | ${x.cond2 ? 'oui' : 'NON'} | ${what}${x.tagsAgree ? '' : ` (listes : ${x.counts[0]} contre ${x.counts[1]})`} |`);
}
console.log(`\n${rows.filter((x) => x.cond1 && x.cond2).length} des ${rows.length} pages remplissent les deux conditions.`);
