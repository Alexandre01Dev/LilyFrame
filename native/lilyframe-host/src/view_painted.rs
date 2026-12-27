//! The pictures a box was drawn with, kept from a frame to the next: while nothing they come from changed (the box's
//! images, its size, where it is on the page's pixels), they are drawn again where the box is now. Before, each frame
//! looked every icon of the page up again by its address (an inline svg's is its whole markup), measured it, and wrote
//! the name of its raster: half of the time of a frame of Discord's.

use super::*;
use crate::page::Image;

/// The frames a picture not drawn is remembered for.
const KEPT_FRAMES: u64 = 240;
/// How many rectangles a picture kept has at most (one tiled finely is drawn anew).
const MOST_KEPT_TILES: usize = 64;
/// How many looks of a box are kept: a gradient's dither has a period of eight pixels, so has a box that moves along an
/// axis.
const MOST_LOOKS: usize = 8;

/// What a box's pictures are placed by, but where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PaintedAt {
    size: (f32, f32),
    /// Its padding box and its content box, from its corner.
    boxes: [Rect; 2],
    radius: f32,
    scale: f32,
    parent: Option<f64>,
    /// What the transformations around it make of a length (`laid_out_size`).
    unit: (f32, f32),
    /// Whether a matrix is on them, and whether it does more than move them.
    turned: [bool; 2],
}

/// Along an axis, how many pixels of a gradient's picture are dithered, and from where in the dither's table
/// (`gradient::dither_phase`).
pub(super) type Phase = (i32, (i32, i32, i32));

/// What a gradient's picture owes to its place: its corner, and its dither across and down (None: it does not depend on it).
#[derive(Clone, Copy)]
pub(super) struct Dither {
    pub at: (f32, f32),
    pub across: Option<Phase>,
    pub down: Option<Phase>,
}

impl Dither {
    /// Whether the picture moved to `x`, `y` is dithered the same.
    fn holds(&self, x: f32, y: f32, placement: &Placement, density: f32) -> bool {
        let same = |phase: Option<Phase>, at: f32, tile: i32| {
            phase.is_none_or(|(length, was)| lilyframe_compiler::gradient::dither_phase(round(at * density) as i32, length, tile) == was)
        };
        same(self.across, x + placement.x, placement.tile_width) && same(self.down, y + placement.y, placement.tile_height)
    }
}

/// One picture as it was drawn.
pub(super) struct DrawnPicture {
    pub clip: Rect,
    /// The box whose round corners cut it, and their radius: none for a picture that fills its box, its own corners round.
    pub cut: Option<(Rect, f32)>,
    pub texture: u32,
    /// What the host tells whether it still has that texture by (`Host::image_stays`).
    pub stays: u64,
    pub alpha: u32,
    /// The dithered band's thickness and direction (0: none), and whether it is placed on the page's tiles.
    pub band: i32,
    pub band_vertical: bool,
    pub placed: bool,
    pub dither: Option<Dither>,
    /// Whether an edge of it fell half way between two pixels (`halves`): which of them it is snapped to is not known
    /// once it moved, so it is then drawn anew.
    pub halves: bool,
    pub tiles: Vec<Rect>,
}

/// The pictures of a box, drawn together.
struct Painted {
    images: Vec<Image>,
    /// How many of them, from the first, are its backgrounds.
    backgrounds: usize,
    at: PaintedAt,
    /// As they were drawn in each of the last places that made them other pictures, the latest last.
    looks: Vec<Look>,
    web: u64,
    frame: u64,
}

struct Look {
    corner: (f32, f32),
    pictures: Vec<DrawnPicture>,
}

/// The pictures kept, by their box's node.
#[derive(Default)]
pub(super) struct PaintedPictures(HashMap<usize, Painted>);

/// What a box is drawn with now, for its pictures to be kept under (`View::painted_place`).
pub(super) struct PaintedPlace {
    at: PaintedAt,
    corner: (f32, f32),
}

fn same_layer(a: &Image, b: &Image) -> bool {
    a.is_background == b.is_background
        && a.alpha == b.alpha
        && a.origin == b.origin
        && a.size == b.size
        && a.position == b.position
        && a.repeat == b.repeat
        && a.address == b.address
}

impl PaintedPictures {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The textures they are drawn with, each with what tells whether the host still has it.
    pub fn textures(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        self.0.values().flat_map(|p| p.looks.iter().flat_map(|l| l.pictures.iter().map(|one| (one.texture, one.stays))))
    }

    /// The nodes moved (`place`: where each is now, None for one that went).
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        if !self.0.is_empty() {
            self.0 = self.0.drain().filter_map(|(n, p)| place(n).map(|to| (to, p))).collect();
        }
    }

    /// Those no frame drew lately let go, now and then.
    pub fn begin_frame(&mut self, frame: u64) {
        if frame % KEPT_FRAMES == 0 {
            self.0.retain(|_, p| p.frame + KEPT_FRAMES >= frame);
        }
    }
}

impl Painted {
    /// Whether they are the pictures `node` has now, its backgrounds too when `backgrounds`.
    fn are_of(&self, node: &crate::page::Node, backgrounds: bool) -> bool {
        let (under, over) = self.images.split_at(self.backgrounds);
        if !match (node.image.as_deref(), over) {
            (None, []) => true,
            (Some(image), [kept]) => image == kept,
            _ => false,
        } {
            return false;
        }
        // (Kept the lowest first; a node's name the top one, then those under it.)
        let mut layer = node.background.as_deref().filter(|_| backgrounds);
        for kept in under.iter().rev() {
            let Some(now) = layer else { return false };
            if !same_layer(kept, now) {
                return false;
            }
            layer = now.under.as_deref();
        }
        layer.is_none()
    }
}

impl View {
    /// What `n`'s pictures in the border box `border` are placed by.
    pub(super) fn painted_place(&self, list: &DrawList, n: usize, border: Rect, radius: f32, scale: f32) -> PaintedPlace {
        let parent = self.page.nodes[n].parent.unwrap_or(n);
        let width = self.doc.box_of(parent).map(|b| b.width);
        let zero = Rect::new(0.0, 0.0, border.w, border.h);
        let of = |padding: bool| paint::inset(zero, &self.page.nodes[n].style, width.unwrap_or(f64::from(border.w)), padding);
        PaintedPlace {
            at: PaintedAt {
                size: (border.w, border.h),
                boxes: [of(false), of(true)],
                radius,
                scale,
                parent: width,
                unit: self.laid_out_size(n, 4096.0, 4096.0),
                turned: [list.has_matrix(), list.is_turned()],
            },
            corner: (border.x, border.y),
        }
    }

    /// Draws `n`'s pictures as they were drawn last, moved with it: false when they are to be drawn anew.
    pub(super) fn paint_again(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, place: &PaintedPlace, backgrounds: bool, placement: Placement) -> bool {
        let Some(kept) = self.painted.0.get_mut(&n) else { return false };
        let density = place.at.scale.max(1.0);
        if kept.at != place.at || kept.web != crate::images::web_images_changed() || !kept.are_of(&self.page.nodes[n], backgrounds) {
            self.painted.0.remove(&n);
            return false;
        }
        // (An edge on the screen's pixels stays on them, whatever the sum loses.)
        let moved = |v: f32, d: f32| {
            let at = (v + d) * density;
            if d != 0.0 && (at - round(at)).abs() < 0.01 { round(at) / density } else { v + d }
        };
        let by = |look: &Look| (place.corner.0 - look.corner.0, place.corner.1 - look.corner.1);
        let Some(at) = kept.looks.iter().rposition(|look| {
            let (dx, dy) = by(look);
            // (Moved by whole pixels of the screen: their edges fall where they would.)
            let halves = look.pictures.iter().any(|p| p.halves);
            let whole = |d: f32| d == 0.0 || !halves && (d * density - round(d * density)).abs() < 0.001;
            whole(dx) && whole(dy) && look.pictures.iter().all(|p| p.dither.is_none_or(|d| d.holds(moved(d.at.0, dx), moved(d.at.1, dy), &placement, density)))
        }) else {
            return false;
        };
        if !kept.looks[at].pictures.iter().all(|p| host.image_again(p.texture, p.stays)) {
            kept.looks.remove(at);
            return false;
        }
        kept.frame = self.frames;
        kept.looks[at..].rotate_left(1);
        let look = &kept.looks[kept.looks.len() - 1];
        let (dx, dy) = by(look);
        for p in &look.pictures {
            let clip = Rect::new(moved(p.clip.x, dx), moved(p.clip.y, dy), p.clip.w, p.clip.h);
            let layered = p.cut.map(|(area, r)| push_cut(list, Rect::new(moved(area.x, dx), moved(area.y, dy), area.w, area.h), r, place.at.scale));
            list.push_clip(clip);
            for t in &p.tiles {
                let tile = Rect::new(moved(t.x, dx), moved(t.y, dy), t.w, t.h);
                draw_tile(list, p, tile, clip, placement, density);
            }
            list.pop_clip();
            if let Some(layered) = layered {
                list.pop_rounded_clip(layered);
            }
        }
        true
    }

    /// Keeps what `n`'s pictures were just drawn as; `pictures` None when one of them may be drawn otherwise next time.
    pub(super) fn keep_painted(&mut self, n: usize, images: Vec<Image>, place: PaintedPlace, pictures: Option<Vec<DrawnPicture>>) {
        let Some(pictures) = pictures else {
            self.painted.0.remove(&n);
            return;
        };
        let backgrounds = images.len() - usize::from(self.page.nodes[n].image.is_some());
        let web = crate::images::web_images_changed();
        let look = Look { corner: place.corner, pictures };
        // The same pictures in another place, where a gradient is dithered otherwise: that look too.
        if look.pictures.iter().any(|p| p.dither.is_some())
            && let Some(kept) = self.painted.0.get_mut(&n)
            && kept.at == place.at
            && kept.web == web
            && kept.backgrounds == backgrounds
            && kept.images.len() == images.len()
            && kept.images.iter().zip(&images).all(|(a, b)| same_layer(a, b))
        {
            if kept.looks.len() >= MOST_LOOKS {
                kept.looks.remove(0);
            }
            kept.looks.push(look);
            kept.frame = self.frames;
            return;
        }
        self.painted.0.insert(n, Painted { images, backgrounds, at: place.at, looks: vec![look], web, frame: self.frames });
    }
}

/// Clips what follows to a picture's box and its corners: whether they are round (`pop_rounded_clip`).
pub(super) fn push_cut(list: &mut DrawList, area: Rect, radius: f32, scale: f32) -> bool {
    let at = if list.has_matrix() { area } else { snap(area, scale) };
    list.push_rounded_clip(at, [radius; 4], scale)
}

/// A picture's rectangle: the whole of its texture, or a dithered gradient's bands; turned, what of it is in `clip`, a
/// clip being upright on screen.
pub(super) fn draw_tile(list: &mut DrawList, p: &DrawnPicture, tile: Rect, clip: Rect, placement: Placement, density: f32) {
    if p.band == 0 && list.is_turned() {
        let seen = tile.intersect(&clip);
        if !seen.is_empty() {
            let uv = Rect::new((seen.x - tile.x) / tile.w, (seen.y - tile.y) / tile.h, seen.w / tile.w, seen.h / tile.h);
            list.image(p.texture, seen, uv, 0xFFFF_FF00 | p.alpha);
        }
        return;
    }
    if p.band > 0 {
        add_band(list, p.texture, tile, p.band, p.band_vertical, p.placed.then_some(placement), density, 0xFFFF_FF00 | p.alpha);
    } else {
        list.image(p.texture, tile, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FF00 | p.alpha);
    }
}

/// Whether one of these places falls half way between two of the screen's pixels.
pub(super) fn halves(places: [f32; 4], density: f32) -> bool {
    places.iter().any(|v| ((v * density).rem_euclid(1.0) - 0.5).abs() < 0.01)
}

/// Whether a picture drawn as `tiles` rectangles is kept.
pub(super) fn kept_tiles(tiles: usize) -> bool {
    tiles <= MOST_KEPT_TILES
}
