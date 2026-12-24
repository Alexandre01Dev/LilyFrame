// One document in LilyFrame's engine: an instance of the module, its memory, its functions, each called at once. It runs in
// the document's worker, or in Node for the checks. What the engine asks of a system comes from `host`:
//   file(path) → the bytes of a file that was not mounted, or null; decode(bytes, width, height) → a promise of { width, height, data };
//   glyph(text, size) → { pixels, measures }.
import { archive } from './load.js';
import { pack, join } from './list.js';

const utf8 = new TextEncoder(), decoder = new TextDecoder(), clock = performance;

export class Instance {
  constructor(module, host, changed = () => {}) {
    this.changed = changed;                       // something came late: a frame is wanted
    this.api = new WebAssembly.Instance(module, { web: this.asked(host) }).exports;
  }

  // ---- Memory ----
  get memory() { return new Uint8Array(this.api.memory.buffer); }
  string(at, length) { return decoder.decode(this.memory.subarray(at, at + length)); }
  said() { return this.string(this.api.text_at(), this.api.text_length()); }
  /** Bytes or a text, copied into the module for one call. */
  give(what, call) {
    const bytes = typeof what === 'string' ? utf8.encode(what) : what, at = this.api.alloc(bytes.length);
    this.memory.set(bytes, at);
    const result = call(at, bytes.length);
    this.api.free(at, bytes.length);
    return result;
  }

  // ---- What the engine asks ----
  asked(host) {
    let held = null;                              // what `fetch` or `glyph` found, until `take`
    return {
      now: () => clock.now(),
      date: () => clock.timeOrigin + clock.now(),
      log: (at, length) => console.log('LilyFrame:', this.string(at, length)),
      fetch: (at, length) => (held = host.file(this.string(at, length))) ? held.length : -1,
      take: at => this.memory.set(held, at),
      decode: (id, at, length, width, height) => {
        host.decode(this.memory.slice(at, at + length), width, height).catch(() => null).then(picture => {
          if (picture) this.give(picture.data, from => this.api.decoded(id, picture.width, picture.height, from));
          else this.api.decoded(id, 0, 0, 0);
          this.changed();
        });
      },
      glyph: (at, length, size, out) => {
        const drawn = host.glyph(this.string(at, length), size);
        held = drawn.pixels;
        new Float32Array(this.api.memory.buffer, out, 5).set(drawn.measures);
        return 1;
      },
    };
  }

  // ---- The page ----
  mount(files) {
    if (!this.give(archive(files), (at, length) => this.api.mount(at, length))) throw Error('The page’s files could not be read.');
  }
  open(place, { width, height, scale, dark, clear }) {
    Object.assign(this, { width, height, scale, dark });
    if (this.give(place.replace(/^\/site\//, ''), (at, length) => this.api.open(at, length, width, height, scale, (dark ? 1 : 0) | (clear ? 2 : 0)))) {
      throw Error('The page could not be laid out: ' + this.said());
    }
  }
  /** Lays the page out and paints it, for its measures: a letter or a picture is drawn once, and waits here for `list`. */
  frame() {
    const table = this.api.frame(this.width, this.height, this.scale);
    if (!table) throw Error('The page could not be drawn: ' + this.said());
    const list = pack(this.api.memory.buffer, table);
    this.kept = this.kept ? join(this.kept, list) : list;
  }
  /** The same, to be shown: what to draw, in a buffer of its own (list.js). Each must be shown, in its order. */
  list() {
    this.frame();
    const { kept } = this;
    this.kept = null;
    return kept;
  }
  /** What is at a point, and what happened since the last time. */
  state(x, y) {
    this.api.state(x, y);
    return JSON.parse(this.said());
  }
  go(fragment) { this.give(fragment, (at, length) => this.api.jump(at, length)); }

  // ---- For the page's program ----
  document() {
    this.api.document();
    return JSON.parse(this.said());
  }
  apply(records) {
    if (this.give(JSON.stringify(records), (at, length) => this.api.records(at, length))) throw Error('The page could not be changed: ' + this.said());
  }
  /** An answer of the engine's (module/host/program.rs), or null. */
  question(text) {
    this.give(text, (at, length) => this.api.ask(at, length));
    const said = this.said();
    return said ? JSON.parse(said) : null;
  }
  /** A form sent, by the button that was pressed when there is one. */
  submit(form, button) { this.api.submit(button || form, button ? 1 : 0); }
}
