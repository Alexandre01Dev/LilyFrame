  // ---- Ranges: AbstractRange, StaticRange, Range (live: their boundaries follow the tree's changes). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global rangesAdopted:writable, rangesInserted:writable, rangesRemoving:writable, rangesReplaceData:writable */
  /* global rangesSplit:writable, rangesMerging:writable, rangesLive:writable */

  const rangeState = new WeakMap(); // range -> { sn, so, en, eo } (node ids, offsets), ref and doc for the index
  // Live ranges by the document of their boundaries (a range's two boundaries share a root): a change in one document
  // moves its own ranges only (every realm's change reaches every realm, and a test's thousands of ranges elsewhere
  // are not looked at). A range is filed again when the API puts it elsewhere (setStart/End, select*, a new range).
  const rangesByDoc = new Map(); // document id -> Set<WeakRef<Range>>
  // An Attr as a boundary (its root is itself, its length 0), as the DOM allows: a native stand-in of its own (a detached,
  // empty fragment of its document) carries it in the ranges' ids; the containers give the Attr back.
  const attrStandIns = new WeakMap(); // Attr -> stand-in id
  const standInAttrs = new Map(); // stand-in id -> Attr
  function attrStandIn(attr) {
    let id = attrStandIns.get(attr);
    if (id === undefined) {
      id = N.createFragment(idOf(attr.ownerDocument) ?? N.main());
      attrStandIns.set(attr, id);
      standInAttrs.set(id, attr);
    }
    return id;
  }
  const wrapBoundary = (id) => standInAttrs.get(id) ?? wrap(id);
  const rangeDocOf = (id) => (N.kind(id) === 9 ? id : N.owner(id));
  // (After script set its boundaries: a live range keeps their subtrees, by raw id, their wrappers strong. Held by
  // reclaimNodes's `before` for as long as the range lives; a boundary set in a WEAK subtree makes it strong now.)
  function fileRange(range) {
    const s = rangeState.get(range);
    if (!s || !s.ref) return;
    strengthenNode(s.sn);
    if (s.en !== s.sn) strengthenNode(s.en);
    const doc = rangeDocOf(s.sn);
    if (s.doc === doc) return;
    if (s.doc !== undefined) rangesByDoc.get(s.doc)?.delete(s.ref);
    s.doc = doc;
    let set = rangesByDoc.get(doc);
    if (!set) rangesByDoc.set(doc, (set = new Set()));
    set.add(s.ref);
  }
  const nodeLength = (id) => {
    const k = N.kind(id);
    if (k === 10) return 0;
    if (k === 3 || k === 4 || k === 7 || k === 8) return N.string(id, 3).length;
    return N.childCount(id);
  };
  const isCharacterData = (id) => { const k = N.kind(id); return k === 3 || k === 4 || k === 7 || k === 8; };
  // A text's characters a to b as the host draws them: a box on each line (the host's question is by its element and
  // the offsets in the element's text); null when the host does not answer (an older host, an element it has not).
  function textRects(id, a, b) {
    const away = layoutPage(id);
    if (away !== null) return away.textRects(id, a, b);
    const p = N.parent(id);
    if (!p || N.kind(p) !== 1) return null;
    const t = N.hostId(id);
    if (!numberIsNaN(t)) {
      forceLayout();
      const own = hostJson('edit.rects', JSON.stringify([t, a, b]));
      if (Array.isArray(own)) return own.map(([x, y, w, hh]) => new DOMRect(x, y, w, hh));
    }
    const h = N.hostId(p);
    if (numberIsNaN(h)) return null;
    let before = 0;
    const walk = (n) => {
      for (let c = N.first(n); c; c = N.next(c)) {
        if (c === id) return true;
        if (N.kind(c) === 3) before += N.string(c, 3).length;
        else if (N.kind(c) === 1 && walk(c)) return true;
      }
      return false;
    };
    walk(p);
    forceLayout();
    const r = hostJson('textrects', `${h} ${before + a} ${before + b}`);
    return Array.isArray(r) ? r.map(([x, y, w, hh]) => new DOMRect(x, y, w, hh)) : null;
  }
  const caretState = new WeakMap(); // CaretPosition -> { node, offset }
  class CaretPosition {
    constructor() { throw new TypeError('Illegal constructor'); }
    get offsetNode() { return wrap(caretState.get(this).node); }
    get offset() { return caretState.get(this).offset; }
    getClientRect() {
      const { node, offset } = caretState.get(this);
      if (N.kind(node) !== 3) return boxOf(node);
      const r = textRects(node, offset, offset);
      return r && r[0] ? r[0] : null;
    }
  }
  function caretPosition(p) {
    const c = Object.create(CaretPosition.prototype);
    caretState.set(c, p);
    return c;
  }
  // The text place at a point of the viewport (caretPositionFromPoint): { node, offset } in the text the host draws
  // there; null where none (or the host does not answer).
  function caretAt(x, y) {
    const at = placeAtPoint(x, y, 0);
    if (at) return at;
    const r = hostJson('caret', `${+x || 0} ${+y || 0}`);
    if (!Array.isArray(r)) return null;
    const element = N.byHostId(r[0]);
    if (!element) return null;
    let left = r[1];
    let last = null;
    const walk = (n) => {
      for (let c = N.first(n); c; c = N.next(c)) {
        if (N.kind(c) === 3) {
          const length = N.string(c, 3).length;
          last = c;
          if (left <= length) return { node: c, offset: left };
          left -= length;
        } else if (N.kind(c) === 1) {
          const found = walk(c);
          if (found) return found;
        }
      }
      return null;
    };
    return walk(element) ?? (last ? { node: last, offset: nodeLength(last) } : { node: element, offset: 0 });
  }
  const indexOf = (id) => N.index(id);
  const inclusiveAncestor = (a, b) => a === b || N.contains(a, b);
  // The position of boundary point (a, ao) relative to (b, bo): -1 before, 0 equal, 1 after.
  function comparePoints(a, ao, b, bo) {
    if (a === b) return ao === bo ? 0 : ao < bo ? -1 : 1;
    if (N.compare(b, a) & 4) return -comparePoints(b, bo, a, ao);
    if (N.contains(a, b)) {
      let child = b;
      while (N.parent(child) !== a) child = N.parent(child);
      if (indexOf(child) < ao) return 1;
    }
    return -1;
  }
  class AbstractRange {
    constructor() { throw new TypeError('Illegal constructor'); }
    get startContainer() { return wrapBoundary(rangeState.get(this).sn); }
    get startOffset() { return rangeState.get(this).so; }
    get endContainer() { return wrapBoundary(rangeState.get(this).en); }
    get endOffset() { return rangeState.get(this).eo; }
    get collapsed() { const s = rangeState.get(this); return s.sn === s.en && s.so === s.eo; }
  }
  class StaticRange extends AbstractRange {
    constructor(init) {
      if (!init || typeof init !== 'object') throw new TypeError("Failed to construct 'StaticRange': the init is required.");
      for (const k of ['startContainer', 'startOffset', 'endContainer', 'endOffset']) if (!(k in init)) throw new TypeError(`Failed to construct 'StaticRange': '${k}' is required.`);
      const sn = idOf(init.startContainer), en = idOf(init.endContainer);
      if (sn === undefined || en === undefined) {
        if (init.startContainer instanceof Attr || init.endContainer instanceof Attr) throw fail('InvalidNodeTypeError', 'An attribute cannot be a boundary.');
        throw new TypeError("Failed to construct 'StaticRange': the containers must be nodes.");
      }
      if (N.kind(sn) === 10 || N.kind(en) === 10) throw fail('InvalidNodeTypeError', 'A doctype cannot be a boundary.');
      const self = Object.create(new.target.prototype);
      // (Holding its containers: their subtrees stay while script holds the range.)
      rangeState.set(self, { sn, so: Number(init.startOffset) >>> 0, en, eo: Number(init.endOffset) >>> 0, pins: [init.startContainer, init.endContainer] });
      return self;
    }
  }
  class Range extends AbstractRange {
    constructor() {
      const self = Object.create(new.target.prototype);
      const doc = currentDocumentId();
      const ref = new WeakRef(self);
      rangeState.set(self, { sn: doc, so: 0, en: doc, eo: 0, ref, doc: undefined });
      liveRanges.add(ref);
      fileRange(self);
      return self;
    }
    get commonAncestorContainer() {
      const s = rangeState.get(this);
      let c = s.sn;
      while (!inclusiveAncestor(c, s.en)) c = N.parent(c);
      return wrapBoundary(c);
    }
    setStart(node, offset) { setBoundary(this, node, offset, true); }
    setEnd(node, offset) { setBoundary(this, node, offset, false); }
    setStartBefore(node) { const id = rangeNode(node); const p = N.parent(id); if (!p) throw fail('InvalidNodeTypeError', 'The node has no parent.'); setBoundary(this, wrap(p), indexOf(id), true); }
    setStartAfter(node) { const id = rangeNode(node); const p = N.parent(id); if (!p) throw fail('InvalidNodeTypeError', 'The node has no parent.'); setBoundary(this, wrap(p), indexOf(id) + 1, true); }
    setEndBefore(node) { const id = rangeNode(node); const p = N.parent(id); if (!p) throw fail('InvalidNodeTypeError', 'The node has no parent.'); setBoundary(this, wrap(p), indexOf(id), false); }
    setEndAfter(node) { const id = rangeNode(node); const p = N.parent(id); if (!p) throw fail('InvalidNodeTypeError', 'The node has no parent.'); setBoundary(this, wrap(p), indexOf(id) + 1, false); }
    collapse(toStart = false) {
      const s = rangeState.get(this);
      if (toStart) { s.en = s.sn; s.eo = s.so; } else { s.sn = s.en; s.so = s.eo; }
    }
    selectNode(node) {
      const id = rangeNode(node);
      const p = N.parent(id);
      if (!p) throw fail('InvalidNodeTypeError', 'The node has no parent.');
      const i = indexOf(id);
      Object.assign(rangeState.get(this), { sn: p, so: i, en: p, eo: i + 1 });
      fileRange(this);
    }
    selectNodeContents(node) {
      const id = rangeNode(node);
      if (N.kind(id) === 10) throw fail('InvalidNodeTypeError', 'A doctype has no contents.');
      Object.assign(rangeState.get(this), { sn: id, so: 0, en: id, eo: nodeLength(id) });
      fileRange(this);
    }
    compareBoundaryPoints(how, sourceRange) {
      how = Number(how) & 0xffff;
      if (how > 3) throw fail('NotSupportedError', 'The comparison is not one of the four.');
      if (!(sourceRange instanceof Range)) throw new TypeError("Failed to execute 'compareBoundaryPoints': parameter 2 is not of type 'Range'.");
      const a = rangeState.get(this), b = rangeState.get(sourceRange);
      if (N.root(a.sn) !== N.root(b.sn)) throw fail('WrongDocumentError', 'The ranges are in different trees.');
      switch (how) {
        case 0: return comparePoints(a.sn, a.so, b.sn, b.so);
        case 1: return comparePoints(a.en, a.eo, b.sn, b.so);
        case 2: return comparePoints(a.en, a.eo, b.en, b.eo);
        case 3: return comparePoints(a.sn, a.so, b.en, b.eo);
      }
      return 0;
    }
    deleteContents() {
      const s = rangeState.get(this);
      if (s.sn === s.en && s.so === s.eo) return;
      const { sn, so, en, eo } = s;
      if (sn === en && isCharacterData(sn)) { replaceData(sn, so, eo - so, ''); return; }
      const toRemove = [];
      const walk = (n) => {
        for (let c = N.first(n); c; c = N.next(c)) {
          if (contained(this, c)) toRemove.push(c);
          else walk(c);
        }
      };
      let common = sn;
      while (!inclusiveAncestor(common, en)) common = N.parent(common);
      walk(common);
      let newNode, newOffset;
      if (inclusiveAncestor(sn, en)) { newNode = sn; newOffset = so; }
      else {
        let ref = sn;
        while (N.parent(ref) && !inclusiveAncestor(N.parent(ref), en)) ref = N.parent(ref);
        newNode = N.parent(ref);
        newOffset = indexOf(ref) + 1;
      }
      if (isCharacterData(sn)) replaceData(sn, so, nodeLength(sn) - so, '');
      for (const n of toRemove) focusTakenOut(n);
      for (const n of toRemove) if (N.parent(n)) removeNode(n);
      if (isCharacterData(en)) replaceData(en, 0, eo, '');
      Object.assign(s, { sn: newNode, so: newOffset, en: newNode, eo: newOffset });
    }
    extractContents() { return wrap(extractOrClone(this, true)); }
    cloneContents() { return wrap(extractOrClone(this, false)); }
    insertNode(node) {
      requireNode(node, 'insertNode');
      const s = rangeState.get(this);
      // An Attr is not inserted, and nothing goes into one.
      if (attrState.has(node) || standInAttrs.has(s.sn)) throw fail('HierarchyRequestError', 'The node cannot be inserted there.');
      const id = idOf(node);
      const sk = N.kind(s.sn);
      if (sk === 7 || sk === 8 || (sk === 3 && !N.parent(s.sn)) || s.sn === id) throw fail('HierarchyRequestError', 'The node cannot be inserted there.');
      let reference = sk === 3 || sk === 4 ? s.sn : N.childAt(s.sn, s.so);
      const parent = reference ? N.parent(reference) : s.sn;
      ensurePreInsertionValidity(id, parent, reference);
      if (sk === 3 || sk === 4) reference = idOf(wrap(s.sn).splitText(s.so));
      if (id === reference) reference = N.next(id);
      if (N.parent(id)) removeNode(id);
      let newOffset = reference ? indexOf(reference) : nodeLength(parent);
      newOffset += N.kind(id) === 11 ? nodeLength(id) : 1;
      preInsert(id, parent, reference);
      if (s.sn === s.en && s.so === s.eo) { s.en = parent; s.eo = newOffset; }
    }
    surroundContents(newParent) {
      requireNode(newParent, 'surroundContents');
      const s = rangeState.get(this);
      const check = (n) => !isCharacterData(n) || N.kind(n) !== 3;
      for (let n = s.sn; n; n = N.parent(n)) if (!inclusiveAncestor(n, s.en) && check(n) && N.kind(n) !== 3 && N.kind(n) !== 4) throw fail('InvalidStateError', 'The range partially contains a non-text node.');
      for (let n = s.en; n; n = N.parent(n)) if (!inclusiveAncestor(n, s.sn) && N.kind(n) !== 3 && N.kind(n) !== 4) throw fail('InvalidStateError', 'The range partially contains a non-text node.');
      const id = idOf(newParent);
      const k = N.kind(id);
      if (k === 9 || k === 10 || k === 11) throw fail('InvalidNodeTypeError', 'The node cannot surround contents.');
      const fragment = extractOrClone(this, true);
      if (N.first(id)) replaceAll(0, id);
      this.insertNode(newParent);
      preInsert(fragment, id, 0);
      this.selectNode(newParent);
    }
    cloneRange() {
      const r = new Range();
      const { sn, so, en, eo } = rangeState.get(this);
      Object.assign(rangeState.get(r), { sn, so, en, eo });
      fileRange(r);
      return r;
    }
    detach() {}
    isPointInRange(node, offset) {
      const id = rangeNode(node);
      const s = rangeState.get(this);
      if (N.root(id) !== N.root(s.sn)) return false;
      if (N.kind(id) === 10) throw fail('InvalidNodeTypeError', 'A doctype is not a boundary.');
      offset = Number(offset) >>> 0;
      if (offset > nodeLength(id)) throw fail('IndexSizeError', 'The offset is out of range.');
      return comparePoints(id, offset, s.sn, s.so) >= 0 && comparePoints(id, offset, s.en, s.eo) <= 0;
    }
    comparePoint(node, offset) {
      const id = rangeNode(node);
      const s = rangeState.get(this);
      if (N.root(id) !== N.root(s.sn)) throw fail('WrongDocumentError', 'The node is in another tree.');
      if (N.kind(id) === 10) throw fail('InvalidNodeTypeError', 'A doctype is not a boundary.');
      offset = Number(offset) >>> 0;
      if (offset > nodeLength(id)) throw fail('IndexSizeError', 'The offset is out of range.');
      if (comparePoints(id, offset, s.sn, s.so) < 0) return -1;
      if (comparePoints(id, offset, s.en, s.eo) > 0) return 1;
      return 0;
    }
    intersectsNode(node) {
      const id = rangeNode(node);
      const s = rangeState.get(this);
      if (N.root(id) !== N.root(s.sn)) return false;
      const p = N.parent(id);
      if (!p) return true;
      const i = indexOf(id);
      return comparePoints(p, i, s.en, s.eo) < 0 && comparePoints(p, i + 1, s.sn, s.so) > 0;
    }
    toString() {
      const s = rangeState.get(this);
      if (s.sn === s.en && N.kind(s.sn) === 3) return N.string(s.sn, 3).slice(s.so, s.eo);
      let out = '';
      if (N.kind(s.sn) === 3) out += N.string(s.sn, 3).slice(s.so);
      const walk = (n) => {
        for (let c = N.first(n); c; c = N.next(c)) {
          if (N.kind(c) === 3 && contained(this, c)) out += N.string(c, 3);
          walk(c);
        }
      };
      let common = s.sn;
      while (!inclusiveAncestor(common, s.en)) common = N.parent(common);
      walk(common);
      if (N.kind(s.en) === 3) out += N.string(s.en, 3).slice(0, s.eo);
      return out;
    }
    // The boxes of what the range selects (CSSOM View): an element whose parent is not selected, its border box; the
    // selected part of each text, a box on each line it is on (from the host's lines; an older host's: its element's).
    getClientRects() {
      const s = rangeState.get(this);
      const out = [];
      const text = (id, a, b) => {
        const r = textRects(id, a, b);
        if (r) out.push(...r);
        else if (N.parent(id)) out.push(boxOf(N.parent(id)));
      };
      if (s.sn === s.en && N.kind(s.sn) === 3) {
        text(s.sn, s.so, s.eo);
        return out;
      }
      if (N.kind(s.sn) === 3) text(s.sn, s.so, nodeLength(s.sn));
      let common = s.sn;
      while (!inclusiveAncestor(common, s.en)) common = N.parent(common);
      const walk = (n, parentSelected) => {
        for (let c = N.first(n); c; c = N.next(c)) {
          const selected = contained(this, c);
          if (selected && N.kind(c) === 3) text(c, 0, nodeLength(c));
          else if (selected && N.kind(c) === 1 && !parentSelected) out.push(...rectsOf(c));
          walk(c, selected);
        }
      };
      walk(common, false);
      if (N.kind(s.en) === 3 && s.en !== s.sn) text(s.en, 0, s.eo);
      return out;
    }
    getBoundingClientRect() {
      const rects = this.getClientRects();
      const drawn = rects.filter((r) => r.width !== 0 || r.height !== 0);
      if (drawn.length === 0) return rects[0] ? new DOMRect(rects[0].x, rects[0].y, rects[0].width, rects[0].height) : new DOMRect();
      let [l, t, r, b] = [Infinity, Infinity, -Infinity, -Infinity];
      for (const d of drawn) {
        l = Math.min(l, d.left); t = Math.min(t, d.top); r = Math.max(r, d.right); b = Math.max(b, d.bottom);
      }
      return new DOMRect(l, t, r - l, b - t);
    }
    createContextualFragment(fragment) {
      const s = rangeState.get(this);
      let element = N.kind(s.sn) === 1 ? s.sn : [3, 4, 7, 8].includes(N.kind(s.sn)) ? N.parent(s.sn) : 0;
      if (element && N.kind(element) !== 1) element = 0;
      const doc = N.kind(s.sn) === 9 ? s.sn : N.owner(s.sn);
      if (!element || (isHtmlDocument(doc) && isHtml(element, 'html'))) element = N.createElement(doc, HTML_NS, 'body');
      const owner = markupOwner(element);
      const made = N.parseFragment(element, owner, String(fragment), noScripting(owner));
      // (HTML's scripts run once put in the page, unlike those of innerHTML; an svg's do not: Blink's
      // Range::createContextualFragment takes the mark of having started from HTML's alone.)
      for (const s of N.elements(made, 1, 'script')) if (!isHtml(s, 'script')) alreadyStarted.add(s);
      return wrap(made);
    }
  }
  constants(Range, { START_TO_START: 0, START_TO_END: 1, END_TO_END: 2, END_TO_START: 3 });
  function rangeNode(node) {
    if (node !== null && typeof node === 'object' && attrState.has(node)) return attrStandIn(node);
    const id = idOf(node);
    if (id === undefined) throw new TypeError("The parameter is not of type 'Node'.");
    return id;
  }
  function setBoundary(range, node, offset, start) {
    const id = rangeNode(node);
    if (N.kind(id) === 10) throw fail('InvalidNodeTypeError', 'A doctype is not a boundary.');
    offset = Number(offset) >>> 0;
    if (offset > nodeLength(id)) throw fail('IndexSizeError', 'The offset is out of range.');
    const s = rangeState.get(range);
    if (start) {
      if (N.root(s.sn) !== N.root(id) || comparePoints(id, offset, s.en, s.eo) > 0) { s.en = id; s.eo = offset; }
      s.sn = id;
      s.so = offset;
    } else {
      if (N.root(s.sn) !== N.root(id) || comparePoints(id, offset, s.sn, s.so) < 0) { s.sn = id; s.so = offset; }
      s.en = id;
      s.eo = offset;
    }
    fileRange(range);
  }
  function contained(range, id) {
    const s = rangeState.get(range);
    return N.root(id) === N.root(s.sn) && comparePoints(id, 0, s.sn, s.so) > 0 && comparePoints(id, nodeLength(id), s.en, s.eo) < 0;
  }
  // Extract (move) or clone the range's contents into a new fragment; its id.
  function extractOrClone(range, extract, told) {
    const s = rangeState.get(range);
    const doc = N.kind(s.sn) === 9 ? s.sn : N.owner(s.sn);
    const fragment = N.createFragment(doc);
    if (s.sn === s.en && s.so === s.eo) return fragment;
    const { sn, so, en, eo } = s;
    if (sn === en && isCharacterData(sn)) {
      const clone = N.clone(sn, 0, doc);
      N.setData(clone, N.string(sn, 3).slice(so, eo));
      insertNode(clone, fragment, 0, false);
      if (extract) replaceData(sn, so, eo - so, '');
      return fragment;
    }
    let common = sn;
    while (!inclusiveAncestor(common, en)) common = N.parent(common);
    let first = 0, last = 0;
    if (!inclusiveAncestor(sn, en)) for (let c = N.first(common); c; c = N.next(c)) if (inclusiveAncestor(c, sn)) { first = c; break; }
    if (!inclusiveAncestor(en, sn)) for (let c = N.last(common); c; c = N.prev(c)) if (inclusiveAncestor(c, en)) { last = c; break; }
    const children = childIds(common).filter((c) => contained(range, c));
    if (children.some((c) => N.kind(c) === 10)) throw fail('HierarchyRequestError', 'A doctype cannot be extracted.');
    // (The page's handlers may move the range: all of it again, once.)
    if (extract && !told && children.map((c) => focusTakenOut(c)).includes(true)) return extractOrClone(range, true, true);
    let newNode = 0, newOffset = 0;
    if (extract) {
      if (inclusiveAncestor(sn, en)) { newNode = sn; newOffset = so; }
      else {
        let ref = sn;
        while (N.parent(ref) && !inclusiveAncestor(N.parent(ref), en)) ref = N.parent(ref);
        newNode = N.parent(ref);
        newOffset = indexOf(ref) + 1;
      }
    }
    if (first && isCharacterData(first)) {
      const clone = N.clone(sn, 0, doc);
      N.setData(clone, N.string(sn, 3).slice(so));
      insertNode(clone, fragment, 0, false);
      if (extract) replaceData(sn, so, nodeLength(sn) - so, '');
    } else if (first) {
      const clone = cloneId(first, false, doc);
      insertNode(clone, fragment, 0, false);
      const sub = new Range();
      Object.assign(rangeState.get(sub), { sn, so, en: first, eo: nodeLength(first) });
      fileRange(sub);
      insertNode(extractOrClone(sub, extract), clone, 0, false);
    }
    for (const c of children) {
      if (extract) insertNode(c, fragment, 0, false);
      else insertNode(cloneId(c, true, doc), fragment, 0, false);
    }
    if (last && isCharacterData(last)) {
      const clone = N.clone(en, 0, doc);
      N.setData(clone, N.string(en, 3).slice(0, eo));
      insertNode(clone, fragment, 0, false);
      if (extract) replaceData(en, 0, eo, '');
    } else if (last) {
      const clone = cloneId(last, false, doc);
      insertNode(clone, fragment, 0, false);
      const sub = new Range();
      Object.assign(rangeState.get(sub), { sn: last, so: 0, en, eo });
      fileRange(sub);
      insertNode(extractOrClone(sub, extract), clone, 0, false);
    }
    if (extract) Object.assign(s, { sn: newNode, so: newOffset, en: newNode, eo: newOffset });
    return fragment;
  }
  function makeRange(doc) {
    const r = new Range();
    Object.assign(rangeState.get(r), { sn: doc, so: 0, en: doc, eo: 0 });
    fileRange(r);
    return r;
  }
  // The live ranges of the document `node` is in.
  const eachRange = (f, node) => {
    const doc = rangeDocOf(node);
    const set = rangesByDoc.get(doc);
    if (!set) return;
    for (const ref of set) {
      const r = ref.deref();
      if (!r) { set.delete(ref); liveRanges.delete(ref); continue; }
      f(rangeState.get(r));
    }
    if (!set.size) rangesByDoc.delete(doc);
  };
  // A subtree adopted into another document takes the ranges inside it along.
  rangesAdopted = (old) => {
    const set = rangesByDoc.get(old);
    if (set) for (const ref of [...set]) { const r = ref.deref(); if (r) fileRange(r); }
  };
  rangesInserted = (parent, node) => {
    const i = indexOf(node);
    eachRange((s) => {
      if (s.sn === parent && s.so > i) s.so++;
      if (s.en === parent && s.eo > i) s.eo++;
    }, parent);
  };
  rangesRemoving = (node, parent) => {
    const i = indexOf(node);
    eachRange((s) => {
      if (inclusiveAncestor(node, s.sn)) { s.sn = parent; s.so = i; }
      if (inclusiveAncestor(node, s.en)) { s.en = parent; s.eo = i; }
      if (s.sn === parent && s.so > i) s.so--;
      if (s.en === parent && s.eo > i) s.eo--;
    }, parent);
  };
  rangesReplaceData = (node, offset, count, length) => {
    eachRange((s) => {
      if (s.sn === node && s.so > offset && s.so <= offset + count) s.so = offset;
      if (s.en === node && s.eo > offset && s.eo <= offset + count) s.eo = offset;
      if (s.sn === node && s.so > offset + count) s.so += length - count;
      if (s.en === node && s.eo > offset + count) s.eo += length - count;
    }, node);
  };
  rangesSplit = (node, newNode, offset) => {
    const parent = N.parent(node);
    const i = indexOf(node);
    eachRange((s) => {
      if (s.sn === node && s.so > offset) { s.sn = newNode; s.so -= offset; }
      if (s.en === node && s.eo > offset) { s.en = newNode; s.eo -= offset; }
      if (parent && s.sn === parent && s.so === i + 1) s.so++;
      if (parent && s.en === parent && s.eo === i + 1) s.eo++;
    }, node);
  };
  // Node.normalize merging `current`, a following text node, into `node`, whose data were `length` long before it.
  rangesMerging = (node, current, length) => {
    const parent = N.parent(current);
    const i = indexOf(current);
    eachRange((s) => {
      if (s.sn === current) { s.sn = node; s.so += length; }
      if (s.en === current) { s.en = node; s.eo += length; }
      if (parent && s.sn === parent && s.so === i) { s.sn = node; s.so = length; }
      if (parent && s.en === parent && s.eo === i) { s.en = node; s.eo = length; }
    }, node);
  };
  // Every realm over these nodes hears of each change (its own ranges follow it, whichever realm's code made it): this
  // realm's updates, registered weakly (a retired realm goes), and the change hooks calling every realm's.
  {
    const own = { size: () => liveRanges.size, inserted: rangesInserted, removing: rangesRemoving, replaceData: rangesReplaceData,
      split: rangesSplit, merging: rangesMerging };
    G[Symbol.for('lilyframe.rangeHooks')] = own;
    const realms = shared.rangeRealms || (shared.rangeRealms = new Set());
    realms.add(new WeakRef(own));
    const each = (f) => {
      for (const ref of realms) {
        const hooks = ref.deref();
        if (!hooks) { realms.delete(ref); continue; }
        if (hooks.size()) f(hooks);
      }
    };
    rangesLive = () => {
      for (const ref of realms) { const hooks = ref.deref(); if (hooks && hooks.size()) return true; }
      return false;
    };
    rangesInserted = (parent, node) => each((h) => h.inserted(parent, node));
    rangesRemoving = (node, parent) => each((h) => h.removing(node, parent));
    rangesReplaceData = (node, offset, count, length) => each((h) => h.replaceData(node, offset, count, length));
    rangesSplit = (node, newNode, offset) => each((h) => h.split(node, newNode, offset));
    rangesMerging = (node, current, length) => each((h) => h.merging(node, current, length));
  }
  G.Range = Range;
  G.StaticRange = StaticRange;
  G.AbstractRange = AbstractRange;
