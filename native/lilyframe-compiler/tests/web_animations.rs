//! Web Animations as Chromium runs them, on the compiler's side: an effect's timing (Web Animations 1 §4.6 to §4.10,
//! Blink's core/animation/timing.cc `Timing::CalculateTimings`), the interpolation past the keyframes an overshooting
//! effect easing reaches, and a script's keyframes (`Element.animate`) compiled as CSS's are, property by property
//! (Blink's `KeyframeEffectModelBase`: each property between the keyframes that give it), what cannot be interpolated
//! applied discretely, what Blink ignores in keyframes ignored.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage, Moment};
use lilyframe_compiler::motion::{field, length, Animation, Direction, Easing, Fill, Phase, ScriptKeyframe, ScriptTiming, StepPosition};
use lilyframe_compiler::node::NodeId;

/// A page as a host with scripts compiles it (its compilation kept, which a script's keyframes are compiled with).
fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    let options = CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..CompileOptions::default() };
    compile(&html, options)
}

fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

fn animation(p: &CompiledPage, n: NodeId) -> Animation {
    p.tree[n].motion.as_ref().and_then(|m| m.animations.as_ref()).and_then(|a| a.first()).cloned().expect("an animation")
}

/// An animation of these timings (its keyframes do not matter to its timing).
fn timed(duration: f64, delay: f64, iterations: f64, direction: Direction, fill: Fill) -> Animation {
    let p = page("@keyframes w { to { width: 20px } } .box { width: 10px; height: 10px; animation: w 1s linear }", "<div id=box class=box></div>");
    Animation { duration, delay, iterations, direction, fill, ..animation(&p, named(&p, "box")) }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn an_effect_s_timing_follows_web_animations_4_8() {
    // iterationStart: the iterations start half way (§4.8.3, overall progress plus iteration start).
    let a = Animation { iteration_start: 0.5, ..timed(1000.0, 0.0, 2.0, Direction::Normal, Fill::None) };
    assert_eq!(a.sample(0.0, true).progress, Some(0.5));
    assert_eq!(a.sample(0.0, true).iteration, 0.0);
    let s = a.sample(500.0, true);
    assert_eq!((s.progress, s.iteration), (Some(0.0), 1.0), "the second iteration begins");
    assert!(close(a.sample(1999.0, true).progress.unwrap(), 0.499));
    assert_eq!(a.sample(2000.0, true).progress, None, "after its active interval, no fill");
    let filled = Animation { fill: Fill::Forwards, ..a.clone() };
    let s = filled.sample(2000.0, true);
    assert_eq!((s.phase, s.progress, s.iteration), (Phase::After, Some(0.5), 2.0), "it ends half way through its third iteration");

    // A negative end delay cuts the active interval (§4.6.1): ended at 600 ms, at the progress it had then or after.
    let cut = Animation { end_delay: -400.0, ..timed(1000.0, 0.0, 1.0, Direction::Normal, Fill::None) };
    assert_eq!(cut.end_time(), 600.0);
    assert_eq!(cut.sample(599.0, true).phase, Phase::Active);
    assert_eq!(cut.sample(600.0, true).progress, None);
    let cut = Animation { fill: Fill::Forwards, ..cut };
    assert!(close(cut.sample(600.0, true).progress.unwrap(), 0.6));
    assert!(close(cut.sample(700.0, true).progress.unwrap(), 0.7), "the active time in the after phase is not clamped to the end time");

    // alternate-reverse: the first iteration backwards, the second forwards.
    let alt = timed(1000.0, 0.0, 2.0, Direction::AlternateReverse, Fill::None);
    assert_eq!(alt.sample(250.0, true).progress, Some(0.75));
    assert_eq!(alt.sample(1250.0, true).progress, Some(0.25));

    // The effect's easing with the before flag (§4.10.1): steps(2, start) gives 0 in the before phase, 0.5 once active.
    let stepped = Animation {
        easing: Easing::Steps(2, StepPosition::JumpStart),
        ..timed(1000.0, 100.0, 1.0, Direction::Normal, Fill::Both)
    };
    assert_eq!(stepped.sample(50.0, true).progress, Some(0.0));
    assert_eq!(stepped.sample(100.0, true).progress, Some(0.5));
    // Played backwards to its start: in its before phase there (§4.6.2), the flag set too.
    let back = Animation { delay: 0.0, ..stepped.clone() };
    assert_eq!(back.sample(0.0, false).phase, Phase::Before);
    assert_eq!(back.sample(0.0, false).progress, Some(0.0));
    assert_eq!(Animation { fill: Fill::None, ..back }.sample(0.0, false).progress, None);

    // An iteration duration of zero: at once in its after phase, its overall progress its iteration count.
    let zero = Animation { iteration_start: 0.25, ..timed(0.0, 0.0, 3.0, Direction::Normal, Fill::Both) };
    let s = zero.sample(0.0, true);
    assert_eq!((s.phase, s.iteration), (Phase::After, 3.0));
    assert!(close(s.progress.unwrap(), 0.25));
}

/// What a CSS animation's progress was before Web Animations' timing came in (the reference the single rule must give).
fn css_progress(a: &Animation, time: f64) -> Option<f64> {
    let directed = |iteration: f64, progress: f64| css_directed(a.direction, iteration, progress);
    let active = time - a.delay;
    let total = if a.iterations == f64::INFINITY { f64::INFINITY } else { a.duration * a.iterations };
    if active < 0.0 {
        return matches!(a.fill, Fill::Backwards | Fill::Both).then(|| directed(0.0, 0.0));
    }
    if active >= total {
        if !matches!(a.fill, Fill::Forwards | Fill::Both) {
            return None;
        }
        let (iteration, progress) = css_last_iteration(a.iterations);
        return Some(directed(iteration, progress));
    }
    let overall = if a.duration <= 0.0 { 0.0 } else { active / a.duration };
    Some(directed(overall.floor(), overall - overall.floor()))
}

/// `progress` in an iteration as a CSS animation's direction plays it.
fn css_directed(direction: Direction, iteration: f64, progress: f64) -> f64 {
    let odd = (iteration as i64) & 1 == 1;
    let reversed = match direction {
        Direction::Reverse => true,
        Direction::Alternate => odd,
        Direction::AlternateReverse => !odd,
        Direction::Normal => false,
    };
    if reversed { 1.0 - progress } else { progress }
}

/// After its end: a CSS animation's last iteration and the progress it ended at.
fn css_last_iteration(iterations: f64) -> (f64, f64) {
    let iteration = if iterations > 0.0 && iterations == iterations.floor() { iterations - 1.0 } else { iterations.floor() };
    let fraction = iterations - iteration;
    (iteration, if iterations == 0.0 { 0.0 } else if fraction == 0.0 { 1.0 } else { fraction })
}

#[test]
fn a_css_animation_s_progress_is_what_it_was() {
    for direction in [Direction::Normal, Direction::Reverse, Direction::Alternate, Direction::AlternateReverse] {
        for fill in [Fill::None, Fill::Forwards, Fill::Backwards, Fill::Both] {
            for (duration, iterations) in [(1000.0, 1.0), (1000.0, 2.5), (500.0, 3.0), (1000.0, 0.0), (1000.0, f64::INFINITY)] {
                for delay in [0.0, 250.0, -500.0, -4000.0] {
                    let a = timed(duration, delay, iterations, direction, fill);
                    // (A CSS animation's time runs from its start: never negative.)
                    for time in [0.0, 100.0, 250.0, 500.0, 999.0, 1000.0, 1250.0, 1500.0, 2500.0, 3000.0, 10000.0] {
                        assert_eq!(a.progress(time), css_progress(&a, time), "{direction:?} {fill:?} {duration} x{iterations} delay {delay} at {time}");
                    }
                }
            }
        }
    }
}

#[test]
fn past_its_ends_an_overshooting_easing_interpolates_on() {
    // (A CSS animation's directed progress stays within 0 and 1; a script's effect easing can take it out, and Blink
    // interpolates the first or last interval on: core/animation/interpolation_effect.cc applies them from -inf to +inf.)
    let p = page(
        "@keyframes m { from { width: 100px; transform: translateX(0px); background-color: rgb(0, 0, 0); opacity: 0.2 }
                        to { width: 200px; transform: translateX(100px); background-color: rgb(200, 100, 0); opacity: 0.8 } }
         .box { height: 10px; animation: m 1s linear }",
        "<div id=box class=box></div>",
    );
    let a = animation(&p, named(&p, "box"));
    let width = |k: &lilyframe_compiler::motion::Keyframe| k.lengths.as_ref().unwrap()[(length::WIDTH - length::WIDTH) as usize].value;
    let over = a.at(1.2);
    assert!(close(width(&over), 220.0), "{}", width(&over));
    assert!(close(over.transform.e, 120.0), "{:?}", over.transform);
    assert!(close(over.opacity, 0.92), "{}", over.opacity);
    assert_eq!(over.rgba, 0xF0780000 | 0xFF, "{:08x}", over.rgba);
    let under = a.at(-0.2);
    assert!(close(width(&under), 80.0), "{}", width(&under));
    assert!(close(under.transform.e, -20.0), "{:?}", under.transform);
    assert!(close(under.opacity, 0.08), "{}", under.opacity);
    // Within its keyframes as it was.
    assert!(close(width(&a.at(0.5)), 150.0));
    assert!(close(width(&a.at(1.0)), 200.0));
}

fn key(offset: f64, declarations: &[(&str, &str)]) -> ScriptKeyframe {
    ScriptKeyframe {
        offset,
        easing: Easing::linear(),
        declarations: declarations.iter().map(|(p, v)| (p.to_string(), v.to_string())).collect(),
    }
}

fn second() -> ScriptTiming {
    ScriptTiming { duration: 1000.0, ..ScriptTiming::default() }
}

#[test]
fn a_script_s_keyframes_compile_as_the_same_css_keyframes_do() {
    let mut p = page(
        "@keyframes k { to { background-color: rgb(255, 0, 0); transform: translateX(100px); width: 300px } }
         .box { width: 100px; height: 50px; background-color: rgb(0, 0, 255) } .css { animation: k 1s linear }",
        "<div id=css class='box css'></div><div id=s class=box></div>",
    );
    let css = animation(&p, named(&p, "css"));
    let s = named(&p, "s");
    let effect = p
        .script_effect(s, &[key(1.0, &[("background-color", "rgb(255, 0, 0)"), ("transform", "translateX(100px)"), ("width", "300px")])], &second())
        .expect("the effect compiles");
    assert!(effect.discrete.is_empty() && effect.ignored.is_empty());
    // One part a property (none shares a field with another), each with the implicit first keyframe: the element's own.
    assert_eq!(effect.parts.iter().map(|a| a.fields).collect::<Vec<_>>(), vec![field::RGBA, field::TRANSFORM, field::LENGTH]);
    for part in &effect.parts {
        assert_eq!(part.frames.iter().map(|k| k.offset).collect::<Vec<_>>(), vec![0.0, 1.0]);
        assert_eq!(part.frames[0].easing, Easing::linear(), "a script's keyframes ease linearly by default");
        assert_eq!((part.duration, part.iterations, part.easing.clone()), (1000.0, 1.0, Easing::linear()));
    }
    assert_eq!(effect.parts[0].frames[0].rgba, 0x0000FFFF);
    for t in [0.0, 0.25, 0.5, 1.0] {
        let (c, rgba, transform, width) = (css.at(t), effect.parts[0].at(t), effect.parts[1].at(t), effect.parts[2].at(t));
        assert_eq!(rgba.rgba, c.rgba, "{t}");
        assert_eq!(transform.transform, c.transform, "{t}");
        assert_eq!(width.lengths, c.lengths, "{t}");
    }
    // A script's keyframes are their own: the page is as it was.
    assert!(p.tree[s].motion.as_ref().and_then(|m| m.animations.as_ref()).is_none());
}

#[test]
fn each_property_is_interpolated_between_the_keyframes_that_give_it() {
    // Motion's `{ opacity: [0, 1], transform: ['scale(0)', 'scale(1.2)', 'scale(1)'] }`: the opacity at 0 and 1 only,
    // so half way at the middle keyframe of the transformation, not the element's own there.
    let mut p = page(".box { width: 100px; height: 50px }", "<div id=s class=box></div>");
    let s = named(&p, "s");
    let keys = [
        key(0.0, &[("opacity", "0"), ("transform", "scale(0)")]),
        key(0.5, &[("transform", "scale(1.2)")]),
        key(1.0, &[("opacity", "1"), ("transform", "scale(1)")]),
    ];
    let effect = p.script_effect(s, &keys, &second()).expect("the effect compiles");
    let opacity = effect.parts.iter().find(|a| a.fields == field::OPACITY).expect("an opacity part");
    let transform = effect.parts.iter().find(|a| a.fields == field::TRANSFORM).expect("a transformation part");
    assert_eq!(opacity.frames.len(), 2);
    assert!(close(opacity.at(0.5).opacity, 0.5), "{}", opacity.at(0.5).opacity);
    assert_eq!(transform.frames.len(), 3);
    assert!(close(transform.at(0.5).transform.a, 1.2), "{:?}", transform.at(0.5).transform);
    // A font's size and its line height write one thing: their keyframes are shared.
    let effect = p.script_effect(s, &[key(1.0, &[("font-size", "20px")]), key(1.0, &[("line-height", "30px")])], &second()).unwrap();
    assert_eq!(effect.parts.len(), 1);
}

#[test]
fn what_cannot_be_interpolated_is_applied_discretely_and_what_blink_ignores_is_ignored() {
    let mut p = page(".box { width: 100px; height: 50px; display: flex }", "<div id=s class=box></div>");
    let s = named(&p, "s");
    let keys = [
        key(0.0, &[("justify-content", "flex-start"), ("animation-name", "x"), ("opacity", "0")]),
        key(1.0, &[("justify-content", "center"), ("--tone", "dark"), ("will-change", "transform"), ("opacity", "1")]),
    ];
    let effect = p.script_effect(s, &keys, &second()).expect("the effect compiles");
    assert_eq!(effect.ignored, vec!["animation-name".to_string(), "will-change".to_string()]);
    assert_eq!(effect.parts.len(), 1, "the opacity");
    let justify = effect.discrete.iter().find(|d| d.property == "justify-content").expect("justify-content");
    // (`flow-start`: what Edge 159 computes of `flex-start`.)
    assert_eq!(justify.at(0.0, None).as_deref(), Some("flow-start"));
    assert_eq!(justify.at(0.49, None).as_deref(), Some("flow-start"));
    assert_eq!(justify.at(0.5, None).as_deref(), Some("center"), "flipped at the eased half way");
    assert_eq!(justify.at(1.0, None).as_deref(), Some("center"));
    // A custom property given at its end only: the element's own (no value) until half way.
    let tone = effect.discrete.iter().find(|d| d.property == "--tone").expect("--tone");
    assert_eq!(tone.at(0.25, None).as_deref(), None);
    assert_eq!(tone.at(0.75, None).as_deref(), Some("dark"));
    // The keyframe's easing moves the flip: ease-in reaches half way late.
    let late = ScriptKeyframe { easing: Easing::parse("ease-in").unwrap(), ..key(0.0, &[("justify-content", "flex-start")]) };
    let effect = p.script_effect(s, &[late, key(1.0, &[("justify-content", "center")])], &second()).unwrap();
    assert_eq!(effect.discrete[0].at(0.6, None).as_deref(), Some("flow-start"));
    assert_eq!(effect.discrete[0].at(0.7, None).as_deref(), Some("center"));
}

#[test]
fn animated_declarations_restyle_the_element_over_its_own_and_go_away() {
    // A custom property its width and its child's use, a height declared !important, a padding in its style attribute.
    let css = ".box { --w: 10px; width: var(--w); height: 20px !important; } .box > p { margin: 0; width: var(--w); height: 5px }";
    let mut p = page(css, "<div id=s class=box style=\"padding-left: 4px\"><p id=c></p></div>");
    let (s, c) = (named(&p, "s"), named(&p, "c"));
    assert_eq!((p.tree[s].style.width.value, p.tree[c].style.width.value), (10.0, 10.0));
    // The animations origin: over the rules and the style attribute, under !important; what inherits follows.
    let given = [("--w", "30px"), ("height", "40px"), ("padding-left", "7px")].map(|(a, b)| (a.to_string(), b.to_string()));
    let moment = |animations: &[(String, String)]| vec![Moment { node: s, animations: animations.to_vec(), ..Default::default() }];
    let (count, _) = p.animate_declarations(moment(&given));
    assert!(count > 0);
    assert_eq!(p.tree[s].style.width.value, 30.0, "its var() follows the animated custom property");
    assert_eq!(p.tree[c].style.width.value, 30.0, "and its child's, which inherits it");
    assert_eq!(p.tree[s].style.height.value, 20.0, "an important declaration is over the animations");
    assert_eq!(p.tree[s].style.padding.left.value, 7.0, "the style attribute is under them");
    // The same again: nothing to do.
    assert_eq!(p.animate_declarations(moment(&given)).0, 0);
    // None any more: its own values.
    p.animate_declarations(moment(&[]));
    assert_eq!((p.tree[s].style.width.value, p.tree[c].style.width.value), (10.0, 10.0));
    assert_eq!(p.tree[s].style.padding.left.value, 4.0);
}

#[test]
fn a_keyframe_s_values_read_back_as_css_computes_them() {
    use lilyframe_compiler::motion::{css_color, css_value_of};
    let mut p = page(".box { width: 100px; height: 50px; background: rgb(0, 0, 255) }", "<div id=s class=box></div>");
    let s = named(&p, "s");
    let keys = [
        key(0.0, &[("opacity", "0"), ("width", "100px"), ("transform", "translateX(0px)"), ("background-color", "rgba(255, 0, 0, 0)")]),
        key(1.0, &[("opacity", "1"), ("width", "200px"), ("transform", "translateX(100px)"), ("background-color", "red")]),
    ];
    let effect = p.script_effect(s, &keys, &second()).unwrap();
    let value = |property: &str, progress: f64| {
        let moved = lilyframe_compiler::motion::fields_of(property);
        effect.parts.iter().filter(|a| a.fields & moved != 0).find_map(|a| css_value_of(property, &a.at(progress)))
    };
    assert_eq!(value("opacity", 0.3).as_deref(), Some("0.3"));
    assert_eq!(value("width", 0.25).as_deref(), Some("125px"));
    assert_eq!(value("transform", 0.5).as_deref(), Some("matrix(1, 0, 0, 1, 50, 0)"));
    assert_eq!(value("background-color", 1.0).as_deref(), Some("rgb(255, 0, 0)"));
    assert_eq!(css_color(0xFF000080), "rgba(255, 0, 0, 0.5)");
    assert_eq!(css_color(0x00000001), "rgba(0, 0, 0, 0.004)");
    // A timing's sampler gives the effect's transformed progress, its parts' own.
    let timing = ScriptTiming { easing: Easing::parse("ease-in").unwrap(), ..second() };
    let sampler = timing.sampler();
    assert!(sampler.frames.is_empty());
    assert_eq!(sampler.sample(500.0, true).progress, Some(Easing::parse("ease-in").unwrap().at(0.5)));
}
