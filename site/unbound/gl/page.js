// The program of a page: its own scripts, run in a browser's order on the document of this worker. One that asks for what is not
// here is stopped alone, and named in the console.
import { Document } from './document.js';
import { Window } from './globals.js';
import { Gestures } from './gestures.js';
import { Event, PageTransitionEvent, StorageEvent, PopStateEvent, mistakes } from './events.js';

export async function start(instance, given = {}) {
  const world = new World(instance, given);
  await world.run();
  return world;
}

export class World {
  constructor(instance, given) {
    this.doc = new Document(instance, instance.address);
    this.view = new Window(this.doc, instance, given || {});
    this.view.$install();
    this.view.$script = element => this.script(element);
    this.gestures = new Gestures(this.doc, this.view);
    this.instance = instance;
  }

  // ---- What the worker calls ----
  event(type, e) { return this.gestures.hear(type, e); }
  frame(now) { return this.view.$frame(now); }
  flush() { return this.doc.$flush(); }
  /** From the caller: another page of the site kept something, the reader went back in this page's own addresses, the colours. */
  message(data) {
    if (data.what === 'storage') this.stored(data);
    if (data.what === 'address') this.back(data);
    if (data.what === 'dark') this.view.$media();
    if (data.what === 'part') this.part(data);
  }
  close() { this.view.dispatchEvent(new PageTransitionEvent('pagehide')); }

  stored({ key, value }) {
    const { localStorage } = this.view.$parts, oldValue = localStorage.getItem(key);
    if (value === null) localStorage.$kept.delete(key); else localStorage.$kept.set(key, value);
    this.view.dispatchEvent(new StorageEvent('storage', { key, oldValue, newValue: value, url: this.doc.URL }));
  }
  back({ href, state = null }) {
    this.view.$state = state;
    this.view.$moved(href, state, true);
    this.view.dispatchEvent(new PopStateEvent('popstate', { state }));
  }

  /** What the browser itself does in a page (its find, its reader): the body of a function, made at its first use, which answers by
   *  `tell`. `address`: the one shown for the page. */
  part({ name, code, address, given }) {
    this.parts ||= {};
    this.parts[name] ||= new Function('tell', 'location', code)(said => this.instance.post({ what: 'part', name, said }), new URL(address || this.doc.URL));
    this.parts[name](given);
  }

  // ---- Its scripts ----
  /** Those met on the way, then those that wait for the end; the document says where it is between them. */
  async run() {
    const all = this.doc.scripts.filter(one => /^$|javascript|^module$/i.test(one.type)), waits = one => one.type === 'module' || (one.src && (one.defer || one.async));
    for (const one of all.filter(one => !waits(one))) await this.script(one);
    this.says('interactive');
    for (const one of all.filter(waits)) await this.script(one);
    this.doc.dispatchEvent(new Event('DOMContentLoaded', { bubbles: true }));
    this.says('complete');
    this.view.dispatchEvent(new Event('load'));
    this.view.dispatchEvent(new PageTransitionEvent('pageshow'));
    const { hash } = this.view.location;
    if (hash) this.view.$reach(hash.slice(1));
  }
  says(state) {
    this.doc.readyState = state;
    this.doc.dispatchEvent(new Event('readystatechange'));
  }
  async script(element) {
    if (element.$ran || element.noModule) return;
    element.$ran = true;
    const { src, text } = element;
    try {
      if (element.type === 'module') await this.module(src || asModule(`${absolute(text, this.doc.baseURI)}\n//# sourceURL=${this.doc.URL}`));
      else {
        const code = src ? this.instance.read?.(src) ?? await (await fetch(src)).text() : text;
        this.doc.currentScript = element;
        (0, eval)(`${code}\n//# sourceURL=${src || this.doc.URL}`);
      }
      if (src) element.dispatchEvent(new Event('load'));
    } catch (error) {
      mistakes.report(error);
      if (src) element.dispatchEvent(new Event('error'));
    } finally { this.doc.currentScript = null; }
  }
  /** A module runs up to its first `await` before the next script; what comes after that is no longer waited for. (Imported beside another,
   *  which runs right then.) */
  async module(address) {
    const name = `$begun${this.modules = (this.modules || 0) + 1}`;
    let on = false;
    const begun = new Promise(done => { globalThis[name] = () => done(on = true); });
    const whole = import(asModule(`import ${JSON.stringify(address)}; import ${JSON.stringify(asModule(`${name}()`))};`));
    whole.catch(error => { if (on) mistakes.report(error); });
    await Promise.race([begun, whole]);
  }
}

const asModule = text => 'data:text/javascript,' + encodeURIComponent(text);
/** The addresses a module written in the page imports, from the page's. */
const absolute = (text, base) => text.replace(/(\bfrom\s*|\bimport\s*\(?\s*)(["'])(\.{0,2}\/[^"']+)\2/g, (_, before, quote, address) => before + quote + new URL(address, base).href + quote);
