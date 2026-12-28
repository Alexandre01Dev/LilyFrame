//! Emphasis marks (CSS Text Decoration 3 §3) as Chromium 152 draws them: a character half its text's size over each
//! character that takes one, or under it. They are no part of the lines' boxes: the core leaves them room as it does ruby's
//! annotations (`lf_ui_font_traits`), and the host draws them.
use super::Compilation;
use super::finish::writing_mode_of;
use super::paint::{fade, tokens, try_color};
use crate::computed::Computed;
use crate::node::{Emphasis, NodeId};
use crate::ui::UiWritingMode;
use crate::unicode_classes::{is_combining_mark, is_punctuation};
use crate::validity::WIDE_KEYWORDS;
use std::rc::Rc;

const STYLE: &str = "text-emphasis-style";
const COLOR: &str = "text-emphasis-color";
const POSITION: &str = "text-emphasis-position";

const SHAPES: [&str; 5] = ["dot", "circle", "double-circle", "triangle", "sesame"];

/// What a value is kept as: `None` for the initial one.
pub(super) type Kept = Option<String>;

/// A `text-emphasis-style` of these words: a string as written, or its shape, `open` before it. `None`: not one.
fn style_of(words: &[&str]) -> Option<Kept> {
    match words {
        [word] if word.eq_ignore_ascii_case("none") => return Some(None),
        [word] if word.starts_with(['"', '\'']) => return Some(Some(word.to_string())),
        [_] | [_, _] => {}
        _ => return None,
    }
    let (mut open, mut shape) = (None, None);
    for word in words {
        let word = word.to_ascii_lowercase();
        if let Some(known) = SHAPES.into_iter().find(|s| *s == word) {
            if shape.replace(known).is_some() {
                return None;
            }
        } else if !matches!(word.as_str(), "filled" | "open") || open.replace(word == "open").is_some() {
            return None;
        }
    }
    Some(Some(match (open == Some(true), shape) {
        (true, Some(shape)) => format!("open {shape}"),
        (true, None) => "open".into(),
        (false, Some(shape)) => shape.into(),
        (false, None) => "filled".into(),
    }))
}

/// A `text-emphasis-color`; `None`: not one.
pub(super) fn color_of(value: &str) -> Option<Kept> {
    try_color(&value.to_ascii_lowercase()).map(|color| color.map(|_| value.to_ascii_lowercase()))
}

/// A `text-emphasis-position`: `over` or `under`, with a side of vertical lines or not (Chromium 152 has no `auto`).
fn position_of(value: &str) -> Option<Kept> {
    let words: Vec<&str> = value.split_ascii_whitespace().collect();
    let (line, side) = match words[..] {
        [line] => (line, "right"),
        [line @ ("over" | "under"), side] | [side, line @ ("over" | "under")] => (line, side),
        _ => return None,
    };
    if !matches!(line, "over" | "under") || !matches!(side, "right" | "left") {
        return None;
    }
    Some((line != "over" || side != "right").then(|| format!("{line} {side}")))
}

/// The character a kept `text-emphasis-style` draws; a style of no shape has the lines' own (`upright`: vertical ones').
fn mark_of(style: &str, upright: bool) -> Option<char> {
    if style.starts_with(['"', '\'']) {
        return super::pseudo::unquoted(style).chars().next();
    }
    let (open, shape) = match style.strip_prefix("open") {
        Some(shape) => (true, shape.trim_start()),
        None => (false, style),
    };
    let [filled, hollow] = match shape {
        "dot" => ['\u{2022}', '\u{25E6}'],
        "double-circle" => ['\u{25C9}', '\u{25CE}'],
        "triangle" => ['\u{25B2}', '\u{25B3}'],
        "sesame" => ['\u{FE45}', '\u{FE46}'],
        "circle" => ['\u{25CF}', '\u{25CB}'],
        _ if upright => ['\u{FE45}', '\u{FE46}'],
        _ => ['\u{25CF}', '\u{25CB}'],
    };
    Some(if open { hollow } else { filled })
}

/// Whether a character takes a mark: no space, control or format character, and no punctuation but the signs read as words
/// (CSS Text Decoration 3 §3.1 and their compatibility forms).
pub fn takes_mark(c: char) -> bool {
    const SIGNS: &[char] = &[
        '#', '%', '&', '@', '\u{A7}', '\u{B6}', '\u{609}', '\u{60A}', '\u{66A}', '\u{2030}', '\u{2031}', '\u{204A}', '\u{204B}', '\u{2053}', '\u{303D}',
        '\u{FE5F}', '\u{FE60}', '\u{FE6A}', '\u{FE6B}', '\u{FF03}', '\u{FF05}', '\u{FF06}', '\u{FF20}',
    ];
    let formats = matches!(c, '\u{AD}' | '\u{600}'..='\u{605}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}');
    !(c.is_whitespace() || c.is_control() || formats || is_combining_mark(c) || is_punctuation(c) && !SIGNS.contains(&c))
}

/// How high the marks of a text of this size are: half of it, to a pixel of the screen.
pub fn height(font_size: f64) -> f64 {
    let scale = lilyframe_truetype::screen_scale();
    (font_size / 2.0 * scale).round() / scale
}

impl Compilation {
    /// `text-emphasis` or one of its longhands (`value` in lower case, `cased` as written), all inherited.
    pub(super) fn apply_emphasis(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, cased: &str) {
        let longhands: &[&str] = match property {
            STYLE => &[STYLE],
            COLOR => &[COLOR],
            POSITION => &[POSITION],
            _ => &[STYLE, COLOR],
        };
        let kept: Option<Vec<Kept>> = if WIDE_KEYWORDS.contains(&value) {
            let of = |name: &&str| if value == "initial" { None } else { parent.text_other.get(*name).cloned() };
            Some(longhands.iter().map(of).collect())
        } else {
            let words = tokens(cased);
            match property {
                STYLE => style_of(&words.iter().map(String::as_str).collect::<Vec<_>>()).map(|style| vec![style]),
                COLOR => color_of(value).map(|color| vec![color]),
                POSITION => position_of(value).map(|position| vec![position]),
                _ => {
                    // A style and a colour, each once at most, in either order; what is left out is initial.
                    let (colors, style): (Vec<&str>, Vec<&str>) = words.iter().map(String::as_str).partition(|word| color_of(word).is_some());
                    let around = colors.is_empty() || words.first().is_some_and(|w| w == colors[0]) || words.last().is_some_and(|w| w == colors[0]);
                    let style = if style.is_empty() { Some(None) } else { style_of(&style) };
                    (colors.len() < 2 && around && !words.is_empty())
                        .then_some(style)
                        .flatten()
                        .map(|style| vec![style, colors.first().and_then(|color| color_of(color)).flatten()])
                }
            }
        };
        let Some(kept) = kept else {
            self.invalid(property, value);
            return;
        };
        for (name, kept) in longhands.iter().zip(kept) {
            if c.text_other.get(*name) == kept.as_ref() {
                continue;
            }
            let map = Rc::make_mut(&mut c.text_other);
            match kept {
                Some(kept) => map.insert(name.to_string(), kept),
                None => map.remove(*name),
            };
        }
    }

    /// The marks of an element's text; `None` for none.
    pub(super) fn emphasis_of(&self, c: &Computed) -> Option<Box<Emphasis>> {
        let style = c.text_other.get(STYLE)?;
        let mode = writing_mode_of(&c.writing_mode);
        let mark = mark_of(style, matches!(mode, UiWritingMode::VerticalRl | UiWritingMode::VerticalLr))?;
        let position = c.text_other.get(POSITION).map_or("over right", String::as_str);
        // The side of the lines: over is the right of vertical ones, but the left of those that go up.
        let under = match mode {
            UiWritingMode::HorizontalTb => position.starts_with("under"),
            UiWritingMode::SidewaysLr => !position.ends_with("left"),
            _ => position.ends_with("left"),
        };
        let color = c.text_other.get(COLOR).and_then(|color| try_color(color)).flatten();
        let color = color.or(c.text_fill_color.is_some().then_some(c.color));
        let rgba = color.map_or(0, |color| fade(color, if c.visible { c.group_opacity() } else { 0.0 }));
        let face = self.leaf_face(c).and_then(|face| self.fallback_runs(&mark.to_string(), &face, c)).and_then(|runs| runs.into_iter().next()?.1);
        Some(Box::new(Emphasis { mark, under, rgba, face, clear: None }))
    }

    /// How high the marks over and under the texts of these boxes are, the boxes on the lines beside them left out: a ruby
    /// column makes their room (`Emphasis::clear`), not the texts' fonts.
    pub(super) fn take_marks(&mut self, nodes: &[NodeId]) -> [f64; 2] {
        let mut heights = [0.0; 2];
        let mut left = nodes.to_vec();
        while let Some(id) = left.pop() {
            let node = &mut self.tree[id];
            if node.text.is_some() {
                let size = node.text_style.font_size;
                if node.text_style.emphasis.as_ref().is_some_and(|e| e.clear.is_none())
                    && let Some(emphasis) = &mut node.text_style.emphasis
                {
                    emphasis.clear = Some(0.0);
                    let side = &mut heights[usize::from(emphasis.under)];
                    *side = f64::max(*side, height(size));
                }
            } else if node.style.display == crate::ui::UiDisplay::Inline {
                left.extend(node.children.iter().copied());
            }
        }
        heights
    }

    /// The marks `take_marks` took on a side, drawn past what is there (`clear` CSS pixels high).
    pub(super) fn clear_marks(&mut self, nodes: &[NodeId], under: bool, clear: f64) {
        let mut left = nodes.to_vec();
        while let Some(id) = left.pop() {
            let node = &mut self.tree[id];
            if node.text.is_some() {
                if node.text_style.emphasis.as_ref().is_some_and(|e| e.under == under && e.clear.is_some())
                    && let Some(emphasis) = &mut node.text_style.emphasis
                {
                    emphasis.clear = Some(clear);
                }
            } else {
                left.extend(node.children.iter().copied());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_colours_and_positions_are_read() {
        let style = |value: &str| style_of(&value.split(' ').collect::<Vec<_>>());
        let kept = |value: &str| Some(Some(value.to_string()));
        assert_eq!(style("none"), Some(None));
        assert_eq!(style("Dot"), kept("dot"));
        assert_eq!(style("filled sesame"), kept("sesame"));
        assert_eq!(style("triangle open"), kept("open triangle"));
        assert_eq!(style("filled"), kept("filled"));
        assert_eq!(style("'x'"), kept("'x'"));
        for refused in ["none dot", "dot circle", "open filled", "'x' dot", "open 'x'", "dash", "open dot dot"] {
            assert_eq!(style(refused), None, "{refused}");
        }
        assert_eq!(color_of("currentcolor"), Some(None));
        assert_eq!(color_of("Red"), kept("red"));
        assert_eq!(color_of("dot"), None);
        assert_eq!(position_of("over"), Some(None));
        assert_eq!(position_of("right over"), Some(None));
        assert_eq!(position_of("under"), kept("under right"));
        assert_eq!(position_of("left over"), kept("over left"));
        for refused in ["auto", "left", "over under", "left right", "over left left", ""] {
            assert_eq!(position_of(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_style_names_its_mark() {
        assert_eq!([mark_of("dot", false), mark_of("open circle", true)], [Some('\u{2022}'), Some('\u{25CB}')]);
        // Without a shape: a circle, and a sesame on vertical lines.
        assert_eq!([mark_of("filled", false), mark_of("open", true)], [Some('\u{25CF}'), Some('\u{FE46}')]);
        // The first character of a string; an empty one has none.
        assert_eq!([mark_of("'xy'", false), mark_of("\"\"", false)], [Some('x'), None]);
    }

    #[test]
    fn spaces_and_punctuation_take_no_mark() {
        for c in ['a', '1', '\u{8A66}', '#', '&', '\u{303D}', '\u{FF20}', '+', '$'] {
            assert!(takes_mark(c), "{c:?}");
        }
        for c in [' ', '\u{3000}', '\n', '.', '-', '(', '\u{3002}', '\u{300C}', '\u{200D}', '\u{301}', '\u{1361}'] {
            assert!(!takes_mark(c), "{c:?}");
        }
    }
}
