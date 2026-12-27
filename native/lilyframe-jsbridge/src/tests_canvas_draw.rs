//! The 2D canvas's strokes and text drawn for real (src/dom/js/0864-canvas.js over src/canvas2d.rs and
//! src/canvas_text.rs): pixels where a browser puts them, the attributes read as a browser reads them, hostile values
//! refused.

use super::*;

fn eval(js: &str) -> String {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(js)
}

const RED: &str = "255,0,0,255";
const NONE: &str = "0,0,0,0";

#[test]
fn stroke_rect_draws_its_line_width_across_the_edges() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 20; c.height = 20; var x = c.getContext('2d');
         x.strokeStyle = '#ff0000'; x.lineWidth = 2; x.strokeRect(5, 5, 10, 10);
         var p = (X, Y) => Array.from(x.getImageData(X, Y, 1, 1).data).join(',');
         [p(5, 10), p(4, 10), p(6, 10), p(3, 10), p(10, 10), p(10, 4), p(15, 15), p(16, 16), p(17, 10)].join('|')",
    );
    assert_eq!(out, [RED, RED, NONE, NONE, NONE, RED, RED, NONE, NONE].join("|"));
}

#[test]
fn stroke_follows_the_path_the_transform_and_the_dashes() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 40; c.height = 20; var x = c.getContext('2d');
         var p = (X, Y) => Array.from(x.getImageData(X, Y, 1, 1).data).join(',');
         x.strokeStyle = '#ff0000'; x.lineWidth = 4;
         x.beginPath(); x.moveTo(2, 10); x.lineTo(38, 10); x.stroke();
         var line = [p(1, 10), p(2, 8), p(20, 8), p(20, 11), p(20, 12), p(37, 9), p(38, 10)];
         x.clearRect(0, 0, 40, 20);
         x.setLineDash([4, 4]); x.beginPath(); x.moveTo(0, 10); x.lineTo(40, 10); x.stroke();
         var dashed = [p(1, 10), p(5, 10), p(9, 10), p(13, 10)];
         x.clearRect(0, 0, 40, 20); x.setLineDash([]);
         x.lineWidth = 1; x.scale(4, 4); x.beginPath(); x.moveTo(1, 2.5); x.lineTo(9, 2.5); x.stroke();
         var scaled = [p(20, 8), p(20, 11), p(20, 7), p(20, 12)];
         x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, 40, 20);
         var path = new Path2D(); path.rect(10.5, 5.5, 10, 5); x.lineWidth = 1; x.stroke(path);
         var p2d = [p(10, 5), p(20, 10), p(15, 7)];
         [line.join(' '), dashed.join(' '), scaled.join(' '), p2d.join(' ')].join('|')",
    );
    let parts: Vec<&str> = out.split('|').collect();
    // (butt caps: nothing before x=2 or from x=38; 4 wide about y=10: rows 8 to 11)
    assert_eq!(parts[0], [NONE, RED, RED, RED, NONE, RED, NONE].join(" "));
    // (dashes of 4 and gaps of 4 from x=0)
    assert_eq!(parts[1], [RED, NONE, RED, NONE].join(" "));
    // (4 user units through a scale of 4: 4 pixels wide about y=10)
    assert_eq!(parts[2], [RED, RED, NONE, NONE].join(" "));
    assert_eq!(parts[3], [RED, RED, NONE].join(" "));
}

#[test]
fn the_line_attributes_ignore_what_a_browser_ignores() {
    let out = eval(
        "var x = document.createElement('canvas').getContext('2d');
         x.lineWidth = 3; x.lineWidth = -1; x.lineWidth = 0; x.lineWidth = NaN; x.lineWidth = Infinity;
         x.miterLimit = 4; x.miterLimit = 0;
         x.lineCap = 'round'; x.lineCap = 'nope'; x.lineJoin = 'bevel'; x.lineJoin = 'Round';
         x.lineDashOffset = 2; x.lineDashOffset = NaN;
         x.textAlign = 'center'; x.textAlign = 'middle'; x.textBaseline = 'top'; x.textBaseline = 'Top';
         var dash = []; x.setLineDash([1, 2, 3]); dash.push(x.getLineDash().join(','));
         x.setLineDash([1, -1]); dash.push(x.getLineDash().join(','));
         x.setLineDash([1, NaN]); dash.push(x.getLineDash().join(','));
         var threw = ''; try { x.setLineDash(5); } catch (e) { threw = e.constructor.name; }
         [x.lineWidth, x.miterLimit, x.lineCap, x.lineJoin, x.lineDashOffset, x.textAlign, x.textBaseline, dash.join(' '), threw].join('|')",
    );
    assert_eq!(out, "3|4|round|bevel|2|center|top|1,2,3,1,2,3 1,2,3,1,2,3 1,2,3,1,2,3|TypeError");
}

#[test]
fn the_font_is_read_as_a_browser_reads_it() {
    let out = eval(
        "var x = document.createElement('canvas').getContext('2d');
         var r = [x.font];
         for (const f of ['bold 20px Arial', '12pt \"Times New Roman\", serif', 'italic 600 10px/2 sans-serif', 'nonsense',
                          '20px', 'normal normal 700 1.5em monospace', 'small-caps 13px Georgia,  serif', 'large serif',
                          '10px inherit', '10px Arial,', 'oblique bolder 5mm cursive']) {
           x.font = f; r.push(x.font);
         }
         var c = document.createElement('canvas'); document.body.appendChild(c); var y = c.getContext('2d');
         y.font = '1.5em serif'; r.push(y.font); y.font = '50% serif'; r.push(y.font);
         r.join('|')",
    );
    assert_eq!(
        out,
        [
            "10px sans-serif",
            "bold 20px Arial",
            "16px \"Times New Roman\", serif",
            "italic 600 10px sans-serif",
            "italic 600 10px sans-serif",
            "italic 600 10px sans-serif",
            "bold 15px monospace",
            "small-caps 13px Georgia, serif",
            "18px serif",
            "18px serif",
            "18px serif",
            "italic bold 18.8976px cursive",
            "24px serif",
            "8px serif",
        ]
        .join("|")
    );
}

#[test]
fn text_with_bad_arguments_draws_nothing_and_measure_text_answers() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 50; c.height = 20; var x = c.getContext('2d');
         x.font = '16px sans-serif';
         x.fillText('W', NaN, 10); x.fillText('W', 0, Infinity); x.fillText('W', 0, 15, 0); x.fillText('W', 0, 15, -5);
         x.fillText('W', 0, 15, NaN); x.strokeText('', 0, 15);
         var drawn = Array.from(x.getImageData(0, 0, 50, 20).data).some((v) => v !== 0);
         var threw = ''; try { x.fillText('a', 1); } catch (e) { threw = e.constructor.name; }
         var m = x.measureText('Hello'), e = x.measureText('');
         [drawn, threw, m instanceof TextMetrics, m.width > 20 && m.width < 60, e.width, typeof m.actualBoundingBoxAscent,
          x.measureText('a\\tb').width === x.measureText('a b').width].join('|')",
    );
    assert_eq!(out, "false|TypeError|true|true|0|number|true");
}

#[cfg(target_os = "macos")]
#[test]
fn text_is_filled_and_stroked_where_its_alignment_and_baseline_put_it() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 120; c.height = 60; var x = c.getContext('2d');
         var box = () => { const d = x.getImageData(0, 0, 120, 60).data; let l = 999, r = -1, t = 999, b = -1, n = 0;
           for (let y = 0; y < 60; y++) for (let X = 0; X < 120; X++) if (d[(y * 120 + X) * 4 + 3] > 0) { n++; l = Math.min(l, X); r = Math.max(r, X); t = Math.min(t, y); b = Math.max(b, y); }
           x.clearRect(0, 0, 120, 60); return [n, l, r, t, b].join(','); };
         x.font = '40px sans-serif'; x.fillStyle = '#000';
         x.fillText('H', 10, 50); var plain = box();
         x.textAlign = 'right'; x.fillText('H', 60, 50); var right = box();
         x.textAlign = 'left'; x.textBaseline = 'top'; x.fillText('H', 10, 0); var top = box();
         x.textBaseline = 'alphabetic'; x.fillText('HHHHHHHH', 10, 50, 40); var squeezed = box();
         x.lineWidth = 1; x.strokeStyle = '#000'; x.strokeText('H', 10, 50); var stroked = box();
         var m = x.measureText('H');
         [plain, right, top, squeezed, stroked, m.width.toFixed(2), m.actualBoundingBoxAscent.toFixed(1), m.fontBoundingBoxAscent.toFixed(1)].join('|')",
    );
    let parts: Vec<&str> = out.split('|').collect();
    let nums = |s: &str| s.split(',').map(|v| v.parse::<f64>().unwrap()).collect::<Vec<_>>();
    let (plain, right, top, squeezed, stroked) = (nums(parts[0]), nums(parts[1]), nums(parts[2]), nums(parts[3]), nums(parts[4]));
    let width: f64 = parts[5].parse().unwrap();
    let ascent: f64 = parts[6].parse().unwrap();
    // Helvetica's H at 40px: about 29 wide, its cap height about 29 up from the baseline at 50
    assert!(plain[0] > 250.0, "{plain:?}");
    assert!(plain[1] >= 10.0 && plain[1] <= 15.0 && plain[2] <= 10.0 + width && plain[4] <= 50.0 && plain[3] >= 50.0 - ascent - 1.0, "{plain:?}");
    assert!((width - 28.89).abs() < 1.0, "{width}");
    assert!((ascent - 28.7).abs() < 2.0, "{ascent}");
    // right aligned at 60: ends by 60, the same ink moved
    assert!(right[2] < 60.0 && (right[2] - right[1] - (plain[2] - plain[1])).abs() <= 1.0, "{right:?}");
    // top: the ink starts below y=0, near the em box's top less the cap height
    assert!(top[3] >= 1.0 && top[3] < 12.0, "{top:?}");
    // eight H in 40 pixels: squeezed to the width
    assert!(squeezed[1] >= 10.0 && squeezed[2] <= 51.0 && squeezed[0] > 150.0, "{squeezed:?}");
    // stroked: the outline about the same ink, half the line's width out of it
    assert!(stroked[0] > 50.0 && (1..5).all(|i| (stroked[i] - plain[i]).abs() <= 1.0), "{stroked:?} {plain:?}");
}

/// The colours a canvas takes are CSS's (`lilyframe_css_color`), given back as a browser does; one it cannot read leaves
/// the one before.
#[test]
fn a_canvas_takes_every_css_colour() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 4; c.height = 4; var x = c.getContext('2d'); var o = [];
         var say = (v) => { x.fillStyle = v; x.clearRect(0, 0, 4, 4); x.fillRect(0, 0, 4, 4); o.push(x.fillStyle + '=' + [...x.getImageData(1, 1, 1, 1).data].join(',')); };
         say('hsla(0, 0%, 100%, 1)'); say('hsl(120 50% 50%)'); say('RebeccaPurple'); say('color-mix(in srgb, red, blue)'); say('#0f0'); say('nope'); say('var(--x)');
         say('rgba(255, 0, 0, 0.5)'); say('currentcolor');
         var g = x.createLinearGradient(0, 0, 4, 0), threw = ''; try { g.addColorStop(0, 'nope'); } catch (e) { threw = e.name; }
         x.shadowColor = 'red'; x.fillStyle = g; o.push(threw, x.shadowColor, x.fillStyle === g); o.join('|')",
    );
    assert_eq!(
        out,
        "#ffffff=255,255,255,255|#40bf40=64,191,64,255|#663399=102,51,153,255|color-mix(in srgb, red, blue)=128,0,128,255|#00ff00=0,255,0,255|\
         #00ff00=0,255,0,255|#00ff00=0,255,0,255|rgba(255, 0, 0, 0.5)=255,0,0,128|#000000=0,0,0,255|SyntaxError|#ff0000|true"
    );
}

/// clip(): what is drawn after it, whatever draws it, is within the path; save and restore keep it; a second one is within
/// the first; clearRect keeps to it, putImageData does not.
#[test]
fn a_clip_keeps_what_is_drawn_within_its_path() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 40; c.height = 40; var x = c.getContext('2d');
         var p = (X, Y) => Array.from(x.getImageData(X, Y, 1, 1).data).join(',');
         var at = () => [p(20, 20), p(8, 8), p(2, 2)].join(' ');
         var out = [];
         var im = document.createElement('canvas'); im.width = 40; im.height = 40;
         var y = im.getContext('2d'); y.fillStyle = '#ff0000'; y.fillRect(0, 0, 40, 40);
         x.fillStyle = '#ff0000'; x.strokeStyle = '#ff0000';
         x.save(); x.beginPath(); x.rect(5, 5, 30, 30); x.clip();
         x.fillRect(0, 0, 40, 40); out.push('rect ' + at());
         x.clearRect(0, 0, 40, 40); out.push('clear ' + at());
         x.beginPath(); x.rect(0, 0, 40, 40); x.fill(); out.push('path ' + at()); x.clearRect(0, 0, 40, 40);
         x.drawImage(im, 0, 0); out.push('image ' + at()); x.clearRect(0, 0, 40, 40);
         x.fillStyle = x.createPattern(im, 'repeat'); x.fillRect(0, 0, 40, 40); out.push('pattern ' + at()); x.clearRect(0, 0, 40, 40);
         x.fillStyle = '#ff0000';
         x.save(); x.beginPath(); x.arc(20, 20, 10, 0, 7); x.clip(); x.fillRect(0, 0, 40, 40); out.push('two ' + at()); x.restore();
         x.globalCompositeOperation = 'copy'; x.fillRect(0, 0, 40, 40); out.push('copy ' + at());
         x.restore();
         x.fillRect(0, 0, 40, 40); out.push('restored ' + at());
         x.beginPath(); x.rect(0, 0, 1, 1); x.clip(); x.clearRect(0, 0, 40, 40); out.push('kept ' + at());
         x.putImageData(new ImageData(40, 40), 0, 0); out.push('put ' + at());
         c.width = 40; x.fillStyle = '#ff0000'; x.fillRect(0, 0, 40, 40); out.push('reset ' + at());
         x.beginPath(); x.clip(); x.clearRect(0, 0, 40, 40); out.push('empty ' + at());
         out.join('|')",
    );
    let inside = [RED, RED, NONE].join(" ");
    let all = [RED, RED, RED].join(" ");
    let nothing = [NONE, NONE, NONE].join(" ");
    let expected = [
        format!("rect {inside}"),
        format!("clear {nothing}"),
        format!("path {inside}"),
        format!("image {inside}"),
        format!("pattern {inside}"),
        format!("two {}", [RED, NONE, NONE].join(" ")),
        format!("copy {inside}"),
        format!("restored {all}"),
        format!("kept {all}"),
        format!("put {nothing}"),
        format!("reset {all}"),
        format!("empty {all}"),
    ];
    assert_eq!(out.split('|').collect::<Vec<_>>(), expected);
}

/// A clip's edge lets through what of each pixel it covers, and its rule is the one given.
#[test]
fn a_clip_is_smooth_and_follows_its_rule() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 20; c.height = 20; var x = c.getContext('2d');
         var p = (X, Y) => Array.from(x.getImageData(X, Y, 1, 1).data).join(',');
         x.fillStyle = '#ff0000';
         x.save(); x.beginPath(); x.rect(5.5, 0, 10, 20); x.clip(); x.fillRect(0, 0, 20, 20); var edge = [p(4, 9), p(5, 9), p(6, 9)]; x.restore();
         x.clearRect(0, 0, 20, 20);
         var path = new Path2D(); path.rect(0, 0, 20, 20); path.rect(5, 5, 10, 10);
         x.save(); x.clip(path, 'evenodd'); x.fillRect(0, 0, 20, 20); var hole = [p(2, 2), p(10, 10)]; x.restore();
         var threw = []; for (const f of [() => x.clip('other'), () => x.clip({})]) try { f(); threw.push('no'); } catch (e) { threw.push(e.constructor.name); }
         [edge.join(' '), hole.join(' '), threw.join(' ')].join('|')",
    );
    assert_eq!(out, format!("{NONE} 255,0,0,128 {RED}|{RED} {NONE}|TypeError TypeError"));
}

/// isPointInPath and isPointInStroke: the point through no transform, a Path2D through the context's.
#[test]
fn a_point_is_in_a_path_or_on_its_stroke() {
    let out = eval(
        "var c = document.createElement('canvas'); c.width = 40; c.height = 40; var x = c.getContext('2d');
         x.scale(2, 2); x.beginPath(); x.rect(5, 5, 10, 10);
         var own = [x.isPointInPath(12, 12), x.isPointInPath(8, 8), x.isPointInPath(29, 29), x.isPointInPath(31, 31), x.isPointInPath(NaN, 1)];
         var path = new Path2D(); path.rect(5, 5, 10, 10); path.rect(7, 7, 6, 6);
         var given = [x.isPointInPath(path, 20, 20), x.isPointInPath(path, 20, 20, 'evenodd'), x.isPointInPath(path, 12, 12, 'evenodd'), x.isPointInPath(path, 8, 8)];
         x.lineWidth = 2; x.beginPath(); x.rect(5, 5, 10, 10);
         var line = [x.isPointInStroke(10, 20), x.isPointInStroke(11.5, 20), x.isPointInStroke(13, 20), x.isPointInStroke(path, 14, 20), x.isPointInStroke(path, 20, 20)];
         x.beginPath(); [own, given, line, [x.isPointInPath(10, 10)]].map((l) => l.map(Number).join('')).join('|')",
    );
    assert_eq!(out, "10100|1010|11010|0");
}
