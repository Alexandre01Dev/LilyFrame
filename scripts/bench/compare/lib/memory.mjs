// What a process holds, as macOS charges it (`footprint`, Activity Monitor's Memory column), cut in two: graphics (window
// surfaces, textures, what the graphics driver maps) and the rest. The groups are Scalpel's, the tool the published figures
// were read with (native/unbound-electron/tools/scalpel.cjs). MB are 1,048,576 bytes.
import { median } from './stats.mjs'
import { output, family, sleep } from './processes.mjs'

export const isGraphics = c => /graphics|IOSurface|IOAccelerator|CoreAnimation|^CG |CoreGraphics|CoreImage|Image IO|CoreUI|ColorSync/.test(c) && !/^malloc/i.test(c)
const UNITS = { B: 1, KB: 1024, MB: 1048576, GB: 1073741824 }, MB = 1048576

/** One process's answer from `footprint -f bytes -p <number>`: its total and its categories, in bytes. */
export function readFootprint(text) {
  let found = null
  for (const line of text.split('\n')) {
    const head = line.match(/^(.*?) \[(\d+)\]: \d+-bit\s+Footprint: ([\d.]+) (B|KB|MB|GB)/)
    if (head) { if (found) break; found = { pid: +head[2], total: Math.round(head[3] * UNITS[head[4]]), categories: [] }; continue }
    if (/^(Shared with |Auxiliary data:|Summary)/.test(line)) { if (found) break; continue }
    const row = line.match(/^\s*([\d.]+) (B|KB|MB|GB)\s+[\d.]+ (?:B|KB|MB|GB)\s+[\d.]+ (?:B|KB|MB|GB)\s+\d+\s+(.+?)\s*$/)
    if (found && row && row[3] !== 'TOTAL' && !/\(nofootprint\)$/.test(row[3])) found.categories.push({ category: row[3], bytes: Math.round(row[1] * UNITS[row[2]]) })
  }
  return found
}
/** The processes an application answers for: those it started, and those macOS started for it (WebKit's: launchd's
 *  children, which only the helper `responsible` tells to be this application's). */
export function processesOf(root, responsible) {
  const own = family(root).map(p => p.pid)
  return responsible ? [...new Set([...own, ...output(responsible, [String(root)]).split('\n').filter(l => l.includes('com.apple.WebKit')).map(l => +l.split('\t')[0]).filter(Boolean)])] : own
}
export function sample(root, responsible) {
  const all = processesOf(root, responsible).map(pid => readFootprint(output('/usr/bin/footprint', ['-f', 'bytes', '-p', String(pid)]))).filter(Boolean)
  if (!all.some(p => p.pid === root)) return null
  const total = all.reduce((s, p) => s + p.total, 0) / MB, graphics = all.reduce((s, p) => s + p.categories.filter(c => isGraphics(c.category)).reduce((t, c) => t + c.bytes, 0), 0) / MB
  // (What a list of the application's children alone would show: for Tauri, everything but WebKit.)
  const own = new Set(family(root).map(p => p.pid)), children = all.filter(p => own.has(p.pid)).reduce((s, p) => s + p.total, 0) / MB
  const held = new Map(); for (const p of all) for (const c of p.categories) held.set(c.category, (held.get(c.category) ?? 0) + c.bytes / MB)
  return { total, graphics, rest: total - graphics, processes: all.length, children, most: [...held].sort((a, b) => b[1] - a[1]).slice(0, 8).map(([c, v]) => [c, Math.round(v * 10) / 10]) }
}
/** Three samples two seconds apart, their medians. */
export async function weigh(root, responsible) {
  const samples = []
  for (let i = 0; i < 3; i++) { if (i) await sleep(2000); const s = sample(root, responsible); if (!s) throw new Error('the application ended while it was weighed'); samples.push(s) }
  return { ...Object.fromEntries(['total', 'graphics', 'rest', 'processes', 'children'].map(k => [k, median(samples.map(s => s[k]))])), most: samples.at(-1).most }
}
