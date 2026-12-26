//! A script's animation (Web Animations: `Element.animate`) as the host draws it: the bridge's `anim` records
//! (0867-animations.js) give its keyframes, timing and time; the host compiles the keyframes for the element's node as
//! the page's `@keyframes` are compiled and runs them with the page's animations, at the time the scripts keep. A world
//! here gives the records a bridge would; `LFH_JSBRIDGE` runs the real bridge.

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A world whose page gives the records queued (each batch once), pumped at every frame.
struct Records(Rc<RefCell<Vec<String>>>);

impl JsWorld for Records {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(match name {
            "__lily_next" | "__lily_pump" => "0".into(),
            "__lily_mutations" => {
                let queued: Vec<String> = self.0.borrow_mut().drain(..).collect();
                format!("[{}]", queued.join(","))
            }
            _ => String::new(),
        })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

fn site(name: &str, page: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-animations-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    dir
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

const PAGE: &str = "<!doctype html><html><body style=\"margin:0\"><div style=\"width:50px;height:40px;background:red\"></div>\
    <script>1</script></body></html>";

/// The box's node and its element's id (the bridge's host id), 50 px wide.
fn the_box(view: &View, dom: &lilyframe_host::scripts::Dom) -> (usize, i32) {
    let fifty = lilyframe_compiler::ui::UiLength::Points(50.0);
    dom.map
        .iter()
        .map(|&(e, n)| (n as usize, e))
        .find(|&(n, _)| view.page.nodes.get(n).is_some_and(|node| node.style.length_of(lilyframe_compiler::motion::length::WIDTH) == fifty))
        .expect("the box")
}

/// Its horizontal translation as drawn.
fn translation(view: &View, node: usize) -> f64 {
    view.page.nodes[node].style.transform()[4]
}

#[test]
fn a_script_animation_moves_its_element_holds_when_held_and_ends_at_its_own_values() {
    let dir = site("records", PAGE);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    // A capture's clock: a 60th of a second a frame, the scripts' clock the same (no lead).
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (node, element) = the_box(&opened.view, &dom);
    let queue = Rc::new(RefCell::new(Vec::new()));
    // `el.animate({transform: ['translateX(0px)', 'translateX(100px)']}, 1000)`, started at the timeline's time 1 (the
    // clock's 0).
    queue.borrow_mut().push(format!(
        r#"{{"o":"anim","k":"set","u":"s1","i":{element},"f":[{{"o":0,"e":"linear","d":[["transform","translateX(0px)"]]}},{{"o":1,"e":"linear","d":[["transform","translateX(100px)"]]}}],"t":{{"d":1000,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"none","e":"linear"}},"s":{{"st":1,"h":null,"r":1}}}}"#
    ));
    let mut world = Records(queue.clone());
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut seen = Vec::new();
    for _ in 0..8 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        seen.push(translation(&opened.view, node));
    }
    assert!(seen[6] > seen[2] && seen[2] > 0.0, "it moves: {seen:?}");
    // At each frame where the clock says it is (frame k at k x 1000/60 ms, 1 px every 10 ms: 100/60 px a frame).
    assert!(seen.iter().zip(seen.iter().skip(1)).all(|(a, b)| (b - a - 100.0 / 60.0).abs() < 1e-6), "100/60 px a frame: {seen:?}");
    // Paused at 200 ms: still.
    queue.borrow_mut().push(r#"{"o":"anim","k":"state","u":"s1","s":{"st":null,"h":200,"r":1}}"#.into());
    let mut held = Vec::new();
    for _ in 0..3 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        held.push(translation(&opened.view, node));
    }
    assert_eq!(held, vec![20.0; 3], "held at 200 ms");
    // Finished (held at its end) with no fill: its own transformation, none.
    queue.borrow_mut().push(r#"{"o":"anim","k":"state","u":"s1","s":{"st":1,"h":1000,"r":1}}"#.into());
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    assert_eq!(translation(&opened.view, node), 0.0, "after its end, not filling: the element's own");
    // Set again filling forwards, then cancelled: its end, then the element's own again.
    queue.borrow_mut().push(format!(
        r#"{{"o":"anim","k":"set","u":"s1","i":{element},"f":[{{"o":1,"e":"linear","d":[["transform","translateX(30px)"]]}}],"t":{{"d":100,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"forwards","e":"linear"}},"s":{{"st":1,"h":100,"r":1}}}}"#
    ));
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    assert_eq!(translation(&opened.view, node), 30.0, "its implicit first keyframe is the element's own: it ends at 30 px");
    queue.borrow_mut().push(r#"{"o":"anim","k":"cancel","u":"s1"}"#.into());
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    assert_eq!(translation(&opened.view, node), 0.0, "cancelled");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A property the runner cannot interpolate (a custom property, which the box's width uses) is applied discretely, as
/// the page's compilation would apply it declared: the earlier keyframe's value until half way, the later one's from
/// there, the element's own once the animation is cancelled. Its values, as commitStyles asks for them.
#[test]
fn a_discrete_property_restyles_the_element_at_half_way_and_commit_styles_reads_the_values() {
    let page = "<!doctype html><html><body style=\"margin:0\"><div style=\"width:var(--w, 50px);height:40px;background:red\"></div>\
        <script>1</script></body></html>";
    let dir = site("discrete", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (node, element) = the_box(&opened.view, &dom);
    let queue = Rc::new(RefCell::new(Vec::new()));
    queue.borrow_mut().push(format!(
        r#"{{"o":"anim","k":"set","u":"s1","i":{element},"f":[{{"o":0,"e":"linear","d":[["--w","50px"],["opacity","0"]]}},{{"o":1,"e":"linear","d":[["--w","150px"],["opacity","1"]]}}],"t":{{"d":1000,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"none","e":"linear"}},"s":{{"st":1,"h":null,"r":1}}}}"#
    ));
    let mut world = Records(queue.clone());
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let width = |view: &View| view.page.nodes[node].style.length_of(lilyframe_compiler::motion::length::WIDTH);
    let mut widths = Vec::new();
    for _ in 0..34 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        widths.push(width(&opened.view).value);
    }
    // Frame k at k x 1000/60 ms: 50 px up to frame 29 (483 ms), 150 px from frame 30 (500 ms).
    assert_eq!(widths[29], 50.0, "{widths:?}");
    assert_eq!(widths[30], 150.0, "flipped at half way: {widths:?}");
    assert_eq!(widths[33], 150.0);
    // commitStyles at 250 ms: the interpolated opacity, the custom property as its keyframe gives it.
    let values = opened.view.script_animation_values("s1", 250.0).expect("its values");
    assert_eq!(values, vec![("--w".to_string(), "50px".to_string()), ("opacity".to_string(), "0.25".to_string())]);
    let values = opened.view.script_animation_values("s1", 1000.0);
    assert_eq!(values, None, "after its end, not filling: no effect");
    queue.borrow_mut().push(r#"{"o":"anim","k":"cancel","u":"s1"}"#.into());
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    assert_eq!(width(&opened.view).value, 50.0, "cancelled: its own");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A script's animation is over its element's CSS ones: an end it does not give is what they make of the box, 175 wide half
/// way from 50 to 300 (the values are Chromium 152's).
#[test]
fn a_script_animation_starts_from_what_the_css_one_makes() {
    let page = "<!doctype html><html><head><style>@keyframes e{to{width:300px}}div{width:50px;height:5px;animation:e 4s -2s linear paused}</style></head>\
        <body><div></div><script>1</script></body></html>";
    let dir = site("over", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (node, element) = the_box(&opened.view, &dom);
    let queue = Rc::new(RefCell::new(Vec::new()));
    let mut world = Records(queue.clone());
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut widths = Vec::new();
    // `el.animate([{width: '0px', offset}], {duration: 4000, fill: 'both'})`, held at a time.
    for (offset, time) in [(0, 2000), (0, 1000), (1, 2000), (1, 1000)] {
        queue.borrow_mut().push(format!(
            r#"{{"o":"anim","k":"set","u":"s1","i":{element},"f":[{{"o":{offset},"e":"linear","d":[["width","0px"]]}}],"t":{{"d":4000,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"both","e":"linear"}},"s":{{"st":null,"h":{time},"r":1}}}}"#
        ));
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        widths.push(opened.view.page.nodes[node].style.length_of(lilyframe_compiler::motion::length::WIDTH).value);
    }
    queue.borrow_mut().push(r#"{"o":"anim","k":"cancel","u":"s1"}"#.into());
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    widths.push(opened.view.page.nodes[node].style.length_of(lilyframe_compiler::motion::length::WIDTH).value);
    assert_eq!(widths, [87.5, 43.75, 87.5, 131.25, 175.0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The real bridge (`LFH_JSBRIDGE`, skipped without it): `el.animate` from the page's script moves the box a frame
/// after another at the capture's clock, leaves it at its own value after its end (no fill), and its `finished`
/// resolves then, with the animation finished at its end time.
#[test]
fn the_bridges_element_animate_moves_the_box_and_resolves_finished_at_its_end() {
    let Ok(bridge) = std::env::var("LFH_JSBRIDGE") else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let page = "<!doctype html><html><body style=\"margin:0\"><div style=\"width:50px;height:40px;background:red\"></div>\
        <script>const a = document.querySelector('div').animate({transform: ['translateX(0px)', 'translateX(100px)']}, 300);\
        a.finished.then(() => console.log('finished ' + a.currentTime + ' ' + a.playState));</script></body></html>";
    let dir = site("bridge", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (node, _) = the_box(&opened.view, &dom);
    let api = lilyframe_host::jsbridge::load(std::path::Path::new(&bridge)).expect("the bridge");
    let mut world = lilyframe_host::jsbridge::World::open(api, "", None).expect("a world");
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut seen = Vec::new();
    for _ in 0..30 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        seen.push(translation(&opened.view, node));
    }
    let moving: Vec<f64> = seen.iter().copied().filter(|&x| x > 0.0 && x < 100.0).collect();
    assert!(moving.len() >= 10, "it moves for its 300 ms (18 frames): {seen:?}");
    assert!(moving.windows(2).all(|w| w[1] > w[0]), "forwards, frame after frame: {seen:?}");
    assert_eq!(seen[29], 0.0, "after its end, not filling: the element's own: {seen:?}");
    let said: Vec<String> = scripts.messages().into_iter().map(|(_, text)| text).collect();
    assert!(said.iter().any(|m| m == "finished 300 finished"), "finished resolved at its end: {said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The real bridge (`LFH_JSBRIDGE`, skipped without it): a CSS animation found by `document.getAnimations()` (the host's
/// `anim.list`), a `CSSAnimation` named as its `@keyframes`; paused and sought by the page's script (`state` records of
/// its uid), the box held where it was put while frames go on; cancelled, the box at its own value, not started again
/// though its element still lists the animation.
#[test]
fn the_bridges_css_animation_is_paused_sought_and_cancelled_by_script() {
    let Ok(bridge) = std::env::var("LFH_JSBRIDGE") else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let page = "<!doctype html><html><head><style>@keyframes slide { from { transform: translateX(0px) } to { transform: translateX(100px) } }\
        div { animation: slide 1000ms linear }</style></head><body style=\"margin:0\"><div style=\"width:50px;height:40px;background:red\"></div>\
        <script>let n = 0, a = null;\
        function tick() {\
          n++;\
          if (n === 5) {\
            const list = document.getAnimations();\
            a = list[0];\
            console.log('listed ' + list.length + ' ' + a.constructor.name + ' ' + a.animationName + ' ' + a.playState + ' ' + (a.effect.target === document.querySelector('div')));\
            a.pause();\
            a.currentTime = 500;\
          }\
          if (n === 20) { a.cancel(); console.log('cancelled ' + a.playState + ' ' + document.getAnimations().length); }\
          requestAnimationFrame(tick);\
        }\
        requestAnimationFrame(tick);</script></body></html>";
    let dir = site("css-bridge", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (node, _) = the_box(&opened.view, &dom);
    let api = lilyframe_host::jsbridge::load(std::path::Path::new(&bridge)).expect("the bridge");
    let mut world = lilyframe_host::jsbridge::World::open(api, "", None).expect("a world");
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut seen = Vec::new();
    for _ in 0..40 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
        seen.push(translation(&opened.view, node));
    }
    let said: Vec<String> = scripts.messages().into_iter().map(|(_, text)| text).collect();
    assert!(said.iter().any(|m| m == "listed 1 CSSAnimation slide running true"), "{said:?}");
    assert!(said.iter().any(|m| m == "cancelled idle 0"), "{said:?}");
    // Held at 500 ms (50 px) from the frame after the script paused it, until it cancelled it.
    let held = seen.iter().position(|&x| (x - 50.0).abs() < 1e-6).expect(&format!("held at 50 px: {seen:?}"));
    assert!(seen[held..held + 8].iter().all(|&x| (x - 50.0).abs() < 1e-6), "held while frames go on: {seen:?}");
    assert!(seen[30..].iter().all(|&x| x == 0.0), "cancelled: the box's own, not started again: {seen:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A world whose page sets a clock and measures in the same turn, once a frame while there are records to give.
struct Measures {
    records: Vec<String>,
    element: i32,
    told: Vec<String>,
}

impl JsWorld for Measures {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(match name {
            "__lily_next" | "__lily_pump" => {
                for record in std::mem::take(&mut self.records) {
                    host_op("reflow", &format!("[{record}]"));
                    let place = host_op("box", &self.element.to_string()).unwrap_or_default();
                    let read = |property: &str| host_op("computed", &format!("{}\t\t{property}", self.element)).unwrap_or_default();
                    self.told.push(format!("{place} {} {} {}", read("width"), read("margin-left"), read("left")).replace('"', ""));
                }
                "0".into()
            }
            "__lily_mutations" => "[]".into(),
            _ => String::new(),
        })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

/// `anim.currentTime = t`, then a measure in the same turn: the box as it is at `t`, not as the last frame had it, and
/// its margin and inset in pixels though they move to a percentage of the box around (400 px).
#[test]
fn a_script_measures_what_the_clock_it_set_gives() {
    let page = "<!doctype html><html><body style=\"margin:0\"><div style=\"position:relative;width:50px;height:40px\"></div><script>1</script></body></html>";
    let dir = site("measures", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let (_, element) = the_box(&opened.view, &dom);
    let mut world = Measures { records: Vec::new(), element, told: Vec::new() };
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    let at = |t: u32| format!(r#"{{"o":"anim","k":"state","u":"s1","s":{{"st":null,"h":{t},"r":1}}}}"#);
    world.records = vec![
        format!(
            r#"{{"o":"anim","k":"set","u":"s1","i":{element},"f":[{{"o":0,"e":"linear","d":[["width","0%"],["margin-left","0px"],["left","0px"]]}},{{"o":1,"e":"linear","d":[["width","50%"],["margin-left","10%"],["left","20%"]]}}],"t":{{"d":1000,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"both","e":"linear"}},"s":{{"st":null,"h":300,"r":1}}}}"#
        ),
        at(500),
        at(0),
    ];
    world.told.clear();
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(world.told, ["[36,0,60,40] 60px 12px 24px", "[60,0,100,40] 100px 20px 40px", "[0,0,0,40] 0px 0px 0px"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A world that asks for the page's animations at its first frame.
struct Asks(Option<String>);

impl JsWorld for Asks {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_pump" && self.0.is_none() {
            self.0 = host_op("anim.list", "{}");
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

/// An animation of a pseudo-element is listed as its, not as one more of its element's.
#[test]
fn an_animation_of_a_pseudo_element_is_told_as_its() {
    let page = "<!doctype html><html><head><style>@keyframes turnRound{to{transform:rotate(360deg)}} div,div::before{animation:turnRound 9s linear infinite}\
        div::before{content:'';display:block;width:5px;height:5px}</style></head><body><div style=\"width:50px;height:40px\"></div><script>1</script></body></html>";
    let dir = site("pseudo", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    draw(&mut opened.view);
    let mut world = Asks(None);
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    scripts.frame(&mut world, &mut opened.view);
    let list = world.0.expect("a list");
    let of = |pseudo: &str| list.matches(&format!(r#""p":"{pseudo}","n":"turnRound""#)).count();
    assert_eq!((of(""), of("::before")), (1, 1), "{list}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A world that asks where some elements are at each frame.
struct Places {
    elements: Vec<i32>,
    told: Vec<String>,
}

impl JsWorld for Places {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_pump" {
            self.told = self.elements.iter().map(|e| host_op("box", &e.to_string()).unwrap_or_default()).collect();
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

/// Boxes that move far under the window, not sent to the layout while nobody sees them, are where they should be when a
/// script asks: as their twins in the window, the one that grows, the one after it, the one that is scaled and the one in it.
#[test]
fn a_box_moving_out_of_view_is_measured_as_it_is() {
    let boxes = "<i class=t></i><i></i><i class=b><i style=\"width:10px;height:10px\"></i></i>";
    let page = format!(
        "<!doctype html><html><head><style>body{{margin:0}} i{{display:block;width:40px;height:40px}}\
        @keyframes tall{{from{{height:40px}}to{{height:1240px}}}} @keyframes big{{from{{transform:scale(1)}}to{{transform:scale(31)}}}}\
        .t{{animation:tall 1s linear}} .b{{animation:big 1s linear;transform-origin:0 0}} div{{height:3000px}}</style></head>\
        <body><div>{boxes}</div><div></div>{boxes}<script>1</script></body></html>"
    );
    let dir = site("far", &page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let width = |n: i32| opened.view.page.nodes[n as usize].style.length_of(lilyframe_compiler::motion::length::WIDTH);
    let points = lilyframe_compiler::ui::UiLength::Points;
    let mut boxes: Vec<(i32, i32)> = dom.map.iter().filter(|&&(_, n)| n >= 0 && [points(40.0), points(10.0)].contains(&width(n))).map(|&(e, n)| (n, e)).collect();
    boxes.sort();
    assert_eq!(boxes.len(), 8);
    let mut world = Places { elements: boxes.into_iter().map(|b| b.1).collect(), told: Vec::new() };
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    for _ in 0..10 {
        scripts.frame(&mut world, &mut opened.view);
        draw(&mut opened.view);
    }
    let told: Vec<Vec<f64>> = world.told.iter().map(|b| b.trim_matches(['[', ']']).split(',').map(|n| n.parse().unwrap()).collect()).collect();
    assert!(told[0][3] > 100.0 && told[2][2] > 100.0 && told[3][2] > 25.0, "they move: {told:?}");
    for (seen, far) in told[..4].iter().zip(&told[4..]) {
        assert_eq!([seen[0], seen[1] + 6000.0, seen[2], seen[3]], far[..], "{told:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
