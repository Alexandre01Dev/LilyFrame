// The processes this tool started, and nothing else. Each is known by its number and the time it began, so that a number
// macOS gave to another program since is never stopped. No name is ever searched for to stop something.
import { spawn, execFileSync } from 'node:child_process'
import fs from 'node:fs'

const mine = new Map(), folders = new Set()   // number -> when it began, and the program we started it comes from; temporary folders
export const output = (command, args) => { try { return execFileSync(command, args, { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, LC_ALL: 'C' } }) } catch (e) { return String(e.stdout ?? '') } }
export const sleep = ms => new Promise(r => setTimeout(r, ms))

export function table(text = output('/bin/ps', ['-Ao', 'pid=,ppid=,lstart=,comm='])) {
  return text.split('\n').flatMap(l => { const m = l.match(/^\s*(\d+)\s+(\d+)\s+(\S+\s+\S+\s+\d+\s+[\d:]+\s+\d+)\s+(.*)$/); return m ? [{ pid: +m[1], parent: +m[2], began: m[3], path: m[4] }] : [] })
}
/** A process and all that descend from it. */
export function family(root, rows = table()) {
  const out = rows.filter(p => p.pid === root)
  for (let i = 0; i < out.length; i++) out.push(...rows.filter(p => p.parent === out[i].pid && !out.includes(p)))
  return out
}
const remember = (rows, root) => { for (const p of rows) mine.set(p.pid, { began: p.began, root }) }
/** Those of ours that still run, their new descendants included: all, or those of one program we started. */
function alive(root) {
  const rows = table(), began = new Map(rows.map(p => [p.pid, p.began])), left = () => [...mine].filter(([pid, m]) => began.get(pid) === m.began && (!root || m.root === root))
  for (const [pid, m] of left()) remember(family(pid, rows), m.root)
  return left().map(([pid]) => pid)
}
const signal = (pid, name) => { try { process.kill(pid, name) } catch {} }

export function start(command, args, { env, cwd, log }) {
  const file = fs.openSync(log, 'w'), child = spawn(command, args, { env, cwd, stdio: ['ignore', file, file] }); fs.closeSync(file)
  const state = { pid: child.pid, gone: false, error: null }
  child.on('exit', code => { state.gone = true; state.code = code }); child.on('error', e => { state.gone = true; state.error = e.message })
  if (child.pid) remember(family(child.pid), child.pid)
  return state
}
export async function stop(state) {
  const root = state?.pid; if (!root) return
  alive(root); if (!state.gone) signal(root, 'SIGTERM')
  for (let i = 0; i < 30 && alive(root).length; i++) await sleep(100)
  for (const pid of alive(root)) signal(pid, 'SIGTERM')
  for (let i = 0; i < 10 && alive(root).length; i++) await sleep(100)
  for (const pid of alive(root)) signal(pid, 'SIGKILL')
  await sleep(100); if (!alive(root).length) for (const [pid, m] of mine) if (m.root === root) mine.delete(pid)
}
export const temporary = folder => (folders.add(folder), folder)
let ended = false
/** At once, without waiting: Ctrl+C, an error, the end. */
export function finish() {
  if (ended) return; ended = true
  for (const name of ['SIGTERM', 'SIGKILL']) { const left = mine.size ? alive() : []; for (const pid of left) signal(pid, name); if (left.length) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500) }
  for (const f of folders) try { fs.rmSync(f, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }) } catch {}
}
export function guard() {
  process.on('exit', finish)
  for (const [name, code] of [['SIGINT', 130], ['SIGTERM', 143], ['SIGHUP', 129]]) process.on(name, () => { finish(); process.exit(code) })
  for (const name of ['uncaughtException', 'unhandledRejection']) process.on(name, e => { console.error(`bench: ${e?.message ?? e}`); finish(); process.exit(1) })
}
