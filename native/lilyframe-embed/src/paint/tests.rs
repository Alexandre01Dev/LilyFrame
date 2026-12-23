//! Checks of the whole painter: formulas against values worked by hand, then lists drawn at random, a part at a time, on
//! several threads, and hostile ones.

use super::filters::blurred;
use super::layers::blend;
use super::pixel::{Area, Picture, Scratch, meet, moved};
use super::*;
use lilyframe_host::draw::{ClipRound, ColorMatrix, FilterOp, FilterOpKind, Item, ItemKind, NodeFilter, Rect, Shape};

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0x0000_00FF;
/// Opaque white and black as the picture has them.
const LIT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0xFF00_0000;

fn item(kind: ItemKind, rect: [f32; 4], rgba: u32) -> Item {
    let rect = Rect::new(rect[0], rect[1], rect[2], rect[3]);
    let uv = Rect::new(0.0, 0.0, 1.0, 1.0);
    Item { kind, rgba, rect, uv, radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture: 0, clip: -1, matrix: 0 }
}

fn rect(at: [f32; 4], rgba: u32) -> Item {
    item(ItemKind::Rect, at, rgba)
}

fn textured(kind: ItemKind, at: [f32; 4], rgba: u32, texture: u32) -> Item {
    Item { texture, ..item(kind, at, rgba) }
}

/// A layer's beginning, its filter by number (0 none).
fn begin(alpha: f32, filter: u32, isolated: bool, blend: u8) -> Item {
    let mut begin = Item { thickness: alpha, texture: filter, radius: f32::from(u8::from(isolated)), ..rect([0.0; 4], 0) };
    begin.uv.x = f32::from(blend);
    Item { kind: ItemKind::LayerBegin, ..begin }
}

fn end() -> Item {
    item(ItemKind::LayerEnd, [0.0; 4], 0)
}

fn list(items: Vec<Item>) -> DrawList {
    let mut page = DrawList::default();
    page.items = items;
    page
}

fn painted(list: &DrawList, textures: &Textures, size: (u32, u32), clear: u32) -> Painter {
    let mut painter = Painter::new();
    painter.draw(list, textures, size, 1.0, clear);
    painter
}

fn at(painter: &Painter, x: u32, y: u32) -> u32 {
    painter.pixels()[(y * painter.size().0 + x) as usize]
}

/// Checks a pixel, each channel within `off` levels.
#[track_caller]
fn near(got: u32, wanted: u32, off: i32) {
    let far = (0..4).map(|k| ((got >> (8 * k) & 255) as i32 - (wanted >> (8 * k) & 255) as i32).abs()).max();
    assert!(far <= Some(off), "{got:08X} for {wanted:08X}");
}

#[test]
fn a_rectangle_covers_its_edges_pixels_by_their_share() {
    // From 1.25 to 3.5: a pixel's middle is in from 1.5 on and up to 3.5 left out.
    let page = painted(&list(vec![rect([1.25, 0.0, 2.25, 1.0], WHITE)]), &Textures::default(), (5, 1), DARK);
    assert_eq!(page.pixels(), [DARK, 0xFFBF_BFBF, LIT, DARK, DARK]);
    // Over nothing, a translucent red: premultiplied (0x80 / 255 * 255 = 128).
    let page = painted(&list(vec![rect([0.0, 0.0, 2.0, 1.0], 0xFF00_0080)]), &Textures::default(), (3, 1), 0);
    assert_eq!(page.pixels(), [0x8080_0000, 0x8080_0000, 0]);
}

#[test]
fn a_round_corner_and_a_ring() {
    let round = Item { radius: 4.0, bottom_radius: 0.0, ..rect([0.0, 0.0, 12.0, 12.0], WHITE) };
    let page = painted(&list(vec![round]), &Textures::default(), (12, 12), DARK);
    // 3.5 * sqrt 2 - 4 = 0.95 outside; 2.5 * sqrt 2 - 4 = -0.4645, 0.9645 covered.
    assert_eq!(at(&page, 0, 0), DARK);
    assert_eq!(at(&page, 1, 1), 0xFFF6_F6F6);
    assert_eq!((at(&page, 6, 0), at(&page, 0, 11), at(&page, 6, 6)), (LIT, LIT, LIT));

    let ring = Item { thickness: 2.0, ..item(ItemKind::Ring, [1.0, 1.0, 10.0, 10.0], WHITE) };
    let page = painted(&list(vec![ring]), &Textures::default(), (12, 12), DARK);
    let row: Vec<bool> = (0..12).map(|x| at(&page, x, 5) == LIT).collect();
    assert_eq!(row, [false, true, true, false, false, false, false, false, false, true, true, false]);
    assert_eq!((at(&page, 2, 2), at(&page, 3, 3)), (LIT, DARK));
}

#[test]
fn a_borders_corner_goes_to_the_nearer_side() {
    // A top border 4 wide and a left one 2: the corner is cut from (0, 0) to (2, 4).
    let mut page = list(Vec::new());
    page.shapes.push(Shape { widths: [4.0, 0.0, 0.0, 2.0], ..Shape::default() });
    let side = |bits: f32, rgba: u32| Item { thickness: bits, ..textured(ItemKind::Shape, [0.0, 0.0, 10.0, 10.0], rgba, 1) };
    page.items = vec![side(1.0, 0xFF00_00FF), side(8.0, 0x0000_FFFF)];
    let page = painted(&page, &Textures::default(), (10, 10), DARK);
    let (top, left) = (0xFFFF_0000, 0xFF00_00FF);
    assert_eq!([at(&page, 1, 0), at(&page, 1, 1), at(&page, 1, 2), at(&page, 1, 3)], [top, top, top, left]);
    assert_eq!([at(&page, 0, 0), at(&page, 0, 1), at(&page, 5, 3), at(&page, 5, 4)], [top, left, top, DARK]);
}

#[test]
fn dashes_and_dots_follow_the_line() {
    let mut page = list(Vec::new());
    page.shapes.push(Shape { widths: [4.0, 0.0, 0.0, 0.0], ..Shape::default() });
    // The top's line dashed: 8 on, about 4 off, from the left.
    let dashed = Item { thickness: 16.0, ..textured(ItemKind::Shape, [0.0, 0.0, 60.0, 20.0], WHITE, 1) };
    page.items = vec![dashed];
    let drawn = painted(&page, &Textures::default(), (60, 20), DARK);
    assert_eq!((at(&drawn, 2, 1), at(&drawn, 6, 1), at(&drawn, 9, 1), at(&drawn, 5, 4)), (LIT, LIT, DARK, DARK));
    // Dotted: round dots 4 wide, their middles on the line.
    page.items[0].thickness = 32.0;
    let drawn = painted(&page, &Textures::default(), (60, 20), DARK);
    let row: Vec<u32> = (0..60).map(|x| at(&drawn, x, 1) & 255).collect();
    assert!(row.contains(&255) && row.contains(&0), "{row:?}");
}

#[test]
fn blend_modes_give_the_standards_values() {
    // Opaque grey levels under and over: 0.25 * 255 = 63.75 is not a level, so 51 (0.2), 102 (0.4), 204 (0.8).
    let grey = |v: u32| 0xFF00_0000 | (v * 0x01_0101);
    let of = |mode: u8, under: u32, over: u32| blend(grey(under), grey(over), 1.0, mode) & 255;
    let hand = [
        // Mode; 0.8 on 0.4; 0.4 on 0.8; 0.2 on 0.2.
        (0, 204, 102, 51),
        (1, 82, 82, 10),
        (2, 224, 224, 92),
        (3, 163, 194, 20),
        (4, 102, 102, 51),
        (5, 204, 204, 51),
        (6, 255, 255, 64),
        (7, 64, 128, 0),
        (8, 194, 163, 20),
        (9, 138, 196, 27),
        (10, 102, 102, 0),
        (11, 143, 143, 82),
        // Greys have no hue nor saturation: what they give is a luminosity.
        (12, 102, 204, 51),
        (13, 102, 204, 51),
        (14, 102, 204, 51),
        (15, 204, 102, 51),
    ];
    for (mode, a, b, c) in hand {
        let got = [of(mode, 102, 204), of(mode, 204, 102), of(mode, 51, 51)];
        for (got, wanted) in got.into_iter().zip([a, b, c]) {
            assert!(got.abs_diff(wanted) <= 1, "mode {mode}: {got} for {wanted}");
        }
    }
    // Red's hue on grey 0.4 takes grey's saturation: grey. Red's colour on it keeps 0.4's luminosity: 0.3 + 0.143 each
    // more, less what passes 1: 0.4 + 0.6 * 0.6 / 0.7 ... : red 0.4 + (1.1 - 0.4) * 0.6 / 0.7 = 1, others 0.4 - 0.3 * 0.857.
    assert_eq!(blend(grey(102), 0xFFFF_0000, 1.0, 12), grey(102));
    near(blend(grey(102), 0xFFFF_0000, 1.0, 14), 0xFFFF_2424, 1);
    // Half a layer: halfway from what is under it to the blend. Over nothing: the layer itself.
    near(blend(grey(204), grey(102), 0.5, 1), grey(143), 1);
    for mode in 0..16 {
        near(blend(0, 0xFF20_40C0, 1.0, mode), 0xFF20_40C0, 1);
        near(blend(0x8010_2030, 0, 1.0, mode), 0x8010_2030, 0);
    }
}

#[test]
fn a_blend_layer_on_a_page() {
    let items =
        vec![rect([0.0, 0.0, 4.0, 1.0], 0xFF80_00FF), begin(1.0, 0, true, 1), rect([1.0, 0.0, 1.0, 1.0], 0x80FF_FFFF), end()];
    let page = painted(&list(items), &Textures::default(), (3, 1), DARK);
    assert_eq!(page.pixels(), [0xFFFF_8000, 0xFF80_8000, 0xFFFF_8000]);
}

#[test]
fn a_group_fades_as_one() {
    let boxes = [rect([0.0, 0.0, 2.0, 1.0], WHITE), rect([1.0, 0.0, 2.0, 1.0], WHITE)];
    let page = list(vec![begin(0.5, 0, false, 0), boxes[0], boxes[1], end()]);
    let page = painted(&page, &Textures::default(), (4, 1), DARK);
    assert_eq!(page.pixels(), [0xFF80_8080, 0xFF80_8080, 0xFF80_8080, DARK]);
    // Over nothing, half white is half white.
    let page = list(vec![begin(0.5, 0, false, 0), boxes[0], boxes[1], end()]);
    assert_eq!(painted(&page, &Textures::default(), (4, 1), 0).pixels(), [0x8080_8080, 0x8080_8080, 0x8080_8080, 0]);
}

#[test]
fn a_mask_shows_by_its_alpha() {
    let mask = Item { kind: ItemKind::LayerMask, ..end() };
    let items = vec![
        begin(1.0, 0, true, 0),
        rect([0.0, 0.0, 2.0, 1.0], 0x1234_5680),
        mask,
        rect([1.0, 0.0, 3.0, 1.0], 0xFF00_00FF),
        end(),
    ];
    let page = painted(&list(items), &Textures::default(), (4, 1), 0);
    assert_eq!(page.pixels(), [0, 0x8080_0000, 0, 0]);
}

#[test]
fn colour_matrices_and_a_drop_shadow() {
    let mut page = list(vec![
        begin(1.0, 1, false, 0),
        rect([0.0, 0.0, 2.0, 1.0], 0xFF80_00FF),
        rect([1.0, 0.0, 1.0, 1.0], 0x0000_00FF),
        end(),
    ]);
    page.filters.push(NodeFilter::new([FilterOp::colors(ColorMatrix::linear(-1.0, 1.0))]));
    let inverted = painted(&page, &Textures::default(), (3, 1), 0);
    assert_eq!(inverted.pixels(), [0xFF00_7FFF, LIT, 0]);
    // A shadow with no blur, 3 to the right and 1 down, half black.
    page.filters[0] = NodeFilter::new([FilterOp::drop_shadow(3.0, 1.0, 0.0, 0x0000_0080)]);
    let shaded = painted(&page, &Textures::default(), (6, 2), LIT);
    assert_eq!(&shaded.pixels()[..6], [0xFFFF_8000, DARK, LIT, LIT, LIT, LIT]);
    assert_eq!(&shaded.pixels()[6..], [LIT, LIT, LIT, 0xFF7F_7F7F, 0xFF7F_7F7F, LIT]);
    // One blurred: at the middle of a wide box's edge, half of it, a little more just inside.
    let mut page = list(vec![begin(1.0, 1, false, 0), rect([-20.0, 0.0, 40.0, 100.0], 0xFF00_00FF), end()]);
    page.filters.push(NodeFilter::new([FilterOp::drop_shadow(30.0, 0.0, 4.0, BLACK)]));
    let shaded = painted(&page, &Textures::default(), (80, 100), 0);
    // (Half a pixel inside: 0.5 + 0.0997 / 2 of it.)
    near(at(&shaded, 49, 50), 0x8C00_0000, 1);
    near(at(&shaded, 50, 50), 0x7300_0000, 1);
    assert_eq!((at(&shaded, 10, 50), at(&shaded, 30, 50), at(&shaded, 70, 50)), (0xFFFF_0000, DARK, 0));
}

#[test]
fn a_backdrop_blurs_what_is_under_its_box_alone() {
    let behind = Item { thickness: 1.0, texture: 1, uv: Rect::default(), ..item(ItemKind::Backdrop, [10.0, 0.0, 40.0, 20.0], 0) };
    let mut page = list(vec![rect([0.0, 0.0, 10.0, 20.0], 0xFF00_00FF), rect([30.0, 0.0, 30.0, 20.0], WHITE), behind]);
    page.filters.push(NodeFilter::new([FilterOp::blur(3.0)]));
    let page = painted(&page, &Textures::default(), (60, 20), DARK);
    // Red is beside the box: none of it comes in. Black and white meet at 30, half each; past the box, sharp.
    assert_eq!((at(&page, 9, 10), at(&page, 10, 10), at(&page, 15, 10)), (0xFFFF_0000, DARK, DARK));
    near(at(&page, 29, 10), 0xFF6E_6E6E, 2);
    near(at(&page, 30, 10), 0xFF91_9191, 2);
    assert_eq!((at(&page, 45, 0), at(&page, 49, 19), at(&page, 55, 0)), (LIT, LIT, LIT));
}

#[test]
fn a_filtered_layer_sees_all_that_is_under_it() {
    // Its first thing, a backdrop that only inverts, sees the page; its filter then moves the whole down ten pixels, past
    // what a band of the page or a part drawn again holds.
    let invert = Item { thickness: 1.0, texture: 2, uv: Rect::default(), ..item(ItemKind::Backdrop, [0.0, 0.0, 40.0, 64.0], 0) };
    let mut page = list(vec![rect([0.0, 0.0, 40.0, 128.0], 0xFF00_00FF), begin(1.0, 1, false, 0), invert, end()]);
    page.filters.push(NodeFilter::new([FilterOp::text_shadow(0.0, 10.0, 0.0, BLACK)]));
    page.filters.push(NodeFilter::new([FilterOp::colors(ColorMatrix::linear(-1.0, 1.0))]));
    page.filters[0].ops[0].kind = FilterOpKind::Depth;
    page.filters[0].ops[0].rgba = WHITE;
    let textures = Textures::default();
    let mut follower = painted(&page, &textures, (40, 128), 0);
    assert_eq!([30, 70, 80].map(|y| at(&follower, 5, y)), [0xFF00_FFFF, 0xFF00_FFFF, 0xFFFF_0000]);
    let mut banded = Painter::new();
    (banded.threads, banded.alone) = (4, 0);
    banded.draw(&page, &textures, (40, 128), 1.0, 0);
    assert!(banded.pixels() == follower.pixels());
    // What is under its lower edge changes: so does what it shows below it, in other tiles.
    page.items.insert(1, rect([0.0, 60.0, 40.0, 4.0], 0x0000_FFFF));
    follower.draw(&page, &textures, (40, 128), 1.0, 0);
    assert_eq!([50, 62, 70].map(|y| at(&follower, 5, y)), [0xFF00_FFFF, 0xFFFF_FF00, 0xFFFF_FF00]);
}

#[test]
fn glyphs_go_through_their_table() {
    let mut textures = Textures::default();
    let px = vec![0, 64, 128, 255];
    let smooth = textures.add(Texture::Gray { w: 4, h: 1, px: px.clone() });
    let plain = textures.add(Texture::Plain { w: 4, h: 1, px });
    let lcd = textures.add(Texture::Lcd { w: 1, h: 1, px: vec![255, 0, 128] });
    let page = |n| list(vec![textured(ItemKind::Glyph, [0.0, 0.0, 4.0, 1.0], BLACK, n)]);
    let table = tables::of_text(BLACK);
    let wanted: Vec<u32> = [0, 64, 128, 255].map(|c: usize| u32::from(table[c]) << 24).into();
    assert_eq!(painted(&page(smooth), &textures, (4, 1), 0).pixels(), wanted);
    assert_eq!(painted(&page(plain), &textures, (4, 1), 0).pixels(), [0, 64 << 24, 128 << 24, DARK]);
    // Each channel at its own coverage: red gone, green left, blue by its table's share.
    let one = list(vec![textured(ItemKind::Glyph, [0.0, 0.0, 1.0, 1.0], BLACK, lcd)]);
    let got = at(&painted(&one, &textures, (1, 1), LIT), 0, 0);
    assert_eq!(got & 0xFFFF_FF00, 0xFF00_FF00);
    assert!((1..255).contains(&(got & 255)));
}

#[test]
fn images_at_their_size_and_drawn_larger() {
    let mut textures = Textures::default();
    let px = vec![255, 0, 0, 255, 0, 0, 255, 128];
    let two = textures.add(Texture::Rgba { w: 2, h: 1, px });
    let own = list(vec![textured(ItemKind::Image, [1.0, 0.0, 2.0, 1.0], WHITE, two)]);
    assert_eq!(painted(&own, &textures, (4, 1), 0).pixels(), [0, 0xFFFF_0000, 0x8000_0080, 0]);
    // Twice as wide: middles at -0.25, 0.25, 0.75 and 1.25 texels; colours are mixed straight, then premultiplied.
    let wide = list(vec![textured(ItemKind::Image, [0.0, 0.0, 4.0, 1.0], WHITE, two)]);
    let page = painted(&wide, &textures, (4, 1), DARK);
    // At a quarter: alpha 223.25 / 255, red 191.25 and blue 63.75 times it.
    let wanted = [0xFFFF_0000, 0xFFA7_0038, 0xFF28_0079, 0xFF00_0080];
    page.pixels().iter().zip(wanted).for_each(|(&got, wanted)| near(got, wanted, 1));
}

#[test]
fn a_quarter_turn_is_the_box_turned() {
    let mut textures = Textures::default();
    let px = (0..24).map(|i| if i % 4 == 3 { 255 } else { (i * 10) as u8 }).collect();
    let picture = textures.add(Texture::Rgba { w: 3, h: 2, px });
    // x' = 8 - y, y' = x.
    let mut turned = list(vec![
        Item { matrix: 1, ..rect([1.0, 2.0, 5.0, 3.0], WHITE) },
        Item { matrix: 1, ..textured(ItemKind::Image, [2.0, 3.0, 3.0, 2.0], WHITE, picture) },
    ]);
    turned.matrices.push([0.0, 1.0, -1.0, 0.0, 8.0, 0.0]);
    let page = painted(&turned, &textures, (8, 8), DARK);
    for (x, y) in (0..8).flat_map(|y| (0..8).map(move |x| (x, y))) {
        let inside = (3..6).contains(&x) && (1..6).contains(&y);
        let picture = (3..5).contains(&x) && (2..5).contains(&y);
        if !picture {
            assert_eq!(at(&page, x, y), if inside { LIT } else { DARK }, "{x} {y}");
        }
    }
    // The picture's top left goes to the right: its edges fade over half a pixel each side, a pixel's middle is whole.
    near(at(&page, 4, 2), 0xFF00_0A14, 1);
    near(at(&page, 3, 4), 0xFFC8_D2DC, 1);
}

#[test]
fn rounded_clips_cut_and_scissors_follow_the_scale() {
    let mut page = list(vec![Item { clip: 0, ..rect([0.0, 0.0, 20.0, 20.0], WHITE) }]);
    page.clips.push(Rect::new(1.0, 1.0, 8.0, 8.0));
    page.clip_rounds.push(ClipRound { rect: Rect::new(1.0, 1.0, 8.0, 8.0), radii: [4.0, 0.0, 0.0, 0.0] });
    let mut painter = Painter::new();
    let all = painter.draw(&page, &Textures::default(), (24, 24), 2.0, DARK);
    assert_eq!(all, [[0, 0, 24, 24]]);
    assert_eq!((at(&painter, 2, 2), at(&painter, 10, 10), at(&painter, 17, 17)), (DARK, LIT, LIT));
    assert_eq!((at(&painter, 1, 10), at(&painter, 18, 10), at(&painter, 17, 2)), (DARK, DARK, LIT));
    // 2.5 sqrt 2 * ... : at (4.5, 4.5) from the box's corner (2, 2), 5.5 * sqrt 2 - 8 = -0.22: 0.72 of it.
    near(at(&painter, 4, 4), 0xFFB8_B8B8, 1);
}

#[test]
fn a_list_drawn_again_changes_nothing() {
    let items = vec![rect([0.0, 0.0, 100.0, 100.0], WHITE), rect([10.0, 10.0, 10.0, 10.0], BLACK)];
    let (mut page, textures) = (list(items), Textures::default());
    let mut painter = Painter::new();
    assert_eq!(painter.draw(&page, &textures, (100, 100), 1.0, 0), [[0, 0, 100, 100]]);
    assert!(painter.draw(&page, &textures, (100, 100), 1.0, 0).is_empty());
    page.items[1].rect.x = 12.0;
    let changed = painter.draw(&page, &textures, (100, 100), 1.0, 0);
    assert!(!changed.is_empty() && changed.iter().map(|r| r[2] * r[3]).sum::<u32>() <= 32 * 32, "{changed:?}");
    assert_eq!(painter.draw(&page, &textures, (100, 100), 1.0, LIT), [[0, 0, 100, 100]]);
    painter.forget();
    assert_eq!(painter.draw(&page, &textures, (100, 100), 1.0, LIT), [[0, 0, 100, 100]]);
    assert!(painter.draw(&page, &textures, (0, 100), 1.0, LIT).is_empty());
    assert!(painter.draw(&page, &textures, (u32::MAX, u32::MAX), f32::NAN, LIT).is_empty());
    assert_eq!((painter.size(), painter.pixels().len()), ((0, 0), 0));
}

// ---- The blur against the shader's sums. ----

/// The shader's two passes, as they are written: weights exp(-i² / 2 sigma²) out to three deviations, eight bits between.
fn blurred_plainly(from: &Picture, sigma: f32, rect: Area, mirrored: bool) -> Vec<f64> {
    let radius = ((3.0 * sigma).ceil() as i32).min(384);
    let weights: Vec<f64> = (0..=radius).map(|i| (-0.5 * f64::from(i * i) / f64::from(sigma).powi(2)).exp()).collect();
    let total = weights[0] + 2.0 * weights[1..].iter().sum::<f64>();
    let (w, h) = (from.rect[2] - from.rect[0], from.rect[3] - from.rect[1]);
    let fold = |p: i32, n: i32| {
        let twice = p.rem_euclid(2 * n);
        if twice < n { twice } else { 2 * n - 1 - twice }
    };
    let sum = |at: &dyn Fn(i32) -> f64, p: i32, n: i32| {
        (-radius..=radius)
            .map(|i| {
                let q = p + i;
                let v = if mirrored {
                    at(fold(q, n))
                } else if (0..n).contains(&q) {
                    at(q)
                } else {
                    0.0
                };
                v * weights[i.unsigned_abs() as usize]
            })
            .sum::<f64>()
            / total
    };
    let alpha = |x: i32, y: i32| f64::from(from.px[(y * w + x) as usize] >> 24);
    let wide = rect[2] - rect[0];
    let across: Vec<f64> = (0..h)
        .flat_map(|y| (rect[0]..rect[2]).map(move |x| (x, y)))
        .map(|(x, y)| (sum(&|q| alpha(q, y), x - from.rect[0], w) + 0.5).floor())
        .collect();
    (rect[1]..rect[3])
        .flat_map(|y| (0..wide).map(move |x| (x, y)))
        .map(|(x, y)| sum(&|q| across[(q * wide + x) as usize], y - from.rect[1], h))
        .collect()
}

#[test]
fn blurs_are_the_shaders_within_a_level() {
    let mut dice = Dice(7);
    for (sigma, size) in
        [(0.4, 24), (1.0, 30), (3.0, 40), (7.9, 60), (8.3, 60), (13.0, 90), (20.0, 100), (45.0, 150), (140.0, 180)]
    {
        for mirrored in [false, true] {
            // Boxes with sharp edges: what a blur is hardest on.
            let mut from = Picture { rect: [3, 5, 3 + size, 5 + size * 2 / 3], px: Vec::new() };
            from.px = vec![0; pixels_in(&from.rect) as usize];
            for _ in 0..4 {
                let (x, y) = (dice.under(size as u32) as i32, dice.under(size as u32) as i32);
                let (w, h) = (dice.under(size as u32) as i32, dice.under(size as u32) as i32);
                let value = [0, 255, 255, 130][dice.under(4) as usize] * 0x0101_0101;
                for (x, y) in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
                    if x < size && y < size * 2 / 3 {
                        from.px[(y * size + x) as usize] = value;
                    }
                }
            }
            let reach = (3.0 * sigma) as i32;
            let around = moved(&from.rect, (0, 0), reach);
            let rect = if mirrored { from.rect } else { meet(&around, &[-20, -9, 100, 70]).unwrap() };
            let wanted = blurred_plainly(&from, sigma, rect, mirrored);
            let mut scratch = Scratch::default();
            let got = blurred(&from.view(), sigma, rect, mirrored, None, 1, &mut scratch);
            assert_eq!(got.rect, rect);
            let off = got.px.iter().zip(&wanted).map(|(p, w)| (f64::from(p >> 24) - w).abs()).fold(0.0, f64::max);
            // (Rounding alone: half a level. A value between the two passes a hair from the middle of two levels may go to
            // the other one: a level more for a whole column.)
            println!("sigma {sigma} mirrored {mirrored}: {off:.3} levels at most");
            assert!(off < if sigma < 8.0 { 0.51 } else { 1.75 }, "sigma {sigma}: {off} levels");
            assert!(got.px.iter().all(|p| p.to_le_bytes().iter().all(|&c| c == p.to_le_bytes()[0])));
            // A shadow's is the same alpha, in its colour; and threads change nothing.
            let cast = blurred(&from.view(), sigma, rect, mirrored, Some(0xFF00_00FF), 1, &mut scratch);
            assert!(got.px.iter().zip(&cast.px).all(|(p, c)| p & 0xFFFF_0000 == c & 0xFFFF_0000 && c & 0xFFFF == 0));
        }
    }
}

#[test]
fn a_blur_by_cells_is_near_the_gaussian() {
    // One column, mirrored: across, nothing changes. Edges at every place among a cell's pixels, one alone and two near.
    for sigma in [8.0, 11.3, 15.9, 16.3, 31.7, 32.5, 66.0, 127.0, 128.5, 200.0, 900.0] {
        let mut most = 0.0f64;
        for (from, to) in (0..33).step_by(5).flat_map(|k| [(300 + k, 900), (300 + k, 330 + 2 * k)]) {
            let px = (0..900).map(|x| if (from..to).contains(&x) { DARK } else { 0 }).collect();
            let column = Picture { rect: [0, 0, 1, 900], px };
            let wanted = blurred_plainly(&column, sigma, column.rect, true);
            let got = blurred(&column.view(), sigma, column.rect, true, None, 1, &mut Scratch::default());
            most = got.px.iter().zip(&wanted).map(|(p, w)| (f64::from(p >> 24) - w).abs()).fold(most, f64::max);
        }
        println!("sigma {sigma}: {most:.3} levels at most, rounding included");
        assert!(most < if sigma > 200.0 { 1.1 } else { 0.8 }, "sigma {sigma}: {most} levels");
    }
}

#[test]
fn a_blur_is_the_same_on_threads() {
    let mut dice = Dice(3);
    let from = Picture {
        rect: [0, 0, 400, 300],
        px: (0..400 * 300).map(|i| if i % 97 < 40 { dice.next() | 0xFF00_0000 } else { 0 }).collect(),
    };
    for sigma in [2.0, 21.0] {
        let rect = moved(&from.rect, (0, 0), 30);
        let mut scratch = Scratch::default();
        let [one, four] = [1, 4].map(|crew| blurred(&from.view(), sigma, rect, false, None, crew, &mut scratch));
        assert!(one.px == four.px);
    }
}

// ---- Lists drawn at random. ----

/// Numbers that look drawn at random, the same each time (xorshift).
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    pub fn under(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }

    fn one_in(&mut self, n: u32) -> bool {
        self.under(n) == 0
    }

    /// From `a` to `b`, by quarters or not.
    fn from(&mut self, a: f32, b: f32) -> f32 {
        let v = a + (b - a) * (self.next() as f32 / u32::MAX as f32);
        if self.one_in(2) { v.round() } else { (v * 8.0).round() / 8.0 }
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.under(from.len() as u32) as usize]
    }
}

/// Draws what lists are made of; `wild`: numbers no page should have, now and then.
struct Maker {
    dice: Dice,
    wild: bool,
    textures: Vec<u32>,
}

const SIZE: (u32, u32) = (110, 84);

impl Maker {
    fn number(&mut self, a: f32, b: f32) -> f32 {
        const WILD: [f32; 14] = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1e9,
            -1e9,
            1e38,
            -1e38,
            0.0,
            -0.0,
            1e-30,
            -5.0,
            16_777_217.0,
            1e5,
            f32::MIN_POSITIVE,
        ];
        if self.wild && self.dice.one_in(12) { self.dice.pick(&WILD) } else { self.dice.from(a, b) }
    }

    fn rect(&mut self) -> Rect {
        let most = if self.dice.one_in(4) { 100.0 } else { 40.0 };
        Rect::new(self.number(-10.0, 100.0), self.number(-10.0, 75.0), self.number(0.0, most), self.number(0.0, most))
    }

    fn color(&mut self) -> u32 {
        let c = self.dice.next();
        if self.dice.one_in(2) { c | 0xFF } else { c }
    }

    fn index(&mut self, count: usize) -> u32 {
        if self.wild && self.dice.one_in(10) {
            self.dice.pick(&[u32::MAX, 1 << 31, 9999, count as u32 + 1])
        } else {
            self.dice.under(count as u32 + 1)
        }
    }

    fn matrix(&mut self) -> [f32; 6] {
        let (x, y) = (self.number(-20.0, 60.0), self.number(-20.0, 60.0));
        match self.dice.under(5) {
            0 | 1 => [1.0, 0.0, 0.0, 1.0, x, y],
            2 => [self.number(0.3, 2.0), 0.0, 0.0, self.number(0.3, 2.0), x, y],
            3 => {
                let (s, c) = self.number(0.0, 6.0).sin_cos();
                [c, s, -s, c, x, y]
            }
            _ => [self.number(-1.5, 1.5), self.number(-1.0, 1.0), self.number(-1.0, 1.0), self.number(-1.5, 1.5), x, y],
        }
    }

    fn filter(&mut self) -> NodeFilter {
        let ops = (0..1 + self.dice.under(3)).map(|_| {
            let sigma = if self.dice.one_in(6) { self.number(5.0, 40.0) } else { self.number(0.0, 4.0) };
            let (dx, dy, rgba) = (self.number(-12.0, 12.0), self.number(-12.0, 12.0), self.color());
            match self.dice.under(8) {
                0 | 1 => FilterOp::blur(sigma),
                2 => FilterOp::drop_shadow(dx, dy, sigma, rgba),
                3 => FilterOp::text_shadow(dx, dy, sigma, rgba),
                4 => FilterOp::depth(dx, dy, self.number(0.0, 1.0), self.number(0.0, 1.0)),
                5 => FilterOp::apart(3),
                _ => {
                    FilterOp::colors(ColorMatrix(std::array::from_fn(|i| self.number(-0.5, if i % 5 == 0 { 1.5 } else { 0.5 }))))
                }
            }
        });
        let ops: Vec<FilterOp> = ops.collect();
        NodeFilter { ops }
    }

    fn shape(&mut self) -> Shape {
        let mut four = |a: f32, b: f32, often: u32| {
            if self.dice.one_in(often) { [0.0; 4] } else { std::array::from_fn(|_| self.number(a, b)) }
        };
        let (rx, ry) = (four(0.0, 14.0, 4), four(0.0, 14.0, 4));
        let mut shape = Shape { rx, ry, ..Shape::default() };
        match self.dice.under(4) {
            0 | 1 => {
                shape.widths = std::array::from_fn(|_| self.number(0.0, 7.0));
                shape.arcs = std::array::from_fn(|_| self.number(0.0, 20.0));
            }
            2 => {
                shape.cut = std::array::from_fn(|i| self.number(0.0, if i < 2 { 80.0 } else { 20.0 }));
                if self.dice.one_in(2) {
                    let count = self.textures.len();
                    (shape.image, shape.image_rect) = (self.index(count), self.rect());
                    shape.image_uv = Rect::new(0.0, 0.0, 1.0, self.number(0.2, 1.0));
                }
            }
            _ => {}
        }
        if self.dice.one_in(4) {
            shape.part = self.rect();
        }
        shape
    }

    fn item(&mut self, page: &DrawList) -> Item {
        let kind = match self.dice.under(20) {
            0..=4 => ItemKind::Rect,
            5 | 6 => ItemKind::Ring,
            7 | 8 => ItemKind::Image,
            9..=11 => ItemKind::Glyph,
            12 | 13 => ItemKind::Shape,
            14 | 15 => ItemKind::LayerBegin,
            16 | 17 => ItemKind::LayerEnd,
            18 => ItemKind::LayerMask,
            _ => ItemKind::Backdrop,
        };
        let mut item = Item { rgba: self.color(), rect: self.rect(), ..rect([0.0; 4], 0) };
        item.kind = kind;
        if self.dice.one_in(3) {
            (item.radius, item.bottom_radius) = (self.number(0.0, 20.0), self.number(0.0, 20.0));
        }
        item.thickness = self.number(0.0, 6.0);
        if self.dice.one_in(4) {
            item.clip = (self.index(page.clips.len()) as i32).wrapping_sub(1);
        }
        if self.dice.one_in(5) {
            item.matrix = self.index(page.matrices.len());
        }
        match kind {
            ItemKind::Image | ItemKind::Glyph => {
                item.texture = self.index(self.textures.len());
                item.uv = Rect::new(self.number(0.0, 0.5), self.number(0.0, 0.5), self.number(0.2, 0.5), self.number(0.2, 0.5));
                if self.dice.one_in(2) {
                    // At its own size: ten texels square.
                    (item.uv, item.rect.w, item.rect.h) = (Rect::new(0.0, 0.0, 1.0, 1.0), 10.0, 10.0);
                }
            }
            ItemKind::Shape => {
                item.texture = self.index(page.shapes.len());
                item.thickness = self.dice.pick(&[0.0, 1.0, 5.0, 15.0, 16.0, 32.0 + 3.0, 680.0]);
            }
            ItemKind::LayerBegin | ItemKind::Backdrop => {
                item.thickness = if self.dice.one_in(3) { 1.0 } else { self.number(0.0, 1.0) };
                item.texture = if self.dice.one_in(3) { 0 } else { self.index(page.filters.len()) };
                item.uv.x = if self.dice.one_in(3) { self.dice.under(17) as f32 } else { 0.0 };
                item.radius *= self.dice.under(2) as f32;
            }
            _ => {}
        }
        item
    }

    fn list(&mut self, items: u32) -> DrawList {
        let mut page = DrawList::default();
        for _ in 0..3 {
            let r = self.rect();
            page.clips.push(r);
            let radii = if self.dice.one_in(2) { std::array::from_fn(|_| self.number(0.0, 12.0)) } else { [0.0; 4] };
            page.clip_rounds.push(ClipRound { rect: r, radii });
            let m = self.matrix();
            page.matrices.push(m);
            page.filters.push(self.filter());
            page.shapes.push(self.shape());
        }
        // (The third matrix on a plane seen in depth.)
        let m = page.matrices[2].map(f64::from);
        let mut deep = || f64::from(self.number(-0.004, 0.004));
        page.tilts.push((3, [[m[0], m[2], m[4]], [m[1], m[3], m[5]], [deep(), deep(), 1.0]]));
        for _ in 0..items {
            let item = self.item(&page);
            page.items.push(item);
        }
        page
    }

    /// Puts the list in a layer without a filter, one time in three behind a mask, and in it, somewhere, a large filtered
    /// one with what it holds.
    fn wrap(&mut self, page: &mut DrawList) {
        // (Marks without their pair would end the layer early: most lists lose theirs.)
        if !self.dice.one_in(4) {
            page.items.retain(|i| !i.kind.is_layer_mark());
        }
        for _ in 0..1 + self.dice.under(2) {
            let at = self.dice.under(page.items.len() as u32 + 1) as usize;
            let (filter, wide) = (1 + self.dice.under(3), self.dice.from(100.0, 200.0));
            let content = rect([self.dice.from(-20.0, 60.0), self.dice.from(-20.0, 30.0), wide, 140.0], self.color());
            let inner = [Item { clip: self.dice.under(3) as i32 - 1, ..begin(1.0, filter, false, 0) }, content, end()];
            page.items.splice(at..at, inner);
        }
        let blend = if self.dice.one_in(3) { self.dice.under(16) as u8 } else { 0 };
        let mut outer = vec![begin(self.dice.from(0.2, 1.0), 0, true, blend)];
        if self.dice.one_in(3) {
            outer.extend([rect([10.0, 10.0, 190.0, 140.0], self.color()), Item { kind: ItemKind::LayerMask, ..end() }]);
        }
        page.items.splice(0..0, outer);
        page.items.push(end());
        page.items.push(rect([self.dice.from(0.0, 200.0), 50.0, 20.0, 20.0], self.color()));
    }

    /// One thing of the list, or a few, changed.
    fn change(&mut self, page: &mut DrawList) {
        for _ in 0..1 + self.dice.under(2) {
            let at = self.dice.under(page.items.len() as u32) as usize;
            match self.dice.under(8) {
                0 => {
                    let item = self.item(page);
                    page.items.insert(at, item);
                }
                1 if page.items.len() > 1 => {
                    page.items.remove(at);
                }
                2 => page.items[at] = self.item(page),
                3 => page.items[at].rgba = self.color(),
                4 => page.clips[self.dice.under(3) as usize] = self.rect(),
                5 => page.filters[self.dice.under(3) as usize] = self.filter(),
                _ => {
                    page.items[at].rect.x += self.dice.from(-6.0, 6.0);
                    page.items[at].rect.y += self.dice.from(-6.0, 6.0);
                }
            }
        }
    }
}

fn some_textures(dice: &mut Dice) -> (Textures, Vec<u32>) {
    let mut textures = Textures::default();
    let mut bytes = |n: usize, solid: bool| -> Vec<u8> {
        (0..n).map(|i| if solid && i % 4 == 3 { 255 } else { dice.next() as u8 }).collect()
    };
    let all = [
        Texture::Rgba { w: 10, h: 10, px: bytes(400, true) },
        Texture::Rgba { w: 10, h: 10, px: bytes(400, false) },
        Texture::Gray { w: 10, h: 10, px: bytes(100, false) },
        Texture::Plain { w: 10, h: 10, px: bytes(100, false) },
        Texture::Lcd { w: 10, h: 10, px: bytes(300, false) },
        // Sizes their pixels do not have.
        Texture::Rgba { w: 10, h: 10, px: bytes(399, false) },
        Texture::Gray { w: u32::MAX, h: u32::MAX, px: bytes(10, false) },
        Texture::Plain { w: 0, h: 3, px: Vec::new() },
    ];
    let numbers = all.map(|t| textures.add(t)).into();
    (textures, numbers)
}

/// Lists drawn, changed and drawn again: what a painter that follows them has is what one that starts anew draws.
fn follow(seed: u64, lists: u32, wild: bool, wrapped: bool) {
    let mut dice = Dice(seed);
    let (textures, numbers) = some_textures(&mut dice);
    let mut maker = Maker { dice, wild, textures: numbers };
    let mut follower = Painter::new();
    let (mut partial, mut frames, mut nested) = (0, 0, 0);
    for round in 0..lists {
        (follower.threads, follower.alone) = if round % 2 == 0 { (1, ALONE) } else { (3, 0) };
        let count = 1 + maker.dice.under(24);
        let mut page = maker.list(count);
        let scale = maker.dice.pick(&[1.0, 1.0, 1.5, 2.0, 0.8]);
        // (A larger one now and then: its filtered layers are drawn apart, by all threads, and kept.)
        let size = if wrapped || maker.dice.one_in(8) { (230, 170) } else { SIZE };
        if wrapped {
            maker.wrap(&mut page);
        }
        let clear = maker.dice.pick(&[0, LIT, 0x8040_2010]);
        for step in 0..4 {
            let parts = follower.draw(&page, &textures, size, scale, clear);
            let before = follower.pixels();
            assert!(before.iter().all(|p| [0, 8, 16].iter().all(|s| (p >> s) & 255 <= p >> 24)), "a colour above its alpha");
            assert!(parts.iter().all(|p| p[2] > 0 && p[3] > 0 && p[0] + p[2] <= size.0 && p[1] + p[3] <= size.1));
            frames += 1;
            let scene = Scene::new(&page, &textures, [0, 0, size.0 as i32, size.1 as i32], scale);
            nested += u32::from(scene.nodes.iter().any(|n| matches!(&n.what, What::Group(g) if g.heavy && !g.whole)));
            partial += u32::from(parts.iter().map(|p| p[2] * p[3]).sum::<u32>() < size.0 * size.1);
            let mut anew = Painter::new();
            (anew.threads, anew.alone) = (1 + step % 2 * 3, 0);
            anew.draw(&page, &textures, size, scale, clear);
            if let Some(at) = anew.pixels().iter().zip(before).position(|(a, b)| a != b) {
                let (x, y) = (at as u32 % size.0, at as u32 / size.0);
                let (a, b) = (anew.pixels()[at], before[at]);
                panic!("seed {seed} list {round} step {step}: at {x}, {y} {b:08X} for {a:08X}; drawn {parts:?}\n{page:#?}");
            }
            maker.change(&mut page);
        }
    }
    println!("{frames} frames, {partial} of them drawn in part, {nested} with a large filtered layer within a plain one");
}

#[test]
fn a_part_drawn_again_is_what_the_whole_is() {
    follow(0x1234_5678_9ABC_DEF1, 600, false, false);
}

#[test]
fn hostile_lists_are_drawn_like_others() {
    follow(0xFEDC_BA98_7654_3211, 900, true, false);
}

#[test]
fn filtered_layers_within_others_are_drawn_like_others() {
    follow(0x0F0F_1234_5678_9ABD, 250, false, true);
}

#[test]
#[ignore = "long: in release"]
fn many_more_lists() {
    for seed in 1..=8 {
        follow(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(seed), 4000, seed % 2 == 0, seed % 4 < 2);
    }
}

#[test]
fn runs_give_what_each_pixels_distance_does() {
    let mut maker = Maker { dice: Dice(0x0F1E_2D3C_4B5A_6978), wild: false, textures: Vec::new() };
    let textures = Textures::default();
    let (mut drawn, mut turned) = (0, 0);
    for _ in 0..600 {
        let page = maker.list(12);
        let scene = Scene::new(&page, &textures, [0, 0, SIZE.0 as i32, SIZE.1 as i32], 1.0);
        for node in &scene.nodes {
            let What::Quad(q) = &node.what else { continue };
            let mut on = Picture { rect: node.area, px: vec![DARK; pixels_in(&node.area) as usize] };
            raster::draw(&mut on.target(), q, node.area, &mut Scratch::default());
            let [x0, y0, x1, y1] = node.area;
            for ((x, y), &got) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).zip(&on.px) {
                let wanted = pixel::blended(DARK, q.ink.solid, pixel::share(q.ink.alpha * raster::plainly(q, x, y)));
                near(got, wanted, 1);
            }
            drawn += 1;
            turned += u32::from(!matches!(q.place, raster::Place::Flat));
        }
    }
    println!("{drawn} quads, {turned} of them under a matrix");
}

#[test]
fn layers_nested_by_thousands_are_folded() {
    let mut page = list(Vec::new());
    page.filters.push(NodeFilter::new([FilterOp::blur(2.0)]));
    for i in 0..5000 {
        page.items.push(begin(0.999, i % 2, true, (i % 16) as u8));
        page.items.push(rect([i as f32 % 50.0, 0.0, 20.0, 20.0], 0xFF80_40FF));
    }
    page.items.push(rect([0.0, 0.0, 64.0, 64.0], WHITE));
    painted(&page, &Textures::default(), (64, 64), 0);
    // Closed or not, and ends without a beginning.
    page.items.extend(std::iter::repeat_n(end(), 9000));
    painted(&page, &Textures::default(), (64, 64), 0);
}

#[test]
fn a_page_of_filters_is_bounded() {
    // Side by side, each over all of the picture: past the budget their blurs are left out.
    let mut page = list(Vec::new());
    page.filters.push(NodeFilter::new([FilterOp::blur(100.0), FilterOp::blur(100.0)]));
    let surface = [0, 0, 1000, 1000];
    for _ in 0..500 {
        page.items.extend([begin(1.0, 1, false, 0), rect([0.0, 0.0, 1000.0, 1000.0], 0xFF80_4010), end()]);
    }
    let textures = Textures::default();
    let scene = Scene::new(&page, &textures, surface, 1.0);
    let blurred = scene.nodes.iter().filter(|n| matches!(&n.what, What::Group(g) if !g.steps.is_empty())).count();
    assert!((10..100).contains(&blurred), "{blurred}");
    assert_eq!(scene.nodes.iter().filter(|n| matches!(n.what, What::Quad(_))).count(), 500);
}

// ---- What a list may cost. ----

/// The pixels of the pictures a frame asked for, all threads together.
fn asked(painter: &mut Painter) -> u64 {
    painter.scratch.iter_mut().map(|s| std::mem::take(&mut s.asked).0).sum()
}

#[test]
fn a_blurred_layer_within_a_faded_one_is_drawn_once() {
    let marks = [rect([4.0, 4.0, 8.0, 8.0], 0xFF00_00FF), rect([580.0, 580.0, 8.0, 8.0], 0x00FF_00FF)];
    let mut page = list(vec![begin(0.5, 0, true, 0), rect([0.0, 0.0, 600.0, 600.0], WHITE), begin(1.0, 1, false, 0)]);
    page.items.extend([rect([20.0, 20.0, 560.0, 560.0], 0x2040_80FF), end(), marks[0], marks[1], end()]);
    page.filters.push(NodeFilter::new([FilterOp::blur(20.0)]));
    let textures = Textures::default();
    let mut costs = Vec::new();
    for threads in [1, 8] {
        let mut painter = Painter::new();
        (painter.threads, painter.alone) = (threads, 0);
        painter.draw(&page, &textures, (600, 600), 1.0, 0);
        costs.push(asked(&mut painter));
        // Two corners of it change: not the blurred layer under them.
        for (at, x) in [(5, 6.0), (6, 578.0)] {
            page.items[at].rect.x = x;
        }
        painter.draw(&page, &textures, (600, 600), 1.0, 0);
        costs.push(asked(&mut painter));
        assert!(painter.pixels() == painted(&page, &textures, (600, 600), 0).pixels());
        (page.items[5], page.items[6]) = (marks[0], marks[1]);
    }
    println!("pixels asked for: {costs:?}");
    // (The faded layer's, the blurred one's, and the blur's two.)
    assert!([costs[0], costs[2]].iter().all(|c| *c <= 4 * 600 * 600), "{costs:?}");
    assert!([costs[1], costs[3]].iter().all(|c| *c <= 600 * 600), "{costs:?}");
}

#[test]
fn a_small_layer_across_many_bands_is_not_begun_in_each() {
    let mut page = list(vec![begin(1.0, 1, false, 0), rect([4.0, 4.0, 2.0, 1990.0], WHITE), end()]);
    page.filters.push(NodeFilter::new([FilterOp::blur(1.0)]));
    let mut painter = Painter::new();
    (painter.threads, painter.alone) = (16, 0);
    painter.draw(&page, &Textures::default(), (200, 2000), 1.0, 0);
    let asked = asked(&mut painter);
    assert!(asked <= 4 * 8 * 2000, "{asked}");
}

#[test]
fn no_picture_is_larger_than_counted() {
    let mut maker = Maker { dice: Dice(0x0BAD_CAFE_1234_5678), wild: false, textures: Vec::new() };
    let mut most_over = 0.0f64;
    for round in 0..3000 {
        let mut filter = maker.filter();
        // (Some offsets far larger than what they move.)
        if maker.dice.one_in(2) {
            filter.ops.iter_mut().for_each(|op| (op.dx, op.dy) = (op.dx * 100.0, op.dy * 3.0));
        }
        let (steps, _) = filters::steps_of(&filter, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 1.0);
        let mut area = |x: i32, w: u32, h: u32| {
            let (x, y) = (maker.dice.under(x as u32 * 2 + 1) as i32 - x, maker.dice.under(41) as i32 - 20);
            [x, y, x + 1 + maker.dice.under(w) as i32, y + 1 + maker.dice.under(h) as i32]
        };
        let (from, need) = (area(1200, 30, 200), area(20, 200, 30));
        let needs = filters::needs(&steps, need);
        let Some(from) = meet(&from, &needs[0]) else { continue };
        let (shown, most, work) = filters::extent(&steps, &needs, from);
        let mut scratch = Scratch::default();
        let picture = scratch.picture(from);
        let got = filters::run(&steps, &needs, picture, false, 1, &mut scratch);
        assert_eq!(got.rect, shown);
        let (all, largest) = scratch.asked;
        most_over = most_over.max(largest as f64 / most as f64);
        assert!(largest <= most, "round {round}: {largest} for {most}, {from:?} to {need:?}, {steps:?}");
        assert!(all <= work + 2 * most, "round {round}: {all} for {work}, {from:?} to {need:?}, {steps:?}");
    }
    println!("the largest picture: {most_over:.2} of what was counted at most");
}

#[test]
fn a_side_cast_from_very_far_is_left_out() {
    // Its pictures on the way would hold the distance: 200 millions of pixels.
    let mut page = list(vec![begin(1.0, 1, false, 0), rect([-1e6, 0.0, 100.0, 200.0], WHITE), end()]);
    page.filters.push(NodeFilter::new([FilterOp::depth(1e6, 0.0, 0.5, 1.0)]));
    let textures = Textures::default();
    let layers = |page: &DrawList| {
        let scene = Scene::new(page, &textures, [0, 0, 300, 300], 1.0);
        scene.nodes.iter().filter(|n| matches!(n.what, What::Group(_))).count()
    };
    assert_eq!(layers(&page), 0);
    // A shadow costs its own size, whatever the distance.
    page.filters[0] = NodeFilter::new([FilterOp::drop_shadow(1e6, 0.0, 0.0, BLACK)]);
    assert_eq!(layers(&page), 1);
    assert_eq!(at(&painted(&page, &textures, (300, 300), 0), 50, 50), DARK);
}

#[test]
fn a_backdrops_steps_count_wherever_its_shadows_go() {
    let behind =
        Item { thickness: 1.0, texture: 1, uv: Rect::default(), ..item(ItemKind::Backdrop, [0.0, 0.0, 1000.0, 1000.0], 0) };
    let mut page = list(vec![behind]);
    let mut ops = vec![FilterOp::text_shadow(5000.0, 0.0, 0.0, BLACK)];
    ops.extend([FilterOp::blur(100.0); 400]);
    page.filters.push(NodeFilter { ops });
    assert!(Scene::new(&page, &Textures::default(), [0, 0, 1000, 1000], 1.0).nodes.is_empty());
}

#[test]
fn a_folded_layers_colours_reach_the_layers_it_holds() {
    // The outer one, 9000 by 9000, is past the budget; the inner one is not.
    let boxes = [rect([0.0, 0.0, 20.0, 20.0], WHITE), rect([10.0, 0.0, 20.0, 20.0], WHITE)];
    let mut page = list(vec![begin(1.0, 1, false, 0), rect([0.0, 0.0, 9000.0, 9000.0], WHITE), begin(0.5, 0, false, 0)]);
    page.items.extend([boxes[0], boxes[1], end(), end()]);
    let invert = ColorMatrix::linear(-1.0, 1.0);
    page.filters.push(NodeFilter::new([FilterOp::colors(invert)]));
    let textures = Textures::default();
    let scene = Scene::new(&page, &textures, [0, 0, 9000, 9000], 1.0);
    let layers: Vec<_> =
        scene.nodes.iter().filter_map(|n| if let What::Group(g) = &n.what { Some(&g.lay) } else { None }).collect();
    assert_eq!(layers.len(), 1);
    assert_eq!((layers[0].alpha, layers[0].matrix), (0.5, Some(invert.0)));
}

#[test]
fn a_backdrop_in_a_clipped_filtered_layer_sees_past_the_clip() {
    let behind = Item { thickness: 1.0, texture: 2, uv: Rect::default(), ..item(ItemKind::Backdrop, [0.0, 0.0, 100.0, 40.0], 0) };
    let boxes = [rect([0.0, 0.0, 100.0, 40.0], BLACK), rect([30.0, 0.0, 70.0, 40.0], WHITE)];
    let mut page = list(vec![begin(1.0, 1, false, 0), boxes[0], boxes[1], behind, end()]);
    page.filters.push(NodeFilter::new([FilterOp::blur(1.0)]));
    page.filters.push(NodeFilter::new([FilterOp::blur(20.0)]));
    page.clips.push(Rect::new(0.0, 0.0, 20.0, 40.0));
    page.clip_rounds.push(ClipRound { rect: Rect::default(), radii: [0.0; 4] });
    let textures = Textures::default();
    let whole = painted(&page, &textures, (100, 40), 0);
    page.items[0].clip = 0;
    let cut = painted(&page, &textures, (100, 40), 0);
    for x in [0, 10, 19] {
        assert_eq!(at(&cut, x, 20), at(&whole, x, 20), "at {x}");
    }
    assert_eq!(at(&cut, 20, 20), 0);
}

// ---- Measures: `cargo test --release -- --ignored --nocapture`. ----

/// The least and the middle of some times (the least: what it takes when nothing else runs).
struct Times(f64, f64);

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:.2} ms ({:.2})", self.0, self.1)
    }
}

fn milliseconds(times: u32, mut work: impl FnMut()) -> Times {
    let time = |_| {
        let from = std::time::Instant::now();
        work();
        from.elapsed().as_secs_f64() * 1000.0
    };
    let mut all: Vec<f64> = (0..times).map(time).collect();
    all.sort_by(f64::total_cmp);
    Times(all[0], all[all.len() / 2])
}

#[test]
#[ignore = "a measure, in release only"]
fn measures() {
    let mut dice = Dice(42);
    let mut textures = Textures::default();
    let glyphs: Vec<u32> = (0..60)
        .map(|_| {
            // Coverages like a letter's: strokes, their edges, and more than half of nothing.
            let px = (0..12 * 16).map(|i| [0, 0, 0, 90, 255, 255, 160, 0, 0, 0, 0, 0][(i + i / 24) % 12]).collect();
            textures.add(Texture::Gray { w: 12, h: 16, px })
        })
        .collect();
    let picture = |textures: &mut Textures, dice: &mut Dice, w: u32, h: u32, solid: bool| {
        let px = (0..w * h * 4).map(|i| if i % 4 == 3 && solid { 255 } else { dice.next() as u8 }).collect();
        textures.add(Texture::Rgba { w, h, px })
    };
    let images: Vec<u32> = (0..10).map(|i| picture(&mut textures, &mut dice, 300, 200, i % 2 == 0)).collect();
    let size = (1600, 1200);
    let mut page = list(vec![rect([0.0, 0.0, 1600.0, 1200.0], 0xF6F7_F9FF)]);
    for i in 0..300 {
        let (x, y) = (dice.under(1500) as f32, dice.under(1100) as f32);
        let color = dice.next() | if i % 3 == 0 { 0 } else { 0xFF };
        let radius = [0.0, 6.0, 12.0][i % 3];
        page.items.push(Item {
            radius,
            bottom_radius: radius,
            ..rect([x, y, 40.0 + dice.under(200) as f32, 20.0 + dice.under(80) as f32], color)
        });
    }
    for (i, &image) in images.iter().enumerate() {
        let x = (i % 5) as f32 * 310.0 + 20.0;
        let drawn = if i < 5 { [x, 100.0, 300.0, 200.0] } else { [x, 500.0, 280.0, 190.0] };
        page.items.push(textured(ItemKind::Image, drawn, WHITE, image));
    }
    for i in 0..3000 {
        let (x, y) = ((i % 120) as f32 * 13.0 + 10.0, (i / 120) as f32 * 46.0 + 10.0);
        page.items.push(textured(ItemKind::Glyph, [x, y, 12.0, 16.0], 0x2022_28FF, glyphs[i % 60]));
    }
    for threads in [1, 4, 8] {
        let mut painter = Painter::new();
        painter.threads = threads;
        let whole = milliseconds(31, || {
            painter.marks = None;
            painter.draw(&page, &textures, size, 1.0, 0);
        });
        page.items.push(rect([400.0, 600.0, 100.0, 30.0], 0x3366_CCFF));
        let last = page.items.len() - 1;
        let mut part = Vec::new();
        painter.draw(&page, &textures, size, 1.0, 0);
        let one = milliseconds(51, || {
            page.items[last].rgba ^= 0x0101_0100;
            part = painter.draw(&page, &textures, size, 1.0, 0);
        });
        let same = milliseconds(51, || assert!(painter.draw(&page, &textures, size, 1.0, 0).is_empty()));
        page.items.pop();
        println!("{threads} threads: whole {whole}, 100x30 changed {one} {part:?}, nothing changed {same}");
    }

    // Each on its own, over the whole picture, on one thread and on four.
    let each = |name: &str, items: Vec<Item>, ops: Vec<FilterOp>| {
        let mut page = list(items);
        page.filters.push(NodeFilter::new(ops));
        page.matrices.push([0.98, 0.17, -0.17, 0.98, 100.0, -80.0]);
        let times = [1, 4].map(|threads| {
            let mut painter = Painter::new();
            painter.threads = threads;
            milliseconds(9, || {
                (painter.marks, _) = (None, painter.kept.drain().count());
                painter.draw(&page, &textures, size, 1.0, 0);
            })
        });
        println!("{name}: {}; on four threads {}", times[0], times[1]);
    };
    let all = [0.0, 0.0, 1600.0, 1200.0];
    let wrapped = |filter: u32, blend: u8| {
        vec![rect(all, 0x8899_AAFF), begin(0.7, filter, true, blend), rect([50.0, 50.0, 1500.0, 1100.0], 0xCC55_33FF), end()]
    };
    each("an opaque rectangle", vec![rect(all, WHITE)], Vec::new());
    each("a translucent rectangle", vec![rect(all, 0xFF00_0080)], Vec::new());
    each("a turned rectangle", vec![Item { matrix: 1, ..rect(all, 0xFF00_0080) }], Vec::new());
    each("an image drawn larger", vec![textured(ItemKind::Image, all, WHITE, images[0])], Vec::new());
    each("a translucent image drawn larger", vec![textured(ItemKind::Image, all, WHITE, images[1])], Vec::new());
    each("a turned image", vec![Item { matrix: 1, ..textured(ItemKind::Image, all, WHITE, images[1]) }], Vec::new());
    each("a faded group", wrapped(0, 0), Vec::new());
    each("a multiplied group", wrapped(0, 1), Vec::new());
    each("a luminosity group", wrapped(0, 15), Vec::new());
    for sigma in [2.0, 7.9, 8.2, 20.0, 60.0, 300.0] {
        each(&format!("a blur of {sigma}"), wrapped(1, 0), vec![FilterOp::blur(sigma)]);
    }
    let mut within = vec![begin(0.7, 0, true, 0), rect(all, WHITE)];
    within.extend([begin(1.0, 1, false, 0), rect([50.0, 50.0, 1500.0, 1100.0], 0xCC55_33FF), end(), end()]);
    each("a blur of 20 within a faded layer", within, vec![FilterOp::blur(20.0)]);
    each("a drop shadow of 10", wrapped(1, 0), vec![FilterOp::drop_shadow(5.0, 5.0, 10.0, BLACK)]);
    let behind =
        Item { thickness: 1.0, texture: 1, uv: Rect::default(), ..item(ItemKind::Backdrop, [0.0, 0.0, 1600.0, 200.0], 0) };
    each(
        "a backdrop of 1600 by 200 blurred by 20",
        vec![rect(all, WHITE), rect([0.0, 100.0, 800.0, 400.0], BLACK), behind],
        vec![FilterOp::blur(20.0)],
    );
}
