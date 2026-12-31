//! LilyFrame's SVG engine: SVG images and inline svg drawn to straight RGBA pixels at the size they are shown, as Edge
//! 158 draws them, one code for every host (FrogLight links this crate through lilyframe-host; the C# host calls the
//! core's `lf_svg_*` exports, which call it). It began as the port of the C# host's LilySvg (FrogUI's SvgPathParser and
//! its small XML reader, SvgXml), whose pictures it still draws byte for byte where they have none of what came after.
//!
//! What it draws: paths (every command, curves flattened as FrogUI flattens them), `rect` (rounded too), `circle`,
//! `ellipse`, `line`, `polyline`, `polygon`; fill and stroke with their opacities and `opacity`, `fill-rule`,
//! `stroke-width` with caps, joins, miter limit and dashes (stroke.rs); group opacity as a layer when a group paints
//! more than once (as Skia folds it otherwise); solid colours, `currentColor` (the `color` property), and linear and radial
//! gradients (gradient.rs); `clip-path` with clipPath elements (`clipPathUnits`, `clip-rule`, the clipPath's transform
//! and its own clip-path); `text` and `tspan` in the platform's fonts (text.rs, fonts.rs; on Windows Edge's glyphs
//! through DirectWrite, dwrite.rs); `transform`; groups; `use`; the document's `<style>` rules by element, class and
//! id, and `style` attributes, over presentation attributes; the root's `viewBox` and `preserveAspectRatio` (`none`, or
//! aligned, contained or covering); patterns and masks (pattern.rs); filters (filter.rs: blur, offset, flood, colour matrix,
//! blend, composite, merge, drop shadow); `image` with the pictures the caller gives (`with_images`). Coverage is antialiased: five
//! samples down each pixel row, exact spans across. The arithmetic is the C#'s: points and transforms in single
//! precision (System.Numerics), opacities and compositing in double, rounding half to even; gradients in double.
//!
//! It also draws the form controls the C# host draws through it: checkboxes and radio buttons (LilyTogglePainter) and a
//! drop-down list's chevron.

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

use std::collections::HashMap;
use std::sync::Arc;

pub use again::{render_from, Drawn};

mod again;
mod bands;
mod blend;
pub mod color;
mod css_transform;
mod ink;
#[cfg(windows)]
mod dwrite;
/// An HTML glyph as FrogEngine-CPP rasterises it and its coverage tables, for a host drawing without the engine.
#[cfg(windows)]
pub use dwrite::{LcdMask, coverage_rows, lcd_glyph, outline};
mod filter;
mod fonts;
mod gradient;
mod hit;
mod marks;
mod pattern;
pub mod plain;
mod stroke;
mod text;
mod truetype;

pub use hit::{part_at, part_count, Parts};

pub use fonts::register_face;

const SUB_ROWS: usize = 5;

/// Direct3D's standard 4x pattern, in sixteenths of a pixel from its centre: (x, y) for each of its rows.
const SAMPLES: [(f32, f32); 4] = [(-2.0 / 16.0, -6.0 / 16.0), (6.0 / 16.0, -2.0 / 16.0), (-6.0 / 16.0, 2.0 / 16.0), (2.0 / 16.0, 6.0 / 16.0)];

// ---- Single-precision vectors and matrices, as System.Numerics computes them. ----

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct V2 {
    x: f32,
    y: f32,
}

fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl std::ops::Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl std::ops::Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl std::ops::Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, s: f32) -> V2 {
        v2(self.x * s, self.y * s)
    }
}
impl std::ops::Neg for V2 {
    type Output = V2;
    fn neg(self) -> V2 {
        v2(-self.x, -self.y)
    }
}

/// `scalar * vector`, as C# writes `3f * u * u * t * c1`.
fn sv(s: f32, v: V2) -> V2 {
    v2(s * v.x, s * v.y)
}

/// A 3×2 matrix as System.Numerics.Matrix3x2 (row vectors: a point times the matrix).
#[derive(Debug, Clone, Copy, PartialEq)]
struct M {
    m11: f32,
    m12: f32,
    m21: f32,
    m22: f32,
    m31: f32,
    m32: f32,
}

const IDENTITY: M = M { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 };

impl M {
    fn new(m11: f32, m12: f32, m21: f32, m22: f32, m31: f32, m32: f32) -> M {
        M { m11, m12, m21, m22, m31, m32 }
    }
    fn translation(x: f32, y: f32) -> M {
        M { m31: x, m32: y, ..IDENTITY }
    }
    fn scale(x: f32, y: f32) -> M {
        M { m11: x, m22: y, ..IDENTITY }
    }
    fn skew(radians_x: f32, radians_y: f32) -> M {
        M { m12: radians_y.tan(), m21: radians_x.tan(), ..IDENTITY }
    }
    /// Matrix3x2.CreateRotation(radians, centre): exact for the quarter turns, as .NET makes them, once the angle is brought
    /// within half a turn, as .NET does first. (Left out, any angle past 180 degrees was 180: of a snowflake's six arms, the two
    /// at 240 and 300 were drawn over the third.)
    fn rotation(radians: f32, centre: V2) -> M {
        let turns = (f64::from(radians) / std::f64::consts::TAU).round_ties_even();
        let radians = if turns == 0.0 || !radians.is_finite() { radians } else { (f64::from(radians) - turns * std::f64::consts::TAU) as f32 };
        let epsilon = 0.001f32 * std::f32::consts::PI / 180.0;
        let half = std::f32::consts::FRAC_PI_2;
        let pi = std::f32::consts::PI;
        let (c, s) = if radians > -epsilon && radians < epsilon {
            (1.0, 0.0)
        } else if radians > half - epsilon && radians < half + epsilon {
            (0.0, 1.0)
        } else if radians < -pi + epsilon || radians > pi - epsilon {
            (-1.0, 0.0)
        } else if radians > -half - epsilon && radians < -half + epsilon {
            (0.0, -1.0)
        } else {
            (radians.cos(), radians.sin())
        };
        let x = centre.x * (1.0 - c) + centre.y * s;
        let y = centre.y * (1.0 - c) - centre.x * s;
        M { m11: c, m12: s, m21: -s, m22: c, m31: x, m32: y }
    }
    /// `self * o`: this one first, then `o`.
    fn then(&self, o: &M) -> M {
        M {
            m11: self.m11 * o.m11 + self.m12 * o.m21,
            m12: self.m11 * o.m12 + self.m12 * o.m22,
            m21: self.m21 * o.m11 + self.m22 * o.m21,
            m22: self.m21 * o.m12 + self.m22 * o.m22,
            m31: self.m31 * o.m11 + self.m32 * o.m21 + o.m31,
            m32: self.m31 * o.m12 + self.m32 * o.m22 + o.m32,
        }
    }
    /// How many canvas pixels a unit covers at most (its longer axis).
    fn stretch(&self) -> f32 {
        let s = self.m11.hypot(self.m12).max(self.m21.hypot(self.m22));
        if s.is_finite() { s } else { 1.0 }
    }

    fn apply(&self, p: V2) -> V2 {
        v2(self.m11 * p.x + self.m21 * p.y + self.m31, self.m12 * p.x + self.m22 * p.y + self.m32)
    }
}

/// .NET's Math.Round: half to even.
fn round_even(v: f64) -> f64 {
    v.round_ties_even()
}

// ---- The XML reader (the C# SvgXml). ----

/// An element of an SVG file: its local name, its attributes as written (a prefixed one under its prefixed name), its
/// children, its text kept in order with them.
#[derive(Debug, Default)]
struct Element {
    name: String,
    attributes: HashMap<String, String>,
    children: Vec<Element>,
    text: String,
    /// Where each child's text goes in this element's text.
    order: Vec<usize>,
}

impl Drop for Element {
    /// Its children dropped from a list rather than by recursion (a tree as deep as `MAX_DEPTH`).
    fn drop(&mut self) {
        let mut list = std::mem::take(&mut self.children);
        while let Some(mut child) = list.pop() {
            list.append(&mut child.children);
        }
    }
}

impl Element {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    /// Every element below this one, in document order (from a stack: a tree as deep as `MAX_DEPTH`).
    fn descendants<'a>(&'a self, out: &mut Vec<&'a Element>) {
        let mut stack: Vec<&'a Element> = self.children.iter().rev().collect();
        while let Some(c) = stack.pop() {
            out.push(c);
            stack.extend(c.children.iter().rev());
        }
    }

    /// Its text and its descendants', in order (XElement.Value).
    fn value(&self) -> String {
        let mut all = String::new();
        self.collect(&mut all);
        all
    }

    fn collect(&self, all: &mut String) {
        let mut at = 0;
        for (i, child) in self.children.iter().enumerate() {
            let text_at = self.order[i];
            all.push_str(&self.text[at..text_at]);
            at = text_at;
            child.collect(all);
        }
        all.push_str(&self.text[at..]);
    }
}

/// How deep a document may nest: as libxml2 lets Chromium's XML parser go (XML_PARSE_HUGE, xml_document_parser.cc
/// @158.0.8127.100), deeper refused whole, as a parse error. Drawing goes less deep (`MAX_DRAWN_DEPTH`).
pub const MAX_DEPTH: usize = 2048;

/// How deep groups are drawn: what is nested deeper is not drawn (ours: Chromium draws it, on a stack of 8 MiB; 300
/// nested <g> overflowed a thread of 1 MiB). No SVG of the corpus nests past 12.
pub const MAX_DRAWN_DEPTH: u32 = 256;

/// How many elements one drawing takes from instances (drawn, counted for a group's opacity, or measured for a box), each
/// element of an instance once, nested instances' too: past it the instances stop there. An instance is what a `<use>`
/// draws, a pattern's tile, a mask's content, a clip path's children: each referenced again where it is used, they fan
/// out as their width to the power of their depth. 7 levels of 10 uses (1.5 KB) took 62 s, about 6 µs an element (audit
/// of 2026-11-25, N3); patterns 43.7 s, masks 135 s and clip paths 45.8 s, the budget then counting only in a `<use>`
/// (the audit's counter-check, E-1). This is 0.6 s at most, and far past a page of icons (a few elements an instance).
/// Each tile, mask or layer an instance allocates takes its area too (`PIXELS_PER_INSTANCED`). Ours: Blink's
/// SVGUseElement is not in D:\ref.
pub const MAX_INSTANCED: u32 = 100_000;

/// The pixels of a tile, a mask or a layer allocated in an instance that count as one element of `MAX_INSTANCED`: tiles
/// of 2048 px a side, nested three deep four times (1 KB), took 14 s; each now takes 65,536 of the budget.
pub const PIXELS_PER_INSTANCED: usize = 64;

/// How many pixels one drawing's instances may rasterize (each fill, stroke and clip: its box on the canvas, at most the
/// canvas, plus its edges on each row it crosses; a text's box): past it the instances stop there, `MAX_INSTANCED` spent
/// too. The audit of 2026-11-26, E-1-ter: the budget counted elements and viewports, not what they paint, and 10^5 uses
/// of a rect over a canvas of 512 px (1.1 KB) painted 10^5 times 262,144 pixels in 290 s; 1,000 such uses still took
/// 2.9 s. This is 128 canvases of 512 px or 8 of 2048 (0.3 to 0.8 s spent whole, beside other tests), far past a page of
/// icons (a few hundred pixels an instance). Ours: Blink's SVGUseElement is not in D:\ref.
pub const MAX_PAINTED: u64 = 1 << 25;

struct Reader<'a> {
    xml: &'a str,
    at: usize,
}

fn is_space(c: char) -> bool {
    c.is_whitespace()
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.xml[self.at..]
    }
    fn starts(&self, text: &str) -> bool {
        self.rest().starts_with(text)
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn document(&mut self) -> Option<Element> {
        let mut root = None;
        loop {
            self.skip_markup_and_space()?;
            if self.at >= self.xml.len() {
                return root;
            }
            if self.peek() != Some('<') || root.is_some() {
                return None;
            }
            root = Some(self.element()?);
        }
    }

    // The prolog, comments, processing instructions and the doctype (its internal subset too), and the spaces between.
    fn skip_markup_and_space(&mut self) -> Option<()> {
        while let Some(c) = self.peek() {
            if is_space(c) {
                self.at += c.len_utf8();
            } else if self.starts("<?") {
                self.skip_past("?>")?;
            } else if self.starts("<!--") {
                self.skip_past("-->")?;
            } else if self.starts("<!DOCTYPE") || self.starts("<!doctype") {
                self.skip_doctype()?;
            } else {
                return Some(());
            }
        }
        Some(())
    }

    /// An element and what it holds, from a stack of the elements open (not by recursion: a document as deep as
    /// `MAX_DEPTH`, deeper refused).
    fn element(&mut self) -> Option<Element> {
        let (root, name, closed) = self.start_tag()?;
        if closed {
            return Some(root);
        }
        let mut open: Vec<(Element, String)> = vec![(root, name)];
        // Content: text, CDATA, comments, processing instructions, children, then the end tag.
        loop {
            if self.at >= self.xml.len() {
                return None;
            }
            if self.starts("</") {
                if let Some(root) = self.end_tag(&mut open)? {
                    return Some(root);
                }
                continue;
            }
            if self.starts("<![CDATA[") {
                let end = self.at + self.rest().find("]]>")?;
                let element = &mut open.last_mut()?.0;
                element.text.push_str(&self.xml[self.at + 9..end]);
                self.at = end + 3;
            } else if self.starts("<!--") {
                self.skip_past("-->")?;
            } else if self.starts("<?") {
                self.skip_past("?>")?;
            } else if self.peek() == Some('<') {
                self.open_child(&mut open)?;
            } else {
                let end = self.at + self.rest().find('<')?;
                let text = decode(&self.xml[self.at..end]);
                open.last_mut()?.0.text.push_str(&text);
                self.at = end;
            }
        }
    }

    /// A child's start tag in the innermost element open: the child adopted when it closed itself, open otherwise; none
    /// past `MAX_DEPTH`.
    fn open_child(&mut self, open: &mut Vec<(Element, String)>) -> Option<()> {
        if open.len() >= MAX_DEPTH {
            return None;
        }
        let (child, name, closed) = self.start_tag()?;
        if closed {
            adopt(&mut open.last_mut()?.0, child);
        } else {
            open.push((child, name));
        }
        Some(())
    }

    /// The end tag of the innermost element open: it closes it into its parent, or is the root's (returned); none when
    /// it is not that element's.
    fn end_tag(&mut self, open: &mut Vec<(Element, String)>) -> Option<Option<Element>> {
        self.at += 2;
        let closing = self.name()?;
        if closing != open.last()?.1 {
            return None;
        }
        self.skip_space();
        self.expect('>')?;
        let (done, _) = open.pop()?;
        match open.last_mut() {
            None => Some(Some(done)),
            Some((parent, _)) => {
                adopt(parent, done);
                Some(None)
            }
        }
    }

    /// A start tag: the element with its attributes, its name as written, and whether it closed itself (`/>`).
    fn start_tag(&mut self) -> Option<(Element, String, bool)> {
        self.at += 1; // '<'
        let name = self.name()?;
        let local = match name.find(':') {
            Some(i) => name[i + 1..].to_string(),
            None => name.clone(),
        };
        let local = svg_case(local, SVG_ELEMENTS);
        let mut element = Element::default();
        element.name = local;
        loop {
            self.skip_space();
            let c = self.peek()?;
            if self.starts("/>") {
                self.at += 2;
                return Some((element, name, true));
            }
            if c == '>' {
                self.at += 1;
                return Some((element, name, false));
            }
            let attribute = self.name()?;
            self.skip_space();
            self.expect('=')?;
            self.skip_space();
            let quote = self.peek()?;
            if quote != '"' && quote != '\'' {
                return None;
            }
            let end = self.at + 1 + self.xml[self.at + 1..].find(quote)?;
            // Attribute-value normalization: tabs and line breaks are spaces.
            let value = decode(&self.xml[self.at + 1..end]).replace(['\t', '\n', '\r'], " ");
            element.attributes.insert(svg_case(attribute, SVG_ATTRIBUTES), value);
            self.at = end + 1;
        }
    }

    fn name(&mut self) -> Option<String> {
        let start = self.at;
        while let Some(c) = self.peek() {
            if is_space(c) || matches!(c, '=' | '>' | '/' | '<' | '"' | '\'') {
                break;
            }
            self.at += c.len_utf8();
        }
        (self.at > start).then(|| self.xml[start..self.at].to_string())
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek().filter(|&c| is_space(c)) {
            self.at += c.len_utf8();
        }
    }

    fn skip_past(&mut self, end: &str) -> Option<()> {
        let at = self.rest().find(end)?;
        self.at += at + end.len();
        Some(())
    }

    fn skip_doctype(&mut self) -> Option<()> {
        let mut depth = 0i32;
        while let Some(c) = self.peek() {
            self.at += c.len_utf8();
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                '>' if depth <= 0 => return Some(()),
                _ => {}
            }
        }
        None
    }

    fn expect(&mut self, c: char) -> Option<()> {
        if self.peek() != Some(c) {
            return None;
        }
        self.at += c.len_utf8();
        Some(())
    }
}

/// SVG's mixed-case element names that an HTML parser lowers (HTML §13.2.6.5, "adjust SVG tag names"): an inline svg's
/// markup as a compiler serializes it may keep them lowered.
const SVG_ELEMENTS: &[&str] = &["clipPath", "foreignObject", "linearGradient", "radialGradient", "textPath", "feGaussianBlur", "feDropShadow", "feOffset"];

/// SVG's mixed-case attribute names an HTML parser lowers ("adjust SVG attributes"), those this engine reads.
const SVG_ATTRIBUTES: &[&str] = &[
    "clipPathUnits",
    "filterUnits",
    "gradientTransform",
    "gradientUnits",
    "lengthAdjust",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "maskContentUnits",
    "maskUnits",
    "pathLength",
    "patternContentUnits",
    "patternTransform",
    "patternUnits",
    "preserveAspectRatio",
    "primitiveUnits",
    "refX",
    "refY",
    "spreadMethod",
    "startOffset",
    "stdDeviation",
    "textLength",
    "viewBox",
];

/// A name in its SVG case when it is one of `names` lowered.
fn svg_case(name: String, names: &[&str]) -> String {
    if name.bytes().any(|b| b.is_ascii_uppercase()) {
        return name;
    }
    match names.iter().find(|n| n.len() == name.len() && n.eq_ignore_ascii_case(&name)) {
        Some(n) => (*n).to_string(),
        None => name,
    }
}

/// The five XML entities and character references; another entity (from a DTD) is left as written.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap_or('\0');
        // (Up to the next ampersand, which no entity holds: a text of ampersands alone is read once, not once for each.)
        let end = if c == '&' { text[i + 1..].find([';', '&']).map(|s| i + 1 + s) } else { None };
        let Some(semicolon) = end.filter(|&end| text.as_bytes()[end] == b';') else {
            out.push(c);
            i += c.len_utf8();
            continue;
        };
        let entity = &text[i + 1..semicolon];
        let replacement: Option<String> = match entity {
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "amp" => Some("&".into()),
            "quot" => Some("\"".into()),
            "apos" => Some("'".into()),
            _ if entity.len() > 2 && entity.get(..2).is_some_and(|x| x.eq_ignore_ascii_case("#x")) => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32).map(String::from)
            }
            _ if entity.starts_with('#') && entity.len() > 1 && entity[1..].bytes().all(|b| b.is_ascii_digit()) => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32).map(String::from)
            }
            _ => None,
        };
        match replacement {
            Some(r) => {
                out.push_str(&r);
                i = semicolon + 1;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

/// The text read lately, kept: the host asks a new picture its natural size, what it draws past its box and the pictures
/// it names, then draws it, each from its text. An svg a script changes at each frame was read four times a frame.
fn load(svg: &str) -> Option<Arc<Element>> {
    const KEPT: usize = 6;
    /// A longer text is not kept (its tree is many times its size).
    const LONGEST: usize = 256 * 1024;
    thread_local! {
        static READ: std::cell::RefCell<Vec<(Box<str>, Arc<Element>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    if let Some(root) = READ.with_borrow(|all| all.iter().rev().find(|(text, _)| **text == *svg).map(|(_, root)| root.clone())) {
        return Some(root);
    }
    let root = Reader { xml: svg, at: 0 }.document()?;
    if root.name != "svg" {
        return None;
    }
    let root = Arc::new(root);
    if svg.len() <= LONGEST {
        READ.with_borrow_mut(|all| {
            if all.len() >= KEPT {
                all.remove(0);
            }
            all.push((svg.into(), root.clone()));
        });
    }
    Some(root)
}

// ---- Numbers. ----

/// `[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?`, every match.
fn numbers(text: &str) -> Vec<f64> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let mut j = i;
        if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
            j += 1;
        }
        let digits = |k: &mut usize| {
            let s = *k;
            while *k < b.len() && b[*k].is_ascii_digit() {
                *k += 1;
            }
            *k > s
        };
        let mut k = j;
        let matched = if digits(&mut k) {
            if k < b.len() && b[k] == b'.' {
                k += 1;
                digits(&mut k);
            }
            true
        } else if k < b.len() && b[k] == b'.' {
            k += 1;
            digits(&mut k)
        } else {
            false
        };
        if !matched {
            i = start + 1;
            continue;
        }
        if k < b.len() && (b[k] == b'e' || b[k] == b'E') {
            let mut e = k + 1;
            if e < b.len() && (b[e] == b'-' || b[e] == b'+') {
                e += 1;
            }
            if digits(&mut e) {
                k = e;
            }
        }
        if let Ok(v) = text[start..k].parse::<f64>() {
            out.push(v);
        }
        i = k;
    }
    out
}

fn parse_float(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("inf") || t.eq_ignore_ascii_case("infinity") || t.eq_ignore_ascii_case("nan") {
        return None;
    }
    t.parse::<f64>().ok()
}

/// A number; with `%`, a fraction.
fn number(text: Option<&str>) -> Option<f64> {
    let t = text?.trim();
    let v = parse_float(t.trim_end_matches('%'))?;
    Some(if t.ends_with('%') { v / 100.0 } else { v })
}

/// A length in user units (px or none); None for a percentage.
fn length(text: Option<&str>) -> Option<f64> {
    let t = text?.trim();
    if t.ends_with('%') {
        return None;
    }
    parse_float(t.strip_suffix("px").unwrap_or(t))
}

fn view_box(root: &Element) -> Option<[f64; 4]> {
    let v = numbers(root.attr("viewBox")?);
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

/// A view box of no width or no height, which disables rendering of its viewport (SVG 2 §8.6: zero disables rendering, a
/// negative size is an error that invalidates the attribute; Blink's SVGContainerPainter::Paint returns on
/// HasEmptyViewBox, whose file, core/svg, is not in D:\ref).
fn empty_view_box(b: [f64; 4]) -> bool {
    b[2] >= 0.0 && b[3] >= 0.0 && (b[2] == 0.0 || b[3] == 0.0)
}

// ---- Styles. ----

struct Rule {
    element: Option<String>,
    class: Option<String>,
    id: Option<String>,
    specificity: i32,
    order: usize,
    /// (One list for all the selectors written before it: a long list of them would copy it as many times.)
    declarations: Arc<[(String, String)]>,
}

fn declarations(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for declaration in text.split(';') {
        if let Some(colon) = declaration.find(':').filter(|&c| c > 0) {
            let name = declaration[..colon].trim().to_lowercase();
            let value = declaration[colon + 1..].trim().to_string();
            match out.iter_mut().find(|(n, _)| *n == name) {
                Some(d) => d.1 = value,
                None => out.push((name, value)),
            }
        }
    }
    out
}

fn get<'a>(d: &'a [(String, String)], name: &str) -> Option<&'a str> {
    d.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

fn set(d: &mut Vec<(String, String)>, name: &str, value: &str) {
    match d.iter_mut().find(|(n, _)| n == name) {
        Some(e) => e.1 = value.to_string(),
        None => d.push((name.to_string(), value.to_string())),
    }
}

/// `child` as `parent`'s next child, after the text it has so far.
fn adopt(parent: &mut Element, child: Element) {
    parent.order.push(parent.text.len());
    parent.children.push(child);
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Where the run of word characters from `i` in `b` ends.
fn word_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && is_word(b[i]) {
        i += 1;
    }
    i
}

/// A selector's part after `mark` at `i` (moved past it): none when there is no `mark`, an error (`None`) when no word
/// follows it.
fn marked_word(s: &str, i: &mut usize, mark: u8) -> Option<Option<String>> {
    let b = s.as_bytes();
    if *i < b.len() && b[*i] == mark {
        let start = *i + 1;
        let k = word_end(b, start);
        if k == start {
            return None;
        }
        *i = k;
        return Some(Some(s[start..k].to_string()));
    }
    Some(None)
}

/// `^([a-zA-Z][\w-]*|\*)?(?:\.([\w-]+))?(?:#([\w-]+))?$`.
fn selector(s: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut element = None;
    if i < b.len() && b[i] == b'*' {
        i += 1;
    } else if i < b.len() && b[i].is_ascii_alphabetic() {
        let start = i;
        i = word_end(b, i);
        element = Some(s[start..i].to_string());
    }
    let class = marked_word(s, &mut i, b'.')?;
    let id = marked_word(s, &mut i, b'#')?;
    (i == b.len()).then_some((element, class, id))
}

/// A sheet without its comments; one that is not closed stays as written.
fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        let Some(end) = rest[start + 2..].find("*/") else { break };
        out.push_str(&rest[..start]);
        rest = &rest[start + 2 + end + 2..];
    }
    out.push_str(rest);
    out
}

fn rules(root: &Element) -> Vec<Rule> {
    let mut all = Vec::new();
    root.descendants(&mut all);
    let mut rules: Vec<Rule> = Vec::new();
    for style in all.iter().filter(|e| e.name == "style") {
        let css = without_comments(&style.value());
        // ([^{}]+)\{([^}]*)\}
        let mut rest = css.as_str();
        while let Some(open) = rest.find('{') {
            let selectors = &rest[..open];
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else { break };
            let body = &after[..close];
            // The selector text: what follows the last brace before this one.
            let selectors = selectors.rsplit(['{', '}']).next().unwrap_or("");
            if !selectors.is_empty() {
                let d: Arc<[(String, String)]> = declarations(body).into();
                for sel in selectors.split(',') {
                    let sel = sel.trim();
                    if sel.is_empty() {
                        continue;
                    }
                    let Some((element, class, id)) = selector(sel) else { continue };
                    let element = element.filter(|e| e != "*");
                    let specificity = if id.is_some() { 100 } else { 0 } + if class.is_some() { 10 } else { 0 } + i32::from(element.is_some());
                    let order = rules.len();
                    rules.push(Rule { element, class, id, specificity, order, declarations: d.clone() });
                }
            }
            rest = &after[close + 1..];
        }
    }
    rules.sort_by(|a, b| a.specificity.cmp(&b.specificity).then(a.order.cmp(&b.order)));
    rules
}

const PAINT_PROPERTIES: [&str; 41] = [
    "marker-start",
    "marker-mid",
    "marker-end",
    "paint-order",
    "vector-effect",
    "pointer-events",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "opacity",
    "display",
    "visibility",
    "color",
    "clip-path",
    "clip-rule",
    "stop-color",
    "stop-opacity",
    "font",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "text-anchor",
    "letter-spacing",
    "word-spacing",
    "dominant-baseline",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "mask",
    "mask-type",
    "filter",
    "flood-color",
    "flood-opacity",
    "color-interpolation-filters",
    "overflow",
];

/// An element's properties: presentation attributes, then the style rules that match it, then its style attribute.
fn properties(e: &Element, rules: &[Rule]) -> Vec<(String, String)> {
    let mut p: Vec<(String, String)> = Vec::new();
    for name in PAINT_PROPERTIES {
        if let Some(v) = e.attr(name) {
            set(&mut p, name, v.trim());
        }
    }
    let classes: Vec<&str> = e.attr("class").map(|c| c.split(' ').filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    let id = e.attr("id");
    for rule in rules {
        if rule.element.as_deref().is_none_or(|n| n == e.name)
            && rule.class.as_deref().is_none_or(|c| classes.contains(&c))
            && rule.id.as_deref().is_none_or(|i| Some(i) == id)
        {
            for (n, v) in rule.declarations.iter() {
                set(&mut p, n, v);
            }
        }
    }
    if let Some(style) = e.attr("style") {
        for (n, v) in declarations(style) {
            set(&mut p, &n, &v);
        }
    }
    p
}

/// The inherited paint state (opacity multiplies down the groups).
#[derive(Debug, Clone)]
struct Paint {
    fill: String,
    fill_opacity: f64,
    even_odd: bool,
    stroke: String,
    stroke_width: f64,
    stroke_opacity: f64,
    opacity: f64,
    visible: bool,
    /// The `color` property, what currentColor names.
    color: String,
    /// `clip-rule: evenodd`.
    clip_even_odd: bool,
    /// The font (text.rs): its size in user units, families, weight, italic; text-anchor (0 start, 1 middle, 2 end),
    /// letter and word spacing, dominant-baseline.
    font_size: f64,
    font_family: String,
    font_weight: u32,
    italic: bool,
    text_anchor: u8,
    letter_spacing: f64,
    word_spacing: f64,
    baseline: String,
    /// stroke-linecap, stroke-linejoin, stroke-miterlimit, stroke-dasharray (as written), stroke-dashoffset.
    cap: stroke::Cap,
    join: stroke::Join,
    miter_limit: f64,
    dash_array: String,
    dash_offset: f64,
    /// `marker-start`, `marker-mid`, `marker-end` as written.
    markers: [Option<Arc<str>>; 3],
    /// `paint-order`: the fill (0), the stroke (1) and the markers (2) as they come, the last on top.
    order: [u8; 3],
    /// `vector-effect: non-scaling-stroke` (not inherited): the stroke in the page's pixels, whatever transforms the shape.
    fixed_stroke: bool,
    /// In a marker, the fill and the stroke of the shape it is on (`context-fill`, `context-stroke`).
    context: Option<Arc<[String; 2]>>,
    pointer: hit::Pointer,
}

/// `paint-order`'s value: what it names first, then the others in their usual order; None for what is none.
fn paint_order(value: &str) -> Option<[u8; 3]> {
    const NAMES: [&str; 3] = ["fill", "stroke", "markers"];
    if value == "normal" {
        return Some([0, 1, 2]);
    }
    let mut order: Vec<u8> = Vec::with_capacity(3);
    for word in value.split_ascii_whitespace() {
        let k = NAMES.iter().position(|n| *n == word)? as u8;
        if order.contains(&k) {
            return None;
        }
        order.push(k);
    }
    for k in 0..3 {
        if !order.contains(&k) {
            order.push(k);
        }
    }
    order.try_into().ok()
}

impl Paint {
    fn initial() -> Paint {
        Paint {
            fill: "black".into(),
            fill_opacity: 1.0,
            even_odd: false,
            stroke: "none".into(),
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            opacity: 1.0,
            visible: true,
            color: "black".into(),
            clip_even_odd: false,
            font_size: 16.0,
            font_family: String::new(),
            font_weight: 400,
            italic: false,
            text_anchor: 0,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            baseline: String::new(),
            cap: stroke::Cap::Butt,
            join: stroke::Join::Miter,
            miter_limit: 4.0,
            dash_array: String::new(),
            dash_offset: 0.0,
            markers: [None, None, None],
            order: [0, 1, 2],
            fixed_stroke: false,
            context: None,
            pointer: hit::Pointer::AUTO,
        }
    }

    /// A fill or a stroke as it is here: `context-fill` and `context-stroke` are those of the shape a marker is on.
    fn in_context(&self, value: &str) -> String {
        let of = |k: usize| self.context.as_ref().map_or_else(|| "none".to_string(), |context| context[k].clone());
        match value.trim() {
            "context-fill" => of(0),
            "context-stroke" => of(1),
            other => other.to_string(),
        }
    }

    fn with(&self, p: &[(String, String)]) -> Paint {
        let font = text::Font::of(self, p);
        Paint {
            fill: get(p, "fill").filter(|&f| f != "inherit").map_or_else(|| self.fill.clone(), str::to_string),
            fill_opacity: number(get(p, "fill-opacity")).unwrap_or(self.fill_opacity),
            even_odd: get(p, "fill-rule").map_or(self.even_odd, |r| r == "evenodd"),
            stroke: get(p, "stroke").filter(|&s| s != "inherit").map_or_else(|| self.stroke.clone(), str::to_string),
            stroke_width: length(get(p, "stroke-width")).unwrap_or(self.stroke_width),
            stroke_opacity: number(get(p, "stroke-opacity")).unwrap_or(self.stroke_opacity),
            opacity: self.opacity * number(get(p, "opacity")).unwrap_or(1.0),
            visible: get(p, "visibility").map_or(self.visible, |v| v == "visible"),
            color: get(p, "color")
                .filter(|&c| c != "inherit" && !c.eq_ignore_ascii_case("currentcolor"))
                .map_or_else(|| self.color.clone(), str::to_string),
            clip_even_odd: get(p, "clip-rule").map_or(self.clip_even_odd, |r| r == "evenodd"),
            font_size: font.size,
            font_family: font.family,
            font_weight: font.weight,
            italic: font.italic,
            text_anchor: match get(p, "text-anchor").map(str::trim) {
                Some("middle") => 1,
                Some("end") => 2,
                Some("start") => 0,
                _ => self.text_anchor,
            },
            letter_spacing: get(p, "letter-spacing").map_or(self.letter_spacing, |v| text::spacing(v, font.size)),
            word_spacing: get(p, "word-spacing").map_or(self.word_spacing, |v| text::spacing(v, font.size)),
            baseline: get(p, "dominant-baseline").filter(|&b| b != "inherit").map_or_else(|| self.baseline.clone(), str::to_string),
            cap: match get(p, "stroke-linecap").map(str::trim) {
                Some("round") => stroke::Cap::Round,
                Some("square") => stroke::Cap::Square,
                Some("butt") => stroke::Cap::Butt,
                _ => self.cap,
            },
            join: match get(p, "stroke-linejoin").map(str::trim) {
                Some("round") => stroke::Join::Round,
                Some("bevel") => stroke::Join::Bevel,
                Some("miter") | Some("miter-clip") | Some("arcs") => stroke::Join::Miter,
                _ => self.join,
            },
            miter_limit: number(get(p, "stroke-miterlimit")).filter(|m| *m >= 1.0).unwrap_or(self.miter_limit),
            dash_array: get(p, "stroke-dasharray").filter(|&d| d != "inherit").map_or_else(|| self.dash_array.clone(), str::to_string),
            dash_offset: get(p, "stroke-dashoffset").and_then(|d| length(Some(d))).unwrap_or(self.dash_offset),
            markers: std::array::from_fn(|k| {
                let said = get(p, ["marker-start", "marker-mid", "marker-end"][k]).or_else(|| get(p, "marker")).map(str::trim);
                said.filter(|&m| m != "inherit").map_or_else(|| self.markers[k].clone(), |m| (m != "none").then(|| m.into()))
            }),
            order: get(p, "paint-order").and_then(|o| paint_order(o.trim())).unwrap_or(self.order),
            fixed_stroke: get(p, "vector-effect").map(str::trim) == Some("non-scaling-stroke"),
            context: self.context.clone(),
            pointer: get(p, "pointer-events").and_then(hit::Pointer::of).unwrap_or(self.pointer),
        }
    }
}

// ---- Drawing. ----

/// An SVG image's natural size: its width and height, or with only a view box, its ratio fitted in 300×150 (CSS Images 3
/// §5.2); None when it has neither or is not SVG.
pub fn natural_size(svg: &str) -> Option<(f64, f64)> {
    let root = load(svg)?;
    let (width, height) = (length(root.attr("width")), length(root.attr("height")));
    let ratio = view_box(&root).filter(|b| b[2] > 0.0 && b[3] > 0.0).map(|b| b[2] / b[3]);
    if let (Some(w), Some(h)) = (width, height) {
        return Some((w, h));
    }
    let r = ratio?;
    Some(match (width, height) {
        (Some(w), _) => (w, w / r),
        (_, Some(h)) => (h * r, h),
        _ if r >= 2.0 => (300.0, 300.0 / r),
        _ => (150.0 * r, 150.0),
    })
}

/// What an SVG's root says of its size as an image's (CSS Images 3 §5.1), as Edge 159 reads it: its width and its height in
/// CSS pixels where they are lengths (a percentage, `auto` and a word are none; a negative one is 0), and its view box's
/// ratio (none with `preserveAspectRatio="none"`, which fits any box).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sides {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub ratio: Option<f64>,
}

/// The sides of an SVG; None for what is no SVG.
pub fn sides(svg: &str) -> Option<Sides> {
    let root = load(svg)?;
    // (Its own fonts': what its page's say is not known to it.)
    let style = root.attr("style").map(declarations).unwrap_or_default();
    let said = style.iter().find(|(name, _)| name == "font-size").map(|(_, value)| value.as_str());
    let em = said.or(root.attr("font-size")).and_then(|size| absolute_length(size, 16.0)).unwrap_or(16.0);
    let side = |name: &str| root.attr(name).and_then(|value| absolute_length(value, em)).map(|v| v.max(0.0));
    let stretched = root.attr("preserveAspectRatio").is_some_and(|p| p.trim().starts_with("none"));
    let ratio = view_box(&root).filter(|b| !stretched && b[2] > 0.0 && b[3] > 0.0).map(|b| b[2] / b[3]);
    Some(Sides { width: side("width"), height: side("height"), ratio })
}

impl Sides {
    /// The size of the image where nothing says another, `width` by `height` being the default object size (§5.3): a page's
    /// img has 300 by 150, a canvas that draws it its own.
    pub fn size_in(&self, width: f64, height: f64) -> (f64, f64) {
        match (self.width, self.height, self.ratio) {
            (Some(w), Some(h), _) => (w, h),
            (Some(w), None, ratio) => (w, ratio.map_or(height, |r| w / r)),
            (None, Some(h), ratio) => (ratio.map_or(width, |r| h * r), h),
            (None, None, Some(r)) if width / height > r => (height * r, height),
            (None, None, Some(r)) => (width, width / r),
            (None, None, None) => (width, height),
        }
    }
}

/// A length of the root's in CSS pixels, `em` its font's size; None for a percentage and what is no length. (Those of the
/// window are 0 in an image, which has none: Edge 159.)
fn absolute_length(text: &str, em: f64) -> Option<f64> {
    let text = text.trim();
    // (Its number, up to its unit: the `e` of `4e1` is the number's, that of `4em` its unit's.)
    let digits = |from: usize| text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut end = usize::from(text.starts_with(['+', '-']));
    end += digits(end);
    if text[end..].starts_with('.') {
        end += 1 + digits(end + 1);
    }
    if text[end..].starts_with(['e', 'E']) {
        let from = end + 1 + usize::from(text[end + 1..].starts_with(['+', '-']));
        if digits(from) > 0 {
            end = from + digits(from);
        }
    }
    let number = parse_float(&text[..end])?;
    let unit = match text[end..].to_ascii_lowercase().as_str() {
        "" | "px" => 1.0,
        "em" | "rem" => em,
        // (The initial font's, Times New Roman.)
        "ex" => em * 0.448,
        "ch" => em * 0.5,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "vw" | "vh" | "vmin" | "vmax" => 0.0,
        _ => return None,
    };
    Some(number * unit)
}

/// The size an SVG with no width or no height of its own takes as a background or a mask in an area of `width` by
/// `height` (CSS Images 3 §5.2 and §5.3, whose default object size is that area): with a view box, the largest of its
/// ratio the area holds; with none, the area's, on each axis the image leaves open. None when it has both of its own
/// (`natural_size`), or is not SVG.
pub fn sizeless_in(svg: &str, width: f64, height: f64) -> Option<(f64, f64)> {
    let root = load(svg)?;
    let ratio = view_box(&root).filter(|b| b[2] > 0.0 && b[3] > 0.0).map(|b| b[2] / b[3]);
    match (length(root.attr("width")), length(root.attr("height")), ratio) {
        (Some(_), Some(_), _) => None,
        (Some(w), None, Some(r)) => Some((w, w / r)),
        (None, Some(h), Some(r)) => Some((h * r, h)),
        (Some(w), None, None) => Some((w, height)),
        (None, Some(h), None) => Some((width, h)),
        (None, None, Some(r)) if width / height > r => Some((height * r, height)),
        (None, None, Some(r)) => Some((width, width / r)),
        (None, None, None) => Some((width, height)),
    }
}

/// Whether the text is SVG this reads (an svg root element).
pub fn is_svg(svg: &str) -> bool {
    load(svg).is_some()
}

/// Whether a text is an SVG document (its first element, past a prolog, is `svg`).
pub fn is_svg_text(text: &str) -> bool {
    let head: String = text.chars().take(1024).collect::<String>().trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']).to_lowercase();
    head.starts_with("<svg") || ((head.starts_with("<?xml") || head.starts_with("<!--") || head.starts_with("<!doctype")) && head.contains("<svg"))
}

/// The image drawn at `width`×`height` pixels, straight RGBA top row first, transparent pixels given their neighbours'
/// colour (`bled`); None when it is not SVG this reads.
pub fn render(svg: &str, width: u32, height: u32) -> Option<Vec<u8>> {
    render_in(svg, width, height, 0.0, 0.0)
}

/// As `render`; one with no view box nor size takes its user units from `viewport_width`×`viewport_height` (the CSS
/// pixels of the box it fills: an inline svg sized by CSS, a user unit to a CSS pixel), else from the pixels (the C#
/// LilySvg.Render, 0e5a24f9).
pub fn render_in(svg: &str, width: u32, height: u32, viewport_width: f64, viewport_height: f64) -> Option<Vec<u8>> {
    render_counted(svg, width, height, viewport_width, viewport_height, None).map(|(rgba, _)| rgba)
}

/// As `render_in` for an svg whose overflow is visible (`overflow_area`): its user space from `area` ([x0, y0, x1, y1],
/// user units, which may reach past its box) drawn into `width`×`height` pixels, its lengths in percent still of
/// `viewport_width`×`viewport_height`.
pub fn render_area(svg: &str, width: u32, height: u32, viewport_width: f64, viewport_height: f64, area: [f64; 4]) -> Option<Vec<u8>> {
    if !(area[2] > area[0] && area[3] > area[1]) {
        return None;
    }
    render_counted(svg, width, height, viewport_width, viewport_height, Some(area)).map(|(rgba, _)| rgba)
}

/// What an inline svg whose overflow is visible (`overflow="visible"` or `auto` on its root, as the compiler writes CSS's
/// overflow there) draws past its box of `viewport_width`×`viewport_height` CSS pixels: that box and what its content
/// paints (`ink`), as [x0, y0, x1, y1] in CSS pixels from the box's corner, whole ones. None when its overflow is hidden
/// (svg.css: `svg:not(:root) { overflow: hidden }`), or when nothing reaches past the box.
/// Tadpole's graph draws its wires in an svg of 1×1 px whose overflow is visible; Froglet's site moves its frogs out of
/// drawings with a view box, which were cut at their box.
pub fn overflow_area(svg: &str, viewport_width: f64, viewport_height: f64) -> Option<[f64; 4]> {
    let root = load(svg)?;
    let visible = matches!(root.attr("overflow").map(str::trim), Some("visible") | Some("auto"));
    if !visible || !(viewport_width > 0.0 && viewport_height > 0.0) {
        return None;
    }
    let (fit, viewport) = box_fit(&root, viewport_width, viewport_height)?;
    let rules = rules(&root);
    let ids = ids(&root);
    let context = Context::new(&root, &rules, &ids, (0, 0), 0..0, 0);
    let b = context.ink(&root, &fit, viewport)?;
    // (A pixel of antialiasing around it.)
    let area = [
        f64::from(b[0] - 1.0).min(0.0).floor(),
        f64::from(b[1] - 1.0).min(0.0).floor(),
        f64::from(b[2] + 1.0).max(viewport_width).ceil(),
        f64::from(b[3] + 1.0).max(viewport_height).ceil(),
    ];
    let past = b[0] < 0.0 || b[1] < 0.0 || f64::from(b[2]) > viewport_width || f64::from(b[3]) > viewport_height;
    (past && area.iter().all(|v| v.is_finite())).then_some(area)
}

/// The user space of `root` in a box of `width`×`height`: the map of its units to the box's pixels, from its corner, and its
/// viewport's size in them. Its view box fitted as preserveAspectRatio says; without one, its own size stretched to the box
/// (an inline svg's is its box's: a unit a pixel). None when its view box shows nothing.
fn box_fit(root: &Element, width: f64, height: f64) -> Option<(M, V2)> {
    match view_box(root) {
        Some(b) if b[2] <= 0.0 || b[3] <= 0.0 => None,
        Some(b) => Some((pattern::fit(b, width, height, root.attr("preserveAspectRatio")), v2(b[2] as f32, b[3] as f32))),
        None => {
            let (w, h) = (length(root.attr("width")).unwrap_or(width), length(root.attr("height")).unwrap_or(height));
            (w > 0.0 && h > 0.0).then(|| (M::scale((width / w) as f32, (height / h) as f32), v2(w as f32, h as f32)))
        }
    }
}

/// A drawing's elements by their id (the first of each).
fn ids(root: &Element) -> HashMap<&str, &Element> {
    let mut all = Vec::new();
    root.descendants(&mut all);
    let mut ids: HashMap<&str, &Element> = HashMap::new();
    for e in all {
        if let Some(id) = e.attr("id") {
            ids.entry(id).or_insert(e);
        }
    }
    ids
}

/// As `render`, with how much of `MAX_INSTANCED` and of `MAX_PAINTED` the drawing took (`MAX_INSTANCED` when its
/// instances stopped there): for the tests of the budgets.
#[doc(hidden)]
pub fn render_with_budgets(svg: &str, width: u32, height: u32) -> Option<(Vec<u8>, (u32, u64))> {
    render_counted(svg, width, height, 0.0, 0.0, None)
}

fn render_counted(
    svg: &str,
    width: u32,
    height: u32,
    viewport_width: f64,
    viewport_height: f64,
    area: Option<[f64; 4]>,
) -> Option<(Vec<u8>, (u32, u64))> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    let drawing = bands::Drawing { root: load(svg)?, width, height, viewport_width, viewport_height, area, serial: bands::serial() };
    if let Some(drawn) = bands::drawn(&drawing, svg) {
        return Some(drawn);
    }
    let (mut rgba, spent) = render_rows(&drawing, 0..height as usize, None)?;
    bleed(width as usize, height as usize, &mut rgba);
    Some((rgba, spent))
}

/// Where the user space of `drawing`'s root lies in its pixels, and its viewport's size in user units; None when it shows
/// nothing.
fn placed(drawing: &bands::Drawing) -> Option<(M, (f64, f64))> {
    let bands::Drawing { ref root, width, height, viewport_width, viewport_height, area, .. } = *drawing;
    let (w, h) = (width as f64, height as f64);
    let boxed = view_box(root);
    let b = boxed.unwrap_or([
        0.0,
        0.0,
        length(root.attr("width")).unwrap_or(if viewport_width > 0.0 { viewport_width } else { w }),
        length(root.attr("height")).unwrap_or(if viewport_height > 0.0 { viewport_height } else { h }),
    ]);
    if b[2] <= 0.0 || b[3] <= 0.0 {
        return None;
    }
    // The view box into the pixels as preserveAspectRatio says (`pattern::aspect_fit`). An area past the box
    // (`render_area`): the view box into the box's CSS pixels, then that area of them stretched into the pixels, which have
    // its proportions.
    let (sx, sy, tx, ty) = match area {
        Some(a) => {
            let (kx, ky) = (w / (a[2] - a[0]), h / (a[3] - a[1]));
            let (vw, vh) = if viewport_width > 0.0 && viewport_height > 0.0 { (viewport_width, viewport_height) } else { (b[2], b[3]) };
            let (sx, sy, tx, ty) = match boxed {
                Some(b) => pattern::aspect_fit(b, vw, vh, root.attr("preserveAspectRatio")),
                None => (vw / b[2], vh / b[3], 0.0, 0.0),
            };
            (sx * kx, sy * ky, (tx - a[0]) * kx, (ty - a[1]) * ky)
        }
        // A picture without a view box fills what it is drawn in, whatever its preserveAspectRatio (Blink makes it one of its
        // size with `none`; Edge 159). An inline svg's size is its box's: the same to it.
        None if boxed.is_none() => (w / b[2], h / b[3], 0.0, 0.0),
        None => pattern::aspect_fit(b, w, h, root.attr("preserveAspectRatio")),
    };
    let view = M::new(sx as f32, 0.0, 0.0, sy as f32, (tx - b[0] * sx) as f32, (ty - b[1] * sy) as f32);
    Some((view, (b[2], b[3])))
}

/// The rows `rows` of `drawing` (the others left clear), or of them the pixels of `region`, and what it spent of the
/// instances' budgets.
fn render_rows(drawing: &bands::Drawing, rows: std::ops::Range<usize>, region: Option<Arc<again::Region>>) -> Option<(Vec<u8>, (u32, u64))> {
    let bands::Drawing { ref root, width, height, viewport_width, viewport_height, area, .. } = *drawing;
    let (w, h) = (width as f64, height as f64);
    let (view, units) = placed(drawing)?;
    let viewport = v2(units.0 as f32, units.1 as f32);
    let mut canvas = Canvas::new(width as usize, height as usize);
    canvas.raster.band = rows.clone();
    canvas.raster.region = region.clone();
    let msaa = root.attr("data-lily-msaa").is_some_and(|v| v.trim() == "4");
    canvas.raster.msaa = msaa;
    // Edge's GPU raster draws paths that are not convex with 4x MSAA: so does the engine, but for the form controls (the first
    // stroker's, tuned to Edge's pixels with the antialiased coverage). LF_SVG_MSAA=0 turns it off.
    let auto_msaa = root.attr("data-lily-stroke").map(str::trim) != Some("legacy") && std::env::var("LF_SVG_MSAA").map_or(true, |v| v != "0");
    canvas.auto_msaa = auto_msaa;
    let rules = rules(root);
    let ids = ids(root);
    let mut context = Context::new(root, &rules, &ids, (width as usize, height as usize), rows, drawing.serial);
    (context.msaa, context.auto_msaa, context.region) = (msaa, auto_msaa, region);
    // (An image's: of the size it says it has.)
    let (across, down) = match area {
        Some(a) => (a[2] - a[0], a[3] - a[1]),
        None if viewport_width > 0.0 && viewport_height > 0.0 => (viewport_width, viewport_height),
        None => (length(root.attr("width")).unwrap_or(units.0), length(root.attr("height")).unwrap_or(units.1)),
    };
    if across > 0.0 && down > 0.0 {
        context.pixels = ((w / across) as f32, (h / down) as f32);
    }
    context.draw(root, &Paint::initial(), &view, &mut canvas, viewport, 0, None);
    let spent = (context.instanced.get(), context.painted.get());
    Some((canvas.rgba, spent))
}

struct Context<'a> {
    rules: &'a [Rule],
    ids: &'a HashMap<&'a str, &'a Element>,
    /// The first stroker (stroke.rs): the form controls the hosts draw through the engine ask for it.
    legacy_stroke: bool,
    /// The document's svg element (a nested svg is a viewport of its own).
    root: &'a Element,
    /// The picture's size in pixels, and the rows of it drawn (`bands`).
    size: (usize, usize),
    /// How many of them a CSS pixel is, across and down.
    pixels: (f32, f32),
    band: std::ops::Range<usize>,
    /// The pixels drawn alone, where the picture is drawn again in part (`again`).
    region: Option<Arc<again::Region>>,
    /// Which drawing this is (`bands::Drawing::serial`).
    drawing: u64,
    /// The `image`s' pixels made for this drawing, by their href and size (`picture_pixels`).
    pictures: std::cell::RefCell<HashMap<(String, usize, usize), Option<PicturePixels>>>,
    /// What each mask, pattern and clip path inherits, by its place, once one is drawn (`inherited_by`).
    resource_paints: std::cell::OnceCell<HashMap<*const Element, Paint>>,
    /// What each text paints with, by its place, once a text's box is asked (`paint_of`).
    text_paints: std::cell::OnceCell<HashMap<*const Element, Paint>>,
    /// How deep in patterns and masks drawing is (a pattern drawing itself stops).
    nesting: std::cell::Cell<u32>,
    /// How deep in groups drawing is (`MAX_DRAWN_DEPTH`).
    drawn_depth: std::cell::Cell<u32>,
    /// How many instances (a `<use>`'s, a pattern's tile, a mask's content, a clip path's children) the element being
    /// drawn, counted or measured is in (0: none).
    in_instance: std::cell::Cell<u32>,
    /// How much instances took so far (`MAX_INSTANCED`).
    instanced: std::cell::Cell<u32>,
    /// How many pixels instances painted so far (`MAX_PAINTED`).
    painted: std::cell::Cell<u64>,
    /// data-lily-msaa="4" on the root: every layer drawn with Direct3D's four samples, as the canvas.
    msaa: bool,
    /// Paths that are not convex drawn with four samples (`Canvas::auto_msaa`).
    auto_msaa: bool,
}

type Shape = Vec<(Vec<V2>, bool)>;

/// Elements drawn only where something references them, or not at all.
fn is_unrendered(name: &str) -> bool {
    matches!(
        name,
        "defs"
            | "style"
            | "title"
            | "desc"
            | "metadata"
            | "clipPath"
            | "mask"
            | "pattern"
            | "symbol"
            | "linearGradient"
            | "radialGradient"
            | "filter"
            | "marker"
    )
}

/// Whether an element of a `switch` may be shown: `requiredExtensions` names none but those a browser has, and `systemLanguage`
/// English or French, the languages this engine speaks to its user in.
fn conditions_hold(e: &Element) -> bool {
    let extensions = e.attr("requiredExtensions").is_none_or(|names| {
        !names.trim().is_empty() && names.split_ascii_whitespace().all(|n| matches!(n, "http://www.w3.org/1999/xhtml" | "http://www.w3.org/1998/Math/MathML"))
    });
    let speaks = |tag: &str| matches!(tag.trim().split('-').next().map(str::to_ascii_lowercase).as_deref(), Some("en" | "fr"));
    extensions && e.attr("systemLanguage").is_none_or(|tags| tags.split(',').any(speaks))
}

fn is_container(name: &str) -> bool {
    matches!(name, "svg" | "g" | "a" | "switch")
}

impl<'a> Context<'a> {
    fn new(root: &'a Element, rules: &'a [Rule], ids: &'a HashMap<&'a str, &'a Element>, size: (usize, usize), band: std::ops::Range<usize>, drawing: u64) -> Context<'a> {
        Context {
            rules,
            ids,
            legacy_stroke: root.attr("data-lily-stroke").map(str::trim) == Some("legacy"),
            nesting: std::cell::Cell::new(0),
            drawn_depth: std::cell::Cell::new(0),
            in_instance: std::cell::Cell::new(0),
            instanced: std::cell::Cell::new(0),
            painted: std::cell::Cell::new(0),
            pictures: Default::default(),
            resource_paints: Default::default(),
            text_paints: Default::default(),
            root,
            size,
            pixels: (1.0, 1.0),
            drawing,
            band,
            region: None,
            msaa: false,
            auto_msaa: false,
        }
    }
}

impl Context<'_> {
    /// A layer of `width`×`height` pixels, sampled as the canvas is.
    fn canvas(&self, width: usize, height: usize) -> Canvas {
        let mut c = Canvas::new(width, height);
        // (A layer, the picture's size: the rows it is drawn of.)
        if (width, height) == self.size {
            c.raster.band = self.band.clone();
            c.raster.region = self.region.clone();
        }
        c.raster.msaa = self.msaa;
        c.auto_msaa = self.auto_msaa;
        c
    }

    /// One more element taken by an instance (none counted outside one); false past `MAX_INSTANCED`, when the instance
    /// stops there.
    fn instance(&self) -> bool {
        if self.in_instance.get() == 0 {
            return true;
        }
        let taken = self.instanced.get();
        if taken >= MAX_INSTANCED {
            return false;
        }
        self.instanced.set(taken + 1);
        true
    }

    /// A tile, a mask or a layer of `pixels` allocated, taken from `MAX_INSTANCED` in an instance (`PIXELS_PER_INSTANCED`
    /// an element; none counted outside one); false past it, when nothing is allocated.
    pub(crate) fn allocate(&self, pixels: usize) -> bool {
        if self.in_instance.get() == 0 {
            return true;
        }
        let cost = u32::try_from((pixels / PIXELS_PER_INSTANCED).max(1)).unwrap_or(u32::MAX);
        let taken = self.instanced.get();
        if taken.saturating_add(cost) > MAX_INSTANCED {
            self.instanced.set(MAX_INSTANCED);
            return false;
        }
        self.instanced.set(taken + cost);
        true
    }

    /// `pixels` of work in an instance taken from `MAX_INSTANCED` at `PIXELS_PER_INSTANCED` an element, over the element
    /// that does it (already counted: less than an element's worth costs nothing more); false past it, when the work is
    /// not done. None counted outside an instance.
    pub(crate) fn spend(&self, pixels: usize) -> bool {
        if self.in_instance.get() == 0 {
            return true;
        }
        let cost = u32::try_from(pixels / PIXELS_PER_INSTANCED).unwrap_or(u32::MAX);
        if cost == 0 {
            return true;
        }
        let taken = self.instanced.get();
        if taken.saturating_add(cost) > MAX_INSTANCED {
            self.instanced.set(MAX_INSTANCED);
            return false;
        }
        self.instanced.set(taken + cost);
        true
    }

    /// A fill, a stroke or a clip of `contours` (pixel space) rasterized on a canvas of `width`×`height`, in an instance:
    /// what the raster walks (their box on the canvas, at most the canvas, and their edges on each row it crosses) taken
    /// from `MAX_PAINTED`; false past it, when nothing is painted and the instances stop (`MAX_INSTANCED` spent too: fail
    /// closed). None counted outside an instance.
    pub(crate) fn paint_charge(&self, contours: &[Vec<V2>], width: usize, height: usize) -> bool {
        if self.in_instance.get() == 0 {
            return true;
        }
        let Some(reach) = Reach::of(contours, width, height) else { return true };
        let edges = contours.iter().map(Vec::len).sum::<usize>() as u64;
        let cost = (reach.pixels() as u64).saturating_add(edges.saturating_mul((reach.bottom - reach.top) as u64));
        let painted = self.painted.get();
        if painted.saturating_add(cost) > MAX_PAINTED {
            self.painted.set(MAX_PAINTED);
            self.instanced.set(MAX_INSTANCED);
            return false;
        }
        self.painted.set(painted + cost);
        true
    }

    /// `f` in an instance (a `<use>`'s, a pattern's tile, a mask's content, a clip path's children): what it draws,
    /// counts, measures or allocates is taken from `MAX_INSTANCED`.
    fn within_instance<T>(&self, f: impl FnOnce() -> T) -> T {
        self.in_instance.set(self.in_instance.get() + 1);
        let result = f();
        self.in_instance.set(self.in_instance.get() - 1);
        result
    }

    /// Draws `e` and what it holds, in `transform` (its parent's user space to the canvas), within `clip` when there is one.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, e: &Element, inherited: &Paint, transform: &M, canvas: &mut Canvas, viewport: V2, depth: u32, clip: Option<&Mask>) {
        if !self.instance() {
            return;
        }
        let name = e.name.as_str();
        if name == "use" {
            self.use_(e, inherited, transform, canvas, viewport, depth, clip);
            return;
        }
        if is_unrendered(name) {
            return;
        }
        let p = properties(e, self.rules);
        if get(&p, "display") == Some("none") {
            return;
        }
        let paint = inherited.with(&p);
        let local = match self.own_transform(e, &p, paint.font_size, viewport, || self.object_bbox(e, viewport, depth)) {
            Some(own) => own.then(transform),
            None => *transform,
        };
        let own = self.clip_within(&p, e, &local, viewport, &mut canvas.raster, clip, depth);
        let clip = own.as_ref().or(clip);
        let masked = self.mask_within(&p, e, &local, viewport, canvas, clip, depth);
        let clip = masked.as_ref().or(clip);
        if clip.is_some_and(Mask::is_empty) {
            return;
        }
        // Group opacity: a layer faded as a whole when the element paints more than once (Skia folds the alpha of a
        // layer holding a single draw into that draw, as the inherited opacity does).
        let opacity = number(get(&p, "opacity")).unwrap_or(1.0).clamp(0.0, 1.0);
        if let Some(mode) = get(&p, "mix-blend-mode").and_then(blend::Mode::of) {
            self.draw_blended(e, &p, inherited, &paint, &local, canvas, viewport, depth, clip, opacity, mode);
            return;
        }
        // A filter: the content drawn in a layer, filtered, then clipped, masked and faded.
        if let Some(filter) = get(&p, "filter").filter(|v| v.trim() != "none") {
            let mut faded = paint.clone();
            faded.opacity = inherited.opacity;
            if self.filtered(filter, e, &local, viewport, canvas, opacity, clip, depth, &mut |layer| {
                self.draw_content(e, &faded, &local, layer, viewport, depth, None)
            }) {
                return;
            }
        }
        if opacity < 1.0 && opacity > 0.0 && self.paints(e, &paint, depth) > 1 {
            if !self.allocate(canvas.width * canvas.height()) {
                return;
            }
            let mut faded = paint.clone();
            faded.opacity = inherited.opacity;
            let mut layer = self.canvas(canvas.width, canvas.height());
            self.draw_content(e, &faded, &local, &mut layer, viewport, depth, None);
            canvas.composite(&layer, opacity, clip);
            return;
        }
        self.draw_content(e, &paint, &local, canvas, viewport, depth, clip);
    }

    /// An element with a `mix-blend-mode` (Compositing 1 §5): drawn in a layer, which is mixed with what is under it here.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn draw_blended(
        &self, e: &Element, p: &[(String, String)], inherited: &Paint, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, depth: u32, clip: Option<&Mask>, opacity: f64, mode: blend::Mode,
    ) {
        if !self.allocate(canvas.width * canvas.height()) {
            return;
        }
        let mut faded = paint.clone();
        faded.opacity = inherited.opacity;
        let mut layer = self.canvas(canvas.width, canvas.height());
        let filter = get(p, "filter").filter(|v| v.trim() != "none");
        if !filter.is_some_and(|filter| {
            self.filtered(filter, e, local, viewport, &mut layer, 1.0, None, depth, &mut |inner| self.draw_content(e, &faded, local, inner, viewport, depth, None))
        }) {
            self.draw_content(e, &faded, local, &mut layer, viewport, depth, None);
        }
        canvas.composite_as(&layer, opacity, clip, Some(mode));
    }

    /// How many times an element paints (0, 1, or 2 for more): each shape's fill and stroke, each text's, through
    /// groups and uses.
    fn paints(&self, e: &Element, paint: &Paint, depth: u32) -> u32 {
        if depth > 16 || !self.instance() {
            return 2;
        }
        let name = e.name.as_str();
        if is_container(name) {
            return self.children_paints(self.shown(e), paint, depth).min(2);
        }
        if name == "use" {
            let href = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim).unwrap_or("");
            let Some(&target) = href.strip_prefix('#').and_then(|h| self.ids.get(h)) else { return 0 };
            if target.name == "symbol" || target.name == "svg" {
                return self.within_instance(|| self.children_paints(&target.children, &paint.with(&properties(target, self.rules)), depth).min(2));
            }
            let p = properties(target, self.rules);
            return self.within_instance(|| self.paints(target, &paint.with(&p), depth + 1));
        }
        if !paint.visible {
            return 0;
        }
        if name == "image" {
            return 1;
        }
        let fills = name != "line" && solid(&paint.fill, &paint.color).is_some() || paint.fill.trim().starts_with("url(");
        let strokes = paint.stroke_width > 0.0 && (solid(&paint.stroke, &paint.color).is_some() || paint.stroke.trim().starts_with("url("));
        u32::from(fills) + u32::from(strokes) + 2 * u32::from(paint.markers.iter().any(Option::is_some))
    }

    /// What a container shows of what it holds: all of it, and of a `switch` its first child whose conditions hold (SVG 2 §5.9).
    fn shown<'e>(&self, e: &'e Element) -> &'e [Element] {
        if e.name != "switch" {
            return &e.children;
        }
        let first = e.children.iter().position(|child| !matches!(child.name.as_str(), "title" | "desc" | "metadata" | "style") && conditions_hold(child));
        first.map_or(&[], |k| &e.children[k..=k])
    }

    /// How many times `children` paint (`paints`), counted until two.
    fn children_paints(&self, children: &[Element], paint: &Paint, depth: u32) -> u32 {
        let mut n = 0;
        for child in children {
            if is_unrendered(&child.name) && child.name != "use" {
                continue;
            }
            let p = properties(child, self.rules);
            if get(&p, "display") == Some("none") {
                continue;
            }
            n += self.paints(child, &paint.with(&p), depth + 1);
            if n > 1 {
                break;
            }
        }
        n
    }

    /// Draws what `e` is (a group's children, a text, a shape's fill and stroke) with its paint resolved.
    ///
    /// A group level of the recursion (`draw`, then this, `MAX_DRAWN_DEPTH` deep): what only a nested svg's viewport or a
    /// shape needs is worked out in functions of their own (`nested_viewport`, `draw_shape`), never inlined here, and the
    /// paint is not copied, so that every level's frame stays small. An unoptimised build keeps every local of a function
    /// in its frame: with them here this one took 4.7 KB, and 256 levels about 1.6 MiB with `draw`'s, past a thread of
    /// 1 MiB; now 0.55 KB, and 256 levels with a blurred leaf about 590 KiB.
    #[allow(clippy::too_many_arguments)]
    fn draw_content(&self, e: &Element, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, depth: u32, clip: Option<&Mask>) {
        let name = e.name.as_str();
        if name == "svg" && !std::ptr::eq(e, self.root) {
            let Some((inner, inner_viewport, own)) = self.nested_viewport(e, local, viewport, canvas, clip) else { return };
            let clip = own.as_ref().or(clip);
            if self.drawn_depth.get() >= MAX_DRAWN_DEPTH {
                return;
            }
            self.drawn_depth.set(self.drawn_depth.get() + 1);
            for child in &e.children {
                self.draw(child, paint, &inner, canvas, inner_viewport, depth, clip);
            }
            self.drawn_depth.set(self.drawn_depth.get() - 1);
            return;
        }
        if is_container(name) {
            if self.drawn_depth.get() >= MAX_DRAWN_DEPTH {
                return;
            }
            self.drawn_depth.set(self.drawn_depth.get() + 1);
            for child in self.shown(e) {
                self.draw(child, paint, local, canvas, viewport, depth, clip);
            }
            self.drawn_depth.set(self.drawn_depth.get() - 1);
            return;
        }
        if name == "text" {
            self.text(e, paint, local, canvas, viewport, clip);
            return;
        }
        if name == "image" {
            self.image(e, paint, local, canvas, viewport, clip);
            return;
        }
        self.draw_shape(e, paint, local, canvas, viewport, clip);
    }

    /// An `image` (SVG 2 §12.3): the picture its href names, as the caller's `with_images` gives it (none: nothing
    /// drawn), placed in its x, y, width and height (auto: the picture's own size, or its ratio by the other one) as its
    /// preserveAspectRatio says, cut to that area.
    fn image(&self, e: &Element, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) {
        if !paint.visible {
            return;
        }
        let Some(href) = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim).filter(|h| !h.is_empty()) else { return };
        let Some(picture) = IMAGES.with(|r| r.borrow().as_ref().and_then(|r| r(href))) else { return };
        let natural = match &picture {
            Picture::Pixels(iw, ih, _) => Some((*iw as f64, *ih as f64)),
            Picture::Svg(text) => natural_size(text),
        };
        let Some([x, y, w, h]) = image_box(e, viewport, natural) else { return };
        // (An SVG with no size nor view box fills the box.)
        let (iw, ih) = natural.filter(|n| n.0 > 0.0 && n.1 > 0.0).unwrap_or((w, h));
        let (sx, sy, tx, ty) = pattern::aspect_fit([0.0, 0.0, iw, ih], w, h, e.attr("preserveAspectRatio"));
        // The canvas's pixels the whole picture covers, along each of its axes, then its pixels to the canvas's.
        let across = iw * sx * (local.m11 as f64).hypot(local.m12 as f64);
        let down = ih * sy * (local.m21 as f64).hypot(local.m22 as f64);
        let Some((pw, ph, rgba)) = self.picture_pixels(href, &picture, (iw, ih), across, down) else { return };
        let placed = gradient::D6 { a: iw * sx / pw as f64, b: 0.0, c: 0.0, d: ih * sy / ph as f64, e: x + tx, f: y + ty }
            .then(&gradient::D6::from(local));
        let Some(inverse) = placed.inverse() else { return };
        // Its area: the picture's, cut to the element's box (a slice reaches past it).
        let (left, top) = ((x + tx).max(x), (y + ty).max(y));
        let (right, bottom) = ((x + tx + iw * sx).min(x + w), (y + ty + ih * sy).min(y + h));
        if right <= left || bottom <= top {
            return;
        }
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let contour: Vec<V2> = corners.iter().map(|&(px, py)| local.apply(v2(px as f32, py as f32))).collect();
        let Some(mut shader) = pattern::PatternShader::picture(rgba, pw, ph, inverse) else { return };
        let contours = vec![contour];
        shader.keep(&contours[0], canvas.width, canvas.height(), self.drawing);
        if !self.paint_charge(&contours, canvas.width, canvas.height()) {
            return;
        }
        canvas.analytic = true;
        canvas.paint(&contours, false, &Source::Pattern(shader), paint.opacity, clip);
        canvas.analytic = false;
    }

    /// Where an `image` is, in its user space (its picture's own size where it says none).
    fn image_area(&self, e: &Element, viewport: V2) -> Option<[f32; 4]> {
        let natural = || {
            let href = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim).filter(|h| !h.is_empty())?;
            match IMAGES.with(|r| r.borrow().as_ref().and_then(|r| r(href)))? {
                Picture::Pixels(w, h, _) => Some((w as f64, h as f64)),
                Picture::Svg(text) => natural_size(&text),
            }
        };
        let [x, y, w, h] = image_box(e, viewport, None).or_else(|| image_box(e, viewport, natural()))?;
        Some([x as f32, y as f32, (x + w) as f32, (y + h) as f32])
    }

    /// The pixels `image` samples for `picture` covering `across` by `down` pixels of the canvas: another SVG drawn at that
    /// size (its own `image`s left out: Chromium loads none from an image but data: ones), a raster halved until it is
    /// less than twice as large (Skia's mipmaps: one sampled bilinearly from far more pixels sparkles). Each is made once
    /// a size and a drawing, and `MAX_PICTURES` of them at most: a `use` may show one picture at any number of sizes.
    fn picture_pixels(&self, href: &str, picture: &Picture, natural: (f64, f64), across: f64, down: f64) -> Option<PicturePixels> {
        const MAX_PICTURES: usize = 64;
        const MAX_SIDE: f64 = 4096.0;
        if !(across.is_finite() && down.is_finite()) || across <= 0.0 || down <= 0.0 {
            return None;
        }
        let (w, h, halvings) = match picture {
            Picture::Svg(_) => (across.round().clamp(1.0, MAX_SIDE) as usize, down.round().clamp(1.0, MAX_SIDE) as usize, 0),
            Picture::Pixels(w, h, rgba) => {
                if *w == 0 || *h == 0 || rgba.len() < w * h * 4 {
                    return None;
                }
                let (mut pw, mut ph, mut n) = (*w, *h, 0);
                while pw > 1 && ph > 1 && (pw / 2) as f64 >= across && (ph / 2) as f64 >= down {
                    (pw, ph, n) = (pw / 2, ph / 2, n + 1);
                }
                if n == 0 {
                    return Some((*w, *h, rgba.clone()));
                }
                (pw, ph, n)
            }
        };
        let key = (href.to_string(), w, h);
        if let Some(made) = self.pictures.borrow().get(&key) {
            return made.clone();
        }
        if self.pictures.borrow().len() >= MAX_PICTURES || !self.allocate(w * h) {
            return None;
        }
        let made = match picture {
            Picture::Svg(text) => with_images(Box::new(|_| None), || render_in(text, w as u32, h as u32, natural.0, natural.1)).map(|rgba| (w, h, rgba.into())),
            Picture::Pixels(pw, ph, rgba) => Some(level(*pw, *ph, rgba, halvings)),
        };
        self.pictures.borrow_mut().insert(key, made.clone());
        made
    }

    /// The viewport a nested svg makes (`nested_viewport`): the map of its content's units into its parent's user space, its
    /// size in them, and the corners of its box there when it cuts what it holds; None when it draws nothing.
    fn viewport_of(&self, e: &Element, p: &[(String, String)], viewport: V2) -> Option<(M, V2, Option<[V2; 4]>)> {
        let (vw, vh) = (viewport.x as f64, viewport.y as f64);
        let size = |name: &str, of: f64, default: f64| -> f64 {
            if let Some(styled) = geometry(p, name) {
                return css_transform::length(styled, Some(of), Paint::initial().font_size).unwrap_or(default);
            }
            match e.attr(name).map(str::trim) {
                Some(t) if t.ends_with('%') => number(Some(t)).map_or(default, |f| f * of),
                Some(t) => length(Some(t)).unwrap_or(default),
                None => default,
            }
        };
        let (x, y, w, h) = (size("x", vw, 0.0), size("y", vh, 0.0), size("width", vw, vw), size("height", vh, vh));
        // An empty view box disables rendering (Blink's SVGContainerPainter::Paint, svg_container_painter.cc).
        if !(w > 0.0 && h > 0.0) || view_box(e).is_some_and(empty_view_box) {
            return None;
        }
        let corner = M::translation(x as f32, y as f32);
        let (inner, inner_viewport) = match view_box(e).filter(|b| b[2] > 0.0 && b[3] > 0.0) {
            Some(b) => (pattern::fit(b, w, h, e.attr("preserveAspectRatio")).then(&corner), v2(b[2] as f32, b[3] as f32)),
            None => (corner, v2(w as f32, h as f32)),
        };
        let visible = matches!(get(p, "overflow").or_else(|| e.attr("overflow")).map(str::trim), Some("visible") | Some("auto"));
        let rect = [v2(x as f32, y as f32), v2((x + w) as f32, y as f32), v2((x + w) as f32, (y + h) as f32), v2(x as f32, (y + h) as f32)];
        Some((inner, inner_viewport, (!visible).then_some(rect)))
    }

    /// A nested svg (SVG 2 §5.1.2): a viewport at x, y of its width and height (100 % by default), its view box fitted in
    /// it, what overflows it clipped unless overflow is visible. The transform and the viewport its children are drawn in,
    /// and its own clip (intersected with `clip`; none when its overflow is visible); None when it draws nothing. Out of
    /// `draw_content`, whose frame every group level keeps.
    #[inline(never)]
    fn nested_viewport(&self, e: &Element, local: &M, viewport: V2, canvas: &mut Canvas, clip: Option<&Mask>) -> Option<(M, V2, Option<Mask>)> {
        let (fit, inner_viewport, cut) = self.viewport_of(e, &properties(e, self.rules), viewport)?;
        let inner = fit.then(local);
        let Some(rect) = cut else { return Some((inner, inner_viewport, None)) };
        Some((inner, inner_viewport, self.cut_to(&rect, local, canvas, clip)?))
    }

    /// What a box of `local`'s units (its corners in turn, the first the least) cuts, within `clip`: Some(None) when that is
    /// nothing on the canvas; None when no more may be drawn.
    #[inline(never)]
    fn cut_to(&self, rect: &[V2; 4], local: &M, canvas: &mut Canvas, clip: Option<&Mask>) -> Option<Option<Mask>> {
        let contour: Vec<Vec<V2>> = vec![rect.iter().map(|&c| local.apply(c)).collect()];
        // An upright box around the whole canvas cuts nothing.
        let (from, to) = (contour[0][0], contour[0][2]);
        if local.m12 == 0.0
            && local.m21 == 0.0
            && from.x.min(to.x) <= 0.0
            && from.y.min(to.y) <= 0.0
            && from.x.max(to.x) >= canvas.width as f32
            && from.y.max(to.y) >= canvas.height() as f32
        {
            return Some(None);
        }
        // The clip rasterized, taken from MAX_PAINTED as a fill (the audit of 2026-11-26, E-1-ter: an svg in each instance
        // of a fan, 215 s at 512 px).
        if !self.paint_charge(&contour, canvas.width, canvas.height()) {
            return None;
        }
        let mut mask = Mask::around(contour.iter().flatten(), canvas.width, canvas.height());
        canvas.raster.rows(&contour, false, 0..usize::MAX, |row, left, coverage| {
            for (x, &covered) in (left..).zip(coverage.iter()) {
                if let Some(v) = mask.get_mut(x, row) {
                    *v = covered.min(1.0);
                }
            }
        });
        let own = match clip {
            Some(o) => mask.intersect(o),
            None => mask,
        };
        Some(Some(own))
    }

    /// Draws a shape's fill and stroke. Out of `draw_content`, whose frame every group level keeps.
    #[inline(never)]
    fn draw_shape(&self, e: &Element, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) {
        if !paint.visible {
            return;
        }
        let name = e.name.as_str();
        let p = properties(e, self.rules);
        let Some(shape) = shape(e, &p, viewport, local.stretch()) else { return };
        // A rect, a circle or an ellipse is drawn with the analytic coverage (Blink's drawRect, drawRRect, drawOval), a dashed
        // stroke excepted (a path).
        let analytic = matches!(name, "rect" | "circle" | "ellipse");
        let dashed = !stroke::dash_array(&paint.dash_array, paint.font_size).is_empty();
        let bbox = points_bbox(&shape);
        for turn in paint.order {
            let drawn = match turn {
                0 => name == "line" || self.fill_shape(&shape, analytic, bbox, paint, local, canvas, viewport, clip),
                1 => self.stroke_shape(e, &shape, analytic && !dashed, bbox, paint, local, canvas, viewport, clip),
                _ => {
                    if paint.markers.iter().any(Option::is_some) {
                        self.draw_markers(e, &p, paint, local, canvas, viewport, clip);
                    }
                    true
                }
            };
            if !drawn {
                return;
            }
        }
    }

    /// False when no more may be drawn (`paint_charge`).
    #[allow(clippy::too_many_arguments)]
    fn fill_shape(&self, shape: &Shape, analytic: bool, bbox: Option<[f32; 4]>, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) -> bool {
        let Some(fill) = self.source(&paint.fill, paint, bbox, local, viewport) else { return true };
        let contours: Vec<Vec<V2>> = shape.iter().map(|(points, _)| points.iter().map(|&p| local.apply(p)).collect::<Vec<V2>>()).filter(|c| c.len() >= 3).collect();
        if !self.paint_charge(&contours, canvas.width, canvas.height()) {
            return false;
        }
        canvas.analytic = analytic;
        canvas.paint(&contours, paint.even_odd, &fill, paint.fill_opacity * paint.opacity, clip);
        canvas.analytic = false;
        true
    }

    /// False when no more may be drawn (`paint_charge`).
    #[allow(clippy::too_many_arguments)]
    fn stroke_shape(&self, e: &Element, shape: &Shape, analytic: bool, bbox: Option<[f32; 4]>, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) -> bool {
        if paint.stroke_width <= 0.0 {
            return true;
        }
        let Some(stroke) = self.source(&paint.stroke, paint, bbox, local, viewport) else { return true };
        let outline = self.stroke_outline(e, shape, paint, local);
        if !self.paint_charge(&outline, canvas.width, canvas.height()) {
            return false;
        }
        canvas.analytic = analytic;
        canvas.paint(&outline, false, &stroke, paint.stroke_opacity * paint.opacity, clip);
        canvas.analytic = false;
        true
    }

    /// A shape's stroke on the canvas: what it covers.
    fn stroke_outline(&self, e: &Element, shape: &Shape, paint: &Paint, local: &M) -> Vec<Vec<V2>> {
        let scale = ((local.m11 * local.m22 - local.m12 * local.m21).abs() as f64).sqrt();
        if self.legacy_stroke {
            // The first stroker (the form controls): butt caps, round joins, widened on the canvas.
            let half = (paint.stroke_width * scale / 2.0) as f32;
            let mut outline: Vec<Vec<V2>> = Vec::new();
            for (points, closed) in shape {
                let device: Vec<V2> = points.iter().map(|&p| local.apply(p)).collect();
                let n = device.len();
                let segments = if *closed { n } else { n.saturating_sub(1) };
                for i in 0..segments {
                    outline.push(clockwise(segment(device[i], device[(i + 1) % n], half)));
                }
                // Round joins between the segments.
                let (from, to) = if *closed { (0, n) } else { (1, n.saturating_sub(1)) };
                for &point in device.iter().take(to).skip(from) {
                    outline.push(clockwise(disc(point, half)));
                }
            }
            return outline;
        }
        // (`non-scaling-stroke`: widened in the page's pixels, SVG 2 §8.13, then taken to the canvas's.)
        let mut shape = std::borrow::Cow::Borrowed(shape);
        let (mut to_canvas, mut pixel) = (*local, if scale > 0.0 { (1.0 / scale) as f32 } else { 1.0 });
        if paint.fixed_stroke {
            let (across, down) = self.pixels;
            let page = local.then(&M::scale(1.0 / across, 1.0 / down));
            shape = std::borrow::Cow::Owned(shape.iter().map(|(points, closed)| (points.iter().map(|&p| page.apply(p)).collect(), *closed)).collect());
            (to_canvas, pixel) = (M::scale(across, down), 1.0 / across.max(down));
        }
        let mut dashes = stroke::dash_array(&paint.dash_array, paint.font_size);
        let mut dash_offset = paint.dash_offset as f32;
        // (Its author's own measure of its length, which its dashes are in (SVG 2 §9.6.1): a line drawn little by little
        // by a script has a `pathLength` of 1 or 1000, whatever it is long.)
        if !dashes.is_empty()
            && let Some(said) = length(e.attr("pathLength")).filter(|&l| l > 0.0 && l.is_finite())
        {
            let ratio = stroke::long(&shape) / said as f32;
            dashes.iter_mut().for_each(|d| *d *= ratio);
            dash_offset *= ratio;
        }
        let style = stroke::Style {
            width: paint.stroke_width as f32,
            cap: paint.cap,
            join: paint.join,
            miter_limit: paint.miter_limit as f32,
            dashes: &dashes,
            dash_offset,
            pixel,
        };
        stroke::outline(&shape, &style).into_iter().map(|c| c.into_iter().map(|p| to_canvas.apply(p)).collect()).collect()
    }

    /// A fill or stroke for an element whose box is `bbox` (its user space) drawn in `local`; None for none. A url names a
    /// gradient (with no stop it paints nothing); else, or when the gradient cannot paint this element (objectBoundingBox
    /// on a box with no width or height), the fallback colour after the url, else nothing (as Chromium).
    fn source(&self, value: &str, paint: &Paint, bbox: Option<[f32; 4]>, local: &M, viewport: V2) -> Option<Source> {
        let context = if value.trim().starts_with("context-") { Some(paint.in_context(value)) } else { None };
        let value = context.as_deref().unwrap_or(value).trim();
        if let Some((id, fallback)) = url_reference(value) {
            let fallback = || if fallback.is_empty() { None } else { solid(fallback, &paint.color).map(Source::Solid) };
            if let Some(&g) = self.ids.get(id)
                && matches!(g.name.as_str(), "linearGradient" | "radialGradient")
            {
                return match gradient::resolve(g, self.ids, self.rules, &paint.color, viewport) {
                    gradient::Resolved::None => None,
                    gradient::Resolved::Solid(c) => Some(Source::Solid(c)),
                    gradient::Resolved::Gradient(g) => g.shader(bbox, local).map(Source::Gradient).or_else(fallback),
                };
            }
            if let Some(&pattern) = self.ids.get(id)
                && pattern.name == "pattern"
            {
                return self.pattern(pattern, bbox, local, viewport).map(Source::Pattern).or_else(fallback);
            }
            return fallback();
        }
        solid(value, &paint.color).map(Source::Solid)
    }

    /// The clip `e` is drawn within when it has a clip-path of its own: that clip path's mask, intersected with the clip
    /// around it. None when it has none, or names no clipPath (Chromium then draws it unclipped).
    #[allow(clippy::too_many_arguments)]
    fn clip_within(
        &self,
        p: &[(String, String)],
        e: &Element,
        local: &M,
        viewport: V2,
        raster: &mut Raster,
        outer: Option<&Mask>,
        depth: u32,
    ) -> Option<Mask> {
        let value = get(p, "clip-path")?.trim();
        if value == "none" {
            return None;
        }
        let own = self.clip_mask(value, e, local, viewport, raster, depth)?;
        Some(match outer {
            Some(o) => own.intersect(o),
            None => own,
        })
    }

    /// What a mask, a pattern, a marker or a clip path inherits: its own ancestors' paint, not that of the element it is on (CSS
    /// Masking 1 §7.1, SVG 2 §13.2; stripe.com's sign-in button, its words cut out by a mask, inherits the page's font
    /// and was in Times). Its ancestors' opacity is not its own.
    fn inherited_by(&self, resource: &Element) -> Paint {
        let paints = self.resource_paints.get_or_init(|| {
            let mut paints = HashMap::new();
            let mut walk = vec![(self.root, Paint::initial())];
            while let Some((e, around)) = walk.pop() {
                let own = Paint { opacity: 1.0, ..around.with(&properties(e, self.rules)) };
                for child in e.children.iter().filter(|c| !c.children.is_empty()) {
                    if matches!(child.name.as_str(), "mask" | "pattern" | "clipPath" | "marker") {
                        paints.insert(child as *const Element, own.clone());
                    }
                    walk.push((child, own.clone()));
                }
            }
            paints
        });
        paints.get(&(resource as *const Element)).cloned().unwrap_or_else(Paint::initial)
    }

    /// What a text paints with where it stands, its font above all: its box (`object_bbox`) is asked by a filter, a clip path
    /// or a transformation that has no paint at hand.
    fn paint_of(&self, text: &Element) -> Paint {
        let paints = self.text_paints.get_or_init(|| {
            let mut paints = HashMap::new();
            let mut walk = vec![(self.root, Paint::initial())];
            while let Some((e, around)) = walk.pop() {
                let own = around.with(&properties(e, self.rules));
                if e.name == "text" {
                    paints.insert(e as *const Element, own);
                } else {
                    walk.extend(e.children.iter().filter(|c| c.name == "text" || !c.children.is_empty()).map(|c| (c, own.clone())));
                }
            }
            paints
        });
        paints.get(&(text as *const Element)).cloned().unwrap_or_else(Paint::initial)
    }

    /// The mask of `clip-path: url(#id)` (CSS Masking 1 §6) on `e`, drawn in `local`: the union of the clipPath's children's
    /// geometry (shapes, texts, and uses of them; neither fill nor stroke, `clip-rule` for the winding), each within its own
    /// clip-path; in `e`'s user space, or in its bounding box for clipPathUnits="objectBoundingBox"; the clipPath's
    /// `transform` around that; intersected with the clipPath's own clip-path. None when `value` names no clipPath.
    fn clip_mask(&self, value: &str, e: &Element, local: &M, viewport: V2, raster: &mut Raster, depth: u32) -> Option<Mask> {
        let (id, _) = url_reference(value)?;
        let &clip = self.ids.get(id)?;
        if clip.name != "clipPath" || depth > 16 {
            return None;
        }
        let cp = properties(clip, self.rules);
        let rule = self.inherited_by(clip).with(&cp);
        let mut space = match self.own_transform(clip, &cp, rule.font_size, viewport, || None) {
            Some(own) => own.then(local),
            None => *local,
        };
        if clip.attr("clipPathUnits").map(str::trim) == Some("objectBoundingBox") {
            match self.object_bbox(e, viewport, depth).filter(|b| b[2] > b[0] && b[3] > b[1]) {
                Some(b) => space = M::new(b[2] - b[0], 0.0, 0.0, b[3] - b[1], b[0], b[1]).then(&space),
                None => return Some(Mask::empty()),
            }
        }
        // Each child's outline on the canvas, its winding rule and its own clip: an instance (`MAX_INSTANCED`).
        let mut pieces: Vec<(Vec<Vec<V2>>, bool, Option<Mask>)> = Vec::new();
        self.within_instance(|| self.clip_pieces(clip, &rule, &space, viewport, raster, depth, &mut pieces));
        if !self.allocate(raster.width * raster.height) {
            return Some(Mask::empty());
        }
        let mut mask = Mask::around(pieces.iter().flat_map(|p| p.0.iter().flatten()), raster.width, raster.height);
        for (contours, even_odd, child_clip) in &pieces {
            raster.rows(contours, *even_odd, mask.y0..mask.y1, |row, left, coverage| {
                let (from, to) = (left.max(mask.x0), (left + coverage.len()).min(mask.x1));
                if from >= to {
                    return;
                }
                let coverage = &coverage[from - left..to - left];
                let line = mask.row_mut(row, from..to);
                match child_clip {
                    None => {
                        for (&covered, v) in coverage.iter().zip(line) {
                            let c = covered.min(1.0);
                            *v = *v + c - *v * c;
                        }
                    }
                    Some(m) => {
                        for ((x, &covered), v) in (from..).zip(coverage).zip(line) {
                            let c = covered.min(1.0) * m.at(x, row);
                            *v = *v + c - *v * c;
                        }
                    }
                }
            });
        }
        if let Some(nested) = self.clip_within(&cp, e, local, viewport, raster, None, depth + 1) {
            mask = mask.intersect(&nested);
        }
        Some(mask)
    }

    /// A clip path's children, each its outline on the canvas, its winding rule and its own clip, until the instances
    /// stop (`instance`).
    #[allow(clippy::too_many_arguments)]
    fn clip_pieces(&self, clip: &Element, rule: &Paint, space: &M, viewport: V2, raster: &mut Raster, depth: u32, pieces: &mut Vec<(Vec<Vec<V2>>, bool, Option<Mask>)>) {
        let space = *space;
        for child in &clip.children {
            if !self.instance() {
                break;
            }
            let p = properties(child, self.rules);
            if get(&p, "display") == Some("none") {
                continue;
            }
            let mut own = rule.with(&p);
            let mut at = match self.own_transform(child, &p, own.font_size, viewport, || self.object_bbox(child, viewport, depth + 1)) {
                Some(own) => own.then(&space),
                None => space,
            };
            let mut target = child;
            if child.name == "use" {
                let Some(used) = self.clip_use(child, &own, &at, viewport, depth) else { continue };
                (target, own, at) = used;
            }
            if !own.visible {
                continue;
            }
            let contours: Vec<Vec<V2>> = if target.name == "text" {
                // (Its glyphs wound as they are drawn, whatever `clip-rule` says.)
                own.clip_even_odd = false;
                self.text_outlines(target, &own, &at, viewport)
            } else {
                // (A use's target has its own properties.)
                let of_target = (target.name != child.name).then(|| properties(target, self.rules));
                let Some(shape) = shape(target, of_target.as_deref().unwrap_or(&p), viewport, at.stretch()).filter(|_| target.name != "line") else { continue };
                shape.iter().map(|(points, _)| points.iter().map(|&p| at.apply(p)).collect::<Vec<V2>>()).filter(|c| c.len() >= 3).collect()
            };
            if contours.is_empty() {
                continue;
            }
            let child_clip = self.clip_within(&p, target, &at, viewport, raster, None, depth + 1);
            pieces.push((contours, own.clip_even_odd, child_clip));
        }
    }

    /// A `use` in a clip path (`clip_pieces`), with the paint `own` and the transformation `at` it has: what it uses,
    /// with its paint and its transformation; none when it uses nothing or something not displayed.
    fn clip_use(&self, child: &Element, own: &Paint, at: &M, viewport: V2, depth: u32) -> Option<(&Element, Paint, M)> {
        let href = child.attr("href").or_else(|| child.attr("xlink:href")).map(str::trim).unwrap_or("");
        let &target = href.strip_prefix('#').and_then(|h| self.ids.get(h))?;
        let tp = properties(target, self.rules);
        if get(&tp, "display") == Some("none") {
            return None;
        }
        let own = own.with(&tp);
        let mut at = used_at(child).then(at);
        if let Some(own) = self.own_transform(target, &tp, own.font_size, viewport, || self.object_bbox(target, viewport, depth + 1)) {
            at = own.then(&at);
        }
        Some((target, own, at))
    }

    /// The bounding box of `e`'s geometry in its user space (SVG 2 §8.10: no stroke; a container's children's boxes in its
    /// space; a text's glyphs' cells), None when it has none. (Of a viewport, an svg or a symbol: of what it holds, in its
    /// view box's units, of `viewport`'s size.)
    fn object_bbox(&self, e: &Element, viewport: V2, depth: u32) -> Option<[f32; 4]> {
        if depth > 16 || !self.instance() {
            return None;
        }
        if is_container(&e.name) || e.name == "symbol" {
            let mut b: Option<[f32; 4]> = None;
            for child in &e.children {
                if let Some(c) = self.child_bbox(child, viewport, depth + 1) {
                    b = Some(b.map_or(c, |b| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[2]), b[3].max(c[3])]));
                }
            }
            return b;
        }
        if e.name == "use" {
            let target = self.used(e)?;
            if target.name == "symbol" || target.name == "svg" {
                let (fit, inner) = self.used_viewport(e, target, viewport)?;
                let b = self.within_instance(|| self.object_bbox(target, inner, depth + 1))?;
                return through(&fit, b);
            }
            return self.within_instance(|| self.child_bbox(target, viewport, depth + 1));
        }
        if e.name == "text" {
            return self.text_bbox(e, &self.paint_of(e), viewport);
        }
        points_bbox(&shape(e, &properties(e, self.rules), viewport, 1.0)?)
    }

    /// A child's box in its parent's user space: its own box through its transform (a use's x and y too).
    fn child_bbox(&self, e: &Element, viewport: V2, depth: u32) -> Option<[f32; 4]> {
        if is_unrendered(&e.name) && e.name != "symbol" {
            return None;
        }
        let p = properties(e, self.rules);
        if get(&p, "display") == Some("none") {
            return None;
        }
        // (A nested svg's content is in its view box's units.)
        let mut b = if e.name == "svg" {
            let (fit, inner, _) = self.viewport_of(e, &p, viewport)?;
            through(&fit, self.object_bbox(e, inner, depth)?)?
        } else {
            self.object_bbox(e, viewport, depth)?
        };
        let own = self.own_transform(e, &p, Paint::initial().font_size, viewport, || Some(b));
        if e.name == "use" {
            b = through(&used_at(e), b)?;
        }
        match own {
            Some(own) => through(&own, b),
            None => Some(b),
        }
    }

    /// What a `use` names, when the drawing has it.
    fn used(&self, e: &Element) -> Option<&Element> {
        let href = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim).unwrap_or("");
        href.strip_prefix('#').and_then(|h| self.ids.get(h)).copied()
    }

    /// The viewport a `use` makes of the symbol or the svg it names (`use_content`): the map of its content's units, past
    /// the use's own x and y, and its size in them; None when it shows nothing.
    fn used_viewport(&self, e: &Element, target: &Element, viewport: V2) -> Option<(M, V2)> {
        let width = length(e.attr("width")).or_else(|| length(target.attr("width"))).unwrap_or(viewport.x as f64);
        let height = length(e.attr("height")).or_else(|| length(target.attr("height"))).unwrap_or(viewport.y as f64);
        match view_box(target) {
            Some(b) if empty_view_box(b) => None,
            Some(b) if b[2] > 0.0 && b[3] > 0.0 => {
                (width > 0.0 && height > 0.0).then(|| (pattern::fit(b, width, height, target.attr("preserveAspectRatio")), v2(b[2] as f32, b[3] as f32)))
            }
            _ => Some((IDENTITY, viewport)),
        }
    }

    /// `<use href="#id">` (SVG 2 §5.6): its target drawn at x, y with the use's paint inherited; a symbol (or an svg) as a
    /// viewport of the use's width and height (100% of the viewport without them), its view box contained and centred in
    /// it (or stretched for preserveAspectRatio none). A use of something that uses it back is not followed.
    #[allow(clippy::too_many_arguments)]
    fn use_(&self, e: &Element, inherited: &Paint, transform: &M, canvas: &mut Canvas, viewport: V2, depth: u32, clip: Option<&Mask>) {
        let href = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim);
        let Some(href) = href.filter(|h| h.len() > 1 && h.starts_with('#')) else { return };
        if depth > 16 {
            return;
        }
        let Some(&target) = self.ids.get(&href[1..]) else { return };
        let p = properties(e, self.rules);
        if get(&p, "display") == Some("none") {
            return;
        }
        let paint = inherited.with(&p);
        let mut local = match self.own_transform(e, &p, paint.font_size, viewport, || self.object_bbox(e, viewport, depth)) {
            Some(own) => own.then(transform),
            None => *transform,
        };
        local = used_at(e).then(&local);
        let own = self.clip_within(&p, e, &local, viewport, &mut canvas.raster, clip, depth);
        let clip = own.as_ref().or(clip);
        let masked = self.mask_within(&p, e, &local, viewport, canvas, clip, depth);
        let clip = masked.as_ref().or(clip);
        if clip.is_some_and(Mask::is_empty) {
            return;
        }
        let opacity = number(get(&p, "opacity")).unwrap_or(1.0).clamp(0.0, 1.0);
        if opacity < 1.0 && opacity > 0.0 && self.paints(e, &paint, depth) > 1 {
            if !self.allocate(canvas.width * canvas.height()) {
                return;
            }
            let mut faded = paint.clone();
            faded.opacity = inherited.opacity;
            let mut layer = self.canvas(canvas.width, canvas.height());
            self.within_instance(|| self.use_content(e, target, &faded, local, &mut layer, viewport, depth, None));
            canvas.composite(&layer, opacity, clip);
            return;
        }
        self.within_instance(|| self.use_content(e, target, &paint, local, canvas, viewport, depth, clip));
    }

    /// A use's target drawn (a symbol or an svg as a viewport).
    #[allow(clippy::too_many_arguments)]
    fn use_content(&self, e: &Element, target: &Element, paint: &Paint, mut local: M, canvas: &mut Canvas, mut viewport: V2, depth: u32, clip: Option<&Mask>) {
        if target.name != "symbol" && target.name != "svg" {
            self.draw(target, paint, &local, canvas, viewport, depth + 1, clip);
            return;
        }
        let width = length(e.attr("width")).or_else(|| length(target.attr("width"))).unwrap_or(viewport.x as f64);
        let height = length(e.attr("height")).or_else(|| length(target.attr("height"))).unwrap_or(viewport.y as f64);
        // Drawn as Blink draws the svg its shadow tree makes of it: an empty view box disables rendering
        // (SVGContainerPainter::Paint, svg_container_painter.cc), and a viewport of no width or height shows nothing of
        // what it holds when its overflow is hidden, the default (svg.css: `svg:not(:root), symbol { overflow: hidden }`),
        // nor when a view box scales its content to nothing. The audit of 2026-11-26, E-1-ter: symbols of 0×0 fanned
        // out drew their content over the canvas (220 s).
        let view = view_box(target);
        if view.is_some_and(empty_view_box) {
            return;
        }
        if !(width > 0.0 && height > 0.0) {
            let p = properties(target, self.rules);
            let visible = matches!(get(&p, "overflow").or_else(|| target.attr("overflow")).map(str::trim), Some("visible") | Some("auto"));
            if !visible || view.is_some() {
                return;
            }
        }
        // Its viewport's area on the canvas taken from the budget, as a layer's (the audit of 2026-11-25, E-1-bis): fanned
        // out, each symbol drew its children over a full viewport and counted one element (9 levels: 6.8 s). At most the
        // canvas's.
        let scale = (local.m11 * local.m22 - local.m12 * local.m21).abs() as f64;
        let canvas_area = (canvas.width * canvas.height()) as f64;
        let area = (width.max(0.0) * height.max(0.0) * scale).min(canvas_area);
        if !self.allocate(if area.is_finite() { area as usize } else { canvas_area as usize }) {
            return;
        }
        if let Some(b) = view
            && b[2] > 0.0
            && b[3] > 0.0
            && width > 0.0
            && height > 0.0
        {
            local = pattern::fit(b, width, height, target.attr("preserveAspectRatio")).then(&local);
            viewport = v2(b[2] as f32, b[3] as f32);
        }
        let own = paint.with(&properties(target, self.rules));
        for child in &target.children {
            self.draw(child, &own, &local, canvas, viewport, depth + 1, clip);
        }
    }
}

/// A box through `m`: the box of its corners there.
fn through(m: &M, b: [f32; 4]) -> Option<[f32; 4]> {
    if *m == IDENTITY {
        return Some(b);
    }
    let corners = [m.apply(v2(b[0], b[1])), m.apply(v2(b[2], b[1])), m.apply(v2(b[2], b[3])), m.apply(v2(b[0], b[3]))];
    points_bbox(&vec![(corners.to_vec(), true)])
}

/// Where a `use` puts what it uses: its x and y.
fn used_at(e: &Element) -> M {
    M::translation(length(e.attr("x")).unwrap_or(0.0) as f32, length(e.attr("y")).unwrap_or(0.0) as f32)
}

/// What CSS says of a geometry property (SVG 2 §8.12: `cx`, `cy`, `r`, `rx`, `ry`, `x`, `y`, `width`, `height`) in an
/// element's properties, over its attribute: a length, a percentage or auto; None when it says nothing valid.
fn geometry<'v>(p: &'v [(String, String)], name: &str) -> Option<&'v str> {
    get(p, name).map(str::trim).filter(|v| *v == "auto" || css_transform::length(v, Some(0.0), 16.0).is_some())
}

/// A path's data: its `d` property (`path("…")`, or none, which draws nothing), else its attribute.
fn path_data<'v>(e: &'v Element, p: &'v [(String, String)]) -> Option<&'v str> {
    let Some(value) = get(p, "d").map(str::trim) else { return e.attr("d") };
    if value == "none" {
        return None;
    }
    let data = value.strip_prefix("path(").and_then(|v| v.strip_suffix(')')).map(str::trim);
    let data = data.and_then(|v| v.strip_prefix(['"', '\'']).and_then(|v| v.strip_suffix(['"', '\''])));
    data.or_else(|| e.attr("d"))
}

/// The box of a shape's points, None when it has none.
fn points_bbox(shape: &Shape) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    for p in shape.iter().flat_map(|(points, _)| points.iter()) {
        b = Some(b.map_or([p.x, p.y, p.x, p.y], |b| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]));
    }
    b
}

/// An element's outline in its own units: subpaths, and whether each is closed. Its lengths in percent are of the viewport
/// (SVG 2 §8.9: x and widths of its width, y and heights of its height, others of its normalized diagonal), as Bootstrap's
/// `<rect width="100%" height="100%">`. Its curves are fine enough for a canvas where a unit covers `scale` pixels.
/// (`p`: its properties, whose geometry CSS may give, `geometry`.)
fn shape(e: &Element, p: &[(String, String)], viewport: V2, scale: f32) -> Option<Shape> {
    let (vw, vh) = (viewport.x as f64, viewport.y as f64);
    let diagonal = ((vw * vw + vh * vh) / 2.0).sqrt();
    let a = |name: &str| -> f64 {
        let text = match geometry(p, name) {
            Some("auto") => return 0.0,
            Some(styled) => {
                let of = match name {
                    "x" | "cx" | "width" | "rx" => vw,
                    "y" | "cy" | "height" | "ry" => vh,
                    _ => diagonal,
                };
                return css_transform::length(styled, Some(of), Paint::initial().font_size).unwrap_or(0.0);
            }
            None => e.attr(name).map(str::trim),
        };
        if let Some(percent) = text.and_then(|t| t.strip_suffix('%')).and_then(|p| p.trim().parse::<f64>().ok()) {
            return percent / 100.0
                * match name {
                    "x" | "x1" | "x2" | "cx" | "width" | "rx" => vw,
                    "y" | "y1" | "y2" | "cy" | "height" | "ry" => vh,
                    _ => diagonal,
                };
        }
        length(text).unwrap_or(0.0)
    };
    match e.name.as_str() {
        "path" => Some(parse_path(path_data(e, p)?, scale).into_iter().filter(|(p, _)| p.len() > 1).collect()),
        // (An image's box: its x, y, width and height, as a rect's; its rx and ry are not its.)
        "rect" | "image" => {
            let (x, y, w, h) = (a("x"), a("y"), a("width"), a("height"));
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            // (auto: as the other one.)
            let given = |name: &str| geometry(p, name).or_else(|| e.attr(name)).is_some_and(|v| v.trim() != "auto");
            let rx = if given("rx") { a("rx") } else if given("ry") { a("ry") } else { 0.0 };
            let ry = if given("ry") { a("ry") } else { rx };
            let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
            if rx <= 0.0 || ry <= 0.0 {
                return Some(vec![(
                    vec![v2(x as f32, y as f32), v2((x + w) as f32, y as f32), v2((x + w) as f32, (y + h) as f32), v2(x as f32, (y + h) as f32)],
                    true,
                )]);
            }
            let pi = std::f64::consts::PI;
            let steps = turn_steps(rx.max(ry) as f32 * scale, std::f32::consts::FRAC_PI_2, 8);
            let mut points = Vec::with_capacity(4 * (steps + 1));
            for (cx, cy, start) in [(x + w - rx, y + ry, -pi / 2.0), (x + w - rx, y + h - ry, 0.0), (x + rx, y + h - ry, pi / 2.0), (x + rx, y + ry, pi)] {
                for k in 0..=steps {
                    let angle = start + k as f64 * pi / (2 * steps) as f64;
                    points.push(v2((cx + rx * angle.cos()) as f32, (cy + ry * angle.sin()) as f32));
                }
            }
            Some(vec![(points, true)])
        }
        "circle" | "ellipse" => {
            let circle = e.name == "circle";
            let (rx, ry) = if circle { (a("r"), a("r")) } else { (a("rx"), a("ry")) };
            if rx <= 0.0 || ry <= 0.0 {
                return None;
            }
            let (cx, cy) = (a("cx"), a("cy"));
            let pi = std::f64::consts::PI;
            let steps = turn_steps(rx.max(ry) as f32 * scale, std::f32::consts::TAU, 64);
            let angle = |k: usize| k as f64 * pi / (steps as f64 / 2.0);
            let points = (0..steps).map(|k| v2((cx + rx * angle(k).cos()) as f32, (cy + ry * angle(k).sin()) as f32)).collect();
            Some(vec![(points, true)])
        }
        "line" => Some(vec![(vec![v2(a("x1") as f32, a("y1") as f32), v2(a("x2") as f32, a("y2") as f32)], false)]),
        "polyline" | "polygon" => {
            let v = numbers(e.attr("points").unwrap_or(""));
            let points: Vec<V2> = (0..v.len() / 2).map(|k| v2(v[2 * k] as f32, v[2 * k + 1] as f32)).collect();
            (points.len() > 1).then(|| vec![(points, e.name == "polygon")])
        }
        _ => None,
    }
}

/// `^url\(\s*['"]?#([^'")]+)['"]?\s*\)\s*(.*)$`: the id and the fallback.
fn url_reference(value: &str) -> Option<(&str, &str)> {
    let rest = value.strip_prefix("url(")?.trim_start();
    let rest = rest.strip_prefix(['\'', '"']).unwrap_or(rest);
    let rest = rest.strip_prefix('#')?;
    let end = rest.find(['\'', '"', ')'])?;
    if end == 0 {
        return None;
    }
    let id = &rest[..end];
    let after = &rest[end..];
    let after = after.strip_prefix(['\'', '"']).unwrap_or(after).trim_start();
    let after = after.strip_prefix(')')?;
    Some((id, after.trim_start()))
}

/// A colour paint as straight RGBA, None for none; currentColor is `current` (the `color` property).
fn solid(paint: &str, current: &str) -> Option<u32> {
    let value = paint.trim();
    if matches!(value, "none" | "transparent" | "") {
        return None;
    }
    let lower = value.to_lowercase();
    if lower == "currentcolor" {
        return color::parse_color(&current.trim().to_lowercase());
    }
    color::parse_color(&lower)
}

/// A picture's width, its height and its pixels (straight RGBA).
pub type PicturePixels = (usize, usize, std::sync::Arc<[u8]>);

/// A picture an `image` names.
#[derive(Clone)]
pub enum Picture {
    /// Its width, its height and its pixels (straight RGBA).
    Pixels(usize, usize, std::sync::Arc<[u8]>),
    /// Another SVG, its text: drawn at the pixels it covers.
    Svg(std::sync::Arc<str>),
}

/// What an SVG's `image` elements name (their href, else their xlink:href), each once: the pictures `with_images` is
/// asked for when it is drawn.
pub fn image_hrefs(svg: &str) -> Vec<String> {
    let mut hrefs: Vec<String> = Vec::new();
    // (Most have none: not parsed for it.)
    let Some(root) = svg.contains("image").then(|| load(svg)).flatten() else { return hrefs };
    let mut all = Vec::new();
    root.descendants(&mut all);
    for e in all.iter().filter(|e| e.name == "image") {
        if let Some(href) = e.attr("href").or_else(|| e.attr("xlink:href")).map(str::trim).filter(|h| !h.is_empty())
            && !hrefs.iter().any(|h| h == href)
        {
            hrefs.push(href.to_string());
        }
    }
    hrefs
}

/// An `image`'s box, x, y, width and height: a width or a height it does not say is `natural`'s, or keeps its ratio by the
/// other one (SVG 2 §7.8's auto). None when it has no area.
fn image_box(e: &Element, viewport: V2, natural: Option<(f64, f64)>) -> Option<[f64; 4]> {
    let of = |name: &str, whole: f64| -> Option<f64> {
        let text = e.attr(name).map(str::trim).filter(|t| *t != "auto")?;
        match text.strip_suffix('%').and_then(|p| p.trim().parse::<f64>().ok()) {
            Some(percent) => Some(percent / 100.0 * whole),
            None => length(Some(text)),
        }
    };
    let (vw, vh) = (viewport.x as f64, viewport.y as f64);
    let (w, h) = (of("width", vw), of("height", vh));
    let (w, h) = match (w, h, natural) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((nw, nh))) if nw > 0.0 => (w, w * nh / nw),
        (None, Some(h), Some((nw, nh))) if nh > 0.0 => (h * nw / nh, h),
        (None, None, Some(n)) => n,
        _ => return None,
    };
    (w > 0.0 && h > 0.0).then(|| [of("x", vw).unwrap_or(0.0), of("y", vh).unwrap_or(0.0), w, h])
}

/// The picture `rgba` of `width` by `height` halved `times` times, the last ones made kept while the picture is: a gauge's
/// is drawn at the same size at each frame.
fn level(width: usize, height: usize, rgba: &Arc<[u8]>, times: u32) -> PicturePixels {
    const KEPT: usize = 8;
    type Kept = (std::sync::Weak<[u8]>, usize, u32, PicturePixels);
    static LEVELS: std::sync::Mutex<Vec<Kept>> = std::sync::Mutex::new(Vec::new());
    let levels = || LEVELS.lock().unwrap_or_else(|e| e.into_inner());
    let same = |k: &&Kept| std::ptr::addr_eq(k.0.as_ptr(), Arc::as_ptr(rgba)) && (k.1, k.2) == (width, times);
    if let Some(kept) = levels().iter().find(same) {
        return kept.3.clone();
    }
    let mut made = halved(width, height, rgba);
    for _ in 1..times {
        made = halved(made.0, made.1, &made.2);
    }
    let made: PicturePixels = (made.0, made.1, made.2.into());
    let mut levels = levels();
    levels.retain(|k| k.0.strong_count() > 0);
    if levels.len() >= KEPT {
        levels.remove(0);
    }
    levels.push((Arc::downgrade(rgba), width, times, made.clone()));
    made
}

/// A picture at half its size, each pixel four's average weighed by their alpha.
fn halved(width: usize, height: usize, rgba: &[u8]) -> (usize, usize, Vec<u8>) {
    let (w, h) = (width / 2, height / 2);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = ((2 * y + j) * width + 2 * x + i) * 4;
                let a = u32::from(rgba[at + 3]);
                for k in 0..3 {
                    sum[k] += u32::from(rgba[at + k]) * a;
                }
                sum[3] += a;
            }
            let a = sum[3].max(1);
            out.extend([((sum[0] + a / 2) / a) as u8, ((sum[1] + a / 2) / a) as u8, ((sum[2] + a / 2) / a) as u8, ((sum[3] + 2) / 4) as u8]);
        }
    }
    (w, h, out)
}

thread_local! {
    /// The pictures the SVGs drawn on this thread may show (`with_images`).
    static IMAGES: std::cell::RefCell<Option<Box<dyn Fn(&str) -> Option<Picture>>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` (a `render…` call) with `images` giving the pictures the SVG's `image` elements name, by their href; an
/// `image` whose picture it does not give draws nothing, as all of them do outside it.
pub fn with_images<R>(images: Box<dyn Fn(&str) -> Option<Picture>>, f: impl FnOnce() -> R) -> R {
    let before = IMAGES.with(|r| r.borrow_mut().replace(images));
    let result = f();
    IMAGES.with(|r| *r.borrow_mut() = before);
    result
}

/// `f`, whose pictures this thread draws by itself: for one that has nothing else to do (the least work in all).
pub fn on_this_thread<R>(f: impl FnOnce() -> R) -> R {
    bands::alone(f)
}

/// What a fill or a stroke paints with.
enum Source {
    Solid(u32),
    Gradient(gradient::Shader),
    Pattern(pattern::PatternShader),
}

/// A `transform` list, the first the outermost.
fn parse_transform(text: &str) -> M {
    let mut result = IDENTITY;
    let mut rest = text;
    while !rest.is_empty() {
        // (matrix|translate|scale|rotate|skewX|skewY)\s*\(([^)]*)\)
        let found = ["matrix", "translate", "scale", "rotate", "skewX", "skewY"]
            .iter()
            .filter_map(|k| rest.find(k).map(|at| (at, *k)))
            .min_by_key(|&(at, k)| (at, std::cmp::Reverse(k.len())));
        let Some((at, kind)) = found else { break };
        let after = rest[at + kind.len()..].trim_start();
        let Some(args) = after.strip_prefix('(') else {
            rest = &rest[at + kind.len()..];
            continue;
        };
        let Some(close) = args.find(')') else { break };
        let v = numbers(&args[..close]);
        let arg = |i: usize, fallback: f64| v.get(i).copied().unwrap_or(fallback);
        let pi = std::f64::consts::PI;
        let step = match kind {
            "matrix" if v.len() == 6 => M::new(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32, v[4] as f32, v[5] as f32),
            "translate" => M::translation(arg(0, 0.0) as f32, arg(1, 0.0) as f32),
            "scale" => M::scale(arg(0, 1.0) as f32, arg(1, arg(0, 1.0)) as f32),
            "rotate" => M::rotation((arg(0, 0.0) * pi / 180.0) as f32, v2(arg(1, 0.0) as f32, arg(2, 0.0) as f32)),
            "skewX" => M::skew((arg(0, 0.0) * pi / 180.0) as f32, 0.0),
            "skewY" => M::skew(0.0, (arg(0, 0.0) * pi / 180.0) as f32),
            _ => IDENTITY,
        };
        // The list applies right to left: the first transform is the outermost.
        result = step.then(&result);
        rest = &args[close + 1..];
    }
    result
}

fn segment(a: V2, b: V2, half: f32) -> Vec<V2> {
    let d = b - a;
    if d.x * d.x + d.y * d.y < 1e-12 {
        return Vec::new();
    }
    let p = v2(-d.y, d.x);
    let len = (p.x * p.x + p.y * p.y).sqrt();
    let n = v2(p.x / len, p.y / len) * half;
    vec![a + n, b + n, b - n, a - n]
}

fn disc(c: V2, radius: f32) -> Vec<V2> {
    let pi = std::f32::consts::PI;
    (0..16).map(|k| c + v2((k as f32 * pi / 8.0).cos(), (k as f32 * pi / 8.0).sin()) * radius).collect()
}

/// A contour wound one way, so that overlapping pieces of a stroke add up under the non-zero rule.
fn clockwise(mut contour: Vec<V2>) -> Vec<V2> {
    let mut area = 0f32;
    for i in 0..contour.len() {
        let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
        area += a.x * b.y - b.x * a.y;
    }
    if area < 0.0 {
        contour.reverse();
    }
    contour
}

/// The pixels shapes are composited into, source over, in straight alpha.
struct Canvas {
    width: usize,
    rgba: Vec<u8>,
    raster: Raster,
    /// Paths drawn with Direct3D's four samples (`Raster::msaa`), as Edge's GPU raster draws them; a rect, a circle or an
    /// ellipse (`analytic`, while it is painted) with the analytic coverage, as Blink draws them with drawRect, drawRRect
    /// and drawOval.
    auto_msaa: bool,
    analytic: bool,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, rgba: clear_pixels(width * height * 4), raster: Raster::new(width, height), auto_msaa: false, analytic: false }
    }

    fn height(&self) -> usize {
        self.raster.height
    }

    /// A layer's pixels composited over these at `opacity`, within `clip` when there is one.
    fn composite(&mut self, layer: &Canvas, opacity: f64, clip: Option<&Mask>) {
        self.composite_as(layer, opacity, clip, None);
    }

    /// `composite`, its colours first mixed with those under them.
    fn composite_as(&mut self, layer: &Canvas, opacity: f64, clip: Option<&Mask>, mode: Option<blend::Mode>) {
        let mut run = |pixels: std::ops::Range<usize>| {
            for (i, px) in (pixels.start..).zip(&layer.rgba.as_chunks::<4>().0[pixels]) {
                if px[3] == 0 {
                    continue;
                }
                let mut source = px[3] as f64 / 255.0 * opacity;
                if let Some(m) = clip {
                    source *= m.at(i % self.width, i / self.width) as f64;
                }
                if source > 0.0 {
                    let under = &mut self.rgba[i * 4..i * 4 + 4];
                    let over = [px[0] as f64, px[1] as f64, px[2] as f64];
                    let [r, g, b] = mode.map_or(over, |mode| mode.mixed(over, under));
                    blend(under, r, g, b, source);
                }
            }
        };
        match &layer.raster.region {
            Some(region) => region.runs(layer.width).for_each(run),
            None => run(layer.raster.band.start * layer.width..layer.raster.band.end * layer.width),
        }
    }

    /// Fills `contours` (pixel space) with `source` at `opacity`, within `clip` when there is one.
    fn paint(&mut self, contours: &[Vec<V2>], even_odd: bool, source: &Source, opacity: f64, clip: Option<&Mask>) {
        let opacity = opacity.clamp(0.0, 1.0);
        let solid = match source {
            Source::Solid(rgba) => {
                let channel = |shift: u32| (rgba >> shift) as u8 as f64;
                Some((channel(24), channel(16), channel(8), (rgba & 0xFF) as f64 / 255.0 * opacity))
            }
            Source::Gradient(_) | Source::Pattern(_) => None,
        };
        if solid.is_some_and(|s| s.3 <= 0.0) || opacity <= 0.0 || contours.is_empty() {
            return;
        }
        let width = self.width;
        let rgba = &mut self.rgba;
        let sampled = self.raster.msaa;
        if self.auto_msaa && !sampled && !self.analytic {
            self.raster.msaa = true;
        }
        let within = clip.map_or(0..usize::MAX, |m| m.y0..m.y1);
        // An opaque colour, cut by nothing: where it covers its pixels whole, they are that colour.
        let opaque = solid.filter(|s| s.3 >= 1.0 && clip.is_none()).map(|(r, g, b, _)| [r as u8, g as u8, b as u8, 255]);
        let paint_part = |rgba: &mut [u8], row: usize, left: usize, coverage: &[f32]| {
            // The columns the shape and its clip both reach.
            let (from, to) = match clip {
                Some(m) => (left.max(m.x0), (left + coverage.len()).min(m.x1)),
                None => (left, left + coverage.len()),
            };
            if from >= to {
                return;
            }
            let clip = clip.map(|m| m.row(row, from..to));
            let line = rgba[(row * width + from) * 4..(row * width + to) * 4].as_chunks_mut::<4>().0;
            let coverage = &coverage[from - left..to - left];
            // A picture drawn at this place before: its colours for the row.
            let kept = match source {
                Source::Pattern(shader) => shader.row(row),
                _ => None,
            };
            // Eight pixels at a time: most of a ring's box, or of a clip's, is not covered at all.
            for (at, (pixels, covered)) in line.chunks_mut(RUN).zip(coverage.chunks(RUN)).enumerate() {
                let first = at * RUN;
                let clip = clip.map(|m| &m[first..first + covered.len()]);
                let clear = |run: &[f32]| run.iter().fold(true, |clear, &c| clear & (c <= 0.0));
                if clear(covered) || clip.is_some_and(clear) {
                    continue;
                }
                let whole = |run: &[f32]| run.iter().fold(true, |whole, &c| whole & (c >= 1.0));
                let all = whole(covered) && clip.is_none_or(whole);
                if all && let Some((r, g, b, alpha)) = solid && alpha >= 1.0 {
                    pixels.fill([r as u8, g as u8, b as u8, 255]);
                    continue;
                }
                let kept = kept.as_ref().map(|k| k.columns(from + first, covered.len()));
                if all
                    && opacity >= 1.0
                    && let Some(Some(colours)) = kept
                    && colours.iter().fold(255, |all, c| all & c[3]) == 255
                {
                    pixels.copy_from_slice(colours);
                    continue;
                }
                for (i, (px, &covered)) in pixels.iter_mut().zip(covered).enumerate() {
                    let mut coverage = covered.min(1.0);
                    if let Some(m) = clip {
                        coverage *= m[i];
                    }
                    if coverage <= 0.0 {
                        continue;
                    }
                    let column = from + first + i;
                    let (r, g, b, alpha) = match (solid, source) {
                        (Some((r, g, b, alpha)), _) => {
                            let source = alpha * coverage as f64;
                            // Covered whole by an opaque colour, or over nothing: that colour, nothing to mix it with.
                            if source >= 1.0 {
                                *px = [r as u8, g as u8, b as u8, 255];
                                continue;
                            }
                            if px[3] == 0 {
                                *px = [r as u8, g as u8, b as u8, round_even(source * 255.0) as u8];
                                continue;
                            }
                            (r, g, b, alpha)
                        }
                        (None, Source::Gradient(shader)) => {
                            let c = shader.at(column, row);
                            (c[0], c[1], c[2], c[3] * opacity)
                        }
                        (None, Source::Pattern(shader)) => {
                            if let Some(Some(colours)) = kept {
                                let [r, g, b, a] = colours[i];
                                if a == 0 {
                                    continue;
                                }
                                if a == 255 && coverage >= 1.0 && opacity >= 1.0 {
                                    *px = colours[i];
                                    continue;
                                }
                                (f64::from(r), f64::from(g), f64::from(b), f64::from(a) / 255.0 * opacity)
                            } else {
                                // Covered whole by the opaque part of a picture: its colour.
                                if coverage >= 1.0
                                    && opacity >= 1.0
                                    && let Some(colour) = shader.opaque_at(column, row)
                                {
                                    *px = colour;
                                    continue;
                                }
                                let c = shader.at(column, row);
                                (c[0], c[1], c[2], c[3] * opacity)
                            }
                        }
                        (None, Source::Solid(_)) => continue,
                    };
                    blend(px, r, g, b, alpha * coverage as f64);
                }
            }
        };
        self.raster.runs(contours, even_odd, within, opaque.is_some(), |row, left, coverage, solid| match opaque {
            Some(colour) if !solid.is_empty() => {
                paint_part(rgba, row, left, &coverage[..solid.start - left]);
                filled(&mut rgba[(row * width + solid.start) * 4..(row * width + solid.end) * 4], colour);
                paint_part(rgba, row, solid.end, &coverage[solid.end - left..]);
            }
            _ => paint_part(rgba, row, left, coverage),
        });
        self.raster.msaa = sampled;
    }

    /// Composites a glyph's raw coverage (dwrite.rs) with its box's corner at pixel (`x0`, `y0`), as Edge composites
    /// text: each byte through Skia's table for the text's colour (a gradient's: grey's, as Skia's for a shader), times
    /// the colour's alpha and `opacity`, taken to eight bits.
    #[cfg(windows)]
    fn paint_glyph(&mut self, x0: i32, y0: i32, mask: &dwrite::GlyphMask, source: &Source, opacity: f64, clip: Option<&Mask>) {
        let height = (self.rgba.len() / 4 / self.width.max(1)) as i32;
        // LF_SVG_LCD=1 (measuring): subpixel coverage, each channel through its table, RGB565, over white where the
        // picture is clear, as Edge composites an image's text on an opaque page.
        if std::env::var("LF_SVG_LCD").is_ok_and(|v| v == "1")
            && let Source::Solid(c) = source
            && !mask.subpixel.is_empty()
            && clip.is_none()
        {
            let colour = [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8];
            let alpha = (c & 0xFF) as f64 / 255.0 * opacity.clamp(0.0, 1.0);
            let tables = colour.map(dwrite::channel_table);
            for row in 0..mask.height {
                let y = y0 + row as i32;
                if y < 0 || y >= height {
                    continue;
                }
                for col in 0..mask.width {
                    let x = x0 + col as i32;
                    let raw = &mask.subpixel[(row * mask.width + col) * 3..][..3];
                    if x < 0 || x >= self.width as i32 || raw == [0, 0, 0] {
                        continue;
                    }
                    let at = (y as usize * self.width + x as usize) * 4;
                    let px = &mut self.rgba[at..at + 4];
                    let below = px[3] as f64 / 255.0;
                    for k in 0..3 {
                        let table = tables[k][raw[k] as usize];
                        let q = if k == 1 { (table / 4) as f64 / 63.0 } else { (table / 8) as f64 / 31.0 };
                        let f = (q * alpha * 255.0).round() / 255.0;
                        let dst = px[k] as f64 * below + 255.0 * (1.0 - below);
                        px[k] = round_even(colour[k] as f64 * f + dst * (1.0 - f)) as u8;
                    }
                    px[3] = 255;
                }
            }
            return;
        }
        let grey = dwrite::coverage_table(0x88, 0x88, 0x88);
        for row in 0..mask.height {
            let y = y0 + row as i32;
            if y < 0 || y >= height {
                continue;
            }
            for col in 0..mask.width {
                let x = x0 + col as i32;
                let raw = mask.coverage[row * mask.width + col];
                if x < 0 || x >= self.width as i32 || raw == 0 {
                    continue;
                }
                let (r, g, b, a, table) = match source {
                    Source::Solid(c) => {
                        let channel = |shift: u32| (c >> shift) as u8;
                        let (r, g, b) = (channel(24), channel(16), channel(8));
                        (r as f64, g as f64, b as f64, (c & 0xFF) as f64 / 255.0, dwrite::coverage_table(r, g, b))
                    }
                    Source::Gradient(shader) => {
                        let c = shader.at(x as usize, y as usize);
                        (c[0], c[1], c[2], c[3], grey)
                    }
                    Source::Pattern(shader) => {
                        let c = shader.at(x as usize, y as usize);
                        (c[0], c[1], c[2], c[3], grey)
                    }
                };
                let coverage = table[raw as usize] as f64 / 255.0;
                let mut k = (coverage * a * opacity.clamp(0.0, 1.0) * 255.0).round() / 255.0;
                if let Some(m) = clip {
                    k *= m.at(x as usize, y as usize) as f64;
                }
                if k > 0.0 {
                    let at = (y as usize * self.width + x as usize) * 4;
                    blend(&mut self.rgba[at..at + 4], r, g, b, k);
                }
            }
        }
    }
}

/// The pixels `Canvas::paint` looks at together.
const RUN: usize = 8;

/// Pixels all of one colour, eight at a time.
fn filled(pixels: &mut [u8], colour: [u8; 4]) {
    let mut eight = [0u8; 32];
    eight.as_chunks_mut::<4>().0.fill(colour);
    let (runs, rest) = pixels.as_chunks_mut::<32>();
    for run in runs {
        *run = eight;
    }
    rest.as_chunks_mut::<4>().0.fill(colour);
}

/// Source over in straight alpha: a colour (0..255 a channel) at `source` alpha over the pixel `px`.
#[inline]
fn blend(px: &mut [u8], r: f64, g: f64, b: f64, source: f64) {
    let below = px[3] as f64 / 255.0;
    let result = source + below * (1.0 - source);
    if result <= 0.0 {
        return;
    }
    px[0] = round_even((r * source + px[0] as f64 * below * (1.0 - source)) / result) as u8;
    px[1] = round_even((g * source + px[1] as f64 * below * (1.0 - source)) / result) as u8;
    px[2] = round_even((b * source + px[2] as f64 * below * (1.0 - source)) / result) as u8;
    px[3] = round_even(result * 255.0) as u8;
}

/// A clip's coverage of the canvas's pixels, kept over the box it can cover (0 outside).
struct Mask {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    values: Vec<f32>,
}

impl Mask {
    fn new(x0: usize, y0: usize, x1: usize, y1: usize) -> Mask {
        let (x1, y1) = (x1.max(x0), y1.max(y0));
        Mask { x0, y0, x1, y1, values: vec![0.0; (x1 - x0) * (y1 - y0)] }
    }

    /// A clip that leaves nothing.
    fn empty() -> Mask {
        Mask::new(0, 0, 0, 0)
    }

    /// A clear mask over the pixels `points` (pixel space) reach.
    fn around<'a>(points: impl Iterator<Item = &'a V2>, width: usize, height: usize) -> Mask {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in points {
            (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
        }
        if !(x0 <= x1 && y0 <= y1) {
            return Mask::empty();
        }
        let clamp = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        Mask::new(clamp(x0.floor(), width), clamp(y0.floor(), height), clamp(x1.ceil() + 1.0, width), clamp(y1.ceil() + 1.0, height))
    }

    fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        if x < self.x0 || x >= self.x1 || y < self.y0 || y >= self.y1 {
            return 0.0;
        }
        self.values[(y - self.y0) * (self.x1 - self.x0) + x - self.x0]
    }

    fn get_mut(&mut self, x: usize, y: usize) -> Option<&mut f32> {
        if x < self.x0 || x >= self.x1 || y < self.y0 || y >= self.y1 {
            return None;
        }
        let w = self.x1 - self.x0;
        self.values.get_mut((y - self.y0) * w + x - self.x0)
    }

    /// A row's coverage of these columns, both in its box.
    fn row(&self, y: usize, columns: std::ops::Range<usize>) -> &[f32] {
        let start = (y - self.y0) * (self.x1 - self.x0);
        &self.values[start + columns.start - self.x0..start + columns.end - self.x0]
    }

    fn row_mut(&mut self, y: usize, columns: std::ops::Range<usize>) -> &mut [f32] {
        let start = (y - self.y0) * (self.x1 - self.x0);
        &mut self.values[start + columns.start - self.x0..start + columns.end - self.x0]
    }

    /// Both clips at once: their coverages multiplied.
    fn intersect(&self, o: &Mask) -> Mask {
        let mut m = Mask::new(self.x0.max(o.x0), self.y0.max(o.y0), self.x1.min(o.x1), self.y1.min(o.y1));
        if m.is_empty() {
            return m;
        }
        let across = m.x0..m.x1;
        for y in m.y0..m.y1 {
            for ((v, a), b) in m.row_mut(y, across.clone()).iter_mut().zip(self.row(y, across.clone())).zip(o.row(y, across.clone())) {
                *v = a * b;
            }
        }
        m
    }
}

/// The pixels of a canvas some contours (pixel space) reach: the rows from `top` to `bottom` and the columns from `left`
/// to `right` (each end excluded), with a pixel's margin across for the spans' partial ends; every column when a point is
/// not finite (where its spans fall cannot be told).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reach {
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
}

impl Reach {
    /// None when they reach no row of a canvas of `width`×`height`.
    fn of(contours: &[Vec<V2>], width: usize, height: usize) -> Option<Reach> {
        let (mut top, mut bottom, mut x0, mut x1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let mut every_column = false;
        for p in contours.iter().flatten() {
            top = top.min(p.y);
            bottom = bottom.max(p.y);
            if p.x.is_finite() {
                x0 = x0.min(p.x);
                x1 = x1.max(p.x);
            } else {
                every_column = true;
            }
        }
        if top > bottom {
            return None;
        }
        // The rows as Raster::rows has always taken them: from the floor of the top to the ceiling of the bottom.
        let first = (top.floor() as i64).max(0);
        let last = (bottom.ceil() as i64).min(height as i64 - 1);
        if first > last {
            return None;
        }
        let (left, right) = if every_column || x0 > x1 {
            (0, width)
        } else {
            let clamp = |v: f32| (v.max(0.0) as usize).min(width);
            (clamp(x0.floor() - 1.0), clamp(x1.ceil() + 2.0))
        };
        Some(Reach { top: first as usize, bottom: last as usize + 1, left, right })
    }

    fn pixels(&self) -> usize {
        (self.bottom - self.top).saturating_mul(self.right - self.left)
    }
}

/// Shapes' coverage of the pixels, a row at a time: five samples down each row, exact spans across.
struct Raster {
    width: usize,
    height: usize,
    /// The rows drawn, the others left as they are (`bands`), and of them the pixels drawn alone (`again`).
    band: std::ops::Range<usize>,
    region: Option<Arc<again::Region>>,
    /// data-lily-msaa="4": Direct3D's four samples a pixel instead of the antialiased coverage (the date inputs' icons,
    /// which Edge rasterizes on the GPU with 4x MSAA).
    msaa: bool,
    coverage: Vec<f32>,
    /// Where the runs of pixels a sub-row covers whole start (one more) and end (one less), and past the last pixel.
    whole: Vec<i32>,
    /// The first pixel the spans of the row under way reach, and the one after their last; and those each reaches.
    reached: (usize, usize),
    pieces: Vec<(usize, usize)>,
    /// How many runs of whole pixels the sub-row under way has, and the columns all those of the row have in common.
    runs: u32,
    common: (usize, usize),
    crossings: Vec<(f32, i32)>,
    /// The edges by the first row they reach, with the last; and those that reach the row under way.
    edges: Vec<(usize, usize, V2, V2)>,
    near: Vec<(usize, V2, V2)>,
}

impl Raster {
    fn new(width: usize, height: usize) -> Raster {
        Raster { width, height, band: 0..height, region: None, msaa: false, coverage: vec![0.0; width], whole: vec![0; width + 1], reached: (width, 0), pieces: Vec::with_capacity(16), runs: 0, common: (0, 0), crossings: Vec::with_capacity(64), edges: Vec::new(), near: Vec::with_capacity(64) }
    }

    /// Calls `each` with every pixel row `contours` (pixel space) reach, for each piece of it they reach (a ring's two sides:
    /// not what is between them), its first pixel and the coverage of its pixels (summed over the sub-rows, not clamped): the
    /// work is the shape's box on the canvas at most, not its rows times the canvas's width (`Context::paint_charge`).
    ///
    /// Only the rows `within` (a clip's: nothing is drawn of the others). A pixel a sub-row covers whole is counted, not
    /// added to: a run costs its two ends, however long it is (an icon's background, its clip's rectangle).
    fn rows(&mut self, contours: &[Vec<V2>], even_odd: bool, within: std::ops::Range<usize>, mut each: impl FnMut(usize, usize, &[f32])) {
        self.runs(contours, even_odd, within, false, |row, left, coverage, _| each(row, left, coverage));
    }

    /// `rows`, and with `apart` the columns of the row surely covered whole, whose coverage is then not given (it says 0): of
    /// a shape without a hole there, all but its two ends.
    fn runs(&mut self, contours: &[Vec<V2>], even_odd: bool, within: std::ops::Range<usize>, apart: bool, mut each: impl FnMut(usize, usize, &[f32], std::ops::Range<usize>)) {
        let Some(reach) = Reach::of(contours, self.width, self.height) else { return };
        let region = self.region.clone();
        if region.as_ref().is_some_and(|region| !region.meets(reach.top..reach.bottom, reach.left..reach.right)) {
            return;
        }
        // What so many sub-rows covering a pixel whole add up to, added one at a time.
        let mut sums = [0.0f32; SUB_ROWS + 1];
        let mut samples = 0;
        while samples < SUB_ROWS {
            sums[samples + 1] = sums[samples] + if self.msaa { 0.25 } else { 1.0 / SUB_ROWS as f32 };
            samples += 1;
        }
        let rows = reach.top.max(within.start).max(self.band.start)..reach.bottom.min(within.end).min(self.band.end);
        if rows.is_empty() {
            return;
        }
        self.edges.clear();
        self.near.clear();
        for contour in contours {
            let mut before = contour.first();
            for next in contour.iter().skip(1).chain(contour.first()) {
                let Some(a) = before.replace(next) else { continue };
                // (A level edge crosses no sub-row, nor does one that is not a number.)
                if a.y == next.y || a.y.is_nan() || next.y.is_nan() {
                    continue;
                }
                let (first, last) = (a.y.min(next.y).floor().max(0.0) as usize, a.y.max(next.y).floor());
                if last >= rows.start as f32 && first < rows.end {
                    self.edges.push((first.max(rows.start), last as usize, *a, *next));
                }
            }
        }
        self.edges.sort_by_key(|e| e.0);
        let mut coming = 0;
        for row in rows {
            self.near.retain(|e| e.0 >= row);
            while let Some(&(_, last, a, c)) = self.edges.get(coming).filter(|e| e.0 <= row) {
                self.near.push((last, a, c));
                coming += 1;
            }
            if self.near.is_empty() {
                continue;
            }
            if region.as_ref().is_some_and(|region| !region.columns(row).iter().any(|c| c.start < reach.right && reach.left < c.end)) {
                continue;
            }
            self.reached = (self.width, 0);
            self.pieces.clear();
            let subs = if self.msaa { SAMPLES.len() } else { SUB_ROWS };
            // (Of the sub-rows covered in one run, how many, and the columns in all of them.)
            let mut single = 0;
            self.common = (0, usize::MAX);
            for sub in 0..subs {
                self.runs = 0;
                let y = if self.msaa { row as f32 + 0.5 + SAMPLES[sub].1 } else { row as f32 + (sub as f32 + 0.5) / SUB_ROWS as f32 };
                self.crossings.clear();
                for (_, a, c) in &self.near {
                    let direction = if a.y <= y && c.y > y {
                        1
                    } else if c.y <= y && a.y > y {
                        -1
                    } else {
                        0
                    };
                    if direction != 0 {
                        self.crossings.push((a.x + (c.x - a.x) * (y - a.y) / (c.y - a.y), direction));
                    }
                }
                if self.crossings.len() < 2 {
                    continue;
                }
                self.crossings.sort_by(|p, q| p.0.total_cmp(&q.0));
                let mut winding = 0;
                for i in 0..self.crossings.len() - 1 {
                    winding += self.crossings[i].1;
                    let inside = if even_odd { (i + 1) % 2 == 1 } else { winding != 0 };
                    if inside {
                        let (x0, x1) = (self.crossings[i].0, self.crossings[i + 1].0);
                        if self.msaa {
                            self.sampled(x0, x1, 0.5 + SAMPLES[sub].0);
                        } else {
                            self.span(x0, x1);
                        }
                    }
                }
                single += usize::from(self.runs == 1);
            }
            let (left, right) = self.reached;
            if left >= right {
                continue;
            }
            let solid = if apart && single == subs && sums[subs] >= 1.0 && self.common.0 < self.common.1 { self.common.0..self.common.1 } else { right..right };
            if solid.is_empty() {
                self.pieces.sort_unstable();
                let mut at = 0;
                while let Some(&(from, mut to)) = self.pieces.get(at) {
                    at += 1;
                    // (Those near each other as one: `each` looks at eight pixels at once.)
                    while let Some(&(next, end)) = self.pieces.get(at).filter(|next| next.0 <= to + RUN) {
                        debug_assert!(next >= from);
                        to = to.max(end);
                        at += 1;
                    }
                    let mut whole = 0;
                    for (c, at) in self.coverage[from..to].iter_mut().zip(&mut self.whole[from..to]) {
                        whole += std::mem::take(at);
                        *c += sums[(whole.max(0) as usize).min(SUB_ROWS)];
                    }
                    // (Where a run ends with the piece.)
                    self.whole[to] = 0;
                    match &region {
                        None => each(row, from, &self.coverage[from..to], to..to),
                        Some(region) => {
                            for columns in region.columns(row) {
                                let (from, to) = (from.max(columns.start), to.min(columns.end));
                                if from < to {
                                    each(row, from, &self.coverage[from..to], to..to);
                                }
                            }
                        }
                    }
                    // Only these pixels were written: the next row, or shape, finds them clear.
                    self.coverage[from..to].fill(0.0);
                }
                continue;
            }
            let mut whole = 0;
            for ends in [left..solid.start, solid.end..right] {
                for (c, at) in self.coverage[ends.clone()].iter_mut().zip(&mut self.whole[ends.clone()]) {
                    whole += std::mem::take(at);
                    *c += sums[(whole.max(0) as usize).min(SUB_ROWS)];
                }
                // (Where the first ends, every sub-row's run has begun, and none ends before the other.)
                if ends.end == solid.start {
                    whole += std::mem::take(&mut self.whole[solid.start]);
                }
            }
            self.whole[right] = 0;
            let shared = |from: usize, to: usize| solid.start.clamp(from, to)..solid.end.clamp(from, to);
            match &region {
                None => each(row, left, &self.coverage[left..right], shared(left, right)),
                Some(region) => {
                    for columns in region.columns(row) {
                        let (from, to) = (left.max(columns.start), right.min(columns.end));
                        if from < to {
                            each(row, from, &self.coverage[from..to], shared(from, to));
                        }
                    }
                }
            }
            self.coverage[left..solid.start].fill(0.0);
            self.coverage[solid.end..right].fill(0.0);
        }
    }

    /// The pixels from `first` to `end` (excluded) covered whole by the sub-row under way.
    fn run(&mut self, first: usize, end: usize) {
        if first < end {
            self.runs += 1;
            self.common = (self.common.0.max(first), self.common.1.min(end));
            self.whole[first] += 1;
            self.whole[end] -= 1;
            self.reached = (self.reached.0.min(first), self.reached.1.max(end));
        }
    }

    /// A sample row's span: a quarter for each pixel whose sample (at `offset` in it) is inside.
    fn sampled(&mut self, x0: f32, x1: f32, offset: f32) {
        let first = ((x0 - offset).ceil() as i64).max(0) as usize;
        let end = ((x1 - offset).ceil() as i64).min(self.width as i64).max(0) as usize;
        if first < end {
            self.pieces.push((first, end));
        }
        self.run(first, end);
    }

    /// Adds one sub-row's span from `x0` to `x1`, its ends partly covered.
    fn span(&mut self, x0: f32, x1: f32) {
        let width = self.width as f32;
        let (x0, x1) = (x0.clamp(0.0, width), x1.clamp(0.0, width));
        if x1 <= x0 {
            return;
        }
        let share = 1.0f32 / SUB_ROWS as f32;
        let (a, b) = (x0 as usize, x1 as usize);
        self.reached = (self.reached.0.min(a.min(self.width - 1)), self.reached.1.max((b + 1).min(self.width)));
        self.pieces.push((a.min(self.width - 1), (b + 1).min(self.width)));
        if a == b {
            self.coverage[a.min(self.width - 1)] += (x1 - x0) * share;
            return;
        }
        self.coverage[a] += ((a + 1) as f32 - x0) * share;
        self.run(a + 1, b);
        if b < self.width {
            self.coverage[b] += (x1 - b as f32) * share;
        }
    }
}

thread_local! {
    /// The pixels of a picture no longer needed, for the next this thread draws of that size (`recycle`).
    static SPENT: std::cell::Cell<Option<Vec<u8>>> = const { std::cell::Cell::new(None) };
    static CLEAR: std::cell::Cell<Option<Vec<u8>>> = const { std::cell::Cell::new(None) };
}

/// Pixels no longer needed, kept by this thread for the next picture of that size: one as large as a window, drawn again
/// at each frame, spent half its time on memory the system had just taken back, given clear a page at a time.
pub fn recycle(rgba: Vec<u8>) {
    SPENT.set(Some(rgba));
}

/// Pixels all clear, kept as `recycle` keeps others.
fn keep_clear(rgba: Vec<u8>) {
    CLEAR.set(Some(rgba));
}

fn clear_pixels(len: usize) -> Vec<u8> {
    if let Some(clear) = CLEAR.take() {
        if clear.len() == len {
            return clear;
        }
        CLEAR.set(Some(clear));
    }
    match SPENT.take() {
        Some(mut rgba) if rgba.len() == len => {
            rgba.fill(0);
            rgba
        }
        other => {
            SPENT.set(other);
            vec![0; len]
        }
    }
}

/// The image with its fully transparent pixels given the colour of their visible neighbours (two pixels deep): a GPU
/// filtering the image mixes those colours at the edges, and black ones would draw a dark fringe there (the C#
/// `LilyImageData.Bled`).
pub fn bleed(width: usize, height: usize, rgba: &mut [u8]) {
    if width == 0 || height == 0 {
        return;
    }
    let stride = width * 4;
    let words = width.div_ceil(64);
    // Which pixels are seen, a bit each, 64 to a word: in the first pass by their alpha, in the second by their colour too
    // (those the first coloured). Sixty-four at once: a drawing as large as a window has four million, looked at twice.
    let mut seen = [vec![0u64; words * height], vec![0u64; words * height]];
    let [by_alpha, by_any] = &mut seen;
    for ((row, alpha), any) in rgba.chunks_exact(stride).zip(by_alpha.chunks_exact_mut(words)).zip(by_any.chunks_exact_mut(words)) {
        for ((piece, alpha), any) in row.chunks(256).zip(alpha).zip(any) {
            (*alpha, *any) = seen_of(piece);
        }
    }
    let none = vec![0u64; words];
    for pass in 0..2 {
        let mut changed = false;
        for y in 0..height {
            for word in 0..words {
                let own = &seen[pass];
                let line = |y: usize| if y < height { &own[y * words..(y + 1) * words] } else { &none };
                let (above, here, below) = (line(y.wrapping_sub(1)), line(y), line(y + 1));
                let of = |word: usize| above[word] | here[word] | below[word];
                let near = of(word);
                let left = if word > 0 { of(word - 1) >> 63 } else { 0 };
                let right = if word + 1 < words { of(word + 1) << 63 } else { 0 };
                // The pixels to colour: not seen, beside one that is.
                let mut edge = (near | near << 1 | near >> 1 | left | right) & !here[word];
                if word + 1 == words && width % 64 != 0 {
                    edge &= (1 << (width % 64)) - 1;
                }
                if edge == 0 {
                    continue;
                }
                let (given, mut coloured) = (edge, 0u64);
                // (A pixel coloured here was not seen in this pass, and those read are: the picture is changed in place.)
                while edge != 0 {
                    let bit = edge.trailing_zeros() as usize;
                    edge &= edge - 1;
                    let x = word * 64 + bit;
                    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                    for (row, ny) in [(above, y.wrapping_sub(1)), (here, y), (below, y + 1)] {
                        for nx in x.saturating_sub(1)..(x + 2).min(width) {
                            if row[nx / 64] >> (nx % 64) & 1 == 0 {
                                continue;
                            }
                            let p = ny * stride + nx * 4;
                            r += u32::from(rgba[p]);
                            g += u32::from(rgba[p + 1]);
                            b += u32::from(rgba[p + 2]);
                            n += 1;
                        }
                    }
                    let p = y * stride + x * 4;
                    let colour = [(r / n) as u8, (g / n) as u8, (b / n) as u8];
                    rgba[p..p + 3].copy_from_slice(&colour);
                    coloured |= u64::from(colour != [0; 3]) << bit;
                    changed = true;
                }
                if pass == 0 {
                    // (One left some colour under no alpha has this one now, which may be none.)
                    let any = &mut seen[1][y * words + word];
                    *any = *any & !given | coloured;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Which of up to 64 pixels are not clear, and which are not nothing at all, a bit each.
fn seen_of(pixels: &[u8]) -> (u64, u64) {
    const ALPHAS: u64 = u64::from_ne_bytes([0, 0, 0, 255, 0, 0, 0, 255]);
    let (pairs, _) = pixels.as_chunks::<8>();
    if pixels.len() == 256 {
        let (mut any, mut all) = (0, !0);
        for pair in pairs {
            let pair = u64::from_ne_bytes(*pair);
            any |= pair;
            all &= pair;
        }
        if any == 0 {
            return (0, 0);
        }
        if all & ALPHAS == ALPHAS {
            return (!0, !0);
        }
    }
    let (mut alpha, mut any) = (0u64, 0u64);
    for (at, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        alpha |= u64::from(pixel[3] != 0) << at;
        any |= u64::from(u32::from_ne_bytes(*pixel) != 0) << at;
    }
    (alpha, any)
}

// ---- Paths (FrogUI's SvgPathParser). ----

/// The least pieces of a curve and of an arc's quarter turn: a larger one has more (`curve_steps`, `turn_steps`).
const CURVE_SEGMENTS: usize = 16;
const ARC_SEGMENTS_PER_QUARTER_TURN: f32 = 6.0;
/// How far from the curve its pieces may be, in pixels of the canvas.
const FLATNESS: f32 = 0.05;
const MOST_SEGMENTS: usize = 512;

/// The pieces of an arc of `turn` radians, `radius` canvas pixels from its centre: `least`, or enough for `FLATNESS` (a
/// gauge of 260 px in 6 pieces a quarter turn was a polygon, 2 px off its circle).
fn turn_steps(radius: f32, turn: f32, least: usize) -> usize {
    if !(radius > FLATNESS) || !radius.is_finite() {
        return least;
    }
    let step = 2.0 * (1.0 - FLATNESS / radius).acos();
    ((turn / step.max(1e-3)).ceil() as usize).clamp(least, MOST_SEGMENTS.max(least))
}

/// The pieces of a Bezier curve whose control points are at most `bend` canvas pixels from evenly spread (their second
/// differences), `share` its degree's: `CURVE_SEGMENTS`, or enough for `FLATNESS` (Wang's bound).
fn curve_steps(bend: f32, share: f32) -> usize {
    let steps = (share * bend / FLATNESS).sqrt();
    if steps.is_finite() { (steps.ceil() as usize).clamp(CURVE_SEGMENTS, MOST_SEGMENTS) } else { CURVE_SEGMENTS }
}

struct Tokens<'a> {
    t: &'a [u8],
    i: usize,
}

impl Tokens<'_> {
    fn skip_separators(&mut self) {
        while self.i < self.t.len() && (self.t[self.i].is_ascii_whitespace() || self.t[self.i] == b',' || self.t[self.i] == 0x0B) {
            self.i += 1;
        }
    }
    fn command(&mut self) -> Option<u8> {
        self.skip_separators();
        let c = *self.t.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            return Some(c);
        }
        None
    }
    fn peek_is_number(&mut self) -> bool {
        self.skip_separators();
        self.t.get(self.i).is_some_and(|&c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }
    fn number(&mut self) -> f32 {
        self.skip_separators();
        let begin = self.i;
        self.skip_sign();
        // At most one decimal point: ".486.9" is 0.486 then 0.9.
        let mut seen_dot = false;
        while self.i < self.t.len() {
            let c = self.t[self.i];
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        // An exponent only counts when digits follow it.
        if self.i < self.t.len() && matches!(self.t[self.i], b'e' | b'E') {
            let save = self.i;
            self.i += 1;
            self.skip_sign();
            if !self.skip_digits() {
                self.i = save;
            }
        }
        if begin == self.i {
            return 0.0;
        }
        std::str::from_utf8(&self.t[begin..self.i]).ok().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0)
    }
    /// Past a sign, when one is next.
    fn skip_sign(&mut self) {
        if self.i < self.t.len() && matches!(self.t[self.i], b'-' | b'+') {
            self.i += 1;
        }
    }
    /// Past the digits next; whether there was one.
    fn skip_digits(&mut self) -> bool {
        let start = self.i;
        while self.i < self.t.len() && self.t[self.i].is_ascii_digit() {
            self.i += 1;
        }
        self.i > start
    }
    /// An arc flag: one character, 0 or 1.
    fn flag(&mut self) -> bool {
        self.skip_separators();
        if let Some(&c) = self.t.get(self.i)
            && (c == b'0' || c == b'1')
        {
            self.i += 1;
            return c == b'1';
        }
        self.number() != 0.0
    }
    fn point(&mut self, relative: bool, origin: V2) -> V2 {
        let x = self.number();
        let y = self.number();
        if relative { v2(origin.x + x, origin.y + y) } else { v2(x, y) }
    }
}

struct Path {
    paths: Vec<(Vec<V2>, bool)>,
    /// The subpath being added to.
    current: Option<usize>,
    start: V2,
}

impl Path {
    fn begin(&mut self, p: V2) {
        self.paths.push((vec![p], false));
        self.current = Some(self.paths.len() - 1);
        self.start = p;
    }
    /// The subpath being added to, opened at `at` when there is none.
    fn current_at(&mut self, at: V2) -> &mut Vec<V2> {
        if self.current.is_none() {
            self.begin(at);
        }
        let i = self.current.unwrap_or(0);
        &mut self.paths[i].0
    }
}

/// The outline of a character of a font's file at `size` pixels an em, as a path's data from its pen on the baseline, y down.
pub fn outline_in_file(path: &str, size: f32, character: u32) -> Option<String> {
    use std::fmt::Write;
    let font = fonts::font(path)?;
    let glyph = font.metrics.glyph(character)?;
    let scale = size / font.metrics.em as f32;
    let mut data = String::new();
    for contour in font.outline(glyph).iter().filter(|contour| contour.len() > 1) {
        // (From a point on the curve, or between two off it; two off it in a row have one on it between them.)
        let at = |i: usize| contour[i % contour.len()];
        let between = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let start = (0..contour.len()).find(|&i| at(i).2);
        let (from, first) = start.map_or_else(|| (0, between((at(0).0, at(0).1), (at(contour.len() - 1).0, at(contour.len() - 1).1))), |i| (i + 1, (at(i).0, at(i).1)));
        let point = |(x, y): (f32, f32)| format!("{} {}", x * scale, -y * scale);
        let _ = write!(data, "M{}", point(first));
        let mut control: Option<(f32, f32)> = None;
        for i in from..from + contour.len() - usize::from(start.is_some()) {
            let (x, y, on) = at(i);
            match (control, on) {
                (None, true) => _ = write!(data, "L{}", point((x, y))),
                (Some(c), true) => {
                    _ = write!(data, "Q{} {}", point(c), point((x, y)));
                    control = None;
                }
                (None, false) => control = Some((x, y)),
                (Some(c), false) => {
                    _ = write!(data, "Q{} {}", point(c), point(between(c, (x, y))));
                    control = Some((x, y));
                }
            }
        }
        if let Some(c) = control {
            let _ = write!(data, "Q{} {}", point(c), point(first));
        }
        data.push('Z');
    }
    Some(data)
}

/// How far a path goes: left, top, right, bottom; None for one that draws nothing.
pub fn path_reach(data: &str) -> Option<[f32; 4]> {
    let parts = parse_path(data, 1.0);
    let mut points = parts.iter().flat_map(|(points, _)| points).peekable();
    points.peek()?;
    Some(points.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |[l, t, r, b], p| [l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)]))
}

/// An SVG path's `d` flattened into polylines, and whether each subpath was closed (FrogUI's SvgPathParser: curves in 16
/// segments, arcs in 6 a quarter turn, or more where a unit covers `scale` pixels and that would show).
fn parse_path(data: &str, scale: f32) -> Vec<(Vec<V2>, bool)> {
    parse_path_marked(data, scale, None)
}

/// `parse_path`, with where each of its segments ends (`marks::vertices`): a subpath and a point of it, one past them all where it
/// is closed.
fn parse_path_marked(data: &str, scale: f32, mut ends: Option<&mut Vec<(usize, usize)>>) -> Vec<(Vec<V2>, bool)> {
    let mut path = Path { paths: Vec::new(), current: None, start: V2::default() };
    let mut cursor = V2::default();
    let mut last_control = V2::default();
    let mut last_command = b' ';
    let mut tokens = Tokens { t: data.as_bytes(), i: 0 };
    while let Some(command) = tokens.command() {
        let relative = command.is_ascii_lowercase();
        let mut kind = command.to_ascii_uppercase();
        loop {
            match kind {
                b'M' => {
                    let p = tokens.point(relative, cursor);
                    path.begin(p);
                    cursor = p;
                    kind = b'L';
                }
                b'L' => {
                    let p = tokens.point(relative, cursor);
                    path.current_at(cursor).push(p);
                    cursor = p;
                }
                b'H' => {
                    let x = tokens.number();
                    let p = v2(if relative { cursor.x + x } else { x }, cursor.y);
                    path.current_at(cursor).push(p);
                    cursor = p;
                }
                b'V' => {
                    let y = tokens.number();
                    let p = v2(cursor.x, if relative { cursor.y + y } else { y });
                    path.current_at(cursor).push(p);
                    cursor = p;
                }
                b'C' | b'S' => {
                    let c1 = if kind == b'C' {
                        tokens.point(relative, cursor)
                    } else if matches!(last_command, b'C' | b'S') {
                        cursor * 2.0 - last_control
                    } else {
                        cursor
                    };
                    let c2 = tokens.point(relative, cursor);
                    let end = tokens.point(relative, cursor);
                    let p0 = cursor;
                    let points = path.current_at(p0);
                    let bend = |a: V2, b: V2, c: V2| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y) * scale;
                    let steps = curve_steps(bend(p0, c1, c2).max(bend(c1, c2, end)), 0.75);
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let u = 1.0 - t;
                        points.push(sv(u * u * u, p0) + sv(3.0 * u * u * t, c1) + sv(3.0 * u * t * t, c2) + sv(t * t * t, end));
                    }
                    last_control = c2;
                    cursor = end;
                }
                b'Q' | b'T' => {
                    let c = if kind == b'Q' {
                        tokens.point(relative, cursor)
                    } else if matches!(last_command, b'Q' | b'T') {
                        cursor * 2.0 - last_control
                    } else {
                        cursor
                    };
                    let end = tokens.point(relative, cursor);
                    let p0 = cursor;
                    let points = path.current_at(p0);
                    let steps = curve_steps((p0.x - 2.0 * c.x + end.x).hypot(p0.y - 2.0 * c.y + end.y) * scale, 0.25);
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let u = 1.0 - t;
                        points.push(sv(u * u, p0) + sv(2.0 * u * t, c) + sv(t * t, end));
                    }
                    last_control = c;
                    cursor = end;
                }
                b'A' => {
                    let rx = tokens.number();
                    let ry = tokens.number();
                    let rotation = tokens.number();
                    let large = tokens.flag();
                    let sweep = tokens.flag();
                    let end = tokens.point(relative, cursor);
                    let p0 = cursor;
                    arc(path.current_at(p0), p0, rx, ry, rotation, large, sweep, end, scale);
                    cursor = end;
                }
                b'Z' => {
                    if let Some(i) = path.current {
                        path.paths[i].1 = true;
                        cursor = path.start;
                        if let Some(ends) = ends.as_deref_mut() {
                            ends.push((i, usize::MAX));
                        }
                    }
                    // A following command opens a new subpath.
                    path.current = None;
                }
                // An unknown command: stop rather than misread the rest.
                _ => return path.paths,
            }
            if let (Some(ends), Some(i)) = (ends.as_deref_mut(), path.current) {
                // (Opened by a segment without a move, after a `z`: from where that one was.)
                if ends.last().is_none_or(|end| end.0 != i) && path.paths[i].0.len() > 1 {
                    ends.push((i, 0));
                }
                ends.push((i, path.paths[i].0.len() - 1));
            }
            last_command = if kind == b'L' && command.to_ascii_uppercase() == b'M' { b'M' } else { kind };
            if kind == b'Z' || !tokens.peek_is_number() {
                break;
            }
        }
    }
    path.paths
}

/// An endpoint-parameterised elliptical arc, through its centre form (SVG's implementation notes); degenerate radii a
/// straight line.
#[allow(clippy::too_many_arguments)]
fn arc(points: &mut Vec<V2>, p0: V2, rx: f32, ry: f32, rotation_degrees: f32, large: bool, sweep: bool, p1: V2, scale: f32) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || p0 == p1 {
        points.push(p1);
        return;
    }
    let pi = std::f32::consts::PI;
    let phi = rotation_degrees * pi / 180.0;
    let (cos_phi, sin_phi) = (phi.cos(), phi.sin());
    let half = (p0 - p1) * 0.5;
    let p = v2(cos_phi * half.x + sin_phi * half.y, -sin_phi * half.x + cos_phi * half.y);
    // The radii scaled up when they cannot span the endpoints.
    let lambda = (p.x * p.x) / (rx * rx) + (p.y * p.y) / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let numerator = rx * rx * ry * ry - rx * rx * p.y * p.y - ry * ry * p.x * p.x;
    let denominator = rx * rx * p.y * p.y + ry * ry * p.x * p.x;
    let mut factor = if denominator <= 0.0 { 0.0 } else { (numerator / denominator).max(0.0).sqrt() };
    if large == sweep {
        factor = -factor;
    }
    let centre_prime = v2(factor * rx * p.y / ry, -factor * ry * p.x / rx);
    let centre = v2(
        cos_phi * centre_prime.x - sin_phi * centre_prime.y + (p0.x + p1.x) * 0.5,
        sin_phi * centre_prime.x + cos_phi * centre_prime.y + (p0.y + p1.y) * 0.5,
    );
    let angle = |q: V2| ((q.y - centre_prime.y) / ry).atan2((q.x - centre_prime.x) / rx);
    let theta0 = angle(p);
    let theta1 = angle(-p);
    let mut delta = theta1 - theta0;
    let tau = std::f32::consts::TAU;
    if !sweep && delta > 0.0 {
        delta -= tau;
    } else if sweep && delta < 0.0 {
        delta += tau;
    }
    let least = ((delta.abs() / (pi * 0.5) * ARC_SEGMENTS_PER_QUARTER_TURN).ceil() as usize).max(2);
    let segments = turn_steps(rx.max(ry) * scale, delta.abs(), least);
    for i in 1..=segments {
        let theta = theta0 + delta * i as f32 / segments as f32;
        let (x, y) = (rx * theta.cos(), ry * theta.sin());
        points.push(v2(cos_phi * x - sin_phi * y + centre.x, sin_phi * x + cos_phi * y + centre.y));
    }
}

// ---- Form controls drawn through it (the C# LilyTogglePainter). ----

/// A number as C#'s `ToString("0.###")` writes it.
fn f(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// A checkbox or radio button as SVG in CSS pixels, as Edge 158 draws it on Windows (state 0 at rest, 1 under the
/// pointer, 2 pressed): 13 by 13 at its default size; a checkbox a 1 px border with 2 px corners (#767676, #4F4F4F under
/// the pointer, #8D8D8D pressed) on white, checked the accent colour filled (#0075FF, #005CC8, #3793FF) with Chromium's
/// white check mark; a radio button the same colours on a circle, checked a ring of the accent with a dot of three tenths
/// of the size across its middle (Edge 159; a quarter in 158); disabled #F8F8F8 within #D1D1D1 on
/// white, what is under it showing through. A box of another size is drawn at it, as Chromium does.
pub fn toggle_svg(radio: bool, checked: bool, state: u8, disabled: bool, width: f32, height: f32) -> String {
    styled_toggle_svg(radio, checked, state, disabled, width, height, None, false, false)
}

/// Whether a control of this accent is drawn in the dark scheme: its page's (`dark`), or the other one where the accent
/// tells too little from what is beside it (`light`, `#3b3b3b` in the dark one) and tells more there (Edge 159: a contrast of
/// 3 at least).
pub fn accent_in_dark(accent: u32, dark: bool, light: u32) -> bool {
    let channel = |rgba: u32, shift: u32| {
        let v = ((rgba >> shift) & 255) as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let luminance = |rgba: u32| 0.2126 * channel(rgba, 24) + 0.7152 * channel(rgba, 16) + 0.0722 * channel(rgba, 8);
    let contrast = |other: u32| {
        let (a, b) = (luminance(accent) + 0.05, luminance(other) + 0.05);
        a.max(b) / a.min(b)
    };
    let (on_light, on_dark) = (contrast(light), contrast(0x3B3B3BFF));
    if dark { on_dark >= 3.0 || on_dark >= on_light } else { on_light < 3.0 && on_light < on_dark }
}

/// The browser chooses the scheme an accent tells best in (`accent_in_dark`). Disabled controls
/// retain their system palette even if the form has its own accent.
#[allow(clippy::too_many_arguments)]
pub fn styled_toggle_svg(
    radio: bool, checked: bool, state: u8, disabled: bool, width: f32, height: f32, accent: Option<u32>, dark: bool, mixed: bool,
) -> String {
    let dark = match accent {
        Some(accent) if !disabled && (checked || mixed) => accent_in_dark(accent, dark, 0xFFFFFFFF),
        _ => dark,
    };
    // (Disabled, light: a face the page shows through, and what goes over it.)
    let grey = if dark { "#757575" } else { "#7676764d" };
    let border = match (disabled, dark, state) {
        (true, true, _) => "#626262",
        (true, ..) => grey,
        (_, true, 1) => "#acacac",
        (_, true, 2) => "#6e6e6e",
        (_, true, _) => "#858585",
        (_, false, 2) => "#8d8d8d",
        (_, false, 1) => "#4f4f4f",
        _ => "#767676",
    };
    let through = disabled && !dark;
    let face = if dark { "#3b3b3b" } else if through { "none" } else { "#ffffff" };
    let colour = accent.unwrap_or(match (dark, state) {
        (true, 1) => 0xC2E7FFFF,
        (true, 2) => 0x7FC1FFFF,
        (true, _) => 0x99C8FFFF,
        (_, 2) => 0x3793FFFF,
        (_, 1) => 0x005CC8FF,
        _ => 0x0075FFFF,
    });
    let mark = if dark { "#3b3b3b" } else if through { "#ffffff9b" } else { "#ffffff" };
    let accent = if disabled {
        grey.to_string()
    } else if colour & 255 == 255 {
        format!("#{:06x}", colour >> 8)
    } else {
        format!("#{colour:08x}")
    };
    let (width, height) = (width as f64, height as f64);
    let size = width.min(height);
    let (x0, y0) = ((width - size) / 2.0, (height - size) / 2.0);
    let shape = if radio {
        let (cx, cy, r) = (width / 2.0, height / 2.0, size / 2.0 - 0.5);
        if checked {
            format!(
                "<circle cx='{}' cy='{}' r='{}' fill='{face}' stroke='{accent}' stroke-width='1'/><circle cx='{}' cy='{}' r='{}' fill='{accent}'/>",
                f(cx),
                f(cy),
                f(r),
                f(cx),
                f(cy),
                f(size * 0.3)
            )
        } else {
            format!("<circle cx='{}' cy='{}' r='{}' fill='{face}' stroke='{border}' stroke-width='1'/>", f(cx), f(cy), f(r))
        }
    } else if mixed {
        format!(
            "<rect x='{}' y='{}' width='{}' height='{}' rx='2' fill='{accent}'/><rect x='{}' y='{}' width='{}' height='{}' rx='1' fill='{mark}'/>",
            f(x0), f(y0), f(size), f(size), f(x0 + size * 0.15), f(y0 + size * 0.425), f(size * 0.7), f(size * 0.15)
        )
    } else if checked {
        let s = size;
        format!(
            "<rect x='{}' y='{}' width='{}' height='{}' rx='2' fill='{accent}'/><path d='M{} {} L{} {} L{} {}' fill='none' stroke='{mark}' stroke-width='{}'/>",
            f(x0),
            f(y0),
            f(s),
            f(s),
            f(x0 + s * 0.2),
            f(y0 + s * 0.5),
            f(x0 + s * 0.4),
            f(y0 + s * 0.7),
            f(x0 + s * 0.8),
            f(y0 + s * 0.2),
            f(s * 0.16)
        )
    } else {
        format!(
            "<rect x='{}' y='{}' width='{}' height='{}' rx='2' fill='{face}' stroke='{border}' stroke-width='1'/>",
            f(x0 + 0.5),
            f(y0 + 0.5),
            f(size - 1.0),
            f(size - 1.0)
        )
    };
    let under = match (through, radio) {
        (false, _) => String::new(),
        (true, true) => format!("<circle cx='{}' cy='{}' r='{}' fill='#f5f5f5ad'/>", f(width / 2.0), f(height / 2.0), f(size / 2.0)),
        (true, false) => format!("<rect x='{}' y='{}' width='{}' height='{}' rx='2' fill='#f5f5f5ad'/>", f(x0), f(y0), f(size), f(size)),
    };
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' data-lily-stroke='legacy' width='{}' height='{}' viewBox='0 0 {} {}'>{under}{shape}</svg>",
        f(width),
        f(height),
        f(width),
        f(height)
    )
}

/// A drop-down list's arrow as SVG, as Edge 158 draws it: a chevron 8 px wide and 4 deep, its stroke about 1.6 px, in a
/// 10×6 box (`rgba` its colour).
pub fn chevron_svg(rgba: u32) -> String {
    let alpha = (rgba & 0xFF) as f64 / 255.0;
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' data-lily-stroke='legacy' width='10' height='6' viewBox='0 0 10 6'><path d='M1 1 L5 5 L9 1' fill='none' stroke='#{:06x}' stroke-opacity='{}' stroke-width='1.6'/></svg>",
        rgba >> 8,
        f(alpha)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_and_comments_are_read_where_they_end() {
        let cases = [
            ("a &amp; b", "a & b"),
            ("&&amp;&lt;&#65;&#x42;&#X43;", "&&<ABC"),
            ("& foo &amp bar;", "& foo &amp bar;"),
            ("&copy;&#xD800;&#;&;", "&copy;&#xD800;&#;&;"),
            ("é&gt;é&", "é>é&"),
        ];
        for (text, read) in cases {
            assert_eq!(super::decode(text), read, "{text}");
        }
        for (css, read) in [("a/* x */b", "ab"), ("/**/a/*/*/b", "ab"), ("a/* é", "a/* é"), ("a/*1*/b/*", "ab/*"), ("a", "a")] {
            assert_eq!(super::without_comments(css), read, "{css}");
        }
    }

    /// A shape turned by any angle is where that angle puts it: as by the same angle less a whole turn, and as its matrix says.
    #[test]
    fn a_shape_turned_past_half_a_turn_is_where_its_angle_says() {
        let drawn = |transform: &str| {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 30 30'><path transform='{transform}' d='M15 15V2M11 4.5l4 4 4-4' fill='none' stroke='#000' stroke-width='3'/></svg>");
            render(&svg, 60, 60).expect("a picture")
        };
        for degrees in [0, 60, 90, 120, 179, 180, 181, 240, 270, 300, 360, 420, 630, -60, -180, -240, -300, -720] {
            let picture = drawn(&format!("rotate({degrees} 15 15)"));
            let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
            // (Its end, 10 units up from the middle, then turned.)
            let (x, y) = (30.0 + 20.0 * sin, 30.0 - 20.0 * cos);
            assert!(picture[(y as usize * 60 + x as usize) * 4 + 3] > 200, "{degrees}: nothing at {x:.0}, {y:.0}");
            let (e, f) = (15.0 - 15.0 * cos + 15.0 * sin, 15.0 - 15.0 * sin - 15.0 * cos);
            let same = drawn(&format!("matrix({cos} {sin} {} {cos} {e} {f})", -sin));
            let apart = picture.iter().zip(&same).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            assert!(apart <= 16, "{degrees}: {apart} levels from its matrix");
        }
        // (No angle: drawn as it was.)
        for odd in ["rotate(1e400 15 15)", "rotate(-1e400)", "rotate(1e30 15 15)"] {
            drawn(odd);
        }
    }

    #[test]
    fn natural_sizes() {
        assert_eq!(natural_size("<svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'/>"), Some((20.0, 10.0)));
        assert_eq!(natural_size("<svg viewBox='0 0 40 10'></svg>"), Some((300.0, 75.0)));
        assert_eq!(natural_size("<svg viewBox='0 0 10 10' width='30px'></svg>"), Some((30.0, 30.0)));
        assert_eq!(natural_size("<html/>"), None);
    }

    /// Each root, and the size an img of it has in Edge 159 (`naturalWidth` and `naturalHeight`, whole pixels).
    #[test]
    fn an_images_sides_are_those_edge_reads() {
        for (root, natural) in [
            ("width='40' height='20'", (40, 20)),
            ("width='40' height='20' viewBox='0 0 10 10'", (40, 20)),
            ("viewBox='0 0 20 20'", (150, 150)),
            ("viewBox='0 0 20 10'", (300, 150)),
            ("viewBox='0 0 10 20'", (75, 150)),
            ("viewBox='0,0,100,10'", (300, 30)),
            ("width='40' viewBox='0 0 20 10'", (40, 20)),
            ("height='40' viewBox='0 0 20 10'", (80, 40)),
            ("", (300, 150)),
            ("width='100%' height='100%' viewBox='0 0 20 10'", (300, 150)),
            ("width='100%' height='50%'", (300, 150)),
            ("width='40' height='100%'", (40, 150)),
            ("width='40'", (40, 150)),
            ("height='40'", (300, 40)),
            ("width='40.4' height='20.5'", (40, 21)),
            ("width='.4' height='.6'", (0, 1)),
            ("width='0' height='20'", (0, 20)),
            ("width='-4' height='20'", (0, 20)),
            ("width='2em' height='1em'", (32, 16)),
            ("width='2ex' height='1rem'", (14, 16)),
            ("width='1in' height='1cm'", (96, 38)),
            ("width='10mm' height='10pt'", (38, 13)),
            ("width='2pc' height='20Q'", (32, 19)),
            ("width='4e1' height='+20'", (40, 20)),
            ("width=' 40 ' height='20px'", (40, 20)),
            ("width='abc' height='20'", (300, 20)),
            ("width='auto' height='20'", (300, 20)),
            ("width='10vw' height='20'", (0, 20)),
            ("viewBox='0 0 0 10'", (300, 150)),
            ("viewBox='0 0 -4 10'", (300, 150)),
            ("viewBox='1 2 3'", (300, 150)),
            ("width='33.3' viewBox='0 0 20 10'", (33, 17)),
            ("width='2em' height='2em' font-size='10'", (20, 20)),
            ("width='2em' height='2em' style='fill:red;font-size:10px'", (20, 20)),
            ("viewBox='0 0 10 10' preserveAspectRatio='none'", (300, 150)),
        ] {
            let (w, h) = sides(&format!("<svg xmlns='http://www.w3.org/2000/svg' {root}/>")).unwrap().size_in(300.0, 150.0);
            assert_eq!((w.round() as u32, h.round() as u32), natural, "{root}");
        }
        assert_eq!(sides("<html/>"), None);
        // In another default size: a canvas's.
        let boxed = sides("<svg viewBox='0 0 20 10'/>").unwrap();
        assert_eq!((boxed.size_in(100.0, 100.0), boxed.size_in(400.0, 50.0)), ((100.0, 50.0), (100.0, 50.0)));
    }

    #[test]
    fn a_sizeless_image_fills_its_area() {
        assert_eq!(sizeless_in("<svg viewBox='0 0 20 20'/>", 48.0, 30.0), Some((30.0, 30.0)));
        assert_eq!(sizeless_in("<svg viewBox='0 0 40 10'/>", 48.0, 30.0), Some((48.0, 12.0)));
        assert_eq!(sizeless_in("<svg/>", 48.0, 30.0), Some((48.0, 30.0)));
        assert_eq!(sizeless_in("<svg width='10'/>", 48.0, 30.0), Some((10.0, 30.0)));
        assert_eq!(sizeless_in("<svg width='10' viewBox='0 0 20 10'/>", 48.0, 30.0), Some((10.0, 5.0)));
        assert_eq!(sizeless_in("<svg width='20' height='10'/>", 48.0, 30.0), None);
        assert_eq!(sizeless_in("<html/>", 48.0, 30.0), None);
    }

    /// Without a view box, a picture is stretched over its pixels (Edge 159: a background of `background-size: 100px 30px`).
    #[test]
    fn a_picture_without_a_view_box_is_stretched() {
        for (size, stretched) in [("width='20' height='10'", true), ("width='20' height='10' preserveAspectRatio='xMinYMin meet'", true), ("viewBox='0 0 20 10'", false)] {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' {size}><rect width='20' height='10' fill='#ff0000'/></svg>");
            let rgba = render(&svg, 20, 40).unwrap();
            assert_eq!([rgba[3], rgba[rgba.len() - 1]], if stretched { [255, 255] } else { [0, 0] }, "{size}");
        }
    }

    #[test]
    fn preserve_aspect_ratio_aligns_and_slices() {
        // A 2 by 1 view box, its left half red and its right half blue, in 4 by 4 pixels.
        let svg = |aspect: &str| format!("<svg viewBox='0 0 2 1' preserveAspectRatio='{aspect}'><rect width='1' height='1' fill='#ff0000'/><rect x='1' width='1' height='1' fill='#0000ff'/></svg>");
        let px = |rgba: &[u8], x: usize, y: usize| [rgba[(y * 4 + x) * 4], rgba[(y * 4 + x) * 4 + 2], rgba[(y * 4 + x) * 4 + 3]];
        // meet (the default): 4 by 2, centred: rows 1 and 2 painted, rows 0 and 3 empty.
        let meet = render(&svg("xMidYMid meet"), 4, 4).unwrap();
        assert_eq!(px(&meet, 0, 1), [255, 0, 255]);
        assert_eq!(px(&meet, 0, 0)[2], 0);
        // xMinYMin slice: 8 by 4 from the top left corner: all of it red, the blue half cut.
        let slice = render(&svg("xMinYMin slice"), 4, 4).unwrap();
        assert_eq!(px(&slice, 0, 0), [255, 0, 255]);
        assert_eq!(px(&slice, 3, 3), [255, 0, 255]);
        // xMaxYMid slice: the right half shown, blue.
        let right = render(&svg("xMaxYMid slice"), 4, 4).unwrap();
        assert_eq!(px(&right, 0, 0), [0, 255, 255]);
        // xMinYMax meet: at the bottom.
        let bottom = render(&svg("xMinYMax meet"), 4, 4).unwrap();
        assert_eq!(px(&bottom, 0, 3)[2], 255);
        assert_eq!(px(&bottom, 0, 1)[2], 0);
    }

    #[test]
    fn an_image_draws_the_picture_given_masked_and_sliced() {
        // A 2 by 1 picture, red then blue, sliced into 4 by 4 from the left and masked by a disc (Discord's avatars).
        let picture = Picture::Pixels(2, 1, std::sync::Arc::from(vec![255u8, 0, 0, 255, 0, 0, 255, 255]));
        let svg = "<svg width='4' height='4'><defs><mask id='m' maskContentUnits='objectBoundingBox'><circle fill='white' cx='0.5' cy='0.5' r='0.5'/></mask></defs><image href='a.png' width='4' height='4' preserveAspectRatio='xMinYMid slice' mask='url(#m)'/></svg>";
        let px = |rgba: &[u8], x: usize, y: usize| [rgba[(y * 4 + x) * 4], rgba[(y * 4 + x) * 4 + 2], rgba[(y * 4 + x) * 4 + 3]];
        let given = picture.clone();
        let rgba = with_images(Box::new(move |href| (href == "a.png").then(|| given.clone())), || render(svg, 4, 4)).unwrap();
        // The left half of the picture only (red), in the disc; its corner outside it.
        let red = |p: [u8; 3]| p[0] > 200 && p[1] < 64 && p[2] == 255;
        assert!(red(px(&rgba, 1, 1)) && red(px(&rgba, 2, 2)), "{:?} {:?}", px(&rgba, 1, 1), px(&rgba, 2, 2));
        assert!(px(&rgba, 0, 0)[2] < 128, "the corner, mostly outside the disc: {:?}", px(&rgba, 0, 0));
        // Not given: nothing.
        let none = render(svg, 4, 4).unwrap();
        assert_eq!(none[(1 * 4 + 1) * 4 + 3], 0);
    }

    /// A picture cut to a path that changes at each frame (a gauge's): kept from its second drawing on, it shows what
    /// drawing it alone shows.
    #[test]
    fn a_picture_drawn_again_at_its_place_shows_the_same() {
        let picture: Arc<[u8]> = (0..90 * 90)
            .flat_map(|i| {
                let (x, y) = (i % 90, i / 90);
                [(x * 2) as u8, (y * 2) as u8, 90, if (x as i32 - 45).pow(2) + (y as i32 - 45).pow(2) < 900 { 0 } else { (255 - x) as u8 }]
            })
            .collect::<Vec<u8>>()
            .into();
        let frame = |i: usize, picture: Arc<[u8]>| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><clipPath id="c"><path d="M50 50L0 100L0 0L{} 0Z"/></clipPath>
                <rect width="60" height="40" fill="teal"/><image href="p" x="3.3" y="2" width="93" height="95" clip-path="url(#c)" opacity="{}"/></svg>"#,
                10 + i * 20,
                if i == 3 { 0.5 } else { 1.0 }
            );
            with_images(Box::new(move |_| Some(Picture::Pixels(90, 90, picture.clone()))), || render(&svg, 300, 300)).unwrap()
        };
        for i in 0..5 {
            // (Pixels of its own each time: never drawn before.)
            let alone = frame(i, picture.to_vec().into());
            let again = frame(i, picture.clone());
            // (As they are seen: a colour under next to no alpha is no matter.)
            let seen = |p: &[u8; 4]| [0, 1, 2, 3].map(|k| if k == 3 { i32::from(p[3]) } else { i32::from(p[k]) * i32::from(p[3]) / 255 });
            for (a, b) in alone.as_chunks::<4>().0.iter().zip(again.as_chunks::<4>().0) {
                assert!(seen(a).iter().zip(seen(b)).all(|(a, b)| a.abs_diff(b) <= 1), "frame {i}: {a:?}, then {b:?}");
            }
            assert!(again.iter().skip(3).step_by(4).filter(|&&a| a != 0).count() > 2000);
        }
    }

    #[test]
    fn an_image_draws_another_svg_at_its_own_size_or_ratio() {
        // A picture of 2 by 1: its left half red, its right one blue.
        let inner = "<svg xmlns='http://www.w3.org/2000/svg' width='2' height='1'><rect width='1' height='1' fill='red'/><rect x='1' width='1' height='1' fill='blue'/></svg>";
        let drawn = |attributes: &str| {
            let svg = format!("<svg width='8' height='8'><image xlink:href='b.svg' {attributes}/></svg>");
            assert_eq!(image_hrefs(&svg), ["b.svg"]);
            let given: std::sync::Arc<str> = inner.into();
            with_images(Box::new(move |href| (href == "b.svg").then(|| Picture::Svg(given.clone()))), || render(&svg, 8, 8)).unwrap()
        };
        let px = |rgba: &[u8], x: usize, y: usize| {
            let p = &rgba[(y * 8 + x) * 4..][..4];
            if p[3] == 0 { '.' } else if p[0] > 200 { 'r' } else if p[2] > 200 { 'b' } else { '?' }
        };
        let whole = drawn("width='8' height='8'");
        assert_eq!([px(&whole, 3, 1), px(&whole, 3, 4), px(&whole, 4, 4), px(&whole, 4, 6)], ['.', 'r', 'b', '.']);
        // Its own size, and its ratio by the width it says.
        let own = drawn("x='1' y='1'");
        assert_eq!([px(&own, 0, 1), px(&own, 1, 1), px(&own, 2, 1), px(&own, 3, 1), px(&own, 1, 2)], ['.', 'r', 'b', '.', '.']);
        let wide = drawn("width='4'");
        assert_eq!([px(&wide, 1, 1), px(&wide, 2, 1), px(&wide, 4, 1), px(&wide, 1, 2)], ['r', 'b', '.', '.']);
        let slice = drawn("width='4' height='8' preserveAspectRatio='xMaxYMid slice'");
        assert_eq!([px(&slice, 0, 0), px(&slice, 3, 7), px(&slice, 4, 4)], ['b', 'b', '.']);
    }

    #[test]
    fn a_large_picture_is_averaged_down() {
        // A checkerboard of black and white, a pixel each, 64 by 64 shown in 4 by 4: grey, not black nor white.
        let board: Vec<u8> = (0..64 * 64).flat_map(|i| [[0u8, 0, 0, 255], [255, 255, 255, 255]][(i % 64 + i / 64) % 2]).collect();
        let picture = Picture::Pixels(64, 64, board.into());
        let svg = "<svg width='4' height='4'><image href='a.png' width='4' height='4'/></svg>";
        let rgba = with_images(Box::new(move |_| Some(picture.clone())), || render(svg, 4, 4)).unwrap();
        assert!(rgba.chunks(4).all(|p| (120..=136).contains(&p[0]) && p[3] == 255), "{rgba:?}");
    }

    #[test]
    fn a_square_fills_its_pixels() {
        let rgba = render("<svg width='4' height='4'><rect x='1' y='1' width='2' height='2' fill='#ff0000'/></svg>", 4, 4).unwrap();
        let px = |x: usize, y: usize| &rgba[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4];
        assert_eq!(px(1, 1), &[255, 0, 0, 255]);
        assert_eq!(px(2, 2), &[255, 0, 0, 255]);
        assert_eq!(px(0, 0)[3], 0);
        // Bled: the transparent corner takes its visible neighbour's colour.
        assert_eq!(&px(0, 0)[..3], &[255, 0, 0]);
    }

    #[test]
    fn paths_flatten_as_frogui() {
        let p = parse_path("M0 0 L10 0 10 10z m1 1 h2 v2 Z", 1.0);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].0, vec![v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0, 10.0)]);
        assert!(p[0].1);
        assert_eq!(p[1].0, vec![v2(1.0, 1.0), v2(3.0, 1.0), v2(3.0, 3.0)]);
        assert_eq!(parse_path("M0 0 C 0 10 10 10 10 0", 1.0)[0].0.len(), 17);
        assert_eq!(parse_path("M.5.5l.486.9", 1.0)[0].0[1], v2(0.986, 1.4));
    }

    /// A large circle is one, however it is written: no point of its outline is seen off it (a gauge's arc was a polygon
    /// of six sides a quarter turn, 2 px off).
    #[test]
    fn a_large_arc_is_round() {
        for scale in [0.2f32, 1.0, 2.0, 7.0] {
            let points = parse_path("M13 143A130 130 0 1 1 143 273", scale).remove(0).0;
            for w in points.windows(2) {
                let middle = (w[0] + w[1]) * 0.5 - v2(143.0, 143.0);
                let off = (130.0 - middle.x.hypot(middle.y)) * scale;
                assert!(off.abs() < 0.06 || (scale < 1.0 && off < 0.5), "{off} px off at {scale}");
            }
        }
        let small = parse_path("M1 5A4 4 0 1 1 5 9", 1.0).remove(0).0;
        assert!(small.len() <= 20, "a small one keeps its pieces");
        let bend = parse_path("M0 0C0 400 400 400 400 0", 2.0).remove(0).0;
        assert!(bend.len() > 40);
    }

    #[test]
    fn styles_and_transforms() {
        let svg = "<svg width='10' height='10'><style>.a{fill:#00ff00}</style><g transform='translate(5 0)'><rect class='a' width='5' height='10'/></g></svg>";
        let rgba = render(svg, 10, 10).unwrap();
        assert_eq!(&rgba[(5 * 10 + 7) * 4..(5 * 10 + 7) * 4 + 4], &[0, 255, 0, 255]);
        assert_eq!(rgba[(5 * 10 + 2) * 4 + 3], 0);
        assert_eq!(f(2.6000000000000001), "2.6");
        assert_eq!(f(13.0), "13");
        assert!(toggle_svg(false, true, 0, false, 13.0, 13.0).contains("M2.6 6.5 L5.2 9.1 L10.4 2.6"));
    }

    fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let at = (y * width + x) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    #[test]
    fn native_toggle_palette_preserves_accent_keeps_the_mark_legible_and_mutes_disabled_controls() {
        let draw = |accent, disabled, dark| styled_toggle_svg(false, true, 0, disabled, 20.0, 20.0, Some(accent), dark, false);
        let green = draw(0x06715EFF, false, false);
        assert!(green.contains("stroke='#ffffff'"));
        assert_eq!(pixel(&render(&green, 20, 20).unwrap(), 20, 4, 4), [6, 113, 94, 255]);
        let yellow = draw(0xFFCC44FF, false, false);
        assert!(yellow.contains("stroke='#3b3b3b'"));
        assert_eq!(pixel(&render(&yellow, 20, 20).unwrap(), 20, 4, 4), [255, 204, 68, 255]);
        assert_eq!(draw(0xFFCC44FF, true, true), draw(0x06715EFF, true, true));
        assert_ne!(draw(0xFFCC44FF, true, true), draw(0xFFCC44FF, true, false));
        // Disabled, light: what is under it shows through, the same greys as before on white.
        let on = |rgba: [u8; 4], under: f64| rgba.map(|c| (f64::from(c) * f64::from(rgba[3]) / 255.0 + under * (1.0 - f64::from(rgba[3]) / 255.0)).round() as i32)[0];
        let near = |got: i32, wanted: i32| assert!((got - wanted).abs() <= 1, "{got}, not {wanted}");
        for (radio, checked, at, white, black) in [(false, false, 10, 0xF8, 166), (true, false, 10, 0xF8, 166), (false, true, 4, 0xD1, 152), (true, true, 10, 0xD1, 152)] {
            let drawn = render(&styled_toggle_svg(radio, checked, 0, true, 20.0, 20.0, None, false, false), 20, 20).unwrap();
            let middle = pixel(&drawn, 20, at, at);
            near(on(middle, 255.0), white);
            near(on(middle, 0.0), black);
        }
    }

    #[test]
    fn a_linear_gradient_runs_across_the_box() {
        let svg = "<svg width='10' height='2'><linearGradient id='g'><stop offset='0' stop-color='#000'/><stop offset='1' stop-color='#ff0000'/></linearGradient>\
                   <rect width='10' height='2' fill='url(#g)'/></svg>";
        let rgba = render(svg, 10, 2).unwrap();
        // Pixel centres at t = 0.05 … 0.95 (plus Skia's 1e-5).
        assert_eq!(pixel(&rgba, 10, 0, 0), [13, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 10, 9, 1), [242, 0, 0, 255]);
        // Vertical in user space, through href, with the stops of the template.
        let svg = "<svg width='2' height='10'><linearGradient id='a'><stop offset='0' stop-color='#000'/><stop offset='1' stop-color='#ff0000'/></linearGradient>\
                   <linearGradient id='v' href='#a' gradientUnits='userSpaceOnUse' x2='0' y2='10'/><rect width='2' height='10' fill='url(#v)'/></svg>";
        let rgba = render(svg, 2, 10).unwrap();
        assert_eq!(pixel(&rgba, 2, 1, 0), [13, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 2, 0, 9), [242, 0, 0, 255]);
    }

    #[test]
    fn spread_stop_opacity_and_radial_gradients() {
        let svg = "<svg width='20' height='1'><linearGradient id='g' x2='0.5' spreadMethod='reflect'><stop offset='0' stop-color='#000'/><stop offset='1' stop-color='#fff' stop-opacity='0.5'/></linearGradient>\
                   <rect width='20' height='1' fill='url(#g)'/></svg>";
        let rgba = render(svg, 20, 1).unwrap();
        // Reflected: the right half mirrors the left one.
        assert_eq!(pixel(&rgba, 20, 2, 0), pixel(&rgba, 20, 17, 0));
        assert_eq!(pixel(&rgba, 20, 9, 0)[3], round_even(255.0 * (1.0 - 0.5 * 0.95)) as u8);
        let svg = "<svg width='21' height='21'><radialGradient id='r'><stop offset='0' stop-color='#ffffff'/><stop offset='1' stop-color='#0000ff'/></radialGradient>\
                   <rect width='21' height='21' fill='url(#r)'/></svg>";
        let rgba = render(svg, 21, 21).unwrap();
        assert_eq!(pixel(&rgba, 21, 10, 10), [255, 255, 255, 255]);
        assert_eq!(pixel(&rgba, 21, 0, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn a_css_conic_gradient_turns_around_its_point() {
        // What the compiler writes for a box in a foreignObject (its `foreign_box`): from the top, clockwise.
        let svg = "<svg width='20' height='20'><linearGradient id='g' data-lily-conic='0' data-lily-css='' gradientUnits='userSpaceOnUse' x1='10' y1='10' x2='10' y2='10'>\
                   <stop offset='-0.25' stop-color='#000'/><stop offset='0.25' stop-color='#ff0000'/><stop offset='0.5' stop-color='#ff0000'/><stop offset='0.5' stop-color='#0000ff'/>\
                   </linearGradient><rect width='20' height='20' fill='url(#g)'/></svg>";
        let rgba = render(svg, 20, 20).unwrap();
        // Right after the top, half of the way from the stop before the start; the lower right, then the left.
        assert!((pixel(&rgba, 20, 10, 0)[0] as i32 - 131).abs() <= 2, "{:?}", pixel(&rgba, 20, 10, 0));
        assert_eq!(pixel(&rgba, 20, 15, 15), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 20, 2, 12), [0, 0, 255, 255]);
    }

    #[test]
    fn what_paints_a_solid_colour_or_nothing() {
        let one = "<svg width='4' height='4'><linearGradient id='g'><stop stop-color='#00ff00' stop-opacity='0.5'/></linearGradient><rect width='4' height='4' fill='url(#g)'/></svg>";
        assert_eq!(pixel(&render(one, 4, 4).unwrap(), 4, 1, 1), [0, 255, 0, 128]);
        let none = "<svg width='4' height='4'><linearGradient id='g'/><rect width='4' height='4' fill='url(#g) red'/></svg>";
        assert_eq!(pixel(&render(none, 4, 4).unwrap(), 4, 1, 1)[3], 0);
        // objectBoundingBox on a horizontal line: its fallback, or nothing.
        let line = "<svg width='4' height='4'><linearGradient id='g'><stop stop-color='#000'/><stop offset='1' stop-color='#fff'/></linearGradient>\
                    <line x1='0' y1='2' x2='4' y2='2' stroke='url(#g) #ff0000' stroke-width='2'/></svg>";
        assert_eq!(pixel(&render(line, 4, 4).unwrap(), 4, 1, 1), [255, 0, 0, 255]);
        let current = "<svg width='4' height='4' color='#0000ff'><rect width='4' height='4' fill='currentColor'/></svg>";
        assert_eq!(pixel(&render(current, 4, 4).unwrap(), 4, 1, 1), [0, 0, 255, 255]);
    }

    #[test]
    fn an_svg_whose_overflow_is_visible_draws_past_its_box() {
        // Tadpole's graph: wires in an svg of 1×1 px whose overflow is visible.
        let wire = "<svg xmlns='http://www.w3.org/2000/svg' overflow='visible'><path d='M10 10 L50 30' stroke='#ff0000' stroke-width='4'/></svg>";
        let area = overflow_area(wire, 1.0, 1.0).expect("past its box");
        // Its box's corner, and the path's ends, its stroke's reach around them.
        assert!(area[0] <= 0.0 && area[1] <= 0.0, "{area:?}");
        assert!(area[2] >= 52.0 && area[3] >= 32.0 && area[2] <= 60.0 && area[3] <= 40.0, "{area:?}");
        let (w, h) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
        let rgba = render_area(wire, w, h, 1.0, 1.0, area).unwrap();
        // The middle of the path, at (30, 20) in user units, is drawn where it falls in the area.
        let (x, y) = ((30.0 - area[0]) as usize, (20.0 - area[1]) as usize);
        assert_eq!(pixel(&rgba, w as usize, x, y), [255, 0, 0, 255]);
        // Twice the pixels: the same picture, twice as fine.
        let fine = render_area(wire, 2 * w, 2 * h, 1.0, 1.0, area).unwrap();
        assert_eq!(pixel(&fine, 2 * w as usize, 2 * x, 2 * y), [255, 0, 0, 255]);
        // Hidden (svg.css's default, no attribute), with a view box, or all within its box: drawn in its box, as before.
        assert_eq!(overflow_area(&wire.replace(" overflow='visible'", ""), 1.0, 1.0), None);
        assert_eq!(overflow_area(&wire.replace("overflow='visible'", "overflow='hidden'"), 1.0, 1.0), None);
        // (Its view box fitted in the box: here a unit is a pixel too.)
        assert!(overflow_area(&wire.replace("overflow='visible'", "overflow='visible' viewBox='0 0 1 1'"), 1.0, 1.0).is_some());
        assert_eq!(overflow_area(wire, 100.0, 100.0), None);
        // Its corner past its box too (a path above and left of it).
        let up = "<svg xmlns='http://www.w3.org/2000/svg' overflow='visible'><path d='M-20 -10 L5 5' stroke='#ff0000'/></svg>";
        let area = overflow_area(up, 10.0, 10.0).expect("past its box");
        assert!(area[0] <= -21.0 && area[1] <= -11.0 && area[2] >= 10.0 && area[3] >= 10.0, "{area:?}");
    }

    #[test]
    fn clip_paths_clip() {
        let svg = "<svg width='10' height='10'><clipPath id='c'><rect x='2' y='2' width='4' height='4'/></clipPath>\
                   <g clip-path='url(#c)'><rect width='10' height='10' fill='#ff0000'/></g></svg>";
        let rgba = render(svg, 10, 10).unwrap();
        assert_eq!(pixel(&rgba, 10, 3, 3), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 10, 7, 7)[3], 0);
        // objectBoundingBox: the left half of the rect.
        let svg = "<svg width='10' height='10'><clipPath id='c' clipPathUnits='objectBoundingBox'><rect width='.5' height='1'/></clipPath>\
                   <rect x='2' y='0' width='8' height='10' fill='#ff0000' clip-path='url(#c)'/></svg>";
        let rgba = render(svg, 10, 10).unwrap();
        assert_eq!(pixel(&rgba, 10, 5, 5), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 10, 6, 5)[3], 0);
        // A reference to nothing does not clip; an empty clipPath clips everything.
        let svg = "<svg width='4' height='4'><clipPath id='e'/><rect width='4' height='4' fill='#ff0000' clip-path='url(#missing)'/>\
                   <rect width='2' height='4' fill='#0000ff' clip-path='url(#e)'/></svg>";
        assert_eq!(pixel(&render(svg, 4, 4).unwrap(), 4, 0, 0), [255, 0, 0, 255]);
        // clip-rule evenodd leaves the hole of a ring; the clipPath's own clip-path intersects.
        let svg = "<svg width='10' height='10'><clipPath id='h'><rect width='5' height='10'/></clipPath><clipPath id='r' clip-path='url(#h)'>\
                   <path clip-rule='evenodd' d='M0 0h10v10h-10z M3 3h4v4h-4z'/></clipPath><rect width='10' height='10' fill='#ff0000' clip-path='url(#r)'/></svg>";
        let rgba = render(svg, 10, 10).unwrap();
        assert_eq!(pixel(&rgba, 10, 1, 1), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 10, 4, 4)[3], 0);
        assert_eq!(pixel(&rgba, 10, 8, 1)[3], 0);
    }

    #[test]
    fn text_is_set_in_the_platforms_fonts_and_anchored() {
        if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
            return;
        }
        let ink = |svg: &str| -> (usize, usize) {
            let rgba = render(svg, 100, 30).unwrap();
            let columns: Vec<usize> = (0..100).filter(|&x| (0..30).any(|y| rgba[(y * 100 + x) * 4 + 3] > 128)).collect();
            (columns[0], columns[columns.len() - 1])
        };
        // Four H of Arial at 16 px: 1479 units each, 46.2 px; centred on x = 50.
        let (l, r) = ink("<svg width='100' height='30'><text x='50' y='20' font-family='Arial' font-size='16' text-anchor='middle'>HHHH</text></svg>");
        assert!(((l + r) as f64 / 2.0 - 50.0).abs() <= 1.5, "{l}..{r}");
        assert!((40..=46).contains(&(r - l)), "{l}..{r}");
        // A tspan's dx moves what follows; lowered attribute names (an HTML parser's) read as SVG's.
        let (l2, _) = ink("<svg width='100' height='30'><text x='10' y='20' font-family='Arial'><tspan dx='20'>H</tspan></text></svg>");
        assert!((29..=32).contains(&l2), "{l2}");
        let lowered = "<svg width='10' height='1'><linearGradient id='g' gradienttransform='rotate(180 .5 .5)'><stop offset='0' stop-color='#000'/><stop offset='1' stop-color='#ff0000'/></linearGradient><rect width='10' height='1' fill='url(#g)'/></svg>";
        assert_eq!(render(lowered, 10, 1).unwrap()[0], 242);
    }

    #[test]
    fn a_nested_svg_is_a_viewport() {
        // At (5, 0), 5 by 5, its 1 by 1 view box scaled 5 times: a 2 by 2 rect fills it, clipped to it.
        let svg = "<svg width='10' height='10'><svg x='5' y='0' width='5' height='5' viewBox='0 0 1 1'><rect width='2' height='2' fill='#ff0000'/></svg></svg>";
        let rgba = render(svg, 10, 10).unwrap();
        assert_eq!(pixel(&rgba, 10, 6, 1), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 10, 6, 7)[3], 0);
        assert_eq!(pixel(&rgba, 10, 1, 1)[3], 0);
    }

    /// A mask's, a pattern's and a clip path's content inherit from where they stand, not from what they are on, nor the
    /// initial values (Chromium 158): `fill: white` around the mask shows its rect; their ancestors' opacity stays out.
    #[test]
    fn resources_inherit_from_their_own_ancestors() {
        let at = |svg: &str| pixel(&render(svg, 10, 10).unwrap(), 10, 5, 5);
        let rect = "<rect width='10' height='10'/>";
        let mask = |around: &str| at(&format!("<svg width='10' height='10'><g {around}><mask id='m'>{rect}</mask></g><rect width='10' height='10' fill='#f00' mask='url(#m)'/></svg>"));
        assert_eq!(mask("fill='#fff' opacity='.1'"), [255, 0, 0, 255]);
        assert_eq!(mask("")[3], 0);
        let pattern = format!("<svg width='10' height='10' fill='#0f0'><pattern id='p' width='10' height='10' patternUnits='userSpaceOnUse'>{rect}</pattern><rect width='10' height='10' fill='url(#p)'/></svg>");
        assert_eq!(at(&pattern), [0, 255, 0, 255]);
        // A text cuts its words out (its font and size inherited): some of the red is left, not all of it.
        let clip = "<svg width='100' height='40' font-size='30' font-family='Arial'><clipPath id='c'><text x='0' y='30'>HH</text></clipPath><rect width='100' height='40' fill='#f00' clip-path='url(#c)'/></svg>";
        let ink = render(clip, 100, 40).unwrap().chunks(4).filter(|p| p[3] > 128).count();
        if ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"].iter().any(|f| std::path::Path::new(f).exists()) {
            assert!((200..800).contains(&ink), "{ink}");
        }
    }

    #[test]
    fn group_opacity_masks_and_patterns() {
        // Two overlapping squares in a faded group fade together: the overlap is as light as the rest.
        let svg = "<svg width='3' height='1'><g opacity='0.5'><rect width='2' height='1' fill='#ff0000'/><rect x='1' width='2' height='1' fill='#ff0000'/></g></svg>";
        let rgba = render(svg, 3, 1).unwrap();
        assert_eq!(pixel(&rgba, 3, 0, 0), pixel(&rgba, 3, 1, 0));
        assert_eq!(pixel(&rgba, 3, 1, 0)[3], 128);
        // A shape alone keeps the opacity folded into its paint.
        let one = "<svg width='1' height='1'><rect width='1' height='1' fill='#ff0000' opacity='0.5'/></svg>";
        assert_eq!(pixel(&render(one, 1, 1).unwrap(), 1, 0, 0), [255, 0, 0, 128]);
        // A mask of white on the left half.
        let svg = "<svg width='4' height='1'><mask id='m'><rect width='2' height='1' fill='#fff'/></mask><rect width='4' height='1' fill='#0000ff' mask='url(#m)'/></svg>";
        let rgba = render(svg, 4, 1).unwrap();
        assert_eq!(pixel(&rgba, 4, 0, 0), [0, 0, 255, 255]);
        assert_eq!(pixel(&rgba, 4, 3, 0)[3], 0);
        // A pattern of 2 by 2 tiles, red on its left column.
        let svg = "<svg width='4' height='2'><pattern id='p' width='2' height='2' patternUnits='userSpaceOnUse'><rect width='1' height='2' fill='#ff0000'/></pattern>\
                   <rect width='4' height='2' fill='url(#p)'/></svg>";
        let rgba = render(svg, 4, 2).unwrap();
        assert_eq!(pixel(&rgba, 4, 2, 1), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 4, 3, 1)[3], 0);
    }

    /// `Raster::rows` as it was first written: every edge looked at for every sub-row, every pixel of a run added to.
    fn rows_plainly(contours: &[Vec<V2>], even_odd: bool, msaa: bool, width: usize, height: usize) -> Vec<f32> {
        let mut all = vec![0.0f32; width * height];
        for row in 0..height {
            for sub in 0..(if msaa { SAMPLES.len() } else { SUB_ROWS }) {
                let y = if msaa { row as f32 + 0.5 + SAMPLES[sub].1 } else { row as f32 + (sub as f32 + 0.5) / SUB_ROWS as f32 };
                let mut crossings = Vec::new();
                for contour in contours {
                    for i in 0..contour.len() {
                        let (a, c) = (contour[i], contour[(i + 1) % contour.len()]);
                        let direction = if a.y <= y && c.y > y { 1 } else if c.y <= y && a.y > y { -1 } else { continue };
                        crossings.push((a.x + (c.x - a.x) * (y - a.y) / (c.y - a.y), direction));
                    }
                }
                crossings.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
                let mut winding = 0;
                for i in 0..crossings.len().max(1) - 1 {
                    winding += crossings[i].1;
                    if !(if even_odd { i % 2 == 0 } else { winding != 0 }) {
                        continue;
                    }
                    for x in 0..width {
                        let (x0, x1) = (crossings[i].0.clamp(0.0, width as f32), crossings[i + 1].0.clamp(0.0, width as f32));
                        all[row * width + x] += if msaa {
                            let at = x as f32 + 0.5 + SAMPLES[sub].0;
                            if crossings[i].0 <= at && at < crossings[i + 1].0 { 0.25 } else { 0.0 }
                        } else {
                            (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0) / SUB_ROWS as f32
                        };
                    }
                }
            }
        }
        all
    }

    #[test]
    fn a_shapes_coverage_by_runs_is_what_adding_each_pixel_gives() {
        let mut state = 0xD1B5_4A32_D192_ED03u64;
        let mut random = move |to: f32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 24) as f32 * to
        };
        for round in 0..300 {
            let (width, height) = (1 + random(40.0) as usize, 1 + random(30.0) as usize);
            // Shapes that leave the canvas, whole coordinates and level edges among them.
            let contours: Vec<Vec<V2>> = (0..1 + round % 4)
                .map(|_| {
                    (0..3 + random(7.0) as usize)
                        .map(|_| {
                            let p = v2(random(width as f32 * 1.6) - width as f32 * 0.3, random(height as f32 * 1.6) - height as f32 * 0.3);
                            if round % 3 == 0 { v2(p.x.round(), p.y.round()) } else { p }
                        })
                        .collect()
                })
                .collect();
            for (even_odd, msaa) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut raster = Raster::new(width, height);
                raster.msaa = msaa;
                let plainly = rows_plainly(&contours, even_odd, msaa, width, height);
                let band = height / 3..height - height / 4;
                // Twice: nothing of a shape is left for the next.
                for within in [0..usize::MAX, band] {
                    let mut all = vec![0.0f32; width * height];
                    raster.rows(&contours, even_odd, within.clone(), |row, left, coverage| {
                        assert!(within.contains(&row));
                        all[row * width + left..][..coverage.len()].copy_from_slice(coverage);
                    });
                    for (at, (a, b)) in all.iter().zip(&plainly).enumerate() {
                        let b = if within.contains(&(at / width)) { *b } else { 0.0 };
                        assert!((a - b).abs() < 1e-4, "round {round}, pixel {} {}: {a}, not {b}", at % width, at / width);
                    }
                }
            }
        }
    }

    /// `bleed` as it was first written: each pixel's eight neighbours looked at, a copy of the picture for each pass.
    fn bleed_plainly(width: usize, height: usize, rgba: &mut [u8]) {
        for pass in 0..2 {
            let source = rgba.to_vec();
            let mut changed = false;
            let seen = |x: usize, y: usize| {
                let p = (y * width + x) * 4;
                source[p + 3] != 0 || (pass > 0 && source[p..p + 3].iter().any(|&c| c != 0))
            };
            for y in 0..height {
                for x in 0..width {
                    if seen(x, y) {
                        continue;
                    }
                    let (mut sum, mut n) = ([0u32; 3], 0);
                    for ny in y.saturating_sub(1)..(y + 2).min(height) {
                        for nx in x.saturating_sub(1)..(x + 2).min(width) {
                            if (nx, ny) != (x, y) && seen(nx, ny) {
                                for (s, &c) in sum.iter_mut().zip(&source[(ny * width + nx) * 4..]) {
                                    *s += u32::from(c);
                                }
                                n += 1;
                            }
                        }
                    }
                    if n > 0 {
                        for (at, s) in sum.iter().enumerate() {
                            rgba[(y * width + x) * 4 + at] = (s / n) as u8;
                        }
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    #[test]
    fn bleeding_by_rows_gives_what_looking_at_each_pixel_gives() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let sizes = [(1, 1), (1, 7), (7, 1), (2, 2), (3, 5), (8, 8), (9, 4), (17, 13), (40, 31)];
        for (round, &(width, height)) in sizes.iter().cycle().take(sizes.len() * 40).enumerate() {
            // From almost nothing drawn to almost all; black pixels seen, colours left under no alpha.
            let share = (round % 10) as u64;
            let mut rgba: Vec<u8> = Vec::new();
            for _ in 0..width * height {
                let r = random();
                let mut p = (r as u32).to_le_bytes();
                p[3] = if (r >> 32) % 10 < share { p[3].max(1) } else { 0 };
                if (r >> 40) % 4 != 0 && p[3] == 0 || (r >> 44) % 8 == 0 {
                    p[..3].fill(0);
                }
                rgba.extend(p);
            }
            let mut plainly = rgba.clone();
            bleed_plainly(width, height, &mut plainly);
            bleed(width, height, &mut rgba);
            assert!(rgba == plainly, "{width} by {height}, round {round}");
        }
        // A few pixels far from each other.
        for round in 0..60 {
            let (width, height) = (1 + (random() % 400) as usize, 1 + (random() % 40) as usize);
            let mut rgba = vec![0u8; width * height * 4];
            for _ in 0..random() % 7 {
                let at = (random() % (width * height) as u64) as usize * 4;
                rgba[at..at + 4].copy_from_slice(&(random() as u32 | 0x0100_0000).to_le_bytes());
            }
            let mut plainly = rgba.clone();
            bleed_plainly(width, height, &mut plainly);
            bleed(width, height, &mut rgba);
            assert!(rgba == plainly, "{width} by {height}, round {round} of a few");
        }
    }

    #[test]
    fn a_text_read_again_is_the_tree_read_before() {
        let (a, b) = ("<svg width='4' height='2'><rect width='1' height='1'/></svg>", "<svg width='9' height='3'/>");
        assert!(Arc::ptr_eq(&load(a).unwrap(), &load(a).unwrap()));
        assert_eq!((natural_size(a), natural_size(b), natural_size(a)), (Some((4.0, 2.0)), Some((9.0, 3.0)), Some((4.0, 2.0))));
        assert!(load("<p/>").is_none() && load("").is_none());
        // Never more than a few kept.
        for i in 0..50 {
            assert_eq!(natural_size(&format!("<svg width='{i}1' height='1'/>")), Some((format!("{i}1").parse().unwrap(), 1.0)));
        }
    }

    // The C# host's InlineSvgTests.AnSvgWithNoSizeFillsItsBoxAndItsPercentagesAreOfIt (0e5a24f9).
    #[test]
    fn an_svg_with_no_size_fills_its_box_and_its_percentages_are_of_it() {
        // Bootstrap's placeholder: no width, height nor view box once its CSS sizes it, a rect of 100% by 50%.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="100%" height="50%" fill="#ff0000"/></svg>"##;
        assert_eq!(natural_size(svg), None);
        assert!(is_svg(svg));
        let drawn = render_in(svg, 40, 20, 40.0, 20.0).unwrap();
        // Red and alpha of a pixel: the rect covers the whole width and the top half.
        let pixel = |x: usize, y: usize| (drawn[(y * 40 + x) * 4] as u32) << 24 | drawn[(y * 40 + x) * 4 + 3] as u32;
        assert_eq!(pixel(39, 0), 0xFF0000FF);
        assert_eq!(pixel(20, 5), 0xFF0000FF);
        assert_eq!(pixel(20, 15) & 0xFF, 0);
    }
}
