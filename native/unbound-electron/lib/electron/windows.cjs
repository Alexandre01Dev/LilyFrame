'use strict';
// BrowserWindow and WebContents: each window is a FrogLight process, started by its first `loadURL` / `loadFile` and
// linked to this process (transport.cjs). Its state is kept here (what the getters answer at once, as Electron's do);
// what changes it is sent to the window as a command, and what happens to the window (the user's close, a resize, focus,
// the menu) comes back as an event.
//
// Not as in Electron (docs/electron-compat.md): a navigation (a second load, `reload`) starts the window's FrogLight
// again; only `file:` pages and pages of a custom scheme whose handler answers with a file are loaded; there are no
// child windows (`window.open` is refused through `setWindowOpenHandler`'s default).

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL, fileURLToPath } = require('node:url');
const { EventEmitter } = require('node:events');
const { codec } = require('../codec.cjs');
const { Server, TO_WINDOW, FROM_WINDOW } = require('../transport.cjs');
const { spawnWindow, extraArgs } = require('../froglight.cjs');
const { buildPreload } = require('../preload.cjs');
const { NodePreload, nodePreloads } = require('../node-preload.cjs');
const { mayKeep } = require('./compile-cache.cjs');
const { Early } = require('./early.cjs');
// (Loaded with the first page from the web: a local app's window needs none of Node's HTTP.)
const network = () => require('./network.cjs');
const { DomStorage } = require('./dom-storage.cjs');
const { IpcMain, ipcMain } = require('./ipc.cjs');
const ports = require('./ports.cjs');
const versions = require('./versions.cjs');
const titleBar = require('./title-bar.cjs');
const devtools = require('./devtools.cjs');
const { inputsOf } = require('./input-events.cjs');

const lazy = {
  get app() {
    return require('./app.cjs').app;
  },
  get menu() {
    return require('./menu.cjs');
  },
  get protocol() {
    return require('./protocol.cjs');
  },
  get system() {
    return require('./system.cjs');
  },
};

/**
 * The option that makes a BrowserWindow the page host of a WebContentsView (viewWebContents): it holds the view's page
 * in a FrogLight window of its own, never shown, and is none of the app's windows (getAllWindows, the app's quit).
 */
const PAGE_HOST = Symbol('the page host of a WebContentsView');

/**
 * Whether a WebContentsView's page runs in its page host's FrogLight for its webContents' whole life, its frames shown
 * by the window its view is in (FrogLight's view_out.rs and view_surface.rs: a surface both processes share), as
 * Chromium keeps a renderer per webContents. macOS and Windows; elsewhere, or with UNBOUND_ELECTRON_VIEWS=inprocess, the
 * page is drawn in its window's FrogLight and starts again when its view moves (docs/electron-compat.md, "Windows").
 */
function remoteViews() {
  if (process.env.UNBOUND_ELECTRON_VIEWS === 'inprocess') return false;
  return process.platform === 'darwin' || (process.platform === 'win32' && !switchedOff('processus'));
}

/**
 * Whether the page `resolved` is one a page host runs. On Windows a page of the web alone: a page of the app's own (a menu,
 * a new tab) is small and never busy, and a process for it is some 65 MB there and a tenth of a second before it shows.
 */
function hostedApart(resolved) {
  return remoteViews() && (process.platform !== 'win32' || !!resolved.network);
}

/** Whether FROGLIGHT_SWITCHES' file (lilyframe-host's switches.rs) puts `name` off now: `processus off`, a line of it. */
function switchedOff(name) {
  const file = process.env.FROGLIGHT_SWITCHES;
  if (!file) return false;
  try {
    const said = fs.readFileSync(file, 'utf8').split('\n').map((line) => line.replace(/#.*/, '').trim().toLowerCase().split(/[\s=:]+/));
    return said.filter(([what]) => what === name).pop()?.[1] === 'off';
  } catch {
    return false;
  }
}

/** The arguments a page host's FrogLight is given for debugging (UNBOUND_ELECTRON_VIEW_ARGS, a JSON array). */
function viewArgs() {
  const value = process.env.UNBOUND_ELECTRON_VIEW_ARGS || '';
  if (!value) return [];
  try {
    const list = JSON.parse(value);
    if (Array.isArray(list) && list.every((a) => typeof a === 'string')) return list;
  } catch {}
  throw new Error('UNBOUND_ELECTRON_VIEW_ARGS: not a JSON array of strings');
}

/**
 * What a view's page drawn in its window (`viewPage`) is given beside its site, where a page host's FrogLight has it by its
 * arguments and its environment: the page's native Froglet logic granted (`--grant froglet-native`, viewArgs; no other name),
 * and a clear canvas (FROG_WINDOW_EFFECT=transparent). Read in the turn that asks for the page; never a page of the web's.
 */
function viewGiven() {
  const args = viewArgs();
  const granted = args.some((name, at) => args[at - 1] === '--grant' && name.split(',').includes('froglet-native'));
  return { ...(granted ? { grant: ['froglet-native'] } : {}), ...(process.env.FROG_WINDOW_EFFECT === 'transparent' ? { clear: true } : {}) };
}

/** Whether a page host started ahead was given the flags and the arguments a page host is given now. */
const sameStart = (ahead) => ahead.jsFlags === lazy.app.commandLine.getSwitchValue('js-flags') && ahead.own === viewArgs().join('\0');

/**
 * Chromium's key for a page's zoom (HostZoomMap: the host, or the whole address of a page without one), the zoom keys
 * zooming every page of the session with the same key.
 */
function zoomKey(url) {
  try {
    const u = new URL(String(url));
    return u.host || u.href;
  } catch {
    return '';
  }
}

/** How long a window may take to fill the screen for its page (AppKit's own animation takes 0.7 s). */
const FULL_SCREEN_WAIT = Number(process.env.UNBOUND_ELECTRON_FULL_SCREEN_WAIT) || 5000;

let server = null;
let serving = null; // what it resolved to, once it listens
/**
 * The link's server, listening. (One promise for all: two windows loading in the same turn both wait for it to listen;
 * the second one was given it before, its address not known yet, and its FrogLight could not connect.)
 */
function ensureServer() {
  if (!server) {
    server = new Server(onWindow).listen();
    server.then((s) => (serving = s), () => {});
  }
  return server;
}

const windows = new Map(); // id → BrowserWindow
let colorScheme = 'system'; // nativeTheme.themeSource, the pages' prefers-color-scheme
/** The theme of every page, open or to come: 'light', 'dark' or the system's. */
function setColorScheme(scheme) {
  colorScheme = scheme;
  for (const win of [...windows.values(), ...pageHosts]) win._command({ op: 'setColorScheme', scheme });
}
const contents = new Map(); // id → WebContents
let nextWindowId = 1;
let nextContentsId = 1;
let focusedWindow = null;
let takePrepared = null;

async function prepareWindow(site) {
  if (process.env.UNBOUND_ELECTRON_SITE) return;
  // Input probes can exercise the same launch. Options that might change
  // the site, window, size or renderer keep the normal spawn path.
  const args = extraArgs();
  if (args.length % 2 || args.some((a, i) => i % 2 === 0 &&
      !['--wait', '--type-text', '--chord', '--exit-after'].includes(a))) return;
  const { endpoint, token } = await ensureServer();
  if (nextWindowId !== 1 || takePrepared) return;
  takePrepared = require('../prepare.cjs').reserve(spawnWindow, { site, endpoint, token, id: 1 });
}

function onWindow(link, hello) {
  // (A WebContentsView's page host is none of the app's windows, but its FrogLight connects as theirs do.)
  const id = Number(hello.window);
  const win = windows.get(id) || [...pageHosts].find((w) => w.id === id);
  if (!win || win._link || win.isDestroyed()) {
    link.close();
    return;
  }
  win._attach(link, hello);
}

/** An event the listeners may cancel (`preventDefault`). */
function cancelable(extra) {
  const e = {
    defaultPrevented: false,
    preventDefault() {
      e.defaultPrevented = true;
    },
    ...extra,
  };
  return e;
}

/**
 * An event of the browser's own (a navigation's, a load's), emitted as Electron's native code emits it: through
 * node::MakeCallback (shell/common/gin_helper/event_emitter_caller.cc, CallMethodWithArgs), so a listener that throws is
 * an uncaught exception, said as any other (bin/unbound-electron.js, or the app's own `uncaughtException` listener), and
 * the navigation goes on, as Chromium's goes on whatever the main process's listeners do. Returns what emit returns,
 * false when a listener threw (CallMethodWithArgs's "did not handle the event").
 */
function emitNative(target, name, ...args) {
  try {
    return target.emit(name, ...args);
  } catch (e) {
    process.nextTick(() => {
      throw e;
    });
    return false;
  }
}

const DEFAULT_SIZE = { width: 800, height: 600 };

// ---------------------------------------------------------------------------------------------------------------
// WebContents
// ---------------------------------------------------------------------------------------------------------------

/** How long a page that is left may still answer what it was asked, in ms. */
const LAST_ANSWERS = 100;
/** How long the process of one that listens to its last events has to come to them and through them, in ms; its scripts have
 *  500 of these (LAST_EVENTS in lilyframe-host's electron.rs). Nothing waits for it but its window's `closed`. (On a machine
 *  at a load of 110 it came to them 3 to 548 ms later, the longest when it was left as soon as it was loaded, its first
 *  frame not drawn yet; Chromium 152 lets a page's `pagehide` run for ten seconds and more.) */
const LAST_EVENTS = 1000;
/** What a page's requests that outlive it (`keepalive`) may have under way: 64 KiB of bodies for each of its documents, as
 *  its bridge counts them (07-window.js), and 256 of them (of a thousand beacons asked at once in Chromium 152, some 350
 *  went out); how long after it they are waited for, in ms (30 s in Chromium 152, to a server that never answers), and how
 *  much of an answer nobody reads is taken, for its connection to serve again. */
const KEPT_ALIVE = { bytes: 65536, requests: 256, after: 30000, unread: 65536 };
/**
 * The page of a window's link, as it is known here while its window may already show another: what it asks for that
 * outlives it is judged by this alone (protocol.cjs's `context.page`), its session its contents'.
 */
class Page {
  constructor(wc, processId) {
    this.url = wc._url;
    this._referrerPolicy = wc._referrerPolicy;
    this._policies = wc._policies;
    this.processId = processId;
    /** Whether it listens to one of its last events. */
    this.hears = false;
    /** Its iframes, once it was left; until then its contents'. */
    this.frames = null;
    /** Its main frame as it was (`leftFrame`), once it was left. */
    this.left = null;
    this._under = new Map();
    /** What stops each of them. */
    this._stops = new Set();
  }
  /** It was left, its main frame `frame` as it was: what it still waits for has its time. */
  leave(frame, frames) {
    this.left = frame;
    this.frames ||= frames;
    setTimeout(() => this._stops.forEach((stop) => stop.abort()), KEPT_ALIVE.after).unref();
  }
  /** The room of a request of its document `of` (an iframe's routing id, or what stands for one) of a body of `size`
   *  bytes, which `stop` stops, given back by what is returned; null when there is none. */
  room(of, size, stop) {
    const under = this._under.get(of) || 0;
    if (under + size > KEPT_ALIVE.bytes || this._stops.size >= KEPT_ALIVE.requests) return null;
    this._under.set(of, under + size);
    this._stops.add(stop);
    return () => {
      this._under.set(of, this._under.get(of) - size);
      this._stops.delete(stop);
    };
  }
}
/** The questions `asked` of a page that is gone (id to { resolve, reject }), refused in Electron's words. */
function refuseAll(asked) {
  for (const p of asked.values()) p.reject(new Error('Render frame was disposed before the request completed'));
  asked.clear();
}
/** The main frame of a page that was left, for what it still says: its address and its process as they were, no way to it. */
function leftFrame({ url, processId }, id) {
  return { url, origin: frameOrigin(url), name: '', parent: null, top: null, frames: [], framesInSubtree: [], routingId: -1, frameTreeNodeId: id, processId, osProcessId: processId, detached: true, isDestroyed: () => true, send() {}, postMessage() {} };
}

class WebContents extends EventEmitter {
  constructor(win, prefs) {
    super();
    this.id = nextContentsId++;
    this._win = win;
    this._prefs = prefs || {};
    this._throttled = this._prefs.backgroundThrottling;
    this._url = '';
    this._title = '';
    this._loading = false;
    this._destroyed = false;
    this._crashed = false; // its page failed (`_rendererGone`), and none was loaded since
    this._zoomLevel = typeof this._prefs.zoomFactor === 'number' && this._prefs.zoomFactor > 0 ? Math.log(this._prefs.zoomFactor) / Math.log(1.2) : 0;
    // The pinch's magnification (Chromium's visual zoom): off in Electron until setVisualZoomLevelLimits allows it.
    this._visualZoom = false;
    this._execs = new Map();
    this._nextExec = 1;
    // Its pages' sessionStorage, by origin: the window's for as long as it lives.
    this._sessionStorage = new DomStorage();
    // How much of its address its page lets go with what it asks for: by its answer's Referrer-Policy, and by its own
    // `<meta name=referrer>` ('': it says nothing).
    this._referrerPolicy = '';
    this._pagePolicy = '';
    this._windowOpenHandler = null;
    this._audioMuted = false;
    this._audible = false; // one of its page's sounds is heard
    this._userAgent = null; // (its session's until it is set)
    this.ipc = new IpcMain();
    this.session = lazy.protocol.sessionNamed(this._prefs);
    this.hostWebContents = null;
    this.devToolsWebContents = null;
    this.debugger = {
      attach() {},
      detach() {},
      isAttached: () => false,
      sendCommand: () => Promise.reject(new Error('unbound-electron: no debugger')),
      on() {},
      once() {},
      removeListener() {},
    };
    const self = this;
    this.mainFrame = {
      get url() {
        return self._url;
      },
      get name() {
        return '';
      },
      get origin() {
        return frameOrigin(self._url);
      },
      parent: null,
      get top() {
        return self.mainFrame;
      },
      // (Its iframes, as the window's page loads them: subframe(); every frame of the page is in its process, as in
      // Chromium without site isolation.)
      get frames() {
        return self._subframes.filter((f) => f.parent === self.mainFrame);
      },
      get framesInSubtree() {
        return [self.mainFrame, ...self._subframes];
      },
      // (The page's main frame: its WebContents's id names it, in webFrameMain.fromId(processId, routingId) too.)
      routingId: this.id,
      frameTreeNodeId: this.id,
      frameToken: require('node:crypto').randomUUID(),
      get processId() {
        return self.getProcessId();
      },
      get osProcessId() {
        return self.getOSProcessId();
      },
      visibilityState: 'visible',
      detached: false,
      send: (channel, ...args) => self.send(channel, ...args),
      postMessage: (channel, message, transfer) => self.postMessage(channel, message, transfer),
      executeJavaScript: (code, gesture) => self.executeJavaScript(code, gesture),
      ipc: this.ipc,
      isDestroyed: () => self._destroyed,
      reload: () => self.reload(),
    };
    // The page's iframes the window loaded through this process (`frame-load`), in the order they were made.
    this._subframes = [];
    // What each document of an iframe is to a request made in its name, by its routing id, kept while the window shows this
    // page: one that sent a page elsewhere is asked for again as its initiator by a step back, long after it is gone.
    this._askers = new Map();
    // (Where its documents from the web are kept, the page's then its iframes': protocol.cjs's loadPage.)
    this._documents = [];
    contents.set(this.id, this);
  }

  /** The page's iframe whose routing id is `id`, or null (one gone, or of a page before this one). */
  _subframe(id) {
    return this._subframes.find((f) => f.routingId === Number(id)) || null;
  }
  /**
   * How much of its page's address goes with what the page asks for: by `word`, a link's own `referrerpolicy` as its markup
   * has it; else its page's `<meta name=referrer>`; else its answer's. (For what the page opens in another window, whose
   * navigation knows nothing of this one: `_navigate`'s `how.referrerPolicy`.)
   */
  _policyOf(word = '') {
    return network().policyFor(this, network().policyNamed(word) || this._pagePolicy);
  }
  /** The page's iframes gone with it (another page loaded, the contents destroyed): each WebFrameMain detached. */
  _dropSubframes() {
    const link = this._win._link;
    if (link && link.page) link.page.frames = this._subframes;
    for (const f of this._subframes) f._detach();
    this._subframes = [];
    this._askers.clear();
  }
  /**
   * Who sends a page elsewhere (`by`, an iframe's routing id, 0 the window's page; `byOpaque`, it has no origin; `policy`,
   * what the link, the form or that document's own markup says of its address), as its request says it: { initiator, referrer,
   * referrerPolicy }.
   */
  _askedBy({ by, byOpaque, policy }) {
    const asker = by ? this._askers.get(Number(by)) : { url: this._url, _referrerPolicy: this._referrerPolicy };
    const opaque = byOpaque === true || !asker || asker.opaque;
    return {
      initiator: opaque ? 'null' : asker.url,
      referrer: opaque ? '' : asker.url,
      referrerPolicy: network().policyFor(asker, policy),
    };
  }
  /** The page shown is the one kept in `folder` (none: it is gone): the documents before it are read no more. */
  _keepDocument(folder = null) {
    for (const one of this._documents) if (one !== folder) lazy.protocol.dropDocument(one);
    this._documents = folder ? [folder] : [];
  }

  // ---- Messages to the page ----
  send(channel, ...args) {
    if (this._destroyed) return;
    this._win._toPage({ t: 'send', ch: String(channel), a: codec.encodeArgs(args) });
  }
  postMessage(channel, message, transfer = []) {
    if (this._destroyed) return;
    const ids = (transfer || []).map((p) => ports.transferTo(this._win._endpoint, p));
    this._win._toPage({ t: 'send', ch: String(channel), a: [codec.encode(message)], ports: ids });
  }
  sendToFrame(_frameId, channel, ...args) {
    this.send(channel, ...args);
  }
  executeJavaScript(code) {
    if (this._destroyed) return Promise.reject(new Error('unbound-electron: the WebContents was destroyed'));
    if (this._crashed) return Promise.reject(new Error('unbound-electron: the page failed'));
    return new Promise((resolve, reject) => {
      const id = this._nextExec++;
      this._execs.set(id, { resolve, reject });
      this._win._toPage({ t: 'exec', id, code: String(code) });
    });
  }
  executeJavaScriptInIsolatedWorld(_world, scripts) {
    return Promise.all((scripts || []).map((s) => this.executeJavaScript(s.code)));
  }
  insertCSS(css) {
    const key = `unbound-main-css-${this._nextExec++}`;
    this.executeJavaScript(
      `(() => { const s = document.createElement('style'); s.dataset.unboundKey = ${JSON.stringify(key)}; s.textContent = ${JSON.stringify(String(css))}; (document.head || document.documentElement).appendChild(s); })()`,
    ).catch(() => {});
    return Promise.resolve(key);
  }
  removeInsertedCSS(key) {
    return this.executeJavaScript(`document.querySelectorAll('style[data-unbound-key=${JSON.stringify(String(key))}]').forEach((s) => s.remove())`).then(() => undefined);
  }

  // ---- Loading ----
  loadURL(url, options) {
    return this._win.loadURL(url, options);
  }
  loadFile(file, options) {
    return this._win.loadFile(file, options);
  }
  /**
   * The page loaded again, as Electron's reload (NavigationController::Reload): the same request as the navigation
   * that loaded it (its initiator and referrer), its cache validated (`Cache-Control: max-age=0`,
   * http_network_transaction.cc's LOAD_VALIDATE_CACHE), or bypassed by reloadIgnoringCache (`Pragma` and
   * `Cache-Control: no-cache`, LOAD_BYPASS_CACHE).
   */
  reload() {
    this._reload('validate');
  }
  reloadIgnoringCache() {
    this._reload('bypass');
  }
  _reload(cache) {
    if (!this._url) return;
    const entry = this._entry || {};
    this._win._navigate(this._url, true, entry.referrer ? { httpReferrer: entry.referrer } : {}, { initiator: entry.initiator, referrerPolicy: entry.referrerPolicy || '', cache }).catch(() => {});
  }
  /** The page being asked for is given up; the one shown stays. (What a page already shown still loads goes on.) */
  stop() {
    this._win._stopAsking();
  }
  /**
   * A navigation may come (a link under the pointer, an address being typed): what any page needs is started now, the
   * quarter of a second it takes over by then, and ended when none came within `ms` (ten minutes at most) or by
   * `coolDown`. (Not of Electron's. Chromium keeps a renderer ready all the time; here its app says when.)
   */
  warmUp(ms = 5000) {
    this._win._warmUp(ms);
  }
  /** What `warmUp` started and no navigation took: ended now. */
  coolDown() {
    this._win._cool();
  }
  getURL() {
    return this._url;
  }
  getTitle() {
    return this._title || this._url;
  }
  isLoading() {
    return this._loading;
  }
  isLoadingMainFrame() {
    return this._loading;
  }
  isWaitingForResponse() {
    return false;
  }
  isDestroyed() {
    return this._destroyed;
  }
  isCrashed() {
    return this._crashed;
  }
  isFocused() {
    return this._win.isFocused();
  }
  focus() {
    // (A view's page that runs in a page host of its own: the window its view is in gives that page the keys. The page
    // host's own window is never shown: focusing it would do nothing.)
    const win = this._win;
    if (win._pageHost && win._remote && win._hostWindow && !win._hostWindow._destroyed) {
      win._hostWindow._command({ op: 'viewFocus', id: win.id });
      return;
    }
    win.focus();
  }
  canGoBack() {
    return false;
  }
  canGoForward() {
    return false;
  }
  goBack() {}
  goForward() {}
  /**
   * Electron's navigationHistory (lib/browser/api/web-contents.ts), over a history of one entry: unbound-electron keeps
   * no back and forward list, so the entry is the page loaded now, or Chromium's initial entry before any (its address
   * empty). Each method answers as Electron's does about such a history (electron_api_web_contents.cc):
   * getEntryAtIndex is the entry or null out of range (GetNavigationEntryAtIndex), removeEntryAtIndex never removes the
   * active entry (NavigationControllerImpl::RemoveEntryAtIndex), getAllEntries leaves the initial entry out
   * (GetHistory), and restore loads the entry it is given (`index`, the last by default; out of range throws).
   */
  get navigationHistory() {
    if (this._navigationHistory) return this._navigationHistory;
    const entry = () => ({ url: this.getURL() || '', title: this.getTitle() || '' });
    this._navigationHistory = {
      canGoBack: () => false,
      canGoForward: () => false,
      canGoToOffset: (offset) => Number(offset) === 0,
      goBack() {},
      goForward() {},
      goToIndex() {},
      goToOffset() {},
      length: () => 1,
      getActiveIndex: () => 0,
      getEntryAtIndex: (index) => (Number(index) === 0 ? entry() : null),
      removeEntryAtIndex: () => false,
      getAllEntries: () => (this.getURL() ? [entry()] : []),
      clear() {},
      restore: ({ index, entries } = {}) => {
        const list = Array.isArray(entries) ? entries : [];
        const at = index === undefined ? list.length - 1 : index;
        if (at < 0 || !list[at]) throw new Error('Invalid index. Index must be a positive integer and within the bounds of the entries length.');
        return this.loadURL(String(list[at].url));
      },
    };
    return this._navigationHistory;
  }

  // ---- Zoom ----
  setZoomLevel(level) {
    this._zoomLevel = Number(level) || 0;
    this._win._command({ op: 'setZoomLevel', level: this._zoomLevel });
    this._win._toPage({ t: 'zoom', level: this._zoomLevel });
  }
  getZoomLevel() {
    return this._zoomLevel;
  }
  setZoomFactor(factor) {
    if (factor > 0) this.setZoomLevel(Math.log(factor) / Math.log(1.2));
  }
  getZoomFactor() {
    return Math.pow(1.2, this._zoomLevel);
  }
  setVisualZoomLevelLimits(minimumLevel, maximumLevel) {
    // As Electron: a pinch magnifies the page only once the limits allow more than its own size (1).
    const min = Number(minimumLevel);
    const max = Number(maximumLevel);
    this._visualZoom = max > 1 && max >= min;
    if (!this._destroyed) this._win._command({ op: 'setVisualZoomLevelLimits', min, max });
    return Promise.resolve();
  }

  // ---- Editing (the page's, by execCommand) ----
  _exec(command) {
    this.executeJavaScript(`document.execCommand(${JSON.stringify(command)})`).catch(() => {});
  }
  undo() {
    this._exec('undo');
  }
  redo() {
    this._exec('redo');
  }
  cut() {
    this._exec('cut');
  }
  copy() {
    this._exec('copy');
  }
  paste() {
    this._exec('paste');
  }
  pasteAndMatchStyle() {
    this._exec('paste');
  }
  delete() {
    this._exec('delete');
  }
  selectAll() {
    this._exec('selectAll');
  }
  unselect() {
    this.executeJavaScript('getSelection().removeAllRanges()').catch(() => {});
  }
  replace(text) {
    this.insertText(text).catch((e) => process.stderr.write(`unbound-electron: webContents ${this.id}: replace: ${e.message}\n`));
  }
  insertText(text) {
    return this.executeJavaScript(`document.execCommand('insertText', false, ${JSON.stringify(String(text))})`).then(() => undefined);
  }

  // ---- What has no meaning here, accepted ----
  setWindowOpenHandler(fn) {
    this._windowOpenHandler = fn;
  }
  /** false: its page goes on, and its window's others, when nothing of the window can be seen (covered, screen locked). */
  setBackgroundThrottling(allowed) {
    this._throttled = !!allowed;
    if (this._win._hostWindow) this._win._hostWindow._layoutViews();
  }
  getBackgroundThrottling() {
    return this._throttled !== false;
  }
  setIgnoreMenuShortcuts() {}
  setAudioMuted(m) {
    this._audioMuted = !!m;
  }
  isAudioMuted() {
    return this._audioMuted;
  }
  isCurrentlyAudible() {
    return this._audible;
  }
  _setAudible(on) {
    if (this._audible === on) return;
    this._audible = on;
    this.emit('audio-state-changed', cancelable({ audible: on }));
  }
  setUserAgent(ua) {
    this._userAgent = String(ua);
  }
  getUserAgent() {
    return this._userAgent === null ? this.session.getUserAgent() : this._userAgent;
  }
  /** Electron's `userAgent` property: getUserAgent and setUserAgent. */
  get userAgent() {
    return this.getUserAgent();
  }
  set userAgent(ua) {
    this.setUserAgent(ua);
  }
  setDevToolsWebContents() {}
  openDevTools(options) {
    devtools.open(this, options);
  }
  closeDevTools() {
    devtools.close(this);
  }
  isDevToolsOpened() {
    return devtools.opened(this);
  }
  isDevToolsFocused() {
    return false;
  }
  toggleDevTools() {
    devtools.toggle(this);
  }
  /** The user's input, made up: the page hears it as its window's. */
  sendInputEvent(event) {
    if (this._destroyed) return;
    for (const input of inputsOf(event)) this._win._command({ op: 'input', input: JSON.stringify(input) });
  }
  inspectElement() {
    devtools.open(this);
  }
  inspectSharedWorker() {}
  inspectServiceWorker() {}
  getAllSharedWorkers() {
    return [];
  }
  forcefullyCrashRenderer() {
    this._win._kill();
  }
  invalidate() {}
  capturePage() {
    return Promise.resolve(require('./system.cjs').nativeImage.createEmpty());
  }
  print(_options, callback) {
    if (typeof callback === 'function') callback(false, 'unbound-electron: printing is not supported');
  }
  printToPDF() {
    return Promise.reject(new Error('unbound-electron: printToPDF is not supported'));
  }
  getPrintersAsync() {
    return Promise.resolve([]);
  }
  setFrameRate() {}
  getFrameRate() {
    return 60;
  }
  // On Windows a file drag transfers to the shell after leaving the client.
  startDrag(item) {
    if (!item || typeof item.file !== 'string') throw new TypeError('Expected a file path');
    this._win._command({op: 'dragFile', file: item.file});
  }
  cancelDrag() { this._win._command({op: 'dragFile', file: ''}); }
  setAcceptFileDrops(flag) { this._win._command({op: 'acceptFiles', flag: !!flag}); }
  findInPage() {
    return 0;
  }
  stopFindInPage() {}
  getProcessId() {
    // (A view's page drawn in a window runs in that window's FrogLight, unless it runs in its page host's own.)
    const win = this._win._remote ? this._win : this._win._hostWindow || this._win;
    return win._child ? win._child.pid : 0;
  }
  getOSProcessId() {
    return this.getProcessId();
  }
  /**
   * Beside Electron's own: the page's process writes what it does there every second, as `<pid>-window.json` (its frames
   * and their stages, its memory; FrogLight's window_stats.rs), for a performance panel. Null stops it. Kept for the
   * processes the page has next.
   */
  writeStats(folder) {
    this._stats = folder ? String(folder) : null;
    if (!this._destroyed) this._win._command({ op: 'stats', folder: this._stats });
  }
  getType() {
    return 'window';
  }
  getMediaSourceId() {
    return `unbound:${this.id}`;
  }
  getWebRTCIPHandlingPolicy() {
    return 'default';
  }
  setWebRTCIPHandlingPolicy() {}
  isOffscreen() {
    return false;
  }
  isBeingCaptured() {
    return false;
  }
  incrementCapturerCount() {}
  decrementCapturerCount() {}
  getOwnerBrowserWindow() {
    return BrowserWindow.fromWebContents(this);
  }
  close() {
    this._win.close();
  }
  destroy() {
    this._win.destroy();
  }

  // ---- From the page ----
  _event(extra, left = null) {
    const wc = this;
    // (From a page that was left: its own frame, as it was, which no webFrameMain.fromId finds and no reply reaches.)
    if (left) return { sender: wc, senderFrame: left.frame, frameId: left.frame.routingId, processId: left.frame.processId, type: 'frame', ports: [], reply() {}, ...extra };
    return {
      sender: wc,
      senderFrame: wc.mainFrame,
      // (Its sender frame's routing id, as Electron's: webFrameMain.fromId(event.processId, event.frameId) is
      // event.senderFrame. Claude confirms a sender so before checking its origin.)
      frameId: wc.mainFrame.routingId,
      processId: wc.getProcessId(),
      type: 'frame',
      ports: [],
      reply: (channel, ...args) => wc.send(channel, ...args),
      ...extra,
    };
  }
  _emitIpc(channel, event, args) {
    this.emit('ipc-message', event, channel, ...args);
    this.ipc.emit(channel, event, ...args);
    ipcMain.emit(channel, event, ...args);
  }
  /**
   * The storage of `msg.kind` ('local' or 'session') the page at `msg.url` has, and its origin: null for an opaque
   * origin, and for an address that is not of the origin the window's page (or its frame `msg.frame`) is of (a page
   * already left).
   */
  _storageOf(msg, left = null) {
    const frame = msg.frame && !left ? this._subframe(msg.frame) : null;
    if (msg.opaque || (msg.frame && !frame) || (frame && frame._opaque)) return null;
    const origin = frameOrigin((frame || (left && left.frame) || this.mainFrame).url);
    if (origin === 'null' || frameOrigin(msg.url) !== origin) return null;
    return { origin, store: msg.kind === 'session' ? this._sessionStorage : this.session._localStorage };
  }
  /** A change a page made to its storage, told to the others of its origin: the session's other windows' pages when it is
   *  localStorage's, and its own window's page when a frame made it. */
  _storageChange(msg, left = null) {
    const change = msg.change || {};
    const text = (v) => v === null || typeof v === 'string';
    const of = text(change.key) && text(change.value) ? this._storageOf({ ...change, frame: msg.frame, opaque: msg.opaque }, left) : null;
    const done = of && of.store.change(of.origin, change.key, change.value);
    if (!done) return;
    const kind = change.kind === 'session' ? 'session' : 'local';
    for (const wc of contents.values()) {
      if (wc === this ? !msg.frame && !left : kind === 'session' || wc.session !== this.session) continue;
      if (wc._destroyed || frameOrigin(wc._url) !== of.origin) continue;
      wc._win._toPage({ t: 'storage', kind, key: change.key, old: done.old, value: change.value, url: String(change.url) });
    }
  }
  /** `left`: the page it comes from was left (`_leavePage`): said as its own; of the rest, the numbers are its own too. */
  _fromPage(msg, left = null) {
    if (left && !['send', 'invoke', 'sendTo', 'storage-set', 'exec-result', 'console'].includes(msg && msg.t)) return;
    switch (msg && msg.t) {
      case 'send': {
        const args = codec.decodeArgs(msg.a);
        this._emitIpc(msg.ch, this._event({}, left), args);
        if (msg.host) this.emit('ipc-message-host', this._event({}, left), msg.ch, ...args);
        break;
      }
      case 'post': {
        const event = this._event({ ports: (msg.ports || []).map((id) => ports.incomingPort(this._win._endpoint, id)) });
        this._emitIpc(msg.ch, event, [codec.decode(msg.m)]);
        break;
      }
      case 'invoke':
        this._invoke(msg, left);
        break;
      case 'sendTo': {
        const to = contents.get(Number(msg.to));
        if (to && !to._destroyed) to._win._toPage({ t: 'send', ch: String(msg.ch), a: msg.a, from: this.id });
        break;
      }
      case 'port':
        ports.deliverToPort(this._win._endpoint, msg.p, codec.decode(msg.m), msg.ports);
        break;
      case 'zoom':
        this._zoomLevel = Number(msg.level) || 0;
        break;
      case 'storage-set':
        this._storageChange(msg, left);
        break;
      case 'exec-result': {
        const asked = left ? left.asked : this._execs;
        const p = asked.get(msg.id);
        if (!p) break;
        asked.delete(msg.id);
        if (msg.ok) p.resolve(codec.decode(msg.v));
        else p.reject(codec.decode(msg.e));
        if (left) left.answered();
        break;
      }
      case 'preload-error':
        this.emit('preload-error', this._event(), msg.file, codec.decode(msg.e));
        break;
      case 'preloaded':
        break;
      case 'bridge-settle':
      case 'bridge-callback':
        if (this._nodePreload) this._nodePreload.handle(msg);
        break;
      case 'console':
        this.emit('console-message', this._event({ level: msg.level, message: msg.message, lineNumber: msg.line || 0, sourceId: msg.source || '' }, left), msg.levelNumber || 0, msg.message, msg.line || 0, msg.source || '');
        break;
      default:
        process.stderr.write(`unbound-electron: a page message of no known kind (${msg && msg.t})\n`);
    }
  }
  _invoke(msg, left = null) {
    const handler = this.ipc._handlers.get(msg.ch) || ipcMain._handlers.get(msg.ch);
    const link = this._win._link;
    const answer = (ok, value) => {
      // (To the page that asked only: the next one numbers what it asks from 1 again, and was given this answer.)
      if (this._destroyed || left || this._win._link !== link) return;
      let encoded;
      try {
        encoded = codec.encode(value);
      } catch (e) {
        ok = false;
        encoded = codec.encode(new Error(`An object could not be cloned. (${e.message})`));
      }
      this._win._toPage(ok ? { t: 'invoke-result', id: msg.id, ok: true, v: encoded } : { t: 'invoke-result', id: msg.id, ok: false, e: encoded });
    };
    if (!handler) {
      answer(false, new Error(`No handler registered for '${msg.ch}'`));
      return;
    }
    let result;
    try {
      result = handler(this._event({}, left), ...codec.decodeArgs(msg.a));
    } catch (e) {
      answer(false, e);
      return;
    }
    Promise.resolve(result).then(
      (v) => answer(true, v),
      (e) => answer(false, e instanceof Error ? e : new Error(String(e))),
    );
  }
  /** A synchronous message (`ipcRenderer.sendSync`): answered when a listener sets `event.returnValue`. */
  _sendSync(msg, answer) {
    let done = false;
    const finish = (text) => {
      if (done) return;
      done = true;
      answer(text);
    };
    const event = this._event();
    Object.defineProperty(event, 'returnValue', {
      configurable: true,
      enumerable: true,
      get: () => event._returnValue,
      set: (v) => {
        event._returnValue = v;
        let text;
        try {
          text = JSON.stringify({ v: codec.encode(v) });
        } catch (e) {
          text = JSON.stringify({ error: `An object could not be cloned. (${e.message})` });
        }
        finish(text);
      },
    });
    event.reply = (...a) => {
      event.returnValue = a[1];
    };
    const args = codec.decodeArgs(msg.a);
    this._emitIpc(msg.ch, event, args);
    if (!done && this.ipc.listenerCount(msg.ch) === 0 && ipcMain.listenerCount(msg.ch) === 0) {
      finish(JSON.stringify({ v: codec.encode(undefined) }));
    }
  }
  /**
   * Its page failed and its window goes on (FrogLight shows a page that says so): as Electron's of a renderer that is
   * gone. What was asked of the page fails, and an app's reload() or loadURL() starts another.
   */
  _rendererGone(details) {
    if (this._destroyed || this._crashed) return;
    this._crashed = true;
    const loading = this._loading;
    this._loading = false;
    if (this._nodePreload) this._nodePreload.dispose();
    this._nodePreload = null;
    for (const p of this._execs.values()) p.reject(new Error('unbound-electron: the page failed'));
    this._execs.clear();
    this._dropSubframes();
    this._tellRendererGone(details);
    if (loading) emitNative(this, 'did-stop-loading');
  }
  /** `render-process-gone`, the app's (Electron's own listener, the contents' first) then the contents'. */
  _tellRendererGone(details) {
    const e = cancelable();
    emitNative(lazy.app, 'render-process-gone', e, this, details);
    emitNative(this, 'render-process-gone', e, details);
  }
  _gone() {
    if (this._destroyed) return;
    this._destroyed = true;
    if (this._nodePreload) this._nodePreload.dispose();
    this._nodePreload = null;
    refuseAll(this._execs);
    this._dropSubframes();
    this._keepDocument();
    contents.delete(this.id);
    this.emit('destroyed');
  }
}

// ---------------------------------------------------------------------------------------------------------------
// BrowserWindow
// ---------------------------------------------------------------------------------------------------------------

class BrowserWindow extends EventEmitter {
  constructor(options = {}) {
    super();
    this._options = { ...options };
    const prefs = { ...(options.webPreferences || {}) };
    this.id = nextWindowId++;
    const width = options.width > 0 ? options.width : DEFAULT_SIZE.width;
    const height = options.height > 0 ? options.height : DEFAULT_SIZE.height;
    this._bounds = {
      x: Number.isFinite(options.x) ? options.x : null,
      y: Number.isFinite(options.y) ? options.y : null,
      width,
      height,
    };
    this._min = { width: options.minWidth || 0, height: options.minHeight || 0 };
    this._max = { width: options.maxWidth || 0, height: options.maxHeight || 0 };
    this._title = options.title != null ? String(options.title) : lazy.app.getName();
    this._visible = options.show !== false;
    this._focused = false;
    this._minimized = false;
    this._maximized = false;
    this._fullscreen = !!options.fullscreen;
    this._titleBar = titleBar.titleBarState(options);
    this._destroyed = false;
    this._resizable = options.resizable !== false;
    this._movable = options.movable !== false;
    this._minimizable = options.minimizable !== false;
    this._maximizable = options.maximizable !== false;
    this._closable = options.closable !== false;
    this._fullScreenable = options.fullscreenable !== false;
    this._alwaysOnTop = !!options.alwaysOnTop;
    this._backgroundColor = options.backgroundColor || '#FFFFFF';
    this._opacity = 1;
    this._menuBarVisible = options.autoHideMenuBar ? false : true;
    this._autoHideMenuBar = !!options.autoHideMenuBar;
    this._representedFilename = '';
    this._documentEdited = false;
    this._kiosk = false;
    this._skipTaskbar = false;
    this._menu = null;
    this._parent = options.parent || null;
    this._modal = !!options.modal;
    this._link = null;
    this._child = null;
    this._endpoint = { portTargets: new Map(), sendPort: (id, m, ps) => this._sendPort(id, m, ps), closePort: (id) => this._toPage({ t: 'port-close', p: id }) };
    this._queue = []; // commands and page messages before the window connected
    this._dialogs = new Map();
    this._nextDialog = 1;
    this._navigating = null; // { resolve, reject } of the load under way
    this._respawning = false;
    this._closeSent = false;
    this._pageHost = options[PAGE_HOST] === true;
    if (this._pageHost) this._visible = false;
    // (The page hosts whose pages this window's FrogLight draws, at their views' bounds; and, for a page host, the
    // window drawing its page, null while it runs in a hidden window of its own or not at all.)
    this._hosted = new Set();
    this._hostWindow = null;
    this._viewsOnly = false;
    // (A page host whose page runs in its own FrogLight, shown by its view's window: remoteViews. A window whose
    // FrogLight cannot show page hosts' frames: their pages drawn in it, as before.)
    this._remote = false;
    this._remoteShown = null;
    this._viewOut = null;
    // (What its page is given where its window draws it: viewGiven.)
    this._viewGiven = null;
    this._noRemote = false;
    // (A page host whose FrogLight could not draw for a window, or that a window could not reach: its page drawn by its
    // view's window from then on.)
    this._noRemoteHost = false;
    this._layoutDue = false;
    this._contentView = null;
    this.webContents = new WebContents(this, prefs);
    this._prefs = prefs;
    if (this._pageHost) {
      pageHosts.add(this);
    } else {
      windows.set(this.id, this);
      process.nextTick(() => lazy.app.emit('browser-window-created', cancelable(), this));
    }
    if (this.webContents) setImmediate(() => !this._destroyed && lazy.app.emit('web-contents-created', cancelable(), this.webContents));
  }

  static getAllWindows() {
    return [...windows.values()];
  }
  static getFocusedWindow() {
    return focusedWindow && !focusedWindow._destroyed ? focusedWindow : null;
  }
  static fromWebContents(wc) {
    if (!(wc && wc._win && !wc._win._destroyed)) return null;
    // (A view's contents belong to the window the view is in, when it is in one.)
    return wc._win._pageHost ? viewWindow(wc._view) : wc._win;
  }
  static fromId(id) {
    return windows.get(id) || null;
  }
  static fromBrowserView() {
    return null;
  }
  static getExtensions() {
    return {};
  }
  static getDevToolsExtensions() {
    return {};
  }

  // ---- Loading ----
  loadFile(file, options = {}) {
    const url = pathToFileURL(path.resolve(lazy.app.getAppPath(), String(file)));
    if (options.query) for (const [k, v] of Object.entries(options.query)) url.searchParams.set(k, v);
    if (options.search) url.search = options.search;
    if (options.hash) url.hash = options.hash;
    return this.loadURL(url.href);
  }
  loadURL(url, options) {
    // (A web address as Chromium's GURL writes it, https://site.test as https://site.test/: the page reads it, a router
    // looks for its `/`.)
    const address = String(url);
    return this._navigate(/^https?:/i.test(address) && URL.canParse(address) ? new URL(address).href : address, false, options);
  }
  /**
   * `how`: what the network is told of the navigation (a page from the web's): { initiator (the address of the
   * document that started it; none for the app's own loadURL), referrerPolicy (how much of that address is said, when the
   * caller knows better than its page: `_navigationPolicy`), cache ('validate' or 'bypass': a reload's), byPage (its
   * script goes there: its document heard `beforeunload` from it) }; and `take`,
   * for an answer the app may show by other means: given { url, status, headers, file } once it is all here, it says
   * whether it took it. The page before it then stays until the app loads another.
   */
  async _navigate(url, reload, options = {}, how = {}) {
    if (this._destroyed) throw new Error('unbound-electron: the window was destroyed');
    // (A page read again keeps what it was given.)
    if (this._pageHost && !reload) this._viewGiven = /^https?:/i.test(url) ? null : viewGiven();
    // (Before anything is awaited: the page that asks, and what it says, are those of now.)
    const referrerPolicy = this._navigationPolicy(how.referrerPolicy ?? options?.httpReferrer?.policy, how.initiator);
    this._askToGo(!how.byPage);
    // (A page from the web: the main process is its network, lib/electron/network.cjs.)
    if (/^https?:/i.test(url)) return this._navigateRemote(url, options || {}, { ...how, referrerPolicy, cache: reload ? how.cache || 'validate' : how.cache });
    this._leave();
    const wc = this.webContents;
    const navigation = this._navigation;
    let resolved = await resolvePage(url, { webContents: wc, resourceType: 'mainFrame' }, how.site);
    // (Another navigation meanwhile, or the window gone: a page's own is dropped, the app's loadURL goes on as before.)
    if (how.byPage && (navigation !== this._navigation || this._destroyed)) throw Object.assign(new Error(`ERR_ABORTED (-3) loading '${url}'`), { code: 'ERR_ABORTED', errno: -3, url });
    let failed = null;
    if (!resolved) {
      const e = new Error(`ERR_UNKNOWN_URL_SCHEME (-302) loading '${url}'`);
      e.code = 'ERR_UNKNOWN_URL_SCHEME';
      e.errno = -302;
      e.url = url;
      emitNative(wc, 'did-fail-load', cancelable(), -302, 'ERR_UNKNOWN_URL_SCHEME', url, true, 1, 1);
      // (Where a page of the app's scheme sent itself: an empty page, as for one of the web. It is read no further.)
      if (!how.byPage || navigation !== this._navigation || this._destroyed) throw e;
      failed = e;
      resolved = { site: path.join(__dirname, 'blank'), page: 'index.html', empty: true };
    }
    wc._url = url;
    wc._referrerPolicy = wc._pagePolicy = '';
    wc._policies = null;
    wc._policyText = '';
    this._ownSite = resolved.empty ? null : resolved.site;
    // (The page before it is gone, its iframes with it.)
    wc._dropSubframes();
    wc._loading = true;
    emitNative(wc, 'did-start-loading');
    emitNative(wc, 'did-start-navigation', { url, isSameDocument: false, isMainFrame: true, frame: wc.mainFrame, initiator: undefined }, url, false, true);
    if (this._navigating) this._navigating.reject(Object.assign(new Error('ERR_ABORTED (-3)'), { code: 'ERR_ABORTED', errno: -3, url }));
    const done = failed ? null : new Promise((resolve, reject) => (this._navigating = { resolve, reject }));
    if (this._child || this._hostWindow) {
      // Another page: this window's FrogLight starts again (its link closes, the window stays); a view's page drawn
      // in a window is opened again there.
      this._respawning = true;
      this._kill();
    }
    if (failed) this._navigating = null;
    await this._spawn(resolved);
    if (failed) throw failed;
    return done;
  }
  /**
   * How much of its page's address a navigation says: `said`, its caller's word ('' for none); else, asked for by the document
   * the app is being asked about (`_following`, `_askedBy`'s: an address of its origin, a script may have changed the rest of
   * it), what that one said; else, by the page shown, what its `<meta name=referrer>` or its answer does. (An app that
   * prevents will-navigate to load the address itself, as a browser does, says who asked and not by what policy: the link's
   * own was lost there.)
   */
  _navigationPolicy(said, initiator) {
    const wc = this.webContents;
    const { originOf, policyFor } = network();
    const origin = said === undefined && initiator && originOf(initiator);
    if (origin && this._following && origin === originOf(this._following.initiator)) return this._following.referrerPolicy;
    return origin && origin === originOf(wc._url) ? wc._policyOf() : policyFor(null, said);
  }
  /**
   * A page from the web (`loadURL('https://…')`), loaded by this process as Chromium's network service loads one: its
   * session's webRequest listeners, interception and cookies, its redirects followed (`will-redirect`,
   * `did-redirect-navigation`), its address the one it ended at. The window's FrogLight is then started on the body,
   * kept where the spool mirrors the address (lib/electron/protocol.cjs's loadPage), and asks this process for the
   * page's other files, fetches and cookies as it needs them (`_request`). A network failure is did-fail-load with
   * Chromium's code, and the promise rejected as Electron's (`ERR_NAME_NOT_RESOLVED (-105) loading '…'`).
   * `options` are loadURL's: httpReferrer, extraHeaders, postData (`[{ type: 'rawData', bytes }]`), userAgent.
   */
  async _navigateRemote(url, options, how = {}) {
    const wc = this.webContents;
    const navigation = this._leave();
    const leaving = (this._leaving = new AbortController());
    const frame = wc.mainFrame;
    const navigationDetails = (to) => ({ url: to, isSameDocument: false, isMainFrame: true, frame, initiator: undefined });
    wc._loading = true;
    // (What the page names is loaded so too: protocol.cjs.)
    wc._ignoreCache = how.cache === 'bypass';
    emitNative(wc, 'did-start-loading');
    emitNative(wc, 'did-start-navigation', navigationDetails(url), url, false, true, frame.processId, frame.routingId);
    const ahead = this._startAhead();
    const headers = {};
    for (const line of String(options.extraHeaders || '').split(/\r?\n/)) {
      const i = line.indexOf(':');
      if (i > 0) headers[line.slice(0, i).trim()] = line.slice(i + 1).trim();
    }
    if (options.userAgent) headers['User-Agent'] = String(options.userAgent);
    const posted = Array.isArray(options.postData) ? Buffer.concat(options.postData.filter((d) => d && d.bytes).map((d) => Buffer.from(d.bytes))) : null;
    const httpReferrer = typeof options.httpReferrer === 'string' ? options.httpReferrer : options.httpReferrer && options.httpReferrer.url;
    // (A navigation that posts validates the cache too (navigation_request.cc, CalculateCacheLoadFlags).)
    const cache = how.cache || (posted ? 'validate' : null);
    // (What the page names is asked for as it comes, its window to take each answer: early.cjs.)
    const folder = lazy.protocol.documentFolder();
    // (Asked by that page, whose answer's policy is the one that holds: the window still has the one's before it.)
    let earlyPolicies;
    const early = new Early((address, kind, page, said) =>
      resolvePage(address, {
        webContents: wc,
        resourceType: TYPES[kind],
        askedAs: kind,
        quirks: early.quirks,
        initiator: page,
        coming: page,
        referrerPolicy: network().policyFor(null, said) || network().referrerPolicyOf(early.headers),
        policies: (earlyPolicies ??= lazy.protocol.policiesHeld(early.headers, page) || []),
        document: folder,
        later: true,
      }),
    );
    this._early = early;
    let loaded = await lazy.protocol.loadPage(
      url,
      { webContents: wc, ...(how.initiator ? { initiator: how.initiator } : {}) },
      {
        heard: this._early,
        folder,
        later: true,
        method: posted ? 'POST' : 'GET',
        body: posted,
        headers,
        referrer: httpReferrer || '',
        referrerPolicy: how.referrerPolicy,
        cache,
        userActivation: how.userActivation === true,
        signal: leaving.signal,
        onRedirect: (to) => {
          if (navigation !== this._navigation) return false;
          const e = Object.assign(cancelable(), navigationDetails(to));
          emitNative(wc, 'will-redirect', e, to, false, true, frame.processId, frame.routingId);
          if (e.defaultPrevented) return false;
          emitNative(wc, 'did-redirect-navigation', Object.assign(cancelable(), navigationDetails(to)), to, false, true, frame.processId, frame.routingId);
          return true;
        },
      },
    );
    if (this._leaving === leaving) this._leaving = null;
    const aborted = navigation !== this._navigation || this._destroyed;
    let failed = null;
    // (Answered with nothing to show, the window stays at its page, as it was when it went (navigation_request.cc's
    // OnResponseStarted): it showed an empty one. No event tells of it, as in Electron, but the end of the loading.)
    const nothing = !aborted && !loaded.failed && (loaded.status === 204 || loaded.status === 205);
    if (aborted || loaded.failed || nothing) {
      lazy.protocol.dropDocument(folder);
      const { errno, code } = aborted ? { errno: -3, code: 'ERR_ABORTED' } : nothing ? { errno: -2, code: 'ERR_FAILED' } : loaded.failed;
      const e = new Error(`${code} (${errno}) loading '${url}'`);
      e.code = code;
      e.errno = errno;
      e.url = url;
      this._endAhead(ahead);
      if (!this._destroyed) {
        if (!aborted) wc._loading = false;
        if (!nothing) emitNative(wc, 'did-fail-load', cancelable(), errno, code, url, true, frame.processId, frame.routingId);
        if (!aborted) emitNative(wc, 'did-stop-loading');
      }
      // (Where a page sent itself, and that did not answer: an empty page at that address, as the one Chromium puts
      // there, unless a listener of the above went elsewhere. The page before, read no further since it went, does not
      // stay half there.)
      const empty = (how.byPage || how.byFrame) && !aborted && !nothing && code !== 'ERR_ABORTED' && navigation === this._navigation && !this._destroyed && lazy.protocol.emptyPage(url);
      if (!empty) throw e;
      failed = e;
      loaded = empty;
    }
    if (!failed && how.take) lazy.protocol.writeNow(loaded.file);
    if (!failed && how.take && how.take({ url: loaded.url, status: loaded.status, headers: loaded.headers, file: loaded.file })) {
      this._endAhead(ahead);
      lazy.protocol.dropDocument(folder);
      return;
    }
    const resolved = remoteSite(loaded);
    resolved.empty = !!failed;
    // (What this page's last compilation left, taken up by this one: compile-cache.cjs.)
    resolved.noStore = !mayKeep(loaded.headers);
    if (!posted && !resolved.noStore) resolved.kept = wc.session._compiled.args(loaded.url, how.cache === 'bypass');
    wc._url = loaded.url;
    this._ownSite = null;
    // (What a reload asks again: the navigation's initiator and referrer, as Chromium's NavigationEntry keeps them.)
    wc._entry = { initiator: how.initiator, referrer: httpReferrer || '', referrerPolicy: how.referrerPolicy };
    // (Its `document.referrer`, and what its answer lets its own requests say of it.)
    wc._referrer = loaded.referrer || '';
    wc._referrerPolicy = network().referrerPolicyOf(loaded.headers);
    wc._quirks = !!loaded.quirks;
    wc._pagePolicy = '';
    wc._policies = lazy.protocol.policiesHeld(loaded.headers, loaded.url);
    wc._policyText = lazy.protocol.policyText(loaded.headers);
    // (The page before it is gone, its iframes with it.)
    wc._dropSubframes();
    if (!failed) {
      emitNative(wc, 'did-navigate', cancelable(), loaded.url, loaded.status, loaded.statusText);
      emitNative(wc, 'did-frame-navigate', cancelable(), loaded.url, loaded.status, loaded.statusText, true, frame.processId, frame.routingId);
    }
    if (this._navigating) this._navigating.reject(Object.assign(new Error('ERR_ABORTED (-3)'), { code: 'ERR_ABORTED', errno: -3, url }));
    this._navigating = null;
    const done = failed ? null : new Promise((resolve, reject) => (this._navigating = { resolve, reject }));
    if (this._child || this._hostWindow) {
      this._respawning = true;
      this._kill();
    }
    wc._keepDocument(loaded.folder);
    await this._spawn(resolved);
    if (failed) throw failed;
    return done;
  }
  /** Another navigation starts, or the window is gone: the page being asked for is asked for no more. Its number. */
  _leave() {
    this._stopAsking();
    return (this._navigation = (this._navigation || 0) + 1);
  }
  /** The page being asked for is given up (its server slow to answer): its navigation fails, ERR_ABORTED. */
  _stopAsking() {
    if (this._leaving) this._leaving.abort();
    this._leaving = null;
  }
  /**
   * The page host of a navigation, started while the server answers (prepare.cjs, `ahead`): its engine, its window and its
   * scripts' world take a quarter of a second that any page needs. UNBOUND_ELECTRON_AHEAD=0: once the page is known, as
   * before. Null where the page may be drawn elsewhere.
   */
  _startAhead() {
    this._endAhead(this._ahead);
    const warm = this._warm;
    this._warm = null;
    if (warm) {
      clearTimeout(warm.timer);
      if (warm.ahead.alive() && sameStart(warm.ahead)) return (this._ahead = warm.ahead);
      warm.ahead.end();
    }
    return (this._ahead = this._hostAhead());
  }
  /** `warmUp`: one at most, never beside a navigation's own, its time counted again when asked again. */
  _warmUp(ms) {
    if (this._destroyed || this._leaving || this._ahead) return;
    const warm = this._warm;
    if (warm) clearTimeout(warm.timer);
    const kept = warm && warm.ahead.alive() && sameStart(warm.ahead);
    if (warm && !kept) warm.ahead.end();
    const ahead = kept ? warm.ahead : this._hostAhead(true);
    this._warm = ahead && { ahead, timer: setTimeout(() => this._cool(), Math.min(Math.max(Number(ms) || 0, 0), 600000)).unref() };
  }
  _cool() {
    const warm = this._warm;
    this._warm = null;
    if (!warm) return;
    clearTimeout(warm.timer);
    warm.ahead.end();
  }
  /** `idle`: started with no page awaited, it has the time to lay a small page out first (froglight's --warm). */
  _hostAhead(idle = false) {
    const into = this.webContents._view && viewWindow(this.webContents._view);
    if (!this._pageHost || !serving || !remoteViews() || this._noRemoteHost || (into && into._noRemote) || process.env.UNBOUND_ELECTRON_AHEAD === '0') return null;
    const { width, height } = this._openingSize();
    const viewOut = this._viewSocket(serving);
    try {
      const jsFlags = lazy.app.commandLine.getSwitchValue('js-flags');
      const own = viewArgs();
      return {
        viewOut,
        jsFlags,
        own: own.join('\0'),
        ...require('../prepare.cjs').ahead(spawnWindow, {
          site: path.join(__dirname, 'blank'),
          endpoint: serving.endpoint,
          token: serving.token,
          id: this.id,
          width,
          height,
          args: ['--view-out', viewOut, ...(idle ? ['--warm'] : []), ...own],
          extra: false,
          jsFlags,
          web: true,
        }),
      };
    } catch {
      // (The page's own start says what is wrong.)
      return null;
    }
  }
  _endAhead(ahead) {
    if (!ahead) return;
    ahead.end();
    if (this._ahead === ahead) this._ahead = null;
  }
  async _spawn(resolved) {
    this._emptyPage = !!resolved.empty;
    const s = await ensureServer();
    // A WebContentsView's page whose view is in a window: drawn in that window, at the view's bounds (_hostView). One
    // in no window runs in a FrogLight window of its own, never shown, until its view is put in one.
    const into = this._pageHost && !this._destroyed ? viewWindow(this.webContents._view) : null;
    // (A page host of its own for the page, its frames shown by the window: unless that window cannot show them.)
    const remote = this._pageHost && hostedApart(resolved) && !this._noRemoteHost && !(into && into._noRemote);
    const ahead = this._ahead;
    this._ahead = null;
    if (into && !remote) {
      if (ahead) ahead.end();
      // (The page before it had a page host, ended by now: `_load`.)
      if (this._remote) {
        this._child = null;
        this._remote = false;
        this._remoteShown = null;
      }
      into._hostView(this, resolved);
      return;
    }
    this._site = resolved;
    lazy.protocol.nameAgain(resolved.file);
    this._link = null;
    this._closeSent = false;
    this._viewsOnly = !!resolved.blank;
    this._remote = remote;
    this._remoteShown = null;
    const jsFlags = lazy.app.commandLine.getSwitchValue('js-flags');
    // (One started for a page of the web, with the flags and the arguments of now: what its page may reach is among them.)
    const usable = remote && resolved.network && ahead && sameStart(ahead);
    if (ahead && !usable) ahead.end();
    const started = usable ? ahead.take() : null;
    this._viewOut = started ? ahead.viewOut : remote ? this._viewSocket(s) : null;
    const { width, height } = this._openingSize();
    const options = {
      site: resolved.site,
      page: resolved.page,
      endpoint: s.endpoint,
      token: s.token,
      id: this.id,
      width,
      height,
      // (A page host listens for its view's window; the arguments given to the app's windows, a capture's, are not its.)
      args: [...(remote ? ['--view-out', this._viewOut, ...viewArgs()] : []), ...(resolved.kept || [])],
      extra: !remote,
      // (Electron gives its renderers the main process's --js-flags: the app's, from its command line or appendSwitch.)
      jsFlags,
    };
    const local = !this._pageHost && !resolved.network && !resolved.schemeSite && !resolved.blank;
    const prepared = started || (takePrepared && this.id === 1 ? takePrepared(local ? options : null) : null);
    if (this.id === 1) takePrepared = null;
    this._prepared = !!prepared;
    this._named = started ? { site: resolved.site, page: resolved.page, keepCompiled: (resolved.kept && resolved.kept[1]) || '' } : { page: resolved.page };
    this._restFiles = this.webContents.session._restFiles && !resolved.noStore ? 'on' : 'off';
    this._watchRenderer(prepared || spawnWindow(options), prepared && (() => spawnWindow(options)));
    if (remote && into) into._hostView(this, resolved);
  }
  /**
   * The size the page opens at. A view's page has its view's once it has one: opened at the 800 by 600 of a window never
   * shown, it was cascaded and laid out again before its first frame, for another width's media queries.
   */
  _openingSize() {
    const view = this._pageHost && this._remote ? this.webContents._view : null;
    const box = view && view._bounds;
    return box && box.width > 0 && box.height > 0 ? box : this._bounds;
  }
  _watchRenderer(child, fallback) {
    this._child = child;
    child.on('error', (e) => {
      process.stderr.write(`unbound-electron: window ${this.id}: ${e.message}\n`);
    });
    child.on('exit', (code, signal) => {
      if (this._child !== child) return;
      this._child = null;
      if (this._respawning) return;
      if (this._destroyed) return;
      // The control pipe or engine can fail between adoption and HELLO. Only
      // retry before INIT. A page that already received it must never run twice.
      if (fallback && this._prepared && !this._closeSent) {
        this._prepared = false;
        try {
          this._watchRenderer(fallback());
          return;
        } catch (e) {
          process.stderr.write('unbound-electron: window fallback failed: ' + e.message + '\n');
        }
      }
      // The window's process ended without being asked to: as Electron's renderer gone, and the window with it.
      if (code !== 0) {
        // (102, 103: ended for a script past its time, its memory, that nothing stopped, native/lilyframe-host/src/last_resort.rs.)
        const reason = signal || code === 102 ? 'killed' : code === 103 ? 'oom' : 'crashed';
        this.webContents._tellRendererGone({ reason, exitCode: code == null ? -1 : code });
      }
      if (this._navigating) {
        this._navigating.reject(Object.assign(new Error('ERR_FAILED (-2): the window closed before its page loaded'), { code: 'ERR_FAILED', errno: -2 }));
        this._navigating = null;
      }
      this._gone();
    });
  }
  /** Where a page host's FrogLight listens for its view's window (beside the main link's socket): its own, another may wait. */
  _viewSocket(s) {
    return path.join(s.folder || os.tmpdir(), `view-${this.id}-${(this._sockets = (this._sockets || 0) + 1)}.sock`);
  }
  _attach(link, hello) {
    this._respawning = false;
    this._link = link;
    link.page = new Page(this.webContents, Number(hello.pid) || 0);
    link.on('frame', (kind, body) => this._frame(kind, body, link));
    link.on('close', () => {
      if (this._link === link) this._leavePage();
    });
    const wc = this.webContents;
    wc._crashed = false;
    // (Another page's process: the one before may have ended while it was heard.)
    wc._setAudible(false);
    const files = [];
    // (A window started on a blank page of its own for its views runs none of the app's preloads: Electron's window
    // that loaded nothing runs no page.)
    if (this._prefs.preload && !this._viewsOnly) files.push(path.resolve(String(this._prefs.preload)));
    for (const f of wc.session.getPreloads && !this._viewsOnly ? wc.session.getPreloads() : []) files.push(path.resolve(f));
    const init = {
      platform: process.platform,
      arch: process.arch,
      versions: versions.renderer(),
      env: { ...process.env },
      argv: [process.execPath, '--type=renderer', ...(this._prefs.additionalArguments || []).map(String)],
      execPath: process.execPath,
      pid: Number(hello.pid) || (this._child && this._child.pid) || 0,
      ppid: process.pid,
      cwd: process.cwd(),
      zoomLevel: wc._zoomLevel,
      contextIsolation: this._prefs.contextIsolation !== false,
      totalMemoryKB: Math.round(os.totalmem() / 1024),
      freeMemoryKB: Math.round(os.freemem() / 1024),
      systemVersion: versions.systemVersion(),
    };
    // (Preloads that are not sandboxed run with Node, in this process, for this page: node-preload.cjs. The scope of
    // the page before goes with it.)
    if (wc._nodePreload) wc._nodePreload.dispose();
    wc._nodePreload = null;
    let pageFiles = files;
    const nodeErrors = [];
    if (files.length && nodePreloads(this._prefs)) {
      try {
        wc._nodePreload = new NodePreload(wc, files, init, { ipcMain, fromId: (id) => contents.get(id) || null });
        nodeErrors.push(...wc._nodePreload.run());
      } catch (error) {
        nodeErrors.push({ file: files[0], error });
      }
      pageFiles = [];
    }
    const { text, errors } = buildPreload(init, pageFiles, wc._nodePreload ? wc._nodePreload.exposed() : []);
    if (wc._nodePreload) wc._nodePreload.attached();
    for (const { file, error } of nodeErrors) {
      process.stderr.write(`unbound-electron: Unable to load preload script: ${file}\n${(error && error.stack) || error}\n`);
      wc.emit('preload-error', wc._event(), file, error);
    }
    for (const { file, error } of errors) {
      process.stderr.write(`unbound-electron: the preload ${file} could not be used: ${error.message}\n`);
      wc.emit('preload-error', wc._event(), file, error);
    }
    const menu = lazy.menu.Menu.getApplicationMenu();
    const prepared = this._prepared;
    this._prepared = false;
    const hold = this._site ? lazy.protocol.giveTo(link, this._site.file).hold : false;
    link.sendJson(TO_WINDOW.INIT, {
      ...(prepared ? this._named : {}),
      // (Whether the pictures of a page at rest may be put away in a file: nothing of a session in memory, nor of a page
      // its server sends `no-store`.)
      restFiles: this._restFiles,
      disk: this._disk(),
      preload: text,
      show: this._visible,
      // (A page host whose view is to be seen in a window: told how it is shown there in a moment, `_showRemote`.)
      ...(this._remote && this._hostWindow && this._hostWindow._sees(this) ? { inWindow: true } : {}),
      title: this._title,
      width: this._openingSize().width,
      height: this._openingSize().height,
      x: this._bounds.x,
      y: this._bounds.y,
      minWidth: this._min.width,
      minHeight: this._min.height,
      maxWidth: this._max.width,
      maxHeight: this._max.height,
      zoomFactor: wc.getZoomFactor(),
      visualZoom: wc._visualZoom,
      titleBar: titleBar.describe(this._titleBar),
      inspector: devtools.access(this),
      menu: menu ? menu._template() : null,
      appName: lazy.app.getName(),
      url: wc._url,
      // (A page of the app's scheme served from its spool: the folder, and the address it stands for.)
      schemeSite: (this._site && this._site.schemeSite) || null,
      ...(hold ? { hold: this._site.file } : {}),
      // (A page from the web: its other files, fetches and cookies are this process's to answer, as its network.)
      network: !!(this._site && this._site.network),
      // (Where that page's request said it came from.)
      ...(this._site && this._site.network && wc._referrer ? { referrer: wc._referrer } : {}),
      // (What its answer lets go of its address: what its bridge asks for over its own network is judged there.)
      ...(this._site && this._site.network && wc._referrerPolicy ? { referrerPolicy: wc._referrerPolicy } : {}),
      // (And what its Content-Security-Policy lets it connect to there.)
      ...(this._site && this._site.network && wc._policyText ? { policies: wc._policyText } : {}),
      // (webPreferences.webSecurity: false, which the app alone sets: its page reads other origins' answers without CORS.)
      ...(this._prefs.webSecurity === false ? { noWebSecurity: true } : {}),
      // (Its session listens to requests of the web: every one of its page is asked of this process. Said again when that changes.)
      ...(followsFilter(link, wc.session) ? { filtered: true } : {}),
      // (The schemes registered as privileged: a standard one's addresses have an origin of their own in the page, as
      // http's do, and a page of a secure one is a secure context.)
      standardSchemes: lazy.protocol.schemesWith('standard'),
      secureSchemes: lazy.protocol.schemesWith('secure'),
      // (Its user agent, navigator's in the page, as a Chromium renderer takes its frame's at commit: the one set on it,
      // else its session's, else app.userAgentFallback.)
      userAgent: wc.getUserAgent(),
      // (navigator.language, as the requests' Accept-Language says it.)
      locale: lazy.app.getLocale(),
      ...(colorScheme === 'system' ? {} : { colorScheme }),
    });
    if (this._fullscreen) this._command({ op: 'setFullScreen', flag: true });
    const queued = this._queue.splice(0);
    if (wc._stats) link.sendJson(TO_WINDOW.COMMAND, { op: 'stats', folder: wc._stats });
    for (const [kind, value] of queued) link.sendJson(kind, value);
    // The views' pages this window draws, opened in its (new) FrogLight (those of page hosts shown from them), and laid
    // out.
    for (const host of this._hosted) {
      if (!host._site || host._destroyed) continue;
      if (host._remote) this._showRemote(host);
      else link.sendJson(TO_WINDOW.COMMAND, viewPageCommand(host));
    }
    if (this._hosted.size > 0) this._layoutViews();
    // (A page host started again, its view in a window: shown there.)
    if (this._remote && this._hostWindow) this._hostWindow._showRemote(this);
    devtools.attached(this);
  }
  /** Whether this window shows the view of `host`'s page: the window, the view and every one around it visible, of some size. */
  _sees(host) {
    let view = host.webContents._view;
    if (!this._link || !this._visible || !this._contentView || !view || !(view._bounds.width > 0 && view._bounds.height > 0)) return false;
    while (view && view !== this._contentView && view._visible !== false) view = view._parent;
    return view === this._contentView && view._visible !== false;
  }
  /**
   * A page host's page shown in this window: its FrogLight told to connect to the page host's (`viewRemote`), once both
   * are linked, once per pair of links (a window started again, or a page host, is told again).
   */
  _showRemote(host) {
    if (!this._link || !host._link || !host._remote || !host._viewOut || host._hostWindow !== this || this._destroyed) return;
    const shown = host._remoteShown;
    if (shown && shown.win === this._link && shown.page === host._link) return;
    host._remoteShown = { win: this._link, page: host._link };
    this._link.sendJson(TO_WINDOW.COMMAND, { op: 'viewRemote', id: host.id, socket: host._viewOut, session: sessionNumber(host.webContents.session) });
  }
  /**
   * A WebContentsView's page drawn in this window, as Electron draws it: `host` (the page host holding the view's
   * contents) loaded `resolved`, which this window's FrogLight opens as a page of its own (`viewPage`), with its own
   * document, scripts and preload; that page connects to this process as `host` (its own link: its IPC, its events), and
   * is drawn at its view's bounds (`viewLayout`). A window that has no page yet is started on a blank page of its own
   * (an app whose window is all views). A page that ran in a hidden window of its own, or in another window, starts
   * again here: Electron keeps it running across the move (docs/electron-compat.md).
   */
  _hostView(host, resolved) {
    if (this._destroyed) return;
    // A page host's page goes on where it runs, through the move: this window shows its frames, the one that showed
    // them lets go of them.
    if (host._remote && !this._noRemote && !host._noRemoteHost) {
      const before = host._hostWindow;
      if (before && before !== this) before._unhost(host);
      host._hostWindow = this;
      this._hosted.add(host);
      this._showRemote(host);
      this._ensurePage();
      this._scheduleLayout();
      devtools.changed(this);
      return;
    }
    // (A window that cannot show it: the page host's page ends, and is drawn here.)
    if (host._remote) {
      if (host._hostWindow && host._hostWindow !== this) host._hostWindow._unhost(host);
      host._hostWindow = null;
      host._remote = false;
      host._remoteShown = null;
    }
    // (Out of its hidden window, or of the window that drew it: that page ends, its link and ports with it.)
    if (host._child || (host._hostWindow && host._hostWindow !== this)) {
      host._respawning = true;
      host._kill();
      host._child = null;
    }
    host._site = resolved;
    host._link = null;
    host._closeSent = false;
    host._hostWindow = this;
    this._hosted.add(host);
    if (this._link) this._link.sendJson(TO_WINDOW.COMMAND, viewPageCommand(host));
    else this._ensurePage();
    this._scheduleLayout();
  }
  /** A window that has no page yet (an app whose window is all views): started on a blank page of its own. */
  _ensurePage() {
    if (this._link || this._child || this._blankSpawn || this._destroyed) return;
    this._blankSpawn = this._spawn({ site: path.join(__dirname, 'blank'), page: 'index.html', blank: true })
      .catch((e) => process.stderr.write(`unbound-electron: window ${this.id}: ${e.message}\n`))
      .finally(() => (this._blankSpawn = null));
  }
  /** The links of the views' pages this window draws, closed with its FrogLight (their ports with them). */
  _closeHostedLinks() {
    for (const host of this._hosted) {
      // (A page host's page runs in its own FrogLight: it goes on, unseen, until a window shows it again.)
      if (host._remote) continue;
      host._leavePage();
    }
  }
  /** A view's page this window drew no more (its contents navigated, closed, or drawn in another window). `leave`: it has
   *  its last events before it goes. */
  _unhost(host, leave = false) {
    if (!this._hosted.delete(host)) return;
    if (host._hostWindow === this) host._hostWindow = null;
    host._remoteShown = null;
    if (this._link) this._link.sendJson(TO_WINDOW.COMMAND, { op: 'viewPageDrop', id: host.id, ...(leave ? { leave } : {}) });
    devtools.changed(this);
  }
  /** The window's views laid out again once this turn is over (several changes, one layout). */
  _scheduleLayout() {
    if (this._layoutDue || this._destroyed) return;
    this._layoutDue = true;
    process.nextTick(() => {
      this._layoutDue = false;
      this._layoutViews();
    });
  }
  /**
   * Where each view's page is drawn, bottom to top as the view tree paints (a view's children over it, later
   * siblings over earlier ones): its bounds in the window (each view's bounds are its parent's coordinates), what its
   * parents leave of it (clip), its corners' radius, turn and opacity where it has them, whether it and its
   * parents are visible, its background. A loaded view's page that this window does not draw yet is opened here. Sent to
   * the window's FrogLight (`viewLayout`); a page it holds that is not listed (its view taken out of the window) stays
   * there, hidden, running.
   */
  _layoutViews() {
    if (this._destroyed) return;
    const views = [];
    let awake = lazy.app.commandLine.hasSwitch('disable-backgrounding-occluded-windows') || !this.webContents.getBackgroundThrottling();
    const traced = process.env.UNBOUND_ELECTRON_TRACE_VIEWS ? [] : null;
    const root = this._contentView;
    if (root) {
      const { width, height } = this.getContentBounds();
      const within = (a, b) => {
        const x = Math.max(a.x, b.x);
        const y = Math.max(a.y, b.y);
        return { x, y, width: Math.max(0, Math.min(a.x + a.width, b.x + b.width) - x), height: Math.max(0, Math.min(a.y + a.height, b.y + b.height) - y) };
      };
      const looks = (view) => ({
        ...(view._radius > 0 ? { radius: view._radius } : {}),
        ...(view._transform ? { transform: view._transform } : {}),
        ...(view._opacity < 1 ? { opacity: view._opacity } : {}),
      });
      const walk = (view, ox, oy, clip, visible) => {
        for (const child of view.children) {
          const b = child._bounds;
          const box = { x: ox + b.x, y: oy + b.y, width: b.width, height: b.height };
          const shown = visible && child._visible !== false;
          const inner = within(clip, box);
          const wc = child.webContents;
          const host = wc && wc._view === child && wc._win && wc._win._pageHost && !wc._win._destroyed ? wc._win : null;
          if (host) {
            if (host._hostWindow !== this && host._site && !host._closing) this._hostView(host, host._site);
            if (host._hostWindow === this) {
              views.push({ id: host.id, ...box, ...looks(child), clip: inner, visible: shown, background: child._background || null });
              if (shown && !wc.getBackgroundThrottling()) awake = true;
              if (traced) traced.push(child._visible === false ? 'hidden' : shown ? 'shown' : 'hidden by a parent');
            }
          }
          // (A plain View's colour, as Electron draws it, in the paint order: so is a WebContentsView's before its page
          // is shown.)
          const seen = !wc && child._mirror && child._mirror.view.webContents;
          const mirror = seen && seen._win && seen._win._hostWindow === this ? { id: seen._win.id, light: child._mirror.light, ...(child._mirror.part ? { part: child._mirror.part } : {}) } : null;
          if ((!wc || (host && host._hostWindow !== this)) && (child._background || mirror)) {
            views.push({ id: 0, plain: true, ...box, ...looks(child), clip: mirror && mirror.part ? clip : inner, visible: shown, background: child._background || null, ...(mirror ? { mirror } : {}) });
            if (traced) traced.push(child._visible === false ? 'hidden' : shown ? 'shown' : 'hidden by a parent');
          }
          walk(child, box.x, box.y, inner, shown);
        }
      };
      walk(root, 0, 0, { x: 0, y: 0, width, height }, root._visible !== false);
    }
    if (this._link) this._link.sendJson(TO_WINDOW.COMMAND, { op: 'viewLayout', views, awake, ...(this._layoutOver > 0 ? { over: this._layoutOver } : {}) });
    this._layoutOver = 0;
    if (traced) traceViews(this, views, traced);
  }
  _frame(kind, body, link) {
    let msg;
    if (link !== this._link) {
      // (A page that was left: what it says is heard as its own; its events are of no page any more but the last one; of
      // what it asks, only what outlives it goes out (`_request`). What it gives up as it ends it still asked.)
      if (!link.left || this._destroyed || kind === FROM_WINDOW.FORGET) return;
    }
    switch (kind) {
      case FROM_WINDOW.FROM_PAGE:
        try {
          msg = JSON.parse(body.toString('utf8'));
        } catch {
          return;
        }
        this.webContents._fromPage(msg, link === this._link ? null : link.left);
        break;
      case FROM_WINDOW.EVENT:
        try {
          msg = JSON.parse(body.toString('utf8'));
        } catch {
          return;
        }
        if (msg.ev === 'last-events') link.page.hears = true;
        else if (msg.ev === 'left') link.emit('left');
        else if (link === this._link) this._windowEvent(msg);
        break;
      case FROM_WINDOW.REQUEST: {
        // (Answered on the link it came by: the next page's, a new process, numbers its requests from the start too, and
        // had the late answer of the page before for its own.)
        const idBytes = Buffer.from(body.subarray(0, 8));
        const answer = (text) => link.reply(idBytes, text);
        answer.raw = new RawAnswer(link, idBytes);
        try {
          msg = JSON.parse(body.subarray(8).toString('utf8'));
        } catch {
          answer(JSON.stringify({ error: 'not JSON' }));
          return;
        }
        this._request(msg, answer, link);
        break;
      }
      case FROM_WINDOW.FORGET:
        RawAnswer.forget(link, body);
        break;
    }
  }
  /** What the page shown may leave on the disk: whether the caches all pages share are its too (`keeps`), and the folder
   *  removed with it, for what may not be in them (a page of the web's has one; made for another of a session that keeps
   *  nothing). `file`: its document, when its answer may be kept; `site`: whose entries of them a page of the web's has. */
  _disk() {
    const { session, _documents: documents } = this.webContents;
    if (!documents.length && !session._keeps) documents.push(lazy.protocol.documentFolder());
    const { site: root, file, noStore, network } = this._site || {};
    const site = network ? { site: lazy.protocol.cacheSite(this.webContents._url) } : {};
    return { root, folder: documents[0] || null, keeps: session._keeps, ...site, ...(session._keeps && !noStore ? { file } : {}) };
  }
  /** `link`: the one it came by. Of a page that was left only what outlives it (`keepalive`) goes out, in its name, and
   *  only until it is over (`_leavePage`). */
  _request(msg, answer, link = this._link) {
    const wc = this.webContents;
    const keptAlive = !!(msg && msg.t === 'protocol-fetch' && msg.request && msg.request.keepalive === true);
    if (link && link.left && (!keptAlive || link.left.over)) {
      answer(JSON.stringify({ error: 'the page was left' }));
      return;
    }
    if (keptAlive && link) {
      this._outliving(msg, answer, link.page);
      return;
    }
    // (Asked by an iframe the window loaded through this process (`frame-load`): as that frame's, its address the
    // initiator, its origin its cookies', as each frame asks Chromium's network as itself. A frame of an opaque origin,
    // a sandbox's without allow-same-origin (`frame-load`'s opaque): its requests made from the origin `null`, as
    // Chromium's, so that no same-origin credentials go with them; its script reads and sets no cookie. So is a page of an
    // opaque origin that has no frame here, a sandboxed srcdoc's or a data: URL's: `msg.opaque`, the window's host's word.)
    const frame = msg && msg.frame ? wc._subframe(msg.frame) : null;
    const initiator = frame ? frame.url : wc._url;
    // (A frame that is gone asks from no origin either: its page's script, still running, was answered as the window's.)
    const opaque = !!(frame && frame._opaque) || !!(msg && (msg.opaque || (msg.frame && !frame)));
    // (How much of its page's address may go with it, by its own word or its page's: network.cjs, `policyFor`.)
    const said = msg && network().policyFor(frame || wc, msg.policy);
    const by = { ...(frame ? { frame } : {}), ...(opaque ? { opaque } : {}), ...(said ? { said } : {}) };
    // (The address whose cookies a script of its page has, and how it stands to it.)
    const cookiesOf = msg && pageCookieURL(wc, msg.url, frame);
    const script = () => ({ http: false, site: lazy.protocol.sameSiteOf(cookiesOf, { webContents: wc, initiator, ...by }) });
    switch (msg && msg.t) {
      case 'sendSync':
        wc._sendSync(msg, answer);
        break;
      case 'bridge-call':
        // (A function a preload run with Node exposed, called by the page: node-preload.cjs.)
        answer(wc._nodePreload ? wc._nodePreload.callFromPage(msg) : JSON.stringify({ error: 'no preload exposed it' }));
        break;
      case 'protocol':
        // (A file the page names: its script, style sheet, image, font, frame; asked as the page's, by its type. `module`: a
        // module's credentials. `image`: a picture, whatever its address ends with, `no-cors` or an img's credentials under
        // CORS. What was asked before the page came is the page's alone, a sheet or a font: never the answer of a picture,
        // whose own says whether the page may read it.)
        ((!frame && !opaque && !msg.module && !msg.image && !msg.document && this._early && this._early.take(String(msg.url), initiator, msg.for)) ||
          resolvePage(String(msg.url), {
            webContents: wc,
            resourceType: typeAsked(msg),
            askedAs: msg.for,
            quirks: (frame || wc)._quirks,
            later: true,
            initiator,
            document: (frame && frame._document) || (this._site && this._site.network && wc._documents[0]),
            // (`document`: an iframe's of the page's own origin, which that page's script holds.)
            ...(msg.document ? { ancestors: [...(opaque ? ['null'] : []), (frame || wc.mainFrame).origin, ...originsAround(frame || wc.mainFrame)] } : {}),
            ...by,
            ...(msg.module ? { module: msg.module === 'include' ? 'include' : 'same-origin' } : {}),
            ...(msg.image ? { picture: ['include', 'same-origin'].includes(msg.image) ? msg.image : 'no-cors' } : {}),
          })
        ).then(
          (r) => answer(JSON.stringify(r ? { path: r.file, keep: !!r.keep, ...r.picture, ...lazy.protocol.giveTo(link, r.file) } : { error: 'not found' })),
          (e) => answer(JSON.stringify({ error: e.message })),
        );
        break;
      case 'protocol-fetch':
        // (A page's fetch() of the app's scheme: the handler's answer, its method, headers and body passed on.)
        protocolFetch(msg.request || {}, { webContents: wc, resourceType: 'xhr', initiator, fromPage: true, ...by }, msg.raw ? answer.raw : null).then((text) => text === null || answer(text), (e) => answer(JSON.stringify({ status: 500, statusText: 'Internal Server Error', headers: {}, body: String(e && e.message) })));
        break;
      case 'cookie-get':
        // (A page from the web reading document.cookie: its session's cookies for its address, HttpOnly ones left out.
        // None for a frame of an opaque origin: its address's cookies are not its, as Chromium's document.cookie is a
        // SecurityError there; the window's bridge refuses it first, this is the main process's own check.
        // An iframe in another site's page reads and sets only those that say SameSite=None.)
        answer(JSON.stringify(opaque ? '' : wc.session.cookies.header(cookiesOf, script())));
        break;
      case 'cookie-set':
        if (opaque) {
          answer('0');
          break;
        }
        wc.session.cookies.setFromHeader(cookiesOf, String(msg.cookie || ''), script());
        answer('1');
        break;
      case 'storage-get': {
        const of = wc._storageOf(msg);
        answer(of ? JSON.stringify({ items: of.store.items(of.origin) }) : JSON.stringify({ error: 'no storage' }));
        break;
      }
      case 'frame-load':
        this._frameLoad(msg, answer).catch((e) => answer(JSON.stringify({ error: e.message })));
        break;
      case 'frame-asks': {
        // (An iframe's page that sends itself elsewhere while it is read: it waits, as the window's for `navigate`.)
        const frame = wc._subframe(msg.by);
        answer(!frame || this._frameMayGo(String(msg.url), frame, frame) ? 'goes' : 'stays');
        break;
      }
      case 'navigate':
        this._pageNavigation(msg.request || msg, (to) => {
          if (to === 'goes' && link) link.goes = true;
          answer(to);
        }, msg.policy);
        break;
      default:
        answer(JSON.stringify({ error: `no request ${msg && msg.t}` }));
    }
  }
  /** A page's request that outlives it, a beacon or a fetch with `keepalive`: judged from what that page is, or was, never
   *  from what its window shows by now, sent whatever becomes of it, its answer read by nobody once it is gone. */
  _outliving(msg, answer, page) {
    const wc = this.webContents;
    const { request } = msg;
    const frame = msg.frame ? (page.frames || wc._subframes).find((f) => f.routingId === Number(msg.frame)) : null;
    const opaque = !!(frame && frame._opaque) || !!(msg.opaque || (msg.frame && !frame));
    const size = typeof request.body64 === 'string' ? Buffer.byteLength(request.body64, 'base64') : Buffer.byteLength(String(request.body ?? ''));
    const raw = msg.raw ? answer.raw : request.unread === true ? new UnreadAnswer(answer.raw.link, answer.raw.idBytes) : null;
    const stop = new AbortController();
    const over = page.room(frame ? frame.routingId : opaque ? 'null' : 0, size, raw ? raw.outliving(stop) : stop);
    if (!over) {
      answer('null');
      return;
    }
    const context = { webContents: wc, page, resourceType: 'xhr', initiator: frame ? frame.url : page.url, fromPage: true, ...(frame ? { frame } : {}), ...(opaque ? { opaque } : {}), said: network().policyFor(frame || page, msg.policy) };
    protocolFetch(request, context, raw, stop.signal)
      .then((text) => text === null || answer(text), (e) => answer(JSON.stringify({ error: e.message })))
      .finally(over);
  }
  /**
   * An iframe of the window's page from the web (`msg`: its address, its name, the frame it is in, 0 for the main frame)
   * loaded as Chromium loads a subframe's document: a WebFrameMain made for it in the page's frame tree
   * (`frame-created`), its navigation started (`did-start-navigation`, isMainFrame false), its document asked through
   * the window's session as a request of type `subFrame` (its webRequest listeners, its cookies, `details.frame` the
   * frame), its redirects followed (`will-redirect`, `did-redirect-navigation`), then `did-frame-navigate` with its
   * HTTP status, or `did-fail-load` with the network's error. The answer is what the window shows it from: the frame's
   * routing id, the address it ended at, the file its body was kept in and the folder that stands for its origin.
   */
  /** Electron's will-frame-navigate for an iframe asked to go to `url`: whether the app lets it. */
  _frameMayGo(url, frame, initiator) {
    const e = Object.assign(cancelable(), { url, isSameDocument: false, isMainFrame: false, frame, initiator: initiator || undefined });
    emitNative(this.webContents, 'will-frame-navigate', e);
    return !e.defaultPrevented;
  }
  async _frameLoad(msg, answer) {
    const wc = this.webContents;
    const reply = (value) => answer(JSON.stringify(value));
    let url;
    try {
      url = new URL(String(msg.url || '')).href;
    } catch {
      reply({ error: 'not an address' });
      return;
    }
    if (!/^https?:$/.test(new URL(url).protocol)) {
      reply({ error: 'not an address of the web' });
      return;
    }
    const parent = (msg.parent && wc._subframe(msg.parent)) || wc.mainFrame;
    const navigation = this._navigation;
    const frame = subframe(wc, parent, String(msg.name || ''), url);
    // (An iframe that goes elsewhere (`into`, the document it leaves): the same frame of the tree, another document, whose
    // requests and cookies are its own; the one it leaves goes on until this one is shown.)
    const into = msg.into ? wc._subframe(msg.into) : null;
    if (into) frame.frameTreeNodeId = into.frameTreeNodeId;
    const sent = msg.by !== undefined;
    const asked = sent ? wc._askedBy(msg) : null;
    // (Its sandbox, without allow-same-origin: an opaque origin, `null`, for its cookies and its requests, `_request`.)
    if (msg.opaque === true) frame._opaque = true;
    // (Its iframe is in a page of an opaque origin that has no frame here: another site's to its address.)
    if (msg.apart === true) frame._apart = true;
    // (Its `src` read or written too, the page's own doing: every navigation but the user's, as a step of the history is.
    // `told`: asked already, `frame-asks`.)
    if (!msg.step && !msg.told && !this._frameMayGo(url, into || frame, !sent ? parent : msg.by ? wc._subframe(msg.by) : wc.mainFrame)) {
      reply({ error: 'ERR_ABORTED (-3)' });
      return;
    }
    wc._subframes.push(frame);
    emitNative(wc, 'frame-created', cancelable(), { frame });
    const details = (to) => ({ url: to, isSameDocument: false, isMainFrame: false, frame, initiator: parent });
    emitNative(wc, 'did-start-navigation', details(url), url, false, false, frame.processId, frame.routingId);
    const gone = () => frame.detached || navigation !== this._navigation || wc._destroyed;
    const loaded = await lazy.protocol.loadPage(
      url,
      { webContents: wc, frame, initiator: asked ? asked.initiator : parent.url },
      {
        resourceType: 'subFrame',
        later: true,
        ...postOf(msg.post),
        // (A step of the history is the user's to Chromium, whoever asked for it.)
        userActivation: msg.user === true || msg.step === true,
        ...(msg.reload === true ? { cache: 'validate' } : {}),
        // (It says whose page shows it, as every browser's does: a game's or a player's server that is told nothing takes its
        // page for stolen and answers another. A page of an opaque origin says nothing of itself.)
        referrer: asked ? asked.referrer : parent._opaque || msg.apart === true ? '' : parent.url,
        referrerPolicy: asked ? asked.referrerPolicy : network().policyFor(parent === wc.mainFrame ? wc : parent, msg.policy),
        ancestors: originsAround(frame),
        // (Whose policy says what is shown in it: the document it is in.)
        heldBy: { policies: (parent === wc.mainFrame ? wc : parent)._policies, url: parent.url },
        onRedirect: (to) => {
          if (gone()) return false;
          const e = Object.assign(cancelable(), details(to));
          emitNative(wc, 'will-redirect', e, to, false, false, frame.processId, frame.routingId);
          if (e.defaultPrevented) return false;
          frame._url = to;
          emitNative(wc, 'did-redirect-navigation', Object.assign(cancelable(), details(to)), to, false, false, frame.processId, frame.routingId);
          return true;
        },
      },
    );
    if (gone() || loaded.failed || showsNothing(loaded)) {
      lazy.protocol.dropDocument(loaded.folder);
      const { errno, code, cut } = (!gone() && loaded.failed) || { errno: -3, code: 'ERR_ABORTED' };
      if (!wc._destroyed) emitNative(wc, 'did-fail-load', cancelable(), errno, code, url, false, frame.processId, frame.routingId);
      wc._subframes = wc._subframes.filter((f) => f !== frame);
      frame._detach();
      reply({ error: `${code} (${errno})${cut ? ', cut short' : ''}` });
      return;
    }
    frame._url = loaded.url;
    frame._referrerPolicy = network().referrerPolicyOf(loaded.headers);
    frame._quirks = !!loaded.quirks;
    frame._policies = lazy.protocol.policiesHeld(loaded.headers, loaded.url);
    if (wc._askers.size >= MOST_ASKERS) wc._askers.delete(wc._askers.keys().next().value);
    wc._askers.set(frame.routingId, { url: loaded.url, _referrerPolicy: frame._referrerPolicy, opaque: !!frame._opaque });
    // (The folder that stands for its origin in the spool, as a page from the web's: its relative addresses its own.)
    const mirror = lazy.protocol.spoolSite(loaded.url, loaded.folder);
    let root, base, files;
    if (loaded.folder) wc._documents.push((frame._document = loaded.folder));
    if (mirror && isInside(loaded.file, mirror.root)) {
      ({ root, base } = mirror);
      files = lazy.protocol.spoolSite(loaded.url, lazy.protocol.filesOf(loaded.folder)).root;
    } else {
      root = path.dirname(loaded.file);
      base = new URL('.', loaded.url).href.replace(/\/$/, '');
    }
    emitNative(wc, 'did-frame-navigate', cancelable(), loaded.url, loaded.status, loaded.statusText, false, frame.processId, frame.routingId);
    const keeps = wc.session._keeps;
    reply({ frame: frame.routingId, url: loaded.url, file: loaded.file, root, base, files, status: loaded.status, referrer: loaded.referrer || '', ...(frame._referrerPolicy ? { referrerPolicy: frame._referrerPolicy } : {}), policies: lazy.protocol.policyText(loaded.headers), disk: { root, folder: loaded.folder, keeps, site: lazy.protocol.cacheSite(wc._url, loaded.url), ...(keeps && !loaded.posted && mayKeep(loaded.headers) ? { file: loaded.file } : {}) }, ...(loaded.posted ? { posted: true } : {}), ...lazy.protocol.giveTo(answer.raw && answer.raw.link, loaded.file) });
  }
  /**
   * The page asked to go elsewhere (`location.href = …`, a link, a form; `location.reload()`): Electron's
   * will-frame-navigate and will-navigate, which the app may prevent, then the window loads the address. The page waits
   * for `answer`, whether it goes: it is read no further then, and one the app keeps must be read to its end. (Kept, and
   * its window sent elsewhere by the listener itself, a browser's way: it goes.)
   * `policy`: what the link, or the page, says of how much of the page's address goes with it.
   */
  _pageNavigation(msg, answer = () => {}, policy = '') {
    const wc = this.webContents;
    if (msg.reload) {
      // (location.reload(): the page's own navigation, its address the initiator and the referrer, the cache
      // validated (local_frame.cc, LocalFrame::Reload: ResourceRequestForReload, kClientRedirect, kValidateCache).)
      answer(wc._url ? 'goes' : 'stays');
      if (!wc._url) return;
      this._navigate(wc._url, true, { httpReferrer: wc._url }, { initiator: wc._url, referrerPolicy: network().policyFor(wc, policy), cache: 'validate', byPage: true, site: this._ownSite }).catch((err) => {
        if (err && err.code !== 'ERR_ABORTED') process.stderr.write(`unbound-electron: window ${this.id}: ${err.message}\n`);
      });
      return;
    }
    let url;
    try {
      url = new URL(String(msg.url || ''), wc._url || undefined).href;
    } catch {
      answer('stays');
      return;
    }
    // (Asked by the page itself; or by one of its iframes, which the window found it may (goes.rs): that one's address and
    // policy are the request's, its site what the cookies are judged by, and what it may reach its own.)
    const inner = msg.by !== undefined;
    const by = wc._askedBy({ ...msg, policy });
    const from = (inner ? by.initiator : wc._url) || '';
    // (An opaque iframe's: to the web alone.)
    const own = from !== 'null' && !/^https?:/i.test(from);
    const may = !own && /^https?:/i.test(url) ? 'goes' : own ? this._mayGo(url, from) : '';
    if (!own && may !== 'goes') {
      answer('stays');
      return;
    }
    const frame = wc.mainFrame;
    const before = this._navigation;
    const details = { url, isSameDocument: false, isMainFrame: true, frame, initiator: (msg.by ? wc._subframe(msg.by) : frame) || undefined };
    const frameEvent = Object.assign(cancelable(), details);
    const e = Object.assign(cancelable(), details);
    this._following = by;
    try {
      emitNative(wc, 'will-frame-navigate', frameEvent);
      // (Prevented there, it is not told again: electron_navigation_throttle.cc.)
      if (!frameEvent.defaultPrevented) emitNative(wc, 'will-navigate', e, url, false, true, frame.processId, frame.routingId);
    } finally {
      this._following = null;
    }
    const prevented = frameEvent.defaultPrevented || e.defaultPrevented;
    answer((prevented || may !== 'goes') && this._navigation === before ? 'stays' : 'goes');
    if (prevented) return;
    if (may !== 'goes') {
      if (may === 'missing') emitNative(wc, 'did-fail-load', cancelable(), -6, 'ERR_FILE_NOT_FOUND', url, true, frame.processId, frame.routingId);
      return;
    }
    const { headers, body } = postOf(msg.post);
    const options = { httpReferrer: by.referrer, ...(body ? { postData: [{ type: 'rawData', bytes: body }], extraHeaders: `Content-Type: ${headers['Content-Type']}` } : {}) };
    this._navigate(url, false, options, { initiator: by.initiator, referrerPolicy: by.referrerPolicy, byPage: !inner, byFrame: inner, userActivation: msg.user === true, site: own ? this._ownSite : null }).catch((err) => {
      if (err && err.code !== 'ERR_ABORTED') process.stderr.write(`unbound-electron: window ${this.id}: ${err.message}\n`);
    });
  }
  /**
   * Whether the app's own page shown may send its window to `url`, another page of the app: a file's page to a file of
   * the folder it was served from (the links on the way resolved), either to a scheme the app answers. Never a page of the
   * app's scheme to a file, as in Chromium. 'goes', 'missing' (the file is not there: the page stays), or ''.
   */
  _mayGo(url, from = this.webContents._url) {
    const wc = this.webContents;
    const scheme = (address) => address.split(':', 1)[0].toLowerCase();
    if (scheme(url) !== 'file') return !/^https?:/i.test(url) && wc.session.protocol.isProtocolRegistered(scheme(url)) ? 'goes' : '';
    if (scheme(from) !== 'file' || !this._ownSite) return '';
    let file;
    try {
      file = fileURLToPath(url);
    } catch {
      return '';
    }
    if (!isInside(file, this._ownSite)) return '';
    try {
      const at = fs.realpathSync(file);
      return isInside(at, fs.realpathSync(this._ownSite)) && fs.statSync(at).isFile() ? 'goes' : '';
    } catch {
      return 'missing';
    }
  }
  _windowEvent(msg) {
    const wc = this.webContents;
    switch (msg.ev) {
      case 'file-drag':
        wc.emit('file-drag', msg);
        break;
      case 'close':
        this.close();
        break;
      case 'referrer-policy':
        // (What its `<meta name=referrer>` says now, '' for none: read by `_navigationPolicy`.)
        wc._pagePolicy = String(msg.policy || '');
        break;
      case 'did-finish-load':
        // (The blank page a window of views was started on is none of the app's: Electron's window loaded nothing. Nor is
        // the one in the place of a page that did not come, whose did-fail-load it had.)
        if (this._viewsOnly || this._emptyPage) break;
        wc._loading = false;
        emitNative(wc, 'dom-ready', cancelable());
        emitNative(wc, 'did-frame-finish-load', cancelable(), true, wc.mainFrame.processId, wc.mainFrame.routingId);
        emitNative(wc, 'did-finish-load', cancelable());
        emitNative(wc, 'did-stop-loading');
        // (A page of the web may ask for more: its connection ready for it while nothing waits.)
        if (this._link && /^https?:/i.test(wc._url)) this._link.widenSoon();
        if (this._navigating) {
          this._navigating.resolve();
          this._navigating = null;
        }
        break;
      case 'render-process-gone':
        // (Its page failed and it goes on without it, native/lilyframe-host/src/failed.rs.)
        if (this._navigating) {
          this._navigating.reject(Object.assign(new Error('ERR_FAILED (-2): the page failed before it loaded'), { code: 'ERR_FAILED', errno: -2 }));
          this._navigating = null;
        }
        wc._rendererGone({ reason: String(msg.reason || 'crashed'), exitCode: Number(msg.exitCode) || 0 });
        break;
      case 'compiled':
        // (unbound-electron's own: what the load took up of the one before, compile-cache.cjs.)
        wc.emit('compiled', { from: msg.from, reused: msg.reused, total: msg.total, ms: msg.ms });
        break;
      case 'ready-to-show':
        emitNative(this, 'ready-to-show');
        break;
      case 'swipe':
        // (Three fingers moved on a trackpad: Electron's, which has it on macOS alone.)
        if (['up', 'right', 'down', 'left'].includes(msg.direction)) this.emit('swipe', cancelable(), msg.direction);
        break;
      case 'held':
        lazy.protocol.dropName(String(msg.file));
        break;
      case 'frame-loaded': {
        // (An iframe the window loaded through this process has its document up: Electron's did-frame-finish-load.)
        const frame = wc._subframe(msg.frame);
        if (frame && !frame.detached) emitNative(wc, 'did-frame-finish-load', cancelable(), false, frame.processId, frame.routingId);
        break;
      }
      case 'frame-gone': {
        // (Its iframe taken out of the page, or the page gone: the WebFrameMain detached, with those inside it.)
        const frame = wc._subframe(msg.frame);
        if (!frame) break;
        const gone = new Set(frame.framesInSubtree);
        for (const f of gone) f._detach();
        wc._subframes = wc._subframes.filter((f) => !gone.has(f));
        break;
      }
      case 'page-title-updated': {
        if (this._viewsOnly || this._emptyPage) break;
        const e = cancelable();
        wc._title = String(msg.title || '');
        this.emit('page-title-updated', e, wc._title, true);
        wc.emit('page-title-updated', e, wc._title, true);
        if (!e.defaultPrevented) this.setTitle(wc._title);
        break;
      }
      case 'audio-state-changed':
        wc._setAudible(msg.audible === true);
        break;
      case 'theme':
        lazy.system._themeChanged(!!msg.dark);
        break;
      case 'page-favicon-updated':
        if (!this._viewsOnly) wc.emit('page-favicon-updated', cancelable(), (Array.isArray(msg.favicons) ? msg.favicons : []).filter((u) => typeof u === 'string'));
        break;
      case 'resize':
      case 'move':
        if (msg.bounds) this._bounds = { ...msg.bounds };
        // (Its root view fills it, as Electron lays it out: its views are not moved, an app sets their bounds itself on
        // 'resize', but what the window's size clips of them changes.)
        if (msg.ev === 'resize' && this._contentView && this._contentView._window === this) {
          const { width, height } = this.getContentBounds();
          this._contentView.setBounds({ x: 0, y: 0, width, height });
        }
        this.emit(msg.ev);
        this.emit(msg.ev === 'resize' ? 'resized' : 'moved');
        break;
      case 'focus':
        this._focused = true;
        // (A view's contents focused in the window it is drawn in: its webContents' focus, not a window's.)
        if (this._pageHost) {
          wc.emit('focus');
          break;
        }
        focusedWindow = this;
        this.emit('focus');
        wc.emit('focus');
        lazy.app.emit('browser-window-focus', cancelable(), this);
        break;
      case 'blur':
        this._focused = false;
        if (this._pageHost) {
          wc.emit('blur');
          break;
        }
        if (focusedWindow === this) focusedWindow = null;
        this.emit('blur');
        wc.emit('blur');
        lazy.app.emit('browser-window-blur', cancelable(), this);
        break;
      case 'maximize':
      case 'unmaximize':
        this._maximized = msg.ev === 'maximize';
        this.emit(msg.ev);
        break;
      case 'minimize':
      case 'restore':
        this._minimized = msg.ev === 'minimize';
        this.emit(msg.ev);
        break;
      case 'enter-full-screen':
      case 'leave-full-screen':
        this._fullscreen = msg.ev === 'enter-full-screen';
        this.emit(msg.ev);
        this._pageFullScreenChanged();
        break;
      case 'html-full-screen':
        this._htmlFullScreen(msg.on === true);
        break;
      case 'show':
      case 'hide':
        this._visible = msg.ev === 'show';
        // (One that closes is hidden before its `closed`: Electron says nothing of it.)
        if (!this._closing) this.emit(msg.ev);
        break;
      case 'menu':
        lazy.menu.dispatchClick(String(msg.id), this);
        break;
      case 'zoom-level': {
        // The zoom keys zoomed the page: as Chromium's default, every page of the session with the same host follows.
        const level = Number(msg.level) || 0;
        wc._zoomLevel = level;
        const key = zoomKey(wc.getURL());
        if (!key) break;
        for (const other of contents.values()) {
          if (other === wc || other._destroyed || other.session !== wc.session || other._zoomLevel === level) continue;
          if (zoomKey(other.getURL()) === key) other.setZoomLevel(level);
        }
        break;
      }
      case 'view-remote-failed': {
        // (`window` false: this window shows page hosts' frames, but could not reach this one: its view's page alone is
        // drawn in it, starting again there.)
        if (msg.window === false) {
          const host = [...this._hosted].find((h) => h.id === Number(msg.id));
          if (!host || !host._remote || host._destroyed) break;
          process.stderr.write(`unbound-electron: window ${this.id} cannot reach the page host of view ${host.id} (${msg.why}): its page is drawn in it\n`);
          host._noRemoteHost = true;
          host._respawning = true;
          host._kill();
          host._child = null;
          this._hostView(host, host._site);
          break;
        }
        // This window's FrogLight cannot show a page host's frames (no layer to put them on): its views' pages are drawn
        // in it, starting again there (docs/electron-compat.md).
        if (!this._noRemote) process.stderr.write(`unbound-electron: window ${this.id} cannot show its views' page hosts (${msg.why}): their pages are drawn in it\n`);
        this._noRemote = true;
        for (const host of [...this._hosted]) {
          if (!host._remote || host._destroyed) continue;
          host._respawning = true;
          host._kill();
          host._child = null;
          this._hostView(host, host._site);
        }
        break;
      }
      case 'view-out-failed': {
        // A page host's FrogLight cannot draw its page for a window (no OpenGL): its view's window draws it, starting
        // again there, now or once the view is put in one; so does every window it is in after.
        if (!this._pageHost || !this._remote || this._noRemoteHost) break;
        process.stderr.write(`unbound-electron: the page host of view ${this.id} cannot draw its page for a window (${msg.why}): its window draws it\n`);
        this._noRemoteHost = true;
        const into = this._hostWindow;
        if (into && !into._destroyed && this._site) {
          this._respawning = true;
          this._kill();
          this._child = null;
          into._hostView(this, this._site);
        }
        break;
      }
      // (Beside Electron's own: the system's web view shown in the window, `_command({ op: 'webview', do: 'open' … })`.)
      case 'webview':
        this.emit('system-webview', msg);
        break;
      case 'inspector':
      case 'inspector-select':
      case 'inspector-watch':
      case 'inspector-endpoint':
        devtools.event(this, msg);
        break;
      case 'dialog': {
        const d = this._dialogs.get(msg.id);
        if (!d) break;
        this._dialogs.delete(msg.id);
        if (msg.error) d.reject(new Error(msg.error));
        else d.resolve(msg.paths || []);
        break;
      }
      default:
        break;
    }
  }

  /** Beside Electron's own: the window's inspector, and the pages it lists (devtools.cjs). */
  get inspector() {
    return devtools.inspector(this);
  }

  // ---- To the window ----
  _command(cmd) {
    if (this._destroyed) return;
    if (this._link) this._link.sendJson(TO_WINDOW.COMMAND, cmd);
    else this._queue.push([TO_WINDOW.COMMAND, cmd]);
  }
  // ---- A page's full screen (the Fullscreen API), as Electron does it: the window that shows it fills the screen, the
  // page told once it does; each says so (enter-html-full-screen, leave-html-full-screen). ----
  /** This page asked for it, or gives it back. */
  _htmlFullScreen(on) {
    const wc = this.webContents;
    const win = BrowserWindow.fromWebContents(wc);
    if (!on) {
      if (win && win._fullScreenPage && win._fullScreenPage.wc === wc) win._endPageFullScreen();
      else this._toPage({ t: 'fullscreen', on: false });
      return;
    }
    const answer = (yes) => {
      if (this._destroyed) return;
      const shown = BrowserWindow.fromWebContents(wc);
      if (yes !== true || !shown || !shown.isFullScreenable() || (shown._fullScreenPage && shown._fullScreenPage.wc !== wc)) {
        this._toPage({ t: 'fullscreen', on: false });
        return;
      }
      if (shown._fullScreenPage) return;
      // (`was`: full screen before, the user's own: it stays when the page's ends.)
      shown._fullScreenPage = { wc, was: shown._fullscreen, told: false };
      const gone = () => shown._fullScreenPage && shown._fullScreenPage.wc === wc && shown._endPageFullScreen();
      shown._fullScreenPage.off = () => { wc.off('destroyed', gone); wc.off('did-navigate', gone); wc.off('render-process-gone', gone); };
      wc.once('destroyed', gone); wc.once('did-navigate', gone); wc.once('render-process-gone', gone);
      if (shown._fullScreenPage.was) shown._pageFullScreenChanged();
      else {
        shown.setFullScreen(true);
        // (macOS may refuse it and say nothing, the session locked for one: the page is told no, not left waiting.)
        const page = shown._fullScreenPage;
        page.late = setTimeout(() => shown._fullScreenPage === page && !page.told && shown._endPageFullScreen(), FULL_SCREEN_WAIT);
        page.late.unref?.();
      }
    };
    // (The app's own answer first, as to any permission a page asks for.)
    const ask = wc.session && wc.session._permissionRequest;
    if (typeof ask !== 'function') return answer(true);
    try {
      ask(wc, 'fullscreen', answer, { requestingUrl: wc.getURL(), isMainFrame: true });
    } catch (e) {
      answer(false);
      throw e;
    }
  }
  /** The window fills the screen now, or no longer does: the page that asked for it is told. */
  _pageFullScreenChanged() {
    const page = this._fullScreenPage;
    if (!page) return;
    if (!this._fullscreen) return this._endPageFullScreen();
    if (page.told) return;
    page.told = true;
    clearTimeout(page.late);
    this.emit('enter-html-full-screen');
    page.wc.emit('enter-html-full-screen');
    if (!page.wc._win._destroyed) page.wc._win._toPage({ t: 'fullscreen', on: true });
  }
  _endPageFullScreen() {
    const page = this._fullScreenPage;
    if (!page) return;
    this._fullScreenPage = null;
    clearTimeout(page.late);
    page.off();
    if (!page.was && this._fullscreen) this.setFullScreen(false);
    if (page.told) {
      this.emit('leave-html-full-screen');
      page.wc.emit('leave-html-full-screen');
    }
    if (page.wc._win && !page.wc._win._destroyed) page.wc._win._toPage({ t: 'fullscreen', on: false });
  }
  _toPage(msg) {
    if (this._destroyed) return;
    // (What reaches the page's preload reaches it too when it runs with Node, here.)
    if (msg.t === 'send' && this.webContents._nodePreload) this.webContents._nodePreload.toRenderer(msg);
    if (this._link) this._link.sendJson(TO_WINDOW.TO_PAGE, msg);
    else this._queue.push([TO_WINDOW.TO_PAGE, msg]);
  }
  _sendPort(id, message, transfer) {
    const ids = (transfer || []).map((p) => ports.transferTo(this._endpoint, p));
    this._toPage({ t: 'port', p: id, m: codec.encode(message), ports: ids });
  }
  /** One of the system's dialogs with this window as its parent: the paths chosen (none if cancelled). */
  _dialog(kind, options) {
    if (!this._child || this._destroyed) return Promise.reject(new Error('unbound-electron: the window has no page yet'));
    return new Promise((resolve, reject) => {
      const id = this._nextDialog++;
      this._dialogs.set(id, { resolve, reject });
      this._command({ op: 'dialog', id, kind, options });
    });
  }
  /**
   * The page shown is left: another takes its place, or what drew it is gone. What it was asked (`executeJavaScript`) and
   * its last events are waited for, LAST_ANSWERS and LAST_EVENTS at most; `end` ends it. The next page starts meanwhile.
   * (The answer of a script that clicks a link comes 1 ms after the navigation it started: 9 in 120 were lost with the
   * page, and nothing told their caller.) What it says until its link closes is still heard, as its own (`_frame`).
   * `dropped`: the window that draws it is told to drop it, and has it run them then (`viewPageDrop`).
   */
  _leavePage(end = () => {}, dropped = false) {
    const link = this._link;
    this._link = null;
    // (The page's ports went with it.)
    ports.endpointGone(this._endpoint);
    if (!link) {
      end();
      return;
    }
    const wc = this.webContents;
    const asked = wc._execs;
    wc._execs = new Map();
    let timer = null;
    let over = false;
    const finish = () => {
      if (over) return;
      over = true;
      clearTimeout(timer);
      refuseAll(asked);
      link.close();
      end();
      // (It may have asked, before it was ended, what its socket still brings: what is there by the end of this time is read
      // first, however late this process comes to it.)
      setTimeout(() => setImmediate(() => (link.left.over = true)), LAST_ANSWERS).unref();
    };
    // (A page that listens to none of its last events and answered all it was asked is ended at once; one that went by
    // itself, once the script that sent it is through: what it said next was lost, its window ended as it spoke.)
    const { hears } = link.page;
    const speaks = hears || link.goes === true;
    const frame = leftFrame(link.page, wc.id);
    link.page.leave(frame, wc._subframes);
    link.left = { frame, asked, answered: () => speaks || asked.size || finish(), over: false };
    if (link.closed || (!asked.size && !speaks)) {
      finish();
      return;
    }
    const late = () => {
      refuseAll(asked);
      timer = setTimeout(finish, LAST_EVENTS - LAST_ANSWERS);
    };
    timer = setTimeout(hears ? late : finish, LAST_ANSWERS);
    link.once('close', finish);
    if (!speaks) return;
    // (Nothing of it runs after them: it answers no more.)
    link.once('left', finish);
    if (!dropped) link.sendJson(TO_WINDOW.COMMAND, { op: 'leave' });
  }
  /** The page is asked to go: its `beforeunload` (`own` false: its iframes', its own script having told it). Its answer is
   *  not waited for, nor obeyed: `will-prevent-unload` is not there (docs/electron-compat.md). */
  _askToGo(own = true) {
    const link = this._link;
    if (link && link.page && link.page.hears) link.sendJson(TO_WINDOW.COMMAND, { op: 'beforeunload', ...(own ? {} : { frames: true }) });
  }
  _kill() {
    const into = this._hostWindow;
    // (A page host's page drawn in its window: that page ends. One running in its own FrogLight: below, as a window's.)
    if (into && !this._remote) {
      this._leavePage(undefined, true);
      into._unhost(this, true);
      return;
    }
    const child = this._child;
    if (!child) return;
    // (The views' pages it drew go with their links: its next FrogLight opens them again, _attach.)
    this._closeHostedLinks();
    this._leavePage(() => {
      try {
        child.kill();
      } catch {}
    });
  }
  _gone() {
    if (this._destroyed) return;
    this._destroyed = true;
    this._leave();
    this._endAhead(this._ahead);
    this._cool();
    windows.delete(this.id);
    pageHosts.delete(this);
    if (focusedWindow === this) focusedWindow = null;
    for (const d of this._dialogs.values()) d.resolve([]);
    this._dialogs.clear();
    ports.endpointGone(this._endpoint);
    if (this._hostWindow) this._hostWindow._unhost(this);
    // (The views' pages it drew stop with its FrogLight: loaded again, or put in another window, they start again.)
    this._closeHostedLinks();
    for (const host of this._hosted) if (host._hostWindow === this) host._hostWindow = null;
    this._hosted.clear();
    this.webContents._gone();
    this.emit('closed');
    if (!this._pageHost) lazy.app._windowGone(this);
  }

  // ---- Closing ----
  close() {
    if (this._destroyed || this._closing) return;
    const e = cancelable();
    this.emit('close', e);
    if (e.defaultPrevented) {
      lazy.app._closePrevented(this);
      return;
    }
    // (Its page's events come after `close` and before `closed`, as Electron's; a page that listens to none, or does not
    // come back from them, holds the window no longer than any page that is left. `destroy()` runs none of them.)
    const link = this._link;
    if (this._destroyed || !link || link.closed || !link.page || !link.page.hears) {
      this.destroy();
      return;
    }
    this._closing = true;
    const gone = () => {
      clearTimeout(timer);
      this.destroy();
    };
    const timer = setTimeout(gone, LAST_EVENTS);
    link.once('left', gone);
    link.once('close', gone);
    // (Out of sight first, whatever time they take: the window by its FrogLight, a view's page that runs in its own by the
    // window that shows it.)
    if (this._remote && this._hostWindow) this._hostWindow._unhost(this);
    link.sendJson(TO_WINDOW.COMMAND, { op: 'leave', close: true });
  }
  destroy() {
    if (this._destroyed) return;
    const child = this._child;
    if (this._link) this._link.sendJson(TO_WINDOW.COMMAND, { op: 'destroy' });
    if (child) {
      const timer = setTimeout(() => {
        try {
          child.kill();
        } catch {}
      }, 2000);
      timer.unref();
      child.once('exit', () => clearTimeout(timer));
    }
    this._gone();
  }
  isDestroyed() {
    return this._destroyed;
  }

  // ---- State ----
  setTitle(title) {
    this._title = String(title);
    this._command({ op: 'setTitle', title: this._title });
  }
  getTitle() {
    return this._title;
  }
  getBounds() {
    const b = this._bounds;
    return { x: b.x ?? 0, y: b.y ?? 0, width: b.width, height: b.height };
  }
  // `animate` is Electron's: on macOS the window glides to its new frame as AppKit's
  // setFrame:display:animate: does; elsewhere it is accepted and the window moves at once.
  setBounds(bounds, animate) {
    this._bounds = { ...this._bounds, ...bounds };
    const command = { op: 'setBounds', ...bounds };
    if (animate) command.animate = true;
    this._command(command);
  }
  getContentBounds() {
    return this.getBounds();
  }
  setContentBounds(b, animate) {
    this.setBounds(b, animate);
  }
  getNormalBounds() {
    return this.getBounds();
  }
  getSize() {
    return [this._bounds.width, this._bounds.height];
  }
  setSize(width, height, animate) {
    this.setBounds({ width, height }, animate);
  }
  getContentSize() {
    return this.getSize();
  }
  setContentSize(width, height, animate) {
    this.setSize(width, height, animate);
  }
  getPosition() {
    return [this._bounds.x ?? 0, this._bounds.y ?? 0];
  }
  setPosition(x, y, animate) {
    this.setBounds({ x, y }, animate);
  }
  center() {
    const area = require('./system.cjs').screen.getPrimaryDisplay().workArea;
    this.setPosition(Math.round(area.x + (area.width - this._bounds.width) / 2), Math.round(area.y + (area.height - this._bounds.height) / 2));
  }
  setMinimumSize(width, height) {
    this._min = { width, height };
    this._command({ op: 'setSizeLimits', minWidth: width, minHeight: height, maxWidth: this._max.width, maxHeight: this._max.height });
  }
  getMinimumSize() {
    return [this._min.width, this._min.height];
  }
  setMaximumSize(width, height) {
    this._max = { width, height };
    this._command({ op: 'setSizeLimits', minWidth: this._min.width, minHeight: this._min.height, maxWidth: width, maxHeight: height });
  }
  getMaximumSize() {
    return [this._max.width, this._max.height];
  }
  show() {
    this._visible = true;
    this._minimized = false;
    this._command({ op: 'show' });
  }
  showInactive() {
    this._visible = true;
    this._command({ op: 'showInactive' });
  }
  hide() {
    this._visible = false;
    this._command({ op: 'hide' });
  }
  isVisible() {
    return this._visible && !this._minimized;
  }
  focus() {
    this._command({ op: 'focus' });
  }
  blur() {
    this._command({ op: 'blur' });
  }
  isFocused() {
    return this._focused;
  }
  minimize() {
    this._command({ op: 'minimize' });
  }
  restore() {
    this._command({ op: 'restore' });
  }
  isMinimized() {
    return this._minimized;
  }
  maximize() {
    this._command({ op: 'maximize' });
  }
  unmaximize() {
    this._command({ op: 'unmaximize' });
  }
  isMaximized() {
    return this._maximized;
  }
  setFullScreen(flag) {
    this._fullscreen = !!flag;
    this._command({ op: 'setFullScreen', flag: !!flag });
  }
  isFullScreen() {
    return this._fullscreen;
  }
  setSimpleFullScreen(flag) {
    this.setFullScreen(flag);
  }
  isSimpleFullScreen() {
    return this._fullscreen;
  }
  isNormal() {
    return !this._maximized && !this._minimized && !this._fullscreen;
  }
  setKiosk(flag) {
    this._kiosk = !!flag;
    this.setFullScreen(flag);
  }
  isKiosk() {
    return this._kiosk;
  }
  isModal() {
    return this._modal;
  }
  getParentWindow() {
    return this._parent;
  }
  setParentWindow(parent) {
    this._parent = parent || null;
  }
  getChildWindows() {
    return [...windows.values()].filter((w) => w._parent === this);
  }
  setMenu(menu) {
    this._menu = menu;
  }
  removeMenu() {
    this._menu = null;
  }
  setMenuBarVisibility(v) {
    this._menuBarVisible = !!v;
  }
  isMenuBarVisible() {
    return this._menuBarVisible;
  }
  setAutoHideMenuBar(v) {
    this._autoHideMenuBar = !!v;
  }
  isMenuBarAutoHide() {
    return this._autoHideMenuBar;
  }
  setBackgroundColor(color) {
    this._backgroundColor = String(color);
    this._command({ op: 'setBackgroundColor', color: this._backgroundColor });
  }
  getBackgroundColor() {
    return this._backgroundColor;
  }
  setRepresentedFilename(f) {
    this._representedFilename = String(f);
    this._command({ op: 'setRepresentedFilename', filename: this._representedFilename });
  }
  getRepresentedFilename() {
    return this._representedFilename;
  }
  setDocumentEdited(e) {
    this._documentEdited = !!e;
    this._command({ op: 'setDocumentEdited', edited: !!e });
  }
  isDocumentEdited() {
    return this._documentEdited;
  }
  setAlwaysOnTop(flag) {
    this._alwaysOnTop = !!flag;
    this._command({ op: 'setAlwaysOnTop', flag: !!flag });
  }
  isAlwaysOnTop() {
    return this._alwaysOnTop;
  }
  setOpacity(o) {
    this._opacity = Number(o);
    this._command({ op: 'setOpacity', opacity: this._opacity });
  }
  getOpacity() {
    return this._opacity;
  }
  setResizable(v) {
    this._resizable = !!v;
    this._command({ op: 'setResizable', flag: !!v });
  }
  isResizable() {
    return this._resizable;
  }
  setMovable(v) {
    this._movable = !!v;
  }
  isMovable() {
    return this._movable;
  }
  setMinimizable(v) {
    this._minimizable = !!v;
  }
  isMinimizable() {
    return this._minimizable;
  }
  setMaximizable(v) {
    this._maximizable = !!v;
  }
  isMaximizable() {
    return this._maximizable;
  }
  setClosable(v) {
    this._closable = !!v;
  }
  isClosable() {
    return this._closable;
  }
  setFullScreenable(v) {
    this._fullScreenable = !!v;
  }
  isFullScreenable() {
    return this._fullScreenable;
  }
  setSkipTaskbar(v) {
    this._skipTaskbar = !!v;
  }
  setProgressBar(progress) {
    this._command({ op: 'setProgressBar', progress });
  }
  setOverlayIcon() {}
  setIcon() {}
  setHasShadow() {}
  hasShadow() {
    return true;
  }
  setVibrancy() {}
  setBackgroundMaterial() {}
  // The title bar (title-bar.cjs): the window is told each change; a window that keeps the system's title bar has
  // nothing to change. The buttons' are macOS's, as in Electron.
  setWindowButtonVisibility(visible) {
    if (process.platform !== 'darwin') return;
    this._titleBar.buttons = !!visible;
    this._titleBarChanged();
  }
  setWindowButtonPosition(position) {
    if (process.platform !== 'darwin') return;
    this._titleBar.position = titleBar.point(position);
    this._titleBarChanged();
  }
  getWindowButtonPosition() {
    return this._titleBar.position ? { ...this._titleBar.position } : null;
  }
  // (Electron's older names: {x: 0, y: 0} for where the system puts them.)
  setTrafficLightPosition(position) {
    this.setWindowButtonPosition(position && (position.x || position.y) ? position : null);
  }
  getTrafficLightPosition() {
    return this.getWindowButtonPosition() || { x: 0, y: 0 };
  }
  setTitleBarOverlay(options) {
    if (!this._titleBar.overlay) throw new Error('Titlebar overlay is not enabled');
    this._titleBar.overlay = titleBar.overlayOf(options || {}, this._titleBar.overlay) || this._titleBar.overlay;
    this._titleBarChanged();
  }
  _titleBarChanged() {
    // (Before the window is linked its INIT says the title bar as it is then.)
    const now = titleBar.describe(this._titleBar);
    if (now && this._link) this._command({ op: 'titleBar', titleBar: now });
  }
  setTouchBar() {}
  setSheetOffset() {}
  flashFrame() {}
  setThumbarButtons() {
    return true;
  }
  setThumbnailClip() {}
  setThumbnailToolTip() {}
  setAppDetails() {}
  setAspectRatio() {}
  setVisibleOnAllWorkspaces() {}
  isVisibleOnAllWorkspaces() {
    return false;
  }
  setIgnoreMouseEvents() {}
  setContentProtection() {}
  setFocusable() {}
  isFocusable() {
    return true;
  }
  setShape() {}
  previewFile() {}
  closeFilePreview() {}
  selectPreviousTab() {}
  selectNextTab() {}
  showAllTabs() {}
  mergeAllWindows() {}
  moveTabToNewWindow() {}
  toggleTabBar() {}
  addTabbedWindow() {}
  getNativeWindowHandle() {
    // (macOS: an NSView* of the main process standing over the FrogLight window, as Electron's is the window's own, for
    // an addon to present over: lib/cocoa.cjs. Elsewhere, and where it cannot be built, eight zero bytes.)
    return require('../cocoa.cjs').windowHandle(this) || Buffer.alloc(8);
  }
  hookWindowMessage() {}
  isWindowMessageHooked() {
    return false;
  }
  unhookWindowMessage() {}
  unhookAllWindowMessages() {}
  getMediaSourceId() {
    return `window:${this.id}:0`;
  }
  capturePage() {
    return this.webContents.capturePage();
  }
  invalidateShadow() {}
  addBrowserView() {}
  removeBrowserView() {}
  setBrowserView() {}
  getBrowserView() {
    return null;
  }
  getBrowserViews() {
    return [];
  }
  setTopBrowserView() {}
  /** The window's root view: a WebContentsView of its own webContents, as Electron's BrowserWindow has. */
  get contentView() {
    if (!this._contentView) {
      this._contentView = new (lazy.system.WebContentsView)({ webContents: this.webContents });
      this._contentView._window = this;
      const { width, height } = this.getContentBounds();
      this._contentView._bounds = { x: 0, y: 0, width, height };
    }
    return this._contentView;
  }
  setContentView(view) {
    if (this._contentView && this._contentView !== view) this._contentView._window = null;
    this._contentView = view || null;
    if (view) view._window = this;
    this._scheduleLayout();
  }
  getContentView() {
    return this.contentView;
  }
}

/** The WebContentsViews' page hosts (PAGE_HOST). */
const pageHosts = new Set();

/**
 * The WebContents of a WebContentsView: `webContents` when it is given one (a window's, or another view's), else a new
 * one, as Electron makes, its page held by a page host of its own. Its page is drawn in the window its view is in, at
 * the view's bounds (BrowserWindow._hostView); loaded while its view is in no window, it runs in a FrogLight window of
 * its own that is never shown, until the view is put in one (docs/electron-compat.md).
 */
function viewWebContents({ webContents, webPreferences } = {}) {
  if (webContents instanceof WebContents) return webContents;
  return new BrowserWindow({ show: false, webPreferences: { ...(webPreferences || {}) }, [PAGE_HOST]: true }).webContents;
}

/** The command that opens a page host's page in the window drawing it, at its view's size. */
function viewPageCommand(host) {
  const view = host.webContents._view;
  const b = view ? view._bounds : host._bounds;
  lazy.protocol.writeNow(host._site.file);
  lazy.protocol.nameAgain(host._site.file);
  return { op: 'viewPage', id: host.id, site: host._site.site, page: host._site.page, width: b.width, height: b.height, ...host._viewGiven };
}

/**
 * The view tree of `views` changed (a child added or removed, bounds, visibility, colour): their windows lay it out.
 * `over`: the seconds the change is reached in (View.animate; 0: at once).
 */
function viewsChanged(over, ...views) {
  const seen = new Set();
  for (const v of views) {
    const win = viewWindow(v);
    if (win && !seen.has(win)) {
      seen.add(win);
      if (over > 0) win._layoutOver = over;
      win._scheduleLayout();
    }
  }
}

/**
 * UNBOUND_ELECTRON_TRACE_VIEWS: a window's views as it lays them out, bottom to top, each time that changes (on stderr):
 * each one's page, whether it is shown (`states`: hidden itself or by a parent), its box and its clip in the window.
 */
function traceViews(win, views, states) {
  const pages = new Map([...win._hosted].map((h) => [h.id, h]));
  const line = views
    .map((v, i) => {
      const page = pages.get(v.id);
      const url = page && page.webContents ? page.webContents.getURL() : '';
      const box = `${v.x},${v.y} ${v.width}x${v.height}`;
      const clipped = v.clip.width !== v.width || v.clip.height !== v.height ? ` clipped to ${v.clip.x},${v.clip.y} ${v.clip.width}x${v.clip.height}` : '';
      return `\n  view ${v.id} ${states[i]} at ${box}${clipped}: ${url}`;
    })
    .join('');
  if (line === win._tracedViews) return;
  win._tracedViews = line;
  process.stderr.write(`unbound-electron: window ${win.id}'s views (${views.length})${line}\n`);
}

/** The BrowserWindow a view is in (through its parents), or null. */
function viewWindow(view) {
  for (let v = view; v; v = v._parent) if (v._window) return v._window instanceof BrowserWindow && !v._window._destroyed ? v._window : null;
  return null;
}

/** What a file its page names is for, as webRequest names the types: by what asks for it, which the window's host says
 * (`msg.for`, lilyframe-compiler's `site::AskedAs`; a module and a picture have a member of their own), never by how its address
 * ends: a sheet at `/css?family=…` is one, and a script at `/collect.png`. */
const TYPES = { __proto__: null, style: 'stylesheet', script: 'script', worker: 'script', imported: 'script', font: 'font', video: 'media', audio: 'media' };
function typeAsked(msg) {
  if (msg.document) return 'subFrame';
  if (msg.module) return 'script';
  return msg.image ? 'image' : TYPES[msg.for] || 'other';
}

/**
 * The windows' page for `url`: the folder FrogLight serves (`site`) and the page in it, or null. `context` is the
 * requester ({ webContents, resourceType }), for the session's webRequest listeners (lib/electron/protocol.cjs).
 * `folder`: the one a file's page that goes to this one was served from, which serves this one too.
 */
async function resolvePage(url, context = null, folder = null) {
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  let file = null;
  const told = { keep: true };
  if (parsed.protocol === 'file:') {
    file = fileURLToPath(parsed);
  } else {
    file = await lazy.protocol.resolveToFile(url, context, told);
  }
  const { keep } = told;
  if (!file || (!lazy.protocol.isUnwritten(file) && !fs.existsSync(file))) return null;
  const query = parsed.search || '';
  const hash = parsed.hash || '';
  // A page the scheme's handler answered with bytes: served from the spool that mirrors its scheme, at its address, so
  // that its relative addresses are the handler's too (the window maps <spool>/<scheme>/<host> back to <scheme>://<host>).
  if (parsed.protocol !== 'file:') {
    const mirror = lazy.protocol.spoolSite(url);
    if (mirror && isInside(file, mirror.root)) {
      const page = path.relative(mirror.root, file).split(path.sep).join('/') + query + hash;
      return { site: mirror.root, page, file, keep, picture: told.picture, schemeSite: { root: mirror.root, base: mirror.base } };
    }
  }
  // The folder served: UNBOUND_ELECTRON_SITE, else the app's folder when the page is in it (an Electron page reads the
  // app's other files by URL), else the page's own folder.
  const appPath = lazy.app.getAppPath();
  let site = folder || (process.env.UNBOUND_ELECTRON_SITE ? path.resolve(process.env.UNBOUND_ELECTRON_SITE) : null);
  if (!site || !isInside(file, site)) site = isInside(file, appPath) ? appPath : path.dirname(file);
  const page = path.relative(site, file).split(path.sep).join('/') + query + hash;
  return { site, page, file, keep, picture: told.picture };
}

/** The most documents of iframes a page keeps the addresses of (`_askers`): as many as a page's history has steps, several
 *  times over. */
const MOST_ASKERS = 256;

/** A form's body a page posts ({ type, body in base64 }), as loadPage takes it. */
function postOf(post) {
  if (!post || typeof post.body !== 'string') return {};
  const type = String(post.type || '').replace(/[\r\n]/g, '') || 'application/x-www-form-urlencoded';
  return { method: 'POST', headers: { 'Content-Type': type }, body: Buffer.from(post.body, 'base64'), cache: 'validate' };
}

/** Whether an answer leaves the page where it is: nothing in it, or a file to keep rather than show. */
const showsNothing = ({ status, headers = {} }) =>
  status === 204 || status === 205 || Object.entries(headers).some(([k, v]) => /^content-disposition$/i.test(k) && /^\s*attachment/i.test(String(v)));

/** The origins of the pages around `frame`, the nearest first, as WebFrameMain's `origin` says them ('null': an opaque one). */
function originsAround(frame) {
  const out = [];
  for (let f = frame; f; f = f.parent) {
    if (f !== frame) out.push(f.origin);
    if (f._apart) out.push('null');
  }
  return out;
}

/** The page of the web a window loaded (protocol.loadPage's answer) as resolvePage gives a page: the spool's mirror of its site. */
function remoteSite(loaded) {
  const mirror = lazy.protocol.spoolSite(loaded.url, loaded.folder);
  let rest = '';
  try {
    const u = new URL(loaded.url);
    rest = u.search + u.hash;
  } catch {}
  if (mirror && isInside(loaded.file, mirror.root)) {
    const page = path.relative(mirror.root, loaded.file).split(path.sep).join('/') + rest;
    // (`files`: where its scripts, sheets and images are kept, beside it: the same site.)
    return { site: mirror.root, page, file: loaded.file, schemeSite: { root: mirror.root, base: mirror.base, files: lazy.protocol.spoolSite(loaded.url, lazy.protocol.filesOf(loaded.folder)).root }, network: true };
  }
  // (A body the mirror could not hold at its place: its own folder, its relative addresses still asked by address.)
  return { site: path.dirname(loaded.file), page: path.basename(loaded.file) + rest, file: loaded.file, network: true };
}

/**
 * A frame's origin as Electron's WebFrameMain gives it: Chromium's url::Origin serialized (url/origin.cc, Serialize), not
 * the WHATWG URL's, which is "null" for file: and for any scheme it does not know. A file: page's origin is "file://", a
 * page of a scheme registered as standard has a tuple origin of its own (scheme://host[:port]), a blob: address has its
 * inner address's, and any other is opaque ("null"). Apps check it: Claude desktop refuses IPC from an opaque origin.
 */
function frameOrigin(url) {
  let u;
  try {
    u = new URL(String(url));
  } catch {
    return 'null';
  }
  if (u.protocol === 'file:') return 'file://';
  if (u.protocol === 'blob:') return u.origin !== 'null' ? u.origin : frameOrigin(u.pathname);
  const scheme = u.protocol.slice(0, -1).toLowerCase();
  if (u.origin === 'null' && u.host && lazy.protocol.schemesWith('standard').includes(scheme)) return `${scheme}://${u.host.toLowerCase()}`;
  return u.origin;
}

/**
 * The address a page's document.cookie is for: the one it says when it is of its frame's origin, else its frame's (an
 * iframe's own when `frame` is one of its subframes, the window's page's otherwise).
 */
function pageCookieURL(wc, url, frame = null) {
  const own = frame ? frame.url : wc._url;
  try {
    if (url && new URL(String(url)).origin === new URL(own).origin) return String(url);
  } catch {}
  return own;
}

/** Routing ids of subframes: after every WebContents' id (a main frame's routing id is its WebContents' id). */
let nextSubframeId = 1 << 20;
// What a window is told of a view's session: its number in this process, the same for the pages of one session only (a
// window shows a page's picture for another's, for a moment, only between those).
const sessionNumbers = new WeakMap();
let sessionsNumbered = 0;
function sessionNumber(session) {
  if (!sessionNumbers.has(session)) sessionNumbers.set(session, ++sessionsNumbered);
  return sessionNumbers.get(session);
}

/**
 * An iframe of `wc`'s page, as Electron's WebFrameMain gives it (shell/browser/api/electron_api_web_frame_main.cc):
 * its url, name, origin, parent and top, its frames, its routing id, token and process (its page's: Chromium without
 * site isolation keeps an iframe in its page's process, as LilyFrame does). It has no preload (Electron runs a preload in
 * a subframe only with nodeIntegrationInSubFrames), so what is sent to it has no listener there; and running a script
 * in it (executeJavaScript) is not supported: the promise is rejected.
 */
function subframe(wc, parent, name, url) {
  const routingId = nextSubframeId++;
  const frame = {
    _url: url,
    get url() {
      return frame._url;
    },
    name,
    get origin() {
      // (A sandboxed frame's, without allow-same-origin: "null", as WebFrameMain's origin serializes an opaque one.)
      return frame._opaque ? 'null' : frameOrigin(frame._url);
    },
    parent,
    get top() {
      return wc.mainFrame;
    },
    get frames() {
      return wc._subframes.filter((f) => f.parent === frame);
    },
    get framesInSubtree() {
      const out = [frame];
      for (let i = 0; i < out.length; i++) out.push(...wc._subframes.filter((f) => f.parent === out[i]));
      return out;
    },
    routingId,
    frameTreeNodeId: routingId,
    frameToken: require('node:crypto').randomUUID(),
    get processId() {
      return wc.getProcessId();
    },
    get osProcessId() {
      return wc.getOSProcessId();
    },
    visibilityState: 'visible',
    detached: false,
    send() {},
    postMessage() {},
    executeJavaScript: () => Promise.reject(new Error('unbound-electron: executeJavaScript in a subframe is not supported')),
    ipc: new IpcMain(),
    isDestroyed: () => frame.detached || wc._destroyed,
    reload: () => false,
    _detach() {
      frame.detached = true;
    },
  };
  return frame;
}

/**
 * The answer to a window's request that takes its body as bytes: whole (`bytes`), or as the network brings it (`body`,
 * respond's answer with a `stream`). Its `signal` aborts when the window wants it no more (FORGET) or is gone.
 */
class RawAnswer {
  constructor(link, idBytes) {
    this.link = link;
    this.idBytes = idBytes;
  }
  /** The requests of `link` under way that can be stopped, by their ids. */
  static under(link) {
    if (!link.requests) {
      link.requests = new Map();
      link.once('close', () => {
        for (const stop of link.requests.values()) if (!stop.outlives) stop.abort();
      });
    }
    return link.requests;
  }
  static forget(link, idBytes) {
    const stop = link.requests && link.requests.get(idBytes.toString('hex'));
    if (stop) stop.abort();
  }
  get signal() {
    if (!this._stop) RawAnswer.under(this.link).set(this.idBytes.toString('hex'), (this._stop = new AbortController()));
    return this._stop.signal;
  }
  /** Of a request that outlives its page: `stop` stops it, its script's or its page's (`Page`), not the link's close. */
  outliving(stop) {
    RawAnswer.under(this.link).set(this.idBytes.toString('hex'), (this._stop = Object.assign(stop, { outlives: true })));
    return stop;
  }
  done() {
    if (this._stop) this.link.requests.delete(this.idBytes.toString('hex'));
  }
  bytes(text, bytes) {
    this.link.replyBytes(this.idBytes, text, bytes);
  }
  /** Rejects when the body fails midway, the window told so. */
  async body(text, { stream, length = 0, keep = null, ended = () => {} }) {
    let kept = keep ? [] : null;
    let size = 0;
    const piece = (bytes) => {
      if (!kept) return;
      size += bytes.length;
      if (size > keep.most) kept = null;
      else kept.push(bytes);
    };
    try {
      await this.link.replyStream(this.idBytes, text, stream, length, kept && piece);
    } catch (e) {
      ended(e);
      throw e;
    }
    ended(null);
    if (kept && !this.link.closed) keep.write(Buffer.concat(kept, size));
  }
}
/** The answer nobody reads, a beacon's: the window told of it at its headers, its body let go. */
class UnreadAnswer extends RawAnswer {
  bytes(text) {
    this.link.reply(this.idBytes, text);
  }
  async body(text, { stream, ended = () => {} }) {
    this.link.reply(this.idBytes, text);
    let size = 0;
    let failed = null;
    try {
      for await (const bytes of stream) if ((size += bytes.length) > KEPT_ALIVE.unread) break;
    } catch (e) {
      failed = e;
    }
    ended(failed);
  }
}

/** The windows told whether their session listens to requests of the web, by their links. */
const followed = new Map();
/** Whether the session of a window does now; the window is told when that changes, as long as `link` is open. */
function followsFilter(link, session) {
  const one = { session, said: session._filtersWeb };
  if (!followed.has(link)) link.once('close', () => followed.delete(link));
  followed.set(link, one);
  lazy.protocol.hearing.add(tellFilters);
  return one.said;
}
function tellFilters() {
  for (const [link, one] of followed) {
    const now = one.session._filtersWeb;
    if (now !== one.said) link.send(TO_WINDOW.FILTERED, Buffer.from([(one.said = now) ? 1 : 0]));
  }
}

/** A fetch's cache modes, but for the usual one (http-cache.cjs). */
const FETCH_CACHE = new Set(['no-store', 'reload', 'no-cache', 'force-cache', 'only-if-cached']);

/**
 * A window's fetch() or XMLHttpRequest ({ url, method, headers, body, credentials, mode }) of the app's scheme or of
 * the web, answered as the window's fetch reads it ({ status, statusText, headers, body64, url, redirected, type });
 * `null` (the fetch fails: a TypeError) when a webRequest listener cancelled it, the network failed it or CORS refused
 * it. With `destination` `image`, the JS bridge's img of another origin (never a page's fetch, whose destination is
 * `empty`), an opaque answer keeps its bytes for the bridge's decoder, `noStore` says what its headers,
 * not told, did, and a refusal is `{ status: 0, failed: true }`.
 * `context` as resolvePage's. `raw` (a RawAnswer): given the answer without its body and the body, as bytes or as it
 * comes (a page's fetch and a media element's request, which take them as they are), `null` returned then; it has its own
 * signal, a request without it `signal`.
 */
async function protocolFetch(request, context = null, raw = null, signal = null) {
  try {
    return await fetchForPage(request, context, raw, signal);
  } finally {
    if (raw) raw.done();
  }
}

/** What a page's fetch says it comes from (`referrer`): nobody when it is empty, an address of its page's own origin; of
 *  any other, and when it says nothing, its page. */
function fetchReferrer(referrer, context) {
  if (typeof referrer !== 'string' || !context) return {};
  if (referrer === '') return { referrer: '' };
  const origin = lazy.protocol.originOf(referrer);
  return !context.opaque && origin && origin === lazy.protocol.originOf(context.initiator) ? { referrer } : {};
}

async function fetchForPage({ url, method, headers, body, body64, credentials, mode, destination, cache, redirect, referrer, socket, unread }, context, raw, signal) {
  // (A WebSocket its page is about to open: whether it goes, and with which headers.)
  if (socket === true) {
    const more = await lazy.protocol.socketAsked(String(url), context);
    return JSON.stringify(more && { status: 101, statusText: 'Switching Protocols', headers: more });
  }
  // (What it is for, as webRequest names it.)
  context = { ...context, resourceType: { image: 'image', video: 'media', audio: 'media', font: 'font' }[destination] || (unread ? 'ping' : 'xhr') };
  const said = (answer, bytes) => {
    if (!raw) return JSON.stringify({ ...answer, body64: bytes.toString('base64') });
    raw.bytes(JSON.stringify(answer), bytes);
    return null;
  };
  // (A body that is no ASCII text comes in base64, `body64`: its bytes sent as the page gave them.)
  const sent = typeof body64 === 'string' ? Buffer.from(body64, 'base64') : body == null ? null : String(body);
  // (`destination` image: the JS bridge's img of another origin, asked as Blink's img asks it, its opaque answer's bytes
  // kept for its decoder; any other a page's fetch's own, `empty`.)
  // (video, audio: a media element's, asked piece by piece for its player, answered as an img's is.)
  const image = ['image', 'video', 'audio'].includes(destination) ? { destination } : {};
  if (raw) raw.link.widenSoon();
  const r = await lazy.protocol.respond(String(url), { method, headers: headers || {}, body: sent, context, credentials, mode, cache: FETCH_CACHE.has(cache) ? cache : null, ...(redirect === 'error' ? { redirect } : redirect === 'manual' ? { redirect: 'told' } : {}), ...image, ...fetchReferrer(referrer, context), ...(raw ? { stream: 'page', signal: raw.signal } : signal ? { signal } : {}) });
  const notFound = JSON.stringify({ status: 404, statusText: 'Not Found', headers: {} });
  // (An img's request cancelled or failed: an answer that says so, which the bridge tells from a host that does not
  // fetch the web, and fires the img's error event for, as Blink's does on CORS's refusal; a fetch's, none: a TypeError.)
  const refused = image.destination ? JSON.stringify({ status: 0, statusText: '', headers: {}, failed: true }) : 'null';
  if (!r) return notFound;
  if (r.blocked) return refused;
  // (What the console of a browser says: CORS's refusal, the network's error; nothing of a request its page stopped.)
  const failed = (failure, why) => {
    if (raw && raw.signal.aborted) return;
    lazy.protocol.toldFailed(url, { failed: failure, console: why }, context);
  };
  if (r.failed) {
    failed(r.failed, r.console);
    return refused;
  }
  if (r.file) {
    let bytes;
    try {
      bytes = fs.readFileSync(r.file);
    } catch {
      return notFound;
    }
    return said({ status: 200, statusText: 'OK', headers: { 'content-type': contentType(r.file) } }, bytes);
  }
  // (A redirect the page asked to see: no more than that there is one. After one, its answer is not told from the first's.)
  if (r.sentOn) return said({ status: 0, statusText: '', headers: {}, type: 'opaqueredirect' }, Buffer.alloc(0));
  const where = r.url && r.url !== String(url) ? { url: r.url } : {};
  const type = r.opaque ? 'opaque' : context && context.initiator && (context.opaque || !/^file:/i.test(context.initiator)) && /^https?:/i.test(String(url)) && [String(url), ...(r.url ? [r.url] : [])].some((at) => lazy.protocol.originOf(at) !== lazy.protocol.originOf(context.initiator)) ? 'cors' : 'basic';
  const answer = { status: r.status, statusText: r.statusText, headers: r.headers, ...where, ...(r.redirected ? { redirected: true } : {}), type, ...(r.behind ? { behind: r.behind } : {}), ...(r.noStore && destination === 'image' ? { noStore: true } : {}) };
  if (!r.stream) return said(answer, r.bytes || Buffer.alloc(0));
  try {
    await raw.body(JSON.stringify(answer), r);
  } catch (e) {
    failed(require('./network.cjs').netError(e));
  }
  return null;
}

const CONTENT_TYPES = { '.html': 'text/html', '.htm': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp', '.wasm': 'application/wasm', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf' };
function contentType(file) {
  return CONTENT_TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream';
}

function isInside(file, folder) {
  const rel = path.relative(folder, file);
  return rel !== '' && !rel.startsWith('..') && !path.isAbsolute(rel);
}

const webContentsModule = {
  getAllWebContents: () => [...contents.values()],
  getFocusedWebContents: () => {
    const w = BrowserWindow.getFocusedWindow();
    return w ? w.webContents : null;
  },
  fromId: (id) => contents.get(id) || null,
  fromFrame: (frame) => [...contents.values()].find((wc) => wc.mainFrame === frame || wc._subframes.includes(frame)),
  fromDevToolsTargetId: () => null,
  create: () => {
    throw new Error('unbound-electron: webContents.create is not supported (a window is needed)');
  },
};

/** Every frame of every page: each page's main frame and the iframes its window loaded. */
const allFrames = () => [...contents.values()].flatMap((wc) => [wc.mainFrame, ...wc._subframes]);

/** webFrameMain: a page's frame (its main frame or an iframe of it), by its process and routing ids or its token. */
const webFrameMainModule = {
  fromId: (processId, routingId) => allFrames().find((f) => f.processId === processId && f.routingId === routingId),
  fromFrameToken: (processId, frameToken) => allFrames().find((f) => f.processId === processId && f.frameToken === frameToken) || null,
};

module.exports = { setColorScheme, BrowserWindow, WebContents, webContents: webContentsModule, webFrameMain: webFrameMainModule, resolvePage, typeAsked, protocolFetch, ensureServer, prepareWindow, viewWebContents, viewWindow, viewsChanged, _windows: windows, _pageHosts: pageHosts };
