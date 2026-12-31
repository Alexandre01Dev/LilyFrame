//! The svgs a script changes at each frame (an animated icon, a gauge), drawn by threads of their own: the page's goes
//! on, and shows the picture before until the new one is there, a frame later. A browser rasters its pictures off the
//! page's thread too; here three of them took half of each frame.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use super::svg_key;
use crate::svg::{self, Picture};

/// The threads that draw them, started when asked for and let go once idle for `IDLE`.
const MOST: usize = 3;
const IDLE: Duration = Duration::from_secs(5);
/// A picture of more pixels than this is worth several threads (`svg`'s bands), at the price of more work in all.
const LARGE: u64 = 1 << 20;

/// What came of a picture asked for: its pixels, its natural size and its tiles' hashes (none where a texture is always
/// written whole: `tiles::wanted`); None for one these threads do not draw (no svg,
/// one that moves by itself, one naming a picture not given): drawn by the page's thread, as any other.
pub(super) type Drawn = Option<(Vec<u8>, (u32, u32), Vec<u64>)>;

/// A picture asked for, by its key (`address|WxH|WxH`), with the pictures its `image`s may name.
pub(super) struct Job {
    pub key: String,
    pictures: HashMap<String, Picture>,
    done: Mutex<Option<Drawn>>,
}

impl Job {
    /// What came of it, once: None while it is under way.
    pub fn take(&self) -> Option<Drawn> {
        self.done.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

#[derive(Default)]
struct Waiting {
    jobs: VecDeque<Arc<Job>>,
    /// Pixels no longer needed, drawn into again or given back to the system by these threads.
    spent: Vec<Vec<u8>>,
    threads: usize,
    idle: usize,
}

struct Queue {
    waiting: Mutex<Waiting>,
    come: Condvar,
}

fn queue() -> &'static Queue {
    static QUEUE: OnceLock<Queue> = OnceLock::new();
    QUEUE.get_or_init(|| Queue { waiting: Mutex::default(), come: Condvar::new() })
}

/// Asks for the picture `key`; None when no thread can draw it.
pub(super) fn ask(key: &str, pictures: HashMap<String, Picture>) -> Option<Arc<Job>> {
    if cfg!(target_family = "wasm") {
        return None;
    }
    let job = Arc::new(Job { key: key.to_owned(), pictures, done: Mutex::new(None) });
    let queue = queue();
    let mut waiting = queue.waiting.lock().unwrap_or_else(|e| e.into_inner());
    if waiting.idle <= waiting.jobs.len() && waiting.threads < MOST {
        if std::thread::Builder::new().name("svg late".into()).spawn(work).is_ok() {
            waiting.threads += 1;
        } else if waiting.threads == 0 {
            return None;
        }
    }
    waiting.jobs.push_back(job.clone());
    drop(waiting);
    queue.come.notify_one();
    Some(job)
}

/// The pixels of a picture shown, let go of by the threads (1.3 MB unmapped is a tenth of a millisecond).
pub(super) fn spent(rgba: Vec<u8>) {
    let mut waiting = queue().waiting.lock().unwrap_or_else(|e| e.into_inner());
    if waiting.threads > 0 && waiting.spent.len() < 8 {
        waiting.spent.push(rgba);
    }
}

/// As urgent as the page's own thread: a picture not there at the next frame is a frame of it lost.
fn urgent() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        const USER_INTERACTIVE: u32 = 0x21;
        // SAFETY: sets this thread's class only.
        unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
    }
}

fn work() {
    urgent();
    let queue = queue();
    loop {
        let (job, spent) = {
            let mut waiting = queue.waiting.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = waiting.jobs.pop_front() {
                    break (job, std::mem::take(&mut waiting.spent));
                }
                waiting.idle += 1;
                let (again, late) = queue.come.wait_timeout(waiting, IDLE).unwrap_or_else(|e| e.into_inner());
                waiting = again;
                waiting.idle -= 1;
                if late.timed_out() && waiting.jobs.is_empty() {
                    waiting.threads -= 1;
                    waiting.spent.clear();
                    return;
                }
            }
        };
        // (The last for the next picture of its size.)
        spent.into_iter().for_each(svg::recycle);
        // (Its page went, or shows another: nobody waits for it.)
        if Arc::strong_count(&job) == 1 {
            continue;
        }
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(&job.key, &job.pictures))).unwrap_or(None);
        *job.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(drawn);
    }
}

fn draw(key: &str, pictures: &HashMap<String, Picture>) -> Drawn {
    let (address, pixels, box_size) = svg_key(key);
    let ((w, h), (vw, vh)) = (pixels?, box_size.unwrap_or((0.0, 0.0)));
    let text = lilyframe_compiler::site::decode_text(&lilyframe_compiler::site::read_image(address)?);
    if !svg::is_svg_text(&text) || crate::svg_motion::is_moving(&text) || svg::image_hrefs(&text).iter().any(|h| !pictures.contains_key(h)) {
        return None;
    }
    let natural = super::natural_svg_size(&text)?;
    let given = pictures.clone();
    let render = || svg::with_images(Box::new(move |href| given.get(href).cloned()), || svg::render_in(&text, w, h, vw, vh));
    let rgba = if u64::from(w) * u64::from(h) > LARGE { render() } else { svg::on_this_thread(render) }?;
    let tiles = if super::tiles::wanted() { super::tiles::hashes(w, h, &rgba) } else { Vec::new() };
    Some((rgba, natural, tiles))
}
