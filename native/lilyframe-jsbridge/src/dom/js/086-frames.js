  // ---- Iframes: a connected iframe has a document of its own in this world (its src read from the site, its srcdoc,
  // or about:blank), a load event, contentDocument and a contentWindow. Its scripts do not run (one global here). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global isFrameDocument:writable, connectedSteps:writable, disconnectedSteps:writable, attributeSteps:writable */
  /* global isFrameWindow:writable */

  const frames = new Map(); // iframe id -> { doc, window, realm }
  isFrameDocument = (doc) => frameWindowOf.has(doc);
  // Whether iframes' pages run their scripts here, each in a realm of its own (the host's choice: FrogEngine's host runs
  // an iframe's page in a world of its own; a test runner wants them here).
  let frameScripts = false;
  const frameWindowOf = new Map(); // document id -> window object
  function blankDocument(url) {
    const doc = newDocument('html', 'text/html', url);
    N.parseDocument(doc, '');
    return doc;
  }
  // HTML's cross-origin objects (§7.2.1.3, CrossOriginProperties): of another origin's Window only window, self,
  // location, close, closed, focus, blur, frames, length, top, opener, parent and postMessage are reached, and then,
  // @@toStringTag, @@hasInstance and @@isConcatSpreadable read as undefined (CrossOriginPropertyFallback); of its Location
  // only href's setter and replace. Anything else, read, written, defined, deleted or asked with `in`, is a SecurityError,
  // as Blink's cross-origin interceptors throw it (third_party/blink/renderer/bindings/core/v8/
  // v8_cross_origin_property_support.cc, binding_security.cc's "Blocked a frame with origin … from accessing a
  // cross-origin frame."). Its prototype is null and cannot be set; each of its functions is the same object each time
  // (HTML's cross-origin property descriptor map). `props`: name -> { value } or { get, set }.
  const crossOriginFallback = new Set(['then', Symbol.toStringTag, Symbol.hasInstance, Symbol.isConcatSpreadable]);
  const crossOriginError = (verb, key, iface) => {
    const name = typeof key === 'symbol' ? String(key.description) : String(key);
    const how = verb === 'read' ? `read a named property '${name}' from` : verb === 'set' ? `set a named property '${name}' on` : `${verb} a property '${name}' on`;
    let origin = 'null';
    try { origin = G.location.origin; } catch { /* no location yet */ }
    return new DOMException(`Failed to ${how} '${iface}': Blocked a frame with origin "${origin}" from accessing a cross-origin frame.`, 'SecurityError');
  };
  // `named`: a Window's frames by name or place (undefined: none), reached across origins too (its document-tree child
  // navigable target names).
  const crossOriginObject = (iface, props, named = () => undefined) => {
    const has = (k) => Object.prototype.hasOwnProperty.call(props, k);
    const child = (k) => typeof k === 'string' ? named(k) : undefined;
    return new Proxy(Object.create(null), {
      get(t, k) {
        if (has(k)) {
          const p = props[k];
          if ('value' in p) return p.value;
          if (p.get) return p.get();
          throw crossOriginError('read', k, iface);
        }
        const frame = child(k);
        if (frame !== undefined) return frame;
        if (crossOriginFallback.has(k)) return undefined;
        throw crossOriginError('read', k, iface);
      },
      set(t, k, v) {
        if (has(k) && props[k].set) { props[k].set(v); return true; }
        throw crossOriginError('set', k, iface);
      },
      has(t, k) {
        if (has(k) || crossOriginFallback.has(k) || child(k) !== undefined) return true;
        throw crossOriginError('read', k, iface);
      },
      getOwnPropertyDescriptor(t, k) {
        if (has(k)) {
          const p = props[k];
          return 'value' in p
            ? { value: p.value, writable: false, enumerable: false, configurable: true }
            : { get: p.get, set: p.set, enumerable: false, configurable: true };
        }
        const frame = child(k);
        if (frame !== undefined) return { value: frame, writable: false, enumerable: false, configurable: true };
        if (crossOriginFallback.has(k)) return { value: undefined, writable: false, enumerable: false, configurable: true };
        throw crossOriginError('read', k, iface);
      },
      defineProperty(t, k) { throw crossOriginError('define', k, iface); },
      deleteProperty(t, k) { throw crossOriginError('delete', k, iface); },
      ownKeys() { return [...Object.keys(props), ...crossOriginFallback]; },
      getPrototypeOf() { return null; },
      setPrototypeOf(t, v) { return v === null; },
      isExtensible() { return true; },
      preventExtensions() { return false; },
    });
  };
  // What the page reaches of an iframe whose page is of another origin (HTML's WindowProxy for it): its messages, its
  // navigation, whether it is closed, the windows around it; never its document, whose contentDocument is null.
  function crossOriginFrameWindow(iframe) {
    const navigate = (url) => { setA(iframe, 'src', String(url)); };
    const location = crossOriginObject('Location', {
      href: { set: navigate },
      replace: { value: function replace(url) { navigate(url); } },
    });
    let proxy;
    const self = { get: () => proxy };
    proxy = crossOriginObject('Window', {
      window: self, self, frames: self,
      location: { get: () => location, set: navigate },
      postMessage: { value: function postMessage(message, targetOrigin, transfer) { postMessageArity(arguments.length, 'Window'); postToFrame(iframe, message, targetOrigin, transfer); } },
      close: { value: function close() {} },
      focus: { value: function focus() { const e = wrap(iframe); if (e && typeof e.focus === 'function') e.focus(); } },
      blur: { value: function blur() {} },
      closed: { get: () => !frames.has(iframe) },
      length: { get: () => 0 },
      top: { get: () => G.top },
      parent: { get: () => G },
      opener: { get: () => null, set() {} },
    });
    return proxy;
  }
  // A message for an iframe's page: to its world through the host (`frame.post`), or, in this world, to its window.
  function postToFrame(iframe, message, targetOrigin, transfer) {
    // (A target origin that is no URL is a SyntaxError whoever would hear it, as HTML's postMessage steps say.)
    const target = postTarget(targetOrigin, transfer);
    // Its page in a world of the host's (frameScripts off: FrogEngine's hosts): the message goes to that world
    // through the host (`frame.post`: the iframe, the target origin, the message with its ports: 0865-workers.js's
    // frameMessage), a task of the frame's page, which the host gives it only when its origin is the target's.
    if (!frameScripts) {
      const h = N.hostId(iframe);
      if (!numberIsNaN(h)) {
        const m = frameMessage(message, target.transfer);
        let answer;
        try { answer = hostCall('frame.post', h + '\n' + target.origin + '\n' + m.text); } catch (e) { m.carried(undefined); throw e; }
        m.carried(answer);
        if (answer !== undefined) return;
      }
    }
    const f = frames.get(iframe);
    // (Another origin's page in this world runs no script: nobody there hears it.)
    if (!f || f.crossOrigin) return;
    // A page of this world is of this page's origin: a target of another origin does not reach it (HTML: the message
    // is dropped, silently).
    if (target.origin !== '*' && target.origin !== '/' && target.origin !== G.location.origin) return;
    const data = structuredCloneValue(message);
    const w = f.window;
    const at = f.realm ? w : frameEventTargets.get(w);
    if (at) queueTask(() => fireEvent(at, postedMessage('message', { data, origin: G.location.origin, source: G })));
  }
  // The event target of an iframe's window as this world has it (frameWindow's), by its window: what the parent fires
  // its events at, never a property a page reads.
  const frameEventTargets = new WeakMap();
  // The globals of an iframe's window read without making its realm (frameWindow's `lazyUrl`): what a page reads of an
  // iframe it only holds, inserts or posts to.
  const cheapFrameGlobals = new Set(['document', 'parent', 'top', 'frames', 'location', 'postMessage', 'length', 'window', 'self', 'globalThis']);
  // `lazyUrl`: the address of an about:blank or srcdoc page of this page's origin that may run script (frameScripts
  // off): its window gets a realm of its own (realizeFrame) the first time anything else of it is read, written,
  // defined, deleted or listed, and is that realm's global from then on (this window, when a page holds it, forwards
  // all to it). Null: the window stays this one, over this realm's globals.
  function frameWindow(iframe, doc, lazyUrl = null) {
    const own = {
      get document() { return wrap(frames.get(iframe)?.doc || 0); },
      get frameElement() { return wrap(iframe); },
      get parent() { return G; },
      get top() { return G.top; },
      get opener() { return null; },
      get length() { return 0; },
      get closed() { return !frames.has(iframe); },
      get name() { return N.getAttr(iframe, 'name') ?? ''; },
      location: {
        get href() { return documentURL(frames.get(iframe)?.doc || 0); },
        toString() { return this.href; },
        get origin() { try { return new URL(this.href).origin; } catch { return 'null'; } },
        get pathname() { try { return new URL(this.href).pathname; } catch { return ''; } },
        get hash() { try { return new URL(this.href).hash; } catch { return ''; } },
        get search() { try { return new URL(this.href).search; } catch { return ''; } },
        get ancestorOrigins() { return stringListOf([G.location.origin, ...G.location.ancestorOrigins]); },
        assign(url) { setA(iframe, 'src', String(url)); },
        replace(url) { setA(iframe, 'src', String(url)); },
        reload() { loadFrame(iframe); },
      },
      postMessage(message, targetOrigin, transfer) { postMessageArity(arguments.length, 'Window'); postToFrame(iframe, message, targetOrigin, transfer); },
      getComputedStyle, matchMedia, getSelection: () => null, focus() {}, blur() {}, close() {}, print() {}, stop() {},
      eventTarget: null,
    };
    own.eventTarget = new EventTarget();
    for (const k of ['addEventListener', 'removeEventListener', 'dispatchEvent']) own[k] = (...args) => own.eventTarget[k](...args);
    let realm = null, refused = lazyUrl === null || !newRealm;
    // Its realm, made now when `k` is not one of the cheap globals (undefined: any key, as listing them is); null while
    // it has none.
    const real = (k) => {
      if (realm !== null || refused || (typeof k === 'string' && cheapFrameGlobals.has(k))) return realm;
      refused = true; // (once: a realm refused, or its page gone, is not asked for again)
      realm = realizeFrame(iframe, doc, lazyUrl, proxy);
      return realm;
    };
    // (Before its realm, a property of this window, then of the parent's; after, its realm's global's, as a property
    // that this window's target does not have must be reported configurable.)
    const descriptorOf = (t, r, k) => {
      const d = Reflect.getOwnPropertyDescriptor(r, k);
      if (d === undefined) return Reflect.getOwnPropertyDescriptor(t, k);
      const mine = Reflect.getOwnPropertyDescriptor(t, k);
      d.configurable = mine !== undefined && !mine.configurable ? false : true;
      return d;
    };
    const proxy = new Proxy(own, {
      get(t, k) {
        const r = real(k);
        if (r !== null) return Reflect.get(r, k);
        if (k === 'window' || k === 'self' || k === 'frames' || k === 'globalThis') return proxy;
        if (k in t) return t[k];
        return G[k];
      },
      set(t, k, v) {
        const r = real(k);
        if (r !== null) return Reflect.set(r, k, v);
        t[k] = v;
        return true;
      },
      has(t, k) {
        const r = real(k);
        return r !== null ? k in r : k in t || k in G;
      },
      defineProperty(t, k, d) {
        const r = real(k);
        if (r === null) return Reflect.defineProperty(t, k, d);
        if (!Reflect.defineProperty(r, k, d)) return false;
        // (One not configurable is this window's too, as the proxy's rules ask.)
        if (d.configurable === false) Reflect.defineProperty(t, k, Reflect.getOwnPropertyDescriptor(r, k));
        return true;
      },
      deleteProperty(t, k) {
        const r = real(k);
        if (r === null) return Reflect.deleteProperty(t, k);
        return Reflect.deleteProperty(r, k) && Reflect.deleteProperty(t, k);
      },
      getOwnPropertyDescriptor(t, k) {
        const r = real(k);
        return r === null ? Reflect.getOwnPropertyDescriptor(t, k) : descriptorOf(t, r, k);
      },
      ownKeys(t) {
        const r = real(undefined);
        if (r === null) return Reflect.ownKeys(t);
        const keys = new Set(Reflect.ownKeys(r));
        for (const k of Reflect.ownKeys(t)) if (!Reflect.getOwnPropertyDescriptor(t, k).configurable) keys.add(k);
        return [...keys];
      },
      getPrototypeOf(t) {
        const r = real(undefined);
        return Reflect.getPrototypeOf(r === null ? t : r);
      },
      // (As a WindowProxy: never made non-extensible, its prototype not changed.)
      preventExtensions() { return false; },
      setPrototypeOf(t, p) {
        const r = real(undefined);
        return p === Reflect.getPrototypeOf(r === null ? t : r);
      },
    });
    frameEventTargets.set(proxy, own.eventTarget);
    frameWindowOf.set(doc, proxy);
    return proxy;
  }
  // The page a frame navigates away from is no longer fully active: its listeners stop running.
  function retire(previous) {
    if (!previous) return;
    frameWindowOf.delete(previous.doc);
    (shared.deadDocs || (shared.deadDocs = new Set())).add(previous.doc);
    // Its realm's requests and sockets end, and what they left waiting goes (076-net.js): nobody reads it any more.
    if (previous.realm && typeof previous.realm.__lily_net_close === 'function') previous.realm.__lily_net_close();
    if (previous.realm) {
      const entries = childRealms.get(previous.realm);
      childRealms.delete(previous.realm);
      const hooks = shared.realmHooks.get(previous.realm.Object.prototype);
      if (hooks) {
        hooks.dead = true;
        // And so are the pages of the frames inside it.
        if (hooks.retireFrames) hooks.retireFrames();
        // (Still dead, by a value of nothing of its own: a WeakMap's value keeps its key under QuickJS, whose collector
        // does not look through one.)
        shared.realmHooks.set(previous.realm.Object.prototype, { __proto__: null, dead: true });
      }
      // Its realm let go: neither the engine nor this world's state keeps it any more (its document's wrapper maker
      // included, and the wrappers of its document's nodes, which the world's one table keeps strongly while they are in
      // a document's tree), so that it is freed once nothing of the page holds it. Those wrappers are held weakly from
      // now on, by the world's first realm's WeakRef and registered nowhere (their nodes stay held): script that still
      // holds one reaches the same one again.
      if (shared.realms.get(previous.doc) !== makeWrapper) shared.realms.delete(previous.doc);
      // (And those of its templates' contents, with the document these belong to.)
      for (const stack = [previous.doc, N.inert(previous.doc)]; stack.length;) {
        const id = stack.pop();
        const w = wrappers.get(id);
        if (w !== undefined) {
          wrappers.delete(id);
          if (weak && shared.weakRef) frameApply(frameMapSet, weak.refs, [id, shared.weakRef.make(w)]);
        }
        const contents = N.templateContent(id);
        if (contents) stack.push(contents);
        for (let c = N.first(id); c; c = N.next(c)) stack.push(c);
      }
      if (releaseRealm && entries) releaseRealm(entries);
    } else {
      for (const [iframe, f] of frames) if (N.owner(iframe) === previous.doc) { frames.delete(iframe); retire(f); }
    }
  }
  ownHooks.retireFrames = () => { for (const f of [...frames.values()]) retire(f); frames.clear(); };
  // An iframe's page: put in (initial: by the parser or a script), its src or srcdoc set, or reloaded. The about:blank
  // of an iframe just put in (no srcdoc; no src, an empty one or about:blank) fires its load event at once, before the
  // inserting script goes on (the HTML spec's iframe load event steps, as Edge does); any other page's load comes
  // later, after the timers already due (a navigation is never quicker than setTimeout 0 in a browser).
  // Whether a page at `url` is of the origin of the document `owner` (every file: page one origin, as storage has it;
  // an opaque one, data: among them, never).
  const isWebAddress = (url) => { const s = frameApply(frameSlice, url, [0, 5]); return s === 'http:' || s === 'https'; };
  function sameOriginRealm(url, owner) {
    const origin = (u) => {
      try { const x = new URL(u); return x.protocol === 'file:' ? 'file://' : x.origin; } catch { return 'null'; }
    };
    const mine = origin((documents.get(owner) || mainState()).url);
    return mine !== 'null' && mine === origin(url);
  }
  // The text of an iframe's document at `url`, of this page's origin: the one its frame shows in a page from the web, asked
  // for once for both (`frame.document`); else, or when it is loaded again, asked as the page's files are.
  function frameDocument(iframe, url) {
    if (shared.network && isWebAddress(url)) {
      // (Its whole address, which the host judges: a page may have replaced what `sitePath` reads, and was given its own
      // site's file of that path as another site's document.)
      const h = N.hostId(iframe), metas = [];
      for (const m of N.elements(mainDocument, 1, 'meta')) {
        if (/^\s*referrer\s*$/i.test(N.getAttr(m, 'name') ?? '')) metas[metas.length] = N.getAttr(m, 'content') ?? '';
      }
      const answer = hostCall('frame.document', hostStringify({ e: numberIsNaN(h) ? null : h, url, src: N.getAttr(iframe, 'src') ?? '', name: N.getAttr(iframe, 'name') ?? '', policy: N.getAttr(iframe, 'referrerpolicy') ?? '', metas }));
      if (answer === '0') return undefined;
      if (typeof answer === 'string' && answer !== '') return frameApply(frameSlice, answer, [1]);
    }
    return hostCall('script.load', (shared.network ? 'document\n' : '') + sitePath(url));
  }
  function loadFrame(iframe, initial = false) {
    const srcdoc = N.getAttr(iframe, 'srcdoc');
    const src = N.getAttr(iframe, 'src');
    const owner = N.owner(iframe);
    const blank = srcdoc === null && (src === null || src === '' || /^about:blank/i.test(src));
    const atOnce = initial && blank;
    let doc;
    // A realm of its own (frameScripts) only for a page of the parent's origin that may run scripts: the realms of a world
    // are not isolated from each other (their objects pass between them), so another origin's page (a data: address,
    // another site, a sandbox without allow-same-origin, which makes its origin opaque) never gets one here (below), and
    // a sandbox without allow-scripts is loaded without its scripts (HTML §4.8.5). (E5 of the IndexedDB audit and M1 of
    // the security audit, 2026-11-25.)
    const sandbox = N.getAttr(iframe, 'sandbox');
    const flags = sandbox === null ? null : new Set(sandbox.toLowerCase().split(/[\t\n\f\r ]+/).filter(Boolean));
    const scriptsAllowed = flags === null || (flags.has('allow-scripts') && flags.has('allow-same-origin'));
    const sameOrigin = (url) => {
      try {
        const o = new URL(url).origin;
        return o !== 'null' && o === new URL(documentURL(owner)).origin;
      } catch { return false; }
    };
    // Another origin's page: a sandbox without allow-same-origin (its origin opaque), a data: address, another site.
    // This world never holds its document: its scripts run, if anywhere, in a world of the host's own (a host's
    // iframe, frames.rs), and this page reaches it only as HTML's cross-origin WindowProxy (crossOriginFrameWindow:
    // contentDocument null, its document a SecurityError), as Blink's binding_security.cc rules each access. (The
    // page is not even fetched here, which would read another origin's response into this realm.)
    if (flags !== null && !flags.has('allow-same-origin')) return loadCrossOrigin(iframe, atOnce);
    if (srcdoc === null && !blank) {
      let url;
      try { url = new URL(src, documentBaseURL(owner)).href; } catch { url = 'about:blank'; }
      // (A javascript: address's document is an about:blank of this page's origin, HTML's "evaluate a javascript: URL".)
      if (url !== 'about:blank' && !/^javascript:/i.test(url) && !sameOriginRealm(url, owner)) return loadCrossOrigin(iframe, false);
    }
    if (frameScripts && newRealm && scriptsAllowed && (srcdoc !== null || blank))
      return loadRealm(iframe, srcdoc !== null ? 'about:srcdoc' : 'about:blank', srcdoc ?? '', atOnce);
    if (srcdoc !== null) {
      doc = newDocument('html', 'text/html', 'about:srcdoc');
      N.parseDocument(doc, srcdoc);
    } else if (blank) {
      doc = blankDocument('about:blank');
    } else {
      let url;
      try { url = new URL(src, documentBaseURL(owner)).href; } catch { url = 'about:blank'; }
      const path = /\.(xml|svg|xhtml|xht)(\?|#|$)/i.exec(url);
      // (`document`: the host's word that it is of this page's origin, where it was asked and where its redirects ended; a
      // page may have replaced what says so here. Without it, another site's page, one the pages around may not show
      // (X-Frame-Options, frame-ancestors), or the browser's own page for a request that failed: none is this page's to reach.)
      const text = frameDocument(iframe, url);
      if (shared.network && typeof text !== 'string' && isWebAddress(url)) return loadCrossOrigin(iframe, false);
      // A page that is not there is still a document of its own (a browser's error page), in a realm of its own. Only a
      // page of the parent's origin gets one, by both rules (trust's sameOrigin, IndexedDB's sameOriginRealm): the
      // realms of a world are not isolated from one another (parent, top, the native DOM are shared), so another
      // origin's page is shown without its scripts (a host runs such a page in a world of its own).
      if (!path && frameScripts && newRealm && scriptsAllowed && sameOrigin(url) && sameOriginRealm(url, owner)) return loadRealm(iframe, url, typeof text === 'string' ? text : '');
      if (typeof text !== 'string') doc = blankDocument(url);
      else if (path) {
        const type = { svg: 'image/svg+xml', xhtml: 'application/xhtml+xml', xht: 'application/xhtml+xml' }[path[1].toLowerCase()] || 'application/xml';
        doc = newDocument('xml', type, url);
        parseXml(doc, text);
      } else {
        doc = newDocument('html', 'text/html', url);
        N.setQuirks(doc, N.parseDocument(doc, text));
        const encoding = prescanEncoding(text);
        if (encoding) documents.get(doc).encoding = encoding;
      }
      // Another origin's page (an opaque one among them, a file: one for trust) is shown here without scripts: neither
      // its <script>s nor its inline handlers nor its javascript: links run in this realm (audit R2), whatever
      // frameScripts says.
      if (!(sameOrigin(url) && sameOriginRealm(url, owner))) scriptlessDocuments.add(doc);
    }
    for (const s of N.elements(doc, 1, 'script')) alreadyStarted.add(s);
    retire(frames.get(iframe));
    const entry = { doc, window: null, proxy: null };
    // (Its page and realm are kept by its id: never freed.)
    holdNode(iframe);
    frames.set(iframe, entry);
    // An about:blank or srcdoc page of this origin that may run script: a realm of its own once its window is used.
    const lazyUrl = scriptsAllowed && (srcdoc !== null || blank) ? (srcdoc !== null ? 'about:srcdoc' : 'about:blank') : null;
    entry.window = entry.proxy = frameWindow(iframe, doc, lazyUrl);
    documents.get(doc).readyState = 'complete';
    if (atOnce) {
      fireEvent(wrap(iframe), new Event('load'));
      return;
    }
    addInternalTimer(() => {
      if (frames.get(iframe) !== entry) return;
      fireEvent(frameEventTargets.get(entry.proxy), new Event('DOMContentLoaded'));
      fireEvent(wrap(iframe), new Event('load'));
    }, 1);
  }
  // An iframe whose page is of another origin, as this world has it: an empty document of no script that nobody here
  // reaches (contentDocument is null), and the cross-origin WindowProxy; its load event as any other page's.
  function loadCrossOrigin(iframe, atOnce) {
    const doc = blankDocument('about:blank');
    scriptlessDocuments.add(doc);
    retire(frames.get(iframe));
    const entry = { doc, window: null, crossOrigin: true };
    frames.set(iframe, entry);
    entry.window = crossOriginFrameWindow(iframe);
    documents.get(doc).readyState = 'complete';
    if (atOnce) {
      fireEvent(wrap(iframe), new Event('load'));
      return;
    }
    addInternalTimer(() => {
      if (frames.get(iframe) !== entry) return;
      fireEvent(wrap(iframe), new Event('load'));
    }, 1);
  }
  // An iframe's page in a realm of its own: its document is built and its scripts run there. Its secure context is
  // decided here as the realm is made (__lily_new_realm's fourth argument), never later; from the making to its first
  // __lily_load, nothing here calls what a page may have replaced (the collections' methods, a descriptor's prototype,
  // JSON.stringify of anything but primitives), so no page code holds the realm or its entries before it is loaded.
  const frameJson = JSON.stringify, frameSlice = String.prototype.slice;
  const frameApply = Reflect.apply, frameDefine = Object.defineProperty;
  const frameMapSet = Map.prototype.set, frameMapGet = Map.prototype.get;
  // The world's weak lists of its realms' hooks (08-range.js's ranges, 09-host.js's reclaim) get a WeakRef from each
  // realm's DOM, made by that realm: an iframe's would keep its realm alive (its prototype is the realm's), and its deref
  // would be read from the realm, which the page may change. Those a new realm's DOM added are made again with the
  // world's first realm's WeakRef and deref, as they were when it started (sameWeakLists, after each newRealm).
  if (typeof WeakRef === 'function' && !shared.weakRef) {
    const MainWeakRef = WeakRef;
    shared.weakRef = { make: (t) => new MainWeakRef(t), deref: MainWeakRef.prototype.deref };
  }
  const frameSetAdd = Set.prototype.add, frameSetDelete = Set.prototype.delete, frameSetHas = Set.prototype.has;
  const frameSetForEach = Set.prototype.forEach;
  // (Nothing a page may replace is called with these lists or their WeakRefs: collections' and arrays' methods are
  // those taken now.)
  const weakListNow = (list) => {
    const seen = new Set();
    if (list) frameApply(frameSetForEach, list, [(ref) => { frameApply(frameSetAdd, seen, [ref]); }]);
    return seen;
  };
  const weakListsNow = () => ({ __proto__: null, ranges: weakListNow(shared.rangeRealms), reclaim: weakListNow(shared.reclaimRealms) });
  function sameWeakList(list, before) {
    const w = shared.weakRef;
    if (!w || !list) return;
    const added = new Set();
    frameApply(frameSetForEach, list, [(ref) => { if (!frameApply(frameSetHas, before, [ref])) frameApply(frameSetAdd, added, [ref]); }]);
    frameApply(frameSetForEach, added, [(ref) => {
      const target = frameApply(w.deref, ref, []);
      frameApply(frameSetDelete, list, [ref]);
      if (target !== undefined) frameApply(frameSetAdd, list, [w.make(target)]);
    }]);
  }
  function sameWeakLists(before) {
    sameWeakList(shared.rangeRealms, before.ranges);
    sameWeakList(shared.reclaimRealms, before.reclaim);
  }
  function loadRealm(iframe, url, html, atOnce) {
    const doc = newDocument('html', 'text/html', url);
    retire(frames.get(iframe));
    // [its global, its host entries] (own elements of an array the engine made: no getter of the page's runs). The
    // entries are no global of the realm (09-host.js) and are kept where no page code reaches them (childRealms).
    const before = weakListsNow();
    const made = newRealm(doc, G, shared, frameSecureContext(url));
    sameWeakLists(before);
    const realm = made[0], entries = made[1];
    const entry = { doc, window: realm, realm };
    frameApply(frameMapSet, frames, [iframe, entry]);
    frameApply(frameMapSet, frameWindowOf, [doc, realm]);
    childRealms.add(realm, entries);
    frameDefine(realm, 'frameElement', { __proto__: null, value: wrap(iframe), configurable: true, writable: true });
    frameDefine(realm, 'name', { __proto__: null, value: N.getAttr(iframe, 'name') ?? '', configurable: true, writable: true });
    frameApply(frameMapGet, documents, [doc]).readyState = 'complete';
    // (the message written here, of primitives: no toJSON is asked of anything)
    entries.__lily_load('{"href":' + frameJson('' + url) + ',"html":' + frameJson('' + (html ?? '')) + ',"viewport":[' + frameJson(+viewport[0]) + ',' +
      frameJson(+viewport[1]) + ',' + frameJson(+viewport[2]) + '],"liveClock":' + frameJson(!!clockLive) + ',"frameScripts":' + frameJson(!!frameScripts) + '}');
    // (Its time goes on while its first scripts run too, before its first pump.)
    if (pageHidden) entries.__lily_visibility('hidden');
    if (frameStep) entries.__lily_frame_step('' + frameStep);
    if (frameStep || clockLive) entries.__lily_clock('' + liveNow());
    entries.__lily_run();
    if (atOnce) {
      fireEvent(wrap(iframe), new Event('load'));
      return;
    }
    addInternalTimer(() => {
      if (frames.get(iframe) !== entry) return;
      fireEvent(wrap(iframe), new Event('load'));
    }, 1);
  }
  // The realm of an iframe's about:blank or srcdoc page this world already holds (frameWindow's `lazyUrl`), made the
  // first time its window is used: its own intrinsics (Function, Object, Array, eval...), interfaces and globals, as in
  // every browser, over the same document (nothing parsed again, none of its scripts run: frameScripts is off). Null
  // when its page is gone or the engine refuses it (the window then stays the parent's view of it). As loadRealm, it
  // calls nothing a page may have replaced before the realm is loaded.
  function realizeFrame(iframe, doc, url, proxy) {
    const entry = frameApply(frameMapGet, frames, [iframe]);
    if (!entry || entry.proxy !== proxy || entry.doc !== doc) return null;
    let made;
    const before = weakListsNow();
    try { made = newRealm(doc, G, shared, frameSecureContext(url)); } catch { return null; } finally { sameWeakLists(before); }
    const realm = made[0], entries = made[1];
    entry.realm = realm;
    entry.window = realm;
    frameApply(frameMapSet, frameWindowOf, [doc, realm]);
    childRealms.add(realm, entries);
    frameDefine(realm, 'frameElement', { __proto__: null, value: wrap(iframe), configurable: true, writable: true });
    frameDefine(realm, 'name', { __proto__: null, value: N.getAttr(iframe, 'name') ?? '', configurable: true, writable: true });
    entries.__lily_adopt('{"href":' + frameJson('' + url) + ',"name":' + frameJson('' + (N.getAttr(iframe, 'name') ?? '')) + ',"viewport":[' +
      frameJson(+viewport[0]) + ',' + frameJson(+viewport[1]) + ',' + frameJson(+viewport[2]) + '],"liveClock":' + frameJson(!!clockLive) + '}');
    if (pageHidden) entries.__lily_visibility('hidden');
    if (frameStep) entries.__lily_frame_step('' + frameStep);
    if (frameStep || clockLive) entries.__lily_clock('' + liveNow());
    return realm;
  }
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (isHtml(id, 'iframe') && inDocument(id) === mainDocument && !frames.has(id)) loadFrame(id, true);
    };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => {
      previousDisconnected(id);
      const f = frames.get(id);
      if (f) {
        frames.delete(id);
        retire(f);
      }
    };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      if (ns === null && (local === 'src' || local === 'srcdoc') && isHtml(e, 'iframe') && frames.has(e)) loadFrame(e);
    };
  }
  function syncFrameIndices() {
    const list = N.elements(N.main(), 1, 'iframe').filter((f) => frames.has(f));
    let i = 0;
    for (; i < list.length; i++) {
      const f = list[i];
      Object.defineProperty(G, String(i), { get: () => frames.get(f)?.window ?? null, configurable: true, enumerable: false });
    }
    while (Object.prototype.hasOwnProperty.call(G, String(i))) delete G[String(i++)];
  }
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => { previousConnected(id); if (isHtml(id, 'iframe') && frames.has(id)) syncFrameIndices(); };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => { previousDisconnected(id); if (isHtml(id, 'iframe')) syncFrameIndices(); };
  }
  isFrameWindow = (v) => [...frames.values()].some((f) => f.window === v || (f.proxy !== undefined && f.proxy === v));
  Object.defineProperties(G.HTMLIFrameElement.prototype, {
    contentDocument: { get() { const f = frames.get(this[ID]); return f && !f.crossOrigin ? (f.realm ? f.realm.document : wrap(f.doc)) : null; }, configurable: true },
    contentWindow: { get() { return frames.get(this[ID])?.window ?? null; }, configurable: true },
  });
  Object.defineProperty(Document.prototype, 'defaultView', {
    get() { return this[ID] === mainDocument ? G : frameWindowOf.get(this[ID]) ?? null; },
    configurable: true,
  });
  Object.defineProperty(Document.prototype, 'readyState', {
    get() { return this[ID] === mainDocument ? readyState : documents.get(this[ID])?.readyState ?? 'complete'; },
    configurable: true,
  });
