//! Fonts for SVG text: the platform's faces (on Windows the registry's, as the HTML/CSS compiler reads them, so that an
//! SVG's text is in the files HTML text is in), faces a host registers (a site's own), the face CSS Fonts 4 §5.2 picks
//! for a family, weight and style, and glyph outlines read from a TrueType file's `glyf` table (simple and composite
//! glyphs). A font collection (.ttc) or a PostScript-outline (CFF) file is not read: the next family is taken.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::truetype::TrueType;

/// A font file: its metrics and kerning (truetype.rs), and its outlines.
pub(crate) struct Font {
    pub metrics: TrueType,
    /// The file (DirectWrite draws its glyphs from it, dwrite.rs).
    pub path: String,
    /// A `gasp` table of version 1, and hinting instructions (`maxp` 1.0's maxSizeOfInstructions): they choose how
    /// DirectWrite renders it.
    pub gasp_v1: bool,
    pub hinted: bool,
    data: Vec<u8>,
    /// Where each glyph's data is in `data` (`loca`, made absolute), one more than the glyphs.
    loca: Vec<usize>,
    glyf: (usize, usize),
}

/// A point of an outline in font units (y up), and whether it is on the curve.
type Point = (f32, f32, bool);

fn u16_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn i16_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as i32)
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

impl Font {
    pub fn parse(path: &str, data: Vec<u8>) -> Option<Font> {
        let metrics = TrueType::parse(&data)?;
        let count = u16_at(&data, 4)? as usize;
        let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..count {
            let record = 12 + 16 * i;
            let tag: [u8; 4] = data.get(record..record + 4)?.try_into().ok()?;
            tables.insert(tag, (u32_at(&data, record + 8)? as usize, u32_at(&data, record + 12)? as usize));
        }
        let &(head, _) = tables.get(b"head")?;
        let long = i16_at(&data, head + 50)? != 0;
        let &(maxp, _) = tables.get(b"maxp")?;
        let glyphs = u16_at(&data, maxp + 4)? as usize;
        let &(loca, loca_len) = tables.get(b"loca")?;
        let glyf = *tables.get(b"glyf")?;
        if glyf.0.checked_add(glyf.1)? > data.len() || loca.checked_add(loca_len)? > data.len() {
            return None;
        }
        let mut offsets = Vec::with_capacity(glyphs + 1);
        for g in 0..=glyphs {
            let at = if long { u32_at(&data, loca + 4 * g)? as usize } else { u16_at(&data, loca + 2 * g)? as usize * 2 };
            offsets.push(at.min(glyf.1));
        }
        let gasp_v1 = tables.get(b"gasp").is_some_and(|&(at, len)| len >= 4 && u16_at(&data, at).is_some_and(|v| v >= 1));
        let hinted = u32_at(&data, maxp) == Some(0x0001_0000) && u16_at(&data, maxp + 26).is_some_and(|v| v != 0);
        Some(Font { metrics, path: path.to_string(), gasp_v1, hinted, data, loca: offsets, glyf })
    }

    /// A glyph's contours in font units (y up), each a closed list of points on and off the curve.
    pub fn outline(&self, glyph: u32) -> Vec<Vec<Point>> {
        let mut contours = Vec::new();
        self.read_glyph(glyph, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &mut contours, 0);
        contours
    }

    fn read_glyph(&self, glyph: u32, m: [f32; 6], out: &mut Vec<Vec<Point>>, depth: u32) -> Option<()> {
        let g = glyph as usize;
        if depth > 8 || g + 1 >= self.loca.len() {
            return None;
        }
        let (start, end) = (self.loca[g], self.loca[g + 1]);
        if end <= start {
            return Some(());
        }
        let d = self.data.get(self.glyf.0 + start..self.glyf.0 + end)?;
        let contours = i16_at(d, 0)?;
        let apply = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        if contours >= 0 {
            let n = contours as usize;
            let mut ends = Vec::with_capacity(n);
            for i in 0..n {
                ends.push(u16_at(d, 10 + 2 * i)? as usize);
            }
            let points = ends.last().map_or(0, |e| e + 1);
            let instructions = u16_at(d, 10 + 2 * n)? as usize;
            let mut at = 12 + 2 * n + instructions;
            let mut flags = Vec::with_capacity(points);
            while flags.len() < points {
                let f = *d.get(at)?;
                at += 1;
                flags.push(f);
                if f & 8 != 0 {
                    let repeat = *d.get(at)?;
                    at += 1;
                    for _ in 0..repeat {
                        flags.push(f);
                    }
                }
            }
            flags.truncate(points);
            let read = |short: u8, same: u8, at: &mut usize| -> Option<Vec<i32>> {
                let mut v = 0i32;
                let mut values = Vec::with_capacity(points);
                for &f in &flags {
                    if f & short != 0 {
                        let delta = *d.get(*at)? as i32;
                        *at += 1;
                        v += if f & same != 0 { delta } else { -delta };
                    } else if f & same == 0 {
                        v += i16_at(d, *at)?;
                        *at += 2;
                    }
                    values.push(v);
                }
                Some(values)
            };
            let xs = read(2, 16, &mut at)?;
            let ys = read(4, 32, &mut at)?;
            let mut first = 0;
            for &e in &ends {
                if e < first || e >= points {
                    return None;
                }
                out.push(
                    (first..=e)
                        .map(|i| {
                            let (x, y) = apply(xs[i] as f32, ys[i] as f32);
                            (x, y, flags[i] & 1 != 0)
                        })
                        .collect(),
                );
                first = e + 1;
            }
            return Some(());
        }
        // A composite glyph: its components, each placed by its offsets and its scale.
        let mut at = 10;
        loop {
            let flags = u16_at(d, at)?;
            let component = u16_at(d, at + 2)?;
            at += 4;
            let (dx, dy) = if flags & 1 != 0 {
                let v = (i16_at(d, at)?, i16_at(d, at + 2)?);
                at += 4;
                v
            } else {
                let v = (*d.get(at)? as i8 as i32, *d.get(at + 1)? as i8 as i32);
                at += 2;
                v
            };
            let f2 = |at: usize| i16_at(d, at).map(|v| v as f32 / 16384.0);
            let (mut a, mut b, mut c, mut e) = (1.0, 0.0, 0.0, 1.0);
            if flags & 8 != 0 {
                a = f2(at)?;
                e = a;
                at += 2;
            } else if flags & 0x40 != 0 {
                a = f2(at)?;
                e = f2(at + 2)?;
                at += 4;
            } else if flags & 0x80 != 0 {
                a = f2(at)?;
                b = f2(at + 2)?;
                c = f2(at + 4)?;
                e = f2(at + 6)?;
                at += 8;
            }
            // Offsets that are point numbers (ARGS_ARE_XY_VALUES unset) are rare in system fonts: placed at 0.
            let (ox, oy) = if flags & 2 != 0 { (dx as f32, dy as f32) } else { (0.0, 0.0) };
            // The component's map, then the glyph's.
            let local = [a, b, c, e, ox, oy];
            let total = [
                local[0] * m[0] + local[1] * m[2],
                local[0] * m[1] + local[1] * m[3],
                local[2] * m[0] + local[3] * m[2],
                local[2] * m[1] + local[3] * m[3],
                local[4] * m[0] + local[5] * m[2] + m[4],
                local[4] * m[1] + local[5] * m[3] + m[5],
            ];
            self.read_glyph(component, total, out, depth + 1);
            if flags & 0x20 == 0 {
                return Some(());
            }
        }
    }
}

/// A font file, read once.
pub(crate) fn font(path: &str) -> Option<Arc<Font>> {
    static FONTS: OnceLock<Mutex<HashMap<String, Option<Arc<Font>>>>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = fonts.lock().ok()?;
    map.entry(path.to_string()).or_insert_with(|| std::fs::read(path).ok().and_then(|d| Font::parse(path, d)).map(Arc::new)).clone()
}

/// The faces a host registered (a site's @font-face files), by name: they come before the platform's.
fn registered() -> &'static Mutex<HashMap<String, String>> {
    static FACES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    FACES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registers a face (a font family's name, any case, with its weight and style words as the platform names faces:
/// "Inter Bold Italic") and its file's full path.
pub fn register_face(face: &str, file: &str) {
    if let Ok(mut faces) = registered().lock() {
        faces.insert(face.trim().to_lowercase(), file.to_string());
    }
}

/// The weight words of face names (Windows' registry names, "Segoe UI Semibold Italic").
const WEIGHTS: [(&str, u32); 14] = [
    ("thin", 100),
    ("hairline", 100),
    ("extralight", 200),
    ("ultralight", 200),
    ("light", 300),
    ("semilight", 350),
    ("regular", 400),
    ("medium", 500),
    ("semibold", 600),
    ("demibold", 600),
    ("bold", 700),
    ("extrabold", 800),
    ("black", 900),
    ("heavy", 900),
];

/// A face name split into its family, weight and italic: "segoe ui semibold italic" is ("segoe ui", 600, true).
fn split_face(face: &str) -> (String, u32, bool) {
    let mut words: Vec<&str> = face.split_whitespace().collect();
    let mut italic = false;
    if words.len() > 1 && matches!(words[words.len() - 1], "italic" | "oblique") {
        italic = true;
        words.pop();
    }
    let mut weight = 400;
    if words.len() > 1
        && let Some(&(_, w)) = WEIGHTS.iter().find(|(name, _)| *name == words[words.len() - 1])
    {
        weight = w;
        words.pop();
    }
    (words.join(" "), weight, italic)
}

/// Every face by family: (weight, italic, file).
fn families() -> HashMap<String, Vec<(u32, bool, String)>> {
    let mut all: Vec<(String, String)> = platform_faces().iter().map(|(f, p)| (f.clone(), p.clone())).collect();
    if let Ok(faces) = registered().lock() {
        all.extend(faces.iter().map(|(f, p)| (f.clone(), p.clone())));
    }
    // In a fixed order, the shorter names first: where two faces would give a family the same weight and style
    // ("Segoe UI" and "Segoe UI Regular"), the one named by the family alone is kept, whatever order the registry and the
    // maps hand them over in. A host's registered faces come first.
    let registered: Vec<(String, String)> = registered().lock().map(|r| r.iter().map(|(f, p)| (f.clone(), p.clone())).collect()).unwrap_or_default();
    all.retain(|(f, _)| !registered.iter().any(|(r, _)| r == f));
    all.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.cmp(&b.1)));
    let mut ordered = registered;
    ordered.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    ordered.extend(all);
    let mut families: HashMap<String, Vec<(u32, bool, String)>> = HashMap::new();
    for (face, file) in ordered {
        let (family, weight, italic) = split_face(&face);
        let entries = families.entry(family).or_default();
        if !entries.iter().any(|e| e.0 == weight && e.1 == italic) {
            entries.push((weight, italic, file.clone()));
        }
        // A face is a family of its own name too ("Arial Black").
        if face.contains(' ') {
            let own = families.entry(face).or_default();
            if !own.iter().any(|e| e.0 == 400 && !e.1) {
                own.push((400, false, file));
            }
        }
    }
    families
}

/// The file CSS Fonts 4 §5.2 picks in a family for a weight and a style: the style first (italic, else upright), then
/// the weight (400 tries 500 then lighter then heavier; 500 tries 400 then lighter; under 400 lighter first; over 500
/// heavier first).
pub(crate) fn face_file(family: &str, weight: u32, italic: bool) -> Option<String> {
    type Families = HashMap<String, Vec<(u32, bool, String)>>;
    static TABLE: OnceLock<Mutex<(usize, Families)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| Mutex::new((usize::MAX, HashMap::new())));
    let mut table = table.lock().ok()?;
    let count = registered().lock().map(|r| r.len()).unwrap_or(0);
    if table.0 != count {
        *table = (count, families());
    }
    let faces = table.1.get(family)?;
    let styled: Vec<&(u32, bool, String)> = {
        let same: Vec<_> = faces.iter().filter(|f| f.1 == italic).collect();
        if same.is_empty() { faces.iter().collect() } else { same }
    };
    let key = |w: u32| -> (u32, u32) {
        let desired = weight;
        if w == desired {
            return (0, 0);
        }
        if (400..=500).contains(&desired) {
            if w > desired && w <= 500 {
                return (1, w - desired);
            }
            if w < desired {
                return (2, desired - w);
            }
            return (3, w - desired);
        }
        if desired < 400 {
            if w < desired {
                return (1, desired - w);
            }
            return (2, w - desired);
        }
        if w > desired {
            return (1, w - desired);
        }
        (2, desired - w)
    };
    styled.iter().min_by_key(|f| key(f.0)).map(|f| f.2.clone())
}

/// The platform's fonts: each face (lower case, as Windows' registry names it) and its file.
fn platform_faces() -> &'static HashMap<String, String> {
    static FACES: OnceLock<HashMap<String, String>> = OnceLock::new();
    FACES.get_or_init(read_faces)
}

// The registry's fonts, as the compiler reads them (native/lilyframe-compiler/src/site.rs).
#[cfg(windows)]
fn read_faces() -> HashMap<String, String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
        fn RegEnumValueW(
            key: isize,
            index: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            ty: *mut u32,
            data: *mut u8,
            data_len: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ExpandEnvironmentStringsW(src: *const u16, dst: *mut u16, size: u32) -> u32;
    }
    let windows = std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| "C:\\Windows".into());
    let system = format!("{windows}\\Fonts");
    let sub: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0".encode_utf16().collect();
    let mut faces = HashMap::new();
    for hive in [0x80000002u32 as i32 as isize, 0x80000001u32 as i32 as isize] {
        let mut key: isize = 0;
        // SAFETY: plain Win32 registry calls on buffers this function owns.
        unsafe {
            if RegOpenKeyExW(hive, sub.as_ptr(), 0, 0x20019, &mut key) != 0 {
                continue;
            }
            let mut index = 0;
            loop {
                let mut name = vec![0u16; 16384];
                let mut name_len = name.len() as u32;
                let mut ty = 0u32;
                let mut data = vec![0u8; 65536];
                let mut data_len = data.len() as u32;
                let r = RegEnumValueW(key, index, name.as_mut_ptr(), &mut name_len, std::ptr::null_mut(), &mut ty, data.as_mut_ptr(), &mut data_len);
                if r != 0 {
                    break;
                }
                index += 1;
                if ty != 1 && ty != 2 {
                    continue;
                }
                let name = String::from_utf16_lossy(&name[..name_len as usize]);
                let wide: Vec<u16> = data[..data_len as usize].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
                let mut file = String::from_utf16_lossy(&wide[..end]);
                if ty == 2 {
                    let src: Vec<u16> = file.encode_utf16().chain(std::iter::once(0)).collect();
                    let mut dst = vec![0u16; 32768];
                    let n = ExpandEnvironmentStringsW(src.as_ptr(), dst.as_mut_ptr(), dst.len() as u32);
                    if n > 0 {
                        file = String::from_utf16_lossy(&dst[..(n as usize - 1).min(dst.len())]);
                    }
                }
                let extension = file.rfind('.').map(|i| file[i..].to_lowercase()).unwrap_or_default();
                if name.contains('&') || (extension != ".ttf" && extension != ".otf") {
                    continue;
                }
                let face = strip_font_kind(&name).trim().to_lowercase();
                let rooted = file.starts_with('\\') || (file.len() >= 2 && file.as_bytes()[1] == b':');
                let path = if rooted { file.clone() } else { format!("{system}\\{file}") };
                if std::path::Path::new(&path).exists() {
                    faces.entry(face).or_insert(path);
                }
            }
            RegCloseKey(key);
        }
    }
    faces
}

// Elsewhere, the faces of the folders macOS and Linux keep fonts in, by file name ("Arial Bold.ttf" is "arial bold").
#[cfg(not(windows))]
fn read_faces() -> HashMap<String, String> {
    let mut folders = vec![
        std::path::PathBuf::from("/System/Library/Fonts/Supplemental"),
        std::path::PathBuf::from("/System/Library/Fonts"),
        std::path::PathBuf::from("/Library/Fonts"),
        std::path::PathBuf::from("/usr/share/fonts/truetype"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        folders.push(std::path::Path::new(&home).join("Library/Fonts"));
    }
    let mut faces = HashMap::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) else { continue };
            if ext != "ttf" {
                continue;
            }
            if let Some(stem) = path.file_stem() {
                faces.entry(stem.to_string_lossy().to_lowercase()).or_insert(path.to_string_lossy().into_owned());
            }
        }
    }
    faces
}

/// `\s*\((TrueType|OpenType)\)\s*$` taken off a registry name.
#[cfg(windows)]
fn strip_font_kind(name: &str) -> &str {
    let t = name.trim_end();
    for kind in ["(TrueType)", "(OpenType)"] {
        if let Some(rest) = t.strip_suffix(kind) {
            return rest.trim_end();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_names_split_into_family_weight_and_style() {
        assert_eq!(split_face("segoe ui semibold italic"), ("segoe ui".into(), 600, true));
        assert_eq!(split_face("arial"), ("arial".into(), 400, false));
        assert_eq!(split_face("bold"), ("bold".into(), 400, false));
    }

    #[test]
    fn arial_outlines_and_faces() {
        let Some(path) = face_file("arial", 400, false) else { return };
        let font = font(&path).expect("Arial reads");
        let a = font.metrics.glyph('A' as u32).unwrap();
        let outline = font.outline(a);
        assert_eq!(outline.len(), 2, "A has its outer contour and its counter");
        assert!(face_file("arial", 700, false).is_some_and(|p| p.to_lowercase().ends_with("arialbd.ttf")));
        assert!(face_file("arial", 600, true).is_some_and(|p| p.to_lowercase().ends_with("arialbi.ttf")));
        // A composite glyph (é: e and an acute).
        let e = font.metrics.glyph('é' as u32).unwrap();
        assert!(font.outline(e).len() >= 2);
    }
}
