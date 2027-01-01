//! The draw list drawn with the engine's `ui` übershader, as FrogUI's UIRenderer draws it: one INSTANCE of
//! `ui_instanced.vert` a quad (32 floats, 128 B, where four vertices of 20 floats were 320 B, in memory and on the
//! GPU) over four fixed corners and six fixed indices, one buffer upload a frame, then one draw per run of quads sharing
//! a texture and a clip, from the run's first instance. The shader gives `ui.frag` at each corner the floats the
//! vertices carried there, so the pixels are the same.
//!
//! Layers (`DrawList::push_layer`, CSS's group opacity): each is drawn into a render target of its own when its items
//! overlap (blend mode 12: the colour as usual, the alpha accumulated as coverage), then laid over what is under it
//! premultiplied at its alpha (blend mode 4); when none overlaps another its alpha is folded into its items (the same
//! picture); an empty or invisible one is not drawn. Without render targets every layer folds.

use lilyframe_host::draw::{BETWEEN_PIXELS, ClipRound, ColorMatrix, DrawList, FilterOpKind, Item, ItemKind, NodeFilter, Rect, Shape};

use lilyframe_host::view_link::{Apart, MOST_APART};

use crate::engine::{Engine, VertexAttribute, c};

/// A quad's instance: bounds, UVs, four corner colours, shape, misc, four halo colours (see ui_instanced.vert).
const FLOATS_PER_QUAD: usize = 32;
const INDICES_PER_QUAD: usize = 6;
const GL_UNSIGNED_INT: u32 = 0x1405;
/// What the instance buffer starts at (128 B a quad, as much again on the GPU); it doubles as a page needs.
const INITIAL_QUADS: usize = 1024;
const MAX_QUADS: usize = 65536;
const GL_TRIANGLES: i32 = 4;
const GL_FILL: i32 = 0x1B02;
/// Engine blend modes: 0 standard alpha, 4 premultiplied (ONE, ONE_MINUS_SRC_ALPHA), 12 a layer's (colour as 0, alpha
/// ONE, ONE_MINUS_SRC_ALPHA: into a transparent target).
const BLEND_ALPHA: i32 = 0;
const BLEND_PREMULTIPLIED: i32 = 4;
const BLEND_LAYER: i32 = 12;
/// DST_COLOR, ZERO (colour and alpha): a mask layer's shown items times its mask.
const BLEND_MULTIPLY: i32 = 2;
/// ONE, ZERO: a blend's result, which holds what was under it, written in place.
const BLEND_REPLACE: i32 = 10;
/// What a layer added to what is under it is drawn with (`write_added`): SRC_ALPHA, ONE (colour and alpha), the same taken
/// off, and ONE_MINUS_DST_COLOR, ZERO, which turns a white quad into what its target lacks.
const BLEND_ADD: i32 = 1;
const BLEND_SUBTRACT: i32 = 5;
const BLEND_INVERT: i32 = 9;
/// A turned image is nine quads (`write_feathered`).
const FEATHER_QUADS: usize = 9;
/// The clear pixels a turned layer's picture keeps around what it holds (the margin `on_surface` gives each item).
const TURNED_EDGE: i32 = 2;

/// FROG_UI_LAYER_TRACE=1 prints each layer of each frame: its items, its alpha, how it is drawn, its bounds.
fn trace_layers() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var("FROG_UI_LAYER_TRACE").as_deref() == Ok("1"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayerMode {
    Skip,
    Fold,
    Target,
}

/// `plus-lighter`, after the modes of the shader, which has none for it: drawn by the engine's blending (`write_added`).
const BLEND_PLUS_LIGHTER: u8 = 16;

#[derive(Debug, Clone, Copy)]
struct Layer {
    begin: usize,
    end: Option<usize>,
    alpha: f32,
    /// Its colour matrix (`DrawList::push_layer_filtered` with a filter of colours only): folded into its items' colours,
    /// or its target composed through it (UI shader mode 7).
    filter: Option<ColorMatrix>,
    /// A filter with a blur or a drop shadow (on an engine with the blur pass, UI shader mode 8; its index in the list's
    /// filters): the layer drawn into a target grown by how far the filter reaches, then each step a pass into another of
    /// its three targets; the last laid over what is under it within the clip the layer was opened in (`clip`).
    effects: Option<usize>,
    clip: i32,
    /// Pixels a CSS pixel for its filter's lengths (the window's scale times its matrix's), the window's alone, and the
    /// matrix it is drawn through (a shadow's offset turns with it).
    effect_scale: f32,
    pixel_scale: f32,
    effect_matrix: [f32; 6],
    /// Its two other targets (a filter's steps): fbo, colour, width, height.
    second: (u32, u32, i32, i32),
    third: (u32, u32, i32, i32),
    /// A mask layer's mark (`DrawList::begin_masked_content`; None for any other): the items before it are the mask, those
    /// after it are multiplied by it in the target (background-clip: text, mask-image).
    mask_at: Option<usize>,
    /// Pushed isolated (`DrawList::push_isolated_layer`): a target whatever it holds (inside a mask layer: one picture,
    /// then multiplied by the mask once; CSS clip-path).
    isolated: bool,
    /// A backdrop (`DrawList::add_backdrop`, its item at `begin`, `end` the same): the box on the surface, read from the
    /// surface it is drawn on into its three targets and filtered there. The page's root: a target for the whole surface
    /// when the list holds backdrops or blends, so that they can read it, or the surface itself (`Renderer::output`).
    is_backdrop: bool,
    is_root: bool,
    on_output: bool,
    /// Its mix-blend-mode (`DrawList::push_blend_layer`, on an engine with UI shader mode 10; 0 normal): its picture and
    /// what is under it copied side by side into its second target (twice its width), then blended in place.
    blend: u8,
    /// Those drawn together with it (`group`): the number of their group, 0 for none.
    group: u32,
    /// The plane its picture is laid down through (`DrawList::push_turned_layer`), as an item names a matrix; 0: flat.
    plane: u32,
    mode: LayerMode,
    // Its bounds on the surface (physical pixels), and its target's size (at least as big).
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    target_w: i32,
    target_h: i32,
    fbo: u32,
    color: u32,
}

impl Layer {
    /// Whether what is under it is read to blend its picture with it.
    fn reads_under(&self) -> bool {
        self.blend != 0 && self.blend != BLEND_PLUS_LIGHTER
    }
}

/// The engine's textures for one layer target (`LayerTarget::bytes`).
const TEXTURES_PER_TARGET: usize = 2;

struct LayerTarget {
    fbo: u32,
    color: u32,
    depth: u32,
    w: i32,
    h: i32,
    /// The last frame it was used in, and the spans of items it was used for in that frame (`Span`).
    frame: u64,
    busy: Vec<Span>,
    /// From the first of them to the end of the last: what is past them all is free without a look at each.
    taken: Span,
}

/// The items a target is in use for, both ends included: a layer's from its LayerBegin (cleared and drawn into) to its
/// LayerEnd (its filter's steps, its blend's copies, its picture laid down); a backdrop's at its own item; the root's,
/// the whole frame. Two layers whose spans do not meet (siblings, never one inside the other) can share a target: the
/// first's picture is laid down before the second clears it. Without that, every layer of a frame took a target of its
/// own (VsCompiled's workbench: ten of 1888 x 1506 a frame, 114 MB of GPU memory, where three are ever in use at once).
type Span = (usize, usize);

/// A target a planned layer wants (`Renderer::take_targets`): for which layer and which of its targets, its size, and
/// the items it is in use for.
struct Want {
    layer: usize,
    slot: Slot,
    w: i32,
    h: i32,
    span: Span,
}

impl Want {
    /// In the order they are taken: the largest first (the order of equal ones kept).
    fn largest_first(wants: &mut [Want]) {
        wants.sort_by_key(|w| std::cmp::Reverse(w.w as i64 * w.h as i64));
    }
}

/// Which of a layer's targets: its picture's, a blur's second and third (its steps), a blend's (its picture and what
/// is under it side by side).
#[derive(Clone, Copy)]
enum Slot {
    First,
    Second,
    Third,
    Side,
}

impl LayerTarget {
    /// Whether it can be taken for `span` in `frame`: not used in that frame yet, or only for spans that do not meet it.
    fn free_for(&self, frame: u64, span: Span) -> bool {
        self.frame != frame || self.taken.1 < span.0 || span.1 < self.taken.0 || self.busy.iter().all(|&(begin, end)| end < span.0 || span.1 < begin)
    }

    /// Of `targets` that fit `tw` x `th` (and are not more than four times as large: clearing one costs its whole area)
    /// and are free for `span` in `frame`: one `frame` took already if any, else the smallest. One taken already is shared
    /// rather than another kept busy: a target no frame takes is let go (`release_unused_targets`, `evict_stale_targets`),
    /// while the smallest that fits kept every size a frame ever asked for (VS Code's editor: three pairs of layers of
    /// nearly its size, 2112, 2240 and 2240 x 1664 pixels, held six targets, 77 MB, where two would do).
    fn pick(targets: &[LayerTarget], frame: u64, tw: i32, th: i32, span: Span) -> Option<usize> {
        let max_area = ((tw as i64 * th as i64) * 4).max(256 * 256);
        (0..targets.len())
            .filter(|&k| {
                let t = &targets[k];
                t.free_for(frame, span) && t.w >= tw && t.h >= th && (t.w as i64 * t.h as i64) <= max_area
            })
            .min_by_key(|&k| (targets[k].frame != frame, targets[k].w as i64 * targets[k].h as i64))
    }

    /// Its GPU memory: four bytes a pixel, in each of the engine's textures for a target (Direct3D 11's backend makes
    /// two: the one drawn into and the one sampled, its rows flipped for GL's order; `resizeRenderTarget`).
    fn bytes(&self) -> usize {
        self.w.max(0) as usize * self.h.max(0) as usize * 4 * TEXTURES_PER_TARGET
    }

    /// Takes out of `targets` those `frame` did not use, and gives them.
    fn unused_in(targets: &mut Vec<LayerTarget>, frame: u64) -> Vec<LayerTarget> {
        let (kept, unused) = std::mem::take(targets).into_iter().partition(|t| t.frame == frame);
        *targets = kept;
        unused
    }

    /// Marks it in use for `span` in `frame`.
    fn take(&mut self, frame: u64, span: Span) {
        if self.frame != frame {
            self.frame = frame;
            self.busy.clear();
            self.taken = span;
        }
        self.taken = (self.taken.0.min(span.0), self.taken.1.max(span.1));
        self.busy.push(span);
    }
}

/// A run of quads, or a layer's target pushed or popped, or a layer's picture laid over what is under it.
#[derive(Debug, Clone, Copy)]
enum Batch {
    Draw { first: usize, count: usize, texture: u32, clip: i32, matrix: u32 },
    Push(usize),
    Pop,
    /// A layer's picture over what is under it, within a clip (a filtered layer's: the clip it was opened in) or none; a
    /// blend's result, which holds what was under it, written in place when `replace`.
    Composite { first: usize, texture: u32, clip: i32, replace: bool },
    /// A step of a layer's picture added to what is under it (`write_added`), blended as `how` says.
    Added { first: usize, texture: u32, how: Adding },
    /// Half its alpha and a half, in the layer's second target; `inverted`: what that lacks to be opaque, in its place.
    Half { first: usize, layer: usize, inverted: bool },
    /// A turned layer's picture over what is under it, through its plane (`Layer::plane`), wherever that takes it.
    Turned { first: usize, texture: u32, plane: u32 },
    /// One step of a layer's filter: from one of its targets (`texture`) into another (`target`, 0 to 2), cleared first
    /// when `clear`, multiplied into it when `multiply` (a backdrop's corners, through that matrix of the list, 0 none).
    Pass { first: usize, texture: u32, layer: usize, target: usize, clear: bool, multiply: Option<u32> },
    /// What the surface shows in a layer's box copied into one of its targets, `across` texels from its left (cleared
    /// first when `clear`): a pass's copy of what is under it when that is not a texture (`Renderer::output`).
    Copy { layer: usize, target: usize, across: i32, clear: bool },
    /// The surface's target (that layer's) set aside (a backdrop or a blend reads it), then taken up again as it was.
    Suspend(usize),
    Resume(usize),
    /// A mask layer's mask is drawn: what follows in its target is multiplied by it.
    Mask,
    /// A layer's picture given apart (`-unbound-layer()`): in its place in the sheet under the page, and not on the page.
    Apart { first: usize, texture: u32, thing: Apart },
}

/// How a step of a layer added to what is under it is blended: its colours as they are, its alpha added, or taken off.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Adding {
    Colours,
    Alpha,
    LessAlpha,
}

/// The sheet under a page host's page (`Renderer::plan_sheet`), where the things of the page given apart are drawn.
#[derive(Default)]
struct Sheet {
    /// Its rows of pixels: kept from frame to frame while they are not far too many (a surface of another size is another one).
    rows: i32,
    /// The framebuffer it is in, the page's (`Renderer::sheet_in`; 0: none, everything stays on the page).
    fbo: u32,
    /// The things of the next frame drawn, each by the item its layer begins at, with its place.
    places: Vec<(usize, Apart)>,
    /// Those the last frame drew, in the order they are painted.
    drawn: Vec<Apart>,
}

/// The rows of a sheet go by this many, and a sheet has at most so many times the page's rows.
const SHEET_STEP: i32 = 64;
const SHEET_MOST: i32 = 3;
/// Pixels left between two things of a sheet.
const SHEET_GAP: i32 = 2;

/// The things of the page given apart in a frame's list, in the order they are painted, each by the item its layer begins
/// at: its number and its box, in pixels, cut as the page cuts it (`u`, `v` still to be given: `arrange`).
fn apart_boxes(list: &DrawList, count: usize, scale: f32, fb_w: i32, fb_h: i32) -> Vec<(usize, Apart)> {
    struct Open {
        begin: usize,
        clip: i32,
        /// Its number, and how far its filter reaches; None: a layer of the page's own.
        apart: Option<(u32, f32)>,
        edges: [f32; 4],
    }
    let mut open: Vec<Open> = Vec::new();
    let mut out = Vec::new();
    for (i, item) in list.items[..count].iter().enumerate() {
        match item.kind {
            ItemKind::LayerBegin => {
                let filter = (item.texture as usize).checked_sub(1).and_then(|f| list.filters.get(f));
                let m = (item.matrix as usize).checked_sub(1).and_then(|m| list.matrices.get(m)).copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let stretch = scale * (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
                let apart = filter.and_then(|f| f.apart().map(|number| (number, f.reach(stretch) as f32)));
                open.push(Open { begin: i, clip: item.clip, apart, edges: [f32::MAX, f32::MAX, f32::MIN, f32::MIN] });
            }
            ItemKind::LayerEnd => {
                let Some(Open { begin, clip, apart: Some((number, reach)), edges: [x0, y0, x1, y1] }) = open.pop() else { continue };
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                let (mut x0, mut y0, mut x1, mut y1) = (x0 - reach, y0 - reach, x1 + reach, y1 + reach);
                if let Some(cut) = usize::try_from(clip).ok().and_then(|c| list.clips.get(c)) {
                    (x0, y0) = (x0.max(cut.x * scale), y0.max(cut.y * scale));
                    (x1, y1) = (x1.min(cut.right() * scale), y1.min(cut.bottom() * scale));
                }
                let (x, y) = (x0.max(0.0).floor() as i32, y0.max(0.0).floor() as i32);
                let (w, h) = (x1.min(fb_w as f32).ceil() as i32 - x, y1.min(fb_h as f32).ceil() as i32 - y);
                if w > 0 && h > 0 {
                    out.push((begin, Apart { number, x, y, w, h, u: 0, v: 0 }));
                }
            }
            ItemKind::LayerMask | ItemKind::Backdrop => {}
            _ => {
                for o in open.iter_mut().filter(|o| o.apart.is_some()) {
                    // (As its layer is drawn: what is in the clip it was opened in, whole; the clip is its picture's.)
                    let r = on_surface_clipped(list, item, scale, o.clip < 0 || item.clip != o.clip);
                    if r.w > 0.0 && r.h > 0.0 {
                        let [x0, y0, x1, y1] = o.edges;
                        o.edges = [x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom())];
                    }
                }
            }
        }
    }
    out.sort_by_key(|(begin, _)| *begin);
    out
}

/// Gives each thing its place in a sheet `width` pixels wide, on shelves, the tallest first; those past `most` rows are left
/// out (they stay on the page). How many rows are taken.
fn arrange(things: &mut Vec<(usize, Apart)>, width: i32, most: i32) -> i32 {
    things.truncate(MOST_APART);
    let mut order: Vec<usize> = (0..things.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(things[k].1.h));
    let mut kept = vec![false; things.len()];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for k in order {
        let thing = &mut things[k].1;
        if x > 0 && x + thing.w > width {
            (x, y, shelf) = (0, y + shelf + SHEET_GAP, 0);
        }
        if thing.w > width || y + thing.h > most {
            continue;
        }
        (thing.u, thing.v) = (x, y);
        (x, shelf) = (x + thing.w + SHEET_GAP, shelf.max(thing.h));
        kept[k] = true;
    }
    let mut kept = kept.into_iter();
    things.retain(|_| kept.next() == Some(true));
    things.iter().map(|(_, a)| a.v + a.h).max().unwrap_or(0)
}

/// A surface runs are drawn on: the window's, or a layer's target, its origin on the window in physical pixels.
#[derive(Debug, Clone, Copy)]
struct Surface {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// How many of its rows, at the bottom, are not the page's (the sheet of what is given apart): nothing of the page is
    /// drawn there.
    below: i32,
    pipeline: u32,
}

pub struct Renderer {
    /// The framebuffer of its own the next frame is drawn into (a page host's surface), which backdrops and blends can
    /// read in place of a target the page is drawn into first; None: it cannot be read.
    pub output: Option<u32>,
    window: i32,
    shader: i32,
    pipeline: u32,
    layer_pipeline: u32,
    composite_pipeline: u32,
    /// The pipelines of `BLEND_ADD`, `BLEND_SUBTRACT` and `BLEND_INVERT`, once a layer is drawn with them.
    adding: Option<[u32; 3]>,
    mask_pipeline: u32,
    replace_pipeline: u32,
    frame_ubo: u32,
    /// The quads' instances (dynamic, grows).
    vbo: u32,
    vao: u32,
    /// The four corners, as (right, bottom), and one quad's six indices: fixed.
    corners: u32,
    ibo: u32,
    capacity: usize,
    vertices: Vec<f32>,
    /// The order the items are drawn in (`order`), its room kept from frame to frame.
    order: crate::order::Order,
    last_projection: (i32, i32),
    /// Layers' targets kept from frame to frame (a few), and whether the engine has none.
    targets: Vec<LayerTarget>,
    without_targets: bool,
    /// Whether the engine's UI shader composes a layer's target through a colour matrix (mode 7: engine_ui_shader_modes
    /// 8 or more), and blurs (mode 8: 9 or more, which blur() and drop-shadow() are drawn with; without it a filter is
    /// drawn as its colour matrices only); FROG_UI_FILTER_COMPOSITE=0 as if it had none (FrogUI's ShaderModes).
    filtered_composite: bool,
    blur_composite: bool,
    /// Whether it blurs with mirrored edges (mode 9: modes 10 or more), which a backdrop is drawn with, and blends a
    /// picture with its backdrop (mode 10: 11 or more); without them backdrops are not drawn and blends lay over as usual.
    mirror_composite: bool,
    blend_composite: bool,
    sheet: Sheet,
    /// How many of the next frame's last rows have nothing behind them: the pieces that stay of a page its window moves.
    pub nothing_below: i32,
    frame: u64,
}

impl Renderer {
    pub fn new(e: &Engine, window: i32) -> Result<Renderer, String> {
        unsafe {
            let vs = (e.engine_get_builtin_shader)(c("ui_instanced.vert").as_ptr());
            let fs = (e.engine_get_builtin_shader)(c("ui.frag").as_ptr());
            if vs.is_null() || fs.is_null() {
                return Err("the engine has no built-in ui shader".into());
            }
            let shader = (e.create_shader)(vs, fs, window);
            if shader <= 0 {
                return Err("the engine could not build the ui shader".into());
            }
            // Depth off, standard alpha: the UI draws in submission order.
            let pipeline = (e.create_pipeline)(BLEND_ALPHA, false, 0, GL_FILL, window);
            // Layers: drawn into a transparent target with the alpha accumulated as coverage, then laid over the window
            // premultiplied.
            let layer_pipeline = (e.create_pipeline)(BLEND_LAYER, false, 0, GL_FILL, window);
            let composite_pipeline = (e.create_pipeline)(BLEND_PREMULTIPLIED, false, 0, GL_FILL, window);
            // Mask layers (background-clip: text, mask-image): what they show, times their mask.
            let mask_pipeline = (e.create_pipeline)(BLEND_MULTIPLY, false, 0, GL_FILL, window);
            // A blend's result written in place (blend mode 10).
            let replace_pipeline = (e.create_pipeline)(BLEND_REPLACE, false, 0, GL_FILL, window);
            (e.use_shader)(shader, window);
            (e.shader_set_int)(shader, c("uTexture").as_ptr(), 0, window);
            (e.shader_bind_uniform_block)(shader, c("Frame").as_ptr(), 0, window);
            (e.shader_bind_uniform_block)(shader, c("Draw").as_ptr(), 1, window);
            let frame_ubo = (e.create_uniform_buffer)(FRAME_BYTES, 0, window);
            // The Draw block (model, tint, background) the engine's shaders share; the ui shader reads none of it.
            (e.create_uniform_buffer)(96, 1, window);
            // The corners as (right, bottom), and one quad's two triangles: (TL, TR, BR) and (TL, BR, BL).
            let mut corners = [0f32, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
            let corners = (e.buffer_create)(corners.as_mut_ptr(), corners.len() as i32, window);
            let mut indices = [0u32, 1, 2, 0, 2, 3];
            let ibo = (e.index_buffer_create)(indices.as_mut_ptr(), indices.len() as i32, window);
            let shader_modes = match e.optional.engine_ui_shader_modes {
                Some(modes) if std::env::var("FROG_UI_FILTER_COMPOSITE").as_deref() != Ok("0") => modes(),
                _ => 0,
            };
            let without_targets = e.optional.engine_create_render_target_ex.is_none()
                || e.optional.render_target_push_rt.is_none()
                || e.optional.render_target_pop_rt.is_none();
            let mut r = Renderer {
                output: None,
                window,
                shader,
                pipeline,
                layer_pipeline,
                composite_pipeline,
                adding: None,
                mask_pipeline,
                replace_pipeline,
                frame_ubo,
                vbo: 0,
                vao: 0,
                corners,
                ibo,
                capacity: 0,
                vertices: Vec::new(),
            order: Default::default(),
                last_projection: (-1, -1),
                targets: Vec::new(),
                without_targets,
                filtered_composite: shader_modes >= 8,
                blur_composite: shader_modes >= 9,
                mirror_composite: shader_modes >= 10,
                blend_composite: shader_modes >= 11,
                sheet: Sheet::default(),
                nothing_below: 0,
                frame: 0,
            };
            r.ensure(e, INITIAL_QUADS);
            Ok(r)
        }
    }

    fn ensure(&mut self, e: &Engine, quads: usize) {
        if self.capacity >= quads {
            return;
        }
        let mut capacity = INITIAL_QUADS;
        while capacity < quads && capacity < MAX_QUADS * 2 {
            capacity *= 2;
        }
        unsafe {
            if self.vbo != 0 {
                (e.vertex_layout_delete)(self.vao, self.window);
                (e.buffer_delete)(self.vbo, self.window);
            }
            let bytes = capacity * FLOATS_PER_QUAD * 4;
            self.vbo = (e.buffer_create_dynamic)(bytes as i32, self.window);
            // The corner per vertex (location 0), the quad per instance (1-8), as ui_instanced.vert reads them.
            let corner = [VertexAttribute { location: 0, component_count: 2, stride_floats: 2, offset_floats: 0, divisor: 0 }];
            self.vao = (e.vertex_layout_create)(self.corners, corner.as_ptr(), 1, self.window);
            let s = FLOATS_PER_QUAD as i32;
            let instance: Vec<VertexAttribute> = (0..8)
                .map(|i| VertexAttribute { location: 1 + i as u32, component_count: 4, stride_floats: s, offset_floats: 4 * i, divisor: 1 })
                .collect();
            (e.vertex_layout_add_attributes)(self.vao, self.vbo, instance.as_ptr(), instance.len() as i32, self.window);
            (e.vertex_layout_set_index_buffer)(self.vao, self.ibo, self.window);
        }
        self.capacity = capacity;
    }

    /// Gives the CPU copy of the vertices, the dynamic instance VBO, and any cached off-screen layer targets back (at
    /// rest; the next frame makes what it needs again).
    pub fn release(&mut self, e: &Engine) {
        self.vertices = Vec::new();
        if self.capacity > 0 {
            unsafe {
                (e.vertex_layout_delete)(self.vao, self.window);
                (e.buffer_delete)(self.vbo, self.window);
            }
            self.vao = 0;
            self.vbo = 0;
            self.capacity = 0;
        }
        if !self.targets.is_empty() {
            if let Some(destroy) = e.optional.engine_destroy_render_target_ex {
                for t in self.targets.drain(..) {
                    unsafe { destroy(t.fbo, t.color, t.depth) };
                }
            } else {
                self.targets.clear();
            }
        }
    }

    /// The layer targets kept, and their bytes (FROGLIGHT_STATS).
    pub fn target_stats(&self) -> (usize, usize) {
        (self.targets.len(), self.targets.iter().map(LayerTarget::bytes).sum())
    }

    /// Lets go of the layer targets the last frame drawn did not use, once frames are rare (main.rs: SlowPresents). The
    /// stale ones go only 120 frames after their last use, and the whole pool only after two seconds without a frame,
    /// which VS Code's caret, blinking twice a second, never leaves: a menu, a hover or a dialog closed long ago kept
    /// its targets of up to the window's size. Those the last frame used stay: the next blink draws the same layers.
    /// Gives how many went and their bytes, then how many stay and theirs.
    pub fn release_unused_targets(&mut self, e: &Engine) -> ((usize, usize), (usize, usize)) {
        let unused = LayerTarget::unused_in(&mut self.targets, self.frame);
        let gone = (unused.len(), unused.iter().map(LayerTarget::bytes).sum());
        if let Some(destroy) = e.optional.engine_destroy_render_target_ex {
            for t in unused {
                unsafe { destroy(t.fbo, t.color, t.depth) };
            }
        }
        (gone, (self.targets.len(), self.targets.iter().map(LayerTarget::bytes).sum()))
    }

    /// Before a page host's frame: how many rows its surface needs under the page for the things given apart
    /// (`-unbound-layer()`), 0 without any. The next `draw`, given a surface that has them (`sheet_in`), draws each there.
    pub fn plan_sheet(&mut self, list: &DrawList, fb_w: i32, fb_h: i32, scale: f32) -> i32 {
        self.sheet.places.clear();
        self.sheet.drawn.clear();
        self.sheet.fbo = 0;
        let any = list.has_layers && self.blur_composite && !self.without_targets && list.filters.iter().any(|f| f.apart().is_some());
        if !any {
            self.sheet.rows = 0;
            return 0;
        }
        let mut things = apart_boxes(list, list.items.len().min(MAX_QUADS), scale, fb_w, fb_h);
        let taken = arrange(&mut things, fb_w, fb_h.saturating_mul(SHEET_MOST));
        let rows = (taken + SHEET_STEP - 1) / SHEET_STEP * SHEET_STEP;
        if rows > self.sheet.rows || rows * 2 < self.sheet.rows {
            self.sheet.rows = rows;
        }
        // (From the surface's top: under the page.)
        for (_, a) in &mut things {
            a.v += fb_h;
        }
        self.sheet.places = things;
        self.sheet.rows
    }

    /// The framebuffer the next `draw` draws on, bound already: the page's rows, then those `plan_sheet` asked for.
    pub fn sheet_in(&mut self, fbo: u32) {
        self.sheet.fbo = fbo;
    }

    /// The things of the page the last frame drew apart, in the order they are painted.
    pub fn apart(&self) -> &[Apart] {
        &self.sheet.drawn
    }

    /// The layers of the list: paired, bounded on the surface, each given how it is drawn; and each item's layer (at a
    /// mark: its index, -1 for an unpaired one).
    fn plan_layers(&mut self, e: &Engine, list: &DrawList, count: usize, scale: f32, fb_w: i32, fb_h: i32) -> (Vec<Layer>, Vec<i32>, Option<usize>) {
        let items = &list.items[..count];
        let mut layers: Vec<Layer> = Vec::new();
        let mut layer_at = vec![-1i32; count];
        let mut bounds = vec![Rect::default(); count];
        let mut open: Vec<usize> = Vec::new();
        // The nearest layer around each whose masked part it is in.
        let mut masked_in: Vec<Option<usize>> = Vec::new();
        // The targets the layers drawn into one want, taken once all are planned (`take_targets`).
        let mut wants: Vec<Want> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            match item.kind {
                ItemKind::LayerBegin => {
                    masked_in.push(open.iter().rev().copied().find(|&k| layers[k].mask_at.is_some()));
                    let index = (item.texture as usize).checked_sub(1).filter(|&f| f < list.filters.len());
                    let filter = index.map(|f| &list.filters[f]);
                    // A blur or a shadow drawn step by step where the engine blurs; elsewhere its colours only.
                    let effects = filter.is_some_and(|f| !f.is_color_only()) && self.blur_composite;
                    let matrix = match item.matrix {
                        0 => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                        m => list.matrices.get(m as usize - 1).copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
                    };
                    layers.push(Layer {
                        begin: i,
                        end: None,
                        alpha: item.thickness,
                        filter: if effects { None } else { filter.and_then(|f| f.color_matrix()) },
                        effects: if effects { index } else { None },
                        clip: item.clip,
                        effect_scale: scale * (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt(),
                        pixel_scale: scale,
                        effect_matrix: matrix,
                        second: (0, 0, 0, 0),
                        third: (0, 0, 0, 0),
                        mask_at: None,
                        isolated: DrawList::is_isolated(item),
                        is_backdrop: false,
                        is_root: false,
                        group: 0,
                        on_output: false,
                        blend: if self.blend_composite && !effects { DrawList::blend_of(item) } else { 0 },
                        plane: DrawList::plane_of(item),
                        mode: LayerMode::Fold,
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                        target_w: 0,
                        target_h: 0,
                        fbo: 0,
                        color: 0,
                    });
                    layer_at[i] = layers.len() as i32 - 1;
                    open.push(layers.len() - 1);
                }
                ItemKind::Backdrop => {
                    bounds[i] = on_surface(list, item, scale);
                    let backdrop = self.plan_backdrop(list, item, i, scale, fb_w, fb_h);
                    if backdrop.mode == LayerMode::Target {
                        // In use at its own item only: copied into, filtered and laid down there.
                        let layer = layers.len();
                        let sizes = match backdrop.effects {
                            Some(f) => step_sizes(&list.filters[f], (backdrop.w, backdrop.h), backdrop.effect_scale, true),
                            None => [(backdrop.w, backdrop.h); 3],
                        };
                        wants.extend(STEPS.into_iter().zip(sizes).map(|(slot, (w, h))| Want { layer, slot, w, h, span: (i, i) }));
                    }
                    masked_in.push(None);
                    layers.push(backdrop);
                    layer_at[i] = layers.len() as i32 - 1;
                }
                ItemKind::LayerEnd => {
                    if let Some(index) = open.pop() {
                        layers[index].end = Some(i);
                        layer_at[i] = index as i32;
                    }
                }
                ItemKind::LayerMask => {
                    // The layer it is in becomes a mask layer (its first mark only).
                    if let Some(&owner) = open.last() {
                        layer_at[i] = owner as i32;
                        if layers[owner].mask_at.is_none() {
                            layers[owner].mask_at = Some(i);
                        }
                    }
                }
                _ => bounds[i] = on_surface(list, item, scale),
            }
        }
        // Inner layers first (a layer's own mode is decided once those inside it are).
        for l in (0..layers.len()).rev() {
            if layers[l].is_backdrop {
                continue; // planned where it was met
            }
            let Some(end) = layers[l].end else { continue }; // never closed: its marks fold
            if layers[l].alpha <= 1.0 / 510.0 {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            let (mut nested, mut drawn, mut textured) = (false, 0usize, false);
            let mut next = layers[l].begin + 1;
            while next < end {
                let i = next;
                next += 1;
                // A layer inside that draws nothing (planned already: inner layers first): nothing it holds counts. Its
                // items made the layer around it draw something: VS Code's editor, at rest, opened a clip-path's layer the
                // size of the editor for a glyph inside a layer of alpha 0.
                if let Some(end) = skipped_layer_end(items, &layers, &layer_at, i) {
                    next = end + 1;
                    continue;
                }
                // An image's pixels cannot take a colour matrix through their tint.
                let pictured = |item: &Item| (item.texture as usize).checked_sub(1).and_then(|s| list.shapes.get(s)).is_some_and(|s| s.image != 0);
                if items[i].kind == ItemKind::Image || items[i].kind == ItemKind::Shape && pictured(&items[i]) {
                    textured = true;
                }
                match items[i].kind {
                    ItemKind::LayerBegin => {
                        let inner = layer_at[i];
                        if inner >= 0 && layers[inner as usize].mode == LayerMode::Target {
                            nested = true;
                            // A filtered layer inside reaches past its items: its picture's bounds count.
                            let n = &layers[inner as usize];
                            if n.effects.is_some() {
                                (x0, y0) = (x0.min(n.x as f32), y0.min(n.y as f32));
                                (x1, y1) = (x1.max((n.x + n.w) as f32), y1.max((n.y + n.h) as f32));
                            }
                        }
                    }
                    ItemKind::LayerEnd | ItemKind::LayerMask => {}
                    _ => {
                        // A filtered layer's items in the clip it was opened in are drawn whole (that clip is its
                        // picture's, applied when the picture is laid down): what lies past it still blurs into it.
                        let r = if layers[l].effects.is_some() && layers[l].clip >= 0 && items[i].clip == layers[l].clip {
                            on_surface_clipped(list, &items[i], scale, false)
                        } else {
                            bounds[i]
                        };
                        if r.w <= 0.0 || r.h <= 0.0 {
                            continue;
                        }
                        (x0, y0, x1, y1) = (x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom()));
                        drawn += 1;
                    }
                }
            }
            // An isolated layer in a mask layer's masked part (a clip-path's content): its picture is multiplied into the
            // mask, and must clear it wherever the content shows nothing, so it covers all of the mask layer's picture
            // (`masked_box`: where the mask and what it shows meet). Its items' bounds alone left the rest of the shape
            // showing the mask (white): a box drawing only some of its borders (VsCompiled's connected editor tab, its
            // right border only: a picture 5 px wide on a tab's mask). When the layer is all the masked part shows, as
            // a clip-path's and a rounded clip's are, that box lies within its own.
            if layers[l].isolated && drawn > 0 {
                let begin = layers[l].begin;
                let owner = masked_in[l].filter(|&k| layers[k].end.is_some());
                // A rectangle alone (an icon's: a colour through a mask) needs no picture of its own: its shader writes
                // where it covers nothing too, and the mask layer's box is no larger than it (`covers_mask`).
                if let Some(owner) = owner
                    && layers[l].filter.is_none()
                    && layers[l].effects.is_none()
                    && layers[l].blend == 0
                    && layers[owner].mask_at.is_some_and(|at| at + 1 == begin)
                    && layers[owner].end == Some(end + 1)
                    && one_rectangle(&items[begin + 1..end], list, scale)
                    && covers_mask(&items[layers[owner].begin + 1..begin - 1], &items[begin + 1], list)
                {
                    layers[l].mode = LayerMode::Fold;
                    continue;
                }
                if let Some(owner) = owner
                    && let (Some(at), Some(owner_end)) = (layers[owner].mask_at, layers[owner].end)
                    && let Some(r) = masked_box(items, &bounds, &layers, &layer_at, (layers[owner].begin, at, owner_end))
                {
                    (x0, y0, x1, y1) = (x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom()));
                }
            }
            // A mask layer's picture is its mask times what follows it: only where the two meet, not all of its mask.
            // The rounded clip of VS Code's editor opened its mask, the editor's size, for the minimap and an image of 197
            // x 68 at its corners: two targets of 2176 x 1600, 27 MB of GPU memory, held at rest, and cleared each frame.
            if let Some(at) = layers[l].mask_at {
                let Some(r) = masked_box(items, &bounds, &layers, &layer_at, (layers[l].begin, at, end)) else {
                    layers[l].mode = LayerMode::Skip;
                    continue;
                };
                (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
            }
            // A mask layer whose masked part draws nothing (what it holds skipped or out of the surface): nothing at all, its
            // mask included. Its mask's coverage, never multiplied, would be drawn as white over what lies under it (a
            // rounded clip's mask opened for a layer whose content is out of the window).
            if let Some(m) = layers[l].mask_at
                && !masked_part_draws(items, &bounds, &layers, &layer_at, m + 1, end)
            {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            if drawn == 0 {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            // A blur or a shadow: a target always, grown by how far the filter reaches (what lies that far outside the surface
            // still blurs into it), and two more for its steps.
            if let Some(index) = layers[l].effects {
                let reach = list.filters[index].reach(layers[l].effect_scale) as f32;
                let (ex, ey) = ((x0 - reach).max(-reach).floor() as i32, (y0 - reach).max(-reach).floor() as i32);
                let ew = (x1 + reach).min(fb_w as f32 + reach).ceil() as i32 - ex;
                let eh = (y1 + reach).min(fb_h as f32 + reach).ceil() as i32 - ey;
                let span = (layers[l].begin, end);
                if ew <= 0 || eh <= 0 || !self.may_take_targets(e) {
                    // No room (or no targets): its colours only, folded.
                    let layer = &mut layers[l];
                    (layer.effects, layer.mode, layer.filter) = (None, LayerMode::Fold, list.filters[index].color_matrix());
                    continue;
                }
                let layer = &mut layers[l];
                (layer.mode, layer.x, layer.y, layer.w, layer.h) = (LayerMode::Target, ex, ey, ew, eh);
                // (Only given apart: it has no step, and needs its picture's target alone.)
                let steps = pass_count(&list.filters[index]) > 0;
                let sizes = step_sizes(&list.filters[index], (ew, eh), layer.effect_scale, false);
                for (slot, (w, h)) in STEPS.into_iter().zip(sizes).take(if steps { 3 } else { 1 }) {
                    wants.push(Want { layer: l, slot, w, h, span });
                }
                continue;
            }
            // A filtered layer holding images or an inner layer drawn into a target: a target of its own, composed through
            // its matrix; on an engine that cannot compose through one, folded (its images unfiltered), and so is any
            // filtered layer there (mode 7 would be the saturation/value square of an older engine).
            let filtered_pixels = layers[l].filter.is_some() && (textured || nested);
            if layers[l].filter.is_some() && !self.filtered_composite {
                layers[l].mode = LayerMode::Fold;
                continue;
            }
            // A filtered layer at full alpha still needs a target when its items overlap: Edge blends what the layer holds,
            // then filters the picture (black text on a white box through sepia(1) keeps its tint), which folding loses;
            // items side by side are folded. A mask layer always takes a target (its picture is the mask times what
            // follows it). FrogUI's e7a4bfaa and 3fd9d1de.
            if layers[l].filter.is_none() && layers[l].alpha >= 0.999 && layers[l].mask_at.is_none() && !layers[l].isolated {
                layers[l].mode = LayerMode::Fold;
                continue;
            }
            // Whether two of its items overlap (glyphs of one text among themselves do not count: their ink seldom
            // does): if none does, its alpha on each item paints the same picture.
            let mut overlap = filtered_pixels || layers[l].mask_at.is_some() || layers[l].isolated || nested || drawn > 256;
            if !overlap {
                let begin = layers[l].begin + 1;
                'pairs: for i in begin..end {
                    if items[i].kind.is_layer_mark() || bounds[i].w <= 0.0 {
                        continue;
                    }
                    for j in i + 1..end {
                        if items[j].kind.is_layer_mark() || bounds[j].w <= 0.0 {
                            continue;
                        }
                        if items[i].kind == ItemKind::Glyph && items[j].kind == ItemKind::Glyph {
                            continue;
                        }
                        if overlaps(&shrunk(bounds[i]), &shrunk(bounds[j])) {
                            overlap = true;
                            break 'pairs;
                        }
                    }
                }
            }
            if !overlap {
                layers[l].mode = LayerMode::Fold;
                continue;
            }
            // (A turned picture keeps the clear pixels around it where it ends at the surface's edge too: it is smoothed there.)
            let edge = if layers[l].plane != 0 { TURNED_EDGE } else { 0 };
            let (bx, by) = ((x0.floor() as i32).max(-edge), (y0.floor() as i32).max(-edge));
            let (bw, bh) = ((x1.ceil() as i32).min(fb_w + edge) - bx, (y1.ceil() as i32).min(fb_h + edge) - by);
            if bw <= 0 || bh <= 0 {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            let span = (layers[l].begin, end);
            if !self.may_take_targets(e) {
                layers[l].mode = LayerMode::Fold;
                continue;
            }
            let layer = &mut layers[l];
            (layer.mode, layer.x, layer.y, layer.w, layer.h) = (LayerMode::Target, bx, by, bw, bh);
            wants.push(Want { layer: l, slot: Slot::First, w: bw, h: bh, span });
            // A blend mode: room for its picture and what is under it side by side (else laid over as usual).
            if layers[l].reads_under() {
                wants.push(Want { layer: l, slot: Slot::Side, w: 2 * bw, h: bh, span });
            } else if layers[l].blend == BLEND_PLUS_LIGHTER {
                match added_onto(items, &layers, &layer_at, l) {
                    // (Added to nothing: laid down as usual.)
                    Onto::Nothing => layers[l].blend = 0,
                    // (For its alpha, once it is drawn.)
                    Onto::Room => wants.push(Want { layer: l, slot: Slot::Second, w: bw, h: bh, span: (end, end) }),
                    Onto::Unknown => {}
                }
                let window = self.window;
                self.adding.get_or_insert_with(|| [BLEND_ADD, BLEND_SUBTRACT, BLEND_INVERT].map(|mode| unsafe { (e.create_pipeline)(mode, false, 0, GL_FILL, window) }));
            }
        }
        group(items, &bounds, &mut layers, &layer_at, &mut wants);
        self.take_targets(e, list, &mut layers, wants);
        // Backdrops and blends read what was drawn under them: the page goes into a target of the whole surface, laid down
        // at the end (without one, the backdrops are not drawn and the blends lay over as usual).
        let mut root = None;
        let reads = layers.iter().any(|l| l.mode == LayerMode::Target && (l.is_backdrop || l.reads_under()));
        if reads {
            // The whole frame: it is drawn into from the first item to the last. (The surface itself where it can be read
            // and the page covers it before anything reads it, the same picture then: a target of a Retina window's size
            // is 16 MB, and laying it down draws every pixel again.)
            let output = self.output.filter(|_| covers_surface(items, list, scale, (fb_w, fb_h)));
            let target = match output {
                Some(fbo) => Some((fbo, 0, fb_w, fb_h)),
                None => self.acquire_target(e, fb_w, fb_h, (0, usize::MAX)),
            };
            match target {
                Some((fbo, color, tw, th)) => {
                    layers.push(Layer {
                        begin: usize::MAX,
                        end: Some(count),
                        alpha: 1.0,
                        filter: None,
                        effects: None,
                        clip: -1,
                        effect_scale: scale,
                        pixel_scale: scale,
                        effect_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                        second: (0, 0, 0, 0),
                        third: (0, 0, 0, 0),
                        mask_at: None,
                        isolated: false,
                        is_backdrop: false,
                        is_root: true,
                        group: 0,
                        on_output: output.is_some(),
                        blend: 0,
                        plane: 0,
                        mode: LayerMode::Target,
                        x: 0,
                        y: 0,
                        w: fb_w,
                        h: fb_h,
                        target_w: tw,
                        target_h: th,
                        fbo,
                        color,
                    });
                    root = Some(layers.len() - 1);
                }
                None => {
                    for layer in &mut layers {
                        if layer.is_backdrop {
                            layer.mode = LayerMode::Skip;
                        }
                        layer.blend = if layer.reads_under() { 0 } else { layer.blend };
                    }
                }
            }
        }
        if trace_layers() {
            for (l, layer) in layers.iter().enumerate() {
                // What made it that big: the widest item it holds, and how many it holds.
                let mut widest = (0.0f32, 0usize);
                if layer.begin != usize::MAX {
                    for i in layer.begin + 1..layer.end.unwrap_or(layer.begin + 1) {
                        let r = bounds[i];
                        if r.w * r.h > widest.0 {
                            widest = (r.w * r.h, i);
                        }
                    }
                }
                println!(
                    "[FrogLight]   layer {l} widest item {} ({:?}) {:?}, clip {}",
                    widest.1, items[widest.1.min(count - 1)].kind, bounds[widest.1.min(count - 1)], items[widest.1.min(count - 1)].clip
                );
                println!(
                    "[FrogLight] layer {l}: items {}..{:?} of {count}, alpha {:.3}{}{}{}{}, {:?} at {},{} {}x{}",
                    layer.begin,
                    layer.end,
                    layer.alpha,
                    if layer.filter.is_some() { ", filtered" } else { "" },
                    layer.effects.map(|f| format!(", {} filter steps", list.filters[f].ops.len())).unwrap_or_default(),
                    if layer.is_backdrop { ", backdrop" } else if layer.is_root { ", root" } else if layer.isolated { ", isolated" } else { "" },
                    if layer.blend != 0 { format!(", blend {}", layer.blend) } else { String::new() },
                    layer.mode,
                    layer.x,
                    layer.y,
                    layer.w,
                    layer.h
                );
            }
        }
        (layers, layer_at, root)
    }

    /// A backdrop (`DrawList::add_backdrop`): its box on the pixel grid within the surface, and its three targets of that
    /// size, asked for with the layers'; not drawn (Skip) without them, or on an engine without the mirrored blur (FrogUI's
    /// PlanBackdrop).
    #[allow(clippy::too_many_arguments)]
    fn plan_backdrop(&self, list: &DrawList, item: &Item, index: usize, scale: f32, fb_w: i32, fb_h: i32) -> Layer {
        let filter = (item.texture as usize).checked_sub(1).filter(|&f| f < list.filters.len());
        let matrix = match item.matrix {
            0 => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            m => list.matrices.get(m as usize - 1).copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        };
        let mut b = Layer {
            begin: index,
            end: Some(index),
            alpha: item.thickness,
            filter: None,
            effects: filter,
            clip: item.clip,
            effect_scale: scale * (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt(),
            pixel_scale: scale,
            effect_matrix: matrix,
            second: (0, 0, 0, 0),
            third: (0, 0, 0, 0),
            mask_at: None,
            isolated: false,
            is_backdrop: true,
            is_root: false,
            group: 0,
            on_output: false,
            blend: 0,
            plane: 0,
            mode: LayerMode::Skip,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            target_w: 0,
            target_h: 0,
            fbo: 0,
            color: 0,
        };
        if filter.is_none() || !self.mirror_composite || item.thickness <= 1.0 / 510.0 {
            return b;
        }
        // Its box, on_surface's margin for antialiasing taken off, on whole pixels, within the surface.
        let r = on_surface_clipped(list, item, scale, false);
        let (x0, y0) = (((r.x + 2.0).floor() as i32).max(0), ((r.y + 2.0).floor() as i32).max(0));
        let (x1, y1) = (((r.right() - 2.0).ceil() as i32).min(fb_w), ((r.bottom() - 2.0).ceil() as i32).min(fb_h));
        if x1 <= x0 || y1 <= y0 {
            return b;
        }
        (b.mode, b.x, b.y, b.w, b.h) = (LayerMode::Target, x0, y0, x1 - x0, y1 - y0);
        b
    }

    /// A target of at least this size not in use for `span`'s items this frame (sizes rounded up to 64 pixels, a few
    /// kept); None without render targets (the layer's alpha is folded instead).
    /// Whether a layer can be given a target: the engine makes them, and has not failed to.
    fn may_take_targets(&self, e: &Engine) -> bool {
        !self.without_targets && e.optional.engine_create_render_target_ex.is_some()
    }

    /// The targets the planned layers want, taken largest first: a smaller layer then shares a target a larger one took
    /// (`LayerTarget::pick`, within four times its area) instead of the larger finding none its size and taking one more.
    /// Planned innermost first, the layers asked for theirs smallest first: VS Code's editor took a target for each of
    /// its three sizes of layer, and kept all three. A layer whose target is not had (the engine could make none): folded,
    /// a blur's colours only, a blend laid over as usual.
    fn take_targets(&mut self, e: &Engine, list: &DrawList, layers: &mut [Layer], mut wants: Vec<Want>) {
        Want::largest_first(&mut wants);
        for want in wants {
            if layers[want.layer].mode != LayerMode::Target {
                continue; // folded already: another of its targets was not had
            }
            let target = self.acquire_target(e, want.w, want.h, want.span);
            let layer = &mut layers[want.layer];
            match (target, want.slot) {
                (Some(t), Slot::First) => (layer.fbo, layer.color, layer.target_w, layer.target_h) = t,
                (Some(t), Slot::Second | Slot::Side) => layer.second = t,
                (Some(t), Slot::Third) => layer.third = t,
                (None, _) if layer.is_backdrop => layer.mode = LayerMode::Skip,
                (None, Slot::Side) => layer.blend = 0,
                (None, Slot::Second) if layer.blend == BLEND_PLUS_LIGHTER => {}
                (None, _) => match layer.effects {
                    Some(index) => (layer.effects, layer.mode, layer.filter) = (None, LayerMode::Fold, list.filters[index].color_matrix()),
                    None => layer.mode = LayerMode::Fold,
                },
            }
        }
    }

    fn acquire_target(&mut self, e: &Engine, w: i32, h: i32, span: Span) -> Option<(u32, u32, i32, i32)> {
        if self.without_targets {
            return None;
        }
        let frame = self.frame;
        let (tw, th) = ((w + 63) / 64 * 64, (h + 63) / 64 * 64);
        if let Some(k) = LayerTarget::pick(&self.targets, frame, tw, th, span) {
            let t = &mut self.targets[k];
            t.take(frame, span);
            return Some((t.fbo, t.color, t.w, t.h));
        }
        // Room for a new one: the unused ones beyond a reasonable working pool let go (a filtered layer takes three, and
        // VS Code's tab/badge masks + shadows can use 12–20 in a single frame).
        if self.targets.len() >= 24 {
            let destroy = e.optional.engine_destroy_render_target_ex;
            self.targets.retain(|t| {
                if t.frame == frame {
                    return true;
                }
                if let Some(destroy) = destroy {
                    unsafe { destroy(t.fbo, t.color, t.depth) };
                }
                false
            });
        }
        let create = e.optional.engine_create_render_target_ex?;
        let (mut fbo, mut color, mut depth) = (0u32, 0u32, 0u32);
        if unsafe { create(tw, th, 1, 0, 1, &mut fbo, &mut color, &mut depth) } != 0 || fbo == 0 {
            self.without_targets = true;
            return None;
        }
        self.targets.push(LayerTarget { fbo, color, depth, w: tw, h: th, frame, busy: vec![span], taken: span });
        Some((fbo, color, tw, th))
    }

    /// Draws a frame's list on the bound framebuffer (`fb_w`×`fb_h` physical pixels, `scale` physical per logical).
    /// After `plan_sheet` and `sheet_in`: it has that many rows more, under the page, where what is given apart is drawn.
    pub fn draw(&mut self, e: &Engine, list: &DrawList, fb_w: i32, fb_h: i32, scale: f32, clear: u32) {
        let sheet = std::mem::take(&mut self.sheet.fbo);
        let mut places = std::mem::take(&mut self.sheet.places);
        if sheet == 0 {
            places.clear();
        }
        let nothing = std::mem::take(&mut self.nothing_below);
        let below = if places.is_empty() { 0 } else { self.sheet.rows };
        if below > 0 {
            // (A surface with a sheet is not the page's size: backdrops read a target of their own, not the surface.)
            self.output = None;
        }
        unsafe {
            let ch = |shift: u32| ((clear >> shift) & 0xFF) as f32 / 255.0;
            (e.set_clear_color_rt)(ch(24), ch(16), ch(8), ch(0));
            (e.clear_rt)();
            if below + nothing > 0 {
                // (Nothing behind what is given apart, nor behind what stays of a page that is moved.)
                (e.engine_set_scissor_rt)(0, 0, fb_w, below + nothing);
                (e.engine_scissor_enable_rt)(true);
                (e.set_clear_color_rt)(0.0, 0.0, 0.0, 0.0);
                (e.clear_rt)();
                (e.engine_scissor_enable_rt)(false);
            }
        }
        let count = list.items.len().min(MAX_QUADS);
        if list.items.len() > MAX_QUADS {
            eprintln!("froglight: {} quads asked, {MAX_QUADS} drawn", list.items.len());
        }
        if count == 0 {
            return;
        }
        self.frame += 1;
        let items = &list.items[..count];
        // Layers: each one's bounds on the surface and how it is drawn (into a target of its own, its alpha folded into its
        // items, or not at all).
        let (layers, layer_at, root) =
            if list.has_layers { self.plan_layers(e, list, count, scale, fb_w, fb_h) } else { (Vec::new(), Vec::new(), None) };
        // The instances: a turned image is nine quads, a layer drawn into a target one (its composite), its marks none; a
        // large ring (a shape's border) four bands.
        let banded: usize = items.iter().filter(|i| i.kind == ItemKind::Shape).map(|i| shape_bands(i, list, scale).len() - 1).sum();
        let mut instances = count + banded;
        if !layers.is_empty() || !list.matrices.is_empty() {
            // The root's composite.
            instances = usize::from(root.is_some())
                + banded
                + items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| match item.kind {
                        ItemKind::LayerBegin | ItemKind::LayerMask => 0,
                        ItemKind::Backdrop => {
                            // Its copy, its filter's steps, its corners, its composite.
                            match layer_at[i] {
                                at if at >= 0 && layers[at as usize].mode == LayerMode::Target => backdrop_pass_count(&layers[at as usize], list) + 1,
                                _ => 0,
                            }
                        }
                        ItemKind::LayerEnd => {
                            let target = layer_at[i] >= 0 && layers[layer_at[i] as usize].mode == LayerMode::Target;
                            // A filtered layer's steps: an instance each; a blend's two copies.
                            let passes = if target { layers[layer_at[i] as usize].effects.map_or(0, |f| pass_count(&list.filters[f])) } else { 0 };
                            let blend = match layers.get(layer_at[i].max(0) as usize) {
                                Some(layer) if target && layer.blend == BLEND_PLUS_LIGHTER => 4,
                                Some(layer) if target && layer.blend != 0 => 2,
                                _ => 0,
                            };
                            usize::from(target) + passes + blend
                        }
                        _ if feathers(item) => FEATHER_QUADS,
                        _ => 1,
                    })
                    .sum::<usize>();
        }
        self.ensure(e, instances.max(1));
        self.vertices.clear();
        self.vertices.reserve(instances * FLOATS_PER_QUAD);
        let mut batches: Vec<Batch> = Vec::new();
        let (mut texture, mut clip, mut start, mut run, mut matrix) = (0u32, i32::MIN, 0usize, 0usize, 0u32);
        let mut cursor = 0usize;
        // Inside folded layers, their alphas multiplied and their colour matrices composed (the innermost first); inside a
        // layer not drawn, how deep.
        let (mut fold, mut skipped, mut folds) = (1f32, 0usize, Vec::<(f32, Option<ColorMatrix>)>::new());
        let mut fold_filter: Option<ColorMatrix> = None;
        // Inside a filtered layer's target: the clip it was opened in, which its items are drawn without (its picture is
        // laid down within it).
        let (mut lifted, mut lifts) = (-1i32, Vec::<i32>::new());
        // A mask layer without a target (none to be had): its mask left out, what it shows drawn unclipped; inside a mask
        // layer's mask, its glyphs drawn with the black text's coverage table.
        let mut mask_skip_until: Option<usize> = None;
        let mut masking: Vec<bool> = Vec::new();
        // The layers whose targets are drawn into, the innermost last (the root first, when there is one): what a backdrop
        // reads and draws into, what a blend is laid onto.
        let mut drawn_into: Vec<usize> = Vec::new();
        // What of the list was given apart, by the item its layer begins at.
        let mut given = Vec::<(usize, Apart)>::new();
        let on_output = root.is_some_and(|r| layers[r].on_output);
        if let Some(root) = root {
            if !on_output {
                batches.push(Batch::Push(root));
            }
            drawn_into.push(root);
        }
        let mut ordering = std::mem::take(&mut self.order);
        for &(i, cut) in ordering.of(list, count, scale) {
            let i = i as usize;
            let item = &Item { clip: cut, ..items[i] };
            if item.kind == ItemKind::Backdrop {
                let index = layer_at[i];
                if skipped > 0 || index < 0 || layers[index as usize].mode != LayerMode::Target || drawn_into.is_empty() {
                    continue;
                }
                // It reads the target it is drawn into, or, as the first thing in its element's own layer, the one under
                // that layer (what the element is laid over).
                let into = *drawn_into.last().unwrap_or(&0);
                let mut from = into;
                if layers[into].begin.wrapping_add(1) == i && drawn_into.len() > 1 {
                    from = drawn_into[drawn_into.len() - 2];
                }
                if run > 0 {
                    batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                }
                write_backdrop(&mut self.vertices, &mut cursor, &mut batches, &layers[index as usize], index as usize, &layers[from], into, scale, list);
                (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                continue;
            }
            if item.kind == ItemKind::LayerMask {
                // A mask layer's picture: its mask drawn, what follows is multiplied by it (engine blend mode 2).
                let owner = layer_at[i];
                if skipped == 0 && owner >= 0 && layers[owner as usize].mode == LayerMode::Target {
                    if run > 0 {
                        batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                    }
                    batches.push(Batch::Mask);
                    (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                }
                if let Some(top) = masking.last_mut() {
                    *top = false;
                }
                continue;
            }
            if mask_skip_until.is_some_and(|until| i < until) {
                continue;
            }
            if item.kind.is_layer_mark() {
                let index = layer_at[i];
                if index < 0 {
                    continue;
                }
                let layer = layers[index as usize];
                if item.kind == ItemKind::LayerBegin {
                    if skipped > 0 || layer.mode == LayerMode::Skip {
                        skipped += 1;
                        continue;
                    }
                    masking.push(layer.mask_at.is_some() && layer.mode == LayerMode::Target);
                    if layer.mode == LayerMode::Fold {
                        if let Some(at) = layer.mask_at {
                            mask_skip_until = Some(at);
                        }
                        folds.push((fold, fold_filter));
                        fold *= layer.alpha;
                        // Its matrix first, then those of the layers around it.
                        if let Some(m) = layer.filter {
                            fold_filter = Some(match fold_filter {
                                Some(outer) => m.then(&outer),
                                None => m,
                            });
                        }
                        continue;
                    }
                    // A target of its own: what was drawn before it first, then what follows into the target.
                    if run > 0 {
                        batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                    }
                    batches.push(Batch::Push(index as usize));
                    (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                    if root.is_some() {
                        drawn_into.push(index as usize);
                    }
                    lifts.push(lifted);
                    if layer.effects.is_some() {
                        lifted = layer.clip;
                    }
                    continue;
                }
                if skipped > 0 {
                    skipped -= 1;
                    continue;
                }
                masking.pop();
                if layer.mode == LayerMode::Fold {
                    (fold, fold_filter) = folds.pop().unwrap_or((1.0, None));
                    continue;
                }
                if run > 0 {
                    batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                }
                batches.push(Batch::Pop);
                if root.is_some() {
                    drawn_into.pop();
                }
                lifted = lifts.pop().unwrap_or(-1);
                if layer.blend == BLEND_PLUS_LIGHTER && layer.filter.is_none() {
                    // Its picture added to what is under it.
                    write_added(&mut self.vertices, &mut cursor, &mut batches, &layer, index as usize);
                } else if layer.reads_under() && !drawn_into.is_empty() {
                    // Its picture blended with what is under it, in place.
                    let under = *drawn_into.last().unwrap_or(&0);
                    write_blend(&mut self.vertices, &mut cursor, &mut batches, &layer, index as usize, &layers[under], under);
                } else if let Some((f, &(begin, thing))) = layer.effects.and_then(|f| Some((f, places.iter().find(|(at, _)| *at == layer.begin)?))) {
                    // Given apart: its filter's steps, then its picture in the sheet, as faded as the layers around it are.
                    let filter = &list.filters[f];
                    let current = write_filter_passes(&mut self.vertices, &mut cursor, &mut batches, &layer, index as usize, filter, false, false);
                    let around: f32 = layers
                        .iter()
                        .filter(|o| o.mode == LayerMode::Target && !o.is_root && !o.is_backdrop && o.begin < layer.begin && o.end > layer.end)
                        .map(|o| o.alpha)
                        .product();
                    write_filtered_picture(&mut self.vertices, &Layer { alpha: layer.alpha * around * fold, ..layer }, filter, current);
                    batches.push(Batch::Apart { first: cursor, texture: target_at(&layer, current.target).1, thing });
                    given.push((begin, thing));
                    cursor += 1;
                } else if let Some(f) = layer.effects {
                    // Its filter's steps from target to target, then its picture laid over what is under it.
                    write_filter_steps(&mut self.vertices, &mut cursor, &mut batches, &layer, index as usize, &list.filters[f]);
                } else if layer.plane != 0 {
                    // Its picture turned, premultiplied, at its alpha.
                    write_composite(&mut self.vertices, &layer);
                    batches.push(Batch::Turned { first: cursor, texture: layer.color, plane: layer.plane });
                    cursor += 1;
                } else {
                    // Its picture laid over what is under it, premultiplied, at its alpha.
                    write_composite(&mut self.vertices, &layer);
                    batches.push(Batch::Composite { first: cursor, texture: layer.color, clip: -1, replace: false });
                    cursor += 1;
                }
                (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                continue;
            }
            if skipped > 0 {
                continue;
            }
            let unclipped;
            let item = if item.clip >= 0 && (item.clip == lifted || is_uncut(list, item, scale)) {
                unclipped = Item { clip: -1, ..*item };
                &unclipped
            } else {
                item
            };
            // A glyph's coverage table (the engine's text drawn as Edge, its halo slot): the black text's inside a mask layer's
            // mask; its colour before the filter in a folded filtered layer (Edge picks the table before the filter).
            let table = if item.kind != ItemKind::Glyph {
                0
            } else if masking.last() == Some(&true) {
                0x0000_00FF
            } else if fold_filter.is_some() {
                item.rgba | 0xFF
            } else {
                0
            };
            let faded;
            let item = if fold < 1.0 || fold_filter.is_some() {
                // Its colour through the folded layers' matrix (an image's tint left as it is: its pixels are not, and a
                // tint through invert would blacken them), then their alpha.
                let rgba = match fold_filter {
                    Some(m) if item.kind != ItemKind::Image => m.apply(item.rgba),
                    _ => item.rgba,
                };
                faded = Item { rgba: if fold < 1.0 { fade(rgba, fold) } else { rgba }, ..*item };
                &faded
            } else {
                item
            };
            // Another process's picture, premultiplied: laid down as a layer's is.
            if item.is_picture() {
                if run > 0 {
                    batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                }
                write_premultiplied(&mut self.vertices, item, scale);
                batches.push(Batch::Composite { first: cursor, texture: item.texture, clip: item.clip, replace: false });
                cursor += 1;
                (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                continue;
            }
            // (A shape's `texture` names its corners in the list's shapes, not a texture: a cut shape's texture is its
            // shape's `image`.)
            let item_texture = if item.kind == ItemKind::Shape {
                (item.texture as usize).checked_sub(1).and_then(|s| list.shapes.get(s)).map_or(0, |s| s.image)
            } else {
                item.texture
            };
            let needs_texture = item_texture != 0;
            let texture_break = needs_texture && texture != 0 && item_texture != texture;
            let clip_break = item.clip != clip && clip != i32::MIN;
            // Drawn through another matrix: another projection, another run.
            let matrix_break = item.matrix != matrix;
            if (texture_break || clip_break || matrix_break || clip == i32::MIN) && run > 0 {
                batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                start = cursor;
                run = 0;
            }
            if clip == i32::MIN || clip_break {
                clip = item.clip;
            }
            if needs_texture {
                texture = item_texture;
            }
            matrix = item.matrix;
            if item.kind == ItemKind::Shape {
                // A rectangle with corners of its own (UI shader mode 11): one instance, its radii and widths from the
                // list's shapes.
                if let Some(shape) = (item.texture as usize).checked_sub(1).and_then(|s| list.shapes.get(s)) {
                    for band in shape_bands(item, list, scale).as_slice() {
                        write_shape(&mut self.vertices, item, shape, scale, *band);
                        cursor += 1;
                        run += 1;
                    }
                }
                continue;
            }
            if feathers(item) {
                // Its edges cross pixels at an angle: the outer ring fades over one device pixel (half a pixel each side of
                // the edge, in the quad's own space: the matrix's scale taken out), as a browser antialiases them.
                let m = &list.matrices[item.matrix as usize - 1];
                let stretch = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
                write_feathered(&mut self.vertices, item, scale, if stretch > 0.0 { 0.5 / stretch } else { 0.5 });
                cursor += FEATHER_QUADS;
                run += FEATHER_QUADS;
                continue;
            }
            write_quad(&mut self.vertices, item, scale, table);
            cursor += 1;
            run += 1;
        }
        if run > 0 {
            batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
        }
        if let Some(root) = root.filter(|_| !on_output) {
            // The page's root: laid down on the window as it is.
            batches.push(Batch::Pop);
            write_composite(&mut self.vertices, &layers[root]);
            batches.push(Batch::Composite { first: cursor, texture: layers[root].color, clip: -1, replace: false });
            cursor += 1;
        }
        let batches = gather(batches, &layers);
        given.sort_by_key(|(begin, _)| *begin);
        self.sheet.drawn = given.into_iter().map(|(_, thing)| thing).collect();
        let _ = cursor;
        self.order = ordering;
        if trace_calls() && self.frame % 120 == 0 {
            let of = |f: &dyn Fn(&Item) -> u32| items.iter().map(f).collect::<std::collections::HashSet<_>>().len();
            let round = |i: &Item| run_round(list, i.clip, i.matrix).is_some();
            eprintln!(
                "calls: {} for {count} items: {} textures, {} clips ({} rounded), {} matrices, {} layers; {} pictures, {} glyphs",
                batches.len(),
                of(&|i| i.texture * u32::from(i.kind != ItemKind::Shape)),
                of(&|i| i.clip as u32),
                items.iter().filter(|i| round(i)).map(|i| i.clip).collect::<std::collections::HashSet<_>>().len(),
                of(&|i| i.matrix),
                layers.len(),
                items.iter().filter(|i| i.kind == ItemKind::Image).count(),
                items.iter().filter(|i| i.kind == ItemKind::Glyph).count(),
            );
        }
        if batches.is_empty() {
            self.evict_stale_targets(e);
            return;
        }
        unsafe {
            // A transparent window accumulates coverage like a layer. In
            // particular, standard OpenGL blending would square the alpha. (So does a surface backdrops read.)
            let pipeline = if clear & 255 == 0 || on_output { self.layer_pipeline } else { self.pipeline };
            (e.bind_pipeline_rt)(pipeline);
            (e.use_shader_rt)(self.shader);
            if self.last_projection != (fb_w, fb_h) {
                self.last_projection = (fb_w, fb_h);
            }
            let mut surface = Surface { x: 0, y: 0, w: fb_w, h: fb_h + below, below, pipeline };
            let mut surfaces: Vec<Surface> = Vec::new();
            let block = frame_block(&surface);
            (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
            (e.buffer_update_rt)(self.vbo, 0, (self.vertices.len() * 4) as i32, self.vertices.as_ptr());
            (e.vertex_layout_bind_rt)(self.vao);
            let (mut bound, mut active, mut active_matrix) = (0u32, i32::MIN, 0u32);
            // The rounded clip the Frame block holds (None: all zero). A block uploaded with none resets active_matrix.
            let mut active_round: Option<ClipRound> = None;
            for batch in &batches {
                match *batch {
                    Batch::Push(index) => {
                        // Into the layer's target, cleared to nothing: its items drawn there with their colour as usual
                        // and their alpha accumulated as coverage (blend mode 12), so that the picture is premultiplied.
                        let layer = &layers[index];
                        surfaces.push(surface);
                        surface = Surface { x: layer.x, y: layer.y, w: layer.target_w, h: layer.target_h, below: 0, pipeline: self.layer_pipeline };
                        (e.engine_scissor_enable_rt)(false);
                        if let Some(push) = e.optional.render_target_push_rt {
                            push(layer.fbo, layer.target_w, layer.target_h, 1, 0.0, 0.0, 0.0, 0.0, 1.0);
                        }
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Pop => {
                        if let Some(pop) = e.optional.render_target_pop_rt {
                            pop();
                        }
                        surface = surfaces.pop().unwrap_or(surface);
                        // The scissor and the texture were set for the target's own surface: the next run sets its own
                        // (a run of the same clip index on another surface is another rectangle).
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Mask => {
                        // A mask layer's target holds its mask as premultiplied coverage: what follows is multiplied by it
                        // (blend mode 2: colour and alpha times the target's), shown only through it.
                        surface.pipeline = self.mask_pipeline;
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Suspend(index) => {
                        // The surface's target set aside: a backdrop or a blend reads it.
                        (e.engine_scissor_enable_rt)(false);
                        if let Some(pop) = e.optional.render_target_pop_rt
                            && !layers[index].on_output
                        {
                            pop();
                        }
                    }
                    Batch::Resume(index) => {
                        // Taken up again as it was (not cleared), drawn into as before.
                        let l = &layers[index];
                        if let Some(push) = e.optional.render_target_push_rt
                            && !l.on_output
                        {
                            push(l.fbo, l.target_w, l.target_h, 0, 0.0, 0.0, 0.0, 0.0, 1.0);
                        }
                        self.rebind(e, surface.pipeline);
                        let block = frame_block(&surface);
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Copy { layer, target, across, clear } => {
                        let l = &layers[layer];
                        let (fbo, _, tw, th) = target_at(l, target);
                        if clear
                            && let Some(push) = e.optional.render_target_push_rt
                            && let Some(pop) = e.optional.render_target_pop_rt
                        {
                            push(fbo, tw, th, 1, 0.0, 0.0, 0.0, 0.0, 1.0);
                            pop();
                        }
                        // (Rows go up in both: the box's top left is the target's.)
                        #[cfg(target_os = "macos")]
                        if let Some(output) = self.output {
                            crate::view_surface::copy_colour((output, l.x, fb_h - l.y - l.h), (fbo, across, th - l.h), (l.w, l.h));
                        }
                        #[cfg(not(target_os = "macos"))]
                        let _ = across;
                    }
                    Batch::Pass { first, texture, layer, target, clear, multiply } => {
                        // One step of a layer's filter: from one of its targets into another (cleared first, or not: a
                        // shadow's picture laid over it), premultiplied (blend mode 4), the projection the target's from the
                        // layer's origin.
                        let l = &layers[layer];
                        let (fbo, _, tw, th) = target_at(l, target);
                        (e.engine_scissor_enable_rt)(false);
                        if let Some(push) = e.optional.render_target_push_rt {
                            push(fbo, tw, th, u32::from(clear), 0.0, 0.0, 0.0, 0.0, 1.0);
                        }
                        self.rebind(e, if multiply.is_some() { self.mask_pipeline } else { self.composite_pipeline });
                        let mut block = frame_block(&Surface { x: l.x, y: l.y, w: tw, h: th, below: 0, pipeline: 0 });
                        through_matrix(&mut block, list, multiply.unwrap_or(0), scale);
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        if let Some(pop) = e.optional.render_target_pop_rt {
                            pop();
                        }
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Composite { first, texture, clip, replace } => {
                        // The layer's picture over what is under it: premultiplied (blend mode 4), at the layer's alpha; a
                        // filtered one's within the clip it was opened in (its blur or shadow reaches past its items' clips).
                        if clip >= 0 {
                            scissor(e, &list.clips[clip as usize], scale, &surface);
                        } else {
                            unclipped(e, &surface);
                        }
                        // Into a mask layer's masked part (a clip-path's isolated layer): the picture times the mask (blend
                        // mode 2). A blend's result holds what was under it already: written in place (blend mode 10).
                        let pipeline = if replace {
                            self.replace_pipeline
                        } else if surface.pipeline == self.mask_pipeline {
                            self.mask_pipeline
                        } else {
                            self.composite_pipeline
                        };
                        self.rebind(e, pipeline);
                        let mut block = frame_block(&surface);
                        // Within that clip's rounded corners too, where the renderer cuts them: a filtered layer's items
                        // are drawn without the clip it was opened in, and its blur reaches into the corners.
                        if clip >= 0
                            && let Some(round) = list.clip_rounds.get(clip as usize)
                        {
                            cut(&mut block, round, scale);
                        }
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Added { first, texture, how } => {
                        unclipped(e, &surface);
                        let [add, subtract, _] = self.adding.unwrap_or_default();
                        self.rebind(e, match how { Adding::Colours => self.composite_pipeline, Adding::Alpha => add, Adding::LessAlpha => subtract });
                        (e.update_uniform_buffer_rt)(self.frame_ubo, frame_block(&surface).as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Half { first, layer, inverted } => {
                        let l = &layers[layer];
                        let (fbo, _, tw, th) = l.second;
                        (e.engine_scissor_enable_rt)(false);
                        if let Some(push) = e.optional.render_target_push_rt {
                            push(fbo, tw, th, u32::from(!inverted), 0.0, 0.0, 0.0, 0.5, 1.0);
                        }
                        self.rebind(e, if inverted { self.adding.unwrap_or_default()[2] } else { self.composite_pipeline });
                        let block = frame_block(&Surface { x: l.x, y: l.y, w: tw, h: th, below: 0, pipeline: 0 });
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(l.color, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        if let Some(pop) = e.optional.render_target_pop_rt {
                            pop();
                        }
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Turned { first, texture, plane } => {
                        // The picture as one quad of its plane: its texture follows the plane's slant, each vertex keeping
                        // its w (`through_matrix`).
                        unclipped(e, &surface);
                        self.rebind(e, if surface.pipeline == self.mask_pipeline { self.mask_pipeline } else { self.composite_pipeline });
                        let mut block = frame_block(&surface);
                        through_matrix(&mut block, list, plane, scale);
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Apart { first, texture, thing } => {
                        // Into the page's own framebuffer whatever is drawn into now, moved from its place on the page to
                        // its place in the sheet, and written as it is (there is nothing under it).
                        let (w, h) = (fb_w, fb_h + below);
                        if let Some(push) = e.optional.render_target_push_rt {
                            push(sheet, w, h, 0, 0.0, 0.0, 0.0, 0.0, 1.0);
                        }
                        (e.engine_set_scissor_rt)(thing.u, h - thing.v - thing.h, thing.w, thing.h);
                        (e.engine_scissor_enable_rt)(true);
                        self.rebind(e, self.replace_pipeline);
                        let block = frame_block(&Surface { x: thing.x - thing.u, y: thing.y - thing.v, w, h, below: 0, pipeline: 0 });
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), FRAME_BYTES);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        (e.engine_scissor_enable_rt)(false);
                        if let Some(pop) = e.optional.render_target_pop_rt {
                            pop();
                        }
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Draw { first, count: n, texture: tex, clip, matrix } => {
                        // A run drawn through a matrix (DrawList::push_matrix): the shader places its corners through the
                        // projection, so the projection carries the matrix (in physical pixels, scale⁻¹ · m · scale), and
                        // the quads keep their own space (their shape, texture and antialiasing turn with them).
                        // The rounded corners of its clip, cut by the shader (DrawList::clip_rounds): on screen, in the
                        // space the quads are written in, so taken back by the translation of a matrix that only moves its
                        // run (`run_round`); the list masks a run a matrix turns.
                        let round = run_round(list, clip, matrix);
                        if matrix != active_matrix || round != active_round {
                            (active_matrix, active_round) = (matrix, round);
                            let mut frame = frame_block(&surface);
                            if let Some(round) = &round {
                                cut(&mut frame, round, scale);
                            }
                            through_matrix(&mut frame, list, matrix, scale);
                            (e.update_uniform_buffer_rt)(self.frame_ubo, frame.as_ptr().cast(), FRAME_BYTES);
                        }
                        if clip != active {
                            active = clip;
                            if clip >= 0 {
                                scissor(e, &list.clips[clip as usize], scale, &surface);
                            } else {
                                unclipped(e, &surface);
                            }
                        }
                        if tex != 0 && tex != bound {
                            (e.texture_bind_rt)(tex, 0);
                            bound = tex;
                        }
                        // A run of quads: instances first .. first + n of the buffer uploaded above.
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, n as i32, first as u32);
                    }
                }
            }
            (e.engine_scissor_enable_rt)(false);
        }
        self.evict_stale_targets(e);
    }

    /// Releases off-screen layer targets that have gone unused for more than 120 frames (~2 s), preventing multi-megabyte
    /// GPU textures from staying pinned indefinitely without thrashing targets during smooth zoom or scroll gestures.
    fn evict_stale_targets(&mut self, e: &Engine) {
        const MAX_IDLE_FRAMES: u64 = 120;
        let frame = self.frame;
        if !self.targets.iter().any(|t| frame.saturating_sub(t.frame) > MAX_IDLE_FRAMES) {
            return;
        }
        let destroy = e.optional.engine_destroy_render_target_ex;
        self.targets.retain(|t| {
            if frame.saturating_sub(t.frame) <= MAX_IDLE_FRAMES {
                return true;
            }
            if let Some(destroy) = destroy {
                unsafe { destroy(t.fbo, t.color, t.depth) };
            }
            false
        });
    }

    fn rebind(&self, e: &Engine, pipeline: u32) {
        unsafe {
            (e.bind_pipeline_rt)(pipeline);
            (e.use_shader_rt)(self.shader);
            (e.vertex_layout_bind_rt)(self.vao);
        }
    }
}

/// The Frame block's size: the two matrices, then the run's rounded clip (engine_ui_shader_rounded_clip). An engine
/// without the clip reads the first 128 bytes; one with it reads all zero, no clip, wherever `cut` was not called.
const FRAME_BYTES: u32 = 160;

/// The Frame block: an identity view, then an orthographic projection of the surface with its origin at the top left
/// (System.Numerics' layout: CreateOrthographicOffCenter(x, x + w, y + h, y, -1, 1)), then no rounded clip.
fn frame_block(s: &Surface) -> [f32; 40] {
    let (x, y, w, h) = (s.x as f32, s.y as f32, s.w as f32, s.h as f32);
    let mut block = [0f32; 40];
    block[0] = 1.0;
    block[5] = 1.0;
    block[10] = 1.0;
    block[15] = 1.0;
    let p = &mut block[16..];
    p[0] = 2.0 / w;
    p[5] = -2.0 / h;
    p[10] = -0.5;
    p[12] = -(2.0 * x + w) / w;
    p[13] = (2.0 * y + h) / h;
    p[14] = 0.5;
    p[15] = 1.0;
    block
}

/// A Frame block for what is drawn through a matrix of the list (its index + 1; 0: none): its projection carries it.
fn through_matrix(block: &mut [f32; 40], list: &DrawList, matrix: u32, scale: f32) {
    let Some(m) = (matrix as usize).checked_sub(1).and_then(|i| list.matrices.get(i)) else { return };
    let projection: [f32; 16] = block[16..32].try_into().unwrap_or([0.0; 16]);
    let (s, k) = (scale, 1.0 / scale);
    if let Some([x, y, w]) = list.tilt(matrix) {
        // A plane seen in depth: the vertices keep their w, so that what is behind the eye is cut and what is drawn on it
        // follows its slant. Its depth is half its w, always between the two ends of what is drawn.
        let (at, k) = (|v: f64| v as f32, f64::from(k));
        let column = |i: usize, k: f64| [at(x[i] * k) * s, at(y[i] * k) * s, 0.0, at(w[i] * k)];
        let [a, b, c] = [column(0, k), column(1, k), column(2, 1.0)];
        let mut mat = [0.0f32; 16];
        (mat[0..4].copy_from_slice(&a), mat[4..8].copy_from_slice(&b), mat[12..16].copy_from_slice(&c));
        mat[10] = 1.0;
        block[16..32].copy_from_slice(&mul4(&mat, &projection));
        return;
    }
    let m = lilyframe_host::draw::multiply(&lilyframe_host::draw::multiply(&[k, 0.0, 0.0, k, 0.0, 0.0], m), &[s, 0.0, 0.0, s, 0.0, 0.0]);
    let mat = [m[0], m[1], 0.0, 0.0, m[2], m[3], 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, m[4], m[5], 0.0, 1.0];
    block[16..32].copy_from_slice(&mul4(&mat, &projection));
}

/// A Frame block's rounded clip: `round`'s rectangle as its centre and half size, then its radii, in the physical pixels
/// a quad's coordinates are written in (the page's: the projection takes the surface's origin off). Radii of zero: none.
/// The rounded clip the shader cuts off a run drawn through `clip` and `matrix` (0 none, else its index + 1), in the space
/// the run's quads are written in: the clip's corners (on screen), moved back by the matrix's translation when it only
/// moves the run (DrawList::round_clips); none for a run a matrix turns, scales or flips (the list masks it), nor for a
/// clip without corners.
fn run_round(list: &DrawList, clip: i32, matrix: u32) -> Option<ClipRound> {
    let mut round = list.clip_rounds.get(usize::try_from(clip).ok()?).copied().filter(ClipRound::is_round)?;
    if matrix > 0 {
        let (tx, ty) = list.translation(matrix)?;
        (round.rect.x, round.rect.y) = (round.rect.x - tx, round.rect.y - ty);
    }
    Some(round)
}

fn cut(block: &mut [f32; 40], round: &ClipRound, scale: f32) {
    if !round.is_round() {
        return;
    }
    let r = round.rect;
    let (hw, hh) = (r.w * 0.5 * scale, r.h * 0.5 * scale);
    block[32..36].copy_from_slice(&[r.x * scale + hw, r.y * scale + hh, hw, hh]);
    block[36..40].copy_from_slice(&round.radii.map(|v| v * scale));
}

/// A colour with its alpha multiplied (an item inside folded layers).
fn fade(rgba: u32, alpha: f32) -> u32 {
    (rgba & 0xFFFF_FF00) | (((rgba & 0xFF) as f32 * alpha).round_ties_even().clamp(0.0, 255.0) as u32)
}

/// Two rectangles sharing more than a sliver (touching edges do not overlap).
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// An item's bounds without the margin `on_surface` adds for its antialiasing.
fn shrunk(r: Rect) -> Rect {
    Rect::new(r.x + 2.0, r.y + 2.0, (r.w - 4.0).max(0.0), (r.h - 4.0).max(0.0))
}

/// Whether an item's clip cuts nothing of it: drawn without it, it goes in the same call as those before. (Each box's
/// background picture is clipped to its box, which it fills: a call for each of them, and a scissor.) A picture's edges are
/// its own; what else is drawn has a pixel more around it for its antialiasing.
fn is_uncut(list: &DrawList, item: &Item, scale: f32) -> bool {
    let at = item.clip as usize;
    let (Some(clip), Some(round)) = (list.clips.get(at), list.clip_rounds.get(at)) else { return false };
    if round.is_round() {
        return false;
    }
    let r = if item.matrix > 0 { list.drawn_bounds(item.matrix, item.rect) } else { item.rect };
    let margin = if item.kind == ItemKind::Image { -0.01 } else { 1.0 / scale.max(0.01) };
    r.x - margin >= clip.x && r.y - margin >= clip.y && r.right() + margin <= clip.right() && r.bottom() + margin <= clip.bottom()
}

/// Where an item lands on the surface (physical pixels): through its matrix, within its clip, with two pixels of margin
/// for its antialiasing (a turned quad's grown edges, a glyph's).
fn on_surface(list: &DrawList, item: &Item, scale: f32) -> Rect {
    on_surface_clipped(list, item, scale, true)
}

/// `on_surface`, within its clip or not (a filtered layer's items in the clip it was opened in).
fn on_surface_clipped(list: &DrawList, item: &Item, scale: f32, clipped: bool) -> Rect {
    let mut r = if item.matrix > 0 { list.drawn_bounds(item.matrix, item.rect) } else { item.rect };
    if clipped
        && item.clip >= 0
        && let Some(clip) = list.clips.get(item.clip as usize)
    {
        r = r.intersect(clip);
    }
    if r.w <= 0.0 || r.h <= 0.0 {
        return Rect::default();
    }
    Rect::new(r.x * scale - 2.0, r.y * scale - 2.0, r.w * scale + 4.0, r.h * scale + 4.0)
}

/// Whether the draw calls of a frame in two seconds are told (`FROGLIGHT_TRACE_CALLS`).
fn trace_calls() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("FROGLIGHT_TRACE_CALLS").is_some())
}

/// An image drawn through a matrix: no distance field antialiases its edges.
fn feathers(item: &Item) -> bool {
    item.matrix != 0 && item.kind == ItemKind::Image
}

/// A colour as the shader takes it: two exact integers, R | G << 8 and B | A << 8 (each channel's c / 255 looked up in
/// a table of the floats this division gives).
fn packed(rgba: u32) -> (f32, f32) {
    let (r, g, b, a) = (rgba >> 24, (rgba >> 16) & 0xFF, (rgba >> 8) & 0xFF, rgba & 0xFF);
    ((r | g << 8) as f32, (b | a << 8) as f32)
}

/// The shader mode a layer is composited in: 6, a premultiplied picture (texture × colour written as it is). Mode 0 would
/// do for ui.frag, but the variant for text drawn as Edge (ui_lcd.frag) premultiplies mode 0's colour on the way out: the
/// layer would come out at alpha² (the C# host's 2ff21a71, engine f684537).
const COMPOSITE_MODE: f32 = 6.0;

/// A filtered layer's picture (UI shader mode 7): the same quad, its target's colours unpremultiplied, through the matrix,
/// clamped, premultiplied again, at the layer's alpha. The matrix's rows travel as raw floats where the corner colours go
/// (red's, green's), then blue's weights in the shape (its mode last), blue's offset and the alpha in misc (FrogUI's
/// UIRenderer.WriteComposite).
const FILTERED_COMPOSITE_MODE: f32 = 7.0;

/// Whether items `from`..`to` (a mask layer's masked part) draw anything: an item with bounds on the surface, not inside a
/// layer that is skipped (the layers inside are planned already).
fn masked_part_draws(items: &[Item], bounds: &[Rect], layers: &[Layer], layer_at: &[i32], from: usize, to: usize) -> bool {
    let mut i = from;
    while i < to {
        let item = &items[i];
        if item.kind == ItemKind::LayerBegin
            && let Some(layer) = usize::try_from(layer_at[i]).ok().and_then(|l| layers.get(l))
            && layer.mode == LayerMode::Skip
        {
            i = layer.end.map_or(to, |end| end + 1);
            continue;
        }
        if !item.kind.is_layer_mark() && item.kind != ItemKind::Backdrop && bounds[i].w > 0.0 && bounds[i].h > 0.0 {
            return true;
        }
        i += 1;
    }
    false
}

/// How many targets the layers of a group take at most, and how many pixels.
const GROUP_TARGETS: usize = 64;
const GROUP_PIXELS: i64 = 4 << 20;

/// The layers to draw together: a graphics card waits each time a picture just drawn is read, so a frame of many layers
/// (masks, blurs, backdrops) drew each and waited for it, twice to six times a layer. Those of a group have targets of
/// their own, all drawn before any is read (`gather`), then each step of their filters. In a group:
/// - layers on the page itself that read nothing of what is under them: their pictures are the same made earlier;
/// - backdrops on the page itself, while nothing drawn since the first of them is under the next.
fn group(items: &[Item], bounds: &[Rect], layers: &mut [Layer], layer_at: &[i32], wants: &mut [Want]) {
    // What each takes: targets, and their pixels.
    let mut costs = vec![(0usize, 0i64); layers.len()];
    for want in wants.iter() {
        let cost = &mut costs[want.layer];
        (cost.0, cost.1) = (cost.0 + 1, cost.1 + i64::from((want.w + 63) / 64 * 64) * i64::from((want.h + 63) / 64 * 64));
    }
    // Each group's number less one: its items, from the first of the first layer to the last of the last, and its layers.
    let mut spans: Vec<(Span, usize)> = Vec::new();
    // The groups being made, of layers and of backdrops, with what they take so far.
    let mut together = (0usize, 0usize, 0i64);
    let mut behind = (0usize, 0usize, 0i64);
    // What was drawn on the page since the first backdrop of its group.
    let mut since: Vec<Rect> = Vec::new();
    let join = |spans: &mut Vec<(Span, usize)>, open: &mut (usize, usize, i64), cost: (usize, i64), span: Span, may: bool| {
        if open.0 == 0 || !may || open.1 + cost.0 > GROUP_TARGETS || open.2 + cost.1 > GROUP_PIXELS {
            spans.push((span, 0));
            *open = (spans.len(), 0, 0);
        }
        (open.1, open.2) = (open.1 + cost.0, open.2 + cost.1);
        let one = &mut spans[open.0 - 1];
        (one.0.1, one.1) = (span.1, one.1 + 1);
        open.0
    };
    let mut i = 0;
    while i < items.len() {
        let layer = usize::try_from(layer_at[i]).ok().filter(|&l| l < layers.len());
        match (items[i].kind, layer) {
            (ItemKind::LayerBegin, Some(l)) => {
                let (mode, end) = (layers[l].mode, layers[l].end);
                if let (LayerMode::Skip | LayerMode::Target, Some(end)) = (mode, end) {
                    if mode == LayerMode::Target {
                        // (The layers inside are those after it that begin before its end.)
                        let inside = l..l + layers[l..].iter().take_while(|n| n.begin <= end).count();
                        if inside.clone().all(|k| layers[k].mode != LayerMode::Target || !layers[k].is_backdrop && layers[k].blend == 0) {
                            let cost = inside.clone().fold((0, 0), |c, k| (c.0 + costs[k].0, c.1 + costs[k].1));
                            let number = join(&mut spans, &mut together, cost, (i, end), true) as u32;
                            for k in inside {
                                layers[k].group = number;
                            }
                        }
                        let n = &layers[l];
                        since.push(Rect::new(n.x as f32, n.y as f32, n.w as f32, n.h as f32));
                    }
                    i = end + 1;
                    continue;
                }
            }
            (ItemKind::Backdrop, Some(l)) if layers[l].mode == LayerMode::Target => {
                let n = &layers[l];
                let place = Rect::new(n.x as f32, n.y as f32, n.w as f32, n.h as f32);
                let before = behind.0;
                let number = join(&mut spans, &mut behind, costs[l], (i, i), since.len() < 1024 && !since.iter().any(|r| overlaps(r, &place)));
                if number != before {
                    since.clear();
                }
                since.push(place);
                layers[l].group = number as u32;
            }
            (kind, _) if !kind.is_layer_mark() && kind != ItemKind::Backdrop && behind.0 != 0 && since.len() < 1024 => since.push(bounds[i]),
            _ => {}
        }
        i += 1;
    }
    // One alone is drawn where it is.
    for layer in layers.iter_mut() {
        if layer.group != 0 && spans[layer.group as usize - 1].1 < 2 {
            layer.group = 0;
        }
    }
    for want in wants.iter_mut() {
        if let Some(number) = (layers[want.layer].group as usize).checked_sub(1) {
            want.span = spans[number].0;
        }
    }
}

/// The batches in the order that has a group's pictures (`group`) made where the first of them was: every layer's items, the
/// innermost layers' first, then the first step of each one's filter, then the second… What lays them down stays in its
/// place.
fn gather(batches: Vec<Batch>, layers: &[Layer]) -> Vec<Batch> {
    if layers.iter().all(|l| l.group == 0) {
        return batches;
    }
    let mut rest: Vec<Batch> = Vec::with_capacity(batches.len());
    // Each group: its number, its place in the rest, and its batches by turn.
    let mut groups: Vec<(u32, usize, Vec<Vec<Batch>>)> = Vec::new();
    let mut i = 0;
    while i < batches.len() {
        let (group, behind) = match (batches[i], batches.get(i + 1)) {
            (Batch::Push(l), _) => (layers[l].group, false),
            (Batch::Suspend(_), Some(&(Batch::Pass { layer: l, .. } | Batch::Copy { layer: l, .. }))) if layers[l].is_backdrop => (layers[l].group, true),
            _ => (0, false),
        };
        if group == 0 {
            rest.push(batches[i]);
            i += 1;
            continue;
        }
        let at = groups.iter().rposition(|g| g.0 == group).unwrap_or_else(|| {
            if behind {
                // (The page's target set aside once for all of them.)
                rest.push(batches[i]);
            }
            groups.push((group, rest.len(), Vec::new()));
            if behind && let Batch::Suspend(into) = batches[i] {
                rest.push(Batch::Resume(into));
            }
            groups.len() - 1
        });
        let turns = &mut groups[at].2;
        if behind {
            let mut turn = 0;
            i += 1;
            while i < batches.len() && !matches!(batches[i], Batch::Resume(_)) {
                put(turns, turn, &[batches[i]]);
                (turn, i) = (turn + 1, i + 1);
            }
            i += 1;
        } else {
            i = gather_layer(&batches, i, turns).0;
        }
    }
    // (A group begins where its first layer does: in the order of their places.)
    groups.sort_by_key(|g| g.1);
    let mut all = Vec::with_capacity(batches.len());
    let mut from = 0;
    for (_, place, turns) in groups {
        all.extend_from_slice(&rest[from..place]);
        all.extend(turns.into_iter().flatten());
        from = place;
    }
    all.extend_from_slice(&rest[from..]);
    all
}

fn put(turns: &mut Vec<Vec<Batch>>, turn: usize, batches: &[Batch]) {
    if turns.len() <= turn {
        turns.resize_with(turn + 1, Vec::new);
    }
    turns[turn].extend_from_slice(batches);
}

/// The batches of the layer whose target is pushed at `from`, and of those in it, each in its turn: after those in it, whose
/// pictures it lays down, and its filter's steps one after the other. Gives the batch that follows them, and the turn its
/// picture is there from.
fn gather_layer(batches: &[Batch], from: usize, turns: &mut Vec<Vec<Batch>>) -> (usize, usize) {
    let mut own = vec![batches[from]];
    let (mut turn, mut i) = (0, from + 1);
    while i < batches.len() {
        match batches[i] {
            Batch::Push(_) => {
                let (next, ready) = gather_layer(batches, i, turns);
                (i, turn) = (next, turn.max(ready));
            }
            batch => {
                own.push(batch);
                i += 1;
                if matches!(batch, Batch::Pop) {
                    break;
                }
            }
        }
    }
    put(turns, turn, &own);
    let mut ready = turn + 1;
    while let (Batch::Push(own), Some(&Batch::Pass { layer, .. })) = (batches[from], batches.get(i))
        && layer == own
    {
        put(turns, ready, &[batches[i]]);
        (ready, i) = (ready + 1, i + 1);
    }
    (i, ready)
}

/// Whether the list's first items, before any layer or backdrop, cover the whole surface with an opaque colour (a page's
/// canvas): nothing of what was there is left under what follows.
fn covers_surface(items: &[Item], list: &DrawList, scale: f32, (fb_w, fb_h): (i32, i32)) -> bool {
    items.iter().take(8).take_while(|i| !i.kind.is_layer_mark() && i.kind != ItemKind::Backdrop).any(|i| {
        let whole = |r: &Rect| r.x * scale <= 0.0 && r.y * scale <= 0.0 && r.right() * scale >= fb_w as f32 && r.bottom() * scale >= fb_h as f32;
        i.kind == ItemKind::Rect
            && i.rgba & 0xFF == 0xFF
            && (i.radius, i.bottom_radius, i.thickness) == (0.0, 0.0, 0.0)
            && (i.matrix, i.texture) == (0, 0)
            && whole(&i.rect)
            && usize::try_from(i.clip).map_or(true, |c| list.clips.get(c).is_some_and(whole) && !list.clip_rounds.get(c).is_some_and(ClipRound::is_round))
    })
}

/// Whether what a layer holds is one rectangle and nothing else, drawn as one quad over all of its box. A ring drawn in
/// bands is not one: its inside is never shaded, so the mask stayed there, white (the border alone of VS Code's connected
/// tab, under its clip-path: the whole tab white).
fn one_rectangle(items: &[Item], list: &DrawList, scale: f32) -> bool {
    match items {
        [item] if item.kind == ItemKind::Rect => true,
        [item] if item.kind == ItemKind::Shape => matches!(shape_bands(item, list, scale).as_slice(), [None]),
        _ => false,
    }
}

/// Whether the quad of the one rectangle a mask shows (`one_rectangle`) lies over all the mask draws in its layer's box
/// (`masked_box`): what the quad does not reach is not multiplied, and the mask stayed there, white. An upright quad fills
/// its own bounds, which hold that box. One a matrix turns leaves the corners of its bounds out: it is over the mask when
/// all four corners of each thing the mask draws lie in it, as they do where one matrix turns both (YouTube's wheel, its
/// ring turning in a half of it that turns less: four white corners around the wheel).
fn covers_mask(mask: &[Item], shown: &Item, list: &DrawList) -> bool {
    let plain = |matrix: u32| match matrix {
        0 => Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        m => list.matrices.get(m as usize - 1).filter(|_| list.tilt(m).is_none()).map(|m| m.map(f64::from)),
    };
    let Some([a, b, c, d, e, f]) = plain(shown.matrix) else { return false };
    if (b == 0.0 && c == 0.0) || (a == 0.0 && d == 0.0) {
        return true;
    }
    let area = a * d - b * c;
    if !(area.abs() > 1e-9) {
        return false;
    }
    // (In the shown rectangle's own space. The slack: what two products of the same matrices may differ by.)
    const SLACK: f64 = 0.01;
    let (left, top, right, bottom) = (f64::from(shown.rect.x), f64::from(shown.rect.y), f64::from(shown.rect.right()), f64::from(shown.rect.bottom()));
    mask.iter().filter(|i| !i.kind.is_layer_mark()).all(|item| {
        let Some(m) = plain(item.matrix) else { return false };
        let r = &item.rect;
        [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())].iter().all(|&(x, y)| {
            let (x, y) = (f64::from(x), f64::from(y));
            let (sx, sy) = (m[0] * x + m[2] * y + m[4] - e, m[1] * x + m[3] * y + m[5] - f);
            let (x, y) = ((d * sx - c * sy) / area, (a * sy - b * sx) / area);
            x >= left - SLACK && x <= right + SLACK && y >= top - SLACK && y <= bottom + SLACK
        })
    })
}

/// The last item of the layer `i` opens when it is one that draws nothing (planned already as skipped): what it holds
/// is no part of the layers around it.
fn skipped_layer_end(items: &[Item], layers: &[Layer], layer_at: &[i32], i: usize) -> Option<usize> {
    if items[i].kind != ItemKind::LayerBegin {
        return None;
    }
    let layer = usize::try_from(layer_at[i]).ok().and_then(|l| layers.get(l))?;
    (layer.mode == LayerMode::Skip && !layer.is_backdrop).then_some(layer.end?)
}

/// The box on the surface of what items `from..to` draw: their bounds, a filtered layer's picture inside (it reaches
/// past its items), none of a layer inside that draws nothing. None when they draw nothing.
fn drawn_box(items: &[Item], bounds: &[Rect], layers: &[Layer], layer_at: &[i32], from: usize, to: usize) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut next = from;
    while next < to {
        let i = next;
        next += 1;
        if let Some(end) = skipped_layer_end(items, layers, layer_at, i) {
            next = end + 1;
            continue;
        }
        let r = match items[i].kind {
            ItemKind::LayerBegin => match usize::try_from(layer_at[i]).ok().and_then(|l| layers.get(l)) {
                Some(n) if n.mode == LayerMode::Target && n.effects.is_some() => Rect::new(n.x as f32, n.y as f32, n.w as f32, n.h as f32),
                _ => continue,
            },
            ItemKind::LayerEnd | ItemKind::LayerMask => continue,
            _ => bounds[i],
        };
        if r.w > 0.0 && r.h > 0.0 {
            (x0, y0, x1, y1) = (x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom()));
        }
    }
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// A mask layer's picture on the surface (`begin`, `mask_at`, `end`: its items): what its masked part draws where its
/// mask covers, the one being multiplied by the other. None when they do not meet: it shows nothing.
fn masked_box(items: &[Item], bounds: &[Rect], layers: &[Layer], layer_at: &[i32], (begin, mask_at, end): (usize, usize, usize)) -> Option<Rect> {
    let mask = drawn_box(items, bounds, layers, layer_at, begin + 1, mask_at)?;
    let shown = drawn_box(items, bounds, layers, layer_at, mask_at + 1, end)?;
    Some(mask.intersect(&shown)).filter(|r| !r.is_empty())
}

/// A layer's picture as one textured quad at its bounds: its target's top-left part (the target is written bottom-up, so
/// V goes down from 1), its colour the alpha on all four channels (premultiplied), in shader mode 6; a filtered one's in
/// mode 7.
fn write_composite(v: &mut Vec<f32>, layer: &Layer) {
    match layer.filter {
        Some(m) => write_through_matrix(v, layer.x, layer.y, layer.w, layer.h, layer.target_w, layer.target_h, &m, layer.alpha),
        None => write_picture(v, layer.x, layer.y, layer.w, layer.h, layer.target_w, layer.target_h, layer.alpha),
    }
}

/// A scissor of a clip (logical) on the surface drawn on (physical, top-left to GL's bottom-left; a layer's target from
/// its origin).
unsafe fn scissor(e: &Engine, r: &Rect, scale: f32, surface: &Surface) {
    let (px, py, pw, ph) = scissor_box(r, scale, surface);
    unsafe {
        (e.engine_set_scissor_rt)(px, py, pw, ph);
        (e.engine_scissor_enable_rt)(true);
    }
}

/// No clip: all of the surface that is the page's.
unsafe fn unclipped(e: &Engine, surface: &Surface) {
    unsafe {
        if surface.below > 0 {
            (e.engine_set_scissor_rt)(0, surface.below, surface.w, surface.h - surface.below);
        }
        (e.engine_scissor_enable_rt)(surface.below > 0);
    }
}

/// The scissor box of a clip on a surface: x and y from GL's bottom-left, width and height, in physical pixels,
/// within the surface. Its edges are found wide (f64) and cut to the surface before they become `i32`: a clip that is
/// endless on an axis (the core's band for `overflow-x: clip` beside `overflow-y: visible`, from -1e9 to 1e9) would
/// otherwise saturate each `i32` on its own and give a box off the surface, which clips everything.
fn scissor_box(r: &Rect, scale: f32, surface: &Surface) -> (i32, i32, i32, i32) {
    let cut = |v: f64, limit: i32| v.min(f64::from(limit)).max(0.0);
    let left = f64::from((r.x * scale).floor()) - f64::from(surface.x);
    let top = f64::from((r.y * scale).floor()) - f64::from(surface.y);
    let right = cut(left + f64::from((r.w * scale).ceil()), surface.w);
    // (Never into the sheet under a page.)
    let rows = surface.h - surface.below;
    let bottom = cut(top + f64::from((r.h * scale).ceil()), rows);
    let (left, top) = (cut(left, surface.w), cut(top, rows));
    (left as i32, surface.h - bottom as i32, (right - left).max(0.0) as i32, (bottom - top).max(0.0) as i32)
}

/// A layer's target `k` (0 its own, 1 and 2 its filter's): fbo, colour, width, height.
fn target_at(layer: &Layer, k: usize) -> (u32, u32, i32, i32) {
    match k {
        1 => layer.second,
        2 => layer.third,
        _ => (layer.fbo, layer.color, layer.target_w, layer.target_h),
    }
}

/// One pass of a Gaussian blur (UI shader mode 8): the quad on its source texel for texel, the direction in texels, the
/// standard deviation in pixels, a premultiplied tint (a drop shadow's colour at the blurred alpha) or none, and the alpha
/// it is drawn at, all raw floats where mode 7 puts its rows (FrogUI's UIRenderer.WriteBlurPass, d44241af).
const BLUR_PASS_MODE: f32 = 8.0;

/// How many passes a filtered layer's steps take before its picture is laid over what is under it: a colour matrix one
/// (the last one none: the composite goes through it), a blur two, a drop shadow three (two without a blur).
fn pass_count(filter: &NodeFilter) -> usize {
    let n = filter.ops.len();
    filter
        .ops
        .iter()
        .enumerate()
        .map(|(k, op)| match op.kind {
            FilterOpKind::Matrix => usize::from(k != n - 1),
            // (One more, at most, for one made small to be made large again: `reduced`.)
            FilterOpKind::Blur => 3,
            FilterOpKind::DropShadow => if op.sigma > 0.0 { 4 } else { 2 },
            // A text shadow two (one without a blur: the picture is not laid over text shadows).
            FilterOpKind::TextShadow => if op.sigma > 0.0 { 2 } else { 1 },
            FilterOpKind::Apart => 0,
            // A side: two each time it is doubled, one more when it is clear, then the picture over it.
            FilterOpKind::Depth => 2 * op.doublings() + 1 + usize::from(op.rgba & 0xFF != 0xFF),
        })
        .sum()
}

/// How small a blurred picture `w` by `h` is made: a wide blur has nothing finer than a third of its standard deviation, so
/// it is worked out for one pixel in 2, 4, 8… each way and stretched over the others, within a level or two of 255 of the
/// whole of it. Its cost is by pixel and by standard deviation: at 12 px, a sixth of what it was; at 80 px, a thirtieth.
/// (Skia's makes them smaller too.) Gives that step, and the standard deviation less what the stretching blurs by itself
/// (a tent's, `step² / 6`); None: the blur is narrow, or its picture small.
fn reduced(w: i32, h: i32, sigma: f32) -> Option<(i32, f32)> {
    let mut step = 1;
    while step < 64 && sigma >= (step * 2 * 3) as f32 {
        step *= 2;
    }
    let wide = (step * step) as f32 / 6.0;
    (step > 1 && w > step && h > step).then(|| (step, (sigma * sigma - wide).sqrt()))
}

/// The three targets of a filter's steps.
const STEPS: [Slot; 3] = [Slot::First, Slot::Second, Slot::Third];

/// How large each of a filtered layer's targets is, its picture `w` by `h`: the ones its steps go through hold no more than
/// what `write_filter_passes` draws in them, which is small where a wide blur is (`reduced`). A window behind frosted glass
/// took three targets of its own size, 47 MB on a 2560 by 1600 one, for two pictures of a few pixels in eight.
fn step_sizes(filter: &NodeFilter, (w, h): (i32, i32), scale: f32, mirror: bool) -> [(i32, i32); 3] {
    let (ops, whole) = (&filter.ops, (w, h));
    let ends = |at: usize| ops.len() == at || ops.len() == at + 1 && ops[at].kind == FilterOpKind::Matrix;
    let small = |at: usize| {
        let (step, _) = reduced(w, h, ops[at].sigma * scale)?;
        // (And a clear pixel past it, which its last ones are smoothed with as in a larger target.)
        let few = |length: i32| ((length + step - 1) / step + i32::from(mirror) + 1).min(length);
        Some((few(w), few(h)))
    };
    let kind = |at: usize| ops.get(at).map(|op| op.kind);
    match kind(0) {
        Some(FilterOpKind::Blur) if ends(1) => small(0).map_or([whole; 3], |(sw, sh)| [whole, (sw, h), (sw, sh)]),
        // (Stretched in the second, under the picture.)
        Some(FilterOpKind::DropShadow) if ends(1) => small(0).map_or([whole; 3], |s| [whole, whole, s]),
        // (Its colours in the second first: the blur goes through the third back into the first.)
        Some(FilterOpKind::Matrix) if kind(1) == Some(FilterOpKind::Blur) && ends(2) => small(1).map_or([whole; 3], |(sw, _)| [whole, whole, (sw, h)]),
        _ => [whole; 3],
    }
}

/// Where a layer's filter left its picture: in which of its targets, and one pixel in how many each way (1: all of them;
/// else to be stretched over them: `reduced`).
#[derive(Clone, Copy)]
struct Filtered {
    target: usize,
    step: i32,
}

/// A filtered layer's steps (its target 0 holding its items' picture), each a pass from one of its three targets into
/// another, then its composite (within the clip it was opened in): the instances written, the batches recorded (FrogUI's
/// UIRenderer.WriteFilterSteps).
fn write_filter_steps(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, layer: &Layer, index: usize, filter: &NodeFilter) {
    let current = write_filter_passes(v, cursor, batches, layer, index, filter, false, false);
    write_filtered_composite(v, cursor, batches, layer, filter, current);
}

/// A filtered layer's passes, its blurs mirrored past its picture's edges or not (a backdrop's); returns what the last one
/// drew (target 0 when there are none, its last colour matrix left to the composite), at its own size when `whole`.
#[allow(clippy::too_many_arguments)]
fn write_filter_passes(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, layer: &Layer, index: usize, filter: &NodeFilter, mirror: bool, whole: bool) -> Filtered {
    let ops = &filter.ops;
    let mut current = 0usize;
    // One pixel in how many of the picture is in it (`reduced`).
    let mut step = 1;
    let pass = |batches: &mut Vec<Batch>, cursor: &mut usize, from: usize, into: usize, clear: bool| {
        batches.push(Batch::Pass { first: *cursor, texture: target_at(layer, from).1, layer: index, target: into, clear, multiply: None });
        *cursor += 1;
    };
    let write_blur_pass = |v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32, vertical: bool, sigma: f32, tint: Option<u32>, alpha: f32| {
        write_blur_pass_at(v, x, y, w, h, tw, th, vertical, sigma, tint, alpha, mirror)
    };
    let (x, y, w, h) = (layer.x, layer.y, layer.w, layer.h);
    let mut k = 0;
    // A blur made small: both its passes, into `through` then `into`. Mirrored, with a pixel more past its right and lower
    // edges, which the stretching reads (past the others, it reads their own again).
    let small_blur = |v: &mut Vec<f32>, batches: &mut Vec<Batch>, cursor: &mut usize, [from, through, into]: [usize; 3], step: i32, sigma: f32, tint: Option<u32>| {
        let few = |length: i32| (length + step - 1) / step + i32::from(mirror);
        let (sw, sh) = (few(w), few(h));
        // (Each reads its source at the middle of a texel, half a one past the middle of the pixels it stands for: the shader
        // takes the texel it falls in. `stretch` puts it back.)
        let read = |few: i32| (0.5, (few * step) as f32 + 0.5);
        let size = |target: usize| (target_at(layer, target).2, target_at(layer, target).3);
        write_blur_pass_from(v, (x, y, sw, h), read(sw), (0.0, h as f32), (w, h), size(from), false, sigma, None, mirror);
        pass(batches, cursor, from, through, true);
        write_blur_pass_from(v, (x, y, sw, sh), (0.0, sw as f32), read(sh), (sw, h), size(through), true, sigma, tint, mirror);
        pass(batches, cursor, through, into, true);
    };
    while k < ops.len() {
        let op = &ops[k];
        let (mut other, mut third) = ((current + 1) % 3, (current + 2) % 3);
        if step > 1 && !(op.kind == FilterOpKind::Matrix && k == ops.len() - 1) {
            // Made small by the blur before: large again for this step.
            let (_, _, tw, th) = target_at(layer, current);
            write_stretched_picture(v, (x, y, w, h), step, (tw, th));
            pass(batches, cursor, current, other, true);
            (current, step) = (other, 1);
            (other, third) = ((current + 1) % 3, (current + 2) % 3);
        }
        let (_, _, w0, h0) = target_at(layer, current);
        let (_, _, w1, h1) = target_at(layer, other);
        match op.kind {
            FilterOpKind::TextShadow => {
                // Text shadows next to one another: each the same picture's silhouette (blurred across, then down, tinted
                // and moved), into the third target from the last one up (the first on top); the picture itself not laid
                // over them (the text is drawn over its shadows on its own).
                let mut last = k;
                while last + 1 < ops.len() && ops[last + 1].kind == FilterOpKind::TextShadow {
                    last += 1;
                }
                for j in (k..=last).rev() {
                    let shadow = &ops[j];
                    let sigma = shadow.sigma * layer.effect_scale;
                    let m = &layer.effect_matrix;
                    let (ox, oy) =
                        ((shadow.dx * m[0] + shadow.dy * m[2]) * layer.pixel_scale, (shadow.dx * m[1] + shadow.dy * m[3]) * layer.pixel_scale);
                    let (dx, dy) = (ox.round_ties_even() as i32, oy.round_ties_even() as i32);
                    let (mut from, mut wf, mut hf) = (current, w0, h0);
                    if sigma > 0.0 {
                        write_blur_pass(v, x, y, w, h, w0, h0, false, sigma, None, 1.0);
                        pass(batches, cursor, current, other, true);
                        (from, wf, hf) = (other, w1, h1);
                    }
                    write_blur_pass(v, x + dx, y + dy, w, h, wf, hf, true, sigma, Some(shadow.rgba), 1.0);
                    pass(batches, cursor, from, third, j == last);
                }
                current = third;
                k = last + 1;
                continue;
            }
            // (Where its picture goes, once it is made.)
            FilterOpKind::Apart => {}
            FilterOpKind::Matrix => {
                if k == ops.len() - 1 {
                    break; // the composite goes through it
                }
                write_through_matrix(v, x, y, w, h, w0, h0, &op.matrix, 1.0);
                pass(batches, cursor, current, other, true);
                current = other;
            }
            FilterOpKind::Blur => {
                let sigma = op.sigma * layer.effect_scale;
                if let Some((small, narrower)) = reduced(w, h, sigma) {
                    small_blur(v, batches, cursor, [current, other, third], small, narrower, None);
                    (current, step) = (third, small);
                    k += 1;
                    continue;
                }
                write_blur_pass(v, x, y, w, h, w0, h0, false, sigma, None, 1.0);
                pass(batches, cursor, current, other, true);
                write_blur_pass(v, x, y, w, h, w1, h1, true, sigma, None, 1.0);
                pass(batches, cursor, other, third, true);
                current = third;
            }
            FilterOpKind::Depth => {
                // The picture in the shade beside itself, that twice as far beside itself, and so on: 2ⁿ of them in 2n
                // passes, from the picture's place to the offset. Then the picture, as it is, over them.
                let m = &layer.effect_matrix;
                let far = ((op.dx * m[0] + op.dy * m[2]) * layer.pixel_scale, (op.dx * m[1] + op.dy * m[3]) * layer.pixel_scale);
                let times = op.doublings();
                let all = ((1u32 << times) - 1) as f32;
                let (mut from, mut into) = (current, other);
                for n in 0..times {
                    let part = (1u32 << n) as f32 / all;
                    let (dx, dy) = ((far.0 * part).round_ties_even() as i32, (far.1 * part).round_ties_even() as i32);
                    let (_, _, wf, hf) = target_at(layer, from);
                    let light = if n == 0 { op.rgba | 0xFF } else { 0xFFFF_FFFF };
                    write_lit_picture(v, x + dx, y + dy, w, h, wf, hf, light);
                    pass(batches, cursor, from, into, true);
                    write_lit_picture(v, x, y, w, h, wf, hf, light);
                    pass(batches, cursor, from, into, false);
                    (from, into) = (into, if into == other { third } else { other });
                }
                if op.rgba & 0xFF != 0xFF {
                    let (_, _, wf, hf) = target_at(layer, from);
                    write_picture(v, x, y, w, h, wf, hf, (op.rgba & 0xFF) as f32 / 255.0);
                    pass(batches, cursor, from, into, true);
                    from = into;
                }
                write_picture(v, x, y, w, h, w0, h0, 1.0);
                pass(batches, cursor, current, from, false);
                current = from;
            }
            FilterOpKind::DropShadow => {
                // The silhouette blurred across, then down, tinted and moved by the offset (through the layer's matrix, on
                // whole pixels as Chromium rounds it), into the third target; the picture over it.
                let sigma = op.sigma * layer.effect_scale;
                let m = &layer.effect_matrix;
                let (ox, oy) = ((op.dx * m[0] + op.dy * m[2]) * layer.pixel_scale, (op.dx * m[1] + op.dy * m[3]) * layer.pixel_scale);
                let (dx, dy) = (ox.round_ties_even() as i32, oy.round_ties_even() as i32);
                if let Some((small, narrower)) = reduced(w, h, sigma) {
                    // Made small, then stretched in its place in the target its first pass was in, under the picture.
                    small_blur(v, batches, cursor, [current, other, third], small, narrower, Some(op.rgba));
                    let (_, _, tw, th) = target_at(layer, third);
                    write_stretched_picture(v, (x + dx, y + dy, w, h), small, (tw, th));
                    pass(batches, cursor, third, other, true);
                    write_picture(v, x, y, w, h, w0, h0, 1.0);
                    pass(batches, cursor, current, other, false);
                    current = other;
                    k += 1;
                    continue;
                }
                let (mut from, mut wf, mut hf) = (current, w0, h0);
                if sigma > 0.0 {
                    write_blur_pass(v, x, y, w, h, w0, h0, false, sigma, None, 1.0);
                    pass(batches, cursor, current, other, true);
                    (from, wf, hf) = (other, w1, h1);
                }
                write_blur_pass(v, x + dx, y + dy, w, h, wf, hf, true, sigma, Some(op.rgba), 1.0);
                pass(batches, cursor, from, third, true);
                write_picture(v, x, y, w, h, w0, h0, 1.0);
                pass(batches, cursor, current, third, false);
                current = third;
            }
        }
        k += 1;
    }
    if whole && step > 1 {
        let (other, (_, _, tw, th)) = ((current + 1) % 3, target_at(layer, current));
        write_stretched_picture(v, (x, y, w, h), step, (tw, th));
        pass(batches, cursor, current, other, true);
        (current, step) = (other, 1);
    }
    Filtered { target: current, step }
}

/// A filtered layer's picture, as its filter left it, over what is under it at its alpha (through its last matrix when
/// the filter ends with one), within the clip it was opened in.
fn write_filtered_composite(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, layer: &Layer, filter: &NodeFilter, current: Filtered) {
    write_filtered_picture(v, layer, filter, current);
    batches.push(Batch::Composite { first: *cursor, texture: target_at(layer, current.target).1, clip: layer.clip, replace: false });
    *cursor += 1;
}

/// The quad of that picture, where it is on the page.
fn write_filtered_picture(v: &mut Vec<f32>, layer: &Layer, filter: &NodeFilter, current: Filtered) {
    let (x, y, w, h) = (layer.x, layer.y, layer.w, layer.h);
    let (_, _, wc, hc) = target_at(layer, current.target);
    let first = v.len();
    match filter.ops.last() {
        Some(last) if last.kind == FilterOpKind::Matrix => write_through_matrix(v, x, y, w, h, wc, hc, &last.matrix, layer.alpha),
        _ => write_picture(v, x, y, w, h, wc, hc, layer.alpha),
    }
    if current.step > 1 {
        stretch(v, first, (w, h), current.step, (wc, hc));
    }
}

/// How many passes a backdrop takes before its composite: its copy, its filter's steps, its corners when rounded.
fn backdrop_pass_count(b: &Layer, list: &DrawList) -> usize {
    1 + b.effects.map_or(0, |f| pass_count(&list.filters[f])) + usize::from(backdrop_cut(b, list).is_some())
}

/// The shape a backdrop with round corners is cut to, white, through its own matrix: each corner's two radii when it was
/// given them (`DrawList::round_last_backdrop`), else round corners no larger than half its shorter side (as cpu.rs).
fn backdrop_cut(b: &Layer, list: &DrawList) -> Option<Item> {
    let item = list.items.get(b.begin)?;
    let white = Item { rgba: 0xFFFF_FFFF, uv: Rect::default(), texture: 0, thickness: 0.0, clip: -1, ..*item };
    if list.backdrop_shape(item).is_some() {
        return Some(Item { kind: ItemKind::Shape, texture: item.uv.x as u32, radius: 0.0, bottom_radius: 0.0, ..white });
    }
    let most = item.rect.w.min(item.rect.h) / 2.0;
    (item.radius > 0.0 || item.bottom_radius > 0.0)
        .then(|| Item { kind: ItemKind::Rect, radius: item.radius.min(most), bottom_radius: item.bottom_radius.min(most), ..white })
}

/// A backdrop (CSS backdrop-filter): the target it is drawn into set aside; what lies under its box in the target it reads
/// (`from`: the one drawn into, or the one under its element's own layer) copied into its target 0; filtered from target to
/// target, its blurs mirrored at the box's edges (only what is under the box is blurred, as Chromium does); its corners
/// cut (a rounded rectangle's coverage multiplied in); the target drawn into taken up again; the picture laid down there
/// at its alpha within the clip it was added in (FrogUI's WriteBackdrop, db85b9ba).
#[allow(clippy::too_many_arguments)]
fn write_backdrop(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, b: &Layer, index: usize, from: &Layer, into: usize, scale: f32, list: &DrawList) {
    let empty = NodeFilter::default();
    let filter = b.effects.map_or(&empty, |f| &list.filters[f]);
    batches.push(Batch::Suspend(into));
    if from.on_output {
        batches.push(Batch::Copy { layer: index, target: 0, across: 0, clear: true });
    } else {
        write_picture_from(v, b.x, b.y, b.w, b.h, from.x, from.y, from.target_w, from.target_h, 1.0);
        batches.push(Batch::Pass { first: *cursor, texture: from.color, layer: index, target: 0, clear: true, multiply: None });
        *cursor += 1;
    }
    let cut = backdrop_cut(b, list);
    // (Its corners are cut in its picture's own pixels.)
    let current = write_filter_passes(v, cursor, batches, b, index, filter, true, cut.is_some());
    if let Some(cut) = cut {
        match cut.kind {
            ItemKind::Shape => write_shape(v, &cut, &list.shapes[cut.texture as usize - 1], scale, None),
            _ => write_quad(v, &cut, scale, 0),
        }
        batches.push(Batch::Pass { first: *cursor, texture: from.color, layer: index, target: current.target, clear: false, multiply: Some(cut.matrix) });
        *cursor += 1;
    }
    batches.push(Batch::Resume(into));
    write_filtered_composite(v, cursor, batches, b, filter, current);
}

/// What a layer added to what is under it is added to: nothing, pictures no more opaque than it leaves room for (one that
/// fades as the other shows), or anything.
#[derive(Debug, PartialEq)]
enum Onto {
    Nothing,
    Room,
    Unknown,
}

/// The same for the layer `l`: known in an isolated layer that holds, before it, only layers added too.
fn added_onto(items: &[Item], layers: &[Layer], layer_at: &[i32], l: usize) -> Onto {
    let begin = layers[l].begin;
    let around = (0..l).rev().find(|&k| !layers[k].is_backdrop && layers[k].end.is_some_and(|end| end > begin));
    let Some(around) = around.filter(|&k| layers[k].isolated && layers[k].mask_at.is_none_or(|at| at > begin)) else { return Onto::Unknown };
    let (mut at, mut before) = (layers[around].begin + 1, 0.0);
    while at < begin {
        let added = usize::try_from(layer_at[at]).ok().map(|k| &layers[k]).filter(|k| items[at].kind == ItemKind::LayerBegin && DrawList::blend_of(&items[k.begin]) == BLEND_PLUS_LIGHTER);
        let Some((added, end)) = added.and_then(|k| Some((k, k.end?))) else { return Onto::Unknown };
        before += added.alpha;
        at = end + 1;
    }
    // (A hair more: the two are rounded apart.)
    match before {
        0.0 => Onto::Nothing,
        _ if before + layers[l].alpha <= 1.004 => Onto::Room,
        _ => Onto::Unknown,
    }
}

/// A layer whose picture is added to what is under it (CSS `plus-lighter`: two pictures that fade into one another keep
/// their light and stay opaque). Its colours first, at an alpha of 0, which leaves what is under them as it is (ONE,
/// ONE_MINUS_SRC_ALPHA). Then its alpha: the engine's blend that adds squares it (SRC_ALPHA, ONE), so it is added as the
/// difference of two squares, a = ((1 + a) / 2)² - ((1 - a) / 2)², both of them made in its second target: neither goes
/// past opaque where what is under leaves it room (`Onto::Room`). Without that target its square is added: right where it is
/// opaque or clear.
fn write_added(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, layer: &Layer, index: usize) {
    let alpha = layer.alpha.clamp(0.0, 1.0);
    let byte = |a: f32| (a * 255.0).round_ties_even() as u32;
    let tinted = |v: &mut Vec<f32>, (tw, th): (i32, i32), tint: u32| {
        let first = v.len();
        write_picture(v, layer.x, layer.y, layer.w, layer.h, tw, th, 1.0);
        let (lo, hi) = packed(tint);
        for corner in 0..4 {
            (v[first + 8 + corner * 2], v[first + 9 + corner * 2]) = (lo, hi);
        }
    };
    let own = (layer.target_w, layer.target_h);
    let mut push = |batch: fn(usize, &Layer, usize) -> Batch| {
        batches.push(batch(*cursor, layer, index));
        *cursor += 1;
    };
    tinted(v, own, byte(alpha) << 24 | byte(alpha) << 16 | byte(alpha) << 8);
    push(|first, layer, _| Batch::Added { first, texture: layer.color, how: Adding::Colours });
    let root = byte(alpha.sqrt());
    let (fbo, _, tw, th) = layer.second;
    if fbo == 0 {
        tinted(v, own, root);
        return push(|first, layer, _| Batch::Added { first, texture: layer.color, how: Adding::Alpha });
    }
    tinted(v, own, 0xFF);
    push(|first, _, layer| Batch::Half { first, layer, inverted: false });
    tinted(v, (tw, th), root);
    push(|first, layer, _| Batch::Added { first, texture: layer.second.1, how: Adding::Alpha });
    let (x, y, w, h) = (layer.x as f32, layer.y as f32, layer.w as f32, layer.h as f32);
    let white = Item { kind: ItemKind::Rect, rgba: 0xFFFF_FFFF, rect: Rect::new(x - 1.0, y - 1.0, w + 2.0, h + 2.0), ..NO_ITEM };
    write_quad(v, &white, 1.0, 0);
    push(|first, _, layer| Batch::Half { first, layer, inverted: true });
    tinted(v, (tw, th), root);
    push(|first, layer, _| Batch::Added { first, texture: layer.second.1, how: Adding::LessAlpha });
}

const NO_ITEM: Item = Item {
    kind: ItemKind::Rect,
    rgba: 0,
    rect: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
    uv: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
    radius: 0.0,
    bottom_radius: 0.0,
    thickness: 0.0,
    texture: 0,
    clip: -1,
    matrix: 0,
};

/// A blending layer (CSS mix-blend-mode): the target drawn into set aside; its picture copied to the left of its second
/// target (through its colours' matrix when it has one: the filter first, then the blend), what is under it (in the target
/// it is laid onto) to the right; that target taken up again; the two blended (UI shader mode 10: the backdrop W texels to
/// the right) and the result, which holds the backdrop, written in place (FrogUI's WriteBlend, 75fb4adb, 41466609).
fn write_blend(v: &mut Vec<f32>, cursor: &mut usize, batches: &mut Vec<Batch>, layer: &Layer, index: usize, under: &Layer, into: usize) {
    batches.push(Batch::Suspend(into));
    let (_, side, side_w, side_h) = target_at(layer, 1);
    match layer.filter {
        Some(m) => write_through_matrix(v, layer.x, layer.y, layer.w, layer.h, layer.target_w, layer.target_h, &m, 1.0),
        None => write_picture(v, layer.x, layer.y, layer.w, layer.h, layer.target_w, layer.target_h, 1.0),
    }
    batches.push(Batch::Pass { first: *cursor, texture: layer.color, layer: index, target: 1, clear: true, multiply: None });
    *cursor += 1;
    if under.on_output {
        batches.push(Batch::Copy { layer: index, target: 1, across: layer.w, clear: false });
    } else {
        write_picture_from(v, layer.x + layer.w, layer.y, layer.w, layer.h, under.x + layer.w, under.y, under.target_w, under.target_h, 1.0);
        batches.push(Batch::Pass { first: *cursor, texture: under.color, layer: index, target: 1, clear: false, multiply: None });
        *cursor += 1;
    }
    batches.push(Batch::Resume(into));
    write_layer_quad(v, layer.x, layer.y, layer.w, layer.h, side_w, side_h);
    v.extend_from_slice(&[0.0, 0.0, 0.0, 0.0, layer.w as f32, 0.0, f32::from(layer.blend), layer.alpha.clamp(0.0, 1.0)]);
    v.extend_from_slice(&[0.0, 0.0, 0.0, BLEND_COMPOSITE_MODE]);
    v.extend_from_slice(&[0.0; 12]);
    batches.push(Batch::Composite { first: *cursor, texture: side, clip: -1, replace: true });
    *cursor += 1;
}

/// A picture blended with its backdrop copied beside it (UI shader mode 10).
const BLEND_COMPOSITE_MODE: f32 = 10.0;

/// The same blur pass with the picture mirrored past the edges of its rectangle (UI shader mode 9): a backdrop's blur.
const MIRRORED_BLUR_PASS_MODE: f32 = 9.0;

/// A quad at x, y, w × h on the surface, its UVs a target's top-left w × h (written bottom-up: V goes down from 1).
fn write_layer_quad(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32) {
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    v.extend_from_slice(&[x0, y0, x1, y1, 0.0, 1.0, w as f32 / tw as f32, 1.0 - h as f32 / th as f32]);
}

/// A layer's picture (its target's top-left w × h, drawn at x, y) in mode 6 at an alpha.
#[allow(clippy::too_many_arguments)]
fn write_picture(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32, alpha: f32) {
    write_picture_from(v, x, y, w, h, x, y, tw, th, alpha);
}

/// The quad written at `first` reads its target (`tw` × `th`) from `across.0` to `across.1` texels from its left, and as much
/// from its top as `down` says, whatever its own size.
fn read_from(v: &mut [f32], first: usize, across: (f32, f32), down: (f32, f32), (tw, th): (i32, i32)) {
    let (u, t) = (|x: f32| x / tw as f32, |y: f32| 1.0 - y / th as f32);
    (v[first + 4], v[first + 5], v[first + 6], v[first + 7]) = (u(across.0), t(down.0), u(across.1), t(down.1));
}

/// The quad written at `first`, a picture's of `w` × `h`, shows it stretched from one pixel in `step` of it (`reduced`),
/// each at the middle of those it stands for and half a pixel further.
fn stretch(v: &mut [f32], first: usize, (w, h): (i32, i32), step: i32, target: (i32, i32)) {
    let at = |length: i32| (-0.5 / step as f32, (length as f32 - 0.5) / step as f32);
    read_from(v, first, at(w), at(h), target);
}

/// That picture over its place, at its size.
fn write_stretched_picture(v: &mut Vec<f32>, (x, y, w, h): (i32, i32, i32, i32), step: i32, (tw, th): (i32, i32)) {
    let first = v.len();
    write_picture(v, x, y, w, h, tw, th, 1.0);
    stretch(v, first, (w, h), step, (tw, th));
}

/// A blur pass drawn at `x`, `y`, `w`, `h` from those texels of a target (`tw` × `th`) whose picture is `picture` large (what
/// a mirrored one is reflected in): fewer than they are along the pass.
#[allow(clippy::too_many_arguments)]
fn write_blur_pass_from(v: &mut Vec<f32>, (x, y, w, h): (i32, i32, i32, i32), across: (f32, f32), down: (f32, f32), picture: (i32, i32), (tw, th): (i32, i32), vertical: bool, sigma: f32, tint: Option<u32>, mirror: bool) {
    let first = v.len();
    write_blur_pass_at(v, x, y, picture.0, picture.1, tw, th, vertical, sigma, tint, 1.0, mirror);
    (v[first + 2], v[first + 3]) = ((x + w) as f32, (y + h) as f32);
    read_from(v, first, across, down, (tw, th));
}

/// The same darkened: each of its colours times those of `light` (0xRRGGBBAA, opaque).
#[allow(clippy::too_many_arguments)]
fn write_lit_picture(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32, light: u32) {
    let first = v.len();
    write_picture(v, x, y, w, h, tw, th, 1.0);
    let (lo, hi) = packed(light);
    for corner in 0..4 {
        (v[first + 8 + corner * 2], v[first + 9 + corner * 2]) = (lo, hi);
    }
}

/// The same from a target whose top left is at `sx`, `sy` on the surface (a backdrop's copy of what is under it).
#[allow(clippy::too_many_arguments)]
fn write_picture_from(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, tw: i32, th: i32, alpha: f32) {
    let a = (alpha * 255.0).round_ties_even().clamp(0.0, 255.0) as u32;
    let (lo, hi) = packed(a << 24 | a << 16 | a << 8 | a);
    let (tw, th) = (tw as f32, th as f32);
    v.extend_from_slice(&[
        x as f32,
        y as f32,
        (x + w) as f32,
        (y + h) as f32,
        (x - sx) as f32 / tw,
        1.0 - (y - sy) as f32 / th,
        (x + w - sx) as f32 / tw,
        1.0 - (y + h - sy) as f32 / th,
    ]);
    v.extend_from_slice(&[lo, hi, lo, hi, lo, hi, lo, hi, w as f32 * 0.5, h as f32 * 0.5, 0.0, COMPOSITE_MODE]);
    v.extend_from_slice(&[0.0; 12]);
}

/// An image of a premultiplied texture (`DrawList::picture`) in mode 6, times its colour.
fn write_premultiplied(v: &mut Vec<f32>, item: &Item, scale: f32) {
    let a = item.rgba & 0xFF;
    let c = |shift: u32| (((item.rgba >> shift) & 0xFF) * a + 127) / 255;
    let (lo, hi) = packed(c(24) << 24 | c(16) << 16 | c(8) << 8 | a);
    let (r, uv) = (item.rect, item.uv);
    v.extend_from_slice(&[r.x * scale, r.y * scale, (r.x + r.w) * scale, (r.y + r.h) * scale, uv.x, uv.y, uv.x + uv.w, uv.y + uv.h]);
    v.extend_from_slice(&[lo, hi, lo, hi, lo, hi, lo, hi, r.w * scale * 0.5, r.h * scale * 0.5, 0.0, COMPOSITE_MODE]);
    v.extend_from_slice(&[0.0; 12]);
}

/// The same through a colour matrix (mode 7).
#[allow(clippy::too_many_arguments)]
fn write_through_matrix(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32, m: &ColorMatrix, alpha: f32) {
    let m = m.0;
    write_layer_quad(v, x, y, w, h, tw, th);
    v.extend_from_slice(&[m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7]]);
    v.extend_from_slice(&[m[8], m[9], m[10], FILTERED_COMPOSITE_MODE, m[11], alpha.clamp(0.0, 1.0), 0.0, 0.0]);
    v.extend_from_slice(&[0.0; 8]);
}

/// One blur pass from a target's top-left w × h, drawn at x, y: horizontal or vertical, tinted (a straight 0xRRGGBBAA,
/// sent premultiplied) or not; mirrored (mode 9) past the edges of the source's top-left w × h, in texels (its rows the
/// target's last h), or not (mode 8).
#[allow(clippy::too_many_arguments)]
fn write_blur_pass_at(v: &mut Vec<f32>, x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32, vertical: bool, sigma: f32, tint: Option<u32>, alpha: f32, mirror: bool) {
    write_layer_quad(v, x, y, w, h, tw, th);
    match tint {
        Some(t) => {
            let ta = (t & 0xFF) as f32 / 255.0;
            let ch = |shift: u32| ((t >> shift) & 0xFF) as f32 / 255.0 * ta;
            v.extend_from_slice(&[ch(24), ch(16), ch(8), ta]);
        }
        None => v.extend_from_slice(&[0.0, 0.0, 0.0, -1.0]),
    }
    v.extend_from_slice(&[if vertical { 0.0 } else { 1.0 }, if vertical { 1.0 } else { 0.0 }, sigma, alpha.clamp(0.0, 1.0)]);
    if mirror {
        v.extend_from_slice(&[0.0, (th - h) as f32, w as f32, MIRRORED_BLUR_PASS_MODE]);
        v.extend_from_slice(&[th as f32, 0.0, 0.0, 0.0]);
        v.extend_from_slice(&[0.0; 8]);
    } else {
        v.extend_from_slice(&[0.0, 0.0, 0.0, BLUR_PASS_MODE]);
        v.extend_from_slice(&[0.0; 12]);
    }
}

/// A turned image as a 3 by 3 grid: its inside as it is, and a ring `half` physical pixels (before the matrix) each side
/// of its edges whose alpha goes from its own to none outwards, sampling its edge texels alone: from half a pixel inside, their
/// middle for a picture drawn a pixel to a pixel. (A texture is repeated: at its very edge a texel is mixed with the opposite
/// one. A triangle's shape, empty at its top and full at its bottom, had a line along its top.)
fn write_feathered(v: &mut Vec<f32>, item: &Item, scale: f32, half: f32) {
    let (x0, y0) = (item.rect.x * scale, item.rect.y * scale);
    let (x1, y1) = ((item.rect.x + item.rect.w) * scale, (item.rect.y + item.rect.h) * scale);
    let (w, h) = (x1 - x0, y1 - y0);
    let (hx, hy) = (half.min(w / 4.0), half.min(h / 4.0));
    let (inside_x, inside_y) = (half.max(0.5).min(w / 4.0), half.max(0.5).min(h / 4.0));
    let xs = [x0 - hx, x0 + inside_x, x1 - inside_x, x1 + hx];
    let ys = [y0 - hy, y0 + inside_y, y1 - inside_y, y1 + hy];
    let (ua, va, ub, vb) = (item.uv.x, item.uv.y, item.uv.x + item.uv.w, item.uv.y + item.uv.h);
    let fx = |a: usize| if w > 0.0 { (xs[a.clamp(1, 2)] - x0) / w } else { 0.0 };
    let fy = |b: usize| if h > 0.0 { (ys[b.clamp(1, 2)] - y0) / h } else { 0.0 };
    // The quad's colour where the corner falls (inside it), its alpha none on the outer ring.
    let at = |a: usize, b: usize| {
        let outside = a == 0 || a == 3 || b == 0 || b == 3;
        packed(if outside { item.rgba & 0xFFFF_FF00 } else { item.rgba })
    };
    for j in 0..3 {
        for i in 0..3 {
            let (tl, tr, br, bl) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            v.extend_from_slice(&[
                xs[i],
                ys[j],
                xs[i + 1],
                ys[j + 1],
                ua + fx(i) * (ub - ua),
                va + fy(j) * (vb - va),
                ua + fx(i + 1) * (ub - ua),
                va + fy(j + 1) * (vb - va),
                tl.0,
                tl.1,
                tr.0,
                tr.1,
                br.0,
                br.1,
                bl.0,
                bl.1,
                (xs[i + 1] - xs[i]) * 0.5,
                (ys[j + 1] - ys[j]) * 0.5,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ]);
        }
    }
}

fn write_quad(v: &mut Vec<f32>, item: &Item, scale: f32, table: u32) {
    let x0 = item.rect.x * scale;
    let y0 = item.rect.y * scale;
    let x1 = (item.rect.x + item.rect.w) * scale;
    let y1 = (item.rect.y + item.rect.h) * scale;
    let half_w = (x1 - x0) * 0.5;
    let half_h = (y1 - y0) * 0.5;
    let radius = item.radius * scale;
    let thickness = item.thickness * scale;
    let mode = match item.kind {
        ItemKind::Image => 0.0,
        ItemKind::Glyph => 1.0,
        ItemKind::Rect => 2.0,
        ItemKind::Ring => 3.0,
        ItemKind::Shape => 11.0,
        ItemKind::LayerBegin | ItemKind::LayerEnd | ItemKind::LayerMask | ItemKind::Backdrop => 0.0,
    };
    let sdf = mode >= 2.0;
    // misc.y: the bottom corners' radius on a fill; the halo's radius (none) on a ring.
    let misc_y = if item.kind == ItemKind::Rect { item.bottom_radius * scale } else { 0.0 };
    let (mut u0, mut v0, mut u1, mut v1) = if sdf {
        (-half_w, -half_h, half_w, half_h)
    } else {
        (item.uv.x, item.uv.y, item.uv.x + item.uv.w, item.uv.y + item.uv.h)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (x0, y0, x1, y1);
    // Turned by a matrix: its edges cross pixels the quad itself does not reach, so the quad grows by a margin (its UVs
    // with it, its shape the same) and the distance field antialiases them outside too.
    if sdf && item.matrix != 0 {
        let m = 1.5 * scale;
        (x0, y0, x1, y1) = (x0 - m, y0 - m, x1 + m, y1 + m);
        (u0, v0, u1, v1) = (u0 - m, v0 - m, u1 + m, v1 + m);
    }
    let (lo, hi) = packed(item.rgba);
    // The halo's offset from the centre (no halo: zero colour, zero radius).
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    // One instance; the four corners (top-left, top-right, bottom-right, bottom-left) share the colour.
    // A glyph's halo slots carry its coverage table's colour when it has one (0: none).
    let (tl, th) = if table != 0 { packed(table) } else { (0.0, 0.0) };
    v.extend_from_slice(&[
        x0, y0, x1, y1, u0, v0, u1, v1, lo, hi, lo, hi, lo, hi, lo, hi, half_w, half_h, radius, mode, thickness, misc_y,
        -cx, -cy, tl, th, tl, th, tl, th, tl, th,
    ]);
}

/// A shape (UI shader mode 11, ui_instanced.vert): one instance, its coordinates from its centre as a rectangle's (mode
/// 2), its one colour in the first colour slot and a dashed border's corners' lengths after it, its sides' widths in misc
/// (top, right, bottom, left), its corners' horizontal radii in the first halo slots and their vertical ones in the
/// second (top-left, top-right, bottom-right, bottom-left; raw floats), the sides it draws and their lines in the radius
/// slot. All in device pixels.
fn write_shape(v: &mut Vec<f32>, item: &Item, shape: &Shape, scale: f32, band: Option<[f32; 4]>) {
    let (mut x0, mut y0) = (item.rect.x * scale, item.rect.y * scale);
    let (mut x1, mut y1) = ((item.rect.x + item.rect.w) * scale, (item.rect.y + item.rect.h) * scale);
    let (half_w, half_h) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
    let (mut u0, mut v0, mut u1, mut v1) = (-half_w, -half_h, half_w, half_h);
    // One of a ring's bands: that part of the quad, its coordinates the shape's there (device pixels from its centre).
    if let Some([bx0, by0, bx1, by1]) = band {
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        (x0, y0, x1, y1) = (bx0, by0, bx1, by1);
        (u0, v0, u1, v1) = (bx0 - cx, by0 - cy, bx1 - cx, by1 - cy);
    }
    // Turned by a matrix, or its edges between two pixels: its edges' antialiasing reaches past the quad, which grows by a
    // margin (as write_quad's).
    let fine = item.thickness >= BETWEEN_PIXELS as f32;
    let sides = if fine { item.thickness - BETWEEN_PIXELS as f32 } else { item.thickness };
    // (Not a slice of a shadow's texture, which lies edge to edge with others that have none: its fill's edges are put out of it.)
    // (A rounded picture is a cut shape too, with its texture and its corners, and nothing left out: its edges are its own.)
    let slice = item.matrix != 0 && shape.image != 0 && shape.cut != [0.0; 4] && shape.rx == [0.0; 4] && shape.ry == [0.0; 4];
    if (item.matrix != 0 || fine) && !slice {
        let m = 1.5 * scale;
        (x0, y0, x1, y1) = (x0 - m, y0 - m, x1 + m, y1 + m);
        (u0, v0, u1, v1) = (u0 - m, v0 - m, u1 + m, v1 + m);
    }
    let (lo, hi) = packed(item.rgba);
    let s = |a: [f32; 4]| a.map(|r| r * scale);
    let (rx, ry) = (s(shape.rx), s(shape.ry));
    if shape.is_cut() {
        // Mode 12: the fill less an ellipse, its centre from the shape's and its radii where the widths go (device
        // pixels); a texture's coordinates, `(u, v) = local · scale + offset`, where the lengths go, the radius slot 1.
        let (cx, cy) = ((item.rect.x + item.rect.w * 0.5) * scale, (item.rect.y + item.rect.h * 0.5) * scale);
        let c = [shape.cut[0] * scale - cx, shape.cut[1] * scale - cy, shape.cut[2] * scale, shape.cut[3] * scale];
        let mut map = [0.0f32; 4];
        if shape.image != 0 && shape.image_rect.w > 0.0 && shape.image_rect.h > 0.0 {
            let (r, uv) = (&shape.image_rect, &shape.image_uv);
            let (su, sv) = (uv.w / (r.w * scale), uv.h / (r.h * scale));
            map = [su, sv, uv.x + (cx - r.x * scale) * su, uv.y + (cy - r.y * scale) * sv];
        }
        let textured = if shape.image != 0 { 1.0 } else { 0.0 };
        let past = if slice { 4.0 } else { 0.0 };
        v.extend_from_slice(&[
            x0, y0, x1, y1, u0, v0, u1, v1, lo, hi, map[0], map[1], map[2], map[3], 0.0, 0.0, half_w + past, half_h + past, textured, 12.0,
            c[0], c[1], c[2], c[3], rx[0], rx[1], rx[2], rx[3], ry[0], ry[1], ry[2], ry[3],
        ]);
        return;
    }
    let (w, a) = (s(shape.widths), s(shape.arcs));
    // Its one colour, then a dashed border's corners' lengths (raw floats) where the other corners' colours go.
    v.extend_from_slice(&[
        x0, y0, x1, y1, u0, v0, u1, v1, lo, hi, a[0], a[1], a[2], a[3], 0.0, 0.0, half_w, half_h, sides, 11.0, w[0], w[1],
        w[2], w[3], rx[0], rx[1], rx[2], rx[3], ry[0], ry[1], ry[2], ry[3],
    ]);
}

/// The quads a shape is drawn in (device pixels): itself (None) or, for a ring whose inside is large and not turned, four
/// bands round that inside (top, bottom, then left and right between them), each as deep as the side's width or the
/// corners' radii beside it and a pixel of antialiasing, sharing their edges (no pixel drawn twice): the inside, which
/// the ring does not cover, is never shaded (a thousand rings of 2,000 px filled their insides for nothing).
fn shape_bands(item: &Item, list: &DrawList, scale: f32) -> Few4 {
    let whole = Few4 { items: [None; 4], count: 1 };
    let Some(shape) = (item.texture as usize).checked_sub(1).and_then(|s| list.shapes.get(s)) else { return whole };
    // Drawn only within its part (a shadow's shape in a box's corner's square): that quad, not turned (the list draws
    // parts only outside matrices).
    if !shape.part.is_empty() && item.matrix == 0 {
        let p = &shape.part;
        let (x0, y0) = ((p.x.max(item.rect.x)) * scale, (p.y.max(item.rect.y)) * scale);
        let (x1, y1) = ((p.right().min(item.rect.right())) * scale, (p.bottom().min(item.rect.bottom())) * scale);
        // (Outside the shape: a quad of no size, one instance still, as the count before the writing expects.)
        let (x1, y1) = (x1.max(x0), y1.max(y0));
        return Few4 { items: [Some([x0, y0, x1, y1]), None, None, None], count: 1 };
    }
    if item.matrix != 0 || shape.widths.iter().all(|&w| w <= 0.0) {
        return whole;
    }
    let (x0, y0) = (item.rect.x * scale, item.rect.y * scale);
    let (x1, y1) = ((item.rect.x + item.rect.w) * scale, (item.rect.y + item.rect.h) * scale);
    let [wt, wr, wb, wl] = shape.widths;
    // The inside left out lies within the ring's inner shape: the box less the widths, inset further by each inner
    // corner's radius times 1 - 1/√2 (its curve's point at 45 degrees), and a pixel of antialiasing.
    let k = 1.0 - std::f32::consts::FRAC_1_SQRT_2;
    let irx = [(shape.rx[0] - wl).max(0.0), (shape.rx[1] - wr).max(0.0), (shape.rx[2] - wr).max(0.0), (shape.rx[3] - wl).max(0.0)];
    let iry = [(shape.ry[0] - wt).max(0.0), (shape.ry[1] - wt).max(0.0), (shape.ry[2] - wb).max(0.0), (shape.ry[3] - wb).max(0.0)];
    let top = (wt + k * iry[0].max(iry[1])) * scale + 1.0;
    let bottom = (wb + k * iry[3].max(iry[2])) * scale + 1.0;
    let left = (wl + k * irx[0].max(irx[3])) * scale + 1.0;
    let right = (wr + k * irx[1].max(irx[2])) * scale + 1.0;
    let (yt, yb, xl, xr) = (y0 + top, y1 - bottom, x0 + left, x1 - right);
    // Worth it only where the inside left out is large.
    if !(yb > yt && xr > xl && (yb - yt) * (xr - xl) > 4096.0) {
        return whole;
    }
    Few4 { items: [Some([x0, y0, x1, yt]), Some([x0, yb, x1, y1]), Some([x0, yt, xl, yb]), Some([xr, yt, x1, yb])], count: 4 }
}

/// Up to four bands of a shape (None: the whole quad).
struct Few4 {
    items: [Option<[f32; 4]>; 4],
    count: usize,
}

impl Few4 {
    fn as_slice(&self) -> &[Option<[f32; 4]>] {
        &self.items[..self.count]
    }
    fn len(&self) -> usize {
        self.count
    }
}

/// `a · b` of two 4×4 matrices in System.Numerics' layout (row vectors, M11 first).
fn mul4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            out[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    out
}

#[cfg(test)]
mod sheet_tests {
    use super::*;
    use lilyframe_host::draw::FilterOp;

    fn thing(begin: usize, w: i32, h: i32) -> (usize, Apart) {
        (begin, Apart { number: begin as u32 + 1, x: 0, y: 0, w, h, u: 0, v: 0 })
    }

    /// A turned picture's edge is mixed with nothing of its opposite one, whatever it is stretched by: none of its corners is
    /// nearer than half a texel to its texture's edge (which repeats). Its size on the page is what it was.
    #[test]
    fn a_turned_pictures_edges_take_nothing_from_the_opposite_ones() {
        let item = Item {
            kind: ItemKind::Image,
            rgba: 0xFFFF_FFFF,
            rect: Rect::new(10.0, 20.0, 40.0, 30.0),
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            radius: 0.0,
            bottom_radius: 0.0,
            thickness: 0.0,
            texture: 1,
            clip: -1,
            matrix: 1,
        };
        for stretch in [0.3f32, 1.0, 1.4, 6.0] {
            let mut v = Vec::new();
            super::write_feathered(&mut v, &item, 2.0, 0.5 / stretch);
            assert_eq!(v.len(), super::FEATHER_QUADS * 32);
            for quad in v.chunks_exact(32) {
                for (at, size) in [(quad[4], 80.0f32), (quad[6], 80.0), (quad[5], 60.0), (quad[7], 60.0)] {
                    assert!(at * size >= 0.499 && at * size <= size - 0.499, "stretched {stretch}: a corner {} texels in", at * size);
                }
            }
            let (left, right) = (v.chunks_exact(32).map(|q| q[0]).fold(f32::MAX, f32::min), v.chunks_exact(32).map(|q| q[2]).fold(f32::MIN, f32::max));
            assert!((left - (20.0 - 0.5 / stretch)).abs() < 1e-3 && (right - (100.0 + 0.5 / stretch)).abs() < 1e-3, "stretched {stretch}: {left} to {right}");
        }
    }

    #[test]
    fn things_given_apart_have_each_its_place_in_the_sheet() {
        let mut things = vec![thing(0, 60, 10), thing(1, 50, 40), thing(2, 40, 30), thing(3, 100, 20), thing(4, 101, 5)];
        let rows = arrange(&mut things, 100, 300);
        assert_eq!(things.iter().map(|(begin, _)| *begin).collect::<Vec<_>>(), [0, 1, 2, 3], "in their order, but for one too wide");
        for (k, (_, a)) in things.iter().enumerate() {
            assert!(a.u >= 0 && a.v >= 0 && a.u + a.w <= 100 && a.v + a.h <= rows, "{a:?}");
            for (_, b) in &things[k + 1..] {
                assert!(a.u + a.w <= b.u || b.u + b.w <= a.u || a.v + a.h <= b.v || b.v + b.h <= a.v, "{a:?} {b:?}");
            }
        }
        // Two shelves are all there is room for: what does not fit stays on the page.
        let mut things = vec![thing(0, 90, 40), thing(1, 90, 40), thing(2, 90, 40)];
        assert_eq!((arrange(&mut things, 100, 90), things.len()), (82, 2));
        assert_eq!(arrange(&mut Vec::new(), 100, 90), 0);
    }

    /// A box under a number inside a plain layer, cut by the clip it is opened in; the page's own box beside it is not one.
    #[test]
    fn a_thing_s_box_is_what_it_draws_as_the_page_cuts_it() {
        let mut list = DrawList::new();
        list.rect(Rect::new(0.0, 0.0, 400.0, 300.0), 0xFFFF_FFFF, 0.0, None);
        list.push_clip(Rect::new(0.0, 0.0, 400.0, 50.0));
        list.push_layer_filtered(1.0, Some(&NodeFilter::new([FilterOp::apart(7)])));
        list.rect(Rect::new(100.0, 20.0, 80.0, 60.0), 0xFF00_00FF, 0.0, None);
        list.pop_layer();
        list.pop_clip();
        let boxes = apart_boxes(&list, list.items.len(), 2.0, 800, 600);
        assert_eq!(boxes.len(), 1);
        let a = boxes[0].1;
        // (Two pixels of margin for its smooth edges.)
        assert_eq!((a.number, a.x, a.y, a.w, a.h), (7, 198, 38, 164, 62));
    }

    #[test]
    fn nothing_of_the_page_is_drawn_in_the_sheet_under_it() {
        let surface = Surface { x: 0, y: 0, w: 100, h: 160, below: 60, pipeline: 0 };
        assert_eq!(scissor_box(&Rect::new(10.0, 80.0, 50.0, 70.0), 1.0, &surface), (10, 60, 50, 20));
        assert_eq!(scissor_box(&Rect::new(10.0, 110.0, 50.0, 20.0), 1.0, &surface).3, 0);
    }
}

#[cfg(test)]
mod scissor_tests {
    use super::{DrawList, Item, ItemKind, Rect, Surface, is_uncut, scissor_box};

    fn surface(x: i32, y: i32, w: i32, h: i32) -> Surface {
        Surface { x, y, w, h, below: 0, pipeline: 0 }
    }

    /// The core clips one axis alone (`overflow-x: clip` beside `overflow-y: visible`) with a band from -1e9 to 1e9 on
    /// the other. At a scale of 3 its edges are past `i32`: the box is still the band on the surface, neither empty nor
    /// off it (each edge saturated on its own gave y = height + 1 down, x = `i32::MIN` across: nothing drawn).
    #[test]
    fn a_clip_endless_on_an_axis_is_cut_to_the_surface() {
        let far = 1.0e9;
        let window = surface(0, 0, 1200, 900);
        // Across 10 to 60, endless down: 30 to 180 on the whole height.
        assert_eq!(scissor_box(&Rect::new(10.0, -far, 50.0, 2.0 * far), 3.0, &window), (30, 0, 150, 900));
        // Down 10 to 60 (from the top: 720 to 870 from GL's bottom), endless across.
        assert_eq!(scissor_box(&Rect::new(-far, 10.0, 2.0 * far, 50.0), 3.0, &window), (0, 720, 1200, 150));
        // Endless both ways: the surface.
        assert_eq!(scissor_box(&Rect::new(-far, -far, 2.0 * far, 2.0 * far), 3.0, &window), (0, 0, 1200, 900));
        // On a layer's target, 400 x 300 at (300, 200) on the window: from the target's origin.
        let layer = surface(300, 200, 400, 300);
        assert_eq!(scissor_box(&Rect::new(110.0, -far, 50.0, 2.0 * far), 3.0, &layer), (30, 0, 150, 300));
        assert_eq!(scissor_box(&Rect::new(-far, 70.0, 2.0 * far, 50.0), 3.0, &layer), (0, 140, 400, 150));
        // A band beside the target: empty there.
        let (_, _, w, _) = scissor_box(&Rect::new(10.0, -far, 50.0, 2.0 * far), 3.0, &layer);
        assert_eq!(w, 0);
    }

    /// A clip within the surface gives the box it gave before; one that goes past it is cut to it (what GL drew of it).
    #[test]
    fn a_clip_that_cuts_nothing_of_an_item_is_not_drawn_with() {
        let mut list = DrawList::new();
        list.push_clip(Rect::new(10.0, 10.0, 100.0, 50.0));
        let item = |kind, x: f32, w: f32| Item { kind, rgba: !0, rect: Rect::new(x, 10.0, w, 50.0), uv: Rect::default(), radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture: 0, clip: 0, matrix: 0 };
        assert!(is_uncut(&list, &item(ItemKind::Image, 10.0, 100.0), 1.0), "a picture that fills it");
        assert!(!is_uncut(&list, &item(ItemKind::Image, 10.0, 101.0), 1.0), "one past it");
        assert!(!is_uncut(&list, &item(ItemKind::Rect, 10.0, 100.0), 1.0), "a rectangle, whose edge fades past it");
        list.push_clip(Rect::new(0.0, 0.0, 300.0, 300.0));
        list.push_clip(Rect::new(0.0, 0.0, 30.0, 30.0));
        assert!(!is_uncut(&list, &Item { clip: 1, ..item(ItemKind::Rect, 20.0, 80.0) }, 1.0), "the clip it is in cuts the one pushed");
        let mut wide = DrawList::new();
        wide.push_clip(Rect::new(0.0, 0.0, 300.0, 300.0));
        assert!(is_uncut(&wide, &item(ItemKind::Rect, 20.0, 80.0), 1.0));
    }

    #[test]
    fn a_clip_on_the_surface_keeps_its_box() {
        let window = surface(0, 0, 800, 600);
        assert_eq!(scissor_box(&Rect::new(10.0, 20.0, 100.0, 50.0), 2.0, &window), (20, 460, 200, 100));
        assert_eq!(scissor_box(&Rect::new(10.5, 20.25, 100.25, 50.5), 1.0, &window), (10, 529, 101, 51));
        assert_eq!(scissor_box(&Rect::new(-10.0, -10.0, 50.0, 50.0), 2.0, &window), (0, 520, 80, 80));
        assert_eq!(scissor_box(&Rect::new(390.0, 290.0, 50.0, 50.0), 2.0, &window), (780, 0, 20, 20));
        // Nothing to clip to: no box.
        let (_, _, w, h) = scissor_box(&Rect::new(10.0, 20.0, -5.0, 0.0), 2.0, &window);
        assert_eq!((w, h), (0, 0));
    }

    /// No rectangle overflows or panics: the box is always within the surface.
    #[test]
    fn any_clip_gives_a_box_within_the_surface() {
        let values = [f32::NEG_INFINITY, -3.0e38, -1.0e9, -1.0, 0.0, 0.5, 1.0e9, 3.0e38, f32::INFINITY, f32::NAN];
        for target in [surface(0, 0, 1200, 900), surface(i32::MAX, i32::MIN, 400, 300), surface(5, 5, 0, 0)] {
            for scale in [1.0, 3.0, 1.0e30] {
                for x in values {
                    for w in values {
                        let (px, py, pw, ph) = scissor_box(&Rect::new(x, w, w, x), scale, &target);
                        assert!(px >= 0 && pw >= 0 && px + pw <= target.w, "{x} {w} {scale}: {px} {pw}");
                        assert!(py >= 0 && ph >= 0 && py + ph <= target.h, "{x} {w} {scale}: {py} {ph}");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(fbo: u32, w: i32, h: i32) -> LayerTarget {
        LayerTarget { fbo, color: fbo, depth: 0, w, h, frame: 0, busy: Vec::new(), taken: (0, 0) }
    }

    /// Takes a target for `span` from `pool` as acquire_target does (a new one when none is free), and gives its fbo.
    fn take(pool: &mut Vec<LayerTarget>, frame: u64, w: i32, h: i32, span: Span) -> u32 {
        let (tw, th) = ((w + 63) / 64 * 64, (h + 63) / 64 * 64);
        if let Some(k) = LayerTarget::pick(pool, frame, tw, th, span) {
            pool[k].take(frame, span);
            return pool[k].fbo;
        }
        let fbo = pool.len() as u32 + 1;
        pool.push(LayerTarget { busy: vec![span], taken: span, frame, ..target(fbo, tw, th) });
        fbo
    }

    fn plain_layer() -> Layer {
        Layer {
            begin: 0,
            end: None,
            alpha: 1.0,
            filter: None,
            effects: None,
            clip: -1,
            effect_scale: 1.0,
            pixel_scale: 1.0,
            effect_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            second: (0, 0, 0, 0),
            third: (0, 0, 0, 0),
            mask_at: None,
            isolated: false,
            is_backdrop: false,
            is_root: false,
            group: 0,
            on_output: false,
            blend: BLEND_PLUS_LIGHTER,
            plane: 0,
            mode: LayerMode::Target,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            target_w: 0,
            target_h: 0,
            fbo: 1,
            color: 0,
        }
    }

    /// Two pictures that fade into one another in a layer of their own: the first is on nothing, the second where it has room.
    /// One on anything else, or as opaque as the first, is on it knows not what.
    /// The layers of a group are made one step at a time, the innermost first, where the first of them was; what lays them
    /// down, and what is drawn between them, stays in its order.
    #[test]
    fn a_group_s_pictures_are_made_together_and_laid_down_in_their_order() {
        let draw = |first| Batch::Draw { first, count: 1, texture: 0, clip: -1, matrix: 0 };
        let laid = |first| Batch::Composite { first, texture: 0, clip: -1, replace: false };
        let pass = |first, layer| Batch::Pass { first, texture: 0, layer, target: 1, clear: true, multiply: None };
        // A mask (0) with a picture in it (1), a blur (2) in two steps, two backdrops (3, 4), one layer alone (5).
        let batches = vec![
            draw(0), Batch::Push(0), draw(1), Batch::Mask, Batch::Push(1), draw(2), Batch::Pop, laid(3), Batch::Pop, laid(4), draw(5),
            Batch::Push(2), draw(6), Batch::Pop, pass(7, 2), pass(8, 2), laid(9), Batch::Suspend(6), pass(10, 3), pass(11, 3), Batch::Resume(6), laid(12),
            draw(13), Batch::Suspend(6), pass(14, 4), pass(15, 4), Batch::Resume(6), laid(16), Batch::Push(5), draw(17), Batch::Pop, laid(18),
        ];
        let layers: Vec<Layer> = [(1, false), (1, false), (1, false), (2, true), (2, true), (0, false)]
            .into_iter()
            .map(|(group, is_backdrop)| Layer { group, is_backdrop, ..plain_layer() })
            .collect();
        let expected = vec![
            draw(0), Batch::Push(1), draw(2), Batch::Pop, Batch::Push(2), draw(6), Batch::Pop,
            Batch::Push(0), draw(1), Batch::Mask, laid(3), Batch::Pop, pass(7, 2), pass(8, 2), laid(4), draw(5), laid(9),
            Batch::Suspend(6), pass(10, 3), pass(14, 4), pass(11, 3), pass(15, 4), Batch::Resume(6), laid(12), draw(13), laid(16),
            Batch::Push(5), draw(17), Batch::Pop, laid(18),
        ];
        assert_eq!(format!("{:?}", gather(batches, &layers)), format!("{expected:?}"));
    }

    /// Every step of a filter is drawn within its target, however small that is, and its picture is in the last one.
    #[test]
    fn a_filter_s_steps_hold_in_their_targets() {
        let op = |kind, sigma| FilterOp { kind, sigma, dx: 6.0, dy: 9.0, rgba: 0x0000_0080, ..FilterOp::blur(0.0) };
        use FilterOpKind::{Blur, DropShadow, Matrix, TextShadow};
        use lilyframe_host::draw::FilterOp;
        let kinds: [&[FilterOpKind]; 10] = [
            &[Blur], &[DropShadow], &[Blur, Matrix], &[Matrix, Blur], &[Matrix, Blur, Matrix], &[DropShadow, Matrix], &[Blur, Blur], &[Blur, DropShadow],
            &[Matrix, DropShadow], &[TextShadow, TextShadow],
        ];
        let mut spared = 0;
        for ops in kinds {
            for (w, h) in [(700, 480), (2560, 1600), (64, 64), (9, 700), (5, 5)] {
                for sigma in [0.0, 2.0, 6.0, 18.0, 40.0, 300.0] {
                    for (mirror, whole) in [(false, false), (true, false), (true, true)] {
                        let filter = NodeFilter { ops: ops.iter().map(|&k| op(k, sigma)).collect() };
                        let sizes = step_sizes(&filter, (w, h), 1.0, mirror);
                        assert_eq!(sizes[0], (w, h));
                        spared += sizes.iter().filter(|&&s| s != (w, h)).count();
                        let at = |k: usize| (k as u32 + 1, k as u32 + 1, sizes[k].0, sizes[k].1);
                        let layer = Layer { x: 30, y: 40, w, h, target_w: w, target_h: h, fbo: 1, color: 1, second: at(1), third: at(2), ..plain_layer() };
                        let (mut v, mut cursor, mut batches) = (Vec::new(), 0, Vec::new());
                        let last = write_filter_passes(&mut v, &mut cursor, &mut batches, &layer, 0, &filter, mirror, whole);
                        let said = format!("{ops:?} {w}x{h} {sigma} {mirror} {whole}");
                        for batch in &batches {
                            let Batch::Pass { first, target, .. } = *batch else { panic!("{batch:?}") };
                            let q = &v[first * FLOATS_PER_QUAD..][..4];
                            let (tw, th) = sizes[target];
                            // (A shadow is moved past its picture's edge.)
                            let (mx, my) = if ops.iter().any(|k| matches!(k, DropShadow | TextShadow)) { (6.0, 9.0) } else { (0.0, 0.0) };
                            assert!(q[2] - 30.0 <= tw as f32 + mx && q[3] - 40.0 <= th as f32 + my, "{said}: {q:?} in {tw}x{th}");
                        }
                        let (_, _, tw, th) = target_at(&layer, last.target);
                        assert!((w + last.step - 1) / last.step <= tw && (h + last.step - 1) / last.step <= th, "{said}");
                        assert!(!whole || last.step == 1);
                    }
                }
            }
        }
        assert!(spared > 100, "{spared}");
    }

    /// Backdrops go together until something drawn since the first is under the next; layers that read nothing always do.
    #[test]
    fn a_backdrop_over_what_was_drawn_since_starts_a_group_of_its_own() {
        let backdrop = |begin, x| Layer { begin, end: Some(begin), is_backdrop: true, mode: LayerMode::Target, x, y: 0, w: 10, h: 10, ..plain_layer() };
        let item = |kind| Item { kind, ..NO_ITEM };
        let items = [ItemKind::Backdrop, ItemKind::Rect, ItemKind::Backdrop, ItemKind::Rect, ItemKind::Backdrop, ItemKind::Backdrop].map(item);
        // (The second rectangle is under the third backdrop.)
        let bounds = [0.0, 0.0, 0.0, 40.0, 0.0, 0.0].map(|x| Rect::new(x, 0.0, 10.0, 10.0));
        let mut layers = vec![backdrop(0, 0), backdrop(2, 20), backdrop(4, 45), backdrop(5, 60)];
        let mut wants: Vec<Want> = (0..4).map(|layer| Want { layer, slot: Slot::First, w: 10, h: 10, span: (0, 0) }).collect();
        group(&items, &bounds, &mut layers, &[0, -1, 1, -1, 2, 3], &mut wants);
        assert_eq!(layers.iter().map(|l| l.group).collect::<Vec<_>>(), [1, 1, 2, 2]);
        assert_eq!(wants.iter().map(|w| w.span).collect::<Vec<_>>(), [(0, 2), (0, 2), (4, 5), (4, 5)]);
    }

    #[test]
    fn what_a_layer_is_added_to_is_known_in_a_layer_of_added_ones() {
        let onto = |isolated: bool, thing: bool, alphas: [f32; 2]| {
            let mut list = DrawList::new();
            if isolated {
                list.push_isolated_layer(1.0, None);
            }
            if thing {
                list.rect(Rect::new(0.0, 0.0, 9.0, 9.0), 0xFF, 0.0, None);
            }
            for alpha in alphas {
                list.push_blend_layer(alpha, None, BLEND_PLUS_LIGHTER);
                list.rect(Rect::new(0.0, 0.0, 9.0, 9.0), 0xFF, 0.0, None);
                list.pop_layer();
            }
            if isolated {
                list.pop_layer();
            }
            let (mut layers, mut layer_at, mut open) = (Vec::new(), vec![-1; list.items.len()], Vec::new());
            for (i, item) in list.items.iter().enumerate() {
                match item.kind {
                    ItemKind::LayerBegin => {
                        open.push(layers.len());
                        layer_at[i] = layers.len() as i32;
                        layers.push(Layer { begin: i, alpha: item.thickness, isolated: DrawList::is_isolated(item), blend: DrawList::blend_of(item), ..plain_layer() });
                    }
                    ItemKind::LayerEnd => layers[open.pop().unwrap()].end = Some(i),
                    _ => {}
                }
            }
            let first = usize::from(isolated);
            [first, first + 1].map(|l| added_onto(&list.items, &layers, &layer_at, l))
        };
        assert_eq!(onto(true, false, [0.25, 0.75]), [Onto::Nothing, Onto::Room]);
        assert_eq!(onto(true, false, [1.0, 1.0]), [Onto::Nothing, Onto::Unknown]);
        assert_eq!(onto(true, true, [0.25, 0.75]), [Onto::Unknown, Onto::Unknown]);
        assert_eq!(onto(false, false, [0.25, 0.75]), [Onto::Unknown, Onto::Unknown]);
    }

    /// A layer added to what is under it (`plus-lighter`): the steps, blended as the engine blends them on bytes, add its
    /// colours and its alpha, whatever that is.
    #[test]
    fn a_layer_is_added_colour_and_alpha() {
        let quantized = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() / 255.0;
        for under in [0.0f32, 0.1, 0.35, 0.5] {
            for a in [0.0f32, 0.2, 0.5, 0.8, 1.0] {
                for alpha in [0.0f32, 0.25, 0.5, 1.0].into_iter().filter(|alpha| under + alpha <= 1.0) {
                    let layer = Layer { alpha, x: 0, y: 0, w: 8, h: 8, second: (2, 3, 64, 64), color: 1, target_w: 64, target_h: 64, ..plain_layer() };
                    let (mut v, mut cursor, mut batches) = (Vec::new(), 0, Vec::new());
                    write_added(&mut v, &mut cursor, &mut batches, &layer, 0);
                    assert_eq!((cursor, v.len()), (5, 5 * FLOATS_PER_QUAD));
                    let tint = |first: usize| {
                        let (lo, hi) = (v[first * FLOATS_PER_QUAD + 8] as u32, v[first * FLOATS_PER_QUAD + 9] as u32);
                        [lo & 0xFF, lo >> 8, hi & 0xFF, hi >> 8].map(|c| c as f32 / 255.0)
                    };
                    let (mut colour, mut whole, mut half) = (under * 0.5, under, 0.0);
                    for batch in &batches {
                        match *batch {
                            Batch::Half { first, inverted: false, .. } => half = quantized(a * tint(first)[3] + 0.5 * (1.0 - a * tint(first)[3])),
                            Batch::Half { inverted: true, .. } => half = quantized(1.0 - half),
                            Batch::Added { first, texture, how } => {
                                let (t, from) = (tint(first), if texture == layer.color { a } else { half });
                                let (c, s) = (a * 0.5 * t[0], from * t[3]);
                                match how {
                                    Adding::Colours => (colour, whole) = (quantized(c + colour * (1.0 - s)), quantized(s + whole * (1.0 - s))),
                                    Adding::Alpha => (colour, whole) = (quantized(c * s + colour), quantized(s * s + whole)),
                                    Adding::LessAlpha => (colour, whole) = (quantized(colour - c * s), quantized(whole - s * s)),
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                    let near = |got: f32, wanted: f32| (got - wanted).abs() < 0.013;
                    assert!(near(whole, under + a * alpha) && near(colour, under * 0.5 + a * 0.5 * alpha), "{under} {a} {alpha}: {whole} {colour}");
                }
            }
        }
    }

    /// Once frames are rare, the targets the last frame did not use go and those it used stay, in their order.
    #[test]
    fn the_targets_the_last_frame_did_not_use_go() {
        let mut pool = Vec::new();
        let a = take(&mut pool, 1, 1888, 1506, (10, 20));
        let b = take(&mut pool, 1, 1888, 1506, (12, 18));
        let c = take(&mut pool, 2, 300, 200, (5, 9));
        let d = take(&mut pool, 3, 100, 100, (7, 8));
        // Frame 3 used `d` and, with a layer as large, `a`.
        assert_eq!(take(&mut pool, 3, 1888, 1506, (30, 40)), a);
        let gone = LayerTarget::unused_in(&mut pool, 3);
        assert_eq!(gone.iter().map(|t| t.fbo).collect::<Vec<_>>(), vec![b, c]);
        assert_eq!(pool.iter().map(|t| t.fbo).collect::<Vec<_>>(), vec![a, d]);
        // 1920 x 1536 after rounding to 64 pixels, four bytes a pixel.
        assert_eq!(gone[0].bytes(), 1920 * 1536 * 4 * 2);
        assert_eq!(gone[1].bytes(), 320 * 256 * 4 * 2);
        // Nothing used since: none of them goes twice, and a pool the frame used whole keeps everything.
        assert!(LayerTarget::unused_in(&mut pool, 3).is_empty());
        assert_eq!(LayerTarget::unused_in(&mut pool, 4).len(), 2);
        assert!(pool.is_empty());
    }

    /// VS Code's editor at rest: three pairs of layers (a rounded clip's mask and what it masks) of nearly its size, side
    /// by side, planned innermost first, the smallest first. The wants of one frame, as `plan_layers` makes them.
    fn editor_wants() -> Vec<Want> {
        let want = |layer, w, h, span| Want { layer, slot: Slot::First, w, h, span };
        vec![
            want(8, 2078, 1511, (169, 175)),
            want(7, 2078, 1511, (166, 176)),
            want(3, 2214, 1511, (150, 155)),
            want(2, 2214, 1511, (147, 156)),
            want(1, 2214, 1623, (124, 128)),
            want(0, 2214, 1623, (121, 129)),
        ]
    }

    /// Taken largest first, the editor's six layers share two targets; taken as they were planned, the smallest first,
    /// each size found none it fits and took two more.
    #[test]
    fn the_largest_layers_take_their_targets_first() {
        let mut planned = Vec::new();
        for w in editor_wants() {
            take(&mut planned, 1, w.w, w.h, w.span);
        }
        assert_eq!(planned.len(), 6);
        let mut wants = editor_wants();
        Want::largest_first(&mut wants);
        assert_eq!(wants.iter().map(|w| w.layer).collect::<Vec<_>>(), vec![1, 0, 3, 2, 8, 7]);
        let mut pool = Vec::new();
        let fbos: Vec<u32> = wants.iter().map(|w| take(&mut pool, 1, w.w, w.h, w.span)).collect();
        assert_eq!(pool.len(), 2, "{fbos:?}");
        assert_ne!(fbos[0], fbos[1], "a layer inside another has a target of its own");
    }

    /// A frame shares the targets it took already rather than keep busy those of the sizes it asked for once: the others
    /// go unused, and are let go (the editor's six of three sizes, from frames planned the old way, down to two).
    #[test]
    fn a_frame_shares_the_targets_it_took_already() {
        let mut pool = Vec::new();
        for w in editor_wants() {
            take(&mut pool, 1, w.w, w.h, w.span);
        }
        let mut wants = editor_wants();
        Want::largest_first(&mut wants);
        let fbos: Vec<u32> = wants.iter().map(|w| take(&mut pool, 2, w.w, w.h, w.span)).collect();
        let mut used = fbos.clone();
        used.sort();
        used.dedup();
        assert_eq!(used.len(), 2, "{fbos:?}");
        let gone = LayerTarget::unused_in(&mut pool, 2);
        assert_eq!(gone.len(), 4);
        assert!(pool.iter().all(|t| t.w == 2240 && t.h == 1664), "{:?}", pool.iter().map(|t| (t.w, t.h)).collect::<Vec<_>>());
        // Still never one four times as large as the layer: a small layer takes a target of its own.
        assert_eq!(LayerTarget::pick(&pool, 2, 448, 320, (200, 210)), None);
    }

    /// Layers side by side share a target, a layer inside another takes one of its own: as many targets as layers are
    /// open at once (VsCompiled's workbench: ten editor-sized layers a frame, at most two open at once, now two targets).
    #[test]
    fn layers_side_by_side_share_a_target() {
        let mut pool = Vec::new();
        // Planned innermost first, as plan_layers does: 150..154 inside 147..155, then 259..266 and 300..310 beside them.
        let inner = take(&mut pool, 1, 1888, 1506, (150, 154));
        let outer = take(&mut pool, 1, 1888, 1506, (147, 155));
        assert_ne!(inner, outer);
        let third = take(&mut pool, 1, 1888, 1506, (259, 266));
        let fourth = take(&mut pool, 1, 1888, 1506, (300, 310));
        assert!(third == inner || third == outer);
        assert!(fourth == inner || fourth == outer);
        assert_eq!(pool.len(), 2);
        // A layer that ends where the next begins still holds it then (its picture is laid down at its end item).
        let mut pool = Vec::new();
        let a = take(&mut pool, 1, 100, 100, (10, 20));
        let b = take(&mut pool, 1, 100, 100, (20, 30));
        assert_ne!(a, b);
        let c = take(&mut pool, 1, 100, 100, (21, 25));
        assert_eq!(c, a);
    }

    /// A blur's three targets are three (they are in use for the same items), a backdrop's at its own item is free for
    /// the layers beside it, and the root's (the whole frame) is never shared.
    #[test]
    fn targets_in_use_at_once_are_never_shared() {
        let mut pool = Vec::new();
        let steps: Vec<u32> = (0..3).map(|_| take(&mut pool, 1, 400, 300, (5, 9))).collect();
        assert!(steps[0] != steps[1] && steps[1] != steps[2] && steps[0] != steps[2]);
        let backdrop = take(&mut pool, 1, 400, 300, (12, 12));
        assert!(steps.contains(&backdrop));
        let root = take(&mut pool, 1, 400, 300, (0, usize::MAX));
        assert!(!steps.contains(&root));
        assert!(LayerTarget::pick(&pool, 1, 448, 320, (0, 0)).is_none_or(|k| pool[k].fbo != root));
        // A new frame: all of them free again, whatever they were used for.
        assert!(pool.iter().all(|t| t.free_for(2, (0, usize::MAX))));
        let again = take(&mut pool, 2, 400, 300, (0, usize::MAX));
        assert_eq!(pool.iter().find(|t| t.fbo == again).map(|t| t.busy.len()), Some(1));
    }

    /// The size rule is the one it was: the smallest that fits, never one four times as large (its clear costs its area).
    #[test]
    fn a_target_far_larger_than_a_layer_is_not_taken() {
        let pool = vec![target(1, 1920, 1536), target(2, 512, 512)];
        assert_eq!(LayerTarget::pick(&pool, 1, 448, 448, (0, 1)), Some(1));
        assert_eq!(LayerTarget::pick(&pool, 1, 64, 64, (0, 1)), None);
        assert_eq!(LayerTarget::pick(&pool, 1, 1920, 1536, (0, 1)), Some(0));
        assert_eq!(LayerTarget::pick(&pool, 1, 1984, 64, (0, 1)), None);
    }

    /// A run a matrix only moves keeps its clip's corners, taken back into the space its quads are written in (VS Code's
    /// editor under its rounded editor group: no mask layer, and the corners cut where they are on screen); a run a
    /// matrix turns has none (the list masks it).
    #[test]
    fn a_run_a_matrix_only_moves_keeps_its_clips_corners() {
        let card = Rect::new(10.0, 20.0, 200.0, 120.0);
        let mut list = DrawList::new();
        list.round_clips = true;
        list.push_rounded_clip(card, [12.0; 4], 1.0);
        list.rect(card, 0xFF, 0.0, None);
        list.push_matrix([1.0, 0.0, 0.0, 1.0, -4.5, 30.0]);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_matrix();
        list.push_matrix([0.8, 0.6, -0.6, 0.8, 0.0, 0.0]);
        list.rect(card, 0xFF, 0.0, None);
        list.pop_matrix();
        let runs: Vec<_> = list.items.iter().filter(|i| !i.kind.is_layer_mark()).map(|i| run_round(&list, i.clip, i.matrix)).collect();
        assert_eq!(runs[0], Some(ClipRound { rect: card, radii: [12.0; 4] }));
        // On screen at (10, 20): in the moved run's own space, 4.5 to the right and 30 up.
        assert_eq!(runs[1], Some(ClipRound { rect: Rect::new(14.5, -10.0, 200.0, 120.0), radii: [12.0; 4] }));
        assert_eq!(*runs.last().unwrap(), None, "a turned run: {runs:?}");
        // A clip without corners: nothing to cut.
        let mut plain = DrawList::new();
        plain.round_clips = true;
        plain.push_clip(card);
        plain.rect(card, 0xFF, 0.0, None);
        assert_eq!(run_round(&plain, plain.items[0].clip, plain.items[0].matrix), None);
        assert_eq!(run_round(&plain, -1, 0), None);
    }

    /// Where the vertices of what is drawn on a plane seen in depth go: divided by their w, where its map puts them.
    #[test]
    fn a_planes_vertices_keep_their_distance() {
        let surface = Surface { x: 40, y: 10, w: 800, h: 600, below: 0, pipeline: 0 };
        let scale = 2.0;
        // (x, y, 0, 1) of a vertex in physical pixels, through a block's projection.
        let seen = |block: &[f32; 40], x: f32, y: f32| -> [f32; 4] { std::array::from_fn(|k| x * scale * block[16 + k] + y * scale * block[20 + k] + block[28 + k]) };
        let plain = frame_block(&surface);
        let mut list = DrawList::new();
        let map = [[0.7, 0.1, 30.0], [0.05, 0.9, 12.0], [0.002, -0.001, 1.1]];
        list.push_plane(&map, 0, (100.0, 50.0));
        list.push_matrix([0.8, 0.6, -0.6, 0.8, 5.0, 7.0]);
        list.push_plane(&[[1.0, 0.0, 3.0], [0.0, 1.0, 4.0], [0.0, 0.0, 1.0]], 0, (0.0, 0.0));
        assert_eq!((list.tilts.len(), list.matrices.len()), (2, 3));
        for matrix in 1..=3 {
            let mut block = plain;
            through_matrix(&mut block, &list, matrix, scale);
            for (x, y) in [(0.0f32, 0.0f32), (200.0, 0.0), (0.0, 100.0), (130.0, 70.0)] {
                let (u, v) = (f64::from(x), f64::from(y));
                let (u, v) = if matrix == 2 { (0.8 * u - 0.6 * v + 5.0, 0.6 * u + 0.8 * v + 7.0) } else { (u, v) };
                let map = if matrix == 3 { [[1.0, 0.0, 3.0], [0.0, 1.0, 4.0], [0.0, 0.0, 1.0]] } else { map };
                let [px, py, pw] = map.map(|row| row[0] * u + row[1] * v + row[2]);
                let (at, expected) = (seen(&block, x, y), seen(&plain, (px / pw) as f32, (py / pw) as f32));
                assert!((at[3] - pw as f32).abs() < 1e-5 && at[2] >= 0.0 && at[2] <= at[3], "{at:?}");
                assert!((at[0] / at[3] - expected[0]).abs() < 1e-5 && (at[1] / at[3] - expected[1]).abs() < 1e-5, "{at:?} {expected:?}");
            }
        }
    }

    /// Turned, a rounded picture has its soft edges and its corners; a slice of a shadow, which lies edge to edge with others, has none.
    #[test]
    fn a_turned_picture_keeps_its_edges_and_a_shadows_slice_has_none() {
        let rect = Rect { x: 10.0, y: 20.0, w: 100.0, h: 60.0 };
        let item = Item { kind: ItemKind::Shape, rgba: !0, rect, uv: Rect::default(), radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture: 1, clip: -1, matrix: 1 };
        let picture = Shape { rx: [44.0; 4], ry: [44.0; 4], image: 7, image_rect: rect, image_uv: Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, ..Shape::default() };
        let slice = Shape { rx: [0.0; 4], ry: [0.0; 4], cut: [38.0, 48.0, 28.0, 28.0], ..picture };
        let quad = |shape: &Shape, matrix: u32| {
            let mut v = Vec::new();
            write_shape(&mut v, &Item { matrix, ..item }, shape, 1.0, None);
            // (Its corners, then the half sides its edges are measured from.)
            ([v[0], v[1], v[2], v[3]], [v[16], v[17]])
        };
        assert_eq!(quad(&picture, 1), ([8.5, 18.5, 111.5, 81.5], [50.0, 30.0]), "a margin for its edges");
        assert_eq!(quad(&picture, 0), ([10.0, 20.0, 110.0, 80.0], [50.0, 30.0]));
        assert_eq!(quad(&slice, 1), ([10.0, 20.0, 110.0, 80.0], [54.0, 34.0]), "no edge within the slice");
        assert_eq!(quad(&slice, 0), ([10.0, 20.0, 110.0, 80.0], [50.0, 30.0]));
    }

    #[test]
    fn a_frame_block_carries_the_runs_rounded_clip_in_physical_pixels() {
        // No clip: the 32 floats an engine without the rounded clip reads, then zeros (ui.frag: no clip).
        let surface = Surface { x: 40, y: 10, w: 800, h: 600, below: 0, pipeline: 0 };
        let plain = frame_block(&surface);
        assert!(plain[32..].iter().all(|&v| v == 0.0));
        // A card at (10, 20) of 200 by 120 logical pixels, at scale 2: its centre and half size, then its radii, in the
        // page's physical pixels — the surface's origin is not taken off (the projection does that).
        let round = ClipRound { rect: Rect::new(10.0, 20.0, 200.0, 120.0), radii: [12.0, 0.0, 6.0, 3.0] };
        let mut block = frame_block(&surface);
        cut(&mut block, &round, 2.0);
        assert_eq!(block[..32], plain[..32]);
        assert_eq!(block[32..], [220.0, 160.0, 200.0, 120.0, 24.0, 0.0, 12.0, 6.0]);
        // A clip without corners leaves the block as it was.
        let mut block = frame_block(&surface);
        cut(&mut block, &ClipRound { rect: round.rect, radii: [0.0; 4] }, 2.0);
        assert_eq!(block, plain);
        // What the engine is sent: the whole block.
        assert_eq!(FRAME_BYTES as usize, std::mem::size_of_val(&plain));
    }
}
