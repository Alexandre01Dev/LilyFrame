'use strict';
// Off-screen pictures of Scalpel v3's report pane, for a machine with no window: the v3 page built for the web
// (`frog build --target web`), opened in a headless Chromium, and sent what Scalpel's main process sends it (the
// model's views of real files, tools/scalpel-ui.cjs and tools/scalpel-report.cjs). The page's logic and its style
// sheet are the real ones; the layout and the paint are Chromium's, not FrogLight's, which a real window must show.
//
//   FROG_CLI=<frog> PLAYWRIGHT=<a folder holding playwright-core> node tools/scalpel-report/shots.cjs <out folder>
//
// Chromium is the one Playwright installed (PLAYWRIGHT_CHROMIUM, else the newest under ~/.cache/ms-playwright).
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const { execFileSync } = require('node:child_process');
const ui = require('../scalpel-ui.cjs');
const tiles = require('../scalpel-tiles.cjs');
const i18n = require('../scalpel-i18n.cjs');
const reports = require('../scalpel-report.cjs');

const SAMPLES = path.join(__dirname, 'samples');
const sample = (name) => path.join(SAMPLES, name);

function chromium() {
  if (process.env.PLAYWRIGHT_CHROMIUM) return process.env.PLAYWRIGHT_CHROMIUM;
  const root = path.join(os.homedir(), '.cache', 'ms-playwright');
  const found = fs.readdirSync(root).filter((d) => d.startsWith('chromium_headless_shell-')).sort().pop();
  const inner = fs.readdirSync(path.join(root, found)).find((d) => fs.existsSync(path.join(root, found, d, 'chrome-headless-shell')));
  return path.join(root, found, inner, 'chrome-headless-shell');
}

/** The v3 page built for the web, in a folder of its own. */
function buildPage(out) {
  const site = path.join(out, 'site');
  fs.rmSync(site, { recursive: true, force: true });
  fs.mkdirSync(path.join(site, 'scalpel-window'), { recursive: true });
  for (const part of ['v3', 'icons', 'manifest.json']) fs.cpSync(path.join(__dirname, '..', 'scalpel-window', part), path.join(site, 'scalpel-window', part), { recursive: true });
  // (The page names ../icons and ../manifest.json: they are served beside its folder.)
  const web = path.join(out, 'web', 'v3');
  fs.rmSync(path.join(out, 'web'), { recursive: true, force: true });
  fs.mkdirSync(path.join(out, 'web'), { recursive: true });
  for (const part of ['icons', 'manifest.json']) fs.cpSync(path.join(__dirname, '..', 'scalpel-window', part), path.join(out, 'web', part), { recursive: true });
  execFileSync(process.env.FROG_CLI || 'frog', ['build', '--target', 'web', path.join(site, 'scalpel-window', 'v3'), '-o', web, '--plain'], { stdio: 'ignore' });
  return path.join(out, 'web');
}

/** A folder served on this machine alone (a module script is not loaded from a file: address). */
function serve(folder) {
  const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.json': 'application/json' };
  const server = http.createServer((request, response) => {
    const file = path.join(folder, path.normalize(decodeURIComponent(request.url.split('?')[0])).replace(/^([/\\]|\.\.)+/, ''));
    if (!file.startsWith(folder) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' }).end(fs.readFileSync(file));
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

/** The messages the main process sends for these panes' states: the words, the theme, the tiling, each view. */
function messagesOf(states, theme) {
  const out = [['theme', JSON.stringify({ theme, system: theme })]];
  const lang = states[0].lang;
  out.push(['lang', JSON.stringify({ lang, langs: i18n.LANGS, names: i18n.NAMES, dict: i18n.dictionary(lang) })]);
  let layout = tiles.leaf(1);
  for (let id = 2; id <= states.length; id++) layout = tiles.split(layout, id - 1, id, 'row');
  out.push(['tiles', JSON.stringify({ tree: layout, shape: tiles.shape(layout), focused: 1, panes: tiles.ids(layout), places: {} })]);
  states.forEach((state, i) => out.push(['view', `{"pane":${i + 1},"seq":${i + 1},"view":${JSON.stringify(ui.view(state))}}`]));
  return out;
}

async function stateOf(paths, { compareWith = null, ref = null, lang = 'en' } = {}) {
  let s = ui.initial({ now: Date.UTC(2026, 11, 3, 15, 0, 0), lang, panes: true, trees: [] });
  const loaded = compareWith ? await reports.compare(compareWith, paths) : await reports.load(paths);
  s = ui.update(s, { type: 'report', loaded, compared: Boolean(compareWith) });
  if (ref) s = ui.update(s, { type: 'report-ref', ...ref });
  return s;
}

async function main() {
  const out = path.resolve(process.argv[2] || 'shots');
  fs.mkdirSync(out, { recursive: true });
  const work = path.join(os.tmpdir(), `scalpel-report-shots-${process.pid}`);
  const server = await serve(buildPage(work));
  const page = `http://127.0.0.1:${server.address().port}/v3/scalpel.html`;
  const { chromium: launcher } = require(path.join(process.env.PLAYWRIGHT || '', 'playwright-core'));
  const browser = await launcher.launch({ executablePath: chromium() });
  const shot = async (name, states, { theme = 'light', width = 1180, height = 820, scroll = 0, click = null } = {}) => {
    const tab = await browser.newPage({ viewport: { width, height } });
    const problems = [];
    tab.on('pageerror', (error) => problems.push(String(error)));
    tab.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
    await tab.goto(page);
    await tab.waitForFunction(() => globalThis.froglet && typeof globalThis.froglet.message === 'function');
    await tab.evaluate(() => {
      globalThis.sent = [];
      globalThis.froglet.channel = (channel, payload) => globalThis.sent.push([channel, payload]);
    });
    for (const [channel, payload] of messagesOf(states, theme)) await tab.evaluate(([c, p]) => globalThis.froglet.message(c, p), [channel, payload]);
    if (click) await tab.click(click);
    if (scroll) await tab.evaluate((y) => (document.querySelector('main').scrollTop = y), scroll);
    await tab.screenshot({ path: path.join(out, `${name}.png`) });
    const sent = await tab.evaluate(() => globalThis.sent);
    const drawn = await tab.evaluate(() => ({ sections: [...document.querySelectorAll('.rsection')].map((x) => x.getAttribute('data-section')), rows: document.querySelectorAll('.rrow').length, refs: document.querySelectorAll('.rref').length, message: (document.querySelector('.message') || {}).textContent || null, blocks: document.querySelectorAll('.tl-block').length, tabs: document.querySelectorAll('.tracy-tab').length }));
    await tab.close();
    process.stdout.write(`${name}.png: ${JSON.stringify(drawn)}${sent.length ? ` sent ${JSON.stringify(sent)}` : ''}${problems.length ? ` PROBLEMS ${JSON.stringify(problems)}` : ''}\n`);
    return { drawn, sent, problems };
  };
  const slow = sample('ScalpelSample-20261203-145403');
  const crash = sample('EcoleDemo-20261203-145408');
  // Nothing opened yet: the example, said to be one.
  const example = ui.update(ui.initial({ now: Date.UTC(2026, 11, 3, 15, 0, 0), panes: true, trees: [] }), { type: 'report', loaded: await reports.example(), example: true });
  await shot('example-report', [example]);
  // The Tracy menu: its example, zoomed, a block pressed, its other views.
  const perform = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  let tracy = ui.update(ui.initial({ now: Date.UTC(2026, 11, 3, 15, 0, 0), panes: true, trees: [] }), await perform({ kind: 'load-report', example: true, tracy: true }));
  await shot('tracy-example-timeline', [tracy]);
  let zoomed = tracy;
  for (const input of [{ type: 'tracy-frame', column: Math.floor((264 / 479) * 600) }]) {
    zoomed = ui.update(zoomed, input);
    const effect = zoomed.effects.find((e) => e.kind === 'tracy-window');
    zoomed = ui.update({ ...zoomed, effects: [] }, await perform(effect));
  }
  await shot('tracy-zoomed-on-the-slow-frame', [zoomed]);
  await shot('tracy-block-pressed', [zoomed], { click: '.tl-block.zone' });
  for (const [key, name] of [['2', 'frames'], ['3', 'zones'], ['4', 'memory'], ['5', 'locks'], ['6', 'messages']]) await shot(`tracy-${name}`, [ui.update(tracy, key)], { height: 1100 });
  // A real capture: the .tracy file through the converter when there is one, else its export.
  const real = sample(reports.tracyConverter() ? 'tracy-real.tracy' : 'tracy-real-export.json');
  let realState = ui.update(ui.initial({ now: Date.UTC(2026, 11, 3, 15, 0, 0), panes: true, trees: [] }), { type: 'report', loaded: await reports.load([real]) });
  await shot('tracy-real-capture', [realState]);
  for (const key of ['+', '+', '+']) {
    realState = ui.update(realState, key);
    realState = ui.update({ ...realState, effects: [] }, await perform(realState.effects.find((e) => e.kind === 'tracy-window')));
  }
  await shot('tracy-real-capture-zoomed', [realState]);
  await shot('tracy-real-capture-zones', [ui.update(realState, '3')], { height: 1200 });
  await shot('black-box-slow-frame', [await stateOf([slow])]);
  await shot('black-box-slow-frame-whole', [await stateOf([slow])], { height: 3600 });
  await shot('black-box-slow-frame-dark', [await stateOf([slow])], { theme: 'dark', scroll: 420 });
  await shot('black-box-slow-frame-fr', [await stateOf([slow], { lang: 'fr' })]);
  await shot('black-box-line-shown', [await stateOf([slow], { ref: { file: 3, line: 606 } })]);
  await shot('black-box-ref-clicked', [await stateOf([slow])], { click: '.rsection[data-section="frames"] .rref' });
  await shot('black-box-crash-whole', [await stateOf([crash])], { height: 3000 });
  await shot('compare-two-reports', [await stateOf([crash], { compareWith: [slow] })]);
  await shot('two-reports-side-by-side', [await stateOf([slow]), await stateOf([crash])], { width: 1500 });
  for (const name of ['chrome-trace-node.json', 'chrome-trace-array.json', 'tracy-export.json', 'logs-pino.ndjson', 'logs-array.json', 'logs-text.log', 'froglight-memory.txt', 'scalpel-measure.json']) {
    await shot(name.replace(/\.[a-z]+$/, ''), [await stateOf([sample(name)])], { height: 1500 });
  }
  await browser.close();
  server.close();
  fs.rmSync(work, { recursive: true, force: true });
}

main().catch((error) => {
  process.stderr.write(`${error && error.stack ? error.stack : error}\n`);
  process.exit(1);
});
