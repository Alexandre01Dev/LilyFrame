// node chromium.mjs <a headless Chrome> [its flags…]: writes chromium.json, what of site.cjs's pages it runs.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import fixture from './site.cjs';

// (No name but this machine's is found, nothing of the browser's own is fetched, the system's keychain is not opened.)
const ALONE = ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE localhost , EXCLUDE 127.0.0.1', '--disable-background-networking', '--disable-component-update',
  '--disable-sync', '--disable-default-apps', '--disable-extensions', '--no-default-browser-check', '--use-mock-keychain', '--password-store=basic'];
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'no-scripts-'));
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
let id = 0, loaded = () => {};
const waiting = new Map();
tab.addEventListener('message', ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)?.(m.result);
  if (m.method === 'Page.loadEventFired') loaded();
});
const ask = (method, params = {}) => new Promise((resolve) => { waiting.set(++id, resolve); tab.send(JSON.stringify({ id, method, params })); });
await ask('Page.enable');
const open = async (url) => {
  const load = new Promise((resolve) => (loaded = resolve));
  await ask('Page.navigate', { url });
  await Promise.race([load, new Promise((resolve) => setTimeout(resolve, 4000))]);
};
const runs = [];
for (let i = 0; i < 2; i++) runs.push(await (await fixture.site()).run(open));
for (const [name, ran] of Object.entries(runs[0])) {
  const other = runs[1][name], differs = [...ran.filter((r) => !other.includes(r)), ...other.filter((r) => !ran.includes(r))];
  if (differs.length) console.error(`two runs that are not alike: ${name}: ${differs.join(', ')}`);
}
fs.writeFileSync(new URL('./chromium.json', import.meta.url), `${JSON.stringify({ browser: Browser, ran: runs[0] }, null, 1)}\n`);
// (Ended by its own protocol, never by a signal: one so ended leaves things behind, on macOS a copy of the whole application in the
// system's temporary folder. For the same reason, a headless Chrome of its own, not the browser somebody uses.)
const ended = new Promise((resolve) => browser.on('exit', resolve));
await Promise.race([ask('Browser.close'), ended]);
await ended;
fs.rmSync(profile, { recursive: true, force: true });
process.exit();
