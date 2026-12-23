  // ---- OpaqueRange (textarea and text inputs' createValueRange), as Edge 158 has it: a range over a control's value,
  // no containers, its offsets kept as a DOM Range's would be over one text node holding the value (a full .value set
  // collapses it; setRangeText moves it as replaceData does), cut loose when its control leaves the document, is
  // adopted, or changes its input type. No geometry yet (no rectangles). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global disconnectedSteps:writable, adoptedSteps:writable, adoptedHooked:writable, attributeSteps:writable */

  const OPAQUE_TYPES = new Set(['text', 'search', 'url', 'tel', 'password']);
  const opaqueState = new WeakMap(); // OpaqueRange -> { control, start, end, live }
  const opaqueOf = new Map(); // control id -> { ranges: Set<WeakRef>, value }
  // Inside setRangeText (a textarea's sets .value): its own edit counts, not a full replacement.
  let opaqueBusy = false;
  const opaqueValue = (id) => (isHtml(id, 'textarea') ? textareaValue(id) : inputValue(id));
  const opaqueSupported = (id) => isHtml(id, 'textarea') || (isHtml(id, 'input') && OPAQUE_TYPES.has(inputType(id)));
  function opaqueEach(id, fn) {
    const entry = opaqueOf.get(id);
    if (!entry) return;
    for (const ref of [...entry.ranges]) {
      const r = ref.deref();
      const s = r && opaqueState.get(r);
      if (!s || !s.live) { entry.ranges.delete(ref); continue; }
      fn(s);
    }
    if (!entry.ranges.size) opaqueOf.delete(id);
  }
  // The DOM's replace data over the value: `count` characters at `offset` became `length` new ones.
  function opaqueReplace(id, offset, count, length) {
    opaqueEach(id, (s) => {
      if (s.start > offset && s.start <= offset + count) s.start = offset;
      else if (s.start > offset + count) s.start += length - count;
      if (s.end > offset && s.end <= offset + count) s.end = offset;
      else if (s.end > offset + count) s.end += length - count;
    });
    const entry = opaqueOf.get(id);
    if (entry) entry.value = opaqueValue(id);
  }
  // A change made another way (typing, a reset): the edit read from what the value was and is (its common start and end).
  function opaqueCatchUp(id) {
    const entry = opaqueOf.get(id);
    if (!entry) return;
    const now = opaqueValue(id);
    const before = entry.value;
    if (now === before) return;
    let head = 0;
    while (head < before.length && head < now.length && before[head] === now[head]) head++;
    let tail = 0;
    while (tail < before.length - head && tail < now.length - head && before[before.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
    opaqueReplace(id, head, before.length - head - tail, now.length - head - tail);
  }
  function opaqueDisconnect(id) {
    opaqueEach(id, (s) => { s.start = s.end = 0; s.live = false; });
    opaqueOf.delete(id);
  }
  class OpaqueRange extends AbstractRange {
    constructor() { throw new TypeError('Illegal constructor'); }
    get startContainer() { return undefined; }
    get endContainer() { return undefined; }
    get startOffset() { const s = opaqueState.get(this); if (s.live) opaqueCatchUp(s.control); return s.start; }
    get endOffset() { const s = opaqueState.get(this); if (s.live) opaqueCatchUp(s.control); return s.end; }
    get collapsed() { return this.startOffset === this.endOffset; }
    disconnect() {
      const s = opaqueState.get(this);
      s.start = s.end = 0;
      s.live = false;
    }
    getClientRects() { return []; }
    getBoundingClientRect() { return new DOMRect(); }
  }
  Object.defineProperty(OpaqueRange.prototype, Symbol.toStringTag, { value: 'OpaqueRange', configurable: true });
  function createValueRange(start, end) {
    const id = this[ID];
    if (!opaqueSupported(id)) throw fail('NotSupportedError', "This element's value has no value range.");
    start = Number(start) >>> 0;
    end = Number(end) >>> 0;
    opaqueCatchUp(id);
    const length = opaqueValue(id).length;
    if (start > length || end > length) throw fail('IndexSizeError', 'The offset is greater than the value length.');
    if (end < start) end = start;
    const range = Object.create(OpaqueRange.prototype);
    opaqueState.set(range, { control: id, start, end, live: true });
    let entry = opaqueOf.get(id);
    if (!entry) opaqueOf.set(id, (entry = { ranges: new Set(), value: opaqueValue(id) }));
    entry.ranges.add(new WeakRef(range));
    return range;
  }
  for (const proto of [G.HTMLInputElement.prototype, G.HTMLTextAreaElement.prototype]) {
    Object.defineProperty(proto, 'createValueRange', { value: createValueRange, writable: true, configurable: true });
    // A full .value set: one replacement of the whole value (ranges collapse to its start).
    const value = Object.getOwnPropertyDescriptor(proto, 'value');
    Object.defineProperty(proto, 'value', {
      get: value.get,
      set(v) {
        const id = this[ID];
        if (!opaqueOf.has(id) || opaqueBusy) {
          value.set.call(this, v);
          return;
        }
        opaqueCatchUp(id);
        const before = opaqueValue(id);
        value.set.call(this, v);
        // The same value again changes nothing.
        if (opaqueValue(id) !== before) opaqueReplace(id, 0, before.length, opaqueValue(id).length);
      },
      enumerable: value.enumerable, configurable: true,
    });
    // setRangeText: the replaced stretch, as replaceData.
    const setRangeText = proto.setRangeText;
    Object.defineProperty(proto, 'setRangeText', {
      value: function (text, start, end) {
        const id = this[ID];
        if (!opaqueOf.has(id)) return setRangeText.apply(this, arguments);
        opaqueCatchUp(id);
        const v = opaqueValue(id);
        const [s0, e0] = [this.selectionStart, this.selectionEnd];
        const from = Math.min(start === undefined ? s0 : Number(start) >>> 0, v.length);
        const to = Math.min(end === undefined ? e0 : Number(end) >>> 0, v.length);
        let result;
        opaqueBusy = true;
        try {
          result = setRangeText.apply(this, arguments);
        } finally {
          opaqueBusy = false;
        }
        const opaque = opaqueOf.get(id);
        if (opaque) opaque.value = v; // the edit below is the whole change
        opaqueReplace(id, from, Math.max(0, to - from), String(text).length);
        return result;
      },
      writable: true, configurable: true,
    });
  }
  {
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => { previousDisconnected(id); if (opaqueOf.has(id)) opaqueDisconnect(id); };
    const previousAdopted = adoptedSteps;
    const previousAdoptedHooked = adoptedHooked;
    adoptedHooked = () => previousAdoptedHooked() || opaqueOf.size > 0;
    adoptedSteps = (id, old, doc) => { previousAdopted(id, old, doc); if (old !== doc && opaqueOf.has(id)) opaqueDisconnect(id); };
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      // Any other type, even one with a value range (Edge's rule).
      if (ns === null && local === 'type' && old !== value && opaqueOf.has(e)) opaqueDisconnect(e);
    };
  }
  G.OpaqueRange = OpaqueRange;
