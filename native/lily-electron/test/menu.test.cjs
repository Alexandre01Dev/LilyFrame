'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { Menu, MenuItem, dispatchClick } = require('../lib/electron/menu.cjs');
const { app } = require('../lib/electron/app.cjs');

test('with no menu set, the default is Electron’s (this test runs first)', () => {
  const m = Menu.getApplicationMenu();
  assert.ok(m instanceof Menu);
  Menu.setApplicationMenu(null);
  assert.equal(Menu.getApplicationMenu(), null);
});

test('a template becomes the menu bar’s, each item with an id', () => {
  const clicked = [];
  const menu = Menu.buildFromTemplate([
    { label: 'File', submenu: [{ label: 'New', accelerator: 'CmdOrCtrl+N', click: () => clicked.push('new') }, { type: 'separator' }, { label: 'Hidden', visible: false }] },
    { role: 'editMenu' },
  ]);
  const t = menu._template();
  assert.equal(t.length, 2);
  assert.equal(t[0].label, 'File');
  assert.equal(t[0].type, 'submenu');
  assert.equal(t[0].submenu.length, 2, 'an item that is not visible is left out');
  assert.equal(t[0].submenu[0].accelerator, 'CmdOrCtrl+N');
  assert.match(t[0].submenu[0].id, /^i\d+$/);
  assert.equal(t[1].role, 'editMenu');
});

test('the quit role is the main process’s app.quit, not the system’s', () => {
  const menu = Menu.buildFromTemplate([{ role: 'appMenu' }, { label: 'File', submenu: [{ role: 'quit' }] }]);
  Menu.setApplicationMenu(menu);
  const t = menu._template();
  // appMenu without a submenu is spelled out (once: its ids stay), its Quit ours.
  assert.deepEqual(menu._template(), t);
  const appMenu = t[0];
  assert.equal(appMenu.label, app.getName());
  const quit = appMenu.submenu.find((i) => /^Quit/.test(i.label));
  assert.ok(quit, 'appMenu has a Quit item');
  assert.equal(quit.role, undefined);
  assert.equal(quit.accelerator, 'CmdOrCtrl+Q');
  assert.equal(t[1].submenu[0].role, undefined);
  let quits = 0;
  const original = app.quit;
  app.quit = () => quits++;
  try {
    dispatchClick(quit.id, null);
    assert.equal(quits, 1);
  } finally {
    app.quit = original;
    Menu.setApplicationMenu(null);
  }
});

test('a chosen item runs its click; a checkbox and a radio group change', () => {
  const calls = [];
  const menu = Menu.buildFromTemplate([
    {
      label: 'View',
      submenu: [
        { label: 'Wrap', type: 'checkbox', checked: false, click: (item) => calls.push(['wrap', item.checked]) },
        { label: 'Small', type: 'radio', checked: true },
        { label: 'Large', type: 'radio', click: () => calls.push(['large']) },
      ],
    },
  ]);
  Menu.setApplicationMenu(menu);
  try {
    const ids = menu._template()[0].submenu.map((i) => i.id);
    dispatchClick(ids[0], null);
    assert.deepEqual(calls, [['wrap', true]]);
    dispatchClick(ids[2], null);
    const [, small, large] = menu.items[0].submenu.items;
    assert.equal(small.checked, false);
    assert.equal(large.checked, true);
    // An id of a menu no longer shown is nothing.
    Menu.setApplicationMenu(Menu.buildFromTemplate([{ label: 'Other' }]));
    dispatchClick(ids[0], null);
    assert.equal(calls.length, 2);
  } finally {
    Menu.setApplicationMenu(null);
  }
});

test('MenuItem and Menu as an app builds them by hand', () => {
  const menu = new Menu();
  menu.append(new MenuItem({ label: 'A', id: 'a' }));
  menu.insert(0, new MenuItem({ label: 'B', submenu: [{ label: 'C', id: 'c' }] }));
  assert.equal(menu.items[0].label, 'B');
  assert.equal(menu.getMenuItemById('c').label, 'C');
  assert.equal(menu.getMenuItemById('a').menu, menu);
  assert.throws(() => new MenuItem({ type: 'nope' }), /Unknown menu item type/);
  assert.throws(() => Menu.buildFromTemplate({}), /must be an array/);
});
