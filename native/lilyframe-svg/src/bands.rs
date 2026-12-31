//! A large picture drawn by several threads at once, each a band of its rows, put together: a gauge a script changes at
//! each frame took a quarter of the frame on one thread.
//!
//! What a pixel is depends on its row alone, but for what reads the pixels around it: `bleed`, two rows away (each band
//! is drawn with those), and the filters, the masks and the patterns (a picture that names any is drawn whole).

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::{Element, IMAGES, Picture, bleed, image_hrefs, render_rows, with_images};

/// A picture to draw: its document, its size in pixels, and where its document lies in them (`render_counted`).
#[derive(Clone)]
pub(crate) struct Drawing {
    pub root: Arc<Element>,
    pub width: u32,
    pub height: u32,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub area: Option<[f64; 4]>,
    /// Which drawing it is, of all the process's: what a picture shows is kept from its second one on
    /// (`PatternShader::keep`).
    pub serial: u64,
}

/// The next drawing's number.
pub(crate) fn serial() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The pixels of a picture worth more than one thread.
const PIXELS: u64 = 160 * 160;
/// The threads that draw a picture, the caller's among them.
const MOST: usize = 4;
/// The rows drawn past each end of a band, which `bleed` reads.
pub(crate) const MARGIN: usize = 2;

type Pictures = Arc<HashMap<String, Picture>>;
/// A band's pixels, and what it spent of the instances' budgets; None when nothing is drawn.
type Band = Option<(Vec<u8>, (u32, u64))>;

/// A picture being drawn: each thread takes the next of its bands until none is left.
struct Shared {
    drawing: Drawing,
    pictures: Pictures,
    bands: usize,
    next: AtomicUsize,
}

impl Shared {
    fn rows(&self, i: usize) -> Range<usize> {
        let height = self.drawing.height as usize;
        height * i / self.bands..height * (i + 1) / self.bands
    }

    /// The next band, drawn, and which it is.
    fn take(&self) -> Option<(usize, Band)> {
        let i = self.next.fetch_add(1, Ordering::Relaxed);
        (i < self.bands).then(|| (i, band(&self.drawing, self.rows(i), self.pictures.clone())))
    }
}

struct Job {
    shared: Arc<Shared>,
    done: Sender<(usize, Band)>,
}

thread_local! {
    /// This thread draws a band: what it draws in it (an `image` that is another svg) is drawn by it alone.
    static IN_BAND: Cell<bool> = const { Cell::new(false) };
}

/// The threads waiting for bands, started when first asked for, and how many they are (none on a machine with two
/// processors, or with LF_SVG_BANDS=0).
fn workers() -> Option<&'static (Sender<Job>, usize)> {
    static WORKERS: OnceLock<Option<(Sender<Job>, usize)>> = OnceLock::new();
    WORKERS
        .get_or_init(|| {
            if cfg!(target_family = "wasm") || std::env::var("LF_SVG_BANDS").is_ok_and(|v| v == "0") {
                return None;
            }
            let spare = std::thread::available_parallelism().map_or(1, |n| n.get()) / 2;
            let (queue, jobs) = channel::<Job>();
            let jobs = Arc::new(Mutex::new(jobs));
            let started = (1..spare.min(MOST))
                .filter(|i| {
                    let jobs = jobs.clone();
                    std::thread::Builder::new().name(format!("svg band {i}")).spawn(move || work(&jobs)).is_ok()
                })
                .count();
            (started > 0).then_some((queue, started))
        })
        .as_ref()
}

/// How many threads a long step of a picture that no other thread draws may take (a wide blur), the caller's among them.
pub(crate) fn threads() -> usize {
    if IN_BAND.get() || cfg!(target_family = "wasm") || std::env::var("LF_SVG_BANDS").is_ok_and(|v| v == "0") {
        return 1;
    }
    (std::thread::available_parallelism().map_or(1, |n| n.get()) / 2).clamp(1, MOST)
}

/// `f`, whose pictures this thread draws by itself, whatever their size.
pub(crate) fn alone<R>(f: impl FnOnce() -> R) -> R {
    let before = IN_BAND.replace(true);
    let result = f();
    IN_BAND.set(before);
    result
}

fn work(jobs: &Mutex<Receiver<Job>>) {
    IN_BAND.set(true);
    loop {
        let job = match jobs.lock().unwrap_or_else(|e| e.into_inner()).recv() {
            Ok(job) => job,
            Err(_) => return,
        };
        // (A band that panics is not sent: the caller draws the picture again, whose panic it then is.)
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            while let Some(band) = job.shared.take() {
                if job.done.send(band).is_err() {
                    break;
                }
            }
        }));
    }
}

/// The rows `rows` of `drawing`, bled.
fn band(drawing: &Drawing, rows: Range<usize>, pictures: Pictures) -> Band {
    let (width, height) = (drawing.width as usize, drawing.height as usize);
    let around = rows.start.saturating_sub(MARGIN)..(rows.end + MARGIN).min(height);
    let (mut rgba, spent) = with_images(Box::new(move |href| pictures.get(href).cloned()), || render_rows(drawing, around.clone(), None))?;
    let stride = width * 4;
    bleed(width, around.len(), &mut rgba[around.start * stride..around.end * stride]);
    Some((rgba, spent))
}

/// Whether what a pixel of `svg` is depends on pixels far from it.
pub(crate) fn reaches(svg: &str) -> bool {
    ["filter", "mask", "pattern"].iter().any(|word| svg.contains(word))
}

/// `drawing` (of the text `svg`) drawn by several threads; None when it is not worth them, or they are not there.
pub(crate) fn drawn(drawing: &Drawing, svg: &str) -> Band {
    let (width, height) = (drawing.width as usize, drawing.height as usize);
    if (drawing.width as u64 * drawing.height as u64) < PIXELS || IN_BAND.get() || reaches(svg) {
        return None;
    }
    let (queue, others) = workers()?;
    // (A few more bands than threads: they are not as long to draw as each other.)
    let bands = ((others + 1) * 3 / 2).min(height / 16);
    if bands < 2 {
        return None;
    }
    // The pictures it names, asked for here: the caller's function is this thread's.
    let pictures: HashMap<String, Picture> = image_hrefs(svg)
        .into_iter()
        .filter_map(|href| IMAGES.with(|r| r.borrow().as_ref().and_then(|r| r(&href))).map(|p| (href, p)))
        .collect();
    let shared = Arc::new(Shared { drawing: drawing.clone(), pictures: Arc::new(pictures), bands, next: AtomicUsize::new(0) });
    let (done, arrived) = channel();
    for _ in 0..(*others).min(bands - 1) {
        queue.send(Job { shared: shared.clone(), done: done.clone() }).ok()?;
    }
    drop(done);
    let stride = width * 4;
    let mut whole = vec![0; stride * height];
    let mut spent = None;
    let mut left = bands;
    let mut put = |(i, band): (usize, Band)| -> Option<()> {
        let (rgba, taken) = band?;
        let part = shared.rows(i).start * stride..shared.rows(i).end * stride;
        whole[part.clone()].copy_from_slice(&rgba[part]);
        spent = Some(taken);
        left -= 1;
        Some(())
    };
    IN_BAND.set(true);
    let mine = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        while let Some(band) = shared.take() {
            put(band)?;
        }
        Some(())
    }));
    IN_BAND.set(false);
    mine.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
    // The others' (a band never sent, its thread gone: all of it drawn again by the caller).
    for band in arrived {
        put(band)?;
    }
    (left == 0).then_some((whole, spent?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture drawn in bands is the one drawn whole.
    #[test]
    fn bands_put_together_are_the_picture() {
        let shapes = r##"<defs><linearGradient id="g"><stop stop-color="red"/><stop offset="1" stop-color="blue" stop-opacity=".2"/></linearGradient>
            <clipPath id="c"><circle cx="100" cy="100" r="70.5"/></clipPath></defs>
            <circle cx="100" cy="100" r="80" fill="none" stroke="url(#g)" stroke-width="13"/>
            <svg x="10" y="20.5" width="150" height="150.25"><path d="M0 0L170 30L60 170Z" fill="green"/></svg>
            <g opacity=".5"><rect x="20" y="30" width="90" height="90" fill="#123"/><path d="M5 5L190 190" stroke="#fc0" stroke-width="3"/></g>
            <image href="p" x="40" y="40" width="120" height="120" clip-path="url(#c)"/>
            <text x="20" y="180" font-size="24" opacity=".8">Bands 123</text>"##;
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">{shapes}</svg>"#);
        let picture = Picture::Pixels(64, 64, (0..64 * 64 * 4).map(|i| (i * 7 % 251) as u8).collect::<Vec<u8>>().into());
        let images = |href: &str| (href == "p").then(|| picture.clone());
        for (width, height) in [(400u32, 400u32), (333, 517)] {
            let drawing = Drawing { root: crate::load(&svg).unwrap(), width, height, viewport_width: 200.0, viewport_height: 200.0, area: None, serial: 0 };
            let picture = picture.clone();
            let (mut whole, spent) =
                with_images(Box::new(move |href| (href == "p").then(|| picture.clone())), || render_rows(&drawing, 0..height as usize, None)).unwrap();
            bleed(width as usize, height as usize, &mut whole);
            let pictures: Pictures = Arc::new(images("p").map(|p| ("p".to_string(), p)).into_iter().collect());
            let stride = width as usize * 4;
            for bands in [2usize, 3, 7] {
                for i in 0..bands {
                    let rows = height as usize * i / bands..height as usize * (i + 1) / bands;
                    let (part, taken) = band(&drawing, rows.clone(), pictures.clone()).unwrap();
                    assert_eq!(taken, spent);
                    let at = rows.start * stride..rows.end * stride;
                    let differs = part[at.clone()].iter().zip(&whole[at]).position(|(a, b)| a != b);
                    assert_eq!(differs, None, "{width}x{height}, band {i} of {bands}");
                }
            }
        }
    }
}
