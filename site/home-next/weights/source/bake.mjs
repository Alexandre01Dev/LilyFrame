// The still pictures of the weights (../still), taken from the water that moves: run it again after a change in light.js or live.js.
//   node bake.mjs [address of source/] [port of a Chrome with a graphics card]
import { execFileSync } from 'node:child_process'; import { mkdtempSync, writeFileSync, rmSync } from 'node:fs'; import os from 'node:os'; import path from 'node:path'
const [base = 'http://localhost:8125/lilyframe/home-next/weights/source/', port = 9333] = process.argv.slice(2), out = new URL('../still/', import.meta.url).pathname, tmp = mkdtempSync(path.join(os.tmpdir(), 'weights-')), nap = ms => new Promise(r => setTimeout(r, ms))
for (const [name, w, h, dots, q] of [['wide', 1440, 900, 1, 82], ['wide-2', 1440, 900, 1.4, 78], ['narrow', 430, 900, 2, 78]]) {
  const c = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), ws = new WebSocket(c.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r); let n = 0; const p = {}; ws.onmessage = e => { const m = JSON.parse(e.data); p[m.id]?.(m.result) }
  const say = (method, params = {}) => new Promise(r => { p[++n] = r; ws.send(JSON.stringify({ id: n, method, params })) }), run = async s => { const r = await say('Runtime.evaluate', { expression: s, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description); return r.result.value }
  await say('Page.enable'); await say('Emulation.setFocusEmulationEnabled', { enabled: true }); await say('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: dots, mobile: false }); await say('Page.navigate', { url: base + '?level=high' }); for (let i = 0; i < 100 && !await run('self.done').catch(() => 0); i++) await nap(200)
  for (const look of ['lit', 'calm']) { const file = name.replace(/^\w+/, m => `${m}-${look}`), f = path.join(tmp, file + '.png'); writeFileSync(f, Buffer.from((await run(`bake('${look}')`)).split(',')[1], 'base64')); execFileSync('cwebp', ['-quiet', '-m', '6', '-sharp_yuv', '-q', String(q), f, '-o', `${out}${file}.webp`]) } await say('Page.close')
}
rmSync(tmp, { recursive: true, force: true }); process.exit(0)
