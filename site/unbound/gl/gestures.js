// What the user did, as the engine says it, becomes the events a browser makes of it, in a browser's order, and what they do when
// no listener refuses them. `hear` answers true when the engine must do nothing more (INTERFACE.md, 6).
import * as kinds from './events.js';
import { Element } from './dom.js';
import { isOff, stops } from './elements.js';
import { Choices } from './choices.js';

const { PointerEvent, MouseEvent, WheelEvent, KeyboardEvent, InputEvent, CompositionEvent, Event, TransitionEvent, AnimationEvent } = kinds;
const FAMILY = { bubbles: true, cancelable: true, composed: true };
/** An element and all those around it. */
const line = element => { const all = []; for (let at = element; at; at = at.$around) all.push(at); return all; };

export class Gestures {
  constructor(doc, view) {
    Object.assign(this, { doc, view });
    this.choices = new Choices(doc, (field, type) => this.tell(Event, type, field, {}, { cancelable: false, composed: type === 'input' }));
  }
  /** (An open list takes what is meant for it; a closed one opens when nobody refused the press.) */
  hear(type, e = {}) { return this.choices.hear(type, e) || !!this[type]?.(e) || this.choices.begin(type, e); }

  /** One event by its class; true when a listener refused it. A field that is off hears nothing of the mouse. */
  tell(Kind, type, target, e, more) {
    if (/^(mouse(down|up)|click|dblclick|auxclick)$/.test(type) && target.closest?.('button, input, select, textarea') && isOff(target.closest('button, input, select, textarea'))) return false;
    const { x = 0, y = 0, target: _, ...said } = e;
    const event = new Kind(type, { ...FAMILY, view: this.view.$as, clientX: x, clientY: y, screenX: x, screenY: y, ...said, ...more });
    event.isTrusted = true;
    return !target.dispatchEvent(event);
  }
  named(number) { return this.doc.$node(number) || this.doc.documentElement; }
  /** Where the pointer's events are said: to the element that captured it, else to the one under it, a shape when that is an <svg>. */
  at(e) {
    const under = this.named(e.target);
    return this.doc.$captured || under.$shape?.(e.x, e.y) || under;
  }
  get field() { return this.doc.$focused || this.doc.body; }

  // ---- The pointer ----
  /** From one element to another: out of the first, into the second, for the pointer then for the mouse. */
  cross(to, e) {
    const from = this.doc.$hovered;
    this.doc.$behind = !!to?.$modal && !within(to.getBoundingClientRect(), e);
    if (from === to) return;
    this.doc.$hovered = to;
    const out = line(from?.isConnected ? from : null), into = line(to), left = out.filter(one => !into.includes(one)), entered = into.filter(one => !out.includes(one)).reverse();
    const still = { bubbles: false, cancelable: false };
    for (const [Kind, name] of [[PointerEvent, 'pointer'], [MouseEvent, 'mouse']]) {
      if (from?.isConnected) this.tell(Kind, name + 'out', from, e, { relatedTarget: to });
      for (const one of left) this.tell(Kind, name + 'leave', one, e, { relatedTarget: to, ...still });
      if (to) this.tell(Kind, name + 'over', to, e, { relatedTarget: from });
      for (const one of entered) this.tell(Kind, name + 'enter', one, e, { relatedTarget: from, ...still });
    }
  }
  /** An element took the pointer, or gave it back. */
  captures(e) {
    const { $captured: taken } = this.doc, before = this.captor;
    if (taken === before) return;
    this.captor = taken;
    if (before) this.tell(PointerEvent, 'lostpointercapture', before, e, { cancelable: false });
    if (taken) this.tell(PointerEvent, 'gotpointercapture', taken, e, { cancelable: false });
  }
  /** The mouse's event follows the pointer's, on what was around its target if a listener took that one away (`$leaving`). */
  mouse(type, e) { return !!this.doc.$under && this.tell(MouseEvent, type, this.doc.$under, e); }
  pointermove({ still, ...e }) {
    this.captures(e);
    const target = this.doc.$under = this.at(e);
    this.cross(target, e);
    if (still) return;                                                    // the page moved under it, not the pointer
    this.tell(PointerEvent, 'pointermove', target, e, { button: -1 });
    this.mouse('mousemove', e);
  }
  pointerleave(e) { this.cross(null, e); }
  pointerdown(e) {
    const target = this.doc.$under = this.at(e);
    this.cross(target, e);
    this.doc.$pressed = this.doc.$clicked = this.doc.$from = target;
    this.doc.$byPointer = true;
    this.quiet = this.tell(PointerEvent, 'pointerdown', target, e, { detail: 0, pressure: .5 });
    return !this.quiet && this.mouse('mousedown', e);
  }
  pointerup(e) {
    this.captures(e);
    const target = this.doc.$under = this.at(e);
    this.cross(target, e);
    this.tell(PointerEvent, 'pointerup', target, e, { detail: 0 });
    this.held = this.doc.$captured && { by: target, over: e };
    this.doc.$captured = null;
    this.captures(e);
    if (!this.quiet) this.mouse('mouseup', e);
    this.doc.$pressed = null;
  }
  /** On what holds both the element pressed and the one where it was let go; what had the pointer gives it back after. None when the one
   *  pressed left its place meanwhile. (A slider first says it changed.) */
  click(e) {
    const from = this.doc.$clicked;
    let target = this.held?.by || this.at(e);
    if (from?.type === 'range' && from.$turned()) this.tell(Event, 'change', from, {}, { cancelable: false, composed: false });
    while (from && !target.contains(from)) target = target.$around;
    if (from) this.tell(PointerEvent, 'click', target, e);
    if (this.held) this.cross(this.at(this.held.over), e);
    return true;
  }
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
    if (target.type === 'radio' && WAYS[e.key]) return this.choose(target, WAYS[e.key]);
    if (e.key === 'Escape') return this.escape();
    if (e.key === 'Tab') return !held && !e.altKey && this.goesOn(e.shiftKey);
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
    if (target.$turned?.()) this.tell(Event, 'change', target, {}, { cancelable: false, composed: false });
    const form = target.form, button = form?.elements.find(one => one.type === 'submit');
    if (button) button.click(); else if (form?.elements.filter(one => one.localName === 'input').length === 1) form.requestSubmit();
    return true;
  }
  /** The arrows go from one to the next in a group where one is chosen. */
  choose(radio, way) {
    const all = radio.$group.filter(one => !isOff(one)), next = all[(all.indexOf(radio) + way + all.length) % all.length];
    this.doc.$focus(next);
    return this.press(next);
  }
  /** Tab: the next place where the keys can go, from the one that has them, or had them last, was pressed, or was reached by a link. After the
   *  last one, the first again; in a modal dialog, never out of it. */
  goesOn(back) {
    const { doc, doc: { $focused, $dialog } } = this, from = $focused || doc.$from, all = [];
    doc.$walk($dialog || doc, one => { if (one === from || one.nodeType === 1 && stops(one, $focused) && !doc.$inert(one)) all.push(one); });
    if (back) all.reverse();
    const at = all.indexOf(from), shown = one => one !== from && one.checkVisibility() && doc.$ask(`style ${one.$n} visibility`) === 'visible';
    const next = all.slice(at + 1).find(shown) || all.slice(0, at + 1).find(shown);
    if (!next) return !!$dialog;
    doc.$focus(next, { ring: true });
    if (next.localName === 'input' && next.$keepsValue) next.$select(0, next.value.length);
    return true;
  }
  /** (The engine, which would let go of the keys, hears of it only for what it opens itself.) */
  escape() {
    const open = this.doc.$dialog;
    open?.requestClose('');
    return !!open || !this.field.matches('select, input[type=date], input[type=time], input[type=datetime-local], input[type=month], input[type=week]');
  }
  press(target) { this.tell(PointerEvent, 'click', target, { detail: 0, pointerId: -1, pointerType: '' }); return true; }

  // ---- Fields ----
  beforeinput({ data = null, inputType }) {
    if (!this.field.$keepsValue && !this.field.isContentEditable) return false;
    this.typing = { data, inputType };
    return this.tell(InputEvent, 'beforeinput', this.field, this.typing);
  }
  /** The engine typed already, or moved a slider: the field knows its new value, then the listeners. */
  input({ target, value }) {
    const field = this.named(target);
    field.$typed(value);
    if (field.type === 'range') this.tell(Event, 'input', field, {}, { cancelable: false });
    else this.tell(InputEvent, 'input', field, {}, { cancelable: false, ...this.typing });
  }
  /** A slider let go (unless its click said it), a choice made in a list. */
  change({ target, value }) {
    const field = this.named(target), known = field.value === value, types = known ? ['change'] : ['input', 'change'];
    if (field.type === 'range' && known && !field.$turned()) return;
    field.$typed(value);
    field.$before = undefined;
    for (const type of types) this.tell(Event, type, field, {}, { cancelable: false, composed: type === 'input' });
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
  scroll({ target, x, y }) { this.doc.$scrolls(this.doc.$node(target) || this.doc, x, y); }
  resize() { this.view.$resized(); }
  ended(type, { target, name, elapsed }) {
    const Kind = type.startsWith('transition') ? TransitionEvent : AnimationEvent;
    this.tell(Kind, type, this.named(target), {}, { cancelable: false, composed: false, propertyName: name, animationName: name, elapsedTime: elapsed });
  }
}
for (const type of ['transitionrun', 'transitionstart', 'transitionend', 'transitioncancel', 'animationstart', 'animationend', 'animationiteration', 'animationcancel']) {
  Gestures.prototype[type] = function (e) { this.ended(type, e); };
}

Object.assign(Element.prototype, {
  /** Until it goes up, what the pointer does is said to this element. */
  setPointerCapture() { if (this.$doc.$pressed) this.$doc.$captured = this; },
  releasePointerCapture() { if (this.hasPointerCapture()) this.$doc.$captured = null; },
  hasPointerCapture() { return this.$doc.$captured === this; },
});

const within = ({ left, top, right, bottom }, { x, y }) => x >= left && x < right && y >= top && y < bottom;
const WAYS = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 };
const EDITS = { Backspace: 'deleteContentBackward', Delete: 'deleteContentForward', Enter: 'insertLineBreak' };
const CODES = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Delete: 46, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Home: 36, End: 35, PageUp: 33, PageDown: 34, ' ': 32, Shift: 16, Control: 17, Alt: 18, Meta: 91 };
const keyCode = ({ key }) => CODES[key] || (/^[a-z0-9]$/i.test(key) ? key.toUpperCase().charCodeAt(0) : 0);
