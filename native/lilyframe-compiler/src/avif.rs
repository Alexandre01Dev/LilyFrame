//! What an AVIF says of itself in its boxes (ISO/IEC 14496-12, AV1 Image File Format), without decoding it: whether a file
//! is one, and its size, which a page is laid out with before its picture is drawn.

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Whether a file's first box says it is an AVIF (its major brand or one of the compatible ones: `avif`, or `avis` for
/// a sequence, whose cover picture is shown), as libavif's peek at a file's type tells it. An HEIC, whose box is made
/// the same way, names neither.
pub fn named(d: &[u8]) -> bool {
    if d.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let Some(end) = be32(d, 0).map(|n| n as usize).filter(|n| (16..=1024).contains(n) && n % 4 == 0 && *n <= d.len()) else { return false };
    // (Bytes 12 to 15 are the major brand's version.)
    d[8..end].chunks_exact(4).enumerate().any(|(i, brand)| i != 1 && matches!(brand, b"avif" | b"avis"))
}

/// The boxes of an ISO media file between `from` and `to`: each one's name with where its content starts and ends. A
/// box that says a length past its container, or none, ends the walk.
fn iso_boxes(d: &[u8], from: usize, to: usize) -> impl Iterator<Item = (&[u8], usize, usize)> {
    let to = to.min(d.len());
    let mut at = from;
    std::iter::from_fn(move || {
        let length = be32(d, at)? as usize;
        let name = d.get(at + 4..at + 8)?;
        let (head, end) = match length {
            0 => (8, to),
            // (A length of 64 bits: a picture's own boxes have none; its pixels', which come last, may.)
            1 => (16, at.checked_add(usize::try_from((u64::from(be32(d, at + 8)?) << 32) | u64::from(be32(d, at + 12)?)).ok()?)?),
            _ => (8, at.checked_add(length)?),
        };
        if end > to || end < at + head {
            return None;
        }
        let found = (name, at + head, end);
        at = end;
        Some(found)
    })
}

/// An AVIF's size: the `ispe` property of its primary item, among those its `ipma` box gives that item.
pub fn size(d: &[u8]) -> Option<(u32, u32)> {
    let inside = |from, to, name: &[u8; 4]| iso_boxes(d, from, to).find(|b| b.0 == name).map(|b| (b.1, b.2));
    let (meta, meta_end) = inside(0, d.len(), b"meta")?;
    // (`meta` and the boxes read in it are "full": four bytes of version and flags first.)
    let (pitm, _) = inside(meta + 4, meta_end, b"pitm")?;
    let primary = if d.get(pitm)? == &0 { be16(d, pitm + 4)? } else { be32(d, pitm + 4)? };
    let (iprp, iprp_end) = inside(meta + 4, meta_end, b"iprp")?;
    let (ipco, ipco_end) = inside(iprp, iprp_end, b"ipco")?;
    let (ipma, ipma_end) = inside(iprp, iprp_end, b"ipma")?;
    let (wide_items, wide_properties) = (d.get(ipma)? != &0, d.get(ipma + 3)? & 1 != 0);
    let mut at = ipma + 8;
    for _ in 0..be32(d, ipma + 4)? {
        let item = if wide_items { be32(d, at)? } else { be16(d, at)? };
        at += if wide_items { 4 } else { 2 };
        let count = usize::from(*d.get(at)?);
        at += 1;
        let step = if wide_properties { 2 } else { 1 };
        if at + count * step > ipma_end {
            return None;
        }
        if item == primary {
            for k in 0..count {
                // The property's place in `ipco`, from 1, its first bit saying whether it must be understood.
                let place = if wide_properties { be16(d, at + 2 * k)? & 0x7FFF } else { u32::from(d[at + k] & 0x7F) };
                if place > 0
                    && let Some((name, from, _)) = iso_boxes(d, ipco, ipco_end).nth(place as usize - 1)
                    && name == b"ispe"
                {
                    return Some((be32(d, from + 4)?, be32(d, from + 8)?));
                }
            }
            return None;
        }
        at += count * step;
    }
    None
}
