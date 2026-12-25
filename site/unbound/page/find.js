// The body of a function run in a page the user searches (tab.cjs `part`): the words found are marked over the page,
// which is left as it is. A sentence is found across its links and bold words, without minding capitals or accents.
const LEFT_OUT = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TEXTAREA', 'SELECT', 'OPTION', 'TITLE', 'IFRAME', 'OBJECT', 'CANVAS']);
const WITHIN = new Set('A ABBR B BDI BDO CITE CODE DATA DEL DFN EM FONT I INS KBD LABEL MARK Q S SAMP SMALL SPAN STRONG SUB SUP TIME U VAR WBR'.split(' '));
const MOST = 2000; // counted
const MARKED = 300; // at a time

let words = '';
let found = []; // ranges, in the page's order
let at = 0;
let host = null;
let marks = null;
let due = 0;

const plain = new Map();
/** A letter without its accent nor capital; one for one, so that a place in the text stays the same. */
const letter = (c) => {
  if (c < '\u0080') return c.toLowerCase();
  let as = plain.get(c);
  if (as === undefined) plain.set(c, (as = /\s/.test(c) ? ' ' : c === '’' || c === '‘' ? "'" : c.normalize('NFD')[0].toLowerCase()[0] || c));
  return as;
};
const folded = (text) => {
  let out = '';
  for (let n = 0; n < text.length; n++) out += letter(text[n]);
  return out;
};
const blockOf = (node) => {
  let up = node.parentElement;
  while (up && WITHIN.has(up.tagName)) up = up.parentElement;
  return up;
};

/** The page's words as one text, each piece with where it begins; blocks and runs of spaces are cut to one space. */
function read() {
  const walk = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, {
    acceptNode: (n) => (n.nodeType === 3 ? NodeFilter.FILTER_ACCEPT : LEFT_OUT.has(n.tagName) || n === host || n.hidden ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP),
  });
  let text = '';
  const pieces = []; // where in the text, the node, where in the node
  let block = null;
  while (walk.nextNode()) {
    const node = walk.currentNode;
    const its = blockOf(node);
    if (its !== block) text += '\n';
    block = its;
    const said = folded(node.data);
    let from = 0;
    for (const { 0: space, index } of said.matchAll(/[ \t\n\r\f]+/g)) {
      if (index > from) pieces.push([text.length, node, from]), (text += said.slice(from, index));
      if (!/[ \n]$/.test(text)) pieces.push([text.length, node, index]), (text += ' ');
      from = index + space.length;
    }
    if (from < said.length) pieces.push([text.length, node, from]), (text += said.slice(from));
  }
  return { text, pieces };
}
function search() {
  const wanted = folded(words).replace(/\s+/g, ' ');
  found = [];
  if (!wanted.trim()) return;
  const { text, pieces } = read();
  const place = (index) => {
    let [low, high] = [0, pieces.length - 1];
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if (pieces[middle][0] <= index) low = middle;
      else high = middle - 1;
    }
    const [start, node, from] = pieces[low];
    return [node, from + index - start];
  };
  for (let index = text.indexOf(wanted); index >= 0 && found.length < MOST; index = text.indexOf(wanted, index + wanted.length)) {
    const range = document.createRange();
    range.setStart(...place(index));
    const [node, offset] = place(index + wanted.length - 1);
    range.setEnd(node, Math.min(offset + 1, node.length));
    if (range.getClientRects().length) found.push(range);
  }
}

function draw() {
  if (!host) {
    host = document.createElement('unbound-find');
    host.style.cssText = 'all: initial; position: absolute; top: 0; left: 0; width: 0; height: 0; z-index: 2147483647; pointer-events: none; mix-blend-mode: multiply';
    const shadow = host.attachShadow({ mode: 'closed' });
    const style = document.createElement('style');
    style.textContent = 'i{position:absolute;border-radius:3px;background:#ffe27a}i.on{background:#ffb35c;outline:2px solid #ff7a00}.light i{background:rgba(255,205,40,.3)}.light i.on{background:rgba(255,130,0,.42)}';
    marks = document.createElement('div');
    shadow.append(style, marks);
  }
  if (!host.isConnected) document.documentElement.append(host);
  // (Dark letters stay as dark under a colour the page is multiplied by; light ones would be lost under it.)
  const ink = (/^rgba?\(([^)]*)\)$/.exec(found.length ? getComputedStyle(found[Math.max(0, at - 1)].startContainer.parentElement).color : '') || ['', '0,0,0'])[1].split(/[,/ ]+/).slice(0, 3).map(Number);
  const light = 0.3 * ink[0] + 0.59 * ink[1] + 0.11 * ink[2] > 150;
  marks.className = light ? 'light' : '';
  host.style.mixBlendMode = light ? 'normal' : 'multiply';
  const origin = host.getBoundingClientRect();
  const first = Math.max(0, Math.min(at - 1 - MARKED / 2, found.length - MARKED));
  marks.replaceChildren(...found.slice(first, first + MARKED).flatMap((range, n) => Array.from(range.getClientRects(), (r) => {
    const mark = document.createElement('i');
    if (first + n === at - 1) mark.className = 'on';
    mark.style.cssText = `left:${r.left - origin.left - 1}px;top:${r.top - origin.top - 1}px;width:${r.width + 2}px;height:${r.height + 2}px`;
    return mark;
  })));
}
function show() {
  const range = found[at - 1];
  if (range) {
    const { top, bottom, left, right } = range.getBoundingClientRect();
    // (Under the browser's own card, at the top, it would be there and not seen.)
    if (top < 70 || bottom > innerHeight - 20 || left < 0 || right > innerWidth) range.startContainer.parentElement.scrollIntoView({ block: 'center', inline: 'nearest' });
  }
  draw();
}
const end = () => {
  words = '';
  found = [];
  at = 0;
  if (host) host.remove();
};
const again = () => {
  if (due || !words) return;
  due = setTimeout(() => {
    due = 0;
    if (words) draw();
  }, 60);
};
addEventListener('resize', again);
addEventListener('scroll', (event) => event.target !== document && again(), { capture: true, passive: true });

return ({ text, by }) => {
  if (!text) return end();
  const other = text !== words;
  words = text;
  // (The page may have changed since: looked at again, from where it was.)
  if (other || by) search();
  if (other) {
    const next = found.findIndex((range) => range.getBoundingClientRect().bottom > 0);
    at = found.length ? Math.max(next, 0) + 1 : 0;
  } else if (by) at = found.length ? ((at - 1 + by + found.length) % found.length) + 1 : 0;
  show();
  tell({ at, count: found.length });
};
