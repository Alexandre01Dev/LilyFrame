//! The names a page makes (animations, containers, areas and lines of a grid, anchors, custom properties) tell capitals
//! from small letters (CSS Values 4 §4.2): each box where Chromium 152 has it (24 December 2026). Until then the value of
//! a property was read in small letters whole: `animation: fadeIn 1s` found no `@keyframes fadeIn` and never ran.
use lilyframe_host::view::View;

const PAGE: &str = r#"<!doctype html><meta charset=utf-8><style>
body{margin:0} .t{position:relative;width:400px;height:30px} .t>*{display:inline-block}
@keyframes Foo{from,to{width:111px}} @keyframes foo{from,to{width:222px}} @keyframes Linear{from,to{width:99px}}
#k1{animation:Foo 1s infinite} #k2{animation:foo 1s infinite} #k3{ANIMATION:1S INFINITE Foo} #k4{animation-name:"Foo";animation-duration:1s;animation-iteration-count:infinite} #k5{animation:Foo 1s infinite,foo 1s infinite Paused} #k6{animation:Foo 1s 0s EASE Both}
#c1{container:Box / Inline-Size;width:300px} #c2{container-name:box;container-type:inline-size;width:300px} @container Box (min-width:1px){.in{width:77px!important}} @container box (min-width:1px){.in{height:9px!important}} .in{display:block;width:20px;height:5px}
.g{display:grid;width:400px} .g>*{height:5px} #g{grid-template-areas:"Side side Main";grid-template-columns:50px 60px 70px} #g1{grid-area:Side} #g2{grid-area:side} #g3{grid-column:Main-start / Main-end}
#h{grid-template-columns:[Aa] 30px [aa] 40px [Bb] 50PX [end]} #h1{grid-column:Aa / Bb} #h2{grid-column:aa / Bb} #h3{grid-column:Bb / END} #h4{grid-column:SPAN 2 / Bb}
.an{position:absolute;width:10px;height:5px} #a1{anchor-name:--Foo;left:50px} #a2{anchor-name:--foo;left:90px} #a3{position:absolute;width:5px;height:5px;left:Anchor(--Foo Right)} #a4{position:absolute;width:5px;height:5px;position-anchor:--foo;left:anchor(right)}
</style>
<div class=t><i id=k1></i></div><div class=t><i id=k2></i></div><div class=t><i id=k3></i></div><div class=t><i id=k4></i></div><div class=t><i id=k5></i></div><div class=t><i id=k6></i></div>
<div id=c1><b class=in id=i1></b></div><div id=c2><b class=in id=i2></b></div>
<div class=g id=g><i id=g1></i><i id=g2></i><i id=g3></i></div><div class=g id=h><i id=h1></i><i id=h2></i><i id=h3></i><i id=h4></i></div>
<div class=t><i class=an id=a1></i><i class=an id=a2></i><i id=a3></i><i id=a4></i></div>"#;

/// Each box's left and width in Chromium 152.
const CHROMIUM: &[(&str, f64, f64)] = &[
    ("k1", 0.0, 111.0), ("k2", 0.0, 222.0), ("k3", 0.0, 111.0), ("k4", 0.0, 111.0), ("k5", 0.0, 222.0), ("k6", 0.0, 111.0),
    ("i1", 0.0, 77.0), ("i2", 0.0, 20.0),
    ("g1", 0.0, 50.0), ("g2", 50.0, 60.0), ("g3", 110.0, 70.0),
    ("h1", 0.0, 70.0), ("h2", 30.0, 40.0), ("h3", 70.0, 330.0), ("h4", 0.0, 70.0),
    ("a3", 60.0, 5.0), ("a4", 100.0, 5.0),
];

#[test]
fn a_name_is_not_the_same_in_capitals() {
    let dir = std::env::temp_dir().join(format!("lf-page-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.motion_virtual_clock = true;
    view.lay_out_in_motion(1000.0, 1000.0).unwrap();
    let mut wrong = Vec::new();
    for &(id, left, width) in CHROMIUM {
        let node = view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap();
        let found = view.box_shown(node).expect("its box");
        if (found[0] - left).abs() > 0.05 || (found[2] - width).abs() > 0.05 {
            wrong.push(format!("{id}: found {} wide at {}, {width} at {left} in Chromium", found[2], found[0]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
