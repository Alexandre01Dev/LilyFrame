// node chromium.mjs <a headless Chrome> [its flags…]: writes chromium.json, what it runs and says (site.cjs).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import fixture from './site.cjs';

// (No name but this machine's is found, nothing of the browser's own is fetched, the system's keychain is not opened.)
const ALONE = ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE localhost , EXCLUDE 127.0.0.1', '--disable-background-networking', '--disable-component-update',
  '--disable-sync', '--disable-default-apps', '--disable-extensions', '--no-default-browser-check', '--use-mock-keychain', '--password-store=basic'];
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'policy-text-'));
const browser = spawn(process.argv[2], ['--headless=new', '--disable-gpu', '--no-first-run', ...ALONE, '--remote-debugging-port=0', `--user-data-dir=${profile}`, ...process.argv.slice(3), 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const port = await new Promise((resolve) => {
  let said = '';
  browser.stderr.on('data', (d) => {
    said += d;
    const at = /ws:\/\/([^/]+)/.exec(said);
    if (at) resolve(at[1]);
  });
});
const { Browser } = await (await fetch(`http://${port}/json/version`)).json();
const pages = await (await fetch(`http://${port}/json`)).json();
const tab = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
await new Promise((resolve) => tab.addEventListener('open', resolve));
let id = 0, lines = [], loaded = () => {};
const waiting = new Map();
tab.addEventListener('message', ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)?.(m.result);
  if (m.method === 'Log.entryAdded') lines.push(m.params.entry.text);
  if (m.method === 'Page.loadEventFired') loaded();
});
const ask = (method, params = {}) => new Promise((resolve) => { waiting.set(++id, resolve); tab.send(JSON.stringify({ id, method, params })); });
const rest = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
for (const domain of ['Page', 'Log', 'Runtime']) await ask(`${domain}.enable`);
await ask('Page.addScriptToEvaluateOnNewDocument', { source: "self.ran = []; self.told = []; document.addEventListener('securitypolicyviolation', (e) => told.push(e.effectiveDirective + ' ' + (e.blockedURI.startsWith('http') ? new URL(e.blockedURI).pathname : e.blockedURI)));" });
const open = async (url) => {
  lines = [];
  const load = new Promise((resolve) => (loaded = resolve));
  await ask('Page.navigate', { url });
  if (!(await Promise.race([load.then(() => true), rest(4000)]))) throw new Error(`${url} did not load`);
};
const { cases, asks, plain, asked, selves } = await fixture.site();
const found = { browser: Browser, text: {}, told: {}, says: {}, selves: [], saysOfText: {} };
for (const { name, url } of cases) {
  await open(url);
  await ask('Runtime.evaluate', { expression: fixture.PRESS });
  await rest(250);
  const { result } = await ask('Runtime.evaluate', { expression: 'JSON.stringify([ran, told])' });
  [found.text[name], found.told[name]] = JSON.parse(result.value);
  // (The lines of each kind of text, by its directive or the one that stands for it.)
  if (['self (header)', 'default-src (header)', 'nonce (header)', 'hashes of attributes (header)', 'elements and attributes (header)'].includes(name)) found.saysOfText[name] = [...new Set(lines.map(plain).filter((line) => /Content Security Policy/.test(line)))];
}
for (const { name, url } of asks) {
  await open(url);
  await rest(250);
  found.says[name] = lines.map(plain).filter((line) => /Content Security Policy/.test(line));
}
asked.clear();
await open(selves);
await rest(500);
found.selves = [...asked].sort();
fs.writeFileSync(new URL('./chromium.json', import.meta.url), `${JSON.stringify(found, null, 1)}\n`);
// (Ended by its own protocol, never by a signal: one so ended leaves things behind, on macOS a copy of the whole application in the
// system's temporary folder. For the same reason, a headless Chrome of its own, not the browser somebody uses.)
const ended = new Promise((resolve) => browser.on('exit', resolve));
await Promise.race([ask('Browser.close'), ended]);
await ended;
fs.rmSync(profile, { recursive: true, force: true });
process.exit();
