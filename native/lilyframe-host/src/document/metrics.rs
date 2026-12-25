//! Initial font subsets for a compiled application. The archive is optional:
//! a new platform, font version, text or size takes the normal measurement path.
use crate::bundle::Reader;
use crate::core::{FontMetrics, GlyphAdvance};
use crate::froglet::unbound_runtime::sha256_hex;
use crate::prepared::{Cache, Part, Stage};
use crate::truetype::{MAX_FONT_FILE, TrueType, split_face};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;

const CHARS: usize = 512;
const PAIRS: usize = 4096;
const RECORDS: usize = 128;
const FONTS: usize = 32;
const TABLE_BYTES: usize = 1 << 20;
const CHECKSUM: usize = 64;
// Six measures and the two counts.
const HEAD: usize = 56;

pub(super) type Pair = (u32, u32, f64);

pub(super) struct Archive {
    store: Cache,
    files: HashMap<String, String>,
    remaining: Cell<usize>,
    attempts: usize,
}

impl Archive {
    pub(super) fn capture() -> Option<Box<Self>> {
        let store = crate::prepared::archive().filter(|s| s.enabled(Part::Metrics))?;
        Some(Box::new(Self { store, files: HashMap::new(), remaining: Cell::new(RECORDS), attempts: FONTS }))
    }

    // Same file and face as TrueType::load. Fingerprint the actual bytes
    // passed to the reader once, even if the file is replaced during startup.
    pub(super) fn read_font(&mut self, path: &str) -> Option<TrueType> {
        if self.attempts == 0 || path.len() > 4096 {
            return TrueType::load(path);
        }
        self.attempts -= 1;
        let (file, face) = split_face(path);
        let input = std::fs::File::open(&*lilyframe_compiler::site::os_path(&file)).ok()?;
        let len = input.metadata().ok()?.len();
        if len > MAX_FONT_FILE {
            return None;
        }
        let mut bytes = Vec::with_capacity(len as usize);
        input.take(MAX_FONT_FILE + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_FONT_FILE {
            return None;
        }
        let font = TrueType::parse_face(&bytes, face)?;
        if let Some(id) = identity(&bytes, face) {
            self.files.insert(path.to_owned(), id);
        }
        Some(font)
    }

    pub(super) fn request(
        &self,
        glyph: &str,
        line: &str,
        size: f64,
        measured: f64,
        characters: &BTreeSet<u32>,
    ) -> Option<Request> {
        // Private-use stand-ins can refer to a different shaped cluster in
        // the next process. Never persist these process-local advances.
        if self.remaining.get() == 0
            || characters.len() > CHARS
            || characters.iter().any(|&c| matches!(c, 0xE000..=0xF8FF | 0x100000..))
            || !(1.0..=65536.0).contains(&size)
            || !(1.0..=65536.0).contains(&measured)
        {
            return None;
        }
        // (The line metrics are rounded to the screen's pixels.)
        let mut key = format!(
            "metrics4\0{}\0{}\0{}{}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.files.get(glyph)?,
            self.files.get(line)?
        )
        .into_bytes();
        key.extend_from_slice(&size.to_le_bytes());
        key.extend_from_slice(&measured.to_le_bytes());
        key.extend_from_slice(&lilyframe_truetype::screen_scale().to_le_bytes());
        for c in characters {
            key.extend_from_slice(&c.to_le_bytes());
        }
        self.remaining.set(self.remaining.get() - 1);
        Some(Request { store: self.store.clone(), key })
    }
}

// Hash exactly the tables used by TrueType<Edge>. Outlines and bitmap
// pixels may occupy hundreds of MB in a collection but cannot affect these
// metrics. Include table lengths, tags and the collection face index.
fn identity(bytes: &[u8], face: usize) -> Option<String> {
    let word = |data: &[u8]| Some(u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize);
    let offset = if bytes.starts_with(b"ttcf") {
        if face >= word(bytes.get(8..)?)? {
            return None;
        }
        word(bytes.get(12usize.checked_add(face.checked_mul(4)?)?..)?)?
    } else {
        0
    };
    let header = bytes.get(offset..)?;
    let count = u16::from_be_bytes(header.get(4..6)?.try_into().ok()?) as usize;
    let mut input = (face as u64).to_le_bytes().to_vec();
    input.extend_from_slice(header.get(..4)?);
    for row in header.get(12..12 + 16 * count)?.chunks_exact(16) {
        if !matches!(&row[..4], b"head" | b"hhea" | b"hmtx" | b"OS/2" | b"GPOS" | b"kern" | b"kerx" | b"name" | b"EBLC" | b"gasp" | b"cmap")
        {
            continue;
        }
        let len = word(&row[12..])?;
        if len > TABLE_BYTES || input.len() + 8 + len > TABLE_BYTES {
            return None;
        }
        input.extend_from_slice(&row[..4]);
        input.extend_from_slice(&row[12..]);
        input.extend_from_slice(bytes.get(word(&row[8..])?..)?.get(..len)?);
    }
    Some(sha256_hex(&input))
}

pub(super) struct Request {
    store: Cache,
    key: Vec<u8>,
}

pub(super) struct Record {
    pub metrics: FontMetrics,
    pub glyphs: Vec<GlyphAdvance>,
    pub units: Vec<Pair>,
}

impl Request {
    pub(super) fn load(&self, size: f64, characters: &BTreeSet<u32>) -> Option<Record> {
        if self.store.stage() != Stage::Packed {
            return None;
        }
        let data = self.store.load(Part::Metrics, &self.key)?;
        decode(&data, &self.key, size, characters)
    }

    pub(super) fn save(self, metrics: &FontMetrics, glyphs: &[GlyphAdvance], units: &[Pair]) {
        if self.store.stage() == Stage::Build && glyphs.len() <= CHARS && units.len() <= PAIRS {
            self.store.save(Part::Metrics, &self.key, &encode(&self.key, metrics, glyphs, units));
        }
    }
}

fn encode(key: &[u8], metrics: &FontMetrics, glyphs: &[GlyphAdvance], units: &[Pair]) -> Vec<u8> {
    let mut data = Vec::with_capacity(HEAD + 12 * (glyphs.len() + units.len()) + CHECKSUM + key.len());
    for v in [metrics.pixel_size, metrics.ascent, metrics.descent, metrics.line_gap, metrics.x_height, metrics.cap_height] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    data.extend_from_slice(&(glyphs.len() as u32).to_le_bytes());
    data.extend_from_slice(&(units.len() as u32).to_le_bytes());
    for g in glyphs {
        data.extend_from_slice(&g.codepoint.to_le_bytes());
        data.extend_from_slice(&g.advance.to_le_bytes());
    }
    for &(left, right, value) in units {
        data.extend_from_slice(&left.to_le_bytes());
        data.extend_from_slice(&right.to_le_bytes());
        // Units returned by TrueType at one em are exact signed integers.
        data.extend_from_slice(&(value as i32).to_le_bytes());
    }
    let end = data.len();
    data.extend_from_slice(key);
    let digest = sha256_hex(&data);
    data.truncate(end);
    data.extend_from_slice(digest.as_bytes());
    data
}

fn decode(data: &[u8], key: &[u8], size: f64, characters: &BTreeSet<u32>) -> Option<Record> {
    let end = data.len().checked_sub(CHECKSUM)?;
    if end > HEAD + 12 * (CHARS + PAIRS) {
        return None;
    }
    let (body, checksum) = data.split_at(end);
    if sha256_hex(&[body, key].concat()).as_bytes() != checksum {
        return None;
    }
    let mut r = Reader::new(body);
    let pixel_size = r.f64()?;
    let ascent = r.f64()?;
    let descent = r.f64()?;
    let line_gap = r.f64()?;
    let x_height = r.f64()?;
    let cap_height = r.f64()?;
    let n = r.u32()? as usize;
    let k = r.u32()? as usize;
    let bound = 16384.0 * size;
    if pixel_size != size
        || !(0.0..=bound).contains(&ascent)
        || !(-bound..=0.0).contains(&descent)
        || !(descent - ascent..=bound).contains(&line_gap)
        || !(0.0..=bound).contains(&x_height)
        || !(0.0..=bound).contains(&cap_height)
        || n > characters.len()
        || n > CHARS
        || k > PAIRS
        || end != HEAD + 12 * (n + k)
    {
        return None;
    }
    let metrics = FontMetrics { pixel_size, ascent, descent, line_gap, missing_advance: 0.0, x_height, cap_height };
    let mut glyphs: Vec<GlyphAdvance> = Vec::with_capacity(n);
    for _ in 0..n {
        let codepoint = r.u32()?;
        let advance = r.f64()?;
        if !characters.contains(&codepoint)
            || !(0.0..=bound).contains(&advance)
            || glyphs.last().is_some_and(|g| g.codepoint >= codepoint)
        {
            return None;
        }
        glyphs.push(GlyphAdvance { codepoint, reserved: 0, advance });
    }
    let mut units: Vec<Pair> = Vec::with_capacity(k);
    for _ in 0..k {
        let left = r.u32()?;
        let right = r.u32()?;
        let value = r.i32()?;
        if value == 0
            || !(-65536..=65536).contains(&value)
            || !characters.contains(&left)
            || !characters.contains(&right)
            || units.last().is_some_and(|p| (p.0, p.1) >= (left, right))
        {
            return None;
        }
        units.push((left, right, f64::from(value)));
    }
    r.done().then_some(Record { metrics, glyphs, units })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prepared::{Store, during_open};
    use std::sync::{Arc, Mutex};

    fn sample() -> Record {
        Record {
            metrics: FontMetrics {
                pixel_size: 18.72,
                ascent: 18.0,
                descent: -4.0,
                line_gap: 1.0,
                missing_advance: 0.0,
                x_height: 9.36,
                cap_height: 12.8,
            },
            glyphs: vec![
                GlyphAdvance { codepoint: 65, reserved: 0, advance: 7.0 / 3.0 },
                GlyphAdvance { codepoint: 86, reserved: 0, advance: 11.501 },
            ],
            units: vec![(65, 86, -117.0), (86, 65, 20.0)],
        }
    }

    #[test]
    fn reject_corruption_wrong_inputs_and_invalid_subsets() {
        let Record { metrics, mut glyphs, mut units } = sample();
        let key = b"example";
        let chars = BTreeSet::from([65, 86]);
        let data = encode(key, &metrics, &glyphs, &units);
        let read = |bytes: &[u8]| decode(bytes, key, 18.72, &chars);
        for end in 0..data.len() {
            assert!(read(&data[..end]).is_none());
        }
        let mut bad = data.clone();
        bad[44] ^= 1;
        assert!(read(&bad).is_none());
        assert!(decode(&data, b"other", 18.72, &chars).is_none());
        assert!(decode(&data, key, 18.71, &chars).is_none());
        assert!(decode(&data, key, 18.72, &BTreeSet::from([65, 87])).is_none());
        units.reverse();
        assert!(read(&encode(key, &metrics, &glyphs, &units)).is_none());
        glyphs[1].advance = f64::NAN;
        assert!(read(&encode(key, &metrics, &glyphs, &[])).is_none());
        glyphs[1] = glyphs[0];
        assert!(read(&encode(key, &metrics, &glyphs, &[])).is_none());
    }

    #[test]
    fn metrics_identity_binds_tables_and_collection_face() {
        let mut bytes = vec![0; 52];
        bytes[..4].copy_from_slice(b"ttcf");
        bytes[11] = 2;
        bytes[15] = 20;
        bytes[19] = 20;
        bytes[25] = 1;
        bytes[32..36].copy_from_slice(b"hmtx");
        bytes[43] = 48;
        bytes[47] = 4;
        let id = identity(&bytes, 0).unwrap();
        assert_ne!(id, identity(&bytes, 1).unwrap());
        assert!(identity(&bytes, 2).is_none());
        bytes[49] = 1;
        assert_ne!(id, identity(&bytes, 0).unwrap());
        assert!(identity(&bytes[..51], 0).is_none());
        bytes[44..48].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(identity(&bytes, 0).is_none());
    }

    #[test]
    fn packed_layout_reads_exact_values_after_open_scope_without_writing() {
        struct TestStore(Stage, Arc<Mutex<HashMap<Vec<u8>, Vec<u8>>>>);
        impl Store for TestStore {
            fn stage(&self) -> Stage {
                self.0
            }
            fn enabled(&self, part: Part) -> bool {
                part == Part::Metrics
            }
            fn save(&self, part: Part, key: &[u8], data: &[u8]) {
                assert!(self.0 == Stage::Build && part == Part::Metrics);
                self.1.lock().unwrap().insert(key.to_vec(), data.to_vec());
            }
            fn load(&self, part: Part, key: &[u8]) -> Option<Vec<u8>> {
                assert!(self.0 == Stage::Packed && part == Part::Metrics);
                self.1.lock().unwrap().get(key).cloned()
            }
        }
        let data = Arc::new(Mutex::new(HashMap::new()));
        let open = |stage| {
            let store: Cache = Arc::new(TestStore(stage, data.clone()));
            let mut archive = during_open(Some(store), Archive::capture).unwrap();
            archive.files.insert("A".into(), "a".repeat(64));
            archive.files.insert("B".into(), "b".repeat(64));
            archive
        };
        let chars = BTreeSet::from([65, 86]);
        let size = 18.72;
        let measured = super::super::platform_size(size, 1.0);
        let build = open(Stage::Build);
        let sample = sample();
        build.request("A", "B", size, measured, &chars).unwrap().save(&sample.metrics, &sample.glyphs, &sample.units);
        let packed = open(Stage::Packed);
        let request = packed.request("A", "B", size, measured, &chars).unwrap();
        let record = request.load(size, &chars).unwrap();
        assert_eq!(record.metrics.pixel_size.to_bits(), size.to_bits());
        assert_eq!(record.glyphs[0].advance.to_bits(), sample.glyphs[0].advance.to_bits());
        assert_eq!(record.units, sample.units);
        request.save(&record.metrics, &record.glyphs, &record.units);
        assert!(packed.request("B", "A", size, measured, &chars).unwrap().load(size, &chars).is_none());
        assert!(packed.request("A", "B", size, measured + 0.01, &chars).unwrap().load(size, &chars).is_none());
        assert!(packed.request("A", "B", size, measured, &BTreeSet::from([0xE000])).is_none());
        assert!(packed.request("A", "B", size, measured, &(0..513).collect()).is_none());
    }
}
