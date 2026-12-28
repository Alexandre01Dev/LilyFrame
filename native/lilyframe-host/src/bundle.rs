//! The page bundle (`.lfb`): a compiled page as one file, written by the C# host's `LilyFrameDesktop --bundle`
//! (LilyBundle.cs, removed with the C# host at plan H4.5: nothing writes one now, those written before still open) and
//! read here without .NET. Little-endian throughout: the magic `LFBUNDLE`, the version (1), a reserved word, then sections
//! (a 4-byte tag, a reserved word, a 64-bit length, the bytes) up to `END\0`. A reader skips a section it does not know.
//! See docs/froglight.md for every section.

use std::collections::HashMap;

use crate::scrollbar::{ScrollbarKind, ScrollbarStyle};

/// 2: each width range's patches packed apart (zlib).
/// Bundle format 6: the core's style at document ABI 23 and on (784 bytes), a text's font size a double, a replaced
/// element's natural size (tag 28) for the core to measure its leaf by, align normal (document ABI 24); a gauge (tag
/// 29) and a list box's choice (tag 30).
/// The format this reader takes (8: the core's style at document ABI 33, 824 bytes; 7 added the IFRAME record, tag 31;
/// 6 and 7 still read, their 784-byte styles zero-extended). 14: the core's style at document ABI 45 (976 bytes: orphans,
/// widows, the baseline flags, the vertical radii and the stacking-context marker), the vertical radii's percentages
/// (RADII_Y_PERCENT); 13 and before still read, their styles zero-extended. 15: the core's style at document ABI 48 (no
/// size changes: text-align-last, overflow-y, collapsed table tracks, safe alignment, content baselines,
/// flex-line-count and initial-letter in free bits of existing words); 14 and before still read, as before.
pub const VERSION: u32 = 15;
pub const OLDEST_VERSION: u32 = 6;

/// A little-endian reader over a byte slice; every read is checked.
pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let slice = self.data.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    pub fn u8(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }

    pub fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(2)?.try_into().ok()?))
    }

    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }

    pub fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }

    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }

    pub fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }

    pub fn f64(&mut self) -> Option<f64> {
        Some(f64::from_bits(self.u64()?))
    }

    /// A string: its UTF-8 length (i32), then its bytes.
    pub fn str(&mut self) -> Option<String> {
        let n = self.i32()?;
        if n < 0 {
            return None;
        }
        String::from_utf8(self.bytes(n as usize)?.to_vec()).ok()
    }

    /// A node record (u16 property count, then each tag, length and bytes), as a slice.
    pub fn record(&mut self) -> Option<&'a [u8]> {
        let start = self.at;
        let count = self.u16()?;
        for _ in 0..count {
            self.u16()?;
            let len = self.u32()? as usize;
            self.bytes(len)?;
        }
        self.data.get(start..self.at)
    }

    /// How far the reader is in its slice.
    /// Whether every byte was read.
    pub fn at_end(&self) -> bool {
        self.at >= self.data.len()
    }

    pub fn position(&self) -> usize {
        self.at
    }

    pub fn done(&self) -> bool {
        self.at == self.data.len()
    }
}

/// One image of the bundle: decoded RGBA (top row first) packed with zlib, or why it is missing.
#[derive(Debug, Clone)]
pub struct BundleImage {
    pub width: u32,
    pub height: u32,
    /// The packed pixels in memory: only for a bundle parsed from memory; one read from a file reads them again from it.
    pub packed: Vec<u8>,
    pub error: String,
    /// Where the packed pixels are in the bundle file (path, offset, length), read when the image is first shown.
    pub file: Option<(std::sync::Arc<std::path::PathBuf>, u64, usize)>,
    /// Their offset and length in the bundle (set while parsing).
    pub at: (u64, usize),
}

impl BundleImage {
    /// Its pixels, unpacked (width × height × 4 bytes).
    pub fn rgba(&self) -> Option<Vec<u8>> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let size = self.width as usize * self.height as usize * 4;
        let pixels = match &self.file {
            Some((path, offset, len)) if self.packed.is_empty() => {
                use std::io::{Read, Seek, SeekFrom};
                let mut f = std::fs::File::open(path.as_path()).ok()?;
                f.seek(SeekFrom::Start(*offset)).ok()?;
                let mut packed = vec![0u8; *len];
                f.read_exact(&mut packed).ok()?;
                crate::inflate::zlib(&packed, size).ok()?
            }
            _ if !self.packed.is_empty() => crate::inflate::zlib(&self.packed, size).ok()?,
            _ => return None,
        };
        (pixels.len() == size).then_some(pixels)
    }

    /// Whether it has pixels to show.
    pub fn has_pixels(&self) -> bool {
        self.width > 0 && self.height > 0 && (!self.packed.is_empty() || self.file.is_some())
    }
}

/// A bundle as read: every section, nothing interpreted beyond its layout.
#[derive(Debug, Default)]
pub struct Bundle {
    pub meta: HashMap<String, String>,
    pub scrollbar: Option<ScrollbarStyle>,
    /// (face, font file); the first is the page's own font (face ""). A file given to others has the name `told_faces`
    /// gives in place of a path of its maker's machine (no change of version: an earlier reader sets that text in the
    /// page's own font, and one written before has paths alone).
    pub faces: Vec<(String, String)>,
    /// (parent index or -1, record), in pre-order.
    pub nodes: Vec<(i32, Vec<u8>)>,
    /// Each state: (node, record) entries.
    pub deltas: Vec<Vec<(u32, Vec<u8>)>>,
    /// hover, active, focus-visible, focus-hidden: per node, the state's delta or -1.
    pub state_maps: [Vec<i32>; 4],
    /// (from width, to width, delta).
    /// (from width, to width, the range's patches: zlib of a count then (node, record) entries).
    pub media: Vec<(f64, f64, Vec<u8>)>,
    pub images: HashMap<String, BundleImage>,
    /// The scripts' QuickJS bytecode (`JSBC`), each envelope checked; one that is not ours is dropped.
    pub scripts: Vec<crate::bytecode::Bytecode>,
    /// The page's DOM for its scripts (`DOMS`), when it was compiled from HTML.
    pub dom: Option<crate::scripts::Dom>,
    /// A page compiled in the process: its compilation, for its states (it has no STAT or MDIA section).
    pub live: Option<crate::live::LiveStates>,
    /// A window's page compiled in the process: the bar its root asks for (`scrollbar-color`, `scrollbar-width: thin`,
    /// `::-webkit-scrollbar` on the root or the body, the viewport's) and the room it was laid out with beside it; the
    /// window's bar is drawn so (`ScrollbarStyle::styled`), as the C# host drew it (`LilyScrollbarStyle.FromPage`, in the
    /// bundles' SBAR until plan H4.5). None for a bundle, whose SBAR is already its look, and for an iframe's page.
    pub page_scrollbar: Option<(lilyframe_compiler::computed::CompiledScrollbar, f32)>,
}

impl Bundle {
    pub fn read_file(path: &std::path::Path) -> Result<Bundle, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut bundle = Self::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        // Images are read again from the file when first shown: their packed pixels need not stay in memory.
        let path = std::sync::Arc::new(path.to_path_buf());
        for image in bundle.images.values_mut() {
            if !image.packed.is_empty() {
                image.file = Some((path.clone(), image.at.0, image.at.1));
                image.packed = Vec::new();
            }
        }
        Ok(bundle)
    }

    pub fn parse(data: &[u8]) -> Result<Bundle, String> {
        let mut r = Reader::new(data);
        if r.bytes(8) != Some(b"LFBUNDLE") {
            return Err("not a LilyFrame bundle".into());
        }
        let version = r.u32().ok_or("truncated header")?;
        if !(OLDEST_VERSION..=VERSION).contains(&version) {
            return Err(format!("bundle version {version}, this reader takes {OLDEST_VERSION} to {VERSION}"));
        }
        r.u32().ok_or("truncated header")?;
        let mut bundle = Bundle::default();
        loop {
            let tag = r.bytes(4).ok_or("truncated section header")?;
            r.u32().ok_or("truncated section header")?;
            let len = r.u64().ok_or("truncated section header")? as usize;
            if tag == b"END\0" {
                break;
            }
            let body_at = r.position();
            let body = r.bytes(len).ok_or_else(|| format!("section {} truncated", String::from_utf8_lossy(tag)))?;
            let mut s = Reader::new(body);
            let ok = match tag {
                b"META" => read_meta(&mut s, &mut bundle),
                b"SBAR" => read_scrollbar(&mut s).map(|b| bundle.scrollbar = Some(b)),
                b"FACE" => read_faces(&mut s, &mut bundle),
                b"NODE" => read_nodes(&mut s, &mut bundle),
                b"STAT" => read_states(&mut s, &mut bundle),
                b"MDIA" => read_media(&mut s, &mut bundle),
                b"IMGS" => read_images(&mut s, &mut bundle, body_at),
                b"JSBC" => read_scripts(&mut s, &mut bundle),
                b"DOMS" => read_dom(&mut s, &mut bundle),
                _ => Some(()),
            };
            if ok.is_none() {
                return Err(format!("section {} is malformed", String::from_utf8_lossy(tag)));
            }
        }
        if bundle.nodes.is_empty() {
            return Err("the bundle has no page".into());
        }
        Ok(bundle)
    }

    pub fn meta_f64(&self, key: &str) -> Option<f64> {
        self.meta.get(key)?.parse().ok()
    }

    pub fn meta_rgba(&self, key: &str) -> Option<u32> {
        u32::from_str_radix(self.meta.get(key)?, 16).ok()
    }

    /// The page as a bundle file, its picture only: `META`, `FACE`, `NODE` and the images' pixels (`IMGS`) as `parse`
    /// reads them; no states, media ranges, scripts or DOM (a page shown while its own starts: FrogLight's start-up
    /// snapshot). Meta keys in their sorted order, so that the same page writes the same bytes.
    pub fn write_page(&self) -> Vec<u8> {
        self.write_page_with(&self.faces, &self.nodes)
    }

    /// `write_page` with these faces and nodes in place of its own: a page given to others names its fonts by what they
    /// are (`told_faces`).
    pub fn write_page_with(&self, faces: &[(String, String)], nodes: &[(i32, Vec<u8>)]) -> Vec<u8> {
        fn str(out: &mut Vec<u8>, s: &str) {
            out.extend_from_slice(&(s.len() as i32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        fn section(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
            out.extend_from_slice(tag);
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(body.len() as u64).to_le_bytes());
            out.extend_from_slice(body);
        }
        let mut out = Vec::with_capacity(nodes.iter().map(|n| n.1.len() + 4).sum::<usize>() + 4096);
        out.extend_from_slice(b"LFBUNDLE");
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        let mut body = Vec::new();
        let mut keys: Vec<&String> = self.meta.keys().collect();
        keys.sort();
        body.extend_from_slice(&(keys.len() as i32).to_le_bytes());
        for k in keys {
            str(&mut body, k);
            str(&mut body, &self.meta[k]);
        }
        section(&mut out, b"META", &body);
        body.clear();
        body.extend_from_slice(&(faces.len() as i32).to_le_bytes());
        for (face, file) in faces {
            str(&mut body, face);
            str(&mut body, file);
        }
        section(&mut out, b"FACE", &body);
        body.clear();
        body.extend_from_slice(&(nodes.len() as i32).to_le_bytes());
        for (parent, record) in nodes {
            body.extend_from_slice(&parent.to_le_bytes());
            body.extend_from_slice(record);
        }
        section(&mut out, b"NODE", &body);
        body.clear();
        let mut images: Vec<(&String, &BundleImage)> = self.images.iter().filter(|(_, i)| !i.packed.is_empty() || !i.error.is_empty()).collect();
        images.sort_by(|a, b| a.0.cmp(b.0));
        body.extend_from_slice(&(images.len() as i32).to_le_bytes());
        for (address, image) in images {
            str(&mut body, address);
            body.extend_from_slice(&(image.width as i32).to_le_bytes());
            body.extend_from_slice(&(image.height as i32).to_le_bytes());
            str(&mut body, &image.error);
            body.extend_from_slice(&(image.packed.len() as i32).to_le_bytes());
            body.extend_from_slice(&image.packed);
        }
        section(&mut out, b"IMGS", &body);
        section(&mut out, b"END\0", &[]);
        out
    }
}

/// A page's faces as a file given to others names them (`lilyframe_compiler::told_face`): no path of this machine's own. The
/// name of a face that has none, a font the page brings, when there is one.
pub fn told_faces(faces: &[(String, String)]) -> Result<Vec<(String, String)>, &str> {
    faces.iter().map(|(face, file)| Ok((face.clone(), lilyframe_compiler::told_face::told(face, file).ok_or(face.as_str())?))).collect()
}

fn read_meta(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    for _ in 0..s.i32()? {
        let k = s.str()?;
        let v = s.str()?;
        b.meta.insert(k, v);
    }
    Some(())
}

fn read_faces(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    for _ in 0..s.i32()? {
        b.faces.push((s.str()?, s.str()?));
    }
    Some(())
}

fn read_nodes(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    let n = s.i32()?;
    for _ in 0..n {
        let parent = s.i32()?;
        b.nodes.push((parent, s.record()?.to_vec()));
    }
    Some(())
}

fn read_states(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    for _ in 0..s.i32()? {
        let mut entries = Vec::new();
        for _ in 0..s.i32()? {
            let node = s.i32()? as u32;
            entries.push((node, s.record()?.to_vec()));
        }
        b.deltas.push(entries);
    }
    for map in b.state_maps.iter_mut() {
        for _ in 0..s.i32()? {
            map.push(s.i32()?);
        }
    }
    let count = b.deltas.len() as i32;
    for map in b.state_maps.iter_mut() {
        for d in map.iter_mut() {
            if *d >= count {
                *d = -1;
            }
        }
    }
    Some(())
}

fn read_media(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    for _ in 0..s.i32()? {
        let (from, to, len) = (s.f64()?, s.f64()?, s.i32()?);
        let packed = s.bytes(len.max(0) as usize)?.to_vec();
        b.media.push((from, to, packed));
    }
    Some(())
}

/// `JSBC`: a count, then each script's source hash (u64), its envelope's length (i32) and the envelope.
fn read_scripts(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    for _ in 0..s.i32()? {
        let hash = s.u64()?;
        let len = s.i32()?.max(0) as usize;
        let envelope = s.bytes(len)?.to_vec();
        match crate::bytecode::Bytecode::parse(envelope) {
            Some(code) if code.source_hash == hash => b.scripts.push(code),
            _ => eprintln!("bundle: a script's bytecode is not one of our envelopes; its source will run instead"),
        }
    }
    Some(())
}

/// `DOMS`: the page's URL, its NODE tree (JSON), (element id, node index) pairs, then (src, text) pairs.
fn read_dom(s: &mut Reader, b: &mut Bundle) -> Option<()> {
    let href = s.str()?;
    let document = s.str()?;
    let mut map = Vec::new();
    for _ in 0..s.i32()? {
        map.push((s.i32()?, s.i32()?));
    }
    let mut sources = HashMap::new();
    for _ in 0..s.i32()? {
        let src = s.str()?;
        sources.insert(src, s.str()?);
    }
    b.dom = Some(crate::scripts::Dom { href, document, map, sources });
    Some(())
}

fn read_images(s: &mut Reader, b: &mut Bundle, base: usize) -> Option<()> {
    for _ in 0..s.i32()? {
        let address = s.str()?;
        let (width, height) = (s.i32()?.max(0) as u32, s.i32()?.max(0) as u32);
        let error = s.str()?;
        let len = s.i32()?.max(0) as usize;
        let at = ((base + s.position()) as u64, len);
        let packed = s.bytes(len)?.to_vec();
        b.images.insert(address, BundleImage { width, height, packed, error, file: None, at });
    }
    Some(())
}

fn read_scrollbar(s: &mut Reader) -> Option<ScrollbarStyle> {
    let kind = match s.i32()? {
        0 => ScrollbarKind::Chrome,
        1 => ScrollbarKind::Windows11,
        2 => ScrollbarKind::Windows10,
        3 => ScrollbarKind::MacOS,
        4 => ScrollbarKind::Linux,
        5 => ScrollbarKind::Fluent,
        _ => ScrollbarKind::Custom,
    };
    let mut f = [0f32; 11];
    for v in f.iter_mut() {
        *v = s.f32()?;
    }
    let centered = s.i32()? != 0;
    let mut c = [0u32; 12];
    for v in c.iter_mut() {
        *v = s.u32()?;
    }
    let hide_after = s.f64()?;
    let n = s.i32()?.max(0) as usize;
    let mut shape = Vec::with_capacity(n);
    for _ in 0..n {
        shape.push(s.f32()?);
    }
    Some(ScrollbarStyle {
        kind,
        gutter: f[0],
        width: f[1],
        thumb_width: f[2],
        thumb_hover_width: f[3],
        thumb_radius: f[4],
        thumb_end_inset: f[5],
        edge_inset: f[6],
        min_thumb: f[7],
        arrow_length: f[8],
        arrow_glyph: f[9],
        arrow_down_shift: f[10],
        centered,
        track: c[0],
        track_hover: c[1],
        track_line: c[2],
        thumb: c[3],
        thumb_hover: c[4],
        thumb_active: c[5],
        arrow: c[6],
        arrow_hover: c[7],
        arrow_active: c[8],
        arrow_box: c[9],
        arrow_box_hover: c[10],
        arrow_box_active: c[11],
        hide_after,
        arrow_shape: (!shape.is_empty()).then_some(shape),
    })
}
