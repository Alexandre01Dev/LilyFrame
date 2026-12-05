// Where the bench's two walks part: Edge's (ChromeLayout: body, then every element child, svg content left out) redone with
// tag names, against the compiler's compared elements in report/corpus/site-<name>/elements.json.
// node walkdiff.mjs <scratchpad> <conformance-data> <site> [site ...]
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn, execFileSync } from 'node:child_process';
import { systemCommand } from './system-command.mjs';
const [S, R, ...names] = process.argv.slice(2);
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const PROFILE = path.join(S, 'lily-probe-profile-walkdiff');
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.woff2': 'font/woff2', '.mp4': 'video/mp4' };
const sleep = ms => new Promise(r => setTimeout(r, ms));
function serve(root) {
  const server = http.createServer((req, res) => {
    const file = path.join(root, decodeURIComponent(new URL(req.url, 'http://x').pathname));
    if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
    // As the bench serves a site: nothing from outside, scripts blocked by the policy.
    res.writeHead(200, { 'Content-Type': TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream', 'Content-Security-Policy': "default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:" });
    res.end(fs.readFileSync(file));
  });
  return new Promise(r => server.listen(0, '127.0.0.1', () => r(server)));
}
class Cdp {
  constructor(url) { this.ws = new WebSocket(url); this.id = 0; this.wait = new Map(); this.listeners = [];
    this.ws.onmessage = m => { const j = JSON.parse(m.data); if (j.id && this.wait.has(j.id)) { const { ok, ko } = this.wait.get(j.id); this.wait.delete(j.id); j.error ? ko(new Error(j.error.message)) : ok(j.result); } else for (const l of this.listeners) l(j); };
    this.open = new Promise((ok, ko) => { this.ws.onopen = ok; this.ws.onerror = ko; }); }
  send(method, params = {}, sessionId) { const id = ++this.id; this.ws.send(JSON.stringify({ id, method, params, sessionId })); return new Promise((ok, ko) => this.wait.set(id, { ok, ko })); }
  once(method, sessionId, timeout = 15000) { return new Promise(ok => { const t = setTimeout(() => ok(null), timeout); const l = j => { if (j.method === method && j.sessionId === sessionId) { clearTimeout(t); this.listeners = this.listeners.filter(x => x !== l); ok(j.params); } }; this.listeners.push(l); }); }
}
const WALK = `(() => { const out = []; (function walk(e, depth) {
  out.push({ tag: e.localName, id: e.id || '', cls: (e.getAttribute('class') || '').trim().split(/\\s+/).slice(0, 2).join('.'), depth, shown: e.getClientRects().length > 0 });
  if (e.namespaceURI === 'http://www.w3.org/2000/svg') return;
  for (const c of e.children) walk(c, depth + 1); })(document.body, 0); return out; })()`;
fs.rmSync(PROFILE, { recursive: true, force: true });
const edge = spawn(EDGE, ['--headless=new', '--disable-gpu', '--no-first-run', '--disable-extensions', '--user-data-dir=' + PROFILE, '--force-device-scale-factor=1', '--window-size=1000,1000', '--remote-debugging-port=0', 'about:blank'], { stdio: 'ignore' });
let port = null;
for (let i = 0; i < 100 && !port; i++) { await sleep(200); try { port = fs.readFileSync(path.join(PROFILE, 'DevToolsActivePort'), 'utf8').split(/\r?\n/); } catch { } }
const cdp = new Cdp(`ws://127.0.0.1:${port[0]}${port[1]}`); await cdp.open;
const report = [];
for (const name of names) {
  const server = await serve(path.join(R, 'sites', name));
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  await cdp.send('Page.enable', {}, sessionId);
  const loaded = cdp.once('Page.loadEventFired', sessionId);
  await cdp.send('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/index.html` }, sessionId);
  await loaded; await sleep(300);
  const edgeWalk = (await cdp.send('Runtime.evaluate', { expression: WALK, returnByValue: true }, sessionId)).result.value;
  await cdp.send('Target.closeTarget', { targetId }); server.close();
  const els = JSON.parse(fs.readFileSync(path.join(R, 'report', process.env.BENCH_OUT || 'corpus', 'site-' + name, 'elements.json'), 'utf8'));
  const core = els.map(e => e.tag);
  let i = 0; while (i < core.length && i < edgeWalk.length && core[i] === edgeWalk[i].tag) i++;
  const ctx = (a, k) => a.slice(Math.max(0, k - 3), k + 4).map((x, j) => (j + Math.max(0, k - 3) === k ? '>>' : '') + (typeof x === 'string' ? x : `${x.tag}${x.id ? '#' + x.id : ''}${x.cls ? '.' + x.cls : ''}`)).join(' ');
  // What follows the first difference: is the core's next element Edge's (Edge has one more) or the reverse?
  let kind = '';
  if (i < Math.min(core.length, edgeWalk.length)) {
    const edgeMore = core.slice(i, i + 6).join() === edgeWalk.slice(i + 1, i + 7).map(x => x.tag).join();
    const coreMore = core.slice(i + 1, i + 7).join() === edgeWalk.slice(i, i + 6).map(x => x.tag).join();
    kind = edgeMore ? `Edge has an extra <${edgeWalk[i].tag}> here` : coreMore ? `the core has an extra <${core[i]}> here` : 'both differ from here';
  } else kind = core.length > edgeWalk.length ? `the core has ${core.length - edgeWalk.length} more at the end` : `Edge has ${edgeWalk.length - core.length} more at the end`;
  const parent = i < edgeWalk.length ? (() => { for (let k = i - 1; k >= 0; k--) if (edgeWalk[k].depth < edgeWalk[i].depth) return `${edgeWalk[k].tag}${edgeWalk[k].id ? '#' + edgeWalk[k].id : ''}${edgeWalk[k].cls ? '.' + edgeWalk[k].cls : ''}`; return ''; })() : '';
  // All the tags Edge has more or fewer of, over the whole page.
  const count = a => a.reduce((m, t) => (m[t] = (m[t] || 0) + 1, m), {});
  const ce = count(edgeWalk.map(x => x.tag)), cc = count(core);
  const diff = [...new Set([...Object.keys(ce), ...Object.keys(cc)])].filter(t => (ce[t] || 0) !== (cc[t] || 0)).map(t => `${t} ${cc[t] || 0}/${ce[t] || 0}`).join(', ');
  report.push({ name, core: core.length, edge: edgeWalk.length, first: i, kind, parent, coreCtx: ctx(core, i), edgeCtx: ctx(edgeWalk, i), counts: diff });
  console.log(`${name}: core ${core.length}, Edge ${edgeWalk.length}; first difference at #${i} (in ${parent}): ${kind}\n   core: ${ctx(core, i)}\n   Edge: ${ctx(edgeWalk, i)}\n   tags core/Edge: ${diff}`);
}
fs.writeFileSync(path.join(R, 'report', process.env.BENCH_OUT || 'corpus', 'walkdiff.json'), JSON.stringify(report, null, 1));
try { await cdp.send('Browser.close'); } catch { }
await sleep(1500);
try { execFileSync(systemCommand('powershell'), ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*lily-probe-profile-walkdiff*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]); } catch { }
await sleep(500);
fs.rmSync(PROFILE, { recursive: true, force: true });
if (edge.exitCode === null) edge.kill();
