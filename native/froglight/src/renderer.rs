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

use lilyframe_host::draw::{ColorMatrix, DrawList, Item, ItemKind, Rect};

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
/// A turned image is nine quads (`write_feathered`).
const FEATHER_QUADS: usize = 9;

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

#[derive(Debug, Clone, Copy)]
struct Layer {
    begin: usize,
    end: Option<usize>,
    alpha: f32,
    /// Its colour matrix (`DrawList::push_layer_filtered`): folded into its items' colours, or its target composed
    /// through it (UI shader mode 7).
    filter: Option<ColorMatrix>,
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

struct LayerTarget {
    fbo: u32,
    color: u32,
    depth: u32,
    w: i32,
    h: i32,
    frame: u64,
}

/// A run of quads, or a layer's target pushed or popped, or a layer's picture laid over what is under it.
#[derive(Debug, Clone, Copy)]
enum Batch {
    Draw { first: usize, count: usize, texture: u32, clip: i32, matrix: u32 },
    Push(usize),
    Pop,
    Composite { first: usize, texture: u32 },
}

/// A surface runs are drawn on: the window's, or a layer's target, its origin on the window in physical pixels.
#[derive(Debug, Clone, Copy)]
struct Surface {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pipeline: u32,
}

pub struct Renderer {
    window: i32,
    shader: i32,
    pipeline: u32,
    layer_pipeline: u32,
    composite_pipeline: u32,
    frame_ubo: u32,
    /// The quads' instances (dynamic, grows).
    vbo: u32,
    vao: u32,
    /// The four corners, as (right, bottom), and one quad's six indices: fixed.
    corners: u32,
    ibo: u32,
    capacity: usize,
    vertices: Vec<f32>,
    last_projection: (i32, i32),
    /// Layers' targets kept from frame to frame (a few), and whether the engine has none.
    targets: Vec<LayerTarget>,
    without_targets: bool,
    /// Whether the engine's UI shader composes a layer's target through a colour matrix (mode 7: Engine.dll exports
    /// engine_ui_shader_modes); FROG_UI_FILTER_COMPOSITE=0 folds anyway.
    filtered_composite: bool,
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
            (e.use_shader)(shader, window);
            (e.shader_set_int)(shader, c("uTexture").as_ptr(), 0, window);
            (e.shader_bind_uniform_block)(shader, c("Frame").as_ptr(), 0, window);
            (e.shader_bind_uniform_block)(shader, c("Draw").as_ptr(), 1, window);
            let frame_ubo = (e.create_uniform_buffer)(128, 0, window);
            // The Draw block (model, tint, background) the engine's shaders share; the ui shader reads none of it.
            (e.create_uniform_buffer)(96, 1, window);
            // The corners as (right, bottom), and one quad's two triangles: (TL, TR, BR) and (TL, BR, BL).
            let mut corners = [0f32, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
            let corners = (e.buffer_create)(corners.as_mut_ptr(), corners.len() as i32, window);
            let mut indices = [0u32, 1, 2, 0, 2, 3];
            let ibo = (e.index_buffer_create)(indices.as_mut_ptr(), indices.len() as i32, window);
            let without_targets = e.optional.engine_create_render_target_ex.is_none()
                || e.optional.render_target_push_rt.is_none()
                || e.optional.render_target_pop_rt.is_none();
            let mut r = Renderer {
                window,
                shader,
                pipeline,
                layer_pipeline,
                composite_pipeline,
                frame_ubo,
                vbo: 0,
                vao: 0,
                corners,
                ibo,
                capacity: 0,
                vertices: Vec::new(),
                last_projection: (-1, -1),
                targets: Vec::new(),
                without_targets,
                filtered_composite: e.optional.engine_ui_shader_modes.is_some()
                    && std::env::var("FROG_UI_FILTER_COMPOSITE").as_deref() != Ok("0"),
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

    /// Gives the CPU copy of the vertices back (at rest; the next frame writes them again).
    pub fn release(&mut self) {
        self.vertices = Vec::new();
    }

    /// The layers of the list: paired, bounded on the surface, each given how it is drawn; and each item's layer (at a
    /// mark: its index, -1 for an unpaired one).
    fn plan_layers(&mut self, e: &Engine, list: &DrawList, count: usize, scale: f32, fb_w: i32, fb_h: i32) -> (Vec<Layer>, Vec<i32>) {
        let items = &list.items[..count];
        let mut layers: Vec<Layer> = Vec::new();
        let mut layer_at = vec![-1i32; count];
        let mut bounds = vec![Rect::default(); count];
        let mut open: Vec<usize> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            match item.kind {
                ItemKind::LayerBegin => {
                    let filter = (item.texture as usize).checked_sub(1).and_then(|f| list.filters.get(f)).copied();
                    layers.push(Layer {
                        begin: i,
                        end: None,
                        alpha: item.thickness,
                        filter,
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
                ItemKind::LayerEnd => {
                    if let Some(index) = open.pop() {
                        layers[index].end = Some(i);
                        layer_at[i] = index as i32;
                    }
                }
                _ => bounds[i] = on_surface(list, item, scale),
            }
        }
        // Inner layers first (a layer's own mode is decided once those inside it are).
        for l in (0..layers.len()).rev() {
            let Some(end) = layers[l].end else { continue }; // never closed: its marks fold
            if layers[l].alpha <= 1.0 / 510.0 {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            let (mut nested, mut drawn, mut textured) = (false, 0usize, false);
            for i in layers[l].begin + 1..end {
                // An image's pixels cannot take a colour matrix through their tint.
                if items[i].kind == ItemKind::Image {
                    textured = true;
                }
                match items[i].kind {
                    ItemKind::LayerBegin => {
                        let inner = layer_at[i];
                        if inner >= 0 && layers[inner as usize].mode == LayerMode::Target {
                            nested = true;
                        }
                    }
                    ItemKind::LayerEnd => {}
                    _ => {
                        let r = bounds[i];
                        if r.w <= 0.0 || r.h <= 0.0 {
                            continue;
                        }
                        (x0, y0, x1, y1) = (x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom()));
                        drawn += 1;
                    }
                }
            }
            if drawn == 0 {
                layers[l].mode = LayerMode::Skip;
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
            if !filtered_pixels && layers[l].alpha >= 0.999 {
                layers[l].mode = LayerMode::Fold;
                continue;
            }
            // Whether two of its items overlap (glyphs of one text among themselves do not count: their ink seldom
            // does): if none does, its alpha on each item paints the same picture.
            let mut overlap = filtered_pixels || nested || drawn > 256;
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
            let (bx, by) = ((x0.floor() as i32).max(0), (y0.floor() as i32).max(0));
            let (bw, bh) = ((x1.ceil() as i32).min(fb_w) - bx, (y1.ceil() as i32).min(fb_h) - by);
            if bw <= 0 || bh <= 0 {
                layers[l].mode = LayerMode::Skip;
                continue;
            }
            let Some((fbo, color, tw, th)) = self.acquire_target(e, bw, bh) else {
                layers[l].mode = LayerMode::Fold;
                continue;
            };
            let layer = &mut layers[l];
            (layer.mode, layer.x, layer.y, layer.w, layer.h) = (LayerMode::Target, bx, by, bw, bh);
            (layer.target_w, layer.target_h, layer.fbo, layer.color) = (tw, th, fbo, color);
        }
        if trace_layers() {
            for (l, layer) in layers.iter().enumerate() {
                println!(
                    "[FrogLight] layer {l}: items {}..{:?} of {count}, alpha {:.3}{}, {:?} at {},{} {}x{}",
                    layer.begin,
                    layer.end,
                    layer.alpha,
                    if layer.filter.is_some() { ", filtered" } else { "" },
                    layer.mode,
                    layer.x,
                    layer.y,
                    layer.w,
                    layer.h
                );
            }
        }
        (layers, layer_at)
    }

    /// A target of at least this size not used yet this frame (sizes rounded up to 64 pixels, a few kept); None without
    /// render targets (the layer's alpha is folded instead).
    fn acquire_target(&mut self, e: &Engine, w: i32, h: i32) -> Option<(u32, u32, i32, i32)> {
        if self.without_targets {
            return None;
        }
        let frame = self.frame;
        if let Some(t) = self
            .targets
            .iter_mut()
            .filter(|t| t.frame != frame && t.w >= w && t.h >= h)
            .min_by_key(|t| t.w as i64 * t.h as i64)
        {
            t.frame = frame;
            return Some((t.fbo, t.color, t.w, t.h));
        }
        // Room for a new one: the unused ones beyond a few let go.
        if self.targets.len() >= 6 {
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
        let (tw, th) = ((w + 63) / 64 * 64, (h + 63) / 64 * 64);
        let create = e.optional.engine_create_render_target_ex?;
        let (mut fbo, mut color, mut depth) = (0u32, 0u32, 0u32);
        if unsafe { create(tw, th, 1, 0, 1, &mut fbo, &mut color, &mut depth) } != 0 || fbo == 0 {
            self.without_targets = true;
            return None;
        }
        self.targets.push(LayerTarget { fbo, color, depth, w: tw, h: th, frame });
        Some((fbo, color, tw, th))
    }

    /// Draws a frame's list on the bound framebuffer (`fb_w`×`fb_h` physical pixels, `scale` physical per logical).
    pub fn draw(&mut self, e: &Engine, list: &DrawList, fb_w: i32, fb_h: i32, scale: f32, clear: u32) {
        unsafe {
            let ch = |shift: u32| ((clear >> shift) & 0xFF) as f32 / 255.0;
            (e.set_clear_color_rt)(ch(24), ch(16), ch(8), ch(0));
            (e.clear_rt)();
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
        let (layers, layer_at) = if list.has_layers { self.plan_layers(e, list, count, scale, fb_w, fb_h) } else { (Vec::new(), Vec::new()) };
        // The instances: a turned image is nine quads, a layer drawn into a target one (its composite), its marks none.
        let mut instances = count;
        if !layers.is_empty() || !list.matrices.is_empty() {
            instances = items
                .iter()
                .enumerate()
                .map(|(i, item)| match item.kind {
                    ItemKind::LayerBegin => 0,
                    ItemKind::LayerEnd => usize::from(layer_at[i] >= 0 && layers[layer_at[i] as usize].mode == LayerMode::Target),
                    _ if feathers(item) => FEATHER_QUADS,
                    _ => 1,
                })
                .sum();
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
        for (i, item) in items.iter().enumerate() {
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
                    if layer.mode == LayerMode::Fold {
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
                    continue;
                }
                if skipped > 0 {
                    skipped -= 1;
                    continue;
                }
                if layer.mode == LayerMode::Fold {
                    (fold, fold_filter) = folds.pop().unwrap_or((1.0, None));
                    continue;
                }
                if run > 0 {
                    batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
                }
                batches.push(Batch::Pop);
                // Its picture laid over what is under it, premultiplied, at its alpha.
                write_composite(&mut self.vertices, &layer);
                batches.push(Batch::Composite { first: cursor, texture: layer.color });
                cursor += 1;
                (start, run, clip, texture) = (cursor, 0, i32::MIN, 0);
                continue;
            }
            if skipped > 0 {
                continue;
            }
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
            let needs_texture = item.texture != 0;
            let texture_break = needs_texture && texture != 0 && item.texture != texture;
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
                texture = item.texture;
            }
            matrix = item.matrix;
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
            write_quad(&mut self.vertices, item, scale);
            cursor += 1;
            run += 1;
        }
        if run > 0 {
            batches.push(Batch::Draw { first: start, count: run, texture, clip, matrix });
        }
        if batches.is_empty() {
            return;
        }
        unsafe {
            (e.bind_pipeline_rt)(self.pipeline);
            (e.use_shader_rt)(self.shader);
            if self.last_projection != (fb_w, fb_h) {
                self.last_projection = (fb_w, fb_h);
            }
            let mut surface = Surface { x: 0, y: 0, w: fb_w, h: fb_h, pipeline: self.pipeline };
            let mut surfaces: Vec<Surface> = Vec::new();
            let block = frame_block(&surface);
            (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), 128);
            (e.buffer_update_rt)(self.vbo, 0, (self.vertices.len() * 4) as i32, self.vertices.as_ptr());
            (e.vertex_layout_bind_rt)(self.vao);
            let (mut bound, mut active, mut active_matrix) = (0u32, i32::MIN, 0u32);
            for batch in &batches {
                match *batch {
                    Batch::Push(index) => {
                        // Into the layer's target, cleared to nothing: its items drawn there with their colour as usual
                        // and their alpha accumulated as coverage (blend mode 12), so that the picture is premultiplied.
                        let layer = &layers[index];
                        surfaces.push(surface);
                        surface = Surface { x: layer.x, y: layer.y, w: layer.target_w, h: layer.target_h, pipeline: self.layer_pipeline };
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
                    }
                    Batch::Composite { first, texture } => {
                        // The layer's picture over what is under it: premultiplied (blend mode 4), at the layer's alpha.
                        (e.engine_scissor_enable_rt)(false);
                        self.rebind(e, self.composite_pipeline);
                        let block = frame_block(&surface);
                        (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), 128);
                        (e.texture_bind_rt)(texture, 0);
                        (e.draw_elements_instanced_base_rt)(GL_TRIANGLES, INDICES_PER_QUAD as i32, GL_UNSIGNED_INT, 0, 1, first as u32);
                        self.rebind(e, surface.pipeline);
                        (active_matrix, active, bound) = (u32::MAX, i32::MIN, 0);
                    }
                    Batch::Draw { first, count: n, texture: tex, clip, matrix } => {
                        // A run drawn through a matrix (DrawList::push_matrix): the shader places its corners through the
                        // projection, so the projection carries the matrix (in physical pixels, scale⁻¹ · m · scale), and
                        // the quads keep their own space (their shape, texture and antialiasing turn with them).
                        if matrix != active_matrix {
                            active_matrix = matrix;
                            let mut frame = frame_block(&surface);
                            if matrix > 0
                                && let Some(m) = list.matrices.get(matrix as usize - 1)
                            {
                                let projection: [f32; 16] = frame[16..32].try_into().unwrap_or([0.0; 16]);
                                let (s, k) = (scale, 1.0 / scale);
                                let m = lilyframe_host::draw::multiply(
                                    &lilyframe_host::draw::multiply(&[k, 0.0, 0.0, k, 0.0, 0.0], m),
                                    &[s, 0.0, 0.0, s, 0.0, 0.0],
                                );
                                let mat = [m[0], m[1], 0.0, 0.0, m[2], m[3], 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, m[4], m[5], 0.0, 1.0];
                                frame[16..32].copy_from_slice(&mul4(&mat, &projection));
                            }
                            (e.update_uniform_buffer_rt)(self.frame_ubo, frame.as_ptr().cast(), 128);
                        }
                        if clip != active {
                            active = clip;
                            if clip >= 0 {
                                // Logical → physical, top-left → GL bottom-left, in the surface drawn on (a layer's target
                                // from its origin).
                                let r = list.clips[clip as usize];
                                let px = (r.x * scale).floor() as i32 - surface.x;
                                let pw = (r.w * scale).ceil() as i32;
                                let ph = (r.h * scale).ceil() as i32;
                                let py = surface.h - ((r.y * scale).floor() as i32 - surface.y + ph);
                                (e.engine_set_scissor_rt)(px, py, pw.max(0), ph.max(0));
                                (e.engine_scissor_enable_rt)(true);
                            } else {
                                (e.engine_scissor_enable_rt)(false);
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
    }

    fn rebind(&self, e: &Engine, pipeline: u32) {
        unsafe {
            (e.bind_pipeline_rt)(pipeline);
            (e.use_shader_rt)(self.shader);
            (e.vertex_layout_bind_rt)(self.vao);
        }
    }
}

/// The Frame block: an identity view, then an orthographic projection of the surface with its origin at the top left
/// (System.Numerics' layout: CreateOrthographicOffCenter(x, x + w, y + h, y, -1, 1)).
fn frame_block(s: &Surface) -> [f32; 32] {
    let (x, y, w, h) = (s.x as f32, s.y as f32, s.w as f32, s.h as f32);
    let mut block = [0f32; 32];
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

/// Where an item lands on the surface (physical pixels): through its matrix, within its clip, with two pixels of margin
/// for its antialiasing (a turned quad's grown edges, a glyph's).
fn on_surface(list: &DrawList, item: &Item, scale: f32) -> Rect {
    let mut r = item.rect;
    if item.matrix > 0
        && let Some(m) = list.matrices.get(item.matrix as usize - 1)
    {
        let p = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let c = [p(r.x, r.y), p(r.right(), r.y), p(r.right(), r.bottom()), p(r.x, r.bottom())];
        let x0 = c.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
        let y0 = c.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
        let x1 = c.iter().map(|c| c.0).fold(f32::NEG_INFINITY, f32::max);
        let y1 = c.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);
        r = Rect::new(x0, y0, x1 - x0, y1 - y0);
    }
    if item.clip >= 0
        && let Some(clip) = list.clips.get(item.clip as usize)
    {
        r = r.intersect(clip);
    }
    if r.w <= 0.0 || r.h <= 0.0 {
        return Rect::default();
    }
    Rect::new(r.x * scale - 2.0, r.y * scale - 2.0, r.w * scale + 4.0, r.h * scale + 4.0)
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

/// A layer's picture as one textured quad at its bounds: its target's top-left part (the target is written bottom-up, so
/// V goes down from 1), its colour the alpha on all four channels (premultiplied), in shader mode 6; a filtered one's in
/// mode 7.
fn write_composite(v: &mut Vec<f32>, layer: &Layer) {
    if let Some(m) = layer.filter {
        let m = m.0;
        let (x0, y0, x1, y1) = (layer.x as f32, layer.y as f32, (layer.x + layer.w) as f32, (layer.y + layer.h) as f32);
        let (u1, v1) = (layer.w as f32 / layer.target_w as f32, 1.0 - layer.h as f32 / layer.target_h as f32);
        v.extend_from_slice(&[x0, y0, x1, y1, 0.0, 1.0, u1, v1]);
        v.extend_from_slice(&[m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7]]);
        v.extend_from_slice(&[m[8], m[9], m[10], FILTERED_COMPOSITE_MODE, m[11], layer.alpha.clamp(0.0, 1.0), 0.0, 0.0]);
        v.extend_from_slice(&[0.0; 8]);
        return;
    }
    let a = (layer.alpha * 255.0).round_ties_even().clamp(0.0, 255.0) as u32;
    let (lo, hi) = packed(a << 24 | a << 16 | a << 8 | a);
    let (x0, y0, x1, y1) = (layer.x as f32, layer.y as f32, (layer.x + layer.w) as f32, (layer.y + layer.h) as f32);
    let (u1, v1) = (layer.w as f32 / layer.target_w as f32, 1.0 - layer.h as f32 / layer.target_h as f32);
    v.extend_from_slice(&[
        x0,
        y0,
        x1,
        y1,
        0.0,
        1.0,
        u1,
        v1,
        lo,
        hi,
        lo,
        hi,
        lo,
        hi,
        lo,
        hi,
        (x1 - x0) * 0.5,
        (y1 - y0) * 0.5,
        0.0,
        COMPOSITE_MODE,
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

/// A turned image as a 3 by 3 grid: its inside as it is, and a ring `half` physical pixels (before the matrix) each side
/// of its edges whose alpha goes from its own to none outwards, sampling its edge texels (its UVs clamped to its own).
fn write_feathered(v: &mut Vec<f32>, item: &Item, scale: f32, half: f32) {
    let (x0, y0) = (item.rect.x * scale, item.rect.y * scale);
    let (x1, y1) = ((item.rect.x + item.rect.w) * scale, (item.rect.y + item.rect.h) * scale);
    let (w, h) = (x1 - x0, y1 - y0);
    let (hx, hy) = (half.min(w / 4.0), half.min(h / 4.0));
    let xs = [x0 - hx, x0 + hx, x1 - hx, x1 + hx];
    let ys = [y0 - hy, y0 + hy, y1 - hy, y1 + hy];
    let (ua, va, ub, vb) = (item.uv.x, item.uv.y, item.uv.x + item.uv.w, item.uv.y + item.uv.h);
    let fx = |a: usize| if w > 0.0 { ((xs[a] - x0) / w).clamp(0.0, 1.0) } else { 0.0 };
    let fy = |b: usize| if h > 0.0 { ((ys[b] - y0) / h).clamp(0.0, 1.0) } else { 0.0 };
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

fn write_quad(v: &mut Vec<f32>, item: &Item, scale: f32) {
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
        ItemKind::LayerBegin | ItemKind::LayerEnd => 0.0,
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
    v.extend_from_slice(&[
        x0, y0, x1, y1, u0, v0, u1, v1, lo, hi, lo, hi, lo, hi, lo, hi, half_w, half_h, radius, mode, thickness, misc_y,
        -cx, -cy, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ]);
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
