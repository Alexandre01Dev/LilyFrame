//! ISO base media files (ISO/IEC 14496-12): a movie's tracks and its samples, whole (`stbl`) or in fragments (`moof`).

use super::{Bytes, Codec, Found, MAX_SAMPLE, MAX_TRACKS, Movie, Sample, Shape, Stream, Ticks, Track, ticks};
use std::collections::VecDeque;
use std::sync::Arc;

/// The largest `moov` kept (a two-hour film's is some 5 MB), and the largest `moof`.
pub const MAX_MOOV: u64 = 64 << 20;
const MAX_MOOF: u64 = 8 << 20;
/// The most samples a movie lists (10 hours at 60 a second), and a fragment.
const MAX_SAMPLES: usize = 2_200_000;
const MAX_FRAGMENT: usize = 200_000;

/// A box's head: its kind, its whole size (None: to the end of the file), its head's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub kind: [u8; 4],
    pub size: Option<u64>,
    pub head: usize,
}

/// The box `b` starts with: Ok(None) when more bytes are needed to say.
pub fn head(b: &[u8]) -> Result<Option<Head>, String> {
    let mut r = Bytes::new(b);
    let (Some(size), Some(kind)) = (r.u32(), r.take(4)) else { return Ok(None) };
    let kind = [kind[0], kind[1], kind[2], kind[3]];
    let (size, head) = match size {
        0 => (None, 8),
        1 => match r.u64() {
            Some(n) => (Some(n), 16),
            None => return Ok(None),
        },
        n => (Some(u64::from(n)), 8),
    };
    if size.is_some_and(|s| s < head as u64) {
        return Err(format!("a box of {} bytes", size.unwrap_or(0)));
    }
    if !kind.iter().all(|c| (0x20..0x7F).contains(c) || *c == 0xA9) {
        return Err("no box".into());
    }
    Ok(Some(Head { kind, size, head }))
}

/// The boxes inside one: each its kind and its body, one that runs past the end left out with what follows.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let h = head(b).ok()??;
        let size = h.size.map_or(b.len(), |s| usize::try_from(s).unwrap_or(usize::MAX));
        let whole = b.get(..size)?;
        b = &b[size..];
        Some((h.kind, &whole[h.head..]))
    })
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).find(|(k, _)| k == kind).map(|(_, body)| body)
}

/// A full box's version, flags and what follows.
fn full(b: &[u8]) -> Option<(u8, u32, Bytes<'_>)> {
    let mut r = Bytes::new(b);
    let v = r.u32()?;
    Some(((v >> 24) as u8, v & 0xFF_FFFF, r))
}

/// A track as fragments need it.
#[derive(Clone, Debug)]
struct Info {
    id: u32,
    scale: u32,
    /// Taken off each time: where the edit list starts the track (the pictures' reordering delay, a sound's priming).
    shift: i64,
    /// `trex`: a fragment's defaults (duration, size, flags).
    defaults: (u32, u32, u32),
}

/// A `moov` read: the tracks this host has a name for, in the file's order, and what their fragments need.
#[derive(Clone, Debug, Default)]
pub struct Moov {
    pub movie: Movie,
    infos: Vec<Info>,
    /// Each track's samples (a file that is not in fragments).
    pub index: Vec<Vec<Entry>>,
}

/// A sample of a file's index: where it is, when, how long.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub at: u64,
    pub size: u32,
    pub sync: bool,
    pub dts: Ticks,
    pub pts: Ticks,
    pub duration: Ticks,
}

/// A `moov`'s body. `indexed`: its samples' tables too.
pub fn moov(b: &[u8], indexed: bool) -> Result<Moov, String> {
    let mut out = Moov::default();
    let mvhd = child(b, b"mvhd").and_then(full).ok_or("a moov without mvhd")?;
    let (scale, length) = clock(mvhd).ok_or("a cut mvhd")?;
    let fragments = child(b, b"mvex");
    // (A fragmented file's mvhd says 0, its mehd the whole; neither: not known.)
    let length = fragments.and_then(|m| child(m, b"mehd")).and_then(full).and_then(|(v, _, mut r)| r.number(if v == 1 { 8 } else { 4 })).unwrap_or(length);
    out.movie.duration = (length != 0 && length != u64::from(u32::MAX) && length != u64::MAX)
        .then(|| i64::try_from(length).ok().and_then(|l| ticks(l, scale)))
        .flatten();
    let mut encrypted = false;
    for (kind, trak) in boxes(b) {
        if &kind != b"trak" {
            continue;
        }
        if out.movie.tracks.len() >= MAX_TRACKS {
            return Err("too many tracks".into());
        }
        match track(trak, scale) {
            Ok((t, mut info)) => {
                info.defaults = fragments.map_or((0, 0, 0), |m| trex(m, info.id));
                out.index.push(if indexed { samples(trak, &info)? } else { Vec::new() });
                out.movie.tracks.push(t);
                out.infos.push(info);
            }
            Err(Skip::Encrypted) => encrypted = true,
            Err(Skip::Other) => {}
            Err(Skip::Bad(why)) => return Err(why.into()),
        }
    }
    if out.movie.tracks.is_empty() {
        return Err(if encrypted { "encrypted".into() } else { "no track this host knows".into() });
    }
    Ok(out)
}

/// mvhd's and mdhd's timescale and duration.
fn clock((version, _, mut r): (u8, u32, Bytes)) -> Option<(u32, u64)> {
    let wide = version == 1;
    r.skip(if wide { 16 } else { 8 })?;
    let scale = r.u32()?;
    let length = r.number(if wide { 8 } else { 4 })?;
    (scale != 0).then_some((scale, length))
}

fn trex(mvex: &[u8], id: u32) -> (u32, u32, u32) {
    for (kind, b) in boxes(mvex) {
        if &kind == b"trex"
            && let Some((_, _, mut r)) = full(b)
            && r.u32() == Some(id)
        {
            let _ = r.u32();
            return (r.u32().unwrap_or(0), r.u32().unwrap_or(0), r.u32().unwrap_or(0));
        }
    }
    (0, 0, 0)
}

enum Skip {
    /// A track of another kind (text, a hint), or of a codec without a name here.
    Other,
    Encrypted,
    Bad(&'static str),
}

fn track(trak: &[u8], movie_scale: u32) -> Result<(Track, Info), Skip> {
    let bad = Skip::Bad;
    let (version, _, mut r) = child(trak, b"tkhd").and_then(full).ok_or(bad("a track without tkhd"))?;
    r.skip(if version == 1 { 16 } else { 8 }).ok_or(bad("a cut tkhd"))?;
    let id = r.u32().ok_or(bad("a cut tkhd"))?;
    let mdia = child(trak, b"mdia").ok_or(bad("a track without mdia"))?;
    let (scale, _) = child(mdia, b"mdhd").and_then(full).and_then(clock).ok_or(bad("a track without mdhd"))?;
    let handler = child(mdia, b"hdlr").and_then(full).and_then(|(_, _, mut r)| {
        r.skip(4)?;
        r.take(4)
    });
    let video = match handler {
        Some(b"vide") => true,
        Some(b"soun") => false,
        _ => return Err(Skip::Other),
    };
    let stbl = child(mdia, b"minf").and_then(|m| child(m, b"stbl")).ok_or(bad("a track without stbl"))?;
    let stsd = child(stbl, b"stsd").and_then(full).ok_or(bad("a track without stsd"))?.2;
    let entries = stsd.all.get(4..).ok_or(bad("a cut stsd"))?;
    // (The first description alone: a file whose track changes codec midway plays its first part.)
    let (kind, entry) = boxes(entries).next().ok_or(bad("an empty stsd"))?;
    let (codec, setup, shape) = if video { picture_entry(&kind, entry)? } else { sound_entry(&kind, entry)? };
    // The edit list: an empty edit first delays the track, the first real one says where it starts.
    let mut shift = 0i64;
    if let Some((version, _, mut r)) = child(trak, b"edts").and_then(|e| child(e, b"elst")).and_then(full) {
        let n = r.u32().unwrap_or(0).min(1024);
        for _ in 0..n {
            let wide = if version == 1 { 8 } else { 4 };
            let (Some(length), Some(start)) = (r.number(wide), r.number(wide)) else { break };
            let start = if version == 1 { start as i64 } else { i64::from(start as u32 as i32) };
            let _ = r.u32();
            if start == -1 {
                // (In the movie's scale, the track's times in its own.)
                let delay = i128::from(length) * i128::from(scale) / i128::from(movie_scale);
                shift = shift.saturating_sub(i64::try_from(delay).unwrap_or(0));
                continue;
            }
            shift = shift.saturating_add(start.max(0));
            break;
        }
    }
    Ok((Track { id: u64::from(id), codec, setup: setup.into(), shape }, Info { id, scale, shift, defaults: (0, 0, 0) }))
}

fn picture_entry(kind: &[u8; 4], b: &[u8]) -> Result<(Codec, Vec<u8>, Shape), Skip> {
    let (codec, config) = match kind {
        b"avc1" | b"avc3" => (Codec::H264, b"avcC"),
        b"hvc1" | b"hev1" => (Codec::Hevc, b"hvcC"),
        b"vp09" => (Codec::Vp9, b"vpcC"),
        b"vp08" => (Codec::Vp8, b"vpcC"),
        b"av01" => (Codec::Av1, b"av1C"),
        b"encv" => return Err(Skip::Encrypted),
        _ => return Err(Skip::Other),
    };
    let bad = Skip::Bad("a cut picture description");
    let mut r = Bytes::new(b);
    let (Some(()), Some(width), Some(height), Some(())) = (r.skip(24), r.u16(), r.u16(), r.skip(50)) else { return Err(bad) };
    let (width, height) = (u32::from(width), u32::from(height));
    if !super::allowed_picture(width, height) {
        return Err(Skip::Bad("a picture of a size not decoded"));
    }
    let inner = r.all;
    let setup = child(inner, config).ok_or(Skip::Bad("a picture without its codec's configuration"))?.to_vec();
    let mut shown = (width, height);
    if let Some(pasp) = child(inner, b"pasp") {
        let mut p = Bytes::new(pasp);
        if let (Some(h), Some(v)) = (p.u32(), p.u32())
            && h > 0
            && v > 0
        {
            let wide = (u64::from(width) * u64::from(h) + u64::from(v) / 2) / u64::from(v);
            if let Ok(w) = u32::try_from(wide)
                && super::allowed_picture(w, height)
            {
                shown.0 = w;
            }
        }
    }
    Ok((codec, setup, Shape::Video { width, height, shown }))
}

fn sound_entry(kind: &[u8; 4], b: &[u8]) -> Result<(Codec, Vec<u8>, Shape), Skip> {
    let bad = || Skip::Bad("a cut sound description");
    let mut r = Bytes::new(b);
    r.skip(8).ok_or_else(bad)?;
    let version = r.u16().ok_or_else(bad)?;
    r.skip(6).ok_or_else(bad)?;
    let (mut channels, mut bits) = (r.u16().ok_or_else(bad)?, r.u16().ok_or_else(bad)?);
    r.skip(4).ok_or_else(bad)?;
    let mut rate = r.u32().ok_or_else(bad)? >> 16;
    // (QuickTime's longer descriptions.)
    r.skip(match version {
        1 => 16,
        2 => 36,
        _ => 0,
    })
    .ok_or_else(bad)?;
    let inner = r.all;
    let (codec, setup) = match kind {
        b"mp4a" => {
            // (QuickTime keeps the esds in a `wave`.)
            let esds = child(inner, b"esds").or_else(|| child(inner, b"wave").and_then(|w| child(w, b"esds"))).ok_or(Skip::Bad("mp4a without esds"))?;
            let (object, config) = esds.get(4..).and_then(decoder_config).ok_or(Skip::Bad("a cut esds"))?;
            match object {
                0x40 | 0x66..=0x68 => {
                    if let Some((r, c)) = aac_shape(&config) {
                        (rate, channels) = (r, c);
                    }
                    (Codec::Aac, config)
                }
                0x69 | 0x6B => (Codec::Mp3, Vec::new()),
                _ => return Err(Skip::Other),
            }
        }
        b".mp3" => (Codec::Mp3, Vec::new()),
        b"Opus" => {
            let mut d = Bytes::new(child(inner, b"dOps").ok_or(Skip::Bad("Opus without dOps"))?);
            let cut = || Skip::Bad("a cut dOps");
            let (_, n, skip, hz, gain) = (d.u8().ok_or_else(cut)?, d.u8().ok_or_else(cut)?, d.u16().ok_or_else(cut)?, d.u32().ok_or_else(cut)?, d.u16().ok_or_else(cut)?);
            // (OpusHead, as Ogg and WebM keep it: little-endian.)
            let mut h = b"OpusHead\x01".to_vec();
            h.push(n);
            h.extend(skip.to_le_bytes());
            h.extend(hz.to_le_bytes());
            h.extend(gain.to_le_bytes());
            h.extend(d.all.iter().take(2 + 255));
            (rate, channels) = (48_000, u16::from(n));
            (Codec::Opus, h)
        }
        b"fLaC" => {
            let d = child(inner, b"dfLa").ok_or(Skip::Bad("fLaC without dfLa"))?;
            // (Its version, then the metadata blocks: STREAMINFO first, 34 bytes.)
            let info = d.get(8..42).ok_or(Skip::Bad("a cut dfLa"))?;
            let shape = flac_shape(info).ok_or(Skip::Bad("a bad STREAMINFO"))?;
            (rate, channels, bits) = shape;
            (Codec::Flac, info.to_vec())
        }
        b"enca" => return Err(Skip::Encrypted),
        _ => return Err(Skip::Other),
    };
    if !(1..=8).contains(&channels) || !(4_000..=384_000).contains(&rate) {
        return Err(Skip::Bad("a sound of a shape not decoded"));
    }
    Ok((codec, setup, Shape::Audio { rate, channels, bits }))
}

/// An `esds` body: its decoder's object type and DecoderSpecificInfo (14496-1 §7.2.6).
fn decoder_config(b: &[u8]) -> Option<(u8, Vec<u8>)> {
    fn descriptor<'a>(r: &mut Bytes<'a>) -> Option<(u8, &'a [u8])> {
        let tag = r.u8()?;
        let mut n = 0usize;
        for _ in 0..4 {
            let b = r.u8()?;
            n = n << 7 | usize::from(b & 0x7F);
            if b & 0x80 == 0 {
                break;
            }
        }
        Some((tag, r.take(n.min(r.left()))?))
    }
    let (3, es) = descriptor(&mut Bytes::new(b))? else { return None };
    let mut r = Bytes::new(es);
    r.skip(2)?;
    let flags = r.u8()?;
    if flags & 0x80 != 0 {
        r.skip(2)?;
    }
    if flags & 0x40 != 0 {
        let n = r.u8()?;
        r.skip(usize::from(n))?;
    }
    if flags & 0x20 != 0 {
        r.skip(2)?;
    }
    let (4, config) = descriptor(&mut r)? else { return None };
    let mut r = Bytes::new(config);
    let object = r.u8()?;
    r.skip(12)?;
    let info = descriptor(&mut r).filter(|d| d.0 == 5).map(|d| d.1.to_vec()).unwrap_or_default();
    Some((object, info))
}

/// An AudioSpecificConfig's rate and channels (14496-3 §1.6.2.1); with explicit SBR, the rate it is played at.
pub fn aac_shape(config: &[u8]) -> Option<(u32, u16)> {
    const RATES: [u32; 13] = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];
    let mut at = 0usize;
    let mut bits = |n: usize| -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | u32::from(config.get(at / 8)? >> (7 - at % 8) & 1);
            at += 1;
        }
        Some(v)
    };
    let mut object = bits(5)?;
    if object == 31 {
        object = 32 + bits(6)?;
    }
    let frequency = |bits: &mut dyn FnMut(usize) -> Option<u32>| match bits(4)? {
        15 => bits(24),
        i => RATES.get(i as usize).copied(),
    };
    let mut rate = frequency(&mut bits)?;
    let channels = match bits(4)? {
        n @ 1..=6 => n as u16,
        7 => 8,
        // (Said by the stream's own elements: two, the most usual.)
        _ => 2,
    };
    if object == 5 || object == 29 {
        rate = frequency(&mut bits)?;
    }
    Some((rate, channels))
}

/// STREAMINFO's rate, channels and bits.
pub fn flac_shape(info: &[u8]) -> Option<(u32, u16, u16)> {
    let v = Bytes::new(info.get(10..)?).u64()?;
    let (rate, channels, bits) = ((v >> 44) as u32, (v >> 41 & 7) as u16 + 1, (v >> 36 & 31) as u16 + 1);
    (rate > 0).then_some((rate, channels, bits))
}

/// A track's samples from its tables: how long each is (stts), its picture's delay (ctts), its size (stsz), its chunk
/// and place in it (stsc, stco), whether it stands alone (stss).
fn samples(trak: &[u8], info: &Info) -> Result<Vec<Entry>, String> {
    let stbl = child(trak, b"mdia").and_then(|m| child(m, b"minf")).and_then(|m| child(m, b"stbl")).ok_or("no stbl")?;
    let table = |kind: &[u8; 4]| child(stbl, kind).and_then(full);
    let sizes: Vec<u32> = if let Some((_, _, mut r)) = table(b"stsz") {
        let (one, n) = (r.u32().ok_or("a cut stsz")?, r.u32().ok_or("a cut stsz")? as usize);
        if n > MAX_SAMPLES {
            return Err("too many samples".into());
        }
        if one != 0 { vec![one; n] } else { r.all.chunks_exact(4).take(n).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect() }
    } else if let Some((_, _, mut r)) = table(b"stz2") {
        let (width, n) = (r.u32().ok_or("a cut stz2")? & 0xFF, r.u32().ok_or("a cut stz2")? as usize);
        match width {
            8 => r.all.iter().take(n.min(MAX_SAMPLES)).map(|&b| u32::from(b)).collect(),
            16 => r.all.chunks_exact(2).take(n.min(MAX_SAMPLES)).map(|c| u32::from(u16::from_be_bytes([c[0], c[1]]))).collect(),
            _ => return Err("a stz2 of another width".into()),
        }
    } else {
        // (A file in fragments has none.)
        return Ok(Vec::new());
    };
    let wide = child(stbl, b"co64");
    let chunks: Vec<u64> = match (wide.or_else(|| child(stbl, b"stco")).and_then(full), wide.is_some()) {
        (Some((_, _, r)), true) => r.all.get(4..).unwrap_or(&[]).chunks_exact(8).map(|c| Bytes::new(c).u64().unwrap_or(0)).collect(),
        (Some((_, _, r)), false) => r.all.get(4..).unwrap_or(&[]).chunks_exact(4).map(|c| u64::from(Bytes::new(c).u32().unwrap_or(0))).collect(),
        (None, _) => return if sizes.is_empty() { Ok(Vec::new()) } else { Err("samples without chunks".into()) },
    };
    let triples: Vec<(u32, u32)> = table(b"stsc")
        .and_then(|(_, _, r)| r.all.get(4..).map(|b| b.chunks_exact(12).map(|c| (u32::from_be_bytes([c[0], c[1], c[2], c[3]]), u32::from_be_bytes([c[4], c[5], c[6], c[7]]))).collect()))
        .unwrap_or_default();
    // Counted runs, one value for each sample.
    struct Runs<'a>(Bytes<'a>, u32, u32);
    impl Runs<'_> {
        fn next(&mut self) -> Option<u32> {
            while self.1 == 0 {
                (self.1, self.2) = (self.0.u32()?, self.0.u32()?);
            }
            self.1 -= 1;
            Some(self.2)
        }
    }
    let runs = |kind| table(kind).map(|(_, _, mut r)| {
        let _ = r.u32();
        Runs(r, 0, 0)
    });
    let (mut lengths, mut delays) = (runs(b"stts").ok_or("samples without times")?, runs(b"ctts"));
    let stss = table(b"stss").map(|(_, _, r)| r.all.get(4..).unwrap_or(&[]).chunks_exact(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])));
    let (every, mut syncs) = (stss.is_none(), stss.into_iter().flatten().peekable());
    let mut out: Vec<Entry> = Vec::with_capacity(sizes.len());
    let (mut run, mut dts, mut n) = (0usize, 0i64, 0usize);
    'chunks: for (c, &start) in chunks.iter().enumerate() {
        while triples.get(run + 1).is_some_and(|t| t.0 as usize <= c + 1) {
            run += 1;
        }
        let per = triples.get(run).map_or(0, |t| t.1);
        let mut at = start;
        for _ in 0..per {
            let Some(&size) = sizes.get(n) else { break 'chunks };
            // (The last run goes on when the table is short.)
            let length = lengths.next().unwrap_or(lengths.2);
            let delay = delays.as_mut().and_then(Runs::next).unwrap_or(0) as i32;
            n += 1;
            while syncs.peek().is_some_and(|&s| (s as usize) < n) {
                syncs.next();
            }
            let sync = every || syncs.peek() == Some(&(n as u32));
            let time = |v: i64| ticks(v.saturating_sub(info.shift), info.scale).ok_or("a time out of bounds");
            if size as usize <= MAX_SAMPLE {
                out.push(Entry {
                    at,
                    size,
                    sync,
                    dts: time(dts)?,
                    pts: time(dts.saturating_add(i64::from(delay)))?,
                    duration: ticks(i64::from(length), info.scale).ok_or("a time out of bounds")?,
                });
            }
            dts = dts.saturating_add(i64::from(length));
            at = at.saturating_add(u64::from(size));
        }
    }
    Ok(out)
}

/// A fragment's sample, before its bytes are there.
#[derive(Clone, Copy, Debug)]
struct Awaited {
    track: usize,
    entry: Entry,
}

/// A `moof`'s samples: `at` its own place in the file. `next`: each track's next decode time, when a fragment does not
/// say its own.
fn moof(b: &[u8], at: u64, infos: &[Info], next: &mut [i64]) -> Result<Vec<Awaited>, String> {
    let mut out = Vec::new();
    for (kind, traf) in boxes(b) {
        if &kind != b"traf" {
            continue;
        }
        let (_, flags, mut r) = child(traf, b"tfhd").and_then(full).ok_or("a traf without tfhd")?;
        let id = r.u32().ok_or("a cut tfhd")?;
        // (A track this host does not play.)
        let Some(track) = infos.iter().position(|i| i.id == id) else { continue };
        let info = &infos[track];
        let mut field = |bit: u32, n: usize| -> Result<Option<u64>, String> {
            if flags & bit == 0 { Ok(None) } else { r.number(n).map(Some).ok_or_else(|| "a cut tfhd".into()) }
        };
        let base = field(1, 8)?.unwrap_or(at);
        field(2, 4)?;
        let length = field(8, 4)?.map_or(info.defaults.0, |v| v as u32);
        let size = field(0x10, 4)?.map_or(info.defaults.1, |v| v as u32);
        let sample_flags = field(0x20, 4)?.map_or(info.defaults.2, |v| v as u32);
        if let Some((version, _, mut r)) = child(traf, b"tfdt").and_then(full) {
            let t = r.number(if version == 1 { 8 } else { 4 }).ok_or("a cut tfdt")?;
            next[track] = i64::try_from(t).map_err(|_| "a time out of bounds")?;
        }
        let mut place = base;
        for (kind, trun) in boxes(traf) {
            if &kind != b"trun" {
                continue;
            }
            let (_, flags, mut r) = full(trun).ok_or("a cut trun")?;
            let n = r.u32().ok_or("a cut trun")? as usize;
            if flags & 1 != 0 {
                let offset = r.u32().ok_or("a cut trun")? as i32;
                place = base.checked_add_signed(i64::from(offset)).ok_or("a sample before its file")?;
            }
            let first = if flags & 4 != 0 { Some(r.u32().ok_or("a cut trun")?) } else { None };
            if out.len() + n > MAX_FRAGMENT {
                return Err("too many samples".into());
            }
            for i in 0..n {
                let mut field = |bit: u32, default: u32| if flags & bit == 0 { Some(default) } else { r.u32() };
                let cut = "a cut trun";
                let length = field(0x100, length).ok_or(cut)?;
                let size = field(0x200, size).ok_or(cut)?;
                let own = field(0x400, if i == 0 { first.unwrap_or(sample_flags) } else { sample_flags }).ok_or(cut)?;
                let delay = field(0x800, 0).ok_or(cut)? as i32;
                if size as usize > MAX_SAMPLE {
                    return Err("a sample too large".into());
                }
                let dts = next[track];
                let time = |v: i64| ticks(v.saturating_sub(info.shift), info.scale).ok_or("a time out of bounds");
                out.push(Awaited {
                    track,
                    entry: Entry {
                        at: place,
                        size,
                        // sample_is_non_sync_sample
                        sync: own & 0x1_0000 == 0,
                        dts: time(dts)?,
                        pts: time(dts.saturating_add(i64::from(delay)))?,
                        duration: ticks(i64::from(length), info.scale).ok_or("a time out of bounds")?,
                    },
                });
                next[track] = dts.saturating_add(i64::from(length));
                place = place.checked_add(u64::from(size)).ok_or("a sample past its file")?;
            }
        }
    }
    Ok(out)
}

/// When a fragment starts: its first picture, or its first sound in a film without pictures.
pub fn fragment_start(body: &[u8], at: u64, moov: &Moov) -> Option<Ticks> {
    let mut next = vec![0; moov.infos.len()];
    let list = moof(body, at, &moov.infos, &mut next).ok()?;
    let main = moov.movie.tracks.iter().position(|t| t.codec.is_video()).unwrap_or(0);
    list.iter().filter(|a| a.track == main).map(|a| a.entry.pts).min()
}

/// A `sidx`'s segments: each when it starts and where, the first at `at` (the box's end) and what it says over it. None
/// for one that lists other indexes.
pub fn sidx(body: &[u8], at: u64) -> Option<Vec<(Ticks, u64)>> {
    let (version, _, mut r) = full(body)?;
    r.u32()?;
    let scale = r.u32()?;
    let wide = if version == 0 { 4 } else { 8 };
    let (start, first) = (r.number(wide)?, r.number(wide)?);
    let n = r.u32()? & 0xFFFF;
    let (mut time, mut place) = (i64::try_from(start).ok()?, at.checked_add(first)?);
    let mut out = Vec::new();
    for _ in 0..n {
        let (size, length) = (r.u32()?, r.u32()?);
        r.u32()?;
        if size >> 31 != 0 {
            return None;
        }
        out.push((ticks(time, scale)?, place));
        time = time.checked_add(i64::from(length))?;
        place = place.checked_add(u64::from(size))?;
    }
    (!out.is_empty()).then_some(out)
}

/// A fragmented file read as its bytes come.
#[derive(Default)]
pub struct Fragments {
    /// The bytes not read yet, and the place of the first in the stream.
    kept: Vec<u8>,
    at: u64,
    /// The bytes that follow and that nobody wants (a box of another kind, the rest of an `mdat`).
    skip: u64,
    moov: Option<Moov>,
    next: Vec<i64>,
    awaited: VecDeque<Awaited>,
    /// Where the `mdat` being read ends (None: to the end of the stream).
    mdat: Option<Option<u64>>,
}

impl Fragments {
    /// One whose movie was read already (a file's, `file.rs`), its next bytes those at `at`.
    pub fn after(moov: Moov, at: u64) -> Fragments {
        Fragments { next: vec![0; moov.infos.len()], moov: Some(moov), at, ..Fragments::default() }
    }

    fn drop_to(&mut self, n: usize) {
        self.kept.drain(..n);
        self.at += n as u64;
    }

    /// The awaited samples whose bytes are there.
    fn samples(&mut self, found: &mut Vec<Found>) -> Result<(), String> {
        let mut read = 0usize;
        while let Some(a) = self.awaited.front() {
            let e = a.entry;
            let Some(from) = e.at.checked_sub(self.at).map(|n| n as usize) else { return Err("a sample before its mdat".into()) };
            let end = from.saturating_add(e.size as usize);
            if end > self.kept.len() {
                // (What precedes it is wanted by none: they come in the file's order.)
                read = read.max(from.min(self.kept.len()));
                break;
            }
            found.push(Found::Sample(Sample { track: a.track, dts: e.dts, pts: e.pts, duration: e.duration, sync: e.sync, bytes: Arc::from(&self.kept[from..end]), alpha: None }));
            read = end;
            self.awaited.pop_front();
        }
        if self.awaited.is_empty() {
            read = read.max(self.kept.len().min(self.mdat.flatten().map_or(usize::MAX, |end| end.saturating_sub(self.at) as usize)));
        }
        self.drop_to(read);
        Ok(())
    }
}

impl Stream for Fragments {
    fn push(&mut self, mut bytes: &[u8], found: &mut Vec<Found>) -> Result<(), String> {
        loop {
            if self.skip > 0 {
                let n = self.skip.min(bytes.len() as u64);
                bytes = &bytes[n as usize..];
                self.skip -= n;
                self.at += n;
                if self.skip > 0 {
                    return Ok(());
                }
            }
            self.kept.extend_from_slice(bytes);
            bytes = &[];
            if let Some(end) = self.mdat {
                self.samples(found)?;
                match end {
                    Some(end) if self.at >= end => self.mdat = None,
                    Some(end) if self.awaited.is_empty() => {
                        self.skip = end - self.at;
                        self.mdat = None;
                        // (`samples` kept nothing before the end: all that is left belongs to it.)
                        debug_assert!(self.kept.is_empty());
                        return Ok(());
                    }
                    Some(end) if self.awaited.front().is_some_and(|a| a.entry.at.saturating_add(u64::from(a.entry.size)) > end) => return Err("a sample past its mdat".into()),
                    _ => return Ok(()),
                }
                continue;
            }
            let Some(h) = head(&self.kept)? else { return Ok(()) };
            let limit = match &h.kind {
                b"moov" => MAX_MOOV,
                b"moof" => MAX_MOOF,
                b"mdat" => {
                    if self.moov.is_none() {
                        return Err("media before its movie".into());
                    }
                    self.mdat = Some(h.size.map(|s| self.at.saturating_add(s)));
                    self.drop_to(h.head);
                    if self.awaited.is_empty() {
                        // (Nothing announced in it.)
                        let Some(size) = h.size else { return Err("an mdat without end".into()) };
                        let rest = size - h.head as u64;
                        let here = rest.min(self.kept.len() as u64);
                        self.drop_to(here as usize);
                        (self.mdat, self.skip) = (None, rest - here);
                    }
                    if self.skip > 0 {
                        return Ok(());
                    }
                    continue;
                }
                _ => {
                    let size = h.size.ok_or("a box without end")?;
                    let here = size.min(self.kept.len() as u64);
                    self.drop_to(here as usize);
                    self.skip = size - here;
                    if self.skip > 0 {
                        return Ok(());
                    }
                    continue;
                }
            };
            let size = h.size.filter(|s| *s <= limit).ok_or("a box too large")? as usize;
            if self.kept.len() < size {
                return Ok(());
            }
            let body = &self.kept[h.head..size];
            if &h.kind == b"moov" {
                let m = moov(body, false)?;
                self.next = vec![0; m.infos.len()];
                self.awaited.clear();
                found.push(Found::Movie(m.movie.clone()));
                self.moov = Some(m);
            } else {
                let m = self.moov.as_ref().ok_or("a fragment before its movie")?;
                let mut list = moof(body, self.at, &m.infos, &mut self.next)?;
                // (Read in the file's order: several tracks' samples in one mdat.)
                if !list.windows(2).all(|w| w[0].entry.at <= w[1].entry.at) {
                    list.sort_by_key(|a| a.entry.at);
                }
                self.awaited = list.into();
                found.push(Found::Segment);
            }
            self.drop_to(size);
        }
    }

    fn reset(&mut self) {
        self.kept.clear();
        self.awaited.clear();
        self.mdat = None;
        self.skip = 0;
        self.at = 0;
    }
}
