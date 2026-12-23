//! The EXIF orientation of a picture (which way it was held), read where Chromium reads one: a JPEG's first Exif segment
//! before its scan (Blink's JPEGImageDecoder), a PNG's eXIf chunk before its pixels (Skia's PNG codec). A WebP's, a GIF's,
//! a BMP's and an icon's: none. The compiler swaps a picture's natural sides by it, the host turns its pixels
//! (lilyframe-host's `decode`, which has this file by its path).

/// How much of a file's beginning is read for it, whoever reads it: its size and its pixels are then turned alike.
const HEAD: usize = 32 * 1024;

/// The orientation an image's bytes say, 1 to 8; 1 for none, and for one written wrongly.
pub fn orientation(data: &[u8]) -> u8 {
    let data = &data[..data.len().min(HEAD)];
    let tiff = if data.starts_with(&[0xFF, 0xD8]) {
        jpeg_exif(data)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        png_exif(data)
    } else {
        None
    };
    tiff.and_then(tiff_orientation).unwrap_or(1)
}

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn jpeg_exif(d: &[u8]) -> Option<&[u8]> {
    let mut i = 2;
    while *d.get(i)? == 0xFF {
        let marker = *d.get(i + 1)?;
        match marker {
            0xFF => i += 1,
            // Markers without a length.
            0x01 | 0xD0..=0xD7 => i += 2,
            0xDA | 0xD9 => return None,
            _ => {
                let length = be16(d, i + 2)? as usize;
                if length < 2 {
                    return None;
                }
                if marker == 0xE1
                    // (A long one, its thumbnail in it, may go past the beginning read.)
                    && let Some(tiff) = d.get(i + 4..(i + 2 + length).min(d.len()))?.strip_prefix(b"Exif\0\0")
                {
                    return Some(tiff);
                }
                i += 2 + length;
            }
        }
    }
    None
}

fn png_exif(d: &[u8]) -> Option<&[u8]> {
    let mut i = 8usize;
    loop {
        let length = be32(d, i)? as usize;
        match d.get(i + 4..i + 8)? {
            b"IDAT" | b"IEND" => return None,
            b"eXIf" => {
                let body = d.get(i + 8..(i + 8).checked_add(length)?)?;
                return Some(body.strip_prefix(b"Exif\0\0").unwrap_or(body));
            }
            _ => i = i.checked_add(12)?.checked_add(length)?,
        }
    }
}

/// The Orientation (0x0112) of a TIFF header's first directory: one SHORT, 1 to 8.
fn tiff_orientation(t: &[u8]) -> Option<u8> {
    let big = match t.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let short = |at: usize| be16(t, at).map(|v| if big { v } else { u32::from((v as u16).swap_bytes()) });
    let long = |at: usize| be32(t, at).map(|v| if big { v } else { v.swap_bytes() });
    let directory = long(4)? as usize;
    for k in 0..short(directory)? as usize {
        let entry = directory.checked_add(2 + 12 * k)?;
        if short(entry)? == 0x0112 {
            return (short(entry + 2)? == 3 && long(entry + 4)? == 1).then(|| short(entry + 8)).flatten().filter(|v| (1..=8).contains(v)).map(|v| v as u8);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{HEAD, orientation};

    /// A TIFF header whose first directory says one orientation.
    fn tiff(big: bool, orientation: u16) -> Vec<u8> {
        let (short, long) = if big {
            (u16::to_be_bytes as fn(u16) -> [u8; 2], u32::to_be_bytes as fn(u32) -> [u8; 4])
        } else {
            (u16::to_le_bytes as fn(u16) -> [u8; 2], u32::to_le_bytes as fn(u32) -> [u8; 4])
        };
        let mut t = if big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        t.extend(long(8));
        t.extend(short(1));
        t.extend(short(0x0112));
        t.extend(short(3));
        t.extend(long(1));
        t.extend(short(orientation));
        t.extend([0; 6]);
        t
    }

    #[test]
    fn a_jpeg_s_and_a_png_s_orientation_is_read() {
        let jpeg = |tiff: &[u8]| {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE1];
            b.extend((tiff.len() as u16 + 8).to_be_bytes());
            b.extend(b"Exif\0\0");
            b.extend(tiff);
            b.extend([0xFF, 0xDA]);
            b
        };
        let png = |tiff: &[u8]| {
            let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
            b.extend((tiff.len() as u32).to_be_bytes());
            b.extend(b"eXIf");
            b.extend(tiff);
            b.extend([0; 4]);
            b
        };
        for big in [false, true] {
            for o in 0..=9 {
                let said = if (1..=8).contains(&o) { o as u8 } else { 1 };
                assert_eq!((orientation(&jpeg(&tiff(big, o))), orientation(&png(&tiff(big, o)))), (said, said), "{o} {big}");
            }
        }
        // Cut short anywhere before it, none; and none from past the beginning read, whatever the file's length.
        let whole = jpeg(&tiff(false, 6));
        assert!((0..whole.len() - 8).all(|n| orientation(&whole[..n]) == 1), "cut short");
        let after = |other: usize| {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE2];
            b.extend((other as u16).to_be_bytes());
            b.resize(4 + other, 0);
            b.extend(&whole[2..]);
            b.resize(b.len().max(2 * HEAD), 0);
            orientation(&b)
        };
        assert_eq!((after(HEAD - 100), after(HEAD)), (6, 1));
        assert_eq!(orientation(b""), 1);
    }
}
