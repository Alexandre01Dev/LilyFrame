//! WebM (Matroska's elements, RFC 9559, that WebM keeps): its tracks, then its clusters' blocks, read as their bytes
//! come. A block says when it starts, not how long it lasts: each waits for the next of its track, or for its
//! cluster's end, where it lasts as long as the one before it.

use super::{Bytes, Codec, Found, MAX_SAMPLE, MAX_TRACKS, Movie, SECOND, Sample, Shape, Stream, Ticks, Track};


const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
pub const CUES: u32 = 0x1C53_BB6B;
const TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
/// The elements read whole (but blocks): their largest size.
const MAX_HEAD: u64 = 16 << 20;
/// A block's own head, over its sample.
const MAX_BLOCK: u64 = MAX_SAMPLE as u64 + 1024;

/// An element's id and size (None: not known, to the end of what holds it), and how many bytes say them. Ok(None):
/// more are needed.
pub fn element(b: &[u8]) -> Result<Option<(u32, Option<u64>, usize)>, String> {
    let Some(&first) = b.first() else { return Ok(None) };
    let n = first.leading_zeros() as usize + 1;
    if n > 4 {
        return Err("no element".into());
    }
    let Some(id) = Bytes::new(b).number(n) else { return Ok(None) };
    let Some(&second) = b.get(n) else { return Ok(None) };
    let m = second.leading_zeros() as usize + 1;
    if m > 8 {
        return Err("a size of more than eight bytes".into());
    }
    let Some(raw) = b.get(n..).and_then(|b| Bytes::new(b).number(m)) else { return Ok(None) };
    let mask = (1u64 << (7 * m)) - 1;
    let size = raw & mask;
    Ok(Some((id as u32, (size != mask).then_some(size), n + m)))
}

/// The elements inside one, one that runs past its end left out with what follows.
fn elements(mut b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    std::iter::from_fn(move || {
        let (id, size, head) = element(b).ok()??;
        let body = b.get(head..)?.get(..usize::try_from(size?).ok()?)?;
        b = &b[head + body.len()..];
        Some((id, body))
    })
}

fn child(b: &[u8], id: u32) -> Option<&[u8]> {
    elements(b).find(|e| e.0 == id).map(|e| e.1)
}

fn number(b: &[u8]) -> Option<u64> {
    (b.len() <= 8).then(|| b.iter().fold(0, |v, &x| v << 8 | u64::from(x)))
}

fn float(b: &[u8]) -> Option<f64> {
    match b.len() {
        4 => Some(f64::from(f32::from_be_bytes(b.try_into().ok()?))),
        8 => Some(f64::from_be_bytes(b.try_into().ok()?)),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

/// What a file says before its clusters.
#[derive(Clone, Debug)]
pub struct Head {
    /// Nanoseconds of one unit of its times.
    pub scale: u64,
    pub movie: Movie,
    lanes: Vec<Lane>,
}

impl Default for Head {
    fn default() -> Self {
        Head { scale: 1_000_000, movie: Movie::default(), lanes: Vec::new() }
    }
}

/// A track as its blocks are read.
#[derive(Clone, Debug)]
struct Lane {
    number: u64,
    /// DefaultDuration, when it is said.
    each: Option<Ticks>,
    /// CodecDelay (Opus's pre-skip): taken off its times.
    delay: Ticks,
    /// AlphaMode: its blocks carry their picture's alpha.
    alpha: bool,
    /// The block that waits to know how long it lasts, and how long the one before it lasted.
    waiting: Option<Sample>,
    last: Option<Ticks>,
}

fn nanos(ns: u64) -> Option<Ticks> {
    let t = u128::from(ns) * u128::from(SECOND as u64) / 1_000_000_000;
    i64::try_from(t).ok().filter(|t| *t <= super::FOREVER)
}

/// `Info`'s scale and duration.
pub fn info(b: &[u8], head: &mut Head) -> Result<(), String> {
    head.scale = child(b, 0x2A_D7B1).and_then(number).unwrap_or(1_000_000);
    if head.scale == 0 || head.scale > 1_000_000_000 {
        return Err("a bad time scale".into());
    }
    head.movie.duration = child(b, 0x4489).and_then(float).filter(|d| *d > 0.0).map(|d| super::from_seconds(d * head.scale as f64 / 1e9));
    Ok(())
}

/// `Tracks`: those this host has a name for.
pub fn tracks(b: &[u8], head: &mut Head) -> Result<(), String> {
    let mut encrypted = false;
    for (id, entry) in elements(b) {
        if id != 0xAE {
            continue;
        }
        if head.movie.tracks.len() >= MAX_TRACKS {
            return Err("too many tracks".into());
        }
        let number_of = |id| child(entry, id).and_then(number);
        // (An encrypted track, or one whose blocks are compressed: not WebM's clear media.)
        if child(entry, 0x6D80).is_some() {
            encrypted = true;
            continue;
        }
        let name = child(entry, 0x86).unwrap_or(b"");
        let private = child(entry, 0x63A2).unwrap_or(b"");
        let codec = match name {
            b"V_VP9" => Codec::Vp9,
            b"V_VP8" => Codec::Vp8,
            b"V_AV1" => Codec::Av1,
            b"A_OPUS" => Codec::Opus,
            b"A_VORBIS" => Codec::Vorbis,
            _ => continue,
        };
        let mut alpha = false;
        let shape = if codec.is_video() {
            let video = child(entry, 0xE0).ok_or("a video track without its size")?;
            let size = |id| child(video, id).and_then(number).and_then(|v| u32::try_from(v).ok());
            let (width, height) = (size(0xB0).unwrap_or(0), size(0xBA).unwrap_or(0));
            if !super::allowed_picture(width, height) {
                return Err("a picture of a size not decoded".into());
            }
            // (Its unit pixels, 0: a ratio's, 3, is no size.)
            let shown = match (size(0x54B0), size(0x54BA), size(0x54B2).unwrap_or(0)) {
                (Some(w), Some(h), 0) if super::allowed_picture(w, h) => (w, h),
                _ => (width, height),
            };
            alpha = size(0x53C0) == Some(1);
            Shape::Video { width, height, shown }
        } else {
            let audio = child(entry, 0xE1).unwrap_or(b"");
            let rate = if codec == Codec::Opus { 48_000 } else { child(audio, 0xB5).and_then(float).unwrap_or(8_000.0) as u32 };
            let channels = child(audio, 0x9F).and_then(number).unwrap_or(1);
            if !(1..=8).contains(&channels) || !(4_000..=384_000).contains(&rate) || private.is_empty() {
                return Err("a sound of a shape not decoded".into());
            }
            Shape::Audio { rate, channels: channels as u16, bits: 0 }
        };
        let track = number_of(0xD7).filter(|n| *n != 0).ok_or("a track without a number")?;
        head.movie.tracks.push(Track { id: track, codec, setup: private.into(), shape });
        head.lanes.push(Lane {
            number: track,
            each: number_of(0x23_E383).and_then(nanos).filter(|d| *d > 0),
            delay: number_of(0x56AA).and_then(nanos).unwrap_or(0),
            alpha,
            waiting: None,
            last: None,
        });
    }
    if head.movie.tracks.is_empty() {
        return Err(if encrypted { "encrypted".into() } else { "no track this host knows".into() });
    }
    Ok(())
}

/// The cues of `Cues`' body: each a time and its cluster's place in the segment, in order.
pub fn cues(b: &[u8], scale: u64) -> Vec<(Ticks, u64)> {
    let mut out: Vec<(Ticks, u64)> = elements(b)
        .filter(|e| e.0 == 0xBB)
        .filter_map(|(_, point)| {
            let time = child(point, 0xB3).and_then(number)?.checked_mul(scale).and_then(nanos)?;
            let at = child(child(point, 0xB7)?, 0xF1).and_then(number)?;
            Some((time, at))
        })
        .collect();
    out.sort_unstable();
    out
}

/// Where a `SeekHead` says an element is, from its segment's first byte.
pub fn place_of(b: &[u8], id: u32) -> Option<u64> {
    elements(b).filter(|e| e.0 == 0x4DBB).find_map(|(_, seek)| {
        let named = child(seek, 0x53AB).and_then(number)? == u64::from(id);
        if named { child(seek, 0x53AC).and_then(number) } else { None }
    })
}

/// How long an Opus packet lasts (RFC 6716 §3.1): its table-of-contents byte, and its count of frames.
pub fn opus_duration(packet: &[u8]) -> Option<Ticks> {
    let toc = *packet.first()?;
    // In 1/400 s: 2.5 ms.
    let frame = match toc >> 3 {
        c @ 0..=11 => [4, 8, 16, 24][usize::from(c & 3)],
        c @ 12..=15 => [4, 8][usize::from(c & 1)],
        c => [1, 2, 4, 8][usize::from(c & 3)],
    };
    let n = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => i64::from(packet.get(1)? & 63),
    };
    let d = frame * n;
    // (120 ms at most.)
    (1..=48).contains(&d).then(|| d * SECOND / 400)
}

/// A WebM read as its bytes come, from its EBML header or from any cluster once its head is known.
#[derive(Default)]
pub struct Clusters {
    kept: Vec<u8>,
    skip: u64,
    head: Option<Head>,
    /// The head being read: its `Info` seen, its `Tracks` not yet.
    begun: Option<Head>,
    /// The cluster's time, once read; `Some(None)` before.
    cluster: Option<Option<u64>>,
    /// How many bytes of the cluster are left (None: not said).
    left: Option<u64>,
}

impl Clusters {
    /// One whose head was read already (a file's, `file.rs`).
    pub fn after(head: Head) -> Clusters {
        Clusters { head: Some(head), ..Clusters::default() }
    }

    /// The blocks that wait for the next one of their track: given, lasting as long as the one before.
    pub fn flush(&mut self, found: &mut Vec<Found>) {
        for lane in self.head.iter_mut().flat_map(|h| &mut h.lanes) {
            if let Some(mut s) = lane.waiting.take() {
                // (24 a second, when nothing says.)
                s.duration = lane.each.or(lane.last).unwrap_or(SECOND / 24);
                found.push(Found::Sample(s));
            }
        }
    }

    fn block(head: &mut Head, cluster: u64, b: &[u8], group: Option<&[u8]>, found: &mut Vec<Found>) -> Result<(), String> {
        let n = b.first().ok_or("an empty block")?.leading_zeros() as usize + 1;
        let mut r = Bytes::new(b);
        let track = r.number(n.min(8)).ok_or("a cut block")? & ((1u64 << (7 * n.min(8))) - 1);
        let (Some(offset), Some(flags)) = (r.u16(), r.u8()) else { return Err("a cut block".into()) };
        let Some(at) = head.lanes.iter().position(|l| l.number == track) else { return Ok(()) };
        if flags & 0x06 != 0 {
            return Err("a laced block".into());
        }
        let time = i64::try_from(cluster).ok().and_then(|c| c.checked_add(i64::from(offset as i16))).filter(|t| *t >= 0).ok_or("a block before its file")?;
        let lane = &mut head.lanes[at];
        let start = (time as u64).checked_mul(head.scale).and_then(nanos).ok_or("a time out of bounds")? - lane.delay;
        let codec = head.movie.tracks[at].codec;
        let sync = !codec.is_video() || group.map_or(flags & 0x80 != 0, |g| child(g, 0xFB).is_none());
        let lasts = group.and_then(|g| child(g, 0x9B)).and_then(number);
        // (BlockAdditions, a BlockMore, its BlockAddID 1 when it is not said: the alpha's.)
        let more = group.filter(|_| lane.alpha).and_then(|g| child(g, 0x75A1)).and_then(|all| {
            elements(all).filter(|e| e.0 == 0xA6).find(|e| child(e.1, 0xEE).and_then(number).unwrap_or(1) == 1).and_then(|e| child(e.1, 0xA5))
        });
        let said = if codec == Codec::Opus { opus_duration(r.all) } else { lasts.and_then(|d| d.checked_mul(head.scale)).and_then(nanos).filter(|d| *d > 0) };
        let mut sample = Sample { track: at, dts: start, pts: start, duration: said.unwrap_or(0), sync, bytes: r.all.into(), alpha: more.map(Into::into) };
        // The one before it lasted until it (a cluster of another time apart: as long as the last did).
        if let Some(mut before) = lane.waiting.take() {
            let until = start - before.pts;
            if until > 0 && until <= 10 * SECOND {
                before.duration = until;
                lane.last = Some(until);
            } else {
                before.duration = lane.each.or(lane.last).unwrap_or(SECOND / 24);
            }
            found.push(Found::Sample(before));
        }
        if said.is_some() {
            found.push(Found::Sample(sample));
        } else {
            sample.duration = 0;
            lane.waiting = Some(sample);
        }
        Ok(())
    }

    /// Drops `n` bytes read, of the cluster when one is open.
    fn drop(&mut self, n: usize) {
        self.kept.drain(..n);
        self.count(n as u64);
    }

    fn count(&mut self, n: u64) {
        if self.cluster.is_some()
            && let Some(left) = &mut self.left
        {
            *left = left.saturating_sub(n);
        }
    }
}

impl Stream for Clusters {
    fn push(&mut self, bytes: &[u8], found: &mut Vec<Found>) -> Result<(), String> {
        let here = self.skip.min(bytes.len() as u64);
        self.skip -= here;
        self.count(here);
        self.kept.extend_from_slice(&bytes[here as usize..]);
        loop {
            if self.cluster.is_some() && self.left == Some(0) {
                (self.cluster, self.left) = (None, None);
                self.flush(found);
            }
            let Some((id, size, head)) = element(&self.kept)? else { return Ok(()) };
            match id {
                // (Their elements are read as they come. An EBML header starts another initialization segment.)
                SEGMENT => {
                    self.drop(head);
                    continue;
                }
                CLUSTER => {
                    if self.head.is_none() {
                        return Err("a cluster before its tracks".into());
                    }
                    self.drop(head);
                    if self.cluster.take().is_some() {
                        self.flush(found);
                    }
                    (self.cluster, self.left) = (Some(None), size);
                    found.push(Found::Segment);
                    continue;
                }
                _ => {}
            }
            let size = size.ok_or("an element without a size")?;
            let read = matches!(id, EBML | INFO | TRACKS) || self.cluster.is_some() && matches!(id, TIMESTAMP | SIMPLE_BLOCK | BLOCK_GROUP);
            if !read {
                // (One of a segment, after a cluster of a size not said: that cluster has ended.)
                if self.left.is_none() && matches!(id, CUES | 0x1254_C367 | 0x1043_A770 | 0x1941_A469 | 0x114D_9B74) && self.cluster.take().is_some() {
                    self.flush(found);
                }
                let whole = size.checked_add(head as u64).ok_or("an element too large")?;
                let here = whole.min(self.kept.len() as u64);
                self.drop(here as usize);
                self.skip = whole - here;
                if self.skip > 0 {
                    return Ok(());
                }
                continue;
            }
            if size > if matches!(id, SIMPLE_BLOCK | BLOCK_GROUP) { MAX_BLOCK } else { MAX_HEAD } {
                return Err("an element too large".into());
            }
            let whole = head + size as usize;
            let Some(body) = self.kept.get(head..whole) else { return Ok(()) };
            match id {
                EBML => {
                    if child(body, 0x4282).is_none_or(|d| d != b"webm" && d != b"matroska") {
                        return Err("not a WebM file".into());
                    }
                    self.cluster = None;
                    self.begun = None;
                }
                INFO => info(body, self.begun.get_or_insert_default())?,
                TRACKS => {
                    let mut h = self.begun.take().unwrap_or_default();
                    tracks(body, &mut h)?;
                    found.push(Found::Movie(h.movie.clone()));
                    self.head = Some(h);
                }
                TIMESTAMP => self.cluster = Some(Some(number(body).ok_or("a bad cluster time")?)),
                _ => {
                    let (Some(h), Some(time)) = (self.head.as_mut(), self.cluster.flatten()) else { return Err("a block before its cluster's time".into()) };
                    if id == SIMPLE_BLOCK {
                        Self::block(h, time, body, None, found)?;
                    } else if let Some(b) = child(body, 0xA1) {
                        Self::block(h, time, b, Some(body), found)?;
                    }
                }
            }
            self.drop(whole);
        }
    }

    fn reset(&mut self) {
        self.kept.clear();
        self.skip = 0;
        (self.cluster, self.left) = (None, None);
        for lane in self.head.iter_mut().flat_map(|h| &mut h.lanes) {
            lane.waiting = None;
        }
    }
}
