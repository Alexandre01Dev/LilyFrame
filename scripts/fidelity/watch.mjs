// Fidelity under hot reload: one site, FrogLight and Edge side by side, compared again at every save. FrogLight runs
// `--site <folder> --watch --watch-capture` (a style sheet restyles in about 40 ms, the HTML reopens, all in the same
// process); Edge, started once headless, reloads the page and is shot until two pictures in a row agree; both pictures go
// to diffreport.mjs. A line a change: the files, each side's time, the share of pixels within 8, what moved since the
// save before, the largest regions with their hint; mask.png and region-<n>.png are written again each time.
//
//   node watch.mjs <site folder> --froglight <froglight.exe> [--engine Engine.dll] [--out folder] [--size 1000x1000]
//                  [--shown] [--once] [--hot <froglight_core.dll> | --build <native/froglight-core/Cargo.toml>]
//
// --shown: FrogLight's window on screen (hidden by default); --once: the first comparison only, then stop (a check).
// --hot: FrogLight runs from that DLL (froglight --hot, docs/froglight.md "Engine hot reload") and takes each new build of
// it in the same window: a fix to the compiler, the layout or the paint compared again without starting anything again
// (its line's "kind" is "engine"). --build: the same, the DLL built here (cargo build --profile hot) at start and again
// at each save of a .rs file under the manifest's native/ folder; {"event":"built","ok":true,"ms":…} each time, with the
// compiler's first errors when it fails (the page stays as the last good build drew it).
// The page is seen as the bench sees it: scripts off, the light colour scheme, a 1000×1000 frame. Lines on stdout start
// with FIDELITY and carry JSON, for an agent: {"event":"compared","files":[...],"within8":97.31,"was":95.12,"froglightMs":41,
// "edgeMs":420,"regions":[{"box":[x0,y0,x1,y1],"pixels":n,"hint":"..."}],"mask":"<out>/mask.png"}.
import fs from 'node:fs';
import path from 'node:path';
import { spawn, execFileSync } from 'node:child_process';
import { systemCommand } from './system-command.mjs';
import { Cdp, EDGE, serve, sleep } from './edge.mjs';

const argv = process.argv.slice(2);
const flag = (name, fallback) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : fallback; };
const site = argv[0] && !argv[0].startsWith('--') ? path.resolve(argv[0]) : null;
const froglight = flag('--froglight', process.env.FL_EXE);
if (!site || !froglight || !fs.existsSync(path.join(site, 'index.html'))) {
  console.error('node watch.mjs <site folder with index.html> --froglight <froglight.exe> [--engine Engine.dll] [--out folder] [--size 1000x1000] [--shown] [--once]');
  process.exit(2);
}
const [W, H] = flag('--size', '1000x1000').split('x').map(Number);
const out = path.resolve(flag('--out', path.join(site, '..', `.fidelity-watch-${path.basename(site)}`)));
fs.mkdirSync(out, { recursive: true });
const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
// --build: the DLL built once now (its path read from cargo's messages), then again at each save of the engine's sources.
const buildManifest = flag('--build') ? path.resolve(flag('--build')) : null;
function cargoBuild() {
  return new Promise((resolve) => {
    const t = Date.now();
    let text = '', errors = [];
    const p = spawn('cargo', ['build', '--profile', 'hot', '--manifest-path', buildManifest, '--message-format', 'json-render-diagnostics'], { windowsHide: true });
    p.stdout.on('data', (b) => (text += b));
    p.stderr.on('data', (b) => { for (const l of String(b).split(/\r?\n/)) if (/^error/.test(l) && errors.length < 6) errors.push(l); });
    p.on('close', (code) => {
      let dll = null;
      for (const l of text.split(/\r?\n/)) {
        try { const m = JSON.parse(l); if (m.reason === 'compiler-artifact' && m.target?.name === 'froglight_core') dll = m.filenames.find((f) => /\.(dll|so|dylib)$/.test(f)) ?? dll; } catch { }
      }
      resolve({ ok: code === 0 && !!dll, dll, ms: Date.now() - t, errors });
    });
  });
}
let hotDll = flag('--hot') ? path.resolve(flag('--hot')) : null;
if (buildManifest) {
  const b = await cargoBuild();
  console.log('FIDELITY ' + JSON.stringify({ event: 'built', ok: b.ok, ms: b.ms, dll: b.dll, errors: b.errors }));
  if (!b.ok) process.exit(1);
  hotDll = b.dll;
}
const hot = hotDll ? ['--hot', hotDll] : [];
const env = { ...process.env };
if (flag('--engine')) env.FROG_ENGINE = path.resolve(flag('--engine'));
if (!argv.includes('--shown')) env.FROG_WINDOW_HIDDEN_ON_CREATE = '1';
const flShot = path.join(out, 'froglight.bmp'), edgeShot = path.join(out, 'edge.png');
const say = (o) => console.log('FIDELITY ' + JSON.stringify(o));

// Edge, once: its window grown until the page's frame is W×H inside, the light scheme forced.
const profile = path.join(out, 'edge-profile');
fs.rmSync(profile, { recursive: true, force: true });
const edge = spawn(EDGE, ['--headless=new', '--no-first-run', '--disable-extensions', '--user-data-dir=' + profile, '--force-device-scale-factor=1', `--window-size=${W},${H}`, '--remote-debugging-port=0', 'about:blank'], { stdio: 'ignore' });
let port = null;
for (let i = 0; i < 100 && !port; i++) { await sleep(200); try { port = fs.readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split(/\r?\n/); } catch { } }
if (!port) { console.error('Edge did not start'); process.exit(1); }
const cdp = new Cdp(`ws://127.0.0.1:${port[0]}${port[1]}`); await cdp.open;
const server = await serve(site);
const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
const s = (m, p) => cdp.send(m, p, sessionId);
await s('Page.enable');
// A save must reach Edge: nothing of the site from its cache.
await s('Network.enable');
await s('Network.setCacheDisabled', { cacheDisabled: true });
const { windowId } = await cdp.send('Browser.getWindowForTarget', { targetId });
for (let k = 0; k < 3; k++) {
  const [iw, ih] = (await s('Runtime.evaluate', { expression: '[innerWidth, innerHeight]', returnByValue: true })).result.value;
  if (iw === W && ih === H) break;
  const { bounds } = await cdp.send('Browser.getWindowBounds', { windowId });
  await cdp.send('Browser.setWindowBounds', { windowId, bounds: { width: bounds.width + W - iw, height: bounds.height + H - ih } });
  await sleep(100);
}
await s('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
try { await s('Emulation.setAutoDarkModeOverride', { enabled: false }); } catch { }

async function shootEdge() {
  const t = Date.now();
  const loaded = cdp.once('Page.loadEventFired', sessionId);
  await s('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/__frame.html` });
  await loaded;
  await s('Runtime.evaluate', { expression: `globalThis.document.getElementById('f').contentWindow.document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))`, awaitPromise: true });
  const take = async () => (await s('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: W, height: H, scale: 1 } })).data;
  let shot = await take();
  for (let tries = 0; tries < 8; tries++) {
    await sleep(80);
    const next = await take();
    if (next === shot) break;
    shot = next;
  }
  fs.writeFileSync(edgeShot, Buffer.from(shot, 'base64'));
  return Date.now() - t;
}
function report() {
  return new Promise((resolve) => {
    let text = '';
    const p = spawn(process.execPath, [path.join(here, 'diffreport.mjs'), edgeShot, flShot, out, '--top', '4'], { windowsHide: true });
    p.stdout.on('data', (b) => (text += b));
    p.on('close', () => { try { resolve(JSON.parse(text)); } catch { resolve(null); } });
  });
}
let was = null;
async function compare(files, froglightMs, kind) {
  // (A new build of FrogLight changed nothing of the site: Edge's last picture still holds.)
  const edgeMs = kind === 'engine' && fs.existsSync(edgeShot) ? 0 : await shootEdge();
  const r = await report();
  if (!r) { say({ event: 'failed', files, error: 'the pictures could not be compared' }); return; }
  say({ event: 'compared', ...(kind ? { kind } : {}), files, within8: r.within8, was, froglightMs, edgeMs, regions: (r.regions || []).map((g) => ({ box: g.box, pixels: g.pixels, hint: g.hint })), mask: r.mask });
  was = r.within8;
}
const common = ['--site', site, '--size', `${W}x${H}`, '--color-scheme', 'light', '--scripts', 'off'];

// The first comparison: FrogLight's picture taken by a capture (a watch captures only after a change).
let t = Date.now();
await new Promise((resolve) => spawn(froglight, [...hot, ...common, '--capture', flShot], { env, windowsHide: true, stdio: 'ignore' }).on('close', resolve));
await compare([], Date.now() - t);

let fl = null;
async function stop(code) {
  fl?.kill();
  try { await cdp.send('Browser.close'); } catch { }
  server.close();
  await sleep(800);
  try { execFileSync(systemCommand('powershell'), ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*${path.basename(out)}*edge-profile*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`]); } catch { }
  if (edge.exitCode === null) edge.kill();
  process.exit(code);
}
if (argv.includes('--once')) await stop(0);
process.on('SIGINT', () => stop(0));

// Then every save: FrogLight brings it up in the same window and captures it; Edge is shot again.
fl = spawn(froglight, [...hot, ...common, '--watch', '--watch-capture', flShot], { env, windowsHide: true });
let rest = '', queue = Promise.resolve();
fl.stdout.on('data', (b) => {
  rest += b;
  const lines = rest.split(/\r?\n/);
  rest = lines.pop();
  for (const l of lines) {
    if (l.startsWith('HOTCORE ')) {
      try { const c = JSON.parse(l.slice(8)); if (c.event === 'failed') say({ event: 'failed', kind: 'engine', error: c.error }); } catch { }
      continue;
    }
    if (!l.startsWith('HOTRELOAD ')) continue;
    let e;
    try { e = JSON.parse(l.slice(10)); } catch { continue; }
    if (e.event !== 'reloaded' || !e.captured) { say({ event: 'failed', files: e.files, error: e.error ?? 'FrogLight did not capture' }); continue; }
    queue = queue.then(() => compare(e.files, Math.round(e.ms), e.kind));
  }
});
fl.on('close', (code) => { say({ event: 'exit', code }); stop(code ?? 0); });
say({ event: 'watching', site, out, ...(hotDll ? { hot: hotDll } : {}) });

// --build: the engine's sources watched (every .rs under the manifest's native/ folder, polled as FrogLight polls the
// site); a save built again, one build at a time, and the window takes the new DLL by itself.
if (buildManifest) {
  const native = path.resolve(path.dirname(buildManifest), '..');
  const sources = () => {
    const out = new Map();
    const walk = (d) => {
      for (const e of fs.readdirSync(d, { withFileTypes: true })) {
        if (e.isDirectory()) { if (!['target', 'vendor', 'node_modules', '.git'].includes(e.name) && !e.name.startsWith('.')) walk(path.join(d, e.name)); }
        else if (e.name.endsWith('.rs')) { try { out.set(path.join(d, e.name), fs.statSync(path.join(d, e.name)).mtimeMs); } catch { } }
      }
    };
    walk(native);
    return out;
  };
  let seen = sources(), building = false;
  setInterval(async () => {
    if (building) return;
    const now = sources();
    const changed = [...now].filter(([f, t]) => seen.get(f) !== t).map(([f]) => path.relative(native, f).replace(/\\/g, '/'));
    seen = now;
    if (!changed.length) return;
    building = true;
    say({ event: 'building', files: changed });
    const b = await cargoBuild();
    say({ event: 'built', ok: b.ok, ms: b.ms, files: changed, errors: b.errors });
    seen = sources();
    building = false;
  }, 300);
}
