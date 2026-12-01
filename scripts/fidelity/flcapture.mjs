// FrogLight's captures for docs/fidelity.md: each page opened from its site (froglight --site, compiled in the process)
// and shown by froglight.exe at each scroll of the bench, hidden. (Until plan H4.5 the page was first compiled into a
// bundle by the C# host, LilyFrameDesktop --bundle, which went with it.)
// node flcapture.mjs <scratchpad> <conformance-data> <run> [page ...]
// Environment: FL_EXE (froglight.exe), FL_BIN (LilyFrameDesktop folder, also the Engine.dll used), FL_TAG (file prefix,
// default "fl"), FL_TEXT (FROG_TEXT_RENDERING for this pass, e.g. grayscale), FL_HOST=lhv to capture with LilyFrameDesktop
// (LilyHostView: the same Rust host in a FrogEngine window) instead.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { read, writePng } from './pixdiff.mjs';
const [S, R, RUN, ...only] = process.argv.slice(2);
const OUT = path.join(R, 'report', RUN), BIN = process.env.FL_BIN, EXE = process.env.FL_EXE, TAG = process.env.FL_TAG || 'fl';
const host = process.env.FL_HOST || 'fl';
if (host !== 'fl' && host !== 'lhv') { console.error('FL_HOST: fl or lhv (the C# host, cs, went with plan H4.5)'); process.exit(2); }
const env = { ...process.env, FROG_ENGINE: path.join(BIN, 'Engine.dll') };
if (process.env.FL_TEXT) env.FROG_TEXT_RENDERING = process.env.FL_TEXT;
const pages = only.length ? only : fs.readdirSync(OUT).filter(d => d.startsWith('site-')).map(d => d.slice(5)).sort();
const log = path.join(OUT, `${TAG}.log`);
for (const name of pages) {
  const dir = path.join(OUT, 'site-' + name), site = path.join(R, 'sites', name), t0 = Date.now();
  if (!fs.existsSync(path.join(site, 'index.html'))) continue;
  const scrolls = fs.existsSync(path.join(dir, 'scrolls.txt')) ? fs.readFileSync(path.join(dir, 'scrolls.txt'), 'utf8').split(/\r?\n/).filter(Boolean).map(Number) : [0];
  const note = '';
  const shots = [];
  for (let i = 0; i < scrolls.length && !note; i++) {
    const bmp = path.join(dir, `${TAG}-${i}.bmp`);
    const args = host === 'fl' ? ['--site', site, '--scripts', 'off', '--size', '1000x1000', '--color-scheme', 'light', '--capture', bmp] : ['--site', site, '--size', '1000x1000', '--color-scheme', 'light', '--hidden', '--capture', bmp];
    if (scrolls[i] > 0) args.push('--scroll', String(scrolls[i]));
    const r = spawnSync(host === 'fl' ? EXE : path.join(BIN, 'LilyFrameDesktop.exe'), args, { env, encoding: 'utf8', timeout: 120000, maxBuffer: 64 << 20 });
    if (!fs.existsSync(bmp)) { shots.push({ scroll: scrolls[i], error: 'no capture: ' + ((r.stderr || '') + (r.stdout || '') + (r.error ? r.error.message : '')).trim().split(/\r?\n/).filter(l => /error|exception|panic|fail/i.test(l)).slice(0, 2).join(' / ').slice(0, 200) }); continue; }
    try { const B = read(bmp); writePng(path.join(dir, `${TAG}-${i}.png`), B.w, B.h, B.px); shots.push({ scroll: scrolls[i], ok: true }); } catch (e) { shots.push({ scroll: scrolls[i], error: e.message }); }
    fs.rmSync(bmp, { force: true });
  }
  fs.writeFileSync(path.join(dir, `${TAG}.json`), JSON.stringify({ host, text: process.env.FL_TEXT || 'edge (default)', note, shots }));
  fs.appendFileSync(log, `${name}: ${note || shots.filter(s => s.ok).length + '/' + scrolls.length + ' shots'}, ${((Date.now() - t0) / 1000).toFixed(0)} s\n`);
}
console.log('done', pages.length);
