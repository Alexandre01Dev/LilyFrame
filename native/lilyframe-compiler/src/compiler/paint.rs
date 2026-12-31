//! The paint properties (the C# `HtmlCssCompiler.Paint.cs`): colours, backgrounds, borders' colours and styles,
//! radii, underlines, opacity, visibility, cursors, outlines, shadows; what the host does not draw reported.

use super::build::FILL_MARKER;
use super::{Compilation, INVALID_PREFIX};
use crate::computed::{Computed, BLACK};
use crate::node::{shade, BorderLine, BorderSide, BorderSides, Cursor, Shadow};
use crate::number::parse_double;
use crate::ui::*;
use crate::validity::WIDE_KEYWORDS;
use crate::values::{border_width, px, resolve_math};
use std::collections::HashSet;

/// Paint properties: carried to the core's style for the host to draw, or reported as not drawn.
pub const PAINT: &[&str] = &[
    "object-fit", "object-position", "object-view-box", "color", "background-color", "background", "background-image", "border-color", "border-left-color", "border-top-color",
    "border-right-color", "border-bottom-color", "border-radius", "border-top-left-radius", "border-top-right-radius",
    "border-bottom-right-radius", "border-bottom-left-radius", "text-decoration", "text-decoration-line", "text-decoration-color", "text-decoration-style", "opacity", "visibility",
    "box-shadow", "text-shadow", "filter", "backdrop-filter", "mix-blend-mode", "clip-path", "shape-outside", "shape-margin", "shape-image-threshold", "border-shape", "corner-shape", "corner-top-left-shape", "corner-top-right-shape", "corner-bottom-right-shape", "corner-bottom-left-shape", "corner-start-start-shape", "corner-start-end-shape", "corner-end-start-shape", "corner-end-end-shape", "mask", "mask-image", "border-image", "background-clip", "-webkit-background-clip",
    "transition", "transition-property", "transition-duration", "transition-timing-function", "transition-delay", "transition-behavior", "list-style", "list-style-type", "list-style-position", "list-style-image",
    "background-size", "background-position", "background-position-x", "background-position-y", "background-repeat", "background-origin", "scrollbar-color", "z-index", "user-select", "appearance",
    "-webkit-appearance", "outline", "outline-style", "outline-width", "outline-color", "outline-offset", "caret-color", "accent-color", "cursor",
    "clip", "-webkit-mask", "-webkit-mask-image", "-webkit-mask-size", "-webkit-mask-position", "-webkit-mask-repeat", "mask-size",
    "mask-position", "mask-repeat", "mask-origin", "-webkit-mask-origin", "mask-clip", "-webkit-mask-clip", "mask-composite",
    "-webkit-mask-composite", "mask-mode", "-webkit-text-fill-color", "text-overflow", "unicode-bidi",
    // Multi-column layout (document ABI 44), applied here for their keywords and colour (see `apply_multicol`).
    "rule", "rule-width", "rule-style", "rule-color", "rule-break", "rule-visibility-items", "rule-overlap", "row-rule", "row-rule-width",
    "row-rule-style", "row-rule-color", "row-rule-break", "column-rule-break", "row-rule-visibility-items", "column-rule-visibility-items",
    "rule-inset", "rule-inset-cap", "rule-inset-junction", "rule-inset-start", "rule-inset-end", "row-rule-inset", "row-rule-inset-cap",
    "row-rule-inset-junction", "row-rule-inset-start", "row-rule-inset-end", "row-rule-inset-cap-start", "row-rule-inset-cap-end",
    "row-rule-inset-junction-start", "row-rule-inset-junction-end", "column-rule-inset", "column-rule-inset-cap", "column-rule-inset-junction",
    "column-rule-inset-start", "column-rule-inset-end", "column-rule-inset-cap-start", "column-rule-inset-cap-end",
    "column-rule-inset-junction-start", "column-rule-inset-junction-end",
    "columns", "column-count", "column-width", "column-fill", "column-span", "column-rule", "column-rule-width",
    "column-rule-style", "column-rule-color", "break-before", "break-after", "break-inside", "page-break-before",
    "page-break-after", "page-break-inside",
    // Document ABI 50: CSS Multi-column 2's rows of columns; how a box's fragments are decorated.
    "column-height", "column-wrap", "box-decoration-break",
    // Document ABI 45: what makes a stacking context the core does not see (`context_reasons`), orphans and widows.
    "isolation", "transform-style", "view-transition-name", "will-change", "orphans", "widows",
    // Document ABI 48: integers and keywords the core keeps, applied here as orphans are.
    "flex-line-count", "initial-letter", "text-box", "text-box-trim", "text-box-edge",
    "-webkit-border-image", "border-image-source", "border-image-slice", "border-image-width", "border-image-outset", "border-image-repeat",
];

/// `border-color` in the browser's sheet: the text's colour, as the page has it for the element (`ua.rs`, a table's).
pub(super) const TEXT_COLOR: &str = "-lilyframe-text";

const BORDER_STYLE_WORDS: &[&str] = &["none", "hidden", "solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset"];
const OUTLINE_STYLE_WORDS: &[&str] = &["none", "hidden", "auto", "solid", "dotted", "dashed", "double", "groove", "ridge", "inset", "outset"];

impl Compilation {
    /// A paint declaration (lower case, custom properties substituted) applied to the computed values.
    pub(crate) fn apply_paint(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, cased: &str, not_drawn: &mut HashSet<String>) {
        let (mut plain, plain_cased) = (crate::values::plain_math(value), crate::values::plain_math(cased));
        if let std::borrow::Cow::Owned(done) = &mut plain
            && let Some(near) = crate::grammar::into_range(property, done)
        {
            *done = near;
        }
        let (value, cased) = (&*plain, &*plain_cased);
        let wide = WIDE_KEYWORDS.contains(&value);
        let inherit = value == "inherit";
        if super::compute::foreign_gradient(value) {
            self.invalid(property, value);
            return;
        }
        c.gives_wide(parent, property, value);
        self.wide_page |= c.wide != 0;
        match property {
            "color" => {
                let kept = std::mem::take(&mut c.color_moves);
                if matches!(value, "inherit" | "unset" | "currentcolor" | "revert" | "revert-layer") {
                    c.color = parent.color;
                    c.color_canvas_text = parent.color_canvas_text;
                    c.color_moves = parent.color_moved_by();
                } else if value == crate::quirks::BODY_COLOR && self.quirks {
                    self.body_color_taken = true;
                    (c.color, c.color_canvas_text) = self.body_color.unwrap_or((parent.color, parent.color_canvas_text));
                } else if value == "initial" || value == "canvastext" {
                    // CanvasText: black here, white where the used colour scheme is dark (`apply`).
                    c.color = crate::computed::canvas_text(self.used_dark(c));
                    c.color_canvas_text = true;
                } else if let Some(color) = try_color(value) {
                    c.color = color.unwrap_or(parent.color);
                    c.color_canvas_text = color.is_none() && parent.color_canvas_text;
                } else {
                    c.color_moves = kept;
                    self.invalid(property, value);
                }
            }
            "background-color" => {
                if wide {
                    c.background = if inherit { parent.background } else { Some(0) };
                } else if let Some(background) = try_color(value) {
                    c.background = background;
                } else {
                    self.invalid(property, value);
                }
            }
            "background" => {
                if wide {
                    c.background = if inherit { parent.background } else { Some(0) };
                    c.background_image = inherit && parent.background_image;
                    if inherit {
                        c.background_url = parent.background_url.clone();
                        c.background_size = parent.background_size.clone();
                        c.background_position = parent.background_position.clone();
                        c.background_repeat = parent.background_repeat.clone();
                        c.background_layers = parent.background_layers.clone();
                        c.background_sizes = parent.background_sizes.clone();
                        c.background_positions = parent.background_positions.clone();
                        c.background_repeats = parent.background_repeats.clone();
                        c.background_origins = parent.background_origins.clone();
                        c.background_clips = parent.background_clips.clone();
                        c.background_clip = parent.background_clip.clone();
                    } else {
                        (c.background_origins, c.background_clips, c.background_clip) = (None, None, None);
                        c.background_url = None;
                        c.background_size = "auto".into();
                        c.background_position = "0% 0%".into();
                        c.background_repeat = "repeat".into();
                        (c.background_layers, c.background_sizes, c.background_positions, c.background_repeats) = (None, None, None, None);
                    }
                    return;
                }
                // Layers separated by commas, the first on top; the colour is the last layer's. Each layer's image (a
                // url() or a gradient) is drawn with its own position, size and repeat (backdrop).
                let layers = split_top_level(value, ',');
                let mut found = Some(0);
                for token in tokens(layers.last().unwrap()) {
                    if let Some(color) = try_color(&token) {
                        if crate::css_color::is_wide(&token) {
                            c.wide |= crate::computed::wide::FILL;
                        }
                        found = color;
                    }
                }
                c.background_image = false;
                for l in &layers {
                    c.background_image |= image_of(l);
                }
                c.background = found;
                c.background_url = url(cased, not_drawn);
                // Its bottom layer's boxes: one is the origin and the clip, two the origin then the clip.
                let boxes: Vec<String> = tokens(layers.last().unwrap())
                    .into_iter()
                    .filter(|t| matches!(t.as_str(), "border-box" | "padding-box" | "content-box" | "text" | "border-area"))
                    .collect();
                c.background_clip = boxes.last().cloned();
                // Each layer's boxes (CSS Backgrounds 3 §3.10): one box is its origin and its clip, two its origin then
                // its clip; none, padding-box and border-box.
                let (mut origins, mut clips) = (Vec::new(), Vec::new());
                for l in &layers {
                    let boxes: Vec<String> = tokens(l)
                        .into_iter()
                        .filter(|t| matches!(t.as_str(), "border-box" | "padding-box" | "content-box" | "text" | "border-area"))
                        .collect();
                    // (`border-area` alone: from the border box, Edge 159.)
                    origins.push(match boxes.first().map(String::as_str) {
                        None | Some("text") => "padding-box".into(),
                        Some("border-area") => "border-box".into(),
                        Some(of) => of.to_string(),
                    });
                    clips.push(boxes.last().cloned().unwrap_or_else(|| "border-box".into()));
                }
                (c.background_origins, c.background_clips) = (Some(origins), Some(clips));
                let top = layers.iter().find(|l| l.contains("url(")).unwrap_or(&layers[0]).clone();
                let (position, size, repeat) = layer(&top);
                c.background_repeat = repeat.into();
                c.background_position = self.units(&position, c).into();
                c.background_size = self.units(&size, c).into();
                let cased_layers = split_top_level(cased, ',');
                let (mut images, mut sizes, mut positions, mut repeats) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for l in 0..layers.len().min(cased_layers.len()) {
                    let image = tokens(&cased_layers[l]).into_iter().find(|t| {
                        let lower = t.to_lowercase();
                        lower.contains("url(") || lower.contains("gradient(")
                    });
                    images.push(image.unwrap_or_else(|| "none".into()));
                    let (position, size, repeat) = layer(&layers[l]);
                    positions.push(self.units(&position, c));
                    sizes.push(self.units(&size, c));
                    repeats.push(repeat);
                }
                (c.background_layers, c.background_sizes, c.background_positions, c.background_repeats) =
                    (Some(images), Some(sizes), Some(positions), Some(repeats));
            }
            "background-image" => {
                c.background_image = if wide { inherit && parent.background_image } else { image_of(value) };
                c.background_url = if wide {
                    if inherit { parent.background_url.clone() } else { None }
                } else {
                    url(cased, not_drawn)
                };
                c.background_layers = if wide {
                    if inherit { parent.background_layers.clone() } else { None }
                } else {
                    Some(split_top_level(cased, ','))
                };
            }
            "cursor" => {
                if wide {
                    c.cursor = if inherit || matches!(value, "unset" | "revert" | "revert-layer") { parent.cursor.clone() } else { Some(Cursor::auto()) };
                } else {
                    let resolve = self.options.resolve_image.clone();
                    let resolver = move |u: &str| resolve.as_ref().and_then(|r| r(u));
                    match Cursor::parse(value, cased, &resolver) {
                        Some(cursor) => c.cursor = Some(cursor),
                        None => self.invalid(property, value),
                    }
                }
            }
            "user-select" => {
                // CSS UI 4 §3.10: initial value is `auto`, whose used value is `none` whenever the parent's used value is `none`.
                c.selectable = match value {
                    "none" => false,
                    "text" | "all" | "contain" => true,
                    _ => parent.selectable,
                };
            }
            "appearance" | "-webkit-appearance" => {
                c.appearance = if wide {
                    if inherit { parent.appearance.clone() } else { "none".into() }
                } else {
                    value.into()
                };
            }
            "accent-color" => {
                if matches!(value, "inherit" | "unset") {
                    c.accent_color = parent.accent_color;
                } else if matches!(value, "auto" | "initial") {
                    c.accent_color = None;
                } else if let Some(colour) = self.try_color(value) {
                    c.accent_color = Some(colour);
                }
            }
            "caret-color" => {
                if value == "inherit" || value == "unset" {
                    c.caret_color = parent.caret_color;
                } else if matches!(value, "auto" | "initial" | "currentcolor") {
                    c.caret_color = None;
                } else if let Some(caret) = try_color(value) {
                    c.caret_color = caret;
                }
            }
            "outline" | "outline-style" | "outline-width" => {
                if property == "outline" {
                    (c.outline_color, c.outline_width) = (None, 3.0 * f64::from(c.zoom));
                }
                let list = match property {
                    "outline-width" if wide => vec!["medium".to_string()],
                    _ if wide => vec!["none".to_string()],
                    _ => tokens(value),
                };
                for token in &list {
                    let t = token.as_str();
                    if OUTLINE_STYLE_WORDS.contains(&t) {
                        c.outline_style = t.into();
                    } else if matches!(t, "thin" | "medium" | "thick") {
                        c.outline_width = match t {
                            "thin" => 1.0,
                            "medium" => 3.0,
                            _ => 5.0,
                        } * f64::from(c.zoom);
                    } else if let Some(o) = px(&self.units(t, c)) {
                        c.outline_width = o;
                    } else if property == "outline" && t != "invert" && t != "currentcolor" {
                        if let Some(color) = outline_color(t) {
                            c.outline_color = color;
                        }
                    }
                }
                if property == "outline"
                    && !tokens(value).iter().any(|t| OUTLINE_STYLE_WORDS.contains(&t.as_str()))
                    && tokens(value).iter().any(|t| t == "0" || px(t) == Some(0.0))
                {
                    c.outline_style = "none".into();
                }
            }
            "outline-color" => {
                if wide || value == "currentcolor" || value == "invert" {
                    c.outline_color = None;
                } else if let Some(color) = outline_color(value) {
                    c.outline_color = color;
                }
            }
            // A replaced element's picture in its box (CSS Images 3 §5.5, §5.6; not inherited): written on its image as a
            // background's size and position are (`object_fit_size`).
            "object-fit" => {
                if wide {
                    c.object_fit = if inherit { parent.object_fit.clone() } else { "fill".into() };
                } else if matches!(value, "fill" | "contain" | "cover" | "none" | "scale-down") {
                    c.object_fit = value.into();
                } else {
                    self.invalid(property, value);
                }
            }
            "object-position" => {
                if wide {
                    c.object_position = if inherit { parent.object_position.clone() } else { "50% 50%".into() };
                } else if !value.is_empty() && value.split_whitespace().count() <= 4 {
                    c.object_position = self.units(value, c).into();
                } else {
                    self.invalid(property, value);
                }
            }
            // The part of the picture its box shows (CSS Images 4 §4.3; not inherited): a rectangle as clip-path's.
            "object-view-box" => {
                let view = if inherit {
                    parent.object_view_box.clone()
                } else if wide || value == "none" {
                    None
                } else {
                    let at = c.clone();
                    let resolved = crate::clip_path::resolve_shape_units(value, &mut |token| self.units(token, &at));
                    match crate::clip_path::ClipPath::parse(&resolved, Some(cased)) {
                        Some(shape) if ["inset(", "xywh(", "rect("].iter().any(|f| value.starts_with(f)) => Some(std::rc::Rc::new(shape)),
                        _ => return self.invalid(property, value),
                    }
                };
                if c.object_view_box != view {
                    c.object_view_box = view;
                }
            }
            "outline-offset" => {
                if wide {
                    c.outline_offset = 0.0;
                } else if let Some(o) = px(&self.units(value, c)) {
                    c.outline_offset = o;
                }
            }
            "z-index" => {
                if wide || value == "auto" {
                    c.z_index = if inherit { parent.z_index } else { None };
                } else {
                    match z_index(value) {
                        Some(z) => c.z_index = Some(z),
                        None => self.invalid(property, value),
                    }
                }
            }
            "isolation" | "transform-style" | "view-transition-name" | "will-change" => {
                // What makes a stacking context the core does not see (document ABI 45; not inherited).
                use crate::computed::context;
                let bits = match property {
                    "isolation" => context::ISOLATION,
                    "transform-style" => context::PRESERVE_3D,
                    "view-transition-name" => context::VIEW_TRANSITION,
                    _ => context::WILL_CHANGE_ALL,
                };
                let set = if wide {
                    if inherit { parent.context_reasons & bits } else { 0 }
                } else {
                    match stacking_reason(property, value) {
                        Some(set) => set,
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                };
                c.context_reasons = (c.context_reasons & !bits) | set;
            }
            "text-box" | "text-box-trim" | "text-box-edge" => {
                // CSS Inline 3 §5: the lines' ends a block trims, the edges it trims them to (inherited). `text-box`
                // sets both, `trim-both` where it says edges only.
                use crate::computed::text_box::{EDGE, TRIM};
                let (trims, edges) = (property != "text-box-edge", property != "text-box-trim");
                let (trim, edge) = match value {
                    "inherit" => (parent.text_box & TRIM, parent.text_box & EDGE),
                    "unset" | "revert" | "revert-layer" => (0, parent.text_box & EDGE),
                    "initial" => (0, 0),
                    _ => match text_box_of(value, trims, edges) {
                        Some(bits) => (bits & TRIM, bits & EDGE),
                        None => return self.invalid(property, value),
                    },
                };
                if trims {
                    c.text_box = c.text_box & !TRIM | trim;
                }
                if edges {
                    c.text_box = c.text_box & !EDGE | edge;
                }
            }
            "orphans" | "widows" => {
                // Inherited, integers from 1 (CSS Fragmentation 3 §3.3), clamped to the core's 65 535; 0 is the initial 2
                // and 2 is written so (document ABI 45).
                let n = if matches!(value, "inherit" | "unset" | "revert" | "revert-layer") {
                    if property == "orphans" { parent.orphans } else { parent.widows }
                } else if value == "initial" {
                    0
                } else {
                    match break_lines(value) {
                        Some(n) => n,
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                };
                if property == "orphans" {
                    c.orphans = n;
                } else {
                    c.widows = n;
                }
            }
            "scrollbar-color" => {
                if value == "inherit" || value == "unset" {
                    (c.scrollbar_thumb, c.scrollbar_track) = (parent.scrollbar_thumb, parent.scrollbar_track);
                } else if matches!(value, "auto" | "initial" | "revert" | "revert-layer") {
                    (c.scrollbar_thumb, c.scrollbar_track) = (None, None);
                } else {
                    let t = tokens(value);
                    let pair = if t.len() == 2 { Some((try_color(&t[0]), try_color(&t[1]))) } else { None };
                    match pair {
                        Some((Some(thumb), Some(track))) => {
                            (c.scrollbar_thumb, c.scrollbar_track) = (Some(thumb.unwrap_or(c.color)), Some(track.unwrap_or(c.color)));
                        }
                        _ => self.invalid(property, value),
                    }
                }
            }
            "background-size" => {
                c.background_size = if wide {
                    if inherit { parent.background_size.clone() } else { "auto".into() }
                } else {
                    let first = split_top_level(value, ',').remove(0);
                    self.units(&first, c).into()
                };
                c.background_sizes = if wide {
                    if inherit { parent.background_sizes.clone() } else { None }
                } else {
                    Some(self.units_of(value, c))
                };
            }
            "background-position" => {
                c.background_position = if wide {
                    if inherit { parent.background_position.clone() } else { "0% 0%".into() }
                } else {
                    let first = split_top_level(value, ',').remove(0);
                    self.units(&first, c).into()
                };
                c.background_positions = if wide {
                    if inherit { parent.background_positions.clone() } else { None }
                } else {
                    Some(self.units_of(value, c))
                };
            }
            // One axis of each layer's position, the other kept (CSS Backgrounds 4 §2.5): Google's list icons are
            // `background-position-y: center`.
            "background-position-x" | "background-position-y" => {
                let y = property.ends_with('y');
                let list = |positions: &Option<Vec<String>>, first: &str| positions.clone().unwrap_or_else(|| vec![first.to_string()]);
                let own = list(&c.background_positions, c.background_position.as_str());
                let given: Vec<String> = if wide {
                    if inherit {
                        list(&parent.background_positions, parent.background_position.as_str())
                            .iter()
                            .map(|p| if y { position_axes(p).1 } else { position_axes(p).0 })
                            .collect()
                    } else {
                        vec!["0%".into()]
                    }
                } else {
                    self.units_of(value, c)
                };
                let positions: Vec<String> = (0..own.len().max(given.len()))
                    .map(|i| {
                        let (kept_x, kept_y) = position_axes(&own[i % own.len()]);
                        let new = &given[i % given.len()];
                        if y { format!("{kept_x} {new}") } else { format!("{new} {kept_y}") }
                    })
                    .collect();
                c.background_position = positions[0].as_str().into();
                c.background_positions = Some(positions);
            }
            "background-repeat" => {
                c.background_repeat = if wide {
                    if inherit { parent.background_repeat.clone() } else { "repeat".into() }
                } else {
                    split_top_level(value, ',').remove(0).into()
                };
                c.background_repeats = if wide {
                    if inherit { parent.background_repeats.clone() } else { None }
                } else {
                    Some(split_top_level(value, ','))
                };
            }
            "border-color" => {
                if wide {
                    if inherit {
                        (c.border_color_top, c.border_color_right, c.border_color_bottom, c.border_color_left) =
                            (parent.border_color_top, parent.border_color_right, parent.border_color_bottom, parent.border_color_left);
                    } else {
                        (c.border_color_top, c.border_color_right, c.border_color_bottom, c.border_color_left) = (None, None, None, None);
                    }
                    return;
                }
                // (The browser's sheet's: the text's colour as a table has it, given to its rows, shaded where `currentcolor`'s
                // grey is not.)
                if value == TEXT_COLOR {
                    let text = Some(c.color);
                    (c.border_color_top, c.border_color_right, c.border_color_bottom, c.border_color_left) = (text, text, text, text);
                    return;
                }
                let mut colors: Vec<Option<u32>> = Vec::new();
                for token in tokens(value) {
                    match try_color(&token) {
                        Some(color) => colors.push(color),
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                }
                if colors.is_empty() || colors.len() > 4 {
                    self.invalid(property, value);
                    return;
                }
                let top = colors[0];
                let right = if colors.len() > 1 { colors[1] } else { top };
                let bottom = if colors.len() > 2 { colors[2] } else { top };
                let left = if colors.len() > 3 { colors[3] } else { right };
                (c.border_color_top, c.border_color_right, c.border_color_bottom, c.border_color_left) = (top, right, bottom, left);
            }
            "border-left-color" | "border-top-color" | "border-right-color" | "border-bottom-color" => {
                let which = property.as_bytes()[7];
                let color = if wide {
                    if inherit { side(parent, which) } else { None }
                } else {
                    match try_color(value) {
                        Some(color) => color,
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                };
                match which {
                    b'l' => c.border_color_left = color,
                    b't' => c.border_color_top = color,
                    b'r' => c.border_color_right = color,
                    _ => c.border_color_bottom = color,
                }
            }
            "border-radius" => {
                if wide {
                    if inherit {
                        (c.radii, c.radii_percent) = (parent.radii, parent.radii_percent);
                        (c.radii_y, c.radii_y_percent) = (parent.radii_y, parent.radii_y_percent);
                    } else {
                        (c.radii, c.radii_percent) = (UiCorners::default(), UiCorners::default());
                        (c.radii_y, c.radii_y_percent) = (UiCorners::default(), UiCorners::default());
                    }
                    c.radii_math = if inherit { parent.radii_math.clone() } else { None };
                    return;
                }
                // The horizontal radii, then after a slash the vertical ones (CSS Backgrounds 3 §5.1; document ABI 45),
                // each half one to four values as the sides of a box.
                // (Not a calculation's slash: `calc(1em / 2)`.)
                let halves = crate::selector::split_top_level(value, b'/');
                if halves.len() > 2 {
                    self.invalid(property, value);
                    return;
                }
                let mut axes: Vec<[Radius; 4]> = Vec::new();
                for half in &halves {
                    let mut radii: Vec<Radius> = Vec::new();
                    for token in tokens(half) {
                        match self.radius(&token, c) {
                            Some(r) => radii.push(r),
                            None => {
                                self.invalid(property, value);
                                return;
                            }
                        }
                    }
                    if radii.is_empty() || radii.len() > 4 {
                        self.invalid(property, value);
                        return;
                    }
                    let given = |i: usize| radii.get(i).cloned();
                    let tl = radii[0].clone();
                    let tr = given(1).unwrap_or_else(|| tl.clone());
                    let br = given(2).unwrap_or_else(|| tl.clone());
                    let bl = given(3).unwrap_or_else(|| tr.clone());
                    axes.push([tl, tr, br, bl]);
                }
                let y = axes.pop().unwrap_or_default();
                let x = axes.pop().unwrap_or_else(|| y.clone());
                for (i, corner) in ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"].into_iter().enumerate() {
                    set_corner(c, corner, &x[i], &y[i]);
                }
            }
            "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => {
                if wide {
                    let (x, y) = if inherit {
                        (
                            (corner(&parent.radii, property), corner(&parent.radii_percent, property)),
                            (corner(&parent.radii_y, property), corner(&parent.radii_y_percent, property)),
                        )
                    } else {
                        ((0.0, 0.0), (0.0, 0.0))
                    };
                    (c.radii, c.radii_percent) = (with_corner(c.radii, property, x.0), with_corner(c.radii_percent, property, x.1));
                    (c.radii_y, c.radii_y_percent) = (with_corner(c.radii_y, property, y.0), with_corner(c.radii_y_percent, property, y.1));
                    let math = parent.radii_math.as_deref().filter(|_| inherit).map(|math| (math[corner_at(property)].clone(), math[corner_at(property) + 4].clone()));
                    set_corner_math(c, property, math.unwrap_or_default());
                    return;
                }
                // Its horizontal radius, then its vertical one (the horizontal one when left out; document ABI 45).
                let words = tokens(value);
                let mut read: Vec<Radius> = Vec::new();
                for word in words.iter().take(3) {
                    match self.radius(word, c) {
                        Some(r) => read.push(r),
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                }
                if read.is_empty() || read.len() > 2 {
                    self.invalid(property, value);
                    return;
                }
                set_corner(c, property, &read[0], &read[read.len() - 1]);
            }
            "text-decoration" | "text-decoration-line" => {
                if wide {
                    (c.underline_own, c.overline_own, c.line_through_own) =
                        if inherit { (parent.underline_own, parent.overline_own, parent.line_through_own) } else { (false, false, false) };
                    return;
                }
                let words = tokens(value);
                // Underline, overline and line-through drawn by the host (blink is not, nor in Chromium).
                let has = |line: &str| words.iter().any(|w| w == line);
                (c.underline_own, c.overline_own, c.line_through_own) = (has("underline"), has("overline"), has("line-through"));
                // The shorthand's colour, currentcolor when it names none; its style, solid when it names none.
                if property == "text-decoration" {
                    c.decoration_color = words.iter().filter(|w| *w != "currentcolor").filter_map(|w| try_color(w).flatten()).last();
                    c.decoration_style = words
                        .iter()
                        .rfind(|w| matches!(w.as_str(), "solid" | "double" | "dotted" | "dashed" | "wavy"))
                        .filter(|w| *w != "solid")
                        .cloned();
                    // Its lines' thickness, `auto` when it says none (`underline 3px red` was drawn at the font's).
                    let thick = words.iter().find(|w| is_thickness(w)).map_or("auto", String::as_str);
                    self.apply_one(c, parent, "text-decoration-thickness", thick);
                }
            }
            "text-decoration-style" => {
                if wide || value == "solid" {
                    c.decoration_style = if wide && inherit { parent.decoration_style.clone() } else { None };
                } else if matches!(value, "double" | "dotted" | "dashed" | "wavy") {
                    c.decoration_style = Some(value.to_string());
                } else {
                    self.invalid(property, value);
                }
            }
            "text-decoration-color" => {
                if wide || value == "currentcolor" {
                    c.decoration_color = if inherit { parent.decoration_color } else { None };
                } else if let Some(decoration) = try_color(value) {
                    c.decoration_color = Some(decoration.unwrap_or(BLACK));
                } else {
                    self.invalid(property, value);
                }
            }
            "box-shadow" => {
                if wide || value == "none" {
                    c.box_shadows = if wide && inherit { parent.box_shadows.clone() } else { None };
                    return;
                }
                let mut shadows = Vec::new();
                for l in split_top_level(value, ',') {
                    let (mut inset, mut colored) = (false, false);
                    let mut color = None;
                    let mut lengths: Vec<f64> = Vec::new();
                    for token in tokens(l.trim()) {
                        if token == "inset" && !inset {
                            inset = true;
                            continue;
                        }
                        let p = self.units(&token, c);
                        if matches!(p.as_str(), "0" | "+0" | "-0") {
                            lengths.push(0.0);
                            continue;
                        }
                        if let Some(n) = p.strip_suffix("px").and_then(parse_double) {
                            lengths.push(n);
                            continue;
                        }
                        if !colored {
                            if let Some(rgba) = try_color(&token) {
                                (color, colored) = (rgba, true);
                                continue;
                            }
                        }
                        self.invalid(property, value);
                        return;
                    }
                    if lengths.len() < 2 || lengths.len() > 4 || (lengths.len() >= 3 && lengths[2] < 0.0) {
                        self.invalid(property, value);
                        return;
                    }
                    shadows.push(Shadow {
                        x: lengths[0],
                        y: lengths[1],
                        blur: if lengths.len() > 2 { lengths[2] } else { 0.0 },
                        spread: if lengths.len() > 3 { lengths[3] } else { 0.0 },
                        rgba: color,
                        inset,
                    });
                }
                c.box_shadows = Some(shadows);
            }
            "opacity" => {
                if wide {
                    c.opacity = if inherit { parent.opacity * parent.group_took } else { 1.0 };
                    return;
                }
                // (A math function of a number or of a percentage: animejs.com's black veil, `calc(var(--overlay-opacity) *
                // .4)`, was dropped, and drawn whole over its page.)
                let resolved;
                let value = if value.contains('(') {
                    resolved = self.units(value, c);
                    resolved.as_str()
                } else {
                    value
                };
                let percent = value.ends_with('%');
                let Some(o) = parse_double(if percent { &value[..value.len() - 1] } else { value }).filter(|o| !o.is_nan()) else {
                    self.invalid(property, value);
                    return;
                };
                c.opacity = (if percent { o / 100.0 } else { o }).clamp(0.0, 1.0);
            }
            "visibility" => {
                // collapse (document ABI 48): hidden, and a table track that takes no room (finish sets the bit on the
                // track displays only, Blink's table_layout_utils.cc and table_layout_algorithm_types.cc).
                (c.visible, c.collapsed) = match value {
                    "hidden" => (false, false),
                    "collapse" => (false, true),
                    "visible" | "initial" => (true, false),
                    _ => (parent.visible, parent.collapsed),
                };
                c.visible &= !c.skipped;
            }
            "flex-line-count" => {
                // Not inherited, an integer from 1 (Blink 158: FlexLineCount::ParseSingleValue, a positive integer; a
                // uint16_t), clamped to 65 535; 1, the initial value, as 0. calc() is not taken here.
                c.flex_line_count = if value == "inherit" {
                    parent.flex_line_count
                } else if wide {
                    0
                } else {
                    match positive_integer(value) {
                        Some(n) if n == 1 => 0,
                        Some(n) => n,
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                };
            }
            "initial-letter" => {
                // Not inherited; a ::first-letter's (written there, not floated: Blink's
                // LayoutBlockFlow::IsInitialLetterBox).
                c.initial_letter = if value == "inherit" {
                    parent.initial_letter
                } else if wide || value == "normal" {
                    None
                } else {
                    match initial_letter(value) {
                        Some(letter) => Some(letter),
                        None => {
                            self.invalid(property, value);
                            return;
                        }
                    }
                };
            }
            "list-style" | "list-style-type" | "list-style-position" => {
                // Inherited: whether a list item has a marker, its counter style (or string), inside its box or not.
                if wide {
                    let from = matches!(value, "inherit" | "unset");
                    if property != "list-style-position" {
                        (c.list_style_type, c.list_markers) = if from { (parent.list_style_type.clone(), parent.list_markers) } else { ("disc".into(), true) };
                    }
                    if property == "list-style" {
                        c.list_style_image = if from { parent.list_style_image.clone() } else { None };
                    }
                    if property != "list-style-type" {
                        c.list_inside = from && parent.list_inside;
                    }
                    return;
                }
                if property == "list-style-position" {
                    if value == "inside" || value == "outside" {
                        c.list_inside = value == "inside";
                    } else {
                        self.invalid(property, value);
                    }
                    return;
                }
                let mut ty: Option<String> = None;
                let mut inside: Option<bool> = None;
                let mut image = false;
                // A string keeps its case and its spaces (list-style-type: "- ").
                let all = if property == "list-style" { tokens(cased) } else { vec![cased.trim().to_string()] };
                for token in all {
                    let t = super::lower_invariant(&token);
                    // (Alone, a counter style's name.)
                    if property == "list-style" && (t == "inside" || t == "outside") {
                        inside = Some(t == "inside");
                    } else if t.starts_with("url(") {
                        image = true;
                        c.list_style_image = url(&token, not_drawn);
                    } else if t.contains("gradient(") {
                        image = true;
                        c.list_style_image = self.layer_image(&token, c, not_drawn).map(|image| image.address);
                    } else if t.starts_with("image-set(") {
                        // (Not drawn as a marker: the counter's style is, as without a picture.)
                        not_drawn.insert(format!("list-style: {t}"));
                    } else if t != "none" || ty.is_none() {
                        // (A style of the page's keeps its case, by which it is told from others.)
                        let cased = token.starts_with(['"', '\'']) || t != token && t != "none" && !super::counter_styles::is_predefined(&t);
                        ty = Some(if cased { token } else { t });
                    }
                }
                c.list_style_type = ty.map(crate::atom::Atom::from).unwrap_or_else(|| "disc".into());
                if property == "list-style" {
                    c.list_inside = inside.unwrap_or(false);
                    if !image {
                        c.list_style_image = None;
                    }
                }
                c.list_markers = c.list_style_type != "none" || image;
            }
            "list-style-image" => {
                // (On its way from a picture to another: the one there is the most of.)
                let (cased, value) = (super::between::most_of(cased), super::between::most_of(value));
                // Inherited: the marker's picture (marker), none, a url() or a gradient, kept as its address.
                c.list_style_image = if wide {
                    if inherit || value == "unset" { parent.list_style_image.clone() } else { None }
                } else if value == "none" {
                    None
                } else if value.contains("gradient(") {
                    self.layer_image(cased, c, not_drawn).map(|image| image.address)
                } else {
                    url(cased, not_drawn)
                };
                c.list_markers = c.list_style_type != "none" || c.list_style_image.is_some();
            }
            "clip" => {
                // CSS 2 §11.1.2: an absolutely positioned box shows only the rectangle, its edges from the border box's
                // top and left (auto: the border box's edge); one of no area (the visually hidden pattern) shows nothing
                // of it; another is drawn, and the pointer finds nothing outside it, as clip-path: rect() is
                // (`Computed::positioned_clip`; Chromium hit-tests a point outside the rectangle past the box too).
                (c.clip_empty, c.clip_rect) = (false, None);
                if wide || value == "auto" {
                    return;
                }
                if !value.starts_with("rect(") || !value.ends_with(')') {
                    self.invalid(property, value);
                    return;
                }
                let sides: Vec<String> = value[5..value.len() - 1].split([',', ' ']).filter(|s| !s.is_empty()).map(str::to_string).collect();
                if sides.len() != 4 {
                    self.invalid(property, value);
                    return;
                }
                let (font_size, rem) = (c.font_size, self.root_font_size);
                let mut side = |i: usize| -> Option<f64> {
                    if sides[i] == "auto" {
                        return None;
                    }
                    let px = crate::values::resolve_math(&self.resolve_units(&sides[i], font_size, rem, c));
                    Some(if px == "0" {
                        0.0
                    } else {
                        px.strip_suffix("px").and_then(parse_double).unwrap_or(f64::NAN)
                    })
                };
                let (top, right, bottom, left) = (side(0), side(1), side(2), side(3));
                c.clip_empty = matches!((right, left), (Some(r), Some(l)) if r <= l) || matches!((bottom, top), (Some(b), Some(t)) if b <= t);
                if !c.clip_empty {
                    let edge = |side: Option<f64>| side.map_or("auto".to_string(), |v| format!("{v}px"));
                    let finite = [top, right, bottom, left].iter().all(|side| side.is_none_or(f64::is_finite));
                    let shape = format!("rect({} {} {} {})", edge(top), edge(right), edge(bottom), edge(left));
                    c.clip_rect = finite.then(|| crate::clip_path::ClipPath::parse(&shape, None)).flatten().map(std::rc::Rc::new);
                    if c.clip_rect.is_none() {
                        not_drawn.insert("clip: rect() of some area (drawn unclipped)".into());
                    }
                }
            }
            "transition" => {
                // Run by the host's transition runner when a state changes what they name (not inherited).
                if wide {
                    let from = if inherit { parent.motion.as_deref().cloned().unwrap_or_default() } else { Default::default() };
                    c.with_motion(|m| {
                        m.transition_discrete = from.transition_discrete;
                        (m.transition_properties, m.transition_durations, m.transition_easings, m.transition_delays) =
                            (from.transition_properties, from.transition_durations, from.transition_easings, from.transition_delays)
                    });
                    return;
                }
                let Some((p, d, e, l)) = crate::motion::TransitionSpec::shorthand(value) else {
                    self.invalid(property, value);
                    return;
                };
                let p = crate::motion::TransitionSpec::shorthand(cased).map_or(p.clone(), |written| named_as_written(p, &written.0));
                let discrete = behaviors(value);
                c.with_motion(|m| {
                    m.transition_discrete = discrete;
                    (m.transition_properties, m.transition_durations, m.transition_easings, m.transition_delays) = (Some(p), Some(d), Some(e), Some(l));
                });
            }
            "transition-property" | "transition-duration" | "transition-timing-function" | "transition-delay" => {
                let from = parent.motion.as_deref();
                let v = if wide {
                    if inherit {
                        from.and_then(|m| match property {
                            "transition-property" => m.transition_properties.clone(),
                            "transition-duration" => m.transition_durations.clone(),
                            "transition-timing-function" => m.transition_easings.clone(),
                            _ => m.transition_delays.clone(),
                        })
                    } else {
                        None
                    }
                } else {
                    Some(if property == "transition-property" { named_as_written(crate::motion::list(value), &crate::motion::list(cased)) } else { crate::motion::list(value) })
                };
                c.with_motion(|m| match property {
                    "transition-property" => m.transition_properties = v,
                    "transition-duration" => m.transition_durations = v,
                    "transition-timing-function" => m.transition_easings = v,
                    _ => m.transition_delays = v,
                });
            }
            "transition-behavior" => {
                let discrete = if inherit { parent.motion.as_ref().and_then(|m| m.transition_discrete.clone()) } else { behaviors(value) };
                if discrete.is_some() || c.motion.is_some() {
                    c.with_motion(|m| m.transition_discrete = discrete);
                }
            }
            "background-clip" | "-webkit-background-clip" => {
                // The colour is clipped as the bottom layer is (CSS Backgrounds 3 §3.10); its images all so too here.
                if wide {
                    c.background_clip = if inherit { parent.background_clip.clone() } else { None };
                    c.background_clips = if inherit { parent.background_clips.clone() } else { None };
                    return;
                }
                let clips: Vec<String> = split_top_level(value, ',').iter().map(|s| s.trim().to_string()).collect();
                if !clips.iter().all(|clip| matches!(clip.as_str(), "border-box" | "padding-box" | "content-box" | "text" | "border-area")) {
                    self.invalid(property, value);
                    return;
                }
                c.background_clip = clips.last().cloned();
                c.background_clips = Some(clips);
            }
            "background-origin" => {
                if wide {
                    c.background_origins = if inherit { parent.background_origins.clone() } else { None };
                    return;
                }
                let origins: Vec<String> = split_top_level(value, ',').iter().map(|s| s.trim().to_string()).collect();
                if !origins.iter().all(|o| matches!(o.as_str(), "border-box" | "padding-box" | "content-box")) {
                    self.invalid(property, value);
                    return;
                }
                c.background_origins = Some(origins);
            }
            "text-shadow" => {
                // Inherited: none, or shadows <x> <y> <blur>? with a colour before or after (CSS Text Decoration 3 §4):
                // the text's silhouette blurred (its standard deviation half the blur radius), tinted and offset under it,
                // the first shadow on top. A shadow without a colour takes its text's (currentcolor, kept None).
                if wide {
                    c.text_shadows = if value == "initial" { None } else { parent.text_shadows.clone() };
                    return;
                }
                if value == "none" {
                    c.text_shadows = None;
                    return;
                }
                let mut shadows = Vec::new();
                for layer in split_top_level(value, ',') {
                    let (mut colored, mut color, mut lengths, mut before_color) = (false, None, Vec::<f64>::new(), 0usize);
                    for token in tokens(layer.trim()) {
                        let px = self.units(&token, c);
                        let length = if matches!(px.as_str(), "0" | "+0" | "-0") {
                            Some(0.0)
                        } else {
                            px.strip_suffix("px").and_then(crate::number::parse_double)
                        };
                        if let Some(l) = length
                            && !(colored && before_color > 0)
                        {
                            lengths.push(l);
                            continue;
                        }
                        if length.is_none()
                            && !colored
                            && let Some(rgba) = try_color(&token)
                        {
                            (color, colored, before_color) = (rgba, true, lengths.len());
                            continue;
                        }
                        self.invalid(property, value);
                        return;
                    }
                    if lengths.len() < 2 || lengths.len() > 3 || lengths.len() == 3 && lengths[2] < 0.0 {
                        self.invalid(property, value);
                        return;
                    }
                    let blur = if lengths.len() > 2 { lengths[2] } else { 0.0 };
                    shadows.push(Shadow { x: lengths[0], y: lengths[1], blur, spread: 0.0, rgba: color, inset: false });
                }
                c.text_shadows = Some(std::rc::Rc::new(shadows));
            }
            "-webkit-text-fill-color" => {
                // Inherited; the text's own fill over its colour (currentcolor, the initial value, is its colour):
                // transparent text over a background-clip: text background.
                if matches!(value, "inherit" | "unset") {
                    c.text_fill_color = parent.text_fill_color;
                } else if matches!(value, "initial" | "currentcolor" | "revert" | "revert-layer") {
                    c.text_fill_color = None;
                } else if let Some(fill) = try_color(value) {
                    c.text_fill_color = fill;
                } else {
                    self.invalid(property, value);
                }
            }
            "border-image" | "-webkit-border-image" | "border-image-source" | "border-image-slice" | "border-image-width"
            | "border-image-outset" | "border-image-repeat" => self.apply_border_image(c, parent, property, value, cased),
            "mask-image" | "-webkit-mask-image" => {
                // Each layer a url() or a gradient, through which the element shows (`mask_of`).
                c.mask_image = if wide || value == "none" { None } else { Some(cased.trim().to_string()) };
            }
            "mask-size" | "-webkit-mask-size" => {
                c.mask_size = if wide { None } else { Some(self.units_of(value, c).join(",")) };
            }
            "mask-position" | "-webkit-mask-position" => {
                c.mask_position = if wide { None } else { Some(self.units_of(value, c).join(",")) };
            }
            "mask-repeat" | "-webkit-mask-repeat" => {
                c.mask_repeat = if wide { None } else { Some(value.trim().to_string()) };
            }
            "mask-mode" => {
                let luminous = !wide && value.split(',').any(|w| w.trim() == "luminance");
                c.mask_mode = luminous.then(|| value.trim().to_string());
            }
            "mask-origin" | "-webkit-mask-origin" | "mask-clip" | "-webkit-mask-clip" | "mask-composite" | "-webkit-mask-composite" => {
                // (The boxes by their first names.)
                let words: Vec<&str> = if wide { Vec::new() } else { value.split(',').map(|w| first_box(w.trim()).unwrap_or(w.trim())).collect() };
                let known = |w: &&str| match property.trim_start_matches("-webkit-") {
                    "mask-composite" => mask_composite(w).is_some(),
                    "mask-clip" => matches!(*w, "border-box" | "padding-box" | "content-box" | "fill-box" | "stroke-box" | "view-box" | "no-clip" | "border" | "padding" | "content" | "text"),
                    _ => matches!(*w, "border-box" | "padding-box" | "content-box" | "fill-box" | "stroke-box" | "view-box" | "border" | "padding" | "content"),
                };
                if !words.iter().all(known) {
                    self.invalid(property, value);
                    return;
                }
                let list = (!wide).then(|| words.join(","));
                match property.trim_start_matches("-webkit-") {
                    "mask-origin" => c.mask_origin = list,
                    "mask-clip" => c.mask_clip = list,
                    _ => c.mask_composite = list.map(|_| words.iter().filter_map(|w| mask_composite(w)).collect::<Vec<_>>().join(",")),
                }
            }
            "mask" | "-webkit-mask" => {
                (c.mask_image, c.mask_size, c.mask_position, c.mask_repeat) = (None, None, None, None);
                (c.mask_origin, c.mask_clip, c.mask_composite, c.mask_mode) = (None, None, None, None);
                if wide || value == "none" {
                    return;
                }
                // A layer at a time: its picture, its position, size and repeat as a background layer's, its boxes (one
                // for both, or its origin and then its clip), how it is put with the ones under it and by what it masks.
                let mut lists: [Vec<String>; 7] = Default::default();
                let mut modes: Vec<&str> = Vec::new();
                for written in split_top_level(cased, ',') {
                    let picture = tokens(&written).into_iter().find(|t| {
                        let lower = t.to_ascii_lowercase();
                        lower.contains("url(") || lower.contains("gradient(")
                    });
                    let (mut boxes, mut composite) = (Vec::new(), "add");
                    let words: Vec<String> = tokens(&space_slashes(&super::lower_invariant(&written)))
                        .into_iter()
                        .filter(|t| match t.as_str() {
                            "border-box" | "padding-box" | "content-box" | "fill-box" | "stroke-box" | "view-box" | "no-clip" => {
                                boxes.push(t.clone());
                                false
                            }
                            // (The text's shape, its old name's; drawn as the box is.)
                            "text" if boxes.is_empty() => {
                                boxes.extend(["border-box".to_string(), "text".to_string()]);
                                false
                            }
                            t if first_box(t).is_some() => {
                                boxes.extend(first_box(t).map(str::to_string));
                                false
                            }
                            "add" | "subtract" | "intersect" | "exclude" => {
                                composite = mask_composite(t).unwrap_or("add");
                                false
                            }
                            t => !matches!(t, "none" | "alpha" | "luminance" | "match-source") && (!t.contains('(') || crate::values::MATH_FUNCTIONS.iter().any(|f| t.starts_with(f))),
                        })
                        .collect();
                    let luminous = tokens(&written).iter().any(|t| t.eq_ignore_ascii_case("luminance"));
                    modes.push(if luminous { "luminance" } else { "match-source" });
                    let (position, size, repeat) = layer(&words.join(" "));
                    let clip = boxes.last().cloned().unwrap_or_else(|| "border-box".into());
                    let origin = boxes.into_iter().find(|b| b != "no-clip").unwrap_or_else(|| "border-box".into());
                    let (position, size) = (self.units(&position, c), self.units(&size, c));
                    let layer = [picture.unwrap_or_else(|| "none".into()), size, position, repeat, origin, clip, composite.into()];
                    lists.iter_mut().zip(layer).for_each(|(list, v)| list.push(v));
                }
                // (Without a picture, what it says of its place still holds: `mask: none center/1em no-repeat`, the picture
                // given by another rule, is how svelte.dev draws its icons.)
                let pictured = lists[0].iter().any(|p| p != "none");
                let [image, size, position, repeat, origin, clip, composite] = lists.map(|list| Some(list.join(",")));
                let image = image.filter(|_| pictured);
                (c.mask_image, c.mask_size, c.mask_position, c.mask_repeat) = (image, size, position, repeat);
                (c.mask_origin, c.mask_clip, c.mask_composite) = (origin, clip, composite);
                c.mask_mode = modes.contains(&"luminance").then(|| modes.join(","));
            }
            "clip-path" => {
                // A shape that leaves nothing (inset(50%) or more across, a polygon of no area): nothing of the box
                // shows, as with clip: rect(0 0 0 0). Another basic shape (polygon, circle, ellipse, inset, xywh, rect,
                // path) is drawn: the element and all it holds as one picture through the shape's coverage, its lengths'
                // units in pixels here and its percentages of the border box when drawn; url() and shape() are reported
                // (the C# host's 9f49e900).
                use crate::computed::context::CLIP_PATH;
                if inherit {
                    (c.clip_path_empty, c.clip_path) = (parent.clip_path_empty, parent.clip_path.clone());
                    c.context_reasons = (c.context_reasons & !CLIP_PATH) | (parent.context_reasons & CLIP_PATH);
                    return;
                }
                // Any value but none makes a stacking context, drawn or reported (document ABI 45).
                c.context_reasons = (c.context_reasons & !CLIP_PATH) | if !wide && value != "none" { CLIP_PATH } else { 0 };
                c.clip_path_empty = !wide && empty_clip_path(value);
                c.clip_path = None;
                if !wide && value != "none" && !c.clip_path_empty {
                    let resolved = self.shape_units(value, c);
                    c.clip_path = crate::clip_path::ClipPath::parse(&resolved, Some(cased)).map(std::rc::Rc::new);
                    if c.clip_path.is_none() {
                        not_drawn.insert(property.to_string());
                    }
                }
            }
            "shape-outside" => {
                // CSS Shapes 1 §3: the lines beside a float keep to it, a basic shape in one of its boxes or that box, its
                // lengths' units in pixels here and its percentages of the box's when it is laid out.
                if inherit {
                    c.shape_outside = parent.shape_outside.clone();
                    return;
                }
                if wide || value == "none" {
                    c.shape_outside = None;
                    return;
                }
                let resolved = self.shape_units(value, c);
                match crate::clip_path::ShapeOutside::parse(&resolved, cased) {
                    Some(shape) => c.shape_outside = Some(std::rc::Rc::new(shape)),
                    // An image: what it covers is read once the box is known (`shape_of`).
                    None if value.starts_with("url(") && self.options.image_rows.is_some() => {
                        c.shape_outside = url(cased, not_drawn).map(|image| {
                            std::rc::Rc::new(crate::clip_path::ShapeOutside { within: 'c', shape: None, image: Some(image.into()) })
                        });
                    }
                    // Another image, which the lines do not go around: they keep to the margin box.
                    None if value.starts_with("url(") || value.contains("gradient(") || value.contains("image(") => {
                        c.shape_outside = None;
                        not_drawn.insert(property.to_string());
                    }
                    None => self.invalid(property, value),
                }
            }
            // A number or a percentage, held between 0 and 1 (CSS Shapes 1 §4.2).
            "shape-image-threshold" => {
                if inherit {
                    c.shape_threshold = parent.shape_threshold;
                } else if wide {
                    c.shape_threshold = 0.0;
                } else {
                    let (number, scale) = value.strip_suffix('%').map_or((value, 1.0), |n| (n, 100.0));
                    match parse_double(number) {
                        Some(n) => c.shape_threshold = (n / scale).clamp(0.0, 1.0) as f32,
                        None => self.invalid(property, value),
                    }
                }
            }
            "shape-margin" => {
                if inherit {
                    c.shape_margin = parent.shape_margin;
                } else if wide {
                    c.shape_margin = crate::clip_path::ClipLength::default();
                } else {
                    let resolved = self.shape_units(value, c);
                    match crate::clip_path::length(&resolved) {
                        Some(margin) if margin.percent != 0.0 || margin.px >= 0.0 => c.shape_margin = margin,
                        _ => self.invalid(property, value),
                    }
                }
            }
            "corner-shape" | "corner-top-left-shape" | "corner-top-right-shape" | "corner-bottom-right-shape"
            | "corner-bottom-left-shape" | "corner-start-start-shape" | "corner-start-end-shape" | "corner-end-start-shape"
            | "corner-end-end-shape" => {
                // CSS Borders 4 §6: the shape of a corner its border-radius rounds (a superellipse's parameter K). Its
                // logical longhands as in horizontal-tb, left to right.
                let index = match property {
                    "corner-top-left-shape" | "corner-start-start-shape" => Some(0),
                    "corner-top-right-shape" | "corner-start-end-shape" => Some(1),
                    "corner-bottom-right-shape" | "corner-end-end-shape" => Some(2),
                    "corner-bottom-left-shape" | "corner-end-start-shape" => Some(3),
                    _ => None,
                };
                let shapes = if inherit {
                    Some(parent.corner_shape)
                } else if wide {
                    Some([1.0; 4])
                } else {
                    match index {
                        Some(_) => crate::clip_path::corner_shape_parameter(value).map(|k| [k; 4]),
                        None => crate::clip_path::corner_shapes(value),
                    }
                };
                match (shapes, index) {
                    (Some(k), Some(i)) => c.corner_shape[i] = k[i],
                    (Some(k), None) => c.corner_shape = k,
                    (None, _) => self.invalid(property, value),
                }
            }
            "border-shape" => {
                // CSS Borders 4 §7: one basic shape is the element's outline (its background fills it, its border strokes
                // its path); two are an outer and an inner one, the border filled between them. What it holds is clipped
                // to the outer shape (`clip_path::BorderShape`). Drawn as a layer through the shape, a stacking context
                // as a clip-path's (the spec makes none).
                use crate::computed::context::CLIP_PATH;
                if inherit {
                    c.border_shape = parent.border_shape.clone();
                } else if wide || value == "none" {
                    c.border_shape = None;
                } else {
                    let resolved = resolve_math(&self.shape_units(value, c));
                    use crate::clip_path::{shape_box, BorderShape, ClipPath};
                    let shapes = crate::clip_path::split_shapes(&resolved);
                    c.border_shape = match shapes.as_slice() {
                        [(one, b)] => ClipPath::parse(one, None).map(|shape| BorderShape {
                            shape,
                            boxes: [b.unwrap_or(shape_box::HALF_BORDER), shape_box::PADDING],
                            ..Default::default()
                        }),
                        [(outer, a), (inner, b)] => ClipPath::parse(outer, None).zip(ClipPath::parse(inner, None)).map(|(shape, inner)| BorderShape {
                            shape,
                            inner: Some(inner),
                            boxes: [a.unwrap_or(shape_box::BORDER), b.unwrap_or(shape_box::PADDING)],
                            ..Default::default()
                        }),
                        _ => None,
                    }
                    .map(std::rc::Rc::new);
                    if c.border_shape.is_none() {
                        not_drawn.insert(property.to_string());
                    }
                }
                if c.border_shape.is_some() {
                    c.context_reasons |= CLIP_PATH;
                } else if c.clip_path.is_none() {
                    c.context_reasons &= !CLIP_PATH;
                }
            }
            "columns" | "column-count" | "column-width" | "column-fill" | "column-span" | "column-rule" | "column-rule-width"
            | "column-rule-style" | "column-rule-color" | "break-before" | "break-after" | "break-inside" | "page-break-before"
            | "page-break-after" | "page-break-inside" | "column-height" | "column-wrap" | "box-decoration-break" => {
                let rules = property.starts_with("column-rule");
                c.gap_rules |= rules;
                // (A list of rules is read whole, once the box is made: `gap_rules_of`.)
                if !self.apply_multicol(c, parent, property, value) && !rules {
                    self.invalid(property, value);
                }
            }
            name if name.starts_with("rule") || name.starts_with("row-rule") || name.starts_with("column-rule-") => c.gap_rules = true,
            "unicode-bidi" => {
                // Not inherited: what an inline box opens for the bidi algorithm from its start edge to its end edge,
                // in its direction (document ABI 41, text_flags bits 4 to 6, sent by finish on an inline box). Blink's
                // keywords and its -webkit- aliases (core/css/css_properties.json5 and
                // core/css/parser/css_parser_fast_paths.cc @158.0.8127.100).
                if wide {
                    c.unicode_bidi = if inherit { parent.unicode_bidi } else { UiTextFlags::None };
                } else if let Some(bidi) = unicode_bidi(value) {
                    c.unicode_bidi = bidi;
                } else {
                    self.invalid(property, value);
                }
            }
            "text-overflow" => {
                // Not inherited: clip, or ellipsis (Chromium takes one value, neither a string nor two; the C# host's
                // 6453d461).
                if wide {
                    c.text_overflow_ellipsis = inherit && parent.text_overflow_ellipsis;
                } else if value == "ellipsis" || value == "clip" {
                    c.text_overflow_ellipsis = value == "ellipsis";
                } else {
                    self.invalid(property, value);
                }
            }
            "mix-blend-mode" => {
                // Compositing and Blending 1 §3.2: the element, one picture, blended with what is under it (not
                // inherited); plus-darker is reported (the C# host's 75fb4adb).
                if wide {
                    c.mix_blend = if inherit { parent.mix_blend } else { 0 };
                    return;
                }
                let blend = match value {
                    "normal" => Some(0),
                    "multiply" => Some(1),
                    "screen" => Some(2),
                    "overlay" => Some(3),
                    "darken" => Some(4),
                    "lighten" => Some(5),
                    "color-dodge" => Some(6),
                    "color-burn" => Some(7),
                    "hard-light" => Some(8),
                    "soft-light" => Some(9),
                    "difference" => Some(10),
                    "exclusion" => Some(11),
                    "hue" => Some(12),
                    "saturation" => Some(13),
                    "color" => Some(14),
                    "luminosity" => Some(15),
                    // (Added to what is under it, at most white.)
                    "plus-lighter" => Some(16),
                    _ => None,
                };
                match blend {
                    Some(mode) => c.mix_blend = mode,
                    None if value == "plus-darker" => {
                        not_drawn.insert(property.to_string());
                    }
                    None => self.invalid(property, value),
                }
            }
            "backdrop-filter" => {
                // Filter Effects 2 §3: what is drawn under the element, within its border box, through the same
                // functions as filter (its opacity() the filtered picture's alpha); not inherited (the C# host's
                // db85b9ba).
                if wide || value == "none" {
                    c.backdrop_filter = if inherit { parent.backdrop_filter.clone() } else { None };
                    return;
                }
                let units = c.clone();
                let mut length = |token: &str| -> Option<f64> {
                    let px = self.units(token, &units);
                    if matches!(px.as_str(), "0" | "+0" | "-0") {
                        return Some(0.0);
                    }
                    crate::number::parse_double(px.strip_suffix("px")?)
                };
                let parsed = crate::filter::Filter::parse_with(value, &mut length, &mut |token| try_color(token));
                let Some(backdrop) = parsed else {
                    self.invalid(property, value);
                    return;
                };
                if let Some(missing) = &backdrop.not_drawn {
                    not_drawn.insert(format!("backdrop-{missing}"));
                }
                c.backdrop_filter = Some(std::rc::Rc::new(backdrop));
            }
            "filter" => {
                // Its functions drawn in order on its layer (colour matrices, blur(), drop-shadow()), its opacity() its
                // alpha; url() reported. Lengths in this element's units (em, rem, calc()).
                if wide || value == "none" {
                    c.filter = if inherit { parent.filter.clone() } else { None };
                    return;
                }
                let units = c.clone();
                let mut length = |token: &str| -> Option<f64> {
                    let px = self.units(token, &units);
                    if matches!(px.as_str(), "0" | "+0" | "-0") {
                        return Some(0.0);
                    }
                    crate::number::parse_double(px.strip_suffix("px")?)
                };
                let parsed = crate::filter::Filter::parse_with(value, &mut length, &mut |token| try_color(token));
                let Some(filter) = parsed else {
                    self.invalid(property, value);
                    return;
                };
                if let Some(missing) = &filter.not_drawn {
                    not_drawn.insert(missing.clone());
                }
                c.filter = Some(std::rc::Rc::new(filter));
            }
            _ => {
                // Shadows, filters, blending, clipping, masks, border images: drawn by a browser, not by the host yet.
                if !wide && value != "none" && value != "normal" {
                    not_drawn.insert(property.to_string());
                }
            }
        }
    }

    pub(super) fn invalid(&mut self, property: &str, value: &str) {
        self.warnings.insert(format!("{INVALID_PREFIX}{property}: {value}"));
    }

    /// A multi-column property (document ABI 44, CSS Multi-column Layout 1 and Fragmentation 3), none of them inherited;
    /// false for a value the browser drops. As Blink parses them (core/css/properties/css_parsing_utils.cc
    /// @158.0.8127.100: `ConsumeColumnCount`, a positive integer kept in 16 bits; `ConsumeColumnLength`, a length not
    /// below 0 and no percentage; `ConsumeColumnWidthOrCount` for `columns`). A width past 1e9 px is 1e9 (the core's
    /// bound: one column all the same). The C# `ApplyMulticol`. CSS Multi-column 2 (document ABI 50, as Chromium 152
    /// parses them, WPT css-multicol `parsing/columns-computed`): `column-height` a length as `column-width` is,
    /// `column-wrap` (auto, nowrap, wrap), and `columns` ending in `/ <column-height>`, which it sets too.
    fn apply_multicol(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str) -> bool {
        use crate::ui::{column_rule, multicol_flags as f, UiMulticol};
        let wide = WIDE_KEYWORDS.contains(&value);
        let inherit = value == "inherit";
        // The bit a property sets, and whether its value sets it (None: not a value of the property).
        let flag = |bit: u32, on: Option<bool>, c: &mut Computed| -> bool {
            let Some(on) = (if wide { Some(if inherit { parent.multicol_flags & bit != 0 } else { false }) } else { on }) else { return false };
            c.multicol_flags = if on { c.multicol_flags | bit } else { c.multicol_flags & !bit };
            true
        };
        match property {
            "column-fill" => flag(f::FILL_AUTO, match value { "auto" => Some(true), "balance" | "balance-all" => Some(false), _ => None }, c),
            "column-span" => flag(f::SPAN_ALL, match value { "all" => Some(true), "none" => Some(false), _ => None }, c),
            "break-inside" => flag(
                f::AVOID_BREAK_INSIDE,
                match value {
                    "avoid" | "avoid-column" => Some(true),
                    "auto" | "avoid-page" | "avoid-region" => Some(false),
                    _ => None,
                },
                c,
            ),
            "page-break-inside" => flag(f::AVOID_BREAK_INSIDE, match value { "avoid" => Some(true), "auto" => Some(false), _ => None }, c),
            "box-decoration-break" => flag(f::DECORATION_CLONE, match value { "clone" => Some(true), "slice" => Some(false), _ => None }, c),
            // A forced break (column, page, always) or one to avoid in columns (avoid, avoid-column: Blink's
            // `IsAvoidBreakValue` in a multi-column container; avoid-page avoids none there).
            "break-before" | "break-after" | "page-break-before" | "page-break-after" => {
                let (forced, avoid) =
                    if property.ends_with("before") { (f::BREAK_BEFORE, f::AVOID_BREAK_BEFORE) } else { (f::BREAK_AFTER, f::AVOID_BREAK_AFTER) };
                let bits = if wide {
                    Some(if inherit { parent.multicol_flags & (forced | avoid) } else { 0 })
                } else if property.starts_with("page-") {
                    match value {
                        "always" => Some(forced),
                        "avoid" => Some(avoid),
                        "auto" | "left" | "right" => Some(0),
                        _ => None,
                    }
                } else {
                    match value {
                        "column" | "page" | "always" => Some(forced),
                        "avoid" | "avoid-column" => Some(avoid),
                        "auto" | "avoid-page" | "left" | "right" | "recto" | "verso" | "region" | "avoid-region" => Some(0),
                        _ => None,
                    }
                };
                bits.map(|bits| c.multicol_flags = (c.multicol_flags & !(forced | avoid)) | bits).is_some()
            }
            "column-wrap" => {
                let bits = match value {
                    _ if wide => Some(if inherit { parent.multicol_flags & f::WRAP } else { 0 }),
                    "auto" => Some(0),
                    "nowrap" => Some(f::WRAP_NOWRAP),
                    "wrap" => Some(f::WRAP_WRAP),
                    _ => None,
                };
                bits.map(|bits| c.multicol_flags = (c.multicol_flags & !f::WRAP) | bits).is_some()
            }
            "column-count" | "column-width" | "column-height" | "columns" if wide => {
                if property == "column-count" || property == "columns" {
                    c.column_count = if inherit { parent.column_count } else { 0 };
                }
                if property == "column-width" || property == "columns" {
                    c.column_width = if inherit { parent.column_width } else { 0.0 };
                }
                if property == "column-height" || property == "columns" {
                    c.column_height = if inherit { parent.column_height } else { 0.0 };
                }
                true
            }
            "column-count" => match self.column_count(value) {
                Some(n) => {
                    c.column_count = n;
                    true
                }
                None => false,
            },
            "column-width" => match self.column_length(value, c) {
                Some(w) => {
                    c.column_width = w;
                    true
                }
                None => false,
            },
            "column-height" => match self.column_height(value, c) {
                Some(h) => {
                    c.column_height = h;
                    true
                }
                None => false,
            },
            "columns" => {
                // `[ <'column-width'> || <'column-count'> ] [ / <'column-height'> ]?`.
                let halves = split_top_level(value, '/');
                let height = match halves.as_slice() {
                    [_] => 0.0,
                    [_, after] => match tokens(after).as_slice() {
                        [one] => match self.column_height(one, c) {
                            Some(height) => height,
                            None => return false,
                        },
                        _ => return false,
                    },
                    _ => return false,
                };
                let parts = tokens(&halves[0]);
                if parts.is_empty() || parts.len() > 2 {
                    return false;
                }
                let (mut count, mut width) = (None, None);
                for part in &parts {
                    if part == "auto" {
                        continue;
                    }
                    if width.is_none()
                        && let Some(w) = self.column_length(part, c)
                    {
                        width = Some(w);
                    } else if count.is_none()
                        && let Some(n) = self.column_count(part)
                    {
                        count = Some(n);
                    } else {
                        return false;
                    }
                }
                (c.column_count, c.column_width, c.column_height) = (count.unwrap_or(0), width.unwrap_or(0.0), height);
                true
            }
            "column-rule-width" => {
                if wide {
                    c.column_rule_width = if inherit { parent.column_rule_width } else { 3.0 };
                    return true;
                }
                match border_width(&self.units(value, c)).or_else(|| border_width(value)) {
                    Some(w) => {
                        c.column_rule_width = w.min(UiMulticol::MAX_WIDTH);
                        true
                    }
                    None => false,
                }
            }
            "column-rule-style" => {
                if wide {
                    c.column_rule_style = if inherit { parent.column_rule_style } else { column_rule::NONE };
                    return true;
                }
                column_rule::of(value).map(|s| c.column_rule_style = s).is_some()
            }
            "column-rule-color" => {
                if wide {
                    c.column_rule_color = if inherit { parent.column_rule_color } else { None };
                    return true;
                }
                try_color(value).map(|color| c.column_rule_color = color).is_some()
            }
            _ => {
                // column-rule: a width, a style and a colour in any order; the ones left out are reset (medium, none,
                // currentcolor).
                if wide {
                    (c.column_rule_width, c.column_rule_style, c.column_rule_color) = if inherit {
                        (parent.column_rule_width, parent.column_rule_style, parent.column_rule_color)
                    } else {
                        (3.0, column_rule::NONE, None)
                    };
                    return true;
                }
                let (mut width, mut style, mut color) = (None, None, None);
                for part in tokens(value) {
                    if style.is_none()
                        && let Some(s) = column_rule::of(&part)
                    {
                        style = Some(s);
                    } else if width.is_none()
                        && let Some(w) = border_width(&self.units(&part, c)).or_else(|| border_width(&part))
                    {
                        width = Some(w.min(UiMulticol::MAX_WIDTH));
                    } else if color.is_none()
                        && let Some(k) = try_color(&part)
                    {
                        color = Some(k);
                    } else {
                        return false;
                    }
                }
                (c.column_rule_width, c.column_rule_style, c.column_rule_color) =
                    (width.unwrap_or(3.0), style.unwrap_or(column_rule::NONE), color.unwrap_or(None));
                true
            }
        }
    }

    /// `column-count`: auto (0), or a positive integer, at most 65535 (Blink's `SetColumnCount` clamps to 16 bits).
    fn column_count(&self, value: &str) -> Option<u32> {
        if value == "auto" {
            return Some(0);
        }
        let digits = value.strip_prefix('+').unwrap_or(value);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = parse_double(digits)?;
        (n >= 1.0).then(|| n.min(crate::ui::UiMulticol::MAX_COUNT as f64) as u32)
    }

    /// `column-width`: auto (0), or a length not below 0 (no percentage), in px, at most 1e9.
    fn column_height(&mut self, value: &str, c: &Computed) -> Option<f64> {
        // (0 is `auto` in the record: a height of 0, which is none, as the least the core reads as one.)
        let height = self.column_length(value, c)?;
        Some(if value == "auto" { 0.0 } else { height.max(crate::ui::UiMulticol::LEAST_HEIGHT) })
    }

    fn column_length(&mut self, value: &str, c: &Computed) -> Option<f64> {
        if value == "auto" {
            return Some(0.0);
        }
        if value.ends_with('%') {
            return None;
        }
        px(&self.units(value, c)).filter(|&w| w >= 0.0).map(|w| w.min(crate::ui::UiMulticol::MAX_WIDTH))
    }

    /// A background's size or position in pixels (em, rem, viewport units, calc() of one kind).
    pub(crate) fn units(&mut self, value: &str, c: &Computed) -> String {
        let rem = self.root_font_size;
        let resolved = self.resolve_units(value, c.font_size, rem, c);
        resolve_math(&resolved)
    }

    /// A shape's lengths in pixels of the element's zoom, its percentages left for the box they are of (a path()'s data is
    /// no length, and stays).
    fn shape_units(&mut self, value: &str, c: &Computed) -> String {
        let zoomed = (c.zoom != 1.0).then(|| crate::values::scale_px(value, c.zoom as f64));
        crate::clip_path::resolve_shape_units(zoomed.as_deref().unwrap_or(value), &mut |token| self.units(token, c))
    }

    /// Each layer's value of a list (comma-separated), its units resolved.
    fn units_of(&mut self, value: &str, c: &Computed) -> Vec<String> {
        split_top_level(value, ',').iter().map(|v| self.units(v, c)).collect()
    }

    /// A radius: pixels, or a percentage of the box's size.
    /// A radius past 1e9 px is 1e9 (the core's bound, LF_UI_MAX_COORDINATE, past which it refuses the whole batch): one
    /// larger than any box, drawn the same once the corners are scaled down to fit (CSS Backgrounds 3 §5.5). Tailwind 4's
    /// `rounded-full`, `calc(infinity * 1px)`, is minified to `2147483647px`: Claude desktop's window page was refused
    /// whole (status 4, INVALID_STYLE) once its style sheet was read.
    fn radius(&mut self, token: &str, c: &Computed) -> Option<Radius> {
        const MAX_COORDINATE: f64 = 1e9;
        let plain = |points: f64, percent: f64| Radius { points, percent, math: None };
        if let Some(p) = token.strip_suffix('%') {
            return parse_double(p).filter(|&p| p >= 0.0).map(|p| plain(0.0, p));
        }
        let p = self.units(token, c);
        if token == "0" {
            return Some(plain(0.0, 0.0));
        }
        if let Some(r) = px(&p) {
            return (r >= 0.0).then(|| plain(r.min(MAX_COORDINATE), 0.0));
        }
        // A sum of both (`calc(10px + 5%)`), one below zero in its box a square corner (`Node::radii_xy`).
        let within = |v: f64| v.clamp(-MAX_COORDINATE, MAX_COORDINATE);
        if let Some(l) = super::transform::compiled_length(&p).filter(|_| p.contains('(')) {
            return Some(plain(within(l.points), within(l.fraction * 100.0)));
        }
        // The least or the most of a percentage and a length (`max(0px, min(8px, calc((100vw - 4px - 100%) * 9999)))`: round,
        // but for a card as wide as the window): kept as it is for the box laid out (`radius_of`), and in pixels of the
        // width it is likely to have, for what asks before.
        let of = p.contains('(').then(|| self.likely_width(c))?;
        radius_of(&p, of).map(|points| Radius { points, percent: 0.0, math: Some(p.as_str().into()) })
    }

    /// A position or a translation's calculations that are the least or the most of a percentage and a length, in pixels of
    /// the box it is likely to have: what draws them takes a length and a share of the box, no more.
    pub(super) fn bounded_to_pixels<'a>(&self, value: &'a str, c: &Computed) -> std::borrow::Cow<'a, str> {
        let bounded = |word: &str| word.contains('%') && ["min(", "max(", "clamp("].iter().any(|f| word.contains(f));
        if !bounded(value) {
            return value.into();
        }
        let height = Some(c.style.height).filter(|h| h.unit == crate::ui::UiLengthUnit::Points).map_or(0.0, |h| h.value);
        let sizes = [self.likely_width(c), height];
        let one = |(i, word): (usize, &str)| {
            let points = if bounded(word) { px(&resolve_math(&percents_of(word, sizes[i.min(1)]))) } else { None };
            points.map_or_else(|| word.to_string(), |points| format!("{}px", crate::values::format(points)))
        };
        super::resolved::words(value).into_iter().enumerate().map(one).collect::<Vec<_>>().join(" ").into()
    }

    /// The width in pixels a box is likely to have before any layout: its own, or the least its ancestors' widths and their
    /// limits leave it, up to the window's.
    fn likely_width(&self, c: &Computed) -> f64 {
        let points = |l: &crate::ui::UiLength| (l.unit == crate::ui::UiLengthUnit::Points).then_some(l.value);
        let mut least = points(&c.style.max_width).unwrap_or(f64::INFINITY);
        if let Some(own) = points(&c.style.width) {
            return own.min(least);
        }
        let mut at = self.current_element.and_then(|e| if self.of_pseudo { Some(e) } else { self.dom[e].parent });
        while let Some(e) = at {
            if let Some(around) = self.computed.get(&e) {
                least = least.min(points(&around.style.max_width).unwrap_or(f64::INFINITY));
                if let Some(width) = points(&around.style.width) {
                    return least.min(width);
                }
            }
            at = self.dom[e].parent;
        }
        least.min(self.viewport_width)
    }

    /// The colour part of a border shorthand (left out: currentcolor).
    pub(crate) fn border_shorthand_paint(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, _not_drawn: &mut HashSet<String>) {
        let mut color = None;
        if value == "inherit" {
            color = side(parent, if property.len() > 6 { property.as_bytes()[7] } else { b't' });
        } else {
            for token in tokens(value) {
                if let Some(read) = try_color(&token) {
                    color = read;
                }
            }
        }
        c.gives_wide(parent, property, value);
        // The shorthand resets the border's picture too (CSS Backgrounds 3 §3.4).
        if property == "border" {
            c.border_image = None;
        }
        if property == "border" || property == "border-left" {
            c.border_color_left = color;
        }
        if property == "border" || property == "border-top" {
            c.border_color_top = color;
        }
        if property == "border" || property == "border-right" {
            c.border_color_right = color;
        }
        if property == "border" || property == "border-bottom" {
            c.border_color_bottom = color;
        }
    }

    /// The paint the core's style carries, once every declaration is in.
    pub(crate) fn finish_paint(&mut self, s: &mut UiStyle, c: &Computed, _not_drawn: &mut HashSet<String>, image_drawn: bool) {
        let alpha = if c.visible { c.group_opacity() } else { 0.0 };
        let mut background = c.background.unwrap_or(c.color);
        if c.background_image && !image_drawn && background & 0xFF == 0 {
            background = 0x5A5A5AFF;
        }
        s.rgba = if image_drawn && background & 0xFF == 0 && alpha > 0.0 { FILL_MARKER } else { fade(background, alpha) };
        s.border_rgba = fade(border_drawn(c).0.unwrap_or(c.color), alpha);
        s.radii = c.radii;
        s.radii_y = radii_y_of(c);
    }

    /// The border styles of a border shorthand or of `border-style` and its sides.
    pub(crate) fn border_styles(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str) {
        let styles: [String; 4] = if value == "inherit" {
            [parent.border_style_top.to_string(), parent.border_style_right.to_string(), parent.border_style_bottom.to_string(), parent.border_style_left.to_string()]
        } else if WIDE_KEYWORDS.contains(&value) {
            ["none".into(), "none".into(), "none".into(), "none".into()]
        } else {
            let named: Vec<String> = tokens(value).into_iter().filter(|t| BORDER_STYLE_WORDS.contains(&t.as_str())).collect();
            if property == "border-style" {
                if named.is_empty() || named.len() > 4 {
                    return;
                }
                let n = |i: usize| named[i].clone();
                let fourth = if named.len() > 3 {
                    n(3)
                } else if named.len() > 1 {
                    n(1)
                } else {
                    n(0)
                };
                [n(0), if named.len() > 1 { n(1) } else { n(0) }, if named.len() > 2 { n(2) } else { n(0) }, fourth]
            } else {
                if property.ends_with("-style") && named.is_empty() {
                    return;
                }
                let one = named.first().cloned().unwrap_or_else(|| "none".into());
                [one.clone(), one.clone(), one.clone(), one]
            }
        };
        let all = property == "border" || property == "border-style";
        let [top, right, bottom, left] = styles;
        if all || property.starts_with("border-top") {
            c.border_style_top = top.into();
        }
        if all || property.starts_with("border-right") {
            c.border_style_right = right.into();
        }
        if all || property.starts_with("border-bottom") {
            c.border_style_bottom = bottom.into();
        }
        if all || property.starts_with("border-left") {
            c.border_style_left = left.into();
        }
    }

    /// A border the core's one colour cannot draw, side by side; None when it is one solid colour. With rounded corners
    /// too: the host rasterizes the ring then, its sides cut on the corners (the C# compiler's SidesOf).
    pub(crate) fn sides_of(&mut self, c: &Computed, s: &UiStyle, _not_drawn: &mut HashSet<String>) -> Option<BorderSides> {
        let alpha = if c.visible { c.group_opacity() } else { 0.0 };
        let colour = |own: Option<u32>, style: &str| {
            fade(own.unwrap_or(if matches!(style, "inset" | "outset" | "groove" | "ridge") { 0xEEEEEEFF } else { c.color }), alpha)
        };
        let sides = [
            (c.styled_top && s.border.top > 0.0, c.border_style_top.as_str(), colour(c.border_color_top, &c.border_style_top)),
            (c.styled_right && s.border.right > 0.0, c.border_style_right.as_str(), colour(c.border_color_right, &c.border_style_right)),
            (c.styled_bottom && s.border.bottom > 0.0, c.border_style_bottom.as_str(), colour(c.border_color_bottom, &c.border_style_bottom)),
            (c.styled_left && s.border.left > 0.0, c.border_style_left.as_str(), colour(c.border_color_left, &c.border_style_left)),
        ];
        let shown: Vec<&(bool, &str, u32)> = sides.iter().filter(|x| x.0).collect();
        if shown.is_empty() || shown.iter().all(|x| x.1 == "solid" && x.2 == shown[0].2) {
            return None;
        }
        Some(BorderSides {
            top: side_of(sides[0].1, 't', sides[0].2),
            right: side_of(sides[1].1, 'r', sides[1].2),
            bottom: side_of(sides[2].1, 'b', sides[2].2),
            left: side_of(sides[3].1, 'l', sides[3].2),
        })
    }

    /// Some(None) for currentcolor; None when it is no colour.
    pub(crate) fn try_color(&self, value: &str) -> Option<Option<u32>> {
        try_color(value)
    }
}

/// A `unicode-bidi` keyword as the core's `text_flags` bits 4 to 6 (`LF_UI_TEXT_FLAGS_UNICODE_BIDI_*`); None for no
/// keyword of it. The C# `UnicodeBidiOf`.
pub fn unicode_bidi(value: &str) -> Option<UiTextFlags> {
    Some(match value {
        "normal" => UiTextFlags::None,
        "embed" => UiTextFlags::UnicodeBidiEmbed,
        "isolate" | "-webkit-isolate" => UiTextFlags::UnicodeBidiIsolate,
        "bidi-override" => UiTextFlags::UnicodeBidiBidiOverride,
        "isolate-override" | "-webkit-isolate-override" => UiTextFlags::UnicodeBidiIsolateOverride,
        "plaintext" | "-webkit-plaintext" => UiTextFlags::UnicodeBidiPlaintext,
        _ => return None,
    })
}

/// A corner's radius one way: pixels and a percentage of its box, or a calculation of both (`radius_of`).
#[derive(Clone, Default)]
struct Radius {
    points: f64,
    percent: f64,
    math: Option<std::rc::Rc<str>>,
}

/// A radius that is the least or the most of a percentage and a length, in a box of this size.
pub fn radius_of(math: &str, size: f64) -> Option<f64> {
    px(&resolve_math(&percents_of(math, size))).map(|r| r.clamp(0.0, 1e9))
}

/// A corner's place among the four, from the top left, clockwise.
fn corner_at(property: &str) -> usize {
    ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"].iter().position(|corner| *corner == property).unwrap_or(0)
}

fn set_corner_math(c: &mut Computed, property: &str, (x, y): (Option<std::rc::Rc<str>>, Option<std::rc::Rc<str>>)) {
    if c.radii_math.is_none() && x.is_none() && y.is_none() {
        return;
    }
    let mut math = c.radii_math.as_deref().cloned().unwrap_or_default();
    let at = corner_at(property);
    (math[at], math[at + 4]) = (x, y);
    c.radii_math = math.iter().any(Option::is_some).then(|| std::rc::Rc::new(math));
}

/// One corner's radii (document ABI 45): its horizontal and its vertical one, each px and a percentage; a corner zero on
/// either axis is square, zero on both.
fn set_corner(c: &mut Computed, property: &str, x: &Radius, y: &Radius) {
    set_corner_math(c, property, (x.math.clone(), y.math.clone()));
    let (apart, x, y) = (x.math.is_some() || y.math.is_some(), (x.points, x.percent), (y.points, y.percent));
    let square = !apart && (x == (0.0, 0.0) || y == (0.0, 0.0));
    let (x, y) = if square { ((0.0, 0.0), (0.0, 0.0)) } else { (x, y) };
    (c.radii, c.radii_percent) = (with_corner(c.radii, property, x.0), with_corner(c.radii_percent, property, x.1));
    (c.radii_y, c.radii_y_percent) = (with_corner(c.radii_y, property, y.0), with_corner(c.radii_y_percent, property, y.1));
}

/// The style's `radii_y` (document ABI 45): each corner's vertical radius in px, 0 for a circular corner (the same on
/// both axes: the core takes the horizontal one) and for a square one. Its percentages travel apart (RADII_Y_PERCENT).
pub(crate) fn radii_y_of(c: &Computed) -> UiCorners {
    let one = |x: f64, xp: f64, y: f64, yp: f64| if (x, xp) == (y, yp) { 0.0 } else { y };
    let (x, xp, y, yp) = (c.radii, c.radii_percent, c.radii_y, c.radii_y_percent);
    UiCorners::new(
        one(x.top_left, xp.top_left, y.top_left, yp.top_left),
        one(x.top_right, xp.top_right, y.top_right, yp.top_right),
        one(x.bottom_right, xp.bottom_right, y.bottom_right, yp.bottom_right),
        one(x.bottom_left, xp.bottom_left, y.bottom_left, yp.bottom_left),
    )
}

/// The properties `will-change` names that make a stacking context (Blink 158's
/// `HasPropertyThatCreatesStackingContext`, computed_style.cc, its longhands; shorthands and aliases by what they set).
const WILL_CHANGE_CONTEXTS: &[&str] = &[
    "opacity", "transform", "-webkit-transform", "transform-style", "-webkit-transform-style", "perspective",
    "-webkit-perspective", "translate", "rotate", "scale", "offset", "offset-path", "offset-position", "mask", "mask-image",
    "-webkit-mask", "-webkit-mask-image", "-webkit-mask-box-image", "-webkit-mask-box-image-source", "clip-path",
    "-webkit-clip-path", "-webkit-box-reflect", "filter", "-webkit-filter", "backdrop-filter",
    "position", "mix-blend-mode", "isolation", "contain", "view-transition-name",
];

/// The properties whose value may have a box's 3D contents flattened, `will-change` naming them as well (CSS Transforms 2
/// §4.1).
const GROUPING: &[&str] = &["opacity", "filter", "backdrop-filter", "clip-path", "mask", "mask-image", "mask-box-image", "mix-blend-mode", "isolation", "view-transition-name"];

/// A CSS identifier (lower case): what `will-change` and `view-transition-name` take.
fn is_ident(s: &str) -> bool {
    let b = s.as_bytes();
    let start = match b.first() {
        Some(b'-') => b.get(1).is_some_and(|&n| !n.is_ascii_digit()),
        Some(&f) => !f.is_ascii_digit(),
        None => false,
    };
    start && s.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii())
}

/// The context reasons a declaration of `isolation`, `transform-style`, `view-transition-name` or `will-change`
/// (lower case, not a wide keyword) gives; None when it is invalid.
fn stacking_reason(property: &str, value: &str) -> Option<u32> {
    use crate::computed::context;
    match property {
        "isolation" => match value {
            "auto" => Some(0),
            "isolate" => Some(context::ISOLATION),
            _ => None,
        },
        "transform-style" => match value {
            "flat" => Some(0),
            "preserve-3d" => Some(context::PRESERVE_3D),
            _ => None,
        },
        "view-transition-name" => match value {
            "none" => Some(0),
            _ if is_ident(value) => Some(context::VIEW_TRANSITION),
            _ => None,
        },
        _ => {
            if value == "auto" {
                return Some(0);
            }
            let mut set = 0;
            for name in value.split(',').map(str::trim) {
                if !is_ident(name) || matches!(name, "will-change" | "none" | "all" | "auto") {
                    return None;
                }
                if WILL_CHANGE_CONTEXTS.contains(&name) {
                    set |= context::WILL_CHANGE;
                } else if name == "z-index" {
                    set |= context::WILL_CHANGE_Z_INDEX;
                }
                if matches!(name, "opacity" | "filter" | "-webkit-filter" | "backdrop-filter") {
                    set |= context::WILL_CHANGE_PAINT;
                }
                set |= match name.strip_prefix("-webkit-").unwrap_or(name) {
                    "transform" | "translate" | "rotate" | "scale" | "perspective" | "transform-style" | "offset-path" => {
                        context::WILL_CHANGE_TRANSFORM
                    }
                    "filter" | "backdrop-filter" => context::WILL_CHANGE_FILTER,
                    "contain" => context::WILL_CHANGE_CONTAIN,
                    "position" => context::WILL_CHANGE_POSITION,
                    _ => 0,
                };
                // (Edge 159 does not for `translate` and `offset-path`.)
                if matches!(name.strip_prefix("-webkit-").unwrap_or(name), "transform" | "rotate" | "scale" | "perspective" | "transform-style") {
                    set |= context::WILL_CHANGE_SETTLES;
                }
                if GROUPING.contains(&name.strip_prefix("-webkit-").unwrap_or(name)) {
                    set |= context::WILL_CHANGE_GROUP;
                }
            }
            Some(set)
        }
    }
}

/// `z-index` other than auto, as Blink reads it (longhands_custom.cc's ZIndex::ParseSingleValue:
/// css_parsing_utils::ConsumeInteger, which takes a math function of the number type as well as an integer literal): a
/// sign and digits, or a `calc()`, `min()`, `max()` or `clamp()` that is a number (`calc(1 * -1)`, what Tailwind
/// writes for `-z-[1]`), rounded to the nearest integer and held in an int as its computed value is
/// (CSSMathFunctionValue::ComputeInteger; CSS Values 4: a math function where only an integer is taken rounds to the
/// nearest one). A math function with a length or a percentage in it is no integer. Before, only the literal was read:
/// `calc(1 * -1)` left z-index auto, and a box meant to go under its context's content was painted over it.
pub(super) fn z_index(value: &str) -> Option<i32> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        // Past an int's range: clamped to it, as Blink holds it (an overlay's `z-index: 99999999999` is the topmost, not
        // auto).
        return Some(value.parse::<i32>().unwrap_or(if value.starts_with('-') { i32::MIN } else { i32::MAX }));
    }
    if !crate::values::MATH_FUNCTIONS.iter().any(|f| value.starts_with(f)) {
        return None;
    }
    // (resolve_math writes a number without a unit, pixels with px and a percentage with %; only the first is one.)
    let n = crate::number::parse_double(&resolve_math(value)).filter(|n| n.is_finite())?;
    Some((n + 0.5).floor().clamp(i32::MIN as f64, i32::MAX as f64) as i32)
}

/// A CSS integer from 1 (`+` allowed, no fraction or exponent), clamped to 65 535.
fn positive_integer(value: &str) -> Option<u16> {
    let digits = value.strip_prefix('+').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    let n: u32 = if trimmed.len() > 5 { 65_535 } else { trimmed.parse::<u32>().unwrap_or(0).min(65_535) };
    (n >= 1).then_some(n as u16)
}

/// The bits of a `text-box-trim` (`trims`), a `text-box-edge` (`edges`) or a `text-box` (both), as Chromium 152 takes them:
/// an edge is `auto`, `text`, or one over the text (`text`, `cap`, `ex`) then one under it (`text`, `alphabetic`).
pub(crate) fn text_box_of(value: &str, trims: bool, edges: bool) -> Option<u8> {
    use crate::computed::text_box::{ALPHABETIC, CAP, EX, TRIM, TRIM_END, TRIM_START};
    let mut words: Vec<&str> = value.split_whitespace().collect();
    if trims && edges && words == ["normal"] {
        return Some(0);
    }
    let trim_of = |word: &str| match word {
        "none" => Some(0),
        "trim-start" => Some(TRIM_START),
        "trim-end" => Some(TRIM_END),
        "trim-both" => Some(TRIM),
        _ => None,
    };
    // The trim is before the edges or after them.
    let mut trim = None;
    if trims {
        if let Some(bits) = trim_of(words.first()?) {
            (trim, words) = (Some(bits), words.split_off(1));
        } else if let Some(bits) = trim_of(words.last()?) {
            trim = Some(bits);
            words.pop();
        }
    }
    let edge = match words[..] {
        [] if trim.is_some() => 0,
        _ if !edges => return None,
        ["auto" | "text"] => 0,
        [over, under] => {
            let over = match over {
                "text" => 0,
                "cap" => CAP,
                "ex" => EX,
                _ => return None,
            };
            match under {
                "text" => over,
                "alphabetic" => over | ALPHABETIC,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(trim.unwrap_or(if trims { TRIM } else { 0 }) | edge)
}

/// `initial-letter` other than normal (Blink 158: css_parsing_utils.cc ConsumeInitialLetter, style_initial_letter.cc):
/// a size (a number from 1) and a sink, `drop` or omitted the lines it is on (Chromium 152: 2.5 sinks 3), `raise` 1, or an
/// integer from 1, in either order with the keyword. The size in 64ths of a line (from 64, at most 65 535), the sink at most 255.
fn initial_letter(value: &str) -> Option<(u16, u8)> {
    let number = |t: &str| -> Option<f64> {
        let end = crate::validity::scan_number(t.as_bytes(), 0, true)?;
        (end == t.len()).then(|| parse_double(t)).flatten().filter(|n| n.is_finite() && *n >= 1.0)
    };
    let words: Vec<&str> = value.split_whitespace().collect();
    let (size, sink) = match words[..] {
        [size] => (number(size)?, None),
        [keyword @ ("drop" | "raise"), size] | [size, keyword @ ("drop" | "raise")] => (number(size)?, Some(keyword)),
        [size, sink] => (number(size)?, Some(sink)),
        _ => return None,
    };
    let sink = match sink {
        None | Some("drop") => size.ceil().min(255.0) as u8,
        Some("raise") => 1,
        Some(integer) => positive_integer(integer)?.min(255) as u8,
    };
    Some(((size * 64.0).round().min(65_535.0) as u16, sink))
}

/// An orphans or widows value (lower case): an integer from 1, clamped to 65 535; 2, the initial value, as 0.
fn break_lines(value: &str) -> Option<u16> {
    let digits = value.strip_prefix('+').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    let n: u32 = if trimmed.len() > 5 { 65_535 } else { trimmed.parse::<u32>().unwrap_or(0).min(65_535) };
    match n {
        0 => None,
        2 => Some(0),
        n => Some(n as u16),
    }
}

fn with_corner(mut k: UiCorners, property: &str, value: f64) -> UiCorners {
    match property {
        "border-top-left-radius" => k.top_left = value,
        "border-top-right-radius" => k.top_right = value,
        "border-bottom-right-radius" => k.bottom_right = value,
        _ => k.bottom_left = value,
    }
    k
}

fn corner(radii: &UiCorners, property: &str) -> f64 {
    match property {
        "border-top-left-radius" => radii.top_left,
        "border-top-right-radius" => radii.top_right,
        "border-bottom-right-radius" => radii.bottom_right,
        _ => radii.bottom_left,
    }
}

fn side(c: &Computed, which: u8) -> Option<u32> {
    match which {
        b'l' => c.border_color_left,
        b't' => c.border_color_top,
        b'r' => c.border_color_right,
        _ => c.border_color_bottom,
    }
}

/// A side of a border or an outline of this style: inset, outset, groove and ridge in Chromium's shades.
pub fn side_of(style: &str, which: char, color: u32) -> BorderSide {
    let top_left = which == 't' || which == 'l';
    let light = || shade(color, true);
    let dark = || shade(color, false);
    let (line, rgba, inner) = match style {
        "inset" => (BorderLine::Solid, if top_left { dark() } else { light() }, 0),
        "outset" => (BorderLine::Solid, if top_left { light() } else { dark() }, 0),
        "groove" => (BorderLine::TwoTone, if top_left { dark() } else { light() }, if top_left { light() } else { dark() }),
        "ridge" => (BorderLine::TwoTone, if top_left { light() } else { dark() }, if top_left { dark() } else { light() }),
        _ => (line_of(style), color, color),
    };
    BorderSide { line, rgba, inner_rgba: inner, css_style: Some(style.to_string()), css_rgba: color }
}

pub fn line_of(style: &str) -> BorderLine {
    match style {
        "dashed" => BorderLine::Dashed,
        "dotted" => BorderLine::Dotted,
        "double" => BorderLine::Double,
        "groove" | "ridge" => BorderLine::TwoTone,
        _ => BorderLine::Solid,
    }
}

/// A colour with its alpha multiplied by `alpha`.
pub fn fade(rgba: u32, alpha: f64) -> u32 {
    if alpha >= 1.0 {
        return rgba;
    }
    (rgba & 0xFFFFFF00) | ((rgba & 0xFF) as f64 * alpha.clamp(0.0, 1.0)).round_ties_even() as u32
}

/// Whether a background layer has an image (a URL, a gradient).
fn image_of(layer: &str) -> bool {
    let gradient = layer.contains("gradient(");
    let has_url = layer.contains("url(");
    gradient || has_url
}

/// The regex `url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)` (ignoring case): each match's address, its escapes read.
fn url_matches(value: &str) -> Vec<String> {
    let b = value.as_bytes();
    let ws = |mut j: usize| {
        while let Some(c) = value.get(j..).and_then(|r| r.chars().next()).filter(|c| c.is_whitespace()) {
            j += c.len_utf8();
        }
        j
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= b.len() {
        if !b[i..i + 4].eq_ignore_ascii_case(b"url(") {
            i += 1;
            continue;
        }
        let start = ws(i + 4);
        let attempt = |quote: Option<u8>| -> Option<(String, usize)> {
            let mut j = start;
            match quote {
                Some(q) => {
                    if b.get(j) != Some(&q) {
                        return None;
                    }
                    j += 1;
                    let from = j;
                    // (A string, to its own quote: a backslash takes the next character with it, an SVG's `width=\"20\"`.)
                    while j < b.len() && b[j] != q {
                        j += if b[j] == b'\\' { 2 } else { 1 };
                    }
                    if j >= b.len() {
                        return None;
                    }
                    let text = value[from..j].to_string();
                    let k = ws(j + 1);
                    (b.get(k) == Some(&b')')).then(|| (text, k + 1))
                }
                None => {
                    let from = j;
                    while j < b.len() {
                        let ch = value[j..].chars().next().unwrap();
                        if ch == ')' || ch.is_whitespace() {
                            break;
                        }
                        j += ch.len_utf8();
                    }
                    let text = value[from..j].to_string();
                    let k = ws(j);
                    (b.get(k) == Some(&b')')).then(|| (text, k + 1))
                }
            }
        };
        match attempt(Some(b'"')).or_else(|| attempt(Some(b'\''))).or_else(|| attempt(None)) {
            // (Its escapes read: Google writes its icons `url("data:image/svg+xml,\\00003csvg ...")`.)
            Some((text, end)) => {
                out.push(crate::cascade::css_unescape(&text));
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

/// The address of a value's first `url()` (the top layer's), as written; None when it has none.
pub(crate) fn url(value: &str, _not_drawn: &mut HashSet<String>) -> Option<String> {
    let urls = url_matches(value);
    let address = urls.first()?.trim().to_string();
    (!address.is_empty()).then_some(address)
}

/// A layer's position by its axes, across then down, each with its edge's offset if it has one: `top` is `center top`,
/// `right 10px bottom 5px` is `right 10px` and `bottom 5px`.
fn position_axes(position: &str) -> (String, String) {
    let parts = tokens(position);
    let down = |t: &str| matches!(t, "top" | "bottom");
    let across = |t: &str| matches!(t, "left" | "right");
    if parts.len() > 2 {
        let (mut x, mut y): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let mut of_y = false;
        for (i, part) in parts.iter().enumerate() {
            // (A `center` is of the axis the other word does not name.)
            of_y = match part.as_str() {
                t if down(t) => true,
                t if across(t) => false,
                "center" => i > 0 || parts[1..].iter().any(|p| across(p)),
                _ => of_y,
            };
            if of_y { y.push(part.clone()) } else { x.push(part.clone()) }
        }
        return (x.join(" "), y.join(" "));
    }
    match (parts.first().map(String::as_str), parts.get(1).map(String::as_str)) {
        (Some(a), None) if down(a) => ("center".into(), a.into()),
        (Some(a), None) => (a.into(), "center".into()),
        (Some(a), Some(b)) if down(a) || across(b) => (b.into(), a.into()),
        (Some(a), Some(b)) => (a.into(), b.into()),
        _ => ("0%".into(), "0%".into()),
    }
}

/// A background layer's position, size and repeat (CSS's initial values for what it leaves out).
fn layer(layer: &str) -> (String, String, String) {
    let (mut position, mut size, mut repeat) = (Vec::new(), Vec::new(), Vec::new());
    let mut after_slash = false;
    for token in tokens(&space_slashes(layer)) {
        let t = token.as_str();
        if t == "/" {
            after_slash = true;
        } else if t.contains('(') && !crate::values::MATH_FUNCTIONS.iter().any(|f| t.starts_with(f))
            || try_color(t).is_some()
            || matches!(t, "none" | "scroll" | "fixed" | "local" | "border-box" | "padding-box" | "content-box" | "text" | "border-area")
        {
            continue;
        } else if matches!(t, "repeat" | "no-repeat" | "repeat-x" | "repeat-y" | "space" | "round") {
            repeat.push(token);
        } else if after_slash && size.len() < 2 {
            size.push(token);
        } else {
            position.push(token);
        }
    }
    (
        if position.is_empty() { "0% 0%".into() } else { position.join(" ") },
        if size.is_empty() { "auto".into() } else { size.join(" ") },
        if repeat.is_empty() { "repeat".into() } else { repeat.join(" ") },
    )
}

/// mask-composite's word, or -webkit-mask-composite's older one, as the standard's.
fn mask_composite(word: &str) -> Option<&'static str> {
    Some(match word {
        "add" | "source-over" => "add",
        "subtract" | "source-out" => "subtract",
        "intersect" | "source-in" => "intersect",
        "exclude" | "xor" => "exclude",
        _ => return None,
    })
}

fn space_slashes(layer: &str) -> String {
    let mut spaced = String::with_capacity(layer.len() + 4);
    let mut depth = 0;
    for ch in layer.chars() {
        depth += match ch {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if ch == '/' && depth == 0 {
            spaced.push_str(" / ");
        } else {
            spaced.push(ch);
        }
    }
    spaced
}

/// A CSS colour (lower case) as straight 0xRRGGBBAA, currentcolor black; None when it is not one.
pub fn parse_color(value: &str) -> Option<u32> {
    try_color(value).map(|c| c.unwrap_or(BLACK))
}

/// Whitespace-separated tokens, a parenthesised group kept whole.
pub fn tokens(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    // The end of the string the walk is in.
    let mut string = 0;
    for (i, ch) in value.char_indices().chain(std::iter::once((value.len(), ' '))) {
        if i < string {
            continue;
        }
        if depth == 0 && (ch == '"' || ch == '\'') {
            string = (crate::css_parser::string_end(value, i) + 1).min(value.len());
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = (depth - 1).max(0);
        }
        let space = depth == 0 && ch.is_whitespace();
        if !space && start.is_none() {
            start = Some(i);
        } else if space {
            if let Some(s) = start.take() {
                out.push(value[s..i].to_string());
            }
        }
    }
    out
}

/// `value` split at `separator` outside parentheses, each part trimmed.
pub fn split_top_level(value: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, ch) in value.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = (depth - 1).max(0);
        } else if ch == separator && depth == 0 {
            parts.push(value[start..i].trim().to_string());
            start = i + ch.len_utf8();
        }
    }
    parts.push(value[start..].trim().to_string());
    parts
}

/// inset() whose percentages leave no width or no height, or a polygon whose points are all the same (the C# host's
/// `EmptyClipPath`, 9f85adda).
fn empty_clip_path(value: &str) -> bool {
    if let Some(inner) = value.strip_prefix("inset(").and_then(|v| v.strip_suffix(')')) {
        let inner = match inner.find(" round ") {
            Some(round) => &inner[..round],
            None => inner,
        };
        let parts: Vec<&str> = inner.split(' ').filter(|p| !p.is_empty()).collect();
        let percent = |p: &str| -> Option<f64> {
            if p == "0" {
                return Some(0.0);
            }
            crate::number::parse_double(p.strip_suffix('%')?)
        };
        if parts.is_empty() || parts.len() > 4 || parts.iter().any(|p| percent(p).is_none()) {
            return false;
        }
        let v: Vec<f64> = parts.iter().map(|p| percent(p).unwrap()).collect();
        let (top, right, bottom, left) = match v.len() {
            1 => (v[0], v[0], v[0], v[0]),
            2 => (v[0], v[1], v[0], v[1]),
            3 => (v[0], v[1], v[2], v[1]),
            _ => (v[0], v[1], v[2], v[3]),
        };
        return top + bottom >= 100.0 || left + right >= 100.0;
    }
    if let Some(inner) = value.strip_prefix("polygon(").and_then(|v| v.strip_suffix(')')) {
        let points: Vec<String> = inner.split(',').map(|p| p.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")).collect();
        return !points.is_empty() && points.iter().all(|p| *p == points[0]);
    }
    false
}

/// The box an old name of `-webkit-mask` stands for.
fn first_box(word: &str) -> Option<&'static str> {
    match word {
        "border" => Some("border-box"),
        "padding" => Some("padding-box"),
        "content" => Some("content-box"),
        _ => None,
    }
}

/// A CSS colour (lower case) as straight 0xRRGGBBAA: a named or system colour, hex, and every CSS Color 4 and 5
/// function (`css_color.rs`, within its bounds); Some(None) for currentcolor.
///
/// A function is read once for its text (`known.rs`): a gradient names a page's dozen `oklch()` and `color-mix()` at each of
/// its steps, and each is asked of it by its grammar and as it is drawn.
pub fn try_color(value: &str) -> Option<Option<u32>> {
    let read = || lilyframe_css_color::try_color(&crate::values::plain_math(value), crate::css_color::LIMITS);
    if !value.contains('(') {
        return read();
    }
    thread_local! {
        static KNOWN: std::cell::RefCell<crate::known::Known<Option<Option<u32>>>> = std::cell::RefCell::default();
    }
    crate::known::known_or(&KNOWN, value, || Some(read())).flatten()
}

/// Whether a word of `text-decoration` is its lines' thickness: a length, a percentage, a calculation or the font's own.
pub(super) fn is_thickness(word: &str) -> bool {
    let math = word.split_once('(').is_some_and(|(name, _)| crate::supported::MATH_FUNCTIONS.contains(&name));
    math || word == "from-font" || word.strip_prefix(['-', '+']).unwrap_or(word).starts_with(|c: char| c.is_ascii_digit() || c == '.')
}

/// `value` with each of its percentages in pixels of `whole`.
/// The names of a list of transitions: those this engine knows in lower case, another's and a custom property's as they
/// are written.
fn named_as_written(names: Vec<String>, written: &[String]) -> Vec<String> {
    if names.len() != written.len() {
        return names;
    }
    let one = |(name, written): (String, &String)| if name.starts_with("--") || name != *written && !crate::supported::known(&name) { written.clone() } else { name };
    names.into_iter().zip(written).map(one).collect()
}

/// Which of a list of transitions (or of `transition-behavior`'s words) are `allow-discrete`; None: none is.
fn behaviors(value: &str) -> Option<Vec<bool>> {
    value.contains("allow-discrete").then(|| split_top_level(value, ',').iter().map(|one| tokens(one).iter().any(|t| t == "allow-discrete")).collect())
}

pub(super) fn percents_of(value: &str, whole: f64) -> String {
    let b = value.as_bytes();
    let (mut out, mut i) = (String::with_capacity(value.len() + 16), 0);
    while i < b.len() {
        match crate::validity::scan_number(b, i, true) {
            Some(end) if b.get(end) == Some(&b'%') => {
                let share = parse_double(&value[i..end]).unwrap_or(0.0) / 100.0 * whole;
                // (A sign that was the sum's stays one.)
                out.push_str(&format!("{}{}px", if b[i] == b'+' { "+" } else { "" }, crate::values::format(share)));
                i = end + 1;
            }
            Some(end) => {
                out.push_str(&value[i..end]);
                i = end;
            }
            None => {
                let c = value[i..].chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

/// An outline's colour: any other's, or the focus ring's of Chromium's own sheets (`button:focus { outline: 5px auto
/// -webkit-focus-ring-color }`, in many a page's reset), which is this near black in Edge 159.
fn outline_color(value: &str) -> Option<Option<u32>> {
    if value == "-webkit-focus-ring-color" { Some(Some(0x1010_10FF)) } else { try_color(value) }
}

/// The core has one border colour: the first visible side's (top, right, bottom, left); None for the text's own
/// (`currentcolor`). And whether a side has a width.
pub(super) fn border_drawn(c: &Computed) -> (Option<u32>, bool) {
    let sides = [
        (c.styled_top && c.border_top > 0.0, c.border_color_top),
        (c.styled_right && c.border_right > 0.0, c.border_color_right),
        (c.styled_bottom && c.border_bottom > 0.0, c.border_color_bottom),
        (c.styled_left && c.border_left > 0.0, c.border_color_left),
    ];
    // None wide yet: the first styled side's, which a border width an animation or a transition widens is drawn in.
    let styled = [
        (c.styled_top, c.border_color_top),
        (c.styled_right, c.border_color_right),
        (c.styled_bottom, c.border_color_bottom),
        (c.styled_left, c.border_color_left),
    ];
    // A side that shows first: the core draws no border in a transparent colour, and a triangle made of borders
    // (`border-left: 10px solid; border-top: 6px solid transparent`, Tadpole's pins) has its transparent sides
    // first. The sides' own colours travel apart (BORDER_SIDES) whenever they differ.
    let shows = |x: &&(bool, Option<u32>)| x.0 && x.1.unwrap_or(c.color) & 0xFF != 0;
    match sides.iter().find(shows).or_else(|| sides.iter().find(|x| x.0)) {
        Some(x) => (x.1, true),
        None => (styled.iter().find(|x| x.0).and_then(|x| x.1), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(try_color("#fff"), Some(Some(0xFFFFFFFF)));
        assert_eq!(try_color("#11223380"), Some(Some(0x11223380)));
        assert_eq!(try_color("rgba(0, 0, 0, .5)"), Some(Some(0x00000080)));
        assert_eq!(try_color("rgb(255 0 0 / 50%)"), Some(Some(0xFF000080)));
        assert_eq!(try_color("hsl(120, 100%, 50%)"), Some(Some(0x00FF00FF)));
        assert_eq!(try_color("currentcolor"), Some(None));
        assert_eq!(try_color("rebeccapurple"), Some(Some(0x663399FF)));
        assert_eq!(try_color("nope"), None);
        assert_eq!(tokens("1px solid rgba(0, 0, 0, .5)"), ["1px", "solid", "rgba(0, 0, 0, .5)"]);
        assert_eq!(tokens("inside \"- (\" 'a \\' b' url( x )"), ["inside", "\"- (\"", "'a \\' b'", "url( x )"]);
        assert_eq!(tokens("a \"b c"), ["a", "\"b c"]);
        assert_eq!(url_matches("url( \"a b\" ), url(c.png) URL('d')"), ["a b", "c.png", "d"]);
        assert_eq!(url_matches("url(\"data:image/svg+xml,\\00003csvg a='1'>\")"), ["data:image/svg+xml,<svg a='1'>"]);
        // (An SVG written with its own quotes escaped, as Wikipedia writes its icons: drawn as nothing, a mask showed all.)
        assert_eq!(url_matches(r#"url("data:image/svg+xml;utf8,<svg width=\"20\" a=\"(b)\"/>") url('it\'s')"#), [r#"data:image/svg+xml;utf8,<svg width="20" a="(b)"/>"#, "it's"]);
        let axes = |p: &str| {
            let (x, y) = position_axes(p);
            format!("{x} | {y}")
        };
        assert_eq!(axes("0% 0%"), "0% | 0%");
        assert_eq!(axes("top"), "center | top");
        assert_eq!(axes("10px"), "10px | center");
        assert_eq!(axes("bottom right"), "right | bottom");
        assert_eq!(axes("right 10px bottom 5px"), "right 10px | bottom 5px");
        assert_eq!(axes("center bottom 5px"), "center | bottom 5px");
        assert_eq!(fade(0xFF0000FF, 0.5), 0xFF000080);
    }
}
