'use strict';
// A window's inspector (LilyFrame's docs/inspector.md), as Electron's DevTools: `webContents.openDevTools()` and the
// rest, the menu's `toggleDevTools`, and F12 when the window asks for it. It is one panel per window, its FrogLight's;
// the pages of the window's WebContentsViews each run in a FrogLight of their own, and the panel shows one of them at a
// time: that page's FrogLight opens an endpoint for the panel alone (a loopback address with a token), says it here over
// its private link, and this process tells the window. The address is on no command line and in no page's reach.
//
// Beside Electron's API, `win.inspector` lets an app say which pages the panel lists (a browser's tabs):
//   win.inspector.provide({
//     pages: () => [{ webContents, title }],  // in the list's order
//     current: () => webContents,             // the one shown
//     select: (webContents) => {},            // the user chose another in the list
//     insets: () => ({ top, right, bottom, left }), // what the window keeps around its pages: the panel docks within
//     changed: ({ open, side, size }) => {},  // the panel opened, closed, moved or resized
//     watch: (on) => {},                      // the Performance panel shows the program's own figures, or no more
//   });
//   win.inspector.refresh();                  // something of it changed
//   win.inspector.toggle({ view: 'performance' }); // opened there; closed when it shows it already
//   win.inspector.figures({ rows, reserved, graphics, cpu, processes }); // the program's, while they are watched
//   await win.inspector.processes();          // on Windows, every process and its memory (processes.cjs)

const { Processes } = require('./processes.cjs');

/** `webPreferences.devTools`: `true` gives the window its keys (F12), `false` no inspector; else the program opens it. */
function access(win) {
  const said = win._prefs && win._prefs.devTools;
  if (said === false) return 'off';
  // (A page host's own window is never seen: the keys are those of the window its view is in.)
  return said === true && !win._pageHost ? 'keys' : 'program';
}

/** The window whose panel shows `win`'s page: the window its view is in for a page host. */
const shownBy = (win) => (win._pageHost ? win._hostWindow : win);

class Inspector {
  constructor(win) {
    this._win = win;
    this._provider = {};
    this._sent = '';
    this._due = false;
    this._served = null; // the link of the page whose endpoint was asked for
    this._chosen = 0; // the page shown when no provider says it
    this._heard = new WeakSet();
    this._processes = null;
    this.watched = false;
    this.open = false;
    this.side = 'right';
    this.size = 0;
    this.page = 0;
  }

  provide(provider) {
    this._provider = provider || {};
    this.refresh();
  }

  /** What the panel lists said again once this turn is over, when it is open or its keys may open it. */
  refresh() {
    if (this._due || this._win._destroyed || !(this.open || access(this._win) === 'keys')) return;
    this._due = true;
    setImmediate(() => {
      this._due = false;
      this._tell();
    });
  }

  /** The window's pages: { id, title, url, win }, the window's own (id 0) first when it has one and no provider. */
  _pages() {
    const of = (wc, title) => ({ id: wc._win._pageHost ? wc._win.id : 0, title: String(title || wc.getTitle() || ''), url: wc.getURL(), win: wc._win });
    const alive = (wc) => wc && !wc.isDestroyed() && wc._win;
    if (this._provider.pages) return this._provider.pages().filter((p) => alive(p.webContents)).map((p) => of(p.webContents, p.title));
    const views = [...this._win._hosted].filter((h) => h._remote && !h._destroyed).map((h) => of(h.webContents));
    if (!views.length) return [];
    return this._win._viewsOnly ? views : [of(this._win.webContents), ...views];
  }

  _current(pages) {
    const wc = this._provider.current && this._provider.current();
    const id = wc && wc._win ? (wc._win._pageHost ? wc._win.id : 0) : this._chosen;
    return pages.some((p) => p.id === id) ? id : pages.length ? pages[0].id : 0;
  }

  _tell() {
    const win = this._win;
    if (win._destroyed) return;
    const pages = this._pages();
    for (const p of pages) this._follow(p.win.webContents);
    const page = this._current(pages);
    const insets = this._provider.insets ? this._provider.insets() : undefined;
    const command = { op: 'inspectorPages', pages: pages.map(({ id, title, url }) => ({ id, title: title.slice(0, 200), url: url.slice(0, 2000) })), current: page, insets };
    const text = JSON.stringify(command);
    // (Nothing to list, and nothing listed before: the window has its one page.)
    if (text !== this._sent && (pages.length || this._sent)) {
      this._sent = text;
      win._command(command);
    }
    if (page !== this.page && this.open) this._moved(page);
    this.page = page;
    if (this.open) this._serve();
  }

  /** The panel went from a page to another: the first one's DevTools closed, the other's opened. */
  _moved(page) {
    const wc = (id) => (id === 0 ? this._win.webContents : (this._pages().find((p) => p.id === id) || { win: {} }).win.webContents);
    const [from, to] = [wc(this.page), wc(page)];
    if (from) from.emit('devtools-closed');
    if (to) to.emit('devtools-opened');
  }

  _follow(wc) {
    if (this._heard.has(wc)) return;
    this._heard.add(wc);
    for (const event of ['page-title-updated', 'did-navigate', 'did-navigate-in-page', 'destroyed']) wc.on(event, () => this.refresh());
  }

  /**
   * The page shown, when it runs in a FrogLight of its own, asked for its endpoint: once for each link to it, and again
   * when it is shown again (its panel gone, it stopped serving), were it after a page with no FrogLight, a blank tab.
   */
  _serve() {
    const host = [...this._win._hosted].find((h) => h.id === this.page);
    const link = (host && host._remote && host._link) || null;
    if (link === this._served) return;
    this._served = link;
    if (link) host._command({ op: 'inspectorServe' });
  }

  show(wc, options) {
    if (access(this._win) === 'off' || access(wc._win) === 'off') return;
    this._chosen = wc._win._pageHost ? wc._win.id : 0;
    this._tell();
    const mode = options && options.mode;
    const side = { right: 'right', left: 'right', bottom: 'bottom', undocked: 'window', detach: 'window' }[mode];
    this._win._command({ op: 'openDevTools', ...(side ? { side } : {}) });
  }

  /**
   * The window's own key or menu: closed when it is open, whatever page it shows; else opened on the current one. With a
   * `view` (one of its panels), it goes there, and closes when it was there.
   */
  toggle({ view } = {}) {
    if (this.open && (!view || (view === 'performance' && this.watched))) {
      this.hide();
      return;
    }
    this._tell();
    this._win._command({ op: 'openDevTools', ...(view ? { view } : {}) });
  }

  /** The program's figures, for the Performance panel. */
  figures(figures) {
    if (this.open && this.watched) this._win._command({ op: 'inspectorFigures', figures });
  }

  /** On Windows, every process of the machine and its memory: read while the figures are watched. */
  async processes() {
    if (process.platform !== 'win32') return [];
    if (!this._processes) this._processes = new Processes(() => require('../froglight.cjs').froglightPath());
    return this._processes.look();
  }

  _watch(on) {
    if (this.watched === on) return;
    this.watched = on;
    if (!on && this._processes) this._processes.close();
    if (!on) this._processes = null;
    if (this._provider.watch) this._provider.watch(on);
  }

  hide() {
    this._win._command({ op: 'closeDevTools' });
  }

  shows(wc) {
    return this.open && this.page === (wc._win._pageHost ? wc._win.id : 0);
  }

  /** What the window says of its panel (`inspector`, `inspector-watch`), or the user chose in its list (`inspector-select`). */
  _event(msg) {
    if (msg.ev === 'inspector-select') {
      const chosen = this._pages().find((p) => p.id === Number(msg.id));
      if (!chosen) return;
      this._chosen = chosen.id;
      if (this._provider.select) this._provider.select(chosen.win.webContents);
      this.refresh();
      return;
    }
    if (msg.ev === 'inspector-watch') {
      this._watch(msg.on === true && this.open);
      return;
    }
    const was = this.open;
    this.open = msg.open === true;
    if (!this.open) this._watch(false);
    this.side = String(msg.side);
    this.size = Number(msg.size) || 0;
    if (!this.open) this._served = null;
    if (was !== this.open) {
      const page = this._pages().find((p) => p.id === this.page);
      (page ? page.win : this._win).webContents.emit(this.open ? 'devtools-opened' : 'devtools-closed');
    }
    if (this.open) this._tell();
    if (this._provider.changed) this._provider.changed({ open: this.open, side: this.side, size: this.size });
  }

  /** The window's FrogLight started again: its panel is closed, and it was told nothing. */
  _restarted() {
    this._sent = '';
    this._served = null;
    if (this.open) this._event({ ev: 'inspector', open: false, side: this.side, size: 0 });
    this.refresh();
  }
}

/** `win.inspector`: made when first asked for. */
function inspector(win) {
  if (!win._inspector) win._inspector = new Inspector(win);
  return win._inspector;
}

// What windows.cjs calls.

/** `win` (or a page host) is linked to its FrogLight, a new one at each navigation. */
function attached(win) {
  if (!win._pageHost) {
    if (win._inspector || access(win) === 'keys') inspector(win)._restarted();
    return;
  }
  const into = win._hostWindow;
  if (into && into._inspector && into._inspector.open) into._inspector._tell();
}

/** An event of `win`'s FrogLight about the inspector. */
function event(win, msg) {
  if (msg.ev !== 'inspector-endpoint') {
    inspector(win)._event(msg);
    return;
  }
  // (Its page's endpoint: told to the window that asked for it, no other.)
  const into = win._hostWindow;
  const panel = into && into._inspector;
  if (panel && panel.open && panel.page === win.id && panel._served === win._link) into._command({ op: 'inspectorConnect', id: win.id, url: String(msg.url) });
}

/** The views of `win` changed. */
function changed(win) {
  if (win._inspector || access(win) === 'keys') inspector(win).refresh();
}

// webContents' own.
const panelOf = (wc) => {
  const win = wc._win && shownBy(wc._win);
  return win && !win._destroyed ? inspector(win) : null;
};
const open = (wc, options) => {
  const panel = panelOf(wc);
  if (panel) panel.show(wc, options);
};
const opened = (wc) => {
  const win = wc._win && shownBy(wc._win);
  return !!(win && win._inspector && win._inspector.shows(wc));
};
const close = (wc) => {
  if (opened(wc)) panelOf(wc).hide();
};
const toggle = (wc) => (opened(wc) ? close(wc) : open(wc));

module.exports = { access, inspector, attached, event, changed, open, close, opened, toggle };
