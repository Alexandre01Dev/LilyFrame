// Edge 158's references for docs/fidelity.md, per page and per scroll of the bench (report/<run>/site-<name>/scrolls.txt):
// a screenshot drawn by the GPU (Edge's real text raster; the site bench's --disable-gpu shots use the CPU blitter), every
// text line's rectangle in the window (Range.getClientRects over each text node, with its colour), and the elements whose
// group opacity is below 1 (for the engine bug that fades such layers twice under Edge text).
// node edgeref.mjs <scratchpad> <conformance-data> <run folder name> [page ...]
// EDGEREF_SITES and EDGEREF_OUT stand for <conformance-data>/sites and <conformance-data>/report/<run> (all.mjs, for a
// suite whose sites and references live elsewhere).
import fs from 'node:fs';
import path from 'node:path';
import { spawn, execFileSync } from 'node:child_process';
import { systemCommand } from './system-command.mjs';
import { Cdp, EDGE, serve, sleep } from './edge.mjs';
const [S, R, RUN, ...only] = process.argv.slice(2);
const PROFILE = path.join(S, 'lily-probe-profile-edgeref');
const OUT = process.env.EDGEREF_OUT || path.join(R, 'report', RUN);
const SITES = process.env.EDGEREF_SITES || path.join(R, 'sites');
// Text lines in window coordinates: one rectangle per line box fragment of each visible text node.
const FRAME = `globalThis.document.getElementById('f').contentWindow`;
const LINES = `(() => {
  const win = ${FRAME}, document = win.document, out = [], vw = win.innerWidth, vh = win.innerHeight;
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (!n.data.trim()) continue;
    const el = n.parentElement; if (!el) continue;
    const cs = win.getComputedStyle(el);
    if (cs.visibility !== 'visible' || +cs.opacity === 0) continue;
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) {
      if (r.width < 1 || r.height < 1 || r.bottom <= 0 || r.top >= vh || r.right <= 0 || r.left >= vw) continue;
      out.push({ x: r.left, y: r.top, w: r.width, h: r.height, color: cs.color, size: parseFloat(cs.fontSize), tag: el.localName });
    }
  }
  return out;
})()`;
const GROUPS = `(() => { const win = ${FRAME}; let n = 0; for (const e of win.document.querySelectorAll('body *')) { const o = +win.getComputedStyle(e).opacity; if (o < 1 && o > 0 && e.children.length + e.childNodes.length > 0 && e.getClientRects().length) n++; } return n; })()`;
const pages = only.length ? only : fs.readdirSync(OUT).filter(d => d.startsWith('site-')).map(d => d.slice(5)).sort();
fs.rmSync(PROFILE, { recursive: true, force: true });
// No --disable-gpu: Edge's text raster as a user sees it.
const edge = spawn(EDGE, ['--headless=new', '--no-first-run', '--disable-extensions', '--user-data-dir=' + PROFILE, '--force-device-scale-factor=1', '--window-size=1000,1000', '--remote-debugging-port=0', 'about:blank'], { stdio: 'ignore' });
let port = null;
for (let i = 0; i < 100 && !port; i++) { await sleep(200); try { port = fs.readFileSync(path.join(PROFILE, 'DevToolsActivePort'), 'utf8').split(/\r?\n/); } catch { } }
const cdp = new Cdp(`ws://127.0.0.1:${port[0]}${port[1]}`); await cdp.open;
const version = (await cdp.send('Browser.getVersion')).product;
let done = 0;
for (const name of pages) {
  const dir = path.join(OUT, 'site-' + name), site = path.join(SITES, name);
  fs.mkdirSync(dir, { recursive: true });
  if (!fs.existsSync(path.join(site, 'index.html'))) continue;
  const scrolls = fs.existsSync(path.join(dir, 'scrolls.txt')) ? fs.readFileSync(path.join(dir, 'scrolls.txt'), 'utf8').split(/\r?\n/).filter(Boolean).map(Number) : [0];
  const server = await serve(site);
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const s = (m, p) => cdp.send(m, p, sessionId);
  try {
    await s('Page.enable');
    // The bench's window: a 1000×1000 viewport with its scrollbar (headless --window-size sets the outer window, 976×908
    // inside; emulating the metrics would drop the scrollbar), so the window is grown by what its frame takes.
    const { windowId } = await cdp.send('Browser.getWindowForTarget', { targetId });
    for (let k = 0; k < 3; k++) {
      const [iw, ih] = (await s('Runtime.evaluate', { expression: '[innerWidth, innerHeight]', returnByValue: true })).result.value;
      if (iw === 1000 && ih === 1000) break;
      const { bounds } = await cdp.send('Browser.getWindowBounds', { windowId });
      await cdp.send('Browser.setWindowBounds', { windowId, bounds: { width: bounds.width + 1000 - iw, height: bounds.height + 1000 - ih } });
      await sleep(100);
    }
    // Always the light scheme, whatever Windows' theme: the hosts are benched with --color-scheme light, and a page that
    // follows prefers-color-scheme shot dark scores about 1 % and measures nothing (big-mdn-grid, pico-html, found
    // 2026-11-26). Emulated before the page loads; Edge's own forced dark mode off too.
    await s('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    try { await s('Emulation.setAutoDarkModeOverride', { enabled: false }); } catch { }
    const loaded = cdp.once('Page.loadEventFired', sessionId);
    await s('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/__frame.html` });
    await loaded;
    await s('Runtime.evaluate', { expression: `${FRAME}.document.fonts.ready.then(() => new Promise(r => setTimeout(r, 400)))`, awaitPromise: true });
    // Checked in the page's own frame, and written with the reference.
    const light = (await s('Runtime.evaluate', { expression: `${FRAME}.matchMedia('(prefers-color-scheme: light)').matches`, returnByValue: true })).result.value;
    if (light !== true) throw new Error('the page is not in the light colour scheme');
    const groups = (await s('Runtime.evaluate', { expression: GROUPS, returnByValue: true })).result.value;
    const lines = [], stable = [];
    const scale = (await s('Runtime.evaluate', { expression: 'devicePixelRatio', returnByValue: true })).result.value;
    for (let i = 0; i < scrolls.length; i++) {
      await s('Runtime.evaluate', { expression: `${FRAME}.scrollTo({ top: ${scrolls[i]}, behavior: 'instant' }); new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 150))))`, awaitPromise: true });
      // The same rule for every page: the picture kept is one that came twice in a row (a lazy image, a late font or
      // a transition still moving gives two different ones); a page that never rests (a video, an endless animation)
      // keeps its twelfth and says so.
      const take = async () => (await s('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: 1000, height: 1000, scale: 1 } })).data;
      let shot = await take(), rested = false;
      for (let tries = 0; tries < 11 && !rested; tries++) {
        await sleep(200);
        const next = await take();
        rested = next === shot;
        shot = next;
      }
      stable.push(rested);
      fs.writeFileSync(path.join(dir, `edgegpu-${i}.png`), Buffer.from(shot, 'base64'));
      lines.push((await s('Runtime.evaluate', { expression: LINES, returnByValue: true })).result.value);
    }
    fs.writeFileSync(path.join(dir, 'edgegpu.json'), JSON.stringify({ edge: version, colorScheme: 'light', width: 1000, height: 1000, scale, stable, scrolls, groupOpacity: groups, lines }));
  } catch (e) { fs.writeFileSync(path.join(dir, 'edgegpu.json'), JSON.stringify({ edge: version, error: e.message })); }
  await cdp.send('Target.closeTarget', { targetId });
  server.close();
  if (++done % 20 === 0) console.log(done, 'pages');
}
console.log(`${done} pages, ${version}`);
try { await cdp.send('Browser.close'); } catch { }
await sleep(1500);
try { execFileSync(systemCommand('powershell'), ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*lily-probe-profile-edgeref*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]); } catch { }
await sleep(500);
fs.rmSync(PROFILE, { recursive: true, force: true });
if (edge.exitCode === null) edge.kill();
