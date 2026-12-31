//! A CSS gradient image (CSS Images 3 §3, CSS Images 4 §3.4; the C# `LilyGradient`): linear, radial or conic, repeating
//! or not, drawn at the size it is shown at, as an image without a natural size. Its colour stops are fixed up as CSS
//! fixes them (a missing first or last position is 0% or 100%, a position below an earlier one is raised to it, missing
//! ones are spread evenly), interpolation hints bend the transition between two stops, and colours mix in premultiplied
//! sRGB, or in the space it names (`in oklab`, CSS Images 4 §3.1). The compiler writes it as an image whose address is `PREFIX` and its normalized text (colours as `#rrggbbaa`,
//! lengths in px or %, angles as written), which `Gradient::parse` reads back.

/// The address prefix of a gradient image.
pub const PREFIX: &str = "lily-gradient:";

/// A gradient's address, its colours white and as opaque as they are light: what masks by its light, for one that masks by its
/// alpha (CSS Masking 1 §7.10; between two of its stops, both change alike). Its text has its colours as `#rrggbbaa`.
pub fn luminance(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    let mut rest = address;
    while let Some(at) = rest.find('#') {
        let (before, colour) = rest.split_at(at);
        out.push_str(before);
        let hex = colour.get(1..9).and_then(|hex| u32::from_str_radix(hex, 16).ok());
        let Some(rgba) = hex else {
            out.push('#');
            rest = &colour[1..];
            continue;
        };
        let part = |shift: u32| f64::from(rgba >> shift & 255);
        let light = (0.2126 * part(24) + 0.7152 * part(16) + 0.0722 * part(8)) * part(0) / 255.0;
        out.push_str(&format!("#ffffff{:02x}", light.round() as u32));
        rest = &colour[9..];
    }
    out.push_str(rest);
    out
}

/// Whether an image's address is a gradient's.
pub fn is_gradient(address: &str) -> bool {
    address.starts_with(PREFIX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Linear,
    Radial,
    Conic,
}

#[derive(Debug, Clone, PartialEq)]
struct Stop {
    rgba: u32,
    position: Option<String>,
    hint: bool,
}

/// A gradient read from its normalized text.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub kind: Kind,
    pub repeating: bool,
    // Linear: an angle in degrees (0 up, clockwise), or the side or corner it goes to.
    angle: Option<f64>,
    to: Option<String>,
    // Radial: circle or ellipse, its size (a keyword, or one or two lengths), its centre. Conic: its start angle, centre.
    circle: bool,
    extent: String,
    size_x: Option<String>,
    size_y: Option<String>,
    at_x: String,
    at_y: String,
    from: f64,
    // The space its colours mix in, with its hue method (`oklab`, `oklch longer hue`); None for sRGB.
    space: Option<String>,
    stops: Vec<Stop>,
}

/// How many steps stand for a transition in another space than sRGB (plain sRGB between two of them).
const SPACE_STEPS: usize = 16;

/// Two colours (0xRRGGBBAA) mixed in a named space, `f` of the way from one to the other, as color-mix() mixes them.
fn mix_in(space: &str, from: u32, to: u32, f: f64) -> Option<u32> {
    crate::css_color::color(&format!("color-mix(in {space}, #{from:08x} {}%, #{to:08x})", (1.0 - f) * 100.0))
}

/// .NET's `double.TryParse` with the invariant culture, enough for a gradient's numbers.
fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s.contains(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E') {
        return None;
    }
    s.parse::<f64>().ok()
}

pub(crate) fn angle(token: &str) -> Option<f64> {
    if token == "0" {
        return Some(0.0);
    }
    if let Some(v) = token.strip_suffix("deg") {
        return number(v);
    }
    if let Some(v) = token.strip_suffix("grad") {
        return number(v).map(|v| v * 0.9);
    }
    if let Some(v) = token.strip_suffix("rad") {
        return number(v).map(|v| v * 180.0 / std::f64::consts::PI);
    }
    if let Some(v) = token.strip_suffix("turn") {
        return number(v).map(|v| v * 360.0);
    }
    None
}

fn try_hex(token: &str) -> Option<u32> {
    if token.len() != 9 {
        return None;
    }
    u32::from_str_radix(&token[1..], 16).ok()
}

fn split_top_level(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(value[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim().to_string());
    parts
}

fn length(value: Option<&str>, of: f64) -> Option<f64> {
    let value = value?;
    if value == "0" {
        return Some(0.0);
    }
    if value.contains('(') {
        return crate::values::math_pixels(value, of);
    }
    if let Some(p) = value.strip_suffix('%').and_then(number) {
        return Some(of * p / 100.0);
    }
    value.strip_suffix("px").and_then(number)
}

/// A centre's coordinate: a keyword, a percentage of the box, or pixels.
fn offset(value: &str, room: f64) -> f64 {
    match value {
        "left" | "top" => 0.0,
        "center" => room / 2.0,
        "right" | "bottom" => room,
        _ => length(Some(value), room).unwrap_or(room / 2.0),
    }
}

impl Gradient {
    /// A gradient from its normalized text (with or without `PREFIX`); None when it is not one read.
    pub fn parse(text: &str) -> Option<Gradient> {
        let text = text.strip_prefix(PREFIX).unwrap_or(text);
        let open = text.find('(')?;
        if open == 0 || !text.ends_with(')') {
            return None;
        }
        let name = text[..open].trim();
        let repeating = name.starts_with("repeating-");
        let kind = match if repeating { &name["repeating-".len()..] } else { name } {
            "linear-gradient" => Kind::Linear,
            "radial-gradient" => Kind::Radial,
            "conic-gradient" => Kind::Conic,
            _ => return None,
        };
        let mut g = Gradient {
            kind,
            repeating,
            angle: None,
            to: None,
            circle: false,
            extent: "farthest-corner".into(),
            size_x: None,
            size_y: None,
            at_x: "center".into(),
            at_y: "center".into(),
            from: 0.0,
            space: None,
            stops: Vec::new(),
        };
        let args = split_top_level(&text[open + 1..text.len() - 1]);
        let mut first = 0;
        if !args.is_empty() && !args[0].trim_start().starts_with('#') {
            let mut tokens = crate::values::words(&args[0]);
            let spaced = g.take_space(&mut tokens)?;
            if !(spaced && tokens.is_empty() || g.configure(&tokens)) {
                return None;
            }
            first = 1;
        }
        for arg in &args[first..] {
            g.push_stop(arg)?;
        }
        let colours = g.stops.iter().filter(|s| !s.hint).count();
        if colours < 1 || g.stops.last().is_some_and(|s| s.hint) {
            return None;
        }
        Some(g)
    }

    // The `in <space> [<method> hue]` of the first argument (before or after the rest), taken out of it: whether there is
    // one; None for a space that is none.
    fn take_space(&mut self, tokens: &mut Vec<&str>) -> Option<bool> {
        let Some(at) = tokens.iter().position(|&t| t == "in") else { return Some(false) };
        let length = if tokens.get(at + 3) == Some(&"hue") { 4 } else { 2 };
        let space = tokens.get(at + 1..at + length)?.join(" ");
        mix_in(&space, 0xff, 0xff, 0.5)?;
        tokens.drain(at..at + length);
        self.space = (space != "srgb").then_some(space);
        Some(true)
    }

    /// A colour stop (`#rrggbbaa`, with one or two positions) or an interpolation hint (a position alone, between two
    /// colour stops) from its argument; None when it is neither.
    fn push_stop(&mut self, arg: &str) -> Option<()> {
        // (A position in math, `calc(100% - 32px)`, is one word: MDN's fading sidebar header was refused for its spaces,
        // and drawn grey.)
        let tokens = crate::values::words(arg);
        if tokens.is_empty() {
            return None;
        }
        if !tokens[0].starts_with('#') {
            if tokens.len() != 1 || self.stops.last().is_none_or(|s| s.hint) {
                return None;
            }
            self.stops.push(Stop { rgba: 0, position: Some(tokens[0].to_string()), hint: true });
            return Some(());
        }
        let rgba = try_hex(tokens[0])?;
        if tokens.len() > 3 {
            return None;
        }
        self.stops.push(Stop { rgba, position: tokens.get(1).map(|s| s.to_string()), hint: false });
        if tokens.len() == 3 {
            self.stops.push(Stop { rgba, position: Some(tokens[2].to_string()), hint: false });
        }
        Some(())
    }

    // The first argument: a linear gradient's angle or side, a radial one's shape, size and centre, a conic one's start
    // and centre.
    fn configure(&mut self, tokens: &[&str]) -> bool {
        let at = tokens.iter().position(|&t| t == "at");
        let before = match at {
            Some(a) => &tokens[..a],
            None => tokens,
        };
        if let Some(a) = at
            && !self.configure_centre(&tokens[a + 1..])
        {
            return false;
        }
        match self.kind {
            Kind::Linear => self.configure_linear(before),
            Kind::Radial => self.configure_radial(before),
            Kind::Conic => {
                if before.len() == 2
                    && before[0] == "from"
                    && let Some(from) = angle(before[1])
                {
                    self.from = from;
                    return true;
                }
                before.is_empty()
            }
        }
    }

    // A radial or conic gradient's centre, the words after `at` (one or two, either order); false for a linear one.
    fn configure_centre(&mut self, position: &[&str]) -> bool {
        if position.is_empty() || self.kind == Kind::Linear {
            return false;
        }
        let (x, y) = if position.len() == 1 {
            if matches!(position[0], "top" | "bottom") { ("center", position[0]) } else { (position[0], "center") }
        } else if matches!(position[0], "top" | "bottom") || matches!(position[1], "left" | "right") {
            (position[1], position[0])
        } else {
            (position[0], position[1])
        };
        (self.at_x, self.at_y) = (x.to_string(), y.to_string());
        true
    }

    // A linear gradient's angle, or `to` a side or a corner.
    fn configure_linear(&mut self, before: &[&str]) -> bool {
        if before.first() == Some(&"to") {
            let sides = &before[1..];
            if sides.is_empty() || sides.len() > 2 {
                return false;
            }
            let vertical = sides.iter().find(|s| matches!(**s, "top" | "bottom")).copied().unwrap_or("");
            let horizontal = sides.iter().find(|s| matches!(**s, "left" | "right")).copied().unwrap_or("");
            let to = format!("{vertical} {horizontal}").trim().to_string();
            let ok = !to.is_empty();
            self.to = Some(to);
            return ok;
        }
        if before.len() == 1
            && let Some(a) = angle(before[0])
        {
            self.angle = Some(a);
            return true;
        }
        false
    }

    // A radial gradient's shape and size: circle or ellipse, an extent keyword, one or two lengths.
    fn configure_radial(&mut self, before: &[&str]) -> bool {
        let mut lengths: Vec<&str> = Vec::new();
        for &t in before {
            match t {
                "circle" => self.circle = true,
                "ellipse" => self.circle = false,
                "closest-side" | "closest-corner" | "farthest-side" | "farthest-corner" => self.extent = t.to_string(),
                _ if t.ends_with("px") || t.ends_with('%') || t == "0" => lengths.push(t),
                _ => return false,
            }
        }
        match lengths.len() {
            0 => {}
            1 => {
                self.circle = !before.contains(&"ellipse");
                (self.size_x, self.size_y) = (Some(lengths[0].to_string()), Some(lengths[0].to_string()));
            }
            2 => (self.size_x, self.size_y) = (Some(lengths[0].to_string()), Some(lengths[1].to_string())),
            _ => return false,
        }
        true
    }

    /// The alpha of all its colours when they have the same one (a plain mask's: 255 or 0), None otherwise.
    pub fn plain_alpha(&self) -> Option<u8> {
        let mut alphas = self.stops.iter().filter(|s| !s.hint).map(|s| s.rgba as u8);
        let first = alphas.next()?;
        alphas.all(|a| a == first).then_some(first)
    }

    /// A linear gradient along an axis: drawn as a strip one pixel thick, stretched (exactly the same pixels); `vertical`
    /// when it goes up or down.
    pub fn axis_aligned(&self) -> Option<bool> {
        if self.kind != Kind::Linear {
            return None;
        }
        let angle = match self.to.as_deref() {
            None => self.angle.unwrap_or(180.0),
            Some("top") => 0.0,
            Some("right") => 90.0,
            Some("bottom") => 180.0,
            Some("left") => 270.0,
            _ => return None,
        };
        let turn = ((angle % 360.0) + 360.0) % 360.0;
        if (turn % 90.0).abs() > 1e-9 {
            return None;
        }
        Some(turn == 0.0 || turn == 180.0)
    }

    /// The pixels that are enough of a slanted linear gradient or of a radial one filling `pixels_wide`×`pixels_high` of
    /// them (a box of `width`×`height` CSS pixels): it is smooth, so a small picture of it stretched by the GPU is the
    /// same to a level. Eight of them at least for its shortest transition between two colours. None when it has a hard
    /// edge, repeats, turns (a conic one) or is a strip already: it is then drawn pixel for pixel.
    pub fn coarse_size(&self, width: f64, height: f64, pixels_wide: u32, pixels_high: u32) -> Option<(u32, u32)> {
        /// The long side of what is drawn small.
        const LONG_SIDE: f64 = 256.0;
        const TEXELS_A_TRANSITION: f64 = 8.0;
        if self.repeating || self.kind == Kind::Conic || self.axis_aligned().is_some() || width <= 0.0 || height <= 0.0 {
            return None;
        }
        let line = self.line_length(width, height);
        let density = pixels_wide as f64 / width;
        // (An ellipse's transitions are the shortest along its smaller radius.)
        let across = match self.kind {
            Kind::Radial => {
                let (rx, ry) = self.radii(offset(&self.at_x, width), offset(&self.at_y, height), width, height);
                rx.min(ry)
            }
            _ => line,
        } * density;
        let (positions, colours) = self.resolve(line);
        // (Nothing outside 0 to 1 shows in a linear gradient; a radial one goes on past its ending shape.)
        let shown = |p: f64| p >= 0.0 && (p <= 1.0 || self.kind == Kind::Radial);
        let shortest = positions
            .windows(2)
            .zip(colours.windows(2))
            .filter(|(p, c)| c[0] != c[1] && (shown(p[0]) || shown(p[1]) || p[0] < 0.0 && p[1] > 1.0))
            .map(|(p, _)| (p[1] - p[0]) * across)
            .fold(f64::INFINITY, f64::min);
        let long = pixels_wide.max(pixels_high) as f64;
        // How many pixels one of the small picture's stands for.
        let step = (long / LONG_SIDE).min(shortest / TEXELS_A_TRANSITION);
        if !(step > 1.5) {
            return None;
        }
        let small = |pixels: u32| ((pixels as f64 / step).ceil() as u32).clamp(1, pixels);
        Some((small(pixels_wide), small(pixels_high)))
    }

    /// The gradient drawn in a box of `width`×`height` CSS pixels, at `pixels_wide`×`pixels_high` pixels (each sampled at
    /// its centre): straight RGBA, top row first. A strip (`axis_aligned`) has one pixel across. One loop per kind (the
    /// linear one incremental), each pixel's colour from a table worked out once (`Table`), as the C# host's d42c1e0c.
    pub fn render(&self, width: f64, height: f64, pixels_wide: usize, pixels_high: usize) -> Vec<u8> {
        self.render_rows(width, height, pixels_wide, pixels_high, 0..pixels_high)
    }

    /// `render`'s rows `shown` alone, the same to a pixel.
    pub fn render_rows(&self, width: f64, height: f64, pixels_wide: usize, pixels_high: usize, shown: std::ops::Range<usize>) -> Vec<u8> {
        let (width, height) = (width.max(1e-6), height.max(1e-6));
        let line_length = self.line_length(width, height);
        let (positions, colours) = self.resolve(line_length);
        let table = Table::new(self, &positions, &colours, (pixels_wide as u64 * pixels_high as u64) <= 4 * Table::ENTRIES as u64);
        let mut rgba = vec![0u8; pixels_wide * shown.len() * 4];
        let mut put = |i: usize, c: u32| rgba[i * 4..i * 4 + 4].copy_from_slice(&c.to_be_bytes());
        let (sx, sy) = (width / pixels_wide as f64, height / pixels_high as f64);
        match self.kind {
            Kind::Linear => {
                // Affine along the line: one step per pixel to the right, one per row down.
                let angle = self.linear_angle(width, height) * std::f64::consts::PI / 180.0;
                let (dx, dy) = (angle.sin(), -angle.cos());
                let (line, cx, cy) = (line_length.max(1e-9), width / 2.0, height / 2.0);
                let step_x = sx * dx / line;
                for (line_at, py) in shown.enumerate() {
                    let mut at = ((0.5 * sx - cx) * dx + ((py as f64 + 0.5) * sy - cy) * dy) / line + 0.5;
                    let row = line_at * pixels_wide;
                    for px in 0..pixels_wide {
                        put(row + px, table.at(at));
                        at += step_x;
                    }
                }
            }
            Kind::Radial => {
                let (cx, cy) = (offset(&self.at_x, width), offset(&self.at_y, height));
                let (rx, ry) = self.radii(cx, cy, width, height);
                if rx <= 0.0 || ry <= 0.0 {
                    let c = table.at(f64::INFINITY);
                    for i in 0..pixels_wide * shown.len() {
                        put(i, c);
                    }
                } else {
                    let ratio = rx / ry;
                    for (line_at, py) in shown.enumerate() {
                        let dy = ((py as f64 + 0.5) * sy - cy) * ratio;
                        let dy2 = dy * dy;
                        let row = line_at * pixels_wide;
                        for px in 0..pixels_wide {
                            let dx = (px as f64 + 0.5) * sx - cx;
                            put(row + px, table.at((dx * dx + dy2).sqrt() / rx));
                        }
                    }
                }
            }
            Kind::Conic => {
                let (cx, cy, from) = (offset(&self.at_x, width), offset(&self.at_y, height), self.from);
                for (line_at, py) in shown.enumerate() {
                    let y = (py as f64 + 0.5) * sy - cy;
                    let row = line_at * pixels_wide;
                    for px in 0..pixels_wide {
                        let a = ((px as f64 + 0.5) * sx - cx).atan2(-y) * 180.0 / std::f64::consts::PI - from;
                        put(row + px, table.at((((a % 360.0) + 360.0) % 360.0) / 360.0));
                    }
                }
            }
        }
        rgba
    }

    // The gradient's line length in a box (in CSS pixels; a conic one's 360).
    fn line_length(&self, width: f64, height: f64) -> f64 {
        match self.kind {
            Kind::Linear => self.linear_length(width, height),
            Kind::Radial => self.radii(offset(&self.at_x, width), offset(&self.at_y, height), width, height).0,
            Kind::Conic => 360.0,
        }
    }

    // A linear gradient's line length in a box (CSS Images 3 §3.1.1).
    fn linear_length(&self, width: f64, height: f64) -> f64 {
        let angle = self.linear_angle(width, height) * std::f64::consts::PI / 180.0;
        (width * angle.sin()).abs() + (height * angle.cos()).abs()
    }

    // A linear gradient's angle in degrees: its own, or the one that points it to its side or corner (CSS Images 3
    // §3.1.1: towards a corner, perpendicular to the line through the two corners beside it).
    fn linear_angle(&self, w: f64, h: f64) -> f64 {
        let Some(to) = self.to.as_deref() else { return self.angle.unwrap_or(180.0) };
        let corner = h.atan2(w) * 180.0 / std::f64::consts::PI;
        match to {
            "top" => 0.0,
            "right" => 90.0,
            "bottom" => 180.0,
            "left" => 270.0,
            "top right" => corner,
            "bottom right" => 180.0 - corner,
            "bottom left" => 180.0 + corner,
            "top left" => 360.0 - corner,
            _ => 180.0,
        }
    }

    // A radial gradient's ending shape: its radii along x and y (CSS Images 3 §3.2.1).
    fn radii(&self, cx: f64, cy: f64, w: f64, h: f64) -> (f64, f64) {
        if self.size_x.is_some() {
            let rx = length(self.size_x.as_deref(), w).unwrap_or(0.0);
            let ry = length(self.size_y.as_deref(), h).unwrap_or(rx);
            return if self.circle { (rx, rx) } else { (rx, ry) };
        }
        let (left, right, top, bottom) = (cx.abs(), (w - cx).abs(), cy.abs(), (h - cy).abs());
        let closest = self.extent.starts_with("closest");
        let side_x = if closest { left.min(right) } else { left.max(right) };
        let side_y = if closest { top.min(bottom) } else { top.max(bottom) };
        if self.extent.ends_with("side") {
            if self.circle {
                let r = if closest { side_x.min(side_y) } else { side_x.max(side_y) };
                return (r, r);
            }
            return (side_x, side_y);
        }
        self.corner_radii(side_x, side_y)
    }

    // The radii of the shape through a corner: the closest or the farthest one (its offsets `side_x` and `side_y`, the
    // side distances chosen by its extent).
    fn corner_radii(&self, side_x: f64, side_y: f64) -> (f64, f64) {
        if self.circle {
            let r = (side_x * side_x + side_y * side_y).sqrt();
            return (r, r);
        }
        // An ellipse through that corner, with the aspect ratio the matching side would give it.
        if side_x <= 0.0 || side_y <= 0.0 {
            return (0.0, 0.0);
        }
        let k = side_y / side_x;
        let radius_x = (side_x * side_x + side_y / k * (side_y / k)).sqrt();
        (radius_x, radius_x * k)
    }

    // The stops along the line: positions as fractions of its length (fixed up as CSS fixes them) and colours, each
    // interpolation hint replaced by stops on its curve.
    fn resolve(&self, line_length: f64) -> (Vec<f64>, Vec<u32>) {
        let (positions, colours, _) = self.resolve_all(line_length);
        (positions, colours)
    }

    /// The gradient over a box (`x`, `y`, its width and height) as a paint server of an inline svg, named `id`: its
    /// colours mixed premultiplied as CSS mixes them (`data-lily-css`), a conic one a gradient around its first point
    /// (`data-lily-conic`, its start angle), which SVG has not (lilyframe-svg's `gradient.rs` reads both). None for a
    /// repeating one.
    pub fn svg(&self, id: &str, [x, y, w, h]: [f64; 4]) -> Option<String> {
        if self.repeating || !(w > 0.0 && h > 0.0) {
            return None;
        }
        let line = self.line_length(w, h);
        let (positions, colours) = self.resolve(line);
        let (cx, cy) = (x + offset(&self.at_x, w), y + offset(&self.at_y, h));
        let place = match self.kind {
            Kind::Linear => {
                let angle = self.linear_angle(w, h).to_radians();
                let (dx, dy) = (angle.sin() * line / 2.0, -angle.cos() * line / 2.0);
                let (mx, my) = (x + w / 2.0, y + h / 2.0);
                format!("<linearGradient x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"", mx - dx, my - dy, mx + dx, my + dy)
            }
            Kind::Radial => {
                let (rx, ry) = self.radii(cx - x, cy - y, w, h);
                if !(rx > 0.0 && ry > 0.0) {
                    return None;
                }
                format!("<radialGradient cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"matrix({rx},0,0,{ry},{cx},{cy})\"")
            }
            Kind::Conic => format!("<linearGradient data-lily-conic=\"{}\" x1=\"{cx}\" y1=\"{cy}\" x2=\"{cx}\" y2=\"{cy}\"", self.from),
        };
        let mut out = format!("{place} id=\"{id}\" data-lily-css=\"\" gradientUnits=\"userSpaceOnUse\">");
        for (at, rgba) in positions.iter().zip(&colours) {
            out.push_str(&format!("<stop offset=\"{at}\" stop-color=\"#{:06x}\" stop-opacity=\"{}\"/>", rgba >> 8, (rgba & 0xFF) as f64 / 255.0));
        }
        out.push_str(if self.kind == Kind::Radial { "</radialGradient>" } else { "</linearGradient>" });
        Some(out)
    }

    /// `resolve`'s stops, with their colours premultiplied too (0–1): a hint's stops mixed as floats, as Blink mixes them
    /// (the C# host's ResolveAll, 4baaf022).
    fn resolve_all(&self, line_length: f64) -> (Vec<f64>, Vec<u32>, Vec<[f64; 4]>) {
        let premultiply = |rgba: u32| -> [f64; 4] {
            let a = (rgba & 0xFF) as f64 / 255.0;
            [(rgba >> 24) as f64 / 255.0 * a, ((rgba >> 16) & 0xFF) as f64 / 255.0 * a, ((rgba >> 8) & 0xFF) as f64 / 255.0 * a, a]
        };
        let between = |x: [f64; 4], y: [f64; 4], f: f64| -> [f64; 4] {
            [x[0] + (y[0] - x[0]) * f, x[1] + (y[1] - x[1]) * f, x[2] + (y[2] - x[2]) * f, x[3] + (y[3] - x[3]) * f]
        };
        let (mut positions, colours, hints) = self.stop_lists(line_length);
        let n = positions.len();
        fix_up_positions(&mut positions);
        let positions: Vec<f64> = positions.into_iter().map(|p| p.unwrap_or(0.0)).collect();
        // Each interpolation hint replaced by nine stops on its curve, as Blink approximates it
        // (ReplaceColorHintsWithColorStops): two on the hint's nearer side and seven from the middle of the farther one,
        // linear between them.
        let (mut at_list, mut paint) = (vec![positions[0]], vec![colours[0]]);
        let mut exact = vec![premultiply(colours[0])];
        for i in 1..n {
            let (left, right) = (positions[i - 1], positions[i]);
            let mut hint = hints[i - 1];
            if let Some(space) = self.space.as_deref()
                && right > left
                && colours[i - 1] != colours[i]
                && (hint.is_nan() || hint > left && hint < right)
            {
                let exponent = if hint.is_nan() { 1.0 } else { 0.5f64.ln() / ((hint - left) / (right - left)).ln() };
                for step in 1..SPACE_STEPS {
                    let f = step as f64 / SPACE_STEPS as f64;
                    let mixed = mix_in(space, colours[i - 1], colours[i], f.powf(exponent)).unwrap_or(colours[i]);
                    at_list.push(left + (right - left) * f);
                    paint.push(mixed);
                    exact.push(premultiply(mixed));
                }
            } else if !hint.is_nan() {
                hint = hint.clamp(left, right);
                let (left_distance, right_distance, total) = (hint - left, right - hint, right - left);
                if (left_distance - right_distance).abs() < 1e-6 {
                    // At the middle: a plain linear transition.
                } else if left_distance < 1e-6 {
                    at_list.push(hint);
                    paint.push(colours[i]);
                    exact.push(premultiply(colours[i]));
                } else if right_distance < 1e-6 {
                    at_list.push(hint);
                    paint.push(colours[i - 1]);
                    exact.push(premultiply(colours[i - 1]));
                } else {
                    let added = hint_curve(left, hint, left_distance, right_distance);
                    let exponent = 0.5f64.ln() / (left_distance / total).ln();
                    for p in added {
                        let f = ((p - left) / total).powf(exponent);
                        at_list.push(p);
                        paint.push(crate::motion::mix(colours[i - 1], colours[i], f));
                        exact.push(between(premultiply(colours[i - 1]), premultiply(colours[i]), f));
                    }
                }
            }
            at_list.push(right);
            paint.push(colours[i]);
            exact.push(premultiply(colours[i]));
        }
        (at_list, paint, exact)
    }

    /// The colour stops' positions (fractions of the line, None where a stop has none), their colours, and the hint
    /// before each stop but the first (NaN where there is none).
    fn stop_lists(&self, line_length: f64) -> (Vec<Option<f64>>, Vec<u32>, Vec<f64>) {
        let (mut positions, mut colours, mut hints): (Vec<Option<f64>>, Vec<u32>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
        let mut pending_hint = f64::NAN;
        for s in &self.stops {
            if s.hint {
                pending_hint = self.stop_position(s.position.as_deref(), line_length).unwrap_or(f64::NAN);
                continue;
            }
            if !colours.is_empty() {
                hints.push(pending_hint);
            }
            pending_hint = f64::NAN;
            positions.push(self.stop_position(s.position.as_deref(), line_length));
            colours.push(s.rgba);
        }
        (positions, colours, hints)
    }

    /// A stop's position as a fraction of the line (a conic gradient's angle as a fraction of the turn); None for none or
    /// for what does not resolve.
    fn stop_position(&self, value: Option<&str>, line_length: f64) -> Option<f64> {
        let value = value?;
        if self.kind == Kind::Conic
            && let Some(degrees) = angle(value)
            && !value.ends_with('%')
        {
            return Some(degrees / 360.0);
        }
        match length(Some(value), line_length) {
            Some(px) if line_length > 0.0 => Some(px / line_length),
            _ if value.ends_with('%') => Some(0.0),
            _ => None,
        }
    }

    /// The gradient drawn as Edge's GPU raster (Skia) draws it, at `pixels_wide`×`pixels_high`: each pixel's colour exact
    /// (premultiplied, a linear gradient's position plus Skia's 1e-5), plus the ordered dither at its table cell
    /// (`columns`[x], `rows`[y]: its place on the page's tiles, `dither_indices`), clamped to its alpha, cut to a half
    /// float, then to a byte. Straight RGBA, top row first (the C# host's Render(..., Dither), 4baaf022).
    pub fn render_dithered(&self, width: f64, height: f64, pixels_wide: usize, pixels_high: usize, columns: &[u8], rows: &[u8]) -> Vec<u8> {
        self.render_dithered_rows(width, height, pixels_wide, pixels_high, columns, rows, 0..pixels_high)
    }

    /// `render_dithered`'s rows `shown` alone, the same to a pixel; `rows`: those rows' own.
    #[allow(clippy::too_many_arguments)]
    pub fn render_dithered_rows(
        &self,
        width: f64,
        height: f64,
        pixels_wide: usize,
        pixels_high: usize,
        columns: &[u8],
        rows: &[u8],
        shown: std::ops::Range<usize>,
    ) -> Vec<u8> {
        let (width, height) = (width.max(1e-6), height.max(1e-6));
        let line_length = self.line_length(width, height);
        let (positions, _, exact) = self.resolve_all(line_length);
        let ramp = Ramp::new(positions, exact, self.repeating);
        let mut rgba = vec![0u8; pixels_wide * shown.len() * 4];
        let column = |px: usize| columns.get(px).copied().unwrap_or((px & 7) as u8);
        // (Of the rows shown: a page's gradient can be as long as any number.)
        let first = shown.start;
        let row_of = |py: usize| rows.get(py - first).copied().unwrap_or((py & 7) as u8);
        let (sx, sy) = (width / pixels_wide as f64, height / pixels_high as f64);
        match self.kind {
            Kind::Linear => {
                let angle = self.linear_angle(width, height) * std::f64::consts::PI / 180.0;
                let (dx, dy) = (angle.sin(), -angle.cos());
                let (line, cx, cy) = (line_length.max(1e-9), width / 2.0, height / 2.0);
                let step_x = sx * dx / line;
                for (line_at, py) in shown.enumerate() {
                    // Skia's linear layout adds 1e-5 to the position (GrLinearGradientLayout, Graphite's alike).
                    let t0 = ((0.5 * sx - cx) * dx + ((py as f64 + 0.5) * sy - cy) * dy) / line + 0.5 + 1e-5;
                    let row = line_at * pixels_wide;
                    for px in 0..pixels_wide {
                        ramp.put(&mut rgba, (row + px) * 4, t0 + px as f64 * step_x, column(px), row_of(py));
                    }
                }
            }
            Kind::Radial => {
                let (cx, cy) = (offset(&self.at_x, width), offset(&self.at_y, height));
                let (rx, ry) = self.radii(cx, cy, width, height);
                let ratio = if rx > 0.0 && ry > 0.0 { rx / ry } else { 0.0 };
                for (line_at, py) in shown.enumerate() {
                    let dy = ((py as f64 + 0.5) * sy - cy) * ratio;
                    let dy2 = dy * dy;
                    let row = line_at * pixels_wide;
                    for px in 0..pixels_wide {
                        let dx = (px as f64 + 0.5) * sx - cx;
                        let t = if rx > 0.0 && ry > 0.0 { (dx * dx + dy2).sqrt() / rx } else { f64::INFINITY };
                        ramp.put(&mut rgba, (row + px) * 4, t, column(px), row_of(py));
                    }
                }
            }
            Kind::Conic => {
                let (cx, cy, from) = (offset(&self.at_x, width), offset(&self.at_y, height), self.from);
                for (line_at, py) in shown.enumerate() {
                    let y = (py as f64 + 0.5) * sy - cy;
                    let row = line_at * pixels_wide;
                    for px in 0..pixels_wide {
                        let a = ((px as f64 + 0.5) * sx - cx).atan2(-y) * 180.0 / std::f64::consts::PI - from;
                        ramp.put(&mut rgba, (row + px) * 4, (((a % 360.0) + 360.0) % 360.0) / 360.0, column(px), row_of(py));
                    }
                }
            }
        }
        rgba
    }

    // The colour at t along the line: between the stops around it; repeated past the last stop for a repeating gradient,
    // the first or last colour beyond them otherwise.
    fn colour_at(&self, t: f64, positions: &[f64], colours: &[u32]) -> u32 {
        let n = positions.len();
        if n == 1 || t.is_infinite() || t.is_nan() {
            return colours[n - 1];
        }
        let mut t = t;
        if self.repeating {
            let span = positions[n - 1] - positions[0];
            if span <= 1e-9 {
                // A repeating gradient of no length: the average colour of its stops (CSS Images 3 §3.4.2).
                return colours[n - 1];
            }
            t = positions[0] + (((t - positions[0]) % span) + span) % span;
        }
        // A point on a stop (to rounding) takes the colour from the stop on, as Skia does at a hard edge.
        t = (t * 1e9).round_ties_even() / 1e9;
        if t < positions[0] {
            return colours[0];
        }
        if t >= positions[n - 1] {
            return colours[n - 1];
        }
        let mut i = 1;
        while i < n - 1 && t > positions[i] {
            i += 1;
        }
        // At a stop shared by two colours (a hard edge), the later one from it on.
        while i < n - 1 && positions[i] == positions[i + 1] && t >= positions[i] {
            i += 1;
        }
        let (a, b) = (positions[i - 1], positions[i]);
        if b - a <= 1e-12 {
            return colours[i];
        }
        crate::motion::mix(colours[i - 1], colours[i], (t - a) / (b - a))
    }
}

/// A gradient's colours along its line, worked out once (the C# `LilyGradient.Table`): `ENTRIES` points between its first
/// and last stop (or 0 and 1, whichever is wider; one period of a repeating gradient), each the exact colour there. A
/// point takes the nearest entry; before and after them, the end colours (a repeating gradient wraps first). A pixel then
/// costs a lookup instead of a walk over the stops. A hard edge moves by half an entry at most; beside one (two entries
/// more than 2 apart on a channel) a point takes its exact colour. A small raster is worked out exactly throughout.
struct Table<'a> {
    gradient: &'a Gradient,
    positions: &'a [f64],
    stops: &'a [u32],
    // None for a small raster: each point its exact colour.
    colours: Option<Vec<u32>>,
    sharp: Vec<bool>,
    start: f64,
    scale: f64,
    span: f64,
    repeating: bool,
    first: u32,
    last: u32,
    infinite: u32,
}

impl<'a> Table<'a> {
    const ENTRIES: usize = 8192;

    fn new(gradient: &'a Gradient, positions: &'a [f64], stops: &'a [u32], exact: bool) -> Table<'a> {
        let infinite = gradient.colour_at(f64::INFINITY, positions, stops);
        let mut table = Table {
            gradient,
            positions,
            stops,
            colours: None,
            sharp: Vec::new(),
            start: 0.0,
            scale: 0.0,
            span: 0.0,
            repeating: false,
            first: 0,
            last: 0,
            infinite,
        };
        if exact {
            return table;
        }
        let n = positions.len();
        let repeating = gradient.repeating && n > 1 && positions[n - 1] - positions[0] > 1e-9;
        let (lo, hi) = if repeating { (positions[0], positions[n - 1]) } else { (positions[0].min(0.0), positions[n - 1].max(1.0)) };
        let span = hi - lo;
        let scale = (Self::ENTRIES - 1) as f64 / span.max(1e-12);
        let colours: Vec<u32> = (0..Self::ENTRIES).map(|i| gradient.colour_at(lo + i as f64 / scale, positions, stops)).collect();
        let mut sharp = vec![false; Self::ENTRIES];
        for i in 0..Self::ENTRIES - 1 {
            if step(colours[i], colours[i + 1]) > 2 {
                (sharp[i], sharp[i + 1]) = (true, true);
            }
        }
        let (mut first, mut last) =
            (gradient.colour_at(f64::MIN / 4.0, positions, stops), gradient.colour_at(f64::MAX / 4.0, positions, stops));
        if !repeating && gradient.repeating {
            (first, last) = (infinite, infinite);
        }
        (table.colours, table.sharp, table.start, table.scale, table.span) = (Some(colours), sharp, lo, scale, span);
        (table.repeating, table.first, table.last) = (repeating, first, last);
        table
    }

    fn at(&self, t: f64) -> u32 {
        if t.is_infinite() || t.is_nan() {
            return self.infinite;
        }
        let Some(colours) = &self.colours else { return self.gradient.colour_at(t, self.positions, self.stops) };
        let mut u = t - self.start;
        if self.repeating {
            u = ((u % self.span) + self.span) % self.span;
        } else if u < 0.0 {
            return self.first;
        } else if u > self.span {
            return self.last;
        }
        let i = ((u * self.scale + 0.5) as i64).clamp(0, Self::ENTRIES as i64 - 1) as usize;
        if self.sharp[i] { self.gradient.colour_at(t, self.positions, self.stops) } else { colours[i] }
    }
}

/// The largest difference of two colours on one channel.
/// The inner size of the tiles Chromium's GPU raster cuts a page's layer into for a viewport of `viewport_width` ×
/// `viewport_height` device pixels (cc's CalculateGpuTileSize): the viewport's width, a quarter of its height, both grown
/// by a border texel on each side, rounded up to 32, at least 256 high, less the two border texels. 1000×600: 1022×254.
pub fn raster_tiles(viewport_width: i32, viewport_height: i32) -> (i32, i32) {
    let up = |value: i32, to: i32| (value + to - 1) / to * to;
    let width = up(viewport_width.max(1) + 2, 32);
    let height = up((viewport_height.max(1) + 3) / 4 + 2, 32).max(256);
    (width - 2, height - 2)
}

/// A device coordinate's place in its tile's texture (what Skia's dither is indexed by): tile 0 holds coordinates 0 to
/// `tile`, tile k from 1 + k·tile on, each texture starting a border texel before them.
pub fn tile_coordinate(c: i32, tile: i32) -> i32 {
    if tile <= 0 || c <= tile { c } else { c - tile * ((c - 1) / tile) }
}

/// How far after `c` the first coordinate is that starts a tile (tiles of `tile` past the first, which holds 0 to `tile`): the
/// coordinate itself may be past what an i32 holds, for a picture put as far as one goes.
pub fn to_next_tile(c: i32, tile: i32) -> i32 {
    let (c, tile) = (i64::from(c), i64::from(tile));
    let next = if c < 1 + tile { 1 + tile } else { 1 + tile * ((c - 1) / tile + 1) };
    i32::try_from(next - c).unwrap_or(i32::MAX)
}

/// A dithered raster's place along an axis, as a key carries it: the table index of its first pixel, how far into it a
/// tile starts (none: -1), and the tile size (the C# host's LilyImagePainter.Phase).
pub fn dither_phase(origin: i32, length: i32, tile: i32) -> (i32, i32, i32) {
    let next = if tile > 0 { to_next_tile(origin, tile) } else { -1 };
    (tile_coordinate(origin, tile) & 7, if next >= length { -1 } else { next }, tile)
}

/// Each pixel's dither table index along an axis, from its phase (`dither_phase`): its first pixel's, on by one within a
/// tile, from 1 again where a tile starts.
pub fn dither_indices(length: usize, phase: (i32, i32, i32)) -> Vec<u8> {
    dither_indices_of(0..length, phase)
}

/// `dither_indices` of the pixels `shown` alone.
pub fn dither_indices_of(shown: std::ops::Range<usize>, phase: (i32, i32, i32)) -> Vec<u8> {
    let (start, next, tile) = phase;
    (shown.start as i32..shown.end as i32)
        .map(|i| {
            let c = if next < 0 || i < next || tile <= 0 { start.wrapping_add(i) } else { 1 + (i - next) % tile };
            (c & 7) as u8
        })
        .collect()
}

/// Skia's GPU dither table (SkGr.cpp make_dither_lut): an 8×8 ordered matrix, its value m/64 − 63/128 stored as a byte
/// biased by a half; the shader adds (byte/255 − 0.5)/255 to each colour channel.
fn dither_table() -> &'static [u8; 64] {
    static TABLE: std::sync::OnceLock<[u8; 64]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u8; 64];
        for y in 0..8 {
            for x in 0..8 {
                let m = (y & 1) << 5 | (x & 1) << 4 | (y & 2) << 2 | (x & 2) << 1 | (y & 4) >> 1 | (x & 4) >> 2;
                table[y * 8 + x] = ((m as f64 / 64.0 - 63.0 / 128.0 + 0.5) * 255.0 + 0.5).floor() as u8;
            }
        }
        table
    })
}

/// The dither Edge adds at table cell (x, y), in units of a colour channel's 0–1.
pub fn dither_at(x: u8, y: u8) -> f64 {
    (dither_table()[(y as usize & 7) * 8 + (x as usize & 7)] as f64 / 255.0 - 0.5) / 255.0
}

/// A colour channel as Edge's GPU hands it to the 8-bit tile: a half float cut to its 10 bits of mantissa (towards
/// zero); below a half's normal range a byte sees no step.
fn to_half(value: f64) -> f64 {
    if value < 6.103515625e-05 {
        return if value <= 0.0 { 0.0 } else { value };
    }
    f64::from_bits(value.to_bits() & !((1u64 << 42) - 1))
}

/// A gradient's colour at a point of its line, exact: its stops premultiplied, a straight line between two (hints are
/// stops by now), the later stop's colour on a hard edge, wrapped for a repeating gradient (the C# host's Ramp).
struct Ramp {
    positions: Vec<f64>,
    stops: Vec<[f64; 4]>,
    repeating: bool,
}

impl Ramp {
    fn new(positions: Vec<f64>, stops: Vec<[f64; 4]>, repeating: bool) -> Ramp {
        let wraps = repeating && positions.len() > 1 && positions[positions.len() - 1] - positions[0] > 1e-9;
        // A repeating gradient of no length: its last colour throughout.
        if repeating && !wraps && positions.len() > 1 {
            let last = stops[stops.len() - 1];
            return Ramp { positions: vec![0.0], stops: vec![last], repeating: false };
        }
        Ramp { positions, stops, repeating: wraps }
    }

    fn at(&self, t: f64) -> [f64; 4] {
        let p = &self.positions;
        let n = p.len();
        if n == 1 || t.is_infinite() || t.is_nan() {
            return self.stops[self.stops.len() - 1];
        }
        let mut t = t;
        if self.repeating {
            let span = p[n - 1] - p[0];
            t = p[0] + (((t - p[0]) % span) + span) % span;
        }
        t = (t * 1e9).round_ties_even() / 1e9;
        if t < p[0] {
            return self.stops[0];
        }
        if t >= p[n - 1] {
            return self.stops[n - 1];
        }
        // The first stop past t (binary search), then on past stops shared by two colours (a hard edge).
        let (mut lo, mut hi) = (1usize, n - 1);
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if p[mid] < t {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut i = lo;
        while i < n - 1 && p[i] == p[i + 1] && t >= p[i] {
            i += 1;
        }
        let (a, b) = (p[i - 1], p[i]);
        if b - a <= 1e-12 {
            return self.stops[i];
        }
        let f = (t - a) / (b - a);
        let (c0, c1) = (self.stops[i - 1], self.stops[i]);
        [c0[0] + (c1[0] - c0[0]) * f, c0[1] + (c1[1] - c0[1]) * f, c0[2] + (c1[2] - c0[2]) * f, c0[3] + (c1[3] - c0[3]) * f]
    }

    /// One pixel: its colour, the dither at its table cell, clamped to its alpha, each a half float, then straight bytes
    /// (a translucent one divided by the alpha byte it is drawn with).
    fn put(&self, rgba: &mut [u8], at: usize, t: f64, column: u8, row: u8) {
        let [r, g, b, alpha] = self.at(t);
        let (d, a) = (dither_at(column, row), to_half(alpha.clamp(0.0, 1.0)));
        if a <= 0.0 {
            return;
        }
        let (r, g, b) = (to_half((r + d).clamp(0.0, alpha)), to_half((g + d).clamp(0.0, alpha)), to_half((b + d).clamp(0.0, alpha)));
        if a >= 1.0 {
            rgba[at] = (r * 255.0).round_ties_even() as u8;
            rgba[at + 1] = (g * 255.0).round_ties_even() as u8;
            rgba[at + 2] = (b * 255.0).round_ties_even() as u8;
            rgba[at + 3] = 255;
            return;
        }
        let a8 = (a * 255.0).round_ties_even() as i32;
        if a8 == 0 {
            return;
        }
        let k = 255.0 * 255.0 / a8 as f64;
        rgba[at] = (r * k).round_ties_even().min(255.0) as u8;
        rgba[at + 1] = (g * k).round_ties_even().min(255.0) as u8;
        rgba[at + 2] = (b * k).round_ties_even().min(255.0) as u8;
        rgba[at + 3] = a8 as u8;
    }
}

fn step(a: u32, b: u32) -> i32 {
    (0..4).map(|k| (((a >> (8 * k)) & 0xFF) as i32 - ((b >> (8 * k)) & 0xFF) as i32).abs()).max().unwrap_or(0)
}

/// The colour stops' positions fixed up as CSS Images 3 §3.4.3 fixes them: the first at 0 and the last at 1 when they
/// have none, none below an earlier one, the missing ones evenly between their neighbours.
fn fix_up_positions(positions: &mut [Option<f64>]) {
    let n = positions.len();
    if positions[0].is_none() {
        positions[0] = Some(0.0);
    }
    if n > 1 && positions[n - 1].is_none() {
        positions[n - 1] = Some(1.0);
    }
    // Not below an earlier one.
    let mut highest = positions[0].unwrap_or(0.0);
    for p in positions.iter_mut().skip(1) {
        if let Some(v) = *p {
            if v < highest {
                *p = Some(highest);
            }
            highest = p.unwrap_or(highest);
        }
    }
    // The missing ones evenly between their neighbours.
    let mut i = 1;
    while i < n {
        if positions[i].is_some() {
            i += 1;
            continue;
        }
        let mut j = i;
        while positions[j].is_none() {
            j += 1;
        }
        let (a, b) = (positions[i - 1].unwrap_or(0.0), positions[j].unwrap_or(1.0));
        for k in i..j {
            positions[k] = Some(a + (b - a) * (k - i + 1) as f64 / (j - i + 1) as f64);
        }
        i = j;
    }
}

/// The nine positions of the stops that replace an interpolation hint off the middle (Blink's
/// ReplaceColorHintsWithColorStops): two on the hint's nearer side and seven from the middle of the farther one.
fn hint_curve(left: f64, hint: f64, left_distance: f64, right_distance: f64) -> [f64; 9] {
    let mut added = [0f64; 9];
    if left_distance > right_distance {
        for (y, a) in added.iter_mut().enumerate().take(7) {
            *a = left + left_distance * ((7.0 + y as f64) / 13.0);
        }
        added[7] = hint + right_distance / 3.0;
        added[8] = hint + right_distance * 2.0 / 3.0;
    } else {
        added[0] = left + left_distance / 3.0;
        added[1] = left + left_distance * 2.0 / 3.0;
        for y in 0..7 {
            added[y + 2] = hint + right_distance * (y as f64 / 13.0);
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], i: usize) -> u32 {
        u32::from_be_bytes(rgba[i * 4..i * 4 + 4].try_into().unwrap())
    }

    /// A picture of `w`×`h` stretched to `at` (0 to 1 across and down), as the GPU stretches it: between its texels'
    /// centres, clamped at its edges.
    fn stretched(rgba: &[u8], w: usize, h: usize, at: (f64, f64)) -> [f64; 4] {
        let axis = |f: f64, n: usize| {
            let x = (f * n as f64 - 0.5).clamp(0.0, n as f64 - 1.0);
            (x.floor() as usize, (x.floor() as usize + 1).min(n - 1), x.fract())
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (axis(at.0, w), axis(at.1, h));
        let texel = |x: usize, y: usize, k: usize| rgba[(y * w + x) * 4 + k] as f64;
        std::array::from_fn(|k| {
            let row = |y: usize| texel(x0, y, k) * (1.0 - fx) + texel(x1, y, k) * fx;
            row(y0) * (1.0 - fy) + row(y1) * fy
        })
    }

    #[test]
    fn a_smooth_gradient_is_the_same_drawn_small_and_stretched() {
        for text in [
            "lily-gradient:linear-gradient(45deg, #ff0000ff, #00ff00ff 40%, #0000ffff)",
            "lily-gradient:linear-gradient(to top right, #102030ff, #e0d0c0ff)",
            "lily-gradient:radial-gradient(circle at 30% 60%, #ffffffff, #201040ff 70%)",
        ] {
            let g = Gradient::parse(text).expect("a gradient");
            let (w, h) = g.coarse_size(1600.0, 900.0, 1600, 900).expect("smooth");
            assert!(w.max(h) == 256, "{text}: {w}x{h}");
            let (exact, small) = (g.render(1600.0, 900.0, 1600, 900), g.render(1600.0, 900.0, w as usize, h as usize));
            let mut worst = 0.0f64;
            for (x, y) in (0..900).step_by(37).flat_map(|y| (0..1600).step_by(41).map(move |x| (x, y))) {
                let shown = stretched(&small, w as usize, h as usize, ((x as f64 + 0.5) / 1600.0, (y as f64 + 0.5) / 900.0));
                for k in 0..4 {
                    worst = worst.max((shown[k] - exact[(y * 1600 + x) * 4 + k] as f64).abs());
                }
            }
            assert!(worst <= 3.0, "{text}: {worst}");
        }
    }

    #[test]
    fn a_gradient_with_an_edge_is_drawn_pixel_for_pixel() {
        let size = |text: &str| Gradient::parse(text).expect("a gradient").coarse_size(1000.0, 1000.0, 2000, 2000);
        assert_eq!(size("lily-gradient:linear-gradient(45deg, #ff0000ff 50%, #0000ffff 50%)"), None);
        assert_eq!(size("lily-gradient:repeating-linear-gradient(45deg, #ff0000ff, #0000ffff 20px)"), None);
        assert_eq!(size("lily-gradient:conic-gradient(#ff0000ff, #0000ffff)"), None);
        assert_eq!(size("lily-gradient:linear-gradient(#ff0000ff, #0000ffff)"), None, "a strip already");
        // A short transition keeps eight texels: 50 CSS pixels are 100 of the screen's, a texel for 12.5... but no more
        // than 2000 / 256.
        assert_eq!(size("lily-gradient:linear-gradient(45deg, #ff0000ff 600px, #0000ffff 650px)"), Some((256, 256)));
        let (w, _) = size("lily-gradient:linear-gradient(45deg, #ff0000ff 600px, #0000ffff 616px)").expect("smooth enough");
        assert_eq!(w, 500, "32 pixels of the screen: a texel for four");
        // Two stops of one colour are no transition.
        assert_eq!(size("lily-gradient:linear-gradient(45deg, #ff0000ff 50%, #ff0000ff 50%, #0000ffff)"), Some((256, 256)));
    }

    /// The bands a large gradient is drawn by: put together, the picture drawn whole.
    #[test]
    fn some_rows_of_a_gradient_are_those_of_the_whole() {
        let (w, h) = (300usize, 211usize);
        let (columns, rows) = (dither_indices(w, (3, 40, 126)), dither_indices(h, (5, 100, 62)));
        for text in [
            "lily-gradient:conic-gradient(from 90deg at -10% 100%, #2b303bff 0deg, #2b303bff 90deg, #16181dff 1turn)",
            "lily-gradient:repeating-linear-gradient(30deg, #ff0000ff, #0000ffff 20px)",
            "lily-gradient:radial-gradient(circle at 30% 60%, #ffffffff 50%, #20104080 50%)",
            "lily-gradient:radial-gradient(0px 0px at 30% 60%, #ffffffff, #20104080)",
        ] {
            let g = Gradient::parse(text).expect("a gradient");
            let whole = (g.render(150.0, 105.5, w, h), g.render_dithered(150.0, 105.5, w, h, &columns, &rows));
            let mut bands = (Vec::new(), Vec::new());
            for from in (0..h).step_by(64) {
                let band = from..(from + 64).min(h);
                bands.0.extend(g.render_rows(150.0, 105.5, w, h, band.clone()));
                bands.1.extend(g.render_dithered_rows(150.0, 105.5, w, h, &columns, &dither_indices_of(band.clone(), (5, 100, 62)), band));
            }
            assert!(whole == bands, "{text}");
        }
    }

    #[test]
    fn a_vertical_linear_gradient_is_a_strip_mixed_at_each_pixel_centre() {
        let g = Gradient::parse("lily-gradient:linear-gradient(#ff0000ff, #0000ffff)").expect("a gradient");
        assert_eq!(g.axis_aligned(), Some(true));
        let rgba = g.render(10.0, 4.0, 1, 4);
        // Centres at 1/8, 3/8, 5/8, 7/8 of the way down.
        assert_eq!(pixel(&rgba, 0), crate::motion::mix(0xff0000ff, 0x0000ffff, 0.125));
        assert_eq!(pixel(&rgba, 3), crate::motion::mix(0xff0000ff, 0x0000ffff, 0.875));
    }

    #[test]
    fn hard_stops_and_hints_read_and_bad_texts_do_not() {
        assert!(Gradient::parse("linear-gradient(90deg, #ff0000ff 50%, #0000ffff 50%)").is_some());
        assert!(Gradient::parse("linear-gradient(to right, #000000ff, 20%, #ffffffff)").is_some());
        assert!(Gradient::parse("radial-gradient(circle at top left, #000000ff, #ffffffff)").is_some());
        assert!(Gradient::parse("conic-gradient(from 90deg, #000000ff, #ffffffff)").is_some());
        assert!(Gradient::parse("linear-gradient(#000000ff, 20%)").is_none());
        assert!(Gradient::parse("linear-gradient(red, blue)").is_none());
        let hard = Gradient::parse("linear-gradient(90deg, #ff0000ff 50%, #0000ffff 50%)").unwrap();
        let rgba = hard.render(4.0, 1.0, 4, 1);
        assert_eq!((pixel(&rgba, 1), pixel(&rgba, 2)), (0xff0000ff, 0x0000ffff));
    }

    #[test]
    fn positions_may_be_math() {
        let g = Gradient::parse("linear-gradient(to right, #ff0000ff 0 calc(100% - 4px), #0000ffff min(100%, 6px))").expect("a gradient");
        assert_eq!(g.stop_lists(8.0).0, [Some(0.0), Some(0.5), Some(0.75)]);
        let g = Gradient::parse("radial-gradient(50% 25% at calc(100% - 4px) 0, #ff0000ff, calc(100% - 5px), #0000ffff)").expect("a gradient");
        assert_eq!(super::offset(&g.at_x, 20.0), 16.0);
        assert_eq!(g.stop_lists(10.0).2, [0.5]);
        // (A radial gradient's size that mixes the two is refused, as Chromium refuses it.)
        assert!(Gradient::parse("radial-gradient(calc(50% - 2px) 25%, #ff0000ff, #0000ffff)").is_none());
    }

    #[test]
    fn colours_mix_in_the_space_a_gradient_names() {
        let middle = |text: &str| {
            let g = Gradient::parse(text).unwrap_or_else(|| panic!("{text}"));
            pixel(&g.render(1.0, 3.0, 1, 3), 1)
        };
        // sRGB is what they mix in without one.
        for text in ["linear-gradient(in srgb, #ff0000ff, #0000ffff)", "linear-gradient(to bottom in srgb, #ff0000ff, #0000ffff)"] {
            assert_eq!(middle(text), middle("linear-gradient(#ff0000ff, #0000ffff)"), "{text}");
        }
        let near = |a: u32, b: u32| (0..4).all(|k| (((a >> (8 * k)) & 0xFF) as i32 - ((b >> (8 * k)) & 0xFF) as i32).abs() <= 1);
        for text in ["linear-gradient(to bottom in oklab, #ff0000ff, #0000ffff)", "linear-gradient(in oklab to bottom, #ff0000ff, #0000ffff)", "linear-gradient(in oklab, #ff0000ff, 50%, #0000ffff)"] {
            assert!(near(middle(text), crate::css_color::color("color-mix(in oklab, red, blue)").unwrap()), "{text}: {:08x}", middle(text));
        }
        assert!(near(middle("linear-gradient(in hsl longer hue, #ff0000ff, #0000ffff)"), 0x00ff00ff));
        assert!(Gradient::parse("radial-gradient(circle at center in oklch, #000000ff, #ffffffff)").is_some());
        assert!(Gradient::parse("conic-gradient(from 90deg in oklch shorter hue, #000000ff, #ffffffff)").is_some());
        assert!(Gradient::parse("linear-gradient(in nowhere, #000000ff, #ffffffff)").is_none());
        assert!(Gradient::parse("linear-gradient(to bottom in, #000000ff, #ffffffff)").is_none());
    }

    #[test]
    fn a_large_raster_from_the_table_keeps_its_hard_edge_and_its_ramp() {
        // 400 by 100: over 32 768 pixels, its colours from the table.
        let g = Gradient::parse("linear-gradient(90deg, #ff0000ff 50%, #0000ffff 50%, #ffffffff)").unwrap();
        let rgba = g.render(400.0, 100.0, 400, 100);
        let (positions, colours) = g.resolve(400.0);
        let exact = |px: usize| g.colour_at((px as f64 + 0.5) / 400.0, &positions, &colours);
        // Beside the hard edge, exact; on the ramp, within a step of exact.
        assert_eq!((pixel(&rgba, 199), pixel(&rgba, 200)), (exact(199), exact(200)));
        assert_eq!(pixel(&rgba, 199), 0xff0000ff);
        let near = pixel(&rgba, 300);
        assert!((0..4).all(|k| (((near >> (8 * k)) & 0xFF) as i32 - ((exact(300) >> (8 * k)) & 0xFF) as i32).abs() <= 1));
    }
}
