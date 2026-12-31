//! A picture drawn again from the one before it, where they differ: a script that moves a few shapes of a drawing as large
//! as a window had all of it drawn at each of its frames, forty milliseconds of four processors' cores.
//!
//! The two documents are looked through together. What changed is a shape, or a group whose own attributes or number of
//! children did; what it paints in each (`ink`) is drawn again, with the pixels around it that `bleed` reads, and the others
//! are the picture's before. Whatever may reach further has the whole drawn: a change of the root, of a style sheet, of what
//! something else refers to, a filter, a mask or a pattern anywhere (`bands::reaches`), a group faded, cut or mixed as a
//! whole around what changed.

use std::ops::Range;
use std::sync::Arc;

use super::*;

/// The pixels around what changed that may be others: a pixel of antialiasing, and those `bleed` colours beside it.
const AROUND: f32 = 1.0 + bands::MARGIN as f32;
/// More changes than this, and all of it is drawn.
const MOST: usize = 256;

/// A picture as it was drawn, from which the next of its document may be (`render_from`).
pub struct Drawn {
    root: Arc<Element>,
    size: (u32, u32),
    viewport: (f64, f64),
    pixels: Vec<u8>,
}

impl Drawn {
    /// Its straight RGBA pixels, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

/// As `render_in`, from the picture `before` where it is one of the same size of nearly the same document: the same pixels,
/// sooner.
pub fn render_from(svg: &str, width: u32, height: u32, viewport_width: f64, viewport_height: f64, before: Option<Drawn>) -> Option<Drawn> {
    let root = load(svg)?;
    let (size, viewport) = ((width, height), (viewport_width, viewport_height));
    if let Some(mut before) = before {
        if before.size == size && before.viewport == viewport && redrawn(svg, &root, &mut before).is_some() {
            return Some(Drawn { root, ..before });
        }
        recycle(before.pixels);
    }
    let pixels = render_in(svg, width, height, viewport_width, viewport_height)?;
    Some(Drawn { root, size, viewport, pixels })
}

/// The columns drawn of runs of rows: both in order, none twice.
#[derive(Debug, PartialEq)]
pub(crate) struct Region {
    runs: Vec<(Range<usize>, Vec<Range<usize>>)>,
}

impl Region {
    /// What is in one of `boxes` at least ([left, top, right, bottom]).
    fn of(boxes: &[[usize; 4]]) -> Region {
        let mut edges: Vec<usize> = boxes.iter().flat_map(|b| [b[1], b[3]]).collect();
        edges.sort_unstable();
        edges.dedup();
        let mut runs: Vec<(Range<usize>, Vec<Range<usize>>)> = Vec::new();
        for pair in edges.windows(2) {
            let mut across: Vec<Range<usize>> = boxes.iter().filter(|b| b[1] <= pair[0] && b[3] >= pair[1]).map(|b| b[0]..b[2]).collect();
            across.sort_unstable_by_key(|columns| columns.start);
            let mut columns: Vec<Range<usize>> = Vec::new();
            for next in across {
                match columns.last_mut() {
                    Some(last) if next.start <= last.end => last.end = last.end.max(next.end),
                    _ => columns.push(next),
                }
            }
            match runs.last_mut() {
                Some(last) if last.0.end == pair[0] && last.1 == columns => last.0.end = pair[1],
                _ if columns.is_empty() => {}
                _ => runs.push((pair[0]..pair[1], columns)),
            }
        }
        Region { runs }
    }

    /// The columns drawn of a row.
    pub(crate) fn columns(&self, row: usize) -> &[Range<usize>] {
        let at = self.runs.partition_point(|(rows, _)| rows.end <= row);
        self.runs.get(at).filter(|(rows, _)| rows.contains(&row)).map_or(&[], |(_, columns)| columns)
    }

    /// Whether any of it is in these rows and columns.
    pub(crate) fn meets(&self, rows: Range<usize>, columns: Range<usize>) -> bool {
        self.runs.iter().any(|(own, across)| own.start < rows.end && rows.start < own.end && across.iter().any(|c| c.start < columns.end && columns.start < c.end))
    }

    /// Its pixels in a picture `width` wide, a run of them at a time.
    pub(crate) fn runs(&self, width: usize) -> impl Iterator<Item = Range<usize>> + '_ {
        self.runs.iter().flat_map(move |(rows, columns)| rows.clone().flat_map(move |row| columns.iter().map(move |c| row * width + c.start..row * width + c.end)))
    }

    fn pixels(&self) -> usize {
        self.runs.iter().map(|(rows, columns)| rows.len() * columns.iter().map(Range::len).sum::<usize>()).sum()
    }
}

/// `before` made the picture of `root` (the text `svg`); None, and nothing of it changed, when all of it is to be drawn.
fn redrawn(svg: &str, root: &Arc<Element>, before: &mut Drawn) -> Option<()> {
    // (On Windows a text's glyphs go to the canvas by themselves.)
    if cfg!(windows) || bands::reaches(svg) || svg.contains("vector-effect") || svg.contains("mix-blend-mode") || !image_hrefs(svg).is_empty() {
        return None;
    }
    let mut paths = Vec::new();
    if !changes(&before.root, root, &mut Vec::new(), &mut paths) {
        return None;
    }
    if paths.is_empty() {
        return Some(());
    }
    if [&before.root, root].into_iter().any(|root| referred_to(svg, root, &paths)) {
        return None;
    }
    let (width, height) = (before.size.0 as usize, before.size.1 as usize);
    let drawing = |root: &Arc<Element>| bands::Drawing {
        root: root.clone(),
        width: before.size.0,
        height: before.size.1,
        viewport_width: before.viewport.0,
        viewport_height: before.viewport.1,
        area: None,
        serial: bands::serial(),
    };
    let mut areas = Vec::new();
    for root in [&before.root, root] {
        inks(&drawing(root), &paths, &mut areas)?;
    }
    let within = |low: f32, high: f32, most: usize| {
        let clamp = |v: f32| (v.max(0.0) as usize).min(most);
        (clamp((low - AROUND).floor()), clamp((high + AROUND).ceil()))
    };
    let mut boxes = Vec::new();
    for [x0, y0, x1, y1] in areas {
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return None;
        }
        let ((left, right), (top, bottom)) = (within(x0, x1, width), within(y0, y1, height));
        if left < right && top < bottom {
            boxes.push([left, top, right, bottom]);
        }
    }
    join(&mut boxes);
    // (With the pixels `bleed` reads around those.)
    let wide: Vec<[usize; 4]> = boxes
        .iter()
        .map(|b| [b[0].saturating_sub(bands::MARGIN), b[1].saturating_sub(bands::MARGIN), (b[2] + bands::MARGIN).min(width), (b[3] + bands::MARGIN).min(height)])
        .collect();
    let region = Region::of(&wide);
    if region.pixels() * 2 > width * height {
        return None;
    }
    let region = Arc::new(region);
    let (mut canvas, spent) = render_rows(&drawing(root), 0..height, Some(region.clone()))?;
    let whole = spent.0 < MAX_INSTANCED;
    if whole {
        let mut part = Vec::new();
        for (inner, outer) in boxes.iter().zip(&wide) {
            let (across, down) = (outer[2] - outer[0], outer[3] - outer[1]);
            part.clear();
            for row in outer[1]..outer[3] {
                part.extend_from_slice(&canvas[(row * width + outer[0]) * 4..(row * width + outer[2]) * 4]);
            }
            bleed(across, down, &mut part);
            for row in inner[1]..inner[3] {
                let from = ((row - outer[1]) * across + inner[0] - outer[0]) * 4;
                let to = (row * width + inner[0]) * 4;
                let bytes = (inner[2] - inner[0]) * 4;
                before.pixels[to..to + bytes].copy_from_slice(&part[from..from + bytes]);
            }
        }
    }
    // (Clear again, for the next.)
    for run in region.runs(width) {
        canvas[run.start * 4..run.end * 4].fill(0);
    }
    keep_clear(canvas);
    whole.then_some(())
}

/// The boxes that are as well drawn as one joined.
fn join(boxes: &mut Vec<[usize; 4]>) {
    let pixels = |b: &[usize; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let mut at = 0;
    while at < boxes.len() {
        let own = boxes[at];
        let found = (at + 1..boxes.len()).find_map(|i| {
            let other = boxes[i];
            let both = [own[0].min(other[0]), own[1].min(other[1]), own[2].max(other[2]), own[3].max(other[3])];
            (pixels(&both) <= pixels(&own) + pixels(&other)).then_some((i, both))
        });
        match found {
            Some((i, both)) => {
                boxes[at] = both;
                boxes.swap_remove(i);
            }
            None => at += 1,
        }
    }
}

/// Where the documents `old` and `new` differ, added to `out` as the places of the elements from the root down; false when
/// all is to be drawn. (`path`: where these two are.)
fn changes(old: &Element, new: &Element, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) -> bool {
    const DEEP: usize = 48;
    if path.len() > DEEP || !alike(old, new) {
        return false;
    }
    for (i, (old, new)) in old.children.iter().zip(&new.children).enumerate() {
        if same(old, new, path.len()) {
            continue;
        }
        if is_unrendered(&old.name) || is_unrendered(&new.name) || out.len() >= MOST {
            return false;
        }
        path.push(i);
        let inside = matches!(new.name.as_str(), "g" | "a") && alike(old, new);
        if inside {
            if !changes(old, new, path, out) {
                return false;
            }
        } else {
            out.push(path.clone());
        }
        path.pop();
    }
    true
}

/// The two are the same but for what is in their children, as many.
fn alike(a: &Element, b: &Element) -> bool {
    a.name == b.name && a.text == b.text && a.order == b.order && a.children.len() == b.children.len() && a.attributes == b.attributes
}

/// (Two too deep to look through are told apart.)
fn same(a: &Element, b: &Element, depth: usize) -> bool {
    depth < 64 && alike(a, b) && a.children.iter().zip(&b.children).all(|(a, b)| same(a, b, depth + 1))
}

/// Whether anything of `svg` names an element that changed, one it is in, or one in it: a `use`, a clip path, a gradient.
fn referred_to(svg: &str, root: &Element, paths: &[Vec<usize>]) -> bool {
    if !svg.contains('#') {
        return false;
    }
    let named = |e: &Element| e.attr("id").is_some_and(|id| !id.is_empty() && svg.contains(&format!("#{id}")));
    paths.iter().any(|path| {
        let mut e = root;
        for &i in path {
            if named(e) {
                return true;
            }
            let Some(child) = e.children.get(i) else { return true };
            e = child;
        }
        let mut inside = Vec::new();
        e.descendants(&mut inside);
        named(e) || inside.into_iter().any(named)
    })
}

/// What the elements at `paths` paint in `drawing`, in its pixels, added to `out`; None when that cannot be told.
fn inks(drawing: &bands::Drawing, paths: &[Vec<usize>], out: &mut Vec<[f32; 4]>) -> Option<()> {
    let root = &*drawing.root;
    let (view, units) = placed(drawing)?;
    let viewport = v2(units.0 as f32, units.1 as f32);
    let rules = rules(root);
    let ids = ids(root);
    let context = Context::new(root, &rules, &ids, (drawing.width as usize, drawing.height as usize), 0..drawing.height as usize, drawing.serial);
    let paths: Vec<&[usize]> = paths.iter().map(Vec::as_slice).collect();
    let told = context.inks_at(root, &Paint::initial(), &view, viewport, 0, &paths, out);
    (told && context.instanced.get() < MAX_INSTANCED).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(before: &str, now: &str, (w, h): (u32, u32)) -> (Vec<u8>, bool) {
        let first = render_from(before, w, h, 300.0, 200.0, None).unwrap();
        let mut kept = Drawn { root: first.root.clone(), size: first.size, viewport: first.viewport, pixels: first.pixels.clone() };
        let partly = redrawn(now, &load(now).unwrap(), &mut kept).is_some();
        (render_from(now, w, h, 300.0, 200.0, Some(first)).unwrap().pixels, partly)
    }

    fn check(before: &str, now: &str) -> bool {
        let of = |content: &str| format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 300 200'>{content}</svg>");
        let (before, now) = (of(before), of(now));
        let mut partly = false;
        for size in [(300, 200), (601, 397), (150, 230)] {
            let (pixels, part) = from(&before, &now, size);
            let whole = render_in(&now, size.0, size.1, 300.0, 200.0).unwrap();
            let differs = pixels.iter().zip(&whole).position(|(a, b)| a != b).map(|at| (at / 4 % size.0 as usize, at / 4 / size.0 as usize));
            assert_eq!(differs, None, "{size:?} {now}");
            partly = part;
        }
        partly
    }

    /// Whatever changed, the picture is the one drawn whole.
    #[test]
    fn a_picture_drawn_from_the_one_before_is_the_same() {
        let around = "<circle cx='40' cy='50' r='30' fill='#36a' opacity='.7'/><path d='M10 190L290 150L200 20Z' fill='none' stroke='#c40' stroke-width='5'/>";
        let text = "<text x='30' y='120' font-size='24'>Frogs 12</text>";
        for (before, now) in [
            ("<rect x='100' y='60' width='30' height='20' fill='red'/>", "<rect x='104' y='61.5' width='30' height='20' fill='red'/>"),
            ("<rect x='100' y='60' width='30' height='20'/>", "<rect x='100' y='60' width='30' height='20' fill='blue'/>"),
            ("<g transform='rotate(4)'><path d='M50 50C80 10 90 90 120 60' stroke='#000' stroke-width='9' fill='none'/></g>", "<g transform='rotate(4)'><path d='M50 50C80 10 90 90 125 70' stroke='#000' stroke-width='9' fill='none'/></g>"),
            ("<g transform='rotate(4 50 50)'><circle cx='60' cy='60' r='8'/></g>", "<g transform='rotate(9 50 50)'><circle cx='60' cy='60' r='8'/></g>"),
            ("<g><circle cx='60' cy='60' r='8'/></g>", "<g><circle cx='60' cy='60' r='8'/><circle cx='90' cy='60' r='8'/></g>"),
            (text, "<text x='30' y='120' font-size='24'>Frogs 134</text>"),
            ("<path d='M20 20L280 180' stroke='#080' stroke-width='3'/>", "<path d='M20 20L280 180' stroke='#080' stroke-width='3' display='none'/>"),
            ("<polyline points='5,5 60,60 5,70' fill='none' stroke='#333' stroke-width='6'/>", "<polyline points='5,5 60,60 5,58' fill='none' stroke='#333' stroke-width='6'/>"),
        ] {
            // (One across the whole picture may as well be drawn with all of it.)
            let small = !now.contains("280 180");
            assert!(check(&format!("{around}{before}"), &format!("{around}{now}")) || !small, "drawn in part: {now}");
            assert!(check(&format!("{before}{around}"), &format!("{now}{around}")) || !small, "drawn in part, under: {now}");
        }
    }

    /// What may reach further than its own ink has all of it drawn, the same picture too.
    #[test]
    fn what_reaches_further_has_the_whole_drawn() {
        let use_ = "<use href='#r' x='100' y='60'/>";
        for (before, now) in [
            (format!("<rect id='r' x='10' y='10' width='30' height='20'/>{use_}"), format!("<rect id='r' x='10' y='10' width='34' height='20'/>{use_}")),
            ("<defs><linearGradient id='g'><stop stop-color='red'/></linearGradient></defs><rect width='90' height='90' fill='url(#g)'/>".into(), "<defs><linearGradient id='g'><stop stop-color='blue'/></linearGradient></defs><rect width='90' height='90' fill='url(#g)'/>".into()),
            ("<style>circle{fill:red}</style><circle cx='50' cy='50' r='20'/>".into(), "<style>circle{fill:green}</style><circle cx='50' cy='50' r='20'/>".into()),
            ("<g opacity='.5'><rect width='90' height='90'/><circle cx='50' cy='50' r='20' fill='red'/></g>".into(), "<g opacity='.5'><rect width='90' height='90'/><circle cx='60' cy='50' r='20' fill='red'/></g>".into()),
            ("<g style='transform-box:fill-box;transform:rotate(9deg);transform-origin:center'><rect width='90' height='90'/><circle cx='50' cy='50' r='60' fill='red'/></g>".into(), "<g style='transform-box:fill-box;transform:rotate(9deg);transform-origin:center'><rect width='90' height='90'/><circle cx='60' cy='50' r='60' fill='red'/></g>".into()),
        ] {
            assert!(!check(&before, &now), "drawn whole: {now}");
        }
        // The same document: nothing to draw.
        assert!(check("<rect width='90' height='90'/>", "<rect width='90' height='90'/>"));
    }

    /// Many shapes that move a little each time, drawn one from the other.
    #[test]
    fn a_picture_drawn_again_and_again_stays_right() {
        let at = |step: usize| {
            let shapes: String = (0..40)
                .map(|i| {
                    let x = (i % 8) * 37 + if i % 5 == 0 { step * 3 % 23 } else { 0 };
                    format!("<path d='M{x} {}q12 -20 25 3t-9 14z' fill='hsl({},70%,50%)' fill-opacity='.8' stroke='#123' stroke-width='1.5'/>", (i / 8) * 38 + 20, i * 9)
                })
                .collect();
            format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 300 200'>{shapes}</svg>")
        };
        let mut kept = None;
        for step in 0..12 {
            let drawn = render_from(&at(step), 450, 300, 300.0, 200.0, kept.take()).unwrap();
            let whole = render_in(&at(step), 450, 300, 300.0, 200.0).unwrap();
            assert!(drawn.pixels() == whole, "step {step}");
            kept = Some(drawn);
        }
    }

    #[test]
    fn a_region_is_its_boxes_once_each() {
        let boxes = [[2, 1, 6, 4], [4, 3, 9, 6], [20, 1, 22, 4], [0, 9, 1, 10]];
        let region = Region::of(&boxes);
        let mut seen = std::collections::HashSet::new();
        for run in region.runs(30) {
            assert!(run.clone().all(|pixel| seen.insert(pixel)), "twice: {run:?}");
        }
        assert_eq!(seen.len(), region.pixels());
        for (x, y) in (0..12).flat_map(|y| (0..30).map(move |x| (x, y))) {
            let within = boxes.iter().any(|b| x >= b[0] && x < b[2] && y >= b[1] && y < b[3]);
            assert_eq!(seen.contains(&(y * 30 + x)), within, "{x},{y}");
            assert_eq!(region.columns(y).iter().any(|c| c.contains(&x)), within);
            assert_eq!(region.meets(y..y + 1, x..x + 1), within);
        }
    }
}
