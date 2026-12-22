//! A Media Source's samples: what its scripts append, put on each track's time line (Media Source Extensions §3.5),
//! within a budget. Pictures are kept by group: a picture that stands alone and those decoded from it, in decode
//! order; groups follow each other by when they start. So a group taken over by another quality's never mixes with it.

use super::codecs::Segments;
use super::{Codec, FOREVER, Found, Movie, SECOND, Sample, Stream, Ticks, Track};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The most kept of a track (Chromium's: 150 MB and 12 MB): some 80 s of 1080p at 5 Mb/s, five minutes of sound.
pub const MOST_VIDEO: usize = 48 << 20;
pub const MOST_AUDIO: usize = 6 << 20;
/// What a sample costs over its bytes (a page may append millions of empty ones).
const COST: usize = 192;
/// The gap under which two samples of a track not measured yet still meet (Chromium's).
const GAP: Ticks = SECOND / 8;

pub type Ranges = Vec<(Ticks, Ticks)>;

/// A sample's place: its group's start, its decode time, its own time.
pub type Key = (Ticks, Ticks, Ticks);

#[derive(Clone, Debug)]
struct Kept {
    sample: Sample,
    /// Its group's number: two groups of one start are told apart.
    group: u64,
}

/// Where a reader is: the last sample it took, and that one's group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub key: Key,
    group: u64,
}

/// A track's samples.
#[derive(Default)]
pub struct Lane {
    all: BTreeMap<Key, Kept>,
    /// By when each is shown.
    shown: BTreeMap<Ticks, Key>,
    pub bytes: usize,
    longest: Ticks,
    groups: u64,
    /// The group appended to last.
    newest: Ticks,
    // The coded frame group being appended.
    last_decode: Option<(Ticks, Ticks)>,
    highest: Option<Ticks>,
    /// The group that takes the samples to come; None: the next must stand alone.
    open: Option<(Ticks, u64)>,
}

impl Lane {
    fn restart(&mut self) {
        (self.last_decode, self.highest, self.open) = (None, None, None);
    }

    fn drop(&mut self, key: Key) {
        if let Some(k) = self.all.remove(&key) {
            self.bytes -= k.sample.weight() + COST;
            if self.shown.get(&key.2) == Some(&key) {
                self.shown.remove(&key.2);
            }
        }
    }

    /// Removes the samples shown from `from` until `to`, and those decoded from them (the rest of their groups).
    fn remove(&mut self, from: Ticks, to: Ticks) -> bool {
        if from >= to {
            return false;
        }
        // Each group's first sample removed: all that follow it in the group go.
        let mut first: BTreeMap<Ticks, Key> = BTreeMap::new();
        for (_, key) in self.shown.range(from..to) {
            first.entry(key.0).and_modify(|k| *k = (*k).min(*key)).or_insert(*key);
        }
        for key in first.values() {
            let gone: Vec<Key> = self.all.range(*key..=(key.0, Ticks::MAX, Ticks::MAX)).map(|(k, _)| *k).collect();
            for k in gone {
                self.drop(k);
            }
            if self.open.is_some_and(|o| o.0 == key.0) {
                // (The group being appended lost its middle: what comes next cannot be decoded from it.)
                self.open = None;
            }
        }
        !first.is_empty()
    }

    fn insert(&mut self, sample: Sample) {
        if sample.sync {
            self.groups += 1;
            self.open = Some((sample.pts, self.groups));
        }
        let Some((start, group)) = self.open else { return };
        self.newest = start;
        if let Some(&key) = self.shown.get(&sample.pts) {
            self.drop(key);
        }
        let key = (start, sample.dts, sample.pts);
        self.drop(key);
        self.bytes += sample.weight() + COST;
        self.longest = self.longest.max(sample.duration);
        self.shown.insert(sample.pts, key);
        self.all.insert(key, Kept { sample, group });
    }

    /// The times it has, gaps shorter than two of its samples left out of account.
    pub fn ranges(&self) -> Ranges {
        let gap = self.gap();
        let mut out: Ranges = Vec::new();
        for (&t, key) in &self.shown {
            let end = t + self.all.get(key).map_or(0, |k| k.sample.duration);
            match out.last_mut() {
                Some(last) if t <= last.1 + gap => last.1 = last.1.max(end),
                _ => out.push((t, end)),
            }
        }
        out
    }

    /// How far apart two samples may be and still follow each other.
    pub fn gap(&self) -> Ticks {
        if self.longest == 0 { GAP } else { (2 * self.longest).min(SECOND) }
    }

    /// The last end of its samples.
    pub fn end(&self) -> Ticks {
        self.shown.iter().rev().take(16).filter_map(|(t, k)| Some(t + self.all.get(k)?.sample.duration)).max().unwrap_or(0)
    }

    /// The first sample of the group shown at `t` (or just after it, within a gap).
    fn at(&self, t: Ticks) -> Option<Key> {
        let before = self.shown.range(..=t).next_back().filter(|(at, k)| **at + self.all.get(k).map_or(0, |k| k.sample.duration) + self.gap() > t);
        let (_, key) = before.or_else(|| self.shown.range(t..=t.saturating_add(self.gap())).next())?;
        self.all.range((key.0, Ticks::MIN, Ticks::MIN)..).next().map(|(k, _)| *k)
    }

    /// The sample to decode to show `t`, the first of its group.
    pub fn first(&self, t: Ticks) -> Option<(Cursor, Sample)> {
        let key = self.at(t)?;
        self.all.get(&key).map(|k| (Cursor { key, group: k.group }, k.sample.clone()))
    }

    /// The sample after `cursor`. When its group was replaced by another of the same start, that one from its start.
    /// None when nothing follows without a gap.
    pub fn after(&self, cursor: Cursor) -> Option<(Cursor, Sample)> {
        use std::ops::Bound::{Excluded, Unbounded};
        let (&key, next) = self.all.range((Excluded(cursor.key), Unbounded)).next()?;
        if next.group != cursor.group && !next.sample.sync {
            return self.all.range((key.0, Ticks::MIN, Ticks::MIN)..).next().map(|(k, n)| (Cursor { key: *k, group: n.group }, n.sample.clone()));
        }
        if next.group != cursor.group {
            // Another group: does the time go on until it?
            let end = self.shown.range(..key.2).next_back().and_then(|(t, k)| Some(t + self.all.get(k)?.sample.duration));
            let end = end.unwrap_or(cursor.key.2).max(cursor.key.2);
            if key.2 > end + self.gap() {
                return None;
            }
        }
        Some((Cursor { key, group: next.group }, next.sample.clone()))
    }

    /// The first sample of the group that is shown at `t`, if it comes after `cursor`: where to go on from when late.
    pub fn later(&self, cursor: Cursor, t: Ticks) -> Option<(Cursor, Sample)> {
        self.first(t).filter(|(c, _)| c.key.0 > cursor.key.0)
    }

    /// Frees `need` bytes: groups that ended before `playing`, the oldest first, then the farthest after what was
    /// appended last (as Chromium: what a page appends on and on ahead of the time is never taken from itself).
    fn free(&mut self, need: usize, playing: Ticks, most: usize) {
        let keep = self.at(playing).map(|k| k.0);
        while self.bytes + need > most {
            let first = self.all.keys().next().map(|k| k.0).filter(|g| match keep {
                Some(k) => *g < k,
                None => *g < playing - SECOND,
            });
            // (Ahead: only what is farther than ten seconds, never what is about to play.)
            let last = || self.all.keys().next_back().map(|k| k.0).filter(|g| *g > playing + 10 * SECOND && *g > self.newest);
            let Some(group) = first.or_else(last) else { return };
            let gone: Vec<Key> = self.all.range((group, Ticks::MIN, Ticks::MIN)..=(group, Ticks::MAX, Ticks::MAX)).map(|(k, _)| *k).collect();
            for k in gone {
                self.drop(k);
            }
        }
    }
}

/// How a page's scripts place what they append (`SourceBuffer`'s attributes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placing {
    pub offset: Ticks,
    pub window: (Ticks, Ticks),
    /// `mode` "sequence".
    pub sequence: bool,
}

impl Default for Placing {
    fn default() -> Self {
        Placing { offset: 0, window: (0, FOREVER), sequence: false }
    }
}

/// What an append did.
#[derive(Debug, Default)]
pub struct Appended {
    /// The first initialization segment came: what it holds.
    pub movie: Option<Movie>,
    /// `timestampOffset` now (a sequence moves it).
    pub offset: Ticks,
}

/// A `SourceBuffer`.
pub struct Source {
    stream: Box<dyn Stream>,
    frames: bool,
    pub movie: Option<Movie>,
    pub lanes: Vec<Lane>,
    /// The initialization segments' tracks met, by lane: a sample's decoder is set up with the last one before it.
    pub setups: Vec<Vec<Arc<Track>>>,
    group_start: Option<Ticks>,
    group_end: Ticks,
    sequence: bool,
    found: Vec<Found>,
}

/// The most initialization segments kept that differ (a page that changes quality has a handful).
const MOST_SETUPS: usize = 256;

pub fn stream(kind: Segments) -> Box<dyn Stream> {
    match kind {
        Segments::Mp4 => Box::new(super::mp4::Fragments::default()),
        Segments::WebM => Box::new(super::webm::Clusters::default()),
        Segments::Frames(codec) => Box::new(super::audio::Raw::new(codec)),
    }
}

impl Source {
    pub fn new(kind: Segments) -> Source {
        let frames = matches!(kind, Segments::Frames(_));
        Source { stream: stream(kind), frames, movie: None, lanes: Vec::new(), setups: Vec::new(), group_start: frames.then_some(0), group_end: 0, sequence: frames, found: Vec::new() }
    }

    /// `changeType`: what comes next is of that kind.
    pub fn change(&mut self, kind: Segments) {
        self.stream = stream(kind);
        self.frames = matches!(kind, Segments::Frames(_));
        self.restart();
    }

    fn restart(&mut self) {
        for lane in &mut self.lanes {
            lane.restart();
        }
    }

    /// `abort()`: the segment being read is dropped.
    pub fn reset(&mut self) {
        self.stream.reset();
        self.restart();
        if self.sequence {
            self.group_start = Some(self.group_end);
        }
    }

    fn most(&self, lane: usize) -> usize {
        if self.is_video(lane) { MOST_VIDEO } else { MOST_AUDIO }
    }

    pub fn is_video(&self, lane: usize) -> bool {
        self.movie.as_ref().and_then(|m| m.tracks.get(lane)).is_some_and(|t| t.codec.is_video())
    }

    /// Whether `n` more bytes fit, once what played is freed (`appendBuffer`'s eviction).
    pub fn room(&mut self, n: usize, playing: Ticks) -> bool {
        // (Before its first segment: only one larger than all that is kept does not.)
        if self.lanes.is_empty() {
            return n <= MOST_VIDEO;
        }
        let most: usize = (0..self.lanes.len()).map(|l| self.most(l)).sum();
        let held: usize = self.lanes.iter().map(|l| l.bytes).sum();
        if held + n > most {
            for l in 0..self.lanes.len() {
                let most = self.most(l);
                self.lanes[l].free(n.min(most), playing, most);
            }
        }
        self.lanes.iter().map(|l| l.bytes).sum::<usize>() + n <= most
    }

    pub fn bytes(&self) -> usize {
        self.lanes.iter().map(|l| l.bytes).sum()
    }

    /// `remove()`: until the next picture that stands alone, so that what is left can be decoded.
    pub fn remove(&mut self, from: Ticks, to: Ticks) {
        for lane in &mut self.lanes {
            let end = lane.shown.range(to..).find(|(_, k)| lane.all.get(k).is_some_and(|k| k.sample.sync)).map_or(FOREVER, |(t, _)| *t);
            lane.remove(from, end);
        }
    }

    pub fn append(&mut self, bytes: &[u8], placing: &mut Placing, playing: Ticks) -> Result<Appended, String> {
        if placing.sequence && !self.sequence {
            self.group_start = Some(self.group_end);
        }
        self.sequence = placing.sequence;
        let mut out = Appended::default();
        let mut found = std::mem::take(&mut self.found);
        let read = self.stream.push(bytes, &mut found);
        for f in found.drain(..) {
            match f {
                Found::Movie(m) => {
                    if self.movie(m)? {
                        out.movie = self.movie.clone();
                    }
                }
                Found::Segment => {}
                Found::Sample(s) => self.place(s, placing),
            }
        }
        self.found = found;
        for l in 0..self.lanes.len() {
            let most = self.most(l);
            self.lanes[l].free(0, playing, most);
        }
        out.offset = placing.offset;
        read.map(|()| out)
    }

    /// An initialization segment. True for the first; one after it must have the same kinds of tracks.
    fn movie(&mut self, m: Movie) -> Result<bool, String> {
        let first = self.movie.is_none();
        if let Some(old) = &self.movie {
            let kinds = |m: &Movie| m.tracks.iter().map(|t| t.codec.is_video()).collect::<Vec<_>>();
            if kinds(old) != kinds(&m) {
                return Err("an initialization segment of other tracks".into());
            }
        } else {
            self.lanes = m.tracks.iter().map(|_| Lane::default()).collect();
            self.setups = m.tracks.iter().map(|_| Vec::new()).collect();
        }
        for (setups, t) in self.setups.iter_mut().zip(&m.tracks) {
            if setups.last().is_none_or(|last| **last != *t) {
                if setups.len() >= MOST_SETUPS {
                    return Err("too many initialization segments".into());
                }
                setups.push(Arc::new(t.clone()));
            }
        }
        self.restart();
        self.movie = Some(m);
        Ok(first)
    }

    /// The coded frame processing algorithm (§3.5.8), for one sample.
    fn place(&mut self, mut s: Sample, placing: &mut Placing) {
        let l = s.track;
        if l >= self.lanes.len() || s.bytes.is_empty() {
            return;
        }
        let (pts, dts) = (s.pts, s.dts);
        for _ in 0..2 {
            if self.sequence
                && let Some(start) = self.group_start.take()
            {
                placing.offset = start - pts;
                self.group_end = start;
                self.restart();
            }
            (s.pts, s.dts) = (pts + placing.offset, dts + placing.offset);
            let lane = &self.lanes[l];
            let broken = lane.last_decode.is_some_and(|(at, lasted)| s.dts < at || s.dts - at > (2 * lasted.max(s.duration)).max(SECOND / 100));
            if !broken {
                break;
            }
            if self.sequence {
                self.group_start = Some(self.group_end);
            } else {
                self.group_end = s.pts;
            }
            self.restart();
        }
        let end = s.pts + s.duration;
        let lane = &mut self.lanes[l];
        if s.pts < placing.window.0 || end > placing.window.1 || s.pts.abs() > FOREVER || end > FOREVER {
            lane.open = None;
            return;
        }
        if lane.open.is_none() && !s.sync {
            return;
        }
        let from = match lane.highest {
            None => s.pts,
            Some(h) if h <= s.pts => h,
            Some(_) => end,
        };
        let open = lane.open;
        lane.remove(from, end);
        if !s.sync && lane.open.is_none() && open.is_some() {
            lane.open = open;
        }
        lane.last_decode = Some((s.dts, s.duration));
        lane.highest = Some(lane.highest.map_or(end, |h| h.max(end)));
        self.group_end = self.group_end.max(end);
        // (Which of its tracks' setups it is decoded with goes with it.)
        s.track = self.setups[l].len() - 1;
        self.lanes[l].insert(s);
    }

    /// Its `buffered`: the times all its tracks have. `ended`: each goes on to the last one's end.
    pub fn ranges(&self, ended: bool) -> Ranges {
        together(self.lanes.iter().map(Lane::ranges), ended)
    }
}

/// The times found in every list. `ended`: each list's last range goes on until the farthest end.
pub fn together(lists: impl Iterator<Item = Ranges>, ended: bool) -> Ranges {
    let mut lists: Vec<Ranges> = lists.collect();
    if ended {
        let end = lists.iter().filter_map(|l| l.last().map(|r| r.1)).max().unwrap_or(0);
        for l in &mut lists {
            if let Some(last) = l.last_mut() {
                last.1 = end;
            }
        }
    }
    let mut lists = lists.into_iter();
    let Some(mut out) = lists.next() else { return Vec::new() };
    for list in lists {
        let mut both = Vec::new();
        let (mut i, mut j) = (0, 0);
        while let (Some(a), Some(b)) = (out.get(i), list.get(j)) {
            let (from, to) = (a.0.max(b.0), a.1.min(b.1));
            if from < to {
                both.push((from, to));
            }
            if a.1 < b.1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        out = both;
    }
    out
}

/// The range that has `t` (or starts within `gap` after it).
pub fn range_at(ranges: &[(Ticks, Ticks)], t: Ticks, gap: Ticks) -> Option<(Ticks, Ticks)> {
    ranges.iter().copied().find(|r| r.0 <= t + gap && t < r.1)
}

/// The decoders' codecs of a list of tracks: the one picture track and the one sound track played (the first of each).
pub fn chosen(movie: &Movie, decodes: &dyn Fn(Codec) -> bool) -> (Option<usize>, Option<usize>) {
    let first = |video: bool| movie.tracks.iter().position(|t| t.codec.is_video() == video && decodes(t.codec));
    (first(true), first(false))
}
