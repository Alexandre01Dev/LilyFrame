  // ---- Cache storage (w3c.github.io/ServiceWorker/#cache-objects): `caches` and its Cache objects, for a page that
  // keeps responses of its own (Discord's libdiscore opens one at start). The caches live in this world's memory, per
  // name, for as long as the page: none is written to disk, so a page finds them empty after a reload, as after a
  // browser clears its storage. An opaque origin's page gets none (09-host.js refuses `caches` for it). ----

  const cacheEntries = new WeakMap();
  function cacheListOf(cache) {
    const list = cacheEntries.get(cache);
    if (list === undefined) throw new TypeError('Illegal invocation');
    return list;
  }
  // A request as the cache compares it: its URL without the fragment, its method, the URL without the query too.
  function cacheRequestOf(input) {
    const request = input instanceof Request ? input : new Request(String(input));
    const url = new URL(request.url);
    url.hash = '';
    const noQuery = new URL(url.href);
    noQuery.search = '';
    return { request, url: url.href, noQuery: noQuery.href, method: request.method };
  }
  function cacheMatches(entry, query, options) {
    if (!(options && options.ignoreMethod) && query.method !== 'GET' && query.method !== 'HEAD') return false;
    return options && options.ignoreSearch ? entry.noQuery === query.noQuery : entry.url === query.url;
  }
  // A stored response given out again: a new Response each time (its body read as often as it is asked for).
  function cacheResponseOf(entry) {
    const r = new Response(entry.bytes === null ? null : entry.bytes.slice(0), { status: 200, headers: entry.headers });
    Object.assign(responseState.get(r), { status: entry.status, statusText: entry.statusText, url: entry.responseURL, type: entry.type, redirected: entry.redirected });
    return r;
  }
  function cacheRequestCopy(entry) {
    return new Request(entry.url, { method: entry.method, headers: entry.requestHeaders });
  }

  class Cache {
    constructor() { throw new TypeError('Illegal constructor'); }
    async match(request, options = {}) {
      const list = cacheListOf(this);
      const query = cacheRequestOf(request);
      const found = list.find((e) => cacheMatches(e, query, options));
      return found ? cacheResponseOf(found) : undefined;
    }
    async matchAll(request, options = {}) {
      const list = cacheListOf(this);
      if (request === undefined) return list.map(cacheResponseOf);
      const query = cacheRequestOf(request);
      return list.filter((e) => cacheMatches(e, query, options)).map(cacheResponseOf);
    }
    async add(request) { return this.addAll([request]); }
    async addAll(requests) {
      cacheListOf(this);
      const responses = await Promise.all(Array.from(requests, async (input) => {
        const request = input instanceof Request ? input : new Request(String(input));
        if (!/^https?:$/.test(new URL(request.url).protocol) || request.method !== 'GET') throw new TypeError('Add/AddAll only supports the GET request method over HTTP(S).');
        const response = await fetch(request);
        if (!response.ok) throw new TypeError(`Request failed with status ${response.status}.`);
        return [request, response];
      }));
      for (const [request, response] of responses) await this.put(request, response);
    }
    async put(request, response) {
      const list = cacheListOf(this);
      const query = cacheRequestOf(request);
      if (!/^https?:$/.test(new URL(query.url).protocol)) throw new TypeError(`Request scheme '${new URL(query.url).protocol.slice(0, -1)}' is unsupported`);
      if (query.method !== 'GET') throw new TypeError("Request method '" + query.method + "' is unsupported");
      if (!(response instanceof Response)) throw new TypeError("Failed to execute 'put' on 'Cache': parameter 2 is not of type 'Response'.");
      if (response.status === 206) throw new TypeError('Partial response (status code 206) is unsupported');
      if (response.bodyUsed) throw new TypeError('Response body is already used');
      const bytes = response.body === null && response.status !== 200 ? null : new Uint8Array(await response.arrayBuffer());
      const entry = {
        url: query.url, noQuery: query.noQuery, method: 'GET', requestHeaders: [...query.request.headers],
        status: response.status, statusText: response.statusText, headers: [...response.headers], type: response.type,
        responseURL: response.url, redirected: response.redirected, bytes,
      };
      const at = list.findIndex((e) => cacheMatches(e, query, {}));
      if (at >= 0) list.splice(at, 1);
      list.push(entry);
    }
    async delete(request, options = {}) {
      const list = cacheListOf(this);
      const query = cacheRequestOf(request);
      let removed = false;
      for (let i = list.length - 1; i >= 0; i--) {
        if (cacheMatches(list[i], query, options)) { list.splice(i, 1); removed = true; }
      }
      return removed;
    }
    async keys(request, options = {}) {
      const list = cacheListOf(this);
      if (request === undefined) return list.map(cacheRequestCopy);
      const query = cacheRequestOf(request);
      return list.filter((e) => cacheMatches(e, query, options)).map(cacheRequestCopy);
    }
  }
  Object.defineProperty(Cache.prototype, Symbol.toStringTag, { value: 'Cache', configurable: true });

  const cacheStorageNames = new WeakMap();
  function cacheNamesOf(storage) {
    const names = cacheStorageNames.get(storage);
    if (names === undefined) throw new TypeError('Illegal invocation');
    return names;
  }
  class CacheStorage {
    constructor() { throw new TypeError('Illegal constructor'); }
    async open(name) {
      const names = cacheNamesOf(this);
      const key = String(name);
      let cache = names.get(key);
      if (cache === undefined) {
        cache = Object.create(Cache.prototype);
        cacheEntries.set(cache, []);
        names.set(key, cache);
      }
      return cache;
    }
    async has(name) { return cacheNamesOf(this).has(String(name)); }
    async delete(name) { return cacheNamesOf(this).delete(String(name)); }
    async keys() { return [...cacheNamesOf(this).keys()]; }
    async match(request, options = {}) {
      const names = cacheNamesOf(this);
      if (options && options.cacheName !== undefined) {
        const cache = names.get(String(options.cacheName));
        return cache === undefined ? undefined : cache.match(request, options);
      }
      for (const cache of names.values()) {
        const found = await cache.match(request, options);
        if (found !== undefined) return found;
      }
      return undefined;
    }
  }
  Object.defineProperty(CacheStorage.prototype, Symbol.toStringTag, { value: 'CacheStorage', configurable: true });

  {
    let storage = null;
    const cachesOf = () => {
      if (storage === null) {
        storage = Object.create(CacheStorage.prototype);
        cacheStorageNames.set(storage, new Map());
      }
      return storage;
    };
    for (const [name, value] of [['Cache', Cache], ['CacheStorage', CacheStorage]]) {
      Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false });
    }
    Object.defineProperty(G, 'caches', { get: cachesOf, configurable: true, enumerable: true });
  }
