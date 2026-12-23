//! Arabic letters joined from one inline box to the next: Blink shapes each text among those around it, so an element that
//! starts or ends within a word does not part its letters (whatever its font, its margins and its padding).
use super::Compilation;
use crate::node::NodeId;
use crate::ui::*;

/// What is at an end of a box's content.
enum End {
    /// Nothing on the line: what is past it is beside the text.
    Nothing,
    Text(NodeId),
    /// An image, a block, a forced break: no letter joins over it.
    Box,
}

impl Compilation {
    /// The letters at the ends of the texts of `children`, one after the other in an element, in the forms they have beside
    /// each other: `there`, those that stand for them on a first line (`first_line.rs`).
    pub(super) fn join_texts(&mut self, children: &[NodeId], there: bool) {
        let mut before = None;
        for &child in children {
            match self.end_of(child, false, there) {
                End::Nothing => continue,
                End::Text(first) => {
                    if let Some(last) = before {
                        self.join(last, first);
                    }
                }
                End::Box => {}
            }
            before = match self.end_of(child, true, there) {
                End::Text(last) => Some(last),
                _ => None,
            };
        }
    }

    fn join(&mut self, last: NodeId, first: NodeId) {
        let text = |leaf: NodeId| self.tree[leaf].text.as_deref().unwrap_or_default();
        if let Some((before, after)) = crate::arabic::join(text(last), text(first)) {
            self.tree[last].text = Some(before.into());
            self.tree[first].text = Some(after.into());
        }
    }

    fn end_of(&self, node: NodeId, last: bool, there: bool) -> End {
        let n = &self.tree[node];
        let first = super::first_line::is_first_line(n);
        if first != there && (first || n.text.is_some()) {
            return End::Nothing;
        }
        if let Some(text) = n.text.as_deref() {
            return if text.is_empty() { End::Nothing } else { End::Text(node) };
        }
        if matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.float != UiFloat::None || n.style.display == UiDisplay::None && !first {
            return End::Nothing;
        }
        // (An isolate's letters join nothing outside it; Chromium 152.)
        if matches!(n.style.text_flags.0 >> 4 & 7, 2 | 4 | 5 | 6) || n.style.display != UiDisplay::Inline && !first || n.children.is_empty() && n.image.is_some() {
            return End::Box;
        }
        let end = |&child: &NodeId| match self.end_of(child, last, there && !first) {
            End::Nothing => None,
            end => Some(end),
        };
        let found = if last { n.children.iter().rev().find_map(end) } else { n.children.iter().find_map(end) };
        found.unwrap_or(End::Nothing)
    }
}
