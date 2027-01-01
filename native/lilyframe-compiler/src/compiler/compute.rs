//! `Compilation.Compute` and the replaced elements, faces and pseudo-element readers around it (the C#
//! `HtmlCssCompiler.cs`, from `FieldText` to `LogicalBorder`).

mod svg_motion;
pub mod svg_values;

use super::build::{is_toggle, option_texts, FILL_MARKER};
use super::Compilation;
use crate::atom::Atom;
use crate::cascade::{Cascaded, OfPseudo, Own, Sheets};
use crate::computed::{CompiledScrollbar, Computed, CustomProperties, BLACK};
use crate::css_parser::Declaration;
use crate::html::{ElementId, DOCUMENT};
use crate::node::{Image, NodeId};
use crate::number::parse_double;
use crate::ui::*;
use crate::validity::WIDE_KEYWORDS;
use crate::values::{font_shorthand, px};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The faces a family's weights are named by (as Windows names them: "segoe ui semibold"), and their weights.
const WEIGHT_NAMES: &[(&str, i32)] = &[
    ("thin", 100),
    ("hairline", 100),
    ("extralight", 200),
    ("ultralight", 200),
    ("light", 300),
    ("semilight", 350),
    ("", 400),
    ("regular", 400),
    ("medium", 500),
    ("semibold", 600),
    ("demibold", 600),
    ("bold", 700),
    ("extrabold", 800),
    ("ultrabold", 800),
    ("black", 900),
    ("heavy", 900),
    // (A site's face whose name would be another of its families: `add_site_faces`.)
    ("w100", 100),
    ("w200", 200),
    ("w300", 300),
    ("w500", 500),
    ("w600", 600),
    ("w700", 700),
    ("w800", 800),
    ("w900", 900),
];

/// A box on the baseline of its line put so that its content box's bottom less `above` is there, not its margin box's. (On
/// a turned line it is left as it is.)
fn stand_on_content(s: &mut UiStyle, above: f64) {
    if s.vertical_align == UiVerticalAlign::Baseline && !super::build::is_turned(s) {
        let below = super::build::points(s.margin.bottom) + s.border.bottom + super::build::points(s.padding.bottom) + above;
        if below != 0.0 {
            s.set_vertical_align(UiVerticalAlign::Length, -below);
        }
    }
}

/// A combining mark of the accents' block.
fn is_accent(c: char) -> bool {
    ('\u{300}'..='\u{36F}').contains(&c)
}

/// The runs of a text's fallback with each letter and the accents on it in one face: the letter's, or the text's own (None)
/// when that has not all of them, as Chromium 152 shapes a cluster in one font (WPT css-counter-styles
/// `counter-armenian-range`: an Armenian letter under a circumflex its font lacks). Letters that may be one character with
/// their accent, Cyrillic ones the last, stay as they are.
fn whole_clusters(parts: Vec<(String, Option<String>)>) -> Vec<(String, Option<String>)> {
    let letters: Vec<(char, Option<&str>)> = parts.iter().flat_map(|(part, face)| part.chars().map(move |c| (c, face.as_deref()))).collect();
    let mut whole: Vec<(String, Option<String>)> = Vec::new();
    let mut from = 0;
    while from < letters.len() {
        let accents = letters[from + 1..].iter().take_while(|(c, _)| is_accent(*c)).count();
        let (letter, face) = letters[from];
        let torn = accents > 0
            && letter >= '\u{530}'
            && face.is_some_and(|face| {
                let font = crate::site::face_font(face);
                letters[from + 1..=from + accents].iter().any(|(c, _)| font.as_ref().is_none_or(|font| !font.has(*c as u32)))
            });
        for &(c, own) in &letters[from..=from + accents] {
            let face = if letter < '\u{530}' { own } else { face.filter(|_| !torn) };
            match whole.last_mut() {
                Some(last) if last.1.as_deref() == face => last.0.push(c),
                _ => whole.push((c.to_string(), face.map(str::to_string))),
            }
        }
        from += accents + 1;
    }
    whole
}

/// Whether `face` is named as one of `family`'s: the family's own name, or with a weight's, italic or not.
pub(super) fn is_weight_of(face: &str, family: &str) -> bool {
    let Some(rest) = face.strip_prefix(family) else { return false };
    let rest = rest.strip_suffix(" italic").unwrap_or(rest);
    rest.is_empty() || rest.strip_prefix(' ').is_some_and(|name| WEIGHT_NAMES.iter().any(|w| !w.0.is_empty() && w.0 == name))
}

impl Compilation {
    /// The text a field shows: its value or placeholder, not part of the page's selection.
    pub(crate) fn field_text(&mut self, node: NodeId, c: &Computed) -> NodeId {
        let field = self.tree[node].field.clone().unwrap();
        let mut text = c.clone();
        let multiline = field.kind == crate::node::FieldKind::TextArea;
        text.white_space = if multiline { "pre-wrap".into() } else { "pre".into() };
        // A single-line editor centres the font's ink in its available box.
        // Rounding both a custom line box and its inner leading moves odd-sized
        // fonts up a pixel. An auto-height field still needs the declared line box.
        if !multiline && (super::build::field_line(c).is_none() || super::build::block_size(&mut self.tree[node].style).unit != UiLengthUnit::Auto) {
            text.line_height_kind = crate::computed::LineHeightKind::Normal;
            text.line_height = 0.0;
        }
        text.color = if field.shows_placeholder() { field.placeholder_rgba } else { field.value_rgba };
        text.visible = true;
        text.opacity = 1.0;
        text.inherited_opacity = 1.0;
        text.selectable = false;
        let leaf = self.text_leaf_split(&field.shown(), &text, false);
        self.tree[leaf].style.shrink = 0.0;
        self.tree[node].field.as_mut().unwrap().leaf = Some(leaf);
        leaf
    }

    /// Best effort: a replaced element as an empty box; an image of its natural size (see the C# `Replaced`).
    pub(crate) fn replaced(&mut self, element: ElementId, s: &mut UiStyle, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        let tag = self.dom[element].tag.clone();
        if tag == "br" {
            (s.width, s.height) = (UiLength::Percent(100.0), UiLength::Zero);
        }
        if tag == "select" && super::build::is_list_box(&self.dom, element) {
            // The list's intrinsic dimensions depend on the computed style of each row.
            // Finish them once, as the rows are built.
            return None;
        }
        if tag == "select" {
            // Removing the native arrow still leaves a vertically centred caption.
            if matches!(s.display, UiDisplay::InlineBlock | UiDisplay::Block) {
                s.display = if s.display == UiDisplay::InlineBlock { UiDisplay::InlineFlex } else { UiDisplay::Flex };
                super::finish::inline_box_only(s);
                s.direction = UiFlexDirection::Row;
                s.align_items = UiAlign(UiAlign::Center.0 | UiAlign::Safe.0);
            }
            // The caption and arrow are inside the native control, in addition
            // to the author's padding. Keep percentage padding responsive.
            if c.appearance != "none" {
                let add = |v: UiLength, extra: f64| match v.unit {
                    UiLengthUnit::Percent => UiLength::Calc(extra as f32, v.value as f32),
                    UiLengthUnit::Calc => UiLength::Calc((extra + v.value) as f32, v.calc_percent()),
                    // (No room for the addition in a clamp(): it stays the author's.)
                    UiLengthUnit::Clamp => v,
                    UiLengthUnit::Min | UiLengthUnit::Max => {
                        let ((px, limit), extra) = (v.bounds().unwrap(), extra as f32);
                        let of = if v.unit == UiLengthUnit::Min { UiLength::Min } else { UiLength::Max };
                        of(px + extra, v.calc_percent(), limit + extra)
                    }
                    _ => UiLength::Points(extra + super::build::points(v)),
                };
                let z = c.zoom as f64;
                let (before, after, over) = self.menu_room(z);
                // (At its line's start and end, whichever way the line goes.)
                let (mut start, mut end) = if (c.direction == "rtl") != (s.writing_mode == UiWritingMode::SidewaysLr) { (after, before) } else { (before, after) };
                let (mut above, mut below) = (over, over);
                let turned = super::build::is_turned(s);
                // (A `contain-intrinsic-size` is of all that is inside the author's padding, this room too: Chromium 152.)
                let axes = [
                    (UiContain::InlineSize, &mut s.contain_intrinsic_width, &mut start, &mut end),
                    (UiContain::BlockSize, &mut s.contain_intrinsic_height, &mut above, &mut below),
                ];
                for (axis, size, first, last) in axes {
                    if !turned && s.contain.has(axis) && size.unit == UiLengthUnit::Points {
                        let given = super::build::points(*size).max(0.0);
                        *first = first.min(given);
                        *last = last.min(given - *first);
                        *size = UiLength::Points(given - *first - *last);
                    }
                }
                let UiEdgeLengths { left, top, right, bottom } = &mut s.padding;
                let [first, last, over, under] = if turned { [top, bottom, left, right] } else { [left, right, top, bottom] };
                for (side, extra) in [(first, start), (last, end), (over, above), (under, below)] {
                    *side = add(*side, extra);
                }
            }
            let face = self.face_of(c);
            // (Size containment: as if it had no option.)
            let widest = if s.contain.has(UiContain::InlineSize) {
                0.0
            } else {
                option_texts(&self.dom, element)
                    .iter()
                    .map(|t| self.options.text_width.as_ref().and_then(|tw| tw(&face, c.font_size, t)).unwrap_or(0.0))
                    .fold(0.0, f64::max)
            };
            // The native control is one line of its font high, whatever its caption.
            let line = (c.appearance != "none").then(|| crate::site::caption_height(&face, c.font_size).unwrap_or_else(|| self.list_line_height(c)));
            let scale = lilyframe_truetype::screen_scale();
            // (`field-sizing: content`: as wide as the option it shows, its caption's text.)
            let contained = s.contain;
            super::build::intrinsic_size(s, (widest * scale - 1e-4).ceil() / scale, line);
            if c.field_sizing && !contained.has(UiContain::InlineSize) && !super::build::is_turned(s) {
                s.contain = UiContain(s.contain.0 & !UiContain::InlineSize.0);
            }
            return None;
        }
        let input = super::build::input_type(&self.dom, element);
        if input.as_deref() == Some("range") {
            // Chromium's slider: 129 by 16 where CSS gives no size (Edge 158), its 2 px margins from the sheet.
            super::build::intrinsic_size(s, 129.0 * c.zoom as f64, Some(16.0 * c.zoom as f64));
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            // Its baseline is its border box's bottom: baseline_flags' LF_UI_BASELINE_EDGE_BORDER (document ABI 47, Blink
            // RangeInputType::AdjustStyle, kBorderBox). Before that flag, a vertical-align of minus its margin, border and
            // padding below stood for it; with both, the slider sat 2 px low and its line came 2 px short
            // (range-input-appearance-*-horizontal*, measured by the core session on 27/11).
            return None;
        }
        if tag == "progress" || tag == "meter" {
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            return None;
        }
        if input.as_deref() == Some("color") {
            // Its baseline is its swatch wrapper's content bottom: 4 px above its own content box's (Edge 158); on a turned
            // line it has none, and its middle stands for it.
            stand_on_content(s, 4.0);
            return None;
        }
        if is_toggle(&self.dom, element).is_some() {
            // (Blink's LayoutTheme::AdjustCheckboxStyle: no padding nor border.)
            let plain = UiStyle::initial();
            (s.padding, s.border) = (plain.padding, plain.border);
            super::build::intrinsic_size(s, 13.0 * c.zoom as f64, Some(13.0 * c.zoom as f64));
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            return None;
        }
        if tag == "canvas" {
            let e = &self.dom[element];
            // (A view transition's picture is as large as what it shows, a part of a pixel too.)
            let whole = e.tree != crate::html::VIEW_TRANSITION_TREE;
            let side = |name: &str| if whole { self.pixels(e.attr(name).map(str::trim)).map(f64::from) } else { e.attr(name).and_then(|v| v.parse().ok()) };
            let (width, height) = (side("width").unwrap_or(300.0), side("height").unwrap_or(150.0));
            let [_, _, width, height] = shown_part(c, width, height);
            self.natural(s, width, height);
            self.hinted_ratio(s, element, c);
            // (A fill for the host to draw its pixels in, where the page paints it.)
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            return None;
        }
        if tag == "svg" {
            let drawn = self.inline_svg(element, c);
            if drawn.is_some() && s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            let absolute = |this: &Compilation, name: &str| -> Option<f64> {
                let v = this.dom[element].attr(name)?.trim().to_string();
                if v.ends_with('%') {
                    return None;
                }
                // A length with its unit (`svg_dimension`), in pixels: em and rem by the fonts' sizes, the absolute units
                // by CSS's ratios; another relative one (ex, ch, the viewport's) is not a natural size known here.
                let d = super::hints::svg_dimension(Some(&v))?;
                let end = d.bytes().take_while(|&b| b.is_ascii_digit() || b == b'.').count();
                let n = parse_double(&d[..end])?;
                let px = match &d[end..] {
                    "px" => n,
                    "em" => n * c.font_size,
                    "rem" => n * this.root_font_size,
                    "pt" => n * 96.0 / 72.0,
                    "pc" => n * 16.0,
                    "in" => n * 96.0,
                    "cm" => n * 96.0 / 2.54,
                    "mm" => n * 96.0 / 25.4,
                    "q" => n * 96.0 / 101.6,
                    _ => return None,
                };
                Some(px)
            };
            let width = absolute(self, "width");
            let height = absolute(self, "height");
            let ratio = match (width, height) {
                (Some(w), Some(h)) if w > 0.0 && h > 0.0 => w / h,
                _ => view_box_ratio(self.dom[element].attr("viewbox")),
            };
            self.svg_natural(s, c, width, height, ratio);
            return drawn;
        }
        if let Some(shown) = super::build::shown_by_content(&self.dom, &self.options, element, c) {
            let density = self.density_of(shown);
            match self.natural_of(shown, density, c) {
                Some(Natural { stretched, .. }) if stretched > 0.0 => self.svg_natural(s, c, None, None, stretched),
                Some(Natural { width, height, ratio: true, .. }) => self.natural(s, width, height),
                Some(Natural { width, height, .. }) => self.natural = Some((width, height)),
                None => self.natural = Some((0.0, 0.0)),
            }
            let mut image = Image::new(&self.drawn_from(self.options.resolve_image.as_ref().and_then(|r| r(shown))?, c));
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            (image.size, image.position) = object_fit(c);
            image.repeat = "no-repeat".into();
            image.alpha = if c.shows_contents() { c.group_opacity() } else { 0.0 };
            return Some(image);
        }
        if tag == "object" || tag == "embed" && !super::build::is_image_embed(&self.dom, element) {
            let data = self.dom[element].attr(if tag == "object" { "data" } else { "src" }).unwrap_or("").to_string();
            let shown = self.options.resolve_image.as_ref().filter(|_| !data.trim().is_empty()).and_then(|r| r(&data));
            // An SVG is a document of its own, whose sides and ratio count one by one; an image is as an img's; another
            // document, a plugin or nothing has the default object size and no ratio.
            if let Some(sides) = shown.as_deref().filter(|_| self.options.site.is_some()).and_then(crate::site::svg_sides) {
                self.svg_natural(s, c, sides.width, sides.height, sides.ratio.unwrap_or(0.0));
            } else if let Some((w, h)) = self.object_size(element) {
                let [_, _, w, h] = shown_part(c, w, h);
                self.natural(s, w, h);
            } else {
                self.natural = Some(DEFAULT_OBJECT_SIZE);
                return None;
            }
            let shown = shown?;
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            let mut image = Image::new(&shown);
            image.size = "100% 100%".into();
            image.repeat = "no-repeat".into();
            image.alpha = if c.shows_contents() { c.group_opacity() } else { 0.0 };
            return Some(image);
        }
        if tag != "img" && input.as_deref() != Some("image") && !super::build::is_image_embed(&self.dom, element) {
            return None;
        }
        let natural = self.natural_size(element, c);
        let mut part = None;
        match natural {
            Some(Natural { stretched, .. }) if stretched > 0.0 => self.svg_natural(s, c, None, None, stretched),
            Some(Natural { width, height, ratio: true, .. }) => {
                let shown = shown_part(c, width, height);
                part = (shown != [0.0, 0.0, width, height]).then_some((shown, width, height));
                self.natural(s, shown[2], shown[3]);
            }
            Some(Natural { width, height, .. }) => self.natural = Some((width, height)),
            None => {}
        }
        self.hinted_ratio(s, element, c);
        self.file_size = None;
        // Its picture not asked for yet: as one to come (below).
        if tag == "img" {
            let waits = self.waits_to_be_near(element);
            self.note_waiting(element, waits);
            if waits {
                self.natural.get_or_insert((0.0, 0.0));
                return None;
            }
        }
        let source = self.image_source(element).filter(|s| !s.is_empty());
        let says = self.referrer.of_element(&self.dom, element);
        if let Some(address) = source.and_then(|src| self.options.resolve_image.as_ref().and_then(|r| crate::site::saying(says, || r(&src)))) {
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            let mut image = Image::new(&self.drawn_from(address, c));
            (image.size, image.position) = object_fit(c);
            // Stretched, the part `object-view-box` shows fills the box: the whole picture that much larger, around it.
            if let Some(([x, y, w, h], width, height)) = part.filter(|_| image.size == "100% 100%") {
                let place = |at: f64, part: f64, whole: f64| if whole == part { 0.0 } else { at / (whole - part) * 100.0 };
                image.size = format!("{}% {}%", crate::values::format(width / w * 100.0), crate::values::format(height / h * 100.0));
                image.position = format!("{}% {}%", crate::values::format(place(x, w, width)), crate::values::format(place(y, h, height)));
            }
            image.repeat = "no-repeat".into();
            image.alpha = if c.shows_contents() { c.group_opacity() } else { 0.0 };
            return Some(image);
        }
        // Its file to come: nothing drawn for now, and no size but the one its attributes give it, as Blink's image
        // without its content yet.
        if crate::site::picture_coming() {
            if self.natural.is_none() {
                self.natural = Some((0.0, 0.0));
            }
            return None;
        }
        // No src nor attributes for a size: nothing to draw, and no natural size (`fallback_image`).
        if self.natural.is_none() && self.unasked_image(element) {
            self.natural = Some((0.0, 0.0));
            return None;
        }
        if s.rgba & 0xFF == 0 {
            s.rgba = 0xDDDDDDFF;
        }
        paint.insert("images that may not load here (drawn as light grey boxes)".into());
        None
    }

    /// The first element of the page with an id. (Every id is gathered at the first question after a change, and few pages
    /// have svgs that ask: a page's comments, each with its icons, had every id of the page gathered at each load.)
    pub(super) fn element_by_id(&mut self, id: &str) -> Option<ElementId> {
        if self.elements_by_id.is_none() {
            let mut by_id: std::collections::HashMap<String, ElementId> = std::collections::HashMap::new();
            let mut walk = vec![DOCUMENT];
            while let Some(e) = walk.pop() {
                if let Some(id) = self.dom[e].id() {
                    by_id.entry(id.to_string()).or_insert(e);
                }
                walk.extend(self.dom[e].children.iter().rev());
            }
            self.elements_by_id = Some(by_id);
        }
        self.elements_by_id.as_ref()?.get(id).copied()
    }

    /// What an inline svg's elements point to: a use's href, and each `url(#id)` of their attributes and styles (a mask, a clip-path, a
    /// gradient's fill, a filter, a marker), and what those point to in turn. A page often keeps them in another svg: Discord's
    /// avatars mask their picture and their status dot with masks of one hidden svg of the page's, so the dot was drawn as an
    /// unmasked square and the picture's mask was lost.
    /// (A walk of its own, not a recursion: an svg may nest as deep as the parser lets it.)
    fn svg_references(&mut self, svg: ElementId) -> Vec<(String, Option<ElementId>)> {
        let mut referenced: Vec<(String, Option<ElementId>)> = Vec::new();
        let mut walk: Vec<ElementId> = self.dom[svg].children.iter().rev().copied().collect();
        let mut ids: Vec<String> = Vec::new();
        while let Some(child) = walk.pop() {
            let dom = &self.dom;
            ids.clear();
            // (A gradient, a pattern or a filter names its template so too, in another svg of the page's or not.)
            if matches!(svg_name(&dom[child].tag), "use" | "linearGradient" | "radialGradient" | "pattern" | "filter") {
                let href = dom[child].attr("href").or_else(|| dom[child].attr("xlink:href"));
                if let Some(href) = href.filter(|h| h.len() > 1 && h.starts_with('#')) {
                    ids.push(href[1..].to_string());
                }
            }
            for (_, value) in &dom[child].attributes {
                url_ids(value, &mut ids);
            }
            // Its children first, then what it points to, itself and its children (as the recursion went).
            let mut next: Vec<ElementId> = Vec::new();
            for id in ids.drain(..) {
                if !referenced.iter().any(|(known, _)| *known == id) {
                    let target = self.element_by_id(&id);
                    next.extend(target);
                    referenced.push((id, target));
                }
            }
            walk.extend(self.dom[child].children.iter().rev().copied());
            walk.extend(next.into_iter().rev());
        }
        referenced
    }

    /// The elements an inline svg's picture is made of, in the order its markup has them (`inline_svg`: one an element of the
    /// markup, the svg first).
    pub(super) fn drawn_in_svg(&mut self, svg: ElementId) -> Vec<ElementId> {
        let referenced = self.svg_references(svg);
        let own = self.computed.get(&svg).cloned();
        let mut order = vec![svg];
        // (The `<defs>` that holds those of elsewhere.)
        order.extend((!referenced.is_empty()).then_some(svg));
        let outer = referenced.into_iter().filter_map(|(_, target)| target).filter(|&t| !is_inside(&self.dom, t, svg));
        let mut walk: Vec<ElementId> = outer.chain(self.dom[svg].children.iter().copied()).collect();
        walk.reverse();
        while let Some(e) = walk.pop() {
            if self.dom[e].is_text() || self.dom[e].tag == "script" {
                continue;
            }
            if svg_name(&self.dom[e].tag) == "foreignObject" {
                let held = self.foreign_picture(e).or_else(|| own.as_ref().and_then(|c| self.foreign_box(e, svg, c)));
                let more = match held {
                    None => continue,
                    Some(Held::Picture(..)) => 0,
                    Some(Held::Box(shape)) => shape.match_indices('<').filter(|(at, _)| shape.as_bytes().get(at + 1) != Some(&b'/')).count(),
                };
                order.extend(std::iter::repeat_n(e, 1 + more));
                continue;
            }
            if self.is_undrawn(e) {
                continue;
            }
            order.push(e);
            walk.extend(self.dom[e].children.iter().rev().copied());
        }
        order
    }

    /// An inline svg as an SVG image (a data: URL): its markup, what its uses point to, the page's fill on it.
    fn inline_svg(&mut self, svg: ElementId, c: &Computed) -> Option<Image> {
        if self.dom[svg].children.is_empty() {
            return None;
        }
        // (Its transparency with it: apple.com's menu is drawn in rgba(0, 0, 0, 0.8).)
        let color = if c.color & 0xff == 0xff { format!("#{:06x}", c.color >> 8) } else { format!("#{:08x}", c.color) };
        let referenced = self.svg_references(svg);
        // The page's SVG properties on the svg itself, from the cascade (presentation attributes lose to it): viewBox is
        // theirs as much as fill's, and an icon's `stroke: currentColor` on the svg's class is what colours its paths.
        let inline = self.dom[svg].attr("style").map(str::to_string);
        let (cascaded, _) = self.cascade.cascade_shared(&self.dom, svg, inline.as_deref());
        // Its overflow, which the browser's sheet hides: visible (or auto) written on its root, where the SVG engine and the
        // host read it, which then draw what reaches past its box (Tadpole's graph draws its wires in an svg of 1×1 px).
        let overflow_visible = matches!(c.overflow_x.as_str(), "visible" | "auto");
        // A value naming the page's custom properties (fill="var(--bs-secondary-color)", Bootstrap's theme colours) takes
        // their values here, as Edge resolves them: the SVG renderer reads plain colours (the C# host's 0e5a24f9).
        let own_custom = c.custom.clone();
        let functions = self.cascade.functions.clone();
        let asked = std::cell::Cell::new(false);
        let (dark, media) = (self.used_dark(c), self.cascade.media());
        let mut layers: std::collections::HashMap<ElementId, Rc<crate::computed::CustomProperties>> = std::collections::HashMap::new();
        // The page's rules on what the svg holds (and on what its uses point to elsewhere): their SVG properties, as a
        // style before the element's own, since Edge cascades the page's CSS into an inline svg and presentation
        // attributes lose to it (sb-new-age's gradient stops take their stop-color from the page).
        let mut walk: Vec<ElementId> = self.dom[svg].children.clone();
        walk.extend(referenced.iter().filter_map(|(_, target)| *target).filter(|&t| !is_inside(&self.dom, t, svg)));
        let mut page_styles: std::collections::HashMap<ElementId, String> = std::collections::HashMap::new();
        let mut page_motion: std::collections::HashMap<ElementId, String> = std::collections::HashMap::new();
        let mut own_styles: std::collections::HashMap<ElementId, String> = std::collections::HashMap::new();
        // (What its lengths are of: the svg's font, the root's.)
        let units = svg_values::Units { of: c, rem: self.root_font_size };
        // (The page's SVG properties on the svg itself, which its elements inherit: what an animation goes back to.)
        let root_page: Vec<String> = SVG_PAGE_PROPERTIES
            .iter()
            .filter_map(|&p| cascaded.iter().rev().find(|d| d.declaration.property == p).map(|d| format!("{p}:{}", d.declaration.value.trim())))
            .collect();
        let root_page = root_page.join(";");
        let mut has_text = false;
        // A foreignObject holding a picture alone (an img, in boxes holding nothing else): drawn as an SVG image of that
        // picture, as the img's object-fit places it (`foreign_picture`); one holding an empty box with a background,
        // drawn as a rectangle of it (`foreign_box`). Other HTML in a foreignObject is not drawn.
        let mut pictures: std::collections::HashMap<ElementId, Held> = std::collections::HashMap::new();
        // What shows nothing, left out: a lottie animation keeps every layer of its film in its svg, all but a few
        // `display: none` (180 elements of 263), and writes the others' attributes at each frame.
        let mut undrawn: std::collections::HashSet<ElementId> = std::collections::HashSet::new();
        // Those with transitions, with their geometry.
        let mut moving: Vec<(ElementId, Vec<(String, String)>)> = Vec::new();
        while let Some(e) = walk.pop() {
            if svg_name(&self.dom[e].tag) == "foreignObject" {
                if let Some(held) = self.foreign_picture(e).or_else(|| self.foreign_box(e, svg, c)) {
                    pictures.insert(e, held);
                }
                continue;
            }
            if self.dom[e].is_text() || self.dom[e].tag == "script" {
                continue;
            }
            if self.is_undrawn(e) {
                undrawn.insert(e);
                continue;
            }
            // An image's picture, by the address the page's own images have (its href is relative to the page, which the
            // SVG engine does not know): none was found, and the image drawn empty.
            if self.dom[e].tag == "image" {
                let href = self.dom[e].attr("href").or_else(|| self.dom[e].attr("xlink:href")).map(|h| h.trim().to_string());
                let address = href.filter(|h| !h.is_empty()).and_then(|h| self.options.resolve_image.as_ref().and_then(|r| r(&h)));
                pictures.insert(e, Held::Picture(address.unwrap_or_default(), ""));
            }
            has_text |= self.dom[e].tag == "text";
            walk.extend(self.dom[e].children.iter().copied());
            // (Its rules known and none naming what is read below: nothing to resolve.)
            let named = |p: &str| {
                p.starts_with("--") || SVG_PAGE_PROPERTIES.contains(&p) || svg_values::OWN_PROPERTIES.contains(&p) || p.starts_with("animation") || p.contains("transition") || p.eq_ignore_ascii_case("all")
            };
            let declared = self.cascade.may_declare(e, named).then(|| self.cascade.cascade_shared(&self.dom, e, None).0);
            let cascaded = declared.as_deref().unwrap_or_default();
            // Its custom properties, its own style's with the rules': its parent's were read before it.
            let styled = self.dom[e].attr("style").filter(|s| s.contains("--")).map(str::to_string);
            let styled = styled.map(|style| self.cascade.cascade_shared(&self.dom, e, Some(&style)).0);
            let mut layer = self.dom[e].parent.and_then(|p| layers.get(&p)).unwrap_or(&own_custom).clone();
            let declared_here = styled.as_deref().unwrap_or(cascaded);
            if !self.cascade.registered.is_empty() || declared_here.iter().any(|d| d.declaration.property.starts_with("--")) {
                layer = self.custom_over(e, &layer, declared_here);
            }
            if !Rc::ptr_eq(&layer, &own_custom) {
                layers.insert(e, layer);
            }
            let custom = PageValues { custom: &own_custom, root: &own_custom, layers: &layers, dark, functions: functions.as_ref(), media, asked: &asked }.of(e);
            let mut parts: Vec<String> = Vec::new();
            for property in SVG_PAGE_PROPERTIES {
                if let Some(d) = cascaded.iter().rev().find(|d| d.declaration.property == property) {
                    // Its math evaluated (`min(calc(1.5px * 4), 8px)`: 6px), which the SVG engine does not read.
                    let value = crate::values::resolve_math(&resolved(d.declaration.value.trim(), custom));
                    parts.push(format!("{property}:{}", replace_current_color(&value, &color)));
                }
            }
            // What moves it and its own geometry, in px (CSS Transforms 1 §7, SVG 2 §8.12): only its attributes were read,
            // so that a part of a drawing turned or moved by CSS, by a rule or by a script's `style.transform`, stood still.
            // (The last valid value: a declaration that is not one is as if it were not there.)
            for property in svg_values::OWN_PROPERTIES {
                if !svg_values::is_of(property, &self.dom[e].tag) {
                    continue;
                }
                let said: Vec<String> = cascaded.iter().rev().filter(|d| d.declaration.property == property).map(|d| resolved(d.declaration.value.trim(), custom).into_owned()).collect();
                if let Some(value) = said.iter().find_map(|value| self.svg_own_value(property, value, units)) {
                    parts.push(format!("{property}:{value}"));
                }
            }
            if !parts.is_empty() {
                page_styles.insert(e, parts.join(";"));
            }
            // Its transitions: what they move as it is drawn, compared once all of it is known; what they give it now.
            let own_transition = self.dom[e].attr("style").is_some_and(|s| s.contains("transition"));
            if self.options.states && (own_transition || cascaded.iter().any(|d| d.declaration.property.contains("transition"))) {
                let mut geometry: Vec<(String, String)> = Vec::new();
                for property in svg_values::OWN_PROPERTIES {
                    if !svg_values::is_of(property, &self.dom[e].tag) || matches!(property, "transform-origin" | "transform-box") {
                        continue;
                    }
                    let own = self.dom[e].attr("style").and_then(|own| svg_motion::last_declaration(own, property));
                    let said: Vec<String> = own.into_iter().chain(cascaded.iter().rev().filter(|d| d.declaration.property == property).map(|d| d.declaration.value.trim().to_string())).collect();
                    let value = said.iter().find_map(|value| self.svg_own_value(property, &resolved(value, custom), units));
                    let value = value.or_else(|| self.dom[e].attr(property).and_then(|value| svg_values::of_attribute(property, value)));
                    geometry.push((property.to_string(), value.unwrap_or_else(|| svg_values::initial(property).to_string())));
                }
                moving.push((e, geometry));
            }
            // Its CSS animations of SVG properties, which the host plays on the markup (`svg_motion`; its own style's
            // too, which the page's rules lose to). (Its ancestors' page styles are known: they were walked first.)
            let own = self.dom[e].attr("style").filter(|s| s.contains("animation")).map(str::to_string);
            let with_own = own.map(|own| self.cascade.cascade_shared(&self.dom, e, Some(&own)).0);
            // Its own style's, which the markup has as written, once more in px where they are in other units.
            if let Some(own) = self.dom[e].attr("style").filter(|s| svg_values::may_have_units(s)).map(str::to_string) {
                let mut after: Vec<String> = Vec::new();
                for property in svg_values::OWN_PROPERTIES {
                    if svg_values::is_of(property, &self.dom[e].tag)
                        && let Some(value) = svg_motion::last_declaration(&own, property)
                        && let Some(value) = self.svg_own_value(property, &resolved(&value, custom), units)
                    {
                        after.push(format!("{property}:{value}"));
                    }
                }
                if !after.is_empty() {
                    page_styles.entry(e).or_default();
                    own_styles.insert(e, after.join(";"));
                }
            }
            if let Some(motion) = self.svg_motion(e, with_own.as_deref().unwrap_or(cascaded), custom, &color, &page_styles, svg, &root_page, units) {
                // (A style written right before it, where the host puts the values of each moment.)
                page_styles.entry(e).or_default();
                page_motion.insert(e, motion);
            }
        }
        for (e, geometry) in moving {
            self.changed_in_svg(e, svg, geometry);
            // (Over all of its own.)
            if let Some(over) = self.moving_over.get(&(e, 0)) {
                let over = over.iter().map(|d| format!("{}:{}", d.property, d.value)).collect::<Vec<_>>().join(";");
                page_styles.entry(e).or_default();
                let own = own_styles.entry(e).or_default();
                if !own.is_empty() {
                    own.push(';');
                }
                own.push_str(&over);
            }
        }
        let custom = PageValues { custom: &own_custom, root: &own_custom, layers: &layers, dark, functions: functions.as_ref(), media, asked: &asked };
        // Its root's style: the page's SVG properties on it (an icon's paths inherit their stroke and fill from the
        // svg's classes; without them a stroked path, its fill none, drew nothing at all), and for a svg holding text the
        // font it inherits from the page (the SVG engine would set it in Times New Roman 16 px otherwise).
        let mut root_style: Vec<String> = Vec::new();
        for property in SVG_PAGE_PROPERTIES {
            if let Some(d) = cascaded.iter().rev().find(|d| d.declaration.property == property) {
                // Its opacity is its box's, which fades the whole picture (`group_opacity`): once more in its markup
                // faded it twice (example.com's icon). There it only replaces the root's own attribute.
                if property == "opacity" {
                    if self.dom[svg].attr("opacity").is_some() {
                        root_style.push("opacity:1".into());
                    }
                    continue;
                }
                let value = resolved(d.declaration.value.trim(), custom);
                root_style.push(format!("{property}:{}", replace_current_color(&value, &color)));
            } else if SVG_INHERITED.contains(&property)
                && self.dom[svg].attr(property).is_none()
                && let Some(value) = c.text_other.get(property)
            {
                // Inherited from a box around it (its own attribute, a rule of its own, wins over that).
                root_style.push(format!("{property}:{}", replace_current_color(&resolved(value, custom), &color)));
            }
        }
        // (Inherited: what the svg holds takes the pointer where it says so itself.)
        if c.pointer_none && !root_style.iter().any(|part| part.starts_with("pointer-events:")) {
            root_style.push("pointer-events:none".into());
        }
        if has_text {
            root_style.push(format!("font-family:{}", c.font_family));
            root_style.push(format!("font-size:{}px", c.font_size));
            if c.font_weight != 400 {
                root_style.push(format!("font-weight:{}", c.font_weight));
            }
            if c.slanted() {
                root_style.push(format!("font-style:{}", if c.font_style == "italic" { "italic" } else { "oblique" }));
            }
        }
        let root_style = (!root_style.is_empty()).then(|| root_style.join(";"));
        let mut markup = String::new();
        #[allow(clippy::too_many_arguments)]
        fn write(
            dom: &crate::html::Dom,
            e: ElementId,
            root: bool,
            svg: ElementId,
            color: &str,
            root_style: &Option<String>,
            referenced: &[(String, Option<ElementId>)],
            // (By its address, and nothing made of it here: this calls itself for each level of the svg, on a small stack.)
            page: &PageValues,
            page_styles: &std::collections::HashMap<ElementId, String>,
            page_motion: &std::collections::HashMap<ElementId, String>,
            own_styles: &std::collections::HashMap<ElementId, String>,
            pictures: &std::collections::HashMap<ElementId, Held>,
            undrawn: &std::collections::HashSet<ElementId>,
            markup: &mut String,
        ) {
            if undrawn.contains(&e) {
                return;
            }
            let el = &dom[e];
            let page_style = if root { None } else { page_styles.get(&e) };
            if el.is_text() {
                markup.push_str(&html_encode(el.text.as_deref().unwrap_or("")));
                return;
            }
            if svg_name(&el.tag) == "foreignObject" {
                // Its picture as an image in its place, with its own attributes (its mask, clip-path, opacity).
                if let Some(held) = pictures.get(&e) {
                    let shape = match held {
                        Held::Picture(address, aspect) => {
                            markup.push_str("<image href=\"");
                            markup.push_str(&html_encode(address));
                            markup.push_str("\" preserveAspectRatio=\"");
                            markup.push_str(aspect);
                            markup.push('"');
                            None
                        }
                        Held::Box(shape) => {
                            markup.push_str("<g");
                            Some(shape)
                        }
                    };
                    for (name, value) in &el.attributes {
                        if matches!(name.as_str(), "href" | "xlink:href" | "preserveaspectratio" | "requiredextensions")
                            || shape.is_some() && matches!(name.as_str(), "x" | "y" | "width" | "height")
                        {
                            continue;
                        }
                        write_svg_attribute(markup, name, value, page, e, color);
                    }
                    match shape {
                        Some(shape) => {
                            markup.push('>');
                            markup.push_str(shape);
                            markup.push_str("</g>");
                        }
                        None => markup.push_str("/>"),
                    }
                }
                return;
            }
            if el.tag == "script" {
                return;
            }
            let tag = svg_name(&el.tag);
            markup.push('<');
            markup.push_str(tag);
            if root {
                markup.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
            }
            let picture = if tag == "image" { pictures.get(&e) } else { None };
            if let Some(address) = picture.and_then(|p| if let Held::Picture(a, _) = p { Some(a) } else { None }).filter(|a| !a.is_empty()) {
                markup.push_str(" href=\"");
                markup.push_str(&html_encode(address));
                markup.push('"');
            }
            for (name, value) in &el.attributes {
                if root && matches!(name.as_str(), "xmlns" | "style" | "width" | "height" | "class") {
                    continue;
                }
                if picture.is_some() && matches!(name.as_str(), "href" | "xlink:href") {
                    continue;
                }
                if page_style.is_some() && name == "style" {
                    continue;
                }
                // (A paint that names a custom property the page does not have is as if it were not there: `fill="var(--x)"`
                // is the inherited fill, black at the root.)
                if super::apply::has_substitution(value) && SVG_PAGE_PROPERTIES.contains(&name.as_str()) && page.of(e).substituted(value).is_none() {
                    continue;
                }
                let attribute = match name.as_str() {
                    "viewbox" => "viewBox",
                    "preserveaspectratio" => "preserveAspectRatio",
                    n => n,
                };
                write_svg_attribute(markup, attribute, value, page, e, color);
            }
            if root {
                if let Some(style) = root_style {
                    markup.push_str(" style=\"");
                    markup.push_str(&html_encode(style));
                    markup.push('"');
                }
            }
            if let Some(rules) = page_style {
                write_svg_style(markup, rules, el.attr("style"), own_styles.get(&e).map(String::as_str), page, e, color);
                // Its animations, right after its style (lilyframe-host's svg_motion.rs reads them there).
                if let Some(motion) = page_motion.get(&e) {
                    markup.push_str(" data-lily-motion=\"");
                    markup.push_str(&html_encode(motion));
                    markup.push('"');
                }
            }
            markup.push('>');
            if root && !referenced.is_empty() {
                markup.push_str("<defs>");
                for (_, target) in referenced {
                    if let Some(target) = *target {
                        if !is_inside(dom, target, svg) {
                            write(dom, target, false, svg, color, root_style, referenced, page, page_styles, page_motion, own_styles, pictures, undrawn, markup);
                        }
                    }
                }
                markup.push_str("</defs>");
            }
            for &child in &el.children {
                write(dom, child, false, svg, color, root_style, referenced, page, page_styles, page_motion, own_styles, pictures, undrawn, markup);
            }
            markup.push_str("</");
            markup.push_str(tag);
            markup.push('>');
        }
        write(&self.dom, svg, true, svg, &color, &root_style, &referenced, &custom, &page_styles, &page_motion, &own_styles, &pictures, &undrawn, &mut markup);
        // (Drawn again with the window: a media query of an `if()` was asked for it.)
        if asked.get() && self.options.states {
            self.viewport_elements.insert(svg);
        }
        if overflow_visible {
            // (First among its attributes: the page's rules win over its own overflow attribute.)
            const ROOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"";
            if let Some(rest) = markup.strip_prefix(ROOT) {
                markup = format!("{ROOT} overflow=\"visible\"{rest}");
            }
        }
        let address = format!("data:image/svg+xml,{}", escape_data_string(&markup));
        let mut image = Image::new(&address);
        image.size = "100% 100%".into();
        image.repeat = "no-repeat".into();
        image.alpha = if c.shows_contents() { c.group_opacity() } else { 0.0 };
        Some(image)
    }

    /// Whether an element of an inline svg draws nothing, nor anything in it: `display: none` in its own style, which no
    /// rule of the page's names, with nothing in it an animation shows or something else points to.
    fn is_undrawn(&mut self, e: ElementId) -> bool {
        let el = &self.dom[e];
        let shape = matches!(el.tag.as_str(), "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "image" | "text");
        let none = |style: &str| {
            let display = style.split(';').rev().filter_map(|d| d.split_once(':')).find(|d| d.0.trim().eq_ignore_ascii_case("display"));
            display.is_some_and(|d| d.1.trim().eq_ignore_ascii_case("none"))
        };
        if !shape || !el.attr("style").is_some_and(|s| none(s) && !s.contains("animation")) {
            return false;
        }
        let shows = |p: &str| p == "display" || p.starts_with("animation") || p.eq_ignore_ascii_case("all");
        if self.cascade.may_declare(e, shows)
            && self.cascade.cascade_shared(&self.dom, e, None).0.iter().any(|d| shows(d.declaration.property.as_str()))
        {
            return false;
        }
        let mut walk = vec![e];
        while let Some(e) = walk.pop() {
            let el = &self.dom[e];
            if el.id().is_some() || el.tag.starts_with("animate") || el.tag == "set" {
                return false;
            }
            walk.extend(el.children.iter().copied());
        }
        true
    }

    /// Whether an image is not a broken one (`fallback_image`).
    pub(super) fn image_reached(&mut self, element: ElementId) -> bool {
        // (One not asked for yet, or that a host telling nothing of what is near may show below its first screen.)
        let lazy = self.dom[element].attr("loading").is_some_and(|l| l.trim().eq_ignore_ascii_case("lazy"));
        if if self.options.lazy_images.is_some() { self.waits_to_be_near(element) } else { lazy } {
            return true;
        }
        let Some(source) = self.image_source(element).filter(|s| !s.trim().is_empty()) else { return false };
        let Some(resolve) = self.options.resolve_image.clone() else { return true };
        match resolve(&source) {
            Some(address) => {
                self.file_size = None;
                self.options.site.is_none()
                    || self.size_of_file(&source).is_some()
                    || crate::site::unsized_image(&address) != crate::site::Unsized::Broken
            }
            // (One to come is not broken.)
            None => crate::site::picture_coming(),
        }
    }

    /// An img with no src at all and no text to show for it: nothing was asked for, nothing failed, and it stays a replaced
    /// box (`HTMLImageElement::NoImageResourceToLoad`; Edge 159, WPT css-sizing
    /// `abspos-stretch-replaced-percentage-child`: a block one is 0 wide; an empty src is a broken image).
    pub(super) fn unasked_image(&mut self, element: ElementId) -> bool {
        let img = &self.dom[element];
        let bare = img.tag == "img" && img.attr("src").is_none() && img.attr("alt").or_else(|| img.attr("title")).is_none_or(str::is_empty);
        bare && self.image_source(element).is_none()
    }

    /// What a broken image Blink does not treat as replaced shows instead (core/html/html_image_fallback_helper.cc
    /// @158.0.8127.100, Edge 158 measured): None for an image shown as a replaced box (its file, or broken but sized);
    /// Some(None) for one that represents nothing (an empty box); Some(Some(text)) for the broken image icon and that
    /// text (alt, else title; empty: the icon alone). It is a block container (HTMLImageElement::CreateLayoutObject:
    /// atomic on a line, a formatting context around its floating icon); one that was inline loses its width and height
    /// (AdjustHostStyle).
    ///
    /// Broken: no address chosen (no src, an empty one), one this host does not reach (outside the site, or the
    /// network when it reads none), or a file of the site that is not there or is no image. Never a lazy one: Edge leaves a `loading="lazy"` image below the first screen waiting,
    /// sized by its attributes (big-wikipedia-ja-earth's `src=""` images). Treated as replaced (TreatImageAsReplaced):
    /// a width and a height, or a ratio (aspect-ratio, or both attributes) and one of them, with no alt (or an empty one),
    /// or any size in quirks mode, where one stands for both (AdjustHostStyle).
    pub(crate) fn fallback_image(&mut self, element: ElementId, style: &mut UiStyle) -> Option<Option<String>> {
        if self.image_reached(element) || self.unasked_image(element) {
            return None;
        }
        let e = &self.dom[element];
        let (width, height) = (style.width.unit != UiLengthUnit::Auto, style.height.unit != UiLengthUnit::Auto);
        // A ratio attribute: a number, not a percentage (HTML's dimension rules), zero included.
        let ratio_of = |name: &str| {
            let v = e.attr(name)?.trim();
            let end = v.bytes().take_while(|&b| b.is_ascii_digit() || b == b'.').count();
            if end == 0 || v.as_bytes().get(end) == Some(&b'%') {
                return None;
            }
            parse_double(&v[..end])
        };
        let ratio = style.aspect_ratio != 0.0 || ratio_of("width").is_some() && ratio_of("height").is_some();
        let replaced = if !self.quirks {
            (width && height || ratio && (width || height)) && e.attr("alt").is_none_or(str::is_empty)
        } else {
            if style.aspect_ratio == 0.0 && width != height {
                let side = if width { style.width } else { style.height };
                (style.width, style.height) = (side, side);
            }
            width || height
        };
        if replaced {
            // Its baseline is the bottom of its content box, where the box of its alternative text stands (Chromium 152, WPT
            // css-inline `alignment-baseline-horizontal-003`); a picture's is the bottom of its margin box, and so is that of
            // an image no address was asked for.
            let asked = e.attr("src").is_some() || e.attr("srcset").is_some();
            if asked && width && style.height.unit == UiLengthUnit::Points && matches!(style.display, UiDisplay::Inline | UiDisplay::InlineBlock) {
                stand_on_content(style, 0.0);
            }
            return None;
        }
        // ImageRepresentsNothing: alt (else title) empty, or none without a src.
        // (An image button's text goes on: HTMLInputElement::AltText.)
        let alt = e.attr("alt").or_else(|| e.attr("title")).or_else(|| (e.tag == "input").then(|| e.attr("value").unwrap_or("Submit")));
        let src_set = e.attr("src").is_some_and(|s| !s.is_empty());
        let alt_empty = alt.is_some_and(str::is_empty);
        let nothing = src_set && alt_empty || !src_set && (alt.is_none() || alt_empty);
        let shown = (!nothing).then(|| alt.unwrap_or("").to_string());
        if style.display == UiDisplay::Inline {
            (style.width, style.height, style.aspect_ratio) = (UiLength::Auto, UiLength::Auto, 0.0);
            style.display = UiDisplay::InlineBlock;
            super::finish::inline_box_only(style);
        } else if style.display == UiDisplay::Block && shown.is_some() {
            style.display = UiDisplay::FlowRoot;
        }
        Some(shown)
    }

    /// The natural size the options give for an image's address, the last one kept while its element is built (each
    /// answer reads the file's head), and the ratio of an SVG that gives nothing else (0 for any other).
    pub(super) fn size_of_file(&mut self, source: &str) -> Option<((f64, f64), f64)> {
        if let Some((of, size, ratio)) = &self.file_size
            && of == source
        {
            return size.map(|size| (size, *ratio));
        }
        let size = self.options.image_size.as_ref().and_then(|f| f(source));
        // (Only a size that comes from the default one can be such an SVG's: its file is read again.)
        let ratio = size.filter(|size| size.0 == DEFAULT_OBJECT_SIZE.0 || size.1 == DEFAULT_OBJECT_SIZE.1).and_then(|_| self.view_box_alone(source)).unwrap_or(0.0);
        self.file_size = Some((source.to_string(), size, ratio));
        size.map(|size| (size, ratio))
    }

    /// An image's natural size: its file's (its address, `image_source`), else its width and height attributes'.
    pub(crate) fn natural_size(&mut self, element: ElementId, c: &Computed) -> Option<Natural> {
        // A srcset candidate's file at its density: a 1900w file shown for 1000 CSS px is 1000 wide (HTML §4.8.4.3.6).
        if let Some((src, density)) = self.image_choice(element)
            && let Some(natural) = crate::site::saying(self.referrer.of_element(&self.dom, element), || self.natural_of(&src, density, c))
        {
            return Some(natural);
        }
        let sized_by = self.sized_by(element);
        let e = &self.dom[sized_by];
        let (Some(w), Some(h)) = (e.attr("width"), e.attr("height")) else { return None };
        match (parse_double(w), parse_double(h)) {
            (Some(aw), Some(ah)) if aw > 0.0 && ah > 0.0 => Some(Natural { width: aw, height: ah, ratio: true, stretched: 0.0 }),
            _ => None,
        }
    }

    /// The natural size of the picture at an address, at its density; None where there is none.
    pub(super) fn natural_of(&mut self, source: &str, density: f64, c: &Computed) -> Option<Natural> {
        match self.size_of_file(source) {
            // (An SVG's side may be 0, and is then its natural one.)
            Some(((w, h), stretched)) => {
                let (w, h) = if self.unturned(source, c) { (h, w) } else { (w, h) };
                Some(Natural { width: w / density, height: h / density, ratio: w > 0.0 && h > 0.0, stretched })
            }
            None => self.unsized_svg(source).map(|(width, height)| Natural { width, height, ratio: false, stretched: 0.0 }),
        }
    }

    /// An image's address as Chromium picks it (`image_choice`); None for none.
    /// The picture a foreignObject holds alone, as an SVG image draws it: the address its img's source resolves to and
    /// the preserveAspectRatio its object-fit gives (cover: slice, contain and scale-down: meet, none: no scaling is
    /// not one, fill and the rest: stretched). None when it holds anything else than boxes around one img: text, other
    /// elements, a second picture. Discord's avatars are an img in a foreignObject, masked into a disc.
    fn foreign_picture(&mut self, foreign: ElementId) -> Option<Held> {
        let mut found = None;
        let mut walk = self.dom[foreign].children.clone();
        while let Some(e) = walk.pop() {
            let el = &self.dom[e];
            if el.is_text() {
                if el.text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                    return None;
                }
                continue;
            }
            match el.tag.as_str() {
                "img" if found.is_none() => found = Some(e),
                "div" | "span" | "picture" | "source" => walk.extend(el.children.iter().copied()),
                _ => return None,
            }
        }
        let img = found?;
        let source = self.image_source(img).filter(|s| !s.is_empty())?;
        let address = self.options.resolve_image.as_ref().and_then(|r| r(&source))?;
        let inline = self.dom[img].attr("style").map(str::to_string);
        let (cascaded, _) = self.cascade.cascade_shared(&self.dom, img, inline.as_deref());
        let fit = cascaded.iter().rev().find(|d| d.declaration.property == "object-fit").map(|d| d.declaration.value.trim().to_ascii_lowercase());
        let aspect = match fit.as_deref() {
            Some("cover") => "xMidYMid slice",
            Some("contain" | "scale-down") => "xMidYMid meet",
            _ => "none",
        };
        Some(Held::Picture(address, aspect))
    }

    /// The background a foreignObject of `svg` shows through the one empty box it holds, as SVG draws it: a rectangle of
    /// its colour, one of each of its gradients over it. None when it holds anything else (text, another element, a
    /// picture). SVG has no angular gradient: Figma exports one as a `conic-gradient` in such a box, clipped by the shape
    /// it fills, which is how Google draws the ring of its G.
    fn foreign_box(&mut self, foreign: ElementId, svg: ElementId, c: &Computed) -> Option<Held> {
        let blank = |el: &crate::html::Element| el.is_text() && el.text.as_deref().is_none_or(|t| t.trim().is_empty());
        let mut held = self.dom[foreign].children.iter().copied().filter(|&k| !blank(&self.dom[k]));
        let (inner, None) = (held.next()?, held.next()) else { return None };
        if !matches!(self.dom[inner].tag.as_str(), "div" | "span" | "body") || self.dom[inner].children.iter().any(|&k| !blank(&self.dom[k])) {
            return None;
        }
        let viewport: Vec<f64> = self.dom[svg].attr("viewbox").unwrap_or("").split([' ', ',']).filter_map(parse_double).collect();
        let place = |name: &str, side: usize| -> Option<f64> {
            match self.dom[foreign].attr(name).map(str::trim) {
                None => Some(0.0),
                Some(v) => match v.strip_suffix('%') {
                    Some(p) => Some(parse_double(p)? / 100.0 * viewport.get(2 + side)?),
                    None => parse_double(v.strip_suffix("px").unwrap_or(v)),
                },
            }
        };
        let (x, y, room_w, room_h) = (place("x", 0)?, place("y", 1)?, place("width", 0)?, place("height", 1)?);
        let inline = self.dom[inner].attr("style").map(str::to_string);
        let (cascaded, _) = self.cascade.cascade_shared(&self.dom, inner, inline.as_deref());
        let (functions, asked) = (self.cascade.functions.clone(), std::cell::Cell::new(false));
        let layers = std::collections::HashMap::new();
        let page = PageValues { custom: &c.custom, root: &c.custom, layers: &layers, dark: self.used_dark(c), functions: functions.as_ref(), media: self.cascade.media(), asked: &asked };
        // Its size: the foreignObject's width unless it says otherwise, no height unless it has one.
        let side = |name: &str, room: f64, auto: f64| -> f64 {
            let value = cascaded.iter().rev().find(|d| d.declaration.property == name).map(|d| d.declaration.value.trim().to_ascii_lowercase());
            let value = value.map(|v| crate::values::resolve_math(&resolved(&v, page)).to_string());
            match value.as_deref() {
                Some(v) if v.ends_with('%') => parse_double(&v[..v.len() - 1]).map_or(auto, |p| p / 100.0 * room),
                Some(v) if v.ends_with("px") => parse_double(&v[..v.len() - 2]).unwrap_or(auto),
                Some("0") => 0.0,
                _ => auto,
            }
        };
        let (w, h) = (side("width", room_w, room_w), side("height", room_h, 0.0));
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let own = self.compute(inner, c, &mut HashSet::new(), &mut HashSet::new());
        let mut shape = String::new();
        let rect = |fill: &str| format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" {fill}/>");
        if let Some(color) = own.background.filter(|color| color & 0xFF != 0) {
            shape.push_str(&rect(&format!("fill=\"#{:06x}\" fill-opacity=\"{}\"", color >> 8, (color & 0xFF) as f64 / 255.0)));
        }
        let image = cascaded.iter().rev().find(|d| matches!(d.declaration.property.as_str(), "background" | "background-image"));
        let image = image.map(|d| resolved(d.declaration.value.trim(), page).to_lowercase()).unwrap_or_default();
        // (The first layer is on top.)
        for (n, layer) in super::paint::split_top_level(&image, ',').iter().enumerate().rev() {
            let Some(text) = super::paint::tokens(layer).into_iter().find(|t| t.contains("gradient(")) else { continue };
            let text = self.gradient_text(&text, &own);
            let id = format!("lily-held-{inner}-{n}");
            if let Some(server) = crate::gradient::Gradient::parse(&text).and_then(|g| g.svg(&id, [x, y, w, h])) {
                shape.push_str(&server);
                shape.push_str(&rect(&format!("fill=\"url(#{id})\"")));
            }
        }
        let alpha = own.group_opacity();
        if shape.is_empty() || !own.visible {
            return None;
        }
        Some(Held::Box(if alpha < 1.0 { format!("<g opacity=\"{alpha}\">{shape}</g>") } else { shape }))
    }

    pub(crate) fn image_source(&mut self, image: ElementId) -> Option<String> {
        self.image_choice(image).map(|(source, _)| source)
    }

    /// An image's address and density as Chromium picks them (the C# `ImageChoice`, 324aa4bc): in a `<picture>`, the
    /// first `<source>` before it whose `media` holds and whose type this host decodes (WebP, AVIF, JPEG XL and HEIC passed
    /// over), by its srcset and sizes; else the img's own srcset (its `src` a 1x candidate when the set has no width
    /// descriptor and no 1x), else its `src`. Among a set's candidates, Chromium's choice for the screen's
    /// density (HTMLSrcsetParser's SelectionLogic). None for none.
    /// None too for one that waits to be near the window (`waits_to_be_near`): nothing asks for its picture then.
    pub(crate) fn image_choice(&mut self, image: ElementId) -> Option<(String, f64)> {
        if self.waits_to_be_near(image) {
            return None;
        }
        let choice = self.image_choice_from(image).0;
        if let Some((source, _)) = &choice {
            self.note_asked(source);
        }
        choice
    }

    /// The element whose width and height attributes size an image: the `<source>` its picture took, when that has either
    /// (HTML §4.8.4.3.5, the dimension attribute source; Blink `HTMLImageElement::CollectExtraStyleForPresentationAttribute`),
    /// else itself, as any other element.
    pub(crate) fn sized_by(&mut self, element: ElementId) -> ElementId {
        if self.dom[element].tag != "img" || !self.dom[element].parent.is_some_and(|p| self.dom[p].tag == "picture") {
            return element;
        }
        match self.image_choice_from(element).1 {
            Some(source) if self.dom[source].has_attr("width") || self.dom[source].has_attr("height") => source,
            _ => element,
        }
    }

    /// `image_choice`, and the `<source>` it is of (none for the image's own). Its source says how its `crossorigin` attribute
    /// asks for it (`site::image_with_cors`).
    pub(super) fn image_choice_from(&mut self, image: ElementId) -> (Option<(String, f64)>, Option<ElementId>) {
        let (chosen, of) = self.image_candidate(image);
        let asked = |(source, density)| (crate::site::image_with_cors(source, self.dom[image].attr("crossorigin")), density);
        (chosen.map(asked), of)
    }

    fn image_candidate(&mut self, image: ElementId) -> (Option<(String, f64)>, Option<ElementId>) {
        if let Some(picture) = self.dom[image].parent.filter(|&p| self.dom[p].tag == "picture") {
            let children = self.dom[picture].children.clone();
            for source in children {
                if source == image {
                    break;
                }
                let s = &self.dom[source];
                if s.tag != "source" {
                    continue;
                }
                // A source chosen by a media query: the image is chosen again when the viewport changes (`cascade.Holds`:
                // a list that cannot be answered holds).
                if let Some(media) = s.attr("media").map(str::trim).filter(|m| !m.is_empty()).map(str::to_string) {
                    self.chosen_by_viewport(image);
                    if self.cascade.evaluate(&media) == Some(false) {
                        continue;
                    }
                }
                let s = &self.dom[source];
                let here = self.options.site.is_some();
                if !self.draws(s.attr("type").unwrap_or("").trim().to_lowercase().as_str()) {
                    continue;
                }
                let (srcset, sizes) = (s.attr("srcset").map(str::to_string), s.attr("sizes").map(str::to_string));
                if let Some(chosen) = self.pick(image, srcset.as_deref(), sizes.as_deref(), None)
                    && !undecoded(&chosen.0, here)
                {
                    return (Some(chosen), Some(source));
                }
            }
        }
        let e = &self.dom[image];
        let src = e.attr("src").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let (srcset, sizes) = (e.attr("srcset").map(str::to_string), e.attr("sizes").map(str::to_string));
        (self.pick(image, srcset.as_deref(), sizes.as_deref(), src.as_deref()), None)
    }

    /// Asks the authority on addresses, all at once, for the images under `root` that have no box yet
    /// (`site::resolve_ahead`): what they are laid out with is their files' sizes, taken one after the other as their
    /// boxes are built. Before, each image waited for the one before it: Wikipedia's page on frogs was ten seconds
    /// asking for its pictures, one at a time. Nothing without such an authority.
    pub(crate) fn ask_images_ahead(&mut self, roots: &[ElementId]) {
        if !crate::site::asks_ahead() {
            return;
        }
        let Some((site, directory)) = self.options.site.clone() else { return };
        let mut images = Vec::new();
        // (One under another is walked with it.)
        let all: HashSet<ElementId> = roots.iter().copied().collect();
        let mut walk: Vec<ElementId> = roots.iter().rev().copied().filter(|&e| !self.dom[e].parent.is_some_and(|p| all.contains(&p))).collect();
        while let Some(e) = walk.pop() {
            let element = &self.dom[e];
            if element.tag == "img" && !self.node_of.contains_key(&e) {
                images.push(e);
            }
            walk.extend(element.children.iter().rev().copied());
        }
        // (Looking at an image is not showing it: one that is never built does not follow the viewport.)
        let followed = (!images.is_empty()).then(|| self.viewport_elements.clone());
        for image in images {
            if let Some(source) = self.image_source(image) {
                crate::site::saying(self.referrer.of_element(&self.dom, image), || crate::site::image_ahead(&site, &directory, &source));
            }
        }
        if let Some(followed) = followed {
            self.viewport_elements = followed;
        }
    }

    /// An image whose choice follows the viewport (a source's media, sizes): chosen again when it is resized (its style
    /// computed again, its natural size patched; the C# host's ChosenByViewport, 84973f1a).
    fn chosen_by_viewport(&mut self, image: ElementId) {
        if self.options.states {
            self.viewport_elements.insert(image);
        }
    }

    /// A srcset's candidate as Chromium picks it for the screen's density, its src a 1x candidate where it counts.
    fn pick(&mut self, image: ElementId, srcset: Option<&str>, sizes: Option<&str>, src: Option<&str>) -> Option<(String, f64)> {
        let parsed = srcset_candidates(srcset.unwrap_or(""));
        let widths = parsed.iter().any(|c| c.1 == 'w');
        // Width descriptors: densities from sizes, whose conditions and default (100vw) follow the viewport.
        if widths {
            self.chosen_by_viewport(image);
        }
        let source_size = if widths { self.source_size(sizes) } else { 0.0 };
        let mut candidates: Vec<(String, f64)> = Vec::new();
        for (url, kind, value) in parsed {
            let density = match kind {
                'w' => {
                    if source_size > 0.0 {
                        value / source_size
                    } else {
                        0.0
                    }
                }
                'x' => value,
                _ => 1.0,
            };
            if density > 0.0 && density.is_finite() {
                candidates.push((url, density));
            }
        }
        if let Some(src) = src
            && !widths
            && !candidates.iter().any(|c| c.1 == 1.0)
        {
            candidates.push((src.to_string(), 1.0));
        }
        if candidates.is_empty() {
            return None;
        }
        // By density, the first of each density kept (a stable sort keeps them in their order).
        candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut unique: Vec<(String, f64)> = Vec::new();
        for c in candidates {
            if unique.last().is_none_or(|u| u.1 != c.1) {
                unique.push(c);
            }
        }
        // (One picture is that of every screen.)
        let scale = if unique.len() > 1 { self.cascade.ratio() } else { 1.0 };
        let mut i = 0;
        while i + 1 < unique.len() {
            let next = unique[i + 1].1;
            if next < scale {
                i += 1;
                continue;
            }
            let current = unique[i].1;
            if (scale <= 1.0 && scale > current) || scale >= (current * next).sqrt() {
                i += 1;
            }
            break;
        }
        Some(unique.swap_remove(i.min(unique.len() - 1)))
    }

    /// The sizes attribute's length (HTML §4.8.4.3.11): its first entry whose media condition holds; 100vw without one.
    fn source_size(&mut self, sizes: Option<&str>) -> f64 {
        for entry in super::paint::split_top_level(sizes.unwrap_or(""), ',') {
            let item = entry.trim();
            if item.is_empty() {
                continue;
            }
            // Its length is its last token (a function's whole call); what is before it, its media condition.
            let chars: Vec<(usize, char)> = item.char_indices().collect();
            let start: usize;
            if item.ends_with(')') {
                let mut depth = 0;
                let mut k = chars.len() as isize - 1;
                while k >= 0 {
                    let ch = chars[k as usize].1;
                    depth += if ch == ')' { 1 } else if ch == '(' { -1 } else { 0 };
                    if depth == 0 {
                        break;
                    }
                    k -= 1;
                }
                while k > 0 && (chars[k as usize - 1].1.is_ascii_alphabetic() || chars[k as usize - 1].1 == '-') {
                    k -= 1;
                }
                // A condition's parenthesis, with no length after it: not an entry.
                if k < 0 || chars[k as usize].1 == '(' {
                    continue;
                }
                start = chars[k as usize].0;
            } else {
                start = item.rfind([' ', '\t', '\n', ')']).map_or(0, |p| p + 1);
            }
            let (length, condition) = (&item[start..], item[..start].trim());
            if !condition.is_empty() && self.cascade.evaluate(condition) == Some(false) {
                continue;
            }
            if let Some(px) = self.size_length(length) {
                return px;
            }
        }
        self.viewport_width
    }

    /// A source size's length in CSS px, as a media query's (`Cascade::media_length`): with its math (`sizes="calc(50vw -
    /// 20px)"`, taken for no length before, was the window's width).
    fn size_length(&mut self, length: &str) -> Option<f64> {
        self.cascade.media_length(&super::lower_invariant(length.trim())).filter(|px| *px >= 0.0)
    }

    /// The element's background images, the top one with the lower ones chained under it (`Image::under`): every
    /// layer's url() the host may load and gradient (`gradient`), with its layer's size, position and repeat (the shorter
    /// lists repeated, CSS Backgrounds 3 §2.2). A layer that cannot be drawn is left out and reported (the C# `Backdrop`).
    pub(crate) fn backdrop(&mut self, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        let images: Vec<String> = match (&c.background_layers, &c.background_url) {
            (Some(layers), _) => layers.clone(),
            (None, Some(single)) => vec![format!("url({single})")],
            (None, None) => Vec::new(),
        };
        let mut below: Option<Image> = None;
        for i in (0..images.len()).rev() {
            let Some(mut layer) = self.layer_image(&images[i], c, paint) else { continue };
            let pick = |list: &Option<Vec<String>>, fallback: &str| match list {
                Some(l) if !l.is_empty() => l[i % l.len()].clone(),
                _ => fallback.to_string(),
            };
            layer.is_background = true;
            layer.size = self.size_at_density(&images[i], pick(&c.background_sizes, &c.background_size));
            layer.position = pick(&c.background_positions, &c.background_position);
            layer.repeat = pick(&c.background_repeats, &c.background_repeat);
            let boxed = |b: String| match b.as_str() {
                "border-box" => crate::node::BACKGROUND_CLIP_BORDER_BOX,
                "content-box" => crate::node::BACKGROUND_CLIP_CONTENT_BOX,
                "text" => crate::node::BACKGROUND_CLIP_TEXT,
                "border-area" => crate::node::BACKGROUND_CLIP_BORDER_AREA,
                _ => crate::node::BACKGROUND_CLIP_PADDING_BOX,
            };
            layer.origin = boxed(pick(&c.background_origins, &"padding-box".to_string()));
            layer.clip = boxed(pick(&c.background_clips, &c.background_clip.clone().unwrap_or_else(|| "border-box".into())));
            layer.alpha = if c.visible { c.group_opacity() } else { 0.0 };
            layer.under = below.take().map(Box::new);
            below = Some(layer);
        }
        below
    }

    /// The mask's picture, its top layer with the lower ones under it (`Image::under`), each from its origin box, in its
    /// clip box (the border box, both, unless said otherwise) and put with the ones under it as its composite says; None
    /// for none (the C# host's `MaskOf`, 188d523e, draws the first).
    pub(crate) fn mask_of(&mut self, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        use super::paint::split_top_level;
        use crate::node::{self, *};
        let pictures = split_top_level(c.mask_image.as_deref()?, ',');
        let list = |l: &Option<String>| l.as_deref().map(|l| split_top_level(l, ',')).unwrap_or_default();
        let (sizes, positions, repeats) = (list(&c.mask_size), list(&c.mask_position), list(&c.mask_repeat));
        let (origins, clips, composites) = (list(&c.mask_origin), list(&c.mask_clip), list(&c.mask_composite));
        let modes = list(&c.mask_mode);
        let pick = |list: &[String], i: usize, initial: &str| if list.is_empty() { initial.to_string() } else { list[i % list.len()].trim().to_string() };
        let boxed = |b: String| match b.as_str() {
            "padding-box" | "padding" => BACKGROUND_CLIP_PADDING_BOX,
            "content-box" | "content" | "fill-box" => BACKGROUND_CLIP_CONTENT_BOX,
            _ => BACKGROUND_CLIP_BORDER_BOX,
        };
        let mut below: Option<Image> = None;
        for (i, layer) in pictures.iter().enumerate().rev() {
            let mut image = match self.layer_image(layer, c, paint) {
                Some(image) => image,
                // A picture not there, or not yet: transparent black, so nothing of the element shows (CSS Masking 1
                // §4.1: an icon drawn by its mask stays unseen, not a square of its colour). One of this document
                // (`url(#id)`, an svg mask) is not read: the element is drawn whole.
                None => match super::paint::url(layer, &mut HashSet::new()).filter(|url| !url.starts_with('#')) {
                    Some(url) => Image::new(&url),
                    None => continue,
                },
            };
            image.is_background = true;
            image.size = pick(&sizes, i, "auto");
            image.position = pick(&positions, i, "0% 0%");
            image.repeat = pick(&repeats, i, "repeat");
            image.alpha = 1.0;
            (image.origin, image.clip) = (boxed(pick(&origins, i, "border-box")), boxed(pick(&clips, i, "border-box")));
            image.composite = match pick(&composites, i, "add").as_str() {
                "subtract" => node::MASK_SUBTRACT,
                "intersect" => node::MASK_INTERSECT,
                "exclude" => node::MASK_EXCLUDE,
                _ => node::MASK_ADD,
            };
            if modes.get(i % modes.len().max(1)).is_some_and(|mode| mode.trim() == "luminance") {
                if crate::gradient::is_gradient(&image.address) {
                    image.address = crate::gradient::luminance(&image.address);
                } else {
                    image.composite |= node::MASK_LUMINANCE;
                }
            }
            image.under = below.take().map(Box::new);
            below = Some(image);
        }
        below
    }

    // One layer's image: a url() the host may load, or a gradient it draws; None for none or what cannot be drawn.
    pub(crate) fn layer_image(&mut self, image: &str, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        let lower = image.trim().to_lowercase();
        if lower.contains("gradient(") {
            thread_local! {
                static KNOWN: std::cell::RefCell<crate::known::Known<Rc<str>>> = std::cell::RefCell::default();
            }
            let read = |this: &mut Self, gradient: &str| {
                let canonical = this.gradient_text(gradient, c);
                crate::gradient::Gradient::parse(&canonical).map(|_| Rc::from(format!("{}{canonical}", crate::gradient::PREFIX)))
            };
            // Read once (`known.rs`) for what it says of this element: its lengths in pixels, and its colour where it is
            // named. (In a zoom, those in pixels are scaled as they are read, and would be twice.)
            let address = if c.zoom == 1.0 {
                let resolved = self.resolve_units(&lower, c.font_size, self.root_font_size, c);
                let coloured = resolved.contains("currentcolor").then(|| format!("{:08x} {resolved}", c.color));
                crate::known::known_or(&KNOWN, coloured.as_deref().unwrap_or(&resolved), || read(self, &resolved))
            } else {
                read(self, &lower)
            };
            if let Some(address) = address {
                return Some(Image::new(&address));
            }
            paint.insert("background gradient not read (a grey fill where no colour is under it)".into());
            return None;
        }
        if !lower.contains("url(") {
            return None;
        }
        let url = super::paint::url(image, &mut HashSet::new())?;
        let Some(address) = self.options.resolve_image.as_ref().and_then(|r| r(&url)) else {
            if !crate::site::picture_coming() {
                paint.insert("background image that may not load here (a grey fill where no colour is under it)".into());
            }
            return None;
        };
        Some(Image::new(&address))
    }

    // A gradient's text for `gradient::Gradient`: its colours as #rrggbbaa (currentcolor the element's colour), its lengths
    // in px or %, the rest as written.
    fn gradient_text(&mut self, gradient: &str, c: &Computed) -> String {
        let Some(open) = gradient.find('(') else { return gradient.to_string() };
        if !gradient.ends_with(')') {
            return gradient.to_string();
        }
        let mut arguments = super::paint::split_top_level(&gradient[open + 1..gradient.len() - 1], ',');
        let mut name = gradient[..open].trim();
        if name == "-webkit-gradient" {
            return match oldest_gradient(&arguments) {
                Some(standard) => self.gradient_text(&standard, c),
                None => gradient.to_string(),
            };
        }
        if let Some(standard) = name.strip_prefix("-webkit-") {
            name = standard;
            unprefix_gradient(name, &mut arguments);
        }
        let (mut parts, mut modern, mut spaced) = (Vec::new(), false, false);
        for argument in arguments {
            let mut out = Vec::new();
            for token in super::paint::tokens(&argument) {
                match super::paint::try_color(&token) {
                    Some(rgba) => {
                        modern |= ["ok", "lab(", "lch(", "color("].iter().any(|f| token.starts_with(f)) || token.starts_with("color-mix(") || token.contains("(from ");
                        // (Its colour first, wherever the stop writes it: `10% red` is `red 10%`.)
                        out.insert(0, format!("#{:08x}", rgba.unwrap_or(c.color)));
                    }
                    None => {
                        spaced |= parts.is_empty() && token == "in";
                        out.push(self.units(&token, c));
                    }
                }
            }
            parts.push(out.join(" "));
        }
        // Without a space of its own, one with a colour that is not of sRGB's old syntaxes mixes in Oklab (CSS Color 4 §12.1).
        if modern && !spaced && let Some(first) = parts.first_mut() {
            if first.starts_with('#') {
                parts.insert(0, "in oklab".into());
            } else {
                first.push_str(" in oklab");
            }
        }
        format!("{name}({})", parts.join(", "))
    }

    /// What text can be measured in (see the C# `CheckText`).
    pub(crate) fn check_text(&mut self, c: &Computed, sink: &mut HashSet<String>) {
        let face = self.face_of(c);
        if let Some(faces) = &self.options.font_faces {
            if !faces.contains(&crate::var_instance::base_face(&face)) {
                sink.insert(format!("text in a font the host does not measure ({face})"));
            }
        }
        if !matches!(c.text_align.as_str(), "start" | "left" | "match-parent" | "center" | "right" | "end" | "justify" | "-webkit-center" | "-webkit-left" | "-webkit-right") {
            sink.insert(format!("text-align: {} on text", c.text_align));
        }
        if !matches!(c.white_space.as_str(), "normal" | "nowrap" | "pre" | "pre-wrap" | "pre-line" | "break-spaces") {
            sink.insert(format!("white-space: {} on text", c.white_space));
        }
        for (property, value) in c.text_other.iter() {
            // Upper and lower case are the text's own characters changed, which the leaf carries; a first line's
            // indent, the room after spaces (document ABI 38) and kerning off (39) are the core's text fields.
            let compiled = match property.as_str() {
                "text-transform" => value == "uppercase" || value == "lowercase" || value == "capitalize" || value == "math-auto",
                "text-indent" => super::build::text_indent_of(c).is_some(),
                "word-spacing" => super::build::word_spacing_of(c).is_some(),
                "font-kerning" => value == "none",
                // A variable font's axes (`var_instance::optical_face`).
                "font-optical-sizing" | "font-variation-settings" => true,
                // How large it is drawn (`var_instance::adjusted_face`).
                "font-size-adjust" => true,
                // Which of its glyphs (`var_instance::featured_face`).
                "font-feature-settings" | "font-variant-numeric" | "font-variant-ligatures" | "font-variant-alternates" | "font-variant-caps" => true,
                // An svg's, inherited through the text's box.
                p if SVG_INHERITED.contains(&p) => true,
                // Whether a missing bold or italic is made (`weighted_face_of`), or a small capital (`small_caps`).
                "font-synthesis-weight" | "font-synthesis-style" | "font-synthesis-small-caps" => true,
                // Its strokes' weight on macOS (bundle: the text style's bit 8).
                "-webkit-font-smoothing" => true,
                // Where the last line goes (document ABI 48, text_align's bits 8 to 11).
                "text-align-last" | "text-justify" | "text-autospace" => true,
                // How its lines are scaled (text_flags bits 9 to 14).
                "text-fit" => true,
                // What generated content writes (`pseudo::quote_mark`).
                "quotes" | "image-orientation" => true,
                // Where a ruby's annotations go (`ruby.rs`).
                "ruby-align" | "ruby-position" | "ruby-overhang" => true,
                // Its marks, drawn by the host (`emphasis.rs`).
                "text-emphasis-style" | "text-emphasis-color" | "text-emphasis-position" => true,
                // Its glyphs' outlines, drawn by the host (`text_stroke.rs`).
                "-webkit-text-stroke-width" | "-webkit-text-stroke-color" => true,
                // The baseline of vertical lines (text_flags bits 16 and 17).
                "text-orientation" | "text-combine-upright" => true,
                // Which characters may start a line, and the tab stops (text_flags bits 21 to 31).
                "line-break" => matches!(value.as_str(), "loose" | "normal" | "strict" | "anywhere"),
                "tab-size" => super::build::tab_size_of(c).is_some() || !matches!(c.white_space.as_str(), "pre" | "pre-wrap" | "break-spaces"),
                // The underline's place, drawn by the host (bundle prop UNDERLINE_OFFSET).
                "text-underline-offset" => super::build::underline_offset_of(c).is_some(),
                // The lines' thickness, drawn by the host (bundle prop DECORATION_THICKNESS).
                "text-decoration-thickness" => value == "from-font" || super::build::decoration_thickness_of(c).is_some(),
                // How words break (document ABI 41, text_flags; keep-all is normal in the core, as it breaks no CJK).
                "overflow-wrap" => value == "break-word" || value == "anywhere",
                // Where words may be hyphenated (`text_leaf_split`).
                "hyphens" => value == "none" || value == "auto",
                "hyphenate-limit-chars" | "hyphenate-character" => true,
                "word-break" => value == "break-all" || value == "keep-all" || value == "break-word",
                // How a block container's lines are chosen (text_flags bits 19 and 20).
                "text-wrap-style" => matches!(value.as_str(), "balance" | "pretty" | "auto" | "stable"),
                _ => false,
            };
            if !compiled {
                sink.insert(format!("{property}: {value} on text"));
            }
        }
    }

    /// The face a text is drawn in (see the C# `FaceOf`): a variable font's at the text's optical size and
    /// `font-variation-settings` (`var_instance::optical_face`).
    pub(crate) fn face_of(&self, c: &Computed) -> String {
        let face = self.own_face_of(c);
        self.size_adjusted(&face, c, &face).unwrap_or(face)
    }

    /// `face`, larger or smaller as `font-size-adjust` says (`var_instance::adjusted_face`); `from-font` is the measure
    /// of `first`, the face of the text's family. None when it stays as it is.
    pub(super) fn size_adjusted(&self, face: &str, c: &Computed, first: &str) -> Option<String> {
        let (basis, part) = crate::var_instance::size_adjust(c.text_other.get("font-size-adjust")?)?;
        let part = part.or_else(|| crate::var_instance::aspect(first, basis))?;
        crate::var_instance::adjusted_face(face, basis, part)
    }

    /// `font-size-adjust` as `getComputedStyle` gives it: `from-font` is the measure the font has.
    pub(super) fn size_adjust_of(&self, c: &Computed) -> String {
        let Some(written) = c.text_other.get("font-size-adjust") else { return "none".to_string() };
        let Some((basis, None)) = crate::var_instance::size_adjust(written) else { return written.clone() };
        let Some(part) = crate::var_instance::aspect(&self.own_face_of(c), basis) else { return written.clone() };
        written.replace("from-font", &crate::values::format((part * 1e6).round() / 1e6))
    }

    /// What the @font-face rule of a text's face asks for all its texts; None in the common case.
    fn rule_settings(&self, c: &Computed) -> Option<&crate::cascade::FaceSettings> {
        if !self.rules_set.get() {
            return None;
        }
        self.settings_at(self.found_face(c).1)
    }

    /// The settings of the @font-face rule at a place `face_settings` gave.
    fn settings_at(&self, rule: Option<usize>) -> Option<&crate::cascade::FaceSettings> {
        self.cascade.font_faces.get(rule?)?.settings.as_deref()
    }

    /// The place of the @font-face rule `matched_face` found a face by, when it has settings of its own.
    fn face_settings(&self, family: &str, weight: i32, italic: bool) -> Option<usize> {
        let mut rules = self.cascade.font_faces.iter().enumerate().rev().filter(|(_, r)| r.family == family && r.italic == italic && !r.sources.is_empty());
        let (place, rule) = rules.find(|(_, r)| (r.weight.0..=r.weight.1).contains(&weight))?;
        rule.settings.is_some().then_some(place)
    }

    /// Whether the @font-face rule of a text's face keeps its letters apart, and the text says nothing of it.
    pub(super) fn unligated_by_rule(&self, c: &Computed) -> bool {
        let Some(rule) = self.rule_settings(c) else { return false };
        let told = |name: &str| c.text_other.get(name).map(String::as_str).unwrap_or("");
        super::build::asked_ligatures(&rule.features) == Some(false)
            && super::build::asked_ligatures(told("font-feature-settings")).is_none()
            && !["font-variant-ligatures", "font-variant-numeric"].iter().any(|name| told(name).split_ascii_whitespace().any(|w| w == "common-ligatures"))
    }

    /// The face of a text before `font-size-adjust`.
    fn own_face_of(&self, c: &Computed) -> String {
        let (face, rule) = self.found_face(c);
        let rule = self.settings_at(rule);
        let auto = c.text_other.get("font-optical-sizing").map(String::as_str) != Some("none");
        let settings = c.text_other.get("font-variation-settings").map(String::as_str).unwrap_or("");
        let under = rule.map_or("", |r| r.variations.as_str());
        let both = if under.is_empty() || settings.is_empty() { None } else { Some(format!("{under}, {settings}")) };
        let settings = both.as_deref().unwrap_or(if settings.is_empty() { under } else { settings });
        let face = crate::var_instance::optical_face(&face, c.font_size, auto, settings).unwrap_or(face);
        let told = |name: &str| c.text_other.get(name).map(String::as_str).unwrap_or("");
        let (numeric, features, alternates) = (told("font-variant-numeric"), told("font-feature-settings"), told("font-variant-alternates"));
        let caps = told("font-variant-caps");
        let caps = if caps.is_empty() { "" } else { super::small_caps::own_features(&face, caps).unwrap_or("") };
        let under = rule.map_or("", |r| r.features.as_str());
        if numeric.is_empty() && features.is_empty() && alternates.is_empty() && caps.is_empty() && under.is_empty() {
            return face;
        }
        // (The alternates first: font-feature-settings wins over them. The last rule that names one is the one read.)
        let family = if alternates.is_empty() { String::new() } else { self.family_of(c) };
        // (Of a font the page brings alone: Edge 159 draws an installed one's as if none was asked.)
        let own = || self.cascade.font_faces.iter().any(|r| r.family == family && !r.face.is_empty()) || crate::site::site_family(&face).is_some();
        let alternates = if alternates.is_empty() || !own() {
            String::new()
        } else {
            crate::var_instance::alternate_settings(alternates, |kind, name| {
                let rules = self.cascade.font_faces.iter().rev().filter(|r| r.family == family);
                rules.flat_map(|r| r.alternates.iter().rev()).find(|a| a.0 == kind && a.1 == name).map(|a| a.2.clone())
            })
        };
        let settings = match (alternates.is_empty(), features.is_empty()) {
            (true, _) => features.to_string(),
            (false, true) => alternates,
            _ => format!("{alternates}, {features}"),
        };
        let settings = if caps.is_empty() { settings } else { format!("{caps}, {settings}") };
        // (The rule's under all of the text's, its figures' too.)
        let settings = if under.is_empty() { settings } else { format!("{under}, {}, {settings}", crate::var_instance::numeric_settings(numeric)) };
        crate::var_instance::featured_face(&face, numeric, &settings).unwrap_or(face)
    }

    /// The face of the text's family and weight.
    pub(super) fn weighted_face_of(&self, c: &Computed) -> String {
        self.found_face(c).0
    }

    /// The face of the text's family and weight, and the @font-face rule with settings of its own it came of
    /// (`face_settings`): both found once, as the rule asked again for each text matched every face of the family anew
    /// (MDN, whose variable font has settings: 200 of the 460 million instructions its page is opened in).
    fn found_face(&self, c: &Computed) -> super::FoundFace {
        let italic = c.slanted();
        // What the face lacks a browser makes, unless the page says not to (`font-synthesis`).
        let made = |what: &str| c.text_other.get(what).is_none_or(|v| v != "none");
        let style = (italic, made("font-synthesis-weight"), made("font-synthesis-style"));
        // (Found once for each family list, language, weight and slant while the faces and families known stay those
        // counted: VS Code's long font list was walked, lowered and its faces' names formatted for each element and
        // text built, a sixth of what building an element took.)
        let known = (self.options.font_faces.as_ref().map_or(0, |f| f.len()), self.options.installed_families.as_ref().map_or(0, |f| f.len()));
        {
            let memo = self.face_memo.borrow();
            if memo.0 == known
                && let Some(found) = memo.1.get(c.font_family.as_str()).and_then(|list| {
                    list.iter().find(|(lang, weight, i, _)| lang.as_deref() == c.lang.as_deref() && *weight == c.font_weight && *i == style)
                })
            {
                return found.3.clone();
            }
        }
        let (found, late, _) = crate::site::with_lateness(|| {
            let family = self.family_of(c);
            let (mut face, mut weight, slanted) = self.matched_face(&family, c.font_weight, italic);
            let rule = self.face_settings(&family, weight, slanted);
            if rule.is_some() {
                self.rules_set.set(true);
            }
            // (A variable font declared for a range of weights has them all, not only the hundreds matched above: the weight
            // asked, within the range.)
            if c.font_weight != weight
                && let Some((low, high)) = self.weight_range(&family, slanted, c.font_weight, weight)
                && let Some(exact) = crate::var_instance::face_at_weight(&family, &face, c.font_weight.clamp(low, high))
            {
                (face, weight) = (exact, c.font_weight.clamp(low, high));
            }
            // One variable file holds every weight of macOS's system font: the face named is its regular one. (A family with
            // faces of its own for its weights has them matched above.)
            let alone = !self.options.font_faces.as_ref().is_some_and(|faces| {
                WEIGHT_NAMES.iter().any(|&(suffix, _)| !suffix.is_empty() && faces.contains(&format!("{family} {suffix}")))
            });
            let platform = if alone { crate::var_instance::platform_weight(&face, c.font_weight) } else { None };
            let face = platform.unwrap_or_else(|| {
                let (bold, lean) = (style.1 && c.font_weight >= 600 && weight < 600, style.2 && italic && !slanted);
                crate::var_instance::synthetic_face(&family, &face, bold, lean).unwrap_or(face)
            });
            (face, rule)
        });
        // (While a font is to come, each element that asks for it is noted: `site::font_there`.)
        if late {
            return found;
        }
        let mut memo = self.face_memo.borrow_mut();
        if memo.0 != known {
            *memo = (known, HashMap::new());
        }
        memo.1.entry(c.font_family.to_string()).or_default().push((c.lang.as_deref().map(str::to_string), c.font_weight, style, found.clone()));
        found
    }

    /// The range of weights an @font-face rule of `family` declares that holds the weight asked, else the one matched. A rule
    /// that declares none is a normal one beside others that do (`add_site_faces`).
    fn weight_range(&self, family: &str, italic: bool, asked: i32, matched: i32) -> Option<(i32, i32)> {
        let own = || self.cascade.font_faces.iter().rev().filter(|r| r.family == family && r.italic == italic).map(|r| r.weight);
        let declared = own().any(|w| w != crate::cascade::ANY_WEIGHT);
        let holding = |weight: i32| own().find(|w| w.0 < w.1 && (w.0..=w.1).contains(&weight) && !(declared && *w == crate::cascade::ANY_WEIGHT));
        holding(asked).or_else(|| holding(matched))
    }

    /// The face of `family` for `weight` (`matched_face`).
    fn weighted_face(&self, family: &str, weight: i32, italic: bool) -> String {
        self.matched_face(family, weight, italic).0
    }

    /// The face of `family` for `weight`, as CSS Fonts 4 §5.2 matches weights, among the faces the platform has, with
    /// its own weight and whether it is an italic: a family with none of the slant asked has its others (before, an
    /// `<em>` in a web font without an italic was in no face at all, drawn in the standard font).
    fn matched_face(&self, family: &str, weight: i32, italic: bool) -> (String, i32, bool) {
        let name = |suffix: &str, italic: bool| format!("{}{}", if suffix.is_empty() { family.to_string() } else { format!("{family} {suffix}") }, if italic { " italic" } else { "" });
        let fallback = format!("{family}{}{}", if weight >= 600 { " bold" } else { "" }, if italic { " italic" } else { "" });
        let Some(faces) = &self.options.font_faces else { return (fallback, weight, italic) };
        // (A site's face is its family's alone: "Some Light" at 400 is not "Some" at 300.)
        // (Nor is a family whose own name ends in a weight the shorter one's: Chromium 152 on macOS draws Arial at 900 in its
        // bold. DirectWrite does have Arial Black among Arial's.)
        let apart = |n: &str| n != family && self.options.weight_matching == super::WeightMatching::Css && crate::site::names_a_family(n);
        let own = |n: &str| faces.contains(n) && crate::site::site_family(n).is_none_or(|f| f == family) && !apart(n);
        let of = |italic: bool| -> Vec<(String, i32)> { WEIGHT_NAMES.iter().map(|&(s, w)| (name(s, italic), w)).filter(|(n, _)| own(n)).collect() };
        // (A face whose font no source gives is matched all the same: a browser then takes the list's next family,
        // `family_draws`, not another of this one's weights.)
        for slanted in [italic, !italic] {
            let mut available = of(slanted);
            while !available.is_empty() {
                let best = self.nearest_weight(&available, weight);
                if crate::site::face_is_there(&available[best].0) {
                    let (face, weight) = available.swap_remove(best);
                    return (face, weight, slanted);
                }
                available.remove(best);
            }
        }
        (fallback, weight, italic)
    }

    /// The place among `available` (faces and their weights, one at least) of the one `weight` is drawn in.
    fn nearest_weight(&self, available: &[(String, i32)], weight: i32) -> usize {
        // On Windows, as DirectWrite matches them (Edge leaves installed fonts to it): the nearest weight, on a tie the
        // lighter below 400 and the heavier from it (the first of equals, as LINQ's stable OrderBy).
        if self.options.weight_matching == super::WeightMatching::DirectWrite {
            return (0..available.len()).min_by_key(|&i| ((available[i].1 - weight).abs(), if weight < 400 { available[i].1 } else { -available[i].1 })).unwrap_or(0);
        }
        // Stable orderings, as LINQ's OrderBy and OrderByDescending.
        let up = |filter: &dyn Fn(i32) -> bool| {
            let mut v: Vec<usize> = (0..available.len()).filter(|&i| filter(available[i].1)).collect();
            v.sort_by_key(|&i| available[i].1);
            v
        };
        let down = |filter: &dyn Fn(i32) -> bool| {
            let mut v: Vec<usize> = (0..available.len()).filter(|&i| filter(available[i].1)).collect();
            v.sort_by_key(|&i| std::cmp::Reverse(available[i].1));
            v
        };
        let order: Vec<usize> = if (400..=500).contains(&weight) {
            let mut o = up(&|w| w >= weight && w <= 500);
            o.extend(down(&|w| w < weight));
            o.extend(up(&|w| w > 500));
            o
        } else if weight < 400 {
            let mut o = down(&|w| w <= weight);
            o.extend(up(&|w| w > weight));
            o
        } else {
            let mut o = up(&|w| w >= weight);
            o.extend(down(&|w| w < weight));
            o
        };
        order.first().copied().unwrap_or(0)
    }

    /// How a family the host is told of draws `c`'s text: None for one of the page's own whose font for it no source gives,
    /// which a browser passes over for the list's next; Some(false) for one whose rules' ranges leave out the space: its
    /// characters are drawn in it, but it is never the list's first font, whose metrics lines take (CSS Fonts 4 §5.2;
    /// Blink's `FontFallbackList::DeterminePrimarySimpleFontData`).
    fn family_draws(&self, family: &str, c: &Computed) -> Option<bool> {
        if !self.cascade.font_faces.iter().any(|r| r.family == family) {
            return Some(true);
        }
        let face = self.matched_face(family, c.font_weight, c.slanted()).0;
        let spaced = || crate::site::face_segments(&face).is_none_or(|all| all.iter().any(|s| crate::cascade::range_covers(&s.ranges, 0x20)));
        crate::site::face_reads(&face).then(spaced)
    }

    /// `family_draws` of the next family in a text's list, `late` whether one before it is to come: a browser asks for the
    /// first alone, and sets the text meanwhile in the first that is there. (Before, each family's font was fetched, and
    /// what was set in the first built once more when another's came.)
    fn next_draws(&self, family: &str, c: &Computed, late: &mut bool) -> Option<bool> {
        let (draws, to_come, _) = crate::site::with_lateness(|| crate::site::without_asking(*late, || self.family_draws(family, c)));
        *late |= to_come;
        draws
    }

    /// The families without the space (`family_draws`) that come in a text's list before the one it is set in.
    fn spaceless_families(&self, c: &Computed) -> Vec<String> {
        let mut out = Vec::new();
        let Some(installed) = self.options.installed_families.as_ref().filter(|_| self.spaceless.get()) else { return out };
        let script = crate::fallback::script_of(c.lang.as_deref());
        let mut late = false;
        for listed in c.font_family.split(',') {
            let Some((name, generic)) = self.listed_family(listed, script) else { continue };
            if generic.is_some() {
                break;
            }
            match installed.contains(&name).then(|| self.next_draws(&name, c, &mut late)).flatten() {
                Some(true) => break,
                Some(false) => out.push(name),
                None => {}
            }
        }
        out
    }

    /// A family of a list, its name in lower case, and its font where it is a generic one; None for no name. (In quotes a name
    /// is a font's own, whatever it says: Chromium 152 passes `"sans-serif"` over; a host that does not list its fonts has
    /// the generic one.)
    fn listed_family(&self, listed: &str, script: &str) -> Option<(String, Option<&'static str>)> {
        let listed = listed.trim();
        let name = super::lower_invariant(listed.trim_matches(['"', '\'']));
        let quoted = listed.starts_with(['"', '\'']) && self.options.installed_families.is_some();
        if name.is_empty() || quoted && matches!(name.as_str(), "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy" | "math") {
            return None;
        }
        let generic = self.generic_family(&name, script);
        // One the machine lacks, by the other name its font has, when it has that one.
        let other = match &self.options.installed_families {
            Some(installed) if generic.is_none() && !installed.contains(&name) => crate::fallback::other_name(&name).filter(|other| installed.contains(*other)),
            _ => None,
        };
        Some((other.map_or(name, str::to_string), generic))
    }

    /// A generic family's font for a script (`fallback::generic`); on a page compiled for macOS (`Platform::platforms`
    /// holding `macos`), as Chromium has them there (`fallback::mac_generic`).
    fn generic_family(&self, name: &str, script: &str) -> Option<&'static str> {
        if let Some(family) = crate::fallback::embedder_generic(name) {
            return family;
        }
        let mac = self.options.platform.as_ref().is_some_and(|p| p.platforms.split(' ').any(|t| t == "macos"));
        mac.then(|| crate::fallback::mac_generic(name, script)).flatten().or_else(|| crate::fallback::generic(name, script))
    }

    /// The family a text is drawn in, in lower case. CSS's generic families and the standard font are the element's
    /// language's (Edge: sans-serif is Yu Gothic in Japanese, Microsoft YaHei in simplified Chinese...; `fallback::generic`).
    fn family_of(&self, c: &Computed) -> String {
        let script = crate::fallback::script_of(c.lang.as_deref());
        let mut late = false;
        for listed in c.font_family.split(',') {
            let Some((name, generic)) = self.listed_family(listed, script) else { continue };
            let Some(installed) = &self.options.installed_families else {
                return match generic {
                    Some(g) => g.to_string(),
                    None if name == "-apple-system" || name == "blinkmacsystemfont" => "segoe ui".to_string(),
                    None => name,
                };
            };
            if let Some(g) = generic {
                return g.to_string();
            }
            match installed.contains(&name).then(|| self.next_draws(&name, c, &mut late)).flatten() {
                Some(true) => return name,
                Some(false) => self.spaceless.set(true),
                None => {}
            }
        }
        crate::fallback::standard(script).to_string()
    }

    /// The families, in lower case, a text of this style may be drawn in: the one it is set in, then its fallback's.
    pub(super) fn families_of(&self, c: &Computed) -> Vec<String> {
        let mut all = self.font_group(c).0;
        all.push(self.family_of(c));
        all.extend(self.spaceless_families(c));
        all
    }

    /// The font group a text's fallback goes through after its face (Blink's FontFallbackList, then its standard font):
    /// the families of its list after the one it is set in (the generic ones as its language has them), then its
    /// language's standard font; its list's first family; whether monospace is among its generic families.
    fn font_group(&self, c: &Computed) -> (Vec<String>, String, bool) {
        let script = crate::fallback::script_of(c.lang.as_deref());
        let primary = self.family_of(c);
        let mut rest: Vec<String> = Vec::new();
        let mut first: Option<String> = None;
        let (mut past, mut monospace) = (false, false);
        for listed in c.font_family.split(',') {
            let Some((name, generic)) = self.listed_family(listed, script) else { continue };
            monospace |= name == "monospace";
            let resolved = generic.map_or(name, str::to_string);
            if first.is_none() {
                first = Some(resolved.clone());
            }
            if past {
                if resolved != primary && !rest.contains(&resolved) {
                    rest.push(resolved);
                }
            } else if resolved == primary {
                past = true;
            }
        }
        let standard = crate::fallback::standard(script).to_string();
        if standard != primary && !rest.contains(&standard) {
            rest.push(standard);
        }
        (rest, first.unwrap_or(primary), monospace)
    }

    /// The runs of a text its face lacks characters of, each with the face that draws it (None: its own), from
    /// `CompileOptions::font_fallback`; None when the face has every character (or nothing is asked: text of printable
    /// ASCII only, which every face the platform names has).
    ///
    /// A site's face of several @font-face rules (unicode-range subsets) is Chromium's segmented font face: each
    /// character is drawn in the first of its rules (the last declared first) whose range holds it and whose file has
    /// it; the characters none of them has go on to the font group and the system's fallback, as a face's own.
    pub(crate) fn fallback_runs(&self, text: &str, face: &str, c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        let Some(emoji) = crate::fallback::emoji_runs(text) else { return self.normal_runs(text, face, c) };
        let mut parts = Vec::new();
        let ordinary = |part: &str, parts: &mut Vec<_>| {
            if !part.is_empty() {
                parts.extend(self.normal_runs(part, face, c).unwrap_or_else(|| vec![(part.to_owned(), None)]));
            }
        };
        let mut at = 0;
        for range in emoji {
            ordinary(&text[at..range.start], &mut parts);
            at = range.end;
            parts.push((text[range].to_owned(), Some(crate::fallback::EMOJI_FACE.to_owned())));
        }
        ordinary(&text[at..], &mut parts);
        Some(parts)
    }

    fn normal_runs(&self, text: &str, face: &str, c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        let before: Vec<_> = self.spaceless_families(c).iter().filter_map(|f| crate::site::face_segments(&self.fallback_face(f, c)?)).collect();
        if before.is_empty() {
            return self.face_runs(text, face, c);
        }
        // The characters of the families passed over for the first font are drawn in them; the text between, as it is.
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        let mut from = 0;
        let between = |parts: &mut Vec<_>, text: &str| {
            if !text.is_empty() {
                parts.extend(self.face_runs(text, face, c).unwrap_or_else(|| vec![(text.to_string(), None)]));
            }
        };
        for (at, ch) in text.char_indices() {
            let code = ch as u32;
            let drawn_in = before.iter().flat_map(|all| all.iter()).find(|s| crate::cascade::range_covers(&s.ranges, code) && s.font().is_some_and(|f| f.has(code)));
            let Some(segment) = drawn_in else { continue };
            between(&mut parts, &text[from..at]);
            match parts.last_mut() {
                Some(last) if from == at && last.1.as_deref() == Some(segment.face.as_str()) => last.0.push(ch),
                _ => parts.push((ch.to_string(), Some(segment.face.clone()))),
            }
            from = at + ch.len_utf8();
        }
        between(&mut parts, &text[from..]);
        parts.iter().any(|p| p.1.is_some()).then_some(parts)
    }

    /// The other files a text needs, asked for with the first of its family, which is still to come, as browsers ask for
    /// them (`unicode-range`): each character's in the first family whose rules have it. Before, they were once the first
    /// had come: a Russian or a Greek text waited for two answers, one after the other.
    pub(super) fn ask_parts(&self, text: &str, c: &Computed) {
        let italic = c.slanted();
        let mut asked = self.parts_asked.borrow_mut();
        let at = asked.iter().position(|a| a.of.0 == c.font_family && a.of.1 == c.font_weight && a.of.2 == italic).unwrap_or_else(|| {
            let (of, faces) = ((c.font_family.clone(), c.font_weight, italic), self.ranged_faces(c));
            asked.push(super::PartsAsked { of, faces, to_come: HashSet::new(), ascii: 0, others: HashSet::new() });
            asked.len() - 1
        });
        let super::PartsAsked { faces, to_come, ascii, others, .. } = &mut asked[at];
        if faces.is_empty() {
            return;
        }
        // (One to come is taken to have the character; one that turns out not to is asked past then.)
        let mut draws = |face: &str, has: &dyn Fn() -> bool| {
            to_come.contains(face) || {
                let (has, late, _) = crate::site::with_lateness(has);
                if late {
                    to_come.insert(face.to_string());
                }
                has || late
            }
        };
        for ch in text.chars() {
            let code = ch as u32;
            let first = if ch.is_ascii() {
                let before = *ascii;
                *ascii |= 1 << code;
                before != *ascii
            } else {
                others.insert(ch)
            };
            if first {
                let _ = faces.iter().any(|(face, segments)| match segments {
                    None => draws(face, &|| crate::site::face_reads(face)),
                    Some(all) => {
                        let mut holding = all.iter().filter(|s| crate::cascade::range_covers(&s.ranges, code));
                        holding.any(|s| draws(&s.face, &|| s.font().is_some_and(|f| f.has(code))))
                    }
                });
            }
        }
    }

    /// The page's own faces a text of this style may be set in before one of the platform's, each with its rules' files; none
    /// when none of the rules is for some characters only (`unicode-range`).
    fn ranged_faces(&self, c: &Computed) -> Vec<(String, Option<std::sync::Arc<Vec<crate::site::FaceSegment>>>)> {
        let mut faces = Vec::new();
        let Some(installed) = &self.options.installed_families else { return faces };
        let script = crate::fallback::script_of(c.lang.as_deref());
        for listed in c.font_family.split(',') {
            let Some((name, generic)) = self.listed_family(listed, script) else { continue };
            if generic.is_some() {
                break;
            }
            if installed.contains(&name) {
                if !self.cascade.font_faces.iter().any(|r| r.family == name) {
                    break;
                }
                let face = crate::site::without_asking(!faces.is_empty(), || self.matched_face(&name, c.font_weight, c.slanted()).0);
                let segments = crate::site::face_segments(&face);
                faces.push((face, segments));
            }
        }
        if faces.iter().all(|f| f.1.is_none()) { Vec::new() } else { faces }
    }

    /// The runs of a text (`fallback_runs`) from the family its face is of.
    fn face_runs(&self, text: &str, face: &str, c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        let Some(segments) = crate::site::face_segments(face) else { return self.engine_runs(text, face, c) };
        // (What no rule's range holds is the next family's, though the file of the face's own rule may have it.)
        let next = std::cell::OnceCell::new();
        let next_family = || next.get_or_init(|| self.font_group(c).0.iter().find_map(|family| self.fallback_face(family, c))).as_deref();
        let mut runs: Vec<(String, Option<String>)> = Vec::new();
        for ch in text.chars() {
            let code = ch as u32;
            let drawn_in = segments
                .iter()
                .find(|s| crate::cascade::range_covers(&s.ranges, code) && s.font().is_some_and(|f| f.has(code)))
                .map(|s| s.face.as_str())
                .or_else(|| {
                    let named = segments.iter().any(|s| crate::cascade::range_covers(&s.ranges, code));
                    if named || !crate::site::site_face_has(face, code).unwrap_or(false) { None } else { next_family() }
                })
                .filter(|name| *name != face);
            match runs.last_mut() {
                Some(last) if last.1.as_deref() == drawn_in => last.0.push(ch),
                _ => runs.push((ch.to_string(), drawn_in.map(str::to_string))),
            }
        }
        // The runs left in the face's own rule: what it lacks goes on to the font group and the system (`engine_runs`).
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        let mut add = |part: String, part_face: Option<String>| match parts.last_mut() {
            Some(last) if last.1 == part_face => last.0.push_str(&part),
            _ => parts.push((part, part_face)),
        };
        for (run, run_face) in runs {
            match run_face {
                Some(subset) => add(run, Some(subset)),
                None => match self.engine_runs(&run, face, c) {
                    Some(inner) => inner.into_iter().for_each(|(p, f)| add(p, f)),
                    None => add(run, None),
                },
            }
        }
        if parts.len() > 1 || parts.first().is_some_and(|p| p.1.is_some()) { Some(parts) } else { None }
    }

    /// The runs of a text its face lacks characters of, from the engine's fallback (`fallback_runs` without subsets).
    fn engine_runs(&self, text: &str, face: &str, c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        // A site's own face that has every character needs no fallback; one that lacks some (even of ASCII: an icon
        // font, a subset without Latin) is asked about, as a face of the platform is about the rest.
        let site_font = crate::site::site_face_font(face);
        let site_face = site_font.is_some();
        if text.contains(' ')
            && site_font.as_ref().is_some_and(|font| !font.has(0x20))
            && let Some(parts) = self.spaced_runs(text, face, c)
        {
            return Some(parts);
        }
        if let Some(font) = &site_font
            && text.chars().all(|ch| ch.is_whitespace() || font.has(ch as u32))
        {
            return None;
        }
        // (A text whose characters were each found in the face already is not asked about again: an accent or a curly
        // quote sent every other text of a French page to CoreText, 4 % of the page's compilation.)
        let printable = |ch: char| (' '..='~').contains(&ch);
        if !site_face
            && (text.chars().all(printable)
                || self.own_characters.borrow().get(face).is_some_and(|own| text.chars().all(|ch| printable(ch) || own.contains(&ch))))
        {
            return None;
        }
        let (rest, first, monospace) = self.font_group(c);
        if let Some(parts) = self.listed_runs(text, face, &rest, c) {
            return Some(parts);
        }
        let fallback = self.options.font_fallback.as_ref()?;
        let request = crate::fallback::FallbackRequest {
            // (A space its face lacks is set with the face's own space glyph, `TrueType::missing_space`: asked as one.)
            text: text.replace(['\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200A}', '\u{202F}', '\u{205F}'], " "),
            face: face.to_string(),
            families: rest,
            first_family: first,
            weight: c.font_weight,
            italic: c.slanted(),
            monospace,
            locale: c.lang.as_deref().unwrap_or_default().to_string(),
        };
        let runs = fallback(&request);
        if runs.is_empty() || runs.iter().all(|r| r.family.is_none()) {
            if !site_face && crate::site::face_file(face).is_some() {
                let mut own = self.own_characters.borrow_mut();
                own.entry(face.to_string()).or_default().extend(text.chars().filter(|&ch| !printable(ch) && asked_alone(ch)));
            }
            return None;
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        let mut at = 0usize;
        for run in &runs {
            let length = run.length.min(units.len() - at);
            if length == 0 {
                break;
            }
            let run_face = run.family.as_deref().and_then(|family| self.fallback_face(family, c));
            let part = String::from_utf16_lossy(&units[at..at + length]);
            match parts.last_mut() {
                Some(last) if last.1 == run_face => last.0.push_str(&part),
                _ => parts.push((part, run_face)),
            }
            at += length;
        }
        if at < units.len() {
            parts.push((String::from_utf16_lossy(&units[at..]), None));
        }
        if text.chars().any(is_accent) {
            parts = whole_clusters(parts);
        }
        if parts.len() > 1 || parts[0].1.is_some() { Some(parts) } else { None }
    }

    /// The runs of a text whose face, a font of the page's own, has no space: its spaces are drawn in the first font after
    /// it that has one, as Chromium draws what a font lacks (WPT css-fonts `font-variation-settings-descriptor-01`); they
    /// had no width, the words run together. None without such a font.
    fn spaced_runs(&self, text: &str, face: &str, c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        let has_space = |face: &String| crate::site::face_font(face).is_some_and(|font| font.has(0x20));
        let spaced = self.font_group(c).0.iter().find_map(|family| self.fallback_face(family, c).filter(has_space))?;
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        for piece in text.split_inclusive(' ') {
            let word = piece.trim_end_matches(' ');
            if !word.is_empty() {
                match self.engine_runs(word, face, c) {
                    Some(runs) => parts.extend(runs),
                    None => parts.push((word.to_string(), None)),
                }
            }
            if word.len() < piece.len() {
                match parts.last_mut() {
                    Some(last) if last.1.as_ref() == Some(&spaced) => last.0.push(' '),
                    _ => parts.push((" ".to_string(), Some(spaced.clone()))),
                }
            }
        }
        Some(parts)
    }

    /// The runs of a text whose face lacks characters that a font of the page's own has, one of the families listed after
    /// it (`rest`): the platform's fallback knows none of these. None when no such font draws any of them.
    fn listed_runs(&self, text: &str, face: &str, rest: &[String], c: &Computed) -> Option<Vec<(String, Option<String>)>> {
        if !crate::site::has_site_faces() {
            return None;
        }
        let listed: Vec<ListedFont> = rest.iter().filter_map(|family| ListedFont::of(self.fallback_face(family, c)?)).collect();
        if !listed.iter().any(|font| font.of_page) {
            return None;
        }
        let own = crate::site::face_font(face)?;
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        let (mut at, mut found) = (0, false);
        while let Some(first) = text[at..].chars().next() {
            let cluster = &text[at..at + cluster_length(&text[at..])];
            at += cluster.len();
            let own_draws = first.is_whitespace() || first.is_control() || shown(cluster).all(|ch| own.has(ch));
            // (What a font of the platform listed before draws is left to the platform's fallback, which knows that one.)
            let drawn_in = if own_draws { None } else { listed.iter().find_map(|font| Some((font.of_page, font.face_for(cluster)?))) };
            let drawn_in = drawn_in.filter(|(of_page, _)| *of_page).map(|(_, name)| name);
            found |= drawn_in.is_some();
            match parts.last_mut() {
                Some(last) if last.1.as_deref() == drawn_in => last.0.push_str(cluster),
                _ => parts.push((cluster.to_string(), drawn_in.map(str::to_string))),
            }
        }
        if !found {
            return None;
        }
        let asked = |part: (String, Option<String>)| match part.1 {
            Some(_) => vec![part],
            None => self.engine_runs(&part.0, face, c).unwrap_or_else(|| vec![part]),
        };
        Some(parts.into_iter().flat_map(asked).collect())
    }

    /// The face a fallback family draws in: its face for the text's weight and style (`weighted_face`), else its
    /// regular face; None when the host has neither (the run stays in the text's face).
    fn fallback_face(&self, family: &str, c: &Computed) -> Option<String> {
        let name = super::lower_invariant(family);
        let weighted = self.weighted_face(&name, c.font_weight, c.slanted());
        let Some(faces) = &self.options.font_faces else { return Some(weighted) };
        let face = if faces.contains(&weighted) && crate::site::face_reads(&weighted) {
            weighted
        } else if faces.contains(&name) && crate::site::face_reads(&name) {
            name
        } else {
            return None;
        };
        if c.text_other.contains_key("font-size-adjust") {
            return Some(self.size_adjusted(&face, c, &self.own_face_of(c)).unwrap_or(face));
        }
        Some(face)
    }

    /// The width of a text at a size, each of its fallback runs in the face that draws it (`CompileOptions::text_width`).
    pub(crate) fn width_of(&self, face: &str, size: f64, text: &str, c: &Computed) -> Option<f64> {
        let width = self.options.text_width.as_ref()?;
        let Some(runs) = self.fallback_runs(text, face, c) else { return width(face, size, text) };
        Some(runs.iter().map(|(part, part_face)| width(part_face.as_deref().unwrap_or(face), size, part).unwrap_or(0.0)).sum())
    }

    /// A pass starts (a page's build, a restyle): its own cache of computed values (`MatchedCache`), the one of a pass it
    /// is inside of held until it ends. LF_MATCHED_CACHE=0 turns the cache off (to compare).
    pub(crate) fn start_matched(&mut self) -> Option<MatchedCache> {
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let off = MATCHED_ON.with(|on| on.get()).map_or_else(|| *OFF.get_or_init(|| std::env::var("LF_MATCHED_CACHE").is_ok_and(|v| v.trim() == "0")), |on| !on);
        self.cascade.keep_lists(true);
        std::mem::replace(&mut self.matched, (!off).then(MatchedCache::default))
    }

    /// A pass ends: its cache dropped, the one it was inside of back. LF_TRACE_MATCHED=1: its hits and misses on stderr.
    pub(crate) fn end_matched(&mut self, held: Option<MatchedCache>, what: &str) {
        if held.is_none() {
            self.cascade.keep_lists(false);
        }
        if let Some(m) = std::mem::replace(&mut self.matched, held)
            && std::env::var_os("LF_TRACE_MATCHED").is_some()
        {
            eprintln!("trace: computed values of a {what}: {} from the cache, {} computed", m.hits, m.misses);
        }
    }

    /// The element's computed values: the cascade's declarations applied in order over what it inherits.
    pub(crate) fn compute(&mut self, element: ElementId, parent: &Computed, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>) -> Computed {
        if let Some(done) = self.computed.get(&element) {
            return Computed::clone(done);
        }
        // Only the effective language is needed before looking up the computed
        // values. A hit already includes everything inherited from this parent.
        let lang = self.dom[element].attr("lang").or_else(|| self.dom[element].attr("xml:lang"))
            .map(|lang| lang.trim().into()).or_else(|| parent.lang.clone());
        self.uses_viewport = false;
        self.reads_attributes = false;
        if !self.sibling_readers.is_empty() {
            self.sibling_readers.remove(&element);
        }
        (self.current_element, self.of_pseudo) = (Some(element), false);
        // A foreign element's style attribute is no style (only HTML, SVG and MathML elements take one).
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style") };
        self.wide_page |= inline.is_some_and(crate::css_color::is_wide);
        self.sizes_page |= inline.is_some_and(moves_sizes);
        let (declarations, pseudo) = self.cascade.cascade_shared(&self.dom, element, inline);
        let webkit_scrollbar = pseudo.read_by_element.then(|| webkit_scrollbar_width(&pseudo, sink)).flatten();
        let page_scrollbar = pseudo.iter().any(|(name, _)| *name == "-webkit-scrollbar");
        // HTML's presentational attributes: after the browser's style, under the page's.
        let mut hints = declarations.hinted(self.hints(element));
        self.base_select_hints(element, &declarations, &mut hints);
        if self.dom[element].tree == crate::html::VIEW_TRANSITION_TREE {
            self.view_transition_hints(element, &declarations, &mut hints);
        }
        self.movable_now = if self.options.states { declarations.movable(&hints, self.page_moves()) } else { None };
        let is_root_element = self.dom[element].parent.is_some_and(|p| self.dom[p].tag == "#document");
        // The pass's cache (`MatchedCache`): an element matched as one before it, under a parent of the same values,
        // computes what that one computed. Not for what sets the root's font size or the viewport's overscroll, not for
        // an element an animation gives declarations. Its visibility as drawn (`compute_visibility`) is its own, applied
        // after: the cache keeps what is computed before it. What its computation substituted (`var()`, `env()`) is
        // spent again from the pass's MAX_SUBSTITUTED_BYTES, so that the budget runs out where it would without the cache;
        // past it, the element is computed (its var() then invalid at computed-value time).
        let visibility = (self.holds_visibility && self.pass.is_some()) || !self.visibility_held.is_empty() || !self.visibility_set.is_empty();
        // (Nor for one of the top layer, whose position its declarations alone do not say.)
        let layered = self.dom[element].top_layer != 0;
        // (Of what a <details> holds, only its summary is an item: `Compilation::details_content`.)
        let around = if parent.display == "contents" { parent.parent_display.as_ref().unwrap_or(&parent.display) } else { &parent.display };
        let flows = matches!(around.as_str(), "flex" | "inline-flex" | "grid" | "inline-grid") && self.in_details_content(element);
        let key = (self.matched.is_some() && !is_root_element && self.dom[element].tag != "html" && !self.animated.contains_key(&(element, 0)) && !self.moving_over.contains_key(&(element, 0)) && !layered)
            // (That it flows there is in the sign of the width.)
            .then(|| MatchedKey::new(&declarations, &pseudo, &hints, &lang, [self.root_font_size.to_bits(), (self.viewport_width - self.viewport_bars.0).to_bits() ^ u64::from(flows) << 63, (self.viewport_height - self.viewport_bars.1).to_bits()]));
        // Even an element without declarations may compute registered custom
        // properties against its font. Keep the exact parent check in that case.
        let allow_resize = self.cascade.registered.is_empty() && !self.cascade.has_container_queries();
        if let Some((key, top)) = &key
            && let Some(found) = self.matched.as_mut().and_then(|m| {
                m.find(key, parent, super::apply::MAX_SUBSTITUTED_BYTES.saturating_sub(super::apply::substituted()), allow_resize)
            })
        {
            self.pseudo_of.insert(element, pseudo);
            let mut found = found;
            if let Some(top) = top {
                Rc::make_mut(&mut found).style.inset.top = UiLength::Points(*top);
            }
            // (Kept as the cache has it, one copy for all the elements it gave, unless drawn of its own visibility.)
            if visibility {
                self.compute_visibility(element, Rc::make_mut(&mut found));
            }
            let out = Computed::clone(&found);
            self.computed.insert(element, found);
            self.follow_scheme(element, &out);
            return out;
        }
        let mut c = Computed::inherit(parent);
        c.lang = lang;
        if flows {
            c.parent_display = Some("block".into());
        }
        // (What only this element's declarations say is not drawn or not compiled, kept apart: a computation that says
        // anything is not cached, nor one that reads the viewport or warns.)
        let (outer_sink, outer_not_drawn) = (sink, not_drawn);
        let (mut own_sink, mut own_not_drawn) = (HashSet::new(), HashSet::new());
        let (sink, not_drawn) = (&mut own_sink, &mut own_not_drawn);
        let warnings_before = self.warnings.len();
        let substituted_before = super::apply::substituted();
        let webkit_parts = pseudo.read_by_element.then(|| self.webkit_scrollbar_parts(&pseudo, &c.custom.clone())).flatten();
        if pseudo.read_by_element {
            self.selection(&pseudo, &mut c);
        }
        self.pseudo_of.insert(element, pseudo);
        let author = declarations.iter().position(|d| !d.source.starts_with("the browser's defaults"));
        // (The rules' declarations shared, not copied: an element of VS Code's page took some 60 of them, each a property
        // and a value cloned at every restyle.)
        let mut ordered: Vec<Rc<Declaration>> = declarations.iter().map(|d| Rc::clone(&d.declaration)).collect();
        let at = author.unwrap_or(ordered.len());
        ordered.splice(at..at, hints.into_iter().map(Rc::new));
        // What the host's animations give it discretely (`animate_declarations`): the animations origin (CSS Cascade 5
        // §6.1), over the normal declarations of every origin and under the important ones.
        if let Some(animated) = self.animated.get(&(element, 0)) {
            let at = ordered.iter().position(|d| d.important).unwrap_or(ordered.len());
            ordered.splice(at..at, animated.iter().cloned().map(Rc::new));
        }
        // Its transitions': over all of them. (The colour they give it now is not one of its own: where it declares none, it goes on
        // following its parent's.)
        let over = self.moving_over.get(&(element, 0));
        let follows = over.is_some_and(|over| over.iter().any(|d| d.property == "color"))
            && ordered.iter().rev().find(|d| matches!(&*d.property, "color" | "all")).is_none_or(|d| {
                ["inherit", "unset", "currentcolor", "revert", "revert-layer"].iter().any(|word| d.value.trim().eq_ignore_ascii_case(word))
            });
        ordered.extend(over.into_iter().flatten().cloned().map(Rc::new));
        let list = self.expand_shared(ordered, sink);
        let before = is_root_element.then(|| (c.clone(), std::mem::take(&mut self.uses_viewport)));
        if before.is_some() {
            self.viewport_bars = (0.0, 0.0);
        }
        self.apply_declarations(&mut c, parent, &list, sink, not_drawn, is_root_element);
        // The root's scrollbars, which its own lengths in viewport units are less of too: applied again with them.
        if let Some((bare, used)) = before {
            // (None of a bar the page draws, `::-webkit-scrollbar`: Edge 159, WPT css-values
            // `viewport-units-scrollbars-custom-001`.)
            let drawn = !standard_scrollbar(&c) && page_scrollbar;
            self.viewport_bars = if drawn { (0.0, 0.0) } else { self.permanent_bars(&c) };
            if self.viewport_bars != (0.0, 0.0) && self.uses_viewport {
                c = bare;
                self.apply_declarations(&mut c, parent, &list, sink, not_drawn, is_root_element);
            }
            self.uses_viewport |= used;
        }
        if follows {
            c.color_moves = parent.color_moved_by();
        }
        if let Some(declared) = self.content_declared.take() {
            c.content_image = self.element_image(&declared, &list, &c);
        }
        // An input's button in the theme's look, neither its border nor its background the page's, has its font's own lines
        // whatever its line-height (Chromium 152); a <button> has those it is given.
        if self.dom[element].tag == "input"
            && super::build::is_button(&self.dom, element)
            && !matches!(c.appearance.as_str(), "none" | "button")
            && !declarations.iter().any(|d| {
                let property = d.declaration.property.as_str();
                (property.starts_with("border") || property.starts_with("background")) && !d.source.starts_with("the browser's defaults")
            })
        {
            (c.line_height, c.line_height_kind) = (0.0, crate::computed::LineHeightKind::Normal);
        }
        if layered {
            layered_position(&mut c);
        }
        // (In a list its page draws, its options are in its picker, a block.)
        if !self.base_selects.is_empty() && self.base_select_holds(element) {
            c.parent_display = Some("block".into());
        }
        if !self.cascade.registered.is_empty() && c.motion.as_ref().is_some_and(|m| m.animations.is_some()) {
            let dependents: Vec<crate::css_parser::Declaration> =
                list.iter().filter(|d| !d.property.starts_with("--") && super::apply::has_substitution(&d.value)).map(|d| (**d).clone()).collect();
            self.var_dependents.insert(element, Rc::new(dependents));
            self.uses_viewport = true;
        }
        // Chromium (121 and later): the standard properties win over ::-webkit-scrollbar; then its width and parts.
        let standard = standard_scrollbar(&c);
        c.style.scrollbar_width = self.scrollbar_width_of(&c, webkit_scrollbar);
        // None drawn (scrollbar-width: none; ::-webkit-scrollbar 0 wide, or not displayed): the box still scrolls.
        let hidden = c.scrollbar_keyword == "none" || (!standard && webkit_scrollbar == Some(0.0));
        c.scrollbar = if hidden {
            Some(CompiledScrollbar { hidden: true, ..Default::default() })
        } else if !standard {
            webkit_parts
        } else if c.scrollbar_thumb.is_some() || c.scrollbar_track.is_some() || c.scrollbar_keyword == "thin" {
            Some(CompiledScrollbar {
                thumb: c.scrollbar_thumb,
                track: c.scrollbar_track,
                webkit: false,
                thin: c.scrollbar_keyword == "thin",
                ..Default::default()
            })
        } else {
            None
        };
        if is_root_element || self.dom[element].tag == "html" {
            // (Out of the root's zoom: rem is the root's font size in each element's own, `resolve_units`.)
            self.root_font_size = c.font_size / c.zoom as f64;
            self.root_text = Some(Rc::new(c.clone()));
        }
        if self.quirks && self.dom[element].tag == "body" {
            let color = Some((c.color, c.color_canvas_text));
            self.body_recoloured |= self.body_color_taken && self.body_color != color;
            self.body_color = color;
        }
        // A query container: its size as far as its style gives it (`query_box`), for the container queries and units
        // of what it holds. Read from the viewport: compiled again as it changes, never kept in the cache. So is what a
        // container holds, whose @container rules ask that size; an element under none answers none of them (false
        // without a container: `Cascade::container_holds`), whatever the viewport. (Every element of VS Code's page,
        // which has five @container rules, was a viewport element, computed again at each resize and never shared
        // through the pass's cache: 0.3 ms an element of each restyle.)
        if c.container_type != 0 || (self.cascade.has_container_queries() && self.under_container(element)) {
            self.uses_viewport = true;
        }
        let was_container = self.cascade.containers.contains_key(&element);
        // (One of no type answers a `style()`, or for its name alone.)
        let styles = self.cascade.asks_styles();
        let queried = c.container_type != 0 || styles || self.cascade.has_container_queries() && c.container_names.is_some();
        if queried {
            let (width, height) = if c.container_type != 0 { self.query_box(element, &c) } else { (f64::NAN, f64::NAN) };
            let custom = styles.then(|| Rc::clone(&c.custom));
            let now = crate::cascade::ContainerBox { kind: c.container_type, names: c.container_names.clone(), width, height, font_size: c.font_size, custom };
            self.container_computed(element, Some(now));
        } else if !self.cascade.containers.is_empty() {
            self.container_computed(element, None);
        }
        // (Its pseudo-elements' rules were matched before its size was known.)
        if (was_container || queried) && self.cascade.asks_own_container() {
            self.cascade.forget_matched(element);
            let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style") };
            let (_, pseudo) = self.cascade.cascade_shared(&self.dom, element, inline);
            self.pseudo_of.insert(element, pseudo);
        }
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        let keep = key.filter(|_| {
            // (A scope of anchors is its element's own: one as it would have the same.)
            let scope = c.anchor_scopes.as_ref().and_then(|all| all.last()).is_some_and(|own| own.of == element);
            self.matched.is_some() && own_sink.is_empty() && own_not_drawn.is_empty() && self.warnings.len() == warnings_before && !self.uses_viewport && !self.reads_attributes && !scope
        });
        outer_sink.extend(own_sink);
        outer_not_drawn.extend(own_not_drawn);
        // The values the cache keeps are those the element keeps: one copy for both, and for the elements it gives them.
        c.rare.tidy();
        let shared = Rc::new(c);
        if let Some((key, _)) = keep
            && let Some(m) = self.matched.as_mut()
        {
            m.keep(key, parent, Rc::clone(&shared), super::apply::substituted().saturating_sub(substituted_before));
        }
        // Its visibility as drawn while a transition or an animation of it runs (`compute_visibility`).
        let shared = if visibility {
            let mut own = Computed::clone(&shared);
            self.compute_visibility(element, &mut own);
            own.rare.tidy();
            Rc::new(own)
        } else {
            shared
        };
        let out = Computed::clone(&shared);
        self.computed.insert(element, shared);
        self.follow_scheme(element, &out);
        out
    }

    /// Notes an element (or its pseudo-element) whose color-scheme offers both: `set_dark` restyles it, since its
    /// CanvasText, its system colours, its light-dark() and its controls follow the user's preference.
    pub(crate) fn follow_scheme(&mut self, element: ElementId, c: &Computed) {
        if self.options.states && c.color_scheme & 3 == 3 {
            self.scheme_elements.insert(element);
        }
    }

    /// Whether a query container is above the element (`Cascade::containers`, ancestors' styles computed before it).
    fn under_container(&self, element: ElementId) -> bool {
        let mut e = self.dom[element].parent;
        while let Some(p) = e {
            if self.cascade.containers.get(&p).is_some_and(|b| b.kind != 0) {
                return true;
            }
            e = self.dom[p].parent;
        }
        false
    }

    /// A query container's content box as its style and its ancestors' give it (CSS Conditional 5 §2), before any
    /// layout: a width in pixels, or a percentage of its containing block's (its parent's content box, from the
    /// viewport down, including grid tracks when their sizes are known), or auto
    /// (the width less margins, borders and padding), within min-width and max-width. Its height: a size
    /// container's auto height is 0 (size containment); otherwise as its style gives it, NaN where unknown. A container
    /// a layout found of another size has that one (`container_size`), and what it holds is sized from there.
    pub(crate) fn query_box(&self, element: ElementId, c: &Computed) -> (f64, f64) {
        let mut chain = Vec::new();
        let mut e = self.dom[element].parent;
        while let Some(p) = e {
            if self.dom[p].tag == "#document" {
                break;
            }
            if let Some(pc) = self.computed.get(&p) {
                chain.push((p, Rc::clone(pc)));
            }
            e = self.dom[p].parent;
        }
        let (mut w, mut h) = (self.viewport_width, self.viewport_height);
        for (i, (p, pc)) in chain.iter().enumerate().rev() {
            (w, h) = self.container_size(*p, content_box(pc, w, h, pc.container_type == 2));
            let child = if i == 0 { c } else { &chain[i - 1].1 };
            if let Some(area) = super::grid::query_area_width(pc, child, w) {
                w = area;
            }
        }
        self.container_size(element, content_box(c, w, h, c.container_type == 2))
    }

    /// The width of an element's scrollbars: its `scrollbar-width`, or its `::-webkit-scrollbar`'s.
    fn scrollbar_width_of(&self, c: &Computed, webkit_scrollbar: Option<f64>) -> f64 {
        match c.scrollbar_keyword.as_str() {
            "none" => 0.0,
            "thin" => self.options.thin_scrollbar_width,
            _ if standard_scrollbar(c) => self.options.scrollbar_width,
            _ => webkit_scrollbar.unwrap_or(self.options.scrollbar_width),
        }
    }

    /// What the scrollbars the viewport always has take of its width and height: those of the root element's `overflow:
    /// scroll`, never of the body's, and the gutters its `scrollbar-gutter` keeps; its units are of the room left (CSS
    /// Values 4 §6.1.2; Edge 159, probed; WPT css-values `viewport-units-gutter-*`, `viewport-units-scrollbars-scroll-*`).
    fn permanent_bars(&self, c: &Computed) -> (f64, f64) {
        let bar = self.scrollbar_width_of(c, None);
        let gutters = match c.scrollbar_gutter {
            0 => 0.0,
            lot48::OVERFLOW_GUTTER_STABLE => 1.0,
            _ => 2.0,
        };
        let scrolls = |overflow: &Atom| if *overflow == "scroll" { 1.0f64 } else { 0.0 };
        // The gutters are beside its lines: over and under them when they are vertical.
        let (mut across, mut down) = (scrolls(&c.overflow_y), scrolls(&c.overflow_x));
        let along = if c.writing_mode == "horizontal-tb" { &mut across } else { &mut down };
        *along = along.max(gutters);
        (across * bar, down * bar)
    }

    /// The size the container query units of the element being computed are of (CSS Conditional 5 §3): its nearest
    /// container's (a size one where `height` is asked), the element for a pseudo-element of it, else the small viewport's.
    pub(crate) fn query_size(&self, height: bool) -> (f64, f64) {
        let mut e = self.current_element.and_then(|e| if self.of_pseudo { Some(e) } else { self.dom[e].parent });
        while let Some(p) = e {
            if let Some(b) = self.cascade.containers.get(&p)
                && b.kind != 0
                && (!height || b.kind == 2)
            {
                return (b.width, if b.height.is_nan() { self.viewport_height } else { b.height });
            }
            e = self.dom[p].parent;
        }
        let (across, down) = self.viewport_bars;
        ((self.viewport_width - across).max(0.0), (self.viewport_height - down).max(0.0))
    }

    /// The colours `::selection` gives the element's selected text. An element with such a rule has no background of the
    /// system's: none given, or `transparent`, is none (white with no alpha here, 0 being the system's).
    fn selection(&self, pseudo: &[(Atom, Cascaded)], c: &mut Computed) {
        for (name, cascaded) in pseudo {
            if name != "selection" {
                continue;
            }
            let d = &cascaded.declaration;
            let mut value = d.value.trim().to_string();
            if super::apply::has_substitution(&value) {
                value = self.substitute_static(&value, &c.custom, 0).unwrap_or_default();
            }
            let value = super::lower_invariant(&value);
            let current = c.color;
            let color = tokens(&value).iter().filter_map(|t| self.try_color(t).map(|x| x.unwrap_or(current))).next_back();
            const NONE: u32 = 0xFFFF_FF00;
            if d.property == "background" || d.property == "background-color" {
                c.selection_background = Some(color.filter(|&v| v & 0xFF != 0).unwrap_or(NONE));
                continue;
            }
            c.selection_background.get_or_insert(NONE);
            if d.property == "color" && color.is_some() {
                c.selection_text = color;
            }
        }
    }

    /// The look `::-webkit-scrollbar-thumb` and `::-webkit-scrollbar-track` give the element's scrollbars.
    fn webkit_scrollbar_parts(&self, pseudo: &[(Atom, Cascaded)], custom: &Rc<CustomProperties>) -> Option<CompiledScrollbar> {
        let (mut thumb, mut hover, mut active, mut track) = (None, None, None, None);
        let (mut radius, mut border, mut padding) = (0.0, 0.0, 0.0);
        let mut clip = "border-box".to_string();
        let mut styled = false;
        for (name, cascaded) in pseudo {
            if !name.starts_with("-webkit-scrollbar-thumb") && name != "-webkit-scrollbar-track" {
                continue;
            }
            let d = &cascaded.declaration;
            let mut value = d.value.trim().to_string();
            if super::apply::has_substitution(&value) {
                value = self.substitute_static(&value, custom, 0).unwrap_or_default();
            }
            let value = super::lower_invariant(&value);
            let color = if d.property == "background" || d.property == "background-color" {
                tokens(&value).iter().filter_map(|t| self.try_color(t).map(|x| x.unwrap_or(BLACK))).next_back()
            } else {
                None
            };
            styled |= name == "-webkit-scrollbar-thumb" || name == "-webkit-scrollbar-track";
            match name.as_str() {
                "-webkit-scrollbar-track" if color.is_some() => track = color,
                "-webkit-scrollbar-thumb:hover" if color.is_some() => hover = color,
                "-webkit-scrollbar-thumb:active" if color.is_some() => active = color,
                "-webkit-scrollbar-thumb" => {
                    if color.is_some() {
                        thumb = color;
                    }
                    let t = tokens(&value);
                    if d.property == "border-radius" && t.first().and_then(|r| px(r)).is_some() {
                        radius = px(&t[0]).unwrap();
                    } else if (d.property == "border" || d.property == "border-width") && t.iter().find_map(|x| px(x)).is_some() {
                        border = t.iter().find_map(|x| px(x)).unwrap();
                    } else if d.property == "padding" && t.first().and_then(|p| px(p)).is_some() {
                        padding = px(&t[0]).unwrap();
                    } else if d.property == "background-clip" || d.property == "-webkit-background-clip" {
                        clip = value.clone();
                    }
                }
                _ => {}
            }
        }
        let inset = match clip.as_str() {
            "content-box" => border + padding,
            "padding-box" => border,
            _ => 0.0,
        };
        styled.then(|| CompiledScrollbar {
            thumb,
            track,
            thumb_radius: radius,
            thumb_inset: inset,
            webkit: true,
            thin: false,
            thumb_hover: hover,
            thumb_active: active,
            hidden: false,
        })
    }
}

/// A face of a text's font group after its own (`Compilation::listed_runs`): its font, or its unicode-range subsets.
struct ListedFont {
    face: String,
    /// From an @font-face rule.
    of_page: bool,
    font: Option<std::sync::Arc<crate::truetype::TrueType>>,
    subsets: Option<std::sync::Arc<Vec<crate::site::FaceSegment>>>,
}

impl ListedFont {
    /// None for a face without a font.
    fn of(face: String) -> Option<ListedFont> {
        let subsets = crate::site::face_segments(&face);
        let font = if subsets.is_some() { None } else { Some(crate::site::face_font(&face)?) };
        Some(ListedFont { of_page: subsets.is_some() || crate::site::site_face_file(&face).is_some(), face, font, subsets })
    }

    /// The face that draws the whole of a cluster.
    fn face_for(&self, cluster: &str) -> Option<&str> {
        let draws = |font: &crate::truetype::TrueType| shown(cluster).all(|ch| font.has(ch));
        if let Some(font) = &self.font {
            return draws(font).then_some(self.face.as_str());
        }
        let holds = |s: &crate::site::FaceSegment| shown(cluster).all(|ch| crate::cascade::range_covers(&s.ranges, ch));
        self.subsets.iter().flat_map(|all| all.iter()).find(|s| holds(s) && s.font().is_some_and(|font| draws(font))).map(|s| s.face.as_str())
    }
}

/// The characters of a cluster a font has to have.
fn shown(cluster: &str) -> impl Iterator<Item = u32> + '_ {
    cluster.chars().map(|ch| ch as u32).filter(|&ch| !crate::truetype::default_ignorable(ch))
}

/// How many bytes the first character of a text takes with the marks, the joiners and the variation selectors on it: one
/// font draws them all.
fn cluster_length(text: &str) -> usize {
    const JOINER: char = '\u{200D}';
    let mut before = JOINER;
    for (at, ch) in text.char_indices() {
        // (So do the vowels and the finals of a decomposed Hangul syllable, after its leading consonant.)
        let jamo = matches!(ch, '\u{1160}'..='\u{11FF}') && matches!(before, '\u{1100}'..='\u{11FF}' | '\u{AC00}'..='\u{D7A3}');
        let joined = jamo
            || crate::unicode_classes::is_combining_mark(ch)
            || matches!(ch, JOINER | '\u{200C}' | '\u{FE00}'..='\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0100}'..='\u{E01EF}');
        if before != JOINER && !joined {
            return at;
        }
        before = ch;
    }
    text.len()
}

/// Whether the fallback judges a character by itself, whatever is beside it: a Latin letter or sign, a quote, a dash, a
/// currency. (No mark, joiner or variation selector, nor a script's letters: what they join goes to one font.)
fn asked_alone(ch: char) -> bool {
    matches!(ch, '\u{A0}'..='\u{24F}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}' | '\u{20A0}'..='\u{20BF}' | '\u{2100}'..='\u{214F}')
}

/// Whether the standard properties style its scrollbars, not `::-webkit-scrollbar` (Chromium 121 and later).
fn standard_scrollbar(c: &Computed) -> bool {
    c.scrollbar_keyword != "auto" || c.scrollbar_thumb.is_some() || c.scrollbar_track.is_some()
}

/// The width `::-webkit-scrollbar` gives the element's scrollbars, 0 for `display: none`; None when no rule sets it.
fn webkit_scrollbar_width(pseudo: &[(Atom, Cascaded)], sink: &mut HashSet<String>) -> Option<f64> {
    let (mut width, mut height) = (None, None);
    let mut hidden = false;
    for (name, cascaded) in pseudo {
        if name != "-webkit-scrollbar" {
            continue;
        }
        let d = &cascaded.declaration;
        let value = super::lower_invariant(d.value.trim());
        if d.property == "display" {
            hidden = value == "none";
        } else if d.property == "width" || d.property == "height" {
            match px(&value).filter(|&p| p >= 0.0) {
                None => {
                    sink.insert(format!("::-webkit-scrollbar {}: {value}", d.property));
                    continue;
                }
                Some(p) => {
                    if d.property == "width" {
                        width = Some(p);
                    } else {
                        height = Some(p);
                    }
                }
            }
        }
    }
    if hidden {
        return Some(0.0);
    }
    if let (Some(w), Some(h)) = (width, height) {
        if w != h {
            sink.insert("::-webkit-scrollbar with a width and a height that differ".into());
        }
    }
    width.or(height)
}

/// A box of the top layer is out of flow (CSS Positioned Layout 4 §5.1): absolute where its style says neither that nor
/// fixed, and a box of its own.
pub(crate) fn layered_position(c: &mut Computed) {
    if c.position != "fixed" && c.position != "absolute" {
        c.position = "absolute".into();
    }
    if c.display == "contents" {
        c.display = "block".into();
    }
}

/// The `font` shorthand into its longhands, and the two-sided logical borders into the physical sides.
pub(crate) fn expand(declarations: impl IntoIterator<Item = Rc<Declaration>>, sink: &mut HashSet<String>, warnings: &mut HashSet<String>) -> Vec<Rc<Declaration>> {
    let declarations = declarations.into_iter();
    let mut list = Vec::with_capacity(declarations.size_hint().0);
    for d in declarations {
        if let Some(sides) = logical_border(&d) {
            list.extend(sides.into_iter().map(Rc::new));
            continue;
        }
        if d.property != "font" {
            list.push(d);
            continue;
        }
        // With a var(), split once its values are known (when applied, in the cascade's order: font_longhands).
        if super::apply::has_substitution(&d.value) {
            list.push(d);
            continue;
        }
        if let Some(longhands) = font_longhands(&d, &d.value, sink, warnings) {
            list.extend(longhands.into_iter().map(Rc::new));
        }
    }
    list
}

/// The font shorthand's longhands (CSS Fonts 4 §2.8), every one of them set (the shorthand resets the others too:
/// font-kerning among those compiled); None when the value is not one (reported: a size without a family is invalid,
/// dropped as Edge drops it, font: 20px/1). The C# `FontLonghands` (b09b54a9).
pub(crate) fn font_longhands(d: &Declaration, text: &str, sink: &mut HashSet<String>, warnings: &mut HashSet<String>) -> Option<Vec<Declaration>> {
    let with = |property: &str, value: &str| Declaration { property: property.to_string(), value: value.to_string(), important: d.important };
    let value = super::lower_invariant(text.trim());
    if WIDE_KEYWORDS.contains(&value.as_str()) {
        return Some(["font-style", "font-weight", "font-size", "line-height", "font-family", "font-kerning", FONT_RESET].iter().map(|p| with(p, &value)).collect());
    }
    // The system's fonts, as Edge has them on Windows.
    let system = match value.as_str() {
        "caption" | "icon" | "message-box" => Some("16px Arial"),
        "menu" | "small-caption" | "status-bar" => Some("12px \"Segoe UI\""),
        _ => None,
    };
    if let Some(font) = system {
        return font_longhands(d, font, sink, warnings);
    }
    if super::facts::refused("font", &value) {
        warnings.insert(format!("{}font: {value}", super::INVALID_PREFIX));
        return None;
    }
    let Some(m) = font_shorthand(&value) else {
        if font_shorthand(&format!("{value} a")).is_some() {
            warnings.insert(format!("{}font: {value}", super::INVALID_PREFIX));
        } else {
            sink.insert(format!("font: {value}"));
        }
        return None;
    };
    // (The families come last: as written, their case kept for `getComputedStyle`.)
    let family = m.family.trim();
    let family = text.trim_end().get(text.trim_end().len().saturating_sub(family.len())..).filter(|t| super::lower_invariant(t) == family).unwrap_or(family);
    let (mut style, mut weight) = ("normal".to_string(), "normal".to_string());
    let mut small_caps = false;
    for word in m.pre.split(' ').filter(|w| !w.is_empty()) {
        if word == "italic" || word == "oblique" {
            style = word.to_string();
        } else if matches!(word, "bold" | "bolder" | "lighter") || crate::number::parse_int(word).is_some() {
            weight = word.to_string();
        }
        small_caps |= word == "small-caps";
    }
    let mut longhands = vec![
        with("font-style", &style),
        with("font-weight", &weight),
        with("font-size", m.size),
        with("line-height", m.line_height.unwrap_or("normal")),
        with("font-family", family),
        with("font-kerning", "auto"),
        with(FONT_RESET, "initial"),
    ];
    if small_caps {
        longhands.push(with("font-variant-caps", "small-caps"));
    }
    Some(longhands)
}

/// What the font shorthand puts back to its initial value besides (CSS Fonts 4 §2.8), in one declaration of no page's:
/// which of the font's glyphs and axes a text asks for.
pub(crate) const FONT_RESET: &str = "-lily-font-reset";
pub(crate) const FONT_RESET_PROPERTIES: [&str; 8] = [
    "font-size-adjust",
    "font-feature-settings",
    "font-variation-settings",
    "font-optical-sizing",
    "font-variant-numeric",
    "font-variant-ligatures",
    "font-variant-alternates",
    "font-variant-caps",
];

/// border-inline is border-left and border-right; border-block-width: 1px 3px the top's 1px and the bottom's 3px.
/// Whether a style sheet, or a style attribute, may move sizes between a keyword and a length.
pub(super) fn moves_sizes(css: &str) -> bool {
    // (Asked of each style attribute: few have a `z`.)
    css.as_bytes().contains(&b'z') && (css.contains("interpolate-size") || css.contains("calc-size("))
}

fn logical_border(d: &Declaration) -> Option<Vec<Declaration>> {
    let (first, second, part) = match d.property.as_str() {
        "border-inline" => ("inline-start", "inline-end", ""),
        "border-block" => ("block-start", "block-end", ""),
        "border-inline-width" | "border-inline-style" | "border-inline-color" => ("inline-start", "inline-end", &d.property[13..]),
        "border-block-width" | "border-block-style" | "border-block-color" => ("block-start", "block-end", &d.property[12..]),
        _ => return None,
    };
    let value = d.value.trim();
    // (Refused whole: not a side of it alone.)
    if !part.is_empty() && super::facts::refused(&d.property, value) {
        return Some(Vec::new());
    }
    let parts: Vec<&str> = if part.is_empty() || value.contains('(') { vec![value] } else { value.split(' ').filter(|p| !p.is_empty()).collect() };
    if parts.is_empty() || parts.len() > 2 {
        return Some(vec![d.clone()]);
    }
    Some(vec![
        Declaration { property: format!("border-{first}{part}"), value: parts[0].to_string(), important: d.important },
        Declaration { property: format!("border-{second}{part}"), value: parts[parts.len() - 1].to_string(), important: d.important },
    ])
}

impl Compilation {
    /// The address of the one image an element's `content` is, the last of its declarations `list` a browser keeps
    /// (Blink's `ShouldUseContentDataForElement`); None for any other content, which an element does not show.
    fn element_image(&mut self, declared: &Rc<Declaration>, list: &[Rc<Declaration>], c: &Computed) -> Option<String> {
        use super::pseudo::{content_token_end, content_valid, has_image_set};
        let kept = |d: &&Rc<Declaration>| d.property == "content" && content_valid(&d.value);
        let declared = if content_valid(&declared.value) { declared } else { list.iter().rev().find(kept)? };
        let mut value = declared.value.trim().to_string();
        if super::apply::has_substitution(&value) {
            value = self.substitute(&value, &c.custom, 0).filter(|v| content_valid(v))?;
        }
        if has_image_set(&value) {
            value = self.pick_image_sets(&value);
        }
        if value.starts_with(['"', '\'']) {
            return None;
        }
        let end = content_token_end(&value, 0);
        let alone = value[end..].trim_start();
        (alone.is_empty() || alone.starts_with('/')).then(|| super::paint::url(&value[..end], &mut HashSet::new()))?
    }

    /// The orientation the page leaves out of the picture at an address (`image-orientation: none`); 1 for none. (Only a
    /// file's or a data: URL's: one the host fetched is shown turned.)
    fn orientation_left_out(&self, address: &str, c: &Computed) -> u8 {
        let none = self.options.site.is_some() && c.text_other.get("image-orientation").is_some_and(|o| o == "none");
        if none { crate::site::image_orientation(address) } else { 1 }
    }

    /// Whether the picture at `source` has the sides its file gives them, the other way round from what `image_size` tells.
    fn unturned(&self, source: &str, c: &Computed) -> bool {
        // (Asked for every picture: the address is found only where the page has the property.)
        c.text_other.contains_key("image-orientation")
            && self.options.resolve_image.as_ref().and_then(|r| r(source)).is_some_and(|a| (5..=8).contains(&self.orientation_left_out(&a, c)))
    }

    /// The address an element's picture is drawn from: marked where its orientation is left out.
    pub(super) fn drawn_from(&self, address: String, c: &Computed) -> String {
        if self.orientation_left_out(&address, c) == 1 { address } else { address + crate::site::AS_IN_FILE }
    }

    /// The size of an SVG image that says one of its sides or none (`image_size` has none for it): the default object size's
    /// for what it does not say (CSS Images 3 §5.3). None for another kind of file.
    fn unsized_svg(&self, source: &str) -> Option<(f64, f64)> {
        let address = self.options.site.as_ref().and(self.options.resolve_image.as_ref()).and_then(|r| r(source))?;
        let sides = crate::site::svg_sides(&address)?;
        if sides.stretched {
            return Some(DEFAULT_OBJECT_SIZE);
        }
        Some((sides.width.unwrap_or(DEFAULT_OBJECT_SIZE.0), sides.height.unwrap_or(DEFAULT_OBJECT_SIZE.1)))
    }

    /// The view box's ratio of an SVG image that gives neither of its sides; None for any other file.
    fn view_box_alone(&self, source: &str) -> Option<f64> {
        let address = self.options.site.as_ref().and(self.options.resolve_image.as_ref()).and_then(|r| r(source))?;
        let sides = crate::site::svg_sides(&address)?;
        sides.ratio.filter(|_| sides.width.is_none() && sides.height.is_none() && !sides.stretched)
    }

    /// A replaced box of natural size `width` by `height` (the C# `Natural`): the core measures it by that size where
    /// the page leaves a side auto, and its natural ratio is its ratio unless the page gives one (below zero: of its
    /// content box, whatever its box-sizing); with a zero side, no ratio.
    pub(super) fn natural(&mut self, s: &mut UiStyle, width: f64, height: f64) {
        self.natural = Some((width, height));
        // (Size containment leaves it no natural ratio, CSS Containment 3 §3.1.)
        if width > 0.0 && height > 0.0 && s.aspect_ratio <= 0.0 && !s.contain.has(UiContain::Size) {
            s.aspect_ratio = -(width / height);
        }
    }

    /// The ratio an image's, a canvas's or a video's width and height attributes give it where it has no natural one: without
    /// its file yet, or size-contained (`aspect-ratio: auto width / height`, HTML §15.4.3).
    pub(super) fn hinted_ratio(&self, s: &mut UiStyle, element: ElementId, c: &Computed) {
        let side = |name| self.pixels(self.dom[element].attr(name).map(str::trim).filter(|v| !v.ends_with('%')));
        if s.aspect_ratio == 0.0
            && !c.has(crate::computed::RATIO_GIVEN)
            && let (Some(w), Some(h)) = (side("width"), side("height"))
            && w > 0
            && h > 0
        {
            s.aspect_ratio = -(w as f64 / h as f64);
        }
    }

    /// An svg's natural size, its element's or its document's: the sides and the ratio (0 for none) it gives, each on its
    /// own.
    fn svg_natural(&mut self, s: &mut UiStyle, c: &Computed, width: Option<f64>, height: Option<f64>, ratio: f64) {
        let ratio = if s.contain.has(UiContain::Size) { 0.0 } else { ratio };
        // (A size its content gives is as none: Chromium 152, WPT css-sizing `svg-intrinsic-size-003`, `-006`, where a ratio
        // of `aspect-ratio` counts as a view box's too.)
        let content = |side: UiLength| [UiLength::Auto, UiLength::MaxContent, UiLength::MinContent, UiLength::FitContent].iter().any(|kind| kind.unit == side.unit);
        if ratio.max(s.aspect_ratio) > 0.0 && width.is_none() && height.is_none() && content(s.width) && content(s.height) {
            // A ratio and no size at all (a view box alone): Chromium stretches it across its containing block (CSS 2
            // §10.3.2's suggestion), its height by the ratio, and its min- and max-content contributions are nothing
            // (0 by 0 in an inline-block, a float or a table cell; flex items share the line). The C# host's d3979b61.
            if s.aspect_ratio <= 0.0 {
                s.aspect_ratio = -ratio;
            }
            s.width = UiLength::Stretch;
            self.natural = Some((0.0, 0.0));
        } else if ratio > 0.0 {
            if s.aspect_ratio <= 0.0 {
                s.aspect_ratio = -ratio;
            }
            // An in-flow grid item with a view box alone has no natural lengths. While a percentage height
            // waits for its row, the column sizes the ratio box. Once the row is known the height sizes it.
            // A measured 300px fallback would instead enlarge both implicit tracks.
            if width.is_none()
                && height.is_none()
                && s.width == UiLength::Auto
                && (s.height.unit == UiLengthUnit::Percent || s.height.calc_percent() != 0.0)
                && matches!(c.parent_display.as_deref(), Some("grid" | "inline-grid"))
                && !matches!(s.position, UiPosition::Absolute | UiPosition::Fixed)
            {
                self.natural = None;
                return;
            }
            let across = width.unwrap_or_else(|| height.map_or(DEFAULT_OBJECT_SIZE.0, |h| h * ratio));
            self.natural = Some((across, height.unwrap_or(across / ratio)));
        } else {
            self.natural = Some((width.unwrap_or(DEFAULT_OBJECT_SIZE.0), height.unwrap_or(DEFAULT_OBJECT_SIZE.1)));
        }
    }
}

/// The default object size (CSS Images 3 §5.1): what a replaced element without a natural side takes for it.
pub(super) const DEFAULT_OBJECT_SIZE: (f64, f64) = (300.0, 150.0);

/// An image's natural size, and whether its two sides are its ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Natural {
    pub width: f64,
    pub height: f64,
    pub ratio: bool,
    /// An SVG image of a view box alone, neither side given: that box's ratio (0 for any other), by which it is as wide
    /// as its container lets it (`svg_natural`), not of the default object size.
    pub stretched: f64,
}

/// The part of a picture of that size its `object-view-box` shows, [x, y, width, height] (CSS Images 4 §4.3): all of it
/// where there is none, or an empty one.
pub(super) fn shown_part(c: &Computed, width: f64, height: f64) -> [f64; 4] {
    if let Some(v) = c.object_view_box.as_deref() {
        let (top, right, bottom, left) = (v.values[0].of(height), v.values[1].of(width), v.values[2].of(height), v.values[3].of(width));
        let (w, h) = (width - left - right, height - top - bottom);
        if w > 0.0 && h > 0.0 {
            return [left, top, w, h];
        }
    }
    [0.0, 0.0, width, height]
}

/// A view box's width over its height; 0 when there is none or it is degenerate.
fn view_box_ratio(view_box: Option<&str>) -> f64 {
    let parts: Vec<&str> = view_box.unwrap_or("").split([' ', ',']).filter(|p| !p.is_empty()).collect();
    if parts.len() != 4 {
        return 0.0;
    }
    match (parse_double(parts[2]), parse_double(parts[3])) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => w / h,
        _ => 0.0,
    }
}

/// What an inline svg draws in place of an element of its own: a picture (its address, its preserveAspectRatio), or a
/// box's background as shapes.
enum Held {
    Picture(String, &'static str),
    Box(String),
}

/// An SVG element's name as SVG writes it: the names of a parsed page are in lower case, one a script made keeps its
/// capitals (`createElementNS(svg, 'foreignObject')`: the pictures of Discord's accounts, all left out before).
fn svg_name(tag: &str) -> &str {
    const NAMES: [&str; 4] = ["foreignObject", "linearGradient", "radialGradient", "clipPath"];
    NAMES.into_iter().find(|n| n.eq_ignore_ascii_case(tag)).unwrap_or(tag)
}

/// Those an inline svg inherits from the boxes around it (SVG 2: fill, stroke and theirs are inherited properties, on an
/// HTML element as on a shape).
pub(super) const SVG_INHERITED: [&str; 18] = [
    "marker-start",
    "marker-mid",
    "marker-end",
    "paint-order",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "clip-rule",
    "text-anchor",
    "dominant-baseline",
];

/// The SVG properties an inline svg's elements take from the page's rules (`inline_svg`), in the order they are written.
const SVG_PAGE_PROPERTIES: [&str; 38] = [
    "pointer-events",
    "filter",
    "clip-path",
    "mask",
    "flood-color",
    "flood-opacity",
    "marker",
    "marker-start",
    "marker-mid",
    "marker-end",
    "paint-order",
    "vector-effect",
    "mix-blend-mode",
    "word-spacing",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "stop-color",
    "stop-opacity",
    "opacity",
    "display",
    "visibility",
    "clip-rule",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "text-anchor",
    "dominant-baseline",
    "letter-spacing",
];

fn is_inside(dom: &crate::html::Dom, e: ElementId, ancestor: ElementId) -> bool {
    let mut at = Some(e);
    while let Some(x) = at {
        if x == ancestor {
            return true;
        }
        at = dom[x].parent;
    }
    false
}

/// An attribute of an inline svg's element, its values the page's. (Out of what writes the elements one in the other: that
/// nests as deep as the parser lets it, on a stack of 1 MiB.)
#[inline(never)]
fn write_svg_attribute(markup: &mut String, name: &str, value: &str, page: &PageValues, e: ElementId, color: &str) {
    markup.push(' ');
    markup.push_str(name);
    markup.push_str("=\"");
    let value = resolved(value, page.of(e));
    // (A style's calculations done, as a rule's: the SVG engine reads none.)
    let done = if name == "style" { crate::values::plain_math(&value) } else { std::borrow::Cow::from(&*value) };
    push_encoded(markup, &replace_current_color(&done, color));
    markup.push('"');
}

/// The style of an inline svg's element: the page's declarations (`rules`), then its own (which wins over them), then those
/// of its own that are written again in px (`after`). Out of what writes the elements, as `write_svg_attribute`.
#[inline(never)]
fn write_svg_style(markup: &mut String, rules: &str, own: Option<&str>, after: Option<&str>, page: &PageValues, e: ElementId, color: &str) {
    let mut style = rules.to_string();
    if let Some(own) = own {
        style.push(';');
        style.push_str(&replace_current_color(&crate::values::plain_math(&resolved(own, page.of(e))), color));
    }
    if let Some(after) = after {
        style.push(';');
        style.push_str(after);
    }
    markup.push_str(" style=\"");
    markup.push_str(&html_encode(&style));
    markup.push('"');
}

/// What the values of an inline svg's page are read with: the svg's custom properties, and whether its used colour scheme is
/// dark (`light-dark()`).
#[derive(Clone, Copy)]
struct PageValues<'a> {
    custom: &'a crate::computed::CustomProperties,
    /// The svg's own, and those of the elements in it that have others: what one declares, and what is in it
    /// (`<circle style="--pitch: 19.6px">`: animejs.com's dials were drawn as whole rings, their dashes not read).
    root: &'a crate::computed::CustomProperties,
    layers: &'a std::collections::HashMap<ElementId, Rc<crate::computed::CustomProperties>>,
    dark: bool,
    /// The page's own functions, and what answers a media query of an `if()`; whether one asked.
    functions: Option<&'a Rc<super::Functions>>,
    media: crate::cascade::Media,
    asked: &'a std::cell::Cell<bool>,
}

impl<'a> PageValues<'a> {
    /// What the values of an element of the svg are read with.
    fn of(&self, e: ElementId) -> PageValues<'a> {
        PageValues { custom: self.layers.get(&e).map_or(self.root, |layer| layer), ..*self }
    }

    /// `value` with its substitutions done; None when one cannot be.
    fn substituted(&self, value: &str) -> Option<String> {
        super::apply::substitute(value, self.custom, self.functions, &|query| {
            self.asked.set(true);
            crate::cascade::Cascade::new(self.media, None).evaluate(query) == Some(true)
        })
    }
}

/// A value with its `var()` replaced by the custom properties' values (unchanged when one is missing), as the C# InlineSvg's
/// `Resolved`, and each `light-dark()` by the colour of the svg's scheme (MDN's logo was not drawn).
fn resolved<'v>(value: &'v str, page: PageValues) -> std::borrow::Cow<'v, str> {
    let value: std::borrow::Cow<str> = if super::apply::has_substitution(value) {
        page.substituted(value).map_or(value.into(), Into::into)
    } else {
        value.into()
    };
    // (Written in small letters nearly always; a path's data is not lowered to look for it.)
    if value.contains("ight-dark(") || value.contains("IGHT-DARK(") {
        return super::apply::pick_light_dark(&value, page.dark).map_or(value, Into::into);
    }
    value
}

/// `Regex.Replace(value, "currentcolor", color, RegexOptions.IgnoreCase)`.
fn replace_current_color<'v>(value: &'v str, color: &str) -> std::borrow::Cow<'v, str> {
    const WORD: &[u8] = b"currentcolor";
    let next = |from: usize| {
        let at = value.as_bytes()[from..].windows(WORD.len()).position(|w| w[0] | 32 == b'c' && w.eq_ignore_ascii_case(WORD))?;
        Some(from + at)
    };
    let Some(mut at) = next(0) else { return value.into() };
    let (mut out, mut from) = (String::new(), 0);
    loop {
        out.push_str(&value[from..at]);
        out.push_str(color);
        from = at + WORD.len();
        match next(from) {
            Some(p) => at = p,
            None => break,
        }
    }
    out.push_str(&value[from..]);
    out.into()
}

/// .NET's `WebUtility.HtmlEncode`.
pub fn html_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    push_encoded(&mut out, s);
    out
}

/// `html_encode`, at the end of `out`: what needs no encoding is copied by runs (the paths an animated svg is made of).
fn push_encoded(out: &mut String, s: &str) {
    let mut start = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        let entity = match b {
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\'' => "&#39;",
            b'&' => "&amp;",
            // (The first byte of a character of U+0080 to U+00FF, or past U+FFFF.)
            0xC2 | 0xC3 | 0xF0.. => {
                let c = s[i..].chars().next().unwrap();
                if (0x80..160).contains(&(c as u32)) {
                    continue;
                }
                out.push_str(&s[start..i]);
                out.push_str(&format!("&#{};", c as u32));
                start = i + c.len_utf8();
                continue;
            }
            _ => continue,
        };
        out.push_str(&s[start..i]);
        out.push_str(entity);
        start = i + 1;
    }
    out.push_str(&s[start..]);
}

/// .NET's `Uri.EscapeDataString`: everything but RFC 3986's unreserved characters percent-encoded (UTF-8, upper case).
pub fn escape_data_string(s: &str) -> String {
    // (An inline svg a script animates is escaped whole at each frame: runs copied, digits from a table.)
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() * 2);
    let mut start = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            continue;
        }
        if start < i {
            out.push_str(&s[start..i]); // (All of it ASCII: never cut inside a character.)
        }
        out.push('%');
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
        start = i + 1;
    }
    out.push_str(&s[start..]);
    out
}

/// A value's tokens (see the C# `Tokens`).
pub fn tokens(value: &str) -> Vec<String> {
    super::paint::tokens(value)
}

/// Whether a site's page, whose pictures the host decodes itself (its decode.rs), shows a WebP and an AVIF on this
/// system: a `picture`'s source of that kind is then taken, as Chromium takes it. (Windows reads an AVIF only where its
/// AV1 extension is installed: passed over there.) A bundle's pictures are decoded by its writer, which has neither.
pub(crate) const WEBP_HERE: bool = cfg!(any(windows, target_os = "macos", target_os = "android"));
// Android's minimum API 30 has no guaranteed AVIF decoder. Keep a picture's fallback available.
pub(crate) const AVIF_HERE: bool = cfg!(target_os = "macos");

/// A picture this host does not decode by its address (JPEG XL; a WebP and an AVIF but `here`, in a site's page on a
/// system that reads them), the query and fragment left out.
fn undecoded(url: &str, here: bool) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    (path.ends_with(".webp") && !(here && WEBP_HERE)) || (path.ends_with(".avif") && !(here && AVIF_HERE)) || path.ends_with(".jxl")
}

/// A srcset's candidates (HTML §4.8.4.3.10): each URL a run of characters up to a space (a data: URL keeps its commas),
/// then its descriptor (w, x, or none; h ignored). A candidate with a malformed descriptor is dropped. The C#
/// `SrcsetCandidates` (324aa4bc).
fn srcset_candidates(srcset: &str) -> Vec<(String, char, f64)> {
    let mut result = Vec::new();
    let b = srcset.as_bytes();
    let next_char = |i: usize| srcset[i..].chars().next().unwrap();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (next_char(i).is_whitespace() || b[i] == b',') {
            i += next_char(i).len_utf8();
        }
        if i >= b.len() {
            break;
        }
        let start = i;
        while i < b.len() && !next_char(i).is_whitespace() {
            i += next_char(i).len_utf8();
        }
        let mut url = &srcset[start..i];
        let mut descriptors = "";
        if url.ends_with(',') {
            url = url.trim_end_matches(',');
        } else {
            let (mut depth, from) = (0, i);
            while i < b.len() && (depth > 0 || b[i] != b',') {
                depth += if b[i] == b'(' { 1 } else if b[i] == b')' { -1 } else { 0 };
                i += next_char(i).len_utf8();
            }
            descriptors = srcset[from..i].trim();
        }
        if url.is_empty() {
            continue;
        }
        let (mut kind, mut value, mut bad) = ('\0', 0.0, false);
        for d in descriptors.split(' ').filter(|d| !d.is_empty()) {
            let last_char = d.chars().last().unwrap();
            let last = last_char.to_lowercase().next().unwrap_or(last_char);
            let number = &d[..d.len() - last_char.len_utf8()];
            if matches!(last, 'w' | 'x')
                && kind == '\0'
                && let Some(v) = parse_double(number)
                && v > 0.0
            {
                (kind, value) = (last, v);
            } else if last != 'h' {
                bad = true;
            }
        }
        if !bad {
            result.push((url.to_string(), kind, value));
        }
    }
    result
}

/// A style attribute's declaration as the matched-properties cache knows it: by what it says (it is parsed again at each
/// cascade, unless the attribute was met before).
#[derive(Debug)]
enum KeyDeclaration {
    Own(Rc<Declaration>),
    PixelTop,
}

impl PartialEq for KeyDeclaration {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (KeyDeclaration::Own(a), KeyDeclaration::Own(b)) => Rc::ptr_eq(a, b) || a == b,
            (KeyDeclaration::PixelTop, KeyDeclaration::PixelTop) => true,
            _ => false,
        }
    }
}

/// What an element's values are computed from besides its parent's (`Compilation::compute`): the style sheets'
/// declarations in order (each by its identity: the sheet's own, kept alive by the key, so no other can take its place
/// while the key lives) and its style attribute's, whose places follow from both; its pseudo-elements' (`::selection`,
/// the scrollbars'), HTML's presentational hints, its `lang`, and the root's font size and the viewport (rem and
/// viewport units).
#[derive(Debug, PartialEq)]
pub(crate) struct MatchedKey {
    hash: u64,
    sheets: Rc<Sheets>,
    inline: Vec<KeyDeclaration>,
    pseudo: OfPseudo,
    hints: Vec<Declaration>,
    lang: Option<crate::atom::Atom>,
    globals: [u64; 3],
}

/// FxHash's step (rustc's hasher): a cheap hash of words.
#[derive(Default)]
struct Fx(u64);

impl std::hash::Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

impl MatchedKey {
    pub(crate) fn new(own: &Own, pseudo: &OfPseudo, hints: &[Declaration], lang: &Option<Atom>, globals: [u64; 3]) -> (MatchedKey, Option<f64>) {
        use std::hash::{Hash, Hasher};
        let mut h = Fx::default();
        h.write_u64(own.sheets.hash);
        // Virtual lists position otherwise identical rows with a final inline
        // top. A literal pixel offset can be restored after the cache lookup.
        // Other units, logical insets and later overrides keep their full key.
        let mut top = None;
        let last = own.last().map(|d| Rc::as_ptr(&d.declaration));
        let mut inline = Vec::with_capacity(own.inline.as_ref().map_or(0, |list| list.len()));
        for d in own.inline.iter().flat_map(|list| list.iter()) {
            if last == Some(Rc::as_ptr(d)) && d.property == "top"
                && let Some(pixels) = d.value.trim().strip_suffix("px")
                && let Ok(value) = pixels.parse::<i32>()
            {
                top = Some(f64::from(value));
                0xFEu8.hash(&mut h);
                inline.push(KeyDeclaration::PixelTop);
                continue;
            }
            d.property.hash(&mut h);
            d.value.hash(&mut h);
            d.important.hash(&mut h);
            inline.push(KeyDeclaration::Own(d.clone()));
        }
        0xFFu8.hash(&mut h);
        h.write_u64(pseudo.hash);
        for d in hints {
            d.property.hash(&mut h);
            d.value.hash(&mut h);
        }
        lang.hash(&mut h);
        globals.hash(&mut h);
        (MatchedKey { hash: h.finish(), sheets: own.sheets.clone(), inline, pseudo: pseudo.clone(), hints: hints.to_vec(), lang: lang.clone(), globals }, top)
    }

    fn same_parent(&self, a: &mut Computed, b: &Computed) -> bool {
        if a.style.inset.top == b.style.inset.top {
            return &*a == b;
        }
        // A child can request its parent's position explicitly, including
        // through a shorthand or a custom property resolving to inherit.
        let inset = |d: &Declaration| matches!(d.property.as_str(), "top" | "all") || d.property.starts_with("inset");
        if !self.pseudo.is_empty() || self.hints.iter().any(inset) || self.inline.iter().any(|d| match d {
            KeyDeclaration::Own(d) => inset(d),
            KeyDeclaration::PixelTop => false,
        }) || *self.sheets.insets.get_or_init(|| self.sheets.iter().any(|d| inset(&d.declaration))) {
            return false;
        }
        // The cache owns this parent snapshot. Compare with the row offset
        // aligned, then restore it without cloning all its inherited values.
        let top = std::mem::replace(&mut a.style.inset.top, b.style.inset.top);
        let same = &*a == b;
        a.style.inset.top = top;
        same
    }

    /// Only literal declarations known to leave the five inherited metrics
    /// untouched and to compute without reading them. In particular no font
    /// shorthand, generic family change, substitution, relative unit or calc().
    fn inherits_metrics(&self) -> bool {
        let plain = |d: &Declaration| {
            let v = d.value.trim();
            match d.property.as_str() {
                "font-size" | "line-height" => v == "inherit",
                "unicode-bidi" => v == "isolate",
                "display" | "position" | "box-sizing" | "white-space" | "text-align" | "overflow" | "overflow-x" | "overflow-y"
                | "font-weight" | "font-style" | "pointer-events" | "user-select" => v.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-'),
                "color" | "background-color" => v.bytes().all(|b| b.is_ascii_alphabetic())
                    || v.strip_prefix('#').is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit())),
                "border" => matches!(v, "0" | "none" | "0 none"),
                "list-style" => v == "none",
                "margin" | "padding" | "top" | "right" | "bottom" | "left" | "width" | "height" => v.split_ascii_whitespace()
                    .all(|n| n == "0" || n.strip_suffix("px").is_some_and(|px| px.parse::<i32>().is_ok())),
                _ => false,
            }
        };
        self.pseudo.is_empty() && self.hints.is_empty()
            && *self.sheets.plain.get_or_init(|| self.sheets.iter().all(|d| plain(&d.declaration)))
            && self.inline.iter().all(|entry| match entry {
                KeyDeclaration::Own(d) => plain(d),
                KeyDeclaration::PixelTop => true,
            })
    }

    /// Reuse a run of identical boxes under a new font size. Update the
    /// cache's own pair together, leaving already returned values unchanged.
    fn reuse_parent(&self, old: &mut Computed, parent: &Computed, result: &mut Rc<Computed>, allow_resize: bool) -> bool {
        let metrics = |c: &Computed| (c.font_size, c.font_size_keyword, c.font_size_absolute, c.line_height, c.line_height_kind);
        let (before, now) = (metrics(old), metrics(parent));
        if before == now {
            return self.same_parent(old, parent);
        }
        if !allow_resize || !self.inherits_metrics() {
            return false;
        }
        (old.font_size, old.font_size_keyword, old.font_size_absolute, old.line_height, old.line_height_kind) = now;
        if !self.same_parent(old, parent) {
            (old.font_size, old.font_size_keyword, old.font_size_absolute, old.line_height, old.line_height_kind) = before;
            return false;
        }
        let c = Rc::make_mut(result);
        (c.font_size, c.font_size_keyword, c.font_size_absolute, c.line_height, c.line_height_kind) = now;
        true
    }
}

/// The values computed during a page's build or a restyle (`Compilation::matched`), by what was matched and the
/// parent's values: an element matched as one before it under a parent of equal values computes the same (Chromium's
/// `MatchedPropertiesCache`, core/css/resolver/matched_properties_cache.cc, checked there by the parent's inherited
/// values; here by all of them, since `inherit` may ask for any). The rows of a list then compute their values once.
/// Dropped at the end of each pass: what the values depend on outside the key (the colour scheme, the options) does not
/// change during one.
#[derive(Default)]
pub(crate) struct MatchedCache {
    /// By the key's hash: the key, the parent's values, the values computed, the bytes their computation substituted.
    entries: HashMap<u64, Vec<(MatchedKey, Computed, Rc<Computed>, usize)>>,
    /// What each declaration applied says, by its address (`Compilation::facts_of`).
    pub(super) facts: crate::fast::HashMap<usize, (Rc<Declaration>, Rc<super::facts::Facts>)>,
    /// What each shorthand `expand` splits is split in, by its address (`Compilation::expand_shared`).
    pub(super) split: crate::fast::HashMap<usize, (Rc<Declaration>, Rc<[Rc<Declaration>]>)>,
    /// The first <summary> of each <details> asked for (`Compilation::in_details_content`).
    pub(super) summaries: crate::fast::HashMap<ElementId, Option<ElementId>>,
    pub(crate) hits: u32,
    pub(crate) misses: u32,
}

/// Entries kept for one hash: the same declarations under parents of other values.
const MATCHED_PER_KEY: usize = 4;

thread_local! {
    /// The cache on or off on this thread whatever LF_MATCHED_CACHE says (`set_matched_cache`), and the values it
    /// gave on this thread (`matched_hits`).
    static MATCHED_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static MATCHED_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The cache of computed values on or off for the pages this thread compiles from now (None: as LF_MATCHED_CACHE says),
/// for the tests that compare a page compiled with it and without it.
#[doc(hidden)]
pub fn set_matched_cache(on: Option<bool>) {
    MATCHED_ON.with(|c| c.set(on));
}

/// How many elements' values the cache gave on this thread so far.
#[doc(hidden)]
pub fn matched_hits() -> u64 {
    MATCHED_HITS.with(|c| c.get())
}

impl MatchedCache {
    /// The values computed for the same key under the same parent, if what their computation substituted fits in `room`
    /// (spent from the pass's budget).
    pub(crate) fn find(&mut self, key: &MatchedKey, parent: &Computed, room: usize, allow_resize: bool) -> Option<Rc<Computed>> {
        let found = self
            .entries
            .get_mut(&key.hash)
            .and_then(|list| list.iter_mut().find_map(|(k, p, c, spent)| {
                if *spent > room || &*k != key || !key.reuse_parent(p, parent, c, allow_resize) {
                    return None;
                }
                super::apply::spend(*spent);
                Some(Rc::clone(c))
            }));
        if found.is_some() {
            MATCHED_HITS.with(|c| c.set(c.get() + 1));
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        found
    }

    /// `computed` for the key under `parent`; its computation substituted `spent` bytes.
    pub(crate) fn keep(&mut self, key: MatchedKey, parent: &Computed, computed: Rc<Computed>, spent: usize) {
        let list = self.entries.entry(key.hash).or_default();
        if list.len() >= MATCHED_PER_KEY {
            list.remove(0);
        }
        list.push((key, parent.clone(), computed, spent));
    }
}

/// A box's content box from its style, in a containing block of `cw` × `ch` (`ch` NaN where unknown): see
/// `Compilation::query_box`. `sized`: size containment (an auto height is 0).
fn content_box(c: &Computed, cw: f64, ch: f64, sized: bool) -> (f64, f64) {
    let s = &c.style;
    let edge = |l: UiLength| l.resolve(cw).unwrap_or(0.0);
    let border = |styled: bool, w: f64| if styled { super::build::line_width(w) } else { 0.0 };
    let across = edge(s.padding.left) + edge(s.padding.right) + border(c.styled_left, c.border_left) + border(c.styled_right, c.border_right);
    let down = edge(s.padding.top) + edge(s.padding.bottom) + border(c.styled_top, c.border_top) + border(c.styled_bottom, c.border_bottom);
    let border_box = s.box_sizing == UiBoxSizing::BorderBox;
    let content = |l: UiLength, base: f64, edges: f64| l.resolve(base).map(|v| if border_box { v - edges } else { v });
    let mut w = content(s.width, cw, across).unwrap_or_else(|| cw - edge(s.margin.left) - edge(s.margin.right) - across);
    if let Some(max) = content(s.max_width, cw, across) {
        w = w.min(max);
    }
    if let Some(min) = content(s.min_width, cw, across) {
        w = w.max(min);
    }
    let h = content(s.height, ch, down).unwrap_or(if sized { 0.0 } else { f64::NAN });
    (w.max(0.0), if h.is_nan() { h } else { h.max(0.0) })
}

/// An img's picture in its content box as its object-fit and object-position place it (CSS Images 3 §5.5, §5.6), as the
/// size and position a background's are written in: fill stretches it to the box (`100% 100%`), contain and cover keep
/// its proportions, none keeps its natural size, scale-down is the smaller of none and contain (the host's
/// `paint::image_size`). Before, every img was stretched: Lunar Client's launch banner (`object-fit: cover` in a box
/// wider than its picture) was drawn squashed instead of cut.
pub(crate) fn object_fit(c: &Computed) -> (String, String) {
    let size = match &*c.object_fit {
        "contain" => "contain",
        "cover" => "cover",
        "none" => "auto",
        "scale-down" => "scale-down",
        _ => "100% 100%",
    };
    (size.into(), c.object_position.to_string())
}

/// The ids a value points to with `url(#id)` (quoted or not), in order.
fn url_ids(value: &str, ids: &mut Vec<String>) {
    let mut rest = value;
    while let Some(at) = rest.find("url(") {
        rest = &rest[at + 4..];
        let inner = rest.split(')').next().unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'');
        if let Some(id) = inner.strip_prefix('#').filter(|id| !id.is_empty()) {
            ids.push(id.to_string());
        }
    }
}

/// A -webkit- prefixed gradient's arguments as the standard function takes them (Chromium's `kCSSPrefixedLinearGradient`
/// and `kCSSPrefixedRadialGradient`): a line's angle runs counterclockwise from the right, its side is the one it starts
/// from; a radial one's centre stands first without `at`, `cover` and `contain` are its extents. vuejs.org's title,
/// `-webkit-linear-gradient(315deg, ...)` under `background-clip: text`, was a grey fill.
fn unprefix_gradient(name: &str, arguments: &mut Vec<String>) {
    let words = |argument: &str| argument.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    if name.ends_with("linear-gradient") {
        let first = words(arguments.first().map_or("", String::as_str));
        if let [one] = &first[..]
            && let Some(angle) = crate::gradient::angle(one)
        {
            arguments[0] = format!("{}deg", (90.0 - angle).rem_euclid(360.0));
        } else if !first.is_empty() && first.iter().all(|w| matches!(w.as_str(), "left" | "right" | "top" | "bottom")) {
            let to: Vec<&str> = first
                .iter()
                .map(|w| match w.as_str() {
                    "left" => "right",
                    "right" => "left",
                    "top" => "bottom",
                    _ => "top",
                })
                .collect();
            arguments[0] = format!("to {}", to.join(" "));
        }
        return;
    }
    if !name.ends_with("radial-gradient") {
        return;
    }
    // `[<position>,]? [<shape> || <size>,]? <stops>`.
    let place = |w: &String| {
        matches!(w.as_str(), "left" | "right" | "top" | "bottom" | "center") || w.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.'))
    };
    let shape = |w: &String| {
        matches!(w.as_str(), "circle" | "ellipse" | "cover" | "contain" | "closest-side" | "closest-corner" | "farthest-side" | "farthest-corner")
    };
    let first = words(arguments.first().map_or("", String::as_str));
    let at = (!first.is_empty() && first.iter().all(place)).then(|| {
        arguments.remove(0);
        first.join(" ")
    });
    let first = words(arguments.first().map_or("", String::as_str));
    let size = (!first.is_empty() && first.iter().all(|w| shape(w) || at.is_some() && place(w))).then(|| {
        arguments.remove(0);
        first
            .iter()
            .map(|w| match w.as_str() {
                "cover" => "farthest-corner",
                "contain" => "closest-side",
                other => other,
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    let head = match (size, at) {
        (Some(size), Some(at)) => format!("{size} at {at}"),
        (Some(size), None) => size,
        (None, Some(at)) => format!("at {at}"),
        (None, None) => return,
    };
    arguments.insert(0, head);
}

/// Whether a value calls another browser's prefixed gradient (`-moz-linear-gradient(...)`): Chromium drops the whole
/// declaration, and the one before it stays.
pub(super) fn foreign_gradient(value: &str) -> bool {
    value.contains("gradient(")
        && ["-moz-", "-ms-", "-o-", "-khtml-"].iter().any(|prefix| {
            value.match_indices(prefix).any(|(at, _)| {
                let name: &str = value[at + prefix.len()..].split('(').next().unwrap_or("");
                name.ends_with("gradient") && !name.contains(|c: char| !c.is_ascii_alphabetic() && c != '-')
            })
        })
}

/// `-webkit-gradient(linear, <point>, <point>, from(...), color-stop(...), to(...))`, the first syntax WebKit had, which
/// Chromium still reads, as the standard gradient's text; None for one that runs along no side or diagonal of the box, or
/// for a radial one between two circles.
fn oldest_gradient(arguments: &[String]) -> Option<String> {
    let [kind, from, to, stops @ ..] = arguments else { return None };
    if kind != "linear" {
        return None;
    }
    // A point as fractions of the box.
    let point = |p: &str| -> Option<(f64, f64)> {
        let at = |w: &str| match w {
            "left" | "top" | "0" => Some(0.0),
            "center" => Some(0.5),
            "right" | "bottom" => Some(1.0),
            _ => w.strip_suffix('%').and_then(parse_double).map(|v| v / 100.0),
        };
        let mut words = p.split_whitespace();
        Some((at(words.next()?)?, at(words.next()?)?)).filter(|_| words.next().is_none())
    };
    let ((x0, y0), (x1, y1)) = (point(from)?, point(to)?);
    let (dx, dy) = (x1 - x0, y1 - y0);
    // Along an axis from anywhere to anywhere, its stops' positions scaled to the whole side; else corner to corner.
    let (side, start, length) = if dx == 0.0 && dy != 0.0 {
        if dy > 0.0 { ("bottom", y0, dy) } else { ("top", 1.0 - y0, -dy) }
    } else if dy == 0.0 && dx != 0.0 {
        if dx > 0.0 { ("right", x0, dx) } else { ("left", 1.0 - x0, -dx) }
    } else if dx.abs() == 1.0 && dy.abs() == 1.0 {
        (
            match (dx > 0.0, dy > 0.0) {
                (true, true) => "bottom right",
                (true, false) => "top right",
                (false, true) => "bottom left",
                (false, false) => "top left",
            },
            0.0,
            1.0,
        )
    } else {
        return None;
    };
    let mut read: Vec<(f64, String)> = Vec::new();
    for stop in stops {
        let inner = |name: &str| stop.strip_prefix(name).and_then(|s| s.strip_suffix(')')).map(str::trim);
        if let Some(colour) = inner("from(") {
            read.push((0.0, colour.to_string()));
        } else if let Some(colour) = inner("to(") {
            read.push((1.0, colour.to_string()));
        } else {
            let parts = super::paint::split_top_level(inner("color-stop(")?, ',');
            let [offset, colour] = &parts[..] else { return None };
            let at = match offset.strip_suffix('%') {
                Some(p) => parse_double(p)? / 100.0,
                None => parse_double(offset)?,
            };
            read.push((at, colour.clone()));
        }
    }
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    let stops: Vec<String> = read.iter().map(|(at, colour)| format!("{colour} {}%", 100.0 * (start + at * length))).collect();
    (!stops.is_empty()).then(|| format!("linear-gradient(to {side}, {})", stops.join(", ")))
}

#[cfg(test)]
mod escape_tests {
    #[test]
    fn a_text_is_escaped_byte_by_byte_whatever_its_characters() {
        let plainly = |s: &str| -> String {
            s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
        };
        for text in ["", "a", "é", "aé", "éa", "é€😀x", "<svg d='M 0,0 L 1 1'/>", "plain-._~", " a ", "€€", "\0\u{7f}\u{80}"] {
            assert_eq!(super::escape_data_string(text), plainly(text), "{text:?}");
        }
    }
}
