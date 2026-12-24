// The visitor's pointer, fingers, wheel, keys, text and clipboard, given to the documents under them. `find(x, y)` says which one
// is at a point of the window, and where in it: { page, x, y }, or null. A scene that shows a document on something in space
// gives its own `find`; surface.js gives the one of a flat canvas.

/** The keys that type nothing, as the engine numbers them (GLFW's codes). */
const KEYS = {
  Escape: 256, Enter: 257, Tab: 258, Backspace: 259, Insert: 260, Delete: 261, ArrowRight: 262, ArrowLeft: 263, ArrowDown: 264, ArrowUp: 265,
  PageUp: 266, PageDown: 267, Home: 268, End: 269,
};
const BUTTONS = [0, 2, 1];                       // the DOM's left, middle, right: the engine's
const SHIFT = 1, CONTROL = 2, ALT = 4, COMMAND = 8;
const mods = e => (e.shiftKey ? SHIFT : 0) | (e.ctrlKey ? CONTROL : 0) | (e.altKey ? ALT : 0) | (e.metaKey ? COMMAND : 0);

export class Input {
  /** `element` hears everything: a canvas, or what covers it. */
  constructor(element, find) {
    Object.assign(this, { element, find, over: null, keys: null, held: null, finger: null, wheeled: 0 });
    element.tabIndex = 0;
    element.style.touchAction = 'none';
    // What is typed comes through a field nobody sees: accents, Chinese, dictation, a phone's keyboard.
    this.field = document.createElement('textarea');
    Object.assign(this.field, { autocapitalize: 'off', autocomplete: 'off', spellcheck: false, tabIndex: -1 });
    this.field.setAttribute('aria-hidden', 'true');
    this.field.style.cssText = 'position:fixed;width:1px;height:1em;padding:0;border:0;opacity:0;resize:none;pointer-events:none;font-size:16px';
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
      on(target, 'copy cut', this.copy);
    }
    on(this.field, 'input', e => { if (!e.isComposing) this.type(); });
    on(this.field, 'compositionend', this.type);
  }
  end() {
    this.stop.abort();
    this.field.remove();
  }

  // ---- The document that has the keys ----
  /** Gives it the keys; it says when it edits a text, and what it copies. */
  give(page) {
    if (this.keys === page) return;
    this.told?.forEach(stop => stop());
    this.keys = page;
    this.told = page && [page.on('editing', () => this.holds && this.hold()), page.on('copy', ({ text }) => navigator.clipboard?.writeText(text).catch(() => {}))];
  }
  /** Whether the visitor is in it already: the keys are never taken from the rest of the page. */
  get holds() { return document.activeElement === this.element || document.activeElement === this.field; }
  hold() { (this.keys?.editing ? this.field : this.element).focus({ preventScroll: true }); }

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
    Object.assign(this.field.style, { left: e.clientX + 'px', top: e.clientY + 'px' });
    this.hold();
    if (e.pointerType === 'touch') { this.touch(e, at); return; }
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
    this.finger = { id: e.pointerId, at, x: e.clientX, y: e.clientY, from: [e.clientX, e.clientY], moved: false, speed: [0, 0], time: e.timeStamp };
  }
  drag(e) {
    const f = this.finger;
    if (f?.id !== e.pointerId) return;
    f.moved ||= Math.hypot(e.clientX - f.from[0], e.clientY - f.from[1]) > 8;
    if (!f.moved) return;
    const dx = f.x - e.clientX, dy = f.y - e.clientY, dt = Math.max(1, e.timeStamp - f.time);
    f.at.page.scroll(f.at.x, f.at.y, dx, dy);
    Object.assign(f, { x: e.clientX, y: e.clientY, time: e.timeStamp, speed: [0.6 * f.speed[0] + 0.4 * dx / dt, 0.6 * f.speed[1] + 0.4 * dy / dt] });
  }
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
      f.at.page.scroll(f.at.x, f.at.y, vx * dt, vy * dt);
      [vx, vy] = [vx * slower, vy * slower];
      if (Math.hypot(vx, vy) > 0.02) this.glide = requestAnimationFrame(step);
      else this.settle(f.at);
    };
    this.glide = requestAnimationFrame(step);
  }

  // ---- The wheel ----
  wheel(e) {
    const at = this.find(e.clientX, e.clientY);
    if (!at) return;
    const { page } = at, end = e.deltaY < 0 ? page.y <= 0 : page.y >= page.max;
    // At its end the page around goes on, unless the same gesture was moving this one.
    if (end && !e.ctrlKey && e.timeStamp - this.wheeled > 400 && !e.deltaX) return;
    if (!end) this.wheeled = e.timeStamp;
    e.preventDefault();
    if (e.ctrlKey) return page.magnify(Math.min(4, Math.max(0.4, page.zoom * Math.exp(-e.deltaY * (e.deltaMode ? 0.1 : 0.01)))));
    if (e.deltaMode === 1) return page.notches(at.x, at.y, -e.deltaY / 3, mods(e));
    const unit = e.deltaMode === 2 ? this.element.clientHeight : 1;
    page.scroll(at.x, at.y, e.deltaX * unit, e.deltaY * unit);
    clearTimeout(this.rest);
    this.rest = setTimeout(() => this.settle(at), 80);
  }
  /** The fingers are gone: a page pulled past its end comes back. */
  settle(at) { at.page.scroll(at.x, at.y, 0, 0, 5); }

  // ---- The keys ----
  press(e) {
    if (!this.keys || e.isComposing || e.defaultPrevented) return;
    const command = e.metaKey || e.ctrlKey, typing = e.target === this.field;
    const key = KEYS[e.key] || (command && /^[a-z0-9=+-]$/i.test(e.key) ? e.key.toUpperCase().charCodeAt(0) : e.key === ' ' && !typing ? 32 : 0);
    // The clipboard has its own events, and these the visitor's browser keeps.
    if (!key || command && /^[cvxrtnwlqm]$/i.test(e.key)) return;
    this.keys.key(key, e.repeat ? 2 : 1, mods(e) | (command ? COMMAND : 0));
    e.preventDefault();
  }
  release(e) {
    const key = KEYS[e.key];
    if (key) this.keys?.key(key, 0, mods(e));
  }
  type() {
    if (this.field.value) this.keys?.text(this.field.value);
    this.field.value = '';
  }
  paste(e) {
    const text = e.clipboardData?.getData('text/plain');
    if (!text || !this.keys) return;
    e.preventDefault();
    this.keys.paste(text);
  }
  copy(e) {
    e.preventDefault();
    this.keys?.key(e.type === 'cut' ? 88 : 67, 1, COMMAND);
  }
}
