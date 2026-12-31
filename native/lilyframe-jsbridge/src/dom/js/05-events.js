  // ---- Events: Event and its interfaces, listeners, the DOM Standard's dispatch, event handlers, AbortController. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global allowConstruct:writable */

  const eventState = shared.eventState || (shared.eventState = new WeakMap());
  const eventTrusted = shared.eventTrusted || (shared.eventTrusted = new WeakSet());
  const isTrustedGetter = function () { return eventTrusted.has(this); };
  const state = (e) => {
    const s = eventState.get(e);
    if (!s) throw new TypeError('Illegal invocation');
    return s;
  };
  let timeOrigin = 0;
  class Event {
    constructor(type, init) {
      if (arguments.length === 0) throw new TypeError("Failed to construct 'Event': 1 argument required, but only 0 present.");
      if (init !== undefined && init !== null && typeof init !== 'object' && typeof init !== 'function') throw new TypeError("The event's init is not an object.");
      init = init || {};
      eventState.set(this, {
        type: String(type), bubbles: !!init.bubbles, cancelable: !!init.cancelable, composed: !!init.composed,
        target: null, relatedTarget: null, currentTarget: null, eventPhase: 0, stop: false, stopImmediate: false,
        canceled: false, passive: false, dispatching: false, initialized: true, path: [], timeStamp: G.performance ? G.performance.now() : 0,
        returnValueLegacy: true, iface: 'Event',
      });
      Object.defineProperty(this, 'isTrusted', { get: isTrustedGetter, enumerable: true, configurable: false });
    }
    get type() { return state(this).type; }
    get target() { return state(this).target; }
    get srcElement() { return state(this).target; }
    get currentTarget() { return state(this).currentTarget; }
    composedPath() {
      const s = state(this);
      const path = s.path;
      if (!path.length) return [];
      const currentTarget = s.currentTarget;
      const out = [currentTarget];
      let currentIndex = 0;
      let targetLevel = 0;
      for (let index = path.length - 1; index >= 0; index--) {
        if (path[index].rootOfClosedTree) targetLevel++;
        if (path[index].invocationTarget === currentTarget) { currentIndex = index; break; }
        if (path[index].slotInClosedTree) targetLevel--;
      }
      let level = targetLevel, max = targetLevel;
      for (let index = currentIndex - 1; index >= 0; index--) {
        if (path[index].rootOfClosedTree) level++;
        if (level <= max) out.unshift(path[index].invocationTarget);
        if (path[index].slotInClosedTree) { level--; if (level < max) max = level; }
      }
      level = targetLevel;
      max = targetLevel;
      for (let index = currentIndex + 1; index < path.length; index++) {
        if (path[index].slotInClosedTree) level++;
        if (level <= max) out.push(path[index].invocationTarget);
        if (path[index].rootOfClosedTree) { level--; if (level < max) max = level; }
      }
      return out;
    }
    get eventPhase() { return state(this).eventPhase; }
    stopPropagation() { state(this).stop = true; }
    get cancelBubble() { return state(this).stop; }
    set cancelBubble(v) { if (v) state(this).stop = true; }
    stopImmediatePropagation() { const s = state(this); s.stop = true; s.stopImmediate = true; }
    get bubbles() { return state(this).bubbles; }
    get cancelable() { return state(this).cancelable; }
    get returnValue() { return !state(this).canceled; }
    set returnValue(v) { if (!v) cancel(this); }
    preventDefault() { cancel(this); }
    get defaultPrevented() { return state(this).canceled; }
    get composed() { return state(this).composed; }
    get timeStamp() { return state(this).timeStamp; }
    initEvent(type, bubbles = false, cancelable = false) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'initEvent': 1 argument required, but only 0 present.");
      const s = state(this);
      if (s.dispatching) return;
      s.initialized = true;
      s.stop = s.stopImmediate = s.canceled = false;
      eventTrusted.delete(this);
      s.target = null;
      s.type = String(type);
      s.bubbles = !!bubbles;
      s.cancelable = !!cancelable;
    }
  }
  constants(Event, { NONE: 0, CAPTURING_PHASE: 1, AT_TARGET: 2, BUBBLING_PHASE: 3 });
  function cancel(event) {
    const s = state(event);
    if (s.cancelable && !s.passive) s.canceled = true;
  }

  // An interface of events: its init dictionary's members (their defaults say their types).
  const MOUSE_INTERFACES = new Set(['MouseEvent', 'PointerEvent', 'WheelEvent', 'DragEvent']);
  function eventInterface(name, base, members, extra) {
    const keys = Object.keys(members);
    const cls = {
      [name]: class extends base {
        constructor(type, init) {
          if (arguments.length === 0) throw new TypeError(`Failed to construct '${name}': 1 argument required, but only 0 present.`);
          super(type, init);
          const s = eventState.get(this);
          s.iface = name;
          init = init || {};
          for (const k of keys) {
            const d = members[k];
            const v = init[k];
            if (k === 'view' && v !== undefined && v !== null && v !== G && !isFrameWindow(v)) throw new TypeError("The view is not a Window.");
            s[k] = v === undefined ? d : typeof d === 'boolean' ? !!v : typeof d === 'number' ? convertNumber(v, k) : typeof d === 'string' ? String(v) : v;
          }
        }
      },
    }[name];
    for (const k of keys)
      Object.defineProperty(cls.prototype, k, { get() { return state(this)[k]; }, enumerable: true, configurable: true });
    if (extra) Object.assign(cls.prototype, extra);
    G[name] = cls;
    return cls;
  }
  let isFrameWindow = (_value) => false;
  function convertNumber(v, key) {
    const n = Number(v);
    if (['detail', 'button', 'buttons', 'location', 'charCode', 'keyCode', 'which', 'pointerId', 'deltaMode', 'lineno', 'colno', 'twist', 'tiltX', 'tiltY'].includes(key)) return n | 0;
    if (!Number.isFinite(n) && !['deltaX', 'deltaY', 'deltaZ', 'elapsedTime'].includes(key)) throw new TypeError(`The provided ${key} is not a finite number.`);
    return n;
  }
  const modifiers = { ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, modifierAltGraph: false, modifierCapsLock: false,
    modifierFn: false, modifierFnLock: false, modifierHyper: false, modifierNumLock: false, modifierScrollLock: false, modifierSuper: false,
    modifierSymbol: false, modifierSymbolLock: false };
  const getModifierState = function (key) {
    const s = state(this);
    switch (String(key)) {
      case 'Control': return s.ctrlKey;
      case 'Shift': return s.shiftKey;
      case 'Alt': return s.altKey;
      case 'Meta': return s.metaKey;
      case 'AltGraph': return s.modifierAltGraph;
      case 'CapsLock': return s.modifierCapsLock;
      case 'NumLock': return s.modifierNumLock;
      case 'ScrollLock': return s.modifierScrollLock;
      case 'Fn': return s.modifierFn;
      case 'Super': return s.modifierSuper;
      case 'Symbol': return s.modifierSymbol;
    }
    return false;
  };
  const CustomEvent = eventInterface('CustomEvent', Event, { detail: null }, {
    initCustomEvent(type, bubbles = false, cancelable = false, detail = null) {
      if (arguments.length === 0) throw new TypeError("Failed to execute 'initCustomEvent': 1 argument required, but only 0 present.");
      const s = state(this);
      if (s.dispatching) return;
      this.initEvent(type, bubbles, cancelable);
      s.detail = detail;
    },
  });
  const UIEvent = eventInterface('UIEvent', Event, { view: null, detail: 0, which: 0 }, {
    initUIEvent(type, bubbles = false, cancelable = false, view = null, detail = 0) {
      const s = state(this);
      if (s.dispatching) return;
      this.initEvent(type, bubbles, cancelable);
      s.view = view;
      s.detail = detail | 0;
    },
  });
  const MouseEvent = eventInterface('MouseEvent', UIEvent, { screenX: 0, screenY: 0, clientX: 0, clientY: 0, ...modifiers, button: 0,
    buttons: 0, relatedTarget: null, movementX: 0, movementY: 0 }, {
    getModifierState,
    initMouseEvent(type, bubbles = false, cancelable = false, view = null, detail = 0, screenX = 0, screenY = 0, clientX = 0, clientY = 0,
      ctrlKey = false, altKey = false, shiftKey = false, metaKey = false, button = 0, relatedTarget = null) {
      const s = state(this);
      if (s.dispatching) return;
      this.initUIEvent(type, bubbles, cancelable, view, detail);
      Object.assign(s, { screenX: +screenX, screenY: +screenY, clientX: +clientX, clientY: +clientY, ctrlKey: !!ctrlKey, altKey: !!altKey,
        shiftKey: !!shiftKey, metaKey: !!metaKey, button: button | 0, relatedTarget });
    },
  });
  // (pageX, pageY: from the document's corner, the window's scroll counted.)
  for (const [k, from, axis] of [['pageX', 'clientX', 'x'], ['pageY', 'clientY', 'y']])
    Object.defineProperty(MouseEvent.prototype, k, { get() { return state(this)[from] + windowScroll[axis]; }, enumerable: true, configurable: true });
  for (const [k, from] of [['x', 'clientX'], ['y', 'clientY'], ['layerX', 'clientX'], ['layerY', 'clientY']])
    Object.defineProperty(MouseEvent.prototype, k, { get() { return state(this)[from]; }, enumerable: true, configurable: true });
  Object.defineProperty(MouseEvent.prototype, 'relatedTarget', { get() { return state(this).relatedTarget; }, enumerable: true, configurable: true });
  for (const [k, axis] of [['offsetX', 'clientX'], ['offsetY', 'clientY']])
    Object.defineProperty(MouseEvent.prototype, k, {
      get() {
        const s = state(this);
        const t = s.target && idOf(s.target);
        if (!t || N.kind(t) !== 1) return s[axis];
        const r = boxOf(t);
        return s[axis] - (axis === 'clientX' ? r.left : r.top);
      },
      enumerable: true, configurable: true,
    });
  Object.defineProperty(MouseEvent.prototype, 'which', { get() { const s = state(this); return s.which || s.button + 1; }, enumerable: true, configurable: true });
  const coalescedMoves = new WeakMap(); // the user's pointermove -> the move it stands for
  const PointerEvent = eventInterface('PointerEvent', MouseEvent, { pointerId: 0, width: 1, height: 1, pressure: 0, tangentialPressure: 0,
    tiltX: 0, tiltY: 0, twist: 0, altitudeAngle: Math.PI / 2, azimuthAngle: 0, pointerType: '', isPrimary: false, persistentDeviceId: 0 }, {
    // The user's move: the moves it stands for, one here (the host gives a move a frame). A script's event: none.
    getCoalescedEvents() {
      const move = coalescedMoves.get(this);
      if (!move) return [];
      eventTrusted.add(move);
      state(move).target = state(this).target;
      return [move];
    },
    getPredictedEvents() { return []; },
  });
  eventInterface('WheelEvent', MouseEvent, { deltaX: 0, deltaY: 0, deltaZ: 0, deltaMode: 0 });
  constants(G.WheelEvent, { DOM_DELTA_PIXEL: 0, DOM_DELTA_LINE: 1, DOM_DELTA_PAGE: 2 });
  eventInterface('DragEvent', MouseEvent, { dataTransfer: null });
  const KeyboardEvent = eventInterface('KeyboardEvent', UIEvent, { key: '', code: '', location: 0, ...modifiers, repeat: false,
    isComposing: false, charCode: 0, keyCode: 0 }, {
    getModifierState,
    initKeyboardEvent(type, bubbles = false, cancelable = false, view = null, key = '', location = 0, ctrlKey = false, altKey = false,
      shiftKey = false, metaKey = false) {
      const s = state(this);
      if (s.dispatching) return;
      this.initUIEvent(type, bubbles, cancelable, view, 0);
      Object.assign(s, { key: String(key), location: location | 0, ctrlKey: !!ctrlKey, altKey: !!altKey, shiftKey: !!shiftKey, metaKey: !!metaKey });
    },
  });
  constants(KeyboardEvent, { DOM_KEY_LOCATION_STANDARD: 0, DOM_KEY_LOCATION_LEFT: 1, DOM_KEY_LOCATION_RIGHT: 2, DOM_KEY_LOCATION_NUMPAD: 3 });
  Object.defineProperty(KeyboardEvent.prototype, 'which', { get() { const s = state(this); return s.which || s.keyCode || s.charCode; }, enumerable: true, configurable: true });
  const FocusEvent = eventInterface('FocusEvent', UIEvent, { relatedTarget: null });
  eventInterface('InputEvent', UIEvent, { data: null, isComposing: false, inputType: '', dataTransfer: null }, {
    // (Those of the user's edit it asks about: 0897-editing.js.)
    getTargetRanges() { return [...(targetRanges.get(this) || [])]; },
  });
  eventInterface('CompositionEvent', UIEvent, { data: '' });
  const TouchEvent = eventInterface('TouchEvent', UIEvent, { touches: [], targetTouches: [], changedTouches: [], ...modifiers }, { getModifierState });
  class Touch {
    constructor(init) {
      if (init?.identifier === undefined || !init.target) throw new TypeError('A touch needs an identifier and target.');
      this.identifier = init.identifier | 0;
      this.target = init.target;
      for (const key of ['clientX', 'clientY', 'pageX', 'pageY', 'screenX', 'screenY', 'radiusX', 'radiusY', 'rotationAngle', 'force'])
        this[key] = convertNumber(init[key] ?? 0, key);
      Object.freeze(this);
    }
    get [Symbol.toStringTag]() { return 'Touch'; }
  }
  class TouchList {
    constructor() { throw new TypeError('Illegal constructor'); }
    item(index) { return this[index >>> 0] ?? null; }
    *[Symbol.iterator]() { for (let i = 0; i < this.length; i++) yield this[i]; }
    get [Symbol.toStringTag]() { return 'TouchList'; }
  }
  function touchList(point) {
    const list = Object.create(TouchList.prototype);
    if (point) list[0] = point;
    list.length = point ? 1 : 0;
    return Object.freeze(list);
  }
  Object.assign(G, { Touch, TouchList });
  const ErrorEvent = eventInterface('ErrorEvent', Event, { message: '', filename: '', lineno: 0, colno: 0, error: undefined });
  const PromiseRejectionEvent = eventInterface('PromiseRejectionEvent', Event, { promise: undefined, reason: undefined });
  const MessageEvent = eventInterface('MessageEvent', Event, { data: null, origin: '', lastEventId: '', source: null, ports: [] }, {
    initMessageEvent(type, bubbles = false, cancelable = false, data = null, origin = '', lastEventId = '', source = null, ports = []) {
      const s = state(this);
      if (s.dispatching) return;
      this.initEvent(type, bubbles, cancelable);
      Object.assign(s, { data, origin: String(origin), lastEventId: String(lastEventId), source, ports: Object.freeze([...ports]) });
    },
  });
  // A message a postMessage delivers carries its data as it was given, `undefined` included: Blink makes its event
  // from the message's SerializedScriptValue (MessageEvent::Create, message_event.cc). Only the constructor's
  // MessageEventInit (`any data = null`, message_event_init.idl) turns a missing or undefined data into null.
  function postedMessage(type, init) {
    const e = new MessageEvent(type, init);
    state(e).data = init.data;
    return e;
  }
  const HashChangeEvent = eventInterface('HashChangeEvent', Event, { oldURL: '', newURL: '' });
  const PopStateEvent = eventInterface('PopStateEvent', Event, { state: null, hasUAVisualTransition: false });
  const StorageEvent = eventInterface('StorageEvent', Event, { key: null, oldValue: null, newValue: null, url: '', storageArea: null });
  const ProgressEvent = eventInterface('ProgressEvent', Event, { lengthComputable: false, loaded: 0, total: 0 });
  eventInterface('AnimationEvent', Event, { animationName: '', elapsedTime: 0, pseudoElement: '' });
  eventInterface('TransitionEvent', Event, { propertyName: '', elapsedTime: 0, pseudoElement: '' });
  const SubmitEvent = eventInterface('SubmitEvent', Event, { submitter: null });
  eventInterface('FormDataEvent', Event, { formData: null });
  const ToggleEvent = eventInterface('ToggleEvent', Event, { oldState: '', newState: '', source: null });
  const PageTransitionEvent = eventInterface('PageTransitionEvent', Event, { persisted: false });
  const PageRevealEvent = eventInterface('PageRevealEvent', Event, { viewTransition: null });
  const PageSwapEvent = eventInterface('PageSwapEvent', Event, { activation: null, viewTransition: null });
  const BeforeUnloadEvent = eventInterface('BeforeUnloadEvent', Event, {});
  eventInterface('CloseEvent', Event, { wasClean: false, code: 0, reason: '' });
  eventInterface('ClipboardEvent', Event, { clipboardData: null });
  eventInterface('SecurityPolicyViolationEvent', Event, { documentURI: '', blockedURI: '', violatedDirective: '', effectiveDirective: '',
    originalPolicy: '', disposition: 'enforce', statusCode: 0 });
  eventInterface('MediaQueryListEvent', Event, { media: '', matches: false });
  const WindowControlsOverlayGeometryChangeEvent = eventInterface('WindowControlsOverlayGeometryChangeEvent', Event, { titlebarAreaRect: null, visible: false });
  eventInterface('DeviceMotionEvent', Event, { acceleration: null, accelerationIncludingGravity: null, rotationRate: null, interval: 0 });
  eventInterface('DeviceOrientationEvent', Event, { alpha: null, beta: null, gamma: null, absolute: false });
  eventInterface('GamepadEvent', Event, { gamepad: null });
  eventInterface('TextEvent', UIEvent, { data: '' }, {
    initTextEvent(type, bubbles = false, cancelable = false, view = null, data = 'undefined') {
      const s = state(this);
      if (s.dispatching) return;
      this.initUIEvent(type, bubbles, cancelable, view, 0);
      s.data = String(data);
    },
  });

  // document.createEvent's interfaces (legacy names in lower case).
  function createLegacyEvent(name) {
    const map = { beforeunloadevent: 'BeforeUnloadEvent', compositionevent: 'CompositionEvent', customevent: 'CustomEvent',
      devicemotionevent: 'DeviceMotionEvent', deviceorientationevent: 'DeviceOrientationEvent', dragevent: 'DragEvent', event: 'Event', events: 'Event',
      focusevent: 'FocusEvent', hashchangeevent: 'HashChangeEvent', htmlevents: 'Event', keyboardevent: 'KeyboardEvent',
      messageevent: 'MessageEvent', mouseevent: 'MouseEvent', mouseevents: 'MouseEvent', storageevent: 'StorageEvent',
      svgevents: 'Event', textevent: 'TextEvent', touchevent: 'TouchEvent', uievent: 'UIEvent', uievents: 'UIEvent' };
    const cls = map[asciiLower(name)];
    if (!cls) throw fail('NotSupportedError', `'${name}' is not a supported event interface.`);
    const C = cls === 'Event' ? Event : G[cls];
    const e = new C('');
    state(e).initialized = false;
    state(e).timeStamp = G.performance ? G.performance.now() : 0;
    return e;
  }

  // ---- Listeners. ----

  const handlersScanned = shared.handlersScanned || (shared.handlersScanned = new Set());
  function materializeHandlers(target) {
    const id = idOf(target);
    if (id !== undefined) materializeHandlersOf(id);
  }
  function materializeHandlersOf(id) {
    if (N.kind(id) !== 1 || handlersScanned.has(id)) return;
    handlersScanned.add(id);
    for (let i = 0, n = N.attrCount(id); i < n; i++) {
      const q = N.attrAt(id, i, 4);
      if (q.length > 2 && q.charCodeAt(0) === 111 && q.charCodeAt(1) === 110) handlerAttributeChanged(id, N.attrAt(id, i, 2), N.attrAt(id, i, 0) || null, N.attrAt(id, i, 3));
    }
  }

  const listeners = shared.listeners || (shared.listeners = new WeakMap()); // target -> [listener]
  // Whether a capturing listener of the type was ever added, on any target of any realm of the page (listeners are all
  // added below, handlers' and observables' too): true for good, a removal is not looked for (fireLoadOrError).
  const everCaptured = shared.everCaptured || (shared.everCaptured = { __proto__: null, load: false, error: false });
  // Which of the host's CSS events a listener was ever added for, on any target of any realm of the page (under its old name
  // too), a bit each: the host sends the others to nobody (scripts.rs, `css_events`). True for good, as `everCaptured`.
  const CSS_EVENTS = { __proto__: null, animationstart: 1, webkitAnimationStart: 1, animationiteration: 2, webkitAnimationIteration: 2, animationend: 4,
    webkitAnimationEnd: 4, animationcancel: 8, transitionrun: 16, transitionstart: 32, transitionend: 64, webkitTransitionEnd: 64, transitioncancel: 128 };
  if (shared.cssHeard === undefined) shared.cssHeard = 0;
  // Where a wheel may be refused: the elements such a listener was ever added to, or everywhere (the window, a document, its
  // root or its body). The host asks as a trackpad's gesture scrolls the page, which its window moves elsewhere at once.
  const wheelRefusers = shared.wheelRefusers || (shared.wheelRefusers = { everywhere: false, on: new Set() });
  function mayRefuseWheel(target) {
    const id = idOf(target);
    if (id === undefined ? target === G : defaultPassive(target, 'wheel')) wheelRefusers.everywhere = true;
    else if (id !== undefined) wheelRefusers.on.add(id);
  }
  // The handlers of these elements' attributes and of those around them (`ontransitionend`), made before their events are.
  function lookForHandlers(hostIds) {
    const seen = new Set();
    for (const h of hostIds) {
      for (let n = N.byHostId(+h); n && !seen.has(n); n = shadowRoots.has(n) ? shadowRoots.get(n).host : (shadowOf.size && findSlot(n)) || N.parent(n)) {
        seen.add(n);
        materializeHandlersOf(n);
      }
    }
  }
  function flatten(options) {
    if (options === null || (typeof options !== 'object' && typeof options !== 'function')) return { capture: !!options };
    return { capture: !!options.capture, passive: options.passive, once: !!options.once, signal: options.signal };
  }
  function defaultPassive(target, type) {
    if (!['touchstart', 'touchmove', 'wheel', 'mousewheel'].includes(type)) return false;
    if (target === G) return true;
    const id = idOf(target);
    if (id === undefined) return false;
    return N.kind(id) === 9 || (N.kind(id) === 1 && (id === documentElementOf(N.owner(id)) || id === bodyOf(N.owner(id))));
  }
  function addListener(target, type, callback, options) {
    target = target ?? G;
    const o = flatten(options);
    if (o.signal !== undefined && !(o.signal instanceof AbortSignal)) throw new TypeError("The signal is not an AbortSignal.");
    if (callback === null || callback === undefined) return;
    if (typeof callback !== 'function' && typeof callback !== 'object') throw new TypeError("The listener is not an object or a function.");
    materializeHandlers(target);
    if (o.signal && o.signal.aborted) return;
    type = String(type);
    let list = listeners.get(target);
    if (!list) listeners.set(target, (list = []));
    if (list.some((l) => l.type === type && l.callback === callback && l.capture === o.capture)) return;
    const listener = { type, callback, capture: o.capture, passive: o.passive === undefined ? defaultPassive(target, type) : !!o.passive, once: o.once, removed: false };
    list.push(listener);
    if (o.capture && everCaptured[type] === false) everCaptured[type] = true;
    if (o.signal) abortAlgorithms(o.signal).push(() => removeListenerObject(target, listener));
    if (CSS_EVENTS[type]) shared.cssHeard |= CSS_EVENTS[type];
    if (!listener.passive && (type === 'wheel' || type === 'mousewheel')) mayRefuseWheel(target);
    listenersChanged(target, type);
  }
  function removeListenerObject(target, listener) {
    const list = listeners.get(target);
    if (!list) return;
    const i = list.indexOf(listener);
    if (i >= 0) {
      listener.removed = true;
      list.splice(i, 1);
    }
  }
  function removeListener(target, type, callback, options) {
    target = target ?? G;
    const capture = options === null || (typeof options !== 'object' && typeof options !== 'function') ? !!options : !!options.capture;
    const list = listeners.get(target);
    if (!list) return;
    const l = list.find((x) => x.type === String(type) && x.callback === callback && x.capture === capture);
    if (l) removeListenerObject(target, l);
  }
  let listenersChanged = () => {};

  // ---- Dispatch (the DOM Standard's algorithm). ----

  function rootOf(target) { const id = idOf(target); return id === undefined ? 0 : N.root(id); }
  // A retargeted against B: A's shadow-including ancestors until one whose root is B's shadow-including ancestor.
  function retarget(a, b) {
    for (;;) {
      const id = idOf(a);
      if (id === undefined) return a;
      const root = N.root(id);
      if (!shadowRoots.has(root)) return a;
      const bid = idOf(b);
      if (bid !== undefined && shadowIncludingInclusiveAncestor(root, bid)) return a;
      a = wrap(shadowRoots.get(root).host);
    }
  }
  function shadowIncludingInclusiveAncestor(a, b) {
    for (let n = b; n; ) {
      if (n === a) return true;
      const p = N.parent(n);
      if (p) { n = p; continue; }
      const s = shadowRoots.get(n);
      n = s ? s.host : 0;
    }
    return false;
  }
  function getTheParent(target, event, path) {
    if (target === G) return null;
    const id = idOf(target);
    // (IndexedDB's: a request's parent is its transaction, a transaction's its connection)
    if (id === undefined) return idbParent(target);
    const kind = N.kind(id);
    if (kind === 9) return state(event).type === 'load' || id !== N.main() ? null : G;
    if (shadowRoots.has(id)) {
      const first = path[0] && idOf(path[0].invocationTarget);
      if (!state(event).composed && first !== undefined && N.root(first) === id) return null;
      return wrap(shadowRoots.get(id).host);
    }
    const slot = shadowOf.size ? findSlot(id) : 0;
    if (slot) return wrap(slot);
    return wrap(N.parent(id));
  }
  function appendToPath(event, target, shadowAdjusted, relatedTarget, slotInClosedTree, path) {
    materializeHandlers(target);
    const id = idOf(target);
    const root = id === undefined ? 0 : N.root(id);
    const inShadow = !!(root && shadowRoots.has(root));
    const rootOfClosedTree = !!(id !== undefined && shadowRoots.has(id) && shadowRoots.get(id).mode === 'closed');
    path.push({ invocationTarget: target, inShadow, shadowAdjusted, relatedTarget, rootOfClosedTree, slotInClosedTree });
  }
  function dispatch(target, event, legacyOverride) {
    const s = state(event);
    s.dispatching = true;
    const targetOverride = legacyOverride ? wrap(N.main()) : target;
    let activationTarget = null;
    let relatedTarget = s.relatedTarget ? retarget(s.relatedTarget, target) : null;
    let clearTargets = false;
    const path = [];
    if (target !== relatedTarget || target === s.relatedTarget) {
      appendToPath(event, target, targetOverride, relatedTarget, false, path);
      const isActivation = MOUSE_INTERFACES.has(s.iface) && s.type === 'click';
      if (isActivation && idOf(target) !== undefined) activationTarget = activationOf(idOf(target)) ? target : null;
      let parent = getTheParent(target, event, path);
      while (parent) {
        relatedTarget = s.relatedTarget ? retarget(s.relatedTarget, parent) : null;
        // (A parent that is no node, IndexedDB's transaction or connection, keeps the target as browsers do.)
        if (parent === G || idOf(parent) === undefined || shadowIncludingInclusiveAncestor(rootOf(target), idOf(parent))) {
          if (isActivation && s.bubbles && !activationTarget && parent !== G && activationOf(idOf(parent))) activationTarget = parent;
          appendToPath(event, parent, null, relatedTarget, false, path);
        } else if (parent === relatedTarget) parent = null;
        else {
          target = parent;
          if (isActivation && s.bubbles && !activationTarget && activationOf(idOf(target))) activationTarget = target;
          appendToPath(event, parent, target, relatedTarget, false, path);
        }
        if (parent) parent = getTheParent(parent, event, path);
      }
      let clearStruct = null;
      for (let i = path.length - 1; i >= 0; i--) if (path[i].shadowAdjusted !== null) { clearStruct = path[i]; break; }
      clearTargets = !!clearStruct && [clearStruct.shadowAdjusted, clearStruct.relatedTarget].some((t) => {
        const id = idOf(t);
        return id !== undefined && shadowRoots.has(N.root(id));
      });
      let activation = null;
      if (activationTarget) {
        activation = activationOf(idOf(activationTarget));
        if (activation && activation.pre) activation.pre(event);
      }
      s.path = path;
      for (let i = path.length - 1; i >= 0; i--) {
        s.eventPhase = path[i].shadowAdjusted !== null ? 2 : 1;
        invoke(path, i, event, 'capturing');
      }
      for (let i = 0; i < path.length; i++) {
        if (path[i].shadowAdjusted !== null) s.eventPhase = 2;
        else {
          if (!s.bubbles) continue;
          s.eventPhase = 3;
        }
        invoke(path, i, event, 'bubbling');
      }
      s.eventPhase = 0;
      s.currentTarget = null;
      s.path = [];
      s.dispatching = false;
      s.stop = false;
      s.stopImmediate = false;
      if (clearTargets) {
        s.target = null;
        s.relatedTarget = null;
      }
      if (activation) {
        if (!s.canceled) { if (activation.run) activation.run(event); }
        else if (activation.canceled) activation.canceled(event);
      }
      return !s.canceled;
    }
    s.eventPhase = 0;
    s.currentTarget = null;
    s.path = [];
    s.dispatching = false;
    s.stop = false;
    s.stopImmediate = false;
    return !s.canceled;
  }
  let currentEvent;
  // A listener runs in its own realm (WebIDL's callback context): that realm's window.event is set, its TypeError is
  // thrown for a listener that cannot be called, and the exception is reported at its global. Each realm registers its
  // hooks under its Object.prototype; a listener's realm is found at the end of its prototype chain.
  if (!shared.realmHooks) { shared.realmHooks = new WeakMap(); shared.realmCount = 0; }
  const ownHooks = {
    swapEvent(e) { const p = currentEvent; currentEvent = e; return p; },
    report: (e) => reportException(e),
    TypeError,
    apply: Reflect.apply,
  };
  shared.realmHooks.set(Object.prototype, ownHooks);
  shared.realmCount++;
  // An event handler's listener stands for the handler: its realm is the handler function's.
  const handlerListeners = shared.handlerListeners || (shared.handlerListeners = new WeakMap()); // listener -> handler record
  function callbackSource(cb) {
    const h = typeof cb === 'function' ? handlerListeners.get(cb) : undefined;
    return h && h.value !== null && typeof h.value !== 'string' ? h.value : cb;
  }
  function targetInactive(t) {
    const id = idOf(t);
    if (id !== undefined) {
      const dead = shared.deadDocs;
      return dead !== undefined && dead.size > 0 && dead.has(N.kind(id) === 9 ? id : N.owner(id));
    }
    return listenerHooks(t).dead === true;
  }
  function listenerHooks(cb) {
    if (shared.realmCount < 2) return ownHooks;
    let o = cb;
    let top = null;
    try {
      for (let k = 0; k < 256 && o !== null && (typeof o === 'object' || typeof o === 'function'); k++) { top = o; o = Object.getPrototypeOf(o); }
    } catch {
      return ownHooks;
    }
    return (top !== null && shared.realmHooks.get(top)) || ownHooks;
  }
  function invoke(path, i, event, phase) {
    const s = state(event);
    const struct = path[i];
    let t = null;
    for (let k = i; k >= 0; k--) if (path[k].shadowAdjusted !== null) { t = path[k].shadowAdjusted; break; }
    s.target = t;
    s.relatedTarget = struct.relatedTarget;
    if (s.stop) return;
    // Chromium (HTMLFormElement::HandleLocalEvents): a submit or reset event bubbling from a nested form stops at the
    // outer form, whose listeners do not see it.
    if (phase === 'bubbling' && (s.type === 'submit' || s.type === 'reset') && struct.invocationTarget !== t) {
      const ct = struct.invocationTarget;
      const cid = ct && typeof ct === 'object' ? ct[ID] : undefined;
      if (typeof cid === 'number' && isHtml(cid, 'form')) { s.stop = true; return; }
    }
    s.currentTarget = struct.invocationTarget;
    const list = listeners.get(struct.invocationTarget);
    if (!list || !list.length) return;
    const found = innerInvoke(event, list.slice(), phase, struct.inShadow);
    if (!found && eventTrusted.has(event)) {
      const legacy = { animationend: 'webkitAnimationEnd', animationiteration: 'webkitAnimationIteration', animationstart: 'webkitAnimationStart', transitionend: 'webkitTransitionEnd' }[s.type];
      if (legacy) {
        const original = s.type;
        s.type = legacy;
        innerInvoke(event, list.slice(), phase, struct.inShadow);
        s.type = original;
      }
    }
  }
  function innerInvoke(event, list, phase, inShadow) {
    const s = state(event);
    let found = false;
    for (const l of list) {
      if (l.removed || l.type !== s.type) continue;
      // A listener runs only while its target's global (for a node, its node document's) and its callback's realm are
      // fully active; checked for each listener, as one may remove the iframe.
      if (shared.realmCount > 1 && (targetInactive(s.currentTarget) || listenerHooks(callbackSource(l.callback)).dead)) continue;
      found = true;
      if ((phase === 'capturing' && !l.capture) || (phase === 'bubbling' && l.capture)) continue;
      if (l.once) removeListenerObject(s.currentTarget, l);
      const cb = l.callback;
      const hooks = listenerHooks(callbackSource(cb));
      const previous = hooks.swapEvent(inShadow ? undefined : event);
      if (l.passive) s.passive = true;
      try {
        if (hooks === ownHooks) {
          if (typeof cb === 'function') cb.call(s.currentTarget, event);
          else {
            const handle = cb.handleEvent;
            if (typeof handle !== 'function') throw new TypeError("The listener's handleEvent is not a function.");
            handle.call(cb, event);
          }
        } else if (typeof cb === 'function') hooks.apply(cb, s.currentTarget, [event]);
        else {
          const handle = cb.handleEvent;
          if (typeof handle !== 'function') throw new hooks.TypeError("The listener's handleEvent is not a function.");
          hooks.apply(handle, cb, [event]);
        }
      } catch (e) {
        hooks.report(e);
      }
      s.passive = false;
      hooks.swapEvent(previous);
      if (s.stopImmediate) break;
    }
    return found;
  }
  function dispatchFromScript(target, event) {
    target = target ?? G;
    if (!eventState.has(event)) throw new TypeError("Failed to execute 'dispatchEvent': parameter 1 is not of type 'Event'.");
    const s = state(event);
    if (s.dispatching || !s.initialized) throw fail('InvalidStateError', 'The event is already being dispatched, or was not initialized.');
    eventTrusted.delete(event);
    return dispatch(target, event);
  }
  // An event the user agent fires (trusted).
  function fireEvent(target, event, legacyOverride) {
    eventTrusted.add(event);
    return dispatch(target, event, legacyOverride);
  }
  // The `load` or `error` of what an element asked for (an image, a script, a sheet, an iframe's page), fired by the user
  // agent. It neither bubbles nor leaves the element's shadow tree: the element's own listeners hear it, and capturing ones
  // on its path. With neither there is nothing to run, and no wrapper, event or path is made for nobody: they were 122,000
  // of the 200,000 instructions of an image's load. Looked at as the event is due, so that a listener added while the
  // resource was on its way counts. `w`: the element's wrapper, when the caller holds it.
  function fireLoadOrError(id, type, w = null) {
    materializeHandlersOf(id);
    w = w || liveWrapper(id);
    if (!everCaptured[type]) {
      const own = w && listeners.get(w);
      if (!own || !own.some((l) => l.type === type)) return;
    }
    const target = w || wrap(id);
    if (target) fireEvent(target, new Event(type));
  }

  // Exceptions from listeners, timers and handlers: an ErrorEvent at the window, then the console. In a worker's scope,
  // one its handlers did not cancel is told to its Worker too (`unhandledError`, 0865-workers.js), as Blink's
  // WorkerGlobalScope::ExceptionThrown does once the scope's error event is dispatched and not canceled.
  let reportingError = false;
  let unhandledError = null;
  // The scripts another origin gave without CORS, by the names they run under (`script.foreign`, 09-host.js), and whether
  // one is run now. What one throws is not the page's to know (HTML's muted errors: another site's private file named as a
  // script told its first word in a SyntaxError): its event says "Script error." alone, as Blink's CreateSanitizedError
  // makes it, and a promise it leaves rejected has none. The console has it whole.
  const foreignScripts = { __proto__: null };
  let foreignRuns = false;
  const thrownAbroad = (where, runs) => (where && where[0] ? foreignScripts[where[0]] === true : runs);
  function reportException(e) {
    if (reportingError) return logError(e);
    reportingError = true;
    try {
      // V8's message ("Uncaught " and the exception as Object::NoSideEffectsToString writes it) and where the engine saw
      // the error made, as Blink's V8Initializer makes the ErrorEvent from V8's message: no getter, toString, trap or
      // Error.prepareStackTrace of the page's runs (textOf, 01-core.js).
      const where = errorWhere(e);
      const event = new ErrorEvent('error', thrownAbroad(where, foreignRuns)
        ? { __proto__: null, message: 'Script error.', filename: '', lineno: 0, colno: 0, error: null, cancelable: true }
        : { __proto__: null, message: 'Uncaught ' + exceptionText(e), filename: where ? where[0] : '',
          lineno: where ? where[1] : 0, colno: where ? where[2] : 0, error: e, cancelable: true });
      if (fireEvent(G, event)) {
        if (unhandledError) unhandledError(event);
        logError(e);
      }
    } finally {
      reportingError = false;
    }
  }

  // ---- Promises rejected with no handler (HTML's "unhandled promise rejections"). ----
  // The bridge tells each one as V8 and QuickJS see it (`handled` false: rejected while nothing handles it; true: a
  // handler came after). Those still unhandled once the microtasks have run are told in a task of the page (the pump's
  // first, 07-window.js): `unhandledrejection` at the window, then the console unless a listener canceled it, with
  // Blink's words. One handled after it was told gets `rejectionhandled`.
  let rejections = [];
  let rejectionsTelling = null; // those of the task under way: one's listener may handle the next one
  const rejectionsTold = new WeakSet();
  const applyKept = Reflect.apply, defineKept = Object.defineProperty;
  const toldAdd = WeakSet.prototype.add, toldHas = WeakSet.prototype.has, toldDelete = WeakSet.prototype.delete;
  const rejectionsPending = () => rejections.length > 0;
  function rejection(promise, reason, handled) {
    if (!handled) {
      // (A definition, not push: a page's setter on Array.prototype takes nothing.)
      defineKept(rejections, rejections.length, { __proto__: null, value: { __proto__: null, promise, reason, handled: false, abroad: foreignRuns }, writable: true, enumerable: true, configurable: true });
      return;
    }
    // From the end: a promise rejected and handled at once is the last one.
    for (let of = 0; of < 2; of++) {
      const list = of ? rejectionsTelling : rejections;
      for (let i = list ? list.length - 1 : -1; i >= 0; i--) {
        if (list[i].promise !== promise || list[i].handled) continue;
        list[i].handled = true;
        if (list === rejections) while (list.length && list[list.length - 1].handled) list.length--;
        return;
      }
    }
    if (!applyKept(toldHas, rejectionsTold, [promise])) return;
    applyKept(toldDelete, rejectionsTold, [promise]);
    queueTask(() => { fireEvent(G, new PromiseRejectionEvent('rejectionhandled', { __proto__: null, promise, reason })); });
  }
  function tellRejections() {
    const list = rejectionsTelling = rejections;
    rejections = [];
    for (let i = 0; i < list.length; i++) {
      const r = list[i];
      if (r.handled) continue;
      if (thrownAbroad(errorWhere(r.reason), r.abroad)) {
        logError(r.reason, 'Uncaught (in promise) ');
        r.handled = true;
        continue;
      }
      const event = new PromiseRejectionEvent('unhandledrejection', { __proto__: null, promise: r.promise, reason: r.reason, cancelable: true });
      if (fireEvent(G, event)) logError(r.reason, 'Uncaught (in promise) ');
      if (!r.handled) applyKept(toldAdd, rejectionsTold, [r.promise]);
      r.handled = true;
    }
    rejectionsTelling = null;
  }

  // The console's line for it: the ErrorEvent's message, as Blink's MainThreadDebugger::ExceptionThrown reports it to
  // the console's client (Electron's 'console-message'). LFJS_CONSOLE_DETAIL: the error's name, message and stack
  // instead, read as the page left them (getters and Error.prepareStackTrace run), for developers.
  function logError(e, prefix = 'Uncaught ') {
    let text = null;
    if (consoleDetail) {
      try { text = e instanceof Error ? `${e.name}: ${e.message}${e.stack ? '\n' + e.stack : ''}` : prefix + String(e); } catch { /* the plain text */ }
    }
    if (text === null) text = prefix + exceptionText(e);
    hostCall('console', '[' + hostString('error') + ',' + hostString(text) + ']');
  }

  // ---- Event handlers (onclick and the like: IDL attributes and content attributes). ----

  const GLOBAL_HANDLERS = ('abort auxclick beforeinput beforematch beforetoggle blur cancel canplay canplaythrough change click close ' +
    'contextlost contextmenu contextrestored copy cuechange cut dblclick drag dragend dragenter dragleave dragover dragstart drop ' +
    'durationchange emptied ended error focus formdata input invalid keydown keypress keyup load loadeddata loadedmetadata loadstart ' +
    'mousedown mouseenter mouseleave mousemove mouseout mouseover mouseup paste pause play playing progress ratechange reset resize ' +
    'scroll scrollend securitypolicyviolation seeked seeking select selectionchange selectstart slotchange stalled submit suspend ' +
    'timeupdate toggle volumechange waiting webkitanimationend webkitanimationiteration webkitanimationstart webkittransitionend wheel ' +
    'animationstart animationiteration animationend animationcancel transitionrun transitionstart transitionend transitioncancel ' +
    'gotpointercapture lostpointercapture pointerdown pointermove pointerrawupdate pointerup pointercancel pointerover pointerout ' +
    'pointerenter pointerleave').split(' ');
  // There on a touch screen alone, as in Chromium: a page takes `'ontouchstart' in document.documentElement` for one
  // (Wikipedia loaded neither its link previews nor their style).
  const TOUCH_HANDLERS = ['touchstart', 'touchend', 'touchmove', 'touchcancel'];
  const WINDOW_HANDLERS = ('afterprint beforeprint beforeunload hashchange languagechange message messageerror offline online pagehide ' +
    'pagereveal pageshow pageswap popstate rejectionhandled storage unhandledrejection unload').split(' ');
  const BODY_FORWARDED = new Set(['blur', 'error', 'focus', 'load', 'resize', 'scroll', ...WINDOW_HANDLERS]);
  const handlers = shared.handlers || (shared.handlers = new WeakMap()); // target -> Map(type -> { value, listener })
  function handlerTarget(target, type) {
    // body and frameset forward the window's handlers to the window.
    const id = idOf(target);
    if (id !== undefined && N.kind(id) === 1 && (isHtml(id, 'body') || isHtml(id, 'frameset')) && BODY_FORWARDED.has(type)) return N.owner(id) === N.main() ? G : null;
    return target;
  }
  function handlerOf(target, type) {
    materializeHandlers(target);
    target = handlerTarget(target, type);
    if (!target) return null;
    const h = handlers.get(target)?.get(type);
    if (!h || h.value === null) return null;
    if (typeof h.value === 'string') h.value = compileHandler(target, type, h.value, h.element);
    return h.value;
  }
  function setHandler(target, type, value, fromAttribute, element) {
    target = handlerTarget(target, type);
    if (!target) return;
    let map = handlers.get(target);
    if (!map) handlers.set(target, (map = new Map()));
    let h = map.get(type);
    if (value === null || value === undefined || (typeof value !== 'function' && typeof value !== 'object' && !fromAttribute)) {
      if (h) h.value = null;
      return;
    }
    if (!h) {
      h = { value: null, element };
      map.set(type, h);
    }
    h.value = value;
    h.element = element;
    if (!h.listener) {
      h.listener = function (event) { return runHandler(target, type, event); };
      handlerListeners.set(h.listener, h);
      addListener(target, type, h.listener, false);
    }
  }
  function runHandler(target, type, event) {
    const fn = handlerOf(target, type);
    if (typeof fn !== 'function') return;
    let result;
    if (type === 'error' && state(event).iface === 'ErrorEvent' && target === G) {
      result = fn.call(target, event.message, event.filename, event.lineno, event.colno, event.error);
      if (result === true) event.preventDefault();
      return;
    }
    result = fn.call(state(event).currentTarget, event);
    if (type === 'beforeunload') {
      if (result !== undefined && result !== null) event.preventDefault();
    } else if (result === false) event.preventDefault();
  }
  function compileHandler(target, type, body, element) {
    const id = idOf(element ?? target);
    const form = id !== undefined && N.kind(id) === 1 ? formOwner(id) : 0;
    const doc = id !== undefined ? (N.kind(id) === 9 ? id : N.owner(id)) : N.main();
    // (A document shown without scripts, or without a window (a template's contents, DOMParser's): the text is not
    // compiled, the IDL attribute reads null. Asked for there, it is null from then on, even once the element is in the
    // page; not asked for, it is compiled there: Chromium 152.)
    if (noScripting(doc)) return null;
    if (textRefused('attribute', body)) return null;
    const args = target === G && type === 'error' ? 'event, source, lineno, colno, error' : N.ns(id ?? 0) === 2 ? 'evt' : 'event';
    try {
      const factory = Function('__document', '__form', '__element', // NOSONAR: HTML's inline event handler (on<type> attribute) is the page's own script, compiled as the standard says
        `with (__document) { with (__form) { with (__element) { return function on${type}(${args}) {\n${body}\n}; } } }`);
      return factory(wrap(doc) || {}, form ? wrap(form) : {}, id !== undefined && N.kind(id) === 1 ? wrap(id) : {}); // NOSONAR: builds the page's handler function (its scopes), it does not run it
    } catch (e) {
      reportException(e);
      return null;
    }
  }
  const HANDLER_TYPES = { webkitanimationend: 'webkitAnimationEnd', webkitanimationiteration: 'webkitAnimationIteration',
    webkitanimationstart: 'webkitAnimationStart', webkittransitionend: 'webkitTransitionEnd' };
  function defineHandlers(proto, names) {
    for (const name of names) {
      const type = HANDLER_TYPES[name] || name;
      Object.defineProperty(proto, 'on' + name, {
        get() { return handlerOf(this ?? G, type); },
        set(v) { setHandler(this ?? G, type, typeof v === 'function' || (typeof v === 'object' && v !== null) ? v : null); },
        enumerable: true, configurable: true,
      });
    }
  }
  defineHandlers(HTMLElement.prototype, GLOBAL_HANDLERS);
  defineHandlers(SVGElement.prototype, GLOBAL_HANDLERS);
  defineHandlers(MathMLElement.prototype, GLOBAL_HANDLERS);
  defineHandlers(Document.prototype, GLOBAL_HANDLERS.concat(['fullscreenchange', 'fullscreenerror', 'webkitfullscreenchange', 'webkitfullscreenerror', 'pointerlockchange', 'pointerlockerror', 'freeze', 'resume', 'prerenderingchange']));
  defineHandlers(TextTrackCue.prototype, ['enter', 'exit']);
  defineHandlers(TextTrack.prototype, ['cuechange']);
  defineHandlers(TextTrackList.prototype, ['change', 'addtrack', 'removetrack']);
  for (const tag of ['body', 'frameset']) defineHandlers(HTML_INTERFACES[tag].prototype, WINDOW_HANDLERS);
  const HANDLER_ATTRIBUTES = new Set(GLOBAL_HANDLERS.concat(TOUCH_HANDLERS).map((t) => 'on' + t));
  function touchHandlers(on) {
    for (const { prototype } of [HTMLElement, SVGElement, MathMLElement, Document, Window]) {
      if (on) defineHandlers(prototype, TOUCH_HANDLERS);
      else for (const name of TOUCH_HANDLERS) delete prototype['on' + name];
    }
  }
  const WINDOW_HANDLER_ATTRIBUTES = new Set(WINDOW_HANDLERS.map((t) => 'on' + t));
  // A content attribute onX on an element of HTML, SVG or MathML: the handler is its text, compiled when first run.
  function handlerAttributeChanged(e, local, ns, value) {
    if (ns !== null || !local.startsWith('on')) return;
    if (!handlersScanned.has(e)) { materializeHandlersOf(e); return; }
    const kindOk = N.ns(e) === 1 || N.ns(e) === 2 || N.ns(e) === 3;
    if (!kindOk || scriptless(N.owner(e))) return;
    const body = isHtml(e, 'body') || isHtml(e, 'frameset');
    if (!HANDLER_ATTRIBUTES.has(local) && !(body && WINDOW_HANDLER_ATTRIBUTES.has(local))) return;
    setHandler(wrap(e), HANDLER_TYPES[local.slice(2)] || local.slice(2), value === null ? null : value, value !== null, wrap(e));
  }

  // ---- AbortController and AbortSignal. ----

  const signalState = new WeakMap();
  function abortAlgorithms(signal) { return signalState.get(signal).algorithms; }
  class AbortSignal extends EventTarget {
    constructor() {
      if (!allowConstruct) throw new TypeError('Illegal constructor');
      super();
      signalState.set(this, { aborted: false, reason: undefined, algorithms: [], dependent: false, sources: [], dependents: [] });
    }
    static abort(reason) {
      const s = newSignal();
      const st = signalState.get(s);
      st.aborted = true;
      st.reason = reason === undefined ? fail('AbortError', 'signal is aborted without reason') : reason;
      return s;
    }
    static timeout(ms) {
      const s = newSignal();
      // (The engine's own timer: a page's setTimeout wraps 2^31 ms and more, AbortSignal.timeout waits, at most 2^31 - 1
      // ms, as the host can; nor is the page's setTimeout, which it may replace, asked.)
      addInternalTimer(() => signalAbort(s, fail('TimeoutError', 'signal timed out')), Number(ms) >>> 0);
      return s;
    }
    static any(signals) {
      const s = newSignal();
      const st = signalState.get(s);
      for (const x of signals) {
        if (signalState.get(x).aborted) {
          st.aborted = true;
          st.reason = signalState.get(x).reason;
          return s;
        }
      }
      st.dependent = true;
      for (const x of signals) {
        const xs = signalState.get(x);
        const sources = xs.dependent ? xs.sources : [x];
        for (const src of sources) {
          if (!st.sources.includes(src)) {
            st.sources.push(src);
            signalState.get(src).dependents.push(s);
          }
        }
      }
      return s;
    }
    get aborted() { return signalState.get(this).aborted; }
    get reason() { return signalState.get(this).reason; }
    throwIfAborted() { const s = signalState.get(this); if (s.aborted) throw s.reason; }
    get onabort() { return handlerOf(this, 'abort'); }
    set onabort(v) { setHandler(this, 'abort', v); }
  }
  function newSignal() {
    allowConstruct++;
    try { return new AbortSignal(); } finally { allowConstruct--; }
  }
  function signalAbort(signal, reason) {
    const s = signalState.get(signal);
    if (s.aborted) return;
    s.aborted = true;
    s.reason = reason === undefined ? fail('AbortError', 'signal is aborted without reason') : reason;
    const dependents = [];
    for (const d of s.dependents) {
      const ds = signalState.get(d);
      if (!ds.aborted) {
        ds.aborted = true;
        ds.reason = s.reason;
        dependents.push(d);
      }
    }
    let thrown = runAbortSteps(signal);
    for (const d of dependents) thrown = runAbortSteps(d) || thrown;
    if (thrown) throw thrown.error;
  }
  // The abort algorithms, then the event. An algorithm marked `rethrows` has its exception thrown to the one aborting
  // (Observable's iterator closing), after the rest; the others are reported.
  function runAbortSteps(signal) {
    const s = signalState.get(signal);
    const algorithms = s.algorithms.splice(0);
    let thrown = null;
    for (const a of algorithms) {
      try { a(); } catch (e) {
        if (a.rethrows && !thrown) thrown = { error: e };
        else reportException(e);
      }
    }
    fireEvent(signal, new Event('abort'));
    return thrown;
  }
  const controllerSignal = new WeakMap();
  class AbortController {
    constructor() { controllerSignal.set(this, newSignal()); }
    get signal() { return controllerSignal.get(this); }
    abort(reason) { signalAbort(controllerSignal.get(this), reason); }
  }
