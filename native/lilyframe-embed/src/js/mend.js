// Run in every page, the application's and the web's, before its scripts: two faults of the engine that leave a page of no
// use, put right from the page's side until the engine is. Where it is right this does nothing.
//
// The pointer. The engine takes a text that goes over several lines for one box around all of them (lilyframe-host's
// `boxes_at`), and that box lies over what the lines only pass by: a link before the text, a picture it flows around. It also
// puts a block over what floats beside its text. A press there went to the paragraph, and the link was dead. So a press or a
// click is looked at before the page hears it: where the engine's answer is one of these two, what is really there is found,
// and hears it instead.
//
// Tab. With a text field in use the key did nothing (its bridge's 09-host.js): what was typed next, a password, went into the
// field left.
(() => {
  'use strict';
  // (What a press uses is kept aside now: a page that changes the language's own objects keeps its links.)
  const G = globalThis, D = G.document, apply = Reflect.apply, listen = G.addEventListener;
  const describe = Object.getOwnPropertyDescriptor, above = Object.getPrototypeOf;
  if (!D || !G.Range || !G.MouseEvent) return;
  const getter = (of, name) => {
    for (let at = of; at; at = above(at)) {
      const found = describe(at, name);
      if (found) return found.get ? (on) => apply(found.get, on, []) : (on) => on[name];
    }
    return (on) => on[name];
  };
  const { getComputedStyle, MouseEvent: Mouse, PointerEvent: Pointer = G.MouseEvent } = G;
  const NodeKind = G.Node.prototype, ElementKind = G.Element.prototype, RangeKind = G.Range.prototype, EventKind = G.Event.prototype;
  const kind = getter(NodeKind, 'nodeType'), childNodes = getter(NodeKind, 'childNodes'), parentNode = getter(NodeKind, 'parentNode');
  const contains = NodeKind.contains, dispatch = G.EventTarget.prototype.dispatchEvent, path = EventKind.composedPath;
  const { preventDefault, stopImmediatePropagation } = EventKind, { closest } = ElementKind;
  const createRange = D.createRange, { setStart, setEnd, getClientRects: rangeRects } = RangeKind;
  const elementRect = ElementKind.getBoundingClientRect, data = getter(G.CharacterData.prototype, 'data');
  const { search, trimEnd } = String.prototype;
  const assigned = G.HTMLSlotElement ? G.HTMLSlotElement.prototype.assignedNodes : null;
  const style = (e, pseudo) => apply(getComputedStyle, G, [e, pseudo]);

  const inside = (r, x, y) => x >= r.left && x < r.right && y >= r.top && y < r.bottom;
  // The lines of a text, from its first letter to its last (the spaces around them are not drawn, and with them the engine's
  // rectangles go on over what follows), and the box around them.
  const measured = (node) => {
    const said = data(node), first = apply(search, said, [/\S/]), range = apply(createRange, D, []);
    apply(setStart, range, [node, first]);
    apply(setEnd, range, [node, apply(trimEnd, said, []).length]);
    const lines = apply(rangeRects, range, []), box = { lines, left: Infinity, top: Infinity, right: -Infinity, bottom: -Infinity };
    for (let i = 0; i < lines.length; i++) {
      const r = lines[i];
      if (r.left < box.left) box.left = r.left;
      if (r.top < box.top) box.top = r.top;
      if (r.right > box.right) box.right = r.right;
      if (r.bottom > box.bottom) box.bottom = r.bottom;
    }
    return box;
  };
  // The texts of the element last asked for, measured once as long as it stays where it is and as it is: the engine takes a
  // third of a millisecond for one, and forty for a long one. `most`: more letters than that are not looked at.
  let known = null;
  const textsOf = (e, most) => {
    const { left, top, right, bottom } = apply(elementRect, e, []), kids = childNodes(e), count = kids.length;
    if (known && known.e === e && known.count === count && known.left === left && known.top === top && known.right === right &&
      known.bottom === bottom) return known.letters > most ? null : known;
    if (count > most) return null;
    const texts = [];
    let letters = 0;
    for (let i = 0; i < count; i++) {
      if (kind(kids[i]) !== 3) continue;
      const said = data(kids[i]);
      if (apply(search, said, [/\S/]) < 0) continue;
      letters += said.length;
      texts[texts.length] = kids[i];
    }
    known = { e, count, left, top, right, bottom, letters, texts, boxes: [] };
    return letters > most ? null : known;
  };
  const boxOf = (all, i) => (all.boxes[i] ??= measured(all.texts[i]));
  // Where the point is for the texts of an element: in a line of one (2), only in the box around the lines of one (1), or out
  // (0); undefined: there is too much of it.
  const amongLines = (e, x, y, most) => {
    const all = textsOf(e, most);
    if (!all) return undefined;
    const box = (i) => boxOf(all, i);
    // (They go down the page one after the other: the first that ends below the point, and from there on.)
    let from = 0, to = all.texts.length;
    while (from < to) {
      const middle = (from + to) >> 1;
      if (box(middle).bottom > y) to = middle; else from = middle + 1;
    }
    let around = 0;
    for (let i = from; i < all.texts.length; i++) {
      const b = box(i);
      if (b.top > y) break;
      if (!inside(b, x, y)) continue;
      for (let j = 0; j < b.lines.length; j++) if (inside(b.lines[j], x, y)) return 2;
      around = 1;
    }
    return around;
  };
  // Whether an element draws something of its own with `::before` or `::after`: it may be at the point, and no script can ask.
  const draws = (e) => {
    for (const pseudo of ['::before', '::after']) {
      const content = style(e, pseudo).content;
      if (content && content !== 'none' && content !== 'normal') return true;
    }
    return false;
  };

  // The deepest element at the point among the children of one, last first. What is out of the flow is the engine's to find: it
  // lies over the text, and would have been hit. (`left`: so many elements are looked at, and no more.)
  let left = 0;
  const among = (e, x, y, most) => {
    const slotted = assigned && e.localName === 'slot' ? apply(assigned, e, []) : null;
    if (slotted && slotted.length > 0) {
      for (let i = slotted.length - 1; i >= 0; i--) {
        const found = kind(slotted[i]) === 1 ? at(slotted[i], x, y, most) : null;
        if (found) return found;
      }
      return null;
    }
    for (let child = (e.shadowRoot || e).lastElementChild; child && left > 0; child = child.previousElementSibling) {
      const found = at(child, x, y, most);
      if (found) return found;
    }
    return null;
  };
  const at = (e, x, y, most) => {
    if (--left < 0) return null;
    // (Its place first: a style costs ten times that, and a text may have hundreds of links.)
    const there = inside(apply(elementRect, e, []), x, y), whole = e.localName === 'svg';
    const found = !whole && (e.localName === 'slot' || (e.shadowRoot || e).firstElementChild) ? among(e, x, y, most) : null;
    if (!there && !found) return null;
    const s = style(e), display = s.display;
    if (display === 'none' || s.position === 'absolute' || s.position === 'fixed') return null;
    // (What flows with the text has a box around its lines too: they are looked at one by one.)
    const flows = display === 'inline' || display === 'contents';
    if (found) return there || flows ? found : null;
    if (s.pointerEvents === 'none' || (s.visibility && s.visibility !== 'visible')) return null;
    if (!flows) return e;
    const lines = amongLines(e, x, y, most);
    if (lines !== 0) return lines === 2 ? e : null;
    // (In its box and in no line: beside the letters of a link that has room around them, when it is all on one line.)
    const last = known.texts.length - 1;
    if (last < 0) return e;
    const first = boxOf(known, 0);
    return !e.firstElementChild && first.lines.length === 1 && boxOf(known, last).bottom - first.top < 1.5 * (first.bottom - first.top) ? e : null;
  };
  const parent = (e) => { const up = parentNode(e); return up && kind(up) === 11 && up.host ? up.host : up && kind(up) === 1 ? up : null; };
  // What floats at the point, beside a block that comes after it in the tree or that is in one that does.
  const floating = (block, x, y, most) => {
    let looked = 0;
    for (let e = block; e && looked < 100 && style(e).position === 'static'; e = parent(e), looked += 5) {
      for (let before = e.previousElementSibling; before && looked < 100; before = before.previousElementSibling, looked++) {
        if (!inside(apply(elementRect, before, []), x, y)) continue;
        // (`float` itself is not among what the engine's computed style has.)
        const side = style(before).cssFloat;
        const found = side && side !== 'none' ? at(before, x, y, most) : null;
        if (found) return found;
      }
    }
    return null;
  };
  // What is at the point, where the engine says `hit`.
  const PRESS = 20000, MOVE = 4000;
  const right = (hit, x, y, most) => {
    if (!hit || kind(hit) !== 1) return hit;
    left = 500;
    const lines = amongLines(hit, x, y, most);
    // (A line of its own is there, or there is too much of it: the engine's answer, then.)
    if (lines === 2 || lines === undefined) return hit;
    let block = hit;
    for (let s = style(block).display; (s === 'inline' || s === 'contents') && parent(block); s = style(block).display) block = parent(block);
    if (lines === 0) return hit === block ? floating(block, x, y, most) || hit : hit;
    if (draws(hit)) return hit;
    return among(block, x, y, most) || floating(block, x, y, most) || block;
  };

  const COPIED = ['bubbles', 'cancelable', 'composed', 'detail', 'screenX', 'screenY', 'clientX', 'clientY', 'ctrlKey', 'shiftKey', 'altKey',
    'metaKey', 'button', 'buttons', 'relatedTarget', 'pointerId', 'width', 'height', 'pressure', 'tangentialPressure', 'tiltX', 'tiltY', 'twist',
    'pointerType', 'isPrimary'];
  // The page hears of the event where it belongs, and not where the engine put it.
  const instead = (e, target) => {
    const said = { __proto__: null, view: G };
    for (let i = 0; i < COPIED.length; i++) if (e[COPIED[i]] !== undefined) said[COPIED[i]] = e[COPIED[i]];
    apply(stopImmediatePropagation, e, []);
    const Kind = e instanceof Pointer ? Pointer : Mouse;
    return apply(dispatch, target, [new Kind(e.type, said)]);
  };
  const common = (a, b) => {
    while (a && !apply(contains, a, [b])) a = parent(a);
    return a;
  };
  // Where the button went down and up, and whether the engine was wrong about it.
  let down = null, up = null, wrong = false;
  const hear = (type, f) => apply(listen, G, [type, (e) => { if (e.isTrusted) f(e, apply(path, e, [])[0]); }, true]);
  const FIELD = 'input,textarea,select,[contenteditable]:not([contenteditable="false"])';
  for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'dblclick', 'auxclick', 'contextmenu']) {
    const pressed = type === 'pointerdown' || type === 'mousedown', released = type === 'pointerup' || type === 'mouseup';
    hear(type, (e, hit) => {
      // (A mouse event is for what its pointer event was, as in the engine.)
      const of = type === 'mousedown' ? down : type === 'mouseup' ? up : null;
      const target = of && of.hit === hit ? of.target : right(hit, e.clientX, e.clientY, PRESS);
      if (type === 'pointerdown') wrong = false;
      if (pressed) down = { hit, target };
      if (released) up = { hit, target };
      if (target === hit) return;
      if (pressed || released) wrong = true;
      if (!instead(e, target)) apply(preventDefault, e, []);
    });
  }
  hear('click', (e, hit) => {
    const target = wrong && down && up ? common(down.target, up.target) : hit;
    wrong = false;
    down = up = null;
    if (!target || target === hit) return;
    // (What the engine does of itself after a click, a label's or a link's, is the right one's to do.)
    apply(preventDefault, e, []);
    if (!instead(e, target)) return;
    const field = apply(closest, target, [FIELD]);
    if (field && !field.disabled) field.focus();
  });

  // The pointer's shape there: the engine takes it from what it hit. (A sheet of its own, and nothing of the page's is changed.)
  let sheet = null, shaped = '', over = null;
  const shape = (cursor) => {
    if (cursor === shaped) return;
    try {
      sheet ??= new G.CSSStyleSheet();
      if (!D.adoptedStyleSheets.includes(sheet)) D.adoptedStyleSheets = [...D.adoptedStyleSheets, sheet];
      sheet.replaceSync(cursor === '' ? '' : `:hover { cursor: ${cursor} !important }`);
      shaped = cursor;
    } catch { /* the engine's shape stays */ }
  };
  hear('pointermove', (e, hit) => {
    const target = e.buttons === 0 ? right(hit, e.clientX, e.clientY, MOVE) : hit;
    const elsewhere = target === hit ? null : target;
    if (elsewhere === over) return;
    over = elsewhere;
    shape('');
    if (over) shape(style(over).cursor);
  });

  // Tab: from a text field to what the page has next, in its order, when nothing of the page's took the key and the engine did
  // not move by itself.
  const focused = getter(D, 'activeElement');
  const REACHED = 'a[href],area[href],button,input,select,textarea,summary,iframe,audio[controls],video[controls],[tabindex],' +
    '[contenteditable]:not([contenteditable="false"])';
  const inUse = () => {
    let e = focused(D);
    while (e && e.shadowRoot && e.shadowRoot.activeElement) e = e.shadowRoot.activeElement;
    return e;
  };
  const isText = (e) => e.localName === 'textarea' || e.isContentEditable ||
    (e.localName === 'input' && typeof e.selectionStart === 'number' || e.localName === 'input' &&
      !/^(button|checkbox|color|file|hidden|image|radio|range|reset|submit)$/.test(e.type));
  const reached = (e, from) => {
    if (e === from) return true;
    if (e.tabIndex < 0 || apply(closest, e, [':disabled,[inert]'])) return false;
    // (Of the radio buttons of a group, the one that is chosen.)
    if (e.localName === 'input' && e.type === 'radio' && !e.checked && e.name && e.form && e.form.elements[e.name]?.value) return false;
    const r = apply(elementRect, e, []);
    return (r.width > 0 || r.height > 0) && style(e).visibility === 'visible';
  };
  const next = (from, back) => {
    const root = from.getRootNode ? from.getRootNode() : D;
    const all = apply(root === D ? D.querySelectorAll : root.querySelectorAll, root, [REACHED]), order = [];
    for (let i = 0; i < all.length; i++) if (reached(all[i], from)) order.push(all[i]);
    // (Those with a number of their own come first, by it; a sort keeps the order of equals.)
    const rank = (e) => (e.tabIndex > 0 ? e.tabIndex : Infinity);
    order.sort((a, b) => (rank(a) === rank(b) ? 0 : rank(a) - rank(b)));
    const here = order.indexOf(from);
    return here < 0 || order.length < 2 ? null : order[(here + (back ? order.length - 1 : 1)) % order.length];
  };
  const Later = G.Promise, resolve = Later.resolve, { then } = Later.prototype;
  apply(listen, G, ['keydown', (e) => {
    if (!e.isTrusted || e.key !== 'Tab' || e.ctrlKey || e.altKey || e.metaKey) return;
    const from = inUse();
    if (!from || !isText(from)) return;
    // (After every listener of the page, and before the next key.)
    const back = e.shiftKey;
    apply(then, apply(resolve, Later, []), [() => {
      if (e.defaultPrevented || inUse() !== from) return;
      const to = next(from, back);
      if (!to) return;
      to.focus();
      if (to.localName === 'input' && isText(to)) to.select();
    }]);
  }, true]);
})();
