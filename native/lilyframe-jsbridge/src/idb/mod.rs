//! IndexedDB's engine for the bridge: the databases of a process, their connections, their transactions and their
//! storage, in Rust; the Web IDL surface (IDBFactory, requests, events, cursors) is JavaScript, `src/dom/js/
//! 0866-indexeddb.js`, which reaches this through one native function (`__dom.idb(op, ArrayBuffer)`, `lfdom_idb`).
//! Hosts write nothing for it: they declare the storage capability (`lfjs_set_capability(js, "storage", ...)`).
//!
//! ## Threat model
//!
//! Not trusted:
//! - the page's JavaScript (it may be hostile): it reaches storage only through the IDB objects, never `__dom` (taken
//!   and deleted by the DOM's script before any page script runs); it can call the host protocol's globals
//!   (`__lily_load`...) and change what the DOM believes the page's address is;
//! - the files already on the disk: a database's file may be damaged, cut short or written to hurt (lengths that lie,
//!   cycles, deep nesting, operations on stores that do not exist).
//!
//! Protected:
//! - the data of other origins: the storage folder of a world is chosen here from the address the host gave
//!   (`lfjs_call("__lily_load")`, not the page's own call), as `<dir>/<origin folder>`; an iframe's realm whose origin
//!   differs gets a partition under it (`partitions/<origin folder>`), never another top-level origin's folder; a
//!   realm with an opaque origin (about:, data:) gets none. Connection and transaction ids are checked against the
//!   world that made them;
//! - the rest of the user's disk: no name from script ever becomes a path. Origin folders are a sanitized prefix and
//!   a hash; database files are the hash of the name (`journal.rs`); store and index names live inside the file;
//! - the process: every read of a message, a file or a value checks its bounds; nesting is bounded; nothing panics
//!   across the C boundary (a panic is caught and becomes an UnknownError).
//!
//! Logs: nothing here prints a database's names, keys or values (errors carry a kind, never content).
//!
//! Known limits (the audit's list, in the report): two worlds of one process share a database's data and its locks,
//! but a `versionchange` event is delivered only to the connections of the world that asks; an iframe realm's page can
//! reach its parent's or child's `indexedDB` objects through `contentWindow` (the emulated DOM has no cross-origin
//! window wrappers), so a parent reads its iframes' partitions.

pub mod db;
pub mod journal;
pub mod key;
pub mod value;
pub mod wire;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use db::{CursorStep, Data, Direction, KeyRange, Undo, op};
use journal::Journal;
use wire::{Reader, Writer};

#[derive(Debug, Clone)]
pub struct IdbError {
    pub name: &'static str,
    pub message: String,
}

impl IdbError {
    pub fn new(name: &'static str, message: &str) -> IdbError {
        IdbError { name, message: message.to_string() }
    }
}

/// The storage a host gives a world: a folder (each origin a folder under it) or memory only, and a quota per origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Storage {
    pub dir: Option<PathBuf>,
    pub quota: u64,
}

pub const DEFAULT_QUOTA: u64 = 512 << 20;

/// A world's side (kept on its DomWorld, dropped with it: its transactions abort, its connections close).
pub struct IdbWorld {
    pub id: u64,
    /// The engine's world (`Lfjs`), whose capabilities (`world.rs`, `caps.rs`) say what storage it has.
    pub js: usize,
    /// The origin of the address the host loaded (None: opaque, or never loaded).
    pub top_origin: Option<String>,
    out: Vec<u8>,
}

static NEXT_WORLD: AtomicU64 = AtomicU64::new(1);

impl Default for IdbWorld {
    fn default() -> IdbWorld {
        IdbWorld { id: NEXT_WORLD.fetch_add(1, Ordering::Relaxed), js: 0, top_origin: None, out: Vec::new() }
    }
}

impl IdbWorld {
    /// The storage the host granted (the `storage` capability), None when it granted none or a malformed one.
    pub fn storage(&self) -> Option<Storage> {
        let world = crate::world::World::of(self.js as *mut crate::Lfjs)?;
        let caps = world.caps();
        storage_from(caps.get("storage")?).ok()
    }
}

/// Where an application's data goes when its host names it (`{"app": ...}`): LILYFRAME_DATA, else the system's
/// per-user application data (Windows `%LOCALAPPDATA%\LilyFrame`, macOS `~/Library/Application Support/LilyFrame`,
/// elsewhere `$XDG_DATA_HOME/lilyframe` or `~/.local/share/lilyframe`).
pub fn data_root() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("LILYFRAME_DATA") {
        return Some(p);
    }
    if cfg!(windows) {
        return var("LOCALAPPDATA").map(|p| p.join("LilyFrame"));
    }
    if cfg!(target_os = "macos") {
        return var("HOME").map(|p| p.join("Library").join("Application Support").join("LilyFrame"));
    }
    var("XDG_DATA_HOME").map(|p| p.join("lilyframe")).or_else(|| var("HOME").map(|p| p.join(".local").join("share").join("lilyframe")))
}

/// An application's name as its folder is made from it: a folder of the disk the same whatever host names it (the
/// C# host's and FrogLight's spellings of one site differ: drive case, short names, separators), any other name as is.
fn app_key(app: &str) -> String {
    let Ok(full) = std::fs::canonicalize(app) else { return app.to_string() };
    let mut s = full.to_string_lossy().into_owned();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    if cfg!(windows) {
        s = s.replace('\\', "/").to_lowercase();
    }
    s.trim_end_matches('/').to_string()
}

/// The `storage` capability's value (an object, `caps.rs`):
/// - `{"app": "<the application's name or folder>", "quota": n}`: `<data root>/<app>-<hash>/IndexedDB`, the
///   application's own data folder, made here so that hosts need no code of their own;
/// - `{"dir": "<absolute folder>", "quota": n}`: that folder;
/// - `{"memory": true, "quota": n}`, or `{}` (`capability storage` alone): kept in the process only.
///
/// Under the folder, each origin a folder of its own. The quota (bytes, per origin) is 512 MB when not given.
pub fn storage_from(value: &crate::json::Json) -> Result<Storage, ()> {
    let quota = match value.get("quota") {
        None => DEFAULT_QUOTA,
        Some(q) => {
            let q = q.num().ok_or(())?;
            if !(q >= 0.0) {
                return Err(());
            }
            q.min(u64::MAX as f64) as u64
        }
    };
    let dir = value.get("dir").map(|d| d.str().ok_or(())).transpose()?;
    let app = value.get("app").map(|d| d.str().ok_or(())).transpose()?;
    let memory = value.get("memory").map(|m| m.bool().ok_or(())).transpose()?.unwrap_or(false);
    let count = dir.is_some() as u8 + app.is_some() as u8 + memory as u8;
    if count > 1 {
        return Err(());
    }
    if let Some(d) = dir {
        if d.is_empty() || !Path::new(d).is_absolute() {
            return Err(());
        }
        return Ok(Storage { dir: Some(PathBuf::from(d)), quota });
    }
    if let Some(a) = app {
        if a.is_empty() {
            return Err(());
        }
        let root = data_root().ok_or(())?;
        // `<its last name>-<hash of the whole>`: readable, and two applications of one name apart
        let key = app_key(a);
        let label = folder_name(key.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(&key));
        let folder = format!("{}-{:016x}", label.rsplit_once('-').map_or(label.as_str(), |x| x.0), journal::fnv1a(key.as_bytes()));
        return Ok(Storage { dir: Some(root.join(folder).join("IndexedDB")), quota });
    }
    Ok(Storage { dir: None, quota })
}

impl Drop for IdbWorld {
    fn drop(&mut self) {
        let id = self.id;
        let _ = std::panic::catch_unwind(|| state().world_gone(id));
    }
}

/// The origin of a URL as storage keys it ("scheme://host[:port]", "file://" for every file), None when opaque.
pub fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let colon = url.find(':')?;
    let scheme = url[..colon].to_ascii_lowercase();
    if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.') {
        return None;
    }
    let rest = &url[colon + 1..];
    if scheme == "blob" {
        return origin_of(rest);
    }
    if scheme == "file" {
        return Some("file://".into());
    }
    if matches!(scheme.as_str(), "about" | "data" | "javascript" | "blob" | "mailto") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host_port = authority.rsplit('@').next()?;
    if host_port.is_empty() {
        return None;
    }
    let (host, port) = match host_port.rfind(':') {
        Some(i) if !host_port[i..].contains(']') => (&host_port[..i], &host_port[i + 1..]),
        _ => (host_port, ""),
    };
    if host.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || host.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let default = matches!((scheme.as_str(), port), ("http", "80") | ("https", "443") | ("ws", "80") | ("wss", "443"));
    let port = port.trim_start_matches('0');
    Some(if port.is_empty() || default { format!("{scheme}://{}", host.to_lowercase()) } else { format!("{scheme}://{}:{port}", host.to_lowercase()) })
}

/// An origin's folder name: what of it is plainly safe, then its hash (two origins never share a folder).
pub fn folder_name(origin: &str) -> String {
    let mut prefix: String = origin
        .chars()
        .map(|c| c.to_ascii_lowercase()).map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' { c } else { '_' })
        .take(48)
        .collect();
    while prefix.ends_with('.') {
        prefix.pop();
    }
    format!("{prefix}-{:016x}", journal::fnv1a(origin.as_bytes()))
}

/// The top-level `href` of a `__lily_load` message (its first level only).
pub fn load_href(json: &str) -> Option<String> {
    let b = json.as_bytes();
    let mut p = 0;
    let ws = |p: &mut usize| {
        while *p < b.len() && (b[*p] as char).is_ascii_whitespace() {
            *p += 1;
        }
    };
    ws(&mut p);
    if b.get(p) != Some(&b'{') {
        return None;
    }
    p += 1;
    loop {
        ws(&mut p);
        if b.get(p) == Some(&b'}') {
            return None;
        }
        let k = json_string(b, &mut p)?;
        ws(&mut p);
        if b.get(p) != Some(&b':') {
            return None;
        }
        p += 1;
        ws(&mut p);
        if k == "href" {
            return json_string(b, &mut p);
        }
        skip_json(b, &mut p)?;
        ws(&mut p);
        match b.get(p) {
            Some(b',') => p += 1,
            _ => return None,
        }
    }
}

fn json_string(b: &[u8], p: &mut usize) -> Option<String> {
    if b.get(*p) != Some(&b'"') {
        return None;
    }
    *p += 1;
    let mut units: Vec<u16> = Vec::new();
    let mut raw = Vec::new();
    let flush = |raw: &mut Vec<u8>, units: &mut Vec<u16>| {
        units.extend(String::from_utf8_lossy(raw).encode_utf16());
        raw.clear();
    };
    loop {
        let c = *b.get(*p)?;
        *p += 1;
        match c {
            b'"' => {
                flush(&mut raw, &mut units);
                return Some(String::from_utf16_lossy(&units));
            }
            b'\\' => {
                flush(&mut raw, &mut units);
                let e = *b.get(*p)?;
                *p += 1;
                units.push(match e {
                    b'"' => b'"' as u16,
                    b'\\' => b'\\' as u16,
                    b'/' => b'/' as u16,
                    b'b' => 8,
                    b'f' => 12,
                    b'n' => 10,
                    b'r' => 13,
                    b't' => 9,
                    b'u' => {
                        let h = std::str::from_utf8(b.get(*p..*p + 4)?).ok()?;
                        *p += 4;
                        u16::from_str_radix(h, 16).ok()?
                    }
                    _ => return None,
                });
            }
            _ => raw.push(c),
        }
    }
}

/// Skips one JSON value (iteratively: nesting costs no stack).
fn skip_json(b: &[u8], p: &mut usize) -> Option<()> {
    let mut depth = 0usize;
    loop {
        while *p < b.len() && (b[*p] as char).is_ascii_whitespace() {
            *p += 1;
        }
        match *b.get(*p)? {
            b'"' => {
                json_string(b, p)?;
            }
            b'{' | b'[' => {
                depth += 1;
                *p += 1;
                continue;
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                *p += 1;
            }
            b',' | b':' => {
                *p += 1;
                continue;
            }
            _ => {
                while *p < b.len() && !matches!(b[*p], b',' | b'}' | b']' | b':') && !(b[*p] as char).is_ascii_whitespace() {
                    *p += 1;
                }
            }
        }
        if depth == 0 {
            return Some(());
        }
    }
}

// ---- The process's databases. ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    ReadOnly,
    ReadWrite,
    VersionChange,
}

/// Where a database lives: a folder of the disk, or a key of memory.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Place {
    Dir(PathBuf),
    Memory(String),
}

struct Database {
    place: Place,
    quota: u64,
    data: Data,
    /// its file once it has one (Dir), and the file chosen for it
    journal: Option<Journal>,
    path: Option<PathBuf>,
    /// the lock of a database whose file does not exist yet
    lock: Option<std::fs::File>,
    /// whether a transaction ever committed it (a database being made has not)
    exists: bool,
    conns: Vec<u64>,
    /// its unfinished transactions, in the order they were made
    queue: Vec<u64>,
}

struct Conn {
    db: u64,
    world: u64,
    close_pending: bool,
}

struct Txn {
    db: u64,
    conn: u64,
    world: u64,
    mode: Mode,
    scope: Vec<u32>,
    running: bool,
    strict: bool,
    undo: Vec<Undo>,
    redo: Writer,
}

#[derive(Default)]
struct State {
    next: u64,
    dbs: HashMap<u64, Database>,
    by_name: HashMap<(Place, Vec<u16>), u64>,
    conns: HashMap<u64, Conn>,
    txns: HashMap<u64, Txn>,
    /// bytes of a folder's database files not loaded (cached until one loads, unloads or goes)
    unloaded: HashMap<PathBuf, u64>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Guard(std::sync::MutexGuard<'static, Option<State>>);
impl std::ops::Deref for Guard {
    type Target = State;
    fn deref(&self) -> &State {
        self.0.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for Guard {
    fn deref_mut(&mut self) -> &mut State {
        self.0.as_mut().unwrap()
    }
}

fn state() -> Guard {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(State { next: 1, ..Default::default() });
    }
    Guard(g)
}

fn err(name: &'static str, message: &str) -> IdbError {
    IdbError::new(name, message)
}

fn is_db_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".lfidb") else { return false };
    let (hash, n) = stem.split_once('-').unwrap_or((stem, ""));
    hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) && n.bytes().all(|b| b.is_ascii_digit())
}

impl State {
    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn place(world: &IdbWorld, frame: &[u16]) -> Result<(Place, u64), IdbError> {
        let storage = world.storage().ok_or_else(|| err("SecurityError", "this page has no storage"))?;
        let top = world.top_origin.as_ref().ok_or_else(|| err("SecurityError", "this page's origin is opaque"))?;
        let frame = if frame.is_empty() {
            None
        } else {
            let f = String::from_utf16(frame).map_err(|_| err("SecurityError", "an opaque origin"))?;
            let o = origin_of(&f).filter(|o| *o == f).ok_or_else(|| err("SecurityError", "an opaque origin"))?;
            (o != *top).then_some(o)
        };
        Ok(match &storage.dir {
            Some(dir) => {
                let mut d = dir.join(folder_name(top));
                if let Some(f) = &frame {
                    d = d.join("partitions").join(folder_name(f));
                }
                (Place::Dir(d), storage.quota)
            }
            None => (Place::Memory(format!("{top}\u{0}{}", frame.as_deref().unwrap_or(""))), storage.quota),
        })
    }

    /// Bytes the place holds against its quota.
    fn usage(&mut self, place: &Place) -> u64 {
        let loaded: u64 = self.dbs.values().filter(|d| d.place == *place).map(|d| d.data.live).sum();
        let Place::Dir(dir) = place else { return loaded };
        if !self.unloaded.contains_key(dir) {
            let loaded_paths: Vec<PathBuf> = self.dbs.values().filter(|d| d.place == *place).filter_map(|d| d.path.clone()).collect();
            let mut total = 0u64;
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let name = e.file_name();
                    if is_db_file(&name.to_string_lossy()) && !loaded_paths.contains(&e.path()) {
                        total += e.metadata().map(|m| m.len()).unwrap_or(0);
                    }
                }
            }
            self.unloaded.insert(dir.clone(), total);
        }
        loaded + self.unloaded[dir]
    }

    fn forget_usage(&mut self, place: &Place) {
        if let Place::Dir(d) = place {
            self.unloaded.remove(d);
        }
    }

    /// The database `name` of a place: loaded (from its file) or, with `create`, made new (version 0, no file yet).
    fn load(&mut self, place: &Place, quota: u64, name: &[u16], create: bool) -> Result<Option<u64>, IdbError> {
        if let Some(&id) = self.by_name.get(&(place.clone(), name.to_vec())) {
            return Ok(Some(id));
        }
        let mut db = match place {
            Place::Memory(_) => {
                if !create {
                    return Ok(None);
                }
                Database { place: place.clone(), quota, data: Data::default(), journal: None, path: None, lock: None, exists: false, conns: vec![], queue: vec![] }
            }
            Place::Dir(dir) => {
                let mut chosen = None;
                for n in 0..journal::MAX_CANDIDATES {
                    let path = journal::candidate(dir, name, n);
                    if !path.exists() {
                        if !create {
                            return Ok(None);
                        }
                        chosen = Some((path, None));
                        break;
                    }
                    match journal::peek(&path) {
                        Some((n, _)) if n == name => {
                            chosen = Some((path.clone(), Some(Journal::open(&path)?)));
                            break;
                        }
                        Some(_) => continue,
                        None => return Err(err("UnknownError", "the database's file is damaged")),
                    }
                }
                let Some((path, opened)) = chosen else { return Err(err("UnknownError", "too many databases share a name's hash")) };
                match opened {
                    Some((j, data)) => Database {
                        place: place.clone(),
                        quota,
                        data,
                        journal: Some(j),
                        path: Some(path),
                        lock: None,
                        exists: true,
                        conns: vec![],
                        queue: vec![],
                    },
                    None => {
                        std::fs::create_dir_all(dir).map_err(|e| err("UnknownError", &format!("the storage folder could not be made ({:?})", e.kind())))?;
                        let lock = journal::lock(&path)?;
                        Database { place: place.clone(), quota, data: Data::default(), journal: None, path: Some(path), lock: Some(lock), exists: false, conns: vec![], queue: vec![] }
                    }
                }
            }
        };
        if !db.exists {
            db.data.name = name.to_vec();
        }
        let id = self.id();
        self.by_name.insert((place.clone(), name.to_vec()), id);
        self.dbs.insert(id, db);
        self.forget_usage(place);
        Ok(Some(id))
    }

    /// Unloads a database nothing uses (its file closed, its lock given back); one never committed goes entirely.
    fn maybe_unload(&mut self, id: u64) {
        let Some(db) = self.dbs.get(&id) else { return };
        if !db.conns.is_empty() || !db.queue.is_empty() {
            return;
        }
        if matches!(db.place, Place::Memory(_)) && db.exists {
            return;
        }
        let db = self.dbs.remove(&id).unwrap();
        self.by_name.remove(&(db.place.clone(), db.data.name.clone()));
        self.forget_usage(&db.place);
        if !db.exists
            && let Some(path) = &db.path
        {
            let lock_path = journal::lock_path(path);
            drop(db);
            let _ = std::fs::remove_file(lock_path);
        }
    }

    fn conn(&self, world: u64, id: u64) -> Result<&Conn, IdbError> {
        self.conns.get(&id).filter(|c| c.world == world).ok_or_else(|| err("InvalidStateError", "the connection is closed"))
    }

    /// A transaction of this world that is running.
    fn txn(&self, world: u64, id: u64) -> Result<&Txn, IdbError> {
        let t = self.txns.get(&id).filter(|t| t.world == world).ok_or_else(|| err("TransactionInactiveError", "the transaction has finished"))?;
        if !t.running {
            return Err(err("TransactionInactiveError", "the transaction has not started"));
        }
        Ok(t)
    }

    fn in_scope(&self, world: u64, txn: u64, store: u32, write: bool) -> Result<(), IdbError> {
        let t = self.txn(world, txn)?;
        if write && t.mode == Mode::ReadOnly {
            return Err(err("ReadOnlyError", "the transaction is read-only"));
        }
        if t.mode != Mode::VersionChange && !t.scope.contains(&store) {
            return Err(err("NotFoundError", "the object store is not in the transaction's scope"));
        }
        Ok(())
    }

    fn can_start(&self, db: &Database, txn: u64) -> Result<bool, u64> {
        let t = &self.txns[&txn];
        for &other in &db.queue {
            if other == txn {
                return Ok(true);
            }
            let o = &self.txns[&other];
            let overlap = t.mode == Mode::VersionChange || o.mode == Mode::VersionChange || t.scope.iter().any(|s| o.scope.contains(s));
            if overlap && (t.mode != Mode::ReadOnly || o.mode != Mode::ReadOnly) {
                return Err(o.world);
            }
        }
        Ok(true)
    }

    fn finish(&mut self, txn: u64) {
        if let Some(t) = self.txns.remove(&txn)
            && let Some(db) = self.dbs.get_mut(&t.db)
        {
            db.queue.retain(|&x| x != txn);
        }
    }

    fn abort(&mut self, txn: u64) {
        let Some(t) = self.txns.get_mut(&txn) else { return };
        let undo = std::mem::take(&mut t.undo);
        let db = t.db;
        if let Some(d) = self.dbs.get_mut(&db) {
            for u in undo.into_iter().rev() {
                d.data.undo(u);
            }
        }
        self.finish(txn);
    }

    fn commit(&mut self, txn: u64) -> Result<(), IdbError> {
        let t = self.txns.get_mut(&txn).unwrap();
        let payload = std::mem::take(&mut t.redo.b);
        let strict = t.strict;
        let dbid = t.db;
        let d = self.dbs.get_mut(&dbid).unwrap();
        let mut result = Ok(());
        if !payload.is_empty() && d.data.version > 0 {
            if let Some(path) = d.path.clone() {
                result = match d.journal.as_mut() {
                    Some(j) => j.append(&payload, strict),
                    None => {
                        let mut first = Writer::default();
                        first.u8(op::META).units(&d.data.name).f64(d.data.version as f64);
                        first.b.extend_from_slice(&payload);
                        let lock = d.lock.take().ok_or_else(|| err("UnknownError", "the database's lock is gone"));
                        lock.and_then(|lock| Journal::create(&path, lock, &first.b)).map(|j| d.journal = Some(j))
                    }
                };
            }
        }
        if let Err(e) = result {
            self.abort(txn);
            return Err(e);
        }
        let d = self.dbs.get_mut(&dbid).unwrap();
        if d.data.version > 0 {
            d.exists = true;
        }
        // compaction: the file holds much more than the live data, or more than the quota
        if let Some(j) = d.journal.as_mut() {
            let live = d.data.live + 4096;
            if (j.len > (1 << 20) && j.len > 2 * live) || (j.len > d.quota && j.len > live + (64 << 10)) {
                let _ = j.compact(&d.data);
            }
        }
        self.finish(txn);
        Ok(())
    }

    fn world_gone(&mut self, world: u64) {
        let txns: Vec<u64> = self.txns.iter().filter(|(_, t)| t.world == world).map(|(&id, _)| id).collect();
        for t in txns {
            self.abort(t);
        }
        let conns: Vec<u64> = self.conns.iter().filter(|(_, c)| c.world == world).map(|(&id, _)| id).collect();
        for c in conns {
            self.close(c);
        }
    }

    fn close(&mut self, conn: u64) {
        let Some(c) = self.conns.remove(&conn) else { return };
        let txns: Vec<u64> = self.txns.iter().filter(|(_, t)| t.conn == conn).map(|(&id, _)| id).collect();
        for t in txns {
            self.abort(t);
        }
        if let Some(d) = self.dbs.get_mut(&c.db) {
            d.conns.retain(|&x| x != conn);
        }
        self.maybe_unload(c.db);
    }

    /// The other connections of a connection's (or a name's) database: this world's open ones, the other worlds'
    /// open ones, and all (closing included).
    fn others(&self, db: &Database, conn: u64, world: u64, w: &mut Writer) {
        let open: Vec<u64> = db.conns.iter().copied().filter(|&c| c != conn && !self.conns[&c].close_pending).collect();
        let mine: Vec<u64> = open.iter().copied().filter(|c| self.conns[c].world == world).collect();
        w.u32(mine.len() as u32);
        for c in &mine {
            w.id(*c);
        }
        w.u32((open.len() - mine.len()) as u32);
        w.u32(db.conns.iter().filter(|&&c| c != conn).count() as u32);
    }

    fn schema(&self, d: &Database, w: &mut Writer) {
        w.f64(d.data.version as f64);
        w.u32(d.data.stores.len() as u32);
        for s in &d.data.stores {
            w.u32(s.id).units(&s.name);
            db::write_key_path(w, &s.key_path);
            w.u8(s.auto_increment as u8);
            w.u32(s.indexes.len() as u32);
            for i in &s.indexes {
                w.u32(i.id).units(&i.name);
                db::write_key_path(w, &i.key_path);
                w.u8(i.unique as u8).u8(i.multi_entry as u8);
            }
        }
    }

    fn data_mut(&mut self, txn: u64) -> (&mut Data, &mut Txn, u64) {
        let t = self.txns.get_mut(&txn).unwrap();
        let dbid = t.db;
        let d = self.dbs.get_mut(&dbid).unwrap();
        (&mut d.data, t, d.quota)
    }

    fn dispatch(&mut self, world: &IdbWorld, code: u32, r: &mut Reader, w: &mut Writer) -> Result<(), IdbError> {
        let me = world.id;
        match code {
            // STORAGE_INFO(frame) -> available, usage, quota
            1 => {
                let frame = r.units()?;
                match Self::place(world, &frame) {
                    Ok((place, quota)) => {
                        let usage = self.usage(&place);
                        w.u8(1).f64(usage as f64).f64(quota as f64);
                    }
                    Err(_) => {
                        w.u8(0).f64(0.0).f64(0.0);
                    }
                }
            }
            // OPEN(frame, name, version or -1) -> conn, database version, version to reach, schema
            2 => {
                let frame = r.units()?;
                let name = r.units()?;
                let asked = r.f64()?;
                let (place, quota) = Self::place(world, &frame)?;
                let id = self.load(&place, quota, &name, true)?.unwrap();
                let version = self.dbs[&id].data.version;
                if asked >= 0.0 && (asked as u64) < version {
                    self.maybe_unload(id);
                    return Err(err("VersionError", "the requested version is less than the database's"));
                }
                let target = if asked >= 0.0 { asked as u64 } else if version == 0 { 1 } else { version };
                let conn = self.id();
                self.conns.insert(conn, Conn { db: id, world: me, close_pending: false });
                self.dbs.get_mut(&id).unwrap().conns.push(conn);
                w.id(conn).f64(version as f64).f64(target as f64);
                self.schema(&self.dbs[&id], w);
            }
            // OTHERS(conn)
            3 => {
                let conn = r.id()?;
                let db = self.conn(me, conn)?.db;
                self.others(&self.dbs[&db], conn, me, w);
            }
            // UPGRADE(conn, version) -> txn
            4 => {
                let conn = r.id()?;
                let version = r.f64()?;
                let dbid = self.conn(me, conn)?.db;
                let d = &self.dbs[&dbid];
                if d.conns.len() != 1 || !d.queue.is_empty() {
                    return Err(err("InvalidStateError", "other connections are still open"));
                }
                if !(1.0..9007199254740992.0).contains(&version) || version.fract() != 0.0 {
                    return Err(err("TypeError", "the version is not valid"));
                }
                let txn = self.id();
                let d = self.dbs.get_mut(&dbid).unwrap();
                let old = d.data.version;
                d.data.version = version as u64;
                let mut redo = Writer::default();
                redo.u8(op::VERSION).f64(version);
                d.queue.push(txn);
                self.txns.insert(txn, Txn {
                    db: dbid,
                    conn,
                    world: me,
                    mode: Mode::VersionChange,
                    scope: vec![],
                    running: true,
                    strict: false,
                    undo: vec![Undo::Version { old }],
                    redo,
                });
                w.id(txn);
            }
            // CLOSE_PENDING(conn)
            5 => {
                let conn = r.id()?;
                self.conn(me, conn)?;
                self.conns.get_mut(&conn).unwrap().close_pending = true;
            }
            // CLOSE(conn)
            6 => {
                let conn = r.id()?;
                self.conn(me, conn)?;
                self.close(conn);
            }
            // DELETE_INFO(frame, name) -> exists, version, others
            7 => {
                let frame = r.units()?;
                let name = r.units()?;
                let (place, quota) = Self::place(world, &frame)?;
                match self.by_name.get(&(place.clone(), name.clone())).copied() {
                    Some(id) => {
                        let d = &self.dbs[&id];
                        w.u8(d.exists as u8).f64(d.data.version as f64);
                        self.others(d, 0, me, w);
                    }
                    None => {
                        let version = match &place {
                            Place::Dir(dir) => (0..journal::MAX_CANDIDATES)
                                .map(|n| journal::candidate(dir, &name, n))
                                .take_while(|p| p.exists())
                                .find_map(|p| journal::peek(&p).filter(|(n, _)| *n == name).map(|x| x.1)),
                            Place::Memory(_) => None,
                        };
                        let _ = quota;
                        w.u8(version.is_some() as u8).f64(version.unwrap_or(0) as f64).u32(0).u32(0).u32(0);
                    }
                }
            }
            // DELETE(frame, name) -> old version
            8 => {
                let frame = r.units()?;
                let name = r.units()?;
                let (place, _) = Self::place(world, &frame)?;
                let mut old = 0u64;
                if let Some(id) = self.by_name.get(&(place.clone(), name.clone())).copied() {
                    if !self.dbs[&id].conns.is_empty() {
                        return Err(err("InvalidStateError", "the database still has connections"));
                    }
                    let d = self.dbs.remove(&id).unwrap();
                    self.by_name.remove(&(place.clone(), name.clone()));
                    old = if d.exists { d.data.version } else { 0 };
                    if let Some(j) = d.journal {
                        j.remove()?;
                    } else if let Some(path) = &d.path {
                        let lock_path = journal::lock_path(path);
                        drop(d.lock);
                        let _ = std::fs::remove_file(lock_path);
                    }
                } else if let Place::Dir(dir) = &place {
                    for n in 0..journal::MAX_CANDIDATES {
                        let path = journal::candidate(dir, &name, n);
                        if !path.exists() {
                            break;
                        }
                        let peeked = journal::peek(&path);
                        if peeked.as_ref().is_some_and(|(n, _)| *n != name) {
                            continue;
                        }
                        // ours, or damaged at our place: removed under its lock
                        let lock = journal::lock(&path)?;
                        old = peeked.map_or(0, |x| x.1);
                        std::fs::remove_file(&path).map_err(|e| err("UnknownError", &format!("the database's file could not be removed ({:?})", e.kind())))?;
                        drop(lock);
                        let _ = std::fs::remove_file(journal::lock_path(&path));
                        break;
                    }
                }
                self.forget_usage(&place);
                w.f64(old as f64);
            }
            // DATABASES(frame) -> n, (name, version)*
            9 => {
                let frame = r.units()?;
                let (place, _) = Self::place(world, &frame)?;
                let mut list: Vec<(Vec<u16>, u64)> = Vec::new();
                for d in self.dbs.values().filter(|d| d.place == place && d.exists && d.data.version > 0) {
                    list.push((d.data.name.clone(), d.data.version));
                }
                if let Place::Dir(dir) = &place
                    && let Ok(entries) = std::fs::read_dir(dir)
                {
                    let loaded: Vec<PathBuf> = self.dbs.values().filter(|d| d.place == place).filter_map(|d| d.path.clone()).collect();
                    for e in entries.flatten() {
                        if !is_db_file(&e.file_name().to_string_lossy()) || loaded.contains(&e.path()) {
                            continue;
                        }
                        if let Some((name, version)) = journal::peek(&e.path())
                            && version > 0
                        {
                            list.push((name, version));
                        }
                    }
                }
                list.sort();
                w.u32(list.len() as u32);
                for (n, v) in list {
                    w.units(&n).f64(v as f64);
                }
            }
            // TXN_NEW(conn, mode, strict, n, stores) -> txn
            10 => {
                let conn = r.id()?;
                let mode = match r.u8()? {
                    0 => Mode::ReadOnly,
                    1 => Mode::ReadWrite,
                    _ => return Err(err("TypeError", "not a transaction mode")),
                };
                let strict = r.u8()? == 1;
                let n = r.u32()? as usize;
                let c = self.conn(me, conn)?;
                if c.close_pending {
                    return Err(err("InvalidStateError", "the connection is closing"));
                }
                let dbid = c.db;
                let mut scope = Vec::with_capacity(n.min(256));
                for _ in 0..n {
                    let s = r.u32()?;
                    self.dbs[&dbid].data.store(s)?;
                    scope.push(s);
                }
                let txn = self.id();
                self.txns.insert(txn, Txn { db: dbid, conn, world: me, mode, scope, running: false, strict, undo: vec![], redo: Writer::default() });
                self.dbs.get_mut(&dbid).unwrap().queue.push(txn);
                w.id(txn);
            }
            // TXN_START(txn) -> 1 started, 0 waits for this world, 2 waits for another
            11 => {
                let txn = r.id()?;
                let t = self.txns.get(&txn).filter(|t| t.world == me).ok_or_else(|| err("InvalidStateError", "no such transaction"))?;
                if t.running {
                    w.u8(1);
                } else {
                    match self.can_start(&self.dbs[&t.db], txn) {
                        Ok(_) => {
                            self.txns.get_mut(&txn).unwrap().running = true;
                            w.u8(1);
                        }
                        Err(other) => {
                            w.u8(if other == me { 0 } else { 2 });
                        }
                    }
                }
            }
            // TXN_COMMIT(txn)
            12 => {
                let txn = r.id()?;
                self.txn(me, txn)?;
                self.commit(txn)?;
            }
            // TXN_ABORT(txn)
            13 => {
                let txn = r.id()?;
                if self.txns.get(&txn).is_some_and(|t| t.world == me) {
                    self.abort(txn);
                }
            }
            // SCHEMA(conn)
            14 => {
                let conn = r.id()?;
                let db = self.conn(me, conn)?.db;
                self.schema(&self.dbs[&db], w);
            }
            // CREATE_STORE(txn, name, key path, auto) -> id
            20 => {
                let txn = r.id()?;
                let name = r.units()?;
                let path = db::read_key_path(r)?;
                let auto = r.u8()? != 0;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                if data.stores.iter().any(|s| s.name == name) {
                    return Err(err("ConstraintError", "an object store of that name exists"));
                }
                let id = data.next_store;
                data.create_store(id, name.clone(), path.clone(), auto);
                t.undo.push(Undo::CreateStore { store: id });
                t.redo.u8(op::CREATE_STORE).u32(id).units(&name);
                db::write_key_path(&mut t.redo, &path);
                t.redo.u8(auto as u8);
                w.u32(id);
            }
            // DELETE_STORE(txn, store)
            21 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                let at = data.store_at(store).ok_or_else(|| err("NotFoundError", "no such object store"))?;
                let s = data.stores.remove(at);
                data.live = data.live.saturating_sub(s.records.iter().map(|(k, v)| k.len() as u64 + v.len() as u64 + db::RECORD_OVERHEAD).sum());
                t.undo.push(Undo::DeleteStore { store: s, at });
                t.redo.u8(op::DELETE_STORE).u32(store);
            }
            // RENAME_STORE(txn, store, name)
            22 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let name = r.units()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                if data.stores.iter().any(|s| s.name == name && s.id != store) {
                    return Err(err("ConstraintError", "an object store of that name exists"));
                }
                let at = data.store_at(store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                let old = std::mem::replace(&mut data.stores[at].name, name.clone());
                t.undo.push(Undo::RenameStore { store, old });
                t.redo.u8(op::RENAME_STORE).u32(store).units(&name);
            }
            // CREATE_INDEX(txn, store, name, key path, unique, multi) -> id, constraint failed
            23 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let name = r.units()?;
                let path = db::read_key_path(r)?;
                let unique = r.u8()? != 0;
                let multi = r.u8()? != 0;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                if data.store(store)?.indexes.iter().any(|i| i.name == name) {
                    return Err(err("ConstraintError", "an index of that name exists"));
                }
                let id = data.next_index;
                let ok = data.create_index(store, id, name.clone(), path.clone(), unique, multi)?;
                t.undo.push(Undo::CreateIndex { store, index: id });
                t.redo.u8(op::CREATE_INDEX).u32(store).u32(id).units(&name);
                db::write_key_path(&mut t.redo, &path);
                t.redo.u8(unique as u8).u8(multi as u8);
                w.u32(id).u8(!ok as u8);
            }
            // DELETE_INDEX(txn, store, index)
            24 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = r.u32()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                let s = data.stores.iter_mut().find(|s| s.id == store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                let at = s.indexes.iter().position(|i| i.id == index).ok_or_else(|| err("NotFoundError", "no such index"))?;
                let ix = s.indexes.remove(at);
                t.undo.push(Undo::DeleteIndex { store, index: ix, at });
                t.redo.u8(op::DELETE_INDEX).u32(store).u32(index);
            }
            // RENAME_INDEX(txn, store, index, name)
            25 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = r.u32()?;
                let name = r.units()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn);
                let s = data.stores.iter_mut().find(|s| s.id == store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                if s.indexes.iter().any(|i| i.name == name && i.id != index) {
                    return Err(err("ConstraintError", "an index of that name exists"));
                }
                let ix = s.indexes.iter_mut().find(|i| i.id == index).ok_or_else(|| err("InvalidStateError", "no such index"))?;
                let old = std::mem::replace(&mut ix.name, name.clone());
                t.undo.push(Undo::RenameIndex { store, index, old });
                t.redo.u8(op::RENAME_INDEX).u32(store).u32(index).units(&name);
            }
            // GENERATE_KEY(txn, store) -> key (a number)
            30 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.in_scope(me, txn, store, true)?;
                let (data, t, _) = self.data_mut(txn);
                match data.generate(store)? {
                    None => return Err(err("ConstraintError", "the key generator has reached its maximum")),
                    Some((k, old)) => {
                        t.undo.push(Undo::Generator { store, old });
                        t.redo.u8(op::GENERATOR).u32(store).f64(k + 1.0);
                        w.f64(k);
                    }
                }
            }
            // PUT(txn, store, key, value, no overwrite)
            31 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let k = db::read_key(r)?;
                let v = r.bytes()?;
                let no_overwrite = r.u8()? != 0;
                self.in_scope(me, txn, store, true)?;
                if value::scan(v).is_none() {
                    return Err(err("DataError", "malformed value"));
                }
                let place = self.dbs[&self.txns[&txn].db].place.clone();
                let usage = self.usage(&place);
                let (data, t, quota) = self.data_mut(txn);
                let existing = data.store(store)?.records.get(&k).map(|old| old.len() as u64 + k.len() as u64 + db::RECORD_OVERHEAD);
                if no_overwrite && existing.is_some() {
                    return Err(err("ConstraintError", "a record with that key exists"));
                }
                if data.unique_conflict(store, &k, v)? {
                    return Err(err("ConstraintError", "a unique index already has that key"));
                }
                let cost = k.len() as u64 + v.len() as u64 + db::RECORD_OVERHEAD;
                if usage.saturating_sub(existing.unwrap_or(0)) + cost > quota {
                    return Err(err("QuotaExceededError", "the origin's storage quota is exceeded"));
                }
                let old = data.set_record(store, &k, Some(v.to_vec()));
                t.undo.push(Undo::Record { store, key: k.clone(), old });
                t.redo.u8(op::PUT).u32(store).bytes(&k).bytes(v);
                if let Some(old) = data.bump_generator(store, &k) {
                    t.undo.push(Undo::Generator { store, old });
                    let g = data.store(store)?.generator;
                    t.redo.u8(op::GENERATOR).u32(store).f64(g);
                }
            }
            // GET(txn, store, index, range, what: 0 value, 1 primary key) -> found, bytes
            32 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = index_arg(r.u32()?);
                let range = KeyRange::read(r)?;
                let what = r.u8()?;
                self.in_scope(me, txn, store, false)?;
                let data = &self.dbs[&self.txns[&txn].db].data;
                match data.first(store, index, &range)? {
                    None => {
                        w.u8(0);
                    }
                    Some(f) => {
                        w.u8(1);
                        if what == 1 {
                            w.bytes(&f.primary_key);
                        } else {
                            w.bytes(data.value(store, &f.primary_key).map(|v| v.as_slice()).unwrap_or(&[]));
                        }
                    }
                }
            }
            // GET_ALL(txn, store, index, range, count, what: 0 values, 1 primary keys, 2 records; reverse)
            33 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = index_arg(r.u32()?);
                let range = KeyRange::read(r)?;
                let count = r.u32()?;
                let what = r.u8()?;
                let reverse = r.u8()? == 1;
                self.in_scope(me, txn, store, false)?;
                let data = &self.dbs[&self.txns[&txn].db].data;
                let found = data.all(store, index, &range, count, reverse)?;
                w.u32(found.len() as u32);
                for f in found {
                    match what {
                        1 => {
                            w.bytes(&f.primary_key);
                        }
                        2 => {
                            w.bytes(&f.key).bytes(&f.primary_key).bytes(data.value(store, &f.primary_key).map(|v| v.as_slice()).unwrap_or(&[]));
                        }
                        _ => {
                            w.bytes(data.value(store, &f.primary_key).map(|v| v.as_slice()).unwrap_or(&[]));
                        }
                    }
                }
            }
            // COUNT(txn, store, index, range)
            34 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = index_arg(r.u32()?);
                let range = KeyRange::read(r)?;
                self.in_scope(me, txn, store, false)?;
                let data = &self.dbs[&self.txns[&txn].db].data;
                w.f64(data.count(store, index, &range)? as f64);
            }
            // DELETE_RANGE(txn, store, range)
            35 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let range = KeyRange::read(r)?;
                self.in_scope(me, txn, store, true)?;
                let (data, t, _) = self.data_mut(txn);
                let removed = data.delete_range(store, &range)?;
                if !removed.is_empty() {
                    for (k, v) in removed {
                        t.undo.push(Undo::Record { store, key: k, old: Some(v) });
                    }
                    t.redo.u8(op::DELETE_RANGE).u32(store);
                    range.write(&mut t.redo);
                }
            }
            // CLEAR(txn, store)
            36 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.in_scope(me, txn, store, true)?;
                let (data, t, _) = self.data_mut(txn);
                let (records, indexes) = data.clear(store)?;
                t.undo.push(Undo::Clear { store, records, indexes });
                t.redo.u8(op::CLEAR).u32(store);
            }
            // CURSOR(txn, store, index, direction, range, position, osp, key, primary key, count, with value)
            37 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = index_arg(r.u32()?);
                let direction = match r.u8()? {
                    0 => Direction::Next,
                    1 => Direction::NextUnique,
                    2 => Direction::Prev,
                    _ => Direction::PrevUnique,
                };
                let range = KeyRange::read(r)?;
                let mut opt = || -> Result<Option<Vec<u8>>, IdbError> {
                    let b = r.bytes()?;
                    if b.is_empty() {
                        Ok(None)
                    } else if key::is_key(b) {
                        Ok(Some(b.to_vec()))
                    } else {
                        Err(err("DataError", "malformed key"))
                    }
                };
                let position = opt()?;
                let object_store_position = opt()?;
                let k = opt()?;
                let primary_key = opt()?;
                let count = r.u32()?;
                let with_value = r.u8()? == 1;
                self.in_scope(me, txn, store, false)?;
                let data = &self.dbs[&self.txns[&txn].db].data;
                let step = CursorStep { direction, range, position, object_store_position, key: k, primary_key, count };
                match data.iterate(store, index, &step)? {
                    None => {
                        w.u8(0);
                    }
                    Some(f) => {
                        w.u8(1).bytes(&f.key).bytes(&f.primary_key);
                        if with_value {
                            w.bytes(data.value(store, &f.primary_key).map(|v| v.as_slice()).unwrap_or(&[]));
                        }
                    }
                }
            }
            _ => return Err(err("NotSupportedError", "unknown operation")),
        }
        Ok(())
    }

    fn upgrading(&self, world: u64, txn: u64) -> Result<(), IdbError> {
        if self.txn(world, txn)?.mode != Mode::VersionChange {
            return Err(err("InvalidStateError", "not a version change transaction"));
        }
        Ok(())
    }
}

fn index_arg(i: u32) -> Option<u32> {
    (i != u32::MAX).then_some(i)
}

/// Runs one operation for a world: the response (status 0 and the answer, or 1 and an error's name and message).
pub fn call(world: &mut IdbWorld, code: u32, request: &[u8]) -> Vec<u8> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut w = Writer::default();
        w.u8(0);
        let mut r = Reader::new(request);
        let mut s = state();
        match s.dispatch(world, code, &mut r, &mut w) {
            Ok(()) => w.b,
            Err(e) => {
                let mut w = Writer::default();
                w.u8(1).text(e.name).text(&e.message);
                w.b
            }
        }
    }));
    result.unwrap_or_else(|_| {
        let mut w = Writer::default();
        w.u8(1).text("UnknownError").text("the storage failed");
        w.b
    })
}

impl IdbWorld {
    /// The C glue's entry: the response, kept in the world until the next call.
    pub fn call_out(&mut self, code: u32, request: &[u8]) -> &[u8] {
        self.out = call(self, code, request);
        &self.out
    }
}

/// How many databases the process has loaded (tests, measurements).
pub fn loaded_databases() -> usize {
    state().dbs.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_what_storage_keys() {
        assert_eq!(origin_of("https://Example.COM/a/b?c#d").as_deref(), Some("https://example.com"));
        assert_eq!(origin_of("https://example.com:443/").as_deref(), Some("https://example.com"));
        assert_eq!(origin_of("http://user:pw@example.com:8080/x").as_deref(), Some("http://example.com:8080"));
        assert_eq!(origin_of("file:///C:/site/page.html").as_deref(), Some("file://"));
        assert_eq!(origin_of("blob:https://a.example/123").as_deref(), Some("https://a.example"));
        for opaque in ["about:blank", "about:srcdoc", "data:text/html,x", "javascript:1", "", "nonsense"] {
            assert_eq!(origin_of(opaque), None, "{opaque}");
        }
        let a = folder_name("https://example.com");
        assert!(a.starts_with("https___example.com-"));
        assert_ne!(folder_name("https://a.b"), folder_name("https://a_b"));
        assert!(folder_name("http://con").chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)));
    }

    #[test]
    fn the_load_message_gives_its_own_href_not_a_nested_one() {
        let m = r#"{"document":{"a":{"href":"https://evil.example/"}},"href":"https://good.example/p","name":"x"}"#;
        assert_eq!(load_href(m).as_deref(), Some("https://good.example/p"));
        assert_eq!(load_href(r#"{"href":"file:\/\/\/C:\/s\/p.html"}"#).as_deref(), Some("file:///C:/s/p.html"));
        assert_eq!(load_href(r#"{"name":"x"}"#), None);
    }

    #[test]
    fn the_storage_capability_reads_strictly() {
        use crate::json::Json;
        let parse = |t: &str| storage_from(&Json::parse(t).unwrap());
        let dir = if cfg!(windows) { r#"{"dir":"C:\\data\\idb","quota":1048576}"# } else { r#"{"dir":"/data/idb","quota":1048576}"# };
        assert_eq!(parse(dir).unwrap().quota, 1048576);
        assert_eq!(parse(r#"{"memory":true}"#).unwrap(), Storage { dir: None, quota: DEFAULT_QUOTA });
        assert_eq!(parse("{}").unwrap(), Storage { dir: None, quota: DEFAULT_QUOTA });
        assert!(parse(r#"{"dir":"relative/path"}"#).is_err(), "a relative folder is refused");
        assert!(parse(r#"{"dir":"/x","memory":true}"#).is_err());
        assert!(parse(r#"{"quota":-5}"#).is_err());
        assert!(parse(r#"{"memory":"yes"}"#).is_err());
        if data_root().is_some() {
            let a = parse(r#"{"app":"C:/Sites/My App"}"#).unwrap().dir.unwrap();
            let b = parse(r#"{"app":"C:/Sites/my app"}"#).unwrap().dir.unwrap();
            assert_ne!(a, b, "two applications never share a folder");
            assert!(a.ends_with("IndexedDB") && a.starts_with(data_root().unwrap()));
        }
    }
}
