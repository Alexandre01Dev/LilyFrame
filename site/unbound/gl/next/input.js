// The visitor's pointer, fingers, wheel, keys, text and clipboard, given to the documents under them. A scene that shows a document on
// something in space gives its own `find` and `place`; surface.js gives those of a flat canvas.

/** The keys that type nothing, as the engine numbers them (GLFW's codes). */
const KEYS = {
  Escape: 256, Enter: 257, Tab: 258, Backspace: 259, Insert: 260, Delete: 261, ArrowRight: 262, ArrowLeft: 263, ArrowDown: 264, ArrowUp: 265,
  PageUp: 266, PageDown: 267, Home: 268, End: 269,
};
const BUTTONS = [0, 2, 1];                       // the DOM's left, middle, right: the engine's
const MAC = /^(Mac|iP)/.test(navigator.platform);
const mods = e => (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);

export class Input {
  /** `element` hears everything: a canvas, or what covers it. `find(x, y, held)`: the document at a point of the window, and where in it
   *  ({ page, x, y }, or null); `held`: the one that keeps the pointer from its press. `place(page, x, y)`: the way back ([x, y]). */
  constructor(element, find, place) {
    Object.assign(this, { element, find, place, over: null, keys: null, held: null, finger: null, wheeled: { time: -1000 } });
    element.tabIndex = 0;
    element.style.touchAction = 'none';
    // What is typed comes through a field nobody sees: accents, Chinese, dictation, a phone's keyboard.
    this.field = document.createElement('textarea');
    Object.assign(this.field, { autocapitalize: 'off', autocomplete: 'off', spellcheck: false, tabIndex: -1 });
    this.field.setAttribute('aria-hidden', 'true');
    this.field.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1em;padding:0;border:0;opacity:0;resize:none;pointer-events:none;font-size:16px';
    element.after(this.field);
    this.stop = new AbortController();
    const on = (target, names, then, options) => names.split(' ').forEach(name => target.addEventListener(name, then.bind(this), { signal: this.stop.signal, ...options }));
    on(element, 'pointerdown', this.down);
    on(element, 'pointermove', this.move);
    on(element, 'pointerup pointercancel', this.up);
    on(element, 'pointerleave', this.away);
    on(element, 'contextmenu', e => e.preventDefault());
    on(element, 'wheel', this.wheel, { passive: false });
    for (const target of [element, this.field]) {
      on(target, 'keydown', this.press);
      on(target, 'keyup', this.release);
      on(target, 'paste', this.paste);
      on(target, 'focus', () => this.keys?.keys(true));
      on(target, 'blur', this.left);
    }
    on(this.field, 'input', e => { if (!e.isComposing) this.type(); });
    on(this.field, 'compositionupdate', e => this.keys?.compose(e.data, false));
    on(this.field, 'compositionend', this.composed);
  }
  end() {
    this.stop.abort();
    this.field.remove();
  }

  // ---- The document that has the keys ----
  /** Gives it the keys; it says when it edits a text, where its caret is, and what it copies. */
  give(page) {
    if (this.keys === page) return;
    this.told?.forEach(stop => stop());
    if (this.holds) this.keys?.keys(false), page?.keys(true);
    this.keys = page;
    this.told = page && [
      page.on('editing', () => this.holds && this.hold()),
      page.on('caret', caret => caret && this.follow(page, caret)),
      page.on('copy', ({ text }) => navigator.clipboard?.writeText(text).catch(() => {})),
    ];
  }
  /** Whether the visitor is in it already: the keys are never taken from the rest of the page. */
  get holds() { return document.activeElement === this.element || document.activeElement === this.field; }
  hold() { (this.keys?.editing ? this.field : this.element).focus({ preventScroll: true }); }
  /** What an input method shows goes beside the caret. */
  follow(page, [x, y, , height]) {
    const [left, top] = this.place(page, x, y);
    Object.assign(this.field.style, { left: left + 'px', top: top + 'px', height: height + 'px' });
  }
  left({ relatedTarget }) {
    if (relatedTarget === this.element || relatedTarget === this.field) return;
    this.entered = false;
    this.keys?.keys(false);
  }

  // ---- The pointer ----
  look(page) {
    if (this.over === page) return;
    this.over?.leave();
    this.seen?.();
    this.over = page;
    this.element.style.cursor = page ? page.cursor : '';
    this.seen = page?.on('cursor', cursor => { this.element.style.cursor = cursor; });
  }
  down(e) {
    const at = this.find(e.clientX, e.clientY);
    if (!at || e.button > 2) return;
    this.give(at.page);
    this.hold();
    this.entered = true;
    if (e.pointerType === 'touch') return this.touch(e, at);
    e.preventDefault();
    this.element.setPointerCapture(e.pointerId);
    this.held = at.page;
    at.page.pointer(1, at.x, at.y, BUTTONS[e.button], mods(e));
  }
  move(e) {
    if (e.pointerType === 'touch') return this.drag(e);
    const at = this.find(e.clientX, e.clientY, this.held);
    this.look(at?.page || null);
    at?.page.pointer(0, at.x, at.y, 0, mods(e));
  }
  up(e) {
    if (e.pointerType === 'touch') return this.lift(e);
    const at = this.find(e.clientX, e.clientY, this.held);
    this.held = null;
    if (at && e.button <= 2) at.page.pointer(2, at.x, at.y, BUTTONS[Math.max(0, e.button)], mods(e));
  }
  away() { if (!this.held) this.look(null); }

  // ---- A finger: a tap is a click, a slide scrolls and goes on by itself ----
  touch(e, at) {
    cancelAnimationFrame(this.glide);
    this.finger = { id: e.pointerId, at, x: e.clientX, y: e.clientY, moved: false, outside: false, speed: [0, 0], time: e.timeStamp };
  }
  drag(e) {
    const f = this.finger;
    if (f?.id !== e.pointerId) return;
    const dx = f.x - e.clientX, dy = f.y - e.clientY, dt = Math.max(1, e.timeStamp - f.time);
    if (!f.moved && Math.hypot(dx, dy) <= 8) return;
    // Where the document cannot go, the page around it does.
    if (!f.moved) f.outside = Math.abs(dy) > Math.abs(dx) && !(f.at.page.room & (dy < 0 ? 1 : 2));
    f.moved = true;
    this.slide(f, dx, dy);
    Object.assign(f, { x: e.clientX, y: e.clientY, time: e.timeStamp, speed: [0.6 * f.speed[0] + 0.4 * dx / dt, 0.6 * f.speed[1] + 0.4 * dy / dt] });
  }
  slide({ outside, at }, dx, dy) { outside ? scrollBy({ top: dy, behavior: 'instant' }) : at.page.scroll(at.x, at.y, dx, dy); }
  lift(e) {
    const f = this.finger;
    if (f?.id !== e.pointerId) return;
    this.finger = null;
    if (e.type === 'pointercancel') return;
    if (!f.moved) { for (const what of [0, 1, 2]) f.at.page.pointer(what, f.at.x, f.at.y); return; }
    let [vx, vy] = e.timeStamp - f.time > 60 ? [0, 0] : f.speed, last = performance.now();
    const step = now => {
      const dt = now - last, slower = Math.exp(-dt / 325);
      last = now;
      this.slide(f, vx * dt, vy * dt);
      [vx, vy] = [vx * slower, vy * slower];
      if (Math.hypot(vx, vy) > 0.02) this.glide = requestAnimationFrame(step);
    };
    this.glide = requestAnimationFrame(step);
  }

  // ---- The wheel ----
  wheel(e) {
    const at = this.find(e.clientX, e.clientY);
    if (!at) return;
    const { page } = at, last = this.wheeled, lasting = e.timeStamp - last.time < 100;
    if (e.ctrlKey) {
      e.preventDefault();
      return page.magnify(Math.min(4, Math.max(0.4, page.zoom * Math.exp(-e.deltaY * (e.deltaMode ? 0.1 : 0.01)))));
    }
    // Where nothing more can scroll, the page around goes on, unless the same gesture was moving this one.
    const room = (e.deltaY < 0 ? page.room & 1 : e.deltaY > 0 ? page.room & 2 : 0) || (e.deltaX < 0 ? page.room & 4 : e.deltaX > 0 ? page.room & 8 : 0);
    if (!room && e.timeStamp - last.time > 400) return;
    e.preventDefault();
    // A wheel with notches, which the engine animates, or fingers, whose pixels it takes as they are.
    const notched = lasting ? last.notched : e.deltaMode === 1 || Math.abs(e.deltaY) >= 100 && Number.isInteger(e.deltaY) && e.wheelDeltaY % 120 === 0;
    this.wheeled = { time: e.timeStamp, notched };
    if (notched) return page.notches(at.x, at.y, e.deltaMode === 1 ? -e.deltaY / 3 : e.wheelDeltaY / 120, mods(e));
    const unit = e.deltaMode === 2 ? this.element.clientHeight : 1;
    page.scroll(at.x, at.y, e.deltaX * unit, e.deltaY * unit);
  }

  // ---- The keys ----
  press(e) {
    if (!this.keys || e.isComposing || e.defaultPrevented || e.key === 'Tab' && !this.entered) return;
    const command = MAC ? e.metaKey : e.ctrlKey, letter = command && /^[a-z]$/i.test(e.key) ? e.key.toLowerCase() : '';
    const typing = this.keys.editing, code = KEYS[e.key] || (letter ? letter.toUpperCase().charCodeAt(0) : e.key === ' ' && !typing ? 32 : 0);
    // (A paste has its own event; the others, but these, the visitor's browser keeps.)
    const theirs = letter ? !'acxzyk'.includes(letter) : command && !KEYS[e.key];
    this.keys.key(theirs ? 0 : code, e.repeat ? 2 : 1, mods(e), e.key, e.code);
    if (code && !theirs) e.preventDefault();
  }
  release(e) { this.keys?.key(KEYS[e.key] || 0, 0, mods(e), e.key, e.code); }
  type() {
    if (this.field.value) this.keys?.text(this.field.value);
    this.field.value = '';
  }
  composed(e) {
    this.keys?.compose(e.data);
    this.field.value = '';
  }
  paste(e) {
    const text = e.clipboardData?.getData('text/plain');
    if (!text || !this.keys) return;
    e.preventDefault();
    this.keys.paste(text);
  }
}
