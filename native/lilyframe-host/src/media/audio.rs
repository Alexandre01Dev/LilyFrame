//! Files of sound alone: MP3, ADTS (AAC), FLAC, WAV and Ogg (Opus, Vorbis, FLAC). Each is a run of packets found one
//! after the other in the bytes; what a packet lasts is read in it, never guessed (the renderer of a packet whose time
//! is a little wrong clicks).

use super::{Bytes, Codec, Found, Movie, SECOND, Sample, Shape, Stream, Ticks, Track, ticks};
use std::sync::Arc;

/// What a packet search found at the start of the bytes given.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// More bytes are needed to say.
    More,
    /// These bytes are none of a packet's.
    Skip(usize),
    /// A packet: its place, its length, how many of its track's samples it lasts, and the sample it starts at when it
    /// says so itself.
    Packet { from: usize, to: usize, lasts: u32, at: Option<u64> },
}

/// The largest frame of these (a FLAC's of 8 channels, 65 535 samples of 32 bits, is not met; 1 MB is).
const MAX_FRAME: usize = 1 << 20;

/// A run of frames, each with its own header.
#[derive(Clone, Debug)]
pub enum Frames {
    Mp3 { rate: u32 },
    Adts,
    Flac { fixed: u32 },
}

/// An MPEG audio frame header: its rate, channels, length in bytes and samples (Layer III, versions 1, 2 and 2.5).
pub fn mp3_header(b: &[u8]) -> Option<(u32, u16, usize, u32)> {
    let h = Bytes::new(b).u32()?;
    if h >> 21 != 0x7FF || h >> 17 & 3 != 1 {
        return None;
    }
    let version = h >> 19 & 3;
    let (bits, hz) = ((h >> 12 & 15) as usize, (h >> 10 & 3) as usize);
    if version == 1 || bits == 0 || bits == 15 || hz == 3 {
        return None;
    }
    const V1: [u32; 14] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const V2: [u32; 14] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let first = version == 3;
    let rate = [44_100, 48_000, 32_000][hz] >> if first { 0 } else if version == 2 { 1 } else { 2 };
    let kbps = if first { V1 } else { V2 }[bits - 1];
    let samples = if first { 1152 } else { 576 };
    let size = samples / 8 * kbps * 1000 / rate + (h >> 9 & 1);
    Some((rate, if h >> 6 & 3 == 3 { 1 } else { 2 }, size as usize, samples))
}

/// An ADTS frame header: its AudioSpecificConfig, rate, channels, header's length and frame's.
pub fn adts_header(b: &[u8]) -> Option<([u8; 2], u32, u16, usize, usize)> {
    let h = b.get(..7)?;
    if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 {
        return None;
    }
    let (object, hz, channels) = ((h[2] >> 6) + 1, h[2] >> 2 & 15, (h[2] & 1) << 2 | h[3] >> 6);
    let config = [object << 3 | hz >> 1, hz << 7 | channels << 3];
    let (rate, n) = super::mp4::aac_shape(&config)?;
    let head = if h[1] & 1 == 1 { 7 } else { 9 };
    let size = usize::from(h[3] & 3) << 11 | usize::from(h[4]) << 3 | usize::from(h[5]) >> 5;
    // (One AAC frame each: the only form met.)
    (size > head && h[6] & 3 == 0).then_some((config, rate, n, head, size))
}

/// A FLAC frame header (RFC 9639 §9.1): its length, its block's samples, the sample it starts at. `fixed`: the block
/// size of a stream whose blocks are all alike, whose frames give their number instead.
pub fn flac_header(b: &[u8], fixed: u32) -> Option<(usize, u32, u64)> {
    let h = b.get(..4)?;
    if h[0] != 0xFF || h[1] & 0xFE != 0xF8 || h[2] >> 4 == 0 || h[2] & 15 == 15 || h[3] >> 4 > 10 || h[3] & 1 != 0 {
        return None;
    }
    let mut at = 4;
    // (Its number, coded as UTF-8 would a character, up to 36 bits.)
    let first = *b.get(at)?;
    at += 1;
    let more = first.leading_ones() as usize;
    if more == 1 || more > 7 {
        return None;
    }
    let mut n = u64::from(first) & (0x7F >> more);
    for _ in 1..more {
        let c = *b.get(at)?;
        if c >> 6 != 2 {
            return None;
        }
        n = n << 6 | u64::from(c & 63);
        at += 1;
    }
    let block = match h[2] >> 4 {
        1 => 192,
        c @ 2..=5 => 576 << (c - 2),
        6 => {
            at += 1;
            u32::from(*b.get(at - 1)?) + 1
        }
        7 => {
            at += 2;
            u32::from(u16::from_be_bytes([*b.get(at - 2)?, *b.get(at - 1)?])) + 1
        }
        c => 256 << (c - 8),
    };
    at += match h[2] & 15 {
        12 => 1,
        13 | 14 => 2,
        _ => 0,
    };
    let crc = b.get(..at)?.iter().fold(0u8, |mut crc, &x| {
        crc ^= x;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { crc << 1 ^ 7 } else { crc << 1 };
        }
        crc
    });
    if *b.get(at)? != crc {
        return None;
    }
    let start = if h[1] & 1 == 1 { n } else { n.checked_mul(u64::from(if fixed != 0 { fixed } else { block }))? };
    Some((at + 1, block, start))
}

impl Frames {
    /// The next packet of `b`; `ended`: nothing comes after it.
    pub fn next(&self, b: &[u8], ended: bool) -> Next {
        if b.is_empty() {
            return Next::More;
        }
        // Tags around the frames: ID3v2 (its size in 7-bit bytes), ID3v1.
        if b.starts_with(b"ID3") {
            return match b.get(..10) {
                Some(h) => Next::Skip(10 + h[6..10].iter().fold(0usize, |n, &x| n << 7 | usize::from(x & 0x7F))),
                None if ended => Next::Skip(b.len()),
                None => Next::More,
            };
        }
        if b.starts_with(b"TAG") && !matches!(self, Frames::Flac { .. }) {
            return Next::Skip(128);
        }
        let short = |need: usize| if ended && b.len() < need { Next::Skip(b.len()) } else { Next::More };
        match self {
            Frames::Mp3 { rate } => match b.get(..4).map(mp3_header) {
                None => short(4),
                // (Followed by another, or by the end: the pattern alone is met in a frame's own bytes.)
                Some(Some((hz, _, size, samples))) if *rate == 0 || hz == *rate => match b.get(size..size + 4) {
                    None if !ended => Next::More,
                    None if b.len() < size => Next::Skip(b.len()),
                    Some(after) if mp3_header(after).is_none() && !after.starts_with(b"TAG") && !after.starts_with(b"ID3") => Next::Skip(1),
                    _ => Next::Packet { from: 0, to: size, lasts: samples, at: None },
                },
                _ => Next::Skip(to_sync(b)),
            },
            Frames::Adts => match b.get(..7).map(adts_header) {
                None => short(7),
                Some(Some((_, _, _, head, size))) => match b.get(size..size + 2) {
                    None if !ended => Next::More,
                    None if b.len() < size => Next::Skip(b.len()),
                    Some(after) if (after[0] != 0xFF || after[1] & 0xF6 != 0xF0) && after != b"TA" && after != b"ID" => Next::Skip(1),
                    _ => Next::Packet { from: head, to: size, lasts: 1024, at: None },
                },
                _ => Next::Skip(to_sync(b)),
            },
            Frames::Flac { fixed } => {
                if b.len() < 16 && !ended {
                    return Next::More;
                }
                let Some((head, block, at)) = flac_header(b, *fixed) else { return Next::Skip(to_sync(b)) };
                // Its end is the next frame's start: the first header that follows it in time.
                let mut from = head;
                while let Some(n) = b.get(from..).and_then(|rest| rest.iter().position(|&x| x == 0xFF)) {
                    let here = from + n;
                    if b.len() - here < 16 && !ended {
                        break;
                    }
                    if flac_header(&b[here..], *fixed).is_some_and(|(_, _, next)| next == at + u64::from(block)) {
                        return Next::Packet { from: 0, to: here, lasts: block, at: Some(at) };
                    }
                    from = here + 1;
                }
                if ended {
                    Next::Packet { from: 0, to: b.len(), lasts: block, at: Some(at) }
                } else if b.len() > MAX_FRAME {
                    Next::Skip(1)
                } else {
                    Next::More
                }
            }
        }
    }
}

/// How far the next byte that may start a frame is.
fn to_sync(b: &[u8]) -> usize {
    b[1..].iter().position(|&x| x == 0xFF).map_or(b.len(), |n| n + 1)
}

/// A Media Source's `audio/mpeg` and `audio/aac`: frames alone, their first saying what they are. Their times follow
/// each other from 0.
pub struct Raw {
    frames: Frames,
    kept: Vec<u8>,
    rate: u32,
    samples: u64,
}

impl Raw {
    pub fn new(codec: Codec) -> Raw {
        Raw { frames: if codec == Codec::Mp3 { Frames::Mp3 { rate: 0 } } else { Frames::Adts }, kept: Vec::new(), rate: 0, samples: 0 }
    }
}

/// The track a first frame says.
pub fn track_of(frames: &Frames, frame: &[u8]) -> Option<Track> {
    let (codec, setup, rate, channels) = match frames {
        Frames::Mp3 { .. } => {
            let (rate, channels, ..) = mp3_header(frame)?;
            (Codec::Mp3, Vec::new(), rate, channels)
        }
        Frames::Adts => {
            let (config, rate, channels, ..) = adts_header(frame)?;
            (Codec::Aac, config.to_vec(), rate, channels)
        }
        Frames::Flac { .. } => return None,
    };
    Some(Track { id: 1, codec, setup: setup.into(), shape: Shape::Audio { rate, channels, bits: 0 } })
}

impl Stream for Raw {
    fn push(&mut self, bytes: &[u8], found: &mut Vec<Found>) -> Result<(), String> {
        self.kept.extend_from_slice(bytes);
        let mut at = 0;
        loop {
            match self.frames.next(&self.kept[at..], false) {
                Next::More => break,
                Next::Skip(n) if n > self.kept.len() - at => break,
                Next::Skip(n) => at += n,
                Next::Packet { from, to, lasts, .. } => {
                    if self.rate == 0 {
                        let track = track_of(&self.frames, &self.kept[at..]).ok_or("no frame of that type")?;
                        let Shape::Audio { rate, .. } = track.shape else { return Err("no sound".into()) };
                        self.rate = rate;
                        found.push(Found::Movie(Movie { tracks: vec![track], duration: None }));
                        found.push(Found::Segment);
                    }
                    let time = |n: u64| ticks(n as i64, self.rate).ok_or("a time out of bounds");
                    let start = time(self.samples)?;
                    self.samples += u64::from(lasts);
                    found.push(Found::Sample(Sample { track: 0, dts: start, pts: start, duration: time(self.samples)? - start, sync: true, bytes: self.kept[at + from..at + to].into(), alpha: None }));
                    at += to;
                }
            }
        }
        self.kept.drain(..at);
        if self.kept.len() > 2 * MAX_FRAME { Err("no frame of that type".into()) } else { Ok(()) }
    }

    fn reset(&mut self) {
        self.kept.clear();
        self.samples = 0;
    }
}

/// How long each of a Vorbis stream's packets lasts (Vorbis I §4.3.8): its two block sizes, and which each mode has.
#[derive(Clone, Debug)]
pub struct VorbisPackets {
    sizes: [u32; 2],
    /// Each mode's block flag, and the bits of a packet's first byte that name the mode.
    long: Vec<bool>,
    mask: u8,
    last: Option<u32>,
}

impl VorbisPackets {
    /// From its three headers in Xiph's lacing (WebM's CodecPrivate).
    pub fn new(setup: &[u8]) -> Option<VorbisPackets> {
        let [id, _, books] = xiph_headers(setup)?;
        if id.len() < 30 || &id[..7] != b"\x01vorbis" || !books.starts_with(b"\x05vorbis") {
            return None;
        }
        let sizes = [1u32 << (id[28] & 15), 1u32 << (id[28] >> 4)];
        // The modes are the setup header's last field, and nothing before them can be skipped without decoding it:
        // read backwards from the framing bit, as every demuxer does (41 bits a mode: flag, window 0, transform 0,
        // mapping; then their count less one, in 6 bits).
        let total = books.len() * 8;
        let bit = |i: usize| -> u32 { u32::from(books[books.len() - 1 - i / 8] >> (7 - i % 8) & 1) };
        let bits = |from: usize, n: usize| (0..n).fold(0u32, |v, i| v << 1 | bit(from + i));
        let framing = (0..8).find(|&i| i < total && bit(i) == 1)? + 1;
        let (mut at, mut count, mut found) = (framing, 0usize, 0usize);
        while at + 97 <= total && count < 64 {
            if bits(at, 8) > 63 || bits(at + 8, 16) != 0 || bits(at + 24, 16) != 0 {
                break;
            }
            at += 41;
            count += 1;
            if bits(at, 6) as usize + 1 == count {
                found = count;
            }
        }
        if found == 0 {
            return None;
        }
        let mut long: Vec<bool> = (0..found).map(|i| bit(framing + i * 41 + 40) == 1).collect();
        long.reverse();
        let mask = ((1u32 << (usize::BITS - (found - 1).leading_zeros())) - 1) as u8;
        Some(VorbisPackets { sizes, long, mask, last: None })
    }

    /// How many samples a packet gives (the first after a break: none, it only primes the next).
    pub fn lasts(&mut self, packet: &[u8]) -> Option<u32> {
        let first = *packet.first()?;
        if first & 1 != 0 {
            return None;
        }
        let long = *self.long.get(usize::from(first >> 1 & self.mask))?;
        let size = self.sizes[usize::from(long)];
        let n = self.last.map_or(0, |last| (last + size) / 4);
        self.last = Some(size);
        Some(n)
    }

    pub fn restart(&mut self) {
        self.last = None;
    }
}

/// Three packets in one, the first two's lengths before them in Xiph's lacing.
pub fn xiph_headers(b: &[u8]) -> Option<[&[u8]; 3]> {
    let (&2, mut rest) = b.split_first()? else { return None };
    let mut length = || -> Option<usize> {
        let mut n = 0usize;
        loop {
            let (&x, after) = rest.split_first()?;
            rest = after;
            n += usize::from(x);
            if x != 255 {
                return Some(n);
            }
        }
    };
    let (a, c) = (length()?, length()?);
    let (first, rest) = rest.split_at_checked(a)?;
    let (second, third) = rest.split_at_checked(c)?;
    Some([first, second, third])
}

fn xiph_laced(headers: &[Vec<u8>; 3]) -> Vec<u8> {
    let mut out = vec![2];
    for h in &headers[..2] {
        out.extend(std::iter::repeat_n(255, h.len() / 255));
        out.push((h.len() % 255) as u8);
    }
    out.extend(headers.iter().flatten());
    out
}

/// An Ogg page's head (RFC 3533 §6): its flags, granule position, stream, its packets' lacing and its length whole.
#[derive(Clone, Debug)]
pub struct Page {
    pub continued: bool,
    pub granule: i64,
    pub serial: u32,
    pub lacing: Vec<u8>,
    pub head: usize,
    pub size: usize,
}

/// The page `b` starts with; Ok(None): more bytes are needed.
pub fn page(b: &[u8]) -> Result<Option<Page>, String> {
    if b.len() < 27 {
        return if b.starts_with(&b"OggS"[..b.len().min(4)]) { Ok(None) } else { Err("no Ogg page".into()) };
    }
    if !b.starts_with(b"OggS\0") {
        return Err("no Ogg page".into());
    }
    let n = usize::from(b[26]);
    let Some(lacing) = b.get(27..27 + n) else { return Ok(None) };
    let body: usize = lacing.iter().map(|&x| usize::from(x)).sum();
    let le = |at: usize| b[at..at + 8].iter().rev().fold(0u64, |v, &x| v << 8 | u64::from(x)) as i64;
    let serial = u32::from_le_bytes([b[14], b[15], b[16], b[17]]);
    Ok(Some(Page { continued: b[5] & 1 != 0, granule: le(6), serial, lacing: lacing.to_vec(), head: 27 + n, size: 27 + n + body }))
}

/// An Ogg stream of sound, page after page.
pub struct Ogg {
    serial: Option<u32>,
    headers: Vec<Vec<u8>>,
    pub track: Option<Track>,
    vorbis: Option<VorbisPackets>,
    /// The packet begun on the last page.
    partial: Vec<u8>,
    /// The sample the next packet starts at (None: after a jump, the next page's granule says it).
    at: Option<i64>,
    /// Opus's pre-skip: taken off every time.
    skip: i64,
}

impl Ogg {
    pub fn new() -> Ogg {
        Ogg { serial: None, headers: Vec::new(), track: None, vorbis: None, partial: Vec::new(), at: Some(0), skip: 0 }
    }

    pub fn rate(&self) -> u32 {
        match self.track.as_ref().map(|t| t.shape) {
            Some(Shape::Audio { rate, .. }) => rate,
            _ => 48_000,
        }
    }

    /// The pages that follow are from elsewhere in the file.
    pub fn jumped(&mut self) {
        self.at = None;
        self.partial.clear();
        if let Some(v) = &mut self.vorbis {
            v.restart();
        }
    }

    /// The sample a page ends at, as the track counts them.
    pub fn end_of(&self, p: &Page) -> Option<i64> {
        (p.granule >= 0 && Some(p.serial) == self.serial).then(|| p.granule - self.skip)
    }

    /// A page's packets: each its bytes and how many samples it lasts.
    pub fn read(&mut self, p: &Page, whole: &[u8], out: &mut Vec<Sample>) -> Result<(), String> {
        let mut body = whole.get(p.head..p.size).ok_or("a cut page")?;
        if self.serial.is_some_and(|s| s != p.serial) {
            return Ok(());
        }
        let mut packets: Vec<Vec<u8>> = Vec::new();
        if !p.continued {
            self.partial.clear();
        }
        let mut packet = std::mem::take(&mut self.partial);
        let (mut open, mut lost) = (!packet.is_empty(), p.continued && packet.is_empty());
        for &n in &p.lacing {
            let (piece, rest) = body.split_at(usize::from(n));
            body = rest;
            packet.extend_from_slice(piece);
            open = n == 255;
            if packet.len() > MAX_FRAME {
                return Err("a packet too large".into());
            }
            if !open {
                // (One whose start was on a page not read.)
                if std::mem::take(&mut lost) {
                    packet.clear();
                } else {
                    packets.push(std::mem::take(&mut packet));
                }
            }
        }
        if open && !lost {
            self.partial = packet;
        }
        let mut lasting = Vec::new();
        for packet in packets {
            if self.track.is_none() {
                self.header(p.serial, packet)?;
                continue;
            }
            let codec = self.track.as_ref().map(|t| t.codec);
            let n = match codec {
                Some(Codec::Opus) => super::webm::opus_duration(&packet).map(|d| (d / (SECOND / 48_000)) as u32),
                Some(Codec::Vorbis) => self.vorbis.as_mut().and_then(|v| v.lasts(&packet)),
                _ => flac_header(&packet, 0).map(|h| h.1),
            };
            // (Comments repeated, a packet that is none.)
            if let Some(n) = n {
                lasting.push((packet, n));
            }
        }
        if lasting.is_empty() {
            return Ok(());
        }
        let total: i64 = lasting.iter().map(|p| i64::from(p.1)).sum();
        let mut at = match self.at {
            Some(at) => at,
            None => match self.end_of(p) {
                Some(end) => (end - total).max(-self.skip),
                None => return Ok(()),
            },
        };
        let rate = self.rate();
        for (packet, n) in lasting {
            let time = |v: i64| ticks(v, rate).ok_or("a time out of bounds");
            let start = time(at)?;
            at += i64::from(n);
            out.push(Sample { track: 0, dts: start, pts: start, duration: time(at)? - start, sync: true, bytes: Arc::from(packet), alpha: None });
        }
        self.at = Some(at);
        Ok(())
    }

    fn header(&mut self, serial: u32, packet: Vec<u8>) -> Result<(), String> {
        if self.headers.is_empty() {
            // (Another stream's first page: a video's, a skeleton's. One of sound follows, or none.)
            let known = packet.starts_with(b"OpusHead") && packet.len() >= 19 || packet.starts_with(b"\x01vorbis") && packet.len() >= 30 || packet.starts_with(b"\x7FFLAC") && packet.len() >= 51;
            if !known {
                return Ok(());
            }
            self.serial = Some(serial);
        }
        self.headers.push(packet);
        let first = &self.headers[0];
        let (codec, setup, rate, channels, bits) = if first.starts_with(b"OpusHead") {
            if self.headers.len() < 2 {
                return Ok(());
            }
            self.skip = i64::from(u16::from_le_bytes([first[10], first[11]]));
            self.at = Some(-self.skip);
            (Codec::Opus, first.clone(), 48_000, u16::from(first[9]), 0)
        } else if first.starts_with(b"\x7F") {
            // (Its mapping: the native header, STREAMINFO first; then as many metadata packets as it says.)
            let more = usize::from(u16::from_be_bytes([first[7], first[8]]));
            if self.headers.len() < 1 + more {
                return if self.headers.len() < 200 { Ok(()) } else { Err("too many headers".into()) };
            }
            let info = &first[17..51];
            let (rate, channels, bits) = super::mp4::flac_shape(info).ok_or("a bad STREAMINFO")?;
            (Codec::Flac, info.to_vec(), rate, channels, bits)
        } else {
            if self.headers.len() < 3 {
                return Ok(());
            }
            let rate = u32::from_le_bytes([first[12], first[13], first[14], first[15]]);
            let channels = u16::from(first[11]);
            let all = [self.headers[0].clone(), self.headers[1].clone(), self.headers[2].clone()];
            let setup = xiph_laced(&all);
            self.vorbis = Some(VorbisPackets::new(&setup).ok_or("a bad Vorbis setup")?);
            (Codec::Vorbis, setup, rate, channels, 0)
        };
        if !(1..=8).contains(&channels) || !(4_000..=384_000).contains(&rate) {
            return Err("a sound of a shape not decoded".into());
        }
        self.track = Some(Track { id: u64::from(serial), codec, setup: setup.into(), shape: Shape::Audio { rate, channels, bits } });
        self.headers = Vec::new();
        Ok(())
    }
}

/// A WAV's format and where its samples are: (track, bytes a frame, first byte, length). Ok(None): `b` is too short to say.
pub fn wav(b: &[u8], length: Option<u64>) -> Result<Option<(Track, u32, u64, u64)>, String> {
    if b.len() < 12 {
        return Ok(None);
    }
    if !b.starts_with(b"RIFF") || &b[8..12] != b"WAVE" {
        return Err("no WAV".into());
    }
    let (mut at, mut format) = (12usize, None);
    loop {
        let Some(h) = b.get(at..at + 8) else { return Ok(None) };
        let size = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        let body = at + 8;
        match &h[..4] {
            b"fmt " => {
                let Some(f) = b.get(body..body + (size as usize).min(40)) else { return Ok(None) };
                if f.len() < 16 {
                    return Err("a cut fmt".into());
                }
                let le = |i: usize| u16::from_le_bytes([f[i], f[i + 1]]);
                // (WAVE_FORMAT_EXTENSIBLE: the format is its GUID's start.)
                let kind = if le(0) == 0xFFFE && f.len() >= 26 { le(24) } else { le(0) };
                let (channels, rate, stride, bits) = (le(2), u32::from_le_bytes([f[4], f[5], f[6], f[7]]), u32::from(le(12)), le(14));
                let right = matches!((kind, bits), (1, 8 | 16 | 24 | 32) | (3, 32));
                if !right || !(1..=8).contains(&channels) || !(4_000..=384_000).contains(&rate) || stride != u32::from(channels) * u32::from(bits) / 8 {
                    return Err("a WAV of a format not decoded".into());
                }
                let setup: &[u8] = if kind == 3 { b"f" } else { b"" };
                format = Some((Track { id: 1, codec: Codec::Pcm, setup: setup.into(), shape: Shape::Audio { rate, channels, bits } }, stride));
            }
            b"data" => {
                let (track, stride) = format.ok_or("samples without their format")?;
                // (A stream written as it was recorded says 0 or all ones: to the file's end.)
                let left = length.map_or(u64::MAX, |l| l.saturating_sub(body as u64));
                let size = if size == 0 || size == u32::MAX { left } else { u64::from(size).min(left) };
                return Ok(Some((track, stride, body as u64, size / u64::from(stride) * u64::from(stride))));
            }
            _ => {}
        }
        at = body.checked_add(size as usize + (size & 1) as usize).ok_or("a chunk too large")?;
        if at > 1 << 20 {
            return Err("a WAV whose samples are too far".into());
        }
    }
}

/// An MP3's `Xing` or `Info` frame: how many frames follow, and its table of contents.
pub fn xing(frame: &[u8]) -> Option<(Option<u32>, Option<[u8; 100]>)> {
    let first = frame.get(1)? >> 3 & 3 == 3;
    let mono = frame.get(3)? >> 6 == 3;
    let at = 4 + match (first, mono) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    let mut r = Bytes::new(frame.get(at..)?);
    if !matches!(r.take(4)?, b"Xing" | b"Info") {
        return None;
    }
    let flags = r.u32()?;
    let frames = if flags & 1 != 0 { Some(r.u32()?) } else { None };
    if flags & 2 != 0 {
        r.u32()?;
    }
    let toc = if flags & 4 != 0 { r.take(100)?.try_into().ok() } else { None };
    Some((frames, toc))
}

/// `n` of a track's samples as a time.
pub fn time(n: i64, rate: u32) -> Ticks {
    ticks(n, rate).unwrap_or(0)
}
