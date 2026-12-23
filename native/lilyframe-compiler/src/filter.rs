//! An element's `filter` (Filter Effects 1 §5) as the view draws it, ported from the C# host's `LilyFilters.cs` and FrogUI's
//! `UIColorMatrix` (5e096178): its colour functions (invert, brightness, contrast, grayscale, sepia, saturate,
//! hue-rotate) one matrix, blur() and drop-shadow() steps in their order (d44241af), its opacity() functions its
//! layer's alpha, and what it lists that is not drawn (url()).

/// A colour transform a layer's picture goes through: red, green and blue each a weighted sum of the three plus an
/// offset, on straight colours in 0..1, the result clamped to 0..1; alpha untouched. Rows: red's, green's, blue's (the
/// weights of red, green and blue, then the offset), in single precision as FrogUI's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorMatrix(pub [f32; 12]);

impl ColorMatrix {
    pub const IDENTITY: ColorMatrix = ColorMatrix([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    /// All zeros (C#'s default UIColorMatrix: a step that is no matrix).
    pub const ZERO: ColorMatrix = ColorMatrix([0.0; 12]);

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// A 3×3 matrix on red, green and blue (rows of three), no offset.
    pub fn linear3(m: [f32; 9]) -> ColorMatrix {
        ColorMatrix([m[0], m[1], m[2], 0.0, m[3], m[4], m[5], 0.0, m[6], m[7], m[8], 0.0])
    }

    /// Each channel c to slope · c + intercept (brightness, contrast, invert).
    pub fn linear(slope: f32, intercept: f32) -> ColorMatrix {
        ColorMatrix([slope, 0.0, 0.0, intercept, 0.0, slope, 0.0, intercept, 0.0, 0.0, slope, intercept])
    }

    /// This transform, then `next` (CSS's filter list, left to right).
    pub fn then(&self, next: &ColorMatrix) -> ColorMatrix {
        let [rr, rg, rb, ro, gr, gg, gb, go, br, bg, bb, bo] = self.0;
        let n = &next.0;
        ColorMatrix([
            n[0] * rr + n[1] * gr + n[2] * br,
            n[0] * rg + n[1] * gg + n[2] * bg,
            n[0] * rb + n[1] * gb + n[2] * bb,
            n[0] * ro + n[1] * go + n[2] * bo + n[3],
            n[4] * rr + n[5] * gr + n[6] * br,
            n[4] * rg + n[5] * gg + n[6] * bg,
            n[4] * rb + n[5] * gb + n[6] * bb,
            n[4] * ro + n[5] * go + n[6] * bo + n[7],
            n[8] * rr + n[9] * gr + n[10] * br,
            n[8] * rg + n[9] * gg + n[10] * bg,
            n[8] * rb + n[9] * gb + n[10] * bb,
            n[8] * ro + n[9] * go + n[10] * bo + n[11],
        ])
    }

    /// A straight 0xRRGGBBAA colour through the matrix, its alpha kept.
    pub fn apply(&self, rgba: u32) -> u32 {
        let (r, g, b) = ((rgba >> 24) as f32 / 255.0, ((rgba >> 16) & 0xFF) as f32 / 255.0, ((rgba >> 8) & 0xFF) as f32 / 255.0);
        let m = &self.0;
        let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round_ties_even() as u32;
        channel(m[0] * r + m[1] * g + m[2] * b + m[3]) << 24
            | channel(m[4] * r + m[5] * g + m[6] * b + m[7]) << 16
            | channel(m[8] * r + m[9] * g + m[10] * b + m[11]) << 8
            | (rgba & 0xFF)
    }
}

/// What one step of a filter does (FrogUI's `UIFilterOpKind`; the bundle's FILTER_STEPS kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FilterOpKind {
    /// Colours through a [`ColorMatrix`] (invert, brightness, contrast, grayscale, sepia, saturate, hue-rotate).
    Matrix = 1,
    /// A Gaussian blur of the picture (CSS blur()), its standard deviation in `sigma`.
    Blur = 2,
    /// The picture's alpha blurred, tinted, offset and laid under it (CSS drop-shadow()).
    DropShadow = 3,
    /// A text shadow (CSS text-shadow): as a drop shadow, but without the picture: the layer's picture becomes its
    /// shadows (the text is drawn over them on its own). Text shadows next to one another all shadow the same picture,
    /// stacked, the first on top.
    TextShadow = 4,
    /// The picture given a side: itself, drawn again from where it is to an offset, each time in the shade, and laid over
    /// them (`-unbound-depth()`): what stands above a page that leans shows what it is made of, in its own colours.
    Depth = 5,
    /// The picture, as the steps before made it, is not laid on the page: it is given apart, under a number (`rgba`), to the
    /// program that shows the page (`-unbound-layer()`), which puts it where it wants. Nothing where no program can take it.
    Apart = 6,
}

/// One step of a parsed filter (the C# `LilyFilterStep`): lengths in CSS pixels; a shadow's colour None for currentcolor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterStep {
    pub kind: FilterOpKind,
    pub matrix: ColorMatrix,
    pub sigma: f64,
    pub dx: f64,
    pub dy: f64,
    pub rgba: Option<u32>,
}

/// One step of a node's filter (FrogUI's `UIFilterOp`): single precision, a shadow's colour resolved (straight
/// 0xRRGGBBAA); a blur's and a shadow's `sigma` the Gaussian's standard deviation, not negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterOp {
    pub kind: FilterOpKind,
    pub matrix: ColorMatrix,
    pub sigma: f32,
    pub dx: f32,
    pub dy: f32,
    pub rgba: u32,
}

impl FilterOp {
    pub fn colors(matrix: ColorMatrix) -> FilterOp {
        FilterOp { kind: FilterOpKind::Matrix, matrix, sigma: 0.0, dx: 0.0, dy: 0.0, rgba: 0 }
    }

    pub fn blur(sigma: f32) -> FilterOp {
        FilterOp { kind: FilterOpKind::Blur, matrix: ColorMatrix::ZERO, sigma: sigma.max(0.0), dx: 0.0, dy: 0.0, rgba: 0 }
    }

    pub fn drop_shadow(dx: f32, dy: f32, sigma: f32, rgba: u32) -> FilterOp {
        FilterOp { kind: FilterOpKind::DropShadow, matrix: ColorMatrix::ZERO, sigma: sigma.max(0.0), dx, dy, rgba }
    }

    pub fn text_shadow(dx: f32, dy: f32, sigma: f32, rgba: u32) -> FilterOp {
        FilterOp { kind: FilterOpKind::TextShadow, matrix: ColorMatrix::ZERO, sigma: sigma.max(0.0), dx, dy, rgba }
    }

    /// A side that goes as far as `dx`, `dy`; `light`: how bright it is, 1 as the picture; `alpha`: how much it hides, 1
    /// all of it (less: glass).
    pub fn depth(dx: f32, dy: f32, light: f32, alpha: f32) -> FilterOp {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let l = byte(light);
        FilterOp { kind: FilterOpKind::Depth, matrix: ColorMatrix::ZERO, sigma: 0.0, dx, dy, rgba: l << 24 | l << 16 | l << 8 | byte(alpha) }
    }

    /// Given apart, under `number`.
    pub fn apart(number: u32) -> FilterOp {
        FilterOp { kind: FilterOpKind::Apart, matrix: ColorMatrix::ZERO, sigma: 0.0, dx: 0.0, dy: 0.0, rgba: number }
    }

    /// What reaches past the picture by an offset: a shadow (drop or text), its silhouette tinted and blurred, or a side.
    pub fn is_shadow(&self) -> bool {
        matches!(self.kind, FilterOpKind::DropShadow | FilterOpKind::TextShadow | FilterOpKind::Depth)
    }

    /// A side is made by doubling: how many times, for no gap to show between two of its pictures on a screen of two
    /// pixels a point.
    pub fn doublings(&self) -> usize {
        let far = (self.dx.abs().max(self.dy.abs()) * 2.0).ceil() as u32;
        (32 - far.leading_zeros()).clamp(1, 6) as usize
    }
}

/// A node's filter (FrogUI's `UIFilter`): steps applied left to right, each to the picture the previous one made, as
/// Chromium does. Colour matrices next to one another are one step (their product); an identity matrix and a blur of 0
/// are no step. Empty for a filter that draws nothing but still makes a filtered layer (brightness(1), opacity()).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeFilter {
    pub ops: Vec<FilterOp>,
}

impl NodeFilter {
    pub fn new(ops: impl IntoIterator<Item = FilterOp>) -> NodeFilter {
        let mut merged: Vec<FilterOp> = Vec::new();
        for op in ops {
            if op.kind == FilterOpKind::Matrix {
                if op.matrix.is_identity() {
                    continue;
                }
                if let Some(last) = merged.last()
                    && last.kind == FilterOpKind::Matrix
                {
                    let product = last.matrix.then(&op.matrix);
                    merged.pop();
                    if !product.is_identity() {
                        merged.push(FilterOp::colors(product));
                    }
                    continue;
                }
            } else if op.kind == FilterOpKind::Blur && op.sigma <= 0.0 {
                continue;
            }
            merged.push(op);
        }
        NodeFilter { ops: merged }
    }

    /// The same filter of a picture `s` times larger: its blurs, and how far its shadows fall.
    pub fn scaled(&self, s: f32) -> NodeFilter {
        let op = |op: &FilterOp| FilterOp { sigma: op.sigma * s, dx: op.dx * s, dy: op.dy * s, ..*op };
        NodeFilter { ops: self.ops.iter().map(op).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Whether it only changes colours (no blur, no shadow): then at most one step, a matrix.
    pub fn is_color_only(&self) -> bool {
        self.ops.iter().all(|op| op.kind == FilterOpKind::Matrix)
    }

    /// The number its picture is given apart under, if it is (the last one it names).
    pub fn apart(&self) -> Option<u32> {
        self.ops.iter().rev().find(|op| op.kind == FilterOpKind::Apart).map(|op| op.rgba)
    }

    /// Its colour matrices multiplied, left to right (None when it has none; the identity kept): what a renderer that
    /// cannot blur draws, and the whole filter when `is_color_only`.
    pub fn color_matrix(&self) -> Option<ColorMatrix> {
        let mut m: Option<ColorMatrix> = None;
        for op in self.ops.iter().filter(|op| op.kind == FilterOpKind::Matrix) {
            m = Some(match m {
                Some(before) => before.then(&op.matrix),
                None => op.matrix,
            });
        }
        m
    }

    /// How far, in pixels at `scale` pixels a CSS pixel, its picture can reach past what was drawn (and what was drawn
    /// that far away can reach in): three standard deviations a blur, a shadow's offset too (FrogUI's `UIFilter.Reach`).
    /// The farthest of text shadows next to one another counts (they all shadow the same picture).
    pub fn reach(&self, scale: f32) -> i32 {
        let (mut reach, mut stacked) = (0, 0);
        for (k, op) in self.ops.iter().enumerate() {
            if op.kind == FilterOpKind::Matrix {
                continue;
            }
            let mut own = (3.0 * op.sigma * scale).ceil() as i32;
            if op.is_shadow() {
                own += (op.dx.abs().max(op.dy.abs()) * scale).ceil() as i32;
            }
            if op.kind != FilterOpKind::TextShadow {
                reach += own;
                continue;
            }
            stacked = stacked.max(own);
            if self.ops.get(k + 1).is_none_or(|next| next.kind != FilterOpKind::TextShadow) {
                (reach, stacked) = (reach + stacked, 0);
            }
        }
        reach
    }
}

/// An element's filter (the C# `LilyFilter`, d44241af): its functions left to right, each on the picture the previous
/// one made, as Chromium applies them. Colour functions next to one another are one matrix; blur() a Gaussian blur;
/// drop-shadow() the picture's alpha blurred, tinted, offset and laid under it; its opacity() functions its layer's alpha
/// (they commute with the rest). url() is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// Its steps, left to right (empty when it only fades).
    pub steps: Vec<FilterStep>,
    /// Its opacity() functions multiplied (1 without any).
    pub opacity: f64,
    /// The functions it lists that are not drawn, as the compile report names them.
    pub not_drawn: Option<String>,
    /// Whether it lists a function the view draws (a colour function, blur(), drop-shadow() or opacity()), even one that
    /// changes nothing (brightness(1), blur(0)): its element is then a filtered layer, whose text Edge draws in grayscale.
    pub drawn: bool,
}

impl Filter {
    /// Its colour functions multiplied, left to right (None when there are none, or they leave colours as they are).
    pub fn matrix(&self) -> Option<ColorMatrix> {
        let mut m: Option<ColorMatrix> = None;
        for step in self.steps.iter().filter(|s| s.kind == FilterOpKind::Matrix) {
            m = Some(match m {
                Some(before) => before.then(&step.matrix),
                None => step.matrix,
            });
        }
        m.filter(|m| !m.is_identity())
    }

    /// The filter the view draws (None when it draws nothing but an alpha): a shadow without a colour in
    /// `current_color`, the element's colour.
    pub fn to_filter(&self, current_color: u32) -> Option<NodeFilter> {
        if self.steps.is_empty() {
            return None;
        }
        let filter = NodeFilter::new(self.steps.iter().map(|s| match s.kind {
            FilterOpKind::Matrix => FilterOp::colors(s.matrix),
            FilterOpKind::Blur => FilterOp::blur(s.sigma as f32),
            FilterOpKind::DropShadow | FilterOpKind::TextShadow => {
                FilterOp::drop_shadow(s.dx as f32, s.dy as f32, s.sigma as f32, s.rgba.unwrap_or(current_color))
            }
            FilterOpKind::Apart => FilterOp::apart(s.rgba.unwrap_or(0)),
            FilterOpKind::Depth => FilterOp { rgba: s.rgba.unwrap_or(0xFF), ..FilterOp::depth(s.dx as f32, s.dy as f32, 1.0, 1.0) },
        }));
        (!filter.is_empty()).then_some(filter)
    }

    /// A filter list (lower case, its custom properties substituted; not `none`); None when it is not one (the
    /// declaration is then invalid). Lengths (blur(), drop-shadow()) read by `length`, colours by `color` (Some(None)
    /// for currentcolor); `Filter::parse` reads pixels and zero, and the compiler's colours.
    pub fn parse_with(
        value: &str,
        length: &mut dyn FnMut(&str) -> Option<f64>,
        color: &mut dyn FnMut(&str) -> Option<Option<u32>>,
    ) -> Option<Filter> {
        let (mut steps, mut opacity, mut not_drawn): (Vec<FilterStep>, f64, Vec<String>) = (Vec::new(), 1.0, Vec::new());
        let (mut i, mut functions) = (0usize, 0usize);
        loop {
            while i < value.len() && value[i..].starts_with(char::is_whitespace) {
                i += value[i..].chars().next().map_or(1, char::len_utf8);
            }
            if i == value.len() {
                break;
            }
            let open = value[i..].find('(')? + i;
            let name = value[i..open].trim();
            // Its arguments, to the matching parenthesis (drop-shadow's colour may be rgb(…)).
            let close = matching_parenthesis(value.as_bytes(), open)?;
            let args = value[open + 1..close].trim();
            i = close + 1;
            functions += 1;
            match name {
                "url" => not_drawn.push(format!("filter: {name}()")),
                "blur" => steps.push(blur(args, length)?),
                "drop-shadow" => steps.push(drop_shadow(args, length, color)?),
                "-unbound-depth" => steps.push(depth(args, length)?),
                "-unbound-layer" => steps.push(apart(args)?),
                "opacity" => opacity *= amount(args, true)?,
                _ => push_matrix(&mut steps, color_function(name, args)?),
            }
        }
        if functions == 0 {
            return None;
        }
        steps.retain(|s| !(s.kind == FilterOpKind::Matrix && s.matrix.is_identity() || s.kind == FilterOpKind::Blur && s.sigma == 0.0));
        let drawn = functions > not_drawn.len();
        let distinct = distinct(not_drawn);
        Some(Filter { steps, opacity, not_drawn: (!distinct.is_empty()).then(|| distinct.join(", ")), drawn })
    }

    /// A filter list with lengths in pixels and zero only, colours as the compiler reads them.
    pub fn parse(value: &str) -> Option<Filter> {
        Filter::parse_with(value, &mut pixels_only, &mut |token| crate::compiler::paint::try_color(token))
    }
}

/// Where the parenthesis open at `open` closes; None when it does not.
pub(crate) fn matching_parenthesis(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (k, &c) in b.iter().enumerate().skip(open) {
        if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// blur(<length>?): its standard deviation, 0 when left out; not negative, no percentage.
fn blur(args: &str, length: &mut dyn FnMut(&str) -> Option<f64>) -> Option<FilterStep> {
    let mut sigma = 0.0;
    if !args.is_empty() {
        let px = length(args)?;
        if px < 0.0 || px.is_nan() {
            return None;
        }
        sigma = px;
    }
    Some(FilterStep { kind: FilterOpKind::Blur, matrix: ColorMatrix::ZERO, sigma, dx: 0.0, dy: 0.0, rgba: None })
}

/// A colour function's matrix (invert(), brightness(), contrast(), grayscale(), sepia(), saturate(), hue-rotate());
/// None for another name or arguments it does not take.
fn color_function(name: &str, args: &str) -> Option<ColorMatrix> {
    Some(match name {
        "invert" => {
            let a = amount(args, true)?;
            ColorMatrix::linear((1.0 - 2.0 * a) as f32, a as f32)
        }
        "brightness" => ColorMatrix::linear(amount(args, false)? as f32, 0.0),
        "contrast" => {
            let a = amount(args, false)?;
            ColorMatrix::linear(a as f32, (0.5 - 0.5 * a) as f32)
        }
        "grayscale" => grayscale(amount(args, true)?),
        "sepia" => sepia(amount(args, true)?),
        "saturate" => saturate(amount(args, false)?),
        "hue-rotate" => hue_rotate(angle(args)?),
        _ => return None,
    })
}

/// A colour function's matrix added: next to the previous colour function, one matrix (clamped once, at the end).
fn push_matrix(steps: &mut Vec<FilterStep>, step: ColorMatrix) {
    match steps.last_mut() {
        Some(last) if last.kind == FilterOpKind::Matrix => last.matrix = last.matrix.then(&step),
        _ => steps.push(FilterStep { kind: FilterOpKind::Matrix, matrix: step, sigma: 0.0, dx: 0.0, dy: 0.0, rgba: None }),
    }
}

/// Each name once, in the order first listed (LINQ's Distinct).
fn distinct(names: Vec<String>) -> Vec<String> {
    let mut distinct: Vec<String> = Vec::new();
    for n in names {
        if !distinct.contains(&n) {
            distinct.push(n);
        }
    }
    distinct
}

/// drop-shadow(<color>? && <length>{2,3}): its offset, its standard deviation (not negative, 0 when left out), its colour
/// (currentcolor when left out). Filter Effects 1 §13: as box-shadow, the optional third length the standard deviation.
fn drop_shadow(
    args: &str,
    length: &mut dyn FnMut(&str) -> Option<f64>,
    color: &mut dyn FnMut(&str) -> Option<Option<u32>>,
) -> Option<FilterStep> {
    let mut lengths: Vec<f64> = Vec::new();
    let mut rgba: Option<u32> = None;
    let mut colored = false;
    // The lengths run together: the colour before them all or after them all.
    let mut lengths_before_color = 0;
    for token in shadow_tokens(args) {
        if let Some(px) = length(&token) {
            if colored && lengths_before_color > 0 {
                return None;
            }
            lengths.push(px);
            continue;
        }
        if colored {
            return None;
        }
        if token == "currentcolor" {
            rgba = None;
        } else {
            rgba = color(&token)?;
        }
        (colored, lengths_before_color) = (true, lengths.len());
    }
    if lengths.len() < 2 || lengths.len() > 3 || lengths.len() == 3 && (lengths[2] < 0.0 || lengths[2].is_nan()) {
        return None;
    }
    let sigma = if lengths.len() == 3 { lengths[2] } else { 0.0 };
    Some(FilterStep { kind: FilterOpKind::DropShadow, matrix: ColorMatrix::ZERO, sigma, dx: lengths[0], dy: lengths[1], rgba })
}

/// -unbound-depth(<length>{2} <number>{0,2}): how far its side goes, how bright it is (0 to 1, 0.75 when left out), and how
/// much it hides of what is under it (0 to 1, 1 when left out).
fn depth(args: &str, length: &mut dyn FnMut(&str) -> Option<f64>) -> Option<FilterStep> {
    let tokens = shadow_tokens(args);
    if tokens.len() < 2 || tokens.len() > 4 {
        return None;
    }
    let (dx, dy) = (length(&tokens[0])?, length(&tokens[1])?);
    let part = |n: usize, usual: f64| tokens.get(n).map_or(Some(usual), |t| crate::number::parse_double(t)).filter(|v| (0.0..=1.0).contains(v));
    let made = FilterOp::depth(dx as f32, dy as f32, part(2, 0.75)? as f32, part(3, 1.0)? as f32);
    Some(FilterStep { kind: FilterOpKind::Depth, matrix: ColorMatrix::ZERO, sigma: 0.0, dx, dy, rgba: Some(made.rgba) })
}

/// -unbound-layer(<number>): given apart under this number, a whole one from 1 to 65535.
fn apart(args: &str) -> Option<FilterStep> {
    let number = args.parse::<u16>().ok().filter(|n| *n > 0 && args.bytes().all(|b| b.is_ascii_digit()))?;
    Some(FilterStep { kind: FilterOpKind::Apart, matrix: ColorMatrix::ZERO, sigma: 0.0, dx: 0.0, dy: 0.0, rgba: Some(number.into()) })
}

/// Lengths without a compiler: pixels and zero.
fn pixels_only(token: &str) -> Option<f64> {
    if matches!(token, "0" | "+0" | "-0") {
        return Some(0.0);
    }
    crate::number::parse_double(token.strip_suffix("px")?)
}

/// Whitespace-separated tokens, a parenthesised group (rgba(0, 0, 0, .5)) kept whole (the C# filter's `Tokens`).
fn shadow_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let (mut depth, mut start): (i32, Option<usize>) = (0, None);
    for (k, ch) in value.char_indices().chain(std::iter::once((value.len(), ' '))) {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        }
        if ch.is_whitespace() && depth <= 0 {
            if let Some(s) = start.take() {
                tokens.push(value[s..k].to_string());
            }
        } else if start.is_none() {
            start = Some(k);
        }
    }
    tokens
}

// An amount: a number or a percentage, 1 when left out; None when negative or not one. Those of invert, grayscale,
// sepia and opacity are clamped to 1 (Filter Effects 1 §13).
fn amount(text: &str, clamp: bool) -> Option<f64> {
    if text.is_empty() {
        return Some(1.0);
    }
    let percent = text.ends_with('%');
    let mut v = crate::number::parse_double(if percent { &text[..text.len() - 1] } else { text })?;
    if v < 0.0 || !v.is_finite() {
        return None;
    }
    if percent {
        v /= 100.0;
    }
    Some(if clamp { v.min(1.0) } else { v })
}

// hue-rotate's angle in degrees: deg, grad, rad, turn, or a unitless zero; 0 when left out.
fn angle(text: &str) -> Option<f64> {
    if text.is_empty() {
        return Some(0.0);
    }
    let (unit, scale) = if text.ends_with("deg") {
        ("deg", 1.0)
    } else if text.ends_with("grad") {
        ("grad", 0.9)
    } else if text.ends_with("rad") {
        ("rad", 180.0 / std::f64::consts::PI)
    } else if text.ends_with("turn") {
        ("turn", 360.0)
    } else {
        ("", 0.0)
    };
    let v = crate::number::parse_double(&text[..text.len() - unit.len()])?;
    if unit.is_empty() {
        return (v == 0.0).then_some(0.0);
    }
    Some(v * scale)
}

// Filter Effects 1 §13's matrices (the ones Chromium builds: cc's render_surface_filters).
fn grayscale(amount: f64) -> ColorMatrix {
    let k = (1.0 - amount) as f32;
    ColorMatrix::linear3([
        0.2126 + 0.7874 * k, 0.7152 - 0.7152 * k, 0.0722 - 0.0722 * k,
        0.2126 - 0.2126 * k, 0.7152 + 0.2848 * k, 0.0722 - 0.0722 * k,
        0.2126 - 0.2126 * k, 0.7152 - 0.7152 * k, 0.0722 + 0.9278 * k,
    ])
}

fn sepia(amount: f64) -> ColorMatrix {
    let k = (1.0 - amount) as f32;
    ColorMatrix::linear3([
        0.393 + 0.607 * k, 0.769 - 0.769 * k, 0.189 - 0.189 * k,
        0.349 - 0.349 * k, 0.686 + 0.314 * k, 0.168 - 0.168 * k,
        0.272 - 0.272 * k, 0.534 - 0.534 * k, 0.131 + 0.869 * k,
    ])
}

fn saturate(amount: f64) -> ColorMatrix {
    let s = amount as f32;
    ColorMatrix::linear3([
        0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s,
        0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s,
        0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s,
    ])
}

fn hue_rotate(degrees: f64) -> ColorMatrix {
    let radians = degrees * std::f64::consts::PI / 180.0;
    let (cos, sin) = (radians.cos() as f32, radians.sin() as f32);
    ColorMatrix::linear3([
        0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928,
        0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.140, 0.072 - cos * 0.072 - sin * 0.283,
        0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u32, g: u32, b: u32) -> u32 {
        r << 24 | g << 16 | b << 8 | 0xFF
    }

    // The C# host's FilterTests (5e096178, d44241af, e7a4bfaa), the parser's cases.
    #[test]
    fn the_colour_functions_are_one_matrix_in_their_order() {
        let invert = Filter::parse("invert(1)").unwrap();
        assert_eq!(invert.matrix().unwrap().apply(rgb(0, 100, 255)), rgb(255, 155, 0));
        assert_eq!(invert.opacity, 1.0);
        // Bootstrap's --bs-btn-close-white-filter: a dark cross made white.
        let white = Filter::parse("invert(1) grayscale(100%) brightness(200%)").unwrap();
        assert_eq!(white.matrix().unwrap().apply(rgb(0, 0, 0)), rgb(255, 255, 255));
        // Amounts over 100% clamped where the function says so (invert), kept where it does not (brightness).
        assert_eq!(Filter::parse("invert(1)").unwrap().matrix(), Filter::parse("invert(250%)").unwrap().matrix());
        assert_eq!(Filter::parse("brightness(3)").unwrap().matrix().unwrap().apply(rgb(50, 50, 50)), rgb(150, 150, 150));
        // Left out, an amount is 1 (hue-rotate's angle 0).
        assert_eq!(Filter::parse("grayscale(1)").unwrap().matrix(), Filter::parse("grayscale()").unwrap().matrix());
        assert_eq!(Filter::parse("hue-rotate()").unwrap().matrix(), None);
        // A half turn of hue: red goes towards cyan.
        let turned = Filter::parse("hue-rotate(0.5turn)").unwrap().matrix().unwrap().apply(rgb(255, 0, 0));
        assert!(turned >> 24 < 60 && (turned >> 16) & 0xFF > 80 && (turned >> 8) & 0xFF > 80, "{turned:08x}");
        assert_eq!(Filter::parse("hue-rotate(180deg)").unwrap().matrix(), Filter::parse("hue-rotate(0.5turn)").unwrap().matrix());
    }

    #[test]
    fn opacity_is_an_alpha_blur_and_shadow_are_steps_and_url_is_not_drawn() {
        let f = Filter::parse("opacity(50%) blur(2px) opacity(0.5) drop-shadow(0 0 2px rgb(0 0 0 / 50%))").unwrap();
        assert!((f.opacity - 0.25).abs() < 1e-6);
        assert_eq!(f.matrix(), None);
        assert_eq!(f.not_drawn, None);
        let kinds: Vec<_> = f.steps.iter().map(|s| (s.kind, s.sigma, s.rgba)).collect();
        assert_eq!(kinds, [(FilterOpKind::Blur, 2.0, None), (FilterOpKind::DropShadow, 2.0, Some(0x00000080))]);
        assert_eq!(Filter::parse("url(#glow) invert(1)").unwrap().not_drawn.as_deref(), Some("filter: url()"));
    }

    #[test]
    fn the_steps_keep_their_order_and_colour_functions_together_are_one() {
        let f = Filter::parse("blur(2px) invert(1) drop-shadow(red 1px 2px) grayscale(1) sepia(1) blur(0)").unwrap();
        let kinds: Vec<_> = f.steps.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [FilterOpKind::Blur, FilterOpKind::Matrix, FilterOpKind::DropShadow, FilterOpKind::Matrix]);
        // The colour after the lengths or before them; no standard deviation is 0; currentcolor is the element's.
        let shadow = f.steps[2];
        assert_eq!((shadow.dx, shadow.dy, shadow.sigma, shadow.rgba), (1.0, 2.0, 0.0, Some(0xFF0000FF)));
        assert_eq!(f.steps[2], Filter::parse("drop-shadow(1px 2px red)").unwrap().steps[0]);
        // A side: how far, how bright; it reaches as far as it goes, and is doubled until no gap shows.
        let side = Filter::parse("-unbound-depth(-6px 3px 0.5) drop-shadow(0 2px 1px)").unwrap().to_filter(0xFF).unwrap();
        assert_eq!(side.ops[0], FilterOp::depth(-6.0, 3.0, 0.5, 1.0));
        assert_eq!((side.ops[0].rgba, side.ops[0].doublings(), side.reach(2.0)), (0x808080FF, 4, 12 + 10));
        assert_eq!(Filter::parse("-unbound-depth(1px 1px)").unwrap().steps[0].rgba, Some(0xBFBFBFFF));
        assert_eq!(Filter::parse("-unbound-depth(1px 1px 1 0.5)").unwrap().steps[0].rgba, Some(0xFFFFFF80));
        for wrong in ["-unbound-depth(1px)", "-unbound-depth(1px 1px 2)", "-unbound-depth(1px 1px 1 -1)", "-unbound-depth(1px 1px 1 1 1)", "-unbound-depth(1px 1px 1px)"] {
            assert_eq!(Filter::parse(wrong), None, "{wrong}");
        }
        // Given apart: under a number, after what else is done to it; it reaches no farther, and is more than colours.
        let apart = Filter::parse("blur(1px) -unbound-layer(12)").unwrap().to_filter(0xFF).unwrap();
        assert_eq!((apart.apart(), apart.reach(1.0), apart.ops.len()), (Some(12), 3, 2));
        assert!(!Filter::parse("-unbound-layer(1)").unwrap().to_filter(0xFF).unwrap().is_color_only());
        assert_eq!(side.apart(), None);
        for wrong in ["-unbound-layer()", "-unbound-layer(0)", "-unbound-layer(1.5)", "-unbound-layer(+1)", "-unbound-layer(65536)", "-unbound-layer(a)"] {
            assert_eq!(Filter::parse(wrong), None, "{wrong}");
        }
        let drawn = Filter::parse("drop-shadow(1px 2px 3px)").unwrap().to_filter(0x336699FF).unwrap();
        assert_eq!(drawn.ops[0], FilterOp::drop_shadow(1.0, 2.0, 3.0, 0x336699FF));
        // Colours only: one matrix step, the whole filter its colour matrix.
        assert!(Filter::parse("invert(1) grayscale(1)").unwrap().to_filter(0).unwrap().is_color_only());
        assert_eq!(Filter::parse("blur(0) opacity(0.5)").unwrap().to_filter(0), None);
    }

    #[test]
    fn a_value_that_is_not_a_filter_list_is_invalid() {
        for value in [
            "invert(-1)", "brightness(2px)", "sparkle(1)", "invert(1", "hue-rotate(30)", "blur(-1px)", "blur(10%)", "blur(2)",
            "drop-shadow(1px)", "drop-shadow(1px red 2px)", "drop-shadow(1px 2px -3px)", "drop-shadow(1px 2px 3px 4px)",
            "drop-shadow(red blue 1px 2px)",
        ] {
            assert_eq!(Filter::parse(value), None, "{value}");
        }
    }

    #[test]
    fn a_filter_that_changes_no_colour_still_draws() {
        assert!(Filter::parse("brightness(1)").unwrap().drawn);
        assert!(Filter::parse("blur(2px)").unwrap().drawn);
        assert!(!Filter::parse("url(#nothing)").unwrap().drawn);
    }
}
