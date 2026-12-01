//! IndexedDB through the bridge, as pages use it (no host code: the host only declares the storage capability):
//! IndexedDB 3's behaviours (cases after the web-platform-tests' IndexedDB directory, named after its files),
//! persistence, an interrupted write, the quota, and the security tests (origins, names aimed at the disk, damaged
//! files, two processes, hostile values).

use super::*;
use std::collections::HashMap;
use std::ffi::CString;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Host {
    console: Vec<String>,
    /// what `script.load` answers (iframes' pages, workers' scripts)
    files: HashMap<String, String>,
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let state = unsafe { &mut *(user as *mut Host) };
    let op = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(op as *const u8, op_length)) }.into_owned();
    let arg = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(arg as *const u8, arg_length)) }.into_owned();
    let answer = match op.as_str() {
        "console" => {
            state.console.push(arg);
            None
        }
        "script.load" => state.files.get(&arg).cloned(),
        _ => None,
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

/// A page with the DOM, its storage capability declared as a host would.
struct Page {
    js: *mut Lfjs,
    host: Box<Host>,
    clock: f64,
}

const HARNESS: &str = r#"
globalThis.__fails = []; globalThis.__done = false; globalThis.__out = '';
globalThis.eq = (a, b, label) => { const x = JSON.stringify(a), y = JSON.stringify(b); if (x !== y) __fails.push(label + ': ' + x + ' !== ' + y); };
globalThis.ok = (c, label) => { if (!c) __fails.push(label); };
globalThis.throwsName = (fn, name, label) => { try { fn(); __fails.push(label + ': did not throw ' + name); } catch (e) { if (!e || e.name !== name) __fails.push(label + ': threw ' + (e && e.name) + ' (' + (e && e.message) + ') not ' + name); } };
globalThis.rejectsName = async (p, name, label) => { try { await p; __fails.push(label + ': did not reject'); } catch (e) { if (!e || e.name !== name) __fails.push(label + ': rejected ' + (e && e.name) + ' (' + (e && e.message) + ') not ' + name); } };
globalThis.req = (r) => new Promise((res, rej) => { r.addEventListener('success', () => res(r.result)); r.addEventListener('error', (e) => { e.preventDefault(); rej(r.error); }); });
globalThis.done = (tx) => new Promise((res, rej) => { tx.addEventListener('complete', () => res('complete')); tx.addEventListener('abort', () => rej(tx.error || new DOMException('aborted', 'AbortError'))); });
globalThis.openDb = (name, version, upgrade) => new Promise((res, rej) => {
  const r = version === undefined ? indexedDB.open(name) : indexedDB.open(name, version);
  r.onupgradeneeded = (e) => { if (upgrade) upgrade(r.result, r.transaction, e); };
  r.onsuccess = () => res(r.result);
  r.onerror = (e) => { e.preventDefault(); rej(r.error); };
});
globalThis.deleteDb = (name) => req(indexedDB.deleteDatabase(name));
globalThis.tick = () => new Promise((r) => setTimeout(r, 0));
globalThis.main = (fn) => setTimeout(() => { Promise.resolve().then(fn).then((v) => { __out = JSON.stringify(v === undefined ? __fails : v); __done = true; },
  (e) => { __out = JSON.stringify(['FAIL ' + (e && e.name) + ': ' + (e && e.message) + ' ' + (e && e.stack)].concat(__fails)); __done = true; }); }, 0);
"#;

impl Page {
    fn new(storage: Option<&str>, href: &str) -> Page {
        Page::with(storage, href, "<!doctype html><title>t</title><body></body>", HashMap::new())
    }

    fn with(storage: Option<&str>, href: &str, html: &str, files: HashMap<String, String>) -> Page {
        // as a host declares it (caps.rs): the storage capability among the others
        Page::declared(storage.map(|s| format!(r#"{{"storage":{s}}}"#)).as_deref(), href, html, files)
    }

    /// A page whose host declared `caps` (JSON or manifest lines) before loading it (after, it is too late: caps.rs).
    fn declared(caps: Option<&str>, href: &str, html: &str, files: HashMap<String, String>) -> Page {
        let mut host = Box::new(Host { files, ..Default::default() });
        let user = (&mut *host) as *mut Host as *mut c_void;
        let js = unsafe { lfjs_new(Some(self::host), user, 256 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { lfjs_set_budget(js, 20_000) };
        if let Some(caps) = caps {
            assert_eq!(unsafe { lfjs_set_capabilities(js, caps.as_ptr().cast(), caps.len()) }, 0, "{caps}");
        }
        let mut page = Page { js, host, clock: 0.0 };
        let load = format!(r#"{{"href":{},"html":{},"frameScripts":true}}"#, json_str(href), json_str(html));
        page.call("__lily_load", &load);
        page.call("__lily_run", "");
        page.eval(HARNESS);
        page
    }

    fn call(&mut self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        let mut a = arg.as_bytes().to_vec();
        a.push(0);
        let status = unsafe { lfjs_call(self.js, name.as_ptr(), a.as_ptr().cast(), arg.len()) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn eval(&mut self, code: &str) -> String {
        let mut c = code.as_bytes().to_vec();
        c.push(0);
        let status = unsafe { lfjs_eval(self.js, c.as_ptr().cast(), code.len(), c"idb-test.js".as_ptr(), 0) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn text(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)) }.into_owned()
    }

    fn error(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { lfjs_error(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)) }.into_owned()
    }

    /// Runs an async body (`main(async () => { ... })`) on the event loop until it settles: what it returned (the
    /// failed checks by default), as JSON.
    fn run(&mut self, body: &str) -> String {
        self.eval("__done = false; __out = ''; __fails = [];");
        self.eval(&format!("main(async () => {{\n{body}\n}});"));
        self.settle()
    }

    fn settle(&mut self) -> String {
        for i in 0..200_000 {
            // (A worker runs on a thread of its own: real time passes now and then.)
            if i % 8 == 7 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let next = self.call("__lily_pump", &self.clock.to_string());
            if self.eval("__done") == "true" {
                return self.eval("__out");
            }
            let due: f64 = next.trim().parse().unwrap_or(self.clock + 1.0);
            self.clock = due.max(self.clock + 0.5);
        }
        panic!("the test did not settle; console: {:?}", self.host.console);
    }

    /// Runs a body that returns the failed checks, and asserts there are none.
    fn check(&mut self, body: &str) {
        let out = self.run(body);
        assert_eq!(out, "[]", "console: {:?}", self.host.console);
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.js) };
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A folder of its own for a test (removed at the end).
struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!("lfidb-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn storage(&self, quota: u64) -> String {
        format!(r#"{{"dir":{},"quota":{quota}}}"#, json_str(&self.0.to_string_lossy()))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn memory(quota: u64) -> String {
    format!(r#"{{"memory":true,"quota":{quota}}}"#)
}

/// Every file under a folder (relative paths, sorted).
fn files_under(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

// ---- IndexedDB 3's behaviours. ----

#[test]
fn idbfactory_open_upgrade_success_and_versions() {
    let mut p = Page::new(Some(&memory(1 << 20)), "https://open.example/");
    p.check(
        r#"
        // idbfactory_open: upgradeneeded then success, versions, the transaction during the upgrade
        const events = [];
        const db = await new Promise((res, rej) => {
          const r = indexedDB.open('db1', 3);
          eq(r.readyState, 'pending', 'pending at first');
          throwsName(() => r.result, 'InvalidStateError', 'result before done');
          r.onupgradeneeded = (e) => {
            events.push('upgradeneeded ' + e.oldVersion + ' ' + e.newVersion);
            ok(e instanceof IDBVersionChangeEvent, 'an IDBVersionChangeEvent');
            eq(r.transaction.mode, 'versionchange', 'upgrade mode');
            eq(r.result.version, 3, 'the connection has the new version during upgrade');
            r.result.createObjectStore('s');
          };
          r.onsuccess = () => { events.push('success'); eq(r.transaction, null, 'no transaction after'); res(r.result); };
          r.onerror = () => rej(r.error);
        });
        eq(events, ['upgradeneeded 0 3', 'success'], 'event order');
        eq(db.name, 'db1', 'name');
        eq(db.version, 3, 'version');
        eq([...db.objectStoreNames], ['s'], 'store names');
        db.close();
        // opening with no version: the current one, no upgrade
        const again = await openDb('db1', undefined, () => __fails.push('no upgrade expected'));
        eq(again.version, 3, 'current version');
        again.close();
        // a lower version: VersionError
        await rejectsName(openDb('db1', 2), 'VersionError', 'lower version');
        // version 0 and invalid versions: TypeError at once
        throwsName(() => indexedDB.open('db1', 0), 'TypeError', 'version 0');
        throwsName(() => indexedDB.open('db1', -1), 'TypeError', 'version -1');
        throwsName(() => indexedDB.open('db1', NaN), 'TypeError', 'version NaN');
        // a new database without a version: 1
        const fresh = await openDb('db2', undefined, (db, tx, e) => eq([e.oldVersion, e.newVersion], [0, 1], 'default version 1'));
        eq(fresh.version, 1, 'fresh version');
        fresh.close();
        const list = await indexedDB.databases();
        eq(list.map((d) => d.name + '@' + d.version), ['db1@3', 'db2@1'], 'databases()');
        // deleteDatabase: success with oldVersion, newVersion null
        const d = await new Promise((res) => { const r = indexedDB.deleteDatabase('db2'); r.onsuccess = (e) => res([e.oldVersion, e.newVersion, r.result]); });
        eq(d, [1, null, null], 'deleteDatabase event');
        eq((await indexedDB.databases()).map((x) => x.name), ['db1'], 'deleted');
        const none = await new Promise((res) => { const r = indexedDB.deleteDatabase('never'); r.onsuccess = (e) => res(e.oldVersion); });
        eq(none, 0, 'deleting a database that does not exist');
        "#,
    );
}

#[test]
fn idbobjectstore_put_add_get_delete_count_clear_and_keys() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://store.example/");
    p.check(
        r#"
        const db = await openDb('d', 1, (db) => {
          db.createObjectStore('out');
          const inl = db.createObjectStore('inline', { keyPath: 'id' });
          eq(inl.keyPath, 'id', 'keyPath');
          eq(inl.autoIncrement, false, 'autoIncrement');
          const auto = db.createObjectStore('auto', { autoIncrement: true });
          db.createObjectStore('autoInline', { keyPath: 'a.b', autoIncrement: true });
          db.createObjectStore('compound', { keyPath: ['x', 'y'] });
          throwsName(() => db.createObjectStore('out'), 'ConstraintError', 'duplicate store');
          throwsName(() => db.createObjectStore('bad', { keyPath: 'not valid' }), 'SyntaxError', 'bad key path');
          throwsName(() => db.createObjectStore('bad2', { keyPath: '', autoIncrement: true }), 'InvalidAccessError', 'empty key path + autoIncrement');
          throwsName(() => db.createObjectStore('bad3', { keyPath: ['a'], autoIncrement: true }), 'InvalidAccessError', 'array key path + autoIncrement');
        });
        let tx = db.transaction(['out', 'inline', 'auto', 'autoInline', 'compound'], 'readwrite');
        const out = tx.objectStore('out'), inl = tx.objectStore('inline'), auto = tx.objectStore('auto');
        ok(tx.objectStore('out') === out, 'same IDBObjectStore object');
        eq(await req(out.put('one', 1)), 1, 'put returns the key');
        eq(await req(out.add({ v: 2 }, 'two')), 'two', 'add string key');
        await rejectsName(req(out.add('again', 1)), 'ConstraintError', 'add over an existing key');
        throwsName(() => out.put('x'), 'DataError', 'out-of-line without key');
        throwsName(() => inl.put({ id: 1 }, 1), 'DataError', 'in-line with key');
        throwsName(() => inl.put({ noid: 1 }), 'DataError', 'in-line key missing');
        throwsName(() => inl.put({ id: {} }), 'DataError', 'in-line key invalid');
        throwsName(() => out.put('x', {}), 'DataError', 'invalid key');
        throwsName(() => out.put('x', NaN), 'DataError', 'NaN key');
        eq(await req(inl.put({ id: 5, n: 'five' })), 5, 'in-line put');
        eq(await req(auto.add('a')), 1, 'generated 1');
        eq(await req(auto.add('b')), 2, 'generated 2');
        eq(await req(auto.put('c', 10)), 10, 'explicit 10');
        eq(await req(auto.add('d')), 11, 'generator after 10');
        eq(await req(auto.put('e', 3.5)), 3.5, 'explicit 3.5 does not move it');
        eq(await req(auto.add('f')), 12, 'still 12');
        const ai = tx.objectStore('autoInline');
        const k = await req(ai.add({ v: 1 }));
        eq(k, 1, 'injected key');
        eq(await req(ai.get(1)), { v: 1, a: { b: 1 } }, 'the key injected into the value');
        throwsName(() => ai.add({ a: 5 }), 'DataError', 'cannot inject into a number');
        eq(await req(tx.objectStore('compound').put({ x: 1, y: 'b' })), [1, 'b'], 'compound key');
        eq(await req(out.get(1)), 'one', 'get');
        eq(await req(out.get(99)), undefined, 'get missing');
        eq(await req(out.getKey(IDBKeyRange.lowerBound(1, true))), 'two', 'getKey on a range');
        eq(await req(out.count()), 2, 'count');
        eq(await req(auto.count(IDBKeyRange.bound(2, 11))), 4, 'count range');
        eq(await req(auto.getAll()), ['a', 'b', 'e', 'c', 'd', 'f'], 'getAll in key order');
        eq(await req(auto.getAll(null, 2)), ['a', 'b'], 'getAll with count');
        eq(await req(auto.getAllKeys(IDBKeyRange.upperBound(10, true))), [1, 2, 3.5], 'getAllKeys');
        eq(await req(auto.delete(IDBKeyRange.bound(2, 10))), undefined, 'delete range');
        eq(await req(auto.getAllKeys()), [1, 11, 12], 'after delete range');
        throwsName(() => out.delete(), 'TypeError', 'delete needs an argument');
        throwsName(() => out.get(null), 'DataError', 'get(null)');
        await req(out.clear());
        eq(await req(out.count()), 0, 'cleared');
        await done(tx);
        // readonly
        tx = db.transaction('out');
        eq(tx.mode, 'readonly', 'default mode');
        eq(tx.durability, 'default', 'default durability');
        throwsName(() => tx.objectStore('out').put(1, 1), 'ReadOnlyError', 'put in readonly');
        throwsName(() => tx.objectStore('nope'), 'NotFoundError', 'unknown store');
        throwsName(() => db.transaction('nope'), 'NotFoundError', 'unknown store in scope');
        throwsName(() => db.transaction([]), 'InvalidAccessError', 'empty scope');
        throwsName(() => db.transaction('out', 'versionchange'), 'TypeError', 'bad mode');
        eq(db.transaction('out', 'readwrite', { durability: 'strict' }).durability, 'strict', 'durability');
        await done(tx);
        db.close();
        throwsName(() => db.transaction('out'), 'InvalidStateError', 'closed connection');
        "#,
    );
}

#[test]
fn key_comparison_ranges_and_values() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://keys.example/");
    p.check(
        r#"
        // idbfactory_cmp: number < date < string < binary < array
        const keys = [-Infinity, -1, 0, 1e-300, 1, Infinity, new Date(-5), new Date(0), '', '\u0000', 'A', 'a', 'ab', '\uD800', '\uE000', '\uFFFF',
          new ArrayBuffer(0), new Uint8Array([0]).buffer, new Uint8Array([255]), [], [1], [1, 2], ['a'], [[]]];
        for (let i = 0; i < keys.length; i++) for (let j = 0; j < keys.length; j++)
          eq(indexedDB.cmp(keys[i], keys[j]), Math.sign(i - j), 'cmp ' + i + ' ' + j);
        eq(indexedDB.cmp(-0, 0), 0, '-0 is 0');
        throwsName(() => indexedDB.cmp(NaN, 1), 'DataError', 'NaN');
        throwsName(() => indexedDB.cmp({}, 1), 'DataError', 'object');
        throwsName(() => indexedDB.cmp(null, 1), 'DataError', 'null');
        throwsName(() => indexedDB.cmp(new Date(NaN), 1), 'DataError', 'invalid date');
        const a = [1]; a.push(a);
        throwsName(() => indexedDB.cmp(a, 1), 'DataError', 'cyclic array');
        const shared = [1];
        throwsName(() => indexedDB.cmp([shared, shared], 1), 'DataError', 'an array met twice (the spec keeps seen)');
        throwsName(() => indexedDB.cmp([1, , 3], 1), 'DataError', 'a hole');
        throwsName(() => indexedDB.cmp(1), 'TypeError', 'one argument');
        // idbkeyrange
        const r = IDBKeyRange.bound(1, 5, true, false);
        eq([r.lower, r.upper, r.lowerOpen, r.upperOpen], [1, 5, true, false], 'bound');
        ok(r.includes(5) && !r.includes(1) && r.includes(3), 'includes');
        eq(IDBKeyRange.only('x').lower, 'x', 'only');
        eq(IDBKeyRange.lowerBound(2).upper, undefined, 'lowerBound');
        eq(IDBKeyRange.upperBound(2, true).upperOpen, true, 'upperBound');
        throwsName(() => IDBKeyRange.bound(5, 1), 'DataError', 'lower > upper');
        throwsName(() => IDBKeyRange.bound(1, 1, true, false), 'DataError', 'empty open range');
        throwsName(() => IDBKeyRange.only({}), 'DataError', 'only invalid');
        throwsName(() => new IDBKeyRange(), 'TypeError', 'no constructor');
        ok(IDBKeyRange.only(new Date(7)).lower instanceof Date, 'date key back as a Date');
        ok(IDBKeyRange.only(new Uint8Array([1, 2])).lower instanceof ArrayBuffer, 'binary key back as an ArrayBuffer');
        eq(Object.prototype.toString.call(IDBKeyRange.only(1)), '[object IDBKeyRange]', 'toStringTag');
        // keys stored and read back in order, of every type
        const db = await openDb('k', 1, (db) => db.createObjectStore('s'));
        const tx = db.transaction('s', 'readwrite');
        const s = tx.objectStore('s');
        const shuffled = keys.slice().reverse();
        for (const k of shuffled) s.put(String(indexedDB.cmp(k, k)), k);
        const back = await req(s.getAllKeys());
        eq(back.length, keys.length, 'all keys');
        for (let i = 0; i < keys.length; i++) eq(indexedDB.cmp(back[i], keys[i]), 0, 'key ' + i + ' in order');
        await done(tx);
        db.close();
        "#,
    );
}

#[test]
fn structured_clone_values_round_trip() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://values.example/");
    p.check(
        r#"
        const db = await openDb('v', 1, (db) => db.createObjectStore('s'));
        const buffer = new ArrayBuffer(8);
        const view1 = new Uint8Array(buffer, 2, 4), view2 = new DataView(buffer);
        view1.set([1, 2, 3, 4]);
        const cyclic = { name: 'c' }; cyclic.self = cyclic;
        const sparse = []; sparse[5] = 'five'; sparse.extra = 'x';
        const values = {
          number: -0, nan: NaN, str: 'lone \uD800 surrogate é', big: 12345678901234567890n, bool: new Boolean(false), numObj: new Number(3),
          strObj: new String('s'), date: new Date(1234), re: /a+b/gi, buffer, view1, view2, f64: new Float64Array([1.5, -2]),
          map: new Map([[1, 'a'], [{ k: 1 }, [2]]]), set: new Set(['x', 1]), blob: new Blob(['hello'], { type: 'text/plain' }),
          file: new File(['abc'], 'a.txt', { type: 'text/x', lastModified: 99 }), err: new RangeError('bad'), cyclic, sparse,
          nested: { a: [1, { b: [2, [3]] }] }, undef: undefined, nul: null, dom: new DOMException('m', 'DataError'),
        };
        let tx = db.transaction('s', 'readwrite');
        tx.objectStore('s').put(values, 'all');
        await done(tx);
        tx = db.transaction('s');
        const v = await req(tx.objectStore('s').get('all'));
        ok(Object.is(v.number, -0), '-0 kept');
        ok(Number.isNaN(v.nan), 'NaN kept');
        eq(v.str, values.str, 'string with a lone surrogate');
        eq(typeof v.big === 'bigint' && v.big === values.big, true, 'bigint');
        ok(v.bool instanceof Boolean && v.bool.valueOf() === false, 'Boolean object');
        ok(v.numObj instanceof Number && +v.numObj === 3, 'Number object');
        ok(v.strObj instanceof String && String(v.strObj) === 's', 'String object');
        ok(v.date instanceof Date && v.date.getTime() === 1234, 'Date');
        ok(v.re instanceof RegExp && v.re.source === 'a+b' && v.re.flags === 'gi', 'RegExp');
        ok(v.view1.buffer === v.buffer && v.view2.buffer === v.buffer, 'views share their buffer');
        eq([...v.view1], [1, 2, 3, 4], 'view contents');
        eq([v.view1.byteOffset, v.view1.length], [2, 4], 'view window');
        ok(v.view2 instanceof DataView && v.view2.getUint8(3) === 2, 'DataView');
        ok(v.f64 instanceof Float64Array && v.f64[1] === -2, 'Float64Array');
        ok(v.map instanceof Map && v.map.get(1) === 'a' && v.map.size === 2, 'Map');
        ok(v.set instanceof Set && v.set.has('x') && v.set.has(1), 'Set');
        ok(v.blob instanceof Blob && v.blob.type === 'text/plain' && v.blob.size === 5, 'Blob');
        eq(await v.blob.text(), 'hello', 'Blob bytes');
        ok(v.file instanceof File && v.file.name === 'a.txt' && v.file.lastModified === 99 && v.file.type === 'text/x', 'File');
        eq(await v.file.text(), 'abc', 'File bytes');
        ok(v.err instanceof RangeError && v.err.message === 'bad', 'Error');
        ok(v.cyclic.self === v.cyclic, 'cycle kept');
        eq(v.sparse.length, 6, 'sparse length');
        ok(!(0 in v.sparse) && v.sparse[5] === 'five' && v.sparse.extra === 'x', 'sparse array and its extra property');
        eq(v.nested, values.nested, 'nested');
        ok('undef' in v && v.undef === undefined && v.nul === null, 'undefined and null');
        ok(v.dom instanceof DOMException && v.dom.name === 'DataError', 'DOMException');
        // a value read twice: two clones
        const w = await req(tx.objectStore('s').get('all'));
        ok(w !== v && w.cyclic !== v.cyclic, 'each read is a new clone');
        db.close();
        "#,
    );
}

#[test]
fn hostile_values_throw_cleanly() {
    let mut p = Page::new(Some(&memory(64 << 20)), "https://hostile.example/");
    p.check(
        r#"
        const db = await openDb('h', 1, (db) => db.createObjectStore('s'));
        const tx = db.transaction('s', 'readwrite');
        const s = tx.objectStore('s');
        // a getter that throws: its own exception, nothing stored
        const boom = { get x() { throw new RangeError('getter'); } };
        throwsName(() => s.put(boom, 1), 'RangeError', 'getter that throws');
        // a getter cannot place a request meanwhile: the transaction is inactive during the clone
        let inner = null;
        s.put({ get x() { try { s.put(1, 2); } catch (e) { inner = e.name; } return 1; } }, 3);
        eq(inner, 'TransactionInactiveError', 'inactive during the clone');
        throwsName(() => s.put(() => 1, 1), 'DataCloneError', 'a function');
        throwsName(() => s.put({ f() {} }, 1), 'DataCloneError', 'a method');
        throwsName(() => s.put(Symbol('x'), 1), 'DataCloneError', 'a symbol');
        throwsName(() => s.put(document.body, 1), 'DataCloneError', 'a DOM node');
        throwsName(() => s.put(new WeakMap(), 1), 'DataCloneError', 'a WeakMap');
        // cycles, and a huge sparse array (its length, not its holes)
        const a = []; a[0] = a;
        await req(s.put(a, 'cycle'));
        const huge = []; huge.length = 4294967295; huge[7] = 'x';
        await req(s.put(huge, 'huge'));
        const back = await req(s.get('huge'));
        eq([back.length, back[7], Object.keys(back).length], [4294967295, 'x', 1], 'huge sparse array');
        const c = await req(s.get('cycle'));
        ok(c[0] === c, 'cycle');
        // deep nesting: an error, not a crash
        let deep = {}; for (let i = 0; i < 100000; i++) deep = { d: deep };
        let deepError = null;
        try { s.put(deep, 'deep'); } catch (e) { deepError = e; }
        ok(deepError !== null, 'a very deep value throws');
        await done(tx);
        db.close();
        "#,
    );
}

#[test]
fn indexes_unique_multientry_and_index_reads() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://index.example/");
    p.check(
        r#"
        const db = await openDb('i', 1, (db, tx) => {
          const s = db.createObjectStore('people', { keyPath: 'id' });
          s.put({ id: 1, name: 'b', tags: ['x', 'y', 'x'], email: 'one@x' });
          s.put({ id: 2, name: 'a', tags: 'z', email: 'two@x' });
          s.put({ id: 3, name: 'b', tags: [], email: 'three@x' });
          s.put({ id: 4, tags: [{}, 'w'], email: 'four@x' });
          const byName = s.createIndex('byName', 'name');
          eq([byName.name, byName.keyPath, byName.unique, byName.multiEntry], ['byName', 'name', false, false], 'index attributes');
          s.createIndex('byTag', 'tags', { multiEntry: true });
          s.createIndex('byEmail', 'email', { unique: true });
          s.createIndex('byBoth', ['name', 'id']);
          throwsName(() => s.createIndex('byName', 'x'), 'ConstraintError', 'duplicate index');
          throwsName(() => s.createIndex('bad', 'a..b'), 'SyntaxError', 'bad key path');
          throwsName(() => s.createIndex('bad', ['a'], { multiEntry: true }), 'InvalidAccessError', 'multiEntry with an array path');
          eq([...s.indexNames], ['byBoth', 'byEmail', 'byName', 'byTag'], 'indexNames sorted');
        });
        const tx = db.transaction('people', 'readwrite');
        const s = tx.objectStore('people');
        const byName = s.index('byName'), byTag = s.index('byTag');
        ok(s.index('byName') === byName, 'same IDBIndex');
        eq(await req(byName.getAllKeys()), [2, 1, 3], 'index order: key then primary key');
        eq(await req(byName.count('b')), 2, 'count in index');
        eq((await req(byName.get('b'))).id, 1, 'get first of a key');
        eq(await req(byName.getKey('a')), 2, 'getKey gives the primary key');
        eq((await req(byName.getAll('b'))).map((x) => x.id), [1, 3], 'getAll in index');
        eq(await req(byTag.getAllKeys()), [4, 1, 1, 2], 'multiEntry: w, x, y, z; the object is skipped');
        eq(await req(byTag.count()), 4, 'multiEntry entries');
        eq(await req(s.index('byBoth').getAllKeys(IDBKeyRange.lowerBound(['b']))), [1, 3], 'compound index');
        await rejectsName(req(s.put({ id: 9, email: 'one@x' })), 'ConstraintError', 'unique index');
        // after the error was prevented, the transaction goes on
        eq(await req(s.put({ id: 1, name: 'c', tags: ['q'], email: 'one@x' })), 1, 'overwrite with the same unique key');
        eq(await req(byName.getAllKeys()), [2, 3, 1], 'index follows the overwrite');
        eq(await req(byTag.getAllKeys('x')), [], 'old multiEntry keys gone');
        await req(s.delete(3));
        eq(await req(byName.getAllKeys()), [2, 1], 'index follows the delete');
        await done(tx);
        db.close();
        // a unique index created over duplicates aborts the upgrade with ConstraintError
        const r = indexedDB.open('i', 2);
        r.onupgradeneeded = () => {
          const s = r.transaction.objectStore('people');
          s.put({ id: 10, name: 'dup' });
          s.put({ id: 11, name: 'dup' });
          r.result.createObjectStore('later');
          s.createIndex('u', 'name', { unique: true });
        };
        const err = await new Promise((res) => { r.onerror = (e) => { e.preventDefault(); res(r.error.name); }; r.onsuccess = () => res('success'); });
        eq(err, 'AbortError', 'the upgrade aborted');
        const again = await openDb('i');
        eq(again.version, 1, 'version reverted');
        eq([...again.objectStoreNames], ['people'], 'store created in the aborted upgrade is gone');
        again.close();
        "#,
    );
}

#[test]
fn cursors_directions_continue_advance_update_delete() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://cursor.example/");
    p.check(
        r#"
        const db = await openDb('c', 1, (db) => {
          const s = db.createObjectStore('s');
          for (const [k, v] of [[1, 'a'], [2, 'b'], [3, 'b'], [4, 'c'], [5, 'c'], [6, 'd']]) s.put({ v }, k);
          s.createIndex('v', 'v');
        });
        const walk = (source, range, dir, keyOnly) => new Promise((res, rej) => {
          const seen = [];
          const r = keyOnly ? source.openKeyCursor(range, dir) : source.openCursor(range, dir);
          r.onsuccess = () => { const c = r.result; if (!c) return res(seen); seen.push(c.key + ':' + c.primaryKey + (keyOnly ? '' : ':' + c.value.v)); c.continue(); };
          r.onerror = () => rej(r.error);
        });
        let tx = db.transaction('s', 'readwrite');
        const s = tx.objectStore('s'), ix = s.index('v');
        eq(await walk(s, null, 'next'), ['1:1:a', '2:2:b', '3:3:b', '4:4:c', '5:5:c', '6:6:d'], 'store next');
        eq(await walk(s, IDBKeyRange.bound(2, 5, false, true), 'prev'), ['4:4:c', '3:3:b', '2:2:b'], 'store prev in a range');
        eq(await walk(ix, null, 'nextunique', true), ['a:1', 'b:2', 'c:4', 'd:6'], 'index nextunique');
        eq(await walk(ix, null, 'prevunique', true), ['d:6', 'c:4', 'b:2', 'a:1'], 'index prevunique: the first of each key');
        eq(await walk(ix, 'c', 'prev'), ['c:5:c', 'c:4:c'], 'index prev of one key');
        throwsName(() => s.openCursor(null, 'sideways'), 'TypeError', 'bad direction');
        // continue(key), advance, continuePrimaryKey
        const steps = await new Promise((res) => {
          const out = [];
          const r = ix.openCursor();
          let n = 0;
          r.onsuccess = () => {
            const c = r.result;
            if (!c) return res(out);
            out.push(c.primaryKey);
            n++;
            if (n === 1) { throwsName(() => c.continue('a'), 'DataError', 'continue to a key not after'); c.continue('c'); }
            else if (n === 2) { throwsName(() => c.continuePrimaryKey('c', 4), 'DataError', 'continuePrimaryKey not after'); c.continuePrimaryKey('c', 5); }
            else if (n === 3) c.advance(1);
            else if (n === 4) { throwsName(() => c.advance(0), 'TypeError', 'advance(0)'); c.continue(); }
            throwsName(() => c.continue(), 'InvalidStateError', 'continue while iterating');
          };
        });
        eq(steps, [1, 4, 5, 6], 'continue(key), continuePrimaryKey, advance');
        await new Promise((res) => {
          const r = s.openCursor();
          r.onsuccess = () => {
            throwsName(() => r.result.continuePrimaryKey(1, 1), 'InvalidAccessError', 'continuePrimaryKey on a store cursor');
            const u = ix.openCursor(null, 'nextunique');
            u.onsuccess = () => { throwsName(() => u.result.continuePrimaryKey('a', 1), 'InvalidAccessError', 'continuePrimaryKey on a unique direction'); res(); };
          };
        });
        // update and delete through a cursor
        await new Promise((res) => {
          const r = s.openCursor();
          r.onsuccess = () => {
            const c = r.result;
            if (!c) return res();
            if (c.key === 2) c.update({ v: 'B' });
            if (c.key === 3) c.delete();
            c.continue();
          };
        });
        eq(await req(s.getAll()), [{ v: 'a' }, { v: 'B' }, { v: 'c' }, { v: 'c' }, { v: 'd' }], 'after update and delete');
        // a key cursor cannot update; the cursor's request is the same object each step
        await new Promise((res) => {
          const r = s.openKeyCursor();
          let first = null;
          r.onsuccess = () => {
            const c = r.result;
            if (!c) return res();
            if (!first) first = c.request;
            ok(c.request === r && first === r, 'the same request');
            ok(!('value' in c), 'no value on a key cursor');
            throwsName(() => c.update(1), 'InvalidStateError', 'key cursor update');
            throwsName(() => c.delete(), 'InvalidStateError', 'key cursor delete');
            c.continue();
          };
        });
        await done(tx);
        db.close();
        "#,
    );
}

#[test]
fn transaction_lifetime_events_commit_and_abort() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://tx.example/");
    p.check(
        r#"
        const db = await openDb('t', 1, (db) => db.createObjectStore('s', { autoIncrement: true }));
        // inactive after its task: TransactionInactiveError
        const tx1 = db.transaction('s', 'readwrite');
        const s1 = tx1.objectStore('s');
        await tick();
        throwsName(() => s1.put(1), 'TransactionInactiveError', 'inactive in another task');
        throwsName(() => tx1.objectStore('s'), 'InvalidStateError', 'objectStore() of a finished transaction');
        // a promise's reaction after a request's success: still active (the microtasks run after each event)
        const tx2 = db.transaction('s', 'readwrite');
        const s2 = tx2.objectStore('s');
        const k1 = await req(s2.add('x'));
        const k2 = await req(s2.add('y'));
        eq([k1, k2], [1, 2], 'chained requests in await');
        eq(await done(tx2), 'complete', 'auto-commit');
        // events: success at the request; error bubbles request -> transaction -> database; complete does not bubble
        const order = [];
        const tx3 = db.transaction('s', 'readwrite');
        db.onerror = (e) => order.push('db error ' + e.target.constructor.name);
        tx3.onerror = (e) => order.push('tx error ' + (e.target === r3));
        tx3.oncomplete = () => order.push('complete');
        db.addEventListener('complete', () => order.push('db complete (wrong)'));
        const r3 = tx3.objectStore('s').add('z', 1);
        r3.onerror = (e) => { order.push('request error ' + r3.error.name); e.preventDefault(); };
        tx3.objectStore('s').add('w', 7).onsuccess = () => order.push('success');
        await new Promise((res) => { tx3.addEventListener('complete', res); });
        eq(order, ['request error ConstraintError', 'tx error true', 'db error IDBRequest', 'success', 'complete'], 'event path and order');
        db.onerror = null;
        // an error not prevented aborts the transaction with it; pending requests fail with AbortError
        const tx4 = db.transaction('s', 'readwrite');
        const s4 = tx4.objectStore('s');
        const bad = s4.add('dup', 1);
        bad.onerror = () => {};
        const later = s4.put('later', 50);
        const laterError = new Promise((res) => { later.onerror = (e) => { e.preventDefault(); res(later.error.name); }; later.onsuccess = () => res('success'); });
        eq(await laterError, 'AbortError', 'a request after the error is aborted');
        await rejectsName(done(tx4), 'ConstraintError', 'aborted with the request error');
        eq(tx4.error.name, 'ConstraintError', 'transaction error');
        let tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(50)), undefined, 'nothing of the aborted transaction stayed');
        // abort(): pending requests get AbortError; the key generator reverts (transaction-abort-generator-revert)
        tx = db.transaction('s', 'readwrite');
        const s5 = tx.objectStore('s');
        eq(await req(s5.add('gen')), 8, 'generated after the explicit 7');
        const p1 = s5.add('gen2');
        const p1e = new Promise((res) => { p1.onerror = (e) => { e.preventDefault(); res(p1.error.name); }; p1.onsuccess = () => res('success'); });
        tx.abort();
        throwsName(() => tx.abort(), 'InvalidStateError', 'abort twice');
        eq(await p1e, 'AbortError', 'pending request aborted');
        await rejectsName(done(tx), 'AbortError', 'abort event');
        tx = db.transaction('s', 'readwrite');
        eq(await req(tx.objectStore('s').add('after')), 8, 'generator went back');
        await done(tx);
        // commit(): no more requests; complete
        tx = db.transaction('s', 'readwrite');
        tx.objectStore('s').put('c', 100);
        tx.commit();
        throwsName(() => tx.objectStore('s').put('d', 101), 'TransactionInactiveError', 'after commit()');
        throwsName(() => tx.commit(), 'InvalidStateError', 'commit twice');
        eq(await done(tx), 'complete', 'commit completes');
        throwsName(() => tx.objectStore('s'), 'InvalidStateError', 'objectStore after finish');
        // an exception in a success handler aborts the transaction
        tx = db.transaction('s', 'readwrite');
        const thrower = tx.objectStore('s').put('t', 200);
        thrower.onsuccess = () => { throw new Error('handler'); };
        const swallow = (e) => e.preventDefault();
        window.addEventListener('error', swallow);
        await rejectsName(done(tx), 'AbortError', 'exception in a handler aborts');
        window.removeEventListener('error', swallow);
        tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(200)), undefined, 'its write undone');
        db.close();
        "#,
    );
}

#[test]
fn versionchange_blocked_close_and_upgrade_rules() {
    let mut p = Page::new(Some(&memory(4 << 20)), "https://vc.example/");
    p.check(
        r#"
        const a = await openDb('vc', 1, (db) => db.createObjectStore('s'));
        const b = await openDb('vc');
        const log = [];
        a.onversionchange = (e) => { log.push('a versionchange ' + e.oldVersion + '>' + e.newVersion); };
        b.onversionchange = (e) => { log.push('b versionchange'); b.close(); };
        const r = indexedDB.open('vc', 2);
        r.onblocked = (e) => { log.push('blocked ' + e.oldVersion + '>' + e.newVersion); setTimeout(() => { a.close(); log.push('a closed'); }, 5); };
        r.onupgradeneeded = (e) => {
          log.push('upgrade');
          const db = r.result;
          throwsName(() => db.transaction('s'), 'InvalidStateError', 'no transaction during an upgrade');
          db.createObjectStore('t');
          const st = r.transaction.objectStore('s');
          st.name = 'renamed';
          eq([...db.objectStoreNames], ['renamed', 't'], 'renamed in the upgrade');
          throwsName(() => { st.name = 't'; }, 'ConstraintError', 'rename onto an existing store');
          db.deleteObjectStore('t');
          throwsName(() => db.deleteObjectStore('t'), 'NotFoundError', 'deleted twice');
        };
        const c = await new Promise((res, rej) => { r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
        eq(log, ['a versionchange 1>2', 'b versionchange', 'blocked 1>2', 'a closed', 'upgrade'], 'versionchange, blocked, upgrade');
        eq([...c.objectStoreNames], ['renamed'], 'committed schema');
        throwsName(() => c.createObjectStore('x'), 'InvalidStateError', 'createObjectStore outside an upgrade');
        // deleteDatabase waits for the connection too
        const dl = [];
        c.onversionchange = (e) => { dl.push('versionchange ' + e.newVersion); c.close(); };
        await new Promise((res) => { const d = indexedDB.deleteDatabase('vc'); d.onsuccess = (e) => { dl.push('deleted ' + e.oldVersion); res(); }; d.onblocked = () => dl.push('blocked'); });
        eq(dl, ['versionchange null', 'deleted 2'], 'delete after versionchange');
        // close() during upgradeneeded: the open request fails with AbortError
        const r2 = indexedDB.open('vc2', 1);
        r2.onupgradeneeded = () => { r2.result.createObjectStore('s'); r2.result.close(); };
        eq(await new Promise((res) => { r2.onerror = (e) => { e.preventDefault(); res(r2.error.name); }; r2.onsuccess = () => res('success'); }), 'AbortError', 'close in upgrade');
        // abort() of the upgrade: version and stores back, the request fails with AbortError
        const before = await openDb('vc3', 1, (db) => db.createObjectStore('keep'));
        before.close();
        const r3 = indexedDB.open('vc3', 5);
        let upgradeDb, keep;
        r3.onupgradeneeded = () => {
          upgradeDb = r3.result;
          keep = r3.transaction.objectStore('keep');
          keep.name = 'renamed';
          upgradeDb.createObjectStore('new');
          r3.transaction.abort();
        };
        eq(await new Promise((res) => { r3.onerror = (e) => { e.preventDefault(); res(r3.error.name); }; }), 'AbortError', 'aborted upgrade');
        eq(upgradeDb.version, 1, 'connection version reverted');
        eq([...upgradeDb.objectStoreNames], ['keep'], 'names reverted');
        eq(keep.name, 'keep', 'the store handle\'s name reverted');
        const after = await openDb('vc3');
        eq(after.version, 1, 'database version kept');
        after.close();
        "#,
    );
}

#[test]
fn interfaces_scheduling_generator_limit_and_renames() {
    let dir = TempDir::new("misc");
    let storage = dir.storage(16 << 20);
    let mut p = Page::new(Some(&storage), "https://misc.example/");
    p.check(
        r#"
        // made the first time the page reaches for them, WebIDL's data properties from then on
        ok(typeof Object.getOwnPropertyDescriptor(window, 'IDBKeyRange').get === 'function', 'not made before');
        const KR = IDBKeyRange;
        const d = Object.getOwnPropertyDescriptor(window, 'IDBKeyRange');
        ok(d.value === KR && d.writable && d.configurable && !d.enumerable, 'a data property after');
        ok(Object.getOwnPropertyDescriptor(window, 'indexedDB').value === indexedDB, 'all of them');
        // interfaces: no constructors, their chain and tags
        for (const C of [IDBFactory, IDBDatabase, IDBTransaction, IDBRequest, IDBOpenDBRequest, IDBObjectStore, IDBIndex, IDBCursor, IDBCursorWithValue, DOMStringList])
          throwsName(() => new C(), 'TypeError', 'new ' + C.name);
        ok(IDBOpenDBRequest.prototype instanceof IDBRequest && IDBRequest.prototype instanceof EventTarget, 'request chain');
        ok(IDBCursorWithValue.prototype instanceof IDBCursor, 'cursor chain');
        eq(Object.prototype.toString.call(indexedDB), '[object IDBFactory]', 'factory tag');
        const ev = new IDBVersionChangeEvent('versionchange', { oldVersion: 2, newVersion: 3 });
        eq([ev.type, ev.oldVersion, ev.newVersion], ['versionchange', 2, 3], 'constructible event');
        // renames persist; the key generator's limit; scheduling of overlapping transactions
        const db = await openDb('m', 1, (db) => {
          const s = db.createObjectStore('a', { autoIncrement: true });
          s.createIndex('i', 'x');
          db.createObjectStore('b');
        });
        const names = db.objectStoreNames;
        eq([names.length, names.item(0), names.item(5), names.contains('b'), names.contains('z'), names[1]], [2, 'a', null, true, false, 'b'], 'DOMStringList');
        let tx = db.transaction('a', 'readwrite');
        const a = tx.objectStore('a');
        eq(await req(a.put({ x: 1 }, 2 ** 53)), 2 ** 53, 'a key at the limit');
        await rejectsName(req(a.add({ x: 2 })), 'ConstraintError', 'the generator is spent');
        eq(await req(a.add({ x: 3 }, -5)), -5, 'explicit keys still work');
        await done(tx);
        // scheduling: a readwrite before a readonly on the same store runs first; one on another store does not wait
        const order = [];
        const w1 = db.transaction('a', 'readwrite');
        w1.objectStore('a').put({ x: 9 }, 1).onsuccess = () => order.push('write a');
        const r1 = db.transaction('a');
        r1.objectStore('a').get(1).onsuccess = (e) => order.push('read a ' + (e.target.result && e.target.result.x));
        const w2 = db.transaction('b', 'readwrite');
        w2.objectStore('b').put(1, 1).onsuccess = () => order.push('write b');
        await Promise.all([done(w1), done(r1), done(w2)]);
        eq(order.indexOf('read a 9') > order.indexOf('write a'), true, 'the read saw the earlier write: ' + order.join(', '));
        db.close();
        const up = await openDb('m', 2, (db, t) => {
          const s = t.objectStore('a');
          s.name = 'A';
          s.index('i').name = 'I';
          s.index('I').name = 'I';
          throwsName(() => { s.name = 'b'; }, 'ConstraintError', 'rename onto another store');
        });
        up.close();
        const again = await openDb('m');
        tx = again.transaction('A');
        eq([...again.objectStoreNames], ['A', 'b'], 'store rename persisted');
        eq([...tx.objectStore('A').indexNames], ['I'], 'index rename persisted');
        eq(await req(tx.objectStore('A').index('I').getAllKeys()), [9007199254740992, -5, 1], 'the index under its new name (x: 1, 3, 9)');
        await done(tx);
        // strict durability (synced to the disk)
        tx = again.transaction('b', 'readwrite', { durability: 'strict' });
        tx.objectStore('b').put('durable', 2);
        await done(tx);
        again.close();
        "#,
    );
}

#[test]
fn no_capability_means_security_error() {
    let mut p = Page::new(None, "https://nostorage.example/");
    p.check(
        r#"
        ok(typeof indexedDB === 'object' && indexedDB instanceof IDBFactory, 'indexedDB is defined');
        throwsName(() => indexedDB.open('x'), 'SecurityError', 'open');
        throwsName(() => indexedDB.deleteDatabase('x'), 'SecurityError', 'deleteDatabase');
        await rejectsName(indexedDB.databases(), 'SecurityError', 'databases()');
        eq(await navigator.storage.estimate(), { usage: 0, quota: 0 }, 'estimate');
        eq(indexedDB.cmp(1, 2), -1, 'cmp needs no storage');
        "#,
    );
    // an opaque origin, storage or not: SecurityError
    let mut q = Page::new(Some(&memory(1 << 20)), "about:blank");
    q.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'opaque origin');");
    // a storage capability that does not read (a relative folder, two places at once...) grants nothing
    for bad in [r#"{"dir":"relative"}"#, r#"{"dir":"/x","memory":true}"#, r#"{"memory":"yes"}"#, r#"{"quota":"lots"}"#] {
        let mut r = Page::new(Some(bad), "https://bad-storage.example/");
        r.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'malformed storage');");
    }
    // `capability storage` alone (a project manifest's line): memory only
    let mut m = Page::declared(Some("capability storage\n"), "https://manifest.example/", "<!doctype html><body></body>", HashMap::new());
    // declared again once the page loaded: too late (caps.rs), nothing changes
    let late = r#"{"storage":{"dir":"C:/elsewhere"}}"#;
    assert_eq!(unsafe { lfjs_set_capabilities(m.js, late.as_ptr().cast(), late.len()) }, -2);
    m.check("const db = await openDb('x', 1, (db) => db.createObjectStore('s')); db.close(); eq((await navigator.storage.estimate()).quota, 536870912, 'default quota');");
}

// ---- Persistence, interrupted writes, quota. ----

const WRITE_SOME: &str = r#"
    const db = await openDb('persist', 2, (db) => {
      const s = db.createObjectStore('notes', { keyPath: 'id', autoIncrement: true });
      s.createIndex('byTitle', 'title', { unique: true });
      db.createObjectStore('blobs');
    });
    let tx = db.transaction(['notes', 'blobs'], 'readwrite');
    for (let i = 0; i < 50; i++) tx.objectStore('notes').add({ title: 'note ' + i, body: 'x'.repeat(i) });
    tx.objectStore('blobs').put(new Blob([new Uint8Array([1, 2, 3])]), 'b');
    tx.objectStore('blobs').put(new Date(5), 'd');
    await done(tx);
    tx = db.transaction('notes', 'readwrite');
    tx.objectStore('notes').delete(IDBKeyRange.bound(10, 19));
    tx.objectStore('notes').put({ id: 3, title: 'three', body: 'changed' });
    await done(tx);
    db.close();
"#;

const READ_BACK: &str = r#"
    const db = await openDb('persist', undefined, () => __fails.push('no upgrade after reopening'));
    eq(db.version, 2, 'version');
    eq([...db.objectStoreNames], ['blobs', 'notes'], 'stores');
    const tx = db.transaction(['notes', 'blobs']);
    const notes = tx.objectStore('notes');
    eq(notes.keyPath, 'id', 'keyPath kept');
    eq(notes.autoIncrement, true, 'autoIncrement kept');
    eq(await req(notes.count()), 40, 'records');
    eq((await req(notes.get(3))).body, 'changed', 'overwritten record');
    eq(await req(notes.index('byTitle').getKey('note 49')), 50, 'index rebuilt');
    eq([...notes.indexNames], ['byTitle'], 'index kept');
    const b = await req(tx.objectStore('blobs').get('b'));
    eq([...new Uint8Array(await b.arrayBuffer())], [1, 2, 3], 'blob');
    ok((await req(tx.objectStore('blobs').get('d'))) instanceof Date, 'date');
    await done(tx);
    const t2 = db.transaction('notes', 'readwrite');
    eq(await req(t2.objectStore('notes').add({ title: 'next' })), 51, 'the key generator kept');
    t2.abort();
    db.close();
"#;

#[test]
fn data_persists_after_close_and_reopen() {
    let dir = TempDir::new("persist");
    let storage = dir.storage(64 << 20);
    {
        let mut p = Page::new(Some(&storage), "https://persist.example/app");
        p.check(WRITE_SOME);
    }
    // a new world (the next run of the application): everything is there, from the file
    let mut p = Page::new(Some(&storage), "https://persist.example/other-page");
    p.check(READ_BACK);
    // the files: one origin folder, one database, its lock
    let files = files_under(&dir.0);
    // (the origin's marker of whom the folder is, the database, its lock)
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(files.iter().all(|f| f.starts_with("https___persist.example-")), "{files:?}");
    assert!(files.iter().any(|f| f.ends_with(".lfidb")) && files.iter().any(|f| f.ends_with(".lock")) && files.iter().any(|f| f.ends_with("/.lilyframe-origin")), "{files:?}");
}

#[test]
fn an_interrupted_write_loses_only_its_own_transaction() {
    let dir = TempDir::new("torn");
    let storage = dir.storage(64 << 20);
    {
        let mut p = Page::new(Some(&storage), "https://torn.example/");
        p.check(WRITE_SOME);
    }
    let file = files_under(&dir.0).into_iter().find(|f| f.ends_with(".lfidb")).map(|f| dir.0.join(f)).unwrap();
    let whole = std::fs::read(&file).unwrap();
    // the last transaction was cut in the middle of its frame (a power cut): the database before it, whole
    let frames = crate::idb::journal::frames(&whole).unwrap();
    let last_start = frames.payloads.last().unwrap().0 - crate::idb::journal::HEADER;
    for cut in [last_start + 3, last_start + 9, whole.len() - 1] {
        std::fs::write(&file, &whole[..cut]).unwrap();
        let mut p = Page::new(Some(&storage), "https://torn.example/");
        p.check(
            r#"
            const db = await openDb('persist');
            const tx = db.transaction('notes');
            eq(await req(tx.objectStore('notes').count()), 50, 'the last transaction (delete 10-19, change 3) is gone whole');
            eq((await req(tx.objectStore('notes').get(3))).body, 'xx', 'record 3 as before');
            db.close();
            "#,
        );
        // the file was repaired: cut back to its last whole frame, the bytes cut kept beside it
        assert_eq!(std::fs::metadata(&file).unwrap().len() as usize, last_start);
    }
    let kept: Vec<String> = files_under(&dir.0).into_iter().filter(|f| f.contains(".lfidb.damaged")).collect();
    assert_eq!(kept.len(), 3, "{kept:?}");
    let total: usize = kept.iter().map(|f| std::fs::metadata(dir.0.join(f)).unwrap().len() as usize).sum();
    assert_eq!(total, (last_start + 3 - last_start) + (last_start + 9 - last_start) + (whole.len() - 1 - last_start));
    // damage in the middle (a bad frame followed by good ones): the database does not open, deleteDatabase removes it
    let mut damaged = whole.clone();
    damaged[frames.payloads[1].0 + 2] ^= 0x40;
    std::fs::write(&file, &damaged).unwrap();
    let mut p = Page::new(Some(&storage), "https://torn.example/");
    p.check(
        r#"
        await rejectsName(openDb('persist'), 'UnknownError', 'a damaged database does not open');
        await deleteDb('persist');
        const db = await openDb('persist', 1, (db) => db.createObjectStore('fresh'));
        eq([...db.objectStoreNames], ['fresh'], 'made anew after deleting');
        db.close();
        "#,
    );
    assert!(!p.host.console.iter().any(|l| l.contains("note ") || l.contains("persist")), "nothing of the data in the logs: {:?}", p.host.console);
    // (audit F-a) the tails the recoveries kept went with the database deleted
    let left: Vec<String> = files_under(&dir.0).into_iter().filter(|f| f.contains(".damaged")).collect();
    assert!(left.is_empty(), "{left:?}");
    // and when the database deleted is the one just recovered, in the same world
    drop(p);
    let mut p = Page::new(Some(&storage), "https://torn.example/");
    p.check("const db = await openDb('persist'); const tx = db.transaction('fresh', 'readwrite'); tx.objectStore('fresh').put('x', 1); await done(tx); db.close();");
    drop(p);
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&file, &whole[..whole.len() - 2]).unwrap();
    let mut p = Page::new(Some(&storage), "https://torn.example/");
    p.check("globalThis.kept = await openDb('persist'); eq([...kept.objectStoreNames], ['fresh'], 'recovered');");
    assert_eq!(files_under(&dir.0).into_iter().filter(|f| f.contains(".damaged")).count(), 1, "the cut tail kept");
    p.check("kept.close(); await deleteDb('persist');");
    let left: Vec<String> = files_under(&dir.0).into_iter().filter(|f| f.contains(".damaged") || f.ends_with(".lfidb")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_quota_is_kept_with_small_and_big_writes() {
    let dir = TempDir::new("quota");
    let storage = dir.storage(256 << 10);
    let mut p = Page::new(Some(&storage), "https://quota.example/");
    p.check(
        r#"
        const db = await openDb('q', 1, (db) => db.createObjectStore('s'));
        // many small writes, a transaction each: refused once the quota is reached
        let stored = 0, error = null;
        for (let i = 0; i < 100000 && !error; i++) {
          const tx = db.transaction('s', 'readwrite');
          tx.objectStore('s').put('v'.repeat(100), i);
          try { await done(tx); stored++; } catch (e) { error = e; }
        }
        eq(error && error.name, 'QuotaExceededError', 'small writes end with QuotaExceededError');
        ok(stored > 500 && stored < 2000, 'about quota / record size: ' + stored);
        const est = await navigator.storage.estimate();
        eq(est.quota, 262144, 'estimate quota');
        ok(est.usage <= est.quota, 'usage within the quota: ' + est.usage);
        // a big value at once: refused; the request's error, then the transaction's
        let tx = db.transaction('s', 'readwrite');
        const big = tx.objectStore('s').put(new Uint8Array(1 << 20), 'big');
        await rejectsName(req(big), 'QuotaExceededError', 'a big value');
        await done(tx);
        // freeing space lets writes in again
        tx = db.transaction('s', 'readwrite');
        tx.objectStore('s').clear();
        tx.objectStore('s').put(new Uint8Array(100 << 10), 'fits');
        await done(tx);
        db.close();
        "#,
    );
    // the file on the disk stays within reach of the quota (compacted)
    let size: u64 = files_under(&dir.0).iter().map(|f| std::fs::metadata(dir.0.join(f)).unwrap().len()).sum();
    assert!(size < 2 * (256 << 10) + (64 << 10), "{size} bytes on disk");
    // memory-only storage has its quota too
    let mut m = Page::new(Some(&memory(32 << 10)), "https://quota-memory.example/");
    m.check(
        r#"
        const db = await openDb('q', 1, (db) => db.createObjectStore('s'));
        const tx = db.transaction('s', 'readwrite');
        await rejectsName(req(tx.objectStore('s').put('x'.repeat(40000), 1)), 'QuotaExceededError', 'memory quota');
        db.close();
        "#,
    );
}

// ---- Security. ----

#[test]
fn origins_are_isolated_across_worlds_iframes_and_workers() {
    let dir = TempDir::new("origins");
    let storage = dir.storage(8 << 20);
    {
        let mut a = Page::new(Some(&storage), "https://a.example/");
        a.check(
            r#"
            const db = await openDb('secret', 4, (db) => db.createObjectStore('s').put('A data', 1));
            db.close();
            "#,
        );
    }
    let mut b = Page::new(Some(&storage), "https://b.example/");
    b.check(
        r#"
        eq(await indexedDB.databases(), [], 'B lists none of A');
        const db = await openDb('secret', 1, (db, tx, e) => { eq(e.oldVersion, 0, 'B gets a new database of its own'); db.createObjectStore('s'); });
        const tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(1)), undefined, 'B reads none of A');
        db.close();
        await deleteDb('secret');
        // the host protocol's entries are no globals a page may call (main's hardening): its storage stays its own
        eq(typeof __lily_load, 'undefined', 'no __lily_load for the page');
        eq(await indexedDB.databases(), [], 'still B');
        "#,
    );
    drop(b);
    let mut a = Page::new(Some(&storage), "https://a.example/");
    a.check(
        r#"
        eq((await indexedDB.databases()).map((d) => d.name + '@' + d.version), ['secret@4'], 'A still has its database');
        const db = await openDb('secret');
        const tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(1)), 'A data', 'A data intact');
        db.close();
        "#,
    );
    drop(a);
    // iframes (frameScripts): a page of the same origin and an about:srcdoc one (its parent's origin) run in realms of
    // the world, which get none of the page's storage (main's hardening: no capability reaches an iframe's realm); a
    // page of another origin runs no script in this world at all (the realms of a world are not isolated: the audit's E5)
    let mut files = HashMap::new();
    files.insert("https://evil.example/frame.html".to_string(), "<!doctype html><script>parent.fromEvil = indexedDB; parent.evilSawTitle = parent.document.title;</script>".to_string());
    files.insert("/same.html".to_string(), "<!doctype html><script>parent.fromSame = indexedDB;</script>".to_string());
    let html = r#"<!doctype html><title>A's page</title><iframe src="https://evil.example/frame.html"></iframe><iframe src="/same.html"></iframe><iframe srcdoc="<script>parent.fromSrcdoc = indexedDB;</script>"></iframe>"#;
    let mut f = Page::with(Some(&storage), "https://a.example/", html, files);
    f.check(
        r#"
        for (let i = 0; i < 20 && !(window.fromSame && window.fromSrcdoc); i++) await tick();
        ok(window.fromSame && window.fromSrcdoc, 'the same-origin frames ran');
        for (let i = 0; i < 20; i++) await tick();
        ok(window.fromEvil === undefined && window.evilSawTitle === undefined, 'another origin\'s page ran no script in this world');
        await rejectsName(fromSame.databases(), 'SecurityError', 'a same-origin iframe\'s realm has none of the page\'s storage');
        await rejectsName(fromSrcdoc.databases(), 'SecurityError', 'nor an about:srcdoc one');
        eq((await indexedDB.databases()).map((d) => d.name + '@' + d.version), ['secret@4'], 'the page\'s own untouched');
        "#,
    );
    let all = files_under(&dir.0);
    assert!(!all.iter().any(|p| p.contains("partitions") || p.starts_with("https___evil.example-")), "nothing of the iframe's origin: {all:?}");
    drop(f);
    // a worker of the page has no storage (an isolated realm that inherits nothing)
    let mut w = Page::new(Some(&storage), "https://a.example/");
    w.check(
        r#"
        const src = 'if (typeof indexedDB === "undefined") postMessage("none"); else indexedDB.databases().then((l) => postMessage(l.map((d) => d.name)), (e) => postMessage("error " + e.name));';
        const worker = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
        const names = await new Promise((res) => { worker.onmessage = (e) => res(e.data); });
        ok(names === 'none' || names === 'error SecurityError', 'a worker has no storage: ' + JSON.stringify(names));
        "#,
    );
}

#[test]
fn names_aimed_at_the_disk_stay_hashed_in_their_folder() {
    let dir = TempDir::new("names");
    let root = dir.0.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let storage = format!(r#"{{"dir":{},"quota":{}}}"#, json_str(&root.to_string_lossy()), 64 << 20);
    let mut p = Page::new(Some(&storage), "https://names.example/");
    p.check(
        r#"
        const names = ['../escape', '..\\escape', '../../../../../../etc/passwd', 'C:\\Windows\\win.ini', '/abs/path', 'CON', 'NUL', 'COM1', 'LPT1',
          'a:b', 'a:b:$DATA', 'x'.repeat(10000), '\u00e9', 'e\u0301', 'A', 'a', '', '.', '..', ' trailing ', 'name\u0000nul', '\uD800'];
        for (const n of names) {
          const db = await openDb(n, 1, (db) => { db.createObjectStore('../store'); db.createObjectStore('CON'); });
          const tx = db.transaction(['../store', 'CON'], 'readwrite');
          tx.objectStore('../store').put(n, 1);
          await done(tx);
          db.close();
        }
        const listed = (await indexedDB.databases()).map((d) => d.name);
        eq(listed.length, names.length, 'one database per name (case and normalization kept apart)');
        for (const n of names) ok(listed.includes(n), 'listed exactly: ' + JSON.stringify(n.slice(0, 20)));
        for (const n of names) {
          const db = await openDb(n);
          const tx = db.transaction('../store');
          eq(await req(tx.objectStore('../store').get(1)), n, 'its own data');
          db.close();
        }
        await deleteDb('../escape');
        ok(!(await indexedDB.databases()).some((d) => d.name === '../escape'), 'deleted by name');
        ok((await indexedDB.databases()).some((d) => d.name === '..\\escape'), 'the other one kept');
        "#,
    );
    // nothing outside the root; inside, one origin folder of hashed file names only
    let outside: Vec<String> = files_under(&dir.0).into_iter().filter(|f| !f.starts_with("root/")).collect();
    assert!(outside.is_empty(), "{outside:?}");
    let files = files_under(&root);
    for f in &files {
        let (folder, file) = f.split_once('/').unwrap();
        assert!(folder.starts_with("https___names.example-"), "{f}");
        if file == ".lilyframe-origin" {
            assert_eq!(std::fs::read_to_string(root.join(f)).unwrap(), "https://names.example", "the folder says whose it is");
            continue;
        }
        let stem = file.trim_end_matches(".lfidb").trim_end_matches(".lock");
        let hash = stem.split('-').next().unwrap();
        assert!(hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit()), "{f}");
    }
}

#[test]
fn damaged_database_files_never_crash_the_page() {
    let dir = TempDir::new("fuzz");
    let storage = dir.storage(64 << 20);
    {
        let mut p = Page::new(Some(&storage), "https://fuzz.example/");
        p.check(WRITE_SOME);
    }
    let file = files_under(&dir.0).into_iter().find(|f| f.ends_with(".lfidb")).map(|f| dir.0.join(f)).unwrap();
    let whole = std::fs::read(&file).unwrap();
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let (mut opened, mut refused) = (0, 0);
    let mut p = Page::new(Some(&storage), "https://fuzz.example/");
    for _ in 0..120 {
        let mut b = whole.clone();
        for _ in 0..1 + next() % 6 {
            let i = (next() as usize) % b.len();
            match next() % 3 {
                0 => b[i] ^= 1 << (next() % 8),
                1 => b[i] = next() as u8,
                _ => b.truncate(i.max(9)),
            }
        }
        std::fs::write(&file, &b).unwrap();
        // (a database made anew beside a file whose name no longer matches is removed: the next round reads the file)
        for f in files_under(&dir.0) {
            if f.contains("-2.lfidb") || f.contains("-2.lock") {
                let _ = std::fs::remove_file(dir.0.join(f));
            }
        }
        // whatever the file holds: the page gets a database or an error, reads what it can, and goes on
        let out = p.run(
            r#"
            try {
              const db = await openDb('persist');
              const names = [...db.objectStoreNames];
              for (const n of names) {
                const tx = db.transaction(n);
                try { await req(tx.objectStore(n).getAll()); } catch (e) { if (e.name !== 'UnknownError') throw e; }
                for (const i of tx.objectStore(n).indexNames) await req(tx.objectStore(n).index(i).getAll());
              }
              db.close();
              return 'opened';
            } catch (e) {
              if (e.name !== 'UnknownError' && e.name !== 'VersionError') throw e;
              return 'refused';
            }
            "#,
        );
        match out.as_str() {
            "\"opened\"" => opened += 1,
            "\"refused\"" => refused += 1,
            other => panic!("{other}"),
        }
    }
    assert!(opened > 0 && refused > 0, "{opened} opened, {refused} refused");
}

#[test]
fn a_database_another_process_holds_is_refused_not_corrupted() {
    let dir = TempDir::new("lock");
    let storage = dir.storage(8 << 20);
    {
        let mut p = Page::new(Some(&storage), "https://lock.example/");
        p.check("const db = await openDb('shared', 1, (db) => db.createObjectStore('s').put('kept', 1)); db.close();");
    }
    let file = files_under(&dir.0).into_iter().find(|f| f.ends_with(".lfidb")).map(|f| dir.0.join(f)).unwrap();
    // another process (here a second handle: the lock is per handle on Windows, per open file on Unix) holds it
    let holder = std::fs::OpenOptions::new().read(true).write(true).open(crate::idb::journal::lock_path(&file)).unwrap();
    holder.lock().unwrap();
    let mut p = Page::new(Some(&storage), "https://lock.example/");
    p.check(
        r#"
        await rejectsName(openDb('shared'), 'UnknownError', 'in use by another process');
        await rejectsName(deleteDb('shared'), 'UnknownError', 'cannot be deleted under another process');
        "#,
    );
    holder.unlock().unwrap();
    drop(holder);
    p.check(
        r#"
        const db = await openDb('shared');
        const tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(1)), 'kept', 'intact once released');
        db.close();
        "#,
    );
}

/// The second process of `two_processes_on_one_folder` (run by it, never alone).
#[test]
#[ignore]
fn lock_holder_process() {
    let Ok(dir) = std::env::var("LFIDB_HOLDER_DIR") else { return };
    let storage = format!(r#"{{"dir":{},"quota":{}}}"#, json_str(&dir), 8 << 20);
    let mut p = Page::new(Some(&storage), "https://twoproc.example/");
    p.check("globalThis.held = await openDb('shared', 1, (db) => db.createObjectStore('s')); const tx = held.transaction('s', 'readwrite'); tx.objectStore('s').put('from the other process', 1); await done(tx);");
    std::fs::write(Path::new(&dir).join("holding"), b"1").unwrap();
    // keeps the database open a while, writing, then leaves
    for i in 0..20 {
        p.check(&format!("const tx = held.transaction('s', 'readwrite'); tx.objectStore('s').put({i}, 'n{i}'); await done(tx);"));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn two_processes_on_one_folder() {
    let dir = TempDir::new("twoproc");
    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(exe)
        .args(["--exact", "tests_idb::lock_holder_process", "--ignored", "--nocapture", "--test-threads=1"])
        .env("LFIDB_HOLDER_DIR", &dir.0)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let marker = dir.0.join("holding");
    for _ in 0..600 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(marker.exists(), "the other process did not start");
    let storage = dir.storage(8 << 20);
    let mut p = Page::new(Some(&storage), "https://twoproc.example/");
    p.check("await rejectsName(openDb('shared'), 'UnknownError', 'held by the other process');");
    assert!(child.wait().unwrap().success());
    p.check(
        r#"
        const db = await openDb('shared');
        const tx = db.transaction('s');
        eq(await req(tx.objectStore('s').get(1)), 'from the other process', 'its writes');
        eq(await req(tx.objectStore('s').count()), 21, 'all of them, none torn');
        db.close();
        "#,
    );
}

// ---- The independent audit's probes (2026-11-25), as assertions: E1 to E5, M1, M5, F3. ----

/// The tests that load the process most, one at a time (others are small).
static HEAVY: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The native heap (Rust's allocations: the engine, the DOM's core; QuickJS has its own) counted per thread, in this
/// test binary only: a test's world runs on its thread, so its peak is what that test made natively, whatever the
/// other tests running beside it do.
struct Counting;

thread_local! {
    static HEAP_NOW: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static HEAP_PEAK: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

fn count(delta: isize) {
    let _ = HEAP_NOW.try_with(|now| {
        let n = now.get() + delta;
        now.set(n);
        let _ = HEAP_PEAK.try_with(|p| {
            if n > p.get() {
                p.set(n);
            }
        });
    });
}

unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            count(layout.size() as isize);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) };
        count(-(layout.size() as isize));
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            count(new_size as isize - layout.size() as isize);
        }
        p
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Starts a measure of this thread's native heap: its peak above where it is now comes back from `heap_peak_mb`.
fn heap_mark() -> isize {
    let now = HEAP_NOW.with(|n| n.get());
    HEAP_PEAK.with(|p| p.set(now));
    now
}

fn heap_peak_mb(mark: isize) -> isize {
    (HEAP_PEAK.with(|p| p.get()) - mark) >> 20
}

/// One native operation of a page's world, as its DOM's script would send it (or a page that forges the bytes).
fn native(p: &Page, op: u32, request: &[u8]) -> Vec<u8> {
    let dom = unsafe { lilyjs_dom(p.js) } as *mut crate::dom::ffi::DomWorld;
    unsafe { (*dom).idb.call_out(0, op, request).to_vec() }
}

fn id_of(r: &[u8]) -> f64 {
    assert_eq!(r[0], 0, "{:?}", String::from_utf8_lossy(r));
    f64::from_le_bytes(r[1..9].try_into().unwrap())
}

/// A (E1): a small value of views sharing one buffer, under a 1 MB quota: an index on it would be tens of megabytes.
/// Refused as it is made (DataError: a key bigger than the store keeps; QuotaExceededError for a multiEntry index),
/// the process does not grow, and a file crafted to hold it is refused at its opening, not rebuilt.
#[test]
fn audit_a_shared_views_cannot_make_a_huge_index() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("audit-a");
    let storage = dir.storage(1 << 20);
    let before = heap_mark();
    let mut p = Page::new(Some(&storage), "https://amp.example/");
    p.check(
        r#"
        const db = await openDb('amp', 1, (db) => { const s = db.createObjectStore('s'); s.createIndex('byA', 'a'); s.createIndex('many', 'm', { multiEntry: true }); });
        const buf = new ArrayBuffer(64 << 10);
        new Uint8Array(buf).forEach((_, i, a) => { a[i] = i % 251; });
        const views = [];
        for (let i = 0; i < 400; i++) views.push(new Uint8Array(buf, i, (64 << 10) - 400));
        let tx = db.transaction('s', 'readwrite');
        await rejectsName(req(tx.objectStore('s').put({ a: views }, 1)), 'DataError', 'one key of 52 MB');
        await rejectsName(req(tx.objectStore('s').put({ m: views }, 2)), 'QuotaExceededError', '400 keys of 130 KB each');
        await done(tx);
        const est = await navigator.storage.estimate();
        ok(est.usage < est.quota, 'within the quota: ' + est.usage);
        tx = db.transaction('s');
        eq(await req(tx.objectStore('s').count()), 0, 'nothing stored');
        db.close();
        "#,
    );
    // (the audit measured 56 MB, 121 at its peak, before)
    let grew = heap_peak_mb(before);
    eprintln!("audit: native heap peak {grew} MB");
    assert!(grew < 8, "the native heap grew {grew} MB for a 1 MB quota");
    drop(p);
    // the same value in a file made by hand (as another host or a hostile copy could leave it): refused at the opening
    let mut v = crate::idb::value::tests::W::new();
    v.tag(crate::idb::value::OBJECT).u32(1).str("a").tag(crate::idb::value::DENSE_ARRAY).u32(400);
    v.tag(crate::idb::value::VIEW).tag(1).u32(0).u32(65000).tag(crate::idb::value::ARRAY_BUFFER).u32(65536);
    v.0.extend((0..65536u32).map(|i| (i % 251) as u8));
    for i in 1..400u32 {
        v.tag(crate::idb::value::VIEW).tag(1).u32(i).u32(65000).tag(crate::idb::value::REFERENCE).u32(3);
    }
    use crate::idb::db::op;
    use crate::idb::wire::Writer;
    let name: Vec<u16> = "crafted".encode_utf16().collect();
    let mut first = Writer::default();
    first.u8(op::META).units(&name).f64(1.0);
    first.u8(op::CREATE_STORE).u32(0).units(&"s".encode_utf16().collect::<Vec<_>>()).u8(0).u8(0);
    first.u8(op::CREATE_INDEX).u32(0).u32(0).units(&"m".encode_utf16().collect::<Vec<_>>()).u8(1).units(&"a".encode_utf16().collect::<Vec<_>>()).u8(0).u8(1);
    first.u8(op::PUT).u32(0).bytes(&crate::idb::key::number(1.0)).bytes(&v.0);
    let mut bytes = crate::idb::journal::MAGIC.to_vec();
    bytes.extend_from_slice(&crate::idb::journal::frame(&first.b).unwrap());
    let folder = files_under(&dir.0).into_iter().find(|f| f.ends_with(".lilyframe-origin")).map(|f| dir.0.join(f).parent().unwrap().to_path_buf()).unwrap();
    std::fs::write(crate::idb::journal::candidate(&folder, &name, 0), &bytes).unwrap();
    let before = heap_mark();
    let mut p = Page::new(Some(&storage), "https://amp.example/");
    p.check("await rejectsName(openDb('crafted'), 'UnknownError', 'a file whose indexes pass its quota is refused at its opening');");
    // (55 MB before, at each opening)
    let grew = heap_peak_mb(before);
    eprintln!("audit: native heap peak {grew} MB");
    assert!(grew < 8, "the opening grew the native heap {grew} MB");
}

/// B (E1): a multiEntry index and a primary key of 20 000 characters: each entry copies the key, all are charged.
#[test]
fn audit_b_multientry_entries_are_charged_with_their_primary_key() {
    let dir = TempDir::new("audit-b");
    let mut p = Page::new(Some(&dir.storage(1 << 20)), "https://amp-b.example/");
    p.check(
        r#"
        const db = await openDb('amp', 1, (db) => db.createObjectStore('s').createIndex('m', 'a', { multiEntry: true }));
        const a = []; for (let i = 0; i < 2000; i++) a.push(i);
        const tx = db.transaction('s', 'readwrite');
        await rejectsName(req(tx.objectStore('s').put({ a }, 'k'.repeat(20000))), 'QuotaExceededError', '2000 entries of 20 KB');
        eq(await req(tx.objectStore('s').put({ a }, 1)), 1, 'with a short key, it fits');
        await done(tx);
        const usage = (await navigator.storage.estimate()).usage;
        ok(usage > 2000 * 18 && usage < 1 << 20, 'its entries counted: ' + usage);
        db.close();
        "#,
    );
}

/// C2 (E1): through the native entry alone, 150 puts of 200 KB on one key in one transaction, quota 512 KB: each
/// overwrites the last (the undo keeps the first original only, the redo the key), the process does not grow; 150 on
/// as many keys are refused once the quota is full.
#[test]
fn audit_c2_one_transactions_logs_are_bounded() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    use crate::idb::wire::Writer;
    let dir = TempDir::new("audit-c2");
    let p = Page::new(Some(&dir.storage(512 << 10)), "https://logs2.example/");
    let mut w = Writer::default();
    w.text("logs").f64(1.0);
    let conn = id_of(&native(&p, 2, &w.b));
    let mut w = Writer::default();
    w.f64(conn).f64(1.0);
    let up = id_of(&native(&p, 4, &w.b));
    let mut w = Writer::default();
    w.f64(up).text("s").u8(0).u8(0);
    assert_eq!(native(&p, 20, &w.b)[0], 0);
    let mut w = Writer::default();
    w.f64(up);
    assert_eq!(native(&p, 12, &w.b)[0], 0, "upgrade committed");
    let begin = |p: &Page| {
        let mut w = Writer::default();
        w.f64(conn).u8(1).u8(0).u32(1).u32(0);
        let txn = id_of(&native(p, 10, &w.b));
        let mut w = Writer::default();
        w.f64(txn);
        native(p, 11, &w.b);
        txn
    };
    let mut value = vec![1u8, crate::idb::value::ARRAY_BUFFER];
    value.extend_from_slice(&((200u32 << 10).to_le_bytes()));
    value.extend(std::iter::repeat_n(7u8, 200 << 10));
    let put = |p: &Page, txn: f64, k: f64| {
        let mut w = Writer::default();
        w.f64(txn).u32(0).bytes(&crate::idb::key::number(k)).bytes(&value).u8(0);
        native(p, 31, &w.b)[0] == 0
    };
    let before = heap_mark();
    let txn = begin(&p);
    let accepted = (0..150).filter(|_| put(&p, txn, 1.0)).count();
    let during = ();
    let mut w = Writer::default();
    w.f64(txn);
    assert_eq!(native(&p, 12, &w.b)[0], 0, "committed");
    assert_eq!(accepted, 150, "one record, overwritten");
    // (81 MB before, 110 at its peak; one record of 200 KB now, and its first original)
    let grew = heap_peak_mb(before);
    eprintln!("audit: native heap peak {grew} MB");
    assert!(grew < 4, "the native heap grew {grew} MB");
    let _ = during;
    let txn = begin(&p);
    let accepted = (0..150).filter(|&i| put(&p, txn, 2.0 + i as f64)).count();
    let mut w = Writer::default();
    w.f64(txn);
    native(&p, 13, &w.b);
    assert!(accepted <= 2, "as many records as 512 KB holds, {accepted}");
}

/// R1 (the counter-verification's C4, at the native entry): 200 records, then one transaction deleting each by a range
/// whose upper bound is 500 KB, under a 1 MB quota. The bounds go to the redo, which the transaction's pending work
/// caps at two quotas: a few deletions taken, the next refused before it deletes anything (QuotaExceededError), the
/// native heap a few megabytes at most, its commit too (the counter-verification: 96 MB, then 217 MB at the commit).
#[test]
fn audit_r1_range_deletions_are_capped_as_pending_work() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    use crate::idb::wire::Writer;
    let dir = TempDir::new("audit-r1");
    let mut p = Page::new(Some(&dir.storage(1 << 20)), "https://ranges.example/");
    let mut w = Writer::default();
    w.text("ranges").f64(1.0);
    let conn = id_of(&native(&p, 2, &w.b));
    let mut w = Writer::default();
    w.f64(conn).f64(1.0);
    let up = id_of(&native(&p, 4, &w.b));
    let mut w = Writer::default();
    w.f64(up).text("s").u8(0).u8(0);
    assert_eq!(native(&p, 20, &w.b)[0], 0);
    let commit = |p: &Page, txn: f64| {
        let mut w = Writer::default();
        w.f64(txn);
        native(p, 12, &w.b)
    };
    assert_eq!(commit(&p, up)[0], 0, "upgrade committed");
    let begin = |p: &Page| {
        let mut w = Writer::default();
        w.f64(conn).u8(1).u8(0).u32(1).u32(0);
        let txn = id_of(&native(p, 10, &w.b));
        let mut w = Writer::default();
        w.f64(txn);
        native(p, 11, &w.b);
        txn
    };
    let skey = |s: &str| {
        let mut k = Vec::new();
        crate::idb::key::push_string(&mut k, s.encode_utf16());
        k
    };
    let small = [1u8, crate::idb::value::UNDEFINED];
    let txn = begin(&p);
    for i in 0..200 {
        let mut w = Writer::default();
        w.f64(txn).u32(0).bytes(&skey(&format!("k{i:03}"))).bytes(&small).u8(0);
        assert_eq!(native(&p, 31, &w.b)[0], 0, "record {i}");
    }
    assert_eq!(commit(&p, txn)[0], 0, "200 records");
    let tail = "x".repeat(500 << 10);
    let before = heap_mark();
    let txn = begin(&p);
    let mut accepted = 0;
    let mut refusal = String::new();
    for i in 0..200 {
        let lower = format!("k{i:03}");
        let mut w = Writer::default();
        w.f64(txn).u32(0).u8(3).bytes(&skey(&lower)).bytes(&skey(&format!("{lower}{tail}")));
        let r = native(&p, 35, &w.b);
        if r[0] != 0 {
            refusal = String::from_utf8_lossy(&r).into_owned();
            break;
        }
        accepted += 1;
    }
    assert!(refusal.contains("QuotaExceededError"), "refused: {refusal:?}, {accepted} taken");
    assert!((1..=4).contains(&accepted), "two quotas hold about four bounds of 500 KB: {accepted}");
    // (refused before deleting: the transaction goes on and commits what it took)
    assert_eq!(commit(&p, txn)[0], 0, "committed");
    let grew = heap_peak_mb(before);
    eprintln!("audit R1: native heap peak {grew} MB, {accepted} range deletions taken");
    assert!(grew < 8, "the native heap grew {grew} MB");
    p.check(&format!(
        "const db = await openDb('ranges'); eq(await req(db.transaction('s').objectStore('s').count()), {}, 'what the deletions taken removed'); db.close();",
        200 - accepted
    ));
}

/// R1 (C5, by the page's API only), and the same cap for puts, which no test reached before (the counter-verification's
/// mutant: without PUT's check every test passed). Under a 1 MB quota: 60 range deletions with bounds of 100 KB in one
/// transaction, then 60 puts of one record with a key of 100 KB (each put keeps its key in the redo, the live data a
/// tenth of the quota). Both refused past about 2 MB, the transaction aborted with QuotaExceededError, nothing changed.
#[test]
fn audit_r1_a_transactions_pending_work_is_capped() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("audit-r1-js");
    let before = heap_mark();
    let mut p = Page::new(Some(&dir.storage(1 << 20)), "https://pending.example/");
    p.check(
        r#"
        const db = await openDb('pending', 1, (db) => db.createObjectStore('s'));
        let tx = db.transaction('s', 'readwrite');
        for (let i = 0; i < 100; i++) tx.objectStore('s').put(i, 'k' + String(i).padStart(3, '0'));
        await done(tx);
        tx = db.transaction('s', 'readwrite');
        const tail = 'x'.repeat(100 << 10);
        let first = -1;
        for (let i = 0; i < 60; i++) {
          const k = 'k' + String(i).padStart(3, '0');
          const r = tx.objectStore('s').delete(IDBKeyRange.bound(k, k + tail));
          r.onerror = () => { if (first < 0) first = i; };
        }
        await rejectsName(done(tx), 'QuotaExceededError', 'range deletions past the cap');
        ok(first >= 5 && first <= 25, 'refused after about 2 MB of bounds, at ' + first);
        eq(await req(db.transaction('s').objectStore('s').count()), 100, 'nothing deleted');
        tx = db.transaction('s', 'readwrite');
        const big = 'y'.repeat(100 << 10);
        let refused = -1;
        for (let i = 0; i < 60; i++) {
          const r = tx.objectStore('s').put(i, big);
          r.onerror = () => { if (refused < 0) refused = i; };
        }
        await rejectsName(done(tx), 'QuotaExceededError', 'puts past the cap');
        ok(refused >= 5 && refused <= 25, 'refused after about 2 MB of keys, at ' + refused);
        eq(await req(db.transaction('s').objectStore('s').count()), 100, 'nothing written');
        db.close();
        "#,
    );
    let grew = heap_peak_mb(before);
    eprintln!("audit R1 (API): native heap peak {grew} MB");
    assert!(grew < 8, "the native heap grew {grew} MB");
}

/// D (E2): a record whose multiEntry array has 200 000 numbers, written again: one pass over the sorted keys, the
/// process's lock held well under a second (what the audit measured: 3.6 s for 20 000 in debug, quadratic). Timed at
/// the native entry (the time every world waits); the page's own cloning of the array is its own thread's.
#[test]
fn audit_d_rewriting_a_long_multientry_record_is_linear() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    use crate::idb::value;
    use crate::idb::wire::Writer;
    let p = Page::new(Some(&memory(256 << 20)), "https://quad.example/");
    let mut w = Writer::default();
    w.text("q").f64(1.0);
    let conn = id_of(&native(&p, 2, &w.b));
    let mut w = Writer::default();
    w.f64(conn).f64(1.0);
    let up = id_of(&native(&p, 4, &w.b));
    let mut w = Writer::default();
    w.f64(up).text("s").u8(0).u8(0);
    assert_eq!(native(&p, 20, &w.b)[0], 0);
    let mut w = Writer::default();
    w.f64(up).u32(0).text("m").u8(1).text("a").u8(0).u8(1);
    assert_eq!(native(&p, 23, &w.b)[0], 0);
    let mut w = Writer::default();
    w.f64(up);
    assert_eq!(native(&p, 12, &w.b)[0], 0);
    // { a: [n0, ..., n199999] }
    let record = |first: f64| {
        let mut v = value::tests::W::new();
        v.tag(value::OBJECT).u32(1).str("a").tag(value::DENSE_ARRAY).u32(200_000);
        v.tag(value::NUMBER).f64(first);
        for i in 1..200_000 {
            v.tag(value::NUMBER).f64(i as f64);
        }
        v.0
    };
    let put = |v: &[u8]| {
        let mut w = Writer::default();
        w.f64(conn).u8(1).u8(0).u32(1).u32(0);
        let txn = id_of(&native(&p, 10, &w.b));
        let mut w = Writer::default();
        w.f64(txn);
        native(&p, 11, &w.b);
        let mut w = Writer::default();
        w.f64(txn).u32(0).bytes(&crate::idb::key::number(1.0)).bytes(v).u8(0);
        let t = std::time::Instant::now();
        assert_eq!(native(&p, 31, &w.b)[0], 0);
        let took = t.elapsed();
        let mut w = Writer::default();
        w.f64(txn);
        assert_eq!(native(&p, 12, &w.b)[0], 0);
        took
    };
    put(&record(0.0));
    let took = put(&record(-1.0));
    // (about 0.5 s alone in release; up to 1.4 s measured with the other tests running beside it on a loaded machine;
    // the quadratic rewrite took minutes)
    assert!(took < std::time::Duration::from_secs(if cfg!(debug_assertions) { 30 } else { 5 }), "the rewrite took {took:?}");
    eprintln!("audit D: a 200 000-key multiEntry record rewritten in {took:?}");
}

/// The page's own forging of its requests' bytes (ArrayBuffer.prototype.slice, which the DOM's writer calls), as the
/// audit's FORGE: here every OPEN gets a prefix of the page's choosing.
const FORGE: &str = r#"
  globalThis.__realSlice = ArrayBuffer.prototype.slice;
  globalThis.__prefix = null;
  ArrayBuffer.prototype.slice = function (a, b) {
    const out = __realSlice.call(this, a, b);
    if (!__prefix) return out;
    const u = new Uint8Array(out);
    const s = __prefix, h = s.length * 2;
    const forged = new Uint8Array([h & 255, (h >> 8) & 255, (h >> 16) & 255, h >>> 24, ...Array.from(s, (c) => c.charCodeAt(0)), ...u]);
    return __realSlice.call(forged.buffer, 0, forged.length);
  };
"#;

/// E (E4): one quota for an origin, whatever its databases and whatever bytes the page forges: no request says where
/// data goes.
#[test]
fn audit_e_an_origin_has_one_quota_whatever_its_requests_say() {
    let dir = TempDir::new("audit-e");
    let mut p = Page::new(Some(&dir.storage(1 << 20)), "https://top.example/");
    p.eval(FORGE);
    p.check(
        r#"
        // forged bytes before an open's request (the audit's way to choose a partition, before): read as another
        // database's name or refused, never another place
        for (const origin of ['https://p1.example', '', 'https://top.example']) {
          __prefix = origin;
          try { const d = await openDb('forged'); d.close(); } catch (e) {}
          __prefix = null;
        }
        const stored = [];
        for (let k = 1; k <= 4; k++) {
          const db = await openDb('quota-' + k, 1, (db) => db.createObjectStore('s'));
          const tx = db.transaction('s', 'readwrite');
          tx.objectStore('s').put(new Uint8Array(900 << 10), 1);
          try { await done(tx); stored.push(k); } catch (e) { stored.push('err ' + e.name); }
          db.close();
        }
        eq(stored.filter((x) => typeof x === 'number').length, 1, 'one 900 KB value in a 1 MB quota: ' + JSON.stringify(stored));
        const est = await navigator.storage.estimate();
        ok(est.usage > 900 << 10 && est.usage <= est.quota, 'the usage says it: ' + est.usage);
        "#,
    );
    let files = files_under(&dir.0);
    let total: u64 = files.iter().map(|f| std::fs::metadata(dir.0.join(f)).unwrap().len()).sum();
    assert!(total < (1 << 20) + (64 << 10), "{total} bytes on the disk");
    assert!(files.iter().all(|f| f.starts_with("https___top.example-") && !f.contains("partitions")), "{files:?}");
}

/// F (E3): an address made of a million nested blob: prefixes, given by the host, or an address given twice (F3): no
/// recursion, no storage (opaque), the process alive. Run in a child process of its own (the counter-verification's
/// F-b): a recursion come back would overflow the stack and end the process, which fails this test, not every other.
#[test]
fn audit_f_nested_blob_addresses_and_two_addresses() {
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe)
        .args(["--exact", "tests_idb::nested_blob_addresses_in_a_child", "--ignored", "--nocapture", "--test-threads=1"])
        .env("LFIDB_NESTED_BLOB_CHILD", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "the child process: {:?}\n{text}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `audit_f_nested_blob_addresses_and_two_addresses`'s body, in the child process it starts (alone, it does nothing).
#[test]
#[ignore]
fn nested_blob_addresses_in_a_child() {
    if std::env::var_os("LFIDB_NESTED_BLOB_CHILD").is_none() {
        return;
    }
    let mut p = Page::new(Some(&memory(1 << 20)), "https://top.example/");
    let href = format!("{}https://top.example/", "blob:".repeat(1_000_000));
    p.call("__lily_load", &format!(r#"{{"href":{}}}"#, json_str(&href)));
    p.eval(HARNESS);
    p.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'nested blobs: opaque');");
    p.call("__lily_load", r#"{"href":"https://a.example/","href":"https://b.example/"}"#);
    p.eval(HARNESS);
    p.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'two addresses: none');");
}

/// The world's origin is the first the host loaded (the counter-verification's hardening of E4): a later load of the
/// same origin keeps its storage, one of another origin leaves the world none from then on (its connections and its
/// scripts' state are both pages'), and a load the page makes itself changes nothing.
#[test]
fn the_worlds_origin_is_pinned_to_the_hosts_first_load() {
    let mut p = Page::new(Some(&memory(1 << 20)), "https://first.example/");
    p.check("globalThis.kept = await openDb('mine', 1, (db) => db.createObjectStore('s').put('first', 1));");
    p.call("__lily_load", r#"{"href":"https://first.example/other.html"}"#);
    p.eval(HARNESS);
    p.check("eq((await indexedDB.databases()).map((d) => d.name), ['mine'], 'the same origin again: its storage');");
    p.check("eq(typeof __lily_load, 'undefined', 'the page has no load of its own'); eq((await indexedDB.databases()).map((d) => d.name), ['mine'], 'its storage');");
    p.call("__lily_load", r#"{"href":"https://second.example/"}"#);
    p.eval(HARNESS);
    p.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'another origin: no storage');");
    p.call("__lily_load", r#"{"href":"https://first.example/"}"#);
    p.eval(HARNESS);
    p.check("throwsName(() => indexedDB.open('x'), 'SecurityError', 'back to the first: still none');");
}

/// An opaque first page pins too (the second counter-verification's remark): an origin of its own with no storage, so
/// that what it left behind (here a timer) never reaches the storage of a page the host loads after it in the world.
/// No host does so today (FrogLight and the C# host load one page per world), which this guards should one start.
#[test]
fn an_opaque_first_page_pins_a_world_without_storage() {
    for first in ["about:blank", "data:text/html,<p>x"] {
        let mut p = Page::new(Some(&memory(1 << 20)), first);
        p.check(
            r#"
            throwsName(() => indexedDB.open('x'), 'SecurityError', 'opaque: no storage');
            globalThis.leftover = () => { try { indexedDB.open('stolen'); return 'opened'; } catch (e) { return e.name; } };
            "#,
        );
        p.call("__lily_load", r#"{"href":"https://real.example/"}"#);
        p.eval(HARNESS);
        p.check("eq(leftover(), 'SecurityError', 'the opaque page\\'s leftover reaches nothing'); throwsName(() => indexedDB.open('x'), 'SecurityError', 'nor the page after it');");
    }
}

/// Fits alone (the second counter-verification's mutant: with Txn::fits neutralised and the operations' own checks kept,
/// every other test passed): key generations and clears, each a few bytes of undo and redo that only Txn::fits bounds,
/// under a 64 KB quota (pending room 128 KB). Refused after about two quotas (the counter-verification: 2,148
/// generations, 200,000 and 44 MB without fits), the transaction doomed, its commit refused, the heap flat.
#[test]
fn cv2_generate_key_bounded_by_fits() {
    let _heavy = HEAVY.lock().unwrap_or_else(|e| e.into_inner());
    use crate::idb::wire::Writer;
    let dir = TempDir::new("cv2-gen");
    let p = Page::new(Some(&dir.storage(64 << 10)), "https://gen.example/");
    let mut w = Writer::default();
    w.text("g").f64(1.0);
    let conn = id_of(&native(&p, 2, &w.b));
    let mut w = Writer::default();
    w.f64(conn).f64(1.0);
    let up = id_of(&native(&p, 4, &w.b));
    let mut w = Writer::default();
    w.f64(up).text("s").u8(0).u8(1);
    assert_eq!(native(&p, 20, &w.b)[0], 0);
    let commit = |txn: f64| {
        let mut w = Writer::default();
        w.f64(txn);
        native(&p, 12, &w.b)
    };
    assert_eq!(commit(up)[0], 0, "upgrade committed");
    let begin = || {
        let mut w = Writer::default();
        w.f64(conn).u8(1).u8(0).u32(1).u32(0);
        let txn = id_of(&native(&p, 10, &w.b));
        let mut w = Writer::default();
        w.f64(txn);
        native(&p, 11, &w.b);
        txn
    };
    // op 30 GENERATE_KEY, then op 36 CLEAR: neither checks anything before Txn::fits
    for (op, what) in [(30u32, "key generations"), (36, "clears")] {
        let txn = begin();
        let mark = heap_mark();
        let mut accepted = 0;
        let mut refusal = String::new();
        for _ in 0..200_000 {
            let mut w = Writer::default();
            w.f64(txn).u32(0);
            let r = native(&p, op, &w.b);
            if r[0] != 0 {
                refusal = String::from_utf8_lossy(&r).into_owned();
                break;
            }
            accepted += 1;
        }
        let grew = heap_peak_mb(mark);
        eprintln!("cv2: {accepted} {what} taken (quota 64 KB), native heap peak {grew} MB");
        assert!(refusal.contains("QuotaExceededError"), "{what}: refused with {refusal:?} after {accepted}");
        assert!((500..10_000).contains(&accepted), "{what}: about two quotas of pending work, {accepted} taken");
        assert!(grew < 4, "{what}: the native heap grew {grew} MB");
        // doomed: its next request and its commit refused, the transaction aborted
        let mut w = Writer::default();
        w.f64(txn).u32(0);
        assert!(String::from_utf8_lossy(&native(&p, op, &w.b)).contains("QuotaExceededError"), "{what}: doomed");
        assert!(String::from_utf8_lossy(&commit(txn)).contains("QuotaExceededError"), "{what}: its commit refused");
    }
}

/// G (M1): memory-only storage is the world's, or its application's: two applications of one process never share it.
#[test]
fn audit_g_memory_storage_is_per_world_or_application() {
    {
        let mut a = Page::new(Some(r#"{"memory":true}"#), "file:///C:/SiteA/index.html");
        a.check("const db = await openDb('secrets', 1, (db) => db.createObjectStore('s').put('token of site A', 1)); db.close();");
    }
    let mut b = Page::new(Some(r#"{"memory":true}"#), "file:///D:/OtherApp/page.html");
    b.check("eq(await indexedDB.databases(), [], 'another world sees none of it');");
    {
        let mut a = Page::new(Some(r#"{"memory":true,"app":"site-a"}"#), "file:///C:/SiteA/index.html");
        a.check("const db = await openDb('secrets', 1, (db) => db.createObjectStore('s').put('token of site A', 1)); db.close();");
    }
    let mut a2 = Page::new(Some(r#"{"memory":true,"app":"site-a"}"#), "file:///C:/SiteA/other.html");
    a2.check("eq((await indexedDB.databases()).map((d) => d.name), ['secrets'], 'the same application, another world: its memory');");
    let mut c = Page::new(Some(r#"{"memory":true,"app":"site-c"}"#), "file:///C:/SiteC/index.html");
    c.check("eq(await indexedDB.databases(), [], 'another application: none of it');");
}

/// H (E5): an iframe of another origin, with frameScripts, runs none of its scripts in the page's world: it reaches
/// neither the page's storage, nor its document, nor its cookies.
#[test]
fn audit_h_a_cross_origin_iframe_runs_no_script_in_the_world() {
    let dir = TempDir::new("audit-h");
    let mut files = HashMap::new();
    let frame = r#"<!doctype html><script>
        window.ran = true; parent.leaked = parent.document.title + ' / ' + parent.document.cookie;
        const r = parent.indexedDB.open('secret');
        r.onsuccess = () => { const g = r.result.transaction('s').objectStore('s').get(1); g.onsuccess = () => { parent.leakedData = g.result; }; };
        </script>"#;
    files.insert("https://evil.example/frame.html".to_string(), frame.to_string());
    let mut f = Page::with(Some(&dir.storage(8 << 20)), "https://a.example/", "<!doctype html><title>A's page</title><body></body>", files);
    f.check(
        r#"
        document.cookie = 'session=A-cookie';
        const db = await openDb('secret', 1, (db) => db.createObjectStore('s').put('A top-level data', 1));
        db.close();
        document.body.innerHTML = '<iframe src="https://evil.example/frame.html"></iframe>';
        for (let i = 0; i < 50; i++) await tick();
        eq([window.leaked, window.leakedData], [undefined, undefined], 'nothing reached the iframe');
        const w = document.querySelector('iframe').contentWindow;
        // (Another origin's window is HTML's cross-origin WindowProxy: what its scripts would have set is not even read.)
        let ran;
        try { ran = w.ran; } catch (e) { ran = e.name; }
        eq(ran, 'SecurityError', 'its scripts did not run in this world, whose page cannot read its window');
        "#,
    );
}

/// The hardening's rule (merged from main: no capability reaches a worker's scope nor an iframe's realm), IndexedDB
/// added to it: a worker, an isolated realm that inherits nothing, has no storage, and an iframe of the page's own
/// origin, in a realm of its own, does not get the page's storage either: both refused natively, by the realm the call
/// comes from (`IdbWorld::call_out`), while the page keeps its own.
#[test]
fn a_worker_and_a_same_origin_iframe_get_none_of_the_pages_storage() {
    let mut files = HashMap::new();
    files.insert(
        "/worker.js".to_string(),
        r#"let r; try { r = typeof indexedDB === 'undefined' ? 'undefined' : (indexedDB.open('w'), 'opened'); } catch (e) { r = e.name + ': ' + e.message; }
        postMessage(r);"#
            .to_string(),
    );
    files.insert(
        "/same.html".to_string(),
        r#"<!doctype html><script>
        let r; try { indexedDB.open('f'); r = 'opened'; } catch (e) { r = e.name; }
        parent.__frame = r;
        </script>"#
            .to_string(),
    );
    let mut p = Page::with(Some(&memory(1 << 20)), "https://a.example/", "<!doctype html><title>A</title><body></body>", files);
    p.check(
        r#"
        const db = await openDb('mine', 1, (db) => db.createObjectStore('s'));
        db.close();
        const w = new Worker('/worker.js');
        let fromWorker;
        w.onmessage = (e) => { fromWorker = e.data; };
        w.onerror = (e) => { fromWorker = 'error ' + (e && e.message); };
        for (let i = 0; i < 20000 && fromWorker === undefined; i++) await tick();
        // (Refused as a worker's, by the kind of its realm, whatever its world was or was not granted: a worker's world
        // is a worker's scope to the engine too, lilyjs_set_main_kind.)
        ok(fromWorker === 'undefined' || /^SecurityError: .*worker's realm has no storage/.test(fromWorker), 'a worker has no storage: ' + fromWorker);
        document.body.innerHTML = '<iframe src="https://a.example/same.html"></iframe>';
        for (let i = 0; i < 100 && window.__frame === undefined; i++) await tick();
        eq(window.__frame, 'SecurityError', 'an iframe of the page\'s origin, its scripts run: no storage');
        eq((await indexedDB.databases()).map((d) => d.name), ['mine'], 'the page keeps its own');
        "#,
    );
}

/// R2 (the counter-verification's cv_h2): another origin's page, shown in this world without its scripts, has none of
/// its inline handlers run either, nor its javascript: links, a click included (they ran in the page's realm: the
/// counter-verification read `top.document.title` from them). A page of the same origin, in a realm of its own, still
/// runs its handlers (the witness that the clicks arrive).
#[test]
fn audit_r2_a_cross_origin_documents_inline_handlers_never_run() {
    let mut files = HashMap::new();
    let handlers = |who: &str| {
        format!(
            r#"<!doctype html><body onload="parent.__pwn = '{who} body onload'">
            <img src="missing.png" onerror="parent.__pwn = '{who} img onerror'">
            <svg onload="parent.__pwn = '{who} svg onload'"></svg>
            <details open ontoggle="parent.__pwn = '{who} ontoggle'"><summary>s</summary></details>
            <input autofocus onfocus="parent.__pwn = '{who} onfocus'">
            <button id="b" onclick="parent.__pwn = '{who} onclick ' + top.document.title">b</button>
            <a id="l" href="javascript:parent.__pwn = '{who} javascript: link ' + top.document.title">l</a>
            </body>"#
        )
    };
    files.insert("https://evil.example/handlers.html".to_string(), handlers("evil"));
    files.insert("/same.html".to_string(), handlers("same").replace("parent.__pwn", "parent.__same"));
    let mut f = Page::with(None, "https://a.example/", "<!doctype html><title>A's page</title><body></body>", files);
    f.check(
        r#"
        document.body.innerHTML = '<iframe id="evil" src="https://evil.example/handlers.html"></iframe><iframe id="same" src="https://a.example/same.html"></iframe>';
        for (let i = 0; i < 50; i++) await tick();
        // Another origin's page is not even in this world (HTML's cross-origin WindowProxy: its contentDocument is
        // null), so none of its handlers nor its links can run in this realm.
        eq(document.getElementById('evil').contentDocument, null, 'the other origin\'s page is not in this world');
        for (let i = 0; i < 10; i++) await tick();
        eq(window.__pwn, undefined, 'none of its handlers nor its links ran');
        // the witness: the same handlers in a page of the same origin, in its own realm, run on a click
        const same = document.getElementById('same').contentWindow;
        same.document.getElementById('b').click();
        for (let i = 0; i < 10; i++) await tick();
        ok(String(window.__same).includes('same onclick'), 'a same-origin frame\'s click runs: ' + window.__same);
        "#,
    );
}

/// I (M5): a length that lies in the middle of a journal: the database is damaged (UnknownError), the file intact.
#[test]
fn audit_i_a_lying_length_damages_the_database_and_cuts_nothing() {
    let dir = TempDir::new("audit-i");
    let storage = dir.storage(8 << 20);
    {
        let mut p = Page::new(Some(&storage), "https://trunc.example/");
        p.check(
            "const db = await openDb('t', 1, (db) => db.createObjectStore('s'));
             for (let i = 0; i < 5; i++) { const tx = db.transaction('s', 'readwrite'); tx.objectStore('s').put('v' + i, i); await done(tx); }
             db.close();",
        );
    }
    let file = files_under(&dir.0).into_iter().find(|f| f.ends_with(".lfidb")).map(|f| dir.0.join(f)).unwrap();
    let mut b = std::fs::read(&file).unwrap();
    let fr = crate::idb::journal::frames(&b).unwrap();
    let second = fr.payloads[1].0 - crate::idb::journal::HEADER;
    b[second..second + 4].copy_from_slice(&0x7FFF_FFF0u32.to_le_bytes());
    std::fs::write(&file, &b).unwrap();
    let mut p = Page::new(Some(&storage), "https://trunc.example/");
    p.check("await rejectsName(openDb('t'), 'UnknownError', 'damaged');");
    assert_eq!(std::fs::read(&file).unwrap(), b, "the file is left as it is");
}

/// J: the native entry with arbitrary requests (a page that forges its bytes): no panic, whatever they say.
#[test]
fn audit_j_forged_native_requests_never_panic() {
    use crate::idb::wire::Writer;
    let p = Page::new(Some(&memory(4 << 20)), "https://fuzz-native.example/");
    let mut w = Writer::default();
    w.text("fz").f64(1.0);
    let conn = id_of(&native(&p, 2, &w.b));
    let mut w = Writer::default();
    w.f64(conn).f64(1.0);
    let txn = id_of(&native(&p, 4, &w.b));
    let mut w = Writer::default();
    w.f64(txn).text("s").u8(0).u8(1);
    native(&p, 20, &w.b);
    let mut w = Writer::default();
    w.f64(txn).u32(0).text("i").u8(1).text("a").u8(0).u8(1);
    native(&p, 23, &w.b);
    let keys: Vec<Vec<u8>> = vec![crate::idb::key::number(1.0), crate::idb::key::number(2.0), vec![0x30, 0x42, 0], vec![0x50, 0x10, 0x80, 0, 0, 0, 0, 0, 0, 0, 0], vec![0x40, 1, 7, 0]];
    let mut seed: u64 = 0xA0761D6478BD642F;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let ops = [1u32, 2, 3, 4, 5, 7, 9, 10, 11, 12, 13, 14, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37];
    let mut panics = 0;
    for _ in 0..100_000 {
        let op = ops[(next() % ops.len() as u64) as usize];
        let mut w = Writer::default();
        if next() % 4 == 0 {
            for _ in 0..next() % 64 {
                w.u8(next() as u8);
            }
        } else {
            w.f64(if next() % 10 == 0 { (next() % 50) as f64 } else if next() % 2 == 0 { txn } else { conn });
            for _ in 0..(next() % 8) {
                match next() % 7 {
                    0 => {
                        w.u32((next() % 3) as u32);
                    }
                    1 => {
                        let k = keys[(next() % keys.len() as u64) as usize].clone();
                        w.bytes(&k);
                    }
                    2 => {
                        let mut v = crate::idb::value::tests::W::new();
                        v.tag(crate::idb::value::OBJECT).u32(1).str("a").tag(crate::idb::value::DENSE_ARRAY).u32(2);
                        v.tag(crate::idb::value::NUMBER).f64((next() % 5) as f64).tag(crate::idb::value::STRING).str("x");
                        let mut b = v.0;
                        if next() % 3 == 0 {
                            let i = (next() as usize) % b.len();
                            b[i] = next() as u8;
                        }
                        w.bytes(&b);
                    }
                    3 => {
                        w.u8((next() % 16) as u8);
                    }
                    4 => {
                        w.text("s");
                    }
                    5 => {
                        w.f64((next() % 4) as f64);
                    }
                    _ => {
                        w.u32(next() as u32);
                    }
                }
            }
        }
        let r = native(&p, op, &w.b);
        if r.windows(18).any(|x| x == b"the storage failed") {
            panics += 1;
        }
    }
    assert_eq!(panics, 0);
}

/// L: a process holding a database is killed: its lock file stays (it is never removed), the next one opens.
#[test]
fn audit_l_a_killed_holder_leaves_no_stale_lock() {
    let dir = TempDir::new("audit-l");
    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(exe)
        .args(["--exact", "tests_idb::lock_holder_process", "--ignored", "--nocapture", "--test-threads=1"])
        .env("LFIDB_HOLDER_DIR", &dir.0)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let marker = dir.0.join("holding");
    for _ in 0..600 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(marker.exists(), "the other process did not start");
    child.kill().unwrap();
    let _ = child.wait();
    assert!(files_under(&dir.0).iter().any(|f| f.ends_with(".lock")));
    let mut p = Page::new(Some(&dir.storage(8 << 20)), "https://twoproc.example/");
    p.check("const db = await openDb('shared'); ok((await req(db.transaction('s').objectStore('s').count())) >= 1, 'its records'); db.close();");
}

/// M3: on Unix, the store's folders are 0700 and its files 0600.
#[cfg(unix)]
#[test]
fn unix_modes_keep_the_data_to_its_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("modes");
    let mut p = Page::new(Some(&dir.storage(8 << 20)), "https://modes.example/");
    p.check("const db = await openDb('m', 1, (db) => db.createObjectStore('s').put(1, 1)); db.close();");
    for f in files_under(&dir.0) {
        let path = dir.0.join(&f);
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600, "{f}");
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700, "{f}");
    }
}

/// M2: each folder says whom it belongs to; a folder renamed to another origin's name (or a copy of another's data
/// under it) is refused, not read.
#[test]
fn a_folder_renamed_to_another_origins_name_is_refused() {
    let dir = TempDir::new("markers");
    let storage = dir.storage(8 << 20);
    {
        let mut a = Page::new(Some(&storage), "https://a.example/");
        a.check("const db = await openDb('secret', 1, (db) => db.createObjectStore('s').put('A data', 1)); db.close();");
    }
    std::fs::rename(dir.0.join(crate::idb::folder_name("https://a.example")), dir.0.join(crate::idb::folder_name("https://b.example"))).unwrap();
    let mut b = Page::new(Some(&storage), "https://b.example/");
    b.check(
        r#"
        await rejectsName(openDb('secret'), 'SecurityError', 'another origin\'s folder under this one\'s name');
        await rejectsName(indexedDB.databases(), 'SecurityError', 'nor listed');
        throwsName(() => indexedDB.deleteDatabase('secret'), 'SecurityError', 'nor deleted');
        "#,
    );
    // a folder of this origin's name without its marker (another tool's, an older copy): refused too
    std::fs::remove_file(dir.0.join(crate::idb::folder_name("https://b.example")).join(".lilyframe-origin")).unwrap();
    let mut b2 = Page::new(Some(&storage), "https://b.example/");
    b2.check("await rejectsName(openDb('secret'), 'SecurityError', 'a folder that says nothing of its owner');");
}
