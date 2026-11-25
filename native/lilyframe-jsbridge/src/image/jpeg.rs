//! Baseline JPEG (ITU-T T.81) of a canvas's pixels, for toDataURL and toBlob with 'image/jpeg': JFIF YCbCr with the
//! chroma halved both ways (4:2:0), Annex K's quantization tables scaled by the quality as libjpeg scales them, Annex
//! K's Huffman tables. Alpha is composited onto black first, as HTML asks of a type without alpha.

/// The natural (row-major) index of each coefficient in zigzag order.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42,
    49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const LUMA_Q: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18,
    22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const CHROMA_Q: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91,
    0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a,
    0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53,
    0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79,
    0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
    0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9,
    0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2,
    0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14,
    0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17,
    0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a,
    0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78,
    0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
    0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
    0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2,
    0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// A Huffman table's (code, length) by symbol, from its counts by length and its symbols (T.81 Annex C).
fn codes(bits: &[u8; 16], values: &[u8]) -> [(u16, u8); 256] {
    let mut out = [(0u16, 0u8); 256];
    let (mut code, mut k) = (0u16, 0usize);
    for (i, &n) in bits.iter().enumerate() {
        for _ in 0..n {
            out[values[k] as usize] = (code, i as u8 + 1);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

/// A quantization table for `quality` (1..=100), in natural order, as libjpeg's jpeg_quality_scaling does.
fn quantization(base: &[u16; 64], quality: u32) -> [u16; 64] {
    let q = quality.clamp(1, 100);
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [0u16; 64];
    for (o, &b) in out.iter_mut().zip(base) {
        *o = ((b as u32 * scale + 50) / 100).clamp(1, 255) as u16;
    }
    out
}

struct Writer {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Writer {
    fn put(&mut self, code: u32, len: u32) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | (code & ((1 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            let b = (self.acc >> (self.n - 8)) as u8;
            self.out.push(b);
            // A 0xFF in the entropy-coded data is followed by a 0x00 (it is not a marker).
            if b == 0xFF {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.acc &= (1 << self.n) - 1;
    }

    /// The last byte filled with 1 bits.
    fn flush(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
        }
    }

    fn marker(&mut self, m: u8, data: &[u8]) {
        self.out.extend_from_slice(&[0xFF, m]);
        self.out.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
        self.out.extend_from_slice(data);
    }
}

/// The DCT basis, C(u)/2 * cos((2x+1)u pi/16), by [u][x].
fn basis() -> &'static [[f32; 8]; 8] {
    static B: std::sync::OnceLock<[[f32; 8]; 8]> = std::sync::OnceLock::new();
    B.get_or_init(|| {
        let mut b = [[0f32; 8]; 8];
        for (u, row) in b.iter_mut().enumerate() {
            let c = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            for (x, v) in row.iter_mut().enumerate() {
                *v = (c / 2.0 * (((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI) / 16.0).cos()) as f32;
            }
        }
        b
    })
}

/// A block's quantized coefficients in zigzag order, from its 64 samples (level-shifted, row-major).
fn transform(samples: &[f32; 64], q: &[u16; 64]) -> [i32; 64] {
    let b = basis();
    // Rows, then columns.
    let mut rows = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0f32;
            for x in 0..8 {
                s += b[u][x] * samples[y * 8 + x];
            }
            rows[y * 8 + u] = s;
        }
    }
    let mut out = [0i32; 64];
    for (k, &natural) in ZIGZAG.iter().enumerate() {
        let (v, u) = (natural / 8, natural % 8);
        let mut s = 0f32;
        for y in 0..8 {
            s += b[v][y] * rows[y * 8 + u];
        }
        out[k] = (s / q[natural] as f32).round() as i32;
    }
    out
}

/// The number of bits of |v| (its category), and the bits T.81 sends for it.
fn category(v: i32) -> (u32, u32) {
    let a = v.unsigned_abs();
    let size = 32 - a.leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 & ((1u32 << size) - 1) } else { v as u32 };
    (size, bits)
}

struct Tables {
    dc: [(u16, u8); 256],
    ac: [(u16, u8); 256],
}

fn encode_block(w: &mut Writer, coefficients: &[i32; 64], previous_dc: &mut i32, t: &Tables) {
    let diff = coefficients[0] - *previous_dc;
    *previous_dc = coefficients[0];
    let (size, bits) = category(diff);
    let (code, len) = t.dc[size as usize];
    w.put(code as u32, len as u32);
    w.put(bits, size);
    let mut run = 0;
    for &c in &coefficients[1..] {
        if c == 0 {
            run += 1;
            continue;
        }
        while run >= 16 {
            let (code, len) = t.ac[0xF0];
            w.put(code as u32, len as u32);
            run -= 16;
        }
        let (size, bits) = category(c);
        let (code, len) = t.ac[(run << 4 | size) as usize];
        w.put(code as u32, len as u32);
        w.put(bits, size);
        run = 0;
    }
    if run > 0 {
        let (code, len) = t.ac[0x00];
        w.put(code as u32, len as u32);
    }
}

/// The JPEG of `width` x `height` RGBA pixels (straight alpha; at most 65535 each way), `quality` 1..=100.
pub fn encode(rgba: &[u8], width: u32, height: u32, quality: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    debug_assert!(w > 0 && h > 0 && w <= 65535 && h <= 65535 && rgba.len() == w * h * 4);
    let ql = quantization(&LUMA_Q, quality);
    let qc = quantization(&CHROMA_Q, quality);
    let luma = Tables { dc: codes(&DC_LUMA_BITS, &DC_VALUES), ac: codes(&AC_LUMA_BITS, &AC_LUMA_VALUES) };
    let chroma = Tables { dc: codes(&DC_CHROMA_BITS, &DC_VALUES), ac: codes(&AC_CHROMA_BITS, &AC_CHROMA_VALUES) };
    let mut out = Writer { out: Vec::with_capacity(w * h / 4 + 1024), acc: 0, n: 0 };
    out.out.extend_from_slice(&[0xFF, 0xD8]);
    out.marker(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    for (id, q) in [(0u8, &ql), (1u8, &qc)] {
        let mut d = vec![id];
        d.extend(ZIGZAG.iter().map(|&n| q[n] as u8));
        out.marker(0xDB, &d);
    }
    let mut sof = vec![8u8];
    sof.extend_from_slice(&(height as u16).to_be_bytes());
    sof.extend_from_slice(&(width as u16).to_be_bytes());
    sof.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    out.marker(0xC0, &sof);
    for (class_id, bits, values) in [
        (0x00u8, &DC_LUMA_BITS, &DC_VALUES[..]),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VALUES[..]),
        (0x01, &DC_CHROMA_BITS, &DC_VALUES[..]),
        (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALUES[..]),
    ] {
        let mut d = vec![class_id];
        d.extend_from_slice(bits);
        d.extend_from_slice(values);
        out.marker(0xC4, &d);
    }
    out.marker(0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    // The image in YCbCr, alpha composited onto black, edges repeated to fill the last MCUs.
    let pixel = |x: usize, y: usize| -> (f32, f32, f32) {
        let i = (y.min(h - 1) * w + x.min(w - 1)) * 4;
        let a = rgba[i + 3] as f32 / 255.0;
        let (r, g, b) = (rgba[i] as f32 * a, rgba[i + 1] as f32 * a, rgba[i + 2] as f32 * a);
        (
            0.299 * r + 0.587 * g + 0.114 * b,
            -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0,
            0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0,
        )
    };
    let (mut dc_y, mut dc_cb, mut dc_cr) = (0i32, 0i32, 0i32);
    let mut ys = [[0f32; 64]; 4];
    let (mut cb, mut cr) = ([0f32; 64], [0f32; 64]);
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            for b in ys.iter_mut() {
                b.fill(0.0);
            }
            cb.fill(0.0);
            cr.fill(0.0);
            for dy in 0..16 {
                for dx in 0..16 {
                    let (yv, cbv, crv) = pixel(mx + dx, my + dy);
                    ys[(dy / 8) * 2 + dx / 8][(dy % 8) * 8 + dx % 8] = yv - 128.0;
                    let k = (dy / 2) * 8 + dx / 2;
                    cb[k] += (cbv - 128.0) / 4.0;
                    cr[k] += (crv - 128.0) / 4.0;
                }
            }
            for b in &ys {
                encode_block(&mut out, &transform(b, &ql), &mut dc_y, &luma);
            }
            encode_block(&mut out, &transform(&cb, &qc), &mut dc_cb, &chroma);
            encode_block(&mut out, &transform(&cr, &qc), &mut dc_cr, &chroma);
        }
    }
    out.flush();
    out.out.extend_from_slice(&[0xFF, 0xD9]);
    out.out
}

/// A baseline JPEG decoder of its own for the tests (what `encode` writes: 8-bit, Huffman tables and sampling read
/// from the file): the pixels as RGB.
#[cfg(test)]
pub fn decode(jpeg: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    struct Huff {
        lookup: std::collections::HashMap<(u8, u16), u8>,
    }
    let mut q: [[u16; 64]; 4] = [[0; 64]; 4];
    let mut huff: std::collections::HashMap<u8, Huff> = Default::default();
    let (mut w, mut h) = (0usize, 0usize);
    let mut comps: Vec<(u8, usize, usize, usize)> = Vec::new(); // id, h, v, quant table
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err("no SOI".into());
    }
    let mut p = 2;
    let scan_tables: Vec<(usize, u8, u8)>;
    loop {
        if p + 4 > jpeg.len() || jpeg[p] != 0xFF {
            return Err(format!("no marker at {p}"));
        }
        let m = jpeg[p + 1];
        let len = u16::from_be_bytes([jpeg[p + 2], jpeg[p + 3]]) as usize;
        let d = jpeg.get(p + 4..p + 2 + len).ok_or("a segment runs past the end")?;
        match m {
            0xDB => {
                let mut i = 0;
                while i < d.len() {
                    let id = (d[i] & 15) as usize;
                    for k in 0..64 {
                        q[id][ZIGZAG[k]] = d[i + 1 + k] as u16;
                    }
                    i += 65;
                }
            }
            0xC0 => {
                h = u16::from_be_bytes([d[1], d[2]]) as usize;
                w = u16::from_be_bytes([d[3], d[4]]) as usize;
                for c in 0..d[5] as usize {
                    let s = &d[6 + c * 3..9 + c * 3];
                    comps.push((s[0], (s[1] >> 4) as usize, (s[1] & 15) as usize, s[2] as usize));
                }
            }
            0xC4 => {
                let mut i = 0;
                while i < d.len() {
                    let class_id = d[i];
                    let counts = &d[i + 1..i + 17];
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    let values = &d[i + 17..i + 17 + total];
                    let mut lookup = std::collections::HashMap::new();
                    let (mut code, mut k) = (0u16, 0usize);
                    for (len, &n) in counts.iter().enumerate() {
                        for _ in 0..n {
                            lookup.insert((len as u8 + 1, code), values[k]);
                            code += 1;
                            k += 1;
                        }
                        code <<= 1;
                    }
                    huff.insert(class_id, Huff { lookup });
                    i += 17 + total;
                }
            }
            0xDA => {
                let n = d[0] as usize;
                scan_tables = (0..n).map(|c| (c, d[2 + c * 2] >> 4, d[2 + c * 2] & 15)).collect();
                p += 2 + len;
                break;
            }
            0xD9 => return Err("EOI before SOS".into()),
            _ => {}
        }
        p += 2 + len;
    }
    // The entropy-coded data, unstuffed, up to the next marker.
    let mut data = Vec::new();
    while p + 1 < jpeg.len() {
        if jpeg[p] == 0xFF {
            if jpeg[p + 1] == 0 {
                data.push(0xFF);
                p += 2;
                continue;
            }
            break;
        }
        data.push(jpeg[p]);
        p += 1;
    }
    if jpeg.get(p..p + 2) != Some(&[0xFF, 0xD9][..]) {
        return Err("no EOI after the scan".into());
    }
    struct Reader<'a> {
        data: &'a [u8],
        bit: usize,
    }
    impl Reader<'_> {
        fn read(&mut self, n: u32) -> Result<u32, String> {
            let mut v = 0u32;
            for _ in 0..n {
                let byte = *self.data.get(self.bit / 8).ok_or("the scan ends early")?;
                v = (v << 1) | ((byte >> (7 - self.bit % 8)) & 1) as u32;
                self.bit += 1;
            }
            Ok(v)
        }
        fn symbol(&mut self, table: &Huff) -> Result<u8, String> {
            let mut code = 0u16;
            for len in 1..=16u8 {
                code = (code << 1) | self.read(1)? as u16;
                if let Some(&v) = table.lookup.get(&(len, code)) {
                    return Ok(v);
                }
            }
            Err("no such Huffman code".into())
        }
    }
    let mut reader = Reader { data: &data, bit: 0 };
    let hmax = comps.iter().map(|c| c.1).max().unwrap();
    let vmax = comps.iter().map(|c| c.2).max().unwrap();
    let (mcux, mcuy) = (w.div_ceil(8 * hmax), h.div_ceil(8 * vmax));
    let mut planes: Vec<Vec<f32>> = comps.iter().map(|c| vec![0f32; mcux * c.1 * 8 * mcuy * c.2 * 8]).collect();
    let mut dc = vec![0i32; comps.len()];
    for my in 0..mcuy {
        for mx in 0..mcux {
            for (ci, &(_, ch, cv, qt)) in comps.iter().enumerate() {
                let (_, dct, act) = scan_tables[ci];
                for by in 0..cv {
                    for bx in 0..ch {
                        let mut coef = [0i32; 64];
                        let extend = |v: u32, size: u32| -> i32 {
                            if size == 0 {
                                0
                            } else if v < 1 << (size - 1) {
                                v as i32 - (1 << size) + 1
                            } else {
                                v as i32
                            }
                        };
                        let s = reader.symbol(&huff[&dct])? as u32;
                        let v = reader.read(s)?;
                        dc[ci] += extend(v, s);
                        coef[0] = dc[ci];
                        let mut k = 1;
                        while k < 64 {
                            let rs = reader.symbol(&huff[&(0x10 | act)])?;
                            let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
                            if size == 0 {
                                if run == 15 {
                                    k += 16;
                                    continue;
                                }
                                break;
                            }
                            k += run;
                            let v = reader.read(size)?;
                            coef[ZIGZAG[k.min(63)]] = extend(v, size);
                            k += 1;
                        }
                        // Dequantized, then the inverse DCT straight from its definition.
                        let mut block = [0f32; 64];
                        for y in 0..8 {
                            for x in 0..8 {
                                let mut s = 0f64;
                                for v in 0..8 {
                                    for u in 0..8 {
                                        let (cu, cv) = (if u == 0 { 0.5f64.sqrt() } else { 1.0 }, if v == 0 { 0.5f64.sqrt() } else { 1.0 });
                                        let f = (coef[v * 8 + u] * q[qt][v * 8 + u] as i32) as f64;
                                        s += cu * cv * f
                                            * (((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0).cos()
                                            * (((2 * y + 1) * v) as f64 * std::f64::consts::PI / 16.0).cos();
                                    }
                                }
                                block[y * 8 + x] = (s / 4.0) as f32 + 128.0;
                            }
                        }
                        let pw = mcux * ch * 8;
                        for y in 0..8 {
                            for x in 0..8 {
                                planes[ci][((my * cv + by) * 8 + y) * pw + (mx * ch + bx) * 8 + x] = block[y * 8 + x];
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let sample = |ci: usize| {
                let (_, ch, cv, _) = comps[ci];
                let pw = mcux * ch * 8;
                planes[ci][(y * cv / vmax) * pw + x * ch / hmax]
            };
            let (yy, cb, cr) = (sample(0), sample(1) - 128.0, sample(2) - 128.0);
            for v in [yy + 1.402 * cr, yy - 0.344_136 * cb - 0.714_136 * cr, yy + 1.772 * cb] {
                out.push(v.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    Ok((w, h, out))
}
