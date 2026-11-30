'use strict';
// BrowserWindow's bounds setters and Electron's `animate` argument: setBounds(bounds, true), setSize(w, h, true),
// setPosition(x, y, true) and their content twins tell FrogLight to glide to the new frame (AppKit's
// setFrame:display:animate: on macOS); without the argument, or with a false one, the command says nothing of it.
const test = require('node:test');
const assert = require('node:assert/strict');

test('BrowserWindow: the bounds setters carry animate only when asked for', () => {
  const { BrowserWindow } = require('../lib/electron/windows.cjs');
  const sent = [];
  const win = new BrowserWindow({ show: false, width: 640, height: 400 });
  try {
    win._link = { sendJson: (kind, value) => sent.push(value) };
    win.setBounds({ x: 200, y: 160, width: 900, height: 560 }, true);
    win.setBounds({ x: 10, y: 20 });
    win.setBounds({ width: 300 }, false);
    win.setSize(700, 500, true);
    win.setContentSize(710, 510, true);
    win.setPosition(40, 50, true);
    win.setContentBounds({ x: 1, y: 2, width: 800, height: 600 }, true);
    win.setSize(320, 240);
    win.setPosition(5, 6);
    assert.deepEqual(sent, [
      { op: 'setBounds', x: 200, y: 160, width: 900, height: 560, animate: true },
      { op: 'setBounds', x: 10, y: 20 },
      { op: 'setBounds', width: 300 },
      { op: 'setBounds', width: 700, height: 500, animate: true },
      { op: 'setBounds', width: 710, height: 510, animate: true },
      { op: 'setBounds', x: 40, y: 50, animate: true },
      { op: 'setBounds', x: 1, y: 2, width: 800, height: 600, animate: true },
      { op: 'setBounds', width: 320, height: 240 },
      { op: 'setBounds', x: 5, y: 6 },
    ]);
    // What the getters say is the frame asked for, animated or not.
    assert.deepEqual(win.getBounds(), { x: 5, y: 6, width: 320, height: 240 });
    win._link = null;
  } finally {
    win.destroy();
  }
});
