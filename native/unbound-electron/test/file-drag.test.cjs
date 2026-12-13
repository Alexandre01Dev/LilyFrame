'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
require('../lib/electron/app.cjs').app.on('window-all-closed', () => {});
const { BrowserWindow } = require('../lib/electron/windows.cjs');

test('an opt-in file drag belongs to one WebContents', () => {
  const win = new BrowserWindow({show:false});
  try {
    const commands = [];
    const events = [];
    win._command = cmd => commands.push(cmd);
    const wc = win.webContents;
    wc.on('file-drag',msg=>events.push(msg));
    wc.setAcceptFileDrops(true);
    wc.startDrag({file:'fixture.txt'});
    wc.cancelDrag();
    assert.throws(()=>wc.startDrag({}),TypeError);
    assert.deepEqual(commands,[
      {op:'acceptFiles',flag:true},
      {op:'dragFile',file:'fixture.txt'},
      {op:'dragFile',file:''},
    ]);
    const ev={ev:'file-drag',phase:'drop',x:20,y:10,paths:['fixture.txt']};
    win._windowEvent(ev);
    assert.deepEqual(events,[ev]);
  } finally {win.destroy();}
});
