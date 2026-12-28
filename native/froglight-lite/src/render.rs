//! A precompiled LFB picture. The UI core still lays out the tree on every resize.
//! Nothing in the application section is loaded or executed.
use crate::glyphs::{Faces, MaskKind};
use crate::paint::{Painter, Texture, Textures};
use crate::picture;
use lilyframe_host::bundle::Bundle;
use lilyframe_host::core;
use lilyframe_host::document::{Document, FontFiles, platform_size};
use lilyframe_host::draw::{DrawList, Rect, round_half_up_on};
use lilyframe_host::page::{Control, Page};
use std::collections::HashMap;

fn default_font() -> String {
    #[cfg(windows)]
    return "C:/Windows/Fonts/times.ttf".to_owned();
    #[cfg(not(windows))]
    {
        let paths = [
            #[cfg(target_os = "macos")]
            "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
            #[cfg(target_os = "macos")]
            "/System/Library/Fonts/Times.ttc",
            #[cfg(target_os = "macos")]
            "/System/Library/Fonts/Helvetica.ttc",
            "/usr/share/fonts/truetype/liberation2/LiberationSerif-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
            "/usr/share/fonts/dejavu/DejaVuSerif.ttf",
            "/usr/share/fonts/TTF/DejaVuSerif.ttf",
        ];
        paths
            .into_iter()
            .find(|f| std::path::Path::new(f).is_file())
            .unwrap_or_default()
            .to_owned()
    }
}

pub struct Scene {
    page: Page,
    doc: Document,
    faces: Faces,
    list: DrawList,
    painter: Painter,
    textures: Textures,
    images: HashMap<String, u32>,
    scroll: f32,
    limit: f32,
    scale: f32,
    hover: Option<usize>,
    down: Option<usize>,
    pressed: bool,
    clicks: HashMap<usize, u32>,
}

impl Scene {
    pub fn new(bytes: &[u8]) -> Result<Self, String> {
        let b = Bundle::parse(bytes)?;
        let page = Page::from_bundle(&b)?;
        // Keep the full host's restriction on font paths, including drive types and face indices.
        let mut files = b
            .faces
            .into_iter()
            .filter(|(_, file)| lilyframe_host::files::local_font_file(file))
            .collect::<HashMap<_, _>>();
        #[cfg(not(windows))]
        files.retain(|_, file| {
            let path = file
                .rsplit_once('#')
                .filter(|(_, i)| i.parse::<u32>().is_ok())
                .map_or(file.as_str(), |(p, _)| p);
            std::path::Path::new(path).is_file()
        });
        let default = files.remove("").unwrap_or_else(default_font);
        let doc = Document::new(FontFiles::new(default, files), page.nodes.len()).map_err(|e| e.0)?;
        let mut textures = Textures::default();
        let mut images = HashMap::new();
        let mut room = 1u64 << 26;
        for (key, image) in b.images {
            let (w, h) = (image.width, image.height);
            let pixels = u64::from(w) * u64::from(h);
            if pixels > room || w > picture::MAX_SIDE || h > picture::MAX_SIDE {
                return Err("embedded images exceed the pixel budget".into());
            }
            let size = pixels as usize * 4;
            let px = lilyframe_compiler::zlib::zlib(&image.packed, size)
                .ok().filter(|v| v.len() == size).ok_or("invalid embedded image")?;
            images.insert(key, textures.add(Texture::Rgba { w, h, px }));
            room -= pixels;
        }
        Ok(Self {
            page,
            doc,
            faces: Faces::new(),
            list: DrawList::new(),
            painter: Painter::new(),
            textures,
            images,
            scroll: 0.0,
            limit: 0.0,
            scale: 1.0,
            hover: None,
            down: None,
            pressed: false,
            clicks: HashMap::new(),
        })
    }

    /// The window supplies device pixels. All input and layout coordinates are CSS pixels.
    pub fn render(&mut self, w: u32, h: u32, scale: f32) -> Result<&[u8], String> {
        if w == 0
            || h == 0
            || w > picture::MAX_SIDE
            || h > picture::MAX_SIDE
            || u64::from(w) * u64::from(h) > picture::MAX_PIXELS
            || !(0.125..=16.0).contains(&scale)
        {
            return Err("invalid window dimensions or DPI".into());
        }
        lilyframe_host::set_screen_scale(scale as f64);
        if scale != self.scale && !self.doc.ids.is_empty() {
            self.doc.start_afresh().map_err(|e| e.0)?;
        }
        self.scale = scale;
        let (width, height) = (w as f32 / scale, h as f32 / scale);
        self.doc.set_paint_scale(scale as f64);
        self.doc.layout(&self.page, width as f64, height as f64).map_err(|e| e.0)?;
        self.doc.refresh_paint().map_err(|e| e.0)?;
        let mut bottom = height;
        let mut depth = 0usize;
        for c in &self.doc.paint {
            match c.kind {
                core::PAINT_PUSH_CLIP => depth += 1,
                core::PAINT_POP_CLIP => depth = depth.saturating_sub(1),
                _ if depth == 0 => bottom = bottom.max(c.rect.y + c.rect.height),
                _ => {}
            }
        }
        self.limit = bottom - height;
        self.scroll = self.scroll.min(self.limit);
        let list = &mut self.list;
        list.clear();
        list.round_shapes = true;
        list.cut_shapes = true;
        list.round_clips = true;
        list.pixel_scale = scale;
        if self.scroll != 0.0 {
            list.push_matrix([1.0, 0.0, 0.0, 1.0, 0.0, -self.scroll]);
        }
        let mut clips = Vec::new();
        let mut glyphs = Vec::new();
        let (focused, visible) = self.doc.focused();
        for c in &self.doc.paint {
            let r = Rect::new(c.rect.x, c.rect.y, c.rect.width, c.rect.height);
            let owner = self.doc.node_of(c.node);
            let node = owner.map(|n| &self.page.nodes[n]);
            let (rx, ry) = if let Some(n) = node.filter(|n| n.radii_have_percent()) {
                let (x, y) = n.radii_xy(r.w as f64, r.h as f64);
                (x.map(|v| v as f32), y.map(|v| v as f32))
            } else {
                (c.radii, if c.radii_y == [0.; 4] { c.radii } else { c.radii_y })
            };
            match c.kind {
                core::PAINT_FILL => {
                    let mut fill = self.doc.fill_rgba(c);
                    if let Some(n) = node {
                        if owner == self.hover {
                            let color = if self.down == owner { n.pressed_rgba } else { n.hover_rgba };
                            if color != 0 {
                                fill = color;
                            }
                        }
                        if n.is_toggle() {
                            fill = if n.checked {
                                n.control_accent.unwrap_or(0x176bd2ff)
                            } else {
                                0xffffffff
                            };
                        }
                    }
                    list.rect_corners_xy(r, fill, rx, ry, scale);
                    if let Some(n) = node {
                        if let Some(image) = n.image.as_ref()
                            && let Some(&id) = self.images.get(&image.address)
                        {
                            let width = n
                                .parent
                                .and_then(|i| self.doc.read_box(i))
                                .map_or(r.w as f64, |(b, _)| b.width);
                            let area = lilyframe_host::paint::inset(r, &n.style, width, true);
                            let clip = list.push_rounded_clip_xy(r, rx, ry, scale);
                            list.image(
                                id,
                                area,
                                Rect::new(0., 0., 1., 1.),
                                0xffffff00 | (image.alpha.clamp(0., 1.) * 255.).round() as u32,
                            );
                            list.pop_rounded_clip(clip);
                        }
                        if n.is_toggle() {
                            list.ring(r, 0x64748bff, 1.0, if n.control == Control::Radio { r.w * 0.5 } else { 2.0 });
                        }
                    }
                }
                core::PAINT_BORDER => {
                    let [left, top, right, bottom] = c.border;
                    let widths = [top, right, bottom, left];
                    if let Some(sides) = node.and_then(|n| n.border_sides.as_deref()) {
                        lilyframe_host::paint::border_sides(list, r, widths, sides, None);
                    } else {
                        list.ring_widths(r, c.rgba, widths, rx, ry, scale);
                    }
                }
                core::PAINT_TEXT if c.font_size > 0. => {
                    let face = node.map_or_else(|| self.doc.font_face_of(c.font), |n| n.text_style.face.as_str());
                    let file = self.doc.fonts.file_of(face);
                    let size = platform_size(c.font_size as f64, scale as f64).max(1.0) as f32;
                    let baseline = round_half_up_on(c.baseline, scale);
                    let rgba = self.doc.text_rgba(c);
                    for placed in self.doc.glyphs_of(c) {
                        let pen = placed.x * scale + 0.125;
                        let quarter = ((pen - pen.floor()) * 4.0) as u8;
                        let Some(mask) = self.faces.mask(file, size * scale, placed.code(), quarter, true) else {
                            continue;
                        };
                        let (w, h, px) = (mask.w, mask.h, mask.px);
                        if w == 0 || h == 0 {
                            continue;
                        }
                        let rect = Rect::new(
                            (pen.floor() + mask.left as f32) / scale,
                            baseline - mask.top as f32 / scale,
                            w as f32 / scale,
                            h as f32 / scale,
                        );
                        let id = self.textures.add(match mask.kind {
                            MaskKind::Smooth => Texture::Gray { w, h, px },
                            MaskKind::Plain => Texture::Plain { w, h, px },
                            MaskKind::Lcd => Texture::Lcd { w, h, px },
                            MaskKind::Color => Texture::Rgba { w, h, px },
                        });
                        glyphs.push(id);
                        let uv = Rect::new(0., 0., 1., 1.);
                        if mask.kind == MaskKind::Color {
                            list.image(id, rect, uv, 0xffffff00 | (rgba & 255));
                        } else {
                            list.glyph(id, rect, uv, rgba);
                        }
                    }
                }
                core::PAINT_PUSH_CLIP => clips.push(list.push_rounded_clip_xy(r, rx, ry, scale)),
                core::PAINT_POP_CLIP => {
                    if let Some(round) = clips.pop() {
                        list.pop_rounded_clip(round);
                    }
                }
                core::PAINT_PUSH_TRANSFORM => list.push_matrix([c.radii[0], c.radii[1], c.radii[2], c.radii[3], r.x, r.y]),
                core::PAINT_POP_TRANSFORM => list.pop_matrix(),
                core::PAINT_COLUMN_RULE => list.rect(r, c.rgba, 0., None),
                core::PAINT_OUTLINE => {
                    if let Some(o) = node.and_then(|n| n.outline.as_deref()) {
                        let pad = (o.offset + o.width) as f32;
                        list.ring(
                            Rect::new(r.x - pad, r.y - pad, r.w + 2. * pad, r.h + 2. * pad),
                            o.rgba,
                            o.width as f32,
                            rx[0] + pad,
                        );
                    }
                }
                _ => {}
            }
        }
        if visible
            && let Some(n) = focused
            && let Some((b, _)) = self.doc.read_box(n)
        {
            list.ring(
                Rect::new(b.x as f32 - 2., b.y as f32 - 2., b.width as f32 + 4., b.height as f32 + 4.),
                0x146ddfff,
                2.,
                4.,
            );
        }
        if self.scroll != 0.0 {
            list.pop_matrix();
        }
        self.painter.draw(list, &self.textures, (w, h), scale, 0xffffffff);
        for id in glyphs {
            self.textures.remove(id);
        }
        Ok(picture::bytes(self.painter.pixels()))
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if x < 0. || y < 0. {
            return None;
        }
        self.doc.hit_test(x as f64, (y + self.scroll) as f64)
    }

    pub fn scroll(&mut self, x: f32, y: f32, dy: f32) {
        if !dy.is_finite() {
            return;
        }
        let mut target = self.hit(x, y);
        while let Some(n) = target {
            if let Some(before) = self.doc.scroll_state(n)
                && before.moves(false)
                && let Some(after) = self.doc.scroll(n, before.x, before.y + dy as f64)
                && after.y != before.y
            {
                return;
            }
            target = self.page.nodes[n].parent;
        }
        self.scroll = (self.scroll + dy).clamp(0., self.limit);
    }

    pub fn pointer(&mut self, x: f32, y: f32, pressed: bool) -> bool {
        let mut hit = self.hit(x, y);
        while let Some(n) = hit {
            let v = &self.page.nodes[n];
            if v.is_interactive() || v.is_focusable() {
                break;
            }
            hit = v.parent;
        }
        if pressed == self.pressed && self.hover == hit {
            return false;
        }
        self.hover = hit;
        if pressed && !self.pressed {
            self.down = hit;
            self.doc.focus(&self.page, hit, false);
        } else if !pressed
            && self.pressed
            && self.down.take() == hit
            && let Some(n) = hit
        {
            self.click(n);
        }
        self.pressed = pressed;
        true
    }

    pub fn tab(&mut self, backwards: bool) {
        self.doc.move_focus(backwards);
    }

    pub fn activate(&mut self) {
        if let Some(n) = self.doc.focused().0 {
            self.click(n);
        }
    }

    fn click(&mut self, n: usize) {
        if self.page.nodes[n].disabled {
            return;
        }
        if self.page.nodes[n].is_toggle() {
            let radio = self.page.nodes[n].control == Control::Radio;
            if radio && let Some(group) = self.page.nodes[n].form.as_ref().and_then(|f| f.radio.clone()) {
                for other in &mut self.page.nodes {
                    if other.control == Control::Radio && other.form.as_ref().and_then(|f| f.radio.as_ref()) == Some(&group) {
                        other.checked = false;
                    }
                }
            }
            let node = &mut self.page.nodes[n];
            node.checked = radio || !node.checked;
        }
        if let Some(counter) = self.page.nodes[n].counter.clone()
            && let Some(label) = counter.label.filter(|&i| i < self.page.nodes.len())
        {
            let count = self.clicks.entry(n).or_default();
            *count = count.saturating_add(1);
            self.page.nodes[label].text = Some(if *count == 1 {
                counter.one
            } else {
                counter.many.replace("{n}", &count.to_string())
            });
            self.doc.text_changed(&self.page, label);
        }
        if let Some(id) = self.page.nodes[n].href.as_deref().and_then(|v| v.strip_prefix('#')) {
            if id.is_empty() {
                self.scroll = 0.;
            } else if let Some(i) = self.page.nodes.iter().position(|v| v.name.as_deref() == Some(id))
                && let Some((b, _)) = self.doc.read_box(i)
            {
                self.scroll = (b.y as f32).clamp(0., self.limit);
            }
        }
    }
}
