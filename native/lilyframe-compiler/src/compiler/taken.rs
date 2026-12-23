//! What elements take of their parents by name, of properties that are not inherited (`padding: inherit`): a change of
//! such a value reaches them though nothing they inherit changed.

use super::facts::{Facts, TAKES};
use super::Compilation;
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::values::{logical_to_physical, logical_to_physical_in};
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Taken {
    /// The properties so taken somewhere in the page, `inherit` said of each, and their names.
    properties: Vec<Rc<Declaration>>,
    names: HashSet<String>,
    /// A bit for each element that takes one and whose values were let go (`Compilation::trim`).
    let_go: Vec<u64>,
}

impl Taken {
    /// An element's values are let go: whether it takes some of its parent's is not.
    pub(super) fn keep(&mut self, element: ElementId, takes: bool) {
        let (word, bit) = (element / 64, 1 << (element % 64));
        if takes {
            if self.let_go.len() <= word {
                self.let_go.resize(word + 1, 0);
            }
            self.let_go[word] |= bit;
        } else if let Some(word) = self.let_go.get_mut(word) {
            *word &= !bit;
        }
    }

    fn kept(&self, element: ElementId) -> bool {
        self.let_go.get(element / 64).is_some_and(|word| word & 1 << (element % 64) != 0)
    }
}

impl Compilation {
    /// The declarations of an element that name `inherit`, each property noted once (of those `Facts` knows). One that is
    /// another in each writing mode and direction is noted as all of these: which it is, is the element's own.
    #[cold]
    pub(super) fn note_taken(&mut self, list: &[Rc<Declaration>], facts: &[Rc<Facts>]) {
        let taken = &mut self.taken;
        let mut note = |property: &str| {
            let new = !taken.names.contains(property);
            if new {
                taken.names.insert(property.to_string());
                taken.properties.push(Rc::new(Declaration { property: property.to_string(), value: "inherit".into(), important: false }));
            }
            new
        };
        for (d, _) in list.iter().zip(facts).filter(|(_, f)| f.bits & TAKES != 0) {
            if note(&d.property) && logical_to_physical(&d.property) != d.property {
                for mode in ["horizontal-tb", "vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr"] {
                    for direction in ["ltr", "rtl"] {
                        note(&logical_to_physical_in(&d.property, mode, direction));
                    }
                }
            }
        }
    }

    /// Whether an element takes other values of its parent than it did, a parent computed again whose children inherit
    /// the same.
    pub(super) fn takes_otherwise(&mut self, element: ElementId, parent: Option<ElementId>) -> bool {
        if self.taken.properties.is_empty() || !self.computed.get(&element).map_or_else(|| self.taken.kept(element), |c| c.takes) {
            return false;
        }
        let (Some(parent), Some(pass)) = (parent, &mut self.pass) else { return false };
        if let Some(&known) = pass.gives_otherwise.get(&parent) {
            return known;
        }
        // (Taken out while the two are compared: an element's children come after it.)
        let (Some(before), Some(now)) = (pass.before.remove(&parent), self.computed.get(&parent).cloned()) else { return false };
        let known = pass.last_given.take().filter(|(was, is, _)| *was == before && *is == now);
        let last = known.unwrap_or_else(|| {
            let otherwise = self.gives_otherwise(&before, &now);
            (before.clone(), now, otherwise)
        });
        let otherwise = last.2;
        let pass = self.pass.as_mut().unwrap();
        pass.last_given = Some(last);
        pass.before.insert(parent, before);
        pass.gives_otherwise.insert(parent, otherwise);
        otherwise
    }

    /// Whether the values taken by name of an element that had the values `before` are not the same of the values `now`:
    /// all the properties given to one element by the two.
    fn gives_otherwise(&mut self, before: &Computed, now: &Computed) -> bool {
        let properties = std::mem::take(&mut self.taken.properties);
        let mut given = |parent: &Computed| {
            let mut c = Computed::inherit(now);
            for d in &properties {
                self.apply(&mut c, parent, d, &mut HashSet::new(), &mut HashSet::new(), false);
            }
            c
        };
        let otherwise = given(before) != given(now);
        self.taken.properties = properties;
        otherwise
    }
}

#[cfg(test)]
mod tests {
    use crate::compiler::{compile, CompileOptions};
    use crate::computed::Computed;
    use crate::ui::{UiLength, UiVerticalAlign};

    /// A parent that changes in something else gives the same: a page that takes `box-sizing` by name everywhere, and a
    /// table, whose cells take `vertical-align`, are not built again by it.
    #[test]
    fn only_what_is_taken_counts() {
        let before = Computed::initial();
        let mut padded = before.clone();
        padded.style.padding.left = UiLength::Points(3.0);
        let mut aligned = before.clone();
        aligned.style.set_vertical_align(UiVerticalAlign::Top, 0.0);
        for (rule, by_padding, by_alignment) in [
            ("* { box-sizing: inherit }", false, true),
            ("", false, true),
            ("b { padding: inherit }", true, true),
            ("b { all: inherit } * { box-sizing: inherit }", true, true),
        ] {
            let source = format!("<!doctype html><style>{rule}</style><p>a <b>b</b></p><table><tr><td>c</table>");
            let mut page = compile(&source, CompileOptions { keep_compilation: true, ..CompileOptions::default() });
            let c = page.compilation.as_mut().unwrap();
            assert!(!c.gives_otherwise(&before, &before), "{rule}");
            assert_eq!(c.gives_otherwise(&before, &padded), by_padding, "{rule}");
            assert_eq!(c.gives_otherwise(&before, &aligned), by_alignment, "{rule}");
        }
    }

    /// A name no browser has takes nothing of a parent, however many there are.
    #[test]
    fn a_name_no_browser_has_is_not_noted() {
        let made_up: String = (0..100).map(|k| format!("a{k}: inherit;")).collect();
        let page = compile(&format!("<!doctype html><p style=\"{made_up} box-sizing: inherit; --x: inherit\">a"), CompileOptions { keep_compilation: true, ..CompileOptions::default() });
        let taken = &page.compilation.as_ref().unwrap().taken;
        assert!(taken.names.contains("box-sizing"));
        assert!(taken.names.iter().all(|name| crate::supported::known(name)), "{:?}", taken.names);
        assert_eq!(taken.names.len(), taken.properties.len());
    }
}
