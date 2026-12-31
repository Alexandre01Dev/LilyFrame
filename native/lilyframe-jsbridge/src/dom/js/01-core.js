// LilyFrame's emulated DOM, its JavaScript surface (DOM.md): the interfaces, exact to the DOM Standard, over the native
// core (__dom: an arena of nodes in Rust). One wrapper per node; the host gives the page and applies what changes.
// The files of src/dom/js are concatenated in order into one script, this one opening its scope.
(function () {
  'use strict';
  // An iframe's realm (__lily_new_realm) runs this same script with its document as the main one and its parent's
  // window: the native DOM is the world's, shared; the interfaces and wrappers are the realm's own.
  const realmMain = globalThis.__lily_realm_main;
  const realmParent = globalThis.__lily_realm_parent;
  // The world's DOM state an iframe's realm shares with its parent's, given by the engine (never a global a page reads).
  const realmShared = globalThis.__lily_realm_shared;
  // The number of the world's page this realm is, one its host shows: 0 its own, else an iframe's of the same origin
  // (0869-pages.js).
  const realmPage = globalThis.__lily_realm_page ?? 0;
  const shared = realmShared || { wrappers: new Map() };
  const newRealm = globalThis.__lily_new_realm;
  // An iframe's realm let go by the engine once its page is gone (086-frames.js's retire): freed when nothing holds it.
  const releaseRealm = typeof globalThis.__lily_release_realm === 'function' ? globalThis.__lily_release_realm : null;
  // A worker's scope, isolated (its own realm, native DOM and copy of this script: 0865-workers.js): this realm is one
  // when the engine gave it its options (JSON: href, name, type, port).
  const workerOptions = typeof globalThis.__lily_worker === 'string' ? JSON.parse(globalThis.__lily_worker) : null;
  const N = realmMain ? Object.create(globalThis.__dom, { main: { value: () => realmMain } }) : globalThis.__dom;
  const host = globalThis.__lily_host;
  const evalScript = globalThis.__lily_eval;
  // The host's entry points (`__lily_load`, `__lily_pump`...) are given to the engine, which calls them from there
  // (09-host.js): no global of theirs, which a page could call or replace (the audit of 2026-11-25).
  const registerEntries = globalThis.__lily_entries;
  // Bytes to and from binary strings (one character per byte, as the bridge's own operations carry bytes), native: a
  // loop in script costs QuickJS some 200 ns a byte. Absent from an older engine's glue (the loops below stand in).
  const nativeBytes = globalThis.__lily_bytes;
  const nativeBinary = globalThis.__lily_binary;
  const nativeBase64 = globalThis.__lily_base64;
  // UTF-8 to and from strings, native (V8's bridge only: TextEncoder and TextDecoder in 07-window.js; their loops stand
  // in elsewhere, and for a fatal or streaming decode).
  const nativeUtf8 = globalThis.__lily_utf8;
  const nativeFromUtf8 = globalThis.__lily_from_utf8;
  // The system's time zone, its IANA name (QuickJS's engine only: the Intl of 015-intl.js asks it; V8 has its own).
  const nativeTimeZone = globalThis.__lily_time_zone;
  // A WebAssembly.Module's structured clone (V8's bridge only; src/wasm.js gives it to this script through __dom, never
  // through a global): `park(module)` keeps the module's compiled code natively under a random token (undefined for what
  // is not a module, by its internal slots), `claim(token)` makes it a Module of the realm that claims it, once.
  const wasmClone = typeof N.wasm === 'function' ? N.wasm() : undefined;
  // What a value is, by its internal type, asked of the engine and never of the value (V8's v8::Value brand checks,
  // QuickJS's class ids): the console's text and an exception's (textOf, below) run nothing of the page's. Where it was
  // made, for a native error, from the stack the engine captured then (V8's bridge only; QuickJS's stack is data).
  const nativeValueKind = globalThis.__lily_value_kind;
  const nativeErrorWhere = globalThis.__lily_error_where;
  // LFJS_CONSOLE_DETAIL: the console's detailed text for developers (07-window.js), told by the engine to every realm.
  const consoleDetail = globalThis.__lily_console_detail === true;
  for (const k of ['__dom', '__lily_host', '__lily_eval', '__lily_realm_main', '__lily_realm_parent', '__lily_realm_shared', '__lily_realm_page', '__lily_new_realm', '__lily_release_realm',
    '__lily_worker', '__lily_entries', '__lily_bytes', '__lily_binary', '__lily_base64', '__lily_utf8', '__lily_from_utf8', '__lily_time_zone', '__lily_value_kind',
    '__lily_error_where', '__lily_console_detail']) delete globalThis[k];
  // A worker's scope keeps the engine's own globals and a worker's (0865-workers.js): those the engine had, noted now.
  const engineGlobals = workerOptions ? new Set(Object.getOwnPropertyNames(globalThis)) : null;
  const G = globalThis;
  // Number.isNaN as the DOM starts, before any script of the page (which may replace it): the bridge's own checks of a
  // host id, a key or a time ask this one.
  const numberIsNaN = Number.isNaN;
  // queueMicrotask, the web's: quickjs-ng has it; Bellard's QuickJS and V8 leave it to their embedder. An exception in
  // the callback is reported as the window's error (reportError), as a browser does.
  if (typeof G.queueMicrotask !== 'function') {
    Object.defineProperty(G, 'queueMicrotask', {
      value: function queueMicrotask(callback) {
        if (typeof callback !== 'function')
          throw new TypeError("Failed to execute 'queueMicrotask' on 'Window': parameter 1 is not of type 'Function'.");
        Promise.resolve().then(() => callback()).catch((e) => { if (typeof G.reportError === 'function') G.reportError(e); });
      },
      writable: true, configurable: true, enumerable: true,
    });
  }
  // JSON's functions as the DOM starts, before any script of the page (which may replace them): `hostString` quotes a
  // primitive string (no toJSON is asked of one), the answers are parsed with `hostParse`. A request the page's powers,
  // the clipboard or the opener make is written from primitives with them (09-host.js: the counter-check 2 of
  // 2026-11-25, R5-bis); an object given to hostCall is stringified with the function taken now.
  const hostStringify = JSON.stringify, hostParse = JSON.parse, hostStringOf = String;
  // A value the web's APIs take as a string (WebIDL's DOMString), converted with String as the DOM started.
  const hostText = (v) => hostStringOf(v);
  const hostString = (s) => hostStringify(typeof s === 'string' ? s : '' + (s === undefined || s === null ? '' : typeof s === 'object' || typeof s === 'function' ? '' : s));
  // (Counted while one runs: the native side frees nodes only when no script of the world is under way, the host
  // having called no entry of a page from inside a host call: `reclaimNodes`, 09-host.js.)
  const hostCalls = shared.hostCalls || (shared.hostCalls = { __proto__: null, now: 0 });
  const hostCall = (op, arg) => {
    hostCalls.now++;
    try {
      return host(op, arg === undefined ? undefined : typeof arg === 'string' ? arg : hostStringify(arg));
    } finally {
      hostCalls.now--;
    }
  };
  // Whether the page's Content-Security-Policy keeps `text`, a script of its markup, from being run (net/csp.rs), the console
  // told why: `kind` `script`, `attribute` or `address`; `nonce`: its element's; `putIn`: a script put that element in.
  const textRefused = (kind, text, nonce, putIn) => {
    const why = hostCall('lily.text', kind + '\n' + (putIn ? '1' : '0') + '\n' + hostStringify(nonce ?? '') + '\n' + text);
    if (typeof why !== 'string' || why === '') return false;
    hostCall('console', ['error', why]);
    return true;
  };
  // An operation whose argument is `head`, then a typed array's bytes as they are, never made text (`__lily_host`'s third
  // argument: a canvas's pixels, 09-host.js).
  const hostCallBytes = (op, head, bytes) => {
    hostCalls.now++;
    try {
      return host(op, head, bytes);
    } finally {
      hostCalls.now--;
    }
  };
  const hostJson = (op, arg) => {
    const r = hostCall(op, arg);
    return r === undefined || r === '' ? undefined : hostParse(r);
  };
  // Capabilities (src/caps.rs): what the host granted this world beyond the DOM (the network; storage, crypto, the GPU,
  // audio next), declared once as it creates the world and enforced natively. Read on first use, then sealed. An API
  // whose capability is not granted throws, or rejects with, a NotAllowedError that names the capability.
  let grantedCapabilities = null;
  const capabilities = () => grantedCapabilities || (grantedCapabilities = Object.freeze(hostJson('lily.capabilities') || {}));
  const hasCapability = (name) => Object.prototype.hasOwnProperty.call(capabilities(), name);
  const capabilityValue = (name) => (hasCapability(name) ? capabilities()[name] : undefined);
  const capabilityError = (name, what) =>
    new DOMException(`${what}: the host did not grant the '${name}' capability (lfjs_set_capabilities, or a 'capability ${name}' line in the project's manifest).`, 'NotAllowedError');
  const requireCapability = (name, what) => { if (!hasCapability(name)) throw capabilityError(name, what); };

  const HTML_NS = 'http://www.w3.org/1999/xhtml';
  const SVG_NS = 'http://www.w3.org/2000/svg';
  const MATHML_NS = 'http://www.w3.org/1998/Math/MathML';
  const XML_NS = 'http://www.w3.org/XML/1998/namespace';
  const XMLNS_NS = 'http://www.w3.org/2000/xmlns/';
  const XLINK_NS = 'http://www.w3.org/1999/xlink';
  const NS_CODES = ['', HTML_NS, SVG_NS, MATHML_NS, XLINK_NS, XML_NS, XMLNS_NS];

  const define = (target, props) => {
    for (const [k, v] of Object.entries(props))
      Object.defineProperty(target, k, { value: v, writable: true, configurable: true, enumerable: false });
  };
  const constants = (target, values) => {
    for (const [k, v] of Object.entries(values)) {
      Object.defineProperty(target, k, { value: v, enumerable: true });
      Object.defineProperty(target.prototype, k, { value: v, enumerable: true });
    }
  };
  const accessors = (target, props) => {
    for (const [k, d] of Object.entries(props))
      Object.defineProperty(target, k, { get: d.get, set: d.set, enumerable: true, configurable: true });
  };

  // ---- DOMException. ----

  const CODES = { IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NoModificationAllowedError: 7,
    NotFoundError: 8, NotSupportedError: 9, InUseAttributeError: 10, InvalidStateError: 11, SyntaxError: 12, InvalidModificationError: 13,
    NamespaceError: 14, InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18, NetworkError: 19, AbortError: 20,
    URLMismatchError: 21, QuotaExceededError: 22, TimeoutError: 23, InvalidNodeTypeError: 24, DataCloneError: 25 };
  // The name and message of a DOMException the DOM made (its own data, read as Blink's DOMException::ToStringForConsole
  // reads its fields, no getter of the page's run), or undefined; set below when the DOM defines DOMException itself.
  let domExceptionData = () => undefined;
  const DOMException = G.DOMException || (() => {
    const exceptionData = new WeakMap();
    // (Taken now: a page that replaces String, Reflect or WeakMap's methods does not change the names of the errors
    // the DOM throws, getRandomValues' QuotaExceededError for one.)
    const toString = String, construct = Reflect.construct, ErrorClass = Error, apply = Reflect.apply;
    const dataSet = WeakMap.prototype.set, dataGet = WeakMap.prototype.get;
    function DOMException(message, name) {
      if (!new.target) throw new TypeError("Constructor DOMException requires 'new'");
      const e = construct(ErrorClass, [message === undefined ? '' : toString(message)], new.target);
      apply(dataSet, exceptionData, [e, { name: name === undefined ? 'Error' : toString(name), message: message === undefined ? '' : toString(message) }]);
      return e;
    }
    exceptionData.get = (e) => apply(dataGet, exceptionData, [e]);
    domExceptionData = exceptionData.get;
    // Its class string is DOMException, as WebIDL's (an interface prototype object's @@toStringTag: §3.7.3) and
    // Chromium's: `Object.prototype.toString.call(e)`, and the console's text of one (V8 writes it so).
    DOMException.prototype = Object.create(Error.prototype, { constructor: { value: DOMException, writable: true, configurable: true },
      [Symbol.toStringTag]: { value: 'DOMException', configurable: true } });
    Object.setPrototypeOf(DOMException, Error);
    accessors(DOMException.prototype, {
      name: { get() { return exceptionData.get(this)?.name ?? 'Error'; } },
      message: { get() { return exceptionData.get(this)?.message ?? ''; } },
      code: { get() { return CODES[exceptionData.get(this)?.name] || 0; } },
    });
    const LEGACY = { INDEX_SIZE_ERR: 1, DOMSTRING_SIZE_ERR: 2, HIERARCHY_REQUEST_ERR: 3, WRONG_DOCUMENT_ERR: 4, INVALID_CHARACTER_ERR: 5,
      NO_DATA_ALLOWED_ERR: 6, NO_MODIFICATION_ALLOWED_ERR: 7, NOT_FOUND_ERR: 8, NOT_SUPPORTED_ERR: 9, INUSE_ATTRIBUTE_ERR: 10,
      INVALID_STATE_ERR: 11, SYNTAX_ERR: 12, INVALID_MODIFICATION_ERR: 13, NAMESPACE_ERR: 14, INVALID_ACCESS_ERR: 15, VALIDATION_ERR: 16,
      TYPE_MISMATCH_ERR: 17, SECURITY_ERR: 18, NETWORK_ERR: 19, ABORT_ERR: 20, URL_MISMATCH_ERR: 21, QUOTA_EXCEEDED_ERR: 22, TIMEOUT_ERR: 23,
      INVALID_NODE_TYPE_ERR: 24, DATA_CLONE_ERR: 25 };
    constants(DOMException, LEGACY);
    return DOMException;
  })();
  // ---- Values as text, as V8 writes them, running nothing of the page's. ----
  //
  // consoleText(v): a console argument as V8's V8ValueStringBuilder writes it (v8/src/inspector/v8-console-message.cc),
  // which V8ConsoleMessage::createForConsoleAPI applies to each argument and joins with a space: the text Blink gives
  // Chromium's log and Electron's 'console-message'. exceptionText(v): an uncaught exception as V8 writes it in its
  // message, Object::NoSideEffectsToString (v8/src/objects/objects.cc), and a DOMException as Blink's
  // DOMException::ToStringForConsole (V8Initializer's message handler). errorWhere(e): where a native error was made.
  // Where V8's console would call a getter, a toString or a trap the page put there (on a Date, a function, an error, a
  // regular expression; an array's element; @@toStringTag), only data properties and internal slots are read here,
  // with intrinsics taken now: V8's text for what the page left as the engine made it, and nothing the page can see run
  // (no getter, no toString or valueOf, no Error.prepareStackTrace, no proxy trap).
  const textOf = (() => {
    const apply = Reflect.apply, ownDescriptor = Object.getOwnPropertyDescriptor, protoOf = Object.getPrototypeOf;
    const hasOwn = Object.prototype.hasOwnProperty, toStr = String, tagKey = Symbol.toStringTag;
    const errorToString = Error.prototype.toString, objectToString = Object.prototype.toString;
    const stringSlice = String.prototype.slice, stringIndexOf = String.prototype.indexOf, regExpExec = RegExp.prototype.exec;
    const getterOf = (o, k) => { const d = o && ownDescriptor(o, k); return d ? d.get : undefined; };
    const UNBOX = { __proto__: null, number: Number.prototype.valueOf, string: String.prototype.valueOf, boolean: Boolean.prototype.valueOf,
      symbol: Symbol.prototype.valueOf, bigint: typeof BigInt === 'function' ? BigInt.prototype.valueOf : undefined };
    const symbolDescription = getterOf(Symbol.prototype, 'description');
    const dateText = Date.prototype.toString, functionText = Function.prototype.toString;
    const regExpSource = getterOf(RegExp.prototype, 'source');
    const FLAGS = [['hasIndices', 'd'], ['global', 'g'], ['ignoreCase', 'i'], ['multiline', 'm'], ['dotAll', 's'], ['unicode', 'u'],
      ['unicodeSets', 'v'], ['sticky', 'y']].map(([k, c]) => [getterOf(RegExp.prototype, k), c]).filter(([g]) => g);
    // A DOMException of the engine's (QuickJS-ng's intrinsic): its own getters, called on one only. The DOM's own (V8,
    // Bellard's QuickJS) is read from its data (domExceptionData).
    const domName = getterOf(DOMException.prototype, 'name'), domMessage = getterOf(DOMException.prototype, 'message');
    // (Without the engine's brand checks, an older glue: every object an object.)
    const kindOf = typeof nativeValueKind === 'function' ? nativeValueKind : (v) => (isObject(v) ? 'object' : 'primitive');
    const isObject = (v) => v !== null && (typeof v === 'object' || typeof v === 'function');
    const BUILTIN_TAG = { __proto__: null, array: 'Array', arguments: 'Arguments', function: 'Function', error: 'Error', boolean: 'Boolean',
      number: 'Number', string: 'String', date: 'Date', regexp: 'RegExp', domexception: 'DOMException' };
    // A property's value when it is data, looked up as V8's JSReceiver::GetDataProperty does: along the prototype
    // chain, an accessor or a proxy on the way giving undefined.
    function dataProperty(o, key) {
      for (let p = o, n = 0; p !== null && n < 100000; n++) {
        if (kindOf(p) === 'proxy') return undefined;
        const d = ownDescriptor(p, key);
        if (d !== undefined) return apply(hasOwn, d, ['value']) ? d.value : undefined;
        p = protoOf(p);
      }
      return undefined;
    }
    const ownData = (o, key) => { const d = ownDescriptor(o, key); return d !== undefined && apply(hasOwn, d, ['value']) ? d.value : undefined; };
    function symbolText(v) {
      if (symbolDescription === undefined) return toStr(v);
      const d = apply(symbolDescription, v, []);
      return 'Symbol(' + (d === undefined ? '' : d) + ')';
    }
    const primitiveText = (v, otherwise) => (isObject(v) || typeof v === 'symbol' ? otherwise : toStr(v));
    // Error.prototype.toString's joining (ECMA-262 §20.5.3.4).
    const joinError = (name, message) => (name === '' ? message : message === '' ? name : name + ': ' + message);
    function regExpText(re) {
      let flags = '';
      for (let i = 0; i < FLAGS.length; i++) if (apply(FLAGS[i][0], re, [])) flags += FLAGS[i][1];
      return '/' + apply(regExpSource, re, []) + '/' + flags;
    }
    // Object.prototype.toString's text, its @@toStringTag a data property's.
    function objectTag(v, kind) {
      const tag = dataProperty(v, tagKey);
      return '[object ' + (typeof tag === 'string' ? tag : BUILTIN_TAG[kind] || 'Object') + ']';
    }
    function domException(v, kind) {
      if (kind === 'domexception') return domName && domMessage ? { __proto__: null, name: apply(domName, v, []), message: apply(domMessage, v, []) } : undefined;
      return kind === 'error' ? domExceptionData(v) : undefined;
    }
    // V8ValueStringBuilder::append: false when an array goes past V8's bounds (10000 items in all, 32 deep), which makes
    // the whole argument's text empty, as V8's.
    function append(state, v, ignoreNullish) {
      if (ignoreNullish && (v === null || v === undefined)) return true;
      let kind = isObject(v) ? kindOf(v) : 'primitive';
      const unbox = kind === 'primitive' ? undefined : UNBOX[kind];
      if (unbox !== undefined) { v = apply(unbox, v, []); kind = 'primitive'; }
      if (kind === 'primitive') {
        state.text += typeof v === 'symbol' ? symbolText(v) : typeof v === 'bigint' ? toStr(v) + 'n' : toStr(v);
        return true;
      }
      if (kind === 'array') return appendArray(state, v);
      if (kind === 'proxy') state.text += '[object Proxy]';
      else if (kind === 'date') state.text += apply(dateText, v, []);
      else if (kind === 'function') state.text += apply(functionText, v, []);
      else if (kind === 'regexp') state.text += regExpText(v);
      else if (kind === 'error' && domException(v, kind) === undefined) {
        const name = dataProperty(v, 'name'), message = dataProperty(v, 'message');
        state.text += joinError(name === undefined ? 'Error' : primitiveText(name, 'Error'), message === undefined ? '' : primitiveText(message, ''));
      } else state.text += objectTag(v, kind);
      return true;
    }
    function appendArray(state, array) {
      for (let n = state.visited; n !== null; n = n.next) if (n.array === array) return true;
      const length = ownData(array, 'length');
      if (length > state.budget || state.depth > 32) return false;
      state.budget -= length;
      state.visited = { __proto__: null, array, next: state.visited };
      state.depth++;
      let ok = true;
      for (let i = 0; i < length; i++) {
        if (i) state.text += ',';
        if (!append(state, dataProperty(array, toStr(i)), true)) { ok = false; break; }
      }
      state.depth--;
      state.visited = state.visited.next;
      return ok;
    }
    function consoleText(v) {
      const state = { __proto__: null, text: '', budget: 10000, depth: 0, visited: null };
      return append(state, v, false) ? state.text : '';
    }
    function exceptionText(v) {
      if (!isObject(v)) return typeof v === 'symbol' ? symbolText(v) : toStr(v);
      const kind = kindOf(v);
      const dom = domException(v, kind);
      if (dom !== undefined) return dom.name + ': ' + dom.message;
      if (kind === 'function') {
        const s = apply(functionText, v, []);
        return s.length > 128 ? apply(stringSlice, s, [0, 111]) + '...<omitted>...' + apply(stringSlice, s, [s.length - 2]) : s;
      }
      if (kind !== 'proxy') {
        const toString = dataProperty(v, 'toString');
        if (kind === 'error' || toString === errorToString) {
          const name = dataProperty(v, 'name'), message = dataProperty(v, 'message');
          return joinError(typeof name === 'string' ? name : '', typeof message === 'string' ? message : '');
        }
        if (toString === objectToString) {
          const ctor = dataProperty(v, 'constructor');
          const name = typeof ctor === 'function' && kindOf(ctor) === 'function' ? dataProperty(ctor, 'name') : undefined;
          if (typeof name === 'string' && name !== '') return '#<' + name + '>';
        }
      }
      return objectTag(v, kind);
    }
    // A frame of a QuickJS stack ("    at f (file:line:column)"; "at file:line:column").
    const FRAME = /\((.+):(\d+):(\d+)\)\s*$/, BARE_FRAME = /at (\S+):(\d+):(\d+)\s*$/;
    const errorStack = getterOf(Error.prototype, 'stack');
    function stackWhere(stack) {
      for (let at = 0; at < stack.length;) {
        let end = apply(stringIndexOf, stack, ['\n', at]);
        if (end < 0) end = stack.length;
        const line = apply(stringSlice, stack, [at, end]);
        const m = apply(regExpExec, FRAME, [line]) || apply(regExpExec, BARE_FRAME, [line]);
        if (m && m[1] !== '<null>') return [m[1], +m[2], +m[3]];
        at = end + 1;
      }
      return undefined;
    }
    // [file, line, column] (1-based) of where an exception was made, for its ErrorEvent, or undefined: V8's, from the
    // stack it captured (__lily_error_where); QuickJS's, its own data (fileName, lineNumber: a SyntaxError's) or its
    // stack, a string made as the error was (an own data property, or ng's [[ErrorData]] through the stack getter taken
    // now). Never V8's `stack`, which formats on reading, through the page's Error.prepareStackTrace.
    function errorWhere(e) {
      if (!isObject(e) || kindOf(e) === 'proxy') return undefined;
      let where;
      if (typeof nativeErrorWhere === 'function') where = nativeErrorWhere(e);
      else {
        let stack = ownData(e, 'stack');
        if (stack === undefined && errorStack !== undefined && kindOf(e) === 'error') stack = apply(errorStack, e, []);
        if (typeof stack === 'string') where = stackWhere(stack);
      }
      const file = ownData(e, 'fileName'), line = ownData(e, 'lineNumber'), column = ownData(e, 'columnNumber');
      return [typeof file === 'string' && file ? file : where ? where[0] : '', typeof line === 'number' && line > 0 ? line : where ? where[1] : 0,
        typeof column === 'number' ? column : where ? where[2] : 0];
    }
    return { __proto__: null, consoleText, exceptionText, errorWhere };
  })();
  const consoleText = textOf.consoleText, exceptionText = textOf.exceptionText, errorWhere = textOf.errorWhere;
  const fail = (name, message) => new DOMException(message || name, name);
  // A URL that does not parse, in Chrome's words (the node runtime has Node's: src/node/js/00-prelude.js). `what` is
  // 'base' for the base, 'href' for the href setter.
  const invalidURL = (input, base, what) => new TypeError(what === 'href' ? `Failed to set 'href': Invalid URL '${input}'.`
    : what === 'base' ? `Failed to construct 'URL': Invalid base URL '${base}'.` : `Failed to construct 'URL': Invalid URL '${input}'.`);

  // ---- Names (XML's Name production, namespaces' validate and extract). ----

  const NAME_START = /[:A-Z_a-zÀ-ÖØ-öø-˿Ͱ-ͽͿ-῿‌-‍⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�]/;
  const NAME = /^[:A-Z_a-zÀ-ÖØ-öø-˿Ͱ-ͽͿ-῿‌-‍⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�\uD800-\uDFFF][:A-Z_a-zÀ-ÖØ-öø-˿Ͱ-ͽͿ-῿‌-‍⁰-↏Ⰰ-⿯、-퟿豈-﷏ﷰ-�\uD800-\uDFFF\-.0-9·̀-ͯ‿-⁀]*$/;
  // The DOM's newer, laxer rules for element and attribute names (2025): no whitespace, no NUL, no / or >.
  const loneSurrogate = (s) => /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/.test(s);
  const validElementName = (name) => !loneSurrogate(name) && validElementName0(name);
  const validElementName0 = (name) => {
    if (name.length === 0) return false;
    if (/^[A-Za-z]/.test(name)) return !/[\t\n\f\r \/>\0]/.test(name);
    return /^[:_\u0080-\uFFFF][A-Za-z0-9\-.:_\u0080-\uFFFF]*$/.test(name);
  };
  const validAttributeName = (name) => name.length > 0 && !/[\t\n\f\r \/=>\0]/.test(name);
  function validateAndExtract(namespace, qualifiedName, element) {
    namespace = namespace === null || namespace === undefined || namespace === '' ? null : String(namespace);
    qualifiedName = String(qualifiedName);
    let prefix = null;
    let local = qualifiedName;
    const colon = qualifiedName.indexOf(':');
    if (colon >= 0) {
      prefix = qualifiedName.slice(0, colon);
      local = qualifiedName.slice(colon + 1);
    }
    if (prefix !== null && (prefix === '' || /[\t\n\f\r \/>\0]/.test(prefix))) throw fail('InvalidCharacterError', 'The qualified name is not valid.');
    if (element ? !validElementName(local) : !validAttributeName(local)) throw fail('InvalidCharacterError', 'The qualified name is not valid.');
    if (prefix !== null && namespace === null) throw fail('NamespaceError', 'A prefix needs a namespace.');
    if (prefix === 'xml' && namespace !== XML_NS) throw fail('NamespaceError', 'The xml prefix is for the XML namespace.');
    if ((qualifiedName === 'xmlns' || prefix === 'xmlns') !== (namespace === XMLNS_NS)) throw fail('NamespaceError', 'xmlns is for the XMLNS namespace.');
    return { namespace, prefix, local };
  }

  // ---- Wrappers: one per node, made the first time script reaches it. ----

  // The node's id under a key every realm shares (Symbol.for), and one table of wrappers for the world: a node keeps
  // the wrapper (and so the realm) it was first given, whichever realm reaches it later (an iframe's or its parent's).
  const ID = Symbol.for('lily.node');
  // (Given to an iframe's realm by the engine, __lily_new_realm's third argument: no global holds it, a page's script
  // cannot reach the world's wrappers, its trusted events or its realms' hooks.)
  const wrappers = shared.wrappers;
  let allowConstruct = 0;
  const idOf = (node) => (node !== null && typeof node === 'object' ? node[ID] : undefined);
  // A node script reached is held: the native side keeps the subtree it is in while its wrapper lives (Dom::reclaim,
  // 09-host.js's reclaimNodes). N.hold gives the root of the node's WEAK subtree when it is in one (its wrappers held
  // weakly, below). Absent from an older engine's glue, which frees nothing.
  const holdNode = typeof N.hold === 'function' ? (id) => (id ? N.hold(id) : 0) : () => 0;

  // ---- Wrappers held weakly: those of the subtrees out of every document. ----
  //
  // A wrapper is held strongly (`wrappers`) while its node is in a document's tree, and while its subtree is out of
  // every one only until the next reclaim: a subtree out of every document that only its held nodes keep (Dom::reclaim
  // reports it, N.held) has its wrappers held weakly from then on (WEAK), by `weak.refs` and as one group, each member
  // keeping the others (script holding one node walks to any other of its subtree, whose expandos and listeners must
  // still be there): the group is collected once script holds none of them. A collected wrapper (`weak.registry`) has
  // its node unheld by the next reclaimNodes, and the subtree is freed by that pass, its ids given again after the
  // quarantine. A change of a WEAK subtree's tree (an insertion, a removal, a shadow root) makes it strong again first
  // (Dom::strengthen; N.promoted, read after each such native call, holds its wrappers strongly before any script
  // runs): the next reclaim weakens what is still out of every document. One state for the world's realms (`shared`):
  // a subtree's wrappers may come from several. Without WeakRef and FinalizationRegistry, wrappers stay strong.
  if (!('weak' in shared)) {
    const weakOn = typeof WeakRef === 'function' && typeof FinalizationRegistry === 'function' && typeof N.held === 'function'
      && typeof N.unhold === 'function' && typeof N.promote === 'function' && typeof N.promoted === 'function'
      && typeof N.weakWrappers === 'function';
    shared.weak = weakOn ? {
      refs: new Map(), // node id -> WeakRef of its wrapper held weakly (`.id` the node's)
      roots: new Map(), // WEAK subtree's root -> WeakRef of its group, or of its one wrapper
      groups: new WeakSet(),
      groupOf: new WeakMap(), // wrapper -> its group (the group keeps all its members, each member its group)
      dead: [], // the WeakRefs whose wrapper was collected, for the next reclaimNodes
      registry: null,
      wrapped: new WeakSet(), // the native functions read N.promoted after (each realm's __dom has its own)
    } : null;
    if (weakOn) {
      const weak = shared.weak;
      weak.registry = new FinalizationRegistry((ref) => { weak.dead.push(ref); });
      N.weakWrappers(1);
    }
  }
  const weak = shared.weak;
  // The wrapper `id` has, made by no one now (null if none, or collected).
  const liveWrapper = (id) => wrappers.get(id) || (weak && weak.refs.get(id)?.deref()) || null;
  // `w` (`id`'s) held weakly, registered for when it is collected. (The WeakRef is the registration's token, never the
  // wrapper: quickjs-ng holds a token strongly, and a wrapper its own token would never be collected.)
  function holdWeakly(w, id) {
    const ref = new WeakRef(w);
    ref.id = id;
    weak.refs.set(id, ref);
    weak.registry.register(w, ref, ref);
  }
  function joinGroup(g, w) { g.members.add(w); weak.groupOf.set(w, g); }
  // `w` (just made for `id`) held weakly with the other wrappers of its WEAK subtree `root`.
  function joinWeakTree(w, id, root) {
    holdWeakly(w, id);
    const ref = weak.roots.get(root);
    const t = ref && ref.deref();
    if (!t) { weak.roots.set(root, new WeakRef(w)); return; }
    if (weak.groups.has(t)) { joinGroup(t, w); return; }
    const g = { members: new Set() };
    weak.groups.add(g);
    joinGroup(g, t);
    joinGroup(g, w);
    weak.roots.set(root, new WeakRef(g));
  }
  // `w` held strongly again (its subtree changed, or is kept otherwise).
  function holdStrongly(w) {
    const id = w[ID];
    weak.groupOf.delete(w);
    const ref = weak.refs.get(id);
    if (ref && ref.deref() === w) {
      weak.registry.unregister(ref);
      weak.refs.delete(id);
    }
    wrappers.set(id, w);
  }
  // The WEAK subtree `root` strong again: its wrappers held strongly, its group undone.
  function strengthenRoot(root) {
    const ref = weak.roots.get(root);
    if (!ref) return;
    weak.roots.delete(root);
    const t = ref.deref();
    if (!t) return;
    if (weak.groups.has(t)) {
      for (const w of t.members) holdStrongly(w);
      t.members.clear();
    } else holdStrongly(t);
  }
  // The subtrees a native change made strong again (Dom::strengthen): their wrappers held strongly, now.
  function settleWeak() {
    const roots = N.promoted();
    for (let i = 0; i < roots.length; i++) strengthenRoot(roots[i]);
  }
  // `id`'s subtree strong again when it is WEAK: something else than its wrappers keeps it from now on (a range's
  // boundary, a task about to fire at it).
  function strengthenNode(id) {
    if (weak && id && weak.roots.size && N.promote(id)) settleWeak();
  }
  // The native changes of a tree read N.promoted after them, while their arguments' wrappers are still on the stack.
  if (weak) for (const name of ['insert', 'remove', 'setTextContent', 'setShadow']) {
    const raw = N[name];
    if (typeof raw !== 'function' || weak.wrapped.has(raw)) continue;
    const settling = function (a, b, c) {
      const r = raw.call(N, a, b, c);
      if (weak.roots.size) settleWeak();
      return r;
    };
    weak.wrapped.add(settling);
    N[name] = settling;
  }
  // What the last native reclaim found of the subtrees kept by their held nodes (N.held): [root, how, count, ids...]
  // each, how 0 (their wrappers held weakly from now on, as one group: the subtree is WEAK) or 1 (strongly again).
  function weakenHeld(report) {
    for (let i = 0; i < report.length;) {
      const root = report[i], how = report[i + 1], count = report[i + 2];
      const at = i + 3;
      i = at + count;
      if (how !== 0) { strengthenRoot(root); continue; }
      const members = [];
      for (let k = at; k < i; k++) {
        const id = report[k];
        let w = wrappers.get(id);
        if (w) {
          wrappers.delete(id);
          holdWeakly(w, id);
          members.push(w);
          continue;
        }
        // Held weakly already (in an older group of this root, given up below); or collected, its node unheld once
        // the registry says so.
        w = weak.refs.get(id)?.deref();
        if (w) { weak.groupOf.get(w)?.members.delete(w); weak.groupOf.delete(w); members.push(w); }
      }
      if (members.length === 0) { weak.roots.delete(root); continue; }
      if (members.length === 1) { weak.roots.set(root, new WeakRef(members[0])); continue; }
      const g = { members: new Set() };
      weak.groups.add(g);
      for (const w of members) joinGroup(g, w);
      weak.roots.set(root, new WeakRef(g));
    }
  }
  // The wrappers the registry found collected: their nodes unheld (unless made again since), for the reclaim to come.
  function unholdCollected() {
    const dead = weak.dead;
    if (!dead.length) return;
    weak.dead = [];
    for (const ref of dead) {
      const id = ref.id;
      if (weak.refs.get(id) !== ref) continue;
      weak.refs.delete(id);
      if (!wrappers.has(id)) N.unhold(id);
    }
  }

  function bind(object, id) {
    Object.defineProperty(object, ID, { value: id });
    const root = holdNode(id);
    if (root && weak) joinWeakTree(object, id, root);
    else wrappers.set(id, object);
    return object;
  }
  if (!shared.realms) {
    const realms = shared.realms = new Map(); // document id -> that realm's wrapper maker
    // The same asked with functions no page may have replaced, for a realm that starts (04-document.js). They are those of
    // the realm that made the Map: with another realm's, QuickJS finds nothing (each of its contexts hashes its own way).
    const get = Map.prototype.get, apply = Reflect.apply;
    shared.makerOf = (doc) => apply(get, realms, [doc]);
  }
  // (`inert`: the document of a template's contents that `id` is or is in, of one of this realm's.)
  const makeWrapper = (id, inert = 0) => {
    if (inert && !documents.has(inert)) inertDocumentMet(inert);
    return bind(nodeObject(Object.create(prototypeOf(id)), id), id);
  };
  function wrap(id) {
    if (!id) return null;
    const known = wrappers.get(id);
    if (known) return known;
    if (weak) {
      const w = weak.refs.get(id)?.deref();
      if (w) return w;
    }
    const kind = N.kind(id);
    // A node freed since its id was taken (a task queued with it): nothing to wrap.
    if (kind === 0) return null;
    const doc = kind === 9 ? id : N.owner(id);
    const maker = shared.realms.get(doc);
    if (maker) return maker(id);
    // A document of templates' contents is of the realm of the document it belongs to, whoever reads it first. (Not put
    // in `realms`, which would keep a frame's realm after its page.)
    const of = N.inertOf(doc);
    return (shared.realms.get(of) || makeWrapper)(id, of && doc);
  }
  const ownDocument = (doc) => { if (!shared.realms.has(doc)) shared.realms.set(doc, makeWrapper); };
  // Documents: their kind ('html' or 'xml'), content type, URL.
  const documents = new Map();
  // The document that the contents of a document's templates belong to (dom/mod.rs makes it), first reached by script.
  function inertDocumentMet(doc) {
    const html = isHtmlDocument(N.inertOf(doc));
    documents.set(doc, { kind: html ? 'html' : 'xml', type: html ? 'text/html' : 'application/xml', url: 'about:blank', base: 'about:blank' });
  }
  const shadowRoots = new Map(); // shadow root id -> { host, mode, delegatesFocus, slotAssignment }
  const hostOf = (id) => shadowRoots.get(id)?.host || 0;

  function requireNode(value, what) {
    if (idOf(value) === undefined && !(value instanceof Attr)) throw new TypeError(`Failed to execute '${what}': parameter is not of type 'Node'.`);
    return value;
  }

  // ---- Live collections. ----

  const isIndex = (key) => /^(0|[1-9]\d*)$/.test(key) && +key < 4294967295;
  // What makes a live list old: any change; a node, or an element, put in or taken out of a tree.
  const anyChange = () => N.version(), nodesMoved = () => N.moved(0), elementsMoved = () => N.moved(1);
  // `compute` gives the list, or a walk that adds to it as far as it is read (its nth item is asked: n + 1 of them) and
  // says when it is at its end: a loop that takes the first item out until none is left goes through the list once.
  // `byName`: { get(key): the object a name gives, undefined for none; keys(): the names, listed as its keys are }.
  function liveList(proto, compute, age = anyChange, byName = null) {
    let cache = null;
    let walk = null;
    let version = -1;
    const items = (last = Infinity) => {
      const v = age();
      if (v !== version || cache === null) {
        const made = compute();
        walk = typeof made === 'function' ? made : null;
        cache = walk ? [] : made;
        version = v;
      }
      if (walk !== null && cache.length <= last && walk(cache, last)) walk = null;
      return cache;
    };
    // An HTMLCollection's supported names: ids, then (HTML elements) names, in tree order, each once.
    const elements = proto === HTMLCollection.prototype || proto === HTMLOptionsCollection.prototype;
    const named = (key) => byName !== null ? byName.get(key) : elements ? namedItem(items(), key) ?? undefined : undefined;
    const target = Object.create(proto);
    collectionItems.set(target, items);
    const proxy = new Proxy(target, {
      get(t, key, receiver) {
        if (typeof key === 'string') {
          if (isIndex(key)) {
            const i = +key;
            const list = items(i);
            return i < list.length ? wrapItem(list[i]) : undefined;
          }
          if ((elements || byName !== null) && !(key in t)) return named(key);
        }
        return Reflect.get(t, key, receiver === proxy ? t : receiver);
      },
      has(t, key) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) return +key < items(+key).length;
        return Reflect.has(t, key) || (typeof key === 'string' && named(key) !== undefined);
      },
      ownKeys(t) {
        const list = items();
        const keys = list.map((_, i) => String(i));
        if (byName !== null) {
          for (const n of byName.keys()) if (!isIndex(n) && !(n in t)) keys.push(n);
        } else if (elements) {
          const names = [];
          for (const x of list) {
            const id = typeof x === 'number' ? x : idOf(x);
            const i = N.getAttrNS(id, '', 'id');
            if (i && !names.includes(i)) names.push(i);
            const n = N.ns(id) === 1 ? N.getAttrNS(id, '', 'name') : null;
            if (n && !names.includes(n)) names.push(n);
          }
          for (const n of names) if (!keys.includes(n) && !Object.prototype.hasOwnProperty.call(t, n)) keys.push(n);
        }
        return keys.concat(Reflect.ownKeys(t).filter((k) => !keys.includes(k)));
      },
      getOwnPropertyDescriptor(t, key) {
        if (typeof key === 'string' && isIndex(key)) {
          const list = items(+key);
          if (+key < list.length) return { value: wrapItem(list[+key]), writable: false, enumerable: true, configurable: true };
          return undefined;
        }
        if (typeof key === 'string' && (elements || byName !== null) && !(key in t)) {
          const value = named(key);
          if (value !== undefined) return { value, writable: false, enumerable: byName !== null || proto === HTMLOptionsCollection.prototype, configurable: true };
        }
        return Reflect.getOwnPropertyDescriptor(t, key);
      },
      set(t, key, value, receiver) {
        if (typeof key === 'string' && isIndex(key)) return false;
        if (typeof key === 'string' && !(key in t) && named(key) !== undefined) return false;
        return Reflect.set(t, key, value, receiver === proxy ? t : receiver);
      },
      deleteProperty(t, key) {
        if (typeof key === 'string' && isIndex(key)) return +key >= items(+key).length;
        if (typeof key === 'string' && !Object.prototype.hasOwnProperty.call(t, key) && named(key) !== undefined) return false;
        return Reflect.deleteProperty(t, key);
      },
      defineProperty(t, key, d) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) return false;
        return Reflect.defineProperty(t, key, d);
      },
    });
    collectionItems.set(proxy, items);
    return proxy;
  }
  const collectionItems = new WeakMap();
  const wrapItem = (x) => (typeof x === 'number' ? wrap(x) : x);
  // An object script gets for a node and may keep (its childNodes, style, dataset, classList, an Attr...) holds the
  // node's wrapper: the node's subtree is not freed, nor its id given to another node, while script holds the object.
  // Cached by the wrapper (a WeakMap), such objects go with it.
  const pins = new WeakMap(); // object -> the wrapper of the node it is for
  const pinTo = (object, id) => { const w = wrap(id); if (w) pins.set(object, w); return object; };
  // The object `make()` gives for the node `id`, made once per wrapper: `cache` is a WeakMap by wrapper.
  function perNode(cache, id, make) {
    const w = wrap(id);
    let o = cache.get(w);
    if (o === undefined) {
      o = make();
      cache.set(w, o);
      pins.set(o, w);
    }
    return o;
  }
  function staticList(array) {
    const list = Object.create(NodeList.prototype);
    array.forEach((x, i) => Object.defineProperty(list, i, { value: wrapItem(x), enumerable: true }));
    collectionItems.set(list, () => array);
    staticLists.add(list);
    return list;
  }
  const staticLists = new WeakSet();
  function namedItem(items, name) {
    if (name === '') return null;
    for (const x of items) {
      const id = typeof x === 'number' ? x : idOf(x);
      if (N.getAttr(id, 'id') === name) return wrap(id);
      if (N.ns(id) === 1 && N.getAttr(id, 'name') === name) return wrap(id);
    }
    return null;
  }

  class NodeList {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return listItems(this).length; }
    item(index) {
      index = index >>> 0;
      const list = listItems(this, index);
      return index < list.length ? wrapItem(list[index]) : null;
    }
    // (As Array.prototype's: up to the length there was, over the list as each call leaves it.)
    forEach(callback, thisArg) {
      const n = listItems(this).length;
      for (let i = 0; i < n; i++) {
        const list = listItems(this, i);
        if (i < list.length) callback.call(thisArg, wrapItem(list[i]), i, this);
      }
    }
    *entries() { let i = 0; for (const x of walked(this)) yield [i++, x]; }
    *keys() { let i = 0; for (const _ of walked(this)) yield i++; }
    values() { return walked(this); }
    [Symbol.iterator]() { return this.values(); }
  }
  class HTMLCollection {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return listItems(this).length; }
    item(index) {
      index = index >>> 0;
      const list = listItems(this, index);
      return index < list.length ? wrapItem(list[index]) : null;
    }
    namedItem(name) { return namedItem(listItems(this), String(name)); }
    [Symbol.iterator]() { return walked(this); }
  }
  /** A collection gone through by index, as the list is at each step: a live one changes under a loop over it. */
  function* walked(collection) {
    for (let i = 0; ; i++) {
      const list = listItems(collection, i);
      if (i >= list.length) return;
      yield wrapItem(list[i]);
    }
  }
  /** A collection's items: all of them, or at least those up to the index `last`. */
  function listItems(collection, last) {
    const f = collectionItems.get(collection);
    if (!f) throw new TypeError('Illegal invocation');
    return f(last);
  }
  const childIds = (id) => {
    const out = [];
    for (let c = N.first(id); c; c = N.next(c)) out.push(c);
    return out;
  };
  const childElementIds = (id) => childIds(id).filter((c) => N.kind(c) === 1);
  /**
   * `id`'s children, for a live list: walked as far as it is read. All of them (`nodesMoved`), or the elements `keep` holds
   * (`elementsMoved`): it is then the last element gone past that the walk goes on from, kept or not. A text after it may
   * leave, or go elsewhere, without the list being old; an element may not.
   */
  const childWalk = (id, keep) => () => {
    let passed = 0;
    return (out, last) => {
      for (let c = passed ? N.next(passed) : N.first(id); c; c = N.next(c)) {
        if (keep !== undefined && N.kind(c) !== 1) continue;
        passed = c;
        if (keep === undefined || keep(c)) out.push(c);
        if (out.length > last) return false;
      }
      return true;
    };
  };
  const childNodesCache = new WeakMap(); // wrapper -> its childNodes
  const childrenCache = new WeakMap(); // wrapper -> its children
  const childNodesOf = (id) => perNode(childNodesCache, id, () => liveList(NodeList.prototype, childWalk(id), nodesMoved));
  const childrenOf = (id) => perNode(childrenCache, id, () => liveList(HTMLCollection.prototype, childWalk(id, () => true), elementsMoved));

  // ---- EventTarget (events.js fills dispatch in). ----

  // What stands for an iframe's window (`contentWindow`, 0863-goes.js) -> the window it stands for now: its listeners are that
  // one's.
  const standIns = shared.standIns || (shared.standIns = new WeakMap());
  const eventTargetOf = (t) => (t !== null && typeof t === 'object' ? standIns.get(t)?.() ?? t : t);
  class EventTarget {
    constructor() {}
    addEventListener(type, callback, options) { addListener(eventTargetOf(this), type, callback, options); }
    removeEventListener(type, callback, options) { removeListener(eventTargetOf(this), type, callback, options); }
    dispatchEvent(event) { return dispatchFromScript(eventTargetOf(this), event); }
  }

  // ---- Node. ----

  class Node extends EventTarget {
    constructor() {
      super();
      if (!allowConstruct) throw new TypeError('Illegal constructor');
    }
    get nodeType() { return N.kind(this[ID]); }
    get nodeName() {
      const id = this[ID];
      switch (N.kind(id)) {
        case 1: return qualifiedTagName(id);
        case 3: return '#text';
        case 4: return '#cdata-section';
        case 7: return N.string(id, 0);
        case 8: return '#comment';
        case 9: return '#document';
        case 10: return N.string(id, 0);
        case 11: return '#document-fragment';
      }
      return '';
    }
    get baseURI() { const id = this[ID]; return documentBaseURL(N.kind(id) === 9 ? id : N.owner(id)); }
    get isConnected() { return isConnected(this[ID]); }
    get ownerDocument() { const id = this[ID]; return N.kind(id) === 9 ? null : wrap(N.owner(id)); }
    getRootNode(options) {
      let id = N.root(this[ID]);
      if (options && options.composed) while (shadowRoots.has(id)) id = N.root(shadowRoots.get(id).host);
      return wrap(id);
    }
    get parentNode() { return wrap(N.parent(this[ID])); }
    get parentElement() { const p = N.parent(this[ID]); return p && N.kind(p) === 1 ? wrap(p) : null; }
    hasChildNodes() { return N.first(this[ID]) !== 0; }
    get childNodes() { return childNodesOf(this[ID]); }
    get firstChild() { return wrap(N.first(this[ID])); }
    get lastChild() { return wrap(N.last(this[ID])); }
    get previousSibling() { return wrap(N.prev(this[ID])); }
    get nextSibling() { return wrap(N.next(this[ID])); }
    get nodeValue() {
      const k = N.kind(this[ID]);
      return k === 3 || k === 4 || k === 7 || k === 8 ? N.string(this[ID], 3) : null;
    }
    set nodeValue(value) {
      const k = N.kind(this[ID]);
      if (k === 3 || k === 4 || k === 7 || k === 8) replaceData(this[ID], 0, Infinity, value === null || value === undefined ? '' : String(value));
    }
    get textContent() {
      const k = N.kind(this[ID]);
      return k === 9 || k === 10 ? null : N.string(this[ID], 4);
    }
    set textContent(value) {
      const id = this[ID];
      const k = N.kind(id);
      value = value === null || value === undefined ? '' : String(value);
      if (k === 1 || k === 11) {
        focusTakenOut(id, true);
        const removed = childIds(id);
        const wasConnected = removed.length > 0 && isConnected(id);
        if (rangesLive() || liveIterators.size) for (const c of removed) { if (rangesLive()) rangesRemoving(c, id); if (liveIterators.size) iteratorsRemoving(c); }
        focusDropped(id, true);
        for (const c of removed) beforeRemove(c);
        const text = N.setTextContent(id, value);
        if (wasConnected) for (const c of removed) for (const d of inclusiveDescendantsShadowIncluding(c)) disconnectedSteps(d);
        for (const c of removed) afterRemove(c, id);
        if (removed.length || text) queueChildList(id, text ? [text] : [], removed, 0, 0);
        if (text && rangesLive()) rangesInserted(id, text);
        childrenChanged(id);
        if (text && isConnected(text)) connectedSteps(text);
      } else if (k === 3 || k === 4 || k === 7 || k === 8) replaceData(id, 0, Infinity, value);
    }
    normalize() {
      const id = this[ID];
      for (let d of [id, ...descendantIds(id)]) {
        if (N.kind(d) !== 1 && N.kind(d) !== 11 && N.kind(d) !== 9) continue;
        let c = N.first(d);
        while (c) {
          const next = N.next(c);
          if (N.kind(c) === 3) {
            let data = N.string(c, 3);
            if (data === '') {
              removeNode(c);
              c = next;
              continue;
            }
            let n = next;
            let joined = '';
            while (n && N.kind(n) === 3) {
              joined += N.string(n, 3);
              const after = N.next(n);
              n = after;
            }
            if (joined) {
              replaceData(c, data.length, 0, joined);
              // The DOM's normalize: live ranges in or between the following text nodes move into this one, then
              // those nodes go.
              let length = data.length;
              const merged = [];
              for (let r = N.next(c); r && N.kind(r) === 3; r = N.next(r)) {
                if (rangesLive()) rangesMerging(c, r, length);
                length += N.string(r, 3).length;
                merged.push(r);
              }
              for (const r of merged) removeNode(r);
            }
            c = N.next(c);
          } else c = next;
        }
      }
    }
    cloneNode(deep = false) {
      const id = this[ID];
      if (shadowRoots.has(id)) throw fail('NotSupportedError', 'A shadow root cannot be cloned.');
      return wrap(cloneId(id, !!deep, N.kind(id) === 9 ? 0 : N.owner(id)));
    }
    isEqualNode(other) { return other !== null && other !== undefined && equalNodes(this[ID], idOf(other)); }
    isSameNode(other) { return this === other; }
    compareDocumentPosition(other) {
      requireNode(other, 'compareDocumentPosition');
      if (this === other) return 0;
      const a = attrOwnerOrSelf(this), b = attrOwnerOrSelf(other);
      if (this instanceof Attr && other instanceof Attr && a === b && a) return 32 | (attrIndex(this) < attrIndex(other) ? 4 : 2);
      if (!a || !b) return 1 | 32 | (a < b ? 4 : 2);
      if (a === b) return this instanceof Attr ? 32 | 4 : 32 | 2;
      let r = N.compare(a, b);
      if (this instanceof Attr && (r & 16)) r = 4;
      else if (other instanceof Attr && (r & 8)) r = 2;
      return r;
    }
    contains(other) {
      if (other === null || other === undefined) return false;
      requireNode(other, 'contains');
      const o = idOf(other);
      return o !== undefined && N.contains(this[ID], o);
    }
    lookupPrefix(namespace) {
      if (!namespace) return null;
      return locatePrefix(elementForLookup(this), String(namespace));
    }
    lookupNamespaceURI(prefix) { return locateNamespace(elementForLookup(this), prefix === '' || prefix === undefined ? null : prefix); }
    isDefaultNamespace(namespace) {
      namespace = namespace === '' || namespace === undefined ? null : namespace;
      return locateNamespace(elementForLookup(this), null) === namespace;
    }
    insertBefore(node, child) {
      requireNode(node, 'insertBefore');
      if (child !== null && child !== undefined) requireNode(child, 'insertBefore');
      return wrap(preInsert(idOf(node), this[ID], child === null || child === undefined ? 0 : idOf(child)));
    }
    appendChild(node) {
      requireNode(node, 'appendChild');
      return wrap(preInsert(idOf(node), this[ID], 0));
    }
    replaceChild(node, child) {
      requireNode(node, 'replaceChild');
      requireNode(child, 'replaceChild');
      return wrap(replaceChildId(idOf(child), idOf(node), this[ID]));
    }
    removeChild(child) {
      requireNode(child, 'removeChild');
      const c = idOf(child);
      // (Asked again when what had the focus in it was told that it loses it: the page's handlers may have moved it.)
      if (N.parent(c) !== this[ID] || (focusTakenOut(c) && N.parent(c) !== this[ID])) throw fail('NotFoundError', 'The node to be removed is not a child of this node.');
      removeNode(c);
      return child;
    }
  }
  constants(Node, { ELEMENT_NODE: 1, ATTRIBUTE_NODE: 2, TEXT_NODE: 3, CDATA_SECTION_NODE: 4, ENTITY_REFERENCE_NODE: 5, ENTITY_NODE: 6,
    PROCESSING_INSTRUCTION_NODE: 7, COMMENT_NODE: 8, DOCUMENT_NODE: 9, DOCUMENT_TYPE_NODE: 10, DOCUMENT_FRAGMENT_NODE: 11, NOTATION_NODE: 12,
    DOCUMENT_POSITION_DISCONNECTED: 1, DOCUMENT_POSITION_PRECEDING: 2, DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8,
    DOCUMENT_POSITION_CONTAINED_BY: 16, DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32 });

  const attrOwnerOrSelf = (node) => (node instanceof Attr ? (node.ownerElement ? idOf(node.ownerElement) : 0) : idOf(node));
  function elementForLookup(node) {
    if (node instanceof Attr) return node.ownerElement ? idOf(node.ownerElement) : 0;
    const id = node[ID];
    switch (N.kind(id)) {
      case 1: return id;
      case 9: { const e = documentElementOf(id); return e; }
      case 10: case 11: return 0;
      default: { const p = N.parent(id); return p && N.kind(p) === 1 ? p : 0; }
    }
  }
  function locateNamespace(id, prefix) {
    if (!id) return null;
    for (let e = id; e; ) {
      if (N.kind(e) !== 1) break;
      const ns = N.string(e, 2) || null;
      const pf = N.string(e, 1) || null;
      if (prefix === 'xml') return XML_NS;
      if (prefix === 'xmlns') return XMLNS_NS;
      if (ns !== null && pf === prefix) return ns;
      const value = prefix === null ? N.getAttrNS(e, XMLNS_NS, 'xmlns') : N.getAttrNS(e, XMLNS_NS, prefix);
      if (value !== null) return value === '' ? null : value;
      const p = N.parent(e);
      e = p && N.kind(p) === 1 ? p : 0;
    }
    return null;
  }
  function locatePrefix(id, namespace) {
    for (let e = id; e; ) {
      if (N.string(e, 2) === namespace && N.string(e, 1)) return N.string(e, 1);
      const count = N.attrCount(e);
      for (let i = 0; i < count; i++) {
        if (N.attrAt(e, i, 1) === 'xmlns' && N.attrAt(e, i, 3) === namespace) return N.attrAt(e, i, 2);
      }
      const p = N.parent(e);
      e = p && N.kind(p) === 1 ? p : 0;
    }
    return null;
  }

  // In document order, from a stack (a subtree nested thousands deep overflowed the stack: audit of 2026-11-25, N4).
  function descendantIds(id) {
    const out = [];
    const stack = [];
    for (let c = N.last(id); c; c = N.prev(c)) stack.push(c);
    while (stack.length) {
      const n = stack.pop();
      out.push(n);
      for (let c = N.last(n); c; c = N.prev(c)) stack.push(c);
    }
    return out;
  }
  const inclusiveDescendants = (id) => [id, ...descendantIds(id)];
  function isConnected(id) {
    let root = N.root(id);
    while (shadowRoots.has(root)) root = N.root(shadowRoots.get(root).host);
    return N.kind(root) === 9;
  }
  function inDocument(id) {
    let root = N.root(id);
    while (shadowRoots.has(root)) root = N.root(shadowRoots.get(root).host);
    return N.kind(root) === 9 ? root : 0;
  }

  function equalNodes(a, b) {
    if (a === undefined || b === undefined) return false;
    if (N.kind(a) !== N.kind(b)) return false;
    switch (N.kind(a)) {
      case 10:
        if (N.string(a, 0) !== N.string(b, 0) || N.string(a, 7) !== N.string(b, 7) || N.string(a, 8) !== N.string(b, 8)) return false;
        break;
      case 1: {
        if (N.string(a, 2) !== N.string(b, 2) || N.string(a, 1) !== N.string(b, 1) || N.string(a, 0) !== N.string(b, 0)) return false;
        const count = N.attrCount(a);
        if (count !== N.attrCount(b)) return false;
        for (let i = 0; i < count; i++) {
          const v = N.getAttrNS(b, N.attrAt(a, i, 0), N.attrAt(a, i, 2));
          if (v !== N.attrAt(a, i, 3)) return false;
        }
        break;
      }
      case 7:
        if (N.string(a, 0) !== N.string(b, 0) || N.string(a, 3) !== N.string(b, 3)) return false;
        break;
      case 3: case 4: case 8:
        if (N.string(a, 3) !== N.string(b, 3)) return false;
        break;
    }
    const ca = childIds(a), cb = childIds(b);
    if (ca.length !== cb.length) return false;
    return ca.every((c, i) => equalNodes(c, cb[i]));
  }

  // ---- Mutation: the DOM Standard's algorithms, observers' records queued on the way. ----

  function ensurePreInsertionValidity(node, parent, child) {
    const pk = N.kind(parent);
    if (pk !== 9 && pk !== 11 && pk !== 1) throw fail('HierarchyRequestError', 'This node type does not support this method.');
    if (N.contains(node, parent) || hostIncludingInclusiveAncestor(node, parent)) throw fail('HierarchyRequestError', 'The new child element contains the parent.');
    if (child && N.parent(child) !== parent) throw fail('NotFoundError', 'The node before which the new node is to be inserted is not a child of this node.');
    const nk = N.kind(node);
    if (nk !== 11 && nk !== 10 && nk !== 1 && nk !== 3 && nk !== 4 && nk !== 7 && nk !== 8) throw fail('HierarchyRequestError', 'This node type cannot be inserted.');
    // A CDATA section is a Text node too.
    if (((nk === 3 || nk === 4) && pk === 9) || (nk === 10 && pk !== 9)) throw fail('HierarchyRequestError', 'This node type cannot be inserted here.');
    if (pk === 9) {
      const children = childIds(parent);
      const elements = children.filter((c) => N.kind(c) === 1);
      const doctypeIndex = children.findIndex((c) => N.kind(c) === 10);
      const childIndex = child ? children.indexOf(child) : children.length;
      const elementAfter = children.slice(childIndex).some((c) => N.kind(c) === 1);
      if (nk === 11) {
        const kids = childIds(node);
        const ek = kids.filter((c) => N.kind(c) === 1).length;
        if (kids.some((c) => N.kind(c) === 3 || N.kind(c) === 4)) throw fail('HierarchyRequestError', 'A document cannot have text children.');
        if (ek > 1 || (ek === 1 && (elements.length > 0 || (child && N.kind(child) === 10) || (child && children.slice(childIndex + 1).some((c) => N.kind(c) === 10)))))
          throw fail('HierarchyRequestError', 'A document can have only one element child.');
      } else if (nk === 1) {
        if (elements.length > 0 || (child && N.kind(child) === 10) || (child && children.slice(childIndex + 1).some((c) => N.kind(c) === 10)))
          throw fail('HierarchyRequestError', 'A document can have only one element child.');
      } else if (nk === 10) {
        if (doctypeIndex >= 0 || (child && children.slice(0, childIndex).some((c) => N.kind(c) === 1)) || (!child && elements.length > 0))
          throw fail('HierarchyRequestError', 'A document can have only one doctype, before its element.');
        void elementAfter;
      }
    }
  }
  function hostIncludingInclusiveAncestor(node, parent) {
    let root = N.root(parent);
    while (shadowRoots.has(root)) {
      const h = shadowRoots.get(root).host;
      if (N.contains(node, h)) return true;
      root = N.root(h);
    }
    return false;
  }
  // What goes elsewhere leaves its parent first: true when the page heard that the focus in it is lost. Its handlers may have
  // had it leave themselves: refused then, as in Blink, whose RemoveChild does it.
  function leaveFirst(node) {
    const from = N.parent(node);
    if (!focusTakenOut(node)) return false;
    if (N.parent(node) !== from) throw fail('NotFoundError', 'The node to be removed is no longer a child of this node.');
    return true;
  }
  function preInsert(node, parent, child) {
    ensurePreInsertionValidity(node, parent, child);
    let reference = child;
    if (reference === node) reference = N.next(node);
    // (What had the focus in it was told: taken out, then all asked again of the tree the page's handlers left, as Blink.)
    if (leaveFirst(node)) {
      if (N.parent(node)) removeNode(node, false);
      ensurePreInsertionValidity(node, parent, reference);
    }
    insertNode(node, parent, reference, false);
    return node;
  }
  // Insert `node` into `parent` before `child` (0: last).
  function insertNode(node, parent, child, suppress) {
    const nodes = N.kind(node) === 11 ? childIds(node) : [node];
    if (N.kind(node) === 11) {
      if (!suppress) queueChildList(node, [], nodes, 0, 0);
      for (const c of nodes) N.remove(c);
    } else if (N.parent(node)) removeNode(node, false);
    if (nodes.length === 0) return;
    const doc = N.kind(parent) === 9 ? parent : N.owner(parent);
    const previous = child ? N.prev(child) : N.last(parent);
    for (const n of nodes) {
      adoptInto(n, doc);
      N.insert(parent, n, child);
      if (rangesLive()) rangesInserted(parent, n);
    }
    if (!suppress) queueChildList(parent, nodes, [], previous, child);
    childrenChanged(parent);
    for (const n of nodes) {
      for (const d of inclusiveDescendantsShadowIncluding(n)) {
        if (isConnected(d)) connectedSteps(d);
      }
    }
  }
  // From a stack, in the recursion's order (a node, its shadow root's children, then its own): every insertion walks
  // what it inserts, and a subtree nested thousands deep overflowed the stack (audit of 2026-11-25, N4).
  function inclusiveDescendantsShadowIncluding(id) {
    const out = [];
    const stack = [id];
    while (stack.length) {
      const n = stack.pop();
      out.push(n);
      const kids = [];
      const sr = shadowOf.get(n);
      if (sr) for (let c = N.first(sr); c; c = N.next(c)) kids.push(c);
      for (let c = N.first(n); c; c = N.next(c)) kids.push(c);
      for (let k = kids.length - 1; k >= 0; k--) stack.push(kids[k]);
    }
    return out;
  }
  const shadowOf = new Map(); // host id -> shadow root id
  function removeNode(node, suppress) {
    const parent = N.parent(node);
    if (!parent) return;
    const previous = N.prev(node), next = N.next(node);
    if (rangesLive()) rangesRemoving(node, parent);
    if (liveIterators.size) iteratorsRemoving(node);
    const wasConnected = isConnected(node);
    beforeRemove(node);
    // (Suppressed, its caller asked it for all it takes out.)
    if (!suppress) {
      focusDropped(node);
      queueChildList(parent, [], [node], previous, next);
    }
    N.remove(node);
    if (wasConnected) for (const d of inclusiveDescendantsShadowIncluding(node)) disconnectedSteps(d);
    childrenChanged(parent);
    afterRemove(node, parent);
  }
  function replaceChildId(child, node, parent) {
    const pk = N.kind(parent);
    if (pk !== 9 && pk !== 11 && pk !== 1) throw fail('HierarchyRequestError', 'This node type does not support this method.');
    if (N.contains(node, parent) || hostIncludingInclusiveAncestor(node, parent)) throw fail('HierarchyRequestError', 'The new child element contains the parent.');
    if (N.parent(child) !== parent) throw fail('NotFoundError', 'The node to be replaced is not a child of this node.');
    const nk = N.kind(node);
    if (nk !== 11 && nk !== 10 && nk !== 1 && nk !== 3 && nk !== 4 && nk !== 7 && nk !== 8) throw fail('HierarchyRequestError', 'This node type cannot be inserted.');
    // A CDATA section is a Text node too.
    if (((nk === 3 || nk === 4) && pk === 9) || (nk === 10 && pk !== 9)) throw fail('HierarchyRequestError', 'This node type cannot be inserted here.');
    if (pk === 9) {
      const children = childIds(parent);
      const others = children.filter((c) => c !== child);
      const childIndex = children.indexOf(child);
      if (nk === 11) {
        const kids = childIds(node);
        const ek = kids.filter((c) => N.kind(c) === 1).length;
        if (kids.some((c) => N.kind(c) === 3 || N.kind(c) === 4)) throw fail('HierarchyRequestError', 'A document cannot have text children.');
        if (ek > 1 || (ek === 1 && (others.some((c) => N.kind(c) === 1) || children.slice(childIndex + 1).some((c) => N.kind(c) === 10))))
          throw fail('HierarchyRequestError', 'A document can have only one element child.');
      } else if (nk === 1) {
        if (others.some((c) => N.kind(c) === 1) || children.slice(childIndex + 1).some((c) => N.kind(c) === 10))
          throw fail('HierarchyRequestError', 'A document can have only one element child.');
      } else if (nk === 10) {
        if (others.some((c) => N.kind(c) === 10) || children.slice(0, childIndex).some((c) => N.kind(c) === 1))
          throw fail('HierarchyRequestError', 'A document can have only one doctype, before its element.');
      }
    }
    if (focusTakenOut(child) && N.parent(child) !== parent) throw fail('NotFoundError', 'The node to be replaced is not a child of this node.');
    let reference = N.next(child);
    if (reference === node) reference = N.next(node);
    const previous = N.prev(child);
    const nodes = N.kind(node) === 11 ? childIds(node) : [node];
    const told = leaveFirst(node);
    if (N.parent(node)) removeNode(node, false);
    const removed = [];
    if (N.parent(child) === parent) {
      removed.push(child);
      focusDropped(child);
      removeNode(child, true);
    }
    if (told) ensurePreInsertionValidity(node, parent, reference);
    insertNode(node, parent, reference, true);
    queueChildList(parent, nodes, removed, previous, reference);
    return child;
  }
  // Replace all children of `parent` with `node` (null: none); its records as one.
  function replaceAll(node, parent) {
    const left = focusTakenOut(parent, true), moved = node !== 0 && leaveFirst(node);
    if (node && (left || moved)) {
      if (N.parent(node)) removeNode(node, false);
      if (N.kind(parent) === 9) ensureDocumentReplacement(node);
      else ensurePreInsertionValidity(node, parent, 0);
    }
    focusDropped(parent, true);
    const removed = childIds(parent);
    const added = node === 0 ? [] : N.kind(node) === 11 ? childIds(node) : [node];
    for (const c of removed) removeNode(c, true);
    if (node) insertNode(node, parent, 0, true);
    if (added.length || removed.length) queueChildList(parent, added, removed, 0, 0);
  }
  // What N.adopt and N.brings say a subtree has (dom/mod.rs names the same).
  const BRINGS_IMG = 1, BRINGS_PICTURE = 2, BRINGS_SHADOW = 4, BRINGS_WRAPPER = 8, BRINGS_MEDIA = 16;
  function adoptInto(id, doc) {
    const old = N.owner(id);
    if (N.kind(id) === 9) return;
    if (old === doc) return;
    // (An on… attribute that came where nothing runs is no handler, there nor where its element goes: Blink makes a handler, or
    // none, as the attribute comes.)
    if (scriptless(old)) for (const d of inclusiveDescendantsShadowIncluding(id)) materializeHandlersOf(d);
    const brings = N.adopt(id, doc);
    if (worldPages.count > 1) pageCrossed(id, old, doc);
    rangesAdopted(old);
    if (brings & (BRINGS_IMG | BRINGS_PICTURE)) picturesBrought(id, brings, old);
    if (brings & BRINGS_MEDIA) mediaBrought(id);
    // (Rows cloned from a template come here by the thousand: their nodes are gone through only when one may have
    // something of its own to see to.)
    if (!(brings & BRINGS_SHADOW || (brings & BRINGS_WRAPPER && attrsMade) || adoptedHooked())) return;
    for (const d of inclusiveDescendantsShadowIncluding(id)) {
      const attrs = attrsOf(d);
      if (attrs) for (const a of attrs.values()) attrState.get(a).document = doc;
      const sr = shadowOf.get(d);
      if (sr) {
        const inside = N.adopt(sr, doc);
        picturesBrought(sr, inside, old);
        if (inside & BRINGS_MEDIA) mediaBrought(sr);
      }
      adoptedSteps(d, old, doc);
    }
  }
  function cloneId(id, deep, owner) {
    const k = N.kind(id);
    if (deep) settleStyles(); else settleStyle(id);
    const copy = N.clone(id, deep ? 1 : 0, owner);
    if (k === 9) {
      const d = documents.get(id) || { kind: 'html', type: 'text/html', url: 'about:blank' };
      documents.set(copy, { ...d, base: undefined });
      N.setHtmlDocument(copy, d.kind !== 'xml');
      N.setQuirks(copy, N.quirks(id));
    }
    // Cloning steps (an input's value and checkedness, a script's "already started"), each node with its copy, in the
    // recursion's order (a node, its children, then its template's content), from a stack: a subtree nested 3,000 deep
    // overflowed (audit of 2026-11-25, N4).
    if (cloningHooked()) {
      const stack = [[id, copy]];
      while (stack.length) {
        const [a, b] = stack.pop();
        if (N.kind(a) === 1) cloningSteps(a, b);
        if (!deep) continue;
        const next = [];
        for (let x = N.first(a), y = N.first(b); x && y; x = N.next(x), y = N.next(y)) next.push([x, y]);
        const ta = N.kind(a) === 1 && N.templateContent(a);
        if (ta) for (let x = N.first(ta), y = N.first(N.templateContent(b)); x && y; x = N.next(x), y = N.next(y)) next.push([x, y]);
        for (let k = next.length - 1; k >= 0; k--) stack.push(next[k]);
      }
    }
    if (k !== 9 && !noScripting(owner)) {
      const brings = N.brings(copy) & (N.owner(id) !== owner ? BRINGS_IMG | BRINGS_PICTURE : BRINGS_IMG);
      if (brings) picturesBrought(copy, brings);
    }
    return copy;
  }
  let cloningHooked = () => false;

  function replaceData(id, offset, count, data) {
    const old = N.string(id, 3);
    const length = old.length;
    if (offset > length) throw fail('IndexSizeError', 'The offset is greater than the data length.');
    if (offset + count > length) count = length - offset;
    queueCharacterData(id, old);
    N.setData(id, old.slice(0, offset) + data + old.slice(offset + count));
    if (rangesLive()) rangesReplaceData(id, offset, count, data.length);
    characterDataChanged(id);
  }

  // Hooks other files fill in.
  let connectedSteps = () => {};
  let disconnectedSteps = () => {};
  let adoptedSteps = () => {};
  // Whether some element may have `adoptedSteps` of its own; the ranges in what was adopted out of a document.
  let adoptedHooked = () => false;
  let rangesAdopted = () => {};
  let cloningSteps = () => {};
  let childrenChanged = () => {};
  let characterDataChanged = () => {};
  let beforeRemove = () => {};
  // What has the focus leaves with `node`, or with what `node` holds (`within`): it loses it first, still in its place,
  // and hears of it (true: the page's handlers ran, what was found before them is to be found again); or it lost it, unheard.
  let focusTakenOut = (_node, _within) => false;
  let focusDropped = (_node, _within) => {};
  let afterRemove = () => {};
  const liveRanges = new Set();
  // Whether any realm over these nodes (an iframe's and its parent's) has live ranges: a change made by any realm's code
  // moves them all, as one DOM does in a browser (08-range.js).
  let rangesLive = () => liveRanges.size > 0;
  const liveIterators = new Set();
  let rangesInserted = () => {};
  let rangesRemoving = () => {};
  let rangesReplaceData = () => {};
  let iteratorsRemoving = () => {};
  const mutationRecords = [];
  let queueChildList = () => {};
  let queueCharacterData = () => {};
  let queueAttribute = () => {};

  // ---- CharacterData, Text, Comment, ProcessingInstruction, CDATASection. ----

  class CharacterData extends Node {
    get data() { return N.string(this[ID], 3); }
    set data(value) { replaceData(this[ID], 0, Infinity, value === null ? '' : String(value)); }
    get length() { return N.string(this[ID], 3).length; }
    substringData(offset, count) {
      characterDataArguments('substringData', arguments.length, 2);
      const data = N.string(this[ID], 3);
      offset = offset >>> 0;
      count = count >>> 0;
      if (offset > data.length) throw fail('IndexSizeError', 'The offset is greater than the data length.');
      return data.substring(offset, offset + count);
    }
    appendData(data) {
      characterDataArguments('appendData', arguments.length, 1);
      replaceData(this[ID], N.string(this[ID], 3).length, 0, String(data));
    }
    insertData(offset, data) {
      characterDataArguments('insertData', arguments.length, 2);
      replaceData(this[ID], offset >>> 0, 0, String(data));
    }
    deleteData(offset, count) {
      characterDataArguments('deleteData', arguments.length, 2);
      replaceData(this[ID], offset >>> 0, count >>> 0, '');
    }
    replaceData(offset, count, data) {
      characterDataArguments('replaceData', arguments.length, 3);
      replaceData(this[ID], offset >>> 0, count >>> 0, String(data));
    }
  }
  // WebIDL: fewer arguments than an operation requires is a TypeError, as Edge words it.
  function characterDataArguments(name, given, required) {
    if (given < required) {
      throw new TypeError(`Failed to execute '${name}' on 'CharacterData': ${required} argument${required > 1 ? 's' : ''} required, but only ${given} present.`);
    }
  }
  const currentDocumentId = () => idOf(G.document) || N.main();
  class Text extends CharacterData {
    constructor(data = '') {
      allowConstruct++;
      try { super(); } finally { allowConstruct--; }
      bind(this, N.createText(currentDocumentId(), 3, String(data)));
    }
    splitText(offset) {
      const id = this[ID];
      const data = N.string(id, 3);
      offset = offset >>> 0;
      if (offset > data.length) throw fail('IndexSizeError', 'The offset is greater than the data length.');
      const newData = data.slice(offset);
      const newNode = N.createText(N.owner(id), N.kind(id), newData);
      const parent = N.parent(id);
      if (parent) {
        insertNode(newNode, parent, N.next(id), false);
        if (rangesLive()) rangesSplit(id, newNode, offset);
      }
      replaceData(id, offset, data.length - offset, '');
      return wrap(newNode);
    }
    get wholeText() {
      let start = this[ID];
      while (N.prev(start) && N.kind(N.prev(start)) === 3) start = N.prev(start);
      let text = '';
      for (let n = start; n && N.kind(n) === 3; n = N.next(n)) text += N.string(n, 3);
      return text;
    }
    get assignedSlot() { return assignedSlotOf(this[ID]); }
  }
  let rangesSplit = () => {};
  let rangesMerging = () => {};
  let assignedSlotOf = () => null;
  class CDATASection extends Text {}
  class Comment extends CharacterData {
    constructor(data = '') {
      allowConstruct++;
      try { super(); } finally { allowConstruct--; }
      bind(this, N.createText(currentDocumentId(), 8, String(data)));
    }
  }
  // A processing instruction's attributes: xml-stylesheet's pseudo-attributes, read from its data (the whole data must
  // match PseudoAtts, names unique, else none) and written back into it (a characterData change).
  const XML_CHAR = /^(?:[\t\n\r\u0020-\uD7FF\uE000-\uFFFD]|[\uD800-\uDBFF][\uDC00-\uDFFF])*$/;
  const PI_ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
  function piAttributes(data) {
    // Data that is not all XML characters (a NUL, a lone surrogate) has no attributes.
    if (!XML_CHAR.test(data)) return [];
    const out = [];
    let i = 0;
    const n = data.length;
    const space = () => { const s = i; while (i < n && ' \t\n\r'.includes(data[i])) i++; return i > s; };
    space();
    while (i < n) {
      if (out.length && !/[ \t\n\r]/.test(data[i - 1])) return [];
      const m = /^[:A-Z_a-z\u00C0-\u00D6\u00D8-\u00F6\u00F8-\u02FF\u0370-\u037D\u037F-\u1FFF\u200C-\u200D\u2070-\u218F\u2C00-\u2FEF\u3001-\uD7FF\uF900-\uFDCF\uFDF0-\uFFFD\uD800-\uDB7F][-.0-9:A-Z_a-z\u00B7\u00C0-\u00D6\u00D8-\u00F6\u00F8-\u037D\u037F-\u1FFF\u200C-\u200D\u203F-\u2040\u2070-\u218F\u2C00-\u2FEF\u3001-\uD7FF\uF900-\uFDCF\uFDF0-\uFFFD\uD800-\uDFFF]*/.exec(data.slice(i));
      if (!m) return [];
      const name = m[0];
      i += name.length;
      space();
      if (data[i] !== '=') return [];
      i++;
      space();
      const quote = data[i];
      if (quote !== '"' && quote !== "'") return [];
      i++;
      let value = '';
      for (;;) {
        if (i >= n) return [];
        const c = data[i];
        if (c === quote) { i++; break; }
        if (c === '<') return [];
        if (c === '&') {
          const r = /^&(#[0-9]+|#x[0-9a-fA-F]+|amp|lt|gt|quot|apos);/.exec(data.slice(i));
          if (!r) return [];
          if (r[1][0] === '#') {
            const code = r[1][1] === 'x' ? parseInt(r[1].slice(2), 16) : parseInt(r[1].slice(1), 10);
            if (!(code === 9 || code === 10 || code === 13 || (code >= 0x20 && code <= 0xd7ff) || (code >= 0xe000 && code <= 0xfffd) || (code >= 0x10000 && code <= 0x10ffff))) return [];
            value += String.fromCodePoint(code);
          } else value += PI_ENTITIES[r[1]];
          i += r[0].length;
          continue;
        }
        value += c;
        i++;
      }
      if (out.some(([k]) => k === name)) return [];
      out.push([name, value]);
      space();
    }
    return out;
  }
  const piEscape = (v) => v.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  function writePiAttributes(id, list) {
    const data = list.map(([k, v]) => `${k}="${piEscape(v)}"`).join(' ');
    replaceData(id, 0, N.string(id, 3).length, data);
  }
  function piName(name) {
    name = String(name);
    // XML's Name: astral code points up to U+EFFFF only.
    if (!NAME.test(name) || loneSurrogate(name) || /[\uDB80-\uDBFF]/.test(name)) throw fail('InvalidCharacterError', `'${name}' is not a valid attribute name.`);
    return name;
  }
  class ProcessingInstruction extends CharacterData {
    get target() { return N.string(this[ID], 0); }
    hasAttributes() { return piAttributes(N.string(this[ID], 3)).length > 0; }
    getAttributeNames() { return piAttributes(N.string(this[ID], 3)).map(([k]) => k); }
    getAttribute(name) { const e = piAttributes(N.string(this[ID], 3)).find(([k]) => k === String(name)); return e ? e[1] : null; }
    hasAttribute(name) { return piAttributes(N.string(this[ID], 3)).some(([k]) => k === String(name)); }
    setAttribute(name, value) {
      name = piName(name);
      value = String(value);
      if (!XML_CHAR.test(value)) throw fail('InvalidCharacterError', 'The value has a character a processing instruction cannot hold.');
      const list = piAttributes(N.string(this[ID], 3));
      const e = list.find(([k]) => k === name);
      if (e) e[1] = value;
      else list.push([name, value]);
      writePiAttributes(this[ID], list);
    }
    removeAttribute(name) {
      const list = piAttributes(N.string(this[ID], 3));
      const k = list.findIndex(([x]) => x === String(name));
      if (k < 0) return;
      list.splice(k, 1);
      writePiAttributes(this[ID], list);
    }
    toggleAttribute(name, force) {
      name = piName(name);
      const has = this.hasAttribute(name);
      if (has && force !== true) { this.removeAttribute(name); return false; }
      if (!has && force !== false) { this.setAttribute(name, ''); return true; }
      return has;
    }
  }
  class DocumentType extends Node {
    get name() { return N.string(this[ID], 0); }
    get publicId() { return N.string(this[ID], 7); }
    get systemId() { return N.string(this[ID], 8); }
  }
  class DocumentFragment extends Node {
    constructor() {
      allowConstruct++;
      try { super(); } finally { allowConstruct--; }
      bind(this, N.createFragment(currentDocumentId()));
    }
    getElementById(id) {
      id = String(id);
      for (const d of descendantIds(this[ID])) if (N.kind(d) === 1 && N.getAttr(d, 'id') === id) return wrap(d);
      return null;
    }
  }

  // ---- Attr and NamedNodeMap (attributes are not nodes of the arena: an Attr is made per attribute and kept). ----

  const attrObjects = new WeakMap(); // element's wrapper -> Map(key -> Attr)
  // (An attribute's `pin` holds its element's wrapper while it is the element's: `pins`.)
  const attrState = new WeakMap(); // Attr -> { element, pin, ns, prefix, local, value, document }
  const attrsOf = (element) => { const w = liveWrapper(element); return w ? attrObjects.get(w) : undefined; };
  let attrsMade = false; // some element has an Attr object
  function attrsFor(element) {
    const w = wrap(element);
    attrsMade = true;
    let map = attrObjects.get(w);
    if (!map) attrObjects.set(w, (map = new Map()));
    return map;
  }
  const attrKey = (ns, local) => (ns || '') + '\u0000' + local;
  class Attr extends Node {
    get namespaceURI() { return attrState.get(this).ns || null; }
    get prefix() { return attrState.get(this).prefix || null; }
    get localName() { return attrState.get(this).local; }
    get name() { const s = attrState.get(this); return s.prefix ? s.prefix + ':' + s.local : s.local; }
    get nodeName() { return this.name; }
    get nodeType() { return 2; }
    get value() {
      const s = attrState.get(this);
      if (s.element) return N.getAttrNS(s.element, s.ns || '', s.local) ?? s.value;
      return s.value;
    }
    set value(v) {
      const s = attrState.get(this);
      v = String(v);
      if (s.element) setAttributeValue(s.element, s.local, v, s.prefix, s.ns);
      else s.value = v;
    }
    get nodeValue() { return this.value; }
    set nodeValue(v) { this.value = v === null ? '' : v; }
    get textContent() { return this.value; }
    set textContent(v) { this.value = v === null ? '' : v; }
    get ownerElement() { return wrap(attrState.get(this).element || 0); }
    get ownerDocument() { return wrap(attrState.get(this).document); }
    get specified() { return true; }
    get parentNode() { return null; }
    get parentElement() { return null; }
    get childNodes() { return staticList([]); }
    get firstChild() { return null; }
    get lastChild() { return null; }
    get previousSibling() { return null; }
    get nextSibling() { return null; }
    get isConnected() { return false; }
    get baseURI() { return documentURL(attrState.get(this).document); }
    hasChildNodes() { return false; }
    getRootNode() { return this; }
    cloneNode() { return makeAttr(0, attrState.get(this).ns, attrState.get(this).prefix, attrState.get(this).local, this.value, attrState.get(this).document); }
    isEqualNode(other) {
      if (!(other instanceof Attr)) return false;
      const a = attrState.get(this), b = attrState.get(other);
      return (a.ns || null) === (b.ns || null) && a.local === b.local && this.value === other.value;
    }
    appendChild() { throw fail('HierarchyRequestError', 'An attribute has no children.'); }
    insertBefore() { throw fail('HierarchyRequestError', 'An attribute has no children.'); }
    replaceChild() { throw fail('HierarchyRequestError', 'An attribute has no children.'); }
    removeChild() { throw fail('NotFoundError', 'An attribute has no children.'); }
    contains(other) { return other === this; }
    normalize() {}
  }
  function makeAttr(element, ns, prefix, local, value, document) {
    const a = Object.create(Attr.prototype);
    attrState.set(a, { element, pin: element ? wrap(element) : null, ns: ns || null, prefix: prefix || null, local, value, document });
    return a;
  }
  function attrFor(element, i) {
    const ns = N.attrAt(element, i, 0) || null;
    const local = N.attrAt(element, i, 2);
    const map = attrsFor(element);
    const key = attrKey(ns, local);
    let a = map.get(key);
    if (!a) {
      a = makeAttr(element, ns, N.attrAt(element, i, 1) || null, local, N.attrAt(element, i, 3), N.owner(element));
      map.set(key, a);
    }
    return a;
  }
  function attrIndex(attr) {
    const s = attrState.get(attr);
    if (!s.element) return -1;
    const count = N.attrCount(s.element);
    for (let i = 0; i < count; i++) if ((N.attrAt(s.element, i, 0) || null) === s.ns && N.attrAt(s.element, i, 2) === s.local) return i;
    return -1;
  }
  function detachAttr(element, ns, local) {
    const map = attrsOf(element);
    const a = map && map.get(attrKey(ns, local));
    if (a) {
      const s = attrState.get(a);
      s.value = N.getAttrNS(element, ns || '', local) ?? s.value;
      s.element = 0;
      s.pin = null;
      map.delete(attrKey(ns, local));
    }
  }
  class NamedNodeMap {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return N.attrCount(namedMapOwner.get(this)); }
    item(index) {
      const e = namedMapOwner.get(this);
      index = index >>> 0;
      return index < N.attrCount(e) ? attrFor(e, index) : null;
    }
    getNamedItem(name) { return wrap(namedMapOwner.get(this)).getAttributeNode(name); }
    getNamedItemNS(ns, local) { return wrap(namedMapOwner.get(this)).getAttributeNodeNS(ns, local); }
    setNamedItem(attr) { return wrap(namedMapOwner.get(this)).setAttributeNode(attr); }
    setNamedItemNS(attr) { return wrap(namedMapOwner.get(this)).setAttributeNodeNS(attr); }
    removeNamedItem(name) {
      const e = wrap(namedMapOwner.get(this));
      const a = e.getAttributeNode(name);
      if (!a) throw fail('NotFoundError', 'No such attribute.');
      e.removeAttributeNode(a);
      return a;
    }
    removeNamedItemNS(ns, local) {
      const e = wrap(namedMapOwner.get(this));
      const a = e.getAttributeNodeNS(ns, local);
      if (!a) throw fail('NotFoundError', 'No such attribute.');
      e.removeAttributeNode(a);
      return a;
    }
    *[Symbol.iterator]() { const e = namedMapOwner.get(this); for (let i = 0; i < N.attrCount(e); i++) yield attrFor(e, i); }
  }
  const namedMapOwner = new WeakMap();
  const namedMaps = new WeakMap(); // element's wrapper -> its attributes
  const namedMapOf = (element) => perNode(namedMaps, element, () => makeNamedMap(element));
  function makeNamedMap(element) {
    let m;
    const target = Object.create(NamedNodeMap.prototype);
    namedMapOwner.set(target, element);
    m = new Proxy(target, {
      get(t, key, receiver) {
        if (typeof key === 'string') {
          if (/^(0|[1-9]\d*)$/.test(key)) return t.item(+key) ?? undefined;
          if (!(key in t)) {
            const e = namedMapOwner.get(t);
            const lower = N.ns(e) === 1 && documents.get(N.owner(e))?.kind !== 'xml' ? key.toLowerCase() : key;
            const count = N.attrCount(e);
            for (let i = 0; i < count; i++) if (N.attrAt(e, i, 4) === lower) return attrFor(e, i);
          }
        }
        return Reflect.get(t, key, receiver === m ? t : receiver);
      },
      has(t, key) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) return +key < t.length;
        return Reflect.has(t, key);
      },
      ownKeys(t) {
        const e = namedMapOwner.get(t);
        const keys = [];
        const count = N.attrCount(e);
        for (let i = 0; i < count; i++) keys.push(String(i));
        const names = new Set();
        for (let i = 0; i < count; i++) {
          const q = N.attrAt(e, i, 4);
          if (N.ns(e) === 1 && q !== q.toLowerCase()) continue;
          names.add(q);
        }
        return keys.concat([...names], Reflect.ownKeys(t));
      },
      getOwnPropertyDescriptor(t, key) {
        if (typeof key === 'string') {
          if (/^(0|[1-9]\d*)$/.test(key)) {
            const a = t.item(+key);
            return a ? { value: a, writable: false, enumerable: true, configurable: true } : undefined;
          }
          const e = namedMapOwner.get(t);
          const count = N.attrCount(e);
          for (let i = 0; i < count; i++) if (N.attrAt(e, i, 4) === key) return { value: attrFor(e, i), writable: false, enumerable: false, configurable: true };
        }
        return Reflect.getOwnPropertyDescriptor(t, key);
      },
    });
    namedMapOwner.set(m, element);
    return m;
  }

  // ---- DOMTokenList (classList, relList...). ----

  class DOMTokenList {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return tokens(this).length; }
    item(index) { const t = tokens(this); index = index >>> 0; return index < t.length ? t[index] : null; }
    contains(token) { return tokens(this).includes(String(token)); }
    add(...values) {
      const list = tokens(this);
      for (let v of values) {
        v = checkToken(v);
        if (!list.includes(v)) list.push(v);
      }
      writeTokens(this, list);
    }
    remove(...values) {
      const removing = values.map(checkToken);
      writeTokens(this, tokens(this).filter((t) => !removing.includes(t)));
    }
    toggle(token, force) {
      token = checkToken(token);
      const list = tokens(this);
      if (list.includes(token)) {
        if (force === true) return true;
        writeTokens(this, list.filter((t) => t !== token));
        return false;
      }
      if (force === false) return false;
      list.push(token);
      writeTokens(this, list);
      return true;
    }
    replace(token, newToken) {
      token = String(token);
      newToken = String(newToken);
      if (token === '' || newToken === '') throw fail('SyntaxError', 'The token must not be empty.');
      token = checkToken(token);
      newToken = checkToken(newToken);
      const list = tokens(this);
      const i = list.indexOf(token);
      if (i < 0) return false;
      const out = [];
      for (const t of list) {
        const v = t === token ? newToken : t;
        if (!out.includes(v)) out.push(v);
      }
      writeTokens(this, out);
      return true;
    }
    supports(token) {
      const s = tokenState.get(this);
      if (!s.supported) throw new TypeError(`'${s.attribute}' has no supported tokens.`);
      return s.supported.includes(String(token).toLowerCase());
    }
    get value() { const s = tokenState.get(this); return N.getAttr(s.element, s.attribute) ?? ''; }
    set value(v) { const s = tokenState.get(this); setAttributeValue(s.element, s.attribute, String(v)); }
    toString() { return this.value; }
    forEach(callback, thisArg) { tokens(this).forEach((t, i) => callback.call(thisArg, t, i, this)); }
    *entries() { yield* tokens(this).entries(); }
    *keys() { yield* tokens(this).keys(); }
    *values() { yield* tokens(this).values(); }
    [Symbol.iterator]() { return this.values(); }
  }
  const tokenState = new WeakMap();
  function checkToken(token) {
    token = String(token);
    if (token === '') throw fail('SyntaxError', 'The token must not be empty.');
    if (/[\t\n\f\r ]/.test(token)) throw fail('InvalidCharacterError', 'The token must not contain whitespace.');
    return token;
  }
  function tokens(list) {
    const s = tokenState.get(list);
    const value = N.getAttr(s.element, s.attribute);
    if (value === null) return [];
    const out = [];
    for (const t of value.split(/[\t\n\f\r ]+/)) if (t && !out.includes(t)) out.push(t);
    return out;
  }
  function writeTokens(list, values) {
    const s = tokenState.get(list);
    if (N.getAttr(s.element, s.attribute) === null && values.length === 0) return;
    setAttributeValue(s.element, s.attribute, values.join(' '));
  }
  const tokenLists = new WeakMap(); // element's wrapper -> Map(attribute -> its DOMTokenList)
  function tokenListOf(element, attribute, supported) {
    const w = wrap(element);
    let lists = tokenLists.get(w);
    if (!lists) tokenLists.set(w, (lists = new Map()));
    let l = lists.get(attribute);
    if (l) return l;
    const target = Object.create(DOMTokenList.prototype);
    tokenState.set(target, { element, attribute, supported });
    l = new Proxy(target, {
      get(t, key, receiver) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) return tokens(t)[+key];
        return Reflect.get(t, key, receiver === l ? t : receiver);
      },
      has(t, key) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) return +key < tokens(t).length;
        return Reflect.has(t, key);
      },
      ownKeys(t) { return tokens(t).map((_, i) => String(i)).concat(Reflect.ownKeys(t)); },
      getOwnPropertyDescriptor(t, key) {
        if (typeof key === 'string' && /^(0|[1-9]\d*)$/.test(key)) {
          const list = tokens(t);
          return +key < list.length ? { value: list[+key], writable: false, enumerable: true, configurable: true } : undefined;
        }
        return Reflect.getOwnPropertyDescriptor(t, key);
      },
    });
    tokenState.set(l, tokenState.get(target));
    lists.set(attribute, l);
    pins.set(l, w);
    return l;
  }
