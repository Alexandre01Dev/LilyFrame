//! The draw list drawn with the engine's `ui` übershader, as FrogUI's UIRenderer draws it: 20 floats a vertex, four
//! vertices a quad with a fixed index buffer (two triangles, the same as six vertices: 320 B a quad instead of 480, in
//! memory and on the GPU), one buffer upload a frame, one draw per run of quads sharing a texture and a clip.

use lilyframe_host::draw::{DrawList, Item, ItemKind};

use crate::engine::{Engine, VertexAttribute, c};

const FLOATS_PER_VERTEX: usize = 20;
const VERTS_PER_QUAD: usize = 4;
const INDICES_PER_QUAD: usize = 6;
const GL_UNSIGNED_INT: u32 = 0x1405;
/// What the vertex buffer starts at (320 B a quad, as much again on the GPU); it doubles as a page needs.
const INITIAL_QUADS: usize = 1024;
const MAX_QUADS: usize = 65536;
const GL_TRIANGLES: i32 = 4;
const GL_FILL: i32 = 0x1B02;

pub struct Renderer {
    window: i32,
    shader: i32,
    pipeline: u32,
    frame_ubo: u32,
    vbo: u32,
    vao: u32,
    ibo: u32,
    capacity: usize,
    vertices: Vec<f32>,
    last_projection: (i32, i32),
}

impl Renderer {
    pub fn new(e: &Engine, window: i32) -> Result<Renderer, String> {
        unsafe {
            let vs = (e.engine_get_builtin_shader)(c("ui.vert").as_ptr());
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
            let mut r = Renderer {
                window,
                shader,
                pipeline,
                frame_ubo,
                vbo: 0,
                vao: 0,
                ibo: 0,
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
                (e.index_buffer_delete)(self.ibo, self.window);
            }
            let bytes = capacity * VERTS_PER_QUAD * FLOATS_PER_VERTEX * 4;
            self.vbo = (e.buffer_create_dynamic)(bytes as i32, self.window);
            let s = FLOATS_PER_VERTEX as i32;
            let attributes = [
                VertexAttribute { location: 0, component_count: 2, stride_floats: s, offset_floats: 0, divisor: 0 },
                VertexAttribute { location: 1, component_count: 2, stride_floats: s, offset_floats: 2, divisor: 0 },
                VertexAttribute { location: 2, component_count: 4, stride_floats: s, offset_floats: 4, divisor: 0 },
                VertexAttribute { location: 3, component_count: 4, stride_floats: s, offset_floats: 8, divisor: 0 },
                VertexAttribute { location: 4, component_count: 2, stride_floats: s, offset_floats: 12, divisor: 0 },
                VertexAttribute { location: 5, component_count: 4, stride_floats: s, offset_floats: 14, divisor: 0 },
                VertexAttribute { location: 6, component_count: 2, stride_floats: s, offset_floats: 18, divisor: 0 },
            ];
            self.vao = (e.vertex_layout_create)(self.vbo, attributes.as_ptr(), attributes.len() as i32, self.window);
            // Quad q's two triangles: (4q, 4q+1, 4q+2) and (4q, 4q+2, 4q+3), fixed for the buffer's capacity.
            let mut indices: Vec<u32> = Vec::with_capacity(capacity * INDICES_PER_QUAD);
            for q in 0..capacity as u32 {
                let v = 4 * q;
                indices.extend_from_slice(&[v, v + 1, v + 2, v, v + 2, v + 3]);
            }
            self.ibo = (e.index_buffer_create)(indices.as_mut_ptr(), indices.len() as i32, self.window);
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
        self.vertices.reserve(quads * VERTS_PER_QUAD * FLOATS_PER_VERTEX);
        // Runs of quads that share a texture and a clip.
        let mut batches: Vec<(usize, usize, u32, i32)> = Vec::new();
        let (mut texture, mut clip, mut start, mut count) = (0u32, i32::MIN, 0usize, 0usize);
        for item in &list.items[..quads] {
            let needs_texture = item.texture != 0;
            let texture_break = needs_texture && texture != 0 && item.texture != texture;
            let clip_break = item.clip != clip && clip != i32::MIN;
            if (texture_break || clip_break || clip == i32::MIN) && count > 0 {
                batches.push((start, count, texture, clip));
                start += count;
                count = 0;
            }
            if clip == i32::MIN || clip_break {
                clip = item.clip;
            }
            if needs_texture {
                texture = item.texture;
            }
            write_quad(&mut self.vertices, item, scale);
            count += 1;
        }
        if count > 0 {
            batches.push((start, count, texture, clip));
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
            for &(first, n, tex, clip) in &batches {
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
                // A run of quads: their indices from quad `first` on (byte offset into the index buffer).
                (e.draw_elements_rt)(GL_TRIANGLES, (n * INDICES_PER_QUAD) as i32, GL_UNSIGNED_INT, first * INDICES_PER_QUAD * 4);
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
    let (u0, v0, u1, v1) = if sdf {
        (-half_w, -half_h, half_w, half_h)
    } else {
        (item.uv.x, item.uv.y, item.uv.x + item.uv.w, item.uv.y + item.uv.h)
    };
    let c = [
        (item.rgba >> 24) as f32 / 255.0,
        ((item.rgba >> 16) & 0xFF) as f32 / 255.0,
        ((item.rgba >> 8) & 0xFF) as f32 / 255.0,
        (item.rgba & 0xFF) as f32 / 255.0,
    ];
    // The halo's offset from the centre (no halo: zero colour, zero radius).
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let mut vertex = |x: f32, y: f32, u: f32, w: f32| {
        v.extend_from_slice(&[
            x, y, u, w, c[0], c[1], c[2], c[3], half_w, half_h, radius, mode, thickness, misc_y, 0.0, 0.0, 0.0, 0.0, -cx, -cy,
        ]);
    };
    vertex(x0, y0, u0, v0);
    vertex(x1, y0, u1, v0);
    vertex(x1, y1, u1, v1);
    vertex(x0, y1, u0, v1);
}
