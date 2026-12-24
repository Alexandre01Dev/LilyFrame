//! Transformed boxes the columns break: what is drawn, what a press is on, and the box told, by pictures of Chromium 152.
use lilyframe_host::draw::{DrawList, Item, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

struct Plain;

impl Textures for Plain {
    fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        1
    }
}

impl Host for Plain {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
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
}

const STYLE: &str = "body{margin:0} section{columns:3;column-gap:10px;column-fill:auto;width:170px;height:60px;position:absolute;left:60px;top:60px} p,div{margin:0} #a{background:#f00} #b{background:#00f} #c{background:#0f0} #d{background:#ff0}";
const NAMES: [(u32, char); 4] = [(0xff0000ff, 'a'), (0x0000ffff, 'b'), (0x00ff00ff, 'c'), (0xffff00ff, 'd')];

fn open(name: &str, content: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-transforms-in-columns-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let content = if content.contains("<section") { content.to_owned() } else { format!("<section>{content}</section>") };
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{STYLE}</style>{content}")).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 300.0, 200.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.resize_viewport(300.0, 200.0);
    view.reflow();
    view
}

/// Whether a plain rectangle or border is drawn over a point.
fn covers(list: &DrawList, item: &Item, (x, y): (f32, f32)) -> bool {
    let within = |r: &Rect, x: f32, y: f32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    if usize::try_from(item.clip).is_ok_and(|clip| !within(&list.clips[clip], x, y)) {
        return false;
    }
    let (x, y) = match item.matrix.checked_sub(1) {
        Some(at) => {
            let [a, b, c, d, e, f] = list.matrices[at as usize];
            let (x, y, det) = (x - e, y - f, a * d - b * c);
            ((d * x - c * y) / det, (a * y - b * x) / det)
        }
        None => (x, y),
    };
    let (r, t) = (&item.rect, item.thickness);
    match item.kind {
        ItemKind::Rect => within(r, x, y),
        ItemKind::Ring => within(r, x, y) && !within(&Rect::new(r.x + t, r.y + t, r.w - 2.0 * t, r.h - 2.0 * t), x, y),
        _ => false,
    }
}

/// A picture of 30 by 20 points, 10 apart from the middle of the pixel at (5, 5), each what `at` has there; a row ends at its
/// last box.
fn picture(at: impl Fn(f32, f32) -> char) -> Vec<String> {
    let row = |y: usize| (0..30).map(|x| at(5.5 + 10.0 * x as f32, 5.5 + 10.0 * y as f32)).collect::<String>().trim_end_matches('.').to_owned();
    (0..20).map(row).collect()
}

/// Each: a name, the content of the columns, the picture's first row with a box and those after it, and what
/// `elementFromPoint` finds when it is not what is drawn. (Three columns 50 wide and 60 high, 10 apart, from (60, 60).)
const CASES: &[(&str, &str, usize, &str, &str)] = &[
    ("larger, from its corner", r#"<div id=a style="height:90px;width:40px;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:80px;width:20px"></p></div>"#, 6, "......bbbaaabbbaaa|......bbbaaabbbaaa|......bbbaaabbbaaa|......bbbaaaaaaaaa|......bbbaaa|......bbbaaa|......bbbaaa|......bbbaaa|......bbbaaa", ""),
    ("smaller, from its middle", r#"<div id=a style="height:100px;transform:scale(.5)"><p id=c style="height:60px"></p><p id=b style="height:20px;width:30px"></p></div>"#, 7, ".......ccc...bba|.......ccc...aaa|.......ccc", ""),
    ("from its far corner, under a block", r#"<p id=c style="height:20px"></p><div id=a style="height:90px;width:40px;transform:scale(1.5);transform-origin:100% 100%"></div>"#, 3, "..........aaaaaa|..........aaaaaa|..........aaaaaa|....aaaaaaaaaaaa|....aaaaaaaaaaaa|....aaaaaaaaaaaa|....aaaaaaaaaaaa|....aaaaaaaaaaaa|....aaaaaa", ""),
    ("turned", r#"<div id=a style="height:90px;width:40px;transform:rotate(90deg)"><p id=b style="height:60px;width:20px"></p><p id=c style="height:20px;width:20px"></p></div>"#, 5, "............acc|............acc|.....bbbbbb.aaa|.....bbbbbb.aaa|.....aaaaaa|.....aaaaaa", ""),
    ("mirrored", r#"<div id=a style="height:100px;transform:scaleX(-1)"><p id=b style="height:80px;width:30px"></p></div>"#, 6, "......aabbb.aabbb|......aabbb.aabbb|......aabbb.aaaaa|......aabbb.aaaaa|......aabbb|......aabbb", ""),
    ("skewed", r#"<div id=a style="height:100px;width:40px;transform:skewX(26.565051deg)"><p id=b style="height:80px;width:20px"></p></div>"#, 6, ".....bbaa..bbaa|.....bbaa...bbaa|......bbaa..aaaa|......bbaa...aaaa|.......bbaa|.......bbaa", ""),
    ("its edges in its first and last fragments", r#"<div id=a style="height:60px;width:20px;border:10px solid #ff0;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:40px;width:10px"></p></div>"#, 6, "......dddddddaaadd|......dbbadddddddd|......dbbadddddddd|......dbbadd|......dbbadd|......dbbadd|......dbbadd|......daaadd|......daaadd", "......aaaaaaaaaaaa|......abbaaaaaaaaa|......abbaaaaaaaaa|......abbaaa|......abbaaa|......abbaaa|......abbaaa|......aaaaaa|......aaaaaa"),
    ("under and over", r#"<div id=a style="height:100px;width:40px;transform:scale(1.5);transform-origin:0 0"><p id=b style="position:relative;z-index:2;height:80px;width:20px"></p><p id=c style="position:relative;z-index:1;top:-20px;height:30px;width:40px"></p></div>"#, 6, "......bbbaaabbbccc|......bbbaaabbbccc|......bbbaaabbbccc|......bbbaaacccccc|......bbbaaaaaaaaa|......bbbaaaaaaaaa|......bbbaaa|......bbbaaa|......bbbaaa", ""),
    ("one in another", r#"<div id=a style="height:100px;transform:scale(1.5);transform-origin:0 0"><div id=b style="height:80px;width:40px;transform:rotate(90deg)"><p id=c style="height:70px;width:10px"></p></div></div>"#, 4, ".............bbc|.............bbc|......aaaaaaabbbaaa|....cccccccccbbbaaa|....cccccccccbbbaaa|....bbbbbbbbbbbbaaa|....bbbbbbbbbaaaaaa|....bbbbbbbbbaaaaaa|....bbbbbbbbb|......aaaaaaa|......aaaaaaa", ""),
    ("cut to its box", r#"<div id=a style="height:90px;width:40px;overflow:clip;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:80px;width:60px"></p></div>"#, 6, "......bbbbbbbbbbbb|......bbbbbbbbbbbb|......bbbbbbbbbbbb|......bbbbbbaaaaaa|......bbbbbb|......bbbbbb|......bbbbbb|......bbbbbb|......bbbbbb", ""),
    ("over its edge", r#"<div id=a style="height:90px;width:40px;transform:scale(1.5);transform-origin:0 0"><p id=b style="position:absolute;left:20px;top:70px;height:20px;width:50px"></p></div>"#, 6, "......aaaaaaaaaaaa|......aaaaaaaaabbbbbbb|......aaaaaaaaabbbbbbb|......aaaaaaaaabbbbbbb|......aaaaaa|......aaaaaa|......aaaaaa|......aaaaaa|......aaaaaa", ""),
    ("over one another", r#"<div id=a style="height:100px;transform:scale(2)"><p id=b style="height:70px;width:20px"></p><p id=c style="height:10px"></p></div>"#, 3, "...bbbbaaaaaa|...bbbbaabbbbaaaaaa|...bbbbaabbbbaaaaaa|...bbbbaacccccccccc|...bbbbaacccccccccc|...bbbbaaaaaaaaaaaa|...bbbbaaaaaaaaaaaa|...bbbbaaaaaaaaaaaa|...bbbbaaaaaaaaaaaa|...bbbbaaaaaa|...bbbbaaaaaa|...bbbbaaaaaa", ""),
    ("its layers over one another", r#"<div id=a style="height:100px;transform:scale(2)"><p id=b style="position:relative;height:70px;width:20px"></p><p id=c style="position:relative;z-index:-1;height:20px"></p></div>"#, 3, "...bbbbaaaaaa|...bbbbaabbbbaaaaaa|...bbbbaabbbbaaaaaa|...bbbbaacccccccccc|...bbbbaacccccccccc|...bbbbaacccccccccc|...bbbbaacccccccccc|...bbbbaaaaaaaaaaaa|...bbbbaaaaaaaaaaaa|...bbbbaaaaaa|...bbbbaaaaaa|...bbbbaaaaaa", ""),
    ("its content over its edges", r#"<div id=a style="height:100px;width:20px;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:20px;width:40px"></p><p id=c style="height:20px;width:20px;margin-left:-10px"></p><p id=d style="height:50px;width:30px"></p></div>"#, 6, "......bbbbbbdddd|......bbbbbbdddd|......bbbbbbdddd|....cccaa...dddd|....cccaa...aaa|....cccaa...aaa|......dddd|......dddd|......dddd", ""),
    ("a flex container", r#"<div id=a style="display:flex;width:40px;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:90px;width:20px"></p><p id=c style="height:80px;width:20px"></p></div>"#, 6, "......bbbcccbbbccc|......bbbcccbbbccc|......bbbcccbbbccc|......bbbcccbbbaaa|......bbbccc|......bbbccc|......bbbccc|......bbbccc|......bbbccc", ""),
    ("a grid", r#"<div id=a style="display:grid;width:40px;grid-template-columns:20px 20px;transform:scale(1.5);transform-origin:0 0"><p id=b style="height:40px"></p><p id=c style="height:40px"></p><p id=d style="height:40px"></p></div>"#, 6, "......bbbcccdddaaa|......bbbcccdddaaa|......bbbcccdddaaa|......bbbccc|......bbbccc|......bbbccc|......dddaaa|......dddaaa|......dddaaa", ""),
    ("right to left", r#"<section style="direction:rtl"><div id=a style="height:90px;width:40px;transform:scale(1.5);transform-origin:100% 0"><p id=b style="height:80px;width:20px"></p></div></section>"#, 6, "...........aaabbbaaabbb|...........aaabbbaaabbb|...........aaabbbaaabbb|...........aaaaaaaaabbb|.................aaabbb|.................aaabbb|.................aaabbb|.................aaabbb|.................aaabbb", ""),
    ("vertical", r#"<section style="writing-mode:vertical-rl;height:170px;width:60px"><div id=a style="width:90px;height:40px;transform:scale(1.5);transform-origin:0 0"><p id=b style="width:80px;height:20px"></p></div></section>"#, 6, "......bbbbbbbbb|......bbbbbbbbb|......bbbbbbbbb|......aaaaaaaaa|......aaaaaaaaa|......aaaaaaaaa|.........abbb|.........abbb|.........abbb|.........aaaa|.........aaaa|.........aaaa", ""),
    ("kept whole", r#"<p id=c style="height:20px"></p><div id=a style="height:50px;width:40px;break-inside:avoid;transform:scale(1.5);transform-origin:0 0"></div>"#, 6, "......ccccc.aaaaaa|......ccccc.aaaaaa|............aaaaaa|............aaaaaa|............aaaaaa|............aaaaaa|............aaaaaa", ""),
];

/// Each fragment is drawn through the transformation about its own box, with what is in it, and a press is where it is drawn.
#[test]
fn each_fragment_is_transformed_about_its_own_box() {
    let mut wrong = String::new();
    for (index, &(name, content, from, drawn, found)) in CASES.iter().enumerate() {
        let mut view = open(&format!("drawn-{index}"), content);
        let mut list = DrawList::new();
        view.frame(&mut Plain, &mut list, Rect::new(0.0, 0.0, 300.0, 200.0), 1.0).expect("a frame");
        let color = |x, y| {
            // (The page's own scrollbar is none of the boxes.)
            let name = |item: &Item| NAMES.iter().find(|name| name.0 == item.rgba).filter(|_| covers(&list, item, (x, y))).map(|name| name.1);
            list.items.iter().rev().find_map(name).unwrap_or('.')
        };
        let pressed = |x, y| {
            let mut at = view.node_at(x, y);
            while let Some(node) = at {
                if let Some(id) = view.page.nodes[node].name.as_deref().filter(|name| ["a", "b", "c", "d"].contains(name)) {
                    return id.chars().next().unwrap();
                }
                at = view.page.nodes[node].parent;
            }
            '.'
        };
        for (what, got, told) in [("drawn", picture(color), drawn), ("pressed", picture(pressed), if found.is_empty() { drawn } else { found })] {
            let mut rows = vec![String::new(); from];
            rows.extend(told.split('|').map(str::to_owned));
            rows.resize(20, String::new());
            if got != rows {
                wrong += &format!("{name}, {what}:\n{}\n", got.iter().zip(&rows).map(|(got, told)| format!("  {got:30} told {told}")).collect::<Vec<_>>().join("\n"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The box told is around what is drawn of all the fragments. (Chromium 152 tells another, which is not around its own picture:
/// what is around the fragments as laid out, through the transformation of the box as if it was in one piece.)
#[test]
fn the_box_told_is_around_what_is_drawn() {
    for (index, (transform, told)) in [
        ("scale(1.5);transform-origin:0 0", [60.0, 60.0, 120.0, 90.0]),
        ("scale(.5)", [70.0, 67.5, 80.0, 37.5]),
        ("rotate(90deg)", [50.0, 55.0, 105.0, 55.0]),
        ("scaleX(-1);transform-origin:0 0", [20.0, 60.0, 100.0, 60.0]),
        // (From right at the first column's end: nothing of it is there.)
        ("scale(1.5);transform-origin:0 0;position:absolute;top:60px", [120.0, 60.0, 120.0, 90.0]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut view = open(&format!("told-{index}"), &format!("<div style='position:relative;height:60px'><div id=a style='height:90px;width:40px;transform:{transform}'></div></div>"));
        let node = view.page.nodes.iter().position(|node| node.name.as_deref() == Some("a")).unwrap();
        let found = view.box_shown(node).unwrap();
        assert!(found.iter().zip(told).all(|(found, told)| (found - told).abs() < 0.05), "{transform}: {found:?}, not {told:?}");
    }
}
