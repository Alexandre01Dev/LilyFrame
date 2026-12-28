#!/usr/bin/env node
// Weighs and times one page in several engines, the same way for each: node bench.mjs --help. README.md says what is
// measured and what is not. No dependency, no download; it stops only what it started.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { parse, HELP, ENGINES } from './lib/options.mjs'
import { HERE, LABELS, find, buildOf, disk } from './lib/engines.mjs'
import { start, stop, guard, temporary, sleep, output } from './lib/processes.mjs'
import { weigh, sample } from './lib/memory.mjs'
import { median } from './lib/stats.mjs'
import { machine, scrub, secrets } from './lib/machine.mjs'
import { text, html, heard } from './lib/report.mjs'

const SIZES = { chat: '480x360', lantern: '1200x800' }, GESTURES = 30, REST = 10
const die = (message, code = 1) => { console.error(`bench: ${message}`); process.exit(code) }
const say = message => process.stderr.write(`${new Date().toTimeString().slice(0, 8)} ${message}\n`)
let o; try { o = parse(process.argv.slice(2)) } catch (e) { die(e.message, 2) }
if (o.help) { console.log(HELP); process.exit(0) }
if (o.read) { const r = JSON.parse(fs.readFileSync(o.read, 'utf8')); if (r.schema !== 'lilyframe-bench/1') die('not a results file of this tool', 2); console.log(text(r)); const page = (o.json ?? o.read).replace(/\.json$/, '') + '.html'; fs.writeFileSync(page, html(r)); say(`page written: ${path.basename(page)}`); process.exit(0) }
if (process.platform !== 'darwin') die('only macOS is measured for now; the README says what Windows and Linux need')

const engines = find(o.paths, o.page), wanted = o.open ? [o.open] : o.engines ?? ENGINES, here = wanted.filter(n => !engines[n].missing), missing = wanted.filter(n => engines[n].missing).map(n => ({ engine: n, why: engines[n].missing, how: engines[n].how }))
if (o.list || missing.length) for (const n of o.list ? ENGINES : wanted) { const e = engines[n]; (o.list ? console.log : say)(e.missing ? `missing  ${LABELS[n]}: ${e.missing}. ${e.how}` : `found    ${LABELS[n]}`) }
if (o.list) process.exit(0)
if (!here.length) die('none of these engines is here: nothing to measure')

guard()
const temp = temporary(fs.mkdtempSync(path.join(os.tmpdir(), 'lilyframe-bench-')))
// (WebKit keeps a Tauri application's data under its program's name: those folders go too, when this run made them.)
for (const f of ['WebKit', 'Caches', 'HTTPStorages'].map(d => path.join(os.homedir(), 'Library', d, `lilyframe-bench-${o.page}`)).concat(path.join(os.tmpdir(), `lilyframe-bench-${o.page}`))) if (!fs.existsSync(f)) temporary(f)
const environment = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(ELECTRON_|NODE_OPTIONS|FROG|LILYFRAME_|LFJS_|DYLD_|PAGE$|PROFILE$|SIZE$|HIDDEN$|PROBE$)/.test(k)))
const versions = {}, notes = [], load = { min: Infinity, max: 0 }; let serial = 0, redone = 0, busy = 0

/** One of the small C programs of probe/, built the first time it is needed; null when it cannot be. */
function helper(name) {
  const source = [`${name}.c`, `${name}.m`].map(f => path.join(HERE, 'probe', f)).find(f => fs.existsSync(f)), built = path.join(HERE, '.helpers', name)
  if (fs.existsSync(built) && fs.statSync(built).mtimeMs >= fs.statSync(source).mtimeMs) return built
  if (process.env.BENCH_NO_BUILD) return null
  fs.mkdirSync(path.dirname(built), { recursive: true }); output('/usr/bin/clang', ['-Os', ...(source.endsWith('.m') ? ['-fobjc-arc', '-framework', 'AppKit', '-framework', 'ScreenCaptureKit', '-framework', 'CoreMedia', '-framework', 'CoreVideo'] : []), source, '-o', built])
  return fs.existsSync(built) ? built : null
}
const watchLoad = () => { const l = os.loadavg()[0]; load.min = Math.min(load.min, l); load.max = Math.max(load.max, l); return l }
async function calm() { let waited = 0; while (os.loadavg()[0] > o.maxLoad && waited < 900) { if (!waited) say(`the machine is busy (load ${os.loadavg()[0].toFixed(1)}): waiting`); await sleep(5000); waited += 5 } watchLoad() }

/** Opens the page in an engine. `probe`: what the page's stopwatch has to measure; without it the page is as published. */
function open(name, { probe = null, weighed = false, hidden = false, only = false } = {}) {
  const e = engines[name], folder = path.join(temp, `run-${++serial}`), profile = path.join(temp, `profile-${name}`); fs.mkdirSync(folder); fs.mkdirSync(profile, { recursive: true })
  let page = e.folder, file = null
  if (probe) {
    file = path.join(folder, 'bench-probe.js'); fs.writeFileSync(file, `globalThis.__bench = ${JSON.stringify(probe)};\n${probe.tests ? fs.readFileSync(path.join(HERE, 'probe/probe.js'), 'utf8') : ''}`)
    if (!e.inside) { page = path.join(folder, 'page'); fs.cpSync(e.folder, page, { recursive: true }); fs.copyFileSync(file, path.join(page, 'bench-probe.js')); const index = path.join(page, 'index.html'); fs.writeFileSync(index, fs.readFileSync(index, 'utf8').replace('<script', '<script src="bench-probe.js"></script><script')) }
  }
  let { command, args, env } = e.start({ folder: page, profile, size: SIZES[o.page], hidden, weighed, probe: file })
  if (name === 'tauri' && !only) { const alone = helper('launch'); if (alone) { args = [command, ...args]; command = alone } }
  const log = path.join(folder, 'log.txt'), at = Date.now(), app = start(command, args, { env: { ...environment, ...env }, cwd: folder, log })
  return { ...app, app, name, at, read: () => fs.readFileSync(log, 'utf8'), folder }
}
async function until(run, wanted, seconds, what) {
  for (const end = Date.now() + seconds * 1000; ;) {
    const found = run.read().match(wanted); if (found) return found
    if (run.app.gone || Date.now() > end) throw new Error(`${LABELS[run.name]}: ${run.app.gone ? 'ended' : `nothing after ${seconds} s`} before ${what}. ${/BENCH/.test(run.read()) ? `The page had said: ${Object.keys(told(run)).join(', ')}. ` : ''}Its last words: ${run.read().trim().split('\n').filter(l => !/^BENCH/.test(l)).slice(-2).join(' | ').slice(0, 300) || 'none'}`)
    await sleep(25)
  }
}
async function ready(run) { const e = engines[run.name], m = await until(run, e.ready, 40, 'its first image'); if (m[1]) versions[run.name] = m[1].trim(); return Date.now() }
const told = run => heard(run.read())
async function measured(name, probe, seconds, meanwhile) {
  const run = open(name, { probe: { page: o.page, gestures: GESTURES, ...probe } })
  try { await ready(run); await Promise.race([until(run, /BENCH \d+ done /, seconds, 'the end of the measure'), ...(meanwhile ? [meanwhile(run)] : [])]); await until(run, /BENCH \d+ done /, 60, 'the end of the measure'); const t = told(run); (result.pages ??= {})[name] ??= t.about; return t } finally { await stop(run.app) }
}
let latest = []
const kept = (group, name, value) => { const list = (result[group] ??= {})[name] ??= []; list.push(value); latest.push({ list, value }) }

const measures = {
  async memory(name) {
    const tauri = name === 'tauri', responsible = tauri ? helper('responsible') : null
    if (tauri && (!responsible || !helper('launch'))) throw new Error('Tauri’s memory is not given: WebKit’s own processes cannot be told apart without probe/launch and probe/responsible (clang needed), and without them it would be false in Tauri’s favour')
    const run = open(name, { weighed: true, hidden: o.hidden, probe: o.page === 'lantern' && !engines[name].noJavaScript ? { use: true } : null })
    try {
      await ready(run); await sleep(REST * 1000); const m = await weigh(run.pid, responsible); if (tauri && m.processes < 2) throw new Error('Tauri: no process of WebKit was found, so its memory is not given')
      kept('memory', name, m); say(`${LABELS[name]}: ${m.total.toFixed(1)} MB, of which graphics ${m.graphics.toFixed(1)}, ${m.processes} process${m.processes > 1 ? 'es' : ''}`)
      if (o.page === 'lantern') { await until(run, /Lantern: used/, 240, 'the end of the script of use'); await sleep(REST * 1000); kept('used', name, await weigh(run.pid, responsible)) }
    } finally { await stop(run.app) }
  },
  async disk(name) { (result.disk ??= {})[name] = disk(engines[name]) },
  async start(name, round) {
    const folder = path.join(temp, `watch-${++serial}`), log = path.join(folder, 'log.txt'); fs.mkdirSync(folder)
    const watch = start('/usr/bin/osascript', ['-l', 'JavaScript', path.join(HERE, 'probe/windows.js'), '60'], { env: environment, cwd: folder, log }), watched = { name, app: watch, read: () => fs.readFileSync(log, 'utf8') }
    let run = null
    try {
      await until(watched, /watching/, 20, 'the list of windows was read'); run = open(name, { probe: engines[name].noJavaScript ? null : { page: o.page, tests: [], settle: 0 } })
      const [, seen] = await until({ ...watched, app: run.app }, new RegExp(`^([\\d.]+) ${run.pid} `, 'm'), 40, 'its window was on the screen'); if (!engines[name].noJavaScript) await until(run, /BENCH \d+ done /, 40, 'its page was ready')
      const page = engines[name].noJavaScript ? null : told(run).start.at - run.at, m = { window: Math.round(seen - run.at), page }; if (round > 0) kept('start', name, m); result.startStep = Number(watched.read().match(/every ([\d.]+)/g)?.at(-1)?.slice(6) ?? 0) || result.startStep
      say(`${LABELS[name]}: window ${m.window} ms${page === null ? '' : `, page ${page} ms`}${round ? '' : ' (first start, not kept)'}`)
    } finally { if (run) await stop(run.app); await stop(watch) }
  },
  async response(name) {
    if (o.outside) return outside(name)
    const t = await measured(name, { tests: ['click', 'letter', 'lag'] }, 90); kept('response', name, { click: t.click, letter: t.letter, lag: t.lag }); say(`${LABELS[name]}: response timed`)
  },
  async spikes(name) { const t = await measured(name, { tests: ['cold', 'idle', 'scroll', 'burst', 'restyle'] }, 200); for (const k of ['start', 'about', 'done']) delete t[k]; kept('spikes', name, t); say(`${LABELS[name]}: images timed`) },
}
async function outside(name) {
  const tool = helper('outside'), may = tool ? JSON.parse(output(tool, ['check']) || '{}') : {}
  if (!may.screen || !may.events) throw new Error(`--outside needs ${tool ? [!may.screen && 'Screen & System Audio Recording', !may.events && 'Accessibility'].filter(Boolean).join(' and ') : 'clang, to build probe/outside.m'}${tool ? ' for the terminal that runs this command (System Settings, Privacy & Security). This tool never asks for them' : ''}`)
  if (o.page !== 'chat') throw new Error('--outside knows the chat only')
  const run = open(name)
  try {
    await ready(run); await sleep(2000); const at = test => output(tool, [String(run.pid), '480', '360', test, String(GESTURES), ...(test === 'click' ? ['456', '328', '0', '72', '480', '238'] : ['100', '328', '12', '316', '420', '26'])])
    output(tool, [String(run.pid), '480', '360', 'click', '1', '100', '328', '0', '0', '480', '360']); kept('response', name, { letter: JSON.parse(at('letter')), click: JSON.parse(at('click')) })
  } finally { await stop(run.app) }
}
async function long(name) {
  const samples = [], responsible = name === 'tauri' ? helper('responsible') : null, minutes = 10
  const t = await measured(name, { tests: ['long'], minutes }, minutes * 60 + 90, async run => { await sleep(12000); for (let k = 0; k <= minutes && !run.app.gone; k++) { const at = Date.now(), m = sample(run.pid, responsible); if (m) samples.push({ at, minute: k, total: m.total, graphics: m.graphics }); await sleep(Math.max(0, 58000 - (Date.now() - at))) } })
  const near = x => samples.some(s => Math.abs(t.long.at + x[0] - s.at) < 1500), slow = t.long.slow.filter(x => !near(x)), hidden = t.long.slow.length - slow.length
  if (hidden) notes.push(`${LABELS[name]}, ten minutes: ${hidden} images over 25 ms fell while its memory was being read; their moments are left out, their durations are counted.`)
  kept('spikes', name, { long: { ...t.long, slow, memory: samples.map(({ minute, total, graphics }) => ({ minute, total, graphics })) } })
}

if (o.open) {
  const run = open(o.open, { only: true }); say(`${LABELS[o.open]} is open: close its window or press Ctrl+C to end`)
  while (!run.app.gone) await sleep(200)
  if (run.app.error || run.app.code) say(`it ended with ${run.app.error ?? `code ${run.app.code}`}: ${run.read().trim().split('\n').at(-1)}`)
  await stop(run.app); process.exit(run.app.error || run.app.code ? 1 : 0)
}

const result = { schema: 'lilyframe-bench/1', taken: new Date().toISOString(), page: o.page, size: SIZES[o.page], hidden: o.hidden, wait: REST, runs: o.runs, machine: machine(), load, engines: {}, missing, notes }
const free = fs.statfsSync(os.homedir()), gigabytes = free.bavail * free.bsize / 1e9
if (gigabytes < 1.5) { notes.push(`Only ${gigabytes.toFixed(1)} GB were free on the disk: macOS may have been moving memory to it.`); say(notes.at(-1)) }
for (const what of o.only) {
  const able = here.filter(n => !(engines[n].noJavaScript && ((what === 'response' && !o.outside) || what === 'spikes')))
  if (able.length < here.length) notes.push(`LilyFrame in pure Froglet has no ${what === 'spikes' ? 'image durations' : 'response times'}: they are read by the page’s own script, and this page runs no JavaScript.${what === 'response' ? ' --outside times it, once macOS lets it.' : ''}`)
  if (what === 'spikes' && o.page === 'chat') notes.push('The chat has no list that scrolls: the scrolling scene needs --page lantern.')
  for (let round = what === 'start' ? 0 : 1; round <= (what === 'disk' ? 1 : o.runs); round++) for (let k = 0; k < able.length; k++) {
    const name = able[(k + Math.max(0, round - 1)) % able.length]
    // A run during which the machine became busy is set aside and done again, three times at most.
    for (let again = 0; ; again++) {
      latest = []; if (what !== 'disk') { await calm(); say(`${what}, ${round ? `run ${round} of ${o.runs}` : 'first start'}, ${LABELS[name]}`) }
      const before = os.loadavg()[0]
      try { await measures[what](name, round) } catch (e) { notes.push(`${what}${what === 'disk' ? '' : `, run ${round}`}: ${e.message}`); say(e.message); break }
      const after = os.loadavg()[0]; if (what === 'disk' || round === 0) break
      if (after > o.maxLoad && again < 3) { for (const { list, value } of latest) list.splice(list.indexOf(value), 1); redone++; say(`the machine became busy (load ${after.toFixed(1)}): this run is set aside and done again`); continue }
      if (after > o.maxLoad) busy++
      watchLoad(); for (const { value } of latest) value.load = [before, after].map(l => Math.round(l * 10) / 10); break
    }
  }
  if (what === 'spikes' && o.long) for (const name of able) { await calm(); say(`ten minutes of light use, ${LABELS[name]}`); try { await long(name) } catch (e) { notes.push(`ten minutes: ${e.message}`); say(e.message) } }
}
if (o.only.includes('start') && result.startStep) notes.push(`The list of windows was read every ${result.startStep} ms: a window’s moment is known to that, no better.`)
for (const n of here) {
  const e = engines[n], builds = Object.entries(e.builds ?? { program: e.program }).filter(([, f]) => f).map(([what, f]) => ({ what, ...buildOf(f) }))
  result.engines[n] = { version: [versions[n], ...(e.builds ? builds.map(b => `${b.what} of ${b.day} (${b.sha256})`) : [])].filter(Boolean).join(', '), builds }
}
for (const [n, runs] of Object.entries(result.memory ?? {})) { const whole = median(runs.map(x => x.total)), alone = median(runs.map(x => x.children)); if (whole - alone > 0.5) notes.push(`${LABELS[n]}: ${(whole - alone).toFixed(1)} MB of its ${whole.toFixed(1)} are in processes macOS runs for it and does not show as its children. Without them it would read ${alone.toFixed(1)} MB.`) }
if (redone) notes.push(`${redone} run${redone > 1 ? 's were' : ' was'} set aside and done again: the machine’s load had gone above ${o.maxLoad}.`)
if (busy) notes.push(`${busy} run${busy > 1 ? 's were' : ' was'} kept though the load had gone above ${o.maxLoad}, after three tries.`)
if (load.min === Infinity) result.load = null
result.notes = [...new Set(notes)]
const clean = scrub(result, secrets()), file = path.resolve(o.json ?? path.join(HERE, 'results', `bench-${result.taken.slice(0, 16).replace(/[-:]/g, '').replace('T', '-')}.json`)), page = file.replace(/\.json$/, '') + '.html'
fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(clean, null, 1)); fs.writeFileSync(page, html(clean))
console.log(text(clean)); say(`written: ${path.basename(file)} and ${path.basename(page)}`)
