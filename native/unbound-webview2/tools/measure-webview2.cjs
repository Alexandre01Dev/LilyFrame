#!/usr/bin/env node
'use strict';
// The same WebView2 app, unchanged, on Edge's WebView2 runtime and on unbound-webview2, alternated: from the
// process's spawn to the line the app prints once its page is usable (`MINIMAL_READY` for examples/minimal,
// `UNBOUND_TAURI_READY` for native/unbound-tauri/examples/hello built on wry). Nothing is cached between runs: each
// is a new process, Edge's runtime as the app finds it, unbound-webview2's FrogLight started anew.
//
// node tools/measure-webview2.cjs --app <exe> --runtime <folder holding EBWebView\x64\EmbeddedBrowserWebView.dll>
//   [--runs 7] [--froglight <froglight.exe>]

const { spawn } = require('node:child_process');

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : def;
};
const APP = opt('--app');
const RUNTIME = opt('--runtime');
const RUNS = Number(opt('--runs', '7'));
const FROGLIGHT = opt('--froglight', process.env.UNBOUND_WEBVIEW2_FROGLIGHT);
if (!APP || !RUNTIME) {
  process.stderr.write('measure-webview2: --app <exe> --runtime <folder> [--runs 7] [--froglight <exe>]\n');
  process.exit(2);
}

function once(kind) {
  return new Promise((resolve) => {
    const env = { ...process.env, MINIMAL_EXIT: '1', UNBOUND_TAURI_EXIT: '1' };
    delete env.UNBOUND_WEBVIEW2_TRACE;
    delete env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER;
    if (kind === 'unbound') {
      // (The loader takes the folder with backslashes only.)
      env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = RUNTIME.replace(/\//g, '\\');
      if (FROGLIGHT) env.UNBOUND_WEBVIEW2_FROGLIGHT = FROGLIGHT;
    }
    const t0 = process.hrtime.bigint();
    const child = spawn(APP, [], { env, stdio: ['ignore', 'pipe', 'ignore'] });
    let out = '';
    let ready = null;
    let inner = null;
    child.stdout.on('data', (d) => {
      out += d;
      const m = /(?:MINIMAL_READY|UNBOUND_TAURI_READY) ([\d.]+) ms/.exec(out);
      if (m && ready == null) {
        ready = Number(process.hrtime.bigint() - t0) / 1e6;
        inner = Number(m[1]);
      }
    });
    const timer = setTimeout(() => child.kill(), 30000);
    child.on('exit', (code) => {
      clearTimeout(timer);
      resolve({ ms: ready, sinceMain: inner, ok: ready != null, code });
    });
  });
}

(async () => {
  const runs = { edge: [], unbound: [] };
  for (let i = 0; i < RUNS; i++) {
    for (const kind of i % 2 ? ['unbound', 'edge'] : ['edge', 'unbound']) {
      const r = await once(kind);
      runs[kind].push(r);
      process.stderr.write(`${kind} ${i}: ${r.ok ? r.ms.toFixed(1) + ' ms' : 'failed (exit ' + r.code + ')'}\n`);
      await new Promise((res) => setTimeout(res, 500));
    }
  }
  const median = (xs) => {
    const v = xs.filter((x) => x != null).sort((a, b) => a - b);
    return v.length ? v[Math.floor(v.length / 2)] : null;
  };
  const sum = (k) => ({
    median: median(runs[k].map((r) => r.ms)),
    sinceMain: median(runs[k].map((r) => r.sinceMain)),
    runs: runs[k].map((r) => (r.ms == null ? null : Math.round(r.ms))),
    ok: runs[k].filter((r) => r.ok).length,
  });
  process.stdout.write(JSON.stringify({ app: APP, edge: sum('edge'), unbound: sum('unbound') }, null, 2) + '\n');
})();
