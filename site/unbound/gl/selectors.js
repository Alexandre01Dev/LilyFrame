// CSS selectors for scripts: `matches`, `closest`, `querySelector`. The engine applies the page's own style sheets; this reads the
// same language on the document's nodes, in it or not.

const known = new Map();

/** A selector's text → `(element, scope) => boolean`; `scope` is what `:scope` names. */
export function selector(text) {
  let found = known.get(text);
  if (!found) known.set(text, found = new Reader(String(text)).whole());
  return found;
}

const unescape = name => name.replace(/\\(?:([0-9a-f]{1,6})\s?|(.))/gi, (whole, code, char) => (code ? String.fromCodePoint(parseInt(code, 16)) : char));
const before = element => element.previousElementSibling, after = element => element.nextElementSibling;
const isField = element => /^(input|button|select|textarea|fieldset|option|optgroup)$/.test(element.localName);
const isOff = element => isField(element) && (element.hasAttribute('disabled') || (element.localName !== 'option' && !!element.parentElement?.closest('fieldset[disabled]')));

/** How many elements are before this one (or after it) and count, itself included. */
function place(element, step, counts) {
  let n = 0;
  for (let at = element; at; at = step(at)) if (counts(at)) n++;
  return n;
}
/** `an+b`, `odd`, `even` → whether a place is one of them. */
function series(text) {
  const short = { odd: '2n+1', even: '2n' }[text.trim().toLowerCase()] || text.replace(/\s+/g, '').toLowerCase();
  const [, step, start] = short.match(/^([+-]?\d*)n([+-]\d+)?$/) || [];
  if (step === undefined) return place => place === +short;
  const a = /\d/.test(step) ? +step : +(step + '1'), b = +(start || 0);
  return place => (a ? (place - b) % a === 0 && (place - b) / a >= 0 : place === b);
}

/** Whether an element is in this one, be it in a tree of its own; `label`: or in a label whose field this one is. */
const holds = (element, target, label) => {
  for (let at = target; at; at = at.$around) if (at === element || (label && at.localName === 'label' && at.control === element)) return true;
  return false;
};

/** The pseudo-classes without anything in brackets. */
const STATES = {
  scope: (e, scope) => e === scope,
  root: e => e === e.ownerDocument.documentElement,
  empty: e => !e.childNodes.some(node => node.nodeType === 1 || (node.nodeType === 3 && node.data)),
  'first-child': e => !before(e),
  'last-child': e => !after(e),
  'only-child': e => !before(e) && !after(e),
  'first-of-type': e => place(e, before, at => at.localName === e.localName) === 1,
  'last-of-type': e => place(e, after, at => at.localName === e.localName) === 1,
  'only-of-type': e => STATES['first-of-type'](e) && STATES['last-of-type'](e),
  hover: e => !e.ownerDocument.$behind && holds(e, e.ownerDocument.$hovered, true),       // (what a dialog darkens around it is not the dialog)
  active: e => holds(e, e.ownerDocument.$pressed, true),
  focus: e => e === e.ownerDocument.$focused,
  'focus-visible': e => e === e.ownerDocument.$focused && e.ownerDocument.$ringed,
  'focus-within': e => holds(e, e.ownerDocument.$focused),
  checked: e => (e.localName === 'option' ? e.selected : e.localName === 'input' && /^(checkbox|radio)$/.test(e.type) && e.checked),
  indeterminate: e => !!e.indeterminate,
  disabled: isOff,
  enabled: e => isField(e) && !isOff(e),
  required: e => e.hasAttribute('required'),
  optional: e => /^(input|select|textarea)$/.test(e.localName) && !e.hasAttribute('required'),
  'read-only': e => !STATES['read-write'](e),
  'read-write': e => (/^(input|textarea)$/.test(e.localName) ? !e.hasAttribute('readonly') && !isOff(e) : e.isContentEditable),
  'placeholder-shown': e => e.hasAttribute('placeholder') && !e.value,
  link: e => /^(a|area)$/.test(e.localName) && e.hasAttribute('href'),
  'any-link': e => STATES.link(e),
  visited: () => false,
  target: e => !!e.id && e.id === decodeURIComponent(e.ownerDocument.location.hash.slice(1)),
  open: e => /^(details|dialog)$/.test(e.localName) && e.hasAttribute('open'),
  modal: e => !!e.$modal,
  'popover-open': e => !!e.$shown,
  defined: () => true,
};

class Reader {
  constructor(text) { this.text = text; this.at = 0; }
  take(pattern) {
    pattern.lastIndex = this.at;
    const found = pattern.exec(this.text);
    if (found) this.at = pattern.lastIndex;
    return found;
  }
  name() {
    const found = this.take(/(?:[-\w\u0080-\uffff]|\\[0-9a-f]{1,6}\s?|\\[^\n])+/iy);
    if (!found) this.refuse();
    return unescape(found[0]);
  }
  refuse() { throw new DOMException(`'${this.text}' is not a valid selector.`, 'SyntaxError'); }

  whole() {
    const found = this.list();
    if (this.at < this.text.length) this.refuse();
    return found;
  }
  /** Several, one of which is enough. `relative`: each begins at the element that asks (`:has(> a)`). */
  list(relative) {
    const all = [];
    do all.push(this.complex(relative)); while (this.take(/\s*,/y));
    this.take(/\s*/y);
    return all.length === 1 ? all[0] : (element, scope) => all.some(one => one(element, scope));
  }
  complex(relative) {
    this.take(/\s*/y);
    const steps = relative ? [{ tests: [STATES.scope], link: '' }] : [];
    let link = relative ? this.take(/([>+~])\s*/y)?.[1] || ' ' : '';
    for (;;) {
      steps.push({ tests: this.compound(), link });
      const next = this.take(/\s*([>+~])\s*|\s+(?![,)]|$)/y);
      if (!next) break;
      link = next[1] || ' ';
    }
    return (element, scope) => fits(steps, steps.length - 1, element, scope);
  }
  compound() {
    const tests = [], from = this.at;
    if (!this.take(/\*/y) && /[-\w\\\u0080-\uffff]/.test(this.text[this.at] || '')) {
      const tag = this.name().toLowerCase();
      tests.push(element => element.localName.toLowerCase() === tag);
    }
    for (;;) {
      const sign = this.take(/[#.[]|::?/y)?.[0];
      if (!sign) break;
      if (sign === '#') { const id = this.name(); tests.push(element => element.id === id); }
      else if (sign === '.') { const name = this.name(); tests.push(element => element.classList.contains(name)); }
      else if (sign === '[') tests.push(this.attribute());
      else if (sign === ':') tests.push(this.state());
      else { this.name(); tests.push(() => false); }           // a pseudo-element: no element of a document is one
    }
    if (this.at === from) this.refuse();
    return tests;
  }
  attribute() {
    this.take(/\s*/y);
    const name = this.name().toLowerCase();
    const rest = this.take(/\s*(?:([~|^$*]?=)\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|((?:[^\s\]\\]|\\.)+))\s*([is])?)?\s*\]/iy);
    if (!rest) this.refuse();
    const [, how, a, b, c, flag] = rest, fold = text => (/i/i.test(flag) ? text.toLowerCase() : text);
    if (!how) return element => element.hasAttribute(name);
    const wanted = fold(unescape(a ?? b ?? c));
    const says = {
      '=': value => value === wanted,
      '~=': value => !!wanted && value.split(/\s+/).includes(wanted),
      '|=': value => value === wanted || value.startsWith(wanted + '-'),
      '^=': value => !!wanted && value.startsWith(wanted),
      '$=': value => !!wanted && value.endsWith(wanted),
      '*=': value => !!wanted && value.includes(wanted),
    }[how];
    return element => element.hasAttribute(name) && says(fold(element.getAttribute(name)));
  }
  state() {
    const name = this.name().toLowerCase();
    if (!this.take(/\(\s*/y)) return STATES[name] || this.refuse();
    const end = result => { if (!this.take(/\s*\)/y)) this.refuse(); return result; };
    switch (name) {
      case 'is': case 'where': case 'matches': return end(this.list());
      case 'not': { const refused = end(this.list()); return (element, scope) => !refused(element, scope); }
      case 'has': { const inside = end(this.list(true)); return element => around(element).some(one => inside(one, element)); }
      case 'lang': { const wanted = end(this.take(/[^)]*/y)[0]).replace(/["']/g, '').trim().toLowerCase(); return element => (element.closest('[lang]')?.getAttribute('lang') || '').toLowerCase().split('-')[0] === wanted.split('-')[0]; }
      case 'dir': { const wanted = end(this.name()); return element => (element.closest('[dir]')?.getAttribute('dir') || 'ltr') === wanted; }
    }
    const [, last, type] = name.match(/^nth-(last-)?(?:child|(of-type))$/) || this.refuse();
    const among = series(this.take(/[^)]*?(?=\s+of\s|\s*\))/iy)?.[0] ?? this.refuse());
    const of = this.take(/\s+of\s+/iy) ? this.list() : () => true;
    end();
    return (element, scope) => of(element, scope) && among(place(element, last ? after : before, at => (type ? at.localName === element.localName : of(at, scope))));
  }
}

/** Where `:has` may find: what is in the element, and after it. */
function around(element) {
  const found = [...element.querySelectorAll('*')];
  for (let at = after(element); at; at = after(at)) found.push(at, ...at.querySelectorAll('*'));
  return found;
}

function fits(steps, at, element, scope) {
  const { tests, link } = steps[at];
  if (!tests.every(test => test(element, scope))) return false;
  if (!at) return true;
  const step = link === '+' || link === '~' ? before : one => one.parentElement;
  for (let one = step(element); one; one = step(one)) {
    if (fits(steps, at - 1, one, scope)) return true;
    if (link === '>' || link === '+') return false;
  }
  return false;
}
