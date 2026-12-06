
  // ---- util: inspect and format, types, promisify and the rest. ----

  const inspectCustom = Symbol.for('nodejs.util.inspect.custom');
  const promisifyCustom = Symbol.for('nodejs.util.promisify.custom');
  const objectToString = (v) => Object.prototype.toString.call(v);
  const TYPE_BITS = { proxy: 1, asyncFunction: 2, generatorFunction: 4, generatorObject: 8, namespace: 16, external: 32, mapIterator: 64, setIterator: 128, nativeError: 256, boxed: 512, promise: 1024, arguments: 2048 };
  const hasType = (v, bit) => (typeof v === 'object' || typeof v === 'function') && v !== null && (lf.types(v) & bit) !== 0;
  const TypedArray = Object.getPrototypeOf(Uint8Array);
  const typedArrayTag = (v) => (ArrayBuffer.isView(v) && !(v instanceof DataView) ? Object.getOwnPropertyDescriptor(TypedArray.prototype, Symbol.toStringTag).get.call(v) : undefined);

  const types = {
    isPromise: (v) => hasType(v, TYPE_BITS.promise),
    isProxy: (v) => hasType(v, TYPE_BITS.proxy),
    isAsyncFunction: (v) => hasType(v, TYPE_BITS.asyncFunction),
    isGeneratorFunction: (v) => hasType(v, TYPE_BITS.generatorFunction),
    isGeneratorObject: (v) => hasType(v, TYPE_BITS.generatorObject),
    isModuleNamespaceObject: (v) => hasType(v, TYPE_BITS.namespace),
    isExternal: (v) => hasType(v, TYPE_BITS.external),
    isMapIterator: (v) => hasType(v, TYPE_BITS.mapIterator),
    isSetIterator: (v) => hasType(v, TYPE_BITS.setIterator),
    isNativeError: (v) => hasType(v, TYPE_BITS.nativeError),
    isBoxedPrimitive: (v) => hasType(v, TYPE_BITS.boxed),
    isArgumentsObject: (v) => hasType(v, TYPE_BITS.arguments),
    isDate: (v) => v instanceof Date || objectToString(v) === '[object Date]',
    isRegExp: (v) => v instanceof RegExp || objectToString(v) === '[object RegExp]',
    isMap: (v) => v instanceof Map,
    isSet: (v) => v instanceof Set,
    isWeakMap: (v) => v instanceof WeakMap,
    isWeakSet: (v) => v instanceof WeakSet,
    isArrayBuffer: (v) => v instanceof ArrayBuffer,
    isSharedArrayBuffer: (v) => typeof SharedArrayBuffer === 'function' && v instanceof SharedArrayBuffer,
    isAnyArrayBuffer: (v) => v instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && v instanceof SharedArrayBuffer),
    isArrayBufferView: (v) => ArrayBuffer.isView(v),
    isTypedArray: (v) => typedArrayTag(v) !== undefined,
    isDataView: (v) => v instanceof DataView,
    isNumberObject: (v) => v instanceof Number,
    isStringObject: (v) => v instanceof String,
    isBooleanObject: (v) => v instanceof Boolean,
    isBigIntObject: (v) => typeof v === 'object' && v !== null && objectToString(v) === '[object BigInt]',
    isSymbolObject: (v) => typeof v === 'object' && v !== null && objectToString(v) === '[object Symbol]',
    isKeyObject: () => false,
    isCryptoKey: () => false,
    isWeakRef: (v) => typeof WeakRef === 'function' && v instanceof WeakRef,
  };
  for (const t of ['Uint8Array', 'Uint8ClampedArray', 'Uint16Array', 'Uint32Array', 'Int8Array', 'Int16Array', 'Int32Array', 'Float32Array', 'Float64Array', 'BigInt64Array', 'BigUint64Array']) {
    types['is' + t] = (v) => typedArrayTag(v) === t;
  }

  const inspectDefaults = { showHidden: false, depth: 2, colors: false, customInspect: true, showProxy: false, maxArrayLength: 100, maxStringLength: 10000, breakLength: 128, compact: 3, sorted: false, getters: false, numericSeparator: false };
  const IDENTIFIER = /^[A-Za-z_$][A-Za-z0-9_$]*$/;
  function quoteString(s) {
    const q = !s.includes("'") ? "'" : !s.includes('"') ? '"' : !s.includes('`') && !s.includes('${') ? '`' : "'";
    let out = '';
    for (let i = 0; i < s.length; i++) {
      const c = s[i], n = s.charCodeAt(i);
      if (c === q || c === '\\') out += '\\' + c;
      else if (c === '\n') out += '\\n';
      else if (c === '\t') out += '\\t';
      else if (c === '\r') out += '\\r';
      else if (c === '\b') out += '\\b';
      else if (c === '\f') out += '\\f';
      else if (c === '\v') out += '\\v';
      else if (n < 0x20 || n === 0x7f) out += '\\x' + n.toString(16).padStart(2, '0').toUpperCase();
      else out += c;
    }
    return q + out + q;
  }
  const formatKey = (k) => (typeof k === 'symbol' ? `[${k.toString()}]` : IDENTIFIER.test(k) ? k : quoteString(k));
  function formatPrimitive(v, o) {
    switch (typeof v) {
      case 'string': {
        let s = v;
        let more = '';
        if (s.length > o.maxStringLength) { more = `... ${s.length - o.maxStringLength} more character${s.length - o.maxStringLength > 1 ? 's' : ''}`; s = s.slice(0, o.maxStringLength); }
        return quoteString(s) + more;
      }
      case 'number': return Object.is(v, -0) ? '-0' : String(v);
      case 'bigint': return `${v}n`;
      case 'symbol': return v.toString();
      default: return String(v);
    }
  }
  function constructorName(v) {
    let p = v;
    while (p !== null) {
      const d = Object.getOwnPropertyDescriptor(p, 'constructor');
      if (d !== undefined && typeof d.value === 'function' && d.value.name !== '') return d.value.name;
      p = Object.getPrototypeOf(p);
    }
    return null;
  }
  function functionBase(f) {
    let src = '';
    try { src = Function.prototype.toString.call(f); } catch {}
    if (src.startsWith('class') && /^class\s*[{\s]/.test(src.slice(0, 7) + ' ')) {
      const ext = Object.getPrototypeOf(f);
      return `[class ${f.name || '(anonymous)'}${ext && ext.name ? ` extends ${ext.name}` : ''}]`;
    }
    const kind = types.isAsyncFunction(f) ? (types.isGeneratorFunction(f) ? 'AsyncGeneratorFunction' : 'AsyncFunction') : types.isGeneratorFunction(f) ? 'GeneratorFunction' : 'Function';
    return `[${kind}${f.name ? `: ${f.name}` : ' (anonymous)'}]`;
  }
  function formatValue(v, depth, o, seen) {
    if ((typeof v !== 'object' && typeof v !== 'function') || v === null) return formatPrimitive(v, o);
    if (o.customInspect) {
      let custom;
      try { custom = v[inspectCustom]; } catch {}
      if (typeof custom === 'function' && custom !== inspect) {
        const r = custom.call(v, o.depth - depth, { ...o, stylize: (s) => s }, inspect);
        if (r !== v) return typeof r === 'string' ? r : formatValue(r, depth, o, seen);
      }
    }
    if (seen.has(v)) return '[Circular *1]';
    const name = constructorName(v);
    const prefix = (fallback, size) => {
      const n = name === null ? `[${fallback}: null prototype]` : name;
      return (size !== undefined ? `${n}(${size}) ` : n === 'Object' ? '' : `${n} `);
    };
    let base = '', braces = ['{', '}'], entries = [], keys;
    try {
      keys = Object.keys(v);
      if (o.showHidden) keys = Object.getOwnPropertyNames(v);
      for (const s of Object.getOwnPropertySymbols(v)) if (o.showHidden || Object.prototype.propertyIsEnumerable.call(v, s)) keys.push(s);
    } catch {
      keys = [];
    }
    if (o.sorted) keys.sort((a, b) => {
      // (Each key as a string, as the default order takes it: a symbol throws the same TypeError.)
      const x = `${a}`, y = `${b}`;
      return x < y ? -1 : x > y ? 1 : 0;
    });
    const isArrayLike = Array.isArray(v) || types.isTypedArray(v);
    if (typeof v === 'function') {
      base = functionBase(v);
      keys = keys.filter((k) => k !== 'prototype');
      if (keys.length === 0) return base;
    } else if (v instanceof Error || types.isNativeError(v)) {
      base = v.stack ? String(v.stack) : `[${Error.prototype.toString.call(v)}]`;
      keys = keys.filter((k) => k !== 'stack' && k !== 'message');
      if ('cause' in v && !keys.includes('cause')) keys.push('cause');
      if (keys.length === 0) return base;
      if (depth > o.depth) return base;
    } else if (types.isDate(v)) {
      base = Number.isNaN(v.getTime()) ? 'Invalid Date' : v.toISOString();
      if (keys.length === 0) return base;
    } else if (types.isRegExp(v)) {
      base = RegExp.prototype.toString.call(v);
      if (keys.length === 0) return base;
    } else if (types.isPromise(v)) {
      return `${prefix('Promise')}{ <unknown> }`.replace(/^ /, 'Promise ');
    } else if (v instanceof WeakMap || v instanceof WeakSet) {
      return `${name || 'Weak'} { <items unknown> }`;
    } else if (types.isBoxedPrimitive(v)) {
      base = `[${name || 'Object'}: ${formatPrimitive(v.valueOf(), o)}]`;
      if (keys.length === 0) return base;
    } else if (v instanceof ArrayBuffer) {
      const bytes = new Uint8Array(v, 0, Math.min(v.byteLength, 50));
      entries.push(`[Uint8Contents]: <${Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join(' ')}${v.byteLength > 50 ? ' ...' : ''}>`, `byteLength: ${v.byteLength}`);
      base = 'ArrayBuffer';
    } else if (v instanceof Buffer && Buffer.isBuffer(v)) {
      const max = 50;
      let s = '';
      for (let i = 0; i < Math.min(max, v.length); i++) s += (i ? ' ' : '') + v[i].toString(16).padStart(2, '0');
      return `<${name || 'Buffer'} ${s}${v.length > max ? ` ... ${v.length - max} more bytes` : ''}>`.replace(/ >$/, '>');
    }
    if (depth > o.depth) {
      if (Array.isArray(v)) return '[Array]';
      return `[${name || 'Object'}]`;
    }
    seen.add(v);
    try {
      if (isArrayLike) {
        braces = ['[', ']'];
        const n = Math.min(v.length, o.maxArrayLength);
        let holes = 0;
        for (let i = 0; i < n; i++) {
          if (!Array.isArray(v) || hasOwn(v, i)) {
            if (holes) { entries.push(`<${holes} empty item${holes > 1 ? 's' : ''}>`); holes = 0; }
            entries.push(formatValue(v[i], depth + 1, o, seen));
          } else holes++;
        }
        if (holes) entries.push(`<${holes} empty item${holes > 1 ? 's' : ''}>`);
        if (v.length > n) entries.push(`... ${v.length - n} more item${v.length - n > 1 ? 's' : ''}`);
        keys = keys.filter((k) => typeof k === 'symbol' || !/^\d+$/.test(k));
        if (Array.isArray(v)) {
          base = name === 'Array' ? '' : name === null ? '[Array(' + v.length + '): null prototype]' : `${name}(${v.length})`;
        } else base = `${name || typedArrayTag(v)}(${v.length})`;
      } else if (v instanceof Map) {
        let i = 0;
        for (const [k, x] of v) {
          if (i++ >= o.maxArrayLength) { entries.push(`... ${v.size - o.maxArrayLength} more items`); break; }
          entries.push(`${formatValue(k, depth + 1, o, seen)} => ${formatValue(x, depth + 1, o, seen)}`);
        }
        base = `${name || 'Map'}(${v.size})`;
      } else if (v instanceof Set) {
        braces = ['{', '}'];
        let i = 0;
        for (const x of v) {
          if (i++ >= o.maxArrayLength) { entries.push(`... ${v.size - o.maxArrayLength} more items`); break; }
          entries.push(formatValue(x, depth + 1, o, seen));
        }
        base = `${name || 'Set'}(${v.size})`;
      } else if (!base) {
        base = prefix('Object').trim();
        if (name !== null && name !== 'Object' && typeof v[Symbol.toStringTag] === 'string' && v[Symbol.toStringTag] !== name) base += ` [${v[Symbol.toStringTag]}]`;
      }
      for (const k of keys) {
        let d;
        try { d = Object.getOwnPropertyDescriptor(v, k); } catch {}
        if (d === undefined) continue;
        let value;
        if (d.get !== undefined || d.set !== undefined) value = d.get && d.set ? '[Getter/Setter]' : d.get ? '[Getter]' : '[Setter]';
        else value = formatValue(d.value, depth + 1, o, seen);
        entries.push(`${formatKey(k)}: ${value}`);
      }
    } finally {
      seen.delete(v);
    }
    if (entries.length === 0) {
      if (base && (typeof v === 'function' || v instanceof Error || types.isDate(v) || types.isRegExp(v))) return base;
      return `${base ? base + ' ' : ''}${braces[0]}${braces[1]}`;
    }
    const start = base ? `${base} ${braces[0]}` : braces[0];
    const oneLine = `${start} ${entries.join(', ')} ${braces[1]}`;
    if (oneLine.length + depth * 2 <= (o.breakLength || 80) && !oneLine.includes('\n')) return oneLine;
    const indent = '  ';
    return `${start}\n${entries.map((e) => indent + e.split('\n').join('\n' + indent)).join(',\n')}\n${braces[1]}`;
  }
  function inspect(value, opts, depthArg, colors) {
    const o = { ...inspectDefaults, ...inspect.defaultOptions };
    if (typeof opts === 'boolean') {
      o.showHidden = opts;
      if (depthArg !== undefined) o.depth = depthArg;
      if (colors !== undefined) o.colors = colors;
    } else if (typeof opts === 'object' && opts !== null) Object.assign(o, opts);
    if (o.depth === null) o.depth = Infinity;
    return formatValue(value, 0, o, new Set());
  }
  inspect.custom = inspectCustom;
  inspect.defaultOptions = { ...inspectDefaults };
  inspect.colors = Object.assign(Object.create(null), { bold: [1, 22], italic: [3, 23], underline: [4, 24], inverse: [7, 27], white: [37, 39], grey: [90, 39], black: [30, 39], blue: [34, 39], cyan: [36, 39], green: [32, 39], magenta: [35, 39], red: [31, 39], yellow: [33, 39] });
  inspect.styles = Object.assign(Object.create(null), { special: 'cyan', number: 'yellow', bigint: 'yellow', boolean: 'yellow', undefined: 'grey', null: 'bold', string: 'green', symbol: 'green', date: 'magenta', regexp: 'red', module: 'underline' });
  const inspectValue = (v) => inspect(v);

  function formatWithOptions(o, ...args) {
    const first = args[0];
    let out = '';
    let a = 0;
    if (typeof first === 'string') {
      a = 1;
      let last = 0;
      for (let i = 0; i < first.length - 1; i++) {
        if (first.charCodeAt(i) !== 37) continue;
        const c = first[i + 1];
        let r;
        if (c === '%') { out += first.slice(last, i) + '%'; last = i + 2; i++; continue; }
        if (a >= args.length) continue;
        const v = args[a];
        switch (c) {
          case 's':
            r = typeof v === 'string' ? v : typeof v === 'bigint' ? `${v}n` : typeof v === 'symbol' ? v.toString()
              : typeof v === 'object' && v !== null && !(v instanceof Error) && !hasOwn(v, 'toString') && Object.getPrototypeOf(v) !== null && v.toString === Object.prototype.toString ? inspect(v, { ...o, depth: 0 })
              : v instanceof Error ? v.stack || String(v) : String(v);
            break;
          case 'd': r = typeof v === 'bigint' ? `${v}n` : typeof v === 'symbol' ? 'NaN' : formatPrimitive(Number(v), inspectDefaults); break;
          case 'i': r = typeof v === 'bigint' ? `${v}n` : typeof v === 'symbol' ? 'NaN' : String(Number.parseInt(v)); break;
          case 'f': r = typeof v === 'symbol' ? 'NaN' : String(Number.parseFloat(v)); break;
          case 'j': try { r = JSON.stringify(v); } catch { r = '[Circular]'; } break;
          case 'o': r = inspect(v, { ...o, showHidden: true, depth: 4 }); break;
          case 'O': r = inspect(v, o); break;
          case 'c': r = ''; break;
          default: continue;
        }
        out += first.slice(last, i) + r;
        last = i + 2;
        i++;
        a++;
      }
      out += first.slice(last);
    }
    for (; a < args.length; a++) {
      const v = args[a];
      out += (out.length || a > 0 ? ' ' : '') + (typeof v === 'string' ? v : inspect(v, o));
    }
    return out;
  }
  const format = (...args) => formatWithOptions({}, ...args);

  function promisify(original) {
    if (typeof original !== 'function') throw invalidArgType('original', 'of type function', original);
    if (original[promisifyCustom]) {
      const f = original[promisifyCustom];
      return Object.defineProperty(f, promisifyCustom, { value: f, enumerable: false, writable: false, configurable: true });
    }
    function fn(...args) {
      return new Promise((resolve, reject) => {
        Reflect.apply(original, this, [...args, (err, ...values) => (err ? reject(err) : resolve(values[0]))]);
      });
    }
    Object.setPrototypeOf(fn, Object.getPrototypeOf(original));
    Object.defineProperty(fn, promisifyCustom, { value: fn, enumerable: false, writable: false, configurable: true });
    return Object.defineProperties(fn, Object.getOwnPropertyDescriptors(original));
  }
  promisify.custom = promisifyCustom;
  function callbackify(original) {
    return function (...args) {
      const cb = args.pop();
      Reflect.apply(original, this, args).then(
        (v) => process.nextTick(cb, null, v),
        (e) => {
          if (!e) e = Object.assign(new Error('Promise was rejected with a falsy value'), { code: 'ERR_FALSY_VALUE_REJECTION', reason: e });
          process.nextTick(cb, e);
        });
    };
  }
  const deprecations = new Set();
  function deprecate(fn, msg, code) {
    let warned = false;
    return function (...args) {
      if (!warned && !process.noDeprecation) {
        warned = true;
        if (code === undefined || !deprecations.has(code)) {
          if (code !== undefined) deprecations.add(code);
          process.emitWarning(msg, 'DeprecationWarning', code);
        }
      }
      return new.target ? Reflect.construct(fn, args, new.target) : Reflect.apply(fn, this, args);
    };
  }
  function inherits(ctor, superCtor) {
    Object.defineProperty(ctor, 'super_', { value: superCtor, writable: true, configurable: true });
    Object.setPrototypeOf(ctor.prototype, superCtor.prototype);
  }

  function isDeepEqual(a, b, strict, memo) {
    if (strict ? Object.is(a, b) : a == b || (Number.isNaN(a) && Number.isNaN(b))) return true;
    if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
    if (strict && Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
    const ta = objectToString(a);
    if (ta !== objectToString(b)) return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    if (a instanceof Date) return a.getTime() === b.getTime();
    if (a instanceof RegExp) return String(a) === String(b) && a.lastIndex === b.lastIndex;
    if (a instanceof Error && (a.message !== b.message || a.name !== b.name)) return false;
    if (types.isBoxedPrimitive(a) && !Object.is(a.valueOf(), b.valueOf())) return false;
    if (ArrayBuffer.isView(a)) {
      if (a.byteLength !== b.byteLength) return false;
      const x = new Uint8Array(a.buffer, a.byteOffset, a.byteLength), y = new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
      for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return false;
    }
    memo = memo || new Map();
    if (memo.get(a) === b) return true;
    memo.set(a, b);
    if (a instanceof Map) {
      if (a.size !== b.size) return false;
      for (const [k, v] of a) if (!b.has(k) || !isDeepEqual(v, b.get(k), strict, memo)) return false;
    } else if (a instanceof Set) {
      if (a.size !== b.size) return false;
      outer: for (const v of a) {
        if (b.has(v)) continue;
        if (typeof v === 'object' && v !== null) { for (const w of b) if (isDeepEqual(v, w, strict, memo)) continue outer; }
        return false;
      }
    }
    const ka = Object.keys(a), kb = Object.keys(b);
    if (ka.length !== kb.length) return false;
    for (const k of ka) if (!hasOwn(b, k) || !isDeepEqual(a[k], b[k], strict, memo)) return false;
    if (strict) {
      const sa = Object.getOwnPropertySymbols(a).filter((s) => Object.prototype.propertyIsEnumerable.call(a, s));
      const sb = Object.getOwnPropertySymbols(b).filter((s) => Object.prototype.propertyIsEnumerable.call(b, s));
      if (sa.length !== sb.length) return false;
      for (const s of sa) if (!isDeepEqual(a[s], b[s], strict, memo)) return false;
    }
    return true;
  }

  const debugSections = new Set(String(envTarget.NODE_DEBUG || '').split(/[\s,]+/).filter(Boolean).map((s) => s.toUpperCase()));
  function debuglog(section, callback) {
    const on = debugSections.has(String(section).toUpperCase()) || [...debugSections].some((s) => s.endsWith('*') && String(section).toUpperCase().startsWith(s.slice(0, -1)));
    const log = on ? (...args) => lf.print(2, `${String(section).toUpperCase()} ${info.pid}: ${format(...args)}\n`) : () => {};
    Object.defineProperty(log, 'enabled', { get: () => on });
    if (callback) callback(log);
    return log;
  }

  defineBuiltin('util', () => {
    const util = {
      format, formatWithOptions, inspect, inspectValue: undefined, types, promisify, callbackify, deprecate, inherits, debuglog, debug: debuglog,
      isDeepStrictEqual: (a, b) => isDeepEqual(a, b, true),
      TextEncoder, TextDecoder,
      toUSVString: (s) => String(s).toWellFormed ? String(s).toWellFormed() : String(s),
      stripVTControlCharacters: (s) => String(s).replace(/[\u001B\u009B][[\]()#;?]*(?:(?:(?:(?:;[-a-zA-Z\d\/#&.:=?%@~_]+)*|[a-zA-Z\d]+(?:;[-a-zA-Z\d\/#&.:=?%@~_]*)*)?\u0007)|(?:(?:\d{1,4}(?:;\d{0,4})*)?[\dA-PR-TZcf-ntqry=><~]))/g, ''), // NOSONAR: ESC, CSI and BEL are what the pattern (Node's) matches
      styleText: (fmt, text) => String(text),
      getSystemErrorName: (errno) => errnoNames[-errno] || `Unknown system error ${errno}`,
      getSystemErrorMap: () => new Map(Object.entries(info.errno).map(([k, v]) => [-v, [k, k]])),
      getSystemErrorMessage: (errno) => errnoNames[-errno] || `Unknown system error ${errno}`,
      aborted: (signal) => new Promise((resolve) => (signal.aborted ? resolve() : signal.addEventListener('abort', () => resolve(), { once: true }))),
      log: (...args) => lf.print(1, `${new Date().toTimeString().slice(0, 8)} - ${format(...args)}\n`),
      _extend: (target, source) => Object.assign(target, source),
      isArray: Array.isArray,
      isBoolean: (v) => typeof v === 'boolean',
      isNull: (v) => v === null,
      isNullOrUndefined: (v) => v == null,
      isNumber: (v) => typeof v === 'number',
      isString: (v) => typeof v === 'string',
      isSymbol: (v) => typeof v === 'symbol',
      isUndefined: (v) => v === undefined,
      isRegExp: types.isRegExp,
      isObject: (v) => v !== null && typeof v === 'object',
      isDate: types.isDate,
      isError: (v) => v instanceof Error || types.isNativeError(v),
      isFunction: (v) => typeof v === 'function',
      isPrimitive: (v) => v === null || (typeof v !== 'object' && typeof v !== 'function'),
      isBuffer: (v) => Buffer.isBuffer(v),
      parseEnv: (text) => {
        const out = {};
        for (const line of String(text).split('\n')) {
          const m = /^\s*(?:export\s+)?([\w.-]+)\s*=\s*(.*)?\s*$/.exec(line);
          if (m) out[m[1]] = (m[2] || '').replace(/^(['"])(.*)\1$/, '$2');
        }
        return out;
      },
    };
    delete util.inspectValue;
    return util;
  });
  defineBuiltin('util/types', () => types);

  // ---- console ----

  class Console {
    constructor(stdout, stderr, ignoreErrors) {
      if (stdout && typeof stdout.write !== 'function' && typeof stdout === 'object') ({ stdout, stderr } = stdout);
      const out = stdout, err = stderr || stdout;
      const counts = new Map(), timers = new Map();
      let indent = '';
      const write = (stream, text) => {
        if (indent) text = indent + text.split('\n').join('\n' + indent);
        stream.write(text + '\n');
      };
      const self = this;
      const methods = {
        log: (...a) => write(out, format(...a)),
        warn: (...a) => write(err, format(...a)),
        dir: (v, o) => write(out, inspect(v, { customInspect: false, ...o })),
        time: (label = 'default') => timers.set(String(label), lf.now()),
        timeEnd: (label = 'default') => {
          const t = timers.get(String(label));
          if (t === undefined) return;
          timers.delete(String(label));
          write(out, `${label}: ${(lf.now() - t).toFixed(3)}ms`);
        },
        timeLog: (label = 'default', ...a) => {
          const t = timers.get(String(label));
          if (t !== undefined) write(out, `${label}: ${(lf.now() - t).toFixed(3)}ms${a.length ? ' ' + format(...a) : ''}`);
        },
        trace: (...a) => {
          const e = new Error(format(...a));
          e.name = 'Trace';
          write(err, String(e.stack));
        },
        assert: (ok, ...a) => { if (!ok) write(err, 'Assertion failed' + (a.length ? ': ' + format(...a) : '')); },
        count: (label = 'default') => { const n = (counts.get(String(label)) || 0) + 1; counts.set(String(label), n); write(out, `${label}: ${n}`); },
        countReset: (label = 'default') => counts.delete(String(label)),
        group: (...a) => { if (a.length) write(out, format(...a)); indent += '  '; },
        groupEnd: () => { indent = indent.slice(2); },
        table: (data) => write(out, inspect(data)),
        clear: () => {},
        profile: () => {}, profileEnd: () => {}, timeStamp: () => {},
      };
      methods.info = methods.log;
      methods.debug = methods.log;
      methods.error = methods.warn;
      methods.dirxml = methods.log;
      methods.groupCollapsed = methods.group;
      for (const [k, f] of Object.entries(methods)) Object.defineProperty(self, k, { value: f, writable: true, enumerable: true, configurable: true });
    }
  }
  const console = new Console(process.stdout, process.stderr);
  Object.defineProperty(console, 'Console', { value: Console, writable: true, configurable: true });
  Object.defineProperty(G, 'console', { value: console, writable: true, configurable: true, enumerable: false });
  defineBuiltin('console', () => console);

  // ---- assert ----

  defineBuiltin('assert', () => {
    class AssertionError extends Error {
      constructor(o = {}) {
        super(o.message !== undefined ? String(o.message) : `${inspect(o.actual)} ${o.operator} ${inspect(o.expected)}`);
        this.name = 'AssertionError';
        this.code = 'ERR_ASSERTION';
        this.actual = o.actual;
        this.expected = o.expected;
        this.operator = o.operator;
        this.generatedMessage = o.message === undefined;
      }
    }
    const raise = (message, actual, expected, operator, generated) => {
      if (message instanceof Error) throw message;
      throw new AssertionError({ message: message === undefined ? generated : message, actual, expected, operator });
    };
    const matches = (e, expected) => {
      if (expected === undefined) return true;
      if (typeof expected === 'function') {
        if (expected.prototype !== undefined && e instanceof expected) return true;
        if (Error.isPrototypeOf(expected) || expected === Error) return false;
        return expected.call({}, e) === true;
      }
      if (expected instanceof RegExp) return expected.test(String(e));
      if (typeof expected === 'object') return Object.keys(expected).every((k) => (expected[k] instanceof RegExp && typeof e[k] === 'string' ? expected[k].test(e[k]) : isDeepEqual(e[k], expected[k], true)));
      return false;
    };
    const make = (strict) => {
      const assert = (value, message) => { if (!value) raise(message, value, true, '==', 'The expression evaluated to a falsy value'); };
      Object.assign(assert, {
        AssertionError,
        ok: assert,
        fail: (message = 'Failed') => raise(message, undefined, undefined, 'fail', message),
        equal: strict ? (a, b, m) => { if (!Object.is(a, b)) raise(m, a, b, 'strictEqual', `Expected values to be strictly equal:\n\n${inspect(a)} !== ${inspect(b)}\n`); }
          : (a, b, m) => { if (!(a == b || (Number.isNaN(a) && Number.isNaN(b)))) raise(m, a, b, '==', `${inspect(a)} == ${inspect(b)}`); },
        notEqual: strict ? (a, b, m) => { if (Object.is(a, b)) raise(m, a, b, 'notStrictEqual', `Expected "actual" to be strictly unequal to: ${inspect(b)}`); }
          : (a, b, m) => { if (a == b || (Number.isNaN(a) && Number.isNaN(b))) raise(m, a, b, '!=', `${inspect(a)} != ${inspect(b)}`); },
        strictEqual: (a, b, m) => { if (!Object.is(a, b)) raise(m, a, b, 'strictEqual', `Expected values to be strictly equal:\n\n${inspect(a)} !== ${inspect(b)}\n`); },
        notStrictEqual: (a, b, m) => { if (Object.is(a, b)) raise(m, a, b, 'notStrictEqual', `Expected "actual" to be strictly unequal to: ${inspect(b)}`); },
        deepEqual: (a, b, m) => { if (!isDeepEqual(a, b, strict)) raise(m, a, b, strict ? 'deepStrictEqual' : 'deepEqual', `Expected values to be ${strict ? 'strictly ' : 'loosely '}deep-equal:\n\n${inspect(a)}\n\nshould equal\n\n${inspect(b)}`); },
        notDeepEqual: (a, b, m) => { if (isDeepEqual(a, b, strict)) raise(m, a, b, 'notDeepEqual', `Expected "actual" not to be deep-equal to: ${inspect(b)}`); },
        deepStrictEqual: (a, b, m) => { if (!isDeepEqual(a, b, true)) raise(m, a, b, 'deepStrictEqual', `Expected values to be strictly deep-equal:\n\n${inspect(a)}\n\nshould equal\n\n${inspect(b)}`); },
        notDeepStrictEqual: (a, b, m) => { if (isDeepEqual(a, b, true)) raise(m, a, b, 'notDeepStrictEqual', `Expected "actual" not to be strictly deep-equal to: ${inspect(b)}`); },
        throws(fn, expected, message) {
          if (typeof expected === 'string') { message = expected; expected = undefined; }
          try { fn(); } catch (e) {
            if (!matches(e, expected)) throw e;
            return;
          }
          raise(message, undefined, expected, 'throws', 'Missing expected exception.');
        },
        doesNotThrow(fn, expected, message) {
          try { fn(); } catch (e) { raise(typeof expected === 'string' ? expected : message, e, expected, 'doesNotThrow', `Got unwanted exception.\nActual message: "${e && e.message}"`); }
        },
        async rejects(p, expected, message) {
          if (typeof expected === 'string') { message = expected; expected = undefined; }
          try { await (typeof p === 'function' ? p() : p); } catch (e) {
            if (!matches(e, expected)) throw e;
            return;
          }
          raise(message, undefined, expected, 'rejects', 'Missing expected rejection.');
        },
        async doesNotReject(p, expected, message) {
          try { await (typeof p === 'function' ? p() : p); } catch (e) { raise(message, e, expected, 'doesNotReject', `Got unwanted rejection.\nActual message: "${e && e.message}"`); }
        },
        ifError: (v) => { if (v !== null && v !== undefined) throw v instanceof Error ? v : new AssertionError({ message: `ifError got unwanted exception: ${inspect(v)}`, actual: v, operator: 'ifError' }); },
        match: (s, re, m) => { if (!re.test(s)) raise(m, s, re, 'match', `The input did not match the regular expression ${inspect(re)}. Input:\n\n${inspect(s)}\n`); },
        doesNotMatch: (s, re, m) => { if (re.test(s)) raise(m, s, re, 'doesNotMatch', `The input was expected to not match the regular expression ${inspect(re)}. Input:\n\n${inspect(s)}\n`); },
      });
      return assert;
    };
    const assert = make(false);
    assert.strict = make(true);
    assert.strict.strict = assert.strict;
    return assert;
  });
  defineBuiltin('assert/strict', () => builtin('assert').strict);

  // ---- os ----

  defineBuiltin('os', () => {
    const constants = {
      signals: Object.freeze({ ...info.signals }),
      errno: Object.freeze({ ...info.errno }),
      priority: Object.freeze({ PRIORITY_LOW: 19, PRIORITY_BELOW_NORMAL: 10, PRIORITY_NORMAL: 0, PRIORITY_ABOVE_NORMAL: -7, PRIORITY_HIGH: -14, PRIORITY_HIGHEST: -20 }),
      dlopen: Object.freeze({ RTLD_LAZY: 1, RTLD_NOW: 2, RTLD_GLOBAL: 8, RTLD_LOCAL: 4 }),
      UV_UDP_REUSEADDR: 4,
    };
    const os = {
      EOL: '\n',
      devNull: '/dev/null',
      constants,
      arch: () => arch,
      platform: () => platform,
      type: () => info.sysname,
      release: () => info.release,
      version: () => info.version,
      machine: () => info.machine,
      hostname: () => info.hostname,
      homedir: () => envTarget.HOME || info.home,
      tmpdir: () => {
        let t = envTarget.TMPDIR || envTarget.TMP || envTarget.TEMP || '/tmp';
        if (t.length > 1 && t.endsWith('/')) t = t.slice(0, -1);
        return t;
      },
      userInfo: (o) => {
        const u = { uid: info.uid, gid: info.gid, username: info.user, homedir: info.home, shell: info.shell || null };
        if (o && o.encoding === 'buffer') for (const k of ['username', 'homedir', 'shell']) if (u[k] !== null) u[k] = Buffer.from(u[k]);
        return u;
      },
      cpus: () => Array.from({ length: info.cpus }, () => ({ model: info.cpuModel, speed: info.cpuSpeed, times: { user: 0, nice: 0, sys: 0, idle: 0, irq: 0 } })),
      availableParallelism: () => info.cpus,
      totalmem: () => info.totalmem,
      freemem: () => lf.freemem(),
      loadavg: () => lf.loadavg(),
      uptime: () => lf.uptime(),
      networkInterfaces: () => ({ lo0: [{ address: '127.0.0.1', netmask: '255.0.0.0', family: 'IPv4', mac: '00:00:00:00:00:00', internal: true, cidr: '127.0.0.1/8' }] }), // NOSONAR: the loopback interface's netmask (127/8), reported, not connected to
      endianness: () => 'LE',
      getPriority: () => 0,
      setPriority: () => {},
    };
    return os;
  });

  // ---- path (path-browserify: Node's POSIX path) ----

  let pathCache = null;
  function pathModule() {
    if (pathCache !== null) return pathCache;
    const posix = vendorModule('path-browserify');
    posix.toNamespacedPath = (p) => p;
    posix.matchesGlob = () => { throw notSupported('path.matchesGlob'); };
    // Windows' paths are not this host's: win32 is POSIX's here, as a script that only names it expects to find it.
    if (!posix.win32) posix.win32 = { ...posix, sep: '\\', delimiter: ';' };
    posix.posix = posix;
    pathCache = posix;
    return posix;
  }
  defineBuiltin('path', pathModule);
  defineBuiltin('path/posix', pathModule);
  defineBuiltin('path/win32', () => pathModule().win32);

  // ---- url ----

  function fileURLToPath(url) {
    if (typeof url === 'string') url = new URL(url);
    else if (!(url instanceof URL) && !(url && typeof url.href === 'string')) throw invalidArgType('path', 'of type string or an instance of URL', url);
    if (url.protocol !== 'file:') throw nodeError(TypeError, 'ERR_INVALID_URL_SCHEME', 'The URL must be of scheme file');
    if (url.hostname !== '' && url.hostname !== 'localhost') throw nodeError(TypeError, 'ERR_INVALID_FILE_URL_HOST', `File URL host must be "localhost" or empty on ${platform}`);
    const p = url.pathname;
    if (/%2f/i.test(p)) throw nodeError(TypeError, 'ERR_INVALID_FILE_URL_PATH', 'File URL path must not include encoded / characters');
    return decodeURIComponent(p);
  }
  function pathToFileURL(p) {
    let resolved = pathModule().resolve(String(p));
    if (String(p).endsWith('/') && !resolved.endsWith('/')) resolved += '/';
    const u = new URL('file://');
    u.pathname = resolved.replace(/%/g, '%25').replace(/\\/g, '%5C').replace(/\n/g, '%0A').replace(/\r/g, '%0D').replace(/\t/g, '%09').replace(/\?/g, '%3F').replace(/#/g, '%23');
    return u;
  }
  // The legacy url.parse (its fields as Node's).
  class Url {
    constructor() {
      this.protocol = null; this.slashes = null; this.auth = null; this.host = null; this.port = null; this.hostname = null;
      this.hash = null; this.search = null; this.query = null; this.pathname = null; this.path = null; this.href = null;
    }
    format() { return urlFormat(this); }
    resolve(to) { return urlResolve(this.href, to); }
  }
  const SLASHED = new Set(['http:', 'https:', 'ftp:', 'gopher:', 'file:', 'ws:', 'wss:']);
  function urlParse(input, parseQuery, slashesDenoteHost) {
    if (input instanceof Url) return input;
    if (typeof input !== 'string') throw invalidArgType('url', 'of type string', input);
    const u = new Url();
    let rest = input.trim();
    const hash = rest.indexOf('#');
    if (hash >= 0) { u.hash = rest.slice(hash); rest = rest.slice(0, hash); }
    const q = rest.indexOf('?');
    if (q >= 0) { u.search = rest.slice(q); u.query = rest.slice(q + 1); rest = rest.slice(0, q); }
    else if (parseQuery) { u.search = ''; u.query = {}; }
    if (parseQuery && typeof u.query === 'string') u.query = builtin('querystring').parse(u.query);
    const proto = /^([a-z0-9.+-]+:)/i.exec(rest);
    if (proto) { u.protocol = proto[1].toLowerCase(); rest = rest.slice(proto[1].length); }
    if ((slashesDenoteHost || proto || /^\/\/[^@/]+@[^@/]+/.test(rest)) && rest.startsWith('//') && !(u.protocol === 'javascript:')) {
      if (!(u.protocol && !SLASHED.has(u.protocol) && !rest.startsWith('//'))) {
        u.slashes = true;
        rest = rest.slice(2);
        const end = rest.search(/[/?#]/);
        let authority = end >= 0 ? rest.slice(0, end) : rest;
        rest = end >= 0 ? rest.slice(end) : '';
        const at = authority.lastIndexOf('@');
        if (at >= 0) { u.auth = decodeURIComponent(authority.slice(0, at)); authority = authority.slice(at + 1); }
        const pm = /:(\d*)$/.exec(authority);
        if (pm) { u.port = pm[1] || null; authority = authority.slice(0, pm.index); }
        u.hostname = authority.toLowerCase().replace(/^\[(.*)\]$/, '$1');
        u.host = (authority.toLowerCase()) + (u.port ? ':' + u.port : '');
      }
    }
    u.pathname = rest || (u.slashes && SLASHED.has(u.protocol) ? '/' : null);
    u.path = (u.pathname || '') + (u.search || '') || null;
    u.href = urlFormat(u);
    return u;
  }
  function urlFormat(o, opts) {
    if (typeof o === 'string') o = urlParse(o);
    if (o instanceof URL) {
      if (!opts) return o.href;
      const u = new URL(o.href);
      if (opts.fragment === false) u.hash = '';
      if (opts.search === false) u.search = '';
      let s = u.href;
      if (opts.auth === false) s = s.replace(/\/\/[^@/]*@/, '//');
      return s;
    }
    let auth = o.auth ? encodeURIComponent(o.auth).replace(/%3A/i, ':') + '@' : '';
    let protocol = o.protocol || '';
    if (protocol && !protocol.endsWith(':')) protocol += ':';
    let host = '';
    if (o.host) host = auth + o.host;
    else if (o.hostname) host = auth + (o.hostname.includes(':') ? `[${o.hostname}]` : o.hostname) + (o.port ? ':' + o.port : '');
    let pathname = o.pathname || '';
    let search = o.search || '';
    if (!search && o.query && typeof o.query === 'object' && Object.keys(o.query).length) search = '?' + builtin('querystring').stringify(o.query);
    if (search && !search.startsWith('?')) search = '?' + search;
    let hash = o.hash || '';
    if (hash && !hash.startsWith('#')) hash = '#' + hash;
    if (o.slashes || ((!protocol || SLASHED.has(protocol)) && host)) {
      host = '//' + host;
      if (pathname && !pathname.startsWith('/')) pathname = '/' + pathname;
    }
    return protocol + host + pathname.replace(/[?#]/g, encodeURIComponent) + search.replace('#', '%23') + hash;
  }
  function urlResolve(from, to) {
    try {
      return new URL(to, new URL(from)).href;
    } catch {
      try {
        const base = new URL(from, 'resolve://');
        const r = new URL(to, base);
        return r.protocol === 'resolve:' ? r.pathname + r.search + r.hash : r.href;
      } catch {
        return to;
      }
    }
  }
  defineBuiltin('url', () => ({
    URL, URLSearchParams, Url,
    fileURLToPath, pathToFileURL,
    parse: urlParse, format: urlFormat, resolve: urlResolve,
    resolveObject: (from, to) => urlParse(urlResolve(from, to)),
    domainToASCII: (d) => { try { return new URL('https://' + d).hostname; } catch { return ''; } },
    domainToUnicode: (d) => String(d),
    urlToHttpOptions: (u) => ({
      protocol: u.protocol, hostname: u.hostname.startsWith('[') ? u.hostname.slice(1, -1) : u.hostname, hash: u.hash, search: u.search,
      pathname: u.pathname, path: `${u.pathname || ''}${u.search || ''}`, href: u.href, ...(u.port !== '' ? { port: Number(u.port) } : {}),
      ...(u.username || u.password ? { auth: `${decodeURIComponent(u.username)}:${decodeURIComponent(u.password)}` } : {}),
    }),
  }));

  // ---- querystring ----

  defineBuiltin('querystring', () => {
    const unescape = (s) => { try { return decodeURIComponent(s.replace(/\+/g, ' ')); } catch { return s; } };
    const escape = (s) => encodeURIComponent(s).replace(/[!'()*]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase());
    const str = (v) => (typeof v === 'string' ? v : typeof v === 'number' && Number.isFinite(v) ? '' + v : typeof v === 'bigint' ? '' + v : typeof v === 'boolean' ? (v ? 'true' : 'false') : '');
    const qs = {
      escape, unescape,
      unescapeBuffer: (s) => Buffer.from(unescape(String(s))),
      parse(text, sep = '&', eq = '=', o = {}) {
        const out = Object.create(null);
        if (typeof text !== 'string' || text.length === 0) return out;
        const decode = o.decodeURIComponent || qs.unescape;
        let parts = text.split(sep);
        if (o.maxKeys > 0) parts = parts.slice(0, o.maxKeys);
        for (const p of parts) {
          if (!p) continue;
          const i = p.indexOf(eq);
          const k = decode(i >= 0 ? p.slice(0, i) : p), v = i >= 0 ? decode(p.slice(i + eq.length)) : '';
          if (k in out) { if (Array.isArray(out[k])) out[k].push(v); else out[k] = [out[k], v]; } else out[k] = v;
        }
        return out;
      },
      stringify(obj, sep = '&', eq = '=', o = {}) {
        if (obj === null || typeof obj !== 'object') return '';
        const enc = o.encodeURIComponent || qs.escape;
        return Object.keys(obj).map((k) => {
          const v = obj[k];
          const ks = enc(str(k)) + eq;
          return Array.isArray(v) ? v.map((x) => ks + enc(str(x))).join(sep) : ks + enc(str(v));
        }).filter(Boolean).join(sep);
      },
    };
    qs.decode = qs.parse;
    qs.encode = qs.stringify;
    return qs;
  });
