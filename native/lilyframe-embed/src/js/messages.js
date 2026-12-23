// Run in the page before its own scripts: its side of what it shares with the application (docs/embedding.md).
//   lilyframe.postMessage(value), lilyframe.onmessage   messages, both ways (LFE_EVENT_MESSAGE, lfe_view_post)
//   lilyframe.values.health                             a shared value, read and written (lfe_view_set, LFE_EVENT_VALUE)
//   lilyframe.watch('health', f)                        f(value) now if it has one, then at each change
//   lilyframe.provide({ heal(amount) { ... } })         functions the application calls (lfe_view_call)
//   await lilyframe.app.price('Sword')                  a function of the application's (lfe_view_define)
//   <b data-value="health">, data-show="alive", <button data-call="use" data-with='["Sword"]'>   the same without a script
// The library calls `__lfe_take`, `__lfe_post` and `__lfe_bound`; what the page makes of them reaches nothing but the
// page's own messages.
(() => {
  'use strict';
  const G = globalThis, parse = JSON.parse, write = JSON.stringify, define = Object.defineProperty, apply = Reflect.apply;
  const Wrong = TypeError, TooMany = RangeError, Fault = Error, Later = Promise, text = String, keys = Object.keys, soon = Promise.resolve(), log = G.console, error = log.error;

  // To the application: one line of JSON each.
  let out = '', count = 0;
  // From it: kept until the page listens.
  const waiting = { __proto__: null };
  let first = 0, next = 0, listener = null, lost = false;
  const give = (value) => { try { listener(value); } catch (e) { apply(error, log, ['lilyframe.onmessage:', e]); } };
  const flush = () => {
    while (listener !== null && first < next) {
      const value = waiting[first];
      delete waiting[first++];
      give(value);
    }
  };
  const say = (line) => {
    if (count >= 1024 || out.length + line.length > 8388608) throw new TooMany('lilyframe: too many messages at once');
    out += line + '\n';
    count++;
  };
  const json = (value, what) => {
    const written = write(value);
    if (typeof written !== 'string') throw new Wrong(what + ': this value has no JSON');
    return written;
  };

  // Values: each with its JSON, what listens to it, and whether the application is to be told of it.
  const known = { __proto__: null }, watchers = { __proto__: null }, functions = { __proto__: null }, asks = { __proto__: null };
  let untold = { __proto__: null }, asked = 0;
  const attempt = (f, value, what) => { try { f(value); } catch (e) { apply(error, log, [what, e]); } };
  const store = (name, value, written) => {
    known[name] = { __proto__: null, value, written };
    const all = watchers[name] || [];
    for (let i = 0; i < all.length; i++) attempt(all[i], value, `lilyframe.watch('${name}'):`);
    show(name, value);
  };
  const change = (name, value) => {
    const written = json(value, `lilyframe.values.${name}`);
    if (known[name] && known[name].written === written) return;
    untold[name] = true;
    store(name, value, written);
  };
  const ask = (name, args) => new Later((done, failed) => {
    const given = json(args, `lilyframe.app.${name}`);
    say(`lf:app [${write(name)},${given},${++asked}]`);
    asks[asked] = { __proto__: null, done, failed };
  });

  // Attributes: read when a value changes, and once the page is parsed.
  const document = G.document, find = document && document.querySelectorAll, typed = (e) => 'value' in e && /^(INPUT|SELECT|TEXTAREA)$/.test(e.tagName);
  const each = (attribute, name, f) => {
    if (!find) return;
    const all = apply(find, document, [`[${attribute}]`]);
    for (let i = 0; i < all.length; i++) if (name === null || all[i].getAttribute(attribute) === name) f(all[i]);
  };
  const show = (name, value) => {
    each('data-value', name, (e) => {
      if (!typed(e)) e.textContent = value === null ? '' : text(value);
      else if (e.type === 'checkbox') e.checked = value === true;
      else if (e.value !== text(value)) e.value = value === null ? '' : text(value);
    });
    each('data-show', name, (e) => { e.hidden = !value; });
  };
  if (document) {
    document.addEventListener('DOMContentLoaded', () => { for (const name of keys(known)) show(name, known[name].value); });
    document.addEventListener('input', (event) => {
      const e = event.target, name = e && e.getAttribute && e.getAttribute('data-value');
      if (!name || !typed(e)) return;
      change(name, e.type === 'checkbox' ? e.checked : e.type === 'number' || e.type === 'range' ? e.valueAsNumber : e.value);
    });
    document.addEventListener('click', (event) => {
      const e = event.target && event.target.closest && event.target.closest('[data-call]');
      if (!e) return;
      const name = e.getAttribute('data-call');
      attempt((given) => say(`lf:app [${write(name)},${json(parse(given), name)}]`), e.getAttribute('data-with') || '[]', `data-with of ${name}:`);
    });
  }

  // From the library: ["lf:set", '["health",73]'] and the like.
  const answerCall = (number, name, args) => {
    const failed = (e) => say(`lf:throw [${number},"",${write(text(e && e.message || e))},"",0]`);
    const f = functions[name] || (typeof G[name] === 'function' ? G[name] : null);
    if (!f) return failed(`the page has no function ${name} (lilyframe.provide)`);
    const good = (value) => say(`lf:return [${number},${value === undefined ? 'null' : json(value, name)}]`);
    try {
      const value = apply(f, undefined, args);
      if (value && typeof value.then === 'function') value.then((v) => { try { good(v); } catch (e) { failed(e); } }, failed);
      else good(value);
    } catch (e) { failed(e); }
  };
  const heard = {
    __proto__: null,
    'lf:set': (name, value) => store(name, value, write(value)),
    'lf:call': answerCall,
    'lf:answer': (number, value, why) => {
      const waiting = asks[number];
      delete asks[number];
      if (waiting) typeof why === 'string' ? waiting.failed(new Fault(why)) : waiting.done(value);
    },
    'lf:style': (name, value) => {
      const style = document.documentElement.style;
      if (value === '') style.removeProperty(name); else style.setProperty(name, value);
    },
  };

  const lilyframe = Object.freeze({
    __proto__: null,
    postMessage(value) { say(json(value, 'lilyframe.postMessage')); },
    values: new Proxy({ __proto__: null }, {
      __proto__: null,
      get: (_, name) => typeof name === 'string' && known[name] ? known[name].value : undefined,
      set: (_, name, value) => { change(text(name), value); return true; },
      has: (_, name) => typeof name === 'string' && name in known,
      ownKeys: () => keys(known),
      getOwnPropertyDescriptor: (_, name) => known[name] && { value: known[name].value, writable: true, enumerable: true, configurable: true },
    }),
    watch(name, f) {
      if (typeof f !== 'function') throw new Wrong('lilyframe.watch(name, function)');
      (watchers[name] || (watchers[name] = [])).push(f);
      if (known[name]) attempt(f, known[name].value, `lilyframe.watch('${name}'):`);
    },
    provide(all) {
      for (const name of keys(all)) {
        if (typeof all[name] !== 'function') throw new Wrong(`lilyframe.provide: ${name} is not a function`);
        functions[name] = all[name];
      }
    },
    app: new Proxy({ __proto__: null }, {
      __proto__: null,
      // (Not a promise itself: `await lilyframe.app` is no call of a function named then.)
      get: (_, name) => typeof name === 'string' && name !== 'then' ? (...args) => ask(name, args) : undefined,
    }),
    get onmessage() { return listener; },
    set onmessage(f) {
      listener = typeof f === 'function' ? f : null;
      if (first < next) soon.then(flush);
    },
  });
  // (On the window's prototype: the engine deletes its own `lilyframe` of the window once the page is loaded.)
  define(Object.getPrototypeOf(G), 'lilyframe', { __proto__: null, value: lilyframe, enumerable: true });
  define(G, '__lfe_take', {
    __proto__: null,
    value: () => {
      let said = '';
      for (const name of keys(untold)) said += `lf:value [${write(name)},${known[name].written}]\n`;
      said += out;
      untold = { __proto__: null };
      out = '';
      count = 0;
      return said;
    },
  });
  define(G, '__lfe_bound', {
    __proto__: null,
    value: (line) => {
      const cut = line.indexOf('\n'), act = heard[line.slice(0, cut)];
      if (act) apply(act, undefined, parse(line.slice(cut + 1)));
      return '1';
    },
  });
  define(G, '__lfe_post', {
    __proto__: null,
    value: (message) => {
      const value = parse(message);
      if (listener !== null && first === next) give(value);
      else if (next - first < 1024) waiting[next++] = value;
      else if (!lost) { lost = true; apply(error, log, ['messages of the application are lost: lilyframe.onmessage is not set, and 1024 wait for it']); }
      return '1';
    },
  });
})();
