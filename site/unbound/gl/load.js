// A page and what it needs, fetched from its own server with ordinary requests, in one archive as the module reads it.
// Addresses keep their place: https://host/en/book/a.html is /site/en/book/a.html, so every relative address still works.

const utf8 = new TextEncoder(), decoder = new TextDecoder();

/** Files as `mount` reads them (module/sys): for each the lengths of its path and of its bytes, its path, its bytes. */
export function archive(files) {
  const named = [...files].map(([path, bytes]) => [utf8.encode(path), bytes]);
  const out = new Uint8Array(named.reduce((sum, [path, bytes]) => sum + 8 + path.length + bytes.length, 0)), view = new DataView(out.buffer);
  let at = 0;
  for (const [path, bytes] of named) {
    view.setUint32(at, path.length, true);
    view.setUint32(at + 4, bytes.length, true);
    out.set(path, at + 8);
    out.set(bytes, at + 8 + path.length);
    at += 8 + path.length + bytes.length;
  }
  return out;
}

/** Where a file of the page's own server is in the archive; null for one from elsewhere. And back. */
export function placeOf(address, origin) {
  const url = new URL(address);
  return url.origin === origin ? '/site' + decodeURIComponent(url.pathname) : null;
}
export const addressOf = (place, origin) => origin + place.slice(5).split('/').map(encodeURIComponent).join('/');

const attribute = (tag, name) => {
  const found = tag.match(new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i'));
  return found && (found[1] ?? found[2] ?? found[3]).replaceAll('&amp;', '&');
};

/** What a page's markup asks for: its style sheets, its pictures, its scripts, and the text of its own styles. */
export function asked(html) {
  const found = { sheets: [], pictures: [], scripts: [], styles: [] };
  const pieces = /<!--[\s\S]*?-->|<(script|style)\b([^>]*)>([\s\S]*?)<\/\1\s*>|<([a-z][\w-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;
  for (const [, raw, attributes, inside, tag, rest] of html.matchAll(pieces)) {
    if (raw) {
      const src = attribute(attributes, 'src');
      if (raw.toLowerCase() === 'style') found.styles.push(inside);
      else if (src) found.scripts.push(src);
    } else if (/^link$/i.test(tag)) {
      if (/\bstylesheet\b/i.test(attribute(rest, 'rel') || '') && !/^\s*print\s*$/i.test(attribute(rest, 'media') || '')) found.sheets.push(attribute(rest, 'href'));
    } else if (/^(img|image|use|input|video)$/i.test(tag)) {
      const src = attribute(rest, 'src') || attribute(rest, 'poster') || attribute(rest, '(?:xlink:)?href');
      if (src && src[0] !== '#') found.pictures.push(src);
    }
  }
  return found;
}

/** Whether one of these characters is in a face's unicode-range ("U+0000-00FF, U+4??"). */
function ranges(range, codes) {
  return range.split(',').some(part => {
    const [, from, to] = part.trim().match(/^U\+([0-9a-f?]+)(?:-([0-9a-f]+))?$/i) || [];
    if (!from) return true;
    const low = parseInt(from.replaceAll('?', '0'), 16), high = parseInt(to || from.replaceAll('?', 'F'), 16);
    return codes.some(code => code >= low && code <= high);
  });
}

/** What a style sheet asks for: other sheets, and the fonts whose characters the page has. (Its pictures are asked for one by one, by the
 *  engine, when they show: worker.js, `file`.) */
export function askedBySheet(css, codes) {
  const found = { sheets: [], fonts: [] };
  css = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const [, sheet] of css.matchAll(/@import\s+(?:url\(\s*)?["']?([^"')\s;]+)/gi)) found.sheets.push(sheet);
  for (const [, face] of css.matchAll(/@font-face\s*\{([^}]*)\}/gi)) {
    const range = face.match(/unicode-range\s*:\s*([^;}]+)/i), address = face.match(/url\(\s*["']?([^"')]+)/i);
    if (address && !/^data:/i.test(address[1]) && (!range || ranges(range[1], codes))) found.fonts.push(address[1]);
  }
  return found;
}

/** Fetches a page and what it names. `files`: path in the archive → bytes; `scripts`: the same for its scripts, as text, when they are
 *  wanted; `text`: all that was written, for the letters in it; `missing`: what the server refused. */
export async function load(address, { scripts: wanted = false, readPublic = null } = {}) {
  const request = readPublic || (url => fetch(url));
  const answer = await request(new URL(address), 'document');
  const page = new URL(answer.url || address), files = new Map(), scripts = new Map(), missing = [], started = new Map();
  const place = placeOf(page, page.origin).replace(/\/$/, '/index.html');
  const remote = readPublic ? await import('./public.js') : null;
  const assets = remote?.assets(page);
  const bytes = new Uint8Array(await answer.arrayBuffer());
  const html = assets ? assets.markup(decoder.decode(bytes)) : decoder.decode(bytes);
  const late = remote && new remote.Pictures();
  const pictures = remote?.picturesFor(html);
  files.set(place, assets ? utf8.encode(html) : bytes);
  const codes = [...new Set(html)].map(c => c.codePointAt(0)), base = answer.url || page.href, written = [html];

  const get = (reference, from, then, kind = 'image') => {
    let url;
    try { url = new URL(reference, from); } catch { return; }
    let path;
    try { path = placeOf(url, page.origin); } catch { return; }
    if (!path || files.has(path)) return;
    if (started.has(path)) return readPublic ? undefined : started.get(path);
    const work = (async () => {
      const source = assets ? assets.source(url) : url;
      const response = await request(source, kind);
      if (!response.ok) throw Error(response.status);
      await then(path, new Uint8Array(await response.arrayBuffer()), url, response.url);
    })().catch(() => missing.push(url.href));
    started.set(path, work);
    if (late && kind === 'image') return late.track(path, work);
    return work;
  };
  const keep = (path, bytes) => files.set(path, bytes), read = bytes => { const text = decoder.decode(bytes); written.push(text); return text; };
  const keepSheet = (path, bytes, url, address) => {
    const css = assets ? assets.css(read(bytes), address) : read(bytes);
    if (late) late.sheets.set(path, css);
    keep(path, assets ? utf8.encode(css) : bytes);
    return within(css, url);
  };
  const within = (css, from) => {
    const found = askedBySheet(css, codes);
    const images = pictures ? pictures(css) : [];
    return Promise.all([...found.sheets.map(a => get(a, from, keepSheet, 'style')), ...found.fonts.map(a => get(a, from, keep, 'font')), ...images.map(a => get(a, from, keep))]);
  };
  const found = asked(html);
  await Promise.all([
    ...found.sheets.map(a => get(a, base, keepSheet, 'style')),
    ...found.styles.map(css => within(css, base)),
    ...found.pictures.map(a => get(a, base, keep)),
    ...(wanted && !readPublic ? found.scripts : []).map(a => get(a, base, (path, bytes) => scripts.set(path, read(bytes)))),
  ]);
  return { address: base, origin: page.origin, status: answer.status, place, files, late, scripts, text: written.join('\n'), missing };
}
