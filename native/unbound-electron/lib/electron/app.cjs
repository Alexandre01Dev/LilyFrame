'use strict';
// app: the main process's life (ready, quit), its paths, its name, and the command line Chromium would have read.
//
// `ready` is emitted once the app's main module has run (its top level, an ES module's awaits included), as Electron
// emits it after the main script's first turn; an ES module that awaits `app.whenReady()` at its top level gets it at
// once instead (it would wait for itself otherwise). The process stays alive until `app.quit()` or `app.exit()`, as
// Electron's does, even with no window.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { EventEmitter } = require('node:events');

const lazy = {
  get windows() {
    return require('./windows.cjs');
  },
  get menu() {
    return require('./menu.cjs');
  },
  get system() {
    return require('./system.cjs');
  },
};

function cancelable() {
  const e = {
    defaultPrevented: false,
    preventDefault() {
      e.defaultPrevented = true;
    },
  };
  return e;
}

function appDataFolder() {
  if (process.platform === 'darwin') return path.join(os.homedir(), 'Library', 'Application Support');
  if (process.platform === 'win32') return process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming');
  return process.env.XDG_CONFIG_HOME || path.join(os.homedir(), '.config');
}

function readPackage(folder) {
  try {
    return JSON.parse(fs.readFileSync(path.join(folder, 'package.json'), 'utf8'));
  } catch {
    return {};
  }
}

/** A language as a BCP 47 tag (`fr_BE.UTF-8` → fr-BE); null for what names none. */
function languageTag(name) {
  const tag = String(name || '').replace(/[.@].*$/, '').replace(/_/g, '-');
  try {
    return /^[a-z]{2,3}(-|$)/i.test(tag) ? Intl.getCanonicalLocales(tag)[0] : null;
  } catch {
    return null;
  }
}

/** The user's languages, the preferred first: macOS's list (Node knows none of it), elsewhere the locale Node runs in. */
function systemLanguages() {
  let names = [process.env.UNBOUND_ELECTRON_LOCALE];
  if (!names[0] && process.platform === 'darwin') {
    try {
      const said = execFileSync('/usr/bin/defaults', ['read', '-g', 'AppleLanguages'], { encoding: 'utf8', timeout: 5000, stdio: ['ignore', 'pipe', 'ignore'] });
      names = said.match(/[a-z][\w-]*/gi) || [];
    } catch {}
  }
  const tags = [...new Set(names.map(languageTag).filter(Boolean))];
  return tags.length ? tags : [Intl.DateTimeFormat().resolvedOptions().locale || 'en-US'];
}

class CommandLine {
  constructor() {
    this._switches = new Map();
    this._args = [];
  }
  appendSwitch(name, value) {
    this._switches.set(String(name), value === undefined ? '' : String(value));
  }
  appendArgument(arg) {
    this._args.push(String(arg));
  }
  hasSwitch(name) {
    return this._switches.has(String(name)) || process.argv.some((a) => a === `--${name}` || a.startsWith(`--${name}=`));
  }
  getSwitchValue(name) {
    if (this._switches.has(String(name))) return this._switches.get(String(name));
    const arg = process.argv.find((a) => a.startsWith(`--${name}=`));
    return arg ? arg.slice(name.length + 3) : '';
  }
  removeSwitch(name) {
    this._switches.delete(String(name));
  }
}

class Dock {
  constructor() {
    this._badge = '';
    this._visible = true;
    this._menu = null;
  }
  bounce() {
    return 0;
  }
  cancelBounce() {}
  downloadFinished() {}
  setBadge(text) {
    this._badge = String(text);
  }
  getBadge() {
    return this._badge;
  }
  hide() {
    this._visible = false;
  }
  show() {
    this._visible = true;
    return Promise.resolve();
  }
  isVisible() {
    return this._visible;
  }
  setMenu(menu) {
    this._menu = menu;
  }
  getMenu() {
    return this._menu;
  }
  setIcon() {}
}

class App extends EventEmitter {
  constructor() {
    super();
    this._appPath = process.cwd();
    this._package = {};
    this._name = null;
    this._version = null;
    this._paths = new Map();
    this._locale = null; // the language it chose, null for the user's
    this._languages = null; // the user's, once read
    this._ready = false;
    this._readyWaiters = [];
    this._mainLoading = false;
    this._quitting = false;
    this._finished = false;
    this._exitCode = 0;
    this._keepAlive = null;
    this._hidden = false;
    this._badgeCount = 0;
    this._aboutOptions = {};
    this._loginItem = { openAtLogin: false, openAsHidden: false, wasOpenedAtLogin: false, wasOpenedAsHidden: false, restoreState: false, status: 'not-registered', executableWillLaunchAtLogin: false, launchItems: [] };
    this._accessibility = false;
    this._instance = null;
    this._launcher = null;
    this.commandLine = new CommandLine();
    this.isPackaged = require('../register.cjs').packaged();
    this._userAgentFallback = null;
    this.runningUnderARM64Translation = false;
    this.runningUnderRosettaTranslation = false;
    this.allowRendererProcessReuse = true;
    if (process.platform === 'darwin') this.dock = new Dock();
  }

  /** Electron's global fallback user agent, of the sessions and pages without one of their own: the default until set. */
  get userAgentFallback() {
    return this._userAgentFallback || require('./versions.cjs').userAgent(this);
  }
  set userAgentFallback(ua) {
    this._userAgentFallback = ua ? String(ua) : null;
  }

  // ---- The launcher's ----
  _setAppPath(folder) {
    this._appPath = path.resolve(folder);
    this._package = readPackage(this._appPath);
  }
  /** The main module is being loaded: `ready` waits for it. */
  _mainStarted() {
    this._mainLoading = true;
    // An Electron app lives until it quits, windows or not (a test that only requires the module does not).
    if (!this._keepAlive) this._keepAlive = setInterval(() => {}, 1 << 30);
    this._quitOnSignals();
  }
  /**
   * SIGTERM, SIGINT and SIGHUP quit the app, as they quit Electron's main process (its ShutdownDetector, POSIX only):
   * the first one is `app.quit()` (before-quit, the windows closed, will-quit, quit, then the exit and its cleanups:
   * the scheme spool removed), which the app may prevent as it may any quit; the same signal again is the system's and
   * ends the process at once, as Electron puts the default handler back after its one graceful try.
   */
  _quitOnSignals() {
    if (this._signalsHandled || process.platform === 'win32') return;
    this._signalsHandled = true;
    for (const signal of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.once(signal, () => this.quit());
  }
  /** The main module ran: `ready`. */
  _mainLoaded() {
    this._mainLoading = false;
    setImmediate(() => this._emitReady());
  }
  _emitReady() {
    if (this._ready) return;
    this._ready = true;
    const launchInfo = {};
    this.emit('will-finish-launching');
    this.emit('ready', cancelable(), launchInfo);
    for (const resolve of this._readyWaiters.splice(0)) resolve(launchInfo);
  }

  // ---- Ready ----
  isReady() {
    return this._ready;
  }
  whenReady() {
    if (this._ready) return Promise.resolve({});
    // (Awaited by the main module's own top level: ready now, or it would wait for itself.)
    if (this._mainLoading) setImmediate(() => this._emitReady());
    return new Promise((resolve) => this._readyWaiters.push(resolve));
  }

  // ---- Name, version, paths ----
  getName() {
    return this._name || this._package.productName || this._package.name || 'Electron';
  }
  setName(name) {
    this._name = String(name);
  }
  get name() {
    return this.getName();
  }
  set name(v) {
    this.setName(v);
  }
  getVersion() {
    return this._version || this._package.version || '0.0.0';
  }
  setVersion(v) {
    this._version = String(v);
  }
  getAppPath() {
    return this._appPath;
  }
  getPath(name) {
    if (this._paths.has(name)) return this._paths.get(name);
    const home = os.homedir();
    switch (name) {
      case 'home':
        return home;
      case 'appData':
        return appDataFolder();
      case 'userData':
        return path.join(this.getPath('appData'), this.getName());
      case 'sessionData':
        return this.getPath('userData');
      case 'temp':
        return os.tmpdir();
      case 'exe':
        // (The app's executable, as Electron gives it; the main process may run on another, as a plain Node.)
        return process.env.UNBOUND_ELECTRON_EXE || process.execPath;
      case 'module':
        return process.execPath;
      case 'desktop':
        return path.join(home, 'Desktop');
      case 'documents':
        return path.join(home, 'Documents');
      case 'downloads':
        return path.join(home, 'Downloads');
      case 'music':
        return path.join(home, 'Music');
      case 'pictures':
        return path.join(home, 'Pictures');
      case 'videos':
        return path.join(home, process.platform === 'darwin' ? 'Movies' : 'Videos');
      case 'recent':
        if (process.platform === 'win32') return path.join(this.getPath('appData'), 'Microsoft', 'Windows', 'Recent');
        break;
      case 'logs':
        return process.platform === 'darwin' ? path.join(home, 'Library', 'Logs', this.getName()) : path.join(this.getPath('userData'), 'logs');
      case 'crashDumps':
        return path.join(this.getPath('userData'), 'Crashpad');
      case 'assets':
        return this._appPath;
    }
    throw new Error(`Failed to get '${name}' path`);
  }
  setPath(name, value) {
    if (!path.isAbsolute(String(value))) throw new Error(`Path must be absolute: ${value}`);
    this._paths.set(name, String(value));
  }
  setAppLogsPath(p) {
    this._paths.set('logs', p || this.getPath('logs'));
  }
  /** The language of the app and of its pages: the one it chose (`setLocale`, or Chromium's --lang), else the user's. */
  getLocale() {
    return this._locale || languageTag(this.commandLine.getSwitchValue('lang')) || this.getSystemLocale();
  }
  /** Unbound's own: the language of the app and of its pages from their next load on; null for the user's again. */
  setLocale(tag) {
    this._locale = languageTag(tag);
  }
  getSystemLocale() {
    return this.getPreferredSystemLanguages()[0];
  }
  getPreferredSystemLanguages() {
    if (!this._languages) this._languages = systemLanguages();
    return [...this._languages];
  }
  getLocaleCountryCode() {
    const parts = this.getLocale().split('-');
    return parts.length > 1 ? parts[parts.length - 1].toUpperCase() : '';
  }
  getFileIcon() {
    return Promise.resolve(lazy.system.nativeImage.createEmpty());
  }

  // ---- Quitting ----
  quit() {
    if (this._finished) return;
    const e = cancelable();
    this.emit('before-quit', e);
    if (e.defaultPrevented) return;
    this._quitting = true;
    for (const win of lazy.windows.BrowserWindow.getAllWindows()) {
      win.close();
      if (!this._quitting) return; // a window kept itself open: no quitting
    }
    if (lazy.windows.BrowserWindow.getAllWindows().length === 0) this._finishQuit();
  }
  /** A window's `close` was prevented: a quit under way stops. */
  _closePrevented() {
    this._quitting = false;
  }
  /** A window went. */
  _windowGone() {
    if (lazy.windows.BrowserWindow.getAllWindows().length > 0) return;
    if (this._quitting) {
      setImmediate(() => this._finishQuit());
      return;
    }
    if (this.listenerCount('window-all-closed') > 0) this.emit('window-all-closed');
    else this.quit();
  }
  _finishQuit() {
    if (this._finished || !this._quitting) return;
    const e = cancelable();
    this.emit('will-quit', e);
    if (e.defaultPrevented) {
      this._quitting = false;
      return;
    }
    this._finished = true;
    this.emit('quit', cancelable(), this._exitCode);
    this._end(this._exitCode);
  }
  exit(code = 0) {
    this._finished = true;
    for (const win of lazy.windows.BrowserWindow.getAllWindows()) win.destroy();
    this._end(code);
  }
  _end(code) {
    clearInterval(this._keepAlive);
    // (The windows' FrogLights end with their link.)
    setImmediate(() => process.exit(code));
  }
  /** The app started again once this instance has ended, as Electron's is: started at once, it would find its profile taken, and
   *  the lock of its single instance. */
  relaunch(options = {}) {
    const { spawn } = require('node:child_process');
    const args = (options.args || process.argv.slice(1)).map(String);
    // (This Node on the app's folder alone would run it without unbound-electron.)
    const command = options.execPath
      ? [String(options.execPath), args, { detached: true, stdio: 'ignore' }]
      : [process.execPath, [...process.execArgv, ...(this._launcher || []), ...args], { detached: true, stdio: 'ignore' }];
    process.once('exit', () => {
      if (this._instance) this._instance.release();
      spawn(...command).unref();
    });
  }

  // ---- The rest ----
  focus() {
    const w = lazy.windows.BrowserWindow.getAllWindows()[0];
    if (w) w.focus();
  }
  hide() {
    this._hidden = true;
    for (const w of lazy.windows.BrowserWindow.getAllWindows()) w.hide();
  }
  show() {
    this._hidden = false;
    for (const w of lazy.windows.BrowserWindow.getAllWindows()) w.show();
  }
  isHidden() {
    return this._hidden;
  }
  isActive() {
    return lazy.windows.BrowserWindow.getFocusedWindow() !== null;
  }
  get applicationMenu() {
    return lazy.menu.Menu.getApplicationMenu();
  }
  set applicationMenu(menu) {
    lazy.menu.Menu.setApplicationMenu(menu);
  }
  get badgeCount() {
    return this._badgeCount;
  }
  set badgeCount(n) {
    this._badgeCount = n;
  }
  setBadgeCount(n) {
    this._badgeCount = n || 0;
    return true;
  }
  getBadgeCount() {
    return this._badgeCount;
  }
  get accessibilitySupportEnabled() {
    return this._accessibility;
  }
  set accessibilitySupportEnabled(v) {
    this._accessibility = !!v;
  }
  isAccessibilitySupportEnabled() {
    return this._accessibility;
  }
  setAccessibilitySupportEnabled(v) {
    this._accessibility = !!v;
  }
  /** Whether this is the one instance of the app on its profile (`userData`, as it is at the first call); if not, the one that is
   *  hears `second-instance` with what this one was started with, and `additionalData` (single-instance.cjs). */
  requestSingleInstanceLock(additionalData = {}) {
    try {
      if (!this._instance) {
        const { SingleInstance } = require('./single-instance.cjs');
        this._instance = new SingleInstance(this.getPath('userData'), (said) => this._secondInstance(said));
        process.once('exit', () => this._instance.release());
      }
      return this._instance.request({ argv: process.argv, cwd: process.cwd(), data: additionalData });
    } catch (e) {
      // (A profile nothing can be written in keeps no lock, and no app from starting.)
      process.stderr.write(`unbound-electron: no single-instance lock (${e.message})\n`);
      return true;
    }
  }
  _secondInstance({ argv, cwd, data }) {
    this.whenReady().then(() => this.emit('second-instance', cancelable(), argv, cwd, data));
  }
  hasSingleInstanceLock() {
    return !!this._instance && this._instance.held;
  }
  releaseSingleInstanceLock() {
    if (this._instance) this._instance.release();
  }
  setAppUserModelId() {}
  setActivationPolicy() {}
  setAsDefaultProtocolClient() {
    return false;
  }
  removeAsDefaultProtocolClient() {
    return false;
  }
  isDefaultProtocolClient() {
    return false;
  }
  getApplicationNameForProtocol() {
    return '';
  }
  getApplicationInfoForProtocol() {
    return Promise.reject(new Error('unbound-electron: not supported'));
  }
  addRecentDocument() {}
  clearRecentDocuments() {}
  setUserTasks() {
    return false;
  }
  getJumpListSettings() {
    return { minItems: 0, removedItems: [] };
  }
  setJumpList() {}
  getLoginItemSettings() {
    return { ...this._loginItem };
  }
  setLoginItemSettings(s) {
    Object.assign(this._loginItem, s);
  }
  showAboutPanel() {}
  setAboutPanelOptions(o) {
    this._aboutOptions = { ...o };
  }
  isEmojiPanelSupported() {
    return false;
  }
  showEmojiPanel() {}
  isInApplicationsFolder() {
    return false;
  }
  moveToApplicationsFolder() {
    return false;
  }
  disableHardwareAcceleration() {}
  disableDomainBlockingFor3DAPIs() {}
  enableSandbox() {}
  getGPUFeatureStatus() {
    return {};
  }
  getGPUInfo() {
    return Promise.resolve({ auxAttributes: {}, gpuDevice: [], machineModelName: '', machineModelVersion: '' });
  }
  getAppMetrics() {
    const metrics = [{ pid: process.pid, type: 'Browser', creationTime: Date.now() - process.uptime() * 1000, cpu: { percentCPUUsage: 0, idleWakeupsPerSecond: 0 }, memory: { workingSetSize: Math.round(process.memoryUsage().rss / 1024), peakWorkingSetSize: 0 }, sandboxed: false }];
    for (const w of lazy.windows.BrowserWindow.getAllWindows()) {
      const pid = w.webContents.getOSProcessId();
      if (pid) metrics.push({ pid, type: 'Tab', creationTime: Date.now(), cpu: { percentCPUUsage: 0, idleWakeupsPerSecond: 0 }, memory: { workingSetSize: 0, peakWorkingSetSize: 0 }, sandboxed: true });
    }
    return metrics;
  }
  importCertificate(_o, cb) {
    if (typeof cb === 'function') cb(-1);
  }
  configureHostResolver() {}
  setProxy() {
    return Promise.resolve();
  }
  resolveProxy() {
    return Promise.resolve('DIRECT');
  }
  setSecureKeyboardEntryEnabled() {}
  isSecureKeyboardEntryEnabled() {
    return false;
  }
  startAccessingSecurityScopedResource() {
    return () => {};
  }
  setUserActivity() {}
  getCurrentActivityType() {
    return '';
  }
  invalidateCurrentActivity() {}
  resignCurrentActivity() {}
  updateCurrentActivity() {}
  setClientCertRequestPasswordHandler() {}
  setToastActivatorCLSID() {}
}

if (process.platform === 'darwin') {
  /**
   * Electron's `app.configureWebAuthn(options)` (macOS): the platform authenticators Web Authentication requests may
   * use, Touch ID (`touchID: { keychainAccessGroup, promptReason? }`) and the system's passkeys (`platformPasskeys`;
   * null or left out keeps the previous setting). The settings are checked and kept as Electron keeps them; no page is
   * served by them yet, FrogLight's pages have no Web Authentication (docs/electron-compat.md).
   */
  App.prototype.configureWebAuthn = function configureWebAuthn(options) {
    if (options === null || typeof options !== 'object') throw new TypeError('configureWebAuthn expects an options object');
    const next = { ...(this._webAuthn || { touchID: null, platformPasskeys: false }) };
    if (options.touchID != null) {
      const { keychainAccessGroup, promptReason } = options.touchID;
      if (typeof keychainAccessGroup !== 'string' || keychainAccessGroup === '') throw new TypeError('touchID.keychainAccessGroup must be a non-empty string');
      if (promptReason !== undefined && typeof promptReason !== 'string') throw new TypeError('touchID.promptReason must be a string');
      next.touchID = { keychainAccessGroup, promptReason: promptReason === undefined ? 'verify your identity on $1' : promptReason };
    }
    if (options.platformPasskeys != null) next.platformPasskeys = !!options.platformPasskeys;
    this._webAuthn = next;
  };
}

const app = new App();

/**
 * Electron's app methods are native bindings that work detached from `app` (`const { whenReady } = app`, a method
 * handed on as a callback): Discord's bootstrap calls `whenReady` so. Each method of App's own is bound to the one app,
 * the accessors and EventEmitter's methods left as they are.
 */
function bindMethods(target, proto) {
  for (const name of Object.getOwnPropertyNames(proto)) {
    if (name === 'constructor') continue;
    const d = Object.getOwnPropertyDescriptor(proto, name);
    if (!d || typeof d.value !== 'function' || Object.prototype.hasOwnProperty.call(target, name)) continue;
    Object.defineProperty(target, name, { value: d.value.bind(target), writable: true, configurable: true, enumerable: false });
  }
}
bindMethods(app, App.prototype);

module.exports = { app, App };
