// Edge's references for lilyframe-wpt: every element's box of each test page, as LilyFrameConformance's ChromeLayout
// takes them (FrogEngine-Csharp, Tools/LilyFrameConformance/ChromeLayout.cs): the page at its own address in a
// 1000×1000 frame, its scripts blocked (Content-Security-Policy: script-src 'none'; .js files served empty), the walk
// from its body in document order (an svg's and a media element's content left out), the body's box in the page, the
// others' relative to the body's. Added to it: each element's tag (to say where two walks part), the light colour scheme
// forced (Emulation.setEmulatedMedia: headless Edge follows the system's theme otherwise), and a cache, one line a page
// in <cache>/<domain>.jsonl, keyed by the page's bytes (a page already there is not taken again).
//
//   node edge-refs.mjs --wpt <checkout> --cache <folder> --list <pages.tsv> [--taffy <checkout>] [--jobs 6] [--force]
//
// pages.tsv: `lilyframe-wpt list` (path, tab, domain). --taffy: where Ahem comes from while the WPT checkout has no
// /fonts folder (Taffy's scripts/gentest/test_base_style.css carries the same font; it is written to <cache>/ahem.woff
// for the Rust side).
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn, execFileSync } from 'node:child_process';
import { systemCommand } from '../../scripts/fidelity/system-command.mjs';

const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf('--' + name); return i < 0 ? fallback : args[i + 1]; };
const WPT = path.resolve(opt('wpt'));
const CACHE = path.resolve(opt('cache'));
const LIST = opt('list');
const TAFFY = opt('taffy');
const JOBS = Number(opt('jobs', 4));
const FORCE = args.includes('--force');
const PAGE_TIMEOUT = Number(opt('timeout', 20)) * 1000;
const EDGE = process.env.LILYFRAME_CHROME || ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(f => fs.existsSync(f));
const TYPES = { '.html': 'text/html; charset=utf-8', '.htm': 'text/html; charset=utf-8', '.xht': 'application/xhtml+xml; charset=utf-8', '.xhtml': 'application/xhtml+xml; charset=utf-8', '.css': 'text/css', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.svg': 'image/svg+xml', '.js': 'text/javascript', '.ttf': 'font/ttf', '.otf': 'font/otf', '.webp': 'image/webp', '.ico': 'image/x-icon', '.woff': 'font/woff', '.woff2': 'font/woff2', '.xml': 'application/xml', '.txt': 'text/plain', '.json': 'application/json', '.bmp': 'image/bmp', '.avif': 'image/avif', '.mp4': 'video/mp4', '.webm': 'video/webm' };
const sleep = ms => new Promise(r => setTimeout(r, ms));
fs.mkdirSync(CACHE, { recursive: true });

// The key of a page: its length and an FNV-1a of its bytes (lilyframe-wpt computes the same).
export function pageKey(bytes) {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) { h ^= bytes[i]; h = Math.imul(h, 0x01000193) >>> 0; }
  return bytes.length + '-' + h.toString(16).padStart(8, '0');
}

// Ahem without the checkout's /fonts: Taffy's copy.
const overrides = new Map();
let ahemFrom = 'the checkout (/fonts/Ahem.ttf)';
if (!fs.existsSync(path.join(WPT, 'fonts', 'Ahem.ttf'))) {
  if (!TAFFY) { console.error('The checkout has no fonts/Ahem.ttf: --taffy <Taffy checkout> gives the stand-in.'); process.exit(64); }
  const css = fs.readFileSync(path.join(TAFFY, 'scripts', 'gentest', 'test_base_style.css'), 'utf8');
  const source = /src:\s*(url\(data:[^)]*\)[^;]*);/.exec(css)[1];
  overrides.set('/fonts/ahem.css', `@font-face { font-family: 'Ahem'; src: ${source}; }`);
  fs.writeFileSync(path.join(CACHE, 'ahem.woff'), Buffer.from(/base64,([^)"']*)/.exec(source)[1], 'base64'));
  ahemFrom = "Taffy's test_base_style.css (the checkout has no /fonts)";
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  if (url.pathname === '/__frame') {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(`<!doctype html><meta charset=utf-8><body style="margin:0"><iframe id=f src="${url.searchParams.get('p').replace(/"/g, '&quot;')}" style="width:1000px;height:1000px;border:0;display:block"></iframe>`);
    return;
  }
  let pathname;
  try { pathname = decodeURIComponent(url.pathname); } catch { res.writeHead(400); res.end(); return; }
  if (overrides.has(pathname)) { res.writeHead(200, { 'Content-Type': 'text/css' }); res.end(overrides.get(pathname)); return; }
  const file = path.join(WPT, pathname);
  if (!file.startsWith(WPT) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
  const ext = path.extname(file).toLowerCase();
  const headers = { 'Content-Type': TYPES[ext] || 'application/octet-stream' };
  if (['.html', '.htm', '.xht', '.xhtml'].includes(ext)) headers['Content-Security-Policy'] = "script-src 'none'";
  res.writeHead(200, headers);
  res.end(ext === '.js' ? '' : fs.readFileSync(file));
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const ORIGIN = `http://127.0.0.1:${server.address().port}`;

class Cdp {
  constructor(url) { this.ws = new WebSocket(url); this.id = 0; this.wait = new Map(); this.listeners = [];
    this.ws.onmessage = m => { const j = JSON.parse(m.data); if (j.id && this.wait.has(j.id)) { const { ok, ko } = this.wait.get(j.id); this.wait.delete(j.id); j.error ? ko(new Error(j.error.message)) : ok(j.result); } else for (const l of this.listeners) l(j); };
    this.open = new Promise((ok, ko) => { this.ws.onopen = ok; this.ws.onerror = ko; }); }
  send(method, params = {}, sessionId) { const id = ++this.id; this.ws.send(JSON.stringify({ id, method, params, sessionId })); return new Promise((ok, ko) => this.wait.set(id, { ok, ko })); }
  once(method, sessionId, timeout) { return new Promise(ok => { const t = setTimeout(() => { this.listeners = this.listeners.filter(x => x !== l); ok(null); }, timeout); const l = j => { if (j.method === method && j.sessionId === sessionId) { clearTimeout(t); this.listeners = this.listeners.filter(x => x !== l); ok(j.params); } }; this.listeners.push(l); }); }
}

// ChromeLayout's walk, with the tags.
const WALK = `(async () => {
  const doc = document.getElementById('f').contentDocument;
  if (!doc) return { error: 'no document' };
  try { await doc.fonts.load('10px ahem'); } catch (e) {}
  try { await doc.fonts.ready; } catch (e) {}
  // Which boxes of \`content-visibility: auto\` are near the view, and so have contents, is settled at the end of a frame:
  // before it every one of them is empty, which nobody sees. (Told by the source: computed styles asked for inside such a
  // box change what its layout answers. Other pages are read at once, their animations as before.)
  if (doc.documentElement.outerHTML.includes('content-visibility'))
    for (let i = 0; i < 3; i++) await Promise.race([new Promise(r => requestAnimationFrame(r)), new Promise(r => setTimeout(r, 1000))]);
  const root = doc.body;
  const boxes = [], tags = [];
  if (root) {
    const r0 = root.getBoundingClientRect();
    (function walk(e) {
      const r = e.getBoundingClientRect();
      const shown = e.getClientRects().length > 0;
      tags.push(e.localName);
      boxes.push(!shown ? null : e === root ? [r.left, r.top, r.width, r.height] : [r.left - r0.left, r.top - r0.top, r.width, r.height]);
      if (e.namespaceURI === 'http://www.w3.org/2000/svg') return;
      if (/^(CANVAS|VIDEO|AUDIO|METER|PROGRESS)$/.test(e.tagName) || (e.tagName === 'OBJECT' && e.hasAttribute('data'))) return;
      for (const child of e.children) walk(child);
    })(root);
  }
  return { boxes, tags, light: document.getElementById('f').contentWindow.matchMedia('(prefers-color-scheme: light)').matches };
})()`;

const list = fs.readFileSync(LIST, 'utf8').split(/\r?\n/).filter(Boolean).map(l => { const [page, domain] = l.split('\t'); return { page, domain }; });
const fileOf = domain => path.join(CACHE, domain.replace(/[\/\\]/g, '__') + '.jsonl');
const have = new Map();
for (const f of fs.readdirSync(CACHE).filter(f => f.endsWith('.jsonl')))
  for (const line of fs.readFileSync(path.join(CACHE, f), 'utf8').split('\n')) { if (!line) continue; try { const j = JSON.parse(line); have.set(j.page, j.key); } catch { } }
const todo = [];
for (const item of list) {
  let bytes; try { bytes = fs.readFileSync(path.join(WPT, item.page)); } catch { continue; }
  item.key = pageKey(bytes);
  if (FORCE || have.get(item.page) !== item.key) todo.push(item);
}
console.log(`${list.length} pages, ${list.length - todo.length} already in the cache, ${todo.length} to take with ${JOBS} Edge processes.`);
const version = (() => { try { return fs.readdirSync(path.dirname(EDGE)).find(d => /^\d+\.\d+\.\d+\.\d+$/.test(d)) || ''; } catch { return ''; } })();
let wptCommit = ''; try { wptCommit = execFileSync(systemCommand('git'), ['-C', WPT, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(); } catch { }
fs.writeFileSync(path.join(CACHE, 'INFO.json'), JSON.stringify({ browser: EDGE, version, wpt: wptCommit, ahem: ahemFrom, viewport: 1000, scrollbar: /headless[-_]shell/i.test(EDGE) ? 0 : 15, colorScheme: 'light', taken: new Date().toISOString() }, null, 1));

let next = 0, done = 0, errors = 0;
const started = Date.now();
async function job(n) {
  const profile = path.join(CACHE, '.profile-' + process.pid + '-' + n);
  fs.rmSync(profile, { recursive: true, force: true });
  const edge = spawn(EDGE, ['--headless=new', '--disable-gpu', '--no-first-run', '--disable-extensions', '--user-data-dir=' + profile, '--force-device-scale-factor=1', '--window-size=1000,1000', '--remote-debugging-port=0', 'about:blank'], { stdio: 'ignore' });
  let port = null;
  // A busy machine takes its time to start a browser: three minutes, then this job gives up (the others go on).
  for (let i = 0; i < 900 && !port; i++) { await sleep(200); try { port = fs.readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split(/\r?\n/); } catch { } }
  if (!port || port.length < 2) { console.error(`  Edge process ${n} did not start`); try { edge.kill(); } catch { } return; }
  const cdp = new Cdp(`ws://127.0.0.1:${port[0]}${port[1]}`); await cdp.open;
  let tab = null;
  const openTab = async () => {
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] }, sessionId);
    tab = { targetId, sessionId };
  };
  await openTab();
  while (next < todo.length) {
    const item = todo[next++];
    let record;
    try {
      const loaded = cdp.once('Page.loadEventFired', tab.sessionId, PAGE_TIMEOUT);
      await cdp.send('Page.navigate', { url: `${ORIGIN}/__frame?p=${encodeURIComponent('/' + item.page)}` }, tab.sessionId);
      const fired = await loaded;
      const value = await Promise.race([
        cdp.send('Runtime.evaluate', { expression: WALK, awaitPromise: true, returnByValue: true }, tab.sessionId).then(r => r.result.value),
        sleep(PAGE_TIMEOUT).then(() => ({ error: 'the walk did not finish' })),
      ]);
      if (!value || value.error) record = { page: item.page, key: item.key, error: (value && value.error) || 'no result' };
      else if (!value.light) record = { page: item.page, key: item.key, error: 'the page was not in the light scheme' };
      else record = { page: item.page, key: item.key, loaded: !!fired, tags: value.tags, boxes: value.boxes.map(b => b && b.map(v => Math.round(v * 1000) / 1000)) };
      if (!fired || (value && value.error)) { try { await cdp.send('Target.closeTarget', { targetId: tab.targetId }); } catch { } await openTab(); }
    } catch (e) {
      record = { page: item.page, key: item.key, error: String(e.message || e) };
      try { await cdp.send('Target.closeTarget', { targetId: tab.targetId }); } catch { }
      try { await openTab(); } catch { break; }
    }
    if (record.error) errors++;
    fs.appendFileSync(fileOf(item.domain), JSON.stringify(record) + '\n');
    if (++done % 250 === 0) console.log(`  ${done}/${todo.length} (${errors} errors) in ${((Date.now() - started) / 1000).toFixed(0)} s`);
  }
  // (A browser that closes first answers nothing: not waited for.)
  try { await Promise.race([cdp.send('Browser.close'), sleep(2000)]); } catch { }
  await sleep(1000);
  if (edge.exitCode === null) edge.kill();
  await sleep(300);
  try { fs.rmSync(profile, { recursive: true, force: true }); } catch { }
}
// The browsers start one after another, a few seconds apart.
if (todo.length > 0) await Promise.all(Array.from({ length: Math.min(JOBS, todo.length) }, (_, n) => sleep(n * 4000).then(() => job(n)).catch(e => console.error(`  Edge process ${n}: ${e.message || e}`))));
server.close();
// Edge's children of the profiles of this run, should one have outlived its browser.
try { execFileSync(systemCommand('powershell'), ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*.profile-${process.pid}-*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]); } catch { }
for (const d of fs.readdirSync(CACHE).filter(d => d.startsWith('.profile-' + process.pid + '-'))) { try { fs.rmSync(path.join(CACHE, d), { recursive: true, force: true }); } catch { } }
console.log(`${done} pages taken (${errors} errors) in ${((Date.now() - started) / 1000).toFixed(0)} s. Edge ${version}, WPT ${wptCommit.slice(0, 8)}, Ahem from ${ahemFrom}.`);
process.exit(0);
