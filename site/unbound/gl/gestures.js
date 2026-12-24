// What the user did, as the engine says it, becomes the events a browser makes of it, in a browser's order, and what they do when
// no listener refuses them. `hear` answers true when the engine must do nothing more (INTERFACE.md, 6).
import * as kinds from './events.js';
import { isOff } from './elements.js';

const { PointerEvent, MouseEvent, WheelEvent, KeyboardEvent, InputEvent, CompositionEvent, Event, TransitionEvent, AnimationEvent } = kinds;
const FAMILY = { bubbles: true, cancelable: true, composed: true };

export class Gestures {
  constructor(doc, view) { Object.assign(this, { doc, view }); }

  hear(type, e = {}) { return !!this[type]?.(e); }

  /** One event by its class; true when a listener refused it. A field that is off hears nothing of the mouse. */
  tell(Kind, type, target, e, more) {
    if (/^(mouse(down|up)|click|dblclick|auxclick)$/.test(type) && target.closest?.('button, input, select, textarea') && isOff(target.closest('button, input, select, textarea'))) return false;
    const { x = 0, y = 0, target: _, ...said } = e;
    const event = new Kind(type, { ...FAMILY, view: this.view.$as, clientX: x, clientY: y, screenX: x, screenY: y, ...said, ...more });
    event.isTrusted = true;
    return !target.dispatchEvent(event);
  }
  at(e) { return this.doc.$node(e.target) || this.doc.documentElement; }
  get field() { return this.doc.$focused || this.doc.body; }

  // ---- The pointer ----
  /** From one element to another: out of the first, into the second, for the pointer then for the mouse. */
  cross(to, e) {
    const from = this.doc.$hovered;
    if (from === to) return;
    this.doc.$hovered = to;
    const line = element => { const all = []; for (let at = element; at; at = at.parentElement) all.push(at); return all; };
    const left = from?.isConnected ? line(from).filter(one => !one.contains(to)) : [], entered = line(to).filter(one => !one.contains(from)).reverse();
    const still = { bubbles: false, cancelable: false };
    for (const [Kind, name] of [[PointerEvent, 'pointer'], [MouseEvent, 'mouse']]) {
      if (from?.isConnected) this.tell(Kind, name + 'out', from, e, { relatedTarget: to });
      for (const one of left) this.tell(Kind, name + 'leave', one, e, { relatedTarget: to, ...still });
      if (to) this.tell(Kind, name + 'over', to, e, { relatedTarget: from });
      for (const one of entered) this.tell(Kind, name + 'enter', one, e, { relatedTarget: from, ...still });
    }
  }
  pointermove({ still, ...e }) {
    const target = this.at(e);
    this.cross(target, e);
    if (still) return;                                                    // the page moved under it, not the pointer
    this.tell(PointerEvent, 'pointermove', target, e, { button: -1 });
    this.tell(MouseEvent, 'mousemove', target, e);
  }
  pointerleave(e) { this.cross(null, e); }
  pointerdown(e) {
    const target = this.at(e);
    this.cross(target, e);
    this.doc.$pressed = target;
    this.doc.$byPointer = true;
    this.quiet = this.tell(PointerEvent, 'pointerdown', target, e, { detail: 0, pressure: .5 });
    return !this.quiet && this.tell(MouseEvent, 'mousedown', target, e);
  }
  pointerup(e) {
    const target = this.at(e);
    this.cross(target, e);
    this.tell(PointerEvent, 'pointerup', target, e, { detail: 0 });
    if (!this.quiet) this.tell(MouseEvent, 'mouseup', target, e);
    this.doc.$pressed = null;
  }
  click(e) { this.tell(PointerEvent, 'click', this.at(e), e); return true; }
  dblclick(e) { this.tell(MouseEvent, 'dblclick', this.at(e), e); }
  auxclick(e) { return this.tell(PointerEvent, 'auxclick', this.at(e), e); }
  contextmenu(e) { return this.tell(PointerEvent, 'contextmenu', this.at(e), e); }
  wheel(e) { return this.tell(WheelEvent, 'wheel', this.at(e), e); }

  // ---- The keyboard ----
  keydown(e) {
    this.doc.$byPointer = false;
    const target = this.field, code = keyCode(e);
    if (this.tell(KeyboardEvent, 'keydown', target, e, { keyCode: code, which: code })) return true;
    const types = e.key.length === 1 || e.key === 'Enter', held = e.ctrlKey || e.metaKey;
    if (types && !held && this.tell(KeyboardEvent, 'keypress', target, e, { keyCode: e.key === 'Enter' ? 13 : e.key.charCodeAt(0) })) return true;
    if (e.key === 'Escape') return this.escape();
    if (e.key === 'Enter' && target.localName !== 'textarea') return this.enter(target);
    const edits = target.$keepsValue && EDITS[e.key];
    return edits ? this.beforeinput({ inputType: edits }) : false;
  }
  keyup(e) {
    const target = this.field, code = keyCode(e), refused = this.tell(KeyboardEvent, 'keyup', target, e, { keyCode: code, which: code });
    if (e.key !== ' ' || refused || !target.matches('button, summary, input[type=checkbox], input[type=radio], input[type=submit], input[type=reset], input[type=button]')) return refused;
    this.press(target);
    return true;
  }
  /** Enter presses a button or a link; in a one-line field it says the change, then sends the form. */
  enter(target) {
    if (target.matches('button, summary, a[href], input[type=submit], input[type=reset], input[type=button]')) return this.press(target);
    if (target.localName !== 'input') return false;
    this.changed(target);
    const form = target.form, button = form?.elements.find(one => one.type === 'submit');
    if (button) button.click(); else if (form?.elements.filter(one => one.localName === 'input').length === 1) form.requestSubmit();
    return true;
  }
  escape() {
    const open = this.doc.querySelectorAll('dialog[open]').findLast(one => one.$modal);
    open?.requestClose();
    return !!open;
  }
  press(target) { this.tell(PointerEvent, 'click', target, { detail: 0, pointerId: -1, pointerType: '' }); return true; }

  // ---- Fields ----
  beforeinput({ data = null, inputType }) {
    this.typing = { data, inputType };
    return this.tell(InputEvent, 'beforeinput', this.field, this.typing);
  }
  /** The engine typed already: the field knows its new value, then the listeners. */
  input({ target, value }) {
    const field = this.at({ target });
    field.$typed?.(value);
    this.tell(InputEvent, 'input', field, {}, { cancelable: false, ...this.typing });
  }
  change(e) {
    const field = this.at(e);
    if (e.value !== undefined) field.$typed?.(e.value);
    field.$edited = true;
    this.changed(field);
  }
  changed(field) {
    if (!field.$edited) return;
    field.$edited = false;
    this.tell(Event, 'change', field, {}, { cancelable: false, composed: false });
  }
  compositionstart(e) { this.tell(CompositionEvent, 'compositionstart', this.field, e); }
  compositionupdate(e) { this.tell(CompositionEvent, 'compositionupdate', this.field, e); }
  compositionend(e) { this.tell(CompositionEvent, 'compositionend', this.field, e); }
  /** The keyboard comes to this document or goes to another: the element that has it is told, and keeps its place. */
  keys({ on }) {
    if (on === this.doc.$awake) return;
    this.doc.$awake = on;
    this.doc.$told(on, this.view);
  }
  focus(e) { this.doc.$focus(this.doc.$node(e.target), { told: true, any: true, ring: e.ring }); }
  blur(e) { if (!e.relatedTarget) this.doc.$focus(null, { told: true }); }

  // ---- What the engine did by itself ----
  scroll(e) {
    const target = this.doc.$node(e.target) || this.doc, bubbles = target === this.doc;
    for (const type of ['scroll', 'scrollend']) this.tell(Event, type, target, {}, { bubbles, cancelable: false, composed: false });
  }
  resize() { this.view.$resized(); }
  ended(type, { target, name, elapsed }) {
    const Kind = type.startsWith('transition') ? TransitionEvent : AnimationEvent;
    this.tell(Kind, type, this.at({ target }), {}, { cancelable: false, composed: false, propertyName: name, animationName: name, elapsedTime: elapsed });
  }
}
for (const type of ['transitionrun', 'transitionstart', 'transitionend', 'transitioncancel', 'animationstart', 'animationend', 'animationiteration', 'animationcancel']) {
  Gestures.prototype[type] = function (e) { this.ended(type, e); };
}

const EDITS = { Backspace: 'deleteContentBackward', Delete: 'deleteContentForward', Enter: 'insertLineBreak' };
const CODES = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Delete: 46, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Home: 36, End: 35, PageUp: 33, PageDown: 34, ' ': 32, Shift: 16, Control: 17, Alt: 18, Meta: 91 };
const keyCode = ({ key }) => CODES[key] || (/^[a-z0-9]$/i.test(key) ? key.toUpperCase().charCodeAt(0) : 0);
