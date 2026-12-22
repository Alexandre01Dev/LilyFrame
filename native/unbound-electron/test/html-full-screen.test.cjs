'use strict';
// A page's full screen (the Fullscreen API) in the main process: the app asked first, the window told to fill the screen
// and to leave it, the page and the app told when it did, every way out. No window is loaded: what it would be told is
// noted, and what FrogLight would say is said by the test.
const test = require('node:test');
const assert = require('node:assert/strict');
const { probe } = require('./helpers.cjs');

const SETUP = `
  const { BrowserWindow, session } = require('electron');
  const win = new BrowserWindow({ show: false }), wc = win.webContents, log = [];
  win._command = (c) => { if (c.op === 'setFullScreen') log.push('window ' + c.flag); };
  win._toPage = (m) => { if (m.t === 'fullscreen') log.push('page ' + m.on); };
  for (const e of ['enter-html-full-screen', 'leave-html-full-screen']) { win.on(e, () => log.push('window ' + e)); wc.on(e, () => log.push('contents ' + e)); }
  const say = (ev, more) => win._windowEvent({ ev, ...more });
  const said = () => log.splice(0).join(', ');
  const out = [];`;
const ENTER = 'window enter-html-full-screen, contents enter-html-full-screen, page true';
const LEAVE = 'window leave-html-full-screen, contents leave-html-full-screen, page false';

test('a page fills the screen with its window, and gives it back', () => {
  const out = probe(`${SETUP}
    say('html-full-screen', { on: true }); out.push(said());
    say('enter-full-screen'); out.push(said());
    say('html-full-screen', { on: false }); out.push(said());
    say('leave-full-screen'); out.push(said());
    // Left by the window's own button.
    say('html-full-screen', { on: true }); say('enter-full-screen'); said(); say('leave-full-screen'); out.push(said());
    // Its page gone to another address.
    say('html-full-screen', { on: true }); say('enter-full-screen'); said(); wc.emit('did-navigate', {}, 'https://other.test/'); out.push(said());
    return out;`);
  assert.deepEqual(out, ['window true', ENTER, `window false, ${LEAVE}`, '', LEAVE, `window false, ${LEAVE}`]);
});

test('the user\'s own full screen stays when the page\'s ends', () => {
  const out = probe(`${SETUP}
    say('enter-full-screen'); out.push(said());
    say('html-full-screen', { on: true }); out.push(said());
    say('html-full-screen', { on: false }); out.push(said(), win.isFullScreen());
    return out;`);
  assert.deepEqual(out, ['', ENTER, LEAVE, true]);
});

test('the app is asked first, as for any permission', () => {
  const out = probe(`${SETUP}
    session.defaultSession.setPermissionRequestHandler((from, permission, answer) => { log.push(permission + ' ' + (from === wc)); answer(false); });
    say('html-full-screen', { on: true }); out.push(said());
    session.defaultSession.setPermissionRequestHandler((from, permission, answer) => answer(permission === 'fullscreen'));
    say('html-full-screen', { on: true }); out.push(said());
    // Given back before the window filled the screen: it does not stay full screen without a page.
    say('html-full-screen', { on: false }); out.push(said());
    return out;`);
  assert.deepEqual(out, ['fullscreen true, page false', 'window true', 'window false, page false']);
});

test('a window the system does not let fill the screen: the page is told no, not left waiting', () => {
  const out = probe(`process.env.UNBOUND_ELECTRON_FULL_SCREEN_WAIT = '60';
    ${SETUP}
    say('html-full-screen', { on: true }); out.push(said());
    await new Promise((r) => setTimeout(r, 200)); out.push(said(), win.isFullScreen());
    // One that does in time is told once.
    say('html-full-screen', { on: true }); say('enter-full-screen'); out.push(said());
    await new Promise((r) => setTimeout(r, 200)); out.push(said());
    return out;`);
  assert.deepEqual(out, ['window true', 'window false, page false', false, `window true, ${ENTER}`, '']);
});
