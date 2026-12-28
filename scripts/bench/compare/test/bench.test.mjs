// node --test test/bench.test.mjs   (nothing is built, no window is opened)
import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { spawn, spawnSync, execFileSync } from 'node:child_process'
import { parse, ENGINES, MEASURES } from '../lib/options.mjs'
import { median, percentile, summary, images, rhythm } from '../lib/stats.mjs'
import { readFootprint, isGraphics, sample } from '../lib/memory.mjs'
import { table, family, start, stop } from '../lib/processes.mjs'
import { scrub, secrets, machine } from '../lib/machine.mjs'
import { tables, text, html, unpack, heard } from '../lib/report.mjs'

const here = path.dirname(new URL(import.meta.url).pathname), bench = path.join(here, '../bench.mjs'), json = f => JSON.parse(fs.readFileSync(path.join(here, 'fixtures', f), 'utf8'))
const pack = list => list.map(v => Math.round(v * 10).toString(36)).join('.')

test('options: what is known is read, what is not is refused', () => {
  const o = parse(['--engines', 'v8,electron', '--runs=3', '--only', 'memory,disk', '--path', 'electron=/a=b.app', '--long', '--json', 'x.json'])
  assert.deepEqual([o.engines, o.runs, o.only, o.paths, o.long, o.json], [['v8', 'electron'], 3, ['memory', 'disk'], { electron: '/a=b.app' }, true, 'x.json'])
  assert.deepEqual([parse([]).engines, parse([]).only, parse(['--open', 'cef']).open], [null, MEASURES, 'cef']); assert.equal(ENGINES.length, 6)
  for (const bad of [['--engine', 'v8'], ['--engines', 'chrome'], ['--engines'], ['--runs', '0'], ['--runs', '1.5'], ['--runs', 'many'], ['--runs', '--only'], ['--only', ''], ['--path', 'electron'], ['--path', 'x=/y'], ['--open', 'v8,cef'], ['--list=1'], ['v8']]) assert.throws(() => parse(bad), Error, bad.join(' '))
})
test('statistics: values that were measured, and no 95th percentile of five values', () => {
  assert.equal(median([3, 1, 2]), 2); assert.equal(median([4, 1, 2, 3]), 2.5); assert.equal(median([]), null)
  const hundred = Array.from({ length: 100 }, (_, i) => i + 1); assert.deepEqual([95, 99, 99.9].map(p => percentile(hundred, p)), [95, 99, 100])
  assert.equal(summary([1, 2, 3, 4, 5]).p95, null); assert.equal(summary(hundred).p95, 95); assert.equal(summary([]), null)
})
test('images: missed ones, spikes, frozen time, first uses and rhythm', () => {
  const calm = Array(600).fill(8.3), s = images([...calm, 120, ...calm, 60, 16.7], 120, [4980])
  assert.equal(s.over50, 2); assert.equal(s.over100, 1); assert.equal(s.max, 120); assert.equal(s.missed, 13 + 6 + 1); assert.ok(Math.abs(s.frozen - (180 - 2 * 1000 / 120)) < 0.01)
  assert.deepEqual(s.spikes.map(x => x.first), [true, false]); assert.ok(s.slowest1 > 8.3 && s.median === 8.3 && s.p999 !== null); assert.equal(images(calm, 120).p999, null); assert.equal(images([], 120), null)
  assert.equal(rhythm([0, 1000, 2010, 2990, 4000]), 1000); assert.equal(rhythm([0, 100, 3000, 3100, 9000]), null); assert.equal(rhythm([0, 1000]), null)
})
test('memory: the same graphics as Scalpel, process by process, on this morning’s Electron', () => {
  for (const p of json('categories.json')) assert.ok(Math.abs(p.categories.filter(c => isGraphics(c.category)).reduce((t, c) => t + c.mb, 0) - p.groups.graphics) < 0.02)
  const f = readFootprint(`======\nChat [42]: 64-bit    Footprint: 3145728 B (16384 bytes per page)\n======\n\n  Dirty      Clean  Reclaimable    Regions    Category\n    ---        ---          ---        ---    ---\n2097152 B        0 B          0 B          3    IOSurface\n1048576 B    16384 B          0 B         12    Malloc Small\n 999 B        0 B          0 B          1    x (nofootprint)\n3145728 B    16384 B          0 B         16    TOTAL\n`)
  assert.deepEqual([f.pid, f.total, f.categories.length], [42, 3145728, 2])
})
test('memory: this very process is weighed', () => { const m = sample(process.pid); assert.ok(m.total > 5 && m.total < 2000); assert.ok(Math.abs(m.graphics + m.rest - m.total) < 1e-9) })
test('processes: a family is found, stopped by its numbers, and nothing else is', async () => {
  const rows = table('  10     1 Sun Dec 27 14:00:00 2026     /a/b c\n  11    10 Sun Dec 27 14:00:01 2026     /d\n  12    11 Sun Dec 27 14:00:01 2026     /e\n  13     1 Sun Dec 27 14:00:01 2026     /f\n'); assert.deepEqual(family(10, rows).map(p => p.pid), [10, 11, 12]); assert.equal(rows[0].path, '/a/b c')
  const stranger = spawn('/bin/sleep', ['30']), log = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'bench-test-')), 'log'), app = start('/bin/sh', ['-c', '/bin/sleep 31 & /bin/sleep 32 & wait'], { env: {}, cwd: '/', log })
  await new Promise(r => setTimeout(r, 300)); const all = family(app.pid).map(p => p.pid); assert.equal(all.length, 3); await stop(app)
  const left = new Set(table().map(p => p.pid)); assert.ok(all.every(p => !left.has(p))); assert.ok(left.has(stranger.pid)); stranger.kill(); fs.rmSync(path.dirname(log), { recursive: true })
})
test('results: this morning’s figures come out as published', () => {
  const r = json('morning.json'), memory = tables(r).find(t => t.id === 'memory').rows
  assert.deepEqual(memory.map(x => x[2]), ['28.6 (24.7–29.9)', '33.6 (33.1–36.4)', '35.9 (35.7–36.3)', '92.6 (91.5–95.1)'])
  const out = text(r); for (const s of ['Apple M1 Pro', 'macOS 27.0', '120 Hz', 'load', '2026-12-27', 'Electron 44.10.2']) assert.ok(out.includes(s), s)
})
test('results: an engine that is slower or missing is shown as such', () => {
  const r = json('morning.json'), calm = Array(400).fill(8.3); r.missing = [{ engine: 'cef', why: 'not found', how: 'build it' }]
  r.response = { v8: [{ click: { ms: [40, 90], lost: 1 }, lag: { waits: [10, 300] } }], electron: [{ click: { ms: [9, 10], lost: 0 } }] }
  r.spikes = { v8: [{ cold: { sorts: { click: { cold: 80, image: 70, warm: [9, 10], images: [9, 9] } } }, burst: { durations: pack([...calm, 400, ...calm]) }, scroll: { none: 'no list' } }], electron: [{ burst: { durations: pack(calm) } }] }
  const t = Object.fromEntries(tables(r).map(x => [x.id, x.rows])); assert.equal(t.click[0][5], '1'); assert.equal(t.lag[0][4], '300.0 (300.0–300.0)'); assert.equal(t['spikes-burst'][0][6], '400.0'); assert.match(t['spikes-burst'][1][12], /none/); assert.equal(t['spikes-scroll'], undefined); assert.equal(t.cold[0][2], '80.0 (80.0–80.0)')
  assert.match(text(r), /CEF: not found/); assert.deepEqual(unpack(pack([8.3, 120])), [8.3, 120])
  const page = html(r); assert.equal((page.match(/<svg/g) ?? []).length, 2); assert.doesNotMatch(page, /https?:|src=|<link|@import|url\(/)
})
test('the page’s stopwatch: what it says is read back whole, words, repeats and long answers included', async () => {
  const said = [], long = Array.from({ length: 900 }, (_, i) => 8 + i / 10), page = { __bench: { page: 'none', tests: [] }, console: { log: l => said.push(`console.log: ${l}`) } }
  const source = fs.readFileSync(path.join(here, '../probe/probe.js'), 'utf8'), from = source.indexOf('let serial'), emit = new Function('document', 'console', 'wait', `${source.slice(from, source.indexOf('const put ='))}; return emit`)({}, page.console, async () => {})
  await emit('scroll', { none: 'no list that scrolls' }); await emit('idle', { durations: pack(long) }); await emit('done', {})
  const t = heard(['READY', ...said, ...said].join('\n')); assert.equal(t.scroll.none, 'no list that scrolls'); assert.deepEqual(unpack(t.idle.durations), long.map(v => Math.round(v * 10) / 10)); assert.ok('done' in t); assert.ok(said.length > 3)
  assert.equal(heard(said.filter(l => !l.includes('2/')).join('\n')).idle, undefined)
})
test('results: nothing of the person nor of the machine’s name', () => {
  const words = secrets(), dirty = { a: `${os.homedir()}/x ${os.userInfo().username} ${os.hostname()}`, b: ['/opt/homebrew/lib/y', 3, null] }, out = JSON.stringify(scrub(dirty, words))
  for (const w of words) assert.ok(!out.toLowerCase().includes(w.toLowerCase())); assert.ok(!/\/(Users|opt)/.test(out)); assert.ok(!('name' in machine()))
  const all = JSON.stringify(json('morning.json')).toLowerCase(); for (const w of words) assert.ok(!all.includes(w.toLowerCase()), 'the fixture')
})
test('the command: reading a file again, and the refusals', () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'bench-test-')), file = path.join(folder, 'r.json'); fs.copyFileSync(path.join(here, 'fixtures/morning.json'), file)
  assert.match(execFileSync(process.execPath, [bench, '--read', file], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }), /MEMORY AT REST/); assert.ok(fs.existsSync(path.join(folder, 'r.html'))); fs.rmSync(folder, { recursive: true })
  assert.equal(spawnSync(process.execPath, [bench, '--what']).status, 2)
})
