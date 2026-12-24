// The comparison: the same tests on the same pages, here and in the real FrogLight (its lines are in real/, written by run.sh). Same verdict, same line, same words?
// The tool still says two words in French; they are read in English here: "obtenu" is "got", "ÉCHEC" is "FAIL".
import { read } from '../reader.js'
import { open } from '../page.js'
import { play, FRAME } from '../play.js'

const get = async name => { const r = await fetch(new URL(name, import.meta.url)); if (!r.ok) throw new Error(`${name}: ${r.status}`); return r.text() }
const english = s => s?.replace(' : obtenu ', ' : got ') ?? null

/** Plays a file at once, with nothing shown. `reading`: its tests only read, one page serves them all. */
export async function quick(source, html, frame, base, from = 0, to = Infinity, reading = false) {
  const one = reading && await open(frame, html, base)
  return play(read(source).slice(from, to), { show: { test: (i, t) => { window.at = `${from + i} ${t.name} at ${Math.round(performance.now())}`; (window.log ??= []).push(window.at) } }, fresh: () => one || open(frame, html, base), beat: async (page, spent) => { const ms = spent === undefined ? FRAME : 250; page.pass(ms); page.doc.getAnimations().forEach(a => a.finish()); await null; return ms } })
}

/** One file against the real tool's lines: what differs. */
export async function compare(name, page, frame, from = 0, to = Infinity) {
  const [source, html, real] = await Promise.all([get(`${name}.test.flet`), get(page), get(`real/${name}.jsonl`)]), base = new URL(page, import.meta.url).href, once = /probe|\.read$/.test(name)
  const theirs = real.trim().split('\n').map(l => JSON.parse(l)).filter(e => e.event === 'pass' || e.event === 'fail').map(e => ({ name: e.name, ok: e.event === 'pass', line: e.line ?? null, message: english(e.message) })).slice(from, to)
  const ours = await quick(source, html, frame, base, from, to, once), different = []
  for (const [i, t] of theirs.entries()) { const o = ours[i]; if (!o || o.name !== t.name || o.ok !== t.ok || o.line !== t.line || o.message !== t.message) different.push({ test: t.name, real: t.ok ? 'ok' : `${t.line}: ${t.message}`, here: !o ? 'not played' : o.ok ? 'ok' : `${o.line}: ${o.message}` }) }
  return { file: name, tests: theirs.length, same: theirs.length - different.length, different }
}

/** Texts that cannot be read: the tool's words, then ours. */
export async function broken() {
  const cases = JSON.parse(await get('broken.json')), different = []
  for (const { name, source, real } of cases) { let here; try { read(source); here = 'read' } catch (e) { here = e.message } if (here !== real) different.push({ test: name, real, here }) }
  return { file: 'broken', tests: cases.length, same: cases.length - different.length, different }
}
