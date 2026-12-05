// WPT files in headless Edge, for the subtests Edge itself passes: a local static server over the WPT checkout (no
// Python: .sub. substitutions, dom/nodes/encoding.py, .any.js and .window.js wrapped as LilyFrameWpt wraps them, and
// a testharnessreport.js that keeps the results), Edge on a profile of its own (killed by its path only).
// usage: node edge-wpt.mjs <wpt root> <out.json> <file list (relative paths, one per line)> [seconds per file]
import { createServer } from 'node:http';
import { spawn, execFileSync } from 'node:child_process';
import { readFileSync, existsSync, writeFileSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { join, extname, basename } from 'node:path';
import { tmpdir } from 'node:os';

const [root, out, list, secondsArg] = process.argv.slice(2);
const seconds = Number(secondsArg || 30);
const files = readFileSync(list, 'utf8').split(/\r?\n/).filter(Boolean);
const types = { '.html': 'text/html', '.htm': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css',
  '.json': 'application/json', '.xml': 'application/xml', '.svg': 'image/svg+xml', '.xhtml': 'application/xhtml+xml',
  '.png': 'image/png', '.gif': 'image/gif', '.jpg': 'image/jpeg', '.txt': 'text/plain', '.py': 'text/plain' };
// As wptrunner's testharnessreport.js: no output in the page (its log would be part of what tests observe).
const REPORT = `setup({ output: false });
add_completion_callback(function (tests, status) {
  window.__wpt = JSON.stringify({ status: status.status, message: status.message,
    tests: tests.map(function (t) { return { name: t.name, status: t.status, message: t.message }; }) });
});`;
function wrap(source, name) {
  const scripts = [];
  let title = null;
  for (const line of source.split('\n')) {
    const m = /^\/\/\s*META:\s*(\w+)=(.*)$/.exec(line);
    if (!m) continue;
    if (m[1] === 'script') scripts.push(m[2].trim());
    else if (m[1] === 'title') title = m[2].trim();
  }
  return `<!DOCTYPE html>\n<meta charset=utf-8>\n<title>${title ?? name}</title>\n<script src="/resources/testharness.js"></script>\n`
    + `<script src="/resources/testharnessreport.js"></script>\n${scripts.map((s) => `<script src="${s}"></script>\n`).join('')}<div id=log></div>\n<script src="${name}"></script>\n`;
}
const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost');
  const path = decodeURIComponent(url.pathname);
  const send = (status, type, body) => { res.writeHead(status, { 'Content-Type': type }); res.end(body); };
  if (path === '/resources/testharnessreport.js') return send(200, 'text/javascript', REPORT);
  if (path.endsWith('/encoding.py')) {
    const label = url.searchParams.get('label') ?? '';
    const escaped = label.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#x27;');
    return send(200, 'text/html', `<!doctype html><meta charset="${escaped}">`);
  }
  const wrapped = /\.(any|window)\.html$/.exec(path);
  if (wrapped) {
    const js = join(root, path.replace(/\.html$/, '.js'));
    if (existsSync(js)) return send(200, 'text/html; charset=utf-8', wrap(readFileSync(js, 'utf8'), path.split('/').pop().replace(/\.html$/, '.js')));
  }
  const file = join(root, path);
  if (!existsSync(file) || !statSync(file).isFile()) return send(404, 'text/plain', 'not found');
  let body = readFileSync(file);
  if (path.includes('.sub.')) {
    body = body.toString('utf8').replace(/\{\{(GET\[([^\]]*)\]|host)\}\}/g, (m, all, name) => (all === 'host' ? 'localhost' : url.searchParams.get(name) ?? ''));
  }
  send(200, types[extname(path).toLowerCase()] ?? 'application/octet-stream', body);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const port = server.address().port;

// (Edge and PowerShell by their absolute paths; the profile a new private folder of this run's: mkdtemp, a random name.)
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const POWERSHELL = join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
const profile = mkdtempSync(join(tmpdir(), 'lily-edge-wpt-profile-'));
spawn(EDGE, ['--headless=new', '--no-first-run', '--remote-debugging-port=0',
  `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
// (Edge's processes on that profile, by its folder's unique name; then the folder.)
function kill() {
  try {
    execFileSync(POWERSHELL, ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*${basename(profile)}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]);
  } catch {}
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch {}
}
let devtools;
for (let i = 0; i < 80 && !devtools; i++) {
  await new Promise((r) => setTimeout(r, 250));
  try { devtools = readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0].trim(); } catch {}
}
if (!devtools) { console.log('no DevToolsActivePort'); kill(); process.exit(1); }
const results = {};
let pass = 0, total = 0;
try {
  for (const f of files) {
    const target = await (await fetch(`http://127.0.0.1:${devtools}/json/new?about:blank`, { method: 'PUT' })).json();
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((r) => ws.addEventListener('open', r, { once: true }));
    let id = 0;
    const pending = new Map();
    // A test's alert, confirm or prompt would hold every evaluation: each is accepted at once.
    ws.addEventListener('message', (e) => {
      const m = JSON.parse(e.data);
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
      if (m.method === 'Page.javascriptDialogOpening') ws.send(JSON.stringify({ id: ++id, method: 'Page.handleJavaScriptDialog', params: { accept: true } }));
    });
    // Each call answered within 5 s, or given up (an empty answer).
    const send = (method, params = {}) => Promise.race([
      new Promise((r) => { const n = ++id; pending.set(n, r); ws.send(JSON.stringify({ id: n, method, params })); }),
      new Promise((r) => setTimeout(() => r({}), 5000)),
    ]);
    await send('Page.enable');
    const page = f.replace(/\.(any|window)\.js$/, '.$1.html');
    await send('Page.navigate', { url: `http://localhost:${port}/${page}` });
    let got = null;
    const until = Date.now() + seconds * 1000;
    while (!got && Date.now() < until) {
      await new Promise((r) => setTimeout(r, 200));
      const r = await send('Runtime.evaluate', { expression: 'window.__wpt || null', returnByValue: true });
      got = r.result?.result?.value ?? null;
    }
    const parsed = got ? JSON.parse(got) : { status: 'timeout', tests: [] };
    results[f] = parsed;
    const p = parsed.tests.filter((t) => t.status === 0).length;
    pass += p;
    total += parsed.tests.length;
    console.log(`${p}/${parsed.tests.length} ${f}${got ? '' : ' (no result)'}`);
    // Kept as it goes: a crash loses nothing run so far.
    writeFileSync(out, JSON.stringify(results, null, 1));
    await fetch(`http://127.0.0.1:${devtools}/json/close/${target.id}`).catch(() => {});
    ws.close();
  }
} finally {
  kill();
  server.close();
}
writeFileSync(out, JSON.stringify(results, null, 1));
console.log(`Edge: ${pass}/${total} in ${files.length} files`);
process.exit(0);
