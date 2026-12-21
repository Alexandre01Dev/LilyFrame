//! FROGLIGHT_STATS=<folder>: what the window does, for unbound-electron's scalpel (tools/scalpel.cjs), which reads it
//! beside each Node isolate's heap stats. Every two seconds FrogLight writes `<pid>-window.json` there, whole (written
//! beside it, then renamed over it):
//!
//! - `frames`: presented and skipped (laid out, not drawn: the picture on screen, or the window hidden) since the start;
//! - `interval`: the same over the last interval, its frames' work (input to present, not the wait) and the gaps between
//!   presents at p50, p90, p99 and max in ms, how many frames worked longer than 16.7 and 33.3 ms (a 60 Hz and a 30 Hz
//!   frame missed), each stage's total in ms, and its 8 slowest frames;
//! - `slowest`: the 8 slowest frames since the start, each with its stages;
//! - `gpu`: layer targets and their bytes, the images' textures and bytes, faces and glyphs rasterized;
//! - `process`: the footprint and the resident size;
//! - `js`: the JS bridge's heaps (lfjs_heap_stats: its engine, then the page's world and each worker's, totals and
//!   spaces in bytes), absent from an older bridge.
//!
//! Nothing is measured or written without the variable, or before the main process asks for it (`asked`, a browser's
//! performance panel: `webContents.writeStats(folder)`): then every second, `js` being only the bytes its heaps use
//! (`{"used":n}`; the whole stats walk the heap, 10 to 36 ms of the page's thread), until it asks for no more.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often the file is written.
pub const EVERY: Duration = Duration::from_secs(2);
/// The same for a panel someone looks at (`asked`).
const EVERY_ASKED: Duration = Duration::from_secs(1);
/// The slowest frames kept, of the interval and since the start.
const SLOWEST: usize = 8;
const STAGES: [&str; 6] = ["input", "steps", "scripts", "view", "draw", "present"];

/// One frame's times in ms, since the frame before it (main.rs FrameTimes); `present` None for a frame not drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub number: u64,
    pub events: usize,
    pub input: f64,
    pub steps: f64,
    pub scripts: f64,
    pub view: f64,
    pub draw: f64,
    pub present: Option<f64>,
}

impl Frame {
    fn stages(&self) -> [f64; 6] {
        [self.input, self.steps, self.scripts, self.view, self.draw, self.present.unwrap_or(0.0)]
    }

    /// Its work: every stage, not the wait before it.
    pub fn work(&self) -> f64 {
        self.stages().iter().sum()
    }
}

/// What the window holds on the GPU and in the textures it made.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gpu {
    pub layer_targets: usize,
    pub layer_target_bytes: usize,
    pub images: usize,
    pub image_bytes: usize,
    pub glyph_faces: usize,
    pub glyphs: usize,
}

#[derive(Clone, Copy, Debug)]
struct Slow {
    frame: Frame,
    /// Seconds since FrogLight started.
    at: f64,
    work: f64,
}

/// The `SLOWEST` slowest of what it is given, slowest first.
#[derive(Default)]
struct Slowest(Vec<Slow>);

impl Slowest {
    fn offer(&mut self, s: Slow) {
        if self.0.len() == SLOWEST && self.0.last().is_some_and(|last| last.work >= s.work) {
            return;
        }
        let at = self.0.partition_point(|k| k.work >= s.work);
        self.0.insert(at, s);
        self.0.truncate(SLOWEST);
    }

    fn json(&self, out: &mut String) {
        out.push('[');
        for (i, s) in self.0.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{{\"frame\":{},\"at_s\":{:.3},\"work\":{:.2},\"events\":{}", s.frame.number, s.at, s.work, s.frame.events));
            for (name, ms) in STAGES.iter().zip(s.frame.stages()) {
                out.push_str(&format!(",\"{name}\":{ms:.2}"));
            }
            out.push_str(&format!(",\"drawn\":{}}}", s.frame.present.is_some()));
        }
        out.push(']');
    }
}

/// What the window did since the last file.
#[derive(Default)]
struct Interval {
    presented: u64,
    skipped: u64,
    work: Vec<f32>,
    gaps: Vec<f32>,
    over_16_7: u64,
    over_33: u64,
    stages: [f64; 6],
    slowest: Slowest,
}

pub struct WindowStats {
    every: Duration,
    file: PathBuf,
    partial: PathBuf,
    /// When FrogLight started (main.rs `started`), and that in ms since 1970.
    started: Instant,
    started_ms: u128,
    presented: u64,
    skipped: u64,
    interval: Interval,
    interval_started: Instant,
    slowest: Slowest,
    last_present: Option<Instant>,
    written: Option<Instant>,
    /// Kept between files: the percentiles' sorted copy.
    sorted: Vec<f32>,
}

impl WindowStats {
    /// FROGLIGHT_STATS's folder (made when missing), or None without the variable or when the folder cannot be made.
    pub fn from_env(started: Instant) -> Option<WindowStats> {
        let dir = std::env::var_os("FROGLIGHT_STATS").filter(|d| !d.is_empty())?;
        match WindowStats::new(Path::new(&dir), started, std::process::id()) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("froglight: FROGLIGHT_STATS {}: {e}", Path::new(&dir).display());
                None
            }
        }
    }

    /// The main process's `stats` command: its folder's stats, or None for an empty `dir` (no more) or one that cannot be
    /// made.
    pub fn asked(dir: &Path, started: Instant) -> Option<WindowStats> {
        if dir.as_os_str().is_empty() {
            return None;
        }
        let stats = WindowStats::new(dir, started, std::process::id()).inspect_err(|e| eprintln!("froglight: stats {}: {e}", dir.display()));
        Some(WindowStats { every: EVERY_ASKED, ..stats.ok()? })
    }

    /// Whether they are for a panel: the heaps' whole stats are not to be read for it.
    pub fn light(&self) -> bool {
        self.every == EVERY_ASKED
    }

    pub fn new(dir: &Path, started: Instant, pid: u32) -> std::io::Result<WindowStats> {
        std::fs::create_dir_all(dir)?;
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        Ok(WindowStats {
            every: EVERY,
            file: dir.join(format!("{pid}-window.json")),
            partial: dir.join(format!(".{pid}-window.json.partial")),
            started,
            started_ms: now_ms.saturating_sub(started.elapsed().as_millis()),
            presented: 0,
            skipped: 0,
            interval: Interval::default(),
            interval_started: Instant::now(),
            slowest: Slowest::default(),
            last_present: None,
            written: None,
            sorted: Vec::new(),
        })
    }

    /// The file it writes.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// A frame done at `now`: presented when `frame.present` says so, else skipped.
    pub fn frame(&mut self, frame: &Frame, now: Instant) {
        let work = frame.work();
        let i = &mut self.interval;
        match frame.present {
            Some(_) => {
                self.presented += 1;
                i.presented += 1;
                if let Some(last) = self.last_present.replace(now) {
                    i.gaps.push(now.duration_since(last).as_secs_f32() * 1000.0);
                }
            }
            None => {
                self.skipped += 1;
                i.skipped += 1;
            }
        }
        i.work.push(work as f32);
        i.over_16_7 += u64::from(work > 1000.0 / 60.0);
        i.over_33 += u64::from(work > 1000.0 / 30.0);
        for (total, ms) in i.stages.iter_mut().zip(frame.stages()) {
            *total += ms;
        }
        let slow = Slow { frame: *frame, at: now.duration_since(self.started).as_secs_f64(), work };
        i.slowest.offer(slow);
        self.slowest.offer(slow);
    }

    /// Whether the next file is due.
    pub fn due(&self, now: Instant) -> bool {
        self.written.is_none_or(|t| now.duration_since(t) >= self.every)
    }

    /// How long until the next file is due: the loop sleeps no longer.
    pub fn until_due(&self, now: Instant) -> Duration {
        self.written.map_or(Duration::ZERO, |t| self.every.saturating_sub(now.duration_since(t)))
    }

    /// The file written now (then the interval counted from zero): the window's size in points and its scale, what it
    /// holds on the GPU, the process's footprint and resident size, and the bridge's heaps (`lfjs_heap_stats`).
    pub fn write(&mut self, now: Instant, window: (i32, i32, f32), gpu: &Gpu, process: (usize, usize), js: Option<&str>) -> std::io::Result<()> {
        let text = self.json(now, window, gpu, process, js);
        self.written = Some(now);
        self.interval_started = now;
        let Interval { work, gaps, .. } = std::mem::take(&mut self.interval);
        // (Their buffers kept for the next interval.)
        self.interval.work = work;
        self.interval.gaps = gaps;
        self.interval.work.clear();
        self.interval.gaps.clear();
        std::fs::write(&self.partial, text)?;
        std::fs::rename(&self.partial, &self.file)
    }

    fn json(&mut self, now: Instant, (width, height, scale): (i32, i32, f32), gpu: &Gpu, (footprint, resident): (usize, usize), js: Option<&str>) -> String {
        let at_ms = self.started_ms + now.duration_since(self.started).as_millis();
        let seconds = now.duration_since(self.interval_started).as_secs_f64();
        let mut out = format!(
            "{{\"pid\":{},\"what\":\"froglight\",\"at\":{at_ms},\"started\":{},\"window\":{{\"width\":{width},\"height\":{height},\"scale\":{scale}}},\"frames\":{{\"presented\":{},\"skipped\":{}}}",
            std::process::id(),
            self.started_ms,
            self.presented,
            self.skipped
        );
        let i = &self.interval;
        out.push_str(&format!(
            ",\"interval\":{{\"seconds\":{seconds:.3},\"presented\":{},\"skipped\":{},\"over_16_7\":{},\"over_33\":{}",
            i.presented, i.skipped, i.over_16_7, i.over_33
        ));
        out.push_str(",\"work_ms\":");
        percentiles(&i.work, &mut self.sorted, &mut out);
        out.push_str(",\"gap_ms\":");
        percentiles(&i.gaps, &mut self.sorted, &mut out);
        out.push_str(",\"stages_ms\":{");
        for (n, (name, ms)) in STAGES.iter().zip(i.stages).enumerate() {
            out.push_str(&format!("{}\"{name}\":{ms:.2}", if n > 0 { "," } else { "" }));
        }
        out.push_str("},\"slowest\":");
        i.slowest.json(&mut out);
        out.push_str("},\"slowest\":");
        self.slowest.json(&mut out);
        out.push_str(&format!(
            ",\"gpu\":{{\"layer_targets\":{},\"layer_target_bytes\":{},\"images\":{},\"image_bytes\":{},\"glyph_faces\":{},\"glyphs\":{}}}",
            gpu.layer_targets, gpu.layer_target_bytes, gpu.images, gpu.image_bytes, gpu.glyph_faces, gpu.glyphs
        ));
        out.push_str(&format!(",\"process\":{{\"footprint\":{footprint},\"resident\":{resident}}}"));
        // The bridge's own JSON, as it gave it (an object), when it is one.
        if let Some(js) = js.map(str::trim).filter(|j| j.starts_with('{') && j.ends_with('}')) {
            out.push_str(",\"js\":");
            out.push_str(js);
        }
        out.push_str("}\n");
        out
    }
}

/// `{"count", "p50", "p90", "p99", "max"}` of `values` (all 0 when there is none), in ms; `sorted` a buffer of the
/// caller's.
fn percentiles(values: &[f32], sorted: &mut Vec<f32>, out: &mut String) {
    sorted.clear();
    sorted.extend_from_slice(values);
    sorted.sort_by(f32::total_cmp);
    let at = |p: f64| -> f32 {
        if sorted.is_empty() {
            return 0.0;
        }
        // The nearest rank: the smallest value with at least p of them at or under it.
        let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
        sorted[rank - 1]
    };
    out.push_str(&format!(
        "{{\"count\":{},\"p50\":{:.2},\"p90\":{:.2},\"p99\":{:.2},\"max\":{:.2}}}",
        sorted.len(),
        at(0.50),
        at(0.90),
        at(0.99),
        sorted.last().copied().unwrap_or(0.0)
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: u64, work: f64, drawn: bool) -> Frame {
        Frame { number, events: 1, input: 0.5, steps: 0.0, scripts: work - 1.0, view: 0.25, draw: 0.25, present: drawn.then_some(0.0) }
    }

    fn written(stats: &WindowStats) -> lilyframe_host::json::Json {
        let text = std::fs::read_to_string(stats.file()).unwrap();
        lilyframe_host::json::parse(&text).unwrap_or_else(|| panic!("not JSON: {text}"))
    }

    fn num(j: &lilyframe_host::json::Json, path: &str) -> f64 {
        path.split('.').fold(Some(j), |j, k| j.and_then(|j| j.get(k))).and_then(|v| v.num()).unwrap_or_else(|| panic!("{path}"))
    }

    #[test]
    fn a_panel_s_stats_come_every_second_and_none_come_without_a_folder() {
        let dir = std::env::temp_dir().join(format!("froglight-window-stats-asked-{}", std::process::id()));
        let started = Instant::now();
        assert!(WindowStats::asked(Path::new(""), started).is_none());
        let mut stats = WindowStats::asked(&dir, started).unwrap();
        assert!(stats.light() && stats.due(started));
        stats.write(started, (1, 1, 1.0), &Gpu::default(), (1, 2), Some("{\"used\":7}")).unwrap();
        assert_eq!(num(&written(&stats), "js.used"), 7.0);
        assert!(!stats.due(started + Duration::from_millis(999)) && stats.due(started + Duration::from_secs(1)));
        assert_eq!(stats.until_due(started), Duration::from_secs(1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_gives_the_frames_their_drops_and_their_slowest_then_counts_the_next_interval_from_zero() {
        let dir = std::env::temp_dir().join(format!("froglight-window-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let started = Instant::now();
        let mut stats = WindowStats::new(&dir, started, 4242).unwrap();
        assert_eq!(stats.file(), dir.join("4242-window.json"));
        assert!(stats.due(started), "the first file is due at once");

        // 100 frames: 90 of 4 ms, 8 of 20 ms (a 60 Hz frame missed), 2 of 40 ms (a 30 Hz one too); 10 not drawn.
        let t0 = Instant::now();
        for n in 0..100u64 {
            let work = match n {
                10..=17 => 20.0,
                50 | 60 => 40.0,
                _ => 4.0,
            };
            stats.frame(&frame(n, work, n % 10 != 9), t0 + Duration::from_millis(16 * n));
        }
        let gpu = Gpu { layer_targets: 2, layer_target_bytes: 196_608, images: 3, image_bytes: 1 << 20, glyph_faces: 4, glyphs: 500 };
        let js = r#"{"engine":"v8","at":1,"worlds":[{"world":"page","label":"","heap":{"used":12345}}]}"#;
        let now = t0 + Duration::from_millis(1600);
        stats.write(now, (1200, 800, 2.0), &gpu, (300 << 20, 400 << 20), Some(js)).unwrap();
        let j = written(&stats);
        assert_eq!(j.get("what").and_then(|w| w.str()), Some("froglight"));
        assert_eq!(num(&j, "frames.presented"), 90.0);
        assert_eq!(num(&j, "frames.skipped"), 10.0);
        assert_eq!(num(&j, "window.width"), 1200.0);
        assert_eq!(num(&j, "window.scale"), 2.0);
        assert_eq!(num(&j, "interval.presented"), 90.0);
        assert_eq!(num(&j, "interval.over_16_7"), 10.0);
        assert_eq!(num(&j, "interval.over_33"), 2.0);
        assert_eq!(num(&j, "interval.work_ms.count"), 100.0);
        assert_eq!(num(&j, "interval.work_ms.p50"), 4.0);
        assert_eq!(num(&j, "interval.work_ms.p90"), 4.0);
        assert_eq!(num(&j, "interval.work_ms.p99"), 40.0);
        assert_eq!(num(&j, "interval.work_ms.max"), 40.0);
        // The gaps between presents: 16 ms, and 32 ms over each frame not drawn.
        assert_eq!(num(&j, "interval.gap_ms.count"), 89.0);
        assert_eq!(num(&j, "interval.gap_ms.p50"), 16.0);
        assert_eq!(num(&j, "interval.gap_ms.max"), 32.0);
        assert!((num(&j, "interval.stages_ms.input") - 50.0).abs() < 1e-6, "each frame's 0.5 ms of input");
        let slowest = j.get("slowest").unwrap().array();
        assert_eq!(slowest.len(), SLOWEST);
        assert_eq!(slowest.iter().map(|s| num(s, "frame") as u64).take(2).collect::<Vec<_>>(), [50, 60], "the slowest first, the earlier first among equals");
        assert_eq!(num(&slowest[0], "work"), 40.0);
        assert_eq!(num(&slowest[0], "scripts"), 39.0);
        assert_eq!(num(&j, "gpu.layer_target_bytes"), 196_608.0);
        assert_eq!(num(&j, "gpu.glyphs"), 500.0);
        assert_eq!(num(&j, "process.footprint"), (300u64 << 20) as f64);
        assert_eq!(j.get("js").and_then(|x| x.get("worlds")).map(|w| w.array().len()), Some(1));
        assert!(!dir.join(".4242-window.json.partial").exists(), "the file written whole, then renamed");
        assert!(!stats.due(now + Duration::from_millis(1999)) && stats.due(now + EVERY));
        assert_eq!(stats.until_due(now + Duration::from_millis(500)), Duration::from_millis(1500));

        // The next interval: from zero; the totals and the slowest since the start stay; no JS from an older bridge.
        stats.frame(&frame(100, 3.0, true), now + Duration::from_millis(100));
        stats.write(now + EVERY, (1200, 800, 2.0), &gpu, (300 << 20, 400 << 20), None).unwrap();
        let j = written(&stats);
        assert_eq!(num(&j, "interval.presented"), 1.0);
        assert_eq!(num(&j, "interval.over_16_7"), 0.0);
        assert_eq!(num(&j, "interval.work_ms.max"), 3.0);
        assert_eq!(num(&j, "interval.gap_ms.count"), 1.0, "the gap from the last present of the interval before");
        assert_eq!(j.get("interval").and_then(|i| i.get("slowest")).map(|s| s.array().len()), Some(1));
        assert_eq!(num(&j, "frames.presented"), 91.0);
        assert_eq!(num(&j.get("slowest").unwrap().array()[0], "work"), 40.0);
        assert!(j.get("js").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_interval_gives_zeros_not_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("froglight-window-stats-empty-{}", std::process::id()));
        let mut stats = WindowStats::new(&dir, Instant::now(), 7).unwrap();
        stats.write(Instant::now(), (0, 0, 1.0), &Gpu::default(), (0, 0), Some("not an object")).unwrap();
        let j = written(&stats);
        assert_eq!(num(&j, "interval.work_ms.count"), 0.0);
        assert_eq!(num(&j, "interval.work_ms.p99"), 0.0);
        assert_eq!(j.get("slowest").map(|s| s.array().len()), Some(0));
        assert!(j.get("js").is_none(), "what is not an object is left out");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_slowest_keeps_the_eight_slowest_in_order() {
        let mut s = Slowest::default();
        for (n, work) in [5.0, 1.0, 9.0, 3.0, 7.0, 2.0, 8.0, 6.0, 4.0, 10.0, 0.5].into_iter().enumerate() {
            s.offer(Slow { frame: frame(n as u64, work, true), at: 0.0, work });
        }
        assert_eq!(s.0.iter().map(|k| k.work).collect::<Vec<_>>(), [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0]);
    }
}
