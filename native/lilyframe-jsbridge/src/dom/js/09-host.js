  // ---- The page's globals, and the host's protocol (__lily_load, __lily_run, __lily_event, __lily_pump, __lily_next,
  // __lily_mutations, __lily_viewport). ----

  const mainDocument = N.main();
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
    window: G, self: G, frames: G, top: G, parent: G, opener: null, frameElement: null, closed: false, length: 0,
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
    URL, URLSearchParams, TextEncoder: TextEncoderImpl, TextDecoder: TextDecoderImpl, Blob, File, FileReader, FormData, Headers, Request,
    Response, XMLHttpRequest, XMLHttpRequestEventTarget, Image, Audio, Option, Window,
    WebKitMutationObserver: MutationObserver,
  };
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
  for (const name of Object.keys(G)) {
    const d = Object.getOwnPropertyDescriptor(G, name);
    if (d && d.enumerable && typeof d.value === 'function' && /^(HTML|SVG)|Event$/.test(name)) Object.defineProperty(G, name, { ...d, enumerable: false });
  }
  Object.defineProperty(G, 'origin', { get: () => new URL(currentURL()).origin, configurable: true });
  Object.defineProperty(G, 'event', { get: () => currentEvent, set(v) { Object.defineProperty(G, 'event', { value: v, writable: true, configurable: true }); }, configurable: true });
  for (const [name, index] of [['innerWidth', 0], ['innerHeight', 1], ['outerWidth', 0], ['outerHeight', 1], ['devicePixelRatio', 2]])
    Object.defineProperty(G, name, { get: () => viewport[index], set(v) { Object.defineProperty(G, name, { value: v, writable: true, configurable: true }); }, configurable: true });
  Object.defineProperty(G, 'name', { get: () => frameName, set: (v) => { frameName = String(v); }, configurable: true });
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
  function runScriptElement(id, module) {
    const previous = currentScript;
    currentScript = module ? null : wrap(id);
    let code, name;
    const src = N.getAttr(id, 'src');
    if (src !== null) {
      name = src;
      code = hostCall('script.load', src);
      if (code === undefined || code === null) {
        hostCall('console', ['error', `Failed to load the script ${src}.`]);
        currentScript = previous;
        queueTask(() => fireEvent(wrap(id), new Event('error')));
        return false;
      }
    } else {
      name = currentURL() + ' (inline script)';
      code = N.string(id, 4);
    }
    try { evalScript(code, name, module); } catch (e) { reportException(e); }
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
      if (N.kind(id) !== 1) continue;
      for (let i = 0, k = N.attrCount(id); i < k; i++) handlerAttributeChanged(id, N.attrAt(id, i, 2), N.attrAt(id, i, 0) || null, N.attrAt(id, i, 3));
      if (definitions.size || validCustomElementName(N.string(id, 0))) tryUpgrade(id);
      if (isHtml(id, 'script')) {
        parserInserted.add(id);
        const kind = scriptKind(id);
        if (!kind || kind === 'importmap') continue;
        alreadyStarted.add(id);
        if (kind === 'classic' && N.getAttr(id, 'nomodule') !== null) continue;
        const external = N.getAttr(id, 'src') !== null;
        if (kind === 'module' || (external && (N.getAttr(id, 'defer') !== null || N.getAttr(id, 'async') !== null))) later.push([id, kind === 'module']);
        else if (runScriptElement(id, false)) fireEvent(wrap(id), new Event('load'));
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
  // Nodes script put in while the page was read land, in the host's copy, after the page's own later nodes: put them
  // back where they are here.
  function reorderParseInserted() {
    for (const id of parseInsertedByScript.splice(0)) {
      const parent = N.parent(id);
      if (!parent || inDocument(id) !== mainDocument) continue;
      let next = N.next(id);
      while (next && N.hostId(next) !== N.hostId(next)) next = N.next(next);
      if (!next) continue;
      const before = N.next(id);
      N.remove(id);
      N.insert(parent, id, before);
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
      N.takeRecords();
      hostRecords.length = 0;
      readyState = 'loading';
      clock = 0;
      pageModel = m.document;
    },
    __lily_run() {
      const model = pageModel;
      pageModel = null;
      if (!model) return;
      const later = [];
      parsing = true;
      N.insert(mainDocument, N.createDoctype(mainDocument, 'html', '', ''), 0);
      N.setHostId(mainDocument, model.i ?? 0);
      try {
        if (model.t === '#document' || model.t === '#fragment') buildChildren(model, mainDocument, HTML_NS, later);
        else buildChildren({ c: [model] }, mainDocument, HTML_NS, later);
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
      const C = m.class === 'mouse' ? (/^(pointer|click|auxclick|contextmenu)/.test(m.type) ? PointerEvent : MouseEvent)
        : m.class === 'keyboard' ? KeyboardEvent : m.class === 'wheel' ? G.WheelEvent : m.class === 'focus' ? FocusEvent : Event;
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
  for (const [name, fn] of Object.entries(hostFunctions))
    Object.defineProperty(G, name, { value: fn, writable: false, configurable: false, enumerable: false });
