'use strict';
// An IPC event names its sender frame by its process and routing ids, as Electron's does (event.processId,
// event.frameId): webFrameMain.fromId(event.processId, event.frameId) is event.senderFrame. Claude desktop confirms the
// sender of every call so before it checks its origin; every event said frame 1 while a page's main frame is named by
// its WebContents's id, so only the first page's calls were confirmed, and its claude.ai view's were refused
// ("Incoming "isHostLoopModeEnabled" call on interface "ClaudeVM" from an unconfirmed sender (process 5384, frame 1)
// did not pass origin validation").
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');
const CODEC = path.join(__dirname, '..', 'lib', 'codec.cjs');

/** `body` run in a main process of its own (no window is loaded, so no FrogLight starts). */
function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

test('an IPC event’s frame id names its sender frame, in webFrameMain.fromId too, for every page and not only the first', () => {
  const out = probe(`
    const { ipcMain, webFrameMain, WebContentsView } = require('electron');
    const { codec } = require(${JSON.stringify(CODEC)});
    const seen = [];
    ipcMain.on('probe', (event) => {
      seen.push({
        id: event.sender.id,
        frameId: event.frameId,
        routingId: event.senderFrame.routingId,
        found: webFrameMain.fromId(event.processId, event.frameId) === event.senderFrame,
      });
    });
    const views = [new WebContentsView(), new WebContentsView(), new WebContentsView()];
    for (const v of views) v.webContents._fromPage({ t: 'send', ch: 'probe', a: codec.encodeArgs([]) });
    return seen;`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.length, 3, 'each page’s message reached the main process');
  assert.ok(out.some((e) => e.id !== 1), 'a page whose WebContents is not the first is among them');
  for (const e of out) {
    assert.equal(e.frameId, e.routingId, `page ${e.id}: the event’s frame id is its sender frame’s routing id`);
    assert.ok(e.found, `page ${e.id}: webFrameMain.fromId(event.processId, event.frameId) is event.senderFrame`);
  }
});
