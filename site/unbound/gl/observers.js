// Those who are told later: of a change in the document (at once after the script), of what comes in sight or changes size (with a picture).
import { Rect, layout } from './boxes.js';
import { mistakes } from './events.js';

class Observer {
  constructor(tell) { Object.assign(this, { $tell: tell, $targets: new Map(), $news: [] }); }
  observe(target, how) {
    if (!target?.$doc) throw new TypeError('What is observed is a node of a document.');
    this.$targets.set(target, how);
  }
  unobserve(target) { this.$targets.delete(target); }
  disconnect() { this.$targets.clear(); this.$news = []; }
  takeRecords() { return this.$news.splice(0); }
  $give() {
    const news = this.takeRecords();
    if (news.length) try { this.$tell.call(this, news, this); } catch (error) { mistakes.report(error); }
  }
}

export class MutationObserver extends Observer {
  observe(target, options) {
    super.observe(target, { ...options, attributes: options.attributes ?? !!(options.attributeFilter || options.attributeOldValue), characterData: options.characterData ?? !!options.characterDataOldValue });
    target.$doc.$watchers.add(this);
    this.$doc = target.$doc;
  }
  disconnect() { super.disconnect(); this.$doc?.$watchers.delete(this); }
  $saw(change) {
    for (const [target, wants] of this.$targets) {
      if (!wants[change.type] || (change.target !== target && !(wants.subtree && target.contains(change.target)))) continue;
      if (wants.attributeFilter && !wants.attributeFilter.includes(change.attributeName)) continue;
      if (!this.$news.length) queueMicrotask(() => this.$give());
      const old = change.type === 'attributes' ? wants.attributeOldValue : wants.characterDataOldValue;
      return void this.$news.push({ addedNodes: [], removedNodes: [], nextSibling: null, previousSibling: null, attributeName: null, ...change, oldValue: old ? change.oldValue : null });
    }
  }
}

/** Those that look at boxes, one document's: with each picture where a box may have moved. */
class Looker extends Observer {
  static all = new Set();
  observe(target, options) { super.observe(target, options || {}); Looker.all.add(this); target.$doc.$engine.ask?.(); target.$doc.$seen = null; }
  disconnect() { super.disconnect(); Looker.all.delete(this); }
}
export function look(doc) {
  if (!Looker.all.size && !doc.$away.size) return;
  const seen = String(doc.$ask('window'));
  if (doc.$seen === seen) return;
  doc.$seen = seen;
  for (const one of Looker.all) { one.$look(); one.$give(); }
  for (const box of doc.$away) if (box !== doc) back(doc, box);
}
/** A box whose content became shorter goes back by itself, and the engine does not say it. */
function back(doc, box) {
  if (!box.isConnected) {
    doc.$away.delete(box);
    box.$scrolled = null;
    return;
  }
  const { scrollLeft: x, scrollTop: y } = layout(box), [left, top] = box.$scrolled;
  if (x !== left || y !== top) setTimeout(() => doc.$scrolls(box, x, y));
}

export class ResizeObserver extends Looker {
  $look() {
    for (const [target, last] of this.$targets) {
      const { width, height, border, padding } = layout(target);
      if (last.width === width && last.height === height) continue;
      Object.assign(last, { width, height });
      const inside = new Rect(padding.left, padding.top, Math.max(0, width - padding.left - padding.right - border.left - border.right), Math.max(0, height - padding.top - padding.bottom - border.top - border.bottom));
      this.$news.push({ target, contentRect: inside, contentBoxSize: [{ inlineSize: inside.width, blockSize: inside.height }], borderBoxSize: [{ inlineSize: width, blockSize: height }] });
    }
  }
}

export class IntersectionObserver extends Looker {
  constructor(tell, { root = null, rootMargin = '0px', threshold = 0 } = {}) {
    super(tell);
    Object.assign(this, { root, rootMargin, thresholds: [threshold].flat() });
  }
  $look() {
    const [top, right = top, bottom = top, left = right] = this.rootMargin.split(/\s+/);
    for (const [target, last] of this.$targets) {
      const engine = target.$doc.$engine, room = this.root?.nodeType === 1 ? this.root.getBoundingClientRect() : new Rect(0, 0, engine.width, engine.height);
      const part = (margin, length) => (margin.endsWith('%') ? parseFloat(margin) / 100 * length : parseFloat(margin) || 0);
      const from = { x: room.left - part(left, room.width), y: room.top - part(top, room.height) };
      const bounds = new Rect(from.x, from.y, room.right + part(right, room.width) - from.x, room.bottom + part(bottom, room.height) - from.y), box = target.getBoundingClientRect();
      const x = Math.max(bounds.left, box.left), y = Math.max(bounds.top, box.top), width = Math.min(bounds.right, box.right) - x, height = Math.min(bounds.bottom, box.bottom) - y;
      const isIntersecting = width >= 0 && height >= 0 && target.checkVisibility(), size = box.width * box.height;
      const intersectionRatio = !isIntersecting ? 0 : size ? width * height / size : 1, step = isIntersecting ? this.thresholds.filter(one => one <= intersectionRatio).length : -1;
      if (last.step === step) continue;
      last.step = step;
      this.$news.push({ target, isIntersecting, intersectionRatio, boundingClientRect: box, intersectionRect: isIntersecting ? new Rect(x, y, width, height) : new Rect(), rootBounds: bounds, time: performance.now() });
    }
  }
}
