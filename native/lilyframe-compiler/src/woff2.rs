//! WOFF 2.0 fonts (W3C Recommendation) read back to the TrueType or OpenType file they pack, as `woff.rs` does WOFF
//! 1.0: the table directory, the tables' Brotli stream (`brotli.rs`), the transformed `glyf` and `loca` (section 5.1)
//! and `hmtx` (section 5.4) rebuilt, an sfnt with its checksums and `head.checkSumAdjustment`. The C# compiler
//! (`LilyFrame.FrogEngine/Woff2.cs`) makes the same bytes. Font collections (`ttcf`) are not read.

type Result<T> = std::result::Result<T, &'static str>;

/// The tags a table's flags name (section 4.1, Known Table Tags).
const KNOWN_TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"glyf", b"loca", b"prep",
    b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern", b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE",
    b"GDEF", b"GPOS", b"GSUB", b"EBSC", b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt",
    b"avar", b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar", b"gvar", b"hsty", b"just", b"lcar",
    b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat", b"Gloc", b"Feat", b"Sill",
];

const GLYF: u32 = u32::from_be_bytes(*b"glyf");
const LOCA: u32 = u32::from_be_bytes(*b"loca");
const HMTX: u32 = u32::from_be_bytes(*b"hmtx");
const HHEA: u32 = u32::from_be_bytes(*b"hhea");
const HEAD: u32 = u32::from_be_bytes(*b"head");

/// The largest font rebuilt (`woff::MAX_SFNT`).
const MAX_SFNT: usize = crate::woff::MAX_SFNT;

/// Whether `bytes` start as a WOFF 2.0 file does (`wOF2`).
pub fn is_woff2(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..4] == b"wOF2"
}

/// Bytes read in order, every read checked against the end.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.data.len() - self.at < n {
            return Err("a WOFF 2.0 stream read past its end");
        }
        let s = &self.data[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// UIntBase128 (section 4.1): at most five bytes, no leading zero byte, no overflow.
    fn base128(&mut self) -> Result<u32> {
        let mut value: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            if i == 0 && b == 0x80 {
                return Err("a UIntBase128 with a leading zero");
            }
            if value & 0xFE00_0000 != 0 {
                return Err("a UIntBase128 that overflows");
            }
            value = (value << 7) | (b & 0x7F) as u32;
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err("a UIntBase128 longer than five bytes")
    }

    /// 255UInt16 (section 6.1.1).
    fn u255(&mut self) -> Result<u16> {
        Ok(match self.u8()? {
            253 => self.u16()?,
            255 => 253 + self.u8()? as u16,
            254 => 506 + self.u8()? as u16,
            code => code as u16,
        })
    }
}

/// A table of the directory: its tag, whether it is transformed, and where its bytes are in the stream.
struct Entry {
    tag: u32,
    transformed: bool,
    start: usize,
    length: usize,
}

/// The sfnt a WOFF 2.0 file packs: its tables decompressed and rebuilt, each at a four-byte boundary in the directory's
/// order, their records sorted by tag with their checksums, `head.checkSumAdjustment` set. Err for a file that is not a
/// well-formed WOFF 2.0 (or a collection).
pub fn to_sfnt(woff2: &[u8]) -> Result<Vec<u8>> {
    if woff2.len() < 48 || !is_woff2(woff2) {
        return Err("not a WOFF 2.0 file");
    }
    let mut r = Reader::new(woff2);
    r.take(4)?;
    let flavor = r.u32()?;
    if r.u32()? as usize != woff2.len() {
        return Err("its length field is not its size");
    }
    let count = r.u16()? as usize;
    if count == 0 {
        return Err("no tables");
    }
    if r.u16()? != 0 {
        return Err("its reserved field is not zero");
    }
    r.u32()?; // totalSfntSize: not trusted
    let compressed = r.u32()? as usize;
    r.take(24)?; // version, metadata and private data blocks: not read
    if flavor == u32::from_be_bytes(*b"ttcf") {
        return Err("a font collection");
    }
    let mut entries: Vec<Entry> = Vec::with_capacity(count);
    let mut stream_size = 0usize;
    for _ in 0..count {
        let (tag, transformed, length) = read_table_entry(&mut r)?;
        if entries.iter().any(|e| e.tag == tag) {
            return Err("a table twice");
        }
        entries.push(Entry { tag, transformed, start: stream_size, length });
        stream_size += length;
        if stream_size > crate::woff::decoded_limit(woff2.len()) {
            return Err("too big a font");
        }
    }
    let glyf_transformed = entries.iter().any(|e| e.tag == GLYF && e.transformed);
    let loca_transformed = entries.iter().any(|e| e.tag == LOCA && e.transformed);
    if glyf_transformed != loca_transformed {
        return Err("glyf and loca not transformed alike");
    }
    let data = woff2.get(r.at..r.at + compressed).ok_or("its compressed data runs past its end")?;
    let tables = crate::brotli::decompress(data, stream_size)?;
    if tables.len() != stream_size {
        return Err("its tables do not fill their stream");
    }
    let bytes_of = |e: &Entry| &tables[e.start..e.start + e.length];
    // The rebuilt tables, by index in the directory.
    let mut rebuilt: Vec<Option<Vec<u8>>> = (0..count).map(|_| None).collect();
    let mut x_mins: Vec<i16> = Vec::new();
    if let Some(g) = entries.iter().position(|e| e.tag == GLYF && e.transformed) {
        let (glyf, loca, mins) = rebuild_glyf(bytes_of(&entries[g]))?;
        let l = entries.iter().position(|e| e.tag == LOCA).ok_or("a transformed glyf without loca")?;
        rebuilt[g] = Some(glyf);
        rebuilt[l] = Some(loca);
        x_mins = mins;
    }
    if let Some(h) = entries.iter().position(|e| e.tag == HMTX && e.transformed) {
        if !glyf_transformed {
            return Err("a transformed hmtx without a transformed glyf");
        }
        let hhea = entries.iter().find(|e| e.tag == HHEA).map(bytes_of).ok_or("a transformed hmtx without hhea")?;
        if hhea.len() < 36 {
            return Err("too short an hhea");
        }
        let metrics = u16::from_be_bytes([hhea[34], hhea[35]]) as usize;
        rebuilt[h] = Some(rebuild_hmtx(bytes_of(&entries[h]), metrics, &x_mins)?);
    }
    let datas: Vec<&[u8]> = entries.iter().zip(&rebuilt).map(|(e, b)| b.as_deref().unwrap_or_else(|| bytes_of(e))).collect();
    let sfnt = assemble(flavor, &entries.iter().map(|e| e.tag).collect::<Vec<_>>(), &datas);
    if sfnt.len() > crate::woff::decoded_limit(woff2.len()) {
        return Err("too big a font");
    }
    Ok(sfnt)
}

/// One table directory entry (section 5.2): its tag, whether it is transformed, and its length in the stream (the
/// transformed length when it is).
fn read_table_entry(r: &mut Reader) -> Result<(u32, bool, usize)> {
    let flags = r.u8()?;
    let tag = match flags & 0x3F {
        63 => r.u32()?,
        known => u32::from_be_bytes(*KNOWN_TAGS[known as usize]),
    };
    let version = flags >> 6;
    let original = r.base128()? as usize; // a transformed table's length once rebuilt: ours is what we build
    let transformed = match tag {
        GLYF | LOCA => version == 0,
        HMTX => version == 1,
        _ => false,
    };
    if !transformed && !(version == 0 || (version == 3 && (tag == GLYF || tag == LOCA))) {
        return Err("a reserved transform version");
    }
    let length = if transformed { r.base128()? as usize } else { original };
    if tag == LOCA && transformed && length != 0 {
        return Err("a transformed loca with bytes of its own");
    }
    Ok((tag, transformed, length))
}

/// The sfnt of `tags` with `datas`: offset table, records sorted by tag, tables in the given order at four-byte
/// boundaries, checksums (head's with its adjustment zeroed), then `head.checkSumAdjustment`.
fn assemble(flavor: u32, tags: &[u32], datas: &[&[u8]]) -> Vec<u8> {
    let count = tags.len();
    let mut power = 1usize;
    let mut selector = 0u16;
    while power * 2 <= count {
        power *= 2;
        selector += 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&flavor.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&((power * 16) as u16).to_be_bytes());
    out.extend_from_slice(&selector.to_be_bytes());
    out.extend_from_slice(&((count * 16 - power * 16) as u16).to_be_bytes());
    out.resize(12 + 16 * count, 0);
    let mut offsets = vec![0usize; count];
    let mut head_at = None;
    for i in 0..count {
        offsets[i] = out.len();
        out.extend_from_slice(datas[i]);
        out.resize((out.len() + 3) & !3, 0);
        if tags[i] == HEAD && datas[i].len() >= 12 {
            head_at = Some(offsets[i]);
            out[offsets[i] + 8..offsets[i] + 12].fill(0);
        }
    }
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&i| tags[i]);
    for (n, &i) in order.iter().enumerate() {
        let at = 12 + 16 * n;
        let padded = (datas[i].len() + 3) & !3;
        let sum = checksum(&out[offsets[i]..offsets[i] + padded]);
        out[at..at + 4].copy_from_slice(&tags[i].to_be_bytes());
        out[at + 4..at + 8].copy_from_slice(&sum.to_be_bytes());
        out[at + 8..at + 12].copy_from_slice(&(offsets[i] as u32).to_be_bytes());
        out[at + 12..at + 16].copy_from_slice(&(datas[i].len() as u32).to_be_bytes());
    }
    if let Some(at) = head_at {
        let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[at + 8..at + 12].copy_from_slice(&adjustment.to_be_bytes());
    }
    out
}

/// The sum of a table's big-endian 32-bit words (its length a multiple of four).
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, w| {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        sum.wrapping_add(u32::from_be_bytes(b))
    })
}

/// A point's coordinates change and its bytes from its flag (section 5.2, the triplet encoding).
fn triplet(flag: u8, glyphs: &mut Reader) -> Result<(i32, i32)> {
    let with_sign = |f: u8, v: i32| if f & 1 != 0 { v } else { -v };
    let f = flag as i32;
    Ok(if flag < 10 {
        let b0 = glyphs.u8()? as i32;
        (0, with_sign(flag, ((f & 14) << 7) + b0))
    } else if flag < 20 {
        let b0 = glyphs.u8()? as i32;
        (with_sign(flag, (((f - 10) & 14) << 7) + b0), 0)
    } else if flag < 84 {
        let b0 = f - 20;
        let b1 = glyphs.u8()? as i32;
        (with_sign(flag, 1 + (b0 & 0x30) + (b1 >> 4)), with_sign(flag >> 1, 1 + ((b0 & 0x0C) << 2) + (b1 & 0x0F)))
    } else if flag < 120 {
        let b0 = f - 84;
        let (b1, b2) = (glyphs.u8()? as i32, glyphs.u8()? as i32);
        (with_sign(flag, 1 + ((b0 / 12) << 8) + b1), with_sign(flag >> 1, 1 + (((b0 % 12) >> 2) << 8) + b2))
    } else if flag < 124 {
        let (b1, b2, b3) = (glyphs.u8()? as i32, glyphs.u8()? as i32, glyphs.u8()? as i32);
        (with_sign(flag, (b1 << 4) + (b2 >> 4)), with_sign(flag >> 1, ((b2 & 0x0F) << 8) + b3))
    } else {
        let (b1, b2, b3, b4) = (glyphs.u8()? as i32, glyphs.u8()? as i32, glyphs.u8()? as i32, glyphs.u8()? as i32);
        (with_sign(flag, (b1 << 8) + b2), with_sign(flag >> 1, (b3 << 8) + b4))
    })
}

/// A simple glyph's flags and coordinates as TrueType stores them (the reference decoder's encoding: x and y as a
/// byte when they move by less than 256, nothing when they stay, a flag repeated by count).
fn store_points(points: &[(i32, i32, bool)], overlap: bool, out: &mut Vec<u8>) {
    let mut flags: Vec<u8> = Vec::with_capacity(points.len());
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    let (mut last_flag, mut repeat) = (-1i32, 0u8);
    let (mut last_x, mut last_y) = (0i32, 0i32);
    for (i, &(x, y, on_curve)) in points.iter().enumerate() {
        let mut flag = on_curve as u8;
        if overlap && i == 0 {
            flag |= 0x40;
        }
        flag |= store_delta(x - last_x, 0x02, 0x10, &mut xs);
        flag |= store_delta(y - last_y, 0x04, 0x20, &mut ys);
        if flag as i32 == last_flag && repeat != 255 {
            *flags.last_mut().unwrap() |= 0x08;
            repeat += 1;
        } else {
            if repeat != 0 {
                flags.push(repeat);
            }
            flags.push(flag);
            repeat = 0;
        }
        last_flag = flag as i32;
        (last_x, last_y) = (x, y);
    }
    if repeat != 0 {
        flags.push(repeat);
    }
    out.extend_from_slice(&flags);
    out.extend_from_slice(&xs);
    out.extend_from_slice(&ys);
}

/// One coordinate's move stored as TrueType does, its flag bits returned: `same` alone when it stays, `short` (and
/// `same` for a positive move) with one byte when it moves by less than 256, two bytes otherwise.
fn store_delta(d: i32, short: u8, same: u8, out: &mut Vec<u8>) -> u8 {
    if d == 0 {
        same
    } else if d > -256 && d < 256 {
        out.push(d.unsigned_abs() as u8);
        short | if d > 0 { same } else { 0 }
    } else {
        out.extend_from_slice(&(d as i16).to_be_bytes());
        0
    }
}

/// The transformed glyf (section 5.1) rebuilt: glyf, loca (in the index format it names), each glyph's xMin.
fn rebuild_glyf(data: &[u8]) -> Result<(Vec<u8>, Vec<u8>, Vec<i16>)> {
    let mut header = Reader::new(data);
    header.u16()?; // reserved
    let options = header.u16()?;
    let glyphs = header.u16()? as usize;
    let index_format = header.u16()?;
    let mut sizes = [0usize; 7];
    for s in sizes.iter_mut() {
        *s = header.u32()? as usize;
    }
    let mut streams: Vec<Reader> = Vec::with_capacity(7);
    let mut at = header.at;
    for &s in &sizes {
        let end = at.checked_add(s).filter(|&e| e <= data.len()).ok_or("a glyf stream past its end")?;
        streams.push(Reader::new(&data[at..end]));
        at = end;
    }
    let overlap_bitmap = if options & 1 != 0 { data.get(at..at + glyphs.div_ceil(8)).ok_or("no overlap bitmap")? } else { &[][..] };
    let [contours, point_counts, flags, glyph_stream, composites, bboxes, instructions]: [Reader; 7] =
        streams.try_into().map_err(|_| "seven streams")?;
    let mut streams = GlyfStreams { contours, point_counts, flags, glyph_stream, composites, bboxes, instructions };
    let bitmap = streams.bboxes.take(4 * glyphs.div_ceil(32))?;
    let mut glyf = Vec::new();
    let mut loca: Vec<usize> = Vec::with_capacity(glyphs + 1);
    let mut x_mins = vec![0i16; glyphs];
    for i in 0..glyphs {
        loca.push(glyf.len());
        let contour_count = streams.contours.i16()?;
        let has_bbox = bitmap[i >> 3] & (0x80 >> (i & 7)) != 0;
        if contour_count == 0 {
            if has_bbox {
                return Err("an empty glyph with a bounding box");
            }
            continue;
        }
        if contour_count == -1 {
            if !has_bbox {
                return Err("a composite glyph without a bounding box");
            }
            x_mins[i] = streams.composite_glyph(&mut glyf)?;
        } else if contour_count < 0 {
            return Err("a glyph of fewer than -1 contours");
        } else {
            let overlap = options & 1 != 0 && overlap_bitmap[i >> 3] & (0x80 >> (i & 7)) != 0;
            x_mins[i] = streams.simple_glyph(contour_count, has_bbox, overlap, &mut glyf)?;
        }
        glyf.resize((glyf.len() + 3) & !3, 0);
        if glyf.len() > MAX_SFNT {
            return Err("too big a glyf");
        }
    }
    loca.push(glyf.len());
    let loca_bytes = loca_of(&loca, index_format)?;
    Ok((glyf, loca_bytes, x_mins))
}

/// The seven streams of a transformed glyf (section 5.1), each read in step as the glyphs are rebuilt.
struct GlyfStreams<'a> {
    contours: Reader<'a>,
    point_counts: Reader<'a>,
    flags: Reader<'a>,
    glyph_stream: Reader<'a>,
    composites: Reader<'a>,
    bboxes: Reader<'a>,
    instructions: Reader<'a>,
}

impl GlyfStreams<'_> {
    /// A composite glyph appended to `glyf`: its bounding box, its components as stored, its instructions when one of
    /// them says so. Its xMin returned.
    fn composite_glyph(&mut self, glyf: &mut Vec<u8>) -> Result<i16> {
        let bbox = self.bboxes.take(8)?;
        let start = self.composites.at;
        let instructed = skip_components(&mut self.composites)?;
        let component_bytes = &self.composites.data[start..self.composites.at];
        glyf.extend_from_slice(&(-1i16).to_be_bytes());
        glyf.extend_from_slice(bbox);
        glyf.extend_from_slice(component_bytes);
        if instructed {
            let n = self.glyph_stream.u255()?;
            glyf.extend_from_slice(&n.to_be_bytes());
            glyf.extend_from_slice(self.instructions.take(n as usize)?);
        }
        Ok(i16::from_be_bytes([bbox[0], bbox[1]]))
    }

    /// A simple glyph of `contour_count` contours appended to `glyf`: its bounding box (stored, or that of its
    /// points), its contours' ends, its instructions, its flags and coordinates. Its xMin returned.
    fn simple_glyph(&mut self, contour_count: i16, has_bbox: bool, overlap: bool, glyf: &mut Vec<u8>) -> Result<i16> {
        let mut ends = Vec::with_capacity(contour_count as usize);
        let mut total = 0usize;
        for _ in 0..contour_count {
            total += self.point_counts.u255()? as usize;
            if total == 0 || total > 0xFFFF {
                return Err("a contour's points out of range");
            }
            ends.push((total - 1) as u16);
        }
        let mut points = Vec::with_capacity(total);
        let (mut x, mut y) = (0i32, 0i32);
        for _ in 0..total {
            let flag = self.flags.u8()?;
            let (dx, dy) = triplet(flag & 0x7F, &mut self.glyph_stream)?;
            x += dx;
            y += dy;
            points.push((x, y, flag & 0x80 == 0));
        }
        let instruction_count = self.glyph_stream.u255()?;
        let instruction_bytes = self.instructions.take(instruction_count as usize)?;
        let bbox: [i16; 4] = if has_bbox {
            [self.bboxes.i16()?, self.bboxes.i16()?, self.bboxes.i16()?, self.bboxes.i16()?]
        } else {
            bounding_box(&points)
        };
        glyf.extend_from_slice(&contour_count.to_be_bytes());
        for v in bbox {
            glyf.extend_from_slice(&v.to_be_bytes());
        }
        for e in ends {
            glyf.extend_from_slice(&e.to_be_bytes());
        }
        glyf.extend_from_slice(&instruction_count.to_be_bytes());
        glyf.extend_from_slice(instruction_bytes);
        store_points(&points, overlap, glyf);
        Ok(bbox[0])
    }
}

/// A composite glyph's components read past (each its flags, glyph index, arguments and scale); whether one of them
/// has instructions (WE_HAVE_INSTRUCTIONS).
fn skip_components(composites: &mut Reader) -> Result<bool> {
    let mut instructed = false;
    loop {
        let component = composites.u16()?;
        composites.u16()?; // glyph index
        let args = if component & 0x0001 != 0 { 4 } else { 2 };
        let scale = if component & 0x0008 != 0 {
            2
        } else if component & 0x0040 != 0 {
            4
        } else if component & 0x0080 != 0 {
            8
        } else {
            0
        };
        composites.take(args + scale)?;
        instructed |= component & 0x0100 != 0;
        if component & 0x0020 == 0 {
            return Ok(instructed);
        }
    }
}

/// The bounding box of a glyph's points, when the font does not store it.
fn bounding_box(points: &[(i32, i32, bool)]) -> [i16; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(px, py, _) in points {
        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
    }
    [x0 as i16, y0 as i16, x1 as i16, y1 as i16]
}

/// The loca of the glyphs' offsets, short (halved, 16 bits) for index format 0, long otherwise.
fn loca_of(loca: &[usize], index_format: u16) -> Result<Vec<u8>> {
    let mut loca_bytes = Vec::with_capacity(loca.len() * 4);
    for &offset in loca {
        if index_format == 0 {
            if offset / 2 > 0xFFFF {
                return Err("a glyf too big for short loca offsets");
            }
            loca_bytes.extend_from_slice(&((offset / 2) as u16).to_be_bytes());
        } else {
            loca_bytes.extend_from_slice(&(offset as u32).to_be_bytes());
        }
    }
    Ok(loca_bytes)
}

/// The transformed hmtx (section 5.4) rebuilt: advances, and left side bearings stored or taken from the glyphs' xMin.
fn rebuild_hmtx(data: &[u8], metrics: usize, x_mins: &[i16]) -> Result<Vec<u8>> {
    let glyphs = x_mins.len();
    if metrics == 0 || metrics > glyphs {
        return Err("hhea's numberOfHMetrics out of range");
    }
    let mut r = Reader::new(data);
    let flags = r.u8()?;
    if flags & 0xFC != 0 {
        return Err("a transformed hmtx with reserved flags");
    }
    let advances = (0..metrics).map(|_| r.u16()).collect::<Result<Vec<_>>>()?;
    let lsbs = if flags & 1 == 0 { (0..metrics).map(|_| r.i16()).collect::<Result<Vec<_>>>()? } else { x_mins[..metrics].to_vec() };
    let rest = if flags & 2 == 0 {
        (metrics..glyphs).map(|_| r.i16()).collect::<Result<Vec<_>>>()?
    } else {
        x_mins[metrics..].to_vec()
    };
    let mut out = Vec::with_capacity(4 * metrics + 2 * (glyphs - metrics));
    for i in 0..metrics {
        out.extend_from_slice(&advances[i].to_be_bytes());
        out.extend_from_slice(&lsbs[i].to_be_bytes());
    }
    for v in rest {
        out.extend_from_slice(&v.to_be_bytes());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// hmtx rebuilt (section 5.4): no real font at hand transforms it (Google's and fontTools' encoders leave it by
    /// default), so its three forms are checked here; the C# WoffTests check the same bytes.
    #[test]
    fn hmtx_with_bearings_stored_or_taken_from_the_glyphs() {
        let x_mins = [10i16, -20, 30, 40];
        // Proportional bearings from xMin (bit 0), the monospaced one stored: advances 500, 600; glyphs 2 and 3: 7, -8.
        let data = [1u8, 0x01, 0xF4, 0x02, 0x58, 0x00, 0x07, 0xFF, 0xF8];
        let expected = [0x01, 0xF4, 0x00, 0x0A, 0x02, 0x58, 0xFF, 0xEC, 0x00, 0x07, 0xFF, 0xF8];
        assert_eq!(rebuild_hmtx(&data, 2, &x_mins).unwrap(), expected);
        // Both from xMin (bits 0 and 1).
        let both = rebuild_hmtx(&[3, 0x01, 0xF4, 0x02, 0x58], 2, &x_mins).unwrap();
        assert_eq!(both, [0x01, 0xF4, 0x00, 0x0A, 0x02, 0x58, 0xFF, 0xEC, 0x00, 0x1E, 0x00, 0x28]);
        // The monospaced ones from xMin (bit 1), the proportional ones stored: 1, 2.
        let mono = rebuild_hmtx(&[2, 0x01, 0xF4, 0x02, 0x58, 0x00, 0x01, 0x00, 0x02], 2, &x_mins).unwrap();
        assert_eq!(mono, [0x01, 0xF4, 0x00, 0x01, 0x02, 0x58, 0x00, 0x02, 0x00, 0x1E, 0x00, 0x28]);
        assert!(rebuild_hmtx(&[4, 0, 0, 0, 0], 2, &x_mins).is_err(), "reserved flag");
        assert!(rebuild_hmtx(&data, 5, &x_mins).is_err(), "more metrics than glyphs");
        assert!(rebuild_hmtx(&data[..4], 2, &x_mins).is_err(), "truncated");
    }

    #[test]
    fn base128_and_255uint16() {
        let mut r = Reader::new(&[0x3F, 0x81, 0x00, 0x8F, 0xFF, 0xFF, 0xFF, 0x7F]);
        assert_eq!(r.base128().unwrap(), 63);
        assert_eq!(r.base128().unwrap(), 128);
        assert_eq!(r.base128().unwrap(), 0xFFFF_FFFF);
        assert!(Reader::new(&[0x80, 0x01]).base128().is_err(), "leading zero");
        assert!(Reader::new(&[0x90, 0x80, 0x80, 0x80, 0x00]).base128().is_err(), "overflow");
        let mut u = Reader::new(&[0x10, 253, 0x12, 0x34, 255, 0x02, 254, 0x03]);
        assert_eq!([u.u255().unwrap(), u.u255().unwrap(), u.u255().unwrap(), u.u255().unwrap()], [16, 0x1234, 255, 509]);
    }

    #[test]
    fn refuses_what_is_not_a_well_formed_woff2() {
        assert!(to_sfnt(b"wOF2").is_err());
        let mut header = vec![0u8; 48];
        header[..4].copy_from_slice(b"wOF2");
        header[4..8].copy_from_slice(b"ttcf");
        header[8..12].copy_from_slice(&48u32.to_be_bytes());
        header[13] = 1;
        assert_eq!(to_sfnt(&header), Err("a font collection"));
    }
}
