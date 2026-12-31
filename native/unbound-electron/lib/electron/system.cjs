'use strict';
// The rest of Electron's main-process modules: the system's (screen, shell, nativeTheme, clipboard, powerMonitor…),
// net, nativeImage, and those LilyFrame has no counterpart for yet, accepted and answering as a system without them
// would (a tray that shows nothing, no global shortcuts, no encryption for safeStorage). docs/electron-compat.md says
// which is which.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { EventEmitter } = require('node:events');
const { Readable } = require('node:stream');
const { spawn, spawnSync } = require('node:child_process');
const { pathToFileURL, fileURLToPath } = require('node:url');
const { systemCommand } = require('../system-command.cjs');
const { runWindows, startWindows } = require('../windows-shell.cjs');

const MAC = process.platform === 'darwin';
const WIN = process.platform === 'win32';

/** A command's absolute path: `cmd` when it is one, else the system's command of that name (never through PATH), or null. */
const commandPath = (cmd) => (path.isAbsolute(cmd) ? cmd : systemCommand(cmd));

function run(cmd, args, input) {
  const file = commandPath(cmd);
  if (!file) return null;
  try {
    const r = spawnSync(file, args, { encoding: 'utf8', input, timeout: 5000 });
    return r.status === 0 ? r.stdout : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------------------------------------------
// screen
// ---------------------------------------------------------------------------------------------------------------

let displays = null;
function readDisplays() {
  if (displays) return displays;
  let list = [];
  const env = process.env.UNBOUND_ELECTRON_SCREEN; // "1512x982@2"
  if (env) {
    const m = /^(\d+)x(\d+)(?:@([\d.]+))?$/.exec(env);
    if (m) list.push({ width: +m[1], height: +m[2], scale: +(m[3] || 1), hz: 60 });
  }
  if (!list.length && MAC) {
    try {
      const screens = require('../cocoa.cjs').displays();
      if (Array.isArray(screens) && screens[0]?.main && screens.every((s) => s.width > 0 && s.height > 0 && s.scale > 0 && s.hz > 0)) {
        list = screens;
      }
    } catch {}
  }
  if (!list.length && MAC) {
    const out = run('/usr/sbin/system_profiler', ['SPDisplaysDataType', '-json']);
    try {
      const gpus = JSON.parse(out).SPDisplaysDataType || [];
      for (const gpu of gpus) {
        for (const d of gpu.spdisplays_ndrvs || []) {
          const res = /(\d+)\s*x\s*(\d+)(?:.*@\s*([\d.]+)Hz)?/.exec(d._spdisplays_resolution || '');
          const px = /(\d+)\s*x\s*(\d+)/.exec(d._spdisplays_pixels || '');
          if (!res) continue;
          const width = +res[1];
          const entry = { width, height: +res[2], scale: px ? Math.round((+px[1] / width) * 100) / 100 : 1, hz: +(res[3] || 60), main: d.spdisplays_main === 'spdisplays_yes', name: d._name || '' };
          if (entry.main) list.unshift(entry);
          else list.push(entry);
        }
      }
    } catch {}
  }
  if (!list.length) list.push({ width: 1920, height: 1080, scale: 1, hz: 60 });
  let x = 0;
  displays = list.map((d, i) => {
    const top = MAC && i === 0 ? 25 : 0; // (macOS's menu bar)
    const display = {
      id: i + 1,
      label: d.name || '',
      bounds: { x, y: 0, width: d.width, height: d.height },
      workArea: { x, y: top, width: d.width, height: d.height - top },
      size: { width: d.width, height: d.height },
      workAreaSize: { width: d.width, height: d.height - top },
      scaleFactor: d.scale,
      rotation: 0,
      internal: i === 0,
      monochrome: false,
      colorDepth: 24,
      colorSpace: '{primaries:"BT709", transfer:"SRGB", matrix:"RGB", range:"FULL"}',
      depthPerComponent: 8,
      displayFrequency: d.hz,
      accelerometerSupport: 'unknown',
      touchSupport: 'unknown',
      detected: true,
      maximumCursorSize: { width: 0, height: 0 },
      nativeOrigin: { x, y: 0 },
    };
    x += d.width;
    return display;
  });
  return displays;
}

const screen = Object.assign(new EventEmitter(), {
  getPrimaryDisplay: () => readDisplays()[0],
  getAllDisplays: () => readDisplays().slice(),
  getCursorScreenPoint: () => ({ x: 0, y: 0 }),
  getDisplayNearestPoint(point) {
    return readDisplays().find((d) => point.x >= d.bounds.x && point.x < d.bounds.x + d.bounds.width) || readDisplays()[0];
  },
  getDisplayMatching(rect) {
    let best = readDisplays()[0];
    let area = -1;
    for (const d of readDisplays()) {
      const w = Math.max(0, Math.min(rect.x + rect.width, d.bounds.x + d.bounds.width) - Math.max(rect.x, d.bounds.x));
      const h = Math.max(0, Math.min(rect.y + rect.height, d.bounds.y + d.bounds.height) - Math.max(rect.y, d.bounds.y));
      if (w * h > area) {
        area = w * h;
        best = d;
      }
    }
    return best;
  },
  screenToDipPoint: (p) => p,
  dipToScreenPoint: (p) => p,
  screenToDipRect: (_w, r) => r,
  dipToScreenRect: (_w, r) => r,
});

// ---------------------------------------------------------------------------------------------------------------
// shell
// ---------------------------------------------------------------------------------------------------------------

/** An address as given when it is one, with a scheme (a drive's letter is none), else null. */
function externalAddress(url) {
  const text = String(url);
  try {
    return new URL(text).protocol.length > 2 && !/^\s|[\0\r\n]/.test(text) ? text : null;
  } catch {
    return null;
  }
}

function openWithSystem(target) {
  return new Promise((resolve, reject) => {
    const cmd = MAC ? '/usr/bin/open' : WIN ? 'powershell.exe' : 'xdg-open';
    const file = commandPath(cmd);
    if (!file) return reject(new Error(`${cmd} not found`));
    // (Never cmd.exe's `start`: it reads & and | in an address as the end of a command.)
    const child = WIN ? startWindows('open', { target }) : spawn(file, [target], { stdio: 'ignore', detached: true });
    child.on('error', reject);
    child.on('exit', (code) => (code === 0 ? resolve() : reject(new Error(`${cmd} exited with ${code}`))));
    child.unref();
  });
}

function uniqueIn(folder, name) {
  let candidate = path.join(folder, name);
  const ext = path.extname(name);
  const stem = name.slice(0, name.length - ext.length);
  for (let i = 2; fs.existsSync(candidate); i++) candidate = path.join(folder, `${stem} ${i}${ext}`);
  return candidate;
}

const shell = {
  openExternal(url) {
    const address = externalAddress(url);
    return address === null ? Promise.reject(new Error('Invalid URL')) : openWithSystem(address);
  },
  openPath(p) {
    // (Absolute: a path that begins with a dash is not an option of the system's command.)
    return openWithSystem(path.resolve(String(p))).then(
      () => '',
      (e) => e.message,
    );
  },
  showItemInFolder(p) {
    if (MAC) spawn('/usr/bin/open', ['-R', String(p)], { stdio: 'ignore', detached: true }).unref();
    else if (WIN) {
      const explorer = systemCommand('explorer.exe');
      if (explorer) spawn(explorer, [`/select,${p}`], { stdio: 'ignore', detached: true }).unref();
    }
    else openWithSystem(path.dirname(path.resolve(String(p)))).catch(() => {});
  },
  async trashItem(p) {
    const file = path.resolve(String(p));
    if (MAC) {
      // (Moved to the user's Trash; Finder's own "Put Back" does not know it came from here.)
      const trash = path.join(os.homedir(), '.Trash');
      await fs.promises.rename(file, uniqueIn(trash, path.basename(file)));
      return;
    }
    if (WIN) {
      if (runWindows('trash', { file }, { timeout: 30000 }).status !== 0) throw new Error(`Failed to move item "${file}" to trash`);
      return;
    }
    if (run('gio', ['trash', file]) === null) throw new Error(`Failed to move item "${file}" to trash`);
  },
  beep() {
    process.stderr.write('\x07');
  },
  writeShortcutLink: () => false,
  readShortcutLink() {
    throw new Error('unbound-electron: shortcut links are Windows only');
  },
};

// ---------------------------------------------------------------------------------------------------------------
// nativeTheme, systemPreferences
// ---------------------------------------------------------------------------------------------------------------

function systemDark() {
  if (process.env.UNBOUND_ELECTRON_DARK !== undefined) return process.env.UNBOUND_ELECTRON_DARK === '1';
  if (MAC) {
    try {
      const current = require('../cocoa.cjs').systemDark();
      if (typeof current === 'boolean') return current;
    } catch {}
    return (run('/usr/bin/defaults', ['read', '-g', 'AppleInterfaceStyle']) || '').trim() === 'Dark';
  }
  if (WIN) {
    const out = run('reg.exe', ['query', 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize', '/v', 'AppsUseLightTheme']) || '';
    return /0x0\b/.test(out);
  }
  const out = run('gsettings', ['get', 'org.gnome.desktop.interface', 'color-scheme']) || '';
  return out.includes('dark');
}

let themeSource = 'system';
let dark = null;
// Object.assign evaluates getters once at module load and loses setters. Keep
// both accessors so only the first system colour query reads the OS setting.
const nativeTheme = Object.defineProperties(new EventEmitter(), Object.getOwnPropertyDescriptors({
  get shouldUseDarkColors() {
    if (themeSource === 'dark') return true;
    if (themeSource === 'light') return false;
    if (dark === null) dark = systemDark();
    return dark;
  },
  get themeSource() {
    return themeSource;
  },
  set themeSource(v) {
    const next = ['dark', 'light'].includes(v) ? v : 'system';
    if (next === themeSource) return;
    themeSource = next;
    if (next === 'system') dark = null;
    // (Chromium's too: the pages' prefers-color-scheme, in every window.)
    require('./windows.cjs').setColorScheme(next);
    nativeTheme.emit('updated');
  },
  shouldUseHighContrastColors: false,
  shouldUseDarkColorsForSystemIntegratedUI: false,
  shouldUseInvertedColorScheme: false,
  inForcedColorsMode: false,
  prefersReducedTransparency: false,
}));

/** The system's theme as a window saw it change. */
function themeChanged(now) {
  if (themeSource !== 'system' || dark === now) return;
  dark = now;
  nativeTheme.emit('updated');
}

const systemPreferences = Object.assign(new EventEmitter(), {
  getUserDefault(key, type) {
    if (!MAC) return undefined;
    const out = run('/usr/bin/defaults', ['read', '-g', String(key)]);
    if (out === null) return type === 'boolean' ? false : type === 'integer' || type === 'float' || type === 'double' ? 0 : type === 'array' ? [] : type === 'dictionary' ? {} : '';
    const t = out.trim();
    if (type === 'boolean') return t === '1' || t === 'true';
    if (type === 'integer') return Number.parseInt(t, 10) || 0;
    if (type === 'float' || type === 'double') return Number.parseFloat(t) || 0;
    return t;
  },
  setUserDefault() {},
  removeUserDefault() {},
  isAeroGlassEnabled: () => false,
  getAccentColor: () => '0a84ffff',
  getColor: () => '#000000',
  getSystemColor: () => '#007AFF',
  getEffectiveAppearance: () => (nativeTheme.shouldUseDarkColors ? 'dark' : 'light'),
  getMediaAccessStatus: () => 'not-determined',
  askForMediaAccess: () => Promise.resolve(false),
  isTrustedAccessibilityClient: () => false,
  canPromptTouchID: () => false,
  promptTouchID: () => Promise.reject(new Error('unbound-electron: no Touch ID')),
  subscribeNotification: () => 0,
  subscribeLocalNotification: () => 0,
  subscribeWorkspaceNotification: () => 0,
  unsubscribeNotification() {},
  unsubscribeLocalNotification() {},
  unsubscribeWorkspaceNotification() {},
  postNotification() {},
  postLocalNotification() {},
  postWorkspaceNotification() {},
  registerDefaults() {},
  isSwipeTrackingFromScrollEventsEnabled: () => false,
  getAnimationSettings: () => ({ shouldRenderRichAnimation: true, scrollAnimationsEnabledBySystem: true, prefersReducedMotion: false }),
  accessibilityDisplayShouldReduceTransparency: false,
});

// ---------------------------------------------------------------------------------------------------------------
// clipboard
// ---------------------------------------------------------------------------------------------------------------

// UNBOUND_ELECTRON_CLIPBOARD=process keeps the plain text in this process too, the system's clipboard untouched (tests).
const held = { text: '', html: '', rtf: '', bookmark: null, findText: '', buffers: new Map(), image: null };
const ownClipboard = () => process.env.UNBOUND_ELECTRON_CLIPBOARD === 'process';
function readSystemText() {
  if (ownClipboard()) return held.text;
  if (MAC) return run('/usr/bin/pbpaste', []) ?? '';
  if (WIN) return (run('powershell.exe', ['-NoProfile', '-Command', 'Get-Clipboard -Raw']) ?? '').replace(/\r?\n$/, '');
  return run('wl-paste', ['--no-newline']) ?? run('xclip', ['-selection', 'clipboard', '-o']) ?? '';
}
function writeSystemText(text) {
  if (ownClipboard()) {
    held.text = text;
    return true;
  }
  if (MAC) return run('/usr/bin/pbcopy', [], text) !== null;
  if (WIN) return run('powershell.exe', ['-NoProfile', '-Command', '$input | Set-Clipboard'], text) !== null;
  return run('wl-copy', [], text) !== null || run('xclip', ['-selection', 'clipboard'], text) !== null;
}
const clipboard = {
  readText: () => readSystemText(),
  writeText: (text) => {
    writeSystemText(String(text));
  },
  readHTML: () => held.html,
  writeHTML: (html) => {
    held.html = String(html);
  },
  readRTF: () => held.rtf,
  writeRTF: (rtf) => {
    held.rtf = String(rtf);
  },
  readImage: () => held.image || nativeImage.createEmpty(),
  writeImage: (image) => {
    held.image = image;
  },
  readBookmark: () => held.bookmark || { title: '', url: '' },
  writeBookmark: (title, url) => {
    held.bookmark = { title, url };
  },
  readFindText: () => held.findText,
  writeFindText: (t) => {
    held.findText = String(t);
  },
  clear: () => {
    writeSystemText('');
    held.html = held.rtf = held.findText = '';
    held.image = held.bookmark = null;
    held.buffers.clear();
  },
  availableFormats: () => ['text/plain', ...(held.html ? ['text/html'] : [])],
  // (A boolean, as before Electron 44; an app of Electron 44 awaits the promise its `has` returns, and awaiting a
  // boolean gives it the same answer.)
  has: (format) => (format === 'text/plain' ? readSystemText() !== '' : heldTypes().has(format)),
  /** `read(format)`: the format's text (Electron ≤ 43); `read()`: a promise of the clipboard's ClipboardItems (44). */
  read: (format) => {
    if (format === undefined) return readItems();
    return format === 'text/plain' ? readSystemText() : held.buffers.has(format) ? held.buffers.get(format).toString('utf8') : '';
  },
  readBuffer: (format) => held.buffers.get(format) || Buffer.alloc(0),
  writeBuffer: (format, buffer) => {
    held.buffers.set(format, Buffer.from(buffer));
  },
  /** `write(items)`: ClipboardItems, a promise (Electron 44); `write(data)`: { text, html, rtf, image, bookmark } (≤ 43). */
  write: (data) => {
    if (Array.isArray(data)) return writeItems(data);
    if (data.text != null) clipboard.writeText(data.text);
    if (data.html != null) clipboard.writeHTML(data.html);
    if (data.rtf != null) clipboard.writeRTF(data.rtf);
    if (data.image) clipboard.writeImage(data.image);
    if (data.bookmark) clipboard.writeBookmark(data.bookmark, data.text || '');
  },
};

// Electron 44's clipboard, aligned with the W3C Clipboard API: ClipboardItem, whose payloads are keyed by MIME type,
// and `clipboard.read()` / `clipboard.write(items)`, which return promises. The forms of Electron 43 and before stay
// (`read(format)`, `write(data)`): the argument tells them apart, a format string or an object against nothing or an
// array. The plain text is the system's clipboard; the rest is held in this process, as the older forms hold it.
const BOOKMARK_MIME = 'electron application/bookmark';
const FINDTEXT_MIME = 'electron application/findtext';
const READ_SIDE = Symbol('a ClipboardItem read from the clipboard');

class ClipboardItem {
  #data = null;
  #read = null;
  /** `items`: { [mime]: string | Blob | Promise<string | Blob> }, or a { title, url } for `electron application/bookmark`. */
  constructor(items, read) {
    if (items === READ_SIDE && read instanceof Map) {
      this.#read = read;
      return;
    }
    if (arguments.length === 0) throw new TypeError("Failed to construct 'ClipboardItem': 1 argument required, but only 0 present.");
    if (!items || typeof items !== 'object' || Array.isArray(items) || !Object.keys(items).length) {
      throw new TypeError("Failed to construct 'ClipboardItem': at least one MIME type is required.");
    }
    for (const [type, value] of Object.entries(items)) checkPayload(type, value);
    this.#data = { ...items };
  }
  /** The MIME types it holds: those it was made with, or those the clipboard offered when it was read. */
  get types() {
    return Object.freeze(this.#read ? [...this.#read.keys()] : Object.keys(this.#data));
  }
  /** A promise of the payload of `type` as a Blob (a { title, url } for a bookmark); rejected when it has none. */
  async getType(type) {
    const has = this.#read ? this.#read.has(type) : Object.prototype.hasOwnProperty.call(this.#data, type);
    if (!has) throw new Error(`The type '${type}' was not found in the ClipboardItem`);
    const value = this.#read ? this.#read.get(type) : await this.#data[type];
    if (type === BOOKMARK_MIME) return { title: String(value.title), url: String(value.url) };
    if (value instanceof Blob) return value.type === type ? value : new Blob([value], { type });
    return new Blob([typeof value === 'string' ? Buffer.from(value, 'utf8') : value], { type });
  }
  /** What a write puts on the clipboard: { [mime]: Buffer | { title, url } }, its promises and Blobs resolved. */
  static async payloads(item) {
    if (!(item instanceof ClipboardItem)) throw new TypeError('clipboard.write expects an array of ClipboardItem');
    if (item.#read) throw new TypeError('clipboard.write cannot accept a ClipboardItem returned from clipboard.read(); construct a new ClipboardItem to write.');
    const out = {};
    for (const [type, pending] of Object.entries(item.#data)) {
      const value = await pending;
      checkPayload(type, value, true);
      out[type] = type === BOOKMARK_MIME ? { title: String(value.title), url: String(value.url) } : value instanceof Blob ? Buffer.from(await value.arrayBuffer()) : Buffer.from(String(value), 'utf8');
    }
    return out;
  }
}

function checkPayload(type, value, resolved = false) {
  if (type === BOOKMARK_MIME) {
    if (!resolved && value instanceof Promise) return;
    if (!value || typeof value !== 'object' || typeof value.title !== 'string' || typeof value.url !== 'string') {
      throw new TypeError(`ClipboardItem payload for \`${BOOKMARK_MIME}\` must be an object with \`title\` and \`url\` properties`);
    }
    return;
  }
  if (typeof value === 'string' || value instanceof Blob || (!resolved && value instanceof Promise)) return;
  throw new TypeError('ClipboardItem payload values must be a string or a Blob');
}

/** The MIME types held in this process (the plain text aside, which is the system's). */
function heldTypes() {
  const types = new Map();
  if (held.html) types.set('text/html', Buffer.from(held.html, 'utf8'));
  if (held.rtf) types.set('text/rtf', Buffer.from(held.rtf, 'utf8'));
  if (held.image && !held.image.isEmpty()) types.set('image/png', held.image.toPNG());
  if (held.bookmark) types.set(BOOKMARK_MIME, { ...held.bookmark });
  if (MAC && held.findText) types.set(FINDTEXT_MIME, Buffer.from(held.findText, 'utf8'));
  for (const [format, buffer] of held.buffers) if (!types.has(format)) types.set(format, Buffer.from(buffer));
  return types;
}

/** `clipboard.read()`: what the clipboard holds, as one ClipboardItem (none when it is empty). */
async function readItems() {
  const types = new Map();
  const text = readSystemText();
  if (text) types.set('text/plain', Buffer.from(text, 'utf8'));
  for (const [type, value] of heldTypes()) types.set(type, value);
  return types.size ? [new ClipboardItem(READ_SIDE, types)] : [];
}

/** `clipboard.write(items)`: the clipboard replaced by the items' payloads, all at once once every one is resolved. */
async function writeItems(items) {
  if (!items.every((item) => item instanceof ClipboardItem)) throw new TypeError('clipboard.write expects an array of ClipboardItem');
  const all = {};
  for (const item of items) Object.assign(all, await ClipboardItem.payloads(item));
  held.html = held.rtf = held.findText = '';
  held.image = held.bookmark = null;
  held.buffers.clear();
  for (const [type, value] of Object.entries(all)) {
    if (type === 'text/plain') continue;
    if (type === 'text/html') held.html = value.toString('utf8');
    else if (type === 'text/rtf') held.rtf = value.toString('utf8');
    else if (type === 'image/png') held.image = nativeImage.createFromBuffer(value);
    else if (type === BOOKMARK_MIME) held.bookmark = value;
    else if (type === FINDTEXT_MIME) held.findText = value.toString('utf8');
    else held.buffers.set(type, value);
  }
  writeSystemText(all['text/plain'] ? all['text/plain'].toString('utf8') : '');
}

// ---------------------------------------------------------------------------------------------------------------
// nativeImage
// ---------------------------------------------------------------------------------------------------------------

function pngSize(buf) {
  if (buf && buf.length >= 24 && buf.readUInt32BE(0) === 0x89504e47) return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  return { width: 0, height: 0 };
}

class NativeImage {
  constructor(bytes, mime = 'image/png', size) {
    this._bytes = bytes && bytes.length ? Buffer.from(bytes) : null;
    this._mime = mime;
    this._size = size || pngSize(this._bytes);
    this._template = false;
    this.isMacTemplateImage = false;
  }
  isEmpty() {
    return !this._bytes;
  }
  getSize() {
    return { ...this._size };
  }
  getAspectRatio() {
    return this._size.height ? this._size.width / this._size.height : 1;
  }
  getScaleFactors() {
    return [1];
  }
  toPNG() {
    return this._bytes && this._mime === 'image/png' ? Buffer.from(this._bytes) : Buffer.alloc(0);
  }
  toJPEG() {
    return this._bytes && this._mime === 'image/jpeg' ? Buffer.from(this._bytes) : Buffer.alloc(0);
  }
  toBitmap() {
    return Buffer.alloc(0);
  }
  getBitmap() {
    return Buffer.alloc(0);
  }
  getNativeHandle() {
    return Buffer.alloc(8);
  }
  toDataURL() {
    return this._bytes ? `data:${this._mime};base64,${this._bytes.toString('base64')}` : 'data:image/png;base64,';
  }
  resize() {
    return this;
  }
  crop() {
    return this;
  }
  addRepresentation() {}
  setTemplateImage(v) {
    this._template = !!v;
  }
  isTemplateImage() {
    return this._template;
  }
}

const MIME = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.ico': 'image/x-icon', '.icns': 'image/icns', '.svg': 'image/svg+xml', '.webp': 'image/webp' };
const nativeImage = {
  createEmpty: () => new NativeImage(null),
  createFromPath(p) {
    try {
      return new NativeImage(fs.readFileSync(p), MIME[path.extname(p).toLowerCase()] || 'application/octet-stream');
    } catch {
      return new NativeImage(null);
    }
  },
  createFromBuffer: (buf, options = {}) => new NativeImage(buf, 'image/png', options.width ? { width: options.width, height: options.height || 0 } : undefined),
  createFromBitmap: (buf, options = {}) => new NativeImage(buf, 'application/x-bitmap', { width: options.width || 0, height: options.height || 0 }),
  createFromDataURL(url) {
    const m = /^data:([^;,]+)?(;base64)?,(.*)$/s.exec(String(url));
    if (!m) return new NativeImage(null);
    return new NativeImage(m[2] ? Buffer.from(m[3], 'base64') : Buffer.from(decodeURIComponent(m[3])), m[1] || 'image/png');
  },
  createFromNamedImage: () => new NativeImage(null),
  createThumbnailFromPath: (p) => Promise.resolve(nativeImage.createFromPath(p)),
  NativeImage,
};

// ---------------------------------------------------------------------------------------------------------------
// net
// ---------------------------------------------------------------------------------------------------------------

const MIME_TEXT = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.wasm': 'application/wasm', '.ttf': 'font/ttf', '.woff': 'font/woff', '.woff2': 'font/woff2' };

/** Electron's net.fetch: the default session's fetch (lib/browser/api/net.ts). */
function netFetch(input, init) {
  return fetchWithSession(input, init, process.type === 'utility' ? null : require('./protocol.cjs').session.defaultSession);
}

/** A Latin-1 string of a header's value, as net-client-request.ts's toByteString makes it for a Response. */
function toByteString(value) {
  const text = String(value);
  for (let i = 0; i < text.length; i++) if (text.charCodeAt(i) > 255) return Buffer.from(text, 'utf-8').toString('latin1');
  return text;
}

/**
 * A request of the web made by the main process through `ses` (protocol.cjs's respond, as Electron's
 * SimpleURLLoaderWrapper goes through the session's URLLoaderFactory): the session's user agent, its webRequest
 * listeners, its `protocol.handle('https')` unless `bypassCustomProtocolHandlers`, its cookies by `credentials`
 * ('include' sends and keeps them, 'omit' neither; 'same-origin' needs `origin`), and the network's own headers
 * (Fetch Metadata with no initiator but `origin`: Sec-Fetch-Site `none`; Accept-Encoding). No Accept or Referer is
 * added: only the request's own. `redirect`: 'follow', 'error' and 'manual' reject as Electron's ClientRequest does when
 * nobody follows the redirect, 'answer' gives the redirect's response itself (net.request's old behaviour, kept).
 * Answers a Response; a network failure rejects with Electron's error (`net::ERR_NAME_NOT_RESOLVED`).
 */
async function sessionRequest(url, { method = 'GET', headers = {}, body = null, credentials = 'include', origin = '', mode = 'no-cors', destination = 'empty', userActivation = false, redirect = 'follow', signal = null, bypassCustomProtocolHandlers = false, cache = null } = {}, ses) {
  const protocolModule = require('./protocol.cjs');
  const answer = await protocolModule.respond(url, {
    method,
    headers,
    body,
    credentials,
    mode,
    destination,
    userActivation,
    referrer: '',
    cache,
    redirect: redirect === 'follow' ? 'follow' : 'manual',
    signal,
    stream: true,
    bypassCustomProtocolHandlers,
    context: { session: ses, browser: true, resourceType: 'other', initiator: origin || '' },
  });
  if (signal && signal.aborted) throw signal.reason || new DOMException('The operation was aborted.', 'AbortError');
  if (!answer) throw new Error('net::ERR_UNKNOWN_URL_SCHEME');
  if (answer.blocked) throw new Error('net::ERR_BLOCKED_BY_CLIENT');
  if (answer.failed) throw new Error(`net::${answer.failed.code}`);
  const status = answer.file ? 200 : answer.status;
  const location = !answer.file && [301, 302, 303, 307, 308].includes(status) && answer.headers && Object.keys(answer.headers).some((k) => k.toLowerCase() === 'location');
  if (location && (redirect === 'error' || redirect === 'manual') && answer.stream) answer.stream.destroy();
  if (location && redirect === 'error') throw new Error("Attempted to redirect, but redirect policy was 'error'");
  if (location && redirect === 'manual') throw new Error('Redirect was cancelled');
  const out = new Headers();
  for (const [k, v] of Object.entries(answer.headers || {})) for (const one of Array.isArray(v) ? v : [v]) out.append(k, toByteString(one));
  for (const line of answer.setCookies || []) out.append('set-cookie', toByteString(line));
  let bytes = answer.bytes;
  if (answer.file) {
    bytes = await fs.promises.readFile(answer.file);
    if (!out.has('content-type')) out.set('content-type', MIME_TEXT[path.extname(answer.file).toLowerCase()] || 'application/octet-stream');
  }
  // (Its body as it comes, as net-fetch.ts gives the IncomingMessage's (Readable.toWeb); none for a null body status.)
  const empty = [101, 204, 205, 304].includes(status) || String(method).toUpperCase() === 'HEAD';
  if (empty && answer.stream) answer.stream.resume();
  const content = empty ? null : answer.stream ? Readable.toWeb(answer.stream) : bytes || Buffer.alloc(0);
  const response = new Response(content, { status, statusText: answer.statusText || '', headers: out });
  Object.defineProperty(response, 'url', { value: answer.url || url });
  Object.defineProperty(response, 'redirected', { value: !!answer.redirected });
  return response;
}

/**
 * Electron's session.fetch (lib/browser/api/net-fetch.ts, fetchWithSession): a fetch Request (its defaults:
 * credentials 'same-origin', mode 'cors'), whose credentials become 'include' without an Origin header, and whose mode
 * is sent only when it is not 'cors' or an Origin is given (else the loader's default, no-cors). An address of the web
 * goes through `ses` (sessionRequest); `file:`, `data:`, `blob:` and an app's scheme as before. A utility process
 * (no session: `ses` null) fetches the web with Node's fetch, as before.
 */
async function fetchWithSession(input, init, ses) {
  const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
  if (ses && /^https?:/i.test(url)) {
    const req = new Request(input, init);
    if (req.signal.aborted) throw req.signal.reason || new DOMException('The operation was aborted.', 'AbortError');
    const origin = req.headers.get('origin') || '';
    const credentials = req.credentials === 'same-origin' && !origin ? 'include' : req.credentials;
    const mode = req.mode && (req.mode !== 'cors' || origin) ? req.mode : 'no-cors';
    const headers = {};
    for (const [k, v] of req.headers) headers[k] = v;
    const body = req.body ? Buffer.from(await req.arrayBuffer()) : null;
    // (The fetch is rejected as soon as its signal aborts, its request cut (net-fetch.ts).)
    let stop;
    const aborted = new Promise((_, reject) => {
      stop = () => reject(req.signal.reason || new DOMException('The operation was aborted.', 'AbortError'));
      req.signal.addEventListener('abort', stop, { once: true });
    });
    aborted.catch(() => {});
    try {
      return await Promise.race([
        sessionRequest(req.url, { method: req.method, headers, body, credentials, origin, mode, userActivation: headers['sec-fetch-user'] === '?1', redirect: req.redirect, signal: req.signal, bypassCustomProtocolHandlers: !!(init && init.bypassCustomProtocolHandlers), cache: CACHE_MODE[req.cache] || null }, ses),
        aborted,
      ]);
    } finally {
      req.signal.removeEventListener('abort', stop);
    }
  }
  return nodeFetch(input, init);
}

/**
 * A fetch cache mode's load flag, as electron_api_url_loader.cc maps it: 'no-cache' LOAD_VALIDATE_CACHE
 * (Cache-Control: max-age=0), 'reload' LOAD_BYPASS_CACHE (Pragma and Cache-Control: no-cache); the others add no header
 * (http_network_transaction.cc's BuildRequestHeaders).
 */
const CACHE_MODE = { 'no-cache': 'validate', reload: 'bypass' };

async function nodeFetch(input, init) {
  const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
  if (url.startsWith('file:')) {
    const file = fileURLToPath(url);
    let body;
    try {
      body = await fs.promises.readFile(file);
    } catch (e) {
      const r = new Response(null, { status: e.code === 'ENOENT' ? 404 : 500 });
      Object.defineProperty(r, 'url', { value: url });
      return r;
    }
    const response = new Response(body, { status: 200, headers: { 'content-type': MIME_TEXT[path.extname(file).toLowerCase()] || 'application/octet-stream' } });
    Object.defineProperty(response, 'url', { value: url });
    // (A protocol handler answering with this response gives the window the file itself.)
    Object.defineProperty(response, 'unboundFilePath', { value: file });
    return response;
  }
  if (!/^(https?|data|blob):/.test(url)) {
    const scheme = url.split(':')[0];
    const protocolModule = require('./protocol.cjs');
    const file = await protocolModule.resolveToFile(url);
    if (file) return nodeFetch(pathToFileURL(file).href, init);
    throw new TypeError(`net::ERR_UNKNOWN_URL_SCHEME (${scheme})`);
  }
  return fetch(input, init);
}

/**
 * Electron's IncomingMessage, a request's response: a Readable stream of its body (setEncoding, pipe, pause, async
 * iteration…), read from the fetch's as it is read, with its status and headers. Header names are lowercase, set-cookie
 * an array, the rest joined as fetch joins them; rawHeaders as Node gives them, names and values in one list.
 */
class IncomingMessage extends Readable {
  constructor(r) {
    super();
    this.statusCode = r.status;
    this.statusMessage = r.statusText;
    this.headers = {};
    r.headers.forEach((v, k) => {
      this.headers[k] = v;
    });
    const cookies = typeof r.headers.getSetCookie === 'function' ? r.headers.getSetCookie() : [];
    if (cookies.length) this.headers['set-cookie'] = cookies;
    else delete this.headers['set-cookie'];
    this.rawHeaders = Object.entries(this.headers).flatMap(([k, v]) => (Array.isArray(v) ? v.flatMap((one) => [k, one]) : [k, v]));
    this.httpVersion = '1.1';
    this.httpVersionMajor = 1;
    this.httpVersionMinor = 1;
    this._reader = r.body ? r.body.getReader() : null;
  }
  _read() {
    if (!this._reader) {
      this.push(null);
      return;
    }
    this._reader.read().then(
      ({ done, value }) => this.push(done ? null : Buffer.from(value)),
      (e) => this.destroy(e),
    );
  }
  _destroy(error, callback) {
    if (this._reader) this._reader.cancel(error).catch(() => {});
    callback(error);
  }
}

class ClientRequest extends EventEmitter {
  constructor(options) {
    super();
    if (typeof options === 'string') options = { url: options };
    this._options = { ...options };
    this._headers = { ...(options.headers || {}) };
    this._chunks = [];
    this._aborted = false;
    this.chunkedEncoding = false;
    const url = options.url || `${options.protocol || 'https:'}//${options.hostname || options.host}${options.port ? `:${options.port}` : ''}${options.path || '/'}`;
    this._url = url;
    this._method = options.method || 'GET';
    this._controller = new AbortController();
    if (options.credentials === 'same-origin' && !options.origin) throw new Error('credentials: same-origin requires origin to be set');
  }
  /** Its session (net-client-request.ts: `session`, else `partition`, else the default one); none in a utility process. */
  _session() {
    if (process.type === 'utility') return null;
    return require('./protocol.cjs').sessionNamed(this._options);
  }
  /** A header given to it, by its name in any case ('' when absent). */
  _header(name) {
    const key = Object.keys(this._headers).find((k) => k.toLowerCase() === name);
    return key === undefined ? '' : String(this._headers[key]);
  }
  setHeader(name, value) {
    this._headers[name] = value;
  }
  getHeader(name) {
    return this._headers[name];
  }
  removeHeader(name) {
    delete this._headers[name];
  }
  write(chunk, encoding, cb) {
    this._chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(String(chunk), encoding || 'utf8'));
    if (typeof cb === 'function') cb();
    return true;
  }
  end(chunk, encoding, cb) {
    if (typeof chunk === 'function') [cb, chunk] = [chunk, undefined];
    if (chunk != null) this.write(chunk, encoding);
    const body = this._chunks.length ? Buffer.concat(this._chunks) : undefined;
    const ses = this._session();
    // (Through its session, as electron_api_url_loader.cc's request: its cookies only with `credentials` or
    // `useSessionCookies` (kURLLoadOptionBlockAllCookies otherwise), Sec-Fetch-Mode, -Dest and -User from its headers.
    // A redirect with `redirect: 'manual'` is answered as the response itself, as before.)
    const sent =
      ses && /^https?:/i.test(this._url)
        ? sessionRequest(
            this._url,
            {
              method: this._method,
              headers: this._headers,
              body: this._method === 'GET' || this._method === 'HEAD' ? null : body || null,
              credentials: this._options.credentials || (this._options.useSessionCookies ? 'include' : 'omit'),
              origin: this._options.origin || this._header('origin'),
              mode: this._header('sec-fetch-mode') || 'no-cors',
              destination: this._header('sec-fetch-dest') || 'empty',
              userActivation: this._header('sec-fetch-user') === '?1',
              redirect: this._options.redirect === 'manual' ? 'answer' : this._options.redirect === 'error' ? 'error' : 'follow',
              signal: this._controller.signal,
              bypassCustomProtocolHandlers: !!this._options.bypassCustomProtocolHandlers,
              cache: CACHE_MODE[this._options.cache] || null,
            },
            ses,
          )
        : nodeFetch(this._url, {
            method: this._method,
            headers: this._headers,
            body: this._method === 'GET' || this._method === 'HEAD' ? undefined : body,
            redirect: this._options.redirect === 'manual' ? 'manual' : 'follow',
            signal: this._controller.signal,
          });
    sent.then(
      (r) => {
        const response = new IncomingMessage(r);
        this._response = response;
        response.on('end', () => this._close());
        response.on('error', (e) => {
          if (!this._aborted) this.emit('error', e);
        });
        this.emit('response', response);
      },
      (e) => {
        if (!this._aborted) this.emit('error', e);
      },
    );
    if (typeof cb === 'function') cb();
  }
  /** 'close', the last event of the request, once. */
  _close() {
    if (this._closed) return;
    this._closed = true;
    this.emit('close');
  }
  abort() {
    // (A request closed already is not aborted, as Electron's.)
    if (this._aborted || this._closed) return;
    this._aborted = true;
    this._controller.abort();
    // (A response under way is cut, as Electron's says: 'aborted'.)
    if (this._response && !this._response.readableEnded) {
      this._response.emit('aborted');
      this._response.destroy();
    }
    this.emit('abort');
    this._close();
  }
  followRedirect() {}
  getUploadProgress() {
    return { active: false, started: false, current: 0, total: 0 };
  }
}

const net = {
  fetch: netFetch,
  request: (options) => new ClientRequest(options),
  isOnline: () => true,
  get online() {
    return true;
  },
  resolveHost: (host) => require('./protocol.cjs').session.defaultSession.resolveHost(host),
  ClientRequest,
  IncomingMessage,
};

// ---------------------------------------------------------------------------------------------------------------
// What has no counterpart yet: accepted, answering as a system without it.
// ---------------------------------------------------------------------------------------------------------------

const powerMonitor = Object.assign(new EventEmitter(), {
  getSystemIdleState: () => 'active',
  getSystemIdleTime: () => 0,
  getCurrentThermalState: () => 'unknown',
  isOnBatteryPower: () => false,
  onBatteryPower: false,
});

let nextBlocker = 1;
const blockers = new Set();
const powerSaveBlocker = {
  start: () => {
    const id = nextBlocker++;
    blockers.add(id);
    return id;
  },
  stop: (id) => blockers.delete(id),
  isStarted: (id) => blockers.has(id),
};

const crashParams = {};
const crashReporter = {
  start() {},
  getLastCrashReport: () => null,
  getUploadedReports: () => [],
  getUploadToServer: () => false,
  setUploadToServer() {},
  addExtraParameter: (k, v) => {
    crashParams[k] = v;
  },
  removeExtraParameter: (k) => {
    delete crashParams[k];
  },
  getParameters: () => ({ ...crashParams }),
};

const contentTracing = {
  getCategories: () => Promise.resolve([]),
  startRecording: () => Promise.resolve(),
  stopRecording: () => Promise.resolve(''),
  getTraceBufferUsage: () => Promise.resolve({ value: 0, percentage: 0 }),
};

class Notification extends EventEmitter {
  constructor(options = {}) {
    super();
    Object.assign(this, { title: '', subtitle: '', body: '', silent: false }, options);
  }
  static isSupported() {
    return MAC;
  }
  show() {
    if (MAC && process.env.UNBOUND_ELECTRON_TEST_MESSAGEBOX === undefined) {
      const q = (s) => `"${String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;
      spawn('/usr/bin/osascript', ['-e', `display notification ${q(this.body)} with title ${q(this.title)}${this.subtitle ? ` subtitle ${q(this.subtitle)}` : ''}`], { stdio: 'ignore' }).unref();
    }
    setImmediate(() => this.emit('show', { preventDefault() {} }));
  }
  close() {
    this.emit('close', { preventDefault() {} });
  }
}

const shortcuts = new Set();
const globalShortcut = {
  register: () => false,
  registerAll() {},
  isRegistered: (a) => shortcuts.has(a),
  unregister: (a) => shortcuts.delete(a),
  unregisterAll: () => shortcuts.clear(),
};

let feedURL = '';
const autoUpdater = Object.assign(new EventEmitter(), {
  setFeedURL(options) {
    feedURL = typeof options === 'string' ? options : (options && options.url) || '';
  },
  getFeedURL: () => feedURL,
  checkForUpdates() {
    setImmediate(() => autoUpdater.emit('update-not-available'));
  },
  quitAndInstall() {},
});

const safeStorage = {
  isEncryptionAvailable: () => false,
  isAsyncEncryptionAvailable: () => Promise.resolve(false),
  encryptString() {
    throw new Error('Error while encrypting the text provided to safeStorage.encryptString. Encryption is not available.');
  },
  decryptString() {
    throw new Error('Error while decrypting the ciphertext provided to safeStorage.decryptString. Decryption is not available.');
  },
  encryptStringAsync() {
    return Promise.reject(new Error('Encryption is not available.'));
  },
  decryptStringAsync() {
    return Promise.reject(new Error('Decryption is not available.'));
  },
  setUsePlainTextEncryption() {},
  getSelectedStorageBackend: () => 'basic_text',
};

const desktopCapturer = { getSources: () => Promise.resolve([]) };

class Tray extends EventEmitter {
  constructor(image) {
    super();
    this._image = image;
    this._destroyed = false;
    this._title = '';
    this._tooltip = '';
  }
  destroy() {
    this._destroyed = true;
  }
  isDestroyed() {
    return this._destroyed;
  }
  setImage(i) {
    this._image = i;
  }
  setPressedImage() {}
  setToolTip(t) {
    this._tooltip = t;
  }
  setTitle(t) {
    this._title = t;
  }
  getTitle() {
    return this._title;
  }
  setIgnoreDoubleClickEvents() {}
  getIgnoreDoubleClickEvents() {
    return false;
  }
  displayBalloon() {}
  removeBalloon() {}
  focus() {}
  popUpContextMenu() {}
  closeContextMenu() {}
  setContextMenu() {}
  getBounds() {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
}

class TouchBarItem extends EventEmitter {
  constructor(options = {}) {
    super();
    Object.assign(this, options);
  }
}
class TouchBar {
  constructor(options = {}) {
    this.items = options.items || [];
    this.escapeItem = options.escapeItem || null;
  }
}
for (const name of ['TouchBarButton', 'TouchBarColorPicker', 'TouchBarGroup', 'TouchBarLabel', 'TouchBarPopover', 'TouchBarScrubber', 'TouchBarSegmentedControl', 'TouchBarSlider', 'TouchBarSpacer', 'TouchBarOtherItemsProxy']) {
  TouchBar[name] = class extends TouchBarItem {};
}

class ShareMenu extends EventEmitter {
  popup() {}
  closePopup() {}
}

/**
 * Electron's views: a tree of them in each window (`win.contentView`, its children added with `addChildView`), each
 * with its bounds (in its parent's coordinates) and visibility. The window's FrogLight draws the page of each
 * WebContentsView in it at the view's place in the window, as the tree paints (windows.cjs `_layoutViews`); a change
 * to the tree lays it out again. Plain views (View, ImageView) draw nothing of their own (docs/electron-compat.md).
 */
const things = require('./things.cjs');
let motion = 0; // the seconds the change under way is reached in (View.animate)
const viewsChanged = (...views) => require('./windows.cjs').viewsChanged(motion, ...views);
class View extends EventEmitter {
  #children = [];
  constructor() {
    super();
    this._bounds = { x: 0, y: 0, width: 0, height: 0 };
    this._visible = true;
    this._parent = null;
    this._window = null;
  }
  /** Its child views, bottom to top (a copy, as Electron's `children` is). */
  get children() {
    return [...this.#children];
  }
  /** `view` on top of the others (or at `index`); a view already in a tree is moved here. */
  addChildView(view, index) {
    if (!(view instanceof View) || view === this) throw new TypeError('addChildView expects a View');
    if (view._parent) view._parent.removeChildView(view);
    const at = Number.isInteger(index) && index >= 0 && index < this.#children.length ? index : this.#children.length;
    this.#children.splice(at, 0, view);
    view._parent = this;
    viewsChanged(this);
  }
  removeChildView(view) {
    const at = this.#children.indexOf(view);
    if (at < 0) return;
    this.#children.splice(at, 1);
    view._parent = null;
    viewsChanged(this);
  }
  setBounds(b) {
    const next = { x: Math.round(+b.x || 0), y: Math.round(+b.y || 0), width: Math.max(0, Math.round(+b.width || 0)), height: Math.max(0, Math.round(+b.height || 0)) };
    const changed = ['x', 'y', 'width', 'height'].some((k) => next[k] !== this._bounds[k]);
    this._bounds = next;
    if (changed) {
      this.emit('bounds-changed');
      viewsChanged(this);
    }
  }
  getBounds() {
    return { ...this._bounds };
  }
  /** The colour drawn under a WebContentsView's page (Electron's '#RRGGBB' or '#AARRGGBB', rgb(), rgba(), 'transparent'; white otherwise). */
  setBackgroundColor(color) {
    this._background = color == null ? null : String(color);
    viewsChanged(this);
  }
  setVisible(visible) {
    const next = !!visible;
    if (next === this._visible) return;
    this._visible = next;
    viewsChanged(this);
  }
  getVisible() {
    return this._visible;
  }
  /** Its corners rounded, its page's with them, by `radius` points (Electron's: the same at the four). */
  setBorderRadius(radius) {
    const next = Number.isFinite(+radius) ? Math.max(0, +radius) : 0;
    if (next === (this._radius || 0)) return;
    this._radius = next;
    viewsChanged(this);
  }
  /**
   * Its page turned, moved in depth or scaled about its centre: the 16 numbers of a CSS matrix3d (its perspective with
   * them; null: flat), and how opaque it is. Every frame of the page is shown so by the system's compositor: a page
   * playing goes on playing. A page turned takes no pointer: a press there is the window's page's. (Ours: Electron has none.)
   */
  setTransform(matrix, { opacity = 1 } = {}) {
    if (matrix != null && !(matrix.length === 16 && Array.from(matrix).every(Number.isFinite))) throw new TypeError('setTransform expects the 16 numbers of a matrix3d, or null');
    this._transform = matrix == null ? null : Array.from(matrix);
    this._opacity = Number.isFinite(+opacity) ? Math.min(1, Math.max(0, +opacity)) : 1;
    viewsChanged(this);
  }
  /**
   * This plain View shows what `view`'s page shows, as it changes, `light` times as bright (0 to 1; null: no more): a
   * reflection, or its side when it is turned (stacked behind it, each a little further). With `part`, the number of a
   * thing the page paints apart (`filter: -unbound-layer(<number>)`), it shows that alone: where it is on the page, moved by
   * this view's own `x` and `y` (its size is the thing's), turned about the page's centre. (Ours.)
   */
  setMirror(view, { light = 1, part = 0 } = {}) {
    if (view != null && !(view instanceof View && view !== this)) throw new TypeError('setMirror expects a View, or null');
    const next = view == null ? null : { view, light: Number.isFinite(+light) ? Math.min(1, Math.max(0, +light)) : 1, part: Number.isInteger(part) && part > 0 && part <= 65535 ? part : 0 };
    if ((next && next.view) === (this._mirror && this._mirror.view) && (!next || (next.light === this._mirror.light && next.part === this._mirror.part))) return;
    this._mirror = next;
    viewsChanged(this);
  }
  /** What `change` does to views' places, corners, turns and opacity is reached in `seconds`, drawn by the system at the screen's own rate. (Ours.) */
  static animate(seconds, change) {
    motion = Math.min(10, Math.max(0, +seconds || 0));
    try {
      return change();
    } finally {
      motion = 0;
    }
  }
}
/**
 * A view showing a page: its WebContents is always there, the one it was given (`webContents`) or a new one from its
 * `webPreferences` (windows.cjs viewWebContents), its page drawn at the view's place in the window it is in.
 */
class WebContentsView extends View {
  constructor(options = {}) {
    super();
    const windowsModule = require('./windows.cjs');
    this.webContents = windowsModule.viewWebContents(options || {});
    if (!this.webContents._view) this.webContents._view = this;
  }
  #layers = new Map(); // the views of the things taken, by number (null: taken, shown nowhere)
  #watched = false;
  /**
   * The things of its page, one by one: what `select` (a CSS selector) names, or all it shows; each as `{ id, kind
   * ('button', 'field', 'link', 'picture', 'text', 'box'), tag, role, name, classes, text, box, radius, parent, depth }`, in
   * the page's order (`parent`: the thing it is in, 0 for none). (Ours: Electron has none.)
   */
  things(select = '') {
    return this.webContents.executeJavaScript(things.said({ do: 'list', select: select === 'all' ? '' : String(select) }));
  }
  /**
   * Takes things of its page off it: every one ('all'), those of a CSS selector, or those for which `which(thing)` says 'layer'
   * (or true; 'hide': off the page and shown nowhere). Each is painted apart from now on, as it changes, and shown by a view
   * of its own (its `thing` says what it is), put over this one where the thing was, turned as this one: moved, turned, faded
   * and stacked from there as any View. Asked again, it keeps the views it gave, adds those of the new things that are
   * picked, and gives back the others. (Ours.)
   */
  async take(which = 'all') {
    const list = await this.things(typeof which === 'function' ? '' : which);
    const picked = things.picked(list, which);
    const keep = new Set(picked.map((p) => p.thing.id));
    const back = [...this.#layers.keys()].filter((id) => !keep.has(id));
    const given = new Set(await this.webContents.executeJavaScript(things.said({ do: 'give', apart: [...keep], back })));
    for (const id of back) this.#drop(id);
    // (A page gone elsewhere takes its things with it.)
    if (!this.#watched) this.webContents.on('did-navigate', () => { for (const id of [...this.#layers.keys()]) this.#drop(id); });
    this.#watched = true;
    const parent = this._parent;
    let at = parent ? parent.children.indexOf(this) + 1 : 0;
    const out = [];
    for (const { thing, as } of picked) {
      if (!given.has(thing.id)) continue;
      let layer = this.#layers.get(thing.id);
      if (!this.#layers.has(thing.id) || (as === 'hide') !== (layer === null)) {
        this.#drop(thing.id);
        layer = as === 'hide' ? null : new View();
        this.#layers.set(thing.id, layer);
        if (layer) {
          layer.setMirror(this, { part: thing.id });
          if (this._transform) layer.setTransform(this._transform, { opacity: this._opacity });
          if (parent) parent.addChildView(layer, at);
        }
      }
      if (!layer) continue;
      layer.thing = thing;
      if (parent && layer._parent === parent) at = parent.children.indexOf(layer) + 1;
      out.push(layer);
    }
    return out;
  }
  /** What was taken off its page is on it again, all of it or `layers`; their views are gone. (Ours.) */
  async giveBack(layers = null) {
    const ids = [...this.#layers].filter(([, layer]) => !layers || layers.includes(layer)).map(([id]) => id);
    for (const id of ids) this.#drop(id);
    await this.webContents.executeJavaScript(things.said({ do: 'give', back: layers ? ids : 'all' }));
  }
  #drop(id) {
    const layer = this.#layers.get(id);
    this.#layers.delete(id);
    if (!layer) return;
    layer.setMirror(null);
    if (layer._parent) layer._parent.removeChildView(layer);
  }
}
class ImageView extends View {
  setImage() {}
}

/**
 * A service worker of a session. Electron makes them (`session.serviceWorkers.getWorkerFromVersionID`) and never lets
 * an app construct one; unbound-electron's windows run no service workers, so none is ever made.
 */
class ServiceWorkerMain extends EventEmitter {
  constructor() {
    super();
    throw new TypeError('ServiceWorkerMain cannot be constructed: a session gives it (unbound-electron runs no service workers)');
  }
}

/** Shared GPU textures across processes (Electron's offscreen rendering): FrogLight has none to give. */
const noSharedTexture = () => new Error('unbound-electron: sharedTexture is not supported (docs/electron-compat.md)');
const sharedTexture = {
  importSharedTexture() {
    throw noSharedTexture();
  },
  sendSharedTexture: () => Promise.reject(noSharedTexture()),
};

const inAppPurchase = Object.assign(new EventEmitter(), {
  purchaseProduct: () => Promise.resolve(false),
  getProducts: () => Promise.resolve([]),
  canMakePayments: () => false,
  restoreCompletedTransactions() {},
  getReceiptURL: () => '',
  finishAllTransactions() {},
  finishTransactionByDate() {},
});
const pushNotifications = Object.assign(new EventEmitter(), {
  registerForAPNSNotifications: () => Promise.reject(new Error('unbound-electron: no push notifications')),
  unregisterForAPNSNotifications() {},
});

module.exports = {
  _themeChanged: themeChanged,
  screen,
  shell,
  nativeTheme,
  systemPreferences,
  clipboard,
  ClipboardItem,
  nativeImage,
  NativeImage,
  net,
  powerMonitor,
  powerSaveBlocker,
  crashReporter,
  contentTracing,
  Notification,
  globalShortcut,
  autoUpdater,
  safeStorage,
  desktopCapturer,
  Tray,
  TouchBar,
  ShareMenu,
  View,
  WebContentsView,
  ImageView,
  inAppPurchase,
  pushNotifications,
  ServiceWorkerMain,
  sharedTexture,
  fetchWithSession,
};
