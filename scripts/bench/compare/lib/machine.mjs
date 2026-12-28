import os from 'node:os'
import { output } from './processes.mjs'
const line = (c, a) => output(c, a).trim()

/** The machine, without its name nor its user's. */
export function machine() {
  const screen = JSON.parse(line('/usr/bin/osascript', ['-l', 'JavaScript', '-e', 'ObjC.import("AppKit"); const s=$.NSScreen.mainScreen; JSON.stringify({hz:Number(s.maximumFramesPerSecond),slowest:1/Number(s.maximumRefreshInterval),scale:Number(s.backingScaleFactor)})']) || '{}')
  return { model: line('/usr/sbin/sysctl', ['-n', 'hw.model']), chip: line('/usr/sbin/sysctl', ['-n', 'machdep.cpu.brand_string']), cores: os.cpus().length, memoryGB: Math.round(os.totalmem() / 1073741824), system: `macOS ${line('/usr/bin/sw_vers', ['-productVersion'])} (${line('/usr/bin/sw_vers', ['-buildVersion'])})`,
    screen: { hz: screen.hz || 60, varies: Boolean(screen.hz && screen.slowest && screen.slowest < screen.hz * 0.95), slowest: screen.slowest ? Math.round(screen.slowest) : null, scale: screen.scale ?? null }, power: /AC Power/.test(line('/usr/bin/pmset', ['-g', 'batt'])) ? 'mains' : 'battery', node: process.version }
}
/** What must never be in a result: the user's name, their folder, the machine's name (unless it is only a model's name,
 *  as a new Mac's is: that names nobody, and the results say the model). */
export function secrets() {
  const user = os.userInfo(), computer = line('/usr/sbin/scutil', ['--get', 'ComputerName']), full = line('/usr/bin/id', ['-F'])
  return [...new Set([user.homedir, os.tmpdir(), computer, os.hostname(), os.hostname().replace(/\..*/, ''), full, ...full.split(' '), user.username].filter(s => s && s.length > 2 && !/^(i?mac)[ -]?(book)?[ -]?(pro|air|mini|studio)?$/i.test(s)))].sort((a, b) => b.length - a.length)
}
export function scrub(value, words = secrets()) {
  if (typeof value === 'string') return words.reduce((s, w) => s.replace(new RegExp(w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi'), '…'), value).replace(/\/(Users|home|private|var|tmp|opt|Volumes)\/[^\s'",)]*/g, '…')
  if (Array.isArray(value)) return value.map(v => scrub(v, words))
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, scrub(v, words)]))
  return value
}
