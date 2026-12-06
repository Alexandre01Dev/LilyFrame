// A page from the web whose modules come from a slow server (every module 400 ms after its request), as Claude's
// sign-in page loads its 174 (test/module-graph.test.cjs). Its graph is four levels deep (main.js → a.js → a1.js →
// leaf.js), eleven modules in all, and once it ran, main.js imports late.js, whose three imports the page named in
// `<link rel=modulepreload>`: fifteen modules. The page says what its modules gave, how long all of it took from the
// page's first script, and the server says the most module requests it had under way at once. One `GRAPH {json}` line
// is printed and the app quits. Only a local server is used.
const path = require('node:path');
const http = require('node:http');
const { app, BrowserWindow, ipcMain } = require('electron');

const DELAY = 400;

// Each module: its imports, and what it exports (its name and its imports').
const GRAPH = {
  main: ['a', 'b', 'c'],
  a: ['a1', 'a2'],
  b: ['b1', 'b2'],
  c: ['c1', 'c2'],
  a1: ['leaf'],
  a2: [],
  b1: [],
  b2: [],
  c1: [],
  c2: [],
  leaf: [],
  late: ['late1', 'late2', 'late3'],
  late1: [],
  late2: [],
  late3: [],
};

function moduleText(name) {
  const imports = GRAPH[name];
  const lines = imports.map((m, i) => `import { name as n${i} } from './${m}.js';`);
  const inner = imports.map((_, i) => `n${i}`).join(" + ',' + ");
  lines.push(`export const name = '${name}'${imports.length ? ` + '(' + ${inner} + ')'` : ''};`);
  if (name === 'main') {
    lines.push(`const late = await import('./late.js');`);
    lines.push(`window.unboundTest.report({ got: name + ' ' + late.name, took: Date.now() - window.started });`);
  }
  return lines.join('\n') + '\n';
}

const PAGE = `<!doctype html><meta charset="utf-8"><title>graph</title>
<link rel="modulepreload" href="/m/late1.js">
<link rel="modulepreload" href="/m/late2.js">
<link rel="modulepreload" href="/m/late3.js">
<script>window.started = Date.now(); setTimeout(() => window.unboundTest.report({ timedOut: true }), 60000);</script>
<script type="module" src="/m/main.js"></script>
<p>the page</p>`;

let reported = false;
let underWay = 0;
let mostAtOnce = 0;
let asked = 0;
function report(seen) {
  if (reported) return;
  reported = true;
  process.stdout.write(`GRAPH ${JSON.stringify({ ...seen, mostAtOnce, asked })}\n`);
  app.quit();
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a request path; nothing is fetched
  if (url.pathname === '/index.html') {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    return res.end(PAGE);
  }
  const m = /^\/m\/(\w+)\.js$/.exec(url.pathname);
  if (m && GRAPH[m[1]]) {
    asked++;
    mostAtOnce = Math.max(mostAtOnce, ++underWay);
    setTimeout(() => {
      underWay--;
      res.writeHead(200, { 'content-type': 'text/javascript' });
      res.end(moduleText(m[1]));
    }, DELAY);
    return;
  }
  res.writeHead(404);
  res.end('missing');
});

app.whenReady().then(() => {
  server.listen(0, '127.0.0.1', () => {
    server.unref();
    ipcMain.on('report', (e, seen) => report(seen));
    const win = new BrowserWindow({ width: 400, height: 300, webPreferences: { preload: path.join(__dirname, 'preload.cjs') } });
    win.loadURL(`http://127.0.0.1:${server.address().port}/index.html`).catch((e) => report({ error: e.message }));
    setTimeout(() => report({ timedOut: 'main' }), 90000).unref();
  });
});
app.on('window-all-closed', () => app.quit());
