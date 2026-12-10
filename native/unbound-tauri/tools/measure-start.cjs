#!/usr/bin/env node
'use strict';
// The start of examples/hello on FrogLight (tauri-runtime-froglight) against the same app on wry (WebView2 on
// Windows, WKWebView on macOS): from the process's spawn to its page being usable, a command answered and an event
// received (`UNBOUND_TAURI_READY`), each run alternating the two, medians of --runs (7). Both builds are release
// builds of the same sources (`cargo build --release -p unbound-tauri-hello`, and with `--no-default-features
// --features wry` into another target folder).
//
// node tools/measure-start.cjs --frog <exe> --wry <exe> [--runs 7]

const { spawn } = require('node:child_process');

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : def;
};
const RUNS = Number(opt('--runs', '7'));
const EXES = { froglight: opt('--frog'), wry: opt('--wry') };

function once(exe) {
  return new Promise((resolve) => {
    const t0 = process.hrtime.bigint();
    const child = spawn(exe, [], { env: { ...process.env, UNBOUND_TAURI_EXIT: '1' }, stdio: ['ignore', 'pipe', 'ignore'] });
    let text = '';
    let ready = null;
    const timer = setTimeout(() => child.kill(), 60000);
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (d) => {
      text += d;
      const m = /UNBOUND_TAURI_READY ([\d.]+) ms/.exec(text);
      if (m && ready == null) ready = { wall: Number(process.hrtime.bigint() - t0) / 1e6, sinceMain: Number(m[1]) };
    });
    child.on('exit', () => {
      clearTimeout(timer);
      const ok = /greeting="Hello, FrogLight! \(from Rust\)" event=\{"n":1\}/.test(text);
      resolve(ready ? { ...ready, ok, exit: Number(process.hrtime.bigint() - t0) / 1e6 } : null);
    });
  });
}

(async () => {
  const runs = { froglight: [], wry: [] };
  for (let i = 0; i < RUNS; i++) {
    for (const k of Object.keys(EXES)) {
      if (!EXES[k]) continue;
      runs[k].push(await once(EXES[k]));
      await new Promise((r) => setTimeout(r, 500));
    }
  }
  const median = (xs) => {
    const v = xs.filter((x) => x != null).sort((a, b) => a - b);
    return v.length ? Math.round(v[Math.floor(v.length / 2)] * 10) / 10 : null;
  };
  const out = {};
  for (const [k, v] of Object.entries(runs)) {
    if (!EXES[k]) continue;
    out[k] = {
      readyWallMs: median(v.map((r) => r && r.wall)),
      readySinceMainMs: median(v.map((r) => r && r.sinceMain)),
      exitMs: median(v.map((r) => r && r.exit)),
      allOk: v.every((r) => r && r.ok),
      runs: v,
    };
  }
  process.stdout.write(JSON.stringify(out, null, 2) + '\n');
})();
