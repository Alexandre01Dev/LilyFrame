//! macOS: a WebContentsView's page host (`--view-out <socket>`): the FrogLight that runs a view's page for its
//! webContents' whole life, whichever window shows it (docs/electron-compat.md, "Windows").
//!
//! The window its view is in connects to its socket (lilyframe-host's view_link.rs) and tells it the view's layout and
//! the user's input over it; the page host lays its page out at the view's size, gives it the input as its own window's,
//! and draws each frame into a surface it shares with the window's process (view_surface.rs), saying FRAME on the link
//! once the frame is whole. Its own window is never shown. A view moved to another window: the new window connects,
//! and the page goes on as it was (its scripts, its timers, its state); the old window's link is closed.

use lilyframe_host::view_link::{self, Channel, Input, Layout, Listener, Region, kind};

use crate::view_surface::{Pool, SurfaceSender};

pub struct ViewOut {
    listener: Listener,
    /// The view's webContents' id (the page host's window id): which view the surfaces sent are for.
    view: u64,
    link: Option<Channel>,
    sender: Option<SurfaceSender>,
    /// The view's layout as its window last said it (None: not said yet, or no window).
    pub layout: Option<Layout>,
    /// The last window's layout, kept while no other has said its own.
    last: Option<Layout>,
    pool: Pool,
    seq: u64,
    /// When the latest input given since the last frame was sent (the window's clock: view_link::now_us).
    input_sent: u64,
    cursor: Option<i32>,
    regions: Option<Vec<Region>>,
    /// A frame was laid out but not drawn (every surface on screen or on its way): drawn once one is given back.
    pub starved: bool,
}

/// What the view's window said since the last turn.
#[derive(Default)]
pub struct Polled {
    /// The input over the view, in order.
    pub inputs: Vec<Input>,
    /// The window, the layout or the focus changed: a frame is drawn for it.
    pub changed: bool,
    /// A surface was given back while a frame waited for one.
    pub unstarved: bool,
}

impl ViewOut {
    /// Listens at `path` for the window of view `view`, those that say `token`.
    pub fn bind(path: &str, token: &str, view: u64) -> Result<ViewOut, String> {
        Ok(ViewOut {
            listener: Listener::bind(path, token)?,
            view,
            link: None,
            sender: None,
            layout: None,
            last: None,
            pool: Pool::default(),
            seq: 0,
            input_sent: 0,
            cursor: None,
            regions: None,
            starved: false,
        })
    }

    /// Whether a window shows the view now: linked, its rendezvous found, the view laid out and seen. Its size in points
    /// and pixels then.
    pub fn showing(&self) -> Option<Layout> {
        let layout = self.layout?;
        (self.link.is_some() && self.sender.is_some() && layout.visible && layout.width > 0.0 && layout.height > 0.0).then_some(layout)
    }

    /// The layout the page is laid out at: its window's, else the last window's (a view taken out of its window or
    /// moved to another keeps its size, as in Electron; None before any window).
    pub fn laid_out(&self) -> Option<Layout> {
        self.layout.or(self.last)
    }

    /// Whether the keys go to the page (its window focused, the view's page the focused one): None without a window.
    pub fn focused(&self) -> Option<bool> {
        self.link.as_ref().map(|_| self.layout.is_some_and(|l| l.focused))
    }

    /// What the window said since the last turn (a new window taking the view first: the last connected wins).
    pub fn poll(&mut self) -> Polled {
        let mut out = Polled::default();
        for (hello, channel) in self.listener.accept() {
            if let Some(old) = self.link.take() {
                old.close();
            }
            self.sender = match SurfaceSender::look_up(&hello.rendezvous) {
                Ok(s) => Some(s),
                Err(why) => {
                    eprintln!("view out: window {}'s rendezvous: {why}", hello.window);
                    None
                }
            };
            self.link = Some(channel);
            self.reset();
            out.changed = true;
        }
        if self.link.as_ref().is_some_and(|l| l.closed()) {
            self.link = None;
            self.sender = None;
            self.reset();
            out.changed = true;
        }
        let Some(link) = self.link.as_ref() else { return out };
        for (k, body) in link.take() {
            let text = String::from_utf8_lossy(&body);
            match k {
                kind::LAYOUT => {
                    if let Some(layout) = Layout::parse(&text)
                        && self.layout != Some(layout)
                    {
                        self.layout = Some(layout);
                        out.changed = true;
                    }
                }
                kind::INPUT => {
                    if let Some((input, sent)) = Input::parse(&text) {
                        self.input_sent = self.input_sent.max(sent);
                        out.inputs.push(input);
                    }
                }
                kind::RELEASE => {
                    let surface = lilyframe_host::json::parse(&text).and_then(|j| j.get("surface").and_then(lilyframe_host::json::Json::num));
                    if let Some(s) = surface {
                        self.pool.release(s as u32);
                        if std::mem::take(&mut self.starved) {
                            out.unstarved = true;
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Another window (or none): nothing of the last one's kept.
    fn reset(&mut self) {
        self.last = self.layout.or(self.last);
        self.layout = None;
        self.pool.new_window();
        self.cursor = None;
        self.regions = None;
        self.starved = false;
    }

    /// The framebuffer the next frame is drawn into (`w` by `h` pixels), bound by the caller; None when none is free
    /// (the frame is then not drawn: `starved`).
    pub fn begin(&mut self, w: i32, h: i32) -> Option<u32> {
        match self.pool.acquire(w, h) {
            Ok(Some(fbo)) => Some(fbo),
            Ok(None) => {
                self.starved = true;
                None
            }
            Err(why) => {
                eprintln!("view out: no surface to draw into: {why}");
                self.starved = true;
                None
            }
        }
    }

    /// The frame drawn into the surface `begin` gave: finished, its surface sent to the window if it never was, FRAME
    /// said. False when it could not be sent.
    pub fn end(&mut self) -> bool {
        let Some((id, w, h, announce, dropped)) = self.pool.finish() else { return false };
        let sent = !announce || match (self.sender.as_ref(), self.pool.surface(id)) {
            (Some(sender), Some(io)) => sender.send(self.view, id, io),
            _ => false,
        };
        self.pool.announced(id, sent);
        let Some(link) = self.link.as_ref().filter(|_| sent) else { return false };
        self.seq += 1;
        let frame = view_link::Frame { surface: id, width: w, height: h, seq: self.seq, input: std::mem::take(&mut self.input_sent), dropped };
        link.send(kind::FRAME, &frame.to_json());
        true
    }

    /// The pointer's look over the page (0 the default, else a CSS keyword's index + 1), told when it changed.
    pub fn cursor(&mut self, cursor: i32) {
        if let Some(link) = self.link.as_ref()
            && self.cursor != Some(cursor)
        {
            self.cursor = Some(cursor);
            link.send(kind::CURSOR, &format!("{{\"cursor\":{cursor}}}"));
        }
    }

    /// The page's draggable regions (the view's points), told when they changed.
    pub fn regions(&mut self, regions: Vec<Region>) {
        if let Some(link) = self.link.as_ref()
            && self.regions.as_ref() != Some(&regions)
        {
            link.send(kind::REGIONS, &view_link::regions_to_json(&regions));
            self.regions = Some(regions);
        }
    }
}

/// An RRGGBBAA colour premultiplied by its alpha (a surface's pixels are, as Core Animation reads them).
pub fn premultiplied(rgba: u32) -> u32 {
    let a = rgba & 0xFF;
    let c = |shift: u32| (((rgba >> shift) & 0xFF) * a / 255) << shift;
    c(24) | c(16) | c(8) | a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_surface::Rendezvous;
    use std::time::{Duration, Instant};

    fn poll_until(out: &mut ViewOut, mut done: impl FnMut(&Polled, &ViewOut) -> bool) -> Polled {
        let until = Instant::now() + Duration::from_secs(5);
        let mut all = Polled::default();
        while Instant::now() < until {
            let p = out.poll();
            all.changed |= p.changed;
            all.unstarved |= p.unstarved;
            all.inputs.extend(p.inputs);
            if done(&all, out) {
                return all;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("never came");
    }

    /// A view's page host goes on through its view's move to another window: the window that connects last takes the
    /// view (its layout, its input), the one before is let go, and nothing of what it said is kept.
    #[test]
    fn the_window_that_connects_last_takes_the_view() {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-9.sock");
        let path = path.to_str().unwrap();
        let name = |n: u32| format!("org.lilyframe.views.test.{}.{n}", std::process::id());
        let (first_rv, second_rv) = (Rendezvous::check_in_as(&name(1)).unwrap(), Rendezvous::check_in_as(&name(2)).unwrap());
        let mut out = ViewOut::bind(path, "tok", 9).unwrap();
        assert!(out.showing().is_none() && out.focused().is_none(), "no window yet");

        let first = view_link::connect(path, "tok", 1, &first_rv.name).unwrap();
        let layout = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: true, background: 0xFFFF_FFFF };
        first.send(kind::LAYOUT, &layout.to_json());
        first.send(kind::INPUT, &Input::Move { x: 5.0, y: 6.0 }.to_json(view_link::now_us()));
        let got = poll_until(&mut out, |p, o| o.layout.is_some() && !p.inputs.is_empty());
        assert!(got.changed);
        assert_eq!(got.inputs, vec![Input::Move { x: 5.0, y: 6.0 }]);
        assert_eq!(out.showing(), Some(layout));
        assert_eq!(out.focused(), Some(true));

        // Moved to another window: it connects; the first one's link is closed, its layout forgotten until the new
        // one says its own.
        let second = view_link::connect(path, "tok", 2, &second_rv.name).unwrap();
        poll_until(&mut out, |p, o| p.changed && o.layout.is_none());
        assert_eq!(out.laid_out(), Some(layout), "laid out at the size it had until the new window says its own");
        let until = Instant::now() + Duration::from_secs(5);
        while !first.closed() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(first.closed(), "the window it left let go");
        let hidden = Layout { visible: false, focused: false, ..layout };
        second.send(kind::LAYOUT, &hidden.to_json());
        poll_until(&mut out, |_, o| o.layout == Some(hidden));
        assert_eq!(out.laid_out(), Some(hidden));
        assert_eq!(out.showing(), None, "laid out but not seen: not drawn");
        assert_eq!(out.focused(), Some(false));
        drop(out);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_colour_is_premultiplied_by_its_alpha() {
        assert_eq!(premultiplied(0x1C19_17FF), 0x1C19_17FF);
        assert_eq!(premultiplied(0xFF80_0080), 0x8040_0080);
        assert_eq!(premultiplied(0x1234_5600), 0);
    }
}
