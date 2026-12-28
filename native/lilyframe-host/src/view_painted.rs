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

/// A mask's layers as they were read, and each one's picture as it was drawn last: read anew at each frame, they took a
/// quarter of a frame of animejs.com's, two of whose five thousand items moved.
struct PaintedMask {
    /// What they come from.
    mask: Image,
    boxes: Vec<[u8; 3]>,
    layers: MaskLayers,
    drawn: Vec<Option<(PaintedAt, u64, Look)>>,
    frame: u64,
}

/// A mask's pictures, the top one first, and how each is put with those under it.
#[derive(Clone)]
pub(super) struct MaskLayers {
    pub images: std::rc::Rc<[Image]>,
    pub layers: std::rc::Rc<[crate::mask::Layer]>,
}

/// The pictures kept, by their box's node, and its masks'.
#[derive(Default)]
pub(super) struct PaintedPictures(HashMap<usize, Painted>, HashMap<usize, PaintedMask>);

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
        self.1.clear();
    }

    /// The textures they are drawn with, each with what tells whether the host still has it.
    pub fn textures(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        let masks = self.1.values().flat_map(|m| m.drawn.iter().flatten().map(|(_, _, look)| look));
        self.0.values().flat_map(|p| &p.looks).chain(masks).flat_map(|l| l.pictures.iter().map(|one| (one.texture, one.stays)))
    }

    /// The layers of `n`'s mask, as `read` gives them when it is not the one they were kept of. (`stays`: what they are does
    /// not depend on more than the mask.)
    pub fn mask_layers(&mut self, n: usize, frame: u64, mask: &Image, boxes: &[[u8; 3]], stays: bool, read: impl FnOnce() -> MaskLayers) -> MaskLayers {
        if let Some(kept) = self.1.get_mut(&n) {
            if stays && kept.boxes == boxes && kept.mask == *mask {
                kept.frame = frame;
                return kept.layers.clone();
            }
            self.1.remove(&n);
        }
        let layers = read();
        if stays {
            let drawn = layers.images.iter().map(|_| None).collect();
            self.1.insert(n, PaintedMask { mask: mask.clone(), boxes: boxes.to_vec(), layers: layers.clone(), drawn, frame });
        }
        layers
    }

    /// The nodes moved (`place`: where each is now, None for one that went).
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        if !self.0.is_empty() {
            self.0 = self.0.drain().filter_map(|(n, p)| place(n).map(|to| (to, p))).collect();
        }
        if !self.1.is_empty() {
            self.1 = self.1.drain().filter_map(|(n, m)| place(n).map(|to| (to, m))).collect();
        }
    }

    /// Those no frame drew lately let go, now and then.
    pub fn begin_frame(&mut self, frame: u64) {
        if frame % KEPT_FRAMES == 0 {
            self.0.retain(|_, p| p.frame + KEPT_FRAMES >= frame);
            self.1.retain(|_, m| m.frame + KEPT_FRAMES >= frame);
        }
    }
}

impl Look {
    /// How far a box whose corner is `corner` now moved since, when its pictures are the same there: by whole pixels of the
    /// screen (their edges fall where they would), and dithered the same.
    fn moved_to(&self, corner: (f32, f32), placement: &Placement, density: f32) -> Option<(f32, f32)> {
        let (dx, dy) = (corner.0 - self.corner.0, corner.1 - self.corner.1);
        let halves = self.pictures.iter().any(|p| p.halves);
        let whole = |d: f32| d == 0.0 || !halves && (d * density - round(d * density)).abs() < 0.001;
        let dithered = |d: Dither| d.holds(moved(d.at.0, dx, density), moved(d.at.1, dy, density), placement, density);
        (whole(dx) && whole(dy) && self.pictures.iter().all(|p| p.dither.is_none_or(dithered))).then_some((dx, dy))
    }

    fn draw(&self, list: &mut DrawList, (dx, dy): (f32, f32), scale: f32, placement: Placement, density: f32) {
        let moved = |r: Rect| Rect::new(moved(r.x, dx, density), moved(r.y, dy, density), r.w, r.h);
        for p in &self.pictures {
            let clip = moved(p.clip);
            let layered = p.cut.map(|(area, r)| push_cut(list, moved(area), r, scale));
            list.push_clip(clip);
            for t in &p.tiles {
                draw_tile(list, p, moved(*t), clip, placement, density);
            }
            list.pop_clip();
            if let Some(layered) = layered {
                list.pop_rounded_clip(layered);
            }
        }
    }
}

/// An edge at `v` moved by `d`: one on the screen's pixels stays on them, whatever the sum loses.
fn moved(v: f32, d: f32, density: f32) -> f32 {
    let at = (v + d) * density;
    if d != 0.0 && (at - round(at)).abs() < 0.01 { round(at) / density } else { v + d }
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
        let found = kept.looks.iter().enumerate().rev().find_map(|(at, look)| look.moved_to(place.corner, &placement, density).map(|by| (at, by)));
        let Some((at, by)) = found else { return false };
        if !kept.looks[at].pictures.iter().all(|p| host.image_again(p.texture, p.stays)) {
            kept.looks.remove(at);
            return false;
        }
        kept.frame = self.frames;
        kept.looks[at..].rotate_left(1);
        kept.looks[kept.looks.len() - 1].draw(list, by, place.at.scale, placement, density);
        true
    }

    /// The picture of the layer `i` of `n`'s mask (`PaintedPictures::mask_layers`) in the border box `border`: as it was
    /// drawn last, moved with the box, when nothing it comes from changed.
    pub(super) fn paint_mask_layer(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, i: usize, images: &[Image], border: Rect, scale: f32) {
        let nowhere = Placement { x: 0.0, y: 0.0, tile_width: 0, tile_height: 0 };
        let density = scale.max(1.0);
        let web = crate::images::web_images_changed();
        let keeps = !crate::images::trace_images() && self.painted.1.contains_key(&n);
        let place = keeps.then(|| self.painted_place(list, n, border, 0.0, scale));
        if let Some(place) = &place
            && let Some((at, was, look)) = self.painted.1.get(&n).and_then(|m| m.drawn.get(i)?.as_ref())
            && *at == place.at
            && *was == web
            && let Some(by) = look.moved_to(place.corner, &nowhere, density)
            && look.pictures.iter().all(|p| host.image_again(p.texture, p.stays))
        {
            look.draw(list, by, scale, nowhere, density);
            return;
        }
        let pictures = self.paint_image_list(host, list, n, std::slice::from_ref(&images[i]), border, 0.0, scale, true, None, None);
        if let Some(place) = place
            && let Some(kept) = self.painted.1.get_mut(&n).and_then(|m| m.drawn.get_mut(i))
        {
            *kept = pictures.map(|pictures| (place.at, web, Look { corner: place.corner, pictures }));
        }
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
