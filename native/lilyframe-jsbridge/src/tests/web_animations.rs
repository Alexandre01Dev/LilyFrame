//! Web Animations (src/dom/js/0867-animations.js) as Chromium gives them: keyframes and timing read back, the
//! Animation's state machine across the frames the host pumps (pending until the next frame, which starts it at its
//! time), its promises and events, replacement, the timelines and the constructors; and the `anim` records the host
//! draws them from. The page's time is the host's clock plus one (PAGE_TIME_OFFSET); a frame's is its due time plus one.

use super::*;

/// The page loaded and run, its first records taken, at the clock's 0; `el` is its paragraph (#label).
fn page() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.call("__lily_pump", "0");
    w.eval("var el = document.getElementById('label'); var seen = [];");
    w
}

/// The `anim` records of the next `__lily_mutations`.
fn records(w: &World) -> Vec<String> {
    let all = w.call("__lily_mutations", "");
    let mut out = Vec::new();
    let mut rest = all.as_str();
    while let Some(at) = rest.find(r#"{"o":"anim""#) {
        let tail = &rest[at..];
        // (A record's end: its braces balanced; no string of these has one.)
        let mut depth = 0;
        let end = tail
            .char_indices()
            .find(|&(_, c)| {
                depth += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .map(|(i, _)| i + 1)
            .unwrap();
        out.push(tail[..end].to_string());
        rest = &tail[end..];
    }
    out
}

#[test]
fn keyframes_in_both_forms_read_back_as_chromium_gives_them() {
    let w = page();
    // A list of keyframes: their own offsets kept (null when not given), the computed ones spaced; easing serialized.
    assert_eq!(
        w.eval("JSON.stringify(new KeyframeEffect(null, [{opacity: 0, easing: 'ease-in'}, {opacity: 0.5, offset: 0.3}, {opacity: 1, transform: 'translateX(10px)', composite: 'add'}]).getKeyframes())"),
        r#"[{"offset":null,"easing":"ease-in","composite":"auto","opacity":"0","computedOffset":0},{"offset":0.3,"easing":"linear","composite":"auto","opacity":"0.5","computedOffset":0.3},{"offset":null,"easing":"linear","composite":"add","opacity":"1","transform":"translateX(10px)","computedOffset":1}]"#
    );
    // Property-indexed: each property's values spaced on its own, merged by offset, the properties in code point order;
    // the offsets and easings given to the keyframes in order, the easings repeated.
    assert_eq!(
        w.eval("JSON.stringify(new KeyframeEffect(null, {opacity: [0, 0.4, 1], marginLeft: ['0px', '10px'], easing: ['ease', 'steps(2, end)'], offset: [0, 0.25]}).getKeyframes())"),
        r#"[{"offset":0,"easing":"ease","composite":"auto","marginLeft":"0px","opacity":"0","computedOffset":0},{"offset":0.25,"easing":"steps(2)","composite":"auto","opacity":"0.4","computedOffset":0.25},{"offset":null,"easing":"ease","composite":"auto","marginLeft":"10px","opacity":"1","computedOffset":1}]"#
    );
    // A single value is the last keyframe; what is not animatable (animation-*, will-change, a prefixed name) is left
    // out; float is cssFloat; a custom property is kept as written.
    assert_eq!(
        w.eval("JSON.stringify(new KeyframeEffect(null, {opacity: 1, animationName: ['a', 'b'], willChange: 'opacity', webkitTransform: 'none', cssFloat: ['left', 'right'], '--x': ['1', '2']}).getKeyframes())"),
        r#"[{"offset":null,"easing":"linear","composite":"auto","--x":"1","cssFloat":"left","computedOffset":0},{"offset":null,"easing":"linear","composite":"auto","--x":"2","cssFloat":"right","opacity":"1","computedOffset":1}]"#
    );
    // The easings Chromium serializes its own way.
    assert_eq!(
        w.eval("['step-start', 'step-end', 'steps(3, jump-both)', 'cubic-bezier(0.1, 0.2, 0.3, 1.5)', 'linear(0, 0.5 25%, 1)', 'EASE-OUT'].map((easing) => new KeyframeEffect(null, [{easing}]).getKeyframes()[0].easing).join(' | ')"),
        "steps(1, start) | steps(1) | steps(3, jump-both) | cubic-bezier(0.1, 0.2, 0.3, 1.5) | linear(0 0%, 0.5 25%, 1 100%) | ease-out"
    );
    // What throws, and with what (Blink's messages).
    let thrown = |code: &str| w.eval(&format!("(() => {{ try {{ {code}; return 'no'; }} catch (e) {{ return e.name + ': ' + e.message; }} }})()"));
    assert_eq!(thrown("new KeyframeEffect(null, [{offset: 0.6}, {offset: 0.2}])"), "TypeError: Failed to construct 'KeyframeEffect': Offsets must be monotonically non-decreasing.");
    assert_eq!(thrown("new KeyframeEffect(null, [{offset: 0.6}, {offset: -1}])"), "TypeError: Failed to construct 'KeyframeEffect': Offsets must be null or in the range [0,1].");
    assert_eq!(thrown("new KeyframeEffect(null, [{opacity: 0, easing: 'cubic-bezier(2, 0, 1, 1)'}])"), "TypeError: Failed to construct 'KeyframeEffect': 'cubic-bezier(2, 0, 1, 1)' is not a valid value for easing");
    // A CSS number needs a digit after its dot (CSS Syntax): Chromium reads "1." as 1 then a "." delimiter.
    for easing in ["cubic-bezier(1., 0, 1, 1)", "linear(0, 1.)", "linear(0, 1 50.%, 1)"] {
        assert_eq!(
            thrown(&format!("new KeyframeEffect(null, [{{easing: '{easing}'}}])")),
            format!("TypeError: Failed to construct 'KeyframeEffect': '{easing}' is not a valid value for easing")
        );
    }
    assert_eq!(
        w.eval("['cubic-bezier(.5, 0, 1, 1)', 'linear(0, 1.0)', 'linear(0, .5 50%, 1e0)'].map((easing) => new KeyframeEffect(null, [{easing}]).getKeyframes()[0].easing).join(' | ')"),
        "cubic-bezier(0.5, 0, 1, 1) | linear(0 0%, 1 100%) | linear(0 0%, 0.5 50%, 1 100%)"
    );
    assert_eq!(thrown("new KeyframeEffect(null, {opacity: [0, 1], easing: ['linear', 'linear', 'nope']})"), "TypeError: Failed to construct 'KeyframeEffect': 'nope' is not a valid value for easing");
    let not_object = thrown("new KeyframeEffect(null, [{opacity: 0}, 5])");
    assert!(not_object.starts_with("TypeError: "), "{not_object}");
    assert_eq!(thrown("el.animate()"), "TypeError: Failed to execute 'animate' on 'Element': 1 argument required, but only 0 present.");
    assert_eq!(thrown("el.animate(5)"), "TypeError: Failed to execute 'animate' on 'Element': The provided value is not of type 'object'.");
    assert_eq!(thrown("el.animate(null).cancel()"), "no");
    assert_eq!(thrown("new KeyframeEffect(el, null, {pseudoElement: 'before'})"), "SyntaxError: Failed to construct 'KeyframeEffect': A valid pseudo-selector must be null or start with ::.");
    // A legacy pseudo-element's single colon is made two; composite takes its enumeration's values only.
    assert_eq!(
        w.eval("var k = new KeyframeEffect(el, null, {pseudoElement: ':before', composite: 'accumulate'}); var was = k.composite; k.composite = 'bogus'; k.pseudoElement + ' ' + was + ' ' + k.composite"),
        "::before accumulate accumulate"
    );
    // setKeyframes replaces them; the iterator protocol is followed (a generator).
    assert_eq!(
        w.eval("k.setKeyframes((function* () { yield {opacity: 0.25}; yield {opacity: 0.75}; })()); k.getKeyframes().map((f) => f.opacity + '@' + f.computedOffset).join(' ')"),
        "0.25@0 0.75@1"
    );
}

#[test]
fn timing_defaults_and_computed_timing_are_chromiums() {
    let w = page();
    assert_eq!(
        w.eval("var e = new KeyframeEffect(null, null); JSON.stringify(e.getTiming())"),
        r#"{"delay":0,"direction":"normal","duration":"auto","easing":"linear","endDelay":0,"fill":"auto","iterationStart":0,"iterations":1}"#
    );
    assert_eq!(
        w.eval("JSON.stringify(e.getComputedTiming())"),
        r#"{"delay":0,"direction":"normal","duration":0,"easing":"linear","endDelay":0,"fill":"none","iterationStart":0,"iterations":1,"activeDuration":0,"currentIteration":null,"endTime":0,"localTime":null,"progress":null}"#
    );
    // A number for options is the duration; a string too, through ToNumber; NaN, a negative duration or iteration
    // count, a bad easing throw TypeErrors, and nothing of the update is kept.
    assert_eq!(w.eval("el.animate(null, '120').effect.getTiming().duration"), "120");
    let thrown = |code: &str| w.eval(&format!("(() => {{ try {{ {code}; return 'no'; }} catch (e) {{ return e.name; }} }})()"));
    for bad in ["el.animate(null, 'abc')", "e.updateTiming({duration: -1})", "e.updateTiming({iterations: -1})", "e.updateTiming({iterationStart: -0.5})",
        "e.updateTiming({duration: 'forever'})", "e.updateTiming({delay: 10, easing: 'bounce'})", "e.updateTiming({fill: 'sideways'})", "e.updateTiming({delay: Infinity})"]
    {
        assert_eq!(thrown(bad), "TypeError", "{bad}");
    }
    assert_eq!(w.eval("e.getTiming().delay"), "0", "a failed update changes nothing");
    // At times the frames give: started at the first frame (16 ms in: 17), then 175 ms into a 50 ms delay and two
    // alternating iterations of 100 ms, the second running backwards.
    w.eval("var a = el.animate({opacity: [0, 1]}, {duration: 100, delay: 50, iterations: 2, direction: 'alternate', fill: 'both'});");
    w.call("__lily_pump", "16");
    assert_eq!(w.eval("a.startTime"), "17");
    w.call("__lily_pump", "191");
    assert_eq!(
        w.eval("var c = a.effect.getComputedTiming(); [c.localTime, c.activeDuration, c.endTime, c.currentIteration, c.progress, c.duration, c.fill].join()"),
        "175,200,250,1,0.75,100,both"
    );
    // A step easing of the effect: in the before phase (filling backwards), at its start, the step is not taken yet.
    w.eval("var b = el.animate({opacity: [0, 1]}, {duration: 100, delay: 50, fill: 'both', easing: 'steps(2, start)'});");
    w.call("__lily_pump", "207");
    assert_eq!(w.eval("[b.currentTime, b.effect.getComputedTiming().progress].join()"), "0,0");
    w.call("__lily_pump", "283");
    assert_eq!(w.eval("[b.currentTime, b.effect.getComputedTiming().progress].join()"), "76,0.5");
    // Updated while it runs: its end moves (overallProgress follows).
    w.eval("b.effect.updateTiming({duration: 1000, easing: 'step-end'})");
    assert_eq!(w.eval("[b.effect.getTiming().easing, b.effect.getComputedTiming().endTime, b.overallProgress].join()"), "steps(1),1050,0.07238095238095238");
}

#[test]
fn pending_ready_and_finished_follow_the_frames() {
    let w = page();
    w.eval(
        "var a = el.animate({opacity: [0, 1]}, 100);
         seen.push([a.pending, a.playState, a.startTime, a.currentTime, a.playbackRate].join());
         a.ready.then((x) => seen.push('ready ' + (x === a) + ' ' + a.startTime + ' ' + a.pending));
         a.finished.then((x) => seen.push('finished ' + (x === a) + ' ' + a.currentTime + ' ' + a.playState));
         a.onfinish = (e) => seen.push('finish ' + e.currentTime + ' ' + e.timelineTime + ' ' + (e instanceof AnimationPlaybackEvent) + ' ' + e.isTrusted);
         a.addEventListener('finish', () => seen.push('listener'));",
    );
    // Held at 0 until it is ready: the host draws its first keyframe.
    let first = records(&w);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].starts_with(r#"{"o":"anim","k":"set","u":"s1","f":[{"o":0,"e":"linear","d":[["opacity","0"]]},{"o":1,"e":"linear","d":[["opacity","1"]]}],"t":{"d":100,"de":0,"ed":0,"n":1,"s":0,"di":"normal","fi":"none","e":"linear"},"s":{"st":null,"h":0,"r":1},"i":5"#), "{first:?}");
    // Ready at the next frame (16 ms in), started at its time; then the frame of its end, 100 ms later.
    assert_eq!(w.call("__lily_pump", "16"), "116.001");
    assert_eq!(w.eval("seen.join(' | ')"), "true,running,,0,1 | ready true 17 false");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":17,"h":null,"r":1}}"#]);
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("[a.currentTime, a.playState, a.effect.getComputedTiming().progress].join()"), "44,running,0.44");
    assert!(records(&w).is_empty(), "nothing to tell the host while it runs");
    // Finished at that frame: the promise first, then the event (the handler, then the listener), at its end.
    assert_eq!(w.call("__lily_pump", "116.001"), "");
    assert_eq!(
        w.eval("seen.slice(2).join(' | ')"),
        "finished true 100 finished | finish 100 117.001 true true | listener"
    );
    // Not filling: the host lets it go.
    assert_eq!(records(&w), [r#"{"o":"anim","k":"cancel","u":"s1"}"#]);
    assert_eq!(w.eval("el.getAnimations().length + ' ' + document.getAnimations().length"), "0 0");
    // Played again: rewound, a new finished promise, pending again.
    assert_eq!(w.eval("var old = a.finished; a.play(); [a.currentTime, a.pending, a.finished !== old, a.playState].join()"), "0,true,true,running");
}

#[test]
fn pause_reverse_seek_rate_and_finish() {
    let w = page();
    w.eval("var a = el.animate({opacity: [0, 1]}, {duration: 1000, iterations: Infinity});");
    w.call("__lily_pump", "16");
    records(&w);
    // An infinite one has no end to finish at.
    assert_eq!(w.eval("try { a.finish(); 'no' } catch (e) { e.name + ': ' + e.message }"), "InvalidStateError: Failed to execute 'finish' on 'Animation': Cannot finish Animation with an infinite target effect end.");
    w.call("__lily_pump", "116");
    // Paused: pending until the next frame, which holds it at that frame's time.
    assert_eq!(w.eval("a.pause(); [a.playState, a.pending, a.currentTime].join()"), "paused,true,100");
    assert_eq!(w.call("__lily_pump", "132"), "");
    assert_eq!(w.eval("[a.playState, a.pending, a.currentTime, a.startTime].join()"), "paused,false,116,");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":null,"h":116,"r":1}}"#]);
    w.call("__lily_pump", "500");
    assert_eq!(w.eval("a.currentTime"), "116", "held across pumps");
    // Seeked, its rate changed (the current time kept), then reversed: the new rate pending until the next frame.
    assert_eq!(w.eval("a.currentTime = 50; a.playbackRate = 2; a.reverse(); [a.currentTime, a.playbackRate, a.playState, a.pending].join()"), "50,2,running,true");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":null,"h":50,"r":2}}"#]);
    assert_eq!(w.call("__lily_pump", "516"), "541.001");
    assert_eq!(w.eval("[a.currentTime, a.playbackRate, a.startTime].join()"), "50,-2,542");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":542,"h":null,"r":-2}}"#]);
    w.call("__lily_pump", "526");
    assert_eq!(w.eval("a.currentTime"), "30");
    // Back at 0: finished there (an infinite effect finishes running backwards), and let go (not filling).
    assert_eq!(w.call("__lily_pump", "541.001"), "");
    assert_eq!(w.eval("[a.currentTime, a.playState].join()"), "0,finished");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"cancel","u":"s1"}"#]);

    // updatePlaybackRate on a running one: pending until the next frame, which keeps its time there.
    let w = page();
    w.eval("var b = el.animate({opacity: [0, 1]}, 1000);");
    w.call("__lily_pump", "16");
    w.call("__lily_pump", "116");
    assert_eq!(w.eval("b.updatePlaybackRate(0.5); [b.playbackRate, b.pending, b.currentTime].join()"), "1,true,100");
    records(&w);
    w.call("__lily_pump", "132");
    assert_eq!(w.eval("[b.playbackRate, b.pending, b.currentTime, b.startTime].join()"), "0.5,false,116,-99");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":-99,"h":null,"r":0.5}}"#]);
    // finish() jumps to the end at once, the promise resolved synchronously (its reaction in the next microtask).
    assert_eq!(
        w.eval("var c = el.animate({opacity: [0, 1]}, {duration: 300}); var done = false; c.finished.then(() => done = true); c.finish(); [c.playState, c.currentTime, c.pending, c.startTime].join()"),
        "finished,300,false,-167"
    );
    assert_eq!(w.eval("done"), "true");
    // A rate of 0 cannot finish.
    assert_eq!(w.eval("try { c.playbackRate = 0; c.finish(); 'no' } catch (e) { e.name }"), "InvalidStateError");
}

#[test]
fn cancel_rejects_with_an_abort_error_and_fires_cancel() {
    let w = page();
    w.eval(
        "var a = el.animate({opacity: [0, 1]}, 1000);
         var ready = a.ready, finished = a.finished;
         ready.then(() => seen.push('ready resolved'), (e) => seen.push('ready ' + e.name + ' ' + (e instanceof DOMException)));
         finished.then(() => seen.push('finished resolved'), (e) => seen.push('finished ' + e.name));
         a.oncancel = (e) => seen.push('cancel ' + e.currentTime + ' ' + e.timelineTime + ' ' + a.playState);",
    );
    assert_eq!(records(&w).len(), 1);
    w.eval("a.cancel(); seen.push([a.playState, a.currentTime, a.startTime, a.pending, a.ready !== ready, a.finished !== finished].join()); a.ready.then((x) => seen.push('new ready ' + (x === a)));");
    // The promises at once (their reactions run after the script); the event at the next frame.
    assert_eq!(w.eval("seen.join(' | ')"), "idle,,,false,true,true | ready AbortError true | finished AbortError | new ready true");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"cancel","u":"s1"}"#]);
    w.call("__lily_pump", "16");
    // (Its timeline's time when it was cancelled.)
    assert_eq!(w.eval("seen[4]"), "cancel null 1 idle");
    // Cancelling an idle one does nothing more; the rejections were handled, so nothing was reported.
    w.eval("a.cancel()");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.length"), "5");
    assert!(!w.host.console.iter().any(|m| m.contains("AbortError") || m.contains("Uncaught")), "{:?}", w.host.console);
}

#[test]
fn replaced_filling_animations_are_removed_unless_persisted_and_commit_styles() {
    let w = page();
    w.eval(
        "var a = el.animate({opacity: [0, 0.5]}, {duration: 100, fill: 'forwards'});
         var b = el.animate({opacity: [1, 0.2]}, {duration: 100, fill: 'forwards'});
         var c = el.animate({opacity: [1, 0.3]}, {duration: 100, fill: 'forwards'});
         var d = el.animate({transform: ['none', 'translateX(5px)']}, {duration: 100, fill: 'forwards'});
         a.persist();
         for (const x of [a, b, c, d]) x.onremove = (e) => seen.push('remove ' + x.effect.getKeyframes()[1].opacity + ' ' + e.currentTime + ' ' + e.timelineTime);",
    );
    assert_eq!(w.eval("el.getAnimations().map((x) => x.replaceState).join()"), "persisted,active,active,active");
    w.call("__lily_pump", "16");
    records(&w);
    w.call("__lily_pump", "116.001");
    // b is the only one whose every property a later finished one fills: removed, with its event; a persisted, d alone
    // on its property.
    assert_eq!(w.eval("seen.join(' | ')"), "remove 0.2 100 117.001");
    assert_eq!(w.eval("[a, b, c, d].map((x) => x.replaceState).join()"), "persisted,removed,active,active");
    assert_eq!(w.eval("el.getAnimations().map((x) => x === a ? 'a' : x === c ? 'c' : x === d ? 'd' : '?').join()"), "a,c,d");
    // The finished ones held at their end; b let go.
    assert_eq!(
        records(&w),
        [
            r#"{"o":"anim","k":"state","u":"s1","s":{"st":null,"h":100,"r":1}}"#,
            r#"{"o":"anim","k":"cancel","u":"s2"}"#,
            r#"{"o":"anim","k":"state","u":"s3","s":{"st":null,"h":100,"r":1}}"#,
            r#"{"o":"anim","k":"state","u":"s4","s":{"st":null,"h":100,"r":1}}"#,
        ]
    );
    // Persisted again, it is the host's again.
    w.eval("b.persist()");
    assert!(records(&w)[0].starts_with(r#"{"o":"anim","k":"set","u":"s2","#));
    // commitStyles: the values the host gives for this animation at its time, into the style attribute.
    assert_eq!(w.eval("c.commitStyles(); el.style.opacity + ' ' + el.getAttribute('style')"), "0.3 opacity: 0.3;");
    assert!(w.host.asked.iter().any(|(op, arg)| op == "anim.values" && arg == r#"{"u":"s3","t":100}"#), "{:?}", w.host.asked.iter().filter(|(op, _)| op.starts_with("anim")).collect::<Vec<_>>());
    let thrown = |code: &str| w.eval(&format!("(() => {{ try {{ {code}; return 'no'; }} catch (e) {{ return e.name; }} }})()"));
    assert_eq!(thrown("new Animation(new KeyframeEffect(el, {opacity: [0, 1]}, {pseudoElement: '::before'})).commitStyles()"), "NoModificationAllowedError");
    assert_eq!(thrown("new Animation(new KeyframeEffect(document.createElement('div'), {opacity: [0, 1]})).commitStyles()"), "InvalidStateError");
    assert_eq!(thrown("new Animation(new KeyframeEffect(null, {opacity: [0, 1]})).commitStyles()"), "no");
}

#[test]
fn document_timeline_is_the_frames_time() {
    let w = page();
    assert_eq!(
        w.eval("const t = document.timeline; [t instanceof DocumentTimeline, t instanceof AnimationTimeline, t === document.timeline, t.currentTime, t.duration, Object.prototype.toString.call(t)].join()"),
        "true,true,true,1,,[object DocumentTimeline]"
    );
    assert_eq!(w.eval("try { new AnimationTimeline(); 'no' } catch (e) { e.name }"), "TypeError");
    // Within a frame, the frame's time (the animation frame callbacks'); a document without a window has none.
    w.eval("requestAnimationFrame((time) => seen.push(time + ' ' + document.timeline.currentTime));");
    w.call("__lily_pump", "16");
    assert_eq!(w.eval("seen.join()"), "17 17");
    assert_eq!(w.eval("String(document.implementation.createHTMLDocument('').timeline.currentTime)"), "null");
    // A timeline of its own origin: its times from there; the host is told the page's.
    assert_eq!(w.eval("var o = new DocumentTimeline({originTime: 10}); o.currentTime"), "7");
    w.eval("var a = new Animation(new KeyframeEffect(el, {opacity: [0, 1]}, 100), o); a.play();");
    records(&w);
    w.call("__lily_pump", "32");
    assert_eq!(w.eval("[a.startTime, a.currentTime, o.currentTime].join()"), "23,0,23");
    assert_eq!(records(&w), [r#"{"o":"anim","k":"state","u":"s1","s":{"st":33,"h":null,"r":1}}"#]);
    // An animation on no timeline plays nothing: pending, its time held.
    assert_eq!(w.eval("var n = new Animation(new KeyframeEffect(el, {opacity: [0, 1]}, 100), null); n.play(); [n.playState, n.pending, n.currentTime].join()"), "running,true,0");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("[n.pending, n.currentTime].join()"), "true,0");
}

#[test]
fn animation_and_keyframe_effect_constructors() {
    let w = page();
    assert_eq!(
        w.eval("var e = new KeyframeEffect(el, {opacity: [0, 1]}, {duration: 100}); var a = new Animation(e); [a.playState, a.effect === e, a.timeline === document.timeline, a.currentTime, a.startTime, a.pending, e.target === el, a.id, a instanceof EventTarget, Object.prototype.toString.call(a)].join()"),
        "idle,true,true,,,false,true,,true,[object Animation]"
    );
    w.eval("a.ready.then((x) => seen.push('ready ' + (x === a)));");
    assert_eq!(w.eval("seen.join()"), "ready true", "an idle animation's ready promise is resolved");
    assert_eq!(w.eval("el.getAnimations().length"), "0", "not listed until played");
    assert!(records(&w).is_empty(), "nor drawn");
    // A copy: its own keyframes and timing, the same target.
    assert_eq!(
        w.eval("var copy = new KeyframeEffect(e); [copy !== e, copy.target === el, JSON.stringify(copy.getKeyframes()) === JSON.stringify(e.getKeyframes()), copy.getTiming().duration].join()"),
        "true,true,true,100"
    );
    // An effect given to another animation leaves the first.
    assert_eq!(w.eval("var b = new Animation(e); [a.effect, b.effect === e].join()"), ",true");
    assert_eq!(w.eval("b.play(); b.id = 'mine'; [b.playState, el.getAnimations()[0] === b, el.getAnimations()[0].id].join()"), "running,true,mine");
    w.call("__lily_pump", "16");
    assert_eq!(w.eval("b.startTime"), "17");
    let thrown = |code: &str| w.eval(&format!("(() => {{ try {{ {code}; return 'no'; }} catch (e) {{ return e.name; }} }})()"));
    assert_eq!(thrown("new AnimationEffect()"), "TypeError");
    assert_eq!(thrown("new KeyframeEffect()"), "TypeError");
    assert_eq!(thrown("new KeyframeEffect({})"), "TypeError");
    assert_eq!(thrown("new Animation({})"), "TypeError");
    assert_eq!(thrown("Animation.prototype.play.call({})"), "TypeError");
    // An animation with no effect plays and finishes at once (its end is 0).
    assert_eq!(w.eval("var n = new Animation(); n.play(); [n.playState, n.pending].join()"), "finished,true");
    // getAnimations with {subtree}: the body's descendants'.
    assert_eq!(w.eval("[document.body.getAnimations().length, document.body.getAnimations({subtree: true}).length, document.getAnimations().length].join()"), "0,1,1");
}

#[test]
fn start_view_transition_settles_as_a_skipped_one() {
    let w = page();
    w.eval(
        "var t = document.startViewTransition(() => { seen.push('update'); });
         seen.push('started ' + (t instanceof ViewTransition) + ' ' + Object.prototype.toString.call(t));
         t.updateCallbackDone.then((x) => seen.push('done ' + x));
         t.ready.catch((e) => seen.push('ready ' + e.name + ' ' + e.message + ' ' + (e instanceof DOMException)));
         t.finished.then((x) => seen.push('finished ' + x));
         Promise.resolve().then(() => seen.push('microtask'));",
    );
    // Skipped at once: ready rejected; the update callback is a task, after the script and its microtasks.
    assert_eq!(w.eval("seen.join(' | ')"), "started true [object ViewTransition] | ready AbortError Transition was skipped true | microtask");
    w.call("__lily_pump", "1");
    assert_eq!(w.eval("seen.slice(3).join(' | ')"), "update | done undefined | finished undefined");
    // The options dictionary: its types (a setlike), its update callback; a rejected update rejects updateCallbackDone
    // and finished with its reason, as a throwing one does.
    w.eval(
        "seen = [];
         var u = document.startViewTransition({update: () => Promise.reject(new Error('no')), types: ['slide', 'x']});
         seen.push([...u.types].join() + ' ' + u.types.has('slide') + ' ' + u.types.size);
         u.updateCallbackDone.catch((e) => seen.push('done ' + e.message));
         u.finished.catch((e) => seen.push('finished ' + e.message));
         var v = document.startViewTransition(() => { throw new TypeError('boom'); });
         v.updateCallbackDone.catch((e) => seen.push('done ' + e.name + ' ' + e.message));
         v.finished.catch((e) => seen.push('finished ' + e.message));
         var none = document.startViewTransition();
         none.finished.then(() => seen.push('none finished'));",
    );
    w.call("__lily_pump", "2");
    assert_eq!(w.eval("seen.join(' | ')"), "slide,x true 2 | done no | finished no | done TypeError boom | finished boom | none finished");
    // What is not a callback nor a dictionary, or an update that is not a function: TypeErrors.
    assert_eq!(
        w.eval("try { document.startViewTransition({update: 1}); } catch (e) { e.name + ': ' + e.message }"),
        "TypeError: Failed to execute 'startViewTransition' on 'Document': Failed to read the 'update' property from 'StartViewTransitionOptions': The provided value is not a function."
    );
    assert_eq!(w.eval("try { new ViewTransition(); } catch (e) { e.name + ': ' + e.message }"), "TypeError: Illegal constructor");
    // A skipped transition nobody listens to reports nothing (ready's rejection is handled).
    w.eval("document.startViewTransition(() => {}).skipTransition();");
    w.call("__lily_pump", "3");
    assert!(!w.host.console.iter().any(|m| m.contains("AbortError") || m.contains("skipped") || m.contains("Uncaught")), "{:?}", w.host.console);
}

/// The host's CSS transitions and animations of `page()` (`anim.list`, as lilyframe-host lists them, out of order): on
/// #outer (7) `spin` (second in its animation-name, running) and `fade` (first, paused at 500 ms), on #label (5)
/// `pulse`; on #go (8) one transition of two properties (its border… here `opacity` and `color`), on #label `width`.
const CSS_LIST: &str = r#"[
 {"u":"a2","k":"a","i":7,"n":"spin","x":1,"g":0,"t":{"d":1000,"de":0,"n":null,"di":"normal","fi":"none"},"s":{"st":1,"h":null,"r":1},"c":0},
 {"u":"a1","k":"a","i":7,"n":"fade","x":0,"g":0,"t":{"d":2000,"de":0,"n":1,"di":"alternate","fi":"both"},"s":{"st":null,"h":500,"r":1},"c":0},
 {"u":"a3","k":"a","i":5,"n":"pulse","x":0,"g":0,"t":{"d":1000,"de":0,"n":1,"di":"normal","fi":"none"},"s":{"st":1,"h":null,"r":1},"c":0},
 {"u":"t4","k":"t","i":8,"n":"opacity","x":0,"g":1,"t":{"d":300,"de":0,"n":1,"di":"normal","fi":"backwards"},"s":{"st":1,"h":null,"r":1},"c":0},
 {"u":"t4.1","k":"t","i":8,"n":"color","x":0,"g":1,"t":{"d":300,"de":0,"n":1,"di":"normal","fi":"backwards"},"s":{"st":1,"h":null,"r":1},"c":0},
 {"u":"t5","k":"t","i":5,"n":"width","x":0,"g":1,"t":{"d":400,"de":0,"n":1,"di":"normal","fi":"backwards"},"s":{"st":1,"h":null,"r":1},"c":0}
]"#;

/// The animations of an element's `::before` and `::after` are of its subtree, after its own (Chromium 152).
#[test]
fn the_animations_of_pseudo_elements_are_after_their_elements_own() {
    let mut w = page();
    let of = |uid: &str, pseudo: &str| format!(
        r#"{{"u":"{uid}","k":"a","i":7,"p":"{pseudo}","n":"spin","x":0,"g":0,"t":{{"d":1000,"de":0,"n":1,"di":"normal","fi":"none"}},"s":{{"st":1,"h":null,"r":1}},"c":0}}"#
    );
    w.host.anim_list = Some(format!("[{},{},{}]", of("a1", "::after"), of("a2", "::before"), of("a3", "")));
    let of = "(list) => list.map((a) => a.effect.target.id + ' ' + a.effect.pseudoElement).join()";
    assert_eq!(w.eval(&format!("({of})(document.getAnimations())")), "outer null,outer ::before,outer ::after");
    assert_eq!(w.eval(&format!("({of})(document.getElementById('outer').getAnimations())")), "outer null");
    assert_eq!(w.eval(&format!("({of})(document.getElementById('outer').getAnimations({{subtree: true}}))")), "outer null,outer ::before,outer ::after");
}

#[test]
fn get_animations_orders_transitions_css_animations_then_scripts() {
    let mut w = page();
    w.host.anim_list = Some(CSS_LIST.to_string());
    w.eval("var script = el.animate({opacity: [0, 1]}, 1000);");
    records(&w);
    let names = "(list) => list.map((a) => a.constructor.name + ':' + (a.animationName || a.transitionProperty || 'script')).join(' ')";
    // Chromium's composite order: the transitions (by their owning element's tree order, then generation, then
    // property), the CSS animations (by owning element, then place in animation-name), then the script's.
    assert_eq!(
        w.eval(&format!("({names})(document.getAnimations())")),
        "CSSTransition:width CSSTransition:color CSSTransition:opacity CSSAnimation:pulse CSSAnimation:fade CSSAnimation:spin Animation:script"
    );
    assert!(w.host.asked.iter().any(|(op, arg)| op == "anim.list" && arg == "{}"));
    // An element's own, its subtree's, the same objects each time.
    assert_eq!(w.eval(&format!("({names})(document.getElementById('outer').getAnimations())")), "CSSAnimation:fade CSSAnimation:spin");
    assert_eq!(
        w.eval(&format!("({names})(document.getElementById('outer').getAnimations({{subtree: true}}))")),
        "CSSTransition:color CSSTransition:opacity CSSAnimation:fade CSSAnimation:spin"
    );
    assert_eq!(w.eval("document.getAnimations()[4] === document.getElementById('outer').getAnimations()[0]"), "true");
    // What each is: its interface, its effect on its owning element with its CSS timing, its time as the host has it.
    w.eval("var [width, color, opacity, pulse, fade, spin] = document.getAnimations();");
    assert_eq!(
        w.eval("[Object.prototype.toString.call(fade), fade instanceof Animation, Object.prototype.toString.call(width), width instanceof CSSTransition, fade.effect.target.id, color.effect.target.id].join()"),
        "[object CSSAnimation],true,[object CSSTransition],true,outer,go"
    );
    assert_eq!(w.eval("JSON.stringify(fade.effect.getTiming())"), r#"{"delay":0,"direction":"alternate","duration":2000,"easing":"linear","endDelay":0,"fill":"both","iterationStart":0,"iterations":1}"#);
    assert_eq!(w.eval("[width.effect.getTiming().fill, spin.effect.getTiming().iterations, fade.playState, fade.currentTime, spin.playState, spin.startTime].join()"), "backwards,Infinity,paused,500,running,1");
    let thrown = |code: &str| w.eval(&format!("(() => {{ try {{ {code}; return 'no'; }} catch (e) {{ return e.name + ': ' + e.message; }} }})()"));
    assert_eq!(thrown("new CSSAnimation()"), "TypeError: Illegal constructor");
    assert_eq!(thrown("new CSSTransition()"), "TypeError: Illegal constructor");
    assert_eq!(thrown("Object.getOwnPropertyDescriptor(CSSAnimation.prototype, 'animationName').get.call(width)"), "TypeError: Failed to execute 'animationName' on 'CSSAnimation': Illegal invocation");
    // Paused by script: its time sent to the host (a `state` record of its uid; never a `set`), at the next frame its
    // time held; cancelled: a `cancel` record, idle from then on though the host lists it until its next frame.
    w.eval("pulse.pause(); spin.cancel();");
    let sent = records(&w);
    assert!(sent.contains(&r#"{"o":"anim","k":"state","u":"a3","s":{"st":1,"h":null,"r":1}}"#.to_string()), "{sent:?}");
    assert!(sent.contains(&r#"{"o":"anim","k":"cancel","u":"a2"}"#.to_string()), "{sent:?}");
    assert!(!sent.iter().any(|r| r.contains(r#""k":"set","u":"a"#) || r.contains(r#""k":"set","u":"t"#)), "{sent:?}");
    w.call("__lily_pump", "100");
    let sent = records(&w);
    assert!(sent.iter().any(|r| r.starts_with(r#"{"o":"anim","k":"state","u":"a3","s":{"st":null,"h":"#)), "{sent:?}");
    assert_eq!(w.eval("[pulse.playState, spin.playState].join()"), "paused,idle");
    assert_eq!(w.eval(&format!("({names})(document.getAnimations())")), "CSSTransition:width CSSTransition:color CSSTransition:opacity CSSAnimation:pulse CSSAnimation:fade Animation:script");
    // One the host no longer lists that no script set: cancelled by its style (idle, its cancel event).
    w.host.anim_list = Some(CSS_LIST.replace(r#" {"u":"t5""#, r#" {"u":"gone""#).replace(r#""u":"gone","k":"t""#, r#""u":"gone","k":"x""#));
    w.eval("width.oncancel = () => seen.push('cancel ' + width.transitionProperty);");
    assert_eq!(w.eval(&format!("({names})(document.getAnimations())")), "CSSTransition:color CSSTransition:opacity CSSAnimation:pulse CSSAnimation:fade Animation:script");
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("[width.playState, seen.join()].join()"), "idle,cancel width");
}

/// An animation along a scroll (Scroll-driven Animations 1): the host keeps it at rest, and is told where it is at each
/// scroll, the user's or a script's; nothing is asked of a page whose rules have none.
#[test]
fn an_animation_along_a_scroll_is_told_where_it_is() {
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let id = w.eval("var el = document.getElementById('label'); Object.defineProperty(document.scrollingElement, 'scrollHeight', { get: () => 700 + innerHeight }); ''");
    assert_eq!(id, "");
    let owner: i32 = 5;
    let entry = |k: &str| format!(r#"[{{"u":"a7","k":"{k}","i":{owner},"p":"","n":"grow","x":0,"g":0,"t":{{"d":1000,"de":0,"n":1,"di":"normal","fi":"both"}},"s":{{"st":null,"h":0,"r":1}},"c":0}}]"#);
    w.host.anim_list = Some(entry("a"));
    let style = |timeline: &'static str, from: &'static str, to: &'static str| {
        vec![("animation-timeline", timeline), ("animation-range-start", from), ("animation-range-end", to), ("writing-mode", "horizontal-tb"), ("overflow-x", "visible"), ("overflow-y", "visible")]
    };
    for other in ["1\t", "2\t", "3\t", "4\t"] {
        w.host.computed.insert(other, style("auto", "normal", "normal"));
    }
    w.host.computed.insert("5\t", style("scroll()", "normal", "normal"));
    let at = |w: &World| -> Option<f64> {
        let all = records(w);
        let last = all.iter().rev().find(|r| r.contains(r#""u":"a7""#))?;
        last.split(r#""h":"#).nth(1)?.split(',').next()?.parse().ok()
    };
    // No rule moves one along a scroll: nothing is told.
    w.call("__lily_scrolled", "[null,0,70]");
    assert_eq!(at(&w), None);
    w.host.anim_driven = true;
    w.eval("document.body.append('x')");
    at(&w);
    w.call("__lily_scrolled", "[null,0,350]");
    assert_eq!(at(&w), Some(500.0), "half of what can be scrolled");
    // (The host is asked for those that may follow one, not for every animation of the page.)
    let lists: Vec<&str> = w.host.asked.iter().filter(|(op, _)| *op == "anim.list").map(|(_, arg)| arg.as_str()).collect();
    assert!(!lists.is_empty() && lists.iter().all(|arg| *arg == r#"{"driven":1}"#), "{lists:?}");
    // One of the clock's beside it, from a host that gives them all: its style is not asked.
    let clock = entry("a").replace(r#""u":"a7""#, r#""u":"a8""#).replace(r#""i":5"#, r#""i":4"#).replace(r#""d":1000"#, r#""d":300"#);
    w.host.anim_list = Some(format!("[{},{}]", &entry("a")[1..entry("a").len() - 1], &clock[1..clock.len() - 1]));
    let before = w.host.asked.len();
    w.call("__lily_scrolled", "[null,0,350]");
    assert!(!w.host.asked[before..].iter().any(|(op, arg)| op == "computed" && arg.starts_with("4\t") && arg.ends_with("animation-timeline")));
    w.host.anim_list = Some(entry("a"));
    // From a host that says what it goes along: no style of it is asked, and the writing mode of the box it follows once for all
    // that follow it.
    let told = |uid: &str, range: &str| entry("a").replace(r#""u":"a7""#, &format!(r#""u":"{uid}""#)).replace(r#""c":0}"#, &format!(r#""c":0,"al":["scroll(root)",{range}]}}"#));
    let both = [told("a7", r#""350px","100%""#), told("a9", r#""normal","normal""#)].map(|list| list[1..list.len() - 1].to_string()).join(",");
    w.host.anim_list = Some(format!("[{both}]"));
    let before = w.host.asked.len();
    w.call("__lily_scrolled", "[null,0,385]");
    assert_eq!(at(&w), Some(100.0), "a tenth of the range the host says");
    let asked: Vec<&str> = w.host.asked[before..].iter().filter(|(op, _)| *op == "computed").map(|(_, arg)| arg.as_str()).collect();
    assert!(!asked.iter().any(|arg| arg.contains("animation-")), "{asked:?}");
    // (Once each time they are all told where they are: at the scroll, and once the page has heard of it.)
    let times = w.host.asked[before..].iter().filter(|(op, _)| *op == "anim.list").count();
    assert!((1..=times).contains(&asked.iter().filter(|arg| **arg == "1\t\twriting-mode").count()), "{times}: {asked:?}");
    w.host.anim_list = Some(entry("a"));
    // Between two places of it.
    w.host.computed.insert("5\t", style("scroll()", "350px", "100%"));
    w.call("__lily_scrolled", "[null,0,420]");
    assert_eq!(at(&w), Some(200.0));
    // Scrolled by a script: told at the frame its scroll event comes in.
    w.eval("document.documentElement.scrollTop = 437.5");
    w.call("__lily_pump", "1000");
    assert_eq!(at(&w), Some(250.0));
    // Along no scroll, or a name nothing declares: before its start.
    w.host.computed.insert("5\t", style("--nothing", "normal", "normal"));
    w.call("__lily_scrolled", "[null,0,430]");
    assert_eq!(at(&w), Some(-1.0));
}

/// A view transition the host draws, led a step at a time: its pictures asked for, the update callback once they are taken,
/// `ready` with its boxes, `finished` once nothing of them moves; the page's own frames wait while it is updated.
#[test]
fn a_view_transition_is_led_to_its_end() {
    let mut w = page();
    let steps = |w: &World| -> String { w.host.asked.iter().filter(|(op, _)| op.starts_with("vt.") && op != "vt.state").map(|(op, _)| &op[3..]).collect::<Vec<_>>().join(",") };
    w.host.view_transition = Some(["wait", "run"]);
    w.eval(
        "var t = document.startViewTransition({update: () => { seen.push('update'); return new Promise((r) => { window.updated = r; }); }, types: ['slide']});
         t.updateCallbackDone.then(() => seen.push('done'));
         t.ready.then(() => { seen.push('ready'); document.documentElement.animate({opacity: [0, 1]}, {duration: 6000, pseudoElement: '::view-transition-new(Hero)'}); });
         t.finished.then(() => seen.push('finished ' + document.activeViewTransition));
         seen.push([document.activeViewTransition === t, document.documentElement.matches(':active-view-transition'), t.transitionRoot === document.documentElement].join());
         requestAnimationFrame(() => seen.push('a frame'));",
    );
    assert!(w.call("__lily_mutations", "").contains(r#""n":"viewTransition","v":"slide""#));
    w.call("__lily_pump", "17");
    assert_eq!(w.eval("seen.join(' | ')"), "true,true,true | a frame", "the next frame draws the pictures");
    w.host.view_transition = Some(["ready", "run"]);
    w.call("__lily_pump", "34");
    assert_eq!(w.eval("seen.slice(2).join(' | ')"), "update");
    // (Its update is not over: no frame of the page's.)
    w.eval("requestAnimationFrame(() => seen.push('later'))");
    w.call("__lily_pump", "51");
    assert_eq!(w.eval("seen.slice(3).join(' | ')"), "");
    w.eval("updated()");
    w.call("__lily_pump", "68");
    assert_eq!(w.eval("seen.slice(3).join(' | ')"), "done | ready | later");
    assert_eq!(steps(&w), "arrives,ask,changed,show");
    // The animation of one of its boxes goes to the host by the box's name, its letters as they are.
    let sent = records(&w);
    assert!(sent.iter().any(|r| r.contains(r#""k":"set""#) && r.contains(r#""p":"::view-transition-new(Hero)""#)), "{sent:?}");
    // (One that runs longer than an update may take goes on: its update is over.)
    w.call("__lily_pump", "5000");
    assert_eq!(w.eval("document.activeViewTransition === t"), "true");
    // The host's animations over, the script's not: it goes on.
    w.host.view_transition = Some(["ready", "over"]);
    w.call("__lily_pump", "5017");
    assert_eq!(w.eval("seen.slice(6).join()"), "");
    w.call("__lily_pump", "6300");
    w.call("__lily_pump", "6317");
    assert_eq!(w.eval("seen.slice(6).join() + document.documentElement.matches(':active-view-transition')"), "finished nullfalse");
    assert!(steps(&w).ends_with("step,end"), "{}", steps(&w));
}

/// A page that took another's place, whose pictures its host has (CSS View Transitions 2 §3): told so by `pagereveal`, before
/// any frame of its scripts, its transition on from where its elements are now; without one, told that there is none.
#[test]
fn a_page_arrived_at_is_led_through_the_transition_to_it() {
    let page = r#"window.seen = []; addEventListener('pagereveal', (e) => { const v = e.viewTransition; seen.push(v ? [...v.types].join(' ') : 'none'); if (v) { seen.push(document.activeViewTransition === v); v.updateCallbackDone.then(() => seen.push('updated')); v.ready.then(() => seen.push('ready')); v.finished.then(() => seen.push('finished')); } }); requestAnimationFrame(() => seen.push('a frame'));"#;
    for (from, seen, asked) in [(Some("next deep"), "next deep | true | updated | ready | a frame | finished", "arrives,arrived,changed,show,step,end"), (None, "none | a frame", "arrives")] {
        let mut w = World::new();
        (w.host.view_transition_from, w.host.view_transition) = (from, from.map(|_| ["ready", "over"]));
        w.call("__lily_load", &PAGE.replace("var early = document.getElementById('label');", page));
        w.call("__lily_run", "");
        for now in [17, 34, 51, 68] {
            w.call("__lily_pump", &now.to_string());
        }
        assert_eq!(w.eval("seen.join(' | ')"), seen);
        let steps: Vec<&str> = w.host.asked.iter().filter_map(|(op, _)| op.strip_prefix("vt.")).filter(|op| *op != "state").collect();
        assert_eq!(steps.join(","), asked);
    }
}

/// A page that is left for another of its site hears of the transition between them (`pageswap`), by the types its own rule gives
/// it, before it is hidden; it may skip it: its host is told to stay.
#[test]
fn a_page_that_is_left_hears_of_the_transition_from_it() {
    for (from, skips, seen, stays) in [(Some("gone away"), "", "gone away | hidden", 0), (Some("gone away"), "v.skipTransition()", "gone away | hidden", 1), (None, "", "none | hidden", 0)] {
        let mut w = World::new();
        w.host.view_transition_from = from;
        let page = format!("window.seen = []; addEventListener('pageswap', (e) => {{ const v = e.viewTransition; seen.push(v ? [...v.types].join(' ') : 'none'); if (v) {{ v.ready.catch(() => {{}}); {skips}; }} }}); addEventListener('pagehide', () => seen.push('hidden'));");
        w.call("__lily_load", &PAGE.replace("var early = document.getElementById('label');", &page));
        w.call("__lily_run", "");
        w.call("__lily_leave", "");
        assert_eq!(w.eval("seen.join(' | ')"), seen);
        assert_eq!(w.host.asked.iter().filter(|(op, _)| op == "vt.stay").count(), stays);
    }
}

/// One skipped, by its page, by another one begun, by what the host says or as its page is hidden, never waits: its callback runs,
/// `ready` says why, and the host is told it is over.
#[test]
fn a_view_transition_skipped_waits_for_nothing() {
    let mut w = page();
    let ended = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "vt.end").count();
    w.eval(
        "globalThis.begin = (name) => { const t = document.startViewTransition(() => seen.push(name)); \
           t.ready.catch((e) => seen.push(name + ' ' + e.name + ': ' + e.message)); t.finished.then(() => seen.push(name + ' finished')); return t; }",
    );
    w.host.view_transition = Some(["wait", "run"]);
    w.eval("begin('a').skipTransition()");
    w.call("__lily_pump", "17");
    assert_eq!(w.eval("seen.join(' | ')"), "a AbortError: Transition was skipped. skipTransition() called | a | a finished");
    w.eval("seen = []; begin('b'); begin('c')");
    w.call("__lily_pump", "34");
    assert_eq!(w.eval("seen.join(' | ')"), "b AbortError: Transition was skipped. New ViewTransition started | b | b finished");
    assert_eq!(ended(&w), 2);
    // The page hidden: no frame would come.
    w.eval("seen = []");
    w.call("__lily_visibility", "hidden");
    w.call("__lily_pump", "1500");
    assert_eq!(w.eval("seen.join(' | ')"), "c InvalidStateError: Transition was aborted because of invalid state. The page is hidden | c | c finished");
    assert_eq!(ended(&w), 3);
    w.eval("seen = []; begin('d')");
    w.call("__lily_pump", "3000");
    assert_eq!(w.eval("seen.join(' | ')"), "d InvalidStateError: Transition was aborted because of invalid state. The page is hidden | d | d finished");
    w.call("__lily_visibility", "visible");
    // Two elements of one name.
    w.host.view_transition = Some(["named twice", "run"]);
    w.eval("seen = []; begin('e')");
    w.call("__lily_pump", "3017");
    w.call("__lily_pump", "3034");
    assert_eq!(w.eval("seen.join(' | ')"), "e InvalidStateError: Transition was aborted because of invalid state. Snapshot capture failed | e | e finished");
    // An update that takes too long.
    w.host.view_transition = Some(["ready", "run"]);
    w.eval("seen = []; var slow = document.startViewTransition(() => new Promise(() => {})); slow.ready.catch((e) => seen.push(e.name))");
    w.call("__lily_pump", "3051");
    w.call("__lily_pump", "7500");
    assert_eq!(w.eval("seen.join(' | ')"), "TimeoutError");
}
