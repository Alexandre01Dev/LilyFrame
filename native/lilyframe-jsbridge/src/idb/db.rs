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
    /// bytes counted against the quota (records' keys and values, and their overhead)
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

fn record_cost(k: &[u8], v: &[u8]) -> u64 {
    k.len() as u64 + v.len() as u64 + RECORD_OVERHEAD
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

    /// The index keys `value` gives `index` (none for a value that does not scan).
    fn keys_for(index: &Index, value: &[u8]) -> Vec<Vec<u8>> {
        match value::scan(value) {
            Some(s) => value::index_keys(&s, &index.key_path, index.multi_entry),
            None => Vec::new(),
        }
    }

    /// Sets (or removes) one record, keeping its store's indexes and the live size; the old value is returned. No
    /// constraint is checked here.
    pub fn set_record(&mut self, store: u32, k: &[u8], v: Option<Vec<u8>>) -> Option<Vec<u8>> {
        let Some(at) = self.store_at(store) else { return None };
        let s = &mut self.stores[at];
        let old = match v {
            Some(v) => {
                for index in &mut s.indexes {
                    for ik in Self::keys_for(index, &v) {
                        index.entries.insert(concat(&ik, k));
                    }
                }
                self.live += record_cost(k, &v);
                s.records.insert(k.to_vec(), v)
            }
            None => s.records.remove(k),
        };
        if let Some(old) = &old {
            self.live = self.live.saturating_sub(record_cost(k, old));
            let new = s.records.get(k);
            for index in &mut s.indexes {
                let keep: Vec<Vec<u8>> = new.map(|v| Self::keys_for(index, v)).unwrap_or_default();
                for ik in Self::keys_for(index, old) {
                    if !keep.contains(&ik) {
                        index.entries.remove(&concat(&ik, k));
                    }
                }
            }
        }
        old
    }

    /// Whether putting `value` at `k` would break a unique index (another record has the same index key).
    pub fn unique_conflict(&self, store: u32, k: &[u8], value: &[u8]) -> Result<bool, IdbError> {
        let s = self.store(store)?;
        let Some(scan) = value::scan(value) else { return Err(IdbError::new("DataError", "malformed value")) };
        for index in s.indexes.iter().filter(|i| i.unique) {
            for ik in value::index_keys(&scan, &index.key_path, index.multi_entry) {
                let lo = Bound::Included(ik.clone());
                let hi = Bound::Excluded(after_all(&ik));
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

    /// Fills a new index from its store's records: false when a unique index meets the same key twice.
    fn populate(s: &mut Store, at: usize) -> bool {
        let mut ok = true;
        let (records, indexes) = (&s.records, &mut s.indexes);
        let index = &mut indexes[at];
        for (k, v) in records {
            for ik in Self::keys_for(index, v) {
                if index.unique {
                    let lo = Bound::Included(ik.clone());
                    let hi = Bound::Excluded(after_all(&ik));
                    if first_entry(&index.entries, lo, hi).is_some() {
                        ok = false;
                    }
                }
                index.entries.insert(concat(&ik, k));
            }
        }
        ok
    }

    pub fn create_store(&mut self, id: u32, name: Vec<u16>, key_path: KeyPath, auto_increment: bool) {
        self.next_store = self.next_store.max(id + 1);
        self.stores.push(Store { id, name, key_path, auto_increment, generator: 1.0, records: BTreeMap::new(), indexes: Vec::new() });
    }

    /// A new index, filled: (its id, whether a unique constraint failed).
    pub fn create_index(&mut self, store: u32, id: u32, name: Vec<u16>, key_path: KeyPath, unique: bool, multi_entry: bool) -> Result<bool, IdbError> {
        self.next_index = self.next_index.max(id + 1);
        let s = self.store_mut(store)?;
        s.indexes.push(Index { id, name, key_path, unique, multi_entry, entries: BTreeSet::new() });
        let at = s.indexes.len() - 1;
        Ok(Self::populate(s, at))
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
            if let Some(v) = self.set_record(store, &k, None) {
                removed.push((k, v));
            }
        }
        Ok(removed)
    }

    /// Empties a store: its records and index entries as they were.
    pub fn clear(&mut self, store: u32) -> Result<(BTreeMap<Vec<u8>, Vec<u8>>, Vec<BTreeSet<Vec<u8>>>), IdbError> {
        let s = self.store_mut(store)?;
        let records = std::mem::take(&mut s.records);
        let indexes = s.indexes.iter_mut().map(|i| std::mem::take(&mut i.entries)).collect();
        let freed: u64 = records.iter().map(|(k, v)| record_cost(k, v)).sum();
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
                self.set_record(store, &key, old);
            }
            Undo::Clear { store, records, indexes } => {
                if let Ok(s) = self.store_mut(store) {
                    let cost: u64 = records.iter().map(|(k, v)| record_cost(k, v)).sum();
                    let now: u64 = s.records.iter().map(|(k, v)| record_cost(k, v)).sum();
                    s.records = records;
                    for (i, e) in s.indexes.iter_mut().zip(indexes) {
                        i.entries = e;
                    }
                    self.live = self.live.saturating_sub(now) + cost;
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
                    let cost: u64 = s.records.iter().map(|(k, v)| record_cost(k, v)).sum();
                    self.live = self.live.saturating_sub(cost);
                }
            }
            Undo::DeleteStore { store, at } => {
                let cost: u64 = store.records.iter().map(|(k, v)| record_cost(k, v)).sum();
                self.live += cost;
                self.stores.insert(at.min(self.stores.len()), store);
            }
            Undo::RenameStore { store, old } => {
                if let Ok(s) = self.store_mut(store) {
                    s.name = old;
                }
            }
            Undo::CreateIndex { store, index } => {
                if let Ok(s) = self.store_mut(store) {
                    s.indexes.retain(|i| i.id != index);
                }
            }
            Undo::DeleteIndex { store, index, at } => {
                if let Ok(s) = self.store_mut(store) {
                    let at = at.min(s.indexes.len());
                    s.indexes.insert(at, index);
                }
            }
            Undo::RenameIndex { store, index, old } => {
                if let Ok(s) = self.store_mut(store)
                    && let Some(i) = s.indexes.iter_mut().find(|i| i.id == index)
                {
                    i.name = old;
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
                        if id == u32::MAX || self.store_at(id).is_some() || self.stores.iter().any(|s| s.name == name) {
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

    /// Fills every index from its store's records (after a replay). False: a unique index has a key twice (damaged).
    pub fn rebuild_indexes(&mut self) -> bool {
        let mut ok = true;
        for s in &mut self.stores {
            for at in 0..s.indexes.len() {
                s.indexes[at].entries.clear();
                ok &= Self::populate(s, at);
            }
        }
        ok
    }
}
