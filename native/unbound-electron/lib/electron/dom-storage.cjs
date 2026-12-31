'use strict';
// A page's localStorage and sessionStorage, kept by the main process as Chromium's browser process keeps them
// (content/browser/dom_storage): a window's page host starts again at each page it is loaded with, so what a page wrote
// is given to the next one of its origin from here (windows.cjs's `storage-get`, `storage-set`). localStorage is the
// session's: shared by its windows, each told of the others' changes (the page's `storage` events), and kept in the
// session's folder of the app's user data when it is persistent, a file for each origin; sessionStorage is its window's
// and goes with it.

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

/** What an origin may keep, in UTF-16 units (Chromium's kPerStorageAreaQuota: 10 MiB). */
const QUOTA = 5 * 1024 * 1024;

const sizeOf = (key, value) => key.length + value.length;

class DomStorage {
  /** `folder`: a function giving where a persistent session's is kept (asked on first use, as cookies.cjs's file is);
   *  none, or null from it: in memory only. */
  constructor(folder = () => null) {
    this._folderOf = folder;
    this._folder = undefined;
    this._areas = new Map(); // origin → { items: Map, size }
    this._unsaved = new Set();
    this._timer = null;
  }

  _file(origin) {
    if (this._folder === undefined) {
      try {
        this._folder = this._folderOf() || null;
      } catch {
        this._folder = null;
      }
      // (At exit, what was not written yet. Its profile's folder: one that was there and is no more was taken away.)
      if (this._folder) {
        this._home = fs.existsSync(path.dirname(this._folder)) && path.dirname(this._folder);
        process.once('exit', () => this.flush());
      }
    }
    return this._folder && path.join(this._folder, `${crypto.createHash('sha256').update(origin).digest('hex').slice(0, 32)}.json`);
  }

  _area(origin) {
    let area = this._areas.get(origin);
    if (area) return area;
    area = { items: new Map(), size: 0 };
    this._areas.set(origin, area);
    const file = this._file(origin);
    if (file) {
      try {
        const kept = JSON.parse(fs.readFileSync(file, 'utf8'));
        for (const [key, value] of kept.origin === origin && Array.isArray(kept.items) ? kept.items : []) {
          if (typeof key !== 'string' || typeof value !== 'string') continue;
          area.items.set(key, value);
          area.size += sizeOf(key, value);
        }
      } catch {}
    }
    return area;
  }

  /** What the origin keeps: [[key, value]], in the order it was set. */
  items(origin) {
    return [...this._area(origin).items];
  }

  /**
   * One change: `key` set to `value`, taken out (`value` null), or everything (`key` null). Returns null when it changes
   * nothing or is over the quota (the page refused it already), else `{ old }`, the value it replaced (null for none).
   */
  change(origin, key, value) {
    const area = this._area(origin);
    let old = null;
    if (key === null) {
      if (!area.items.size) return null;
      area.items.clear();
      area.size = 0;
    } else {
      old = area.items.has(key) ? area.items.get(key) : null;
      const size = area.size - (old === null ? 0 : sizeOf(key, old)) + (value === null ? 0 : sizeOf(key, value));
      if (value === old || (value !== null && size > QUOTA && size > area.size)) return null;
      if (value === null) area.items.delete(key);
      else area.items.set(key, value);
      area.size = size;
    }
    this._changed(origin);
    return { old };
  }

  /** Everything forgotten, of `origin` only when it is given. */
  clear(origin) {
    if (origin !== undefined) {
      if (this._area(origin).items.size) this.change(origin, null, null);
      return;
    }
    this._file('');
    for (const area of this._areas.values()) Object.assign(area, { items: new Map(), size: 0 });
    this._unsaved.clear();
    if (this._folder) fs.rmSync(this._folder, { recursive: true, force: true });
  }

  _changed(origin) {
    if (!this._folder) return;
    this._unsaved.add(origin);
    if (this._timer) return;
    this._timer = setTimeout(() => this.flush(), 1000);
    this._timer.unref();
  }

  /** What changed written, each origin's file whole or as it was (the page's own data: the user's alone to read). */
  flush() {
    clearTimeout(this._timer);
    this._timer = null;
    if (this._home && !fs.existsSync(this._home)) this._unsaved.clear();
    for (const origin of this._unsaved) {
      const file = this._file(origin);
      const items = this.items(origin);
      try {
        if (!items.length) {
          fs.rmSync(file, { force: true });
          continue;
        }
        fs.mkdirSync(this._folder, { recursive: true, mode: 0o700 });
        fs.writeFileSync(`${file}.new`, JSON.stringify({ origin, items }), { mode: 0o600 });
        fs.renameSync(`${file}.new`, file);
      } catch {}
    }
    this._unsaved.clear();
  }
}

module.exports = { DomStorage, QUOTA };
