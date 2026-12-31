//! CSS animations at the first frame of their page: what each gives a box's width, as Chromium 152 does.
use lilyframe_host::view::View;

/// The page at its first frame.
fn open(name: &str, content: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-animation-times-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let style = "body{margin:0}@keyframes a{0%{width:0}100%{width:100px}}@keyframes b{from{width:20px}}@keyframes c{40%{width:60px}}\
        @keyframes m{from,to{font-size:30px}}@keyframes o{to{opacity:1}}\
        @keyframes w{0%{width:calc(10px + 10%)}100%{width:80%}}@keyframes x{0%{width:20%}100%{width:100px}}\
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
        ("animation:a 0s both,b 0s both", 100.0),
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

/// The values each style gives its box, which holds an `x`: its width, margin, opacity, the angle and the place of its
/// transformation, its text's red and green and size, its background's green, its shadow's blur, whether it is drawn.
fn check_values(name: &str, keyframes: &str, told: &[(&str, &[(&str, f64)])]) {
    let content: String = told.iter().enumerate().map(|(k, (style, _))| format!("<i id=n{k} style=\"{style}\">x</i>")).collect();
    let mut view = open(name, &format!("<style>{keyframes}i{{color:#000;font:16px/20px Arial}}</style>{content}"));
    let mut wrong = Vec::new();
    for (k, (style, values)) in told.iter().enumerate() {
        let index = named(&view, &format!("n{k}"));
        let shown = view.box_shown(index).unwrap();
        let node = &view.page.nodes[index];
        let text = node.children.iter().find(|&&child| view.page.nodes[child].text.is_some());
        let text = &view.page.nodes[*text.unwrap()].text_style;
        let transform = node.style.transform();
        for (value, told) in values.iter() {
            let found = match *value {
                "width" => shown[2],
                "margin" => shown[0],
                "opacity" => node.group_opacity.unwrap_or(1.0),
                "angle" => transform[1].atan2(transform[0]).to_degrees().rem_euclid(360.0),
                "place" => transform[4],
                "red" => f64::from(text.rgba >> 24),
                "green" => f64::from(text.rgba >> 16 & 255),
                "size" => text.font_size,
                "back" => f64::from(node.style.rgba() >> 16 & 255),
                "blur" => node.shadows.as_ref().map_or(0.0, |shadows| shadows[0].blur),
                "drawn" => f64::from(u8::from(text.rgba & 255 != 0)),
                _ => unreachable!("{value}"),
            };
            if (found - told).abs() > 0.05 {
                wrong.push(format!("{style}: {value} found {found}, told {told}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An end that an animation does not give is what the ones before it make of the box at that time, its own value when they
/// have no effect (Web Animations 1 §5.3.3's neutral keyframes; the values are Chromium 152's).
#[test]
fn an_animation_starts_from_what_the_ones_before_it_make() {
    let keyframes = "@keyframes e{to{width:200px}}@keyframes in{from{opacity:0}to{opacity:1}}@keyframes in1{from{opacity:0}}\
        @keyframes out{to{opacity:0}}@keyframes half{50%{opacity:.5}}@keyframes r{to{transform:rotate(90deg)}}\
        @keyframes r2{to{transform:rotate(180deg)}}@keyframes r3{from{transform:rotate(180deg)}}\
        @keyframes t{to{transform:translate(50px)}}@keyframes ml{to{margin-left:40px}}\
        @keyframes col{from,to{color:rgb(200,0,0)}}@keyframes col2{to{color:rgb(0,200,0)}}\
        @keyframes bg{from,to{background:rgb(100,0,0)}}@keyframes bg2{to{background:rgb(0,100,0)}}\
        @keyframes f{from,to{font-size:30px}}@keyframes f2{to{font-size:50px}}@keyframes v{from,to{visibility:hidden}}\
        @keyframes v2{to{visibility:visible}}@keyframes s{from,to{box-shadow:0 0 10px #000}}@keyframes s2{to{box-shadow:0 0 30px #000}}";
    check_values("over", keyframes, &[
        ("animation:b 0s both,a 0s both", &[("width", 100.0)]),
        ("animation:a 4s -1s linear paused,b 4s -1s linear paused", &[("width", 21.25)]),
        ("animation:a 4s -2s linear paused,b 4s -2s linear paused", &[("width", 35.0)]),
        ("animation:a 4s -3s linear paused,b 4s -3s linear paused", &[("width", 61.25)]),
        ("animation:a 4s -2s linear paused,c 4s -2s linear paused", &[("width", 58.328)]),
        ("animation:a 4s -2s linear paused,e 4s -2s linear paused", &[("width", 125.0)]),
        ("animation:a 4s -2s linear paused,e 4s 2s linear paused", &[("width", 50.0)]),
        ("animation:a 4s -2s linear paused,e 4s 2s linear both paused", &[("width", 50.0)]),
        ("animation:a 4s -2s linear paused,e 4s -5s linear both paused", &[("width", 200.0)]),
        ("animation:a 4s -2s linear paused,e 4s -2s linear paused,b 4s -1s linear paused", &[("width", 46.25)]),
        ("animation:e 4s -2s linear paused,e 4s -2s linear paused", &[("width", 152.5)]),
        ("animation:a 4s -2s linear paused,b 4s -2s linear paused,b 4s -2s linear paused", &[("width", 27.5)]),
        ("animation:a 4s -2s linear paused,e 4s -2s linear reverse paused", &[("width", 125.0)]),
        ("animation:a 4s -2s linear paused,ml 4s -2s linear paused", &[("width", 50.0), ("margin", 20.0)]),
        // What fades in, then out: shown between the two.
        ("opacity:0;animation:in 1s -2s linear both,out 1s 3s linear forwards", &[("opacity", 1.0)]),
        ("opacity:0;animation:in 1s -2s linear both paused,out 1s -.5s linear forwards paused", &[("opacity", 0.5)]),
        ("opacity:0;animation:in 1s -.5s linear both paused,out 1s 3s linear forwards paused", &[("opacity", 0.5)]),
        ("opacity:0;animation:in 1s -.5s linear both paused,out 1s 3s linear both paused", &[("opacity", 0.5)]),
        ("opacity:0;animation:in 1s -.5s linear both paused,out 1s -.5s linear both paused", &[("opacity", 0.25)]),
        ("opacity:.4;animation:in1 1s -.5s linear both paused,half 1s -.25s linear both paused", &[("opacity", 0.35)]),
        ("animation:r 4s -2s linear paused,r2 4s -2s linear paused", &[("angle", 112.5)]),
        ("animation:r 4s -2s linear paused,r3 4s -1s linear paused", &[("angle", 146.25)]),
        ("animation:r 4s -2s linear paused,t 4s -2s linear paused", &[("angle", 22.5), ("place", 25.0)]),
        ("animation:t 4s -2s linear paused,r2 4s -2s linear paused", &[("angle", 90.0), ("place", 12.5)]),
        ("transform:translate(20px);animation:t 4s -2s linear paused,t 4s -2s linear paused", &[("place", 42.5)]),
        ("animation:r 4s -2s linear paused,t 4s 2s linear paused", &[("angle", 45.0), ("place", 0.0)]),
        ("animation:col 4s -2s linear paused,col2 4s -2s linear paused", &[("red", 100.0), ("green", 100.0)]),
        ("animation:bg 4s -2s linear paused,bg2 4s -1s linear paused", &[("back", 25.0)]),
        ("animation:f 4s -2s linear paused,f2 4s -2s linear paused", &[("size", 40.0)]),
        ("animation:f 4s -2s linear paused,f2 4s 1s linear paused", &[("size", 30.0)]),
        ("animation:v 4s -2s linear paused,v2 4s -2s linear paused", &[("drawn", 1.0)]),
        ("animation:s 4s -2s linear paused,s2 4s -2s linear paused", &[("blur", 20.0)]),
        ("animation:s 4s -2s linear paused,s2 4s 2s linear paused", &[("blur", 10.0)]),
    ]);
}

/// Each property moves between the keyframes that give it, eased as the first of them is, whatever the others give
/// (Chromium 152).
#[test]
fn a_keyframe_without_a_property_does_not_stop_it() {
    let keyframes = "@keyframes g{0%{width:0;opacity:0}50%{opacity:.8}100%{width:100px;opacity:1}}\
        @keyframes h{0%{width:0}50%{width:80px;opacity:.2}100%{opacity:1}}\
        @keyframes j{0%{width:0;animation-timing-function:step-end}50%{opacity:.2;animation-timing-function:step-start}100%{width:100px}}\
        @keyframes in1{from{opacity:0}}";
    check_values("through", keyframes, &[
        ("animation:g 4s -1s linear paused", &[("width", 25.0), ("opacity", 0.4)]),
        ("animation:g 4s -2s linear paused", &[("width", 50.0), ("opacity", 0.8)]),
        ("animation:g 4s -3s linear paused", &[("width", 75.0), ("opacity", 0.9)]),
        ("animation:h 4s -1s linear paused", &[("width", 40.0), ("opacity", 0.6)]),
        ("animation:h 4s -2s linear paused", &[("width", 80.0), ("opacity", 0.2)]),
        ("animation:h 4s -3s linear paused", &[("width", 45.0), ("opacity", 0.6)]),
        ("animation:j 4s -1s linear paused", &[("width", 0.0), ("opacity", 1.0)]),
        ("animation:j 4s -3s linear paused", &[("width", 0.0), ("opacity", 1.0)]),
        ("animation:h 4s -2s linear paused,in1 4s -1s linear paused", &[("width", 80.0), ("opacity", 0.05)]),
    ]);
}

/// The boxes of ::before and ::after at the first frame of their animations: each as wide, and turned as far, as an
/// element's is.
#[test]
fn a_generated_box_moves() {
    let style = "@keyframes turn{to{transform:rotate(180deg)}}p{position:relative;height:20px;margin:0}\
        p::before,p::after{content:'';position:absolute;height:5px;width:10px}\
        #x::before{animation:a 4s -1s linear paused}#x::after{animation:a 4s -3s linear paused,turn 4s -1s linear paused}\
        #y{--at:-2s}#y::after{animation:turn 4s linear infinite;animation-delay:var(--at)!important;animation-play-state:paused!important}";
    let view = open("generated", &format!("<style>{style}</style><p id=x></p><p id=y></p>"));
    let mut found = Vec::new();
    for (of, which) in [("x", "::before"), ("x", "::after"), ("y", "::after")] {
        let element = named(&view, of);
        let node = view.page.nodes[element].children.iter().copied().find(|&n| view.page.nodes[n].name.as_deref() == Some(which)).unwrap();
        let transform = view.page.nodes[node].style.transform();
        let angle = transform[1].atan2(transform[0]).to_degrees().rem_euclid(360.0).round();
        let lilyframe_host::style::Length::Points(width) = view.page.nodes[node].style.width() else { panic!("no width on {of}{which}") };
        found.push((width.round(), angle));
    }
    assert_eq!(found, [(25.0, 0.0), (75.0, 45.0), (10.0, 90.0)]);
}

/// Pixels and a percentage of the box around it (1,000 px) move together: the percentage of a sum is not lost.
#[test]
fn a_sum_of_pixels_and_a_percentage_moves_whole() {
    check("sums", &[
        ("animation:w 10s linear -3s paused both", 317.0),
        ("animation:w 10s linear paused both", 110.0),
        ("animation:x 10s linear -3s paused both", 170.0),
    ]);
}

/// What an animation goes along that is not the clock comes to the window with it; one
/// of the clock's says nothing, a second long as it may be.
#[test]
fn an_animation_says_what_it_goes_along() {
    let view = open("along", "<style>#s{animation-timeline:scroll(root);animation-range:10px 40%}#c{animation:a 1s}</style><i id=s></i><i id=c></i>");
    let of = |view: &View, id: &str| {
        let node = named(view, id);
        let all = view.css_animation_list();
        let one = all.iter().find(|l| l.node == node).unwrap();
        (one.along.as_deref().map(|a| [a.timeline.clone(), a.from.clone(), a.to.clone()].join(" | ")), one.untold)
    };
    assert_eq!(view.css_animation_list().len(), 2);
    assert_eq!(of(&view, "s"), (Some("scroll(root) | 10px | 40%".to_string()), false));
    assert_eq!(of(&view, "c"), (None, false));
}
