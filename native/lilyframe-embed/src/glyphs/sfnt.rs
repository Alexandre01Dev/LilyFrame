//! A font file's tables, read where they lie: nothing in it is trusted, an offset past the end reads as nothing.

use std::ops::Range;
use std::sync::Arc;

pub fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_be_bytes)
}

pub fn i16_at(d: &[u8], at: usize) -> Option<i16> {
    u16_at(d, at).map(u16::cast_signed)
}

pub fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
}

/// `u32_at` as a place in the file.
pub fn offset_at(d: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(d, at)?).ok()
}

/// One face of a font file: the file's bytes, shared by the faces of a collection, and where its tables are.
pub struct Sfnt {
    data: Arc<Vec<u8>>,
    tables: Vec<([u8; 4], Range<usize>)>,
}

impl Sfnt {
    pub fn read(data: Arc<Vec<u8>>, index: usize) -> Option<Sfnt> {
        let at = match data.get(..4)? {
            b"ttcf" if index < offset_at(&data, 8)? => offset_at(&data, index.checked_mul(4)?.checked_add(12)?)?,
            b"ttcf" => return None,
            _ if index == 0 => 0,
            _ => return None,
        };
        if !matches!(u32_at(&data, at)?, 0x0001_0000 | 0x7472_7565 | 0x4F54_544F) {
            return None;
        }
        let records = at.checked_add(12)?;
        let mut tables = Vec::new();
        for i in 0..usize::from(u16_at(&data, at + 4)?) {
            let record = records.checked_add(16 * i)?;
            let Some(&[a, b, c, d]) = data.get(record..record.checked_add(4)?) else { break };
            let (Some(from), Some(length)) = (offset_at(&data, record + 8), offset_at(&data, record + 12)) else { break };
            // (A table that runs past the file's end keeps what there is of it: a truncated font draws its first glyphs.)
            let to = from.saturating_add(length).min(data.len());
            if from < to {
                tables.push(([a, b, c, d], from..to));
            }
        }
        Some(Sfnt { data, tables })
    }

    /// A table's bytes, empty when the face has none; of two of a name the last, as lilyframe_truetype reads them.
    pub fn table(&self, tag: &[u8; 4]) -> &[u8] {
        let range = self.tables.iter().rfind(|(name, _)| name == tag).map(|(_, range)| range.clone());
        range.and_then(|range| self.data.get(range)).unwrap_or(&[])
    }

    /// A font of these tables alone: for a reader that would keep more of the file than is wanted.
    pub fn only(&self, tags: &[&[u8; 4]]) -> Vec<u8> {
        let mut font = 0x0001_0000u32.to_be_bytes().to_vec();
        font.extend_from_slice(&(tags.len() as u16).to_be_bytes());
        font.extend_from_slice(&[0; 6]);
        let mut offset = 12 + 16 * tags.len();
        for &tag in tags {
            let length = self.table(tag).len();
            font.extend_from_slice(tag);
            font.extend_from_slice(&[0; 4]);
            font.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_be_bytes());
            font.extend_from_slice(&u32::try_from(length).unwrap_or(0).to_be_bytes());
            offset = offset.saturating_add(length);
        }
        for &tag in tags {
            font.extend_from_slice(self.table(tag));
        }
        font
    }
}

/// A face's full name as the host keys its faces (the compiler's `site::full_name`), its case kept: the `name` table's
/// name 4, the Windows English record else the Macintosh one, " Regular" dropped; None for a hidden face, whose name
/// starts with a dot.
#[cfg(any(test, unix))]
pub fn full_name(name: &[u8]) -> Option<String> {
    let (count, storage) = (usize::from(u16_at(name, 2)?), usize::from(u16_at(name, 4)?));
    let (mut windows, mut macintosh) = (None, None);
    for record in (0..count).map(|i| 6 + 12 * i) {
        let (Some(platform), Some(encoding), Some(language), Some(id)) =
            (u16_at(name, record), u16_at(name, record + 2), u16_at(name, record + 4), u16_at(name, record + 6))
        else {
            break;
        };
        let (Some(length), Some(start)) = (u16_at(name, record + 8), u16_at(name, record + 10)) else { break };
        let start = storage + usize::from(start);
        let Some(text) = name.get(start..start + usize::from(length)).filter(|_| id == 4) else { continue };
        if platform == 3 && encoding <= 1 && language == 0x409 {
            let units: Vec<u16> = text.as_chunks().0.iter().map(|&unit| u16::from_be_bytes(unit)).collect();
            windows = Some(String::from_utf16_lossy(&units));
            break;
        }
        if platform == 1 && encoding == 0 && language == 0 && macintosh.is_none() {
            macintosh = Some(text.iter().map(|&b| char::from(b)).collect::<String>());
        }
    }
    let mut full = windows.filter(|name| !name.is_empty()).or(macintosh)?.trim().to_string();
    const REGULAR: &str = " regular";
    if let Some(at) = full.len().checked_sub(REGULAR.len())
        && full.get(at..).is_some_and(|end| end.eq_ignore_ascii_case(REGULAR))
    {
        full.truncate(at);
    }
    (!full.is_empty() && !full.starts_with('.')).then_some(full)
}

/// Whether face `index` of a font file has a table, its directory alone being read; None for a file that has no such face.
#[cfg(any(test, windows))]
pub fn file_has(path: &str, index: usize, tag: &[u8; 4]) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let mut read = |at: u64, count: usize| -> Option<Vec<u8>> {
        let mut bytes = vec![0; count];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    };
    let mut at = 0;
    if read(0, 4)? == b"ttcf" {
        at = u64::from(u32_at(&read(12 + 4 * u64::try_from(index).ok()?, 4)?, 0)?);
    }
    let count = u16_at(&read(at + 4, 2)?, 0)?;
    let records = read(at + 12, 16 * usize::from(count))?;
    Some(records.as_chunks::<16>().0.iter().any(|record| record.starts_with(tag)))
}
