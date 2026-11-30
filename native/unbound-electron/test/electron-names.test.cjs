'use strict';
// The names of Electron's `electron` module, required and imported, and Electron 44's ClipboardItem.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

// Electron's main process (lib/browser/api/module-list.ts on Electron's main branch, Electron 44 and later, with the
// common list: nativeImage, shell). An app may import any of them: a missing one fails the app's whole module graph at
// link time ("does not provide an export named …"), as Fluxer's `import { ClipboardItem } from 'electron'` did.
const ELECTRON_MAIN = [
  'app', 'autoUpdater', 'BaseWindow', 'BrowserView', 'BrowserWindow', 'clipboard', 'ClipboardItem', 'contentTracing',
  'crashReporter', 'desktopCapturer', 'dialog', 'globalShortcut', 'ipcMain', 'ImageView', 'inAppPurchase', 'Menu',
  'MenuItem', 'MessageChannelMain', 'nativeTheme', 'net', 'netLog', 'Notification', 'powerMonitor', 'powerSaveBlocker',
  'pushNotifications', 'protocol', 'safeStorage', 'screen', 'ServiceWorkerMain', 'session', 'sharedTexture', 'ShareMenu',
  'systemPreferences', 'TouchBar', 'Tray', 'utilityProcess', 'View', 'webContents', 'WebContentsView', 'webFrameMain',
  'nativeImage', 'shell',
];

/** What a process registered as `kind` sees of `electron`, run as a script of its own. */
function probe(kind, body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: ${JSON.stringify(kind)} });
(async () => { ${body} })().then((out) => process.stdout.write(JSON.stringify(out)), (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', env: { ...process.env, UNBOUND_ELECTRON_CLIPBOARD: 'process' } }));
}

test('every name of Electron’s main-process module links from an `import`', () => {
  const imports = ELECTRON_MAIN.map((name, i) => `${name} as n${i}`).join(', ');
  const module = `import { ${imports} } from 'electron'; export const got = [${ELECTRON_MAIN.map((_, i) => `n${i} !== undefined`).join(', ')}];`;
  const out = probe('main', `const ns = await import('data:text/javascript,' + encodeURIComponent(${JSON.stringify(module)})); return { got: ns.got, cjs: Object.keys(require('electron')) };`);
  assert.equal(out.error, undefined, out.error);
  for (const name of ELECTRON_MAIN) assert.ok(out.cjs.includes(name), `require('electron').${name}`);
  assert.deepEqual(out.got, ELECTRON_MAIN.map(() => true));
});

test('an `import` of `electron` has default and each key of `require(\'electron\')`, as Electron’s loader gives', () => {
  for (const kind of ['main', 'utility']) {
    const out = probe(kind, `const ns = await import('electron'); const sub = await import('electron/main'); return { esm: Object.keys(ns).sort(), cjs: Object.keys(require('electron')).sort(), same: ns.default === require('electron') && sub === ns };`);
    assert.equal(out.error, undefined, out.error);
    assert.deepEqual(out.esm, [...out.cjs, 'default'].sort(), kind);
    assert.equal(out.same, true, kind);
  }
});

test('a name Electron does not have still fails to link, as in Electron', () => {
  const out = probe('main', `try { await import('data:text/javascript,' + encodeURIComponent("import { NoSuchThing } from 'electron';")); return { linked: true }; } catch (e) { return { message: e.message }; }`);
  assert.match(out.message, /does not provide an export named 'NoSuchThing'/);
});

test('ClipboardItem: its types, its payloads as Blobs, a bookmark, the errors Electron throws', () => {
  const out = probe('main', `
    const { ClipboardItem } = require('electron');
    const item = new ClipboardItem({ 'text/plain': 'héllo', 'text/html': Promise.resolve(new Blob(['<b>x</b>'], { type: 'text/html' })), 'electron application/bookmark': { title: 'T', url: 'https://example.com/' } });
    const text = await item.getType('text/plain');
    const html = await item.getType('text/html');
    const errors = [];
    for (const make of [() => new ClipboardItem(), () => new ClipboardItem({}), () => new ClipboardItem({ 'text/plain': 3 }), () => new ClipboardItem({ 'electron application/bookmark': 'x' })]) {
      try { make(); errors.push(null); } catch (e) { errors.push(e.constructor.name); }
    }
    let missing = null;
    await item.getType('image/png').catch((e) => (missing = e.message));
    return { types: item.types, text: await text.text(), textType: text.type, html: await html.text(), bookmark: await item.getType('electron application/bookmark'), errors, missing };`);
  assert.equal(out.error, undefined, out.error);
  assert.deepEqual(out.types, ['text/plain', 'text/html', 'electron application/bookmark']);
  assert.equal(out.text, 'héllo');
  assert.equal(out.textType, 'text/plain');
  assert.equal(out.html, '<b>x</b>');
  assert.deepEqual(out.bookmark, { title: 'T', url: 'https://example.com/' });
  assert.deepEqual(out.errors, ['TypeError', 'TypeError', 'TypeError', 'TypeError']);
  assert.equal(out.missing, "The type 'image/png' was not found in the ClipboardItem");
});

test('clipboard.write(items) and clipboard.read() (Electron 44), beside read(format) and write(data) (≤ 43)', () => {
  const out = probe('main', `
    const { clipboard, ClipboardItem } = require('electron');
    const wrote = clipboard.write([new ClipboardItem({ 'text/plain': 'one', 'text/uri-list': 'file:///tmp/a\\r\\n' }), new ClipboardItem({ 'text/html': new Blob(['<i>two</i>']) })]);
    const isPromise = wrote instanceof Promise;
    await wrote;
    const items = await clipboard.read();
    const read = items[0];
    const payloads = {};
    for (const type of read.types) payloads[type] = await (await read.getType(type)).text();
    let rewrite = null;
    await clipboard.write([read]).catch((e) => (rewrite = e.constructor.name));
    let notItems = null;
    await clipboard.write([{ 'text/plain': 'x' }]).catch((e) => (notItems = e.message));
    const legacy = { text: clipboard.readText(), html: clipboard.readHTML(), plain: clipboard.read('text/plain'), has: clipboard.has('text/html') };
    clipboard.write({ text: 'three', html: '<u>3</u>' });
    legacy.after = [clipboard.readText(), clipboard.readHTML()];
    await clipboard.write([new ClipboardItem({ 'text/rtf': '{\\\\rtf1}' })]);
    const replaced = (await clipboard.read())[0].types;
    clipboard.clear();
    return { isPromise, count: items.length, payloads, rewrite, notItems, legacy, replaced, empty: (await clipboard.read()).length };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.isPromise, true);
  assert.equal(out.count, 1);
  assert.deepEqual(out.payloads, { 'text/plain': 'one', 'text/html': '<i>two</i>', 'text/uri-list': 'file:///tmp/a\r\n' });
  assert.equal(out.rewrite, 'TypeError');
  assert.equal(out.notItems, 'clipboard.write expects an array of ClipboardItem');
  assert.deepEqual(out.legacy, { text: 'one', html: '<i>two</i>', plain: 'one', has: true, after: ['three', '<u>3</u>'] });
  // (A write replaces the whole clipboard: the plain text and the HTML of before are gone.)
  assert.deepEqual(out.replaced, ['text/rtf']);
  assert.equal(out.empty, 0);
});

test('ServiceWorkerMain cannot be made by an app; sharedTexture says it is not supported', () => {
  const out = probe('main', `
    const { ServiceWorkerMain, sharedTexture } = require('electron');
    let construct = null;
    try { new ServiceWorkerMain(); } catch (e) { construct = e.constructor.name; }
    let imported = null;
    try { sharedTexture.importSharedTexture({}); } catch (e) { imported = e.message; }
    const sent = await sharedTexture.sendSharedTexture({}).then(() => 'resolved', (e) => e.message);
    return { construct, imported, sent };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.construct, 'TypeError');
  assert.match(out.imported, /sharedTexture is not supported/);
  assert.match(out.sent, /sharedTexture is not supported/);
});
