//! An element's clip-path (CSS Masking 1 §3) as the view draws it: a basic shape in its border box, what lies outside it
//! not drawn (the element and all it holds, as one picture through the shape's coverage). The C# `LilyClipPath`
//! (9f49e900), line for line: lengths are pixels plus percentages of the box, resolved when it is drawn (`svg`).

/// A length of a clip-path shape: pixels plus a percentage of its reference box (calc(100% - 14px): -14, 100).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipLength {
    pub px: f64,
    pub percent: f64,
}

impl ClipLength {
    pub const fn new(px: f64, percent: f64) -> ClipLength {
        ClipLength { px, percent }
    }

    pub fn of(&self, basis: f64) -> f64 {
        self.px + self.percent / 100.0 * basis
    }
}

/// polygon(): `values` holds x, y for each point.
pub const POLYGON: u8 = 1;
/// circle(): radius, centre x, centre y (a radius of percent -1 is closest-side, -2 farthest-side).
pub const CIRCLE: u8 = 2;
/// ellipse(): radius x, radius y, centre x, centre y (closest-side and farthest-side as circle's).
pub const ELLIPSE: u8 = 3;
/// inset() (and xywh(), rect()): top, right, bottom, left, then eight radii, x and y of each corner from the top left.
pub const INSET: u8 = 4;
/// path(): an SVG path in the reference box's pixels (`path`).
pub const PATH: u8 = 5;
/// polygon(round <length>, …) (CSS Shapes 1 §3.1): the radius each vertex is rounded by, then x, y for each point. A
/// reader that predates it (a host of before 2026-12-10) skips the kind and draws the box unclipped.
pub const ROUND_POLYGON: u8 = 6;

/// A border-shape's reference box (CSS Borders 4 §7.3), what its percentages are of and its origin.
pub mod shape_box {
    /// The border box inset by half of each side's border: a single shape's default.
    pub const HALF_BORDER: u8 = 0;
    /// The border box: the outer shape's default when there are two.
    pub const BORDER: u8 = 1;
    /// The padding box: the inner shape's default when there are two.
    pub const PADDING: u8 = 2;
    /// The content box (read as the padding box here: the padding is not known to the drawing).
    pub const CONTENT: u8 = 3;

    /// A box keyword's code; None for another word.
    pub fn of(word: &str) -> Option<u8> {
        match word {
            "half-border-box" => Some(HALF_BORDER),
            "border-box" | "margin-box" | "stroke-box" | "view-box" => Some(BORDER),
            "padding-box" | "fill-box" => Some(PADDING),
            "content-box" => Some(CONTENT),
            _ => None,
        }
    }
}

/// An element's border-shape (CSS Borders 4 §7), what is drawn. With one shape (stroke mode), the shape in its box (by
/// default its half-border-box, the border box inset by half of each border), filled by the background and stroked
/// along its path by the border, `width` wide (centred on it) in `rgba`. With two (fill mode), the outer shape (by
/// default in the border box) filled by the background, and the area between it and the inner shape (by default in
/// the padding box) filled by the border's colour. The content and the background are drawn through the outer shape
/// and its stroke. The border's width and colour are its first side's that has a style (§7.6: block-start,
/// inline-start, block-end, inline-end; horizontal, left to right here).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BorderShape {
    /// The shape, or the outer one.
    pub shape: ClipPath,
    /// The inner shape, in fill mode.
    pub inner: Option<ClipPath>,
    /// Each shape's box (`shape_box`): the shape's, the inner one's.
    pub boxes: [u8; 2],
    /// The border's widths, top, right, bottom, left: where the boxes are.
    pub borders: [f64; 4],
    pub width: f64,
    pub rgba: u32,
}

impl Default for ClipPath {
    fn default() -> ClipPath {
        ClipPath { kind: 0, even_odd: false, values: Vec::new(), path: None }
    }
}

impl BorderShape {
    /// A shape in `boxed` (`shape_box`) of a `width` × `height` border box: its origin and size.
    pub fn box_of(&self, boxed: u8, width: f64, height: f64) -> (f64, f64, f64, f64) {
        let [t, r, b, l] = self.borders.map(|v| v.max(0.0));
        let (t, r, b, l) = match boxed {
            shape_box::BORDER => (0.0, 0.0, 0.0, 0.0),
            shape_box::PADDING | shape_box::CONTENT => (t, r, b, l),
            _ => (t / 2.0, r / 2.0, b / 2.0, l / 2.0),
        };
        (l, t, (width - l - r).max(0.0), (height - t - b).max(0.0))
    }

    /// `shape` in its box `boxed`, painted with `paint`, appended to `s`.
    fn push_in_box(&self, s: &mut String, shape: &ClipPath, boxed: u8, width: f64, height: f64, paint: &str) {
        let (x, y, w, h) = self.box_of(boxed, width, height);
        s.push_str(&format!("<g transform=\"translate({} {})\">", f(x), f(y)));
        shape.push_body(s, w, h, paint);
        s.push_str("</g>");
    }

    /// The shape in a `width` × `height` border box as an SVG image, white: what its element is drawn through (`stroke`
    /// false: the outer shape filled, and stroked in stroke mode), or its border (`stroke` true: the stroke, or the
    /// area between the two shapes; tinted when drawn). Its view as `ClipPath::svg`'s.
    pub fn svg(&self, width: f64, height: f64, view: Option<(f64, f64, f64, f64)>, stroke: bool) -> String {
        let mut s = svg_open(width, height, view);
        let line = |fill: &str| format!("fill=\"{fill}\" stroke=\"#fff\" stroke-width=\"{}\" stroke-linejoin=\"miter\"", f(self.width));
        match (&self.inner, stroke) {
            (Some(inner), true) => {
                // The outer shape, without the inner one: through a mask, the shapes being any basic shapes.
                s.push_str("<defs><mask id=\"lf-border-shape\" maskUnits=\"userSpaceOnUse\" x=\"-1\" y=\"-1\" ");
                s.push_str(&format!("width=\"{}\" height=\"{}\"><rect x=\"-1\" y=\"-1\" width=\"{}\" height=\"{}\" fill=\"#fff\"/>", f(width + 2.0), f(height + 2.0), f(width + 2.0), f(height + 2.0)));
                self.push_in_box(&mut s, inner, self.boxes[1], width, height, "fill=\"#000\"");
                s.push_str("</mask></defs><g mask=\"url(#lf-border-shape)\">");
                self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, "fill=\"#fff\"");
                s.push_str("</g>");
            }
            (Some(_), false) => self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, "fill=\"#fff\""),
            (None, _) if self.width <= 0.0 => {
                if !stroke {
                    self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, "fill=\"#fff\"");
                }
            }
            (None, true) => self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, &line("none")),
            (None, false) => self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, &line("#fff")),
        }
        s.push_str("</svg>");
        s
    }

    /// One box-shadow (offset `x`, `y`, `blur`, `spread`) cast by the shape (CSS Borders 4 §7.5.2), white, in a picture
    /// of the border box grown by `margin` on each side (`width` and `height` the border box's): an outer shadow the
    /// outer path's area (its stroke too in stroke mode) grown by the spread, moved and blurred; an inset one what lies
    /// outside the path shrunk by the spread, moved and blurred (drawn through the shape). A negative spread is read as
    /// 0 for an outer shadow.
    #[allow(clippy::too_many_arguments)]
    pub fn shadow_svg(&self, width: f64, height: f64, margin: f64, view: Option<(f64, f64, f64, f64)>, x: f64, y: f64, blur: f64, spread: f64, inset: bool) -> String {
        let mut s = svg_open(width + 2.0 * margin, height + 2.0 * margin, view);
        let deviation = blur.max(0.0) / 2.0;
        if deviation > 0.0 {
            s.push_str(&format!(
                "<defs><filter id=\"lf-shadow-blur\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter></defs>",
                f(deviation)
            ));
        }
        let stroke_width = if self.inner.is_none() { self.width.max(0.0) } else { 0.0 };
        let filter = if deviation > 0.0 { " filter=\"url(#lf-shadow-blur)\"" } else { "" };
        if !inset {
            // The shape's area grown by the spread: filled, and stroked by twice it (and by the border's stroke).
            let grow = stroke_width + 2.0 * spread.max(0.0);
            let paint = if grow > 0.0 {
                format!("fill=\"#fff\" stroke=\"#fff\" stroke-width=\"{}\" stroke-linejoin=\"round\"", f(grow))
            } else {
                "fill=\"#fff\"".to_string()
            };
            s.push_str(&format!("<g{filter}><g transform=\"translate({} {})\">", f(margin + x), f(margin + y)));
            self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, &paint);
            s.push_str("</g></g>");
        } else {
            // Everything but the shape shrunk by the spread: a mask, white around, the shape black, its edge white again.
            let (w2, h2) = (width + 2.0 * margin, height + 2.0 * margin);
            s.push_str(&format!(
                "<defs><mask id=\"lf-inset\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/><g transform=\"translate({} {})\">",
                f(margin + x),
                f(margin + y),
                w = f(w2),
                h = f(h2)
            ));
            let paint = if spread > 0.0 {
                format!("fill=\"#000\" stroke=\"#fff\" stroke-width=\"{}\" stroke-linejoin=\"round\"", f(2.0 * spread))
            } else {
                "fill=\"#000\"".to_string()
            };
            self.push_in_box(&mut s, &self.shape, self.boxes[0], width, height, &paint);
            s.push_str(&format!("</g></mask></defs><g{filter}><rect width=\"{}\" height=\"{}\" fill=\"#fff\" mask=\"url(#lf-inset)\"/></g>", f(w2), f(h2)));
        }
        s.push_str("</svg>");
        s
    }
}

/// An `<svg>` element's start for a `width` × `height` box, its view the box or `view` (see `ClipPath::svg`).
fn svg_open(width: f64, height: f64, view: Option<(f64, f64, f64, f64)>) -> String {
    let (vx, vy, vw, vh) = view.unwrap_or((0.0, 0.0, 0.0, 0.0));
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" preserveAspectRatio=\"none\" viewBox=\"{} {} {} {}\">",
        f(vx),
        f(vy),
        f(if vw > 0.0 { vw } else { width }),
        f(if vh > 0.0 { vh } else { height })
    )
}

/// A border-shape value's basic shapes (`[<basic-shape> <geometry-box>?]{1,2}`), each with its box keyword's code
/// (`shape_box::of`) when it has one, before or after it; none for a value that is not one.
pub fn split_shapes(value: &str) -> Vec<(&str, Option<u8>)> {
    let mut shapes: Vec<(&str, Option<u8>)> = Vec::new();
    let mut pending: Option<u8> = None;
    for token in tokens(value) {
        if token.contains('(') {
            shapes.push((token, pending.take()));
        } else if let Some(code) = shape_box::of(token) {
            match shapes.last_mut() {
                Some(last) if last.1.is_none() && pending.is_none() => last.1 = Some(code),
                _ if pending.is_none() => pending = Some(code),
                _ => return Vec::new(),
            }
        } else {
            return Vec::new();
        }
    }
    if pending.is_some() { Vec::new() } else { shapes }
}

/// A polygon's `points` with each vertex rounded by a circle of radius `radius` (CSS Shapes 1 §3.1: centred on the
/// bisector of the vertex's angle and tangent to both its sides, the radius clamped at each vertex on its own so that
/// the arc takes at most half of either side), as SVG path data. A vertex where the outline goes straight on, or back
/// on itself, is kept sharp.
pub fn rounded_polygon_path(points: &[(f64, f64)], radius: f64) -> String {
    let n = points.len();
    if n < 3 {
        return String::new();
    }
    // Each vertex: where its arc starts and ends, its radius, its sweep (none: a sharp vertex).
    let mut corners = Vec::with_capacity(n);
    for i in 0..n {
        let p = points[i];
        let (a, b) = (points[(i + n - 1) % n], points[(i + 1) % n]);
        let (ux, uy) = (a.0 - p.0, a.1 - p.1);
        let (vx, vy) = (b.0 - p.0, b.1 - p.1);
        let (la, lb) = ((ux * ux + uy * uy).sqrt(), (vx * vx + vy * vy).sqrt());
        if radius <= 0.0 || la == 0.0 || lb == 0.0 {
            corners.push((p, p, 0.0, false));
            continue;
        }
        // The angle at the vertex, between its two sides.
        let cos = ((ux * vx + uy * vy) / (la * lb)).clamp(-1.0, 1.0);
        let angle = cos.acos();
        let half_tan = (angle / 2.0).tan();
        if !(1e-9..=1e12).contains(&half_tan) || std::f64::consts::PI - angle < 1e-9 {
            corners.push((p, p, 0.0, false));
            continue;
        }
        // How far from the vertex the arc touches each side, no further than half the shorter side.
        let t = (radius / half_tan).min(la.min(lb) / 2.0);
        let r = t * half_tan;
        let start = (p.0 + ux / la * t, p.1 + uy / la * t);
        let end = (p.0 + vx / lb * t, p.1 + vy / lb * t);
        // Clockwise on the screen (y down) when the outline turns right: (p - a) × (b - p) > 0.
        let cross = (p.0 - a.0) * (b.1 - p.1) - (p.1 - a.1) * (b.0 - p.0);
        corners.push((start, end, r, cross > 0.0));
    }
    let mut d = format!("M{},{}", f(corners[0].0.0), f(corners[0].0.1));
    for (i, &(start, end, r, sweep)) in corners.iter().enumerate() {
        if i > 0 {
            d.push_str(&format!(" L{},{}", f(start.0), f(start.1)));
        }
        if r > 0.0 {
            d.push_str(&format!(" A{},{} 0 0 {} {},{}", f(r), f(r), sweep as u8, f(end.0), f(end.1)));
        }
    }
    d.push_str(" Z");
    d
}

/// An element's clip-path: its shape (`POLYGON` … `PATH`), its fill rule, its lengths, path()'s data.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipPath {
    pub kind: u8,
    pub even_odd: bool,
    pub values: Vec<ClipLength>,
    pub path: Option<String>,
}

impl ClipPath {
    fn new(kind: u8, even_odd: bool, values: Vec<ClipLength>) -> ClipPath {
        ClipPath { kind, even_odd, values, path: None }
    }

    /// A clip-path value (lower case, its custom properties substituted, its lengths' units in pixels but percentages and
    /// calc() of both left as they are): a basic shape, with a reference box keyword before or after it (all taken as the
    /// border box); None for none, url(), shape() and anything else not drawn. A path's data is read from `cased`, the
    /// value as written (its commands' case tells absolute from relative).
    pub fn parse(value: &str, cased: Option<&str>) -> Option<ClipPath> {
        let value = value.trim();
        let open = value.find('(')?;
        let close = value.rfind(')')?;
        if open == 0 || close < open {
            return None;
        }
        let mut name = value[..open].trim();
        // A box keyword before the function.
        if let Some(space) = name.rfind(' ') {
            name = &name[space + 1..];
        }
        let args = value[open + 1..close].trim();
        match name {
            "polygon" => polygon(args),
            "circle" => circle(args),
            "ellipse" => ellipse(args),
            "inset" => inset(args),
            "xywh" => xywh(args),
            "rect" => rect(args),
            "path" => {
                let data = cased
                    .map(str::trim)
                    .filter(|c| c.find('(') == Some(open))
                    .and_then(|c| c.rfind(')').filter(|&e| e > open).map(|e| c[open + 1..e].trim()))
                    .unwrap_or(args);
                path_of(data)
            }
            _ => None,
        }
    }

    /// The shape as an SVG image of a `width` × `height` box (CSS pixels), filled in white: what the SVG renderer
    /// rasterizes into the coverage the element is drawn through. Its view is the box, or the rectangle given (in the
    /// box's pixels: the box on the window's pixel grid, a fraction of a pixel around it).
    pub fn svg(&self, width: f64, height: f64, view: Option<(f64, f64, f64, f64)>) -> String {
        let mut s = svg_open(width, height, view);
        self.push_body(&mut s, width, height, "fill=\"#fff\"");
        s.push_str("</svg>");
        s
    }

    /// The shape's SVG element in a `width` × `height` box, painted with the attributes `paint`, appended to `s`.
    pub fn push_body(&self, s: &mut String, width: f64, height: f64, paint: &str) {
        let rule = if self.even_odd { " fill-rule=\"evenodd\"" } else { "" };
        let v = &self.values;
        match self.kind {
            POLYGON => {
                s.push_str(&format!("<polygon {paint}{rule} points=\""));
                let mut i = 0;
                while i + 1 < v.len() {
                    s.push_str(&format!("{},{} ", f(v[i].of(width)), f(v[i + 1].of(height))));
                    i += 2;
                }
                s.push_str("\"/>");
            }
            ROUND_POLYGON if !v.is_empty() => {
                let points: Vec<(f64, f64)> = v[1..].chunks_exact(2).map(|p| (p[0].of(width), p[1].of(height))).collect();
                // The radius is a length: its percentage, if any, of the box's diagonal over √2 as a circle's.
                let radius = v[0].of((width * width + height * height).sqrt() / 2f64.sqrt()).max(0.0);
                s.push_str(&format!("<path {paint}{rule} d=\"{}\"/>", rounded_polygon_path(&points, radius)));
            }
            CIRCLE => {
                let (cx, cy) = (v[1].of(width), v[2].of(height));
                // A percentage of the box's diagonal over √2 (CSS Shapes 1 §3.1.1).
                let r = side(v[0], cx, cy, width, height, (width * width + height * height).sqrt() / 2f64.sqrt(), false, true);
                s.push_str(&format!("<circle {paint} cx=\"{}\" cy=\"{}\" r=\"{}\"/>", f(cx), f(cy), f(r)));
            }
            ELLIPSE => {
                let (cx, cy) = (v[2].of(width), v[3].of(height));
                let rx = side(v[0], cx, cy, width, height, width, true, false);
                let ry = side(v[1], cx, cy, width, height, height, false, false);
                s.push_str(&format!("<ellipse {paint} cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"/>", f(cx), f(cy), f(rx), f(ry)));
            }
            INSET => push_inset(s, v, width, height, paint),
            PATH => {
                s.push_str(&format!("<path {paint}{rule} d=\"{}\"/>", escape(self.path.as_deref().unwrap_or(""))));
            }
            _ => {}
        }
    }
}

/// An inset() shape as an SVG path of a `width` × `height` box appended to `s` (nothing when it leaves no area): its
/// rectangle, its corners rounded as border-radius's.
fn push_inset(s: &mut String, v: &[ClipLength], width: f64, height: f64, paint: &str) {
    let (top, right, bottom, left) = (v[0].of(height), v[1].of(width), v[2].of(height), v[3].of(width));
    let (x0, y0, x1, y1) = (left, top, width - right, height - bottom);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let r = inset_radii(v, w, h);
    // A corner: an arc to (x, y), or a line when it has no radius.
    let corner = |s: &mut String, rx: f64, ry: f64, x: f64, y: f64| {
        if rx > 0.0 && ry > 0.0 {
            s.push_str(&format!(" A{},{} 0 0 1 ", f(rx), f(ry)));
        } else {
            s.push_str(" L");
        }
        s.push_str(&format!("{},{}", f(x), f(y)));
    };
    s.push_str(&format!("<path {paint} d=\"M{},{}", f(x0 + r[0]), f(y0)));
    s.push_str(&format!(" L{},{}", f(x1 - r[2]), f(y0)));
    corner(s, r[2], r[3], x1, y0 + r[3]);
    s.push_str(&format!(" L{},{}", f(x1), f(y1 - r[5])));
    corner(s, r[4], r[5], x1 - r[4], y1);
    s.push_str(&format!(" L{},{}", f(x0 + r[6]), f(y1)));
    corner(s, r[6], r[7], x0, y1 - r[7]);
    s.push_str(&format!(" L{},{}", f(x0), f(y0 + r[1])));
    corner(s, r[0], r[1], x0 + r[0], y0);
    s.push_str(" Z\"/>");
}

/// An inset() shape's corner radii (x then y, from the top left clockwise) as border-radius's: percentages of its `w`
/// × `h` rectangle, scaled down together when they overlap.
fn inset_radii(v: &[ClipLength], w: f64, h: f64) -> [f64; 8] {
    let mut r = [0.0f64; 8];
    for c in 0..4 {
        r[2 * c] = v[4 + 2 * c].of(w).max(0.0);
        r[2 * c + 1] = v[5 + 2 * c].of(h).max(0.0);
    }
    let mut factor = 1.0f64;
    for (sum, room) in [(r[0] + r[2], w), (r[4] + r[6], w), (r[1] + r[7], h), (r[3] + r[5], h)] {
        if sum > room {
            factor = factor.min(room / sum);
        }
    }
    for k in &mut r {
        *k *= factor;
    }
    r
}

/// `v.ToString("0.####")`: at most four decimals, rounded half away from zero, no trailing zeros.
fn f(v: f64) -> String {
    let rounded = (v * 10000.0).round() / 10000.0;
    let mut text = format!("{rounded:.4}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" { "0".into() } else { text }
}

/// XML's five escapes (SecurityElement.Escape).
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// A length: pixels, a percentage, 0, or calc() of them added and subtracted; any other math function, or calc() that
/// multiplies or divides (`calc((100% - 10px) / 2)`), as CSS math reduces it to pixels and a percentage.
pub fn length(token: &str) -> Option<ClipLength> {
    let token = token.trim();
    if token.ends_with(')') && crate::values::MATH_FUNCTIONS.iter().any(|m| token.starts_with(m))
        && let Some((px, percent)) = crate::values::math_length(token)
    {
        return Some(ClipLength::new(px, percent));
    }
    if token.starts_with("calc(") && token.ends_with(')') {
        return sum(&token[5..token.len() - 1]);
    }
    if token.starts_with('(') && token.ends_with(')') && token.len() >= 2 {
        return sum(&token[1..token.len() - 1]);
    }
    if matches!(token, "0" | "+0" | "-0") {
        return Some(ClipLength::new(0.0, 0.0));
    }
    if let Some(p) = token.strip_suffix('%')
        && let Some(p) = crate::number::parse_double(p)
    {
        return Some(ClipLength::new(0.0, p));
    }
    if let Some(px) = token.strip_suffix("px")
        && let Some(px) = crate::number::parse_double(px)
    {
        return Some(ClipLength::new(px, 0.0));
    }
    None
}

/// a ± b ± c … of lengths (calc()'s sum).
fn sum(expression: &str) -> Option<ClipLength> {
    let (mut px, mut percent, mut sign) = (0.0, 0.0, 1.0);
    for term in tokens(expression) {
        if term == "+" || term == "-" {
            sign = if term == "-" { -1.0 } else { 1.0 };
            continue;
        }
        let l = length(term)?;
        (px, percent, sign) = (px + sign * l.px, percent + sign * l.percent, 1.0);
    }
    Some(ClipLength::new(px, percent))
}

fn polygon(args: &str) -> Option<ClipPath> {
    // polygon( <'fill-rule'>? [ round <length> ]? , [<length-percentage> <length-percentage>]# ) (CSS Shapes 1 §3.1).
    let mut points = split(args, ',');
    let mut even_odd = false;
    let mut round = None;
    if let Some(first) = points.first().copied() {
        let words = tokens(first);
        let mut k = 0;
        if let Some(&rule) = words.first()
            && (rule == "evenodd" || rule == "nonzero")
        {
            even_odd = rule == "evenodd";
            k = 1;
        }
        if words.get(k) == Some(&"round") {
            // A length, not negative; no percentage (`<length>`).
            let r = length(words.get(k + 1)?)?;
            if r.percent != 0.0 || r.px < 0.0 {
                return None;
            }
            round = Some(r);
            k += 2;
        }
        if k > 0 {
            if k != words.len() {
                return None;
            }
            points.remove(0);
        }
    }
    let mut values = Vec::new();
    if let Some(r) = round {
        values.push(r);
    }
    for point in points {
        let xy = tokens(point);
        if xy.len() != 2 {
            return None;
        }
        values.push(length(xy[0])?);
        values.push(length(xy[1])?);
    }
    let kind = if round.is_some() { ROUND_POLYGON } else { POLYGON };
    (values.len() - round.is_some() as usize >= 6).then(|| ClipPath::new(kind, even_odd, values))
}

fn circle(args: &str) -> Option<ClipPath> {
    let (size, at) = at_split(args);
    if size.len() > 1 {
        return None;
    }
    let r = radius(size.first().copied())?;
    let (x, y) = position(&at)?;
    Some(ClipPath::new(CIRCLE, false, vec![r, x, y]))
}

fn ellipse(args: &str) -> Option<ClipPath> {
    let (size, at) = at_split(args);
    if size.len() == 1 || size.len() > 2 {
        return None;
    }
    let (x, y) = position(&at)?;
    let rx = radius(if size.len() == 2 { Some(size[0]) } else { None })?;
    let ry = radius(if size.len() == 2 { Some(size[1]) } else { None })?;
    Some(ClipPath::new(ELLIPSE, false, vec![rx, ry, x, y]))
}

/// inset(<length>{1,4} [round <border-radius>]?): its edges as margin's, its corners as border-radius's.
fn inset(args: &str) -> Option<ClipPath> {
    let (edges, round) = round_split(args);
    if edges.is_empty() || edges.len() > 4 {
        return None;
    }
    let mut e = Vec::with_capacity(edges.len());
    for edge in &edges {
        e.push(length(edge)?);
    }
    let top = e[0];
    let right = if e.len() > 1 { e[1] } else { top };
    let bottom = if e.len() > 2 { e[2] } else { top };
    let left = if e.len() > 3 { e[3] } else { right };
    with_radii([top, right, bottom, left], round)
}

/// xywh(x y w h [round …]): the rectangle from its top left corner, as an inset.
fn xywh(args: &str) -> Option<ClipPath> {
    let (parts, round) = round_split(args);
    if parts.len() != 4 {
        return None;
    }
    let (x, y, w, h) = (length(&parts[0])?, length(&parts[1])?, length(&parts[2])?, length(&parts[3])?);
    let right = ClipLength::new(-x.px - w.px, 100.0 - x.percent - w.percent);
    let bottom = ClipLength::new(-y.px - h.px, 100.0 - y.percent - h.percent);
    with_radii([y, right, bottom, x], round)
}

/// rect(top right bottom left [round …]): its edges from the box's top left corner (auto: the box's edge), as an inset.
fn rect(args: &str) -> Option<ClipPath> {
    let (parts, round) = round_split(&args.replace(',', " "));
    if parts.len() != 4 {
        return None;
    }
    let edge = |token: &str, auto: ClipLength| if token == "auto" { Some(auto) } else { length(token) };
    let top = edge(&parts[0], ClipLength::default())?;
    let right = edge(&parts[1], ClipLength::new(0.0, 100.0))?;
    let bottom = edge(&parts[2], ClipLength::new(0.0, 100.0))?;
    let left = edge(&parts[3], ClipLength::default())?;
    with_radii(
        [top, ClipLength::new(-right.px, 100.0 - right.percent), ClipLength::new(-bottom.px, 100.0 - bottom.percent), left],
        round,
    )
}

fn with_radii(edges: [ClipLength; 4], round: Option<Vec<String>>) -> Option<ClipPath> {
    let mut values = vec![ClipLength::default(); 12];
    values[..4].copy_from_slice(&edges);
    if let Some(round) = round {
        // border-radius: up to four horizontal radii, then "/" and up to four vertical ones (the same when left out).
        let slash = round.iter().position(|t| t == "/");
        let (horizontal, vertical) = match slash {
            None => (&round[..], &round[..]),
            Some(s) => (&round[..s], &round[s + 1..]),
        };
        let (h, v) = (corners(horizontal)?, corners(vertical)?);
        for corner in 0..4 {
            values[4 + 2 * corner] = h[corner];
            values[5 + 2 * corner] = v[corner];
        }
    }
    Some(ClipPath::new(INSET, false, values))
}

/// One to four radii as border-radius gives them to the corners: top left, top right, bottom right, bottom left.
fn corners(tokens: &[String]) -> Option<[ClipLength; 4]> {
    if tokens.is_empty() || tokens.len() > 4 {
        return None;
    }
    let mut r = Vec::with_capacity(tokens.len());
    for token in tokens {
        let l = length(token)?;
        if l.px < 0.0 || l.percent < 0.0 {
            return None;
        }
        r.push(l);
    }
    Some(match r.len() {
        1 => [r[0], r[0], r[0], r[0]],
        2 => [r[0], r[1], r[0], r[1]],
        3 => [r[0], r[1], r[2], r[1]],
        _ => [r[0], r[1], r[2], r[3]],
    })
}

fn path_of(args: &str) -> Option<ClipPath> {
    let mut parts = split(args, ',');
    let mut even_odd = false;
    if parts.len() == 2 {
        even_odd = parts[0].trim() == "evenodd";
        parts.remove(0);
    }
    let d = if parts.len() == 1 { parts[0].trim() } else { "" };
    let quote = d.chars().next()?;
    if d.len() < 2 || !matches!(quote, '"' | '\'') || !d.ends_with(quote) {
        return None;
    }
    Some(ClipPath { kind: PATH, even_odd, values: Vec::new(), path: Some(d[1..d.len() - 1].to_string()) })
}

/// A radius: a length, closest-side (the default) or farthest-side.
fn radius(token: Option<&str>) -> Option<ClipLength> {
    match token {
        None | Some("closest-side") => Some(ClipLength::new(0.0, -1.0)),
        Some("farthest-side") => Some(ClipLength::new(0.0, -2.0)),
        Some(t) => length(t).filter(|l| l.px >= 0.0 && l.percent >= 0.0),
    }
}

/// A position after "at": one or two values, keywords or lengths (the centre when left out).
fn position(tokens: &[&str]) -> Option<(ClipLength, ClipLength)> {
    let centre = ClipLength::new(0.0, 50.0);
    if tokens.is_empty() {
        return Some((centre, centre));
    }
    if tokens.len() > 2 {
        return None;
    }
    let keyword = |t: &str| match t {
        "left" | "top" => Some(ClipLength::new(0.0, 0.0)),
        "center" => Some(ClipLength::new(0.0, 50.0)),
        "right" | "bottom" => Some(ClipLength::new(0.0, 100.0)),
        _ => length(t),
    };
    if tokens.len() == 1 {
        let only = keyword(tokens[0])?;
        return Some(if matches!(tokens[0], "top" | "bottom") { (centre, only) } else { (only, centre) });
    }
    // Two: x then y, unless the first is a vertical keyword (top left).
    let (a, b) = if matches!(tokens[0], "top" | "bottom") || matches!(tokens[1], "left" | "right") {
        (tokens[1], tokens[0])
    } else {
        (tokens[0], tokens[1])
    };
    Some((keyword(a)?, keyword(b)?))
}

/// The tokens before "at" and those after it.
fn at_split(args: &str) -> (Vec<&str>, Vec<&str>) {
    let tokens = tokens(args);
    match tokens.iter().position(|&t| t == "at") {
        None => (tokens, Vec::new()),
        Some(at) => (tokens[..at].to_vec(), tokens[at + 1..].to_vec()),
    }
}

/// The tokens before "round" and those after it (None without it).
fn round_split(args: &str) -> (Vec<String>, Option<Vec<String>>) {
    let spaced = args.replace('/', " / ");
    let tokens: Vec<String> = tokens(&spaced).into_iter().map(str::to_string).collect();
    match tokens.iter().position(|t| t == "round") {
        None => (tokens, None),
        Some(round) => (tokens[..round].to_vec(), Some(tokens[round + 1..].to_vec())),
    }
}

/// Whitespace-separated tokens, a parenthesised group kept whole.
fn tokens(value: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    let mut chars = value.char_indices().map(|(i, c)| (i, c)).chain(std::iter::once((value.len(), ' ')));
    for (k, ch) in chars.by_ref() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        }
        if ch.is_whitespace() && depth <= 0 {
            if let Some(s) = start {
                tokens.push(&value[s..k]);
            }
            start = None;
        } else if start.is_none() {
            start = Some(k);
        }
    }
    tokens
}

/// Parts between top-level separators.
fn split(value: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut quoted) = (0i32, 0usize, false);
    for (k, ch) in value.char_indices() {
        if ch == '"' || ch == '\'' {
            quoted = !quoted;
        } else if !quoted && ch == '(' {
            depth += 1;
        } else if !quoted && ch == ')' {
            depth -= 1;
        } else if !quoted && depth == 0 && ch == separator {
            parts.push(&value[start..k]);
            start = k + ch.len_utf8();
        }
    }
    parts.push(&value[start..]);
    parts
}

/// A radius resolved: a length (a percentage of basis), closest-side or farthest-side from the centre.
#[allow(clippy::too_many_arguments)]
fn side(r: ClipLength, cx: f64, cy: f64, width: f64, height: f64, basis: f64, horizontal: bool, both: bool) -> f64 {
    if r.percent >= 0.0 {
        return r.of(basis).max(0.0);
    }
    let (dx0, dx1, dy0, dy1) = (cx.abs(), (width - cx).abs(), cy.abs(), (height - cy).abs());
    let closest = r.percent == -1.0;
    let x = if closest { dx0.min(dx1) } else { dx0.max(dx1) };
    let y = if closest { dy0.min(dy1) } else { dy0.max(dy1) };
    if both {
        return if closest { x.min(y) } else { x.max(y) };
    }
    if horizontal { x } else { y }
}

/// The lengths of a clip-path value in a unit other than pixels or a percentage (em, rem, vw…), made pixels by
/// `units` before the shape is read (its percentages stay, for the box they are of): the C# `ShapeLengthUnits` regex,
/// `(?<![\w.\-])-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?(?:em|rem|ex|ch|vw|vh|vmin|vmax|svw|svh|lvw|lvh|dvw|dvh|pt|pc|cm|mm|in|q)(?![\w%])`.
pub fn resolve_shape_units(value: &str, units: &mut dyn FnMut(&str) -> String) -> String {
    const UNITS: [&str; 20] =
        ["em", "rem", "ex", "ch", "vw", "vh", "vmin", "vmax", "svw", "svh", "lvw", "lvh", "dvw", "dvh", "pt", "pc", "cm", "mm", "in", "q"];
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let b = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        let before_ok = value[..i].chars().next_back().is_none_or(|p| !(word(p) || p == '.' || p == '-'));
        if before_ok && (b[i] == b'-' || b[i].is_ascii_digit() || b[i] == b'.') {
            if let Some(end) = unit_match(value, i, &UNITS, &word) {
                out.push_str(&value[copied..i]);
                out.push_str(&units(&value[i..end]));
                copied = end;
                i = end;
                continue;
            }
        }
        i += value[i..].chars().next().map_or(1, char::len_utf8);
    }
    out.push_str(&value[copied..]);
    out
}

// The end of a number with one of `units` at `start` (as the regex backtracks: with an exponent, then without).
fn unit_match(value: &str, start: usize, units: &[&str], word: &dyn Fn(char) -> bool) -> Option<usize> {
    let b = value.as_bytes();
    let mut i = start;
    if b[i] == b'-' {
        i += 1;
    }
    // \d+\.?\d* | \.\d+, greedy.
    let number = number_end(b, i)?;
    let mut ends = Vec::new();
    // (?:e-?\d+)?
    if let Some(end) = exponent_end(b, number) {
        ends.push(end);
    }
    ends.push(number);
    ends.into_iter().find_map(|at| unit_end(value, at, units, word))
}

/// Where the ASCII digits from `j` end.
fn digits_end(b: &[u8], mut j: usize) -> usize {
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    j
}

/// The end of `\d+\.?\d*` or `\.\d+` at `i` (greedy); None when neither starts there.
fn number_end(b: &[u8], i: usize) -> Option<usize> {
    if i < b.len() && b[i].is_ascii_digit() {
        let mut j = digits_end(b, i);
        if j < b.len() && b[j] == b'.' {
            j = digits_end(b, j + 1);
        }
        Some(j)
    } else if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
        Some(digits_end(b, i + 1))
    } else {
        None
    }
}

/// The end of an exponent `e-?\d+` at `at`; None when there is none.
fn exponent_end(b: &[u8], at: usize) -> Option<usize> {
    if at >= b.len() || b[at] != b'e' {
        return None;
    }
    let mut j = at + 1;
    if j < b.len() && b[j] == b'-' {
        j += 1;
    }
    (j < b.len() && b[j].is_ascii_digit()).then(|| digits_end(b, j))
}

/// The end of one of `units` at `at` that no word character or `%` follows; None when none does.
fn unit_end(value: &str, at: usize, units: &[&str], word: &dyn Fn(char) -> bool) -> Option<usize> {
    for unit in units {
        if value[at..].starts_with(unit) {
            let after = at + unit.len();
            let next = value[after..].chars().next();
            if next.is_none_or(|c| !(word(c) || c == '%')) {
                return Some(after);
            }
        }
    }
    None
}
