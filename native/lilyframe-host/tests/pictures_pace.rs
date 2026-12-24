//! When the pictures of a page from the web are asked for and brought in, the test playing the window's main process, which
//! holds each answer until it is told. In a page scrolled fast a picture has 40 to 50 ms from where it is asked for to the
//! window: one frame lost here, or 50 ms there, was an empty box on the screen (docs/browser-tests.md).
#![cfg(unix)]

#[path = "support/fake_host.rs"]
mod fake_host;

use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::electron::{connect_streams, pictures_come, read_frame, show_before_pictures, write_frame};
use lilyframe_host::view::View;

// The link's frames (electron.rs): from the window, HELLO and REQUEST; from the main process, INIT and REPLY.
const HELLO: u8 = 0;
const REQUEST: u8 = 3;
const REPLY: u8 = 3;
const INIT: u8 = 4;

/// The pictures asked for, by name, with their request; and the stream they are answered on.
struct Main {
    asked: Mutex<HashMap<String, Vec<u8>>>,
    more: Condvar,
    answers: Mutex<UnixStream>,
    folder: String,
}

impl Main {
    fn started(mut reads: UnixStream, folder: String) -> Arc<Main> {
        let main = Arc::new(Main { asked: Default::default(), more: Condvar::new(), answers: Mutex::new(reads.try_clone().unwrap()), folder });
        let own = main.clone();
        std::thread::spawn(move || {
            assert_eq!(read_frame(&mut reads).unwrap().unwrap().0, HELLO);
            write_frame(&mut *own.answers.lock().unwrap(), INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            while let Ok(Some((kind, body))) = read_frame(&mut reads) {
                if kind != REQUEST || body.len() < 8 {
                    continue;
                }
                let text = String::from_utf8_lossy(&body[8..]).into_owned();
                match text.split_once("/i/").and_then(|(_, rest)| rest.split('.').next()) {
                    Some(name) => {
                        own.asked.lock().unwrap().insert(name.to_owned(), body[..8].to_vec());
                        own.more.notify_all();
                    }
                    None => write_frame(&mut *own.answers.lock().unwrap(), REPLY, &[&body[..8], b"{}"].concat()).unwrap(),
                }
            }
        });
        main
    }

    /// Whether a picture was asked for, by now or within ten seconds, no frame drawn meanwhile.
    fn was_asked(&self, name: &str) -> bool {
        let asked = self.asked.lock().unwrap();
        self.more.wait_timeout_while(asked, Duration::from_secs(10), |a| !a.contains_key(name)).unwrap().0.contains_key(name)
    }

    /// Answers for a picture, and waits until the window has the answer.
    fn answer(&self, name: &str) {
        assert!(self.was_asked(name), "{name}");
        let (before, id) = (pictures_come(), self.asked.lock().unwrap()[name].clone());
        let answer = format!(r#"{{"path":"{}/a.png"}}"#, self.folder);
        write_frame(&mut *self.answers.lock().unwrap(), REPLY, &[&id[..], answer.as_bytes()].concat()).unwrap();
        let started = Instant::now();
        while pictures_come() == before {
            assert!(started.elapsed().as_secs() < 10, "{name} never came");
            std::thread::yield_now();
        }
    }
}

/// A frame, and when it began and ended.
fn frame(view: &mut View) -> (Instant, Instant) {
    let began = Instant::now();
    view.frame(&mut FakeHost::default(), &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    (began, Instant::now())
}

#[test]
fn a_picture_near_the_window_waits_for_no_other_one() {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let dir = std::env::temp_dir().join(format!("lilyframe-pictures-pace-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), lilyframe_host::files::base64_decode(PNG).unwrap()).unwrap();
    let image = |name: &str, top: u32, more: &str| format!("<img {more} src='/i/{name}.png' style='top: {top}px'>");
    let page = [image("far1", 9000, ""), image("near", 1400, ""), image("far2", 9000, ""), image("lazy", 5000, "loading=lazy")].concat();
    let style = "body { margin: 0; height: 30000px } img { position: absolute; width: 300px; height: 300px }";
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><body>{page}")).unwrap();
    let (window_side, main_side) = UnixStream::pair().unwrap();
    let main = Main::started(main_side, dir.to_string_lossy().into_owned());
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    show_before_pictures();
    // (Its folder stands for the web's address of the page.)
    lilyframe_compiler::site::set_scheme_site(&lilyframe_compiler::site::full_path(&dir.to_string_lossy()), "https://page.test");
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    frame(&mut view);

    // A picture 1,100 px below the window comes just after a part of the others was brought in: it is due as soon as that
    // part and its layout have taken a quarter of the time, not 50 ms later.
    main.answer("far1");
    std::thread::sleep(Duration::from_millis(60));
    let (began, ended) = frame(&mut view);
    main.answer("near");
    let due = view.wake_at().expect("due");
    assert!(due <= began + (ended - began) * 4, "due {:?} after a frame of {:?} began", due - began, ended - began);
    while Instant::now() < due {
        std::thread::yield_now();
    }
    let (began, _) = frame(&mut view);
    // One 9,000 px below, which nobody sees, waits for those that may come with it: one layout for all of them.
    main.answer("far2");
    assert!(view.wake_at().expect("due") >= began + Duration::from_millis(50));

    // Scrolled near it, a lazy image is asked for by that very frame.
    assert!(!main.asked.lock().unwrap().contains_key("lazy"));
    view.set_scroll_y(4000.0);
    frame(&mut view);
    assert!(main.was_asked("lazy"), "not by the frame that found it");
    let _ = std::fs::remove_dir_all(&dir);
}
