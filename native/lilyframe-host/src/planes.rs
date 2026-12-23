//! The planes of a 3D rendering context (CSS Transforms 2 §4) in the order they are drawn.
//!
//! The core pushes a plane inside the plane its box is in (`core::PAINT_PLANE`), in paint order. They are drawn from the
//! farthest to the nearest, whatever box holds which: each plane's own commands are taken out as pieces (what it paints
//! before, between and after the planes in it), and the pieces sorted by where their planes lie, as Chromium's compositor
//! sorts its layers (`cc::BspTree`): what is behind a piece's plane before it, what is before it after it, what is on it in
//! paint order. Planes that cross are not split: one goes to the side its middle is on.

use crate::core::{self, PaintCommand};
use crate::draw::{Tilt, drawn_corners};
use crate::paint_order::Step;

/// The steps of a page with planes, each context's sorted, and the first plane of each plane's context.
pub(crate) struct Sorted {
    pub steps: Vec<Step>,
    /// By the command that pushes it, in their order.
    firsts: Vec<(usize, usize)>,
}

impl Sorted {
    /// The command that pushes the first plane of the context the plane `command` pushes is in.
    pub fn first(&self, command: usize) -> usize {
        self.firsts.binary_search_by_key(&command, |f| f.0).map_or(command, |at| self.firsts[at].1)
    }
}

/// The boxes a page last drew as planes, by their nodes.
#[derive(Default)]
pub(crate) struct Planes {
    /// Each, in the tree's order.
    nodes: Vec<usize>,
    /// Those in no other of them, each with the last node in it.
    outermost: Vec<(usize, usize)>,
}

impl Planes {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The planes of `sorted`'s commands. `end`: the last node in one.
    pub fn of(sorted: &Sorted, owners: &[Option<usize>], end: impl Fn(usize) -> usize) -> Planes {
        let mut nodes = sorted.firsts.iter().filter_map(|f| owners.get(f.0).copied().flatten()).collect::<Vec<_>>();
        nodes.sort_unstable();
        let mut outermost: Vec<(usize, usize)> = Vec::new();
        for &n in &nodes {
            if outermost.last().is_none_or(|last| last.1 < n) {
                outermost.push((n, end(n)));
            }
        }
        Planes { nodes, outermost }
    }

    /// Whether `n` is one.
    pub fn is_plane(&self, n: usize) -> bool {
        self.nodes.binary_search(&n).is_ok()
    }

    /// The outermost one `n` is or is in.
    pub fn around(&self, n: usize) -> Option<usize> {
        let after = self.outermost.partition_point(|o| o.0 <= n);
        self.outermost[..after].last().filter(|o| n <= o.1).map(|o| o.0)
    }
}

/// The rows x, y, z and w of the map a command pushes, a matrix's or a plane's, of points as laid out.
fn rows(c: &PaintCommand) -> [[f64; 3]; 4] {
    let r = |values: [f32; 3]| values.map(f64::from);
    let (x, y) = (r([c.radii[0], c.radii[2], c.rect.x]), r([c.radii[1], c.radii[3], c.rect.y]));
    if c.flags & core::PAINT_PLANE == 0 {
        return [x, y, [0.0; 3], [0.0, 0.0, 1.0]];
    }
    let (u, v) = (f64::from(c.rect.width), f64::from(c.rect.height));
    [x, y, r([c.radii_y[0], c.radii_y[1], c.radii_y[2]]), r([c.border[0], c.border[1], c.border[2]])]
        .map(|row| [row[0], row[1], row[2] - row[0] * u - row[1] * v])
}

/// The map a command pushes, of points moved by (`dx`, `dy`) from where they are laid out to points moved so too.
pub(crate) fn map_of(c: &PaintCommand, (dx, dy): (f32, f32)) -> Tilt {
    let [x, y, _, w] = rows(c);
    let (dx, dy) = (f64::from(dx), f64::from(dy));
    let [x, y, w] = [x, y, w].map(|row| [row[0], row[1], row[2] - row[0] * dx - row[1] * dy]);
    [std::array::from_fn(|k| x[k] + dx * w[k]), std::array::from_fn(|k| y[k] + dy * w[k]), w]
}

type Bounds = [f64; 4];

/// What a plane paints in one go, between the planes in it.
struct Piece {
    plane: usize,
    steps: Vec<Step>,
    /// Whether it draws something (not clips alone), and where, on its plane.
    draws: bool,
    bounds: Option<Bounds>,
}

/// A plane open: its number in its context, its clips open, its layers open, and the matrices pushed on it.
struct Open {
    plane: usize,
    clips: Vec<usize>,
    layers: usize,
    matrices: Vec<Tilt>,
}

/// A 3D rendering context being read.
struct Context {
    first: usize,
    /// The commands that push and pop each plane.
    planes: Vec<(usize, usize)>,
    open: Vec<Open>,
    pieces: Vec<Piece>,
}

impl Context {
    fn new(push: usize) -> Context {
        let mut context = Context { first: push, planes: Vec::new(), open: Vec::new(), pieces: Vec::new() };
        context.enter(push);
        context
    }

    fn piece(&mut self) -> &mut Piece {
        let last = self.pieces.len() - 1;
        &mut self.pieces[last]
    }

    fn start(&mut self, plane: usize) {
        self.pieces.push(Piece { plane, steps: Vec::new(), draws: false, bounds: None });
    }

    fn enter(&mut self, push: usize) {
        // The clips open on the plane it is in are closed around it.
        let clips = self.open.last().map_or(0, |open| open.clips.len());
        if !self.pieces.is_empty() {
            let pop = Step { command: usize::MAX, clip: false, pop: true, layer: None, layer_end: false };
            self.piece().steps.extend(std::iter::repeat_n(pop, clips));
        }
        self.planes.push((push, push));
        self.open.push(Open { plane: self.planes.len() - 1, clips: Vec::new(), layers: 0, matrices: Vec::new() });
        self.start(self.planes.len() - 1);
    }

    fn leave(&mut self, pop: usize) {
        if let Some(open) = self.open.pop() {
            self.planes[open.plane].1 = pop;
        }
        if let Some(open) = self.open.last() {
            let (plane, clips) = (open.plane, open.clips.clone());
            self.start(plane);
            let again = clips.into_iter().map(|command| Step { command, clip: true, pop: false, layer: None, layer_end: false });
            self.piece().steps.extend(again);
        }
    }

    /// Something drawn at `bounds` on the plane open last, or in the matrices pushed on it.
    fn draws(&mut self, bounds: Bounds) {
        let bounds = self.open.last().and_then(|open| open.matrices.last()).map_or(Some(bounds), |map| seen(map, bounds));
        let piece = self.piece();
        piece.draws = true;
        let Some(b) = bounds else { return };
        piece.bounds = Some(piece.bounds.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]));
    }

    /// Its steps, sorted, and where they draw around it.
    fn sorted(mut self, commands: &[PaintCommand]) -> (Vec<Step>, Vec<Bounds>) {
        self.pieces.retain(|piece| piece.draws);
        let maps = self.planes.iter().map(|&(push, _)| rows(&commands[push])).collect::<Vec<_>>();
        let faces = self.pieces.iter().map(|piece| Face::of(&maps[piece.plane], piece.bounds.unwrap_or([0.0; 4]))).collect::<Vec<_>>();
        let around = faces.iter().filter_map(Face::bounds).collect();
        let mut steps = Vec::with_capacity(self.pieces.iter().map(|piece| piece.steps.len() + 2).sum());
        for at in by_depth(&faces) {
            let piece = &self.pieces[at];
            let (push, pop) = self.planes[piece.plane];
            steps.push(Step::draw(push));
            steps.extend_from_slice(&piece.steps);
            steps.push(Step::draw(pop));
        }
        (steps, around)
    }
}

fn seen(map: &Tilt, bounds: Bounds) -> Option<Bounds> {
    let (points, count) = drawn_corners(map, bounds);
    around(points[..count].iter().map(|p| (p[0], p[1])))
}

fn around(points: impl Iterator<Item = (f64, f64)>) -> Option<Bounds> {
    points.fold(None, |all, (x, y)| {
        let [x0, y0, x1, y1] = all.unwrap_or([x, y, x, y]);
        Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)])
    })
}

/// What opened a transformation.
enum Pushed {
    /// The first plane of a context, or one in it: read as such.
    First,
    Inside,
    /// Anything else, kept where it is.
    Kept,
}

/// `steps` with the planes of each 3D rendering context drawn from the farthest to the nearest; none when they push no
/// plane.
pub(crate) fn sorted(steps: &[Step], commands: &[PaintCommand]) -> Option<Sorted> {
    let plane = |c: &PaintCommand| c.kind == core::PAINT_PUSH_TRANSFORM && c.flags & core::PAINT_PLANE != 0;
    if !commands.iter().any(plane) {
        return None;
    }
    let mut out = Vec::with_capacity(steps.len());
    let mut firsts = Vec::new();
    let mut contexts: Vec<Context> = Vec::new();
    let mut pushed: Vec<Pushed> = Vec::new();
    for &step in steps {
        let c = commands.get(step.command);
        let kind = if step.layer.is_some() {
            0
        } else if step.pop {
            core::PAINT_POP_CLIP
        } else if step.clip {
            core::PAINT_PUSH_CLIP
        } else {
            c.map_or(0, |c| c.kind)
        };
        match (kind, c) {
            (core::PAINT_PUSH_TRANSFORM, Some(c)) => {
                let inside = c.flags & core::PAINT_PLANE_INSIDE != 0;
                if plane(c) && !inside {
                    firsts.push((step.command, step.command));
                    contexts.push(Context::new(step.command));
                    pushed.push(Pushed::First);
                    continue;
                }
                if let Some(context) = contexts.last_mut().filter(|_| plane(c)) {
                    firsts.push((step.command, context.first));
                    // (In a picture of its own or a matrix, which the box should not let its planes be in: kept there.)
                    if context.open.last().is_some_and(|open| open.layers == 0 && open.matrices.is_empty()) {
                        context.enter(step.command);
                        pushed.push(Pushed::Inside);
                        continue;
                    }
                }
                if let Some(open) = contexts.last_mut().and_then(|context| context.open.last_mut()) {
                    let map = map_of(c, (0.0, 0.0));
                    open.matrices.push(open.matrices.last().map_or(map, |around| crate::draw::composed(around, &map)));
                }
                pushed.push(Pushed::Kept);
            }
            (core::PAINT_POP_TRANSFORM, _) => match pushed.pop() {
                Some(Pushed::First) => {
                    let Some(mut context) = contexts.pop() else { continue };
                    context.leave(step.command);
                    let (steps, drawn) = context.sorted(commands);
                    match contexts.last_mut() {
                        Some(around) => {
                            around.piece().steps.extend(steps);
                            drawn.into_iter().for_each(|bounds| around.draws(bounds));
                        }
                        None => out.extend(steps),
                    }
                    continue;
                }
                Some(Pushed::Inside) => {
                    if let Some(context) = contexts.last_mut() {
                        context.leave(step.command);
                    }
                    continue;
                }
                Some(Pushed::Kept) | None => {
                    if let Some(open) = contexts.last_mut().and_then(|context| context.open.last_mut()) {
                        open.matrices.pop();
                    }
                }
            },
            _ => {}
        }
        let Some(context) = contexts.last_mut() else {
            out.push(step);
            continue;
        };
        context.piece().steps.push(step);
        let Some(open) = context.open.last_mut() else { continue };
        match (kind, c) {
            (core::PAINT_PUSH_CLIP, _) => open.clips.push(step.command),
            (core::PAINT_POP_CLIP, _) => {
                open.clips.pop();
            }
            (0, _) if step.layer.is_some() => {
                open.layers = if step.layer_end { open.layers.saturating_sub(1) } else { open.layers + 1 };
                context.piece().draws = true;
            }
            (core::PAINT_PUSH_TRANSFORM | core::PAINT_POP_TRANSFORM, _) | (_, None) => {}
            (_, Some(c)) => {
                let (x, y) = (f64::from(c.rect.x), f64::from(c.rect.y));
                context.draws([x, y, x + f64::from(c.rect.width), y + f64::from(c.rect.height)]);
            }
        }
    }
    // (Only a list cut short leaves one open.)
    for context in contexts {
        out.extend(context.sorted(commands).0);
    }
    firsts.sort_unstable();
    Some(Sorted { steps: out, firsts })
}

/// What a piece draws as it is seen: the polygon its bounds make, after the perspective, x and y on the screen and z towards
/// the eye.
struct Face {
    points: [[f64; 3]; 5],
    count: usize,
    middle: [f64; 3],
    /// Of its plane, towards the eye; none for a piece no plane is found of (nothing of it is seen).
    normal: Option<[f64; 3]>,
}

impl Face {
    fn of(rows: &[[f64; 3]; 4], bounds: Bounds) -> Face {
        let (corners, count) = drawn_corners(rows, bounds);
        let points = corners.map(|p| [p[0], p[1], p[2]]);
        let middle = std::array::from_fn(|k| points[..count].iter().map(|p| p[k]).sum::<f64>() / count.max(1) as f64);
        // (Newell's: every corner has its part.)
        let mut normal = [0.0; 3];
        for at in 0..count {
            let (p, q) = (points[at], points[(at + 1) % count]);
            for k in 0..3 {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                normal[k] += (p[i] - q[i]) * (p[j] + q[j]);
            }
        }
        let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
        let length = if normal[2] < 0.0 { -length } else { length };
        let normal = (length != 0.0 && length.is_finite()).then(|| normal.map(|v| v / length));
        Face { points, count, middle, normal }
    }

    fn bounds(&self) -> Option<Bounds> {
        around(self.points[..self.count].iter().map(|p| (p[0], p[1])))
    }

    /// On which side of a plane it is: behind it, on it, before it.
    fn side(&self, plane: &Face, normal: [f64; 3]) -> std::cmp::Ordering {
        // (Chromium's: a twentieth of a pixel is on the plane.)
        const ON: f64 = 0.05;
        let from = |p: &[f64; 3]| (0..3).map(|k| (p[k] - plane.middle[k]) * normal[k]).sum::<f64>();
        let (mut behind, mut before) = (false, false);
        for point in &self.points[..self.count] {
            let at = from(point);
            (behind, before) = (behind || at < -ON, before || at > ON);
        }
        match (behind, before) {
            (false, false) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => if from(&self.middle) < 0.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater },
        }
    }
}

/// The faces (in paint order) from the farthest to the nearest, by their numbers.
fn by_depth(faces: &[Face]) -> Vec<usize> {
    /// How many times a face is held against another's plane, at most: past it, the rest go by their middles.
    const LOOKS: usize = 1 << 20;
    enum Task {
        Sort(Vec<usize>),
        Give(Vec<usize>),
    }
    let mut looks = 0;
    let mut out = Vec::with_capacity(faces.len());
    let mut tasks = vec![Task::Sort((0..faces.len()).collect())];
    while let Some(task) = tasks.pop() {
        let mut rest = match task {
            Task::Give(faces) => {
                out.extend(faces);
                continue;
            }
            Task::Sort(rest) => rest,
        };
        let Some(&first) = rest.first() else { continue };
        looks += rest.len();
        if looks > LOOKS {
            rest.sort_by(|&a, &b| faces[a].middle[2].total_cmp(&faces[b].middle[2]));
            out.extend(rest);
            continue;
        }
        let Some(normal) = faces[first].normal else {
            out.push(first);
            rest.remove(0);
            tasks.push(Task::Sort(rest));
            continue;
        };
        let (mut behind, mut on, mut before) = (Vec::new(), vec![first], Vec::new());
        for &at in &rest[1..] {
            match faces[at].side(&faces[first], normal) {
                std::cmp::Ordering::Less => behind.push(at),
                std::cmp::Ordering::Equal => on.push(at),
                std::cmp::Ordering::Greater => before.push(at),
            }
        }
        // (The last given is the first done.)
        tasks.extend([Task::Sort(before), Task::Give(on), Task::Sort(behind)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane's push, its map `rows` about the origin.
    fn push(rows: [[f32; 3]; 4], inside: bool) -> PaintCommand {
        let [x, y, z, w] = rows;
        PaintCommand {
            kind: core::PAINT_PUSH_TRANSFORM,
            flags: core::PAINT_PLANE | if inside { core::PAINT_PLANE_INSIDE } else { 0 },
            radii: [x[0], y[0], x[1], y[1]],
            rect: core::PaintRect { x: x[2], y: y[2], width: 0.0, height: 0.0 },
            border: [w[0], w[1], w[2], 0.0],
            radii_y: [z[0], z[1], z[2], 0.0],
            ..PaintCommand::default()
        }
    }

    /// Flat, `z` nearer, seen from `distance`.
    fn at(z: f32, distance: f32, inside: bool) -> PaintCommand {
        push([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, z], [0.0, 0.0, 1.0 - z / distance]], inside)
    }

    fn fill(x: f32, y: f32, width: f32, height: f32) -> PaintCommand {
        PaintCommand { kind: core::PAINT_FILL, rect: core::PaintRect { x, y, width, height }, ..PaintCommand::default() }
    }

    fn of(kind: u32) -> PaintCommand {
        PaintCommand { kind, ..PaintCommand::default() }
    }

    const POP: u32 = core::PAINT_POP_TRANSFORM;

    /// The commands drawn, in order (a clip pushed again as itself, a step that pops one as 100).
    fn drawn(commands: &[PaintCommand]) -> Vec<usize> {
        let steps: Vec<Step> = (0..commands.len()).map(Step::draw).collect();
        sorted(&steps, commands).unwrap().steps.iter().map(|s| if s.pop { 100 } else { s.command }).collect()
    }

    #[test]
    fn a_page_without_a_plane_is_left_as_it_is() {
        let turned = PaintCommand { radii: [0.0, 1.0, -1.0, 0.0], ..of(core::PAINT_PUSH_TRANSFORM) };
        let commands = [fill(0.0, 0.0, 9.0, 9.0), turned, fill(0.0, 0.0, 9.0, 9.0), of(POP)];
        assert!(sorted(&(0..4).map(Step::draw).collect::<Vec<_>>(), &commands).is_none());
    }

    #[test]
    fn the_planes_of_a_context_go_from_the_farthest_to_the_nearest() {
        let square = || fill(0.0, 0.0, 100.0, 100.0);
        // The first box's background, a near plane, a far one, one on it, and what the first box paints after them.
        let commands = [
            fill(0.0, 0.0, 500.0, 500.0),
            at(0.0, 500.0, false), square(),
            at(50.0, 500.0, true), square(), of(POP),
            at(-50.0, 500.0, true), square(), of(POP),
            at(0.0, 500.0, true), square(), of(POP),
            square(), of(POP),
            fill(0.0, 0.0, 10.0, 10.0),
        ];
        assert_eq!(drawn(&commands), [0, 6, 7, 8, 1, 2, 13, 9, 10, 11, 1, 12, 13, 3, 4, 5, 14]);
    }

    #[test]
    fn a_clip_of_a_plane_is_closed_around_the_planes_in_it() {
        let clip = PaintCommand { rect: core::PaintRect { x: 0.0, y: 0.0, width: 50.0, height: 50.0 }, ..of(core::PAINT_PUSH_CLIP) };
        let square = || fill(0.0, 0.0, 100.0, 100.0);
        let commands = [
            at(0.0, 500.0, false), clip, square(),
            at(-10.0, 500.0, true), square(), of(POP),
            square(), of(core::PAINT_POP_CLIP), of(POP),
        ];
        assert_eq!(drawn(&commands), [3, 4, 5, 0, 1, 2, 100, 8, 0, 1, 6, 7, 8]);
    }

    #[test]
    fn a_context_in_a_flat_plane_is_sorted_apart() {
        let square = || fill(0.0, 0.0, 100.0, 100.0);
        let commands = [
            at(0.0, 500.0, false),
            // A flat plane of the outer context, near, with a context of its own whose planes are farther than all.
            at(20.0, 500.0, true), at(0.0, 900.0, false), square(),
            at(-90.0, 900.0, true), square(), of(POP), of(POP), of(POP),
            at(10.0, 500.0, true), square(), of(POP),
            of(POP),
        ];
        assert_eq!(drawn(&commands), [9, 10, 11, 1, 4, 5, 6, 2, 3, 7, 8]);
        let steps: Vec<Step> = (0..commands.len()).map(Step::draw).collect();
        let sorted = sorted(&steps, &commands).unwrap();
        assert_eq!([0, 1, 2, 4, 9].map(|push| sorted.first(push)), [0, 0, 2, 2, 0]);
    }

    #[test]
    fn the_sides_of_a_cube_show_the_near_ones_last() {
        // Turned about its middle: the front, the back, the left, the right, the top, the bottom, of 100 px.
        let turn = |(ax, ay): (f64, f64), side: usize| {
            let ((sx, cx), (sy, cy)) = (ax.to_radians().sin_cos(), ay.to_radians().sin_cos());
            // A point of the side from the cube's middle.
            let on = |u: f64, v: f64| match side {
                0 => [u, v, 50.0],
                1 => [-u, v, -50.0],
                2 => [-50.0, v, u],
                3 => [50.0, v, -u],
                4 => [u, -50.0, v],
                _ => [u, 50.0, -v],
            };
            let seen = |u: f64, v: f64| {
                let [x, y, z] = on(u, v);
                let (x, z) = (cy * x + sy * z, cy * z - sy * x);
                let (y, z) = (cx * y - sx * z, sx * y + cx * z);
                [x, y, z, 1.0 - z / 400.0]
            };
            let (o, u, v) = (seen(0.0, 0.0), seen(1.0, 0.0), seen(0.0, 1.0));
            push(std::array::from_fn(|r| [(u[r] - o[r]) as f32, (v[r] - o[r]) as f32, o[r] as f32]), true)
        };
        for angles in [(0.0, 0.0), (20.0, 30.0), (-35.0, 120.0), (80.0, 200.0), (-60.0, -45.0)] {
            let mut commands = vec![at(0.0, 400.0, false)];
            for side in 0..6 {
                commands.extend([turn(angles, side), fill(-50.0, -50.0, 100.0, 100.0), of(POP)]);
            }
            commands.push(of(POP));
            let sides: Vec<usize> = drawn(&commands).into_iter().filter(|c| c % 3 == 2).map(|c| c / 3).collect();
            // (A side turned to the eye hides those that are not; seen after the perspective.)
            let faces = |side: usize| {
                let [x, y, _, w] = rows(&commands[1 + 3 * side]);
                let p = |u: f64, v: f64| {
                    let at = |row: [f64; 3]| row[0] * u + row[1] * v + row[2];
                    (at(x) / at(w), at(y) / at(w))
                };
                let (a, b, c) = (p(-50.0, -50.0), p(50.0, -50.0), p(-50.0, 50.0));
                (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) > 0.01
            };
            let (first, last) = (sides.iter().rposition(|&s| !faces(s)), sides.iter().position(|&s| faces(s)));
            assert_eq!(sides.len(), 6);
            assert!(first < last, "{angles:?}: {sides:?} {:?}", sides.iter().map(|&s| faces(s)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn many_planes_are_sorted_in_a_bounded_time() {
        // Nearer and nearer to the first: the longest a sort by planes takes.
        let mut commands = vec![at(0.0, 5000.0, false)];
        for k in 0..20_000 {
            commands.extend([at(k as f32 * 0.2, 50_000.0, true), fill(0.0, 0.0, 10.0, 10.0), of(POP)]);
        }
        commands.push(of(POP));
        let order: Vec<usize> = drawn(&commands).into_iter().filter(|c| c % 3 == 2).collect();
        assert!(order.len() == 20_000 && order.is_sorted());
    }
}
