// Where elements are, as the engine laid them out: rectangles, sizes, scrolling. Every question first applies the changes that wait.
import { Element } from './dom.js';

export class Rect {
  constructor(x = 0, y = 0, width = 0, height = 0) { Object.assign(this, { x, y, width, height }); }
  get left() { return Math.min(this.x, this.x + this.width); }
  get top() { return Math.min(this.y, this.y + this.height); }
  get right() { return Math.max(this.x, this.x + this.width); }
  get bottom() { return Math.max(this.y, this.y + this.height); }
  toJSON() { return { ...this, left: this.left, top: this.top, right: this.right, bottom: this.bottom }; }
}
/** One rectangle around several. */
export function around(rects) {
  if (!rects.length) return new Rect();
  const [left, top] = ['left', 'top'].map(side => Math.min(...rects.map(rect => rect[side])));
  const [right, bottom] = ['right', 'bottom'].map(side => Math.max(...rects.map(rect => rect[side])));
  return new Rect(left, top, right - left, bottom - top);
}

/** The engine's 26 numbers for an element (WANTED.md, 4), each with its name. */
export function layout(element) {
  const n = element.$doc.$ask(`layout ${element.$n}`) || new Array(26).fill(0);
  return {
    x: n[0], y: n[1], width: n[2], height: n[3], scrolls: !!(n[4] & 1), border: { left: n[9], top: n[10], right: n[11], bottom: n[12] },
    padding: { left: n[13], top: n[14], right: n[15], bottom: n[16] }, clientWidth: n[17], clientHeight: n[18], scrollWidth: n[19], scrollHeight: n[20], scrollLeft: n[21], scrollTop: n[22], parent: n[23], offsetLeft: n[24], offsetTop: n[25],
  };
}
/** The rectangle of what is inside its border and its padding. */
export function content(element) {
  const { x, y, width, height, border, padding } = layout(element), side = name => border[name] + padding[name];
  return new Rect(x + side('left'), y + side('top'), width - side('left') - side('right'), height - side('top') - side('bottom'));
}
/** The window's own: `clientWidth` and the rest are the viewport's on `<html>`. The engine measures how far a page goes with each picture:
 *  `whole` makes one when a box moved since. */
export function viewport(doc, whole) {
  const ask = () => doc.$ask('window') || [doc.$engine.width, doc.$engine.height, 0, 0, 0, 0];
  let said = ask();
  if (whole && said[6] !== doc.$measured) {
    doc.$engine.frame();
    said = ask();
    doc.$measured = said[6];
  }
  const [clientWidth, clientHeight, scrollWidth, scrollHeight, scrollLeft, scrollTop] = said;
  return { clientWidth, clientHeight, scrollWidth, scrollHeight, scrollLeft, scrollTop };
}
const isRoot = element => element === element.$doc.documentElement;
const measure = (element, name) => Math.round(isRoot(element) && /^(client|scroll)/.test(name) ? viewport(element.$doc, /^scroll[WH]/.test(name))[name] : layout(element)[name]);

const whole = name => ({ get() { return measure(this, name); }, configurable: true });
Object.defineProperties(Element.prototype, {
  ...Object.fromEntries(['clientWidth', 'clientHeight', 'scrollWidth', 'scrollHeight', 'offsetLeft', 'offsetTop'].map(name => [name, whole(name)])),
  offsetWidth: whole('width'),
  offsetHeight: whole('height'),
  clientLeft: { get() { return Math.round(layout(this).border.left); }, configurable: true },
  clientTop: { get() { return Math.round(layout(this).border.top); }, configurable: true },
  offsetParent: { get() { return this.$doc.$node(layout(this).parent); }, configurable: true },
  scrollLeft: { get() { return measure(this, 'scrollLeft'); }, set(x) { this.scrollTo(x, this.scrollTop); }, configurable: true },
  scrollTop: { get() { return measure(this, 'scrollTop'); }, set(y) { this.scrollTo(this.scrollLeft, y); }, configurable: true },
});

Object.assign(Element.prototype, {
  getBoundingClientRect() { return new Rect(...(this.$doc.$ask(`box ${this.$n}`) || [])); },
  getClientRects() { const box = this.$doc.$ask(`box ${this.$n}`); return box ? [new Rect(...box)] : []; },
  checkVisibility() { return !!this.$doc.$ask(`box ${this.$n}`); },
  scrollTo(x, y) {
    if (typeof x === 'object') ({ left: x = this.scrollLeft, top: y = this.scrollTop } = x);
    if (isRoot(this)) viewport(this.$doc, true);
    const { scale = 1 } = this.$doc.$engine, whole = length => Math.floor((+length || 0) * scale + .5) / scale;    // (on a pixel of the screen)
    this.$doc.$ask(`scroll ${isRoot(this) ? 0 : this.$n} ${whole(x)} ${whole(y)}`);
  },
  scrollBy(x, y) {
    if (typeof x === 'object') ({ left: x = 0, top: y = 0 } = x);
    this.scrollTo(this.scrollLeft + x, this.scrollTop + y);
  },
  /** Each box that scrolls around it, from the inside out, then the window. */
  scrollIntoView(how) {
    const { block = 'start', inline = 'nearest' } = typeof how === 'object' ? how : { block: how === false ? 'end' : 'start' };
    const length = (element, name) => parseFloat(this.$doc.$ask(`style ${element.$n} ${name}`)) || 0, margin = side => length(this, 'scroll-margin-' + side);
    for (let at = this.parentElement; at; at = at.parentElement) {
      const root = isRoot(at), around = root ? null : layout(at);
      if (!root && !around.scrolls) continue;
      const [left, top, right, bottom] = ['left', 'top', 'right', 'bottom'].map(side => length(at, 'scroll-padding-' + side)), box = this.getBoundingClientRect();
      const fromLeft = left + (root ? 0 : around.x + around.border.left), fromTop = top + (root ? 0 : around.y + around.border.top);
      const start = box.left - margin('left') - fromLeft, end = box.right + margin('right') - fromLeft, wide = at.clientWidth - left - right;
      const dx = inline === 'nearest' && Math.min(end, wide) - Math.max(start, 0) >= SEEN ? 0 : step(inline, start, end, wide);
      const dy = step(block, box.top - margin('top') - fromTop, box.bottom + margin('bottom') - fromTop, at.clientHeight - top - bottom);
      if (dx || dy) at.scrollBy(dx, dy);
    }
  },
});
Element.prototype.scroll = Element.prototype.scrollTo;

/** What must be in sight of an element for nothing to move sideways, as in Chrome. */
const SEEN = 32;
/** How far to scroll so that `from`…`to` is where it is wanted in a length of `room`. */
function step(where, from, to, room) {
  if (where === 'start') return from;
  if (where === 'end') return to - room;
  if (where === 'center') return (from + to - room) / 2;
  if (from >= 0 && to <= room || from < 0 && to > room) return 0;
  return (from < 0) === (to - from <= room) ? from : to - room;
}
