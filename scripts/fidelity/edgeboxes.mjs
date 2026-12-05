// Edge 158's references for docs/fidelity.md, per page and per scroll of the bench (report/<run>/site-<name>/scrolls.txt):
// a screenshot drawn by the GPU (Edge's real text raster; the site bench's --disable-gpu shots use the CPU blitter), every
// text line's rectangle in the window (Range.getClientRects over each text node, with its colour), and the elements whose
// group opacity is below 1 (for the engine bug that fades such layers twice under Edge text).
// node edgeref.mjs <scratchpad> <conformance-data> <run folder name> [page ...]
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn, execFileSync } from 'node:child_process';
import { systemCommand } from './system-command.mjs';
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const TYPES = { '.html': 'text/html; charset=utf-8', '.htm': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf', '.mp4': 'video/mp4', '.vtt': 'text/vtt', '.json': 'application/json' };
const sleep = ms => new Promise(r => setTimeout(r, ms));
function serve(root) {
  const server = http.createServer((req, res) => {
    // The page is shown as the site bench shows it: in a 1000×1000 frame of an empty page (the frame draws its own
    // scrollbar; headless Edge draws none for a top-level page).
    if (req.url === '/__frame.html') {
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end('<!doctype html><meta charset=utf-8><body style="margin:0;overflow:hidden"><iframe id=f src="/index.html" style="width:1000px;height:1000px;border:0;display:block"></iframe>');
      return;
    }
    const file = path.join(root, decodeURIComponent(new URL(req.url, 'http://x').pathname));
    if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
    // As the site bench serves a page: nothing from outside, scripts blocked.
    res.writeHead(200, { 'Content-Type': TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream', 'Content-Security-Policy': "default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; media-src 'self'" });
    res.end(fs.readFileSync(file));
  });
  return new Promise(r => server.listen(0, '127.0.0.1', () => r(server)));
}
class Cdp {
  constructor(url) { this.ws = new WebSocket(url); this.id = 0; this.wait = new Map(); this.listeners = [];
    this.ws.onmessage = m => { const j = JSON.parse(m.data); if (j.id && this.wait.has(j.id)) { const { ok, ko } = this.wait.get(j.id); this.wait.delete(j.id); j.error ? ko(new Error(j.error.message)) : ok(j.result); } else for (const l of this.listeners) l(j); };
    this.open = new Promise((ok, ko) => { this.ws.onopen = ok; this.ws.onerror = ko; }); }
  send(method, params = {}, sessionId) { const id = ++this.id; this.ws.send(JSON.stringify({ id, method, params, sessionId })); return new Promise((ok, ko) => this.wait.set(id, { ok, ko })); }
  once(method, sessionId, timeout = 20000) { return new Promise(ok => { const t = setTimeout(() => ok(null), timeout); const l = j => { if (j.method === method && j.sessionId === sessionId) { clearTimeout(t); this.listeners = this.listeners.filter(x => x !== l); ok(j.params); } }; this.listeners.push(l); }); }
}
const FRAME = `globalThis.document.getElementById('f').contentWindow`;

const [S2, SITES, OUTFILE, ...names] = process.argv.slice(2);
const PROFILE2 = path.join(S2, 'lily-probe-profile-edgeboxes-h42');
const BOXES = `(() => {
  const win = ${FRAME}, doc = win.document, out = [];
  const shadowed = (cs) => cs && cs.boxShadow && cs.boxShadow !== 'none';
  const walk = (e) => {
    const cs = win.getComputedStyle(e);
    if (cs.display === 'none') return;
    if (shadowed(cs)) { const r = e.getBoundingClientRect(); out.push({ tag: e.localName, id: e.id || null, cls: e.className && e.className.baseVal === undefined ? String(e.className) : null, box: [r.left, r.top, r.width, r.height], shadow: cs.boxShadow }); }
    const before = win.getComputedStyle(e, '::before');
    if (before.content !== 'none' && before.display !== 'none' && shadowed(before)) out.push({ tag: e.localName, id: e.id || null, pseudo: '::before', box: null, shadow: before.boxShadow });
    for (const c of e.children) walk(c);
    const after = win.getComputedStyle(e, '::after');
    if (after.content !== 'none' && after.display !== 'none' && shadowed(after)) out.push({ tag: e.localName, id: e.id || null, pseudo: '::after', box: null, shadow: after.boxShadow });
  };
  walk(doc.documentElement);
  return out;
})()`;
fs.rmSync(PROFILE2, { recursive: true, force: true });
const edge = spawn(EDGE, ['--headless=new', '--no-first-run', '--disable-extensions', '--user-data-dir=' + PROFILE2, '--force-device-scale-factor=1', '--window-size=1000,1000', '--remote-debugging-port=0', 'about:blank'], { stdio: 'ignore' });
let port = null;
for (let i = 0; i < 100 && !port; i++) { await sleep(200); try { port = fs.readFileSync(path.join(PROFILE2, 'DevToolsActivePort'), 'utf8').split(/\r?\n/); } catch { } }
const cdp = new Cdp(`ws://127.0.0.1:${port[0]}${port[1]}`); await cdp.open;
const result = {};
for (const name of names) {
  const server = await serve(path.join(SITES, name));
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const s = (m, p) => cdp.send(m, p, sessionId);
  try {
    await s('Page.enable');
    const { windowId } = await cdp.send('Browser.getWindowForTarget', { targetId });
    for (let k = 0; k < 3; k++) {
      const [iw, ih] = (await s('Runtime.evaluate', { expression: '[innerWidth, innerHeight]', returnByValue: true })).result.value;
      if (iw === 1000 && ih === 1000) break;
      const { bounds } = await cdp.send('Browser.getWindowBounds', { windowId });
      await cdp.send('Browser.setWindowBounds', { windowId, bounds: { width: bounds.width + 1000 - iw, height: bounds.height + 1000 - ih } });
      await sleep(100);
    }
    const loaded = cdp.once('Page.loadEventFired', sessionId);
    await s('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/__frame.html` });
    await loaded;
    await s('Runtime.evaluate', { expression: `${FRAME}.document.fonts.ready.then(() => new Promise(r => setTimeout(r, 400)))`, awaitPromise: true });
    result[name] = (await s('Runtime.evaluate', { expression: BOXES, returnByValue: true })).result.value;
  } catch (e) { result[name] = { error: e.message }; }
  await cdp.send('Target.closeTarget', { targetId });
  server.close();
}
fs.writeFileSync(OUTFILE, JSON.stringify(result, null, 1));
try { await cdp.send('Browser.close'); } catch { }
await sleep(1500);
try { execFileSync(systemCommand('powershell'), ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*lily-probe-profile-edgeboxes-h42*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]); } catch { }
await sleep(500);
fs.rmSync(PROFILE2, { recursive: true, force: true });
console.log('pages', names.length);
