//! The pictures a page has for each density of screen: `image-set()` (CSS Images 4 §2.3), its picture for the screen's in
//! its place before a value is read. (An img's srcset: `Compilation::pick`.)

use super::Compilation;
use super::paint::{split_top_level, tokens, url};
use std::collections::HashSet;

impl Compilation {
    /// `value` with each of its `image-set()`s given up for the picture it has for the screen: of those of a type drawn
    /// here, the least dense at least as dense as the screen, else the densest (Blink's `CSSImageSetValue`); `none`
    /// without one. A picture of another density than 1 is as many times smaller than its file (`density_of`).
    pub(crate) fn pick_image_sets(&mut self, value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut rest = value;
        while let Some((start, open)) = image_set(rest) {
            let Some(end) = closing(&rest[open..]) else { break };
            out.push_str(&rest[..start]);
            out.push_str(&self.picture_of_set(&rest[open..open + end]).unwrap_or_else(|| "none".into()));
            rest = &rest[open + end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn picture_of_set(&mut self, options: &str) -> Option<String> {
        let mut found: Vec<(f64, String)> = Vec::new();
        for option in split_top_level(options, ',') {
            let (mut picture, mut density, mut drawn) = (None, 1.0, true);
            for part in tokens(&option) {
                let lower = part.to_ascii_lowercase();
                if let Some(kind) = lower.strip_prefix("type(").and_then(|t| t.strip_suffix(')')) {
                    drawn = self.draws(kind.trim().trim_matches(['"', '\'']));
                } else if part.starts_with(['"', '\'']) {
                    picture = Some(format!("url({part})"));
                } else if lower.contains('(') {
                    picture = Some(part);
                } else {
                    density = crate::cascade::dppx(&lower)?;
                }
            }
            if drawn && density > 0.0 {
                found.push((density, picture?));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let screen = if found.len() > 1 { self.cascade.ratio() } else { 1.0 };
        let at = found.iter().position(|(density, _)| *density >= screen).unwrap_or(found.len().saturating_sub(1));
        let (density, picture) = found.into_iter().nth(at)?;
        if let Some(address) = url(&picture, &mut HashSet::new()) {
            if density == 1.0 { self.densities.remove(&address) } else { self.densities.insert(address, density) };
        }
        Some(picture)
    }

    /// Whether a picture of this type (`image/png`) is drawn: a picture's `<source type>` and `image-set()`'s `type()`.
    pub(crate) fn draws(&self, kind: &str) -> bool {
        let here = self.options.site.is_some();
        match kind {
            "image/webp" => here && super::compute::WEBP_HERE,
            "image/avif" => here && super::compute::AVIF_HERE,
            "image/jxl" | "image/heic" => false,
            _ => true,
        }
    }

    /// How many times smaller than its file an `image-set()`'s picture is; an SVG has its own size at any density (CSS
    /// Images 4 §2.3; Chromium 152, WPT css-images `image-set-resolution-svg`).
    pub(crate) fn density_of(&self, address: &str) -> f64 {
        let Some(&density) = self.densities.get(address) else { return 1.0 };
        let file = self.options.site.as_ref().and(self.options.resolve_image.as_ref()).and_then(|r| r(address));
        if file.is_some_and(|file| crate::site::svg_sides(&file).is_some()) { 1.0 } else { density }
    }

    /// A background layer's size when its picture came of an `image-set()` for another density than 1 and takes its own
    /// (`auto`): its file's divided by it.
    pub(crate) fn size_at_density(&self, layer: &str, size: String) -> String {
        if self.densities.is_empty() || !matches!(size.trim(), "auto" | "auto auto") {
            return size;
        }
        let Some(address) = url(layer, &mut HashSet::new()) else { return size };
        let density = self.density_of(&address);
        if density == 1.0 {
            return size;
        }
        match self.options.image_size.as_ref().and_then(|f| f(&address)) {
            Some((w, h)) if w > 0.0 && h > 0.0 => format!("{}px {}px", crate::values::format(w / density), crate::values::format(h / density)),
            _ => size,
        }
    }
}

/// Where the first `image-set(` or `-webkit-image-set(` outside a string starts, and where its arguments do.
fn image_set(value: &str) -> Option<(usize, usize)> {
    const NAME: &str = "image-set(";
    let b = value.as_bytes();
    let mut quote = None;
    for (i, &c) in b.iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if b.len() - i >= NAME.len() && b[i..i + NAME.len()].eq_ignore_ascii_case(NAME.as_bytes()) => {
                let prefixed = i >= 8 && b[i - 8..i].eq_ignore_ascii_case(b"-webkit-");
                return Some((if prefixed { i - 8 } else { i }, i + NAME.len()));
            }
            None => {}
        }
    }
    None
}

/// Where the bracket opened before `value` is closed.
fn closing(value: &str) -> Option<usize> {
    let (mut depth, mut quote) = (0, None);
    for (i, c) in value.bytes().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => depth += 1,
                b')' if depth == 0 => return Some(i),
                b')' => depth -= 1,
                _ => {}
            },
        }
    }
    None
}
