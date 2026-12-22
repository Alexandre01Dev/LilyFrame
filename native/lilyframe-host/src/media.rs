//! The media a page plays, whole of a platform's codecs: containers read (MP4, WebM, MP3, ADTS, WAV, Ogg), samples kept
//! by track within a budget (`buffer.rs`), pictures and sound decoded ahead of one clock (`player.rs`). A `<video src>`
//! and a Media Source go the same way: the first pulls its samples from a file it reads by pieces, the second is given
//! them by the page's scripts. A platform (FrogLight's `media/apple.rs`: VideoToolbox and AVFoundation's sample buffer
//! renderer) gives the decoders and the clock.
//!
//! Every file is hostile: each length read is checked against what is left of the box or element that holds it, each
//! count against the bytes that would carry it, and nothing is allocated from a number a file says alone.
//!
//! No socket is opened here: a page's bytes come from its own requests (its cookies, CORS and address rules), pushed by
//! its scripts' side (`src/media.js` of the JS bridge), or from a file the view checked (`video::playable`).

pub mod alpha;
pub mod audio;
pub mod buffer;
pub mod codecs;
pub mod element;
pub mod file;
pub mod film;
pub mod mp4;
pub mod player;
pub mod webm;
#[cfg(test)]
mod tests;

use std::sync::Arc;

/// A time of the media, in 1/705 600 000 s ("flicks"): a frame at 24 to 120 a second (and at those over 1.001) and a
/// sample at every usual rate fall on a whole number of them, so that samples meet without a gap of rounding.
pub type Ticks = i64;
pub const SECOND: Ticks = 705_600_000;
/// The longest time kept (some 30 years): a file's times beyond it are refused, sums of two stay far from overflow.
pub const FOREVER: Ticks = SECOND * 1_000_000_000;

/// `value` units of 1/`scale` s. None for no scale, or a time beyond `FOREVER`.
pub fn ticks(value: i64, scale: u32) -> Option<Ticks> {
    if scale == 0 {
        return None;
    }
    let (n, scale) = (i128::from(value) * i128::from(SECOND), i128::from(scale));
    let t = (if n >= 0 { n + scale / 2 } else { n - scale / 2 }) / scale;
    (t.abs() <= i128::from(FOREVER)).then_some(t as i64)
}

pub fn seconds(t: Ticks) -> f64 {
    t as f64 / SECOND as f64
}

/// A time in seconds as a script gives it: infinities and what is beyond at `FOREVER`, NaN at 0.
pub fn from_seconds(s: f64) -> Ticks {
    let t = (s * SECOND as f64).round();
    if t.is_nan() { 0 } else { t.clamp(-(FOREVER as f64), FOREVER as f64) as i64 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codec {
    H264,
    Hevc,
    Vp8,
    Vp9,
    Av1,
    Aac,
    Mp3,
    Opus,
    Vorbis,
    Flac,
    /// Little-endian PCM: integers of 8 (unsigned), 16, 24 or 32 bits, or 32-bit floats (`bits` 32, `setup` "f").
    Pcm,
}

impl Codec {
    pub fn is_video(self) -> bool {
        matches!(self, Codec::H264 | Codec::Hevc | Codec::Vp8 | Codec::Vp9 | Codec::Av1)
    }
}

/// What a track's samples are.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Its number in its file (the MP4's track_ID, the WebM's TrackNumber).
    pub id: u64,
    pub codec: Codec,
    /// What its decoder is set up with, as its container keeps it: avcC, hvcC, vpcC; the AudioSpecificConfig; OpusHead;
    /// Vorbis's three headers in Xiph's lacing; FLAC's STREAMINFO.
    pub setup: Arc<[u8]>,
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// The coded size, and the size it is shown at (its pixels square).
    Video { width: u32, height: u32, shown: (u32, u32) },
    Audio { rate: u32, channels: u16, bits: u16 },
}

impl Track {
    /// The size its pictures are shown at.
    pub fn shown(&self) -> Option<(u32, u32)> {
        match self.shape {
            Shape::Video { shown, .. } => Some(shown),
            Shape::Audio { .. } => None,
        }
    }
}

/// One coded picture, or one packet of sound.
#[derive(Clone, Debug)]
pub struct Sample {
    /// Its track, by its place in its file's list.
    pub track: usize,
    pub dts: Ticks,
    pub pts: Ticks,
    pub duration: Ticks,
    /// It is decoded without any other.
    pub sync: bool,
    pub bytes: Arc<[u8]>,
    /// Its alpha, coded apart as a picture of its own (`alpha.rs`).
    pub alpha: Option<Arc<[u8]>>,
}

impl Sample {
    /// The bytes it holds.
    pub fn weight(&self) -> usize {
        self.bytes.len() + self.alpha.as_ref().map_or(0, |a| a.len())
    }
}

/// What a file (or an initialization segment) says it holds.
#[derive(Clone, Debug, Default)]
pub struct Movie {
    pub tracks: Vec<Track>,
    /// None: not said (a live stream's).
    pub duration: Option<Ticks>,
}

/// What a stream's parser found in the bytes given.
#[derive(Debug)]
pub enum Found {
    Movie(Movie),
    /// A media segment starts (a `moof`, a cluster).
    Segment,
    Sample(Sample),
}

/// A container read as its bytes come (a Media Source's segments).
pub trait Stream: Send {
    /// Err: the bytes are not what they should be (the page's append then fails, as the standard says).
    fn push(&mut self, bytes: &[u8], found: &mut Vec<Found>) -> Result<(), String>;
    /// `abort()`: what was begun is dropped, the movie kept.
    fn reset(&mut self);
}

/// The most tracks a file may have.
pub const MAX_TRACKS: usize = 32;
/// The largest coded picture or packet.
pub const MAX_SAMPLE: usize = 16 << 20;
/// The largest side a picture is coded at (VideoToolbox's own limits are lower), and most pixels: 8K's.
pub fn allowed_picture(width: u32, height: u32) -> bool {
    crate::video::fits(width, height)
}

/// Bytes read in order, each read checked against what is left.
#[derive(Clone, Copy)]
pub struct Bytes<'a> {
    pub all: &'a [u8],
}

impl<'a> Bytes<'a> {
    pub fn new(all: &'a [u8]) -> Self {
        Bytes { all }
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.all.split_at_checked(n)?;
        self.all = rest;
        Some(head)
    }
    pub fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(|_| ())
    }
    /// A big-endian number of `n` bytes, 8 at most.
    pub fn number(&mut self, n: usize) -> Option<u64> {
        Some(self.take(n)?.iter().fold(0, |v, &b| v << 8 | u64::from(b)))
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.number(1).map(|v| v as u8)
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.number(2).map(|v| v as u16)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.number(4).map(|v| v as u32)
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.number(8)
    }
    pub fn left(&self) -> usize {
        self.all.len()
    }
}
