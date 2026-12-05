// The reference: each todo page in headless Edge, its TODO-STEP lines collected (a profile of its own, killed by its
// path only). usage: node edge-steps.mjs <site folder> <out.json> [page.html...]
import { spawn, execFileSync } from 'node:child_process';
import { mkdtemp, readFile, writeFile, readdir } from 'node:fs/promises';
import { rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, basename } from 'node:path';
import { pathToFileURL } from 'node:url';

const [site, out, ...only] = process.argv.slice(2);
const pages = only.length ? only : (await readdir(site)).filter((f) => f.endsWith('.html'));
// (Edge and PowerShell by their absolute paths; the profile a new private folder of this run's: mkdtemp, a random name.)
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const POWERSHELL = join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
const profile = await mkdtemp(join(tmpdir(), 'lily-jsbridge-todo-profile-'));
spawn(EDGE, ['--headless=new', '--no-first-run', '--remote-debugging-port=0',
  `--user-data-dir=${profile}`, '--allow-file-access-from-files', 'about:blank'], { stdio: 'ignore' });
// (Edge's processes on that profile, by its folder's unique name; then the folder.)
function kill() {
  try {
    execFileSync(POWERSHELL, ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*${basename(profile)}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]);
  } catch {}
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch {}
}
let port;
for (let i = 0; i < 80 && !port; i++) {
  await new Promise((r) => setTimeout(r, 250));
  try { port = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0].trim(); } catch {}
}
if (!port) { console.log('no DevToolsActivePort'); kill(); process.exit(1); }
const results = {};
try {
  for (const page of pages) {
    const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((r) => ws.addEventListener('open', r, { once: true }));
    let id = 0;
    const steps = [];
    let done;
    const finished = new Promise((r) => (done = r));
    ws.addEventListener('message', (e) => {
      const m = JSON.parse(e.data);
      if (m.method === 'Runtime.consoleAPICalled') {
        const text = m.params.args.map((a) => a.value ?? a.description ?? '').join(' ');
        if (text.startsWith('TODO-STEP ')) {
          const rest = text.slice(10);
          const space = rest.indexOf(' ');
          steps.push({ name: rest.slice(0, space), html: rest.slice(space + 1) });
        } else if (text.startsWith('TODO-ERROR')) steps.push({ name: 'error', html: text });
        if (text === 'TODO-DONE') done();
      }
    });
    const send = (method, params = {}) => ws.send(JSON.stringify({ id: ++id, method, params }));
    send('Runtime.enable');
    send('Page.navigate', { url: pathToFileURL(join(site, page)).href });
    await Promise.race([finished, new Promise((r) => setTimeout(r, 15000))]);
    results[page] = steps;
    ws.close();
    console.log(page, steps.length, 'steps');
  }
} finally {
  kill();
}
await writeFile(out, JSON.stringify(results, null, 1));
