'use strict';
// Menu and MenuItem. The application menu is each window's menu bar (desktop.rs draws it from the template, as
// Electron's `Menu.buildFromTemplate` takes it); a chosen item comes back as its id, and its `click` runs here.
//
// Every window is a process of its own, with a menu bar of its own on macOS: `setApplicationMenu` sends the menu to all
// of them (and to the windows still to come, in their INIT). The `quit` role is not the system's here: it is
// `app.quit()`, so that the app's `before-quit` and its windows' `close` run, as in Electron.
//
// Not supported yet (docs/electron-compat.md): `Menu.popup` (a context menu) shows nothing, only its events.

const { EventEmitter } = require('node:events');

const lazy = {
  get app() {
    return require('./app.cjs').app;
  },
  get windows() {
    return require('./windows.cjs');
  },
};

const byId = new Map(); // unbound id → MenuItem, of the menu bar's menu (what can be chosen)
let nextId = 1;
let applicationMenu; // undefined: Electron's default; null: none
let defaultMenu = null;

const TYPES = new Set(['normal', 'separator', 'submenu', 'checkbox', 'radio', 'header', 'palette']);

class MenuItem {
  constructor(options = {}) {
    if (options.submenu && !(options.submenu instanceof Menu)) options = { ...options, submenu: Menu.buildFromTemplate(options.submenu) };
    const type = options.type || (options.submenu ? 'submenu' : 'normal');
    if (!TYPES.has(type)) throw new Error(`Unknown menu item type: ${type}`);
    this.type = type;
    this.label = options.label != null ? String(options.label) : '';
    this.sublabel = options.sublabel != null ? String(options.sublabel) : '';
    this.toolTip = options.toolTip || '';
    this.role = options.role || undefined;
    this.accelerator = options.accelerator || undefined;
    this.icon = options.icon || undefined;
    this.enabled = options.enabled !== false;
    this.visible = options.visible !== false;
    this.checked = !!options.checked;
    this.acceleratorWorksWhenHidden = options.acceleratorWorksWhenHidden !== false;
    this.registerAccelerator = options.registerAccelerator !== false;
    this.sharingItem = options.sharingItem || {};
    this.submenu = options.submenu || null;
    this.id = options.id != null ? String(options.id) : undefined;
    this.before = options.before;
    this.after = options.after;
    this.beforeGroupContaining = options.beforeGroupContaining;
    this.afterGroupContaining = options.afterGroupContaining;
    this.commandId = nextId++;
    this.menu = null;
    this._click = typeof options.click === 'function' ? options.click : null;
    this._unboundId = `i${this.commandId}`;
  }

  get click() {
    return (event, focusedWindow, focusedWebContents) => this._run(event, focusedWindow, focusedWebContents);
  }
  set click(fn) {
    this._click = typeof fn === 'function' ? fn : null;
  }

  _run(event = {}, win = null, wc = null) {
    if (this.type === 'checkbox') this.checked = !this.checked;
    if (this.type === 'radio') {
      const siblings = this.menu ? this.menu.items : [];
      const i = siblings.indexOf(this);
      // (A radio group is the radio items next to each other.)
      let a = i;
      while (a > 0 && siblings[a - 1].type === 'radio') a--;
      let b = i;
      while (b < siblings.length - 1 && siblings[b + 1].type === 'radio') b++;
      for (let k = a; k <= b; k++) siblings[k].checked = k === i;
    }
    if (this.role && roleAction(this.role, win)) return;
    if (this._click) this._click(this, win || undefined, event);
    else if (wc && this.role) wc.emit('menu-role', this.role);
  }
}

/** What a role does that the window cannot (its own: the editing and zoom keys, Close Window, minimize…). */
function roleAction(role, win) {
  switch (String(role).toLowerCase()) {
    case 'quit':
      lazy.app.quit();
      return true;
    case 'reload':
    case 'forcereload':
      if (win) win.webContents.reload();
      return true;
    case 'toggledevtools':
      if (win) win.inspector.toggle();
      return true;
    // (macOS's menu bar does these itself; elsewhere their keys are heard for them: desktop.rs, `MenuKeys`.)
    case 'togglefullscreen':
      if (win) win.setFullScreen(!win.isFullScreen());
      return true;
    case 'close':
      if (win) win.close();
      return true;
    default:
      return false;
  }
}

class Menu extends EventEmitter {
  constructor() {
    super();
    this.items = [];
  }

  static buildFromTemplate(template) {
    if (!Array.isArray(template)) throw new TypeError('Invalid template for Menu: Menu template must be an array');
    const menu = new Menu();
    for (const entry of template) {
      if (entry instanceof MenuItem) menu.append(entry);
      else if (entry && typeof entry === 'object') menu.append(new MenuItem(entry));
      else throw new TypeError('Invalid template for MenuItem: must have at least one of label, role or type');
    }
    return menu;
  }

  static setApplicationMenu(menu) {
    if (menu !== null && !(menu instanceof Menu)) throw new TypeError('Invalid menu: expected a Menu or null');
    applicationMenu = menu;
    broadcast();
  }

  static getApplicationMenu() {
    if (applicationMenu === undefined) return defaultApplicationMenu();
    return applicationMenu;
  }

  static sendActionToFirstResponder() {}

  append(item) {
    this.insert(this.items.length, item);
  }
  insert(pos, item) {
    if (!(item instanceof MenuItem)) item = new MenuItem(item);
    item.menu = this;
    this.items.splice(pos, 0, item);
  }
  getMenuItemById(id) {
    for (const item of this.items) {
      if (item.id === id) return item;
      const found = item.submenu && item.submenu.getMenuItemById(id);
      if (found) return found;
    }
    return null;
  }
  popup(options = {}) {
    this.emit('menu-will-show', { preventDefault() {} });
    setImmediate(() => {
      this.emit('menu-will-close', { preventDefault() {} });
      if (typeof options.callback === 'function') options.callback();
    });
  }
  closePopup() {}

  /** The menu bar's template (desktop.rs's `parse_template`): every item with its id, the `quit` role made ours. */
  _template() {
    return this.items.filter((i) => i.visible).map((i) => serialize(i));
  }
}

function serialize(item) {
  const role = item.role ? String(item.role) : undefined;
  const lower = role && role.toLowerCase();
  // (Spelled out once, so that its items keep their ids from one sending of the menu to the next.)
  if (lower === 'appmenu' && !item.submenu) return serialize((item._expanded ||= new MenuItem({ label: lazy.app.getName(), submenu: appMenuTemplate() })));
  byId.set(item._unboundId, item);
  const out = {
    id: item._unboundId,
    type: item.type === 'header' || item.type === 'palette' ? 'normal' : item.type,
    label: item.label,
    enabled: item.enabled,
    checked: item.checked,
    registerAccelerator: item.registerAccelerator,
  };
  if (item.accelerator) out.accelerator = String(item.accelerator);
  if (role && lower !== 'quit' && lower !== 'reload' && lower !== 'forcereload' && lower !== 'toggledevtools') out.role = role;
  if (lower === 'quit') {
    out.label = item.label || `Quit ${lazy.app.getName()}`;
    out.accelerator = out.accelerator || 'CmdOrCtrl+Q';
  } else if (lower === 'reload' || lower === 'forcereload') {
    out.label = item.label || (lower === 'reload' ? 'Reload' : 'Force Reload');
    out.accelerator = out.accelerator || (lower === 'reload' ? 'CmdOrCtrl+R' : 'Shift+CmdOrCtrl+R');
  } else if (lower === 'toggledevtools') {
    out.label = item.label || 'Toggle Developer Tools';
    out.accelerator = out.accelerator || (process.platform === 'darwin' ? 'Alt+Command+I' : 'Ctrl+Shift+I');
  }
  if (item.submenu) {
    out.type = 'submenu';
    out.submenu = item.submenu._template();
  }
  return out;
}

function appMenuTemplate() {
  return [
    { role: 'about' },
    { type: 'separator' },
    { role: 'services' },
    { type: 'separator' },
    { role: 'hide' },
    { role: 'hideOthers' },
    { role: 'unhide' },
    { type: 'separator' },
    { role: 'quit' },
  ];
}

function defaultApplicationMenu() {
  if (!defaultMenu) {
    defaultMenu = Menu.buildFromTemplate([
      ...(process.platform === 'darwin' ? [{ role: 'appMenu' }] : []),
      { role: 'fileMenu', submenu: [process.platform === 'darwin' ? { role: 'close' } : { role: 'quit' }] },
      { role: 'editMenu' },
      {
        role: 'viewMenu',
        submenu: [
          { role: 'reload' },
          { role: 'forceReload' },
          { role: 'toggleDevTools' },
          { type: 'separator' },
          { role: 'resetZoom' },
          { role: 'zoomIn' },
          { role: 'zoomOut' },
          { type: 'separator' },
          { role: 'togglefullscreen' },
        ],
      },
      { role: 'windowMenu' },
      { role: 'help', submenu: [] },
    ]);
  }
  return defaultMenu;
}

function broadcast() {
  const menu = Menu.getApplicationMenu();
  // (Only the items of the menu shown can be chosen: those of a menu replaced are let go.)
  byId.clear();
  const template = menu ? menu._template() : [];
  for (const win of lazy.windows.BrowserWindow.getAllWindows()) win._command({ op: 'setApplicationMenu', template });
}

/** An item of the menu bar chosen in `win`. */
function dispatchClick(id, win) {
  const item = byId.get(id);
  if (!item) return;
  const event = { shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, triggeredByAccelerator: false };
  try {
    item._run(event, win, win ? win.webContents : null);
  } catch (e) {
    process.stderr.write(`unbound-electron: a menu item's click threw: ${e && e.stack ? e.stack : e}\n`);
  }
  // A checkbox or a radio item changed: the menu bars show it.
  if (item.type === 'checkbox' || item.type === 'radio') broadcast();
}

module.exports = { Menu, MenuItem, dispatchClick };
