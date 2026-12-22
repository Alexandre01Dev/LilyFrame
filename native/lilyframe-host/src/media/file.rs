//! A whole file played (`<video src>`): its bytes by pieces, from the page's requests or from the disk, and its samples
//! in the order its player asks for them. Nothing here waits: a step that lacks bytes says which (`Stop::Need`), and is
//! taken again once they are there.

use super::audio::{self, Frames, Next, Ogg};
use super::mp4::{self, Entry, Fragments, Moov};
use super::webm::{self, Clusters};
use super::{Codec, FOREVER, Found, Movie, SECOND, Sample, Shape, Stream, Ticks, Track, seconds, ticks};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// The bytes from here on.
    Need(u64),
    /// Nothing more is to be had of the file (its samples until there play).
    Bad(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Bad(why)
    }
}
impl From<&str> for Stop {
    fn from(why: &str) -> Stop {
        Stop::Bad(why.into())
    }
}

/// The most bytes of a web file kept before its samples are taken out of them.
const MOST_KEPT: usize = 24 << 20;
/// The longest web file a loop keeps whole. (A film of 12 MB was asked for again at each turn, 20 s: a third of what
/// playing it cost. Chromium keeps up to 32 MB of one.)
pub const MOST_LOOPED: u64 = 16 << 20;
/// A web file's `moov` or index larger than that is not asked for.
const MOST_READ: usize = 64 << 20;

/// A file's bytes.
pub enum Bytes {
    Disk { file: std::fs::File, length: u64 },
    Web(Web),
}

/// What came of a web file.
#[derive(Default)]
pub struct Web {
    pieces: Vec<Piece>,
    kept: usize,
    pub length: Option<u64>,
    /// Its pieces stay once read: a film that loops (`MOST_LOOPED`), whose next turn then asks for nothing.
    pub stays: bool,
    /// Where the last read ended, and how many there were.
    last: u64,
    reads: u64,
}

struct Piece {
    at: u64,
    bytes: Vec<u8>,
    used: u64,
    /// Read to its end.
    done: bool,
}

impl Web {
    /// Bytes that came, from `at` on.
    pub fn put(&mut self, at: u64, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.reads += 1;
        self.kept += bytes.len();
        let i = self.pieces.partition_point(|p| p.at < at);
        self.pieces.insert(i, Piece { at, bytes, used: self.reads, done: false });
        // (The piece read the longest ago goes first, never the one just come. A read larger than all that is kept,
        // a `moov`'s, is let through: `MOST_READ` bounds it.)
        while self.kept > MOST_KEPT && self.pieces.len() > 1 {
            let Some(i) = (0..self.pieces.len()).filter(|&i| self.pieces[i].at != at).min_by_key(|&i| self.pieces[i].used) else { break };
            if self.pieces[i].used + 64 > self.reads && self.kept < MOST_READ + MOST_KEPT {
                break;
            }
            self.kept -= self.pieces.remove(i).bytes.len();
        }
    }

    /// `n` bytes from `at`, fewer at the file's end.
    fn read(&mut self, at: u64, n: usize) -> Result<Vec<u8>, Stop> {
        let end = at.saturating_add(n as u64).min(self.length.unwrap_or(u64::MAX));
        let mut out = Vec::new();
        let mut from = at;
        self.reads += 1;
        while from < end {
            let Some(p) = self.pieces.iter_mut().rfind(|p| p.at <= from && p.at + p.bytes.len() as u64 > from) else { return Err(Stop::Need(from)) };
            p.used = self.reads;
            let piece = &p.bytes[(from - p.at) as usize..];
            let take = (piece.len() as u64).min(end - from) as usize;
            out.extend_from_slice(&piece[..take]);
            from += take as u64;
            p.done |= from >= p.at + p.bytes.len() as u64;
        }
        self.last = from;
        // The pieces read to their end and left: gone, but the first (a file's head is read again).
        let (reads, stays, mut gone) = (self.reads, self.stays, 0);
        self.pieces.retain(|p| {
            let keep = stays || p.at == 0 || !p.done || p.used + 64 > reads;
            gone += if keep { 0 } else { p.bytes.len() };
            keep
        });
        self.kept -= gone;
        Ok(out)
    }

    /// The first byte not there after the last read, when fewer than `ahead` follow it: worth asking for early.
    pub fn wanted(&self, ahead: u64) -> Option<u64> {
        let mut at = self.last;
        while let Some(p) = self.pieces.iter().rfind(|p| p.at <= at && p.at + p.bytes.len() as u64 > at) {
            at = p.at + p.bytes.len() as u64;
            if at >= self.last + ahead {
                return None;
            }
        }
        self.length.is_none_or(|l| at < l).then_some(at)
    }
}

impl Bytes {
    pub fn open(path: &std::path::Path) -> std::io::Result<Bytes> {
        let file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        Ok(Bytes::Disk { file, length })
    }

    pub fn length(&self) -> Option<u64> {
        match self {
            Bytes::Disk { length, .. } => Some(*length),
            Bytes::Web(w) => w.length,
        }
    }

    pub fn read(&mut self, at: u64, n: usize) -> Result<Vec<u8>, Stop> {
        if n > MOST_READ {
            return Err("a read too large".into());
        }
        match self {
            Bytes::Web(w) => w.read(at, n),
            Bytes::Disk { file, length } => {
                use std::io::{Read, Seek, SeekFrom};
                let n = (n as u64).min(length.saturating_sub(at)) as usize;
                let mut out = vec![0; n];
                file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(&mut out)).map_err(|e| Stop::Bad(e.to_string()))?;
                Ok(out)
            }
        }
    }

    /// `n` bytes from `at`, none fewer.
    fn whole(&mut self, at: u64, n: usize) -> Result<Vec<u8>, Stop> {
        let b = self.read(at, n)?;
        if b.len() == n { Ok(b) } else { Err("a cut file".into()) }
    }
}

/// A file's samples.
pub trait Demux: Send {
    fn movie(&self) -> &Movie;
    /// The next sample of track `want` or, where a file mixes them, the next of any. Ok(None): there are no more.
    fn next(&mut self, want: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop>;
    /// From the last sample that stands alone at or before `to` (or a little earlier).
    fn seek(&mut self, to: Ticks, bytes: &mut Bytes) -> Result<(), Stop>;
}

/// What a file is, by its first bytes.
pub fn open(bytes: &mut Bytes) -> Result<Box<dyn Demux>, Stop> {
    let head = bytes.read(0, 64)?;
    if head.len() < 8 {
        return Err("no media".into());
    }
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Ok(Box::new(WebM::open(bytes)?));
    }
    if head.starts_with(b"RIFF") {
        return Ok(Box::new(Wav::open(bytes)?));
    }
    if head.starts_with(b"OggS") {
        return Ok(Box::new(OggFile::open(bytes)?));
    }
    if matches!(&head[4..8], b"ftyp" | b"moov" | b"styp" | b"free" | b"mdat" | b"wide" | b"skip") {
        return open_mp4(bytes);
    }
    Ok(Box::new(FramesFile::open(bytes)?))
}

// ---- MP4 ----

fn open_mp4(bytes: &mut Bytes) -> Result<Box<dyn Demux>, Stop> {
    let mut at = 0u64;
    let mut first = None;
    for _ in 0..1000 {
        let b = bytes.read(at, 16)?;
        let Some(h) = mp4::head(&b)? else { return Err("no moov".into()) };
        let size = h.size.unwrap_or_else(|| bytes.length().unwrap_or(u64::MAX).saturating_sub(at));
        if &h.kind == b"moov" {
            if size > mp4::MAX_MOOV {
                return Err("a moov too large".into());
            }
            let body = bytes.whole(at, size as usize)?;
            let moov = mp4::moov(&body[h.head..], true)?;
            if moov.index.iter().any(|t| !t.is_empty()) {
                return Ok(Box::new(Indexed::new(moov)));
            }
            let start = first.unwrap_or(at + size);
            let stream = Fragments::after(moov.clone(), start);
            return Ok(Box::new(Fragmented { moov, stream, at: start, first: start, starts: Vec::new(), scanned: start, indexed: false, ready: VecDeque::new(), ended: false }));
        }
        if &h.kind == b"moof" {
            first.get_or_insert(at);
        }
        at = at.checked_add(size.max(8)).ok_or("a box too large")?;
    }
    Err("no moov".into())
}

/// A film's samples where its tables say.
struct Indexed {
    movie: Movie,
    index: Vec<Vec<Entry>>,
    next: Vec<usize>,
}

impl Indexed {
    fn new(moov: Moov) -> Indexed {
        let mut movie = moov.movie;
        let end = moov.index.iter().filter_map(|t| t.iter().rev().take(32).map(|e| e.pts + e.duration).max()).max();
        // (Its last sample's end, when its head says none or less.)
        movie.duration = match (movie.duration, end) {
            (Some(d), Some(e)) if e > d + SECOND => Some(e),
            (d, e) => d.or(e),
        };
        Indexed { movie, next: vec![0; moov.index.len()], index: moov.index }
    }
}

impl Demux for Indexed {
    fn movie(&self) -> &Movie {
        &self.movie
    }
    fn next(&mut self, want: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        let Some(e) = self.index.get(want).and_then(|t| t.get(self.next[want])) else { return Ok(None) };
        let b = bytes.whole(e.at, e.size as usize)?;
        self.next[want] += 1;
        Ok(Some(Sample { track: want, dts: e.dts, pts: e.pts, duration: e.duration, sync: e.sync, bytes: b.into(), alpha: None }))
    }
    fn seek(&mut self, to: Ticks, _: &mut Bytes) -> Result<(), Stop> {
        for (track, list) in self.index.iter().enumerate() {
            // (In decode order, a picture's time leads its decode time by its delay only: the last one to stand alone.)
            let near = list.partition_point(|e| e.dts <= to);
            self.next[track] = (0..near).rev().find(|&i| list[i].sync && list[i].pts <= to).unwrap_or(0);
        }
        Ok(())
    }
}

/// A film in fragments: read on from one to the next.
struct Fragmented {
    moov: Moov,
    stream: Fragments,
    at: u64,
    first: u64,
    /// Fragments' times and places met or said by a `sidx`, in order.
    starts: Vec<(Ticks, u64)>,
    /// How far the file was looked through for them.
    scanned: u64,
    indexed: bool,
    ready: VecDeque<Sample>,
    ended: bool,
}

/// How much of a file is read at a time.
const STEP: usize = 64 << 10;

impl Demux for Fragmented {
    fn movie(&self) -> &Movie {
        &self.moov.movie
    }
    fn next(&mut self, _: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        loop {
            if let Some(s) = self.ready.pop_front() {
                return Ok(Some(s));
            }
            if self.ended {
                return Ok(None);
            }
            let b = bytes.read(self.at, STEP)?;
            self.ended = b.is_empty();
            let mut found = Vec::new();
            self.stream.push(&b, &mut found)?;
            self.at += b.len() as u64;
            self.ready.extend(found.into_iter().filter_map(|f| if let Found::Sample(s) = f { Some(s) } else { None }));
        }
    }
    fn seek(&mut self, to: Ticks, bytes: &mut Bytes) -> Result<(), Stop> {
        // The fragments from where they were last looked for, their heads alone read, until one starts later.
        while !self.indexed && self.starts.last().is_none_or(|s| s.0 <= to) {
            let b = bytes.read(self.scanned, 16)?;
            let Some(h) = mp4::head(&b)? else { break };
            let size = h.size.unwrap_or(u64::MAX).max(8);
            if &h.kind == b"moof" && size <= 8 << 20 {
                let body = bytes.whole(self.scanned, size as usize)?;
                if let Some(t) = mp4::fragment_start(&body[h.head..], self.scanned, &self.moov) {
                    self.starts.push((t, self.scanned));
                }
            } else if &h.kind == b"sidx" && size <= 8 << 20 {
                let body = bytes.whole(self.scanned, size as usize)?;
                if let Some(all) = mp4::sidx(&body[h.head..], self.scanned + size) {
                    self.starts = all;
                    self.indexed = true;
                    break;
                }
            }
            let Some(next) = self.scanned.checked_add(size) else { break };
            self.scanned = next;
        }
        let at = self.starts.iter().rev().find(|s| s.0 <= to).map_or(self.first, |s| s.1);
        self.stream = Fragments::after(self.moov.clone(), at);
        (self.at, self.ended) = (at, false);
        self.ready.clear();
        Ok(())
    }
}

// ---- WebM ----

struct WebM {
    head: webm::Head,
    stream: Clusters,
    at: u64,
    /// The segment's first byte, its first cluster, its cues when its SeekHead says where.
    segment: u64,
    first: u64,
    cues: Option<u64>,
    starts: Option<Vec<(Ticks, u64)>>,
    ready: VecDeque<Sample>,
    ended: bool,
}

impl WebM {
    fn open(bytes: &mut Bytes) -> Result<WebM, Stop> {
        let (mut at, mut segment, mut cues, mut starts) = (0u64, 0u64, None, None);
        let (mut head, mut known) = (webm::Head::default(), false);
        for _ in 0..1000 {
            let b = bytes.read(at, 16)?;
            let Some((id, size, n)) = webm::element(&b)? else { return Err("no cluster".into()) };
            let body = at + n as u64;
            match id {
                0x1853_8067 => {
                    segment = body;
                    at = body;
                    continue;
                }
                0x1F43_B675 => {
                    if !known {
                        return Err("a cluster before its tracks".into());
                    }
                    let stream = Clusters::after(head.clone());
                    return Ok(WebM { head, stream, at, segment, first: at, cues, starts, ready: VecDeque::new(), ended: false });
                }
                _ => {}
            }
            let size = size.ok_or("an element without a size")?;
            if matches!(id, 0x1549_A966 | 0x1654_AE6B | 0x114D_9B74 | webm::CUES) {
                if size > 16 << 20 {
                    return Err("an element too large".into());
                }
                let b = bytes.whole(body, size as usize)?;
                match id {
                    0x1549_A966 => webm::info(&b, &mut head)?,
                    0x1654_AE6B => {
                        webm::tracks(&b, &mut head)?;
                        known = true;
                    }
                    webm::CUES => starts = Some(webm::cues(&b, head.scale)),
                    _ => cues = webm::place_of(&b, webm::CUES).and_then(|p| segment.checked_add(p)),
                }
            }
            at = body.checked_add(size).ok_or("an element too large")?;
        }
        Err("no cluster".into())
    }
}

impl Demux for WebM {
    fn movie(&self) -> &Movie {
        &self.head.movie
    }
    fn next(&mut self, _: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        loop {
            if let Some(s) = self.ready.pop_front() {
                return Ok(Some(s));
            }
            if self.ended {
                return Ok(None);
            }
            let b = bytes.read(self.at, STEP)?;
            self.ended = b.is_empty();
            let mut found = Vec::new();
            self.stream.push(&b, &mut found)?;
            if self.ended {
                self.stream.flush(&mut found);
            }
            self.at += b.len() as u64;
            self.ready.extend(found.into_iter().filter_map(|f| if let Found::Sample(s) = f { Some(s) } else { None }));
        }
    }
    fn seek(&mut self, to: Ticks, bytes: &mut Bytes) -> Result<(), Stop> {
        if self.starts.is_none() {
            // (Its cues, asked for at the first seek only; a file without any is read from its start.)
            let mut list = Vec::new();
            if let Some(at) = self.cues {
                let b = bytes.read(at, 16)?;
                if let Some((webm::CUES, Some(size), n)) = webm::element(&b)?
                    && size <= 16 << 20
                {
                    list = webm::cues(&bytes.whole(at + n as u64, size as usize)?, self.head.scale);
                }
            }
            self.starts = Some(list);
        }
        let near = self.starts.iter().flatten().rev().find(|s| s.0 <= to).and_then(|s| self.segment.checked_add(s.1));
        self.at = near.unwrap_or(self.first);
        self.stream = Clusters::after(self.head.clone());
        self.ended = false;
        self.ready.clear();
        Ok(())
    }
}

// ---- Sound alone ----

/// PCM, by packets of a fiftieth of a second.
struct Wav {
    movie: Movie,
    stride: u32,
    rate: u32,
    start: u64,
    frames: u64,
    next: u64,
}

impl Wav {
    fn open(bytes: &mut Bytes) -> Result<Wav, Stop> {
        let length = bytes.length();
        let mut n = 256;
        let (track, stride, start, size) = loop {
            let b = bytes.read(0, n)?;
            match audio::wav(&b, length)? {
                Some(found) => break found,
                None if b.len() < n || n >= 1 << 20 => return Err("a WAV without samples".into()),
                None => n *= 8,
            }
        };
        let Shape::Audio { rate, .. } = track.shape else { return Err("no sound".into()) };
        let frames = size / u64::from(stride);
        let duration = i64::try_from(frames).ok().and_then(|f| ticks(f, rate));
        Ok(Wav { movie: Movie { tracks: vec![track], duration }, stride, rate, start, frames, next: 0 })
    }
}

impl Demux for Wav {
    fn movie(&self) -> &Movie {
        &self.movie
    }
    fn next(&mut self, _: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        let n = (self.frames - self.next.min(self.frames)).min(u64::from(self.rate / 50));
        if n == 0 {
            return Ok(None);
        }
        let b = bytes.read(self.start + self.next * u64::from(self.stride), (n * u64::from(self.stride)) as usize)?;
        let n = b.len() as u64 / u64::from(self.stride);
        if n == 0 {
            self.next = self.frames;
            return Ok(None);
        }
        let (pts, end) = (audio::time(self.next as i64, self.rate), audio::time((self.next + n) as i64, self.rate));
        self.next += n;
        Ok(Some(Sample { track: 0, dts: pts, pts, duration: end - pts, sync: true, bytes: b[..(n * u64::from(self.stride)) as usize].into(), alpha: None }))
    }
    fn seek(&mut self, to: Ticks, _: &mut Bytes) -> Result<(), Stop> {
        let n = (seconds(to.max(0)) * f64::from(self.rate)) as u64;
        // (On a packet's start, so that packets read again are those kept.)
        let each = u64::from(self.rate / 50).max(1);
        self.next = (n / each * each).min(self.frames);
        Ok(())
    }
}

/// MP3, ADTS or FLAC frames.
struct FramesFile {
    movie: Movie,
    frames: Frames,
    rate: u32,
    /// Where the frames start and end, how many bytes a second they take.
    first: u64,
    end: Option<u64>,
    pace: f64,
    toc: Option<[u8; 100]>,
    at: u64,
    kept: Vec<u8>,
    sample: u64,
    ended: bool,
}

impl FramesFile {
    fn open(bytes: &mut Bytes) -> Result<FramesFile, Stop> {
        let mut first = 0u64;
        let head = bytes.read(0, 10)?;
        if head.starts_with(b"ID3")
            && let Next::Skip(n) = (Frames::Adts).next(&head, false)
        {
            first = n as u64;
        }
        let b = bytes.read(first, STEP)?;
        if b.starts_with(b"fLaC") {
            return Self::flac(bytes, first, &b);
        }
        // The first frame of either kind (each is one only when another follows it).
        for frames in [Frames::Mp3 { rate: 0 }, Frames::Adts] {
            let mut at = 0;
            let found = loop {
                match frames.next(&b[at..], b.len() < STEP) {
                    Next::Skip(n) if at + n < b.len().min(16 << 10) => at += n,
                    Next::Packet { to, lasts, .. } => break Some((at, to, lasts)),
                    _ => break None,
                }
            };
            let Some((at, size, lasts)) = found else { continue };
            let frame = &b[at..at + size];
            let Some(track) = audio::track_of(&frames, frame) else { continue };
            let Shape::Audio { rate, .. } = track.shape else { continue };
            let mut file = FramesFile {
                movie: Movie { tracks: vec![track], duration: None },
                frames: if matches!(frames, Frames::Mp3 { .. }) { Frames::Mp3 { rate } } else { frames.clone() },
                rate,
                first: first + at as u64,
                end: bytes.length(),
                pace: size as f64 * f64::from(rate) / f64::from(lasts),
                toc: None,
                at: 0,
                kept: Vec::new(),
                sample: 0,
                ended: false,
            };
            if let Some((count, toc)) = audio::xing(frame) {
                // (The frame that says so is silent.)
                file.first += size as u64;
                file.toc = toc;
                file.movie.duration = count.and_then(|n| ticks(i64::from(n) * i64::from(lasts), rate)).filter(|d| *d > 0);
                if let (Some(d), Some(end)) = (file.movie.duration, file.end) {
                    file.pace = end.saturating_sub(file.first) as f64 / seconds(d);
                }
            } else {
                // Its first frames' own pace: a file at a constant rate, or near enough.
                let (mut from, mut taken, mut lasted) = (at, 0usize, 0u64);
                while let Some(rest) = b.get(from..)
                    && let Next::Packet { to, lasts, .. } = file.frames.next(rest, false)
                {
                    (from, taken, lasted) = (from + to, taken + to, lasted + u64::from(lasts));
                }
                if lasted > 0 {
                    file.pace = taken as f64 * f64::from(rate) / lasted as f64;
                }
                file.movie.duration = file.end.map(|e| super::from_seconds(e.saturating_sub(file.first) as f64 / file.pace.max(1.0)));
            }
            file.at = file.first;
            return Ok(file);
        }
        Err("no media this host knows".into())
    }

    fn flac(bytes: &mut Bytes, start: u64, b: &[u8]) -> Result<FramesFile, Stop> {
        let info: Vec<u8> = b.get(8..42).ok_or("a cut STREAMINFO")?.to_vec();
        let (rate, channels, bits) = mp4::flac_shape(&info).ok_or("a bad STREAMINFO")?;
        let (least, most) = (u32::from(info[0]) << 8 | u32::from(info[1]), u32::from(info[2]) << 8 | u32::from(info[3]));
        let samples = (u64::from(info[13] & 15) << 32) | u64::from(u32::from_be_bytes([info[14], info[15], info[16], info[17]]));
        // The metadata blocks: pictures among them, of any size, stepped over.
        let mut at = start + 4;
        for _ in 0..1000 {
            let h = bytes.whole(at, 4)?;
            at += 4 + (u64::from(h[1]) << 16 | u64::from(h[2]) << 8 | u64::from(h[3]));
            if h[0] & 0x80 != 0 {
                break;
            }
        }
        let duration = (samples > 0).then(|| ticks(samples as i64, rate)).flatten();
        let length = bytes.length();
        let pace = match (duration, length) {
            (Some(d), Some(l)) => l.saturating_sub(at) as f64 / seconds(d).max(0.001),
            _ => f64::from(rate) * f64::from(channels) * 1.5,
        };
        let track = Track { id: 1, codec: Codec::Flac, setup: info.into(), shape: Shape::Audio { rate, channels, bits } };
        let frames = Frames::Flac { fixed: if least == most { least } else { 0 } };
        Ok(FramesFile { movie: Movie { tracks: vec![track], duration }, frames, rate, first: at, end: length, pace, toc: None, at, kept: Vec::new(), sample: 0, ended: false })
    }
}

impl Demux for FramesFile {
    fn movie(&self) -> &Movie {
        &self.movie
    }
    fn next(&mut self, _: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        let mut from = 0;
        loop {
            match self.frames.next(&self.kept[from..], self.ended) {
                Next::Packet { from: head, to, lasts, at } => {
                    let start = at.unwrap_or(self.sample);
                    self.sample = start + u64::from(lasts);
                    let (pts, end) = (audio::time(start as i64, self.rate), audio::time(self.sample as i64, self.rate));
                    let b: Arc<[u8]> = self.kept[from + head..from + to].into();
                    self.kept.drain(..from + to);
                    return Ok(Some(Sample { track: 0, dts: pts, pts, duration: end - pts, sync: true, bytes: b, alpha: None }));
                }
                Next::Skip(n) if from + n <= self.kept.len() && n > 0 => from += n,
                next => {
                    if self.ended {
                        self.kept.clear();
                        return Ok(None);
                    }
                    // (A tag longer than what is kept: stepped over in the file.)
                    let over = if let Next::Skip(n) = next { (from + n - self.kept.len()) as u64 } else { 0 };
                    let b = bytes.read(self.at + over, STEP)?;
                    if over > 0 {
                        self.kept.clear();
                    } else {
                        self.kept.drain(..from);
                    }
                    from = 0;
                    self.at += over + b.len() as u64;
                    self.ended = b.is_empty();
                    self.kept.extend_from_slice(&b);
                }
            }
        }
    }
    fn seek(&mut self, to: Ticks, bytes: &mut Bytes) -> Result<(), Stop> {
        let s = seconds(to.max(0));
        if let (Frames::Flac { fixed }, Some(end)) = (&self.frames, self.end) {
            // (Its frames say their time: by halves, to the last found that starts before.)
            let want = (s * f64::from(self.rate)) as u64;
            let (mut low, mut high, mut found) = (self.first, end, self.first);
            while high.saturating_sub(low) > (STEP / 4) as u64 {
                let middle = low + (high - low) / 2;
                let b = bytes.read(middle, STEP)?;
                let frame = (0..b.len()).filter(|&i| b[i] == 0xFF).find_map(|i| {
                    // (Eight bits of check: its own next frame tells it from a chance.)
                    let (_, block, at) = audio::flac_header(&b[i..], *fixed)?;
                    let next = |j: usize| audio::flac_header(&b[j..], *fixed).is_some_and(|n| n.2 == at + u64::from(block));
                    (i + 1..b.len()).filter(|&j| b[j] == 0xFF).any(next).then_some((middle + i as u64, at))
                });
                match frame {
                    Some((place, at)) if at <= want => (low, found) = (place + 1, place),
                    _ => high = middle,
                }
            }
            (self.at, self.ended) = (found, false);
            self.kept.clear();
            return Ok(());
        }
        let whole = self.movie.duration.map(seconds).filter(|d| *d > 0.0);
        let room = self.end.map(|e| e.saturating_sub(self.first) as f64);
        let by = match (self.toc, whole, room) {
            // (Its table: for each hundredth of its time, its place in 256ths.)
            (Some(toc), Some(d), Some(room)) => {
                let i = (s / d * 100.0).clamp(0.0, 99.0);
                let (a, b) = (f64::from(toc[i as usize]), toc.get(i as usize + 1).map_or(256.0, |&x| f64::from(x)));
                (a + (b - a) * i.fract()) / 256.0 * room
            }
            _ => s * self.pace,
        };
        // (Back to a frame's time from the bytes gone over; a FLAC's frames say their own.)
        self.at = self.first + by.min(room.unwrap_or(f64::MAX)).max(0.0) as u64;
        self.sample = if self.at == self.first { 0 } else { (s * f64::from(self.rate)) as u64 };
        if let (Frames::Mp3 { .. } | Frames::Adts, true) = (&self.frames, self.sample > 0) {
            let each = if self.rate >= 32_000 && matches!(self.frames, Frames::Mp3 { .. }) { 1152 } else if matches!(self.frames, Frames::Adts) { 1024 } else { 576 };
            self.sample = self.sample / each * each;
        }
        self.kept.clear();
        self.ended = false;
        Ok(())
    }
}

/// An Ogg file of sound.
struct OggFile {
    movie: Movie,
    ogg: Ogg,
    first: u64,
    at: u64,
    ready: VecDeque<Sample>,
}

impl OggFile {
    fn open(bytes: &mut Bytes) -> Result<OggFile, Stop> {
        let mut ogg = Ogg::new();
        let (mut at, mut out) = (0u64, Vec::new());
        let first = loop {
            let Some((page, b)) = Self::page(bytes, at)? else { return Err("an Ogg without sound this host knows".into()) };
            let before = at;
            ogg.read(&page, &b, &mut out)?;
            at += page.size as u64;
            if ogg.track.is_some() {
                break if out.is_empty() { at } else { before };
            }
            if at > 4 << 20 {
                return Err("an Ogg without sound this host knows".into());
            }
        };
        // Its length: its last page's granule, when its end can be read.
        let mut duration = None;
        if let Some(length) = bytes.length() {
            let from = length.saturating_sub(STEP as u64);
            let tail = bytes.read(from, STEP)?;
            let last = (0..tail.len().saturating_sub(4)).rev().filter(|&i| tail[i..].starts_with(b"OggS")).find_map(|i| audio::page(&tail[i..]).ok().flatten().and_then(|p| ogg.end_of(&p)));
            duration = last.filter(|n| *n > 0).and_then(|n| ticks(n, ogg.rate()));
        }
        let track = ogg.track.clone().ok_or("no sound")?;
        Ok(OggFile { movie: Movie { tracks: vec![track], duration }, ogg, first, at, ready: out.into() })
    }

    fn page(bytes: &mut Bytes, at: u64) -> Result<Option<(audio::Page, Vec<u8>)>, Stop> {
        let b = bytes.read(at, 27 + 255)?;
        if b.is_empty() {
            return Ok(None);
        }
        let Some(page) = audio::page(&b)? else { return Ok(None) };
        let b = bytes.read(at, page.size)?;
        Ok((b.len() == page.size).then_some((page, b)))
    }
}

impl Demux for OggFile {
    fn movie(&self) -> &Movie {
        &self.movie
    }
    fn next(&mut self, _: usize, bytes: &mut Bytes) -> Result<Option<Sample>, Stop> {
        loop {
            if let Some(s) = self.ready.pop_front() {
                return Ok(Some(s));
            }
            let Some((page, b)) = Self::page(bytes, self.at)? else { return Ok(None) };
            let mut out = Vec::new();
            self.ogg.read(&page, &b, &mut out)?;
            self.at += page.size as u64;
            self.ready.extend(out);
        }
    }
    fn seek(&mut self, to: Ticks, bytes: &mut Bytes) -> Result<(), Stop> {
        let (Some(length), Some(duration)) = (bytes.length(), self.movie.duration) else {
            (self.at, self.ready) = (self.first, VecDeque::new());
            self.ogg.jumped();
            return Ok(());
        };
        // By halves: the last page found that ends before the time (some 20 reads for a file of an hour).
        let rate = self.ogg.rate();
        let want = to.clamp(0, duration.min(FOREVER));
        let (mut low, mut high, mut found) = (self.first, length, self.first);
        while high.saturating_sub(low) > (STEP / 16) as u64 {
            let middle = low + (high - low) / 2;
            let b = bytes.read(middle, STEP)?;
            let page = (0..b.len().saturating_sub(27)).filter(|&i| b[i..].starts_with(b"OggS")).find_map(|i| {
                let p = audio::page(&b[i..]).ok().flatten()?;
                Some((middle + i as u64, self.ogg.end_of(&p)?, p.size as u64))
            });
            match page {
                Some((at, end, size)) if ticks(end, rate).is_some_and(|t| t <= want) => (low, found) = (at + size, at + size),
                _ => high = middle,
            }
        }
        (self.at, self.ready) = (found, VecDeque::new());
        self.ogg.jumped();
        Ok(())
    }
}
