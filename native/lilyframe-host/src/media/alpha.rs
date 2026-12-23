//! A picture whose alpha is coded apart: a WebM's VP9 carries it in each block's `BlockAdditional`, a second VP9 whose
//! luma is the alpha. Two decoders, their pictures joined by their times. (HEVC keeps its alpha in the one stream: its
//! platform's decoder gives both.)

use super::codecs::vp9_key_frame;
use super::player::{Colour, Decoder, Picture, Platform, Sink, Veil};
use super::{Codec, Sample, Shape, Ticks, Track};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, PoisonError};

/// The most pictures that wait for their other half: a decoder answers every one it is given, so more is a fault.
const WAITING: usize = 64;

type Half = Result<Arc<dyn Picture>, String>;

struct Veiled {
    colours: Arc<dyn Picture>,
    alpha: Arc<dyn Picture>,
}

impl Picture for Veiled {
    fn size(&self) -> (u32, u32) {
        self.colours.size()
    }
    fn rgba(&self) -> Option<Vec<u8>> {
        let mut out = self.colours.rgba()?;
        for (px, a) in out.chunks_exact_mut(4).zip(self.alpha.luma()?) {
            px[3] = a;
        }
        Some(out)
    }
    fn surface(&self) -> *mut c_void {
        self.colours.surface()
    }
    fn colour(&self) -> Colour {
        self.colours.colour()
    }
    fn luma(&self) -> Option<Vec<u8>> {
        self.colours.luma()
    }
    fn veil(&self) -> Option<Veil> {
        Some(Veil { surface: self.alpha.surface(), plane: 0, premultiplied: false })
    }
}

struct Waiting {
    pts: Ticks,
    duration: Ticks,
    halves: [Option<Half>; 2],
}

/// Where both decoders leave their pictures.
struct Join {
    to: Arc<dyn Sink>,
    waiting: Mutex<VecDeque<Waiting>>,
}

impl Join {
    fn put(&self, which: usize, pts: Ticks, duration: Ticks, half: Half) {
        let mut all = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let i = match all.iter().position(|w| w.pts == pts && w.halves[which].is_none()) {
            Some(i) => i,
            None => {
                all.push_back(Waiting { pts, duration, halves: [None, None] });
                all.len() - 1
            }
        };
        all[i].halves[which] = Some(half);
        let done = if all[i].halves.iter().all(Option::is_some) {
            all.remove(i)
        } else if all.len() > WAITING {
            all.pop_front()
        } else {
            None
        };
        // (Told with nothing held: it takes the player's own lock.)
        drop(all);
        if let Some(w) = done {
            self.to.picture(w.pts, w.duration, joined(w.halves));
        }
    }

    /// What never found its other half, told as lost: its player counts the pictures it waits for.
    fn clear(&self) {
        let left = std::mem::take(&mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner));
        for w in left {
            self.to.picture(w.pts, w.duration, Err("half a picture".into()));
        }
    }
}

fn joined([colours, alpha]: [Option<Half>; 2]) -> Half {
    let (Some(colours), Some(alpha)) = (colours, alpha) else { return Err("half a picture".into()) };
    let (colours, alpha) = (colours?, alpha?);
    if colours.size() != alpha.size() {
        return Err("an alpha of another size".into());
    }
    Ok(Arc::new(Veiled { colours, alpha }))
}

struct Side(Arc<Join>, usize);
impl Sink for Side {
    fn picture(&self, pts: Ticks, duration: Ticks, picture: Half) {
        self.0.put(self.1, pts, duration, picture);
    }
}

/// The two decoders of one track.
pub struct Twice {
    platform: Arc<dyn Platform>,
    join: Arc<Join>,
    id: u64,
    colours: Box<dyn Decoder>,
    /// Made at its stream's key frame, with what that says of it.
    alpha: Option<(Vec<u8>, u32, u32, Box<dyn Decoder>)>,
}

impl Twice {
    pub fn new(platform: Arc<dyn Platform>, track: &Track, to: Arc<dyn Sink>) -> Result<Twice, String> {
        let join = Arc::new(Join { to, waiting: Mutex::default() });
        let colours = platform.decoder(track, Arc::new(Side(join.clone(), 0)))?;
        Ok(Twice { platform, join, id: track.id, colours, alpha: None })
    }

    fn alpha(&mut self, s: &Sample, bytes: &Arc<[u8]>, show: bool) -> Result<(), String> {
        if let Some((setup, width, height)) = vp9_key_frame(bytes)
            && self.alpha.as_ref().is_none_or(|a| (&a.0, a.1, a.2) != (&setup, width, height))
        {
            if let Some(a) = &mut self.alpha {
                a.3.flush();
            }
            self.alpha = None;
            let track = Track { id: self.id, codec: Codec::Vp9, setup: setup.as_slice().into(), shape: Shape::Video { width, height, shown: (width, height) } };
            self.alpha = Some((setup, width, height, self.platform.decoder(&track, Arc::new(Side(self.join.clone(), 1)))?));
        }
        let Some((.., decoder)) = &mut self.alpha else { return Err("an alpha without its key frame".into()) };
        decoder.decode(&Sample { bytes: bytes.clone(), alpha: None, ..s.clone() }, show)
    }
}

impl Decoder for Twice {
    fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
        let colours = self.colours.decode(s, show);
        // (Decoded in any case: those after it are made of it.)
        let shown = show && colours.is_ok();
        let alpha = match &s.alpha {
            Some(bytes) => self.alpha(s, bytes, shown),
            None => Err("a picture without its alpha".into()),
        };
        // Its colours come back alone: told lost by its other half.
        if shown && let Err(why) = alpha {
            self.join.put(1, s.pts, s.duration, Err(why));
        }
        colours
    }
    fn flush(&mut self) {
        self.colours.flush();
        if let Some(a) = &mut self.alpha {
            a.3.flush();
        }
        self.join.clear();
    }
    fn end(&mut self) {
        self.colours.end();
        if let Some(a) = &mut self.alpha {
            a.3.end();
        }
        self.join.clear();
    }
}
