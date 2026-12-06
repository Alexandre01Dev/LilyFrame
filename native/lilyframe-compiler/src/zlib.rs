//! zlib (RFC 1950) streams, standard library only: written in stored DEFLATE blocks (a bundle's media deltas), and
//! read back whatever their blocks (the C# writes them compressed). FrogLight decodes with it too (lilyframe-host's
//! `inflate`, which reserves what it is told and sets no bound: `inflate_reserving`).

/// `data` as a zlib stream of stored blocks (no compression; any zlib reader reads it).
pub fn pack_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 65535 * 5 + 11);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut chunks = data.chunks(65535).peekable();
    if chunks.peek().is_none() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    while let Some(chunk) = chunks.next() {
        out.push(chunks.peek().is_none() as u8);
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Why a stream could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InflateError(pub &'static str);

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    bit: u32,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0, bit: 0, count: 0 }
    }

    fn need(&mut self, n: u32) -> Result<(), InflateError> {
        while self.count < n {
            let byte = *self.data.get(self.at).ok_or(InflateError("truncated stream"))?;
            self.at += 1;
            self.bit |= (byte as u32) << self.count;
            self.count += 8;
        }
        Ok(())
    }

    fn take(&mut self, n: u32) -> Result<u32, InflateError> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let value = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.count -= n;
        Ok(value)
    }

    fn align(&mut self) {
        let drop = self.count % 8;
        self.bit >>= drop;
        self.count -= drop;
    }
}

/// A canonical Huffman code: counts per length and the symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self, InflateError> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for i in 1..16 {
            offsets[i] = offsets[i - 1] + counts[i - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offsets[l as usize] as usize] = symbol as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16, InflateError> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= bits.take(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(InflateError("invalid Huffman code"))
    }
}

const LENGTH_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193,
    12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Decodes a raw DEFLATE stream of at most `limit` bytes (Err past it: a stream of 194 KB inflated 200 MB before it was
/// refused, audit of 2026-11-25 M11); at most 64 MiB reserved up front, whatever the limit.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    inflate_reserving(data, limit.min(64 << 20), limit)
}

/// `inflate`, with `reserve` bytes reserved up front.
pub fn inflate_reserving(data: &[u8], reserve: usize, limit: usize) -> Result<Vec<u8>, InflateError> {
    let mut out = Vec::with_capacity(reserve);
    let mut bits = Bits::new(data);
    loop {
        let last = bits.take(1)?;
        match bits.take(2)? {
            0 => stored_block(&mut bits, data, &mut out, limit)?,
            1 => {
                let (literal, distance) = fixed_codes()?;
                block(&mut bits, &mut out, &literal, &distance, limit)?;
            }
            2 => {
                let (literal, distance) = dynamic_codes(&mut bits)?;
                block(&mut bits, &mut out, &literal, &distance, limit)?;
            }
            _ => return Err(InflateError("invalid block type")),
        }
        if last == 1 {
            return Ok(out);
        }
    }
}

/// A stored block (RFC 1951 section 3.2.4): its length and the length's complement, then its bytes, appended to `out`.
fn stored_block(bits: &mut Bits, data: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<(), InflateError> {
    bits.align();
    let len = bits.take(16)? as usize;
    let nlen = bits.take(16)? as usize;
    if len != !nlen & 0xFFFF {
        return Err(InflateError("stored block length mismatch"));
    }
    // The bit buffer is empty after aligning and two 16-bit reads.
    let start = bits.at;
    let end = start.checked_add(len).filter(|&e| e <= data.len()).ok_or(InflateError("truncated stored block"))?;
    if out.len() + len > limit {
        return Err(InflateError("more than its size"));
    }
    out.extend_from_slice(&data[start..end]);
    bits.at = end;
    Ok(())
}

/// The fixed Huffman codes (RFC 1951 section 3.2.6): literal/length and distance.
fn fixed_codes() -> Result<(Huffman, Huffman), InflateError> {
    let mut lengths = [0u8; 288];
    lengths[..144].fill(8);
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    lengths[280..].fill(8);
    let literal = Huffman::new(&lengths)?;
    let distance = Huffman::new(&[5u8; 30])?;
    Ok((literal, distance))
}

/// A dynamic block's Huffman codes (RFC 1951 section 3.2.7): the code length code, then the literal/length and
/// distance code lengths it codes, with their repeats.
fn dynamic_codes(bits: &mut Bits) -> Result<(Huffman, Huffman), InflateError> {
    let hlit = bits.take(5)? as usize + 257;
    let hdist = bits.take(5)? as usize + 1;
    let hclen = bits.take(4)? as usize + 4;
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut code_lengths = [0u8; 19];
    for &i in ORDER.iter().take(hclen) {
        code_lengths[i] = bits.take(3)? as u8;
    }
    let codes = Huffman::new(&code_lengths)?;
    let mut lengths = vec![0u8; hlit + hdist];
    let mut i = 0;
    while i < hlit + hdist {
        let symbol = codes.decode(bits)?;
        match symbol {
            0..=15 => {
                lengths[i] = symbol as u8;
                i += 1;
            }
            16 => {
                let previous = *lengths.get(i.wrapping_sub(1)).ok_or(InflateError("repeat with no length"))?;
                for _ in 0..3 + bits.take(2)? {
                    *lengths.get_mut(i).ok_or(InflateError("too many lengths"))? = previous;
                    i += 1;
                }
            }
            17 | 18 => {
                let n = if symbol == 17 { 3 + bits.take(3)? } else { 11 + bits.take(7)? };
                for _ in 0..n {
                    *lengths.get_mut(i).ok_or(InflateError("too many lengths"))? = 0;
                    i += 1;
                }
            }
            _ => return Err(InflateError("invalid code length symbol")),
        }
    }
    let literal = Huffman::new(&lengths[..hlit])?;
    let distance = Huffman::new(&lengths[hlit..])?;
    Ok((literal, distance))
}

fn block(bits: &mut Bits, out: &mut Vec<u8>, literal: &Huffman, distance: &Huffman, limit: usize) -> Result<(), InflateError> {
    loop {
        let symbol = literal.decode(bits)?;
        match symbol {
            0..=255 if out.len() >= limit => return Err(InflateError("more than its size")),
            0..=255 => out.push(symbol as u8),
            256 => return Ok(()),
            257..=285 => back_reference(bits, out, (symbol - 257) as usize, distance, limit)?,
            _ => return Err(InflateError("invalid literal/length symbol")),
        }
    }
}

/// A length/distance pair (RFC 1951 section 3.2.5), length code `i` already read: its extra bits, its distance, then
/// the bytes it repeats appended to `out`.
fn back_reference(bits: &mut Bits, out: &mut Vec<u8>, i: usize, distance: &Huffman, limit: usize) -> Result<(), InflateError> {
    let len = LENGTH_BASE[i] as usize + bits.take(LENGTH_EXTRA[i] as u32)? as usize;
    let d = distance.decode(bits)? as usize;
    if d >= 30 {
        return Err(InflateError("invalid distance symbol"));
    }
    let dist = DIST_BASE[d] as usize + bits.take(DIST_EXTRA[d] as u32)? as usize;
    if dist > out.len() {
        return Err(InflateError("distance before the start"));
    }
    if out.len() + len > limit {
        return Err(InflateError("more than its size"));
    }
    let start = out.len() - dist;
    if dist >= len {
        out.extend_from_within(start..start + len);
    } else {
        for k in 0..len {
            let byte = out[start + k];
            out.push(byte);
        }
    }
    Ok(())
}

/// Decodes a zlib stream (a 2-byte header, DEFLATE, an Adler-32 that is checked) of at most `limit` bytes (`inflate`).
pub fn zlib(data: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    zlib_reserving(data, limit.min(64 << 20), limit)
}

/// `zlib`, with `reserve` bytes reserved up front (`inflate_reserving`).
pub fn zlib_reserving(data: &[u8], reserve: usize, limit: usize) -> Result<Vec<u8>, InflateError> {
    if data.len() < 6 {
        return Err(InflateError("truncated zlib stream"));
    }
    let (cmf, flg) = (data[0], data[1]);
    if cmf & 0x0F != 8 || ((cmf as u16) << 8 | flg as u16) % 31 != 0 || flg & 0x20 != 0 {
        return Err(InflateError("not a zlib stream"));
    }
    let out = inflate_reserving(&data[2..], reserve, limit)?;
    let expected = u32::from_be_bytes(data[data.len() - 4..].try_into().unwrap());
    if adler32(&out) != expected {
        return Err(InflateError("Adler-32 mismatch"));
    }
    Ok(out)
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_and_fixed_blocks() {
        // zlib of "hello hello hello" with fixed Huffman codes (zlib at level 9).
        let packed = [0x78, 0xDA, 0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x00, 0x3A, 0x2E, 0x06, 0x7D];
        assert_eq!(zlib(&packed, 64).unwrap(), b"hello hello hello");
        // A stored block.
        let stored = [0x78, 0x01, 0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c', 0x02, 0x4D, 0x01, 0x27];
        assert_eq!(zlib(&stored, 3).unwrap(), b"abc");
        // No more than its limit (audit of 2026-11-25, M11).
        assert!(zlib(&stored, 2).is_err());
    }

    #[test]
    fn stored_round_trip() {
        for data in [&b""[..], b"abc", &vec![7u8; 200_000]] {
            assert_eq!(zlib(&pack_stored(data), data.len()).unwrap(), data);
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(zlib(&[1, 2, 3, 4, 5, 6, 7], 0).is_err());
    }
}
