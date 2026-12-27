'use strict';
// A page's files on Windows (lib/electron/protocol.cjs, `giveTo`): given to its window by the link before they are on the
// disk, written there a while later, and the window told.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { TO_WINDOW, WindowLink, FrameReader } = require('../lib/transport.cjs');
const P = require('../lib/electron/protocol.cjs');

const windows = { skip: process.platform !== 'win32' && 'Windows alone' };

/** A window's link whose socket keeps what is sent: `frames()`, each `[kind, body]`. */
function windowLink(takesFiles = true) {
  const sent = [];
  const socket = { on() {}, once() {}, cork() {}, uncork() {}, setNoDelay() {}, write: (bytes) => (sent.push(Buffer.from(bytes)), true), writableHighWaterMark: 0 };
  const link = new WindowLink(socket, new FrameReader());
  Object.assign(link, { takesFiles, widen() {}, frames: () => new FrameReader().push(Buffer.concat(sent.splice(0))) });
  return link;
}
const fileOf = (body) => {
  const length = body.readUInt32LE(4);
  return { number: body.readUInt32LE(0), path: body.toString('utf8', 8, 8 + length), text: body.toString('utf8', 8 + length) };
};
const later = (folder, name, text, more = {}) => P.spool(`https://site.example/${name}`, Buffer.from(text), { within: P.filesOf(folder), later: true, ...more });
const settled = () => new Promise((resolve) => setImmediate(() => setTimeout(resolve, 60)));

test('a file is given by the link, written later, and its windows told', windows, async (t) => {
  const folder = P.documentFolder();
  const file = later(folder, 'a.js', 'one()');
  assert.equal(fs.existsSync(file), false);
  assert.equal(P.isUnwritten(file), true);
  const link = windowLink();
  assert.deepEqual(P.giveTo(link, file), {});
  const [[kind, body]] = link.frames();
  assert.equal(kind, TO_WINDOW.FILE);
  const given = fileOf(body);
  assert.deepEqual({ path: given.path, text: given.text }, { path: file, text: 'one()' });
  await new Promise((resolve) => setTimeout(resolve, 4400));
  assert.equal(fs.readFileSync(file, 'utf8'), 'one()');
  assert.equal(P.isUnwritten(file), false);
  const [[told, files]] = link.frames();
  assert.equal(told, TO_WINDOW.WRITTEN);
  assert.deepEqual(JSON.parse(files.toString()), [[file, given.number]]);
  // (On the disk now: named alone.)
  assert.deepEqual(P.giveTo(link, file), {});
  assert.deepEqual(link.frames(), []);
  P.dropDocument(folder);
});

test('written at once for a window that takes none, or for who reads it there', windows, () => {
  const folder = P.documentFolder();
  const [one, two] = [later(folder, 'one.css', 'a{}'), later(folder, 'two.css', 'b{}')];
  const link = windowLink(false);
  assert.deepEqual(P.giveTo(link, one), {});
  assert.deepEqual(link.frames(), []);
  P.writeNow(two);
  assert.deepEqual([one, two].map((f) => fs.readFileSync(f, 'utf8')), ['a{}', 'b{}']);
  P.dropDocument(folder);
});

test('a file that may stay on no disk never is; a page gone leaves none', windows, async () => {
  const folder = P.documentFolder();
  const secret = later(folder, 'secret.js', 'private()', { nameless: true });
  const link = windowLink();
  assert.deepEqual(P.giveTo(link, secret), {});
  assert.equal(fileOf(link.frames()[0][1]).text, 'private()');
  assert.equal(P.isUnwritten(secret), false);
  const gone = later(folder, 'gone.js', 'gone()');
  P.dropDocument(folder);
  assert.equal(P.isUnwritten(gone), false);
  await new Promise((resolve) => setTimeout(resolve, 4400));
  await settled();
  assert.deepEqual([secret, gone, folder].map((f) => fs.existsSync(f)), [false, false, false]);
  assert.deepEqual(link.frames(), []);
});
