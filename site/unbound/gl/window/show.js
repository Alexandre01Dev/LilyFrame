// The browser's window in one canvas, laid out and drawn by LilyFrame's engine: its frame (fenetre/index.html), over it the page of the tab in
// front, over both what floats (fenetre/dessus.html). Each is a document in a worker of its own. The core decides; what it says is done here.
import { call } from '../../noyau/main.js';
import { servie, montree } from '../../sites.js';
import { Engine } from '../engine.js';
import { Surface } from '../surface.js';
import { Host } from './host.js';

const at = place => new URL(place, import.meta.url).href;
const codes = new Map();
/** What the browser adds to a page (its find, its reader): the text of a function, the browser's own file. */
const code = name => codes.get(name) || codes.set(name, fetch(at(`../../page/${name}.js`)).then(answer => answer.text())).get(name);

class Browser extends Host {
  constructor(canvas) {
    super(call, (window, channel, text) => this.gives(window, channel, text));
    Object.assign(this, { engine: new Engine(), surface: new Surface(canvas), room: { top: 84, left: 0, right: 0, bottom: 0 }, card: { round: 0, mat: 0 }, mistakes: [] });
    this.windows = { main: this.window('main', 'index', 0), float: this.window('float', 'dessus', 2) };
    this.windows.float.layer.shown = false;
    this.surface.input.give(this.windows.main.page);
    canvas.addEventListener('pointerdown', ({ clientX, clientY }) => this.pressed(this.surface.at(clientX, clientY)), true);
  }
  now() { return Date.now(); }
  /** It opens on a page, as a browser does with its last tabs: the page has the keys, not the address. (Else a first quick press on `…` would
   *  only show its menu for the time the address takes to notice that it lost them.) */
  begin(...given) {
    this.begins = true;
    super.begin(...given);
    this.begins = false;
    this.surface.input.give(this.front?.page || this.windows.main.page);
  }

  // ---- Its documents ----
  /** `rank`: 0 the frame, 1 the pages, 2 what floats. */
  document(options, look, rank) {
    const page = this.engine.open({ dark: true, scale: devicePixelRatio, ...options }), layer = Object.assign(this.surface.add(page, look), { rank });
    this.surface.layers.sort((a, b) => a.rank - b.rank);
    page.on('failed', ({ reason }) => this.mistakes.push([options.address, reason]));
    return { page, layer };
  }
  window(name, file, rank) {
    const one = this.document({ address: at(`../../fenetre/${file}.html`), program: at('../window.js'), clear: rank > 0, ...this.size }, { paper: null }, rank);
    one.page.on('message', ({ data }) => this.heard(name, data.channel, data.text));
    return one;
  }
  gives(name, channel, text) {
    const { page } = this.windows[name] || {};
    if (channel === 'focus' && this.begins) return;
    page?.send({ channel, text });
    if (channel === 'focus') this.surface.input.give(page);
  }
  get size() { const { clientWidth: width, clientHeight: height } = this.surface.canvas; return { width, height }; }
  resize(width, height, scale) {
    this.windows.main.page.resize(width, height, scale);
    this.tell('size', { x: 0, y: 0, width, height });
  }

  // ---- What the core says ----
  tell(e, data) {
    super.tell(e, data);
    this.settle();
  }
  do(c, what) {
    if (c === 'room' || c === 'card') this[c] = what;
    else if (c === 'wake') setTimeout(() => this.tell('wake'), what.in);
    else if (c === 'find' || c === 'reader') this.part(c, what);
    else if (c === 'keys' && what.to === 'page') this.surface.input.give(this.front?.page || this.windows.main.page);
    else super.do(c, what);
  }
  get front() { return this.tabs.find(tab => tab.id === this.active); }
  /** Everything where it is now. */
  settle() {
    const { room, card: { round, mat }, size, place, front, windows: { float } = {} } = this;
    if (!float) return;
    if (front) this.comes(front);
    const box = { x: room.left + mat, y: room.top + mat, width: size.width - room.left - room.right - 2 * mat, height: size.height - room.top - room.bottom - 2 * mat };
    for (const { id, page, layer } of this.tabs) {
      if (!page) continue;
      Object.assign(layer, { x: box.x, y: box.y, radius: round, shown: id === this.active });
      if (layer.shown) page.resume(), page.resize(box.width, box.height); else page.pause();
    }
    if (place) {
      Object.assign(float.layer, { x: place.x, y: place.y, shown: place.shown });
      if (place.shown) float.page.resume(), float.page.resize(place.width, place.height);
    }
    this.surface.ask();
  }

  // ---- Its tabs ----
  load(tab, url, title) {
    tab.page?.close();
    tab.page = null;
    super.load(tab, servie(url)?.adresse || url, title);
  }
  close(tab) {
    super.close(tab);
    tab.page?.close();
  }
  /** Its page is asked for when it first comes in front. */
  comes(tab, places) {
    const found = servie(tab.url);
    if (tab.page || !found) return;
    const [address, ...others] = places || [found.vrai, ...found.sinon], [base, fragment = ''] = address.split('#'), { width, height } = this.size;
    Object.assign(tab, this.document({ address: base, fragment, program: at('../page.js'), given: { languages: [...navigator.languages] }, width, height: height - this.room.top }, {}, 1));
    const { page } = tab;
    page.on('ready', ({ status }) => {
      if (status < 400 || !others.length) return;
      page.close();
      tab.page = null;
      this.comes(tab, others);
      this.settle();
    });
    page.on('title', title => { tab.title = title; this.facts(tab); });
    page.on('link', ({ href, blank }) => (blank ? this.open({ url: montree(href) || href }) : this.load(tab, montree(href) || href)));
    page.on('message', ({ data: { what, said, href } }) => {
      if (what === 'part' && 'count' in said) this.tell('found', { id: tab.id, at: said.at, count: said.count });
      if (what === 'address') { tab.url = montree(href) || href; this.facts(tab); }
    });
  }
  async part(name, { id, ...given }) {
    const { page, url } = this.tabs.find(tab => tab.id === id) || {};
    page?.send({ what: 'part', name, code: await code(name), address: url, given });
  }
  /** A press in the page closes what floats. */
  pressed(found) {
    if (found && found.page === this.front?.page && this.place?.shown) this.tell('touched', { id: this.active });
  }
}

/** (The visitor's own browser runs the scripts.) */
const script = /Firefox\//.test(navigator.userAgent) ? 'SpiderMonkey' : /Chrom(e|ium)\//.test(navigator.userAgent) ? 'V8' : 'JavaScriptCore';
const browser = (globalThis.browser = new Browser(document.querySelector('canvas')));
browser.surface.onsize = (...size) => browser.resize(...size);
browser.begin(browser.size, script);
