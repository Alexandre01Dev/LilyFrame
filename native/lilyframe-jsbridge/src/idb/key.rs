//! Keys as bytes whose order is IndexedDB's order of keys (IndexedDB 3, "compare two keys"): a byte comparison of two
//! encoded keys is the comparison of the keys, so records and index entries live in ordered maps of byte strings and a
//! key range is a range of byte strings. The JavaScript side (0866-indexeddb.js) encodes and decodes the same way.
//!
//! - number: 0x10, then the IEEE 754 double in 8 bytes, big-endian, its sign bit flipped (positive) or all its bits
//!   flipped (negative), so that the bytes sort as the numbers do; -0 is written as +0 (they are the same key);
//! - date: 0x20, then its time value as a number's 8 bytes;
//! - string: 0x30, then each UTF-16 code unit u (keys sort by code units, not code points): u + 1 in one byte for u up
//!   to 0x7E, two bytes 0x80 | (v >> 8), v & 0xFF for v = u - 0x7F up to 0x3FFF, three bytes 0xC0, v >> 8, v & 0xFF for
//!   v = u - 0x407F above; then 0x00;
//! - binary: 0x40, then 0x01 and the byte for each byte, then 0x00;
//! - array: 0x50, then each key, then 0x00.
//!
//! Every key is self-delimiting (no key is a proper prefix of another), so an index entry is its key followed by the
//! record's primary key, and the entries of one index key K are exactly those between K and K + [0xFF].

pub const NUMBER: u8 = 0x10;
pub const DATE: u8 = 0x20;
pub const STRING: u8 = 0x30;
pub const BINARY: u8 = 0x40;
pub const ARRAY: u8 = 0x50;

/// Deepest nesting of arrays in a key the store accepts (deeper is refused as invalid).
pub const MAX_DEPTH: usize = 256;
/// The biggest key the store keeps, encoded (a primary key or an index key): bigger is refused (DataError), so that a
/// small value cannot make an index of any size (views sharing one buffer, a binary key's bytes doubled).
pub const MAX_KEY_BYTES: usize = 1 << 20;

fn order_bits(x: f64) -> [u8; 8] {
    let x = if x == 0.0 { 0.0 } else { x };
    let bits = x.to_bits();
    let bits = if bits >> 63 == 1 { !bits } else { bits | (1 << 63) };
    bits.to_be_bytes()
}

fn from_order_bits(b: &[u8]) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[..8]);
    let bits = u64::from_be_bytes(a);
    let bits = if bits >> 63 == 1 { bits & !(1 << 63) } else { !bits };
    f64::from_bits(bits)
}

pub fn push_number(out: &mut Vec<u8>, tag: u8, x: f64) {
    out.push(tag);
    out.extend_from_slice(&order_bits(x));
}

pub fn push_string(out: &mut Vec<u8>, units: impl IntoIterator<Item = u16>) {
    out.push(STRING);
    for u in units {
        if u <= 0x7E {
            out.push(u as u8 + 1);
        } else if u <= 0x407E {
            let v = u - 0x7F;
            out.push(0x80 | (v >> 8) as u8);
            out.push(v as u8);
        } else {
            let v = u - 0x407F;
            out.push(0xC0);
            out.push((v >> 8) as u8);
            out.push(v as u8);
        }
    }
    out.push(0);
}

pub fn push_binary(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(BINARY);
    for &b in bytes {
        out.push(1);
        out.push(b);
    }
    out.push(0);
}

pub fn number(x: f64) -> Vec<u8> {
    let mut out = Vec::with_capacity(9);
    push_number(&mut out, NUMBER, x);
    out
}

/// The length of the key at the start of `b`, or None when `b` does not start with a well-formed key.
pub fn key_len(b: &[u8]) -> Option<usize> {
    let mut p = 0usize;
    let mut depth = 0usize;
    loop {
        let tag = *b.get(p)?;
        p += 1;
        match tag {
            NUMBER | DATE => {
                if b.len() < p + 8 {
                    return None;
                }
                let x = from_order_bits(&b[p..p + 8]);
                // (-0 is written as +0: its own bytes would make a second key equal to 0)
                if x.is_nan() || (x == 0.0 && x.is_sign_negative()) {
                    return None;
                }
                p += 8;
            }
            STRING => loop {
                let c = *b.get(p)?;
                p += 1;
                match c {
                    0 => break,
                    1..=0x7F => {}
                    0x80..=0xBF => {
                        b.get(p)?;
                        p += 1;
                    }
                    0xC0 => {
                        let hi = *b.get(p)? as u16;
                        let lo = *b.get(p + 1)? as u16;
                        if (hi << 8 | lo) > 0xFFFF - 0x407F {
                            return None;
                        }
                        p += 2;
                    }
                    _ => return None,
                }
            },
            BINARY => loop {
                match *b.get(p)? {
                    0 => {
                        p += 1;
                        break;
                    }
                    1 => {
                        b.get(p + 1)?;
                        p += 2;
                    }
                    _ => return None,
                }
            },
            ARRAY => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return None;
                }
                continue;
            }
            0 if depth > 0 => {
                depth -= 1;
            }
            _ => return None,
        }
        if depth == 0 {
            return Some(p);
        }
    }
}

/// Whether `b` is exactly one well-formed key, within the size the store keeps.
pub fn is_key(b: &[u8]) -> bool {
    b.len() <= MAX_KEY_BYTES && key_len(b) == Some(b.len())
}

/// A number key's value (None for any other key).
pub fn as_number(b: &[u8]) -> Option<f64> {
    (b.len() == 9 && b[0] == NUMBER).then(|| from_order_bits(&b[1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> Vec<u8> {
        let mut v = Vec::new();
        push_string(&mut v, text.encode_utf16());
        v
    }

    #[test]
    fn bytes_sort_as_keys_do() {
        let mut keys = vec![
            number(f64::NEG_INFINITY),
            number(-1e300),
            number(-1.0),
            number(-0.0),
            number(5e-324),
            number(1.0),
            number(f64::INFINITY),
        ];
        let mut d = Vec::new();
        push_number(&mut d, DATE, -5.0);
        keys.push(d);
        let mut d = Vec::new();
        push_number(&mut d, DATE, 0.0);
        keys.push(d);
        keys.push(s(""));
        keys.push(s("\u{0}"));
        keys.push(s("A"));
        keys.push(s("a"));
        keys.push(s("ab"));
        keys.push(s("\u{7f}"));
        keys.push(s("\u{407e}"));
        keys.push(s("\u{407f}"));
        // a lone high surrogate sorts below U+E000 (code units, not code points)
        let mut sur = Vec::new();
        push_string(&mut sur, [0xD800u16]);
        keys.push(sur);
        keys.push(s("\u{e000}"));
        keys.push(s("\u{ffff}"));
        let mut b = Vec::new();
        push_binary(&mut b, &[]);
        keys.push(b);
        let mut b = Vec::new();
        push_binary(&mut b, &[0]);
        keys.push(b);
        let mut b = Vec::new();
        push_binary(&mut b, &[0xFF]);
        keys.push(b);
        keys.push(vec![ARRAY, 0]);
        let mut a = vec![ARRAY];
        a.extend(number(1.0));
        a.push(0);
        keys.push(a);
        for k in &keys {
            assert!(is_key(k), "{k:?}");
        }
        for w in keys.windows(2) {
            assert!(w[0] < w[1], "{:?} < {:?}", w[0], w[1]);
        }
        assert_eq!(number(-0.0), number(0.0));
        assert_eq!(as_number(&number(42.5)), Some(42.5));
    }

    #[test]
    fn malformed_keys_are_refused() {
        let minus_zero = [0x10, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        for bad in [&[][..], &[0x10, 1, 2], &[0x30, 0xC0, 0xFF, 0xFF, 0], &[0x40, 2, 0], &[0x50], &[0x99], &[0x50, 0x50, 0], &minus_zero] {
            assert!(!is_key(bad), "{bad:?}");
        }
        let deep: Vec<u8> = std::iter::repeat_n(ARRAY, MAX_DEPTH + 1).chain(std::iter::repeat_n(0, MAX_DEPTH + 1)).collect();
        assert!(!is_key(&deep));
    }
}
