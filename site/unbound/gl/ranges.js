// Places in the text: a range between two of them, what is selected, a walk from node to node.
import { follows } from './dom.js';
import { Rect, around } from './boxes.js';

export class Range {
  constructor(doc) { Object.assign(this, { $doc: doc, startContainer: doc, startOffset: 0, endContainer: doc, endOffset: 0 }); }
  get collapsed() { return this.startContainer === this.endContainer && this.startOffset === this.endOffset; }
  get commonAncestorContainer() { let at = this.startContainer; while (!at.contains(this.endContainer)) at = at.parentNode; return at; }
  setStart(node, offset) { Object.assign(this, { startContainer: node, startOffset: offset }); if (this.$turned) this.collapse(true); }
  setEnd(node, offset) { Object.assign(this, { endContainer: node, endOffset: offset }); if (this.$turned) this.collapse(false); }
  setStartBefore(node) { this.setStart(node.parentNode, place(node)); }
  setStartAfter(node) { this.setStart(node.parentNode, place(node) + 1); }
  setEndBefore(node) { this.setEnd(node.parentNode, place(node)); }
  setEndAfter(node) { this.setEnd(node.parentNode, place(node) + 1); }
  selectNode(node) { this.setStartBefore(node); this.setEndAfter(node); }
  selectNodeContents(node) { this.setStart(node, 0); this.setEnd(node, node.nodeType === 1 ? node.childNodes.length : node.length); }
  collapse(toStart) { Object.assign(this, toStart ? { endContainer: this.startContainer, endOffset: this.startOffset } : { startContainer: this.endContainer, startOffset: this.endOffset }); }
  cloneRange() { return Object.assign(new Range(this.$doc), this); }
  detach() {}
  get $turned() { const a = this.startContainer, b = this.endContainer; return a.getRootNode() !== b.getRootNode() || (a === b ? this.startOffset > this.endOffset : !a.contains(b) && !b.contains(a) && follows(b, a)); }
  /** What is in it, in the document's order: each text, from where and to where, and each element whole in it but for those inside another. */
  *$parts() {
    const { startContainer: first, startOffset, endContainer: last, endOffset } = this;
    let whole = null;
    const from = first.nodeType === 3 ? first : first.childNodes[startOffset], to = last.nodeType === 3 ? last : last.childNodes[endOffset];
    const after = from || next(first, first.getRootNode(), true);
    for (let node = after; node; node = next(node, this.$doc)) {
      if (node === to && to.nodeType !== 3) return;
      if (!to && !last.contains(node) && node !== last) return;
      if (node.nodeType === 3) yield [node, node === first ? startOffset : 0, node === last ? endOffset : node.length];
      else if (node.nodeType === 1 && !whole?.contains(node) && !node.contains(first) && !node.contains(last)) yield [whole = node];
      if (node === to) return;
    }
  }
  toString() { return [...this.$parts()].map(([node, from, to]) => (node.nodeType === 3 ? node.data.slice(from, to) : '')).join(''); }
  getClientRects() {
    return [...this.$parts()].flatMap(([node, from, to]) => {
      if (node.nodeType === 1) return node.getClientRects();
      const start = before(node) + counted(node, from);
      return (this.$doc.$ask(`text ${node.parentNode.$n} ${start} ${start + counted(node, to) - counted(node, from)}`) || []).map(box => new Rect(...box));
    });
  }
  getBoundingClientRect() { return around(this.getClientRects()); }
}
const place = node => node.parentNode.childNodes.indexOf(node);
/** The engine counts an element's characters, those of all its texts; a script counts one text's UTF-16 units. */
const textsOf = element => element.childNodes.flatMap(one => (one.nodeType === 3 ? [one] : one.nodeType === 1 ? textsOf(one) : []));
const counted = (text, units = text.length) => [...text.data.slice(0, units)].length;
const before = text => { const all = textsOf(text.parentNode); return all.slice(0, all.indexOf(text)).reduce((sum, one) => sum + counted(one), 0); };

/** The node after this one, in the document's order, inside `root`. `out`: not its children. */
function next(node, root, out) {
  if (!out && node.firstChild) return node.firstChild;
  while (node && node !== root && !node.nextSibling) node = node.parentNode;
  return node && node !== root ? node.nextSibling : null;
}

/** What the reader selected on the page: the engine keeps it. */
export class Selection {
  constructor(doc) { this.$doc = doc; }
  toString() { return this.$doc.$ask('selection') || ''; }
  get isCollapsed() { return !this.toString(); }
  get type() { return this.isCollapsed ? 'None' : 'Range'; }
  get rangeCount() { return 0; }
  removeAllRanges() {}
  empty() {}
}

/** The place in a text nearest to a point. */
export function caretAt(doc, x, y) {
  let [number, left] = doc.$ask(`caret ${x} ${y}`) || [];
  const element = doc.$node(number);
  for (const text of element ? textsOf(element) : []) {
    const all = counted(text);
    if (left <= all) return { offsetNode: text, offset: [...text.data].slice(0, left).join('').length, getClientRect: () => null };
    left -= all;
  }
  return null;
}

export const NodeFilter = { SHOW_ALL: 0xffffffff, SHOW_ELEMENT: 1, SHOW_TEXT: 4, SHOW_COMMENT: 128, FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3 };
export class TreeWalker {
  constructor(root, what = NodeFilter.SHOW_ALL, filter = null) { Object.assign(this, { root, whatToShow: what, filter, currentNode: root }); }
  $accepts(node) {
    if (!(this.whatToShow >>> 0 & 1 << node.nodeType - 1)) return NodeFilter.FILTER_SKIP;
    return typeof this.filter === 'function' ? this.filter(node) : this.filter?.acceptNode(node) ?? NodeFilter.FILTER_ACCEPT;
  }
  nextNode() {
    let refused = false;
    for (let node = this.currentNode; (node = next(node, this.root, refused));) {
      const answer = this.$accepts(node);
      if (answer === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
      refused = answer === NodeFilter.FILTER_REJECT;
    }
    return null;
  }
  parentNode() {
    for (let node = this.currentNode; node !== this.root && (node = node.parentNode);) if (this.$accepts(node) === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
    return null;
  }
}
