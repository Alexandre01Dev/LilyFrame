  // ---- Element: names, attributes (the DOM Standard's change, append, remove and replace), queries, HTML. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global assignedSlotOf:writable */

  const asciiLower = (s) => (/[A-Z]/.test(s) ? s.replace(/[A-Z]+/g, (m) => m.toLowerCase()) : s);
  const isHtmlDocument = (doc) => (documents.get(doc)?.kind ?? 'html') !== 'xml';
  const htmlInHtml = (id) => N.ns(id) === 1 && isHtmlDocument(N.owner(id));
  // The names of the elements, by the number the document gives each (N.nameKey: 0 no element, 1 one with a prefix, else
  // its local name's own number * 4, + 2 where its tagName is in capitals, + 1 for an HTML element): each made once.
  const localNames = [];
  const capitalNames = [];
  function nameKept(names, at, id, which) {
    while (names.length <= at) names.push(undefined);
    return names[at] = N.string(id, which);
  }
  const localNameOf = (id) => {
    const key = N.nameKey(id);
    return key > 1 ? localNames[key >> 2] ?? nameKept(localNames, key >> 2, id, 0) : N.string(id, 0);
  };
  const qualifiedTagName = (id) => {
    const key = N.nameKey(id);
    if (key <= 1) return N.string(id, 9);
    return key & 2 ? capitalNames[key >> 2] ?? nameKept(capitalNames, key >> 2, id, 9) : localNames[key >> 2] ?? nameKept(localNames, key >> 2, id, 0);
  };
  const isHtml = (id, local) => {
    const key = N.nameKey(id);
    if (key <= 1) return key === 1 && N.ns(id) === 1 && N.string(id, 0) === local;
    return (key & 1) === 1 && (localNames[key >> 2] ?? nameKept(localNames, key >> 2, id, 0)) === local;
  };
  // A script: HTML's, or an svg's. (Asked of each node put in: for one that is none, one question to the native side.)
  const isScriptElement = (id) => {
    const key = N.nameKey(id);
    if (key <= 1) return key === 1 && (N.ns(id) === 1 || N.ns(id) === 2) && N.string(id, 0) === 'script';
    return (localNames[key >> 2] ?? nameKept(localNames, key >> 2, id, 0)) === 'script' && ((key & 1) === 1 || N.ns(id) === 2);
  };

  // The attribute of this qualified name: its index, or -1.
  function findQualified(e, qn) {
    const count = N.attrCount(e);
    for (let i = 0; i < count; i++) if (N.attrAt(e, i, 4) === qn) return i;
    return -1;
  }
  // The element the mouse's pointer is captured by (setPointerCapture), 0 for none; whether that changed since the host's
  // input last looked (gotpointercapture, lostpointercapture).
  let pointerCapture = 0;
  let pointerCaptureChanged = false;
  // document.execCommand's clipboard commands (09-host.js).
  let execClipboard = () => false;
  // What follows a change to an attribute: observers' records, the element's own steps, custom elements' callback.
  let attributeSteps = () => {};
  // A style a script wrote is in the page as it wrote it, and says itself anew only once its attribute is read: before that,
  // of one element, or of all of them (03-html.js).
  let settleStyle = () => {}, settleStyles = () => {};
  const settleFor = (selectors) => { if (typeof selectors !== 'string' || selectors.includes('style')) settleStyles(); };
  function changedAttribute(e, local, ns, old, value) {
    queueAttribute(e, local, ns, old);
    attributeSteps(e, local, ns, old, value);
    attributeChangedReaction(e, local, ns, old, value);
  }
  let attributeChangedReaction = () => {};
  // setAttribute's core, by qualified name (lower-cased first for an HTML element in an HTML document).
  function setAttributeValue(e, qn, value, prefix, ns) {
    value = String(value);
    if (ns !== undefined && ns !== null) {
      const local = qn;
      const old = N.getAttrNS(e, ns, local);
      N.setAttrNS(e, ns, prefix ? prefix + ':' + local : local, value);
      changedAttribute(e, local, ns === '' ? null : ns, old, value);
      return;
    }
    if (htmlInHtml(e)) qn = asciiLower(qn);
    const old = N.getAttr(e, qn);
    let local = qn, namespace = null;
    if (old !== null && (qn.includes(':') || observing())) {
      const i = findQualified(e, qn);
      local = N.attrAt(e, i, 2);
      namespace = N.attrAt(e, i, 0) || null;
      if (namespace !== null) {
        N.setAttrNS(e, namespace, qn, value);
        changedAttribute(e, local, namespace, old, value);
        return;
      }
    }
    N.setAttr(e, qn, value);
    changedAttribute(e, local, namespace, old, value);
  }
  function removeAttributeByName(e, qn) {
    if (htmlInHtml(e)) qn = asciiLower(qn);
    const i = findQualified(e, qn);
    if (i < 0) return null;
    const ns = N.attrAt(e, i, 0) || null;
    const local = N.attrAt(e, i, 2);
    const old = N.attrAt(e, i, 3);
    const attr = attrsOf(e)?.get(attrKey(ns, local));
    detachAttr(e, ns, local);
    if (ns === null) N.removeAttr(e, qn);
    else N.removeAttrNS(e, ns, local);
    changedAttribute(e, local, ns, old, null);
    return attr || null;
  }
  function removeAttributeNS(e, ns, local) {
    const old = N.getAttrNS(e, ns || '', local);
    if (old === null) return null;
    const attr = attrsOf(e)?.get(attrKey(ns, local));
    detachAttr(e, ns, local);
    N.removeAttrNS(e, ns || '', local);
    changedAttribute(e, local, ns, old, null);
    return attr || null;
  }
  let observing = () => false, observesOldValues = () => false;

  // Converting nodes and strings into a node (ParentNode and ChildNode methods).
  function convertNodes(nodes, doc) {
    const ids = nodes.map((n) => (idOf(n) !== undefined ? idOf(n) : N.createText(doc, 3, String(n))));
    if (ids.length === 1) return ids[0];
    const fragment = N.createFragment(doc);
    for (const id of ids) leaveFirst(id);
    for (const id of ids) insertNode(id, fragment, 0, false);
    return fragment;
  }
  const docOf = (id) => (N.kind(id) === 9 ? id : N.owner(id));

  class ParentNodeMixin {
    get children() { return childrenOf(this[ID]); }
    get firstElementChild() { let c = N.first(this[ID]); while (c && N.kind(c) !== 1) c = N.next(c); return wrap(c); }
    get lastElementChild() { let c = N.last(this[ID]); while (c && N.kind(c) !== 1) c = N.prev(c); return wrap(c); }
    get childElementCount() { let n = 0; for (let c = N.first(this[ID]); c; c = N.next(c)) if (N.kind(c) === 1) n++; return n; }
    prepend(...nodes) { const id = this[ID]; preInsert(convertNodes(nodes, docOf(id)), id, N.first(id)); }
    append(...nodes) { const id = this[ID]; preInsert(convertNodes(nodes, docOf(id)), id, 0); }
    replaceChildren(...nodes) {
      const id = this[ID];
      const node = convertNodes(nodes, docOf(id));
      if (N.kind(id) === 9) ensureDocumentReplacement(node);
      else ensurePreInsertionValidity(node, id, 0);
      replaceAll(node, id);
    }
    moveBefore(node, child) {
      if (arguments.length < 2) throw new TypeError("Failed to execute 'moveBefore': 2 arguments required.");
      requireNode(node, 'moveBefore');
      if (child !== null) requireNode(child, 'moveBefore');
      moveBeforeIds(this[ID], idOf(node), child === null ? 0 : idOf(child));
    }
    querySelector(selectors) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'querySelector': 1 argument required, but only 0 present.");
      settleFor(selectors);
      const r = N.query(this[ID], tellFields(this[ID], String(selectors)), false);
      if (r === null) throw fail('SyntaxError', `'${selectors}' is not a valid selector.`);
      return wrap(r[0] || 0);
    }
    querySelectorAll(selectors) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'querySelectorAll': 1 argument required, but only 0 present.");
      settleFor(selectors);
      const r = N.query(this[ID], tellFields(this[ID], String(selectors)), true);
      if (r === null) throw fail('SyntaxError', `'${selectors}' is not a valid selector.`);
      return staticList(r);
    }
    getElementsByTagName(qualifiedName) { return elementsByTagName(this[ID], String(qualifiedName)); }
    getElementsByTagNameNS(namespace, localName) { return elementsByTagNameNS(this[ID], namespace, String(localName)); }
    getElementsByClassName(classNames) { return elementsByClassName(this[ID], String(classNames)); }
  }
  // What a document may be given in place of all its children.
  function ensureDocumentReplacement(node) {
    const k = N.kind(node);
    if (k !== 11 && k !== 10 && k !== 1 && k !== 7 && k !== 8) throw fail('HierarchyRequestError', 'This node type cannot be a child of a document.');
    if (k !== 11) return;
    const kids = childIds(node);
    if (kids.some((c) => N.kind(c) === 3 || N.kind(c) === 4)) throw fail('HierarchyRequestError', 'A document cannot have text children.');
    if (kids.filter((c) => N.kind(c) === 1).length > 1) throw fail('HierarchyRequestError', 'A document can have only one element child.');
    const doctypes = kids.filter((c) => N.kind(c) === 10);
    if (doctypes.length > 1) throw fail('HierarchyRequestError', 'A document can have only one doctype.');
    const element = kids.findIndex((c) => N.kind(c) === 1);
    if (doctypes.length && element >= 0 && kids.indexOf(doctypes[0]) > element) throw fail('HierarchyRequestError', 'The doctype must come before the element.');
  }
  // A node's live collections, by what they hold (each holds the node's wrapper: `pins`).
  const collections = new WeakMap(); // wrapper -> Map(key -> collection)
  function cachedCollection(root, key, make) {
    const w = wrap(root);
    let m = collections.get(w);
    if (!m) collections.set(w, (m = new Map()));
    let c = m.get(key);
    if (!c) {
      m.set(key, (c = make()));
      pins.set(c, w);
    }
    return c;
  }
  function elementsByTagName(root, qn) {
    return cachedCollection(root, '\u0001' + qn, () =>
      liveList(HTMLCollection.prototype, () => (qn === '*' ? N.elements(root, 0, '') : N.elements(root, 1, qn)), elementsMoved));
  }
  function elementsByTagNameNS(root, ns, local) {
    ns = ns === '' || ns === null || ns === undefined ? null : String(ns);
    return cachedCollection(root, '\u0002' + ns + '\u0002' + local, () =>
      liveList(HTMLCollection.prototype, () => N.elements(root, 0, '').filter((e) =>
        (ns === '*' || (N.string(e, 2) || null) === ns) && (local === '*' || N.string(e, 0) === local)), elementsMoved));
  }
  function elementsByClassName(root, names) {
    return cachedCollection(root, '\u0003' + names, () => liveList(HTMLCollection.prototype, () => {
      const classes = names.split(/[\t\n\f\r ]+/).filter(Boolean);
      if (!classes.length) return [];
      const quirks = N.quirks(docOf(root)) === 1;
      if (!quirks) return N.elements(root, 2, classes.join(' '));
      const want = classes.map(asciiLower);
      return N.elements(root, 0, '').filter((e) => {
        const have = (N.getAttr(e, 'class') || '').split(/[\t\n\f\r ]+/).map(asciiLower);
        return want.every((c) => have.includes(c));
      });
    }));
  }

  class ChildNodeMixin {
    before(...nodes) {
      const id = this[ID];
      const parent = N.parent(id);
      if (!parent) return;
      let viable = N.prev(id);
      const set = new Set(nodes.map((n) => idOf(n)).filter((x) => x !== undefined));
      while (viable && set.has(viable)) viable = N.prev(viable);
      const node = convertNodes(nodes, docOf(id));
      preInsert(node, parent, viable ? N.next(viable) : N.first(parent));
    }
    after(...nodes) {
      const id = this[ID];
      const parent = N.parent(id);
      if (!parent) return;
      let viable = N.next(id);
      const set = new Set(nodes.map((n) => idOf(n)).filter((x) => x !== undefined));
      while (viable && set.has(viable)) viable = N.next(viable);
      preInsert(convertNodes(nodes, docOf(id)), parent, viable);
    }
    replaceWith(...nodes) {
      const id = this[ID];
      const parent = N.parent(id);
      if (!parent) return;
      let viable = N.next(id);
      const set = new Set(nodes.map((n) => idOf(n)).filter((x) => x !== undefined));
      while (viable && set.has(viable)) viable = N.next(viable);
      const node = convertNodes(nodes, docOf(id));
      if (N.parent(id) === parent) replaceChildId(id, node, parent);
      else preInsert(node, parent, viable);
    }
    remove() {
      if (!N.parent(this[ID])) return;
      leaveFirst(this[ID]);
      removeNode(this[ID]);
    }
  }
  class NonDocumentTypeChildNodeMixin {
    get previousElementSibling() { let c = N.prev(this[ID]); while (c && N.kind(c) !== 1) c = N.prev(c); return wrap(c); }
    get nextElementSibling() { let c = N.next(this[ID]); while (c && N.kind(c) !== 1) c = N.next(c); return wrap(c); }
  }
  function mixin(target, ...sources) {
    for (const source of sources)
      for (const key of Reflect.ownKeys(source.prototype)) {
        if (key === 'constructor') continue;
        Object.defineProperty(target.prototype, key, Object.getOwnPropertyDescriptor(source.prototype, key));
      }
  }

  // ---- Element. ----

  // (What a member uses of another is asked by the node's id: a form's fields may hide its members, `this.scrollLeft` one of
  // that name.)
  function setInnerHTML(id, html) {
    replaceAll(parseHtmlFragment(id, html === null ? '' : String(html)), N.templateContent(id) || id);
  }
  function scrolledTop(id) {
    if (scrollsViewport(id)) return windowScroll.y;
    const s = scrollState.get(id);
    if (s) return s.top;
    const l = layoutOf(id);
    return l ? l.scrollY : 0;
  }
  function scrolledLeft(id) {
    if (scrollsViewport(id)) return windowScroll.x;
    const s = scrollState.get(id);
    if (s) return s.left;
    const l = layoutOf(id);
    return l ? l.scrollX : 0;
  }
  function clientSize(id, height) {
    const w = windowSize(id, height);
    if (w !== undefined) return w;
    const l = layoutOf(id), size = height ? 'height' : 'width';
    return Math.round(l ? (height ? l.clientHeight : l.clientWidth) : boxOf(id)[size]);
  }
  class Element extends Node {
    get namespaceURI() { return N.string(this[ID], 2) || null; }
    get prefix() { return N.string(this[ID], 1) || null; }
    get localName() { return localNameOf(this[ID]); }
    get tagName() { return qualifiedTagName(this[ID]); }
    get id() { return N.getAttr(this[ID], 'id') ?? ''; }
    set id(v) { setAttributeValue(this[ID], 'id', v); }
    get className() { return N.getAttr(this[ID], 'class') ?? ''; }
    set className(v) { setAttributeValue(this[ID], 'class', v); }
    get classList() { return tokenListOf(this[ID], 'class'); }
    set classList(v) { tokenListOf(this[ID], 'class').value = v; }
    get slot() { return N.getAttr(this[ID], 'slot') ?? ''; }
    set slot(v) { setAttributeValue(this[ID], 'slot', v); }
    hasAttributes() { return N.attrCount(this[ID]) > 0; }
    get attributes() { settleStyle(this[ID]); return namedMapOf(this[ID]); }
    getAttributeNames() {
      const e = this[ID];
      const out = [];
      for (let i = 0, n = N.attrCount(e); i < n; i++) out.push(N.attrAt(e, i, 4));
      return out;
    }
    getAttribute(qualifiedName) {
      qualifiedName = String(qualifiedName);
      if (qualifiedName.length === 5) settleStyle(this[ID]);
      return N.getAttr(this[ID], qualifiedName);
    }
    getAttributeNS(namespace, localName) { settleStyle(this[ID]); return N.getAttrNS(this[ID], namespace || '', String(localName)); }
    setAttribute(qualifiedName, value) {
      qualifiedName = String(qualifiedName);
      if (!validAttributeName(qualifiedName)) throw fail('InvalidCharacterError', `'${qualifiedName}' is not a valid attribute name.`);
      setAttributeValue(this[ID], qualifiedName, value);
    }
    setAttributeNS(namespace, qualifiedName, value) {
      const { namespace: ns, prefix, local } = validateAndExtract(namespace, qualifiedName, false);
      setAttributeValue(this[ID], local, value, prefix, ns ?? '');
    }
    removeAttribute(qualifiedName) { removeAttributeByName(this[ID], String(qualifiedName)); }
    removeAttributeNS(namespace, localName) { removeAttributeNS(this[ID], namespace === '' || namespace === undefined ? null : namespace, String(localName)); }
    toggleAttribute(qualifiedName, force) {
      qualifiedName = String(qualifiedName);
      if (!validAttributeName(qualifiedName)) throw fail('InvalidCharacterError', `'${qualifiedName}' is not a valid attribute name.`);
      const e = this[ID];
      const qn = htmlInHtml(e) ? asciiLower(qualifiedName) : qualifiedName;
      const has = N.getAttr(e, qn) !== null;
      if (!has) {
        if (force === undefined || force === true) {
          setAttributeValue(e, qn, '');
          return true;
        }
        return false;
      }
      if (force === undefined || force === false) {
        removeAttributeByName(e, qn);
        return false;
      }
      return true;
    }
    hasAttribute(qualifiedName) { return N.getAttr(this[ID], String(qualifiedName)) !== null; }
    hasAttributeNS(namespace, localName) { return N.getAttrNS(this[ID], namespace || '', String(localName)) !== null; }
    getAttributeNode(qualifiedName) {
      const e = this[ID];
      settleStyle(e);
      let qn = String(qualifiedName);
      if (htmlInHtml(e)) qn = asciiLower(qn);
      const i = findQualified(e, qn);
      return i < 0 ? null : attrFor(e, i);
    }
    getAttributeNodeNS(namespace, localName) {
      const e = this[ID];
      settleStyle(e);
      namespace = namespace || null;
      const count = N.attrCount(e);
      for (let i = 0; i < count; i++) if ((N.attrAt(e, i, 0) || null) === namespace && N.attrAt(e, i, 2) === String(localName)) return attrFor(e, i);
      return null;
    }
    setAttributeNode(attr) { return setAttributeNode(this, attr); }
    setAttributeNodeNS(attr) { return setAttributeNode(this, attr); }
    removeAttributeNode(attr) {
      if (!(attr instanceof Attr)) throw new TypeError("Failed to execute 'removeAttributeNode': parameter is not of type 'Attr'.");
      const s = attrState.get(attr);
      if (s.element !== this[ID]) throw fail('NotFoundError', 'The attribute is not an attribute of this element.');
      removeAttributeNS(this[ID], s.ns, s.local);
      return attr;
    }
    attachShadow(init) { return attachShadow(this[ID], init || {}); }
    get shadowRoot() {
      const sr = shadowOf.get(this[ID]);
      return sr && shadowRoots.get(sr).mode === 'open' ? wrap(sr) : null;
    }
    closest(selectors) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'closest': 1 argument required, but only 0 present.");
      settleFor(selectors);
      const r = N.closest(this[ID], tellFields(this[ID], String(selectors)));
      if (r === null) throw fail('SyntaxError', `'${selectors}' is not a valid selector.`);
      return wrap(r);
    }
    matches(selectors) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'matches': 1 argument required, but only 0 present.");
      settleFor(selectors);
      const r = N.matches(this[ID], tellFields(this[ID], String(selectors), true));
      if (r === null) throw fail('SyntaxError', `'${selectors}' is not a valid selector.`);
      return r;
    }
    webkitMatchesSelector(selectors) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'webkitMatchesSelector': 1 argument required, but only 0 present.");
      return Element.prototype.matches.call(this, selectors);
    }
    insertAdjacentElement(where, element) {
      if (!(element instanceof Element)) throw new TypeError("Failed to execute 'insertAdjacentElement': parameter 2 is not of type 'Element'.");
      return wrap(insertAdjacent(this[ID], String(where), idOf(element)) || 0);
    }
    insertAdjacentText(where, data) { insertAdjacent(this[ID], String(where), N.createText(N.owner(this[ID]), 3, String(data))); }
    insertAdjacentHTML(position, text) {
      const id = this[ID];
      position = asciiLower(String(position));
      let context;
      if (position === 'beforebegin' || position === 'afterend') {
        context = N.parent(id);
        if (!context || N.kind(context) === 9) throw fail('NoModificationAllowedError', 'The element has no parent.');
      } else if (position === 'afterbegin' || position === 'beforeend') context = id;
      else throw fail('SyntaxError', `'${position}' is not a valid position.`);
      if (N.kind(context) !== 1 || (isHtmlDocument(N.owner(id)) && isHtml(context, 'html'))) context = N.createElement(N.owner(id), HTML_NS, 'body');
      insertAdjacent(id, position, parseHtmlFragment(context, String(text)));
    }
    get innerHTML() { return serializeChildren(this[ID]); }
    set innerHTML(html) { setInnerHTML(this[ID], html); }
    get outerHTML() { settleStyles(); return N.string(this[ID], 6); }
    set outerHTML(html) {
      const id = this[ID];
      const parent = N.parent(id);
      if (!parent) return;
      if (N.kind(parent) === 9) throw fail('NoModificationAllowedError', 'The element is the document element.');
      const context = N.kind(parent) === 11 ? N.createElement(N.owner(id), HTML_NS, 'body') : parent;
      replaceChildId(id, parseHtmlFragment(context, html === null ? '' : String(html)), parent);
    }
    getHTML(options) { return serializeChildren(this[ID], options); }
    setHTMLUnsafe(html) { setInnerHTML(this[ID], html); }
    getBoundingClientRect() { return boxOf(this[ID]); }
    getClientRects() { return rectsOf(this[ID]); }
    get clientWidth() { return clientSize(this[ID], 0); }
    get clientHeight() { return clientSize(this[ID], 1); }
    get clientTop() { const l = layoutOf(this[ID]); return l && !(l.flags & 4) ? Math.round(l.border[1]) : 0; }
    get clientLeft() { const l = layoutOf(this[ID]); return l && !(l.flags & 4) ? Math.round(clientStart(l)) : 0; }
    get scrollWidth() { const w = windowSize(this[ID], 2); if (w !== undefined) return w; const l = layoutOf(this[ID]); return l ? Math.round(l.scrollWidth) : clientSize(this[ID], 0); }
    get scrollHeight() { const w = windowSize(this[ID], 3); if (w !== undefined) return w; const l = layoutOf(this[ID]); return l ? Math.round(l.scrollHeight) : clientSize(this[ID], 1); }
    // Where a script or the user scrolled it last (the host answers and reports both); else where the layout has it.
    // The scrolling element (the root element, the body in quirks mode) gives the window's (CSSOM View).
    get scrollTop() { return scrolledTop(this[ID]); }
    set scrollTop(v) { scrollTo(this[ID], undefined, finite(v)); }
    get scrollLeft() { return scrolledLeft(this[ID]); }
    set scrollLeft(v) { scrollTo(this[ID], finite(v), undefined); }
    scroll(x, y) { scrollTo(this[ID], typeof x === 'object' && x ? x.left : x, typeof x === 'object' && x ? x.top : y); }
    scrollTo(x, y) { scrollTo(this[ID], typeof x === 'object' && x ? x.left : x, typeof x === 'object' && x ? x.top : y); }
    scrollBy(x, y) {
      const left = typeof x === 'object' && x ? x.left || 0 : +x || 0;
      const top = typeof x === 'object' && x ? x.top || 0 : +y || 0;
      scrollTo(this[ID], scrolledLeft(this[ID]) + left, scrolledTop(this[ID]) + top);
    }
    scrollIntoView(arg) {
      const o = arg === false ? { block: 'end' } : arg !== null && typeof arg === 'object' ? arg : {};
      scrollIntoViewOf(this[ID], o.block || 'start', o.inline || 'nearest');
    }
    get assignedSlot() { return assignedSlotOf(this[ID]); }
    // Pointer Lock 2.0: the mouse's movement given to this element (09-host.js).
    requestPointerLock(options = undefined) { return requestPointerLockOf(this[ID], options); }
    // The mouse's pointer (id 1) captured: its events go to this element until released or the button goes up
    // (09-host.js, the host's pointer input).
    setPointerCapture(pointerId) {
      if (Number(pointerId) !== 1) throw new DOMException('No active pointer with the given id is found.', 'NotFoundError');
      if (pointerCapture !== this[ID]) { pointerCapture = this[ID]; pointerCaptureChanged = true; }
    }
    releasePointerCapture(pointerId) {
      if (Number(pointerId) === 1 && pointerCapture === this[ID]) { pointerCapture = 0; pointerCaptureChanged = true; }
    }
    hasPointerCapture(pointerId) { return Number(pointerId) === 1 && pointerCapture === this[ID]; }
    // Web Animations (0867-animations.js).
    animate(keyframes, options = undefined) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'animate' on 'Element': 1 argument required, but only 0 present.");
      return animateElement(this, keyframes, options);
    }
    getAnimations(options = undefined) { return elementAnimations(this, options); }
    checkVisibility() { return isConnected(this[ID]) && !N.closest(this[ID], '[hidden]'); }
    computedStyleMap() { return new Map(); }
  }
  mixin(Element, ParentNodeMixin, ChildNodeMixin, NonDocumentTypeChildNodeMixin);
  // The DOM Standard's move: a node of the same shadow-including tree changes place keeping its state (no removing or
  // insertion steps; custom elements get connectedMoveCallback).
  let movedSteps = () => {};
  function shadowIncludingRoot(id) {
    let root = N.root(id);
    while (shadowRoots.has(root)) root = N.root(shadowRoots.get(root).host);
    return root;
  }
  function moveBeforeIds(parent, node, child) {
    if (child === node) child = N.next(node);
    if (shadowIncludingRoot(parent) !== shadowIncludingRoot(node)) throw fail('HierarchyRequestError', 'The node is in another tree.');
    if (N.contains(node, parent) || hostIncludingInclusiveAncestor(node, parent)) throw fail('HierarchyRequestError', 'The node contains the parent.');
    if (child && N.parent(child) !== parent) throw fail('NotFoundError', 'The reference child is not a child of this node.');
    const nk = N.kind(node);
    if (!(nk === 1 || nk === 3 || nk === 4 || nk === 7 || nk === 8)) throw fail('HierarchyRequestError', 'Only elements and character data move.');
    if (nk === 3 && N.kind(parent) === 9) throw fail('HierarchyRequestError', 'A document cannot have text children.');
    if (N.kind(parent) === 9 && nk === 1) {
      const kids = childIds(parent);
      const at = child ? kids.indexOf(child) : kids.length;
      if (kids.some((c) => N.kind(c) === 1 && c !== node) || (child && N.kind(child) === 10) || kids.slice(at).some((c) => N.kind(c) === 10))
        throw fail('HierarchyRequestError', 'A document can have only one element child.');
    }
    const oldParent = N.parent(node);
    if (rangesLive()) rangesRemoving(node, oldParent);
    if (liveIterators.size) iteratorsRemoving(node);
    const prev = N.prev(node), next = N.next(node);
    N.remove(node);
    queueChildList(oldParent, [], [node], prev, next);
    childrenChanged(oldParent);
    const before = child ? N.prev(child) : N.last(parent);
    N.insert(parent, node, child);
    if (rangesLive()) rangesInserted(parent, node);
    queueChildList(parent, [node], [], before, child);
    childrenChanged(parent);
    for (const d of inclusiveDescendantsShadowIncluding(node)) movedSteps(d);
  }
  // ChildNode's and ParentNode's methods are unscopable (a with statement does not see them).
  for (const [cls, names] of [[Element, ['before', 'after', 'replaceWith', 'remove', 'prepend', 'append', 'replaceChildren', 'slot']],
    [CharacterData, ['before', 'after', 'replaceWith', 'remove']], [DocumentType, ['before', 'after', 'replaceWith', 'remove']],
    [DocumentFragment, ['prepend', 'append', 'replaceChildren']]]) {
    const u = Object.create(null);
    for (const n of names) u[n] = true;
    Object.defineProperty(cls.prototype, Symbol.unscopables, { value: u, configurable: true });
  }
  mixin(CharacterData, ChildNodeMixin, NonDocumentTypeChildNodeMixin);
  mixin(DocumentType, ChildNodeMixin);
  mixin(DocumentFragment, ParentNodeMixin);

  // Where each box the scripts or the host scrolled is (the host's layout answers for the others).
  const scrollState = new Map();
  const finite = (v) => (Number.isFinite(+v) ? +v : 0);
  function scrollTo(id, left, top) {
    const away = layoutPage(id);
    if (away !== null) { away.scrollTo(id, left, top); return; }
    if (scrollsViewport(id)) { scrollWindow(left, top, false); return; }
    // How far it scrolls is the layout's: what the page changed is laid out first.
    forceLayout();
    const was = scrollState.get(id) || (() => { const l = layoutOf(id); return { left: l ? l.scrollX : 0, top: l ? l.scrollY : 0 }; })();
    const s = { left: left === undefined ? was.left : finite(left), top: top === undefined ? was.top : finite(top) };
    // The host scrolls the box and answers where it is (clamped to how far it scrolls: below zero where its content goes
    // on to the left or up, `direction: rtl`); without an answer, no such box is known.
    const h = N.hostId(id);
    const r = numberIsNaN(h) ? undefined : hostJson('scroll', JSON.stringify([h, s.left, s.top]));
    [s.left, s.top] = Array.isArray(r) ? r : [Math.max(0, s.left), Math.max(0, s.top)];
    boxScrolledTo(id, s.left, s.top, was, true);
  }
  // A box is at (left, top): its state, and a scroll event on it at the next frame when it moved (then scrollend: at
  // once for a script's scroll, once the host's has come to rest).
  function boxScrolledTo(id, left, top, was = scrollState.get(id), byScript = false) {
    scrollState.set(id, { left, top });
    if (!was || was.left !== left || was.top !== top) {
      invalidateLayoutCache();
      scrolled(wrap(id), byScript);
    }
  }
  // Whether an element's scrolling is the window's: its document's scrolling element (the root element, the body in
  // quirks mode), the main document's.
  function scrollsViewport(id) {
    const d = N.main();
    if (N.owner(id) !== d || documents.get(d)?.kind === 'xml') return false;
    return id === (N.quirks(d) === 1 ? bodyOf(d) : documentElementOf(d));
  }
  // The window's own sizes, for the element that stands for it (its client width and height, its content's; `which` of
  // them): the root's box says nothing of them (Wikipedia's html is as high as its window, its page 90 times that).
  // undefined for another element, or a host that does not say.
  function windowSize(id, which) {
    if (!scrollsViewport(id) || !N.hostId(id)) return undefined;
    forceLayout();
    let r = layoutCacheOn ? layoutCache.get('window') : undefined;
    if (r === undefined) {
      r = hostJson('window.size', '');
      if (layoutCacheOn) layoutCache.set('window', Array.isArray(r) ? r : null);
    }
    return Array.isArray(r) && r.length === 4 ? Math.round(r[which]) : undefined;
  }
  // Element.scrollIntoView (CSSOM View, "scroll an element into view"): each box that scrolls around the element,
  // innermost first, then the window, scrolled so that it shows it as block and inline ask ('start', 'center', 'end',
  // 'nearest'). The host's boxes are where they show, the window's and the boxes' scroll counted (as `box` and `layout`
  // answer): the element followed as each box around it scrolls. With its scroll-margin around it, in the scroll-padding of
  // each scrollport (CSS Scroll Snap 1); one without a box scrolls nothing.
  function scrollIntoViewOf(id, block, inline) {
    if (N.kind(id) !== 1 || !isConnected(id) || layoutOf(id)?.none) return;
    let area = boxOf(id);
    // (Not for what takes the focus, asked at every focus: it is most often in view already.)
    const spaced = block !== 'shown';
    if (spaced) {
      const [top, right, bottom, left] = scrollSides(id, 'scroll-margin', 0, 0);
      area = { x: area.x - left, y: area.y - top, width: area.width + left + right, height: area.height + top + bottom };
    }
    bringIntoView(id, flatParent(id), area, block, inline, spaced);
  }
  // An element's scroll-margin or scroll-padding, in pixels: top, right, bottom, left. (A percentage is of the scrollport, of
  // `width` and `height`; `auto` is none.)
  function scrollSides(id, name, width, height) {
    const style = resolvedStyle(id, '');
    return ['top', 'right', 'bottom', 'left'].map((side, i) => {
      const v = style.value(`${name}-${side}`), n = parseFloat(v) || 0;
      return v.endsWith('%') ? n * (i % 2 ? width : height) / 100 : n;
    });
  }
  // The same for `area`, where it shows, a part of the element (a caret): `around`, the first box that may scroll to it.
  // 'shown', of what takes the focus: in the middle when none of it is in view, else as 'nearest' (Blink's).
  function bringIntoView(id, around, area, block, inline, spaced = false) {
    // What of a scrollport is left inside its box's scroll-padding.
    const inside = (p, [left, top, right, bottom], sx, sy) => {
      if (!spaced || !p) return [left, top, right, bottom];
      const pad = scrollSides(p, 'scroll-padding', (right - left) / sx, (bottom - top) / sy);
      return [left + pad[3] * sx, top + pad[0] * sy, right - pad[1] * sx, bottom - pad[2] * sy];
    };
    const delta = (start, size, portStart, portSize, how) => {
      const end = start + size, portEnd = portStart + portSize;
      if (how === 'start') return start - portStart;
      if (how === 'end') return end - portEnd;
      if (how === 'center') return start + size / 2 - (portStart + portSize / 2);
      if (how === 'shown' && (end <= portStart || start >= portEnd)) return start + size / 2 - (portStart + portSize / 2);
      // 'nearest': nothing when it is in view or covers it; else the nearer edge (the far one for a larger element).
      if ((start >= portStart && end <= portEnd) || (start <= portStart && end >= portEnd)) return 0;
      return (start < portStart) === (size > portSize) ? end - portEnd : start - portStart;
    };
    let { x, y } = area;
    // (What is in a fixed box moves with nothing around that box: the page would go on scrolling to a bar out of view.)
    const fixed = ((layoutOf(id)?.flags ?? 0) & 2) !== 0;
    for (let p = around; p && !scrollsViewport(p); p = flatParent(p)) {
      const l = layoutOf(p);
      if (fixed && l && !l.none && !(l.flags & 2)) return;
      if (!l || !(l.flags & 1)) continue;
      const s = scrollState.get(p) || { left: l.scrollX, top: l.scrollY };
      // Its scrollport where it is drawn; what it scrolls is in its own units (a box drawn at half its size scrolls
      // twice as far as the element moves on the screen).
      const { port, scale: [sx, sy] } = drawnPort(l), [left, top, right, bottom] = inside(p, port, sx, sy);
      const dx = delta(x, area.width, left, right - left, inline);
      const dy = delta(y, area.height, top, bottom - top, block);
      // A box drawn flat, or so small that the distance in its units is not a number, is left where it is.
      const toLeft = s.left + (dx ? dx / sx : 0), toTop = s.top + (dy ? dy / sy : 0);
      if ((dx || dy) && Number.isFinite(toLeft) && Number.isFinite(toTop)) scrollTo(p, toLeft, toTop);
      const now = scrollState.get(p) || s;
      x -= (now.left - s.left) * sx;
      y -= (now.top - s.top) * sy;
    }
    if (fixed) return;
    const [left, top, right, bottom] = inside(documentElementOf(N.main()), [0, 0, viewport[0], viewport[1]], 1, 1);
    const dx = delta(x, area.width, left, right - left, inline), dy = delta(y, area.height, top, bottom - top, block);
    if (dx || dy) scrollWindow(windowScroll.x + dx, windowScroll.y + dy, false);
  }

  function setAttributeNode(element, attr) {
    if (!(attr instanceof Attr)) throw new TypeError("Failed to execute 'setAttributeNode': parameter is not of type 'Attr'.");
    const e = element[ID];
    const s = attrState.get(attr);
    if (s.element && s.element !== e) throw fail('InUseAttributeError', 'The attribute is in use by another element.');
    const old = element.getAttributeNodeNS(s.ns, s.local);
    if (old === attr) return attr;
    const value = s.value;
    const oldValue = old ? old.value : null;
    if (old) {
      detachAttr(e, s.ns, s.local);
      if (attrState.get(old).prefix !== s.prefix) N.removeAttrNS(e, s.ns || '', s.local);
    }
    N.setAttrNS(e, s.ns || '', s.prefix ? s.prefix + ':' + s.local : s.local, value);
    s.element = e;
    s.pin = element;
    s.document = N.owner(e);
    attrsFor(e).set(attrKey(s.ns, s.local), attr);
    changedAttribute(e, s.local, s.ns, oldValue, value);
    return old;
  }

  function insertAdjacent(id, where, node) {
    switch (asciiLower(where)) {
      case 'beforebegin': {
        const parent = N.parent(id);
        if (!parent) return null;
        return preInsert(node, parent, id);
      }
      case 'afterbegin': return preInsert(node, id, N.first(id));
      case 'beforeend': return preInsert(node, id, 0);
      case 'afterend': {
        const parent = N.parent(id);
        if (!parent) return null;
        return preInsert(node, parent, N.next(id));
      }
    }
    throw fail('SyntaxError', `'${where}' is not a valid position.`);
  }

  // Documents shown without scripts: an iframe's page of another origin, kept in this realm without one of its own, one whose
  // sandbox gives none, and those within it (086-frames.js). Nothing of theirs runs here: no inline handler (05-events.js), no
  // javascript: link (07-window.js), no script element (09-host.js), not once it is moved to a page that has scripts either,
  // and they parse with scripting off. Shared by the realms of the world (audit R2 of lily/indexeddb).
  const scriptlessDocuments = shared.scriptlessDocuments || (shared.scriptlessDocuments = new Set());
  const scriptless = (doc) => doc !== 0 && doc !== undefined && scriptlessDocuments.has(doc);
  // The scripting flag of a parse into doc: on only for a document with a browsing context (the page's, a frame's),
  // that may run scripts.
  let isFrameDocument = (_doc) => false;
  const noScripting = (doc) => (!scriptless(doc) && (doc === N.main() || isFrameDocument(doc)) ? 0 : 1);
  // The document of what is parsed in a context: for a template its contents', which has no window.
  const markupOwner = (context) => N.owner(N.templateContent(context) || context) || currentDocumentId();
  // The HTML fragment parsing algorithm (native), its scripts marked already started so they do not run.
  function parseHtmlFragment(context, html) {
    const owner = markupOwner(context);
    const fragment = N.parseFragment(context, owner, html, noScripting(owner));
    for (const s of N.elements(fragment, 1, 'script')) alreadyStarted.add(s);
    for (const img of N.elements(fragment, 1, 'img')) updateImageData(img);
    for (const e of N.elements(fragment, 0, '')) { loadStyleImages(e); loadSvgImage(e); }
    return fragment;
  }
  const alreadyStarted = new Set();
  function serializeChildren(id, options) {
    void options;
    settleStyles();
    return N.string(id, 5);
  }

  // The CSSOM View's boxes, from the host's layout (the core's document ABI 26): null when the host does not answer
  // (an older one) or the element has no box. The host's answer: [x, y, width, height, flags (1 scrolls, 2 fixed,
  // 4 inline, 8 its vertical scrollbar on its left), margin, border, padding (left, top, right, bottom each), client width and height, scroll width and
  // height, scroll x and y, the offset parent's host id (-1 for none), offset x and y].
  // What the page changed given to the host and laid out before a question about its layout (a forced reflow; the host
  // module sets it).
  let forceLayout = () => {};
  let layoutCacheOn = false;
  const layoutCache = new Map();
  const boxCache = new Map();
  const computedDeclsCache = new Map();
  function invalidateLayoutCache() {
    if (layoutCache.size) layoutCache.clear();
    if (boxCache.size) boxCache.clear();
    if (computedDeclsCache.size) computedDeclsCache.clear();
  }
  function layoutOf(id) {
    const away = layoutPage(id);
    if (away !== null) return away.layoutOf(id);
    const h = N.hostId(id);
    if (numberIsNaN(h)) return null;
    forceLayout();
    const canCache = layoutCacheOn && shadowIncludingRoot(id) === N.main();
    if (canCache) {
      const hit = layoutCache.get(id);
      if (hit !== undefined) return hit;
    }
    const r = hostJson('layout', String(h));
    if (!Array.isArray(r)) {
      if (canCache) layoutCache.set(id, null);
      return null;
    }
    // [] : no box (display none, not laid out): all zero, no offset parent (`none`).
    const out = r.length < 26
      ? { x: 0, y: 0, width: 0, height: 0, flags: 0, border: [0, 0, 0, 0], padding: [0, 0, 0, 0], clientWidth: 0, clientHeight: 0, scrollWidth: 0, scrollHeight: 0, scrollX: 0, scrollY: 0, offsetParent: -1, offsetX: 0, offsetY: 0, drawn: [0, 0, 0, 0], none: true }
      : {
          x: r[0], y: r[1], width: r[2], height: r[3], flags: r[4], border: r.slice(9, 13), padding: r.slice(13, 17),
          clientWidth: r[17], clientHeight: r[18], scrollWidth: r[19], scrollHeight: r[20], scrollX: r[21], scrollY: r[22],
          offsetParent: r[23], offsetX: r[24], offsetY: r[25], drawn: drawnOf(r),
        };
    if (canCache) layoutCache.set(id, out);
    return out;
  }
  // Where a `layout` answer's box is drawn ([x, y, width, height]): through the transformations (its last four values,
  // the core's document ABI 46), else as laid out (a host without them, or four values that are not finite numbers with
  // a size of zero or more).
  function drawnOf(r) {
    const d = r.length >= 30 ? r.slice(26, 30) : null;
    return d && d.every((v) => typeof v === 'number' && Number.isFinite(v)) && d[2] >= 0 && d[3] >= 0 ? d : r.slice(0, 4);
  }
  // Where a box's client area starts from its left edge: past its left border, and past its vertical scrollbar where that
  // is on its left (flag 8: a box that scrolls, `direction: rtl`).
  function clientStart(l) { return l.flags & 8 ? l.width - l.border[2] - l.clientWidth : l.border[0]; }
  // A box's scrollport (its padding box less its scrollbars) where it is drawn, as [left, top, right, bottom], and the
  // scale it is drawn at ([x, y]): its drawn box inset by its borders, both scaled as it is (a translated box exactly, a
  // turned one by its bounds).
  function drawnPort(l) {
    const [x, y, w, h] = l.drawn;
    const sx = l.width > 0 ? w / l.width : 1, sy = l.height > 0 ? h / l.height : 1;
    const left = x + clientStart(l) * sx, top = y + l.border[1] * sy;
    return { port: [left, top, left + l.clientWidth * sx, top + l.clientHeight * sy], scale: [sx, sy] };
  }
  function boxOf(id) {
    const away = layoutPage(id);
    if (away !== null) return away.boxOf(id);
    const h = N.hostId(id);
    if (numberIsNaN(h)) return new DOMRect(0, 0, 0, 0);
    forceLayout();
    const canCache = layoutCacheOn && shadowIncludingRoot(id) === N.main();
    if (canCache) {
      const hit = boxCache.get(id);
      if (hit !== undefined) return new DOMRect(hit[0], hit[1], hit[2], hit[3]);
    }
    const r = hostJson('box', String(h));
    const coords = Array.isArray(r) ? [r[0], r[1], r[2], r[3]] : [0, 0, 0, 0];
    if (canCache) boxCache.set(id, coords);
    return new DOMRect(coords[0], coords[1], coords[2], coords[3]);
  }

  // An element's boxes where they show: one for each line an inline element is on (from the host's lines; an older host's: its
  // border box), none for an element without a box.
  function rectsOf(id) {
    const away = layoutPage(id);
    if (away !== null) return away.rectsOf(id);
    const h = N.hostId(id);
    if (numberIsNaN(h)) return [];
    forceLayout();
    const rects = hostJson('rects', String(h));
    return Array.isArray(rects) && rects.every(Array.isArray) ? rects.map(([x, y, width, height]) => new DOMRect(x, y, width, height)) : [boxOf(id)];
  }

  // ---- DOMRect, DOMPoint (geometry the layout gives). ----

  class DOMRectReadOnly {
    constructor(x = 0, y = 0, width = 0, height = 0) {
      geometry.set(this, [+x, +y, +width, +height]);
    }
    static fromRect(o = {}) { return new this(o.x, o.y, o.width, o.height); }
    get x() { return geometry.get(this)[0]; }
    get y() { return geometry.get(this)[1]; }
    get width() { return geometry.get(this)[2]; }
    get height() { return geometry.get(this)[3]; }
    get top() { const [, y, , h] = geometry.get(this); return Math.min(y, y + h); }
    get bottom() { const [, y, , h] = geometry.get(this); return Math.max(y, y + h); }
    get left() { const [x, , w] = geometry.get(this); return Math.min(x, x + w); }
    get right() { const [x, , w] = geometry.get(this); return Math.max(x, x + w); }
    toJSON() { const { x, y, width, height, top, right, bottom, left } = this; return { x, y, width, height, top, right, bottom, left }; }
  }
  const geometry = new WeakMap();
  class DOMRect extends DOMRectReadOnly {
    get x() { return geometry.get(this)[0]; }
    set x(v) { geometry.get(this)[0] = +v; }
    get y() { return geometry.get(this)[1]; }
    set y(v) { geometry.get(this)[1] = +v; }
    get width() { return geometry.get(this)[2]; }
    set width(v) { geometry.get(this)[2] = +v; }
    get height() { return geometry.get(this)[3]; }
    set height(v) { geometry.get(this)[3] = +v; }
  }
  class DOMPointReadOnly {
    constructor(x = 0, y = 0, z = 0, w = 1) { geometry.set(this, [+x, +y, +z, +w]); }
    static fromPoint(o = {}) { return new this(o.x, o.y, o.z, o.w); }
    get x() { return geometry.get(this)[0]; }
    get y() { return geometry.get(this)[1]; }
    get z() { return geometry.get(this)[2]; }
    get w() { return geometry.get(this)[3]; }
    toJSON() { const { x, y, z, w } = this; return { x, y, z, w }; }
  }
  class DOMPoint extends DOMPointReadOnly {
    get x() { return geometry.get(this)[0]; }
    set x(v) { geometry.get(this)[0] = +v; }
    get y() { return geometry.get(this)[1]; }
    set y(v) { geometry.get(this)[1] = +v; }
    get z() { return geometry.get(this)[2]; }
    set z(v) { geometry.get(this)[2] = +v; }
    get w() { return geometry.get(this)[3]; }
    set w(v) { geometry.get(this)[3] = +v; }
  }

  // ---- Shadow roots and slots. ----

  const SHADOW_HOSTS = new Set(['article', 'aside', 'blockquote', 'body', 'div', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'main',
    'nav', 'p', 'section', 'span']);
  const RESERVED_CUSTOM = new Set(['annotation-xml', 'color-profile', 'font-face', 'font-face-src', 'font-face-uri', 'font-face-format',
    'font-face-name', 'missing-glyph']);
  // (The hyphen it must have is the first one: the class before it has none, so a name is read one way only.)
  const PCEN = /^[a-z][.0-9_a-z·À-ÖØ-öø-ͽͿ-῿‌-‍‿-⁀⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�\uD800-\uDFFF]*-[\-.0-9_a-z·À-ÖØ-öø-ͽͿ-῿‌-‍‿-⁀⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�\uD800-\uDFFF]*$/;
  const validCustomElementName = (name) => PCEN.test(name) && !RESERVED_CUSTOM.has(name);
  function attachShadow(host, init) {
    if (N.ns(host) !== 1) throw fail('NotSupportedError', 'This element does not support attachShadow.');
    const local = N.string(host, 0);
    if (!SHADOW_HOSTS.has(local) && !validCustomElementName(local)) throw fail('NotSupportedError', 'This element does not support attachShadow.');
    const mode = init.mode;
    if (mode !== 'open' && mode !== 'closed') throw new TypeError("The provided value is not a valid ShadowRootMode ('open' or 'closed').");
    const def = validCustomElementName(local) ? definitionOf(host) : null;
    if (def && def.disableShadow) throw fail('NotSupportedError', 'This custom element disabled shadow roots.');
    const existing = shadowOf.get(host);
    if (existing) {
      const s = shadowRoots.get(existing);
      if (s.declarative && s.mode === mode) {
        replaceAll(0, existing);
        s.declarative = false;
        return wrap(existing);
      }
      throw fail('NotSupportedError', 'The element already hosts a shadow root.');
    }
    const root = N.createFragment(N.owner(host));
    shadowRoots.set(root, {
      host, mode, delegatesFocus: !!init.delegatesFocus, slotAssignment: init.slotAssignment === 'manual' ? 'manual' : 'named',
      clonable: !!init.clonable, serializable: !!init.serializable, declarative: false,
    });
    shadowOf.set(host, root);
    N.setShadow(host, root);
    return wrap(root);
  }

  // Declarative shadow roots (<template shadowrootmode>), for a parse that allows them (the HTML methods, parseHTML,
  // the page): such a template becomes its parent element's shadow root, its contents moved in (theirs first), unless
  // the parent hosts one already or cannot.
  // The shadow root a template declares (`shadowrootmode`) for the element it is in, 0 without one.
  function declaredShadow(t, host) {
    const mode = asciiLower(N.getAttr(t, 'shadowrootmode') ?? '');
    if (mode !== 'open' && mode !== 'closed') return 0;
    if (!host || N.kind(host) !== 1 || shadowOf.has(host)) return 0;
    try {
      const sr = idOf(attachShadow(host, { mode, clonable: N.getAttr(t, 'shadowrootclonable') !== null,
        serializable: N.getAttr(t, 'shadowrootserializable') !== null, delegatesFocus: N.getAttr(t, 'shadowrootdelegatesfocus') !== null }));
      shadowRoots.get(sr).declarative = true;
      return sr;
    } catch {
      return 0;
    }
  }
  function attachDeclarativeShadows(root) {
    for (const t of N.elements(root, 1, 'template')) {
      if (!isHtml(t, 'template')) continue;
      const content = N.templateContent(t);
      if (content) attachDeclarativeShadows(content);
      const sr = declaredShadow(t, N.parent(t));
      if (!sr) continue;
      removeNode(t, false);
      if (content) for (const c of childIds(content)) insertNode(c, sr, 0, false);
    }
  }

  class ShadowRoot extends DocumentFragment {
    constructor() { throw new TypeError('Illegal constructor'); }
    get mode() { return shadowRoots.get(this[ID]).mode; }
    get delegatesFocus() { return shadowRoots.get(this[ID]).delegatesFocus; }
    get slotAssignment() { return shadowRoots.get(this[ID]).slotAssignment; }
    get clonable() { return shadowRoots.get(this[ID]).clonable; }
    get serializable() { return shadowRoots.get(this[ID]).serializable; }
    get host() { return wrap(shadowRoots.get(this[ID]).host); }
    getAnimations() { return animationsOf(this[ID], false, true); }
    get innerHTML() { return serializeChildren(this[ID]); }
    set innerHTML(html) { replaceAll(parseHtmlFragment(shadowRoots.get(this[ID]).host, html === null ? '' : String(html)), this[ID]); }
    getHTML() { return serializeChildren(this[ID]); }
    setHTMLUnsafe(html) { this.innerHTML = html; }
    get activeElement() { return retargetedActive(this[ID]); }
    getSelection() { return shadowIncludingRoot(this[ID]) === N.main() ? getSelection() : null; }
    get adoptedStyleSheets() { return adoptedSheetsOf(this[ID], shadowRoots.get(this[ID])); }
    set adoptedStyleSheets(v) { adoptSheets(this[ID], shadowRoots.get(this[ID]), v); }
    get styleSheets() { return []; }
    getElementById(id) { return DocumentFragment.prototype.getElementById.call(this, id); }
  }
  let retargetedActive = (_root) => null;
  // A tree's adopted style sheets (07-window.js): the list, `tree` what is known of the root or document.
  let adoptedSheetsOf = (_root, _tree) => [];
  let adoptSheets = (_root, _tree, _list) => {};

  // Slots (named assignment; manual assignment through slot.assign()).
  const manualAssigned = new Map(); // slot -> [nodes]
  // The nodes a slot was assigned, held by its wrapper: none is freed (its id given to another node) while assigned.
  const manualPins = new WeakMap(); // slot's wrapper -> [nodes]
  function slotName(id) { return N.getAttr(id, 'name') ?? ''; }
  function slotsOf(root) { return N.elements(root, 1, 'slot').filter((s) => N.ns(s) === 1); }
  function findSlot(node) {
    const parent = N.parent(node);
    if (!parent || N.kind(parent) !== 1) return 0;
    const root = shadowOf.get(parent);
    if (!root) return 0;
    const s = shadowRoots.get(root);
    if (s.slotAssignment === 'manual') {
      for (const slot of slotsOf(root)) if ((manualAssigned.get(slot) || []).includes(node)) return slot;
      return 0;
    }
    const name = N.kind(node) === 1 ? N.getAttr(node, 'slot') ?? '' : '';
    for (const slot of slotsOf(root)) if (slotName(slot) === name) return slot;
    return 0;
  }
  function assignedNodesOf(slot) {
    const root = N.root(slot);
    const s = shadowRoots.get(root);
    if (!s) return [];
    if (s.slotAssignment === 'manual') return (manualAssigned.get(slot) || []).filter((n) => N.parent(n) === s.host);
    return childIds(s.host).filter((c) => (N.kind(c) === 1 || N.kind(c) === 3) && findSlot(c) === slot);
  }
  function flattenAssigned(slot) {
    const out = [];
    const assigned = assignedNodesOf(slot);
    if (!assigned.length) {
      for (const c of childIds(slot)) {
        if (isHtml(c, 'slot') && shadowRoots.has(N.root(c))) out.push(...flattenAssigned(c));
        else if (N.kind(c) === 1 || N.kind(c) === 3) out.push(c);
      }
      return out;
    }
    for (const n of assigned) {
      if (isHtml(n, 'slot') && shadowRoots.has(N.root(n))) out.push(...flattenAssigned(n));
      else out.push(n);
    }
    return out;
  }
  assignedSlotOf = (node) => {
    const slot = findSlot(node);
    if (!slot) return null;
    return shadowRoots.get(N.root(slot)).mode === 'open' ? wrap(slot) : null;
  };
