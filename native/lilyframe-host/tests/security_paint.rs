//! Security tests for what H4.2 reads and draws from a page (rule 6b of LILYFRAME_STATUS.md): box-shadows and media
//! records from a bundle that may be hostile, and the textures their painting makes. Nothing panics, and no shadow
//! asks for a texture larger than 4096 × 4096 pixels, whatever its lengths (infinite, NaN, a million pixels and more).

use lilyframe_compiler::node::Shadow;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::page::{prop, Node};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::shadow::{paint_inset, paint_outer, Cache};

/// Remembers the largest texture asked for, and makes each (so that its pixels are computed).
#[derive(Default)]
struct Sizes {
    largest: u64,
    made: usize,
}

impl Textures for Sizes {
    fn texture(&mut self, _: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        self.largest = self.largest.max(u64::from(width) * u64::from(height));
        let pixels = make();
        assert_eq!(pixels.len() as u64, u64::from(width) * u64::from(height) * 4, "a texture of its size");
        self.made += 1;
        1 + self.made as u32
    }
}

const LIMIT: u64 = 4096 * 4096;

/// A small linear congruential generator: the same values at each run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn unit(&mut self) -> f64 {
        self.next() as f64 / (1u64 << 53) as f64
    }
    /// A length: mostly a page's, sometimes extreme.
    fn length(&mut self) -> f64 {
        match self.next() % 10 {
            0 => f64::NAN,
            1 => f64::INFINITY * if self.next() % 2 == 0 { 1.0 } else { -1.0 },
            2 => (self.unit() - 0.5) * 1e30,
            3 => (self.unit() - 0.5) * 2e6,
            4 => (self.unit() - 0.5) * 4e4,
            _ => (self.unit() - 0.5) * 200.0,
        }
    }
}

/// A radius on every corner alike, then on each its own (a square one among them, and one from nothing finite).
fn corner_sets(radius: f32) -> [[f32; 4]; 2] {
    [[radius; 4], [radius, 0.0, radius * 0.37, radius * 2.1 + f32::from(radius.is_nan()) * f32::INFINITY]]
}

fn paint_both(cache: &mut Cache, host: &mut Sizes, rect: Rect, radius: f32, shadows: &[Shadow], scale: f32) {
    for radii in corner_sets(radius) {
        let mut list = DrawList::new();
        paint_outer(cache, host, &mut list, rect, radii, shadows, 0x0000_00FF, scale, false);
        paint_outer(cache, host, &mut list, rect, radii, shadows, 0x0000_00FF, scale, true);
        paint_inset(cache, host, &mut list, rect, radii, shadows, scale);
    }
}

#[test]
fn hostile_shadows_draw_nothing_unbounded() {
    let hostile = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e30, -1e30, 1e6, -1e6, 999_999.0, 0.0];
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    for &v in &hostile {
        for (i, rect) in [Rect::new(0.0, 0.0, 200.0, 100.0), Rect::new(0.0, 0.0, 1.0e6, 1.0e6), Rect::new(-5.0, -5.0, 3.0, 2.0)].into_iter().enumerate() {
            let shadows = [
                Shadow { x: v, y: 4.0, blur: 8.0, spread: 0.0, rgba: Some(0xFF), inset: i == 1 },
                Shadow { x: 0.0, y: 0.0, blur: v, spread: 0.0, rgba: Some(0xFF), inset: false },
                Shadow { x: 0.0, y: 0.0, blur: v, spread: 0.0, rgba: Some(0xFF), inset: true },
                Shadow { x: 0.0, y: 0.0, blur: 10.0, spread: v, rgba: Some(0xFF), inset: false },
                Shadow { x: 0.0, y: 0.0, blur: 10.0, spread: v, rgba: Some(0xFF), inset: true },
                Shadow { x: v, y: v, blur: v, spread: v, rgba: Some(0xFF), inset: true },
            ];
            for radius in [0.0, 12.0, 1.0e7, f32::INFINITY, f32::NAN] {
                for scale in [1.0, 2.0, f32::NAN, 0.0, 1.0e9] {
                    paint_both(&mut cache, &mut host, rect, radius, &shadows, scale);
                }
            }
        }
    }
    assert!(host.largest <= LIMIT, "a texture of {} pixels", host.largest);
}

#[test]
fn a_huge_blur_is_drawn_at_skias_largest_deviation() {
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    let shadows = [Shadow { x: 0.0, y: 0.0, blur: 900_000.0, spread: 0.0, rgba: Some(0xFF), inset: false }];
    paint_both(&mut cache, &mut host, Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, &shadows, 1.0);
    // Its deviation 532 px, its margin 1596: a texture of (2 × 1596 + 2 + 2 × 1596)² at most.
    assert!(host.made >= 1 && host.largest <= 6386 * 6386 && host.largest <= LIMIT, "{} pixels", host.largest);
}

#[test]
fn shadows_seeded_at_random_stay_bounded() {
    let mut rng = Lcg(0x6b5f_4865_7861);
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    for _ in 0..600 {
        let count = (rng.next() % 4) as usize;
        let shadows: Vec<Shadow> = (0..count)
            .map(|_| Shadow {
                x: rng.length(),
                y: rng.length(),
                blur: rng.length().abs(),
                spread: rng.length(),
                rgba: Some((rng.next() as u32) | 1),
                inset: rng.next() % 2 == 0,
            })
            .collect();
        let rect = Rect::new(rng.length() as f32, rng.length() as f32, rng.length().abs() as f32, rng.length().abs() as f32);
        let radius = rng.length().abs() as f32;
        let scale = [1.0, 1.25, 2.0, 3.0][(rng.next() % 4) as usize];
        paint_both(&mut cache, &mut host, rect, radius, &shadows, scale);
    }
    assert!(host.largest <= LIMIT, "a texture of {} pixels", host.largest);
}

/// Every item drawn has a finite place and a size that is not negative.
fn sound(list: &DrawList) -> Result<(), String> {
    for item in &list.items {
        let r = item.rect;
        if ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.w < 0.0 || r.h < 0.0 {
            return Err(format!("{:?} at {r:?}", item.kind));
        }
    }
    Ok(())
}

/// The draw of seed 0x6b5f_4865_7861 (`shadows_seeded_at_random_stay_bounded`) that overflowed `tw + 2 * margin`
/// (shadow.rs): a box about 2e29 px wide, whose shadow's size in device pixels saturated i32 before its margins were
/// added (a panic in debug, a size wrapped negative in release). A box larger than any page lays out draws its shadow
/// as the plain shape; inset ones in such a box draw nothing past it. Checked in release by what is drawn.
#[test]
fn a_box_wider_than_any_page_draws_its_shadow_without_overflowing() {
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    let shadow = Shadow { x: 15.768589951417255, y: 1133.0679372388452, blur: 68.57601211606233, spread: 80.9442537778119, rgba: Some(2230834065), inset: false };
    let seed70 = Rect::new(-46.509724, 4.261563, 1.9957425e29, 2709.8716);
    for rect in [seed70, Rect::new(0.0, 0.0, 3.0e9, 3.0e9), Rect::new(0.0, 0.0, 2.0e7, 40.0), Rect::new(f32::NAN, 0.0, 10.0, 10.0), Rect::new(0.0, 0.0, f32::INFINITY, 10.0)] {
        for clip_out in [false, true] {
            for inset in [false, true] {
                let mut list = DrawList::new();
                let s = [Shadow { inset, ..shadow.clone() }];
                if inset {
                    paint_inset(&mut cache, &mut host, &mut list, rect, [6.7096004; 4], &s, 1.25);
                } else {
                    paint_outer(&mut cache, &mut host, &mut list, rect, [6.7096004; 4], &s, 0x0000_00FF, 1.25, clip_out);
                }
                if let Err(item) = sound(&list) {
                    panic!("{rect:?} (inset {inset}, clip out {clip_out}): {item}");
                }
                // A box larger than any page's still shows its outer shadow (the overflow drew none in release).
                if !inset && [rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite()) {
                    assert!(!list.items.is_empty(), "{rect:?} (clip out {clip_out}): its shadow not drawn");
                }
            }
        }
    }
    assert!(host.largest <= LIMIT, "a texture of {} pixels", host.largest);
    // A large box a page may have (a million pixels) still gets its blurred shadow.
    let mut list = DrawList::new();
    paint_outer(&mut cache, &mut host, &mut list, Rect::new(0.0, 0.0, 1.0e6, 300.0), [0.0; 4], &[shadow], 0x0000_00FF, 1.0, false);
    assert!(list.items.iter().any(|i| i.texture != 0), "drawn from its texture");
    sound(&list).unwrap();
}

/// N5 (the video audit's counter-check, 2026-11-25): a negative blur, which a bundle's BOX_SHADOW may carry (CSS refuses
/// one), made an inset shadow's margin negative and its kernel's length no usize ("capacity overflow", in release too).
/// It is no shadow: nothing drawn, outer or inset, at any scale.
#[test]
fn a_negative_blur_draws_no_shadow() {
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    for blur in [-1.0, -10.0, -100.0, -0.5, -1.0e6] {
        for inset in [false, true] {
            for scale in [1.0, 1.25, 2.0] {
                let mut list = DrawList::new();
                let s = [Shadow { x: 3.0, y: 4.0, blur, spread: 2.0, rgba: Some(0x0000_00FF), inset }];
                if inset {
                    paint_inset(&mut cache, &mut host, &mut list, Rect::new(0.0, 0.0, 200.0, 100.0), [8.0, 0.0, 3.0, 8.0], &s, scale);
                } else {
                    paint_outer(&mut cache, &mut host, &mut list, Rect::new(0.0, 0.0, 200.0, 100.0), [8.0, 0.0, 3.0, 8.0], &s, 0x0000_00FF, scale, false);
                }
                assert!(list.items.is_empty(), "blur {blur} (inset {inset}, scale {scale}) drew {:?}", list.items.len());
            }
        }
    }
    assert_eq!(host.made, 0, "no texture made for a negative blur");
}

/// Inset shadows (the fuzz above draws their blurs not negative) seeded at random with signed blurs, lengths of every
/// size and boxes of every shape: none panics, no texture past the limit.
#[test]
fn inset_shadows_seeded_at_random_with_signed_blurs_stay_bounded() {
    let mut rng = Lcg(0x4e35_6e65_6761);
    let mut host = Sizes::default();
    let mut cache = Cache::default();
    for _ in 0..400 {
        let count = 1 + (rng.next() % 3) as usize;
        let shadows: Vec<Shadow> = (0..count)
            .map(|_| Shadow { x: rng.length(), y: rng.length(), blur: rng.length(), spread: rng.length(), rgba: Some((rng.next() as u32) | 1), inset: true })
            .collect();
        let rect = Rect::new(rng.length() as f32, rng.length() as f32, rng.length().abs() as f32, rng.length().abs() as f32);
        let radius = rng.length().abs() as f32;
        let scale = [1.0, 1.25, 2.0, 3.0][(rng.next() % 4) as usize];
        for radii in corner_sets(radius) {
            let mut list = DrawList::new();
            paint_inset(&mut cache, &mut host, &mut list, rect, radii, &shadows, scale);
            for s in &shadows {
                let mut outer = DrawList::new();
                paint_outer(&mut cache, &mut host, &mut outer, rect, radii, &[Shadow { inset: false, ..s.clone() }], 0x0000_00FF, scale, true);
            }
        }
    }
    assert!(host.largest <= LIMIT, "a texture of {} pixels", host.largest);
}

/// A record of one property: its count, its tag, its length, its bytes.
fn record(tag: u16, body: &[u8]) -> Vec<u8> {
    let mut r = 1u16.to_le_bytes().to_vec();
    r.extend_from_slice(&tag.to_le_bytes());
    r.extend_from_slice(&(body.len() as i32).to_le_bytes());
    r.extend_from_slice(body);
    r
}

#[test]
fn hostile_box_shadow_and_media_records_are_refused_or_read_whole() {
    // Count 255 and nothing after it; one shadow cut short; a well-formed one with NaN and infinite lengths.
    assert!(Node::from_record(&record(prop::BOX_SHADOW, &[255])).is_none());
    let mut cut = vec![1u8];
    cut.extend_from_slice(&2.0f64.to_le_bytes());
    assert!(Node::from_record(&record(prop::BOX_SHADOW, &cut)).is_none());
    let mut odd = vec![1u8];
    for v in [f64::NAN, f64::INFINITY, -1e300, 1e300] {
        odd.extend_from_slice(&v.to_le_bytes());
    }
    odd.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
    odd.push(7);
    let node = Node::from_record(&record(prop::BOX_SHADOW, &odd)).expect("read whole");
    let shadows = node.shadows.clone().expect("its shadow");
    assert_eq!(shadows.len(), 1);
    assert!(shadows[0].inset, "any byte but 0 is inset");
    // MEDIA: no second byte, a second byte and more after it, a cut address.
    let mut media = 4i32.to_le_bytes().to_vec();
    media.extend_from_slice(b"a.mp");
    media.push(0b1111);
    let node = Node::from_record(&record(prop::MEDIA, &media)).expect("an older record");
    assert!(!node.media.as_ref().unwrap().auto_width);
    media.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
    let node = Node::from_record(&record(prop::MEDIA, &media)).expect("extra bytes ignored");
    assert!(node.media.as_ref().unwrap().auto_width && node.media.as_ref().unwrap().no_picture_in_picture);
    assert!(Node::from_record(&record(prop::MEDIA, &1000i32.to_le_bytes())).is_none());
}

#[test]
fn records_seeded_at_random_never_panic() {
    let mut rng = Lcg(42);
    for _ in 0..20_000 {
        let tag = [prop::BOX_SHADOW, prop::MEDIA][(rng.next() % 2) as usize];
        let len = (rng.next() % 120) as usize;
        let body: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let node = Node::from_record(&record(tag, &body));
        // What was read whole is drawn without panicking and within bounds.
        if let Some(shadows) = node.and_then(|n| n.shadows.clone()) {
            let mut host = Sizes::default();
            paint_both(&mut Cache::default(), &mut host, Rect::new(0.0, 0.0, 300.0, 200.0), 8.0, &shadows, 1.0);
            assert!(host.largest <= LIMIT);
        }
    }
}

#[test]
fn a_video_picture_is_drawn_only_from_a_size_that_fits() {
    use lilyframe_host::video::fits;
    assert!(fits(1920, 1080) && fits(7680, 4320));
    assert!(!fits(0, 10) && !fits(16385, 2) && !fits(16384, 16384) && !fits(u32::MAX, u32::MAX));
}
