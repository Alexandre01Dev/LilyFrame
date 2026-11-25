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

fn paint_both(cache: &mut Cache, host: &mut Sizes, rect: Rect, radius: f32, shadows: &[Shadow], scale: f32) {
    let mut list = DrawList::new();
    paint_outer(cache, host, &mut list, rect, radius, shadows, 0x0000_00FF, scale, false);
    paint_outer(cache, host, &mut list, rect, radius, shadows, 0x0000_00FF, scale, true);
    paint_inset(cache, host, &mut list, rect, radius, shadows, scale);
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
    let shadows = node.shadows.expect("its shadow");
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
        if let Some(shadows) = node.and_then(|n| n.shadows) {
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
