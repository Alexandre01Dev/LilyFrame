//! What a host's renderer draws: quads in order (rounded rectangles, rounded rings, glyphs, images), each under a
//! resolved rectangular clip. The shape of FrogUI's DrawList, so that one renderer serves both hosts; FrogLight turns
//! it into the engine's `ui` shader vertices.

/// A rectangle in logical pixels, top-left origin.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        !(self.w > 0.0 && self.h > 0.0)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.w > 0.0 && self.h > 0.0 && x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

/// A layer's colour matrix (CSS's filter functions) and filter (its steps: matrices, blurs, drop shadows), as the
/// compiler builds them.
pub use lilyframe_compiler::filter::{ColorMatrix, FilterOp, FilterOpKind, NodeFilter};

/// The kinds the renderer knows (the `ui` shader's modes 2, 3, 0 and 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ItemKind {
    /// A rounded rectangle (`radius` at the top, `bottom_radius` at the bottom).
    Rect = 0,
    /// A rounded ring `thickness` wide inside `rect`.
    Ring = 1,
    /// An RGBA texture tinted by `rgba`.
    Image = 2,
    /// A glyph: the texture's red channel is its coverage.
    Glyph = 3,
    /// A layer opens (`DrawList::push_layer`): what follows, to its end, is one picture drawn at its alpha (in
    /// `thickness`), through its colour matrix when `texture` is not 0 (`DrawList::filters`[texture - 1]). Not a quad.
    LayerBegin = 4,
    /// The layer opened last closes (`DrawList::pop_layer`). Not a quad.
    LayerEnd = 5,
    /// Inside a layer opened with `DrawList::push_mask_layer` (`begin_masked_content`): what was drawn in it before is
    /// the mask (glyphs as coverage, a picture's alpha), what follows to its end is shown only through it. Not a quad.
    LayerMask = 6,
    /// CSS backdrop-filter (`DrawList::add_backdrop`): what was drawn before under `rect`, through its filter
    /// (`DrawList::filters`[texture - 1]), drawn back within `rect` (its corners rounded: `radius` at the top,
    /// `bottom_radius` at the bottom) at its alpha (in `thickness`). Not a quad.
    Backdrop = 7,
    /// A rectangle whose four corners are ellipses of their own, filled, or the ring of a border whose four sides have
    /// widths of their own (UI shader mode 11): its radii and widths in `DrawList::shapes`[texture - 1]; `thickness`
    /// the sides it draws when not 0 (bits 0 to 3: 1 top, 2 right, 4 bottom, 8 left: one colour of a border of several),
    /// and from bit 4 each side's line, two bits a side from the top (0 solid, 1 dashed, 2 dotted). Only in a list whose
    /// renderer draws them (`DrawList::round_shapes`).
    Shape = 8,
}

/// A shape's corners and sides (`ItemKind::Shape`): each corner's horizontal and vertical radius (top-left, top-right,
/// bottom-right, bottom-left) and each side's width (top, right, bottom, left; all zero: filled).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct Shape {
    pub rx: Corners,
    pub ry: Corners,
    pub widths: [f32; 4],
    /// A dashed or dotted border's corners' lengths along its centre line, as Skia measures them
    /// (`rounded::centre_line_corners`): where its pattern falls. Zero otherwise.
    pub arcs: [f32; 4],
    /// An ellipse a fill leaves out (UI shader mode 12, `DrawList::cut_shape`): its centre and radii, `[x, y, rx, ry]` in
    /// the list's space, as a translucent box's shadow leaves the box's curve out of that box's corner's square. All zero:
    /// none.
    pub cut: [f32; 4],
    /// A texture a cut fill shows through it (its texels times the item's colour), 0 for none: `image_rect` (the list's
    /// space) lies at `image_uv` in it (a slice of a shadow's texture).
    pub image: u32,
    pub image_rect: Rect,
    pub image_uv: Rect,
    /// The part of the shape drawn (empty: all of it), in the list's space: a shadow's rounded shape drawn only in a
    /// box's corner's square.
    pub part: Rect,
}

/// Beside a shape's sides (`Item::thickness`): the pixels its edges cover in part are drawn, past its box too. (A box's own
/// edges are on whole pixels, as browsers have them.)
pub const BETWEEN_PIXELS: u32 = 1 << 12;

impl Shape {
    /// A fill with an ellipse left out or a texture (mode 12), not mode 11's rectangle or ring.
    pub fn is_cut(&self) -> bool {
        self.image != 0 || self.cut != [0.0; 4]
    }
}

impl ItemKind {
    /// A layer's mark rather than a quad.
    pub fn is_layer_mark(self) -> bool {
        matches!(self, ItemKind::LayerBegin | ItemKind::LayerEnd | ItemKind::LayerMask)
    }
}

/// How a layer's picture blends with what is under it (CSS mix-blend-mode), as the bundle's BLEND byte and UI shader
/// mode 10 number them: 0 normal, 1 multiply … 15 luminosity. A LayerBegin carries it in `uv.x` (FrogUI's UIBlendMode).
pub type BlendMode = u8;

/// An image's `thickness`, which it has no other use for, when its texture is premultiplied (`DrawList::picture`).
pub const PREMULTIPLIED: f32 = -1.0;

impl Item {
    /// Whether it is an image of a premultiplied texture.
    pub fn is_picture(&self) -> bool {
        self.kind == ItemKind::Image && self.thickness == PREMULTIPLIED && self.matrix == 0
    }
}

/// One quad (64 bytes, the C ABI's `lfh_draw_item`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Item {
    pub kind: ItemKind,
    /// Straight 0xRRGGBBAA.
    pub rgba: u32,
    pub rect: Rect,
    pub uv: Rect,
    pub radius: f32,
    pub bottom_radius: f32,
    pub thickness: f32,
    pub texture: u32,
    /// Index into the list's clips, -1 for none.
    pub clip: i32,
    /// 1 + the index of the matrix it is drawn through in the list's `matrices` (a 2D affine map pushed with
    /// `push_matrix`): its rectangle and the rest are in the space before it. 0 for none.
    pub matrix: u32,
}

/// A clip's rounded corners, where the renderer cuts them itself (`DrawList::round_clips`): the rectangle they round,
/// on screen, and their radii, circular (top-left, top-right, bottom-right, bottom-left), fitted to its sides. Radii of
/// zero: none, a clip the scissor alone makes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct ClipRound {
    pub rect: Rect,
    pub radii: Corners,
}

impl ClipRound {
    /// Whether it rounds anything.
    pub fn is_round(&self) -> bool {
        self.radii.iter().any(|&r| r > 0.0)
    }

    /// Whether `b`, cut to its rectangle, lies wholly inside its curves, a device pixel clear of them (`Rounded::holds`):
    /// it cuts nothing of `b`.
    pub fn holds(&self, b: &Rect, scale: f32) -> bool {
        inside_curves(self.rect, self.radii, self.radii, scale, b)
    }
}

/// The most items a frame draws, whatever its page asks: 128 MB of them. (A window of 3840 by 2160 full of a text of 12 px
/// has 80,000.) Past them, the rest of the page is not drawn, and its console says so once (`DrawList::item_budget`).
pub const MOST_ITEMS: u32 = 2_000_000;

/// The draw list of one frame.
#[derive(Debug, Default, Clone)]
pub struct DrawList {
    pub items: Vec<Item>,
    pub clips: Vec<Rect>,
    /// Each clip's rounded corners (by the same index as `clips`), where the renderer cuts them (`round_clips`): those of
    /// the rounded clip it is, or of the one it was pushed in. None (all zero) elsewhere.
    pub clip_rounds: Vec<ClipRound>,
    stack: Vec<i32>,
    current: i32,
    /// While a picture is held to be scrolled (`held`): each clip as it was pushed (by the same index as `clips`, which
    /// are cut by those around them), and the clip it was pushed in.
    pub(crate) raw_clips: Option<Vec<(Rect, i32)>>,
    /// Matrices pushed with `push_matrix`, each composed with those around it: `[m11, m12, m21, m22, m31, m32]`, a point
    /// p drawn at p·m (x' = m11 x + m21 y + m31, y' = m12 x + m22 y + m32). What `Item::matrix` indexes.
    pub matrices: Vec<[f32; 6]>,
    /// The matrices that are a plane seen in depth (`push_plane`), by what an item names them (1 + their index), in that
    /// order: their map whole. What `matrices` holds of them is the flat map nearest to it about their middle.
    pub tilts: Vec<(u32, Tilt)>,
    matrix_stack: Vec<i32>,
    current_matrix: i32,
    /// Layers open, and whether one was pushed since the list was cleared.
    layers: u32,
    pub has_layers: bool,
    /// The filters of the layers pushed with one (`push_layer_filtered`): a LayerBegin's `texture` - 1 indexes them (0:
    /// none), as FrogUI's DrawList.LayerFilters.
    pub filters: Vec<NodeFilter>,
    /// Whether each open layer was pushed with a filter (an empty one included), and how many of them are open.
    layer_filtered: Vec<bool>,
    filtered_layers: u32,
    /// Whether the list holds a backdrop (`add_backdrop`) or a layer pushed with a blend mode (`push_blend_layer`): the
    /// renderer then draws the page into a target of its own, to read what is under them.
    pub has_backdrops: bool,
    pub has_blends: bool,
    /// The items the frame may still draw (`MOST_ITEMS` when cleared): at none, `push` draws nothing more. An iframe's page
    /// is lent half of what is left, as `dash_budget`.
    pub item_budget: u32,
    /// What of the space drawn in now can show: the window and its margin, above and below it too for a page held to be
    /// scrolled. A long run of like items (a gradient's bands, a line's dashes, a wide border's columns) is drawn where it
    /// is in it. None where that is not known (inside a transformation): such a run is then drawn coarser past a length.
    pub seen: Option<Rect>,
    /// The dashes and dots the frame may still draw (`paint::DASHES_PER_FRAME` when cleared).
    pub dash_budget: u32,
    /// The chords the frame may still measure for dashed and dotted shapes' corners (`rounded::CORNER_WORK_PER_FRAME`
    /// when cleared; `rounded::centre_line_corners`).
    pub corner_budget: u32,
    /// The rounded clips in force (`push_rounded_clip`), outermost first.
    rounded: Vec<Rounded>,
    /// The plain clips of these (`push_clip` in a space that `slants`), by how many clips were in force with each.
    slanted: Vec<u32>,
    /// The layers open, innermost last: a rounded clip's mask (the clip's number; two layers) or another (None).
    open: Vec<Option<u64>>,
    /// The next rounded clip's number.
    next_rounded: u64,
    /// How many rounded clips' masks are open (some of them perhaps of clips popped already, closed at the next item).
    masks_open: usize,
    /// Drawing a rounded clip's own mask or layers (not what it clips).
    masking: bool,
    /// The layer about to be pushed reads what is under it (a blend): drawn outside the rounded clips' masks.
    unmasked: bool,
    /// The masks the frame may still open, its rounded clips' and others' (`take_mask`): `MAX_ROUNDED_MASKS` when cleared.
    /// An iframe's page drawn into the list is lent half of what is left (`frames`), as `dash_budget`.
    pub mask_budget: u32,
    /// The small masks the frame may still open (`MAX_SMALL_ROUNDED_MASKS` when cleared; a rounded clip's own budget).
    pub small_mask_budget: u32,
    /// The kernel taps box-shadow textures may still cost this frame (`shadow::BLUR_WORK_PER_FRAME` when cleared).
    pub blur_budget: u64,
    /// The shadows' stand-ins this frame may still make (`shadow::STAND_INS_PER_FRAME` when cleared).
    pub stand_ins: u32,
    /// What `ItemKind::Shape` items draw, by their `texture` - 1.
    pub shapes: Vec<Shape>,
    /// Whether the renderer draws `ItemKind::Shape` (the engine's UI shader mode 11): rounded rectangles and rings are
    /// then one item each, whatever their corners; without it, decomposed as before. Kept when the list is cleared (the
    /// view sets it from its host each frame).
    pub round_shapes: bool,
    /// Whether the renderer draws cut shapes too (`Shape::is_cut`, the engine's UI shader mode 12): a translucent box's
    /// shadow is then left out of the box's curve with no mask. Kept when the list is cleared, as `round_shapes`.
    pub cut_shapes: bool,
    /// Whether it draws the cut slices of a shadow's texture turned by a matrix too, edge to edge as its other slices. Kept when the
    /// list is cleared, as `round_shapes`.
    pub turned_cuts: bool,
    /// Whether the renderer draws a shape whose edges fall between two pixels as it is (`oval`), and not to whole ones. Kept
    /// when the list is cleared, as `round_shapes`.
    pub fine_shapes: bool,
    /// Whether the renderer cuts a clip's rounded corners off every run drawn through it (`clip_rounds`; the engine's
    /// engine_ui_shader_rounded_clip): `overflow: hidden` on a box with rounded corners then needs no mask layer, whatever
    /// it holds, and a rounded clip inside another costs nothing when one of the two holds the other. What a matrix only
    /// moves (`translation_of`) is cut too: the renderer takes the clip back into the run's own space by that translation
    /// (VS Code's editor, `translate3d(0, 0, 0)` under a rounded editor group: two layers of the editor's size a frame,
    /// 27 MB of targets, at each blink of the caret). What a matrix turns, scales or flips still goes through a mask (the
    /// renderer cuts in the run's own space, and a matrix's run is placed through its projection). Kept when the list is
    /// cleared, as `round_shapes`.
    pub round_clips: bool,
    /// Device pixels a pixel of the list's (the view's frame gives it; 1 otherwise): a dashed or dotted shape's centre
    /// line is found on whole device pixels (`rounded::centre_line_corners`). Kept when the list is cleared.
    pub pixel_scale: f32,
    /// Paint attribution, for the inspector's `paint.at` (docs/inspector.md): from each mark's item on, until the next
    /// mark, the items were drawn for that node of that view. Recorded only while `track_owners` is set.
    pub owner_marks: Vec<OwnerMark>,
    /// Whether `mark_owner` records anything (set by a host while its inspector is open). Kept when the list is cleared.
    pub track_owners: bool,
    /// The view drawing now (`View::inspect_id`; 0 for none: the host's own drawing).
    owner_view: u64,
}

/// One mark of a list's paint attribution (`DrawList::owner_marks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerMark {
    /// The first item it covers.
    pub item: u32,
    /// The view that drew them (`View::inspect_id`), 0 for none.
    pub view: u64,
    /// The page node they were drawn for, `NO_OWNER` for none (a view's scroll bar, the host's own drawing).
    pub node: u32,
}

/// `OwnerMark::node` for items drawn for no node.
pub const NO_OWNER: u32 = u32::MAX;

/// The most rounded clips' masks a frame opens (each two layers, each a render target of the renderer's): past them,
/// what reaches a rounded corner is drawn as it is, its corner square (a page of a thousand rounded cards, or one drawing
/// in and out of its corners at every item, costs no more than this many targets).
pub const MAX_ROUNDED_MASKS: u32 = 32;

/// A rounded clip's mask no larger than this many device pixels (160 × 160) is a small one: it costs a target of that
/// size at most, and comes out of `MAX_SMALL_ROUNDED_MASKS` instead. Before, a page's large masks and its translucent
/// shadows spent the 32 first, and its dots and avatars were drawn square after (Lunar Client's news cards' status dots,
/// three of four square, depending on what else the page drew). A turning wheel of 64 CSS pixels on a Retina screen is
/// two such masks, its halves' boxes up to 143 device pixels a side as they turn: at 64 × 64 it took the large ones'.
pub const SMALL_MASK_PIXELS: f32 = 160.0 * 160.0;

/// The most small rounded clips' masks a frame opens (`SMALL_MASK_PIXELS`): 256 targets of 160 × 160 at most, 26 MB if
/// every one were open within another; side by side they take one another's target (renderer.rs, `target`).
pub const MAX_SMALL_ROUNDED_MASKS: u32 = 256;

/// A rounded clip in force: its rectangle and radii, the squares its corners are rounded in (on screen), the clip and
/// matrix it was pushed in, and whether its mask is open.
#[derive(Debug, Clone)]
struct Rounded {
    id: u64,
    rect: Rect,
    radii: Corners,
    /// Its corners' vertical radii when they are not the horizontal ones (`push_rounded_clip_xy`).
    radii_y: Option<Corners>,
    scale: f32,
    squares: [Rect; 4],
    clip: i32,
    matrix: i32,
    open: bool,
    /// Its corners cut by the renderer (`DrawList::round_clips`): masked only for what a matrix turns, scales or flips.
    shader: bool,
    /// Its sides are not upright on screen (`DrawList::slants`): its scissor is only the box around it, so what goes past
    /// them is masked too, by the whole of its shape.
    slanted: bool,
}

impl Rounded {
    /// Whether `b` (in the space the clip was pushed in), cut to the clip's rectangle, lies wholly inside its rounded
    /// shape, a device pixel clear of its curves: the curves cut nothing of it, and it needs no mask. A rectangle is
    /// inside a convex shape when its four corners are. (A label in the middle of a round button, `border-radius: 50%`
    /// and `overflow: hidden`: it is in every corner's square, and inside the circle. Through a mask its subpixel
    /// text came out with the fringes of a transparent target.)
    fn holds(&self, b: &Rect) -> bool {
        if !self.radii.iter().any(|&r| r > 0.0) {
            return true;
        }
        let (rx, ry) = match self.radii_y {
            Some(ry) => (self.radii, ry),
            None => {
                let r = fit_corners(self.radii, self.rect.w, self.rect.h);
                (r, r)
            }
        };
        inside_curves(self.rect, rx, ry, self.scale, b)
    }
}

/// Whether `b`, cut to `rect`, lies wholly inside the curves of `rect`'s corners (`rx` and `ry` their radii, fitted to
/// its sides), a device pixel clear of them (`scale` device pixels a pixel). A rectangle is inside a convex shape when
/// its four corners are.
fn inside_curves(rect: Rect, rx: Corners, ry: Corners, scale: f32, b: &Rect) -> bool {
    let (left, top, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    let (x0, y0, x1, y1) = (b.x.max(left), b.y.max(top), b.right().min(right), b.bottom().min(bottom));
    if !(x1 > x0 && y1 > y0) {
        // (Nothing of it in the clip, or no rectangle at all: the corners' squares decide, as they did.)
        return false;
    }
    let margin = 1.0 / if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    for (px, py) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        for corner in 0..4 {
            let (a, c) = (rx[corner], ry[corner]);
            if !(a > 0.0 && c > 0.0) {
                continue;
            }
            // How far the point is past the ellipse's centre towards this corner, each way.
            let dx = if corner == 0 || corner == 3 { left + a - px } else { px - (right - a) };
            let dy = if corner < 2 { top + c - py } else { py - (bottom - c) };
            if dx > 0.0 && dy > 0.0 {
                let (ex, ey) = ((dx + margin) / a, (dy + margin) / c);
                if ex * ex + ey * ey > 1.0 {
                    return false;
                }
            }
        }
    }
    true
}

impl DrawList {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            clips: Vec::new(),
            clip_rounds: Vec::new(),
            stack: Vec::new(),
            raw_clips: None,
            current: -1,
            matrices: Vec::new(),
            tilts: Vec::new(),
            matrix_stack: Vec::new(),
            current_matrix: -1,
            layers: 0,
            has_layers: false,
            filters: Vec::new(),
            layer_filtered: Vec::new(),
            filtered_layers: 0,
            has_backdrops: false,
            has_blends: false,
            item_budget: MOST_ITEMS,
            seen: None,
            dash_budget: crate::paint::DASHES_PER_FRAME,
            corner_budget: crate::rounded::CORNER_WORK_PER_FRAME,
            rounded: Vec::new(),
            slanted: Vec::new(),
            open: Vec::new(),
            next_rounded: 0,
            masks_open: 0,
            masking: false,
            unmasked: false,
            mask_budget: MAX_ROUNDED_MASKS,
            small_mask_budget: MAX_SMALL_ROUNDED_MASKS,
            blur_budget: crate::shadow::BLUR_WORK_PER_FRAME,
            stand_ins: crate::shadow::STAND_INS_PER_FRAME,
            shapes: Vec::new(),
            round_shapes: false,
            cut_shapes: false,
            turned_cuts: false,
            fine_shapes: false,
            round_clips: false,
            pixel_scale: 1.0,
            owner_marks: Vec::new(),
            track_owners: false,
            owner_view: 0,
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.clips.clear();
        self.clip_rounds.clear();
        if let Some(raw) = self.raw_clips.as_mut() {
            raw.clear();
        }
        self.stack.clear();
        self.current = -1;
        self.matrices.clear();
        self.tilts.clear();
        self.matrix_stack.clear();
        self.current_matrix = -1;
        self.layers = 0;
        self.has_layers = false;
        self.filters.clear();
        self.layer_filtered.clear();
        self.filtered_layers = 0;
        self.has_backdrops = false;
        self.has_blends = false;
        self.item_budget = MOST_ITEMS;
        self.seen = None;
        self.dash_budget = crate::paint::DASHES_PER_FRAME;
        self.corner_budget = crate::rounded::CORNER_WORK_PER_FRAME;
        self.rounded.clear();
        self.slanted.clear();
        self.open.clear();
        self.masks_open = 0;
        self.masking = false;
        self.unmasked = false;
        self.mask_budget = MAX_ROUNDED_MASKS;
        self.small_mask_budget = MAX_SMALL_ROUNDED_MASKS;
        self.blur_budget = crate::shadow::BLUR_WORK_PER_FRAME;
        self.stand_ins = crate::shadow::STAND_INS_PER_FRAME;
        self.shapes.clear();
        self.owner_marks.clear();
        self.owner_view = 0;
    }

    /// The items drawn from now on are `node`'s (None: no node's) in the view drawing now. Nothing unless
    /// `track_owners`.
    pub fn mark_owner(&mut self, node: Option<usize>) {
        if !self.track_owners {
            return;
        }
        let mark = OwnerMark { item: self.items.len() as u32, view: self.owner_view, node: node.map_or(NO_OWNER, |n| n as u32) };
        match self.owner_marks.last_mut() {
            Some(last) if last.item == mark.item => *last = mark,
            Some(last) if last.view == mark.view && last.node == mark.node => {}
            _ => self.owner_marks.push(mark),
        }
    }

    /// A view starts drawing into the list (`View::frame`): the view that was drawing before is given back, for
    /// `owner_view_leave`.
    pub fn owner_view_enter(&mut self, view: u64) -> u64 {
        let before = self.owner_view;
        self.owner_view = view;
        self.mark_owner(None);
        before
    }

    /// The view that started drawing last is done: what follows is `before`'s again, no node's until it marks one.
    pub fn owner_view_leave(&mut self, before: u64) {
        self.owner_view = before;
        self.mark_owner(None);
    }

    /// Who drew the item at `index`: the view and the node (None: the host, or no node), from the marks.
    pub fn owner_of(&self, index: usize) -> (u64, Option<usize>) {
        let at = self.owner_marks.partition_point(|m| m.item as usize <= index);
        match at.checked_sub(1).map(|i| self.owner_marks[i]) {
            Some(m) => (m.view, (m.node != NO_OWNER).then_some(m.node as usize)),
            None => (0, None),
        }
    }

    /// Whether what is drawn now is inside a layer pushed with a filter, an empty one included (CSS's filter, any function),
    /// or at an alpha below 1 (CSS's group opacity): Edge draws the text of such a layer in grayscale (FrogUI's
    /// DrawList.InFilteredLayer, e7a4bfaa, for the filter). Group opacity too: Edge 158 drawn by the GPU, a paragraph, a
    /// div around one, a span, with a background or not, on one line or two, at opacity .75: grayscale each time, where
    /// text of a translucent colour keeps its subpixel fringes (Bootstrap's .opacity-75 under its list groups' titles).
    pub fn in_filtered_layer(&self) -> bool {
        self.filtered_layers > 0
    }

    /// Draws what follows, until `pop_layer`, as one picture laid over what is under it at `alpha` (CSS's group opacity):
    /// where its items overlap, the upper covers the lower inside the picture, which is then faded as a whole. The
    /// renderer draws it into a target of its own, or folds the alpha into the items when none of them overlaps another
    /// (the same picture), or without render targets (FrogUI's DrawList.PushLayer).
    pub fn push_layer(&mut self, alpha: f32) {
        self.push_layer_filtered(alpha, None);
    }

    /// `push_layer` with the picture through a filter (CSS's filter list): a colour matrix goes into its items' colours
    /// when the layer is folded into them, into its target when it is drawn into one (an image's pixels cannot be folded:
    /// a layer holding one needs a target, and an engine that composes through a matrix); a blur or a drop shadow draws
    /// the layer into a target grown by how far they reach and filters that picture step by step (on an engine without
    /// the blur pass, UI shader mode 8, only its colours). FrogUI's DrawList.PushLayer(alpha, UIFilter).
    pub fn push_layer_filtered(&mut self, alpha: f32, filter: Option<&NodeFilter>) {
        self.push_layer_as(alpha, filter, false);
    }

    /// `push_layer_filtered` drawn into a target of its own whatever it holds (never folded into its items): what it holds
    /// becomes one picture first, as inside a mask layer, whose masked part multiplies that picture by the mask once (CSS
    /// clip-path: the element and all it holds, through the shape). FrogUI's DrawList.PushIsolatedLayer (9f49e900).
    pub fn push_isolated_layer(&mut self, alpha: f32, filter: Option<&NodeFilter>) {
        self.push_layer_as(alpha, filter, true);
    }

    /// `push_isolated_layer` whose picture blends with what is under it (CSS mix-blend-mode, `blend` 1 to 15) instead of
    /// covering it: the renderer copies what is under the layer beside its picture and blends the two (UI shader mode
    /// 10); on an engine without it, laid over as usual. Its text drawn in grayscale, as in a filtered layer (FrogUI's
    /// DrawList.PushBlendLayer, 75fb4adb).
    /// It reads what is under it: inside rounded clips it is drawn outside their masks (their open masks closed first;
    /// its corners not rounded by them), where what is under it is there (in a mask, under it is nothing yet).
    pub fn push_blend_layer(&mut self, alpha: f32, filter: Option<&NodeFilter>, blend: BlendMode) {
        if blend != 0 && !self.masking {
            self.reach(Some(Default::default()));
            self.unmasked = true;
        }
        self.push_layer_as(alpha, filter, true);
        if blend != 0 {
            if let Some(begin) = self.items.last_mut() {
                begin.uv.x = f32::from(blend);
            }
            self.has_blends = true;
            if self.layer_filtered.pop() != Some(true) {
                self.filtered_layers += 1;
            }
            self.layer_filtered.push(true);
        }
    }

    /// The blend mode a LayerBegin was pushed with (0 normal).
    pub fn blend_of(item: &Item) -> BlendMode {
        if item.kind == ItemKind::LayerBegin { item.uv.x.clamp(0.0, 16.0) as BlendMode } else { 0 }
    }

    /// `push_isolated_layer` whose picture is turned as a whole: what it holds is drawn flat, its clips and their corners
    /// upright, and the picture then laid down through the plane `map` (as `push_plane` takes it, `middle` with it), at
    /// `alpha`. A view turned in depth, as a compositor turns the surface of its page. Its text in grayscale, as in a
    /// filtered layer: its pixels are not the screen's. A renderer that has no target for it lays it down flat.
    pub fn push_turned_layer(&mut self, alpha: f32, map: &Tilt, middle: (f32, f32)) {
        self.push_plane(map, self.matrix_now(), middle);
        let plane = self.matrix_now();
        self.pop_matrix();
        self.push_layer_as(alpha, None, true);
        if let Some(begin) = self.items.last_mut() {
            begin.uv.y = plane as f32;
        }
        if self.layer_filtered.pop() != Some(true) {
            self.filtered_layers += 1;
        }
        self.layer_filtered.push(true);
    }

    /// The plane a LayerBegin's picture is laid down through (`push_turned_layer`), as an item names a matrix; 0: none.
    pub fn plane_of(item: &Item) -> u32 {
        if item.kind == ItemKind::LayerBegin { item.uv.y.max(0.0) as u32 } else { 0 }
    }

    /// Whether a LayerBegin was pushed isolated (`push_isolated_layer`, `push_blend_layer`): a target whatever it holds.
    pub fn is_isolated(item: &Item) -> bool {
        item.kind == ItemKind::LayerBegin && item.radius > 0.0
    }

    /// CSS backdrop-filter: what was drawn before under `rect` (since the layer it is drawn in began, or the one around it
    /// when it is the first thing in its element's own layer), through `filter`, its edges mirrored (only what is under the
    /// box is filtered, as Chromium does), drawn back within the box at `alpha`, its corners rounded. The renderer draws
    /// the page into a target to read it back; on an engine without the mirrored blur (UI shader mode 9) nothing is
    /// drawn (FrogUI's DrawList.AddBackdrop, db85b9ba).
    pub fn add_backdrop(&mut self, rect: Rect, filter: &NodeFilter, alpha: f32, corner: f32, bottom_corner: Option<f32>) {
        if rect.is_empty() || alpha <= 0.0 {
            return;
        }
        // What is under it, read back: outside the rounded clips' masks (its own corners round it).
        self.reach(Some(Default::default()));
        self.has_layers = true;
        self.has_backdrops = true;
        self.filters.push(filter.clone());
        let (clip, matrix) = (self.current, (self.current_matrix + 1) as u32);
        self.items.push(Item {
            kind: ItemKind::Backdrop,
            rgba: 0,
            rect,
            uv: Rect::default(),
            radius: corner,
            bottom_radius: bottom_corner.unwrap_or(corner),
            thickness: alpha.clamp(0.0, 1.0),
            texture: self.filters.len() as u32,
            clip,
            matrix,
        });
    }

    /// The last backdrop's corners as its box's own, horizontal and vertical radii apart (`border-radius: 50%` of a box
    /// that is not square: an ellipse), where `add_backdrop`'s round corners would cut a stadium: a shape of the list's
    /// (`shapes`), its number + 1 in the item's `uv.x` (a backdrop has no texture coordinates). Square corners: none.
    pub fn round_last_backdrop(&mut self, rx: Corners, ry: Corners) {
        if rx.iter().zip(&ry).all(|(x, y)| *x <= 0.0 || *y <= 0.0) {
            return;
        }
        let Some(item) = self.items.last_mut().filter(|i| i.kind == ItemKind::Backdrop) else { return };
        self.shapes.push(Shape { rx, ry, ..Shape::default() });
        item.uv.x = self.shapes.len() as f32;
    }

    /// A backdrop's corners of its own (`round_last_backdrop`), if it was given them.
    pub fn backdrop_shape(&self, item: &Item) -> Option<&Shape> {
        if item.kind != ItemKind::Backdrop || item.uv.x < 1.0 {
            return None;
        }
        self.shapes.get(item.uv.x as usize - 1)
    }

    fn push_layer_as(&mut self, alpha: f32, filter: Option<&NodeFilter>, isolated: bool) {
        if !self.masking {
            if !std::mem::take(&mut self.unmasked) {
                self.reach(None);
            }
            self.open.push(None);
        }
        let mut filter_index = 0u32;
        let drawn = |f: &&NodeFilter| !f.is_empty() && !(f.is_color_only() && f.color_matrix().is_none_or(|m| m.is_identity()));
        if let Some(f) = filter.filter(drawn) {
            self.filters.push(f.clone());
            filter_index = self.filters.len() as u32;
        }
        let grayscale = filter.is_some() || alpha < 1.0;
        self.layer_filtered.push(grayscale);
        if grayscale {
            self.filtered_layers += 1;
        }
        self.has_layers = true;
        self.layers += 1;
        let (clip, matrix) = (self.current, (self.current_matrix + 1) as u32);
        self.items.push(Item {
            kind: ItemKind::LayerBegin,
            rgba: 0,
            rect: Rect::default(),
            uv: Rect::default(),
            // 1: isolated (push_isolated_layer), a target whatever it holds.
            radius: if isolated { 1.0 } else { 0.0 },
            bottom_radius: 0.0,
            thickness: alpha.clamp(0.0, 1.0),
            texture: filter_index,
            clip,
            matrix,
        });
    }

    /// CSS's background-clip: text and mask-image: a layer whose picture is what is drawn after `begin_masked_content` (an
    /// element's background), shown only through what is drawn before it (its text's glyphs in white, drawn with the
    /// black text's coverage table; a mask's picture in white, its alpha the coverage), as Chromium paints the background
    /// and then the text in black with destination-in. The renderer draws it into a target: the mask first, then what
    /// follows multiplied by it (engine blend mode 2). Close it with `pop_layer` (FrogUI's DrawList.PushMaskLayer,
    /// 3fd9d1de).
    pub fn push_mask_layer(&mut self) {
        self.push_layer_filtered(1.0, None);
    }

    /// What follows, to the mask layer's end, is shown only through what was drawn in it before.
    pub fn begin_masked_content(&mut self) {
        let (clip, matrix) = (self.current, (self.current_matrix + 1) as u32);
        self.items.push(Item {
            kind: ItemKind::LayerMask,
            rgba: 0,
            rect: Rect::default(),
            uv: Rect::default(),
            radius: 0.0,
            bottom_radius: 0.0,
            thickness: 0.0,
            texture: 0,
            clip,
            matrix,
        });
    }

    /// Closes the layer opened last.
    pub fn pop_layer(&mut self) {
        if self.layers == 0 {
            return;
        }
        if !self.masking {
            // The masks opened inside it closed first, then it.
            while let Some(&Some(_)) = self.open.last() {
                self.close_top_mask();
            }
            self.open.pop();
        }
        self.layers -= 1;
        if self.layer_filtered.pop() == Some(true) {
            self.filtered_layers -= 1;
        }
        let (clip, matrix) = (self.current, (self.current_matrix + 1) as u32);
        self.items.push(Item {
            kind: ItemKind::LayerEnd,
            rgba: 0,
            rect: Rect::default(),
            uv: Rect::default(),
            radius: 0.0,
            bottom_radius: 0.0,
            thickness: 0.0,
            texture: 0,
            clip,
            matrix,
        });
    }

    /// Draws what follows, until `pop_matrix`, through `m` (`[m11, m12, m21, m22, m31, m32]`, row vectors), any 2D
    /// affine map (a rotation, a skew, a flip), within the matrices already pushed (FrogUI's DrawList.PushMatrix). A
    /// rectangle stays a rectangle in its own space (its rounded corners, texture and antialiasing), turned with it on
    /// screen. Clips pushed inside are their transformed bounds.
    pub fn push_matrix(&mut self, m: [f32; 6]) {
        let whole = self.tilt(self.matrix_now()).map(|around| {
            let [a, b, c, d, e, f] = m.map(f64::from);
            composed(around, &[[a, c, e], [b, d, f], [0.0, 0.0, 1.0]])
        });
        let m = if self.current_matrix >= 0 { multiply(&m, &self.matrices[self.current_matrix as usize]) } else { m };
        self.push_map(m, whole);
    }

    /// `push_matrix` for a plane seen in depth: `map`'s rows make x, y and w of a point (x, y, 1), drawn at x / w, y / w where
    /// w is positive and nowhere else. `around`: the matrix it is in (`matrix_now` when that was pushed), not always the one
    /// in force; `middle`: a point of what is drawn on it, about its middle.
    pub fn push_plane(&mut self, map: &Tilt, around: u32, middle: (f32, f32)) {
        let map = match (self.tilt(around), (around as usize).checked_sub(1).and_then(|at| self.matrices.get(at))) {
            (Some(around), _) => composed(around, map),
            (None, Some(m)) => {
                let [a, b, c, d, e, f] = m.map(f64::from);
                composed(&[[a, c, e], [b, d, f], [0.0, 0.0, 1.0]], map)
            }
            (None, None) => *map,
        };
        let [x, y, w] = map;
        // (Seen from straight ahead, or without a perspective: a matrix as any other.)
        let flat = w[0] == 0.0 && w[1] == 0.0 && w[2] == 1.0;
        let (u, v) = (f64::from(middle.0), f64::from(middle.1));
        let at = |row: [f64; 3]| row[0] * u + row[1] * v + row[2];
        let far = at(w).max(NEAREST);
        let (sx, sy) = (at(x) / far, at(y) / far);
        let slope = |row: [f64; 3], s: f64, k: usize| (row[k] - s * w[k]) / far;
        let (a, b, c, d) = (slope(x, sx, 0), slope(y, sy, 0), slope(x, sx, 1), slope(y, sy, 1));
        let near = [a, b, c, d, sx - a * u - c * v, sy - b * u - d * v].map(|v| v as f32);
        self.push_map(near, (!flat).then_some(map));
    }

    fn push_map(&mut self, m: [f32; 6], whole: Option<Tilt>) {
        self.matrix_stack.push(self.current_matrix);
        self.matrices.push(m);
        self.current_matrix = self.matrices.len() as i32 - 1;
        if let Some(whole) = whole {
            self.tilts.push((self.matrices.len() as u32, whole));
        }
    }

    /// The matrix in force as an item names it: 1 + its index, 0 for none.
    pub fn matrix_now(&self) -> u32 {
        (self.current_matrix + 1) as u32
    }

    /// The whole map of a matrix that is a plane seen in depth (as an item names it).
    pub fn tilt(&self, matrix: u32) -> Option<&Tilt> {
        if self.tilts.is_empty() {
            return None;
        }
        self.tilts.binary_search_by_key(&matrix, |t| t.0).ok().map(|at| &self.tilts[at].1)
    }

    /// The translation of a matrix (as an item names it) that only moves what it draws (`translation_of`).
    pub fn translation(&self, matrix: u32) -> Option<(f32, f32)> {
        let m = (matrix as usize).checked_sub(1).and_then(|at| self.matrices.get(at))?;
        translation_of(m).filter(|_| self.tilt(matrix).is_none())
    }

    /// The bounds of a rectangle as a matrix (as an item names it) draws it: less what is behind the eye on a plane.
    pub fn drawn_bounds(&self, matrix: u32, r: Rect) -> Rect {
        let Some(m) = (matrix as usize).checked_sub(1).and_then(|at| self.matrices.get(at)) else { return r };
        if let Some(map) = self.tilt(matrix) {
            let (points, count) = drawn_corners(map, [f64::from(r.x), f64::from(r.y), f64::from(r.x) + f64::from(r.w), f64::from(r.y) + f64::from(r.h)]);
            if count == 0 {
                return Rect::default();
            }
            // (An edge by the eye goes as far as wanted.)
            const FAR: f64 = 1e7;
            let least = |k: usize| points[..count].iter().map(|p| p[k]).fold(FAR, f64::min).max(-FAR);
            let most = |k: usize| points[..count].iter().map(|p| p[k]).fold(-FAR, f64::max).min(FAR);
            let (x, y) = (least(0), least(1));
            return Rect::new(x as f32, y as f32, (most(0) - x) as f32, (most(1) - y) as f32);
        }
        let p = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let corners = [p(r.x, r.y), p(r.right(), r.y), p(r.right(), r.bottom()), p(r.x, r.bottom())];
        let x0 = corners.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
        let y0 = corners.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
        let x1 = corners.iter().map(|c| c.0).fold(f32::NEG_INFINITY, f32::max);
        let y1 = corners.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn pop_matrix(&mut self) {
        if let Some(previous) = self.matrix_stack.pop() {
            self.current_matrix = previous;
        }
    }

    /// Whether a matrix is pushed.
    pub fn has_matrix(&self) -> bool {
        self.current_matrix >= 0
    }

    /// Whether the pushed matrix actually rotates, skews, scales or flips (rather than being an identity / pure translation).
    pub fn is_turned(&self) -> bool {
        self.current_matrix >= 0 && self.translation(self.matrix_now()).is_none()
    }

    /// The translation `(tx, ty)` of the pushed matrix when `has_matrix()` is true, else `(0, 0)`.
    pub fn matrix_offset(&self) -> (f32, f32) {
        if self.current_matrix < 0 {
            (0.0, 0.0)
        } else {
            let m = &self.matrices[self.current_matrix as usize];
            (m[4], m[5])
        }
    }

    /// A rectangle of the current space as the bounds of where it lands on screen.
    pub(crate) fn on_screen(&self, r: Rect) -> Rect {
        if self.current_matrix < 0 { r } else { self.drawn_bounds(self.matrix_now(), r) }
    }

    /// Whether the sides of a rectangle of the current space are not upright on screen (a rotation other than by quarter
    /// turns, a skew, a plane seen in depth), by more than a twentieth of a device pixel from one of their ends to the other.
    fn slants(&self, rect: &Rect) -> bool {
        let Some(m) = usize::try_from(self.current_matrix).ok().and_then(|at| self.matrices.get(at)) else { return false };
        if self.tilt(self.matrix_now()).is_some() {
            return true;
        }
        let s = if self.pixel_scale.is_finite() { self.pixel_scale.max(1.0) } else { 1.0 };
        let off = |across: f32, down: f32| (across.abs() * rect.w + down.abs() * rect.h) * s > 0.05;
        off(m[1], m[2]) && off(m[0], m[3])
    }

    /// Clips what follows to `rect`, within the clip already in force. In a space whose sides are not upright on screen
    /// (`slants`), what goes past them is masked, as a rounded clip's corners are (`push_rounded_clip`): the scissor is the
    /// box around the rectangle, which let through what is beside it (YouTube's spinner: two turned halves, each hiding
    /// half of a ring that turns in it, showed the corners of their boxes).
    pub fn push_clip(&mut self, rect: Rect) {
        self.push_scissor(rect);
        if !rect.is_empty() && self.slants(&rect) {
            let (clip, matrix, scale) = (self.current, self.current_matrix, self.pixel_scale);
            self.next_rounded += 1;
            let squares = [Rect::default(); 4];
            self.rounded.push(Rounded { id: self.next_rounded, rect, radii: [0.0; 4], radii_y: None, scale, squares, clip, matrix, open: false, shader: false, slanted: true });
            self.slanted.push(self.stack.len() as u32);
        }
    }

    /// The scissor of a clip (`push_clip`): the box around `rect` on screen, within the clip already in force.
    fn push_scissor(&mut self, rect: Rect) {
        let rect = self.on_screen(rect);
        let resolved = if self.current >= 0 { rect.intersect(&self.clips[self.current as usize]) } else { rect };
        // Within the rounded corners of the clip it is pushed in, which still cut what it holds.
        let round = if self.current >= 0 { self.clip_rounds[self.current as usize] } else { ClipRound::default() };
        if let Some(raw) = self.raw_clips.as_mut() {
            raw.push((rect, self.current));
        }
        self.stack.push(self.current);
        self.clips.push(resolved);
        self.clip_rounds.push(round);
        self.current = self.clips.len() as i32 - 1;
    }

    /// Whether a rectangle, `margin` larger on each side (`above` and `below` it, up and down), comes within the clip in
    /// force: when not, nothing in it can show.
    pub(crate) fn reaches(&self, rect: Rect, margin: f32, (above, below): (f32, f32)) -> bool {
        let Some(clip) = usize::try_from(self.current).ok().and_then(|at| self.clips.get(at)) else { return true };
        let rect = self.on_screen(rect);
        // (Anything not a number: drawn.)
        !(rect.right() + margin < clip.x || rect.x - margin > clip.right() || rect.bottom() + above < clip.y || rect.y - below > clip.bottom())
    }

    /// For a page drawn `by` to the right of where it shows, moved back once drawn (its window's sideways scroll): the clip in
    /// force, which stays where it is, is moved with the page from here on. That clip and the one that stands for it now; None
    /// without a clip.
    pub(crate) fn move_clip(&mut self, by: f32) -> Option<(i32, i32)> {
        let still = self.current;
        let at = usize::try_from(still).ok()?;
        let (mut rect, mut round) = (self.clips[at], self.clip_rounds[at]);
        (rect.x, round.rect.x) = (rect.x + by, round.rect.x + by);
        if let Some(raw) = self.raw_clips.as_mut() {
            raw.push((rect, still));
        }
        self.clips.push(rect);
        self.clip_rounds.push(round);
        self.current = self.clips.len() as i32 - 1;
        Some((still, self.current))
    }

    /// When the clip in force is one of such a pair (`move_clip`), the one of the two that what comes next is drawn in: the
    /// first for what does not move (`still`).
    pub(crate) fn clip_for(&mut self, pairs: &[(i32, i32)], still: bool) {
        if let Some(&(first, moved)) = pairs.iter().rev().find(|b| self.current == b.0 || self.current == b.1) {
            self.current = if still { first } else { moved };
        }
    }

    pub fn pop_clip(&mut self) {
        if self.slanted.last() == Some(&(self.stack.len() as u32)) {
            self.slanted.pop();
            self.pop_shape();
        }
        if let Some(previous) = self.stack.pop() {
            self.current = previous;
        }
    }

    /// Adds what `page`, a whole list of its own, draws, `s` times larger and its corner at (`x`, `y`): a page zoomed apart
    /// from what is around it (a view's, `view_pages`), drawn in its own units from its own corner, as a zoomed window's page
    /// is. In the clip in force here; drawn through no matrix of this list's, and in none of its rounded clips' masks.
    pub fn append_zoomed(&mut self, mut page: DrawList, s: f32, (x, y): (f32, f32)) {
        page.close_masks();
        self.reach(Some(Default::default()));
        let sized = |r: Rect| Rect::new(r.x * s + x, r.y * s + y, r.w * s, r.h * s);
        let base = |n: usize| n as u32;
        let (clips, matrices, filters, shapes, items) =
            (self.clips.len() as i32, base(self.matrices.len()), base(self.filters.len()), base(self.shapes.len()), base(self.items.len()));
        let around = usize::try_from(self.current).ok().map(|at| (self.clips[at], self.clip_rounds[at]));
        for (clip, round) in page.clips.iter().zip(&page.clip_rounds) {
            let round = if round.is_round() { ClipRound { rect: sized(round.rect), radii: round.radii.map(|r| r * s) } } else { *round };
            let clip = sized(*clip);
            self.clips.push(around.map_or(clip, |(a, _)| clip.intersect(&a)));
            self.clip_rounds.push(match around {
                Some((_, outer)) if !round.is_round() => outer,
                _ => round,
            });
        }
        // (A point p of the page is at s·p + (x, y) here: a map of its space goes back from there first, and there after.)
        self.matrices.extend(page.matrices.iter().map(|&[a, b, c, d, e, f]| [a, b, c, d, e * s + x - (a * x + c * y), f * s + y - (b * x + d * y)]));
        let (k, x, y) = (f64::from(s), f64::from(x), f64::from(y));
        let (there, back) = ([[k, 0.0, x], [0.0, k, y], [0.0, 0.0, 1.0]], [[1.0 / k, 0.0, -x / k], [0.0, 1.0 / k, -y / k], [0.0, 0.0, 1.0]]);
        self.tilts.extend(page.tilts.iter().map(|(at, map)| (at + matrices, composed(&composed(&there, map), &back))));
        let (x, y) = (x as f32, y as f32);
        self.filters.extend(page.filters.iter().map(|f| f.scaled(s)));
        self.shapes.extend(page.shapes.iter().map(|shape| Shape {
            rx: shape.rx.map(|v| v * s),
            ry: shape.ry.map(|v| v * s),
            widths: shape.widths.map(|v| v * s),
            arcs: shape.arcs.map(|v| v * s),
            cut: match shape.cut {
                [0.0, 0.0, 0.0, 0.0] => shape.cut,
                [cx, cy, rx, ry] => [cx * s + x, cy * s + y, rx * s, ry * s],
            },
            image_rect: if shape.image_rect.is_empty() { shape.image_rect } else { sized(shape.image_rect) },
            part: if shape.part.is_empty() { shape.part } else { sized(shape.part) },
            ..*shape
        }));
        self.items.extend(page.items.iter().map(|item| {
            let mut out = Item {
                rect: sized(item.rect),
                clip: if item.clip < 0 { self.current } else { item.clip + clips },
                matrix: if item.matrix == 0 { 0 } else { item.matrix + matrices },
                ..*item
            };
            // (A turned layer's plane is one of the matrices too.)
            if DrawList::plane_of(item) != 0 {
                out.uv.y = (DrawList::plane_of(item) + matrices) as f32;
            }
            match item.kind {
                ItemKind::Rect | ItemKind::Ring | ItemKind::Image | ItemKind::Glyph => {
                    (out.radius, out.bottom_radius, out.thickness) = (item.radius * s, item.bottom_radius * s, item.thickness * s);
                }
                // (Its thickness: which sides, in which line.)
                ItemKind::Shape => out.texture = item.texture + shapes,
                // (Its thickness: its alpha.)
                ItemKind::LayerBegin if item.texture != 0 => out.texture = item.texture + filters,
                ItemKind::Backdrop => {
                    (out.radius, out.bottom_radius, out.texture) = (item.radius * s, item.bottom_radius * s, item.texture + filters);
                    if item.uv.x >= 1.0 {
                        out.uv.x = item.uv.x + shapes as f32;
                    }
                }
                ItemKind::LayerBegin | ItemKind::LayerEnd | ItemKind::LayerMask => {}
            }
            out
        }));
        if self.track_owners {
            self.owner_marks.extend(page.owner_marks.iter().map(|m| OwnerMark { item: m.item + items, ..*m }));
        }
        self.has_layers |= page.has_layers;
        self.has_backdrops |= page.has_backdrops;
        self.has_blends |= page.has_blends;
        self.item_budget = page.item_budget;
        (self.dash_budget, self.corner_budget, self.mask_budget) = (page.dash_budget, page.corner_budget, page.mask_budget);
        (self.small_mask_budget, self.blur_budget, self.stand_ins) = (page.small_mask_budget, page.blur_budget, page.stand_ins);
    }

    /// An empty list for a part of the page this one is of, drawn as it is drawn here (`append_drawn` puts it back).
    pub(crate) fn beside(&self) -> DrawList {
        DrawList { pixel_scale: self.pixel_scale, ..self.for_zoomed() }
    }

    /// What is left of the frame's budgets after a list drawn out of them (`for_zoomed`).
    pub(crate) fn takes_budgets(&mut self, page: &DrawList) {
        self.item_budget = page.item_budget;
        (self.dash_budget, self.corner_budget, self.mask_budget) = (page.dash_budget, page.corner_budget, page.mask_budget);
        (self.small_mask_budget, self.blur_budget, self.stand_ins) = (page.small_mask_budget, page.blur_budget, page.stand_ins);
    }

    /// Adds what `page` draws, a list of its own closed already, through `map` and the matrix in force: a picture of
    /// something kept, or drawn elsewhere, in the box that shows it (`view_transition`). In the clip in force.
    pub fn append_drawn(&mut self, page: &DrawList, map: [f32; 6]) {
        let [a, b, c, d, e, f] = map;
        let budgets = self.for_zoomed();
        if !self.has_matrix() && (b, c) == (0.0, 0.0) && a == d && a > 0.0 {
            self.append_zoomed(page.clone(), a, (e, f));
            return self.takes_budgets(&budgets);
        }
        self.reach(Some(Default::default()));
        let whole = self.tilt(self.matrix_now()).copied();
        let map = if self.current_matrix >= 0 { multiply(&map, &self.matrices[self.current_matrix as usize]) } else { map };
        let base = |n: usize| n as u32;
        // (The map itself first: what no matrix of the page's own moves goes through it.)
        let (clips, matrices, filters, shapes, items) =
            (self.clips.len() as i32, base(self.matrices.len()) + 1, base(self.filters.len()), base(self.shapes.len()), base(self.items.len()));
        let around = usize::try_from(self.current).ok().map(|at| (self.clips[at], self.clip_rounds[at]));
        self.matrices.push(map);
        if let Some(around) = &whole {
            // (Seen in depth: the pictures of a transition lie flat on the plane they are on.)
            let [a, b, c, d, e, f] = [a, b, c, d, e, f].map(f64::from);
            self.tilts.push((matrices, composed(around, &[[a, c, e], [b, d, f], [0.0, 0.0, 1.0]])));
        }
        let moved = |r: Rect| -> Rect {
            let p = |x: f32, y: f32| (map[0] * x + map[2] * y + map[4], map[1] * x + map[3] * y + map[5]);
            let corners = [p(r.x, r.y), p(r.right(), r.y), p(r.right(), r.bottom()), p(r.x, r.bottom())];
            let least = |k: fn(&(f32, f32)) -> f32| corners.iter().map(k).fold(f32::INFINITY, f32::min);
            let most = |k: fn(&(f32, f32)) -> f32| corners.iter().map(k).fold(f32::NEG_INFINITY, f32::max);
            let (x, y) = (least(|c| c.0), least(|c| c.1));
            Rect::new(x, y, most(|c| c.0) - x, most(|c| c.1) - y)
        };
        for clip in &page.clips {
            let clip = moved(*clip);
            self.clips.push(around.map_or(clip, |(a, _)| clip.intersect(&a)));
            self.clip_rounds.push(around.map_or(ClipRound::default(), |(_, outer)| outer));
        }
        self.matrices.extend(page.matrices.iter().map(|m| multiply(m, &map)));
        self.filters.extend(page.filters.iter().cloned());
        self.shapes.extend(page.shapes.iter().copied());
        self.items.extend(page.items.iter().map(|item| {
            let mut out = Item { clip: if item.clip < 0 { self.current } else { item.clip + clips }, matrix: item.matrix + matrices, ..*item };
            if DrawList::plane_of(item) != 0 {
                out.uv.y = (DrawList::plane_of(item) + matrices) as f32;
            }
            match item.kind {
                ItemKind::Shape => out.texture = item.texture + shapes,
                ItemKind::LayerBegin if item.texture != 0 => out.texture = item.texture + filters,
                ItemKind::Backdrop => {
                    out.texture = item.texture + filters;
                    if item.uv.x >= 1.0 {
                        out.uv.x = item.uv.x + shapes as f32;
                    }
                }
                _ => {}
            }
            out
        }));
        if self.track_owners {
            self.owner_marks.extend(page.owner_marks.iter().map(|m| OwnerMark { item: m.item + items, ..*m }));
        }
        self.has_layers |= page.has_layers;
        self.has_backdrops |= page.has_backdrops;
        self.has_blends |= page.has_blends;
    }

    /// An empty list for a page to be added by `append_zoomed`: drawn by the same renderer, out of the same budgets.
    pub fn for_zoomed(&self) -> DrawList {
        let mut page = DrawList::new();
        (page.round_shapes, page.cut_shapes, page.fine_shapes, page.round_clips, page.track_owners) =
            (self.round_shapes, self.cut_shapes, self.fine_shapes, self.round_clips, self.track_owners);
        page.turned_cuts = self.turned_cuts;
        page.item_budget = self.item_budget;
        (page.dash_budget, page.corner_budget, page.mask_budget) = (self.dash_budget, self.corner_budget, self.mask_budget);
        (page.small_mask_budget, page.blur_budget, page.stand_ins) = (self.small_mask_budget, self.blur_budget, self.stand_ins);
        page
    }

    /// Everything drawn so far scaled by `s` about (`cx`, `cy`): a page pinched, drawn larger or smaller around the
    /// fingers until it is laid out at its new zoom.
    pub fn scale_about(&mut self, cx: f32, cy: f32, s: f32) {
        let scale = |r: &mut Rect| *r = Rect::new(cx + (r.x - cx) * s, cy + (r.y - cy) * s, r.w * s, r.h * s);
        for item in &mut self.items {
            scale(&mut item.rect);
            item.radius *= s;
            item.bottom_radius *= s;
            item.thickness *= s;
        }
        for clip in &mut self.clips {
            scale(clip);
        }
        for round in &mut self.clip_rounds {
            scale(&mut round.rect);
            round.radii = round.radii.map(|r| r * s);
        }
    }

    /// The index of the clip in force (-1 for none), as an item drawn now records it.
    /// Takes out what nobody can see: what a picture or a colour drawn after it wholly covers (a photograph as large as the page, over the
    /// gradient and the colour behind it: two thirds of what the card painted). How many items went. `opaque`: whether a texture
    /// has no pixel one sees through. To be called last, each item where it is drawn, for a list nothing else indexes.
    ///
    /// A cover is drawn as it is, with no corner, turn, layer nor filter, and hides by the whole pixels inside its edges, a quarter of
    /// `size` (the surface's, in pixels) at least. What is in a layer stays; a backdrop's filter and a blend read what is under them: no
    /// cover drawn after one hides what came before it.
    pub fn drop_covered(&mut self, scale: f32, size: (f32, f32), opaque: &dyn Fn(u32) -> bool) -> usize {
        let least = size.0 * size.1 / 4.0;
        let window = Rect::new(0.0, 0.0, size.0, size.1);
        let mut covers: Vec<Rect> = Vec::new();
        let mut hidden = vec![false; self.items.len()];
        let mut layers = 0u32;
        for (at, item) in self.items.iter().enumerate().rev() {
            match item.kind {
                ItemKind::LayerEnd => layers += 1,
                ItemKind::LayerBegin => {
                    layers = layers.saturating_sub(1);
                    if Self::blend_of(item) != 0 {
                        covers.clear();
                    }
                }
                ItemKind::LayerMask => {}
                ItemKind::Backdrop => covers.clear(),
                _ if layers > 0 => {}
                kind => {
                    let clip = usize::try_from(item.clip).ok();
                    let cut = |r: Rect| clip.and_then(|c| self.clips.get(c)).map_or(r, |c| r.intersect(c));
                    let drawn = cut(self.drawn_bounds(item.matrix, item.rect));
                    // (A pixel more: soft edges, a letter's own.)
                    let (left, top) = ((drawn.x * scale).floor() - 1.0, (drawn.y * scale).floor() - 1.0);
                    let all = Rect::new(left, top, (drawn.right() * scale).ceil() + 1.0 - left, (drawn.bottom() * scale).ceil() + 1.0 - top).intersect(&window);
                    if covers.iter().any(|c| all.x >= c.x && all.y >= c.y && all.right() <= c.right() && all.bottom() <= c.bottom()) {
                        hidden[at] = true;
                        continue;
                    }
                    let plain = item.matrix == 0
                        && item.rgba & 0xFF == 0xFF
                        && item.radius == 0.0
                        && item.bottom_radius == 0.0
                        && clip.and_then(|c| self.clip_rounds.get(c)).is_none_or(|r| !r.is_round())
                        && match kind {
                            ItemKind::Rect => item.thickness == 0.0,
                            ItemKind::Image => opaque(item.texture),
                            _ => false,
                        };
                    if plain && covers.len() < 4 {
                        let r = cut(item.rect);
                        let (x, y) = ((r.x * scale - 0.01).ceil(), (r.y * scale - 0.01).ceil());
                        let whole = Rect::new(x, y, (r.right() * scale + 0.01).floor() - x, (r.bottom() * scale + 0.01).floor() - y).intersect(&window);
                        if whole.w * whole.h >= least {
                            covers.push(whole);
                        }
                    }
                }
            }
        }
        let before = self.items.len();
        let mut hidden = hidden.into_iter();
        self.items.retain(|_| !hidden.next().unwrap_or(false));
        before - self.items.len()
    }

    pub fn current_clip_index(&self) -> i32 {
        self.current
    }

    pub fn clip_depth(&self) -> usize {
        self.stack.len()
    }

    /// The clip in force (the window when none).
    pub fn current_clip(&self) -> Option<Rect> {
        (self.current >= 0).then(|| self.clips[self.current as usize])
    }

    fn push(&mut self, kind: ItemKind, rect: Rect, rgba: u32) -> Option<&mut Item> {
        // (Nor one put past any number: `background-position: 1e38px`.)
        let placed = (rect.x + rect.y + rect.w + rect.h).is_finite();
        if rect.is_empty() || !placed || rgba & 0xFF == 0 || self.item_budget == 0 {
            return None;
        }
        self.item_budget -= 1;
        if !self.rounded.is_empty() || self.masks_open > 0 {
            self.reach(Some((self.on_screen(rect), rect)));
        }
        self.items.push(Item {
            kind,
            rgba,
            rect,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            radius: 0.0,
            bottom_radius: 0.0,
            thickness: 0.0,
            texture: 0,
            clip: self.current,
            matrix: (self.current_matrix + 1) as u32,
        });
        self.items.last_mut()
    }

    /// An item that draws `shape`. (It names its shape once it is added: that may open the mask of an oval clip, a shape itself, which had
    /// its number. A border or a round box that was the first thing in such a clip was drawn as the mask, a plain ellipse.)
    fn push_shape(&mut self, rect: Rect, rgba: u32, shape: Shape) -> Option<&mut Item> {
        self.push(ItemKind::Shape, rect, rgba)?;
        self.shapes.push(shape);
        let named = self.shapes.len() as u32;
        let item = self.items.last_mut()?;
        item.texture = named;
        Some(item)
    }

    /// A rectangle, its top corners rounded by `radius` and its bottom ones by `bottom` (`None`: the same).
    pub fn rect(&mut self, rect: Rect, rgba: u32, radius: f32, bottom: Option<f32>) {
        if let Some(item) = self.push(ItemKind::Rect, rect, rgba) {
            item.radius = radius;
            item.bottom_radius = bottom.unwrap_or(radius);
        }
    }

    pub fn ring(&mut self, rect: Rect, rgba: u32, thickness: f32, radius: f32) {
        if thickness <= 0.0 {
            return;
        }
        if let Some(item) = self.push(ItemKind::Ring, rect, rgba) {
            item.thickness = thickness;
            item.radius = radius;
            item.bottom_radius = radius;
        }
    }

    /// A rectangle each of whose corners is rounded by its own radius (`radii`: top-left, top-right, bottom-right,
    /// bottom-left), as Chromium draws `border-radius: 8px 0 0 8px`. An item rounds its top corners alike and its bottom
    /// ones alike: when its left and right corners differ, each rounded corner is an item's corner seen through a clip of
    /// its own, a square on whole device pixels at `scale`, and the rest plain bands between them, so that nothing is
    /// drawn twice (a translucent colour stays even) and no seam shows (the scissor cuts on whole pixels). Inside a
    /// matrix (where a clip is the bounds of its turned rectangle) its top-left and bottom-left radii, as before.
    pub fn rect_corners(&mut self, rect: Rect, rgba: u32, radii: Corners, scale: f32) {
        // One shape where the renderer draws them (its corners analytic, turned or not).
        if self.round_shapes && !(radii[0] == radii[1] && radii[3] == radii[2]) && !rect.is_empty() && rgba & 0xFF != 0 {
            let r = fit_corners(radii, rect.w, rect.h);
            self.shape(rect, rgba, Shape { rx: r, ry: r, ..Shape::default() }, 0);
            return;
        }
        if (radii[0] == radii[1] && radii[3] == radii[2]) || self.has_matrix() || rect.is_empty() || rgba & 0xFF == 0 {
            self.rect(rect, rgba, radii[0], Some(radii[3]));
            return;
        }
        let r = fit_corners(radii, rect.w, rect.h);
        let Some(b) = corner_boxes(r, [0.0; 4], rect, scale) else {
            self.rect(rect, rgba, radii[0], Some(radii[3]));
            return;
        };
        for (corner, at) in corner_squares(rect, b).into_iter().enumerate() {
            if r[corner] > 0.0 {
                self.push_clip(at.0);
                self.rect(at.1, rgba, r[corner], None);
                self.pop_clip();
            }
        }
        // The bands between the corners' squares: a row of the box is cut by the squares it crosses.
        let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
        let mut ys = [y, y + b[0], y + b[1], y + h - b[3], y + h - b[2], y + h];
        ys.sort_by(f32::total_cmp);
        for pair in ys.windows(2) {
            let (top, bottom) = (pair[0], pair[1]);
            if bottom <= top {
                continue;
            }
            let middle = (top + bottom) / 2.0;
            let left = if middle < y + b[0] { b[0] } else if middle > y + h - b[3] { b[3] } else { 0.0 };
            let right = if middle < y + b[1] { b[1] } else if middle > y + h - b[2] { b[2] } else { 0.0 };
            if w - left - right > 0.0 {
                self.rect(Rect::new(x + left, top, w - left - right, bottom - top), rgba, 0.0, None);
            }
        }
    }

    /// A shape (`ItemKind::Shape`): `rect` its border box, its corners' radii fitted to its sides already, its widths
    /// (none: filled), `sides` the ones it draws (0: all; 1 top, 2 right, 4 bottom, 8 left) and from bit 4 their lines
    /// (two bits a side: 0 solid, 1 dashed, 2 dotted; the corners' lengths then measured here). Only where `round_shapes`.
    pub fn shape(&mut self, rect: Rect, rgba: u32, shape: Shape, sides: u32) {
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let (rx, ry, widths) = (shape.rx.map(clean), shape.ry.map(clean), shape.widths.map(clean));
        let lines = (sides >> 4) & 0xFF;
        if !self.round_shapes || rect.is_empty() || rgba & 0xFF == 0 || !(rect.w.is_finite() && rect.h.is_finite() && rect.x.is_finite() && rect.y.is_finite()) {
            return;
        }
        // (Measured only for what is drawn, within the frame's budget.)
        let arcs = if lines != 0 { crate::rounded::centre_line_corners(widths, rx, ry, self.pixel_scale, &mut self.corner_budget) } else { [0.0; 4] };
        let shape = Shape { rx, ry, widths, arcs, ..Shape::default() };
        if let Some(item) = self.push_shape(rect, rgba, shape) {
            item.thickness = (sides & (0xFFF | BETWEEN_PIXELS)) as f32;
        }
    }

    /// The ellipse in `rect`, its edges where they fall, between two pixels too (a clip-path's, which grows by less than a
    /// pixel a frame). Whether it was: only where `fine_shapes`.
    pub fn oval(&mut self, rect: Rect, rgba: u32) -> bool {
        if self.fine_shapes && self.round_shapes {
            self.shape(rect, rgba, Shape { rx: [rect.w / 2.0; 4], ry: [rect.h / 2.0; 4], ..Shape::default() }, BETWEEN_PIXELS);
        }
        self.fine_shapes && self.round_shapes
    }

    /// A fill less an ellipse (`Shape::is_cut`, UI shader mode 12; only where `cut_shapes`): `rect` the fill, `radii` its
    /// corners' (fitted to its sides already), `cut` the ellipse left out (`[x, y, rx, ry]`), drawn only within `part`
    /// (empty: all of it); `image` a texture shown through it, `(texture, rect, uv)`: that rectangle at those coordinates
    /// (none: its colour alone). Nothing for values that are not finite.
    pub fn cut_shape(&mut self, rect: Rect, rgba: u32, radii: Corners, cut: [f32; 4], part: Rect, image: Option<(u32, Rect, Rect)>) {
        self.cut_shape_xy(rect, rgba, radii, radii, cut, part, image);
    }

    /// `cut_shape` for a fill whose corners are ellipses: `rx` their radii across, `ry` down.
    #[allow(clippy::too_many_arguments)]
    pub fn cut_shape_xy(&mut self, rect: Rect, rgba: u32, rx: Corners, ry: Corners, cut: [f32; 4], part: Rect, image: Option<(u32, Rect, Rect)>) {
        let finite = |r: &Rect| r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite();
        let (texture, image_rect, image_uv) = image.unwrap_or((0, Rect::default(), Rect::default()));
        if !self.cut_shapes
            || !finite(&rect)
            || !finite(&part)
            || !finite(&image_rect)
            || !finite(&image_uv)
            || !cut.iter().all(|v| v.is_finite())
            || (texture != 0 && image_rect.is_empty())
        {
            return;
        }
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let (rx, ry) = (rx.map(clean), ry.map(clean));
        let cut = [cut[0], cut[1], cut[2].max(0.0), cut[3].max(0.0)];
        self.push_shape(rect, rgba, Shape { rx, ry, cut, image: texture, image_rect, image_uv, part, ..Shape::default() });
    }

    /// Takes one of the frame's masks (`MAX_ROUNDED_MASKS`, the rounded clips' too) for a mask layer of the caller's own:
    /// false once they are spent.
    pub fn take_mask(&mut self) -> bool {
        if self.mask_budget == 0 {
            return false;
        }
        self.mask_budget -= 1;
        true
    }

    /// A ring `thickness` wide inside `rect`, each corner rounded by its own radius (top-left, top-right, bottom-right,
    /// bottom-left; its inside by the radius less the thickness): `ring` when they are all alike, else each rounded corner a
    /// ring's corner through a clip of its own and the sides plain between them (`rect_corners`). Inside a matrix, or
    /// where the corners' squares would meet, its top-left radius all round, as before.
    pub fn ring_corners(&mut self, rect: Rect, rgba: u32, thickness: f32, radii: Corners, scale: f32) {
        if thickness <= 0.0 {
            return;
        }
        if self.round_shapes && !radii.iter().all(|&r| r == radii[0]) && !rect.is_empty() && rgba & 0xFF != 0 {
            let r = fit_corners(radii, rect.w, rect.h);
            self.shape(rect, rgba, Shape { rx: r, ry: r, widths: [thickness; 4], ..Shape::default() }, 0);
            return;
        }
        if radii.iter().all(|&r| r == radii[0]) || self.has_matrix() || rect.is_empty() || rgba & 0xFF == 0 {
            self.ring(rect, rgba, thickness, radii[0]);
            return;
        }
        let r = fit_corners(radii, rect.w, rect.h);
        let Some(b) = corner_boxes(r, [thickness; 4], rect, scale) else {
            self.ring(rect, rgba, thickness, radii[0]);
            return;
        };
        for (corner, at) in corner_squares(rect, b).into_iter().enumerate() {
            if r[corner] > 0.0 {
                self.push_clip(at.0);
                self.ring(at.1, rgba, thickness, r[corner]);
                self.pop_clip();
            }
        }
        // The sides between the rounded corners' squares; a square corner belongs to the top and bottom sides.
        let (x, y, w, h, t) = (rect.x, rect.y, rect.w, rect.h, thickness.min(rect.w / 2.0).min(rect.h / 2.0));
        self.rect(Rect::new(x + b[0], y, w - b[0] - b[1], t), rgba, 0.0, None);
        self.rect(Rect::new(x + b[3], y + h - t, w - b[3] - b[2], t), rgba, 0.0, None);
        let (from_left, to_left) = (if b[0] > 0.0 { b[0] } else { t }, if b[3] > 0.0 { b[3] } else { t });
        let (from_right, to_right) = (if b[1] > 0.0 { b[1] } else { t }, if b[2] > 0.0 { b[2] } else { t });
        self.rect(Rect::new(x, y + from_left, t, h - from_left - to_left), rgba, 0.0, None);
        self.rect(Rect::new(x + w - t, y + from_right, t, h - from_right - to_right), rgba, 0.0, None);
    }

    /// The ring a box's border of `widths` (top, right, bottom, left) makes, its outer corners rounded by `rx` across and
    /// `ry` down (its inner ones by those less the widths beside them). Without the renderer's shapes, its sides square.
    pub fn ring_widths(&mut self, rect: Rect, rgba: u32, widths: [f32; 4], rx: Corners, ry: Corners, scale: f32) {
        if rx == ry && widths.iter().all(|&w| w == widths[0]) {
            self.ring_corners(rect, rgba, widths[0], rx, scale);
        } else if self.round_shapes {
            self.shape(rect, rgba, Shape { rx, ry, widths, ..Shape::default() }, 0);
        } else {
            let [top, right, bottom, left] = widths;
            let Rect { x, y, w, h } = rect;
            let tall = (h - top - bottom).max(0.0);
            self.rect(Rect::new(x, y, w, top), rgba, 0.0, None);
            self.rect(Rect::new(x, y + h - bottom, w, bottom), rgba, 0.0, None);
            self.rect(Rect::new(x, y + top, left, tall), rgba, 0.0, None);
            self.rect(Rect::new(x + w - right, y + top, right, tall), rgba, 0.0, None);
        }
    }

    /// Clips what follows to `rect`, its corners rounded by `radii` (top-left, top-right, bottom-right, bottom-left), as
    /// `overflow: hidden` clips a box with rounded corners. The rectangle is a clip; what is drawn within reach of a rounded
    /// corner (in the square it is rounded in) goes through a mask layer whose mask is the rounded rectangle
    /// (`push_mask_layer`, antialiased as Chromium's), in an isolated layer (one picture multiplied by the mask once, as a
    /// clip-path's). The mask opens when something reaches a corner and closes when something does not: the rest is drawn
    /// as it would be (subpixel text, no target). Whether it is a rounded clip: `pop_rounded_clip` closes it.
    pub fn push_rounded_clip(&mut self, rect: Rect, radii: Corners, scale: f32) -> bool {
        if !radii.iter().any(|&r| r > 0.0) || rect.is_empty() {
            self.push_clip(rect);
            return false;
        }
        self.push_scissor(rect);
        let r = fit_corners(radii, rect.w, rect.h);
        let s = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
        // Each corner's square, a device pixel larger than its radius (its antialiased edge); a square corner has none.
        let b = r.map(|v| if v > 0.0 { (v * s).ceil() / s + 1.0 / s } else { 0.0 });
        let squares = corner_squares(rect, b).map(|(square, _)| self.on_screen(square));
        let (clip, matrix) = (self.current, self.current_matrix);
        // Where the renderer cuts rounded clips and nothing turns this one (no matrix, or one that only moves it: its
        // rectangle on screen then): its corners go with its clip, unless the clip it is pushed in has corners of its own
        // and neither of the two holds the other (one clip carries one shape: that one is then masked, as before).
        let mut shader = false;
        if self.round_clips && !self.is_turned() {
            let (at, rect) = (clip as usize, self.on_screen(rect));
            let (outer, inner) = (self.clip_rounds[at], ClipRound { rect, radii: r });
            if !outer.is_round() || outer.holds(&rect, s) {
                // None around it, or what it lets through lies inside the curves of the one around it: its own corners
                // are all there is to cut.
                self.clip_rounds[at] = inner;
                shader = true;
            } else if outer == inner || inner.holds(&outer.rect, s) {
                // The one around it cuts all this one would (the same box, as panels nested in panels are): nothing
                // more to do, and nothing to close.
                return false;
            } else if same_box(&outer.rect, &rect, s) {
                // The same box rounded twice, by other radii (VS Code's editor part: 7 pixels, then 8 inside): what both
                // let through is that box with the larger radius at each corner (each corner's curve cuts on its own),
                // one shape the renderer cuts. Masked, it was two layers of the editor's size at each blink of the caret.
                let most = std::array::from_fn(|c| outer.radii[c].max(r[c]));
                self.clip_rounds[at] = ClipRound { rect, radii: fit_corners(most, rect.w, rect.h) };
                shader = true;
            } else if self.mask_budget == 0 {
                // The frame's masks spent: its own corners cut by the renderer, the ones around it no longer (they were
                // the mask's to keep). Before, none was cut and what it held was drawn square: Lunar Client's round
                // status dots, past the 32 masks its launch button and cards had taken, poking out of their cards'
                // rounded corners.
                self.clip_rounds[at] = inner;
                shader = true;
            }
        }
        if trace_masks() && !shader {
            let why = if !self.round_clips {
                "the renderer cuts no rounded clip"
            } else if self.is_turned() {
                "a matrix turns it"
            } else {
                "the clip around it has corners of its own, and neither holds the other"
            };
            eprintln!("[mask] rounded clip {rect:?} radii {r:?}, around {:?}: masked where something reaches its corners ({why})", self.clip_rounds[clip.max(0) as usize]);
        }
        self.next_rounded += 1;
        let slanted = self.slants(&rect);
        self.rounded.push(Rounded { id: self.next_rounded, rect, radii, radii_y: None, scale, squares, clip, matrix, open: false, shader, slanted });
        true
    }

    /// `push_rounded_clip` with each corner's vertical radius too (`ry`; elliptical corners, both fitted to the box
    /// already): its mask one shape where the renderer draws them, its corners' zones as wide and as high as their
    /// radii. Elsewhere, or when they are the horizontal ones, `push_rounded_clip` by the horizontal radii.
    pub fn push_rounded_clip_xy(&mut self, rect: Rect, rx: Corners, ry: Corners, scale: f32) -> bool {
        let oval = self.round_shapes && rx != ry && rx.iter().chain(&ry).all(|v| v.is_finite() && *v >= 0.0);
        if !oval || rect.is_empty() || !(0..4).any(|c| rx[c] > 0.0 && ry[c] > 0.0) {
            return self.push_rounded_clip(rect, rx, scale);
        }
        self.push_scissor(rect);
        let s = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
        // Each corner's zone, a device pixel larger than its radii (its antialiased edge); a square corner has none.
        let grow = |v: f32| (v * s).ceil() / s + 1.0 / s;
        let zone = |c: usize| if rx[c] > 0.0 && ry[c] > 0.0 { (grow(rx[c]).min(rect.w), grow(ry[c]).min(rect.h)) } else { (0.0, 0.0) };
        let (z0, z1, z2, z3) = (zone(0), zone(1), zone(2), zone(3));
        let squares = [
            Rect::new(rect.x, rect.y, z0.0, z0.1),
            Rect::new(rect.right() - z1.0, rect.y, z1.0, z1.1),
            Rect::new(rect.right() - z2.0, rect.bottom() - z2.1, z2.0, z2.1),
            Rect::new(rect.x, rect.bottom() - z3.1, z3.0, z3.1),
        ]
        .map(|zone| self.on_screen(zone));
        let (clip, matrix) = (self.current, self.current_matrix);
        if trace_masks() {
            eprintln!("[mask] rounded clip {rect:?} radii {rx:?} by {ry:?}: masked where something reaches its corners (elliptical)");
        }
        self.next_rounded += 1;
        let slanted = self.slants(&rect);
        self.rounded.push(Rounded { id: self.next_rounded, rect, radii: rx, radii_y: Some(ry), scale, squares, clip, matrix, open: false, shader: false, slanted });
        true
    }

    /// `rect_corners` with each corner's vertical radius too (`ry`: CSS's elliptical corners, both fitted to the box
    /// already): one shape where the renderer draws them; elsewhere, or when they are the horizontal ones,
    /// `rect_corners` by the horizontal radii.
    pub fn rect_corners_xy(&mut self, rect: Rect, rgba: u32, rx: Corners, ry: Corners, scale: f32) {
        if self.round_shapes && rx != ry {
            self.shape(rect, rgba, Shape { rx, ry, ..Shape::default() }, 0);
        } else {
            self.rect_corners(rect, rgba, rx, scale);
        }
    }

    /// `ring_corners` with each corner's vertical radius too, as `rect_corners_xy`.
    pub fn ring_corners_xy(&mut self, rect: Rect, rgba: u32, thickness: f32, rx: Corners, ry: Corners, scale: f32) {
        if thickness > 0.0 && self.round_shapes && rx != ry {
            self.shape(rect, rgba, Shape { rx, ry, widths: [thickness; 4], ..Shape::default() }, 0);
        } else {
            self.ring_corners(rect, rgba, thickness, rx, scale);
        }
    }

    /// Closes what `push_rounded_clip` opened (`rounded`: it was a rounded clip): its mask when it is open and nothing is
    /// open inside it (else at the next item drawn, or when the layer open inside it closes), then its clip.
    pub fn pop_rounded_clip(&mut self, rounded: bool) {
        if rounded {
            self.pop_shape();
        }
        self.pop_clip();
    }

    /// Takes the last clip with a shape off, its mask closed when it is open and nothing is open inside it.
    fn pop_shape(&mut self) {
        if let Some(l) = self.rounded.pop()
            && l.open
            && self.open.last() == Some(&Some(l.id))
        {
            self.close_top_mask();
        }
    }

    /// Closes every rounded clip's mask still open (at the list's end).
    pub fn close_masks(&mut self) {
        while self.masks_open > 0 {
            match self.open.last() {
                Some(Some(_)) => self.close_top_mask(),
                // A mask under a layer still open: that layer first.
                Some(None) => self.pop_layer(),
                None => break,
            }
        }
    }

    /// Before drawing over `bounds` (on screen; None: not known, a layer's), the masks of the rounded clips whose corners'
    /// squares it meets opened, and those on top it does not need closed (a mask of a clip popped already among them).
    /// Masks close only from the top: one under a layer still open stays open (it only masks more than needed).
    /// What lies wholly inside a clip's curves needs no mask of it though it is in a corner's square (`Rounded::holds`),
    /// where no matrix turns the clip or what is drawn (the screen is then the clip's own space). A clip whose corners the
    /// renderer cuts (`round_clips`) needs a mask only for what a matrix turns. One whose sides are not upright on screen
    /// needs it for all that goes past its shape (`stays_in`), then keeps it open for what follows in it.
    fn reach(&mut self, bounds: Option<(Rect, Rect)>) {
        if self.masking {
            return;
        }
        let straight = self.current_matrix < 0;
        // (A matrix that only moves what is drawn leaves it to the renderer's cut: `round_clips`.)
        let unturned = !self.is_turned();
        // (What a clip out of sight holds draws nothing: a row of turned pictures, most of them past the window's edge, spent
        // the masks of those in it. react.dev's.)
        let held = self.raw_clips.is_some();
        let seen = |clips: &[Rect], l: &Rounded| held || usize::try_from(l.clip).ok().and_then(|at| clips.get(at)).is_none_or(|c| !c.is_empty());
        let (drawn, bounds) = (bounds.map(|b| b.1), bounds.map(|b| b.0));
        let needs = |list: &DrawList, l: &Rounded| {
            let clips = &list.clips;
            if l.slanted {
                let near = bounds.is_none_or(|b| !b.is_empty() && usize::try_from(l.clip).ok().and_then(|at| clips.get(at)).is_none_or(|c| held || overlaps(c, &b)));
                return seen(clips, l) && near && (l.open || drawn.is_none_or(|d| !list.stays_in(l, &d)));
            }
            !(l.shader && unturned)
                && seen(clips, l)
                && bounds.is_none_or(|b| l.squares.iter().any(|s| s.w > 0.0 && s.h > 0.0 && overlaps(s, &b)) && !(straight && l.matrix < 0 && l.holds(&b)))
        };
        while let Some(&Some(id)) = self.open.last() {
            if self.rounded.iter().find(|l| l.id == id).is_some_and(|l| needs(self, l)) {
                break;
            }
            self.close_top_mask();
        }
        for level in 0..self.rounded.len() {
            if !self.rounded[level].open && needs(self, &self.rounded[level]) {
                if trace_masks() {
                    let l = &self.rounded[level];
                    eprintln!(
                        "[mask] rounded clip {:?} radii {:?}{} opened for {bounds:?}: {}",
                        l.rect,
                        l.radii,
                        if l.radii_y.is_some() { " (elliptical)" } else { "" },
                        if !l.shader { "its corners are not the renderer's to cut" } else { "a matrix turns what is drawn" }
                    );
                }
                self.open_mask(level);
            }
        }
    }

    /// Whether a rectangle of the current space lies wholly within the shape of the clip `l`, in the space `l` was pushed in.
    /// (Seen in depth, only what is on the clip's own plane is known to.)
    fn stays_in(&self, l: &Rounded, r: &Rect) -> bool {
        let within = |r: &Rect| {
            const SLACK: f32 = 0.01;
            let e = &l.rect;
            r.x >= e.x - SLACK && r.y >= e.y - SLACK && r.right() <= e.right() + SLACK && r.bottom() <= e.bottom() + SLACK && l.holds(r)
        };
        if self.current_matrix == l.matrix {
            return within(r);
        }
        let plain = |matrix: i32| match usize::try_from(matrix) {
            Ok(at) => self.matrices.get(at).filter(|_| self.tilt(at as u32 + 1).is_none()).copied(),
            Err(_) => Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        };
        let (Some(from), Some(to)) = (plain(self.current_matrix), plain(l.matrix)) else { return false };
        let [a, b, c, d, e, f] = to.map(f64::from);
        let area = a * d - b * c;
        if !(area.abs() > 1e-9) {
            return false;
        }
        let from = from.map(f64::from);
        [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())].iter().all(|&(x, y)| {
            let (x, y) = (f64::from(x), f64::from(y));
            let (sx, sy) = (from[0] * x + from[2] * y + from[4] - e, from[1] * x + from[3] * y + from[5] - f);
            within(&Rect::new(((d * sx - c * sy) / area) as f32, ((a * sy - b * sx) / area) as f32, 0.0, 0.0))
        })
    }

    /// Opens a rounded clip's mask, in the clip and matrix it was pushed in: its rounded rectangle in white, then what
    /// follows one picture multiplied by it.
    fn open_mask(&mut self, level: usize) {
        let l = self.rounded[level].clone();
        // Its size on screen in device pixels (in the matrix it was pushed in): a small one from its own budget.
        let (matrix_now, s) = (self.current_matrix, self.pixel_scale);
        self.current_matrix = l.matrix;
        let on_screen = self.on_screen(l.rect);
        self.current_matrix = matrix_now;
        if on_screen.w * on_screen.h * s * s <= SMALL_MASK_PIXELS && self.small_mask_budget > 0 {
            self.small_mask_budget -= 1;
        } else if self.mask_budget > 0 {
            self.mask_budget -= 1;
        } else {
            if trace_masks() {
                eprintln!("[mask] rounded clip {:?}: the frame's masks spent, drawn square", l.rect);
            }
            return;
        }
        self.masking = true;
        let (clip, matrix) = (self.current, self.current_matrix);
        (self.current, self.current_matrix) = (l.clip, l.matrix);
        self.push_mask_layer();
        match l.radii_y {
            Some(ry) => self.rect_corners_xy(l.rect, 0xFFFF_FFFF, l.radii, ry, l.scale),
            None => self.rect_corners(l.rect, 0xFFFF_FFFF, l.radii, l.scale),
        }
        self.begin_masked_content();
        self.push_isolated_layer(1.0, None);
        (self.current, self.current_matrix) = (clip, matrix);
        self.rounded[level].open = true;
        self.open.push(Some(l.id));
        self.masks_open += 1;
        self.masking = false;
    }

    /// Closes the mask on top of the open layers (its two layers).
    fn close_top_mask(&mut self) {
        let Some(Some(id)) = self.open.pop() else { return };
        self.masking = true;
        self.pop_layer();
        self.pop_layer();
        self.masking = false;
        self.masks_open -= 1;
        if let Some(l) = self.rounded.iter_mut().find(|l| l.id == id) {
            l.open = false;
        }
    }

    pub fn image(&mut self, texture: u32, rect: Rect, uv: Rect, tint: u32) {
        if self.image_as_shape(texture, rect, uv, tint) {
            return;
        }
        if let Some(item) = self.push(ItemKind::Image, rect, tint) {
            item.texture = texture;
            item.uv = uv;
        }
    }

    /// A picture that fills the rounded box it is clipped to, where the renderer does not cut that clip itself (a matrix turns
    /// the box): one shape of the box's corners that shows the picture (`cut_shape`), no mask. Whether it was drawn so.
    /// (A ring of 90 turned bars, each a gradient in rounded corners, opened 90 masks a frame, two targets each: 5 of the 11%
    /// of the graphics card a page took. Past the frame's masks, the corners were drawn square.)
    fn image_as_shape(&mut self, texture: u32, rect: Rect, uv: Rect, tint: u32) -> bool {
        const SLACK: f32 = 0.01;
        if !self.cut_shapes || self.masking || self.current_matrix < 0 {
            return false;
        }
        let covers = |a: &Rect, b: &Rect| a.x <= b.x + SLACK && a.y <= b.y + SLACK && a.right() >= b.right() - SLACK && a.bottom() >= b.bottom() - SLACK;
        // (The plain clips of its own space around it, `slanted`: they cut nothing of it.)
        let mut found = None;
        for (level, l) in self.rounded.iter().enumerate().rev() {
            if l.matrix != self.current_matrix {
                break;
            }
            if l.radii.iter().any(|&r| r > 0.0) {
                found = (covers(&rect, &l.rect) && !(l.shader && !self.is_turned())).then_some(level);
                break;
            }
            if !covers(&l.rect, &rect) {
                break;
            }
        }
        let Some(level) = found else { return false };
        let mut l = self.rounded.remove(level);
        let (rx, ry) = match l.radii_y {
            Some(ry) => (l.radii, ry),
            None => {
                let r = fit_corners(l.radii, l.rect.w, l.rect.h);
                (r, r)
            }
        };
        // (Its own mask, when what is before it needed one, is closed as a clip's that is no more: opened again for what
        // needs it after.)
        self.cut_shape_xy(l.rect, tint, rx, ry, [0.0; 4], Rect::default(), Some((texture, rect, uv)));
        l.open = self.open.contains(&Some(l.id));
        self.rounded.insert(level, l);
        true
    }

    /// `image`, of a texture premultiplied by its alpha (another process's picture, `view_pages.rs`): laid over what is under
    /// it as a layer's picture is, `tint` an opaque colour it is multiplied by. (As any image, what is half there in it was
    /// drawn darker: a grey edge around each letter.) Not through a matrix, which such a picture is never drawn in.
    pub fn picture(&mut self, texture: u32, rect: Rect, uv: Rect, tint: u32) {
        if let Some(item) = self.push(ItemKind::Image, rect, tint) {
            item.texture = texture;
            item.uv = uv;
            item.thickness = PREMULTIPLIED;
        }
    }

    pub fn glyph(&mut self, texture: u32, rect: Rect, uv: Rect, rgba: u32) {
        if let Some(item) = self.push(ItemKind::Glyph, rect, rgba) {
            item.texture = texture;
            item.uv = uv;
        }
    }
}

/// Whether LILY_TRACE_MASKS asks for each rounded clip the renderer cannot cut, and each mask opened, on the error output:
/// which clip, and why (a mask is a layer's target, and its clear, at each frame drawing it).
fn trace_masks() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LILY_TRACE_MASKS").is_some())
}

/// The map of a plane seen in depth: x, y and w of a point (x, y, 1), by rows.
pub type Tilt = [[f64; 3]; 3];

/// What is nearer to the eye than this (a plane's w) is not drawn: at 0 it is at the eye.
pub const NEAREST: f64 = 1.0 / 1024.0;

/// What undoes a map, to be divided by its last row (1 over the plane's own w there); none for a plane seen from its edge.
pub fn undone(m: &Tilt) -> Option<Tilt> {
    let minor = |r: usize, c: usize| {
        let (r0, r1, c0, c1) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
    let out: Tilt = std::array::from_fn(|r| std::array::from_fn(|c| minor(c, r) / det));
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}

/// Moves what a list's `matrices` of the indices `range`, and their `tilts`, draw by (`dx`, `dy`).
pub(crate) fn move_matrices(matrices: &mut [[f32; 6]], tilts: &mut [(u32, Tilt)], range: std::ops::Range<usize>, (dx, dy): (f32, f32)) {
    for m in &mut matrices[range.clone()] {
        (m[4], m[5]) = (m[4] + dx, m[5] + dy);
    }
    for (_, [x, y, w]) in tilts.iter_mut().filter(|(at, _)| range.contains(&(*at as usize - 1))) {
        for k in 0..3 {
            (x[k], y[k]) = (x[k] + f64::from(dx) * w[k], y[k] + f64::from(dy) * w[k]);
        }
    }
}

/// `next` applied first, then `map`.
pub(crate) fn composed(map: &Tilt, next: &Tilt) -> Tilt {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| map[r][k] * next[k][c]).sum()))
}

/// The corners of a rectangle (`[left, top, right, bottom]`) as `rows` draw it, the last of them its w: each point divided by
/// it, less what is behind the eye (`NEAREST`): a polygon of up to five points, their count.
pub(crate) fn drawn_corners<const N: usize>(rows: &[[f64; 3]; N], [x0, y0, x1, y1]: [f64; 4]) -> ([[f64; N]; 5], usize) {
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| rows.map(|row| row[0] * x + row[1] * y + row[2]));
    let (mut out, mut count) = ([[0.0; N]; 5], 0);
    let mut add = |point: [f64; N]| {
        if count < out.len() {
            out[count] = point.map(|v| v / point[N - 1]);
            count += 1;
        }
    };
    for (at, corner) in corners.iter().enumerate() {
        let next = &corners[(at + 1) % 4];
        let (w, v) = (corner[N - 1] - NEAREST, next[N - 1] - NEAREST);
        if w >= 0.0 {
            add(*corner);
        }
        if (w >= 0.0) != (v >= 0.0) {
            let k = w / (w - v);
            add(std::array::from_fn(|i| corner[i] + (next[i] - corner[i]) * k));
        }
    }
    (out, count)
}

/// The translation of a matrix (`[m11, m12, m21, m22, m31, m32]`) that only moves what it draws: none when it turns,
/// scales or flips it (within a ten-thousandth, what `is_turned` allows).
pub fn translation_of(m: &[f32; 6]) -> Option<(f32, f32)> {
    let moves_only = (m[0] - 1.0).abs() <= 1e-4 && m[1].abs() <= 1e-4 && m[2].abs() <= 1e-4 && (m[3] - 1.0).abs() <= 1e-4;
    moves_only.then_some((m[4], m[5]))
}

/// Whether two rectangles are the same box, within half a device pixel at `scale` on each side.
fn same_box(a: &Rect, b: &Rect, scale: f32) -> bool {
    let near = |p: f32, q: f32| (p - q).abs() <= 0.5 / scale;
    near(a.x, b.x) && near(a.y, b.y) && near(a.right(), b.right()) && near(a.bottom(), b.bottom())
}

/// Whether two rectangles share some area.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// A box's corner radii: top-left, top-right, bottom-right, bottom-left.
pub type Corners = [f32; 4];

/// Radii scaled down together until each side holds the two on it (CSS Backgrounds 3 §5.5: f = min(side / sum)); none
/// negative nor out of any float.
pub fn fit_corners(radii: Corners, width: f32, height: f32) -> Corners {
    let r = radii.map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
    let mut f = 1.0f32;
    for (side, a, b) in [(width, r[0], r[1]), (height, r[1], r[2]), (width, r[3], r[2]), (height, r[0], r[3])] {
        if a + b > 0.0 && side.max(0.0) < (a + b) {
            f = f.min(side.max(0.0) / (a + b));
        }
    }
    if f < 1.0 { r.map(|v| v * f) } else { r }
}

/// `fit_corners` for corners with a radius each way (`rx` across, `ry` down): scaled down together until each side
/// holds the two on it, the top and bottom by the radii across, the left and right by the radii down (§5.5).
pub fn fit_corners_xy(rx: Corners, ry: Corners, width: f32, height: f32) -> (Corners, Corners) {
    let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let (x, y) = (rx.map(clean), ry.map(clean));
    let mut f = 1.0f32;
    for (side, a, b) in [(width, x[0], x[1]), (width, x[3], x[2]), (height, y[0], y[3]), (height, y[1], y[2])] {
        if a + b > 0.0 && side.max(0.0) < (a + b) {
            f = f.min(side.max(0.0) / (a + b));
        }
    }
    if f < 1.0 { (x.map(|v| v * f), y.map(|v| v * f)) } else { (x, y) }
}

/// The squares a box's rounded corners are drawn in (`rect_corners`, `ring_corners`): each the larger of its radius and
/// `least` (a ring's thickness), on whole device pixels; 0 for a square corner. None when two on a side would overlap (a
/// thick ring on a small box).
fn corner_boxes(r: Corners, least: [f32; 4], rect: Rect, scale: f32) -> Option<Corners> {
    let s = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    let mut b = [0.0f32; 4];
    for i in 0..4 {
        if r[i] > 0.0 {
            b[i] = (r[i].max(least[i]) * s - 1e-3).ceil() / s;
        }
    }
    let fits = |a: f32, c: f32, side: f32| a + c <= side + 1e-3;
    // Opposite corners' squares meet when they pass each other both ways (radii of 90 and 90 across a box of 100).
    let apart = |a: f32, c: f32| fits(a, c, rect.w) || fits(a, c, rect.h);
    (fits(b[0], b[1], rect.w)
        && fits(b[3], b[2], rect.w)
        && fits(b[0], b[3], rect.h)
        && fits(b[1], b[2], rect.h)
        && apart(b[0], b[2])
        && apart(b[1], b[3]))
    .then_some(b)
}

/// Each corner's square (its clip) and the item seen through it: a square twice as large from the same corner, rounded
/// all round by that corner's radius (its other corners outside the clip).
fn corner_squares(rect: Rect, b: Corners) -> [(Rect, Rect); 4] {
    let (x, y, right, bottom) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
    [
        (Rect::new(x, y, b[0], b[0]), Rect::new(x, y, 2.0 * b[0], 2.0 * b[0])),
        (Rect::new(right - b[1], y, b[1], b[1]), Rect::new(right - 2.0 * b[1], y, 2.0 * b[1], 2.0 * b[1])),
        (Rect::new(right - b[2], bottom - b[2], b[2], b[2]), Rect::new(right - 2.0 * b[2], bottom - 2.0 * b[2], 2.0 * b[2], 2.0 * b[2])),
        (Rect::new(x, bottom - b[3], b[3], b[3]), Rect::new(x, bottom - 2.0 * b[3], 2.0 * b[3], 2.0 * b[3])),
    ]
}

/// A rectangle on whole device pixels, as Chromium paints backgrounds and borders (the C# `SnapToPixels`): halves go up,
/// as LayoutUnit rounds (to even would take 816.5 to 816, a pixel short).
pub fn snap(rect: Rect, scale: f32) -> Rect {
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let half_up = |v: f32| (v + 0.5).floor();
    let left = half_up(rect.x * s);
    let top = half_up(rect.y * s);
    let right = half_up((rect.x + rect.w) * s);
    let bottom = half_up((rect.y + rect.h) * s);
    Rect::new(left / s, top / s, (right - left) / s, (bottom - top) / s)
}

/// `MathF.Round`: halves to even, as the C# host rounds (Rust's `round` rounds them away from zero).
pub fn round(v: f32) -> f32 {
    v.round_ties_even()
}

/// A half rounded up (towards the bottom of the page), as Chromium snaps a layout position to a pixel
/// (`LayoutUnit::Round`): 12.5 is 13 and 13.5 is 14, where `round` gives 12 and 14.
pub fn round_half_up(v: f32) -> f32 {
    (v + 0.5).floor()
}

/// `round_half_up` to a pixel of a screen that has `screen` of them a CSS pixel.
pub fn round_half_up_on(v: f32, screen: f32) -> f32 {
    round_half_up(v * screen) / screen
}

/// `a · b` (System.Numerics' Matrix3x2 product): `a` applied first, then `b`.
pub fn multiply(a: &[f32; 6], b: &[f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the foot of a letter is drawn for its line's baseline, measured in Chromium 158 on macOS on 2026-12-21
    /// (20 px Arial, screenshots at a device pixel ratio of 1, then of 2).
    /// In a clip whose corners are ovals, each shape is the one it was added as, not the clip's mask, which opens with the first.
    #[test]
    fn a_shape_in_an_oval_clip_keeps_its_own() {
        let add: [(&str, fn(&mut DrawList)); 2] = [
            ("ring", |l| l.shape(Rect::new(0.0, 0.0, 180.0, 120.0), 0xFF00_00FF, Shape { rx: [7.0; 4], ry: [5.0; 4], widths: [2.0; 4], ..Shape::default() }, 0)),
            ("cut", |l| l.cut_shape(Rect::new(0.0, 0.0, 180.0, 120.0), 0xFF00_00FF, [0.0; 4], [9.0, 9.0, 7.0, 7.0], Rect::default(), None)),
        ];
        for (name, add) in add {
            let mut list = DrawList::new();
            (list.round_shapes, list.cut_shapes) = (true, true);
            assert!(list.push_rounded_clip_xy(Rect::new(0.0, 0.0, 180.0, 120.0), [90.0; 4], [60.0; 4], 1.0), "{name}");
            add(&mut list);
            let item = list.items.iter().rev().find(|i| i.kind == ItemKind::Shape).unwrap();
            let own = list.shapes[item.texture as usize - 1];
            assert!(list.shapes.len() == 2 && list.items.iter().any(|i| i.kind == ItemKind::LayerMask), "{name}: the clip's mask, and it");
            assert!(own.widths[0] == 2.0 || own.cut[2] == 7.0, "{name}: {own:?}");
        }
    }

    #[test]
    fn what_an_opaque_picture_covers_is_not_drawn() {
        const S: (f32, f32) = (200.0, 100.0);
        let all = Rect::new(0.0, 0.0, 200.0, 100.0);
        let uv = Rect::new(0.0, 0.0, 1.0, 1.0);
        // Texture 7 is opaque, 8 is not.
        let left = |make: &dyn Fn(&mut DrawList)| {
            let mut list = DrawList::new();
            list.clear();
            make(&mut list);
            list.drop_covered(1.0, S, &|t| t == 7);
            list.items.iter().map(|i| (i.kind, i.texture)).collect::<Vec<_>>()
        };
        let (rect, image) = ((ItemKind::Rect, 0), |t| (ItemKind::Image, t));
        let under = |l: &mut DrawList| {
            l.image(8, all, uv, !0);
            l.rect(all, 0x11223344, 0.0, None);
        };
        // A photograph over all of it, or a colour; what is drawn after stays.
        assert_eq!(left(&|l| { under(l); l.image(7, all, uv, !0); l.rect(Rect::new(3.0, 3.0, 9.0, 9.0), 0xFF, 0.0, None) }), [image(7), rect]);
        assert_eq!(left(&|l| { under(l); l.rect(all, 0xFF, 0.0, None) }), [rect]);
        // Seen through, faint, with corners, turned, cut by a clip, or an edge within a pixel: nothing goes.
        let covers: [&dyn Fn(&mut DrawList); 6] = [
            &|l| l.image(8, all, uv, !0),
            &|l| l.image(7, all, uv, 0xFFFF_FFFE),
            &|l| l.rect(all, 0xFF, 6.0, None),
            &|l| { l.push_matrix([1.0, 0.1, 0.0, 1.0, 0.0, 0.0]); l.image(7, all, uv, !0); l.pop_matrix() },
            &|l| { l.push_clip(Rect::new(0.0, 0.0, 199.0, 100.0)); l.image(7, all, uv, !0); l.pop_clip() },
            &|l| l.image(7, Rect::new(0.5, 0.0, 200.0, 100.0), uv, !0),
        ];
        for (n, cover) in covers.iter().enumerate() {
            assert_eq!(left(&|l| { under(l); cover(l) }).len(), 3, "{n}");
        }
        // Half of it covered: what is wholly there goes, what goes past stays, a pixel from its edge too.
        let half = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert_eq!(left(&|l| { l.rect(Rect::new(10.0, 10.0, 50.0, 50.0), 0xFF, 0.0, None); l.image(7, half, uv, !0) }), [image(7)]);
        assert_eq!(left(&|l| { l.rect(Rect::new(10.0, 10.0, 90.0, 50.0), 0xFF, 0.0, None); l.image(7, half, uv, !0) }).len(), 2);
        // In a layer, a picture is no cover, and what is in one stays. A blend between the two reads what is under it.
        assert_eq!(left(&|l| { under(l); l.push_layer(0.5); l.image(7, all, uv, !0); l.pop_layer() }).len(), 5);
        assert_eq!(left(&|l| { l.push_layer(0.5); l.rect(all, 0xFF, 0.0, None); l.pop_layer(); l.image(7, all, uv, !0) }).len(), 4);
        assert_eq!(left(&|l| { under(l); l.push_blend_layer(1.0, None, 1); l.rect(half, 0xFF, 0.0, None); l.pop_layer(); l.image(7, all, uv, !0) }).len(), 6);
    }

    #[test]
    fn a_baseline_is_drawn_on_a_pixel_of_the_screen() {
        for (baseline, one, two) in [(29.0, 29.0, 29.0), (29.1875, 29.0, 29.0), (29.25, 29.0, 29.5), (29.5, 30.0, 29.5), (29.6875, 30.0, 29.5), (29.75, 30.0, 30.0)] {
            assert_eq!(round_half_up_on(baseline, 1.0), one, "{baseline} at 1");
            assert_eq!(round_half_up_on(baseline, 2.0), two, "{baseline} at 2");
        }
    }

    // Edge 158 draws in grayscale the text of a group of opacity below 1, as that of a filtered layer (bs5-list-groups:
    // Bootstrap's .opacity-75 paragraphs had subpixel fringes here): a layer at an alpha below 1 says so to the text
    // drawn in it, nested layers too, until it is closed; a layer at 1 with no filter does not.
    #[test]
    fn text_in_a_translucent_layer_is_drawn_in_grayscale() {
        let mut list = DrawList::new();
        assert!(!list.in_filtered_layer());
        list.push_layer(1.0);
        assert!(!list.in_filtered_layer(), "an opaque group keeps its subpixel text");
        list.push_layer(0.75);
        assert!(list.in_filtered_layer(), "group opacity");
        list.push_layer(1.0);
        assert!(list.in_filtered_layer(), "inside it still");
        list.pop_layer();
        list.pop_layer();
        assert!(!list.in_filtered_layer(), "closed");
        list.pop_layer();
        list.push_layer_filtered(1.0, Some(&NodeFilter { ops: vec![FilterOp::colors(ColorMatrix::IDENTITY)] }));
        assert!(list.in_filtered_layer(), "a filter, an empty one included");
        list.pop_layer();
        assert!(!list.in_filtered_layer());
        list.clear();
        list.push_layer(0.5);
        list.clear();
        assert!(!list.in_filtered_layer(), "a list cleared forgets its layers");
    }

    // FrogUI's DrawListFilterTests (5e096178): a layer's matrix kept beside the list, its LayerBegin naming it.
    #[test]
    fn a_filtered_layer_names_its_matrix_and_an_identity_none() {
        let mut list = DrawList::new();
        let invert = ColorMatrix::linear(-1.0, 1.0);
        let filter = |m: ColorMatrix| NodeFilter { ops: vec![FilterOp::colors(m)] };
        list.push_layer_filtered(0.5, Some(&filter(invert)));
        list.pop_layer();
        list.push_layer_filtered(1.0, Some(&filter(ColorMatrix::IDENTITY)));
        list.pop_layer();
        list.push_layer(0.25);
        list.pop_layer();
        let begins: Vec<&Item> = list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).collect();
        assert_eq!(begins.iter().map(|i| i.texture).collect::<Vec<_>>(), [1, 0, 0]);
        assert_eq!(list.filters, [filter(invert)]);
        assert_eq!(invert.apply(0x0064FFFF), 0xFF9B00FF);
        list.clear();
        assert!(list.filters.is_empty());
    }

    /// Whether a point lies in a rounded rectangle whose corners have these radii (top-left, top-right, bottom-right,
    /// bottom-left), by the corners' circles.
    fn in_rounded(r: Rect, radii: Corners, x: f32, y: f32) -> bool {
        if !(x >= r.x && x < r.right() && y >= r.y && y < r.bottom()) {
            return false;
        }
        let k = fit_corners(radii, r.w, r.h);
        let centres = [(r.x + k[0], r.y + k[0]), (r.right() - k[1], r.y + k[1]), (r.right() - k[2], r.bottom() - k[2]), (r.x + k[3], r.bottom() - k[3])];
        for (i, &(cx, cy)) in centres.iter().enumerate() {
            let left = i == 0 || i == 3;
            let outside_x = if left { x < cx } else { x > cx };
            let outside_y = if i < 2 { y < cy } else { y > cy };
            if k[i] > 0.0 && outside_x && outside_y && (x - cx).hypot(y - cy) > k[i] {
                return false;
            }
        }
        true
    }

    /// Whether an item covers a point as the UI shader draws it (an item rounds its top corners by `radius` and its bottom
    /// ones by `bottom_radius`, a ring hollow inside), within its clip.
    fn covers(list: &DrawList, item: &Item, x: f32, y: f32) -> bool {
        if item.clip >= 0 && !list.clips[item.clip as usize].contains(x, y) {
            return false;
        }
        let r = item.rect;
        let (top, bottom) = (item.radius.min(r.w / 2.0).min(r.h / 2.0), item.bottom_radius.min(r.w / 2.0).min(r.h / 2.0));
        let outer = in_rounded(r, [top, top, bottom, bottom], x, y);
        match item.kind {
            ItemKind::Rect => outer,
            ItemKind::Ring => {
                let t = item.thickness;
                let inner = Rect::new(r.x + t, r.y + t, r.w - 2.0 * t, r.h - 2.0 * t);
                outer && !(inner.w > 0.0 && inner.h > 0.0 && in_rounded(inner, [(top - t).max(0.0), (top - t).max(0.0), (bottom - t).max(0.0), (bottom - t).max(0.0)], x, y))
            }
            _ => false,
        }
    }

    /// How many of the list's items cover each pixel's centre of `area`, against whether `shape` holds it; pixels within
    /// a pixel of a curve (antialiased) left out. Fails on any pixel covered twice, or covered where it should not be,
    /// or not where it should.
    fn check(list: &DrawList, area: Rect, shape: &dyn Fn(f32, f32) -> bool, curves: &dyn Fn(f32, f32) -> bool) {
        let mut y = area.y + 0.5;
        while y < area.bottom() {
            let mut x = area.x + 0.5;
            while x < area.right() {
                let n = list.items.iter().filter(|i| covers(list, i, x, y)).count();
                assert!(n <= 1, "({x}, {y}) drawn {n} times");
                if !curves(x, y) {
                    assert_eq!(n == 1, shape(x, y), "({x}, {y}): drawn {n}, in the shape {}", shape(x, y));
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }

    /// Near one of a box's rounded corners' curves (where antialiasing decides).
    fn near_curve(r: Rect, radii: Corners, x: f32, y: f32) -> bool {
        let k = fit_corners(radii, r.w, r.h);
        let centres = [(r.x + k[0], r.y + k[0]), (r.right() - k[1], r.y + k[1]), (r.right() - k[2], r.bottom() - k[2]), (r.x + k[3], r.bottom() - k[3])];
        centres.iter().zip(k).any(|(&(cx, cy), radius)| radius > 0.0 && ((x - cx).hypot(y - cy) - radius).abs() < 1.0)
    }

    #[test]
    fn a_rectangle_takes_each_corners_own_radius_and_is_drawn_once_everywhere() {
        for (radii, w, h) in [
            ([0.0, 16.0, 16.0, 0.0], 120.0, 70.0),
            ([16.0, 0.0, 0.0, 16.0], 120.0, 70.0),
            ([8.0, 0.0, 0.0, 8.0], 48.0, 300.0),
            ([3.0, 9.0, 27.0, 5.5], 60.0, 50.0),
            ([100.0, 0.0, 0.0, 100.0], 150.0, 200.0),
            ([500.0, 0.0, 30.0, 0.0], 80.0, 40.0),
        ] {
            let mut list = DrawList::new();
            let rect = Rect::new(10.0, 20.0, w, h);
            list.rect_corners(rect, 0x3366_9980, radii, 1.0);
            let area = Rect::new(0.0, 0.0, w + 20.0, h + 40.0);
            check(&list, area, &|x, y| in_rounded(rect, radii, x, y), &|x, y| near_curve(rect, radii, x, y));
            // Its clips end where the list began.
            assert_eq!(list.current_clip_index(), -1);
        }
        // Corners alike two by two (the top ones, the bottom ones): one item, as always.
        let mut list = DrawList::new();
        list.rect_corners(Rect::new(0.0, 0.0, 50.0, 30.0), 0xFF, [6.0, 6.0, 2.0, 2.0], 1.0);
        assert_eq!(list.items.len(), 1);
        assert_eq!((list.items[0].radius, list.items[0].bottom_radius), (6.0, 2.0));
        assert!(list.clips.is_empty());
        // Opposite corners whose squares would overlap (90 and 90 across 100): one item, nothing drawn twice.
        let mut list = DrawList::new();
        list.rect_corners(Rect::new(0.0, 0.0, 100.0, 100.0), 0xFF, [90.0, 10.0, 90.0, 10.0], 1.0);
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn a_ring_takes_each_corners_own_radius_and_is_drawn_once_everywhere() {
        for (radii, t, w, h) in [
            ([0.0, 16.0, 16.0, 0.0], 2.0, 120.0, 70.0),
            ([16.0, 0.0, 0.0, 16.0], 2.0, 120.0, 70.0),
            ([8.0, 0.0, 0.0, 8.0], 1.0, 48.0, 300.0),
            ([4.0, 12.0, 0.0, 20.0], 6.0, 90.0, 80.0),
            ([3.0, 0.0, 0.0, 0.0], 10.0, 60.0, 60.0),
        ] {
            let mut list = DrawList::new();
            let rect = Rect::new(10.0, 20.0, w, h);
            list.ring_corners(rect, 0x3366_9980, t, radii, 1.0);
            let inner = Rect::new(rect.x + t, rect.y + t, w - 2.0 * t, h - 2.0 * t);
            let inner_radii = fit_corners(radii, w, h).map(|r| (r - t).max(0.0));
            let shape = |x: f32, y: f32| in_rounded(rect, radii, x, y) && !in_rounded(inner, inner_radii, x, y);
            let curves = |x: f32, y: f32| near_curve(rect, radii, x, y) || near_curve(inner, inner_radii, x, y);
            check(&list, Rect::new(0.0, 0.0, w + 20.0, h + 40.0), &shape, &curves);
        }
        // Alike all round: one ring, as always.
        let mut list = DrawList::new();
        list.ring_corners(Rect::new(0.0, 0.0, 50.0, 30.0), 0xFF, 2.0, [5.0; 4], 1.0);
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn corners_at_a_scale_meet_on_device_pixels() {
        // At 1.5 device pixels a pixel, a corner's square is a whole number of device pixels.
        let mut list = DrawList::new();
        list.rect_corners(Rect::new(0.0, 0.0, 40.0, 20.0), 0xFF, [5.0, 0.0, 0.0, 5.0], 1.5);
        for clip in &list.clips {
            for v in [clip.x, clip.y, clip.w, clip.h] {
                assert!(((v * 1.5) - (v * 1.5).round()).abs() < 1e-3, "{clip:?}");
            }
        }
    }

    #[test]
    fn radii_too_large_for_their_sides_are_scaled_down_together() {
        assert_eq!(fit_corners([10.0, 10.0, 10.0, 10.0], 100.0, 100.0), [10.0; 4]);
        assert_eq!(fit_corners([100.0, 100.0, 0.0, 0.0], 100.0, 400.0), [50.0, 50.0, 0.0, 0.0]);
        assert_eq!(fit_corners([f32::NAN, -3.0, f32::INFINITY, 4.0], 10.0, 10.0), [0.0, 0.0, 0.0, 4.0]);
        let k = fit_corners([30.0, 10.0, 0.0, 30.0], 20.0, 100.0);
        assert!((k[0] + k[1] - 20.0).abs() < 1e-4 && (k[0] / k[1] - 3.0).abs() < 1e-4);
    }

    /// A page's own list put in another (`append_zoomed`): each thing drawn where it would be were its points all taken
    /// `s` times further from the corner given, its matrices, clips, shapes and filters its own still.
    #[test]
    fn a_zoomed_list_is_drawn_in_another_at_its_place() {
        let mut list = DrawList::new();
        list.push_clip(Rect::new(10.0, 10.0, 200.0, 100.0));
        list.rect(Rect::new(0.0, 0.0, 5.0, 5.0), 1, 0.0, None);
        list.push_matrix([1.0, 0.0, 0.0, 1.0, 3.0, 4.0]);
        list.pop_matrix();
        list.filters.push(NodeFilter::default());
        list.shapes.push(Shape::default());
        let mut page = list.for_zoomed();
        page.push_clip(Rect::new(0.0, 0.0, 80.0, 60.0));
        page.rect(Rect::new(4.0, 6.0, 10.0, 20.0), 2, 3.0, None);
        let turn = [0.0, 1.0, -1.0, 0.0, 7.0, 9.0];
        page.push_matrix(turn);
        page.rect(Rect::new(1.0, 2.0, 3.0, 4.0), 3, 0.0, None);
        page.pop_matrix();
        page.push_layer_filtered(0.5, Some(&NodeFilter::new([FilterOp::blur(2.0)])));
        page.pop_layer();
        page.pop_clip();
        let (s, at) = (1.5, (20.0, 30.0));
        list.append_zoomed(page, s, at);
        let there = |x: f32, y: f32| (x * s + at.0, y * s + at.1);
        let item = |rgba: u32| list.items.iter().find(|i| i.rgba == rgba).unwrap();
        let (plain, turned) = (item(2), item(3));
        assert_eq!((plain.rect, plain.radius), (Rect::new(26.0, 39.0, 15.0, 30.0), 4.5));
        assert_eq!(list.clips[plain.clip as usize], Rect::new(20.0, 30.0, 120.0, 80.0), "within the clip around it");
        let m = list.matrices[turned.matrix as usize - 1];
        for (x, y) in [(1.0f32, 2.0f32), (4.0, 6.0)] {
            // (Where the page's own list has the corner, then taken there.)
            let (own_x, own_y) = (x * turn[0] + y * turn[2] + turn[4], x * turn[1] + y * turn[3] + turn[5]);
            let (qx, qy) = there(x, y);
            let drawn = (qx * m[0] + qy * m[2] + m[4], qx * m[1] + qy * m[3] + m[5]);
            assert_eq!(drawn, there(own_x, own_y));
        }
        assert_eq!((turned.rect.x, turned.rect.y), there(1.0, 2.0));
        let layer = list.items.iter().find(|i| i.kind == ItemKind::LayerBegin).unwrap();
        assert_eq!((layer.texture, layer.thickness), (2, 0.5));
        assert_eq!(list.filters[1].ops[0].sigma, 3.0);
        assert!(list.has_layers);
    }

    /// The kinds of a list's items, layers as letters: B begin, M mask, E end, I an isolated begin, d anything drawn.
    fn marks(list: &DrawList) -> String {
        list.items
            .iter()
            .map(|i| match i.kind {
                ItemKind::LayerBegin if DrawList::is_isolated(i) => 'I',
                ItemKind::LayerBegin => 'B',
                ItemKind::LayerMask => 'M',
                ItemKind::LayerEnd => 'E',
                _ => 'd',
            })
            .collect()
    }

    #[test]
    fn a_rounded_clip_the_renderer_cuts_needs_no_mask() {
        let card = Rect::new(10.0, 20.0, 200.0, 120.0);
        let round = |list: &DrawList, item: usize| list.clip_rounds[list.items[item].clip as usize];
        let cutting = || DrawList { round_clips: true, ..DrawList::new() };
        // A band across a corner, a layer, text: drawn as they are, each with the clip's corners to cut.
        let mut list = cutting();
        assert!(list.push_rounded_clip(card, [12.0; 4], 1.0));
        list.rect(Rect::new(10.0, 20.0, 200.0, 32.0), 0x3B82_F6FF, 0.0, None);
        list.push_layer(0.5);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_layer();
        list.pop_rounded_clip(true);
        assert_eq!(marks(&list), "dBdE");
        assert_eq!(round(&list, 0), ClipRound { rect: card, radii: [12.0; 4] });
        assert_eq!(round(&list, 2), round(&list, 0));
        assert_eq!(list.current_clip_index(), -1);
        // Radii too large for the box are fitted to it first, as the masks' were.
        let mut list = cutting();
        list.push_rounded_clip(Rect::new(0.0, 0.0, 40.0, 20.0), [30.0; 4], 1.0);
        list.rect(Rect::new(0.0, 0.0, 40.0, 20.0), 0xFF, 0.0, None);
        assert_eq!(round(&list, 0).radii, [10.0; 4]);
        // A plain clip inside keeps the corners of the one it is in; one pushed outside any has none.
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.push_clip(Rect::new(0.0, 0.0, 50.0, 50.0));
        list.rect(Rect::new(10.0, 20.0, 40.0, 30.0), 0xFF, 0.0, None);
        list.pop_clip();
        list.pop_rounded_clip(true);
        list.push_clip(card);
        list.rect(card, 0xFF, 0.0, None);
        assert_eq!(marks(&list), "dd");
        assert_eq!(round(&list, 0).radii, [12.0; 4]);
        assert!(!round(&list, 1).is_round());
        // Panels nested in the same box (VsCompiled's editor group, four deep): one shape, nothing to close.
        let mut list = cutting();
        assert!(list.push_rounded_clip(card, [12.0; 4], 1.0));
        for _ in 0..3 {
            assert!(!list.push_rounded_clip(card, [12.0; 4], 1.0));
        }
        list.rect(card, 0xFF, 0.0, None);
        assert_eq!((marks(&list).as_str(), round(&list, 0)), ("d", ClipRound { rect: card, radii: [12.0; 4] }));
        // A box inside another's curves takes over its clip; a larger one around nothing it would cut gives way.
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        let inner = Rect::new(40.0, 50.0, 60.0, 40.0);
        assert!(list.push_rounded_clip(inner, [6.0; 4], 1.0));
        list.rect(inner, 0xFF, 0.0, None);
        assert_eq!((marks(&list).as_str(), round(&list, 0)), ("d", ClipRound { rect: inner, radii: [6.0; 4] }));
        let mut list = cutting();
        list.push_rounded_clip(inner, [6.0; 4], 1.0);
        assert!(!list.push_rounded_clip(Rect::new(0.0, 0.0, 400.0, 400.0), [12.0; 4], 1.0));
        list.rect(inner, 0xFF, 0.0, None);
        assert_eq!((marks(&list).as_str(), round(&list, 0).rect), ("d", inner));
        // The same box rounded twice by other radii (VS Code's editor part, 7 then 8): one shape, the larger radius at
        // each corner, cut by the renderer; no mask.
        let mut list = cutting();
        list.push_rounded_clip(card, [7.0, 7.0, 7.0, 3.0], 1.0);
        assert!(list.push_rounded_clip(card, [8.0, 8.0, 2.0, 8.0], 1.0));
        list.rect(card, 0xFF, 0.0, None);
        list.pop_rounded_clip(true);
        list.rect(card, 0xFF, 0.0, None);
        assert_eq!(marks(&list), "dd");
        assert_eq!(round(&list, 0), ClipRound { rect: card, radii: [8.0, 8.0, 7.0, 8.0] });
        assert_eq!(round(&list, 1), ClipRound { rect: card, radii: [7.0, 7.0, 7.0, 3.0] }, "the outer one's again once popped");
        // Two that cross (the inner one's corner on the outer's curve): the outer is cut, the inner masked as before.
        let mut list = cutting();
        list.push_rounded_clip(card, [40.0; 4], 1.0);
        assert!(list.push_rounded_clip(Rect::new(10.0, 20.0, 100.0, 60.0), [4.0; 4], 1.0));
        list.rect(Rect::new(10.0, 20.0, 100.0, 60.0), 0xFF, 0.0, None);
        assert!(marks(&list).contains('B'), "{}", marks(&list));
        assert_eq!(list.clip_rounds[list.current_clip_index() as usize].radii, [40.0; 4]);
        // Elliptical corners are masked as before.
        let mut list = cutting();
        list.round_shapes = true;
        list.push_rounded_clip_xy(Rect::new(0.0, 0.0, 130.0, 80.0), [65.0; 4], [40.0; 4], 1.0);
        list.rect(Rect::new(0.0, 0.0, 130.0, 20.0), 0xFF, 0.0, None);
        assert!(marks(&list).contains('B'));
        // What a matrix turns inside it is masked (the renderer cuts in the run's own space); what follows it is not.
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.push_matrix([0.8, 0.6, -0.6, 0.8, 0.0, 0.0]);
        list.rect(Rect::new(10.0, 20.0, 30.0, 30.0), 0xFF, 0.0, None);
        list.pop_matrix();
        list.rect(Rect::new(10.0, 20.0, 30.0, 30.0), 0xFF, 0.0, None);
        assert_eq!(marks(&list), "BdMIdEEd");
        // What a matrix only moves is not (VS Code's editor, translate3d(0, 0, 0) under its rounded editor group): the
        // renderer takes the clip back by the translation. Scaled, it is masked again.
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.push_matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_matrix();
        list.push_matrix([1.0, 0.0, 0.0, 1.0, -4.5, 30.0]);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_matrix();
        assert_eq!(marks(&list), "dd");
        assert_eq!(round(&list, 0), ClipRound { rect: card, radii: [12.0; 4] });
        assert_eq!(round(&list, 1), round(&list, 0));
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.push_matrix([1.5, 0.0, 0.0, 1.5, 0.0, 0.0]);
        list.rect(card, 0xFF, 0.0, None);
        assert!(marks(&list).contains('B'), "{}", marks(&list));
        // A clip pushed under a matrix that only moves it: cut by the renderer, its rectangle on screen.
        let mut list = cutting();
        list.push_matrix([1.0, 0.0, 0.0, 1.0, 20.0, 20.0]);
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        assert_eq!(marks(&list), "d");
        assert_eq!(round(&list, 0), ClipRound { rect: Rect::new(30.0, 40.0, 200.0, 120.0), radii: [12.0; 4] });
        // One pushed under a matrix that turns it keeps its mask, and its corners go to no clip.
        let mut list = cutting();
        list.push_matrix([0.8, 0.6, -0.6, 0.8, 0.0, 0.0]);
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        assert!(marks(&list).contains('B'));
        assert!(list.clip_rounds.iter().all(|r| !r.is_round()));
        // Pinched: the corners scale with their clip.
        let mut list = cutting();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        list.scale_about(0.0, 0.0, 2.0);
        assert_eq!(list.clip_rounds[0], ClipRound { rect: Rect::new(20.0, 40.0, 400.0, 240.0), radii: [24.0; 4] });
        // Without the renderer's cut: masked, and no clip has corners.
        let mut list = DrawList::new();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        assert!(marks(&list).contains('B') && list.clip_rounds.iter().all(|r| !r.is_round()));
    }

    #[test]
    fn a_rounded_clip_masks_only_what_its_curves_cut() {
        // A round button (56 by 56, a circle): each corner's square is a quarter of it, so everything in it is in a
        // corner's square. Its label in the middle is inside the circle: no mask (its subpixel text drawn as it is). A
        // ripple that fills the box is cut by the circle: masked.
        let button = Rect::new(100.0, 100.0, 56.0, 56.0);
        let glyph = |list: &mut DrawList, x: f32, y: f32| list.glyph(7, Rect::new(x, y, 6.0, 9.0), Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF);
        let mut list = DrawList::new();
        assert!(list.push_rounded_clip(button, [28.0; 4], 1.0));
        for x in [111.0, 119.0, 127.0, 135.0] {
            glyph(&mut list, x, 120.0);
        }
        assert_eq!(marks(&list), "dddd");
        list.rect(button, 0xFFFF_FF40, 0.0, None);
        glyph(&mut list, 125.0, 124.0);
        list.pop_rounded_clip(true);
        assert_eq!(marks(&list), "ddddBdMIdEEd");
        // On the curve or within a device pixel of it: masked. The circle's edge at 45 degrees is 8.2 px in from the
        // corner each way: a glyph whose corner is at 108.2 is cut, at 110 is clear.
        for (at, masked) in [(104.0, true), (108.5, true), (110.0, false)] {
            let mut list = DrawList::new();
            list.push_rounded_clip(button, [28.0; 4], 1.0);
            glyph(&mut list, at, at);
            assert_eq!(marks(&list).contains('B'), masked, "a glyph at {at}");
        }
        // What reaches past the clip's rectangle is cut to it first: a band wider than the button meets its curves.
        let mut list = DrawList::new();
        list.push_rounded_clip(button, [28.0; 4], 1.0);
        list.rect(Rect::new(0.0, 120.0, 400.0, 10.0), 0xFF, 0.0, None);
        assert!(marks(&list).contains('B'));
        // An ellipse (a pill of 130 by 80 at 50%): its middle is clear, its corner squares' outsides are not.
        let pill = Rect::new(0.0, 0.0, 130.0, 80.0);
        for (r, masked) in [(Rect::new(40.0, 25.0, 50.0, 30.0), false), (Rect::new(10.0, 8.0, 20.0, 10.0), true), (Rect::new(100.0, 60.0, 20.0, 12.0), true)] {
            let mut list = DrawList::new();
            list.round_shapes = true;
            assert!(list.push_rounded_clip_xy(pill, [65.0; 4], [40.0; 4], 1.0));
            list.rect(r, 0xFF, 0.0, None);
            assert_eq!(marks(&list).contains('B'), masked, "{r:?}");
        }
        // Turned, in the clip's own space: the middle is clear, a corner is not.
        for (at, masked) in [((125.0, 124.0), false), ((104.0, 104.0), true)] {
            let mut list = DrawList::new();
            list.push_matrix([0.8, 0.6, -0.6, 0.8, 0.0, 0.0]);
            list.push_rounded_clip(button, [28.0; 4], 1.0);
            glyph(&mut list, at.0, at.1);
            assert_eq!(marks(&list).contains('B'), masked, "{at:?}");
        }
        // Only made larger, the screen is not the clip's space: the corners' squares alone decide.
        let mut list = DrawList::new();
        list.push_matrix([2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
        list.push_rounded_clip(button, [28.0; 4], 1.0);
        glyph(&mut list, 125.0, 124.0);
        assert!(marks(&list).contains('B'));
        // A matrix that only moves: what is at a corner in the clip's space is in its middle on screen, and is cut all the
        // same (the screen is not compared with the clip's own rectangle).
        let mut list = DrawList::new();
        list.push_matrix([1.0, 0.0, 0.0, 1.0, 20.0, 20.0]);
        list.push_rounded_clip(button, [28.0; 4], 1.0);
        glyph(&mut list, 104.0, 104.0);
        assert!(marks(&list).contains('B'));
    }

    /// A turn by `degrees` about a point.
    fn turn(degrees: f32, (x, y): (f32, f32)) -> [f32; 6] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [cos, sin, -sin, cos, x - cos * x + sin * y, y - sin * x - cos * y]
    }

    #[test]
    fn a_clip_whose_sides_are_not_upright_masks_what_goes_past_them() {
        let half = Rect::new(0.0, 0.0, 32.0, 64.0);
        let drawn = |clip: f32, inner: f32, what: Rect| {
            let mut list = DrawList::new();
            list.push_matrix(turn(clip, (32.0, 32.0)));
            list.push_clip(half);
            list.push_matrix(turn(inner, (32.0, 32.0)));
            list.rect(what, 0xFF, 0.0, None);
            list.pop_matrix();
            list.pop_clip();
            list.pop_matrix();
            list.close_masks();
            assert_eq!((list.current_clip_index(), list.clip_depth()), (-1, 0));
            marks(&list)
        };
        let ring = Rect::new(0.0, 0.0, 64.0, 64.0);
        // Turned, what goes past its side is masked, whatever turns that thing itself.
        assert_eq!(drawn(30.0, 0.0, ring), "BdMIdEE");
        assert_eq!(drawn(30.0, 40.0, ring), "BdMIdEE");
        // Upright on screen (by quarter turns, or not turned), the scissor cuts it.
        for upright in [0.0, 90.0, 180.0, 270.0, 360.0] {
            assert_eq!(drawn(upright, 40.0, ring), "d", "{upright}");
        }
        // Within its sides: drawn as it is.
        assert_eq!(drawn(30.0, 0.0, half), "d");
        assert_eq!(drawn(30.0, 90.0, Rect::new(20.0, 40.0, 20.0, 20.0)), "d");
        // (Past them once turned.)
        assert_eq!(drawn(30.0, -90.0, Rect::new(20.0, 40.0, 20.0, 20.0)), "BdMIdEE");
    }

    #[test]
    fn a_slanted_clips_mask_stays_open_for_what_follows_and_goes_with_it() {
        let mut list = DrawList::new();
        list.push_matrix(turn(20.0, (50.0, 50.0)));
        list.push_clip(Rect::new(0.0, 0.0, 100.0, 100.0));
        let row = |list: &mut DrawList, y: f32, w: f32| list.rect(Rect::new(10.0, y, w, 10.0), 0xFF, 0.0, None);
        row(&mut list, 0.0, 50.0);
        for y in 1..40 {
            row(&mut list, y as f32 * 2.0, if y % 2 == 1 { 200.0 } else { 50.0 });
        }
        list.pop_clip();
        // After it: another of the same space, a rounded one, whose straight sides cut as its corners do.
        assert!(list.push_rounded_clip(Rect::new(0.0, 0.0, 100.0, 100.0), [8.0; 4], 1.0));
        row(&mut list, 40.0, 60.0);
        row(&mut list, 50.0, 200.0);
        list.pop_rounded_clip(true);
        row(&mut list, 50.0, 200.0);
        list.pop_matrix();
        assert_eq!(marks(&list), format!("dBdMI{}EEdBdMIdEEd", "d".repeat(39)));
        assert_eq!(list.clip_depth(), 0);
    }

    #[test]
    fn a_rounded_clip_masks_only_what_reaches_its_corners() {
        let card = Rect::new(0.0, 0.0, 200.0, 120.0);
        let glyph = |list: &mut DrawList, x: f32, y: f32| list.glyph(7, Rect::new(x, y, 6.0, 9.0), Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF);
        let mut list = DrawList::new();
        assert!(list.push_rounded_clip(card, [12.0; 4], 1.0));
        // Text in the middle: drawn as it is (no layer, subpixel); a band across the top reaches two corners: masked; text
        // again: the mask closed first, in order; a band across the bottom: masked again.
        glyph(&mut list, 50.0, 50.0);
        list.rect(Rect::new(0.0, 0.0, 200.0, 32.0), 0x3B82_F6FF, 0.0, None);
        glyph(&mut list, 60.0, 40.0);
        list.rect(Rect::new(0.0, 96.0, 200.0, 24.0), 0x22C5_5EFF, 0.0, None);
        list.pop_rounded_clip(true);
        // (Its corners alike: the mask is one rounded rectangle.)
        assert_eq!(marks(&list), "dBdMIdEEdBdMIdEE");
        assert_eq!(list.current_clip_index(), -1);
        // The mask's items are drawn in the clip it was pushed in, even inside another clip pushed since.
        let mut list = DrawList::new();
        list.push_rounded_clip(card, [0.0, 12.0, 12.0, 0.0], 1.0);
        let outer = list.clips[list.current_clip_index() as usize];
        list.push_clip(Rect::new(150.0, 0.0, 50.0, 20.0));
        list.rect(Rect::new(150.0, 0.0, 50.0, 20.0), 0xFF, 0.0, None);
        let mask_end = list.items.iter().position(|i| i.kind == ItemKind::LayerMask).unwrap();
        let clips: Vec<Rect> = list.items[1..mask_end].iter().map(|i| list.clips[i.clip as usize]).collect();
        assert!(clips.contains(&outer), "{clips:?}");
        assert!(!clips.contains(&Rect::new(150.0, 0.0, 50.0, 20.0)), "{clips:?}");
        list.pop_clip();
        // Its left corners are square: nothing drawn there is masked (the mask closed first).
        let before = list.items.len();
        list.rect(Rect::new(0.0, 40.0, 30.0, 30.0), 0xFF, 0.0, None);
        assert_eq!(&marks(&list)[before..], "EEd");
        list.pop_rounded_clip(true);
        // A layer of the page inside: through the mask whatever it holds; the clip popped while it is open keeps its mask
        // until the layer closes, which closes the mask first.
        let mut list = DrawList::new();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.push_layer(0.5);
        glyph(&mut list, 50.0, 50.0);
        list.pop_rounded_clip(true);
        list.pop_layer();
        glyph(&mut list, 50.0, 50.0);
        assert_eq!(marks(&list), "BdMIBdEEEd");
        // A clip popped with its mask under a layer, that layer and the one around closing later: all closed in order.
        let mut list = DrawList::new();
        list.push_layer(0.5);
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        list.push_layer(0.5);
        list.pop_rounded_clip(true);
        list.pop_layer();
        list.pop_layer();
        list.close_masks();
        assert_eq!(marks(&list), "BBdMIdBEEEE");
        // A blend layer (mix-blend-mode) reads what is under it: the mask open for the band before it closed first, the
        // layer drawn outside it (in it, under it would be nothing yet), whatever it holds; and a backdrop likewise.
        let mut list = DrawList::new();
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0x2B1C_FFFF, 0.0, None);
        list.push_blend_layer(1.0, None, 1);
        list.rect(Rect::new(50.0, 50.0, 20.0, 20.0), 0xFF, 0.0, None);
        list.pop_layer();
        list.add_backdrop(card, &NodeFilter { ops: vec![] }, 1.0, 12.0, None);
        list.pop_rounded_clip(true);
        assert_eq!(marks(&list), "BdMIdEEIdEd");
        assert_eq!(DrawList::blend_of(&list.items[7]), 1);
    }

    #[test]
    fn a_renderer_that_draws_shapes_gets_one_item_a_rounded_rectangle() {
        let rect = Rect::new(10.0, 20.0, 120.0, 70.0);
        let mut list = DrawList::new();
        list.round_shapes = true;
        // Corners of their own: one shape, its radii fitted to its sides; a ring the same, its widths the thickness.
        list.rect_corners(rect, 0x3366_99FF, [0.0, 16.0, 16.0, 0.0], 1.0);
        list.ring_corners(rect, 0x5555_55FF, 2.0, [500.0, 0.0, 0.0, 500.0], 1.0);
        assert_eq!(list.items.len(), 2);
        assert!(list.items.iter().all(|i| i.kind == ItemKind::Shape && i.clip == -1));
        assert_eq!((list.items[0].texture, list.items[1].texture), (1, 2));
        assert_eq!(list.shapes[0], Shape { rx: [0.0, 16.0, 16.0, 0.0], ry: [0.0, 16.0, 16.0, 0.0], ..Shape::default() });
        assert_eq!(list.shapes[1].rx, [35.0, 0.0, 0.0, 35.0], "fitted: 500 + 500 over 70");
        assert_eq!(list.shapes[1].widths, [2.0; 4]);
        // Turned: a shape all the same (its corners analytic in its own space).
        list.push_matrix([0.9, 0.2, -0.2, 0.9, 5.0, 5.0]);
        list.rect_corners(rect, 0xFF, [0.0, 8.0, 8.0, 0.0], 1.0);
        list.pop_matrix();
        assert_eq!(list.items[2].kind, ItemKind::Shape);
        assert_eq!(list.items[2].matrix, 1);
        // Corners alike two by two: the item it always was (the same pixels).
        list.rect_corners(rect, 0xFF, [6.0, 6.0, 2.0, 2.0], 1.0);
        assert_eq!(list.items[3].kind, ItemKind::Rect);
        // A side mask, hostile numbers cleaned; nothing without shapes; the table cleared with the list, the switch kept.
        list.shape(rect, 0xFF, Shape { rx: [f32::NAN, -1.0, f32::INFINITY, 4.0], ry: [1.0; 4], widths: [1.0; 4], ..Shape::default() }, 0x12);
        assert_eq!(list.items[4].thickness, 18.0, "side 2 and its line kept");
        assert!(list.shapes[3].arcs[3] > 0.0, "a dashed side: its corners measured");
        assert_eq!(list.shapes[3].rx, [0.0, 0.0, 0.0, 4.0]);
        list.clear();
        assert!(list.shapes.is_empty() && list.round_shapes);
        list.round_shapes = false;
        list.shape(rect, 0xFF, Shape::default(), 0);
        list.rect_corners(rect, 0xFF, [0.0, 16.0, 16.0, 0.0], 1.0);
        assert!(list.items.iter().all(|i| i.kind != ItemKind::Shape) && list.shapes.is_empty());
    }

    #[test]
    fn a_dashed_shapes_corners_are_measured_on_the_lists_device_pixels() {
        // A dashed border of 1.5 px round corners of 16: at one device pixel a pixel its centre line is on its outer edge
        // (half of 1.5 in whole pixels: none), a corner of 16; at two, 3 device pixels wide, one device pixel in: 15.5.
        let dashed = 0b0101_0101 << 4;
        let ring = Shape { rx: [16.0; 4], ry: [16.0; 4], widths: [1.5; 4], ..Shape::default() };
        let mut list = DrawList::new();
        list.round_shapes = true;
        list.shape(Rect::new(0.0, 0.0, 100.0, 60.0), 0xFF, ring, dashed);
        list.pixel_scale = 2.0;
        list.shape(Rect::new(0.0, 0.0, 100.0, 60.0), 0xFF, ring, dashed);
        let quarter = |r: f32| std::f32::consts::FRAC_PI_2 * r;
        assert!((list.shapes[0].arcs[0] - quarter(16.0)).abs() < 0.3, "{:?}", list.shapes[0].arcs);
        assert!((list.shapes[1].arcs[0] - quarter(15.5)).abs() < 0.3, "{:?}", list.shapes[1].arcs);
        assert!(list.shapes[0].arcs[0] - list.shapes[1].arcs[0] > 0.5);
        // Kept when the list is cleared, as the renderer's switches are.
        list.clear();
        assert_eq!(list.pixel_scale, 2.0);
    }

    #[test]
    fn a_picture_that_fills_a_turned_rounded_box_is_one_shape_without_a_mask() {
        let (bar, uv) = (Rect::new(10.0, 10.0, 6.0, 26.0), Rect::new(0.0, 0.0, 1.0, 1.0));
        let drawn = |turn: [f32; 6], picture: Rect, able: bool| {
            let mut list = DrawList::new();
            (list.round_shapes, list.cut_shapes, list.round_clips) = (able, able, able);
            list.push_matrix(turn);
            let rounded = list.push_rounded_clip(bar, [3.0; 4], 1.0);
            list.push_clip(bar);
            list.image(7, picture, uv, 0xFFFF_FF80);
            list.pop_clip();
            list.pop_rounded_clip(rounded);
            list.pop_matrix();
            list.close_masks();
            let shape = list.shapes.last().copied();
            (list.items.iter().map(|i| (i.kind, i.rgba)).collect::<Vec<_>>(), shape)
        };
        let turned = [0.8, 0.6, -0.6, 0.8, 100.0, 50.0];
        let (items, shape) = drawn(turned, bar, true);
        assert_eq!(items, [(ItemKind::Shape, 0xFFFF_FF80)]);
        let shape = shape.unwrap();
        assert_eq!((shape.image, shape.image_rect, shape.image_uv, shape.rx, shape.ry), (7, bar, uv, [3.0; 4], [3.0; 4]));
        // A picture that leaves some of the box bare, or a renderer without those shapes: through the mask, as before.
        for (picture, able) in [(Rect::new(10.0, 10.0, 6.0, 20.0), true), (bar, false)] {
            let (items, _) = drawn(turned, picture, able);
            assert!(items.iter().any(|i| i.0 == ItemKind::LayerMask) && items.iter().any(|i| i.0 == ItemKind::Image), "{items:?}");
        }
        // Not turned, the renderer cuts the clip: the picture alone.
        assert_eq!(drawn([1.0, 0.0, 0.0, 1.0, 100.0, 50.0], bar, true).0, [(ItemKind::Image, 0xFFFF_FF80)]);
    }

    #[test]
    fn a_cut_shape_is_one_clean_item_only_where_the_renderer_draws_them() {
        let (rect, part) = (Rect::new(10.0, 10.0, 100.0, 60.0), Rect::new(10.0, 10.0, 16.0, 16.0));
        let curve = [26.0, 26.0, 16.0, 16.0];
        let image = Some((7, part, Rect::new(0.0, 0.0, 0.25, 0.5)));
        // Without mode 12, nothing (the caller draws a mask instead); with it, one item, its fill, cut, texture and part kept.
        let mut list = DrawList::new();
        list.round_shapes = true;
        list.cut_shape(rect, 0x0000_0080, [8.0; 4], curve, part, image);
        assert!(list.items.is_empty() && list.shapes.is_empty());
        list.cut_shapes = true;
        list.cut_shape(rect, 0x0000_0080, [8.0, f32::NAN, -3.0, 8.0], curve, part, image);
        assert_eq!(list.items.len(), 1);
        assert_eq!((list.items[0].kind, list.items[0].texture, list.items[0].rect), (ItemKind::Shape, 1, rect));
        let s = list.shapes[0];
        assert!(s.is_cut());
        assert_eq!((s.rx, s.ry), ([8.0, 0.0, 0.0, 8.0], [8.0, 0.0, 0.0, 8.0]), "radii cleaned");
        assert_eq!((s.cut, s.image, s.image_rect, s.image_uv, s.part), (curve, 7, part, Rect::new(0.0, 0.0, 0.25, 0.5), part));
        assert_eq!((s.widths, s.arcs), ([0.0; 4], [0.0; 4]), "a fill");
        // A negative radius of the cut is none; anything not finite draws nothing; nor does a texture with nowhere to lie.
        list.cut_shape(rect, 0xFF, [0.0; 4], [1.0, 2.0, -5.0, 3.0], Rect::default(), None);
        assert_eq!(list.shapes[1].cut, [1.0, 2.0, 0.0, 3.0]);
        for (r, c, p) in [
            (Rect::new(f32::NAN, 0.0, 1.0, 1.0), curve, part),
            (rect, [f32::INFINITY, 0.0, 1.0, 1.0], part),
            (rect, curve, Rect::new(0.0, 0.0, f32::NAN, 1.0)),
        ] {
            list.cut_shape(r, 0xFF, [0.0; 4], c, p, None);
        }
        list.cut_shape(rect, 0xFF, [0.0; 4], curve, part, Some((3, Rect::default(), Rect::default())));
        list.cut_shape(rect, 0xFF, [0.0; 4], curve, part, Some((3, part, Rect::new(0.0, f32::NAN, 1.0, 1.0))));
        assert_eq!(list.items.len(), 2);
        // The switch is kept when the list is cleared, as round_shapes is.
        list.clear();
        assert!(list.cut_shapes && list.shapes.is_empty());
    }

    #[test]
    fn masks_taken_by_others_count_in_the_rounded_clips_budget() {
        let mut list = DrawList::new();
        let taken = (0..100).filter(|_| list.take_mask()).count();
        assert_eq!(taken, MAX_ROUNDED_MASKS as usize);
        // The budget spent, a rounded clip larger than a small one draws what reaches its corners as it is: no mask layer.
        let card = Rect::new(0.0, 0.0, 200.0, 200.0);
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_rounded_clip(true);
        assert!(list.items.iter().all(|i| !i.kind.is_layer_mark()));
        // A new frame, a new budget.
        list.clear();
        assert!(list.take_mask());
    }

    #[test]
    fn a_small_rounded_clip_is_masked_past_the_large_masks_budget() {
        let mut list = DrawList::new();
        while list.take_mask() {}
        // A dot's 16 px clip: masked still, from the small masks' budget.
        let dot = Rect::new(6.0, 6.0, 16.0, 16.0);
        list.push_rounded_clip(dot, [8.0; 4], 1.0);
        list.rect(dot, 0x00FF_00FF, 0.0, None);
        list.pop_rounded_clip(true);
        assert!(marks(&list).contains('M'), "{}", marks(&list));
        assert_eq!(list.small_mask_budget, MAX_SMALL_ROUNDED_MASKS - 1);
        // A card's: square, as before.
        let mut list = DrawList::new();
        while list.take_mask() {}
        let card = Rect::new(0.0, 0.0, 200.0, 160.0);
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_rounded_clip(true);
        assert!(!marks(&list).contains('M'), "{}", marks(&list));
        // At a scale of 10, the dot is 160 × 160 device pixels: small still; at 11, a large one.
        for (scale, small) in [(10.0, true), (11.0, false)] {
            let mut list = DrawList { pixel_scale: scale, ..DrawList::new() };
            while list.take_mask() {}
            list.push_rounded_clip(dot, [8.0; 4], scale);
            list.rect(dot, 0x00FF_00FF, 0.0, None);
            list.pop_rounded_clip(true);
            assert_eq!(marks(&list).contains('M'), small, "scale {scale}: {}", marks(&list));
        }
        // The small budget spent too: square.
        let mut list = DrawList { small_mask_budget: 0, ..DrawList::new() };
        while list.take_mask() {}
        list.push_rounded_clip(dot, [8.0; 4], 1.0);
        list.rect(dot, 0x00FF_00FF, 0.0, None);
        list.pop_rounded_clip(true);
        assert!(!marks(&list).contains('M'));
    }

    #[test]
    fn past_the_masks_budget_a_rounded_clip_in_another_keeps_its_own_corners() {
        let cutting = || DrawList { round_clips: true, ..DrawList::new() };
        let (card, dot) = (Rect::new(10.0, 10.0, 200.0, 120.0), Rect::new(6.0, 6.0, 16.0, 16.0));
        let draw = |list: &mut DrawList| {
            list.push_rounded_clip(card, [16.0; 4], 1.0);
            list.push_rounded_clip(dot, [8.0; 4], 1.0);
            list.rect(dot, 0x00FF_00FF, 0.0, None);
            list.pop_rounded_clip(true);
            list.pop_rounded_clip(true);
        };
        // With masks left: the dot, out of its card's corner, is masked.
        let mut list = cutting();
        draw(&mut list);
        assert!(marks(&list).contains('M'), "{}", marks(&list));
        // With none left: no mask, and the renderer cuts the dot's own corners off it.
        let mut list = cutting();
        while list.take_mask() {}
        draw(&mut list);
        assert!(!marks(&list).contains('M'), "{}", marks(&list));
        let fill = list.items.iter().find(|i| i.kind == ItemKind::Rect).unwrap();
        assert_eq!(list.clip_rounds[fill.clip as usize], ClipRound { rect: dot, radii: [8.0; 4] });
    }

    /// What a clip out of the window holds takes no mask: a row of forty turned pictures, one of them in sight.
    #[test]
    fn a_rounded_clip_out_of_sight_takes_no_mask() {
        let mut list = DrawList::new();
        list.push_clip(Rect::new(0.0, 0.0, 200.0, 200.0));
        for i in (0..40).rev() {
            let at = Rect::new(20.0 + 300.0 * i as f32, 20.0, 170.0, 170.0);
            list.push_matrix([0.99, 0.05, -0.05, 0.99, 0.0, 0.0]);
            let rounded = list.push_rounded_clip(at, [20.0; 4], 1.0);
            list.image(1, at, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FFFF);
            list.pop_rounded_clip(rounded);
            list.pop_matrix();
        }
        list.pop_clip();
        list.close_masks();
        assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::LayerMask).count(), 1, "the one in sight");
        assert_eq!(list.mask_budget, MAX_ROUNDED_MASKS - 1);
    }

    #[test]
    fn a_frame_opens_a_bounded_number_of_rounded_masks() {
        // A thousand small rounded cards, each drawn to its corners: the first ones masked (the small masks' budget, then
        // the others'), the rest drawn as they are.
        let mut list = DrawList::new();
        for i in 0..1000 {
            let card = Rect::new((i % 40) as f32 * 30.0, (i / 40) as f32 * 30.0, 28.0, 28.0);
            list.push_rounded_clip(card, [6.0; 4], 1.0);
            list.rect(card, 0xFF, 0.0, None);
            list.pop_rounded_clip(true);
        }
        let begins = list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count();
        assert_eq!(begins, 2 * (MAX_SMALL_ROUNDED_MASKS + MAX_ROUNDED_MASKS) as usize);
        assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::LayerEnd).count(), begins);
        assert_eq!(list.items.iter().filter(|i| i.rgba == 0xFF).count(), 1000, "every card drawn");
        // A new frame (the list cleared) has its own.
        list.clear();
        list.push_rounded_clip(Rect::new(0.0, 0.0, 28.0, 28.0), [6.0; 4], 1.0);
        list.rect(Rect::new(0.0, 0.0, 28.0, 28.0), 0xFF, 0.0, None);
        list.pop_rounded_clip(true);
        assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count(), 2);
    }

    #[test]
    fn a_rounded_clip_masks_what_follows_and_a_square_one_only_clips() {
        let mut list = DrawList::new();
        assert!(!list.push_rounded_clip(Rect::new(0.0, 0.0, 50.0, 50.0), [0.0; 4], 1.0));
        assert!(list.items.is_empty() && list.clips.len() == 1);
        list.pop_clip();
        assert!(list.push_rounded_clip(Rect::new(0.0, 0.0, 50.0, 50.0), [12.0, 0.0, 0.0, 12.0], 1.0));
        list.rect(Rect::new(0.0, 0.0, 50.0, 50.0), 0x00FF_00FF, 0.0, None);
        list.pop_rounded_clip(true);
        assert_eq!(list.current_clip_index(), -1);
        let kinds: Vec<ItemKind> = list.items.iter().map(|i| i.kind).collect();
        let mask = kinds.iter().position(|&k| k == ItemKind::LayerMask).expect("the content shown through the mask");
        assert_eq!((kinds[0], *kinds.last().unwrap()), (ItemKind::LayerBegin, ItemKind::LayerEnd));
        // What it holds is one picture (an isolated layer) inside the mask layer, both closed.
        assert!(DrawList::is_isolated(&list.items[mask + 1]));
        assert_eq!(kinds.iter().filter(|&&k| k == ItemKind::LayerBegin).count(), 2);
        assert_eq!(kinds.iter().filter(|&&k| k == ItemKind::LayerEnd).count(), 2);
        // The mask: the rounded rectangle in white, its rounded corners square only on the right.
        let masks = DrawList { items: list.items[1..mask].to_vec(), ..list.clone() };
        check(&masks, Rect::new(0.0, 0.0, 50.0, 50.0), &|x, y| in_rounded(Rect::new(0.0, 0.0, 50.0, 50.0), [12.0, 0.0, 0.0, 12.0], x, y), &|x, y| {
            near_curve(Rect::new(0.0, 0.0, 50.0, 50.0), [12.0, 0.0, 0.0, 12.0], x, y)
        });
        assert!(list.items[1..mask].iter().all(|i| i.rgba == 0xFFFF_FFFF));
        assert_eq!(list.items[mask + 2].rgba, 0x00FF_00FF);
    }

    /// The core clips one axis alone (`overflow-x: clip` beside `overflow-y: visible`) with a band from -1e9 to 1e9 on
    /// the other axis. Snapped at a scale of 3 and resolved against the clips around it, the band keeps its own axis
    /// exact and stays endless, finite and not empty on the other; inside another clip it takes that clip's extent.
    #[test]
    fn a_clip_endless_on_an_axis_stays_a_band() {
        let far = 1.0e9;
        for (band, inside) in [
            (Rect::new(10.0, -far, 50.0, 2.0 * far), Rect::new(10.0, 0.0, 50.0, 600.0)),
            (Rect::new(-far, 10.0, 2.0 * far, 50.0), Rect::new(0.0, 10.0, 800.0, 50.0)),
        ] {
            let snapped = snap(band, 3.0);
            let across = band.w < far;
            if across {
                assert_eq!((snapped.x, snapped.w), (10.0, 50.0));
                assert!(snapped.y <= -far && snapped.bottom() >= far && snapped.h.is_finite(), "{snapped:?}");
            } else {
                assert_eq!((snapped.y, snapped.h), (10.0, 50.0));
                assert!(snapped.x <= -far && snapped.right() >= far && snapped.w.is_finite(), "{snapped:?}");
            }
            assert!(!snapped.is_empty());
            // Alone: itself. It holds a point anywhere along its endless axis, none beside it.
            let mut list = DrawList::new();
            list.push_clip(snapped);
            assert_eq!(list.current_clip(), Some(snapped));
            let at = |along: f32, beside: f32| if across { snapped.contains(beside, along) } else { snapped.contains(along, beside) };
            assert!(at(-1.0e6, 30.0) && at(0.0, 30.0) && at(1.0e6, 30.0));
            assert!(!at(0.0, 5.0) && !at(0.0, 65.0));
            list.pop_clip();
            // Inside the window's clip: the window's extent on the endless axis.
            list.push_clip(Rect::new(0.0, 0.0, 800.0, 600.0));
            list.push_clip(snapped);
            assert_eq!(list.current_clip(), Some(inside));
            // And a clip pushed inside the band is cut by it on the band's axis only.
            list.push_clip(Rect::new(0.0, 0.0, 30.0, 30.0));
            let inner = if across { Rect::new(10.0, 0.0, 20.0, 30.0) } else { Rect::new(0.0, 10.0, 30.0, 20.0) };
            assert_eq!(list.current_clip(), Some(inner));
        }
    }
}
