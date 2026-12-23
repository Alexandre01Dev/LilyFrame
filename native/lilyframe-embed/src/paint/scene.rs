//! A draw list made ready: what each item lays and where, its layers paired, bounded and planned, before any pixel is drawn.
//!
//! What a layer costs is decided here from the whole list and the picture's size, never from the part being drawn again, so
//! that a part drawn again is what the whole would be. A list may be anything: indices, sizes and marks are checked, layers
//! deeper than `MOST_DEEP`, or whose targets together would pass `MOST_PIXELS`, are folded (their alpha and colours into
//! what they hold), blurs past `MOST_WORK` left out.

use super::damage::{Key, Mark};
use super::filters::{Step, extent, needs, numbers, sane, steps_of};
use super::pixel::{Area, Ink, NOWHERE, is_empty, join, meet, pixels_in, whole};
use super::raster::{Form, Kind, Place, Quad, RingForm};
use super::sdf::{CentreLine, Round};
use super::textures::{TexelKind, Texels, Textures};
use lilyframe_host::draw::{ColorMatrix, DrawList, Item, ItemKind, Rect, undone};

/// The layers one within another that have targets of their own.
const MOST_DEEP: usize = 48;
/// The pixels of the targets in use at once (256 MB).
const MOST_PIXELS: u64 = 1 << 26;
/// The pixels a frame's filters may go over, in passes (a full 1600 x 1200 blur is 15 millions of them).
const MOST_WORK: u64 = 1 << 30;
/// A layer whose picture is drawn whole and is larger than this is drawn apart from the bands, once.
const HEAVY: u64 = 1 << 14;
/// So is a smaller one for each time it is as high as this: it crosses many bands, and would be begun in each.
const HIGH: u64 = 128;

/// One thing the list draws, or a layer: then what it holds follows it, up to `end`.
pub struct Node<'a> {
    pub what: What<'a>,
    /// The pixels it may touch in the target it is drawn into: not empty.
    pub area: Area,
    /// What it paints, as a number (a layer that is not `whole`: what it does to what it holds).
    pub key: u64,
    pub end: usize,
    /// The part of the target it reads besides the pixels it draws on (a backdrop that blurs what is under it).
    pub reads: Option<Area>,
    /// The item it comes from.
    item: usize,
}

pub enum What<'a> {
    Quad(Quad<'a>),
    Group(Box<Group>),
    Behind(Box<Behind<'a>>),
}

/// How a picture is laid on what is under it.
#[derive(Debug)]
pub struct Lay {
    pub alpha: f32,
    /// CSS mix-blend-mode, 0 normal to 15.
    pub blend: u8,
    /// The colours' matrix it goes through first.
    pub matrix: Option<[f32; 12]>,
    pub round: Option<Round>,
}

/// A layer: a picture of its own.
pub struct Group {
    pub lay: Lay,
    /// The node its masked content begins at, what is before it being the mask.
    pub content: Option<usize>,
    pub steps: Vec<Step>,
    pub needs: Vec<Area>,
    /// Its picture's place, before its filter.
    pub source: Area,
    /// It must be drawn whole, whatever part of it is wanted (a filter, or a backdrop inside, reads past each pixel).
    pub whole: bool,
    /// Worth a turn of its own, all threads on it; or it holds something that is.
    pub heavy: bool,
    /// The pixels its own targets take, and those its filter goes over.
    pub pixels: u64,
    work: u64,
}

/// A backdrop: what is under a box, through a filter, laid back.
pub struct Behind<'a> {
    pub lay: Lay,
    pub steps: Vec<Step>,
    /// Its box on whole pixels, what it reads and filters.
    pub at: Area,
    /// Its shape.
    pub cut: Quad<'a>,
    /// It reads what is under the layer it is the first thing of.
    pub under: bool,
}

/// What folded layers do to what they hold.
#[derive(Clone, Copy)]
struct Fold {
    alpha: f32,
    matrix: Option<ColorMatrix>,
}

const AS_IT_IS: Fold = Fold { alpha: 1.0, matrix: None };

/// A layer open while the list is gone through: what it changed, to be put back when it closes.
struct Open {
    /// Its node when it has a target of its own.
    node: Option<usize>,
    begin: usize,
    fold: Fold,
    limit: Area,
    lifted: i32,
    masking: bool,
    /// Of a target: around what is drawn in it so far (since its mask), and around its mask.
    bounds: Area,
    mask: Option<Area>,
    /// Something in it reads past its own pixels in this target, or in the one under it.
    reads_own: bool,
    reads_under: Option<Area>,
    /// Something in it reads the target under it pixel for pixel: past its own too once its picture is drawn whole.
    sees_under: Option<Area>,
    /// Something in it is worth a turn of its own.
    heavy: bool,
    /// Where its picture may show.
    shows: Area,
}

/// What the list's marks pair with: a LayerBegin's end and first mask mark, whether an end or a mask mark counts.
struct Pairs {
    end: Vec<u32>,
    mask: Vec<u32>,
    /// Whether a LayerBegin's layer holds a backdrop, itself or in the layers within.
    behind: Vec<bool>,
}

const NONE: u32 = u32::MAX;

impl Pairs {
    fn new(items: &[Item]) -> Pairs {
        if !items.iter().any(|i| i.kind.is_layer_mark()) {
            return Pairs { end: Vec::new(), mask: Vec::new(), behind: Vec::new() };
        }
        let mut pairs = Pairs { end: vec![NONE; items.len()], mask: vec![NONE; items.len()], behind: vec![false; items.len()] };
        let mut open = Vec::new();
        for (i, item) in items.iter().enumerate() {
            match item.kind {
                // (One never closed goes to the end of the list.)
                ItemKind::LayerBegin => {
                    pairs.end[i] = items.len() as u32;
                    open.push(i);
                }
                ItemKind::LayerEnd => {
                    if let Some(begin) = open.pop() {
                        pairs.end[begin] = i as u32;
                        pairs.end[i] = begin as u32;
                        pairs.pass_behind(begin, &open);
                    }
                }
                ItemKind::LayerMask => {
                    if let Some(&begin) = open.last()
                        && pairs.mask[begin] == NONE
                    {
                        pairs.mask[begin] = i as u32;
                        pairs.mask[i] = begin as u32;
                    }
                }
                ItemKind::Backdrop => {
                    if let Some(&begin) = open.last() {
                        pairs.behind[begin] = true;
                    }
                }
                _ => {}
            }
        }
        while let Some(begin) = open.pop() {
            pairs.pass_behind(begin, &open);
        }
        pairs
    }

    /// A layer closed: the one around it holds what it does.
    fn pass_behind(&mut self, begin: usize, open: &[usize]) {
        if let Some(&around) = open.last() {
            self.behind[around] |= self.behind[begin];
        }
    }

    fn end(&self, i: usize) -> Option<usize> {
        self.end.get(i).filter(|&&e| e != NONE).map(|&e| e as usize)
    }

    fn mask(&self, i: usize) -> Option<usize> {
        self.mask.get(i).filter(|&&m| m != NONE).map(|&m| m as usize)
    }
}

pub struct Scene<'a> {
    pub nodes: Vec<Node<'a>>,
    list: &'a DrawList,
    textures: &'a Textures,
    surface: Area,
    scale: f32,
}

impl<'a> Scene<'a> {
    pub fn new(list: &'a DrawList, textures: &'a Textures, surface: Area, scale: f32) -> Scene<'a> {
        let mut scene = Scene { nodes: Vec::with_capacity(list.items.len()), list, textures, surface, scale };
        let pairs = Pairs::new(&list.items);
        scene.plan(&pairs, &[]);
        // Layers past the budget folded, then planned again without them. (One folded may leave another larger: a few
        // rounds, then every layer that needs a target is folded.)
        let mut folded = Vec::new();
        for round in 0..5 {
            let over = scene.over_budget(round == 4);
            if over.is_empty() {
                break;
            }
            folded.resize(list.items.len(), false);
            for i in over {
                folded[i] = true;
            }
            scene.nodes.clear();
            scene.plan(&pairs, &folded);
        }
        scene
    }

    /// The items of the layers and backdrops that do not fit (all that have a target: `every`, when one does not).
    fn over_budget(&self, every: bool) -> Vec<usize> {
        let (mut over, mut open) = (Vec::new(), Vec::<(usize, u64)>::new());
        let (mut held, mut work) = (0u64, 0u64);
        for (i, node) in self.nodes.iter().enumerate() {
            while let Some(&(end, pixels)) = open.last().filter(|(end, _)| *end <= i) {
                debug_assert!(end <= i);
                held -= pixels;
                open.pop();
            }
            let (pixels, passes) = match &node.what {
                What::Quad(_) => continue,
                What::Group(g) => (g.pixels, g.work),
                What::Behind(b) => {
                    // (Each of its pictures is as large as its box.)
                    let box_pixels = pixels_in(&b.at);
                    let passes: u64 = b.steps.iter().map(Step::passes).sum();
                    (box_pixels * 3, box_pixels.saturating_mul(passes))
                }
            };
            if held + pixels > MOST_PIXELS || work + passes > MOST_WORK {
                // (What it holds is planned again: it counts for nothing here.)
                over.push(node.item);
                continue;
            }
            work += passes;
            held += pixels;
            open.push((node.end, pixels));
        }
        if every && !over.is_empty() {
            over = self.nodes.iter().filter(|n| !matches!(n.what, What::Quad(_))).map(|n| n.item).collect();
        }
        over
    }

    fn plan(&mut self, pairs: &Pairs, folded: &[bool]) {
        let items = &self.list.items;
        let mut open: Vec<Open> = Vec::new();
        // The layers open that have a target, innermost last (their places in `open`).
        let mut targets: Vec<usize> = Vec::new();
        let (mut fold, mut limit, mut lifted, mut masking) = (AS_IT_IS, self.surface, -1, false);
        let mut i = 0;
        while let Some(item) = items.get(i) {
            let at = i;
            i += 1;
            match item.kind {
                ItemKind::LayerBegin => {
                    let Some(end) = pairs.end(at) else { continue };
                    let own_alpha = if item.thickness.is_finite() { item.thickness.clamp(0.0, 1.0) } else { 0.0 };
                    let alpha = own_alpha * fold.alpha;
                    if alpha <= 1.0 / 510.0 {
                        i = end + 1;
                        continue;
                    }
                    let mask = pairs.mask(at);
                    let filter = (item.texture as usize).checked_sub(1).and_then(|f| self.list.filters.get(f));
                    let m = self.matrix(item.matrix).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                    let mut layer = Open {
                        node: None,
                        begin: at,
                        fold,
                        limit,
                        lifted,
                        masking,
                        bounds: NOWHERE,
                        mask: None,
                        reads_own: false,
                        reads_under: None,
                        sees_under: None,
                        heavy: false,
                        shows: limit,
                    };
                    masking = false;
                    let no_room = targets.len() >= MOST_DEEP || folded.get(at) == Some(&true);
                    let blend = DrawList::blend_of(item);
                    let bare =
                        own_alpha >= 0.999 && filter.is_none() && mask.is_none() && blend == 0 && !DrawList::is_isolated(item);
                    if bare || no_room {
                        if !bare {
                            fold.alpha = alpha;
                            // Its matrix first, then those of the layers around it.
                            if let Some(m) = filter.and_then(|f| f.color_matrix()) {
                                fold.matrix = Some(fold.matrix.map_or(m, |outer| m.then(&outer)));
                            }
                            // What a mask shows is drawn without it.
                            if let Some(mask) = mask {
                                i = mask + 1;
                            }
                        }
                        open.push(layer);
                        continue;
                    }
                    let (steps, mut matrix) = filter.map_or((Vec::new(), None), |f| steps_of(f, &m, self.scale));
                    // (Those of folded layers around it, after its own.)
                    if let Some(outer) = &fold.matrix {
                        matrix = Some(matrix.map_or(*outer, |own| ColorMatrix(own).then(outer)).0);
                    }
                    // A filtered layer's picture is cut by the clip it was opened in, and what it holds in that clip drawn
                    // whole: what is past it still blurs into it. (Not that clip again when the layer around it did so.)
                    let mut round = None;
                    if !steps.is_empty() {
                        if item.clip >= 0 && item.clip != lifted {
                            let scissor = self.scissor(item.clip).unwrap_or(limit);
                            layer.shows = meet(&limit, &scissor).unwrap_or(NOWHERE);
                            round = self.round(item.clip);
                        }
                        if is_empty(&layer.shows) {
                            (i, masking) = (end + 1, layer.masking);
                            continue;
                        }
                        lifted = if item.clip >= 0 { item.clip } else { lifted };
                    }
                    let needs = needs(&steps, layer.shows);
                    // (A backdrop reads all that is under its box, whatever of it the layer needs.)
                    let reads = pairs.behind.get(at) == Some(&true);
                    limit = if reads { join(&needs[0], &self.surface) } else { needs[0] };
                    layer.node = Some(self.nodes.len());
                    let group = Group {
                        lay: Lay { alpha, blend, matrix, round },
                        content: None,
                        steps,
                        needs,
                        source: NOWHERE,
                        whole: false,
                        heavy: false,
                        pixels: 0,
                        work: 0,
                    };
                    self.nodes.push(Node {
                        what: What::Group(Box::new(group)),
                        area: NOWHERE,
                        key: 0,
                        end: 0,
                        reads: None,
                        item: at,
                    });
                    fold = AS_IT_IS;
                    masking = mask.is_some();
                    targets.push(open.len());
                    open.push(layer);
                }
                ItemKind::LayerMask => {
                    let Some(layer) = pairs.mask(at).and_then(|begin| open.last_mut().filter(|o| o.begin == begin)) else {
                        continue;
                    };
                    layer.mask = Some(std::mem::replace(&mut layer.bounds, NOWHERE));
                    masking = false;
                    let next = self.nodes.len();
                    if let Some(What::Group(g)) = layer.node.and_then(|n| self.nodes.get_mut(n)).map(|n| &mut n.what) {
                        g.content = Some(next);
                    }
                }
                ItemKind::LayerEnd => {
                    if pairs.end(at).is_none() {
                        continue;
                    }
                    let Some(layer) = open.pop() else { continue };
                    (fold, limit, lifted, masking) = (layer.fold, layer.limit, layer.lifted, layer.masking);
                    if layer.node.is_some() {
                        targets.pop();
                        self.close(layer, targets.last().and_then(|&t| open.get_mut(t)));
                    }
                }
                ItemKind::Backdrop => {
                    if folded.get(at) == Some(&true) {
                        continue;
                    }
                    let first = targets.last().and_then(|&t| open.get(t)).is_some_and(|o| o.begin + 1 == at);
                    let clip = if item.clip == lifted { -1 } else { item.clip };
                    let Some(node) = self.behind(item, clip, limit, fold.alpha, first, at) else { continue };
                    if let Some(target) = targets.last().and_then(|&t| open.get_mut(t)) {
                        target.bounds = join(&target.bounds, &node.area);
                        target.heavy |= node.reads.is_some_and(|r| pixels_in(&r) > HEAVY);
                        match (first, node.reads) {
                            (true, Some(reads)) => target.reads_under = Some(reads),
                            (true, None) => target.sees_under = Some(node.area),
                            (false, Some(_)) => target.reads_own = true,
                            _ => {}
                        }
                    }
                    self.nodes.push(node);
                }
                _ => {
                    let clip = if item.clip == lifted { -1 } else { item.clip };
                    // A mask's text is drawn as black text is; a folded filter's by the colour it had before.
                    let table = if masking { 0xFF } else { item.rgba };
                    let mut item = *item;
                    if let Some(m) = fold.matrix.filter(|_| item.kind != ItemKind::Image) {
                        item.rgba = m.apply(item.rgba);
                    }
                    item.rgba = faded(item.rgba, fold.alpha);
                    let Some((quad, area, key)) = self.quad(&item, clip, limit, table) else { continue };
                    if let Some(target) = targets.last().and_then(|&t| open.get_mut(t)) {
                        target.bounds = join(&target.bounds, &area);
                    }
                    let end = self.nodes.len() + 1;
                    self.nodes.push(Node { what: What::Quad(quad), area, key, end, reads: None, item: at });
                }
            }
        }
        // Layers never closed end with the list.
        while let Some(layer) = open.pop() {
            if layer.node.is_some() {
                targets.pop();
                self.close(layer, targets.last().and_then(|&t| open.get_mut(t)));
            }
        }
    }

    /// A layer with a target, all it holds planned: its place and its key; gone when nothing of it shows.
    fn close(&mut self, layer: Open, around: Option<&mut Open>) {
        let Some(at) = layer.node else { return };
        let end = self.nodes.len();
        // (A mask's picture is only where it and what it shows meet.)
        let source = match layer.mask {
            Some(mask) => meet(&mask, &layer.bounds).unwrap_or(NOWHERE),
            None => layer.bounds,
        };
        let (head, inside) = self.nodes.split_at_mut((at + 1).min(end));
        let Some(node) = head.last_mut() else { return };
        let What::Group(group) = &mut node.what else { return };
        let (shown, most, work) = extent(&group.steps, &group.needs, source);
        let Some(area) = meet(&shown, &layer.shows) else {
            self.nodes.truncate(at);
            return;
        };
        let whole = !group.steps.is_empty() || layer.reads_own || layer.reads_under.is_some();
        // (Drawn whole, it sees more of what is under it than the pixels it is laid on.)
        let reads = [layer.reads_under, layer.sees_under.filter(|_| whole)].into_iter().flatten().reduce(|a, b| join(&a, &b));
        (node.area, node.end, node.reads) = (area, end, reads);
        let size = pixels_in(&source).max(most);
        let high = 1 + (i64::from(area[3]) - i64::from(area[1])) as u64 / HIGH;
        let heavy = layer.heavy || whole && size.saturating_mul(high) > HEAVY;
        // A layer that only fades one thing: that thing, faded.
        let lone = inside.len() == 1
            && layer.mask.is_none()
            && group.steps.is_empty()
            && group.lay.blend == 0
            && group.lay.matrix.is_none();
        if lone && matches!(inside[0].what, What::Quad(_)) {
            let alpha = group.lay.alpha;
            if let Some(mut child) = self.nodes.pop() {
                if let What::Quad(q) = &mut child.what {
                    q.ink = Ink::new(faded(q.ink.rgba, alpha));
                }
                let mut key = Key::new();
                key.eat_plain(&[child.key, u64::from(alpha.to_bits())]);
                (child.key, child.end) = (key.done(), at + 1);
                self.nodes.pop();
                if matches!(&child.what, What::Quad(q) if q.ink.alpha > 0.0) {
                    self.nodes.push(child);
                } else {
                    return;
                }
            }
        } else {
            group.source = source;
            group.whole = whole;
            group.heavy = heavy;
            let own = pixels_in(&source) * if layer.mask.is_some() { 2 } else { 1 };
            group.pixels = own + if group.steps.is_empty() { 0 } else { most * 3 };
            group.work = work;
            let mut key = Key::new();
            key.eat_plain(&[group.lay.alpha.to_bits(), u32::from(group.lay.blend), u32::from(layer.mask.is_some())]);
            eat_lay(&mut key, &group.lay);
            if group.whole {
                // One thing with all it holds.
                numbers(&group.steps, |bytes| key.eat(bytes));
                key.eat_plain(&group.source);
                key.eat_plain(&group.needs[group.needs.len() - 1]);
                key.eat_plain(&[group.content.map_or(0, |c| c - at) as u64, inside.len() as u64]);
                let mut k = 0;
                while let Some(node) = inside.get(k) {
                    let content = if let What::Group(g) = &node.what { g.content } else { None };
                    key.eat_plain(&[node.key, (node.end - at) as u64, content.map_or(0, |c| c - at) as u64]);
                    key.eat_plain(&node.area);
                    k = if node.single() { (node.end - at - 1).max(k + 1) } else { k + 1 };
                }
            }
            node.key = key.done();
        }
        if let Some(around) = around {
            around.bounds = join(&around.bounds, &area);
            around.reads_own |= reads.is_some();
            around.heavy |= heavy;
        }
    }

    /// The marks of the list as planned (damage.rs): one for each thing drawn; for a layer drawn whole one for it and all it
    /// holds; for another, one for what it does over its area, then those of what it holds. Each says how deep it is: the
    /// marks over a pixel, in their order, are then all that its colour is made of.
    pub fn marks(&self) -> Vec<Mark> {
        let mut marks = Vec::with_capacity(self.nodes.len());
        // The layers gone into: their ends, where their content begins, their areas.
        let mut inside: Vec<(usize, Option<usize>, Area)> = Vec::new();
        let mut i = 0;
        while let Some(node) = self.nodes.get(i) {
            while inside.last().is_some_and(|l| l.0 <= i) {
                inside.pop();
            }
            let depth = inside.len() as u64;
            let mark = |key: u64, area: Area| {
                let mut k = Key::new();
                k.eat_plain(&[key, depth]);
                Mark { key: k.done(), area }
            };
            if let Some((_, _, area)) = inside.last().filter(|l| l.1 == Some(i)) {
                marks.push(mark(0, *area));
            }
            marks.push(mark(node.key, node.area));
            i = match &node.what {
                What::Group(g) if !g.whole => {
                    inside.push((node.end, g.content, node.area));
                    i + 1
                }
                _ => node.end.max(i + 1),
            };
        }
        marks
    }

    fn matrix(&self, index: u32) -> Option<[f32; 6]> {
        (index as usize).checked_sub(1).and_then(|at| self.list.matrices.get(at)).copied()
    }

    /// A clip's pixels, as the renderer's scissor; none for a clip the list does not have.
    fn scissor(&self, clip: i32) -> Option<Area> {
        let c = self.list.clips.get(usize::try_from(clip).ok()?)?;
        let s = self.scale;
        let (left, top) = (f64::from((c.x * s).floor()), f64::from((c.y * s).floor()));
        let (width, height) = (f64::from((c.w * s).ceil()), f64::from((c.h * s).ceil()));
        if [left, top, width, height].iter().any(|v| v.is_nan()) {
            return Some(NOWHERE);
        }
        // (Endless on an axis, from -1e9 to 1e9, it is cut to what a surface may be only once added up.)
        let bound = |v: f64| v.clamp(-1e30, 1e30);
        Some([whole(left), whole(top), whole(bound(left) + bound(width)), whole(bound(top) + bound(height))])
    }

    fn round(&self, clip: i32) -> Option<Round> {
        let round = self.list.clip_rounds.get(usize::try_from(clip).ok()?)?;
        if !round.is_round() {
            return None;
        }
        let (r, s) = (round.rect, self.scale);
        let half = (r.w * 0.5 * s, r.h * 0.5 * s);
        let middle = (r.x * s + half.0, r.y * s + half.1);
        let finite = [half.0, half.1, middle.0, middle.1].iter().all(|v| v.is_finite());
        finite.then(|| Round { middle, half, radii: round.radii.map(|v| length(v * s)) })
    }

    /// What an item paints (its colour, its clip and its table as given), where, and its key; none when it paints nothing.
    fn quad(&self, item: &Item, clip: i32, limit: Area, table: u32) -> Option<(Quad<'a>, Area, u64)> {
        let s = self.scale;
        if item.rgba & 0xFF == 0 {
            return None;
        }
        let r = item.rect;
        let mut rect = [r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s];
        if !(rect.iter().all(|v| v.is_finite()) && rect[0] < rect[2] && rect[1] < rect[3]) {
            return None;
        }
        let matrix = self.matrix(item.matrix);
        let tilt = matrix.and_then(|_| self.list.tilt(item.matrix));
        let mut drawn = rect;
        let mut shape = None;
        let mut what = match item.kind {
            ItemKind::Rect => {
                if matrix.is_none() && item.radius <= 0.0 && item.bottom_radius <= 0.0 {
                    // (Its edges far off the picture, brought nearer: single precision loses pixels there.)
                    rect = rect.map(|v| v.clamp(-1e6, 1e6));
                    drawn = rect;
                }
                Kind::Rect { top: length(item.radius * s), bottom: length(item.bottom_radius * s) }
            }
            ItemKind::Ring => Kind::Ring { radius: length(item.radius * s), thickness: length(item.thickness * s).max(1.0) },
            ItemKind::Shape => {
                let data = (item.texture as usize).checked_sub(1).and_then(|i| self.list.shapes.get(i))?;
                shape = Some(data);
                if !data.part.is_empty() && matrix.is_none() {
                    let p = &data.part;
                    drawn = [p.x.max(r.x) * s, p.y.max(r.y) * s, p.right().min(r.right()) * s, p.bottom().min(r.bottom()) * s];
                }
                Kind::Shape(Box::new(self.form(item, data, &rect)?))
            }
            ItemKind::Image | ItemKind::Glyph => {
                let texels = self.textures.texels(item.texture)?;
                let uv = [item.uv.x, item.uv.y, item.uv.w, item.uv.h];
                if !uv.iter().all(|v| v.is_finite()) {
                    return None;
                }
                if item.kind == ItemKind::Glyph {
                    Kind::Glyph { texels, uv, table }
                } else if texels.kind == TexelKind::Rgba {
                    Kind::Image { texels, uv, feather: None }
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let sized = matches!(what, Kind::Rect { .. } | Kind::Ring { .. } | Kind::Shape(_));
        let place = match matrix {
            None => Place::Flat,
            Some(m) => {
                if sized {
                    // Its edges cross pixels it does not reach itself.
                    let more = 1.5 * s;
                    drawn = [rect[0] - more, rect[1] - more, rect[2] + more, rect[3] + more];
                }
                if let Kind::Image { feather, .. } = &mut what {
                    let stretch = sane((m[0] * m[3] - m[1] * m[2]).abs().sqrt());
                    let half = if stretch > 0.0 { 0.5 / stretch } else { 0.5 };
                    let (x, y) = (half.min((rect[2] - rect[0]) / 4.0), half.min((rect[3] - rect[1]) / 4.0));
                    drawn = [rect[0] - x, rect[1] - y, rect[2] + x, rect[3] + y];
                    *feather = Some((x, y));
                }
                self.place(&m, tilt.is_some(), item.matrix, &mut rect, &mut drawn, sized)?
            }
        };
        let area = match &place {
            Place::Flat => {
                if matrix.is_some() && !sized {
                    // (Moved by whole pixels: as without a matrix.)
                    drawn = rect;
                }
                drawn.map(|v| whole(f64::from((v - 0.5).ceil())))
            }
            Place::Turned { .. } => {
                let m = matrix?.map(f64::from);
                let s = f64::from(s);
                let [l, t, r, b] = drawn.map(f64::from);
                let corners = [(l, t), (r, t), (l, b), (r, b)]
                    .map(|(x, y)| (m[0] * x + m[2] * y + m[4] * s, m[1] * x + m[3] * y + m[5] * s));
                let least = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MAX, f64::min).floor();
                let most = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MIN, f64::max).ceil();
                [whole(least(|c| c.0)), whole(least(|c| c.1)), whole(most(|c| c.0)), whole(most(|c| c.1))]
            }
            Place::Tilted(_) => {
                let [l, t, r, b] = drawn.map(|v| v / s);
                let b = self.list.drawn_bounds(item.matrix, Rect::new(l, t, r - l, b - t));
                let edge = |v: f32| f64::from(v) * f64::from(s);
                [
                    whole(edge(b.x).floor()),
                    whole(edge(b.y).floor()),
                    whole(edge(b.right()).ceil()),
                    whole(edge(b.bottom()).ceil()),
                ]
            }
        };
        let mut area = meet(&area, &limit)?;
        let mut round = None;
        if clip >= 0 {
            area = meet(&area, &self.scissor(clip)?)?;
            // (What a matrix turns or scales is masked by the list instead.)
            if matrix.is_none() || self.list.translation(item.matrix).is_some() {
                round = self.round(clip);
            }
        }
        let mut key = Key::new();
        key.eat_plain(&Item { clip: -1, matrix: 0, texture: if shape.is_some() { 0 } else { item.texture }, ..*item });
        key.eat(&table.to_le_bytes());
        if let Some(r) = &round {
            key.eat_plain(&[r.middle.0, r.middle.1, r.half.0, r.half.1]);
            key.eat_plain(&r.radii);
        }
        if let Some(m) = &matrix {
            key.eat_plain(m);
        }
        if let Some(map) = tilt {
            key.eat_plain(map);
        }
        if let Some(shape) = shape {
            key.eat_plain(shape);
        }
        Some((Quad { ink: Ink::new(item.rgba), rect, drawn, what, place, round }, area, key.done()))
    }

    /// How a matrix places a quad. One that moves it only by whole pixels (or a shape, whose edges are worked out, by any
    /// amount) moves its rectangle instead. None for one that shows nothing.
    fn place(
        &self,
        m: &[f32; 6],
        tilted: bool,
        index: u32,
        rect: &mut [f32; 4],
        drawn: &mut [f32; 4],
        sized: bool,
    ) -> Option<Place> {
        let s = self.scale;
        if tilted {
            let [x, y, w] = *self.list.tilt(index)?;
            let s = f64::from(s);
            // (From device pixels to device pixels.)
            let back = undone(&[[x[0], x[1], x[2] * s], [y[0], y[1], y[2] * s], [w[0] / s, w[1] / s, w[2]]])?;
            return Some(Place::Tilted(Box::new(back)));
        }
        if !m.iter().all(|v| v.is_finite()) {
            return None;
        }
        let at = (m[4] * s, m[5] * s);
        if (m[0], m[1], m[2], m[3]) == (1.0, 0.0, 0.0, 1.0) {
            let move_by = |r: &[f32; 4]| [r[0] + at.0, r[1] + at.1, r[2] + at.0, r[3] + at.1];
            let there = move_by(rect);
            if sized || there.iter().all(|v| (v - v.round()).abs() < 1.0 / 256.0) {
                (*rect, *drawn) = (there, move_by(drawn));
                return rect.iter().chain(drawn.iter()).all(|v| v.is_finite()).then_some(Place::Flat);
            }
        }
        let det = f64::from(m[0]) * f64::from(m[3]) - f64::from(m[1]) * f64::from(m[2]);
        if det.abs() < 1e-12 {
            return None;
        }
        let inverse =
            [f64::from(m[3]) / det, -f64::from(m[1]) / det, -f64::from(m[2]) / det, f64::from(m[0]) / det].map(|v| v as f32);
        // (The shader's: how its x changes from a pixel to the next, across and down.)
        let across = inverse[0].hypot(inverse[2]).max(1e-6);
        let finite = inverse.iter().all(|v| v.is_finite()) && across.is_finite() && at.0.is_finite() && at.1.is_finite();
        finite.then_some(Place::Turned { inverse, at, across })
    }

    fn form(&self, item: &Item, data: &lilyframe_host::draw::Shape, rect: &[f32; 4]) -> Option<Form<'a>> {
        let s = self.scale;
        let lengths = |a: &[f32; 4]| a.map(|v| length(v * s));
        let (rx, ry) = (lengths(&data.rx), lengths(&data.ry));
        let middle = ((rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5);
        let h = ((rect[2] - rect[0]) * 0.5, (rect[3] - rect[1]) * 0.5);
        let mut form = Form { rx, ry, ring: None, cut: None, image: None };
        if data.is_cut() {
            let cut = data.cut.map(|v| v * s);
            if cut[2] > 0.0 && cut[3] > 0.0 && cut.iter().all(|v| v.is_finite()) {
                form.cut = Some(((cut[0] - middle.0, cut[1] - middle.1), (cut[2], cut[3])));
            }
            if data.image != 0 {
                let texels: Texels<'a> = self.textures.texels(data.image).filter(|t| t.kind == TexelKind::Rgba)?;
                let (r, uv) = (&data.image_rect, &data.image_uv);
                let (u, v) = (uv.w / (r.w * s), uv.h / (r.h * s));
                let map = [u, v, uv.x + (middle.0 - r.x * s) * u, uv.y + (middle.1 - r.y * s) * v];
                if r.is_empty() || !map.iter().all(|v| v.is_finite()) {
                    return None;
                }
                form.image = Some((texels, map));
            }
            return Some(form);
        }
        let widths = lengths(&data.widths);
        if widths.iter().any(|&w| w > 0.0) {
            let [top, right, bottom, left] = widths;
            let packed = sane(item.thickness + 0.5).clamp(0.0, 4095.0) as u32;
            let styles = (packed >> 4) & 255;
            let line = (styles != 0).then(|| CentreLine::new((h.0 * 2.0, h.1 * 2.0), &widths, &rx, &ry, &lengths(&data.arcs)));
            form.ring = Some(RingForm {
                widths,
                half: (h.0 - (left + right) * 0.5, h.1 - (top + bottom) * 0.5),
                middle: ((left - right) * 0.5, (top - bottom) * 0.5),
                rx: [rx[0] - left, rx[1] - right, rx[2] - right, rx[3] - left].map(|v| v.max(0.0)),
                ry: [ry[0] - top, ry[1] - top, ry[2] - bottom, ry[3] - bottom].map(|v| v.max(0.0)),
                sides: packed & 15,
                styles,
                line,
            });
        }
        Some(form)
    }

    fn behind(&self, item: &Item, clip: i32, limit: Area, faded: f32, first: bool, at: usize) -> Option<Node<'a>> {
        let alpha = sane(item.thickness).clamp(0.0, 1.0) * faded;
        let filter = (item.texture as usize).checked_sub(1).and_then(|f| self.list.filters.get(f))?;
        if alpha <= 1.0 / 510.0 {
            return None;
        }
        let r = item.rect;
        // Its shape, white: corners of its own, or round ones no larger than half its shorter side.
        let own = if item.uv.x >= 1.0 { self.list.shapes.get(item.uv.x as usize - 1) } else { None };
        let white = Item { rgba: 0xFFFF_FFFF, uv: Rect::default(), thickness: 0.0, ..*item };
        let most = r.w.min(r.h) / 2.0;
        let cut = match own {
            Some(shape) if !shape.is_cut() => Item { kind: ItemKind::Shape, texture: item.uv.x as u32, ..white },
            _ => {
                let (radius, bottom_radius) = (item.radius.min(most), item.bottom_radius.min(most));
                Item { kind: ItemKind::Rect, texture: 0, radius, bottom_radius, ..white }
            }
        };
        let (cut, _, cut_key) = self.quad(&cut, -1, self.surface, 0)?;
        // Its box on whole pixels, within the picture.
        let s = self.scale;
        let b = self.list.drawn_bounds(item.matrix, r);
        let edge = |v: f32| f64::from(v * s);
        let near =
            [whole(edge(b.x).floor()), whole(edge(b.y).floor()), whole(edge(b.right()).ceil()), whole(edge(b.bottom()).ceil())];
        let near = meet(&near, &self.surface)?;
        let mut area = meet(&near, &limit)?;
        let mut round = None;
        if clip >= 0 {
            area = meet(&area, &self.scissor(clip)?)?;
            round = self.round(clip);
        }
        let m = self.matrix(item.matrix).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let (steps, matrix) = steps_of(filter, &m, s);
        let reads = (!steps.is_empty()).then_some(near);
        let lay = Lay { alpha, blend: 0, matrix, round };
        let mut key = Key::new();
        key.eat_plain(&[cut_key, u64::from(first), u64::from(alpha.to_bits())]);
        eat_lay(&mut key, &lay);
        numbers(&steps, |bytes| key.eat(bytes));
        key.eat_plain(&near);
        let what = What::Behind(Box::new(Behind { lay, steps, at: near, cut, under: first }));
        Some(Node { what, area, key: key.done(), end: self.nodes.len() + 1, reads, item: at })
    }
}

impl Node<'_> {
    /// Drawn whole, with all it holds: one mark says it.
    fn single(&self) -> bool {
        !matches!(&self.what, What::Group(g) if !g.whole)
    }
}

/// A length that can be reckoned with.
fn length(v: f32) -> f32 {
    sane(v).clamp(0.0, 1e6)
}

fn eat_lay(key: &mut Key, lay: &Lay) {
    if let Some(m) = &lay.matrix {
        key.eat_plain(m);
    }
    if let Some(r) = &lay.round {
        key.eat_plain(&[r.middle.0, r.middle.1, r.half.0, r.half.1]);
        key.eat_plain(&r.radii);
    }
}

/// A colour with its alpha multiplied, as the renderer folds a layer's into what it holds.
fn faded(rgba: u32, alpha: f32) -> u32 {
    if alpha >= 1.0 {
        rgba
    } else {
        (rgba & 0xFFFF_FF00) | ((rgba & 0xFF) as f32 * alpha).round_ties_even().clamp(0.0, 255.0) as u32
    }
}
