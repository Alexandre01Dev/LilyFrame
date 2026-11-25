//! A record's value as the JavaScript side serializes it (0866-indexeddb.js, `serializeValue`: HTML's structured
//! serialization of the clone, written as bytes), and what the store needs from it: the keys an index takes from it
//! (IndexedDB 3, "extract a key from a value using a key path"). Values read back from a file are not trusted: the
//! scan checks every length and count against the bytes, nests without recursion and refuses anything malformed.
//!
//! Layout: a version byte (1), then one value. A value is a tag and its data (little-endian):
//!   0 undefined, 1 null, 2 false, 3 true, 4 number (f64), 5 string (str), 6 bigint (str), 7 Date (f64),
//!   8 RegExp (str source, str flags), 9 Boolean object (u8), 10 Number object (f64), 11 String object (str),
//!   12 BigInt object (str), 13 object (u32 n, then n times str key and value), 14 array (u32 length, u32 n, then n
//!   times str key and value), 15 dense array (u32 length, then length values), 16 Map (u32 n, then n keys and values),
//!   17 Set (u32 n, then n values), 18 ArrayBuffer (u32 length, bytes), 19 view (u8 kind, u32 byte offset, u32 length,
//!   then its buffer: a value), 20 Blob (str type, u32 length, bytes), 21 File (str type, str name, f64 lastModified,
//!   u32 length, bytes), 22 Error (str name, str message, u8 has stack, str stack), 23 DOMException (str name, str
//!   message), 24 reference (u32: an earlier object's number).
//! A str is a u32 header (code units << 1 | 1 when two bytes each) and the units (Latin-1 bytes, or UTF-16LE). Objects
//! (tags 7 to 23) are numbered in the order they start; a reference names one already started (shared or cyclic).

use std::collections::BTreeSet;

use super::key;

pub const UNDEFINED: u8 = 0;
pub const NUMBER: u8 = 4;
pub const STRING: u8 = 5;
pub const BIGINT: u8 = 6;
pub const DATE: u8 = 7;
pub const REGEXP: u8 = 8;
pub const BOOLEAN_OBJECT: u8 = 9;
pub const NUMBER_OBJECT: u8 = 10;
pub const STRING_OBJECT: u8 = 11;
pub const BIGINT_OBJECT: u8 = 12;
pub const OBJECT: u8 = 13;
pub const ARRAY: u8 = 14;
pub const DENSE_ARRAY: u8 = 15;
pub const MAP: u8 = 16;
pub const SET: u8 = 17;
pub const ARRAY_BUFFER: u8 = 18;
pub const VIEW: u8 = 19;
pub const BLOB: u8 = 20;
pub const FILE: u8 = 21;
pub const ERROR: u8 = 22;
pub const DOM_EXCEPTION: u8 = 23;
pub const REFERENCE: u8 = 24;

/// Deepest nesting the scan accepts.
pub const MAX_DEPTH: usize = 10_000;

/// Element sizes of the views (kind: Int8Array 0, Uint8Array 1, Uint8ClampedArray 2, Int16Array 3, Uint16Array 4,
/// Int32Array 5, Uint32Array 6, Float32Array 7, Float64Array 8, BigInt64Array 9, BigUint64Array 10, DataView 11 (its
/// length in bytes), Float16Array 12).
const VIEW_SIZES: [usize; 13] = [1, 1, 1, 2, 2, 4, 4, 4, 8, 8, 8, 1, 2];

/// A string of the format: its units, read lazily.
#[derive(Clone, Copy)]
pub struct Str<'a> {
    bytes: &'a [u8],
    two: bool,
}

impl<'a> Str<'a> {
    pub fn len(&self) -> usize {
        if self.two { self.bytes.len() / 2 } else { self.bytes.len() }
    }
    pub fn units(&self) -> impl Iterator<Item = u16> + 'a {
        let (bytes, two) = (self.bytes, self.two);
        let n = if two { bytes.len() / 2 } else { bytes.len() };
        (0..n).map(move |i| if two { u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]) } else { bytes[i] as u16 })
    }
    pub fn eq_units(&self, other: &[u16]) -> bool {
        self.len() == other.len() && self.units().zip(other.iter()).all(|(a, &b)| a == b)
    }
}

/// Reads a str at `p`: the string and the offset after it.
pub fn read_str(b: &[u8], p: usize) -> Option<(Str<'_>, usize)> {
    let header = u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize;
    let two = header & 1 == 1;
    let n = (header >> 1).checked_mul(if two { 2 } else { 1 })?;
    let start = p + 4;
    let end = start.checked_add(n)?;
    Some((Str { bytes: b.get(start..end)?, two }, end))
}

fn u32_at(b: &[u8], p: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize)
}

fn f64_at(b: &[u8], p: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?))
}

/// A value checked from end to end, and where each of its objects starts and ends.
pub struct Scan<'a> {
    b: &'a [u8],
    /// (start, end) of each object by its number, in order of start.
    objects: Vec<(usize, usize)>,
}

struct Frame {
    remaining: usize,
    pairs: bool,
    object: usize,
}

/// Checks `b` as a serialized value (None: malformed).
pub fn scan(b: &[u8]) -> Option<Scan<'_>> {
    if b.first() != Some(&1) {
        return None;
    }
    let mut p = 1usize;
    let mut objects: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut root_read = false;
    loop {
        if let Some(f) = stack.last_mut() {
            if f.remaining == 0 {
                objects[f.object].1 = p;
                stack.pop();
                continue;
            }
            f.remaining -= 1;
            if f.pairs {
                p = read_str(b, p)?.1;
            }
        } else if root_read {
            break;
        } else {
            root_read = true;
        }
        let start = p;
        let tag = *b.get(p)?;
        p += 1;
        let left = b.len() - p;
        // An object's number, given as it starts (references name earlier ones only).
        let mut object = || {
            objects.push((start, 0));
            objects.len() - 1
        };
        match tag {
            0..=3 => {}
            NUMBER => p += 8,
            STRING | BIGINT => p = read_str(b, p)?.1,
            DATE | NUMBER_OBJECT => {
                let o = object();
                p += 8;
                objects[o].1 = p;
            }
            REGEXP => {
                let o = object();
                p = read_str(b, p)?.1;
                p = read_str(b, p)?.1;
                objects[o].1 = p;
            }
            BOOLEAN_OBJECT => {
                let o = object();
                p += 1;
                objects[o].1 = p;
            }
            STRING_OBJECT | BIGINT_OBJECT => {
                let o = object();
                p = read_str(b, p)?.1;
                objects[o].1 = p;
            }
            OBJECT | ARRAY | DENSE_ARRAY | MAP | SET => {
                let o = object();
                let (n, pairs) = match tag {
                    OBJECT => {
                        let n = u32_at(b, p)?;
                        p += 4;
                        (n, true)
                    }
                    ARRAY => {
                        let n = u32_at(b, p + 4)?;
                        p += 8;
                        (n, true)
                    }
                    MAP => {
                        let n = u32_at(b, p)?;
                        p += 4;
                        (n.checked_mul(2)?, false)
                    }
                    _ => {
                        let n = u32_at(b, p)?;
                        p += 4;
                        (n, false)
                    }
                };
                // each item takes a byte at least: a count beyond the bytes left is a lie
                if n > left {
                    return None;
                }
                stack.push(Frame { remaining: n, pairs, object: o });
                if stack.len() > MAX_DEPTH {
                    return None;
                }
            }
            ARRAY_BUFFER => {
                let o = object();
                let n = u32_at(b, p)?;
                p = p.checked_add(4 + n)?;
                objects[o].1 = p;
            }
            VIEW => {
                let o = object();
                let kind = *b.get(p)? as usize;
                if kind >= VIEW_SIZES.len() {
                    return None;
                }
                u32_at(b, p + 5)?;
                p += 9;
                stack.push(Frame { remaining: 1, pairs: false, object: o });
                if stack.len() > MAX_DEPTH {
                    return None;
                }
            }
            BLOB | FILE => {
                let o = object();
                p = read_str(b, p)?.1;
                if tag == FILE {
                    p = read_str(b, p)?.1;
                    p += 8;
                }
                let n = u32_at(b, p)?;
                p = p.checked_add(4 + n)?;
                objects[o].1 = p;
            }
            ERROR => {
                let o = object();
                p = read_str(b, p)?.1;
                p = read_str(b, p)?.1;
                let has = *b.get(p)?;
                p += 1;
                if has == 1 {
                    p = read_str(b, p)?.1;
                } else if has != 0 {
                    return None;
                }
                objects[o].1 = p;
            }
            DOM_EXCEPTION => {
                let o = object();
                p = read_str(b, p)?.1;
                p = read_str(b, p)?.1;
                objects[o].1 = p;
            }
            REFERENCE => {
                let index = u32_at(b, p)?;
                // (the number of objects started before this reference)
                if index >= objects.len() {
                    return None;
                }
                p += 4;
            }
            _ => return None,
        }
        if p > b.len() {
            return None;
        }
    }
    if p != b.len() {
        return None;
    }
    // A view's buffer must be an ArrayBuffer, its window inside it.
    let s = Scan { b, objects };
    for &(start, _) in &s.objects {
        if b[start] == VIEW && s.view_bytes(start).is_none() {
            return None;
        }
    }
    Some(s)
}

/// What a key path's identifier reaches: a value in the bytes, or one made by the lookup (a length, a Blob's type).
#[derive(Clone)]
pub enum Got<'a> {
    At(usize),
    Num(f64),
    Str(Str<'a>),
    Units(Vec<u16>),
}

impl<'a> Scan<'a> {
    pub fn root(&self) -> usize {
        1
    }

    /// The value at `p`, a reference followed to its object.
    fn deref(&self, p: usize) -> usize {
        if self.b[p] == REFERENCE {
            let index = u32_at(self.b, p + 1).unwrap_or(0);
            self.objects[index].0
        } else {
            p
        }
    }

    /// Where the value at `p` ends.
    fn end_of(&self, p: usize) -> usize {
        let b = self.b;
        match b[p] {
            0..=3 => p + 1,
            NUMBER => p + 9,
            STRING | BIGINT => read_str(b, p + 1).map_or(b.len(), |x| x.1),
            REFERENCE => p + 5,
            _ => match self.objects.binary_search_by_key(&p, |o| o.0) {
                Ok(i) => self.objects[i].1,
                Err(_) => b.len(),
            },
        }
    }

    /// The (key, value offset) pairs of an object or array at `p`.
    fn pairs(&self, p: usize) -> Vec<(Str<'a>, usize)> {
        let b = self.b;
        let (n, mut q) = match b[p] {
            OBJECT => (u32_at(b, p + 1).unwrap_or(0), p + 5),
            ARRAY => (u32_at(b, p + 5).unwrap_or(0), p + 9),
            _ => return Vec::new(),
        };
        let mut out = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let Some((k, v)) = read_str(b, q) else { break };
            out.push((k, v));
            q = self.end_of(v);
        }
        out
    }

    fn dense_items(&self, p: usize) -> Vec<usize> {
        let n = u32_at(self.b, p + 1).unwrap_or(0);
        let mut out = Vec::with_capacity(n.min(64));
        let mut q = p + 5;
        for _ in 0..n {
            out.push(q);
            q = self.end_of(q);
        }
        out
    }

    /// The bytes a view sees (None when its buffer is not an ArrayBuffer or the window is outside it).
    fn view_bytes(&self, p: usize) -> Option<&'a [u8]> {
        let b = self.b;
        let kind = *b.get(p + 1)? as usize;
        let offset = u32_at(b, p + 2)?;
        let length = u32_at(b, p + 6)?;
        let buffer = self.deref(p + 10);
        if b[buffer] != ARRAY_BUFFER {
            return None;
        }
        let n = u32_at(b, buffer + 1)?;
        let data = b.get(buffer + 5..buffer + 5 + n)?;
        let bytes = length.checked_mul(*VIEW_SIZES.get(kind)?)?;
        data.get(offset..offset.checked_add(bytes)?)
    }

    /// One identifier of a key path on what `got` is (IndexedDB 3, "evaluate a key path on a value", step 4).
    fn step(&self, got: &Got<'a>, identifier: &[u16]) -> Option<Got<'a>> {
        let is = |s: &str| s.encode_utf16().eq(identifier.iter().copied());
        let p = match got {
            Got::At(p) => self.deref(*p),
            Got::Str(s) => return is("length").then(|| Got::Num(s.len() as f64)),
            Got::Units(u) => return is("length").then(|| Got::Num(u.len() as f64)),
            Got::Num(_) => return None,
        };
        let b = self.b;
        match b[p] {
            STRING => {
                let (s, _) = read_str(b, p + 1)?;
                is("length").then(|| Got::Num(s.len() as f64))
            }
            STRING_OBJECT => {
                let (s, _) = read_str(b, p + 1)?;
                is("length").then(|| Got::Num(s.len() as f64))
            }
            ARRAY | DENSE_ARRAY if is("length") => Some(Got::Num(u32_at(b, p + 1)? as f64)),
            BLOB | FILE => {
                let (ty, mut q) = read_str(b, p + 1)?;
                let mut name = None;
                let mut modified = 0.0;
                if b[p] == FILE {
                    let (n, after) = read_str(b, q)?;
                    name = Some(n);
                    modified = f64_at(b, after)?;
                    q = after + 8;
                }
                let size = u32_at(b, q)? as f64;
                if is("size") {
                    Some(Got::Num(size))
                } else if is("type") {
                    Some(Got::Str(ty))
                } else if is("name") {
                    name.map(Got::Str)
                } else if is("lastModified") && name.is_some() {
                    Some(Got::Num(modified))
                } else {
                    None
                }
            }
            OBJECT | ARRAY => self.pairs(p).into_iter().find(|(k, _)| k.eq_units(identifier)).map(|(_, v)| Got::At(v)),
            _ => None,
        }
    }

    /// The value at a key path given as one string (possibly empty: the value itself), or None (failure).
    pub fn evaluate(&self, path: &[u16]) -> Option<Got<'a>> {
        let mut got = Got::At(self.root());
        if path.is_empty() {
            return Some(got);
        }
        for identifier in path.split(|&u| u == b'.' as u16) {
            got = self.step(&got, identifier)?;
        }
        Some(got)
    }

    /// The key `got` converts to (IndexedDB 3, "convert a value to a key"), appended to `out`: Ok(false) when invalid,
    /// Err when it would be bigger than the store keeps (`key::MAX_KEY_BYTES`), found before it is made.
    pub fn to_key(&self, got: &Got<'a>, out: &mut Vec<u8>) -> Result<bool, KeyError> {
        let mut seen = Vec::new();
        self.to_key_in(got, out, &mut seen)
    }

    fn room(out: &[u8], more: usize) -> Result<(), KeyError> {
        if out.len().saturating_add(more) > key::MAX_KEY_BYTES { Err(KeyError::TooLarge) } else { Ok(()) }
    }

    fn to_key_in(&self, got: &Got<'a>, out: &mut Vec<u8>, seen: &mut Vec<usize>) -> Result<bool, KeyError> {
        let p = match got {
            Got::Num(x) => {
                if x.is_nan() {
                    return Ok(false);
                }
                Self::room(out, 9)?;
                key::push_number(out, key::NUMBER, *x);
                return Ok(true);
            }
            Got::Str(s) => {
                Self::room(out, s.len().saturating_mul(3).saturating_add(2))?;
                key::push_string(out, s.units());
                return Ok(true);
            }
            Got::Units(u) => {
                Self::room(out, u.len().saturating_mul(3).saturating_add(2))?;
                key::push_string(out, u.iter().copied());
                return Ok(true);
            }
            Got::At(p) => self.deref(*p),
        };
        let b = self.b;
        match b[p] {
            NUMBER | DATE => {
                let Some(x) = f64_at(b, p + 1) else { return Ok(false) };
                if x.is_nan() {
                    return Ok(false);
                }
                Self::room(out, 9)?;
                key::push_number(out, if b[p] == NUMBER { key::NUMBER } else { key::DATE }, x);
                Ok(true)
            }
            STRING => match read_str(b, p + 1) {
                Some((s, _)) => {
                    Self::room(out, s.len().saturating_mul(3).saturating_add(2))?;
                    key::push_string(out, s.units());
                    Ok(true)
                }
                None => Ok(false),
            },
            ARRAY_BUFFER => {
                let Some(n) = u32_at(b, p + 1) else { return Ok(false) };
                let Some(data) = b.get(p + 5..p + 5 + n) else { return Ok(false) };
                Self::room(out, data.len().saturating_mul(2).saturating_add(2))?;
                key::push_binary(out, data);
                Ok(true)
            }
            VIEW => match self.view_bytes(p) {
                Some(data) => {
                    Self::room(out, data.len().saturating_mul(2).saturating_add(2))?;
                    key::push_binary(out, data);
                    Ok(true)
                }
                None => Ok(false),
            },
            ARRAY | DENSE_ARRAY => {
                if seen.contains(&p) || seen.len() >= key::MAX_DEPTH {
                    return Ok(false);
                }
                let Some(items) = self.array_items(p) else { return Ok(false) };
                // (the spec's `seen` is never emptied: an array met twice, even not in a cycle, makes no key)
                seen.push(p);
                Self::room(out, 2)?;
                out.push(key::ARRAY);
                for item in items {
                    if !self.to_key_in(&Got::At(item), out, seen)? {
                        return Ok(false);
                    }
                }
                Self::room(out, 1)?;
                out.push(0);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// An array's elements 0..length in order, or None when one is missing (a hole makes no key).
    fn array_items(&self, p: usize) -> Option<Vec<usize>> {
        if self.b[p] == DENSE_ARRAY {
            return Some(self.dense_items(p));
        }
        let length = u32_at(self.b, p + 1)?;
        let pairs = self.pairs(p);
        if pairs.len() < length {
            return None;
        }
        let mut items = vec![usize::MAX; length];
        for (k, v) in pairs {
            if let Some(i) = array_index(&k)
                && i < length
            {
                items[i] = v;
            }
        }
        (!items.contains(&usize::MAX)).then_some(items)
    }

    /// The keys of a multiEntry index from `got` (each valid element of an array, once, in order), or its one key.
    /// Each new key costs its length and `extra` against `budget`, charged as it is made.
    pub fn multi_keys(&self, got: &Got<'a>, extra: usize, budget: &mut u64) -> Result<Vec<Vec<u8>>, KeyError> {
        if let Got::At(p) = got {
            let p = self.deref(*p);
            if matches!(self.b[p], ARRAY | DENSE_ARRAY) {
                let items: Vec<usize> = if self.b[p] == DENSE_ARRAY {
                    self.dense_items(p)
                } else {
                    self.pairs(p).into_iter().filter(|(k, _)| array_index(k).is_some()).map(|(_, v)| v).collect()
                };
                let mut keys: BTreeSet<Vec<u8>> = BTreeSet::new();
                let mut seen = vec![p];
                for item in items {
                    let mut k = Vec::new();
                    if self.to_key_in(&Got::At(item), &mut k, &mut seen)? && !keys.contains(&k) {
                        if keys.len() >= MAX_MULTI_KEYS {
                            return Err(KeyError::TooLarge);
                        }
                        charge(k.len() + extra, budget)?;
                        keys.insert(k);
                    }
                }
                return Ok(keys.into_iter().collect());
            }
        }
        let mut k = Vec::new();
        if self.to_key(got, &mut k)? {
            charge(k.len() + extra, budget)?;
            Ok(vec![k])
        } else {
            Ok(Vec::new())
        }
    }
}

/// Why an index's keys could not be made: one is bigger than the store keeps (or too many for one record), or they
/// cost more than what is left of the quota.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyError {
    TooLarge,
    OverBudget,
}

/// The keys one record may give one multiEntry index.
pub const MAX_MULTI_KEYS: usize = 1_000_000;

fn charge(cost: usize, budget: &mut u64) -> Result<(), KeyError> {
    let cost = cost as u64;
    if *budget < cost {
        return Err(KeyError::OverBudget);
    }
    *budget -= cost;
    Ok(())
}

/// A canonical array index ("0", "17": no sign, no leading zero).
fn array_index(k: &Str) -> Option<usize> {
    let n = k.len();
    if n == 0 || n > 10 {
        return None;
    }
    let mut v: usize = 0;
    for (i, u) in k.units().enumerate() {
        if !(b'0' as u16..=b'9' as u16).contains(&u) || (i == 0 && u == b'0' as u16 && n > 1) {
            return None;
        }
        v = v * 10 + (u - b'0' as u16) as usize;
    }
    (v < u32::MAX as usize).then_some(v)
}

/// A key path: none, one string, or a list of strings (IndexedDB 3 §2.5).
#[derive(Clone, Debug, PartialEq)]
pub enum KeyPath {
    None,
    One(Vec<u16>),
    List(Vec<Vec<u16>>),
}

/// The keys an index takes from a value, sorted, each once: none when the path fails or the result is not a valid
/// key. Each costs its length and `extra` (the primary key, an entry's overhead) against `budget`, charged as the keys
/// are made: Err before more is allocated than the quota has left.
pub fn index_keys(scan: &Scan, path: &KeyPath, multi_entry: bool, extra: usize, budget: &mut u64) -> Result<Vec<Vec<u8>>, KeyError> {
    match path {
        KeyPath::None => Ok(Vec::new()),
        KeyPath::One(p) => {
            let Some(got) = scan.evaluate(p) else { return Ok(Vec::new()) };
            if multi_entry {
                scan.multi_keys(&got, extra, budget)
            } else {
                let mut k = Vec::new();
                if scan.to_key(&got, &mut k)? {
                    charge(k.len() + extra, budget)?;
                    Ok(vec![k])
                } else {
                    Ok(Vec::new())
                }
            }
        }
        KeyPath::List(paths) => {
            // an array of the values each path reaches, converted as one array key
            let mut out = vec![key::ARRAY];
            for p in paths {
                let Some(got) = scan.evaluate(p) else { return Ok(Vec::new()) };
                if !scan.to_key(&got, &mut out)? {
                    return Ok(Vec::new());
                }
            }
            out.push(0);
            if out.len() > key::MAX_KEY_BYTES {
                return Err(KeyError::TooLarge);
            }
            charge(out.len() + extra, budget)?;
            Ok(vec![out])
        }
    }
}

/// The same with no budget (keys the store already accepted once: an old value, an undo).
pub fn index_keys_free(scan: &Scan, path: &KeyPath, multi_entry: bool) -> Vec<Vec<u8>> {
    let mut unbounded = u64::MAX;
    index_keys(scan, path, multi_entry, 0, &mut unbounded).unwrap_or_default()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small writer of the format, for tests.
    pub struct W(pub Vec<u8>);
    impl W {
        pub fn new() -> W {
            W(vec![1])
        }
        pub fn tag(&mut self, t: u8) -> &mut Self {
            self.0.push(t);
            self
        }
        pub fn u32(&mut self, n: u32) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn f64(&mut self, x: f64) -> &mut Self {
            self.0.extend_from_slice(&x.to_le_bytes());
            self
        }
        pub fn str(&mut self, s: &str) -> &mut Self {
            let units: Vec<u16> = s.encode_utf16().collect();
            if units.iter().all(|&u| u < 256) {
                self.u32((units.len() as u32) << 1);
                self.0.extend(units.iter().map(|&u| u as u8));
            } else {
                self.u32((units.len() as u32) << 1 | 1);
                for u in units {
                    self.0.extend_from_slice(&u.to_le_bytes());
                }
            }
            self
        }
    }

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn ik(s: &Scan, path: &KeyPath, multi: bool) -> Vec<Vec<u8>> {
        let mut unbounded = u64::MAX;
        index_keys(s, path, multi, 0, &mut unbounded).unwrap_or_default()
    }

    /// Views sharing one buffer make a key bigger than the store keeps: refused before it is made, whatever the budget;
    /// a budget smaller than the keys stops them as they are made.
    #[test]
    fn keys_are_bounded_as_they_are_made() {
        // { a: [400 views of one 64 KB buffer] }: 400 binary keys of ~128 KB each in an array key
        let mut w = W::new();
        w.tag(OBJECT).u32(1).str("a").tag(DENSE_ARRAY).u32(400);
        w.tag(VIEW).tag(1).u32(0).u32(65000).tag(ARRAY_BUFFER).u32(65536);
        // (bytes that differ, so that each window is another key)
        w.0.extend((0..65536u32).map(|i| (i % 251) as u8));
        for i in 1..400u32 {
            // (objects: 0 the object, 1 the array, 2 the first view, 3 the buffer)
            w.tag(VIEW).tag(1).u32(i).u32(65000).tag(REFERENCE).u32(3);
        }
        let s = scan(&w.0).expect("well formed");
        let mut unbounded = u64::MAX;
        assert_eq!(index_keys(&s, &KeyPath::One(u("a")), false, 0, &mut unbounded), Err(KeyError::TooLarge));
        // multiEntry: each view one key of ~130 KB; a budget of 1 MB stops them at the 8th
        let mut budget = 1u64 << 20;
        assert_eq!(index_keys(&s, &KeyPath::One(u("a")), true, 10, &mut budget), Err(KeyError::OverBudget));
        // a numbers' array: its keys sorted, each once
        let mut w = W::new();
        w.tag(DENSE_ARRAY).u32(4).tag(NUMBER).f64(3.0).tag(NUMBER).f64(1.0).tag(NUMBER).f64(3.0).tag(NUMBER).f64(2.0);
        let s = scan(&w.0).unwrap();
        let mut budget = 1000;
        let keys = index_keys(&s, &KeyPath::One(vec![]), true, 5, &mut budget).unwrap();
        assert_eq!(keys, vec![key::number(1.0), key::number(2.0), key::number(3.0)]);
        assert_eq!(budget, 1000 - 3 * (9 + 5));
    }

    #[test]
    fn key_paths_reach_into_objects_arrays_and_files() {
        // { id: 7, name: "é", tags: ["a", "b", "a", {}], blob: File }
        let mut w = W::new();
        w.tag(OBJECT).u32(4);
        w.str("id").tag(NUMBER).f64(7.0);
        w.str("name").tag(STRING).str("é");
        w.str("tags").tag(DENSE_ARRAY).u32(4).tag(STRING).str("a").tag(STRING).str("b").tag(STRING).str("a").tag(OBJECT).u32(0);
        w.str("f").tag(FILE).str("text/plain").str("x.txt").f64(1234.0).u32(3);
        w.0.extend_from_slice(b"abc");
        let s = scan(&w.0).expect("well formed");
        let k = ik(&s, &KeyPath::One(u("id")), false);
        assert_eq!(k, vec![key::number(7.0)]);
        let k = ik(&s, &KeyPath::One(u("tags")), true);
        assert_eq!(k.len(), 2, "a, b once each; the object is not a key");
        assert!(ik(&s, &KeyPath::One(u("tags")), false).is_empty(), "an array with an object is no key");
        assert_eq!(ik(&s, &KeyPath::One(u("tags.length")), false), vec![key::number(4.0)]);
        assert_eq!(ik(&s, &KeyPath::One(u("name.length")), false), vec![key::number(1.0)]);
        assert_eq!(ik(&s, &KeyPath::One(u("f.size")), false), vec![key::number(3.0)]);
        assert_eq!(ik(&s, &KeyPath::One(u("f.lastModified")), false), vec![key::number(1234.0)]);
        assert!(ik(&s, &KeyPath::One(u("missing")), false).is_empty());
        let both = ik(&s, &KeyPath::List(vec![u("id"), u("name")]), false);
        assert_eq!(both.len(), 1);
        assert!(key::is_key(&both[0]));
    }

    #[test]
    fn cycles_and_references_are_followed_safely() {
        // a = [a]: a cyclic array is no key
        let mut w = W::new();
        w.tag(DENSE_ARRAY).u32(1).tag(REFERENCE).u32(0);
        let s = scan(&w.0).unwrap();
        assert!(ik(&s, &KeyPath::One(vec![]), false).is_empty());
        // a reference to an object not yet started is refused
        let mut w = W::new();
        w.tag(REFERENCE).u32(0);
        assert!(scan(&w.0).is_none());
    }

    /// Seeded mutations of valid values: the scan and every key path on what it accepts never panic.
    #[test]
    fn mutated_values_never_panic() {
        let mut w = W::new();
        w.tag(OBJECT).u32(3);
        w.str("k").tag(DENSE_ARRAY).u32(2).tag(NUMBER).f64(1.0).tag(VIEW).tag(1).u32(1).u32(2).tag(ARRAY_BUFFER).u32(4);
        w.0.extend_from_slice(&[1, 2, 3, 4]);
        w.str("m").tag(MAP).u32(1).tag(STRING).str("x").tag(REFERENCE).u32(0);
        w.str("t").tag(ARRAY).u32(3).u32(2).str("0").tag(NUMBER).f64(2.0).str("2").tag(DATE).f64(5.0);
        let base = w.0.clone();
        assert!(scan(&base).is_some());
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let mut b = base.clone();
            match next() % 4 {
                0 => {
                    let i = (next() as usize) % b.len();
                    b[i] ^= 1 << (next() % 8);
                }
                1 => b.truncate((next() as usize) % b.len()),
                2 => {
                    let i = (next() as usize) % b.len();
                    b[i] = next() as u8;
                }
                _ => {
                    let i = (next() as usize) % b.len();
                    let v = (next() as u32).to_le_bytes();
                    for (j, x) in v.iter().enumerate() {
                        if let Some(y) = b.get_mut(i + j) {
                            *y = *x;
                        }
                    }
                }
            }
            if let Some(s) = scan(&b) {
                for path in ["k", "k.length", "m", "t", "t.length", ""] {
                    let _ = ik(&s, &KeyPath::One(u(path)), true);
                    let _ = ik(&s, &KeyPath::One(u(path)), false);
                }
            }
        }
    }
}
