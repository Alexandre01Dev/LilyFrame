  // ---- Iframes: a connected iframe has a document of its own in this world (its src read from the site, its srcdoc,
  // or about:blank), a load event, contentDocument and a contentWindow. Its scripts do not run (one global here). ----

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
  function frameWindow(iframe, doc) {
    const own = {
      get document() { return wrap(frames.get(iframe)?.doc || 0); },
      get frameElement() { return wrap(iframe); },
      get parent() { return G; },
      get top() { return G; },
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
        assign(url) { setA(iframe, 'src', String(url)); },
        replace(url) { setA(iframe, 'src', String(url)); },
        reload() { loadFrame(iframe); },
      },
      postMessage(message, targetOrigin, transfer) {
        // Its page in a world of the host's (frameScripts off: FrogEngine's hosts): the message goes to that world
        // through the host (`frame.post`: the iframe, the target origin, the message with its ports: 0865-workers.js's
        // frameMessage), a task of the frame's page, which the host gives it only when its origin is the target's.
        if (!frameScripts) {
          const target = postTarget(targetOrigin, transfer);
          const h = N.hostId(iframe);
          if (h === h) {
            const m = frameMessage(message, target.transfer);
            let answer;
            try { answer = hostCall('frame.post', h + '\n' + target.origin + '\n' + m.text); } catch (e) { m.carried(undefined); throw e; }
            m.carried(answer);
            if (answer !== undefined) return;
          }
        }
        const data = structuredCloneValue(message);
        const w = frames.get(iframe)?.window;
        if (w) queueTask(() => fireEvent(w.eventTarget, new MessageEvent('message', { data, origin: G.location.origin, source: G })));
      },
      getComputedStyle, matchMedia, getSelection: () => null, focus() {}, blur() {}, close() {}, print() {}, stop() {},
      eventTarget: null,
    };
    own.eventTarget = new EventTarget();
    for (const k of ['addEventListener', 'removeEventListener', 'dispatchEvent']) own[k] = (...args) => own.eventTarget[k](...args);
    const proxy = new Proxy(own, {
      get(t, k) {
        if (k === 'window' || k === 'self' || k === 'frames' || k === 'globalThis') return proxy;
        if (k in t) return t[k];
        return G[k];
      },
      set(t, k, v) { t[k] = v; return true; },
      has(t, k) { return k in t || k in G; },
    });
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
      childRealms.delete(previous.realm);
      const hooks = shared.realmHooks.get(previous.realm.Object.prototype);
      if (hooks) {
        hooks.dead = true;
        // And so are the pages of the frames inside it.
        if (hooks.retireFrames) hooks.retireFrames();
      }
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
  function sameOriginRealm(url, owner) {
    const origin = (u) => {
      try { const x = new URL(u); return x.protocol === 'file:' ? 'file://' : x.origin; } catch { return 'null'; }
    };
    const mine = origin((documents.get(owner) || mainState()).url);
    return mine !== 'null' && mine === origin(url);
  }
  function loadFrame(iframe, initial = false) {
    const srcdoc = N.getAttr(iframe, 'srcdoc');
    const src = N.getAttr(iframe, 'src');
    const owner = N.owner(iframe);
    const blank = srcdoc === null && (src === null || src === '' || /^about:blank/i.test(src));
    const atOnce = initial && blank;
    let doc;
    // A realm of its own (frameScripts) only for a page of the parent's origin that may run scripts: the realms of a world
    // are not isolated from each other (their objects pass between them; no cross-origin WindowProxy yet), so another
    // origin's page (a data: address, another site, a sandbox without allow-same-origin, which makes its origin opaque)
    // is loaded without its scripts, as is a sandbox without allow-scripts (HTML §4.8.5). (E5 of the IndexedDB audit and
    // M1 of the security audit, 2026-11-25.)
    const sandbox = N.getAttr(iframe, 'sandbox');
    const flags = sandbox === null ? null : new Set(sandbox.toLowerCase().split(/[\t\n\f\r ]+/).filter(Boolean));
    const scriptsAllowed = flags === null || (flags.has('allow-scripts') && flags.has('allow-same-origin'));
    const sameOrigin = (url) => {
      try {
        const o = new URL(url).origin;
        return o !== 'null' && o === new URL(documentURL(owner)).origin;
      } catch { return false; }
    };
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
      const source = url.startsWith('data:') ? (hostFetch(url, 'GET', new Headers(), null) || {}).bytes : undefined;
      const text = source ? new TextDecoderImpl().decode(source) : hostCall('script.load', sitePath(url));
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
    const entry = { doc, window: null };
    // (Its page and realm are kept by its id: never freed.)
    holdNode(iframe);
    frames.set(iframe, entry);
    entry.window = frameWindow(iframe, doc);
    documents.get(doc).readyState = 'complete';
    if (atOnce) {
      fireEvent(wrap(iframe), new Event('load'));
      return;
    }
    addInternalTimer(() => {
      if (frames.get(iframe) !== entry) return;
      fireEvent(entry.window.eventTarget, new Event('DOMContentLoaded'));
      fireEvent(wrap(iframe), new Event('load'));
    }, 1);
  }
  // An iframe's page in a realm of its own: its document is built and its scripts run there. Its secure context is
  // decided here as the realm is made (__lily_new_realm's fourth argument), never later; from the making to its first
  // __lily_load, nothing here calls what a page may have replaced (the collections' methods, a descriptor's prototype,
  // JSON.stringify of anything but primitives), so no page code holds the realm or its entries before it is loaded.
  const frameJson = JSON.stringify;
  const frameApply = Reflect.apply, frameDefine = Object.defineProperty;
  const frameMapSet = Map.prototype.set, frameMapGet = Map.prototype.get;
  function loadRealm(iframe, url, html, atOnce) {
    const doc = newDocument('html', 'text/html', url);
    retire(frames.get(iframe));
    // [its global, its host entries] (own elements of an array the engine made: no getter of the page's runs). The
    // entries are no global of the realm (09-host.js) and are kept where no page code reaches them (childRealms).
    const made = newRealm(doc, G, shared, frameSecureContext(url));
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
      frameJson(+viewport[1]) + ',' + frameJson(+viewport[2]) + '],"frameScripts":' + frameJson(!!frameScripts) + '}');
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
  isFrameWindow = (v) => [...frames.values()].some((f) => f.window === v);
  Object.defineProperties(G.HTMLIFrameElement.prototype, {
    contentDocument: { get() { const f = frames.get(this[ID]); return f ? (f.realm ? f.realm.document : wrap(f.doc)) : null; }, configurable: true },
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
