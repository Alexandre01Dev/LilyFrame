//! An inline svg's CSS animations, played: Kassina's mascot sticks its tongue out (its maquette's `@keyframes ktongue`,
//! `stroke-dashoffset` and `opacity` on a path of the svg), compiled by the page's compiler and drawn by the image
//! store at the moments the view gives it (src/svg_motion.rs).
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_host::images::ImageStore;

const PAGE: &str = "<!DOCTYPE html><html><head><style>\
    .kf-tg{stroke-dasharray:26;stroke-dashoffset:26;animation:ktongue 5s ease-in-out infinite}\
    @keyframes ktongue{0%,62%,78%,100%{stroke-dashoffset:26;opacity:0}66%{stroke-dashoffset:0;opacity:1}72%{stroke-dashoffset:0;opacity:1}}\
    </style></head><body><svg width=\"40\" height=\"40\" viewBox=\"0 0 40 40\">\
    <path class=\"kf-tg\" d=\"M4 20 L30 20\" stroke=\"#ff0000\" stroke-width=\"8\"/></svg></body></html>";

/// The svg's picture: its address (a data: URL of its markup).
fn address() -> String {
    address_in(PAGE)
}

fn address_in(page: &str) -> String {
    let page = compile(page, CompileOptions { best_effort: true, ..CompileOptions::default() });
    let svg = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("svg")).expect("the svg");
    svg.image.as_ref().or(svg.background.as_ref()).expect("its picture").address.clone()
}

/// The svg drawn at `time` (ms after the page's animations started), 40 by 40 pixels: its RGBA, or None when the store
/// kept the texture of that moment (no upload).
fn drawn(store: &mut ImageStore, key: &str, time: f64) -> Option<Vec<u8>> {
    store.begin_frame();
    store.set_motion_time(time);
    let mut pixels = None;
    let mut upload = |_: &str, w: u32, h: u32, rgba: &[u8]| {
        assert_eq!((w, h), (40, 40));
        pixels = Some(rgba.to_vec());
        7
    };
    assert!(store.image(key, None, (40.0, 40.0), &mut upload).is_some());
    pixels
}

/// The alpha of the pixel at (x, y).
fn alpha(rgba: &[u8], x: usize, y: usize) -> u8 {
    rgba[(y * 40 + x) * 4 + 3]
}

#[test]
fn the_compiler_writes_the_animation_on_the_path() {
    let address = address();
    let markup = percent_decoded(address.strip_prefix("data:image/svg+xml,").expect("an SVG data address"));
    assert!(lilyframe_host::svg_motion::is_moving(&markup), "{markup}");
    // Its timing (5 s, infinite, eased in and out), its keyframes by offset, its values under it (the path's own).
    for part in [
        "&quot;d&quot;:5000",
        "&quot;n&quot;:-1",
        "&quot;e&quot;:&quot;ease-in-out&quot;",
        "[0.66,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;0&quot;],[&quot;opacity&quot;,&quot;1&quot;]]]",
        "&quot;b&quot;:[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],[&quot;opacity&quot;,&quot;1&quot;]]",
    ] {
        assert!(markup.contains(part), "{part} in {markup}");
    }
    // Right after the style the page's rules give the path, where the host writes each moment's values.
    assert!(markup.contains("stroke-dashoffset:26\" data-lily-motion="), "{markup}");
}

#[test]
fn the_tongue_comes_out_and_goes_back_as_the_moments_go() {
    let key = format!("{}|40x40", address());
    let mut store = ImageStore::new(Default::default());
    // 1 s (20 %): hidden (opacity 0, and its dash past the path).
    let hidden = drawn(&mut store, &key, 1000.0).expect("drawn");
    assert!(hidden.chunks(4).all(|p| p[3] == 0), "nothing drawn at 1 s");
    assert!(store.moving(), "an infinite animation keeps the window drawn");
    // The same moment again in another frame: the texture kept, nothing drawn again.
    assert!(drawn(&mut store, &key, 1000.0).is_none());
    // 3.5 s (70 %): the tongue out, whole and opaque.
    let out = drawn(&mut store, &key, 3500.0).expect("drawn again at a new moment");
    assert_eq!((alpha(&out, 6, 20), alpha(&out, 17, 20), alpha(&out, 28, 20)), (255, 255, 255));
    assert_eq!(&out[(20 * 40 + 17) * 4..][..3], &[255, 0, 0]);
    assert_eq!(alpha(&out, 35, 20), 0);
    // The texture of 1 s let go for the host to delete (`take_dropped`).
    assert_eq!(store.take_dropped(), vec![7]);
    // 3.2 s (64 %, half way from 62 % to 66 %): half of it out, half opaque.
    let half = drawn(&mut store, &key, 3200.0).expect("drawn");
    let a = alpha(&half, 8, 20);
    assert!((120..=135).contains(&a), "half opaque at x 8: {a}");
    assert_eq!(alpha(&half, 26, 20), 0, "the dash ends half way along");
}

/// Its delay a calculation with a custom property: begun 3.5 s before the page's first frame. Without a duration it has its
/// end from then on.
#[test]
fn a_delay_is_calculated_and_no_duration_is_the_end() {
    let mut store = ImageStore::new(Default::default());
    let begun = PAGE.replace("5s ease-in-out infinite", "5s calc(var(--i) * -875ms) ease-in-out infinite").replace("<svg ", "<svg style=\"--i:4\" ");
    let out = drawn(&mut store, &format!("{}|40x40", address_in(&begun)), 0.0).expect("drawn");
    assert_eq!((alpha(&out, 6, 20), alpha(&out, 28, 20)), (255, 255));
    let ended = PAGE.replace("5s ease-in-out infinite", "0s forwards").replace(",100%{", ",99%{").replace("72%{", "72%,100%{");
    let out = drawn(&mut store, &format!("{}|40x40", address_in(&ended)), 0.0).expect("drawn");
    assert_eq!((alpha(&out, 6, 20), alpha(&out, 28, 20)), (255, 255));
}

/// `%XX` sequences as UTF-8.
fn percent_decoded(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
