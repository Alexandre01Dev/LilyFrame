// How long a picture of the scene takes, and what the page keeps in memory.
//
//   BROWSER=<program> node measure.mjs <folder of the built page> [runs] [picture.png]
//
// BROWSER takes Chromium's options. It is opened with a profile of its own and no window, 1280 by 800 points on a screen
// of two pixels a point, and does not wait for the screen: the pictures a second are those the machine can make. Each run
// is a new browser: 2 s to settle, then 5 s counted. Then the memory after a collection, and the same after 20 s more
// with the camera turned all along, to see whether it grows.
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const folder = path.resolve(process.argv[2] ?? '.'), runs = Number(process.argv[3] ?? 5), picture = process.argv[4];
const page = fs.existsSync(folder) && fs.readdirSync(folder).find(file => file.endsWith('.html'));
if (!page || !process.env.BROWSER) {
  console.error('BROWSER=<program> node measure.mjs <folder of the built page> [runs] [picture.png]');
  process.exit(2);
}
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' };
const wait = time => new Promise(done => setTimeout(done, time));
const middle = values => values.toSorted((x, y) => x - y)[values.length >> 1];
const shown = (values, digits) => `${middle(values).toFixed(digits)} [${Math.min(...values).toFixed(digits)} to ${Math.max(...values).toFixed(digits)}]`;

const server = http.createServer((request, answer) => {
  const file = path.join(folder, path.basename(decodeURIComponent(request.url)));
  answer.statusCode = fs.existsSync(file) && fs.statSync(file).isFile() ? 200 : 404;
  answer.setHeader('content-type', types[path.extname(file)] ?? 'application/octet-stream');
  answer.end(answer.statusCode === 200 ? fs.readFileSync(file) : '');
});
await new Promise(done => server.listen(0, '127.0.0.1', done));

/** The memory of the process that runs the page and of the one that draws, in MiB, as the system counts it. */
function memoryOf(browser) {
  const all = execFileSync('ps', ['-axo', 'pid=,ppid=,rss=,command='], { encoding: 'utf8', maxBuffer: 1 << 26 }).split('\n');
  const of = kind => all.filter(line => Number(line.trim().split(/\s+/)[1]) === browser.pid && line.includes(kind)).reduce((sum, line) => sum + Number(line.trim().split(/\s+/)[2]), 0) / 1024;
  return { page: of('--type=renderer'), card: of('--type=gpu-process') };
}

async function once(last) {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'willow-'));
  const options = ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--enable-gpu',
    '--ignore-gpu-blocklist', '--window-size=1280,800', '--force-device-scale-factor=2', '--disable-frame-rate-limit', '--disable-gpu-vsync',
    '--enable-precise-memory-info', 'about:blank'];
  const browser = spawn(process.env.BROWSER, options, { stdio: 'ignore', env: { ...process.env, HOME: os.userInfo().homedir } });
  try {
    let port;
    for (let i = 0; i < 150 && !port; i++) {
      await wait(100);
      const file = path.join(profile, 'DevToolsActivePort');
      if (fs.existsSync(file)) port = fs.readFileSync(file, 'utf8').split('\n')[0];
    }
    const tab = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(each => each.type === 'page');
    const line = new WebSocket(tab.webSocketDebuggerUrl), waiting = new Map(), errors = [];
    await new Promise(done => line.addEventListener('open', done));
    line.addEventListener('message', event => {
      const said = JSON.parse(event.data);
      if (said.id) waiting.get(said.id)?.(said.result);
      if (said.method === 'Runtime.consoleAPICalled' && said.params.type === 'error') errors.push(said.params.args.map(each => each.value ?? each.description).join(' '));
      if (said.method === 'Runtime.exceptionThrown') errors.push(said.params.exceptionDetails.exception?.description ?? said.params.exceptionDetails.text);
    });
    let count = 0;
    const ask = (method, params = {}) => new Promise(done => {
      waiting.set(++count, done);
      line.send(JSON.stringify({ id: count, method, params }));
    });
    const read = async script => {
      const said = await ask('Runtime.evaluate', { expression: script, awaitPromise: true, returnByValue: true });
      if (said.exceptionDetails) throw Error(said.exceptionDetails.exception?.description ?? 'the script stopped');
      return said.result.value;
    };
    await ask('Runtime.enable');
    await ask('Page.enable');
    // Each callback of a frame is timed: the work of the page itself, without the card's.
    await ask('Page.addScriptToEvaluateOnNewDocument', { source: `
      const later = window.requestAnimationFrame.bind(window);
      window.frames = 0; window.spent = 0;
      window.requestAnimationFrame = step => later(now => { const from = performance.now(); step(now); window.spent += performance.now() - from; window.frames++; });` });
    await ask('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/${page}` });
    await wait(3000);
    const counted = `(async () => {
      const frames = window.frames, spent = window.spent, from = performance.now();
      await new Promise(done => setTimeout(done, 5000));
      const count = window.frames - frames;
      return { rate: count / (performance.now() - from) * 1000, work: (window.spent - spent) / count };
    })()`;
    const said = await read(counted);
    const canvas = await read(`(() => { const each = document.querySelector('canvas'); return [each.width, each.height]; })()`);
    const kept = async () => {
      await ask('HeapProfiler.collectGarbage');
      const { usedSize } = await ask('Runtime.getHeapUsage');
      return { heap: usedSize / 1048576, ...memoryOf(browser) };
    };
    const before = await kept();
    let after;
    if (last) {
      const mouse = (type, x, y, buttons) => ask('Input.dispatchMouseEvent', { type, x, y, buttons, button: 'left', clickCount: 1 });
      await mouse('mousePressed', 300, 400, 1);
      for (let i = 0; i < 400; i++) {
        await mouse('mouseMoved', 300 + (i % 200) * 3, 400 + (i % 40), 1);
        await wait(50);
      }
      await mouse('mouseReleased', 900, 400, 0);
      after = await kept();
      if (picture) fs.writeFileSync(picture, Buffer.from((await ask('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    }
    const { product } = await ask('Browser.getVersion');
    line.close();
    if (errors.length > 0) throw Error(errors[0]);
    return { ...said, canvas, before, after, product };
  } finally {
    browser.kill();
    await wait(800);
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

const all = [];
for (let run = 0; run < runs; run++) all.push(await once(run === runs - 1));
server.close();
const last = all.at(-1);
console.log(`${os.cpus()[0].model}, ${os.type()} ${os.release()}, ${last.product}; a canvas of ${last.canvas.join(' by ')} pixels, ${runs} runs`);
console.log('| | Median [smallest to largest] |\n|---|---|');
console.log(`| Pictures a second | ${shown(all.map(each => each.rate), 0)} |`);
console.log(`| Work of the page for a picture, ms | ${shown(all.map(each => each.work), 2)} |`);
console.log(`| Script memory, MiB | ${shown(all.map(each => each.before.heap), 1)} |`);
console.log(`| The page's process, MiB | ${shown(all.map(each => each.before.page), 0)} |`);
console.log(`| The process that draws, MiB | ${shown(all.map(each => each.before.card), 0)} |`);
console.log(`\nAfter 20 s of turning (last run): script ${last.before.heap.toFixed(1)} then ${last.after.heap.toFixed(1)} MiB, page ${last.before.page.toFixed(0)} then ${last.after.page.toFixed(0)} MiB, drawing ${last.before.card.toFixed(0)} then ${last.after.card.toFixed(0)} MiB.`);
