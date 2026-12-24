// What each kind of element adds to a plain one: the properties that say an attribute, what a click does, fields, forms, what opens.
import { Element, NodeList, HTML, SVG } from './dom.js';
import { Names } from './style.js';
import { contextOf, waits } from './canvas.js';
import { Event, MouseEvent, PointerEvent, SubmitEvent, ToggleEvent } from './events.js';

/** Properties that say an attribute, written `property` or `property:attribute`: a text, a yes or no, a number, an address. */
function says(Class, { texts = '', flags = '', numbers = '', addresses = '' }) {
  const define = (list, get, set) => {
    for (const one of list.split(' ').filter(Boolean)) {
      const [property, attribute = property.toLowerCase()] = one.split(':');
      Object.defineProperty(Class.prototype, property, { get() { return get(this, attribute); }, set(value) { set(this, attribute, value); }, configurable: true });
    }
  };
  const write = (element, name, value) => element.setAttribute(name, value);
  define(texts, (element, name) => element.getAttribute(name) ?? '', write);
  define(flags, (element, name) => element.hasAttribute(name), (element, name, value) => element.toggleAttribute(name, !!value));
  define(numbers, (element, name) => parseInt(element.getAttribute(name), 10) || 0, write);
  define(addresses, (element, name) => (element.hasAttribute(name) ? absolute(element, element.getAttribute(name)) : ''), write);
}
function absolute(element, address) {
  try { return new URL(address, element.baseURI).href; } catch { return address; }
}

const FIELDS = /^(input|textarea|select|button)$/, BOX = /^(checkbox|radio)$/;
/** A field that is off, itself or by its group: nothing is heard from it. */
export const isOff = element => FIELDS.test(element.localName) && element.matches(':disabled');
/** Whether Tab stops there: in a group of radio buttons once, at the one that is checked or where it comes in. */
export function stops(element, focused) {
  if (isOff(element) || element.tabIndex < 0 && (element.hasAttribute('tabindex') || !element.hasAttribute('contenteditable') || !element.isContentEditable)) return false;
  if (element.localName !== 'input' || element.type !== 'radio') return true;
  const group = element.$group, checked = group.find(one => one.checked);
  return !group.includes(focused) && (!checked || checked === element);
}

says(Element, { texts: 'role ariaLabel:aria-label ariaExpanded:aria-expanded ariaPressed:aria-pressed ariaSelected:aria-selected ariaHidden:aria-hidden ariaCurrent:aria-current ariaChecked:aria-checked ariaDisabled:aria-disabled ariaLive:aria-live ariaBusy:aria-busy' });
Object.defineProperties(Element.prototype, Object.getOwnPropertyDescriptors({
  focus({ focusVisible, preventScroll } = {}) { this.$doc.$focus(this, { ring: focusVisible, still: preventScroll }); },
  blur() { if (this.$doc.$focused === this) this.$doc.$focus(null); },
  get tabIndex() { const said = parseInt(this.getAttribute('tabindex'), 10); return Number.isNaN(said) ? (this.$takesFocus ? 0 : -1) : said; },
  set tabIndex(value) { this.setAttribute('tabindex', value); },
  /** Whether it takes the keyboard by itself, without a `tabindex`. */
  get $takesFocus() { return false; },
}));

/** A click does something on the nearest element that has a `$press`; a listener may refuse it. */
const plain = Element.prototype.dispatchEvent;
Element.prototype.dispatchEvent = function (event) {
  if (event.type !== 'click' || !(event instanceof MouseEvent)) return plain.call(this, event);
  let pressed = this;
  while (pressed && !pressed.$press) pressed = event.bubbles || pressed === this ? pressed.$around : null;
  const back = pressed?.$check?.();                           // a box is checked before its listeners hear of it
  const goesOn = plain.call(this, event);
  if (!goesOn) back?.(); else pressed?.$press(event);
  return goesOn;
};

export class HTMLElement extends Element {
  constructor(tag, doc) { super(tag, HTML, doc); }
  click() { if (!isOff(this)) this.dispatchEvent(new PointerEvent('click', { bubbles: true, cancelable: true, composed: true, view: this.$doc.defaultView, detail: 0, pointerId: -1, pointerType: '' })); }
  get innerText() { return this.textContent; }
  set innerText(value) {
    const lines = String(value).split('\n');
    this.replaceChildren(...lines.flatMap((line, at) => (at ? [this.$doc.createElement('br'), line] : [line])).filter(one => one !== ''));
  }
  get isContentEditable() { const said = this.closest('[contenteditable]')?.getAttribute('contenteditable'); return said !== undefined && said !== 'false'; }
  get contentEditable() { return this.getAttribute('contenteditable') ?? 'inherit'; }
  set contentEditable(value) { this.setAttribute('contenteditable', value); }
  get spellcheck() { return this.getAttribute('spellcheck') !== 'false'; }
  set spellcheck(value) { this.setAttribute('spellcheck', value); }
  get draggable() { return this.getAttribute('draggable') === 'true'; }
  set draggable(value) { this.setAttribute('draggable', value); }
  showPopover() { if (!this.$shown) toggles(this, true, () => this.$popover(true)); }
  hidePopover() { if (this.$shown) toggles(this, false, () => this.$popover(false)); }
  $popover(on) { this.$shown = on; this.$doc.$prop(this, 'popoverOpen', on); }
  togglePopover(on = !this.$shown) { this[on ? 'showPopover' : 'hidePopover'](); return this.$shown; }
}
says(HTMLElement, { texts: 'title lang dir accessKey inputMode enterKeyHint autocapitalize popover nonce', flags: 'hidden inert autofocus' });

/** An element opens or closes: it hears of it before, when it may refuse to open, and after. */
function toggles(element, on, change) {
  const states = { oldState: on ? 'closed' : 'open', newState: on ? 'open' : 'closed' };
  if (!element.dispatchEvent(new ToggleEvent('beforetoggle', { ...states, cancelable: on }))) return;
  later(() => element.dispatchEvent(new ToggleEvent('toggle', states)));
  change();
}
const later = work => setTimeout(work);

export class SVGElement extends Element {
  constructor(tag, doc) { super(tag, SVG, doc); }
  get className() { return { baseVal: this.getAttribute('class') || '', animVal: this.getAttribute('class') || '' }; }
  get ownerSVGElement() { return this.parentElement?.closest('svg') || null; }
  get $press() { return this.$tag === 'a' && this.hasAttribute('href') ? follow : undefined; }
}
export class HTMLUnknownElement extends HTMLElement {}

// ---- Links ----
function follow(event) {
  const target = this.getAttribute('target') || '';
  this.$doc.$go(absolute(this, this.getAttribute('href') ?? this.getAttribute('xlink:href')), { blank: /^_?blank$/.test(target) || event.metaKey || event.ctrlKey || event.button === 1 });
}
export class HTMLAnchorElement extends HTMLElement {
  get $press() { return this.hasAttribute('href') ? follow : undefined; }
  get $takesFocus() { return this.hasAttribute('href'); }
  get relList() { return (this.$rel ||= new Names(this, 'rel')); }
  get text() { return this.textContent; }
  set text(value) { this.textContent = value; }
  get origin() { return URL.parse(this.href)?.origin ?? ''; }
  toString() { return this.href; }
}
says(HTMLAnchorElement, { texts: 'target rel hreflang type download referrerPolicy', addresses: 'href' });
for (const part of ['hash', 'search', 'pathname', 'host', 'hostname', 'port', 'protocol']) {
  Object.defineProperty(HTMLAnchorElement.prototype, part, {
    get() { return URL.parse(this.href)?.[part] ?? ''; },
    set(value) { const url = URL.parse(this.href); if (url) { url[part] = value; this.href = url.href; } },
  });
}
export class HTMLAreaElement extends HTMLAnchorElement {}
export class HTMLBaseElement extends HTMLElement { get href() { return this.$doc.$base; } set href(address) { this.setAttribute('href', address); } }
export class HTMLLinkElement extends HTMLElement { get relList() { return (this.$rel ||= new Names(this, 'rel')); } }
says(HTMLLinkElement, { texts: 'rel type media as', flags: 'disabled', addresses: 'href' });
export class HTMLMetaElement extends HTMLElement {}
says(HTMLMetaElement, { texts: 'name content media httpEquiv:http-equiv' });
export class HTMLScriptElement extends HTMLElement {
  get text() { return this.textContent; }
  set text(value) { this.textContent = value; }
  static supports(type) { return type === 'classic' || type === 'module'; }
}
says(HTMLScriptElement, { texts: 'type charset crossOrigin integrity', flags: 'defer async noModule', addresses: 'src' });
export class HTMLStyleElement extends HTMLElement {}
says(HTMLStyleElement, { texts: 'media type' });

// ---- Pictures ----
export class HTMLImageElement extends HTMLElement {
  get complete() { return this.$loaded !== false; }
  get currentSrc() { return this.src; }
  get naturalWidth() { return this.$pixels?.width ?? this.$doc.$ask(`picture ${this.$n}`)?.[0] ?? 0; }
  get naturalHeight() { return this.$pixels?.height ?? this.$doc.$ask(`picture ${this.$n}`)?.[1] ?? 0; }
  decode() { return this.complete ? Promise.resolve() : new Promise((done, fail) => { this.addEventListener('load', () => done()); this.addEventListener('error', fail); }); }
  $changed(name) {
    if (name !== 'src') return;
    this.$pixels = this.$reading = null;
    this.$doc.$picture(this);
  }
  /** What a canvas draws of it: read by the worker's browser, which cannot read an SVG. Nothing until it is read, as in a page. */
  $read() { return (this.$reading ||= fetch(this.src).then(answer => answer.blob()).then(createImageBitmap).then(pixels => { this.$pixels = pixels; })); }
  get $drawn() {
    this.$read().catch(() => {});
    return this.$pixels || new OffscreenCanvas(1, 1);
  }
}
/** A script draws in a canvas of the worker's own (canvas.js). */
export class HTMLCanvasElement extends HTMLElement {
  get width() { return sizeOf(this.getAttribute('width'), 300); }
  set width(value) { this.setAttribute('width', value); }
  get height() { return sizeOf(this.getAttribute('height'), 150); }
  set height(value) { this.setAttribute('height', value); }
  get $drawn() { return (this.$own ||= new OffscreenCanvas(this.width, this.height)); }
  getContext(kind, how) { return contextOf(this, kind, how); }
  /** A size said again, even the same, empties it. */
  $changed(name) {
    if (!this.$own || (name !== 'width' && name !== 'height')) return;
    this.$own[name] = this[name];
    waits(this);
  }
  toBlob(done, type, quality) { this.$drawn.convertToBlob({ type, quality }).then(done); }
}
const sizeOf = (text, otherwise) => { const size = parseInt(text, 10); return size >= 0 ? size : otherwise; };
says(HTMLImageElement, { texts: 'alt srcset sizes loading decoding crossOrigin', numbers: 'width height', addresses: 'src' });

/** A page inside the page is not shown: a script finds it empty, as one that has not come. */
export class HTMLIFrameElement extends HTMLElement {
  get contentWindow() { return null; }
  get contentDocument() { return null; }
}
says(HTMLIFrameElement, { texts: 'name srcdoc allow width height', addresses: 'src' });

// ---- Fields ----
const names = field => [field.getAttribute('name'), field.id].filter(Boolean);
class Field extends HTMLElement {
  get $takesFocus() { return !isOff(this); }
  get form() { return (this.hasAttribute('form') ? this.$doc.getElementById(this.getAttribute('form')) : this.closest('form')) || null; }
  $changed(name) { if (name === 'name' || name === 'id') this.$named(); }
  /** Its form has it by its name, before anything of its own: `form.search`. */
  $named() {
    const { form } = this;
    if (form) for (const name of names(this)) Object.defineProperty(form, name, { get: () => form.$field(name) ?? Reflect.get(HTMLFormElement.prototype, name, form), configurable: true });
  }
  get labels() { return this.$doc.querySelectorAll('label').filter(label => label.control === this); }
  /** `left`: gets this field when it refuses what it holds and no listener took care of that. */
  checkValidity(left = []) {
    const fine = !this.required || isOff(this) || (BOX.test(this.type) ? this.checked : !!this.value);
    if (!fine && this.dispatchEvent(new Event('invalid', { cancelable: true }))) left.push(this);
    return fine;
  }
  setCustomValidity() {}
}
says(Field, { texts: 'name', flags: 'disabled required' });

export class HTMLButtonElement extends Field {
  get type() { return /^(reset|button)$/i.exec(this.getAttribute('type') || '')?.[0].toLowerCase() || 'submit'; }
  set type(value) { this.setAttribute('type', value); }
  $press() {
    if (isOff(this)) return;
    const target = this.$doc.getElementById(this.getAttribute('popovertarget') || '');
    if (this.type === 'submit') this.form?.$send(this);
    else if (this.type === 'reset') this.form?.reset();
    if (target) ({ show: () => target.showPopover(), hide: () => target.hidePopover() }[this.getAttribute('popovertargetaction')] || (() => target.togglePopover()))();
  }
}
says(HTMLButtonElement, { texts: 'value formAction', flags: 'formNoValidate' });

/** What is typed in: a value apart from the attribute, and a selection. */
class TextField extends Field {
  get $keepsValue() { return true; }
  get value() { return this.$value ?? this.$firstValue; }
  set value(value) {
    value = this.$clean(value === null ? '' : String(value));
    if (!this.$keepsValue) return void this.setAttribute('value', value);
    const same = this.value === value;
    this.$value = value;
    if (same) return;
    this.$doc.$prop(this, 'value', value);
    this.$select(value.length, value.length);
  }
  get defaultValue() { return this.$firstValue; }
  /** The engine typed: it has the text already. */
  $typed(value) { this.$before ??= this.value; this.$value = value; }
  /** Whether what the user typed made it another value; asked when he leaves the field, or presses Enter. */
  $turned() {
    const before = this.$before;
    this.$before = undefined;
    return before !== undefined && before !== this.value;
  }
  get textLength() { return this.value.length; }

  // The selection: the engine moves it while the user types, so it is asked when this field has the keys.
  get $selection() {
    const now = this.$doc.$focused === this && this.$doc.$ask(`field ${this.$n}`);
    if (now) this.$span = [now[1], now[2]];
    return this.$span || [0, 0];
  }
  /** `chosen`: a script moved it, and did not only write a value. Who listens hears it later. */
  $select(from, to, chosen) {
    const [first, last] = this.$selection;
    if (first === from && last === to) return;
    this.$span = [from, to];
    if (!this.isConnected) return;
    this.$doc.$tell({ o: 'sel', i: this.$n, s: from, e: to });
    later(() => { for (const type of ['selectionchange', ...(chosen ? ['select'] : [])]) this.dispatchEvent(new Event(type, { bubbles: true })); });
  }
  get selectionStart() { return Math.min(...this.$selection); }
  set selectionStart(at) { this.setSelectionRange(at, Math.max(at, this.selectionEnd)); }
  get selectionEnd() { return Math.max(...this.$selection); }
  set selectionEnd(at) { this.setSelectionRange(Math.min(at, this.selectionStart), at); }
  get selectionDirection() { const [from, to] = this.$selection; return from > to ? 'backward' : from < to ? 'forward' : 'none'; }
  setSelectionRange(from, to = from, direction) {
    const most = this.value.length;
    [from, to] = [Math.min(from, to, most), Math.min(to, most)];
    this.$select(...(direction === 'backward' ? [to, from] : [from, to]), true);
  }
  select() { this.focus(); this.$select(0, this.value.length, true); }
  setRangeText(text, from = this.selectionStart, to = this.selectionEnd) {
    const all = this.value;
    this.value = all.slice(0, from) + text + all.slice(to);
    this.$select(from, from + text.length, true);
  }
  $copied(copy) { if (this.$value !== undefined) copy.$value = this.$value; }
}
says(TextField, { texts: 'placeholder autocomplete pattern min max step', flags: 'readOnly', numbers: 'size' });

const BUTTON = /^(submit|reset|button|image)$/;
export class HTMLInputElement extends TextField {
  get type() { return (this.getAttribute('type') || 'text').toLowerCase(); }
  set type(value) { this.setAttribute('type', value); }
  get $keepsValue() { return !BOX.test(this.type) && !BUTTON.test(this.type) && this.type !== 'hidden'; }
  get $firstValue() { return this.$clean(this.getAttribute('value') ?? (BOX.test(this.type) ? 'on' : '')); }
  /** A slider's value is on one of its steps, a one-line field has no line end. */
  $clean(text) {
    if (this.type === 'range') {
      const min = +this.min || 0, max = Math.max(min, this.max === '' ? 100 : +this.max || 0), step = +this.step || 1;
      const asked = text.trim() === '' || Number.isNaN(+text) ? min + (max - min) / 2 : Math.min(max, Math.max(min, +text));
      return String(+Math.min(max, min + Math.round((asked - min) / step) * step).toFixed(10));
    }
    if (this.type === 'color') return /^#[0-9a-f]{6}$/i.test(text) ? text.toLowerCase() : '#000000';
    return this.$keepsValue ? text.replace(/[\r\n]+/g, '') : text;
  }
  get valueAsNumber() { return this.value === '' ? NaN : +this.value; }
  set valueAsNumber(value) { this.value = value; }
  get checked() { return this.$checked ?? this.hasAttribute('checked'); }
  set checked(on) {
    on = !!on;
    if (this.checked !== on) this.$doc.$prop(this, 'checked', on);
    this.$checked = on;
    if (on && this.type === 'radio') for (const other of this.$group) if (other !== this && other.checked) other.checked = false;
  }
  get defaultChecked() { return this.hasAttribute('checked'); }
  get indeterminate() { return !!this.$between; }
  set indeterminate(on) { this.$between = !!on; this.$doc.$prop(this, 'indeterminate', !!on); }
  get $group() { const { name, form } = this; return name ? this.getRootNode().querySelectorAll('input[type=radio]').filter(one => one.name === name && one.form === form) : [this]; }
  get files() { return this.type === 'file' ? [] : null; }
  $check() {
    if (!BOX.test(this.type) || isOff(this)) return;
    const had = this.checked, group = this.type === 'radio' ? this.$group.find(one => one.checked) : null;
    this.checked = this.type === 'radio' || !had;
    return () => { this.checked = had; if (group) group.checked = true; };
  }
  $press() {
    if (isOff(this)) return;
    if (BOX.test(this.type)) {
      if (this.isConnected) this.$changedByUser();
    } else if (this.type === 'submit' || this.type === 'image') this.form?.$send(this);
    else if (this.type === 'reset') this.form?.reset();
  }
  $changedByUser() { for (const type of ['input', 'change']) this.dispatchEvent(new Event(type, { bubbles: true, composed: type === 'input' })); }
  $copied(copy) { super.$copied(copy); if (this.$checked !== undefined) copy.$checked = this.$checked; }
}
says(HTMLInputElement, { texts: 'accept alt', flags: 'multiple', numbers: 'maxLength width height', addresses: 'src' });

export class HTMLTextAreaElement extends TextField {
  get type() { return 'textarea'; }
  get $firstValue() { return this.textContent; }
  $clean(text) { return text.replace(/\r\n?/g, '\n'); }
}
says(HTMLTextAreaElement, { texts: 'wrap', numbers: 'rows cols maxLength' });

export class HTMLSelectElement extends Field {
  get type() { return this.multiple ? 'select-multiple' : 'select-one'; }
  get options() { return NodeList.from(this.$elements()).filter(one => one.localName === 'option'); }
  get length() { return this.options.length; }
  get selectedOptions() { return this.options.filter(one => one.selected); }
  get selectedIndex() { return this.options.findIndex(one => one.selected); }
  set selectedIndex(at) { this.options.forEach((one, i) => one.$choose(i === at)); }
  get value() { return this.options.find(one => one.selected)?.value ?? ''; }
  set value(value) { const at = this.options.findIndex(one => one.value === String(value)); this.selectedIndex = at; }
  $typed(value) { this.options.forEach(one => { one.$selected = one.value === value; }); }
  add(option, before = null) { this.insertBefore(option, typeof before === 'number' ? this.options[before] || null : before); }
}
says(HTMLSelectElement, { flags: 'multiple', numbers: 'size' });
export class HTMLOptionElement extends HTMLElement {
  get value() { return this.getAttribute('value') ?? this.text; }
  set value(value) { this.setAttribute('value', value); }
  get text() { return this.textContent.replace(/\s+/g, ' ').trim(); }
  set text(value) { this.textContent = value; }
  get label() { return this.getAttribute('label') || this.text; }
  get index() { return this.closest('select')?.options.indexOf(this) ?? 0; }
  /** The one asked, else the first one of a list where one is always chosen. */
  get selected() {
    if (this.$selected ?? this.hasAttribute('selected')) return true;
    const list = this.closest('select');
    if (!list || list.multiple || list.size > 1) return false;
    const all = list.options;
    return !all.some(one => one.$selected ?? one.hasAttribute('selected')) && all.find(one => !one.disabled) === this;
  }
  set selected(on) {
    const list = this.closest('select');
    if (on && list && !list.multiple) list.options.forEach(one => one.$choose(one === this)); else this.$choose(!!on);
  }
  $choose(on) {
    const was = this.$selected;
    this.$selected = on;
    if (was !== on) this.$doc.$prop(this, 'selected', on);
  }
}
says(HTMLOptionElement, { flags: 'disabled' });

export class HTMLLabelElement extends HTMLElement {
  get htmlFor() { return this.getAttribute('for') || ''; }
  set htmlFor(value) { this.setAttribute('for', value); }
  get control() {
    if (this.hasAttribute('for')) return this.$doc.getElementById(this.htmlFor);
    return this.querySelector('input:not([type=hidden]), textarea, select, button');
  }
  get form() { return this.control?.form || null; }
  /** A click on its words is a click on its field; a click on the field itself is not said twice. */
  $press(event) {
    const field = this.control, inside = event.target.closest('a[href], button, input, select, textarea');
    if (!field || isOff(field) || (inside && this.contains(inside))) return;
    if (event.isTrusted) this.$doc.$focus(field);
    field.dispatchEvent(Object.assign(new PointerEvent('click', { ...event, bubbles: true, cancelable: true }), { isTrusted: event.isTrusted }));
  }
}

export class HTMLFormElement extends HTMLElement {
  get elements() {
    const all = NodeList.from(this.$doc.querySelectorAll('input:not([type=image]), textarea, select, button, fieldset, output')).filter(one => one.form === this || one.closest('form') === this);
    for (const name of all.flatMap(names)) if (!(name in all)) Object.defineProperty(all, name, { get: () => this.$field(name) });
    return Object.assign(all, { namedItem: name => this.$field(name) });
  }
  /** A field by its name; several of one name come together, with the value of the one that is checked. */
  $field(name) {
    const all = this.elements.filter(one => names(one).includes(name));
    if (all.length < 2) return all[0] ?? null;
    return Object.defineProperty(all, 'value', { get: () => all.find(one => one.checked)?.value ?? '', set: value => all.forEach(one => { one.checked = one.value === value; }) });
  }
  get length() { return this.elements.length; }
  requestSubmit(button = null) { this.$send(button); }
  submit() { this.$doc.$submit(this, null); }
  reset() {
    if (!this.dispatchEvent(new Event('reset', { bubbles: true, cancelable: true }))) return;
    for (const one of this.elements) {
      if (one instanceof HTMLInputElement) one.checked = one.defaultChecked;
      if (one instanceof TextField) one.value = one.defaultValue;
      if (one instanceof HTMLSelectElement) one.options.forEach(option => option.$choose(option.hasAttribute('selected')));
    }
  }
  checkValidity(left) { return this.elements.filter(one => one.checkValidity && !one.checkValidity(left)).length === 0; }
  /** What it sends: the name and the value of each field, `button` with them. */
  $entries(button) {
    return this.elements.filter(one => one.name && !isOff(one)).flatMap(one => {
      if (one.localName === 'select') return one.selectedOptions.map(option => [one.name, option.value]);
      if (/^(button|fieldset|output)$/.test(one.localName) || BUTTON.test(one.type)) return one === button ? [[one.name, one.value]] : [];
      return BOX.test(one.type) && !one.checked ? [] : [[one.name, one.value]];
    });
  }
  $send(button) {
    if (!this.noValidate && !button?.formNoValidate && !this.reportValidity()) return;
    if (!this.dispatchEvent(new SubmitEvent('submit', { bubbles: true, cancelable: true, submitter: button }))) return;
    if (this.method === 'dialog') this.closest('dialog')?.close(button?.getAttribute('value') ?? undefined); else this.$doc.$submit(this, button);
  }
}
/** Asks for what is refused, and brings the keys to the first field no listener took care of. */
Field.prototype.reportValidity = HTMLFormElement.prototype.reportValidity = function () {
  const left = [], fine = this.checkValidity(left);
  left[0]?.focus();
  return fine;
};
says(HTMLFormElement, { texts: 'name method target enctype', flags: 'noValidate', addresses: 'action' });
export class HTMLFieldSetElement extends HTMLElement {}
says(HTMLFieldSetElement, { texts: 'name', flags: 'disabled' });
export class HTMLOutputElement extends HTMLElement { get value() { return this.textContent; } set value(text) { this.textContent = text; } }
export class HTMLProgressElement extends HTMLElement { get value() { return +this.getAttribute('value') || 0; } set value(value) { this.setAttribute('value', value); } }
says(HTMLProgressElement, { numbers: 'max' });

// ---- What opens and closes ----
export class HTMLDetailsElement extends HTMLElement {
  /** Its `toggle` comes after the script that opened it, once for several changes. */
  $changed(name, old, value) {
    if (name !== 'open' || (old === null) === (value === null)) return;
    if (value !== null && this.name && this.isConnected) for (const other of this.$doc.querySelectorAll('details[open]')) if (other !== this && other.name === this.name) other.open = false;
    this.$from ??= old === null ? 'closed' : 'open';
    if (!this.$waiting) later(() => {
      this.dispatchEvent(new ToggleEvent('toggle', { oldState: this.$from, newState: this.open ? 'open' : 'closed' }));
      this.$waiting = this.$from = undefined;
    });
    this.$waiting = true;
  }
}
says(HTMLDetailsElement, { texts: 'name', flags: 'open' });
/** Its first `summary` opens and closes it. */
class Summary extends HTMLElement {
  get $list() { const list = this.parentElement; return list?.localName === 'details' && list.children.find(one => one.localName === 'summary') === this ? list : null; }
  get $takesFocus() { return !!this.$list; }
  get $press() { return this.$list ? () => { this.$list.open = !this.$list.open; } : undefined; }
}
export class HTMLDialogElement extends HTMLElement {
  returnValue = '';
  show() { if (!this.open) toggles(this, true, () => this.$open(false)); }
  showModal() {
    if (this.open) throw new DOMException('The dialog is already open.', 'InvalidStateError');
    if (!this.isConnected) throw new DOMException('The dialog is not in the document.', 'InvalidStateError');
    toggles(this, true, () => this.$open(true));
  }
  $open(modal) {
    this.$back = this.$doc.$focused;
    this.open = true;
    this.$modal = modal;
    if (modal) this.$doc.$prop(this, 'modal', true);
    this.$doc.$focus(this.$elements().find(one => one.autofocus && one.tabIndex >= 0) || this.$elements().find(one => one.tabIndex >= 0 && !isOff(one) && !one.closest('[hidden]')) || this, { any: true });
  }
  close(value) { if (this.open) toggles(this, false, () => this.$close(value)); }
  $close(value) {
    this.open = false;
    if (this.$modal) this.$doc.$prop(this, 'modal', false);
    if (this.$modal && this.$doc.$behind) this.$doc.$hovered = null;    // (what it darkened goes with it)
    this.$modal = false;
    if (value !== undefined) this.returnValue = String(value);
    if (this.contains(this.$doc.$focused) || !this.$doc.$focused) this.$doc.$focus(this.$back?.isConnected ? this.$back : null);
    later(() => this.dispatchEvent(new Event('close')));
  }
  /** `cancel` may refuse it. */
  requestClose(value) { if (this.dispatchEvent(new Event('cancel', { cancelable: true }))) this.close(value); }
}
says(HTMLDialogElement, { flags: 'open' });

export class HTMLTemplateElement extends HTMLElement {
  get content() { return (this.$content ||= this.$doc.createDocumentFragment()); }
  get $inside() { return this.content; }
  $copied(copy, deep) { if (deep) for (const one of this.content.childNodes) copy.content.append(one.cloneNode(true)); }
}
export class HTMLTableElement extends HTMLElement {
  get rows() { return this.querySelectorAll('tr'); }
  get tBodies() { return this.children.filter(one => one.localName === 'tbody'); }
}
export class HTMLTableSectionElement extends HTMLElement { get rows() { return this.children; } }
export class HTMLTableRowElement extends HTMLElement { get cells() { return this.children; } }
export class HTMLLIElement extends HTMLElement {}
says(HTMLLIElement, { numbers: 'value' });
class Other extends HTMLElement {}
export const HTMLDivElement = Other, HTMLSpanElement = Other, HTMLParagraphElement = Other, HTMLHeadingElement = Other, HTMLPreElement = Other, HTMLUListElement = Other, HTMLOListElement = Other;

/** The class of each tag; every other one is a plain HTML element. */
export const KINDS = {
  a: HTMLAnchorElement, area: HTMLAreaElement, base: HTMLBaseElement, link: HTMLLinkElement, meta: HTMLMetaElement, script: HTMLScriptElement, style: HTMLStyleElement, img: HTMLImageElement, canvas: HTMLCanvasElement, iframe: HTMLIFrameElement,
  button: HTMLButtonElement, input: HTMLInputElement, textarea: HTMLTextAreaElement, select: HTMLSelectElement, option: HTMLOptionElement, label: HTMLLabelElement, form: HTMLFormElement,
  fieldset: HTMLFieldSetElement, output: HTMLOutputElement, progress: HTMLProgressElement, details: HTMLDetailsElement, summary: Summary, dialog: HTMLDialogElement, template: HTMLTemplateElement,
  table: HTMLTableElement, thead: HTMLTableSectionElement, tbody: HTMLTableSectionElement, tfoot: HTMLTableSectionElement, tr: HTMLTableRowElement, li: HTMLLIElement, div: HTMLDivElement, span: HTMLSpanElement, p: HTMLParagraphElement, pre: HTMLPreElement, ul: HTMLUListElement, ol: HTMLOListElement,
};
