  // ---- The pages of one origin in one world. ----
  //
  // An iframe's page of the origin of the page around it lives in that page's world (HTML's similar-origin window agent):
  // a realm of its own, with its own host entries and its own host page, over the one native DOM and the one table of
  // wrappers of the world. `parent`, `top`, `frames[0]`, `contentWindow`, `contentDocument` and `frameElement` are then the
  // things themselves. The host says which pages are of one origin (`__lily_load`'s `family` and `pages`), never a page;
  // one of another origin is in a world of its own, and shares no object with this one.

  // The world's pages: by their numbers (the engine's: 0 its own page), by their documents; the one whose entry the host
  // called (-1: none): whose script asks, when a function of another page runs.
  const worldPages = shared.pages || (shared.pages = { __proto__: null, all: { __proto__: null }, byDocument: { __proto__: null }, count: 0, entered: -1 });
  // This page's number; -1 for an iframe's window a page's script made, which no host page shows (086-frames.js's
  // realizeFrame), until the host does (`__lily_attach`).
  let pageNumber = realmParent ? -1 : realmPage;
  const unshown = () => pageNumber < 0;
  // Whether the host has its iframes' pages of its origin live here, and the numbers of the pages around it, the nearest
  // first (-1: in another world).
  let sharesWorld = false, pagesAround = [];
  // When this page last told the host it is due (a pump's answer), for what another page's script leaves it to do.
  let toldDue = '';
  const ownPage = {
    __proto__: null,
    window: G,
    document: 0,
    number: pageNumber,
    // What a node of this page's document has of the host's layout, for a script of another page that holds the node.
    layoutOf: (id) => layoutOf(id), boxOf: (id) => boxOf(id), rectsOf: (id) => rectsOf(id), textRects: (id, a, b) => textRects(id, a, b),
    resolvedStyle: (id, pseudo) => resolvedStyle(id, pseudo),
    scrollTo: (id, left, top) => scrollTo(id, left, top),
    layoutMoved: () => { if (observesAway && !ownHooks.dead) queueRenderingStep(); },
    hostProperty: (id, name, value) => hostProperty(id, name, value),
    prototypeOf: (id) => prototypeOf(id),
    origin: () => ownOrigin(),
    realmOrigin: () => realmOriginOf(mainDocument),
    frameBase: () => frameBase(mainDocument),
    postTarget: (targetOrigin, transfer) => postTarget(targetOrigin, transfer),
    frameMessage: (message, transfer) => frameMessage(message, transfer),
    subtree: (id) => [...inclusiveDescendantsShadowIncluding(id)],
    takeState: (id) => takeState(id),
    giveState: (id, state) => giveState(id, state),
    // The iframe of this page that shows `page`: its element, its window as this page has it, itself come in it.
    elementOf: (page) => wrap(frameOf(page)),
    windowFor: (page) => { const iframe = frameOf(page); return iframe ? windowOf(iframe) : page.window; },
    siblingAt: (index) => siblingFrame(String(index)),
    frameCame: (element, page) => { const iframe = N.byHostId(element); if (iframe) frameCame(iframe, page); },
    // The iframe whose first, empty page the host shows now that something is in it (08695-written.js); one written anew.
    frameAttached: (element, page) => {
      const f = frames.get(N.byHostId(element));
      if (f === undefined) return;
      childRealms.delete(f.realm);
      f.page = page;
    },
    showFrame(doc) {
      const iframe = frameOfDocument(doc), f = frames.get(iframe);
      if (!sharesWorld || f === undefined || f.page || f.unopened || framesAwaited.has(iframe) || f.askedAt === N.version()) return false;
      f.askedAt = N.version();
      forceLayout();
      if (tellBlankFrame(iframe, f)) hostCall('frame.show', '' + N.hostId(iframe));
      return true;
    },
    frameWritten: (doc) => { const iframe = frameOfDocument(doc); if (iframe) fireLoadOrError(iframe, 'load'); },
    sendDocument: (doc, url, how) => sendOwnFrame(doc, url, how),
    // Whether another page's script left it something to do or to show, which its host does not know; its host told so.
    waiting() {
      if (ownHooks.dead) return false;
      if (hostRecords.length || N.waiting()) return true;
      const due = nextDue();
      return due !== '' && (toldDue === '' || +due < +toldDue);
    },
    wake() { toldDue = '0'; hostCall('page.wake', ''); },
    die: () => pageDies(),
    dead: () => ownHooks.dead === true,
  };
  function frameOf(page) {
    for (const [iframe, f] of frames) if (f.page === page) return iframe;
    return 0;
  }
  // This page is one a host shows, from now on.
  function pageShown() {
    if (pageNumber < 0) return;
    ownPage.document = N.main();
    ownPage.number = pageNumber;
    worldPages.all[pageNumber] = ownPage;
    worldPages.byDocument[ownPage.document] = ownPage;
    worldPages.count++;
  }
  // It is gone: its iframe shows another, or was taken out. Its timers and listeners run no more (`ownHooks.dead`), nor do
  // those of the pages in it; what another page still holds of it stays as it is.
  function pageDies() {
    if (ownHooks.dead) return;
    ownHooks.dead = true;
    netCloseRealm();
    ownHooks.retireFrames();
    if (worldPages.all[pageNumber] === ownPage) {
      delete worldPages.all[pageNumber];
      delete worldPages.byDocument[ownPage.document];
      worldPages.count--;
    }
  }
  // The page that shows a node, when it is another than this one: what the host knows of the node is that page's to ask.
  function awayPage(id) {
    if (worldPages.count < 2) return null;
    const page = worldPages.byDocument[N.kind(id) === 9 ? id : N.owner(id)];
    return page === undefined || page === ownPage ? null : page;
  }
  // The same, for a question about a node's layout: an iframe's empty page that a script wrote in, which its host does not show
  // yet, is shown first, as a browser lays it out then and there.
  function layoutPage(id) {
    if (worldPages.count < 2 && frames.size === 0 && pageNumber >= 0) return null;
    const doc = N.kind(id) === 9 ? id : N.owner(id);
    if (worldPages.byDocument[doc] === undefined && !ownHooks.dead)
      for (const n of Object.keys(worldPages.all)) if (worldPages.all[n].showFrame(doc)) break;
    return awayPage(id);
  }
  // The page whose script runs a function of this one, when it is another (its `parent.postMessage`, its `parent.f()`).
  function callerPage() {
    if (worldPages.count < 2 || worldPages.entered === pageNumber) return null;
    return worldPages.all[worldPages.entered] ?? null;
  }
  // What another page of this world posts to this one (`parent.postMessage`, `contentWindow.postMessage`): written by its
  // realm and read by this one, its ports with it, as from a page of another world (frameMessage); from its window, as this
  // page has it.
  function postedByPage(from, message, targetOrigin, transfer) {
    const target = from.postTarget(targetOrigin, transfer), origin = from.origin();
    if (target.origin !== '*' && target.origin !== (target.origin === '/' ? '/' : ownOrigin())) return;
    const m = from.frameMessage(message, target.transfer);
    m.carried('1');
    const task = () => fireFrameMessage(origin, m.text, ownPage.windowFor(from));
    task.lilyMessage = true;
    queueTask(task);
  }
  // This page's window as that caller has it: its iframe's `contentWindow` for the page around, else the window itself.
  const ownWindowForCaller = () => { const page = callerPage(); return page ? page.windowFor(ownPage) : G; };
  // The page `up` pages out, when it is in this world.
  function pageOut(up) {
    const number = pagesAround[up - 1];
    return number >= 0 ? worldPages.all[number] ?? null : null;
  }
  // Its window, as the page whose script runs has it.
  function windowOfPage(page) {
    const asker = worldPages.all[worldPages.entered];
    return asker === undefined || asker === page ? page.window : asker.windowFor(page);
  }
  const windowAround = (up) => { const page = pageOut(up); return page === null ? undefined : windowOfPage(page); };
  // The window a host names by its page's number (a window of another origin's page has none).
  const windowNumbered = (number) => (number === '' || number === undefined ? undefined : worldPages.all[+number]?.window);

  // A host entry of this page: its scripts run in it, and what they left the world's other pages to do is told to those
  // pages' hosts once it ends.
  const pageEntry = (f) => (text) => {
    if (pageNumber < 0) return f(text);
    const before = worldPages.entered;
    worldPages.entered = pageNumber;
    try { return f(text); } finally {
      worldPages.entered = before;
      if (before === -1 && worldPages.count > 1) wakeOthers();
    }
  };
  function wakeOthers() {
    for (const n of Object.keys(worldPages.all)) {
      const page = worldPages.all[n];
      if (page !== undefined && page !== ownPage && page.waiting()) page.wake();
    }
  }

  // ---- A node that goes from one page's document to another's. ----

  // It keeps its wrapper, whose methods are from now on those of the page it is in: they ask that page's host about it, and
  // run what it brings there. (Blink keeps the first page's prototypes, whose methods are native and know no page.) What
  // script did not reach has no wrapper yet; a custom element keeps its class.
  function pageCrossed(id, from, to) {
    const old = worldPages.byDocument[from], now = worldPages.byDocument[to];
    if (old === undefined || now === undefined || old === now) return;
    for (const d of old.subtree(id)) {
      const state = old.takeState(d);
      if (state) now.giveState(d, state);
      const w = liveWrapper(d);
      if (w && Object.getPrototypeOf(w) === old.prototypeOf(d)) Object.setPrototypeOf(w, now.prototypeOf(d));
    }
  }
  // The nodes of an iframe's empty page, reached by the page that made it before it had a realm of its own, are this one's.
  function comeHome() {
    for (const stack = [N.main()]; stack.length;) {
      const id = stack.pop(), state = madeBy.take?.(id), w = liveWrapper(id);
      if (state) giveState(id, state);
      if (w) Object.setPrototypeOf(w, prototypeOf(id));
      for (let c = N.first(id); c; c = N.next(c)) stack.push(c);
    }
  }
  // What this realm keeps of a node by its number: its control's value and checkedness, its shadow root.
  function takeState(id) {
    const control = controls.get(id), root = shadowOf.get(id), tree = root ? shadowRoots.get(root) : undefined;
    if (!control && !tree) return null;
    controls.delete(id);
    if (tree) { shadowOf.delete(id); shadowRoots.delete(root); }
    return { __proto__: null, control, root, tree };
  }
  function giveState(id, { control, root, tree }) {
    if (control) controls.set(id, control);
    if (tree) { shadowOf.set(id, root); shadowRoots.set(root, tree); }
  }

  // ---- The page's iframes whose pages live here. ----

  // `page` is what `iframe` shows from now on, before its first script runs. What this page put on the window of the
  // iframe's first, empty page, and the listeners it gave it, are the new one's: HTML has the initial about:blank's Window
  // stay for a page of its origin.
  function frameCame(iframe, page) {
    let entry = frames.get(iframe);
    if (!entry) { holdNode(iframe); entry = { doc: 0 }; frames.set(iframe, entry); }
    const old = { ...entry };
    if (old.realm && old.had) carryOver(old.realm, old.had, page.window);
    entry.page = page;
    entry.doc = page.document;
    entry.window = entry.realm = page.window;
    entry.proxy = undefined;
    entry.crossOrigin = entry.unopened = false;
    entry.had = undefined;
    if (old.doc && old.doc !== page.document) retire(old);
    syncFrameIndices();
  }
  function carryOver(from, had, to) {
    for (const k of Reflect.ownKeys(from)) {
      if (had.has(k)) continue;
      const d = Reflect.getOwnPropertyDescriptor(from, k);
      if (d) Reflect.defineProperty(to, k, { ...d, configurable: true });
    }
    const heard = listeners.get(from);
    if (heard) listeners.set(to, heard);
  }
  // An iframe on its way to a page of this origin: it shows what it did until that page comes (its first, empty one to begin
  // with), and its `load` waits for the page to have loaded.
  function awaitPage(iframe) {
    let entry = frames.get(iframe);
    if (!entry) {
      const doc = blankDocument('about:blank'), scriptsAllowed = mayRunIn(iframe);
      if (!scriptsAllowed) scriptlessDocuments.add(doc);
      entry = { doc, window: null, proxy: null };
      holdNode(iframe);
      frames.set(iframe, entry);
      entry.window = entry.proxy = frameWindow(iframe, doc, scriptsAllowed ? 'about:blank' : null);
      documents.get(doc).readyState = 'complete';
    }
    if (holdsLoad) { whenFrameLoads(iframe, entry, true, () => pageLoaded(iframe)); return; }
    // (On a capture's clock, where a page's `load` waits for nothing: this iframe's own comes with its page all the same.)
    const awaited = entry.awaited = {}, since = liveNow();
    const look = () => {
      if (frames.get(iframe) !== entry || entry.awaited !== awaited) return;
      const state = hostJson('frame.loads', [[N.hostId(iframe), N.getAttr(iframe, 'src') ?? '', N.getAttr(iframe, 'srcdoc') !== null]])?.[0] ?? 2;
      if (state === 3) return;
      if (state === 1 || (state === 2 && liveNow() - since > FRAME_UNKNOWN)) pageLoaded(iframe);
      else addInternalTimer(look, 8);
    };
    addInternalTimer(look, 1);
  }
  // What it shows has loaded: a page of this world, which came in it; one of this origin without a script, which gets its
  // window here once this page reaches for it (`openFrame`); or a page of another origin (its address sent on there, or the
  // browser's own page of what failed).
  function pageLoaded(iframe) {
    const entry = frames.get(iframe);
    if (!entry) return;
    if (!entry.page || entry.page.dead()) {
      const here = hostCall('frame.here', '' + N.hostId(iframe));
      if (typeof here !== 'string' || here === '') { loadCrossOrigin(iframe, true); return; }
      const doc = blankDocument(here);
      retire({ ...entry });
      Object.assign(entry, { doc, page: undefined, realm: undefined, crossOrigin: false, unopened: true });
      entry.window = entry.proxy = frameWindow(iframe, doc, null);
      documents.get(doc).readyState = 'complete';
    }
    fireLoadOrError(iframe, 'load');
  }
  // The window of a page without scripts made, as this page reaches for it or its document: the host starts it (`frameCame`
  // is called within).
  function openFrame(iframe) {
    const entry = frames.get(iframe);
    if (!entry || !entry.unopened) return;
    entry.unopened = false;
    hostCall('frame.open', '' + N.hostId(iframe));
  }
  // (What is read of such a window without opening it.)
  const readUnopened = new Set(['location', 'postMessage', 'parent', 'top', 'closed', 'length', 'frames', 'self', 'window', 'globalThis', 'frameElement', 'name']);
