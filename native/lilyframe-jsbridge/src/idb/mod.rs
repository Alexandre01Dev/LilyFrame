//! IndexedDB's engine for the bridge: the databases of a process, their connections, their transactions and their
//! storage, in Rust; the Web IDL surface (IDBFactory, requests, events, cursors) is JavaScript, `src/dom/js/
//! 0866-indexeddb.js`, which reaches this through one native function (`__dom.idb(op, ArrayBuffer)`, `lfdom_idb`).
//! Hosts write nothing for it: they declare the storage capability (`lfjs_set_capabilities`, its `storage` member).
//!
//! ## Threat model
//!
//! Not trusted:
//! - the page's JavaScript (it may be hostile). It cannot call `__dom` itself (the DOM's script takes it and deletes it
//!   before any page script runs), but it can replace the intrinsics the DOM's script uses (`ArrayBuffer.prototype.
//!   slice`, `DataView.prototype.*`...) and so forge every byte of every request that script sends here. Nothing in a
//!   request chooses where data goes: the place is the world's, fixed here; a request names a database (hashed), a
//!   connection or a transaction (checked against the world that made it), keys and values (bounded, scanned without
//!   trusting them). The page can call the host protocol's globals (`__lily_load`...) and change what the DOM believes
//!   its address is, not the origin storage takes (below);
//! - the files already on the disk: a database's file may be damaged, cut short or written to hurt (lengths that lie,
//!   cycles, deep nesting, operations on stores that do not exist, small values whose indexes would be huge).
//!
//! Protected:
//! - the data of other origins and other applications. A world's storage is one place: `<dir>/<origin folder>`, the
//!   origin taken from the address the host loaded (`lfjs_call("__lily_load")`, not the page's own call), the first
//!   one: once the host loads another origin in the world, it has no storage any more (`IdbWorld::host_loaded`). Every
//!   realm of a world shares it: the DOM gives an iframe's document a realm of its own only when it is of the same
//!   origin as its parent (`086-frames.js`); another origin's document is shown without anything of it running, its
//!   `<script>`s, its inline handlers and its javascript: links alike (`scriptlessDocuments`, 02-element.js), as a host
//!   must run such a page in a world of its own; so no code of another origin ever runs in a world. Each folder made
//!   here holds a marker of whom it belongs to (`.lilyframe-app`, `.lilyframe-origin`), checked before use; names are
//!   SHA-256's, not a hash a page could aim at another's. Memory-only storage is the application's (or the world's);
//! - the user's machine. The quota (per origin, the host's) counts what the databases keep, in memory and on the
//!   disk: records, index entries, names and key paths, a fixed cost per database and per file. What running
//!   transactions keep to undo and redo (data that was live, each record's original once, keys, operations) is bounded
//!   apart, by two quotas, so that a transaction may clear a full store and write it again: every method of `Txn` that
//!   lengthens them checks it (a range's bounds, a generator, a rename alike), and a commit writes its frame without
//!   copying it. Keys are bounded (`key::MAX_KEY_BYTES`), multiEntry keys too, each charged as it is made, so a small
//!   value cannot make a big index; a file is refused before it is read when it is far bigger than its quota, and its
//!   indexes are rebuilt within the quota. No name from script ever becomes a path. On Unix the store's folders are
//!   0700 and its files 0600;
//! - the process: every read of a message, a file or a value checks its bounds; nesting is bounded, and nothing on a
//!   page's word recurses; nothing panics across the C boundary (a panic is caught and becomes an UnknownError).
//!
//! Logs: nothing here prints a database's names, keys or values (errors carry a kind, never content).
//!
//! Known limits: two worlds of one process share a database's data and its locks, but a `versionchange` event is
//! delivered only to the connections of the world that asks; reads and writes of the disk run on the page's thread
//! under the process's lock (a compaction too); a database is kept whole in memory once opened (within its quota).

pub mod db;
pub mod journal;
pub mod key;
pub mod sha256;
pub mod value;
pub mod wire;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use db::{CursorStep, Data, Direction, KeyRange, Populated, Undo, op};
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

/// The storage a host gives a world: a folder (each origin a folder under it) or memory only, the application it is
/// (its marker on the disk, its memory's name), and a quota per origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Storage {
    pub dir: Option<PathBuf>,
    pub app: Option<String>,
    pub quota: u64,
}

pub const DEFAULT_QUOTA: u64 = 512 << 20;
/// What a database costs against the quota besides its contents (its file, its lock, their entries on the disk).
pub const DATABASE_OVERHEAD: u64 = 4096;
/// What any other file of an origin's folder costs besides its bytes.
pub const FILE_OVERHEAD: u64 = 1024;
/// The databases an origin may have.
pub const MAX_DATABASES: usize = 10_000;
/// The longest origin (scheme, host, port) the store takes.
const MAX_ORIGIN: usize = 2048;
const APP_MARKER: &str = ".lilyframe-app";
const ORIGIN_MARKER: &str = ".lilyframe-origin";

/// A world's side (kept on its DomWorld, dropped with it: its transactions abort, its connections close, its own
/// memory-only databases go).
pub struct IdbWorld {
    pub id: u64,
    /// The engine's world (`Lfjs`), whose capabilities (`world.rs`, `caps.rs`) say what storage it has.
    pub js: usize,
    /// The origin of the address the host loaded (None: opaque, never loaded, or another than the first: `host_loaded`).
    pub top_origin: Option<String>,
    /// The origin of the first address the host loaded in the world, which no later load changes (None: never loaded;
    /// Some(None): an opaque one, pinned as an origin with no storage); and whether it loaded another since (from then
    /// on the world has no storage: that page's scripts may have left code behind).
    pinned: Option<Option<String>>,
    strayed: bool,
    /// The storage capability as last read and what it gave (made once per declaration: the environment and the
    /// application's folder are read then, not at each operation).
    cache: Option<(crate::json::Json, Option<Storage>)>,
    out: Vec<u8>,
}

static NEXT_WORLD: AtomicU64 = AtomicU64::new(1);

impl Default for IdbWorld {
    fn default() -> IdbWorld {
        IdbWorld { id: NEXT_WORLD.fetch_add(1, Ordering::Relaxed), js: 0, top_origin: None, pinned: None, strayed: false, cache: None, out: Vec::new() }
    }
}

impl IdbWorld {
    /// The host loaded `href` in the world (its `__lily_load`): the world's storage is its origin's. The first origin
    /// is pinned: once the host loads another, the world has no storage any more, whatever it loads next, since its
    /// connections, transactions and JS state mix both pages' (the counter-verification's hardening; no host loads two
    /// pages of different origins in one world: FrogLight starts a process, the C# host a world, for each). An opaque
    /// first page pins too, as an origin of its own with no storage: no page loaded after it, of whatever origin,
    /// inherits a storage its leftovers could reach (two opaque pages are two origins, as in a browser).
    pub fn host_loaded(&mut self, href: Option<&str>) {
        let origin = href.and_then(origin_of);
        match &self.pinned {
            Some(Some(first)) => self.strayed |= origin.as_ref() != Some(first),
            Some(None) => self.strayed = true,
            None => self.pinned = Some(origin.clone()),
        }
        self.top_origin = if self.strayed { None } else { origin };
    }

    /// The storage the host granted (the `storage` capability), None when it granted none or a malformed one.
    pub fn storage(&mut self) -> Option<Storage> {
        let world = crate::world::World::of(self.js as *mut crate::Lfjs)?;
        let value = world.caps().get("storage")?.clone();
        if let Some((seen, storage)) = &self.cache
            && *seen == value
        {
            return storage.clone();
        }
        let storage = storage_from(&value).ok();
        self.cache = Some((value, storage.clone()));
        storage
    }
}

impl Drop for IdbWorld {
    fn drop(&mut self) {
        let id = self.id;
        let _ = std::panic::catch_unwind(|| state().world_gone(id));
    }
}

/// Where an application's data goes when its host names it (`{"app": ...}`): LILYFRAME_DATA (absolute), else the
/// system's per-user application data (Windows `%LOCALAPPDATA%\LilyFrame`, macOS `~/Library/Application Support/
/// LilyFrame`, elsewhere `$XDG_DATA_HOME/lilyframe` or `~/.local/share/lilyframe`).
pub fn data_root() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute());
    if std::env::var_os("LILYFRAME_DATA").is_some_and(|v| !v.is_empty()) {
        return var("LILYFRAME_DATA");
    }
    if cfg!(windows) {
        return var("LOCALAPPDATA").map(|p| p.join("LilyFrame"));
    }
    if cfg!(target_os = "macos") {
        return var("HOME").map(|p| p.join("Library").join("Application Support").join("LilyFrame"));
    }
    var("XDG_DATA_HOME").map(|p| p.join("lilyframe")).or_else(|| var("HOME").map(|p| p.join(".local").join("share").join("lilyframe")))
}

/// A `file:` URL's path, percent-decoded (a manifest's words have no spaces: hosts give a folder this way there).
fn file_url_path(u: &str) -> Option<String> {
    if !u.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("file://")) {
        return None;
    }
    let rest = &u[7..];
    let mut bytes = Vec::with_capacity(rest.len());
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())?;
            bytes.push(h);
            i += 3;
        } else {
            bytes.push(b[i]);
            i += 1;
        }
    }
    let mut s = String::from_utf8(bytes).ok()?;
    // file:///C:/x -> C:/x
    if cfg!(windows) && s.len() > 3 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s.remove(0);
    }
    Some(s)
}

/// An application's name as its folder is made from it: a folder of the disk the same whatever host names it (the
/// C# host's and FrogLight's spellings of one site differ: drive case, short names, separators, a file URL), any
/// other name as is.
fn app_key(app: &str) -> String {
    let app = file_url_path(app).unwrap_or_else(|| app.to_string());
    let Ok(full) = std::fs::canonicalize(&app) else { return app };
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
/// - `{"app": "<the application's name, folder or folder's file URL>", "quota": n}`: `<data root>/<its last name>-
///   <hash>/IndexedDB`, the application's own data folder, made here so that hosts need no code of their own;
/// - `{"dir": "<absolute folder>", "quota": n}`: that folder;
/// - `{"memory": true, "app": ...}`: kept in the process only, the application's (two applications of one process
///   never share it); `{"memory": true}` or `{}` (`capability storage` alone): the world's own, gone with it.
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
    if dir.is_some() && (app.is_some() || memory) {
        return Err(());
    }
    if let Some(d) = dir {
        if d.is_empty() || !Path::new(d).is_absolute() {
            return Err(());
        }
        return Ok(Storage { dir: Some(PathBuf::from(d)), app: None, quota });
    }
    let Some(a) = app else { return Ok(Storage { dir: None, app: None, quota }) };
    if a.is_empty() {
        return Err(());
    }
    let key = app_key(a);
    if memory {
        return Ok(Storage { dir: None, app: Some(key), quota });
    }
    let root = data_root().ok_or(())?;
    // `<its last name>-<hash of the whole>`: readable, and two applications of one name apart
    let last = key.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(&key);
    let folder = format!("{}-{}", label(last), sha256::name_hash(key.as_bytes()));
    Ok(Storage { dir: Some(root.join(folder).join("IndexedDB")), app: Some(key), quota })
}

/// What of a name is plainly safe in a folder's name (lower-case letters, digits, `.`, `-`, the rest `_`), 48 at most.
fn label(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' { c } else { '_' })
        .take(48)
        .collect();
    while s.ends_with('.') {
        s.pop();
    }
    s
}

/// An origin's folder name: what of it is plainly safe, then its hash (two origins never share a folder).
pub fn folder_name(origin: &str) -> String {
    format!("{}-{}", label(origin), sha256::name_hash(origin.as_bytes()))
}

fn scheme_of(url: &str) -> Option<(String, &str)> {
    let colon = url.find(':')?;
    let scheme = url[..colon].to_ascii_lowercase();
    if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.') {
        return None;
    }
    Some((scheme, &url[colon + 1..]))
}

/// The origin of a URL as storage keys it ("scheme://host[:port]", "file://" for every file), None when opaque. No
/// recursion: a blob URL's origin is its inner URL's, which cannot itself be a blob's.
pub fn origin_of(url: &str) -> Option<String> {
    let (mut scheme, mut rest) = scheme_of(url.trim())?;
    if scheme == "blob" {
        (scheme, rest) = scheme_of(rest)?;
        if scheme == "blob" {
            return None;
        }
    }
    if scheme == "file" {
        return Some("file://".into());
    }
    if matches!(scheme.as_str(), "about" | "data" | "javascript" | "mailto") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.len() > MAX_ORIGIN {
        return None;
    }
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

/// What a `__lily_load` message says to the native side, at its first level.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LoadSaid {
    /// The page's address; none when it is given twice (one reader must not see another address than the other).
    pub href: Option<String>,
    /// `"network": true`: the page is one from the web whose network is its app's (an Electron app's main process,
    /// lilyframe-host's electron.rs). False when it is said twice, as the two below.
    pub network: bool,
    /// `"noWebSecurity": true`: the page's app turned its window's web security off (Electron's `webSecurity: false`),
    /// CORS with it (net/cors.rs).
    pub no_web_security: bool,
    /// `"corsOrigin"`: the origin of a page of an application's own scheme (an Electron app's `app://host`, `null` for a scheme that is not
    /// standard), whose requests of another origin are under CORS as one of the web's are. None when it is said twice.
    pub cors_origin: Option<String>,
    /// `"opaque": true`: the page's origin is opaque (an iframe's page in a sandbox without allow-same-origin, a data:
    /// page; lilyframe-host's scripts.rs), whatever its address says. Its world then has no storage
    /// (`IdbWorld::host_loaded` given no address).
    pub opaque: bool,
    /// `"policies"`: the Content-Security-Policies the page is held to, as its answer's header says them (net/csp.rs), and
    /// `"policiesOf"`: the address of the document they came with, where it is not the page's own (a srcdoc's). None: the host
    /// says nothing of them. Said twice, all of them hold.
    pub policies: Option<String>,
    pub policies_of: Option<String>,
}

/// What a `__lily_load` message says, read in one pass that decodes no string but the first level's: the message has the
/// whole document (1.5 MB for an article of 20,000 nodes, a third of a second when each field read it all again).
/// Nothing when it is not an object JSON allows.
pub fn load_said(json: &str) -> LoadSaid {
    read_said(json).unwrap_or_default()
}

fn read_said(json: &str) -> Option<LoadSaid> {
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
    // (Each time a field is said: once, or it says nothing.)
    let (mut hrefs, mut flags) = (Vec::new(), [(0, false); 3]);
    let (mut policies, mut policies_of, mut cors_origins) = (Vec::new(), None, Vec::new());
    loop {
        ws(&mut p);
        if b.get(p) == Some(&b'}') {
            break;
        }
        let k = json_string(b, &mut p)?;
        ws(&mut p);
        if b.get(p) != Some(&b':') {
            return None;
        }
        p += 1;
        ws(&mut p);
        if k == "href" {
            let mut at = p;
            hrefs.push(json_string(b, &mut at));
        } else if k == "corsOrigin" {
            cors_origins.push(json_string(b, &mut p.clone())?);
        } else if k == "policies" || k == "policiesOf" {
            let said = json_string(b, &mut p.clone())?;
            if k == "policies" { policies.push(said) } else { policies_of = Some(said) }
        } else if let Some(i) = ["network", "noWebSecurity", "opaque"].iter().position(|f| *f == k) {
            flags[i] = (flags[i].0 + 1, b[p..].starts_with(b"true"));
        }
        skip_json(b, &mut p)?;
        ws(&mut p);
        match b.get(p) {
            Some(b',') => p += 1,
            Some(b'}') => break,
            _ => return None,
        }
    }
    let [network, no_web_security, opaque] = flags.map(|(times, said)| times == 1 && said);
    Some(LoadSaid { href: hrefs.pop().filter(|_| hrefs.is_empty()).flatten(), network, no_web_security, cors_origin: cors_origins.pop().filter(|_| cors_origins.is_empty()), opaque, policies: (!policies.is_empty()).then(|| policies.join(", ")), policies_of })
}

/// Skips a JSON string, as strict as `json_string` on what it escapes, decoding nothing.
fn skip_string(b: &[u8], p: &mut usize) -> Option<()> {
    *p += 1;
    loop {
        *p += b.get(*p..)?.iter().position(|c| matches!(c, b'"' | b'\\'))?;
        if b[*p] == b'"' {
            *p += 1;
            return Some(());
        }
        match *b.get(*p + 1)? {
            b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => *p += 2,
            b'u' if b.get(*p + 2..*p + 6)?.iter().all(u8::is_ascii_hexdigit) => *p += 6,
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
            b'"' => skip_string(b, p)?,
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

/// Where a database lives: an origin's folder on the disk, or a key of memory (`app:<key>` or `world:<id>`, then the
/// origin).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Place {
    Dir(PathBuf),
    Memory(String),
}

/// A world's place, its quota, and the markers its folders must hold (folder, marker file, owner).
struct Location {
    place: Place,
    quota: u64,
    markers: Vec<(PathBuf, &'static str, String)>,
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

/// What a commit writes, in order: operations as they are, or a record put (its value read at the commit, written
/// once, at the last put of its key: no value is kept twice while the transaction runs).
enum Redo {
    Raw(Vec<u8>),
    Put(u32, Vec<u8>),
}

struct Txn {
    db: u64,
    conn: u64,
    world: u64,
    mode: Mode,
    scope: Vec<u32>,
    running: bool,
    strict: bool,
    /// what undoes it; a record's old value is kept once, at the first change of its key
    undo: Vec<Undo>,
    touched: HashSet<(u32, Vec<u8>)>,
    /// stores cleared by it: a later clear keeps no snapshot (all it removes was written by this transaction)
    cleared: HashSet<u32>,
    redo: Vec<Redo>,
    /// bytes its undo and redo keep while it runs: data it removed (once at most: originals), keys, operations;
    /// bounded by `PENDING_QUOTAS` quotas
    pending: u64,
    /// what `pending` may reach during the operation at hand (`data_mut` sets it from `State::pending_room`)
    limit: u64,
    /// an operation went past `limit` once it had changed the data: its redo is not whole, so the transaction can only
    /// abort (every later request and its commit refused with QuotaExceededError)
    doomed: bool,
}

/// What the transactions of a place may keep in their undo and redo, in quotas (besides the live data, under one): all
/// it holds is data that was live (each record's original once, a store's first snapshot), keys and operations.
const PENDING_QUOTAS: u64 = 2;

/// Every method that lengthens the undo or the redo checks `limit` itself (audit R1: DELETE_RANGE's bounds went to the
/// redo unchecked). The operations check what they can before they change anything; past that, the redo's methods
/// refuse to grow and the undo's still record (the abort needs them whole), and either dooms the transaction.
impl Txn {
    fn new(db: u64, conn: u64, world: u64, mode: Mode, scope: Vec<u32>, strict: bool, undo: Vec<Undo>) -> Txn {
        Txn {
            db,
            conn,
            world,
            mode,
            scope,
            running: false,
            strict,
            undo,
            touched: HashSet::new(),
            cleared: HashSet::new(),
            redo: Vec::new(),
            pending: 0,
            limit: 0,
            doomed: false,
        }
    }
    /// Whether `cost` more fits; dooms the transaction when it does not.
    fn fits(&mut self, cost: u64) -> Result<(), IdbError> {
        if self.pending.saturating_add(cost) > self.limit {
            self.doomed = true;
            return Err(quota_exceeded());
        }
        Ok(())
    }
    fn raw(&mut self, f: impl FnOnce(&mut Writer)) -> Result<(), IdbError> {
        let mut w = Writer::default();
        f(&mut w);
        let cost = w.b.len() as u64 + 16;
        self.fits(cost)?;
        self.pending += cost;
        self.redo.push(Redo::Raw(w.b));
        Ok(())
    }
    fn put(&mut self, store: u32, k: &[u8]) -> Result<(), IdbError> {
        let cost = k.len() as u64 + 16;
        self.fits(cost)?;
        self.pending += cost;
        self.redo.push(Redo::Put(store, k.to_vec()));
        Ok(())
    }
    /// The undo of a record's change: kept at its key's first change only (later ones are undone by restoring it).
    fn record(&mut self, store: u32, k: &[u8], old: Option<Vec<u8>>) -> Result<(), IdbError> {
        if !self.touched.contains(&(store, k.to_vec())) {
            let cost = 2 * k.len() as u64 + old.as_ref().map_or(0, |o| o.len() as u64) + 48;
            let fits = self.fits(cost);
            self.touched.insert((store, k.to_vec()));
            self.pending += cost;
            self.undo.push(Undo::Record { store, key: k.to_vec(), old });
            return fits;
        }
        Ok(())
    }
    fn first_touch_cost(&self, store: u32, k: &[u8], old: Option<usize>) -> u64 {
        if self.touched.contains(&(store, k.to_vec())) { 0 } else { 2 * k.len() as u64 + old.unwrap_or(0) as u64 + 48 }
    }
    fn other(&mut self, u: Undo, cost: u64) -> Result<(), IdbError> {
        let fits = self.fits(cost + 32);
        self.pending += cost + 32;
        self.undo.push(u);
        fits
    }
}

#[derive(Default)]
struct State {
    next: u64,
    dbs: HashMap<u64, Database>,
    by_name: HashMap<(Place, Vec<u16>), u64>,
    conns: HashMap<u64, Conn>,
    txns: HashMap<u64, Txn>,
    /// bytes of an origin folder's files not loaded (cached until one loads, unloads, is written or goes)
    unloaded: HashMap<PathBuf, (u64, usize)>,
    /// folders whose markers were checked
    verified: HashSet<PathBuf>,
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

fn quota_exceeded() -> IdbError {
    err("QuotaExceededError", "the origin's storage quota is exceeded")
}

fn is_db_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".lfidb") else { return false };
    let (hash, n) = stem.split_once('-').unwrap_or((stem, ""));
    hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) && n.bytes().all(|b| b.is_ascii_digit())
}

/// A marker's text (None: no marker; a marker too big to be one reads as another owner's).
fn read_marker(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(m) if m.len() > 1 << 16 => Ok(Some(String::new())),
        Ok(_) => std::fs::read(path).map(|b| Some(String::from_utf8_lossy(&b).into_owned())),
    }
}

impl State {
    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn locate(world: &IdbWorld, storage: &Option<Storage>) -> Result<Location, IdbError> {
        let storage = storage.as_ref().ok_or_else(|| err("SecurityError", "this page has no storage"))?;
        let top = world.top_origin.as_ref().ok_or_else(|| err("SecurityError", "this page's origin is opaque"))?;
        Ok(match &storage.dir {
            Some(dir) => {
                let folder = dir.join(folder_name(top));
                let mut markers = Vec::new();
                if let (Some(app), Some(app_folder)) = (&storage.app, dir.parent()) {
                    markers.push((app_folder.to_path_buf(), APP_MARKER, app.clone()));
                }
                markers.push((folder.clone(), ORIGIN_MARKER, top.clone()));
                Location { place: Place::Dir(folder), quota: storage.quota, markers }
            }
            None => {
                let ns = match &storage.app {
                    Some(app) => format!("app:{app}"),
                    None => format!("world:{}", world.id),
                };
                Location { place: Place::Memory(format!("{ns}\u{0}{top}")), quota: storage.quota, markers: Vec::new() }
            }
        })
    }

    /// Checks (with `create`: makes) the markers of a location's folders: Ok(false) when nothing is there yet.
    fn ready(&mut self, loc: &Location, create: bool) -> Result<bool, IdbError> {
        for (folder, name, owner) in &loc.markers {
            if self.verified.contains(folder) {
                continue;
            }
            let marker = folder.join(name);
            match read_marker(&marker).map_err(journal::io)? {
                Some(text) if text == *owner => {}
                Some(_) => return Err(err("SecurityError", "this storage folder belongs to another application or origin")),
                None => {
                    let used = std::fs::read_dir(folder).map(|mut d| d.next().is_some()).unwrap_or(false);
                    if used {
                        return Err(err("SecurityError", "this storage folder has no owner's marker"));
                    }
                    if !create {
                        return Ok(false);
                    }
                    journal::make_dir(folder).map_err(journal::io)?;
                    match journal::options().write(true).create_new(true).open(&marker) {
                        Ok(mut f) => {
                            use std::io::Write;
                            f.write_all(owner.as_bytes()).and_then(|_| f.sync_all()).map_err(journal::io)?;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            if read_marker(&marker).map_err(journal::io)?.as_deref() != Some(owner.as_str()) {
                                return Err(err("SecurityError", "this storage folder belongs to another application or origin"));
                            }
                        }
                        Err(e) => return Err(journal::io(e)),
                    }
                }
            }
            self.verified.insert(folder.clone());
        }
        Ok(true)
    }

    /// Bytes a place holds against its quota: its loaded databases' live data, its other files on the disk.
    fn usage(&mut self, place: &Place) -> u64 {
        let loaded: u64 = self.dbs.values().filter(|d| d.place == *place).map(|d| d.data.live + DATABASE_OVERHEAD).sum();
        loaded + self.unloaded(place).0
    }

    /// What the running transactions of a transaction's place may still keep in their undo and redo.
    fn pending_room(&self, txn: u64) -> u64 {
        let dbid = self.txns[&txn].db;
        let d = &self.dbs[&dbid];
        let ids: Vec<u64> = self.dbs.iter().filter(|(_, x)| x.place == d.place).map(|(&id, _)| id).collect();
        let pending: u64 = self.txns.values().filter(|t| ids.contains(&t.db)).map(|t| t.pending).sum();
        d.quota.saturating_mul(PENDING_QUOTAS).saturating_sub(pending)
    }

    /// The bytes and the number of an origin folder's database files not loaded, and of its other files.
    fn unloaded(&mut self, place: &Place) -> (u64, usize) {
        let Place::Dir(dir) = place else { return (0, 0) };
        if let Some(&u) = self.unloaded.get(dir) {
            return u;
        }
        let mut skip: Vec<PathBuf> = Vec::new();
        for d in self.dbs.values().filter(|d| d.place == *place) {
            if let Some(p) = &d.path {
                skip.push(p.clone());
                skip.push(journal::lock_path(p));
            }
        }
        let (mut bytes, mut files) = (0u64, 0usize);
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if skip.contains(&path) || name == ORIGIN_MARKER {
                    continue;
                }
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                if is_db_file(&name) {
                    bytes += len + DATABASE_OVERHEAD;
                    files += 1;
                } else {
                    bytes += len + FILE_OVERHEAD;
                }
            }
        }
        self.unloaded.insert(dir.clone(), (bytes, files));
        (bytes, files)
    }

    fn forget_usage(&mut self, place: &Place) {
        if let Place::Dir(d) = place {
            self.unloaded.remove(d);
        }
    }

    /// Room for a new database at a place (its count and its fixed cost).
    fn room_for_one(&mut self, loc: &Location) -> Result<(), IdbError> {
        let loaded = self.dbs.values().filter(|d| d.place == loc.place).count();
        let on_disk = self.unloaded(&loc.place).1;
        if loaded + on_disk >= MAX_DATABASES || self.usage(&loc.place) + DATABASE_OVERHEAD > loc.quota {
            return Err(quota_exceeded());
        }
        Ok(())
    }

    /// The database `name` of a place: loaded (from its file, within what the quota leaves it) or, with `create`, made
    /// new (version 0, no file yet).
    fn load(&mut self, loc: &Location, name: &[u16], create: bool) -> Result<Option<u64>, IdbError> {
        let place = &loc.place;
        if let Some(&id) = self.by_name.get(&(place.clone(), name.to_vec())) {
            return Ok(Some(id));
        }
        let mut db = match place {
            Place::Memory(_) => {
                if !create {
                    return Ok(None);
                }
                self.room_for_one(loc)?;
                Database { place: place.clone(), quota: loc.quota, data: Data::default(), journal: None, path: None, lock: None, exists: false, conns: vec![], queue: vec![] }
            }
            Place::Dir(dir) => {
                if !self.ready(loc, create)? {
                    return Ok(None);
                }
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
                            // what the quota leaves this database: all of it but the place's other contents
                            let own = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) + DATABASE_OVERHEAD + FILE_OVERHEAD;
                            let budget = loc.quota.saturating_sub(self.usage(place).saturating_sub(own));
                            chosen = Some((path.clone(), Some(Journal::open(&path, budget)?)));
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
                        quota: loc.quota,
                        data,
                        journal: Some(j),
                        path: Some(path),
                        lock: None,
                        exists: true,
                        conns: vec![],
                        queue: vec![],
                    },
                    None => {
                        self.room_for_one(loc)?;
                        journal::make_dir(dir).map_err(journal::io)?;
                        let lock = journal::lock(&path)?;
                        Database { place: place.clone(), quota: loc.quota, data: Data::default(), journal: None, path: Some(path), lock: Some(lock), exists: false, conns: vec![], queue: vec![] }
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

    /// Unloads a database nothing uses (its file closed, its lock given back; the lock file stays); one never
    /// committed goes entirely. A memory-only database stays while its application or world does.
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

    /// The commit's payload: the raw operations in order, each record put once (at its key's last put) with its value
    /// as it is now, none for a key whose record is gone.
    /// The redo's operations written after `w`'s bytes (a put: its key's last, with the value it has now), each raw
    /// operation's bytes freed as they are copied: the frame is built once, never copied whole (audit R1).
    fn encode_into(w: &mut Writer, data: &Data, redo: Vec<Redo>) {
        let keep: Vec<bool> = {
            let mut last: HashMap<(u32, &[u8]), usize> = HashMap::new();
            for (i, r) in redo.iter().enumerate() {
                if let Redo::Put(s, k) = r {
                    last.insert((*s, k.as_slice()), i);
                }
            }
            redo.iter().enumerate().map(|(i, r)| !matches!(r, Redo::Put(s, k) if last.get(&(*s, k.as_slice())) != Some(&i))).collect()
        };
        for (r, keep) in redo.into_iter().zip(keep) {
            match r {
                Redo::Raw(b) => w.b.extend_from_slice(&b),
                Redo::Put(s, k) => {
                    if keep && let Some(v) = data.value(s, &k) {
                        w.u8(op::PUT).u32(s).bytes(&k).bytes(v);
                    }
                }
            }
        }
    }

    fn commit(&mut self, txn: u64) -> Result<(), IdbError> {
        if self.txns[&txn].doomed {
            // (an operation was refused once it had changed the data: undone, never written)
            self.abort(txn);
            return Err(quota_exceeded());
        }
        let t = self.txns.get_mut(&txn).unwrap();
        let redo = std::mem::take(&mut t.redo);
        let strict = t.strict;
        let dbid = t.db;
        let d = self.dbs.get_mut(&dbid).unwrap();
        // A new file's first frame starts with the database's name and version.
        let mut payload = Writer::default();
        let first = d.journal.is_none();
        if first {
            payload.u8(op::META).units(&d.data.name).f64(d.data.version as f64);
        }
        let start = payload.b.len();
        Self::encode_into(&mut payload, &d.data, redo);
        let mut result = Ok(());
        if payload.b.len() > start && d.data.version > 0 {
            if let Some(path) = d.path.clone() {
                result = match d.journal.as_mut() {
                    Some(j) => j.append(&payload.b, strict),
                    None => {
                        let lock = d.lock.take().ok_or_else(|| err("UnknownError", "the database's lock is gone"));
                        lock.and_then(|lock| Journal::create(&path, lock, &payload.b)).map(|j| d.journal = Some(j))
                    }
                };
            }
        }
        drop(payload);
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
        // its own memory: gone with it
        let mine = format!("world:{world}\u{0}");
        let gone: Vec<u64> = self.dbs.iter().filter(|(_, d)| matches!(&d.place, Place::Memory(k) if k.starts_with(&mine)) && d.conns.is_empty()).map(|(&id, _)| id).collect();
        for id in gone {
            if let Some(d) = self.dbs.remove(&id) {
                self.by_name.remove(&(d.place, d.data.name));
            }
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

    /// The transaction's database to change, its pending work bounded for the operation at hand (`Txn::limit`); a
    /// doomed transaction changes nothing more.
    fn data_mut(&mut self, txn: u64) -> Result<(&mut Data, &mut Txn, u64), IdbError> {
        let room = self.pending_room(txn);
        let t = self.txns.get_mut(&txn).unwrap();
        if t.doomed {
            return Err(quota_exceeded());
        }
        t.limit = t.pending.saturating_add(room);
        let dbid = t.db;
        let d = self.dbs.get_mut(&dbid).unwrap();
        Ok((&mut d.data, t, d.quota))
    }

    /// What the quota leaves a transaction's database's place.
    fn room(&mut self, txn: u64) -> u64 {
        let dbid = self.txns[&txn].db;
        let place = self.dbs[&dbid].place.clone();
        let quota = self.dbs[&dbid].quota;
        quota.saturating_sub(self.usage(&place))
    }

    fn dispatch(&mut self, world: &IdbWorld, storage: &Option<Storage>, code: u32, r: &mut Reader, w: &mut Writer) -> Result<(), IdbError> {
        let me = world.id;
        match code {
            // STORAGE_INFO -> available, usage, quota
            1 => match Self::locate(world, storage).and_then(|loc| self.ready(&loc, false).map(|_| loc)) {
                Ok(loc) => {
                    let usage = self.usage(&loc.place);
                    w.u8(1).f64(usage as f64).f64(loc.quota as f64);
                }
                Err(_) => {
                    w.u8(0).f64(0.0).f64(0.0);
                }
            },
            // OPEN(name, version or -1) -> conn, database version, version to reach, schema
            2 => {
                let name = r.units()?;
                let asked = r.f64()?;
                let loc = Self::locate(world, storage)?;
                let id = self.load(&loc, &name, true)?.unwrap();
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
                if !(1.0..9007199254740992.0).contains(&version) || version.fract() != 0.0 || version as u64 <= d.data.version {
                    return Err(err("InvalidStateError", "the version is not above the database's"));
                }
                let txn = self.id();
                let d = self.dbs.get_mut(&dbid).unwrap();
                let old = d.data.version;
                d.data.version = version as u64;
                let mut t = Txn::new(dbid, conn, me, Mode::VersionChange, vec![], false, vec![Undo::Version { old }]);
                t.running = true;
                // (its first operation, a few bytes: not bounded, it cannot fail)
                t.limit = u64::MAX;
                let _ = t.raw(|w| {
                    w.u8(op::VERSION).f64(version);
                });
                d.queue.push(txn);
                self.txns.insert(txn, t);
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
            // DELETE_INFO(name) -> exists, version, others
            7 => {
                let name = r.units()?;
                let loc = Self::locate(world, storage)?;
                match self.by_name.get(&(loc.place.clone(), name.clone())).copied() {
                    Some(id) => {
                        let d = &self.dbs[&id];
                        w.u8(d.exists as u8).f64(d.data.version as f64);
                        self.others(d, 0, me, w);
                    }
                    None => {
                        let version = match &loc.place {
                            Place::Dir(dir) if self.ready(&loc, false)? => (0..journal::MAX_CANDIDATES)
                                .map(|n| journal::candidate(dir, &name, n))
                                .take_while(|p| p.exists())
                                .find_map(|p| journal::peek(&p).filter(|(n, _)| *n == name).map(|x| x.1)),
                            _ => None,
                        };
                        w.u8(version.is_some() as u8).f64(version.unwrap_or(0) as f64).u32(0).u32(0).u32(0);
                    }
                }
            }
            // DELETE(name) -> old version
            8 => {
                let name = r.units()?;
                let loc = Self::locate(world, storage)?;
                let place = loc.place.clone();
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
                    }
                } else if let Place::Dir(dir) = &place
                    && self.ready(&loc, false)?
                {
                    for n in 0..journal::MAX_CANDIDATES {
                        let path = journal::candidate(dir, &name, n);
                        if !path.exists() {
                            break;
                        }
                        let peeked = journal::peek(&path);
                        if peeked.as_ref().is_some_and(|(n, _)| *n != name) {
                            continue;
                        }
                        // ours, or damaged at our place: removed under its lock (the lock file stays)
                        let lock = journal::lock(&path)?;
                        old = peeked.map_or(0, |x| x.1);
                        std::fs::remove_file(&path).map_err(journal::io)?;
                        journal::remove_damaged(&path);
                        drop(lock);
                        break;
                    }
                }
                self.forget_usage(&place);
                w.f64(old as f64);
            }
            // DATABASES -> n, (name, version)*
            9 => {
                let loc = Self::locate(world, storage)?;
                let place = loc.place.clone();
                let mut list: Vec<(Vec<u16>, u64)> = Vec::new();
                for d in self.dbs.values().filter(|d| d.place == place && d.exists && d.data.version > 0) {
                    list.push((d.data.name.clone(), d.data.version));
                }
                if let Place::Dir(dir) = &place
                    && self.ready(&loc, false)?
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
                if n > db::MAX_STORES {
                    return Err(err("NotFoundError", "no such object store"));
                }
                let mut scope = Vec::with_capacity(n);
                for _ in 0..n {
                    let s = r.u32()?;
                    self.dbs[&dbid].data.store(s)?;
                    scope.push(s);
                }
                let txn = self.id();
                self.txns.insert(txn, Txn::new(dbid, conn, me, mode, scope, strict, vec![]));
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
                let room = self.room(txn);
                let (data, t, _) = self.data_mut(txn)?;
                if data.stores.iter().any(|s| s.name == name) {
                    return Err(err("ConstraintError", "an object store of that name exists"));
                }
                if data.stores.len() >= db::MAX_STORES || 2 * name.len() as u64 + 4096 > room {
                    return Err(quota_exceeded());
                }
                let id = data.next_store;
                data.create_store(id, name.clone(), path.clone(), auto);
                t.other(Undo::CreateStore { store: id }, 0)?;
                t.raw(|w| {
                    w.u8(op::CREATE_STORE).u32(id).units(&name);
                    db::write_key_path(w, &path);
                    w.u8(auto as u8);
                })?;
                w.u32(id);
            }
            // DELETE_STORE(txn, store)
            21 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn)?;
                let at = data.store_at(store).ok_or_else(|| err("NotFoundError", "no such object store"))?;
                let s = data.stores.remove(at);
                // (its contents move to the undo: still counted, by the transaction, until it ends)
                let cost = db::store_cost(&s);
                data.live = data.live.saturating_sub(cost);
                t.other(Undo::DeleteStore { store: s, at }, cost)?;
                t.raw(|w| {
                    w.u8(op::DELETE_STORE).u32(store);
                })?;
            }
            // RENAME_STORE(txn, store, name)
            22 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let name = r.units()?;
                self.upgrading(me, txn)?;
                let room = self.room(txn);
                let (data, t, _) = self.data_mut(txn)?;
                if data.stores.iter().any(|s| s.name == name && s.id != store) {
                    return Err(err("ConstraintError", "an object store of that name exists"));
                }
                let at = data.store_at(store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                if 4 * name.len() as u64 + 64 > room {
                    return Err(quota_exceeded());
                }
                let old = std::mem::replace(&mut data.stores[at].name, name.clone());
                data.live = data.live.saturating_sub(2 * old.len() as u64) + 2 * name.len() as u64;
                t.other(Undo::RenameStore { store, old: old.clone() }, 2 * old.len() as u64)?;
                t.raw(|w| {
                    w.u8(op::RENAME_STORE).u32(store).units(&name);
                })?;
            }
            // CREATE_INDEX(txn, store, name, key path, unique, multi) -> id, outcome (0 done, 1 unique, 2 quota, 3 a key
            // too large)
            23 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let name = r.units()?;
                let path = db::read_key_path(r)?;
                let unique = r.u8()? != 0;
                let multi = r.u8()? != 0;
                self.upgrading(me, txn)?;
                let room = self.room(txn);
                let (data, t, _) = self.data_mut(txn)?;
                let s = data.store(store)?;
                if s.indexes.iter().any(|i| i.name == name) {
                    return Err(err("ConstraintError", "an index of that name exists"));
                }
                if s.indexes.len() >= db::MAX_INDEXES {
                    return Err(quota_exceeded());
                }
                let id = data.next_index;
                let mut budget = room.saturating_sub(2 * name.len() as u64 + 256);
                let outcome = data.create_index(store, id, name.clone(), path.clone(), unique, multi, &mut budget)?;
                t.other(Undo::CreateIndex { store, index: id }, 0)?;
                t.raw(|w| {
                    w.u8(op::CREATE_INDEX).u32(store).u32(id).units(&name);
                    db::write_key_path(w, &path);
                    w.u8(unique as u8).u8(multi as u8);
                })?;
                let code = match outcome {
                    Populated::Done => 0,
                    Populated::Unique => 1,
                    Populated::OverQuota => 2,
                    Populated::TooLarge => 3,
                };
                w.u32(id).u8(code);
            }
            // DELETE_INDEX(txn, store, index)
            24 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = r.u32()?;
                self.upgrading(me, txn)?;
                let (data, t, _) = self.data_mut(txn)?;
                let s_at = data.store_at(store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                let s = &mut data.stores[s_at];
                let at = s.indexes.iter().position(|i| i.id == index).ok_or_else(|| err("NotFoundError", "no such index"))?;
                let ix = s.indexes.remove(at);
                let cost = db::index_cost(&ix);
                data.live = data.live.saturating_sub(cost);
                t.other(Undo::DeleteIndex { store, index: ix, at }, cost)?;
                t.raw(|w| {
                    w.u8(op::DELETE_INDEX).u32(store).u32(index);
                })?;
            }
            // RENAME_INDEX(txn, store, index, name)
            25 => {
                let txn = r.id()?;
                let store = r.u32()?;
                let index = r.u32()?;
                let name = r.units()?;
                self.upgrading(me, txn)?;
                let room = self.room(txn);
                let (data, t, _) = self.data_mut(txn)?;
                let s_at = data.store_at(store).ok_or_else(|| err("InvalidStateError", "no such object store"))?;
                let s = &mut data.stores[s_at];
                if s.indexes.iter().any(|i| i.name == name && i.id != index) {
                    return Err(err("ConstraintError", "an index of that name exists"));
                }
                if 4 * name.len() as u64 + 64 > room {
                    return Err(quota_exceeded());
                }
                let ix = s.indexes.iter_mut().find(|i| i.id == index).ok_or_else(|| err("InvalidStateError", "no such index"))?;
                let old = std::mem::replace(&mut ix.name, name.clone());
                data.live = data.live.saturating_sub(2 * old.len() as u64) + 2 * name.len() as u64;
                t.other(Undo::RenameIndex { store, index, old: old.clone() }, 2 * old.len() as u64)?;
                t.raw(|w| {
                    w.u8(op::RENAME_INDEX).u32(store).u32(index).units(&name);
                })?;
            }
            // GENERATE_KEY(txn, store) -> key (a number)
            30 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.in_scope(me, txn, store, true)?;
                let (data, t, _) = self.data_mut(txn)?;
                match data.generate(store)? {
                    None => return Err(err("ConstraintError", "the key generator has reached its maximum")),
                    Some((k, old)) => {
                        t.other(Undo::Generator { store, old }, 0)?;
                        t.raw(|w| {
                            w.u8(op::GENERATOR).u32(store).f64(k + 1.0);
                        })?;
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
                let room = self.room(txn);
                let pending_room = self.pending_room(txn);
                let (data, t, _) = self.data_mut(txn)?;
                let old_len = data.store(store)?.records.get(&k).map(|o| o.len());
                if no_overwrite && old_len.is_some() {
                    return Err(err("ConstraintError", "a record with that key exists"));
                }
                // What the transaction keeps for it (the old value at the key's first change, the key for the redo)...
                if t.first_touch_cost(store, &k, old_len) + k.len() as u64 + 16 > pending_room {
                    return Err(quota_exceeded());
                }
                // ...what the put frees of the live data (the old record and its entries) and what it takes: the record,
                // then each index entry as it is made, within what the quota leaves.
                let (old_keys, old_entries) = data.old_keys(store, &k);
                let freed = old_len.map_or(0, |n| k.len() as u64 + n as u64 + db::RECORD_OVERHEAD) + old_entries;
                let Some(mut budget) = (room + freed).checked_sub(db::record_cost(&k, v)) else { return Err(quota_exceeded()) };
                let keys = data.keys_under(store, &k, v, &mut budget)?;
                if data.unique_conflict(store, &k, &keys)? {
                    return Err(err("ConstraintError", "a unique index already has that key"));
                }
                let old = data.set_record_with(store, &k, Some(v.to_vec()), Some(keys), Some(old_keys));
                t.record(store, &k, old)?;
                t.put(store, &k)?;
                if let Some(old) = data.bump_generator(store, &k) {
                    let g = data.store(store)?.generator;
                    t.other(Undo::Generator { store, old }, 0)?;
                    t.raw(|w| {
                        w.u8(op::GENERATOR).u32(store).f64(g);
                    })?;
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
                let (data, t, _) = self.data_mut(txn)?;
                // The range's keys go to the redo, which the transaction's pending work bounds (audit R1: they were
                // checked against the live data's room, and each deletion kept up to two keys of 1 MB): checked before
                // anything is deleted.
                let bounds = range.lower.as_ref().map_or(0, |k| k.len()) + range.upper.as_ref().map_or(0, |k| k.len()) + 32;
                if t.pending.saturating_add(bounds as u64 + 16) > t.limit {
                    return Err(quota_exceeded());
                }
                let removed = data.delete_range(store, &range)?;
                if !removed.is_empty() {
                    // every removed record's undo kept (an abort restores them all), the first refusal reported after
                    let mut fits = Ok(());
                    for (k, v) in removed {
                        let kept = t.record(store, &k, Some(v));
                        if fits.is_ok() {
                            fits = kept;
                        }
                    }
                    fits?;
                    t.raw(|w| {
                        w.u8(op::DELETE_RANGE).u32(store);
                        range.write(w);
                    })?;
                }
            }
            // CLEAR(txn, store)
            36 => {
                let txn = r.id()?;
                let store = r.u32()?;
                self.in_scope(me, txn, store, true)?;
                let (data, t, _) = self.data_mut(txn)?;
                let before = data.live;
                let (records, indexes) = data.clear(store)?;
                if t.cleared.insert(store) {
                    // (its records and entries move to the undo, counted with it until the transaction ends)
                    let moved = before - data.live;
                    t.other(Undo::Clear { store, records, indexes }, moved)?;
                } else {
                    // cleared before by this transaction: all that is there now it wrote (each key's undo restores it,
                    // and the first clear's the rest): nothing to keep
                    let empty = indexes.iter().map(|_| std::collections::BTreeSet::new()).collect();
                    drop((records, indexes));
                    t.other(Undo::Clear { store, records: Default::default(), indexes: empty }, 0)?;
                }
                t.raw(|w| {
                    w.u8(op::CLEAR).u32(store);
                })?;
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
    let storage = world.storage();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut w = Writer::default();
        w.u8(0);
        let mut r = Reader::new(request);
        let mut s = state();
        let out = match s.dispatch(world, &storage, code, &mut r, &mut w) {
            Ok(()) => w.b,
            Err(e) => {
                let mut w = Writer::default();
                w.u8(1).text(e.name).text(&e.message);
                w.b
            }
        };
        // (every count the quota reads is kept by each change: the tests check it against a recount after each)
        #[cfg(test)]
        for d in s.dbs.values() {
            if d.data.live != d.data.recount() {
                eprintln!("idb: live {} but recount {} after operation {code}", d.data.live, d.data.recount());
                panic!("the live size drifted");
            }
        }
        out
    }));
    result.unwrap_or_else(|_| {
        let mut w = Writer::default();
        w.u8(1).text("UnknownError").text("the storage failed");
        w.b
    })
}

impl IdbWorld {
    /// The C glue's entry: the response, kept in the world until the next call. `realm`: the kind of realm the call
    /// comes from, known natively by its context (trust.rs: 0 the page's, 1 an iframe's, 2 a worker's): the storage is
    /// the page's realm's alone, as every capability (no iframe's nor worker's realm gets what the page was granted).
    pub fn call_out(&mut self, realm: i32, code: u32, request: &[u8]) -> &[u8] {
        self.out = if realm == 0 {
            call(self, code, request)
        } else {
            let mut w = Writer::default();
            w.u8(1).text("SecurityError").text("IndexedDB is the page's own: an iframe's or a worker's realm has no storage.");
            w.b
        };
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
        for opaque in ["about:blank", "about:srcdoc", "data:text/html,x", "javascript:1", "", "nonsense", "blob:blob:https://a.example/1"] {
            assert_eq!(origin_of(opaque), None, "{opaque}");
        }
        // (E3) a million nested blob: prefixes, a host of a megabyte: refused at once, no recursion
        let nested = format!("{}https://top.example/", "blob:".repeat(1_000_000));
        assert_eq!(origin_of(&nested), None);
        let long_host = format!("https://{}.example/", "a".repeat(1 << 20));
        assert_eq!(origin_of(&long_host), None);
        let a = folder_name("https://example.com");
        assert!(a.starts_with("https___example.com-") && a.len() == "https___example.com-".len() + 32, "{a}");
        assert_ne!(folder_name("https://a.b"), folder_name("https://a_b"));
        assert!(folder_name("http://con").chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)));
    }

    #[test]
    fn the_load_message_gives_its_own_href_not_a_nested_one() {
        let load_href = |m: &str| load_said(m).href;
        let m = r#"{"document":{"a":{"href":"https://evil.example/"}},"href":"https://good.example/p","name":"x"}"#;
        assert_eq!(load_href(m).as_deref(), Some("https://good.example/p"));
        assert_eq!(load_href(r#"{"href":"file:\/\/\/C:\/s\/p.html"}"#).as_deref(), Some("file:///C:/s/p.html"));
        assert_eq!(load_href(r#"{"name":"x"}"#), None);
        // (F3) given twice: neither (JSON.parse would take the last)
        assert_eq!(load_href(r#"{"href":"https://a.example/","href":"https://b.example/"}"#), None);
        assert_eq!(load_href(r#"{"href":"https://a.example/","href":5}"#), None);
        assert_eq!(load_href(r#"{"href":5}"#), None);
        // What is passed over is read as strictly as what is kept: a message JSON refuses says nothing.
        let said = LoadSaid { href: Some("https://a.example/".into()), opaque: true, ..Default::default() };
        let with = |text: &str| format!(r#"{{"href":"https://a.example/","document":{{"x":["{text}",{{"a":-1.5e3}},null]}},"opaque":true}}"#);
        for text in ["", "é \u{1f438}", r#"\"\\\/\b\f\n\r\t\u00e9\\"#, r#"\\\"}],\"opaque\":false"#] {
            assert_eq!(load_said(&with(text)), said, "{text}");
        }
        for text in [r"\x", r"\u12g4", r"\u12"] {
            assert_eq!(load_said(&with(text)), LoadSaid::default(), "{text}");
        }
        for cut in [r#"{"href":"https://a.example/""#, r#"{"href":"https://a.example/","document":"x"#, r#"{"href":"https://a.example/","document":[}"#] {
            assert_eq!(load_said(cut), LoadSaid::default(), "{cut}");
        }
    }

    /// M2: an application's folder holds its owner's key; another application whose name would give the same folder
    /// (a collision, a folder copied or renamed) is refused.
    #[test]
    fn an_application_folder_is_its_owners_only() {
        let root = std::env::temp_dir().join(format!("lfidb-{}-app-marker", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app_folder = root.join("my-app-0123");
        let origin = app_folder.join("IndexedDB").join(folder_name("file://"));
        let loc = |app: &str| Location {
            place: Place::Dir(origin.clone()),
            quota: 1 << 20,
            markers: vec![(app_folder.clone(), APP_MARKER, app.to_string()), (origin.clone(), ORIGIN_MARKER, "file://".to_string())],
        };
        let mut s = State { next: 1, ..Default::default() };
        assert!(!s.ready(&loc("c:/sites/my app"), false).unwrap(), "nothing there yet");
        assert!(s.ready(&loc("c:/sites/my app"), true).unwrap());
        assert_eq!(std::fs::read_to_string(app_folder.join(APP_MARKER)).unwrap(), "c:/sites/my app");
        let mut other = State { next: 1, ..Default::default() };
        assert_eq!(other.ready(&loc("d:/elsewhere/my app"), true).unwrap_err().name, "SecurityError");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_storage_capability_reads_strictly() {
        use crate::json::Json;
        let parse = |t: &str| storage_from(&Json::parse(t).unwrap());
        let dir = if cfg!(windows) { r#"{"dir":"C:\\data\\idb","quota":1048576}"# } else { r#"{"dir":"/data/idb","quota":1048576}"# };
        assert_eq!(parse(dir).unwrap().quota, 1048576);
        assert_eq!(parse(r#"{"memory":true}"#).unwrap(), Storage { dir: None, app: None, quota: DEFAULT_QUOTA });
        assert_eq!(parse("{}").unwrap(), Storage { dir: None, app: None, quota: DEFAULT_QUOTA });
        assert_eq!(parse(r#"{"memory":true,"app":"A"}"#).unwrap(), Storage { dir: None, app: Some("A".into()), quota: DEFAULT_QUOTA });
        assert!(parse(r#"{"dir":"relative/path"}"#).is_err(), "a relative folder is refused");
        assert!(parse(r#"{"dir":"/x","memory":true}"#).is_err());
        assert!(parse(r#"{"dir":"/x","app":"y"}"#).is_err());
        assert!(parse(r#"{"quota":-5}"#).is_err());
        assert!(parse(r#"{"memory":"yes"}"#).is_err());
        if data_root().is_some() {
            let a = parse(r#"{"app":"C:/Sites/My App"}"#).unwrap();
            let b = parse(r#"{"app":"C:/Sites/my app"}"#).unwrap();
            assert_ne!(a.dir, b.dir, "two applications never share a folder");
            let a = a.dir.unwrap();
            assert!(a.ends_with("IndexedDB") && a.starts_with(data_root().unwrap()));
        }
        // a folder given as a file URL (a manifest line's way) is the same application as the folder itself
        let here = std::env::current_dir().unwrap();
        let mut url = String::from("file:///");
        for b in here.to_string_lossy().replace('\\', "/").trim_start_matches('/').bytes() {
            if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) { url.push(b as char) } else { url.push_str(&format!("%{b:02X}")) }
        }
        assert_eq!(app_key(&url), app_key(&here.to_string_lossy()));
    }
}
