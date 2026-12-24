// chromium.mjs <chrome-headless-shell>: chromium.txt as that browser answers site.cjs's pages, one after the other in one tab, on stdout.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import site from './site.cjs';

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'request-kinds-'));
const browser = spawn(process.argv[2], ['--disable-gpu', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const port = await new Promise((resolve) => {
  let said = '';
  browser.stderr.on('data', (d) => {
    said += d;
    const at = /ws:\/\/([^/]+)/.exec(said);
    if (at) resolve(at[1]);
  });
});
const pages = await (await fetch(`http://${port}/json`)).json();
const tab = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
await new Promise((resolve) => tab.addEventListener('open', resolve));
for (const name of Object.keys(site.CASES)) {
  const { rows } = await site.serve(name);
  for (const row of await rows(async (url) => tab.send(JSON.stringify({ id: 1, method: 'Page.navigate', params: { url } })))) console.log(row);
}
browser.on('exit', () => fs.rmSync(profile, { recursive: true, force: true }));
// (Asked to close, it was still there eight minutes later on a loaded machine.)
browser.kill('SIGKILL');
tab.close();
