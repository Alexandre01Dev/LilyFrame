//! The draw list drawn with the engine's `ui` übershader, as FrogUI's UIRenderer draws it: one INSTANCE of
//! `ui_instanced.vert` a quad (32 floats, 128 B, where four vertices of 20 floats were 320 B, in memory and on the
//! GPU) over four fixed corners and six fixed indices, one buffer upload a frame, then one draw per run of quads sharing
//! a texture and a clip, from the run's first instance. The shader gives `ui.frag` at each corner the floats the
//! vertices carried there, so the pixels are the same.

use lilyframe_host::draw::{DrawList, Item, ItemKind};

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

pub struct Renderer {
    window: i32,
    shader: i32,
    pipeline: u32,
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
            let pipeline = (e.create_pipeline)(0, false, 0, GL_FILL, window);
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
            let mut r = Renderer {
                window,
                shader,
                pipeline,
                frame_ubo,
                vbo: 0,
                vao: 0,
                corners,
                ibo,
                capacity: 0,
                vertices: Vec::new(),
                last_projection: (-1, -1),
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
        while capacity < quads && capacity < MAX_QUADS {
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

    /// Draws a frame's list on the bound framebuffer (`fb_w`×`fb_h` physical pixels, `scale` physical per logical).
    /// Gives the CPU copy of the vertices back (at rest; the next frame writes them again).
    pub fn release(&mut self) {
        self.vertices = Vec::new();
    }

    pub fn draw(&mut self, e: &Engine, list: &DrawList, fb_w: i32, fb_h: i32, scale: f32, clear: u32) {
        unsafe {
            let ch = |shift: u32| ((clear >> shift) & 0xFF) as f32 / 255.0;
            (e.set_clear_color_rt)(ch(24), ch(16), ch(8), ch(0));
            (e.clear_rt)();
        }
        let quads = list.items.len().min(MAX_QUADS);
        if list.items.len() > MAX_QUADS {
            eprintln!("froglight: {} quads asked, {MAX_QUADS} drawn", list.items.len());
        }
        if quads == 0 {
            return;
        }
        self.ensure(e, quads);
        self.vertices.clear();
        self.vertices.reserve(quads * FLOATS_PER_QUAD);
        // Runs of quads that share a texture, a clip and a matrix.
        let mut batches: Vec<(usize, usize, u32, i32, u32)> = Vec::new();
        let (mut texture, mut clip, mut start, mut count, mut matrix) = (0u32, i32::MIN, 0usize, 0usize, 0u32);
        for item in &list.items[..quads] {
            let needs_texture = item.texture != 0;
            let texture_break = needs_texture && texture != 0 && item.texture != texture;
            let clip_break = item.clip != clip && clip != i32::MIN;
            // Drawn through another matrix: another projection, another run.
            let matrix_break = item.matrix != matrix;
            if (texture_break || clip_break || matrix_break || clip == i32::MIN) && count > 0 {
                batches.push((start, count, texture, clip, matrix));
                start += count;
                count = 0;
            }
            if clip == i32::MIN || clip_break {
                clip = item.clip;
            }
            if needs_texture {
                texture = item.texture;
            }
            matrix = item.matrix;
            write_quad(&mut self.vertices, item, scale);
            count += 1;
        }
        if count > 0 {
            batches.push((start, count, texture, clip, matrix));
        }
        unsafe {
            (e.bind_pipeline_rt)(self.pipeline);
            (e.use_shader_rt)(self.shader);
            // Identity view; an orthographic projection with the origin at the top left (System.Numerics' layout).
            let (w, h) = (fb_w as f32, fb_h as f32);
            let mut block = [0f32; 32];
            block[0] = 1.0;
            block[5] = 1.0;
            block[10] = 1.0;
            block[15] = 1.0;
            let p = &mut block[16..];
            p[0] = 2.0 / w;
            p[5] = -2.0 / h;
            p[10] = -0.5;
            p[12] = -1.0;
            p[13] = 1.0;
            p[14] = 0.5;
            p[15] = 1.0;
            if self.last_projection != (fb_w, fb_h) {
                self.last_projection = (fb_w, fb_h);
            }
            (e.update_uniform_buffer_rt)(self.frame_ubo, block.as_ptr().cast(), 128);
            (e.buffer_update_rt)(self.vbo, 0, (self.vertices.len() * 4) as i32, self.vertices.as_ptr());
            (e.vertex_layout_bind_rt)(self.vao);
            let mut bound = 0u32;
            let mut active = i32::MIN;
            let mut active_matrix = 0u32;
            let projection: [f32; 16] = block[16..32].try_into().unwrap_or([0.0; 16]);
            for &(first, n, tex, clip, matrix) in &batches {
                // A run drawn through a matrix (DrawList::push_matrix): the shader places its corners through the
                // projection, so the projection carries the matrix (in physical pixels, scale⁻¹ · m · scale), and the quads
                // keep their own space (their shape, texture and antialiasing turn with them).
                if matrix != active_matrix {
                    active_matrix = matrix;
                    let mut frame = block;
                    if matrix > 0
                        && let Some(m) = list.matrices.get(matrix as usize - 1)
                    {
                        let (s, k) = (scale, 1.0 / scale);
                        let m = lilyframe_host::draw::multiply(&lilyframe_host::draw::multiply(&[k, 0.0, 0.0, k, 0.0, 0.0], m), &[s, 0.0, 0.0, s, 0.0, 0.0]);
                        let mat = [m[0], m[1], 0.0, 0.0, m[2], m[3], 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, m[4], m[5], 0.0, 1.0];
                        frame[16..32].copy_from_slice(&mul4(&mat, &projection));
                    }
                    (e.update_uniform_buffer_rt)(self.frame_ubo, frame.as_ptr().cast(), 128);
                }
                if clip != active {
                    active = clip;
                    if clip >= 0 {
                        let r = list.clips[clip as usize];
                        let px = (r.x * scale).floor() as i32;
                        let pw = (r.w * scale).ceil() as i32;
                        let ph = (r.h * scale).ceil() as i32;
                        let py = fb_h - ((r.y * scale).floor() as i32 + ph);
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
            (e.engine_scissor_enable_rt)(false);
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
    // The colour (RGBA, R in the high byte) as two exact integers, R | G << 8 and B | A << 8: the shader looks each
    // channel's c / 255 up in a table of the floats this division gives, rather than dividing.
    let (r, g, b, a) = (item.rgba >> 24, (item.rgba >> 16) & 0xFF, (item.rgba >> 8) & 0xFF, item.rgba & 0xFF);
    let (lo, hi) = ((r | g << 8) as f32, (b | a << 8) as f32);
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
