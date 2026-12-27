// Three views of an attribute: `element.style`, `element.classList`, `element.dataset`; and the names a computed style can be asked by.

const dashed = name => (name === 'cssFloat' ? 'float' : name.startsWith('--') ? name : name.replace(/[A-Z]/g, c => '-' + c.toLowerCase()).replace(/^(webkit|moz|ms)-/, '-$1-'));

/** `a: b; c: d !important` → each property, its value and its priority. A `;` in quotes or brackets ends nothing. */
export function declarations(text) {
  const found = new Map();
  for (const [one] of text.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/(?:[^;"'()]|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\((?:[^()"']|"[^"]*"|'[^']*'|\((?:[^()]|\([^()]*\))*\))*\))+/g)) {
    const [, name, value, important] = one.match(/^\s*([-\w]+)\s*:\s*([\s\S]*?)\s*(!\s*important)?\s*$/i) || [];
    if (value) set(found, name, value, important ? 'important' : '');
  }
  return found;
}
/** (The last one said counts, and goes last.) */
function set(found, name, value, priority) {
  if (!name.startsWith('--')) [name, value] = [name.toLowerCase(), colours(value)];
  if (found.get(name)?.value !== value) found.delete(name);
  found.set(name, { value, priority });
}

/** A colour written in digits is kept as browsers keep it: `#18191b` is `rgb(24, 25, 27)`. */
const colours = value => value.replace(/url\([^)]*\)|#([0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})\b/gi, (said, digits) => {
  if (!digits) return said;
  const [r, g, b, a = 255] = (digits.length < 5 ? [...digits].map(one => one + one) : digits.match(/../g)).map(two => parseInt(two, 16));
  const short = Math.round(a / 2.55) / 100;
  return a === 255 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${Math.round(short * 255) === a ? short : Math.round(a / .255) / 1000})`;
});

/** An element's own declarations. Each property is one of its fields too: `style.color`. */
export class Style {
  static of(element) {
    return new Proxy(new Style(element), {
      get: (style, name) => (name in style || typeof name === 'symbol' ? style[name] : style.getPropertyValue(dashed(name))),
      set: (style, name, value) => { if (name in style) style[name] = value; else style.setProperty(dashed(name), value); return true; },
      has: (style, name) => name in style || (typeof name === 'string' && CSS.supports(dashed(name), 'initial')),
      getPrototypeOf: () => Style.prototype,
    });
  }
  constructor(element) { this.$element = element; }
  get $all() { return declarations(this.$element.getAttribute('style') || ''); }
  $write(all) {
    const text = [...all].map(([name, { value, priority }]) => `${name}: ${value}${priority && ' !important'};`).join(' ');
    if (text || this.$element.hasAttribute('style')) this.$element.setAttribute('style', text);
  }
  get length() { return this.$all.size; }
  item(at) { return [...this.$all.keys()][at] || ''; }
  get cssText() { return [...this.$all].map(([name, { value, priority }]) => `${name}: ${value}${priority && ' !important'};`).join(' '); }
  set cssText(text) { this.$write(declarations(String(text))); }
  getPropertyValue(name) { return this.$all.get(name)?.value || ''; }
  getPropertyPriority(name) { return this.$all.get(name)?.priority || ''; }
  setProperty(name, value, priority = '') {
    const all = this.$all;
    value = value === null ? '' : String(value).trim();
    if (!value) return void this.removeProperty(name);
    if (!name.startsWith('--') && !CSS.supports(name, value)) return;
    set(all, name, value, priority);
    this.$write(all);
  }
  removeProperty(name) {
    const all = this.$all, old = this.getPropertyValue(name);
    if (all.delete(name)) this.$write(all);
    return old;
  }
}

/** What the short names stand for. */
const around = (before, after) => ['top', 'right', 'bottom', 'left'].map(side => [before, side, after].filter(Boolean).join('-'));
const STANDS = {
  margin: around('margin'), padding: around('padding'), inset: around(''), gap: ['row-gap', 'column-gap'], overflow: ['overflow-x', 'overflow-y'],
  ...Object.fromEntries(['width', 'style', 'color'].map(what => [`border-${what}`, around('border', what)])),
  'border-radius': ['top-left', 'top-right', 'bottom-right', 'bottom-left'].map(corner => `border-${corner}-radius`),
};
/** A computed value, by the name CSS or a script gives it. A short name's is made of the others', as briefly as CSS says it. */
export function computed(name, ask) {
  name = dashed(name);
  const all = (STANDS[name] || [name]).map(ask);
  while (all.length > 1 && all.at(-1) === all[Math.max(0, all.length - 3)]) all.pop();
  return all.join(' ').trim();
}

/** The names in an attribute: `class`, `part`, a link's `rel`. */
export class Names {
  constructor(element, attribute) { Object.assign(this, { $element: element, $attribute: attribute }); }
  get $all() { return [...new Set((this.$element.getAttribute(this.$attribute) || '').split(/\s+/).filter(Boolean))]; }
  $write(all) { if (all.length || this.$element.hasAttribute(this.$attribute)) this.$element.setAttribute(this.$attribute, all.join(' ')); }
  get length() { return this.$all.length; }
  get value() { return this.$element.getAttribute(this.$attribute) || ''; }
  set value(text) { this.$element.setAttribute(this.$attribute, text); }
  item(at) { return this.$all[at] ?? null; }
  contains(name) { return this.$all.includes(name); }
  add(...names) { this.$write([...new Set([...this.$all, ...names.map(checked)])]); }
  remove(...names) { this.$write(this.$all.filter(one => !names.map(checked).includes(one))); }
  toggle(name, on = !this.contains(name)) {
    if (on !== this.contains(name)) this[on ? 'add' : 'remove'](name);
    return !!on;
  }
  replace(old, name) {
    const had = this.contains(old);
    if (had) this.$write([...new Set(this.$all.map(one => (one === old ? name : one)))]);
    return had;
  }
  forEach(each, self) { this.$all.forEach((name, at) => each.call(self, name, at, this)); }
  toString() { return this.value; }
  [Symbol.iterator]() { return this.$all[Symbol.iterator](); }
}
function checked(name) {
  if (/^$|\s/.test(name)) throw new DOMException(`'${name}' is not one name.`, name ? 'InvalidCharacterError' : 'SyntaxError');
  return String(name);
}

/** `element.dataset`: its `data-…` attributes. */
export function dataset(element) {
  const attribute = name => 'data-' + name.replace(/[A-Z]/g, c => '-' + c.toLowerCase());
  const names = () => element.getAttributeNames().filter(name => name.startsWith('data-')).map(name => name.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase()));
  const read = name => (typeof name === 'string' ? element.getAttribute(attribute(name)) ?? undefined : undefined);
  return new Proxy({}, {
    get: (_, name) => read(name),
    set: (_, name, value) => { element.setAttribute(attribute(name), value); return true; },
    deleteProperty: (_, name) => { element.removeAttribute(attribute(name)); return true; },
    has: (_, name) => read(name) !== undefined,
    ownKeys: names,
    getOwnPropertyDescriptor: (_, name) => (read(name) === undefined ? undefined : { value: read(name), writable: true, enumerable: true, configurable: true }),
  });
}
