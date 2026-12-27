// The Mac preview can read a public page even when this site's JavaScript
// cannot read it directly. In either case only the engine receives bytes.
const local = ['http://127.0.0.1:8125', 'http://localhost:8125'].includes(location.origin);
const endpoint = 'http://127.0.0.1:8126/unbound/read';
export function reader(lang) {
  let total = 0, pending = 0, count = 0;
  const waiting = [];
  const deadline = AbortSignal.timeout(16000);
  const read = async (url, kind) => {
    if (++count > 56 || total > 18000000 || url.username || url.password || !/^https?:$/.test(url.protocol)) throw Error('Unavailable');
    if (pending >= 5) await new Promise(resolve => {
      if (kind === 'image') waiting.push(resolve);
      else waiting.unshift(resolve);
    });
    pending++;
    try {
      if (total > 18000000) throw Error('Resource limit');
      const options = { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.any([deadline, AbortSignal.timeout(kind === 'document' ? 13500 : 5500)]) };
      const response = local
        ? await fetch(endpoint, { ...options, method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ address: url.href, kind, lang }) })
        : await fetch(url, options);
      if (!response.ok) throw Error('Unavailable');
      const address = local ? response.headers.get('X-Unbound-URL') : response.url;
      if (!address || !/^https?:$/.test(new URL(address).protocol)) throw Error('Invalid response');
      const bytes = await response.arrayBuffer();
      total += bytes.byteLength;
      if (total > 24000000 || bytes.byteLength > 6500000) throw Error('Resource limit');
      return { ok: true, url: address, status: response.status, arrayBuffer: () => bytes };
    } finally { pending--; waiting.shift()?.(); }
  };
  return read;
}

// Give CDN assets and query variants distinct names inside this document's
// private archive. Links and form destinations still point to the real site.
export function assets(page) {
  const sources = new Map(), paths = new Map();
  function local(value, base, ext) {
    if (!value || /^(#|data:|blob:)/i.test(value)) return value;
    let url;
    try { url = new URL(value.replaceAll('&amp;', '&'), base); } catch { return value; }
    if (!/^https?:$/.test(url.protocol)) return value;
    const hash = url.hash;
    url.hash = '';
    if (!paths.has(url.href)) {
      const suffix = url.pathname.match(/\.(png|jpe?g|svg|gif|webp|avif|css|woff2?|ttf|otf)$/i)?.[1] || ext;
      const path = '/__unbound_asset_' + paths.size + '.' + suffix;
      paths.set(url.href, path);
      sources.set(path, url);
    }
    return paths.get(url.href) + hash;
  }
  const css = (text, base) => text.replace(/(url\(\s*["']?|@import\s+["'])([^"')\s]+)/gi, (_, lead, value) =>
    lead + local(value, base, lead.startsWith('@') ? 'css' : 'png'));
  const markup = text => text.replace(/<!--[\s\S]*?-->|<script\b[^>]*>[\s\S]*?<\/script\s*>|<style\b[^>]*>[\s\S]*?<\/style\s*>|<(link|img|image|video|input)\b(?:"[^"]*"|'[^']*'|[^>"'])*>/gi, (tag, name) => {
    if (!name) return /^<style/i.test(tag) ? css(tag, page) : tag;
    const sheet = name.toLowerCase() === 'link';
    if (sheet && !/\bstylesheet\b/i.test(tag)) return tag;
    const attr = sheet ? /(\shref\s*=\s*["']?)([^"'\s>]+)/i : /(\s(?:src|poster)\s*=\s*["']?)([^"'\s>]+)/i;
    return tag.replace(attr, (_, lead, value) => lead + local(value, page, sheet ? 'css' : 'png'));
  });
  return { markup, css, source: url => sources.get(url.pathname) || url };
}

// Avoid queuing images for all the themes in a stylesheet. A selector
// requiring a class absent from this script-free document cannot match.
// Keep complex selectors, custom properties and alternative rules.
export function picturesFor(html) {
  const tokens = new Set(html.match(/[\w-]+/g) || []);
  const possible = selector => /[\\(:\[]/.test(selector) ||
    [...selector.matchAll(/[.#]([\w-]+)/g)].every(([, name]) => tokens.has(name));
  return css => {
    const images = new Set();
    for (const [, selectors, rule] of css.matchAll(/(?:^|[{}])\s*([^{}]+)\{([^{}]*)/g)) {
      if (!rule.includes('/__unbound_asset_') || !selectors.split(',').some(possible)) continue;
      for (const [image] of rule.matchAll(/\/__unbound_asset_\d+\.(?:png|jpe?g|svg|webp|gif|avif)\b/gi)) images.add(image);
    }
    return [...images];
  };
}

// A missing file is remembered by the engine under its original name.
// Give each late file a fresh name and patch its consumers in place.
// No second open: text selection, edits and scroll stay with the page.
const loaded = path => path.replace(/^\/(site\/)?/, '/$1__loaded_');
const asset = /\/__unbound_asset_\d+\.\w+/g;
export class Pictures {
  pending = new Set();
  sheets = new Map();

  track(path, work) {
    this.pending.add(path);
    work.then(() => {
      this.pending.delete(path);
      this.update?.();
    });
  }

  start(instance, files, schedule) {
    this.busy = true;
    const elements = new Map(), styles = [], styleFiles = [], backgrounds = new Set();
    const rename = path => {
      if (this.pending.has('/site' + path)) backgrounds.add('/site' + path);
      return backgrounds.has('/site' + path) || affected.has('/site' + path) ? loaded(path) : path;
    };
    // Only copy sheets which use a pending file or import such a sheet.
    const affected = new Set(), references = new Map();
    for (const [file, css] of this.sheets) references.set(file, css.match(asset) || []);
    let count;
    do {
      count = affected.size;
      for (const [file, refs] of references) {
        if (!affected.has(file) && refs.some(path => this.pending.has('/site' + path) || affected.has('/site' + path))) affected.add(file);
      }
    } while (count !== affected.size);
    for (const file of affected) styleFiles.push([loaded(file), new TextEncoder().encode(this.sheets.get(file).replace(asset, rename))]);
    this.sheets.clear();

    const stack = [instance.document()];
    while (stack.length) {
      const { i, t, a, c, r } = stack.pop();
      if (c) for (const child of c) stack.push(child);
      if (t === 'style' && r) {
        const x = r.replace(asset, rename);
        if (x !== r) styles.push({ o: 'raw', i, x });
      }
      if (!a) continue;
      if (t === 'link' && affected.has('/site' + a.href)) styles.push({ o: 'attr', i, n: 'href', v: loaded(a.href) });
      const n = a.src ? 'src' : a.poster ? 'poster' : a.href ? 'href' : null;
      if (!n) continue;
      const path = '/site' + a[n].split('#')[0];
      if (!this.pending.has(path)) continue;
      if (!elements.has(path)) elements.set(path, []);
      elements.get(path).push({ o: 'attr', i, n, v: loaded(a[n]) });
    }
    let scheduled = false;
    this.update = () => {
      if (scheduled) return;
      scheduled = true;
      schedule(() => {
        scheduled = false;
        const changes = [], archive = [];
        for (const [path, bytes] of files) {
          archive.push([loaded(path), bytes]);
          for (const record of elements.get(path) || []) changes.push(record);
        }
        files.clear();
        // Changing CSS can invalidate layout. Apply the affected sheets once.
        if (backgrounds.size && ![...backgrounds].some(path => this.pending.has(path))) {
          backgrounds.clear();
          archive.push(...styleFiles);
          changes.push(...styles);
        }
        if (archive.length) instance.mount(archive);
        if (changes.length) instance.apply(changes);
        if (!this.pending.size) {
          this.busy = false;
          this.update = null;
        }
      });
    };
  }
}
