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
    pub reserved: u32,
}

/// The draw list of one frame.
#[derive(Debug, Default, Clone)]
pub struct DrawList {
    pub items: Vec<Item>,
    pub clips: Vec<Rect>,
    stack: Vec<i32>,
    current: i32,
}

impl DrawList {
    pub fn new() -> Self {
        Self { items: Vec::new(), clips: Vec::new(), stack: Vec::new(), current: -1 }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.clips.clear();
        self.stack.clear();
        self.current = -1;
    }

    /// Clips what follows to `rect`, within the clip already in force.
    pub fn push_clip(&mut self, rect: Rect) {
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
            reserved: 0,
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
