// Events, and their way: from the window down to the element, then up again (DOM Standard, 2.9).

/** What a script's mistake becomes: said in the console, and to the window's `error`. The rest of the page goes on. */
export const mistakes = { report: error => console.error(error) };

export class Event {
  constructor(type, { bubbles = false, cancelable = false, composed = false } = {}) {
    Object.assign(this, { type: String(type), bubbles, cancelable, composed, target: null, currentTarget: null, eventPhase: 0, defaultPrevented: false, isTrusted: false, timeStamp: performance.now() });
  }
  preventDefault() { if (this.cancelable && !this.$passive) this.defaultPrevented = true; }
  stopPropagation() { this.$stopped = true; }
  stopImmediatePropagation() { this.$stopped = this.$ended = true; }
  composedPath() { return this.$path ? [...this.$path] : []; }
  get srcElement() { return this.target; }
  get returnValue() { return !this.defaultPrevented; }
  set returnValue(value) { if (!value) this.preventDefault(); }
  get cancelBubble() { return !!this.$stopped; }
  set cancelBubble(value) { if (value) this.$stopped = true; }
}

/** A kind of event: the one it comes from, and its own fields with what they are when nothing is said. */
const kind = (name, parent, fields) => ({ [name]: class extends parent {
  constructor(type, init = {}) {
    super(type, init);
    for (const field in fields) this[field] = init[field] ?? fields[field];
  }
} })[name];

const KEYS = { ctrlKey: false, shiftKey: false, altKey: false, metaKey: false };
export const UIEvent = kind('UIEvent', Event, { detail: 0, view: null });
export class MouseEvent extends kind('MouseEvent', UIEvent, { ...KEYS, clientX: 0, clientY: 0, screenX: 0, screenY: 0, movementX: 0, movementY: 0, button: 0, buttons: 0, relatedTarget: null }) {
  get x() { return this.clientX; }
  get y() { return this.clientY; }
  get pageX() { return this.clientX + scrollX; }
  get pageY() { return this.clientY + scrollY; }
  get offsetX() { return this.$inside('left', 'clientX', 'clientLeft'); }
  get offsetY() { return this.$inside('top', 'clientY', 'clientTop'); }
  $inside(side, point, border) { return this.target?.getBoundingClientRect ? this[point] - this.target.getBoundingClientRect()[side] - this.target[border] : this[point]; }
  getModifierState(key) { return !!this[{ Control: 'ctrlKey', Shift: 'shiftKey', Alt: 'altKey', Meta: 'metaKey' }[key]]; }
}
export const PointerEvent = kind('PointerEvent', MouseEvent, { pointerId: 1, pointerType: 'mouse', isPrimary: true, width: 1, height: 1, pressure: 0, tiltX: 0, tiltY: 0 });
export const WheelEvent = Object.assign(kind('WheelEvent', MouseEvent, { deltaX: 0, deltaY: 0, deltaZ: 0, deltaMode: 0 }), { DOM_DELTA_PIXEL: 0, DOM_DELTA_LINE: 1, DOM_DELTA_PAGE: 2 });
export const KeyboardEvent = kind('KeyboardEvent', UIEvent, { ...KEYS, key: '', code: '', location: 0, repeat: false, isComposing: false, keyCode: 0, which: 0 });
KeyboardEvent.prototype.getModifierState = MouseEvent.prototype.getModifierState;
export const InputEvent = kind('InputEvent', UIEvent, { data: null, inputType: '', isComposing: false });
export const CompositionEvent = kind('CompositionEvent', UIEvent, { data: '' });
export const FocusEvent = kind('FocusEvent', UIEvent, { relatedTarget: null });
export const CustomEvent = kind('CustomEvent', Event, { detail: null });
export const SubmitEvent = kind('SubmitEvent', Event, { submitter: null });
export const ToggleEvent = kind('ToggleEvent', Event, { oldState: '', newState: '' });
export const ErrorEvent = kind('ErrorEvent', Event, { message: '', filename: '', lineno: 0, colno: 0, error: null });
export const MessageEvent = kind('MessageEvent', Event, { data: null, origin: '', source: null });
export const StorageEvent = kind('StorageEvent', Event, { key: null, oldValue: null, newValue: null, url: '' });
export const PopStateEvent = kind('PopStateEvent', Event, { state: null });
export const HashChangeEvent = kind('HashChangeEvent', Event, { oldURL: '', newURL: '' });
export const PageTransitionEvent = kind('PageTransitionEvent', Event, { persisted: false });
export const TransitionEvent = kind('TransitionEvent', Event, { propertyName: '', elapsedTime: 0, pseudoElement: '' });
export const AnimationEvent = kind('AnimationEvent', Event, { animationName: '', elapsedTime: 0, pseudoElement: '' });
export const MediaQueryListEvent = kind('MediaQueryListEvent', Event, { media: '', matches: false });
export const ClipboardEvent = kind('ClipboardEvent', Event, { clipboardData: null });

const captures = options => (typeof options === 'object' && options ? !!options.capture : !!options);

/** What can be listened to: the nodes, the window, a media query. `$above(event)`: where its events go up to; `$as`: what a script sees in its place. */
export class Target {
  addEventListener(type, listener, options) {
    if (!listener) return;
    const capture = captures(options), { once = false, passive, signal } = Object(options), all = (this.$listeners ||= new Map());
    if (signal?.aborted) return;
    if (!all.has(type)) all.set(type, []);
    if (all.get(type).some(one => one.listener === listener && one.capture === capture)) return;
    all.get(type).push({ listener, capture, once, passive });
    signal?.addEventListener('abort', () => this.removeEventListener(type, listener, capture), { once: true });
  }
  removeEventListener(type, listener, options) {
    const list = this.$listeners?.get(type), capture = captures(options);
    if (list) this.$listeners.set(type, list.filter(one => one.listener !== listener || one.capture !== capture));
  }
  /** `onclick = f`: one more listener, at the place of the first one given. */
  $handler(type) { return this.$listeners?.get(type)?.find(one => one.handler)?.listener || null; }
  $setHandler(type, listener) {
    const list = this.$listeners?.get(type), old = list?.find(one => one.handler);
    if (typeof listener !== 'function') return void (old && this.$listeners.set(type, list.filter(one => one !== old)));
    if (old) return void (old.listener = listener);
    this.addEventListener(type, listener);
    this.$listeners.get(type).at(-1).handler = true;
  }
  /** Whoever listens outside a shadow tree sees its host in place of what is inside. */
  dispatchEvent(event) {
    const path = [], seen = at => at.$as || at;
    for (let at = this, from = this, above; at; at = above) {
      path.push([at, from]);
      above = at.$above(event);
      if (at.$host) from = above;
    }
    Object.assign(event, { $path: path.map(([at]) => seen(at)), $stopped: false, $ended: false });
    const visit = (at, from, capture) => {
      if (event.$stopped) return;
      Object.assign(event, { target: seen(from), currentTarget: seen(at), eventPhase: at === from ? 2 : capture ? 1 : 3 });
      hear(at, event, capture);
    };
    for (const [at, from] of path.toReversed()) visit(at, from, true);
    for (const [at, from] of path) if (event.bubbles || at === from) visit(at, from, false);
    Object.assign(event, { target: seen(path.at(-1)[1]), currentTarget: null, eventPhase: 0, $path: null });
    return !event.defaultPrevented;
  }
  $above() { return null; }
}

function hear(target, event, capture) {
  target.$prepare?.(event.type);
  for (const one of target.$listeners?.get(event.type) || []) {
    if (one.capture !== capture || !target.$listeners.get(event.type).includes(one)) continue;
    if (one.once) target.removeEventListener(event.type, one.listener, one.capture);
    event.$passive = one.passive;
    try {
      const answer = typeof one.listener === 'function' ? one.listener.call(event.currentTarget, event) : one.listener.handleEvent(event);
      if (one.handler && answer === false) event.preventDefault();
    } catch (error) { mistakes.report(error); }
    event.$passive = false;
    if (event.$ended) return;
  }
}

/** `onclick`, `oninput`…: a property for each, on a class. */
export function handlers(Class, types) {
  for (const type of types.split(' ')) {
    Object.defineProperty(Class.prototype, 'on' + type, {
      get() { this.$prepare?.(type); return this.$handler(type); },
      set(listener) { this.$setHandler(type, listener); },
      configurable: true,
    });
  }
}
