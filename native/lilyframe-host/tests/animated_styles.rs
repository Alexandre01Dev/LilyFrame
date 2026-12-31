//! H1 of the audit of 2026-11-26: an animated `border-radius` or `border-width` cost far more than linearly. 5,000
//! boxes whose radius an animation moved took 4 to 5 s a frame, 3 s for their border widths, where the same boxes took
//! 65 ms animated on their padding. The cause was in the core (`lilyframe-ui`, `retained/styles.rs`): it keeps each
//! distinct style once, found by a fingerprint, the styles of one fingerprint in a chain compared one after the other.
//! The fingerprint left out the border widths and the radii (and the insets, the transformation, the gaps, the least
//! and greatest heights, a text's line height and letter spacing, a grid item's lines, the aspect ratio), so the boxes
//! that differed only by those were one chain, which each style a frame set walked to its end: 62 million steps a
//! frame. The fingerprint now takes every field of a style.
//!
//! Held to a count instead of a clock: the steps the core's style tables walk along their chains
//! (`lilyframe_ui::retained::style_chain_steps`, this thread's), over the frames of real pages through the real
//! compiler, core and view, on the view's virtual clock (a 60th of a second a frame). Needs Windows' fonts (skipped
//! elsewhere).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};
use lilyframe_ui::retained::style_chain_steps;

#[path = "support/arial.rs"]
mod arial;
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// How many boxes a page of `release` has in a debug build: a fifth (the counts hold at any size, a debug build is
/// only slower).
fn boxes(release: usize) -> usize {
    if cfg!(debug_assertions) { release / 5 } else { release }
}

/// The page in a window of 800 by 600, on the virtual clock.
fn open(page: &str, name: &str) -> Option<View> {
    if !arial::there() {
        return None;
    }
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    // (Its own folder each time: two tests, side by side, open pages of one name, and each removes its own.)
    static OPENED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let one = OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lilyframe-host-animated-styles-{name}-{}-{one}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    view.motion_virtual_clock = true;
    Some(view)
}

fn page(head: &str, body: &str) -> String {
    format!("<!doctype html><html><head><style>{head}</style></head><body style=\"margin: 0\">{body}</body></html>")
}

/// The audit's page: `n` boxes over one another in the window (forty a row, twenty pixels apart), `inner` in each,
/// styled `base` and taken from `from` to `to` and back by an animation of `seconds`, each box at its own moment of it;
/// and each of a text colour of its own, so that no two boxes' texts are styled alike either.
fn animated(n: usize, base: &str, from: &str, to: &str, seconds: f64, inner: &str) -> String {
    let boxes: String = (0..n)
        .map(|k| {
            let (left, top, delay) = ((k % 40) * 20, (k / 40 % 30) * 20, k as f64 * seconds / n as f64);
            format!("<div class=a style=\"left:{left}px;top:{top}px;color:#{:06x};animation-delay:-{delay:.3}s\">{inner}</div>", 0x102030 + k * 37)
        })
        .collect();
    page(&format!("@keyframes m {{ from {{ {from} }} to {{ {to} }} }} .a {{ position:absolute;{base};animation:m {seconds}s linear infinite alternate }}"), &boxes)
}

/// What each node looks like to an animation or a transition: its style (and its grid lines, sent with it), its text's
/// colour and font, its own font (its lines' strut), its opacity.
fn looks(view: &View) -> Vec<u64> {
    view.page
        .nodes
        .iter()
        .map(|node| {
            let mut h = DefaultHasher::new();
            (*node.style).hash(&mut h);
            for line in node.grid_placement.as_deref().into_iter().flatten() {
                (line.kind, line.integer, &line.name).hash(&mut h);
            }
            for t in [Some(&*node.text_style), node.strut.as_deref()].into_iter().flatten() {
                (t.rgba, t.font_size.to_bits(), t.line_height.to_bits(), t.letter_spacing.to_bits()).hash(&mut h);
            }
            node.group_opacity.map(f64::to_bits).hash(&mut h);
            h.finish()
        })
        .collect()
}

/// A frame: its time in milliseconds, the steps the core's style tables walked along their chains for it, and the
/// nodes it left looking otherwise than the frame before (those it restyled).
struct Drawn {
    ms: f64,
    steps: u64,
    moved: usize,
}

struct Shown {
    view: View,
    list: DrawList,
    looks: Vec<u64>,
}

impl Shown {
    fn open(page: &str, name: &str) -> Option<Shown> {
        let view = open(page, name)?;
        let looks = looks(&view);
        Some(Shown { view, list: DrawList::new(), looks })
    }

    fn nodes(&self) -> u64 {
        self.view.page.nodes.len() as u64
    }

    fn draw(&mut self) -> Drawn {
        self.list.clear();
        let steps = style_chain_steps();
        let started = Instant::now();
        self.view.frame(&mut FakeHost, &mut self.list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let steps = style_chain_steps() - steps;
        let now = looks(&self.view);
        let moved = now.iter().zip(&self.looks).filter(|(a, b)| a != b).count() + now.len().abs_diff(self.looks.len());
        self.looks = now;
        Drawn { ms, steps, moved }
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

/// What a test found past its bounds: all of it is looked at and said before the test fails.
#[derive(Default)]
struct Over(Vec<String>);

impl Over {
    fn unless(&mut self, holds: bool, what: impl FnOnce() -> String) {
        if !holds {
            self.0.push(what());
        }
    }

    fn none(self) {
        assert!(self.0.is_empty(), "{} past their bounds:\n{}", self.0.len(), self.0.join("\n"));
    }
}

// A style set walks its fingerprint's chain: no step when the style is new and alone under its fingerprint, as every
// node's is in these pages (no two alike); one to find a style the table has. So a frame that restyles every box walks
// no chain at all; unless its batch is taken back, its commands' buffer too short, and sent again: each style is then
// put back, found in one step, which the frames of a running animation do once or twice, never all. A page's first
// frame (the document built, perhaps twice, then its states) costs four steps a node at most. A fingerprint that
// leaves out what a frame changes puts each node's new style behind its old one: two steps a node at every frame, one
// to pass the old style, one to take it out.
const STEPS_A_NODE_BUILT: u64 = 4;
/// Steps a frame may take beside its restyled nodes' (nodes restyled unseen from here, hashes that collide).
const STEPS_ASIDE: u64 = 16;

/// The frames of a running animation held to their steps: each within one a restyled node (a batch sent twice), and
/// one at least (a batch sent once) with none.
fn hold(over: &mut Over, name: &str, frames: &[Drawn]) {
    for (k, frame) in frames.iter().enumerate() {
        over.unless(frame.steps <= frame.moved as u64 + STEPS_ASIDE, || format!("{name}, frame {}: {} steps for {} nodes restyled", k + 1, frame.steps, frame.moved));
    }
    over.unless(frames.iter().any(|frame| frame.steps <= STEPS_ASIDE), || {
        let least = frames.iter().min_by_key(|frame| frame.steps).map_or((0, 0), |frame| (frame.steps, frame.moved));
        format!("{name}: no frame without a step (the least {} steps for {} nodes restyled)", least.0, least.1)
    });
}

/// What the other tests hold to a count is counted: the boxes of one style find it in a step each.
#[test]
fn boxes_of_one_style_find_it_in_a_step_each() {
    let n = boxes(1000);
    let divs = "<div style=\"position:absolute;left:8px;top:8px;width:9px;height:7px;background:blue\"></div>".repeat(n);
    let Some(mut shown) = Shown::open(&page("", &divs), "one-style") else { return };
    let built = shown.draw();
    assert!(built.steps >= n as u64 - 1, "{} steps for {n} boxes of one style: the steps are not counted", built.steps);
    assert!(built.steps <= STEPS_A_NODE_BUILT * shown.nodes(), "{} steps to build {} nodes", built.steps, shown.nodes());
    assert_eq!(shown.draw().steps, 0, "a frame that changes nothing sets no style");
}

/// The audit's measure: 5,000 boxes animated on their radius, or on their border widths, against the same boxes
/// animated on their padding. Before, 62,497,500 steps a frame (two and a half times the square of the boxes) and
/// 5.0 s (radius), 2.8 s (border widths) against 65 ms (padding); now a step a box at most, and the padding's time.
#[test]
fn five_thousand_boxes_animated_on_their_radius_or_border_width_cost_what_their_padding_costs() {
    let n = boxes(5000);
    const FRAMES: usize = 7;
    let sized = "width:900px;height:700px";
    let pages = [
        ("border-radius", format!("border:3px solid blue;{sized}"), "border-radius:4px", "border-radius:300px"),
        ("border-width", format!("border-style:solid;border-color:blue;{sized}"), "border-width:1px", "border-width:40px"),
        ("padding", format!("background:rgba(0,0,255,.01);{sized}"), "padding:4px", "padding:300px"),
    ];
    let mut over = Over::default();
    let mut shown = Vec::new();
    for (name, base, from, to) in &pages {
        let Some(mut one) = Shown::open(&animated(n, base, from, to, 100.0, ""), name) else { return };
        let built = one.draw();
        over.unless(built.steps <= STEPS_A_NODE_BUILT * one.nodes(), || format!("{name}: {} steps to build {} nodes", built.steps, one.nodes()));
        shown.push((one, built, Vec::new()));
    }
    // A frame of each in turn: what else the machine does weighs on the three alike.
    for _ in 0..FRAMES {
        for (one, _, frames) in &mut shown {
            frames.push(one.draw());
        }
    }
    let mut medians = Vec::new();
    for ((name, ..), (one, built, frames)) in pages.iter().zip(&shown) {
        for (k, frame) in frames.iter().enumerate() {
            over.unless(frame.moved >= n * 9 / 10, || format!("{name}, frame {}: {} of {n} boxes moved", k + 1, frame.moved));
        }
        hold(&mut over, name, frames);
        over.unless(one.list.items.len() >= n, || format!("{name}: {} items drawn for {n} boxes", one.list.items.len()));
        let ms = median(frames.iter().map(|f| f.ms).collect());
        let steps = frames.iter().map(|f| f.steps).max().unwrap_or(0);
        eprintln!("{n} boxes animated on {name}: built in {:.1} ms ({} steps), then a frame {ms:.1} ms (median of {FRAMES}), {steps} steps at most", built.ms, built.steps);
        medians.push(ms);
    }
    // The clock too, where it means something (release): a small multiple of the padding's frames (it was 56 and 44
    // times them; it is about once).
    if !cfg!(debug_assertions) {
        let padding = medians[2];
        over.unless(medians[0] <= 8.0 * padding, || format!("border-radius: {:.1} ms a frame, padding {padding:.1} ms", medians[0]));
        over.unless(medians[1] <= 8.0 * padding, || format!("border-width: {:.1} ms a frame, padding {padding:.1} ms", medians[1]));
    }
    over.none();
}

/// Whatever an animation moves (the view's `motion::Values`: the lengths, the transformation, the colours, a text's
/// font, the opacity): a frame of a thousand boxes sets a thousand styles and walks no chain. Before, 2,499,500 steps
/// a frame for the insets, the transformation, the gaps and the least and greatest heights, twice that for a text's
/// line height and letter spacing (the leaf's style and its box's).
#[test]
fn whatever_an_animation_moves_a_frame_walks_no_chain() {
    let n = boxes(1000);
    let ring = "border:2px solid blue";
    let sized = "border:2px solid blue;width:90px;height:70px";
    let two = "<i style=\"width:9px;height:9px;background:red\"></i><i style=\"width:9px;height:9px;background:red\"></i>";
    let cases = [
        ("width and height", ring, "width:50px;height:50px", "width:250px;height:250px", ""),
        ("min-width", "border:2px solid blue;width:10px;height:70px", "min-width:20px", "min-width:300px", ""),
        ("max-width", "border:2px solid blue;width:900px;height:70px", "max-width:20px", "max-width:300px", ""),
        ("min-height", "border:2px solid blue;width:90px", "min-height:10px", "min-height:300px", ""),
        ("max-height", "border:2px solid blue;width:90px;height:700px", "max-height:10px", "max-height:300px", ""),
        ("margin", sized, "margin:0px", "margin:200px", ""),
        ("padding", ring, "padding:4px", "padding:200px", ""),
        ("left and top", sized, "left:0px;top:0px", "left:600px;top:400px", ""),
        ("right and bottom", sized, "right:0px;bottom:0px", "right:300px;bottom:300px", ""),
        ("gap", "border:2px solid blue;display:flex", "gap:0px", "gap:200px", two),
        ("border-width", "border-style:solid;border-color:blue;width:90px;height:70px", "border-width:1px", "border-width:30px", ""),
        ("border-radius", sized, "border-radius:1px", "border-radius:30px", ""),
        ("transform", sized, "transform:translate(0px,0px) rotate(0deg)", "transform:translate(300px,200px) rotate(90deg)", ""),
        ("background-color", sized, "background-color:#000", "background-color:#fff", ""),
        ("border-color", sized, "border-color:#000", "border-color:#fff", ""),
        ("opacity", sized, "opacity:0.1", "opacity:1", ""),
        ("color", "width:90px;height:70px", "color:#000", "color:#fff", "x"),
        ("font-size", "width:90px;height:70px", "font-size:10px", "font-size:80px", "x"),
        ("letter-spacing", "width:90px;height:70px", "letter-spacing:0px", "letter-spacing:60px", "xy"),
        ("line-height", "width:90px;height:70px", "line-height:10px", "line-height:120px", "x"),
    ];
    let mut over = Over::default();
    for (name, base, from, to, inner) in cases {
        let Some(mut shown) = Shown::open(&animated(n, base, from, to, 2.0, inner), name) else { return };
        let (built, nodes) = (shown.draw(), shown.nodes());
        over.unless(built.steps <= STEPS_A_NODE_BUILT * nodes, || format!("{name}: {} steps to build {nodes} nodes", built.steps));
        let frames: Vec<Drawn> = (0..3).map(|_| shown.draw()).collect();
        for (k, frame) in frames.iter().enumerate() {
            over.unless(frame.moved >= n * 9 / 10, || format!("{name}, frame {}: {} of {n} boxes moved", k + 1, frame.moved));
        }
        hold(&mut over, name, &frames);
        eprintln!("{n} boxes animated on {name}: built in {} steps, then {:?} steps a frame", built.steps, frames.iter().map(|f| f.steps).collect::<Vec<_>>());
    }
    over.none();
}

/// A transition as an animation: a thousand boxes whose radius the pointer over the page sends on its way.
#[test]
fn a_thousand_radii_in_transition_walk_no_chain() {
    let n = boxes(1000);
    let divs: String = (0..n).map(|k| format!("<div class=a style=\"left:{}px;top:{}px\"></div>", (k % 40) * 20, (k / 40 % 30) * 20)).collect();
    let style = ".a { position:absolute;width:90px;height:70px;border:2px solid blue;border-radius:1px;transition:border-radius 100s linear } \
                 body:hover .a { border-radius:30px }";
    let Some(mut shown) = Shown::open(&page(style, &format!("<div style=\"height:600px\"></div>{divs}")), "transition") else { return };
    shown.draw();
    assert_eq!(shown.draw().moved, 0, "nothing moves before the pointer comes");
    shown.view.pointer(&mut FakeHost, Pointer { kind: PointerKind::Move, x: 400.0, y: 300.0, button: 0, notches: 0.0, shift: false });
    // The hover is taken at a frame (each box restyled to where it goes, then held where its transition starts: sent
    // though it looks as before), and the radii move from the next.
    let mut over = Over::default();
    let (moving, starting): (Vec<Drawn>, Vec<Drawn>) = (0..8).map(|_| shown.draw()).partition(|frame| frame.moved >= n);
    over.unless(moving.len() >= 4, || format!("the radii of {n} boxes in transition moved at {} frames of 8", moving.len()));
    hold(&mut over, "border-radius in transition", &moving);
    for frame in &starting {
        over.unless(frame.steps <= n as u64 + STEPS_ASIDE, || format!("the hover's frame: {} steps for {n} boxes", frame.steps));
    }
    eprintln!("{n} radii in transition: {:?} steps a frame, the hover's {:?}", moving.iter().map(|f| f.steps).collect::<Vec<_>>(), starting.iter().map(|f| f.steps).collect::<Vec<_>>());
    over.none();
}

/// A page is built as it is drawn: boxes each at its own place, on its own grid lines, of its own ratio, radii or
/// border widths, or of its own keywords (what the fingerprint left out) made one chain, 13,495,500 steps for 3,000
/// boxes (one and a half times their square).
#[test]
fn boxes_that_differ_by_one_thing_are_built_without_walking_a_chain() {
    let n = boxes(3000);
    // 4 x 3 x 6 x 5 x 6 x 2 keywords: 4,320 flex containers, no two alike.
    let keywords = |k: usize| {
        let pick = |from: &[&'static str], k: &mut usize| {
            let word = from[*k % from.len()];
            *k /= from.len();
            word
        };
        let mut k = k;
        let places = ["flex-start", "flex-end", "center", "space-between", "space-around", "space-evenly"];
        format!(
            "float:left;display:flex;width:9px;height:7px;background:blue;flex-direction:{};flex-wrap:{};justify-content:{};align-items:{};align-content:{};box-sizing:{}",
            pick(&["row", "row-reverse", "column", "column-reverse"], &mut k),
            pick(&["nowrap", "wrap", "wrap-reverse"], &mut k),
            pick(&places, &mut k),
            pick(&["stretch", "flex-start", "flex-end", "center", "baseline"], &mut k),
            pick(&places, &mut k),
            pick(&["content-box", "border-box"], &mut k),
        )
    };
    let pages: [(&str, &dyn Fn(usize) -> String, (&str, &str)); 6] = [
        ("keywords", &keywords, ("", "")),
        ("left and top", &|k| format!("position:absolute;width:9px;height:7px;background:blue;left:{}px;top:{}px", k % 100 * 8, k / 100 * 8), ("", "")),
        ("grid lines", &|k| format!("background:blue;grid-row:{};grid-column:{}", k / 100 + 1, k % 100 + 1), ("<div style=\"display:grid;grid-auto-rows:6px;grid-auto-columns:6px\">", "</div>")),
        ("aspect-ratio", &|k| format!("float:left;width:9px;background:blue;aspect-ratio:{}", 1.0 + k as f64 / 4096.0), ("", "")),
        ("border-radius", &|k| format!("float:left;width:90px;height:70px;border:1px solid blue;border-radius:{}px", k as f64 / 128.0), ("", "")),
        ("border widths", &|k| format!("float:left;width:9px;height:7px;border:0 solid blue;border-top-width:{}px;border-left-width:{}px", k % 60, k / 60), ("", "")),
    ];
    let mut over = Over::default();
    for (name, style, (before, after)) in pages {
        let divs: String = (0..n).map(|k| format!("<div style=\"{}\"></div>", style(k))).collect();
        let Some(mut shown) = Shown::open(&page("", &format!("{before}{divs}{after}")), name) else { return };
        let (built, nodes) = (shown.draw(), shown.nodes());
        // Each box a style of its own: none found again in the table (a page of one style would walk no chain either).
        let styles: std::collections::HashSet<u64> = shown.looks.iter().copied().collect();
        over.unless(styles.len() >= n, || format!("{name}: {} styles for {n} boxes", styles.len()));
        over.unless(built.steps <= STEPS_A_NODE_BUILT * nodes, || format!("{name}: {} steps to build {nodes} nodes", built.steps));
        eprintln!("{n} boxes that differ by their {name}: built in {:.1} ms, {} steps", built.ms, built.steps);
    }
    over.none();
}

/// An animation that takes boxes out of the page (`display: none`) and moves them in the same frame, the window then resized
/// across a media query: each node's new value follows it to its place in the new tree. It was sent by the place the node had
/// before, past the end of a tree with fewer (the page was lost; found by altering pages at random).
#[test]
fn an_animation_that_takes_boxes_out_moves_those_left() {
    let css = "@keyframes k { to { width: 50px; display: none } } :not(p) { animation: k 1s infinite } @media (max-width: 500px) { * { display: block } }";
    for body in ["<video width=20 height=10></video>", "<ul><li>a</li><li><b>b</b></li></ul><video width=20 height=10></video>"] {
        let Some(mut view) = open(&format!("<style>{css}</style>{body}"), "taken-out") else { return };
        let mut drawn = 0;
        for (width, scale) in [(800.0, 1.0), (300.0, 1.0), (1.0, 2.0), (800.0, 1.5)] {
            for _ in 0..70 {
                let mut list = DrawList::new();
                view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width, 600.0), scale).expect("a frame");
                drawn += 1;
            }
        }
        assert_eq!((drawn, view.page.refusal()), (280, None), "{body}");
    }
}

/// The audit's table, for whoever measures again (`--ignored --nocapture`): the frames of 300 to 5,000 boxes animated
/// on their radius, their border widths and their padding.
#[test]
#[ignore = "a measure, not a check"]
fn measures() {
    let sized = "width:900px;height:700px";
    let pages = [
        ("border-radius", format!("border:3px solid blue;{sized}"), "border-radius:4px", "border-radius:300px"),
        ("border-width", format!("border-style:solid;border-color:blue;{sized}"), "border-width:1px", "border-width:40px"),
        ("padding", format!("background:rgba(0,0,255,.01);{sized}"), "padding:4px", "padding:300px"),
    ];
    for n in [300, 1000, 3000, 5000] {
        for (name, base, from, to) in &pages {
            let Some(mut shown) = Shown::open(&animated(n, base, from, to, 100.0, ""), name) else { return };
            let built = shown.draw();
            let frames: Vec<Drawn> = (0..7).map(|_| shown.draw()).collect();
            let worst = frames.iter().map(|f| f.ms).fold(0.0, f64::max);
            eprintln!(
                "{n} boxes animated on {name}: built in {:.1} ms ({} steps); a frame {:.2} ms (median of 7, the worst {worst:.2}), {} steps, {} boxes moved",
                built.ms,
                built.steps,
                median(frames.iter().map(|f| f.ms).collect()),
                frames.iter().map(|f| f.steps).max().unwrap_or(0),
                frames.iter().map(|f| f.moved).min().unwrap_or(0),
            );
        }
    }
}
