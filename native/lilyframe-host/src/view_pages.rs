//! The pages of an Electron window's WebContentsViews, drawn in the window as Electron draws them (unbound-electron's
//! `WebContentsView`): each view's page is a page of its own in the window's process, with its own document, layout
//! and JS world, its own preload, and its own link to the main process (`electron::connect_page`, as Electron keeps a
//! renderer per webContents). It is drawn over the window's page at its view's bounds (window coordinates, DIPs), in
//! the order of the window's view tree, clipped by the views around it, as the main process lays them out
//! (`viewLayout`). The pointer goes to the topmost visible page under it (or the one a press began on, until the
//! buttons are up), the keys to the focused one (a press focuses it, and so does `webContents.focus()`).
//!
//! The window asks for each page with a command of its own link (`viewPage`, `viewPageDrop`, `viewLayout`): the
//! host's FrogLight passes them here (`command`), calls `before_frame` and `frame` around its own page's, and gives
//! its input here first (`pointer`, `key`…), the window's page getting what no view's page took.
//!
//! Where the window can show another process's frames (macOS), a view's page runs in a page host of its own instead
//! (`viewRemote`, view_link.rs): it lives as long as its webContents, whatever window its view is in, and a page busy
//! there holds up nothing here. Such a page is a `RemotePage`: the window routes the input to it as to a page of its
//! own (in the view's points), and its compositor shows its latest frame at its place (`layers`). The pages drawn here
//! are then the fallback, where that cannot be done.
//!
//! Either way, a trackpad gesture stays with the page it began over until it ends (`GestureLatch`), a press on a
//! page's draggable region moves a frameless window (`PointerRoute::drag`), and a plain `View`'s background is drawn
//! in the views' paint order.

use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::composing::{Composing, TextCaret};
use crate::draw::{DrawList, Rect, Tilt};
use crate::failed::Broken;
use crate::frames::{FrameSite, Worlds};
use crate::grants::Grants;
use crate::images::ImageStore;
use crate::input::{Pointer, PointerKind, keys};
use crate::json::{self, Json};
use crate::scripts::JsWorld;
use crate::session::LiveScripts;
use crate::switches;
use crate::view::transition::Leaving;
use crate::view::{CursorShape, Host, View, ViewOptions};
use crate::view_link::{self, Frame, Input, Layout, Region};

/// A view's page's JS world, and the factory of its iframes' worlds (which share its ports): None without a JS bridge.
pub type PageWorlds = Rc<dyn Fn() -> Option<(Box<dyn JsWorld>, Option<Worlds>)>>;

/// A view's page's Froglet logic as its world, from its script, its site's folder and its document: None where it does not
/// run. Asked for only for a page the main process grants it (`Given::native`), never for one of the web.
pub type NativeWorlds = Rc<dyn Fn(&crate::froglet::Script, &str, &str) -> Option<Box<dyn JsWorld>>>;

/// What a page is given beside its site (`viewPage`'s `grant` and `clear`): its native Froglet logic, and a clear canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub native: bool,
    pub clear: bool,
}

impl Given {
    fn parse(cmd: &Json) -> Given {
        let names = cmd.get("grant").map(Json::array).unwrap_or(&[]);
        Given {
            native: names.iter().any(|n| n.str() == Some(crate::grants::FROGLET_NATIVE)),
            clear: cmd.get("clear").and_then(Json::boolean) == Some(true),
        }
    }
}

/// The size a page is compiled for when the window does not say its view's (its first frame lays it out again).
const DEFAULT_SIZE: (f64, f64) = (800.0, 600.0);

/// Chromium's page background when a view sets none: white.
pub const DEFAULT_BACKGROUND: u32 = 0xFFFF_FFFF;

/// Where a view's page is shown, as the main process lays the window's views out: its view's bounds and what the views
/// around it leave of them (`clip`), in window coordinates, whether it is shown (it and every view around it visible),
/// and the colour under the page (RRGGBBAA; 0 for none). A plain `View` (`plain`, id 0) has no page: its background
/// alone is drawn, in its place in the paint order. `radius`: its corners', in points, what it shows cut to them.
/// `transform`: how its page is turned about its centre (the 16 numbers of a CSS matrix3d; None: flat), `opacity`: how
/// opaque it is, both where a compositor shows it (`layers`) and in the window's own frame (`frame`: `Placement::plane`).
/// `mirror`: a plain view that shows what a page shows (its reflection, its side when it is turned); in the window's own
/// frame, its background alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub id: u64,
    pub bounds: Rect,
    pub clip: Rect,
    pub radius: f32,
    pub transform: Option<Turn>,
    pub opacity: f32,
    pub visible: bool,
    pub background: u32,
    pub plain: bool,
    /// A plain view that shows a page's frame.
    pub mirror: Option<Mirror>,
}

/// What a plain view shows of a page: its frame, or one thing of it given apart (`part`, its number; 0: the whole page). A
/// thing given apart is shown where it is on the page, moved by the view's own place; its turn is about the centre of the
/// page, so that the page's own turn, given to it, leaves it on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    pub id: u64,
    /// How bright it is (0 to 1).
    pub light: f32,
    pub part: u32,
}

/// The 16 numbers of a CSS matrix3d, in its order (a perspective's with them).
pub type Turn = [f32; 16];

impl Placement {
    /// A page shown whole at `bounds`, flat, opaque, its corners square.
    pub fn whole(id: u64, bounds: Rect, background: u32) -> Placement {
        Placement { id, bounds, clip: bounds, radius: 0.0, transform: None, opacity: 1.0, visible: true, background, plain: false, mirror: None }
    }

    /// What of the page is seen: its bounds within its clip.
    pub fn shown(&self) -> Rect {
        self.bounds.intersect(&self.clip)
    }

    /// The plane it is seen on when it is turned: its turn about the centre of what is seen of it, as Core Animation turns a
    /// layer about its own, of the window's points; and that centre.
    fn plane(&self) -> Option<(Tilt, (f32, f32))> {
        let t = self.transform?.map(f64::from);
        let r = self.shown();
        let middle = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (cx, cy) = (f64::from(middle.0), f64::from(middle.1));
        // (What of a matrix3d a box without depth shows: its third row and column are left out.)
        let from_centre = |row: [f64; 3]| [row[0], row[1], row[2] - row[0] * cx - row[1] * cy];
        let w = from_centre([t[3], t[7], t[15]]);
        let back = |row: [f64; 3], c: f64| -> [f64; 3] { std::array::from_fn(|k| from_centre(row)[k] + c * w[k]) };
        Some(([back([t[0], t[4], t[12]], cx), back([t[1], t[5], t[13]], cy), w], middle))
    }

    /// What it shows from here on, until `true` is answered by a `pop_layer`: turned and faded as it is. False: it is flat
    /// and opaque, and nothing was pushed.
    fn begin(&self, list: &mut DrawList) -> bool {
        if !self.visible || self.shown().is_empty() || !switches::on(switches::RELIEF) {
            return false;
        }
        match self.plane() {
            Some((plane, middle)) => list.push_turned_layer(self.opacity, &plane, middle),
            None if self.opacity < 1.0 => list.push_layer(self.opacity),
            None => return false,
        }
        true
    }

    /// The view kept within `room`, the part of the window the inspector's panel leaves (`ViewPages::set_room`): what
    /// went past the panel's edge is taken off its size, so that its page is laid out beside the panel, as the window's
    /// own page is, and not under it.
    fn within(&self, room: Rect) -> Placement {
        let b = self.bounds;
        let bounds = Rect::new(b.x, b.y, (room.right() - b.x).min(b.w).max(0.0), (room.bottom() - b.y).min(b.h).max(0.0));
        Placement { bounds, clip: self.clip.intersect(&room), ..*self }
    }

    /// Whether the point (window coordinates) is on what is seen of the page. A page turned is a picture of it: what is
    /// pressed there is the window's own.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let r = self.shown();
        self.visible
            && self.transform.is_none() && !r.is_empty() && r.contains(x, y)
    }
}

/// A page's picture (its texture, premultiplied, its size in pixels and where it is in the texture) as it is placed, `scale`
/// pixels to a point; its background alone before the first one.
pub fn draw_picture(list: &mut DrawList, place: &Placement, picture: Option<(u32, (u32, u32), Rect)>, scale: f32) {
    let shown = place.shown();
    if !place.visible || shown.is_empty() {
        return;
    }
    let turned = place.begin(list);
    let rounded = list.push_rounded_clip(shown, [if shown == place.bounds { place.radius } else { 0.0 }; 4], scale);
    let picture = picture.filter(|&(texture, (w, h), _)| texture != 0 && w > 0 && h > 0);
    let at = picture.map(|(_, (w, h), _)| Rect::new(place.bounds.x, place.bounds.y, w as f32 / scale, h as f32 / scale));
    // (One of the size it had before: what it does not reach.)
    if at.is_none_or(|at| at.w + 0.01 < place.bounds.w || at.h + 0.01 < place.bounds.h) && place.background & 0xFF != 0 {
        list.rect(place.bounds, place.background, 0.0, None);
    }
    if let (Some((texture, _, uv)), Some(at)) = (picture, at) {
        list.picture(texture, at, uv, 0xFFFF_FFFF);
    }
    list.pop_rounded_clip(rounded);
    if turned {
        list.pop_layer();
    }
}

/// The views' layout the main process sent (`{views: [{id, x, y, width, height, clip, radius, visible, background}]}`), bottom
/// to top, plain views (`plain: true`, no id) among them; an entry without an id or bounds is left out, and so is a
/// plain view with no colour (it draws nothing).
pub fn parse_layout(cmd: &Json) -> Vec<Placement> {
    let num = |j: &Json, k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite()).map(|v| v as f32);
    let rect = |j: &Json| -> Option<Rect> { Some(Rect::new(num(j, "x")?, num(j, "y")?, num(j, "width")?.max(0.0), num(j, "height")?.max(0.0))) };
    cmd.get("views")
        .map(Json::array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|v| {
            let plain = v.get("plain").and_then(Json::boolean).unwrap_or(false);
            let id = if plain { 0 } else { v.get("id").and_then(Json::num).filter(|n| *n >= 1.0)? as u64 };
            let bounds = rect(v)?;
            let clip = v.get("clip").and_then(rect).unwrap_or(bounds);
            let radius = num(v, "radius").unwrap_or(0.0).max(0.0);
            let opacity = num(v, "opacity").unwrap_or(1.0).clamp(0.0, 1.0);
            let transform = v.get("transform").and_then(|t| {
                let all: Vec<f32> = t.array().iter().filter_map(Json::num).filter(|n| n.is_finite()).map(|n| n as f32).collect();
                Turn::try_from(all).ok()
            });
            let visible = v.get("visible").and_then(Json::boolean).unwrap_or(true);
            // (White under a page that sets no colour, as Chromium's; nothing for a plain view.)
            let unset = if plain { 0 } else { DEFAULT_BACKGROUND };
            let background = match v.get("background").and_then(Json::str) {
                Some(c) => parse_color(c).unwrap_or(unset),
                None => unset,
            };
            let mirror = v.get("mirror").filter(|_| plain).and_then(|m| {
                let id = m.get("id").and_then(Json::num).filter(|n| *n >= 1.0)? as u64;
                let part = m.get("part").and_then(Json::num).filter(|n| (1.0..=65535.0).contains(n)).unwrap_or(0.0) as u32;
                Some(Mirror { id, light: num(m, "light").unwrap_or(1.0).clamp(0.0, 1.0), part })
            });
            if plain && mirror.is_none() && background & 0xFF == 0 {
                return None;
            }
            Some(Placement { id, bounds, clip, radius, transform, opacity, visible, background, plain, mirror })
        })
        .collect()
}

/// A colour as Electron's `setBackgroundColor` takes it, as RRGGBBAA: `#RGB`, `#ARGB`, `#RRGGBB`, `#AARRGGBB` (alpha
/// first, Electron's order), `rgb(r, g, b)`, `rgba(r, g, b, a)`, `transparent`; None for anything else.
pub fn parse_color(text: &str) -> Option<u32> {
    let t = text.trim().to_ascii_lowercase();
    if t == "transparent" {
        return Some(0);
    }
    if let Some(hex) = t.strip_prefix('#') {
        let digits: Vec<u32> = hex.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
        let pair = |i: usize| digits[i] << 4 | digits[i + 1];
        let twice = |d: u32| d << 4 | d;
        let (a, r, g, b) = match digits.len() {
            3 => (0xFF, twice(digits[0]), twice(digits[1]), twice(digits[2])),
            4 => (twice(digits[0]), twice(digits[1]), twice(digits[2]), twice(digits[3])),
            6 => (0xFF, pair(0), pair(2), pair(4)),
            8 => (pair(0), pair(2), pair(4), pair(6)),
            _ => return None,
        };
        return Some(r << 24 | g << 16 | b << 8 | a);
    }
    let inner = t.strip_prefix("rgba(").or_else(|| t.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<f64> = inner.split(',').map(|p| p.trim().parse::<f64>().ok()).collect::<Option<_>>()?;
    let channel = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    let (r, g, b, a) = match parts[..] {
        [r, g, b] => (channel(r), channel(g), channel(b), 0xFF),
        [r, g, b, a] => (channel(r), channel(g), channel(b), (a.clamp(0.0, 1.0) * 255.0).round() as u32),
        _ => return None,
    };
    Some(r << 24 | g << 16 | b << 8 | a)
}

/// What became of a pointer event given to the views' pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerRoute {
    /// A view's page took it: the window's page hears nothing of it.
    pub taken: bool,
    /// The pointer left the window's page for a view's: the window's page hears it leave (before anything else).
    pub main_left: bool,
    /// A press on a view's page's draggable region, the window frameless: the window's to drag from this event (on
    /// macOS the drag starts in the window's process), the page hearing nothing of it.
    pub drag: bool,
}

/// Which page a trackpad gesture goes to: the one under the pointer when it began, until it ends (its momentum
/// included), as Chromium latches a scroll sequence and a pinch to their target; `Some(None)` is the window's page. A
/// gesture that crosses a view's edge stays with its page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureLatch {
    scroll: Option<Option<u64>>,
    pinch: Option<Option<u64>>,
}

impl GestureLatch {
    /// The page a trackpad's scroll step goes to (`hit`: the one under the pointer now), by its phases
    /// (lilyframe-host's `scroll_phase`).
    pub fn scroll(&mut self, hit: Option<u64>, phase: u8, momentum: u8) -> Option<u64> {
        use crate::input::scroll_phase::{BEGAN, CANCELLED, ENDED, MAY_BEGIN, NONE};
        // The fingers down: a gesture begins where the pointer is.
        if phase == MAY_BEGIN || phase == BEGAN {
            self.scroll = Some(hit);
            return hit;
        }
        // A step of no gesture (a wheel that gives pixels): where the pointer is.
        if phase == NONE && momentum == NONE {
            self.scroll = None;
            return hit;
        }
        // The gesture's steps, its end, its momentum: its page (the fingers lifted, the momentum may still come).
        let target = *self.scroll.get_or_insert(hit);
        if momentum == ENDED || momentum == CANCELLED {
            self.scroll = None;
        }
        target
    }

    /// The page a pinch step goes to (the engine's phase: 1 or 2 began, 5 or 6 ended, else changed).
    pub fn pinch(&mut self, hit: Option<u64>, phase: i32) -> Option<u64> {
        match phase {
            1 | 2 => {
                self.pinch = Some(hit);
                hit
            }
            5 | 6 => self.pinch.take().unwrap_or(hit),
            _ => *self.pinch.get_or_insert(hit),
        }
    }

    /// Page `id` is gone: what of its gesture is still to come goes where the pointer is.
    pub fn forget(&mut self, id: u64) {
        for latch in [&mut self.scroll, &mut self.pinch] {
            if *latch == Some(Some(id)) {
                *latch = None;
            }
        }
    }
}

/// A view's page running in a page host of its own (view_link.rs), shown from the frames it shares with the window.
pub struct RemotePage {
    pub id: u64,
    pub place: Placement,
    link: view_link::Channel,
    /// The layout it was last told.
    sent: Option<Layout>,
    /// Where it was last told the pointer is, in its points.
    pointer: Option<(f64, f64)>,
    /// The pointer's look over it.
    pub cursor: CursorShape,
    /// Its draggable regions, in its points.
    pub regions: Vec<Region>,
    /// The caret of what takes text in it, in its points.
    pub caret: Option<TextCaret>,
    /// The latest complete frame it sent: what the window shows.
    pub frame: Option<Frame>,
    /// Its session's number, as the main process says it (`viewRemote`): one profile's, or one private window's.
    session: Option<u64>,
    /// Without a compositor (`ViewPages::draws_remotes`): what its surfaces are named from (`view_link::surface_link`), the
    /// window's own copy of the last frame it took and what that frame is, whether one is still to be taken, how many
    /// could not be, and when the window last showed it.
    link_name: String,
    texture: u32,
    taken: Option<Frame>,
    waits: bool,
    refused: u32,
    seen_at: Instant,
    /// How far its user has scrolled it since its last picture.
    lead: crate::lead::Lead,
}

/// The picture of a page that is gone, shown until its view's next page has one (`viewPageDrop` then `viewRemote`, as a
/// browser goes from one address to the next), or for `LEFT_FOR`.
struct Left {
    id: u64,
    texture: u32,
    frame: Frame,
    until: Instant,
}

const LEFT_FOR: Duration = Duration::from_secs(6);

/// How many views nobody sees keep their last picture, those seen last: shown at once when one comes back to them, while
/// their page draws again.
const PICTURES_KEPT: usize = 2;

/// Frames in a row a page host's surface could not be opened before its page is left to the window to draw.
const REFUSED_MOST: u32 = 30;

impl RemotePage {
    /// Its page host's process, as its link's socket tells it (what the window checks its surfaces came from).
    pub fn peer_pid(&self) -> Option<i32> {
        self.link.peer_pid()
    }

    /// (When it was sent.)
    fn send(&self, input: Input) -> u64 {
        let now = view_link::now_us();
        self.link.send(view_link::kind::INPUT, &input.to_json(now));
        now
    }

    /// Of `f`, a picture of its page, what is shown now: the page's rows, moved by what its process has not heard of yet
    /// (`lead`).
    fn part_shown(&self, f: &Frame) -> Part {
        let whole = page_part(f);
        f.moves.as_ref().map_or(whole, |m| (0, self.lead.row(m, self.pixels(f)), whole.2, whole.3))
    }

    /// The pixels of its picture `f` in a point of the window.
    fn pixels(&self, f: &Frame) -> f32 {
        if self.place.bounds.w > 0.0 { f.width as f32 / self.place.bounds.w } else { 1.0 }
    }

    /// The pointer at `at` (window coordinates) told the page, in its points, when it moved.
    fn point(&mut self, at: (f32, f32)) {
        let local = ((at.0 - self.place.bounds.x) as f64, (at.1 - self.place.bounds.y) as f64);
        if self.pointer != Some(local) {
            self.pointer = Some(local);
            self.send(Input::Move { x: local.0, y: local.1 });
        }
    }
}

/// What the window's compositor shows over its page when views' pages run in page hosts (`ViewPages::layers`),
/// bottom to top: a plain view's background, or a page's frame on its view's colour; at its bounds, within its clip
/// (window coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The view's page (0: a plain view).
    pub id: u64,
    pub bounds: Rect,
    pub clip: Rect,
    /// Its corners', in points.
    pub radius: f32,
    pub transform: Option<Turn>,
    pub opacity: f32,
    pub background: u32,
    /// Whose frame it shows, its own but for a mirror, and how bright.
    pub of: u64,
    pub light: f32,
    /// The frame shown: its surface and size in pixels.
    pub surface: Option<(u32, i32, i32)>,
    /// What of that surface is shown: the page's rows (what is under them is the sheet of the things given apart), or one of
    /// those things.
    pub part: Part,
    /// How far from the view's corner it is shown, in pixels (a piece of the page that stays while the rest is moved).
    pub inset: (i32, i32),
}

/// The page's part of a frame.
fn page_part(f: &Frame) -> Part {
    (0, f.moves.as_ref().map_or(0, |m| m.at), f.width, if f.page > 0 { f.page.min(f.height) } else { f.height })
}

/// A part of a frame's surface: where it starts, from the top left, and its size, in pixels.
pub type Part = (i32, i32, i32, i32);

/// `turn`, about a point `d` away from the centre of what it turns (that point less the centre), as a turn about the
/// centre: what Core Animation takes.
fn turned_about(turn: Turn, d: (f32, f32)) -> Turn {
    let (x, y) = (-d.0, -d.1); // (the centre, seen from the point)
    let mut m = turn;
    for k in 0..4 {
        m[12 + k] += turn[k] * x + turn[4 + k] * y;
    }
    for c in 0..4 {
        let w = m[4 * c + 3];
        m[4 * c] -= x * w;
        m[4 * c + 1] -= y * w;
    }
    m
}

/// The views drawn in the window's frame on their way to a layout (`viewLayout`'s `over`), as Core Animation moves those a
/// compositor shows: their turns, opacities and corners go from one to the other; their bounds, which lay their pages
/// out, are the new ones at once.
struct Glide {
    from: Vec<Placement>,
    start: Instant,
    /// In seconds.
    long: f64,
}

impl Glide {
    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start).as_secs_f64() >= self.long
    }

    /// Where a view asked to be at `to` is now. One that was not seen before is there at once.
    fn at(&self, to: &Placement, now: Instant) -> Placement {
        let Some(from) = self.from.iter().find(|p| !p.plain && !to.plain && p.id == to.id && p.visible).filter(|_| !self.is_over(now)) else {
            return *to;
        };
        let t = (now.saturating_duration_since(self.start).as_secs_f64() / self.long) as f32;
        let eased = t * t * (3.0 - 2.0 * t);
        let between = |a: f32, b: f32| a + (b - a) * eased;
        const FLAT: Turn = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let transform = (from.transform.is_some() || to.transform.is_some()).then(|| {
            let (a, b) = (from.transform.unwrap_or(FLAT), to.transform.unwrap_or(FLAT));
            std::array::from_fn(|k| between(a[k], b[k]))
        });
        Placement { transform, opacity: between(from.opacity, to.opacity), radius: between(from.radius, to.radius), ..*to }
    }
}

/// A page that takes longer to be laid out anew, in milliseconds, is not at each step of its window's edge under the user's
/// hand (`ViewPages::frame_resized`): the edge follows the hand.
const LAID_OUT_LIVE: f64 = 10.0;

/// How long a page out of sight is left as it was before what it can do without is given back, then how often again: as a
/// page host of its own does for a tab nobody sees.
const RESTS_AFTER: Duration = Duration::from_secs(2);
const RESTS_AGAIN: Duration = Duration::from_secs(30);

/// How long a step of a page's scripts' garbage given back takes, in milliseconds: the window's other pages share its thread.
const TRIM_STEP_MS: u32 = 3;

/// What the views' page hosts said since the compositor last asked (`ViewPages::poll_remotes`).
#[derive(Debug, Default)]
pub struct RemoteNews {
    /// The frames received, in order, by view: the compositor shows each view's last and gives the others back.
    pub frames: Vec<(u64, Frame)>,
    /// The surfaces the page hosts let go of without a frame, by view (after its frames).
    pub dropped: Vec<(u64, u32)>,
    /// The pages whose page host is gone (its link ended) or that the window dropped: their layers go.
    pub gone: Vec<u64>,
    /// A page's look changed (its cursor, its regions): the window's pointer may change.
    pub changed: bool,
}

/// One view's page.
pub struct ViewPage {
    pub id: u64,
    pub view: View,
    session: LiveScripts,
    /// Its images (its site's), the host's while it is drawn (`Host::swap_images`).
    images: ImageStore,
    pub place: Placement,
    /// It speaks to the main process (a test's page does not).
    linked: bool,
    /// Its main process told it loaded (`did-finish-load`).
    loaded: bool,
    title: Option<String>,
    /// The size it was compiled for, until the window lays it out.
    size: (f64, f64),
    /// Where its main process last put a pointer in it (`webContents.sendInputEvent`), in its own points.
    given_at: (f64, f64),
    /// When it gives back what it can do without, out of sight (`ViewPages::rest`), and whether it has since it was seen;
    /// None: it is seen, or loading.
    rests_at: Option<(Instant, bool)>,
    /// The size its view was last laid out at, and how long that took, in milliseconds (`ViewPages::frame_resized`).
    laid_at: (f32, f32),
    laid_in: f64,
    /// It was seen since it was opened, and what its scripts were last told: that nobody sees it (`ViewPages::rest`).
    ever_seen: bool,
    told_hidden: bool,
    /// When the next step of its scripts' garbage comes (`LiveScripts::trim_step`); None: none is under way.
    trims_at: Option<Instant>,
    /// The images of the page before it, while a view transition shows what that one did, and when they go at the latest.
    before: Option<(ImageStore, Instant)>,
}

impl ViewPage {
    /// Whether it loaded (its scripts started, `did-finish-load` said).
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Whether its scripts started and their window had its `load` (or it has none and drew its first frame), its iframes'
    /// documents come: the page loaded.
    fn has_loaded(&self) -> bool {
        (self.session.started() && !self.session.reads_page() || (!self.session.has_world() && self.view.frames >= 1)) && !self.view.frames_coming()
    }

    /// Whether its view shows any of it: visible, within the window and its clip, of some size.
    fn seen(&self) -> bool {
        self.place.visible && !self.place.shown().is_empty()
    }

    /// Whether frames lay it out: seen, or not loaded yet (a page not shown loads unseen). A loaded page out of sight is
    /// not laid out, so its view's animations and wakes ask for no frame: they would change nothing (Chromium stops a
    /// hidden page's painting too); its scripts' timers and messages still run.
    fn laid_out(&self) -> bool {
        self.seen() || !self.loaded
    }

    /// Its viewport, in its own CSS pixels: its view's size over its zoom.
    fn size(&self) -> (f64, f64) {
        let (b, z) = (self.place.bounds, f64::from(self.view.zoom()));
        if b.w > 0.0 && b.h > 0.0 { (b.w as f64 / z, b.h as f64 / z) } else { (self.size.0 / z, self.size.1 / z) }
    }

    /// Where its view has its corner (`View::bounds`), in its own units: its place in the window; zoomed, its own corner (it
    /// is drawn in a list of its own, on the pixels it would be on in a window of its own).
    fn corner(&self) -> (f32, f32) {
        if self.view.zoom() == 1.0 { (self.place.bounds.x, self.place.bounds.y) } else { (0.0, 0.0) }
    }

    /// How far its view's points are from the window's.
    fn offset(&self) -> (f32, f32) {
        if self.view.zoom() == 1.0 { (0.0, 0.0) } else { (self.place.bounds.x, self.place.bounds.y) }
    }

    /// A point of the window as its view takes it.
    fn point(&self, at: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.offset();
        (at.0 - x, at.1 - y)
    }

    /// The page zoomed (`webContents.setZoomLevel`), within Chromium's range.
    fn set_zoom(&mut self, zoom: f32, screen: Option<[f32; 6]>) {
        self.view.set_zoom(zoom);
        (self.view.bounds.x, self.view.bounds.y) = self.corner();
        self.see(screen);
    }

    /// The window's screen as it sees it, zoomed as it is (`Screen::css`): whether that changed.
    fn see(&mut self, screen: Option<[f32; 6]>) -> bool {
        let zoom = self.view.zoom();
        let screen = if zoom == 1.0 { screen } else { screen.map(|s| s.map(|v| (v / zoom).round())) };
        let changed = self.view.screen != screen;
        self.view.screen = screen;
        changed
    }

    /// Its zoom changed by its own keys or wheel since it was `before`: said to its main process, as a window's page's.
    fn say_zoom(&mut self, before: f32, screen: Option<[f32; 6]>) {
        let zoom = self.view.zoom();
        if zoom != before {
            self.set_zoom(zoom, screen);
            let level = f64::from(zoom).ln() / 1.2f64.ln();
            self.event(&format!("{{\"ev\":\"zoom-level\",\"level\":{}}}", (level * 1e6).round() / 1e6));
        }
    }

    /// What its next frame makes again given back: its shadows, its styles' and layout's room, its scripts' sources, and,
    /// out of sight, its pictures' textures (`photos`: those decoded from files too, which come back a moment after the page
    /// does). Its scripts' garbage goes in steps from `now` (`ViewPages::rest`).
    fn give_back(&mut self, host: &mut dyn Host, now: Instant, photos: bool) {
        let swapped = host.swap_images(&mut self.images);
        self.run(|view, session| {
            view.trim_idle(host);
            session.trim_idle();
        });
        if swapped {
            host.swap_images(&mut self.images);
        }
        self.images.forget_redrawn();
        if !self.seen() {
            host.release_images(&mut self.images, photos);
        }
        self.trims_at = Some(now);
    }

    fn event(&self, json: &str) {
        if self.linked {
            crate::electron::with_page(self.id, || crate::electron::send_event(json));
        }
    }

    /// Runs `f`, some of the page's work, as the page's when it is linked. None when it failed (failed.rs): the page that
    /// says so is the view's from now on, and its main process is told.
    fn run<R>(&mut self, f: impl FnOnce(&mut View, &mut LiveScripts) -> R) -> Option<R> {
        let (linked, id, view, session) = (self.linked, self.id, &mut self.view, &mut self.session);
        as_page(linked, id, || crate::failed::during(|| f(view, session))).map_err(|broken| self.fail(broken)).ok()
    }

    fn fail(&mut self, broken: Broken) {
        let no_scripts = LiveScripts::new(None, None, Vec::new(), None, Grants::none());
        crate::failed::replace(&mut self.view, &mut self.session, no_scripts, &mut None::<()>, broken);
        self.failed();
    }

    /// Its page failed: nothing of it is still to load, and its main process is told.
    fn failed(&mut self) {
        if self.view.just_failed() {
            self.loaded = true;
            if self.linked {
                crate::electron::with_page(self.id, crate::failed::tell);
            }
        }
    }
}

/// The window's views' pages, bottom to top.
pub struct ViewPages {
    pages: Vec<ViewPage>,
    worlds: Option<PageWorlds>,
    /// Makes the worlds of the pages whose logic is native; None: none runs.
    pub native_worlds: Option<NativeWorlds>,
    grants: Grants,
    options: ViewOptions,
    /// The page the keys go to (None: the window's).
    focused: Option<u64>,
    /// The page the pointer is over (None: the window's).
    hovered: Option<u64>,
    /// While buttons are held, the page the first press was on (`Some(None)`: the window's), which hears the pointer
    /// until they are all up, wherever it goes, as a browser's capture.
    held: Option<Option<u64>>,
    buttons: u32,
    /// The views another's picture stands in for (`set_standing`), and the buttons pressed on one, no page's.
    standing: Vec<u64>,
    unheard: u32,
    /// Frames still to draw after a change (as FrogLight's loop settles after input).
    settle: u32,
    /// A capture's clock (a 60th of a second a frame) for the pages' animations, as the window's page's.
    pub virtual_clock: bool,
    /// The views' pages running in page hosts of their own, by id.
    remotes: Vec<RemotePage>,
    /// The last layout, bottom to top, plain views included.
    order: Vec<Placement>,
    /// The placements as they were asked, and the part of the window they are kept in (`set_room`).
    asked: Vec<Placement>,
    room: Option<Rect>,
    latch: GestureLatch,
    /// The window has no system frame (`frame: false`, or a titleBarStyle other than the default): its views' pages'
    /// draggable regions move it, as Electron's (a framed window's views' regions drag nothing).
    pub drag_regions: bool,
    /// Who the window is for its views' page hosts (the main process's token, its id) and where its process receives
    /// their surfaces; None: it cannot show another process's frames, and a `viewRemote` is refused.
    remote_identity: Option<(String, u64, String)>,
    /// The window's pixels per point, and whether it is focused (a page host's page is told whether it has the keys).
    scale: f32,
    window_focused: bool,
    /// Nothing of the window can be seen: its pages rest, unless its app has them go on (`viewLayout`'s `awake`).
    covered: bool,
    awake: bool,
    /// The seconds the last layout is reached in, until the compositor takes it (`viewLayout`'s `over`).
    over: f64,
    /// The views drawn here on their way there, without a compositor.
    glide: Option<Glide>,
    /// The window's size when the views were last drawn as they are laid out (`set_size`).
    window: (f32, f32),
    /// The frames a second of the window's screen (0: not known).
    hz: f32,
    /// Where the window is on the screen, as the page hosts were last told.
    origin: (f32, f32),
    /// Pages dropped since the compositor last asked.
    gone: Vec<u64>,
    /// The page hosts' frames are drawn in the window's own, among its other pages: there is no compositor (Windows).
    pub draws_remotes: bool,
    /// The pictures of pages that are gone, and the textures nothing shows any more.
    left: Vec<Left>,
    loose: Vec<u32>,
    /// The screen the window is on, as its views' pages see it at 100 % (`View::screen`, CSS pixels; `ViewPage::see`); None
    /// until the window says it (their viewports stand for it).
    screen: Option<[f32; 6]>,
    /// What the pages dropped a moment ago showed, for the ones that take their places in their views (`leave_page_for`).
    leaving: Vec<Departed>,
}

/// The pictures of a page that was left, with its images, its place and until when they are kept.
struct Departed {
    id: u64,
    pictures: Leaving,
    images: ImageStore,
    /// How zoomed it was, and where the corner of its view is.
    zoom: f32,
    corner: (f32, f32),
    until: Instant,
}

/// How long a page's pictures wait for the one that takes its place (Chromium's `kViewTransitionTimeout`).
const DEPARTED_FOR: Duration = Duration::from_secs(4);

impl ViewPages {
    /// The views' pages of a window whose pages' worlds `worlds` makes (None: their scripts do not run), granted what the
    /// window's page is, laid out with `options`.
    pub fn new(worlds: Option<PageWorlds>, grants: Grants, options: ViewOptions) -> ViewPages {
        ViewPages {
            pages: Vec::new(),
            worlds,
            native_worlds: None,
            grants,
            options,
            focused: None,
            hovered: None,
            held: None,
            buttons: 0,
            standing: Vec::new(),
            unheard: 0,
            settle: 0,
            virtual_clock: false,
            remotes: Vec::new(),
            order: Vec::new(),
            asked: Vec::new(),
            room: None,
            latch: GestureLatch::default(),
            drag_regions: false,
            remote_identity: None,
            scale: 1.0,
            window_focused: false,
            covered: false,
            awake: false,
            over: 0.0,
            glide: None,
            window: (0.0, 0.0),
            hz: 0.0,
            origin: (0.0, 0.0),
            gone: Vec::new(),
            draws_remotes: false,
            left: Vec::new(),
            loose: Vec::new(),
            screen: None,
            leaving: Vec::new(),
        }
    }

    /// The page at `i` dropped, in the middle of another page's opening or before it: its images given back, or kept with the
    /// pictures of what it showed when its rules give its navigations a view transition.
    fn give_back(&mut self, host: &mut dyn Host, mut page: ViewPage) {
        if let Some((images, _)) = page.before.take() {
            host.drop_images(images);
        }
        let stays = page.session.scripts().is_some_and(|s| s.stays);
        let asks = page.seen() && !stays && page.view.page.live_mut().is_some_and(|live| live.navigation_transition().is_some());
        if asks {
            let (zoom, scale, bounds) = (page.view.zoom(), self.scale, page.place.bounds);
            let (left, top) = page.offset();
            let bounds = if zoom == 1.0 { bounds } else { Rect::new((bounds.x - left) / zoom, (bounds.y - top) / zoom, bounds.w / zoom, bounds.h / zoom) };
            host.page_zoom(zoom);
            let swapped = host.swap_images(&mut page.images);
            let pictures = page.view.leave_with_pictures(host, bounds, scale * zoom);
            if swapped {
                host.swap_images(&mut page.images);
            }
            host.page_zoom(1.0);
            if let Some(pictures) = pictures {
                self.forget_left(host, page.id);
                self.leaving.push(Departed { id: page.id, pictures, images: page.images, zoom, corner: (left, top), until: Instant::now() + DEPARTED_FOR });
                return;
            }
        }
        host.drop_images(page.images);
    }

    /// The pictures of the pages before let go, once no page takes their place, or the view transition from them is over.
    fn let_go_of_left(&mut self, host: &mut dyn Host, now: Instant) {
        while let Some(at) = self.leaving.iter().position(|l| l.until <= now) {
            host.drop_images(self.leaving.remove(at).images);
        }
        for page in &mut self.pages {
            if page.before.as_ref().is_some_and(|(_, until)| *until <= now || !page.view.shows_left()) {
                if page.view.shows_left() && !page.view.shows_transition() {
                    page.view.end_view_transition();
                }
                if !page.view.shows_left()
                    && let Some((images, _)) = page.before.take()
                {
                    host.drop_images(images);
                }
            }
        }
    }

    /// The pictures kept of the page before in view `id`, given back.
    fn forget_left(&mut self, host: &mut dyn Host, id: u64) {
        if let Some(at) = self.leaving.iter().position(|l| l.id == id) {
            host.drop_images(self.leaving.remove(at).images);
        }
    }

    /// The screen the window is on (`View::screen`'s, in its views' pages' CSS pixels), for each of its views' pages as a
    /// browser tells every page: each told when it changes (`LiveScripts::window_changed`), a page opened later given it
    /// at its load. (A page host's page hears it from its own window: the page host's screen.)
    pub fn set_screen(&mut self, screen: [f32; 6]) {
        if self.screen == Some(screen) {
            return;
        }
        self.screen = Some(screen);
        for page in &mut self.pages {
            if page.see(self.screen) {
                page.session.window_changed(&mut page.view);
            }
        }
    }

    /// The time between two frames of the window's screen (`View::frame_step`), which the animation frames of the pages drawn
    /// here follow, as the window's own page's do.
    pub fn set_frame_step(&mut self, step: Duration) {
        for page in &mut self.pages {
            page.view.frame_step = Some(step);
        }
    }

    /// Whether the window has no view's page, drawn here or in a page host, nor a plain view to draw.
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.remotes.is_empty() && !self.order.iter().any(|p| p.plain)
    }

    /// The views' pages drawn here.
    pub fn len(&self) -> usize {
        self.pages.len()
    }

    /// The views' pages running in page hosts, bottom to top.
    pub fn remotes(&self) -> &[RemotePage] {
        &self.remotes
    }

    pub fn remote(&self, id: u64) -> Option<&RemotePage> {
        self.remotes.iter().find(|p| p.id == id)
    }

    /// Whether view `id` shows some of its page host's page in the window, whether or not anyone sees the window.
    pub fn in_place(&self, id: u64) -> bool {
        self.remote(id).is_some_and(|r| r.place.visible && !r.place.shown().is_empty())
    }

    fn remote_mut(&mut self, id: u64) -> Option<&mut RemotePage> {
        self.remotes.iter_mut().find(|p| p.id == id)
    }

    /// Whether a page host's frames are shown over the window (its compositor in use): the plain views' backgrounds
    /// are then its to show too, in the paint order.
    pub fn composited(&self) -> bool {
        !self.draws_remotes && !self.remotes.is_empty()
    }

    /// Who the window is for its views' page hosts: the main process's `token`, its `window` id, and `rendezvous`, the
    /// name its process receives their surfaces at (None: it cannot show them).
    pub fn set_remote_identity(&mut self, token: &str, window: u64, rendezvous: Option<String>) {
        self.remote_identity = rendezvous.map(|r| (token.to_owned(), window, r));
    }

    /// The window's pixels per point and whether it is focused, each turn: the page hosts told when that changes.
    pub fn set_window(&mut self, scale: f32, focused: bool) {
        if scale > 0.0 && (scale != self.scale || focused != self.window_focused) {
            self.scale = scale;
            self.window_focused = focused;
            self.send_layouts();
        }
    }

    /// Whether nothing of the window can be seen (covered, in the Dock, the screen locked), each turn: the page hosts
    /// told when that changes, theirs then hidden as another tab's is.
    pub fn set_covered(&mut self, covered: bool) {
        if covered != self.covered {
            self.covered = covered;
            self.send_layouts();
        }
    }

    /// Whether views `a` and `b` have pages of one session (the main process said both).
    pub fn same_session(&self, a: u64, b: u64) -> bool {
        let of = |id: u64| self.remote(id).and_then(|r| r.session);
        of(a).is_some() && of(a) == of(b)
    }

    /// The views shown now through another's picture, their page not drawn yet: what is pressed or turned there reaches
    /// neither page, and what is typed is never the hidden one's.
    pub fn set_standing(&mut self, ids: Vec<u64>) {
        self.standing = ids;
    }

    /// Whether the point (window coordinates) is on such a picture.
    fn stands_at(&self, x: f32, y: f32) -> bool {
        !self.standing.is_empty() && self.hit(x, y).is_some_and(|id| self.standing.contains(&id))
    }

    /// Whether the page that has the keys is out of sight while another's shows its picture.
    fn types_unseen(&self) -> bool {
        !self.standing.is_empty() && self.focused.is_some_and(|id| !self.in_place(id) && self.page(id).is_none_or(|p| !p.place.visible))
    }

    /// Whether nobody sees the window (`set_covered`).
    pub fn covered(&self) -> bool {
        self.covered
    }

    /// The frames a second of the screen the window is on, each turn: the page hosts told when that changes.
    pub fn set_refresh_rate(&mut self, hz: f32) {
        let origin = crate::session::screen_origin();
        if hz != self.hz || origin != self.origin {
            (self.hz, self.origin) = (hz, origin);
            self.send_layouts();
        }
    }

    /// Each page host told its view's layout, when it changed.
    fn send_layouts(&mut self) {
        let (scale, focused) = (self.scale, self.window_focused.then_some(self.focused).flatten());
        let resting = self.covered && !self.awake;
        for r in &mut self.remotes {
            let shown = r.place.shown();
            let layout = Layout {
                width: r.place.bounds.w,
                height: r.place.bounds.h,
                scale,
                visible: r.place.visible && !shown.is_empty() && !resting,
                focused: focused == Some(r.id),
                background: r.place.background,
                hz: self.hz,
                origin: (self.origin.0 + r.place.bounds.x, self.origin.1 + r.place.bounds.y),
            };
            if r.sent != Some(layout) {
                r.sent = Some(layout);
                r.link.send(view_link::kind::LAYOUT, &layout.to_json());
            }
        }
    }

    /// View `id`'s page shown from its page host, listening at `socket`: connected to, told who the window is.
    pub fn open_remote(&mut self, host: &mut dyn Host, id: u64, socket: &str) -> Result<(), String> {
        let Some((token, window, rendezvous)) = self.remote_identity.clone() else {
            return Err("this window cannot show another process's frames".into());
        };
        let link = view_link::connect(socket, &token, window, &rendezvous)?;
        // (A page of this view drawn here, or an earlier link to its page host: replaced. The earlier link's surfaces
        // are gone with it: the compositor forgets them before it takes the new page host's.)
        if self.pages.iter().any(|p| p.id == id) {
            self.drop_page(host, id);
        }
        self.remove_remote(id);
        let place = self.order.iter().find(|p| !p.plain && p.id == id).copied().unwrap_or(Placement {
            id,
            bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
            clip: Rect::new(0.0, 0.0, 0.0, 0.0),
            radius: 0.0,
            transform: None,
            opacity: 1.0,
            visible: false,
            background: DEFAULT_BACKGROUND,
            plain: false,
            mirror: None,
        });
        // (The picture of the page before it in its view stays until its own first.)
        let left = self.left.iter().position(|l| l.id == id).map(|i| self.left.swap_remove(i));
        let (texture, taken) = left.map_or((0, None), |l| (l.texture, Some(l.frame)));
        self.remotes.push(RemotePage {
            id,
            place,
            link,
            sent: None,
            pointer: None,
            cursor: CursorShape::Default,
            regions: Vec::new(),
            caret: None,
            frame: None,
            session: None,
            link_name: view_link::surface_link(socket, &token),
            texture,
            taken,
            waits: false,
            refused: 0,
            seen_at: Instant::now(),
            lead: Default::default(),
        });
        self.reorder_remotes();
        self.send_layouts();
        self.settle = 3;
        Ok(())
    }

    /// The page host of view `id` shown no more, its last picture kept for its view's next page.
    fn remove_remote(&mut self, id: u64) -> bool {
        let Some(i) = self.remotes.iter().position(|r| r.id == id) else { return false };
        let r = self.remotes.remove(i);
        self.gone.push(id);
        if let Some(frame) = r.taken.filter(|_| r.texture != 0) {
            self.loose.extend(self.left.extract_if(.., |l| l.id == id).map(|l| l.texture));
            // (Not of one that said itself nothing: another page's, on its way out.)
            self.left.push(Left { id, texture: r.texture, frame, until: Instant::now() + LEFT_FOR });
        }
        true
    }

    /// Without a compositor: the page hosts' new frames taken for the window's next one, each surface given back at once, and
    /// the pictures nothing shows any more let go of. Whether there is something new to draw.
    pub fn take_frames(&mut self, host: &mut dyn Host) -> bool {
        let mut new = false;
        let mut given_up = Vec::new();
        for r in &mut self.remotes {
            r.waits = false;
            let Some(frame) = r.frame.take() else { continue };
            match host.take_shared(&view_link::surface_name(&r.link_name, frame.surface), frame.width, frame.height, &mut r.texture) {
                0 => {
                    r.link.send(view_link::kind::RELEASE, &format!("{{\"surface\":{}}}", frame.surface));
                    (r.taken, r.refused) = (Some(frame), 0);
                    new |= r.place.visible;
                }
                1 => (r.frame, r.waits) = (Some(frame), true),
                // (Another size since: that frame is on its way.)
                _ => {
                    r.link.send(view_link::kind::RELEASE, &format!("{{\"surface\":{}}}", frame.surface));
                    r.refused += 1;
                    if r.refused >= REFUSED_MOST {
                        given_up.push(r.id);
                    }
                }
            }
        }
        for id in given_up {
            eprintln!("electron: the frames of view {id}'s page host cannot be opened here");
            self.remove_remote(id);
            crate::electron::send_event(&format!("{{\"ev\":\"view-remote-failed\",\"id\":{id},\"window\":false,\"why\":\"its frames cannot be opened\"}}"));
        }
        // (The views out of sight, those seen last first.)
        let mut hidden: Vec<usize> = (0..self.remotes.len()).filter(|&i| self.remotes[i].texture != 0 && !self.remotes[i].place.visible).collect();
        hidden.sort_unstable_by_key(|&i| std::cmp::Reverse(self.remotes[i].seen_at));
        for i in hidden.into_iter().skip(PICTURES_KEPT) {
            self.loose.push(std::mem::take(&mut self.remotes[i].texture));
            self.remotes[i].taken = None;
        }
        let now = Instant::now();
        let (order, remotes) = (&self.order, &self.remotes);
        let over = |l: &mut Left| now >= l.until || !order.iter().any(|p| p.id == l.id && p.visible) || remotes.iter().any(|r| r.id == l.id);
        let ended: Vec<u32> = self.left.extract_if(.., over).map(|l| l.texture).collect();
        new |= !ended.is_empty();
        self.loose.extend(ended);
        for texture in self.loose.drain(..) {
            host.drop_shared(texture);
        }
        if new {
            self.settle = self.settle.max(1);
        }
        new
    }

    /// The page hosts in the layout's order (the pages not in it first, hidden).
    fn reorder_remotes(&mut self) {
        let order = &self.order;
        let at = |id: u64| order.iter().position(|p| !p.plain && p.id == id).map_or(0, |i| i + 1);
        self.remotes.sort_by_key(|r| at(r.id));
    }

    /// What the page hosts said since the last turn: their frames, cursors and regions; those whose link ended are
    /// dropped. Called each turn of the window's loop, a frame of its own drawn or not.
    pub fn poll_remotes(&mut self) -> RemoteNews {
        let mut news = RemoteNews { gone: std::mem::take(&mut self.gone), ..RemoteNews::default() };
        let mut ended = Vec::new();
        for r in &mut self.remotes {
            for (k, body) in r.link.take() {
                let text = String::from_utf8_lossy(&body);
                match k {
                    view_link::kind::FRAME => {
                        if let Some(frame) = Frame::parse(&text) {
                            // (One that would be seen to step back: the next comes in a moment.)
                            let scale = r.pixels(&frame);
                            if let (Some(old), Some(next)) = (r.frame.as_ref().and_then(|f| f.moves.as_ref()), frame.moves.as_ref())
                                && r.lead.keeps(old, next, scale, view_link::now_us())
                            {
                                r.link.send(view_link::kind::RELEASE, &format!("{{\"surface\":{}}}", frame.surface));
                                news.dropped.extend(frame.dropped.iter().map(|s| (r.id, *s)));
                                continue;
                            }
                            r.frame = Some(frame.clone());
                            news.frames.push((r.id, frame));
                        }
                    }
                    view_link::kind::CURSOR => {
                        let n = json::parse(&text).and_then(|j| j.get("cursor").and_then(Json::num)).unwrap_or(0.0) as i64;
                        r.cursor = if n <= 0 { CursorShape::Default } else { CursorShape::Keyword((n - 1).min(255) as u8) };
                        news.changed = true;
                    }
                    view_link::kind::DROP => {
                        news.dropped.extend(view_link::parse_drop(&text).into_iter().map(|s| (r.id, s)));
                    }
                    view_link::kind::CARET => r.caret = TextCaret::parse(&text),
                    view_link::kind::REGIONS => {
                        r.regions = view_link::parse_regions(&text);
                        news.changed = true;
                    }
                    _ => {}
                }
            }
            if r.link.closed() {
                ended.push(r.id);
            }
        }
        for id in ended {
            eprintln!("electron: the page host of view {id} is gone");
            self.forget(id);
            self.remove_remote(id);
            self.gone.retain(|g| *g != id);
            news.gone.push(id);
        }
        news
    }

    /// The window shows `surface` of view `id`'s page no more: its page host may draw into it again.
    pub fn release(&self, id: u64, surface: u32) {
        if let Some(r) = self.remote(id) {
            r.link.send(view_link::kind::RELEASE, &format!("{{\"surface\":{surface}}}"));
        }
    }

    /// What the compositor shows, bottom to top: the plain views' backgrounds and the page hosts' frames, each seen.
    /// None without a page host: the plain views' backgrounds are then drawn in the window's frame, between the pages
    /// drawn there (`frame`), which a layer over the window would hide.
    pub fn layers(&self) -> Vec<Layer> {
        let mut out = Vec::new();
        if !self.composited() {
            return out;
        }
        for place in &self.order {
            self.layers_of(place, &mut out);
        }
        out
    }

    /// The last frame of a page host's page the window can show.
    fn frame_of(&self, id: u64) -> Option<&Frame> {
        let r = self.remote(id)?;
        if self.draws_remotes { r.taken.as_ref() } else { r.frame.as_ref() }
    }

    /// What a view shows as it is placed, above what it has shown already (`layers`).
    fn layers_of(&self, place: &Placement, out: &mut Vec<Layer>) {
        let part = place.mirror.is_some_and(|m| m.part != 0);
        if !place.visible || (!part && place.shown().is_empty()) {
            return;
        }
            if place.plain {
                let Mirror { id: of, light, part } = place.mirror.unwrap_or(Mirror { id: 0, light: 1.0, part: 0 });
                if part != 0 {
                    // One thing of the page: nothing while the page's last frame has it not (gone, or out of what is seen).
                    let Some((page, f)) = self.remote(of).map(|r| r.place).zip(self.frame_of(of)) else { return };
                    if f.scale <= 0.0 || !page.visible {
                        return;
                    }
                    // (A page may give one number to several: each is shown.)
                    for a in f.apart.iter().filter(|a| a.number == part) {
                        let s = f.scale;
                        let bounds = Rect::new(page.bounds.x + a.x as f32 / s + place.bounds.x, page.bounds.y + a.y as f32 / s + place.bounds.y, a.w as f32 / s, a.h as f32 / s);
                        let centre = |r: &Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
                        let (own, all) = (centre(&bounds), centre(&page.bounds));
                        let transform = place.transform.map(|t| turned_about(t, (all.0 - own.0, all.1 - own.1)));
                        // (Flat, it stays within what is around the view; turned, it goes where it is sent.)
                        let clip = if transform.is_some() { bounds } else { place.clip };
                        out.push(Layer { id: 0, bounds, clip, radius: 0.0, transform, opacity: place.opacity, background: 0, of, light, surface: Some((f.surface, f.width, f.height)), part: (a.u, a.v, a.w, a.h), inset: (0, 0) });
                    }
                    return;
                }
                let surface = self.frame_of(of).map(|f| (f.surface, f.width, f.height));
                // (Darkened: what is under a frame less than whole.)
                let background = if surface.is_some() { 0x0000_00FF } else { place.background };
                let part = self.remote(of).zip(self.frame_of(of)).map_or((0, 0, 0, 0), |(r, f)| r.part_shown(f));
                out.push(Layer { id: 0, bounds: place.bounds, clip: place.clip, radius: place.radius, transform: place.transform, opacity: place.opacity, background, of, light, surface, part, inset: (0, 0) });
                self.pieces_of(out);
            } else if self.remote(place.id).is_some() {
                let frame = self.frame_of(place.id);
                let surface = frame.map(|f| (f.surface, f.width, f.height));
                let part = self.remote(place.id).zip(frame).map_or((0, 0, 0, 0), |(r, f)| r.part_shown(f));
                out.push(Layer { id: place.id, bounds: place.bounds, clip: place.clip, radius: place.radius, transform: place.transform, opacity: place.opacity, background: place.background, of: place.id, light: 1.0, surface, part, inset: (0, 0) });
                self.pieces_of(out);
            }
    }

    /// Over the layer just laid, a page's picture that its window may move, what of the page stays where it is.
    fn pieces_of(&self, out: &mut Vec<Layer>) {
        let Some(page) = out.last().cloned() else { return };
        let Some(m) = self.frame_of(page.of).and_then(|f| f.moves.as_ref()) else { return };
        out.extend(m.still.iter().map(|p| Layer { id: 0, background: 0, part: (p.u, p.v, p.w, p.h), inset: (p.x, p.y), ..page.clone() }));
    }

    /// Draws a layer in the window's own frame, there being no compositor for it, from the window's copy of its page's last
    /// frame: at the size it was drawn, from its view's corner, as a compositor shows one (a page takes a moment to be laid
    /// out for its view's new size: its picture is not stretched meanwhile).
    fn draw_layer(&self, list: &mut DrawList, l: &Layer, texture: u32, scale: f32) {
        let place = Placement { id: l.id, bounds: l.bounds, clip: l.clip, radius: l.radius, transform: l.transform, opacity: l.opacity, visible: true, background: l.background, plain: false, mirror: None };
        let shown = place.shown();
        if shown.is_empty() {
            return;
        }
        let turned = place.begin(list);
        let rounded = list.push_rounded_clip(shown, [if shown == l.bounds { l.radius } else { 0.0 }; 4], scale);
        let picture = l.surface.filter(|&(_, w, h)| texture != 0 && w > 0 && h > 0).map(|(_, w, h)| {
            let (u, v, pw, ph) = l.part;
            let (w, h) = (w as f32, h as f32);
            // (Its rows go up, from the bottom one.)
            let uv = Rect::new(u as f32 / w, 1.0 - v as f32 / h, pw as f32 / w, -(ph as f32) / h);
            let scale = crate::view_link::density(l.bounds.w, l.bounds.h, scale);
            (Rect::new(l.bounds.x + l.inset.0 as f32 / scale, l.bounds.y + l.inset.1 as f32 / scale, pw as f32 / scale, ph as f32 / scale), uv)
        });
        let whole = picture.is_some_and(|(r, _)| r.w + 0.01 >= l.bounds.w && r.h + 0.01 >= l.bounds.h);
        if !whole && l.background & 0xFF != 0 {
            list.rect(l.bounds, l.background, 0.0, None);
        }
        if let Some((at, uv)) = picture {
            let light = (l.light.clamp(0.0, 1.0) * 255.0).round() as u32;
            list.picture(texture, at, uv, light << 24 | light << 16 | light << 8 | 0xFF);
        }
        list.pop_rounded_clip(rounded);
        if turned {
            list.pop_layer();
        }
    }

    /// A view as it is placed, when a page host's frames are what it shows, or the last picture of its page before.
    fn draw_remote(&mut self, list: &mut DrawList, place: &Placement, scale: f32) {
        let mut layers = Vec::new();
        self.layers_of(place, &mut layers);
        if layers.is_empty()
            && !place.plain
            && place.visible
            && let Some(left) = self.left.iter().find(|l| l.id == place.id)
        {
            let f = &left.frame;
            let layer = Layer { id: 0, bounds: place.bounds, clip: place.clip, radius: place.radius, transform: place.transform, opacity: place.opacity, background: place.background, of: 0, light: 1.0, surface: Some((f.surface, f.width, f.height)), part: page_part(f), inset: (0, 0) };
            self.draw_layer(list, &layer, left.texture, scale);
        }
        for layer in &layers {
            self.draw_layer(list, layer, self.remote(layer.of).map_or(0, |r| r.texture), scale);
        }
        if place.visible
            && let Some(r) = self.remotes.iter_mut().find(|r| r.id == place.id)
        {
            r.seen_at = Instant::now();
        }
    }

    /// How long the compositor takes to show the last layout, in seconds: once (0 after, at once).
    pub fn take_motion(&mut self) -> f64 {
        std::mem::take(&mut self.over)
    }

    /// What of a gone page is forgotten: the keys, the pointer, its gesture.
    fn forget(&mut self, id: u64) {
        if self.focused == Some(id) {
            self.focused = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        if self.held == Some(Some(id)) {
            self.held = None;
            self.buttons = 0;
        }
        self.latch.forget(id);
    }

    /// Whether a press at `at` (window coordinates) is on a draggable region of view `id`'s page.
    fn drags_at(&self, id: u64, at: (f32, f32)) -> bool {
        if let Some(r) = self.remote(id) {
            return view_link::drags_at(&r.regions, at.0 - r.place.bounds.x, at.1 - r.place.bounds.y);
        }
        let Some(page) = self.page(id) else { return false };
        let zoom = page.view.zoom().max(0.01);
        let regions: Vec<Region> =
            page.view.app_regions().iter().map(|t| Region { x: t.rect.x, y: t.rect.y, w: t.rect.w, h: t.rect.h, kind: t.kind }).collect();
        view_link::drags_at(&regions, (at.0 - page.place.bounds.x) / zoom, (at.1 - page.place.bounds.y) / zoom)
    }

    /// The part of the window the views may cover (window coordinates): what the inspector's panel leaves of it, None
    /// for all of it. A view over the panel hid it (a page host's frames are shown over the window's own) while the
    /// panel, which hears the pointer first, took the presses made on the view.
    pub fn set_room(&mut self, room: Option<Rect>) {
        if self.room != room {
            self.room = room;
            let asked = std::mem::take(&mut self.asked);
            self.layout(&asked);
        }
    }

    /// The buttons held let go: the window took the press now heard (it drags the window by a title bar), and its
    /// release will not be heard here.
    pub fn let_go(&mut self) {
        (self.buttons, self.held) = (0, None);
    }

    /// The pages, bottom to top.
    pub fn pages(&self) -> &[ViewPage] {
        &self.pages
    }

    pub fn page(&self, id: u64) -> Option<&ViewPage> {
        self.pages.iter().find(|p| p.id == id)
    }

    pub fn page_mut(&mut self, id: u64) -> Option<&mut ViewPage> {
        self.pages.iter_mut().find(|p| p.id == id)
    }

    /// The page the keys go to, None for the window's.
    pub fn focused(&self) -> Option<u64> {
        self.focused
    }

    /// One of the window's commands for its views (`viewPage`, `viewRemote`, `viewPageDrop`, `viewLayout`,
    /// `viewFocus`); false for any other.
    pub fn command(&mut self, host: &mut dyn Host, text: &str) -> bool {
        let Some(cmd) = json::parse(text) else { return false };
        let id = cmd.get("id").and_then(Json::num).filter(|n| *n >= 1.0).map(|n| n as u64);
        match cmd.get("op").and_then(Json::str).unwrap_or("") {
            "viewPage" => {
                let (Some(id), Some(site), Some(page)) =
                    (id, cmd.get("site").and_then(Json::str), cmd.get("page").and_then(Json::str))
                else {
                    eprintln!("electron: a viewPage without its id, site or page");
                    return true;
                };
                let size = match (cmd.get("width").and_then(Json::num), cmd.get("height").and_then(Json::num)) {
                    (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w, h),
                    _ => DEFAULT_SIZE,
                };
                // Its link first: its INIT says its preload, its scheme's folder and whether it is from the web, which
                // its compilation needs.
                match crate::electron::connect_page(id) {
                    Ok(_) => {
                        let preload = crate::electron::with_page(id, crate::electron::preload);
                        if let Err(e) = self.open_given(host, id, site, page, size, preload, true, Given::parse(&cmd)) {
                            eprintln!("electron: the page of view {id} could not be opened: {e}");
                            crate::electron::drop_page(id);
                        }
                    }
                    Err(e) => eprintln!("electron: the page of view {id} could not connect: {e}"),
                }
            }
            // A view's page running in a page host of its own, listening at `socket`: shown from its frames. One this
            // window cannot show is said to the main process, which draws it here instead (`viewPage`).
            "viewRemote" => {
                let (Some(id), Some(socket)) = (id, cmd.get("socket").and_then(Json::str)) else {
                    eprintln!("electron: a viewRemote without its id or socket");
                    return true;
                };
                // (`window`: this window cannot show any page host's frames; else this page host could not be reached,
                // and only its view's page is drawn here.)
                let whole = self.remote_identity.is_none();
                let session = cmd.get("session").and_then(Json::num).filter(|n| *n >= 1.0).map(|n| n as u64);
                let opened = self.open_remote(host, id, socket);
                if let Some(r) = self.remote_mut(id) {
                    r.session = session;
                }
                if let Err(why) = opened {
                    eprintln!("electron: the page host of view {id} cannot be shown here: {why}");
                    crate::electron::send_event(&format!(
                        "{{\"ev\":\"view-remote-failed\",\"id\":{id},\"window\":{whole},\"why\":{}}}",
                        json::quote(&why)
                    ));
                }
            }
            "viewPageDrop" => {
                if let Some(id) = id {
                    if cmd.get("leave").and_then(Json::boolean) == Some(true) {
                        self.leave_page(id);
                    }
                    self.drop_for(host, id, true);
                }
            }
            "viewLayout" => {
                self.awake = cmd.get("awake").and_then(Json::boolean).unwrap_or(false);
                self.over = cmd.get("over").and_then(Json::num).filter(|s| s.is_finite()).unwrap_or(0.0).clamp(0.0, 10.0);
                self.layout(&parse_layout(&cmd));
            }
            // (`webContents.focus()` of a view whose page runs in a page host: that page has the keys, told so by its
            // layout. One drawn here hears it on its own link, `before_frame`.)
            "viewFocus" => {
                if let Some(id) = id {
                    self.focus(Some(id));
                }
            }
            _ => return false,
        }
        true
    }

    /// Opens the page `page` of the site `site` as view `id`'s (the one it replaces dropped), compiled for `size`, its
    /// `preload` run before its scripts; hidden until the window lays it out. `linked`: it has a link of its own to the
    /// main process (`electron::connect_page`), which its compilation and its scripts use.
    pub fn open_page(
        &mut self,
        host: &mut dyn Host,
        id: u64,
        site: &str,
        page: &str,
        size: (f64, f64),
        preload: Option<String>,
        linked: bool,
    ) -> Result<(), String> {
        self.open_given(host, id, site, page, size, preload, linked, Given::default())
    }

    /// `open_page`, the page `given` something of its own.
    #[allow(clippy::too_many_arguments)]
    fn open_given(
        &mut self,
        host: &mut dyn Host,
        id: u64,
        site: &str,
        page: &str,
        size: (f64, f64),
        preload: Option<String>,
        linked: bool,
        given: Given,
    ) -> Result<(), String> {
        // (A page of the web is given nothing, whatever is asked for it.)
        let given = if linked && !crate::electron::with_page(id, crate::electron::network_page) { given } else { Given::default() };
        if given.clear {
            crate::electron::with_page(id, crate::electron::set_clear_page);
        }
        // (The fonts of the page before it in its view are read no more: their folder is gone.)
        lilyframe_compiler::site::own_page_faces(switches::on(switches::FONTS));
        lilyframe_compiler::site::forget_page_faces(id);
        // (Zoomed as its main process says it is: `webPreferences.zoomFactor`, or the page before it in its view.)
        let zoom = if linked { crate::electron::with_page(id, crate::electron::zoom_factor) } else { None }.unwrap_or(1.0);
        let within = f64::from(zoom);
        let own = (size.0 / within, size.1 / within);
        let open = || crate::open_site(site, page, own.0, own.1, Some(self.options.clone()));
        let started = Instant::now();
        let mut opened = as_page(linked, id, || crate::failed::opening(Some(self.options.clone()), own, open))?;
        slow(id, "compiled", started);
        let failed = opened.view.has_failed();
        // (Its page host's frames shown until now: this page drawn here instead.)
        self.remove_remote(id);
        self.loose.extend(self.left.extract_if(.., |l| l.id == id).map(|l| l.texture));
        let place = match self.pages.iter().position(|p| p.id == id) {
            Some(i) => {
                let old = self.pages.remove(i);
                let place = old.place;
                self.give_back(host, old);
                place
            }
            None => self.order.iter().find(|p| !p.plain && p.id == id).copied().unwrap_or(Placement {
                id,
                bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
                clip: Rect::new(0.0, 0.0, 0.0, 0.0),
                radius: 0.0,
                transform: None,
                opacity: 1.0,
                visible: false,
                background: DEFAULT_BACKGROUND,
                plain: false,
                mirror: None,
            }),
        };
        let mut images = ImageStore::new(std::mem::take(&mut opened.images));
        images.set_site(opened.site.clone());
        let mut view = opened.view;
        let page_file = page.split(['?', '#']).next().unwrap_or(page);
        view.frame_site = std::path::absolute(site).ok().and_then(|p| crate::files::site_root(&p.to_string_lossy())).map(|root| {
            let directory = std::path::Path::new(&root).join(page_file).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| root.clone());
            FrameSite { root, directory }
        });
        images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
        view.motion_virtual_clock = self.virtual_clock;
        // Its logic native, when it is given that: no JS world then, as for a window's page. (Asked for as the page's: what may
        // run is judged by its own link, `froglet::locate`.)
        let script = match opened.dom.as_ref().filter(|_| given.native && !failed).map(|d| crate::froglet::script_of(&d.document)) {
            Some(Ok(script)) => script,
            Some(Err(why)) => {
                eprintln!("{why}");
                None
            }
            None => None,
        };
        let (world, frame_worlds) = if let Some(script) = script {
            let document = opened.dom.as_ref().map_or("", |d| d.document.as_str());
            (as_page(linked, id, || self.native_worlds.as_ref().and_then(|make| make(&script, site, document))), None)
        } else {
            match self.worlds.as_ref().filter(|_| !failed).and_then(|make| make()) {
                Some((w, f)) => (Some(w), f),
                None => (None, None),
            }
        };
        // (What the window's own page is granted of native code is not its views' pages'.)
        let grants = Grants { froglet_native: given.native, system: false, project: false, unbound: false, ..self.grants.clone() };
        view.worlds = frame_worlds;
        let mut session = LiveScripts::new(world, opened.dom.take(), std::mem::take(&mut opened.scripts), opened.live.take(), grants);
        if let Some(code) = preload.filter(|_| !failed) {
            session = session.with_preload("unbound-electron-preload.js", code);
        }
        let mut opened = ViewPage { id, view, session, images, place, linked, loaded: false, title: None, size, given_at: (0.0, 0.0), rests_at: None, laid_at: (0.0, 0.0), laid_in: 0.0, ever_seen: false, told_hidden: false, trims_at: None, before: None };
        opened.set_zoom(zoom, self.screen);
        if let Some(at) = self.leaving.iter().position(|l| l.id == id) {
            let left = self.leaving.remove(at);
            // (Led by its scripts' side: a page that has none shows at once.)
            if opened.session.has_world() && opened.view.arrive(left.pictures) {
                opened.before = Some((left.images, Instant::now() + DEPARTED_FOR));
            } else {
                host.drop_images(left.images);
            }
        }
        opened.failed();
        self.pages.push(opened);
        self.settle = 3;
        Ok(())
    }

    /// View `id`'s page gone (its link closed, its images given back); one in a page host is no longer shown here
    /// (its link closed: the page host goes on, for the window its view is in now).
    pub fn drop_page(&mut self, host: &mut dyn Host, id: u64) {
        self.drop_for(host, id, false);
    }

    /// `drop_page`, another page about to take its place in its view or not (`next`): what it showed is then kept a moment
    /// for a view transition between them.
    fn drop_for(&mut self, host: &mut dyn Host, id: u64, next: bool) {
        if self.remove_remote(id) {
            self.forget(id);
            self.settle = 3;
            return;
        }
        let Some(i) = self.pages.iter().position(|p| p.id == id) else { return };
        let page = self.pages.remove(i);
        // (Its pictures taken while it has its link: its images are of its own site.)
        let linked = page.linked;
        if next {
            as_page(linked, id, || self.give_back(host, page));
        } else {
            page.before.into_iter().for_each(|(images, _)| host.drop_images(images));
            host.drop_images(page.images);
            self.forget_left(host, id);
        }
        if linked {
            crate::electron::drop_page(id);
        }
        lilyframe_compiler::site::forget_page_faces(id);
        self.forget(id);
        self.settle = 3;
    }

    /// The page of view `id` is left, before it is dropped: its last events.
    fn leave_page(&mut self, id: u64) {
        if let Some(page) = self.pages.iter_mut().find(|p| p.id == id) {
            let (view, session) = (&mut page.view, &mut page.session);
            as_page(page.linked, id, || session.page_left(view, Instant::now() + crate::electron::LAST_EVENTS));
        }
    }

    /// The views laid out (bottom to top): the pages listed in that order, at their places; the others hidden, below.
    /// A frame to settle follows only a change: the inspector lays its page out at every frame, and a settle asked each
    /// time kept the loop drawing without end (scalpel's window with F12 open: 640 frames a second, 125 % of a core).
    pub fn layout(&mut self, placements: &[Placement]) {
        if self.asked.as_slice() != placements {
            self.asked = placements.to_vec();
        }
        let fitted: Vec<Placement>;
        let placements = match self.room {
            Some(room) => {
                fitted = placements.iter().map(|p| p.within(room)).collect();
                &fitted[..]
            }
            None => placements,
        };
        let changed = self.order.as_slice() != placements;
        if changed && !self.composited() {
            // (From where they are now, on their way to the layout before this one or not.)
            let (over, now) = (std::mem::take(&mut self.over), Instant::now());
            let from = || self.order.iter().map(|p| self.glide.as_ref().map_or(*p, |g| g.at(p, now))).collect();
            self.glide = (over > 0.0 && !self.virtual_clock).then(|| Glide { from: from(), start: now, long: over });
        }
        self.order = placements.to_vec();
        for r in &mut self.remotes {
            match placements.iter().find(|p| !p.plain && p.id == r.id) {
                Some(place) => r.place = *place,
                None => r.place.visible = false,
            }
        }
        self.reorder_remotes();
        self.send_layouts();
        let mut ordered: Vec<ViewPage> = Vec::with_capacity(self.pages.len());
        let mut rest = std::mem::take(&mut self.pages);
        for place in placements.iter().filter(|p| !p.plain) {
            if let Some(i) = rest.iter().position(|p| p.id == place.id) {
                let mut page = rest.remove(i);
                page.place = *place;
                // (Its page's points are from its corner: the pointer before its next frame is heard where it is now.)
                (page.view.bounds.x, page.view.bounds.y) = page.corner();
                ordered.push(page);
            }
        }
        for page in &mut rest {
            page.place.visible = false;
        }
        rest.extend(ordered);
        self.pages = rest;
        // The pointer over a page hidden now: over the window's page again (told by the next move).
        let shown = |pages: &ViewPages, id: u64| {
            pages.page(id).is_some_and(|p| p.place.visible) || pages.remote(id).is_some_and(|r| r.place.visible)
        };
        if self.hovered.is_some_and(|id| !shown(self, id)) {
            let id = self.hovered.take().unwrap();
            if let Some(page) = self.page_mut(id) {
                let at = page.point((page.place.bounds.x - 1.0, page.place.bounds.y - 1.0));
                page.run(|view, session| session.leave(view, at));
            } else if let Some(r) = self.remote_mut(id) {
                r.pointer = None;
                r.send(Input::Leave);
            }
        }
        if changed {
            self.settle = 3;
        }
    }

    /// The page the pointer at `at` (window coordinates) is over: the topmost visible one whose shown part has it
    /// (drawn here or by a page host).
    pub fn hit(&self, x: f32, y: f32) -> Option<u64> {
        self.order
            .iter()
            .rev()
            .filter(|p| !p.plain && p.hit(x, y))
            .find(|p| self.page(p.id).is_some() || self.remote(p.id).is_some())
            .map(|p| p.id)
    }

    /// The pages' turn before a frame: each page's scripts (its messages, timers, the pointer's last move), started after
    /// its first frame; what each was asked by its main process (`focus`, `destroy`), its title, where it asked to go.
    pub fn before_frame(&mut self, host: &mut dyn Host) {
        self.let_go_of_left(host, Instant::now());
        let mut gone = Vec::new();
        let mut focus = Vec::new();
        let mut given = Vec::new();
        for page in &mut self.pages {
            let id = page.id;
            if page.linked && crate::electron::with_page(id, crate::electron::closed) {
                gone.push(id);
                continue;
            }
            let commands = if page.linked { crate::electron::with_page(id, crate::electron::take_commands) } else { Vec::new() };
            for text in commands {
                let cmd = json::parse(&text);
                match cmd.as_ref().and_then(|c| c.get("op")).and_then(Json::str).unwrap_or("") {
                    "focus" => focus.push(id),
                    "destroy" => gone.push(id),
                    "beforeunload" => {
                        let own = cmd.as_ref().and_then(|c| c.get("frames")).and_then(Json::boolean) != Some(true);
                        as_page(page.linked, id, || page.session.asked_to_go(&mut page.view, own));
                    }
                    "leave" => as_page(page.linked, id, || {
                        if cmd.as_ref().and_then(|c| c.get("close")).and_then(Json::boolean) == Some(true) {
                            page.session.asked_to_go(&mut page.view, true);
                        }
                        page.session.page_left(&mut page.view, Instant::now() + crate::electron::LAST_EVENTS);
                        crate::electron::send_event("{\"ev\":\"left\"}");
                    }),
                    "input" => given.extend(cmd.as_ref().and_then(|c| c.get("input")).and_then(Json::str).and_then(Input::parse).map(|i| (id, i.0))),
                    // (Chromium's: each level is 20 % more.)
                    "setZoomLevel" => {
                        if let Some(level) = cmd.as_ref().and_then(|c| c.get("level")).and_then(Json::num).filter(|l| l.is_finite()) {
                            page.set_zoom(1.2f64.powf(level) as f32, self.screen);
                            self.settle = 3;
                        }
                    }
                    // (What a page host's BrowserWindow is asked, which a view's page has no window for: its title,
                    // show and hide, its bounds; and what has no meaning here yet.)
                    _ => {}
                }
            }
            let size = page.size();
            // Its scripts' turn before its frame: where it asked to go.
            let started = Instant::now();
            let navigation = page.run(|view, session| {
                session.before_frame(view, size);
                session.take_navigation()
            });
            slow(id, "scripts", started);
            let navigation = navigation.flatten();
            if !page.loaded && page.has_loaded() {
                page.loaded = true;
                page.event("{\"ev\":\"did-finish-load\"}");
            }
            let title = page.view.document_title.clone();
            if page.loaded && title.is_some() && title != page.title {
                page.title = title;
                let t = page.title.as_deref().unwrap_or("");
                page.event(&format!("{{\"ev\":\"page-title-updated\",\"title\":{}}}", json::quote(t)));
            }
            if let Some(url) = navigation {
                // (Where the page asked to go: its main process's to do, as Electron's will-navigate and loadURL.)
                if page.linked {
                    let asked = format!("{{\"t\":\"navigate\",\"request\":{{\"url\":{}}}}}", json::quote(&url));
                    crate::electron::with_page(id, || crate::electron::request(&asked));
                }
            }
            let linked = page.linked;
            let session = &mut page.session;
            for url in as_page(linked, id, || session.take_opened()) {
                if let Err(e) = crate::external::open(&url) {
                    eprintln!("open: {e}");
                }
            }
        }
        for id in gone {
            self.drop_page(host, id);
        }
        for id in focus {
            self.focus(Some(id));
        }
        for (id, input) in given {
            self.input(host, id, input);
        }
    }

    /// An input its main process made up for a page drawn here (`webContents.sendInputEvent`), in the page's own points:
    /// that page's, whatever is over it and wherever the user's own pointer is.
    fn input(&mut self, host: &mut dyn Host, id: u64, input: Input) {
        if matches!(input, Input::Button { action: 1, .. }) {
            self.focus(Some(id));
        }
        let Some(page) = self.pages.iter_mut().find(|q| q.id == id) else { return };
        if let Input::Move { x, y } | Input::Pinch { x, y, .. } = input {
            page.given_at = (x, y);
        }
        // (A page here takes its pointer in the window's points.)
        let at = page.point((page.place.bounds.x + page.given_at.0 as f32, page.place.bounds.y + page.given_at.1 as f32));
        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
        as_page(linked, id, || match input {
            Input::Move { .. } => {
                session.pointer(view, host, Pointer { kind: PointerKind::Move, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false }, 0);
            }
            Input::Button { button, action, mods } => {
                let kind = if action == keys::RELEASE { PointerKind::Up } else { PointerKind::Down };
                session.pointer(view, host, Pointer { kind, x: at.0, y: at.1, button: button.clamp(0, 31) as u32, notches: 0.0, shift: mods & 1 != 0 }, mods);
            }
            Input::Scroll { dx, dy, mods } => {
                session.wheel(view, host, at, (dx, dy), mods);
            }
            Input::Precise { dx, dy, phase, momentum, mods } => {
                session.precise_scroll(view, host, at, (dx, dy), phase, momentum, mods);
            }
            Input::Pinch { magnification, phase, mods, .. } => {
                session.pinch(view, at, 1.0 + magnification, pinch_bits(phase), mods, false);
            }
            Input::Key { key, action, mods, typed } => {
                // (Named by its character: the place that types it on the user's keyboard.)
                let key = crate::keyboard::place(key, mods);
                let taken = session.key(view, host, key, action, mods, typed.and_then(char::from_u32));
                if let Some(c) = typed.filter(|_| !taken && action != keys::RELEASE) {
                    session.text(view, host, c);
                }
            }
            Input::Char { codepoint } => {
                session.text(view, host, codepoint);
            }
            Input::Compose(c) => {
                session.compose(view, host, &c);
            }
            Input::Leave => {
                session.leave(view, at);
            }
        });
        self.settle = 3;
    }

    /// Draws the visible pages over what `list` has (the window's page), each at its view's bounds within its clip, on
    /// the colour under it, and the plain views' backgrounds, in the views' paint order; `scale` is the device's pixels
    /// per DIP. (When a page host's frames are shown, the compositor shows the plain views' backgrounds, above what is
    /// drawn here: `layers`.)
    pub fn frame(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        let composited = self.composited();
        // (Once they are there, they are drawn there: no frame is asked for after that one.)
        let now = Instant::now();
        let glide = self.glide.take().filter(|g| !g.is_over(now));
        // The pages here are in the layout's order (`layout`), those out of it last: the plain views go between them.
        let mut drawn = 0;
        let order = std::mem::take(&mut self.order);
        for place in &order {
            let place = glide.as_ref().map_or(*place, |g| g.at(place, now));
            if self.draws_remotes && (place.mirror.is_some() || !place.plain && self.pages.get(drawn).is_none_or(|p| p.id != place.id)) {
                self.draw_remote(list, &place, scale);
                continue;
            }
            if place.plain {
                if !composited && place.visible && !place.shown().is_empty() {
                    let turned = place.begin(list);
                    list.push_clip(place.shown());
                    list.rect(place.bounds, place.background, place.radius, None);
                    list.pop_clip();
                    if turned {
                        list.pop_layer();
                    }
                }
                continue;
            }
            if self.pages.get(drawn).is_some_and(|p| p.id == place.id) {
                self.pages[drawn].place = place;
                let turned = place.begin(list);
                draw_page(&mut self.pages[drawn], host, list, scale);
                if turned {
                    list.pop_layer();
                }
                drawn += 1;
            } else if place.visible
                && !composited
                && let Some(left) = self.leaving.iter().find(|l| l.id == place.id)
            {
                // (Between two pages: what the first showed.)
                left.pictures.draw(list, left.zoom, left.corner);
            }
        }
        self.order = order;
        self.glide = glide;
        for page in &mut self.pages[drawn..] {
            draw_page(page, host, list, scale);
        }
        self.settle = self.settle.saturating_sub(1);
    }

    /// The window's size, in the unit of the views' places, as they are laid out for it: before `frame`.
    pub fn set_size(&mut self, size: (f32, f32)) {
        self.window = size;
    }

    /// `frame` while the user drags the window's edge, the window `size` now: the main process hears of it, and lays the views
    /// out, once the drag is over. Until then the views that span the window are made larger or smaller with it, and a page
    /// that takes long to lay out is cut to its place as it is. (They were not drawn at all in these frames: the pages went
    /// and came back as the window was resized.)
    pub fn frame_resized(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32, size: (f32, f32)) {
        let laid = self.order.clone();
        let (was, grown) = (self.window, (size.0 - self.window.0, size.1 - self.window.1));
        if was.0 > 0.0 && was.1 > 0.0 {
            let along = |long: f32, all: f32, by: f32| if long > all / 2.0 { (long + by).max(1.0) } else { long };
            let sized = |r: Rect| Rect::new(r.x, r.y, along(r.w, was.0, grown.0), along(r.h, was.1, grown.1));
            for place in self.order.iter_mut().filter(|p| p.transform.is_none()) {
                let whole = place.plain || self.pages.iter().find(|p| p.id == place.id).is_none_or(|p| p.laid_in <= LAID_OUT_LIVE);
                place.clip = sized(place.clip);
                if whole {
                    place.bounds = sized(place.bounds);
                }
            }
        }
        self.frame(host, list, scale);
        self.order = laid;
    }

    /// Whether the pages want a frame now: a change to settle, an animation, a page loading, a timer due, a message or a
    /// command for a page.
    pub fn wants_frame(&self, now: Instant) -> bool {
        self.settle > 0
            || self.glide.is_some()
            || self.pages.iter().any(|p| {
                p.laid_out() && (p.view.animating() || p.view.wake_at().is_some_and(|t| now >= t))
                    || (p.session.has_world() && !p.session.started())
                    || (p.linked && !p.loaded)
                    || p.session.next_wake().is_some_and(|t| now >= t)
                    || p.session.io_pending()
            })
            || (!self.pages.is_empty() && crate::electron::pending())
    }

    /// Why [`ViewPages::wants_frame`] is true (FROGLIGHT_TRACE_INSPECTOR): its terms that hold.
    pub fn wants_frame_why(&self, now: Instant) -> String {
        let mut on = Vec::new();
        if self.settle > 0 {
            on.push("settle".to_string());
        }
        if self.glide.is_some() {
            on.push("glide".to_string());
        }
        for p in &self.pages {
            if p.laid_out() && p.view.animating() {
                on.push(format!("animating {}", p.view.animating_why()));
            }
            if p.laid_out() && p.view.wake_at().is_some_and(|t| now >= t) {
                on.push("view wake".into());
            }
            if p.session.has_world() && !p.session.started() {
                on.push("not started".into());
            }
            if p.linked && !p.loaded {
                on.push("loading".into());
            }
            if p.session.next_wake().is_some_and(|t| now >= t) {
                on.push("timer".into());
            }
            if p.session.io_pending() {
                on.push("io".into());
            }
        }
        if !self.pages.is_empty() && crate::electron::pending() {
            on.push("electron pending".into());
        }
        on.join(", ")
    }

    /// When a page wants its next frame (its timers, its view's animations) or gives something back (`rest`), for the loop's
    /// sleep.
    pub fn wake_at(&self) -> Option<Instant> {
        // (A page host's frame still on its way to the window's copy: a moment later. The picture of a page gone: its end.)
        let taken = self.remotes.iter().any(|r| r.waits).then(|| Instant::now() + Duration::from_millis(1));
        let left = self.left.iter().map(|l| l.until).min();
        taken.into_iter().chain(left).chain(self.of_pages_wake()).min()
    }

    fn of_pages_wake(&self) -> Option<Instant> {
        self.pages.iter().flat_map(|p| [p.view.wake_at().filter(|_| p.laid_out()), p.session.next_wake(), p.rests_at.map(|(at, _)| at), p.trims_at, p.before.as_ref().filter(|_| !p.view.shows_transition()).map(|(_, until)| *until)]).flatten().chain(self.leaving.iter().map(|l| l.until)).min()
    }

    /// Each turn of the window's loop, a frame drawn or not: the pages drawn here that nobody sees give back what they can
    /// do without, two seconds after they went out of sight and every half a minute from then on, and the garbage of the
    /// pages' scripts goes in short steps. (The window's own page was the only one that rested: every tab kept all it had
    /// ever made for as long as the window was open, where a page host of its own gives it back.)
    pub fn rest(&mut self, host: &mut dyn Host, now: Instant) {
        self.let_go_of_left(host, now);
        for page in &mut self.pages {
            // (Its scripts told so, once it has been seen: a page being opened is not a hidden one. Never told, a tab left with
            // an animation went on with it, its frames paced by no screen: thousands a second, on the window's thread.)
            page.ever_seen |= page.seen();
            let hidden = page.ever_seen && !page.seen() && switches::on(switches::HIDDEN_TABS);
            if hidden != page.told_hidden && page.run(|view, session| session.visibility_changed(view, hidden)) == Some(true) {
                page.told_hidden = hidden;
            }
            if page.seen() || !page.loaded || !switches::on(switches::REST) {
                page.rests_at = None;
            } else {
                // (Its photos the second time only: a tab one comes back to at once has them.)
                let (at, before) = *page.rests_at.get_or_insert((now + RESTS_AFTER, false));
                if now >= at {
                    page.rests_at = Some((now + RESTS_AGAIN, true));
                    page.give_back(host, now, before);
                }
            }
            if page.trims_at.is_some_and(|at| now >= at) {
                let wait = page.run(|_, session| session.trim_step(TRIM_STEP_MS)).flatten();
                page.trims_at = wait.map(|wait| Instant::now() + wait);
            }
        }
    }

    /// The window at rest, or the system short of memory (`short`): every page drawn here gives back what it can do without,
    /// but one that moves.
    pub fn trim_idle(&mut self, host: &mut dyn Host, now: Instant, short: bool) {
        if !switches::on(switches::REST) {
            return;
        }
        for page in self.pages.iter_mut().filter(|p| p.loaded && !(p.seen() && p.view.animating())) {
            page.give_back(host, now, short);
        }
    }

    /// The pointer's look: the page's it is over, None over the window's.
    pub fn cursor(&self) -> Option<CursorShape> {
        let id = self.held.unwrap_or(self.hovered)?;
        self.page(id).map(|p| p.view.cursor).or_else(|| self.remote(id).map(|r| r.cursor))
    }

    /// The keys to page `id` (None: to the window's page): it hears `focus`, the one before `blur`.
    pub fn focus(&mut self, id: Option<u64>) {
        if self.focused == id {
            return;
        }
        // (A page host's page hears it from its page host, told it has the keys: `send_layouts`.)
        if let Some(before) = self.focused.and_then(|b| self.page(b)) {
            before.event("{\"ev\":\"blur\"}");
        }
        self.focused = id.filter(|id| self.page(*id).is_some() || self.remote(*id).is_some());
        if let Some(now) = self.focused.and_then(|f| self.page(f)) {
            now.event("{\"ev\":\"focus\"}");
        }
        self.send_layouts();
        self.settle = 3;
    }

    /// A pointer event (window coordinates; `mods` GLFW's): given to the page under it (or the one holding it), which
    /// a press focuses. The window's page is told when the pointer left it for a page; it gets the event when no page
    /// took it.
    pub fn pointer(&mut self, host: &mut dyn Host, p: Pointer, mods: i32) -> PointerRoute {
        // A button pressed that is held already: its release was never heard (a menu of the system's, a dialog or
        // another window took it). The gesture it held is over: counted on, it kept the pointer on its page for good.
        let bit = 1u32 << p.button.min(31);
        if p.kind == PointerKind::Down && self.buttons & bit != 0 {
            self.let_go();
        }
        let (target, screen) = (self.held.unwrap_or_else(|| self.hit(p.x, p.y)), self.screen);
        let mut route = PointerRoute::default();
        if target != self.hovered {
            match self.hovered {
                Some(id) => {
                    if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
                        let at = page.point((p.x, p.y));
                        page.run(|view, session| session.leave(view, at));
                    } else if let Some(r) = self.remote_mut(id) {
                        r.pointer = None;
                        r.send(Input::Leave);
                    }
                }
                None => route.main_left = true,
            }
            self.hovered = target;
        }
        // A press on the picture of the tab one left, there until this page has drawn: neither page's, nor is its release.
        if p.kind == PointerKind::Down {
            self.unheard &= !bit;
        }
        let picture = p.kind != PointerKind::Move && p.kind != PointerKind::Up && self.stands_at(p.x, p.y);
        if picture || p.kind == PointerKind::Up && self.unheard & bit != 0 {
            match p.kind {
                PointerKind::Down => self.unheard |= bit,
                PointerKind::Up => self.unheard &= !bit,
                _ => {}
            }
            route.taken = true;
            return route;
        }
        // A press on a draggable region of the page under it (`-webkit-app-region: drag`, `no-drag` excepted), the
        // window frameless: the window's to drag, from this event; the page hears nothing of it, nor of its release.
        if p.kind == PointerKind::Down
            && p.button == 0
            && self.buttons == 0
            && self.drag_regions
            && let Some(id) = target
            && self.drags_at(id, (p.x, p.y))
        {
            route.drag = true;
            route.taken = true;
            return route;
        }
        if p.kind == PointerKind::Down {
            if self.buttons == 0 {
                self.held = Some(target);
            }
            self.buttons |= bit;
            self.focus(target);
        }
        if let Some(id) = target {
            if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
                let ((x, y), before) = (page.point((p.x, p.y)), page.view.zoom());
                page.run(|view, session| session.pointer(view, host, Pointer { x, y, ..p }, mods));
                page.say_zoom(before, screen);
                route.taken = true;
                self.settle = 3;
            } else if let Some(r) = self.remote_mut(id) {
                // (Its page host told the pointer's place first, in its points, then the press or the wheel.)
                r.point((p.x, p.y));
                match p.kind {
                    PointerKind::Down | PointerKind::Up => {
                        let action = if p.kind == PointerKind::Down { 1 } else { 0 };
                        r.send(Input::Button { button: p.button as i32, action, mods });
                    }
                    PointerKind::Scroll => {
                        r.send(Input::Scroll { dx: 0.0, dy: -p.notches as f64, mods });
                    }
                    PointerKind::Pixels => {
                        let (phase, momentum) = (crate::input::scroll_phase::NONE, crate::input::scroll_phase::NONE);
                        r.send(Input::Precise { dx: 0.0, dy: p.notches as f64, phase, momentum, mods });
                    }
                    PointerKind::Move => {}
                }
                route.taken = true;
            }
        }
        if p.kind == PointerKind::Up {
            // (A release whose press was not heard here: the window's page had it, before there was any view. It hears the
            // release too. A window opened under the user's press, its page then covered by a view's, went on selecting text
            // for good, and drew itself at each of the screen's frames: a quarter of a core, at rest.)
            if self.buttons & bit == 0 {
                route.taken = false;
            }
            self.buttons &= !bit;
            if self.buttons == 0 {
                self.held = None;
            }
        }
        route
    }

    /// A trackpad's scroll at `at` (window coordinates): the page's the gesture began over (`GestureLatch`), true when
    /// that is a view's page (false: the window's page's, even over a view now).
    pub fn precise_scroll(&mut self, host: &mut dyn Host, at: (f32, f32), delta: (f64, f64), phase: u8, momentum: u8, mods: i32) -> bool {
        let hit = self.held.unwrap_or_else(|| self.hit(at.0, at.1));
        let Some(id) = self.latch.scroll(hit, phase, momentum) else { return false };
        if self.stands_at(at.0, at.1) {
            return true;
        }
        if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
            let at = page.point(at);
            page.run(|view, session| session.precise_scroll(view, host, at, delta, phase, momentum, mods));
            self.settle = 3;
            return true;
        }
        let Some(r) = self.remote_mut(id) else { return false };
        r.point(at);
        let sent = r.send(Input::Precise { dx: delta.0, dy: delta.1, phase, momentum, mods });
        let scale = r.frame.as_ref().map_or(1.0, |f| r.pixels(f));
        let picture = r.frame.as_ref().and_then(|f| f.moves.as_ref()).map(|m| (m, scale));
        r.lead.precise(picture, (at.0 - r.place.bounds.x, at.1 - r.place.bounds.y), delta, phase, momentum, mods, sent);
        true
    }

    /// A wheel's notches at `at` (window coordinates; sideways positive left and up or down positive up, as GLFW's):
    /// the page's under it, true when it is a view's (its scripts hear it first, its view scrolls what they did not
    /// cancel, sideways too).
    pub fn wheel(&mut self, host: &mut dyn Host, at: (f32, f32), notches: (f64, f64), mods: i32) -> bool {
        let Some(id) = self.hit(at.0, at.1) else { return false };
        if self.standing.contains(&id) {
            return true;
        }
        let screen = self.screen;
        if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
            let (at, before) = (page.point(at), page.view.zoom());
            page.run(|view, session| session.wheel(view, host, at, notches, mods));
            page.say_zoom(before, screen);
            self.settle = 3;
            return true;
        }
        let Some(r) = self.remote_mut(id) else { return false };
        r.point(at);
        r.send(Input::Scroll { dx: notches.0, dy: notches.1, mods });
        true
    }

    /// A trackpad's pinch step at `at` (window coordinates; the engine's phase): the page's the pinch began over, true
    /// when that is a view's. A page host's page is magnified as a window's page is (where its window's options allow
    /// it); one drawn here only hears it (its scripts may zoom what they like): it is not magnified.
    pub fn pinch(&mut self, at: (f32, f32), magnification: f64, phase: i32, mods: i32) -> bool {
        let hit = self.hit(at.0, at.1);
        let Some(id) = self.latch.pinch(hit, phase) else { return false };
        if self.stands_at(at.0, at.1) {
            return true;
        }
        if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
            let at = page.point(at);
            page.run(|view, session| session.pinch(view, at, 1.0 + magnification, pinch_bits(phase), mods, false));
            self.settle = 3;
            return true;
        }
        let Some(r) = self.remote_mut(id) else { return false };
        let (x, y) = ((at.0 - r.place.bounds.x) as f64, (at.1 - r.place.bounds.y) as f64);
        r.send(Input::Pinch { magnification, x, y, phase, mods });
        true
    }

    /// The pointer left the window from `at`: the page it was over hears it; true when it was over the window's page.
    pub fn leave(&mut self, at: (f32, f32)) -> bool {
        match self.hovered.take() {
            Some(id) => {
                if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
                    let at = page.point(at);
                    page.run(|view, session| session.leave(view, at));
                } else if let Some(r) = self.remote_mut(id) {
                    r.pointer = None;
                    r.send(Input::Leave);
                }
                false
            }
            None => true,
        }
    }

    /// A key (GLFW's), with the character it types: the focused page's, when there is one (the window's page then hears
    /// nothing of it): whether that page took it (its scripts cancelled it, so the character GLFW gives next is not
    /// typed). None: no view's page is focused.
    pub fn key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32, typed: Option<char>) -> Option<bool> {
        let id = self.focused?;
        if typed.is_some() && self.types_unseen() {
            return Some(true);
        }
        // (A page host's page: the key and its character go together; its page host decides what is typed.)
        if let Some(r) = self.remote(id) {
            r.send(Input::Key { key, action, mods, typed: typed.map(|c| c as u32) });
            return Some(typed.is_some() && action != keys::RELEASE);
        }
        let screen = self.screen;
        let page = self.pages.iter_mut().find(|q| q.id == id)?;
        let before = page.view.zoom();
        let taken = page.run(|view, session| session.key(view, host, key, action, mods, typed)).unwrap_or(false);
        page.say_zoom(before, screen);
        self.settle = 3;
        Some(taken)
    }

    /// A character typed: the focused page's, true when there is one.
    pub fn text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
        let Some(id) = self.focused else { return false };
        if self.types_unseen() {
            return true;
        }
        if let Some(r) = self.remote(id) {
            r.send(Input::Char { codepoint });
            return true;
        }
        let Some(page) = self.pages.iter_mut().find(|q| q.id == id) else { return false };
        page.run(|view, session| session.text(view, host, codepoint));
        self.settle = 3;
        true
    }

    /// What an input method did: the focused page's, true when there is one.
    pub fn compose(&mut self, host: &mut dyn Host, c: &Composing) -> bool {
        let Some(id) = self.focused else { return false };
        if self.types_unseen() {
            return true;
        }
        if let Some(r) = self.remote(id) {
            r.send(Input::Compose(c.clone()));
            return true;
        }
        let Some(page) = self.pages.iter_mut().find(|q| q.id == id) else { return false };
        page.run(|view, session| session.compose(view, host, c));
        self.settle = 3;
        true
    }

    /// The caret of what takes text in the focused page, in the window: None when no page here has the keys, Some(None)
    /// when nothing takes text in the one that has.
    pub fn text_caret(&mut self) -> Option<Option<TextCaret>> {
        let id = self.focused?;
        let caret = match self.remote(id) {
            Some(r) => r.caret.map(|c| c.moved(r.place.bounds.x, r.place.bounds.y)),
            None => {
                let page = self.pages.iter_mut().find(|q| q.id == id)?;
                let (x, y) = page.offset();
                page.view.text_caret().map(|c| c.moved(x, y))
            }
        };
        Some(caret.map(|c| TextCaret { owner: c.owner ^ (id as u32) << 24, ..c }))
    }

    /// The system's theme changed: every page restyled for it, its scripts told.
    pub fn color_scheme(&mut self, dark: bool) {
        for page in &mut self.pages {
            page.run(|view, session| session.color_scheme(view, dark));
        }
        self.settle = 3;
    }

    /// A press and release of `button` at `at` (a scripted step), given to the page under it as the user's; false when no
    /// page is there (the window's page's).
    pub fn click(&mut self, host: &mut dyn Host, at: (f32, f32), button: u32) -> bool {
        if self.hit(at.0, at.1).is_none() {
            return false;
        }
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            let route = self.pointer(host, Pointer { kind, x: at.0, y: at.1, button, notches: 0.0, shift: false }, 0);
            // (A press on a draggable region is the window's: the page hears neither it nor its release.)
            if route.drag {
                break;
            }
        }
        true
    }

    /// Calls a page's function by name (a test's), None before its scripts start.
    pub fn call_function(&mut self, id: u64, name: &str, arg: &str) -> Option<String> {
        let page = self.pages.iter_mut().find(|q| q.id == id)?;
        page.run(|view, session| session.call_function(view, name, arg))?
    }
}

/// A pinch's phase, from the engine's.
fn pinch_bits(phase: i32) -> u8 {
    use crate::input::pinch_phase::{BEGAN, CHANGED, ENDED};
    match phase {
        1 | 2 => BEGAN,
        5 | 6 => ENDED,
        _ => CHANGED,
    }
}

/// Draws a page at its view's bounds within its clip, on the colour under it; one not shown (its view hidden, out of the
/// window, of no size yet) is laid out all the same, unseen, until it has loaded: its scripts start after its first
/// frame, and Electron loads a hidden view's page (an app often shows a view once its page has loaded).
fn draw_page(page: &mut ViewPage, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
    let shown = page.place.shown();
    let seen = page.seen();
    if !page.laid_out() {
        return;
    }
    // Zoomed: in units of its own, from its view's corner, drawn at the device's scale times its zoom, as a zoomed window's
    // page is; then put there, that much larger, in the window's list (on a whole device pixel).
    let zoom = page.view.zoom();
    let (left, top) = page.offset();
    let own = |r: Rect| if zoom == 1.0 { r } else { Rect::new((r.x - left) / zoom, (r.y - top) / zoom, r.w / zoom, r.h / zoom) };
    let corner = [left, top].map(|v| (v * scale).round() / scale);
    let scale = if zoom == 1.0 { scale } else { scale * zoom };
    let mut apart = if seen && zoom == 1.0 { DrawList::new() } else { list.for_zoomed() };
    let target = if seen && zoom == 1.0 { &mut *list } else { &mut apart };
    let size = page.size();
    let place = own(page.place.bounds);
    let bounds = if seen { place } else { Rect::new(place.x, place.y, size.0 as f32, size.1 as f32) };
    // (Cut by what is around it, it has the corners of its bounds no more.)
    let radius = if seen && shown == page.place.bounds { page.place.radius / zoom } else { 0.0 };
    let rounded = target.push_rounded_clip(if seen { own(shown) } else { bounds }, [radius; 4], scale);
    if seen && page.place.background & 0xFF != 0 {
        target.rect(place, page.place.background, 0.0, None);
    }
    page.images.begin_frame();
    host.page_zoom(zoom);
    let swapped = host.swap_images(&mut page.images);
    let started = Instant::now();
    let drawn = page.run(|view, _| view.frame(host, target, bounds, scale));
    slow(page.id, "laid out", started);
    if std::mem::replace(&mut page.laid_at, (bounds.w, bounds.h)) != (bounds.w, bounds.h) {
        page.laid_in = started.elapsed().as_secs_f64() * 1000.0;
    }
    if swapped {
        host.swap_images(&mut page.images);
    }
    host.page_zoom(1.0);
    match drawn {
        Some(drawn) => {
            target.pop_rounded_clip(rounded);
            if seen && zoom != 1.0 {
                list.append_zoomed(apart, zoom, (corner[0], corner[1]));
            }
            if let Err(e) = drawn {
                eprintln!("electron: the page of view {}: {}", page.id, e.0);
            }
        }
        // (Stopped within its clips and its layers, which nothing closes: this frame has nothing, the next draws again.)
        None => target.clear(),
    }
}

/// FROGLIGHT_TRACE_VIEW_TIMES=<ms>: each step of a view's page drawn here that took that long or more, on stderr.
fn slow(id: u64, step: &str, started: Instant) {
    static LEAST: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    let least = *LEAST.get_or_init(|| std::env::var("FROGLIGHT_TRACE_VIEW_TIMES").ok().and_then(|v| v.parse().ok()));
    let took = started.elapsed().as_secs_f64() * 1000.0;
    if least.is_some_and(|least| took >= least) {
        eprintln!("view {id}: {step} in {took:.1} ms");
    }
}

/// Runs `f` as page `id`'s when it is linked.
fn as_page<R>(linked: bool, id: u64, f: impl FnOnce() -> R) -> R {
    if linked { crate::electron::with_page(id, f) } else { f() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_as_electron_writes_them() {
        assert_eq!(parse_color("#fff"), Some(0xFFFF_FFFF));
        assert_eq!(parse_color("#123456"), Some(0x1234_56FF));
        // Electron's alpha comes first.
        assert_eq!(parse_color("#80123456"), Some(0x1234_5680));
        assert_eq!(parse_color("#8abc"), Some(0xAABB_CC88));
        assert_eq!(parse_color("transparent"), Some(0));
        assert_eq!(parse_color("#00000000"), Some(0));
        assert_eq!(parse_color("rgb(255, 0, 10)"), Some(0xFF00_0AFF));
        assert_eq!(parse_color("rgba(0,0,0,0.5)"), Some(0x0000_0080));
        assert_eq!(parse_color("red"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn a_layout_lists_its_views_bottom_to_top_with_their_clips() {
        let cmd = json::parse(
            r##"{"op":"viewLayout","views":[
                {"id":4,"x":0,"y":0,"width":400,"height":300,"clip":{"x":0,"y":0,"width":800,"height":600},"visible":true},
                {"id":7,"x":350,"y":10,"width":400,"height":300,"clip":{"x":360,"y":0,"width":440,"height":600},"visible":false,"background":"#00000000","radius":12,"opacity":0.5,"transform":[1,0,0,0,0,1,0,0,0,0,1,0,20,0,-40,1]},
                {"x":1,"y":2,"width":3,"height":4},
                {"id":9,"x":"no"}
            ]}"##,
        )
        .unwrap();
        let views = parse_layout(&cmd);
        assert_eq!(views.len(), 2, "an entry without an id or bounds is left out");
        assert_eq!(views[0].id, 4);
        assert_eq!(views[0].background, DEFAULT_BACKGROUND, "white under a page that sets no colour, as Chromium's");
        assert_eq!(views[1].shown(), Rect::new(360.0, 10.0, 390.0, 300.0), "its bounds within its clip");
        assert!(!views[1].visible);
        assert_eq!(views[1].background, 0);
        assert_eq!((views[0].radius, views[1].radius), (0.0, 12.0));
        assert_eq!((views[0].transform, views[0].opacity, views[1].opacity), (None, 1.0, 0.5));
        assert_eq!(views[1].transform.map(|t| (t[0], t[12], t[14])), Some((1.0, 20.0, -40.0)));
        let turned = Placement { visible: true, ..views[1] };
        assert!(!turned.hit(370.0, 20.0) && Placement { transform: None, ..turned }.hit(370.0, 20.0), "a page turned is not pressed");
    }

    use crate::test_host::Glyphless as NoHost;

    /// A view's page speaks on its own link: it says it loaded there, the main process's `focus` for its contents
    /// (`webContents.focus()`) gives it the keys and it says so there, and its link closes when the window drops it.
    #[cfg(unix)]
    #[test]
    fn a_view_page_speaks_on_its_own_link() {
        use crate::electron::{EVENT, HELLO, INIT, COMMAND, read_frame, write_frame};
        use std::os::unix::net::UnixStream;
        const ID: u64 = 9301;
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><head>{}</head><body style=margin:0>", crate::test_host::site_font(&dir));
        std::fs::write(dir.join("index.html"), page).unwrap();
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let main_side = std::thread::spawn(move || {
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            write_frame(&mut main, INIT, br#"{"preload":"","url":"app-v://left/"}"#).unwrap();
            write_frame(&mut main, COMMAND, br#"{"op":"focus"}"#).unwrap();
            while let Ok(Some((kind, body))) = read_frame(&mut main) {
                if kind == EVENT {
                    told.send(String::from_utf8(body).unwrap()).unwrap();
                }
            }
            told.send("closed".into()).unwrap();
        });
        let closing = window_side.try_clone().unwrap();
        crate::electron::connect_page_streams(
            ID,
            Box::new(window_side.try_clone().unwrap()),
            Box::new(window_side),
            "tok",
            Some(Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both)))),
        )
        .unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, ID, &dir.to_string_lossy(), "index.html", (200.0, 100.0), Some(String::new()), true).unwrap();
        pages.layout(&[Placement { id: ID, bounds: Rect::new(0.0, 0.0, 200.0, 100.0), clip: Rect::new(0.0, 0.0, 200.0, 100.0), radius: 0.0, transform: None, opacity: 1.0, visible: true, background: 0, plain: false, mirror: None }]);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut frames = 0;
        while (pages.focused() != Some(ID) || frames < 3) && Instant::now() < deadline {
            frames += 1;
            pages.before_frame(&mut host);
            pages.frame(&mut host, &mut DrawList::new(), 1.0);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pages.focused(), Some(ID), "its contents focused by the main process");
        pages.drop_page(&mut host, ID);
        main_side.join().unwrap();
        let events: Vec<String> = heard.try_iter().collect();
        assert!(events.iter().any(|e| e == r#"{"ev":"did-finish-load"}"#), "{events:?}");
        assert!(events.iter().any(|e| e == r#"{"ev":"focus"}"#), "{events:?}");
        assert_eq!(events.last().map(String::as_str), Some("closed"), "its link closed when the window dropped it");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_pointer_hits_the_topmost_visible_view_within_its_clip() {
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        // (Placements alone: the hit test needs no page.)
        let place = |id, x, clip_w, visible| Placement {
            id,
            bounds: Rect::new(x, 0.0, 200.0, 100.0),
            clip: Rect::new(x, 0.0, clip_w, 100.0),
            radius: 0.0,
            transform: None,
            opacity: 1.0,
            visible,
            background: 0,
            plain: false,
            mirror: None,
        };
        let placements = [place(1, 0.0, 200.0, true), place(2, 100.0, 50.0, true), place(3, 0.0, 200.0, false)];
        assert_eq!(pages.hit(10.0, 10.0), None, "no page: the window's");
        pages.layout(&placements);
        assert!(pages.pages().is_empty(), "a layout of views whose pages are not here moves nothing");
        let hit = |x: f32| placements.iter().rev().find(|p| p.hit(x, 10.0)).map(|p| p.id);
        assert_eq!(hit(120.0), Some(2), "the upper view");
        assert_eq!(hit(170.0), Some(1), "the upper view's clip ends at 150: the one under it");
        assert_eq!(hit(10.0), Some(1), "a hidden view is never hit");
        assert_eq!(hit(250.0), None);
    }

    /// The window's screen is each of its views' pages', as a browser tells every page the screen its window is on (not
    /// their viewports: an app takes a page as high as its screen for a full screen one): a page open when it is said,
    /// one opened after, and each again when the window moves to another screen.
    #[test]
    fn the_windows_screen_is_its_views_pages() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-screen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=margin:0>").unwrap();
        let site = dir.to_string_lossy().into_owned();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 1, &site, "index.html", (200.0, 100.0), None, false).unwrap();
        assert_eq!(pages.pages()[0].view.screen, None, "nothing said yet: its viewport stands for it");
        let retina = [1512.0, 982.0, 0.0, 38.0, 1512.0, 886.0];
        pages.set_screen(retina);
        pages.open_page(&mut host, 2, &site, "index.html", (200.0, 100.0), None, false).unwrap();
        assert_eq!(pages.pages().len(), 2);
        assert!(pages.pages().iter().all(|p| p.view.screen == Some(retina)), "the open page and the one opened after");
        let beside = [1920.0, 1080.0, 1512.0, 0.0, 1920.0, 1040.0];
        pages.set_screen(beside);
        assert!(pages.pages().iter().all(|p| p.view.screen == Some(beside)), "the window on another screen");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A view's page zoomed (`webContents.setZoomLevel`): it is laid out for its view's size over its zoom and seen in
    /// the window at its place, that much larger; the pointer is at its own point there; its zoom keys are said by it, the
    /// window's screen is smaller to it. Back at 100 %, all is as it was.
    #[test]
    fn a_view_s_page_is_zoomed() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-zoom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = "<!doctype html><style>body{margin:0}div{position:absolute;left:20px;top:10px;width:40px;height:30px;background:#123456}@media(min-resolution:1.4dppx){div{background:#abcdef}}</style><div></div>";
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 1, &dir.to_string_lossy(), "index.html", (300.0, 150.0), None, false).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        pages.set_screen([1500.0, 900.0, 0.0, 0.0, 1500.0, 840.0]);
        let place = Rect::new(35.0, 25.0, 300.0, 150.0);
        pages.layout(&[Placement { id: 1, bounds: place, clip: place, radius: 0.0, transform: None, opacity: 1.0, visible: true, background: 0xFFFF_FFFF, plain: false, mirror: None }]);
        let mut drawn = |pages: &mut ViewPages| {
            let mut list = DrawList::new();
            pages.frame(&mut host, &mut list, 1.0);
            let clip = |i: &crate::draw::Item| list.clips[i.clip as usize];
            let box_of = |rgba| list.items.iter().find(|i| i.rgba == rgba).map(|i| (i.rect, clip(i)));
            (box_of(0x1234_56FF), box_of(0xABCD_EFFF))
        };
        let still = drawn(&mut pages);
        assert_eq!(still, (Some((Rect::new(55.0, 35.0, 40.0, 30.0), place)), None));
        pages.page_mut(1).unwrap().set_zoom(1.5, Some([1500.0, 900.0, 0.0, 0.0, 1500.0, 840.0]));
        assert_eq!(drawn(&mut pages), (None, Some((Rect::new(65.0, 40.0, 60.0, 45.0), place))), "and its styles know it");
        let page = pages.page(1).unwrap();
        assert_eq!((page.size(), page.view.screen), ((200.0, 100.0), Some([1000.0, 600.0, 0.0, 0.0, 1000.0, 560.0])));
        // (The window's point of the middle of the box, as its page has it.)
        let at = page.point((95.0, 62.5));
        assert_eq!(page.view.page_point(at.0, at.1), (40.0, 25.0));
        pages.page_mut(1).unwrap().set_zoom(1.0, Some([1500.0, 900.0, 0.0, 0.0, 1500.0, 840.0]));
        assert_eq!(drawn(&mut pages), still);
        assert_eq!(pages.page(1).unwrap().view.screen, Some([1500.0, 900.0, 0.0, 0.0, 1500.0, 840.0]));
    }

    /// `webContents.sendInputEvent` of a view whose page is drawn in the window: that page hears it, at its own point,
    /// though another view covers it. It heard nothing.
    #[test]
    fn an_input_made_up_for_a_page_is_its_own() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-input-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=margin:0><div style=height:3000px>").unwrap();
        let site = dir.to_string_lossy().into_owned();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        for id in [1, 2] {
            pages.open_page(&mut host, id, &site, "index.html", (200.0, 100.0), None, false).unwrap();
        }
        pages.layout(&[placed(1, 50.0, 200.0), placed(2, 50.0, 200.0)]);
        let mut frames = |pages: &mut ViewPages| {
            for _ in 0..30 {
                pages.before_frame(&mut NoHost);
                pages.frame(&mut NoHost, &mut DrawList::new(), 1.0);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        frames(&mut pages);
        assert_eq!(pages.hit(60.0, 10.0), Some(2), "the one over the other");
        pages.input(&mut host, 1, Input::Move { x: 10.0, y: 10.0 });
        pages.input(&mut host, 1, Input::Scroll { dx: 0.0, dy: -2.0, mods: 0 });
        frames(&mut pages);
        let scrolled = |pages: &ViewPages, id| pages.page(id).unwrap().view.scroll_y();
        assert!(scrolled(&pages, 1) > 50.0, "{}", scrolled(&pages, 1));
        assert_eq!(scrolled(&pages, 2), 0.0);
        assert_eq!((pages.focused(), pages.held, pages.buttons), (None, None, 0));
        pages.input(&mut host, 1, Input::Button { button: 0, action: 1, mods: 0 });
        assert_eq!(pages.focused(), Some(1), "pressed: it has the keys");
        assert_eq!((pages.held, pages.buttons), (None, 0), "the user's own pointer holds nothing");
        // A page that is not here, a button that is none: nothing.
        pages.input(&mut host, 9, Input::Leave);
        pages.input(&mut host, 1, Input::Button { button: -5, action: 0, mods: 0 });
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A plain `View`'s background (`setBackgroundColor` on a `View`) is drawn, between the pages in the views' paint
    /// order, within its clip; one with no colour draws nothing.
    #[test]
    fn a_plain_view_s_background_is_drawn_in_its_place() {
        let cmd = json::parse(
            r##"{"op":"viewLayout","views":[
                {"plain":true,"x":10,"y":20,"width":100,"height":50,"clip":{"x":0,"y":0,"width":60,"height":600},"background":"#ff336699"},
                {"plain":true,"x":0,"y":0,"width":100,"height":50},
                {"plain":true,"x":0,"y":0,"width":100,"height":50,"visible":false,"background":"#123456"}
            ]}"##,
        )
        .unwrap();
        let views = parse_layout(&cmd);
        assert_eq!(views.len(), 2, "a plain view with no colour draws nothing: left out");
        assert!(views[0].plain && views[0].id == 0);
        assert_eq!(views[0].background, 0x3366_99FF, "Electron's alpha first");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        assert!(pages.is_empty());
        pages.layout(&views);
        assert!(!pages.is_empty(), "a plain view is something to draw");
        let cmd = json::parse(r#"{"views":[{"plain":true,"x":0,"y":0,"width":9,"height":9,"mirror":{"id":5,"light":0.6}},{"id":5,"x":0,"y":0,"width":9,"height":9,"mirror":{"id":5}}]}"#).unwrap();
        let both: Vec<_> = parse_layout(&cmd).iter().map(|v| v.mirror).collect();
        assert_eq!(both, [Some(Mirror { id: 5, light: 0.6, part: 0 }), None], "a plain view may show a page's frame, with no colour of its own; a page shows its own");
        assert_eq!(pages.hit(20.0, 30.0), None, "a plain view takes no pointer: the window's page has it");
        let mut list = DrawList::new();
        pages.frame(&mut NoHost, &mut list, 1.0);
        let rects: Vec<&crate::draw::Item> = list.items.iter().filter(|i| i.kind == crate::draw::ItemKind::Rect).collect();
        assert_eq!(rects.len(), 1, "the hidden one is not drawn: {rects:?}");
        assert_eq!(rects[0].rgba, 0x3366_99FF);
        assert_eq!(rects[0].rect, Rect::new(10.0, 20.0, 100.0, 50.0));
        assert_eq!(list.clips[rects[0].clip as usize], Rect::new(10.0, 20.0, 50.0, 50.0), "within its clip");
    }

    /// A trackpad's scroll goes to the page it began over until it ends, its momentum included, and a pinch likewise; a
    /// wheel's step of no gesture goes where the pointer is.
    #[test]
    fn a_gesture_stays_with_the_page_it_began_over() {
        use crate::input::scroll_phase::{BEGAN, CHANGED, ENDED, NONE};
        let mut latch = GestureLatch::default();
        assert_eq!(latch.scroll(Some(1), BEGAN, NONE), Some(1));
        assert_eq!(latch.scroll(Some(2), CHANGED, NONE), Some(1), "over another page now: still the first's");
        assert_eq!(latch.scroll(None, ENDED, NONE), Some(1));
        assert_eq!(latch.scroll(None, NONE, BEGAN), Some(1), "its momentum too");
        assert_eq!(latch.scroll(Some(2), NONE, CHANGED), Some(1));
        assert_eq!(latch.scroll(Some(2), NONE, ENDED), Some(1));
        assert_eq!(latch.scroll(Some(2), NONE, NONE), Some(2), "the gesture over: where the pointer is");
        assert_eq!(latch.scroll(None, BEGAN, NONE), None, "begun over the window's page");
        assert_eq!(latch.scroll(Some(3), CHANGED, NONE), None, "it stays the window's page's over a view");
        latch.forget(3);
        assert_eq!(latch.scroll(Some(3), CHANGED, NONE), None);
        assert_eq!(latch.scroll(Some(3), BEGAN, NONE), Some(3));
        latch.forget(3);
        assert_eq!(latch.scroll(Some(4), CHANGED, NONE), Some(4), "its page gone: where the pointer is");
        assert_eq!(latch.pinch(Some(5), 2), Some(5));
        assert_eq!(latch.pinch(None, 4), Some(5));
        assert_eq!(latch.pinch(Some(6), 5), Some(5), "its end too");
        assert_eq!(latch.pinch(Some(6), 4), Some(6), "a new one, where the pointer is");
    }

    /// A page host's side of a test: the window connects to it as to a view's page host.
    #[cfg(any(unix, windows))]
    struct FakePageHost {
        listener: crate::view_link::Listener,
        link: Option<crate::view_link::Channel>,
        dir: std::path::PathBuf,
    }

    #[cfg(any(unix, windows))]
    impl FakePageHost {
        fn new(name: &str) -> FakePageHost {
            let dir = std::env::temp_dir().join(format!("lfh-view-pages-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let socket = dir.join("view.sock");
            let listener = crate::view_link::Listener::bind(&socket.to_string_lossy(), "tok").unwrap();
            FakePageHost { listener, link: None, dir }
        }
        fn socket(&self) -> String {
            self.dir.join("view.sock").to_string_lossy().into_owned()
        }
        /// What the window sent since the last call (its link accepted first), waiting a little for `want` of them.
        fn heard(&mut self, want: usize) -> Vec<(u8, String)> {
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            let mut out = Vec::new();
            while Instant::now() < deadline {
                if self.link.is_none() {
                    self.link = self.listener.accept().pop().map(|(_, c)| c);
                }
                if let Some(link) = &self.link {
                    out.extend(link.take().into_iter().map(|(k, b)| (k, String::from_utf8(b).unwrap())));
                }
                if out.len() >= want {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            out
        }
        fn inputs(&mut self, want: usize) -> Vec<Input> {
            self.heard(want).into_iter().filter(|(k, _)| *k == crate::view_link::kind::INPUT).map(|(_, b)| Input::parse(&b).unwrap().0).collect()
        }
        fn send(&self, kind: u8, body: &str) {
            self.link.as_ref().unwrap().send(kind, body);
        }
    }

    #[cfg(any(unix, windows))]
    impl Drop for FakePageHost {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }

    fn placed(id: u64, x: f32, w: f32) -> Placement {
        Placement { id, bounds: Rect::new(x, 0.0, w, 100.0), clip: Rect::new(x, 0.0, w, 100.0), radius: 0.0, transform: None, opacity: 1.0, visible: true, background: 0xFFFF_FFFF, plain: false, mirror: None }
    }

    /// A view's page in a page host of its own: told its layout and whether it has the keys, given the pointer in its
    /// points, the wheel sideways and down, a key with the character it types; its frames are what the window shows,
    /// in the views' paint order with the plain views' backgrounds; when its page host is gone, its layer goes.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_page_host_s_page_is_shown_and_given_its_input() {
        let mut page_host = FakePageHost::new("remote");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        assert!(pages.open_remote(&mut host, 5, &page_host.socket()).is_err(), "a window that cannot show its frames refuses it");
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.set_window(2.0, true);
        let plain = Placement { id: 0, plain: true, background: 0x0000_FFFF, ..placed(0, 0.0, 400.0) };
        pages.layout(&[plain, placed(5, 100.0, 200.0)]);
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        let said = page_host.heard(1);
        let layout = Layout::parse(&said[0].1).unwrap();
        assert_eq!((said[0].0, layout.width, layout.height, layout.scale, layout.visible), (crate::view_link::kind::LAYOUT, 200.0, 100.0, 2.0, true));
        assert!(!layout.focused, "the keys are the window's page's until a press");
        assert_eq!(pages.hit(150.0, 10.0), Some(5));

        let press = |kind| Pointer { kind, x: 150.0, y: 40.0, button: 0, notches: 0.0, shift: false };
        assert!(pages.pointer(&mut host, press(PointerKind::Down), 0).taken);
        assert!(pages.pointer(&mut host, press(PointerKind::Up), 0).taken);
        assert!(pages.wheel(&mut host, (150.0, 40.0), (1.0, -2.0), 0));
        assert_eq!(pages.key(&mut host, keys::A, keys::PRESS, 0, Some('a')), Some(true), "its character goes with it");
        let heard = page_host.heard(6);
        let focused = heard.iter().find(|(k, _)| *k == crate::view_link::kind::LAYOUT).map(|(_, b)| Layout::parse(b).unwrap().focused);
        assert_eq!(focused, Some(true), "a press gave it the keys: {heard:?}");
        let inputs: Vec<Input> = heard.iter().filter(|(k, _)| *k == crate::view_link::kind::INPUT).map(|(_, b)| Input::parse(b).unwrap().0).collect();
        assert_eq!(
            inputs,
            vec![
                Input::Move { x: 50.0, y: 40.0 },
                Input::Button { button: 0, action: 1, mods: 0 },
                Input::Button { button: 0, action: 0, mods: 0 },
                Input::Scroll { dx: 1.0, dy: -2.0, mods: 0 },
                Input::Key { key: keys::A, action: keys::PRESS, mods: 0, typed: Some('a' as u32) },
            ]
        );

        // What the window's input method did goes to it, and where its caret is comes back, in the window's points.
        let mark = Composing::Mark { text: "^".into(), from: 1, count: 0 };
        assert!(pages.compose(&mut host, &mark));
        assert_eq!(page_host.inputs(1), vec![Input::Compose(mark)]);
        assert_eq!(pages.text_caret(), Some(None), "it takes no text yet");
        let caret = TextCaret { place: Rect::new(10.0, 20.0, 1.0, 18.0), owner: 4 };
        page_host.send(crate::view_link::kind::CARET, &TextCaret::to_json(Some(caret)));

        assert!(pages.layers().iter().all(|l| l.surface.is_none()), "no frame yet");
        page_host.send(crate::view_link::kind::FRAME, &Frame { surface: 7, width: 400, height: 200, seq: 1, ..Frame::default() }.to_json());
        page_host.send(crate::view_link::kind::CURSOR, r#"{"cursor":3}"#);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut news = RemoteNews::default();
        while news.frames.is_empty() && Instant::now() < deadline {
            news = pages.poll_remotes();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(news.frames.len(), 1);
        assert_eq!(pages.text_caret().flatten().map(|c| c.place), Some(Rect::new(110.0, 20.0, 1.0, 18.0)));
        let layers = pages.layers();
        assert_eq!(layers.len(), 2);
        assert_eq!((layers[0].id, layers[0].background), (0, 0x0000_FFFF), "the plain view under it, as laid out");
        assert_eq!((layers[1].id, layers[1].surface), (5, Some((7, 400, 200))));

        // A thing of the page given apart: a plain view shows it where it is, moved by its own place; nothing without it.
        let apart = |number, x| crate::view_link::Apart { number, x, y: 50, w: 40, h: 20, u: 6, v: 210 };
        let next = Frame { surface: 7, width: 400, height: 300, seq: 2, page: 200, scale: 2.0, apart: vec![apart(3, 100), apart(4, 0)], ..Frame::default() };
        page_host.send(crate::view_link::kind::FRAME, &next.to_json());
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while pages.remote(5).and_then(|r| r.frame.as_ref()).is_none_or(|f| f.seq != 2) && Instant::now() < deadline {
            pages.poll_remotes();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let place = pages.order.clone();
        let page = place.iter().find(|p| p.id == 5).copied().unwrap();
        let one = |part, transform| Placement { mirror: Some(Mirror { id: 5, light: 1.0, part }), plain: true, transform, clip: page.clip, ..Placement::whole(0, Rect::new(3.0, 0.0, 0.0, 0.0), 0) };
        let mut identity: Turn = [0.0; 16];
        (identity[0], identity[5], identity[10], identity[15]) = (1.0, 1.0, 1.0, 1.0);
        pages.layout(&[page, one(3, None), one(9, None), one(4, Some(identity))]);
        let layers = pages.layers();
        assert_eq!(layers.len(), 3, "none for a number the page gave nothing under");
        assert_eq!((layers[1].bounds, layers[1].part, layers[1].of), (Rect::new(page.bounds.x + 53.0, page.bounds.y + 25.0, 20.0, 10.0), (6, 210, 40, 20), 5));
        assert_eq!(layers[0].part, (0, 0, 400, 200), "the page shows none of the sheet under it");
        assert_eq!(layers[2].transform, Some(identity), "what does not turn does not move it either");
        pages.layout(&place);
        pages.release(5, 7);
        assert_eq!(page_host.heard(1).first().map(|(k, _)| *k), Some(crate::view_link::kind::RELEASE));

        drop(page_host);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut gone = Vec::new();
        while gone.is_empty() && Instant::now() < deadline {
            gone = pages.poll_remotes().gone;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(gone, vec![5], "its page host gone, its layer goes");
        assert_eq!(pages.hit(150.0, 10.0), None);
    }

    /// Without a compositor (Windows): a page host's frames are drawn in the window's own, each from a copy the window takes of
    /// it and gives back at once; the picture of a page stays while its view's next one has none, then goes.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_page_host_s_frames_are_drawn_in_the_window() {
        /// Takes any picture but while `late`, as texture 40, 41…
        #[derive(Default)]
        struct Shares {
            late: bool,
            made: u32,
            names: Vec<String>,
            dropped: Vec<u32>,
        }
        impl crate::scrollbar::Textures for Shares {
            fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
                1
            }
        }
        impl Host for Shares {
            fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<crate::view::Glyph> {
                None
            }
            fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<crate::view::ImageTexture> {
                None
            }
            fn image_size(&self, _: &str) -> Option<(u32, u32)> {
                None
            }
            fn has_image(&self, _: &str) -> bool {
                false
            }
            fn is_svg(&self, _: &str) -> bool {
                false
            }
            fn clipboard_set(&mut self, _: &str) {}
            fn clipboard_get(&mut self) -> Option<String> {
                None
            }
            fn take_shared(&mut self, name: &str, _: i32, _: i32, texture: &mut u32) -> i32 {
                if self.late {
                    return 1;
                }
                if self.names.last().is_none_or(|n| n != name) {
                    self.names.push(name.to_owned());
                    self.made += 1;
                    *texture = 39 + self.made;
                }
                0
            }
            fn drop_shared(&mut self, texture: u32) {
                self.dropped.push(texture);
            }
        }
        let frame = |surface, seq| Frame { surface, width: 400, height: 200, seq, ..Frame::default() }.to_json();
        let turn = |pages: &mut ViewPages, host: &mut Shares, done: &dyn Fn(&ViewPages) -> bool| {
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            while !done(pages) && Instant::now() < deadline {
                pages.poll_remotes();
                pages.take_frames(host);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(done(pages));
        };
        let drawn = |pages: &mut ViewPages, host: &mut Shares| {
            let mut list = DrawList::new();
            pages.frame(host, &mut list, 2.0);
            list.items.iter().map(|i| (i.kind, i.texture, i.rect, i.uv.y, i.uv.h, i.rgba)).collect::<Vec<_>>()
        };
        let mut page_host = FakePageHost::new("drawn");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = Shares { late: true, ..Shares::default() };
        pages.set_remote_identity("tok", 1, Some("here".into()));
        pages.draws_remotes = true;
        pages.set_window(2.0, true);
        pages.layout(&[placed(5, 100.0, 200.0)]);
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        assert!(!pages.composited() && pages.layers().is_empty());
        let empty = drawn(&mut pages, &mut host);
        assert_eq!((empty.len(), empty[0].0), (1, crate::draw::ItemKind::Rect), "its view's colour until it has a frame");

        // One not whole yet is asked for again a moment later, and is no other frame of the window's.
        page_host.heard(1);
        page_host.send(crate::view_link::kind::FRAME, &frame(7, 1));
        turn(&mut pages, &mut host, &|p| p.remotes[0].waits);
        assert!(pages.wake_at().is_some_and(|t| t <= Instant::now() + std::time::Duration::from_millis(5)));
        assert_eq!(drawn(&mut pages, &mut host).len(), 1);
        host.late = false;
        turn(&mut pages, &mut host, &|p| p.remotes[0].taken.is_some());
        assert!(pages.wants_frame(Instant::now()), "drawn in the window's next frame");
        assert_eq!(page_host.heard(1).iter().map(|(k, _)| *k).collect::<Vec<_>>(), [crate::view_link::kind::RELEASE], "given back at once");
        // (Its rows go up: it is drawn from its last one.)
        let place = Rect::new(100.0, 0.0, 200.0, 100.0);
        assert_eq!(drawn(&mut pages, &mut host), [(crate::draw::ItemKind::Image, 40, place, 1.0, -1.0, 0xFFFF_FFFF)]);

        // Its view made larger: the picture at its own size meanwhile, the view's colour around it.
        pages.layout(&[placed(5, 100.0, 300.0)]);
        let larger = drawn(&mut pages, &mut host);
        assert_eq!((larger.len(), larger[0].2.w, larger[1].2), (2, 300.0, place));
        pages.layout(&[placed(5, 100.0, 200.0)]);

        // Gone to another address: the page before stays until the next one's first frame.
        drop(page_host);
        turn(&mut pages, &mut host, &|p| p.remotes.is_empty());
        assert_eq!(drawn(&mut pages, &mut host)[0].1, 40);
        assert_eq!(pages.hit(150.0, 10.0), None, "a picture, no page");
        let mut next = FakePageHost::new("drawn-next");
        pages.open_remote(&mut host, 5, &next.socket()).unwrap();
        assert_eq!(drawn(&mut pages, &mut host)[0].1, 40);
        next.heard(1);
        next.send(crate::view_link::kind::FRAME, &frame(1, 1));
        turn(&mut pages, &mut host, &|p| p.remotes[0].texture == 41);
        assert_eq!(drawn(&mut pages, &mut host)[0].1, 41);
        assert!(host.names[0] != host.names[1] && host.names.iter().all(|n| n.starts_with("Local\\unbound-view-")), "{:?}", host.names);

        // Closed for good: nothing of it is left.
        pages.layout(&[]);
        pages.drop_page(&mut host, 5);
        pages.take_frames(&mut host);
        assert_eq!(host.dropped, [41]);
        assert!(drawn(&mut pages, &mut host).is_empty());
    }

    /// The inspector's panel docked beside the views (`set_room`): a view that reached under it is given what the panel
    /// leaves, its page laid out there, no press on the panel is its; the panel gone, it has its size again. A layout
    /// sent meanwhile is kept within the room too.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_view_keeps_out_of_the_inspector_s_panel() {
        let mut page_host = FakePageHost::new("room");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.set_window(1.0, true);
        pages.layout(&[placed(5, 0.0, 400.0)]);
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        let mut told = |n| page_host.heard(n).iter().filter(|(k, _)| *k == crate::view_link::kind::LAYOUT).map(|(_, b)| Layout::parse(b).unwrap().width).collect::<Vec<_>>();
        assert_eq!(told(1), [400.0]);
        assert_eq!(pages.hit(350.0, 10.0), Some(5));
        pages.set_room(Some(Rect::new(0.0, 0.0, 300.0, 100.0)));
        assert_eq!(told(1), [300.0], "laid out beside the panel, not under it");
        assert_eq!(pages.layers()[0].bounds.w, 300.0);
        assert_eq!((pages.hit(350.0, 10.0), pages.hit(250.0, 10.0)), (None, Some(5)), "the panel's place is not the view's");
        pages.layout(&[placed(5, 100.0, 300.0)]);
        assert_eq!(told(1), [200.0], "a layout sent while it is docked");
        pages.set_room(None);
        assert_eq!(told(1), [300.0], "the panel closed: as the program laid it out");
        assert_eq!(pages.hit(350.0, 10.0), Some(5));
    }

    /// A press whose release never came (a system's menu or a title bar's drag took it): the next press ends that
    /// gesture, and the pointer goes to what is under it again. Held by a count of buttons, it stayed on the first page.
    #[test]
    fn a_release_never_heard_does_not_keep_the_pointer() {
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        let at = |kind, x, button| Pointer { kind, x, y: 10.0, button, notches: 0.0, shift: false };
        pages.layout(&[placed(5, 0.0, 100.0), placed(6, 200.0, 100.0)]);
        pages.held = Some(Some(5));
        pages.buttons = 1;
        pages.pointer(&mut host, at(PointerKind::Move, 250.0, 0), 0);
        assert_eq!(pages.held, Some(Some(5)), "a drag past its edge is still its own");
        pages.pointer(&mut host, at(PointerKind::Down, 250.0, 0), 0);
        assert_ne!(pages.held, Some(Some(5)), "pressed again: that gesture was over");
        pages.pointer(&mut host, at(PointerKind::Down, 250.0, 1), 0);
        pages.pointer(&mut host, at(PointerKind::Up, 250.0, 0), 0);
        assert!(pages.held.is_some(), "the other button holds it still");
        pages.pointer(&mut host, at(PointerKind::Up, 250.0, 1), 0);
        assert_eq!((pages.held, pages.buttons), (None, 0));
        pages.pointer(&mut host, at(PointerKind::Down, 250.0, 0), 0);
        pages.let_go();
        assert_eq!((pages.held, pages.buttons), (None, 0));
    }

    /// Without a page host, a plain view's background is drawn in the window's frame between the pages drawn there: no
    /// layer of the compositor (which is over the window's frame) would hide them.
    #[test]
    fn a_plain_view_s_background_is_a_layer_only_over_page_hosts_frames() {
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let plain = Placement { id: 0, bounds: Rect::new(0.0, 0.0, 400.0, 300.0), clip: Rect::new(0.0, 0.0, 400.0, 300.0), radius: 0.0, transform: None, opacity: 1.0, visible: true, background: 0x16A3_4AFF, plain: true, mirror: None };
        pages.layout(&[plain]);
        assert!(!pages.composited());
        assert!(pages.layers().is_empty(), "drawn in the window's frame, not over it: {:?}", pages.layers());
        let mut list = DrawList::new();
        pages.frame(&mut NoHost, &mut list, 1.0);
        assert!(list.items.iter().any(|i| i.kind == crate::draw::ItemKind::Rect && i.rgba == 0x16A3_4AFF), "in the frame");
    }

    /// A page drawn in the window's frame (no compositor) is turned there as a compositor turns its layer: its picture, drawn
    /// flat, laid down through a plane about its centre; a plain view (the side of a page that leans) with it; flat again,
    /// nothing of it is left.
    #[test]
    fn a_view_s_page_drawn_in_the_window_is_turned_there() {
        use crate::draw::ItemKind;
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-turned-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style='margin:0;background:#16a34a'>").unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 7, &dir.to_string_lossy(), "index.html", (200.0, 100.0), None, false).unwrap();
        let place = Rect::new(40.0, 20.0, 200.0, 100.0);
        let (sin, cos) = 0.6f32.sin_cos();
        // perspective(400px) rotateY(0.6rad), as CSS multiplies them.
        let turn: Turn = [cos, 0.0, -sin, sin / 400.0, 0.0, 1.0, 0.0, 0.0, sin, 0.0, cos, -cos / 400.0, 0.0, 0.0, 0.0, 1.0];
        let page = Placement { transform: Some(turn), opacity: 0.5, ..Placement::whole(7, place, DEFAULT_BACKGROUND) };
        let side = Placement { id: 0, plain: true, ..Placement { opacity: 1.0, ..page } };
        pages.layout(&[side, page]);
        let mut list = DrawList::new();
        pages.frame(&mut host, &mut list, 1.0);
        let begins: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin && DrawList::plane_of(i) != 0).collect();
        assert_eq!(begins.iter().map(|i| i.thickness).collect::<Vec<_>>(), [1.0, 0.5], "the side, then the page over it, as faded as it is");
        assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::LayerEnd).count(), list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count());
        assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.matrix == 0), "what it holds is drawn flat");
        // Its centre stays where it is, the side that comes nearer is the higher.
        let seen = |x: f32, y: f32| list.drawn_bounds(DrawList::plane_of(begins[1]), Rect::new(x, y, 0.0, 0.0));
        let centre = seen(140.0, 70.0);
        assert!((centre.x - 140.0).abs() < 0.01 && (centre.y - 70.0).abs() < 0.01, "{centre:?}");
        let high = |x: f32| seen(x, 120.0).y - seen(x, 20.0).y;
        assert!((high(40.0) - high(240.0)).abs() > 10.0, "{} and {}", high(40.0), high(240.0));
        // Flat again.
        pages.layout(&[Placement::whole(7, place, DEFAULT_BACKGROUND)]);
        let mut list = DrawList::new();
        pages.frame(&mut host, &mut list, 1.0);
        assert!(!list.items.iter().any(|i| DrawList::plane_of(i) != 0));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// While the window's edge is dragged, a page stays drawn: made larger with the window when it is quickly laid out, cut to
    /// its place as it was when it is not; a view that does not span the window stays as it is. Then all are as laid out.
    #[test]
    fn a_page_stays_drawn_while_its_window_is_resized() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-resized-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style='margin:0;background:#16a34a'>").unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 1, &dir.to_string_lossy(), "index.html", (400.0, 260.0), None, false).unwrap();
        let place = Placement::whole(1, Rect::new(0.0, 40.0, 400.0, 260.0), DEFAULT_BACKGROUND);
        pages.layout(&[place]);
        pages.set_size((400.0, 300.0));
        pages.frame(&mut host, &mut DrawList::new(), 1.0);
        let mut drawn = |pages: &mut ViewPages, size: (f32, f32)| {
            let mut list = DrawList::new();
            pages.frame_resized(&mut host, &mut list, 1.0, size);
            assert!(!list.items.is_empty(), "drawn at {size:?}");
            pages.pages[0].place
        };
        pages.pages[0].laid_in = 1.0;
        assert_eq!(drawn(&mut pages, (500.0, 340.0)).bounds, Rect::new(0.0, 40.0, 500.0, 300.0), "as large as the window");
        pages.pages[0].laid_in = 160.0;
        let cut = drawn(&mut pages, (300.0, 200.0));
        assert_eq!((cut.bounds, cut.shown()), (place.bounds, Rect::new(0.0, 40.0, 300.0, 160.0)), "long to lay out: cut");
        assert_eq!(pages.order, [place], "as the main process laid them out");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `viewLayout`'s `over` without a compositor: the views go to their new places, a frame asked for until they are there,
    /// and none after.
    #[test]
    fn the_views_drawn_in_the_window_go_to_their_layout() {
        let flat = Placement { plain: false, ..Placement::whole(3, Rect::new(0.0, 0.0, 100.0, 100.0), DEFAULT_BACKGROUND) };
        let start = Instant::now();
        let glide = Glide { from: vec![Placement { opacity: 0.0, ..flat }], start, long: 1.0 };
        let mut moved: Turn = [0.0; 16];
        (moved[0], moved[5], moved[10], moved[15], moved[12]) = (1.0, 1.0, 1.0, 1.0, 80.0);
        let to = Placement { transform: Some(moved), ..flat };
        let half = glide.at(&to, start + Duration::from_millis(500));
        assert!((half.opacity - 0.5).abs() < 1e-3 && (half.transform.unwrap()[12] - 40.0).abs() < 1e-2, "{half:?}");
        assert_eq!(glide.at(&to, start + Duration::from_secs(2)), to, "there");
        assert_eq!(glide.at(&Placement { id: 4, ..to }, start), Placement { id: 4, ..to }, "one not seen before is there at once");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        pages.layout(&[flat]);
        pages.over = 0.05;
        pages.layout(&[to]);
        let mut frames = 0;
        while pages.wants_frame(Instant::now()) && frames < 1000 {
            pages.frame(&mut NoHost, &mut DrawList::new(), 1.0);
            frames += 1;
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!((3..1000).contains(&frames) && pages.glide.is_none(), "{frames} frames");
    }

    /// A press the window's page had before there was any view, released over a view's page that came under it: both hear the
    /// release. (The window's page went on selecting text for good.) One pressed on the view's page is its own.
    #[test]
    fn a_release_whose_press_was_the_window_s_is_the_window_s_too() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-release-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=margin:0>").unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 1, &dir.to_string_lossy(), "index.html", (200.0, 100.0), None, false).unwrap();
        pages.layout(&[Placement::whole(1, Rect::new(0.0, 0.0, 200.0, 100.0), DEFAULT_BACKGROUND)]);
        let at = |kind| Pointer { kind, x: 50.0, y: 50.0, button: 0, notches: 0.0, shift: false };
        assert!(!pages.pointer(&mut host, at(PointerKind::Up), 0).taken, "pressed before there was a view");
        assert!(pages.pointer(&mut host, at(PointerKind::Down), 0).taken);
        assert!(pages.pointer(&mut host, at(PointerKind::Up), 0).taken, "pressed on its page");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// What the main process gives a page of its own beside its site: its native logic by its one name, a clear canvas.
    #[test]
    fn a_page_is_given_its_native_logic_by_name_only() {
        let given = |text: &str| Given::parse(&json::parse(text).unwrap());
        assert_eq!(given(r#"{"op":"viewPage"}"#), Given::default());
        assert_eq!(given(r#"{"grant":["froglet-native"],"clear":true}"#), Given { native: true, clear: true });
        assert_eq!(given(r#"{"grant":["system","unbound"],"clear":1}"#), Given::default());
    }

    /// A page out of sight gives back what it can do without, once two seconds after it was last seen, its photos only the
    /// next time; one seen, or seen again, does not.
    #[test]
    fn a_page_out_of_sight_rests() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-rests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=margin:0>").unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, 1, &dir.to_string_lossy(), "index.html", (200.0, 100.0), None, false).unwrap();
        let place = Placement::whole(1, Rect::new(0.0, 0.0, 200.0, 100.0), DEFAULT_BACKGROUND);
        pages.layout(&[place]);
        pages.pages[0].loaded = true;
        let now = Instant::now();
        let after = |s: u64| now + Duration::from_secs(s);
        pages.rest(&mut host, now);
        assert_eq!(pages.pages[0].rests_at, None, "seen");
        pages.layout(&[Placement { visible: false, ..place }]);
        pages.rest(&mut host, now);
        assert_eq!(pages.pages[0].rests_at, Some((after(2), false)));
        assert_eq!(pages.wake_at(), Some(after(2)), "the loop comes round for it");
        pages.rest(&mut host, after(1));
        assert_eq!(pages.pages[0].rests_at, Some((after(2), false)), "not yet");
        pages.rest(&mut host, after(2));
        assert_eq!(pages.pages[0].rests_at, Some((after(32), true)), "then every half a minute");
        assert_eq!(pages.pages[0].trims_at, None, "no scripts: no garbage of theirs");
        pages.layout(&[place]);
        pages.rest(&mut host, after(3));
        assert_eq!(pages.pages[0].rests_at, None, "seen again");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `webContents.focus()` of a view whose page runs in a page host (`viewFocus`): its page has the keys, told so by
    /// its layout, and the keys go to it.
    #[cfg(any(unix, windows))]
    #[test]
    fn web_contents_focus_gives_a_page_host_s_page_the_keys() {
        let mut page_host = FakePageHost::new("focus");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.set_window(2.0, true);
        pages.layout(&[placed(5, 0.0, 200.0)]);
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        let first = page_host.heard(1);
        assert!(!Layout::parse(&first[0].1).unwrap().focused);
        assert!(pages.command(&mut host, r#"{"op":"viewFocus","id":5}"#), "a view command");
        assert_eq!(pages.focused(), Some(5));
        let heard = page_host.heard(1);
        let layout = heard.iter().find(|(k, _)| *k == crate::view_link::kind::LAYOUT).map(|(_, b)| Layout::parse(b).unwrap());
        assert_eq!(layout.map(|l| l.focused), Some(true), "told it has the keys: {heard:?}");
        assert_eq!(pages.key(&mut host, keys::A, keys::PRESS, 0, Some('a')), Some(true));
        assert_eq!(page_host.inputs(1), vec![Input::Key { key: keys::A, action: keys::PRESS, mods: 0, typed: Some('a' as u32) }]);
    }

    /// Another tab chosen, the picture of the one left still there until the new page has drawn (`set_standing`): a press
    /// and its release, a wheel and a trackpad's scroll on it reach neither page, a letter never the hidden one. The page
    /// drawn, it has them all. Pages are of one session only when the main process gave both the same number.
    #[cfg(any(unix, windows))]
    #[test]
    fn what_is_pressed_on_the_picture_of_another_tab_reaches_no_page() {
        let (mut left, mut chosen) = (FakePageHost::new("tab-left"), FakePageHost::new("tab-chosen"));
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.set_window(2.0, true);
        let hidden = |id| Placement { visible: false, ..placed(id, 0.0, 200.0) };
        pages.layout(&[placed(5, 0.0, 200.0), hidden(6)]);
        let shown = |id: u64, page: &FakePageHost, session: &str| format!(r#"{{"op":"viewRemote","id":{id},"socket":{}{session}}}"#, json::quote(&page.socket()));
        assert!(pages.command(&mut host, &shown(5, &left, r#","session":1"#)) && pages.command(&mut host, &shown(6, &chosen, r#","session":2"#)));
        assert!(!pages.same_session(5, 6), "a private window's page beside an ordinary one's");
        // (Linked again each time: its page host hears the window's layout first, on the link that is then its own.)
        chosen.heard(1);
        chosen.link = None;
        assert!(pages.command(&mut host, &shown(6, &chosen, "")) && !pages.same_session(5, 6), "not said: not known to be");
        chosen.heard(1);
        chosen.link = None;
        assert!(pages.command(&mut host, &shown(6, &chosen, r#","session":1"#)) && pages.same_session(5, 6));
        chosen.heard(1);
        pages.focus(Some(5));
        let at = |kind| Pointer { kind, x: 50.0, y: 20.0, button: 0, notches: 1.0, shift: false };

        pages.layout(&[hidden(5), placed(6, 0.0, 200.0)]);
        pages.set_standing(vec![6]);
        assert!(pages.pointer(&mut host, at(PointerKind::Down), 0).taken, "nor the window's page");
        assert!(pages.pointer(&mut host, at(PointerKind::Scroll), 0).taken);
        assert!(pages.wheel(&mut host, (50.0, 20.0), (0.0, -1.0), 0));
        assert!(pages.precise_scroll(&mut host, (50.0, 20.0), (0.0, -9.0), crate::input::scroll_phase::NONE, crate::input::scroll_phase::NONE, 0));
        assert_eq!(pages.focused(), Some(5), "a press there moves no focus");
        assert_eq!(pages.key(&mut host, keys::A, keys::PRESS, 0, Some('a')), Some(true));
        assert!(pages.text(&mut host, 'a' as u32), "a letter for the tab one left: nowhere");
        // Its page has drawn: the release of that press is still nobody's, what comes after is its own.
        pages.set_standing(Vec::new());
        assert!(pages.pointer(&mut host, at(PointerKind::Up), 0).taken);
        pages.pointer(&mut host, at(PointerKind::Down), 0);
        pages.pointer(&mut host, at(PointerKind::Up), 0);
        pages.key(&mut host, keys::A, keys::PRESS, 0, Some('a'));
        let button = |action| Input::Button { button: 0, action, mods: 0 };
        let typed = Input::Key { key: keys::A, action: keys::PRESS, mods: 0, typed: Some('a' as u32) };
        let until = |page: &mut FakePageHost, last: &Input| {
            let mut heard = Vec::new();
            for _ in 0..3 {
                heard.extend(page.inputs(1));
                if heard.contains(last) {
                    break;
                }
            }
            heard
        };
        let heard = until(&mut chosen, &typed);
        assert_eq!(heard, vec![Input::Move { x: 50.0, y: 20.0 }, button(1), button(0), typed]);
        pages.focus(Some(5));
        pages.key(&mut host, keys::A, keys::PRESS, 0, None);
        let last = Input::Key { key: keys::A, action: keys::PRESS, mods: 0, typed: None };
        assert_eq!(until(&mut left, &last), vec![last], "the tab one left heard nothing");
    }

    /// A covered window's page is hidden, as another tab's is, unless its app has it go on (`backgroundThrottling: false`,
    /// `--disable-backgrounding-occluded-windows`).
    #[cfg(any(unix, windows))]
    #[test]
    fn a_covered_window_s_pages_rest_unless_kept_awake() {
        let mut page_host = FakePageHost::new("covered");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.set_window(2.0, true);
        let laid = |awake| format!(r#"{{"op":"viewLayout","awake":{awake},"views":[{{"id":5,"x":0,"y":0,"width":200,"height":100}}]}}"#);
        assert!(pages.command(&mut host, &laid(false)));
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        let mut visible = || page_host.heard(1).iter().rfind(|(k, _)| *k == crate::view_link::kind::LAYOUT).map(|(_, b)| Layout::parse(b).unwrap().visible);
        assert_eq!(visible(), Some(true));
        pages.set_covered(true);
        assert_eq!(visible(), Some(false), "nobody sees it");
        assert!(pages.command(&mut host, &laid(true)));
        assert_eq!(visible(), Some(true), "its app has it go on");
        assert!(pages.command(&mut host, &laid(false)));
        assert_eq!(visible(), Some(false));
        pages.set_covered(false);
        assert_eq!(visible(), Some(true), "seen again");
    }

    /// A view's page host connected to again (the window told `viewRemote` once more): the earlier link is gone first,
    /// so the compositor forgets its surfaces, and gives none of them back to the new page host.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_page_host_linked_again_is_gone_first() {
        let mut page_host = FakePageHost::new("again");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.layout(&[placed(5, 0.0, 200.0)]);
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        page_host.heard(1);
        assert!(pages.poll_remotes().gone.is_empty());
        pages.open_remote(&mut host, 5, &page_host.socket()).unwrap();
        assert_eq!(pages.poll_remotes().gone, vec![5], "the earlier link's surfaces forgotten");
        assert_eq!(pages.remotes().len(), 1);
    }

    /// A trackpad's scroll that began over one view's page stays with it over the other's, and one that began over the
    /// window's page stays the window's; the sideways wheel and a pinch reach a view's page.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_trackpad_gesture_is_not_split_at_a_view_s_edge() {
        use crate::input::scroll_phase::{BEGAN, CHANGED, ENDED, NONE};
        let (mut left, mut right) = (FakePageHost::new("left"), FakePageHost::new("right"));
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.layout(&[placed(1, 0.0, 100.0), placed(2, 100.0, 100.0)]);
        pages.open_remote(&mut host, 1, &left.socket()).unwrap();
        pages.open_remote(&mut host, 2, &right.socket()).unwrap();
        left.heard(1);
        right.heard(1);
        assert!(pages.precise_scroll(&mut host, (50.0, 10.0), (0.0, 5.0), BEGAN, NONE, 0));
        assert!(pages.precise_scroll(&mut host, (150.0, 10.0), (0.0, 5.0), CHANGED, NONE, 0));
        assert!(pages.precise_scroll(&mut host, (150.0, 10.0), (0.0, 0.0), ENDED, NONE, 0));
        let steps = left.inputs(5).into_iter().filter(|i| matches!(i, Input::Precise { .. })).count();
        assert_eq!(steps, 3, "the whole gesture went to the page it began over");
        assert!(right.inputs(0).iter().all(|i| !matches!(i, Input::Precise { .. })), "none of it to the other");

        assert!(!pages.precise_scroll(&mut host, (250.0, 10.0), (0.0, 5.0), BEGAN, NONE, 0), "begun over the window's page");
        assert!(!pages.precise_scroll(&mut host, (150.0, 10.0), (0.0, 5.0), CHANGED, NONE, 0), "the window's still, over a view");
        assert!(!pages.precise_scroll(&mut host, (150.0, 10.0), (0.0, 0.0), ENDED, NONE, 0));

        assert!(pages.pinch((150.0, 10.0), 0.0, 2, 0));
        assert!(pages.pinch((50.0, 10.0), 0.1, 4, 0));
        assert!(pages.pinch((50.0, 10.0), 0.0, 5, 0));
        let pinch: Vec<Input> = right.inputs(4).into_iter().filter(|i| matches!(i, Input::Pinch { .. })).collect();
        assert_eq!(pinch.len(), 3, "the pinch stays with the page it began over: {pinch:?}");
        assert_eq!(pinch[1], Input::Pinch { magnification: 0.1, x: -50.0, y: 10.0, phase: 4, mods: 0 }, "in its points");
    }

    /// A press on a view's page's draggable region drags a frameless window (the page hears nothing of it), and a
    /// framed window's is the page's, as Electron's.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_view_s_draggable_region_moves_a_frameless_window() {
        let mut page_host = FakePageHost::new("drag");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.layout(&[placed(3, 100.0, 200.0)]);
        pages.open_remote(&mut host, 3, &page_host.socket()).unwrap();
        page_host.heard(1);
        let regions = [Region { x: 0.0, y: 0.0, w: 200.0, h: 30.0, kind: 1 }, Region { x: 150.0, y: 0.0, w: 50.0, h: 30.0, kind: 2 }];
        page_host.send(crate::view_link::kind::REGIONS, &crate::view_link::regions_to_json(&regions));
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !pages.poll_remotes().changed && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let press = |x| Pointer { kind: PointerKind::Down, x, y: 10.0, button: 0, notches: 0.0, shift: false };
        let up = |x| Pointer { kind: PointerKind::Up, x, y: 10.0, button: 0, notches: 0.0, shift: false };
        let route = pages.pointer(&mut host, press(120.0), 0);
        assert!(!route.drag && route.taken, "a framed window: the page's press");
        pages.pointer(&mut host, up(120.0), 0);
        pages.drag_regions = true;
        let route = pages.pointer(&mut host, press(120.0), 0);
        assert!(route.drag && route.taken, "a frameless window: its drag");
        let route = pages.pointer(&mut host, press(270.0), 0);
        assert!(!route.drag, "no-drag over it");
        pages.pointer(&mut host, up(270.0), 0);
        let route = pages.pointer(&mut host, press(120.0), 0);
        assert!(route.drag);
        let buttons = page_host.inputs(4).into_iter().filter(|i| matches!(i, Input::Button { action: 1, .. })).count();
        assert_eq!(buttons, 2, "the page heard the framed window's press and the no-drag one, not the drags");
    }

    /// A scripted click (a test's `--click`) on a draggable region is the window's, as a press is: the page hears neither
    /// its press nor its release; one on a no-drag part is the page's, both.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_click_on_a_draggable_region_is_not_the_page_s() {
        let mut page_host = FakePageHost::new("drag-click");
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.set_remote_identity("tok", 1, Some("org.lilyframe.views.test".into()));
        pages.drag_regions = true;
        pages.layout(&[placed(3, 100.0, 200.0)]);
        pages.open_remote(&mut host, 3, &page_host.socket()).unwrap();
        page_host.heard(1);
        let regions = [Region { x: 0.0, y: 0.0, w: 200.0, h: 30.0, kind: 1 }, Region { x: 150.0, y: 0.0, w: 50.0, h: 30.0, kind: 2 }];
        page_host.send(crate::view_link::kind::REGIONS, &crate::view_link::regions_to_json(&regions));
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !pages.poll_remotes().changed && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(pages.click(&mut host, (120.0, 10.0), 0));
        assert!(pages.click(&mut host, (270.0, 10.0), 0));
        // (Until the last click's release, which comes after anything the first one sent.)
        let mut buttons = Vec::new();
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !buttons.contains(&0) && Instant::now() < deadline {
            buttons.extend(page_host.inputs(1).into_iter().filter_map(|i| if let Input::Button { action, .. } = i { Some(action) } else { None }));
        }
        assert_eq!(buttons, vec![1, 0], "the no-drag click's press and release alone");
    }

    /// A thing given apart and the page it is on, turned alike: every point of it stays where it was on the page.
    #[test]
    fn a_turn_about_the_page_s_centre_leaves_a_thing_on_its_page() {
        // Perspective, then a turn about y.
        let (c, s, p) = (0.8f32, 0.6f32, 1.0 / 900.0);
        let turn: Turn = [c, 0.0, -s, s * p, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, -c * p, 0.0, 0.0, 0.0, 1.0];
        let through = |m: &Turn, x: f32, y: f32| {
            let at = |k: usize| m[k] * x + m[4 + k] * y + m[12 + k];
            (at(0) / at(3), at(1) / at(3))
        };
        // The page's centre, and the thing's, 120 to its right and 40 above it.
        let thing = turned_about(turn, (-120.0, 40.0));
        for (x, y) in [(0.0, 0.0), (15.0, -8.0), (-15.0, 8.0)] {
            let on_page = through(&turn, x + 120.0, y - 40.0);
            let alone = through(&thing, x, y);
            assert!((alone.0 + 120.0 - on_page.0).abs() < 0.01 && (alone.1 - 40.0 - on_page.1).abs() < 0.01, "{alone:?} {on_page:?}");
        }
    }

}
