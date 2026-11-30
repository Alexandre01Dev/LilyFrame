#!/usr/bin/env node
'use strict';
// A stand-in for FrogLight (UNBOUND_ELECTRON_FROGLIGHT) that draws nothing: it speaks the window's end of the link as
// FrogLight does (lib/transport.cjs, lilyframe-host's electron.rs) and writes what it was told, one JSON line each, to
// the file FAKE_FROGLIGHT_LOG names. A `viewPage` command opens that page's link of its own, as FrogLight's ViewPages
// do; each page it opens, the window's included, then says it loaded (did-finish-load), was focused, and sends the
// main process `page-ready` with its id over IPC, so a test can see which link each message came on. A page host
// (`--view-out`, a view's page in a FrogLight of its own) is logged with its socket; told `viewRemote`, a window
// answers `view-remote-failed` when FAKE_FROGLIGHT_NO_REMOTE is set (a FrogLight that cannot show page hosts' frames),
// and for its first one only when FAKE_FROGLIGHT_FIRST_REMOTE_UNREACHABLE is (that page host could not be reached). A
// page host says `view-out-failed` once loaded when FAKE_FROGLIGHT_VIEW_OUT_FAILS is set (one that cannot draw for a
// window: no OpenGL).

const net = require('node:net');
const fs = require('node:fs');
const { frame, FrameReader, TO_WINDOW, FROM_WINDOW } = require('../../lib/transport.cjs');
const { codec } = require('../../lib/codec.cjs');

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const window = Number(arg('--electron-window'));
const endpoint = String(arg('--electron') || '');
const token = process.env.UNBOUND_ELECTRON_TOKEN || '';
const logFile = process.env.FAKE_FROGLIGHT_LOG;

function log(entry) {
  if (logFile) fs.appendFileSync(logFile, JSON.stringify({ pid: process.pid, window, ...entry }) + '\n');
}

log({ kind: 'spawn', site: arg('--site'), page: arg('--page'), size: arg('--size') || null, viewOut: arg('--view-out') || null, argv: process.argv.slice(2) });

/** A link to the main process, saying it is `id` (the window, or a view's page host), its frames to `onFrame`. */
function connect(id, onFrame) {
  const socket = endpoint.startsWith('tcp:')
    ? net.connect({ host: endpoint.split(':')[1], port: Number(endpoint.split(':')[2]) })
    : net.connect(endpoint.replace(/^unix:/, ''));
  const reader = new FrameReader();
  const send = (kind, value) => socket.write(frame(kind, typeof value === 'string' ? value : JSON.stringify(value)));
  socket.on('connect', () => send(FROM_WINDOW.HELLO, { token, window: id, pid: process.pid }));
  socket.on('data', (chunk) => {
    for (const [kind, body] of reader.push(chunk)) onFrame(kind, body.toString('utf8'), send);
  });
  socket.on('error', (e) => log({ kind: 'link-error', page: id, error: e.message }));
  return socket;
}

/** What a page does once its link is answered: loaded, focused, and its id said over IPC. */
function pageLoaded(id, send) {
  send(FROM_WINDOW.EVENT, { ev: 'did-finish-load' });
  send(FROM_WINDOW.EVENT, { ev: 'focus' });
  send(FROM_WINDOW.FROM_PAGE, { t: 'send', ch: 'page-ready', a: codec.encodeArgs([id]) });
}

/** The marks a test put in its preloads (`PRELOAD-MARK-<name>`): which preloads a page was given. */
const marks = (preload) => [...new Set(String(preload || '').match(/PRELOAD-MARK-[A-Za-z0-9]+/g) || [])];

const pages = new Map(); // view page id → socket
let remotesTold = 0;

function onWindowFrame(kind, text, send) {
  if (kind === TO_WINDOW.INIT) {
    const init = JSON.parse(text);
    log({ kind: 'init', page: window, marks: marks(init.preload), visualZoom: init.visualZoom, userAgent: init.userAgent });
    pageLoaded(window, send);
    if (arg('--view-out') && process.env.FAKE_FROGLIGHT_VIEW_OUT_FAILS) send(FROM_WINDOW.EVENT, { ev: 'view-out-failed', why: 'the renderer is not OpenGL' });
    return;
  }
  if (kind !== TO_WINDOW.COMMAND) return;
  const cmd = JSON.parse(text);
  log({ kind: 'command', cmd });
  if (cmd.op === 'destroy') process.exit(0);
  if (cmd.op === 'viewPage') {
    const id = Number(cmd.id);
    if (pages.has(id)) pages.get(id).destroy();
    const socket = connect(id, (k, t, s) => {
      if (k === TO_WINDOW.INIT) {
        log({ kind: 'init', page: id, marks: marks(JSON.parse(t).preload), userAgent: JSON.parse(t).userAgent });
        pageLoaded(id, s);
      } else if (k === TO_WINDOW.COMMAND) {
        log({ kind: 'page-command', page: id, cmd: JSON.parse(t) });
      }
    });
    socket.on('close', () => log({ kind: 'page-closed', page: id }));
    pages.set(id, socket);
  } else if (cmd.op === 'viewRemote') {
    remotesTold += 1;
    if (process.env.FAKE_FROGLIGHT_NO_REMOTE) send(FROM_WINDOW.EVENT, { ev: 'view-remote-failed', id: Number(cmd.id), window: true, why: 'no layer to show it on' });
    else if (process.env.FAKE_FROGLIGHT_FIRST_REMOTE_UNREACHABLE && remotesTold === 1) {
      send(FROM_WINDOW.EVENT, { ev: 'view-remote-failed', id: Number(cmd.id), window: false, why: 'connect: No such file or directory' });
    }
  } else if (cmd.op === 'viewPageDrop') {
    const socket = pages.get(Number(cmd.id));
    pages.delete(Number(cmd.id));
    if (socket) socket.end();
  }
}

const main = connect(window, onWindowFrame);
// (Its main process gone, or asked to end, so does it.)
main.on('close', () => process.exit(0));
process.on('SIGTERM', () => {
  log({ kind: 'killed' });
  process.exit(0);
});
