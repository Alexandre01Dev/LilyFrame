//! `text-combine-upright: all` (CSS Writing Modes 3 §9.1): a text set across its vertical line, in the room of one character.

use super::Compilation;
use crate::computed::{Computed, LineHeightKind};
use crate::node::{Node, NodeId, shared_name};
use crate::ui::*;

/// How much wider than an em a combined text is left as it is (Blink's `kTextCombineMargin`): a wider one is narrowed to it.
const MARGIN: f64 = 1.1;

/// Whether the texts of an element are each set across its lines.
fn combines(c: &Computed) -> bool {
    c.writing_mode.starts_with("vertical-") && c.text_other.get("text-combine-upright").map(String::as_str) == Some("all")
}

impl Compilation {
    /// The box of a text that is combined, when it is: an em on each side, the text centred in it on one horizontal line,
    /// without letter spacing (Chromium 152).
    pub(super) fn combined_text(&mut self, text: &str, c: &Computed) -> Option<NodeId> {
        let text = text.trim_matches(|c: char| c == ' ' || c == '\n' || c == '\t');
        if text.is_empty() || !combines(c) {
            return None;
        }
        let em = c.font_size;
        let mut own = c.clone();
        own.writing_mode = "horizontal-tb".into();
        own.white_space = "nowrap".into();
        own.letter_spacing = 0.0;
        (own.line_height_kind, own.line_height) = (LineHeightKind::Number, 1.0);
        let other = std::rc::Rc::make_mut(&mut own.text_other);
        for property in ["text-combine-upright", "text-orientation", "letter-spacing", "text-indent"] {
            other.remove(property);
        }
        let width = self.text_run_width(text, &own);
        let leaf = self.text_leaf_split(text, &own, true);
        // (What the core breaks the lines around it by.)
        let first = self.tree[leaf].children.first().copied().unwrap_or(leaf);
        self.tree[first].style.text_flags.0 |= UiTextFlags::CombineUpright.0;
        let mut line = Node::new(UiStyle { display: UiDisplay::Block, shrink: 0.0, ..super::build::anonymous_style() });
        if let Some(width) = width.filter(|&width| width > em * MARGIN) {
            let narrowed = em * MARGIN / width;
            // (About its middle: half of what it loses on each side.)
            line.style.transform = UiTransform::new(narrowed, 0.0, 0.0, 1.0, 0.0, 0.0, (1.0 - narrowed) / 2.0, 0.0, 0.0, 0.0);
        }
        let line = self.tree.add_node(line);
        self.tree.add(line, &[leaf]);
        let mut cell = Node::new(UiStyle {
            display: UiDisplay::InlineFlex,
            justify_content: UiJustifyContent::Center,
            align_items: UiAlign::Center,
            width: UiLength::Points(em),
            height: UiLength::Points(em),
            ..super::build::anonymous_style()
        });
        cell.name = Some(shared_name("#text-combine"));
        let cell = self.tree.add_node(cell);
        self.tree.add(cell, &[line]);
        Some(cell)
    }

    /// How wide a text is on one line, each of its runs in the face that draws it.
    fn text_run_width(&mut self, text: &str, c: &Computed) -> Option<f64> {
        let face = self.leaf_face(c)?;
        match self.fallback_runs(text, &face, c) {
            Some(runs) => runs.iter().map(|(part, own)| crate::site::text_width(own.as_deref().unwrap_or(&face), c.font_size, part)).sum(),
            None => crate::site::text_width(&face, c.font_size, text),
        }
    }
}
