// One document's worker: the engine's module, the page and its files, its clock, what comes in (pointer, keys, text) and what goes
// out (a list for each new picture, what happened). INTERFACE.md says what passes.
import { load, placeOf, addressOf } from './load.js';
import { Instance } from './instance.js';
import { Visitor } from './visitor.js';
import { glyph, decode } from './pictures.js';
import { borrowed, SIGNS } from './borrowed.js';
import { same } from './list.js';

// A program puts its page's window on this global object: these stay the worker's own.
const { performance, XMLHttpRequest, fetch: ask } = self;
const post = self.postMessage.bind(self), end = self.close.bind(self), after = self.setTimeout.bind(self), never = self.clearTimeout.bind(self);
const later = self.requestAnimationFrame?.bind(self) || (then => after(() => then(performance.now()), 16));

/** The engine knows a Mac's keys: elsewhere Control is its Command, or its Option for what goes by words (Backspace, Delete, the arrows). */
const MAC = /^(Mac|iP)/.test(self.navigator.platform);
const asMac = (key, mods) => MAC || !(mods & 2) ? mods : mods & ~2 | (key >= 259 && key <= 265 ? 4 : 8);

const FONTS = [['default.ttf', 'C:/Windows/Fonts/times.ttf'], ['Inter.ttf', '/Library/Fonts/Inter.ttf'], ['JetBrainsMono.ttf', '/Library/Fonts/JetBrainsMono.ttf']];
/** Lists the page may still have to draw: one more than the one it draws, so that a movement keeps the screen's own pace. */
const AHEAD = 2;

const bytesOf = async address => {
  const answer = await ask(address);
  if (!answer.ok) throw Error(`${address} did not come (${answer.status}).`);
  return new Uint8Array(await answer.arrayBuffer());
};

class Document {
  constructor({ size, dark, clear, owners }) {
    Object.assign(this, { size, dark, clear, owners, pointer: [-1, -1], sent: 0, shown: 0, told: {}, refused: new Set(), paused: false });
  }

  async open({ module, address, fragment, program, given }) {
    const readPublic = given?.publicPage ? (await import('./public.js')).reader(given.lang) : null;
    if (readPublic && program) throw Error('An external document cannot run scripts.');
    this.publicPage = !!readPublic;
    const [page, ...fonts] = await Promise.all([load(address, { scripts: !!program, readPublic }), ...FONTS.map(([name]) => bytesOf(new URL('fonts/' + name, import.meta.url)))]);
    this.page = page;
    const instance = this.instance = new Instance(module, { decode, glyph, file: path => this.file(path) }, () => this.wake());
    instance.mount(FONTS.map(([, path], i) => [path, fonts[i]]));
    instance.mount(borrowed(page.text + (program ? SIGNS : '')));
    instance.mount(page.files);
    page.files.clear();
    instance.open(page.place, { ...this.size, dark: this.dark, clear: this.clear });
    if (this.owners) instance.api.set(3, 1);
    if (program || fragment) this.send(instance.list());     // (laid out, before anything asks where things are)
    if (program) await this.begin(program, given, fragment);
    else if (fragment) instance.go(fragment);
    this.opened = true;
    this.show();
    post({ kind: 'ready', address: page.address, status: page.status, missing: page.missing });
    // The initial files are already mounted. Following updates only add
    // completed pictures, on this worker and in this same document.
    if (page.late) {
      if (page.late.pending.size) page.late.start(instance, page.files, run => after(() => attempt(() => {
        run();
        this.wanted = true;
        this.wake();
      }), 32));
      else page.late = null;
    }
    early.splice(0).forEach(m => this.take(m));
    this.wake();
  }

  /** The page's program (INTERFACE.md, 2). It goes to the fragment itself. */
  async begin(program, given, fragment) {
    const { instance, page } = this, say = (name, event) => post({ kind: 'event', name, ...event });
    Object.assign(instance, {
      address: page.address + (fragment ? '#' + fragment : ''),
      ask: () => { this.wanted = true; this.wake(); },
      post: data => say('message', { data }),
      copy: text => say('copy', { text }),
      navigate: (href, how) => say('link', { href, ...how }),
      read: address => page.scripts.get(placeOf(address, page.origin)) ?? null,
      bring: async address => { instance.mount([[placeOf(address, page.origin), await bytesOf(address)]]); return true; },
    });
    const { start } = await import(new URL(program, import.meta.url));
    this.world = await start(instance, given);
    this.visitor = new Visitor(instance, this.world);
  }

  /** A file the page did not come with (a picture its style sheets name, something its program adds): the worker waits for it. */
  file(path) {
    if (this.publicPage) return null; // Only the files read for this page, no other requests.
    if (this.refused.has(path) || !/\.(svg|png|jpe?g|gif|webp|avif|css|woff2?|ttf|otf)$/i.test(path)) return null;
    const request = new XMLHttpRequest();
    request.open('GET', addressOf(path, this.page.origin), false);
    request.responseType = 'arraybuffer';
    try { request.send(); } catch { /* refused: as if it were not there */ }
    if (request.status === 200) return new Uint8Array(request.response);
    this.refused.add(path);
    return null;
  }

  // ---- Its clock ----
  /** The next picture, when the page wants one: at once after a rest, else at the screen's pace. */
  wake() {
    if (!this.opened || this.paused || this.sent >= AHEAD || this.due) return;
    never(this.timer);
    const wait = this.wanted ? 0 : this.instance.api.wake();
    if (wait < 0) return;
    if (wait > 8) return void (this.timer = after(() => this.wake(), Math.min(wait, 2e9)));
    this.due = true;
    const work = () => {
      this.due = false;
      attempt(() => { this.show(); this.wake(); });
    };
    if (performance.now() - this.shown > 15) after(work, 0); else later(work);
  }
  show() {
    const now = this.shown = performance.now();
    if (this.resized) {
      this.resized = false;
      if (this.visitor) this.send(this.instance.list()), this.visitor.tell('resize', this.size);
    }
    this.wanted = !!this.world?.frame?.(now);
    this.visitor?.flush();
    this.send(this.instance.list());
    this.tell(true);
  }
  /** A list for the page to draw, unless it says what the last one said. */
  send(list) {
    if (same(this.last, list)) return;
    this.last = list;
    this.sent++;
    post({ kind: 'frame', list, ...this.size });
  }

  // ---- What it says ----
  /** `drawn`: a picture was just made. */
  tell(drawn = false) {
    const { events, copied, ...now } = this.instance.state(...this.pointer), news = {};
    for (const [name, value] of Object.entries(now)) if (`${this.told[name]}` !== `${value}`) news[name] = value;
    this.told = now;
    if (!this.complete && !this.page.late?.busy && !this.instance.api.waiting()) news.complete = this.complete = true;
    if (Object.keys(news).length) post({ kind: 'state', ...news });
    if (copied) post({ kind: 'event', name: 'copy', text: copied });
    const theirs = events.filter(e => ['link', 'submit', 'secret'].includes(e.kind));
    for (const { kind, ...event } of theirs) post({ kind: 'event', name: kind === 'submit' ? 'form' : kind, ...event });
    this.visitor?.hear(events.filter(e => !theirs.includes(e)), now, this.pointer, drawn);
  }

  // ---- What comes ----
  take(m) {
    const { visitor } = this, { api } = this.instance;
    switch (m.kind) {
      case 'drawn': this.sent--; return this.wake();
      case 'pause': this.paused = m.value; return this.wake();
      case 'size': this.size = m.size; Object.assign(this.instance, m.size); this.wanted = this.resized = true; return this.wake();
      case 'dark': this.instance.dark = m.value; api.set(2, m.value ? 1 : 0); this.world?.message?.({ what: 'dark' }); break;
      case 'keys': visitor?.tell('keys', { on: m.on }); break;
      case 'pointer': this.point(m); break;
      case 'leave': this.pointer = [-1, -1]; visitor ? visitor.leave() : api.leave(); break;
      case 'notches': if (!visitor?.wheel(m.x, m.y, 0, -100 * m.amount, m.mods)) api.pointer(3, m.x, m.y, 0, m.amount, m.mods); break;
      case 'scroll': if (!visitor?.wheel(m.x, m.y, m.dx, m.dy, 0)) api.scroll(m.x, m.y, m.dx, m.dy, m.phase, m.momentum); break;
      case 'key': if (!visitor?.key(m) && m.key) api.key(m.key, m.action, asMac(m.key, m.mods)); break;
      case 'text': if (!visitor?.text(m.text, 'insertText')) for (const c of m.text) api.text(c.codePointAt(0)); break;
      case 'compose':
        visitor?.compose(m.text, m.done);
        this.instance.give(m.text, (at, length) => api.compose(at, length, m.done ? 1 : 0));
        break;
      case 'paste':
        if (visitor?.text(m.text, 'insertFromPaste')) break;
        this.instance.give(m.text, (at, length) => api.clipboard(at, length));
        api.key(86, 1, 8);
        break;
      case 'zoom': api.set(0, m.value); break;
      case 'scrollTo': api.set(1, m.y); break;
      case 'go': this.instance.go(m.fragment); break;
      case 'message': this.world?.message?.(m.data); visitor?.flush(); break;
    }
    this.tell();
    this.wake();
  }
  point({ what, x, y, button, mods }) {
    this.pointer = [x, y];
    if (this.visitor) this.visitor[['move', 'down', 'up'][what]](x, y, ...(what ? [button] : []), mods);
    else this.instance.api.pointer(what, x, y, button, 0, mods);
  }
}

function attempt(work) {
  try { work(); } catch (error) { failed(error); }
}
function failed(error) {
  console.error(error);
  post({ kind: 'failed', reason: error instanceof WebAssembly.RuntimeError ? 'The engine stopped on this page.' : error.message });
  end();
}

let doc = null;
/** What was said before the page was there, or before the module was. */
const early = [];
self.addEventListener('message', ({ data }) => {
  if (data.kind === 'open') {
    doc = new Document(data);
    doc.open(data).catch(failed);
  } else if (data.kind === 'close') {
    doc?.world?.close?.();
    end();
  } else if (doc?.opened) attempt(() => doc.take(data));
  else early.push(data);
});
