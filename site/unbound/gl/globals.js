// What a script finds around its document: the window, its address, its clock, its storage. In the worker each of these takes the
// place of the global of the same name, so that a page's script runs as it is.
import * as events from './events.js';
import * as nodes from './dom.js';
import * as elements from './elements.js';
import * as observers from './observers.js';
import { NodeFilter, Range, Selection, TreeWalker } from './ranges.js';
import { Rect, viewport } from './boxes.js';
import { Animation, ends } from './animations.js';
import { show, waits } from './canvas.js';
import { Document } from './document.js';
import { Style, Names, computed } from './style.js';

const { Target, Event, mistakes } = events;
const own = { setTimeout: globalThis.setTimeout.bind(globalThis), setInterval: globalThis.setInterval.bind(globalThis), fetch: globalThis.fetch.bind(globalThis), navigator: globalThis.navigator, listen: globalThis.addEventListener?.bind(globalThis) };
/** What speaks with the outside, by an address: a page writes it from its own place, not from this file's. */
const REACH = Object.fromEntries(['Worker', 'EventSource', 'WebSocket'].map(name => [name, globalThis[name]]).filter(([, Class]) => Class)), Request = globalThis.XMLHttpRequest, Sent = globalThis.FormData;
const define = (onto, name, value) => Object.defineProperty(onto, name, { value, writable: true, configurable: true, enumerable: true });

/** `given`: what the caller said of it: `storage` (what the site keeps), `clipboard`. */
export class Window extends Target {
  constructor(doc, engine, given) {
    super();
    Object.assign(this, { $doc: doc, $engine: engine, $given: given, $frames: new Map(), $asked: 0, $queries: new Set(), $state: null });
    doc.$window = this;
    this.$parts = { document: doc, location: new Location(this), history: new History(this), navigator: navigatorOf(this), localStorage: new Storage(this, given.storage), sessionStorage: new Storage(), CSS: cssOf(doc) };
    this.$parts.screen = { width: engine.width, height: engine.height, availWidth: engine.width, availHeight: engine.height, colorDepth: 24, pixelDepth: 24, orientation: { type: 'landscape-primary', angle: 0 } };
    mistakes.report = error => this.$mistake(error);
    own.listen?.('unhandledrejection', event => { event.preventDefault(); this.$mistake(event.reason); });
  }
  get location() { return this.$parts.location; }

  /** Every name of it becomes a global. */
  $install(onto = globalThis) {
    this.$as = onto;
    for (const [name, value] of Object.entries({ ...this.$parts, window: onto, self: onto, top: onto, parent: onto, frames: onto, opener: null, closed: false, name: '', length: 0, isSecureContext: true })) define(onto, name, value);
    for (const [name, Class] of [...Object.entries(events), ...Object.entries(nodes), ...Object.entries(elements), ...Object.entries(observers)]) if (/^[A-Z]/.test(name) && typeof Class === 'function') define(onto, name, Class);
    Object.entries({ EventTarget: Target, Document, HTMLDocument: Document, Range, Selection, TreeWalker, NodeFilter, Animation, DOMRect: Rect, DOMRectReadOnly: Rect, CSSStyleDeclaration: Style, DOMTokenList: Names, HTMLCollection: nodes.NodeList, Window, Storage, Location, History }).forEach(([name, Class]) => define(onto, name, Class));
    const doc = this.$doc, from = address => new URL(address, doc.baseURI);
    for (const [name, Class] of Object.entries(REACH)) define(onto, name, class extends Class { constructor(address, ...how) { super(from(address), ...how); } });
    if (Request) define(onto, 'XMLHttpRequest', class extends Request { open(method, address, ...how) { super.open(method, from(address), ...how); } });
    define(onto, 'FormData', class extends Sent { constructor(form, button) { super(); form?.$entries(button).forEach(one => this.append(...one)); } });
    define(onto, 'Image', function (width, height) { return Object.assign(doc.createElement('img'), width ? { width } : {}, height ? { height } : {}); });
    define(onto, 'Option', function (text = '', value) { return Object.assign(doc.createElement('option'), { text }, value === undefined ? {} : { value }); });
    for (const of of [Target.prototype, Window.prototype]) {
      for (const [name, { get, set, value }] of Object.entries(Object.getOwnPropertyDescriptors(of))) {
        if (name[0] === '$' || name === 'constructor' || name === 'location') continue;
        if (get) Object.defineProperty(onto, name, { get: get.bind(this), set: set ? set.bind(this) : next => define(onto, name, next), configurable: true, enumerable: true });
        else define(onto, name, value.bind(this));
      }
    }
  }

  // ---- Sizes and scrolling ----
  get innerWidth() { return this.$engine.width; }
  get innerHeight() { return this.$engine.height; }
  get outerWidth() { return this.$engine.width; }
  get outerHeight() { return this.$engine.height; }
  get devicePixelRatio() { return this.$engine.scale; }
  get scrollX() { return viewport(this.$doc).scrollLeft; }
  get scrollY() { return viewport(this.$doc).scrollTop; }
  get pageXOffset() { return this.scrollX; }
  get pageYOffset() { return this.scrollY; }
  scrollTo(...to) { this.$doc.documentElement.scrollTo(...to); }
  scroll(...to) { this.scrollTo(...to); }
  scrollBy(...by) { this.$doc.documentElement.scrollBy(...by); }
  $resized() {
    Object.assign(this.$parts.screen, { width: this.innerWidth, height: this.innerHeight, availWidth: this.innerWidth, availHeight: this.innerHeight });
    this.dispatchEvent(new events.UIEvent('resize', { view: this.$as }));
    this.$media();
  }
  /** The colours or the size changed: those who asked are told. */
  $media() { for (const query of this.$queries) query.$look(); }

  // ---- Styles ----
  matchMedia(text) { return new MediaQueryList(this, String(text)); }
  getComputedStyle(element, pseudo) {
    const ask = name => this.$doc.$ask(`style ${element.$n} ${name}${pseudo ? ' ' + pseudo : ''}`) ?? '', getPropertyValue = name => computed(name, ask);
    return new Proxy({ getPropertyValue }, { get: (style, name) => (name in style || typeof name === 'symbol' ? style[name] : getPropertyValue(name)) });
  }
  getSelection() { return this.$doc.getSelection(); }

  // ---- The clock ----
  setTimeout(work, wait, ...given) { return own.setTimeout(() => this.$run(work, given), wait); }
  setInterval(work, wait, ...given) { return own.setInterval(() => this.$run(work, given), wait); }
  requestAnimationFrame(work) {
    this.$frames.set(++this.$asked, work);
    this.$engine.ask?.();
    return this.$asked;
  }
  cancelAnimationFrame(number) { this.$frames.delete(number); }
  requestIdleCallback(work) { return this.setTimeout(() => work({ didTimeout: false, timeRemaining: () => 10 }), 1); }
  cancelIdleCallback(number) { clearTimeout(number); }
  $run(work, given = []) { try { return typeof work === 'function' ? work(...given) : (0, eval)(String(work)); } catch (error) { this.$mistake(error); } }
  /** Before a picture: the animations that ended, those who asked for it, what the observers have to say, then what was drawn. True when another
   *  is wanted. */
  $frame(now) {
    ends();
    const works = [...this.$frames.values()];
    this.$frames.clear();
    for (const work of works) this.$run(work, [now]);
    observers.look(this.$doc);
    show(this.$doc);
    return this.$frames.size > 0;
  }

  // ---- Outside ----
  fetch(what, how) { return own.fetch(typeof what === 'string' || what instanceof URL ? new URL(what, this.$doc.baseURI) : what, how); }
  open(address) { this.$go(address || 'about:blank', { blank: true }); return null; }
  postMessage(data) { own.setTimeout(() => this.dispatchEvent(new events.MessageEvent('message', { data, origin: this.location.origin, source: this.$as }))); }
  alert(text) { this.$engine.post({ what: 'alert', text: String(text) }); }
  focus() {}
  blur() {}
  close() {}
  stop() {}
  print() {}
  get onerror() { return this.$handler('error'); }
  set onerror(listener) { this.$setHandler('error', listener); }

  $post(what, data) { this.$engine.post({ what, ...data }); }
  $copy(text) { this.$engine.copy ? this.$engine.copy(text) : this.$post('copy', { text }); }
  $typed(field, data, inputType) { field.dispatchEvent(Object.assign(new events.InputEvent('input', { bubbles: true, composed: true, data, inputType }), { isTrusted: true })); }
  /** A script's mistake: named with its page, and the page goes on. */
  $mistake(error) {
    console.error(`${this.$doc.URL}: a script stopped.`, error);
    if (!this.$inside) try {
      this.$inside = true;
      this.dispatchEvent(new events.ErrorEvent('error', { message: String(error?.message ?? error), error }));
    } finally { this.$inside = false; }
  }
  /** A link, a form, `location.href = …`: in the page itself, or elsewhere, which is the caller's affair. */
  $go(address, { blank = false, replace = false } = {}) {
    let to;
    try { to = new URL(address, this.$doc.baseURI); } catch { return; }
    if (to.protocol === 'javascript:') return;
    const page = url => url.href.replace(/#.*$/, '');
    if (blank || !to.href.includes('#') || page(to) !== page(new URL(this.$doc.URL))) return this.$engine.navigate(to.href, { blank, replace });
    this.$moved(to.href, null, replace);
    this.$reach(to.hash.slice(1));
  }
  /** The element of a fragment comes in sight, without one the top of the page; the keys go to it, or to none when it does not take them. */
  $reach(fragment) {
    const doc = this.$doc, target = doc.getElementById(decodeURIComponent(fragment));
    if (fragment && !target) return;
    if (target) target.scrollIntoView(); else this.scrollTo(0, 0);
    doc.$focus(target, { still: true });
    if (doc.$focused !== target) doc.$focus(null);
    doc.$from = target;
  }
  /** The address changed and the page stayed. */
  $moved(href, state, replace) {
    const oldURL = this.$doc.URL;
    this.$doc.$address = href;
    this.$state = state;
    this.$post('address', { href, state, replace });
    if (oldURL !== href) own.setTimeout(() => this.dispatchEvent(new events.HashChangeEvent('hashchange', { oldURL, newURL: href })));
  }
  $submit(form, button) { this.$engine.submit?.(form.$n, button?.$n ?? 0); }

  /** A picture the page did not have when it came: its file is fetched, then the engine reads it; one that is not in the page is for a canvas
   *  (or an SVG, which the engine alone reads, once it is put in the page). */
  async $picture(image) {
    const address = image.src;
    if (!address) return;
    image.$loaded = false;
    const fetched = async () => address.startsWith('data:') || this.$engine.bring(address);
    const came = await (image.isConnected ? fetched() : image.$read().catch(fetched)).then(() => true, () => false);
    if (image.src !== address) return;
    image.$loaded = true;
    if (came && image.isConnected) this.$doc.$tell({ o: 'img', i: image.$n });
    if (image.$said !== address) image.dispatchEvent(new Event(came ? 'load' : 'error'));
    image.$said = address;
  }
  /** A style sheet the page did not have: once its file is there, the engine applies it. */
  async $sheet(link) {
    const came = await this.$engine.bring?.(link.href).catch(() => false);
    link.dispatchEvent(new Event(came ? 'load' : 'error'));
  }
  /** An element came into the document: a picture or a sheet is fetched, a canvas shown, a script runs. */
  $arrived(element) {
    if (element.localName === 'img') this.$picture(element);
    if (element.localName === 'link' && element.relList.contains('stylesheet')) this.$sheet(element);
    if (element.$own) waits(element);
    if (element.localName === 'script' && !element.$ran) this.$script?.(element);
  }
}

class Location {
  constructor(view) { Object.defineProperty(this, '$view', { value: view }); }
  get href() { return this.$view.$doc.URL; }
  set href(address) { this.$view.$go(address); }
  assign(address) { this.$view.$go(address); }
  replace(address) { this.$view.$go(address, { replace: true }); }
  reload() { this.$view.$post('reload'); }
  toString() { return this.href; }
  get origin() { return new URL(this.href).origin; }
}
for (const part of ['hash', 'search', 'pathname', 'host', 'hostname', 'port', 'protocol']) {
  Object.defineProperty(Location.prototype, part, { get() { return new URL(this.href)[part]; }, set(value) { const url = new URL(this.href); url[part] = value; this.$view.$go(part === 'hash' && !url.hash ? url.href + '#' : url.href); } });
}

class History {
  constructor(view) { Object.defineProperty(this, '$view', { value: view }); }
  scrollRestoration = 'auto';
  get length() { return 1; }
  get state() { return this.$view.$state; }
  pushState(state, title, address) { this.$write(state, address, false); }
  replaceState(state, title, address) { this.$write(state, address, true); }
  $write(state, address, replace) {
    const view = this.$view, to = new URL(address ?? '', address === undefined || address === null ? view.$doc.URL : view.$doc.baseURI);
    if (to.origin !== view.location.origin) throw new DOMException('This address is another site’s.', 'SecurityError');
    view.$doc.$address = to.href;
    view.$state = structuredClone(state);
    view.$post('address', { href: to.href, state, replace });
  }
  go(by) { this.$view.$post('history', { by }); }
  back() { this.go(-1); }
  forward() { this.go(1); }
}

/** What a site keeps. `localStorage` is the caller's: he gives it at the start and hears of each change. */
export class Storage {
  constructor(view, kept = {}) { Object.defineProperties(this, { $view: { value: view }, $kept: { value: new Map(Object.entries(kept)) } }); }
  get length() { return this.$kept.size; }
  key(at) { return [...this.$kept.keys()][at] ?? null; }
  getItem(key) { return this.$kept.get(String(key)) ?? null; }
  setItem(key, value) { this.$kept.set(String(key), String(value)); this.$view?.$post('storage', { key: String(key), value: String(value) }); }
  removeItem(key) { if (this.$kept.delete(String(key))) this.$view?.$post('storage', { key: String(key), value: null }); }
  clear() { for (const key of [...this.$kept.keys()]) this.removeItem(key); }
}

class MediaQueryList extends Target {
  constructor(view, media) { super(); Object.assign(this, { $view: view, media }); this.$last = this.matches; }
  get matches() { return !!this.$view.$doc.$ask(`media ${this.media}`); }
  addEventListener(...how) { super.addEventListener(...how); this.$view.$queries.add(this); }
  addListener(listener) { this.addEventListener('change', listener); }
  removeListener(listener) { this.removeEventListener('change', listener); }
  get onchange() { return this.$handler('change'); }
  set onchange(listener) { this.$setHandler('change', listener); }
  $look() {
    const { matches, media } = this;
    if (matches === this.$last) return;
    this.$last = matches;
    this.dispatchEvent(new events.MediaQueryListEvent('change', { matches, media }));
  }
}

/** (The worker's own `navigator` refuses to be a prototype: what pages read of it is copied.) */
function navigatorOf(view) {
  const { userAgent, language = 'en', languages = [language], platform = '', onLine = true, hardwareConcurrency = 4, connection, gpu } = own.navigator || {};
  return {
    userAgent, language, languages, platform, onLine, hardwareConcurrency, connection, gpu, maxTouchPoints: 0, cookieEnabled: false, vendor: '', webdriver: false,
    clipboard: { writeText: async text => view.$copy(String(text)), readText: async () => view.$given.clipboard ?? '' },
    ...(view.$given.languages ? { languages: view.$given.languages, language: view.$given.languages[0] } : {}),
  };
}

function cssOf(doc) {
  return {
    escape: name => String(name).replace(/[\0-\x1f\x7f]|^-?\d/g, c => (c === '\0' ? '\ufffd' : c.length > 1 ? `-\\${c.charCodeAt(1).toString(16)} ` : `\\${c.charCodeAt(0).toString(16)} `)).replace(/^-$/, '\\-').replace(/[^-\w\\\s\u0080-\uffff]/g, '\\$&'),
    supports(name, value) {
      const said = value === undefined ? name : `(${name}: ${value})`, known = (doc.$supported ||= new Map());
      if (known.size > 2000) known.clear();                    // (what moves is written with other numbers at each picture)
      if (!known.has(said)) known.set(said, !!doc.$engine.question(`supports ${said}`));
      return known.get(said);
    },
  };
}
