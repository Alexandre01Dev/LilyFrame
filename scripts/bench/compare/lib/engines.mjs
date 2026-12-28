// Where each engine is, how to get the ones that are missing (nothing is ever downloaded here), how each opens a page.
import fs from 'node:fs'
import path from 'node:path'
import crypto from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { output } from './processes.mjs'

export const HERE = path.resolve(fileURLToPath(new URL('..', import.meta.url)))
const up = (from, wanted) => { for (let d = from; ; d = path.dirname(d)) { if (fs.existsSync(path.join(d, wanted))) return d; if (d === path.dirname(d)) return null } }
const first = list => list.filter(Boolean).find(f => fs.existsSync(f)) ?? null
export const LABELS = { froglet: 'LilyFrame, pure Froglet', v8: 'LilyFrame, V8', quickjs: 'LilyFrame, QuickJS', electron: 'Electron', tauri: 'Tauri', cef: 'CEF' }

export function find(paths, page, env = process.env) {
  const repo = up(HERE, 'native/froglight/Cargo.toml'), kit = env.LILYFRAME_KIT, own = path.join(HERE, 'engines'), at = (base, ...rest) => base && path.join(base, ...rest)
  const bridge = (name, folder) => first([paths[name], at(own, 'lilyframe', name, 'lilyframe_jsbridge.dylib'), at(kit, name, 'lilyframe_jsbridge.dylib'), at(repo, 'native/lilyframe-jsbridge/target', folder, 'liblilyframe_jsbridge.dylib')])
  const froglight = first([paths.froglight, at(own, 'lilyframe/froglight'), at(kit, 'froglight'), at(repo, 'native/froglight/target/release/froglight')])
  const engine = first([paths.engine, at(own, 'lilyframe/Engine.dylib'), at(kit, 'Engine.dylib'), env.FROG_ENGINE, froglight && at(path.dirname(froglight), 'Engine.dylib')])
  const modules = up(process.cwd(), 'node_modules/electron/dist'), electronApp = first([paths.electron, at(own, 'electron/Electron.app'), at(modules, 'node_modules/electron/dist/Electron.app'), path.resolve(process.execPath, '../../lib/node_modules/electron/dist/Electron.app')])
  const tauri = first([paths.tauri, at(own, 'tauri', `lilyframe-bench-${page}`)]), cef = first([paths.cef, at(own, 'cef/Chat.app')]), froglet = path.join(HERE, 'pages', `${page}-froglet`)
  const base = !froglight ? 'FrogLight is not built' : !engine ? 'the drawing engine (Engine.dylib) is not found' : null
  const get = 'LilyFrame: in its repository, `cargo build --release` in native/froglight and in native/lilyframe-jsbridge (add `--features v8 --target-dir target/v8` for V8), then FROG_ENGINE=<Engine.dylib>; or LILYFRAME_KIT=<a folder with froglight, Engine.dylib, quickjs/ and v8/>.'
  const lily = (name, library) => ({ name, missing: base ?? (library ? null : `its JavaScript bridge (${name}) is not found`), how: get, program: froglight, files: [froglight, engine, library].filter(Boolean), builds: { FrogLight: froglight, engine, bridge: library }, folder: path.join(HERE, 'pages', page),
    start: r => ({ command: froglight, args: ['--site', r.folder, '--page', 'index.html', '--size', r.size, ...(name === 'froglet' ? ['--grant', 'froglet-native'] : [])], env: { FROG_ENGINE: engine, LILYFRAME_CACHE: r.profile, ...(r.weighed ? { FROGLIGHT_TRACE_TIMES: '1' } : {}), ...(library ? { FROG_JSBRIDGE: library } : {}), ...(r.hidden ? { FROG_WINDOW_HIDDEN_ON_CREATE: '1' } : {}) } }), ready: /scripts: started/ })
  const host = (name, program, more) => ({ name, missing: program ? null : 'not found', program, files: [], folder: path.join(HERE, 'pages', page), ready: /READY (.*)/, ...more })
  const env3 = r => ({ PAGE: path.join(r.folder, 'index.html'), PROFILE: r.profile, SIZE: r.size, ...(r.hidden ? { HIDDEN: '1' } : {}) })
  const electron = electronApp && (electronApp.endsWith('.app') ? path.join(electronApp, 'Contents/MacOS', plist(electronApp, 'CFBundleExecutable') || 'Electron') : electronApp)
  const cefProgram = cef && path.join(cef, 'Contents/MacOS/Chat')
  const pure = { ...lily('froglet', null), folder: froglet, noJavaScript: true }
  pure.library = fs.existsSync(path.join(froglet, '.lily/froglet')) ? fs.readdirSync(path.join(froglet, '.lily/froglet')).find(f => f.endsWith('.dylib')) : null
  pure.missing = base ?? (!fs.existsSync(froglet) ? `${page} is not written in Froglet` : pure.library ? null : 'its page is not compiled')
  if (!base && fs.existsSync(froglet)) pure.how = 'In pages/chat-froglet: `frog build --lib chat.fletx -o .lily/froglet --shared --page index.html`.'
  return {
    froglet: pure, v8: lily('v8', bridge('v8', 'v8/release')), quickjs: lily('quickjs', bridge('quickjs', 'release')),
    electron: host('electron', electron, { files: [electronApp, path.join(HERE, 'hosts/electron')].filter(Boolean), how: '`npm install electron` in a folder of your own, then run from there, or --path electron=<Electron.app>.', start: r => ({ command: electron, args: [path.join(HERE, 'hosts/electron')], env: env3(r) }) }),
    tauri: host('tauri', tauri, { files: [tauri].filter(Boolean), inside: true, how: '`bash hosts/tauri/build.sh` (Rust needed; cargo fetches Tauri itself unless --offline is given).', start: r => ({ command: tauri, args: [], env: { ...env3(r), ...(r.probe ? { PROBE: r.probe } : {}) } }) }),
    cef: host('cef', cefProgram, { files: [cef].filter(Boolean), how: 'Get CEF 127 for macOS arm64 (Chromium 127.0.6533.120) from CEF’s own builds, or from a program that ships it, then `bash hosts/cef/build.sh <the folder holding its framework>`.', start: r => ({ command: cefProgram, args: [], env: env3(r) }) }),
  }
}
const plist = (app, key) => output('/usr/bin/plutil', ['-extract', key, 'raw', '-o', '-', path.join(app, 'Contents/Info.plist')]).trim()

/** Which build it is, without saying where it is: the file's day and the first digits of its SHA-256. */
export const buildOf = file => ({ day: fs.statSync(file).mtime.toISOString().slice(0, 10), sha256: crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex').slice(0, 12) })

/** The libraries a program needs that macOS does not have (Homebrew's), so that a size counts what must be shipped. */
export function borrowed(file, seen = new Map()) {
  for (const l of output('/usr/bin/otool', ['-L', file]).split('\n').slice(1)) {
    let lib = l.trim().split(' (')[0]; if (lib.startsWith('@rpath/')) lib = path.join(path.dirname(file), lib.slice(7)); if (!/^\/(opt|usr\/local)\//.test(lib)) continue
    let real; try { real = fs.realpathSync(lib) } catch { continue }
    if (!seen.has(real)) { seen.set(real, true); borrowed(real, seen) }
  }
  return [...seen.keys()]
}
const NOT_SHIPPED = /(^|\/)(pictures\.mjs|chat\.fletx|[^/]+\.h|[^/]+\.api\.json|\.work|src)$/
export function weighFolder(where, skip) {
  let bytes = 0, files = 0
  const walk = f => { const s = fs.lstatSync(f); if (skip && NOT_SHIPPED.test(f)) return; if (s.isDirectory()) for (const n of fs.readdirSync(f)) walk(path.join(f, n)); else if (s.isFile()) { bytes += s.size; files++ } }
  walk(where); return { bytes, files }
}
export function disk(e) {
  const parts = [...e.files, ...(e.name in { froglet: 1, v8: 1, quickjs: 1 } ? e.files.flatMap(f => borrowed(f)) : [])].map(f => weighFolder(f)), page = e.inside ? { bytes: 0, files: 0 } : weighFolder(e.folder, true)
  return { bytes: parts.reduce((s, p) => s + p.bytes, page.bytes), files: parts.reduce((s, p) => s + p.files, page.files) }
}
