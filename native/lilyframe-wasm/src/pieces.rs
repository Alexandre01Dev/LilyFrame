//! A page's picture in pieces. What a page draws on one plane seen in depth is painted flat, in a picture of its own, and
//! laid down through its plane by who shows it (`map`): when only the plane moves, nothing is painted again. The rest, and
//! what cannot be told apart, is painted as it is seen, in a picture of the whole view.

use lilyframe_host::draw::{DrawList, Item, ItemKind, Rect, Tilt, undone};

use crate::paint::{Painter, Textures};

/// The most pictures of the whole view; past them there is only one, all of the page in it.
const MOST_WHOLE: usize = 3;
/// A flat picture's sides are whole numbers of these, in pixels: its size stays when what it holds moves a little.
const STEP: f64 = 32.0;
/// The largest flat picture, in views; past it, what it holds is painted as it is seen.
const MOST_VIEWS: f64 = 4.0;
/// How much finer than the screen a plane's picture is painted, on a screen of less than a pixel and a half a point: seen
/// through a tilt, between its pixels, its letters would be blurred.
const FINER: f64 = 2.0;
/// The least pixels of the screen a layer that fades covers to be a picture of its own, faded by who shows it.
const FADED: f64 = 60_000.0;
/// Pixels painted a frame, on average, past which a picture that fine is painted as fine as the screen (what moves is not
/// read), and under which it is fine again.
const BUSY: (f64, f64) = (45_000.0, 15_000.0);

/// As `DrawList::matrices`.
type Flat = [f64; 6];
/// Left, top, right, bottom.
type Edges = [f64; 4];

pub struct View {
    pub size: (f32, f32),
    pub pixels: (u32, u32),
    pub scale: f32,
    pub clear: u32,
    /// All of it in one picture, painted as it is seen.
    pub whole: bool,
}

#[derive(Default)]
pub struct Pieces {
    pieces: Vec<Piece>,
    last: u32,
}

pub struct Piece {
    /// Its number, the same from a frame to the next.
    pub id: u32,
    pub size: (u32, u32),
    /// From a point of its picture (0 to 1, from the top left) to the view: x, y and w by rows, each then divided by w.
    pub map: [f32; 9],
    /// The part of the view it shows in: x, y, width, height.
    pub shows: [f32; 4],
    /// Its opacity.
    pub alpha: f32,
    /// What was painted this time: x, y, width, height in its pixels.
    pub changed: Vec<[u32; 4]>,
    painter: Painter,
    mark: Mark,
    /// Its picture's corner on its plane, and its pixels to one of the plane's units.
    at: (f64, f64),
    scale: f64,
    /// The pixels it would have painted a frame, on average, were it fine; whether that is too many.
    load: f64,
    busy: bool,
    /// Its list's matrices the last time: one that differs by less than can be seen stays as it was.
    matrices: Vec<[f32; 6]>,
}

/// What tells a piece from the others: whether it is a plane's, and the first thing it draws.
#[derive(PartialEq, Clone, Copy)]
struct Mark(bool, u32, [u32; 4]);

/// Things that follow one another in the list and go in the same picture: on `plane`, or as they are seen.
struct Run {
    plane: Option<Tilt>,
    /// The clip put on them from outside their plane, on the view.
    outside: Option<Edges>,
    /// The opacity of the layer they are the whole of.
    alpha: f32,
    items: Vec<usize>,
}

impl Piece {
    /// Premultiplied 0xAARRGGBB, a row after another from the top.
    pub fn pixels(&self) -> &[u32] {
        self.painter.pixels()
    }
}

impl Pieces {
    /// The list painted where it changed since the last time.
    pub fn draw(&mut self, list: &DrawList, textures: &Textures, view: &View) {
        let mut runs = if view.whole { None } else { parted(list, view) }.unwrap_or_else(|| vec![Run::seen((0..list.items.len()).collect())]);
        if view.clear != 0 && runs.first().is_none_or(|r| r.plane.is_some()) {
            runs.insert(0, Run::seen(Vec::new()));
        }
        let marks: Vec<Mark> = runs.iter().map(|r| r.mark(list)).collect();
        let mut before: Vec<Option<Piece>> = self.pieces.drain(..).map(Some).collect();
        let mut taken: Vec<Option<Piece>> = marks.iter().map(|m| before.iter_mut().find(|p| p.as_ref().is_some_and(|p| p.mark == *m))?.take()).collect();
        for (piece, mark) in taken.iter_mut().zip(&marks).filter(|(p, _)| p.is_none()) {
            *piece = before.iter_mut().find(|p| p.as_ref().is_some_and(|p| p.mark.0 == mark.0)).and_then(Option::take);
        }
        for (at, ((run, mark), piece)) in runs.iter().zip(marks).zip(taken).enumerate() {
            let mut piece = piece.unwrap_or_else(|| {
                self.last += 1;
                Piece::new(self.last, mark)
            });
            piece.mark = mark;
            piece.draw(list, textures, view, run, if at == 0 { view.clear } else { 0 });
            self.pieces.push(piece);
        }
    }

    pub fn all(&self) -> &[Piece] {
        &self.pieces
    }
}

impl Piece {
    fn new(id: u32, mark: Mark) -> Piece {
        Piece {
            id,
            size: (0, 0),
            map: [0.0; 9],
            shows: [0.0; 4],
            alpha: 1.0,
            changed: Vec::new(),
            painter: Painter::new(),
            mark,
            at: (0.0, 0.0),
            scale: 0.0,
            load: 0.0,
            busy: false,
            matrices: Vec::new(),
        }
    }

    fn draw(&mut self, list: &DrawList, textures: &Textures, view: &View, run: &Run, clear: u32) {
        let (width, height) = (f64::from(view.size.0), f64::from(view.size.1));
        self.shows = run.outside.map_or([0.0, 0.0, view.size.0, view.size.1], |[l, t, r, b]| [l, t, (r - l).max(0.0), (b - t).max(0.0)].map(|v| v as f32));
        self.alpha = run.alpha;
        let Some(plane) = &run.plane else {
            self.size = view.pixels;
            self.map = [width, 0.0, 0.0, 0.0, height, 0.0, 0.0, 0.0, 1.0].map(|v| v as f32);
            self.changed = if run.items.len() == list.items.len() {
                self.painter.draw(list, textures, view.pixels, view.scale, clear)
            } else {
                let mut part = list.clone();
                part.items = run.items.iter().map(|&i| list.items[i]).collect();
                self.painter.draw(&part, textures, view.pixels, view.scale, clear)
            };
            return;
        };
        let mut laid = Laid::new(list, plane);
        let all = covered(run.items.iter().map(|&i| &list.items[i]), &mut laid, f64::from(view.scale));
        self.fit(plane, all, f64::from(view.scale), f64::from(view.pixels.0) * f64::from(view.pixels.1));
        let flat = laid.list(&run.items, self.at, &mut self.matrices);
        self.changed = self.painter.draw(&flat, textures, self.size, self.scale as f32, 0);
        self.weigh(f64::from(view.scale));
        let (w, h) = (f64::from(self.size.0) / self.scale, f64::from(self.size.1) / self.scale);
        let map = times(plane, &[[w, 0.0, self.at.0], [0.0, h, self.at.1], [0.0, 0.0, 1.0]]);
        self.map = std::array::from_fn(|i| map[i / 3][i % 3] as f32);
    }

    /// What this frame painted, and whether the next is to be painted fine.
    fn weigh(&mut self, screen: f64) {
        let painted: f64 = self.changed.iter().map(|c| f64::from(c[2]) * f64::from(c[3])).sum();
        // (Over a dozen frames: one that paints it whole, as the first does, is not enough.)
        self.load += (painted * (screen * FINER / self.scale).powi(2) - self.load) / 12.0;
        self.busy = self.load > if self.busy { BUSY.1 } else { BUSY.0 };
    }

    /// Its picture's place on its plane and its fineness, for all it holds: as they were when they still do.
    fn fit(&mut self, plane: &Tilt, [l, t, r, b]: Edges, screen: f64, pixels: f64) {
        let seen = screen * larger(plane, ((l + r) / 2.0, (t + b) / 2.0));
        let small = (r - l) * (b - t) * (seen * FINER).powi(2) <= pixels;
        let finer = if screen < 1.5 && small && !self.busy { FINER } else { 1.0 };
        let wanted = (seen * finer).clamp(screen / 4.0, screen * 4.0);
        let same = self.scale > 0.0 && (0.8..1.25).contains(&(wanted / self.scale));
        if !same {
            // (By steps: the screen's own when it is nearly that.)
            let (k, step) = (wanted / screen, if wanted >= 0.9 * screen { 4.0 } else { 16.0 });
            self.scale = (k * step).round() / step * screen;
        }
        let s = self.scale;
        // (A pixel more on each side: its edges fade in what is around them.)
        let [l, t, r, b] = [l * s - 2.0, t * s - 2.0, r * s + 2.0, b * s + 2.0];
        let [x, y] = [self.at.0 * s, self.at.1 * s];
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let holds = same && l >= x && t >= y && r <= x + w && b <= y + h;
        if holds && w * h <= 3.0 * (r - l + STEP) * (b - t + STEP) {
            return;
        }
        let (x, y) = ((l / STEP).floor() * STEP, (t / STEP).floor() * STEP);
        self.at = (x / s, y / s);
        self.size = ((((r - x) / STEP).ceil() * STEP) as u32, (((b - y) / STEP).ceil() * STEP) as u32);
    }
}

impl Run {
    fn seen(items: Vec<usize>) -> Run {
        Run { plane: None, outside: None, alpha: 1.0, items }
    }

    fn mark(&self, list: &DrawList) -> Mark {
        let first = self.items.iter().map(|&i| &list.items[i]).find(|i| !i.kind.is_layer_mark());
        first.map_or(Mark(self.plane.is_some(), 0, [0; 4]), |i| Mark(self.plane.is_some(), i.kind as u32, [i.rect.x, i.rect.y, i.rect.w, i.rect.h].map(f32::to_bits)))
    }
}

/// What things of a plane cover of it.
fn covered<'i>(items: impl Iterator<Item = &'i Item>, laid: &mut Laid, screen: f64) -> Edges {
    let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut reach = 0.0;
    for item in items {
        if item.kind == ItemKind::LayerBegin {
            let filter = (item.texture as usize).checked_sub(1).and_then(|f| laid.list.filters.get(f));
            reach += filter.map_or(0.0, |f| f64::from(f.reach(screen as f32)) / screen);
        }
        if item.kind.is_layer_mark() {
            continue;
        }
        let Some(m) = laid.flat(item.matrix) else { continue };
        let mut b = around(&m, &item.rect);
        if let Some(cut) = laid.clip(item.clip).0 {
            b = meet(b, cut);
        }
        if b[0] < b[2] && b[1] < b[3] {
            all = [all[0].min(b[0]), all[1].min(b[1]), all[2].max(b[2]), all[3].max(b[3])];
        }
    }
    if all[0] > all[2] { [0.0; 4] } else { [all[0] - reach, all[1] - reach, all[2] + reach, all[3] + reach] }
}

/// A list seen from one of its planes: what is on it, as it is there.
struct Laid<'a> {
    list: &'a DrawList,
    back: Option<Tilt>,
    /// The matrices looked at, each by its number in the list: none for one that is not on the plane.
    matrices: Vec<(u32, Option<Flat>)>,
    clips: Vec<(i32, (Option<Edges>, Option<Edges>))>,
}

impl<'a> Laid<'a> {
    fn new(list: &'a DrawList, plane: &Tilt) -> Laid<'a> {
        Laid { list, back: undone(plane), matrices: Vec::new(), clips: Vec::new() }
    }

    /// The matrix, on the plane, of what the list draws through its matrix `index`; none for what is not on the plane.
    fn flat(&mut self, index: u32) -> Option<Flat> {
        if let Some((_, known)) = self.matrices.iter().rev().find(|m| m.0 == index) {
            return *known;
        }
        let flat = self.list.tilt(index).zip(self.back.as_ref()).and_then(|(map, back)| {
            let [x, y, w] = times(back, map);
            // (Points of the two planes meet with no perspective between them.)
            let far = w[2];
            let level = far.abs() > 1e-9 && (w[0] / far).abs() < 1e-9 && (w[1] / far).abs() < 1e-9;
            level.then(|| [x[0], y[0], x[1], y[1], x[2], y[2]].map(|v| v / far))
        });
        let flat = flat.filter(|m| m.iter().all(|v| v.is_finite()));
        self.matrices.push((index, flat));
        flat
    }

    /// A clip: what those put on the plane leave of it, and what the others leave of the view.
    fn clip(&mut self, index: i32) -> (Option<Edges>, Option<Edges>) {
        let Some(space) = usize::try_from(index).ok().and_then(|at| self.list.clip_spaces.get(at)).copied() else { return (None, None) };
        if let Some((_, known)) = self.clips.iter().rev().find(|c| c.0 == index) {
            return *known;
        }
        let (mut on, mut outside) = self.clip(space.around);
        let both = |a: Option<Edges>, b: Edges| Some(a.map_or(b, |a| meet(a, b)));
        match self.flat(space.matrix) {
            // (A turned one is cut by a mask, in the list already; this is the box around it.)
            Some(m) => on = both(on, around(&m, &space.rect)),
            None => {
                let b = self.list.drawn_bounds(space.matrix, space.rect);
                outside = both(outside, around(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &b));
            }
        }
        self.clips.push((index, (on, outside)));
        (on, outside)
    }

    /// These things as they are on the plane, from the point `at` of it.
    fn list(&mut self, items: &[usize], at: (f64, f64), before: &mut Vec<[f32; 6]>) -> DrawList {
        let mut out = DrawList::new();
        (out.shapes, out.filters, out.has_layers) = (self.list.shapes.clone(), self.list.filters.clone(), self.list.has_layers);
        let (mut matrices, mut clips) = (Vec::<u32>::new(), Vec::<i32>::new());
        for item in items.iter().map(|&i| self.list.items[i]) {
            let matrix = matrices.iter().rposition(|&m| m == item.matrix).unwrap_or_else(|| {
                let [a, b, c, d, e, f] = self.flat(item.matrix).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let new = [a, b, c, d, e - at.0, f - at.1].map(|v| v as f32);
                let near = |old: &&[f32; 6]| (0..6).all(|k| (old[k] - new[k]).abs() < if k < 4 { 1e-5 } else { 2e-3 });
                out.matrices.push(before.get(matrices.len()).filter(near).copied().unwrap_or(new));
                matrices.push(item.matrix);
                matrices.len() - 1
            });
            let clip = match self.clip(item.clip).0 {
                None => -1,
                Some([l, t, r, b]) => clips.iter().rposition(|&c| c == item.clip).unwrap_or_else(|| {
                    // (To a thousandth: the same number each time.)
                    let [l, t, r, b] = [l - at.0, t - at.1, r - at.0, b - at.1].map(|v| (v * 1024.0).round() / 1024.0);
                    out.clips.push(Rect::new(l as f32, t as f32, (r - l).max(0.0) as f32, (b - t).max(0.0) as f32));
                    out.clip_rounds.push(Default::default());
                    clips.push(item.clip);
                    clips.len() - 1
                }) as i32,
            };
            out.items.push(Item { matrix: matrix as u32 + 1, clip, ..item });
        }
        before.clone_from(&out.matrices);
        out
    }
}

/// The list's runs; none when it is to be painted whole.
fn parted(list: &DrawList, view: &View) -> Option<Vec<Run>> {
    if list.tilts.is_empty() || list.has_backdrops || list.has_blends || list.clip_spaces.len() != list.clips.len() {
        return None;
    }
    let mut runs: Vec<Run> = Vec::new();
    // The last run's plane, as `Laid` sees the list from it.
    let mut laid: Option<Laid> = None;
    let mut i = 0;
    while let Some(item) = list.items.get(i) {
        let from = i;
        i = match item.kind {
            ItemKind::LayerBegin => end_of(list, from)? + 1,
            ItemKind::LayerEnd | ItemKind::LayerMask => return None,
            _ => from + 1,
        };
        let layer = item.kind == ItemKind::LayerBegin;
        if layer && !(item.thickness > 1.0 / 510.0) {
            continue;
        }
        let unit = &list.items[from..i];
        let Some(first) = unit.iter().find(|i| !i.kind.is_layer_mark()) else { continue };
        // On the plane of the run before it, on another, or on none.
        let turned = unit.iter().any(|i| DrawList::plane_of(i) != 0);
        let plane = list.tilt(first.matrix).filter(|p| !turned && undone(p).is_some());
        if let Some(plane) = plane {
            if faded(list, plane, unit, view)
                && let Some(outside) = together(&mut Laid::new(list, plane), unit)
            {
                runs.push(Run { plane: Some(*plane), outside, alpha: item.thickness.min(1.0), items: (from + 1..i - 1).collect() });
                laid = None;
                continue;
            }
            if let (Some(laid), Some(run)) = (&mut laid, runs.last_mut())
                && Some(run.outside) == together(laid, unit)
            {
                run.items.extend(from..i);
                continue;
            }
            let mut own = Laid::new(list, plane);
            if let Some(outside) = together(&mut own, unit) {
                runs.push(Run { plane: Some(*plane), outside, alpha: 1.0, items: (from..i).collect() });
                laid = Some(own);
                continue;
            }
        }
        laid = None;
        match runs.last_mut().filter(|r| r.plane.is_none() && r.alpha == 1.0) {
            Some(run) => run.items.extend(from..i),
            None => runs.push(Run::seen((from..i).collect())),
        }
    }
    let most = f64::from(view.pixels.0) * f64::from(view.pixels.1) * MOST_VIEWS;
    for run in &mut runs {
        let Some(plane) = &run.plane else { continue };
        let screen = f64::from(view.scale);
        let [l, t, r, b] = covered(run.items.iter().map(|&i| &list.items[i]), &mut Laid::new(list, plane), screen);
        let s = screen * larger(plane, ((l + r) / 2.0, (t + b) / 2.0)).clamp(0.25, 4.0);
        if !((r - l) * s * (b - t) * s <= most) {
            (run.plane, run.outside) = (None, None);
        }
    }
    runs.retain(|r| r.plane.as_ref().is_none_or(|p| in_view(p, covered(r.items.iter().map(|&i| &list.items[i]), &mut Laid::new(list, p), f64::from(view.scale)), view)));
    (runs.iter().filter(|r| r.plane.is_none()).count() <= MOST_WHOLE).then_some(runs)
}

/// Whether some of a part of a plane may be in the view.
fn in_view([x, y, w]: &Tilt, [l, t, r, b]: Edges, view: &View) -> bool {
    let points = [(l, t), (r, t), (l, b), (r, b)].map(|(u, v)| [x, y, w].map(|row| row[0] * u + row[1] * v + row[2]));
    // (Some of it behind the eye: it may be anywhere.)
    let (width, height) = (f64::from(view.size.0), f64::from(view.size.1));
    let past = |side: fn(&[f64; 3], f64, f64) -> bool| points.iter().all(|p| p[2] > 0.0 && side(p, width, height));
    !(past(|p, _, _| p[0] < 0.0) || past(|p, _, _| p[1] < 0.0) || past(|p, w, _| p[0] > w * p[2]) || past(|p, _, h| p[1] > h * p[2]))
}

/// Whether things of a plane are a layer that only fades, large enough to be a picture of its own.
fn faded(list: &DrawList, plane: &Tilt, unit: &[Item], view: &View) -> bool {
    let Some(begin) = unit.first().filter(|b| b.kind == ItemKind::LayerBegin && b.thickness < 0.999 && b.texture == 0) else { return false };
    let mut open = 0;
    let masked = unit.iter().any(|i| {
        open += i32::from(i.kind == ItemKind::LayerBegin) - i32::from(i.kind == ItemKind::LayerEnd);
        i.kind == ItemKind::LayerMask && open == 1
    });
    if masked || DrawList::blend_of(begin) != 0 {
        return false;
    }
    let [l, t, r, b] = covered(unit.iter(), &mut Laid::new(list, plane), f64::from(view.scale));
    (r - l) * (b - t) * (f64::from(view.scale) * larger(plane, ((l + r) / 2.0, (t + b) / 2.0))).powi(2) >= FADED
}

/// The end of the layer that begins at an item.
fn end_of(list: &DrawList, begin: usize) -> Option<usize> {
    let mut open = 0;
    for (i, item) in list.items.iter().enumerate().skip(begin) {
        match item.kind {
            ItemKind::LayerBegin => open += 1,
            ItemKind::LayerEnd if open == 1 => return Some(i),
            ItemKind::LayerEnd => open -= 1,
            _ => {}
        }
    }
    None
}

/// The clip put from outside on things of the plane, when they are all on it, in the same one.
fn together(laid: &mut Laid, unit: &[Item]) -> Option<Option<Edges>> {
    let mut outside = None;
    for item in unit.iter().filter(|i| !i.kind.is_layer_mark()) {
        laid.flat(item.matrix)?;
        let this = laid.clip(item.clip).1;
        if *outside.get_or_insert(this) != this {
            return None;
        }
    }
    outside
}

/// How much larger a plane is seen than it is, about a point of it.
fn larger([x, y, w]: &Tilt, (u, v): (f64, f64)) -> f64 {
    let at = |row: &[f64; 3]| row[0] * u + row[1] * v + row[2];
    let far = at(w).max(lilyframe_host::draw::NEAREST);
    let (sx, sy) = (at(x) / far, at(y) / far);
    let slope = |row: &[f64; 3], s: f64, k: usize| (row[k] - s * w[k]) / far;
    let size = (slope(x, sx, 0) * slope(y, sy, 1) - slope(y, sy, 0) * slope(x, sx, 1)).abs();
    if size.is_finite() && size > 0.0 { size.sqrt() } else { 1.0 }
}

/// The box around a rectangle drawn through a matrix.
fn around(m: &Flat, r: &Rect) -> Edges {
    let (l, t) = (f64::from(r.x), f64::from(r.y));
    let (r, b) = (l + f64::from(r.w), t + f64::from(r.h));
    let points = [(l, t), (r, t), (l, b), (r, b)].map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
    points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)])
}

fn meet(a: Edges, b: Edges) -> Edges {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// `next` first, then `map`.
fn times(map: &Tilt, next: &Tilt) -> Tilt {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| map[r][k] * next[k][c]).sum()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: View = View { size: (400.0, 300.0), pixels: (400, 300), scale: 1.0, clear: 0, whole: false };

    /// A plane turned about the vertical line `x`, seen from 1000 in front of the middle of the view.
    fn turned(x: f64, by: f64) -> Tilt {
        let eye = [[1.0, 0.0, 200.0], [0.0, 1.0, 150.0], [0.0, 0.0, 1.0]];
        let plane = [[by.cos(), 0.0, x - 200.0 - x * by.cos()], [0.0, 1.0, -150.0], [by.sin() / 1000.0, 0.0, 1.0 - x * by.sin() / 1000.0]];
        times(&eye, &plane)
    }

    fn on(list: &mut DrawList, plane: &Tilt, draw: impl FnOnce(&mut DrawList)) {
        list.push_plane(plane, 0, (0.0, 0.0));
        draw(list);
        list.pop_matrix();
    }

    fn two(by: f64) -> DrawList {
        let mut list = DrawList::new();
        on(&mut list, &turned(20.0, by), |l| l.rect(Rect::new(20.0, 20.0, 100.0, 50.0), 0xFF00_00FF, 0.0, None));
        on(&mut list, &turned(380.0, -by), |l| l.rect(Rect::new(280.0, 20.0, 100.0, 50.0), 0x00FF_00FF, 0.0, None));
        list
    }

    fn painted(pieces: &Pieces) -> usize {
        pieces.all().iter().map(|p| p.changed.len()).sum()
    }

    #[test]
    fn a_plane_that_moves_is_not_painted_again() {
        let mut pieces = Pieces::default();
        pieces.draw(&two(0.2), &Textures::default(), &VIEW);
        assert_eq!((pieces.all().len(), painted(&pieces)), (2, 2));
        let before: Vec<_> = pieces.all().iter().map(|p| (p.id, p.map)).collect();
        pieces.draw(&two(0.23), &Textures::default(), &VIEW);
        assert_eq!(painted(&pieces), 0);
        for (piece, (id, map)) in pieces.all().iter().zip(before) {
            assert_eq!(piece.id, id);
            assert_ne!(piece.map, map);
        }
    }

    #[test]
    fn a_picture_is_laid_down_where_its_plane_is() {
        let mut pieces = Pieces::default();
        pieces.draw(&two(0.2), &Textures::default(), &VIEW);
        let piece = &pieces.all()[0];
        // The first red point of its picture, and where the plane has the corner drawn there.
        let at = piece.pixels().iter().position(|&p| p == 0xFFFF_0000).expect("some red");
        let (u, v) = ((at % piece.size.0 as usize) as f32 / piece.size.0 as f32, (at / piece.size.0 as usize) as f32 / piece.size.1 as f32);
        let [x, y, w] = [0, 3, 6].map(|r| piece.map[r] * u + piece.map[r + 1] * v + piece.map[r + 2]);
        let seen = turned(20.0, 0.2).map(|row| row[0] * 20.0 + row[1] * 20.0 + row[2]);
        assert!((f64::from(x / w) - seen[0] / seen[2]).abs() < 0.6 && (f64::from(y / w) - seen[1] / seen[2]).abs() < 0.6, "{x} {y} {w} {seen:?}");
    }

    #[test]
    fn what_is_between_two_planes_stays_between_them() {
        let mut list = DrawList::new();
        on(&mut list, &turned(20.0, 0.2), |l| l.rect(Rect::new(20.0, 20.0, 100.0, 50.0), 0xFF00_00FF, 0.0, None));
        list.rect(Rect::new(60.0, 30.0, 300.0, 20.0), 0x0000_FFFF, 0.0, None);
        on(&mut list, &turned(380.0, -0.2), |l| l.rect(Rect::new(280.0, 20.0, 100.0, 50.0), 0x00FF_00FF, 0.0, None));
        let mut pieces = Pieces::default();
        pieces.draw(&list, &Textures::default(), &VIEW);
        assert_eq!(pieces.all().iter().map(|p| p.size == VIEW.pixels).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn a_layer_that_holds_two_planes_is_painted_as_it_is_seen() {
        let mut list = DrawList::new();
        list.push_layer(0.5);
        for (x, by) in [(20.0, 0.2), (380.0, -0.2)] {
            on(&mut list, &turned(x, by), |l| l.rect(Rect::new(x as f32 - 20.0, 20.0, 40.0, 50.0), 0xFF00_00FF, 0.0, None));
        }
        list.pop_layer();
        let mut pieces = Pieces::default();
        pieces.draw(&list, &Textures::default(), &VIEW);
        assert_eq!(pieces.all().iter().map(|p| (p.size, p.alpha)).collect::<Vec<_>>(), [(VIEW.pixels, 1.0)]);
    }

    #[test]
    fn a_large_layer_that_fades_is_not_painted_again() {
        let faded = |alpha: f32| {
            let mut list = DrawList::new();
            on(&mut list, &turned(200.0, 0.1), |l| {
                l.push_layer(alpha);
                l.rect(Rect::new(20.0, 20.0, 360.0, 200.0), 0xFFFF_FFFF, 0.0, None);
                l.rect(Rect::new(40.0, 40.0, 60.0, 60.0), 0xFF00_00FF, 0.0, None);
                l.pop_layer();
            });
            list
        };
        let mut pieces = Pieces::default();
        pieces.draw(&faded(0.4), &Textures::default(), &VIEW);
        pieces.draw(&faded(0.7), &Textures::default(), &VIEW);
        assert_eq!((pieces.all().len(), painted(&pieces), pieces.all()[0].alpha), (1, 0, 0.7));
    }

    #[test]
    fn a_clip_around_a_plane_stays_upright_and_what_is_out_of_the_view_is_left_out() {
        let mut list = DrawList::new();
        list.push_clip(Rect::new(0.0, 0.0, 400.0, 300.0));
        list.push_clip(Rect::new(10.0, 10.0, 60.0, 40.0));
        on(&mut list, &turned(20.0, 0.2), |l| l.rect(Rect::new(20.0, 20.0, 100.0, 50.0), 0xFF00_00FF, 0.0, None));
        list.pop_clip();
        on(&mut list, &turned(900.0, 0.2), |l| l.rect(Rect::new(900.0, 20.0, 100.0, 50.0), 0xFF00_00FF, 0.0, None));
        list.pop_clip();
        let mut pieces = Pieces::default();
        pieces.draw(&list, &Textures::default(), &VIEW);
        assert_eq!(pieces.all().iter().map(|p| p.shows).collect::<Vec<_>>(), [[10.0, 10.0, 60.0, 40.0]]);
    }
}
