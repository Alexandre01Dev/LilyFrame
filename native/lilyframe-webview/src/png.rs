//! A PNG decoder for the pictures a web view sends (Chromium's screencast: 8-bit RGB or RGBA, not interlaced), to
//! straight RGBA, top row first. Deflate (RFC 1951) with a table for the common codes; no checksum is checked (the
//! pictures come from the browser in memory). No dependency.

/// Decodes `png` into `rgba` (resized); its width and height.
pub fn decode(png: &[u8], rgba: &mut Vec<u8>) -> Result<(u32, u32), &'static str> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if png.len() < 8 || png[..8] != SIGNATURE {
        return Err("not a PNG");
    }
    let mut at = 8;
    let (mut width, mut height, mut depth, mut color) = (0u32, 0u32, 0u8, 0u8);
    let mut data = Vec::new();
    while at + 8 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind = &png[at + 4..at + 8];
        let body = png.get(at + 8..at + 8 + length).ok_or("truncated chunk")?;
        match kind {
            b"IHDR" => {
                if length < 13 {
                    return Err("short header");
                }
                width = u32::from_be_bytes(body[0..4].try_into().unwrap());
                height = u32::from_be_bytes(body[4..8].try_into().unwrap());
                depth = body[8];
                color = body[9];
                if body[12] != 0 {
                    return Err("interlaced PNG");
                }
            }
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    let channels: usize = match color {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("palette PNG"),
    };
    let sample = match depth {
        8 => 1,
        16 => 2,
        _ => return Err("bit depth"),
    };
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err("size");
    }
    let (w, h) = (width as usize, height as usize);
    let bpp = channels * sample;
    let stride = w * bpp;
    if data.len() < 2 || (data[0] & 0x0f) != 8 {
        return Err("not zlib");
    }
    let mut raw = Vec::with_capacity((stride + 1) * h);
    inflate(&data[2..], &mut raw)?;
    if raw.len() < (stride + 1) * h {
        return Err("short image data");
    }
    unfilter(&mut raw, stride, h, bpp)?;
    rgba.resize(w * h * 4, 0);
    for y in 0..h {
        let row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let out = &mut rgba[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let px = &row[x * bpp..x * bpp + bpp];
            let s = |i: usize| px[i * sample];
            let (r, g, b, a) = match channels {
                1 => (s(0), s(0), s(0), 255),
                2 => (s(0), s(0), s(0), s(1)),
                3 => (s(0), s(1), s(2), 255),
                _ => (s(0), s(1), s(2), s(3)),
            };
            out[x * 4..x * 4 + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    Ok((width, height))
}

fn unfilter(raw: &mut [u8], stride: usize, height: usize, bpp: usize) -> Result<(), &'static str> {
    for y in 0..height {
        let start = y * (stride + 1);
        let filter = raw[start];
        let (before, rest) = raw.split_at_mut(start + 1);
        let row = &mut rest[..stride];
        let up: &[u8] = if y == 0 { &[] } else { &before[start - stride..start] };
        let above = |i: usize| if y == 0 { 0 } else { up[i] };
        match filter {
            0 => {}
            1 => {
                for i in bpp..stride {
                    row[i] = row[i].wrapping_add(row[i - bpp]);
                }
            }
            2 => {
                if y > 0 {
                    for i in 0..stride {
                        row[i] = row[i].wrapping_add(up[i]);
                    }
                }
            }
            3 => {
                for i in 0..stride {
                    let left = if i >= bpp { row[i - bpp] as u16 } else { 0 };
                    row[i] = row[i].wrapping_add(((left + above(i) as u16) / 2) as u8);
                }
            }
            4 => {
                for i in 0..stride {
                    let a = if i >= bpp { row[i - bpp] as i16 } else { 0 };
                    let b = above(i) as i16;
                    let c = if i >= bpp && y > 0 { up[i - bpp] as i16 } else { 0 };
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    let predictor = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
                    row[i] = row[i].wrapping_add(predictor as u8);
                }
            }
            _ => return Err("unknown filter"),
        }
    }
    Ok(())
}

// ---- Deflate. ----

const FAST: u32 = 10;

struct Huffman {
    /// For the next FAST bits: symbol << 4 | length; 0 for a longer code.
    table: Vec<u16>,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, &'static str> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for l in 1..16 {
            offsets[l] = offsets[l - 1] + counts[l - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        let mut fill = offsets;
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[fill[l as usize] as usize] = s as u16;
                fill[l as usize] += 1;
            }
        }
        let mut table = vec![0u16; 1 << FAST];
        let mut code = 0u32;
        let mut next = [0u32; 16];
        for l in 1..16 {
            code = (code + counts[l - 1] as u32) << 1;
            next[l] = code;
        }
        for (s, &l) in lengths.iter().enumerate() {
            let l = l as u32;
            if l == 0 {
                continue;
            }
            let c = next[l as usize];
            next[l as usize] += 1;
            if l > FAST {
                continue;
            }
            let reversed = c.reverse_bits() >> (32 - l);
            let mut i = reversed;
            while i < (1 << FAST) {
                table[i as usize] = ((s as u16) << 4) | l as u16;
                i += 1 << l;
            }
        }
        Ok(Huffman { table, counts, symbols })
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn refill(&mut self) {
        while self.count <= 56 {
            let byte = if self.at < self.data.len() { self.data[self.at] } else { 0 };
            self.at += 1;
            self.buffer |= (byte as u64) << self.count;
            self.count += 8;
        }
    }

    fn take(&mut self, n: u32) -> Result<u32, &'static str> {
        if n == 0 {
            return Ok(0);
        }
        if self.count < n {
            self.refill();
        }
        let value = (self.buffer & ((1u64 << n) - 1)) as u32;
        self.buffer >>= n;
        self.count -= n;
        if self.at > self.data.len() + 8 {
            return Err("truncated deflate stream");
        }
        Ok(value)
    }

    fn symbol(&mut self, h: &Huffman) -> Result<u16, &'static str> {
        if self.count < 16 {
            self.refill();
            if self.at > self.data.len() + 8 {
                return Err("truncated deflate stream");
            }
        }
        let entry = h.table[(self.buffer & ((1 << FAST) - 1)) as usize];
        if entry != 0 {
            let length = (entry & 15) as u32;
            self.buffer >>= length;
            self.count -= length;
            return Ok(entry >> 4);
        }
        // A longer code, bit by bit (canonical codes, first code of each length).
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= self.take(1)? as i32;
            let count = h.counts[l] as i32;
            if code - count < first {
                return Ok(h.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("bad Huffman code")
    }

    fn align(&mut self) {
        let drop = self.count % 8;
        self.buffer >>= drop;
        self.count -= drop;
    }
}

const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Inflates a raw deflate stream (no zlib header) onto `out`.
pub fn inflate(data: &[u8], out: &mut Vec<u8>) -> Result<(), &'static str> {
    let mut bits = Bits { data, at: 0, buffer: 0, count: 0 };
    let fixed = {
        let mut lengths = [0u8; 288];
        lengths[..144].fill(8);
        lengths[144..256].fill(9);
        lengths[256..280].fill(7);
        lengths[280..].fill(8);
        (Huffman::new(&lengths)?, Huffman::new(&[5u8; 30])?)
    };
    loop {
        let last = bits.take(1)?;
        match bits.take(2)? {
            0 => {
                bits.align();
                let length = bits.take(16)? as usize;
                let complement = bits.take(16)? as usize;
                if length != !complement & 0xffff {
                    return Err("bad stored block");
                }
                for _ in 0..length {
                    out.push(bits.take(8)? as u8);
                }
            }
            1 => block(&mut bits, out, &fixed.0, &fixed.1)?,
            2 => {
                let literals = bits.take(5)? as usize + 257;
                let distances = bits.take(5)? as usize + 1;
                let codes = bits.take(4)? as usize + 4;
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut code_lengths = [0u8; 19];
                for &i in ORDER.iter().take(codes) {
                    code_lengths[i] = bits.take(3)? as u8;
                }
                let code = Huffman::new(&code_lengths)?;
                let mut lengths = vec![0u8; literals + distances];
                let mut i = 0;
                while i < lengths.len() {
                    let symbol = bits.symbol(&code)?;
                    let (value, repeat) = match symbol {
                        0..=15 => (symbol as u8, 1),
                        16 => (*lengths.get(i.wrapping_sub(1)).ok_or("repeat with nothing before")?, 3 + bits.take(2)? as usize),
                        17 => (0, 3 + bits.take(3)? as usize),
                        _ => (0, 11 + bits.take(7)? as usize),
                    };
                    if i + repeat > lengths.len() {
                        return Err("too many code lengths");
                    }
                    lengths[i..i + repeat].fill(value);
                    i += repeat;
                }
                let literal = Huffman::new(&lengths[..literals])?;
                let distance = Huffman::new(&lengths[literals..])?;
                block(&mut bits, out, &literal, &distance)?;
            }
            _ => return Err("bad block type"),
        }
        if last == 1 {
            return Ok(());
        }
    }
}

fn block(bits: &mut Bits, out: &mut Vec<u8>, literal: &Huffman, distance: &Huffman) -> Result<(), &'static str> {
    loop {
        let symbol = bits.symbol(literal)? as usize;
        if symbol < 256 {
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Ok(());
        }
        let s = symbol - 257;
        if s >= 29 {
            return Err("bad length");
        }
        let length = LENGTH_BASE[s] as usize + bits.take(LENGTH_EXTRA[s] as u32)? as usize;
        let d = bits.symbol(distance)? as usize;
        if d >= 30 {
            return Err("bad distance");
        }
        let back = DIST_BASE[d] as usize + bits.take(DIST_EXTRA[d] as u32)? as usize;
        if back > out.len() {
            return Err("distance too far back");
        }
        let start = out.len() - back;
        if back >= length {
            out.extend_from_within(start..start + length);
        } else {
            for i in 0..length {
                let byte = out[start + i];
                out.push(byte);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made by tests/data/make-png.mjs with Node's zlib: 37 x 23 pixels, rows filtered 0 to 4 in turn; one RGBA picture
    // compressed hard (dynamic Huffman blocks), one RGB picture stored (no compression).
    fn pixel(x: u32, y: u32) -> [u8; 4] {
        let n = x.wrapping_mul(2654435761).wrapping_add(y.wrapping_mul(40503)) >> 13;
        [(x * 7) as u8, (y * 11) as u8, (n & 255) as u8, (((x + y) * 5) & 255) as u8]
    }

    #[test]
    fn a_compressed_rgba_picture_decodes_exactly() {
        let mut rgba = Vec::new();
        let (w, h) = decode(include_bytes!("../tests/data/rgba-9.png"), &mut rgba).unwrap();
        assert_eq!((w, h), (37, 23));
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * 4) as usize;
                assert_eq!(rgba[at..at + 4], pixel(x, y), "at {x},{y}");
            }
        }
    }

    #[test]
    fn a_stored_rgb_picture_decodes_exactly() {
        let mut rgba = Vec::new();
        let (w, h) = decode(include_bytes!("../tests/data/rgb-0.png"), &mut rgba).unwrap();
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * 4) as usize;
                let p = pixel(x, y);
                assert_eq!(rgba[at..at + 4], [p[0], p[1], p[2], 255], "at {x},{y}");
            }
        }
    }

    #[test]
    fn long_repeats_and_fixed_codes_inflate() {
        // zlib.deflateRawSync("abc".repeat(1000) + "xyz", { level: 9 }) and level 1 (fixed Huffman codes).
        let expected = "abc".repeat(1000) + "xyz";
        for stream in [&include_bytes!("../tests/data/abc-9.deflate")[..], &include_bytes!("../tests/data/abc-1.deflate")[..]] {
            let mut out = Vec::new();
            inflate(stream, &mut out).unwrap();
            assert_eq!(out, expected.as_bytes());
        }
    }

    #[test]
    fn garbage_is_refused_not_panicked_on() {
        let mut rgba = Vec::new();
        assert!(decode(b"not a png at all", &mut rgba).is_err());
        let mut png = include_bytes!("../tests/data/rgba-9.png").to_vec();
        let middle = png.len() / 2;
        png.truncate(middle);
        assert!(decode(&png, &mut rgba).is_err());
    }
}
