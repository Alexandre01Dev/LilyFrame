
  // ---- The module loaders. CommonJS is Node's Module, in JS, so that what patches it (VS Code's exthost patches
  // _load, _resolveFilename and _resolveLookupPaths) is called as in Node. ES modules are V8's, linked by the hooks
  // below: a builtin or a CommonJS module imported is a synthetic module of its exports. registerHooks' resolve and
  // load hooks apply to import (not to require). Files are read and compiled by the host, with its code cache. ----

  const P = pathModule();
  const kindOf = (p) => lf.fs('kind', p);
  const realpathCache = new Map();
  function realpath(p) {
    let r = realpathCache.get(p);
    if (r === undefined) {
      try { r = lf.fs('realpath', p); } catch { r = p; }
      realpathCache.set(p, r);
    }
    return r;
  }
  const stripBOM = (s) => (s.charCodeAt(0) === 0xfeff ? s.slice(1) : s);
  const fileURL = (path) => pathToFileURL(path).href;

  // package.json, read once.
  const packageCache = new Map();
  function readPackage(dir) {
    const file = P.join(dir, 'package.json');
    let pkg = packageCache.get(file);
    if (pkg !== undefined) return pkg;
    pkg = null;
    if (kindOf(file) === 1) {
      const text = lf.fs('readFileUtf8', file);
      try { pkg = JSON.parse(stripBOM(text)); } catch (e) { e.path = file; e.message = `Error parsing ${file}: ${e.message}`; throw e; }
      if (pkg === null || typeof pkg !== 'object') pkg = {};
    }
    packageCache.set(file, pkg);
    return pkg;
  }
  // The package a file is in: the nearest package.json above it, not past a node_modules.
  function packageScope(file) {
    let dir = P.dirname(file);
    for (;;) {
      if (P.basename(dir) === 'node_modules') return null;
      const pkg = readPackage(dir);
      if (pkg) return { dir, pkg };
      const up = P.dirname(dir);
      if (up === dir) return null;
      dir = up;
    }
  }

  // "exports" and "imports", as Node's resolver reads them.
  const REQUIRE_CONDITIONS = ['require', 'node', 'node-addons', 'module-sync', 'default'];
  const IMPORT_CONDITIONS = ['import', 'node', 'node-addons', 'module-sync', 'default'];
  function resolveTarget(dir, target, match, conditions, imports) {
    if (typeof target === 'string') {
      const t = match === undefined ? target : target.split('*').join(match);
      if (t.startsWith('./')) return P.join(dir, t);
      if (imports && !t.startsWith('../') && !t.startsWith('/') && !/^[a-zA-Z][a-zA-Z\d+\-.]*:/.test(t)) return { bare: t };
      return undefined;
    }
    if (Array.isArray(target)) {
      for (const t of target) {
        const r = resolveTarget(dir, t, match, conditions, imports);
        if (r !== undefined) return r;
      }
      return undefined;
    }
    if (target !== null && typeof target === 'object') {
      for (const k of Object.keys(target)) {
        if (k === 'default' || conditions.includes(k)) {
          const r = resolveTarget(dir, target[k], match, conditions, imports);
          if (r !== undefined) return r;
        }
      }
    }
    return undefined;
  }
  function resolveMap(dir, map, key, conditions, imports) {
    if (hasOwn(map, key) && !key.includes('*')) return resolveTarget(dir, map[key], undefined, conditions, imports);
    let best = null, bestMatch;
    for (const k of Object.keys(map)) {
      const star = k.indexOf('*');
      if (star === -1 || k.indexOf('*', star + 1) !== -1) continue;
      const prefix = k.slice(0, star), suffix = k.slice(star + 1);
      if (key.length >= k.length && key.startsWith(prefix) && key.endsWith(suffix)) {
        const bestStar = best === null ? -1 : best.indexOf('*');
        if (best === null || star > bestStar || (star === bestStar && k.length > best.length)) {
          best = k;
          bestMatch = key.slice(prefix.length, key.length - suffix.length);
        }
      }
    }
    return best === null ? undefined : resolveTarget(dir, map[best], bestMatch, conditions, imports);
  }
  function exportsMap(exports) {
    if (typeof exports === 'string' || Array.isArray(exports)) return { '.': exports };
    if (exports !== null && typeof exports === 'object' && !Object.keys(exports).some((k) => k.startsWith('.'))) return { '.': exports };
    return exports;
  }
  function packageExports(dir, pkg, subpath, conditions, from) {
    const r = resolveMap(dir, exportsMap(pkg.exports), subpath, conditions, false);
    if (typeof r === 'string') return r;
    const json = P.join(dir, 'package.json');
    throw nodeError(Error, 'ERR_PACKAGE_PATH_NOT_EXPORTED', subpath === '.'
      ? `No "exports" main defined in ${json}`
      : `Package subpath '${subpath}' is not defined by "exports" in ${json}${from ? ` imported from ${from}` : ''}`);
  }
  // `#name`: the "imports" of the package `from` is in; a path, or another specifier ({ bare }).
  function packageImports(spec, from, conditions) {
    const scope = from ? packageScope(from) : null;
    const r = scope && scope.pkg.imports ? resolveMap(scope.dir, scope.pkg.imports, spec, conditions, true) : undefined;
    if (r === undefined) {
      throw nodeError(TypeError, 'ERR_PACKAGE_IMPORT_NOT_DEFINED', `Package import specifier "${spec}" is not defined${scope ? ` in package ${P.join(scope.dir, 'package.json')}` : ''}${from ? ` imported from ${from}` : ''}`);
    }
    return r;
  }
  function splitPackage(spec) {
    let i = spec.indexOf('/');
    if (spec[0] === '@') i = i === -1 ? -1 : spec.indexOf('/', i + 1);
    return { name: i === -1 ? spec : spec.slice(0, i), subpath: i === -1 ? '.' : '.' + spec.slice(i) };
  }
  // A package's own name, from inside it, when it has "exports".
  function selfReference(spec, from, conditions) {
    const scope = packageScope(from);
    if (!scope || scope.pkg.exports == null || typeof scope.pkg.name !== 'string') return undefined;
    const { name, subpath } = splitPackage(spec);
    return name === scope.pkg.name ? packageExports(scope.dir, scope.pkg, subpath, conditions, from) : undefined;
  }

  // ---- CommonJS ----

  const PARAMS = ['exports', 'require', 'module', '__filename', '__dirname'];
  const ESM_SYNTAX = /Cannot use import statement outside a module|Unexpected token 'export'|Cannot use 'import\.meta' outside a module|await is only valid in async functions and the top level bodies of modules/;

  function Module(id = '', parent) {
    this.id = id;
    this.path = P.dirname(id);
    Object.defineProperty(this, 'exports', { value: {}, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(this, 'parent', { value: parent, writable: true, enumerable: false, configurable: true });
    this.filename = null;
    this.loaded = false;
    this.children = [];
    this.paths = [];
    if (parent && parent.children && !parent.children.includes(this)) parent.children.push(this);
  }
  Module.Module = Module;
  Module._cache = Object.create(null);
  Module._pathCache = Object.create(null);
  Module._extensions = Object.create(null);
  Module.globalPaths = [];
  Module.builtinModules = [...builtinFactories.keys()].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  Module.isBuiltin = isBuiltin;
  Module.wrapper = ['(function (exports, require, module, __filename, __dirname) { ', '\n});'];
  Module.wrap = (script) => Module.wrapper[0] + script + Module.wrapper[1];
  Module._debug = () => {};
  Module._initPaths = function () {
    const home = process.env.HOME;
    const prefix = P.resolve(process.execPath, '..', '..');
    const paths = [P.join(prefix, 'lib', 'node')];
    if (home) paths.unshift(P.join(home, '.node_modules'), P.join(home, '.node_libraries'));
    const nodePath = process.env.NODE_PATH;
    if (nodePath) paths.unshift(...nodePath.split(':').filter(Boolean));
    Module.globalPaths = paths;
  };
  Module._initPaths();

  Module._nodeModulePaths = function (from) {
    from = P.resolve(from);
    if (from === '/') return ['/node_modules'];
    const parts = from.split('/');
    const paths = [];
    for (let i = parts.length; i > 0; i--) {
      if (parts[i - 1] === 'node_modules') continue;
      paths.push(parts.slice(0, i).join('/') + '/node_modules');
    }
    return paths;
  };
  Module._resolveLookupPaths = function (request, parent) {
    if (isBuiltin(request)) return null;
    if (request[0] !== '.' || (request.length > 1 && request[1] !== '.' && request[1] !== '/')) {
      const paths = parent && parent.paths && parent.paths.length ? parent.paths.concat(Module.globalPaths) : Module.globalPaths.slice();
      return paths.length > 0 ? paths : null;
    }
    if (!parent || !parent.id || !parent.filename) return ['.'];
    return [P.dirname(parent.filename)];
  };

  function tryFile(p) {
    return kindOf(p) === 1 ? realpath(p) : false;
  }
  function tryExtensions(base) {
    for (const ext of Object.keys(Module._extensions)) {
      const f = tryFile(base + ext);
      if (f) return f;
    }
    return false;
  }
  function tryPackage(dir, request) {
    const pkg = readPackage(dir);
    const main = pkg && typeof pkg.main === 'string' ? pkg.main : '';
    if (!main) return tryExtensions(P.join(dir, 'index'));
    const filename = P.resolve(dir, main);
    const f = tryFile(filename) || tryExtensions(filename) || tryExtensions(P.join(filename, 'index')) || tryExtensions(P.join(dir, 'index'));
    if (f) return f;
    const e = nodeError(Error, 'MODULE_NOT_FOUND', `Cannot find module '${filename}'. Please verify that the package.json has a valid "main" entry`);
    e.path = P.join(dir, 'package.json');
    e.requestPath = request;
    throw e;
  }
  // A bare request into a node_modules folder whose package has "exports".
  function resolveExportsCJS(nmPath, request) {
    const m = /^((?:@[^/\\%]+\/)?[^./\\%][^/\\%]*)(\/.*)?$/.exec(request);
    if (!m) return undefined;
    const dir = P.join(nmPath, m[1]);
    const pkg = readPackage(dir);
    if (!pkg || pkg.exports == null) return undefined;
    const target = packageExports(dir, pkg, '.' + (m[2] || ''), REQUIRE_CONDITIONS);
    const f = tryFile(target);
    if (f) return f;
    const e = nodeError(Error, 'MODULE_NOT_FOUND', `Cannot find module '${target}'`);
    e.path = P.join(dir, 'package.json');
    throw e;
  }
  Module._findPath = function (request, paths, isMain) {
    const absolute = P.isAbsolute(request);
    if (absolute) paths = [''];
    else if (!paths || paths.length === 0) return false;
    const cacheKey = request + '\x00' + paths.join('\x00');
    const cached = Module._pathCache[cacheKey];
    if (cached) return cached;
    const trailingSlash = request.endsWith('/') || /(?:^|\/)\.\.?$/.test(request);
    for (const curPath of paths) {
      if (curPath && kindOf(curPath) !== 2) continue;
      if (!absolute) {
        const r = resolveExportsCJS(curPath, request);
        if (r) { Module._pathCache[cacheKey] = r; return r; }
      }
      const basePath = P.resolve(curPath, request);
      const k = kindOf(basePath);
      let filename = false;
      if (!trailingSlash) filename = (k === 1 && realpath(basePath)) || tryExtensions(basePath);
      if (!filename && k === 2) filename = tryPackage(basePath, request);
      if (filename) { Module._pathCache[cacheKey] = filename; return filename; }
    }
    return false;
  };
  Module._resolveFilename = function (request, parent, isMain, o) {
    if (isBuiltin(request)) return request;
    let paths;
    if (o && o.paths) {
      if (request[0] === '.' && (request.length === 1 || request[1] === '/' || (request[1] === '.' && (request.length === 2 || request[2] === '/')))) {
        paths = o.paths;
      } else {
        paths = [];
        const fake = new Module('', null);
        for (const p of o.paths) {
          fake.paths = Module._nodeModulePaths(p);
          for (const x of Module._resolveLookupPaths(request, fake) || []) if (!paths.includes(x)) paths.push(x);
        }
      }
    } else {
      paths = Module._resolveLookupPaths(request, parent);
    }
    const from = parent && parent.filename;
    if (request[0] === '#' && from) {
      const r = packageImports(request, from, REQUIRE_CONDITIONS);
      if (typeof r === 'string') { const f = tryFile(r); if (f) return f; }
      else return Module._resolveFilename(r.bare, parent, isMain);
    }
    if (from) {
      const self = selfReference(request, from, REQUIRE_CONDITIONS);
      if (self !== undefined) { const f = tryFile(self); if (f) return f; }
    }
    const filename = Module._findPath(request, paths, isMain);
    if (filename) return filename;
    const stack = [];
    for (let c = parent; c; c = c.parent) stack.push(c.filename || c.id);
    let message = `Cannot find module '${request}'`;
    if (stack.length) message += '\nRequire stack:\n- ' + stack.join('\n- ');
    const e = nodeError(Error, 'MODULE_NOT_FOUND', message);
    e.requireStack = stack;
    throw e;
  };
  Module._load = function (request, parent, isMain) {
    if (request.startsWith('node:')) {
      const m = builtin(request);
      if (m === undefined) throw nodeError(Error, 'ERR_UNKNOWN_BUILTIN_MODULE', `No such built-in module: ${request}`);
      return m;
    }
    const filename = Module._resolveFilename(request, parent, isMain);
    const cached = Module._cache[filename];
    if (cached !== undefined) {
      if (parent && parent.children && !parent.children.includes(cached)) parent.children.push(cached);
      return cached.exports;
    }
    if (isBuiltin(filename)) return builtin(filename);
    const module = new Module(filename, parent);
    if (isMain) {
      module.id = '.';
      process.mainModule = module;
    }
    Module._cache[filename] = module;
    let threw = true;
    try {
      module.load(filename);
      threw = false;
    } finally {
      if (threw) {
        delete Module._cache[filename];
        if (parent && parent.children) {
          const i = parent.children.indexOf(module);
          if (i !== -1) parent.children.splice(i, 1);
        }
      }
    }
    return module.exports;
  };
  function extensionOf(filename) {
    const name = P.basename(filename);
    for (let i = name.indexOf('.', 1); i !== -1; i = name.indexOf('.', i + 1)) {
      const ext = name.slice(i);
      if (Module._extensions[ext]) return ext;
    }
    return '.js';
  }
  Module.prototype.load = function (filename) {
    this.filename = filename;
    this.paths = Module._nodeModulePaths(P.dirname(filename));
    Module._extensions[extensionOf(filename)](this, filename);
    this.loaded = true;
  };
  Module.prototype.require = function (id) {
    if (typeof id !== 'string') throw invalidArgType('id', 'of type string', id);
    if (id === '') throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', "The argument 'id' must be a non-empty string. Received ''");
    return Module._load(id, this, false);
  };
  function makeRequire(mod) {
    const require = function require(id) { return mod.require(id); };
    const resolve = (request, o) => Module._resolveFilename(request, mod, false, o);
    resolve.paths = (request) => Module._resolveLookupPaths(request, mod);
    require.resolve = resolve;
    require.main = process.mainModule;
    require.extensions = Module._extensions;
    require.cache = Module._cache;
    return require;
  }
  const run = (mod, fn, filename) => fn.call(mod.exports, mod.exports, makeRequire(mod), mod, filename, P.dirname(filename));
  Module.prototype._compile = function (content, filename) {
    content = String(content);
    if (content.startsWith('#!')) content = '//' + content.slice(2);
    return run(this, lf.compileFunction(content, filename, PARAMS), filename);
  };
  const defaultCompile = Module.prototype._compile;
  Module._extensions['.js'] = function (module, filename) {
    let type;
    if (filename.endsWith('.mjs')) type = 'module';
    else if (!filename.endsWith('.cjs')) { const scope = packageScope(filename); type = scope ? scope.pkg.type : undefined; }
    if (type === 'module') return loadESMFromCJS(module, filename);
    if (module._compile !== defaultCompile) return module._compile(lf.fs('readFileUtf8', filename), filename);
    // The host reads the file and keeps its text out of the JS heap when it can.
    let fn;
    try {
      fn = lf.compileFunctionFile(filename, filename, PARAMS);
    } catch (e) {
      // A .js file outside any "type": its syntax says which (Node's detection).
      if (type === undefined && e instanceof SyntaxError && ESM_SYNTAX.test(e.message)) return loadESMFromCJS(module, filename);
      throw e;
    }
    return run(module, fn, filename);
  };
  Module._extensions['.json'] = function (module, filename) {
    const content = lf.fs('readFileUtf8', filename);
    try { module.exports = JSON.parse(stripBOM(content)); } catch (e) { e.message = `${filename}: ${e.message}`; throw e; }
  };
  Module._extensions['.node'] = function (module, filename) {
    return process.dlopen(module, P.toNamespacedPath(filename));
  };
  Module.createRequire = function (filename) {
    const f = filename instanceof URL || (typeof filename === 'string' && filename.startsWith('file:')) ? fileURLToPath(filename) : filename;
    if (typeof f !== 'string' || !P.isAbsolute(f)) {
      throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'filename' must be a file URL object, file URL string, or absolute path string. Received ${inspectValue(filename)}`);
    }
    const proxyPath = f.endsWith('/') ? P.join(f, 'noop.js') : f;
    const m = new Module(proxyPath, null);
    m.filename = proxyPath;
    m.paths = Module._nodeModulePaths(P.dirname(proxyPath));
    return makeRequire(m);
  };
  Module.runMain = function (main = process.argv[1]) {
    const path = P.resolve(process.cwd(), main);
    const resolved = tryFile(path) || tryExtensions(path) || path;
    process.argv[1] = resolved;
    if (formatOfPath(resolved) === 'module') runMainESM(resolved);
    else Module._load(resolved, null, true);
  };
  Module.syncBuiltinESMExports = () => {};
  Module.findSourceMap = () => undefined;
  Module.SourceMap = class SourceMap { constructor(payload) { this.payload = payload; } findEntry() { return {}; } findOrigin() { return {}; } };
  Module.register = () => { throw notSupported("module.register (asynchronous loader hooks; registerHooks is)"); };
  Module.constants = { compileCacheStatus: { FAILED: 0, ENABLED: 1, ALREADY_ENABLED: 2, DISABLED: 3 } };
  // The host caches compiled code itself (the bridge's code cache), for every module.
  Module.enableCompileCache = () => ({ status: 3, message: "LilyFrame's node runtime has its own code cache" });
  Module.getCompileCacheDir = () => undefined;
  Module.flushCompileCache = () => {};
  Module.stripTypeScriptTypes = () => { throw notSupported('module.stripTypeScriptTypes'); };
  Module.findPackageJSON = (specifier, base) => {
    const from = base === undefined ? P.join(process.cwd(), 'noop.js') : base instanceof URL || String(base).startsWith('file:') ? fileURLToPath(base) : String(base);
    const start = specifier === '..' || specifier === '.' || String(specifier).startsWith('./') || String(specifier).startsWith('../') || String(specifier).startsWith('/') || String(specifier).startsWith('file:')
      ? (String(specifier).startsWith('file:') ? fileURLToPath(specifier) : P.resolve(P.dirname(from), String(specifier)))
      : Module._resolveFilename(String(specifier), Object.assign(new Module(from, null), { filename: from, paths: Module._nodeModulePaths(P.dirname(from)) }), false);
    const scope = packageScope(start);
    return scope ? P.join(scope.dir, 'package.json') : undefined;
  };

  // ---- ES modules ----

  const esmByUrl = new Map();
  const esmUrl = new Map();
  const resolveHooks = [];
  const loadHooks = [];

  function formatOfPath(path) {
    if (path.endsWith('.mjs')) return 'module';
    if (path.endsWith('.cjs')) return 'commonjs';
    if (path.endsWith('.json')) return 'json';
    if (path.endsWith('.node')) return 'addon';
    if (path.endsWith('.wasm')) return 'wasm';
    const scope = packageScope(path);
    const type = scope ? scope.pkg.type : undefined;
    return type === 'module' ? 'module' : 'commonjs';
  }
  function formatOf(url) {
    if (url.startsWith('node:')) return 'builtin';
    if (url.startsWith('data:')) {
      const mime = /^data:([^,;]*)/.exec(url)[1];
      if (mime === 'application/json') return 'json';
      if (mime === 'text/javascript' || mime === 'application/javascript') return 'module';
      throw nodeError(TypeError, 'ERR_UNKNOWN_MODULE_FORMAT', `Unknown module format: ${mime} for URL ${url.slice(0, 64)}`);
    }
    if (url.startsWith('file:')) return formatOfPath(fileURLToPath(url));
    throw nodeError(Error, 'ERR_UNSUPPORTED_ESM_URL_SCHEME', `Only URLs with a scheme in: file, data, and node are supported by the default ESM loader. Received protocol '${url.slice(0, url.indexOf(':') + 1)}'`);
  }
  function legacyMain(dir, pkg) {
    const main = pkg && typeof pkg.main === 'string' ? pkg.main : '';
    const candidates = main ? [main, `${main}.js`, `${main}.json`, `${main}.node`, `${main}/index.js`, `${main}/index.json`, `${main}/index.node`] : [];
    for (const c of [...candidates, 'index.js', 'index.json', 'index.node']) {
      const p = P.resolve(dir, c);
      if (kindOf(p) === 1) return p;
    }
    throw nodeError(Error, 'ERR_MODULE_NOT_FOUND', `Cannot find package '${dir}'`);
  }
  function packageResolve(specifier, parentPath) {
    const self = selfReference(specifier, parentPath, IMPORT_CONDITIONS);
    if (self !== undefined) return self;
    const { name, subpath } = splitPackage(specifier);
    for (const nm of Module._nodeModulePaths(P.dirname(parentPath))) {
      const dir = P.join(nm, name);
      if (kindOf(dir) !== 2) continue;
      const pkg = readPackage(dir);
      if (pkg && pkg.exports != null) return packageExports(dir, pkg, subpath, IMPORT_CONDITIONS, parentPath);
      return subpath === '.' ? legacyMain(dir, pkg) : P.join(dir, subpath);
    }
    throw nodeError(Error, 'ERR_MODULE_NOT_FOUND', `Cannot find package '${name}' imported from ${parentPath}`);
  }
  function defaultResolve(specifier, context) {
    const parentURL = context.parentURL;
    if (isBuiltin(specifier)) return { url: 'node:' + bareBuiltin(specifier), format: 'builtin' };
    if (specifier.startsWith('node:')) throw nodeError(Error, 'ERR_UNKNOWN_BUILTIN_MODULE', `No such built-in module: ${specifier}`);
    let url;
    if (specifier.startsWith('data:')) return { url: specifier, format: formatOf(specifier) };
    if (/^[a-zA-Z][a-zA-Z\d+\-.]*:/.test(specifier)) url = new URL(specifier).href;
    else if (specifier[0] === '/' || specifier.startsWith('./') || specifier.startsWith('../') || specifier === '.' || specifier === '..') url = new URL(specifier, parentURL).href;
    else {
      const parentPath = parentURL && parentURL.startsWith('file:') ? fileURLToPath(parentURL) : P.join(process.cwd(), 'noop.js');
      let path;
      if (specifier[0] === '#') {
        const r = packageImports(specifier, parentPath, IMPORT_CONDITIONS);
        if (typeof r !== 'string') return defaultResolve(r.bare, context);
        path = r;
      } else {
        path = packageResolve(specifier, parentPath);
      }
      url = fileURL(path);
    }
    if (url.startsWith('file:')) {
      const path = fileURLToPath(url);
      const k = kindOf(path);
      if (k === 2) throw nodeError(Error, 'ERR_UNSUPPORTED_DIR_IMPORT', `Directory import '${path}' is not supported resolving ES modules imported from ${parentURL}`);
      if (k === 0) {
        const e = nodeError(Error, 'ERR_MODULE_NOT_FOUND', `Cannot find module '${path}' imported from ${parentURL ? (parentURL.startsWith('file:') ? fileURLToPath(parentURL) : parentURL) : process.cwd()}`);
        e.url = url;
        throw e;
      }
      url = fileURL(realpath(path)) + url.slice(url.search(/[?#]|$/));
    }
    return { url, format: formatOf(url) };
  }
  function resolveESM(specifier, parentURL) {
    const context = { conditions: IMPORT_CONDITIONS, importAttributes: {}, parentURL };
    if (resolveHooks.length === 0) return defaultResolve(specifier, context);
    let next = (s, c) => defaultResolve(s, { ...context, ...c });
    for (const hook of resolveHooks) {
      const inner = next;
      next = (s, c) => hook(s, { ...context, ...c }, inner);
    }
    const r = next(specifier, context);
    if (!r || typeof r.url !== 'string') throw nodeError(TypeError, 'ERR_INVALID_RETURN_PROPERTY_VALUE', 'Expected a URL string to be returned for the "url" from the "resolve" hook');
    return { url: r.url, format: r.format || formatOf(r.url) };
  }
  function loadSource(url, format) {
    const context = { format, conditions: IMPORT_CONDITIONS, importAttributes: {} };
    let next = (u, c) => ({ format: (c && c.format) || format, source: null, shortCircuit: true });
    for (const hook of loadHooks) {
      const inner = next;
      next = (u, c) => hook(u, { ...context, ...c }, inner);
    }
    return next(url, context);
  }
  const dataSource = (url) => {
    const comma = url.indexOf(',');
    const body = url.slice(comma + 1);
    return /;base64$/.test(url.slice(0, comma)) ? Buffer.from(body, 'base64').toString('utf8') : decodeURIComponent(body);
  };
  // A synthetic module of a value: its keys as names, the value as default (Node's CommonJS and builtins).
  function syntheticOf(url, value) {
    const names = ['default'];
    const values = { default: value };
    if (value !== null && (typeof value === 'object' || typeof value === 'function')) {
      for (const k of Object.keys(value)) {
        if (k !== 'default' && k !== 'module.exports') { names.push(k); values[k] = value[k]; }
      }
    }
    names.push('module.exports');
    values['module.exports'] = value;
    return lf.syntheticModule(url, names, values);
  }
  // The V8 module of a URL, made once.
  function moduleFor(url, format) {
    let id = esmByUrl.get(url);
    if (id !== undefined) return id;
    let source = null;
    if (loadHooks.length && format !== 'builtin') {
      const r = loadSource(url, format);
      if (r.format) format = r.format;
      if (r.source != null) source = typeof r.source === 'string' ? r.source : toBuffer(new Uint8Array(r.source.buffer || r.source, r.source.byteOffset || 0, r.source.byteLength)).toString('utf8');
    }
    switch (format) {
      case 'builtin': {
        const m = builtin(url);
        if (m === undefined) throw nodeError(Error, 'ERR_UNKNOWN_BUILTIN_MODULE', `No such built-in module: ${url}`);
        id = syntheticOf(url, m);
        break;
      }
      case 'module':
        id = source !== null ? lf.compileModule(source, url) : url.startsWith('data:') ? lf.compileModule(dataSource(url), url) : lf.compileModuleFile(fileURLToPath(url), url);
        break;
      case 'json': {
        const text = source !== null ? source : url.startsWith('data:') ? dataSource(url) : lf.fs('readFileUtf8', fileURLToPath(url));
        id = lf.syntheticModule(url, ['default'], { default: JSON.parse(stripBOM(text)) });
        break;
      }
      case 'commonjs': {
        const path = fileURLToPath(url);
        const exports = Module._load(path, null, false);
        const loaded = Module._cache[path];
        id = loaded && loaded._lfESM !== undefined ? loaded._lfESM : syntheticOf(url, exports);
        break;
      }
      case 'addon':
        throw nodeError(TypeError, 'ERR_UNKNOWN_FILE_EXTENSION', `Unknown file extension ".node" for ${fileURLToPath(url)}`);
      default:
        throw nodeError(TypeError, 'ERR_UNKNOWN_MODULE_FORMAT', `Unknown module format: ${format} for URL ${url.slice(0, 64)}`);
    }
    esmByUrl.set(url, id);
    if (!esmUrl.has(id)) esmUrl.set(id, url);
    return id;
  }
  // require() of an ES module: its graph run now; one waiting on a top-level await cannot be.
  function loadESMFromCJS(module, filename) {
    const url = fileURL(filename);
    const id = moduleFor(url, 'module');
    module._lfESM = id;
    lf.instantiate(id);
    const [state, value] = lf.promiseState(lf.evaluate(id));
    if (state === 2) throw value;
    if (state === 0) throw nodeError(Error, 'ERR_REQUIRE_ASYNC_MODULE', `require() cannot be used on an ESM graph with top-level await. Use import() instead. From ${filename}`);
    const ns = lf.namespace(id);
    module.exports = ns && hasOwn(ns, 'module.exports') ? ns['module.exports'] : ns;
  }
  const referrerURL = (name) => {
    name = name == null ? '' : String(name);
    if (/^(file|data|node):/.test(name)) return name;
    if (name.startsWith('/')) return fileURL(name);
    return fileURL(P.join(process.cwd(), '[eval]'));
  };

  // The hooks V8 calls: a static import's module, import(), import.meta.
  function resolveHook(specifier, referrerId) {
    const r = resolveESM(specifier, esmUrl.get(referrerId));
    return moduleFor(r.url, r.format);
  }
  function dynamicImportHook(specifier, resourceName) {
    try {
      const r = resolveESM(String(specifier), referrerURL(resourceName));
      const id = moduleFor(r.url, r.format);
      lf.instantiate(id);
      return Promise.resolve(lf.evaluate(id)).then(() => lf.namespace(id));
    } catch (e) {
      return Promise.reject(e);
    }
  }
  function importMetaHook(id, meta) {
    const url = esmUrl.get(id);
    meta.url = url;
    if (url && url.startsWith('file:')) {
      const filename = fileURLToPath(url);
      meta.filename = filename;
      meta.dirname = P.dirname(filename);
    }
    meta.resolve = (specifier, parent) => resolveESM(String(specifier), parent === undefined ? url : String(parent)).url;
  }
  function runMainESM(path) {
    const id = moduleFor(fileURL(realpath(path)), 'module');
    lf.instantiate(id);
    lf.evaluate(id).then(null, (e) => uncaught(e, 'uncaughtException'));
  }

  Module.registerHooks = function (hooks) {
    if (hooks.resolve) resolveHooks.push(hooks.resolve);
    if (hooks.load) loadHooks.push(hooks.load);
    return {
      deregister() {
        for (const [list, h] of [[resolveHooks, hooks.resolve], [loadHooks, hooks.load]]) {
          const i = h ? list.indexOf(h) : -1;
          if (i !== -1) list.splice(i, 1);
        }
      },
    };
  };
  defineBuiltin('module', () => Module);
  Module.builtinModules = [...builtinFactories.keys()].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
