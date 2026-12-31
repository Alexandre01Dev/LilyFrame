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
/// shape() (CSS Shapes 2 §3.2): its commands in `path` (`shape_commands`: one word each, what its lengths are), their
/// lengths in `values` in order, each a percentage of the box's width (an x) or height (a y).
pub const SHAPE: u8 = 7;
/// A box's corners as corner-shape draws them (CSS Borders 4 §6): each corner's horizontal radius (top-left first,
/// clockwise; percentages of the width), its vertical radius (of the height), then its superellipse's parameter K
/// (in pixels: 1 round, 2 squircle, 0 bevel, -1 scoop, ±infinity square and notch).
pub const CORNERS: u8 = 8;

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
    /// The border box too, of the corners a `corner-shape` gives a box: what overflows it is seen (a `border-shape` cuts all).
    pub const CORNERS: u8 = 4;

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
            shape_box::BORDER | shape_box::CORNERS => (0.0, 0.0, 0.0, 0.0),
            shape_box::PADDING | shape_box::CONTENT => (t, r, b, l),
            _ => (t / 2.0, r / 2.0, b / 2.0, l / 2.0),
        };
        (l, t, (width - l - r).max(0.0), (height - t - b).max(0.0))
    }

    /// Whether it is the corners of a box (`corner-shape`), not a `border-shape`.
    pub fn is_corners(&self) -> bool {
        self.boxes[0] == shape_box::CORNERS
    }

    /// The inner shape filled, white: what cuts what a box with such corners holds, where its `overflow` does.
    pub fn inner_svg(&self, width: f64, height: f64, view: Option<(f64, f64, f64, f64)>) -> String {
        let mut s = svg_open(width, height, view);
        if let Some(inner) = &self.inner {
            self.push_in_box(&mut s, inner, self.boxes[1], width, height, "fill=\"#fff\"");
        }
        s.push_str("</svg>");
        s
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

/// A float's `shape-outside` (CSS Shapes 1 §3.1): a basic shape in one of its boxes, that box alone with its corners, or
/// what an image covers in its content box.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeOutside {
    /// `m` the margin box, `b` the border box, `p` the padding box, `c` the content box.
    pub within: char,
    pub shape: Option<ClipPath>,
    /// The image's address.
    pub image: Option<std::rc::Rc<str>>,
}

/// What a picture covers where its alpha is above a threshold: for as many equal rows as it has, from the top, where the
/// first such pixel starts and the last one ends, parts of its width (`1 0` for none).
#[derive(Clone, Debug, PartialEq)]
pub struct ImageRows {
    /// Its natural size in pixels.
    pub size: (f64, f64),
    pub rows: std::rc::Rc<[[f32; 2]]>,
}

impl ImageRows {
    /// The text the core lays the lines out by, the picture's size `zoom` times its own, or its box's (`fills`: an image's
    /// element shows it so).
    pub fn text(&self, margin: ClipLength, fills: bool, zoom: f64) -> String {
        use std::fmt::Write;
        let mut text = format!("c {} {} ", margin.px, margin.percent);
        let _ = if fills { write!(text, "r") } else { write!(text, "n {} {}", self.size.0 * zoom, self.size.1 * zoom) };
        for [from, to] in self.rows.iter() {
            let _ = write!(text, " {from} {to}");
        }
        text
    }
}

impl ShapeOutside {
    /// A value of one basic shape, of one box, or of both in any order (`cased`: as written, for path()'s data).
    pub fn parse(value: &str, cased: &str) -> Option<ShapeOutside> {
        let (mut within, mut shape) = (None, None);
        for token in tokens(value) {
            let boxed = match token {
                "margin-box" => Some('m'),
                "border-box" => Some('b'),
                "padding-box" => Some('p'),
                "content-box" => Some('c'),
                _ => None,
            };
            if boxed.is_some() {
                if within.is_some() {
                    return None;
                }
                within = boxed;
            } else {
                if shape.is_some() {
                    return None;
                }
                let written = cased.to_ascii_lowercase().find(token).and_then(|at| cased.get(at..at + token.len()));
                shape = Some(ClipPath::parse(token, written)?);
            }
        }
        (within.is_some() || shape.is_some()).then(|| ShapeOutside { within: within.unwrap_or('m'), shape, image: None })
    }

    /// The text the core lays the lines out by (`lilyframe-ui`'s `flex/pass/shape.rs` says what it holds), with the box's
    /// corners' radii, horizontal then vertical, from the top left clockwise. None for a shape it does not know: shape().
    pub fn text(&self, margin: ClipLength, corners: [[ClipLength; 4]; 2]) -> Option<String> {
        use std::fmt::Write;
        let mut text = format!("{} {} {}", self.within, margin.px, margin.percent);
        let mut add = |kind: char, lengths: &mut dyn Iterator<Item = ClipLength>| {
            let _ = write!(text, " {kind}");
            for length in lengths {
                let _ = write!(text, " {} {}", length.px, length.percent);
            }
        };
        match &self.shape {
            None => add('k', &mut corners.iter().flatten().copied()),
            Some(ClipPath { kind, values, .. }) => match *kind {
                CIRCLE => add('o', &mut values.iter().copied()),
                ELLIPSE => add('e', &mut values.iter().copied()),
                POLYGON => add('p', &mut values.iter().copied()),
                // (Its corners are not rounded here.)
                ROUND_POLYGON => add('p', &mut values.iter().skip(1).copied()),
                // (In the box's pixels: its curves as straight pieces.)
                PATH => {
                    let track = crate::compiler::motion_path::Track::of_data(self.shape.as_ref()?.path.as_deref()?, 1.0)?;
                    let lengths = track.outline().into_iter().flat_map(|(x, y)| [ClipLength::new(x, 0.0), ClipLength::new(y, 0.0)]);
                    add('p', &mut lengths.collect::<Vec<_>>().into_iter());
                }
                INSET if values.len() == 12 => {
                    let radii = &values[4..];
                    let across = radii.iter().step_by(2);
                    let down = radii.iter().skip(1).step_by(2);
                    add('i', &mut values[..4].iter().chain(across).chain(down).copied());
                }
                _ => return None,
            },
        }
        Some(text)
    }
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
    /// Its lengths times `r` (a path()'s data left as it is).
    pub fn scaled(&self, r: f64) -> ClipPath {
        let values = self.values.iter().map(|v| ClipLength::new(v.px * r, v.percent)).collect();
        ClipPath { values, ..self.clone() }
    }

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
            "shape" => shape_of(args),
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

    /// A circle or an ellipse about another centre, in pixels (one that does not say where its own is: CSS Motion Path 1
    /// §2.1.2); another shape as it is.
    pub fn centred_at(&self, (x, y): (f64, f64)) -> ClipPath {
        let mut shape = self.clone();
        if matches!(self.kind, CIRCLE | ELLIPSE) && self.values.len() >= 3 {
            let at = shape.values.len() - 2;
            (shape.values[at], shape.values[at + 1]) = (ClipLength::new(x, 0.0), ClipLength::new(y, 0.0));
        }
        shape
    }

    /// The shape's outline in a `width` × `height` box as SVG path data, from the point and the way round CSS Motion
    /// Path 1 §2.1.2 gives it (a circle and an ellipse from their right, a rectangle from the end of its top left
    /// corner, clockwise); None for a shape of a border's.
    pub fn outline(&self, width: f64, height: f64) -> Option<String> {
        let v = &self.values;
        let oval = |cx: f64, cy: f64, rx: f64, ry: f64| {
            let (r, l, t, b) = (f(cx + rx), f(cx - rx), f(cy - ry), f(cy + ry));
            let (cx, cy, rx, ry) = (f(cx), f(cy), f(rx), f(ry));
            format!("M{r},{cy} A{rx},{ry} 0 0 1 {cx},{b} A{rx},{ry} 0 0 1 {l},{cy} A{rx},{ry} 0 0 1 {cx},{t} A{rx},{ry} 0 0 1 {r},{cy} Z")
        };
        match self.kind {
            POLYGON => {
                let mut d = String::new();
                for (i, p) in v.chunks_exact(2).enumerate() {
                    d.push_str(&format!("{}{},{} ", if i == 0 { "M" } else { "L" }, f(p[0].of(width)), f(p[1].of(height))));
                }
                d.push('Z');
                Some(d)
            }
            CIRCLE => {
                let (cx, cy) = (v[1].of(width), v[2].of(height));
                let r = side(v[0], cx, cy, width, height, (width * width + height * height).sqrt() / 2f64.sqrt(), false, true);
                Some(oval(cx, cy, r, r))
            }
            ELLIPSE => {
                let (cx, cy) = (v[2].of(width), v[3].of(height));
                Some(oval(cx, cy, side(v[0], cx, cy, width, height, width, true, false), side(v[1], cx, cy, width, height, height, false, false)))
            }
            INSET => {
                let (x0, y0) = (v[3].of(width), v[0].of(height));
                let (w, h) = ((width - v[1].of(width) - x0).max(0.0), (height - v[2].of(height) - y0).max(0.0));
                Some(inset_data(x0, y0, x0 + w, y0 + h, inset_radii(v, w, h)))
            }
            PATH => self.path.clone(),
            SHAPE => shape_path(self.path.as_deref().unwrap_or(""), v, width, height),
            _ => None,
        }
    }

    /// The rectangle an inset() shape is in a `width` × `height` box (left, top, right, bottom), with its corners' radii
    /// across, then down, from the top left clockwise: drawn as one, without an image of it. A circle() and an ellipse()
    /// too, the rectangle around them rounded by half its sides: one that moves had its image made again for each picture.
    /// None for any other shape.
    pub fn rectangle(&self, width: f64, height: f64) -> Option<([f64; 4], [f64; 4], [f64; 4])> {
        let v = &self.values;
        if matches!(self.kind, CIRCLE | ELLIPSE) && v.len() >= 3 {
            let edges = self.reach(width, height)?;
            return Some((edges, [(edges[2] - edges[0]) / 2.0; 4], [(edges[3] - edges[1]) / 2.0; 4]));
        }
        if self.kind != INSET || v.len() < 12 {
            return None;
        }
        let (x0, y0) = (v[3].of(width), v[0].of(height));
        let (x1, y1) = ((width - v[1].of(width)).max(x0), (height - v[2].of(height)).max(y0));
        let r = inset_radii(v, x1 - x0, y1 - y0);
        Some(([x0, y0, x1, y1], [r[0], r[2], r[4], r[6]], [r[1], r[3], r[5], r[7]]))
    }

    /// How far the shape goes in a `width` × `height` box, or past it (left, top, right, bottom); None for a path's, which
    /// its outline tells.
    pub fn reach(&self, width: f64, height: f64) -> Option<[f64; 4]> {
        let v = &self.values;
        let around = |points: &[ClipLength]| {
            points.chunks_exact(2).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, b], p| {
                let (x, y) = (p[0].of(width), p[1].of(height));
                [l.min(x), t.min(y), r.max(x), b.max(y)]
            })
        };
        let oval = |cx: f64, cy: f64, rx: f64, ry: f64| [cx - rx, cy - ry, cx + rx, cy + ry];
        match self.kind {
            INSET => self.rectangle(width, height).map(|(edges, _, _)| edges),
            CIRCLE => {
                let (cx, cy) = (v[1].of(width), v[2].of(height));
                let r = side(v[0], cx, cy, width, height, (width * width + height * height).sqrt() / 2f64.sqrt(), false, true);
                Some(oval(cx, cy, r, r))
            }
            ELLIPSE => {
                let (cx, cy) = (v[2].of(width), v[3].of(height));
                Some(oval(cx, cy, side(v[0], cx, cy, width, height, width, true, false), side(v[1], cx, cy, width, height, height, false, false)))
            }
            POLYGON if v.len() > 1 => Some(around(v)),
            ROUND_POLYGON if v.len() > 2 => Some(around(&v[1..])),
            PATH | SHAPE => None,
            _ => Some([0.0, 0.0, width, height]),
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

    /// Whether a point of a `width` × `height` box is in the shape, for the pointer, which finds nothing outside it (CSS
    /// Masking 1 §3.5). A shape that is not a circle, an ellipse, an inset or a polygon holds its whole box.
    pub fn holds(&self, width: f64, height: f64, x: f64, y: f64) -> bool {
        let v = &self.values;
        match self.kind {
            POLYGON => {
                let points: Vec<(f64, f64)> = v.chunks_exact(2).map(|p| (p[0].of(width), p[1].of(height))).collect();
                let mut turns = 0i32;
                for (i, &(x0, y0)) in points.iter().enumerate() {
                    let (x1, y1) = points[(i + 1) % points.len()];
                    if (y0 <= y) != (y1 <= y) && (x1 - x0) * (y - y0) / (y1 - y0) + x0 > x {
                        turns += if y1 > y0 { 1 } else { -1 };
                    }
                }
                if self.even_odd { turns % 2 != 0 } else { turns != 0 }
            }
            CIRCLE => {
                let (cx, cy) = (v[1].of(width), v[2].of(height));
                let r = side(v[0], cx, cy, width, height, (width * width + height * height).sqrt() / 2f64.sqrt(), false, true);
                (x - cx).powi(2) + (y - cy).powi(2) < r * r
            }
            ELLIPSE => {
                let (cx, cy) = (v[2].of(width), v[3].of(height));
                let rx = side(v[0], cx, cy, width, height, width, true, false);
                let ry = side(v[1], cx, cy, width, height, height, false, false);
                rx > 0.0 && ry > 0.0 && ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0
            }
            INSET => x >= v[3].of(width) && y >= v[0].of(height) && x < width - v[1].of(width) && y < height - v[2].of(height),
            _ => true,
        }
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
            SHAPE => {
                if let Some(d) = shape_path(self.path.as_deref().unwrap_or(""), v, width, height) {
                    s.push_str(&format!("<path {paint}{rule} d=\"{d}\"/>"));
                }
            }
            CORNERS if matches!(v.len(), 12 | 20) => s.push_str(&format!("<path {paint} d=\"{}\"/>", corners_path(v, width, height))),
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
    s.push_str(&format!("<path {paint} d=\"{}\"/>", inset_data(x0, y0, x1, y1, inset_radii(v, x1 - x0, y1 - y0))));
}

/// A rectangle's outline, its corners' radii x then y from the top left clockwise, as SVG path data.
fn inset_data(x0: f64, y0: f64, x1: f64, y1: f64, r: [f64; 8]) -> String {
    let mut data = String::new();
    let s = &mut data;
    // A corner: an arc to (x, y), or a line when it has no radius.
    let corner = |s: &mut String, rx: f64, ry: f64, x: f64, y: f64| {
        if rx > 0.0 && ry > 0.0 {
            s.push_str(&format!(" A{},{} 0 0 1 ", f(rx), f(ry)));
        } else {
            s.push_str(" L");
        }
        s.push_str(&format!("{},{}", f(x), f(y)));
    };
    s.push_str(&format!("M{},{}", f(x0 + r[0]), f(y0)));
    s.push_str(&format!(" L{},{}", f(x1 - r[2]), f(y0)));
    corner(s, r[2], r[3], x1, y0 + r[3]);
    s.push_str(&format!(" L{},{}", f(x1), f(y1 - r[5])));
    corner(s, r[4], r[5], x1 - r[4], y1);
    s.push_str(&format!(" L{},{}", f(x0 + r[6]), f(y1)));
    corner(s, r[6], r[7], x0, y1 - r[7]);
    s.push_str(&format!(" L{},{}", f(x0), f(y0 + r[1])));
    corner(s, r[0], r[1], x0 + r[0], y0);
    s.push_str(" Z");
    data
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

/// A position after "at": one or two values, keywords or lengths, or each side with a distance from it
/// (`bottom 25% right 10px`; the centre when left out).
pub(crate) fn position(tokens: &[&str]) -> Option<(ClipLength, ClipLength)> {
    let centre = ClipLength::new(0.0, 50.0);
    if tokens.is_empty() {
        return Some((centre, centre));
    }
    if tokens.len() == 4 {
        let side = |keyword: &str, l: &str| -> Option<(bool, ClipLength)> {
            let l = length(l)?;
            Some(match keyword {
                "left" => (true, l),
                "right" => (true, ClipLength::new(-l.px, 100.0 - l.percent)),
                "top" => (false, l),
                "bottom" => (false, ClipLength::new(-l.px, 100.0 - l.percent)),
                _ => return None,
            })
        };
        return match (side(tokens[0], tokens[1])?, side(tokens[2], tokens[3])?) {
            ((true, x), (false, y)) | ((false, y), (true, x)) => Some((x, y)),
            _ => None,
        };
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
    use crate::values::UNIT_NUMBER_UNITS as UNITS;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let b = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        let before_ok = value[..i].chars().next_back().is_none_or(|p| !(word(p) || p == '.' || p == '-'));
        if before_ok && (b[i] == b'-' || b[i].is_ascii_digit() || b[i] == b'.') {
            if let Some(end) = unit_match(value, i, UNITS, &word) {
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

/// shape(<fill-rule>? from <x> <y>, <command>#) (CSS Shapes 2 §3.2): `move`, `line`, `hline`, `vline`, `curve` (one
/// control point or two), `smooth` (none or one), `arc` (`of` one radius or two, `cw`/`ccw`, `large`/`small`, `rotate`
/// an angle in deg) and `close`, each `to` (in the box) or `by` (from the current point). Its commands are kept as one
/// word each in `path` (an SVG command letter, lower case for `by`; an arc's flags and angle after it: `A1,0,30`), its
/// lengths in order in `values`.
fn shape_of(args: &str) -> Option<ClipPath> {
    let parts = split(args, ',');
    let first = tokens(parts.first()?);
    let mut k = 0;
    let mut even_odd = false;
    if let Some(&rule) = first.first()
        && (rule == "evenodd" || rule == "nonzero")
    {
        even_odd = rule == "evenodd";
        k = 1;
    }
    if first.get(k) != Some(&"from") || first.len() != k + 3 {
        return None;
    }
    let mut values = vec![length(first[k + 1])?, length(first[k + 2])?];
    let mut commands = vec!["M".to_string()];
    for part in &parts[1..] {
        let t = tokens(part);
        let (name, rest) = t.split_first()?;
        if *name == "close" {
            if !rest.is_empty() {
                return None;
            }
            commands.push("Z".into());
            continue;
        }
        let (by, rest) = match rest.split_first()? {
            (&"to", rest) => (false, rest),
            (&"by", rest) => (true, rest),
            _ => return None,
        };
        let letter = |c: char| if by { c.to_ascii_lowercase().to_string() } else { c.to_string() };
        match *name {
            "move" | "line" if rest.len() == 2 => {
                commands.push(letter(if *name == "move" { 'M' } else { 'L' }));
                values.push(length(rest[0])?);
                values.push(length(rest[1])?);
            }
            "hline" | "vline" if rest.len() == 1 => {
                commands.push(letter(if *name == "hline" { 'H' } else { 'V' }));
                values.push(length(rest[0])?);
            }
            "curve" | "smooth" => {
                // <x> <y> [with <x> <y> [/ <x> <y>]]: the end, then its control points.
                let (end, controls) = rest.split_at(2.min(rest.len()));
                if end.len() != 2 {
                    return None;
                }
                let mut points = Vec::new();
                if let Some((&"with", more)) = controls.split_first() {
                    let more: Vec<&str> = more.iter().copied().filter(|w| *w != "/").collect();
                    if more.len() != 2 && more.len() != 4 {
                        return None;
                    }
                    for w in more {
                        points.push(length(w)?);
                    }
                } else if !controls.is_empty() {
                    return None;
                }
                let cubic = points.len() == 4;
                let c = match (*name, points.len()) {
                    ("curve", 4) => 'C',
                    ("curve", 2) => 'Q',
                    ("smooth", 2) => 'S',
                    ("smooth", 0) => 'T',
                    _ => return None,
                };
                let _ = cubic;
                commands.push(letter(c));
                values.extend(points);
                values.push(length(end[0])?);
                values.push(length(end[1])?);
            }
            "arc" if rest.len() >= 4 => {
                let (x, y) = (length(rest[0])?, length(rest[1])?);
                if rest[2] != "of" {
                    return None;
                }
                let mut i = 3;
                let rx = length(rest[i])?;
                i += 1;
                let ry = match rest.get(i).and_then(|w| length(w)) {
                    Some(ry) => {
                        i += 1;
                        ry
                    }
                    None => rx,
                };
                let (mut sweep, mut large, mut rotate) = (0u8, 0u8, 0.0f64);
                while i < rest.len() {
                    match rest[i] {
                        "cw" => sweep = 1,
                        "ccw" => sweep = 0,
                        "large" => large = 1,
                        "small" => large = 0,
                        "rotate" => {
                            i += 1;
                            let a = rest.get(i)?;
                            rotate = crate::number::parse_double(a.strip_suffix("deg")?)?;
                        }
                        _ => return None,
                    }
                    i += 1;
                }
                commands.push(format!("{}{sweep},{large},{}", letter('A'), f(rotate)));
                values.extend([rx, ry, x, y]);
            }
            _ => return None,
        }
    }
    let mut shape = ClipPath::new(SHAPE, even_odd, values);
    shape.path = Some(commands.join(" "));
    Some(shape)
}

/// shape()'s commands (`shape_of`) and lengths as SVG path data in a `width` × `height` box; None when they do not
/// match.
fn shape_path(commands: &str, v: &[ClipLength], width: f64, height: f64) -> Option<String> {
    let mut d = String::new();
    let mut i = 0;
    let mut take = |horizontal: bool| -> Option<f64> {
        let l = v.get(i)?;
        i += 1;
        Some(l.of(if horizontal { width } else { height }))
    };
    for word in commands.split(' ').filter(|w| !w.is_empty()) {
        let letter = word.chars().next()?;
        let pairs = match letter.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 1,
            'Q' | 'S' => 2,
            'C' => 3,
            _ => 0,
        };
        if !d.is_empty() {
            d.push(' ');
        }
        match letter.to_ascii_uppercase() {
            'Z' => d.push('Z'),
            'H' => d.push_str(&format!("{letter}{}", f(take(true)?))),
            'V' => d.push_str(&format!("{letter}{}", f(take(false)?))),
            'A' => {
                let flags: Vec<&str> = word[1..].split(',').collect();
                let (rx, ry, x, y) = (take(true)?, take(false)?, take(true)?, take(false)?);
                d.push_str(&format!(
                    "{letter}{},{} {} {} {} {},{}",
                    f(rx),
                    f(ry),
                    flags.get(2).copied().unwrap_or("0"),
                    flags.get(1).copied().unwrap_or("0"),
                    flags.first().copied().unwrap_or("0"),
                    f(x),
                    f(y)
                ));
            }
            _ => {
                d.push(letter);
                for p in 0..pairs {
                    if p > 0 {
                        d.push(' ');
                    }
                    let (x, y) = (take(true)?, take(false)?);
                    d.push_str(&format!("{},{}", f(x), f(y)));
                }
            }
        }
    }
    Some(d)
}

/// The corner-shape value of one corner (CSS Borders 4 §6.2) as its superellipse's parameter K: round 1, squircle 2,
/// bevel 0, scoop -1, square +infinity, notch -infinity, superellipse(K).
pub fn corner_shape_parameter(value: &str) -> Option<f64> {
    match value {
        "round" => Some(1.0),
        "squircle" => Some(2.0),
        "bevel" => Some(0.0),
        "scoop" => Some(-1.0),
        "square" => Some(f64::INFINITY),
        "notch" => Some(f64::NEG_INFINITY),
        _ => {
            let inner = value.strip_prefix("superellipse(")?.strip_suffix(')')?.trim();
            match inner {
                "infinity" => Some(f64::INFINITY),
                "-infinity" => Some(f64::NEG_INFINITY),
                _ => crate::number::parse_double(inner).filter(|k| k.is_finite()),
            }
        }
    }
}

/// The ways across a corner's curve at its horizontal side and at its vertical one, as angles from the horizontal, where the
/// border is `across` wide on the vertical side and `down` on the horizontal one (measured in Edge 159 on nine shapes): of a
/// bevel, across the line that is as far from both ends of the outer one; of a round corner or a fuller one, along the sides;
/// of a scoop or a deeper one, the other way about; of those between them, between these.
fn across_corner(k: f64, (rx, ry): (f64, f64), (across, down): (f64, f64)) -> [f64; 2] {
    let quarter = std::f64::consts::FRAC_PI_2;
    let line = rx.atan2(ry) - ((across - down) / rx.hypot(ry)).clamp(-1.0, 1.0).asin();
    let part = (1.0 - k.abs()).max(0.0).powf(1.36);
    let (straight, other) = (quarter - part * (quarter - line), part * line);
    if k < 0.0 { [other, straight] } else { [straight, other] }
}

/// A box's corners (`CORNERS`: radii x, radii y, parameters K, then the widths of the border the path is inside of, on
/// each corner's vertical side and on its horizontal one) as SVG path data in a `width` × `height` box: the radii
/// scaled down together where two of a side go past it, each corner a superellipse. A concave one (K below 0) is turned
/// about the box's corner. Inside a border, the ends of a corner are as far from the outer one's as the border is wide there
/// (`across_corner`).
pub fn corners_path(v: &[ClipLength], width: f64, height: f64) -> String {
    let mut rx: [f64; 4] = std::array::from_fn(|i| v[i].of(width).max(0.0));
    let mut ry: [f64; 4] = std::array::from_fn(|i| v[4 + i].of(height).max(0.0));
    for i in 0..4 {
        if !(rx[i] > 0.0 && ry[i] > 0.0) {
            (rx[i], ry[i]) = (0.0, 0.0);
        }
    }
    let mut fit = 1.0f64;
    for (length, sum) in [(width, rx[0] + rx[1]), (width, rx[3] + rx[2]), (height, ry[0] + ry[3]), (height, ry[1] + ry[2])] {
        if sum > 0.0 {
            fit = fit.min(length / sum);
        }
    }
    let (rx, ry) = (rx.map(|r| r * fit), ry.map(|r| r * fit));
    let inside = |at: usize| v.get(at).map_or(0.0, |l| l.px.max(0.0));
    // Each corner of the box, the way in from it, and whether it runs from the vertical side to the horizontal one,
    // clockwise from the top left.
    let corners = [((0.0, 0.0), (1.0, 1.0), true), ((width, 0.0), (-1.0, 1.0), false), ((width, height), (-1.0, -1.0), true), ((0.0, height), (1.0, -1.0), false)];
    let mut d = String::new();
    for (i, &((px, py), (sx, sy), up)) in corners.iter().enumerate() {
        let (k, across, down) = (v[8 + i].px, inside(12 + i), inside(16 + i));
        // Its points, from the box's corner in: from the vertical side to the horizontal one.
        let mut points: Vec<(f64, f64)> = Vec::new();
        const STEPS: usize = 24;
        let n = k.abs().clamp(0.0, 10.0).exp2();
        let curve = |from: f64, to: f64, points: &mut Vec<(f64, f64)>, at: &dyn Fn(f64, f64) -> (f64, f64)| {
            for step in 0..=STEPS {
                let theta = from + (to - from) * step as f64 / STEPS as f64;
                points.push(at(theta.cos().max(0.0).powf(2.0 / n), theta.sin().max(0.0).powf(2.0 / n)));
            }
        };
        let (rx, ry) = (rx[i], ry[i]);
        if rx <= 0.0 || k == f64::INFINITY {
            points.push((across, down));
        } else if k == f64::NEG_INFINITY {
            points.extend([(across, ry + across), (rx + down, ry + across), (rx + down, down)]);
        } else if k == 1.0 && rx > across && ry > down {
            points.extend([(across, ry), (rx, down)]);
            if !up {
                points.reverse();
            }
            let place = |(x, y): (f64, f64)| format!("{},{}", f(px + sx * x), f(py + sy * y));
            d.push_str(&format!("{}{} A{},{} 0 0 1 {}", if i == 0 { "M" } else { " L" }, place(points[0]), f(rx - across), f(ry - down), place(points[1])));
            continue;
        } else {
            // Its two ends as far from the outer one's as the border is wide there, each along the way across the curve.
            let [start, end] = across_corner(k, (rx, ry), (across, down));
            let (top, side) = ((rx + down * start.cos(), down * start.sin()), (across * end.cos(), ry + across * end.sin()));
            let (wide, tall) = (top.0 - side.0, side.1 - top.1);
            // (From where it meets the one side of the border to where it meets the other.)
            let met = |at: f64| if k < 0.0 { at } else { 1.0 - at };
            let (c, s) = (met((across - side.0) / wide), met((down - top.1) / tall));
            let (from, to) = (c.clamp(0.0, 1.0).powf(n / 2.0).acos(), s.clamp(0.0, 1.0).powf(n / 2.0).asin());
            if wide > 0.0 && tall > 0.0 && (0.0..=1.0).contains(&c) && (0.0..=1.0).contains(&s) && if k < 0.0 { from > to } else { from < to } {
                curve(from, to, &mut points, &|c, s| (side.0 + wide * met(c), top.1 + tall * met(s)));
            } else {
                points.push((across, down));
            }
        }
        if !up {
            points.reverse();
        }
        for (x, y) in points {
            d.push_str(&format!("{}{},{}", if d.is_empty() { "M" } else { " L" }, f(px + sx * x), f(py + sy * y)));
        }
    }
    d.push_str(" Z");
    d
}

/// corner-shape's value (CSS Borders 4 §6.2): one to four corners' parameters K (`corner_shape_parameter`) in the
/// order top-left, top-right, bottom-right, bottom-left, repeated as border-radius repeats its radii.
pub fn corner_shapes(value: &str) -> Option<[f64; 4]> {
    let t = tokens(value);
    let k: Vec<f64> = t.iter().map(|w| corner_shape_parameter(w)).collect::<Option<_>>()?;
    match k.as_slice() {
        [a] => Some([*a; 4]),
        [a, b] => Some([*a, *b, *a, *b]),
        [a, b, c] => Some([*a, *b, *c, *b]),
        [a, b, c, d] => Some([*a, *b, *c, *d]),
        _ => None,
    }
}

/// A box's corners (`CORNERS`) from their radii (px, and percentages of the box's width and height) and parameters K.
pub fn corner_shape_path(rx: [ClipLength; 4], ry: [ClipLength; 4], k: [f64; 4]) -> ClipPath {
    let mut values: Vec<ClipLength> = rx.into_iter().chain(ry).collect();
    values.extend(k.map(|k| ClipLength::new(k, 0.0)));
    ClipPath::new(CORNERS, false, values)
}

/// The same inside a border: `across` its width on each corner's vertical side, `down` on its horizontal one.
pub fn corner_shape_inside(rx: [ClipLength; 4], ry: [ClipLength; 4], k: [f64; 4], across: [f64; 4], down: [f64; 4]) -> ClipPath {
    let mut path = corner_shape_path(rx, ry, k);
    path.values.extend(across.into_iter().chain(down).map(|px| ClipLength::new(px, 0.0)));
    path
}
