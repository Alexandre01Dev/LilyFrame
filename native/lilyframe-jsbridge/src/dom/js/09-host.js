  // ---- The page's globals, and the host's protocol (__lily_load, __lily_run, __lily_event, __lily_pump, __lily_next,
  // __lily_mutations, __lily_viewport, __lily_scrolled, __lily_relaid). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global hostProperty:writable, layoutCacheOn:writable, forceLayout:writable, hostSelection:writable */
  /* global hostImageReady:writable, hostAnimation:writable, allowConstruct:writable, frameName:writable */
  /* global currentScript:writable, connectedSteps:writable, disconnectedSteps:writable, childrenChanged:writable, attributeSteps:writable */
  /* global documentWrite:writable, pointerCaptureChanged:writable, pointerCapture:writable, execClipboard:writable */
  /* global historyIndex:writable, viewport:writable, colorScheme:writable, reportedTitle:writable */
  /* global networkPage:writable, corsPage:writable, frameScripts:writable, pageUserAgent:writable, pageLanguages:writable, readyState:writable, clock:writable, clockLive:writable */
  /* global loadMayCome:writable, timeOrigin:writable, userClipboardKey:writable, pageHidden:writable, frameDue:writable, opaqueOrigin:writable */

  const mainDocument = N.main();
  shared.realms.set(mainDocument, makeWrapper);
  documents.set(mainDocument, madeBy.state ?? { kind: 'html', type: 'text/html', url: 'about:blank' });
  const documentObject = wrap(mainDocument);
  pageShown();
  writers[mainDocument] = ownWriter;
  if (realmParent) comeHome();

  // ---- The nodes nothing reaches any more, freed (the native side's Dom::reclaim). ----

  // This realm's part: before, what it keeps by raw id outside the wrappers held, kept by this pass only (its live
  // ranges' boundaries, which follow the tree's changes to nodes script never reached; the focused element, the
  // pointer's, :target's), so that a subtree is freed by a later pass once they moved on; after, what it keeps by the
  // freed ids forgotten, as the ids will be given to other nodes, which must not find the gone ones' state (a script
  // marked already started, an image's request, a custom element's state, a name the window gives, an observer's
  // target...). A node is freed once script holds none of its subtree's wrappers (01-core.js, wrappers held weakly):
  // what script gets for a node and may keep (its childNodes, style, dataset, classList, attributes, live collections,
  // sheet, a StaticRange) holds the node's wrapper and is cached by it (`pins`, perNode), and goes with it; a task about
  // to fire at a node holds its wrapper until then. Registered weakly, as the ranges' hooks are (08-range.js): a retired
  // realm goes.
  {
    const keepNode = typeof N.keep === 'function' ? (id) => { if (id) N.keep(id); } : holdNode;
    const own = {
      before() {
        for (const ref of liveRanges) {
          const s = rangeState.get(ref.deref());
          if (s) { keepNode(s.sn); keepNode(s.en); }
        }
        keepNode(focused); keepNode(pointerCapture); keepNode(targetElement); keepNode(input.hovered); keepNode(input.down);
        keepNode(pressed.popover); keepNode(pressed.dialog);
      },
      forget(freed) {
        for (const id of freed) {
          scrollState.delete(id); alreadyStarted.delete(id); layoutCache.delete(id); boxCache.delete(id);
          computedDeclsCache.delete(id); manualAssigned.delete(id); controls.delete(id); statedOf.delete(id); customMessages.delete(id); unsettled.delete(id);
          popoverOpen.delete(id); modals.delete(id); dialogs.delete(id); queuedToggles.delete(id); targetElements.delete(id);
          clicking.delete(id); submitting.delete(id); imageRequests.delete(id); dropImage(id); imagesWereNear.delete(id);
          pendingToggles.delete(id); parserInserted.delete(id); streamOpenStyles.delete(id); registered.delete(id);
          assignedCache.delete(id); ceStates.delete(id); isValues.delete(id); opaqueOf.delete(id);
          handlersScanned.delete(id);
          const names = namedElements.get(id);
          if (names) {
            for (const name of names) dropName(name);
            namedElements.delete(id);
          }
        }
        for (const set of [resizeObservers, intersectionObservers]) {
          for (const o of set) {
            const targets = layoutObserverState.get(o).targets;
            if (targets.size) for (const id of freed) targets.delete(id);
          }
        }
      },
    };
    ownHooks.reclaim = own;
    const realms = shared.reclaimRealms || (shared.reclaimRealms = new Set());
    realms.add(new WeakRef(own));
  }
  const nativeReclaim = typeof N.reclaim === 'function' ? N.reclaim : null;
  const nativeCollect = typeof N.collect === 'function' ? N.collect : null;
  // Called at the end of the host's call to __lily_mutations: no script of the page is under way, so no raw id is on a
  // stack (the main realm only, and not from inside one of its host calls). The ids a queued task or promise job keeps
  // find their nodes free for a while (QUARANTINE, src/dom/mod.rs: kind 0, wrapped as null) before they are given again.
  // First the nodes whose wrappers were collected are unheld (their subtrees freed by this pass when nothing else holds
  // them), last the subtrees found kept only by their held nodes have their wrappers held weakly (01-core.js), and the
  // engine is asked for a collection once enough nodes wait for one (a later pass frees what it collected).
  function reclaimNodes() {
    if (!nativeReclaim || realmParent || hostCalls.now) return;
    const realms = [];
    for (const ref of shared.reclaimRealms) {
      const hooks = ref.deref();
      if (hooks) realms.push(hooks);
      else shared.reclaimRealms.delete(ref);
    }
    if (weak) { settleWeak(); unholdCollected(); }
    for (const hooks of realms) hooks.before();
    const freed = nativeReclaim.call(N);
    if (weak) {
      for (let i = 0; i < freed.length; i++) { weak.roots.delete(freed[i]); weak.refs.delete(freed[i]); }
      weakenHeld(N.held());
      // Enough nodes now wait for the engine to collect their wrappers: it is asked to (Dom::take_collect_advice).
      if (nativeCollect) nativeCollect.call(N);
    }
    if (freed.length) for (const hooks of realms) hooks.forget(freed);
  }

  // Records of what the host shows that the core does not record (a control's value, checkedness, selectedness).
  const hostRecords = [];
  let lastFlushedDomVersion = -1;
  let movedPage = false; // Whether the last changes given may have moved an animation along its scroll (`driveAnimations`).
  function flushNative() {
    const v = N.version();
    if (v === lastFlushedDomVersion) return;
    lastFlushedDomVersion = v;
    const t = N.takeRecords();
    if (t.length > 2) hostRecords.push(t.slice(1, -1));
  }
  // The custom elements defined, or put in the page defined, since it was last told (their tag alone does not say it).
  function tellDefined() {
    if (defined.size === 0) return;
    for (const id of defined) {
      const h = N.hostId(id);
      if (!numberIsNaN(h) && inDocument(id) === mainDocument) hostRecords.push(`{"o":"prop","i":${h},"n":"defined","v":true}`);
    }
    defined.clear();
  }
  hostProperty = (id, name, value) => {
    const away = awayPage(id);
    if (away !== null) { away.hostProperty(id, name, value); return; }
    const h = N.hostId(id);
    if (numberIsNaN(h) || inDocument(id) !== mainDocument) return;
    flushNative();
    hostRecords.push(JSON.stringify({ o: 'prop', i: h, n: name, v: value }));
  };
  // A control put in the page (a new one, or one moved): what no attribute tells of it, set before it was there or while
  // the host showed it elsewhere (an insertion gives the host the element's attributes alone). Before, a radio checked,
  // or a field given its value, then inserted, was shown unchecked, or empty.
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      const local = N.kind(id) === 1 && N.ns(id) === 1 ? localNameOf(id) : '';
      if (local === 'selectedcontent' || hasSelectedContent && local === 'option') {
        hasSelectedContent = true;
        queueTask(() => { for (let n = N.parent(id); n; n = N.parent(n)) if (isHtml(n, 'select')) { copySelected(n); break; } });
      }
      if (statedOf.size && statedOf.has(id)) tellStated(id);
      const c = controls.size ? controls.get(id) : undefined;
      if (!c) return;
      if (c.dirty) hostProperty(id, 'value', c.value);
      else if (c.kept !== undefined && isSlider(id)) hostProperty(id, 'value', c.kept);
      if (c.checkedDirty) hostProperty(id, 'checked', !!c.checked);
      if (c.selectedDirty) hostProperty(id, 'selected', !!c.selected);
      if (c.indeterminate) hostProperty(id, 'indeterminate', true);
    };
  }
  // The canvases drawn into during the call: their pixels to the host, which shows them in their boxes. As they are
  // ('canvas.rgba': host id, width, height and a line break, then the RGBA bytes); a host that does not take them so (no
  // answer, or not "1": an engine's glue that left the bytes out) is given them in base64 from then on ('canvas': host
  // id, width, height, the pixels in base64), which a
  // canvas the size of a sign-in challenge's (1040 x 1140) paid for with most of each frame: base64 made, its text
  // copied, then read back, some 6 MB a frame. A host that answers neither is not asked again.
  let canvasesShown = !realmParent;
  let canvasBytes = true;
  // The canvases whose pixels the host has (id -> host id), and those of them taken out of the page during the call. One
  // still out at its end is told gone ('canvas.gone': its host id): the host kept its pixels and its texture for as
  // long as the page, a chart drawn again on a new canvas each time adding its own. One put in shows what was drawn on
  // it before, its pixels given then: drawn while out of the page, it stayed empty.
  const shownCanvases = new Map();
  const canvasesOut = new Set();
  function flushCanvases() {
    takeCanvases(canvasesShown ? showCanvas : null);
    if (canvasesOut.size === 0) return;
    for (const id of canvasesOut) {
      if (inDocument(id) === mainDocument) continue;
      const h = N.hostId(id);
      hostCall('canvas.gone', `${numberIsNaN(h) ? shownCanvases.get(id) : h}`);
      shownCanvases.delete(id);
    }
    canvasesOut.clear();
  }
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (canvasesShown && !shownCanvases.has(id) && isHtml(id, 'canvas')) canvasPutIn(wrap(id));
    };
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => { previousDisconnected(id); if (shownCanvases.size !== 0 && shownCanvases.has(id)) canvasesOut.add(id); };
  }
  function showCanvas(element, px, w, height) {
    const id = idOf(element);
    const h = id ? N.hostId(id) : Number.NaN;
    if (!canvasesShown || numberIsNaN(h) || !px || !w || !height || inDocument(id) !== mainDocument) return;
    shownCanvases.set(id, h);
    if (canvasBytes) {
      if (hostCallBytes('canvas.rgba', `${h} ${w} ${height}\n`, px) === '1') return;
      canvasBytes = false;
    }
    const b64 = nativeBase64 ? nativeBase64(px) : btoaImpl(binaryOfView(px));
    if (hostCall('canvas', `${h} ${w} ${height} ${b64}`) === undefined) canvasesShown = false;
  }
  // A question about the layout after the page changed: the changes given to the host now, which lays the page out
  // before it answers (a forced reflow). A host that does not do that (no answer) keeps them for the end of the call.
  let reflows = !realmParent;
  layoutCacheOn = reflows;
  forceLayout = () => {
    if (!reflows) return;
    flushNative();
    tellDefined();
    flushAnimationRecords();
    if (hostRecords.length === 0) return;
    const out = '[' + hostRecords.join(',') + ']';
    const kept = hostRecords.splice(0);
    // The page changed: the intersection observers look again at the next frame.
    layoutChanged();
    if (hostCall('reflow', out) === undefined) {
      reflows = false;
      layoutCacheOn = false;
      hostRecords.unshift(...kept);
    }
  };
  // (Its own record: a selection moved restyles nothing.)
  hostSelection = (id, start, end) => {
    const h = N.hostId(id);
    if (numberIsNaN(h) || inDocument(id) !== mainDocument) return;
    flushNative();
    hostRecords.push(JSON.stringify({ o: 'sel', i: h, s: start, e: end }));
  };
  hostImageReady = (id) => {
    if (inDocument(id) !== mainDocument) return;
    flushNative();
    const h = N.hostId(id);
    if (numberIsNaN(h)) return;
    hostRecords.push(JSON.stringify({ o: 'img', i: h }));
  };
  // A script animation's record (0867-animations.js): `set` names its target element (false while that is not in the
  // page: sent later), `state` and `cancel` do not.
  hostAnimation = (id, record) => {
    if (id) {
      if (inDocument(id) !== mainDocument) return false;
      const h = N.hostId(id);
      if (numberIsNaN(h)) return false;
      record.i = h;
    }
    flushNative();
    hostRecords.push(JSON.stringify(record));
    return true;
  };

  // An iframe's page in a world of the host's (`__lily_load`'s `frame`): its parent is the page around the iframe, in
  // another world, which it reaches only by posting to it (`frame.up`: the target origin, the message with its ports,
  // 0865-workers.js's frameMessage), as a page of another origin would; the host gives it to the page around only when
  // that page's origin is the target's.
  let frameWorld = false;
  const pageAround = {
    postMessage(message, targetOrigin, transfer) {
      postMessageArity(arguments.length, 'Window');
      const target = postTarget(targetOrigin, transfer);
      const m = frameMessage(message, target.transfer);
      let answer;
      try { answer = hostCall('frame.up', target.origin + '\n' + m.text); } catch (e) { m.carried(undefined); throw e; }
      m.carried(answer);
    },
    focus() {}, blur() {}, close() {},
    closed: false, opener: null, frameElement: null,
  };
  for (const k of ['window', 'self', 'frames']) Object.defineProperty(pageAround, k, { get: () => frameParent, enumerable: true });
  Object.defineProperties(pageAround, { parent: { get: () => windowOut(2), enumerable: true }, top: { get: () => topWindow(), enumerable: true } });
  const frameCount = () => +hostCall('frame.count', '') || 1;
  Object.defineProperty(pageAround, 'length', { get: frameCount, enumerable: true });
  // Its `location`, of this page's origin: written, it goes there; read, it is where it was as it made this page (this one's
  // referrer).
  const aroundLocation = {
    get href() { return pageReferrer || (pageAncestors[0] ?? 'about:') + '/'; },
    set href(url) { sendWindow(pageBy(1, ''), url, {}); },
    assign(url) { sendWindow(pageBy(1, ''), url, {}); },
    replace(url) { sendWindow(pageBy(1, ''), url, { replace: true }); },
    reload() { sendWindow(pageBy(1, ''), this.href, { reload: true }); },
    toString() { return this.href; },
  };
  for (const k of ['origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash'])
    Object.defineProperty(aroundLocation, k, { get() { try { return new URL(this.href)[k]; } catch { return ''; } }, enumerable: true });
  Object.freeze(aroundLocation);
  Object.defineProperty(pageAround, 'location', { get: () => aroundLocation, set: (url) => sendWindow(pageBy(1, ''), url, {}), enumerable: true });
  Object.freeze(pageAround);
  // The other iframes of the page around, each in a world of its own: reached as the page around is, by posting to them
  // (`frame.side`), and found by name or place in it (`frame.find`), as a widget made of two frames finds its other
  // half (`parent.frames['c-…']`). One of another origin is HTML's cross-origin WindowProxy; one of this origin tells
  // its address and that its document is there (reCAPTCHA's halves look at each other's before they go on), a document
  // whose nodes are not reached from here (its world is another).
  const siblings = { __proto__: null }; // serial and relation -> its window
  function siblingDocument(windowOf, location) {
    const d = { __proto__: null };
    const reads = {
      nodeType: 9, nodeName: '#document', readyState: 'complete', compatMode: 'CSS1Compat', contentType: 'text/html',
      hidden: false, visibilityState: 'visible',
    };
    for (const k of Object.keys(reads)) Object.defineProperty(d, k, { value: reads[k], enumerable: true });
    Object.defineProperties(d, {
      URL: { get: () => location.href, enumerable: true }, documentURI: { get: () => location.href, enumerable: true },
      location: { get: () => location, enumerable: true }, defaultView: { get: windowOf, enumerable: true },
      [Symbol.toStringTag]: { value: 'HTMLDocument' },
    });
    return Object.freeze(d);
  }
  function siblingWindow(serial, relation, address) {
    const known = siblings[serial + relation];
    if (known) return known;
    const post = (message, targetOrigin, transfer) => {
      const target = postTarget(targetOrigin, transfer);
      const m = frameMessage(message, target.transfer);
      let answer;
      try { answer = hostCall('frame.side', serial + '\n' + target.origin + '\n' + m.text); } catch (e) { m.carried(undefined); throw e; }
      m.carried(answer);
    };
    let proxy;
    const self = { get: () => proxy }, around = { get: () => parentWindow() };
    const way = pageBy(1, serial), go = (url) => sendWindow(way, url, {});
    let location;
    if (relation === 'same') {
      let at = null;
      try { at = new URL(address); } catch { /* a page without an address */ }
      const part = (k) => ({ get: () => at ? at[k] : '', enumerable: true });
      location = { toString() { return this.href; }, assign(url) { go(url); }, replace(url) { sendWindow(way, url, { replace: true }); }, reload() {} };
      for (const k of ['origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash']) Object.defineProperty(location, k, part(k));
      Object.defineProperty(location, 'href', { ...part('href'), set: go });
      Object.freeze(location);
    } else {
      location = farLocationOf(way);
    }
    const members = {
      window: self, self, frames: self, parent: around, top: { get: () => topWindow() },
      location: { get: () => location, set: go },
      postMessage: { value: function postMessage(message, targetOrigin, transfer) { postMessageArity(arguments.length, 'Window'); post(message, targetOrigin, transfer); } },
      close: { value: function close() {} },
      focus: { value: function focus() {} },
      blur: { value: function blur() {} },
      closed: { get: () => false },
      length: { get: () => 0 },
      opener: { get: () => null, set() {} },
    };
    if (relation === 'same') members.document = { value: siblingDocument(() => proxy, location), enumerable: true };
    proxy = relation === 'same' ? Object.freeze(Object.defineProperties({}, members)) : crossOriginObject('Window', members);
    return (siblings[serial + relation] = proxy);
  }
  const hostLines = (text) => {
    const lines = [];
    for (let from = 0; ;) {
      const at = S.apply(S.indexOf, text, ['\n', from]);
      lines[lines.length] = S.apply(S.slice, text, at < 0 ? [from] : [from, at]);
      if (at < 0) return lines;
      from = at + 1;
    }
  };
  function siblingFrame(key) {
    const found = hostCall('frame.find', key);
    if (typeof found !== 'string' || found === '') return undefined;
    // (Its serial, what it is to this page, its address and, for a page of this world, its number.)
    const [serial, relation, address = '', number] = hostLines(found);
    return relation === 'self' ? G : windowNumbered(number) ?? siblingWindow(serial, relation, address);
  }
  const frameParent = new Proxy(pageAround, {
    get: (page, k) => typeof k !== 'string' || k in page ? page[k] : siblingFrame(k),
    has: (page, k) => k in page || typeof k === 'string' && siblingFrame(k) !== undefined,
  });
  // The page around, when it is of another origin (`__lily_load`'s crossOrigin, the host's word: this page's origin
  // opaque, or not the page around's): HTML's cross-origin WindowProxy (086-frames.js's crossOriginObject), whose
  // document, or anything else off its list, is a SecurityError, as Blink's v8_cross_origin_property_support.cc has
  // it. Navigating it from here is blocked, as Chromium blocks a cross-origin frame's navigation of its top without
  // a user gesture (a console error worded after Chromium's): this world has no way to navigate the page around it.
  let frameCrossOrigin = false;
  const blockedNavigation = (url) => {
    let origin = 'null';
    try { origin = location.origin; } catch { /* not loaded */ }
    hostCall('console', ['error', `Unsafe attempt to initiate navigation for frame with origin '${origin}' to '${String(url)}'. The frame attempting navigation is neither same-origin with its target nor allowed to navigate it.`]);
  };
  const crossOriginParent = (() => {
    const parentLocation = farLocationOf(pageBy(1, ''));
    let proxy;
    const self = { get: () => proxy };
    proxy = crossOriginObject('Window', {
      window: self, self, frames: self, parent: { get: () => windowOut(2) }, top: { get: () => topWindow() },
      location: { get: () => parentLocation, set: (url) => sendWindow(pageBy(1, ''), url, {}) },
      postMessage: { value: function postMessage(message, targetOrigin, transfer) { postMessageArity(arguments.length, 'Window'); frameParent.postMessage(message, targetOrigin, transfer); } },
      close: { value: function close() {} },
      focus: { value: function focus() {} },
      blur: { value: function blur() {} },
      closed: { get: () => false },
      // (This frame is one of its frames.)
      length: { get: frameCount },
      opener: { get: () => null, set() {} },
    }, siblingFrame);
    return proxy;
  })();
  // The page around as this world reaches it.
  const parentWindow = () => windowAround(1) ?? (frameCrossOrigin ? crossOriginParent : frameParent);
  // The pages further out (`top` and `parent.parent` in an iframe's iframe) and the iframes of iframes: each reached by the
  // way to it, `up` pages out, then `way`, the serials of the iframes in from there (`frame.far`), which is how the host
  // names who sent a message (__lily_far_message). (`top` was the page around: what a widget two iframes in posted to it
  // reached the iframe between them, and the page never heard it was ready.)
  const farWindows = { __proto__: null }; // way and relation -> its window
  const windowOut = (up) => {
    const out = up < pageAncestors.length ? up : pageAncestors.length || 1;
    return out === 1 ? parentWindow() : windowAround(out) ?? farWindow(out, '', pageAncestors[out - 1] !== 'null' && pageAncestors[out - 1] === G.location.origin);
  };
  const topWindow = () => windowOut(pageAncestors.length);
  // `element`: this page's iframe that the way begins in, when it goes in from here.
  function farWindow(up, way, same, element) {
    const key = up + '/' + way + (same ? '/same' : '');
    if (farWindows[key]) return farWindows[key];
    let proxy;
    const self = { get: () => proxy };
    const around = () => {
      if (way === '') return windowOut(up + 1);
      const first = S.apply(S.indexOf, way, [',']);
      let last = first;
      for (let i = first; i >= 0; i = S.apply(S.indexOf, way, [',', i + 1])) last = i;
      if (last < 0) return up === 0 ? G : windowOut(up);
      return last === first && up === 0 ? frameElementWindow(element) : farWindow(up, S.apply(S.slice, way, [0, last]), false, element);
    };
    const post = (message, targetOrigin, transfer) => {
      const target = postTarget(targetOrigin, transfer);
      const m = frameMessage(message, target.transfer);
      let answer;
      try { answer = hostCall('frame.far', up + '\n' + way + '\n' + target.origin + '\n' + m.text); } catch (e) { m.carried(undefined); throw e; }
      m.carried(answer);
    };
    const farWay = pageBy(up, way), farLocation = farLocationOf(farWay);
    // (Its iframes: known of the pages around this one alone.)
    const child = (k) => {
      const found = way === '' && k !== '' ? hostCall('frame.out', up + '\n' + k) : undefined;
      if (typeof found !== 'string' || found === '') return undefined;
      const [serial, relation, number] = hostLines(found);
      return relation === 'in' ? windowOut(up - 1) : windowNumbered(number) ?? farWindow(up, serial, relation === 'same');
    };
    const members = {
      window: self, self, frames: self, parent: { get: around }, top: { get: () => frameWorld ? topWindow() : G },
      location: { get: () => farLocation, set: (url) => sendWindow(farWay, url, {}) },
      postMessage: { value: function postMessage(message, targetOrigin, transfer) { postMessageArity(arguments.length, 'Window'); post(message, targetOrigin, transfer); } },
      close: { value: function close() {} },
      focus: { value: function focus() {} },
      blur: { value: function blur() {} },
      closed: { get: () => false },
      length: { get: () => way === '' ? +hostCall('frame.out', up + '\n') || 0 : 0 },
      opener: { get: () => null, set() {} },
    };
    if (same) {
      const page = Object.freeze(Object.defineProperties({}, members));
      proxy = new Proxy(page, {
        get: (t, k) => typeof k !== 'string' || k in t ? t[k] : child(k),
        has: (t, k) => k in t || typeof k === 'string' && child(k) !== undefined,
      });
    } else proxy = crossOriginObject('Window', members, child);
    return (farWindows[key] = proxy);
  }
  const frameElementWindow = (id) => {
    const element = id === '' || id === undefined ? 0 : N.byHostId(+id);
    return element ? windowOf(element) : null;
  };
  // A message of another world's (the page around this iframe's, or an iframe's page's) as this window's message
  // event, from `source`, with its ports; a messageerror when it cannot be read.
  function fireFrameMessage(origin, text, source) {
    const m = frameReceive(text);
    if (!m) { fireEvent(G, new MessageEvent('messageerror', { data: null, origin, source })); return; }
    fireEvent(G, postedMessage('message', { data: m.data, origin, source, ports: m.ports }));
  }
  // alert, confirm and prompt: a box of the system's, the script waiting for its answer ('message', lilyframe-host's): what
  // was typed, null when it was closed. Where nobody can answer (a capture, no such box here), a line in the console, and as
  // one closed. (The host names the page the box is from, and refuses an iframe from another site and a page that is left: a
  // realm of an iframe's own knows neither.)
  const askUser = (kind, text, value) => {
    const words = wordsSaid();
    const answer = hostCall('message', { kind, untitled: words.page, text: text.replace(/\r\n?/g, '\n'), value, cancel: words.cancel });
    if (typeof answer === 'string' && answer !== '') return answer[0] === '1' ? answer.slice(1) : null;
    hostCall('console', ['info', kind + ': ' + text]);
    return null;
  };
  const globals = {
    window: G, self: G, frames: G, top: realmParent ? realmParent.top : G, parent: realmParent || G, opener: null, frameElement: null, closed: false,
    document: documentObject, history, navigator: navigatorObject, screen: screenObject, console: consoleObject,
    performance: performanceObject, crypto: cryptoObject, customElements: (() => { allowConstruct++; try { return new CustomElementRegistry(); } finally { allowConstruct--; } })(),
    localStorage: makeStorage('local'), sessionStorage: makeStorage('session'), CSS, visualViewport: visualViewportObject, isSecureContext: true,
    crossOriginIsolated: false, origin: undefined, clientInformation: navigatorObject, styleMedia: { type: 'screen', matchMedium: (q) => evaluateMedia(q) },
    // (Nothing a window without scripts is asked to run later is run, a text nor a function: Blink's ScheduledAction.)
    setTimeout: (handler, delay, ...args) => (scriptless(mainDocument) ? nextTimer++ : addTimer(handler, delay, args, false)),
    setInterval: (handler, delay, ...args) => (scriptless(mainDocument) ? nextTimer++ : addTimer(handler, delay, args, true)),
    clearTimeout: clearTimer, clearInterval: clearTimer,
    requestAnimationFrame, cancelAnimationFrame,
    // An idle period of 10 ms of real time from when the callback runs: a loop that works while time remains (VS Code's
    // contributions instantiated "when idle") stops then and asks again, instead of running everything in one task.
    requestIdleCallback: (cb, options) => {
      const id = addTimer(() => {
        const end = Date.now() + 10;
        cb({ didTimeout: false, timeRemaining: () => Math.max(0, end - Date.now()) });
      }, options && options.timeout ? Math.min(1, options.timeout) : 1, [], false);
      timers.get(id).idle = true;
      return id;
    },
    cancelIdleCallback: clearTimer,
    structuredClone, postMessage, fetch, matchMedia, getComputedStyle, getSelection, reportError: (e) => reportException(e),
    atob: atobImpl, btoa: btoaImpl, Worker,
    alert: (...said) => { askUser('alert', said.length ? String(said[0]) : ''); },
    confirm: (...said) => askUser('confirm', said[0] === undefined ? '' : String(said[0])) !== null,
    prompt: (...said) => {
      const text = said[0] === undefined ? '' : String(said[0]);
      return askUser('prompt', text, said[1] === undefined ? '' : String(said[1]).replace(/[\r\n]/g, ''));
    },
    print() {}, stop() {}, focus() {}, blur() {}, close() {}, captureEvents() {}, releaseEvents() {},
    // On a gesture only, as browsers block popups (or with the host's `open-external`); the host decides what it opens
    // (http, https, mailto: lilyframe-host's external::allowed), and the bridge checks it natively too (trust.rs).
    open: (url, target) => {
      const href = url === undefined ? '' : new URL(String(url), documentBaseURL(mainDocument)).href;
      if (hasCapability('open-external') || consumeActivation()) {
        try { hostCall('open', '{"url":' + hostString(href) + ',"target":' + hostString(target ?? '_blank') + '}'); } catch (e) { hostCall('console', ['warn', String(e && e.message || e)]); }
      }
      return null;
    },
    scroll: (x, y) => scrollWindow(x, y, false), scrollTo: (x, y) => scrollWindow(x, y, false), scrollBy: (x, y) => scrollWindow(x, y, true),
    moveTo() {}, moveBy() {}, resizeTo() {}, resizeBy() {},
    EventTarget, Event, CustomEvent, UIEvent, MouseEvent, PointerEvent, KeyboardEvent, FocusEvent, ErrorEvent, PromiseRejectionEvent,
    MessageEvent, HashChangeEvent, PopStateEvent, StorageEvent, ProgressEvent, SubmitEvent, ToggleEvent, CommandEvent, PageTransitionEvent, PageRevealEvent, PageSwapEvent,
    Node, Element, CharacterData, Text, CDATASection, Comment, ProcessingInstruction, DocumentType, DocumentFragment, ShadowRoot, Attr,
    Document, HTMLDocument, XMLDocument, DOMImplementation, NodeList, HTMLCollection, NamedNodeMap, DOMTokenList, DOMStringMap,
    HTMLElement, HTMLUnknownElement, HTMLFormControlsCollection, HTMLOptionsCollection, RadioNodeList, FileList, SVGElement, SVGGraphicsElement,
    SVGGeometryElement, MathMLElement, CSSStyleDeclaration, CSSStyleSheet, StyleSheet, CSSRule, ...RULE_INTERFACES, CustomStateSet, ElementInternals, ValidityState, MediaQueryList, WindowControlsOverlay, WindowControlsOverlayGeometryChangeEvent, Selection, DataTransfer,
    DOMException, DOMRect, DOMRectReadOnly, DOMPoint, DOMPointReadOnly, DOMMatrix, DOMMatrixReadOnly, DOMQuad, WebKitCSSMatrix: DOMMatrix,
    SVGAnimatedString, SVGTransform, SVGTransformList, SVGLength, SVGPointList, SVGMatrix: DOMMatrix, SVGPoint: DOMPoint, SVGRect: DOMRect, DOMParser, XMLSerializer, NodeFilter, NodeIterator, TreeWalker,
    Range, StaticRange, AbstractRange,
    MutationObserver, MutationRecord, ResizeObserver, ResizeObserverEntry, IntersectionObserver, IntersectionObserverEntry, PerformanceObserver,
    AbortController, AbortSignal, MessageChannel, MessagePort, BroadcastChannel, CustomElementRegistry, Location, History, Storage,
    Sanitizer, Observable, Subscriber, URL, URLSearchParams, TextEncoder: TextEncoderImpl, TextDecoder: TextDecoderImpl, Blob, File, FileReader, FormData, ClipboardItem, ImageData, CanvasRenderingContext2D, CanvasGradient, CanvasPattern, Path2D, TextMetrics, Headers, Request,
    OffscreenCanvas, OffscreenCanvasRenderingContext2D, ImageBitmap, createImageBitmap,
    Response, XMLHttpRequest, XMLHttpRequestEventTarget, Image, Audio, Option, Window,
    FontFace, FontFaceSetLoadEvent, MediaMetadata, MediaSession, MediaDevices, Notification, TextTrack, TextTrackList, TextTrackCue, TextTrackCueList, VTTCue,
    WebSocket,
    ReadableStream, ReadableStreamDefaultReader, ReadableStreamBYOBReader, ReadableStreamDefaultController, ReadableByteStreamController,
    ReadableStreamBYOBRequest, WritableStream, WritableStreamDefaultWriter, WritableStreamDefaultController, TransformStream,
    TransformStreamDefaultController, CountQueuingStrategy, ByteLengthQueuingStrategy, TextEncoderStream, TextDecoderStream,
    WebKitMutationObserver: MutationObserver,
    Crypto, SubtleCrypto, CryptoKey,
    AnimationTimeline, DocumentTimeline, AnimationEffect, KeyframeEffect, Animation, CSSAnimation, CSSTransition, AnimationPlaybackEvent, ViewTransition, ViewTransitionTypeSet,
  };
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
  // `window.location = address` goes there, and nothing takes its place (WebIDL's [PutForwards=href, LegacyUnforgeable]):
  // written over as the other globals are, it went nowhere, and the page lost its `location`. (Fixed once this realm is
  // known to be a page's: a worker's has another, 0865-workers.js.)
  Object.defineProperty(G, 'location', {
    ...Object.getOwnPropertyDescriptor({ get location() { return location; }, set location(address) { location.href = address; } }, 'location'),
    enumerable: true, configurable: !realmParent,
  });
  // localStorage and sessionStorage: a SecurityError in an opaque origin's document (07-window.js's opaqueOrigin), read
  // only, as WebIDL's readonly attributes.
  for (const name of ['localStorage', 'sessionStorage']) {
    const storage = globals[name];
    Object.defineProperty(G, name, {
      get() {
        if (opaqueOrigin) refuseOpaque('read', name, 'Window', OPAQUE_SANDBOXED, "Storage is disabled inside 'data:' URLs.");
        return storage;
      },
      configurable: true, enumerable: false,
    });
  }
  // (An iframe's world's parent and top: the page around it, from its load on; this world's own until then.)
  // (Those of an iframe's page that is gone are null, and it is closed.)
  for (const name of ['parent', 'top']) {
    let own;
    Object.defineProperty(G, name, {
      get: () => own !== undefined ? own : ownHooks.dead ? null : realmParent ? (name === 'top' ? realmParent.top : realmParent) : !frameWorld ? G : name === 'top' ? topWindow() : parentWindow(),
      set: (v) => { own = v; },
      configurable: true, enumerable: false,
    });
  }
  Object.defineProperty(G, 'closed', { get: () => ownHooks.dead === true, configurable: true, enumerable: false });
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
  Object.defineProperty(G, 'origin', { get: () => ownOrigin(), configurable: true });
  Object.defineProperty(G, 'length', { get: () => N.elements(mainDocument, 1, 'iframe').length, configurable: true });
  Object.defineProperty(G, 'event', { get: () => currentEvent, set(v) { Object.defineProperty(G, 'event', { value: v, writable: true, configurable: true }); }, configurable: true });
  // A window's inner size is whole, as Edge 159 has a zoomed page's: to the nearest, but truncated where a CSS pixel is
  // smaller than the screen's.
  const wholeSize = (size) => (viewport[2] < 1 ? Math.trunc(size) : Math.round(size));
  for (const [name, index] of [['innerWidth', 0], ['innerHeight', 1], ['outerWidth', 0], ['outerHeight', 1], ['devicePixelRatio', 2]])
    Object.defineProperty(G, name, { get: () => (name[0] === 'i' ? wholeSize(viewport[index]) : viewport[index]), set(v) { Object.defineProperty(G, name, { value: v, writable: true, configurable: true }); }, configurable: true });
  Object.defineProperty(G, 'name', { get: () => frameName, set: (v) => { frameName = String(v); }, configurable: true });
  // An application's own: the computer's files, when the host gives them to this page (a site of this computer, as
  // VsCompiled's 'file' scheme uses them). Synchronous, as the host answers; an error has the code Node gives it
  // (ENOENT, EEXIST, ...). undefined when the host gives none.
  let lilyframeObject = null;
  // Handed once (the counter-check of 2026-11-25, R5): the first script of the document that reads `lilyframe` takes
  // it, and the global is gone (a script the page adds afterwards, injected HTML's, a library's find none); one nobody
  // took is gone once the document has loaded. An application takes it in its first script and keeps it to itself
  // (VsCompiled: workbench.html's module script). Each document the host loads is handed it again.
  let lilyframeHanded = false;
  const withdrawLilyframe = () => {
    lilyframeHanded = true;
    delete G.lilyframe;
  };
  // ---- The page's powers' requests (the counter-check 2 of 2026-11-25, R5-bis). A script of the page that does not
  // hold `lilyframe` (injected later, a library's) may still replace what its holder's calls would use: JSON.stringify,
  // Array.from, String, Math.max, an Object.prototype.toJSON, an iterator, a prototype's method or getter, a member put
  // on Object.prototype that an options object lacks. None of it is called here: each request is written by hand from
  // primitives (an argument that is not a string, a number or a boolean is refused), its strings quoted with
  // JSON.stringify as the DOM started (a primitive asks no toJSON), the options' members read as their own properties,
  // the bytes through functions taken then; the answers are read with JSON.parse as it was then. ----
  const powers = (() => {
    const R = Reflect.apply;
    const bindCall = Function.prototype.bind.bind(Function.prototype.call);
    const hasOwn = Object.prototype.hasOwnProperty, isArray = Array.isArray, keysOf = Object.keys, define = Object.defineProperty;
    const charCodeAt = bindCall(String.prototype.charCodeAt), fromCharCode = String.fromCharCode;
    const U8 = Uint8Array;
    const taProto = Object.getPrototypeOf(Uint8Array.prototype);
    const taLength = bindCall(Object.getOwnPropertyDescriptor(taProto, 'length').get);
    const taBuffer = bindCall(Object.getOwnPropertyDescriptor(taProto, 'buffer').get);
    const taByteOffset = bindCall(Object.getOwnPropertyDescriptor(taProto, 'byteOffset').get);
    const taByteLength = bindCall(Object.getOwnPropertyDescriptor(taProto, 'byteLength').get);
    const taSlice = bindCall(taProto.slice);
    const ErrorC = Error, TypeErrorC = TypeError;
    const mapGet = Map.prototype.get, mapSet = Map.prototype.set, mapDelete = Map.prototype.delete;
    const MapC = Map, PromiseC = Promise;
    const toBinary = nativeBinary, toBytes = nativeBytes, toBase64 = nativeBase64;
    const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
    const B64_VALUES = new Int16Array(128);
    for (let i = 0; i < 128; i++) B64_VALUES[i] = -1;
    for (let i = 0; i < 64; i++) B64_VALUES[charCodeAt(B64, i)] = i;
    const quote = (s) => hostStringify(s); // a primitive string's JSON
    // An options object's own member (never one put on Object.prototype).
    const own = (o, k) => (o !== null && typeof o === 'object' && R(hasOwn, o, [k]) ? o[k] : undefined);
    // A string argument (a number or a boolean as its text); anything else is refused: its conversion would call what
    // the page may have replaced.
    function text(v, what) {
      if (typeof v === 'string') return v;
      if (typeof v === 'number' || typeof v === 'boolean') return '' + v;
      throw new TypeErrorC('lilyframe: ' + what + ' must be a string');
    }
    const optional = (v, what) => (v === undefined || v === null ? '' : text(v, what));
    const int = (v) => (typeof v === 'number' ? v | 0 : 0);
    const atLeastOne = (v, fallback) => { const n = int(v); return n >= 1 ? (n > 4096 ? 4096 : n) : fallback; };
    // A list of strings' JSON, read by index (no iterator, no Array.from).
    function strings(list, what) {
      if (list === undefined || list === null) return '[]';
      if (!isArray(list)) throw new TypeErrorC('lilyframe: ' + what + ' must be an array of strings');
      let out = '[';
      for (let i = 0, n = list.length; i < n; i++) out += (i ? ',' : '') + quote(R(hasOwn, list, [i]) ? text(list[i], what) : '');
      return out + ']';
    }
    // An environment's JSON (its own keys, each value a string), or null.
    function environment(o) {
      if (o === undefined || o === null) return 'null';
      if (typeof o !== 'object') throw new TypeErrorC('lilyframe: env must be an object of strings');
      const keys = keysOf(o);
      let out = '{';
      for (let i = 0; i < keys.length; i++) out += (i ? ',' : '') + quote(keys[i]) + ':' + quote(text(o[keys[i]], 'env'));
      return out + '}';
    }
    // Bytes (a typed array's) as a binary string, natively when the engine can.
    function binaryOf(bytes) {
      const n = taLength(bytes);
      if (toBinary) return toBinary(bytes);
      const src = new U8(taBuffer(bytes), taByteOffset(bytes), taByteLength(bytes));
      let s = '';
      for (let i = 0; i < n; i++) s += R(fromCharCode, null, [src[i]]);
      return s;
    }
    function bytesOf(binary) {
      if (toBytes) return new U8(toBytes(binary));
      const out = new U8(binary.length);
      for (let i = 0; i < binary.length; i++) out[i] = charCodeAt(binary, i);
      return out;
    }
    function base64(binary) {
      let out = '';
      const n = binary.length;
      for (let i = 0; i < n; i += 3) {
        const a = charCodeAt(binary, i), b = i + 1 < n ? charCodeAt(binary, i + 1) : 0, c = i + 2 < n ? charCodeAt(binary, i + 2) : 0;
        const v = ((a & 255) << 16) | ((b & 255) << 8) | (c & 255);
        out += B64[v >> 18] + B64[(v >> 12) & 63] + (i + 1 < n ? B64[(v >> 6) & 63] : '=') + (i + 2 < n ? B64[v & 63] : '=');
      }
      return out;
    }
    function base64Bytes(bytes) {
      taLength(bytes);
      const src = new U8(taBuffer(bytes), taByteOffset(bytes), taByteLength(bytes));
      if (toBase64) return toBase64(src);
      const n = src.length;
      let out = '';
      const main = n - (n % 3);
      for (let i = 0; i < main; i += 3) {
        const v = (src[i] << 16) | (src[i + 1] << 8) | src[i + 2];
        out += B64[v >> 18] + B64[(v >> 12) & 63] + B64[(v >> 6) & 63] + B64[v & 63];
      }
      if (main < n) {
        const a = src[main], b = main + 1 < n ? src[main + 1] : 0;
        const v = (a << 16) | (b << 8);
        out += B64[v >> 18] + B64[(v >> 12) & 63] + (main + 1 < n ? B64[(v >> 6) & 63] : '=') + '=';
      }
      return out;
    }
    function unbase64Bytes(s) {
      const n = s.length;
      if (n === 0) return new U8(0);
      const out = new U8(((n * 3) >>> 2) + 3);
      let k = 0, acc = 0, bits = 0;
      for (let i = 0; i < n; i++) {
        const c = charCodeAt(s, i);
        const v = c < 128 ? B64_VALUES[c] : -1;
        if (v < 0) continue;
        acc = ((acc << 6) | v) & 0xffffff;
        bits += 6;
        if (bits >= 8) {
          bits -= 8;
          out[k++] = (acc >> bits) & 255;
        }
      }
      return k === out.length ? out : taSlice(out, 0, k);
    }
    function unbase64(s) {
      let out = '', acc = 0, bits = 0;
      for (let i = 0, n = s.length; i < n; i++) {
        const c = charCodeAt(s, i);
        const v = c < 128 ? B64_VALUES[c] : -1;
        if (v < 0) continue;
        acc = ((acc << 6) | v) & 0xffffff;
        bits += 6;
        if (bits >= 8) {
          bits -= 8;
          out += R(fromCharCode, null, [(acc >> bits) & 255]);
        }
      }
      return out;
    }
    // A text's UTF-8 as a binary string (a lone surrogate as U+FFFD, as TextEncoder has it).
    function utf8(s) {
      let out = '';
      for (let i = 0, n = s.length; i < n; i++) {
        let c = charCodeAt(s, i);
        if (c >= 0xd800 && c < 0xe000) {
          const d = c < 0xdc00 && i + 1 < n ? charCodeAt(s, i + 1) : 0;
          if (d >= 0xdc00 && d < 0xe000) {
            c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00);
            i++;
          } else {
            c = 0xfffd;
          }
        }
        if (c < 0x80) out += R(fromCharCode, null, [c]);
        else if (c < 0x800) out += R(fromCharCode, null, [0xc0 | (c >> 6), 0x80 | (c & 63)]);
        else if (c < 0x10000) out += R(fromCharCode, null, [0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)]);
        else out += R(fromCharCode, null, [0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)]);
      }
      return out;
    }
    // The host's answer, or the error it gives (its code as Node gives it: ENOENT, EEXIST, ...).
    function answer(op, arg, what) {
      const t = hostCall(op, arg);
      const r = t === undefined || t === '' ? undefined : hostParse(t);
      const code = r === undefined ? 'EIO' : r !== null && typeof r === 'object' && !isArray(r) ? own(r, 'e') : undefined;
      if (code) {
        const e = new ErrorC(code + ': ' + op + ' ' + what);
        define(e, 'code', { __proto__: null, value: '' + code, writable: true, configurable: true, enumerable: true });
        throw e;
      }
      return r;
    }
    const listeners = new Map(); // shell id -> { onData, onExit, decoder }
    const nodeListeners = new Map(); // Node program id -> { onStdout, onStderr, onMessage, onDisconnect, onExit, out, err }
    const pluginListeners = new Map(); // plugin name -> fn
    const dialogs = new Map(); // dialog id -> { resolve, save }
    let menuClicks = new Map(); // menu item id -> its click function
    let menuListener = null;
    return {
      own, text, optional, int, atLeastOne, strings, environment, binaryOf, bytesOf, base64, base64Bytes, unbase64, unbase64Bytes, utf8, answer, quote,
      listener: (id) => R(mapGet, listeners, [id]),
      listen: (id, l) => { R(mapSet, listeners, [id, l]); },
      unlisten: (id) => { R(mapDelete, listeners, [id]); },
      nodeListener: (id) => R(mapGet, nodeListeners, [id]),
      nodeListen: (id, l) => { R(mapSet, nodeListeners, [id, l]); },
      nodeUnlisten: (id) => { R(mapDelete, nodeListeners, [id]); },
      // A message's JSON (the page's own value: its toJSON is its own business), refused when it has none.
      messageJson: (v) => {
        const t = hostStringify(v);
        if (typeof t !== 'string') throw new TypeErrorC('lilyframe: a message must be a value JSON can write');
        return t;
      },
      pluginListener: (name) => R(mapGet, pluginListeners, [name]),
      pluginListen: (name, fn) => { R(mapSet, pluginListeners, [name, fn]); },
      pluginUnlisten: (name) => { R(mapDelete, pluginListeners, [name]); },
      isArray,
      TypeError: TypeErrorC,
      // A promise of the bridge's (the page's Promise may be replaced).
      promise: (executor) => new PromiseC(executor),
      dialogWait: (id, waiting) => { R(mapSet, dialogs, [id, waiting]); },
      dialogTake: (id) => { const w = R(mapGet, dialogs, [id]); R(mapDelete, dialogs, [id]); return w; },
      // The menu's click functions: a new map for each template, put in place once the host took the template.
      menuMap: () => new MapC(),
      menuPut: (map, id, fn) => { R(mapSet, map, [id, fn]); },
      menuUse: (map) => { menuClicks = map; },
      menuClick: (id) => R(mapGet, menuClicks, [id]),
      menuListen: (fn) => { menuListener = typeof fn === 'function' ? fn : null; },
      menuListener: () => menuListener,
    };
  })();
  // The host's batch of what the shells wrote: [[id, base64, exit|null], …] (read by index, parsed as the DOM started).
  const deliverPty = (text) => {
    let batch;
    try { batch = hostParse(text); } catch { return; }
    if (!powers.isArray(batch)) return;
    for (let i = 0; i < batch.length; i++) {
      const item = batch[i];
      if (!powers.isArray(item)) continue;
      const id = item[0], data = item[1], exit = item[2];
      const l = powers.listener(id);
      if (!l) continue;
      if (typeof data === 'string' && data) {
        const chunk = l.decoder.decode(powers.unbase64Bytes(data), { stream: true });
        if (chunk && l.onData) { try { l.onData(chunk); } catch (e) { reportException(e); } }
      }
      if (exit !== null && exit !== undefined) {
        powers.unlisten(id);
        const rest = l.decoder.decode();
        if (rest && l.onData) { try { l.onData(rest); } catch (e) { reportException(e); } }
        if (l.onExit) { try { l.onExit(exit); } catch (e) { reportException(e); } }
      }
    }
  };
  // The host's batch of what the Node programs gave: [[id, "o"|"e", base64], [id, "m", json], [id, "d"], [id, "x", code],
  // …], in the order each gave them (lilyframe-host's node.rs; read by index, parsed as the DOM started).
  const deliverNode = (text) => {
    let batch;
    try { batch = hostParse(text); } catch { return; }
    if (!powers.isArray(batch)) return;
    const call = (fn, value) => { if (typeof fn === 'function') { try { fn(value); } catch (e) { reportException(e); } } };
    for (let i = 0; i < batch.length; i++) {
      const item = batch[i];
      if (!powers.isArray(item)) continue;
      const id = item[0], kind = item[1], value = item[2];
      const l = powers.nodeListener(id);
      if (!l) continue;
      if (kind === 'o' || kind === 'e') {
        if (typeof value !== 'string' || !value) continue;
        const chunk = (kind === 'o' ? l.out : l.err).decode(powers.unbase64Bytes(value), { stream: true });
        if (chunk) call(kind === 'o' ? l.onStdout : l.onStderr, chunk);
      } else if (kind === 'm') {
        if (typeof value !== 'string') continue;
        let message;
        try { message = hostParse(value); } catch { continue; }
        call(l.onMessage, message);
      } else if (kind === 'd') {
        call(l.onDisconnect, undefined);
      } else if (kind === 'x') {
        powers.nodeUnlisten(id);
        const out = l.out.decode(), err = l.err.decode();
        if (out) call(l.onStdout, out);
        if (err) call(l.onStderr, err);
        call(l.onExit, typeof value === 'number' ? value : -1);
      }
    }
  };
  // The answer of a system dialog the page asked for: {id, canceled, paths} (lilyframe-host's `run_dialog`).
  const deliverDialog = (text) => {
    let a;
    try { a = hostParse(text); } catch { return; }
    if (a === null || typeof a !== 'object') return;
    if (a.files !== undefined) { filesChosen(a); return; }
    const waiting = powers.dialogTake(a.id);
    if (!waiting) return;
    const list = powers.isArray(a.paths) ? a.paths : [];
    const paths = [];
    for (let i = 0; i < list.length; i++) if (typeof list[i] === 'string') paths[paths.length] = list[i];
    const canceled = a.canceled === true || paths.length === 0;
    waiting.resolve(waiting.save ? { canceled, filePath: canceled ? '' : paths[0] } : { canceled, filePaths: canceled ? [] : paths });
  };
  // The items the user chose in the app's menu bar: [id, …], each to its click function, else to the page's listener.
  const deliverMenu = (text) => {
    let ids;
    try { ids = hostParse(text); } catch { return; }
    if (!powers.isArray(ids)) return;
    for (let i = 0; i < ids.length; i++) {
      const id = ids[i];
      if (typeof id !== 'string') continue;
      const entry = powers.menuClick(id);
      const listener = powers.menuListener();
      try {
        if (entry) entry.click(entry.item);
        else if (listener) listener(id);
      } catch (e) { reportException(e); }
    }
  };
  const deliverPlugin = (text) => {
    let batch;
    try { batch = hostParse(text); } catch { return; }
    if (!powers.isArray(batch)) return;
    for (let i = 0; i < batch.length; i++) {
      const item = batch[i];
      if (!powers.isArray(item)) continue;
      const name = item[0], payload = item[1];
      // (The main process's word on the page's localStorage is the DOM's, not the preload's: 07-window.js.)
      if (name === 'electron' && powers.isArray(payload)) {
        for (let k = 0; k < payload.length; k++) {
          const m = payload[k];
          if (m && m.t === 'storage') storageChanged(m);
          else if (m && m.t === 'fullscreen') windowFullscreen(m.on === true);
        }
      }
      const fn = typeof name === 'string' ? powers.pluginListener(name) : undefined;
      if (fn) { try { fn(payload); } catch (e) { reportException(e); } }
    }
  };
  // Only what the host granted the page (its `fs`, `pty` and `plugin` capabilities, caps.rs; audit 2026-11-25, C1): nothing
  // because the page came from a folder of this computer, nothing in an iframe's realm or a worker (which read no
  // capability), and an operation refused natively all the same (trust.rs) names the capability it lacks. Each request
  // written by `powers`, never with what the page may have replaced (R5-bis).
  const makeLilyframe = () => {
    if (lilyframeObject !== null) return lilyframeObject || undefined;
    if (realmParent || workerOptions) return undefined;
    // What the desktop around the window gives an app's page (lilyframe-host's desktop.rs): the system's dialogs, its
    // file manager, the app's menu bar, as Electron's `dialog`, `shell` and `Menu` give them.
    const desktopAnswer = hostJson('desktop.available', '');
    const desktop = desktopAnswer !== null && typeof desktopAnswer === 'object' ? desktopAnswer : {};
    if (!(hasCapability('fs') || hasCapability('pty') || hasCapability('node') || hasCapability('plugin') || desktop.dialog === true || desktop.menu === true)) return undefined;
    if (hasCapability('fs') && hostCall('fs.available', '') !== '1') {
      // (Asked before the host answers anything, while the page is being set up: asked again later.)
      return undefined;
    }
    const P = powers, q = powers.quote;
    const path = (p) => P.text(p, 'a path');
    const fs = Object.freeze({
      stat: (p) => { const t = path(p); return P.answer('fs.stat', t, t); },
      readdir: (p) => { const t = path(p); return P.answer('fs.readdir', t, t); },
      readFile: (p) => { const t = path(p); return P.unbase64Bytes(P.optional(P.own(P.answer('fs.read', t, t), 'b'), 'b')); },
      writeFile: (p, bytes, options) => {
        const t = path(p);
        P.answer('fs.write', '[' + q(t) + ',' + q(P.base64Bytes(bytes)) + ',' + (P.own(options, 'create') !== false) + ',' + (P.own(options, 'overwrite') !== false) + ']', t);
      },
      mkdir: (p) => { const t = path(p); P.answer('fs.mkdir', t, t); },
      delete: (p, options) => { const t = path(p); P.answer('fs.delete', '[' + q(t) + ',' + !!P.own(options, 'recursive') + ']', t); },
      rename: (from, to, options) => {
        const a = path(from), b = path(to);
        P.answer('fs.rename', '[' + q(a) + ',' + q(b) + ',' + !!P.own(options, 'overwrite') + ']', a);
      },
      copy: (from, to, options) => {
        const a = path(from), b = path(to);
        P.answer('fs.copy', '[' + q(a) + ',' + q(b) + ',' + !!P.own(options, 'overwrite') + ']', a);
      },
      home: () => hostCall('fs.home', '') || '',
    });
    // Shells on pseudo-terminals (an application's integrated terminal): spawn gives { id, pid }; what the shell
    // writes comes to listen's onData as text (UTF-8 decoded across chunks), its end to onExit with its code.
    const ptyInfo = hasCapability('pty') ? hostJson('pty.available', '') : undefined;
    const pty = ptyInfo && ptyInfo.available ? Object.freeze({
      info: () => ({ ...ptyInfo }),
      environment: () => hostJson('pty.env', '') || {},
      spawn: (options) => {
        const file = P.optional(P.own(options, 'file'), 'file');
        return P.answer('pty.spawn', '{"file":' + q(file) + ',"args":' + P.strings(P.own(options, 'args'), 'args') +
          ',"cwd":' + q(P.optional(P.own(options, 'cwd'), 'cwd')) + ',"cols":' + P.atLeastOne(P.own(options, 'cols'), 80) +
          ',"rows":' + P.atLeastOne(P.own(options, 'rows'), 24) + ',"env":' + P.environment(P.own(options, 'env')) + '}', file);
      },
      write: (id, data) => { hostCall('pty.write', P.int(id) + ' ' + P.base64(P.utf8(P.text(data, 'the text')))); },
      resize: (id, cols, rows) => { hostCall('pty.resize', P.int(id) + ' ' + P.atLeastOne(cols, 1) + ' ' + P.atLeastOne(rows, 1)); },
      kill: (id) => { hostCall('pty.kill', '' + P.int(id)); },
      listen: (id, onData, onExit) => {
        const n = P.int(id);
        P.listen(n, { __proto__: null, onData, onExit, decoder: new TextDecoderImpl('utf-8') });
        return () => P.unlisten(n);
      },
    }) : undefined;
    // Node programs on isolates of this process (an application's back-end; lilyframe-host's node.rs): start gives
    // { id }; listen's handlers get what it writes (onStdout, onStderr: text, UTF-8 decoded across chunks), what it
    // sends (onMessage: process.send's value), its disconnect and its end (onExit, its code). main and cwd are relative
    // to the site's folder; ipc (true unless false) gives it process.send and process.on('message').
    const nodeInfo = hasCapability('node') ? hostJson('node.available', '') : undefined;
    const node = nodeInfo && nodeInfo.available ? Object.freeze({
      info: () => ({ ...nodeInfo }),
      start: (options) => {
        const main = P.optional(P.own(options, 'main'), 'main');
        return P.answer('node.start', '{"main":' + q(main) + ',"args":' + P.strings(P.own(options, 'args'), 'args') +
          ',"cwd":' + q(P.optional(P.own(options, 'cwd'), 'cwd')) + ',"env":' + P.environment(P.own(options, 'env')) +
          ',"ipc":' + (P.own(options, 'ipc') !== false) + '}', main);
      },
      write: (id, data) => {
        const bytes = typeof data === 'string' ? P.base64(P.utf8(data)) : P.base64Bytes(data);
        return hostCall('node.write', P.int(id) + ' ' + bytes) === '1';
      },
      end: (id) => hostCall('node.end', '' + P.int(id)) === '1',
      send: (id, message) => hostCall('node.send', P.int(id) + ' ' + P.messageJson(message)) === '1',
      disconnect: (id) => hostCall('node.disconnect', '' + P.int(id)) === '1',
      kill: (id) => { hostCall('node.kill', '' + P.int(id)); },
      listen: (id, handlers) => {
        const n = P.int(id);
        P.nodeListen(n, {
          __proto__: null,
          onStdout: P.own(handlers, 'onStdout'), onStderr: P.own(handlers, 'onStderr'), onMessage: P.own(handlers, 'onMessage'),
          onDisconnect: P.own(handlers, 'onDisconnect'), onExit: P.own(handlers, 'onExit'),
          out: new TextDecoderImpl('utf-8'), err: new TextDecoderImpl('utf-8'),
        });
        return () => P.nodeUnlisten(n);
      },
    }) : undefined;
    let plugins;
    if (hasCapability('plugin')) {
      const names = hostJson('plugin.list', '');
      if (P.isArray(names) && names.length > 0) {
        const map = { __proto__: null };
        for (let i = 0; i < names.length; i++) {
          const pluginName = P.text(names[i], 'plugin');
          map[pluginName] = Object.freeze({
            call: (op, arg) => hostCall('plugin.call', pluginName + '\n' + P.text(op, 'op') + '\n' + P.optional(arg, 'arg')) ?? '',
            json: (op, arg) => P.answer('plugin.call', pluginName + '\n' + P.text(op, 'op') + '\n' + P.optional(arg, 'arg'), pluginName + '.' + P.text(op, 'op')),
            onEvent: (fn) => {
              P.pluginListen(pluginName, fn);
              return () => P.pluginUnlisten(pluginName);
            },
            toBase64: (bytes) => P.base64Bytes(bytes),
            fromBase64: (str) => P.unbase64Bytes(P.text(str, 'base64')),
          });
        }
        plugins = Object.freeze(map);
      }
    }
    // The system's open and save dialogs (Electron's dialog.showOpenDialog and showSaveDialog: their options, their
    // answers), on the user's gesture only: what the user chooses there is granted to the page (its `fs` folders).
    const TypeErrorC = P.TypeError;
    let nextDialog = 1;
    const showDialog = (op, options, save) => {
      const props = P.own(options, 'properties');
      const has = (name) => {
        if (!P.isArray(props)) return false;
        for (let i = 0; i < props.length; i++) if (props[i] === name) return true;
        return false;
      };
      const message = P.own(options, 'message');
      const id = nextDialog++;
      const request = '{"id":' + id +
        (save ? '' : ',"files":' + has('openFile') + ',"folders":' + has('openDirectory') + ',"multiple":' + has('multiSelections')) +
        ',"title":' + q(P.optional(message !== undefined && message !== null ? message : P.own(options, 'title'), 'title')) +
        ',"button":' + q(P.optional(P.own(options, 'buttonLabel'), 'buttonLabel')) +
        ',"defaultPath":' + q(P.optional(P.own(options, 'defaultPath'), 'defaultPath')) + '}';
      return P.promise((resolve, reject) => {
        let shown;
        // (The bridge's refusal, natively: no gesture, not the page itself.)
        try { shown = hostCall(op, request); } catch (e) {
          reject(new DOMException(e !== null && typeof e === 'object' && typeof e.message === 'string' ? e.message : 'The system\'s dialog was refused', 'NotAllowedError'));
          return;
        }
        if (shown !== '1') { reject(new DOMException('The system\'s dialog was not shown (one a gesture of the user\'s)', 'NotAllowedError')); return; }
        P.dialogWait(id, { __proto__: null, resolve, save });
      });
    };
    const dialog = desktop.dialog === true ? Object.freeze({
      showOpenDialog: (options) => showDialog('dialog.open', options, false),
      showSaveDialog: (options) => showDialog('dialog.save', options, true),
    }) : undefined;
    // A file shown in the system's file manager (Electron's shell.showItemInFolder): one of the granted folders'.
    const shell = desktop.reveal === true && hasCapability('fs') ? Object.freeze({
      showItemInFolder: (p) => { const t = path(p); P.answer('shell.reveal', t, t); },
    }) : undefined;
    // The app's menu bar (Electron's Menu.setApplicationMenu(Menu.buildFromTemplate(template))): its items' click
    // functions called when the user chooses them, an item with an id and no click given to onClick's listener.
    let menuSerial = 0;
    const TEXT_KEYS = ['label', 'role', 'type', 'accelerator', 'sublabel'];
    const FLAG_KEYS = ['enabled', 'checked', 'visible', 'registerAccelerator'];
    const template = (items, depth, clicks) => {
      if (!P.isArray(items)) throw new TypeErrorC('lilyframe.menu: a menu is an array of items');
      if (depth > 8) throw new TypeErrorC('lilyframe.menu: the submenus nest too deep');
      let out = '[';
      for (let i = 0, n = items.length; i < n; i++) {
        const item = items[i];
        if (item === null || typeof item !== 'object') throw new TypeErrorC('lilyframe.menu: a menu item is an object');
        let o = '';
        for (let k = 0; k < TEXT_KEYS.length; k++) {
          const v = P.own(item, TEXT_KEYS[k]);
          if (v !== undefined && v !== null) o += (o ? ',' : '') + q(TEXT_KEYS[k]) + ':' + q(P.text(v, TEXT_KEYS[k]));
        }
        for (let k = 0; k < FLAG_KEYS.length; k++) {
          const v = P.own(item, FLAG_KEYS[k]);
          if (typeof v === 'boolean') o += (o ? ',' : '') + q(FLAG_KEYS[k]) + ':' + v;
        }
        let id = P.own(item, 'id');
        id = id === undefined || id === null ? '' : P.text(id, 'id');
        const click = P.own(item, 'click');
        if (typeof click === 'function') {
          if (!id) id = 'lilyframe-menu-' + ++menuSerial;
          P.menuPut(clicks, id, { __proto__: null, click, item });
        }
        if (id) o += (o ? ',' : '') + '"id":' + q(id);
        const sub = P.own(item, 'submenu');
        if (sub !== undefined && sub !== null) o += (o ? ',' : '') + '"submenu":' + template(sub, depth + 1, clicks);
        out += (i ? ',' : '') + '{' + o + '}';
      }
      return out + ']';
    };
    const menu = desktop.menu === true ? Object.freeze({
      setApplicationMenu: (items) => {
        const clicks = P.menuMap();
        const text = template(items, 0, clicks);
        const t = hostCall('menu.set', text);
        if (t !== '1') {
          let why = 'the host refused the menu';
          try { const r = hostParse(t); if (r && typeof r.e === 'string') why = r.e; } catch {}
          throw new TypeErrorC('lilyframe.menu: ' + why);
        }
        P.menuUse(clicks);
      },
      onClick: (fn) => { P.menuListen(fn); },
    }) : undefined;
    // (Each part only when granted: an application probing `lilyframe.fs` finds none without `fs`.)
    lilyframeObject = Object.freeze(Object.assign({}, hasCapability('fs') ? { fs } : {}, pty ? { pty } : {}, node ? { node } : {}, plugins ? { plugins } : {},
      dialog ? { dialog } : {}, shell ? { shell } : {}, menu ? { menu } : {}));
    return lilyframeObject;
  };
  // (Its getter, taken before the first read, gives nothing once it is handed.)
  const defineLilyframe = () => {
    lilyframeHanded = false;
    Object.defineProperty(G, 'lilyframe', {
      get() {
        if (lilyframeHanded) return undefined;
        const o = makeLilyframe();
        if (o) withdrawLilyframe();
        return o;
      },
      configurable: true,
    });
  };
  defineLilyframe();
  // Where the window is scrolled: what the host reports (the user's wheel, keys, scrollbar, a restored position) and
  // what the scripts' scroll(), scrollTo() and scrollBy() make it (the host answering where it got).
  const windowScroll = { x: 0, y: 0 };
  function scrollWindow(x, y, by) {
    let left = typeof x === 'object' && x ? x.left : x;
    let top = typeof x === 'object' && x ? x.top : y;
    if (by) { left = windowScroll.x + finite(left); top = windowScroll.y + finite(top); }
    const to = [left === undefined ? windowScroll.x : finite(left), top === undefined ? windowScroll.y : finite(top)];
    // How far it scrolls is the layout's: what the page changed is laid out first (a script that adds content, then
    // scrolls to it).
    forceLayout();
    const r = hostJson('scroll', JSON.stringify([null, to[0], to[1]]));
    // (Below zero where the page goes on to the left or up, `direction: rtl`: the host says.)
    const [sx, sy] = Array.isArray(r) ? r : to.map((v) => Math.max(0, v));
    windowScrolledTo(sx, sy, true);
  }
  // The window is at (x, y): scrollX and scrollY, and a scroll event on the document at the next frame when it moved
  // (then scrollend: at once for a script's scroll, once the host's has come to rest).
  function windowScrolledTo(x, y, byScript = false) {
    if (x === windowScroll.x && y === windowScroll.y) return;
    windowScroll.x = x;
    windowScroll.y = y;
    invalidateLayoutCache();
    scrolled(documentObject, byScript);
  }
  for (const [name, axis] of [['scrollX', 'x'], ['scrollY', 'y'], ['pageXOffset', 'x'], ['pageYOffset', 'y']])
    Object.defineProperty(G, name, { get: () => windowScroll[axis], configurable: true });
  // (Where the host says its window is: '12 34'.)
  const windowAt = (axis) => { const at = hostCall('window.at', ''); return typeof at === 'string' ? Math.round(+at.split(' ')[axis]) || 0 : 0; };
  for (const [name, axis] of [['screenX', 0], ['screenY', 1], ['screenLeft', 0], ['screenTop', 1]]) Object.defineProperty(G, name, { get: () => windowAt(axis), configurable: true });

  // ---- Scripts: those of the page (run as the page is put in) and those script inserts. ----

  // What the element of a script says of it. An svg's script is a script as HTML's (Blink's ScriptLoader runs both), its file
  // named by its `href`, or `xlink:href`; but for `type` and `async` the words of HTML's say nothing there: not `src`, `defer`,
  // `nomodule`, `language`, `crossorigin` or `referrerpolicy` (Chromium 152).
  function scriptSays(id, name) {
    if (!isSvg(id, 'script')) return N.getAttr(id, name);
    return name === 'src' ? svgHref(id) : name === 'type' || name === 'async' ? N.getAttr(id, name) : null;
  }
  function scriptKind(id) {
    const type = scriptSays(id, 'type');
    const language = scriptSays(id, 'language');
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
      if (u.protocol === page.protocol && u.host === page.host && !u.hash) return (page.protocol === 'file:' ? fromSiteRoot(u.pathname, page.pathname) : u.pathname) + u.search;
    } catch { /* not a URL */ }
    return url;
  }
  // In a page of a folder, a path from the root (`/assets/index.js`, as Vite writes them) is from the site's folder, as it
  // is for a style sheet or a classic script. The module has its file's name, whichever way it is named: one module.
  function fromSiteRoot(path, page) {
    if (path.startsWith(page.slice(0, page.lastIndexOf('/') + 1))) return path;
    const root = hostCall('site.rooted', path);
    return root ? new URL(root).pathname.replace(/\/$/, '') + path.replace(OWN_DRIVE, '/') : path;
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
  const inlineNames = new Set(); // its inline modules, as the engine names them
  function resolutionsNow() {
    const page = currentURL();
    if (resolvedFor !== page) {
      resolvedModules.clear();
      moduleNames.clear();
      resolvedFor = page;
    }
    return page;
  }
  function resolveModule(specifier, base) {
    const page = resolutionsNow(), asker = base;
    // (Asked by the page's own code, an inline script's or a handler's: from its document's base URL, its `<base>` or, a
    // srcdoc's, the page around it. An address has no space in it.)
    if (base === page || base.endsWith(' (inline script)') || inlineNames.has(base)) base = sitePath(documentBaseURL(mainDocument));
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
    if (withCookies.size && withCookies.has(asker)) withCookies.add(name);
    const says = moduleSays.get(asker) ?? scriptsSay.get(asker);
    if (says !== undefined && !moduleSays.has(name)) moduleSays.set(name, says);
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
        try { baseURL = base.startsWith('/') ? new URL(base, currentURL()).href : new URL(base).href; } catch {
          // A classic script named by its src as written into a folder (`assets/js/planet.js`): its import() reads
          // against the script's own address, as the document's base URL reads that src (a module is named by its
          // address already). Any other name (`timer`, an inline script's): the document's base URL.
          baseURL = documentBaseURL(mainDocument);
          if (/\//.test(base)) try { baseURL = new URL(base.trim(), baseURL).href; } catch { /* the document's */ }
        }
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
  // A URL of the page's site as the host knows it: its path when it is a file of the page's origin (http, https, file),
  // the URL otherwise (a page of an Electron app's own scheme, `app://host/…`: the host asks the app for the address,
  // never a path of this disk).
  function sitePath(url) {
    try {
      const u = new URL(url);
      const page = new URL(currentURL());
      // (Its path as the disk has it: VS Code's file URIs encode the drive's colon, file:///c%3A/...)
      if (u.protocol === page.protocol && u.host === page.host && /^(https?|file):$/.test(page.protocol)) return (u.protocol === 'file:' ? decodeURIComponent(u.pathname) : u.pathname) + u.search;
    } catch { /* not a URL */ }
    return url;
  }
  // A script element's `src` as an address of its own (read against the document's base URL), or null when it is one
  // already or names none: what the host is asked for when the `src` as written is no file it knows (a script a script
  // added, `/assets/a.js` of a page of `app://host/`).
  function scriptAddress(src) {
    try {
      const href = new URL(src.trim(), documentBaseURL(mainDocument)).href;
      return href === src ? null : href;
    } catch { return null; }
  }
  // A module script's name by its `src`: its address's (moduleName), the `src` itself when it is none.
  const scriptModuleName = (src) => { try { return moduleName(new URL(src.trim(), documentBaseURL(mainDocument)).href); } catch { return src; } };
  // What the host is asked for a module with, in a page from the web and its documents of no address: its own words
  // (`module`, `script.load`), for its page reads what a module exports, another origin's only as CORS lets it: without
  // the user's cookies there (`module+`: with them), but for a script whose element says crossorigin="use-credentials",
  // and for what it imports (`withCookies`, by their names).
  const withCookies = new Set();
  const asksCookies = (id) => (scriptSays(id, 'crossorigin') || '').toLowerCase() === 'use-credentials';
  // (So is a script with a `crossorigin` attribute, whose errors its page reads.)
  const underCors = (id, module) => module || scriptSays(id, 'crossorigin') !== null;
  const asModule = (name, cookies) => (shared.network ? (cookies ? 'module+\n' : 'module\n') + name : name);
  // What an element says of its page to what it asks for (`referrerpolicy`): the host's own words before the name it is
  // asked by (`says origin`, 'script.load'), none for an element that says nothing, or no policy: the page's then
  // (metaReferrer). `older`: an img's, which has the words of older pages too (Chromium 152). A module's hold for what it
  // imports (`moduleSays`, by their names).
  const POLICIES = new Set(['no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url']);
  const OLDER_POLICIES = new Map([['never', 'no-referrer'], ['default', 'strict-origin-when-cross-origin'], ['always', 'unsafe-url'], ['origin-when-crossorigin', 'origin-when-cross-origin']]);
  const policyNamed = (word, older) => {
    if (word === null || word === '') return '';
    const name = asciiLower(word), policy = (older && OLDER_POLICIES.get(name)) || name;
    return POLICIES.has(policy) ? policy : '';
  };
  const policyOf = (id, older = false) => policyNamed(scriptSays(id, 'referrerpolicy'), older);
  // (And a link or a form of where it goes: `rel=noreferrer` over what a link's `referrerpolicy` says, which a form has not.
  // As in Chromium.)
  const policyToGo = (id) => (/(^|[\t\n\f\r ])noreferrer([\t\n\f\r ]|$)/i.test(N.getAttr(id, 'rel') ?? '') ? 'no-referrer' : isHtml(id, 'form') ? '' : policyOf(id));
  const saysOf = (id, older) => { const policy = shared.network ? policyOf(id, older) : ''; return policy === '' ? '' : 'says ' + policy + '\n'; };
  const moduleSays = new Map();
  // (What a classic script says, for its import(): by its name, never the policy of a module of the same address.)
  const scriptsSay = new Map();
  const importsSay = (id, name, module) => {
    if (shared.network && asksCookies(id)) withCookies.add(name);
    const says = saysOf(id);
    if (says !== '') (module ? moduleSays : scriptsSay).set(name, says);
    return name;
  };
  // An inline script's name: the page's, which they all share, but for one that says something of what it imports.
  const inlineName = (id) => currentURL() + (saysOf(id) !== '' || shared.network && asksCookies(id) ? ' ' + ++inlineModules : '') + ' (inline script)';
  const moduleAsked = (name, says = '', cookies = false) =>
    (moduleSays.get(name) ?? says) + asModule(name.startsWith('/') ? name : sitePath(name), cookies || withCookies.has(name));
  // The page says of itself what its last `<meta name=referrer>` does, put in or changed, whoever did it: one taken out
  // still holds, one that names no policy changes nothing (Chromium 152, HTMLMetaElement::ProcessContent).
  // (`pageSays`: what it says now, '' before any; null where the host is told by nobody, a worker's realm or an iframe's.)
  let pageSays = null;
  function metaReferrer(id) {
    if (pageSays === null || !isHtml(id, 'meta') || asciiLower(N.getAttr(id, 'name') ?? '') !== 'referrer' || N.root(id) !== mainDocument) return false;
    const policy = policyNamed(N.getAttr(id, 'content'), true);
    if (policy !== '') hostCall('page.policy', pageSays = policy);
    return policy !== '';
  }
  // (The number of the last one read that said one: a table puts before itself one it does not take, read after its cells'.)
  let metaRead = 0;
  // The modules this page has or has looked for, by their names (its module map): each is asked for and run once, whatever
  // names it first, a script element or an import; false for one that is not there, not looked for again (Chromium 152).
  const modulesHad = new Map();
  const missingErrors = new WeakMap(); // the error of a module that did not come -> its address
  // (Its script does not run, and no event of the window's says so: the console does, with the file and the script. Without it
  // a page came up without what its script makes, and nothing told why.)
  const saysMissing = (src, e) =>
    hostCall('console', ['error', `Failed to load the module ${missingErrors.get(e)}: the ${src === null ? 'inline script' : `script ${src}`} that imports it does not run.`]);
  // The module the engine has just asked the host for itself, in vain (`__lily_module_place`): not asked for again.
  let askedInPlace = null;
  // What came of a module the page has, for one more script that names it: an import of it by its very name (no import map
  // is read for a script's src).
  const moduleAgain = (name) => {
    resolutionsNow();
    resolvedModules.set('#again\u0000' + name, name);
    return evalScript(`import(${JSON.stringify(name)})`, '#again');
  };
  const moduleSources = (url) => {
    // (A blob: module is the page's own bytes, a data: one its URL's: VS Code's import map of its style sheets gives
    // each one a blob: module that adds its <link>.)
    const known = modulesHad.get(url) === false || askedInPlace === url;
    let code = known ? null : /^(blob|data):/i.test(url) ? workerScriptText(url) : hostCall('script.load', moduleAsked(url));
    askedInPlace = null;
    // (A module of a page of an Electron app's own scheme is named by its path too, which the host reads as one of this
    // disk: its address is what it is asked for then, as a script element's.)
    if ((code === undefined || code === null) && modulesHad.get(url) !== false && url.startsWith('/') && !/^(https?|file):/i.test(currentURL())) {
      try { code = hostCall('script.load', new URL(url, currentURL()).href); } catch { /* not a URL */ }
    }
    // (Blink's words.)
    const there = code !== undefined && code !== null;
    modulesHad.set(url, there);
    if (there) return code;
    const address = url.startsWith('/') && /^https?:/i.test(currentURL()) ? new URL(url, currentURL()).href : url;
    const error = new TypeError(`Failed to fetch dynamically imported module: ${address}`);
    missingErrors.set(error, address);
    throw error;
  };
  // Scripts a page from the web will load soon, asked of the host now, all at once (`script.ahead`): its Electron main
  // process fetches them at the same time, each `script.load` then taking its answer, as Chromium fetches a module graph
  // (a module's imports as soon as it is compiled, __lily_module_ahead) and a page's preloads and deferred scripts.
  // Before, each was fetched when it was loaded, one after the other: Claude's sign-in page spent 7 s of a white window
  // on its 174 modules, and its challenge's frame (on the same thread) stood still while 137 more came. Names as
  // moduleSources is given them (a site path, or a URL). Nothing for a page of this disk or of an app's own scheme.
  function scriptsAhead(names, module, cookies, says = '') {
    if (!/^https?:/i.test(currentURL())) return;
    const srcs = [];
    for (const name of names) {
      if (typeof name !== 'string' || name === '' || /^(blob|data):/i.test(name)) continue;
      srcs.push(module ? moduleAsked(name, says, cookies) : says + (name.startsWith('/') ? name : sitePath(name)));
    }
    if (srcs.length) try { hostCall('script.ahead', srcs); } catch { /* a host without it */ }
  }
  // An element's script asked ahead: a `<link rel=modulepreload>` (or `rel=preload as=script`), a `<script src>` the
  // parser runs later (a module, a deferred or async one). Its address as the document's base URL reads it.
  function elementAhead(id) {
    let href = null, module = false;
    if (isHtml(id, 'link')) {
      const rel = (N.getAttr(id, 'rel') || '').toLowerCase().split(/\s+/);
      if (rel.includes('modulepreload') || (rel.includes('preload') && (N.getAttr(id, 'as') || '').trim().toLowerCase() === 'script')) href = N.getAttr(id, 'href');
      module = rel.includes('modulepreload');
    } else if (isScriptElement(id)) {
      href = scriptSays(id, 'src');
      module = scriptKind(id) === 'module';
    }
    if (href === null || href.trim() === '' || inDocument(id) !== mainDocument) return;
    let url;
    try { url = new URL(href.trim(), documentBaseURL(mainDocument)).href; } catch { return; }
    scriptsAhead([url], underCors(id, module), asksCookies(id), saysOf(id));
  }
  // An icon a script gave the loaded document (a page counting its messages on its icon): said anew.
  function iconMoved(id) {
    if (readyState !== 'loading' && /(^|\s)icon(\s|$)/i.test(N.getAttr(id, 'rel') || '') && inDocument(id) === mainDocument) reportIcons();
  }
  // `nested`: run from a script of the page (one it inserts, its text in it), which goes on after it: what it promised
  // waits for the outermost one's end. Any other ends with its microtask checkpoint, still `document.currentScript`, and
  // before its `load`, as HTML's "clean up after running script" is a part of running it: Next.js reads the address of
  // its files from the element of the last of its chunks, in what that chunk's coming resolves.
  // (`put`: the address and the text the element had when it was put in, for one that runs later: what a script makes of them
  // since is not run.)
  // What an element says its file is (`integrity`), before the name it asks by (`held sha256-…`, `cors` when it asks under CORS): the host gives it that
  // file or none (lilyframe-compiler's integrity.rs). '' for one that says nothing that counts.
  const heldTo = (id, cors) => {
    const said = (N.getAttr(id, 'integrity') ?? '').replace(/[\t\n\f\r ]+/g, ' ').trim();
    return said !== '' && hostCall('integrity.says', said) === '1' ? `held ${cors ? 'cors ' : ''}${said}\n` : '';
  };
  function runScriptElement(id, module, nested, put) {
    if (scriptless(N.owner(id))) return false;
    const previous = currentScript;
    currentScript = module || shadowRoots.has(N.root(id)) ? null : wrap(id);
    let code, name, asked, foreign = false;
    const src = put ? put.src : scriptSays(id, 'src'), text = put?.text;
    // (A file that is not there is told where it would have run, before the script after it; an address with nothing in it, for
    // which nothing is asked, in a task. As in Chromium.)
    const missing = () => {
      currentScript = previous;
      if (src?.trim()) fireLoadOrError(id, 'error');
      else queueTask(() => fireLoadOrError(id, 'error'));
      return false;
    };
    if (src !== null && src.trim() === '') return missing();
    // A module is named by its address, as the modules it imports are: they are read against it (`js/main.mjs`, importing
    // `./dep.mjs`), and one a script and an import name is one module.
    const had = module && src !== null ? modulesHad.get(name = scriptModuleName(src)) : undefined;
    if (had === false) return missing();
    if (src !== null && !had) {
      name ??= src;
      const held = isHtml(id, 'script') ? heldTo(id, underCors(id, module)) : '';
      let why;
      if (/^\s*data:/i.test(src)) {
        const r = hostFetch(src.trim(), 'GET', new Headers(), null);
        code = r ? new TextDecoderImpl().decode(r.bytes) : null;
      } else if (/^\s*blob:/i.test(src)) {
        // (Its bytes are the page's own: `text`, those it had as the script was put in the page, which may let go of the
        // address at once, as in Chromium.)
        code = text ?? workerScriptText(src.trim());
      } else {
        // (A page from the web's by its address; as written, it is one of the folder the page is kept in.)
        // (Its text goes from the host to the engine through this one variable: nothing a page can replace is given it.)
        const cors = shared.network === true && underCors(id, module);
        const first = cors ? asModule(comingName(src), asksCookies(id)) : networkPage ? comingName(src) : src;
        code = hostCall('script.load', held + (asked = saysOf(id) + first));
        const address = code === undefined || code === null ? scriptAddress(src) : null;
        const again = address === null || cors ? null : networkPage ? src : sitePath(address);
        if (again !== null && again !== first) code = hostCall('script.load', held + (asked = again));
        if (held !== '' && typeof code !== 'string') why = hostCall('integrity.why', '');
        foreign = shared.network === true && !cors && typeof code === 'string' && hostCall('script.foreign', asked) === '1';
        if (foreign) foreignScripts[name] = true;
      }
      // (A text the page has already, held to the same.)
      if (held !== '' && typeof code === 'string' && /^\s*(?:data|blob):/i.test(src)) {
        why = hostCall('integrity.why', `${held.slice(held.startsWith('held cors ') ? 10 : 5, -1)}\n${code}`);
        if (why) code = null;
      }
      if (code === undefined || code === null) {
        hostCall('console', ['error', why || `Failed to load the script ${src}.`]);
        if (module) modulesHad.set(name, false);
        return missing();
      }
      if (module) modulesHad.set(name, true);
    } else if (src === null) {
      name = module ? currentURL().split('#')[0] + '#inline-module-' + ++inlineModules : inlineName(id);
      if (module) inlineNames.add(name);
      code = text ?? N.string(id, 4);
      // (No event says so to the page: HTML's « prepare the script element » ends there.)
      if (textRefused('script', code, N.getAttr(id, 'nonce'), nested || put !== undefined)) { currentScript = previous; return false; }
    }
    importsSay(id, name, module);
    const outer = foreignRuns;
    let whole = true;
    foreignRuns = foreign;
    try {
      // (`asked`: whose answer it is, whatever `src` the page gave it.)
      // (A module that imports one that is not there does not run: its script's `error` event says so, not the window's.)
      if (had) {
        const told = (kind) => queueTask(() => fireLoadOrError(id, kind));
        moduleAgain(name).then(() => told('load'), (e) => { if (missingErrors.has(e)) { saysMissing(src, e); return told('error'); } reportException(e); told('load'); });
      } else {
        const evaluation = evalScript(code, name, module, asked);
        // A module evaluates to a promise: its rejection is the module script's error.
        if (module && evaluation && typeof evaluation.then === 'function') evaluation.then(undefined, reportException);
      }
    } catch (e) {
      whole = !module || !missingErrors.has(e);
      if (whole) reportException(e);
      else saysMissing(src, e);
    }
    foreignRuns = outer;
    if (!whole) return missing();
    if (!nested) checkpoint();
    currentScript = previous;
    return src !== null && !had;
  }
  // The scripts with a src a page from the web inserted, their files on their way (`script.coming`): each runs in a task
  // of its own once its file is there, the page going on meanwhile, as in a browser; those the page made not `async`
  // in the order they were inserted. (Elsewhere a file is read at once: the script runs in the next task.)
  const askedName = (id, src, module) => saysOf(id) + (underCors(id, module) ? asModule(comingName(src), asksCookies(id)) : comingName(src));
  const comingName = (src) => (src = src.trim(), src.startsWith('/') || /^https?:/i.test(src) ? src : sitePath(scriptAddress(src) || src));
  // (An inline module too, in its turn: it runs in a task, never inside the insertion.)
  function runInsertedScript(id, module) {
    const src = scriptSays(id, 'src')?.trim() ?? null, text = src === null ? N.string(id, 4) : /^blob:/i.test(src) ? workerScriptText(src) : undefined;
    const run = () => { if (runScriptElement(id, module, false, { src, text })) fireLoadOrError(id, 'load'); };
    const ordered = isHtml(id, 'script') && wrap(id).async === false;
    const file = /^https?:/i.test(currentURL()) && src !== null && src !== '' && !/^(blob|data):/i.test(src) && !(module && modulesHad.has(scriptModuleName(src)));
    const name = file ? askedName(id, src, module) : null;
    const coming = file ? hostJson('script.coming', [name]) : null;
    if ((coming && coming[0]) || (ordered && comingScripts.some((s) => s.ordered))) comingScripts.push({ name, ordered, run });
    else queueTask(run);
  }
  comingScriptsPoll = () => {
    // (Without a name, one that waits for those before it alone.)
    const files = comingScripts.filter((s) => s.name !== null);
    const coming = files.length ? hostJson('script.coming', files.map((s) => s.name)) : null;
    const onTheirWay = new Set(files.filter((s, i) => coming && coming[i]));
    let held = false;
    comingScripts = comingScripts.filter((s) => {
      const waits = onTheirWay.has(s) || (s.ordered && held);
      if (waits) held ||= s.ordered;
      else queueTask(s.run);
      return waits;
    });
  };
  // A script element inserted by script runs (once) when it is connected, unless the page's parse put it there.
  {
    const previous = connectedSteps;
    connectedSteps = (id) => {
      previous(id);
      if (!isScriptElement(id) || alreadyStarted.has(id) || parserInserted.has(id)) return;
      const its = inDocument(id);
      // (Put where nothing runs, it is no script any more, wherever it goes next.)
      if (scriptless(its)) alreadyStarted.add(id);
      if (its !== mainDocument || scriptless(its)) return;
      const kind = scriptKind(id);
      if (!kind) return;
      // An import map a script inserts is registered then, as HTML's are, merged with those before it (VS Code's
      // workbench maps each style sheet it imports so); one with src is an error, as in a browser.
      if (kind === 'importmap') {
        alreadyStarted.add(id);
        if (scriptSays(id, 'src') !== null) queueTask(() => fireLoadOrError(id, 'error'));
        else addImportMap(N.string(id, 4));
        return;
      }
      if (scriptSays(id, 'src') === null && N.string(id, 4) === '') return;
      alreadyStarted.add(id);
      if (kind === 'classic' && scriptSays(id, 'nomodule') !== null) return;
      if (scriptSays(id, 'src') !== null || kind === 'module') runInsertedScript(id, kind === 'module');
      else runScriptElement(id, false, true);
    };
    const previousChildren = childrenChanged;
    childrenChanged = (parent) => {
      previousChildren(parent);
      // A script given its text after being connected runs then.
      if (isScriptElement(parent) && !alreadyStarted.has(parent) && !parserInserted.has(parent) && isConnected(parent)) connectedSteps(parent);
    };
  }
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      handlerAttributeChanged(e, local, ns, value);
      if (old === null && ((local === 'src' && ns === null && isHtml(e, 'script')) || (local === 'href' && (ns === null || ns === XLINK_NS) && isSvg(e, 'script'))) && !alreadyStarted.has(e) && !parserInserted.has(e) && isConnected(e)) connectedSteps(e);
      if (ns === null && local === 'value' && isHtml(e, 'input')) {
        if (controls.get(e)?.kept !== undefined) controls.get(e).kept = undefined;
        hostProperty(e, 'value', fieldText(e));
      }
      if (ns === null && local === 'type') forgetShown(e);
      if (ns === null && (local === 'min' || local === 'max' || local === 'step') && isSlider(e)) sliderChanged(e, local, old);
    };
  }
  // A link the page's source holds, once it is in its place; and the events of those, which the window's own `load` waits
  // for, once the page is read.
  let linkInserted = () => {};
  let settlePageLinks = () => {};
  // A style sheet link fires `load` once its sheet is fetched and `error` when it cannot be, as Chromium's does: when it
  // is connected to the page's document with an href and `stylesheet` among its rel, and again when its href or rel
  // changes while it is. Scripts wait for it: rspack's and webpack's CSS chunk loading settles a chunk's promise in its
  // link's onload (Fluxer's app never mounted, its chunks' promises pending), and Vite's preload helper. The host lays the
  // sheet out itself; the bridge only asks it whether it has the file (`resource.exists`), as for an image.
  // A link of the page's own source has its event too (`linkInserted`): `media="print" onload="this.media='all'"` is how
  // many sites have a sheet not hold their page back (Google's « Gmail » and « Images » stayed hidden without it), and
  // `rel="preload" as="style" onload="this.rel='stylesheet'"` the other one.
  // What a page of the web asks ahead (`preload` of a sheet, a script or a picture, `modulepreload`) is asked for in the
  // words of what will read it, and has the event of its answer: `error` for one of 404 or 500, or that never came.
  {
    const sheetRequests = new Map();
    const relOf = (id) => ` ${(N.getAttr(id, 'rel') || '').toLowerCase().replace(/[\t\n\f\r]/g, ' ')} `;
    const sheetLink = (id) => {
      if (!isHtml(id, 'link') || inDocument(id) !== mainDocument) return false;
      const rel = relOf(id);
      if (rel.includes(' stylesheet ')) return N.getAttr(id, 'disabled') === null;
      if (rel.includes(' modulepreload ')) return shared.network === true;
      return rel.includes(' preload ') && /^(audio|document|embed|fetch|font|image|object|script|style|track|video|worker)$/i.test(N.getAttr(id, 'as') || '');
    };
    // (A sheet of another medium, or one only asked ahead, the host has not read: it is not asked to for the event.)
    const readNow = (id) => {
      const media = N.getAttr(id, 'media');
      return relOf(id).includes(' stylesheet ') && (!media || !media.trim() || matchMedia(media).matches);
    };
    // What a file asked ahead is asked for with in a page of the web, null for one that is not asked (a font, a film).
    const aheadName = (id, href) => {
      const rel = relOf(id), as = (N.getAttr(id, 'as') || '').trim().toLowerCase();
      const module = rel.includes(' modulepreload ');
      if (shared.network !== true || rel.includes(' stylesheet ') || !(module || /^(style|script|image)$/.test(as))) return null;
      let url;
      try { url = new URL(href, documentBaseURL(mainDocument)).href; } catch { return null; }
      if (!/^https?:/.test(url)) return null;
      if (module || as === 'script') return underCors(id, module) ? moduleAsked(sitePath(url), saysOf(id), asksCookies(id)) : saysOf(id) + sitePath(url);
      if (as === 'style') return sheetName(id, url);
      const cors = N.getAttr(id, 'crossorigin');
      return saysOf(id) + (cors === null ? 'image\n' : asciiLower(cors) === 'use-credentials' ? 'image cors+\n' : 'image cors\n') + url;
    };
    // (Of the web: a page of an app's own scheme asks for its sheets by their paths.)
    const sheetName = (id, url) => saysOf(id) + 'sheet\n' + url;
    const said = (answer) => answer !== '0' && answer !== 0 && answer !== false;
    const linkEvent = (id, href) => {
      const ahead = aheadName(id, href);
      const good = ahead !== null ? said(hostCall('resource.exists', ahead)) : !readNow(id) || sheetExists(id, href);
      const why = good || heldTo(id, false) === '' ? null : hostCall('integrity.why', '');
      if (why) hostCall('console', ['error', why]);
      fireLoadOrError(id, good ? 'load' : 'error');
    };
    const sheetExists = (id, href) => {
      let url, page;
      try {
        url = new URL(href, documentBaseURL(mainDocument));
        page = new URL(currentURL());
      } catch { return false; }
      if (url.protocol === 'data:') return true;
      if (url.protocol === 'blob:') return blobURLs.has(url.href);
      // (Another origin's, in a page that is not the web's: the bridge cannot tell, and says it loaded.)
      if ((url.protocol !== page.protocol || url.host !== page.host) && !(shared.network === true && /^https?:$/.test(url.protocol))) return true;
      return said(hostCall('resource.exists', heldTo(id, N.getAttr(id, 'crossorigin') !== null) + (shared.network ? sheetName(id, sitePath(url.href)) : sitePath(url.href))));
    };
    // A sheet of the web, or what is asked ahead, still on its way: its event waits for it, as the window's `load` does for
    // a sheet, and the page goes on meanwhile.
    const linkComing = (id, href) => {
      if (!/^https?:/i.test(currentURL())) return null;
      let name = aheadName(id, href);
      if (name === null) {
        if (!readNow(id)) return null;
        try { name = new URL(href, documentBaseURL(mainDocument)).href; } catch { return null; }
        if (!/^https?:/.test(name)) return null;
        if (shared.network) name = sheetName(id, name);
      }
      const coming = hostJson('script.coming', [name]);
      return coming && coming[0] ? name : null;
    };
    const whenCome = (id, name, come) => {
      const holds = readyState !== 'complete' && relOf(id).includes(' stylesheet ');
      if (holds) asyncComing++;
      comingScripts.push({ name, ordered: false, run: () => { come(); if (holds && --asyncComing === 0 && loadWaits && !loadHeld()) readOn(); } });
    };
    const loadSheet = (id) => {
      const href = N.getAttr(id, 'href');
      if (href === null || href.trim() === '' || !sheetLink(id)) return;
      const n = (sheetRequests.get(id) || 0) + 1;
      sheetRequests.set(id, n);
      const come = () => {
        if (sheetRequests.get(id) !== n) return;
        sheetRequests.delete(id);
        if (sheetLink(id)) linkEvent(id, href);
      };
      const name = linkComing(id, href);
      if (name === null) queueTask(come);
      else whenCome(id, name, come);
    };
    const pageLinks = [];
    linkInserted = (id) => {
      if (!sheetLink(id)) return;
      pageLinks.push(id);
      const ahead = aheadName(id, N.getAttr(id, 'href') || '');
      if (ahead !== null) try { hostCall('script.ahead', [ahead]); } catch { /* a host without it */ }
    };
    settlePageLinks = () => {
      for (const id of pageLinks.splice(0)) {
        // (One a script changed meanwhile has asked for its event by itself.)
        const href = N.getAttr(id, 'href');
        if (href === null || href.trim() === '' || sheetRequests.has(id) || !sheetLink(id)) continue;
        // (A sheet the page was read with has come; one asked ahead may be on its way still.)
        const name = aheadName(id, href) === null ? null : linkComing(id, href);
        if (name !== null) { whenCome(id, name, () => { if (sheetLink(id)) linkEvent(id, href); }); continue; }
        linkEvent(id, href);
        checkpoint();
      }
    };
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      metaReferrer(id);
      loadSheet(id);
    };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      if (ns === null && (local === 'content' || local === 'name') && old !== value) metaReferrer(e);
      if (ns === null && (local === 'href' || local === 'rel' || (local === 'disabled' && value === null)) && old !== value && isConnected(e)) loadSheet(e);
    };
  }
  // A `<link rel=modulepreload>` a script adds (Vite's preload helper, before a dynamic import: the modules it will
  // need), or whose href or rel it changes, has its module asked ahead (elementAhead).
  {
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (isHtml(id, 'link')) { elementAhead(id); iconMoved(id); }
    };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      if (ns === null && (local === 'href' || local === 'rel' || local === 'as') && old !== value && isHtml(e, 'link') && isConnected(e)) { elementAhead(e); iconMoved(e); }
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
  // The document's parser at work (a script it runs may write in it), and its tree being read, a wait for a script's file
  // in it included.
  let parsing = false, treeRead = false;
  // The document being read (readPage), null once it is loaded; the host told that it waits for scripts on their way;
  // the async ones among them, which its load event waits for; whether it is there.
  let pageRead = null, readWaits = false, asyncComing = 0, loadWaits = false;
  let readTurn = 0;
  // Whether the page, still read, sent itself elsewhere (Chromium 152, HTML's "abort a document"): none of its scripts not
  // run yet runs, it is `complete` then and there, and neither DOMContentLoaded nor `load` comes, even when there is
  // nothing to show where it goes. What it set going goes on. (Its elements are all put in, unlike there: the host draws them.)
  let readStopped = false;
  beingRead = () => pageRead !== null && !readStopped;
  stopReading = () => {
    if (!beingRead()) return;
    readStopped = true;
    readyState = 'complete';
    fireEvent(documentObject, new Event('readystatechange'));
    loadMayCome();
  };
  // Whether the page's `load` waits for its pictures and its iframes too (a page on the real time, `liveClock`: a capture
  // draws what is there).
  let holdsLoad = false, loadAsked = false;
  const loadHeld = () => !readStopped && (asyncComing > 0 || (holdsLoad && (picturesHoldLoad() || framesHoldLoad() || hostCall('load.awaits', '') === '1')));
  loadMayCome = () => {
    if (!loadWaits || loadAsked) return;
    loadAsked = true;
    queueTask(() => {
      loadAsked = false;
      if (loadWaits && !loadHeld()) readOn();
    });
  };
  const parseInsertedByScript = [];
  // What the attributes of the element `buildNode` made ask for besides being set (buildChildren): a name the window
  // gives (1), pictures (2), a handler's text (4), a customized built-in (8), the focus (16).
  let modelAsks = 0;
  // The page's body in its model, and its element when a script of the head opened it by what it wrote, before the
  // model's was reached (openBody), with what its attributes ask for.
  let bodyModel = null, openedBody = 0, openedAsks = 0;
  function openBody() {
    const there = bodyOf(mainDocument), html = documentElementOf(mainDocument);
    if (there || !bodyModel || !html) return there;
    openedBody = buildNode(bodyModel, HTML_NS);
    openedAsks = modelAsks;
    N.setRecording(false);
    N.insert(html, openedBody, 0);
    N.setRecording(true);
    if (registered.size) queueChildList(html, [openedBody], [], N.prev(openedBody), 0);
    return openedBody;
  }
  function buildNode(n, ns) {
    modelAsks = 0;
    if (!('t' in n)) {
      const t = N.createText(mainDocument, 3, String(n.x ?? ''));
      N.setHostId(t, n.i);
      return t;
    }
    let tag = String(n.t);
    const elementNs = parsedNs(ns, tag);
    if (elementNs === SVG_NS) tag = SVG_TAG_CASE.get(tag) || tag;
    const e = N.createElement(mainDocument, elementNs, tag);
    N.setHostId(e, n.i);
    const attributes = n.a || {};
    for (const k of Object.keys(attributes)) {
      const v = attributes[k];
      if (k === 'id' || k === 'name') modelAsks |= 1;
      else if (k === 'style') modelAsks |= 2;
      else if (k === 'is') modelAsks |= 8;
      else if (k.charCodeAt(0) === 111 && k.charCodeAt(1) === 110) modelAsks |= 4;
      else if (k === 'autofocus') modelAsks |= 16;
      if (elementNs === HTML_NS && k.charCodeAt(0) !== 120) N.setAttr(e, k, String(v));
      else if (elementNs === SVG_NS && SVG_ATTR_CASE.has(k)) N.setAttrNS(e, '', SVG_ATTR_CASE.get(k), String(v));
      else if (k.startsWith('xlink:')) N.setAttrNS(e, XLINK_NS, k, String(v));
      else if (k === 'xmlns' || k.startsWith('xmlns:')) { if (elementNs !== HTML_NS) N.setAttrNS(e, XMLNS_NS, k, String(v)); else N.setAttr(e, k, String(v)); }
      else if (k.startsWith('xml:') && elementNs !== HTML_NS) N.setAttrNS(e, XML_NS, k, String(v));
      else N.setAttr(e, k, String(v));
    }
    if (n.r !== undefined && n.r !== '') N.insert(e, N.createText(mainDocument, 3, String(n.r)), 0);
    return e;
  }
  // The model has the names alone: where an element's children are, as the HTML parser sees it (a namespace, or one of two
  // places of MathML's), and the namespace it gives an element of that name there (the HTML Standard, 13.2.6 and
  // 13.2.6.5: the children of a MathML text integration point are HTML's but for two, an annotation-xml's svg is SVG's).
  const MATHML_TEXT = 'mathml text', MATHML_ANNOTATION = 'mathml annotation';
  const childNs = (e, ns) => {
    if (ns === HTML_NS) return ns;
    const name = localNameOf(e);
    if (ns === SVG_NS) return name === 'foreignObject' || name === 'desc' || name === 'title' ? HTML_NS : ns;
    if (name === 'mi' || name === 'mo' || name === 'mn' || name === 'ms' || name === 'mtext') return MATHML_TEXT;
    if (name !== 'annotation-xml') return ns;
    return /^(text\/html|application\/xhtml\+xml)$/i.test(N.getAttr(e, 'encoding') || '') ? HTML_NS : MATHML_ANNOTATION;
  };
  const parsedNs = (place, tag) => {
    if (place === MATHML_TEXT && (tag === 'mglyph' || tag === 'malignmark')) return MATHML_NS;
    if (place === MATHML_ANNOTATION) return tag === 'svg' ? SVG_NS : MATHML_NS;
    if (place === SVG_NS || place === MATHML_NS) return place;
    return tag === 'svg' ? SVG_NS : tag === 'math' ? MATHML_NS : HTML_NS;
  };
  // A shadow root its host's template declares, attached where the parser reads the template (the scripts after it see
  // it); the host has the template as the page is written, and is told once the page is read.
  const declaredHosts = [];
  function declaredWhileRead(template, host) {
    N.setRecording(false);
    const root = declaredShadow(template, host);
    N.setRecording(true);
    if (root) declaredHosts.push(host);
    return root;
  }
  // Puts the model's children into parent one by one, running each classic script as it is put in.
  // In tree order from a stack of the lists being built, not a call a level: a page 500 levels deep took 500 frames of
  // the scripts' stack before any of them ran (the audit's counter-check of 2026-11-25, C-1).
  // What a node asks for besides its place (a script, a picture, a name, a handler) is known from the model: the native
  // side, which has the same, is asked only when there is something to ask (some thirty calls a node, half the time a
  // Wikipedia article's 20,000 nodes took).
  // `lists`: what is left to put in, each list with its place in it and where it goes. It stops at a script whose file is
  // on its way ({ id, name }), to be called again once that ran; null: all of it is in.
  function buildChildren(lists, later) {
    // (What is put in from the model, the host has: no change to say. What the page's own code does meanwhile is.)
    let quiet = false;
    const quieten = (on) => { if (quiet !== on) { quiet = on; N.setRecording(!on); } };
    try {
      while (lists.length) {
        const top = lists[lists.length - 1];
        if (top[1] >= top[0].length) { lists.pop(); continue; }
        const c = top[0][top[1]++], parent = top[2], ns = top[3];
        quieten(true);
        if (c.t === '#comment') {
          const comment = N.createText(mainDocument, 8, String(c.x ?? ''));
          N.insert(parent, comment, 0);
          if (registered.size) queueChildList(parent, [comment], [], N.prev(comment), 0);
          continue;
        }
        const opened = openedBody !== 0 && c === bodyModel ? openedBody : 0;
        const id = opened || buildNode(c, ns), asks = opened ? openedAsks : modelAsks;
        const tag = 't' in c ? String(c.t) : null;
        if (tag === 'template' && isHtml(id, 'template')) {
          quieten(false);
          const declared = declaredWhileRead(id, parent);
          if (declared) { lists.push([c.c || [], 0, declared, HTML_NS]); continue; }
          quieten(true);
        }
        if (opened) openedBody = 0;
        else {
          const before = openedBody !== 0 && N.parent(openedBody) === parent ? openedBody : 0;
          N.insert(parent, id, before);
          if (registered.size) queueChildList(parent, [id], [], N.prev(id), before);
        }
        if (tag === null) continue;
        if (tag === 'meta' && c.i > metaRead && metaReferrer(id)) metaRead = c.i;
        // (Scanned otherwise as the element is first wrapped.)
        if (asks & 4) materializeHandlersOf(id);
        if (asks & 1) trackNamed(id);
        if (asks & 16) autofocusInserted(id);
        const more = BUILT_WITH_MORE.has(tag), custom = tag.includes('-') || (asks & 8) !== 0;
        if (more || custom) quieten(false);
        if (more && isHtml(id, 'img')) updateImageData(id);
        if (more) mediaInserted(id);
        if (asks & 2) loadStyleImages(id);
        if (custom && (definitions.size || validCustomElementName(localNameOf(id)))) tryUpgrade(id);
        if (!more) {
          if (c.c && c.c.length) lists.push([c.c, 0, id, ns === HTML_NS && tag !== 'svg' && tag !== 'math' ? HTML_NS : childNs(id, namespaceOf(id))]);
          continue;
        }
        loadSvgImage(id);
        if (isHtml(id, 'iframe')) { loadFrame(id, true); syncFrameIndices(); }
        if (isHtml(id, 'link')) elementAhead(id);
        if (isHtml(id, 'link')) linkInserted(id);
        if (isScriptElement(id)) {
          // (What a template holds is no script of the page, and stays as new: the parser prepares only one that is
          // connected, as Chromium's does. It runs once a script puts it in the page, itself or a copy.)
          if (inDocument(id) !== mainDocument) continue;
          parserInserted.add(id);
          const kind = scriptKind(id);
          if (kind === 'importmap') { addImportMap(N.string(id, 4)); continue; }
          if (!kind) continue;
          alreadyStarted.add(id);
          if (kind === 'classic' && scriptSays(id, 'nomodule') !== null) continue;
          const external = scriptSays(id, 'src') !== null;
          if (kind === 'module' || (external && (scriptSays(id, 'defer') !== null || scriptSays(id, 'async') !== null))) {
            if (external) elementAhead(id);
            later.push([id, kind === 'module']);
            checkpoint();
            continue;
          }
          const name = external ? scriptComing(id) : null;
          if (name !== null) return { id, name };
          runParsedScript(id);
          continue;
        }
        if (isHtml(id, 'template')) lists.push([c.c || [], 0, N.templateContent(id), HTML_NS]);
        else lists.push([c.c || [], 0, id, childNs(id, namespaceOf(id))]);
      }
      return null;
    } finally {
      quieten(false);
    }
  }
  // HTML's script end tag: a microtask checkpoint first (observers hear of what the parser put in).
  function runParsedScript(id) {
    if (readStopped) return;
    checkpoint();
    if (runScriptElement(id, false)) fireLoadOrError(id, 'load');
    checkpoint();
  }
  // The name of a script of the page whose file is on its way, null for one that is there: a page from the web is shown,
  // and goes on, while its files come. (An iframe's waits for its own: its page is told of its load as it starts.)
  function scriptComing(id, module = false) {
    if (readStopped) return null;
    const src = (scriptSays(id, 'src') || '').trim();
    if (!networkPage || frameWorld || src === '' || /^(blob|data):/i.test(src)) return null;
    const name = askedName(id, src, module), coming = hostJson('script.coming', [name]);
    return coming && coming[0] ? name : null;
  }
  const namespaceOf = (id) => (N.ns(id) === 2 ? SVG_NS : N.ns(id) === 3 ? MATHML_NS : HTML_NS);
  // The tags whose elements do more than take their place as the page is read.
  const BUILT_WITH_MORE = new Set(['img', 'image', 'iframe', 'link', 'script', 'template', 'video', 'audio', 'source']);
  // The page as HTML source: the native parser builds it apart, then each node moves in as a parser would put it in
  // (its children after it), scripts running as they are reached.
  function moveChildren(nodes, parent, later) {
    for (const c of nodes) {
      if (isHtml(c, 'template')) {
        const declared = declaredWhileRead(c, parent);
        if (declared) {
          const content = N.templateContent(c), kids = content ? childIds(content) : [];
          for (const k of kids) N.remove(k);
          moveChildren(kids, declared, later);
          continue;
        }
      }
      const kids = childIds(c);
      for (const k of kids) N.remove(k);
      if (!movesRecorded) N.setRecording(false);
      N.insert(parent, c, 0);
      N.setRecording(true);
      if (registered.size) queueChildList(parent, [c], [], N.prev(c), 0);
      if (N.kind(c) !== 1) continue;
      materializeHandlersOf(c);
      trackNamed(c);
      if (isHtml(c, 'img')) updateImageData(c);
      mediaInserted(c);
      loadStyleImages(c);
      loadSvgImage(c);
      if (definitions.size || validCustomElementName(localNameOf(c))) tryUpgrade(c);
      if (isHtml(c, 'iframe')) { loadFrame(c, true); syncFrameIndices(); }
      if (isHtml(c, 'link')) { elementAhead(c); linkInserted(c); }
      metaReferrer(c);
      if (isScriptElement(c)) {
        for (const k of kids) N.insert(c, k, 0);
        // Its text, put in after it as the parser does (observers see it).
        if (registered.size && kids.length) queueChildList(c, kids, [], 0, 0);
        if (c === scriptOpen) continue;
        parserInserted.add(c);
        const kind = scriptKind(c);
        if (kind === 'importmap') { addImportMap(N.string(c, 4)); continue; }
        if (!kind) continue;
        alreadyStarted.add(c);
        if (kind === 'classic' && scriptSays(c, 'nomodule') !== null) continue;
        const external = scriptSays(c, 'src') !== null;
        if (kind === 'module' || (external && (scriptSays(c, 'defer') !== null || scriptSays(c, 'async') !== null))) {
          if (external) elementAhead(c);
          later.push([c, kind === 'module']);
        }
        else {
          // HTML's script end tag: a microtask checkpoint first (observers hear of what the parser put in).
          checkpoint();
          if (!readStopped && runScriptElement(c, false)) fireLoadOrError(c, 'load');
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
        if (!numberIsNaN(h)) pageNodeAfter = true;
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
      if (treeRead && !movesRecorded && Number.isNaN(N.hostId(id))) parseInsertedByScript.push(id);
    };
  }
  // document.write while the page is read (HTML's document.write() steps): the text parsed in at the insertion point,
  // after what was written before it (one insertion point for a script the parser ran and for the scripts it wrote, as
  // the parser's input stream has one). The scripts written run as the parser's own: an inline one at once, inside the
  // call; one with a src (classic, neither async nor defer) once the script that wrote it returned, before the parser
  // goes on (HTML's pending parsing-blocking script), what was written after it waiting for it. Others (async, defer,
  // modules, a script inside a written element) run as inserted ones do. Before, the fragment's scripts were marked
  // already started and never ran: WebGL Aquarium's tdl.require writes `<script src>` for each of its files, and the
  // page's next script found tdl.sync undefined.
  let writeState = null; // { parent, last, blocked, rest, text }: the writing of the script the parser runs
  let scriptDepth = 0;
  documentWrite = (doc, text) => {
    if (doc !== mainDocument || !parsing || !currentScript) {
      const writer = doc === mainDocument && !canWriteOwn() ? null : writerOf(doc);
      if (writer !== null) { writer.write(text); return; }
      if (doc === mainDocument && !parsing) hostCall('console', ['warn', 'document.write after the page was read is ignored.']);
      return;
    }
    if (!writeState) {
      const script = idOf(currentScript);
      const parent = N.parent(script);
      if (!parent) return;
      writeState = { parent, last: script, blocked: 0, rest: [], text: '' };
    }
    const w = writeState;
    if (w.blocked) w.text += text;
    else writeNodes(w, text);
  };
  function writeNodes(w, text) {
    const fragment = parseHtmlFragment(N.kind(w.parent) === 1 ? w.parent : N.createElement(mainDocument, HTML_NS, 'body'), text);
    const ahead = [[], [], []]; // (Asked as a classic script, with CORS, and with CORS and the user's cookies.)
    for (const s of N.elements(fragment, 1, 'script')) {
      alreadyStarted.delete(s);
      const src = scriptSays(s, 'src');
      const cors = underCors(s, scriptKind(s) === 'module'), how = cors ? (asksCookies(s) ? 2 : 1) : 0;
      if (src !== null && src.trim() !== '') try { ahead[how].push(new URL(src.trim(), documentBaseURL(mainDocument)).href); } catch { /* not a URL */ }
    }
    for (let how = 0; how < 3; how++) if (ahead[how].length) scriptsAhead(ahead[how], how > 0, how === 2);
    placeWritten(w, childIds(fragment));
  }
  // What the parser leaves in the head ("in head" insertion mode): anything else written there ends it, and goes at the
  // start of the body, after what the head's scripts wrote there before. (Kept in the head, it was never shown.)
  const HEAD_CONTENT = new Set(['base', 'basefont', 'bgsound', 'link', 'meta', 'title', 'noscript', 'noframes', 'style', 'script', 'template', 'head']);
  const staysInHead = (c) => (N.kind(c) === 1 ? N.ns(c) === 1 && HEAD_CONTENT.has(localNameOf(c)) : N.kind(c) === 8 || /^[\t\n\f\r ]*$/.test(N.string(c, 3)));
  let writtenFromHead = 0;
  // The nodes written put in one after the other, their scripts run as they are reached; from a script with a src on,
  // kept until it ran.
  function placeWritten(w, nodes) {
    for (let i = 0; i < nodes.length; i++) {
      if (w.blocked) {
        for (let k = i; k < nodes.length; k++) w.rest.push(nodes[k]);
        return;
      }
      const c = nodes[i];
      const kind = isScriptElement(c) ? scriptKind(c) : null;
      const external = kind === 'classic' && scriptSays(c, 'src') !== null;
      const blocking = external && scriptSays(c, 'async') === null && scriptSays(c, 'defer') === null;
      const inline = kind === 'classic' && !external;
      if (blocking || inline) { parserInserted.add(c); alreadyStarted.add(c); }
      if (isHtml(w.parent, 'head') && !staysInHead(c) && openBody()) {
        w.parent = bodyOf(mainDocument);
        w.last = writtenFromHead;
        w.opened = true;
      }
      const tail = w.last && N.parent(w.last) === w.parent ? w.last : w.opened ? 0 : N.last(w.parent);
      preInsert(c, w.parent, tail ? N.next(tail) : N.first(w.parent));
      w.last = c;
      if (w.opened) writtenFromHead = c;
      if (!(blocking || inline) || scriptSays(c, 'nomodule') !== null) continue;
      if (inline) runWritten(w, c);
      else w.blocked = c;
    }
  }
  // A script written run; what it wrote in turn (after it) is then where the insertion point is.
  function runWritten(w, s) {
    if (scriptDepth === 0) checkpoint();
    if (runScriptElement(s, false)) fireLoadOrError(s, 'load');
    const inner = writeState;
    if (inner && inner !== w && inner.parent === w.parent && N.parent(inner.last) === w.parent) w.last = inner.last;
    writeState = w;
  }
  // Once the script the parser ran returned: each script with a src it wrote, then what was written after it.
  function finishWrites() {
    const w = writeState;
    while (w && w.blocked) {
      const s = w.blocked;
      w.blocked = 0;
      runWritten(w, s);
      const rest = w.rest.splice(0), text = w.text;
      w.text = '';
      placeWritten(w, rest);
      if (w.blocked) w.text = text + w.text;
      else if (text) writeNodes(w, text);
    }
  }
  {
    const run = runScriptElement;
    runScriptElement = (id, module, nested, put) => {
      const outer = scriptDepth === 0;
      if (outer) writeState = null;
      scriptDepth++;
      let r;
      try { r = run(id, module, nested || !outer, put); } finally { scriptDepth--; }
      if (outer) finishWrites();
      return r;
    };
  }

  // ---- The host's pointer and keys, as a browser makes events of them (__lily_event's classes 'pointer' and 'text',
  // and the target 'active'). The host says where the pointer is and what it does, which key and what text; the DOM
  // makes the rest: what the pointer went over and out of (over, out, enter, leave), the pointer events and their mouse
  // compatibility events, presses counted into double clicks, click on what the press and the release share, the context
  // menu, the wheel, the pointer captured; a key's default action in a text control (typing, deleting, moving the caret,
  // selecting, the clipboard's events), Tab, Enter on a button or a link. Both hosts share it. ----
  const input = { hovered: 0, down: 0, downButton: -1, downAt: 0, downX: 0, downY: 0, clicks: 0, buttons: 0, x: 0, y: 0,
    suppressMouse: false, suppressClick: false, captured: 0, menu: false };
  const isElementId = (n) => !!n && N.kind(n) === 1;
  // An element and its ancestors, across shadow roots, innermost first.
  function composedChain(id) {
    const out = [];
    let n = id;
    while (n) {
      if (N.kind(n) === 1) out.push(n);
      const p = N.parent(n);
      if (p) { n = p; continue; }
      const s = shadowRoots.get(n);
      n = s ? s.host : 0;
    }
    return out;
  }
  const POINTER = { pointerId: 1, pointerType: 'mouse', isPrimary: true, width: 1, height: 1 };
  // Blink's legacy wheelDeltaX, wheelDeltaY and wheelDelta on an event of the host's (Object.defineProperty as it was
  // when the DOM started: a page's own does not see the call).
  const defineWheelDelta = Object.defineProperty;
  function legacyWheelDelta(ev, x, y) {
    defineWheelDelta(ev, 'wheelDeltaX', { value: x, enumerable: true, configurable: true });
    defineWheelDelta(ev, 'wheelDeltaY', { value: y, enumerable: true, configurable: true });
    defineWheelDelta(ev, 'wheelDelta', { value: y || x, enumerable: true, configurable: true });
  }
  function pointerInit(m, extra) {
    const i = m.init || {};
    return Object.assign({
      bubbles: true, cancelable: true, composed: true, view: G,
      clientX: input.x, clientY: input.y, screenX: +(i.screenX ?? input.x), screenY: +(i.screenY ?? input.y),
      shiftKey: !!i.shiftKey, ctrlKey: !!i.ctrlKey, altKey: !!i.altKey, metaKey: !!i.metaKey,
      button: 0, buttons: input.buttons, detail: 0, movementX: input.dx || 0, movementY: input.dy || 0,
    }, extra);
  }
  const pointerEvent = (type, m, extra) => new PointerEvent(type, pointerInit(m, Object.assign({}, POINTER, {
    pointerType: m.init?.pointerType === 'touch' ? 'touch' : 'mouse', pressure: input.buttons ? 0.5 : 0 }, extra)));
  const mouseEvent = (type, m, extra) => new MouseEvent(type, pointerInit(m, extra));
  const bodyId = () => bodyOf(mainDocument) || documentElementOf(mainDocument) || 0;
  function hoverTo(id, m) {
    const old = input.hovered;
    if (old === id) return;
    const oldChain = old && isConnected(old) ? composedChain(old) : [];
    const newChain = id ? composedChain(id) : [];
    const oldSet = new Set(oldChain), newSet = new Set(newChain);
    input.hovered = id;
    for (const n of oldChain) if (!newSet.has(n)) N.setState(n, STATE_HOVER, false);
    for (const n of newChain) N.setState(n, STATE_HOVER, true);
    const left = oldChain.filter((n) => !newSet.has(n));
    const entered = newChain.filter((n) => !oldSet.has(n)).reverse();
    const toNew = id ? wrap(id) : null, toOld = oldChain.length ? wrap(old) : null;
    const quiet = { bubbles: false, cancelable: false };
    if (oldChain.length) {
      if (m.init?.pointerType !== 'touch') {
        fireEvent(wrap(old), pointerEvent('pointerout', m, { relatedTarget: toNew }));
        for (const n of left) fireEvent(wrap(n), pointerEvent('pointerleave', m, Object.assign({ relatedTarget: toNew }, quiet)));
      }
      fireEvent(wrap(old), mouseEvent('mouseout', m, { relatedTarget: toNew }));
      for (const n of left) fireEvent(wrap(n), mouseEvent('mouseleave', m, Object.assign({ relatedTarget: toNew }, quiet)));
    }
    if (newChain.length) {
      if (m.init?.pointerType !== 'touch') {
        fireEvent(wrap(id), pointerEvent('pointerover', m, { relatedTarget: toOld }));
        for (const n of entered) fireEvent(wrap(n), pointerEvent('pointerenter', m, Object.assign({ relatedTarget: toOld }, quiet)));
      }
      fireEvent(wrap(id), mouseEvent('mouseover', m, { relatedTarget: toOld }));
      for (const n of entered) fireEvent(wrap(n), mouseEvent('mouseenter', m, Object.assign({ relatedTarget: toOld }, quiet)));
    }
  }
  // What a press holds is `:active` for the page's scripts as it is for its style sheets, the left button's: the element
  // pressed, what it is in, a label's control. From before its `pointerdown` to before its `pointerup`, wherever the
  // pointer goes meanwhile (asked of Chromium 152). Nothing was, for a script: `matches(':active')` said no in the press's
  // own events.
  let activeHeld = [];
  function holdActive(id) {
    for (const n of activeHeld) N.setState(n, STATE_ACTIVE, false);
    activeHeld = id ? composedChain(id) : [];
    const label = activeHeld.find((n) => isHtml(n, 'label')), control = label ? labelControl(label) : 0;
    if (control) activeHeld.push(control);
    for (const n of activeHeld) N.setState(n, STATE_ACTIVE, true);
  }
  // gotpointercapture and lostpointercapture, when setPointerCapture or releasePointerCapture changed the capture.
  function captureEvents(m) {
    if (!pointerCaptureChanged) return;
    pointerCaptureChanged = false;
    const was = input.captured;
    input.captured = pointerCapture;
    if (was && was !== pointerCapture && isConnected(was)) fireEvent(wrap(was), pointerEvent('lostpointercapture', m, { bubbles: true, cancelable: false }));
    if (pointerCapture && was !== pointerCapture) fireEvent(wrap(pointerCapture), pointerEvent('gotpointercapture', m, { bubbles: true, cancelable: false }));
  }
  // ---- Pointer Lock 2.0: the mouse's movement, not its place, given to one element of this window's document (its
  // events all go there, movementX and movementY as the pointer moves, clientX and clientY kept where it was locked).
  // Only from a user's gesture, or again after the page itself let it go; never while the page is hidden. Escape always
  // frees it (and is not given to the page), as the page hidden or its window left does, or the element leaving the
  // document. The host is told ('pointerLock' 1 or 0) so that it may hide and hold the system's pointer. ----
  let pointerLock = 0;
  let pointerLockAt = [0, 0];
  let pointerLockAgain = false; // (released by the page's exitPointerLock: it may lock again without a gesture)
  const pointerLockEvent = (type) => queueTask(() => fireEvent(documentObject, new Event(type, { bubbles: true, composed: false })));
  function pointerLockHeld() {
    if (pointerLock && inDocument(pointerLock) !== mainDocument) releasePointerLock(false);
    return pointerLock;
  }
  function releasePointerLock(byPage) {
    if (!pointerLock) return;
    pointerLock = 0;
    pointerLockAgain = byPage;
    hostCall('pointerLock', '0');
    pointerLockEvent('pointerlockchange');
  }
  function requestPointerLockOf(id, options) {
    if (options !== undefined && options !== null && typeof options !== 'object' && typeof options !== 'function') {
      return Promise.reject(new TypeError("Failed to execute 'requestPointerLock' on 'Element': The provided value is not of type 'PointerLockOptions'."));
    }
    const fail = (name, why) => { pointerLockEvent('pointerlockerror'); return Promise.reject(new DOMException(why, name)); };
    if (inDocument(id) !== mainDocument) return fail('WrongDocumentError', 'The element is not in this window\'s document.');
    if (pageHidden) return fail('WrongDocumentError', 'The page is not shown.');
    if (pointerLockHeld() === id) return Promise.resolve();
    if (!pointerLock && !pointerLockAgain && !transientActivation()) {
      return fail('NotAllowedError', 'The request needs a user gesture.');
    }
    pointerLock = id;
    pointerLockAgain = false;
    pointerLockAt = [input.x, input.y];
    hostCall('pointerLock', '1');
    return new Promise((resolve) => queueTask(() => { fireEvent(documentObject, new Event('pointerlockchange', { bubbles: true, composed: false })); resolve(); }));
  }
  function exitPointerLockOf(doc) {
    if (doc === mainDocument && pointerLockHeld()) releasePointerLock(true);
  }
  function pointerLockElementOf(doc) {
    if (idOf(doc) !== mainDocument || !pointerLockHeld()) return null;
    return retarget(wrap(pointerLock), doc);
  }
  // ---- A slider (input type=range) moved by the user, as Blink's RangeInputType and SliderThumbElement do it: the
  // default action of a press on its track, of the mouse's moves while its thumb is held, and of the keys. ----
  const HALF_THUMB = 8;
  let sliderHeld = 0;
  let sliderCaptured = 0;
  // Held, it has the pointer: the page is told at once when the press moved it, else before the next pointer event.
  function captureSlider(m) {
    if (!sliderHeld || sliderCaptured || !isConnected(sliderHeld)) return;
    sliderCaptured = sliderHeld;
    fireEvent(wrap(sliderHeld), pointerEvent('gotpointercapture', m, { bubbles: true, cancelable: false }));
  }
  function freeSlider(m) {
    const id = sliderCaptured;
    sliderHeld = sliderCaptured = 0;
    if (id && isConnected(id)) fireEvent(wrap(id), pointerEvent('lostpointercapture', m, { bubbles: true, cancelable: false }));
  }
  // Where a point of the viewport is on it, as the host shows it: [its values go down the page (2: on lines turned to the
  // left), they start at the right or the bottom, how far along its track from their start, across it from its middle,
  // the track's length].
  function sliderAt(id, x, y) {
    const h = N.hostId(id);
    if (numberIsNaN(h)) return null;
    forceLayout();
    const at = hostJson('slider', `${h},${x},${y}`);
    return Array.isArray(at) && at.length === 5 ? at : null;
  }
  // Its value as the user sets it, and its input event; false when that is its value already.
  function slide(id, value) {
    const from = inputValue(id), to = String(value);
    if (to === from) return false;
    if (!slid || slid.id !== id) slid = { id, from };
    setInputValue(id, to, false);
    fireSimple(id, 'input', { bubbles: true, composed: true });
    return true;
  }
  // Its thumb to the pointer; whether its value changed.
  function slideToPointer() {
    const id = sliderHeld;
    if (!isConnected(id) || !isSlider(id) || isDisabledControl(id)) return false;
    const at = sliderAt(id, input.x, input.y);
    if (!at) return false;
    const s = sliderOf(id), range = s.max - s.min, way = at[4] - 2 * HALF_THUMB;
    const to = way > 0 ? Math.max(0, Math.min(way, at[2] - HALF_THUMB)) : 0;
    let value = sliderValue(s, s.min + (way > 0 ? to / way : 0) * range);
    // The nearest of its datalist's values, within 5 px.
    const list = wrap(id).list;
    if (list && range > 0) {
      let near = null;
      for (const o of list.options) {
        const v = numberOf(o.value);
        if (v === null || v < s.min || v > s.max || sliderValue(s, v) !== v) continue;
        if (near === null || Math.abs(v - value) < Math.abs(near - value)) near = v;
      }
      if (near !== null && Math.abs((near - s.min) / range * way - to) <= 5) value = near;
    }
    return slide(id, value);
  }
  function pressSlider(id) {
    if (!isSlider(id) || isDisabledControl(id)) return false;
    const at = sliderAt(id, input.x, input.y);
    if (!at) return false;
    sliderHeld = id;
    const s = sliderOf(id), way = Math.max(0, at[4] - 2 * HALF_THUMB);
    const middle = HALF_THUMB + (s.max > s.min ? (+inputValue(id) - s.min) / (s.max - s.min) : 0) * way;
    // (On its thumb, it waits for the pointer to move.)
    return (Math.abs(at[2] - middle) > HALF_THUMB || Math.abs(at[3]) > HALF_THUMB) && slideToPointer();
  }
  // Let go: its change event, then the capture's end; the other way round when the page cancelled the mouseup.
  function releaseSlider(m, ok) {
    if (slid && !isConnected(slid.id)) slid = null;
    if (ok && slid) commitSlid();
    freeSlider(m);
    if (slid) commitSlid();
  }
  // A key on it: true for one that moves sliders, whether or not it can move this one any further (it does not scroll the
  // page then either). The arrows along its lines go with its values; across them, up is more, and right too but on lines
  // turned to the left.
  function slideKey(id, key) {
    const s = sliderOf(id), range = s.max - s.min, step = s.step || range / 100, far = Math.max(range / 10, step);
    const [down, back] = sliderAt(id, 0, 0) ?? [0, 0];
    const value = +inputValue(id);
    let to;
    switch (key) {
      case 'ArrowUp': to = down && !back ? value - step : value + step; break;
      case 'ArrowDown': to = down && !back ? value + step : value - step; break;
      case 'ArrowRight': to = (down ? down === 2 : back) ? value - step : value + step; break;
      case 'ArrowLeft': to = (down ? down === 2 : back) ? value + step : value - step; break;
      case 'PageUp': to = value + far; break;
      case 'PageDown': to = value - far; break;
      case 'Home': to = s.min; break;
      case 'End': to = s.max; break;
      default: return false;
    }
    if (slide(id, sliderValue(s, to)) && slid) commitSlid();
    return true;
  }
  const BUTTON_BITS = [1, 4, 2, 8, 16];
  // The host sends a confirmed tap, never a partial drag. Finish the touch
  // before the compatibility press so touchend may still prevent focus and click.
  function tapContact(m, id) {
    const target = wrap(id), chain = composedChain(id), init = pointerInit(m);
    const quiet = { bubbles: false, cancelable: false, button: -1 };
    const point = new Touch({ ...init, target, identifier: 0, radiusX: 1, radiusY: 1, force: 0.5,
      pageX: init.clientX + windowScroll.x, pageY: init.clientY + windowScroll.y });
    const active = touchList(point), empty = touchList();
    fireEvent(target, pointerEvent('pointerover', m, { button: -1 }));
    for (let i = chain.length - 1; i >= 0; i--) fireEvent(wrap(chain[i]), pointerEvent('pointerenter', m, quiet));
    const pointer = fireEvent(target, pointerEvent('pointerdown', m));
    const start = fireEvent(target, new TouchEvent('touchstart', { ...init, touches: active, targetTouches: active, changedTouches: active }));
    captureEvents(m);
    input.buttons = 0;
    holdActive(0);
    const up = pointerCapture && isConnected(pointerCapture) ? wrap(pointerCapture) : target;
    fireEvent(up, pointerEvent('pointerup', m));
    if (pointerCapture) { pointerCapture = 0; pointerCaptureChanged = true; captureEvents(m); }
    fireEvent(target, pointerEvent('pointerout', m, { button: -1 }));
    for (const n of chain) fireEvent(wrap(n), pointerEvent('pointerleave', m, quiet));
    const end = fireEvent(target, new TouchEvent('touchend', { ...init, touches: empty, targetTouches: empty, changedTouches: active }));
    input.suppressClick = !start || !end;
    if (!pointer || input.suppressClick || !isConnected(id)) return false;
    hoverTo(id, m);
    fireEvent(target, mouseEvent('mousemove', m));
    input.buttons = 1;
    holdActive(id);
    return true;
  }
  // The context menu's event, and what the host's own menu is told after it: nothing once the page cancelled it, else the
  // addresses of the link and of the image under the pointer.
  function contextMenu(target, m, button) {
    if (!fireEvent(wrap(target), pointerEvent('contextmenu', m, { button, detail: 0 }))) return '\n';
    const said = {};
    for (const n of composedChain(target)) {
      if (said.link === undefined && (isHtml(n, 'a') || isHtml(n, 'area')) && getA(n, 'href') !== null) said.link = wrap(n).href;
    }
    if (isHtml(target, 'img')) said.image = wrap(target).currentSrc || wrap(target).src;
    return '\n' + JSON.stringify(said);
  }
  function pointerInput(m) {
    const i = m.init || {};
    const touch = i.pointerType === 'touch';
    // (How far a move went since the last: VS Code's menus ignore a mousemove of none.)
    const [px, py] = [input.hostX ?? input.x, input.hostY ?? input.y];
    input.hostX = input.x = +i.x || 0;
    input.hostY = input.y = +i.y || 0;
    [input.dx, input.dy] = m.type === 'move' ? [input.x - px, input.y - py] : [0, 0];
    // (locked: what the host measured when it held the pointer still, else how far it went; its place the locked one)
    const locked = pointerLockHeld();
    if (locked) {
      if (m.type === 'move' && Number.isFinite(+i.movementX) && Number.isFinite(+i.movementY)) [input.dx, input.dy] = [+i.movementX, +i.movementY];
      [input.x, input.y] = pointerLockAt;
    }
    const hit = m.target === undefined || m.target === null || m.target === 'none' ? 0 : pointerTarget(N.byHostId(+m.target));
    const under = isElementId(hit) ? hit : bodyId();
    // A held slider disabled since lets go of the pointer, and of the focus.
    if (sliderHeld && isConnected(sliderHeld) && isDisabledControl(sliderHeld)) {
      if (focused === sliderHeld) focusElement(0);
      releaseSlider(m, true);
    }
    const captured = locked || (pointerCapture && isConnected(pointerCapture) ? pointerCapture : 0) || (sliderHeld && isConnected(sliderHeld) ? sliderHeld : 0);
    const target = captured || under;
    if (!target) return '';
    const button = i.button | 0;
    switch (m.type) {
      case 'move': {
        if (!captured) hoverTo(under, m);
        captureSlider(m);
        const ev = pointerEvent('pointermove', m);
        coalescedMoves.set(ev, pointerEvent('pointermove', m));
        const ok = fireEvent(wrap(target), ev);
        // (Cancelled, it keeps no mousemove from the page: only a pointerdown does.)
        if (!input.suppressMouse && fireEvent(wrap(target), mouseEvent('mousemove', m)) && sliderHeld) slideToPointer();
        if (input.buttons & 1) { dragField(); dragEditing(); }
        captureEvents(m);
        return ok ? '' : 'prevented';
      }
      case 'down': {
        input.buttons |= BUTTON_BITS[button] || 0;
        if (!captured && !touch) hoverTo(under, m);
        // (macOS opens a context menu at the press, for the main button with Control too, which then clicks nothing.)
        const menu = lilyMacintosh && (button === 2 || (button === 0 && !!i.ctrlKey));
        input.menu = menu;
        if (button === 0) holdActive(under);
        const now = Date.now();
        const again = button === input.downButton && now - input.downAt < 500 && Math.abs(input.x - input.downX) < 5 && Math.abs(input.y - input.downY) < 5;
        input.clicks = again ? input.clicks + 1 : 1;
        Object.assign(input, { down: target, downButton: button, downAt: now, downX: input.x, downY: input.y });
        focusRing.keyed = false;
        pressStarts(target, input.x, input.y);
        const okPointer = touch ? tapContact(m, target) : fireEvent(wrap(target), pointerEvent('pointerdown', m, { button }));
        // A cancelled pointerdown keeps the mouse events (not click) from the page until the button goes up.
        input.suppressMouse = !okPointer;
        // (A disabled control hears no mousedown, mouseup nor click, but the moves.)
        const ok = okPointer && (isDisabledControl(target) || fireEvent(wrap(target), mouseEvent('mousedown', m, { button, detail: input.clicks })));
        let editing = false;
        if (ok) {
          // (Any button's press moves the focus.)
          const slides = button === 0 && !menu && pressSlider(target);
          let f = target;
          while (f && N.kind(f) === 1 && !isFocusable(f)) f = N.parent(f);
          const field = (button === 0 || menu) && isTextField(target), before = field ? selectionOf(target) : null, had = focused === target;
          if (f && N.kind(f) === 1) focusElement(f, true, 'press');
          else {
            focusElement(0, true, 'press');
            if (!frameWorld) givePageFocus(true);
            focusStart = { at: wrap(target), gone: false };
          }
          if (slides) captureSlider(m);
          if (menu) pressMenu(target);
          else editing = field ? pressField(target, input.clicks, !!i.shiftKey, before, had) : button === 0 && pressEditing(target, input.clicks, !!i.shiftKey);
        }
        captureEvents(m);
        // ('editing': the caret is placed; the host selects nothing of its own.)
        return (!ok ? 'prevented' : editing ? 'editing' : '') + (menu ? contextMenu(locked || under, m, button) : '');
      }
      case 'up': {
        input.buttons &= ~(BUTTON_BITS[button] || 0);
        if (button === 0) holdActive(0);
        const placed = button === 0 ? pressing : null;
        if (button === 0) pressing = null;
        pressEnds(target, input.x, input.y);
        if (button === 0) captureSlider(m);
        if (!touch) fireEvent(wrap(target), pointerEvent('pointerup', m, { button }));
        const ok = input.suppressMouse || isDisabledControl(target) || fireEvent(wrap(target), mouseEvent('mouseup', m, { button, detail: input.clicks }));
        if (button === 0 && sliderHeld) releaseSlider(m, ok);
        // click on what the press's target and the release's share (the release's own when nothing was pressed here).
        const pressed = input.down && isConnected(input.down) ? input.down : 0;
        let clickTarget = 0;
        if (pressed) {
          const a = new Set(composedChain(pressed));
          clickTarget = composedChain(target).find((n) => a.has(n)) || 0;
        }
        let prevented = input.suppressClick || (button === 0 && input.menu);
        if (!prevented && clickTarget && !isDisabledControl(clickTarget)) {
          if (button === 0) {
            prevented = !fireEvent(wrap(clickTarget), pointerEvent('click', m, { button, detail: input.clicks }));
            if (input.clicks === 2 && isConnected(clickTarget)) fireEvent(wrap(clickTarget), mouseEvent('dblclick', m, { button, detail: 2 }));
          } else {
            fireEvent(wrap(clickTarget), pointerEvent('auxclick', m, { button, detail: input.clicks }));
          }
        }
        if (button === 0) releaseField();
        if (placed) releaseEditing(placed);
        // (Elsewhere the menu opens as the right button goes up.)
        const menu = button === 2 && !lilyMacintosh ? contextMenu(locked || under, m, button) : '';
        if (pointerCapture) { pointerCapture = 0; pointerCaptureChanged = true; }
        captureEvents(m);
        input.down = 0;
        input.suppressMouse = false;
        input.suppressClick = false;
        if (captured && !locked && under !== input.hovered) hoverTo(under, m);
        return (touch && prevented ? 'prevented' : '') + menu;
      }
      case 'wheel': {
        const ok = fireEvent(wrap(target), new G.WheelEvent('wheel', pointerInit(m, { deltaX: +i.deltaX || 0, deltaY: +i.deltaY || 0, deltaZ: 0, deltaMode: 0 })));
        return ok ? '' : 'prevented';
      }
      case 'pinch': {
        // A trackpad's pinch as Chromium gives it to the page (touchpad_pinch_event_queue.cc, Blink's WheelEvent): a
        // wheel with Ctrl held, deltaY -100 ln(scale), and the legacy wheelDelta of one tick in or out over the device
        // pixel ratio (what VS Code's editor reads to zoom its font: one tick per event, not the size of the step).
        const deltaY = +i.deltaY || 0;
        const ev = new G.WheelEvent('wheel', pointerInit(m, { deltaX: 0, deltaY, deltaZ: 0, deltaMode: 0 }));
        const tick = (deltaY < 0 ? 120 : -120) / (+G.devicePixelRatio || 1);
        legacyWheelDelta(ev, 0, tick);
        const ok = fireEvent(wrap(target), ev);
        return ok ? '' : 'prevented';
      }
      case 'leave':
        hoverTo(0, m);
        return '';
    }
    return '';
  }

  // A control the user types into: a textarea, an input of a text type, neither read-only nor disabled.
  const TEXT_INPUTS = new Set(['text', 'search', 'tel', 'url', 'email', 'password', 'number']);
  function editable(id) {
    if (!isElementId(id) || N.ns(id) !== 1) return false;
    const local = localNameOf(id);
    if (local !== 'textarea' && !(local === 'input' && TEXT_INPUTS.has(inputType(id)))) return false;
    return getA(id, 'readonly') === null && !isDisabledControl(id);
  }
  // What the user's edit of a text control asks first: false when the page cancelled it. (A script's own command asks
  // nothing, as in Blink.)
  function beforeInput(id, inputKind, data) {
    if (commanded) return true;
    return fireEvent(wrap(id), new G.InputEvent('beforeinput', { bubbles: true, cancelable: refusable(inputKind), composed: true, inputType: inputKind, data: data ?? null, isComposing: composes(inputKind) }));
  }
  // What of a text the control's maxlength lets the user put in place of start..end.
  function fittingText(id, start, end, text) {
    // (A number field takes the characters of a number alone, as Blink's.)
    if (isHtml(id, 'input') && inputType(id) === 'number') return text.replace(/[^-+.\deE]/g, '');
    const el = wrap(id), most = el.maxLength;
    const room = Math.max(0, most - (el.value.length - (end - start)));
    if (most < 0 || text.length <= room) return text;
    return text.slice(0, room > 0 && isHigh(text.charCodeAt(room - 1)) ? room - 1 : room);
  }
  // The user's edit of a text control: beforeinput (cancelable), the value changed, the caret after the text, input.
  function editText(id, start, end, text, inputKind, data) {
    const el = wrap(id);
    if (!beforeInput(id, inputKind, data)) return true;
    const fits = fittingText(id, start, end, text);
    if (fits === '' && start === end) return true;
    if (data === text) data = fits;
    text = fits;
    const v = fieldText(id);
    const selected = selectionOf(id).slice(0, 2);
    writeValue(id, v.slice(0, start) + text + v.slice(end));
    const caret = start + text.length;
    selectInField(id, caret, caret);
    showTyped(id);
    noteFieldEdit(el, v, { kind: inputKind, at: start, old: v.slice(start, end), text, selected });
    if (!typing || typing.id !== id) typing = { id, from: v };
    fireEvent(el, new G.InputEvent('input', { bubbles: true, composed: true, inputType: inputKind, data: data ?? null }));
    return true;
  }
  // The user's edits of a text control, to be undone: { value, done, undone, open } each, the edits { kind, at, old, text,
  // selected }. Dropped once its value is not what they made of it: a script changed it.
  const fieldEdits = new WeakMap();
  const FIELD_EDITS_KEPT = 200;
  function noteFieldEdit(el, was, edit) {
    let h = fieldEdits.get(el);
    if (!h || h.value !== was) fieldEdits.set(el, h = { done: [], undone: [], open: false });
    // Blink's typing command: what is typed joins what was typed or deleted just before it, a character deleted joins what
    // was deleted the same way; undone at once then. An undo selects what a key had deleted.
    const { kind, at, old, text, selected } = edit, typed = kind === 'insertText' || kind === 'insertLineBreak';
    const last = h.open && selected[0] === selected[1] && h.done.at(-1);
    if (last && typed && last.at + last.text.length === at) {
      last.text += text;
      last.kind = kind;
    } else if (last && kind === 'deleteContentBackward' && /^delete.*Backward$/.test(last.kind) && at + old.length === last.at) {
      last.old = old + last.old;
      last.at = last.selected[0] = at;
    } else if (last && kind === 'deleteContentForward' && /^delete.*Forward$/.test(last.kind) && at === last.at) last.old += old;
    else {
      if (kind.startsWith('delete')) edit.selected = [at, at + old.length];
      if (h.done.push(edit) > FIELD_EDITS_KEPT) h.done.shift();
    }
    h.undone = [];
    h.open = true;
    h.value = fieldText(el[ID]);
    // (Made something else of it, as a type's own rules or an input method do: it cannot be put back.)
    if (h.value !== was.slice(0, at) + text + was.slice(at + old.length)) fieldEdits.delete(el);
  }
  // Ctrl+Z, Ctrl+Y there: nothing is asked when there is nothing to undo, as in Blink.
  function undoField(id, back) {
    const el = wrap(id), h = fieldEdits.get(el), v = fieldText(id);
    if (!h || h.value !== v || !(back ? h.done : h.undone).length) return true;
    if (!beforeInput(id, back ? 'historyUndo' : 'historyRedo')) return true;
    if (fieldText(id) !== v) return true;
    const edit = (back ? h.done : h.undone).pop();
    (back ? h.undone : h.done).push(edit);
    h.open = false;
    const { at, old, text, selected } = edit;
    h.value = back ? v.slice(0, at) + old + v.slice(at + text.length) : v.slice(0, at) + text + v.slice(at + old.length);
    writeValue(id, h.value);
    if (back) selectInField(id, ...selected);
    else selectInField(id, at + text.length, at + text.length);
    showTyped(id);
    if (!typing || typing.id !== id) typing = { id, from: v };
    fireEvent(el, new G.InputEvent('input', { bubbles: true, composed: true, inputType: back ? 'historyUndo' : 'historyRedo', data: null }));
    return true;
  }
  const WORD = /[\p{L}\p{N}_]/u;
  const wordLeft = (v, i) => { while (i > 0 && !WORD.test(v[i - 1])) i--; while (i > 0 && WORD.test(v[i - 1])) i--; return i; };
  const wordRight = (v, i) => { while (i < v.length && !WORD.test(v[i])) i++; while (i < v.length && WORD.test(v[i])) i++; return i; };
  const lineStart = (v, i) => (i > 0 ? v.lastIndexOf('\n', i - 1) + 1 : 0);
  const lineEnd = (v, i) => { const k = v.indexOf('\n', i); return k < 0 ? v.length : k; };
  const isLow = (c) => c >= 0xdc00 && c <= 0xdfff, isHigh = (c) => c >= 0xd800 && c <= 0xdbff;
  const charBefore = (v, i) => (i >= 2 && isLow(v.charCodeAt(i - 1)) && isHigh(v.charCodeAt(i - 2)) ? 2 : 1);
  const charAfter = (v, i) => (i + 1 < v.length && isHigh(v.charCodeAt(i)) && isLow(v.charCodeAt(i + 1)) ? 2 : 1);
  // The clipboard's data on a copy, cut or paste event (text only: what the hosts' clipboards hold).
  function clipboardData(text) {
    const items = new Map();
    if (text !== null && text !== undefined) items.set('text/plain', text);
    const kind = (t) => { const k = String(t).toLowerCase(); return k === 'text' ? 'text/plain' : k; };
    return Object.setPrototypeOf({
      get types() { return Object.freeze([...items.keys()]); },
      getData(t) { return items.get(kind(t)) ?? ''; },
      setData(t, v) { items.set(kind(t), String(v)); },
      clearData(t) { if (t === undefined) items.clear(); else items.delete(kind(t)); },
      // The data as DataTransferItems (Monaco's paste reads them: kind, type, getAsString).
      get items() {
        const list = [...items].map(([type, value]) => ({
          kind: 'string', type,
          getAsString(callback) { if (typeof callback === 'function') Promise.resolve().then(() => callback(value)).catch(reportException); },
          getAsFile() { return null; },
          webkitGetAsEntry() { return null; },
        }));
        return Object.assign(list, {
          add(data, type) { if (typeof data === 'string') items.set(kind(type), data); return null; },
          remove(i) { const k = [...items.keys()][i]; if (k !== undefined) items.delete(k); },
          clear() { items.clear(); },
        });
      },
      files: [], dropEffect: 'none', effectAllowed: 'uninitialized',
      [Symbol.for('lily.items')]: items,
    }, DataTransfer.prototype);
  }
  // copy or cut: the event, then the selected text to the host's clipboard (or what a handler set, if it cancelled).
  function clipboardAction(id, type, selected, after) {
    // The user's own copy or cut (their Ctrl+C), or a script's with `clipboard-write` during a gesture (07-window.js).
    if (!clipboardWriteAllowed()) return false;
    const target = id ? wrap(id) : (wrap(bodyOf(mainDocument)) || documentObject);
    const data = clipboardData(null);
    const ok = fireEvent(target, new G.ClipboardEvent(type, { bubbles: true, cancelable: true, composed: true, clipboardData: data }));
    if (!ok) {
      const t = data[Symbol.for('lily.items')].get('text/plain');
      if (t !== undefined) hostCall('clipboard.write', typeof t === 'string' ? t : hostText(t));
      return true;
    }
    if (selected) {
      hostCall('clipboard.write', typeof selected === 'string' ? selected : hostText(selected));
      if (after) after();
      return true;
    }
    return false;
  }
  function pasteAction(id, insert) {
    // A paste reads the clipboard: the user's own Ctrl+V, or a script's execCommand('paste') with `clipboard-read` during a
    // gesture; never a script's alone.
    if (!clipboardReadAllowed()) return false;
    const text = hostCall('clipboard.read') ?? '';
    const target = id ? wrap(id) : (wrap(bodyOf(mainDocument)) || documentObject);
    const ok = fireEvent(target, new G.ClipboardEvent('paste', { bubbles: true, cancelable: true, composed: true, clipboardData: clipboardData(text) }));
    if (ok && insert && text) insert(text);
    return true;
  }
  // document.execCommand's clipboard commands, as Monaco calls them.
  execClipboard = (command, value) => {
    const id = focused;
    const inHost = editable(id) ? 0 : caretHost();
    const edited = inHost ? editingCommand(command, value) : undefined;
    if (edited !== undefined) return edited;
    // The editing commands a page calls on a text control (VS Code's Select All in an input box, a script's insertText).
    if (command === 'selectall') {
      if (!editable(id)) return false;
      selectInField(id, 0, fieldText(id).length, 'none', SELECT);
      return true;
    }
    if (['inserttext', 'delete', 'forwarddelete', 'undo', 'redo'].includes(command)) {
      if (!editable(id)) return false;
      const v = fieldText(id), before = commanded;
      let [s, e] = selectionOf(id);
      commanded = true;
      try {
        if (command === 'undo' || command === 'redo') return undoField(id, command === 'undo');
        if (command === 'inserttext') return editText(id, s, e, String(value ?? ''), 'insertText', String(value ?? ''));
        if (s === e) { if (command === 'delete') s = Math.max(0, s - charBefore(v, s)); else e = Math.min(v.length, e + charAfter(v, e)); }
        return s === e || editText(id, s, e, '', command === 'delete' ? 'deleteContentBackward' : 'deleteContentForward');
      } finally { commanded = before; }
    }
    if (command === 'paste') return pasteAction(id, editable(id) ? (t) => { const [s, e] = selectionOf(id); editText(id, s, e, t, 'insertFromPaste', t); } : inHost ? pasteText : null);
    if (command !== 'copy' && command !== 'cut') return false;
    // (A script's copy: with `clipboard-write` during the user's gesture only, as browsers want an activation.)
    if (!clipboardWriteAllowed()) return false;
    let selected = null, after = null;
    if (editable(id)) {
      const [s, e] = selectionOf(id);
      selected = fieldText(id).slice(s, e);
      if (command === 'cut') after = () => editText(id, s, e, '', 'deleteByCut');
    } else {
      selected = selectedText();
      if (command === 'cut') after = inHost ? cutText : null;
    }
    clipboardAction(id, command, selected, after);
    return true;
  };
  function tabIndexOf(e) {
    const t = getA(e, 'tabindex');
    const n = t === null ? null : parseInteger(t);
    return n === null ? 0 : n;
  }
  // Tab: the next (or previous) focusable element, those with a positive tabindex first, then document order.
  // Under a modal dialog, in it alone; what a popover holds just after the button that opened it; not what is not shown.
  // On from what has the focus now, wherever the key's own handlers took it; from nothing, from where it was last or from
  // the text pressed. Past its last one (or before its first), a page that an iframe shows is left: the host has the page
  // around go on; its Tab that comes to an iframe goes on in the iframe's page (`entering`: from its first or its last).
  function focusNext(back, entering) {
    if (entering) focusStart = null;
    let from = focused, gone = false;
    if (!from && focusStart && inDocument(idOf(focusStart.at)) === mainDocument) {
      from = idOf(focusStart.at);
      gone = focusStart.gone;
    }
    const modal = modals.size ? activeModal(mainDocument) : 0;
    const elements = modal ? flatDescendants(modal) : N.elements(mainDocument, 0, '');
    for (const [popover, { invoker }] of popoverOpen) {
      const start = invoker ? elements.indexOf(popover) : -1;
      if (start < 0 || flatWithin(popover, idOf(invoker)) || !elements.includes(idOf(invoker))) continue;
      let end = start + 1;
      while (end < elements.length && N.contains(popover, elements[end])) end++;
      const held = elements.splice(start, end - start);
      elements.splice(elements.indexOf(idOf(invoker)) + 1, 0, ...held);
    }
    const stops = (e) => takesFocus(e) && tabIndexOf(e) >= 0 && !(isHtml(e, 'dialog') && getA(e, 'tabindex') === null) && isFocusable(e) && isRendered(e);
    const marked = modal || popoverOpen.size ? elements : N.query(mainDocument, '[tabindex]', true) || [];
    const first = marked.filter((e) => tabIndexOf(e) > 0).sort((a, b) => tabIndexOf(a) - tabIndexOf(b));
    // Looked at one by one from there, to the one that takes it: all of them were at each Tab, 40,000 fields of a table.
    const step = back ? -1 : 1;
    const look = (list, from, end) => {
      for (let i = from; i !== end; i += step) if ((list === first || tabIndexOf(list[i]) <= 0) && stops(list[i])) return list[i];
      return 0;
    };
    const all = (list) => (back ? look(list, list.length - 1, -1) : look(list, 0, list.length));
    // (Where one was taken out, the one that has its place now comes before it.)
    const past = (list, at) => look(list, back && gone ? at : at + step, back ? -1 : list.length);
    const upTo = (list, at) => (back ? look(list, list.length - 1, at - 1) : look(list, 0, at + 1));
    // Past its last one, a window's own page goes round; an iframe's is left.
    const round = (find) => (frameWorld ? 0 : find());
    const marks = first.indexOf(from), here = from ? elements.indexOf(from) : -1;
    const to = marks >= 0 ? past(first, marks) || (back ? round(() => all(elements)) : all(elements)) || round(() => upTo(first, marks))
      : here >= 0 ? past(elements, here) || (back ? all(first) : round(() => all(first))) || round(() => upTo(elements, here))
        : back ? all(elements) || all(first) : all(first) || all(elements);
    if (to) {
      const h = N.hostId(to);
      focusElement(to, false, 'tab');
      if (focused === to && showsPage(to) && !numberIsNaN(h)) hostCall('frame.tab', `${h} ${back ? 'back' : 'on'}`);
      return;
    }
    // (One with nothing to stop at keeps the focus once, on its body.)
    if (!frameWorld || entering) return;
    focusElement(0);
    hostCall('tab.out', back ? 'back' : 'on');
  }
  // A key's keypress, on what has the focus (its body when nothing has): false when the page cancelled it.
  function keypress(id, key, code, i) {
    return fireEvent(id ? wrap(id) : (wrap(bodyOf(mainDocument)) || documentObject), new KeyboardEvent('keypress', {
      key, code: i.code || '', charCode: code, keyCode: code, bubbles: true, cancelable: true, composed: true, view: G,
      ctrlKey: !!i.ctrlKey, shiftKey: !!i.shiftKey, altKey: !!i.altKey, metaKey: !!i.metaKey,
    }));
  }
  // The inputs a key clicks, as it does a button.
  const BUTTON_INPUTS = new Set(['submit', 'image', 'reset', 'button', 'color', 'file']);
  // What Space clicks: as it comes up, where it went down (Blink's HTMLElement::HandleKeyboardActivation).
  const spaceClicks = (id) => isElementId(id) && !isDisabledControl(id) && (isHtml(id, 'button')
    || (isHtml(id, 'input') && (BUTTON_INPUTS.has(inputType(id)) || ['checkbox', 'radio'].includes(inputType(id)))));
  let spaceHeld = 0;
  // A key's default action (the page did not cancel its keydown): true when it did something.
  function keyDefault(m, id) {
    const i = m.init || {};
    const key = i.key, ctrl = !!(i.ctrlKey || i.metaKey), shift = !!i.shiftKey;
    // Enter is a character too: its keypress comes first, and what Enter does is that event's default action (a new
    // line, a button's click, the form's submission), as in Blink; a link acts on the keydown, without one, and so does a
    // list here (it opens; Chromium's sends its form).
    if (key === 'Enter' && !i.metaKey && !i.isComposing && !(isElementId(id) && (isHtml(id, 'select') || (isHtml(id, 'a') && getA(id, 'href') !== null)))) {
      // (To what has the focus now: the keydown's handlers may have moved it.)
      if (m.target === 'active') id = focused;
      const code = ctrl ? 10 : 13; // (Blink's: a line feed with Ctrl, which sends no form.)
      if (!keypress(id, key, code, i)) return true;
      if (code === 13 && isElementId(id) && isHtml(id, 'input') && !isDisabledControl(id)) {
        const type = inputType(id);
        if (BUTTON_INPUTS.has(type)) { clickElement(wrap(id), true); return true; }
        // (A field of one line takes no new line, but is asked: a page that refuses it keeps the form too.)
        if (editable(id) && !beforeInput(id, 'insertLineBreak')) return true;
        commitTyped(id);
        const form = formOwner(id);
        if (form) submitImplicitly(form, TEXT_INPUTS.has(type));
        return true;
      }
    }
    // (From a text field too: what is open closes, and Tab goes on. The host moved its own focus at that Tab, and the
    // page never heard of it: what was typed next, a password, went into the field left.)
    if (!ctrl && !i.altKey && !i.isComposing && !(selectPopup && (selectPopup.id === id || inPicker(id)))) {
      if (key === 'Escape' && closeWatched()) return true;
      if (key === 'Tab' && editable(id)) { focusNext(shift); return true; }
    }
    const host = editable(id) ? 0 : caretHost();
    if (host && editingKey(host, i)) return true;
    if (editable(id)) {
      const el = wrap(id);
      const v = fieldText(id);
      const [s, e, direction] = selectionOf(id);
      // (On macOS what the pointer selected has no direction: an arrow moves the end on its side.)
      // (Option and the left arrow alone go from its end.)
      const backward = direction === 'backward' || (lilyMacintosh && direction === 'none' && ((shift && key === 'ArrowLeft') || key === 'ArrowUp' || key === 'Home'));
      const anchor = backward ? e : s, focusAt = backward ? s : e;
      const textarea = isHtml(id, 'textarea');
      // (macOS: Option for a word, Command for the line and the text; elsewhere Control for a word and the text.)
      const word = lilyMacintosh ? !!i.altKey : ctrl, line = lilyMacintosh && !!i.metaKey;
      const move = (to) => {
        to = Math.max(0, Math.min(v.length, to));
        // (What is typed after a move is undone on its own.)
        if (fieldEdits.has(el)) fieldEdits.get(el).open = false;
        if (shift) selectInField(id, Math.min(anchor, to), Math.max(anchor, to), to < anchor ? 'backward' : 'forward', to === anchor ? 0 : SELECT);
        else selectInField(id, to, to);
        if (to !== focusAt) showTyped(id, true);
        return true;
      };
      switch (key) {
        case 'Backspace':
          if (s !== e) return editText(id, s, e, '', 'deleteContentBackward');
          if (s === 0) return beforeInput(id, line ? 'deleteSoftLineBackward' : word ? 'deleteWordBackward' : 'deleteContentBackward') || true;
          if (line) return editText(id, lineStart(v, s) < s ? lineStart(v, s) : s - 1, s, '', 'deleteSoftLineBackward');
          return word ? editText(id, wordLeft(v, s), s, '', 'deleteWordBackward') : editText(id, s - charBefore(v, s), s, '', 'deleteContentBackward');
        case 'Delete':
          if (s !== e) return editText(id, s, e, '', 'deleteContentForward');
          if (s === v.length) return beforeInput(id, line ? 'deleteSoftLineForward' : word ? 'deleteWordForward' : 'deleteContentForward') || true;
          if (line) return editText(id, s, lineEnd(v, s) > s ? lineEnd(v, s) : s + 1, '', 'deleteSoftLineForward');
          return word ? editText(id, s, wordRight(v, s), '', 'deleteWordForward') : editText(id, s, s + charAfter(v, s), '', 'deleteContentForward');
        case 'Enter':
          return textarea && !ctrl ? editText(id, s, e, '\n', 'insertLineBreak') : false;
        case 'ArrowLeft':
          if (line) return move(lineStart(v, shift ? focusAt : s));
          if (!shift && s !== e && !word) return move(s);
          return move(word ? wordLeft(v, focusAt) : focusAt - charBefore(v, focusAt));
        case 'ArrowRight':
          if (line) return move(lineEnd(v, shift ? focusAt : e));
          if (!shift && s !== e && !word) return move(e);
          return move(word ? wordRight(v, focusAt) : focusAt + charAfter(v, focusAt));
        case 'Home':
          return move(textarea && !ctrl ? lineStart(v, focusAt) : 0);
        case 'End':
          return move(textarea && !ctrl ? lineEnd(v, focusAt) : v.length);
        case 'ArrowUp': case 'ArrowDown': {
          if (line) return move(key === 'ArrowUp' ? 0 : v.length);
          if (!textarea) return false;
          const ls = lineStart(v, focusAt), col = focusAt - ls;
          if (key === 'ArrowUp') return ls === 0 ? move(0) : move(Math.min(lineStart(v, ls - 1) + col, ls - 1));
          const le = lineEnd(v, focusAt);
          return le === v.length ? move(v.length) : move(Math.min(le + 1 + col, lineEnd(v, le + 1)));
        }
      }
      // macOS' own keys of a text (Control and a letter), as in an editing host.
      if (lilyMacintosh && i.ctrlKey && !i.metaKey && !i.altKey) {
        switch (String(key).toLowerCase()) {
          // (A selection is left at its edge.)
          case 'a': return move(lineStart(v, shift ? focusAt : s));
          case 'e': return move(lineEnd(v, shift ? focusAt : e));
          case 'b': return move(!shift && s !== e ? s : focusAt - charBefore(v, focusAt));
          case 'f': return move(!shift && s !== e ? e : focusAt + charAfter(v, focusAt));
          case 'h': return s !== e || s > 0 ? editText(id, s !== e ? s : s - charBefore(v, s), e, '', 'deleteContentBackward') : true;
          case 'd': return s !== e || s < v.length ? editText(id, s, s !== e ? e : s + charAfter(v, s), '', 'deleteContentForward') : true;
          case 'k': return s !== e || s < v.length ? editText(id, s, s !== e ? e : lineEnd(v, s) > s ? lineEnd(v, s) : s + 1, '', 'deleteHardLineForward') : true;
        }
      }
      if (ctrl && !i.altKey) {
        switch (String(key).toLowerCase()) {
          case 'z': return undoField(id, !shift);
          case 'y': if (!lilyMacintosh) return undoField(id, false); break;
          case 'a': selectInField(id, 0, v.length, 'none', SELECT); return true;
          case 'c': return clipboardAction(id, 'copy', v.slice(s, e), null) || true;
          case 'x': return clipboardAction(id, 'cut', v.slice(s, e), () => editText(id, s, e, '', 'deleteByCut')) || true;
          case 'v': return pasteAction(id, (t) => editText(id, s, e, t, 'insertFromPaste', t));
        }
      }
      return false;
    }
    if (ctrl && !i.altKey) {
      switch (String(key).toLowerCase()) {
        case 'c': return clipboardAction(id, 'copy', null, null);
        case 'x': return clipboardAction(id, 'cut', null, null);
        case 'v': return pasteAction(id, null);
      }
    }
    if (!ctrl && isElementId(id) && isHtml(id, 'select') && selectKey(id, key, i.altKey)) return true;
    if (!ctrl && !i.altKey && isElementId(id) && isHtml(id, 'select') && !canPick(id) && rowKey(id, key, i)) return true;
    if (!ctrl && selectPopup && isElementId(id) && isHtml(id, 'option') && inPicker(id) && selectKey(selectPopup.id, key, i.altKey)) return true;
    if (isElementId(id) && isSlider(id) && !isDisabledControl(id) && slideKey(id, key)) return true;
    if (key === ' ' && !i.metaKey && spaceClicks(id)) { spaceHeld = id; return true; }
    if (key === 'Tab' && !ctrl && !i.altKey) { focusNext(shift); return true; }
    if (key === 'Enter' && isElementId(id) && (isHtml(id, 'button') || (isHtml(id, 'a') && getA(id, 'href') !== null))) {
      clickElement(wrap(id), true);
      return true;
    }
    return false;
  }
  // Text typed (the host's characters, after their key): into the focused text control, as the user's insertText.
  function textInput(m) {
    const init = m.init || {};
    const data = String(init.data ?? '');
    const id = focused;
    if (!data) return '';
    // A character typed fires keypress first, as browsers do between keydown and the text's input: xterm.js takes the
    // terminal's characters there (and cancels it, which keeps the character out of its text area); cancelled, it is
    // not inserted. (Not for several characters at once: an input method's text has none.)
    if (Array.from(data).length === 1) {
      if (!keypress(id, data, data.codePointAt(0), init)) return 'handled';
    }
    // (Into what has the focus now: keypress's handlers may have moved it.)
    const into = focused;
    if (!editable(into)) return typeText(data) ? 'handled' : '';
    const [start, end] = selectionOf(into);
    editText(into, start, end, data, 'insertText', data);
    return 'handled';
  }

  // The document read and its scripts run, to its load event. It stops where a browser's parser or its deferred scripts
  // wait for a file (yielding its name, null for load, undefined for a turn of the host), the page going on
  // meanwhile (timers, input, the scripts that came).
  function* readPage(model, source) {
    const later = [];
    parsing = treeRead = true;
    // (What the compile was told of the whole page holds from each `<meta name=referrer>` on alone.)
    if (shared.network && !realmParent) hostCall('page.policy', pageSays = '');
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
      } else {
        // (Its doctype, null without one, and its mode; a host that says neither has a page in standards mode.)
        const doctype = model.d === undefined ? ['html', '', ''] : model.d;
        if (doctype) N.insert(mainDocument, N.createDoctype(mainDocument, ...doctype.map(String)), 0);
        N.setQuirks(mainDocument, model.m === 1 || model.m === 2 ? model.m : 0);
        N.setHostId(mainDocument, model.i ?? 0);
        const root = model.t === 'html' ? model : (model.c || []).find((n) => n.t === 'html');
        bodyModel = (root && root.c || []).find((n) => n.t === 'body') ?? null;
        const lists = [[model.t === '#document' || model.t === '#fragment' ? model.c || [] : [model], 0, mainDocument, HTML_NS]];
        for (let waits; (waits = buildChildren(lists, later)) !== null;) {
          parsing = false;
          yield waits.name;
          parsing = true;
          runParsedScript(waits.id);
        }
      }
    } finally {
      parsing = treeRead = false;
      bodyModel = null;
    }
    reorderParseInserted();
    for (const host of declaredHosts.splice(0)) N.resend(host);
    updateTarget();
    // (To what a script asked before it was read, or the page's own address.)
    goToFragment();
    const read = () => {
      currentScript = null;
      reportTitle();
      reportIcons();
      documentFontsReady();
      withdrawLilyframe();
    };
    if (readStopped) return read();
    readyState = 'interactive';
    // (Another page left its pictures for a view transition to this one: `revealPage`.)
    if (hostCall('vt.arrives', '') === '1') { arriving = true; wantFrame(); }
    timePage('domInteractive');
    const run = (id, module) => {
      if (readStopped) return;
      if (runScriptElement(id, module)) fireLoadOrError(id, 'load');
      checkpoint();
    };
    for (const [id, module] of later) {
      const name = scriptComing(id, module);
      if (name !== null && scriptSays(id, 'async') !== null) {
        asyncComing++;
        comingScripts.push({ name, ordered: false, run: () => { run(id, module); if (--asyncComing === 0 && loadWaits && !loadHeld()) readOn(); } });
        continue;
      }
      if (name !== null) yield name;
      run(id, module);
      // After a download, the parser runs inside a pump. Give the host its
      // turn between scripts, before their combined time trips its watchdog.
      if (readWaits && !readStopped && pumpSlice > 0 && realNow() - readTurn >= pumpSlice) yield;
    }
    if (readStopped) return read();
    currentScript = null;
    copyAllSelected();
    fireEvent(documentObject, new Event('readystatechange'));
    checkpoint();
    reportTitle();
    reportIcons();
    timePage('domContentLoadedEventStart');
    fireEvent(documentObject, new Event('DOMContentLoaded', { bubbles: true }));
    checkpoint();
    settlePageLinks();
    documentFontsReady();
    if (readStopped) return withdrawLilyframe();
    timePage('domContentLoadedEventEnd');
    while (loadHeld()) yield null;
    if (readStopped) return withdrawLilyframe();
    timePage('domComplete');
    readyState = 'complete';
    fireEvent(documentObject, new Event('readystatechange'));
    checkpoint();
    timePage('loadEventStart');
    fireEvent(G, new Event('load'), true);
    checkpoint();
    timePage('loadEventEnd');
    loadOver = true;
    // The document loaded: the page's powers no script took are gone (a script added later finds none).
    withdrawLilyframe();
    fireEvent(G, new PageTransitionEvent('pageshow', { persisted: false }), true);
    checkpoint();
  }
  function readOn() {
    loadWaits = false;
    if (readWaits) readTurn = realNow();
    let value, done = true;
    try { ({ value, done } = pageRead.next()); } finally {
      if (done) {
        pageRead = null;
        if (readWaits) hostCall('page.reads', '');
      }
    }
    if (done) return;
    if (!readWaits) { readWaits = true; hostCall('page.reads', '1'); }
    if (value === null) loadWaits = true;
    else if (value === undefined) queueTask(readOn);
    else comingScripts.push({ name: value, ordered: false, run: readOn });
  }

  function ownMutations() {
    if (selectPopup && (selectPopup.panel && !selectPopup.panel.isConnected || !canPick(selectPopup.id))) closeSelectPopup();
    if (message) placeMessage();
    // (What changed may have given an animation another place along its scroll, or its first: known once it is laid out,
    // so asked again after.)
    if (movedPage || N.version() !== lastFlushedDomVersion || hostRecords.length) { movedPage = !movedPage; driveAnimations(true); }
    flushNative();
    tellDefined();
    flushAnimationRecords();
    flushCanvases();
    if (mediaApi) mediaApi.place();
    if (hostRecords.length) layoutChanged();
    // (After: where the caret is lays nothing out.)
    flushSelection();
    const out = '[' + hostRecords.join(',') + ']';
    hostRecords.length = 0;
    reclaimNodes();
    return out;
  }
  let hostLoaded = false;
  const hostFunctions = {
    // An iframe of this page shows another document (its element); this page's own part of a step through the history of the
    // window's pages, so many entries of its own further.
    __lily_frame_went(text) { const iframe = N.byHostId(+text); if (iframe) frameWent(iframe); },
    __lily_history(text) { const index = historyIndex + +text; if (index >= 0 && index < sessionHistory.length) queueTask(() => traverse(index)); },
    // The page around, or one beside it, of this page's origin, sent it to a javascript: address.
    __lily_javascript(text) { runTask(() => runScriptAddress(text)); },
    // `window.name`, which this frame's next document has.
    __lily_name() { return frameName; },
    // An iframe's realm made for the page its parent already holds (086-frames.js's realizeFrame: an about:blank or
    // srcdoc page of the parent's origin, frameScripts off): its address, viewport and name; its document as it is,
    // loaded (nothing parsed again, none of its scripts run, no load event: the parent's page fired its iframe's).
    __lily_adopt(text) {
      if (hostLoaded || !realmParent) return;
      const m = JSON.parse(text);
      const url = typeof m.href === 'string' ? m.href : 'about:blank';
      mainState().url = url;
      sessionHistory.length = 0;
      sessionHistory.push({ url, state: null });
      historyIndex = 0;
      frameName = typeof m.name === 'string' ? m.name : '';
      if (Array.isArray(m.viewport)) viewport = m.viewport;
      timeOrigin = typeof m.timeOrigin === 'number' ? m.timeOrigin : Date.now();
      hostLoaded = true;
      readyState = 'complete';
      clock = 0;
      if (m.liveClock) runClock();
    },
    // This realm's page, an iframe's empty one that something was put in, is the host's to show from now on
    // (08695-written.js).
    __lily_attach(text) { return attachPage(JSON.parse(text)); },
    __lily_load(text) {
      if (!workerOptions) Object.defineProperty(G, 'location', { configurable: false });
      const m = JSON.parse(text);
      const url = m.href || 'about:blank';
      mainState().url = url;
      // (A srcdoc's in a world of its own: the address of the page around it, which its own relative ones are read against.)
      if (typeof m.base === 'string') madeBy.base = m.base;
      applySecureContext(m.secureContext);
      // Lowered: its workers, in realms of their own, follow it down (0865-workers.js).
      if (!pageSecureContext()) lowerWorkerRealms();
      // The document the host loads is handed the page's powers once (its first script takes them).
      defineLilyframe();
      sessionHistory.length = 0;
      sessionHistory.push({ url, state: null });
      historyIndex = 0;
      frameName = m.name || '';
      if (m.viewport) viewport = m.viewport;
      if (m.colorScheme) colorScheme = m.colorScheme;
      if (m.window) applyWindowState(m.window, true);
      reportedTitle = null;
      // (Never for an opaque origin's page: no cookie is its.)
      if (m.cookie && !m.opaque && !opaqueOrigin) for (const c of String(m.cookie).split(';')) setCookie(c);
      timeOrigin = m.timeOrigin || Date.now();
      N.setRecording(false);
      for (const c of childIds(mainDocument)) N.remove(c);
      N.setRecording(true);
      // The host's records are the main realm's (an iframe's realm leaves them).
      if (!realmParent) N.takeRecords();
      lastFlushedDomVersion = -1;
      hostRecords.length = 0;
      invalidateLayoutCache();
      // The host's on the first load only: a later __lily_load, which a page can make itself, keeps it.
      if (!hostLoaded) {
        // (A page from the web whose network is an Electron app's main process: its cookies and navigations are its.)
        networkPage = !!m.network;
        corsPage = networkPage || typeof m.corsOrigin === 'string';
        // (Of all this world's realms: an iframe's asks for its iframes' and its workers' texts as this page does.)
        // (So does one of no address, a srcdoc or a data: URL's document, within a page from the web: `ofNetwork`.)
        if (networkPage || m.ofNetwork === true) shared.network = true;
        frameScripts = !!m.frameScripts;
        holdsLoad = !!m.liveClock;
        hostGoes = m.goes === true && !realmParent;
        frameWorld = !!m.frame && !realmParent;
        hostForms = hostGoes && networkPage && !frameWorld && m.formNavigation === true;
        pageFocus = !frameWorld;
        frameCrossOrigin = frameWorld && !!m.crossOrigin;
        if (typeof m.referrer === 'string') pageReferrer = m.referrer;
        if (typeof m.status === 'number') pageStatus = m.status;
        sharesWorld = m.family === true && !realmParent;
        if (Array.isArray(m.pages)) pagesAround = m.pages;
        if (m.scriptless === true) scriptlessDocuments.add(mainDocument);
        const around = pageOut(1);
        if (around !== null) {
          Object.defineProperty(G, 'frameElement', { get: () => ownHooks.dead ? null : around.elementOf(ownPage), configurable: true, enumerable: false });
          around.frameCame(+m.element, ownPage);
        }
        if (Array.isArray(m.ancestors)) pageAncestors = m.ancestors.filter((o) => typeof o === 'string');
        // (An opaque origin's page: no storage, no cookies, no caches. Its `caches` (0868-cache-storage.js) is
        // replaced by what Chromium gives it, a SecurityError to read, as it is in Chromium.)
        opaqueOrigin = m.opaque === true;
        if (opaqueOrigin) {
          Object.defineProperty(G, 'caches', {
            get() { refuseOpaque('read', 'caches', 'Window', "Cache storage is disabled because the context is sandboxed and lacks the 'allow-same-origin' flag.", "Cache storage is disabled inside 'data:' URLs."); },
            configurable: true, enumerable: false,
          });
        }
        // (The user agent the host gives this page: navigator's, and its requests'.)
        if (typeof m.userAgent === 'string' && m.userAgent.trim()) pageUserAgent = m.userAgent;
        if (typeof m.language === 'string' && /^[a-z]{2,8}(-[a-z0-9]{1,8})*$/i.test(m.language)) {
          pageLanguages = languagesOf(m.language);
          if (!frameWorld) hostCall('net.language', m.language);
        }
        if (Array.isArray(m.standardSchemes)) {
          for (const scheme of m.standardSchemes) if (typeof scheme === 'string' && /^[a-z][a-z0-9+.-]*$/.test(scheme)) standardSchemes.add(scheme + ':');
        }
      }
      hostLoaded = true;
      readyState = 'loading';
      clock = 0;
      if (m.liveClock) runClock();
      delete documents.get(mainDocument).encoding;
      pageModel = m.document ?? null;
      pageSource = typeof m.html === 'string' ? m.html : null;
    },
    __lily_run() {
      const model = pageModel;
      const source = pageSource;
      pageModel = pageSource = null;
      if (!model && source === null) return;
      pageRead = readPage(model, source);
      readOn();
    },
    __lily_event(text) {
      invalidateLayoutCache();
      const m = JSON.parse(text);
      // The user's gestures give the window its activation (HTML's activation-triggering input events).
      if ((m.class === 'pointer' && m.type === 'down') || (m.class === 'mouse' && (m.type === 'mousedown' || m.type === 'pointerdown'))
        || (m.class === 'keyboard' && m.type === 'keydown' && (m.init || {}).key !== 'Escape')) noteActivation();
      // The user's own paste or copy (Ctrl+V, Shift+Insert; Ctrl+C, Ctrl+X, Ctrl+Insert, Shift+Delete), for this call only:
      // the clipboard is theirs to give or take, with no capability (07-window.js; trust.rs checks the same natively).
      const k = m.class === 'keyboard' && m.type === 'keydown' ? (m.init || {}) : null;
      if (pointerLock && ((k && k.key === 'Escape') || (m.type === 'blur' && m.target === 'window'))) {
        releasePointerLock(false);
        // (Escape ends the full screen with it, as in Blink.)
        if (k) { escapeFullscreen(); checkpoint(); return 'prevented'; }
      }
      if (k && k.key === 'Escape' && escapeFullscreen()) return '';
      // (Taken out by what tells the focus nothing: no key goes to what is no more in the page.)
      if (focused && !isConnected(focused)) focusDropped(focused);
      if (k) keyShowsFocus(k);
      const keyName = k ? String(k.key || '') : '', lowerKey = keyName.toLowerCase(), command = !!(k && (k.ctrlKey || k.metaKey));
      const clipboardKeyBefore = userClipboardKey;
      userClipboardKey = !k ? null
        : (command && lowerKey === 'v') || (k.shiftKey && keyName === 'Insert') ? 'paste'
          : (command && (lowerKey === 'c' || lowerKey === 'x' || keyName === 'Insert')) || (k.shiftKey && keyName === 'Delete') ? 'copy' : null;
      try {
      if (m.class === 'pointer' || m.class === 'text' || m.class === 'compose') {
        const r = m.class === 'pointer' ? pointerInput(m) : m.class === 'text' ? textInput(m) : composeInput(m);
        checkpoint();
        return r;
      }
      // What has the focus shows no more, the host says of the layout it has just made.
      // (Asked afresh: an animation or the window's size may have hidden it, nothing of the page changed.)
      if (m.type === 'unshown') { invalidateLayoutCache(); keepFocus(true); checkpoint(); return ''; }
      // The focus among the pages in pages: given to this one or taken (`pageFocus`); Tab that comes into it, or that one of
      // its iframes lets go on.
      if (m.type === 'pagefocus') { givePageFocus(m.on === true); checkpoint(); return ''; }
      // (The host takes the pointer back: Escape where another page has the keys, its window left.)
      if (m.type === 'pointerunlock') { releasePointerLock(false); checkpoint(); return ''; }
      if (m.type === 'tab') { focusNext(m.back === true, m.entering === true); checkpoint(); return ''; }
      // 'active': what has the focus (a key's target), the body when nothing has.
      const target = m.target === 'window' ? G : m.target === 'document' ? documentObject
        : m.target === 'active' ? (focused ? wrap(focused) : (wrap(bodyOf(mainDocument)) || documentObject)) : wrap(N.byHostId(+m.target));
      if (!target) return '';
      const init = Object.assign({ bubbles: m.bubbles !== false, cancelable: m.cancelable !== false, composed: true, view: G }, m.init || {});
      const id = idOf(target);
      if (m.type === 'focus' || m.type === 'blur') {
        focusElement(m.type === 'focus' ? id || 0 : 0, true, m.by);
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
        if (m.type === 'change') changedByUser(id);
        fireEvent(target, new G.InputEvent('input', { bubbles: true, composed: true, data: init.data ?? null, inputType: init.inputType || 'insertText' }));
        if (m.type === 'change') fireEvent(target, new Event('change', { bubbles: true }));
        checkpoint();
        return '';
      }
      // The host's CSS animations and transitions (animationstart…, transitionend…): AnimationEvent, TransitionEvent,
      // not composed (CSS Animations 1 §4.2, CSS Transitions 1 §6).
      const ofCss = m.class === 'animation' || m.class === 'transition';
      if (ofCss) init.composed = false;
      if (ofCss && m.others && m.others.length) lookForHandlers(m.others);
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
      if (C === KeyboardEvent && composition) init.isComposing = true;
      const event = new C(m.type, init);
      const ok = fireEvent(target, event);
      if (ok && m.class === 'mouse' && m.type === 'mousedown' && id !== undefined) {
        let f = id;
        while (f && N.kind(f) === 1 && !isFocusable(f)) f = N.parent(f);
        focusRing.keyed = false;
        focusElement(f && N.kind(f) === 1 ? f : 0, true, 'press');
      }
      // A key the page did not cancel: its default action (in a text control, Tab, Enter on a button…).
      // (229: the input method's, which has its say after it.)
      const handled = ok && m.class === 'keyboard' && m.type === 'keydown' && (init.keyCode === 229 || keyDefault(m, id || 0));
      if (m.class === 'keyboard' && m.type === 'keyup' && init.key === ' ') {
        const held = spaceHeld;
        spaceHeld = 0;
        if (ok && held && held === focused && spaceClicks(held)) clickElement(wrap(held), true);
      }
      checkpoint();
      if (ofCss) return 'heard:' + shared.cssHeard;
      return ok && !handled ? '' : 'prevented';
      } finally { userClipboardKey = clipboardKeyBefore; }
    },
    // `on` and the elements whose listeners may refuse a wheel, by their numbers in the host; `everywhere`.
    __lily_wheel_refusers() {
      if (wheelRefusers.everywhere) return 'everywhere';
      let on = 'on';
      for (const id of wheelRefusers.on) { const h = N.hostId(id); if (h > 0) on += ' ' + h; }
      return on;
    },
    // The time between two frames of the screen the page is on, in milliseconds.
    __lily_frame_step(text) { setFrameStep(+text); return ''; },
    // The page's clock now, before a script runs outside a pump (an event, a message of the main process).
    __lily_clock(text) { setClock(+text || 0); return ''; },
    // What the page waits for comes at once, the clock standing still (a film's frame): "1" when there was something.
    __lily_hasten() { return hasten(); },
    __lily_led(text) { led(+text || 0); return ''; },
    __lily_pump(text) { invalidateLayoutCache(); return toldDue = pump(+text || 0); },
    __lily_next() { return toldDue = nextDue(); },
    __lily_net_close() { netCloseRealm(); return ''; },
    __lily_awaits() { return String(netAwaited()); },
    __lily_pty(text) { deliverPty(text); return ''; },
    __lily_node(text) { deliverNode(text); return ''; },
    __lily_plugin(text) { deliverPlugin(text); return ''; },
    __lily_dialog(text) { deliverDialog(text); return ''; },
    __lily_menu(text) { deliverMenu(text); return ''; },
    // A message from the page around this world's iframe (its `contentWindow.postMessage`, through the host): the
    // origin of the page that sent it (the host's word, never the message's), then the message (frameMessage's text).
    __lily_message(text) { // NOSONAR: an entry point: the engine reads its answer as a string, empty here
      if (!frameWorld) return '';
      const nl = S.apply(S.indexOf, text, ['\n']);
      if (nl < 0) return '';
      fireFrameMessage(S.apply(S.slice, text, [0, nl]), S.apply(S.slice, text, [nl + 1]), parentWindow());
      return '';
    },
    // A message from another iframe of the page around (siblingWindow): its serial, the origin of its page (the host's
    // word), then the message; its source is that iframe's window.
    __lily_side_message(text) { // NOSONAR: an entry point: the engine reads its answer as a string, empty here
      const nl = S.apply(S.indexOf, text, ['\n']);
      const nl2 = nl < 0 ? -1 : S.apply(S.indexOf, text, ['\n', nl + 1]);
      if (!frameWorld || nl2 < 0) return '';
      const origin = S.apply(S.slice, text, [nl + 1, nl2]);
      const same = origin !== 'null' && origin === G.location.origin;
      fireFrameMessage(origin, S.apply(S.slice, text, [nl2 + 1]), siblingWindow(S.apply(S.slice, text, [0, nl]), same ? 'same' : 'other'));
      return '';
    },
    // A message one of this page's iframes posted (`parent.postMessage` in its world): the iframe element's host id,
    // the origin of its page (the host's word), then the message; its source is the iframe's contentWindow.
    __lily_frame_message(text) { // NOSONAR: an entry point: the engine reads its answer as a string, empty here
      const nl = S.apply(S.indexOf, text, ['\n']);
      const nl2 = nl < 0 ? -1 : S.apply(S.indexOf, text, ['\n', nl + 1]);
      if (nl2 < 0) return '';
      const element = S.apply(S.slice, text, [0, nl]), source = frameElementWindow(element);
      afterFrameLoad(element, () => fireFrameMessage(S.apply(S.slice, text, [nl + 1, nl2]), S.apply(S.slice, text, [nl2 + 1]), source));
      return '';
    },
    // A message from a page further than those (farWindow): the way to it, `up` and the serials in, the iframe element of
    // this page the way begins in (or nothing), the origin of its page (the host's word), then the message.
    __lily_far_message(text) { // NOSONAR: an entry point: the engine reads its answer as a string, empty here
      let from = 0;
      const line = () => {
        const start = from, nl = S.apply(S.indexOf, text, ['\n', from]);
        from = nl + 1;
        return S.apply(S.slice, text, [start, nl]);
      };
      const up = +line(), way = line(), element = line(), origin = line();
      const same = origin !== 'null' && origin === G.location.origin;
      const near = way === '' || S.apply(S.indexOf, way, [',']) < 0;
      const source = way === '' ? windowOut(up) : near && up === 0 ? frameElementWindow(element) : near && up === 1 ? siblingWindow(way, same ? 'same' : 'other') : farWindow(up, way, same, element);
      fireFrameMessage(origin, S.apply(S.slice, text, [from]), source);
      return '';
    },
    __lily_mutations() {
      const out = ownMutations();
      tellBlankFrames();
      return out;
    },
    // The host scrolled the window or a box ([host id or null for the window, x, y]): what the user scrolled, or where
    // the host put it. Once a frame at most, with what changed.
    __lily_scrolled(text) {
      const r = JSON.parse(text);
      // One [host id or null, x, y], or a list of them (the window and the boxes the user scrolled in the same frame).
      if (message) queueTask(() => { if (message) placeMessage(); });
      for (const [h, x, y] of Array.isArray(r[0]) ? r : [r]) {
        // (A picker the page draws follows its list; its own scrolling moves neither.)
        if (selectPopup && !selectPopup.panel) queueTask(() => { if (selectPopup && !selectPopup.panel) placePicker(selectPopup.id); });
        else if (selectPopup && (h === null || N.byHostId(+h) !== idOf(selectPopup.panel))) closeSelectPopup();
        if (h === null) { windowScrolledTo(finite(x), finite(y)); continue; }
        const id = N.byHostId(+h);
        if (id) boxScrolledTo(id, finite(x), finite(y));
      }
      driveAnimations(false);
    },
    // What the user selected in the page's text ([its two ends], null for nothing).
    __lily_selection(text) { invalidateLayoutCache(); selectionFromHost(text); checkpoint(); return ''; },
    // Lazy images that came near the window (their host ids): their pictures are asked for.
    __lily_images_near(text) {
      for (const h of JSON.parse(text)) { const id = N.byHostId(+h); if (id) imageNear(id); }
    },
    // Pictures not shown for want of room, the page showing too much at once (the host ids of their images): each hears `error`.
    __lily_pictures_refused(text) {
      for (const h of JSON.parse(text)) { const id = N.byHostId(+h); if (id) queueTask(() => fireLoadOrError(id, 'error')); }
    },
    // Pictures of the web came (what `image.coming` was asked for each, tabs between them): the images that wait for them
    // ask again, in a task.
    // The pictures asked for ahead (`image.decode`) that the host can draw now, or cannot have.
    __lily_pictures_decoded(text) { picturesDecoded(text); return ''; },
    __lily_pictures_come(text) { queueTask(() => askLateImages(text.split('\t'))); },
    // The host laid the page out again (an image's size arrived, a transition or an animation moved a box): the
    // intersection and resize observers look again at the next frame, as a browser's do at each rendering.
    __lily_relaid() {
      layoutChanged();
      driveAnimations(false);
    },
    __lily_viewport(text) {
      closeSelectPopup();
      viewport = JSON.parse(text);
      mediaChanged();
      layoutChanged();
      queueTask(() => { fireEvent(G, new Event('resize')); fireEvent(visualViewportObject, new Event('resize')); });
    },
    __lily_window(text) { applyWindowState(JSON.parse(text), false); return ''; },
    // What the user ticked before this world was made (a page without scripts ticks its boxes itself): `id tick pressed`.
    __lily_ticked(text) {
      for (const one of text.split(',')) {
        const [host, on, pressed] = one.split(' ').map(Number), id = N.byHostId(host);
        if (!id) continue;
        setCheckedness(id, on === 1, true);
        if (pressed) changedByUser(id);
      }
    },
    __lily_visibility(text) {
      const hidden = text === 'hidden';
      if (hidden === pageHidden) return;
      pageHidden = hidden;
      restTimers();
      // (No frame would come for it.)
      if (hidden && activeTransition) skipTransition(activeTransition, aborted('InvalidStateError', 'aborted because of invalid state. The page is hidden'));
      if (hidden) releasePointerLock(false);
      else if (frameDue !== null && frameDue <= clock) frameDue = nextFrame();
      childRealms.each((r) => { if (r.__lily_visibility) r.__lily_visibility(hidden ? 'hidden' : 'visible'); });
      queueTask(() => fireEvent(documentObject, new Event('visibilitychange', { bubbles: true })));
    },
    // The page is asked to go (`asked`), or goes: its last events (07-window.js).
    __lily_leave(text) { if (text === 'asked') askedToGo(); else lastEvents(); return ''; },
  };
  for (const name of Object.keys(hostFunctions)) hostFunctions[name] = pageEntry(hostFunctions[name]);
  // For an iframe's page of this origin to be made in this world: its document, and what the world's pages share (the
  // engine's lilyjs_new_page). A page gone.
  hostFunctions.__lily_new_page = () => {
    const doc = N.createDocument();
    N.setHtmlDocument(doc, true);
    return [doc, shared];
  };
  hostFunctions.__lily_document = () => mainDocument;
  hostFunctions.__lily_gone = () => { pageDies(); return ''; };
  hostFunctions.__lily_resolve = resolveModule;
  hostFunctions.__lily_module_source = moduleSources;
  // Where the host reads a module's source (moduleSources's first `script.load`), for an engine that asks the host
  // itself: the text then goes from the host's answer to the engine's without being a JS string in between
  // (VsCompiled's 18.9 MB workbench: 60 ms, and 38 MB made and thrown away). null when only moduleSources can tell (a
  // blob: or data: module); the engine calls moduleSources too when the host has nothing there.
  // (Told of each module the engine loads, it notes that the page has it: moduleSources says when it has not.)
  hostFunctions.__lily_module_place = (url) => {
    if (modulesHad.get(url) === false || /^(blob|data):/i.test(url)) return null;
    modulesHad.set(askedInPlace = url, true);
    return moduleAsked(url);
  };
  // A module's imports, from the engine's loader as soon as it is compiled (its specifiers, its name): asked ahead.
  hostFunctions.__lily_module_ahead = (specifiers, base) => {
    if (!/^https?:/i.test(currentURL())) return;
    const names = [];
    for (const s of specifiers) {
      try { names.push(resolveModule(String(s), base)); } catch { /* the import says so when it is reached */ }
    }
    scriptsAhead(names, true);
  };
  hostFunctions.__lily_module_url = moduleURL;
  // A task of this realm for the engine (import()'s module loaded and run in one, never inside the call: v8world.rs's
  // dynamic_import, lilyjs.c's dynamic_import): it runs in the pump that queued it, after the tasks before it.
  hostFunctions.__lily_later = (task) => { queueTask(task); };
  // An exception thrown by one of this realm's microtasks while another realm's checkpoint ran it (the engine keeps one
  // queue of jobs for all the realms of a world): reported here, to this realm's error event, never to the realm that
  // ran the checkpoint (lilyjs.c, microtasks_call).
  hostFunctions.__lily_report_exception = (e) => { reportException(e); };
  // A promise of this realm rejected with no handler, or handled after that (the engine's tracker, 05-events.js).
  hostFunctions.__lily_rejection = rejection;
  // The resolver for a host that asks with one string (`[specifier, base]`): its tests.
  hostFunctions.__lily_resolve_pair = (text) => { const [s, b] = JSON.parse(text); return resolveModule(s, b); };
  // A worker's scope: the entries the realm that made it calls (0865-workers.js).
  if (workerOptions) Object.assign(hostFunctions, workerEntries());
  // Given to the engine, which calls them from there (lilyjs_call, the module loader): no global of theirs, so a page's
  // script can neither call them (`__lily_load` with another address or capabilities, `__lily_event` as a forged user
  // gesture) nor put its own in their place. (An engine without __lily_entries: the old read-only globals.)
  if (typeof registerEntries === 'function') registerEntries(Object.freeze(Object.assign(Object.create(null), hostFunctions)));
  else for (const [name, fn] of Object.entries(hostFunctions))
    Object.defineProperty(G, name, { value: fn, writable: false, configurable: false, enumerable: false });
