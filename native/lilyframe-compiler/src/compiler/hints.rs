//! HTML's presentational attributes as the declarations Chromium maps them to (the C# `HtmlCssCompiler.Hints.cs`).

use super::Compilation;
use crate::css_parser::Declaration;
use crate::html::{Dom, ElementId};
use crate::number::{format_double, parse_double};

impl Compilation {
    pub(crate) fn hints(&mut self, element: ElementId) -> Vec<Declaration> {
        let sized_by = self.sized_by(element);
        hints(&self.dom, element, sized_by)
    }

    pub(crate) fn pixels(&self, value: Option<&str>) -> Option<i32> {
        pixels(value)
    }
}

fn add(hints: &mut Vec<Declaration>, property: &str, value: String) {
    hints.push(Declaration { property: property.to_string(), value, important: false });
}

/// The declarations of an element's attributes; an image's width and height are those of `sized_by`
/// (`Compilation::sized_by`), itself for every other element.
pub fn hints(dom: &Dom, element: ElementId, sized_by: ElementId) -> Vec<Declaration> {
    let e = &dom[element];
    let attribute = |id: ElementId, name: &str| dom[id].attr(name).map(|v| v.trim().to_string());
    // MathML's attributes (MathML Core §2.1.3).
    if super::mathml::MATH_TAGS.contains(&e.tag.as_str()) || matches!(e.tag.as_str(), "math" | "mtable" | "mtr" | "mtd") {
        return super::mathml::math_hints(dom, element);
    }
    // An outer svg's width and height attributes are its CSS width and height too.
    // (An image button's attributes are an image's: Chromium's `HTMLInputElement::CollectStyleForPresentationAttribute`.)
    let image = e.tag == "img" || e.tag == "input" && e.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("image"));
    if image || matches!(e.tag.as_str(), "video" | "embed" | "object" | "svg") {
        let mut dimensions = Vec::new();
        for name in ["width", "height"] {
            // An svg's are lengths with their units (SVG 2 §8.1: Bootstrap's icons, width="1em": read as an HTML
            // dimension, a number of pixels, they were 1 px wide); the others' are HTML dimensions.
            let size = if e.tag == "svg" { svg_dimension(attribute(element, name).as_deref()) } else { dimension(attribute(sized_by, name).as_deref()) };
            if let Some(size) = size {
                add(&mut dimensions, name, size);
            }
        }
        if image {
            match attribute(element, "align").map(|a| super::lower_invariant(&a)).as_deref() {
                Some(side @ ("left" | "right")) => add(&mut dimensions, "float", side.to_string()),
                Some("middle" | "center" | "absmiddle" | "abscenter") => add(&mut dimensions, "vertical-align", "middle".into()),
                Some(edge @ ("top" | "texttop" | "bottom" | "baseline")) => {
                    let value = match edge {
                        "texttop" => "text-top",
                        "bottom" => "baseline",
                        other => other,
                    };
                    add(&mut dimensions, "vertical-align", value.to_string());
                }
                _ => {}
            }
            for (name, sides) in [("hspace", ["margin-left", "margin-right"]), ("vspace", ["margin-top", "margin-bottom"])] {
                if let Some(size) = dimension(attribute(element, name).as_deref()) {
                    sides.into_iter().for_each(|side| add(&mut dimensions, side, size.clone()));
                }
            }
            if let Some(border) = pixels(attribute(element, "border").as_deref()).filter(|&b| b > 0) {
                add(&mut dimensions, "border-width", format!("{border}px"));
                add(&mut dimensions, "border-style", "solid".into());
            }
        }
        return dimensions;
    }
    if matches!(e.tag.as_str(), "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "font" | "hr" | "body") {
        return text_hints(dom, element);
    }
    // A br's clear attribute (Chromium html_br_element.cc, CollectStyleForPresentationAttribute): `all` is `both`,
    // another value is given to `clear` as written (a keyword CSS does not know is dropped there); an empty one is
    // nothing.
    if e.tag == "br" {
        let mut out = Vec::new();
        if let Some(clear) = attribute(element, "clear").map(|c| super::lower_invariant(&c)) {
            let value = if clear == "all" { "both" } else { clear.as_str() };
            if matches!(value, "both" | "left" | "right" | "none" | "inline-start" | "inline-end") {
                add(&mut out, "clear", value.to_string());
            }
        }
        return out;
    }
    if !matches!(e.tag.as_str(), "table" | "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "col" | "colgroup" | "iframe") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let size = |out: &mut Vec<Declaration>, attr: &str, property: &str| {
        // (A table's parts take no zero: HTML's nonzero dimension values.)
        if let Some(s) = dimension(attribute(element, attr).as_deref()).filter(|s| e.tag == "iframe" || !matches!(s.as_str(), "0px" | "0%")) {
            add(out, property, s);
        }
    };
    let colour = |out: &mut Vec<Declaration>| {
        if let Some(color) = attribute(element, "bgcolor").filter(|c| !c.is_empty()) {
            let v = if color.starts_with('#') || !color.bytes().all(|b| b.is_ascii_hexdigit()) { color } else { format!("#{color}") };
            add(out, "background-color", v);
        }
    };
    let aligns = |out: &mut Vec<Declaration>| {
        if let Some(align) = attribute(element, "align").map(|a| super::lower_invariant(&a)) {
            if let Some(value) = legacy_align(&align) {
                add(out, "text-align", value.to_string());
            }
        }
        if let Some(valign) = attribute(element, "valign").map(|a| super::lower_invariant(&a)) {
            if matches!(valign.as_str(), "top" | "middle" | "bottom" | "baseline") {
                add(out, "vertical-align", valign);
            }
        }
    };
    match e.tag.as_str() {
        "table" => {
            size(&mut out, "width", "width");
            size(&mut out, "height", "height");
            colour(&mut out);
            if let Some(spacing) = pixels(attribute(element, "cellspacing").as_deref()) {
                add(&mut out, "border-spacing", format!("{spacing}px"));
            }
            let border = border_of(dom, element);
            if e.has_attr("border") {
                add(&mut out, "border-width", format!("{border}px"));
            }
            let color = attribute(element, "bordercolor").and_then(|c| attribute_color(&c));
            if let Some(color) = &color {
                add(&mut out, "border-color", color.clone());
            }
            let rules = Rules::of(dom, element);
            if rules.is_some() {
                add(&mut out, "border-collapse", "collapse".into());
            }
            if let Some(sides) = attribute(element, "frame").and_then(|f| frame_sides(&f)) {
                add(&mut out, "border-width", "thin".into());
                add(&mut out, "border-style", sides.map(|shown| if shown { "solid" } else { "hidden" }).join(" "));
            }
            // (`hidden` wins over its cells' borders where they meet.)
            let style = if border > 0 || color.is_some() {
                Some(if color.is_some() { "solid" } else { "outset" })
            } else {
                rules.map(|_| "hidden")
            };
            if let Some(style) = style.filter(|_| !e.has_attr("frame")) {
                add(&mut out, "border-style", style.into());
            }
            match attribute(element, "align").map(|a| super::lower_invariant(&a)).as_deref() {
                Some("center") => {
                    add(&mut out, "margin-left", "auto".into());
                    add(&mut out, "margin-right", "auto".into());
                }
                Some(side @ ("left" | "right")) => add(&mut out, "float", side.to_string()),
                _ => {}
            }
        }
        "td" | "th" => {
            size(&mut out, "width", "width");
            size(&mut out, "height", "height");
            colour(&mut out);
            aligns(&mut out);
            if e.has_attr("nowrap") {
                add(&mut out, "white-space", "nowrap".into());
            }
            let mut table = e.parent;
            while let Some(t) = table.filter(|&t| dom[t].tag != "table") {
                table = dom[t].parent;
            }
            if let Some(table) = table {
                if let Some(padding) = pixels(attribute(table, "cellpadding").as_deref()) {
                    add(&mut out, "padding", format!("{padding}px"));
                }
                // (Blink's `HTMLTableElement::GetCellBorders`.)
                let (width, style) = match Rules::of(dom, table) {
                    Some(Rules::None | Rules::Groups) => ("", ""),
                    Some(Rules::All) => ("1px", "solid"),
                    Some(Rules::Columns) => BESIDE,
                    Some(Rules::Rows) => OVER_AND_UNDER,
                    None if border_of(dom, table) == 0 => ("", ""),
                    None if dom[table].attr("bordercolor").is_some_and(|c| !c.is_empty()) => ("1px", "solid"),
                    None => ("1px", "inset"),
                };
                if !width.is_empty() {
                    add(&mut out, "border-width", width.into());
                    add(&mut out, "border-style", style.into());
                    add(&mut out, "border-color", "inherit".into());
                }
            }
            if let Some(color) = attribute(element, "bordercolor").and_then(|c| attribute_color(&c)) {
                add(&mut out, "border-color", color);
            }
        }
        "tr" | "tbody" | "thead" | "tfoot" => {
            size(&mut out, "height", "height");
            colour(&mut out);
            aligns(&mut out);
            if e.tag != "tr" {
                group_border(dom, element, OVER_AND_UNDER, &mut out);
            }
            if let Some(color) = attribute(element, "bordercolor").and_then(|c| attribute_color(&c)) {
                add(&mut out, "border-color", color);
            }
        }
        "col" | "colgroup" => {
            size(&mut out, "width", "width");
            if e.tag == "colgroup" {
                group_border(dom, element, BESIDE, &mut out);
            }
        }
        "iframe" => {
            // Chromium: width and height as lengths, and frameborder="0" (or anything that does not start with a
            // non-zero number) takes its border away.
            size(&mut out, "width", "width");
            size(&mut out, "height", "height");
            if let Some(frame_border) = e.attr("frameborder") {
                if pixels(Some(frame_border.trim())).unwrap_or(0) == 0 {
                    add(&mut out, "border-width", "0px".into());
                }
            }
        }
        _ => {}
    }
    out
}

/// The align attribute of a block, a cell or a row as Blink maps it: it places the blocks inside, not the lines alone.
fn legacy_align(align: &str) -> Option<&'static str> {
    Some(match align {
        "center" | "middle" => "-webkit-center",
        "left" => "-webkit-left",
        "right" => "-webkit-right",
        "justify" => "justify",
        "absmiddle" => "center",
        _ => return None,
    })
}

/// An attribute's colour: a name or `#rgb` as written, a hexadecimal number without its `#` given one.
fn attribute_color(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || !value.trim_start_matches('#').bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let bare = matches!(value.len(), 3 | 6) && value.bytes().all(|b| b.is_ascii_hexdigit());
    Some(if bare { format!("#{value}") } else { value.to_string() })
}

/// The attributes of old HTML's text: a block's `align`, `<font>`'s colour, face and size, `<hr>`'s and `<body>`'s.
fn text_hints(dom: &Dom, element: ElementId) -> Vec<Declaration> {
    let e = &dom[element];
    let mut out = Vec::new();
    let attribute = |name: &str| e.attr(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let align = attribute("align").map(|a| super::lower_invariant(&a));
    match e.tag.as_str() {
        "font" => {
            if let Some(color) = attribute("color").and_then(|c| attribute_color(&c)) {
                add(&mut out, "color", color);
            }
            if let Some(face) = attribute("face") {
                add(&mut out, "font-family", face);
            }
            // (HTML's legacy font sizes: 1 to 7, or so many from 3.)
            if let Some(size) = attribute("size") {
                let (relative, digits) = match size.as_bytes()[0] {
                    b'+' => (1, &size[1..]),
                    b'-' => (-1, &size[1..]),
                    _ => (0, size.as_str()),
                };
                if let Some(n) = pixels(Some(digits)) {
                    let n = if relative == 0 { n } else { 3 + relative * n.min(7) };
                    let keyword = ["x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"][n.clamp(1, 7) as usize - 1];
                    add(&mut out, "font-size", keyword.to_string());
                }
            }
        }
        "hr" => {
            if let Some(width) = dimension(attribute("width").as_deref()) {
                // (Blink's HTMLHRElement: a rule of no width is a pixel wide.)
                add(&mut out, "width", if width == "0px" { "1px".into() } else { width });
            }
            match align.as_deref() {
                Some("left") => {
                    add(&mut out, "margin-left", "0px".into());
                    add(&mut out, "margin-right", "auto".into());
                }
                Some("right") => {
                    add(&mut out, "margin-left", "auto".into());
                    add(&mut out, "margin-right", "0px".into());
                }
                _ => {}
            }
            let color = attribute("color").and_then(|c| attribute_color(&c));
            if color.is_some() || e.has_attr("noshade") {
                let color = color.unwrap_or_else(|| "gray".into());
                add(&mut out, "border-style", "solid".into());
                add(&mut out, "border-color", color.clone());
                add(&mut out, "background-color", color);
            }
            if let Some(size) = pixels(attribute("size").as_deref()) {
                if size <= 1 {
                    add(&mut out, "border-bottom-width", "0px".into());
                } else {
                    add(&mut out, "height", format!("{}px", size - 2));
                }
            }
        }
        "body" => {
            for (name, property) in [("bgcolor", "background-color"), ("text", "color")] {
                if let Some(color) = attribute(name).and_then(|c| attribute_color(&c)) {
                    add(&mut out, property, color);
                }
            }
        }
        _ => {
            if let Some(value) = align.as_deref().and_then(legacy_align) {
                add(&mut out, "text-align", value.to_string());
            }
        }
    }
    out
}

/// A table's `rules` attribute: where it has borders between its cells (Blink's `ParseRulesAttribute`).
#[derive(Clone, Copy, PartialEq)]
enum Rules {
    None,
    Groups,
    Rows,
    Columns,
    All,
}

impl Rules {
    fn of(dom: &Dom, table: ElementId) -> Option<Rules> {
        Some(match super::lower_invariant(dom[table].attr("rules")?).as_str() {
            "none" => Rules::None,
            "groups" => Rules::Groups,
            "rows" => Rules::Rows,
            "cols" => Rules::Columns,
            "all" => Rules::All,
            _ => return None,
        })
    }
}

/// The widths and the styles of borders over and under a box, and beside it.
const OVER_AND_UNDER: (&str, &str) = ("thin medium", "solid none");
const BESIDE: (&str, &str) = ("medium thin", "none solid");

/// The borders `rules="groups"` gives the group `element`.
fn group_border(dom: &Dom, element: ElementId, (width, style): (&str, &str), out: &mut Vec<Declaration>) {
    let table = dom[element].parent.filter(|&t| dom[t].tag == "table");
    if table.is_some_and(|t| Rules::of(dom, t) == Some(Rules::Groups)) {
        add(out, "border-width", width.into());
        add(out, "border-style", style.into());
    }
}

/// The sides a table's `frame` attribute draws: top, right, bottom, left (Blink's `GetBordersFromFrameAttributeValue`).
fn frame_sides(frame: &str) -> Option<[bool; 4]> {
    Some(match super::lower_invariant(frame).as_str() {
        "void" => [false; 4],
        "above" => [true, false, false, false],
        "below" => [false, false, true, false],
        "hsides" => [true, false, true, false],
        "vsides" => [false, true, false, true],
        "lhs" => [false, false, false, true],
        "rhs" => [false, true, false, false],
        "box" | "border" => [true; 4],
        _ => return None,
    })
}

/// A table's `border` attribute: its pixels, 1 when it is there without a number; 0 without it.
fn border_of(dom: &Dom, table: ElementId) -> i32 {
    match dom[table].attr("border") {
        None => 0,
        Some(v) => pixels(Some(v.trim())).unwrap_or(1),
    }
}

/// A non-negative integer as HTML reads one (its leading digits), or None.
pub fn pixels(value: Option<&str>) -> Option<i32> {
    let value = value?;
    let digits = value.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    value[..digits].parse::<i32>().ok()
}

/// An svg's width or height attribute as the CSS length it maps to: a number, zero included, with one of CSS's absolute
/// or font-relative units or a percentage, kept as written (`1em` is the element's font size); a bare number is pixels.
/// None for anything else (a negative size, another unit, text after the unit): no hint, as for a bad value.
pub fn svg_dimension(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    let end = trimmed.bytes().take_while(|&b| b.is_ascii_digit() || b == b'.').count();
    if end == 0 {
        return None;
    }
    let n = parse_double(&trimmed[..end]).filter(|&n| n >= 0.0 && n.is_finite())?;
    let unit = trimmed[end..].to_ascii_lowercase();
    let known = matches!(unit.as_str(), "" | "px" | "em" | "rem" | "ex" | "ch" | "pt" | "pc" | "in" | "cm" | "mm" | "q" | "vw" | "vh" | "vmin" | "vmax" | "%");
    known.then(|| format!("{}{}", format_double(n), if unit.is_empty() { "px" } else { unit.as_str() }))
}

/// A dimension attribute (width, height): pixels, or a percentage; None when it is neither (HTML's rules for parsing
/// dimension values).
pub fn dimension(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    let end = trimmed.bytes().take_while(|&b| b.is_ascii_digit() || b == b'.').count();
    if end == 0 {
        return None;
    }
    let n = parse_double(&trimmed[..end]).filter(|&n| n >= 0.0)?;
    let number = format_double(n);
    Some(if trimmed.as_bytes().get(end) == Some(&b'%') { format!("{number}%") } else { format!("{number}px") })
}

#[cfg(test)]
mod tests {
    use super::{hints, svg_dimension};

    /// A br's clear attribute gives `clear` (Chromium html_br_element.cc): `all` (any case) is `both`, a keyword CSS
    /// knows as written, anything else (an empty value, a declaration smuggled in) nothing.
    #[test]
    fn a_br_s_clear_attribute_is_its_clear() {
        let clear = |attribute: &str| {
            let dom = crate::html::parse(&format!("<p>a<br {attribute}>b</p>"), false);
            let br = dom.find(0, "br").expect("a br");
            hints(&dom, br, br).into_iter().map(|d| format!("{}: {}", d.property, d.value)).collect::<Vec<_>>()
        };
        assert_eq!(clear("clear=ALL"), ["clear: both"]);
        assert_eq!(clear("clear=left"), ["clear: left"]);
        assert_eq!(clear("clear=' Right '"), ["clear: right"]);
        for nothing in ["", "clear", "clear=''", "clear=top", "clear='both;color:red'"] {
            assert!(clear(nothing).is_empty(), "{nothing:?}");
        }
    }

    /// What an svg's width or height attribute gives the sheet of hints: a number and a unit CSS knows, nothing else
    /// (the text goes into a declaration: `1em;color:red` must not).
    #[test]
    fn an_svg_dimension_is_a_number_and_a_known_unit() {
        assert_eq!(svg_dimension(Some(" 1em ")).as_deref(), Some("1em"));
        assert_eq!(svg_dimension(Some("24")).as_deref(), Some("24px"));
        assert_eq!(svg_dimension(Some("2.5REM")).as_deref(), Some("2.5rem"));
        assert_eq!(svg_dimension(Some("50%")).as_deref(), Some("50%"));
        assert_eq!(svg_dimension(Some("0")).as_deref(), Some("0px"));
        for refused in ["1em;color:red", "1furlong", "1px1px", "1 em", "em", "-3", "1e400", "", "1px}body{display:none"] {
            assert_eq!(svg_dimension(Some(refused)), None, "{refused:?}");
        }
        assert_eq!(svg_dimension(None), None);
    }
}
