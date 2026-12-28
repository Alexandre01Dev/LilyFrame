  // ---- MutationObserver (the DOM Standard's queue and notify), slot change signals, layout observers. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global observing:writable, observesOldValues:writable, queueChildList:writable, queueCharacterData:writable, queueAttribute:writable */
  /* global beforeRemove:writable, slotsChanged:writable, attributeSteps:writable */

  // (One for the world's pages, as the DOM Standard has them for an agent: a page observes a document of its iframe, whose
  // own scripts change it. An observer is held by what it observes alone.)
  const mutation = shared.mutation || (shared.mutation = {
    __proto__: null,
    registered: new Map(), // node id -> [{ observer, options, source }] (source: the registration a transient one came from)
    observerState: new WeakMap(), // observer -> { callback, queue, nodes:Set, made: its rank }
    pending: new Set(),
    signalSlots: new Set(),
    queued: false,
    made: 0,
    oldValues: false, // whether an observer ever asked for what an attribute said before
  });
  const { registered, observerState, pending: pendingObservers, signalSlots } = mutation;
  observing = () => registered.size > 0;
  observesOldValues = () => mutation.oldValues;

  class MutationRecord {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  const recordFields = ['type', 'target', 'addedNodes', 'removedNodes', 'previousSibling', 'nextSibling', 'attributeName', 'attributeNamespace', 'oldValue'];
  const recordState = new WeakMap();
  for (const f of recordFields) Object.defineProperty(MutationRecord.prototype, f, { get() { return recordState.get(this)[f]; }, enumerable: true, configurable: true });
  function makeRecord(fields) {
    const r = Object.create(MutationRecord.prototype);
    recordState.set(r, fields);
    return r;
  }

  function queueRecord(type, target, name, namespace, oldValue, added, removed, previous, next) {
    if (!registered.size) return;
    const interested = new Map();
    for (let node = target; node; node = N.parent(node)) {
      const list = registered.get(node);
      if (!list) continue;
      for (const r of list) {
        const o = r.options;
        if (node !== target && !o.subtree) continue;
        if (type === 'attributes' && !o.attributes) continue;
        if (type === 'attributes' && o.attributeFilter && (namespace !== null || !o.attributeFilter.includes(name))) continue;
        if (type === 'characterData' && !o.characterData) continue;
        if (type === 'childList' && !o.childList) continue;
        if (!interested.has(r.observer)) interested.set(r.observer, null);
        if ((type === 'attributes' && o.attributeOldValue) || (type === 'characterData' && o.characterDataOldValue)) interested.set(r.observer, oldValue);
      }
    }
    if (!interested.size) return;
    const addedList = added && added.length ? staticList(added) : staticList([]);
    const removedList = removed && removed.length ? staticList(removed) : staticList([]);
    for (const [observer, old] of interested) {
      const record = makeRecord({
        type, target: wrap(target), attributeName: name ?? null, attributeNamespace: namespace ?? null, oldValue: old,
        addedNodes: addedList, removedNodes: removedList, previousSibling: wrap(previous || 0), nextSibling: wrap(next || 0),
      });
      observerState.get(observer).queue.push(record);
      pendingObservers.add(observer);
    }
    queueNotify();
  }
  function queueNotify() {
    if (mutation.queued) return;
    mutation.queued = true;
    queueMicrotask(notifyObservers);
  }
  function notifyObservers() {
    mutation.queued = false;
    const observers = [...pendingObservers].sort((a, b) => observerState.get(a).made - observerState.get(b).made);
    pendingObservers.clear();
    const slots = [...signalSlots];
    signalSlots.clear();
    for (const observer of observers) {
      const s = observerState.get(observer);
      const records = s.queue.splice(0);
      for (const node of s.nodes) {
        const list = registered.get(node);
        if (!list) continue;
        const kept = list.filter((r) => !(r.source && r.observer === observer));
        if (kept.length) registered.set(node, kept);
        else registered.delete(node);
      }
      if (records.length) {
        try { s.callback.call(observer, records, observer); } catch (e) { reportException(e); }
      }
    }
    for (const slot of slots) fireEvent(wrap(slot), new Event('slotchange', { bubbles: true }));
  }
  queueChildList = (target, added, removed, previous, next) => {
    if (registered.size) queueRecord('childList', target, null, null, null, added.map(wrap), removed.map(wrap), previous, next);
    if (shadowOf.size) childListSlots(target, added, removed);
  };
  queueCharacterData = (target, old) => { if (registered.size) queueRecord('characterData', target, null, null, old); };
  queueAttribute = (target, local, ns, old) => { if (registered.size) queueRecord('attributes', target, local, ns, old); };
  // A node about to be removed: registered observers with subtree on its ancestors observe it until they are notified.
  {
    const previous = beforeRemove;
    beforeRemove = (node) => {
      previous(node);
      if (!registered.size) return;
      for (let a = N.parent(node); a; a = N.parent(a)) {
        const list = registered.get(a);
        if (!list) continue;
        for (const r of list) {
          if (!r.options.subtree) continue;
          let mine = registered.get(node);
          if (!mine) registered.set(node, (mine = []));
          // A transient observer's source is the registration it comes from at the top (observe() removes them all).
          mine.push({ observer: r.observer, options: r.options, source: r.source || r });
          observerState.get(r.observer).nodes.add(node);
          // The observer is notified (and its transient observers cleaned up) even if no record is queued.
          pendingObservers.add(r.observer);
          queueNotify();
        }
      }
    };
  }

  class MutationObserver {
    constructor(callback) {
      if (typeof callback !== 'function') throw new TypeError("Failed to construct 'MutationObserver': parameter 1 is not of type 'MutationCallback'.");
      observerState.set(this, { callback, queue: [], nodes: new Set(), made: ++mutation.made });
    }
    observe(target, options = {}) {
      const id = idOf(target);
      if (id === undefined) throw new TypeError("Failed to execute 'observe': parameter 1 is not of type 'Node'.");
      const o = {
        childList: !!options.childList, subtree: !!options.subtree,
        attributes: options.attributes, attributeOldValue: options.attributeOldValue,
        characterData: options.characterData, characterDataOldValue: options.characterDataOldValue,
        attributeFilter: options.attributeFilter === undefined ? undefined : Array.from(options.attributeFilter, String),
      };
      if ((o.attributeOldValue !== undefined || o.attributeFilter !== undefined) && o.attributes === undefined) o.attributes = true;
      if (o.characterDataOldValue !== undefined && o.characterData === undefined) o.characterData = true;
      o.attributes = !!o.attributes;
      o.characterData = !!o.characterData;
      o.attributeOldValue = !!o.attributeOldValue;
      if (o.attributeOldValue) mutation.oldValues = true;
      o.characterDataOldValue = !!o.characterDataOldValue;
      if (!o.childList && !o.attributes && !o.characterData) throw new TypeError("The options must include 'childList', 'attributes' or 'characterData'.");
      if (o.attributeOldValue && !o.attributes) throw new TypeError("'attributeOldValue' needs 'attributes'.");
      if (o.attributeFilter !== undefined && !o.attributes) throw new TypeError("'attributeFilter' needs 'attributes'.");
      if (o.characterDataOldValue && !o.characterData) throw new TypeError("'characterDataOldValue' needs 'characterData'.");
      const s = observerState.get(this);
      let list = registered.get(id);
      if (!list) registered.set(id, (list = []));
      const existing = list.find((r) => r.observer === this && !r.source);
      if (existing) {
        for (const node of s.nodes) {
          const l = registered.get(node);
          if (!l) continue;
          const kept = l.filter((r) => r.source !== existing);
          if (kept.length) registered.set(node, kept);
          else registered.delete(node);
        }
        existing.options = o;
        if (!registered.get(id)) registered.set(id, [existing]);
      } else {
        list.push({ observer: this, options: o, source: null });
        s.nodes.add(id);
      }
    }
    disconnect() {
      const s = observerState.get(this);
      for (const node of s.nodes) {
        const list = registered.get(node);
        if (!list) continue;
        const kept = list.filter((r) => r.observer !== this);
        if (kept.length) registered.set(node, kept);
        else registered.delete(node);
      }
      s.nodes.clear();
      s.queue.length = 0;
    }
    takeRecords() { return observerState.get(this).queue.splice(0); }
  }

  // Slot change: a slot's assigned nodes changed (signal a slot: a slotchange event at the next notification).
  function signalSlot(slot) {
    signalSlots.add(slot);
    queueNotify();
  }
  const assignedCache = new Map(); // slot -> assigned ids joined
  function recheckSlots(root) {
    for (const slot of slotsOf(root)) {
      const now = assignedNodesOf(slot).join(',');
      const before = assignedCache.get(slot) ?? '';
      if (now !== before) {
        assignedCache.set(slot, now);
        signalSlot(slot);
      }
    }
  }
  slotsChanged = recheckSlots;
  function childListSlots(target, added, removed) {
    // Children of a shadow host (slottables), or slots added to or removed from a shadow tree.
    if (shadowOf.has(target)) recheckSlots(shadowOf.get(target));
    const root = N.root(target);
    if (shadowRoots.has(root) && (added.some((a) => N.kind(a) === 1 && (isHtml(a, 'slot') || N.elements(a, 1, 'slot').length)) ||
        removed.some((r) => N.kind(r) === 1 && (isHtml(r, 'slot') || N.elements(r, 1, 'slot').length)))) recheckSlots(root);
    for (const r of removed) if (isHtml(r, 'slot') && (assignedCache.get(r) ?? '') !== '') { assignedCache.delete(r); signalSlot(r); }
  }
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      if (ns !== null) return;
      if (local === 'slot') {
        const p = N.parent(e);
        if (p && shadowOf.has(p)) recheckSlots(shadowOf.get(p));
      } else if (local === 'name' && isHtml(e, 'slot') && shadowRoots.has(N.root(e))) recheckSlots(N.root(e));
    };
  }

  // ---- ResizeObserver and IntersectionObserver, fed by the host's layout at each frame. ----

  const resizeObservers = new Set();
  class ResizeObserverEntry {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  class ResizeObserver {
    constructor(callback) {
      if (typeof callback !== 'function') throw new TypeError("Failed to construct 'ResizeObserver': parameter 1 is not of type 'ResizeObserverCallback'.");
      layoutObserverState.set(this, { callback, targets: new Map() });
      resizeObservers.add(this);
    }
    observe(target, options) {
      const s = layoutObserverState.get(this);
      if (awayPage(idOf(target)) !== null) observesAway = true;
      s.targets.set(idOf(target), { last: null, box: (options && options.box) || 'content-box' });
      queueRenderingStep();
    }
    unobserve(target) { layoutObserverState.get(this).targets.delete(idOf(target)); }
    disconnect() { layoutObserverState.get(this).targets.clear(); }
  }
  const layoutObserverState = new WeakMap();

  // ---- IntersectionObserver (W3C Intersection Observer), as Edge 158 runs it: its root margin and scroll margin, its
  // thresholds, a root that is the viewport, a document or an element (a box that scrolls: its padding box), the boxes
  // between that clip the target. ----

  const intersectionObservers = new Set();
  const entryState = new WeakMap();
  class IntersectionObserverEntry {
    constructor() { throw new TypeError("Failed to construct 'IntersectionObserverEntry': Illegal constructor"); }
  }
  for (const f of ['time', 'rootBounds', 'boundingClientRect', 'intersectionRect', 'isIntersecting', 'isVisible', 'intersectionRatio', 'target']) {
    Object.defineProperty(IntersectionObserverEntry.prototype, f, {
      get() { const s = entryState.get(this); if (!s) throw new TypeError('Illegal invocation'); return s[f]; },
      enumerable: true, configurable: true,
    });
  }
  // A root margin or scroll margin (Chromium's ParseMargin): one to four lengths, each absolute (in px, floored as
  // Chromium keeps them) or a percentage, given to top, right, bottom and left as margin's shorthand does.
  const ABSOLUTE_UNITS = { px: 1, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6, in: 96, pt: 4 / 3, pc: 16 };
  function parseMargin(text, name) {
    const lengths = [];
    for (const token of String(text).split(/[\t\n\f\r ]+/)) {
      if (token === '') continue;
      if (lengths.length === 4) throw new DOMException(`Failed to construct 'IntersectionObserver': Extra text found at the end of ${name}.`, 'SyntaxError');
      const m = /^([+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][+-]?\d+)?)(%|[a-zA-Z]+)$/.exec(token);
      const unit = m ? m[2].toLowerCase() : '';
      if (!m || (unit !== '%' && !Object.hasOwn(ABSOLUTE_UNITS, unit)))
        throw new DOMException(`Failed to construct 'IntersectionObserver': ${name} must be specified in absolute length units or percent.`, 'SyntaxError');
      lengths.push(unit === '%' ? { value: Math.fround(+m[1]), percent: true } : { value: Math.floor(+m[1] * ABSOLUTE_UNITS[unit]), percent: false });
    }
    if (!lengths.length) lengths.push({ value: 0, percent: false });
    const [top, right = top, bottom = top, left = right] = lengths;
    return [top, right, bottom, left];
  }
  const marginText = (margin) => margin.map((m) => (m.value === 0 ? 0 : m.value) + (m.percent ? '%' : 'px')).join(' ');
  // A rectangle ([left, top, right, bottom]) grown by a margin (top, right, bottom, left): a percentage is of its width
  // (left, right) or height (top, bottom), truncated to a whole pixel (Chromium's ComputeMargin).
  function grow(r, margin) {
    const px = (m, size) => (m.percent ? Math.trunc(Math.fround(Math.fround(size) * m.value) / 100) : m.value);
    const w = r[2] - r[0], h = r[3] - r[1];
    return [r[0] - px(margin[3], w), r[1] - px(margin[0], h), r[2] + px(margin[1], w), r[3] + px(margin[2], h)];
  }
  // Two rectangles' intersection, edges that touch included (Chromium's InclusiveIntersect): null when they do not meet.
  function meet(a, b) {
    const r = [Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.min(a[2], b[2]), Math.min(a[3], b[3])];
    return r[0] <= r[2] && r[1] <= r[3] ? r : null;
  }
  const domRect = (r) => new DOMRectReadOnly(r[0], r[1], r[2] - r[0], r[3] - r[1]);
  class IntersectionObserver {
    constructor(callback, options = undefined) {
      if (arguments.length < 1) throw new TypeError("Failed to construct 'IntersectionObserver': 1 argument required, but only 0 present.");
      if (typeof callback !== 'function') throw new TypeError("Failed to construct 'IntersectionObserver': parameter 1 is not of type 'Function'.");
      const o = options === undefined || options === null ? {} : options;
      // The dictionary's members in order (delay, root, rootMargin, scrollMargin, threshold, trackVisibility).
      const delay = o.delay === undefined ? 0 : Number(o.delay);
      const root = o.root === undefined ? null : o.root;
      if (root !== null && !(root instanceof Element || root instanceof Document))
        throw new TypeError("Failed to construct 'IntersectionObserver': Failed to read the 'root' property from 'IntersectionObserverInit': The provided value is not of type '(Document or Element)'.");
      const rootMargin = o.rootMargin === undefined ? '0px' : String(o.rootMargin);
      const scrollMargin = o.scrollMargin === undefined ? '0px' : String(o.scrollMargin);
      const number = (v) => {
        const n = Number(v);
        if (!Number.isFinite(n)) throw new TypeError("Failed to construct 'IntersectionObserver': Failed to read the 'threshold' property from 'IntersectionObserverInit': The provided double value is non-finite.");
        return n;
      };
      const t = o.threshold;
      const list = t === undefined ? [0] : t !== null && typeof t === 'object' && typeof t[Symbol.iterator] === 'function' ? Array.from(t, number) : [number(t)];
      const trackVisibility = !!o.trackVisibility;
      const state = { callback, targets: new Map(), root, rootMargin: parseMargin(rootMargin, 'rootMargin'), scrollMargin: parseMargin(scrollMargin, 'scrollMargin'), delay, trackVisibility, queue: [] };
      for (const v of list) if (v < 0 || v > 1) throw new RangeError("Failed to construct 'IntersectionObserver': Threshold values must be numbers between 0 and 1");
      // Kept as floats, sorted (Chromium's Vector<float>: 0.1 reads 0.10000000149011612).
      state.thresholds = (list.length ? list : [0]).map(Math.fround).sort((a, b) => a - b);
      if (trackVisibility && !(delay >= 100))
        throw new DOMException("Failed to construct 'IntersectionObserver': To enable the 'trackVisibility' option, you must also use a 'delay' option with a value of at least 100. Visibility is more expensive to compute than the basic intersection; enabling this option may negatively affect your page's performance. Please make sure you *really* need visibility tracking before enabling the 'trackVisibility' option.", 'NotSupportedError');
      state.rootId = root === null ? 0 : idOf(root);
      state.scrollMargined = state.scrollMargin.some((m) => m.value !== 0);
      layoutObserverState.set(this, state);
      intersectionObservers.add(this);
    }
    get root() { return layoutObserverState.get(this).root; }
    get rootMargin() { return marginText(layoutObserverState.get(this).rootMargin); }
    get scrollMargin() { return marginText(layoutObserverState.get(this).scrollMargin); }
    get thresholds() { return Object.freeze(layoutObserverState.get(this).thresholds.slice()); }
    get delay() { return layoutObserverState.get(this).delay; }
    get trackVisibility() { return layoutObserverState.get(this).trackVisibility; }
    disconnect() { layoutObserverState.get(this).targets.clear(); }
    observe(target) {
      if (!(target instanceof Element)) throw new TypeError("Failed to execute 'observe' on 'IntersectionObserver': parameter 1 is not of type 'Element'.");
      const s = layoutObserverState.get(this);
      const id = idOf(target);
      // Observed already: as it was. A new target's first observation is always given (no index before it).
      if (s.targets.has(id)) return;
      if (awayPage(id) !== null) observesAway = true;
      s.targets.set(id, { index: -1, visible: false });
      queueRenderingStep();
    }
    takeRecords() { return layoutObserverState.get(this).queue.splice(0); }
    unobserve(target) {
      if (!(target instanceof Element)) throw new TypeError("Failed to execute 'unobserve' on 'IntersectionObserver': parameter 1 is not of type 'Element'.");
      layoutObserverState.get(this).targets.delete(idOf(target));
    }
  }
  // Whether an intersection or resize observer watches a target: the page changing (its tree, its styles, the viewport,
  // the host laying it out again on its own) is then looked at again at the next frame.
  function layoutWatched() {
    for (const set of [intersectionObservers, resizeObservers])
      for (const o of set) if (layoutObserverState.get(o).targets.size) return true;
    return false;
  }
  // Whether this page observes an element of another page of its world (the page in its iframe, whose height it follows).
  let observesAway = false;
  function layoutChanged() {
    invalidateLayoutCache();
    if (layoutWatched()) queueRenderingStep();
    if (worldPages.count > 1) for (const n of Object.keys(worldPages.all)) if (worldPages.all[n] !== ownPage) worldPages.all[n].layoutMoved();
  }
  // An element around a target that neither scrolls nor is fixed: nothing of it is read but that.
  const PLAIN = Object.freeze({ flags: 0 });
  // Whether the host answers `layouts` (known at the first question).
  let layoutsAnswered = true;
  // The layout as one frame's observations read it, each element's once (targets share their ancestors): the host's
  // `layout` answer (null for no box; its size as laid out, `drawn` where it is drawn), or its `box` for a host that does
  // not give it. What `ask` was given is known from one question (the host's `layouts`), the rest is asked one at a time:
  // a feed watches thousands of elements, and a question for each took half the time its scripts ran.
  function frameLayout() {
    const read = new Map(), parents = new Map();
    // What lays an element out, as `layoutParent`, 0 when it is no element.
    const parentOf = (id) => {
      let p = parents.get(id);
      if (p === undefined) {
        p = layoutParent(id);
        if (p && N.kind(p) !== 1) p = 0;
        parents.set(id, p);
      }
      return p;
    };
    const layout = (id) => {
      let l = read.get(id);
      if (l !== undefined) return l;
      const away = awayPage(id);
      l = away === null ? null : away.layoutOf(id);
      const h = away === null ? N.hostId(id) : Number.NaN;
      if (!numberIsNaN(h)) {
        forceLayout();
        const r = hostJson('layout', String(h));
        if (Array.isArray(r)) {
          if (r.length >= 26) l = { x: r[0], y: r[1], width: r[2], height: r[3], flags: r[4], border: r.slice(9, 13), clientWidth: r[17], clientHeight: r[18], drawn: drawnOf(r) };
        } else {
          const b = hostJson('box', String(h));
          if (Array.isArray(b)) l = { x: b[0], y: b[1], width: b[2], height: b[3], flags: 0, border: [0, 0, 0, 0], clientWidth: b[2], clientHeight: b[3], drawn: b.slice(0, 4) };
        }
      }
      read.set(id, l);
      return l;
    };
    layout.parentOf = parentOf;
    // The targets a question with a `band` found drawn wholly out of it.
    layout.far = new Set();
    // Asks for `targets` (a Set) and, with `around`, for the elements around them. With a `band` ([left, top, right,
    // bottom]), a target that does not touch it is only told to be `far`.
    layout.ask = (targets, around, band) => {
      if (!layoutsAnswered) return;
      const ids = [];
      let whole = '', only = '';
      for (const id of targets) {
        if (read.has(id) || awayPage(id) !== null) continue;
        const h = N.hostId(id);
        if (numberIsNaN(h)) { read.set(id, null); continue; }
        whole += ids.length ? ',' + h : h;
        ids.push(id);
      }
      const first = ids.length;
      if (around) {
        const seen = new Set();
        for (const id of targets)
          for (let p = parentOf(id); p && !seen.has(p); p = parentOf(p)) {
            seen.add(p);
            if (read.has(p) || targets.has(p)) continue;
            const h = N.hostId(p);
            if (numberIsNaN(h)) { read.set(p, null); continue; }
            only += ids.length > first ? ',' + h : h;
            ids.push(p);
          }
      }
      if (ids.length < 2) return;
      forceLayout();
      const r = hostJson('layouts', whole + ';' + only + (band ? ';' + band.join() : ''));
      if (!Array.isArray(r) || r.length !== ids.length) { layoutsAnswered = false; return; }
      for (let i = 0; i < ids.length; i++) {
        const b = r[i];
        if (b === 1 && band) layout.far.add(ids[i]);
        else read.set(ids[i], b === 0 ? PLAIN : Array.isArray(b) && b.length === 15 && b.every(Number.isFinite)
          ? { x: b[0], y: b[1], width: b[2], height: b[3], flags: b[4], border: b.slice(5, 9), clientWidth: b[9], clientHeight: b[10], drawn: b.slice(11) }
          : null);
      }
    };
    return layout;
  }
  // The rectangle that holds what any observer with an implicit root (or a document's) can see of a target: null when
  // there is no such observer. What is drawn wholly out of it intersects none of their roots, whatever clips it.
  function seenBand(place) {
    let band = null;
    const own = [0, 0, viewport[0], viewport[1]];
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      if (!s.targets.size || rootIsElement(s)) continue;
      // (In an iframe, told its place or not, a target is clipped by its frame's viewport whatever the margin.)
      const r = place && s.rootId === 0 ? own : grow(own, s.rootMargin);
      band = band ? [Math.min(band[0], r[0], own[0]), Math.min(band[1], r[1], own[1]), Math.max(band[2], r[2], own[2]), Math.max(band[3], r[3], own[3])] : r;
    }
    return band;
  }
  const rootIsElement = (s) => s.rootId !== 0 && N.kind(s.rootId) !== 9;
  // What lays an element out: its parent, a shadow root's host.
  function layoutParent(id) {
    const p = N.parent(id);
    return p && N.kind(p) === 11 && shadowRoots.has(p) ? shadowRoots.get(p).host : p;
  }
  // Whether a box that scrolls clips what is in it: the root element's and (when the root element's own overflow is
  // visible) the body's overflow are the viewport's (CSS Overflow 3 §3.3), which the root's rectangle stands for.
  function clipsInside(id, layout) {
    const doc = N.owner(id);
    if (id === documentElementOf(doc)) return false;
    if (id === bodyOf(doc)) {
      const html = layout(documentElementOf(doc));
      return !!(html && html.flags & 1);
    }
    return true;
  }
  // Where this realm's page is shown when it is an iframe's (the host's `frame`: [origin x, y, visible left, top, right,
  // bottom, top viewport width, height], all in the top page's viewport): its viewport's origin there, the part of it
  // the boxes and iframes around it leave visible (a right before its left, or a bottom before its top: none, the frame
  // scrolled out of sight), and the top page's viewport. Null for the top page, a host that does not say, or an answer
  // that is not eight finite numbers within ±FRAME_LIMIT, with a top viewport of no negative size and no more than
  // FRAME_VIEWPORT_LIMIT (a root margin in % of a larger one would make rootBounds infinite), or an answer that is not
  // JSON at all (it must never keep the frame's observers from their entries). `[]`: a frame that is told nothing of
  // the page around it (a `sandbox` iframe, or one whose host cannot tell: an opaque origin learns nothing of the page
  // that embeds it), WITHHELD.
  const WITHHELD = {};
  const FRAME_LIMIT = 1e9, FRAME_VIEWPORT_LIMIT = 1e7;
  function framePlace() {
    let r;
    try { r = hostJson('frame'); } catch { return null; }
    if (Array.isArray(r) && r.length === 0) return WITHHELD;
    if (!Array.isArray(r) || r.length !== 8 || !r.every((v) => typeof v === 'number' && Math.abs(v) <= FRAME_LIMIT)) return null; // (NaN and the infinities fail too)
    if (r[6] < 0 || r[7] < 0 || r[6] > FRAME_VIEWPORT_LIMIT || r[7] > FRAME_VIEWPORT_LIMIT) return null;
    const visible = r[4] < r[2] || r[5] < r[3] ? null : [r[2], r[3], r[4], r[5]];
    return { origin: [r[0], r[1]], visible, top: [r[6], r[7]] };
  }
  // One target's intersection with an observer's root ("compute the intersection", as Chromium's IntersectionGeometry
  // does it), all in the viewport: the target's border box where it is drawn (the host counts the window's and the
  // boxes' scroll, and the transformations), clipped by each box around it that clips (its padding box where it is
  // drawn, grown by the scroll margin) up to the root or a fixed box (which nothing around it moves or clips); then by
  // the root's rectangle grown by the root margin: the viewport, or the root element's padding box when it clips (else
  // its border box).
  // In an iframe the implicit root is the top page's viewport, as Edge 158 has it: the target clipped by its frame's
  // viewport, then, in the top page's viewport, by what the boxes and iframes around the frame leave visible and by the
  // top viewport grown by the root margin; its rectangles stay in its frame's viewport, the root's bounds are the top
  // page's (`placeOf`: the frame's place, asked once a frame). A frame told nothing (WITHHELD) keeps its own viewport and
  // gets no root bounds, as Chromium gives none for an implicit root to a frame it does not report them to, and honours
  // no margin there either, root or scroll (IntersectionObservation::GetIntersectionGeometryFlags and ComputeIntersection's
  // honor_margins, IntersectionObserverEntry::rootBounds).
  function intersectionOf(s, id, layout, placeOf = () => null) {
    const told = s.rootId === 0 ? placeOf() : null;
    const withheld = told === WITHHELD;
    const place = withheld ? null : told;
    const target = isConnected(id) ? layout(id) : null;
    const box = target ? [target.drawn[0], target.drawn[1], target.drawn[0] + target.drawn[2], target.drawn[1] + target.drawn[3]] : null;
    let rect = box;
    let reached = s.rootId === 0 || N.kind(s.rootId) === 9;
    let below = target;
    for (let p = target ? layout.parentOf(id) : 0; p && rect; p = layout.parentOf(p)) {
      if (p === s.rootId) { reached = true; break; }
      const l = layout(p);
      // No box (display: contents): what is around it.
      if (!l) continue;
      if (below.flags & 2 && !(l.flags & 2)) break;
      if (l.flags & 1 && clipsInside(p, layout)) {
        let clip = drawnPort(l).port;
        if (s.scrollMargined && !withheld) clip = grow(clip, s.scrollMargin);
        rect = meet(rect, clip);
      }
      below = l;
    }
    let root = null;
    if (place) {
      const [ox, oy] = place.origin;
      root = grow([0, 0, place.top[0], place.top[1]], s.rootMargin);
      if (rect) rect = meet(rect, [0, 0, viewport[0], viewport[1]]);
      if (rect) rect = place.visible ? meet([rect[0] + ox, rect[1] + oy, rect[2] + ox, rect[3] + oy], place.visible) : null;
      if (rect && root[0] <= root[2] && root[1] <= root[3]) rect = meet(rect, root);
      else rect = null;
      if (rect) rect = [rect[0] - ox, rect[1] - oy, rect[2] - ox, rect[3] - oy];
    } else if (s.rootId === 0 || N.kind(s.rootId) === 9) root = [0, 0, viewport[0], viewport[1]];
    else {
      const l = isConnected(s.rootId) ? layout(s.rootId) : null;
      if (l) root = l.flags & 1 ? drawnPort(l).port : [l.drawn[0], l.drawn[1], l.drawn[0] + l.drawn[2], l.drawn[1] + l.drawn[3]];
    }
    if (!place) {
      if (root && !withheld) root = grow(root, s.rootMargin);
      if (rect && (!reached || !root || root[2] < root[0] || root[3] < root[1])) rect = null;
      if (rect) rect = meet(rect, root);
    }
    // The ratio of the target's area that shows, in floats as Chromium has it (1 for a target with no area that
    // touches the root); the index of the first threshold above it, 0 when it does not show.
    let ratio = 0, index = 0;
    if (rect) {
      const area = (r) => Math.fround(Math.fround(r[2] - r[0]) * Math.fround(r[3] - r[1]));
      const whole = area(box);
      ratio = box[2] - box[0] <= 0 || box[3] - box[1] <= 0 || whole <= 0 ? 1 : Math.min(Math.fround(area(rect) / whole), 1);
      while (index < s.thresholds.length && s.thresholds[index] <= ratio) index++;
    }
    return { box, rect, root: withheld ? null : root, ratio, index };
  }
  // Run at a frame, after the animation frame callbacks.
  function updateLayoutObservers(time = clock + PAGE_TIME_OFFSET) {
    // Sizes as laid out: a transformation draws a box larger or turned, it does not resize it.
    const sized = frameLayout();
    const watched = new Set();
    for (const o of resizeObservers) for (const id of layoutObserverState.get(o).targets.keys()) watched.add(id);
    sized.ask(watched);
    for (const o of resizeObservers) {
      const s = layoutObserverState.get(o);
      const entries = [];
      for (const [id, t] of s.targets) {
        const l = sized(id);
        const r = l ? { width: l.width, height: l.height } : { width: 0, height: 0 };
        const key = r.width + 'x' + r.height;
        if (key === t.last) continue;
        t.last = key;
        const size = Object.freeze([Object.freeze({ inlineSize: r.width, blockSize: r.height })]);
        const entry = Object.create(ResizeObserverEntry.prototype);
        Object.defineProperties(entry, {
          target: { value: wrap(id), enumerable: true }, contentRect: { value: new DOMRectReadOnly(0, 0, r.width, r.height), enumerable: true },
          borderBoxSize: { value: size, enumerable: true }, contentBoxSize: { value: size, enumerable: true }, devicePixelContentBoxSize: { value: size, enumerable: true },
        });
        entries.push(entry);
      }
      if (entries.length) { try { s.callback.call(o, entries, o); } catch (e) { reportException(e); } }
    }
    // An entry when the threshold index changed (or, tracking visibility, whether it is visible), as Chromium's
    // IntersectionObservation does: crossing into the root below the lowest threshold gives none, and an entry under it
    // is not intersecting, whatever part of it shows.
    const layout = frameLayout();
    let place;
    const placeOf = () => (place === undefined ? (place = framePlace()) : place);
    // First which of the targets are drawn anywhere near what can be seen, then all of those that are, of the ones that
    // were in sight until now or were never looked at, and of an observer whose root is an element.
    let implicit = false;
    watched.clear();
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      if (rootIsElement(s)) continue;
      if (s.rootId === 0 && s.targets.size) implicit = true;
      for (const [id, t] of s.targets) if (t.index === 0) watched.add(id);
    }
    if (watched.size > 1) layout.ask(watched, false, seenBand(implicit ? placeOf() : null));
    watched.clear();
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      const element = rootIsElement(s);
      if (element && s.targets.size) watched.add(s.rootId);
      for (const [id, t] of s.targets) if (element || t.index !== 0 || !layout.far.has(id)) watched.add(id);
    }
    layout.ask(watched, true);
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      const element = rootIsElement(s);
      for (const [id, t] of s.targets) {
        // (Far from what this observer sees, as it was.)
        if (t.index === 0 && !element && layout.far.has(id)) continue;
        const r = intersectionOf(s, id, layout, placeOf);
        const visible = s.trackVisibility && r.index > 0;
        if (r.index === t.index && visible === t.visible) continue;
        t.index = r.index;
        t.visible = visible;
        const entry = Object.create(IntersectionObserverEntry.prototype);
        entryState.set(entry, {
          time, rootBounds: r.root ? domRect(r.root) : null, boundingClientRect: r.box ? domRect(r.box) : new DOMRectReadOnly(),
          intersectionRect: r.rect ? domRect(r.rect) : new DOMRectReadOnly(), isIntersecting: r.index > 0, isVisible: visible,
          intersectionRatio: r.ratio, target: wrap(id),
        });
        s.queue.push(entry);
      }
    }
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      if (!s.queue.length) continue;
      const entries = s.queue.splice(0);
      try { s.callback.call(o, entries, o); } catch (e) { reportException(e); }
    }
  }
  class PerformanceObserver {
    constructor(callback) { this.callback = callback; }
    observe() {}
    disconnect() {}
    takeRecords() { return []; }
    static get supportedEntryTypes() { return []; }
  }
