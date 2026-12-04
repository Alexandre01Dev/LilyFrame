#!/usr/bin/env node
// Checks Scalpel v4's static site off-screen, in a headless Chromium: the folder tools/scalpel-site.cjs wrote, served
// by a plain file server (this file's, which only answers files), with nothing else behind it.
//
//   PLAYWRIGHT=<a folder holding playwright-core> node tools/scalpel-site-check.cjs <site folder> <out folder>
//
// What it does, and writes in <out folder>/check.json:
// - opens the page and waits for the place to choose files, under which the example report must be, said to be one;
//   any console error or failed request fails the check;
// - chooses a real report's files (tools/scalpel-report/samples/EcoleDemo-…) through the page's file input, and
//   reads back the pane: its title, its sections, its tables' rows; an empty report fails the check;
// - the same files dropped on the page must show the same report;
// - pictures: empty.png, report.png, report-dark.png (the theme button), report-mobile.png (a phone's viewport);
// - the weight of what the browser downloaded for the page (each response's body, as served, uncompressed).
//
// Chromium is the one Playwright installed (PLAYWRIGHT_CHROMIUM, else the newest under ~/.cache/ms-playwright).
// On a machine without its system libraries (libatk and the others), give a folder of them extracted without
// admin rights: LD_LIBRARY_PATH=~/opt/chromium-libs/usr/lib/x86_64-linux-gnu on the agents' machine.
// The layout and the paint are Chromium's: this says nothing of FrogLight's.
'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json' };

function chromium() {
  if (process.env.PLAYWRIGHT_CHROMIUM) return process.env.PLAYWRIGHT_CHROMIUM;
  const root = path.join(os.homedir(), '.cache', 'ms-playwright');
  const found = fs.readdirSync(root).filter((d) => d.startsWith('chromium_headless_shell-')).sort().pop();
  const inner = fs.readdirSync(path.join(root, found)).find((d) => fs.existsSync(path.join(root, found, d, 'chrome-headless-shell')));
  return path.join(root, found, inner, 'chrome-headless-shell');
}

/** A file server and nothing more: GET of a file under `folder`, the folder itself answering index.html. */
function serve(folder) {
  const root = path.resolve(folder);
  const server = http.createServer((request, response) => {
    let name = decodeURIComponent(new URL(request.url, 'http://x').pathname);
    if (name.endsWith('/')) name += 'index.html';
    const file = path.resolve(root, `.${name}`);
    if (request.method !== 'GET' || !file.startsWith(root + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' });
    fs.createReadStream(file).pipe(response);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

/** What the report pane shows, read from the page: the pane's main, its head card after the place to drop files, then a card a section (v3's DOM). */
function readPane() {
  const pane = document.querySelector('main');
  if (!pane || !pane.querySelector('[data-section]')) return null;
  const sections = [...pane.querySelectorAll('[data-section]')].map((section) => ({
    id: section.getAttribute('data-section'),
    text: section.textContent.length,
  }));
  // (The example, shown before any file, says so first: its banner, then the title.)
  const head = pane.querySelector('[data-froglet-drop] + div');
  const example = head.textContent.includes('This is an example');
  const title = head.children[example ? 1 : 0].querySelector('span').textContent;
  return { title, example, sections, text: pane.textContent };
}

async function main(site, out) {
  const { chromium: launcher } = require(path.join(process.env.PLAYWRIGHT || '', 'playwright-core'));
  fs.mkdirSync(out, { recursive: true });
  const sample = path.join(__dirname, 'scalpel-report', 'samples', 'EcoleDemo-20261203-145408');
  const files = fs.readdirSync(sample).filter((name) => fs.statSync(path.join(sample, name)).isFile()).map((name) => path.join(sample, name));
  const server = await serve(site);
  const address = `http://127.0.0.1:${server.address().port}/`;
  const browser = await launcher.launch({ executablePath: chromium() });
  const result = { address: 'a file server on 127.0.0.1', problems: [], downloads: [], sample: files.map((f) => path.basename(f)) };
  try {
    const page = await browser.newPage({ viewport: { width: 1100, height: 800 } });
    page.on('console', (message) => { if (message.type() === 'error') result.problems.push(`console: ${message.text()}`); });
    page.on('pageerror', (error) => result.problems.push(`error: ${error.message}`));
    page.on('requestfailed', (request) => result.problems.push(`request failed: ${request.url()}`));
    page.on('response', async (response) => {
      const body = await response.body().catch(() => Buffer.alloc(0));
      result.downloads.push({ name: new URL(response.url()).pathname, status: response.status(), bytes: body.length });
    });
    await page.goto(address, { waitUntil: 'networkidle' });
    await page.waitForSelector('input[data-froglet-files]', { timeout: 10000 });
    await page.screenshot({ path: path.join(out, 'empty.png') });
    result.before = await page.evaluate(readPane);

    await page.setInputFiles('input[data-froglet-files]', files);
    await page.waitForFunction(() => !document.querySelector('[data-froglet-drop] + div').textContent.includes('This is an example'), null, { timeout: 30000 });
    result.chosen = await page.evaluate(readPane);
    await page.screenshot({ path: path.join(out, 'report.png'), fullPage: true });

    await page.click('button[data-theme="dark"]');
    await page.waitForFunction(() => document.documentElement.getAttribute('data-theme') === 'dark');
    await page.screenshot({ path: path.join(out, 'report-dark.png'), fullPage: true });
    await page.close();

    // The same files dropped on a fresh page.
    const second = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    second.on('pageerror', (error) => result.problems.push(`error (drop): ${error.message}`));
    await second.goto(address, { waitUntil: 'networkidle' });
    await second.waitForSelector('[data-froglet-drop]', { timeout: 10000 });
    const texts = files.map((file) => [path.basename(file), fs.readFileSync(file, 'utf8')]);
    await second.evaluate((list) => {
      const transfer = new DataTransfer();
      for (const [name, text] of list) transfer.items.add(new File([text], name));
      const place = document.querySelector('[data-froglet-drop]');
      place.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, texts);
    await second.waitForFunction(() => !document.querySelector('[data-froglet-drop] + div').textContent.includes('This is an example'), null, { timeout: 30000 });
    result.dropped = await second.evaluate(readPane);
    result.form = await second.evaluate(() => document.documentElement.getAttribute('data-form-factor'));
    await second.screenshot({ path: path.join(out, 'report-mobile.png'), fullPage: true });
    await second.close();
  } finally {
    await browser.close();
    server.close();
  }

  result.weight = result.downloads.reduce((sum, d) => sum + d.bytes, 0);
  if (!result.before || !result.before.example) result.problems.push('the example is not shown, said to be one, before any file was chosen');
  if (result.chosen && result.chosen.example) result.problems.push('the example is still said after files were chosen');
  if (!result.chosen || result.chosen.sections.length === 0) result.problems.push('the chosen files show no section');
  else if (result.chosen.text.length < 200) result.problems.push('the report shown is nearly empty');
  if (result.chosen && result.dropped && result.chosen.text !== result.dropped.text) result.problems.push('the dropped files do not show the report the chosen files show');
  if (result.downloads.some((d) => d.status !== 200)) result.problems.push('a download did not answer 200');
  for (const part of ['chosen', 'dropped']) if (result[part]) result[part] = { title: result[part].title, sections: result[part].sections, characters: result[part].text.length };
  fs.writeFileSync(path.join(out, 'check.json'), `${JSON.stringify(result, null, 2)}\n`);
  for (const d of result.downloads) process.stdout.write(`${String(d.bytes).padStart(9)}  ${d.name}\n`);
  process.stdout.write(`${String(result.weight).padStart(9)}  downloaded in ${result.downloads.length} requests\n`);
  if (result.problems.length) {
    for (const problem of result.problems) process.stderr.write(`scalpel-site-check: ${problem}\n`);
    process.exit(1);
  }
  process.stdout.write(`the report: ${result.chosen.title}, ${result.chosen.sections.length} sections, ${result.chosen.characters} characters\n`);
}

if (require.main === module) {
  const argv = process.argv.slice(2);
  if (argv.length !== 2) {
    process.stderr.write('usage: node tools/scalpel-site-check.cjs <site folder> <out folder>\n');
    process.exit(1);
  }
  main(path.resolve(argv[0]), path.resolve(argv[1])).catch((error) => {
    process.stderr.write(`scalpel-site-check: ${error.stack || error}\n`);
    process.exit(1);
  });
}
