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

/// An animation of no duration has its start until its delay is over, then its end, as its fill keeps them.
#[test]
fn an_animation_of_no_duration_gives_its_ends() {
    check("ends", &[
        ("animation:a 0s", 10.0),
        ("animation:a 0s forwards", 100.0),
        ("animation:a 0s both", 100.0),
        ("animation:a 0s backwards", 10.0),
        ("animation:a 0s 5s both", 0.0),
        ("animation:a 0s 5s forwards", 10.0),
        ("animation:a 0s -5s both", 100.0),
        ("animation:a 0s both infinite", 100.0),
        ("animation:a 0s both reverse", 0.0),
        ("animation:a 0s both alternate 2", 0.0),
        ("animation:a 0s both 1.5", 80.234),
        ("animation:a 0s both 0", 0.0),
        ("animation:a 1s both 0", 0.0),
        ("animation:a 0s both paused", 100.0),
        ("animation:b 0s both", 10.0),
        ("animation:c 0s both", 10.0),
        ("animation:b 0s both reverse", 20.0),
        // (Not alike: `animation:a 0s both,b 0s both` is 100 wide in Chromium, the end that `b` does not give being what `a`
        // makes of the box; 10 here, the box's own.)
        ("animation:b both", 10.0),
    ]);
    let mut view = open("ends-font", "<p id=p style='animation:m both;margin:0;font:16px/1.5 Arial'>abc</p>");
    let node = named(&view, "p");
    assert_eq!(view.box_shown(node).unwrap()[3], 45.0);
}

/// What fades in is shown when a page takes the time of its animations away.
#[test]
fn what_fades_in_is_shown_without_its_animation_s_time() {
    let view = open("fades", "<p id=p style='opacity:0;animation:o 1s forwards;animation-duration:0s'>abc</p>");
    assert_eq!(view.page.nodes[named(&view, "p")].group_opacity, Some(1.0));
}

/// A step function does not make its first step while the animation waits (CSS Easing 1 §3.1.1, the before flag).
#[test]
fn a_waiting_animation_is_before_its_first_step() {
    check("steps", &[
        ("animation:a 10s 5s steps(1,start) backwards", 0.0),
        ("animation:a 10s 5s steps(2,jump-both) both", 0.0),
        ("animation:a 10s 5s steps(4,end) both", 0.0),
        ("animation:a 10s 5s steps(4,start) both reverse", 100.0),
        ("animation:a 10s -10s steps(2,start) both", 100.0),
        ("animation:a 10s -5s steps(2,start) both paused", 100.0),
    ]);
}
