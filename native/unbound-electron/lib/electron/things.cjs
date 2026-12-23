'use strict';
// The things of a page, one by one: its buttons, pictures, texts, boxes. The program that shows the page picks those it
// wants (`WebContentsView.take`): each is then painted apart (`filter: -unbound-layer(<number>)`, engine) and shown by a view of
// its own, over the page, that the program moves, turns, fades and stacks as any other. The page marks nothing.

/**
 * Runs in the page: `ask.do` 'list' (its things: `ask.select`, a CSS selector, or all it shows), 'give' (`ask.apart`: the
 * numbers painted apart from now on; `ask.back`: those the page has again, or 'all').
 */
function inPage(ask) {
  const key = Symbol.for('unbound.things');
  if (!document[key]) Object.defineProperty(document, key, { value: { next: 1, number: new WeakMap(), at: new Map(), was: new Map() } });
  const known = document[key];
  const MOST = 65535;
  const APART = /\s*-unbound-layer\(\d+\)/g;
  if (ask.do === 'give') {
    for (const id of ask.back === 'all' ? [...known.was.keys()] : ask.back || []) {
      const element = known.at.get(id);
      const was = known.was.get(id);
      known.was.delete(id);
      if (!element || !was) continue;
      if (was[0]) element.style.setProperty('filter', was[0], was[1]);
      else element.style.removeProperty('filter');
    }
    const given = [];
    for (const id of ask.apart || []) {
      const element = known.at.get(id);
      if (!element || !element.isConnected) continue;
      if (!known.was.has(id)) {
        const own = getComputedStyle(element).filter.replace(APART, '').trim();
        known.was.set(id, [element.style.getPropertyValue('filter'), element.style.getPropertyPriority('filter')]);
        element.style.setProperty('filter', `${own && own !== 'none' ? `${own} ` : ''}-unbound-layer(${id})`, 'important');
      }
      given.push(id);
    }
    return given;
  }
  const BUTTON = 'button, [role="button"], summary, input[type="submit"], input[type="button"], input[type="reset"]';
  const FIELD = 'input, select, textarea';
  const PICTURE = 'img, svg, video, canvas';
  const BLOCKS = 'div, p, h1, h2, h3, h4, h5, h6, ul, ol, section, article, header, footer, table, form';
  const clear = (colour) => colour === 'transparent' || /[,/]\s*0(\.0+)?%?\)$/.test(colour);
  const kindOf = (element, look) => {
    if (element.matches(BUTTON)) return 'button';
    if (element.matches(FIELD)) return 'field';
    if (element.matches(PICTURE)) return 'picture';
    if (element.matches('a[href]') && !element.querySelector(BLOCKS)) return 'link';
    for (const node of element.childNodes) if (node.nodeType === 3 && node.data.trim()) return 'text';
    const bordered = ['Top', 'Right', 'Bottom', 'Left'].some((side) => parseFloat(look[`border${side}Width`]) > 0 && look[`border${side}Style`] !== 'none');
    return !clear(look.backgroundColor) || look.backgroundImage !== 'none' || look.boxShadow !== 'none' || bordered ? 'box' : '';
  };
  const out = [];
  const add = (element, kind, look, box, parent, depth) => {
    let id = known.number.get(element);
    if (!id) {
      if (known.next > MOST) return 0;
      id = known.next++;
      known.number.set(element, id);
      known.at.set(id, element);
    }
    out.push({
      id, kind, tag: element.localName, role: element.getAttribute('role') || '', name: element.id || '', classes: [...element.classList],
      text: (element.textContent || element.value || element.getAttribute('alt') || '').trim().replace(/\s+/g, ' ').slice(0, 120),
      box: { x: box.x, y: box.y, width: box.width, height: box.height }, radius: parseFloat(look.borderTopLeftRadius) || 0, parent, depth,
    });
    return id;
  };
  const wanted = ask.select ? new Set(document.querySelectorAll(ask.select)) : null;
  // (By hand: a page may be deep.)
  const stack = document.body ? [[document.body, 0, 0]] : [];
  while (stack.length) {
    const [element, parent, depth] = stack.pop();
    const look = getComputedStyle(element);
    if (look.display === 'none') continue;
    const box = element.getBoundingClientRect();
    const seen = box.width > 0 && box.height > 0 && look.visibility !== 'hidden';
    const kind = seen && (wanted ? wanted.has(element) : element !== document.body) ? kindOf(element, look) || (wanted ? 'box' : '') : '';
    const id = kind ? add(element, kind, look, box, parent, depth) : 0;
    // (All of a page: what is in a button or a text is of it. What a selector names may be in another.)
    if (!wanted && id && kind !== 'box') continue;
    if (element.localName === 'svg') continue;
    for (let child = element.lastElementChild; child; child = child.previousElementSibling) stack.push([child, id || parent, depth + (id ? 1 : 0)]);
  }
  // (What left the page is forgotten.)
  for (const [id, element] of known.at) if (!element.isConnected) { known.at.delete(id); known.was.delete(id); }
  return out;
}

const said = (ask) => `(${inPage})(${JSON.stringify(ask)})`;

/** What `which` picks among a page's things: every one, those of a selector (the page picked them), or as a function says. */
function picked(things, which) {
  if (typeof which !== 'function') return things.map((thing) => ({ thing, as: 'layer' }));
  const out = [];
  for (const thing of things) {
    const as = which(thing);
    if (as) out.push({ thing, as: as === 'hide' ? 'hide' : 'layer' });
  }
  return out;
}

module.exports = { inPage, said, picked };
