// What the visitor does in a page that has a program. The program hears it first, as the DOM names it, and may take the engine's part
// (INTERFACE.md, 6); what the engine did then is told to it in its order.

const BUTTONS = [0, 2, 1];                       // the engine's left, right, middle: the DOM's
const held = mods => ({ shiftKey: !!(mods & 1), ctrlKey: !!(mods & 2), altKey: !!(mods & 4), metaKey: !!(mods & 8) });

export class Visitor {
  constructor(instance, world) {
    Object.assign(this, { instance, world, target: 0, press: null, menu: null, count: 0, buttons: 0, focus: 0, refused: false, composing: false, scrolled: new Map() });
  }

  /** Tells the program, then gives the engine what it changed; true when it took the engine's part. */
  tell(type, e, mods = 0) {
    const taken = !!this.world.event?.(type, { ...e, ...held(mods) });
    this.flush();
    return taken;
  }
  flush() {
    const records = this.world.flush?.();
    if (records?.length) this.instance.apply(records);
  }
  at(x, y) {
    this.flush();                                // (what a timer changed since the last picture)
    return this.target = this.instance.question(`at ${x} ${y}`) || 0;
  }

  // ---- The pointer ----
  move(x, y, mods) {
    this.tell('pointermove', { target: this.at(x, y), x, y, button: 0, buttons: this.buttons, detail: 0, pointerType: 'mouse' }, mods);
    this.instance.api.pointer(0, x, y, 0, 0, mods);
  }
  down(x, y, button, mods) {
    const { api } = this.instance, target = this.at(x, y), now = performance.now(), last = this.press;
    this.count = last && now - last.time < 500 && Math.hypot(x - last.x, y - last.y) < 5 && last.button === button ? this.count + 1 : 1;
    this.press = { target, x, y, button, time: now };
    this.buttons |= [1, 2, 4][button];
    const e = { target, x, y, button: BUTTONS[button], buttons: this.buttons, detail: this.count, pointerType: 'mouse' };
    if (this.tell('pointerdown', e, mods)) api.taken(1, x, y); else api.pointer(1, x, y, button, 0, mods);
    if (button === 1) this.menu = [e, mods];
  }
  up(x, y, button, mods) {
    const { api } = this.instance, target = this.at(x, y);
    this.buttons &= ~[1, 2, 4][button];
    const e = { target, x, y, button: BUTTONS[button], buttons: this.buttons, detail: this.count, pointerType: 'mouse' };
    this.tell('pointerup', e, mods);
    e.target = this.press ? api.around(this.press.target, target) : 0;
    if (e.target) {
      this.tell(button ? 'auxclick' : 'click', e, mods);
      if (!button && this.count === 2) this.tell('dblclick', e, mods);
    }
    api.taken(0, x, y);
  }
  leave() {
    this.target = 0;
    this.tell('pointerleave', { target: 0, x: -1, y: -1, buttons: 0 });
    this.instance.api.leave();
  }
  /** True when the program keeps the wheel for itself. */
  wheel(x, y, deltaX, deltaY, mods) { return this.tell('wheel', { target: this.at(x, y), x, y, deltaX, deltaY }, mods); }

  // ---- The keys ----
  /** True when the program took it: neither the key nor the text it types goes to the engine. */
  key({ name, code, action, mods }) {
    const taken = this.tell(action ? 'keydown' : 'keyup', { target: this.focus, key: name, code, repeat: action === 2, isComposing: this.composing }, mods);
    if (action) this.refused = taken;
    return taken;
  }
  /** True when a text must not be typed. */
  text(data, inputType) { return this.refused || this.tell('beforeinput', { target: this.focus, data, inputType }); }
  /** A text being composed, or done. */
  compose(data, done) {
    if (!this.composing) this.tell('compositionstart', { target: this.focus, data: '' });
    this.composing = !done;
    this.tell(done ? 'compositionend' : 'compositionupdate', { target: this.focus, data });
  }

  // ---- What the engine did ----
  /** The events of `state`; once a picture was made (`drawn`), what came under the pointer without a move, then the boxes that scrolled since
   *  the last one; then the keys gone from one element to another, and the menu a press asked for: it comes after the keys. */
  hear(events, { target, focus, ring }, [x, y], drawn) {
    for (const { kind, ...e } of events) if (kind === 'scroll') this.scrolled.set(e.target, e); else this.tell(kind, e);
    if (drawn && x >= 0 && target !== this.target) {
      this.target = target;
      this.tell('pointermove', { target, x, y, button: 0, buttons: this.buttons, detail: 0, pointerType: 'mouse', still: true });
    }
    if (drawn) {
      const scrolled = [...this.scrolled.values()];
      this.scrolled.clear();
      for (const e of scrolled) this.tell('scroll', e);
    }
    const before = this.focus, { menu } = this;
    this.focus = focus;
    if (before && before !== focus) this.tell('blur', { target: before, relatedTarget: focus });
    if (focus && before !== focus) this.tell('focus', { target: focus, relatedTarget: before, ring });
    this.menu = null;
    if (menu) this.tell('contextmenu', ...menu);
  }
}
