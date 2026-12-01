// The corpus bench: for each site, LilyFrameConformance --site (boxes, Edge's screenshots), then the native captures in a
// hidden window at the same scrolls, compared pixel by pixel.
// node benchall.mjs <scratchpad> <conformance-data> [site ...]   (no site: every folder of sites/ with an index.html)
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawnSync } from 'node:child_process';
import { read, compare, writePng } from './pixdiff.mjs';
// Plan H4.5 (2026-12-01): LilyFrameConformance and the C# host's painting went from FrogEngine-Csharp, so this bench has
// nothing to run; the C# host's last captures stay as the reference they were (README.md, "Running it").
console.error('benchall.mjs: LilyFrameConformance and the C# host went with plan H4.5; take Edge\'s references with edgeref.mjs and the captures with flcapture.mjs (README.md).');
process.exit(2);
const [S, R, ...only] = process.argv.slice(2);
const sites =path.join(R, 'sites'), out = path.join(R, 'report', process.env.BENCH_OUT || 'corpus');
const env = { ...process.env, LILYFRAME_RUST_UI_LIBRARY: path.join(S, process.env.BENCH_BIN || 'bin', 'conformance', 'lilyframe_ui.dll') };
const conformance = path.join(S, process.env.BENCH_BIN || 'bin', 'conformance', 'LilyFrameConformance.exe');
const desktop = path.join(S, process.env.BENCH_BIN || 'bin', 'desktop', 'LilyFrameDesktop.exe');
const names = only.length ? only : fs.readdirSync(sites).filter(n => fs.existsSync(path.join(sites, n, 'index.html'))).sort();
fs.mkdirSync(out, { recursive: true });
const runLog = path.join(out, 'run.log');
for (const name of names) {
  const t0 = Date.now(), dir = path.join(out, 'site-' + name);
  fs.rmSync(dir, { recursive: true, force: true });
  const c = spawnSync(conformance, ['--site', path.join(sites, name), '--out', out], { env, encoding: 'utf8', timeout: 240000, maxBuffer: 64 << 20 });
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'bench.log'), (c.stdout || '') + (c.stderr || '') + (c.error ? '\n' + c.error.message : ''));
  // The bench's Edge profiles of this run only (named after the bench's own process id): the screenshot one is left by
  // the bench itself (up to 6768379a at least).
  if (c.pid) for (const p of ['lilyframe-conformance-shot-', 'lilyframe-conformance-']) {
    try { fs.rmSync(path.join(os.tmpdir(), p + c.pid), { recursive: true, force: true, maxRetries: 3, retryDelay: 500 }); } catch { }
  }
  const scrolls = fs.existsSync(path.join(dir, 'scrolls.txt')) ? fs.readFileSync(path.join(dir, 'scrolls.txt'), 'utf8').split(/\r?\n/).filter(Boolean).map(Number) : [0];
  const pixels = [];
  // Two package assemblies vanished from a scratch output folder during an earlier run: put them back if so, and say it.
  for (const [dll, from] of [['StbImageSharp.dll', 'stbimagesharp/2.30.15/lib/netstandard2.0'], ['Python.Runtime.dll', 'pythonnet/3.0.5/lib/netstandard2.0']]) {
    const target = path.join(path.dirname(desktop), dll);
    if (!fs.existsSync(target)) { fs.copyFileSync(path.join(os.homedir(), '.nuget', 'packages', from, dll), target); fs.appendFileSync(runLog, `[restored ${dll} before ${name}]\n`); }
  }
  for (let i = 0; i < scrolls.length; i++) {
    const bmp = path.join(dir, `native-${i}.bmp`);
    const args = ['--site', path.join(sites, name), '--size', '1000x1000', '--color-scheme', 'light', '--hidden', '--capture', bmp];
    if (scrolls[i] > 0) args.push('--scroll', String(scrolls[i]));
    const d = spawnSync(desktop, args, { env, encoding: 'utf8', timeout: 90000, maxBuffer: 64 << 20 });
    if (i === 0) fs.writeFileSync(path.join(dir, 'native.log'), (d.stdout || '') + (d.stderr || '') + (d.error ? '\n' + d.error.message : ''));
    const edge = path.join(dir, `edge-${i}.png`);
    if (!fs.existsSync(bmp) || !fs.existsSync(edge)) { pixels.push({ scroll: scrolls[i], error: !fs.existsSync(bmp) ? 'no native capture' : 'no Edge screenshot' }); continue; }
    try {
      const A = read(edge), B = read(bmp), r = compare(A, B);
      writePng(path.join(dir, `native-${i}.png`), B.w, B.h, B.px);
      if (i === 0) {
        const W = r.w * 3, px = Buffer.alloc(W * r.h * 4);
        for (let y = 0; y < r.h; y++) { A.px.copy(px, y * W * 4, y * A.w * 4, (y * A.w + r.w) * 4); B.px.copy(px, (y * W + r.w) * 4, y * B.w * 4, (y * B.w + r.w) * 4); r.diff.copy(px, (y * W + 2 * r.w) * 4, y * r.w * 4, (y + 1) * r.w * 4); }
        writePng(path.join(dir, 'compare-0.png'), W, r.h, px);
      }
      delete r.diff;
      pixels.push({ scroll: scrolls[i], ...r });
    } catch (e) { pixels.push({ scroll: scrolls[i], error: e.message }); }
    fs.rmSync(bmp, { force: true });
  }
  fs.writeFileSync(path.join(dir, 'pixels.json'), JSON.stringify(pixels, null, 1));
  const ok = pixels.filter(p => p.identical != null);
  const line = `${name}: conformance exit ${c.status}${c.error ? ' (' + c.error.code + ')' : ''}, ${scrolls.length} shots, identical ${ok.length ? (ok.reduce((a, p) => a + p.identical, 0) / ok.length).toFixed(1) : '-'}%, within 8 ${ok.length ? (ok.reduce((a, p) => a + p.within8, 0) / ok.length).toFixed(1) : '-'}%, ${((Date.now() - t0) / 1000).toFixed(0)} s`;
  fs.appendFileSync(runLog, line + '\n');
  console.log(line);
}
