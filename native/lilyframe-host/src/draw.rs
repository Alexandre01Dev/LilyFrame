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

/// The draw list of one frame.
#[derive(Debug, Default, Clone)]
pub struct DrawList {
    pub items: Vec<Item>,
    pub clips: Vec<Rect>,
    stack: Vec<i32>,
    current: i32,
    /// Matrices pushed with `push_matrix`, each composed with those around it: `[m11, m12, m21, m22, m31, m32]`, a point
    /// p drawn at p·m (x' = m11 x + m21 y + m31, y' = m12 x + m22 y + m32). What `Item::matrix` indexes.
    pub matrices: Vec<[f32; 6]>,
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
    /// The dashes and dots the frame may still draw (`paint::DASHES_PER_FRAME` when cleared).
    pub dash_budget: u32,
    /// The kernel taps box-shadow textures may still cost this frame (`shadow::BLUR_WORK_PER_FRAME` when cleared).
    pub blur_budget: u64,
    /// The shadows' stand-ins this frame may still make (`shadow::STAND_INS_PER_FRAME` when cleared).
    pub stand_ins: u32,
}

impl DrawList {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            clips: Vec::new(),
            stack: Vec::new(),
            current: -1,
            matrices: Vec::new(),
            matrix_stack: Vec::new(),
            current_matrix: -1,
            layers: 0,
            has_layers: false,
            filters: Vec::new(),
            layer_filtered: Vec::new(),
            filtered_layers: 0,
            has_backdrops: false,
            has_blends: false,
            dash_budget: crate::paint::DASHES_PER_FRAME,
            blur_budget: crate::shadow::BLUR_WORK_PER_FRAME,
            stand_ins: crate::shadow::STAND_INS_PER_FRAME,
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.clips.clear();
        self.stack.clear();
        self.current = -1;
        self.matrices.clear();
        self.matrix_stack.clear();
        self.current_matrix = -1;
        self.layers = 0;
        self.has_layers = false;
        self.filters.clear();
        self.layer_filtered.clear();
        self.filtered_layers = 0;
        self.has_backdrops = false;
        self.has_blends = false;
        self.dash_budget = crate::paint::DASHES_PER_FRAME;
        self.blur_budget = crate::shadow::BLUR_WORK_PER_FRAME;
        self.stand_ins = crate::shadow::STAND_INS_PER_FRAME;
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
    pub fn push_blend_layer(&mut self, alpha: f32, filter: Option<&NodeFilter>, blend: BlendMode) {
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
        if item.kind == ItemKind::LayerBegin { item.uv.x.clamp(0.0, 15.0) as BlendMode } else { 0 }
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

    fn push_layer_as(&mut self, alpha: f32, filter: Option<&NodeFilter>, isolated: bool) {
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
        let m = if self.current_matrix >= 0 { multiply(&m, &self.matrices[self.current_matrix as usize]) } else { m };
        self.matrix_stack.push(self.current_matrix);
        self.matrices.push(m);
        self.current_matrix = self.matrices.len() as i32 - 1;
    }

    pub fn pop_matrix(&mut self) {
        if let Some(previous) = self.matrix_stack.pop() {
            self.current_matrix = previous;
        }
    }

    /// Whether a matrix is pushed (what is drawn now is turned, skewed or flipped on screen).
    pub fn has_matrix(&self) -> bool {
        self.current_matrix >= 0
    }

    /// A rectangle of the current space as the bounds of where it lands on screen.
    fn on_screen(&self, r: Rect) -> Rect {
        if self.current_matrix < 0 {
            return r;
        }
        let m = &self.matrices[self.current_matrix as usize];
        let p = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let corners = [p(r.x, r.y), p(r.right(), r.y), p(r.right(), r.bottom()), p(r.x, r.bottom())];
        let x0 = corners.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
        let y0 = corners.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
        let x1 = corners.iter().map(|c| c.0).fold(f32::NEG_INFINITY, f32::max);
        let y1 = corners.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Clips what follows to `rect`, within the clip already in force.
    pub fn push_clip(&mut self, rect: Rect) {
        let rect = self.on_screen(rect);
        let resolved = if self.current >= 0 { rect.intersect(&self.clips[self.current as usize]) } else { rect };
        self.stack.push(self.current);
        self.clips.push(resolved);
        self.current = self.clips.len() as i32 - 1;
    }

    pub fn pop_clip(&mut self) {
        if let Some(previous) = self.stack.pop() {
            self.current = previous;
        }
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
    }

    /// The index of the clip in force (-1 for none), as an item drawn now records it.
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
        if rect.is_empty() || rgba & 0xFF == 0 {
            return None;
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

    pub fn image(&mut self, texture: u32, rect: Rect, uv: Rect, tint: u32) {
        if let Some(item) = self.push(ItemKind::Image, rect, tint) {
            item.texture = texture;
            item.uv = uv;
        }
    }

    pub fn glyph(&mut self, texture: u32, rect: Rect, uv: Rect, rgba: u32) {
        if let Some(item) = self.push(ItemKind::Glyph, rect, rgba) {
            item.texture = texture;
            item.uv = uv;
        }
    }
}

/// A rectangle on whole device pixels, as Chromium paints backgrounds and borders (the C# `SnapToPixels`): halves go up,
/// as LayoutUnit rounds (to even would take 816.5 to 816, a pixel short).
pub fn snap(rect: Rect, scale: f32) -> Rect {
    let s = scale.max(1.0);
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
}
