//! `froglight --diff a b [--diff-out d.bmp]`: two pictures (the engine's BMP captures, PNG screenshots from Edge)
//! compared pixel by pixel over the area they share: how many are identical, within 8 per channel, the mean
//! difference, and a picture of where they differ.

use lilyframe_host::inflate;

pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// RGB, top row first.
    pub rgb: Vec<u8>,
}

fn u16le(d: &[u8], at: usize) -> usize {
    u16::from_le_bytes([d[at], d[at + 1]]) as usize
}
fn u32le(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}
fn u32be(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

pub fn read(path: &str) -> Result<Picture, String> {
    let d = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if d.starts_with(b"BM") {
        bmp(&d).ok_or_else(|| format!("{path}: an unsupported BMP"))
    } else if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(&d).map_err(|e| format!("{path}: {e}"))
    } else {
        Err(format!("{path}: neither BMP nor PNG"))
    }
}

fn bmp(d: &[u8]) -> Option<Picture> {
    let offset = u32le(d, 10) as usize;
    let width = u32le(d, 18) as i32;
    let height = u32le(d, 22) as i32;
    let bpp = u16le(d, 28);
    if bpp != 24 && bpp != 32 {
        return None;
    }
    let (w, h) = (width.unsigned_abs() as usize, height.unsigned_abs() as usize);
    let bytes = bpp / 8;
    let stride = (w * bytes).div_ceil(4) * 4;
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        let row = if height > 0 { h - 1 - y } else { y };
        for x in 0..w {
            let at = offset + row * stride + x * bytes;
            let px = d.get(at..at + 3)?;
            let o = (y * w + x) * 3;
            rgb[o] = px[2];
            rgb[o + 1] = px[1];
            rgb[o + 2] = px[0];
        }
    }
    Some(Picture { width: w, height: h, rgb })
}

fn png(d: &[u8]) -> Result<Picture, String> {
    let mut at = 8;
    let (mut w, mut h, mut depth, mut color, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut data = Vec::new();
    let mut palette = Vec::new();
    while at + 8 <= d.len() {
        let len = u32be(d, at) as usize;
        let kind = &d[at + 4..at + 8];
        let body = d.get(at + 8..at + 8 + len).ok_or("truncated chunk")?;
        match kind {
            b"IHDR" => {
                w = u32be(body, 0) as usize;
                h = u32be(body, 4) as usize;
                depth = body[8];
                color = body[9];
                interlace = body[12];
            }
            b"PLTE" => palette = body.to_vec(),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    if depth != 8 || interlace != 0 {
        return Err(format!("PNG depth {depth}, interlace {interlace} not read"));
    }
    let channels = match color {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(format!("PNG colour type {color} not read")),
    };
    let raw = inflate::zlib(&data, (w * channels + 1) * h).map_err(|e| e.0.to_string())?;
    let stride = w * channels;
    let mut out = vec![0u8; stride * h];
    let mut prev = vec![0u8; stride];
    for y in 0..h {
        let line = raw.get(y * (stride + 1)..(y + 1) * (stride + 1)).ok_or("truncated image data")?;
        let filter = line[0];
        let src = &line[1..];
        let mut cur = vec![0u8; stride];
        for i in 0..stride {
            let a = if i >= channels { cur[i - channels] as i32 } else { 0 };
            let b = prev[i] as i32;
            let c = if i >= channels { prev[i - channels] as i32 } else { 0 };
            let x = src[i] as i32;
            cur[i] = match filter {
                0 => x,
                1 => x + a,
                2 => x + b,
                3 => x + (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    x + if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => return Err("bad PNG filter".into()),
            } as u8;
        }
        out[y * stride..(y + 1) * stride].copy_from_slice(&cur);
        prev = cur;
    }
    let mut rgb = vec![0u8; w * h * 3];
    for p in 0..w * h {
        let s = &out[p * channels..(p + 1) * channels];
        let (r, g, b) = match color {
            0 | 4 => (s[0], s[0], s[0]),
            3 => {
                let i = s[0] as usize * 3;
                (
                    palette.get(i).copied().unwrap_or(0),
                    palette.get(i + 1).copied().unwrap_or(0),
                    palette.get(i + 2).copied().unwrap_or(0),
                )
            }
            _ => (s[0], s[1], s[2]),
        };
        rgb[p * 3] = r;
        rgb[p * 3 + 1] = g;
        rgb[p * 3 + 2] = b;
    }
    Ok(Picture { width: w, height: h, rgb })
}

pub fn write_bmp(path: &str, p: &Picture) -> std::io::Result<()> {
    let stride = (p.width * 3).div_ceil(4) * 4;
    let size = 54 + stride * p.height;
    let mut d = Vec::with_capacity(size);
    d.extend_from_slice(b"BM");
    d.extend_from_slice(&(size as u32).to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&54u32.to_le_bytes());
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(p.width as i32).to_le_bytes());
    d.extend_from_slice(&(p.height as i32).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&24u16.to_le_bytes());
    d.extend_from_slice(&[0u8; 24]);
    for y in (0..p.height).rev() {
        for x in 0..p.width {
            let o = (y * p.width + x) * 3;
            d.extend_from_slice(&[p.rgb[o + 2], p.rgb[o + 1], p.rgb[o]]);
        }
        d.resize(d.len() + stride - p.width * 3, 0);
    }
    std::fs::write(path, d)
}

/// Compares two pictures over their common area (optionally a band of rows); prints and returns the identical share.
pub fn compare(a: &str, b: &str, out: Option<&str>, rows: Option<(usize, usize)>) -> Result<f64, String> {
    let (pa, pb) = (read(a)?, read(b)?);
    let w = pa.width.min(pb.width);
    let h = pa.height.min(pb.height);
    let (y0, y1) = rows.map(|(s, e)| (s.min(h), e.min(h))).unwrap_or((0, h));
    let (mut same, mut near, mut total, mut sum) = (0usize, 0usize, 0usize, 0u64);
    let mut picture = Picture { width: w, height: h, rgb: vec![0; w * h * 3] };
    for y in y0..y1 {
        for x in 0..w {
            let (oa, ob) = ((y * pa.width + x) * 3, (y * pb.width + x) * 3);
            let d: Vec<i32> = (0..3).map(|k| (pa.rgb[oa + k] as i32 - pb.rgb[ob + k] as i32).abs()).collect();
            let m = *d.iter().max().unwrap();
            total += 1;
            sum += d.iter().sum::<i32>() as u64;
            if m == 0 {
                same += 1;
            }
            if m <= 8 {
                near += 1;
            }
            let o = (y * w + x) * 3;
            let grey = (pa.rgb[oa] as u32 + pa.rgb[oa + 1] as u32 + pa.rgb[oa + 2] as u32) / 3 / 4 + 160;
            if m == 0 {
                picture.rgb[o..o + 3].fill(grey as u8);
            } else {
                picture.rgb[o..o + 3].copy_from_slice(&[255, (255 - (m * 2).min(255)) as u8, 0]);
            }
        }
    }
    let share = if total > 0 { same as f64 / total as f64 } else { 0.0 };
    println!(
        "diff {a} | {b}: {w}x{} compared, identical {:.2} %, within 8 {:.2} %, mean |d| {:.3}",
        y1 - y0,
        share * 100.0,
        near as f64 / total.max(1) as f64 * 100.0,
        sum as f64 / (total.max(1) * 3) as f64
    );
    if let Some(out) = out {
        write_bmp(out, &picture).map_err(|e| e.to_string())?;
    }
    Ok(share)
}
