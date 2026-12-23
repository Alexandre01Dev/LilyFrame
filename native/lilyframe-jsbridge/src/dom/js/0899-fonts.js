  // ---- The CSS Font Loading API (CSS Font Loading 3): FontFace, and document.fonts, the faces of the page's style sheets
  // and those its scripts add. A script's face is fetched with the page's own requests (its cookies, its CORS), then told
  // to the host as an @font-face rule of a sheet of the document's, after those it adopted, which no script sees. ----

  const fontFaceState = new WeakMap();
  const FONT_DESCRIPTORS = {
    style: ['font-style', 'normal'], weight: ['font-weight', 'normal'], stretch: ['font-stretch', 'normal'], unicodeRange: ['unicode-range', 'U+0-10FFFF'],
    variant: ['font-variant', 'normal'], featureSettings: ['font-feature-settings', 'normal'], variationSettings: ['font-variation-settings', 'normal'],
    display: ['font-display', 'auto'], ascentOverride: ['ascent-override', 'normal'], descentOverride: ['descent-override', 'normal'],
    lineGapOverride: ['line-gap-override', 'normal'], sizeAdjust: ['size-adjust', '100%'],
  };
  // The style sheets read for their faces, at most, and the bytes of a face a script gives (what an @font-face holds).
  const MAX_FONT_SHEETS = 64, MAX_FONT_BYTES = 32 << 20;

  /** `text` cut at each `mark` that is in no quotes and no parentheses. */
  function cutOutside(text, mark) {
    const parts = [];
    let from = 0, depth = 0, quote = '';
    for (let i = 0; i < text.length; i++) {
      const c = text[i];
      if (c === '\\') i++;
      else if (quote) { if (c === quote) quote = ''; }
      else if (c === '"' || c === "'") quote = c;
      else if (c === '(') depth++;
      else if (c === ')') depth--;
      else if (c === mark && depth <= 0) { parts.push(text.slice(from, i)); from = i + 1; }
    }
    parts.push(text.slice(from));
    return parts;
  }
  const familyKey = (name) => String(name).trim().replace(/^(["'])([^]*)\1$/, '$2').replace(/\s+/g, ' ').toLowerCase();

  /** The addresses a face's `src` names, whose format is known here: { url } or { local }. */
  function fontSources(text) {
    const out = [];
    for (const part of cutOutside(text, ',')) {
      const url = /^\s*url\(\s*(?:"([^"]*)"|'([^']*)'|([^"')\s]*))\s*\)([^]*)$/i.exec(part);
      const local = url ? null : /^\s*local\(\s*([^]*?)\s*\)\s*$/i.exec(part);
      if (local) out.push({ local: familyKey(local[1]) });
      else if (url) {
        const format = /format\(\s*["']?([\w-]+)/i.exec(url[4]);
        if (!format || /^(woff2?|truetype|opentype|collection)(-variations)?$/i.test(format[1])) out.push({ url: url[1] ?? url[2] ?? url[3], after: url[4].trim() });
      }
    }
    return out;
  }
  const isFont = (b) => {
    if (!b || b.length < 12) return false;
    const tag = String.fromCharCode(b[0], b[1], b[2], b[3]);
    return tag === 'wOF2' || tag === 'wOFF' || tag === 'OTTO' || tag === 'true' || tag === 'ttcf' || tag === '\0\x01\0\0';
  };

  function newFontFace(self, family, sources, descriptors, base) {
    const s = { family: String(family), descriptors: {}, sources, base, status: 'unloaded', sets: new Set(), rule: null, connected: false, url: null };
    for (const name of Object.keys(FONT_DESCRIPTORS)) s.descriptors[name] = descriptors && descriptors[name] !== undefined ? String(descriptors[name]) : FONT_DESCRIPTORS[name][1];
    s.loaded = new Promise((done, refused) => { s.done = done; s.refused = refused; });
    // (A face that fails, and whose promise nobody asked for, is no unhandled rejection: Blink marks it so.)
    s.loaded.catch(() => {});
    fontFaceState.set(self, s);
    return s;
  }
  class FontFace {
    constructor(family, source, descriptors = {}) {
      if (arguments.length < 2) throw new TypeError(`Failed to construct 'FontFace': 2 arguments required, but only ${arguments.length} present.`);
      const bytes = ArrayBuffer.isView(source) ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength).slice()
        : Object.prototype.toString.call(source) === '[object ArrayBuffer]' ? new Uint8Array(source).slice() : null;
      const sources = bytes ? [] : fontSources(String(source));
      const s = newFontFace(this, family, sources, descriptors === null ? {} : descriptors, documentBaseURL(mainDocument));
      if (bytes) {
        if (isFont(bytes) && bytes.length <= MAX_FONT_BYTES) {
          s.url = 'data:font/sfnt;base64,' + base64Of(bytes);
          faceIs(this, 'loaded');
        } else faceIs(this, 'error', fail('SyntaxError', 'Invalid font data in ArrayBuffer.'));
      } else if (!sources.length) faceIs(this, 'error', fail('SyntaxError', `Failed to construct 'FontFace': The source provided ('${source}') could not be parsed as a value list.`));
    }
    get family() { return fontFaceState.get(this).family; }
    set family(v) { fontFaceState.get(this).family = String(v); tellFace(this); }
    get status() { return fontFaceState.get(this).status; }
    get loaded() { return fontFaceState.get(this).loaded; }
    load() { return loadFace(this); }
  }
  for (const name of Object.keys(FONT_DESCRIPTORS)) {
    Object.defineProperty(FontFace.prototype, name, {
      get() { return fontFaceState.get(this).descriptors[name]; },
      set(v) { fontFaceState.get(this).descriptors[name] = String(v); tellFace(this); }, enumerable: true, configurable: true,
    });
  }
  for (const k of ['family', 'status', 'loaded', 'load']) Object.defineProperty(FontFace.prototype, k, { enumerable: true });
  Object.defineProperty(FontFace.prototype, Symbol.toStringTag, { value: 'FontFace', configurable: true });
  const FontFaceSetLoadEvent = eventInterface('FontFaceSetLoadEvent', Event, { fontfaces: [] });

  function faceIs(face, status, why) {
    const s = fontFaceState.get(face);
    s.status = status;
    if (status === 'loaded') s.done(face);
    else if (status === 'error') s.refused(why);
    if (status === 'loaded') tellFace(face);
    for (const set of s.sets) setChanged(set, face, status);
  }
  function loadFace(face) {
    const s = fontFaceState.get(face);
    if (s.status !== 'unloaded') return s.loaded;
    faceIs(face, 'loading');
    const next = (i) => {
      const from = s.sources[i];
      if (!from) return faceIs(face, 'error', new DOMException('A network error occurred.', 'NetworkError'));
      // (A font of the system: the host finds it, or its next source, as in a style sheet.)
      if (from.local !== undefined) { s.url = ''; return faceIs(face, 'loaded'); }
      let url;
      try { url = new URL(from.url, s.base).href; } catch { return next(i + 1); }
      fontRequest(url, 'font', 'cors', (r) => {
        if (!r || r.status < 200 || r.status > 299 || r.type === 'opaque' || !isFont(r.bytes)) return next(i + 1);
        s.url = url;
        faceIs(face, 'loaded');
      });
    };
    next(0);
    return s.loaded;
  }
  function fontRequest(url, destination, mode, done) {
    const extra = { credentials: mode === 'no-cors' ? 'include' : 'same-origin', mode, destination };
    try {
      if (!hostFetchLater(url, 'GET', [], null, extra, done)) queueTask(() => { let r = null; try { r = hostFetch(url, 'GET', [], null, extra); } catch {} done(r); });
    } catch { queueTask(() => done(null)); }
  }

  // ---- The rules a document's scripts added, as the host is told them. ----
  const fontSheets = new Map(); // document -> { number, faces }
  const fontSheetNumbers = (root) => { const s = fontSheets.get(root); return s && s.faces.size ? [s.number] : []; };
  function tellFace(face) {
    const s = fontFaceState.get(face);
    if (s && !s.connected) for (const set of s.sets) tellFonts(fontSetState.get(set).doc);
  }
  function tellFonts(doc) {
    if (doc !== N.main()) return;
    const set = fontSets.get(doc), rules = [];
    for (const face of fontSetState.get(set).added) {
      const s = fontFaceState.get(face);
      if (s.status !== 'loaded') continue;
      const src = s.url ? `url("${s.url.replace(/["\\\n]/g, (c) => encodeURIComponent(c))}")` : s.sources.flatMap((f) => {
        if (f.local !== undefined) return [`local("${f.local.replace(/["\\\n]/g, '')}")`];
        try { return [`url("${new URL(f.url, s.base).href}")`]; } catch { return []; }
      }).join(',');
      let text = `font-family:"${s.family.trim().replace(/^(["'])([^]*)\1$/, '$2').replace(/["\\\n]/g, '\\$&')}";src:${src}`;
      for (const [name, [property, usual]] of Object.entries(FONT_DESCRIPTORS)) {
        const v = s.descriptors[name];
        if (v !== usual && !/[;{}]/.test(v)) text += `;${property}:${v}`;
      }
      rules.push(`@font-face{${text}}`);
    }
    let sheet = fontSheets.get(doc);
    if (!sheet && !rules.length) return;
    if (!sheet) fontSheets.set(doc, (sheet = { number: ++sheetCount, faces: new Set(), text: '' }));
    const text = rules.join('\n'), had = sheet.faces.size;
    sheet.faces = new Set(rules);
    if (text !== sheet.text) N.sheetText(sheet.number, (sheet.text = text));
    if (!had !== !sheet.faces.size) { adoptedSheetsOf(doc, documents.get(doc)); adoptedTells.get(doc)(); }
  }

  // ---- The faces of the page's style sheets: those of its style elements at once, a link's once its text was asked for. ----
  const linkedFaces = new Map(); // a sheet's address -> { faces: [FontFace], read: a promise }
  const styleFaces = new WeakMap(); // a style element's wrapper -> { text, faces }
  function facesIn(css, base) {
    const faces = [];
    if (!/@font-face/i.test(css)) return faces;
    const text = css.replace(/\/\*[^]*?\*\//g, ''), rule = /@font-face\s*\{/gi;
    while (rule.exec(text)) {
      const d = {}, from = rule.lastIndex;
      // (To its brace: none is in a face's own descriptors, but in a string.)
      let end = from, quote = '';
      for (; end < text.length; end++) {
        const c = text[end];
        if (quote) { if (c === quote) quote = ''; } else if (c === '"' || c === "'") quote = c; else if (c === '}') break;
      }
      rule.lastIndex = end;
      for (const part of cutOutside(text.slice(from, end), ';')) { const at = part.indexOf(':'); if (at > 0) d[part.slice(0, at).trim().toLowerCase()] = part.slice(at + 1).trim(); }
      if (!d['font-family'] || !d.src) continue;
      const face = Object.create(FontFace.prototype), descriptors = {};
      for (const [name, [property]] of Object.entries(FONT_DESCRIPTORS)) if (d[property]) descriptors[name] = d[property];
      newFontFace(face, d['font-family'], fontSources(d.src), descriptors, base).connected = true;
      faces.push(face);
    }
    return faces;
  }
  const importsIn = (css, base) => (/@import/i.test(css) ? [...css.matchAll(/@import\s+(?:url\(\s*)?["']?([^"')\s;]+)/gi)] : []).flatMap(([, url]) => { try { return [new URL(url, base).href]; } catch { return []; } });
  function sheetElements(doc) {
    return N.elements(doc, 0, '').filter((e) => isHtml(e, 'style') || (isHtml(e, 'link') && /(^|\s)stylesheet(\s|$)/i.test(N.getAttr(e, 'rel') || '')));
  }
  const linkAddress = (e) => { try { return new URL(N.getAttr(e, 'href') || '', documentBaseURL(mainDocument)).href; } catch { return ''; } };
  function connectedFaces(doc) {
    const out = [], base = documentBaseURL(mainDocument);
    const linked = (url, depth) => {
      const known = linkedFaces.get(url);
      if (!known || depth > 4) return;
      out.push(...known.faces);
      for (const u of known.imports) linked(u, depth + 1);
    };
    for (const e of sheetElements(doc)) {
      if (!isHtml(e, 'style')) { linked(linkAddress(e), 0); continue; }
      const text = N.string(e, 4), w = wrap(e);
      let kept = styleFaces.get(w);
      if (!kept || kept.text !== text) styleFaces.set(w, (kept = { text, faces: facesIn(text, base), imports: importsIn(text, base) }));
      out.push(...kept.faces);
      for (const u of kept.imports) linked(u, 1);
    }
    // (The page loaded: those of its text came with it. Which text drew with is the host's to know.)
    if (readyState === 'complete') for (const f of out) if (fontFaceState.get(f).status === 'unloaded') { const s = fontFaceState.get(f); s.status = 'loaded'; s.done(f); }
    return out;
  }
  /** The linked sheets' texts read, those they import too: once each, from what the page's load kept of them. */
  function readLinkedSheets(doc) {
    const reading = [];
    const read = (url, mode, depth) => {
      if (!url || depth > 4) return;
      let known = linkedFaces.get(url);
      if (!known) {
        if (linkedFaces.size >= MAX_FONT_SHEETS) return;
        linkedFaces.set(url, (known = { faces: [], imports: [] }));
        known.read = new Promise((done) => fontRequest(url, 'style', mode, (r) => {
          if (r && r.status >= 200 && r.status < 300) {
            const text = new TextDecoderImpl().decode(r.bytes);
            known.faces = facesIn(text, r.url || url);
            known.imports = importsIn(text, r.url || url);
          }
          done();
        }));
      }
      reading.push(known.read.then(() => { const before = reading.length; for (const u of known.imports) read(u, mode, depth + 1); return Promise.all(reading.slice(before)); }));
    };
    connectedFaces(doc);
    for (const e of sheetElements(doc)) {
      if (isHtml(e, 'link')) read(linkAddress(e), N.getAttr(e, 'crossorigin') === null ? 'no-cors' : 'cors', 0);
      else for (const u of styleFaces.get(wrap(e)).imports) read(u, 'no-cors', 1);
    }
    return Promise.all(reading);
  }

  // ---- The faces a font asks for (CSS Fonts 4 §5.2, by family, style, then weight). ----
  function askedFont(font) {
    const bad = () => fail('SyntaxError', `Could not resolve '${font}' as a font.`);
    const words = [];
    let rest = String(font).trim(), size = '';
    while (rest) {
      const m = /^(?:calc\((?:[^()]|\([^()]*\))*\)|[^\s/"',]+)/.exec(rest);
      if (!m) throw bad();
      rest = rest.slice(m[0].length);
      if (/^(?:[\d.+-]+(?:e[+-]?\d+)?(?:[a-z]+|%)|0|calc\(.*\)|(?:x{1,3}-|x-)?(?:small|large)|medium|smaller|larger)$/i.test(m[0])) { size = m[0]; break; }
      words.push(m[0].toLowerCase());
      rest = rest.trimStart();
    }
    const line = /^\s*\/\s*(?:calc\((?:[^()]|\([^()]*\))*\)|[^\s"',]+)/.exec(rest);
    if (line) rest = rest.slice(line[0].length);
    const families = cutOutside(rest, ',').map(familyKey);
    if (!size || !families.length || families.some((f) => !f)) throw bad();
    let weight = 400, slanted = false;
    for (const w of words) {
      if (w === 'italic' || w === 'oblique') slanted = true;
      else if (w === 'bold' || w === 'bolder') weight = 700;
      else if (w === 'lighter') weight = 100;
      else if (/^\d+(\.\d+)?$/.test(w) && w >= 1 && w <= 1000) weight = Number(w);
      else if (!/^(normal|small-caps|(ultra-|extra-|semi-)?(condensed|expanded))$/.test(w) && !/^-?[\d.]+deg$/.test(w)) throw bad();
    }
    return { families, weight, slanted };
  }
  function weightsOf(text) {
    const at = text.trim().toLowerCase().split(/\s+/).map((w) => (w === 'normal' ? 400 : w === 'bold' ? 700 : Number(w) || 400));
    return [Math.min(...at), Math.max(...at)];
  }
  // How far a face's weights are from the one wanted: the order CSS Fonts looks for them in.
  function weightDistance([low, high], wanted) {
    if (wanted >= low && wanted <= high) return 0;
    const w = high < wanted ? high : low, away = Math.abs(w - wanted);
    if (wanted >= 400 && wanted <= 500) return w > wanted && w <= 500 ? away : w < wanted ? 1000 + away : 2000 + away;
    return (wanted < 400) === (w < wanted) ? away : 1000 + away;
  }
  function inRange(text, range) {
    if (/^\s*u\+0+-10ffff\s*$/i.test(range)) return true;
    const spans = range.split(',').flatMap((part) => {
      const m = /^\s*u\+([0-9a-f]*)(\?*)(?:-([0-9a-f]+))?\s*$/i.exec(part);
      return m ? [[parseInt(m[1] + m[2].replace(/\?/g, '0'), 16), parseInt(m[3] || m[1] + m[2].replace(/\?/g, 'f'), 16)]] : [];
    });
    for (const c of text) { const p = c.codePointAt(0); if (spans.some(([a, b]) => p >= a && p <= b)) return true; }
    return false;
  }
  function matchingFaces(faces, { families, weight, slanted }, text) {
    const out = [];
    for (const family of families) {
      const all = faces.filter((f) => familyKey(fontFaceState.get(f).family) === family);
      if (!all.length) continue;
      const leans = (f) => /italic|oblique/i.test(fontFaceState.get(f).descriptors.style);
      const styled = all.filter((f) => leans(f) === slanted);
      const from = styled.length ? styled : all, far = (f) => weightDistance(weightsOf(fontFaceState.get(f).descriptors.weight), weight);
      const nearest = Math.min(...from.map(far));
      out.push(...from.filter((f) => far(f) === nearest && inRange(text, fontFaceState.get(f).descriptors.unicodeRange)));
    }
    return out;
  }

  // ---- document.fonts ----
  const fontSets = new Map(); // document -> its set
  const fontSetState = new WeakMap(); // { doc, added, loading, came, failed, looked, ready }
  const facesOf = (set) => { const s = fontSetState.get(set); return [...connectedFaces(s.doc), ...s.added]; };
  class FontFaceSet extends EventTarget {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); super(); }
    get size() { return facesOf(this).length; }
    get status() { const s = fontSetState.get(this); return s.loading.size || fontsCome(s) ? 'loading' : 'loaded'; }
    get ready() { return fontSetState.get(this).ready.promise; }
    add(face) {
      const s = fontFaceState.get(face), set = fontSetState.get(this);
      if (!s) throw new TypeError("Failed to execute 'add' on 'FontFaceSet': parameter 1 is not of type 'FontFace'.");
      if (s.connected) throw fail('InvalidModificationError', 'Cannot add a CSS-connected FontFace.');
      if (set.added.has(face)) return this;
      set.added.add(face);
      s.sets.add(this);
      if (s.status === 'loading') setChanged(this, face, 'loading');
      else if (s.status === 'loaded') tellFonts(set.doc);
      // (A browser loads one when a text first asks for it: which texts do is the host's to know, so once the script let go.)
      else if (s.status === 'unloaded') queueTask(() => { if (s.sets.has(this)) loadFace(face); });
      return this;
    }
    delete(face) {
      const s = fontFaceState.get(face), set = fontSetState.get(this);
      if (!s || !set.added.delete(face)) return false;
      s.sets.delete(this);
      if (set.loading.has(face)) setChanged(this, face, 'gone');
      tellFonts(set.doc);
      return true;
    }
    clear() { for (const face of [...fontSetState.get(this).added]) this.delete(face); }
    has(face) { return fontFaceState.has(face) && facesOf(this).includes(face); }
    check(font, text = ' ') {
      const faces = matchingFaces(facesOf(this), askedFont(font), String(text));
      return faces.every((f) => fontFaceState.get(f).status === 'loaded');
    }
    load(font, text = ' ') {
      let wanted;
      try { wanted = askedFont(font); } catch (e) { return Promise.reject(e); }
      return readLinkedSheets(fontSetState.get(this).doc).then(() => Promise.all(matchingFaces(facesOf(this), wanted, String(text)).map(loadFace)));
    }
    forEach(fn, self) { for (const f of facesOf(this)) Reflect.apply(fn, self, [f, f, this]); }
    values() { return facesOf(this)[Symbol.iterator](); }
    keys() { return this.values(); }
    entries() { return facesOf(this).map((f) => [f, f])[Symbol.iterator](); }
    [Symbol.iterator]() { return this.values(); }
  }
  for (const type of ['loading', 'loadingdone', 'loadingerror']) {
    Object.defineProperty(FontFaceSet.prototype, 'on' + type, { get() { return handlerOf(this, type); }, set(v) { setHandler(this, type, v); }, enumerable: true, configurable: true });
  }
  Object.defineProperty(FontFaceSet.prototype, Symbol.toStringTag, { value: 'FontFaceSet', configurable: true });
  function readyPromise() { const r = { settled: false }; r.promise = new Promise((done) => { r.done = done; }); return r; }
  function fontFaceSetOf(doc) {
    let set = fontSets.get(doc);
    if (!set) {
      allowConstruct++;
      try { set = new FontFaceSet(); } finally { allowConstruct--; }
      fontSets.set(doc, set);
      fontSetState.set(set, { doc, added: new Set(), loading: new Set(), came: [], failed: [], looked: false, ready: readyPromise() });
      settleFonts(set);
    }
    return set;
  }
  function setChanged(set, face, status) {
    const s = fontSetState.get(set);
    if (status === 'loading') {
      if (!s.loading.size) {
        if (s.ready.settled) s.ready = readyPromise();
        queueTask(() => fireEvent(set, new FontFaceSetLoadEvent('loading')));
      }
      s.loading.add(face);
      return;
    }
    if (!s.loading.delete(face)) return;
    if (status === 'loaded') s.came.push(face);
    else if (status === 'error') s.failed.push(face);
    settleFonts(set);
  }
  /** Whether the page is shown before a font its rules name: the host's to know, and to bring in. */
  function fontsCome(s) { return s.doc === N.main() && hostCall('fonts.coming', '') === '1'; }
  /** No face is loading any more, and the document is read: its set says so, once each time. */
  function settleFonts(set) {
    const s = fontSetState.get(set);
    queueTask(() => {
      if (s.loading.size || s.looked || (s.doc === N.main() && readyState === 'loading')) return;
      // (Looked at again until they are there: a script that measures its texts once its fonts are ready measures them so.)
      if (fontsCome(s)) {
        s.looked = true;
        addInternalTimer(() => { s.looked = false; settleFonts(set); }, 20);
        return;
      }
      const came = s.came.splice(0), failed = s.failed.splice(0);
      if (came.length || failed.length) fireEvent(set, new FontFaceSetLoadEvent('loadingdone', { fontfaces: came }));
      if (failed.length) fireEvent(set, new FontFaceSetLoadEvent('loadingerror', { fontfaces: failed }));
      if (!s.ready.settled) { s.ready.settled = true; s.ready.done(set); }
    });
  }
  function documentFontsReady() { const set = fontSets.get(N.main()); if (set) settleFonts(set); }
