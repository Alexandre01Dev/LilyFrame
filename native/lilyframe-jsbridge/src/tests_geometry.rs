//! DOMMatrix, DOMQuad and SVG's numbers against Chromium 152's own answers (tests_geometry.txt: a script, then what it
//! says there).

use super::*;

const HELPERS: &str = r#"var NS = 'http://www.w3.org/2000/svg';
function shape(tag, attrs, inner = '') {
  document.body.insertAdjacentHTML('beforeend', '<svg width="200" height="100" viewBox="0 0 200 100"><' + tag + ' ' + attrs + '>' + inner + '</' + tag + '></svg>');
  return document.body.lastElementChild.firstElementChild;
}
function round(v) { return Math.round(v * 100) / 100 + 0; }
function point(p) { return round(p.x) + ' ' + round(p.y); }
function box(b) { return [b.x, b.y, b.width, b.height].map(round).join(' '); }
function pointAt(x, y) { var p = document.createElementNS(NS, 'svg').createSVGPoint(); p.x = x; p.y = y; return p; }
function answer(code) { try { return String((0, eval)(code)); } catch (e) { return e.name + ': ' + e.message; } }"#;

/// The numbers of a text, and the text without them.
fn parts(text: &str) -> (Vec<f64>, String) {
    let (mut numbers, mut rest, mut at) = (Vec::new(), String::new(), String::new());
    let mut flush = |at: &mut String, rest: &mut String| {
        match at.parse::<f64>() {
            Ok(n) => {
                numbers.push(n);
                rest.push('#');
            }
            Err(_) => rest.push_str(at),
        }
        at.clear();
    };
    let mut last = ' ';
    for c in text.chars() {
        if c.is_ascii_digit() || c == '.' || c == '-' || (c == 'e' && last.is_ascii_digit()) {
            at.push(c);
        } else {
            flush(&mut at, &mut rest);
            rest.push(c);
        }
        last = c;
    }
    flush(&mut at, &mut rest);
    (numbers, rest)
}

/// The same words, and numbers alike to a thousandth (a curve's length: to two).
fn alike(ours: &str, theirs: &str, loose: f64) -> bool {
    let ((a, x), (b, y)) = (parts(ours), parts(theirs));
    x == y && a.len() == b.len() && a.iter().zip(&b).all(|(p, q)| (p - q).abs() <= loose * q.abs().max(1.0))
}

#[test]
fn matrices_quads_and_svg_shapes_answer_as_in_chromium() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(HELPERS);
    let lines: Vec<&str> = include_str!("tests_geometry.txt").lines().collect();
    assert!(lines.len() > 200 && lines.len() % 2 == 0);
    let wrong: Vec<String> = lines
        .chunks(2)
        .filter_map(|case| {
            let ours = w.eval(&format!("answer({:?})", case[0]));
            let loose = if case[0].contains("Length(") { 2e-3 } else { 1e-6 };
            (!alike(&ours, case[1], loose)).then(|| format!("{}\n  here: {ours}\n  Chromium: {}", case[0], case[1]))
        })
        .collect();
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

/// Curves are measured exactly here (Chromium's own circle of radius 10 is 62.4 long).
#[test]
fn a_circles_length_is_its_perimeter() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(HELPERS);
    assert_eq!(w.eval("Math.round(shape('circle', 'r=\"10\"').getTotalLength() * 10)"), "628");
    assert_eq!(w.eval("Math.round(shape('rect', 'width=\"30\" height=\"40\" rx=\"5\"').getTotalLength() * 10)"), "1314");
}

/// d3's zoom and transitions read a group's transform through its list, then write the attribute.
#[test]
fn a_transform_list_follows_its_attribute() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(HELPERS);
    let got = w.eval(
        "var g = shape('g', 'transform=\"translate(1,2)\"'), list = g.transform.baseVal, a = list.consolidate().matrix;
         g.setAttribute('transform', 'translate(5 6)'); var b = g.transform.baseVal.consolidate().matrix;
         g.removeAttribute('transform');
         [a.e, a.f, b.e, b.f, list.consolidate(), list === g.transform.baseVal].join()",
    );
    assert_eq!(got, "1,2,5,6,,true");
}

/// Path data makes a path the canvas fills.
#[test]
fn path_data_fills_a_canvas() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let got = w.eval(
        "var c = document.createElement('canvas'); c.width = 20; c.height = 20; var x = c.getContext('2d');
         x.fill(new Path2D('M2 2h10v10h-10z')); var p = (a, b) => x.getImageData(a, b, 1, 1).data[3];
         [p(5, 5), p(15, 15), p(1, 1), x.getTransform() instanceof DOMMatrix].join()",
    );
    assert_eq!(got, "255,0,0,true");
}
