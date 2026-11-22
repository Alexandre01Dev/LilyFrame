// Optional browser oracle for the MOSS parity pages. Node >= 22, a Chromium-based browser; no npm packages.
//   CHROMIUM_PATH=/path/to/browser node tests/LilyFrame.Tests/moss-parity-oracle.mjs
// It loads every page of Fixtures/moss-parity.golden.json (the exact HTML and CSS StaticHtmlEmitter.EmitPage
// produces) at its viewport, with the stylesheet as an external <link>, and compares each element's border box with
// the expected boxes, which the native test (MossLayoutParityTests) also checks against LayoutEngine.
// Boxes are relative to the parent element's border box; the root is relative to the page (it sits in <body>).
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile, mkdir, rm } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const tolerance = 1 / 64;
const executable = [process.env.CHROMIUM_PATH,
  '/Applications/Brave Browser.app/Contents/MacOS/Brave Browser',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/chromium', '/usr/bin/chromium-browser', '/usr/bin/google-chrome',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe']
  .find(path => path && existsSync(path));
if (!executable) {
  console.error('SKIP: no Chromium found. Set CHROMIUM_PATH. Native tests do not require a browser.');
  process.exitCode = 2;
} else {
  const profile = join(tmpdir(), `lilyframe-moss-oracle-${process.pid}`);
  await mkdir(profile, { recursive: true });
  const browser = spawn(executable, ['--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars',
    '--no-default-browser-check', '--disable-background-networking', '--disable-extensions',
    '--remote-debugging-port=0', '--remote-debugging-address=127.0.0.1', `--user-data-dir=${profile}`,
    'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  const exited = new Promise(resolve => browser.once('exit', resolve));
  let socket;
  let browserSocket;
  try {
    // The endpoint is read from DevToolsActivePort in the private profile: on Windows the launcher process can
    // exit at once and hand over to a detached browser process that writes nothing to the launcher's stderr.
    const endpoint = await new Promise((resolve, reject) => {
      let log = '';
      browser.stderr.on('data', data => { log += data; });
      browser.once('error', reject);
      const started = Date.now();
      const poll = async () => {
        try {
          const [port, path] = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n');
          if (port && path) return resolve(`ws://127.0.0.1:${port.trim()}${path.trim()}`);
        } catch {
          // Not written yet.
        }
        if (Date.now() - started > 20000) return reject(new Error(`No DevTools endpoint after 20s: ${log}`));
        setTimeout(poll, 100);
      };
      poll();
    });
    browserSocket = new WebSocket(endpoint);
    await new Promise((resolve, reject) => {
      browserSocket.addEventListener('open', resolve, { once: true });
      browserSocket.addEventListener('error', reject, { once: true });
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
    const pages = JSON.parse(await readFile(join(here, 'Fixtures/moss-parity.golden.json'), 'utf8'));
    const version = await send('Browser.getVersion');
    const failures = [];
    const measured = {};
    let passed = 0, boxes = 0, maximumError = 0;
    for (const item of pages) {
      await send('Emulation.setDeviceMetricsOverride', {
        width: item.viewport[0], height: item.viewport[1], deviceScaleFactor: 1, mobile: false
      });
      const result = await send('Runtime.evaluate', {
        expression: `(${render.toString()})(${JSON.stringify(item)})`, awaitPromise: true, returnByValue: true
      });
      if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
      const actual = result.result.value;
      measured[item.name] = actual;
      let failed = false;
      for (const [id, expected] of Object.entries(item.expected)) {
        boxes++;
        if (!actual[id]) {
          failures.push(`${item.name}/${id}: missing in the page`);
          failed = true;
          continue;
        }
        for (let i = 0; i < 4; i++) {
          if (expected[i] === null) continue; // An axis native layout does not share (an inline run's height).
          const error = Math.abs(expected[i] - actual[id][i]);
          maximumError = Math.max(maximumError, error);
          if (error > tolerance) {
            failures.push(`${item.name}/${id}[${i}]: expected ${expected[i]}, Chromium ${actual[id][i]}`);
            failed = true;
          }
        }
      }
      if (!failed) passed++;
    }
    const report = { browser: version.product, pages: pages.length, passed, failed: pages.length - passed, boxes,
      maximumError, tolerance, failures };
    if (process.env.MOSS_ORACLE_VERBOSE === '1') report.measured = measured;
    console.log(JSON.stringify(report, null, 2));
    process.exitCode = failures.length ? 1 : 0;
  } finally {
    socket?.close();
    if (browserSocket?.readyState === WebSocket.OPEN) {
      // Closes the (possibly detached) browser process itself: the browser answers, then drops the connection
      // when it shuts down, which releases the profile.
      const closed = new Promise(resolve => browserSocket.addEventListener('close', resolve, { once: true }));
      const answered = new Promise(resolve => browserSocket.addEventListener('message', resolve, { once: true }));
      browserSocket.send(JSON.stringify({ id: 1, method: 'Browser.close' }));
      const timeout = new Promise(resolve => setTimeout(() => resolve('timeout'), 10000));
      if (await Promise.race([answered.then(() => closed), timeout]) === 'timeout') {
        console.error(`WARNING: the browser did not close; its profile ${profile} may remain.`);
      }
      await new Promise(resolve => setTimeout(resolve, 500));
    }
    browser.kill('SIGTERM');
    await exited;
    await rm(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}

// Executed inside the isolated headless page. The golden HTML is written as the document; its stylesheet link is
// pointed at a blob holding the golden CSS, so the CSS stays an external stylesheet exactly as emitted.
async function render(item) {
  const cssUrl = URL.createObjectURL(new Blob([item.css], { type: 'text/css' }));
  const quotedHref = `href="${item.stylesheet}"`;
  if (!item.html.includes(quotedHref)) throw new Error(`${item.name}: the page does not link ${item.stylesheet}`);
  document.open();
  document.write(item.html.replace(quotedHref, `href="${cssUrl}"`));
  document.close();
  const link = document.querySelector('link[rel="stylesheet"]');
  if (!link.sheet) {
    await new Promise((resolve, reject) => {
      link.addEventListener('load', resolve, { once: true });
      link.addEventListener('error', () => reject(new Error('stylesheet failed to load')), { once: true });
    });
  }
  const results = {};
  for (const element of document.body.querySelectorAll('[id]')) {
    const rect = element.getBoundingClientRect();
    const parent = element.parentElement === document.body
      ? { x: -window.scrollX, y: -window.scrollY }
      : element.parentElement.getBoundingClientRect();
    results[element.id] = [rect.x - parent.x, rect.y - parent.y, rect.width, rect.height];
  }
  return results;
}
