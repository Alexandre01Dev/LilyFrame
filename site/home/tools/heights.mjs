// How tall each section of the page is, at several widths: ../heights.js, which keeps their places until they come. Run it again when a section changes its shape.
//   node heights.mjs [address of the page] [port of a Chrome]
import { writeFileSync } from 'node:fs'
const [base = 'http://localhost:8125/lilyframe/home-next/', port = 9333] = process.argv.slice(2), nap = ms => new Promise(r => setTimeout(r, ms)), WIDTHS = [360, 390, 430, 600, 768, 861, 1024, 1180, 1366, 1440, 1920, 2560], IDS = ['weights', 'compile', 'race', 'froglet', 'game', 'embed', 'ai', 'studio', 'start'], out = { widths: WIDTHS, en: {}, fr: {} }
for (const lang of ['fr', 'en']) {
  const c = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), ws = new WebSocket(c.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r); let n = 0; const p = {}; ws.onmessage = e => { const m = JSON.parse(e.data); p[m.id]?.(m.result) }
  const say = (method, params = {}) => new Promise(r => { p[++n] = r; ws.send(JSON.stringify({ id: n, method, params })) }), run = async s => (await say('Runtime.evaluate', { expression: s, awaitPromise: true, returnByValue: true })).result.value, size = w => say('Emulation.setDeviceMetricsOverride', { width: w, height: w < 700 ? 844 : w < 1400 ? 768 : 900, deviceScaleFactor: 1, mobile: false })
  await say('Page.enable'); await say('Emulation.setFocusEmulationEnabled', { enabled: true }); await size(1366); await say('Page.navigate', { url: `${base}?lang=${lang}&level=still` }); for (let i = 0; i < 100 && !await run('!!window.page?.ready'); i++) await nap(150)
  await run(`(async () => { for (const id of ${JSON.stringify(IDS)}) await page.bring(id) })()`); await nap(1500)
  // The tabs used to be measured with both source files still empty.
  await run("document.getElementById('froglet').scrollIntoView()")
  for (let i = 0; i < 80 && !await run("document.querySelector('#froglet .line') != null"); i++) await nap(100)
  if (!await run("document.querySelector('#froglet .line') != null")) throw Error('missing Froglet code')
  await run("document.fonts.ready.then(() => scrollTo(0,0))")
  for (const id of IDS) out[lang][id] = []
  for (const w of WIDTHS) { await size(w); await nap(700); const l = await run(`${JSON.stringify(IDS)}.map(id => Math.round(document.getElementById(id).getBoundingClientRect().height))`); IDS.forEach((id, i) => out[lang][id].push(l[i])) } await say('Page.close')
}
writeFileSync(new URL('../heights.js', import.meta.url), `// How tall each section is at these widths; written by tools/heights.mjs.\nexport const HEIGHTS = ${JSON.stringify(out).replace(/"(\w+)":/g, '$1: ').replace(/,(?=\d)/g, ', ').replace(/(?<=\]),(?=\w)/g, ', ')}\n`); process.exit(0)
