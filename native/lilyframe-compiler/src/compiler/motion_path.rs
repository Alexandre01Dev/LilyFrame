//! Motion path (CSS Motion Path 1): the point of its `offset-path` a box is at, and the way the path goes there.
//!
//! `path()` and `url()` run in the box's own coordinates, known when the page is compiled. A ray, a basic shape and a
//! coordinate box are of the containing block's box: the host gives it once the page is laid out (`Offset::place`),
//! and draws the box where that puts it.

use super::transform::{angle, compiled_length, CssTransform, Length};
use super::lower_invariant;
use crate::clip_path::{ClipLength, ClipPath};
use crate::computed::Computed;
use crate::number::parse_double;
use crate::validity::WIDE_KEYWORDS;

/// A point, x then y.
pub type Point = (f64, f64);

/// A piece of a path. A quadratic curve and an arc are cubic curves here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Line(Point, Point),
    Cubic([Point; 4]),
}

impl Segment {
    fn derivative(&self, t: f64) -> Point {
        match *self {
            Segment::Line(a, b) => (b.0 - a.0, b.1 - a.1),
            Segment::Cubic([a, b, c, d]) => {
                let u = 1.0 - t;
                let of = |a: f64, b: f64, c: f64, d: f64| 3.0 * (u * u * (b - a) + 2.0 * u * t * (c - b) + t * t * (d - c));
                (of(a.0, b.0, c.0, d.0), of(a.1, b.1, c.1, d.1))
            }
        }
    }

    fn point(&self, t: f64) -> Point {
        let u = 1.0 - t;
        match *self {
            Segment::Line(a, b) => (a.0 * u + b.0 * t, a.1 * u + b.1 * t),
            Segment::Cubic([a, b, c, d]) => {
                let of = |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                (of(a.0, b.0, c.0, d.0), of(a.1, b.1, c.1, d.1))
            }
        }
    }

    /// Its length from its start to `t` (Gauss-Legendre, five points in each of eight parts).
    fn length_to(&self, t: f64) -> f64 {
        if let Segment::Line(a, b) = *self {
            return (b.0 - a.0).hypot(b.1 - a.1) * t;
        }
        const POINTS: [(f64, f64); 5] = [
            (0.0, 0.568_888_888_888_889),
            (0.538_469_310_105_683, 0.478_628_670_499_366),
            (-0.538_469_310_105_683, 0.478_628_670_499_366),
            (0.906_179_845_938_664, 0.236_926_885_056_189),
            (-0.906_179_845_938_664, 0.236_926_885_056_189),
        ];
        let half = t / 16.0;
        (0..8)
            .flat_map(|part| POINTS.map(|(at, weight)| (half * (2.0 * part as f64 + 1.0 + at), weight)))
            .map(|(at, weight)| {
                let d = self.derivative(at);
                weight * d.0.hypot(d.1)
            })
            .sum::<f64>()
            * half
    }

    /// The point `length` along it (of `whole`) and the way it goes there, in radians.
    fn at_length(&self, length: f64, whole: f64) -> (Point, f64) {
        let t = match self {
            _ if whole <= 0.0 => 0.0,
            Segment::Line(..) => length / whole,
            Segment::Cubic(_) => {
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..40 {
                    let middle = 0.5 * (low + high);
                    if self.length_to(middle) < length { low = middle } else { high = middle }
                }
                0.5 * (low + high)
            }
        };
        let mut d = self.derivative(t);
        // (A control point on an end: the way it goes just beside it.)
        if d.0.hypot(d.1) < 1e-9 {
            d = self.derivative(if t < 0.5 { t + 1e-4 } else { t - 1e-4 });
        }
        (self.point(t), if d == (0.0, 0.0) { 0.0 } else { d.1.atan2(d.0) })
    }
}

/// A path as a box moves along it.
#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    /// A ray from a point, its angle from the x axis, and the length percentages are of.
    Ray { start: Point, angle: f64, length: f64 },
    /// Pieces one after the other, whether the last subpath is closed; its first point when it has no length.
    Path { start: Point, segments: Vec<Segment>, closed: bool },
}

impl Track {
    /// A path of one point.
    pub fn still(start: Point) -> Track {
        Track::Path { start, segments: Vec::new(), closed: false }
    }

    /// The point `distance` along it and the way it goes there, in radians: past the ends of an open path its ends,
    /// around a closed one, on a ray without end.
    pub fn at(&self, distance: Length) -> (Point, f64) {
        match self {
            Track::Ray { start, angle, length } => {
                let d = distance.points + distance.fraction * length;
                ((start.0 + d * angle.cos(), start.1 + d * angle.sin()), *angle)
            }
            Track::Path { start, segments, closed } => {
                let lengths: Vec<f64> = segments.iter().map(|s| s.length_to(1.0)).collect();
                let whole: f64 = lengths.iter().sum();
                if whole.is_nan() || whole <= 0.0 {
                    return (*start, 0.0);
                }
                let d = distance.points + distance.fraction * whole;
                // (The end of a closed path is its start, but for the way it goes: 100% stays its end.)
                let mut left = if *closed && !(0.0..=whole).contains(&d) { d.rem_euclid(whole) } else { d.clamp(0.0, whole) };
                let mut last = (*start, 0.0);
                for (segment, &length) in segments.iter().zip(&lengths).filter(|(_, l)| **l > 0.0) {
                    if left <= length {
                        return segment.at_length(left, length);
                    }
                    left -= length;
                    last = segment.at_length(length, length);
                }
                last
            }
        }
    }

    /// Its points one after the other, a curve as straight pieces.
    pub fn outline(&self) -> Vec<Point> {
        let Track::Path { start, segments, .. } = self else { return Vec::new() };
        let mut points = vec![*start];
        for segment in segments {
            match segment {
                Segment::Line(from, to) => points.extend([*from, *to]),
                Segment::Cubic(_) => points.extend((0..=16).map(|step| segment.point(step as f64 / 16.0))),
            }
        }
        points.dedup();
        points
    }

    /// Itself moved.
    fn moved(self, by: Point) -> Track {
        let at = |p: Point| (p.0 + by.0, p.1 + by.1);
        match self {
            Track::Ray { start, angle, length } => Track::Ray { start: at(start), angle, length },
            Track::Path { start, segments, closed } => Track::Path {
                start: at(start),
                segments: segments
                    .into_iter()
                    .map(|s| match s {
                        Segment::Line(a, b) => Segment::Line(at(a), at(b)),
                        Segment::Cubic(p) => Segment::Cubic(p.map(at)),
                    })
                    .collect(),
                closed,
            },
        }
    }

    /// SVG path data (SVG 1.1 §8.3) `scale` times its size; None when it is not valid from its first command on.
    pub fn of_data(data: &str, scale: f64) -> Option<Track> {
        let mut p = Data { b: data.as_bytes(), at: 0, scale };
        let (mut segments, mut closed) = (Vec::new(), false);
        let (mut now, mut first): (Point, Point) = ((0.0, 0.0), (0.0, 0.0));
        let mut start: Option<Point> = None;
        // The last curve's control point, which a smooth one mirrors: a cubic's, a quadratic's.
        let (mut cubic, mut quadratic): (Option<Point>, Option<Point>) = (None, None);
        let mut command = 0u8;
        loop {
            p.skip_spaces();
            let Some(&next) = p.b.get(p.at) else { break };
            if next.is_ascii_alphabetic() {
                command = next;
                p.at += 1;
            } else if matches!(command, 0 | b'z' | b'Z') {
                return None;
            } else {
                p.skip_comma();
            }
            if start.is_none() && !matches!(command, b'm' | b'M') {
                return None;
            }
            // (A path as long as this one is no way a box moves: its numbers would fill the page's record.)
            if segments.len() > MOST_SEGMENTS {
                return None;
            }
            let from = if command.is_ascii_lowercase() { now } else { (0.0, 0.0) };
            let (mut next_cubic, mut next_quadratic) = (None, None);
            match command.to_ascii_lowercase() {
                b'm' => {
                    now = p.point(from)?;
                    first = now;
                    closed = false;
                    start.get_or_insert(now);
                    // (More points after a move are lines.)
                    command = if command == b'm' { b'l' } else { b'L' };
                }
                b'z' => {
                    segments.push(Segment::Line(now, first));
                    now = first;
                    closed = true;
                }
                b'l' => {
                    let to = p.point(from)?;
                    segments.push(Segment::Line(now, to));
                    now = to;
                }
                b'h' => {
                    let to = (from.0 + p.length()?, now.1);
                    segments.push(Segment::Line(now, to));
                    now = to;
                }
                b'v' => {
                    let to = (now.0, from.1 + p.length()?);
                    segments.push(Segment::Line(now, to));
                    now = to;
                }
                c @ (b'c' | b's') => {
                    let one = if c == b'c' { p.point(from)? } else { mirrored(cubic, now) };
                    if c == b'c' {
                        p.skip_comma();
                    }
                    let two = p.point(from)?;
                    p.skip_comma();
                    let to = p.point(from)?;
                    segments.push(Segment::Cubic([now, one, two, to]));
                    next_cubic = Some(two);
                    now = to;
                }
                c @ (b'q' | b't') => {
                    let control = if c == b'q' { p.point(from)? } else { mirrored(quadratic, now) };
                    if c == b'q' {
                        p.skip_comma();
                    }
                    let to = p.point(from)?;
                    let third = |a: Point| (a.0 + (control.0 - a.0) * 2.0 / 3.0, a.1 + (control.1 - a.1) * 2.0 / 3.0);
                    segments.push(Segment::Cubic([now, third(now), third(to), to]));
                    next_quadratic = Some(control);
                    now = to;
                }
                b'a' => {
                    let rx = p.length()?;
                    p.skip_comma();
                    let ry = p.length()?;
                    p.skip_comma();
                    let turn = p.number()?;
                    p.skip_comma();
                    let large = p.flag()?;
                    p.skip_comma();
                    let sweep = p.flag()?;
                    p.skip_comma();
                    let to = p.point(from)?;
                    arc(&mut segments, now, (rx.abs(), ry.abs()), turn.to_radians(), large, sweep, to);
                    now = to;
                }
                _ => return None,
            }
            if !matches!(command.to_ascii_lowercase(), b'z') && closed && !segments.is_empty() && now != first {
                // (Drawn on after a close: another subpath, open, from the same point.)
                closed = false;
            }
            (cubic, quadratic) = (next_cubic, next_quadratic);
        }
        Some(Track::Path { start: start?, segments, closed })
    }

    fn encode(&self, out: &mut Vec<f64>) {
        match self {
            Track::Ray { start, angle, length } => out.extend([0.0, start.0, start.1, *angle, *length]),
            Track::Path { start, segments, closed } => {
                out.extend([1.0, start.0, start.1, f64::from(u8::from(*closed)), segments.len() as f64]);
                for s in segments {
                    match s {
                        Segment::Line(a, b) => out.extend([0.0, a.0, a.1, b.0, b.1]),
                        Segment::Cubic(p) => {
                            out.push(1.0);
                            out.extend(p.iter().flat_map(|p| [p.0, p.1]));
                        }
                    }
                }
            }
        }
    }

    fn decode<'a>(take: &mut dyn FnMut(usize) -> Option<&'a [f64]>) -> Option<Track> {
        if take(1)?[0] == 0.0 {
            let v = take(4)?;
            return Some(Track::Ray { start: (v[0], v[1]), angle: v[2], length: v[3] });
        }
        let v = take(4)?;
        let (start, closed, count) = ((v[0], v[1]), v[2] != 0.0, v[3] as usize);
        let mut segments = Vec::new();
        for _ in 0..count {
            segments.push(if take(1)?[0] == 0.0 {
                let v = take(4)?;
                Segment::Line((v[0], v[1]), (v[2], v[3]))
            } else {
                let v = take(8)?;
                Segment::Cubic(std::array::from_fn(|i| (v[2 * i], v[2 * i + 1])))
            });
        }
        Some(Track::Path { start, segments, closed })
    }
}

/// The most segments of a path a box moves along.
const MOST_SEGMENTS: usize = 4000;

/// The numbers an element's transformation takes in its record at most, its path with it.
pub const MOST_NUMBERS: i32 = 1 << 16;

fn mirrored(control: Option<Point>, about: Point) -> Point {
    control.map_or(about, |c| (2.0 * about.0 - c.0, 2.0 * about.1 - c.1))
}

/// Path data as it is read.
struct Data<'a> {
    b: &'a [u8],
    at: usize,
    scale: f64,
}

impl Data<'_> {
    fn skip_spaces(&mut self) {
        while self.b.get(self.at).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)) {
            self.at += 1;
        }
    }

    fn skip_comma(&mut self) {
        self.skip_spaces();
        if self.b.get(self.at) == Some(&b',') {
            self.at += 1;
            self.skip_spaces();
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_spaces();
        let from = self.at;
        let mut i = from + usize::from(matches!(self.b.get(from), Some(b'+' | b'-')));
        let digits = |i: &mut usize| {
            let start = *i;
            while self.b.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
            *i > start
        };
        let whole = digits(&mut i);
        let mut fraction = false;
        if self.b.get(i) == Some(&b'.') {
            i += 1;
            fraction = digits(&mut i);
        }
        if !whole && !fraction {
            return None;
        }
        if matches!(self.b.get(i), Some(b'e' | b'E')) {
            let mut e = i + 1;
            e += usize::from(matches!(self.b.get(e), Some(b'+' | b'-')));
            if digits(&mut e) {
                i = e;
            }
        }
        self.at = i;
        parse_double(std::str::from_utf8(&self.b[from..i]).ok()?.trim_start_matches('+')).filter(|v| v.is_finite())
    }

    fn length(&mut self) -> Option<f64> {
        Some(self.number()? * self.scale)
    }

    fn point(&mut self, from: Point) -> Option<Point> {
        let x = self.length()?;
        self.skip_comma();
        Some((from.0 + x, from.1 + self.length()?))
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip_spaces();
        let flag = match self.b.get(self.at)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(flag)
    }
}

/// An elliptical arc as cubic curves of a quarter turn at most (SVG 1.1 §F.6).
fn arc(out: &mut Vec<Segment>, from: Point, (mut rx, mut ry): Point, turn: f64, large: bool, sweep: bool, to: Point) {
    if from == to {
        return;
    }
    if rx == 0.0 || ry == 0.0 {
        out.push(Segment::Line(from, to));
        return;
    }
    let (sin, cos) = turn.sin_cos();
    let half = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * half.0 + sin * half.1, cos * half.1 - sin * half.0);
    // Radii too small to reach are scaled up.
    let reach = (x / rx).powi(2) + (y / ry).powi(2);
    if reach > 1.0 {
        (rx, ry) = (rx * reach.sqrt(), ry * reach.sqrt());
    }
    let below = (rx * y).powi(2) + (ry * x).powi(2);
    let mut k = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let centre = (cos * cx - sin * cy + (from.0 + to.0) / 2.0, sin * cx + cos * cy + (from.1 + to.1) / 2.0);
    let start = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut angle = ((-y - cy) / ry).atan2((-x - cx) / rx) - start;
    if sweep && angle < 0.0 {
        angle += std::f64::consts::TAU;
    } else if !sweep && angle > 0.0 {
        angle -= std::f64::consts::TAU;
    }
    let parts = (angle.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let step = angle / parts;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let on = |x: f64, y: f64| (centre.0 + cos * rx * x - sin * ry * y, centre.1 + sin * rx * x + cos * ry * y);
    let mut previous = from;
    for part in 0..parts as usize {
        let (a, b) = (start + step * part as f64, start + step * (part + 1) as f64);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let end = if part + 1 == parts as usize { to } else { on(cb, sb) };
        out.push(Segment::Cubic([previous, on(ca - handle * sa, sa + handle * ca), on(cb + handle * sb, sb - handle * cb), end]));
        previous = end;
    }
}

/// How far a ray's percentages go (CSS Motion Path 1 §2.1.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RaySize {
    ClosestSide,
    ClosestCorner,
    FarthestSide,
    FarthestCorner,
    Sides,
}

const RAY_SIZES: [RaySize; 5] = [RaySize::ClosestSide, RaySize::ClosestCorner, RaySize::FarthestSide, RaySize::FarthestCorner, RaySize::Sides];

/// What an offset path of the containing block's box is.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// ray(): its angle from up, clockwise, in radians, its size, whether the box stays inside, where it starts when it
    /// says so.
    Ray { angle: f64, size: RaySize, contain: bool, at: Option<(Length, Length)> },
    /// A basic shape, and whether it says where its centre is (a circle or an ellipse without: `offset-position`).
    Basic { path: ClipPath, centred: bool },
    /// The coordinate box's own edges, its corners rounded.
    Edges,
}

/// A coordinate box of the containing block's: `border-box`, `padding-box`, `content-box`.
pub const BORDER_BOX: u8 = 0;
pub const PADDING_BOX: u8 = 1;
pub const CONTENT_BOX: u8 = 2;

/// `offset-position`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Start {
    /// The middle of the containing block.
    #[default]
    Normal,
    /// Where the box is laid out.
    Auto,
    At(Length, Length),
}

/// `offset-path` other than none.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Own(Track),
    Contained { shape: Shape, coord_box: u8 },
}

/// The offset properties as computed (`computed::ComputedMotion::offset`).
#[derive(Clone, Debug, PartialEq)]
pub struct ComputedOffset {
    pub path: Option<Route>,
    pub distance: Length,
    pub position: Start,
    /// Whether the box turns with the path, and the angle it is turned by (with it or alone), in radians.
    pub rotate: (bool, f64),
    /// None: auto, `transform-origin`.
    pub anchor: Option<(Length, Length)>,
}

impl Default for ComputedOffset {
    fn default() -> ComputedOffset {
        ComputedOffset { path: None, distance: Length::ZERO, position: Start::Normal, rotate: (true, 0.0), anchor: None }
    }
}

impl ComputedOffset {
    /// One longhand taken from another's values.
    fn copy(&mut self, from: &ComputedOffset, property: &str) -> bool {
        match property {
            "offset-path" => self.path = from.path.clone(),
            "offset-distance" => self.distance = from.distance,
            "offset-position" => self.position = from.position,
            "offset-rotate" => self.rotate = from.rotate,
            "offset-anchor" => self.anchor = from.anchor,
            _ => return false,
        }
        true
    }

    /// The offset transformation; None without a path.
    pub fn offset(&self) -> Option<Offset> {
        let (track, contained) = match self.path.as_ref()? {
            Route::Own(track) => (Some(track.clone()), None),
            Route::Contained { shape, coord_box } => (None, Some(Contained { shape: shape.clone(), coord_box: *coord_box, position: self.position })),
        };
        Some(Offset { track, contained, distance: self.distance, rotate: self.rotate, anchor: self.anchor })
    }
}

/// A path of the containing block's box, before that box is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Contained {
    pub shape: Shape,
    pub coord_box: u8,
    pub position: Start,
}

/// The containing block as laid out, and the box in it, both of their border boxes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Containing {
    pub width: f64,
    pub height: f64,
    /// Left, top, right, bottom.
    pub border: [f64; 4],
    pub padding: [f64; 4],
    /// Its corners' radii x then y, from the top left clockwise.
    pub radii: [f64; 8],
    /// The box's place from its top left corner, and its size.
    pub at: Point,
    pub size: Point,
}

/// A box's place along its offset path (CSS Motion Path 1 §3): a part of its transformation.
#[derive(Clone, Debug)]
pub struct Offset {
    /// The path from the box's own corner: from the start one of its own, once placed one of its containing block's.
    pub track: Option<Track>,
    pub contained: Option<Contained>,
    pub distance: Length,
    pub rotate: (bool, f64),
    pub anchor: Option<(Length, Length)>,
}

/// (As declared: where a path of the containing block's was last placed is no difference.)
impl PartialEq for Offset {
    fn eq(&self, o: &Offset) -> bool {
        self.same_path(o) && self.distance == o.distance && self.rotate == o.rotate && self.anchor == o.anchor
    }
}

impl Offset {
    fn same_path(&self, o: &Offset) -> bool {
        self.contained == o.contained && (self.contained.is_some() || self.track == o.track)
    }

    /// What it draws, inside `transform-origin`'s translations: the anchor taken to the path's point, the box turned
    /// about it. Nothing moved before its path is placed.
    pub fn matrix(&self, origin: (Length, Length)) -> CssTransform {
        let Some(track) = &self.track else { return super::transform::IDENTITY };
        let ((x, y), way) = track.at(self.distance);
        let (sin, cos) = (if self.rotate.0 { way + self.rotate.1 } else { self.rotate.1 }).sin_cos();
        let from = |l: Length, p: f64| Length { points: p - l.points, fraction: -l.fraction };
        let less = |a: Length, b: Length| Length { points: a.points - b.points, fraction: a.fraction - b.fraction };
        let anchor = self.anchor.unwrap_or(origin);
        super::transform::translate(from(origin.0, x), from(origin.1, y))
            .then(&CssTransform { a: cos, b: sin, c: -sin, d: cos, ..super::transform::IDENTITY })
            .then(&super::transform::translate(less(origin.0, anchor.0), less(origin.1, anchor.1)))
    }

    /// Between itself and `to` at `p`: along one path, its distance, angle and anchor; from one path to another, the
    /// nearer end's.
    pub fn blend(&self, to: &Offset, p: f64) -> Offset {
        if !self.same_path(to) || self.rotate.0 != to.rotate.0 || self.anchor.is_some() != to.anchor.is_some() {
            return if p < 0.5 { self.clone() } else { to.clone() };
        }
        let l = |a: f64, b: f64| a + (b - a) * p;
        let length = |a: Length, b: Length| Length { points: l(a.points, b.points), fraction: l(a.fraction, b.fraction) };
        Offset {
            distance: length(self.distance, to.distance),
            rotate: (to.rotate.0, l(self.rotate.1, to.rotate.1)),
            anchor: self.anchor.zip(to.anchor).map(|(a, b)| (length(a.0, b.0), length(a.1, b.1))),
            track: self.track.clone().or_else(|| to.track.clone()),
            contained: to.contained.clone(),
        }
    }

    /// Its path of the containing block's box, now that it is laid out, from the box's own corner.
    pub fn place(&mut self, block: &Containing) {
        let Some(contained) = &self.contained else { return };
        self.track = Some(contained.track(block));
    }

    pub(super) fn encode(&self, out: &mut Vec<f64>) {
        let length = |l: Length| [l.points, l.fraction];
        out.extend(length(self.distance));
        out.extend([f64::from(u8::from(self.rotate.0)), self.rotate.1]);
        match self.anchor {
            Some((x, y)) => {
                out.push(1.0);
                out.extend(length(x).into_iter().chain(length(y)));
            }
            None => out.push(0.0),
        }
        let Some(contained) = &self.contained else {
            out.push(0.0);
            match &self.track {
                Some(track) => track.encode(out),
                None => Track::still((0.0, 0.0)).encode(out),
            }
            return;
        };
        out.extend([1.0, f64::from(contained.coord_box)]);
        match contained.position {
            Start::Normal => out.push(0.0),
            Start::Auto => out.push(1.0),
            Start::At(x, y) => {
                out.push(2.0);
                out.extend(length(x).into_iter().chain(length(y)));
            }
        }
        match &contained.shape {
            Shape::Edges => out.push(0.0),
            Shape::Ray { angle, size, contain, at } => {
                let size = RAY_SIZES.iter().position(|s| s == size).unwrap_or(0);
                out.extend([1.0, *angle, size as f64, f64::from(u8::from(*contain)), f64::from(u8::from(at.is_some()))]);
                if let Some((x, y)) = at {
                    out.extend(length(*x).into_iter().chain(length(*y)));
                }
            }
            Shape::Basic { path, centred } => {
                out.extend([2.0, f64::from(u8::from(*centred)), f64::from(path.kind), path.values.len() as f64]);
                out.extend(path.values.iter().flat_map(|l| [l.px, l.percent]));
                let words = path.path.as_deref().unwrap_or("");
                out.push(words.len() as f64);
                out.extend(words.bytes().map(f64::from));
            }
        }
    }

    pub(super) fn decode<'a>(take: &mut dyn FnMut(usize) -> Option<&'a [f64]>) -> Option<Offset> {
        let pair = |v: &[f64]| (Length { points: v[0], fraction: v[1] }, Length { points: v[2], fraction: v[3] });
        let v = take(4)?;
        let (distance, rotate) = (Length { points: v[0], fraction: v[1] }, (v[2] != 0.0, v[3]));
        let anchor = if take(1)?[0] != 0.0 { Some(pair(take(4)?)) } else { None };
        if take(1)?[0] == 0.0 {
            return Some(Offset { track: Some(Track::decode(take)?), contained: None, distance, rotate, anchor });
        }
        let coord_box = take(1)?[0] as u8;
        let position = match take(1)?[0] as u8 {
            0 => Start::Normal,
            1 => Start::Auto,
            _ => {
                let (x, y) = pair(take(4)?);
                Start::At(x, y)
            }
        };
        let shape = match take(1)?[0] as u8 {
            0 => Shape::Edges,
            1 => {
                let v = take(4)?;
                let (angle, size, contain) = (v[0], *RAY_SIZES.get(v[1] as usize)?, v[2] != 0.0);
                Shape::Ray { angle, size, contain, at: if v[3] != 0.0 { Some(pair(take(4)?)) } else { None } }
            }
            _ => {
                let v = take(3)?;
                let (centred, kind) = (v[0] != 0.0, v[1] as u8);
                let values = take(2 * v[2] as usize)?.chunks_exact(2).map(|l| ClipLength::new(l[0], l[1])).collect();
                let count = take(1)?[0] as usize;
                let words = String::from_utf8(take(count)?.iter().map(|&b| b as u8).collect()).ok()?;
                Shape::Basic { path: ClipPath { kind, even_odd: false, values, path: (!words.is_empty()).then_some(words) }, centred }
            }
        };
        Some(Offset { track: None, contained: Some(Contained { shape, coord_box, position }), distance, rotate, anchor })
    }
}

impl Contained {
    fn track(&self, block: &Containing) -> Track {
        let mut edges = [0.0; 4];
        for (i, e) in edges.iter_mut().enumerate() {
            *e = if self.coord_box >= PADDING_BOX { block.border[i] } else { 0.0 } + if self.coord_box == CONTENT_BOX { block.padding[i] } else { 0.0 };
        }
        let [left, top, right, bottom] = edges;
        let (w, h) = ((block.width - left - right).max(0.0), (block.height - top - bottom).max(0.0));
        // Where the box is in the coordinate box.
        let own = (block.at.0 - left, block.at.1 - top);
        let at = |(x, y): (Length, Length)| (x.points + x.fraction * w, y.points + y.fraction * h);
        let start = match self.position {
            Start::Normal => (w / 2.0, h / 2.0),
            Start::Auto => own,
            Start::At(x, y) => at((x, y)),
        };
        let track = match &self.shape {
            Shape::Ray { angle, size, contain, at: from } => {
                let start = from.map_or(start, at);
                let mut length = ray_length(*size, start, *angle, w, h);
                if *contain {
                    length = (length - block.size.0.max(block.size.1) / 2.0).max(0.0);
                }
                Track::Ray { start, angle: angle - std::f64::consts::FRAC_PI_2, length }
            }
            Shape::Basic { path, centred } => {
                let placed;
                let path = if *centred {
                    path
                } else {
                    placed = path.centred_at(start);
                    &placed
                };
                path.outline(w, h).and_then(|d| Track::of_data(&d, 1.0)).unwrap_or_else(|| Track::still(start))
            }
            Shape::Edges => {
                // The padding and the content box's corners are the border box's, less what lies between.
                let mut radii = block.radii;
                for (corner, (x, y)) in [(left, top), (right, top), (right, bottom), (left, bottom)].into_iter().enumerate() {
                    radii[2 * corner] = (radii[2 * corner] - x).max(0.0);
                    radii[2 * corner + 1] = (radii[2 * corner + 1] - y).max(0.0);
                }
                let mut values = vec![ClipLength::default(); 4];
                values.extend(radii.map(|r| ClipLength::new(r, 0.0)));
                let path = ClipPath { kind: crate::clip_path::INSET, even_odd: false, values, path: None };
                path.outline(w, h).and_then(|d| Track::of_data(&d, 1.0)).unwrap_or_else(|| Track::still((0.0, 0.0)))
            }
        };
        track.moved((-own.0, -own.1))
    }
}

/// The length a ray's percentages are of, from `start` in a box of `w` × `h`.
fn ray_length(size: RaySize, start: Point, angle: f64, w: f64, h: f64) -> f64 {
    let sides = [start.0.abs(), (start.0 - w).abs(), start.1.abs(), (start.1 - h).abs()];
    let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|c| (start.0 - c.0).hypot(start.1 - c.1));
    let least = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
    let most = |v: [f64; 4]| v.into_iter().fold(0.0, f64::max);
    match size {
        RaySize::ClosestSide => least(sides),
        RaySize::ClosestCorner => least(corners),
        RaySize::FarthestSide => most(sides),
        RaySize::FarthestCorner => most(corners),
        RaySize::Sides => {
            // Where it meets the box's edge; nothing from outside.
            if start.0 < 0.0 || start.0 > w || start.1 < 0.0 || start.1 > h {
                return 0.0;
            }
            let (sin, cos) = angle.sin_cos();
            let down = if cos >= 0.0 { start.1 } else { h - start.1 };
            let along = if sin >= 0.0 { w - start.0 } else { start.0 };
            let (sin, cos) = (sin.abs(), cos.abs());
            let by_width = if sin > f64::EPSILON { along / sin } else { f64::INFINITY };
            let by_height = if cos > f64::EPSILON { down / cos } else { f64::INFINITY };
            by_width.min(by_height)
        }
    }
}

/// A coordinate box; the SVG ones are for a CSS box the ones Transforms 1 §Reference box gives them.
fn coord_box(word: &str) -> Option<u8> {
    match word {
        "border-box" | "stroke-box" | "view-box" => Some(BORDER_BOX),
        "padding-box" => Some(PADDING_BOX),
        "content-box" | "fill-box" => Some(CONTENT_BOX),
        _ => None,
    }
}

/// A `<position>` (CSS Values 4 §9.1), its units resolved.
pub fn position(value: &str) -> Option<(Length, Length)> {
    let of = |l: ClipLength| Length { points: l.px, fraction: l.percent / 100.0 };
    let words = crate::values::length_parts(value);
    if words.is_empty() {
        return None;
    }
    crate::clip_path::position(&words).map(|(x, y)| (of(x), of(y)))
}

/// `offset-path` (lower case, its units resolved) and as written (`cased`: a path's data, an element's name), in an
/// element's zoom; `target` gives the path of the element a `url()` names. None when it is not valid, Some(None) for none.
pub fn offset_path(value: &str, cased: &str, zoom: f64, target: &mut dyn FnMut(&str) -> Track) -> Option<Option<Route>> {
    if value == "none" {
        return Some(None);
    }
    let words = crate::values::length_parts(value);
    let as_written = crate::values::length_parts(cased);
    let (mut shape, mut coords) = (None, None);
    for (i, word) in words.iter().enumerate() {
        if let Some(b) = coord_box(word).filter(|_| coords.is_none()) {
            coords = Some(b);
            continue;
        }
        if shape.is_some() || !word.ends_with(')') {
            return None;
        }
        shape = Some((*word, *as_written.get(i)?));
    }
    let Some((word, written)) = shape else {
        return coords.map(|coord_box| Some(Route::Contained { shape: Shape::Edges, coord_box }));
    };
    let (name, inside) = word.split_once('(')?;
    let inside = inside.strip_suffix(')')?.trim();
    let shape = match name {
        "url" => {
            let written = written[written.find('(')? + 1..written.len() - 1].trim().trim_matches(['"', '\'']);
            return Some(Some(Route::Own(target(written))));
        }
        "path" => {
            let path = ClipPath::parse(word, Some(written))?;
            return Some(Some(Route::Own(Track::of_data(path.path.as_deref()?, zoom)?)));
        }
        "ray" => ray(inside)?,
        _ => {
            // (Its fill rule is nothing to a path.)
            let path = ClipPath { even_odd: false, ..ClipPath::parse(word, Some(written))? };
            let round = matches!(path.kind, crate::clip_path::CIRCLE | crate::clip_path::ELLIPSE);
            Shape::Basic { path, centred: !round || crate::values::length_parts(inside).contains(&"at") }
        }
    };
    Some(Some(Route::Contained { shape, coord_box: coords.unwrap_or(BORDER_BOX) }))
}

/// ray(<angle> && <ray-size>? && contain? && [at <position>]?)
fn ray(inside: &str) -> Option<Shape> {
    let words = crate::values::length_parts(inside);
    let (mut turn, mut size, mut contain, mut at) = (None, None, false, None);
    let mut i = 0;
    while i < words.len() {
        let word = words[i];
        i += 1;
        if let Some(s) = ["closest-side", "closest-corner", "farthest-side", "farthest-corner", "sides"].iter().position(|w| *w == word) {
            if size.replace(RAY_SIZES[s]).is_some() {
                return None;
            }
        } else if word == "contain" {
            if std::mem::replace(&mut contain, true) {
                return None;
            }
        } else if word == "at" && at.is_none() {
            let more = words[i..].iter().take(4).take_while(|w| is_position_word(w)).count();
            at = Some(position(&words[i..i + more].join(" "))?);
            i += more;
        } else if turn.replace(offset_angle(word)?).is_some() {
            return None;
        }
    }
    Some(Shape::Ray { angle: turn?, size: size.unwrap_or(RaySize::ClosestSide), contain, at })
}

fn is_position_word(word: &str) -> bool {
    matches!(word, "left" | "right" | "top" | "bottom" | "center") || compiled_length(word).is_some()
}

/// An angle, a calc() of angles too.
fn offset_angle(word: &str) -> Option<f64> {
    angle(word).or_else(|| angle(&crate::values::resolve_math(word)))
}

/// `offset-rotate`: [auto | reverse] || <angle>.
pub fn offset_rotate(value: &str) -> Option<(bool, f64)> {
    let (mut auto, mut turn) = (None, None);
    for word in crate::values::length_parts(value) {
        match word {
            "auto" | "reverse" if auto.is_none() => auto = Some(if word == "reverse" { std::f64::consts::PI } else { 0.0 }),
            _ if turn.is_none() => turn = Some(offset_angle(word)?),
            _ => return None,
        }
    }
    match (auto, turn) {
        (None, None) => None,
        (auto, turn) => Some((auto.is_some(), auto.unwrap_or(0.0) + turn.unwrap_or(0.0))),
    }
}

/// The `offset` shorthand's longhands, in order: position, path, distance, rotate, anchor (None: its initial value).
pub fn shorthand(value: &str) -> Option<[Option<String>; 5]> {
    let mut halves = crate::motion::top_level(value, '/').into_iter();
    let (main, anchor) = (halves.next()?.trim(), halves.next().map(|a| a.trim().to_string()));
    if halves.next().is_some() || value.trim_end().ends_with('/') {
        return None;
    }
    let words = crate::values::length_parts(main);
    let lower = |w: &str| w.to_ascii_lowercase();
    // (A length's own function is part of the position.)
    let is_path = |w: &str| {
        let w = lower(w);
        w == "none" || coord_box(&w).is_some() || (w.ends_with(')') && !["calc(", "min(", "max(", "clamp("].iter().any(|f| w.starts_with(f)))
    };
    let path_from = words.iter().position(|w| is_path(w)).unwrap_or(words.len());
    let path_to = path_from + words[path_from..].iter().take_while(|w| is_path(w)).count();
    let joined = |w: &[&str]| (!w.is_empty()).then(|| w.join(" "));
    let (mut distance, mut rotate) = (None, Vec::new());
    for &word in &words[path_to..] {
        let w = lower(word);
        if w == "auto" || w == "reverse" || offset_angle(&w).is_some_and(|_| w != "0") {
            rotate.push(word);
        } else if distance.replace(word.to_string()).is_some() {
            return None;
        }
    }
    if words.is_empty() || rotate.len() > 2 {
        return None;
    }
    Some([joined(&words[..path_from]), joined(&words[path_from..path_to]), distance, joined(&rotate), anchor])
}

/// `offset`'s longhands, in the order `shorthand` gives them.
const LONGHANDS: [&str; 5] = ["offset-position", "offset-path", "offset-distance", "offset-rotate", "offset-anchor"];

impl super::Compilation {
    /// A declaration of `offset` or of one of its longhands (lower case, and as written), applied to the computed values.
    pub(super) fn apply_offset(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, cased: &str) {
        let wide = WIDE_KEYWORDS.contains(&value);
        let source = if value == "inherit" { parent.motion.as_ref().and_then(|m| m.offset.as_deref()).cloned() } else { None }.unwrap_or_default();
        let mut offset = c.motion.as_ref().and_then(|m| m.offset.as_deref()).cloned().unwrap_or_default();
        let valid = if property != "offset" {
            if wide { offset.copy(&source, property) } else { self.offset_longhand(&mut offset, c, property, value, cased) }
        } else if wide {
            LONGHANDS.iter().all(|p| offset.copy(&source, p))
        } else {
            shorthand(cased).is_some_and(|parts| {
                LONGHANDS.iter().zip(parts).all(|(p, part)| match part {
                    Some(part) => self.offset_longhand(&mut offset, c, p, &lower_invariant(&part), &part),
                    None => offset.copy(&source, p),
                })
            })
        };
        if !valid {
            self.invalid(property, value);
            return;
        }
        let offset = (offset != ComputedOffset::default()).then(|| Box::new(offset));
        c.with_motion(|m| m.offset = offset);
    }

    fn offset_longhand(&mut self, o: &mut ComputedOffset, c: &Computed, property: &str, value: &str, cased: &str) -> bool {
        // (A path's numbers have no unit, an element's name is not one.)
        let resolved = if value.contains("path(") || value.contains("url(") { value.to_string() } else { self.units(value, c) };
        match property {
            "offset-path" => {
                let zoom = f64::from(c.zoom);
                match offset_path(&resolved, cased, zoom, &mut |address| self.outline_of(address, zoom)) {
                    Some(path) => o.path = path,
                    None => return false,
                }
            }
            "offset-distance" => match compiled_length(&resolved) {
                Some(distance) => o.distance = distance,
                None => return false,
            },
            "offset-position" => {
                o.position = match value {
                    "normal" => Start::Normal,
                    "auto" => Start::Auto,
                    _ => match position(&resolved) {
                        Some((x, y)) => Start::At(x, y),
                        None => return false,
                    },
                }
            }
            "offset-rotate" => match offset_rotate(value) {
                Some(rotate) => o.rotate = rotate,
                None => return false,
            },
            "offset-anchor" if value == "auto" => o.anchor = None,
            "offset-anchor" => match position(&resolved) {
                Some(anchor) => o.anchor = Some(anchor),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    /// The outline of the SVG shape a `url()` names, a point where there is none (`m 0 0`: CSS Motion Path 1 §2.1).
    fn outline_of(&mut self, address: &str, zoom: f64) -> Track {
        let found = address.strip_prefix('#').and_then(|id| self.element_by_id(id));
        found.and_then(|e| Track::of_data(&shape_data(&self.dom[e])?, zoom)).unwrap_or_else(|| Track::still((0.0, 0.0)))
    }
}

/// An SVG shape as path data, from the point and the way round SVG 2 §10 gives it; None for another element.
fn shape_data(e: &crate::html::Element) -> Option<String> {
    let of = |name: &str| e.attr(name).and_then(|v| parse_double(v.trim().trim_end_matches("px")));
    let or_0 = |name: &str| of(name).unwrap_or(0.0);
    let oval = |rx: f64, ry: f64| {
        let shape = ClipPath { kind: crate::clip_path::ELLIPSE, even_odd: false, values: [rx, ry, or_0("cx"), or_0("cy")].map(|v| ClipLength::new(v, 0.0)).to_vec(), path: None };
        shape.outline(0.0, 0.0)
    };
    match e.tag.rsplit('}').next()? {
        "path" => e.attr("d").map(str::to_string),
        "line" => Some(format!("M{},{}L{},{}", or_0("x1"), or_0("y1"), or_0("x2"), or_0("y2"))),
        "polyline" => Some(format!("M{}", e.attr("points")?)),
        "polygon" => Some(format!("M{}Z", e.attr("points")?)),
        "circle" => oval(or_0("r"), or_0("r")),
        "ellipse" => oval(of("rx").or(of("ry"))?, of("ry").or(of("rx"))?),
        "rect" => {
            let (x, y, w, h) = (or_0("x"), or_0("y"), or_0("width"), or_0("height"));
            let (rx, ry) = (of("rx").or(of("ry")).unwrap_or(0.0).clamp(0.0, w / 2.0), of("ry").or(of("rx")).unwrap_or(0.0).clamp(0.0, h / 2.0));
            let mut values = vec![ClipLength::new(y, 0.0), ClipLength::new(-x - w, 100.0), ClipLength::new(-y - h, 100.0), ClipLength::new(x, 0.0)];
            values.extend([rx, ry].repeat(4).into_iter().map(|r| ClipLength::new(r, 0.0)));
            ClipPath { kind: crate::clip_path::INSET, even_odd: false, values, path: None }.outline(0.0, 0.0)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (Point, f64), x: f64, y: f64, degrees: f64) -> bool {
        (a.0.0 - x).abs() < 0.02 && (a.0.1 - y).abs() < 0.02 && (a.1.to_degrees() - degrees).abs() < 0.05
    }

    const fn percent(p: f64) -> Length {
        Length { points: 0.0, fraction: p / 100.0 }
    }

    fn contained(value: &str, position: Start, block: &Containing) -> Track {
        let Some(Some(Route::Contained { shape, coord_box })) = offset_path(value, value, 1.0, &mut |_| unreachable!()) else {
            panic!("{value} is not of the containing block")
        };
        Contained { shape, coord_box, position }.track(block)
    }

    #[test]
    fn a_path_is_followed_by_its_length() {
        let square = Track::of_data("m 10 20 h 100 v 50 H 10 z", 1.0).unwrap();
        assert!(close(square.at(percent(0.0)), 10.0, 20.0, 0.0));
        assert!(close(square.at(Length { points: 120.0, fraction: 0.0 }), 110.0, 40.0, 90.0));
        // Around a closed path, both ways; an open one stops at its ends.
        assert!(close(square.at(percent(150.0)), 110.0, 70.0, 90.0));
        assert!(close(square.at(Length { points: -10.0, fraction: 0.0 }), 10.0, 30.0, -90.0));
        let line = Track::of_data("M0,0L30 40", 2.0).unwrap();
        assert!(close(line.at(percent(50.0)), 30.0, 40.0, 53.13));
        assert!(close(line.at(percent(250.0)), 60.0, 80.0, 53.13));
        assert_eq!(Track::of_data("M 5 6", 1.0).unwrap().at(percent(50.0)), ((5.0, 6.0), 0.0));
        assert!(Track::of_data("L 5 6", 1.0).is_none() && Track::of_data("", 1.0).is_none() && Track::of_data("M 1 1 L 5", 1.0).is_none());
    }

    #[test]
    fn arcs_and_curves_are_followed_by_their_length() {
        // Half a circle of radius 50, its flags without spaces.
        let half = Track::of_data("M0 0a50 50 0 01100 0", 1.0).unwrap();
        assert!(close(half.at(percent(50.0)), 50.0, -50.0, 0.0), "{:?}", half.at(percent(50.0)));
        assert!(close(half.at(Length { points: 50.0 * std::f64::consts::FRAC_PI_4, fraction: 0.0 }), 14.645, -35.355, -45.0));
        // A straight cubic with its control points on its ends, a quadratic and its mirror.
        let straight = Track::of_data("M0 0C0 0 100 0 100 0", 1.0).unwrap();
        assert!(close(straight.at(percent(25.0)), 25.0, 0.0, 0.0) && close(straight.at(percent(0.0)), 0.0, 0.0, 0.0));
        let waves = Track::of_data("M0 0Q50 50 100 0T200 0", 1.0).unwrap();
        assert!(close(waves.at(percent(25.0)), 50.0, 25.0, 0.0) && close(waves.at(percent(75.0)), 150.0, -25.0, 0.0));
    }

    #[test]
    fn a_ray_goes_as_far_as_its_size_says() {
        let block = Containing { width: 400.0, height: 200.0, at: (100.0, 50.0), size: (40.0, 20.0), ..Default::default() };
        // From the middle, up is 0deg; the box's own corner is at (100, 50).
        assert!(close(contained("ray(0deg)", Start::Normal, &block).at(percent(100.0)), 100.0, -50.0, -90.0));
        assert!(close(contained("ray(90deg farthest-side)", Start::Normal, &block).at(percent(50.0)), 200.0, 50.0, 0.0));
        assert!(close(contained("ray(90deg sides contain)", Start::Auto, &block).at(percent(100.0)), 280.0, 0.0, 0.0));
        assert!(close(contained("ray(at 10px 100% 180deg closest-side)", Start::Auto, &block).at(Length { points: 5.0, fraction: 0.0 }), -90.0, 155.0, 90.0));
        assert!(offset_path("ray(contain)", "ray(contain)", 1.0, &mut |_| unreachable!()).is_none());
    }

    #[test]
    fn a_shape_is_of_the_containing_block_s_box() {
        let block = Containing {
            width: 220.0,
            height: 120.0,
            border: [10.0; 4],
            radii: [30.0, 30.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        // A circle starts on its right and turns clockwise, about offset-position unless it says where.
        assert!(close(contained("circle(20px at 30px 40px)", Start::Auto, &block).at(percent(25.0)), 30.0, 60.0, 180.0));
        let at = Start::At(Length { points: 50.0, fraction: 0.0 }, percent(50.0));
        assert!(close(contained("circle(20px)", at, &block).at(percent(0.0)), 70.0, 60.0, 90.0));
        // A box from the end of its first corner, the padding box's rounded by the radius less the border.
        assert!(close(contained("padding-box", Start::Normal, &block).at(percent(0.0)), 30.0, 10.0, 0.0));
        assert!(close(contained("inset(10%) padding-box", Start::Normal, &block).at(Length { points: 170.0, fraction: 0.0 }), 190.0, 30.0, 90.0));
        assert!(close(contained("polygon(0 0, 100% 0, 100% 100%)", Start::Normal, &block).at(percent(0.0)), 0.0, 0.0, 0.0));
    }

    #[test]
    fn an_offset_moves_its_anchor_to_the_path_and_turns_about_it() {
        let half = percent(50.0);
        let offset = Offset {
            track: Track::of_data("M100 0V100", 1.0),
            contained: None,
            distance: half,
            rotate: offset_rotate("reverse 90deg").unwrap(),
            anchor: Some((Length::ZERO, Length::ZERO)),
        };
        // (90° the way of the path, 180° for reverse, 90° more: none.)
        let m = offset.matrix((half, half));
        assert!((m.a - 1.0).abs() < 1e-9 && m.b.abs() < 1e-9);
        // About the origin, the middle: x' = x + e + ew w + w / 2 - w / 2.
        assert!((m.e - 100.0).abs() < 1e-9 && (m.f - 50.0).abs() < 1e-9 && m.ew.abs() < 1e-9);
        let there = Offset { distance: Length::ZERO, rotate: (true, 0.0), ..offset.clone() };
        assert_eq!(there.blend(&offset, 0.5).distance, percent(25.0));
    }

    #[test]
    fn an_offset_reads_back_from_its_numbers() {
        for value in ["ray(45deg sides contain at 10px 20%) content-box", "circle(20% at left)", "shape(from 0px 0px, line to 10px 10%)", "border-box", "path('M0 0C1 2 3 4 5 6z')"] {
            let path = offset_path(value, value, 1.0, &mut |_| unreachable!()).unwrap();
            assert!(path.is_some(), "{value}");
            let offset = ComputedOffset { path, position: Start::Auto, anchor: Some((Length::ZERO, percent(5.0))), ..Default::default() }.offset().unwrap();
            let mut numbers = Vec::new();
            offset.encode(&mut numbers);
            let mut at = 0;
            let read = Offset::decode(&mut |n| {
                at += n;
                numbers.get(at - n..at)
            });
            assert_eq!(read.as_ref(), Some(&offset), "{value}");
            assert_eq!(at, numbers.len());
        }
    }

    #[test]
    fn the_shorthand_gives_each_longhand_its_part() {
        let some = |v: [&str; 5]| Some(v.map(|v| (!v.is_empty()).then(|| v.to_string())));
        assert_eq!(shorthand("auto path('M 0 0') 50% reverse 10deg / left top"), some(["auto", "path('M 0 0')", "50%", "reverse 10deg", "left top"]));
        assert_eq!(shorthand("ray(0deg) content-box calc(10px + 5%)"), some(["", "ray(0deg) content-box", "calc(10px + 5%)", "", ""]));
        assert_eq!(shorthand("left calc(10px)"), some(["left calc(10px)", "", "", "", ""]));
        assert_eq!(shorthand("none 1px 2px"), None);
        assert_eq!(shorthand("path('') /"), None);
    }
}
