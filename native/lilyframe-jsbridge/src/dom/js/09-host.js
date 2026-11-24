  // ---- The page's globals, and the host's protocol (__lily_load, __lily_run, __lily_event, __lily_pump, __lily_next,
  // __lily_mutations, __lily_viewport). ----

  const mainDocument = N.main();
  shared.realms.set(mainDocument, makeWrapper);
  documents.set(mainDocument, { kind: 'html', type: 'text/html', url: 'about:blank' });
  const documentObject = wrap(mainDocument);

  // Records of what the host shows that the core does not record (a control's value, checkedness, selectedness).
  const hostRecords = [];
  function flushNative() {
    const t = N.takeRecords();
    if (t.length > 2) hostRecords.push(t.slice(1, -1));
  }
  hostProperty = (id, name, value) => {
    const h = N.hostId(id);
    if (h !== h || inDocument(id) !== mainDocument) return;
    flushNative();
    hostRecords.push(JSON.stringify({ o: 'prop', i: h, n: name, v: value }));
  };

  const globals = {
    window: G, self: G, frames: G, top: realmParent ? realmParent.top : G, parent: realmParent || G, opener: null, frameElement: null, closed: false,
    document: documentObject, location, history, navigator: navigatorObject, screen: screenObject, console: consoleObject,
    performance: performanceObject, crypto: cryptoObject, customElements: (() => { allowConstruct++; try { return new CustomElementRegistry(); } finally { allowConstruct--; } })(),
    localStorage: makeStorage('local'), sessionStorage: makeStorage('session'), CSS, visualViewport: null, isSecureContext: true,
    crossOriginIsolated: false, origin: undefined, clientInformation: navigatorObject, styleMedia: { type: 'screen', matchMedium: (q) => evaluateMedia(q) },
    setTimeout: (handler, delay, ...args) => addTimer(handler, delay, args, false),
    setInterval: (handler, delay, ...args) => addTimer(handler, delay, args, true),
    clearTimeout: clearTimer, clearInterval: clearTimer,
    requestAnimationFrame, cancelAnimationFrame,
    requestIdleCallback: (cb, options) => addTimer(() => cb({ didTimeout: false, timeRemaining: () => 10 }), options && options.timeout ? Math.min(1, options.timeout) : 1, [], false),
    cancelIdleCallback: clearTimer,
    structuredClone, postMessage, fetch, matchMedia, getComputedStyle, getSelection, reportError: (e) => reportException(e),
    alert: (m) => hostCall('console', ['info', 'alert: ' + (m === undefined ? '' : String(m))]),
    confirm: (m) => { hostCall('console', ['info', 'confirm: ' + (m === undefined ? '' : String(m))]); return false; },
    prompt: (m) => { hostCall('console', ['info', 'prompt: ' + (m === undefined ? '' : String(m))]); return null; },
    print() {}, stop() {}, focus() {}, blur() {}, close() {}, captureEvents() {}, releaseEvents() {},
    open: (url, target) => { hostCall('open', JSON.stringify({ url: url === undefined ? '' : new URL(String(url), documentBaseURL(mainDocument)).href, target: target ?? '_blank' })); return null; },
    scroll: (x, y) => scrollWindow(x, y, false), scrollTo: (x, y) => scrollWindow(x, y, false), scrollBy: (x, y) => scrollWindow(x, y, true),
    moveTo() {}, moveBy() {}, resizeTo() {}, resizeBy() {},
    EventTarget, Event, CustomEvent, UIEvent, MouseEvent, PointerEvent, KeyboardEvent, FocusEvent, ErrorEvent, PromiseRejectionEvent,
    MessageEvent, HashChangeEvent, PopStateEvent, StorageEvent, ProgressEvent, SubmitEvent, ToggleEvent, PageTransitionEvent,
    Node, Element, CharacterData, Text, CDATASection, Comment, ProcessingInstruction, DocumentType, DocumentFragment, ShadowRoot, Attr,
    Document, HTMLDocument, XMLDocument, DOMImplementation, NodeList, HTMLCollection, NamedNodeMap, DOMTokenList, DOMStringMap,
    HTMLElement, HTMLUnknownElement, HTMLFormControlsCollection, HTMLOptionsCollection, RadioNodeList, SVGElement, SVGGraphicsElement,
    SVGGeometryElement, MathMLElement, CSSStyleDeclaration, CSSStyleSheet, StyleSheet, CSSRule, MediaQueryList, Selection,
    DOMException, DOMRect, DOMRectReadOnly, DOMPoint, DOMPointReadOnly, DOMParser, XMLSerializer, NodeFilter, NodeIterator, TreeWalker,
    Range, StaticRange, AbstractRange,
    MutationObserver, MutationRecord, ResizeObserver, ResizeObserverEntry, IntersectionObserver, IntersectionObserverEntry, PerformanceObserver,
    AbortController, AbortSignal, MessageChannel, MessagePort, BroadcastChannel, CustomElementRegistry, Location, History, Storage,
    Sanitizer, Observable, Subscriber, URL, URLSearchParams, TextEncoder: TextEncoderImpl, TextDecoder: TextDecoderImpl, Blob, File, FileReader, FormData, ClipboardItem, Headers, Request,
    Response, XMLHttpRequest, XMLHttpRequestEventTarget, Image, Audio, Option, Window,
    ReadableStream, ReadableStreamDefaultReader, ReadableStreamBYOBReader, ReadableStreamDefaultController, ReadableByteStreamController,
    ReadableStreamBYOBRequest, WritableStream, WritableStreamDefaultWriter, WritableStreamDefaultController, TransformStream,
    TransformStreamDefaultController, CountQueuingStrategy, ByteLengthQueuingStrategy, TextEncoderStream, TextDecoderStream,
    WebKitMutationObserver: MutationObserver,
  };
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
  for (const name of Object.keys(G)) {
    const d = Object.getOwnPropertyDescriptor(G, name);
    if (d && d.enumerable && typeof d.value === 'function' && /^(HTML|SVG)|Event$/.test(name)) Object.defineProperty(G, name, { ...d, enumerable: false });
  }
  // Each interface's prototype says its name (Object.prototype.toString), as WebIDL's do.
  for (const name of Object.getOwnPropertyNames(G)) {
    if (!/^[A-Z]/.test(name)) continue;
    const C = Object.getOwnPropertyDescriptor(G, name)?.value;
    if (typeof C !== 'function' || !C.prototype || typeof C.prototype !== 'object') continue;
    if (Object.prototype.hasOwnProperty.call(C.prototype, Symbol.toStringTag)) continue;
    if (['Image', 'Audio', 'Option', 'Array', 'Object', 'Function', 'Error', 'Promise', 'Symbol', 'Boolean', 'Number', 'String',
      'Date', 'RegExp', 'Map', 'Set', 'WeakMap', 'WeakSet', 'Proxy', 'Reflect', 'BigInt', 'ArrayBuffer', 'DataView', 'WeakRef',
      'FinalizationRegistry', 'Iterator', 'AsyncIterator', 'SharedArrayBuffer', 'AggregateError', 'EvalError', 'RangeError',
      'ReferenceError', 'SyntaxError', 'TypeError', 'URIError', 'DOMException'].includes(name) || /Array$/.test(name)) continue;
    Object.defineProperty(C.prototype, Symbol.toStringTag, { value: name, configurable: true });
  }
  for (const [object, tag] of [[navigatorObject, 'Navigator'], [screenObject, 'Screen'], [cryptoObject, 'Crypto'], [performanceObject, 'Performance'],
    [consoleObject, 'console'], [CSS, 'CSS']]) {
    if (!Object.isFrozen(object)) Object.defineProperty(object, Symbol.toStringTag, { value: tag, configurable: true });
  }
  Object.defineProperty(G, 'origin', { get: () => new URL(currentURL()).origin, configurable: true });
  Object.defineProperty(G, 'length', { get: () => N.elements(mainDocument, 1, 'iframe').length, configurable: true });
  Object.defineProperty(G, 'event', { get: () => currentEvent, set(v) { Object.defineProperty(G, 'event', { value: v, writable: true, configurable: true }); }, configurable: true });
  for (const [name, index] of [['innerWidth', 0], ['innerHeight', 1], ['outerWidth', 0], ['outerHeight', 1], ['devicePixelRatio', 2]])
    Object.defineProperty(G, name, { get: () => viewport[index], set(v) { Object.defineProperty(G, name, { value: v, writable: true, configurable: true }); }, configurable: true });
  Object.defineProperty(G, 'name', { get: () => frameName, set: (v) => { frameName = String(v); }, configurable: true });
  // An application's own: the computer's files, when the host gives them to this page (a site of this computer, as
  // VsCompiled's 'file' scheme uses them). Synchronous, as the host answers; an error has the code Node gives it
  // (ENOENT, EEXIST, ...). undefined when the host gives none.
  let lilyframeObject = null;
  Object.defineProperty(G, 'lilyframe', {
    get() {
      if (lilyframeObject !== null) return lilyframeObject || undefined;
      if (realmParent || hostCall('fs.available', '') !== '1') {
        // (Asked before the host answers anything, while the page is being set up: asked again later.)
        return undefined;
      }
      const answer = (op, arg, what) => {
        const r = hostJson(op, arg);
        if (r === undefined) { const e = new Error(`EIO: ${op} ${what}`); e.code = 'EIO'; throw e; }
        if (r && typeof r === 'object' && !Array.isArray(r) && r.e) { const e = new Error(`${r.e}: ${op} ${what}`); e.code = r.e; throw e; }
        return r;
      };
      const toBase64 = (bytes) => {
        let s = '';
        for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
        return btoa(s);
      };
      const fromBase64 = (b) => { const s = atob(b); const out = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; };
      const fs = Object.freeze({
        stat: (path) => answer('fs.stat', String(path), path),
        readdir: (path) => answer('fs.readdir', String(path), path),
        readFile: (path) => fromBase64(answer('fs.read', String(path), path).b),
        writeFile: (path, bytes, options = {}) => { answer('fs.write', JSON.stringify([String(path), toBase64(bytes), options.create !== false, options.overwrite !== false]), path); },
        mkdir: (path) => { answer('fs.mkdir', String(path), path); },
        delete: (path, options = {}) => { answer('fs.delete', JSON.stringify([String(path), !!options.recursive]), path); },
        rename: (from, to, options = {}) => { answer('fs.rename', JSON.stringify([String(from), String(to), !!options.overwrite]), from); },
        copy: (from, to, options = {}) => { answer('fs.copy', JSON.stringify([String(from), String(to), !!options.overwrite]), from); },
        home: () => hostCall('fs.home', '') || '',
      });
      lilyframeObject = Object.freeze({ fs });
      return lilyframeObject;
    },
    configurable: true,
  });
  const windowScroll = { x: 0, y: 0 };
  function scrollWindow(x, y, by) {
    let left = typeof x === 'object' && x ? x.left : x;
    let top = typeof x === 'object' && x ? x.top : y;
    if (by) { left = windowScroll.x + (+left || 0); top = windowScroll.y + (+top || 0); }
    if (left !== undefined) windowScroll.x = Math.max(0, +left || 0);
    if (top !== undefined) windowScroll.y = Math.max(0, +top || 0);
    hostCall('scroll', JSON.stringify([null, windowScroll.x, windowScroll.y]));
    queueTask(() => fireEvent(documentObject, new Event('scroll', { bubbles: true })));
  }
  for (const [name, axis] of [['scrollX', 'x'], ['scrollY', 'y'], ['pageXOffset', 'x'], ['pageYOffset', 'y']])
    Object.defineProperty(G, name, { get: () => windowScroll[axis], configurable: true });
  for (const name of ['screenX', 'screenY', 'screenLeft', 'screenTop']) Object.defineProperty(G, name, { get: () => 0, configurable: true });

  // ---- Scripts: those of the page (run as the page is put in) and those script inserts. ----

  function scriptKind(id) {
    const type = N.getAttr(id, 'type');
    const language = N.getAttr(id, 'language');
    const t = (type ?? (language !== null && language !== '' ? 'text/' + language : '')).trim().toLowerCase();
    if (t === '' || /^(text|application)\/(x-)?(javascript|ecmascript|jscript|livescript)(1\.[0-5])?$/.test(t) || t === 'text/javascript1.0') return 'classic';
    if (t === 'module') return 'module';
    if (t === 'importmap') return 'importmap';
    return null;
  }
  let inlineModules = 0;
  // Import maps (the first level and scopes), and module resolution: what QuickJS's loader asks (__lily_resolve).
  const importMap = { imports: [], scopes: [], urlKeys: false };
  // A module graph's resolution, kept until an import map or the page's address changes it: the name of each (specifier,
  // base) pair, and of each URL an import map gives.
  const resolvedModules = new Map();
  const moduleNames = new Map();
  let resolvedFor = null;
  function addImportMap(text) {
    let map;
    try { map = JSON.parse(text); } catch (e) { reportException(e); return; }
    resolvedFor = null;
    const base = documentBaseURL(mainDocument);
    const entries = (o) => Object.entries(o || {}).map(([k, v]) => {
      const isURL = /^(\.{0,2}\/|[a-z][a-z0-9+.-]*:)/i.test(k);
      if (isURL) importMap.urlKeys = true;
      const key = isURL ? new URL(k, base).href : k;
      let value = null;
      try { value = new URL(String(v), base).href; } catch { value = null; }
      return [key, value];
    }).sort((a, b) => b[0].length - a[0].length);
    for (const e of entries(map.imports)) if (!importMap.imports.some(([k]) => k === e[0])) importMap.imports.push(e);
    importMap.imports.sort((a, b) => b[0].length - a[0].length);
    for (const [scope, o] of Object.entries(map.scopes || {})) importMap.scopes.push([new URL(scope, base).href, entries(o)]);
    importMap.scopes.sort((a, b) => b[0].length - a[0].length);
  }
  function resolveImportMatch(specifier, entries) {
    for (const [key, value] of entries) {
      if (key === specifier) {
        if (value === null) throw new TypeError(`The import map blocks '${specifier}'.`);
        return value;
      }
      if (key.endsWith('/') && specifier.startsWith(key)) {
        if (value === null || !value.endsWith('/')) throw new TypeError(`The import map's '${key}' cannot resolve '${specifier}'.`);
        return new URL(specifier.slice(key.length), value).href;
      }
    }
    return null;
  }
  // A module of the page's site is named by its path in the site (/lib/x.js), as its build compiled it (its bytecode
  // then serves): other modules by their URL.
  function moduleName(url) {
    try {
      const u = new URL(url);
      const page = new URL(currentURL());
      if (u.protocol === page.protocol && u.host === page.host && !u.hash) return u.pathname + u.search;
    } catch { /* not a URL */ }
    return url;
  }
  // A file: path from the root takes the page's Windows drive letter, unless it has its own: only then does it differ
  // from a path on an http page.
  const FILE_PAGE_DRIVE = /^file:\/\/[^/?#]*\/[A-Za-z]:(\/|[?#]|$)/i;
  const OWN_DRIVE = /^\/[A-Za-z]:(\/|$)/;
  const pathAsWritten = (page, path) => !/^file:/i.test(page) || OWN_DRIVE.test(path) || !FILE_PAGE_DRIVE.test(page);
  // import.meta.url: a plain site path after the page's origin (http, https, file), any other name parsed.
  let originOf = null, originFor = null;
  function moduleURL(name) {
    const page = currentURL();
    if (PLAIN_SITE_PATH.test(name) && /^(https?|file):/i.test(page) && pathAsWritten(page, name)) {
      if (originFor !== page) {
        const u = new URL(page);
        originOf = u.protocol + '//' + u.host;
        originFor = page;
      }
      return originOf + name;
    }
    try { return new URL(name, page).href; } catch { return name; }
  }
  function resolveModule(specifier, base) {
    const page = currentURL();
    if (resolvedFor !== page) {
      resolvedModules.clear();
      moduleNames.clear();
      resolvedFor = page;
    }
    const key = base + '\u0000' + specifier;
    let name = resolvedModules.get(key);
    if (name === undefined) {
      name = plainRelative(specifier, base, page);
      if (name === null) {
        const url = resolveModuleURL(specifier, base);
        name = moduleNames.get(url);
        if (name === undefined) moduleNames.set(url, (name = moduleName(url)));
      }
      resolvedModules.set(key, name);
    }
    return name;
  }
  // Most of a module graph, exactly and without a URL parsed: a relative specifier of plain characters (nothing to
  // percent-encode, no %, \, ? or #) from a module of the page's site, resolved on the site's paths, when no entry of
  // the import map is a URL or a scope (either could send it elsewhere).
  const PLAIN_SPECIFIER = /^\.\.?\/[A-Za-z0-9._~!$&'()*+,;=:@/-]*$/;
  const PLAIN_SITE_PATH = /^\/[A-Za-z0-9._~!$&'()*+,;=:@/-]*$/;
  function plainRelative(specifier, base, page) {
    if (importMap.urlKeys || importMap.scopes.length || !PLAIN_SPECIFIER.test(specifier) || !PLAIN_SITE_PATH.test(base)) return null;
    if (!pathAsWritten(page, base)) return null;
    const file = /^file:/i.test(page);
    const segments = base.split('/');
    segments.pop();
    const parts = specifier.split('/');
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      const last = i === parts.length - 1;
      if (part === '..') {
        // The URL's shortening: never above the root, nor (file:) past a lone Windows drive letter.
        if (segments.length > 1 && !(file && segments.length === 2 && /^[A-Za-z]:$/.test(segments[1]))) segments.pop();
        if (last) segments.push('');
      } else if (part === '.') {
        if (last) segments.push('');
      } else segments.push(part);
    }
    return segments.join('/');
  }
  function resolveModuleURL(specifier, base) {
    let baseURL = null;
    const baseOf = () => {
      if (baseURL === null) {
        try { baseURL = base.startsWith('/') ? new URL(base, currentURL()).href : new URL(base).href; } catch { baseURL = documentBaseURL(mainDocument); }
      }
      return baseURL;
    };
    let asURL = null;
    if (/^(\/|\.\/|\.\.\/)/.test(specifier)) asURL = new URL(specifier, baseOf()).href;
    else if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(specifier)) { try { asURL = new URL(specifier).href; } catch { asURL = null; } }
    const normalized = asURL ?? specifier;
    for (const [scope, entries] of importMap.scopes) {
      if (scope === baseOf() || (scope.endsWith('/') && baseOf().startsWith(scope))) {
        const r = resolveImportMatch(normalized, entries);
        if (r) return r;
      }
    }
    const r = resolveImportMatch(normalized, importMap.imports);
    if (r) return r;
    if (asURL) return asURL;
    throw new TypeError(`Failed to resolve module specifier "${specifier}". Relative references must start with either "/", "./", or "../".`);
  }
  // A URL of the page's site as the host knows it: its path when it is the page's origin, the URL otherwise.
  function sitePath(url) {
    try {
      const u = new URL(url);
      const page = new URL(currentURL());
      if (u.protocol === page.protocol && u.host === page.host) return u.pathname + u.search;
    } catch { /* not a URL */ }
    return url;
  }
  const moduleSources = (url) => {
    const code = hostCall('script.load', url.startsWith('/') ? url : sitePath(url));
    if (code === undefined || code === null) throw new TypeError(`Failed to fetch the module '${url}'.`);
    return code;
  };
  function runScriptElement(id, module, errorNow) {
    const previous = currentScript;
    currentScript = module || shadowRoots.has(N.root(id)) ? null : wrap(id);
    let code, name;
    const src = N.getAttr(id, 'src');
    if (src !== null) {
      name = src;
      if (/^\s*data:/i.test(src)) {
        const r = hostFetch(src.trim(), 'GET', new Headers(), null);
        code = r ? new TextDecoderImpl().decode(r.bytes) : null;
      } else code = hostCall('script.load', src);
      if (code === undefined || code === null) {
        hostCall('console', ['error', `Failed to load the script ${src}.`]);
        currentScript = previous;
        if (errorNow) fireEvent(wrap(id), new Event('error'));
        else queueTask(() => fireEvent(wrap(id), new Event('error')));
        return false;
      }
    } else {
      name = module ? currentURL().split('#')[0] + '#inline-module-' + ++inlineModules : currentURL() + ' (inline script)';
      code = N.string(id, 4);
    }
    try {
      const evaluation = evalScript(code, name, module);
      // A module evaluates to a promise: its rejection is the module script's error.
      if (module && evaluation && typeof evaluation.then === 'function') evaluation.then(undefined, reportException);
    } catch (e) { reportException(e); }
    currentScript = previous;
    return src !== null;
  }
  // A script element inserted by script runs (once) when it is connected, unless the page's parse put it there.
  {
    const previous = connectedSteps;
    connectedSteps = (id) => {
      previous(id);
      if (!isHtml(id, 'script') || alreadyStarted.has(id) || parserInserted.has(id) || inDocument(id) !== mainDocument) return;
      const kind = scriptKind(id);
      if (!kind || kind === 'importmap') return;
      if (N.getAttr(id, 'src') === null && N.string(id, 4) === '') return;
      alreadyStarted.add(id);
      if (kind === 'classic' && N.getAttr(id, 'nomodule') !== null) return;
      if (N.getAttr(id, 'src') !== null) {
        queueTask(() => {
          if (runScriptElement(id, kind === 'module')) fireEvent(wrap(id), new Event('load'));
        });
      } else runScriptElement(id, kind === 'module');
    };
    const previousChildren = childrenChanged;
    childrenChanged = (parent) => {
      previousChildren(parent);
      // A script given its text after being connected runs then.
      if (isHtml(parent, 'script') && !alreadyStarted.has(parent) && !parserInserted.has(parent) && isConnected(parent)) connectedSteps(parent);
    };
  }
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      handlerAttributeChanged(e, local, ns, value);
      if (ns === null && local === 'src' && isHtml(e, 'script') && old === null && !alreadyStarted.has(e) && !parserInserted.has(e) && isConnected(e)) connectedSteps(e);
      if (ns === null && local === 'value' && isHtml(e, 'input')) hostProperty(e, 'value', inputValue(e));
    };
  }

  // The page as the host gives it ({ i, t, a, c | r } for elements, { i, x } for text), put in as a parser would:
  // namespaces inferred (svg, math), SVG's names in their case.
  const SVG_TAGS = 'altGlyph altGlyphDef altGlyphItem animateColor animateMotion animateTransform clipPath feBlend feColorMatrix ' +
    'feComponentTransfer feComposite feConvolveMatrix feDiffuseLighting feDisplacementMap feDistantLight feDropShadow feFlood feFuncA ' +
    'feFuncB feFuncG feFuncR feGaussianBlur feImage feMerge feMergeNode feMorphology feOffset fePointLight feSpecularLighting ' +
    'feSpotLight feTile feTurbulence foreignObject glyphRef linearGradient radialGradient textPath';
  const SVG_TAG_CASE = new Map(SVG_TAGS.split(' ').map((t) => [t.toLowerCase(), t]));
  const SVG_ATTRS = 'attributeName attributeType baseFrequency baseProfile calcMode clipPathUnits diffuseConstant edgeMode filterUnits ' +
    'glyphRef gradientTransform gradientUnits kernelMatrix kernelUnitLength keyPoints keySplines keyTimes lengthAdjust limitingConeAngle ' +
    'markerHeight markerUnits markerWidth maskContentUnits maskUnits numOctaves pathLength patternContentUnits patternTransform ' +
    'patternUnits pointsAtX pointsAtY pointsAtZ preserveAlpha preserveAspectRatio primitiveUnits refX refY repeatCount repeatDur ' +
    'requiredExtensions requiredFeatures specularConstant specularExponent spreadMethod startOffset stdDeviation stitchTiles ' +
    'surfaceScale systemLanguage tableValues targetX targetY textLength viewBox viewTarget xChannelSelector yChannelSelector zoomAndPan';
  const SVG_ATTR_CASE = new Map(SVG_ATTRS.split(' ').map((t) => [t.toLowerCase(), t]));
  let pageModel = null;
  let pageSource = null;
  let parsing = false;
  const parseInsertedByScript = [];
  function buildNode(n, ns) {
    if (!('t' in n)) {
      const t = N.createText(mainDocument, 3, String(n.x ?? ''));
      N.setHostId(t, n.i);
      return t;
    }
    let tag = String(n.t);
    let elementNs = ns;
    if (tag === 'svg') elementNs = SVG_NS;
    else if (tag === 'math') elementNs = MATHML_NS;
    if (elementNs === SVG_NS) tag = SVG_TAG_CASE.get(tag) || tag;
    const e = N.createElement(mainDocument, elementNs, tag);
    N.setHostId(e, n.i);
    for (const [k, v] of Object.entries(n.a || {})) {
      if (elementNs === SVG_NS && SVG_ATTR_CASE.has(k)) N.setAttrNS(e, '', SVG_ATTR_CASE.get(k), String(v));
      else if (k.startsWith('xlink:')) N.setAttrNS(e, XLINK_NS, k, String(v));
      else if (k === 'xmlns' || k.startsWith('xmlns:')) { if (elementNs !== HTML_NS) N.setAttrNS(e, XMLNS_NS, k, String(v)); else N.setAttr(e, k, String(v)); }
      else if (k.startsWith('xml:') && elementNs !== HTML_NS) N.setAttrNS(e, XML_NS, k, String(v));
      else N.setAttr(e, k, String(v));
    }
    if (n.r !== undefined && n.r !== '') N.insert(e, N.createText(mainDocument, 3, String(n.r)), 0);
    return e;
  }
  const childNs = (e, ns) => {
    if (ns === SVG_NS && ['foreignObject', 'desc', 'title'].includes(N.string(e, 0))) return HTML_NS;
    if (ns === MATHML_NS && N.string(e, 0) === 'annotation-xml' && /^(text\/html|application\/xhtml\+xml)$/i.test(N.getAttr(e, 'encoding') || '')) return HTML_NS;
    return N.ns(e) === 2 ? SVG_NS : N.ns(e) === 3 ? MATHML_NS : HTML_NS;
  };
  // Puts the model's children into parent one by one, running each classic script as it is put in.
  function buildChildren(model, parent, ns, later) {
    for (const c of model.c || []) {
      if (c.t === '#comment') continue;
      const id = buildNode(c, ns);
      N.setRecording(false);
      N.insert(parent, id, 0);
      N.setRecording(true);
      if (registered.size) queueChildList(parent, [id], [], N.prev(id), 0);
      if (N.kind(id) !== 1) continue;
      materializeHandlersOf(id);
      trackNamed(id);
      if (isHtml(id, 'img')) updateImageData(id);
      if (definitions.size || validCustomElementName(N.string(id, 0))) tryUpgrade(id);
      if (isHtml(id, 'iframe')) { loadFrame(id, true); syncFrameIndices(); }
      if (isHtml(id, 'script')) {
        parserInserted.add(id);
        const kind = scriptKind(id);
        if (kind === 'importmap') { addImportMap(N.string(id, 4)); continue; }
        if (!kind) continue;
        alreadyStarted.add(id);
        if (kind === 'classic' && N.getAttr(id, 'nomodule') !== null) continue;
        const external = N.getAttr(id, 'src') !== null;
        if (kind === 'module' || (external && (N.getAttr(id, 'defer') !== null || N.getAttr(id, 'async') !== null))) later.push([id, kind === 'module']);
        else {
          checkpoint();
          if (runScriptElement(id, false)) fireEvent(wrap(id), new Event('load'));
        }
        checkpoint();
        continue;
      }
      if (N.ns(id) === 1 && N.string(id, 0) === 'template') {
        const content = N.templateContent(id);
        buildChildren(c, content, HTML_NS, later);
        continue;
      }
      buildChildren(c, id, childNs(id, N.ns(id) === 2 ? SVG_NS : N.ns(id) === 3 ? MATHML_NS : HTML_NS), later);
      const s = ceStates.get(id);
      if (s && s.state === 'custom' && s.definition.callbacks.connectedCallback) { /* connected when it was put in */ }
    }
  }
  // The page as HTML source: the native parser builds it apart, then each node moves in as a parser would put it in
  // (its children after it), scripts running as they are reached.
  function moveChildren(nodes, parent, later) {
    for (const c of nodes) {
      const kids = childIds(c);
      for (const k of kids) N.remove(k);
      N.setRecording(false);
      N.insert(parent, c, 0);
      N.setRecording(true);
      if (registered.size) queueChildList(parent, [c], [], N.prev(c), 0);
      if (N.kind(c) !== 1) continue;
      materializeHandlersOf(c);
      trackNamed(c);
      if (isHtml(c, 'img')) updateImageData(c);
      if (definitions.size || validCustomElementName(N.string(c, 0))) tryUpgrade(c);
      if (isHtml(c, 'iframe')) { loadFrame(c, true); syncFrameIndices(); }
      if (isHtml(c, 'script')) {
        for (const k of kids) N.insert(c, k, 0);
        // Its text, put in after it as the parser does (observers see it).
        if (registered.size && kids.length) queueChildList(c, kids, [], 0, 0);
        parserInserted.add(c);
        const kind = scriptKind(c);
        if (kind === 'importmap') { addImportMap(N.string(c, 4)); continue; }
        if (!kind) continue;
        alreadyStarted.add(c);
        if (kind === 'classic' && N.getAttr(c, 'nomodule') !== null) continue;
        const external = N.getAttr(c, 'src') !== null;
        if (kind === 'module' || (external && (N.getAttr(c, 'defer') !== null || N.getAttr(c, 'async') !== null))) later.push([c, kind === 'module']);
        else {
          // HTML's script end tag: a microtask checkpoint first (observers hear of what the parser put in).
          checkpoint();
          if (runScriptElement(c, false)) fireEvent(wrap(c), new Event('load'));
        }
        checkpoint();
        continue;
      }
      moveChildren(kids, c, later);
    }
  }
  // Nodes script put in while the page was read land, in the host's copy, after the page's own later nodes: put them
  // back where they are here.
  // (One pass per parent, from its last child back: a script's node with a page node after it is put again where it is,
  // for the host's copy to learn its place. A host id is NaN for a node the host has no copy of.)
  function reorderParseInserted() {
    const list = parseInsertedByScript.splice(0);
    if (!list.length) return;
    const marked = new Set(list);
    const parents = new Set();
    for (const id of list) {
      const parent = N.parent(id);
      if (parent && inDocument(id) === mainDocument) parents.add(parent);
    }
    for (const parent of parents) {
      let pageNodeAfter = false;
      const fix = [];
      for (let c = N.last(parent); c; c = N.prev(c)) {
        const h = N.hostId(c);
        if (h === h) pageNodeAfter = true;
        else if (pageNodeAfter && marked.has(c)) fix.push(c);
      }
      for (let k = fix.length - 1; k >= 0; k--) {
        const id = fix[k];
        const before = N.next(id);
        N.remove(id);
        N.insert(parent, id, before);
      }
    }
  }
  {
    const previous = connectedSteps;
    connectedSteps = (id) => {
      previous(id);
      if (parsing && N.hostId(id) !== N.hostId(id)) parseInsertedByScript.push(id);
    };
  }
  documentWrite = (doc, text) => {
    if (doc !== mainDocument || !parsing || !currentScript) {
      if (doc === mainDocument && !parsing) hostCall('console', ['warn', 'document.write after the page was read is ignored.']);
      return;
    }
    const script = idOf(currentScript);
    const parent = N.parent(script);
    if (!parent) return;
    const fragment = parseHtmlFragment(N.kind(parent) === 1 ? parent : N.createElement(mainDocument, HTML_NS, 'body'), text);
    preInsert(fragment, parent, N.next(script));
  };

  const hostFunctions = {
    __lily_load(text) {
      const m = JSON.parse(text);
      const url = m.href || 'about:blank';
      mainState().url = url;
      sessionHistory.length = 0;
      sessionHistory.push({ url, state: null });
      historyIndex = 0;
      frameName = m.name || '';
      if (m.viewport) viewport = m.viewport;
      if (m.colorScheme) colorScheme = m.colorScheme;
      if (m.cookie) for (const c of String(m.cookie).split(';')) setCookie(c);
      timeOrigin = m.timeOrigin || Date.now();
      N.setRecording(false);
      for (const c of childIds(mainDocument)) N.remove(c);
      N.setRecording(true);
      // The host's records are the main realm's (an iframe's realm leaves them).
      if (!realmMain) N.takeRecords();
      hostRecords.length = 0;
      frameScripts = !!m.frameScripts;
      readyState = 'loading';
      clock = 0;
      delete documents.get(mainDocument).encoding;
      pageModel = m.document ?? null;
      pageSource = typeof m.html === 'string' ? m.html : null;
    },
    __lily_run() {
      const model = pageModel;
      const source = pageSource;
      pageModel = pageSource = null;
      if (!model && source === null) return;
      const later = [];
      parsing = true;
      try {
        if (source !== null) {
          const scratch = N.createDocument();
          N.setHtmlDocument(scratch, true);
          const quirks = N.parseDocument(scratch, source);
          N.setQuirks(mainDocument, quirks);
          // The encoding its meta declares (an about:srcdoc page's is UTF-8).
          const encoding = mainState().url === 'about:srcdoc' ? null : prescanEncoding(source);
          if (encoding) documents.get(mainDocument).encoding = encoding;
          const nodes = childIds(scratch);
          for (const n of nodes) N.remove(n);
          for (const n of nodes) N.adopt(n, mainDocument);
          moveChildren(nodes, mainDocument, later);
          attachDeclarativeShadows(mainDocument);
        } else {
          N.insert(mainDocument, N.createDoctype(mainDocument, 'html', '', ''), 0);
          N.setHostId(mainDocument, model.i ?? 0);
          if (model.t === '#document' || model.t === '#fragment') buildChildren(model, mainDocument, HTML_NS, later);
          else buildChildren({ c: [model] }, mainDocument, HTML_NS, later);
        }
      } finally {
        parsing = false;
      }
      reorderParseInserted();
      updateTarget();
      readyState = 'interactive';
      for (const [id, module] of later) {
        if (runScriptElement(id, module) || module) fireEvent(wrap(id), new Event('load'));
        checkpoint();
      }
      currentScript = null;
      fireEvent(documentObject, new Event('readystatechange'));
      checkpoint();
      fireEvent(documentObject, new Event('DOMContentLoaded', { bubbles: true }));
      checkpoint();
      readyState = 'complete';
      fireEvent(documentObject, new Event('readystatechange'));
      checkpoint();
      fireEvent(G, new Event('load'), true);
      checkpoint();
      fireEvent(G, new PageTransitionEvent('pageshow', { persisted: false }), true);
      checkpoint();
    },
    __lily_event(text) {
      const m = JSON.parse(text);
      const target = m.target === 'window' ? G : m.target === 'document' ? documentObject : wrap(N.byHostId(+m.target));
      if (!target) return '';
      const init = Object.assign({ bubbles: m.bubbles !== false, cancelable: m.cancelable !== false, composed: true, view: G }, m.init || {});
      const id = idOf(target);
      if (m.type === 'focus' || m.type === 'blur') {
        focusElement(m.type === 'focus' ? id || 0 : 0);
        checkpoint();
        return '';
      }
      if (m.class === 'input' && id !== undefined) {
        // The user changed a control in the host: its value, then input (and change).
        if (init.value !== undefined) {
          if (isHtml(id, 'textarea')) { const c = control(id); c.value = String(init.value); c.dirty = true; }
          else if (isHtml(id, 'input')) setInputValue(id, String(init.value), true);
          else if (isHtml(id, 'select')) { const o = optionsOf(id).find((x) => wrap(x).value === String(init.value)); if (o) setOptionSelected(o, true, true); }
        }
        if (init.checked !== undefined && isHtml(id, 'input')) setCheckedness(id, !!init.checked, true);
        fireEvent(target, new G.InputEvent('input', { bubbles: true, composed: true, data: init.data ?? null, inputType: init.inputType || 'insertText' }));
        if (m.type === 'change') fireEvent(target, new Event('change', { bubbles: true }));
        checkpoint();
        return '';
      }
      // The host's CSS animations and transitions (animationstart…, transitionend…): AnimationEvent, TransitionEvent,
      // not composed (CSS Animations 1 §4.2, CSS Transitions 1 §6).
      if (m.class === 'animation' || m.class === 'transition') init.composed = false;
      const C = m.class === 'mouse' ? (/^(pointer|click|auxclick|contextmenu)/.test(m.type) ? PointerEvent : MouseEvent)
        : m.class === 'keyboard' ? KeyboardEvent : m.class === 'wheel' ? G.WheelEvent : m.class === 'focus' ? FocusEvent
        : m.class === 'animation' ? G.AnimationEvent : m.class === 'transition' ? G.TransitionEvent : Event;
      if (C === PointerEvent && init.pointerType === undefined) init.pointerType = 'mouse';
      if (C === PointerEvent && init.isPrimary === undefined) init.isPrimary = true;
      if (m.class === 'mouse' && (m.type === 'mouseenter' || m.type === 'mouseleave' || m.type === 'pointerenter' || m.type === 'pointerleave')) init.bubbles = false;
      if (m.class === 'mouse' && id !== undefined) {
        if (m.type === 'mouseover') for (let n = id; n && N.kind(n) === 1; n = N.parent(n)) N.setState(n, STATE_HOVER, true);
        if (m.type === 'mouseout') for (let n = id; n && N.kind(n) === 1; n = N.parent(n)) N.setState(n, STATE_HOVER, false);
        if (m.type === 'mousedown') for (let n = id; n && N.kind(n) === 1; n = N.parent(n)) N.setState(n, STATE_ACTIVE, true);
        if (m.type === 'mouseup') for (const n of N.elements(mainDocument, 0, '')) N.setState(n, STATE_ACTIVE, false);
      }
      const event = new C(m.type, init);
      const ok = fireEvent(target, event);
      if (ok && m.class === 'mouse' && m.type === 'mousedown' && id !== undefined) {
        let f = id;
        while (f && N.kind(f) === 1 && !isFocusable(f)) f = N.parent(f);
        focusElement(f && N.kind(f) === 1 ? f : 0);
      }
      checkpoint();
      return ok ? '' : 'prevented';
    },
    __lily_pump(text) { return pump(+text || 0); },
    __lily_next() { return nextDue(); },
    __lily_mutations() {
      flushNative();
      const out = '[' + hostRecords.join(',') + ']';
      hostRecords.length = 0;
      return out;
    },
    __lily_viewport(text) {
      viewport = JSON.parse(text);
      mediaChanged();
      queueTask(() => fireEvent(G, new Event('resize')));
    },
    __lily_visibility(text) {
      const hidden = text === 'hidden';
      if (hidden === pageHidden) return;
      pageHidden = hidden;
      queueTask(() => fireEvent(documentObject, new Event('visibilitychange', { bubbles: true })));
    },
  };
  hostFunctions.__lily_resolve = resolveModule;
  hostFunctions.__lily_module_source = moduleSources;
  hostFunctions.__lily_module_url = moduleURL;
  for (const [name, fn] of Object.entries(hostFunctions))
    Object.defineProperty(G, name, { value: fn, writable: false, configurable: false, enumerable: false });
