//! CSS animations at the first frame of their page: what each gives a box's width, as Chromium 152 does.
use lilyframe_host::view::View;

/// The page at its first frame.
fn open(name: &str, content: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-animation-times-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let style = "body{margin:0}@keyframes a{0%{width:0}100%{width:100px}}@keyframes b{from{width:20px}}@keyframes c{40%{width:60px}}\
        @keyframes m{from,to{font-size:30px}}@keyframes o{to{opacity:1}}\
        i{display:block;width:10px;height:5px;animation:a 4s linear paused}";
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style>{content}")).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.motion_virtual_clock = true;
    view.lay_out_in_motion(1000.0, 1000.0).unwrap();
    view
}

fn named(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap()
}

/// The box of each style is as wide as told, to a twentieth of a pixel.
fn check(name: &str, told: &[(&str, f64)]) {
    let content: String = told.iter().enumerate().map(|(k, (style, _))| format!("<i id=n{k} style=\"{style}\"></i>")).collect();
    let mut view = open(name, &content);
    let mut wrong = Vec::new();
    for (k, (style, width)) in told.iter().enumerate() {
        let node = named(&view, &format!("n{k}"));
        let found = view.box_shown(node).unwrap()[2];
        if (found - width).abs() > 0.05 {
            wrong.push(format!("{style}: found {found}, told {width}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A delay or a duration given by a math function, with a custom property or not, in the shorthand or not.
#[test]
fn a_time_may_be_a_calculation() {
    check("math", &[
        ("animation-delay:calc(1 * -1s)", 25.0),
        ("--i:3;animation-delay:calc(var(--i) * -250ms)", 18.75),
        ("animation:a 2s calc(-.1s * 5) linear paused", 25.0),
        ("animation:a calc(1s + 1s) -1s linear paused", 50.0),
        ("animation-delay:max(-3s,-2000ms)", 50.0),
        ("animation-duration:calc(-2s);animation-fill-mode:both", 100.0),
    ]);
}
