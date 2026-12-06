#!/usr/bin/env node
// Scalpel v4 against v3, pixel by pixel: the same recorded messages of the main process given to v3's page (written
// by hand: scalpel.html, scalpel.css, scalpel.flet) and to v4's (generated from .fletx and scalpel.moss), both built
// for the web and drawn by the same headless Chromium at the same size. v4 is built with its live source
// (source.fletx: the running trees), as the window has it, not the site's.
//
//   FROG_CLI=<frog with MOSS> PLAYWRIGHT=<folder holding playwright-core> node tools/scalpel-v4-compare.cjs <out folder>
//
// For each screen: v3.png, v4.png, diff.png (differing pixels in red over a faded v3) and the share of differing
// pixels, in <out>/compare.json. The screens are the first ones of lilyframe-host's recorded steps (the running trees,
// a tree, two panes: the tree with its table beside the trees in French), then screens the model makes from
// Scalpel's report samples (reports, two reports side by side, a Tracy capture), in the light theme and again in the
// dark one. A dump waits for the page to settle (SCALPEL_SETTLE ms, 600) before its picture;
// SCALPEL_RECORDED_ONLY=1 keeps the recorded screens only.
//
// Chromium: as tools/scalpel-site-check.cjs (PLAYWRIGHT_CHROMIUM, LD_LIBRARY_PATH for its libraries). This compares
// two pages in one renderer: whether FrogLight draws them as Chromium does is another question.
'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const { execFileSync } = require('node:child_process');

const TOOLS = __dirname;
const STEPS = path.join(TOOLS, '..', '..', 'lilyframe-host', 'tests', 'froglet_dom');
/** How long a dump waits for the page to settle before its picture (SCALPEL_SETTLE, in ms). */
const SETTLE = Number(process.env.SCALPEL_SETTLE || 600);
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.json': 'application/json', '.svg': 'image/svg+xml' };

function chromium() {
  if (process.env.PLAYWRIGHT_CHROMIUM) return process.env.PLAYWRIGHT_CHROMIUM;
  const root = path.join(os.homedir(), '.cache', 'ms-playwright');
  const found = fs.readdirSync(root).filter((d) => d.startsWith('chromium_headless_shell-')).sort().pop();
  const inner = fs.readdirSync(path.join(root, found)).find((d) => fs.existsSync(path.join(root, found, d, 'chrome-headless-shell')));
  return path.join(root, found, inner, 'chrome-headless-shell');
}

function frog(args) {
  execFileSync(process.env.FROG_CLI || 'frog', args, { stdio: ['ignore', 'ignore', 'inherit'] });
}

/** v3 and v4 built for the web under `web`: web/v3/scalpel.html, web/v4/scalpel.html. */
function build(web) {
  fs.rmSync(web, { recursive: true, force: true });
  const window = path.join(TOOLS, 'scalpel-window');
  const v3site = path.join(web, 'src3');
  fs.mkdirSync(path.join(v3site, 'v3'), { recursive: true });
  fs.cpSync(path.join(window, 'v3'), path.join(v3site, 'v3'), { recursive: true });
  for (const part of ['icons', 'manifest.json']) {
    if (fs.existsSync(path.join(window, part))) fs.cpSync(path.join(window, part), path.join(web, part), { recursive: true });
  }
  frog(['build', '--target', 'web', path.join(v3site, 'v3'), '-o', path.join(web, 'v3')]);
  const v4site = path.join(web, 'src4');
  fs.mkdirSync(v4site, { recursive: true });
  for (const name of fs.readdirSync(path.join(window, 'v4'))) {
    if (/\.(fletx|flet|moss)$/.test(name) && !/\.web\.fletx$/.test(name)) fs.copyFileSync(path.join(window, 'v4', name), path.join(v4site, name));
  }
  frog(['build', '--target', 'web', v4site, '-o', path.join(web, 'v4')]);
}

function serve(folder) {
  const root = path.resolve(folder);
  const server = http.createServer((request, response) => {
    const file = path.resolve(root, `.${decodeURIComponent(new URL(request.url, 'http://x').pathname)}`);
    if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' }).end(fs.readFileSync(file));
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

/** Plays steps on a page up to its `screens`-th dump, taking a picture at each dump. */
async function play(page, steps, screens, shoot) {
  let taken = 0;
  for (const step of steps) {
    if (taken >= screens) break;
    if (step.message) {
      await page.evaluate(([c, p]) => globalThis.froglet.message(c, p), step.message);
    } else if (step.event === 'keydown') {
      await page.evaluate((init) => document.body.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, ...init })), step.init || {});
    } else if (step.event === 'click') {
      await page.evaluate((target) => {
        const element = document.querySelector(target);
        if (element) element.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
      }, step.target);
    } else if (step.dump) {
      // (Settled: the panes' moves, a new pane's pop and the glow's fade take up to 350 ms.)
      await page.waitForTimeout(SETTLE);
      await shoot(taken);
      taken += 1;
    }
    if (step.message || step.event) await page.waitForTimeout(5);
  }
}

/** The share of differing pixels between two pictures, and a picture of the difference (in the page's canvas). */
async function diff(browser, a, b, out) {
  const page = await browser.newPage();
  const result = await page.evaluate(async ([one, two]) => {
    const load = (data) => new Promise((resolve) => { const image = new Image(); image.onload = () => resolve(image); image.src = data; });
    const [x, y] = await Promise.all([load(one), load(two)]);
    const width = Math.max(x.width, y.width);
    const height = Math.max(x.height, y.height);
    const pixels = (image) => {
      const canvas = new OffscreenCanvas(width, height);
      const context = canvas.getContext('2d');
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height).data;
    };
    const p = pixels(x);
    const q = pixels(y);
    const canvas = new OffscreenCanvas(width, height);
    const context = canvas.getContext('2d');
    const shown = context.createImageData(width, height);
    let differing = 0;
    for (let i = 0; i < p.length; i += 4) {
      const changed = Math.abs(p[i] - q[i]) + Math.abs(p[i + 1] - q[i + 1]) + Math.abs(p[i + 2] - q[i + 2]) > 24;
      if (changed) differing += 1;
      const grey = (p[i] + p[i + 1] + p[i + 2]) / 3;
      shown.data[i] = changed ? 230 : 255 - (255 - grey) / 4;
      shown.data[i + 1] = changed ? 30 : 255 - (255 - grey) / 4;
      shown.data[i + 2] = changed ? 30 : 255 - (255 - grey) / 4;
      shown.data[i + 3] = 255;
    }
    context.putImageData(shown, 0, 0);
    const blob = await canvas.convertToBlob({ type: 'image/png' });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let binary = '';
    for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return { share: differing / (width * height), picture: btoa(binary) };
  }, [`data:image/png;base64,${fs.readFileSync(a).toString('base64')}`, `data:image/png;base64,${fs.readFileSync(b).toString('base64')}`]);
  fs.writeFileSync(out, Buffer.from(result.picture, 'base64'));
  await page.close();
  return result.share;
}

/**
 * More screens, made by the model itself (tools/scalpel-ui.cjs) as tools/scalpel-report/shots.cjs makes them: for
 * each, the messages the main process sends for its panes' states (the words, the theme, the tiling, each view).
 * Each is drawn on a page of its own.
 */
async function modelScreens() {
  const ui = require('./scalpel-ui.cjs');
  const tiles = require('./scalpel-tiles.cjs');
  const i18n = require('./scalpel-i18n.cjs');
  const reports = require('./scalpel-report.cjs');
  const samples = path.join(TOOLS, 'scalpel-report', 'samples');
  const NOW = Date.UTC(2026, 11, 3, 15, 0, 0);
  const initial = (lang = 'en') => ui.initial({ now: NOW, lang, panes: true, trees: [] });
  const report = async (names, { lang = 'en', compareWith = null } = {}) => {
    const paths = names.map((name) => path.join(samples, name));
    const loaded = compareWith ? await reports.compare(compareWith.map((name) => path.join(samples, name)), paths) : await reports.load(paths);
    return ui.update(initial(lang), { type: 'report', loaded, compared: Boolean(compareWith) });
  };
  const perform = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  const messages = (states) => (theme) => {
    const out = [['theme', JSON.stringify({ theme, system: theme })]];
    const lang = states[0].lang;
    out.push(['lang', JSON.stringify({ lang, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(lang) })]);
    let layout = tiles.leaf(1);
    for (let id = 2; id <= states.length; id++) layout = tiles.split(layout, id - 1, id, 'row');
    out.push(['tiles', JSON.stringify({ tree: layout, shape: tiles.shape(layout), focused: 1, panes: tiles.ids(layout), places: {} })]);
    states.forEach((state, i) => out.push(['view', `{"pane":${i + 1},"seq":${i + 1},"view":${JSON.stringify(ui.view(state))}}`]));
    return out;
  };
  // (The recorded views again, in narrower windows: the bar laid out tighter, a pane's narrow, compact and tiny forms.)
  const recorded = JSON.parse(fs.readFileSync(path.join(STEPS, 'scalpel-v3', 'steps.json'), 'utf8')).filter((step) => step.message);
  const first = (channel, screen) => recorded.find((step) => step.message[0] === channel && (!screen || JSON.parse(step.message[1]).view.screen === screen)).message;
  const narrow = (screen) => (theme) => [['theme', JSON.stringify({ theme, system: theme })], first('lang'), first('tiles'), first('view', screen)];
  // (A live tree, as the model's tests make one (test/scalpel-frames.test.cjs): a FrogLight window's footprint and
  // frames, sampled three times, marked after the second: its history, its marks, its frames.)
  const scalpel = require('./scalpel.cjs');
  const MB = 1048576;
  const fixture = (name) => fs.readFileSync(path.join(TOOLS, '..', 'test', 'fixtures', name), 'utf8');
  const WINDOW = JSON.parse(fixture('froglight-window.json'));
  const AT = WINDOW.at + 1500;
  const sampleOf = (grow) => {
    const [window] = scalpel.parseFootprint(fixture('footprint-window.txt'));
    const main = { name: 'node', pid: 100, footprint: (40 + grow) * MB, categories: [{ category: 'App-Specific Tag 16', dirty: (30 + grow) * MB, clean: 0, reclaimable: 0, regions: 4 }, { category: 'Malloc Small', dirty: 10 * MB, clean: 0, reclaimable: 0, regions: 2 }] };
    const isolates = [{ pid: 100, thread: 0, what: 'main', heap: { physical: 20 * MB, used: 15 * MB }, spaces: [{ name: 'old_space', size: 16 * MB, used: 12 * MB, physical: 16 * MB }, { name: 'new_space', size: 4 * MB, used: 3 * MB, physical: 4 * MB }] }];
    return scalpel.dissect([{ pid: 100, role: 'main', label: 'node' }, { pid: 36884, role: 'window', label: 'froglight' }], new Map([[100, main], [36884, window]]), isolates, [WINDOW]);
  };
  const run = (state, ...inputs) => inputs.reduce((s, input) => ({ ...ui.update(s, input), effects: [] }), state);
  const trees = [{ pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/vscode', processes: 2, rss: 300 * MB }];
  const live = run(ui.initial({ trees, now: AT, panes: true }), 'enter', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(0), at: AT });
  const marked = run(live, { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(5), at: AT + 5000 }, 'm', { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(12), at: AT + 10000 });
  const example = ui.update(initial(), { type: 'report', loaded: await reports.example(), example: true });
  const tracy = ui.update(initial(), await perform({ kind: 'load-report', example: true, tracy: true }));
  return [
    { name: 'report-crash', messages: messages([await report(['EcoleDemo-20261203-145408'])]) },
    { name: 'report-slow-fr', messages: messages([await report(['ScalpelSample-20261203-145403'], { lang: 'fr' })]) },
    { name: 'report-example', messages: messages([example]) },
    { name: 'report-compared', messages: messages([await report(['EcoleDemo-20261203-145408'], { compareWith: ['ScalpelSample-20261203-145403'] })]) },
    { name: 'report-logs', messages: messages([await report(['logs-pino.ndjson'])]) },
    { name: 'reports-side-by-side', messages: messages([await report(['ScalpelSample-20261203-145403']), await report(['EcoleDemo-20261203-145408'])]) },
    { name: 'trees-slim', width: 560, height: 820, messages: narrow('trees') },
    { name: 'trees-thin', width: 380, height: 820, messages: narrow('trees') },
    { name: 'tree-slim', width: 560, height: 820, messages: narrow('tree') },
    { name: 'tree-thin', width: 380, height: 820, messages: narrow('tree') },
    { name: 'report-phone', width: 390, height: 844, messages: messages([await report(['EcoleDemo-20261203-145408'])]) },
    { name: 'tree-frames', messages: messages([live]) },
    { name: 'tree-marked', messages: messages([marked]) },
    { name: 'tree-marked-cpu', messages: messages([run(marked, 'v')]) },
    { name: 'tree-marked-group', messages: messages([run(marked, 'g')]) },
    { name: 'tree-marked-tables', messages: messages([run(marked, 't')]) },
    { name: 'trees-to-compare', messages: messages([run(marked, 'c')]) },
    { name: 'heaps', messages: messages([run(marked, 'h')]) },
    { name: 'frames', messages: messages([run(marked, 'f')]) },
    { name: 'trees-marked-side-by-side', messages: messages([marked, run(marked, 'v')]) },
    { name: 'tracy-example', messages: messages([tracy]) },
    { name: 'tracy-zones', messages: messages([ui.update(tracy, '3')]) },
  ];
}

async function main(out) {
  const { chromium: launcher } = require(path.join(process.env.PLAYWRIGHT || '', 'playwright-core'));
  fs.mkdirSync(out, { recursive: true });
  const web = path.join(out, 'web');
  build(web);
  const server = await serve(web);
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await launcher.launch({ executablePath: chromium() });
  const screens = 3;
  const names = ['trees', 'tree', 'tree-cpu-fr'];
  const more = process.env.SCALPEL_RECORDED_ONLY ? [] : await modelScreens();
  const results = [];
  try {
    for (const theme of ['light', 'dark']) {
      for (const version of ['v3', 'v4']) {
        const steps = JSON.parse(fs.readFileSync(path.join(STEPS, `scalpel-${version}`, 'steps.json'), 'utf8'))
          .map((step) => step.message && step.message[0] === 'theme' ? { message: ['theme', JSON.stringify({ theme, system: theme })] } : step);
        const page = await browser.newPage({ viewport: { width: 1180, height: 820 } });
        const problems = [];
        page.on('pageerror', (error) => problems.push(String(error)));
        await page.goto(`${base}/${version}/scalpel.html`);
        await page.waitForFunction(() => globalThis.froglet && typeof globalThis.froglet.message === 'function');
        await page.evaluate(() => { globalThis.froglet.channel = () => {}; });
        await play(page, steps, screens, (index) => page.screenshot({ path: path.join(out, `${names[index]}-${theme}-${version}.png`) }));
        if (problems.length) process.stderr.write(`${version} ${theme}: ${problems.join('; ')}\n`);
        await page.close();
      }
      for (const screen of more) {
        for (const version of ['v3', 'v4']) {
          const page = await browser.newPage({ viewport: { width: screen.width || 1180, height: screen.height || 820 } });
          const problems = [];
          page.on('pageerror', (error) => problems.push(String(error)));
          await page.goto(`${base}/${version}/scalpel.html`);
          await page.waitForFunction(() => globalThis.froglet && typeof globalThis.froglet.message === 'function');
          await page.evaluate(() => { globalThis.froglet.channel = () => {}; });
          for (const message of screen.messages(theme)) await page.evaluate(([c, p]) => globalThis.froglet.message(c, p), message);
          await page.waitForTimeout(SETTLE);
          await page.screenshot({ path: path.join(out, `${screen.name}-${theme}-${version}.png`) });
          if (problems.length) process.stderr.write(`${screen.name} ${version} ${theme}: ${problems.join('; ')}\n`);
          await page.close();
        }
      }
      for (const name of [...names, ...more.map((screen) => screen.name)]) {
        const file = (version) => path.join(out, `${name}-${theme}-${version}.png`);
        const share = await diff(browser, file('v3'), file('v4'), path.join(out, `${name}-${theme}-diff.png`));
        results.push({ screen: name, theme, differing: Number((share * 100).toFixed(2)) });
        process.stdout.write(`${name} (${theme}): ${(share * 100).toFixed(2)} % of the pixels differ\n`);
      }
    }
  } finally {
    await browser.close();
    server.close();
  }
  fs.writeFileSync(path.join(out, 'compare.json'), `${JSON.stringify(results, null, 2)}\n`);
}

module.exports = { modelScreens };

if (require.main === module) {
  if (process.argv.length !== 3) {
    process.stderr.write('usage: node tools/scalpel-v4-compare.cjs <out folder>\n');
    process.exit(1);
  }
  main(path.resolve(process.argv[2])).catch((error) => {
    process.stderr.write(`scalpel-v4-compare: ${error.stack || error}\n`);
    process.exit(1);
  });
}
