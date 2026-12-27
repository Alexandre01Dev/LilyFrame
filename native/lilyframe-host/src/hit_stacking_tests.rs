//! What is found at a point over a fixed box of negative z-index (`View::over_fixed_behind`), against Chromium 158's
//! order (`PaintLayer::HitTestLayer`, paint_layer.cc): the box under its stacking context's content, over what is
//! outside that context and over the context's own background; `node_at` (a script's pointer events), `deepest_at`
//! (hover, the iframe a pointer goes to) and `hit_at` (the cursor) alike; and its cost. The cases are the audit's of
//! 7bcff26 (26/11, H1 to H9 and the cost). Most need Arial (Windows' or macOS's); those without text run anywhere.

use crate::draw::{DrawList, Rect};
use crate::test_host::FakeHost;
use crate::view::{View, ViewOptions};

fn fonts() -> bool {
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() || std::path::Path::new("/System/Library/Fonts/Supplemental/Arial.ttf").exists()
}

/// The page with `body`, a fixed box `#block` as large as the window with z-index -1, in a 400 by 300 window, one frame
/// drawn. The targets are links (block boxes), for `hit_at`, which finds what reacts to the pointer only.
fn open(tag: &str, body: &str) -> crate::Opened {
    let page = format!(
        "<!doctype html><html><head><style>body {{ font: 16px lf-test; margin: 0 }} #block {{ position: fixed; left: 0; top: 0; width: 100%; height: 100%; z-index: -1; background: rgba(0,0,255,0.5) }} .item {{ height: 24px }} a {{ display: block; color: black }}</style></head><body>{body}</body></html>"
    );
    let dir = std::env::temp_dir().join(format!("lf-hit-stacking-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = page.replacen("<head>", &format!("<head>{}", crate::test_host::site_font(&dir)), 1);
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    opened
}

/// The id of the nearest element with one at or above `at`.
fn name_of(view: &View, mut at: Option<usize>) -> String {
    while let Some(n) = at {
        if let Some(name) = view.page.nodes[n].name.as_deref().filter(|s| !s.starts_with('#')) {
            return name.to_string();
        }
        at = view.page.nodes[n].parent;
    }
    "nothing".to_string()
}

/// What `node_at`, `deepest_at` and `hit_at` find at a point (the view at the window's origin), each named.
fn found(view: &View, x: f32, y: f32) -> [String; 3] {
    [name_of(view, view.node_at(x, y)), name_of(view, view.deepest_at(x, y)), name_of(view, view.hit_at(x, y))]
}

/// All three find `expected`.
#[track_caller]
fn all(view: &View, x: f32, y: f32, expected: &str) {
    let got = found(view, x, y);
    assert_eq!(got, [expected, expected, expected], "node_at, deepest_at, hit_at at ({x}, {y})");
}

/// A context of z-index 5 holding the box and a menu of two items (VS Code's), a sibling before it.
const MENU: &str = "<p id=text style='margin:0;height:40px'>text of the page</p><div id=ctx style='position:absolute;z-index:5;left:50px;top:60px;width:0;height:0'><a href=#x id=block></a><div id=menu style='width:200px;background:white'><a href=#x class=item id=one>One</a><a href=#x class=item id=two>Two</a></div></div>";

/// What a transformation moves, turns or scales is found where it is drawn, not where it is laid out: its own box and what
/// it holds, scrolled or cut there too.
#[test]
fn a_transformed_box_is_found_where_it_is_drawn() {
    let items = "<a href=#x class=item id=one></a><a href=#x class=item id=two></a>";
    // (style of the box around the items, then points and what is there: the last item is a box after it that stays.)
    let cases: [(&str, &str, &[(f32, f32, &str)]); 8] = [
        // Laid out from the middle of the window on: drawn at (100, 126), 200 x 48.
        ("centred", "position:absolute;left:50%;top:50%;width:200px;transform:translate(-50%,-50%)", &[(110.0, 130.0, "one"), (290.0, 170.0, "two"), (350.0, 160.0, "nothing"), (110.0, 180.0, "nothing")]),
        ("fixed", "position:fixed;left:50%;top:50%;width:200px;transform:translate(-50%,-50%)", &[(110.0, 130.0, "one"), (290.0, 170.0, "two"), (350.0, 160.0, "nothing")]),
        ("scaled", "position:absolute;left:20px;top:20px;width:100px;transform:scale(2);transform-origin:0 0", &[(200.0, 60.0, "one"), (200.0, 100.0, "two"), (30.0, 60.0, "one"), (230.0, 60.0, "nothing")]),
        // About (200, 124): the first item on the right, both from 24 to 224 down.
        ("turned", "position:absolute;left:100px;top:100px;width:200px;transform:rotate(90deg)", &[(210.0, 50.0, "one"), (190.0, 200.0, "two"), (110.0, 110.0, "nothing")]),
        ("nested", "position:absolute;left:0;top:0;width:100px;transform:translate(50px,40px) scale(2);transform-origin:0 0", &[(60.0, 50.0, "one"), (240.0, 130.0, "two"), (20.0, 20.0, "nothing")]),
        ("flat", "position:absolute;left:0;top:0;width:100px;transform:scale(0)", &[(50.0, 24.0, "nothing"), (10.0, 10.0, "nothing")]),
        // One item high, cut and scrolled by it: the second item where the first is laid out.
        ("scrolled", "position:absolute;left:0;top:0;width:100px;height:24px;overflow:auto;transform:translate(50px,40px)", &[(60.0, 50.0, "two"), (60.0, 70.0, "nothing"), (10.0, 10.0, "nothing")]),
        ("cut", "position:absolute;left:0;top:0;width:100px;height:24px;overflow:hidden;transform:translate(50px,40px)", &[(60.0, 50.0, "one"), (60.0, 70.0, "nothing")]),
    ];
    let mut wrong = Vec::new();
    for (name, css, points) in cases {
        let mut opened = open(&format!("transformed-{name}"), &format!("<div id=around style='{css}'>{items}</div><a href=#x id=after style='position:absolute;left:350px;top:270px;width:50px;height:30px'></a>"));
        if name == "scrolled" {
            let around = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("around")).unwrap();
            opened.view.doc.scroll(around, 0.0, 24.0);
            opened.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        }
        for &(x, y, expected) in points.iter().chain(&[(360.0, 280.0, "after")]) {
            let got = found(&opened.view, x, y);
            if got != [expected; 3] {
                wrong.push(format!("{name} at ({x}, {y}): {got:?}, not {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The pointer in a dialog centred by a transformation, in the window or in the page: its button's :hover and :active, and
/// the focus of a press, are for what is drawn under the pointer, and nothing is where the dialog is laid out.
#[test]
fn a_centred_dialog_hears_the_pointer_where_it_is_drawn() {
    use crate::{Pointer, PointerKind};
    for position in ["fixed", "absolute"] {
        // Laid out from (200, 150) on, 200 x 48; drawn at (100, 126).
        let body = format!(
            "<style>#dialog * {{ display: block; box-sizing: border-box; margin: 0; border: 0; padding: 0; width: 200px; height: 24px }} #b {{ background: #eee }} #b:hover {{ background: #0f0 }} #b:active {{ background: #00f }}</style>\
             <div id=dialog style='position:{position};left:50%;top:50%;transform:translate(-50%,-50%)'><button id=b></button><input id=i></div>"
        );
        let mut opened = open(&format!("dialog-{position}"), &body);
        let view = &mut opened.view;
        let node = |view: &View, name: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap();
        let (button, field) = (node(view, "b"), node(view, "i"));
        let point = |view: &mut View, kind: PointerKind, x: f32, y: f32| {
            view.pointer(&mut FakeHost, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
            view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            (view.page.nodes[button].style.rgba(), view.doc.focused().0)
        };
        const REST: u32 = 0xEEEEEEFF;
        assert_eq!(point(view, PointerKind::Move, 350.0, 160.0), (REST, None), "{position}: where it is laid out");
        assert_eq!(point(view, PointerKind::Down, 350.0, 160.0), (REST, None), "{position}: pressed there");
        point(view, PointerKind::Up, 350.0, 160.0);
        assert_eq!(point(view, PointerKind::Move, 110.0, 130.0), (0x00FF00FF, None), "{position}: hovered");
        assert_eq!(point(view, PointerKind::Down, 110.0, 130.0), (0x0000FFFF, Some(button)), "{position}: pressed");
        assert_eq!(point(view, PointerKind::Up, 110.0, 130.0).0, 0x00FF00FF, "{position}: let go");
        assert_eq!(point(view, PointerKind::Down, 290.0, 170.0), (REST, Some(field)), "{position}: the field under it");
        point(view, PointerKind::Up, 290.0, 170.0);
    }
}

/// A click on a label gives its control the focus, and checks a box (Chromium 152); one of nothing takes it away.
#[test]
fn a_label_gives_its_control_the_focus() {
    use crate::{Pointer, PointerKind};
    let mut opened = open(
        "labels",
        "<style>label { display: block; height: 20px } input { display: block; margin: 0; height: 20px }</style>\
         <label for=field>Name</label><label>Mail <b><input id=mail></b></label><label><input type=checkbox id=box> Yes</label><label for=none>Nothing</label><input id=field>",
    );
    let view = &mut opened.view;
    let node = |view: &View, name: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap();
    let (field, mail, checkbox) = (node(view, "field"), node(view, "mail"), node(view, "box"));
    let labels: Vec<usize> = (0..view.page.nodes.len()).filter(|&n| view.page.nodes[n].tag.as_deref() == Some("label")).collect();
    let click = |view: &mut View, label: usize| {
        let at = view.doc.box_of(labels[label]).unwrap();
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            view.pointer(&mut FakeHost, Pointer { kind, x: at.x as f32 + 2.0, y: at.y as f32 + 3.0, button: 0, notches: 0.0, shift: false });
            view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        }
        (view.doc.focused().0, view.page.nodes[checkbox].checked)
    };
    assert_eq!(click(view, 0), (Some(field), false));
    assert_eq!(click(view, 1), (Some(mail), false));
    assert_eq!(click(view, 3), (None, false));
    assert!(click(view, 2).1);
}

/// A clip takes a box from the pointer, unlike an opacity of 0 (Chromium 152's `elementFromPoint`): one cut to nothing, all
/// it holds too, whatever its own look (google.com's « skip to the content » link over the button of its side panel);
/// one cut to a shape, outside the shape.
#[test]
fn a_box_cut_away_by_a_clip_is_not_found() {
    let over = |style: &str, inner: &str| {
        format!("<a href=#ok id=under style='width:200px;height:100px'></a><a href=#x id=over style='display:block;position:absolute;left:0;top:0;width:200px;height:100px;{style}'>{inner}</a>")
    };
    let o = open("clip-none", &over("opacity:0", ""));
    all(&o.view, 60.0, 50.0, "over");
    for (tag, style) in [("rect", "clip:rect(1px,1px,1px,1px)"), ("zero", "clip:rect(0 0 0 0)"), ("inset", "clip-path:inset(50%)")] {
        let o = open(tag, &over(style, "<b id=in style='display:block;height:100px;pointer-events:auto;visibility:visible'></b>"));
        all(&o.view, 60.0, 50.0, "under");
    }
    // (A box in the flow: `clip` is for a positioned one.)
    let o = open("clip-static", "<a href=#x id=over style='width:200px;height:100px;clip:rect(0 0 0 0)'></a>");
    all(&o.view, 60.0, 50.0, "over");
    for (tag, shape, inside, outside) in [
        ("shape-inset", "inset(0 100px 0 0)", (60.0, 50.0), (150.0, 50.0)),
        ("shape-circle", "circle(40px)", (100.0, 80.0), (60.0, 80.0)),
        ("shape-ellipse", "ellipse(50% 25%)", (20.0, 50.0), (20.0, 70.0)),
        ("shape-polygon", "polygon(0 0, 100% 0, 0 100%)", (60.0, 30.0), (150.0, 70.0)),
    ] {
        let o = open(tag, &over(&format!("clip-path:{shape}"), "<b id=in style='display:block;height:100px'></b>"));
        all(&o.view, outside.0, outside.1, "under");
        assert_ne!(found(&o.view, inside.0, inside.1)[0], "under", "{shape}");
        assert_ne!(found(&o.view, inside.0, inside.1)[1], "under", "{shape}");
    }
}

/// A fixed box is out of the clip of a box of no height, painted and hit over the page (Chromium 152's
/// `elementFromPoint`; Google's consent dialog); a box in it that is not fixed is clipped away, and takes no click.
#[test]
fn a_fixed_box_inside_an_empty_overflow_clip_takes_the_click_and_the_rest_does_not() {
    let o = open("empty-clip", "<a href=#ok id=search style='width:200px;height:60px'></a>\
        <div style='height:0;overflow:hidden'><div style='position:fixed;left:0;top:0;width:400px;height:300px;z-index:99'>\
        <a id=dialog href=#blocked style='width:400px;height:300px'></a></div></div>");
    all(&o.view, 60.0, 20.0, "dialog");
    // The clip of a box with room, away from the fixed box, holds it no more; the fixed box itself takes the pointer.
    let o = open("small-clip", "<a href=#ok id=search style='width:200px;height:60px'></a>\
        <div style='height:10px;overflow:hidden'><a id=dialog href=#blocked style='position:fixed;left:0;top:0;width:400px;height:300px;z-index:99'></a></div>");
    all(&o.view, 60.0, 20.0, "dialog");
    let o = open("empty-clip-relative", "<a href=#ok id=search style='width:200px;height:60px'></a>\
        <div style='height:0;overflow:hidden;position:relative'><div style='position:absolute;left:0;top:-60px;width:400px;height:300px;z-index:99'>\
        <a id=menu href=#other style='width:400px;height:300px'></a></div></div>");
    all(&o.view, 60.0, 20.0, "search");
}

#[test]
fn a_fixed_box_of_negative_z_index_is_under_its_contexts_content_for_every_hit_test() {
    if !fonts() {
        return;
    }
    let o = open("menu", MENU);
    // The menu's items, painted over the box; beside the menu, the box (its context is over the rest of the page).
    all(&o.view, 100.0, 72.0, "one");
    all(&o.view, 100.0, 98.0, "two");
    all(&o.view, 300.0, 200.0, "block");
    all(&o.view, 20.0, 20.0, "block");
}

#[test]
fn the_context_of_the_box_is_any_stacking_context_and_its_own_background_is_under_the_box() {
    if !fonts() {
        return;
    }
    // H1, H2: a context made by an opacity or a transformation: the text outside it, under the box.
    let o = open("h1", "<p id=other style='height:100px;margin:0;background:#eee'>text</p><div id=ctx style='opacity:0.9'><a href=#x id=block></a></div>");
    all(&o.view, 50.0, 50.0, "block");
    // The same with the text after the context in tree order (found first from the scene's end): under the box too.
    let o = open("h1b", "<div id=ctx style='opacity:0.9'><a href=#x id=block></a></div><p id=other style='height:100px;margin:0;background:#eee'>text</p>");
    all(&o.view, 50.0, 50.0, "block");
    // H3: the context's own background (painted, as large as the window) is under the box; its menu over it.
    let o = open(
        "h3",
        "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:400px;height:300px;background:#eee'><a href=#x id=block></a><div id=menu style='width:100px;background:white'><a href=#x class=item id=one>One</a></div></div>",
    );
    all(&o.view, 300.0, 200.0, "block");
    all(&o.view, 20.0, 10.0, "one");
}

#[test]
fn a_box_of_a_lower_z_index_in_the_context_is_under_the_box_and_one_of_the_same_before_it_too() {
    if !fonts() {
        return;
    }
    // H4: z-index -5, under the box's -1.
    let o = open(
        "h4",
        "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><a href=#x id=block></a><a href=#x id=deeper style='position:absolute;z-index:-5;left:0;top:0;width:200px;height:200px;background:red'></a></div>",
    );
    all(&o.view, 50.0, 50.0, "block");
    // The same z-index: the later in tree order is over the other.
    let o = open(
        "same",
        "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><a href=#x id=before style='position:absolute;z-index:-1;left:0;top:0;width:200px;height:200px;background:red'></a><a href=#x id=block></a><a href=#x id=after style='position:absolute;z-index:-1;left:0;top:220px;width:200px;height:50px;background:green'></a></div>",
    );
    all(&o.view, 50.0, 50.0, "block");
    all(&o.view, 50.0, 240.0, "after");
    // A higher z-index (0): over the box.
    let o = open(
        "higher",
        "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><a href=#x id=block></a><a href=#x id=higher style='position:absolute;z-index:0;left:0;top:0;width:200px;height:200px;background:red'></a></div>",
    );
    all(&o.view, 50.0, 50.0, "higher");
}

#[test]
fn what_cannot_take_the_pointer_or_is_clipped_leaves_it_to_the_box() {
    if !fonts() {
        return;
    }
    let ctx = "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><a href=#x id=block></a>";
    // H5, H6: pointer-events: none, visibility: hidden.
    let o = open("h5", &format!("{ctx}<div id=menu style='width:100px;background:white;pointer-events:none'><a href=#x class=item id=one>One</a></div></div>"));
    all(&o.view, 20.0, 10.0, "block");
    let o = open("h6", &format!("{ctx}<div id=menu style='width:100px;background:white;visibility:hidden'><a href=#x class=item id=one>One</a></div></div>"));
    all(&o.view, 20.0, 10.0, "block");
    // H7: opacity 0 takes it.
    let o = open("h7", &format!("{ctx}<div id=menu style='width:100px;background:white;opacity:0'><a href=#x class=item id=one>One</a></div></div>"));
    all(&o.view, 20.0, 10.0, "one");
    // H8: under a clip of 10 pixels: inside it, the item; below it, the box.
    let o = open(
        "h8",
        &format!("{ctx}<div id=clip style='overflow:hidden;width:100px;height:10px'><div id=menu style='width:100px;background:white'><a href=#x class=item id=one>One</a><a href=#x class=item id=two>Two</a></div></div></div>"),
    );
    all(&o.view, 20.0, 5.0, "one");
    all(&o.view, 20.0, 40.0, "block");
}

#[test]
fn other_fixed_boxes_keep_their_place() {
    if !fonts() {
        return;
    }
    // A fixed box of z-index 0 over the page: found first, as before.
    let o = open("zero", "<p id=text style='margin:0;height:100px'>text</p><a href=#x id=toast style='position:fixed;left:0;top:0;width:200px;height:200px;z-index:0;background:#333'></a>");
    all(&o.view, 50.0, 50.0, "toast");
    // A fixed submenu in the box's context, before the box in tree order: over the box.
    let o = open(
        "sub",
        "<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><div id=sub style='position:fixed;left:150px;top:0;width:100px;height:50px;background:white'><a href=#x class=item id=subitem>Sub</a></div><a href=#x id=block></a></div>",
    );
    all(&o.view, 200.0, 10.0, "subitem");
    all(&o.view, 100.0, 100.0, "block");
    // A fixed box over everything after the context: found first.
    let o = open("toast", &format!("{MENU}<a href=#x id=toast style='position:fixed;right:0;bottom:0;width:120px;height:40px;background:#333;z-index:3000'></a>"));
    all(&o.view, 380.0, 290.0, "toast");
}

#[test]
fn on_a_scrolled_page_the_menu_is_found_where_the_scroll_leaves_it() {
    if !fonts() {
        return;
    }
    let mut o = open(
        "scrolled",
        "<div style='height:2000px'></div><div id=ctx style='position:absolute;z-index:5;left:50px;top:500px;width:0;height:0'><div id=sub style='position:fixed;left:250px;top:10px;width:100px;height:40px;background:white'><a href=#x class=item id=subitem>Sub</a></div><a href=#x id=block></a><div id=menu style='width:200px;background:white'><a href=#x class=item id=one>One</a></div></div>",
    );
    o.view.set_scroll_y(450.0);
    let mut list = DrawList::new();
    o.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    // The item at page y 500 to 524: window y 50 to 74.
    all(&o.view, 100.0, 60.0, "one");
    all(&o.view, 100.0, 200.0, "block");
    // A fixed submenu in the context, where the window has it (not where the scroll would leave it).
    all(&o.view, 300.0, 20.0, "subitem");
}

#[test]
fn many_nodes_in_the_box_cost_one_look_each() {
    if !fonts() || cfg!(debug_assertions) {
        return;
    }
    // The audit's F1: leaves at the bottom of a chain of positioned boxes in the box, the point beside the menu: 36 ms a
    // node_at at depth 400 and 10,000 leaves (main 0.01 ms).
    let (depth, leaves) = (120usize, 10000usize); // (main refuses more than 128 nested levels under a positioned box)
    let mut body = String::from("<div id=ctx style='position:absolute;z-index:5;left:0;top:0;width:0;height:0'><a href=#x id=block>");
    for _ in 0..depth {
        body.push_str("<div style='position:absolute;left:0;top:0;width:400px;height:300px'>");
    }
    for _ in 0..leaves {
        body.push_str("<i style='position:absolute;left:0;top:0;width:400px;height:300px;background:rgba(0,0,0,0.01)'></i>");
    }
    for _ in 0..depth {
        body.push_str("</div>");
    }
    body.push_str("</a><div id=menu style='width:100px;background:white'><a href=#x class=item id=one>One</a></div></div>");
    let o = open("cost", &body);
    // The fastest of seven rounds (3 hit tests each): a busy machine slows some rounds, never all of them, whereas a
    // hit test that looks at every leaf at every level (36 ms) is slow in every one.
    let mut each = f64::MAX;
    for _ in 0..7 {
        let start = std::time::Instant::now();
        // (A leaf of the box, the nearest with an id that reacts to the pointer being the box.)
        assert_eq!(found(&o.view, 300.0, 200.0), ["i", "i", "block"]);
        each = each.min(start.elapsed().as_secs_f64() * 1000.0 / 3.0);
    }
    eprintln!("cost: depth {depth}, leaves {leaves}: {each:.2} ms a hit test");
    // (5 ms measured, the regression 36 ms: the bound sits between, with room for a slower machine.)
    assert!(each < 15.0, "{each:.2} ms a hit test");
}

/// What `node_at` and `deepest_at` (a script's pointer events, the iframe a pointer goes to) find at a point.
#[track_caller]
fn both(view: &View, x: f32, y: f32, expected: &str) {
    let got = [name_of(view, view.node_at(x, y)), name_of(view, view.deepest_at(x, y))];
    assert_eq!(got, [expected, expected], "node_at, deepest_at at ({x}, {y})");
}

// The cases below hold no text: they need no font and run everywhere.

#[test]
fn a_fixed_box_of_a_higher_z_index_earlier_in_the_tree_takes_the_pointer() {
    // VS Code's: the dialog asking to trust an extension's publisher (fixed, z-index 2575, its block as large as the
    // window) and, after it in the tree, the README's webview overlay (fixed, z-index 2, letting the pointer through
    // but over its content): the dialog is painted over the webview, its button and its block take the pointer.
    let o = open(
        "trust",
        "<div id=workbench style='position:relative;z-index:1;width:400px;height:300px'>\
         <div id=dialog style='position:fixed;left:0;top:0;width:100%;height:100%;z-index:2575'>\
         <a href=#x id=cancel style='position:absolute;left:100px;top:100px;width:80px;height:30px;background:#06c'></a></div>\
         <div id=overlay style='position:fixed;left:0;top:0;width:300px;height:200px;z-index:2;pointer-events:none'>\
         <a href=#x id=webview style='position:absolute;left:50px;top:50px;width:200px;height:120px;z-index:2;pointer-events:auto;background:#357'></a></div></div>",
    );
    all(&o.view, 110.0, 110.0, "cancel");
    both(&o.view, 60.0, 60.0, "dialog");
    both(&o.view, 350.0, 250.0, "dialog");
}

#[test]
fn boxes_are_found_in_the_order_they_are_painted_not_in_tree_order() {
    // A positioned box over an in-flow box after it in the tree.
    let o = open(
        "positioned",
        "<a href=#x id=over style='position:absolute;left:0;top:0;width:200px;height:100px;background:red'></a><a href=#x id=flow style='height:100px;background:green'></a>",
    );
    all(&o.view, 50.0, 50.0, "over");
    // Of two positioned boxes, the higher z-index, earlier in the tree; of the same, the later.
    let o = open(
        "z",
        "<a href=#x id=high style='position:absolute;z-index:3;left:0;top:0;width:200px;height:200px;background:red'></a>\
         <a href=#x id=low style='position:absolute;z-index:1;left:0;top:0;width:300px;height:300px;background:green'></a>\
         <a href=#x id=same style='position:absolute;z-index:3;left:150px;top:0;width:100px;height:100px;background:blue'></a>",
    );
    all(&o.view, 50.0, 50.0, "high");
    all(&o.view, 160.0, 50.0, "same");
    all(&o.view, 250.0, 250.0, "low");
    // A box of negative z-index is under the in-flow content of its context, its parent included.
    let o = open(
        "negative",
        "<div id=parent style='height:200px;background:#eee'><a href=#x id=under style='position:absolute;z-index:-1;left:0;top:0;width:300px;height:300px;background:red'></a></div>",
    );
    both(&o.view, 50.0, 50.0, "parent");
    both(&o.view, 50.0, 250.0, "under");
    // A z-index inside a context is weighed within that context only: the later context of z-index 2 is over all of
    // the earlier one of z-index 1, whatever the z-indices inside it.
    let o = open(
        "contexts",
        "<div id=first style='position:absolute;z-index:1;left:0;top:0;width:300px;height:300px'><a href=#x id=deep style='position:absolute;z-index:999;left:0;top:0;width:200px;height:200px;background:red'></a></div>\
         <div id=second style='position:absolute;z-index:2;left:100px;top:100px;width:200px;height:200px;background:green'><a href=#x id=inside style='display:block;width:50px;height:50px;background:blue'></a></div>",
    );
    all(&o.view, 50.0, 50.0, "deep");
    all(&o.view, 120.0, 120.0, "inside");
    both(&o.view, 180.0, 180.0, "second");
}

/// The index in the draw list of the last item of colour `rgba` (0xRRGGBBAA).
fn last_of(list: &DrawList, rgba: u32) -> Option<usize> {
    list.items.iter().rposition(|i| i.rgba == rgba)
}

#[test]
fn a_fixed_box_in_a_scrolling_positioned_box_is_painted_in_tree_order_among_its_positioned_boxes() {
    // Discord's login: a fixed artwork first in a positioned box that scrolls (`overflow: auto`), then a relative logo
    // and an absolute wrapper holding the form. Painted from the root, the artwork went over both.
    let page = "<!doctype html><html><head><style>body { margin: 0 } #bg { position: relative; overflow: auto; min-height: 100vh; width: 100vw } #art { position: fixed; left: 0; top: 0; width: 100%; height: 100%; background: #ff0000 } #logo { position: relative; left: 10px; top: 10px; width: 50px; height: 20px; background: #00ff00 } #wrap { position: absolute; left: 0; top: 0; width: 100%; height: 100% } #form { margin: 100px; width: 100px; height: 50px; background: #0000ff }</style></head><body><div id=bg><div id=art></div><div id=logo></div><div id=wrap><div id=form></div></div></div><div id=over style='position:fixed;left:0;top:0;width:5px;height:5px;background:#ffff00'></div></body></html>";
    let dir = std::env::temp_dir().join(format!("lf-fixed-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    let art = last_of(&list, 0xFF00_00FF).expect("the artwork drawn");
    let logo = last_of(&list, 0x00FF_00FF).expect("the logo drawn");
    let form = last_of(&list, 0x0000_FFFF).expect("the form drawn");
    let over = last_of(&list, 0xFFFF_00FF).expect("the later fixed box drawn");
    assert!(art < logo && art < form, "the artwork under the logo and the form: {art} {logo} {form}");
    assert!(over > form, "a fixed box after them in the tree, over them");
    // Found as painted: the form over the artwork, and beside it the wrapper (transparent, over the artwork too).
    assert_eq!(name_of(&opened.view, opened.view.node_at(150.0, 120.0)), "form");
    assert_eq!(name_of(&opened.view, opened.view.node_at(300.0, 250.0)), "wrap");
}

/// A positioned box that draws nothing itself still paints the fixed boxes hoisted to it: once each, over what is before
/// the box in the tree and under what is after, whatever the box clips (Google's consent dialog is in such a box; none
/// was drawn).
#[cfg(feature = "inspector")]
#[test]
fn a_fixed_box_in_a_positioned_box_that_draws_nothing_is_painted_once_and_in_order() {
    let fixed = "<div style='position:fixed;left:0;top:0;width:100px;height:100px;background:#ff0000'></div>";
    for (tag, around) in [
        ("empty", format!("<div style='position:relative'>{fixed}</div>")),
        ("clip", format!("<div style='position:relative;overflow:hidden'>{fixed}</div>")),
        ("in-flow", format!("<div style='position:relative;overflow:hidden'><p style='margin:0'>{fixed}</p></div>")),
        ("absolute", format!("<div style='position:absolute;width:0;height:0'>{fixed}</div>")),
        ("two", format!("<div style='position:relative;overflow:hidden'><div style='position:relative'>{fixed}</div></div>")),
        ("context", format!("<div style='position:relative;overflow:hidden;z-index:0'><div style='position:relative'>{fixed}</div></div>")),
        ("raised", format!("<div style='position:relative'><div style='position:relative;z-index:0'>{}</div></div>", fixed.replace("left", "z-index:4;left"))),
    ] {
        let mut o = open(&format!("hoisted-{tag}"), &format!(
            "<div style='position:relative;width:200px;height:50px;background:#00ff00'></div>{around}\
             <div style='position:absolute;left:0;top:0;width:50px;height:50px;background:#0000ff'></div>"
        ));
        let mut list = DrawList::new();
        o.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        let drawn: Vec<u32> = list.items.iter().map(|i| i.rgba).filter(|c| [0xFF00_00FF, 0x00FF_00FF, 0x0000_FFFF].contains(c)).collect();
        assert_eq!(drawn, [0x00FF_00FF, 0xFF00_00FF, 0x0000_FFFF], "{tag}");
        // No clip cuts it.
        let seen: Vec<u32> = crate::inspect::items_at(&list, 75.0, 75.0).iter().map(|&(i, _, _)| list.items[i].rgba).collect();
        assert_eq!(seen.first(), Some(&0xFF00_00FF), "{tag}: {seen:x?}");
    }
}

/// Boxes one in the other, each drawn in parts (turned, and broken by the columns): each takes a point back through its parts
/// once a search, from what the one around it answered, and at 64 places at most: 120 of them look at no more than 128
/// fragments each a search (from the page in each time, it was 2,638).
#[test]
fn a_point_goes_back_through_each_of_the_boxes_in_parts_once() {
    // (An unoptimized build's frames are large.)
    let size = if cfg!(debug_assertions) { 64 << 20 } else { 2 << 20 };
    std::thread::Builder::new().stack_size(size).spawn(deep_boxes_in_parts).unwrap().join().unwrap();
}

fn deep_boxes_in_parts() {
    let asked = |depth: usize| {
        let body = format!(
            "<div style='columns:4;column-gap:4px;column-fill:auto;width:396px;height:40px'>{}<p style='margin:0;height:140px;background:#c00'></p>{}</div>",
            "<div style='transform:rotate(1deg)'>".repeat(depth),
            "</div>".repeat(depth)
        );
        let o = open(&format!("parts-{depth}"), &body);
        crate::view::PARTS_ASKED.with(|asked| asked.set(0));
        let mut found = 0;
        for x in 0..20 {
            found += usize::from(o.view.hit_test_page(x as f32 * 20.0 + 5.0, 21.0, &|_| true).is_some());
        }
        assert!(found > 0, "{depth} boxes: nothing found");
        crate::view::PARTS_ASKED.with(std::cell::Cell::get)
    };
    for depth in [40, 120] {
        let looks = asked(depth);
        eprintln!("fragments looked at by 20 searches in {depth} boxes: {looks}");
        assert!(looks > 0 && looks <= 20 * depth * 128, "{depth} boxes: {looks}");
    }
}

/// A script that asks where a sticky box is as the page scrolls is told where it is held, before any frame has it there;
/// a box fixed in the window that is in it, where the window has it, when the page changed since that frame.
#[test]
fn a_sticky_box_is_where_the_scroll_has_it_at_once() {
    let mut o = open("sticky-now", "<div style='height:3000px;padding-top:200px'><div id=held style='position:sticky;top:10px;height:50px'><svg id=drawn width=20 height=20></svg><svg id=still width=9 height=9 style='position:fixed;top:5px'></svg></div></div>");
    let top = |view: &mut View, id: &str| {
        let n = (0..view.page.nodes.len()).find(|&n| view.page.nodes[n].name.as_deref() == Some(id)).unwrap();
        view.ensure_viewport_layout();
        view.doc.box_of(n).unwrap().y as f32 + view.shift(Some(n))
    };
    assert_eq!((top(&mut o.view, "held"), top(&mut o.view, "drawn")), (200.0, 200.0));
    for (scroll, held) in [(100.0, 100.0), (700.0, 10.0), (1500.0, 10.0), (0.0, 200.0)] {
        o.view.set_scroll_y(scroll);
        o.view.fixed.take();
        assert_eq!((top(&mut o.view, "held"), top(&mut o.view, "drawn")), (held, held), "scrolled to {scroll}");
        assert_eq!(top(&mut o.view, "still"), 5.0, "scrolled to {scroll}");
    }
}

/// A box fixed in the window that is in a sticky one is where the window has it, however far the sticky one was moved to stay
/// in its place: one in a track laid from its bottom, above the page (animejs.com's lines were drawn 61,232 px down).
#[test]
fn a_fixed_box_in_a_sticky_one_that_moved_stays_in_the_window() {
    let mut o = open(
        "fixed-in-stuck",
        "<div style='height:1000px'></div><div style='position:relative;height:0'><div style='position:absolute;bottom:-50px;left:0;width:300px;height:3000px'>\
         <div id=held style='position:sticky;top:0;height:100px'><div style='position:absolute;left:0;top:0'><svg id=still width=9 height=9 style='position:fixed;top:5px;left:0'></svg></div></div></div></div><div style='height:3000px'></div>",
    );
    for scroll in [0.0, 700.0] {
        o.view.set_scroll_y(scroll);
        o.view.ensure_viewport_layout();
        let top = |id: &str| {
            let n = (0..o.view.page.nodes.len()).find(|&n| o.view.page.nodes[n].name.as_deref() == Some(id)).unwrap();
            o.view.doc.box_of(n).unwrap().y as f32 + o.view.shift(Some(n))
        };
        assert_eq!((top("held"), top("still")), (0.0, 5.0), "scrolled to {scroll}");
    }
}

/// The core is asked where its columns broke a box for those in columns alone.
#[test]
fn a_box_in_no_columns_is_not_asked_of_the_core() {
    let asked = |tag: &str, style: &str, more: &str| {
        let pile = "<i style='position:absolute;left:0;top:0;width:300px;height:200px'></i>".repeat(300);
        let o = open(tag, &format!("<div id=pile style='{style}'>{pile}</div>{more}"));
        crate::document::BOXES_ASKED.with(|asked| asked.set(0));
        assert_eq!(name_of(&o.view, o.view.deepest_at(100.0, 100.0)), "i", "{tag}");
        crate::document::BOXES_ASKED.with(std::cell::Cell::get)
    };
    assert_eq!(asked("pile", "", ""), 0);
    assert_eq!(asked("pile-break", "break-inside:avoid", ""), 0);
    assert_eq!(asked("pile-beside", "", "<p style='columns:2'></p>"), 0);
    assert!(asked("pile-columns", "columns:2", "") >= 300);
}
