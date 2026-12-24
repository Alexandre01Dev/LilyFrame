// The smallest browser around the real window: its core (noyau/main.js), and tabs. The comparison (.work/engine-web/compare-next/) runs it as it is,
// beside the engine's documents and beside Chrome's; show.js gives its tabs real pages.
export const SIZE = { width: 1180, height: 760 };
export const START = [['https://froglet.run/', 'Froglet'], ['https://froglet.run/book', 'The book'], ['https://lilyframe.dev/', 'LilyFrame']];
const NOW = 1766500000000, OWN = /^unbound:/;

export class Host {
  /** `call`: the core's. `give(window, channel, text)`: something for one of the windows (`main`, `float`, `front`). */
  constructor(call, give) { Object.assign(this, { call, give, clock: NOW, queue: [], busy: false, tabs: [], next: 1, active: 0, ui: {}, ready: new Set(), place: null, asked: [], said: [] }); }
  /** A time of its own, so that two runs say the same. */
  now() { return this.clock += 7; }

  /** `engine`: the name of the JavaScript engine that runs the pages, which the window shows. */
  begin(size = SIZE, engine = 'V8') {
    this.tell('window', { full: true, filled: 0, said: false });
    this.tell('size', { x: 0, y: 0, ...size });
    this.tell('start', { system: { locale: 'en', platform: 'darwin', hidden: false, home: '', downloads: '', engine, able: false, rounds: true, turns: true, dark: true, vault: false, zone: 60, languages: [{ tag: 'en-GB', name: 'English' }, { tag: 'fr-FR', name: 'French' }] }, files: this.files(), address: START.at(-1)[0] });
    for (const [url, title] of START.slice(0, -1)) this.open({ url, title, front: false });
    this.tell('command', { type: 'move-tab', id: this.active, to: START.length });
  }
  files() {
    const bookmarks = START.map(([url, title], n) => ({ id: 10 + n, in: 1, title, url, at: NOW }));
    const history = [['https://froglet.run/std/list', 'Lists'], ['https://froglet.run/book/lists', 'Lists, in the book'], ['https://lilyframe.dev/blocks', 'Blocks']].map(([url, title], n) => ({ url, title, at: NOW - 60000 * (n + 1), count: 3 - n }));
    return { settings: JSON.stringify({ theme: 'dark', interface: 'en', closeLast: 'newtab', sleepTabs: 0, bookmarksBar: 'never', reliefOwn: true }), bookmarks: JSON.stringify(bookmarks), plugins: '', sites: '', history: JSON.stringify(history), downloads: '', session: '', filters: '', lists: [] };
  }

  // ---- The core ----
  tell(e, data = {}) {
    this.queue.push({ ...data, e, w: 1, now: this.now() });
    if (this.busy) return;
    this.busy = true;
    while (this.queue.length) for (const { c, ...what } of JSON.parse(this.call('handle', JSON.stringify(this.queue.shift())))) this.do(c, what);
    this.busy = false;
    const field = this.wish;
    this.wish = '';
    if (field) this.give(field === 'address' || !this.ui.float?.over ? 'main' : 'float', 'focus', field);
  }
  do(c, what) {
    const tab = this.tabs.find(one => one.id === what.id);
    switch (c) {
      case 'ui': this.ui[what.channel] = what.data; for (const name of this.ready) this.show(name, what.channel); break;
      case 'float': this.place = what; break;
      case 'focus': this.wish = what.what; break;
      case 'open': this.open(what); break;
      case 'load': if (tab) this.load(tab, what.url); break;
      case 'close': if (tab) this.close(tab); break;
      case 'order': this.active = what.active; break;
      case 'go': if (what.text !== undefined) this.tell('command', { type: 'address', text: what.text }); break;
      default: this.asked.push([c, what]);
    }
  }
  show(name, channel) {
    const goes = { main: channel !== 'lean', float: !['lean', 'page', 'message'].includes(channel), front: ['look', 'lean'].includes(channel) }[name];
    if (goes) this.give(name, channel, JSON.stringify(this.ui[channel]));
  }

  // ---- The tabs ----
  open({ url = '', title = '', front = true, after = 0, into = 0, asks = '' }) {
    const tab = { id: this.next++, url: '', title: '' };
    this.tabs.push(tab);
    this.tell('opened', { id: tab.id, after, background: !front, into, url: '', asks });
    if (url) this.load(tab, url, title);
  }
  close(tab) { this.tabs.splice(this.tabs.indexOf(tab), 1); }
  load(tab, url, title) {
    Object.assign(tab, { url, title: title ?? (OWN.test(url) ? '' : new URL(url).hostname) });
    this.facts(tab);
    this.tell('committed', { id: tab.id, url, title: tab.title });
  }
  /** What the core knows of a tab. `unbound:…` is a page of the browser's own, which its window shows. */
  facts({ id, url, title }) {
    const message = OWN.test(url) ? JSON.parse(this.call('ask', 'message', JSON.stringify({ kind: 'own', url }))) : {};
    this.tell('tab', { id, url, title, icon: '', pending: '', loading: false, stoppable: false, back: false, forward: false, blank: false, insecure: false, doubtful: false, version: '', problem: '', flet: false, kind: '', tone: '', paper: '', message });
  }

  // ---- What the windows say ----
  heard(name, channel, text) {
    this.said.push([name, channel, text]);
    if (channel === 'do') this.tell('command', JSON.parse(text));
    if (channel === 'key') this.tell('shortcut', { code: text });
    if (channel === 'ready') { this.ready.add(name); for (const one of Object.keys(this.ui)) this.show(name, one); }
  }
}
