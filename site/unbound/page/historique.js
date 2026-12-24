// Tiré tel quel de live/navigation.cjs par batis.sh : ne pas changer ici.
const MAX_ENTRIES = 200;
export class History {
  constructor() {
    this.entries = [];
    this.index = -1;
    this.live = 0;
    this.liveAt = -1;
    this._doc = 0;
  }
  get current() {
    return this.entries[this.index] || null;
  }
  get canGoBack() {
    return this.index > 0;
  }
  get canGoForward() {
    return this.index >= 0 && this.index < this.entries.length - 1;
  }
  _push(entry) {
    this.entries.splice(this.index + 1);
    this.entries.push(entry);
    const extra = Math.max(0, this.entries.length - MAX_ENTRIES);
    this.entries.splice(0, extra);
    this.liveAt -= extra;
    this.index = this.entries.length - 1;
  }
  /**
   * Another document: a new entry, or (`replace`, a redirect or a reload) in place of the current one, or (`at`, back or
   * forward) in place of that one. `failed`: it could not be shown, the page before it still runs.
   */
  commit(url, { replace = false, at = null, failed = false } = {}) {
    const doc = ++this._doc;
    const entry = { url, doc, title: '' };
    if (at !== null && this.entries[at]) {
      this.index = at;
      this.entries[at] = { ...entry, scroll: this.entries[at].scroll };
    } else if (replace && this.current) this.entries[this.index] = { ...entry, title: this.current.url === url ? this.current.title : '' };
    else this._push(entry);
    if (!failed) {
      this.live = doc;
      this.liveAt = this.index;
    }
    return doc;
  }
  /** The live page moved in its own history: `kind` push, replace, or traverse by `delta` entries. */
  within(url, kind, delta = 0) {
    const now = this.current;
    if (!now || now.doc !== this.live) return false;
    if (kind === 'push') this._push({ url, doc: now.doc, title: now.title });
    else {
      const at = this.index + (kind === 'traverse' ? delta : 0);
      if (this.entries[at] && this.entries[at].doc === now.doc) this.index = at;
      this.entries[this.index] = { ...this.current, url };
    }
    this.liveAt = this.index;
    return true;
  }
  setTitle(title) {
    const entry = this.entries[this.liveAt];
    if (entry && entry.doc === this.live) entry.title = title;
  }
  /** What going `delta` entries takes: null, { within, at } (the live page's own history.go), or { load: url, at }. */
  go(delta) {
    const at = this.index + delta;
    const to = this.entries[at];
    if (!to || delta === 0) return null;
    if (to.doc === this.live && this.entries[this.liveAt] && this.entries[this.liveAt].doc === this.live) return { within: at - this.liveAt, at };
    return { load: to.url, at };
  }
}
