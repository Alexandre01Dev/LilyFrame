//! A database's contents in memory: object stores (records ordered by encoded key), their indexes (entries: index key
//! then primary key), key generators; the operations a transaction makes, with what undoes them (an abort) and what
//! the journal keeps of them (a commit); and the replay of a journal's operations.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use super::IdbError;
use super::key;
use super::value::{self, KeyPath};
use super::wire::{Reader, Writer};

/// What a record costs against the quota besides its key and value.
pub const RECORD_OVERHEAD: u64 = 32;
/// What an index entry costs besides its bytes (index key and primary key).
pub const ENTRY_OVERHEAD: u64 = 16;
/// What an object store or an index costs besides its name and key path.
pub const SCHEMA_OVERHEAD: u64 = 64;
/// The object stores a database may have, and the indexes a store may have.
pub const MAX_STORES: usize = 10_000;
pub const MAX_INDEXES: usize = 1_000;
/// 2^53: the key generator's limit.
const GENERATOR_MAX: f64 = 9007199254740992.0;

pub struct Index {
    pub id: u32,
    pub name: Vec<u16>,
    pub key_path: KeyPath,
    pub unique: bool,
    pub multi_entry: bool,
    /// index key followed by primary key
    pub entries: BTreeSet<Vec<u8>>,
}

pub struct Store {
    pub id: u32,
    pub name: Vec<u16>,
    pub key_path: KeyPath,
    pub auto_increment: bool,
    pub generator: f64,
    pub records: BTreeMap<Vec<u8>, Vec<u8>>,
    pub indexes: Vec<Index>,
}

#[derive(Default)]
pub struct Data {
    pub name: Vec<u16>,
    pub version: u64,
    pub stores: Vec<Store>,
    pub next_store: u32,
    pub next_index: u32,
    /// bytes counted against the quota: every store's and index's name and key path, every record's key and value,
    /// every index entry, each with its overhead (`recount` makes it from scratch; tests check they agree)
    pub live: u64,
}

/// What undoes one change (applied in reverse order when a transaction aborts).
pub enum Undo {
    Record { store: u32, key: Vec<u8>, old: Option<Vec<u8>> },
    Clear { store: u32, records: BTreeMap<Vec<u8>, Vec<u8>>, indexes: Vec<BTreeSet<Vec<u8>>> },
    Generator { store: u32, old: f64 },
    CreateStore { store: u32 },
    DeleteStore { store: Store, at: usize },
    RenameStore { store: u32, old: Vec<u16> },
    CreateIndex { store: u32, index: u32 },
    DeleteIndex { store: u32, index: Index, at: usize },
    RenameIndex { store: u32, index: u32, old: Vec<u16> },
    Version { old: u64 },
}

/// The journal's operations.
pub mod op {
    pub const META: u8 = 1;
    pub const VERSION: u8 = 2;
    pub const CREATE_STORE: u8 = 3;
    pub const DELETE_STORE: u8 = 4;
    pub const RENAME_STORE: u8 = 5;
    pub const CREATE_INDEX: u8 = 6;
    pub const DELETE_INDEX: u8 = 7;
    pub const RENAME_INDEX: u8 = 8;
    pub const PUT: u8 = 9;
    pub const DELETE_RANGE: u8 = 10;
    pub const CLEAR: u8 = 11;
    pub const GENERATOR: u8 = 12;
}

#[derive(Clone, Default, Debug)]
pub struct KeyRange {
    pub lower: Option<Vec<u8>>,
    pub upper: Option<Vec<u8>>,
    pub lower_open: bool,
    pub upper_open: bool,
}

impl KeyRange {
    pub fn only(k: Vec<u8>) -> KeyRange {
        KeyRange { lower: Some(k.clone()), upper: Some(k), lower_open: false, upper_open: false }
    }
    pub fn read(r: &mut Reader) -> Result<KeyRange, IdbError> {
        let flags = r.u8()?;
        let mut range = KeyRange { lower_open: flags & 4 != 0, upper_open: flags & 8 != 0, ..Default::default() };
        if flags & 1 != 0 {
            range.lower = Some(read_key(r)?);
        }
        if flags & 2 != 0 {
            range.upper = Some(read_key(r)?);
        }
        Ok(range)
    }
    pub fn write(&self, w: &mut Writer) {
        let flags = self.lower.is_some() as u8
            | (self.upper.is_some() as u8) << 1
            | (self.lower_open as u8) << 2
            | (self.upper_open as u8) << 3;
        w.u8(flags);
        if let Some(l) = &self.lower {
            w.bytes(l);
        }
        if let Some(u) = &self.upper {
            w.bytes(u);
        }
    }
    pub fn contains(&self, k: &[u8]) -> bool {
        let above = match &self.lower {
            None => true,
            Some(l) => if self.lower_open { k > l.as_slice() } else { k >= l.as_slice() },
        };
        let below = match &self.upper {
            None => true,
            Some(u) => if self.upper_open { k < u.as_slice() } else { k <= u.as_slice() },
        };
        above && below
    }
    /// Bounds over a store's keys.
    fn store_bounds(&self) -> (Bound<Vec<u8>>, Bound<Vec<u8>>) {
        let lo = match &self.lower {
            None => Bound::Unbounded,
            Some(l) => if self.lower_open { Bound::Excluded(l.clone()) } else { Bound::Included(l.clone()) },
        };
        let hi = match &self.upper {
            None => Bound::Unbounded,
            Some(u) => if self.upper_open { Bound::Excluded(u.clone()) } else { Bound::Included(u.clone()) },
        };
        (lo, hi)
    }
    /// Bounds over an index's entries (index key then primary key).
    fn entry_bounds(&self) -> (Bound<Vec<u8>>, Bound<Vec<u8>>) {
        let lo = match &self.lower {
            None => Bound::Unbounded,
            Some(l) => if self.lower_open { Bound::Excluded(after_all(l)) } else { Bound::Included(l.clone()) },
        };
        let hi = match &self.upper {
            None => Bound::Unbounded,
            Some(u) => if self.upper_open { Bound::Excluded(u.clone()) } else { Bound::Excluded(after_all(u)) },
        };
        (lo, hi)
    }
}

pub fn read_key(r: &mut Reader) -> Result<Vec<u8>, IdbError> {
    let k = r.bytes()?;
    if k.len() > key::MAX_KEY_BYTES {
        return Err(IdbError::new("DataError", "the key is larger than the store keeps"));
    }
    if !key::is_key(k) {
        return Err(IdbError::new("DataError", "malformed key"));
    }
    Ok(k.to_vec())
}

/// Above every index entry whose index key is `k` (and below the next index key).
fn after_all(k: &[u8]) -> Vec<u8> {
    let mut v = k.to_vec();
    v.push(0xFF);
    v
}

fn concat(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(a.len() + b.len());
    v.extend_from_slice(a);
    v.extend_from_slice(b);
    v
}

/// An index entry split into its index key and primary key.
pub fn split(entry: &[u8]) -> (&[u8], &[u8]) {
    let n = key::key_len(entry).unwrap_or(entry.len());
    entry.split_at(n)
}

fn bound_value(b: &Bound<Vec<u8>>) -> Option<&Vec<u8>> {
    match b {
        Bound::Included(v) | Bound::Excluded(v) => Some(v),
        Bound::Unbounded => None,
    }
}

fn max_lower(a: Bound<Vec<u8>>, b: Bound<Vec<u8>>) -> Bound<Vec<u8>> {
    match (bound_value(&a), bound_value(&b)) {
        (None, _) => b,
        (_, None) => a,
        (Some(x), Some(y)) if x > y => a,
        (Some(x), Some(y)) if x < y => b,
        _ => if matches!(a, Bound::Excluded(_)) { a } else { b },
    }
}

fn min_upper(a: Bound<Vec<u8>>, b: Bound<Vec<u8>>) -> Bound<Vec<u8>> {
    match (bound_value(&a), bound_value(&b)) {
        (None, _) => b,
        (_, None) => a,
        (Some(x), Some(y)) if x < y => a,
        (Some(x), Some(y)) if x > y => b,
        _ => if matches!(a, Bound::Excluded(_)) { a } else { b },
    }
}

/// Whether (lo, hi) is a range BTreeMap accepts and that may hold something.
fn sane(lo: &Bound<Vec<u8>>, hi: &Bound<Vec<u8>>) -> bool {
    match (bound_value(lo), bound_value(hi)) {
        (Some(l), Some(h)) => l < h || (l == h && matches!(lo, Bound::Included(_)) && matches!(hi, Bound::Included(_))),
        _ => true,
    }
}

fn as_ref(b: &Bound<Vec<u8>>) -> Bound<&[u8]> {
    match b {
        Bound::Included(v) => Bound::Included(v.as_slice()),
        Bound::Excluded(v) => Bound::Excluded(v.as_slice()),
        Bound::Unbounded => Bound::Unbounded,
    }
}

fn first_in<V>(map: &BTreeMap<Vec<u8>, V>, lo: Bound<Vec<u8>>, hi: Bound<Vec<u8>>) -> Option<(&Vec<u8>, &V)> {
    if !sane(&lo, &hi) {
        return None;
    }
    map.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).next()
}

fn last_in<V>(map: &BTreeMap<Vec<u8>, V>, lo: Bound<Vec<u8>>, hi: Bound<Vec<u8>>) -> Option<(&Vec<u8>, &V)> {
    if !sane(&lo, &hi) {
        return None;
    }
    map.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).next_back()
}

fn first_entry(set: &BTreeSet<Vec<u8>>, lo: Bound<Vec<u8>>, hi: Bound<Vec<u8>>) -> Option<&Vec<u8>> {
    if !sane(&lo, &hi) {
        return None;
    }
    set.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).next()
}

fn last_entry(set: &BTreeSet<Vec<u8>>, lo: Bound<Vec<u8>>, hi: Bound<Vec<u8>>) -> Option<&Vec<u8>> {
    if !sane(&lo, &hi) {
        return None;
    }
    set.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).next_back()
}

pub fn write_key_path(w: &mut Writer, p: &KeyPath) {
    match p {
        KeyPath::None => {
            w.u8(0);
        }
        KeyPath::One(s) => {
            w.u8(1).units(s);
        }
        KeyPath::List(l) => {
            w.u8(2).u32(l.len() as u32);
            for s in l {
                w.units(s);
            }
        }
    }
}

pub fn read_key_path(r: &mut Reader) -> Result<KeyPath, IdbError> {
    Ok(match r.u8()? {
        0 => KeyPath::None,
        1 => KeyPath::One(r.units()?),
        2 => {
            let n = r.u32()? as usize;
            let mut l = Vec::with_capacity(n.min(64));
            for _ in 0..n {
                l.push(r.units()?);
            }
            KeyPath::List(l)
        }
        _ => return Err(IdbError::new("DataError", "malformed key path")),
    })
}

pub fn record_cost(k: &[u8], v: &[u8]) -> u64 {
    k.len() as u64 + v.len() as u64 + RECORD_OVERHEAD
}

pub fn entry_cost(e: &[u8]) -> u64 {
    e.len() as u64 + ENTRY_OVERHEAD
}

fn units_cost(u: &[u16]) -> u64 {
    2 * u.len() as u64
}

fn key_path_cost(p: &KeyPath) -> u64 {
    match p {
        KeyPath::None => 0,
        KeyPath::One(s) => units_cost(s),
        KeyPath::List(l) => l.iter().map(|s| units_cost(s) + 8).sum(),
    }
}

pub fn index_schema_cost(i: &Index) -> u64 {
    SCHEMA_OVERHEAD + units_cost(&i.name) + key_path_cost(&i.key_path)
}

pub fn store_schema_cost(s: &Store) -> u64 {
    SCHEMA_OVERHEAD + units_cost(&s.name) + key_path_cost(&s.key_path)
}

pub fn index_cost(i: &Index) -> u64 {
    index_schema_cost(i) + i.entries.iter().map(|e| entry_cost(e)).sum::<u64>()
}

pub fn store_cost(s: &Store) -> u64 {
    store_schema_cost(s) + s.records.iter().map(|(k, v)| record_cost(k, v)).sum::<u64>() + s.indexes.iter().map(index_cost).sum::<u64>()
}

/// How creating an index went.
#[derive(Debug, PartialEq)]
pub enum Populated {
    Done,
    /// a unique index met one key twice
    Unique,
    /// its entries would pass the quota
    OverQuota,
    /// a record gives a key bigger than the store keeps
    TooLarge,
}

/// The cursor's directions.
#[derive(Clone, Copy, PartialEq)]
pub enum Direction {
    Next,
    NextUnique,
    Prev,
    PrevUnique,
}

/// Where a cursor is and where it is asked to go (IndexedDB 3, "iterate a cursor").
pub struct CursorStep {
    pub direction: Direction,
    pub range: KeyRange,
    pub position: Option<Vec<u8>>,
    pub object_store_position: Option<Vec<u8>>,
    pub key: Option<Vec<u8>>,
    pub primary_key: Option<Vec<u8>>,
    pub count: u32,
}

/// What a cursor found: its key, its primary key (the record's key for a store's cursor).
pub struct Found {
    pub key: Vec<u8>,
    pub primary_key: Vec<u8>,
}

impl Data {
    pub fn store_at(&self, id: u32) -> Option<usize> {
        self.stores.iter().position(|s| s.id == id)
    }

    pub fn store(&self, id: u32) -> Result<&Store, IdbError> {
        self.stores.iter().find(|s| s.id == id).ok_or_else(|| IdbError::new("InvalidStateError", "the object store has been deleted"))
    }

    fn store_mut(&mut self, id: u32) -> Result<&mut Store, IdbError> {
        self.stores
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| IdbError::new("InvalidStateError", "the object store has been deleted"))
    }

    /// The index keys `value` gives `index`, sorted, each once (none for a value that does not scan): for values the
    /// store already accepted (an old value, an undo), with no budget.
    fn keys_for(index: &Index, value: &[u8]) -> Vec<Vec<u8>> {
        match value::scan(value) {
            Some(s) => value::index_keys_free(&s, &index.key_path, index.multi_entry),
            None => Vec::new(),
        }
    }

    /// The bytes everything counted takes, from scratch (what `live` must equal).
    pub fn recount(&self) -> u64 {
        self.stores.iter().map(store_cost).sum()
    }

    /// Sets (or removes) one record, keeping its store's indexes and the live size; the old value is returned.
    /// `keys`: the new value's keys for each index (sorted, each once), when the caller made them under its budget;
    /// otherwise they are made here (a value the store accepted before). The entries change by one pass over the old
    /// and the new keys, both sorted. No constraint is checked here.
    pub fn set_record(&mut self, store: u32, k: &[u8], v: Option<Vec<u8>>, keys: Option<Vec<Vec<Vec<u8>>>>) -> Option<Vec<u8>> {
        self.set_record_with(store, k, v, keys, None)
    }

    /// The same, the old record's keys given when the caller already made them (`old_keys`).
    pub fn set_record_with(&mut self, store: u32, k: &[u8], v: Option<Vec<u8>>, keys: Option<Vec<Vec<Vec<u8>>>>, old_keys: Option<Vec<Vec<Vec<u8>>>>) -> Option<Vec<u8>> {
        let at = self.store_at(store)?;
        let s = &mut self.stores[at];
        let new_keys: Vec<Vec<Vec<u8>>> = match (&v, keys) {
            (Some(_), Some(keys)) => keys,
            (Some(v), None) => s.indexes.iter().map(|i| Self::keys_for(i, v)).collect(),
            (None, _) => s.indexes.iter().map(|_| Vec::new()).collect(),
        };
        let mut live = self.live;
        if let Some(v) = &v {
            live += record_cost(k, v);
        }
        let old = match v {
            Some(v) => s.records.insert(k.to_vec(), v),
            None => s.records.remove(k),
        };
        if let Some(o) = &old {
            live = live.saturating_sub(record_cost(k, o));
        }
        let mut given_old = old_keys.map(|o| o.into_iter());
        for (index, new) in s.indexes.iter_mut().zip(new_keys) {
            let old_keys = match given_old.as_mut().and_then(|g| g.next()) {
                Some(keys) if old.is_some() => keys,
                _ => old.as_ref().map(|o| Self::keys_for(index, o)).unwrap_or_default(),
            };
            let (mut i, mut j) = (0, 0);
            loop {
                let order = match (old_keys.get(i), new.get(j)) {
                    (Some(a), Some(b)) => a.cmp(b),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => break,
                };
                match order {
                    std::cmp::Ordering::Less => {
                        let e = concat(&old_keys[i], k);
                        if index.entries.remove(&e) {
                            live = live.saturating_sub(entry_cost(&e));
                        }
                        i += 1;
                    }
                    std::cmp::Ordering::Greater => {
                        let e = concat(&new[j], k);
                        let cost = entry_cost(&e);
                        if index.entries.insert(e) {
                            live += cost;
                        }
                        j += 1;
                    }
                    std::cmp::Ordering::Equal => {
                        i += 1;
                        j += 1;
                    }
                }
            }
        }
        self.live = live;
        old
    }

    /// The keys a new value would give each of a store's indexes, made under `budget` (bytes: what is left of the
    /// quota), each key costing its bytes, the primary key's and an entry's overhead.
    pub fn keys_under(&self, store: u32, k: &[u8], value: &[u8], budget: &mut u64) -> Result<Vec<Vec<Vec<u8>>>, IdbError> {
        let s = self.store(store)?;
        let scan = value::scan(value).ok_or_else(|| IdbError::new("DataError", "malformed value"))?;
        let extra = k.len() + ENTRY_OVERHEAD as usize;
        s.indexes
            .iter()
            .map(|i| {
                value::index_keys(&scan, &i.key_path, i.multi_entry, extra, budget).map_err(|e| match e {
                    value::KeyError::TooLarge => IdbError::new("DataError", "an index key is larger than the store keeps"),
                    value::KeyError::OverBudget => IdbError::new("QuotaExceededError", "the origin's storage quota is exceeded"),
                })
            })
            .collect()
    }

    /// A record's index keys now, for each index (empty when there is no record), and what their entries cost (to be
    /// freed when it is overwritten or removed).
    pub fn old_keys(&self, store: u32, k: &[u8]) -> (Vec<Vec<Vec<u8>>>, u64) {
        let Ok(s) = self.store(store) else { return (Vec::new(), 0) };
        let Some(v) = s.records.get(k) else { return (s.indexes.iter().map(|_| Vec::new()).collect(), 0) };
        let keys: Vec<Vec<Vec<u8>>> = s.indexes.iter().map(|i| Self::keys_for(i, v)).collect();
        let cost = keys.iter().flatten().map(|ik| ik.len() as u64 + k.len() as u64 + ENTRY_OVERHEAD).sum();
        (keys, cost)
    }

    /// Whether putting a value with these index keys at `k` would break a unique index (another record has the key).
    pub fn unique_conflict(&self, store: u32, k: &[u8], keys: &[Vec<Vec<u8>>]) -> Result<bool, IdbError> {
        let s = self.store(store)?;
        for (index, keys) in s.indexes.iter().zip(keys).filter(|(i, _)| i.unique) {
            for ik in keys {
                let lo = Bound::Included(ik.clone());
                let hi = Bound::Excluded(after_all(ik));
                if let Some(e) = first_entry(&index.entries, lo.clone(), hi.clone()) {
                    let (_, pk) = split(e);
                    if pk != k || last_entry(&index.entries, lo, hi).map(|e| split(e).1) != Some(k) {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Fills an index from its store's records, its entries charged against `budget`.
    fn populate(s: &mut Store, at: usize, budget: &mut u64) -> Populated {
        let mut outcome = Populated::Done;
        let (records, indexes) = (&s.records, &mut s.indexes);
        let index = &mut indexes[at];
        for (k, v) in records {
            let Some(scan) = value::scan(v) else { continue };
            let keys = match value::index_keys(&scan, &index.key_path, index.multi_entry, k.len() + ENTRY_OVERHEAD as usize, budget) {
                Ok(keys) => keys,
                Err(value::KeyError::OverBudget) => return Populated::OverQuota,
                Err(value::KeyError::TooLarge) => return Populated::TooLarge,
            };
            for ik in keys {
                if index.unique {
                    let lo = Bound::Included(ik.clone());
                    let hi = Bound::Excluded(after_all(&ik));
                    if first_entry(&index.entries, lo, hi).is_some() {
                        outcome = Populated::Unique;
                    }
                }
                index.entries.insert(concat(&ik, k));
            }
        }
        outcome
    }

    pub fn create_store(&mut self, id: u32, name: Vec<u16>, key_path: KeyPath, auto_increment: bool) {
        self.next_store = self.next_store.max(id + 1);
        let s = Store { id, name, key_path, auto_increment, generator: 1.0, records: BTreeMap::new(), indexes: Vec::new() };
        self.live += store_schema_cost(&s);
        self.stores.push(s);
    }

    /// A new index, filled from its store's records under `budget`; it is created whatever the outcome (an abort of
    /// the upgrade removes it).
    pub fn create_index(&mut self, store: u32, id: u32, name: Vec<u16>, key_path: KeyPath, unique: bool, multi_entry: bool, budget: &mut u64) -> Result<Populated, IdbError> {
        self.next_index = self.next_index.max(id + 1);
        let s = self.store_mut(store)?;
        s.indexes.push(Index { id, name, key_path, unique, multi_entry, entries: BTreeSet::new() });
        let at = s.indexes.len() - 1;
        let outcome = Self::populate(s, at, budget);
        let cost = index_cost(&s.indexes[at]);
        self.live += cost;
        Ok(outcome)
    }

    pub fn index(&self, store: u32, id: u32) -> Result<&Index, IdbError> {
        self.store(store)?.indexes.iter().find(|i| i.id == id).ok_or_else(|| IdbError::new("InvalidStateError", "the index has been deleted"))
    }

    /// Removes the records of `range` from a store: their keys and values, in order (for the undo log).
    pub fn delete_range(&mut self, store: u32, range: &KeyRange) -> Result<Vec<(Vec<u8>, Vec<u8>)>, IdbError> {
        let s = self.store(store)?;
        let (lo, hi) = range.store_bounds();
        let keys: Vec<Vec<u8>> = if sane(&lo, &hi) { s.records.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).map(|(k, _)| k.clone()).collect() } else { Vec::new() };
        let mut removed = Vec::with_capacity(keys.len());
        for k in keys {
            if let Some(v) = self.set_record(store, &k, None, None) {
                removed.push((k, v));
            }
        }
        Ok(removed)
    }

    /// Empties a store: its records and index entries as they were.
    pub fn clear(&mut self, store: u32) -> Result<(BTreeMap<Vec<u8>, Vec<u8>>, Vec<BTreeSet<Vec<u8>>>), IdbError> {
        let s = self.store_mut(store)?;
        let records = std::mem::take(&mut s.records);
        let indexes: Vec<BTreeSet<Vec<u8>>> = s.indexes.iter_mut().map(|i| std::mem::take(&mut i.entries)).collect();
        let freed: u64 = records.iter().map(|(k, v)| record_cost(k, v)).sum::<u64>()
            + indexes.iter().flat_map(|e| e.iter()).map(|e| entry_cost(e)).sum::<u64>();
        self.live = self.live.saturating_sub(freed);
        Ok((records, indexes))
    }
    /// Possibly updates a store's key generator after a record was put with a number key: its previous value when it
    /// changed.
    pub fn bump_generator(&mut self, store: u32, k: &[u8]) -> Option<f64> {
        let x = key::as_number(k)?;
        let s = self.store_mut(store).ok()?;
        if !s.auto_increment {
            return None;
        }
        let value = x.min(GENERATOR_MAX).floor();
        if value >= s.generator {
            let old = s.generator;
            s.generator = value + 1.0;
            return Some(old);
        }
        None
    }

    /// The generator's next key, and its previous state (None: it has passed 2^53).
    pub fn generate(&mut self, store: u32) -> Result<Option<(f64, f64)>, IdbError> {
        let s = self.store_mut(store)?;
        if s.generator > GENERATOR_MAX {
            return Ok(None);
        }
        let old = s.generator;
        s.generator += 1.0;
        Ok(Some((old, old)))
    }

    pub fn undo(&mut self, u: Undo) {
        match u {
            Undo::Record { store, key, old } => {
                self.set_record(store, &key, old, None);
            }
            Undo::Clear { store, records, indexes } => {
                if let Some(at) = self.store_at(store) {
                    let s = &mut self.stores[at];
                    let costs = |r: &BTreeMap<Vec<u8>, Vec<u8>>, e: &mut dyn Iterator<Item = &BTreeSet<Vec<u8>>>| {
                        r.iter().map(|(k, v)| record_cost(k, v)).sum::<u64>() + e.flat_map(|x| x.iter()).map(|x| entry_cost(x)).sum::<u64>()
                    };
                    let now = costs(&s.records, &mut s.indexes.iter().map(|i| &i.entries));
                    let back = costs(&records, &mut indexes.iter());
                    s.records = records;
                    for (i, e) in s.indexes.iter_mut().zip(indexes) {
                        i.entries = e;
                    }
                    self.live = self.live.saturating_sub(now) + back;
                }
            }
            Undo::Generator { store, old } => {
                if let Ok(s) = self.store_mut(store) {
                    s.generator = old;
                }
            }
            Undo::CreateStore { store } => {
                if let Some(at) = self.store_at(store) {
                    let s = self.stores.remove(at);
                    self.live = self.live.saturating_sub(store_cost(&s));
                }
            }
            Undo::DeleteStore { store, at } => {
                self.live += store_cost(&store);
                self.stores.insert(at.min(self.stores.len()), store);
            }
            Undo::RenameStore { store, old } => {
                if let Some(at) = self.store_at(store) {
                    let s = &mut self.stores[at];
                    self.live = self.live.saturating_sub(units_cost(&s.name)) + units_cost(&old);
                    s.name = old;
                }
            }
            Undo::CreateIndex { store, index } => {
                if let Some(at) = self.store_at(store) {
                    let s = &mut self.stores[at];
                    if let Some(i) = s.indexes.iter().position(|i| i.id == index) {
                        let ix = s.indexes.remove(i);
                        self.live = self.live.saturating_sub(index_cost(&ix));
                    }
                }
            }
            Undo::DeleteIndex { store, index, at } => {
                if let Some(s_at) = self.store_at(store) {
                    self.live += index_cost(&index);
                    let s = &mut self.stores[s_at];
                    let at = at.min(s.indexes.len());
                    s.indexes.insert(at, index);
                }
            }
            Undo::RenameIndex { store, index, old } => {
                if let Some(at) = self.store_at(store)
                    && let Some(i) = self.stores[at].indexes.iter_mut().find(|i| i.id == index)
                {
                    let (was, now) = (units_cost(&i.name), units_cost(&old));
                    i.name = old;
                    self.live = self.live.saturating_sub(was) + now;
                }
            }
            Undo::Version { old } => self.version = old,
        }
    }

    /// The first record (or entry) of `range`: (key, primary key).
    pub fn first(&self, store: u32, index: Option<u32>, range: &KeyRange) -> Result<Option<Found>, IdbError> {
        let s = self.store(store)?;
        Ok(match index {
            None => {
                let (lo, hi) = range.store_bounds();
                first_in(&s.records, lo, hi).map(|(k, _)| Found { key: k.clone(), primary_key: k.clone() })
            }
            Some(i) => {
                let ix = self.index(store, i)?;
                let (lo, hi) = range.entry_bounds();
                first_entry(&ix.entries, lo, hi).map(|e| {
                    let (k, pk) = split(e);
                    Found { key: k.to_vec(), primary_key: pk.to_vec() }
                })
            }
        })
    }

    pub fn value(&self, store: u32, primary_key: &[u8]) -> Option<&Vec<u8>> {
        self.store(store).ok()?.records.get(primary_key)
    }

    /// Up to `count` (0: all) records or entries of `range`, in order: (key, primary key).
    pub fn all(&self, store: u32, index: Option<u32>, range: &KeyRange, count: u32, reverse: bool) -> Result<Vec<Found>, IdbError> {
        let s = self.store(store)?;
        let limit = if count == 0 { usize::MAX } else { count as usize };
        let mut out = Vec::new();
        match index {
            None => {
                let (lo, hi) = range.store_bounds();
                if sane(&lo, &hi) {
                    let it = s.records.range::<[u8], _>((as_ref(&lo), as_ref(&hi)));
                    let take = |(k, _): (&Vec<u8>, &Vec<u8>)| Found { key: k.clone(), primary_key: k.clone() };
                    if reverse { out.extend(it.rev().take(limit).map(take)) } else { out.extend(it.take(limit).map(take)) }
                }
            }
            Some(i) => {
                let ix = self.index(store, i)?;
                let (lo, hi) = range.entry_bounds();
                if sane(&lo, &hi) {
                    let it = ix.entries.range::<[u8], _>((as_ref(&lo), as_ref(&hi)));
                    let take = |e: &Vec<u8>| {
                        let (k, pk) = split(e);
                        Found { key: k.to_vec(), primary_key: pk.to_vec() }
                    };
                    if reverse { out.extend(it.rev().take(limit).map(take)) } else { out.extend(it.take(limit).map(take)) }
                }
            }
        }
        Ok(out)
    }

    pub fn count(&self, store: u32, index: Option<u32>, range: &KeyRange) -> Result<u64, IdbError> {
        let s = self.store(store)?;
        Ok(match index {
            None => {
                let (lo, hi) = range.store_bounds();
                if sane(&lo, &hi) { s.records.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).count() as u64 } else { 0 }
            }
            Some(i) => {
                let ix = self.index(store, i)?;
                let (lo, hi) = range.entry_bounds();
                if sane(&lo, &hi) { ix.entries.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).count() as u64 } else { 0 }
            }
        })
    }

    /// IndexedDB 3, "iterate a cursor": the record the cursor reaches (None: past the end).
    pub fn iterate(&self, store: u32, index: Option<u32>, c: &CursorStep) -> Result<Option<Found>, IdbError> {
        let s = self.store(store)?;
        let mut position = c.position.clone();
        let mut osp = c.object_store_position.clone();
        let mut found: Option<Found> = None;
        let mut count = c.count.max(1);
        while count > 0 {
            found = match index {
                None => {
                    let (rlo, rhi) = c.range.store_bounds();
                    match c.direction {
                        Direction::Next | Direction::NextUnique => {
                            let mut lo = rlo;
                            if let Some(k) = &c.key {
                                lo = max_lower(lo, Bound::Included(k.clone()));
                            }
                            if let Some(p) = &position {
                                lo = max_lower(lo, Bound::Excluded(p.clone()));
                            }
                            first_in(&s.records, lo, rhi).map(|(k, _)| Found { key: k.clone(), primary_key: k.clone() })
                        }
                        Direction::Prev | Direction::PrevUnique => {
                            let mut hi = rhi;
                            if let Some(k) = &c.key {
                                hi = min_upper(hi, Bound::Included(k.clone()));
                            }
                            if let Some(p) = &position {
                                hi = min_upper(hi, Bound::Excluded(p.clone()));
                            }
                            last_in(&s.records, rlo, hi).map(|(k, _)| Found { key: k.clone(), primary_key: k.clone() })
                        }
                    }
                }
                Some(i) => {
                    let ix = self.index(store, i)?;
                    let (rlo, rhi) = c.range.entry_bounds();
                    let entry = match c.direction {
                        Direction::Next => {
                            let mut lo = rlo;
                            if let Some(k) = &c.key {
                                lo = max_lower(lo, Bound::Included(match &c.primary_key {
                                    Some(pk) => concat(k, pk),
                                    None => k.clone(),
                                }));
                            }
                            if let Some(p) = &position {
                                lo = max_lower(lo, Bound::Excluded(concat(p, osp.as_deref().unwrap_or(&[]))));
                            }
                            first_entry(&ix.entries, lo, rhi).cloned()
                        }
                        Direction::NextUnique => {
                            let mut lo = rlo;
                            if let Some(k) = &c.key {
                                lo = max_lower(lo, Bound::Included(k.clone()));
                            }
                            if let Some(p) = &position {
                                lo = max_lower(lo, Bound::Excluded(after_all(p)));
                            }
                            first_entry(&ix.entries, lo, rhi).cloned()
                        }
                        Direction::Prev => {
                            let mut hi = rhi;
                            if let Some(k) = &c.key {
                                hi = min_upper(hi, match &c.primary_key {
                                    Some(pk) => Bound::Included(concat(k, pk)),
                                    None => Bound::Excluded(after_all(k)),
                                });
                            }
                            if let Some(p) = &position {
                                hi = min_upper(hi, Bound::Excluded(concat(p, osp.as_deref().unwrap_or(&[]))));
                            }
                            last_entry(&ix.entries, rlo, hi).cloned()
                        }
                        Direction::PrevUnique => {
                            let mut hi = rhi;
                            if let Some(k) = &c.key {
                                hi = min_upper(hi, Bound::Excluded(after_all(k)));
                            }
                            if let Some(p) = &position {
                                hi = min_upper(hi, Bound::Excluded(p.clone()));
                            }
                            // the last index key there, then its first entry
                            last_entry(&ix.entries, rlo, hi).and_then(|e| {
                                let (k, _) = split(e);
                                first_entry(&ix.entries, Bound::Included(k.to_vec()), Bound::Excluded(after_all(k))).cloned()
                            })
                        }
                    };
                    entry.map(|e| {
                        let (k, pk) = split(&e);
                        Found { key: k.to_vec(), primary_key: pk.to_vec() }
                    })
                }
            };
            let Some(f) = &found else { return Ok(None) };
            position = Some(f.key.clone());
            osp = Some(f.primary_key.clone());
            count -= 1;
        }
        Ok(found)
    }

    /// The whole database as journal operations (a compacted file's one frame).
    pub fn snapshot(&self, w: &mut Writer) {
        w.u8(op::META).units(&self.name).f64(self.version as f64);
        for s in &self.stores {
            w.u8(op::CREATE_STORE).u32(s.id).units(&s.name);
            write_key_path(w, &s.key_path);
            w.u8(s.auto_increment as u8);
            if s.auto_increment && s.generator != 1.0 {
                w.u8(op::GENERATOR).u32(s.id).f64(s.generator);
            }
            for i in &s.indexes {
                w.u8(op::CREATE_INDEX).u32(s.id).u32(i.id).units(&i.name);
                write_key_path(w, &i.key_path);
                w.u8(i.unique as u8).u8(i.multi_entry as u8);
            }
            for (k, v) in &s.records {
                w.u8(op::PUT).u32(s.id).bytes(k).bytes(v);
            }
        }
    }

    /// Replays one frame's operations (a file's), indexes left empty (`rebuild_indexes` fills them after the last
    /// frame). Err: the operations are not what this store writes (the file is damaged).
    pub fn replay(&mut self, payload: &[u8], first: bool) -> Result<(), IdbError> {
        let bad = || IdbError::new("UnknownError", "the database's file is damaged");
        let mut r = Reader::new(payload);
        let mut seen_meta = false;
        while !r.done() {
            let code = r.u8().map_err(|_| bad())?;
            let result: Result<(), IdbError> = (|| {
                match code {
                    op::META => {
                        // a frame starting the file: the database as it is (a compaction) or as it was made
                        self.name = r.units()?;
                        let v = r.f64()?;
                        if !(0.0..9007199254740992.0).contains(&v) || v.fract() != 0.0 {
                            return Err(bad());
                        }
                        self.version = v as u64;
                        seen_meta = true;
                    }
                    op::VERSION => {
                        let v = r.f64()?;
                        if !(1.0..9007199254740992.0).contains(&v) || v.fract() != 0.0 {
                            return Err(bad());
                        }
                        self.version = v as u64;
                    }
                    op::CREATE_STORE => {
                        let id = r.u32()?;
                        let name = r.units()?;
                        let path = read_key_path(&mut r)?;
                        let auto = r.u8()? != 0;
                        if id == u32::MAX || self.stores.len() >= MAX_STORES || self.store_at(id).is_some() || self.stores.iter().any(|s| s.name == name) {
                            return Err(bad());
                        }
                        self.create_store(id, name, path, auto);
                    }
                    op::DELETE_STORE => {
                        let at = self.store_at(r.u32()?).ok_or_else(bad)?;
                        let s = self.stores.remove(at);
                        let cost: u64 = s.records.iter().map(|(k, v)| record_cost(k, v)).sum();
                        self.live = self.live.saturating_sub(cost);
                    }
                    op::RENAME_STORE => {
                        let id = r.u32()?;
                        let name = r.units()?;
                        self.store_mut(id).map_err(|_| bad())?.name = name;
                    }
                    op::CREATE_INDEX => {
                        let store = r.u32()?;
                        let id = r.u32()?;
                        let name = r.units()?;
                        let path = read_key_path(&mut r)?;
                        let unique = r.u8()? != 0;
                        let multi = r.u8()? != 0;
                        if id == u32::MAX {
                            return Err(bad());
                        }
                        self.next_index = self.next_index.max(id + 1);
                        let s = self.store_mut(store).map_err(|_| bad())?;
                        if s.indexes.len() >= MAX_INDEXES {
                            return Err(bad());
                        }
                        if s.indexes.iter().any(|i| i.id == id || i.name == name) {
                            return Err(bad());
                        }
                        s.indexes.push(Index { id, name, key_path: path, unique, multi_entry: multi, entries: BTreeSet::new() });
                    }
                    op::DELETE_INDEX => {
                        let store = r.u32()?;
                        let id = r.u32()?;
                        let s = self.store_mut(store).map_err(|_| bad())?;
                        let at = s.indexes.iter().position(|i| i.id == id).ok_or_else(bad)?;
                        s.indexes.remove(at);
                    }
                    op::RENAME_INDEX => {
                        let store = r.u32()?;
                        let id = r.u32()?;
                        let name = r.units()?;
                        let s = self.store_mut(store).map_err(|_| bad())?;
                        s.indexes.iter_mut().find(|i| i.id == id).ok_or_else(bad)?.name = name;
                    }
                    op::PUT => {
                        let store = r.u32()?;
                        let k = r.bytes()?;
                        let v = r.bytes()?;
                        if !key::is_key(k) || value::scan(v).is_none() {
                            return Err(bad());
                        }
                        let at = self.store_at(store).ok_or_else(bad)?;
                        let s = &mut self.stores[at];
                        if let Some(old) = s.records.insert(k.to_vec(), v.to_vec()) {
                            self.live = self.live.saturating_sub(record_cost(k, &old));
                        }
                        self.live += record_cost(k, v);
                    }
                    op::DELETE_RANGE => {
                        let store = r.u32()?;
                        let range = KeyRange::read(&mut r)?;
                        let at = self.store_at(store).ok_or_else(bad)?;
                        let (lo, hi) = range.store_bounds();
                        if sane(&lo, &hi) {
                            let s = &mut self.stores[at];
                            let keys: Vec<Vec<u8>> = s.records.range::<[u8], _>((as_ref(&lo), as_ref(&hi))).map(|(k, _)| k.clone()).collect();
                            for k in keys {
                                if let Some(v) = s.records.remove(&k) {
                                    self.live = self.live.saturating_sub(record_cost(&k, &v));
                                }
                            }
                        }
                    }
                    op::CLEAR => {
                        let store = r.u32()?;
                        let at = self.store_at(store).ok_or_else(bad)?;
                        let records = std::mem::take(&mut self.stores[at].records);
                        let cost: u64 = records.iter().map(|(k, v)| record_cost(k, v)).sum();
                        self.live = self.live.saturating_sub(cost);
                    }
                    op::GENERATOR => {
                        let store = r.u32()?;
                        let g = r.f64()?;
                        if !(1.0..=GENERATOR_MAX + 1.0).contains(&g) {
                            return Err(bad());
                        }
                        self.store_mut(store).map_err(|_| bad())?.generator = g;
                    }
                    _ => return Err(bad()),
                }
                Ok(())
            })();
            result.map_err(|_| bad())?;
            if first && !seen_meta {
                return Err(bad());
            }
        }
        if first && !seen_meta {
            return Err(bad());
        }
        Ok(())
    }

    /// Fills every index from its store's records (after a replay), the whole database within `budget` (bytes: the
    /// quota left to it): the schema and records first, then each entry as it is made, so that a small file cannot
    /// make indexes of any size. Err: a unique index has a key twice, a key is too large (damaged), or the budget is
    /// passed. `live` is exact after it.
    pub fn rebuild_indexes(&mut self, budget: u64) -> Result<(), &'static str> {
        for s in &mut self.stores {
            for i in &mut s.indexes {
                i.entries.clear();
            }
        }
        let base = self.recount();
        if base > budget {
            return Err("the database is larger than its quota");
        }
        let mut left = budget - base;
        for s in &mut self.stores {
            for at in 0..s.indexes.len() {
                match Self::populate(s, at, &mut left) {
                    Populated::Done => {}
                    Populated::Unique | Populated::TooLarge => return Err("the database's file is damaged"),
                    Populated::OverQuota => return Err("the database is larger than its quota"),
                }
            }
        }
        self.live = self.recount();
        Ok(())
    }
}
