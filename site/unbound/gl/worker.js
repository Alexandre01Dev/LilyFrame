// One document's worker: the engine's module, the page and its files, its clock, its pictures, what comes in (pointer, keys,
// text) and what goes out (a list for each new picture, what happened). INTERFACE.md says what passes.
import { load } from './load.js';
import { Instance } from './instance.js';
import { same } from './list.js';

const FONTS = [['default.ttf', 'C:/Windows/Fonts/times.ttf'], ['Inter.ttf', '/Library/Fonts/Inter.ttf'], ['JetBrainsMono.ttf', '/Library/Fonts/JetBrainsMono.ttf']];
const later = self.requestAnimationFrame ? f => requestAnimationFrame(f) : f => setTimeout(() => f(performance.now()), 16);
let doc = null;

// ---- What the engine asks of a browser ----
let pen;
/** A character no font here has outlines for (an emoji), as this browser draws it. */
function glyph(text, size) {
  pen ||= new OffscreenCanvas(8, 8).getContext('2d', { willReadFrequently: true });
  const font = `${size}px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", system-ui, sans-serif`;
  pen.font = font;
  const m = pen.measureText(text), left = Math.floor(-m.actualBoundingBoxLeft) - 1, top = Math.ceil(m.actualBoundingBoxAscent) + 1;
  const width = Math.min(1022, Math.ceil(m.actualBoundingBoxRight) + 1 - left), height = Math.min(1022, Math.ceil(m.actualBoundingBoxDescent) + 1 + top);
  if (!(width > 0 && height > 0)) return { pixels: new Uint8Array(0), measures: [0, 0, 0, 0, m.width] };
  if (pen.canvas.width < width) pen.canvas.width = width;
  if (pen.canvas.height < height) pen.canvas.height = height;
  pen.clearRect(0, 0, width, height);
  pen.font = font;
  pen.fillText(text, -left, top);
  return { pixels: pen.getImageData(0, 0, width, height).data, measures: [width, height, left, top, m.width] };
}

/** A picture's pixels, made no larger than it is shown. */
async function decode(bytes, width, height) {
  const size = width && height ? { resizeWidth: width, resizeHeight: height, resizeQuality: 'high' } : {};
  const bitmap = await createImageBitmap(new Blob([bytes]), size);
  const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  return context.getImageData(0, 0, context.canvas.width, context.canvas.height);
}

const bytesOf = async address => {
  const answer = await fetch(address);
  if (!answer.ok) throw Error(`${address} did not come (${answer.status}).`);
  return new Uint8Array(await answer.arrayBuffer());
};

class Document {
  constructor(asked) {
    Object.assign(this, { size: asked.size, dark: asked.dark, pointer: [-1, -1], paused: false, flying: false, told: {} });
  }

  async open({ module, address, fragment, program, given }) {
    const [page, ...fonts] = await Promise.all([load(address), ...FONTS.map(([name]) => bytesOf(new URL('fonts/' + name, import.meta.url)))]);
    this.page = page;
    this.instance = new Instance(module, { decode, glyph }, () => this.wake());
    this.instance.mount(FONTS.map(([, path], i) => [path, fonts[i]]));
    this.instance.mount(page.files);
    this.instance.open(page.place, { ...this.size, dark: this.dark });
    if (program) this.world = await (await import(new URL(program, import.meta.url))).start(this.instance, given);
    if (fragment) this.instance.go(fragment);
    this.opened = true;
    this.show();
    postMessage({ kind: 'ready', address: page.address, status: page.status, missing: page.missing });
    this.wake();
  }

  // ---- Its clock ----
  /** The next picture, when the page wants one; one at a time, the last one drawn. */
  wake() {
    if (!this.opened || this.paused || this.flying || this.due) return;
    clearTimeout(this.timer);
    const wait = this.wanted ? 0 : this.instance.wake();
    if (wait < 0) return;
    if (wait > 8) return void (this.timer = setTimeout(() => this.wake(), Math.min(wait, 2e9)));
    this.due = true;
    later(now => {
      this.due = false;
      attempt(() => { this.show(now); this.wake(); });
    });
  }
  show(now = performance.now()) {
    this.wanted = !!this.world?.frame?.(now);
    this.flush();
    const list = this.instance.frame();
    this.tell();
    if (same(this.last, list)) return;
    this.last = list;
    this.flying = true;
    postMessage({ kind: 'frame', list, ...this.size });
  }
  /** What a program changed, in one time. */
  flush() {
    const records = this.world?.flush?.();
    if (records?.length) this.instance.apply(records);
  }

  // ---- What it says ----
  tell() {
    const { events, copied, ...now } = this.instance.state(...this.pointer), news = {};
    for (const [name, value] of Object.entries(now)) if (this.told[name] !== value) news[name] = value;
    this.told = now;
    if (!this.complete && !this.instance.api.waiting()) news.complete = this.complete = true;
    if (Object.keys(news).length) postMessage({ kind: 'state', ...news });
    if (copied) postMessage({ kind: 'event', name: 'copy', text: copied });
    for (const { kind, ...event } of events) postMessage({ kind: 'event', name: kind === 'submit' ? 'form' : kind, ...event });
  }

  // ---- What comes ----
  take(m) {
    const { api } = this.instance;
    switch (m.kind) {
      case 'drawn': this.flying = false; return this.wake();
      case 'pause': this.paused = m.value; return this.wake();
      case 'size': this.size = m.size; Object.assign(this.instance, m.size); this.wanted = true; break;
      case 'dark': api.set(2, m.value ? 1 : 0); break;
      case 'pointer':
        this.pointer = [m.x, m.y];
        api.pointer(m.what, m.x, m.y, m.button, 0, m.mods);
        break;
      case 'notches': api.pointer(3, m.x, m.y, 0, m.amount, m.mods); break;
      case 'scroll': api.scroll(m.x, m.y, m.dx, m.dy, m.phase, m.momentum); break;
      case 'leave': this.pointer = [-1, -1]; api.leave(); break;
      case 'key': api.key(m.key, m.action, m.mods); break;
      case 'text': for (const c of m.text) api.text(c.codePointAt(0)); break;
      case 'paste':
        this.instance.give(m.text, (at, length) => api.clipboard(at, length));
        api.key(86, 1, 8);
        break;
      case 'zoom': api.set(0, m.value); break;
      case 'scrollTo': api.set(1, m.y); break;
      case 'go': this.instance.go(m.fragment); break;
      case 'message': this.world?.message?.(m.data); break;
    }
    this.tell();
    this.wake();
  }
}

function attempt(work) {
  try { return work(); } catch (error) { failed(error); }
}
function failed(error) {
  console.error(error);
  postMessage({ kind: 'failed', reason: error instanceof WebAssembly.RuntimeError ? 'The engine stopped on this page.' : error.message });
  close();
}

onmessage = ({ data }) => {
  if (data.kind === 'open') {
    doc = new Document(data);
    doc.open(data).catch(failed);
  } else if (doc?.opened) attempt(() => doc.take(data));
};
