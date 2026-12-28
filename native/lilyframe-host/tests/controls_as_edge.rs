//! What the host draws of the form controls whose colours change with a state, a scheme or an accent, as Edge 159 does
//! (measured on its photographs, light and dark, on white and on a colour).
use lilyframe_host::draw::{DrawList, Item, Rect};
use lilyframe_host::view::View;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// What is drawn of the control `#c` of a page, in its box, in the order it is.
fn drawn(name: &str, css: &str, control: &str) -> Vec<Item> {
    let dir = std::env::temp_dir().join(format!("lf-controls-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!("<!doctype html><html><head><style>:root {{ color-scheme: only light }} body {{ margin: 20px }} {css}</style></head><body>{control}</body></html>");
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut site = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut list = DrawList::new();
    site.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let view: &View = &site.view;
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("c")).expect("the control");
    let (b, _) = view.doc.read_box(n).unwrap();
    let (x, y, right, bottom) = (b.x as f32 - 0.6, b.y as f32 - 0.6, (b.x + b.width) as f32 + 0.6, (b.y + b.height) as f32 + 0.6);
    list.items.iter().filter(|i| i.rect.x >= x && i.rect.y >= y && i.rect.right() <= right && i.rect.bottom() <= bottom && i.rect.w > 0.0).copied().collect()
}

fn colours(name: &str, css: &str, control: &str) -> Vec<u32> {
    let mut all: Vec<u32> = drawn(name, css, control).iter().map(|i| i.rgba).filter(|rgba| rgba & 0xFF != 0).collect();
    all.dedup();
    all
}

#[test]
fn a_slider_has_the_colours_of_its_state_and_its_accent() {
    let slider = |more: &str| format!("<input id=c type=range value=50 {more}>");
    let dark = "body { color-scheme: dark }";
    // (The groove, what fills it, its frame, the thumb.)
    assert_eq!(colours("rest", "", &slider("")), [0xEFEFEFFF, 0x0075FFFF, 0x76767680, 0x0075FFFF]);
    assert_eq!(colours("off", "", &slider("disabled")), [0xEFEFEF4D, 0xCBCBCBFF, 0x7676764D, 0xCBCBCBFF]);
    assert_eq!(colours("dark", dark, &slider("")), [0x3B3B3BFF, 0x99C8FFFF, 0x858585FF, 0x99C8FFFF]);
    assert_eq!(colours("dark-off", dark, &slider("disabled")), [0x363636FF, 0x757575FF, 0x626262FF, 0x757575FF]);
    // An accent that tells too little in a scheme has the other one's groove.
    let accent = |css: &str, name: &str, accent: &str| colours(name, &format!("{css} input {{ accent-color: {accent} }}"), &slider(""));
    assert_eq!(accent(dark, "accent-dark", "#d0006f"), [0xEFEFEFFF, 0xD0006FFF, 0x76767680, 0xD0006FFF]);
    assert_eq!(accent("", "accent-light", "#ffe08a"), [0x3B3B3BFF, 0xFFE08AFF, 0x858585FF, 0xFFE08AFF]);
    assert_eq!(accent("", "accent-kept", "#888888"), [0xEFEFEFFF, 0x888888FF, 0x76767680, 0x888888FF]);
}

#[test]
fn a_slider_the_page_draws_has_its_thumb_alone() {
    let css = "input { appearance: none; background: #c8d6ff; height: 8px }";
    let all = drawn("own", css, "<input id=c type=range value=40>");
    let colours: Vec<u32> = all.iter().map(|i| i.rgba).collect();
    assert_eq!(colours, [0xC8D6FFFF], "its track: the thumb is higher than its box");
    // (A picture is under the thumb too.)
    let css = "input { appearance: none; background: linear-gradient(red, blue); height: 16px }";
    let all = drawn("own-picture", css, "<input id=c type=range value=40>");
    assert_eq!(all.last().map(|i| i.rgba), Some(0x0075FFFF));
    assert!(!all.iter().any(|i| i.rgba == 0xEFEFEFFF), "no groove");
}

#[test]
fn a_meter_tells_its_region_in_both_schemes() {
    let meter = |value: &str| format!("<meter id=c value={value} low=.3 high=.8 optimum=.9></meter>");
    let dark = "body { color-scheme: dark }";
    for (name, css, value, colour) in [
        ("good", "", ".9", 0x107C10FF),
        ("fair", "", ".5", 0xFFB900FF),
        ("bad", "", ".1", 0xD83B01FF),
        ("dark-good", dark, ".9", 0x74B374FF),
        ("dark-fair", dark, ".5", 0xF2C812FF),
        ("dark-bad", dark, ".1", 0xE98F6DFF),
    ] {
        assert!(colours(name, css, &meter(value)).contains(&colour), "{name}");
    }
}

#[test]
fn a_disabled_controls_page_shows_through_it() {
    assert_eq!(colours("button-off", "", "<button id=c disabled></button>"), [0xD8D8D870, 0x97979776]);
    assert_eq!(colours("text-off", "", "<input id=c disabled>"), [0xF5F5F5AD, 0x7E7E7E5F]);
    // (Its picture beside, the same in both schemes.)
    let well = "<input id=c type=color value=#3366cc disabled>";
    assert_eq!(colours("well-off", "", well), [0xD8D8D870, 0x3366CCFF, 0x777777FF, 0x97979776]);
    assert_eq!(colours("well-dark", "body { color-scheme: dark }", well), [0x363636FF, 0x3366CCFF, 0x777777FF, 0x363636FF]);
}

/// The button of a file input is a button as the others, one with the page's colours is the page's.
#[test]
fn a_file_inputs_button_is_a_button() {
    let file = |css: &str, name: &str| colours(name, css, "<input id=c type=file>");
    let own = file("", "file");
    assert_eq!(own[..2], [0xEFEFEFFF, 0x767676FF], "{own:x?}");
    assert_eq!(file("body { color-scheme: dark }", "file-dark")[0], 0x6B6B6BFF);
    let off = |name: &str, css: &str| colours(name, css, "<input id=c type=file disabled>");
    assert_eq!(off("file-off", "")[..2], [0xD8D8D870, 0x97979776]);
    assert_eq!(off("file-off-dark", "body { color-scheme: dark }")[0], colours("button-off-dark", "body { color-scheme: dark }", "<button id=c disabled></button>")[0]);
    let page = file("input::file-selector-button { background: #010203; border: 1px solid #040506 }", "file-own");
    assert!(page.contains(&0x010203FF) && page.contains(&0x040506FF) && !page.contains(&0x767676FF), "{page:x?}");
}
