// The project's model, under Node: node test/model.mjs. What it writes is compared to the letter with the real files.
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { openFile, textOf, perform, performAll, setting, compare, part, css, drawn, elementOf, wordsOf, contrast, History, sameText, tokens } from '../project.js'
const raw = Object.fromEntries(['home.fletx', 'shared.fletx', 'site.moss'].map(f => [f, readFileSync(new URL(`../alder-mill/${f}`, import.meta.url), 'utf8')]))
const F = Object.fromEntries(Object.entries(raw).map(([f, t]) => [f, openFile(f, t)]))
const text = f => Object.fromEntries(Object.entries(f).map(([k, v]) => [k, textOf(v)]))
let n = 0; const ok = (name, f) => { f(); n++; console.log('ok', name) }
ok('opening and writing back changes nothing', () => assert.deepEqual(text(F), raw))
ok('reads values as each device sees them', () => { assert.equal(setting(F, 'action', 'padding'), '16px 26px'); assert.equal(setting(F, 'action', 'padding', true), '13px 20px'); assert.equal(setting(F, 'title', 'font-weight', true), '700'); assert.equal(tokens(F).wheat, '#f6cf4a') })
const st = (style, name, value, at) => ({ kind: 'style', style, name, value, at })
ok('a new line goes after the last declaration, as in the Studio', () => { const g = perform(F, st('action', 'radius', '14px'), 'x'); assert.equal(textOf(g['site.moss']), raw['site.moss'].replace('    font-weight: 600\n    :hover { opacity: 0.85 }', '    font-weight: 600\n    radius: 14px\n    :hover { opacity: 0.85 }')); assert.equal(g['home.fletx'], F['home.fletx']) })
ok('a value alone is replaced', () => assert.equal(textOf(perform(F, st('action', 'padding', '16px 26px 16px 46px'))['site.moss']), raw['site.moss'].replace('padding: 16px 26px\n', 'padding: 16px 26px 16px 46px\n')))
ok('in a condition on one line: replaced, added, taken away', () => {
  let g = perform(F, st('action', 'padding', '17px 20px', '@mobile')); assert.ok(textOf(g['site.moss']).includes('@mobile { padding: 17px 20px }\n'))
  g = performAll(g, [st('action', 'align-self', 'stretch', '@mobile'), st('action', 'text-align', 'center', '@mobile')]); assert.ok(textOf(g['site.moss']).includes('    @mobile { padding: 17px 20px; align-self: stretch; text-align: center }\n'))
  assert.equal(setting(g, 'action', 'align-self', true), 'stretch'); assert.equal(setting(g, 'action', 'align-self'), undefined)
  g = performAll(g, [st('action', 'align-self', null, '@mobile'), st('action', 'text-align', null, '@mobile'), st('action', 'padding', '13px 20px', '@mobile')]); assert.equal(textOf(g['site.moss']), raw['site.moss'])
  g = perform(F, st('hero', 'direction', null, '@mobile')); assert.ok(textOf(g['site.moss']).includes('@mobile { align: flex-start;'), 'first of the line')
})
ok('a condition that was not there is written on one line, and goes with its last setting', () => { let g = perform(F, st('words', 'gap', '4px', '@mobile')); assert.ok(textOf(g['site.moss']).includes('    align: flex-start\n    @mobile { gap: 4px }\n}')); g = perform(g, st('words', 'gap', null, '@mobile')); assert.equal(textOf(g['site.moss']), raw['site.moss']) })
ok('a line put back to its first text belongs to nobody again', () => { let g = perform(F, st('action', 'padding', '1px'), 'me'); assert.equal(g['site.moss'].find(l => l.by === 'me').t.trim(), 'padding: 1px'); g = perform(g, st('action', 'padding', '16px 26px'), 'me'); assert.ok(g['site.moss'].every(l => l.by === null)); assert.ok(sameText(g, F)) })
ok('the same value again is no change at all: same object', () => assert.equal(perform(F, st('action', 'padding', '16px 26px')), F))
const line = s => elementOf(F, s).line
ok('words are changed in home.fletx, at their own line', () => { const g = perform(F, { kind: 'text', line: line('title'), value: 'Bread on Wednesday.' }); assert.equal(textOf(g['home.fletx']), raw['home.fletx'].replace('Ground on Tuesday. Baked on Wednesday.', 'Bread on Wednesday.')); assert.equal(wordsOf(g, 'title'), 'Bread on Wednesday.'); assert.equal(g['site.moss'], F['site.moss']) })
ok('signs of the language typed in a text come back as typed', () => { const w = 'a < b & {c} > "d" $& $1'; const g = perform(F, { kind: 'text', line: line('title'), value: w }); assert.equal(wordsOf(g, 'title'), w); assert.ok(!/[^"]\{c/.test(textOf(g['home.fletx']))) })
ok('an attribute of the drawing', () => { const l = drawn(F).list.find(e => e.tag === 'g').line; const g = perform(F, { kind: 'attribute', line: l, name: 'stroke', value: 'currentColor' }); assert.equal(textOf(g['home.fletx']), raw['home.fletx'].replace('stroke="#1c1b18"', 'stroke="currentColor"')) })
ok('the page is the one of the sources', () => { const d = drawn(F); assert.equal(d.list.length, 51); assert.deepEqual(d.root.kids.map(k => k.style), ['top', 'hero', 'list', 'figures', 'foot']); assert.deepEqual(d.list.filter(e => e.style === 'price').map(e => e.kids[0]), ['€6.40', '€5.20', '€5.80', '€7.00']); assert.equal(new Set(d.list.map(e => e.key)).size, d.list.length) })
ok('CSS of each device', () => { const c = css(F, false), m = css(F, true); assert.ok(c.includes('.action{display:inline-block;background:#1c1b18;color:#ffffff;padding:16px 26px;font-weight:600}')); assert.ok(m.includes('.action{padding:13px 20px}')); assert.ok(!c.includes('13px 20px')); assert.ok(c.includes('font:18px/1.45 Inter, system-ui, sans-serif')); assert.ok(c.includes('.row{display:grid;grid-template-columns:280px 1fr 120px 90px;padding:17px 0;border-top:1.5px solid #1c1b18}')); assert.ok(c.includes('padding:26px 56px')); assert.ok(!/\bwheat\b|\bpaper\b/.test(c)) })
ok('contrast is measured on the files', () => { assert.equal(contrast(F, 'title').toFixed(1), '11.4'); assert.equal(contrast(F, 'action').toFixed(1), '17.2'); assert.equal(contrast(F, 'detail').toFixed(1), '7.1') })
const both = (a, b) => { const rows = compare(a, b); assert.deepEqual(rows.filter(r => r.is !== 'in').map(r => r.line.t), a.map(l => l.t)); assert.deepEqual(rows.filter(r => r.is !== 'out').map(r => r.line.t), b.map(l => l.t)); return rows }
// ---- chance: thousands of changes, kept, refused, undone, gone back to, against a second way of doing them
let seed = 7; const rnd = k => { seed = Math.imul(seed ^ seed >>> 15, 2246822519) + 0x9E3779B9 | 0; return ((seed ^ seed >>> 13) >>> 0) % k }, pick = a => a[rnd(a.length)]
const some = () => pick([
  () => st(pick(['action', 'hero', 'title', 'lead', 'wheel', 'row', 'words']), pick(['padding', 'radius', 'color', 'background', 'gap', 'display', 'font-size']), pick(['4px', '12px 8px', 'ink', '#123456', 'none', null]), pick(['', '', '@mobile', '@desktop'])),
  () => ({ kind: 'text', line: line(pick(['title', 'lead', 'action', 'heading'])), value: pick(['One.', 'Two {x}', 'Baked & sold', 'Ground on Tuesday. Baked on Wednesday.']) }),
  () => st('tokens', pick(['paper', 'ink', 'wheat']), pick(['#000000', '#ffffff', '#1c1b18']))])()
ok('20,000 random operations: files, differences and inverse agree', () => {
  let f = F; for (let i = 0; i < 20000; i++) { const g = perform(f, some(), i); if (i % 20 === 0) { for (const k in F) { both(f[k], g[k]); both(F[k], g[k]); both(g[k], F[k]) } } f = rnd(12) ? g : F }
})
ok('a proposal: every choice of its pieces, in any order of clicks, then none, gives the file back', () => {
  const pieces = [[{ kind: 'text', line: line('title'), value: 'Bread on Wednesday.' }], [{ kind: 'text', line: line('lead'), value: 'A. B.' }], [st('action', 'radius', '14px'), st('action', 'padding', '1px', '@mobile')], [st('tokens', 'paper', '#17140f'), st('hero', 'color', 'paper')]]
  const seen = new Map()
  for (let m = 0; m < 16; m++) { const f = pieces.filter((_, i) => m >> i & 1).reduce((f, ops, i) => performAll(f, ops, i), F); seen.set(m, JSON.stringify(text(f))) }
  assert.equal(seen.get(0), JSON.stringify(raw)); let m = 15; for (let i = 0; i < 400; i++) { m ^= 1 << rnd(4); const f = pieces.filter((_, i) => m >> i & 1).reduce((f, ops) => performAll(f, ops), F); assert.equal(JSON.stringify(text(f)), seen.get(m)) }
})
ok('revisions: 3,000 steps of add, undo, redo, go: each one keeps its own text', () => {
  const h = new History(F), known = new Map([[h.first, JSON.stringify(text(F))]])
  for (let i = 0; i < 3000; i++) { const k = rnd(6); if (k < 2) { const r = h.add(performAll(h.now.files, [some(), some()], i), []); known.set(r, JSON.stringify(text(r.files))) } else if (k === 2) h.undo(); else if (k === 3) h.redo(); else h.go(pick(h.list)); assert.equal(JSON.stringify(text(h.now.files)), known.get(h.now)) }
  while (h.now.from) h.undo(); assert.deepEqual(text(h.now.files), raw); const before = h.now; h.redo(); h.undo(); assert.equal(h.now, before)
})
ok('the part of a line that changed is whole words', () => { const p = (a, b) => a.slice(...part(a, b)); assert.equal(p('    padding: 16px 26px 16px 46px', '    padding: 16px 26px'), ' 16px 46px'); assert.equal(p('>Bread on Wednesday.<', '>Ground on Tuesday. Baked on Wednesday.<'), 'Bread'); assert.equal(p('>Ground on Tuesday. Baked on Wednesday.<', '>Bread on Wednesday.<'), 'Ground on Tuesday. Baked'); assert.equal(p('    paper: #17140f', '    paper: #ffffff'), '#17140f'); assert.equal(p('    padding: 20px 26px', '    padding: 16px 26px'), '20px') })
const t0 = performance.now(); for (let i = 0; i < 300; i++) { const g = perform(F, st('action', 'padding', i + 'px')); css(g, false); css(g, true); drawn(g); compare(F['site.moss'], g['site.moss']) } console.log('one change, whole: ' + ((performance.now() - t0) / 300).toFixed(2) + ' ms')
console.log(n + ' tests')
