//! A slider (input type=range) moved by the user (09-host.js), against what Chromium 152 does with the same pointer and
//! keys: tests_slider.txt is its record, `== <its lines>|<attributes>|<what is around it>`, then
//! `<steps> :: <events, each with the slider's value then or its target> => <value> <s: it has the focus>`. Its lines: 1 when
//! its values go down (2 on lines turned to the left, `sideways-lr`), then 1 when they start at the right or the bottom.
//! (Left out of the record: contextmenu, which comes at the press on macOS and at the release elsewhere: tests_menu.rs; what a removed
//! slider tells, which is any focused element's; dblclick and keypress, which its driver did not ask for.)

use super::*;

const CHROMIUM: &str = include_str!("tests_slider.txt");

const SLIDER: i32 = 5;
const LABEL: i32 = 6;

fn page(lines: &str, attributes: &str, around: &str) -> World {
    let mut w = World::new();
    let (down, back) = lines.split_once(',').unwrap();
    w.host.slider = Some((down.parse().unwrap(), back == "1"));
    let given: String = attributes
        .split_whitespace()
        .map(|a| {
            let (name, value) = a.split_once('=').unwrap_or((a, ""));
            format!(r#","{name}":"{value}""#)
        })
        .collect();
    let slider = format!(r#"{{"i":{SLIDER},"t":"input","a":{{"id":"s","type":"range"{given}}}}}"#);
    let inside = match around {
        "fieldset" => format!(r#"{{"i":4,"t":"fieldset","a":{{"disabled":""}},"c":[{slider}]}}"#),
        "label" => format!(r#"{slider},{{"i":{LABEL},"t":"label","a":{{"for":"s","id":"l"}},"c":[{{"i":7,"x":"Label"}}]}}"#),
        _ => slider,
    };
    let load = format!(r##"{{"href":"file:///site/test.html","viewport":[800,600,1],"document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","c":[{{"i":2,"t":"body","c":[{inside}]}}]}}]}}}}"##);
    w.call("__lily_load", &load);
    w.call("__lily_run", "");
    w.eval(
        r#"var log = [], refuse = null, s = document.getElementById('s'), wrong = [];
           for (const type of ['pointerdown', 'mousedown', 'pointermove', 'mousemove', 'pointerup', 'mouseup', 'click', 'auxclick', 'focus', 'blur', 'focusin', 'focusout',
             'beforeinput', 'input', 'change', 'keydown', 'keyup', 'select', 'gotpointercapture', 'lostpointercapture', 'pointercancel']) addEventListener(type, (e) => {
             if (refuse === type) e.preventDefault();
             if ((type === 'input' && !(e.constructor === Event && e.bubbles && e.composed && !e.cancelable)) || (type === 'change' && !(e.constructor === Event && e.bubbles && !e.composed))) wrong.push(type);
             log.push(type + (e.target === s ? '=' + s.value : ':' + (e.target.id || e.target.tagName)));
           }, true);
           var told = () => log.splice(0).join(' ') + (wrong.length ? ' badly made: ' + wrong : '') + ' => ' + s.value + ' ' + (document.activeElement === s ? 's' : '-');"#,
    );
    w
}

/// What is at a point of the page: the slider (129 x 16 px at (50, 50), its label 150 px lower), else its root.
fn under(x: f64, y: f64, down: bool, around: &str) -> i32 {
    let (wide, high) = if down { (16.0, 129.0) } else { (129.0, 16.0) };
    match (x - 50.0, y - 50.0) {
        (x, y) if x >= 0.0 && y >= 0.0 && x < wide && y < high => SLIDER,
        _ if around == "fieldset" => SLIDER,
        (_, y) if around == "label" && y >= 150.0 => LABEL,
        _ => 1,
    }
}

#[test]
fn a_slider_moves_and_tells_as_chromium_s() {
    let (mut wrong, mut count) = (Vec::new(), 0);
    let (mut w, mut case, mut down, mut around) = (page("0,0", "", ""), "", false, "");
    for line in CHROMIUM.lines().filter(|l| !l.is_empty()) {
        if let Some(head) = line.strip_prefix("== ") {
            let [lines, attributes, beside] = head.splitn(3, '|').collect::<Vec<_>>()[..] else { panic!("{head}") };
            w = page(lines, attributes, beside);
            (case, down, around) = (head, !lines.starts_with('0'), beside);
            continue;
        }
        let (steps, expected) = line.split_once(" ::").unwrap();
        let mut unscrolled = true;
        for step in steps.split(" ; ") {
            let mut words = step.split_whitespace();
            match words.next().unwrap() {
                "hear" => {
                    w.eval("log.length = 0");
                }
                "js" => {
                    w.eval(step.strip_prefix("js ").unwrap());
                }
                "key" => {
                    let (key, held) = (words.next().unwrap(), words.next().unwrap().parse::<u8>().unwrap());
                    let [alt, ctrl, meta, shift] = [1, 2, 4, 8].map(|bit| held & bit != 0);
                    let init = format!(r#"{{"key":"{key}","altKey":{alt},"ctrlKey":{ctrl},"metaKey":{meta},"shiftKey":{shift}}}"#);
                    let answer = w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keydown","init":{init}}}"#));
                    unscrolled = !answer.is_empty() || key == "Enter" || w.eval("document.activeElement === s") != "true";
                    w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keyup","init":{init}}}"#));
                }
                kind => {
                    let (x, y) = words.next().unwrap().split_once(',').unwrap();
                    let button = if words.next() == Some("right") { 2 } else { 0 };
                    let kind = match kind {
                        "mouseMoved" => "move",
                        "mousePressed" => "down",
                        _ => "up",
                    };
                    let target = under(x.parse().unwrap(), y.parse().unwrap(), down, around);
                    w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":{target},"init":{{"x":{x},"y":{y},"button":{button}}}}}"#));
                }
            }
        }
        let got = w.eval("told()");
        count += 1;
        if got.trim() != expected.trim() || !unscrolled {
            wrong.push(format!("{case}, {steps}:\n  ours     {}{}\n  chromium {}", got.trim(), if unscrolled { "" } else { " (and the page scrolls)" }, expected.trim()));
        }
    }
    assert!(count > 200 && wrong.is_empty(), "{} of {count} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// The value of a slider a script makes: what Chromium 152 answers to the same lines.
#[test]
fn a_slider_keeps_its_value_when_its_range_changes() {
    let w = page("0,0", "", "");
    let made = |given: &str| w.eval(&format!("Object.assign(document.createElement('input'), {{ type: 'range' }}, {given}).value"));
    let cases = [
        ("{}", "50"), ("{ min: 10, max: 5 }", "10"), ("{ min: 200 }", "200"), ("{ max: 9 }", "9"), ("{ max: 10, step: 3 }", "9"), ("{ step: 7 }", "49"),
        ("{ step: 'any', max: 1 }", "1"), ("{ min: -5, max: 5 }", "5"), ("{ min: 0, max: 1, step: 0.1 }", "1"), ("{ min: 1.5, max: 4 }", "3.5"), ("{ min: 'x', max: 'y' }", "50"),
    ];
    for (given, value) in cases {
        assert_eq!(made(given), value, "{given}");
    }
    let read = |tag: &str| w.eval(&format!("(() => {{ const d = document.createElement('div'); d.innerHTML = '<input type=range {tag}>'; return d.firstChild.value; }})()"));
    let cases = [
        ("", "50"), ("max=1000", "500"), ("min=1e1 max=2e1", "15"), ("value=5.5", "5.5"), ("value=5 min=0 step=2", "6"), ("min=0 max=10 step=4 value=10", "8"), ("min=0 max=10 step=20 value=6", "0"),
        ("max=1e21 value=1e21", "1e+21"), ("min=0 max=0.0000001 step=any", "5e-8"), ("min=0 max=3 step=any value=1.23456789012345678", "1.23456789012346"),
    ];
    for (tag, value) in cases {
        assert_eq!(read(tag), value, "{tag}");
    }
    // One given its value, then another range and other steps; its own attribute and a reset give it another.
    let told = w.eval(
        "(() => { const e = Object.assign(document.createElement('input'), { type: 'range', value: 80 }), r = [e.value];
           for (const [n, v] of [['max', 50], ['max', 100], ['min', 60], ['min', 0], ['step', 7]]) { e[n] = v; r.push(e.value); }
           e.removeAttribute('step'); r.push(e.value);
           const f = Object.assign(document.createElement('input'), { type: 'range', max: 1000 }), g = document.createElement('form'); g.append(f); r.push(f.value, f.cloneNode().value);
           f.setAttribute('value', '700'); r.push(f.value); f.removeAttribute('value'); g.reset(); r.push(f.value);
           const k = Object.assign(document.createElement('input'), { type: 'range', max: 1000 }); k.type = 'text'; r.push(k.value); k.type = 'range'; r.push(k.value);
           return r.join(' '); })()",
    );
    assert_eq!(told, "80 50 50 60 60 63 63 50 50 700 500 50 50");
}
