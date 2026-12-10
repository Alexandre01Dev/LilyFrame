#!/usr/bin/env node
'use strict';
// The time from starting a browser on a page to that page's load: the installed Edge (or Chrome) in app mode, against
// unbound-chromium, on the same page served by this script. The page tells its load by a request of its own
// (`/loaded`), which this server times from the process's start: what an app that starts the browser waits for,
// measured the same way for both. Each run gets a fresh profile folder for Edge (as an app that starts it with
// --user-data-dir does), then the same folder again once that Edge is gone (`warm`). Edge never runs on the user's
// own profile, never syncs and never shows its first-run pages (--no-first-run, --disable-sync).
//
// node tools/measure-chromium.cjs [--runs 5] [--browser <path to msedge.exe or chrome.exe>]

const http = require('node:http');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : def;
};
const RUNS = Number(opt('--runs', '5'));
const BROWSER = opt('--browser', process.platform === 'win32' ? 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe' : '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome');
const SHIM = path.join(__dirname, '..', 'bin', 'unbound-chromium.js');

const PAGE = `<!doctype html><html><head><meta charset="utf-8"><title>unbound-chromium measure</title>
<style>body{font-family:system-ui,sans-serif;margin:24px;background:#f6f7f9}h1{font-size:22px}li{margin:4px 0}</style></head>
<body><h1>A page an app shows</h1><ul>${Array.from({ length: 40 }, (_, i) => `<li>Item ${i + 1}: <b>bold</b> and <i>italic</i></li>`).join('')}</ul>
<script>addEventListener('load', () => { fetch('/loaded?run=' + encodeURIComponent(location.hash.slice(1))).catch(() => {}); });</script>
</body></html>`;

function killTree(child) {
  if (!child || child.exitCode != null) return;
  try {
    if (process.platform === 'win32') execFileSync('taskkill', ['/T', '/F', '/PID', String(child.pid)], { stdio: 'ignore' });
    else process.kill(-child.pid, 'SIGKILL');
  } catch {}
}

/// Every Edge running on `profile`. (msedge.exe relaunches itself at its start: the browser that stays is not the
/// process spawned, and killing that one's tree leaves it running.)
function killBrowserOf(profile) {
  if (process.platform !== 'win32') return;
  const filter = profile.replace(/'/g, "''");
  const script = `Get-CimInstance Win32_Process -Filter "Name='msedge.exe' OR Name='chrome.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('${filter}') } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`;
  try {
    execFileSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], { stdio: 'ignore', timeout: 30000 });
  } catch {}
}

async function main() {
  const waiting = new Map();
  const server = http.createServer((req, res) => {
    const u = new URL(req.url, 'http://x');
    if (u.pathname === '/loaded') {
      const w = waiting.get(u.searchParams.get('run'));
      if (w) w(Date.now());
      res.writeHead(204).end();
      return;
    }
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(PAGE);
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${server.address().port}/`;

  async function once(kind, run, profile) {
    const url = `${base}#${run}`;
    const loaded = new Promise((resolve) => waiting.set(run, resolve));
    const t0 = Date.now();
    const child = kind === 'edge'
      ? spawn(BROWSER, [`--app=${url}`, `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-sync', '--window-size=800,600'], { stdio: 'ignore', detached: process.platform !== 'win32' })
      : spawn(process.execPath, [SHIM, `--app=${url}`, '--window-size=800,600'], { stdio: 'ignore', env: { ...process.env, UNBOUND_CHROMIUM_QUIET: '1', UNBOUND_ELECTRON_QUIET: '1' }, detached: process.platform !== 'win32' });
    const timeout = new Promise((resolve) => setTimeout(() => resolve(null), 30000));
    const t1 = await Promise.race([loaded, timeout]);
    waiting.delete(run);
    killTree(child);
    if (profile) killBrowserOf(profile);
    await new Promise((r) => setTimeout(r, 800));
    return t1 == null ? null : t1 - t0;
  }

  const results = { edgeCold: [], edgeWarm: [], unbound: [] };
  // (Edge never runs on the user's own profile: one new temporary profile per run, under one folder that is left in
  // the temporary folder and named on stderr, not deleted here.)
  const profiles = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-measure-edge-'));
  process.stderr.write(`measure-chromium: Edge's temporary profiles: ${profiles}\n`);
  for (let i = 0; i < RUNS; i++) {
    const profile = path.join(profiles, `run-${i}`);
    fs.mkdirSync(profile);
    results.edgeCold.push(await once('edge', `edge-cold-${i}`, profile));
    results.edgeWarm.push(await once('edge', `edge-warm-${i}`, profile));
    results.unbound.push(await once('unbound', `unbound-${i}`, null));
  }
  server.close();
  const median = (xs) => {
    const v = xs.filter((x) => x != null).sort((a, b) => a - b);
    return v.length ? v[Math.floor(v.length / 2)] : null;
  };
  const out = Object.fromEntries(Object.entries(results).map(([k, v]) => [k, { runs: v, median: median(v) }]));
  out.browser = BROWSER;
  out.edgeProfiles = profiles;
  out.machine = `${os.cpus()[0].model}, ${os.platform()} ${os.release()}`;
  process.stdout.write(JSON.stringify(out, null, 2) + '\n');
}

main().catch((e) => {
  process.stderr.write(`${e.stack}\n`);
  process.exit(1);
});
