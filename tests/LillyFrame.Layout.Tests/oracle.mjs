// Optional shared-fixture oracle. Node >= 22, Chromium/Brave/Chrome; no npm packages.
// CHROMIUM_PATH=/path/to/browser node tests/LillyFrame.Layout.Tests/oracle.mjs
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile, mkdir, rm } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const executable = [process.env.CHROMIUM_PATH,
  '/Applications/Brave Browser.app/Contents/MacOS/Brave Browser',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/chromium', '/usr/bin/chromium-browser', '/usr/bin/google-chrome']
  .find(path => path && existsSync(path));
if (!executable) {
  console.error('SKIP: no Chromium found. Set CHROMIUM_PATH. Native tests do not require a browser.');
  process.exitCode = 2;
} else {
  const profile = join(here, `.oracle-profile-${process.pid}`);
  await mkdir(profile, { recursive: true });
  const browser = spawn(executable, ['--headless=new', '--disable-gpu', '--no-first-run',
    '--no-default-browser-check', '--disable-background-networking', '--remote-debugging-port=0',
    '--remote-debugging-address=127.0.0.1', `--user-data-dir=${profile}`, 'about:blank'],
    { stdio: ['ignore', 'ignore', 'pipe'] });
  const exited = new Promise(resolve => browser.once('exit', resolve));
  let socket;
  try {
    const endpoint = await new Promise((resolve, reject) => {
      let log = '';
      browser.stderr.on('data', data => {
        log += data;
        const match = log.match(/DevTools listening on (ws:\/\/[^\s]+)/);
        if (match) resolve(match[1]);
      });
      browser.once('error', reject);
      browser.once('exit', code => reject(new Error(`Browser exited (${code}): ${log}`)));
    });
    const base = endpoint.replace('ws:', 'http:').split('/devtools/')[0];
    const page = await (await fetch(`${base}/json/new?about:blank`, { method: 'PUT' })).json();
    socket = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      socket.addEventListener('open', resolve, { once: true });
      socket.addEventListener('error', reject, { once: true });
    });
    let nextId = 0;
    const pending = new Map();
    socket.addEventListener('message', event => {
      const message = JSON.parse(event.data);
      if (!message.id) return;
      const handler = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) handler.reject(new Error(JSON.stringify(message.error)));
      else handler.resolve(message.result);
    });
    const send = (method, params = {}) => new Promise((resolve, reject) => {
      const id = ++nextId;
      pending.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
    const fixtures = JSON.parse(await readFile(join(here, 'Fixtures/flex.json'), 'utf8'));
    let passed = 0, skipped = 0, boxes = 0, maximumError = 0;
    const failures = [];
    const version = await send('Browser.getVersion');
    for (const fixture of fixtures) {
      if (fixture.oracle === false) { skipped++; continue; }
      const result = await send('Runtime.evaluate', {
        expression: `(${render.toString()})(${JSON.stringify(fixture)})`, returnByValue: true
      });
      if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
      const actual = result.result.value;
      let failed = false;
      for (const [id, expected] of Object.entries(fixture.expected)) {
        boxes++;
        for (let i = 0; i < 4; i++) {
          const error = Math.abs(expected[i] - actual[id][i]);
          maximumError = Math.max(maximumError, error);
          if (error > 0.5) {
            failures.push(`${fixture.name}/${id}[${i}]: native fixture ${expected[i]}, Chromium ${actual[id][i]}`);
            failed = true;
          }
        }
      }
      if (!failed) passed++;
    }
    console.log(JSON.stringify({ browser: version.product, passed, failed: fixtures.length - passed - skipped,
      skipped, boxes, maximumError, tolerance: 0.5, failures }, null, 2));
    process.exitCode = failures.length ? 1 : 0;
  } finally {
    socket?.close();
    browser.kill('SIGTERM');
    await exited;
    await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
  }
}

// Executed inside the isolated browser page, never the user's signed-in browser profile.
function render(fixture) {
  document.documentElement.innerHTML = '<head><style>body{margin:0}*{box-sizing:content-box}</style></head><body></body>';
  const aliases = { direction: 'flexDirection', wrap: 'flexWrap', basis: 'flexBasis', grow: 'flexGrow', shrink: 'flexShrink' };
  const unitless = new Set(['grow', 'shrink', 'order', 'aspectRatio']);
  const length = value => typeof value === 'number' ? `${value}px` : value;
  function build(node) {
    const element = document.createElement('div');
    element.dataset.id = node.id;
    element.style.display = 'flex';
    element.style.position = 'relative';
    for (const [key, value] of Object.entries(node.style)) {
      if (['padding', 'margin', 'inset', 'border'].includes(key)) {
        const edges = typeof value === 'object' ? value : { left: value, top: value, right: value, bottom: value };
        for (const [edge, size] of Object.entries(edges)) {
          const capitalized = edge[0].toUpperCase() + edge.slice(1);
          if (key === 'border') {
            element.style[`border${capitalized}Style`] = 'solid';
            element.style[`border${capitalized}Width`] = length(size);
          } else if (key === 'inset') element.style[edge] = length(size);
          else element.style[key + capitalized] = length(size);
        }
      } else element.style[aliases[key] ?? key] = unitless.has(key) ? String(value) : length(value);
    }
    for (const child of node.children ?? []) element.append(build(child));
    return element;
  }
  const wrapper = document.createElement('div');
  wrapper.style.width = `${fixture.available?.width ?? 1000}px`;
  if (fixture.available?.height != null) wrapper.style.height = `${fixture.available.height}px`;
  wrapper.append(build(fixture.tree));
  document.body.append(wrapper);
  const results = {};
  for (const element of document.querySelectorAll('[data-id]')) {
    const rect = element.getBoundingClientRect();
    const parent = element.parentElement.getBoundingClientRect();
    // display:none descendants all have zero rectangles, irrespective of parent origin.
    results[element.dataset.id] = rect.width === 0 && rect.height === 0 && element.getClientRects().length === 0
      ? [0, 0, 0, 0] : [rect.x - parent.x, rect.y - parent.y, rect.width, rect.height];
  }
  return results;
}
