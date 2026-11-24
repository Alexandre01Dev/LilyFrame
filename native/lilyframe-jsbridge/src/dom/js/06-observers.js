  // ---- MutationObserver (the DOM Standard's queue and notify), slot change signals, layout observers. ----

  const registered = new Map(); // node id -> [{ observer, options, source }] (source: the registration a transient one came from)
  const observerState = new WeakMap(); // observer -> { callback, queue, nodes:Set }
  const pendingObservers = new Set();
  const signalSlots = new Set();
  let notifyQueued = false;
  const allObservers = [];
  observing = () => registered.size > 0;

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
    if (notifyQueued) return;
    notifyQueued = true;
    queueMicrotask(notifyObservers);
  }
  function notifyObservers() {
    notifyQueued = false;
    const observers = allObservers.filter((o) => pendingObservers.has(o));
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
      observerState.set(this, { callback, queue: [], nodes: new Set() });
      allObservers.push(this);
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
      s.targets.set(idOf(target), { last: null, box: (options && options.box) || 'content-box' });
      queueRenderingStep();
    }
    unobserve(target) { layoutObserverState.get(this).targets.delete(idOf(target)); }
    disconnect() { layoutObserverState.get(this).targets.clear(); }
  }
  const layoutObserverState = new WeakMap();
  const intersectionObservers = new Set();
  class IntersectionObserverEntry {
    constructor(init) { Object.assign(this, init); }
  }
  class IntersectionObserver {
    constructor(callback, options = {}) {
      if (typeof callback !== 'function') throw new TypeError("Failed to construct 'IntersectionObserver': parameter 1 is not of type 'IntersectionObserverCallback'.");
      const thresholds = options.threshold === undefined ? [0] : [].concat(options.threshold).map(Number);
      layoutObserverState.set(this, { callback, targets: new Map(), root: options.root || null, rootMargin: options.rootMargin || '0px', thresholds });
      intersectionObservers.add(this);
    }
    get root() { return layoutObserverState.get(this).root; }
    get rootMargin() { return layoutObserverState.get(this).rootMargin; }
    get thresholds() { return layoutObserverState.get(this).thresholds; }
    observe(target) { layoutObserverState.get(this).targets.set(idOf(target), { last: null }); queueRenderingStep(); }
    unobserve(target) { layoutObserverState.get(this).targets.delete(idOf(target)); }
    disconnect() { layoutObserverState.get(this).targets.clear(); }
    takeRecords() { return []; }
  }
  // Run at a frame, after the animation frame callbacks.
  function updateLayoutObservers() {
    for (const o of resizeObservers) {
      const s = layoutObserverState.get(o);
      const entries = [];
      for (const [id, t] of s.targets) {
        const r = boxOf(id);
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
    for (const o of intersectionObservers) {
      const s = layoutObserverState.get(o);
      const entries = [];
      for (const [id, t] of s.targets) {
        const r = boxOf(id);
        const [vw, vh] = viewport;
        const visible = isConnected(id) && r.right > 0 && r.bottom > 0 && r.left < vw && r.top < vh && (r.width > 0 || r.height > 0);
        const ratio = visible ? 1 : 0;
        if (t.last === ratio) continue;
        t.last = ratio;
        entries.push(new IntersectionObserverEntry({ target: wrap(id), boundingClientRect: r, intersectionRect: visible ? r : new DOMRectReadOnly(),
          rootBounds: new DOMRectReadOnly(0, 0, vw, vh), isIntersecting: visible, isVisible: visible, intersectionRatio: ratio, time: clock }));
      }
      if (entries.length) { try { s.callback.call(o, entries, o); } catch (e) { reportException(e); } }
    }
  }
  class PerformanceObserver {
    constructor(callback) { this.callback = callback; }
    observe() {}
    disconnect() {}
    takeRecords() { return []; }
    static get supportedEntryTypes() { return []; }
  }
