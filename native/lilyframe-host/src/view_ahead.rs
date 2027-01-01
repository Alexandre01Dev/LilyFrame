//! The pictures a page's scroll is about to bring into the window, decoded before they come. A picture is decoded by a
//! worker and drawn by the frame after: begun as it came within `CULL_MARGIN` of the window, it was seen a frame or two
//! late from 12,000 px a second on, an empty box meanwhile. Chromium 152 shows none late in the same pages at 24,000 px a
//! second (docs/browser-tests.md, "Pictures ready before they come into view").

use super::{Host, View};
use crate::core;
use crate::draw::{DrawList, Rect, snap};
use crate::paint_order::ClipStep;
use std::time::{Duration, Instant};

/// The pictures decoded ahead are those the page comes to in this time, at the speed it scrolls (seconds)...
const READY: f32 = 0.1;
/// ... and no further than this from the window, in px: the distance Chromium asks for a lazy image's file at.
const MOST_AHEAD: f32 = 1250.0;
/// The speed is the scroll's over this long at least: a wheel's step is no speed.
const OVER: Duration = Duration::from_millis(40);

/// What the page scrolled lately (`View::look_ahead`).
pub(crate) struct Ahead {
    from: f32,
    at: Instant,
    /// How far beyond the window its pictures are made ready, above and below. Nothing at rest.
    pub(crate) reach: (f32, f32),
    /// The pictures this frame's walk came past there: how far from the window, their command and where they are.
    found: Vec<(f32, usize, Rect)>,
    /// What painting them gives, drawn nowhere.
    list: DrawList,
    /// The steps gone over in clips the walk passes over, for a test to count.
    pub(crate) steps: u64,
}

impl Ahead {
    pub(crate) fn new() -> Ahead {
        Ahead { from: 0.0, at: Instant::now(), reach: (0.0, 0.0), found: Vec::new(), list: DrawList::new(), steps: 0 }
    }

    pub(crate) fn looks(&self) -> bool {
        self.reach != (0.0, 0.0)
    }
}

impl View {
    /// How far ahead of the window pictures are made ready from this frame on, by the page's own scroll. (A box that
    /// scrolls inside the page has its margin alone, as before.)
    pub(crate) fn look_ahead(&mut self, now: Instant) {
        let since = now.saturating_duration_since(self.ahead.at);
        if since < OVER {
            return;
        }
        let ahead = ((self.scroll_y - self.ahead.from) / since.as_secs_f32() * READY).clamp(-MOST_AHEAD, MOST_AHEAD);
        self.ahead.reach = ((-ahead).max(0.0), ahead.max(0.0));
        (self.ahead.from, self.ahead.at) = (self.scroll_y, now);
    }

    /// A fill the walk passes over, out of the window: noted when it is a picture about to come in, and not cut away by
    /// the clips it is in (`within`, None without any).
    pub(crate) fn note_ahead(&mut self, command: usize, owner: Option<usize>, rect: Rect, within: impl FnOnce(&View) -> Option<Rect>) {
        let (window, near) = (self.bounds, self.near_ahead());
        let has = |n: usize| self.page.nodes[n].image.is_some() || self.page.nodes[n].background.is_some();
        // (Not a video, whose frames are the moment's.)
        let is_picture = |n: usize| has(n) && !self.videos.contains_key(&n);
        if owner.is_some_and(is_picture) && meet(&rect, &near).is_some() && within(self).is_none_or(|clip| meet(&rect, &clip).is_some()) {
            let away = (window.y - rect.y - rect.h).max(rect.y - window.y - window.h).max(0.0);
            self.ahead.found.push((away, command, rect));
        }
    }

    /// The window and what the page's scroll is about to bring into it.
    fn near_ahead(&self) -> Rect {
        let (window, (above, below)) = (self.bounds, self.ahead.reach);
        Rect::new(window.x, window.y - above, window.w, window.h + above + below)
    }

    /// Where a command of the page's is in the window.
    fn command_at(&self, walk: &Walk<'_>, command: usize) -> Rect {
        let r = &walk.commands[command].rect;
        Rect::new(self.bounds.x + r.x, self.bounds.y + r.y + self.shift(walk.owners[command]), r.width, r.height)
    }

    /// What the clips open now leave to be seen together, wherever the window is: the page's own clip is the window.
    pub(crate) fn clip_of(&self, walk: &Walk<'_>, open: &[usize]) -> Option<Rect> {
        let root = Some(self.page.root());
        let mut clips = open.iter().filter(|&&c| walk.owners[c] != root).map(|&c| self.command_at(walk, c));
        let first = clips.next()?;
        Some(clips.fold(first, |a, b| meet(&a, &b).unwrap_or_default()))
    }

    /// The pictures of a clip the walk passes over whole, from its step to the one that closes it (`first` to `last`, in
    /// the clips `open`): nothing of it is drawn, nor does it take a mask of the frame's. Those inside a transformation,
    /// whose place is not known, are left. (A clip the scroll is not about to reach is still passed over in one step.)
    pub(crate) fn note_clip_ahead(&mut self, walk: &Walk<'_>, open: &[usize], scale: f32, first: usize, last: usize) {
        let (near, around) = (self.near_ahead(), self.clip_of(walk, open));
        let mut clips: Vec<(usize, Rect)> = Vec::new();
        let mut turned = 0usize;
        let mut next = first;
        while next <= last {
            let k = next;
            next += 1;
            self.ahead.steps += 1;
            clips.retain(|&(closed, _)| closed >= k);
            let step = walk.steps[k];
            if step.pop || step.layer.is_some() {
                continue;
            }
            let kind = walk.commands[step.command].kind;
            let closed = walk.ends[k].closed_at;
            if !step.clip && kind == core::PAINT_PUSH_TRANSFORM {
                turned += 1;
            } else if !step.clip && kind == core::PAINT_POP_TRANSFORM {
                turned = turned.saturating_sub(1);
            } else if turned == 0 && (step.clip || kind == core::PAINT_PUSH_CLIP) && closed != ClipStep::NONE {
                let (rect, within) = (self.command_at(walk, step.command), clips.last().map(|c| c.1).or(around));
                match within.map_or(Some(rect), |w| meet(&rect, &w)).filter(|cut| meet(cut, &near).is_some()) {
                    Some(cut) => clips.push((closed as usize, cut)),
                    None => next = closed as usize + 1,
                }
            } else if turned == 0 && kind == core::PAINT_FILL {
                let rect = snap(self.command_at(walk, step.command), scale);
                self.note_ahead(step.command, walk.owners[step.command], rect, |_| clips.last().map(|c| c.1).or(around));
            }
        }
    }

    /// The pictures the walk noted, once all that is seen has been asked for: the nearest first, for the host has few
    /// decoders. Each is painted as it will be, so that it is decoded at the size it will be drawn at, in a list that is
    /// drawn nowhere (`shown`: the frame's own). They take the room and the time the others leave (`Host::pictures_ahead`).
    pub(crate) fn ready_ahead(&mut self, host: &mut dyn Host, shown: &DrawList, owners: &[Option<usize>], commands: &[core::PaintCommand], scale: f32) {
        let mut found = std::mem::take(&mut self.ahead.found);
        if !found.is_empty() && host.pictures_ahead(true) {
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            let decoding = self.images_decoding;
            let mut list = std::mem::take(&mut self.ahead.list);
            (list.round_shapes, list.cut_shapes, list.fine_shapes, list.round_clips) = (shown.round_shapes, shown.cut_shapes, shown.fine_shapes, shown.round_clips);
            list.turned_cuts = shown.turned_cuts;
            for &(_, k, rect) in &found {
                list.clear();
                // (Not its shadows: they are made as it comes.)
                (list.blur_budget, list.stand_ins, list.pixel_scale) = (0, 0, shown.pixel_scale);
                self.paint_fill(host, &mut list, &commands[k], owners[k], rect, scale, None, commands);
            }
            list.clear();
            (self.ahead.list, self.images_decoding) = (list, decoding);
            host.pictures_ahead(false);
        }
        found.clear();
        self.ahead.found = found;
    }
}

/// The part two rectangles have in common, None when they have none.
fn meet(a: &Rect, b: &Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = ((a.x + a.w).min(b.x + b.w) - x, (a.y + a.h).min(b.y + b.h) - y);
    (w > 0.0 && h > 0.0).then_some(Rect::new(x, y, w, h))
}

/// What the painting goes over.
pub(crate) struct Walk<'a> {
    pub(crate) steps: &'a [crate::paint_order::Step],
    pub(crate) ends: &'a [ClipStep],
    pub(crate) commands: &'a [core::PaintCommand],
    pub(crate) owners: &'a [Option<usize>],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Glyph, ImageTexture};

    /// A host that has every picture, and keeps the names of those it is asked for: apart, those it is told are ahead.
    #[derive(Default)]
    struct Asked {
        ahead: bool,
        seen: Vec<String>,
        coming: Vec<String>,
    }

    impl crate::scrollbar::Textures for Asked {
        fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            make();
            1
        }
    }

    impl Host for Asked {
        fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
            None
        }
        fn image(&mut self, key: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
            let name = key.rsplit(['\\', '/']).next()?.split('.').next()?.to_owned();
            if self.ahead { &mut self.coming } else { &mut self.seen }.push(name);
            Some(ImageTexture { texture: 5, width: 300, height: 300 })
        }
        fn image_size(&self, _: &str) -> Option<(u32, u32)> {
            Some((300, 300))
        }
        fn pictures_ahead(&mut self, on: bool) -> bool {
            self.ahead = on;
            true
        }
        fn has_image(&self, _: &str) -> bool {
            true
        }
        fn is_svg(&self, _: &str) -> bool {
            false
        }
        fn clipboard_set(&mut self, _: &str) {}
        fn clipboard_get(&mut self) -> Option<String> {
            None
        }
    }

    /// 60 pictures of 300 px one under the other in a window of 700; the 8th and the 24th in a box with rounded corners
    /// that cuts another one away.
    fn page() -> View {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let dir = std::env::temp_dir().join(format!("lf-ahead-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picture = crate::files::base64_decode(PNG).unwrap();
        let mut body = String::new();
        for k in 0..60 {
            std::fs::write(dir.join(format!("p{k}.png")), &picture).unwrap();
            let top = k * 300;
            if k == 8 || k == 24 {
                std::fs::write(dir.join(format!("cut{k}.png")), &picture).unwrap();
                body += &format!("<div style='top: {top}px'><img src=p{k}.png><img src=cut{k}.png></div>");
            } else {
                body += &format!("<img src=p{k}.png style='top: {top}px'>");
            }
        }
        let style = "body { margin: 0; height: 18000px } body > * { position: absolute; left: 0 }\
            div { width: 300px; height: 300px; overflow: hidden; border-radius: 20px } img { display: block; width: 300px; height: 300px }";
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><body>{body}")).unwrap();
        let view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 700.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view
    }

    /// What a frame asks for once the page has gone to `y` in the last 50 ms, and the list it drew.
    fn frame_at(view: &mut View, y: f32) -> (Asked, DrawList) {
        view.ahead.at = Instant::now() - Duration::from_millis(50);
        view.set_scroll_y(y);
        let (mut host, mut list) = (Asked::default(), DrawList::new());
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 700.0), 1.0).unwrap();
        host.seen.sort();
        host.seen.dedup();
        (host, list)
    }

    /// Before, a picture was asked for 128 px before it came into view, at any speed: at 24,000 px a second one of ten was
    /// seen as an empty box.
    #[test]
    fn a_page_scrolled_fast_asks_for_the_pictures_it_comes_to() {
        let mut view = page();
        let (at_rest, _) = frame_at(&mut view, 0.0);
        assert_eq!((at_rest.seen, at_rest.coming.len()), (vec!["p0".to_owned(), "p1".into(), "p2".into()], 0), "nothing ahead at rest");
        // Down: the nearest first, those in a clip that is itself out of the window too, but not what that clip cuts away.
        let (down, list) = frame_at(&mut view, 6000.0);
        assert_eq!((down.seen.join(" "), down.coming.join(" ")), ("p19 p20 p21 p22".into(), "p23 p24 p25 p26".into()));
        // Not drawn, nor a mask taken for the box they are in.
        assert!(list.items.iter().all(|i| i.rect.y < 700.0 + 128.0), "{:?}", list.items.iter().map(|i| i.rect.y).collect::<Vec<_>>());
        assert_eq!(list.mask_budget, frame_at(&mut view, 6000.0).1.mask_budget);
        // Up: the nearest first, though it is the last in the page.
        let (up, _) = frame_at(&mut view, 3000.0);
        assert_eq!((up.seen.join(" "), up.coming.join(" ")), ("p10 p11 p12 p9".into(), "p8 p7 p6 p5".into()));
        let (rests, _) = frame_at(&mut view, 3000.0);
        assert_eq!(rests.coming.len(), 0, "nothing ahead once it rests");
    }

    /// A list of 5,000 rows that clip, scrolled fast: those near are looked into, each of the others is one step.
    #[test]
    fn the_rows_far_away_are_not_looked_into() {
        let dir = std::env::temp_dir().join(format!("lf-ahead-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let row = "<div><p>one</p><p>two</p><p>three</p><p>four</p><p>five</p><p>six</p></div>";
        let style = "body { margin: 0 } div { height: 100px; overflow: hidden } p { margin: 0; background: #eee }";
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><body>{}", row.repeat(5000))).unwrap();
        let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 700.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        frame_at(&mut view, 0.0);
        assert_eq!(view.ahead.steps, 0, "at rest");
        frame_at(&mut view, 200_000.0);
        assert!((20..1000).contains(&view.ahead.steps), "{} steps, of the 14 of each row", view.ahead.steps);
    }

    /// As far as the page scrolls in 100 ms, 1,250 px at the most, on the side it goes to.
    #[test]
    fn the_faster_a_page_scrolls_the_further_it_looks() {
        let mut view = page();
        let mut now = Instant::now();
        (view.ahead.from, view.ahead.at) = (0.0, now);
        let mut after = |view: &mut View, ms: u64, y: f32| {
            now += Duration::from_millis(ms);
            view.set_scroll_y(y);
            view.look_ahead(now);
            (view.ahead.reach.0.round(), view.ahead.reach.1.round())
        };
        assert_eq!(after(&mut view, 50, 150.0), (0.0, 300.0), "3,000 px a second");
        assert_eq!(after(&mut view, 50, 750.0), (0.0, 1200.0), "12,000");
        assert_eq!(after(&mut view, 50, 3750.0), (0.0, 1250.0), "60,000");
        assert_eq!(after(&mut view, 8, 3650.0), (0.0, 1250.0), "a step within 40 ms is no speed yet");
        assert_eq!(after(&mut view, 42, 3450.0), (600.0, 0.0), "6,000, up");
        assert_eq!(after(&mut view, 50, 3450.0), (0.0, 0.0), "at rest");
    }
}
