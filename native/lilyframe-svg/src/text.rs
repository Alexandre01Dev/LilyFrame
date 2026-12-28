//! SVG text (SVG 2 §11): `text` and the `tspan`s (and `a`s and `textPath`s) in it, set in the platform's
//! fonts as HTML text is (fonts.rs: the same files, their advances and kerning). On Windows each glyph upright at a
//! uniform scale is drawn by DirectWrite as Edge draws an image's text (dwrite.rs); otherwise, and elsewhere, from its
//! outline (TrueType `glyf`), filled with the shapes' rasterizer.
//!
//! - White space collapses across the whole text as CSS `white-space: normal` collapses it (leading and trailing
//!   spaces dropped), or is kept, tabs and line breaks as spaces, under `xml:space="preserve"`.
//! - `x`, `y`, `dx`, `dy` lists give the characters their positions, an inner element's over its ancestors'; an
//!   absolute position starts a text chunk, which `text-anchor` (start, middle, end) places.
//! - `font-family` (a list; serif, sans-serif, monospace, cursive, fantasy and system-ui as Chromium maps them on
//!   Windows; Times New Roman when none is found), `font-size` (lengths, em, %, keywords), `font-weight`, `font-style`,
//!   the `font` shorthand, `letter-spacing`, `word-spacing`, `dominant-baseline` (alphabetic, middle, central,
//!   hanging, text-before-edge, text-after-edge, mathematical); a character no font of the list has is taken from
//!   Segoe UI, Segoe UI Symbol or Arial.
//! - `rotate` turns the characters each about its place, its last angle for those that follow; `textLength` spreads them, or
//!   stretches them (`lengthAdjust`); a `textPath`'s stand along its path.
//! - Fill and stroke as a shape's (a gradient's box is the text's: its glyphs' cells), per tspan, in the order `paint-order` says.
//!
//! Not yet: vertical and right-to-left text, ligatures.

use super::*;
use crate::fonts::{self as faces, Font as FontFile};
use std::sync::Arc;

/// An element's font, resolved from its properties over its parent's.
pub(crate) struct Font {
    pub size: f64,
    pub family: String,
    pub weight: u32,
    pub italic: bool,
}

/// `font-size` keywords, as Chromium sizes them (medium 16 px).
fn keyword_size(k: &str) -> Option<f64> {
    Some(match k {
        "xx-small" => 9.0,
        "x-small" => 10.0,
        "small" => 13.0,
        "medium" => 16.0,
        "large" => 18.0,
        "x-large" => 24.0,
        "xx-large" => 32.0,
        "xxx-large" => 48.0,
        _ => return None,
    })
}

/// A font size: a length (px, pt, em of the parent's, %, rem as 16 px), a keyword, smaller or larger.
fn size(text: &str, parent: f64) -> Option<f64> {
    let t = text.trim().to_ascii_lowercase();
    if let Some(k) = keyword_size(&t) {
        return Some(k);
    }
    match t.as_str() {
        "smaller" => return Some(parent / 1.2),
        "larger" => return Some(parent * 1.2),
        _ => {}
    }
    let (number, scale) = if let Some(v) = t.strip_suffix("rem") {
        (v, 16.0)
    } else if let Some(v) = t.strip_suffix("em") {
        (v, parent)
    } else if let Some(v) = t.strip_suffix('%') {
        (v, parent / 100.0)
    } else if let Some(v) = t.strip_suffix("pt") {
        (v, 4.0 / 3.0)
    } else if let Some(v) = t.strip_suffix("px") {
        (v, 1.0)
    } else {
        (t.as_str(), 1.0)
    };
    parse_float(number).map(|v| v * scale).filter(|v| *v >= 0.0)
}

fn weight(text: &str, parent: u32) -> Option<u32> {
    match text.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(400),
        "bold" => Some(700),
        "bolder" => Some(if parent < 350 { 400 } else if parent < 550 { 700 } else { 900 }),
        "lighter" => Some(if parent < 550 { 100 } else if parent < 750 { 400 } else { 700 }),
        t => t.parse::<f64>().ok().filter(|w| (1.0..=1000.0).contains(w)).map(|w| w as u32),
    }
}

/// `letter-spacing` or `word-spacing`: normal is 0, else a length (em of the font size).
pub(crate) fn spacing(text: &str, font_size: f64) -> f64 {
    let t = text.trim().to_ascii_lowercase();
    if t == "normal" {
        return 0.0;
    }
    if let Some(v) = t.strip_suffix("em") {
        return parse_float(v).map_or(0.0, |v| v * font_size);
    }
    parse_float(t.strip_suffix("px").unwrap_or(&t)).unwrap_or(0.0)
}

impl Font {
    /// The `font` shorthand: [style] [variant] [weight] size[/line-height] family, the words before the size in any
    /// order; the style and the weight reset first.
    fn read_shorthand(&mut self, shorthand: &str, parent: &Paint) {
        let mut rest = shorthand;
        self.weight = 400;
        self.italic = false;
        loop {
            let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let word = &rest[..word_end];
            let lower = word.to_ascii_lowercase();
            if matches!(lower.as_str(), "italic" | "oblique") {
                self.italic = true;
            } else if matches!(lower.as_str(), "normal" | "small-caps") {
            } else if let Some(w) = weight(&lower, parent.font_weight).filter(|_| lower != "normal") {
                self.weight = w;
            } else {
                let size_text = word.split('/').next().unwrap_or(word);
                if let Some(s) = size(size_text, parent.font_size) {
                    self.size = s;
                    self.family = rest[word_end..].trim().to_string();
                }
                return;
            }
            rest = rest[word_end..].trim_start();
            if rest.is_empty() {
                return;
            }
        }
    }

    pub fn of(parent: &Paint, p: &[(String, String)]) -> Font {
        let mut f = Font { size: parent.font_size, family: parent.font_family.clone(), weight: parent.font_weight, italic: parent.italic };
        // The shorthand: [style] [variant] [weight] size[/line-height] family.
        if let Some(shorthand) = get(p, "font").map(str::trim).filter(|s| !s.is_empty() && *s != "inherit") {
            f.read_shorthand(shorthand, parent);
        }
        if let Some(s) = get(p, "font-size").and_then(|v| size(v, parent.font_size)) {
            f.size = s;
        }
        if let Some(family) = get(p, "font-family").map(str::trim).filter(|v| *v != "inherit") {
            f.family = family.to_string();
        }
        if let Some(w) = get(p, "font-weight").and_then(|v| weight(v, parent.font_weight)) {
            f.weight = w;
        }
        if let Some(style) = get(p, "font-style").map(str::trim) {
            f.italic = matches!(style, "italic" | "oblique") || (style == "inherit" && parent.italic);
        }
        f
    }
}

/// A family list's names, lower case and unquoted, the generic families as Chromium maps them on Windows.
fn families(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in list.split(',') {
        let name = name.trim().trim_matches(['"', '\'']).trim().to_lowercase();
        let name = match name.as_str() {
            "" => continue,
            "serif" => "times new roman".to_string(),
            "sans-serif" => "arial".to_string(),
            "monospace" => "consolas".to_string(),
            "cursive" => "comic sans ms".to_string(),
            "fantasy" => "impact".to_string(),
            "system-ui" | "-apple-system" | "blinkmacsystemfont" => "segoe ui".to_string(),
            _ => name,
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out.push("times new roman".to_string());
    out
}

/// The fonts of a family list at a weight and style, in order, then the fallbacks.
fn fonts_for(list: &str, weight: u32, italic: bool) -> Vec<Arc<FontFile>> {
    let mut names = families(list);
    for fallback in ["segoe ui", "segoe ui symbol", "arial"] {
        if !names.iter().any(|n| n == fallback) {
            names.push(fallback.to_string());
        }
    }
    let mut out: Vec<Arc<FontFile>> = Vec::new();
    for name in names {
        if let Some(path) = faces::face_file(&name, weight, italic)
            && let Some(font) = faces::font(&path)
            && !out.iter().any(|f| Arc::ptr_eq(f, &font))
        {
            out.push(font);
        }
    }
    out
}

/// A character of the text and the element (`owners`) it belongs to.
struct Char {
    c: char,
    owner: usize,
}

/// An element of the text: its paint, the characters it holds (`start..end`, after white space collapsed), the element.
struct Owner<'a> {
    paint: Paint,
    element: &'a Element,
    start: usize,
    end: usize,
    /// The `textPath` it is, or is in.
    along: Option<usize>,
}

/// A glyph placed: its font, glyph, size, baseline origin in the text's user space, advance, owner, how it is turned about that
/// origin (radians) and how many times wider than its own it is.
struct Placed {
    font: Arc<FontFile>,
    glyph: u32,
    size: f64,
    x: f64,
    y: f64,
    advance: f64,
    owner: usize,
    turn: f64,
    wide: f64,
}

/// A path for text to stand along: its points, and how far along it each is.
struct Track {
    points: Vec<(V2, f64)>,
}

impl Track {
    fn of(shape: &Shape, by: &M) -> Track {
        let mut points: Vec<(V2, f64)> = Vec::new();
        let mut far = 0.0f64;
        for (line, closed) in shape {
            let closing = if *closed { line.first() } else { None };
            for (k, &p) in line.iter().chain(closing).enumerate() {
                let p = by.apply(p);
                // (From a subpath to the next, nothing goes by.)
                if k > 0
                    && let Some(&(last, _)) = points.last()
                {
                    far += f64::from((p.x - last.x).hypot(p.y - last.y));
                }
                points.push((p, far));
            }
        }
        Track { points }
    }

    fn long(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.1)
    }

    /// The place `far` along it, and the way it goes there; None past its ends.
    fn at(&self, far: f64) -> Option<(V2, V2)> {
        if self.points.len() < 2 || !(0.0..=self.long()).contains(&far) {
            return None;
        }
        let k = self.points.partition_point(|p| p.1 < far).clamp(1, self.points.len() - 1);
        let ((a, from), (b, to)) = (self.points[k - 1], self.points[k]);
        let part = if to > from { ((far - from) / (to - from)) as f32 } else { 0.0 };
        let (d, long) = (b - a, (to - from) as f32);
        if long <= 0.0 {
            return None;
        }
        Some((a + d * part, d * (1.0 / long)))
    }
}

impl Context<'_> {
    /// Gathers the characters of `e` (whose paint is `paint`) and of the elements in it.
    #[allow(clippy::too_many_arguments)]
    fn gather<'a>(
        &self,
        e: &'a Element,
        paint: Paint,
        preserve: bool,
        chars: &mut Vec<Char>,
        owners: &mut Vec<Owner<'a>>,
        space: &mut bool,
        depth: u32,
        around: Option<usize>,
    ) {
        let index = owners.len();
        let along = if e.name == "textPath" { Some(index) } else { around };
        owners.push(Owner { paint, element: e, start: chars.len(), end: chars.len(), along });
        let push_text = |text: &str, chars: &mut Vec<Char>, space: &mut bool| {
            for c in text.chars() {
                let white = matches!(c, ' ' | '\t' | '\n' | '\r');
                if preserve {
                    // Tabs and line breaks are spaces (a CRLF one line break, as XML reads it).
                    if c != '\r' {
                        chars.push(Char { c: if white { ' ' } else { c }, owner: index });
                    }
                    continue;
                }
                if white {
                    if !*space {
                        chars.push(Char { c: ' ', owner: index });
                        *space = true;
                    }
                } else {
                    chars.push(Char { c, owner: index });
                    *space = false;
                }
            }
        };
        let mut at = 0;
        for (i, child) in e.children.iter().enumerate() {
            let text_at = e.order[i];
            push_text(&e.text[at..text_at], chars, space);
            at = text_at;
            if depth < 16 && matches!(child.name.as_str(), "tspan" | "a" | "textPath") {
                let p = properties(child, self.rules);
                if get(&p, "display") != Some("none") {
                    let child_paint = owners[index].paint.with(&p);
                    self.gather(child, child_paint, preserve, chars, owners, space, depth + 1, along);
                }
            }
        }
        push_text(&e.text[at..], chars, space);
        owners[index].end = chars.len();
    }

    /// A `text` element's glyphs where they go, and the element each is of (`Placed::owner`); empty for an empty text.
    fn placed<'e>(&self, e: &'e Element, paint: &Paint, viewport: V2) -> (Vec<Owner<'e>>, Vec<Placed>) {
        let preserve = e.attr("xml:space").map(str::trim) == Some("preserve");
        let mut chars: Vec<Char> = Vec::new();
        let mut owners: Vec<Owner> = Vec::new();
        let mut space = true;
        self.gather(e, paint.clone(), preserve, &mut chars, &mut owners, &mut space, 0, None);
        if !preserve && chars.last().is_some_and(|c| c.c == ' ') {
            chars.pop();
        }
        let n = chars.len();
        if n == 0 {
            return (owners, Vec::new());
        }
        for o in owners.iter_mut() {
            o.start = o.start.min(n);
            o.end = o.end.min(n);
        }
        // Positions: each element's lists over its first characters, the inner ones last.
        let (vw, vh) = (viewport.x as f64, viewport.y as f64);
        let list = |text: Option<&str>, of: f64, font_size: f64| -> Vec<f64> {
            text.map(|t| {
                t.split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|s| match s.strip_suffix('%') {
                        Some(p) => parse_float(p).map_or(0.0, |p| p / 100.0 * of),
                        None => text_length(s, font_size).unwrap_or(0.0),
                    })
                    .collect()
            })
            .unwrap_or_default()
        };
        let (mut abs_x, mut abs_y) = (vec![None; n], vec![None; n]);
        let (mut dx, mut dy) = (vec![0.0; n], vec![0.0; n]);
        for o in &owners {
            for (k, v) in list(o.element.attr("x"), vw, o.paint.font_size).into_iter().enumerate() {
                if o.start + k < o.end {
                    abs_x[o.start + k] = Some(v);
                }
            }
            for (k, v) in list(o.element.attr("y"), vh, o.paint.font_size).into_iter().enumerate() {
                if o.start + k < o.end {
                    abs_y[o.start + k] = Some(v);
                }
            }
            for (k, v) in list(o.element.attr("dx"), vw, o.paint.font_size).into_iter().enumerate() {
                if o.start + k < o.end {
                    dx[o.start + k] = v;
                }
            }
            for (k, v) in list(o.element.attr("dy"), vh, o.paint.font_size).into_iter().enumerate() {
                if o.start + k < o.end {
                    dy[o.start + k] = v;
                }
            }
        }
        // How each character is turned: by its element's list, the last of it for those that follow, or as the elements around.
        let mut turns = vec![0.0f64; n];
        for o in &owners {
            let said: Vec<f64> = o.element.attr("rotate").map(|t| t.split(|c: char| c == ',' || c.is_whitespace()).filter_map(parse_float).collect()).unwrap_or_default();
            if let Some(&last) = said.last() {
                for (k, turn) in turns[o.start..o.end].iter_mut().enumerate() {
                    *turn = said.get(k).copied().unwrap_or(last).to_radians();
                }
            }
        }
        // The paths its `textPath`s name; one that names none shows nothing.
        let tracks: Vec<Option<(Track, f64)>> = owners.iter().map(|o| if o.element.name == "textPath" { self.track(o.element, o.paint.font_size, viewport) } else { None }).collect();
        // The fonts of each element.
        let fonts: Vec<Vec<Arc<FontFile>>> =
            owners.iter().map(|o| fonts_for(&o.paint.font_family, o.paint.font_weight, o.paint.italic)).collect();
        // Glyphs, chunk by chunk.
        let mut placed: Vec<Placed> = Vec::new();
        let mut chunks: Vec<(usize, u8)> = Vec::new();
        let (mut pen_x, mut pen_y) = (0.0f64, 0.0f64);
        let mut previous: Option<(usize, u32)> = None;
        let mut spans: Vec<Option<usize>> = Vec::new();
        let mut from = vec![usize::MAX; n];
        let mut was: Option<usize> = None;
        for (i, ch) in chars.iter().enumerate() {
            let owner = &owners[ch.owner];
            let mut chunk = i == 0;
            // (Along a path, from its start; after it, from where its text ended.)
            if owner.along != was {
                was = owner.along;
                if let Some((_, start)) = was.and_then(|along| tracks[along].as_ref()) {
                    (pen_x, pen_y) = (*start, 0.0);
                    chunk = true;
                }
            }
            if owner.along.is_none() {
                if let Some(x) = abs_x[i] {
                    pen_x = x;
                    chunk = true;
                }
                if let Some(y) = abs_y[i] {
                    pen_y = y;
                    chunk = true;
                }
            }
            pen_x += dx[i];
            pen_y += dy[i];
            if chunk {
                chunks.push((placed.len(), owner.paint.text_anchor));
                previous = None;
            }
            let size = owner.paint.font_size;
            let c = ch.c as u32;
            let Some(font) = fonts[ch.owner].iter().find(|f| f.metrics.glyph(c).is_some()).or_else(|| fonts[ch.owner].first()) else { continue };
            let glyph = font.metrics.glyph(c).unwrap_or(0);
            if let Some((p, g)) = previous
                && dx[i] == 0.0
                && Arc::ptr_eq(&placed[p].font, font)
                && placed[p].size == size
            {
                pen_x += font.metrics.glyph_kerning(g, glyph, size);
            }
            let advance = font.metrics.glyph_advance(glyph, size);
            let baseline = baseline_shift(font, &owner.paint.baseline, size);
            from[i] = placed.len();
            spans.push(owner.along);
            placed.push(Placed { font: Arc::clone(font), glyph, size, x: pen_x, y: pen_y + baseline, advance, owner: ch.owner, turn: turns[i], wide: 1.0 });
            previous = Some((placed.len() - 1, glyph));
            pen_x += advance + owner.paint.letter_spacing + if ch.c == ' ' { owner.paint.word_spacing } else { 0.0 };
        }
        // `textLength`: what an element holds made as long as it says, what follows it on its line moved with it; the innermost
        // elements first.
        for o in owners.iter().rev() {
            let Some(wanted) = o.element.attr("textLength").and_then(|t| list(Some(t), vw, o.paint.font_size).first().copied()).filter(|w| *w >= 0.0) else { continue };
            let (Some(&first), Some(last)) = (from[o.start..o.end].iter().find(|&&k| k != usize::MAX), from[o.start..o.end].iter().rev().find(|&&k| k != usize::MAX).copied()) else { continue };
            let (start, end) = (placed[first].x, placed[last].x + placed[last].advance);
            let natural = end - start;
            if natural <= 0.0 {
                continue;
            }
            let after = chunks.iter().map(|c| c.0).find(|&c| c > last).unwrap_or(placed.len());
            if o.element.attr("lengthAdjust").map(str::trim) == Some("spacingAndGlyphs") {
                let by = wanted / natural;
                for g in &mut placed[first..=last] {
                    (g.x, g.advance, g.wide) = (start + (g.x - start) * by, g.advance * by, g.wide * by);
                }
            } else if last > first {
                let by = (wanted - natural) / (last - first) as f64;
                for (k, g) in placed[first..=last].iter_mut().enumerate() {
                    g.x += by * k as f64;
                }
            } else {
                continue;
            }
            for g in &mut placed[last + 1..after] {
                g.x += wanted - natural;
            }
        }
        // text-anchor: each chunk moved back by half its advance (middle) or all of it (end).
        for (k, &(start, anchor)) in chunks.iter().enumerate() {
            let end = chunks.get(k + 1).map_or(placed.len(), |c| c.0);
            if anchor == 0 || start >= end {
                continue;
            }
            let first = placed[start].x;
            let last = &placed[end - 1];
            let width = last.x + last.advance + owners[last.owner].paint.letter_spacing - first;
            let shift = if anchor == 1 { width / 2.0 } else { width };
            for g in &mut placed[start..end] {
                g.x -= shift;
            }
        }
        // Those along a path: each by its middle, turned as the path goes there; those past its ends are not drawn.
        if spans.iter().any(Option::is_some) {
            let mut k = 0;
            placed.retain_mut(|g| {
                k += 1;
                let Some(along) = spans[k - 1] else { return true };
                let Some((at, way)) = tracks[along].as_ref().and_then(|(track, _)| track.at(g.x + g.advance / 2.0)) else { return false };
                let (dx, dy) = (f64::from(way.x), f64::from(way.y));
                let (back, down) = (g.advance / 2.0, g.y);
                (g.x, g.y) = (f64::from(at.x) - dx * back - dy * down, f64::from(at.y) - dy * back + dx * down);
                g.turn += dy.atan2(dx);
                true
            });
        }
        (owners, placed)
    }

    /// The path a `textPath` names, and how far along it its text starts.
    fn track(&self, e: &Element, font_size: f64, viewport: V2) -> Option<(Track, f64)> {
        const FINE: f32 = 8.0;
        let mut track = match e.attr("path") {
            Some(data) => Track::of(&parse_path(data, FINE), &IDENTITY),
            None => {
                let of = self.used(e)?;
                let p = properties(of, self.rules);
                // (Moved as its own transformation has it.)
                let own = self.own_transform(of, &p, font_size, viewport, || None).unwrap_or(IDENTITY);
                Track::of(&shape(of, &p, viewport, FINE)?, &own)
            }
        };
        let long = track.long();
        if e.attr("side").map(str::trim) == Some("right") {
            track.points.reverse();
            track.points.iter_mut().for_each(|p| p.1 = long - p.1);
        }
        let start = match e.attr("startOffset").map(str::trim) {
            Some(share) if share.ends_with('%') => number(Some(share)).unwrap_or(0.0) * long,
            // (Its author's own measure of its length.)
            Some(said) => {
                let own = self.used(e).and_then(|of| length(of.attr("pathLength"))).filter(|l| *l > 0.0).map_or(1.0, |l| long / l);
                text_length(said, font_size).unwrap_or(0.0) * own
            }
            None => 0.0,
        };
        Some((track, start))
    }

    /// The box of a `text` element whose paint is `paint` (SVG 2 §8.10: its glyphs' cells); none past what an instance may take.
    pub(crate) fn text_bbox(&self, e: &Element, paint: &Paint, viewport: V2) -> Option<[f32; 4]> {
        let (_, placed) = self.placed(e, paint, viewport);
        self.spend(placed.len().saturating_mul(crate::PIXELS_PER_INSTANCED)).then(|| cells_bbox(&placed))?
    }

    /// The outlines of a `text` element's visible glyphs in `local`, for a clip path; none past what an instance may take.
    pub(crate) fn text_outlines(&self, e: &Element, paint: &Paint, local: &M, viewport: V2) -> Vec<Vec<V2>> {
        let (owners, placed) = self.placed(e, paint, viewport);
        let mut contours = Vec::new();
        if self.spend(placed.len().saturating_mul(crate::PIXELS_PER_INSTANCED)) {
            for g in placed.iter().filter(|g| owners[g.owner].paint.visible) {
                glyph_contours(g, local, false, &mut contours);
            }
        }
        contours
    }

    /// Draws a `text` element whose paint is `paint`, in `local`.
    pub(crate) fn text(&self, e: &Element, paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) {
        let (owners, placed) = self.placed(e, paint, viewport);
        if placed.is_empty() {
            return;
        }
        // The text's box, for a gradient's objectBoundingBox.
        let bbox = cells_bbox(&placed);
        // In an instance, the text's box on the canvas and an element a glyph taken from the budget before a glyph is drawn
        // (the audit of 2026-11-26, E-1-ter: a text fanned out by uses took 27.7 s): past it nothing is drawn.
        if let Some(b) = bbox {
            let corners = [v2(b[0], b[1]), v2(b[2], b[1]), v2(b[2], b[3]), v2(b[0], b[3])];
            let cells = [corners.iter().map(|&c| local.apply(c)).collect::<Vec<V2>>()];
            if !self.paint_charge(&cells, canvas.width, canvas.height()) || !self.spend(placed.len().saturating_mul(crate::PIXELS_PER_INSTANCED)) {
                return;
            }
        }
        // Each element's glyphs, filled then stroked.
        let scale = ((local.m11 * local.m22 - local.m12 * local.m21).abs() as f64).sqrt();
        let mut at = 0;
        while at < placed.len() {
            let owner = placed[at].owner;
            let mut end = at;
            while end < placed.len() && placed[end].owner == owner {
                end += 1;
            }
            let p = &owners[owner].paint;
            if p.visible {
                for turn in p.order {
                    if turn == 0
                        && let Some(fill) = self.source(&p.fill, p, bbox, local, viewport)
                    {
                        // Edge's glyphs where DirectWrite draws them (text not turned nor stretched), else the outlines.
                        let mut outlined: Vec<Vec<V2>> = Vec::new();
                        for g in &placed[at..end] {
                            if !edge_glyph(g, local, canvas, &fill, p.fill_opacity * p.opacity, clip) {
                                glyph_contours(g, local, true, &mut outlined);
                            }
                        }
                        if !self.paint_charge(&outlined, canvas.width, canvas.height()) {
                            return;
                        }
                        // (A glyph's coverage is worked out, never sampled: Edge draws them all from masks.)
                        canvas.analytic = true;
                        canvas.paint(&outlined, false, &fill, p.fill_opacity * p.opacity, clip);
                        canvas.analytic = false;
                    }
                    if turn == 1
                        && p.stroke_width > 0.0
                        && let Some(stroke) = self.source(&p.stroke, p, bbox, local, viewport)
                    {
                        // The glyphs' outlines stroked on the canvas (the stroke widened by the scale), as a shape's.
                        let mut contours: Vec<Vec<V2>> = Vec::new();
                        for g in &placed[at..end] {
                            glyph_contours(g, local, false, &mut contours);
                        }
                        let scale = if p.fixed_stroke { f64::from(self.pixels.0.max(self.pixels.1)) } else { scale };
                        let shape: Shape = contours.into_iter().map(|c| (c, true)).collect();
                        let dashes = crate::stroke::dash_array(&p.dash_array, p.font_size);
                        let style = crate::stroke::Style {
                            width: (p.stroke_width * scale) as f32,
                            cap: p.cap,
                            join: p.join,
                            miter_limit: p.miter_limit as f32,
                            dashes: &dashes,
                            dash_offset: (p.dash_offset * scale) as f32,
                            pixel: 1.0,
                        };
                        let outline = crate::stroke::outline(&shape, &style);
                        if !self.paint_charge(&outline, canvas.width, canvas.height()) {
                            return;
                        }
                        canvas.paint(&outline, false, &stroke, p.stroke_opacity * p.opacity, clip);
                    }
                }
            }
            at = end;
        }
    }
}

impl Context<'_> {
    /// The element of a text (it, or a `tspan` in it) whose words are at a point: each character takes the pointer in its whole
    /// cell, painted there or not.
    #[inline(never)]
    pub(crate) fn words_at<'e>(&self, e: &'e Element, paint: &Paint, local: &M, viewport: V2, at: V2) -> Option<&'e Element> {
        let (owners, placed) = self.placed(e, paint, viewport);
        placed.iter().rev().find_map(|g| {
            let owner = &owners[g.owner];
            let there = || {
                let (ascent, descent) = g.font.metrics.ascent_descent(g.size);
                let (left, right) = (g.x as f32, (g.x + g.advance) as f32);
                let (top, bottom) = ((g.y - ascent) as f32, (g.y + descent) as f32);
                let m = if g.turn == 0.0 { *local } else { M::rotation(half_turned(g.turn), v2(g.x as f32, g.y as f32)).then(local) };
                crate::hit::boxed([left, top, right, bottom], &m, at)
            };
            (owner.paint.pointer.takes_words(&owner.paint) && there()).then_some(owner.element)
        })
    }
}

/// Draws a glyph as Edge does on Windows (dwrite.rs) when the text is drawn upright at a uniform scale: its pen at a
/// quarter pixel (the pen plus an eighth, Skia's rounding), its baseline on a whole pixel. False when it is not drawn so
/// (another platform, turned or stretched text, a glyph DirectWrite does not draw).
#[cfg(windows)]
fn edge_glyph(g: &Placed, local: &M, canvas: &mut Canvas, fill: &Source, opacity: f64, clip: Option<&Mask>) -> bool {
    if local.m12 != 0.0 || local.m21 != 0.0 || local.m11 <= 0.0 || (local.m11 - local.m22).abs() > 1e-6 || g.turn != 0.0 || g.wide != 1.0 {
        return false;
    }
    let size = (g.size * local.m11 as f64) as f32;
    if !(size > 0.0 && size < 512.0) || g.glyph > u16::MAX as u32 {
        return false;
    }
    let pen = local.apply(v2(g.x as f32, g.y as f32));
    if std::env::var_os("LF_SVG_NO_DWRITE").is_some() {
        return false;
    }
    let shifted = pen.x + 0.125;
    let whole = shifted.floor();
    let quarter = (((shifted - whole) * 4.0) as i32).clamp(0, 3) as u8;
    let baseline = (pen.y + 0.5).floor();
    let Some(mask) = crate::dwrite::glyph(&g.font.path, size, g.glyph as u16, quarter, g.font.gasp_v1, g.font.hinted) else { return false };
    canvas.paint_glyph(whole as i32 + mask.left, baseline as i32 + mask.top, &mask, fill, opacity, clip);
    true
}

#[cfg(not(windows))]
fn edge_glyph(_: &Placed, _: &M, _: &mut Canvas, _: &Source, _: f64, _: Option<&Mask>) -> bool {
    false
}

/// A length in user units: px or none, em of the font size, pt; None for what is not one.
fn text_length(text: &str, font_size: f64) -> Option<f64> {
    let t = text.trim();
    if let Some(v) = t.strip_suffix("em") {
        return parse_float(v).map(|v| v * font_size);
    }
    if let Some(v) = t.strip_suffix("pt") {
        return parse_float(v).map(|v| v * 4.0 / 3.0);
    }
    parse_float(t.strip_suffix("px").unwrap_or(t))
}

/// The box of glyphs' cells, None without a glyph.
fn cells_bbox(placed: &[Placed]) -> Option<[f32; 4]> {
    let mut bbox: Option<[f32; 4]> = None;
    for g in placed {
        let (ascent, descent) = g.font.metrics.ascent_descent(g.size);
        let mut cell = [g.x as f32, (g.y - ascent) as f32, (g.x + g.advance) as f32, (g.y + descent) as f32];
        if g.turn != 0.0 {
            cell = through(&M::rotation(half_turned(g.turn), v2(g.x as f32, g.y as f32)), cell).unwrap_or(cell);
        }
        bbox = Some(bbox.map_or(cell, |b| [b[0].min(cell[0]), b[1].min(cell[1]), b[2].max(cell[2]), b[3].max(cell[3])]));
    }
    bbox
}

/// An angle as `M::rotation` takes it: half a turn either way at most.
fn half_turned(radians: f64) -> f32 {
    use std::f64::consts::{PI, TAU};
    let turn = radians.rem_euclid(TAU);
    (if turn > PI { turn - TAU } else { turn }) as f32
}

/// How far down the alphabetic baseline goes from the text's y for a `dominant-baseline`.
fn baseline_shift(font: &FontFile, baseline: &str, size: f64) -> f64 {
    let (ascent, descent) = font.metrics.ascent_descent(size);
    match baseline.trim() {
        "middle" => x_height(font, size) / 2.0,
        "central" => (ascent - descent) / 2.0,
        "hanging" => ascent * 0.8,
        "text-before-edge" | "text-top" => ascent,
        "text-after-edge" | "text-bottom" | "ideographic" => -descent,
        "mathematical" => ascent / 2.0,
        _ => 0.0,
    }
}

/// The height of the font's x (its glyph's top), else half the size.
fn x_height(font: &FontFile, size: f64) -> f64 {
    let Some(x) = font.metrics.glyph('x' as u32) else { return size / 2.0 };
    let top = font.outline(x).iter().flatten().map(|p| p.1).fold(f32::MIN, f32::max);
    if top <= 0.0 { size / 2.0 } else { top as f64 * size / font.metrics.em }
}

/// A placed glyph's contours on the canvas: its quadratic curves flattened where they are drawn.
fn glyph_contours(g: &Placed, local: &M, masked: bool, out: &mut Vec<Vec<V2>>) {
    let scale = g.size / g.font.metrics.em;
    let turned = (g.turn != 0.0).then(|| M::rotation(half_turned(g.turn), v2(g.x as f32, g.y as f32)));
    let place = |x: f32, y: f32| {
        let at = v2((g.x + x as f64 * scale * g.wide) as f32, (g.y - y as f64 * scale) as f32);
        local.apply(turned.map_or(at, |turned| turned.apply(at)))
    };
    // (Turned, its mask's pen is at a quarter of a pixel, across and down: Skia's.)
    let quarter = |v: f32| (v * 4.0 + 0.5).floor() / 4.0 - v;
    let pen = place(0.0, 0.0);
    let moved = if masked && turned.is_some() { v2(quarter(pen.x), quarter(pen.y)) } else { v2(0.0, 0.0) };
    for contour in g.font.outline(g.glyph) {
        let m = contour.len();
        if m < 2 {
            continue;
        }
        let points: Vec<(V2, bool)> = contour.iter().map(|&(x, y, on)| (place(x, y) + moved, on)).collect();
        let flat = flatten_contour(&points);
        if flat.len() >= 3 {
            out.push(flat);
        }
    }
}

/// A closed contour of at least two points, on the curve or quadratic controls off it, as a polyline.
fn flatten_contour(points: &[(V2, bool)]) -> Vec<V2> {
    let m = points.len();
    // Start on a point on the curve (or between two off it).
    let start = points.iter().position(|p| p.1);
    let (first, rotate) = match start {
        Some(s) => (points[s].0, s),
        None => ((points[0].0 + points[1].0) * 0.5, 0),
    };
    let mut flat: Vec<V2> = vec![first];
    let mut control: Option<V2> = None;
    let mut last = first;
    for k in 1..=m {
        let (p, on) = points[(rotate + k) % m];
        let (p, on) = if start.is_none() && k == m { (first, true) } else { (p, on) };
        if on {
            match control.take() {
                Some(c) => quadratic(&mut flat, last, c, p),
                None => flat.push(p),
            }
            last = p;
        } else if let Some(c) = control {
            let mid = (c + p) * 0.5;
            quadratic(&mut flat, last, c, mid);
            last = mid;
            control = Some(p);
        } else {
            control = Some(p);
        }
    }
    if let Some(c) = control {
        quadratic(&mut flat, last, c, first);
    }
    flat
}

/// A quadratic curve from `a` (already in `out`) through `c` to `b`, in segments of about a quarter pixel's error.
fn quadratic(out: &mut Vec<V2>, a: V2, c: V2, b: V2) {
    let d = a - c * 2.0 + b;
    let deviation = (d.x * d.x + d.y * d.y).sqrt();
    let n = ((deviation * 2.0).sqrt().ceil() as usize).clamp(1, 16);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        out.push(sv(u * u, a) + sv(2.0 * u * t, c) + sv(t * t, b));
    }
}
