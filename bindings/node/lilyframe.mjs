// @ts-self-types="./lilyframe.d.ts"
// A LilyFrame page in Node (26 and later, --experimental-ffi) and Deno (2.9 and later, --allow-ffi --allow-read --allow-env).
// What each call promises is said in native/lilyframe-embed/include/lilyframe_embed.h; the numbers here are that header's.
import { EventEmitter } from 'node:events';
import { existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import process from 'node:process';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { inspect } from 'node:util';

const ABI = 1;
const [OK, BUFFER_TOO_SMALL, NOTHING, TIMEOUT, INVALID_VIEW, UNSUPPORTED, BUSY] = [0, 2, 3, 4, 5, 6, 13];
const STATUSES = ['OK', 'INVALID_ARGUMENT', 'BUFFER_TOO_SMALL', 'NOTHING', 'TIMEOUT', 'INVALID_VIEW', 'UNSUPPORTED', 'LOAD_FAILED',
  'PANIC', 'TOO_MANY', 'ABI_MISMATCH', 'ALREADY_SET', 'WRONG_THREAD', 'BUSY', 'CALL_FAILED'];
const EVENTS = ['', 'frame', 'loaded', 'load-failed', 'title', 'cursor', 'message', 'navigate', 'open', 'clipboard', 'caret',
  'console', 'dead', 'change', 'call', 'return', 'diagnostic', 'address'];
const GRANTS = { network: 1, 'clipboard-write': 2, storage: 4, 'native-logic': 8 };
const FORMATS = { bgra: 0, rgba: 1 };
const POINTER = { move: 1, down: 2, up: 3, leave: 4 };
const BUTTONS = { left: 0, right: 1, middle: 2 };
const KEYS = { up: 0, down: 1, repeat: 2 };
const UNITS = { notches: 0, pixels: 1 };
const WAITS = { loaded: 1, idle: 2 };
const WAYS = { back: 1, forward: 2, reload: 3, stop: 4 };
const MAX_DIRTY = 8;
/** Milliseconds, for a page to be built and drawn once. */
const OPENING = 60_000;
/** The most events kept for `poll`, and taken in one go: a page may talk without end. */
const MAX_SAID = 4096;

/** What each function takes; all of them answer a 32-bit number. Node and Deno name these types alike. */
const FUNCTIONS = {
  lfe_last_error: ['buffer', 'u32', 'u64'],
  lfe_init: ['u32', 'buffer'],
  lfe_view_create: ['u32', 'buffer', 'u64'],
  lfe_view_destroy: ['u64'],
  lfe_view_load_folder: ['u64', 'buffer', 'buffer'],
  lfe_view_load_file: ['u64', 'buffer'],
  lfe_view_load_html: ['u64', 'buffer', 'u32'],
  lfe_view_update: ['u64', 'buffer'],
  lfe_view_wait: ['u64', 'u32', 'u32'],
  lfe_view_resize: ['u64', 'u32', 'u32', 'f32'],
  lfe_view_focus: ['u64', 'u32'],
  lfe_view_visible: ['u64', 'u32'],
  lfe_view_color_scheme: ['u64', 'u32'],
  lfe_view_copy_pixels: ['u64', 'buffer', 'buffer', 'u64'],
  lfe_view_alpha_at: ['u64', 'f32', 'f32', 'buffer'],
  lfe_view_poll: ['u64', 'buffer', 'buffer', 'u32'],
  lfe_view_pointer: ['u64', 'u32', 'f32', 'f32', 'u32', 'u32'],
  lfe_view_wheel: ['u64', 'f32', 'f32', 'f32', 'f32', 'u32', 'u32'],
  lfe_view_key: ['u64', 'u32', 'u32', 'u32', 'buffer'],
  lfe_view_text: ['u64', 'buffer', 'u32'],
  lfe_view_compose: ['u64', 'buffer', 'u32', 'u32', 'u32'],
  lfe_view_clipboard: ['u64', 'buffer', 'u32'],
  lfe_view_post: ['u64', 'buffer', 'u32'],
  lfe_key_from_name: ['buffer'],
  lfe_view_open: ['u64', 'buffer'],
  lfe_view_open_sources: ['u64', 'buffer', 'u32'],
  lfe_view_set: ['u64', 'buffer', 'buffer', 'u32'],
  lfe_view_get: ['u64', 'buffer', 'buffer', 'u32', 'buffer'],
  lfe_view_call: ['u64', 'buffer', 'buffer', 'u32', 'buffer'],
  lfe_view_result: ['u64', 'u32', 'u32', 'buffer', 'u32', 'buffer'],
  lfe_view_abandon: ['u64', 'u32'],
  lfe_view_define: ['u64', 'buffer', 'u64', 'u64'],
  lfe_reply_json: ['u64', 'buffer', 'u32'],
  lfe_reply_error: ['u64', 'buffer'],
  lfe_reply_later: ['u64', 'buffer'],
  lfe_view_answer: ['u64', 'u32', 'buffer', 'u32', 'buffer'],
  lfe_view_style: ['u64', 'buffer', 'buffer'],
  lfe_view_describe: ['u64', 'buffer', 'u32', 'buffer'],
  lfe_view_allow: ['u64', 'buffer', 'buffer', 'buffer'],
  lfe_view_run: ['u64', 'buffer', 'buffer', 'u32', 'buffer'],
  lfe_view_go: ['u64', 'u32'],
};
/** Those that run a page, and so the functions of the program's that it calls. */
const RUNS_A_PAGE = new Set(['lfe_view_update', 'lfe_view_wait', 'lfe_view_result']);
/** What the library's lfe_function takes. */
const CALLED = ['u64', 'u64', 'u64', 'u32', 'u64'];

/** All that differs between the two runtimes: a library's functions, one of ours for it to call, and memory by its address. */
function runtime() {
  const each = (table, signature) =>
    Object.fromEntries(Object.entries(table).map(([name, takes]) => [name, signature(takes, RUNS_A_PAGE.has(name))]));
  if (globalThis.Deno) {
    const at = Deno.UnsafePointer.create, { getCString, getArrayBuffer } = Deno.UnsafePointerView;
    return {
      bind: (file, table) => Deno.dlopen(file, each(table, (takes, callback) => ({ parameters: takes, result: 'u32', callback }))).symbols,
      callback(run) {
        // (Kept in `native`, which nothing collects.)
        this.kept = new Deno.UnsafeCallback({ parameters: CALLED, result: 'void' }, run);
        return Deno.UnsafePointer.value(this.kept.pointer);
      },
      address: (bytes) => Deno.UnsafePointer.value(Deno.UnsafePointer.of(bytes)),
      string: (address) => getCString(at(address)),
      bytes: (address, length) => new Uint8Array(getArrayBuffer(at(address), length)),
    };
  }
  const ffi = process.getBuiltinModule('node:ffi');
  if (!ffi) throw new Error('LilyFrame needs node:ffi: Node 26 or later, started with --experimental-ffi');
  // (Node 26.5 passes wrong arguments once V8 has compiled a call that has a buffer and something else, after some thousands of
  // them. A call that has a `function` is never compiled so: every function above that takes a buffer has a u64 for this,
  // but `lfe_init`, called once.)
  const signature = (takes) => ({ arguments: takes.map((type) => (type === 'u64' ? 'function' : type)), return: 'u32' });
  return {
    bind(file, table) {
      const { lib, functions } = ffi.dlopen(file, each(table, signature));
      this.lib = lib;
      return functions;
    },
    callback(run) {
      return this.lib.registerCallback({ arguments: CALLED, return: 'void' }, run);
    },
    address: (bytes) => ffi.getRawPointer(bytes),
    string: (address) => ffi.toString(address),
    bytes: (address, length) => ffi.toBuffer(address, length),
  };
}

/** The library's functions, once it is loaded: one for the process. */
let native;

function load(file) {
  const here = runtime();
  const abi = here.bind(file, { lfe_abi_version: [] }).lfe_abi_version();
  if (abi !== ABI) throw new LilyFrameError('ABI_MISMATCH', `${file} is of the ABI ${abi}, and this module of ${ABI}`);
  const { lfe_view_abandon, ...required } = FUNCTIONS;
  // This addition is optional on earlier builds of the same ABI.
  let optional;
  try {
    optional = here.bind(file, { lfe_view_abandon });
  } catch {
    optional = {};
  }
  native = Object.assign(here, here.bind(file, required), optional);
}

function find() {
  const name = { darwin: 'liblilyframe_embed.dylib', win32: 'lilyframe_embed.dll' }[process.platform] ?? 'liblilyframe_embed.so';
  const here = dirname(fileURLToPath(import.meta.url));
  const told = process.env.LILYFRAME_EMBED;
  const places = [...(told ? [resolve(told)] : []), join(here, name), join(here, '..', 'lib', name)];
  const found = places.find((place) => existsSync(place));
  if (found) return found;
  throw new Error(`LilyFrame's library was not found${told ? '' : ' ($LILYFRAME_EMBED is not set)'}; looked for ${places.join(', ')}`);
}

export class LilyFrameError extends Error {
  name = 'LilyFrameError';

  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

function failure(status) {
  // (A build that fails tells all its mistakes: they may be long.)
  const text = new Uint8Array(16384);
  native.lfe_last_error(text, text.length, 0n);
  return new LilyFrameError(STATUSES[status] ?? `status ${status}`, decode(text.subarray(0, text.indexOf(0))));
}

function call(name, ...values) {
  const status = native[name](...values);
  if (status !== OK) throw failure(status);
}

const encode = (text) => new TextEncoder().encode(text);
const decode = (bytes) => new TextDecoder().decode(bytes);

/** For the functions that take a text without its length: they stop at the first NUL. */
function terminated(text) {
  if (text.includes('\0')) throw new TypeError('a path or a name holds no NUL');
  return encode(`${text}\0`);
}

/** What a site is given, by its names. (One with a space in it would be two.) */
function listed(names) {
  const wrong = names.find((name) => !name || /\s/.test(name));
  if (wrong !== undefined) throw new TypeError(`${inspect(wrong)} is not the name of a function or of a value`);
  return terminated(names.join(' '));
}

/** An origin as an address has it: "HTTPS://Docs.example.com.:443" is the site https://docs.example.com. */
const originOf = (address) => (URL.canParse(address) ? new URL(address).origin.replace(/\.(?=(:\d+)?$)/, '') : address);

/** Whether an origin is of a site as `allow` names it: that one, or every one under "https://*.example.com". */
const isOf = (origin, site) => origin === site || (site.startsWith('https://*.') && origin.startsWith('https://') && origin.endsWith(site.slice(9)));

/** A structure of `size` bytes and the texts it points to, in one piece of memory: each address is put where `at` says. */
function packed(size, texts) {
  const bytes = new Uint8Array(size + texts.reduce((sum, { text }) => sum + text.length, 0));
  const fields = new DataView(bytes.buffer), start = native.address(bytes);
  let end = size;
  for (const { at, text } of texts) {
    bytes.set(text, end);
    fields.setBigUint64(at, start + BigInt(end), true);
    end += text.length;
  }
  return { bytes, fields };
}

/** A text the library writes after the arguments given here. `status` is OK, or why there is none. */
function written(name, ...first) {
  const length = new Uint32Array(1);
  for (let size = 4096; ; size = length[0] + 1) {
    const buffer = new Uint8Array(size);
    const status = native[name](...first, buffer, size, length);
    if (status === BUFFER_TOO_SMALL && length[0] >= size) continue;
    return { status, text: status === OK ? decode(buffer.subarray(0, length[0])) : '' };
  }
}

// A whole number past 2^53 is a BigInt, both ways: Froglet's Int has 64 bits.
const exact = (_, value, { source }) =>
  typeof value === 'number' && !Number.isSafeInteger(value) && /^-?\d+$/.test(source) ? BigInt(source) : value;
const read = (json) => JSON.parse(json, /\d{16}/.test(json) ? exact : undefined);
const write = (value) => JSON.stringify(value, (_, v) => (typeof v === 'bigint' ? JSON.rawJSON(String(v)) : v));

/** A name's number in one of the tables above. */
function number(table, name) {
  if (!Object.hasOwn(table, name)) throw new TypeError(`${name} is none of ${Object.keys(table).join(', ')}`);
  return table[name];
}

/** The modifier keys, named as in the web's events: an event that comes from a browser is taken as it is. */
const modifiers = ({ shiftKey, ctrlKey, altKey, metaKey }) =>
  (shiftKey ? 1 : 0) | (ctrlKey ? 2 : 0) | (altKey ? 4 : 0) | (metaKey ? 8 : 0);

/**
 * Optional, once, before the first view: where the library is, the folder that keeps what pages granted `storage` store,
 * Froglet's compiler ('': none, as in a program that is shipped), and the folder of the program that shows pages of the web.
 */
export function open({ library, data, frog, pageHost } = {}) {
  if (native) throw new LilyFrameError('ALREADY_SET', 'open is called once, before the first view');
  load(library ? resolve(library) : find());
  const texts = [];
  if (data) texts.push({ at: 16, text: terminated(resolve(data)) });
  if (frog !== undefined) texts.push({ at: 24, text: terminated(frog && resolve(frog)) });
  if (pageHost) texts.push({ at: 32, text: terminated(resolve(pageHost)) });
  if (!texts.length) return;
  const { bytes, fields } = packed(64, texts);
  fields.setUint32(0, 64, true);
  call('lfe_init', ABI, bytes);
}

/** For this module's classes alone: the view's number, what is done when the program has asked for another page and each time the
 * page is waited for, and the oldest event. */
const ID = Symbol('id'), ASKED = Symbol('asked'), HEAR = Symbol('hear'), NEXT = Symbol('next');

export class View {
  [ID];
  #address = '';
  #ways = 0;
  #event = new DataView(new ArrayBuffer(32));
  #text = new Uint8Array(4096);
  #frame = new DataView(new ArrayBuffer(208));
  #pixels = null;
  #have = 0n;

  constructor({ width, height, scale = 1, transparent = false, scripts = true, threaded = false, dark = false, grants = [],
    format = 'rgba', maxFps = 0, watch = false }) {
    const options = new DataView(new ArrayBuffer(88));
    const flags = (transparent ? 1 : 0) | (scripts ? 0 : 2) | (threaded ? 4 : 0) | (watch ? 8 : 0);
    const granted = grants.reduce((bits, name) => bits | number(GRANTS, name), 0);
    const fields = [options.byteLength, flags, width, height, 0, number(FORMATS, format), granted, dark ? 1 : 0, maxFps];
    fields.forEach((value, i) => options.setUint32(4 * i, value, true));
    options.setFloat32(16, scale, true);
    // (No wake: it comes from other threads, whose calls end Node and hold Deno up. See `wait`.)
    if (!native) load(find());
    const id = new BigUint64Array(1);
    call('lfe_view_create', ABI, new Uint8Array(options.buffer), native.address(id));
    this[ID] = id[0];
  }

  /** The end of the view and of its page. Once more is nothing; any other call after it is an INVALID_VIEW. */
  close() {
    const status = native.lfe_view_destroy(this[ID]);
    if (status !== OK && status !== INVALID_VIEW) throw failure(status);
    this.#pixels = null;
  }

  [Symbol.dispose]() {
    this.close();
  }

  /** The address of the page of the web in the picture, as the events taken so far say it; '' for a page of the program's own. */
  get address() {
    return this.#address;
  }

  /** Whether `go` has a page to go back to, told with the address. */
  get canGoBack() {
    return (this.#ways & 1) !== 0;
  }

  get canGoForward() {
    return (this.#ways & 2) !== 0;
  }

  /** 'back', 'forward', 'reload' or 'stop', for pages of the web; false: there is nowhere to go. Events tell how it went. */
  go(where) {
    const status = native.lfe_view_go(this[ID], number(WAYS, where));
    if (status !== OK && status !== NOTHING) throw failure(status);
    return status === OK;
  }

  loadFolder(folder, page = 'index.html') {
    call('lfe_view_load_folder', this[ID], terminated(resolve(folder)), terminated(page));
    this[ASKED]();
  }

  loadFile(file) {
    call('lfe_view_load_file', this[ID], terminated(resolve(file)));
    this[ASKED]();
  }

  loadHtml(html) {
    const bytes = encode(html);
    call('lfe_view_load_html', this[ID], bytes, bytes.length);
    this[ASKED]();
  }

  /** The page's turn, now, on this thread. In how many seconds it wants the next: 0 at once, below 0 when only input changes it. */
  update() {
    const wake = new Float64Array(1);
    const status = native.lfe_view_update(this[ID], wake);
    if (status !== OK && status !== NOTHING) throw failure(status);
    return wake[0];
  }

  /**
   * Until the page is `loaded` (and drawn once), or `idle` (all input answered, nothing about to change): it asks every few
   * milliseconds, and the event loop goes on in between. A page that is not `threaded` runs here meanwhile.
   */
  async wait(what = 'idle', milliseconds = 10_000) {
    const until = performance.now() + milliseconds;
    for (;;) {
      const status = native.lfe_view_wait(this[ID], number(WAITS, what), 0);
      // (Busy: asked by a function that the page is calling.)
      const later = (status === TIMEOUT || status === BUSY) && performance.now() < until;
      const why = status !== OK && !later ? failure(status) : null;
      this[HEAR]();
      if (why) throw why;
      if (status === OK) return;
      await sleep(4);
    }
  }

  [ASKED]() {}

  [HEAR]() {}

  resize(width, height, scale = 1) {
    call('lfe_view_resize', this[ID], width, height, scale);
  }

  focus(on = true) {
    call('lfe_view_focus', this[ID], on ? 1 : 0);
  }

  visible(on = true) {
    call('lfe_view_visible', this[ID], on ? 1 : 0);
  }

  dark(on = true) {
    call('lfe_view_color_scheme', this[ID], on ? 1 : 0);
  }

  /**
   * The newest picture; null when it is the one given last. Its `pixels` are the view's own memory, the same from one picture
   * to the next: only the rectangles in `dirty` were written.
   */
  picture() {
    const frame = this.#frame;
    const bytes = new Uint8Array(frame.buffer);
    for (;;) {
      frame.setUint32(0, frame.byteLength, true);
      frame.setBigUint64(8, this.#have, true);
      frame.setUint32(40, 0, true);
      const status = native.lfe_view_copy_pixels(this[ID], bytes, this.#pixels, BigInt(this.#pixels?.length ?? 0));
      if (status === NOTHING) return null;
      if (status !== OK && status !== BUFFER_TOO_SMALL) throw failure(status);
      const [width, height, stride] = [32, 36, 40].map((at) => frame.getUint32(at, true));
      if (status === BUFFER_TOO_SMALL) {
        this.#pixels = new Uint8Array(stride * height);
        this.#have = 0n;
        continue;
      }
      this.#have = frame.getBigUint64(24, true);
      const dirty = Array.from({ length: Math.min(frame.getUint32(52, true), MAX_DIRTY) }, (_, i) => {
        const [x, y, width, height] = [0, 4, 8, 12].map((at) => frame.getUint32(56 + 16 * i + at, true));
        return { x, y, width, height };
      });
      const pixels = this.#pixels.subarray(0, stride * height);
      return { number: this.#have, width, height, stride, scale: frame.getFloat32(48, true), dirty, pixels };
    }
  }

  /** The opacity of the last picture at a point, 0 to 255: over a scene, the pointer is the page's where it is not 0. */
  alphaAt(x, y) {
    const alpha = new Uint32Array(1);
    call('lfe_view_alpha_at', this[ID], x, y, alpha);
    return alpha[0];
  }

  /** The oldest thing the page said; null when there is none. What it says in JSON is in `data`. */
  poll() {
    return this[NEXT](false);
  }

  /** The oldest event; null also, when `here`, where it is the address of another page, which stays there. */
  [NEXT](here) {
    const event = this.#event;
    const bytes = new Uint8Array(event.buffer);
    // (Without room for its text, an event is seen and stays.)
    for (let seen = !here; ;) {
      event.setUint32(0, event.byteLength, true);
      const status = native.lfe_view_poll(this[ID], bytes, this.#text, seen ? this.#text.length : 0);
      if (status === NOTHING) return null;
      if (status !== OK && status !== BUFFER_TOO_SMALL) throw failure(status);
      const length = event.getUint32(28, true), type = EVENTS[event.getUint32(4, true)];
      if (status === BUFFER_TOO_SMALL) {
        if (!seen && type === 'address') return null;
        if (length >= this.#text.length) this.#text = new Uint8Array(length + 1);
        seen = true;
        continue;
      }
      seen = !here;
      // (A later library may say more than this module knows.)
      if (!type) continue;
      const text = decode(this.#text.subarray(0, length));
      const [x, y, width, height] = [12, 16, 20, 24].map((at) => event.getFloat32(at, true));
      const said = { type, text, value: event.getInt32(8, true), x, y, width, height };
      if (type === 'address') [this.#address, this.#ways] = [text, said.value];
      if (type === 'message' || type === 'diagnostic') return { ...said, data: read(text) };
      if (type !== 'change' && type !== 'call') return said;
      const cut = text.indexOf('='), name = text.slice(0, cut), data = read(text.slice(cut + 1));
      return type === 'change' ? { ...said, name, value: data } : { ...said, name, data };
    }
  }

  /** All that the page said since the last time. */
  *events() {
    for (let left = MAX_SAID, event; left && (event = this.poll()); left--) yield event;
  }

  pointer(kind, x, y, { button = 'left', ...keys } = {}) {
    call('lfe_view_pointer', this[ID], number(POINTER, kind), x, y, number(BUTTONS, button), modifiers(keys));
  }

  click(x, y, options) {
    for (const kind of ['move', 'down', 'up']) this.pointer(kind, x, y, options);
  }

  /** Positive `dy`: towards the page's end. */
  wheel(x, y, dx, dy, { unit = 'pixels', ...keys } = {}) {
    call('lfe_view_wheel', this[ID], x, y, dx, dy, number(UNITS, unit), modifiers(keys));
  }

  /** `code`: the key's place, as KeyboardEvent.code. `text`: what it types; with Control or Command held, its letter. */
  key(action, code, { text, ...keys } = {}) {
    const key = native.lfe_key_from_name(terminated(code));
    call('lfe_view_key', this[ID], number(KEYS, action), key, modifiers(keys), text === undefined ? null : terminated(text));
  }

  text(text) {
    const bytes = encode(text);
    call('lfe_view_text', this[ID], bytes, bytes.length);
  }

  /** An input method's text at the caret, until `text` replaces it: `start` and `end`, its selection, as in a string. */
  compose(text, start = text.length, end = start) {
    const bytes = encode(text);
    const at = (index) => encode(text.slice(0, index)).length;
    call('lfe_view_compose', this[ID], bytes, bytes.length, at(start), at(end));
  }

  /** The text the next paste takes. */
  clipboard(text) {
    const bytes = encode(text);
    call('lfe_view_clipboard', this[ID], bytes, bytes.length);
  }

  /** A value for the page's `lilyframe.onmessage`. */
  post(value) {
    const bytes = encode(write(value));
    call('lfe_view_post', this[ID], bytes, bytes.length);
  }
}

/** The pages whose functions the library calls, by their views' numbers: nothing of them is collected before `close`. */
const pages = new Map();
/** The one function the library calls, for them all. */
let called;

/** The page's error, and the program's own on its console. */
function failed(error) {
  console.error(error);
  const why = error instanceof Error ? `${error.name}: ${error.message}` : inspect(error);
  // (The library refuses a longer one than it takes, and the page would know nothing of it.)
  return terminated(Array.from(why.replaceAll('\0', ' ')).slice(0, 4000).join(''));
}

/**
 * A page of the program's own, bound to it: a .fletx file with its .moss styles, or an .html one.
 *
 *   const hud = await Page.open('ui/hud.fletx', { width: 300, height: 260 });
 *   hud.define('price', (item) => prices[item]);          // its `extern "app" fun price(item: String): Int`
 *   hud.on('change', ({ name, value }) => ...);           // told when the page changes a value
 *   hud.set('health', 73);                                // a value of its `store`
 *   const now = await hud.call('heal', 10);               // its `export fun heal(amount: Int): Int`
 *   hud.setStyle('color.accent', '#2f9e44');              // a MOSS token
 *
 * An address, 'https://example.com', opens as a file does: a page of the web, in a process of its own, which has nothing of the
 * program's but what `allow` gives its site. `address` says whose page is in the picture: show it.
 *
 *   page.allow('https://docs.example.com', { open: (sample) => editor.open(samples[sample]) }, ['theme']);
 *   page.show('https://docs.example.com/start');          // there: await lilyframe.app.open('Ball'), lilyframe.values.theme
 *   page.set('theme', 'dark');
 *
 * The page calls the program's functions, and `on`'s listeners are called, inside `update`, `wait`, `call`, `run`, `poll` and
 * `events`. From inside a function the page can be told things (`set`, `send`), not updated or closed: it is in the middle of its
 * turn.
 */
export class Page extends View {
  #threaded;
  #watch;
  #timeout;
  #functions = new Map();
  /** The names `define` gave, and those each site has by `allow`: a function of `#functions` is somebody's. */
  #own = new Set();
  #sites = new Map();
  #listeners = new EventEmitter();
  /** Events for `poll`, each with the origin of the page of the web that said it, '' for one of the program's own. */
  #said = [];
  /** The program takes events by `poll`; it asked for a page, which has not come yet. */
  #polls = false;
  #asks = false;
  #closed = false;

  constructor(options = {}) {
    super(options);
    ({ threaded: this.#threaded = false, watch: this.#watch = false, timeout: this.#timeout = 10_000 } = options);
  }

  /** The page of a file or a folder, of an address, or of texts, there and drawn. Froglet's is built first when it changed. */
  static async open(source, options) {
    const page = new this(options);
    try {
      page.show(source);
      await page.wait('loaded', OPENING);
      return page;
    } catch (error) {
      page.close();
      throw error;
    }
  }

  /** Shows another page in this one's place, at its next turns; functions stay defined. */
  show(source) {
    if (typeof source === 'string' || source instanceof URL) {
      const web = /^https?:\/\//i.test(source);
      const place = web ? String(source) : source instanceof URL ? fileURLToPath(source) : resolve(source);
      call('lfe_view_open', this[ID], terminated(place));
      this[ASKED]();
      return;
    }
    const files = Object.entries(source).map(([name, text]) => [terminated(name), encode(text)]);
    const texts = files.flatMap(([name, text], i) => [{ at: 24 * i, text: name }, { at: 24 * i + 8, text }]);
    const { bytes, fields } = packed(24 * files.length, texts);
    files.forEach(([, text], i) => fields.setUint32(24 * i + 16, text.length, true));
    call('lfe_view_open_sources', this[ID], bytes, files.length);
    this[ASKED]();
  }

  /** (What a site said and nobody polled yet would pass for the word of the page that comes.) */
  [ASKED]() {
    this.#asks = true;
    this.#forget(() => undefined);
  }

  /** Of what sites said and nobody polled yet, only what they are `given` stays. */
  #forget(given) {
    this.#said = this.#said.filter(({ event: { type, name }, from }) => {
      if (!from || !['message', 'change', 'call'].includes(type)) return true;
      const has = given(from);
      return has !== undefined && (type === 'message' || has[type === 'call' ? 'functions' : 'values'].includes(name));
    });
  }

  /** What an origin has, by its own name, else by the longest it is under. */
  #given(origin) {
    const under = [...this.#sites.keys()].filter((site) => isOf(origin, site)).sort((x, y) => y.length - x.length);
    return this.#sites.get(origin) ?? this.#sites.get(under[0]);
  }

  /** The names of all functions that sites have, but this one. */
  #names(but) {
    return [...this.#sites].flatMap(([site, { functions }]) => (site === but ? [] : functions));
  }

  close() {
    super.close();
    this.#closed = true;
    pages.delete(this[ID]);
  }

  set(name, value) {
    const json = write(value);
    if (json === undefined) throw new TypeError(`${name}: ${inspect(value)} has no JSON`);
    const bytes = encode(json);
    call('lfe_view_set', this[ID], terminated(name), bytes, bytes.length);
  }

  /** The last value, the program's or the page's; undefined when there is none yet. */
  get(name) {
    const { status, text } = written('lfe_view_get', this[ID], terminated(name));
    if (status !== OK && status !== NOTHING) throw failure(status);
    return status === OK ? read(text) : undefined;
  }

  /**
   * Calls a function of the page's. A promise, for the page's function may itself wait for one of the program's that answers
   * later: a call that held this thread until then would wait for ever.
   */
  async call(name, ...given) {
    const asked = new Uint32Array(1);
    this.#ask(name, given, asked);
    return this.#result(asked);
  }

  async #result(asked) {
    const until = performance.now() + this.#timeout;
    for (;;) {
      // (A page that runs on this thread runs here, for a millisecond.)
      const { status, text } = written('lfe_view_result', this[ID], asked[0], this.#threaded ? 0 : 1);
      const later = (status === TIMEOUT || status === BUSY) && performance.now() < until;
      const why = status !== OK && !later ? failure(status) : null;
      if (native.lfe_view_abandon && !later && (status === TIMEOUT || status === BUSY)) call('lfe_view_abandon', this[ID], asked[0]);
      this[HEAR]();
      if (why) throw why;
      if (!later) return read(text);
      await sleep(4);
    }
  }

  /** Calls a function of the page's without waiting; a failure is told on its console. */
  send(name, ...given) {
    this.#ask(name, given, null);
  }

  #ask(name, given, asked) {
    const bytes = encode(write(given));
    call('lfe_view_call', this[ID], terminated(name), bytes, bytes.length, asked);
  }

  /** Gives the page a function by its name; null takes it back. An async one answers the page later. */
  define(name, run) {
    if (run === null) {
      if (this.#own.delete(name)) this.#release([name]);
      return;
    }
    this.#check(name, run, this.#names());
    this.#give(name, run);
    this.#own.add(name);
  }

  /** `others`: the names that others have. */
  #check(name, run, others) {
    if (typeof run !== 'function') throw new TypeError(`${name} is ${inspect(run)}, not a function`);
    if (others.includes(name) && this.#functions.get(name) !== run) {
      throw new Error(`${name} is another function already: a view has one of each name, for its own pages and for all sites`);
    }
  }

  /** Takes back those of these functions that nobody has any more. */
  #release(names) {
    const had = new Set([...this.#own, ...this.#names()]);
    for (const name of names) if (!had.has(name)) this.#give(name, null);
  }

  #give(name, run) {
    if (!this.#threaded) {
      called ??= native.callback((view, name, given, length, reply) => {
        try {
          pages.get(view)?.#called(native.string(name), decode(native.bytes(given, length)), reply);
        } catch {
          // The page is answered null. (An error that left this function would end the process.)
        }
      });
      call('lfe_view_define', this[ID], terminated(name), run ? called : 0n, this[ID]);
      pages.set(this[ID], this);
    }
    if (run) this.#functions.set(name, run);
    else this.#functions.delete(name);
  }

  /**
   * Binds a site: its pages have the `lilyframe` object of an own page for these functions, these values of `set`'s, and messages,
   * and for nothing else. Any other site has nothing. The last call for an origin counts.
   *
   * Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is read by
   * `get` while it is there, and is as true as the site wants: keep what counts in the program.
   *
   * `origin`: 'https://docs.example.com', or 'https://*.example.com' for every site under that one.
   */
  allow(origin, functions = {}, values = []) {
    const site = originOf(origin), names = Object.keys(functions), others = [...this.#own, ...this.#names(site)];
    for (const name of names) this.#check(name, functions[name], others);
    call('lfe_view_allow', this[ID], terminated(origin), listed(names), listed(values));
    this.#bind(site, { functions: names, values: [...values] });
    for (const name of names) this.#give(name, functions[name]);
  }

  /** (What the library lets go of when it is told, goes here too.) */
  #bind(site, given) {
    const had = this.#sites.get(site)?.functions ?? [];
    if (given) this.#sites.set(site, given);
    else this.#sites.delete(site);
    this.#forget((origin) => this.#given(origin));
    this.#release(had);
  }

  /** Takes back all that `allow` gave: once this returns, no function runs for the site and nothing it said comes. */
  disallow(origin) {
    call('lfe_view_allow', this[ID], terminated(origin), null, null);
    this.#bind(originOf(origin), null);
  }

  /**
   * Runs a script in the page of the web there, and answers its last value, awaited; it needs no `allow`. With an origin, the
   * script is for that site alone: when another page is there, it is not run, and that is an error of status NOTHING.
   */
  async run(script, origin) {
    const bytes = encode(script), asked = new Uint32Array(1);
    call('lfe_view_run', this[ID], origin === undefined ? null : terminated(origin), bytes, bytes.length, asked);
    return this.#result(asked);
  }

  #called(name, given, reply) {
    try {
      const value = this.#functions.get(name)(...read(given));
      if (typeof value?.then === 'function') return this.#calledLater(name, value, reply);
      const bytes = encode(write(value) ?? 'null');
      call('lfe_reply_json', reply, bytes, bytes.length);
    } catch (error) {
      native.lfe_reply_error(reply, failed(error));
    }
  }

  #calledLater(name, promise, reply) {
    const ask = new Uint32Array(1);
    const status = native.lfe_reply_later(reply, ask);
    const why = status === OK ? null : failure(status);
    this.#answer(ask[0], promise);
    // (The library refuses alike when the page waits for the answer now, and when it wants none.)
    if (why && !(status === UNSUPPORTED && !this.#answers(name))) throw why;
  }

  /** Whether a Froglet page wants an answer of this function of the program's. */
  #answers(name) {
    return this.describe()?.application.some((f) => f.name === name && f.returns !== 'Void') ?? false;
  }

  async #answer(ask, promise) {
    let json = 'null', why = null;
    try {
      json = write(await promise) ?? 'null';
    } catch (error) {
      why = failed(error);
    }
    if (!ask) return;
    const bytes = encode(json);
    const status = native.lfe_view_answer(this[ID], ask, bytes, bytes.length, why);
    // (Refused when it is too long, and when that page, or the view, is gone: then nobody waits for it any more.)
    if (status !== OK && !why) this.#refuse(ask, failure(status).message);
  }

  #refuse(ask, why) {
    if (ask) native.lfe_view_answer(this[ID], ask, null, 0, terminated(why));
  }

  /** Changes a MOSS token ('color.accent') or a CSS custom property ('--accent'); '' gives it back its own value. */
  setStyle(name, value) {
    call('lfe_view_style', this[ID], terminated(name), terminated(value));
  }

  /** What a Froglet page shares, with its types: values, functions, styles. Null for another page. */
  describe() {
    const { status, text } = written('lfe_view_describe', this[ID]);
    if (status !== OK && status !== NOTHING) throw failure(status);
    return status === OK ? read(text) : null;
  }

  /** `listener` is given each event of this type, as `poll` gives them. */
  on(type, listener) {
    if (!EVENTS.includes(type)) throw new TypeError(`${type} is none of ${EVENTS.slice(1).join(', ')}`);
    this.#listeners.on(type, listener);
    return this;
  }

  off(type, listener) {
    this.#listeners.off(type, listener);
    return this;
  }

  update() {
    const wanted = super.update();
    this[HEAR]();
    return wanted;
  }

  /**
   * The oldest thing the page said; null when there is none. What the program says next goes to the page whose `address` it was
   * given last. So a program that polls does it at each turn: where the user went waits for that, and all that is said there.
   */
  poll() {
    this.#polls = true;
    while (!this.#said.length && this.#hear(false));
    return this.#said.shift()?.event ?? null;
  }

  /** Takes what there is, for who listens and for `poll`: but not where the user went, once the program polls. */
  [HEAR]() {
    for (let left = MAX_SAID; left && this.#hear(this.#polls && !this.#asks); left--);
  }

  /** Takes one event; false when there is none, or, when `here`, where it is the address of another page. */
  #hear(here) {
    // (A listener may close the page.)
    const event = this.#closed ? null : this[NEXT](here);
    if (!event) return false;
    if (event.type === 'address' || event.type === 'load-failed') this.#asks = false;
    // (Threads of the library's cannot call JavaScript: the functions of a page that has its own are called from here.)
    const run = event.type === 'call' && this.#functions.get(event.name);
    if (run) {
      this.#answer(event.value, (async () => run(...event.data))());
      return true;
    }
    // (No other answer would come.)
    if (event.type === 'call') this.#refuse(event.value, `the program has no function ${event.name}`);
    this.#said.push({ event, from: this.address && originOf(this.address) });
    if (this.#said.length > MAX_SAID) this.#said.shift();
    if (event.type === 'diagnostic' && this.#watch) {
      const { file, line, column, code, message } = event.data;
      console.error(`${file}:${line}:${column}: ${code} ${message}`);
    }
    this.#listeners.emit(event.type, event);
    return true;
  }
}

/**
 * A Froglet script without a page (.flet): rules, tools, mods. What a Page has, but no picture.
 *
 *   const rules = await Script.open('mods/rules.flet');
 *   rules.define('random', (most) => Math.floor(Math.random() * most));
 *   const hit = await rules.call('strike', 10, 3);
 */
export class Script extends Page {
  constructor(options) {
    super({ ...options, width: 1, height: 1 });
  }
}
