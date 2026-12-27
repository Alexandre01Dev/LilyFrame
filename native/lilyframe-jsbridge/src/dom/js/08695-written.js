  // ---- A document written by script: document.open, write and close, in an iframe's page. ----
  //
  // An editor, an advertisement, a printed page puts an empty iframe in its page and writes its document. The document's own
  // realm reads what is written, so that its scripts are its own; its host shows it once there is something in it
  // (`tellBlankFrames`). As Edge 159 does it: open() empties the document, forgets its listeners and keeps its window; what is
  // written is there at once, its scripts run as they are reached; close() ends it: DOMContentLoaded within, `load` after.
  // (Not a window's own page once it is read: its host has it from its file.)
  // Declared by a later file of this one scope (09-host.js), assigned here:
  /* global parsing:writable, treeRead:writable, readyState:writable */

  const writers = shared.writers || (shared.writers = { __proto__: null }); // a document -> how its realm is written
  // What is written since open(): the text, what of it is read, the document as that left it, its scripts for the end.
  let written = null;
  // The parser's elements told to the host one by one (a written document's), not only once all are in (a page's, which the
  // host has read itself).
  let movesRecorded = false;
  // Its last script, whose end is not written yet: it waits.
  let scriptOpen = 0;
  // The iframe of this page whose document `doc` is.
  function frameOfDocument(doc) {
    for (const [iframe, f] of frames) if (f.doc === doc && !f.crossOrigin) return iframe;
    return 0;
  }
  // How `doc` is written: by its own realm, made now for an iframe's first, empty page. null for a document of no window, and
  // for a window's own page.
  function writerOf(doc) {
    if (writers[doc] === undefined) {
      const iframe = frameOfDocument(doc), f = frames.get(iframe);
      if (f === undefined || f.unopened) return null;
      void f.window.Array;
    }
    return writers[doc] ?? null;
  }
  // (Its state is one with the page's that made it, which reads it too: `madeBy`.)
  const setReady = (state) => { readyState = mainState().readyState = state; };
  const canWriteOwn = () => (frameWorld || realmParent) && !ownHooks.dead;
  const ownWriter = {
    __proto__: null,
    open: () => { if (canWriteOwn()) openWritten(); },
    write: (text) => { if (canWriteOwn()) writeWritten(text); },
    close: () => { if (written !== null) closeWritten(); },
    script: (address) => { if (canWriteOwn()) runScriptAddress(address); },
  };
  // Whether its document is still read by the parser that made it: open() and close() do nothing then.
  const stillRead = () => parsing || (pageRead !== null && !readStopped);
  function openWritten() {
    if (stillRead()) return;
    // (Its listeners and its window's go, with what is in it: HTML's document open steps.)
    for (const t of [G, documentObject]) if (listeners.has(t)) listeners.delete(t);
    written = { __proto__: null, text: '', read: '', shot: '', later: [], ran: false };
    for (const c of childIds(mainDocument)) removeNode(c, false);
    N.setQuirks(mainDocument, 0);
    // (Of the address of the page that writes it.)
    const around = realmParent ?? pageOut(1)?.window;
    if (around && isAbout(mainState().url)) setURL(around.location.href);
    setReady('loading');
  }
  function writeWritten(text) {
    if (stillRead()) return;
    if (written === null) openWritten();
    if (written === null) return;
    written.text += text;
    // (A long document written in many pieces is read as it grows, not at each piece.)
    if (written.text.length < 262144 || written.text.length > written.read.length * 1.5) readWritten();
  }
  const documentShot = () => childIds(mainDocument).map((c) => N.string(c, 6) ?? '').join('');
  // The text read so far taken in. Read again from its start while neither its scripts nor another's changed what the last
  // piece left (an element open at its end goes on in the next); what comes after a script goes at the end of the body.
  function readWritten() {
    const w = written;
    if (w.text === w.read) return;
    const whole = w.read === '' || (!w.ran && documentShot() === w.shot);
    const scratch = N.createDocument();
    N.setHtmlDocument(scratch, true);
    const quirks = N.parseDocument(scratch, whole ? w.text : S.apply(S.slice, w.text, [w.read.length]));
    let nodes, parent = mainDocument;
    if (whole) {
      for (const c of childIds(mainDocument)) removeNode(c, false);
      N.setQuirks(mainDocument, quirks);
      nodes = childIds(scratch);
    } else {
      parent = bodyOf(mainDocument) || documentElementOf(mainDocument) || mainDocument;
      nodes = [...childIds(headOf(scratch)), ...childIds(bodyOf(scratch))];
    }
    for (const n of nodes) { N.remove(n); N.adopt(n, mainDocument); }
    const scripts = nodes.flatMap((n) => (N.kind(n) !== 1 ? [] : isHtml(n, 'script') ? [n] : N.elements(n, 1, 'script')));
    const open = scripts.length && w.text.lastIndexOf('</script') < w.text.lastIndexOf('<script') ? scripts[scripts.length - 1] : 0;
    w.ran ||= scripts.length > (open ? 1 : 0);
    w.read = w.text;
    parsing = treeRead = movesRecorded = true;
    scriptOpen = open;
    try { moveChildren(nodes, parent, w.later); } finally {
      parsing = treeRead = movesRecorded = false;
      currentScript = null;
    }
    w.shot = documentShot();
  }
  function closeWritten() {
    if (stillRead()) return;
    const w = written;
    readWritten();
    written = null;
    setReady('interactive');
    fireEvent(documentObject, new Event('readystatechange'));
    for (const [id, module] of w.later) { if (runScriptElement(id, module)) fireLoadOrError(id, 'load'); checkpoint(); }
    currentScript = null;
    fireEvent(documentObject, new Event('DOMContentLoaded', { bubbles: true }));
    setReady('complete');
    fireEvent(documentObject, new Event('readystatechange'));
    queueTask(() => {
      fireEvent(G, new Event('load'), true);
      for (const n of Object.keys(worldPages.all)) worldPages.all[n].frameWritten(mainDocument);
    });
  }

  // ---- The empty iframes this page, or their own scripts, put something in. ----

  // Their documents have no host page yet: the host makes one for each that has something to show (or to type in), in the
  // realm it has already (`__lily_attach`). One that stays empty costs nothing: a page takes its `contentWindow.Array`, and
  // takes it out.
  const showsSomething = (doc) => {
    const body = bodyOf(doc);
    return body !== 0 && (N.first(body) !== 0 || N.getAttr(body, 'contenteditable') !== null || documents.get(doc)?.designMode === true);
  };
  function tellBlankFrames() {
    if (!sharesWorld || frames.size === 0) return;
    for (const [iframe, f] of frames)
      if (!f.page && !f.crossOrigin && !f.unopened && !f.told && !framesAwaited.has(iframe) && showsSomething(f.doc)) tellBlankFrame(iframe, f);
  }
  // Whether the host knows of it.
  function tellBlankFrame(iframe, f) {
    if (f.told) return true;
    const h = N.hostId(iframe);
    if (numberIsNaN(h)) return false;
    if (!f.realm) void f.window.Array;
    if (!f.realm || !(f.number > 0)) return false;
    f.told = true;
    hostCall('frame.blank', h + ' ' + f.number + ' ' + N.quirks(f.doc));
    return true;
  }
  // The host shows this realm's document from now on, `m` as `__lily_load`'s: an empty page of its own, whose html, head and
  // body are these; what is in them is told as changes. Its clock, which the host's goes on from.
  function attachPage(m) {
    const url = currentURL();
    pageNumber = m.number;
    if (m.viewport) viewport = m.viewport;
    if (m.colorScheme) colorScheme = m.colorScheme;
    holdsLoad = !!m.liveClock;
    hostGoes = m.goes === true;
    frameWorld = true;
    pageFocus = false;
    sharesWorld = m.family === true;
    pagesAround = Array.isArray(m.pages) ? m.pages : [];
    if (Array.isArray(m.ancestors)) pageAncestors = m.ancestors;
    reflows = layoutCacheOn = canvasesShown = true;
    autofocused = new Set();
    invalidateLayoutCache();
    sessionHistory[0].url = url;
    pageShown();
    if (m.liveClock) runClock();
    const around = pageOut(1);
    if (around !== null) around.frameAttached(+m.element, ownPage);
    N.takeRecords();
    lastFlushedDomVersion = -1;
    hostRecords.length = 0;
    const model = m.document ?? { i: 0, c: [] };
    N.setHostId(mainDocument, model.i ?? 0);
    const root = model.t === 'html' ? model : (model.c || []).find((n) => n.t === 'html'), html = documentElementOf(mainDocument);
    const told = (o) => { hostRecords.push(JSON.stringify(o)); };
    const attributes = (id, h) => { for (let i = 0; i < N.attrCount(id); i++) told({ o: 'attr', i: h, n: N.attrAt(id, i, 4), v: N.attrAt(id, i, 3) }); };
    if (root) {
      if (html && isHtml(html, 'html')) {
        N.setHostId(html, root.i);
        attributes(html, root.i);
        const theirs = new Map((root.c || []).filter((n) => n.t).map((n) => [n.t, n]));
        for (const c of childElementIds(html)) {
          const same = N.ns(c) === 1 ? theirs.get(localNameOf(c)) : undefined;
          if (same === undefined) { N.resend(c); continue; }
          theirs.delete(localNameOf(c));
          N.setHostId(c, same.i);
          attributes(c, same.i);
          for (const k of childIds(c)) N.resend(k);
        }
        for (const n of theirs.values()) told({ o: 'remove', p: root.i, i: n.i });
      } else {
        told({ o: 'remove', p: model.i ?? 0, i: root.i });
        if (html) N.resend(html);
      }
    }
    // (Its own iframes, whose pages live in this world from now on too.)
    for (const e of N.elements(mainDocument, 1, 'iframe')) if (N.getAttr(e, 'src') !== null || N.getAttr(e, 'srcdoc') !== null) { retire(frames.get(e)); frames.delete(e); loadFrame(e, true); }
    return String(liveNow());
  }
