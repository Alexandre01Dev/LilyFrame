//! A slider (input type=range) moved by the user (09-host.js), against what Chromium 152 does with the same pointer and
//! keys: tests_slider.txt is its record, `== <its lines>|<attributes>|<what is around it>`, then
//! `<steps> :: <events, each with the slider's value then or its target> => <value> <s: it has the focus>`. Its lines: 1 when
//! its values go down (2 on lines turned to the left, `sideways-lr`), then 1 when they start at the right or the bottom.
//! (Left out of the record: contextmenu, which this DOM gives when the button goes up, as on Windows, and what a removed
//! slider tells, which is any focused element's.)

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
           for (const type of ['pointerdown', 'mousedown', 'pointermove', 'mousemove', 'pointerup', 'mouseup', 'click', 'dblclick', 'auxclick', 'focus', 'blur', 'focusin', 'focusout',
             'beforeinput', 'input', 'change', 'keydown', 'keypress', 'keyup', 'select', 'gotpointercapture', 'lostpointercapture', 'pointercancel']) addEventListener(type, (e) => {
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
