// ES modules for an engine whose embedding API has none (src/esm.rs, which rewrites each module into a script that
// calls `__lily_esm.define`): loads a module graph through the DOM's hooks (its host entries: `__lily_resolve`,
// `__lily_module_source`, `__lily_module_ahead`, `__lily_module_url`; the host's `module.load` without the DOM), runs
// it dependencies first, and gives `import()` and `import.meta`. Run in each realm before the DOM's script, whose
// natives it keeps (the DOM deletes their globals).
(function (G) {
  'use strict';
  const transform = G.__lily_esm_transform;
  const evalScript = G.__lily_eval_script;
  const host = G.__lily_host;
  const nativeEntries = G.__lily_entries;
  delete G.__lily_esm_transform;
  delete G.__lily_eval_script;
  let entries = null;
  if (typeof nativeEntries === 'function') {
    G.__lily_entries = function (e) {
      if (entries === null) entries = e;
      return nativeEntries(e);
    };
  }
  const hook = (name) => (entries && typeof entries[name] === 'function' ? entries[name] : null);
  const records = new Map();
  let defining = null;
  let failure = null;

  function resolve(specifier, base) {
    const r = hook('__lily_resolve');
    if (r) return String(r(specifier, base));
    if (specifier[0] !== '.' || base === '') return specifier;
    const out = base.split('/');
    out.pop();
    let rest = specifier;
    for (;;) {
      if (rest.startsWith('./')) rest = rest.slice(2);
      else if (rest.startsWith('../')) { out.pop(); rest = rest.slice(3); }
      else break;
    }
    out.push(rest);
    return out.join('/');
  }

  function source(name) {
    const give = hook('__lily_module_source');
    if (give) {
      const s = give(name);
      return typeof s === 'string' ? s : null;
    }
    try { const s = host('module.load', name); return typeof s === 'string' ? s : null; } catch (e) { return null; }
  }

  function namespace() {
    const ns = Object.create(null);
    Object.defineProperty(ns, Symbol.toStringTag, { value: 'Module' });
    return ns;
  }

  // A record made from a module's source: rewritten, defined, its dependencies loaded (each once).
  function instantiate(code, name) {
    const r = { name, deps: [], fn: null, ns: namespace(), state: 0, done: false, failed: false, error: undefined, promise: null, resolved: [] };
    records.set(name, r);
    defining = r;
    try { evalScript(transform(code, name), name); } finally { defining = null; }
    const ahead = hook('__lily_module_ahead');
    if (ahead && r.deps.length) { try { ahead(r.deps.slice(), name); } catch (e) { /* nothing kept */ } }
    r.resolved = r.deps.map((s) => resolve(s, name));
    for (const d of r.resolved) load(d);
    return r;
  }

  function load(name) {
    const r = records.get(name);
    if (r) return r;
    const code = source(name);
    if (code === null) throw new ReferenceError("could not load the module '" + name + "'");
    return instantiate(code, name);
  }

  function exportsOf(r, list) {
    return function (getters, stars) {
      if (getters === null) { r.done = true; return; }
      if (stars === true) { r.failed = true; r.error = getters; return; }
      for (const k of Object.keys(getters)) Object.defineProperty(r.ns, k, { get: getters[k], enumerable: true });
      for (const i of stars) {
        const from = list[i];
        for (const k of Object.keys(from)) {
          if (k === 'default' || Object.prototype.hasOwnProperty.call(r.ns, k)) continue;
          Object.defineProperty(r.ns, k, { get: () => from[k], enumerable: true });
        }
      }
    };
  }

  function dynamicImport(base) {
    return function (specifier) {
      try {
        const r = load(resolve(String(specifier), base));
        return Promise.resolve(evaluate(r)).then(() => r.ns);
      } catch (e) {
        return Promise.reject(e);
      }
    };
  }

  function metaOf(name) {
    let url;
    return { get url() {
      if (url === undefined) {
        const f = hook('__lily_module_url');
        const u = f ? f(name) : undefined;
        url = typeof u === 'string' ? u : name;
      }
      return url;
    } };
  }

  // Runs a module after its dependencies: undefined when it ran to its end, else a promise of its end (it, or one of its
  // dependencies, awaits); throws what its body threw before its first await.
  function evaluate(r) {
    if (r.state === 2) {
      if (r.failed) throw r.error;
      return r.promise;
    }
    if (r.state === 1) return null; // a cycle: running already
    r.state = 1;
    const waits = [];
    for (const d of r.resolved) {
      const p = evaluate(records.get(d));
      if (p) waits.push(p);
    }
    const run = () => {
      const list = r.resolved.map((d) => records.get(d).ns);
      const p = r.fn.call(undefined, exportsOf(r, list), list, dynamicImport(r.name), metaOf(r.name));
      if (r.failed) { p.catch(() => {}); throw r.error; }
      if (!r.done) r.promise = p;
      return r.promise;
    };
    if (waits.length) {
      r.promise = Promise.all(waits).then(run);
      r.state = 2;
      return r.promise;
    }
    try { return run(); } finally { r.state = 2; }
  }

  Object.defineProperty(G, '__lily_esm', {
    value: Object.freeze({
      // The rewritten module's call: its body and the specifiers it imports.
      define(name, deps, fn) {
        const r = defining && defining.name === name ? defining : records.get(name);
        if (!r) return;
        r.deps = deps;
        r.fn = fn;
      },
      // A module script's source (a page's `<script type=module>`, lilyjs_eval): a promise of its end, as an engine's
      // own module evaluation gives.
      run(code, name) {
        failure = null;
        const r = instantiate(code, name);
        let p;
        try { p = evaluate(r); } catch (e) { failure = { e }; throw e; }
        const done = Promise.resolve(p);
        done.then(undefined, (e) => { failure = { e }; });
        return done;
      },
      // What the last module run threw once its jobs ran (lilyjs_eval's check): thrown again, once.
      check() {
        const f = failure;
        failure = null;
        if (f) throw f.e;
      },
    }),
  });
})(globalThis);
