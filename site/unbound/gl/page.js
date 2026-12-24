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
      if (element.type === 'module') await import(src || 'data:text/javascript,' + encodeURIComponent(absolute(text, this.doc.baseURI)));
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
}

/** The addresses a module written in the page imports, from the page's. */
const absolute = (text, base) => text.replace(/(\bfrom\s*|\bimport\s*\(?\s*)(["'])(\.{0,2}\/[^"']+)\2/g, (_, before, quote, address) => before + quote + new URL(address, base).href + quote);
