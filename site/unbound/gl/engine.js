// LilyFrame's engine in a web page. What a page imports: it loads the module on demand and opens documents, each in a worker
// of its own (worker.js). A document gives lists to draw (renderer.js) and says what happens in it; surface.js puts it in a
// canvas and gives it the pointer and the keys.

const here = import.meta.url;
/** The cursors, in the engine's order (compiler/src/node.rs). */
const CURSORS = ('auto default none context-menu help pointer progress wait cell crosshair text vertical-text alias copy move no-drop not-allowed '
  + 'grab grabbing all-scroll col-resize row-resize n-resize e-resize s-resize w-resize ne-resize nw-resize se-resize sw-resize ew-resize '
  + 'ns-resize nesw-resize nwse-resize zoom-in zoom-out').split(' ');

/** The module, from a file compressed beforehand: a server has nothing to do (one that says it is compressed has undone it already). */
async function compiled(address) {
  const answer = await fetch(address);
  if (!answer.ok) throw Error(`The engine did not come (${answer.status}).`);
  const reader = answer.body.getReader(), first = await reader.read();
  let body = new ReadableStream({
    start: to => to.enqueue(first.value),
    pull: async to => { const { done, value } = await reader.read(); if (done) to.close(); else to.enqueue(value); },
  });
  if (first.value[0] === 0x1f) body = body.pipeThrough(new DecompressionStream('gzip'));
  return WebAssembly.compileStreaming(new Response(body, { headers: { 'content-type': 'application/wasm' } }));
}

export class Engine {
  /** Whether this browser has all it takes. */
  static get possible() {
    return typeof WebAssembly === 'object' && typeof DecompressionStream === 'function' && typeof OffscreenCanvas === 'function' && typeof WebGL2RenderingContext === 'function';
  }
  /** Fetches and compiles the module, once; `open` does it too. */
  load() {
    return this.module ||= compiled(new URL('engine.wasm.gz', here)).catch(error => {
      this.module = null;
      throw error;
    });
  }
  /** Opens a page: `address`, `width`, `height` (CSS pixels), `scale` (device pixels in one), `dark`, `clear` (nothing under a page
   *  that paints no ground), `fragment`, `program` and `given` (INTERFACE.md), `owners` (each frame says whose its items are: relief.js).
   *  The document is there at once; `await page.ready` for its first picture. */
  open(options) { return new Page(this, options); }
}

export class Page {
  constructor(engine, { address, width, height, scale = 1, dark = false, clear = false, fragment = '', program = null, given = null, owners = false }) {
    Object.assign(this, { address: new URL(address, document.baseURI).href, width, height, scale, program, title: '', cursor: 'default', link: null, y: 0, max: 0, zoom: 1, editing: false, caret: null, room: 0 });
    this.listeners = new Map();
    this.worker = new Worker(new URL('worker.js', here), { type: 'module', name: 'LilyFrame: ' + this.address });
    this.worker.onmessage = ({ data }) => this.hear(data);
    this.worker.onerror = e => this.hear({ kind: 'failed', reason: e.message || 'The engine did not start.' });
    this.ready = new Promise((yes, no) => { this.on('ready', () => yes(this)); this.on('failed', ({ reason }) => no(Error(reason))); });
    this.ready.catch(() => {});                                // (who does not wait for it listens to `failed`)
    engine.load().then(module => this.say({ kind: 'open', module, address: this.address, size: { width, height, scale }, dark, clear, fragment, program, given, owners }),
      error => this.hear({ kind: 'failed', reason: error.message }));
  }

  // ---- What happens in it ----
  /** Calls `then` at each event of this name; what it returns stops that. */
  on(name, then) {
    if (!this.listeners.has(name)) this.listeners.set(name, new Set());
    this.listeners.get(name).add(then);
    return () => this.listeners.get(name).delete(then);
  }
  tell(name, event) { for (const then of [...this.listeners.get(name) || []]) then(event); }
  hear({ kind, ...m }) {
    if (!this.worker) return;                                  // closed: what was on its way counts no more
    if (kind === 'state') return this.state(m);
    if (kind === 'event') return this.tell(m.name, m);
    this.tell(kind, m);
  }
  state({ title, cursor, link, scroll, max, zoom, editing, caret, room, complete }) {
    if (zoom !== undefined) this.zoom = zoom;
    if (room !== undefined) this.room = room;
    if (title !== undefined) this.tell('title', this.title = title);
    if (cursor !== undefined) this.tell('cursor', this.cursor = cursor ? CURSORS[cursor] : 'default');
    if (link !== undefined) this.tell('hover', this.link = link);
    if (editing !== undefined) this.tell('editing', this.editing = editing);
    if (caret !== undefined) this.tell('caret', this.caret = caret);
    if (scroll !== undefined || max !== undefined) this.tell('scroll', { y: this.y = scroll ?? this.y, max: this.max = max ?? this.max });
    if (complete) this.tell('complete');
  }

  // ---- What is asked of it ----
  say(message) { this.worker?.postMessage(message); }
  resize(width, height, scale = this.scale) {
    if (width === this.width && height === this.height && scale === this.scale) return;
    Object.assign(this, { width, height, scale });
    this.say({ kind: 'size', size: { width, height, scale } });
  }
  /** `what`: 0 moved, 1 pressed, 2 let go; `button`: 0 left, 1 right, 2 middle; `mods`: 1 shift, 2 control, 4 alt, 8 command. */
  pointer(what, x, y, button = 0, mods = 0) { this.say({ kind: 'pointer', what, x, y, button, mods }); }
  leave() { this.say({ kind: 'leave' }); }
  /** Pixels, applied at once (a trackpad, a finger); `phase` and `momentum` are macOS's. */
  scroll(x, y, dx, dy, phase = 0, momentum = 0) { this.say({ kind: 'scroll', x, y, dx, dy, phase, momentum }); }
  /** A wheel's notches, animated. */
  notches(x, y, amount, mods = 0) { this.say({ kind: 'notches', x, y, amount, mods }); }
  scrollTo(y) { this.say({ kind: 'scrollTo', y }); }
  go(fragment) { this.say({ kind: 'go', fragment }); }
  /** The visitor's keys come to this document, or go elsewhere. */
  keys(on) { this.say({ kind: 'keys', on }); }
  /** `key`: the engine's number of it (input.js), 0 for one that only types; `action`: 0 let go, 1 pressed, 2 held; `name` and `code` are the DOM's. */
  key(key, action, mods = 0, name = '', code = '') { this.say({ kind: 'key', key, action, mods, name, code }); }
  text(text) { this.say({ kind: 'text', text }); }
  /** A text of an input method: still being composed, or `done`. */
  compose(text, done = true) { this.say({ kind: 'compose', text, done }); }
  paste(text) { this.say({ kind: 'paste', text }); }
  magnify(zoom) { this.say({ kind: 'zoom', value: zoom }); }
  dark(value) { this.say({ kind: 'dark', value }); }
  send(data) { this.say({ kind: 'message', data }); }
  /** A list it sent is drawn: another can come. */
  drawn() { this.say({ kind: 'drawn' }); }
  pause() { this.say({ kind: 'pause', value: true }); }
  resume() { this.say({ kind: 'pause', value: false }); }
  /** Ends its worker, and with it all its memory; a program is told first, and has a moment to keep what it wants. */
  close() {
    const { worker } = this;
    if (!worker) return;
    this.say({ kind: 'close' });
    setTimeout(() => worker.terminate(), this.program ? 300 : 0);
    this.worker = null;
    this.tell('closed');
  }
}
