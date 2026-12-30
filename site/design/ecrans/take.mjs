// What the Froglet version of the first screen takes from the site, as it is: node site/design/ecrans/take.mjs [http://localhost:8801/]
//   froglet/light.fletx    the shaders of the pond's water and of its devices, word for word from home/pond (water.js, solid.js): run it again when one of them changes
//   froglet/mirrors.webp   each app on each of its screens, small, painted by home/pond/print.js: what the water gives back
//   froglet/mirrors.fletx  where each one stands in that picture
// With an address, the pictures are taken again, by a Brave without a window; without one, only the shaders are.
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs'
import { spawn, execFileSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
const here = new URL('.', import.meta.url).pathname, out = join(here, 'froglet'), nap = ms => new Promise(r => setTimeout(r, ms))

// ---- the shaders
const of = (file, name) => { const s = readFileSync(join(here, '../../home/pond', file), 'utf8'), a = s.indexOf(`const ${name} = \``) + `const ${name} = \``.length; return s.slice(a, s.indexOf('`', a)) }
const said = s => s.split('\n').map(l => '    ' + JSON.stringify(l + '\n')).join(' +\n')
writeFileSync(join(out, 'light.fletx'), `// Written by take.mjs: the light of the pond, word for word from site/home/pond. Do not change it here.\n\n` + [['water.js', 'FRAG', 'waterLight', 'The night, the shore and the water'], ['solid.js', 'VERT', 'bodyPlace', 'Where a point of a device stands'], ['solid.js', 'FRAG', 'bodyLight', 'What the night puts on a device']].map(([f, n, name, says]) => `/// ${says} (${f}).\nexport fun ${name}(): String {\n    return ${said(of(f, n)).trimStart()};\n}\n`).join('\n'))
const base = process.argv[2]; if (!base) process.exit(0)

// ---- the pictures
const FINE = .6, ONE = `(async () => { const { print } = await import('/home/pond/print.js'); return Array.from(scene.wins, w => { if (w.pane.id === 'heat' && w.shape[6]) w.pane.e.style.background = w.e.style.background = 'none'; const c = document.createElement('canvas'); print(w.e, c, FINE); return { app: w.pane.id, kind: w.shape[6], url: c.toDataURL() } }) })()`
const WHOLE = (i, app, kind, k) => `(async () => { const { print } = await import('/home/pond/print.js'); const w = scene.wins[${i}], c = document.createElement('canvas'); print(w.e, c, ${k}); return [{ app: '${app}', kind: '${kind}', url: c.toDataURL() }] })()`
const profile = mkdtempSync(join(tmpdir(), 'mirrors-')), brave = spawn('/Applications/Brave Browser.app/Contents/MacOS/Brave Browser', ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--hide-scrollbars', '--disable-background-networking', '--use-angle=metal', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
const port = await new Promise((ok, no) => { let s = ''; brave.stderr.on('data', d => { s += d; const m = s.match(/ws:\/\/127\.0\.0\.1:(\d+)/); if (m) ok(m[1]) }); setTimeout(() => no(Error('no browser')), 20000) })
const got = new Map()
try {
  for (const [w, h, scenes] of [[1440, 800, ['run', 'talk', 'notebook', 'heat', 'drive', 'charge', '!drive', '!heat']], [390, 844, ['!drive']]]) {
    const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r); let n = 0; const wait = new Map; ws.onmessage = m => { const d = JSON.parse(m.data); wait.get(d.id)?.(d.result) }
    const send = (method, params = {}) => new Promise(r => { wait.set(++n, r); ws.send(JSON.stringify({ id: n, method, params })) }), run = async s => { const r = await send('Runtime.evaluate', { expression: s, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description); return r.result.value }
    await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false }); await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] })
    await send('Page.navigate', { url: base + 'design/ecrans/d.html?lang=fr' }); for (let i = 0; i < 60 && !await run('window.done').catch(() => 0); i++) await nap(150)
    for (const k of scenes) { await run(`scene.to('${k}')`); await nap(900); for (const p of await run(k === '!drive' ? WHOLE(4, 'drive', w < 860 ? 'car-tall' : 'car', FINE) : k === '!heat' ? WHOLE(1, 'heat', 'dial', FINE) : ONE.replaceAll('FINE', FINE))) got.set(p.app + ' ' + p.kind, p.url) }
    ws.close()
  }
  // (the game of the console is of the Froglet version alone: its picture is kept beside it)
  for (const kind of ['console', 'web']) got.set('game ' + kind, 'data:image/png;base64,' + readFileSync(join(out, 'game-mirror.png')).toString('base64'))
  // laid in rows, the tall ones first
  const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r); let n = 0; const wait = new Map; ws.onmessage = m => { const d = JSON.parse(m.data); wait.get(d.id)?.(d.result) }
  const send = (method, params = {}) => new Promise(r => { wait.set(++n, r); ws.send(JSON.stringify({ id: n, method, params })) }); await send('Runtime.enable')
  const r = await send('Runtime.evaluate', { returnByValue: true, awaitPromise: true, expression: `(async () => { const l = await Promise.all(${JSON.stringify([...got])}.map(async ([key, url]) => { const i = new Image(); i.src = url; await i.decode(); return { key, i, w: i.width, h: i.height } })); l.sort((a, b) => b.h - a.h || b.w - a.w); const W = 1280, G = 3; let x = 0, y = 0, tall = 0; for (const p of l) { if (x + p.w > W) { x = 0; y += tall + G; tall = 0 } p.x = x; p.y = y; x += p.w + G; tall = Math.max(tall, p.h) } const c = document.createElement('canvas'); c.width = W; c.height = y + tall; const g = c.getContext('2d'); for (const p of l) g.drawImage(p.i, p.x, p.y); return { W, H: c.height, url: c.toDataURL(), cells: l.map(p => [p.key, p.x, p.y, p.w, p.h]) } })()` }), { W, H, url, cells } = r.result.value
  const png = join(profile, 'mirrors.png'); writeFileSync(png, Buffer.from(url.split(',')[1], 'base64')); execFileSync('cwebp', ['-quiet', '-m', '6', '-q', '74', '-alpha_q', '80', png, '-o', join(out, 'mirrors.webp')])
  writeFileSync(join(out, 'mirrors.fletx'), `// Written by take.mjs: where each app on each of its screens stands in mirrors.webp, as parts of its width and of its height.\n\n/// x, y: its upper left corner; wide, high: its size.\nexport record Cell { x: Float, y: Float, wide: Float, high: Float }\n\nexport fun cellOf(app: String, kind: String): Cell? {\n    const key = app + " " + kind;\n${cells.map(([k, x, y, w, h]) => `    if (key == "${k}") { return Cell(x: ${(x / W).toFixed(6)}, y: ${(y / H).toFixed(6)}, wide: ${(w / W).toFixed(6)}, high: ${(h / H).toFixed(6)}); }`).join('\n')}\n    return null;\n}\n`)
  console.log(cells.length, 'pictures in', W, 'x', H); ws.close()
} finally { brave.kill(); await nap(400); rmSync(profile, { recursive: true, force: true }) }
