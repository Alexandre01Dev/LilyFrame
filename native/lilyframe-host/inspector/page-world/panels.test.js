// The page-world helpers (panels.js) under Node, with a page's APIs made up around them: fetch, XMLHttpRequest,
// WebSocket, storage and cookies. Run by inspect_panels_tests.rs (`node panels.test.js`); prints "panels.js: all
// passed" and exits 0 when everything holds.
'use strict';
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

// ---- The page, made up.

const cookies = new Map();
globalThis.document = {
  baseURI: 'file:///site/index.html',
  get cookie() { return [...cookies].map(([k, v]) => (k ? k + '=' + v : v)).join('; '); },
  set cookie(text) {
    const [pair, ...attributes] = String(text).split(';');
    const eq = pair.indexOf('=');
    const name = (eq < 0 ? '' : pair.slice(0, eq)).trim();
    const value = (eq < 0 ? pair : pair.slice(eq + 1)).trim();
    if (attributes.some((a) => /^\s*max-age\s*=\s*0\s*$/i.test(a))) cookies.delete(name);
    else cookies.set(name, value);
  },
};

class FakeStorage {
  constructor() { this.map = new Map(); }
  get length() { return this.map.size; }
  key(i) { return [...this.map.keys()][i] ?? null; }
  getItem(k) { return this.map.has(String(k)) ? this.map.get(String(k)) : null; }
  setItem(k, v) { this.map.set(String(k), String(v)); }
  removeItem(k) { this.map.delete(String(k)); }
  clear() { this.map.clear(); }
}
globalThis.localStorage = new FakeStorage();
globalThis.sessionStorage = new FakeStorage();
delete globalThis.indexedDB;

const served = {
  'file:///site/data.json': { status: 200, type: 'application/json', body: '{"a":1}' },
  'file:///site/logo.png': { status: 200, type: 'image/png', bytes: [137, 80, 78, 71] },
};
const absolute = (u) => new URL(String(u), document.baseURI).href;

globalThis.fetch = async function (input) {
  const s = served[absolute(typeof input === 'string' ? input : input.url)];
  if (!s) throw new TypeError('Failed to fetch');
  return new Response(s.bytes ? new Uint8Array(s.bytes) : s.body, { status: s.status, headers: { 'content-type': s.type } });
};

class FakeXHR extends EventTarget {
  constructor() { super(); this.responseType = ''; this.status = 0; this.statusText = ''; this.responseURL = ''; }
  open(method, url) { this.url = url; }
  setRequestHeader() {}
  send() {
    const s = served[absolute(this.url)];
    queueMicrotask(() => {
      if (!s) {
        this.dispatchEvent(new Event('error'));
      } else {
        Object.assign(this, { status: s.status, statusText: 'OK', responseText: s.body, type: s.type });
        this.dispatchEvent(new Event('load'));
      }
      this.dispatchEvent(new Event('loadend'));
    });
  }
  getAllResponseHeaders() { return this.type ? 'content-type: ' + this.type + '\r\n' : ''; }
  getResponseHeader(name) { return name.toLowerCase() === 'content-type' ? this.type || null : null; }
}
globalThis.XMLHttpRequest = FakeXHR;

class FakeSocket extends EventTarget {
  constructor(url) {
    super();
    this.url = url;
    this.protocol = '';
    queueMicrotask(() => this.dispatchEvent(new Event('open')));
  }
  send(data) { queueMicrotask(() => this.dispatchEvent(new MessageEvent('message', { data: 'echo:' + data }))); }
  close() {
    queueMicrotask(() => {
      const e = new Event('close');
      Object.assign(e, { code: 1000, reason: 'bye' });
      this.dispatchEvent(e);
    });
  }
}
FakeSocket.OPEN = 1;
globalThis.WebSocket = FakeSocket;

// ---- The helpers, installed twice (the second time changes nothing).

const source = fs.readFileSync(path.join(__dirname, 'panels.js'), 'utf8');
vm.runInThisContext(source, { filename: 'lilyframe-inspector-panels.js' });
const wrapped = globalThis.fetch;
vm.runInThisContext(source, { filename: 'lilyframe-inspector-panels.js' });
assert.strictEqual(globalThis.fetch, wrapped, 'installed once');

const net = (m) => JSON.parse(globalThis.__lilyInspectNet(JSON.stringify(m)));
const app = (m) => JSON.parse(globalThis.__lilyInspectApp(JSON.stringify(m)));
const tick = () => new Promise((resolve) => setTimeout(resolve, 5));

// A seeded generator, for the random messages at the end.
function random(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

(async () => {
  // fetch: what was asked and answered, the page's own reading of the body untouched.
  const res = await fetch('data.json', { method: 'post', headers: { 'X-Test': '1' }, body: 'q=1' });
  assert.strictEqual(await res.text(), '{"a":1}', 'the page reads its body all the same');
  await fetch('missing.json').catch(() => {});
  const png = await fetch('logo.png');
  await png.arrayBuffer();
  await tick();
  let d = net({ op: 'drain' });
  assert.ok(d.ok && d.recording);
  const [a, b, c] = d.records;
  assert.strictEqual(d.records.length, 3);
  assert.deepStrictEqual([a.kind, a.method, a.url, a.status, a.mime, a.state, a.size], ['fetch', 'POST', 'file:///site/data.json', 200, 'application/json', 'done', 7]);
  assert.deepStrictEqual(a.requestHeaders, [['X-Test', '1']]);
  assert.strictEqual(a.requestBody, 'q=1');
  assert.deepStrictEqual(a.responseHeaders, [['content-type', 'application/json']]);
  assert.ok(a.end >= a.start && a.start > 0);
  assert.ok(a.initiator.includes('panels.test.js'), 'the initiator is the page’s line: ' + a.initiator);
  assert.deepStrictEqual([b.state, b.url], ['failed', 'file:///site/missing.json']);
  assert.ok(b.error.includes('Failed to fetch'), b.error);
  assert.strictEqual(net({ op: 'body', id: a.id }).text, '{"a":1}');
  assert.strictEqual(net({ op: 'body', id: c.id }).base64, Buffer.from([137, 80, 78, 71]).toString('base64'));
  assert.strictEqual(net({ op: 'drain' }).records.length, 0, 'nothing changed since');

  // XMLHttpRequest.
  const x = new XMLHttpRequest();
  x.open('get', 'data.json');
  x.setRequestHeader('Accept', 'application/json');
  x.send();
  const bad = new XMLHttpRequest();
  bad.open('GET', 'nope');
  bad.send();
  await tick();
  d = net({ op: 'drain' });
  const [xr, br] = d.records;
  assert.deepStrictEqual([xr.kind, xr.method, xr.status, xr.mime, xr.size, xr.state], ['xhr', 'GET', 200, 'application/json', 7, 'done']);
  assert.deepStrictEqual(xr.requestHeaders, [['Accept', 'application/json']]);
  assert.strictEqual(net({ op: 'body', id: xr.id }).text, '{"a":1}');
  assert.deepStrictEqual([br.state, br.error], ['failed', 'net::ERR_FAILED']);

  // WebSocket: its messages, both ways; a subclass is still one.
  const ws = new WebSocket('ws://localhost/echo');
  assert.ok(ws instanceof WebSocket && ws instanceof FakeSocket);
  await tick();
  ws.send('hi');
  await tick();
  ws.close();
  await tick();
  class Mine extends WebSocket {}
  const mine = new Mine('ws://localhost/mine');
  assert.ok(mine instanceof Mine, 'a subclass keeps its prototype');
  assert.throws(() => WebSocket('ws://x'), TypeError);
  await tick();
  d = net({ op: 'drain' });
  const sock = d.records.find((r) => r.url === 'ws://localhost/echo');
  assert.deepStrictEqual([sock.kind, sock.state, sock.status, sock.frameCount, sock.closeCode], ['websocket', 'closed', 101, 2, 1000]);
  assert.deepStrictEqual(net({ op: 'body', id: sock.id }).frames.map((f) => [f.dir, f.text, f.size]), [['out', 'hi', 2], ['in', 'echo:hi', 7]]);
  assert.ok(d.records.some((r) => r.url === 'ws://localhost/mine'));

  // Not recording: nothing new; recording again.
  assert.strictEqual(net({ op: 'record', on: false }).recording, false);
  await fetch('data.json');
  await tick();
  assert.strictEqual(net({ op: 'drain' }).records.length, 0);
  net({ op: 'record', on: true });

  // Cleared: the bodies go too.
  assert.ok(net({ op: 'clear' }).ok);
  const gone = net({ op: 'body', id: a.id });
  assert.ok(!gone.ok && gone.error.includes('no longer keeps'), gone.error);

  // Local and session storage: listed, set, renamed, removed, cleared.
  localStorage.setItem('theme', 'dark');
  assert.deepStrictEqual(app({ op: 'list', kind: 'local' }).items, [{ key: 'theme', value: 'dark', size: 4 }]);
  app({ op: 'set', kind: 'local', key: 'lang', value: 'fr' });
  assert.strictEqual(localStorage.getItem('lang'), 'fr');
  app({ op: 'set', kind: 'local', key: 'mode', value: 'dark', old: 'theme' });
  assert.deepStrictEqual([localStorage.getItem('theme'), localStorage.getItem('mode')], [null, 'dark']);
  app({ op: 'remove', kind: 'local', key: 'lang' });
  assert.strictEqual(localStorage.length, 1);
  app({ op: 'clear', kind: 'local' });
  assert.strictEqual(localStorage.length, 0);
  app({ op: 'set', kind: 'session', key: 'k', value: 'x'.repeat(70000) });
  const long = app({ op: 'list', kind: 'session' }).items[0];
  assert.deepStrictEqual([long.truncated, long.size, long.value.length], [true, 70000, 65536]);

  // Cookies.
  app({ op: 'set', kind: 'cookies', key: 'sid', value: '42' });
  app({ op: 'set', kind: 'cookies', key: 'b', value: '2' });
  assert.strictEqual(document.cookie, 'sid=42; b=2');
  assert.deepStrictEqual(app({ op: 'list', kind: 'cookies' }).items.map((i) => [i.key, i.value]), [['sid', '42'], ['b', '2']]);
  app({ op: 'remove', kind: 'cookies', key: 'sid' });
  assert.strictEqual(document.cookie, 'b=2');
  const usage = app({ op: 'usage' }).usage;
  assert.deepStrictEqual([usage.local.count, usage.session.count, usage.cookies.count], [0, 1, 1]);
  app({ op: 'clear', kind: 'cookies' });
  assert.strictEqual(document.cookie, '');

  // IndexedDB, where the page has none: its ticket says so.
  const ticket = app({ op: 'idb', action: 'list' }).ticket;
  await tick();
  const result = app({ op: 'idbResult', ticket });
  assert.ok(result.done && result.error.includes('no IndexedDB'), JSON.stringify(result));
  assert.ok(!app({ op: 'idbResult', ticket }).ok, 'a ticket is answered once done');

  // IndexedDB, made up just enough for a store's entries: each comes as its preview's text and, when it is an object
  // JSON can carry, as the tree the panel opens (a date as its text, a set as a list, six levels at most, none when
  // too long to send).
  const records = [
    [1, { id: 1, when: new Date(Date.UTC(2026, 10, 30)), tags: new Set(['green']), deep: { a: { b: { c: { d: { e: { f: 1 } } } } } } }],
    [2, 'a plain string'],
    [3, { id: 3, big: 'x'.repeat(30000) }],
  ];
  const later = (r, result) => { setTimeout(() => { r.result = result; r.onsuccess(); }); return r; };
  const store = {
    keyPath: 'id',
    count: () => later({}, records.length),
    openCursor() {
      const r = {};
      let i = 0;
      const cursor = {
        get key() { return records[i][0]; },
        get primaryKey() { return records[i][0]; },
        get value() { return records[i][1]; },
        continue() { i++; later(r, i < records.length ? cursor : null); },
        advance(n) { i += n; later(r, i < records.length ? cursor : null); },
      };
      return later(r, cursor);
    },
  };
  globalThis.indexedDB = {
    open: () => later({}, { objectStoreNames: ['frogs'], transaction: () => ({ objectStore: () => store }), close() {} }),
  };
  const entriesTicket = app({ op: 'idb', action: 'entries', db: 'pond', store: 'frogs', offset: 0, limit: 50 }).ticket;
  let entries;
  for (let i = 0; i < 100 && !(entries = app({ op: 'idbResult', ticket: entriesTicket })).done; i++) await tick();
  assert.ok(entries.done && !entries.error, JSON.stringify(entries));
  const rows = entries.value.rows;
  assert.deepStrictEqual([entries.value.total, entries.value.keyPath, rows.length], [3, 'id', 3]);
  assert.deepStrictEqual(rows[0].primaryKey, { n: 1 });
  assert.strictEqual(rows[0].tree.when, '2026-11-30T00:00:00.000Z');
  assert.deepStrictEqual(rows[0].tree.tags, ['green']);
  assert.strictEqual(rows[0].tree.deep.a.b.c.d.e, '{…}');
  assert.ok(rows[0].value.startsWith('{id: 1, when: 2026-11-30T00:00:00.000Z'), rows[0].value);
  assert.strictEqual(rows[1].tree, undefined);
  assert.strictEqual(rows[1].value, '"a plain string"');
  assert.strictEqual(rows[2].tree, undefined, 'a value too long to send has no tree');
  assert.ok(rows[2].value.length <= 2001 && rows[2].value.startsWith('{id: 3, big: "xxx'), rows[2].value.slice(0, 40));
  delete globalThis.indexedDB;

  // What is not understood is said, never thrown.
  assert.ok(!net({ op: 'nope' }).ok);
  assert.ok(!app({ op: 'list', kind: 'disk' }).ok);
  const next = random(20261130);
  const pieces = ['{', '}', '"op"', ':', '"drain"', '"list"', '"body"', '"kind"', '"local"', 'null', '1', ',', '[', ']', '"id"', '"r1"', 'x', '"'];
  for (let i = 0; i < 2000; i++) {
    let text = '';
    const length = Math.floor(next() * 12);
    for (let j = 0; j < length; j++) text += pieces[Math.floor(next() * pieces.length)];
    for (const f of [globalThis.__lilyInspectNet, globalThis.__lilyInspectApp]) {
      const answer = JSON.parse(f(text));
      assert.strictEqual(typeof answer.ok, 'boolean', text);
    }
  }

  console.log('panels.js: all passed');
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
