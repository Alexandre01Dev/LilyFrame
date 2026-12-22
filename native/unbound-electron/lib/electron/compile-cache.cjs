'use strict';
/**
 * A session's compiled pages (`session.setCompileCache`; no such thing in Electron): what the compilation of a page from
 * the web left (the rules each of its elements matched, no text of the page) taken up by its next load, so that only
 * what changed in its HTML and its style sheets is worked out again. Off until it is set.
 *
 *   session.setCompileCache({ folder, maxBytes })   on, in `folder`, 200 MB at most
 *   session.setCompileCache({ folder, pictures: true })   the page's first picture kept too, shown at once by its next
 *                                                   load when its HTML, its sheets, its fonts, the view's size and the
 *                                                   theme are the same, until the page itself is there
 *   session.setCompileCache(null)                   off: nothing read, nothing written
 *   await session.clearCompileCache()               what is kept removed, whether it is on or not
 *
 * The page's text, its sheets, its scripts are asked of the network on every load, whatever is kept.
 * `webContents.reload()` takes up what is kept, `webContents.reloadIgnoringCache()` nothing: the page is compiled whole
 * and what was kept of it is replaced. Each load says what it took up in the event `compiled` of its webContents:
 * `{ from: 'cache' | 'partial' | 'all', reused, total, ms }`, elements of the page and milliseconds of compilation.
 *
 * Nothing is kept of a session in memory, of a page its server sends `Cache-Control: no-store`, nor of the answer to a
 * form that was posted.
 */
const path = require('node:path');
const fs = require('node:fs');
const crypto = require('node:crypto');

const MAX_BYTES = 200 * 1024 * 1024;
/** Its own folder in the one it is given: FrogLight sets aside and removes one that others may write (private_dir.rs),
 *  which the caller's own must never be. */
const PAGES = 'pages';
/** FrogLight's files (froglight/src/kept_pages.rs), and those it had not finished. */
const FILE = /^[0-9a-f]{8,64}\.lfk(\..*\.tmp)?$/;

class CompileCache {
  /** `defaultFolder()`: where the session keeps them when it is not told, null for one that keeps nothing. */
  constructor(defaultFolder) {
    this._default = defaultFolder;
    this._folder = null;
    this._on = null;
  }
  set(options) {
    this._on = null;
    if (!options) return;
    const usual = this._default();
    if (!usual) return;
    const folder = options.folder === undefined ? usual : options.folder;
    if (typeof folder !== 'string' || !path.isAbsolute(folder)) throw new TypeError('setCompileCache: folder is the full path of a folder');
    const max = options.maxBytes === undefined ? MAX_BYTES : options.maxBytes;
    if (!Number.isFinite(max) || max < 0) throw new TypeError('setCompileCache: maxBytes is a number of bytes');
    this._folder = path.join(folder, PAGES);
    this._on = { folder: this._folder, max: Math.floor(max), ...(options.pictures === true ? { pictures: true } : {}) };
  }
  /** The arguments of the FrogLight that opens `url`; none when nothing is kept of it. `again`: nothing taken up. */
  args(url, again) {
    if (!this._on || !/^https?:/i.test(url)) return [];
    const name = crypto.createHash('sha256').update(url.replace(/#.*$/s, '')).digest('hex').slice(0, 40);
    return ['--keep-compiled', JSON.stringify({ ...this._on, name, again: !!again })];
  }
  async clear() {
    const usual = this._default();
    const folder = this._folder || (usual && path.join(usual, PAGES));
    if (!folder) return;
    const names = await fs.promises.readdir(folder).catch(() => []);
    await Promise.all(names.filter((n) => FILE.test(n)).map((n) => fs.promises.rm(path.join(folder, n), { force: true })));
  }
}

/** Whether a page may be kept: what its server says of storing it. */
function mayKeep(headers) {
  const of = Object.entries(headers || {}).filter(([k]) => k.toLowerCase() === 'cache-control');
  return !of.some(([, v]) => /(^|[\s,])no-store([\s,]|$)/i.test(String(v)));
}

module.exports = { CompileCache, mayKeep };
