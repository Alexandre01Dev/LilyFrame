//! `Compilation.Compute` and the replaced elements, faces and pseudo-element readers around it (the C#
//! `HtmlCssCompiler.cs`, from `FieldText` to `LogicalBorder`).

mod svg_motion;

use super::build::{is_toggle, option_texts, FILL_MARKER};
use super::Compilation;
use crate::cascade::Cascaded;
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
];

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
        if !multiline && self.tree[node].style.height.unit != UiLengthUnit::Auto {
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
                    _ => UiLength::Points(extra + super::build::points(v)),
                };
                let (left, right) = if c.direction == "rtl" { (16.0, 4.0) } else { (4.0, 16.0) };
                s.padding.left = add(s.padding.left, left);
                s.padding.right = add(s.padding.right, right);
                s.padding.top = add(s.padding.top, 1.0);
                s.padding.bottom = add(s.padding.bottom, 1.0);
            }
            let face = self.face_of(c);
            let widest = option_texts(&self.dom, element)
                .iter()
                .map(|t| self.options.text_width.as_ref().and_then(|tw| tw(&face, c.font_size, t)).unwrap_or(0.0))
                .fold(None, |m: Option<f64>, w| Some(m.map_or(w, |m| m.max(w))))
                .unwrap_or(0.0);
            let across = if s.box_sizing == UiBoxSizing::BorderBox {
                s.padding.left.value + s.padding.right.value + s.border.left + s.border.right
            } else {
                0.0
            };
            let total = (widest + across).ceil();
            if s.width.unit == UiLengthUnit::Auto {
                s.width = UiLength::Points(total);
            }
            super::build::intrinsic_inline_size(s, total - across);
            return None;
        }
        let input = super::build::input_type(&self.dom, element);
        if input.as_deref() == Some("range") {
            // Chromium's slider: 129 by 16 where CSS gives no size (Edge 158), its 2 px margins from the sheet.
            if s.width.unit == UiLengthUnit::Auto {
                s.width = UiLength::Points(129.0);
            }
            if s.height.unit == UiLengthUnit::Auto {
                s.height = UiLength::Points(16.0);
            }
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
            // Its baseline is its swatch wrapper's content bottom: 4 px above its own content box's (Edge 158).
            if s.vertical_align == UiVerticalAlign::Baseline {
                let below = super::build::points(s.margin.bottom) + s.border.bottom + super::build::points(s.padding.bottom) + 4.0;
                s.set_vertical_align(UiVerticalAlign::Length, -below);
            }
            return None;
        }
        if is_toggle(&self.dom, element).is_some() {
            if s.width.unit == UiLengthUnit::Auto {
                s.width = UiLength::Points(13.0);
            }
            if s.height.unit == UiLengthUnit::Auto {
                s.height = UiLength::Points(13.0);
            }
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            return None;
        }
        if tag == "canvas" {
            let e = &self.dom[element];
            let width = self.pixels(e.attr("width").map(str::trim)).unwrap_or(300);
            let height = self.pixels(e.attr("height").map(str::trim)).unwrap_or(150);
            self.natural(s, width as f64, height as f64);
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
            if ratio > 0.0 && width.is_none() && height.is_none() && s.width.unit == UiLength::Auto.unit && s.height.unit == UiLength::Auto.unit {
                // A ratio and no size at all (a view box alone): Chromium stretches it across its containing block (CSS 2
                // §10.3.2's suggestion), its height by the ratio, and its min- and max-content contributions are nothing
                // (0 by 0 in an inline-block, a float or a table cell; flex items share the line). The C# host's d3979b61.
                if s.aspect_ratio == 0.0 {
                    s.aspect_ratio = ratio;
                }
                s.width = UiLength::Stretch;
                self.natural = Some((0.0, 0.0));
            } else if ratio > 0.0 {
                if s.aspect_ratio == 0.0 {
                    s.aspect_ratio = ratio;
                }
                let across = width.unwrap_or_else(|| height.map_or(300.0, |h| h * ratio));
                self.natural = Some((across, height.unwrap_or(across / ratio)));
            } else {
                self.natural = Some((width.unwrap_or(300.0), height.unwrap_or(150.0)));
            }
            return drawn;
        }
        if tag == "object" {
            let (w, h) = self.object_size(element)?;
            self.natural(s, w, h);
            let data = self.dom[element].attr("data").unwrap_or("").to_string();
            let shown = self.options.resolve_image.as_ref().and_then(|r| r(&data))?;
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            let mut image = Image::new(&shown);
            image.size = "100% 100%".into();
            image.repeat = "no-repeat".into();
            image.alpha = if c.visible { c.group_opacity() } else { 0.0 };
            return Some(image);
        }
        if tag != "img" && input.as_deref() != Some("image") && !super::build::is_image_embed(&self.dom, element) {
            return None;
        }
        if let Some((w, h)) = self.natural_size(element) {
            self.natural(s, w, h);
        }
        let source = self.image_source(element).filter(|s| !s.is_empty());
        if let Some(address) = source.and_then(|src| self.options.resolve_image.as_ref().and_then(|r| r(&src))) {
            if s.rgba & 0xFF == 0 {
                s.rgba = FILL_MARKER;
            }
            let mut image = Image::new(&address);
            (image.size, image.position) = object_fit(c);
            image.repeat = "no-repeat".into();
            image.alpha = if c.visible { c.group_opacity() } else { 0.0 };
            return Some(image);
        }
        if s.rgba & 0xFF == 0 {
            s.rgba = 0xDDDDDDFF;
        }
        paint.insert("images that may not load here (drawn as light grey boxes)".into());
        None
    }

    /// An inline svg as an SVG image (a data: URL): its markup, what its uses point to, the page's fill on it.
    fn inline_svg(&mut self, svg: ElementId, c: &Computed) -> Option<Image> {
        if self.dom[svg].children.is_empty() {
            return None;
        }
        let color = format!("#{:06x}", c.color >> 8);
        if self.elements_by_id.is_none() {
            let mut by_id: std::collections::HashMap<String, ElementId> = std::collections::HashMap::new();
            let mut walk = vec![DOCUMENT];
            while let Some(e) = walk.pop() {
                if let Some(id) = self.dom[e].id() {
                    by_id.entry(id.to_string()).or_insert(e);
                }
                for &child in &self.dom[e].children {
                    walk.push(child);
                }
            }
            self.elements_by_id = Some(by_id);
        }
        let by_id = self.elements_by_id.as_ref().unwrap();
        let mut referenced: Vec<String> = Vec::new();
        // What the svg's elements point to: a use's href, and each `url(#id)` of their attributes and styles (a mask, a
        // clip-path, a gradient's fill, a filter, a marker), and what those point to in turn. A page often keeps them in
        // another svg: Discord's avatars mask their picture and their status dot with masks of one hidden svg of the
        // page's, so the dot was drawn as an unmasked square and the picture's mask was lost.
        // (A walk of its own, not a recursion: an svg may nest as deep as the parser lets it.)
        fn references(dom: &crate::html::Dom, by_id: &std::collections::HashMap<String, ElementId>, root: ElementId, referenced: &mut Vec<String>) {
            let mut walk: Vec<ElementId> = dom[root].children.iter().rev().copied().collect();
            let mut ids: Vec<String> = Vec::new();
            while let Some(child) = walk.pop() {
                ids.clear();
                if dom[child].tag == "use" {
                    let href = dom[child].attr("href").or_else(|| dom[child].attr("xlink:href"));
                    if let Some(href) = href.filter(|h| h.len() > 1 && h.starts_with('#')) {
                        ids.push(href[1..].to_string());
                    }
                }
                for (_, value) in &dom[child].attributes {
                    url_ids(value, &mut ids);
                }
                // Its children first, then what it points to and theirs (as the recursion went).
                let mut next: Vec<ElementId> = Vec::new();
                for id in ids.drain(..) {
                    if !referenced.contains(&id) {
                        referenced.push(id.clone());
                        if let Some(&target) = by_id.get(&id) {
                            next.extend(dom[target].children.iter().copied());
                        }
                    }
                }
                walk.extend(dom[child].children.iter().rev().copied());
                walk.extend(next.into_iter().rev());
            }
        }
        references(&self.dom, by_id, svg, &mut referenced);
        // The page's SVG properties on the svg itself, from the cascade (presentation attributes lose to it): viewBox is
        // theirs as much as fill's, and an icon's `stroke: currentColor` on the svg's class is what colours its paths.
        let inline = self.dom[svg].attr("style").map(str::to_string);
        let cascaded = self.cascade.cascade(&self.dom, svg, inline.as_deref(), &mut Vec::new());
        // Its overflow from the page's rules: hidden unless they say otherwise (svg.css: `svg:not(:root) { overflow:
        // hidden }`); visible (or auto) written on its root, where the SVG engine and the host read it, which then draw
        // what reaches past its box (Tadpole's graph draws its wires in an svg of 1×1 px).
        let overflow_visible = cascaded
            .iter()
            .rev()
            .find(|d| matches!(d.declaration.property.as_str(), "overflow" | "overflow-x" | "overflow-y"))
            .and_then(|d| d.declaration.value.split_whitespace().next().map(str::to_ascii_lowercase))
            .is_some_and(|v| v == "visible" || v == "auto");
        // A value naming the page's custom properties (fill="var(--bs-secondary-color)", Bootstrap's theme colours) takes
        // their values here, as Edge resolves them: the SVG renderer reads plain colours (the C# host's 0e5a24f9).
        let custom = c.custom.clone();
        // The page's rules on what the svg holds (and on what its uses point to elsewhere): their SVG properties, as a
        // style before the element's own, since Edge cascades the page's CSS into an inline svg and presentation
        // attributes lose to it (sb-new-age's gradient stops take their stop-color from the page).
        let mut walk: Vec<ElementId> = self.dom[svg].children.clone();
        {
            let by_id = self.elements_by_id.as_ref().unwrap();
            walk.extend(referenced.iter().filter_map(|id| by_id.get(id).copied()).filter(|&t| !is_inside(&self.dom, t, svg)));
        }
        let mut page_styles: std::collections::HashMap<ElementId, String> = std::collections::HashMap::new();
        let mut page_motion: std::collections::HashMap<ElementId, String> = std::collections::HashMap::new();
        // (The page's SVG properties on the svg itself, which its elements inherit: what an animation goes back to.)
        let root_page: Vec<String> = SVG_PAGE_PROPERTIES
            .iter()
            .filter_map(|&p| cascaded.iter().rev().find(|d| d.declaration.property == p).map(|d| format!("{p}:{}", d.declaration.value.trim())))
            .collect();
        let root_page = root_page.join(";");
        let mut has_text = false;
        // A foreignObject holding a picture alone (an img, in boxes holding nothing else): drawn as an SVG image of that
        // picture, as the img's object-fit places it (`foreign_picture`). Other HTML in a foreignObject is not drawn.
        let mut pictures: std::collections::HashMap<ElementId, (String, &'static str)> = std::collections::HashMap::new();
        while let Some(e) = walk.pop() {
            if self.dom[e].tag == "foreignobject" {
                if let Some(picture) = self.foreign_picture(e) {
                    pictures.insert(e, picture);
                }
                continue;
            }
            if self.dom[e].is_text() || self.dom[e].tag == "script" {
                continue;
            }
            has_text |= self.dom[e].tag == "text";
            walk.extend(self.dom[e].children.iter().copied());
            let cascaded = self.cascade.cascade(&self.dom, e, None, &mut Vec::new());
            let mut parts: Vec<String> = Vec::new();
            for property in SVG_PAGE_PROPERTIES {
                if let Some(d) = cascaded.iter().rev().find(|d| d.declaration.property == property) {
                    // Its math evaluated (`min(calc(1.5px * 4), 8px)`: 6px), which the SVG engine does not read.
                    let value = crate::values::resolve_math(&resolved(d.declaration.value.trim(), &custom));
                    parts.push(format!("{property}:{}", replace_current_color(&value, &color)));
                }
            }
            if !parts.is_empty() {
                page_styles.insert(e, parts.join(";"));
            }
            // Its CSS animations of SVG properties, which the host plays on the markup (`svg_motion`; its own style's
            // too, which the page's rules lose to). (Its ancestors' page styles are known: they were walked first.)
            let own = self.dom[e].attr("style").filter(|s| s.contains("animation")).map(str::to_string);
            let animated = match own {
                Some(own) => self.cascade.cascade(&self.dom, e, Some(&own), &mut Vec::new()),
                None => cascaded,
            };
            if let Some(motion) = self.svg_motion(e, &animated, &custom, &color, &page_styles, svg, &root_page) {
                // (A style written right before it, where the host puts the values of each moment.)
                page_styles.entry(e).or_default();
                page_motion.insert(e, motion);
            }
        }
        // Its root's style: the page's SVG properties on it (an icon's paths inherit their stroke and fill from the
        // svg's classes; without them a stroked path, its fill none, drew nothing at all), and for a svg holding text the
        // font it inherits from the page (the SVG engine would set it in Times New Roman 16 px otherwise).
        let mut root_style: Vec<String> = Vec::new();
        for property in SVG_PAGE_PROPERTIES {
            if let Some(d) = cascaded.iter().rev().find(|d| d.declaration.property == property) {
                let value = resolved(d.declaration.value.trim(), &custom);
                root_style.push(format!("{property}:{}", replace_current_color(&value, &color)));
            }
        }
        if has_text {
            root_style.push(format!("font-family:{}", c.font_family));
            root_style.push(format!("font-size:{}px", c.font_size));
            if c.font_weight != 400 {
                root_style.push(format!("font-weight:{}", c.font_weight));
            }
            if c.font_style == "italic" || c.font_style == "oblique" {
                root_style.push(format!("font-style:{}", c.font_style));
            }
        }
        let root_style = (!root_style.is_empty()).then(|| root_style.join(";"));
        let by_id = self.elements_by_id.as_ref().unwrap();
        let mut markup = String::new();
        #[allow(clippy::too_many_arguments)]
        fn write(
            dom: &crate::html::Dom,
            by_id: &std::collections::HashMap<String, ElementId>,
            e: ElementId,
            root: bool,
            svg: ElementId,
            color: &str,
            root_style: &Option<String>,
            referenced: &[String],
            custom: &crate::computed::CustomProperties,
            page_styles: &std::collections::HashMap<ElementId, String>,
            page_motion: &std::collections::HashMap<ElementId, String>,
            pictures: &std::collections::HashMap<ElementId, (String, &'static str)>,
            markup: &mut String,
        ) {
            let el = &dom[e];
            let page_style = if root { None } else { page_styles.get(&e) };
            if el.is_text() {
                markup.push_str(&html_encode(el.text.as_deref().unwrap_or("")));
                return;
            }
            if el.tag == "foreignobject" {
                // Its picture as an image in its place, with its own attributes (its mask, clip-path, opacity).
                if let Some((address, aspect)) = pictures.get(&e) {
                    markup.push_str("<image href=\"");
                    markup.push_str(&html_encode(address));
                    markup.push_str("\" preserveAspectRatio=\"");
                    markup.push_str(aspect);
                    markup.push('"');
                    for (name, value) in &el.attributes {
                        if matches!(name.as_str(), "href" | "xlink:href" | "preserveaspectratio" | "requiredextensions") {
                            continue;
                        }
                        markup.push(' ');
                        markup.push_str(name);
                        markup.push_str("=\"");
                        markup.push_str(&html_encode(&replace_current_color(&resolved(value, custom), color)));
                        markup.push('"');
                    }
                    markup.push_str("/>");
                }
                return;
            }
            if el.tag == "script" {
                return;
            }
            let tag = match el.tag.as_str() {
                "lineargradient" => "linearGradient",
                "radialgradient" => "radialGradient",
                "clippath" => "clipPath",
                t => t,
            };
            markup.push('<');
            markup.push_str(tag);
            if root {
                markup.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
            }
            for (name, value) in &el.attributes {
                if root && matches!(name.as_str(), "xmlns" | "style" | "width" | "height" | "class") {
                    continue;
                }
                if page_style.is_some() && name == "style" {
                    continue;
                }
                let attribute = match name.as_str() {
                    "viewbox" => "viewBox",
                    "preserveaspectratio" => "preserveAspectRatio",
                    n => n,
                };
                markup.push(' ');
                markup.push_str(attribute);
                markup.push_str("=\"");
                markup.push_str(&html_encode(&replace_current_color(&resolved(value, custom), color)));
                markup.push('"');
            }
            if root {
                if let Some(style) = root_style {
                    markup.push_str(" style=\"");
                    markup.push_str(&html_encode(style));
                    markup.push('"');
                }
            }
            if let Some(page) = page_style {
                // The page's declarations, then the element's own style (which wins over them).
                let own = el.attr("style").map(|s| replace_current_color(&resolved(s, custom), color));
                let style = match own {
                    Some(own) => format!("{page};{own}"),
                    None => page.clone(),
                };
                markup.push_str(" style=\"");
                markup.push_str(&html_encode(&style));
                markup.push('"');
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
                for id in referenced {
                    if let Some(&target) = by_id.get(id) {
                        if !is_inside(dom, target, svg) {
                            write(dom, by_id, target, false, svg, color, root_style, referenced, custom, page_styles, page_motion, pictures, markup);
                        }
                    }
                }
                markup.push_str("</defs>");
            }
            for &child in &el.children {
                write(dom, by_id, child, false, svg, color, root_style, referenced, custom, page_styles, page_motion, pictures, markup);
            }
            markup.push_str("</");
            markup.push_str(tag);
            markup.push('>');
        }
        write(&self.dom, by_id, svg, true, svg, &color, &root_style, &referenced, &custom, &page_styles, &page_motion, &pictures, &mut markup);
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
        image.alpha = if c.visible { c.group_opacity() } else { 0.0 };
        Some(image)
    }

    /// What a broken image Blink does not treat as replaced shows instead (core/html/html_image_fallback_helper.cc
    /// @158.0.8127.100, Edge 158 measured): None for an image shown as a replaced box (its file, or broken but sized);
    /// Some(None) for one that represents nothing (an empty inline box); Some(Some(text)) for the broken image icon and
    /// that text (alt, else title; empty: the icon alone). An inline one loses its width and height (AdjustHostStyle).
    ///
    /// Broken: no address chosen (no src, an empty one), or one this host does not reach (outside the site, or the
    /// network when it reads none). Never a lazy one: Edge leaves a `loading="lazy"` image below the first screen waiting,
    /// sized by its attributes (big-wikipedia-ja-earth's `src=""` images). Treated as replaced (TreatImageAsReplaced):
    /// a width and a height, or a ratio (aspect-ratio, or both attributes) and one of them, with no alt (or an empty one),
    /// or any size in quirks mode, where one stands for both (AdjustHostStyle).
    pub(crate) fn fallback_image(&mut self, element: ElementId, style: &mut UiStyle) -> Option<Option<String>> {
        if self.dom[element].attr("loading").is_some_and(|l| l.trim().eq_ignore_ascii_case("lazy")) {
            return None;
        }
        let reached = match self.image_source(element).filter(|s| !s.trim().is_empty()) {
            None => false,
            Some(source) => self.options.resolve_image.as_ref().is_none_or(|resolve| resolve(&source).is_some()),
        };
        if reached {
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
        let ratio = style.aspect_ratio > 0.0 || ratio_of("width").is_some() && ratio_of("height").is_some();
        let standards = self.options.standards_mode.unwrap_or(self.options.xhtml || !crate::html::is_quirks_mode(&self.dom));
        let replaced = if standards {
            (width && height || ratio && (width || height)) && e.attr("alt").is_none_or(str::is_empty)
        } else {
            width || height
        };
        if replaced {
            return None;
        }
        // ImageRepresentsNothing: alt (else title) empty, or none without a src.
        let alt = e.attr("alt").or_else(|| e.attr("title"));
        let src_set = e.attr("src").is_some_and(|s| !s.is_empty());
        let alt_empty = alt.is_some_and(str::is_empty);
        let nothing = src_set && alt_empty || !src_set && (alt.is_none() || alt_empty);
        let shown = (!nothing).then(|| alt.unwrap_or("").to_string());
        if style.display == UiDisplay::Inline {
            (style.width, style.height, style.aspect_ratio) = (UiLength::Auto, UiLength::Auto, 0.0);
            // One that represents nothing still makes its line (Edge: 18 px in Arial 16 px): an empty atomic box.
            if shown.is_none() {
                style.display = UiDisplay::InlineBlock;
            }
        }
        Some(shown)
    }

    /// An image's natural size: its file's (its address, `image_source`), else its width and height attributes'.
    pub(crate) fn natural_size(&mut self, element: ElementId) -> Option<(f64, f64)> {
        // A srcset candidate's file at its density: a 1900w file shown for 1000 CSS px is 1000 wide (HTML §4.8.4.3.6).
        if let Some((src, density)) = self.image_choice(element) {
            if let Some((w, h)) = self.options.image_size.as_ref().and_then(|f| f(&src)) {
                if w > 0.0 && h > 0.0 {
                    return Some((w / density, h / density));
                }
            }
        }
        let e = &self.dom[element];
        let (Some(w), Some(h)) = (e.attr("width"), e.attr("height")) else { return None };
        match (parse_double(w), parse_double(h)) {
            (Some(aw), Some(ah)) if aw > 0.0 && ah > 0.0 => Some((aw, ah)),
            _ => None,
        }
    }

    /// An image's address as Chromium picks it (`image_choice`); None for none.
    /// The picture a foreignObject holds alone, as an SVG image draws it: the address its img's source resolves to and
    /// the preserveAspectRatio its object-fit gives (cover: slice, contain and scale-down: meet, none: no scaling is
    /// not one, fill and the rest: stretched). None when it holds anything else than boxes around one img: text, other
    /// elements, a second picture. Discord's avatars are an img in a foreignObject, masked into a disc.
    fn foreign_picture(&mut self, foreign: ElementId) -> Option<(String, &'static str)> {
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
        let cascaded = self.cascade.cascade(&self.dom, img, inline.as_deref(), &mut Vec::new());
        let fit = cascaded.iter().rev().find(|d| d.declaration.property == "object-fit").map(|d| d.declaration.value.trim().to_ascii_lowercase());
        let aspect = match fit.as_deref() {
            Some("cover") => "xMidYMid slice",
            Some("contain" | "scale-down") => "xMidYMid meet",
            _ => "none",
        };
        Some((address, aspect))
    }

    pub(crate) fn image_source(&mut self, image: ElementId) -> Option<String> {
        self.image_choice(image).map(|(source, _)| source)
    }

    /// An image's address and density as Chromium picks them (the C# `ImageChoice`, 324aa4bc): in a `<picture>`, the
    /// first `<source>` before it whose `media` holds and whose type this host decodes (WebP, AVIF, JPEG XL and HEIC passed
    /// over), by its srcset and sizes; else the img's own srcset (its `src` a 1x candidate when the set has no width
    /// descriptor and no 1x), else its `src`. Among a set's candidates, Chromium's choice at a device scale of 1
    /// (HTMLSrcsetParser's SelectionLogic). None for none.
    pub(crate) fn image_choice(&mut self, image: ElementId) -> Option<(String, f64)> {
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
                if matches!(s.attr("type").unwrap_or("").trim().to_lowercase().as_str(), "image/webp" | "image/avif" | "image/jxl" | "image/heic")
                {
                    continue;
                }
                let (srcset, sizes) = (s.attr("srcset").map(str::to_string), s.attr("sizes").map(str::to_string));
                if let Some(chosen) = self.pick(image, srcset.as_deref(), sizes.as_deref(), None)
                    && !undecoded(&chosen.0)
                {
                    return Some(chosen);
                }
            }
        }
        let e = &self.dom[image];
        let src = e.attr("src").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let (srcset, sizes) = (e.attr("srcset").map(str::to_string), e.attr("sizes").map(str::to_string));
        self.pick(image, srcset.as_deref(), sizes.as_deref(), src.as_deref())
    }

    /// An image whose choice follows the viewport (a source's media, sizes): chosen again when it is resized (its style
    /// computed again, its natural size patched; the C# host's ChosenByViewport, 84973f1a).
    fn chosen_by_viewport(&mut self, image: ElementId) {
        if self.options.states {
            self.viewport_elements.insert(image);
        }
    }

    /// A srcset's candidate as Chromium picks it at a device scale of 1, its src a 1x candidate where it counts.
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
        let scale = 1.0f64;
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

    /// A source size's length in CSS px: px, vw, vh, vmin, vmax, em and rem (the initial font size, 16 px).
    fn size_length(&mut self, length: &str) -> Option<f64> {
        let v = super::lower_invariant(length.trim());
        let (w, h) = (self.viewport_width, self.viewport_height);
        for (unit, factor) in [("vmin", w.min(h) / 100.0), ("vmax", w.max(h) / 100.0), ("vw", w / 100.0), ("vh", h / 100.0), ("rem", 16.0), ("em", 16.0), ("px", 1.0)] {
            if let Some(number) = v.strip_suffix(unit)
                && let Some(n) = parse_double(number)
                && n >= 0.0
            {
                return Some(n * factor);
            }
        }
        (v == "0").then_some(0.0)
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
            layer.size = pick(&c.background_sizes, &c.background_size);
            layer.position = pick(&c.background_positions, &c.background_position);
            layer.repeat = pick(&c.background_repeats, &c.background_repeat);
            let boxed = |b: String| match b.as_str() {
                "border-box" => crate::node::BACKGROUND_CLIP_BORDER_BOX,
                "content-box" => crate::node::BACKGROUND_CLIP_CONTENT_BOX,
                "text" => crate::node::BACKGROUND_CLIP_TEXT,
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

    /// The mask's picture (mask-image's first layer), from its border box as CSS's mask-origin is; None for none (the C#
    /// host's `MaskOf`, 188d523e).
    pub(crate) fn mask_of(&mut self, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        let layer = c.mask_image.clone()?;
        let mut image = match self.layer_image(&layer, c, paint) {
            Some(image) => image,
            // A picture not there, or not yet: transparent black, so nothing of the element shows (CSS Masking 1 §4.1:
            // an icon drawn by its mask stays unseen, not a square of its colour). One of this document (`url(#id)`, an
            // svg mask) is not read: the element is drawn whole.
            None => Image::new(&super::paint::url(&layer, &mut HashSet::new()).filter(|url| !url.starts_with('#'))?),
        };
        image.is_background = true;
        image.size = c.mask_size.clone().unwrap_or_else(|| "auto".into());
        image.position = c.mask_position.clone().unwrap_or_else(|| "0% 0%".into());
        image.repeat = c.mask_repeat.clone().unwrap_or_else(|| "repeat".into());
        image.alpha = 1.0;
        Some(image)
    }

    // One layer's image: a url() the host may load, or a gradient it draws; None for none or what cannot be drawn.
    fn layer_image(&mut self, image: &str, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        let lower = image.trim().to_lowercase();
        if lower.contains("gradient(") {
            let canonical = self.gradient_text(&lower, c);
            if crate::gradient::Gradient::parse(&canonical).is_some() {
                return Some(Image::new(&format!("{}{canonical}", crate::gradient::PREFIX)));
            }
            paint.insert("background gradient not read (a grey fill where no colour is under it)".into());
            return None;
        }
        if !lower.contains("url(") {
            return None;
        }
        let url = super::paint::url(image, &mut HashSet::new())?;
        let Some(address) = self.options.resolve_image.as_ref().and_then(|r| r(&url)) else {
            paint.insert("background image that may not load here (a grey fill where no colour is under it)".into());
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
        let mut parts = Vec::new();
        for argument in super::paint::split_top_level(&gradient[open + 1..gradient.len() - 1], ',') {
            let mut out = Vec::new();
            for token in super::paint::tokens(&argument) {
                match super::paint::try_color(&token) {
                    Some(rgba) => out.push(format!("#{:08x}", rgba.unwrap_or(c.color))),
                    None => out.push(self.units(&token, c)),
                }
            }
            parts.push(out.join(" "));
        }
        format!("{}({})", gradient[..open].trim(), parts.join(", "))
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
                // Where the last line goes (document ABI 48, text_align's bits 8 to 11).
                "text-align-last" => true,
                // The underline's place, drawn by the host (bundle prop UNDERLINE_OFFSET).
                "text-underline-offset" => super::build::underline_offset_of(c).is_some(),
                // The lines' thickness, drawn by the host (bundle prop DECORATION_THICKNESS).
                "text-decoration-thickness" => super::build::decoration_thickness_of(c).is_some(),
                // How words break (document ABI 41, text_flags; keep-all is normal in the core, as it breaks no CJK).
                "overflow-wrap" => value == "break-word" || value == "anywhere",
                "word-break" => value == "break-all" || value == "keep-all" || value == "break-word",
                // How a block container's lines are chosen (text_flags bits 19 and 20).
                "text-wrap" | "text-wrap-style" => value.split_whitespace().any(|w| matches!(w, "balance" | "pretty" | "auto" | "stable")),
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
        let face = self.weighted_face_of(c);
        let auto = c.text_other.get("font-optical-sizing").map(String::as_str) != Some("none");
        let settings = c.text_other.get("font-variation-settings").map(String::as_str).unwrap_or("");
        crate::var_instance::optical_face(&face, c.font_size, auto, settings).unwrap_or(face)
    }

    /// The face of the text's family and weight.
    fn weighted_face_of(&self, c: &Computed) -> String {
        let italic = c.font_style != "normal";
        // (Found once for each family list, language, weight and slant while the faces and families known stay those
        // counted: VS Code's long font list was walked, lowered and its faces' names formatted for each element and
        // text built, a sixth of what building an element took.)
        let known = (self.options.font_faces.as_ref().map_or(0, |f| f.len()), self.options.installed_families.as_ref().map_or(0, |f| f.len()));
        {
            let memo = self.face_memo.borrow();
            if memo.0 == known
                && let Some(found) = memo.1.get(c.font_family.as_str()).and_then(|list| {
                    list.iter().find(|(lang, weight, i, _)| lang.as_deref() == c.lang.as_deref() && *weight == c.font_weight && *i == italic)
                })
            {
                return found.3.clone();
            }
        }
        let family = self.family_of(c);
        let face = self.weighted_face(&family, c.font_weight, italic);
        // One variable file holds every weight of macOS's system font: the face named is its regular one. (A family with
        // faces of its own for its weights has them matched above.)
        let alone = !self.options.font_faces.as_ref().is_some_and(|faces| {
            WEIGHT_NAMES.iter().any(|&(suffix, _)| !suffix.is_empty() && faces.contains(&format!("{family} {suffix}")))
        });
        let face = if alone { crate::var_instance::platform_weight(&face, c.font_weight).unwrap_or(face) } else { face };
        let mut memo = self.face_memo.borrow_mut();
        if memo.0 != known {
            *memo = (known, HashMap::new());
        }
        memo.1.entry(c.font_family.to_string()).or_default().push((c.lang.as_deref().map(str::to_string), c.font_weight, italic, face.clone()));
        face
    }

    /// The face of `family` for `weight`, as CSS Fonts 4 §5.2 matches weights, among the faces the platform has.
    fn weighted_face(&self, family: &str, weight: i32, italic: bool) -> String {
        let name = |suffix: &str| format!("{}{}", if suffix.is_empty() { family.to_string() } else { format!("{family} {suffix}") }, if italic { " italic" } else { "" });
        let fallback = format!("{family}{}{}", if weight >= 600 { " bold" } else { "" }, if italic { " italic" } else { "" });
        let Some(faces) = &self.options.font_faces else { return fallback };
        let available: Vec<(String, i32)> = WEIGHT_NAMES.iter().map(|&(s, w)| (name(s), w)).filter(|(n, _)| faces.contains(n)).collect();
        if available.is_empty() {
            return fallback;
        }
        // On Windows, as DirectWrite matches them (Edge leaves installed fonts to it): the nearest weight, on a tie the
        // lighter below 400 and the heavier from it (the first of equals, as LINQ's stable OrderBy).
        if self.options.weight_matching == super::WeightMatching::DirectWrite {
            let nearest = available.iter().min_by_key(|w| ((w.1 - weight).abs(), if weight < 400 { w.1 } else { -w.1 }));
            return nearest.map_or(fallback, |w| w.0.clone());
        }
        // Stable orderings, as LINQ's OrderBy and OrderByDescending.
        let up = |filter: &dyn Fn(i32) -> bool| {
            let mut v: Vec<&(String, i32)> = available.iter().filter(|w| filter(w.1)).collect();
            v.sort_by_key(|w| w.1);
            v
        };
        let down = |filter: &dyn Fn(i32) -> bool| {
            let mut v: Vec<&(String, i32)> = available.iter().filter(|w| filter(w.1)).collect();
            v.sort_by_key(|w| std::cmp::Reverse(w.1));
            v
        };
        let order: Vec<&(String, i32)> = if (400..=500).contains(&weight) {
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
        order[0].0.clone()
    }

    /// A generic family's font for a script (`fallback::generic`); on a page compiled for macOS (`Platform::platforms`
    /// holding `macos`), the Latin scripts' as Chromium has them there (`fallback::mac_generic`).
    fn generic_family(&self, name: &str, script: &str) -> Option<&'static str> {
        let mac = self.options.platform.as_ref().is_some_and(|p| p.platforms.split(' ').any(|t| t == "macos"));
        mac.then(|| crate::fallback::mac_generic(name, script)).flatten().or_else(|| crate::fallback::generic(name, script))
    }

    /// The family a text is drawn in, in lower case. CSS's generic families and the standard font are the element's
    /// language's (Edge: sans-serif is Yu Gothic in Japanese, Microsoft YaHei in simplified Chinese...; `fallback::generic`).
    fn family_of(&self, c: &Computed) -> String {
        let script = crate::fallback::script_of(c.lang.as_deref());
        for listed in c.font_family.split(',') {
            let name = super::lower_invariant(listed.trim().trim_matches(['"', '\'']));
            if name.is_empty() {
                continue;
            }
            let generic = self.generic_family(&name, script);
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
            if installed.contains(&name) {
                return name;
            }
        }
        crate::fallback::standard(script).to_string()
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
            let name = super::lower_invariant(listed.trim().trim_matches(['"', '\'']));
            if name.is_empty() {
                continue;
            }
            monospace |= name == "monospace";
            let resolved = self.generic_family(&name, script).map_or(name, str::to_string);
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
        let Some(segments) = crate::site::face_segments(face) else { return self.engine_runs(text, face, c) };
        let mut runs: Vec<(String, Option<String>)> = Vec::new();
        for ch in text.chars() {
            let code = ch as u32;
            let drawn_in = segments
                .iter()
                .find(|s| crate::cascade::range_covers(&s.ranges, code) && s.font().is_some_and(|f| f.has(code)))
                .map(|s| s.face.as_str())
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
        if let Some(font) = &site_font
            && text.chars().all(|ch| ch.is_whitespace() || font.has(ch as u32))
        {
            return None;
        }
        let fallback = self.options.font_fallback.as_ref()?;
        if !site_face && text.chars().all(|ch| (' '..='~').contains(&ch)) {
            return None;
        }
        let (rest, first, monospace) = self.font_group(c);
        let request = crate::fallback::FallbackRequest {
            text: text.to_string(),
            face: face.to_string(),
            families: rest,
            first_family: first,
            weight: c.font_weight,
            italic: c.font_style != "normal",
            monospace,
            locale: c.lang.as_deref().unwrap_or_default().to_string(),
        };
        let runs = fallback(&request);
        if runs.is_empty() || runs.iter().all(|r| r.family.is_none()) {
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
        if parts.len() > 1 || parts[0].1.is_some() { Some(parts) } else { None }
    }

    /// The face a fallback family draws in: its face for the text's weight and style (`weighted_face`), else its
    /// regular face; None when the host has neither (the run stays in the text's face).
    fn fallback_face(&self, family: &str, c: &Computed) -> Option<String> {
        let name = super::lower_invariant(family);
        let weighted = self.weighted_face(&name, c.font_weight, c.font_style != "normal");
        let Some(faces) = &self.options.font_faces else { return Some(weighted) };
        if faces.contains(&weighted) {
            Some(weighted)
        } else if faces.contains(&name) {
            Some(name)
        } else {
            None
        }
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
        std::mem::replace(&mut self.matched, (!off).then(MatchedCache::default))
    }

    /// A pass ends: its cache dropped, the one it was inside of back. LF_TRACE_MATCHED=1: its hits and misses on stderr.
    pub(crate) fn end_matched(&mut self, held: Option<MatchedCache>, what: &str) {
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
        let mut c = Computed::inherit(parent);
        if let Some(lang) = self.dom[element].attr("lang").or_else(|| self.dom[element].attr("xml:lang")) {
            c.lang = Some(lang.trim().into());
        }
        self.uses_viewport = false;
        self.current_element = Some(element);
        let mut pseudo: Vec<(String, Cascaded)> = Vec::new();
        // A foreign element's style attribute is no style (only HTML, SVG and MathML elements take one).
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style").map(str::to_string) };
        let declarations = self.cascade.cascade(&self.dom, element, inline.as_deref(), &mut pseudo);
        check_pseudo_elements(&pseudo, sink);
        let webkit_scrollbar = webkit_scrollbar_width(&pseudo, sink);
        // HTML's presentational attributes: after the browser's style, under the page's.
        let hints = self.hints(element);
        let is_root_element = self.dom[element].parent.is_some_and(|p| self.dom[p].tag == "#document");
        // The pass's cache (`MatchedCache`): an element matched as one before it, under a parent of the same values,
        // computes what that one computed. Not for what sets the root's font size or the viewport's overscroll, not for
        // an element an animation gives declarations. Its visibility as drawn (`compute_visibility`) is its own, applied
        // after: the cache keeps what is computed before it. What its computation substituted (`var()`, `env()`) is
        // spent again from the pass's MAX_SUBSTITUTED_BYTES, so that the budget runs out where it would without the cache;
        // past it, the element is computed (its var() then invalid at computed-value time).
        let visibility = (self.holds_visibility && self.pass.is_some()) || !self.visibility_held.is_empty() || !self.visibility_set.is_empty();
        let key = (self.matched.is_some() && !is_root_element && self.dom[element].tag != "html" && !self.animated.contains_key(&element))
            .then(|| MatchedKey::new(&declarations, &pseudo, &hints, &c.lang, [self.root_font_size.to_bits(), self.viewport_width.to_bits(), self.viewport_height.to_bits()]));
        if let Some(key) = &key
            && let Some(found) = self.matched.as_mut().and_then(|m| m.find(key, parent, super::apply::MAX_SUBSTITUTED_BYTES.saturating_sub(super::apply::substituted())))
        {
            self.pseudo_of.insert(element, pseudo);
            // (Kept as the cache has it, one copy for all the elements it gave, unless drawn of its own visibility.)
            let found = if visibility {
                let mut own = Computed::clone(&found);
                self.compute_visibility(element, &mut own);
                Rc::new(own)
            } else {
                found
            };
            let out = Computed::clone(&found);
            self.computed.insert(element, found);
            return out;
        }
        // (What only this element's declarations say is not drawn or not compiled, kept apart: a computation that says
        // anything is not cached, nor one that reads the viewport or warns.)
        let (outer_sink, outer_not_drawn) = (sink, not_drawn);
        let (mut own_sink, mut own_not_drawn) = (HashSet::new(), HashSet::new());
        let (sink, not_drawn) = (&mut own_sink, &mut own_not_drawn);
        let warnings_before = self.warnings.len();
        let substituted_before = super::apply::substituted();
        let webkit_parts = self.webkit_scrollbar_parts(&pseudo, &c.custom.clone());
        self.selection(&pseudo, &mut c);
        self.pseudo_of.insert(element, pseudo);
        let author = declarations.iter().position(|d| !d.source.starts_with("the browser's defaults"));
        // (The rules' declarations shared, not copied: an element of VS Code's page took some 60 of them, each a property
        // and a value cloned at every restyle.)
        let mut ordered: Vec<Rc<Declaration>> = declarations.iter().map(|d| Rc::clone(&d.declaration)).collect();
        let at = author.unwrap_or(ordered.len());
        ordered.splice(at..at, hints.into_iter().map(Rc::new));
        // What the host's animations give it discretely (`animate_declarations`): the animations origin (CSS Cascade 5
        // §6.1), over the normal declarations of every origin and under the important ones.
        if let Some(animated) = self.animated.get(&element) {
            let at = ordered.iter().position(|d| d.important).unwrap_or(ordered.len());
            ordered.splice(at..at, animated.iter().cloned().map(Rc::new));
        }
        let list = expand(ordered, sink, &mut self.warnings);
        self.apply_declarations(&mut c, parent, &list, sink, not_drawn, is_root_element);
        if !self.cascade.registered.is_empty() && c.motion.as_ref().is_some_and(|m| m.animations.is_some()) {
            let dependents: Vec<crate::css_parser::Declaration> =
                list.iter().filter(|d| !d.property.starts_with("--") && super::apply::has_substitution(&d.value)).map(|d| (**d).clone()).collect();
            self.var_dependents.insert(element, Rc::new(dependents));
            self.uses_viewport = true;
        }
        // Chromium (121 and later): the standard properties win over ::-webkit-scrollbar; then its width and parts.
        let standard = c.scrollbar_keyword != "auto" || c.scrollbar_thumb.is_some() || c.scrollbar_track.is_some();
        c.style.scrollbar_width = match c.scrollbar_keyword.as_str() {
            "none" => 0.0,
            "thin" => self.options.thin_scrollbar_width,
            _ => {
                if standard {
                    self.options.scrollbar_width
                } else {
                    webkit_scrollbar.unwrap_or(self.options.scrollbar_width)
                }
            }
        };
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
            self.root_font_size = c.font_size;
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
        if c.container_type != 0 {
            let (width, height) = self.query_box(element, &c);
            self.cascade.containers.insert(
                element,
                crate::cascade::ContainerBox { kind: c.container_type, names: c.container_names.clone(), width, height, font_size: c.font_size },
            );
        } else {
            self.cascade.containers.remove(&element);
        }
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        let keep = key.filter(|_| {
            self.matched.is_some() && own_sink.is_empty() && own_not_drawn.is_empty() && self.warnings.len() == warnings_before && !self.uses_viewport
        });
        outer_sink.extend(own_sink);
        outer_not_drawn.extend(own_not_drawn);
        // The values the cache keeps are those the element keeps: one copy for both, and for the elements it gives them.
        let shared = Rc::new(c);
        if let Some(key) = keep
            && let Some(m) = self.matched.as_mut()
        {
            m.keep(key, parent, Rc::clone(&shared), super::apply::substituted().saturating_sub(substituted_before));
        }
        // Its visibility as drawn while a transition or an animation of it runs (`compute_visibility`).
        let shared = if visibility {
            let mut own = Computed::clone(&shared);
            self.compute_visibility(element, &mut own);
            Rc::new(own)
        } else {
            shared
        };
        let out = Computed::clone(&shared);
        self.computed.insert(element, shared);
        out
    }

    /// Whether a query container is above the element (`Cascade::containers`, ancestors' styles computed before it).
    fn under_container(&self, element: ElementId) -> bool {
        let mut e = self.dom[element].parent;
        while let Some(p) = e {
            if self.cascade.containers.contains_key(&p) {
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
    /// container's auto height is 0 (size containment); otherwise as its style gives it, NaN where unknown.
    pub(crate) fn query_box(&self, element: ElementId, c: &Computed) -> (f64, f64) {
        let mut chain = Vec::new();
        let mut e = self.dom[element].parent;
        while let Some(p) = e {
            if self.dom[p].tag == "#document" {
                break;
            }
            if let Some(pc) = self.computed.get(&p) {
                chain.push(Rc::clone(pc));
            }
            e = self.dom[p].parent;
        }
        let (mut w, mut h) = (self.viewport_width, self.viewport_height);
        for (i, pc) in chain.iter().enumerate().rev() {
            (w, h) = content_box(pc, w, h, pc.container_type == 2);
            let child = if i == 0 { c } else { &chain[i - 1] };
            if let Some(area) = super::grid::query_area_width(pc, child, w) {
                w = area;
            }
        }
        content_box(c, w, h, c.container_type == 2)
    }

    /// The size the container query units of the element being computed are of (CSS Conditional 5 §3): its nearest
    /// container's (a size one where `height` is asked), else the small viewport's.
    pub(crate) fn query_size(&self, height: bool) -> (f64, f64) {
        let mut e = self.current_element.and_then(|e| self.dom[e].parent);
        while let Some(p) = e {
            if let Some(b) = self.cascade.containers.get(&p)
                && (!height || b.kind == 2)
            {
                return (b.width, if b.height.is_nan() { self.viewport_height } else { b.height });
            }
            e = self.dom[p].parent;
        }
        (self.viewport_width, self.viewport_height)
    }

    /// The colours `::selection` gives the element's selected text.
    fn selection(&self, pseudo: &[(String, Cascaded)], c: &mut Computed) {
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
            let Some(color) = color else { continue };
            if d.property == "background" || d.property == "background-color" {
                c.selection_background = Some(color);
            } else if d.property == "color" {
                c.selection_text = Some(color);
            }
        }
    }

    /// The look `::-webkit-scrollbar-thumb` and `::-webkit-scrollbar-track` give the element's scrollbars.
    fn webkit_scrollbar_parts(&self, pseudo: &[(String, Cascaded)], custom: &Rc<CustomProperties>) -> Option<CompiledScrollbar> {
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

/// The width `::-webkit-scrollbar` gives the element's scrollbars, 0 for `display: none`; None when no rule sets it.
fn webkit_scrollbar_width(pseudo: &[(String, Cascaded)], sink: &mut HashSet<String>) -> Option<f64> {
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

fn check_pseudo_elements(pseudo: &[(String, Cascaded)], sink: &mut HashSet<String>) {
    for (name, cascaded) in pseudo {
        let d = &cascaded.declaration;
        if name == "first-line" && !super::IGNORED.contains(&d.property.as_str()) {
            sink.insert(format!("::{name} styles"));
        }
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
        return Some(["font-style", "font-weight", "font-size", "line-height", "font-family", "font-kerning"].iter().map(|p| with(p, &value)).collect());
    }
    let Some(m) = font_shorthand(&value) else {
        if font_shorthand(&format!("{value} a")).is_some() {
            warnings.insert(format!("{}font: {value}", super::INVALID_PREFIX));
        } else {
            sink.insert(format!("font: {value}"));
        }
        return None;
    };
    let (mut style, mut weight) = ("normal".to_string(), "normal".to_string());
    for word in m.pre.split(' ').filter(|w| !w.is_empty()) {
        if word == "italic" || word == "oblique" {
            style = word.to_string();
        } else if matches!(word, "bold" | "bolder" | "lighter") || crate::number::parse_int(word).is_some() {
            weight = word.to_string();
        }
    }
    Some(vec![
        with("font-style", &style),
        with("font-weight", &weight),
        with("font-size", m.size),
        with("line-height", m.line_height.unwrap_or("normal")),
        with("font-family", m.family.trim()),
        with("font-kerning", "auto"),
    ])
}

/// border-inline is border-left and border-right; border-block-width: 1px 3px the top's 1px and the bottom's 3px.
fn logical_border(d: &Declaration) -> Option<Vec<Declaration>> {
    let (first, second, part) = match d.property.as_str() {
        "border-inline" => ("inline-start", "inline-end", ""),
        "border-block" => ("block-start", "block-end", ""),
        "border-inline-width" | "border-inline-style" | "border-inline-color" => ("inline-start", "inline-end", &d.property[13..]),
        "border-block-width" | "border-block-style" | "border-block-color" => ("block-start", "block-end", &d.property[12..]),
        _ => return None,
    };
    let value = d.value.trim();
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
    /// A replaced box of natural size `width` by `height` (the C# `Natural`): the core measures it by that size where
    /// the page leaves a side auto, and its natural ratio is its ratio unless the page gives one; with a zero side, no
    /// ratio.
    fn natural(&mut self, s: &mut UiStyle, width: f64, height: f64) {
        self.natural = Some((width, height));
        if width > 0.0 && height > 0.0 && s.aspect_ratio == 0.0 {
            s.aspect_ratio = width / height;
        }
    }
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

/// The SVG properties an inline svg's elements take from the page's rules (`inline_svg`), in the order they are written.
const SVG_PAGE_PROPERTIES: [&str; 24] = [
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

/// A value with its `var()` replaced by the custom properties' values (unchanged when one is missing), as the C# InlineSvg's
/// `Resolved`.
fn resolved(value: &str, custom: &crate::computed::CustomProperties) -> String {
    if super::apply::has_substitution(&value) {
        super::apply::substitute(value, custom, 0).unwrap_or_else(|| value.to_string())
    } else {
        value.to_string()
    }
}

/// `Regex.Replace(value, "currentcolor", color, RegexOptions.IgnoreCase)`.
fn replace_current_color(value: &str, color: &str) -> String {
    let lower = value.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("currentcolor") {
        out.push_str(&value[i..i + p]);
        out.push_str(color);
        i += p + 12;
    }
    out.push_str(&value[i..]);
    out
}

/// .NET's `WebUtility.HtmlEncode`.
pub fn html_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '&' => out.push_str("&amp;"),
            c if (160..256).contains(&(c as u32)) || c as u32 > 0xFFFF => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// .NET's `Uri.EscapeDataString`: everything but RFC 3986's unreserved characters percent-encoded (UTF-8, upper case).
pub fn escape_data_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A value's tokens (see the C# `Tokens`).
pub fn tokens(value: &str) -> Vec<String> {
    super::paint::tokens(value)
}

/// A picture this host does not decode by its address (WebP, AVIF, JPEG XL), the query and fragment left out.
fn undecoded(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    path.ends_with(".webp") || path.ends_with(".avif") || path.ends_with(".jxl")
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

/// A declaration as the matched-properties cache knows it: a rule's by its identity (the sheet's own, kept alive by the
/// key, so no other can take its place while the key lives), a style attribute's (parsed again at each cascade) by
/// what it says.
#[derive(Debug)]
enum KeyDeclaration {
    Rule(Rc<Declaration>),
    Own(Declaration),
}

impl PartialEq for KeyDeclaration {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (KeyDeclaration::Rule(a), KeyDeclaration::Rule(b)) => Rc::ptr_eq(a, b),
            (KeyDeclaration::Own(a), KeyDeclaration::Own(b)) => a == b,
            _ => false,
        }
    }
}

/// What an element's values are computed from besides its parent's (`Compilation::compute`): the cascade's
/// declarations in order, its pseudo-elements' (`::selection`, the scrollbars'), HTML's presentational hints, its
/// `lang`, and the root's font size and the viewport (rem and viewport units).
#[derive(Debug, PartialEq)]
pub(crate) struct MatchedKey {
    hash: u64,
    declarations: Vec<KeyDeclaration>,
    pseudo: Vec<(String, KeyDeclaration)>,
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

fn key_declaration(c: &Cascaded, h: &mut Fx) -> KeyDeclaration {
    use std::hash::Hash;
    if &*c.source == "style attribute" {
        c.declaration.property.hash(h);
        c.declaration.value.hash(h);
        c.declaration.important.hash(h);
        KeyDeclaration::Own((*c.declaration).clone())
    } else {
        (Rc::as_ptr(&c.declaration) as usize).hash(h);
        KeyDeclaration::Rule(c.declaration.clone())
    }
}

impl MatchedKey {
    pub(crate) fn new(declarations: &[Cascaded], pseudo: &[(String, Cascaded)], hints: &[Declaration], lang: &Option<crate::atom::Atom>, globals: [u64; 3]) -> MatchedKey {
        use std::hash::{Hash, Hasher};
        let mut h = Fx::default();
        let declarations: Vec<KeyDeclaration> = declarations.iter().map(|d| key_declaration(d, &mut h)).collect();
        0xFFu8.hash(&mut h);
        let pseudo: Vec<(String, KeyDeclaration)> = pseudo
            .iter()
            .map(|(name, d)| {
                name.hash(&mut h);
                (name.clone(), key_declaration(d, &mut h))
            })
            .collect();
        for d in hints {
            d.property.hash(&mut h);
            d.value.hash(&mut h);
        }
        lang.hash(&mut h);
        globals.hash(&mut h);
        MatchedKey { hash: h.finish(), declarations, pseudo, hints: hints.to_vec(), lang: lang.clone(), globals }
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
    pub(crate) fn find(&mut self, key: &MatchedKey, parent: &Computed, room: usize) -> Option<Rc<Computed>> {
        let found = self
            .entries
            .get(&key.hash)
            .and_then(|list| list.iter().find(|(k, p, _, spent)| k == key && p == parent && *spent <= room))
            .map(|(_, _, c, spent)| {
                super::apply::spend(*spent);
                Rc::clone(c)
            });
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
    let of = |l: UiLength, base: f64| -> Option<f64> {
        match l.unit {
            UiLengthUnit::Points => Some(l.value),
            UiLengthUnit::Percent => Some(l.value / 100.0 * base),
            UiLengthUnit::Calc => Some(l.value + f64::from(l.calc_percent()) / 100.0 * base),
            _ => None,
        }
    };
    let edge = |l: UiLength| of(l, cw).unwrap_or(0.0);
    let border = |styled: bool, w: f64| if styled { w } else { 0.0 };
    let across = edge(s.padding.left) + edge(s.padding.right) + border(c.styled_left, c.border_left) + border(c.styled_right, c.border_right);
    let down = edge(s.padding.top) + edge(s.padding.bottom) + border(c.styled_top, c.border_top) + border(c.styled_bottom, c.border_bottom);
    let border_box = s.box_sizing == UiBoxSizing::BorderBox;
    let content = |l: UiLength, base: f64, edges: f64| of(l, base).map(|v| if border_box { v - edges } else { v });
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
