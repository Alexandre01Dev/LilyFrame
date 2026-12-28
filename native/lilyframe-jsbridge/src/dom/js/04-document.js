  // ---- Documents: Document, HTMLDocument, XMLDocument, DOMImplementation, DOMParser, XMLSerializer, traversal. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global allowConstruct:writable, iteratorsRemoving:writable */

  const documentURL = (doc) => documents.get(doc)?.url ?? 'about:blank';
  let baseElement = { doc: 0, version: -1, id: 0 }, baseAddress = { href: null, fallback: null, url: '' };
  // HTML's document base URL: its first `base` with an href, read against its fallback base URL; that one alone without a
  // base, or with a data: or a javascript: one. As in Chromium, one that is no address leaves about:blank, which nothing
  // relative can be read against (the standard says the fallback).
  function documentBaseURL(doc) {
    // (Read for each address a script gives: the document's `base` stands until the document changes, its address until its
    // text or the fallback does.)
    const version = N.version();
    if (baseElement.doc !== doc || baseElement.version !== version) baseElement = { doc, version, id: N.elements(doc, 4, '')[0] ?? 0 };
    const base = baseElement.id, fallback = fallbackBaseURL(doc);
    if (!base) return fallback;
    const href = N.getAttr(base, 'href');
    if (baseAddress.href !== href || baseAddress.fallback !== fallback) {
      let url = 'about:blank';
      try {
        const read = new URL(href, fallback);
        url = read.protocol === 'data:' || read.protocol === 'javascript:' ? fallback : read.href;
      } catch { /* no address */ }
      baseAddress = { href, fallback, url };
    }
    return baseAddress.url;
  }
  const isAbout = (url) => url === 'about:blank' || url === 'about:srcdoc';
  function fallbackBaseURL(doc) {
    const url = documentURL(doc);
    return (isAbout(url) && (doc === N.main() ? madeBy.base : documents.get(doc)?.base)) || url;
  }
  // What an iframe's about:blank or about:srcdoc page takes from the page that made it, as in Chromium: its origin (never
  // what its own markup says, a `<base>` least of all), and its base URL as it was then, which no `<base>` there changes
  // later. Its realm asks the one that made it as it starts: the document's wrapper maker is still the other's, and no page
  // has reached the functions used here.
  makeWrapper.pageMade = (doc) => ({ __proto__: null, base: documents.get(doc)?.base, origin: ownOrigin(), opaque: ofNoOrigin(), state: documents.get(doc), take: (id) => takeState(id) });
  const madeBy = (realmParent && shared.makerOf(N.main())?.pageMade?.(N.main())) || { __proto__: null, base: undefined, origin: null, opaque: false };
  function documentElementOf(doc) {
    for (let c = N.first(doc); c; c = N.next(c)) if (N.kind(c) === 1) return c;
    return 0;
  }
  const htmlChild = (parent, local) => {
    if (!parent) return 0;
    for (let c = N.first(parent); c; c = N.next(c)) if (isHtml(c, local)) return c;
    return 0;
  };
  function titleOf(doc) {
    const root = documentElementOf(doc);
    if (root && N.ns(root) === 2 && localNameOf(root) === 'svg') {
      const t = childIds(root).find((c) => N.ns(c) === 2 && localNameOf(c) === 'title');
      return t ? N.string(t, 4) : '';
    }
    const t = N.elements(doc, 1, 'title').find((e) => N.ns(e) === 1);
    return t ? N.string(t, 4).replace(/[\t\n\f\r ]+/g, ' ').trim() : '';
  }
  function bodyOf(doc) {
    const html = documentElementOf(doc);
    if (!html || !isHtml(html, 'html')) return 0;
    for (let c = N.first(html); c; c = N.next(c)) if (isHtml(c, 'body') || isHtml(c, 'frameset')) return c;
    return 0;
  }
  const headOf = (doc) => {
    const html = documentElementOf(doc);
    return html && isHtml(html, 'html') ? htmlChild(html, 'head') : 0;
  };
  // (`alone`: a script's own document, in no iframe, whose about:blank is no page's.)
  function newDocument(kind, type, url, alone = false) {
    const doc = N.createDocument();
    ownDocument(doc);
    const base = !alone && isAbout(url) ? documentBaseURL(N.main()) : undefined;
    documents.set(doc, { kind, type, url: url ?? documentURL(currentDocumentId()), base });
    N.setHtmlDocument(doc, kind === 'html');
    return doc;
  }
  const isDocument = (id) => N.kind(id) === 9;

  // ---- A document's encoding: the Encoding Standard's names and labels, and the HTML parser's prescan of a page. ----

  // encoding.spec.whatwg.org, "Encodings": each name and its labels.
  const ENCODINGS = {
    'UTF-8': 'unicode-1-1-utf-8 unicode11utf8 unicode20utf8 utf-8 utf8 x-unicode20utf8',
    IBM866: '866 cp866 csibm866 ibm866',
    'ISO-8859-2': 'csisolatin2 iso-8859-2 iso-ir-101 iso8859-2 iso88592 iso_8859-2 iso_8859-2:1987 l2 latin2',
    'ISO-8859-3': 'csisolatin3 iso-8859-3 iso-ir-109 iso8859-3 iso88593 iso_8859-3 iso_8859-3:1988 l3 latin3',
    'ISO-8859-4': 'csisolatin4 iso-8859-4 iso-ir-110 iso8859-4 iso88594 iso_8859-4 iso_8859-4:1988 l4 latin4',
    'ISO-8859-5': 'csisolatincyrillic cyrillic iso-8859-5 iso-ir-144 iso8859-5 iso88595 iso_8859-5 iso_8859-5:1988',
    'ISO-8859-6': 'arabic asmo-708 csiso88596e csiso88596i csisolatinarabic ecma-114 iso-8859-6 iso-8859-6-e iso-8859-6-i '
      + 'iso-ir-127 iso8859-6 iso88596 iso_8859-6 iso_8859-6:1987',
    'ISO-8859-7': 'csisolatingreek ecma-118 elot_928 greek greek8 iso-8859-7 iso-ir-126 iso8859-7 iso88597 iso_8859-7 '
      + 'iso_8859-7:1987 sun_eu_greek',
    'ISO-8859-8': 'csiso88598e csisolatinhebrew hebrew iso-8859-8 iso-8859-8-e iso-ir-138 iso8859-8 iso88598 iso_8859-8 '
      + 'iso_8859-8:1988 visual',
    'ISO-8859-8-I': 'csiso88598i iso-8859-8-i logical',
    'ISO-8859-10': 'csisolatin6 iso-8859-10 iso-ir-157 iso8859-10 iso885910 l6 latin6',
    'ISO-8859-13': 'iso-8859-13 iso8859-13 iso885913',
    'ISO-8859-14': 'iso-8859-14 iso8859-14 iso885914',
    'ISO-8859-15': 'csisolatin9 iso-8859-15 iso8859-15 iso885915 iso_8859-15 l9',
    'ISO-8859-16': 'iso-8859-16',
    'KOI8-R': 'cskoi8r koi koi8 koi8-r koi8_r',
    'KOI8-U': 'koi8-ru koi8-u',
    macintosh: 'csmacintosh mac macintosh x-mac-roman',
    'windows-874': 'dos-874 iso-8859-11 iso8859-11 iso885911 tis-620 windows-874',
    'windows-1250': 'cp1250 windows-1250 x-cp1250',
    'windows-1251': 'cp1251 windows-1251 x-cp1251',
    'windows-1252': 'ansi_x3.4-1968 ascii cp1252 cp819 csisolatin1 ibm819 iso-8859-1 iso-ir-100 iso8859-1 iso88591 iso_8859-1 '
      + 'iso_8859-1:1987 l1 latin1 us-ascii windows-1252 x-cp1252',
    'windows-1253': 'cp1253 windows-1253 x-cp1253',
    'windows-1254': 'cp1254 csisolatin5 iso-8859-9 iso-ir-148 iso8859-9 iso88599 iso_8859-9 iso_8859-9:1989 l5 latin5 '
      + 'windows-1254 x-cp1254',
    'windows-1255': 'cp1255 windows-1255 x-cp1255',
    'windows-1256': 'cp1256 windows-1256 x-cp1256',
    'windows-1257': 'cp1257 windows-1257 x-cp1257',
    'windows-1258': 'cp1258 windows-1258 x-cp1258',
    'x-mac-cyrillic': 'x-mac-cyrillic x-mac-ukrainian',
    GBK: 'chinese csgb2312 csiso58gb231280 gb2312 gb_2312 gb_2312-80 gbk iso-ir-58 x-gbk',
    gb18030: 'gb18030',
    Big5: 'big5 big5-hkscs cn-big5 csbig5 x-x-big5',
    'EUC-JP': 'cseucpkdfmtjapanese euc-jp x-euc-jp',
    'ISO-2022-JP': 'csiso2022jp iso-2022-jp',
    Shift_JIS: 'csshiftjis ms932 ms_kanji shift-jis shift_jis sjis windows-31j x-sjis',
    'EUC-KR': 'cseuckr csksc56011987 euc-kr iso-ir-149 korean ks_c_5601-1987 ks_c_5601-1989 ksc5601 ksc_5601 windows-949',
    replacement: 'csiso2022kr hz-gb-2312 iso-2022-cn iso-2022-cn-ext iso-2022-kr replacement',
    'UTF-16BE': 'unicodefffe utf-16be',
    'UTF-16LE': 'csunicode iso-10646-ucs-2 ucs-2 unicode unicodefeff utf-16 utf-16le',
    'x-user-defined': 'x-user-defined',
  };
  const encodingOfLabel = new Map();
  for (const [name, labels] of Object.entries(ENCODINGS)) for (const label of labels.split(' ')) encodingOfLabel.set(label, name);
  // The Encoding Standard's "get an encoding": the label without ASCII whitespace around it, in ASCII lowercase.
  const getEncoding = (label) =>
    encodingOfLabel.get(stripEnds(String(label), /[\t\n\f\r ]/).replace(/[A-Z]+/g, (c) => c.toLowerCase())) ?? null;
  const SPACE = /[\t\n\f\r ]/;
  const lowerAscii = (c) => (c >= 'A' && c <= 'Z' ? c.toLowerCase() : c);
  // HTML's "algorithm for extracting a character encoding from a meta element" (a content attribute's charset=).
  function encodingFromContent(s) {
    let at = 0;
    for (;;) {
      const found = s.slice(at).search(/charset/i);
      if (found < 0) return null;
      at += found + 7;
      while (at < s.length && SPACE.test(s[at])) at++;
      if (s[at] !== '=') continue;
      at++;
      while (at < s.length && SPACE.test(s[at])) at++;
      if (at >= s.length) return null;
      const q = s[at];
      if (q === '"' || q === "'") {
        const end = s.indexOf(q, at + 1);
        return end < 0 ? null : getEncoding(s.slice(at + 1, end));
      }
      let end = at;
      while (end < s.length && !SPACE.test(s[end]) && s[end] !== ';') end++;
      return getEncoding(s.slice(at, end));
    }
  }
  // HTML's "prescan a byte stream to determine its encoding" on a page's first 1024 characters (what a meta element
  // declares; null when nothing does): the encoding a page fetched as bytes would be decoded with.
  function prescanEncoding(text) {
    const s = String(text).slice(0, 1024);
    let at = 0;
    // HTML's "get an attribute": [name, value] (both lowercased), or null at the tag's end.
    const attribute = () => {
      while (at < s.length && (SPACE.test(s[at]) || s[at] === '/')) at++;
      if (at >= s.length || s[at] === '>') return null;
      let name = '', value = '';
      for (;;) {
        if (at >= s.length) return [name, value];
        const c = s[at];
        if (c === '=' && name !== '') { at++; break; }
        if (SPACE.test(c)) {
          while (at < s.length && SPACE.test(s[at])) at++;
          if (s[at] !== '=') return [name, value];
          at++;
          break;
        }
        if (c === '/' || c === '>') return [name, value];
        name += lowerAscii(c);
        at++;
      }
      while (at < s.length && SPACE.test(s[at])) at++;
      if (at >= s.length) return [name, value];
      const q = s[at];
      if (q === '"' || q === "'") {
        at++;
        while (at < s.length && s[at] !== q) value += lowerAscii(s[at++]);
        at++;
        return [name, value];
      }
      if (q === '>') return [name, value];
      while (at < s.length && !SPACE.test(s[at]) && s[at] !== '>') value += lowerAscii(s[at++]);
      return [name, value];
    };
    while (at < s.length) {
      if (s.startsWith('<!--', at)) {
        const end = s.indexOf('-->', at + 2);
        if (end < 0) return null;
        at = end + 3;
      } else if (/^<meta[\t\n\f\r /]/i.test(s.slice(at, at + 6))) {
        at += 5;
        const seen = new Set();
        let gotPragma = false, needPragma = null, charset = null;
        for (let a = attribute(); a; a = attribute()) {
          const [name, value] = a;
          if (seen.has(name)) continue;
          seen.add(name);
          if (name === 'http-equiv') {
            if (value === 'content-type') gotPragma = true;
          } else if (name === 'content') {
            const found = charset === null ? encodingFromContent(value) : null;
            if (found !== null) { charset = found; needPragma = true; }
          } else if (name === 'charset') {
            charset = getEncoding(value);
            needPragma = false;
          }
        }
        if (needPragma === null || (needPragma && !gotPragma) || charset === null) continue;
        if (charset === 'UTF-16BE' || charset === 'UTF-16LE') return 'UTF-8';
        if (charset === 'x-user-defined') return 'windows-1252';
        return charset;
      } else if (/^<\/?[a-zA-Z]/.test(s.slice(at, at + 3))) {
        while (at < s.length && !SPACE.test(s[at]) && s[at] !== '>') at++;
        while (attribute());
      } else if (s.startsWith('<!', at) || s.startsWith('</', at) || s.startsWith('<?', at)) {
        const end = s.indexOf('>', at + 2);
        if (end < 0) return null;
        at = end + 1;
      } else at++;
    }
    return null;
  }

  // asLocal: qn is a local name as it is (createElement: "f:oo" has no prefix), else a qualified name (createElementNS).
  let createElementFor = (doc, ns, qn, is, asLocal = false) => N.createElement(doc, ns, qn, asLocal);
  let readyState = 'loading';
  let currentScript = null;

  class Document extends Node {
    constructor() {
      allowConstruct++;
      try { super(); } finally { allowConstruct--; }
      bind(this, newDocument('xml', 'application/xml', 'about:blank', true));
      documents.get(this[ID]).flavor = 'plain';
    }
    get implementation() {
      let impl = implementations.get(this[ID]);
      if (!impl) {
        impl = Object.create(DOMImplementation.prototype);
        implementationOwner.set(impl, this[ID]);
        implementations.set(this[ID], impl);
      }
      return impl;
    }
    get URL() { return documentURL(this[ID]); }
    get documentURI() { return documentURL(this[ID]); }
    get compatMode() { return N.quirks(this[ID]) === 1 ? 'BackCompat' : 'CSS1Compat'; }
    // What its page declared (a page parsed from its text: prescanEncoding), UTF-8 otherwise.
    get characterSet() { return documents.get(this[ID])?.encoding ?? 'UTF-8'; }
    get charset() { return documents.get(this[ID])?.encoding ?? 'UTF-8'; }
    get inputEncoding() { return documents.get(this[ID])?.encoding ?? 'UTF-8'; }
    get contentType() { return documents.get(this[ID])?.type ?? 'application/xml'; }
    get doctype() { for (let c = N.first(this[ID]); c; c = N.next(c)) if (N.kind(c) === 10) return wrap(c); return null; }
    get documentElement() { return wrap(documentElementOf(this[ID])); }
    // SVG's: the document element when it is an svg element.
    get rootElement() { const e = documentElementOf(this[ID]); return e && N.ns(e) === 2 && localNameOf(e) === 'svg' ? wrap(e) : null; }
    getElementById(elementId) {
      elementId = String(elementId);
      if (elementId === '') return null;
      return wrap(N.elements(this[ID], 3, elementId)[0] || 0);
    }
    createElement(localName, options) {
      localName = String(localName);
      if (!validElementName(localName)) throw fail('InvalidCharacterError', `'${localName}' is not a valid element name.`);
      const doc = this[ID];
      const d = documents.get(doc);
      if (d?.kind !== 'xml') localName = asciiLower(localName);
      const is = typeof options === 'string' ? options : options && options.is !== undefined ? String(options.is) : null;
      const ns = d?.kind !== 'xml' || d?.type === 'application/xhtml+xml' ? HTML_NS : '';
      return wrap(createElementFor(doc, ns, localName, is, true));
    }
    createElementNS(namespace, qualifiedName, options) {
      const { namespace: ns } = validateAndExtract(namespace, qualifiedName, true);
      const is = typeof options === 'string' ? options : options && options.is !== undefined ? String(options.is) : null;
      return wrap(createElementFor(this[ID], ns ?? '', String(qualifiedName), is));
    }
    createDocumentFragment() { return wrap(N.createFragment(this[ID])); }
    createTextNode(data) { return wrap(N.createText(this[ID], 3, String(data))); }
    createCDATASection(data) {
      if (documents.get(this[ID])?.kind === 'html') throw fail('NotSupportedError', 'CDATA sections are for XML documents.');
      data = String(data);
      if (data.includes(']]>')) throw fail('InvalidCharacterError', "The data contains ']]>'.");
      return wrap(N.createText(this[ID], 4, data));
    }
    createComment(data) { return wrap(N.createText(this[ID], 8, String(data))); }
    createProcessingInstruction(target, data) {
      target = String(target);
      data = String(data);
      // XML's Name: astral code points up to U+EFFFF only (U+F0000 and above start with a surrogate from U+DB80).
      if (!NAME.test(target) || loneSurrogate(target) || /[\uDB80-\uDBFF]/.test(target)) throw fail('InvalidCharacterError', `'${target}' is not a valid target.`);
      if (data.includes('?>')) throw fail('InvalidCharacterError', "The data contains '?>'.");
      return wrap(N.createText(this[ID], 7, data, target));
    }
    importNode(node, options) {
      const deep = typeof options === 'boolean' ? options : !!(options && options.deep !== undefined ? options.deep : false);
      if (node instanceof Attr) {
        const s = attrState.get(node);
        return makeAttr(0, s.ns, s.prefix, s.local, node.value, this[ID]);
      }
      requireNode(node, 'importNode');
      const id = idOf(node);
      if (N.kind(id) === 9 || shadowRoots.has(id)) throw fail('NotSupportedError', 'Documents and shadow roots cannot be imported.');
      return wrap(cloneId(id, deep, this[ID]));
    }
    adoptNode(node) {
      if (node instanceof Attr) {
        const s = attrState.get(node);
        if (s.element) wrap(s.element).removeAttributeNode(node);
        s.document = this[ID];
        return node;
      }
      requireNode(node, 'adoptNode');
      const id = idOf(node);
      if (N.kind(id) === 9) throw fail('NotSupportedError', 'A document cannot be adopted.');
      if (shadowRoots.has(id)) throw fail('HierarchyRequestError', 'A shadow root cannot be adopted.');
      leaveFirst(id);
      if (N.parent(id)) removeNode(id);
      adoptInto(id, this[ID]);
      return node;
    }
    createAttribute(localName) {
      localName = String(localName);
      if (!validAttributeName(localName)) throw fail('InvalidCharacterError', `'${localName}' is not a valid attribute name.`);
      if (documents.get(this[ID])?.kind !== 'xml') localName = asciiLower(localName);
      return makeAttr(0, null, null, localName, '', this[ID]);
    }
    createAttributeNS(namespace, qualifiedName) {
      const { namespace: ns, prefix, local } = validateAndExtract(namespace, qualifiedName, false);
      return makeAttr(0, ns, prefix, local, '', this[ID]);
    }
    createEvent(interfaceName) { return createLegacyEvent(String(interfaceName)); }
    createRange() { return makeRange(this[ID]); }
    createNodeIterator(root, whatToShow = 0xffffffff, filter = null) {
      requireNode(root, 'createNodeIterator');
      return makeIterator(root, whatToShow >>> 0, filter);
    }
    createTreeWalker(root, whatToShow = 0xffffffff, filter = null) {
      requireNode(root, 'createTreeWalker');
      return makeWalker(root, whatToShow >>> 0, filter);
    }
    // HTML's Document.
    get location() { return this[ID] === N.main() ? G.location : null; }
    set location(v) { if (this[ID] === N.main()) G.location.href = v; }
    get domain() { try { return new URL(documentURL(this[ID])).hostname; } catch { return ''; } }
    set domain(v) { void v; }
    // (A page's own, as its host said it; a document made in a page, an iframe's, is told of that page.)
    get referrer() {
      if (this[ID] === N.main()) return realmParent ? referrerWithin(realmParent, documentURL(this[ID])) : pageReferrer;
      return isFrameDocument(this[ID]) ? referrerWithin(G, documentURL(this[ID])) : '';
    }
    get cookie() { return this[ID] === N.main() ? documentCookie() : ''; }
    set cookie(v) { if (this[ID] === N.main()) setDocumentCookie(String(v)); }
    get lastModified() {
      const d = new Date();
      const p = (n) => String(n).padStart(2, '0');
      return `${p(d.getMonth() + 1)}/${p(d.getDate())}/${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
    }
    get readyState() { return this[ID] === N.main() ? readyState : 'complete'; }
    get title() { return titleOf(this[ID]); }
    set title(v) {
      const doc = this[ID];
      const root = documentElementOf(doc);
      if (!root) return;
      let t = N.elements(doc, 1, 'title').find((e) => N.ns(e) === 1);
      if (!t) {
        const head = headOf(doc);
        if (!head) return;
        t = N.createElement(doc, HTML_NS, 'title');
        preInsert(t, head, 0);
      }
      wrap(t).textContent = v;
      if (doc === N.main()) reportTitle();
    }
    get dir() { const h = documentElementOf(this[ID]); return h && isHtml(h, 'html') ? wrap(h).dir : ''; }
    set dir(v) { const h = documentElementOf(this[ID]); if (h && isHtml(h, 'html')) wrap(h).dir = v; }
    get body() { return wrap(bodyOf(this[ID])); }
    set body(v) {
      const doc = this[ID];
      const id = idOf(v);
      if (!id || !(isHtml(id, 'body') || isHtml(id, 'frameset'))) throw fail('HierarchyRequestError', 'The body must be a body or frameset element.');
      const old = bodyOf(doc);
      if (old === id) return;
      if (old) { replaceChildId(old, id, N.parent(old)); return; }
      const root = documentElementOf(doc);
      if (!root) throw fail('HierarchyRequestError', 'The document has no element.');
      preInsert(id, root, 0);
    }
    get head() { return wrap(headOf(this[ID])); }
    get images() { return byTag(this[ID], 'img'); }
    get embeds() { return byTag(this[ID], 'embed'); }
    get plugins() { return byTag(this[ID], 'embed'); }
    get scripts() { return byTag(this[ID], 'script'); }
    get forms() { return byTag(this[ID], 'form'); }
    get links() {
      const doc = this[ID];
      return cachedCollection(doc, '\u0004links', () => liveList(HTMLCollection.prototype, () =>
        N.elements(doc, 0, '').filter((e) => (isHtml(e, 'a') || isHtml(e, 'area')) && N.getAttr(e, 'href') !== null)));
    }
    get anchors() {
      const doc = this[ID];
      return cachedCollection(doc, '\u0004anchors', () => liveList(HTMLCollection.prototype, () =>
        N.elements(doc, 1, 'a').filter((e) => N.ns(e) === 1 && N.getAttr(e, 'name') !== null)));
    }
    get applets() { return liveList(HTMLCollection.prototype, () => []); }
    get all() { return allCollection(this[ID]); }
    getElementsByName(name) {
      const doc = this[ID];
      name = String(name);
      return cachedCollection(doc, '\u0005' + name, () => liveList(NodeList.prototype, () =>
        N.elements(doc, 0, '').filter((e) => N.ns(e) === 1 && N.getAttr(e, 'name') === name)));
    }
    get currentScript() { return this[ID] === N.main() ? currentScript : null; }
    open() {
      if (documents.get(this[ID])?.kind === 'xml') throw fail('InvalidStateError', 'open() is for HTML documents.');
      writerOf(this[ID])?.open();
      return this;
    }
    close() { writerOf(this[ID])?.close(); }
    write(...text) { documentWrite(this[ID], text.join('')); }
    writeln(...text) { documentWrite(this[ID], text.join('') + '\n'); }
    get defaultView() { return this[ID] === N.main() ? G : null; }
    hasFocus() { return pageFocus && this[ID] === N.main(); }
    get activeElement() {
      if (focused && N.owner(focused) === this[ID]) return retargetedActive(this[ID]) || wrap(bodyOf(this[ID]) || documentElementOf(this[ID]));
      return wrap(bodyOf(this[ID]) || documentElementOf(this[ID]));
    }
    get designMode() { return documents.get(this[ID])?.designMode ? 'on' : 'off'; }
    set designMode(v) { const d = documents.get(this[ID]); if (d) d.designMode = asciiLower(String(v)) === 'on'; }
    // The clipboard's commands (copy, cut, paste: their events and the host's clipboard, 09-host.js) and those of a text
    // being edited (a control's, an editing host's: 0897-editing.js); no others.
    execCommand(command, showUI, value) { void showUI; return execClipboard(asciiLower(String(command)), value); }
    queryCommandEnabled(command) { return this.queryCommandSupported(command) && formatState(asciiLower(String(command))) !== null; }
    queryCommandState(command) { return !!formatState(asciiLower(String(command))); }
    queryCommandSupported(command) { return ['copy', 'cut', 'paste', 'selectall', 'inserttext', 'delete', 'forwarddelete', 'insertparagraph', 'insertlinebreak', 'undo', 'redo', 'bold', 'italic', 'underline'].includes(asciiLower(String(command))); }
    queryCommandValue(command) { const state = formatState(asciiLower(String(command))); return state === undefined || state === null ? '' : String(state); }
    get visibilityState() { return pageHidden ? 'hidden' : 'visible'; }
    get hidden() { return pageHidden; }
    get styleSheets() { return styleSheetsOf(this[ID]); }
    get adoptedStyleSheets() { const d = documents.get(this[ID]); return d ? adoptedSheetsOf(this[ID], d) : []; }
    set adoptedStyleSheets(v) { const d = documents.get(this[ID]); if (d) adoptSheets(this[ID], d, v); }
    get fonts() { return fontFaceSetOf(this[ID]); }
    get scrollingElement() { return wrap(documents.get(this[ID])?.kind === 'xml' ? 0 : N.quirks(this[ID]) === 1 ? bodyOf(this[ID]) : documentElementOf(this[ID])); }
    get pointerLockElement() { return pointerLockElementOf(this); }
    get pictureInPictureElement() { return null; }
    exitPointerLock() { exitPointerLockOf(this[ID]); }
    elementFromPoint(x, y) {
      forceLayout();
      const h = hostCall('hit', JSON.stringify([+x, +y]));
      const n = h ? pointerTarget(N.byHostId(+h)) : 0;
      if (n) return wrap(n);
      // (On nothing in its window: the page itself, Edge 159.)
      return +x >= 0 && +y >= 0 && +x < G.innerWidth && +y < G.innerHeight && this[ID] === mainDocument ? this.documentElement : null;
    }
    elementsFromPoint(x, y) {
      const e = this.elementFromPoint(x, y);
      const out = [];
      for (let n = e && e[ID]; n && N.kind(n) === 1; n = N.parent(n)) if (n === pointerTarget(n)) out.push(wrap(n));
      return out;
    }
    caretPositionFromPoint(x, y) {
      const p = caretAt(x, y);
      return p ? caretPosition(p) : null;
    }
    caretRangeFromPoint(x, y) {
      const p = caretAt(x, y);
      if (!p) return null;
      const r = this.createRange();
      r.setStart(wrap(p.node), p.offset);
      r.collapse(true);
      return r;
    }
    getSelection() { return this[ID] === N.main() ? getSelection() : null; }
    getAnimations() { return animationsOf(this[ID], false, true); }
    get timeline() { return documentTimeline(this[ID]); }
    startViewTransition(callbackOptions = undefined) { return startViewTransition(callbackOptions); }
    get activeViewTransition() { return activeTransition && this[ID] === N.main() ? activeTransition.transition : null; }
    get onreadystatechange() { return handlerOf(this, 'readystatechange'); }
    set onreadystatechange(v) { setHandler(this, 'readystatechange', v); }
    get onvisibilitychange() { return handlerOf(this, 'visibilitychange'); }
    set onvisibilitychange(v) { setHandler(this, 'visibilitychange', v); }
  }
  mixin(Document, ParentNodeMixin);
  {
    const u = Object.create(null);
    for (const n of ['prepend', 'append', 'replaceChildren', 'fullscreen']) u[n] = true;
    Object.defineProperty(Document.prototype, Symbol.unscopables, { value: u, configurable: true });
  }
  let pageHidden = false;
  const byTag = (doc, tag) => cachedCollection(doc, '\u0004tag:' + tag, () => liveList(HTMLCollection.prototype, () => N.elements(doc, 1, tag).filter((e) => N.ns(e) === 1), elementsMoved));
  class HTMLDocument extends Document {}
  class XMLDocument extends Document {
    load() { return false; }
  }
  function documentPrototype(id) {
    if (id === N.main()) return HTMLDocument.prototype;
    const d = documents.get(id);
    return d && d.kind === 'html' ? HTMLDocument.prototype : d && d.flavor === 'plain' ? Document.prototype : XMLDocument.prototype;
  }
  // document.all: an HTMLAllCollection (not falsy here: QuickJS has no [[IsHTMLDDA]]).
  function allCollection(doc) {
    return cachedCollection(doc, '\u0004all', () => liveList(HTMLCollection.prototype, () => N.elements(doc, 0, ''), elementsMoved));
  }
  // document.write while the page is read: the markup goes in after the running script; later, it replaces nothing.
  let documentWrite = (_doc, _text) => {}; // (09-host.js gives it its body.)
  class DOMImplementation {
    constructor() { throw new TypeError('Illegal constructor'); }
    createDocumentType(qualifiedName, publicId, systemId) {
      qualifiedName = String(qualifiedName);
      if (/[\t\n\f\r >\0]/.test(qualifiedName)) throw fail('InvalidCharacterError', `'${qualifiedName}' is not a valid doctype name.`);
      return wrap(N.createDoctype(implementationOwner.get(this), qualifiedName, String(publicId), String(systemId)));
    }
    createDocument(namespace, qualifiedName, doctype = null) {
      if (arguments.length < 2) throw new TypeError("Failed to execute 'createDocument': 2 arguments required.");
      if (doctype !== null && doctype !== undefined && !(doctype instanceof DocumentType)) throw new TypeError("Failed to execute 'createDocument': parameter 3 is not of type 'DocumentType'.");
      namespace = namespace === undefined || namespace === null || namespace === '' ? null : String(namespace);
      const type = namespace === HTML_NS ? 'application/xhtml+xml' : namespace === SVG_NS ? 'image/svg+xml' : 'application/xml';
      const doc = newDocument('xml', type, 'about:blank', true);
      let element = 0;
      qualifiedName = qualifiedName === null ? '' : String(qualifiedName);
      if (qualifiedName !== '') {
        validateAndExtract(namespace, qualifiedName, true);
        element = N.createElement(doc, namespace ?? '', qualifiedName);
      }
      if (doctype) insertNode(idOf(doctype), doc, 0, true);
      if (element) insertNode(element, doc, 0, true);
      return wrap(doc);
    }
    createHTMLDocument(title) {
      const doc = newDocument('html', 'text/html', 'about:blank', true);
      N.insert(doc, N.createDoctype(doc, 'html', '', ''), 0);
      const html = N.createElement(doc, HTML_NS, 'html');
      N.insert(doc, html, 0);
      const head = N.createElement(doc, HTML_NS, 'head');
      N.insert(html, head, 0);
      if (title !== undefined) {
        const t = N.createElement(doc, HTML_NS, 'title');
        N.insert(head, t, 0);
        N.insert(t, N.createText(doc, 3, String(title)), 0);
      }
      N.insert(html, N.createElement(doc, HTML_NS, 'body'), 0);
      return wrap(doc);
    }
    hasFeature() { return true; }
  }
  const implementations = new Map();
  const implementationOwner = new WeakMap();

  // ---- DOMParser and XMLSerializer. ----

  // A parser's documents take the URL of its own realm's document, as it is when it parses (whichever realm's method runs).
  const parserURLs = shared.parserURLs || (shared.parserURLs = new WeakMap());
  class DOMParser {
    constructor() { parserURLs.set(this, () => documentURL(currentDocumentId())); }
    parseFromString(string, type) {
      const urlOf = parserURLs.get(this);
      if (!urlOf) throw new TypeError('Illegal invocation.');
      string = String(string);
      type = String(type);
      const url = urlOf();
      if (type === 'text/html') {
        const doc = newDocument('html', 'text/html', url, true);
        N.parseDocument(doc, string, 1);
        for (const s of N.elements(doc, 1, 'script')) alreadyStarted.add(s);
        return wrap(doc);
      }
      if (!['text/xml', 'application/xml', 'application/xhtml+xml', 'image/svg+xml'].includes(type))
        throw new TypeError(`'${type}' is not a supported type.`);
      const doc = newDocument('xml', type, url, true);
      documents.get(doc).flavor = 'plain';
      parseXml(doc, string);
      return wrap(doc);
    }
  }

  // An XML parser for DOMParser (namespaces, CDATA, comments, processing instructions, the five entities and character
  // references); a not well-formed document becomes a parsererror element, as browsers do.
  function parseXml(doc, text) {
    const XML_ENTITIES = { lt: '<', gt: '>', amp: '&', quot: '"', apos: "'" };
    let i = 0;
    const n = text.length;
    const error = (message) => { throw new SyntaxError(message); };
    const decode = (s) => s.replace(/&(#x[0-9a-fA-F]+|#\d+|[A-Za-z_][\w.-]*);/g, (m, e) => {
      if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' ? Number.parseInt(e.slice(2), 16) : Number.parseInt(e.slice(1), 10));
      if (e in XML_ENTITIES) return XML_ENTITIES[e];
      error(`Undefined entity '${e}'.`);
      return m;
    });
    const stack = [{ id: doc, ns: new Map([['xml', XML_NS], ['xmlns', XMLNS_NS]]) }];
    const top = () => stack[stack.length - 1];
    try {
      if (text.startsWith('﻿')) i = 1;
      while (i < n) {
        if (text.startsWith('<?', i)) {
          const end = text.indexOf('?>', i);
          if (end < 0) error('Unterminated processing instruction.');
          const body = text.slice(i + 2, end);
          i = end + 2;
          const target = /^[^\s?]+/.exec(body)?.[0];
          if (!target) error('Bad processing instruction.');
          if (target.toLowerCase() === 'xml') continue;
          N.insert(top().id, N.createText(doc, 7, body.slice(target.length).trimStart(), target), 0);
        } else if (text.startsWith('<!--', i)) {
          const end = text.indexOf('-->', i + 4);
          if (end < 0) error('Unterminated comment.');
          N.insert(top().id, N.createText(doc, 8, text.slice(i + 4, end)), 0);
          i = end + 3;
        } else if (text.startsWith('<![CDATA[', i)) {
          const end = text.indexOf(']]>', i);
          if (end < 0 || stack.length === 1) error('Bad CDATA section.');
          N.insert(top().id, N.createText(doc, 4, text.slice(i + 9, end)), 0);
          i = end + 3;
        } else if (text.startsWith('<!DOCTYPE', i)) {
          let depth = 0, j = i;
          for (; j < n; j++) {
            if (text[j] === '[') depth++;
            else if (text[j] === ']') depth--;
            else if (text[j] === '>' && depth <= 0) break;
          }
          const m = /^<!DOCTYPE\s+([^\s>[]+)(?:\s+(?:PUBLIC\s+(["'])(.*?)\2\s+(["'])(.*?)\4|SYSTEM\s+(["'])(.*?)\6))?/.exec(text.slice(i, j + 1));
          if (m) N.insert(doc, N.createDoctype(doc, m[1], m[3] || '', m[5] || m[7] || ''), 0);
          i = j + 1;
        } else if (text.startsWith('</', i)) {
          const end = text.indexOf('>', i);
          const name = text.slice(i + 2, end).trim();
          const open = top();
          if (stack.length === 1 || open.name !== name) error(`Mismatched end tag '${name}'.`);
          stack.pop();
          i = end + 1;
        } else if (text[i] === '<') {
          const m = /^<([^\s/>]+)/.exec(text.slice(i, i + 256));
          if (!m) error('Bad tag.');
          const name = m[1];
          i += m[0].length;
          const attrs = [];
          for (;;) {
            const s = /^\s*/.exec(text.slice(i, i + 64))[0];
            i += s.length;
            if (text[i] === '>' || text.startsWith('/>', i)) break;
            const a = /^([^\s=/>]+)\s*=\s*(["'])/.exec(text.slice(i, i + 512));
            if (!a || !s) error('Bad attribute.');
            const end = text.indexOf(a[2], i + a[0].length);
            if (end < 0) error('Unterminated attribute value.');
            const raw = text.slice(i + a[0].length, end);
            if (raw.includes('<')) error('A < in an attribute value.');
            if (attrs.some((x) => x[0] === a[1])) error(`Duplicate attribute '${a[1]}'.`);
            if (/^:|:$|:.*:/.test(a[1])) error(`'${a[1]}' is not a qualified name.`);
            attrs.push([a[1], decode(raw).replace(/[\t\n\r]/g, ' ')]);
            i = end + 1;
          }
          const selfClosing = text.startsWith('/>', i);
          i += selfClosing ? 2 : 1;
          const scope = new Map(top().ns);
          for (const [k, v] of attrs) {
            if (k === 'xmlns') scope.set('', v);
            else if (k.startsWith('xmlns:')) scope.set(k.slice(6), v);
          }
          const colon = name.indexOf(':');
          const prefix = colon < 0 ? '' : name.slice(0, colon);
          const ns = scope.get(prefix) ?? (prefix ? error(`Unbound prefix '${prefix}'.`) : '');
          if (stack.length === 1 && documentElementOf(doc)) error('More than one root element.');
          const e = N.createElement(doc, ns || '', name);
          for (const [k, v] of attrs) {
            const c = k.indexOf(':');
            if (k === 'xmlns' || k.startsWith('xmlns:')) N.setAttrNS(e, XMLNS_NS, k, v);
            else if (c < 0) N.setAttrNS(e, '', k, v);
            else {
              const p = k.slice(0, c);
              const uri = scope.get(p);
              if (uri === undefined) error(`Unbound prefix '${p}'.`);
              N.setAttrNS(e, uri, k, v);
            }
          }
          N.insert(top().id, e, 0);
          if (!selfClosing) stack.push({ id: e, ns: scope, name });
        } else {
          const end = text.indexOf('<', i);
          const raw = text.slice(i, end < 0 ? n : end);
          i = end < 0 ? n : end;
          if (stack.length === 1) {
            if (raw.trim()) error('Text outside the root element.');
            continue;
          }
          if (raw.includes(']]>')) error("']]>' in text.");
          N.insert(top().id, N.createText(doc, 3, decode(raw)), 0);
        }
      }
      if (stack.length > 1) error('Unclosed element.');
      if (!documentElementOf(doc)) error('No root element.');
    } catch (e) {
      if (!(e instanceof SyntaxError)) throw e;
      const keep = e.message === 'No root element.';
      if (!keep) for (const c of childIds(doc)) N.remove(c);
      const pe = N.createElement(doc, 'http://www.mozilla.org/newlayout/xml/parsererror.xml', 'parsererror'); // NOSONAR: a namespace name (Gecko's parsererror), never fetched
      N.insert(pe, N.createText(doc, 3, 'XML Parsing Error: ' + e.message), 0);
      N.insert(doc, pe, 0);
    }
    // XML scripting support disabled: its scripts never run, wherever they go, those whose name has a prefix (`svg:script`)
    // among them.
    for (const e of N.elements(doc, 0, '')) if (isScriptElement(e)) alreadyStarted.add(e);
  }

  // The XML serialization algorithm (namespaces kept well-formed: prefixes recorded, generated when missing).
  class XMLSerializer {
    serializeToString(root) {
      if (root instanceof Attr) return '';
      requireNode(root, 'serializeToString');
      settleStyles();
      return serializeXml(idOf(root), true);
    }
  }
  const escapeXml = (s, attr) => {
    s = s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    return attr ? s.replace(/"/g, '&quot;').replace(/\t/g, '&#x9;').replace(/\n/g, '&#xA;').replace(/\r/g, '&#xD;') : s;
  };
  // DOM Parsing's XML serialization: a namespace prefix map (namespace -> prefixes) copied per element, the local
  // prefixes an element declares, generated prefixes ns1, ns2... where a namespace has none.
  function serializeXml(id, requireWellFormed) {
    void requireWellFormed;
    const VOID_HTML = new Set(['area', 'base', 'basefont', 'bgsound', 'br', 'col', 'embed', 'frame', 'hr', 'img', 'input', 'keygen', 'link',
      'meta', 'param', 'source', 'track', 'wbr']);
    const index = { value: 1 };
    const copy = (map) => new Map([...map].map(([k, v]) => [k, v.slice()]));
    const add = (map, prefix, ns) => { const list = map.get(ns); if (list) list.push(prefix); else map.set(ns, [prefix]); };
    const found = (map, ns, prefix) => (map.get(ns) || []).includes(prefix);
    const preferred = (map, prefix, ns) => {
      const list = map.get(ns);
      if (!list || !list.length) return null;
      return list.includes(prefix) ? prefix : list[list.length - 1];
    };
    const generate = (map, ns) => {
      const prefix = 'ns' + index.value++;
      add(map, prefix, ns);
      return prefix;
    };
    const attributesOf = (e) => {
      const out = [];
      for (let i = 0, n = N.attrCount(e); i < n; i++)
        out.push({ ns: N.attrAt(e, i, 0) || null, prefix: N.attrAt(e, i, 1) || null, local: N.attrAt(e, i, 2), value: N.attrAt(e, i, 3) });
      return out;
    };
    function recordNamespaces(attrs, map, locals) {
      let defaultValue = null;
      for (const at of attrs) {
        if (at.ns !== XMLNS_NS) continue;
        if (at.prefix === null) { defaultValue = at.value; continue; }
        const prefix = at.local;
        let ns = at.value;
        if (ns === XML_NS) continue;
        if (ns === '') ns = null;
        if (found(map, ns, prefix)) continue;
        add(map, prefix, ns);
        locals.set(prefix, ns ?? '');
      }
      return defaultValue;
    }
    function serializeAttributes(attrs, map, locals, ignoreDefault) {
      let out = '';
      for (const at of attrs) {
        let candidate = null;
        if (at.ns !== null) {
          candidate = preferred(map, at.prefix, at.ns);
          if (at.ns === XMLNS_NS) {
            if (at.value === XML_NS || (at.prefix === null && ignoreDefault) ||
                (at.prefix !== null && (!locals.has(at.local) || locals.get(at.local) !== at.value))) continue;
            if (at.prefix === 'xmlns') candidate = 'xmlns';
          } else if (candidate === null) {
            candidate = generate(map, at.ns);
            out += ` xmlns:${candidate}="${escapeXml(at.ns, true)}"`;
          }
        }
        out += ' ' + (candidate !== null ? candidate + ':' : '') + at.local + '="' + escapeXml(at.value, true) + '"';
      }
      return out;
    }
    let out = '';
    function element(node, contextNs, outerMap) {
      const map = copy(outerMap);
      const locals = new Map();
      const attrs = attributesOf(node);
      const localDefault = recordNamespaces(attrs, map, locals);
      let inheritedNs = contextNs;
      const ns = N.string(node, 2) || null;
      const local = localNameOf(node);
      let qname;
      let ignoreDefault = false;
      let declaration = '';
      if (inheritedNs === ns) {
        if (localDefault !== null) ignoreDefault = true;
        qname = ns === XML_NS ? 'xml:' + local : local;
      } else {
        let prefix = N.string(node, 1) || null;
        const candidate = preferred(map, prefix, ns);
        if (prefix === 'xmlns') {
          qname = local;
        }
        if (candidate !== null && prefix !== 'xmlns') {
          qname = candidate + ':' + local;
          if (localDefault !== null && localDefault !== XML_NS) inheritedNs = localDefault === '' ? null : localDefault;
        } else if (prefix !== null && prefix !== 'xmlns') {
          if (locals.has(prefix)) prefix = generate(map, ns);
          else add(map, prefix, ns);
          qname = prefix + ':' + local;
          declaration = ` xmlns:${prefix}="${escapeXml(ns ?? '', true)}"`;
          if (localDefault !== null) inheritedNs = localDefault === '' ? null : localDefault;
        } else if (localDefault === null || localDefault !== (ns ?? '')) {
          ignoreDefault = true;
          qname = local;
          inheritedNs = ns;
          declaration = ` xmlns="${escapeXml(ns ?? '', true)}"`;
        } else {
          qname = local;
          inheritedNs = ns;
        }
      }
      out += '<' + qname + declaration + serializeAttributes(attrs, map, locals, ignoreDefault);
      const content = ns === HTML_NS && local === 'template' ? N.templateContent(node) || node : node;
      const empty = !N.first(content);
      if (ns === HTML_NS && empty && VOID_HTML.has(local)) { out += ' />'; return; }
      if (ns !== HTML_NS && empty) { out += '/>'; return; }
      out += '>';
      for (let c = N.first(content); c; c = N.next(c)) walk(c, inheritedNs, map);
      out += '</' + qname + '>';
    }
    function walk(node, contextNs, map) {
      switch (N.kind(node)) {
        case 1: element(node, contextNs, map); return;
        case 9: case 11:
          for (let c = N.first(node); c; c = N.next(c)) walk(c, contextNs, map);
          return;
        case 10: {
          const pub = N.string(node, 7), sys = N.string(node, 8);
          out += '<!DOCTYPE ' + localNameOf(node);
          if (pub) out += ' PUBLIC "' + pub + '"';
          else if (sys) out += ' SYSTEM';
          if (sys) out += ' "' + sys + '"';
          out += '>';
          return;
        }
        case 3: out += escapeXml(N.string(node, 3), false); return;
        case 4: out += '<![CDATA[' + N.string(node, 3) + ']]>'; return;
        case 8: out += '<!--' + N.string(node, 3) + '-->'; return;
        case 7: out += '<?' + localNameOf(node) + ' ' + N.string(node, 3) + '?>'; return;
      }
    }
    walk(id, null, new Map([[XML_NS, ['xml']]]));
    return out;
  }

  // ---- Traversal: NodeFilter, NodeIterator, TreeWalker. ----

  const NodeFilter = { FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3, SHOW_ALL: 0xffffffff, SHOW_ELEMENT: 0x1, SHOW_ATTRIBUTE: 0x2,
    SHOW_TEXT: 0x4, SHOW_CDATA_SECTION: 0x8, SHOW_ENTITY_REFERENCE: 0x10, SHOW_ENTITY: 0x20, SHOW_PROCESSING_INSTRUCTION: 0x40,
    SHOW_COMMENT: 0x80, SHOW_DOCUMENT: 0x100, SHOW_DOCUMENT_TYPE: 0x200, SHOW_DOCUMENT_FRAGMENT: 0x400, SHOW_NOTATION: 0x800 };
  const traversal = new WeakMap();
  function filterNode(t, node) {
    if (t.active) throw fail('InvalidStateError', 'The filter is already running.');
    const kind = node instanceof Attr ? 2 : N.kind(idOf(node));
    if (!((1 << (kind - 1)) & t.whatToShow)) return 3;
    if (t.filter === null) return 1;
    t.active = true;
    try {
      const f = t.filter;
      const result = typeof f === 'function' ? f.call(undefined, node) : (() => {
        const accept = f.acceptNode;
        if (typeof accept !== 'function') throw new TypeError('The filter has no acceptNode function.');
        return accept.call(f, node);
      })();
      return Number(result) >>> 0 & 0xffff;
    } finally {
      t.active = false;
    }
  }
  class NodeIterator {
    constructor() { throw new TypeError('Illegal constructor'); }
    get root() { return traversal.get(this).root; }
    get referenceNode() { return traversal.get(this).reference; }
    get pointerBeforeReferenceNode() { return traversal.get(this).before; }
    get whatToShow() { return traversal.get(this).whatToShow; }
    get filter() { return traversal.get(this).filter; }
    nextNode() { return iterate(this, true); }
    previousNode() { return iterate(this, false); }
    detach() {}
  }
  function makeIterator(root, whatToShow, filter) {
    const it = Object.create(NodeIterator.prototype);
    traversal.set(it, { root, reference: root, before: true, whatToShow, filter, active: false });
    liveIterators.add(new WeakRef(it));
    return it;
  }
  const following = (id, root) => {
    if (N.first(id)) return N.first(id);
    for (let n = id; n && n !== root; n = N.parent(n)) if (N.next(n)) return N.next(n);
    return 0;
  };
  const preceding = (id, root) => {
    if (id === root) return 0;
    let p = N.prev(id);
    if (!p) return N.parent(id);
    while (N.last(p)) p = N.last(p);
    return p;
  };
  function iterate(it, forward) {
    const t = traversal.get(it);
    const root = idOf(t.root);
    let node = idOf(t.reference);
    let before = t.before;
    for (;;) {
      if (forward) {
        if (!before) {
          const next = following(node, root);
          if (!next) return null;
          node = next;
        } else before = false;
      } else if (before) {
        const prev = preceding(node, root);
        if (!prev) return null;
        node = prev;
      } else before = true;
      const result = filterNode(t, wrap(node));
      if (result === 1) break;
    }
    t.reference = wrap(node);
    t.before = before;
    return t.reference;
  }
  iteratorsRemoving = (removed) => {
    for (const ref of liveIterators) {
      const it = ref.deref();
      if (!it) { liveIterators.delete(ref); continue; }
      const t = traversal.get(it);
      const root = idOf(t.root);
      const reference = idOf(t.reference);
      if (!N.contains(removed, reference) || N.contains(removed, root)) continue;
      if (t.before) {
        let next = following(removed, root);
        // The first node following removed that is not one of its descendants.
        let n = removed;
        next = 0;
        for (; n && n !== root; n = N.parent(n)) if (N.next(n)) { next = N.next(n); break; }
        if (next) { t.reference = wrap(next); continue; }
        t.before = false;
      }
      let p = N.prev(removed);
      if (!p) t.reference = wrap(N.parent(removed));
      else {
        while (N.last(p)) p = N.last(p);
        t.reference = wrap(p);
      }
    }
  };
  class TreeWalker {
    constructor() { throw new TypeError('Illegal constructor'); }
    get root() { return traversal.get(this).root; }
    get whatToShow() { return traversal.get(this).whatToShow; }
    get filter() { return traversal.get(this).filter; }
    get currentNode() { return traversal.get(this).current; }
    set currentNode(node) { requireNode(node, 'currentNode'); traversal.get(this).current = node; }
    parentNode() {
      const t = traversal.get(this);
      const root = idOf(t.root);
      let node = idOf(t.current);
      while (node && node !== root) {
        node = N.parent(node);
        if (node && filterNode(t, wrap(node)) === 1) return (t.current = wrap(node));
      }
      return null;
    }
    firstChild() { return walkChildren(this, true); }
    lastChild() { return walkChildren(this, false); }
    nextSibling() { return walkSiblings(this, true); }
    previousSibling() { return walkSiblings(this, false); }
    previousNode() {
      const t = traversal.get(this);
      const root = idOf(t.root);
      let node = idOf(t.current);
      while (node !== root) {
        let sibling = N.prev(node);
        while (sibling) {
          node = sibling;
          let result = filterNode(t, wrap(node));
          while (result !== 2 && N.last(node)) {
            node = N.last(node);
            result = filterNode(t, wrap(node));
          }
          if (result === 1) return (t.current = wrap(node));
          sibling = N.prev(node);
        }
        if (node === root || !N.parent(node)) return null;
        node = N.parent(node);
        if (filterNode(t, wrap(node)) === 1) return (t.current = wrap(node));
      }
      return null;
    }
    nextNode() {
      const t = traversal.get(this);
      const root = idOf(t.root);
      let node = idOf(t.current);
      let result = 1;
      for (;;) {
        while (result !== 2 && N.first(node)) {
          node = N.first(node);
          result = filterNode(t, wrap(node));
          if (result === 1) return (t.current = wrap(node));
        }
        let sibling = 0;
        let temporary = node;
        while (temporary) {
          if (temporary === root) return null;
          sibling = N.next(temporary);
          if (sibling) { node = sibling; break; }
          temporary = N.parent(temporary);
        }
        if (!temporary) return null;
        result = filterNode(t, wrap(node));
        if (result === 1) return (t.current = wrap(node));
      }
    }
  }
  function makeWalker(root, whatToShow, filter) {
    const w = Object.create(TreeWalker.prototype);
    traversal.set(w, { root, current: root, whatToShow, filter, active: false });
    return w;
  }
  function walkChildren(walker, first) {
    const t = traversal.get(walker);
    const root = idOf(t.root);
    let node = first ? N.first(idOf(t.current)) : N.last(idOf(t.current));
    while (node) {
      const result = filterNode(t, wrap(node));
      if (result === 1) return (t.current = wrap(node));
      if (result === 3) {
        const child = first ? N.first(node) : N.last(node);
        if (child) { node = child; continue; }
      }
      while (node) {
        const sibling = first ? N.next(node) : N.prev(node);
        if (sibling) { node = sibling; break; }
        const parent = N.parent(node);
        if (!parent || parent === root || parent === idOf(t.current)) return null;
        node = parent;
      }
    }
    return null;
  }
  function walkSiblings(walker, next) {
    const t = traversal.get(walker);
    const root = idOf(t.root);
    let node = idOf(t.current);
    if (node === root) return null;
    for (;;) {
      let sibling = next ? N.next(node) : N.prev(node);
      while (sibling) {
        node = sibling;
        const result = filterNode(t, wrap(node));
        if (result === 1) return (t.current = wrap(node));
        sibling = next ? N.first(node) : N.last(node);
        if (result === 2 || !sibling) sibling = next ? N.next(node) : N.prev(node);
      }
      node = N.parent(node);
      if (!node || node === root) return null;
      if (filterNode(t, wrap(node)) === 1) return null;
    }
  }
