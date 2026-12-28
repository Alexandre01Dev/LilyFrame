//! What the inspector's Performance panel is told of this process (docs/inspector.md, "Performance"): the memory it reserved
//! and the graphics memory it uses, what they are made of, the processor's time, where each frame's time went, and the
//! frames that were slow. Kept while the inspector attends a page, and nothing otherwise.

use crate::window_stats::Frame;
use lilyframe_host::json::Json;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The memory and the means are read again that often: the panel asks twice a second.
const EVERY: Duration = Duration::from_millis(250);
/// What the means are over.
const LATELY: Duration = Duration::from_secs(1);
/// How long a slow frame is told of, and how many are.
const KEPT: Duration = Duration::from_secs(60);
const MOST: usize = 30;
/// A frame's work past a 60 Hz screen's frame, and a present so long that the graphics card is behind (it waits for the screen:
/// up to a frame is usual).
const LATE: f64 = 1000.0 / 60.0;
const BEHIND: f64 = 2.0 * LATE;

/// What the process holds, in bytes: `None` where the platform or the bridge does not say.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub images: usize,
    pub layers: usize,
    pub script: Option<u64>,
}

pub struct Watch {
    /// The frames of the last second.
    lately: VecDeque<(Instant, Frame)>,
    slow: VecDeque<(Instant, u64, Frame)>,
    graphics: Option<crate::sys::Graphics>,
    /// The processor's time at the last reading, and the share of a core since the one before.
    cpu: Option<(Instant, f64)>,
    share: f64,
    told: Option<(Instant, Rc<Json>)>,
}

/// Its work, without the wait for the screen.
fn work(f: &Frame) -> f64 {
    f.input + f.steps + f.scripts + f.view + f.draw
}

fn late(f: &Frame) -> bool {
    work(f) > LATE || f.present.is_some_and(|p| p > BEHIND)
}

fn number(v: f64) -> Json {
    Json::Number((v * 100.0).round() / 100.0)
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>())
}

/// The stages as the panel names them, in ms.
fn stages(f: &Frame) -> [(&'static str, f64); 5] {
    [("scripts", f.scripts), ("page", f.view + f.steps), ("draw", f.draw), ("show", f.present.unwrap_or(0.0)), ("input", f.input)]
}

impl Watch {
    pub fn new() -> Watch {
        Watch { lately: VecDeque::new(), slow: VecDeque::new(), graphics: crate::sys::Graphics::new(), cpu: None, share: 0.0, told: None }
    }

    /// A frame done.
    pub fn frame(&mut self, frame: &Frame, now: Instant) {
        self.lately.push_back((now, *frame));
        if late(frame) {
            let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            if self.slow.len() >= MOST {
                self.slow.pop_front();
            }
            self.slow.push_back((now, at, *frame));
        }
    }

    /// What the panel is told, read again when the last is old enough.
    pub fn told(&mut self, now: Instant, held: impl FnOnce() -> Held) -> Rc<Json> {
        if let Some((at, told)) = &self.told
            && now.duration_since(*at) < EVERY
        {
            return told.clone();
        }
        while self.lately.front().is_some_and(|(at, _)| now.duration_since(*at) > LATELY) {
            self.lately.pop_front();
        }
        while self.slow.front().is_some_and(|(at, ..)| now.duration_since(*at) > KEPT) {
            self.slow.pop_front();
        }
        let spent = crate::sys::cpu_ms().0;
        if let Some((at, before)) = self.cpu.replace((now, spent)) {
            let passed = now.duration_since(at).as_secs_f64() * 1000.0;
            self.share = if passed > 0.0 { ((spent - before) / passed).max(0.0) } else { self.share };
        }
        let (held, (_, reserved), (_, peak)) = (held(), crate::sys::memory(), crate::sys::peak_memory());
        let graphics = self.graphics.as_ref().and_then(crate::sys::Graphics::used);
        let told = Rc::new(self.json(reserved, peak, graphics, held));
        self.told = Some((now, told.clone()));
        told
    }

    fn json(&self, reserved: usize, peak: usize, graphics: Option<u64>, held: Held) -> Json {
        let bytes = |v: u64| Json::Number(v as f64);
        let or_null = |v: Option<u64>| v.map_or(Json::Null, bytes);
        // (A frame laid out and found to be the picture on the screen already is no picture shown.)
        let shown: Vec<&Frame> = self.lately.iter().map(|(_, f)| f).filter(|f| f.present.is_some()).collect();
        let count = shown.len();
        let mean = |k: usize| shown.iter().map(|f| stages(f)[k].1).sum::<f64>() / count.max(1) as f64;
        let names = stages(&Frame::default());
        let slow = self.slow.iter().map(|(_, at, f)| {
            let mut fields: Vec<(&str, Json)> = stages(f).into_iter().map(|(name, ms)| (name, number(ms))).collect();
            fields.push(("at", bytes(*at)));
            fields.push(("ms", number(work(f) + f.present.filter(|p| *p > BEHIND).unwrap_or(0.0))));
            object(fields)
        });
        object(vec![
            ("reserved", bytes(reserved as u64)),
            ("peak", bytes(peak as u64)),
            ("graphics", or_null(graphics)),
            ("images", bytes(held.images as u64)),
            ("layers", bytes(held.layers as u64)),
            ("script", or_null(held.script)),
            ("cpu", number(self.share * 100.0)),
            ("frames", Json::Number(count as f64)),
            ("late", Json::Number(shown.iter().filter(|f| late(f)).count() as f64)),
            ("work", number(shown.iter().map(|f| work(f)).sum::<f64>() / count.max(1) as f64)),
            ("stages", object((0..names.len()).map(|k| (names[k].0, number(mean(k)))).collect())),
            ("slow", Json::Array(slow.collect())),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(scripts: f64, view: f64, present: f64) -> Frame {
        Frame { scripts, view, draw: 1.0, present: Some(present), ..Frame::default() }
    }

    fn at(j: &Json, path: &str) -> f64 {
        path.split('.').fold(Some(j), |j, k| j.and_then(|j| j.get(k))).and_then(Json::num).unwrap_or_else(|| panic!("{path}"))
    }

    #[test]
    fn a_frame_is_told_by_its_stages_and_the_slow_ones_are_kept() {
        let mut watch = Watch::new();
        let start = Instant::now();
        // (Old: of the slow ones, not of the last second's.)
        watch.frame(&frame(300.0, 2.0, 3.0), start);
        let now = start + Duration::from_secs(5);
        // (A present that waits for the screen is no slow frame; one of two frames is.)
        let same = Frame { present: None, ..frame(9.0, 9.0, 0.0) };
        for f in [frame(4.0, 2.0, 12.0), same, frame(2.0, 4.0, 12.0), frame(0.0, 0.0, 40.0)] {
            watch.frame(&f, now);
        }
        let told = watch.told(now, || Held { images: 7, layers: 9, script: Some(5) });
        assert_eq!((at(&told, "frames"), at(&told, "late")), (3.0, 1.0));
        assert_eq!((at(&told, "stages.scripts"), at(&told, "stages.page"), at(&told, "stages.draw")), (2.0, 2.0, 1.0));
        assert_eq!((at(&told, "images"), at(&told, "layers"), at(&told, "script")), (7.0, 9.0, 5.0));
        let slow: Vec<f64> = told.get("slow").unwrap().array().iter().map(|s| at(s, "ms")).collect();
        assert_eq!(slow, [303.0, 19.0, 41.0]);
        assert_eq!(at(&told.get("slow").unwrap().array()[0], "scripts"), 300.0);
        // Asked again at once, the same; a minute later, no slow one is left.
        assert!(Rc::ptr_eq(&told, &watch.told(now, || panic!("read again"))));
        let later = watch.told(now + Duration::from_secs(61), Held::default);
        assert_eq!((at(&later, "frames"), later.get("slow").unwrap().array().len()), (0.0, 0));
        assert!(matches!(later.get("script"), Some(Json::Null)));
    }

    #[cfg(windows)]
    #[test]
    fn the_memory_is_the_processs_own() {
        let mut watch = Watch::new();
        let before = watch.told(Instant::now(), Held::default);
        let kept = vec![1u8; 64 << 20];
        let after = watch.told(Instant::now() + EVERY, Held::default);
        assert!(at(&after, "reserved") - at(&before, "reserved") > (50 << 20) as f64, "{} then {}", at(&before, "reserved"), at(&after, "reserved"));
        assert!(at(&after, "peak") >= at(&after, "reserved"));
        drop(kept);
    }
}
