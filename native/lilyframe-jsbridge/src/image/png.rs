//! PNG (ISO/IEC 15948) of a canvas's pixels: 8 bits a sample, RGBA (RGB when every pixel is opaque), each row with the
//! filter whose bytes sum smallest (libpng's heuristic), the filtered rows in one zlib stream (deflate.rs) over IDAT
//! chunks of at most 1 MB.

use super::deflate;

fn crc_table() -> &'static [u32; 256] {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, slot) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    })
}

pub fn crc32(parts: &[&[u8]]) -> u32 {
    let t = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for part in parts {
        for &b in *part {
            c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    c ^ 0xFFFF_FFFF
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// One row filtered with `filter` (0..5) into `out`; `prev` is the row above (zeros for the first), `bpp` bytes a pixel.
fn filter_row(filter: u8, row: &[u8], prev: &[u8], bpp: usize, out: &mut Vec<u8>) {
    out.push(filter);
    for i in 0..row.len() {
        let x = row[i];
        let a = if i >= bpp { row[i - bpp] } else { 0 };
        let b = prev[i];
        let c = if i >= bpp { prev[i - bpp] } else { 0 };
        out.push(match filter {
            0 => x,
            1 => x.wrapping_sub(a),
            2 => x.wrapping_sub(b),
            3 => x.wrapping_sub(((a as u16 + b as u16) / 2) as u8),
            _ => x.wrapping_sub(paeth(a, b, c)),
        });
    }
}

/// The PNG of `width` x `height` RGBA pixels (straight alpha, as canvases give them to scripts), `rgba` exactly
/// `width * height * 4` bytes.
pub fn encode(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    debug_assert_eq!(rgba.len(), w * h * 4);
    let opaque = rgba.chunks_exact(4).all(|p| p[3] == 255);
    let bpp = if opaque { 3 } else { 4 };
    let stride = w * bpp;
    let mut filtered = Vec::with_capacity(h * (stride + 1));
    let mut prev = vec![0u8; stride];
    let mut row = vec![0u8; stride];
    let mut trial = Vec::with_capacity(stride + 1);
    let mut best = Vec::with_capacity(stride + 1);
    for y in 0..h {
        let src = &rgba[y * w * 4..(y + 1) * w * 4];
        if opaque {
            for (o, p) in row.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                o.copy_from_slice(&p[..3]);
            }
        } else {
            row.copy_from_slice(src);
        }
        // The filter whose bytes, taken as signed, sum smallest in absolute value.
        let mut best_sum = u64::MAX;
        for f in 0..5u8 {
            trial.clear();
            filter_row(f, &row, &prev, bpp, &mut trial);
            let sum: u64 = trial[1..].iter().map(|&v| (v as i8).unsigned_abs() as u64).sum();
            if sum < best_sum {
                best_sum = sum;
                std::mem::swap(&mut best, &mut trial);
            }
        }
        filtered.extend_from_slice(&best);
        std::mem::swap(&mut prev, &mut row);
    }
    let z = deflate::zlib(&filtered);
    drop(filtered);
    let mut out = Vec::with_capacity(z.len() + 64 + z.len() / (1 << 20) * 12);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // 8 bits a sample; colour type 2 (RGB) or 6 (RGBA); deflate; adaptive filtering; no interlace.
    ihdr.extend_from_slice(&[8, if opaque { 2 } else { 6 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    for part in z.chunks(1 << 20) {
        chunk(&mut out, b"IDAT", part);
    }
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A PNG decoder of its own for the tests (8-bit RGB and RGBA without interlace, what `encode` writes), every CRC
/// checked: the pixels as RGBA.
#[cfg(test)]
pub fn decode(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("no PNG signature".into());
    }
    let mut p = 8;
    let (mut w, mut h, mut bpp) = (0u32, 0u32, 0usize);
    let mut idat = Vec::new();
    let mut ended = false;
    while p + 12 <= png.len() {
        let len = u32::from_be_bytes(png[p..p + 4].try_into().unwrap()) as usize;
        let kind = &png[p + 4..p + 8];
        if p + 12 + len > png.len() {
            return Err("a chunk runs past the end".into());
        }
        let data = &png[p + 8..p + 8 + len];
        let crc = u32::from_be_bytes(png[p + 8 + len..p + 12 + len].try_into().unwrap());
        if crc32(&[kind, data]) != crc {
            return Err(format!("{} has a bad CRC", String::from_utf8_lossy(kind)));
        }
        match kind {
            b"IHDR" => {
                w = u32::from_be_bytes(data[0..4].try_into().unwrap());
                h = u32::from_be_bytes(data[4..8].try_into().unwrap());
                if data[8] != 8 || data[10] != 0 || data[11] != 0 || data[12] != 0 {
                    return Err("an IHDR this decoder does not read".into());
                }
                bpp = match data[9] {
                    2 => 3,
                    6 => 4,
                    _ => return Err("a colour type this decoder does not read".into()),
                };
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => {
                ended = true;
                break;
            }
            _ => {}
        }
        p += 12 + len;
    }
    if !ended || bpp == 0 {
        return Err("no IHDR or no IEND".into());
    }
    let raw = deflate::inflate::unzlib(&idat)?;
    let stride = w as usize * bpp;
    if raw.len() != h as usize * (stride + 1) {
        return Err(format!("{} bytes of rows, {} wanted", raw.len(), h as usize * (stride + 1)));
    }
    let mut prev = vec![0u8; stride];
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h as usize {
        let line = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
        let mut row = line[1..].to_vec();
        for i in 0..stride {
            let a = if i >= bpp { row[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            row[i] = row[i].wrapping_add(match line[0] {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    // (its own Paeth predictor, written from the specification)
                    let p = a as i32 + b as i32 - c as i32;
                    let (pa, pb, pc) = ((p - a as i32).abs(), (p - b as i32).abs(), (p - c as i32).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                f => return Err(format!("filter {f}")),
            });
        }
        for px in row.chunks_exact(bpp) {
            out.extend_from_slice(&px[..3]);
            out.push(if bpp == 4 { px[3] } else { 255 });
        }
        prev = row;
    }
    Ok((w, h, out))
}
