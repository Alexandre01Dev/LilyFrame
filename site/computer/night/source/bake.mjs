// Draws the sets and writes them where the page reads them:  node bake.mjs cinema wide 240 [scale]
// It needs the local server (8125) and the hidden Chrome (9333), one at a time: run it through place.sh.
import { writeFileSync, mkdirSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import * as sets from '../sets.js'
const [name, view, many = '64', scale] = process.argv.slice(2), here = path.dirname(fileURLToPath(import.meta.url)), folder = path.join(here, '../..', sets[name].files); mkdirSync(folder, { recursive: true })
const tab = await (await fetch('http://127.0.0.1:9333/json/new?about:blank', { method: 'PUT' })).json(), ws = new WebSocket(tab.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r)
const close = () => fetch('http://127.0.0.1:9333/json/close/' + tab.id); for (const s of ['SIGTERM', 'SIGINT']) process.on(s, () => close().finally(() => process.exit(1)))
let id = 0; const wait = new Map(); ws.onmessage = e => { const m = JSON.parse(e.data); wait.get(m.id)?.(m); wait.delete(m.id) }
const say = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })) })
const run = async expression => { const r = (await say('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result; if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value }
await say('Network.enable'); await say('Network.setCacheDisabled', { cacheDisabled: true }); await say('Page.navigate', { url: 'http://localhost:8125/lilyframe/computer/night/source/bake.html' })
try {
  await run('new Promise(r => { const t = setInterval(() => window.ready && (clearInterval(t), r()), 50) })')
  for (const mirror of [false, true]) {
    const s = +(scale ?? (view === 'wide' ? 1.6 : 1.4)) * (mirror ? .6 : 1), o = await run(`bake('${name}', ${JSON.stringify({ view, mirror, scale: s, many: Math.round(many * (mirror ? .7 : 1)) })})`)
    for (const k of ['a', 't', 'u']) { const file = path.join(folder, `${view}-${mirror ? 'm' : ''}${k}.webp`), data = Buffer.from(o[k], 'base64'); writeFileSync(file, data); console.log(path.basename(file), (data.length / 1024).toFixed(0) + ' KB') }
    console.log(mirror ? 'reflection' : 'set', (o.ms / 1000).toFixed(1) + ' s')
  }
} catch (e) { console.log(String(e.message).slice(0, 1500)) }
await close(); process.exit(0)
