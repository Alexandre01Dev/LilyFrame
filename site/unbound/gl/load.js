// A page and what it needs, fetched from its own server with ordinary requests, in one archive as the module reads it.
// Addresses keep their place: https://host/en/book/a.html is /site/en/book/a.html, so every relative address still works.

const utf8 = new TextEncoder(), decoder = new TextDecoder();

/** Files as `mount` reads them (sys/src/lib.rs): the length of each path, its number of parts, its size, then its bytes. */
export function archive(files) {
  const named = [...files].map(([path, bytes]) => [utf8.encode(path), bytes]);
  const out = new Uint8Array(named.reduce((sum, [path, bytes]) => sum + 32 + path.length + bytes.length, 0));
  const view = new DataView(out.buffer);
  let at = 0;
  for (const [path, bytes] of named) {
    view.setUint32(at, path.length, true);
    view.setUint32(at + 4, 1, true);
    view.setBigUint64(at + 8, BigInt(bytes.length), true);
    out.set(path, at + 16);
    at += 16 + path.length;
    view.setBigUint64(at + 8, BigInt(bytes.length), true);
    out.set(bytes, at + 16);
    at += 16 + bytes.length;
  }
  return out;
}

/** Where a file of the page's own server is in the archive; null for one from elsewhere. */
export function placeOf(address, origin) {
  const url = new URL(address);
  return url.origin === origin ? '/site' + decodeURIComponent(url.pathname) : null;
}

const attribute = (tag, name) => {
  const found = tag.match(new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i'));
  return found && (found[1] ?? found[2] ?? found[3]).replaceAll('&amp;', '&');
};

/** What a page's markup asks for: its style sheets, its pictures, its scripts, and the text of its own styles. */
export function asked(html) {
  const found = { sheets: [], pictures: [], scripts: [], styles: [], text: '' };
  const pieces = /<!--[\s\S]*?-->|<(script|style)\b([^>]*)>([\s\S]*?)<\/\1\s*>|<([a-z][\w-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;
  found.text = html.replace(pieces, (whole, raw, attributes, inside, tag, rest) => {
    if (raw) {
      const src = attribute(attributes, 'src');
      if (raw.toLowerCase() === 'style') found.styles.push(inside);
      else if (src) found.scripts.push(src);
      return ' ';
    }
    if (!tag) return ' ';
    const style = attribute(rest, 'style');
    if (style) found.styles.push(style);
    switch (tag.toLowerCase()) {
      case 'link':
        if (/\bstylesheet\b/i.test(attribute(rest, 'rel') || '') && !/^\s*print\s*$/i.test(attribute(rest, 'media') || '')) found.sheets.push(attribute(rest, 'href'));
        break;
      case 'img': case 'source': case 'image': case 'use': case 'input': case 'video': {
        const src = attribute(rest, 'src') || attribute(rest, 'poster') || attribute(rest, '(?:xlink:)?href');
        if (src && src[0] !== '#') found.pictures.push(src);
        for (const one of (attribute(rest, 'srcset') || '').split(/,\s+/)) if (one.trim()) found.pictures.push(one.trim().split(/\s+/)[0]);
      }
    }
    return ' ';
  });
  return found;
}

/** Whether a character of `text` is in a face's unicode-range ("U+0000-00FF, U+4??"). */
function ranges(range, codes) {
  return range.split(',').some(part => {
    const [, from, to] = part.trim().match(/^U\+([0-9a-f?]+)(?:-([0-9a-f]+))?$/i) || [];
    if (!from) return true;
    const low = parseInt(from.replaceAll('?', '0'), 16), high = parseInt(to || from.replaceAll('?', 'F'), 16);
    return codes.some(code => code >= low && code <= high);
  });
}

/** What a style sheet asks for: other sheets, fonts whose characters the page has, pictures. */
export function askedBySheet(css, codes) {
  const found = { sheets: [], fonts: [], pictures: [] };
  const address = /url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*?))\s*\)/gi;
  const all = text => [...text.matchAll(address)].map(m => m[1] ?? m[2] ?? m[3]).filter(a => a && !/^(data:|#)/i.test(a));
  css = css.replace(/\/\*[\s\S]*?\*\//g, '');
  css = css.replace(/@import\s+(?:url\(\s*)?["']?([^"')\s;]+)["']?\s*\)?[^;]*;/gi, (whole, sheet) => (found.sheets.push(sheet), ''));
  css = css.replace(/@font-face\s*\{([^}]*)\}/gi, (whole, face) => {
    const range = face.match(/unicode-range\s*:\s*([^;}]+)/i);
    if (!range || ranges(range[1], codes)) found.fonts.push(...all(face).slice(0, 1));
    return '';
  });
  found.pictures = all(css);
  return found;
}

/** Fetches a page and all it asks for. `files`: path in the archive → bytes; `missing`: what the server refused. */
export async function load(address, { signal, onPage } = {}) {
  const page = new URL(address), files = new Map(), missing = [], started = new Map();
  const answer = await fetch(page, { signal });
  const place = placeOf(answer.url || page, page.origin).replace(/\/$/, '/index.html');
  const bytes = new Uint8Array(await answer.arrayBuffer()), html = decoder.decode(bytes);
  files.set(place, bytes);
  onPage?.({ status: answer.status, html });
  const codes = [...new Set(html)].map(c => c.codePointAt(0));
  const base = answer.url || page.href;

  const get = (reference, from, then) => {
    let url;
    try { url = new URL(reference, from); } catch { return; }
    url.hash = '';
    const path = placeOf(url, page.origin);
    if (!path || started.has(path)) return started.get(path);
    const work = (async () => {
      const response = await fetch(url, { signal });
      if (!response.ok) return void missing.push(url.href);
      const bytes = new Uint8Array(await response.arrayBuffer());
      files.set(path, bytes);
      await then?.(decoder.decode(bytes), url);
    })().catch(error => { if (signal?.aborted) throw error; missing.push(url.href); });
    started.set(path, work);
    return work;
  };
  const sheet = (css, from) => {
    const found = askedBySheet(css, codes);
    return Promise.all([...found.sheets.map(a => get(a, from, sheet)), ...found.fonts.map(a => get(a, from)), ...found.pictures.map(a => get(a, from))]);
  };
  const found = asked(html);
  await Promise.all([
    ...found.sheets.map(a => get(a, base, sheet)),
    ...found.styles.map(css => sheet(css, base)),
    ...found.pictures.map(a => get(a, base)),
    ...found.scripts.map(a => get(a, base)),
  ]);
  return { address: base, status: answer.status, place, files, missing };
}
