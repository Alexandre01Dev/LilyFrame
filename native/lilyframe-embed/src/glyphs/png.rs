//! A PNG picture of a font's glyph, for the systems whose decoder is not there (`lilyframe_host::decode` has none on
//! Linux): not interlaced, and no larger than such pictures are.

use lilyframe_host::inflate;

use super::sfnt::u32_at;

/// The longest side of a glyph's picture (the system's emoji have 160 pixels), and the most bytes of it packed: DEFLATE
/// makes at most 1032 bytes of one, so this bounds what a picture made to fill the memory takes for a moment.
pub const MOST_SIDE: u32 = 1024;
const MOST_PACKED: usize = 1 << 17;

/// Its width, its height and its straight RGBA.
pub fn decode(d: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut chunks = d.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut head, mut palette, mut clear, mut packed) = (None, &[][..], &[][..], Vec::new());
    while let (Some(length), Some(name)) = (u32_at(chunks, 0), chunks.get(4..8)) {
        let end = usize::try_from(length).ok()?.checked_add(8)?;
        let Some(body) = chunks.get(8..end) else { break };
        match name {
            b"IHDR" => head = body.get(..13),
            b"PLTE" => palette = body,
            b"tRNS" => clear = body,
            b"IDAT" if packed.len() + body.len() <= MOST_PACKED => packed.extend_from_slice(body),
            b"IDAT" => return None,
            b"IEND" => break,
            _ => {}
        }
        chunks = chunks.get(end + 4..).unwrap_or(&[]);
    }
    let head = head?;
    let (width, height, depth, kind) = (u32_at(head, 0)?, u32_at(head, 4)?, head[8], head[9]);
    if width == 0 || height == 0 || width > MOST_SIDE || height > MOST_SIDE || head[12] != 0 {
        return None;
    }
    let channels = match (kind, depth) {
        (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
        (2, 8 | 16) => 3,
        (4, 8 | 16) => 2,
        (6, 8 | 16) => 4,
        _ => return None,
    };
    let (w, h, depth) = (width as usize, height as usize, usize::from(depth));
    let (row, back) = ((w * channels * depth).div_ceil(8), (channels * depth).div_ceil(8));
    let mut bytes = inflate::zlib(&packed, (row + 1) * h).ok()?;
    let mut out = Vec::with_capacity(w * h * 4);
    let mut above = vec![0u8; row];
    for line in bytes.get_mut(..(row + 1) * h)?.chunks_exact_mut(row + 1) {
        let (filter, line) = line.split_first_mut()?;
        for i in 0..row {
            let left = if i >= back { line[i - back] } else { 0 };
            let (up, corner) = (above[i], if i >= back { above[i - back] } else { 0 });
            let guess = match *filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => left.midpoint(up),
                4 => paeth(left, up, corner),
                _ => return None,
            };
            line[i] = line[i].wrapping_add(guess);
        }
        above.copy_from_slice(line);
        // A sample as it is written, and as 8 bits.
        let raw = |x: usize, channel: usize| -> u8 {
            let bit = (x * channels + channel) * depth;
            if depth >= 8 { line[bit / 8] } else { line[bit / 8] >> (8 - depth - bit % 8) & ((1 << depth) - 1) }
        };
        let gray = |x: usize| if depth < 8 { raw(x, 0) * (255 / ((1 << depth) - 1)) } else { raw(x, 0) };
        // (tRNS of a picture without a palette: the one grey or colour that is clear, in 16 bits.)
        let is_clear = |x: usize| {
            clear.len() >= 2 * channels
                && (0..channels)
                    .all(|c| clear[2 * c + 1] == if depth == 16 { line[2 * (x * channels + c) + 1] } else { raw(x, c) })
                && (depth < 16 || (0..channels).all(|c| clear[2 * c] == raw(x, c)))
        };
        for x in 0..w {
            out.extend_from_slice(&match kind {
                0 => [gray(x), gray(x), gray(x), if is_clear(x) { 0 } else { 255 }],
                2 => [raw(x, 0), raw(x, 1), raw(x, 2), if is_clear(x) { 0 } else { 255 }],
                3 => {
                    let at = usize::from(raw(x, 0));
                    let &[r, g, b] = palette.get(3 * at..3 * at + 3).unwrap_or(&[0; 3]) else { return None };
                    [r, g, b, clear.get(at).copied().unwrap_or(255)]
                }
                4 => [raw(x, 0), raw(x, 0), raw(x, 0), raw(x, 1)],
                _ => [raw(x, 0), raw(x, 1), raw(x, 2), raw(x, 3)],
            });
        }
    }
    Some((width, height, out))
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let (a, b, c) = (i16::from(left), i16::from(up), i16::from(corner));
    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        corner
    }
}
