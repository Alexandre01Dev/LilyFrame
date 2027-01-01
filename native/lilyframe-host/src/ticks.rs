//! What a press does on a page that runs no scripts, answered by the page itself (`lilyframe_compiler::press`): its boxes
//! and radio buttons ticked in the copy of its DOM its states keep, and what their tick restyles (`:checked`, `:has()`)
//! restyled there, as `:hover` is. No scripts' world is made for it, and the page is not compiled again.
use crate::live::{DomRestructured, LiveSite, LiveStates};
use crate::view::View;
use lilyframe_compiler::html::{Dom, Element, ElementId};
use lilyframe_compiler::press::Press;
use std::collections::BTreeMap;

/// What the user of a page without scripts ticked of it: what its file does not say. A page read again from its file is
/// given it again, and so are the scripts of a world made later (`told`).
#[derive(Debug, Default)]
pub struct Ticks {
    made: BTreeMap<ElementId, Tick>,
    /// The page answers its presses itself: no world of scripts runs, nor waits to be started (`Reopen` says so). A page of
    /// Froglet's has one, which ticks its boxes in its own DOM.
    pub(crate) itself: bool,
    /// The element the pointer went down on.
    pub(crate) pressed: Option<ElementId>,
}

#[derive(Debug)]
struct Tick {
    on: bool,
    /// As its file has it.
    file: bool,
    /// Its user's press was on it (`:user-valid`), not on another of its group.
    by_user: bool,
    /// What it is called: a file changed since may have something else in its place.
    named: [Option<String>; 4],
}

/// What a control is called, for it to be known again.
fn named(e: &Element) -> [Option<String>; 4] {
    ["type", "id", "name", "value"].map(|name| e.attr(name).map(str::to_owned))
}

impl Ticks {
    pub fn is_empty(&self) -> bool {
        self.made.is_empty()
    }

    /// What a press ticked (`LiveStates::tick`) kept: `control` the one pressed, `changed` those whose tick changed.
    fn keep(&mut self, dom: &Dom, control: ElementId, changed: &[(ElementId, bool)]) {
        for &(e, on) in changed {
            let tick = self.made.entry(e).or_insert_with(|| Tick { on, file: !on, by_user: false, named: named(&dom[e]) });
            tick.on = on;
            tick.by_user |= e == control;
        }
    }

    /// Those of a page read from its file, as they are there now: each still what it was called.
    fn of<'a>(&'a self, dom: &'a Dom) -> impl Iterator<Item = (ElementId, &'a Tick)> {
        self.made.iter().filter(|(e, tick)| **e < dom.nodes.len() && dom[**e].tag == "input" && named(&dom[**e]) == tick.named).map(|(&e, tick)| (e, tick))
    }

    /// The page's DOM as its user left it, from its file's.
    pub(crate) fn give(&self, site: &mut LiveSite) {
        let ticked: Vec<_> = self.of(site.dom()).map(|(e, tick)| (e, tick.on, tick.by_user)).collect();
        for (e, on, by_user) in ticked {
            site.tick(e, on, by_user);
        }
    }

    /// The page's DOM as its file has it, from the one its user left.
    pub(crate) fn taken_back(&self, dom: &Dom) -> Dom {
        let mut read = dom.clone();
        for (e, tick) in self.of(dom) {
            set_tick(&mut read[e], tick.file);
            read[e].remove_attr(lilyframe_compiler::selector::STATES);
        }
        read
    }

    /// What a world made now is told: each control by its id there, its tick, and whether its user pressed on it
    /// (`__lily_ticked`: `12 1 1,14 0 0`).
    pub(crate) fn told(&self, site: &LiveSite) -> String {
        let one = |(e, tick): (ElementId, &Tick)| Some(format!("{} {} {}", site.js_id(e)?, tick.on as u8, tick.by_user as u8));
        self.of(site.dom()).filter_map(one).collect::<Vec<_>>().join(",")
    }
}

/// A control ticked or not, as the compiler reads it (`:checked`, the box drawn).
pub(crate) fn set_tick(e: &mut Element, on: bool) {
    if on {
        e.set_attr("checked", String::new());
    } else {
        e.remove_attr("checked");
    }
}

impl View {
    /// The states of a page that answers its presses by itself: compiled in the process, its DOM all there.
    fn answering(&self) -> Option<&LiveStates> {
        self.page.live().filter(|live| self.ticks.itself && live.holds_all())
    }

    /// What a press at a node of the page does; None where the page cannot say it (a bundle's has no DOM here).
    pub(crate) fn press_at(&self, node: usize) -> Option<Press> {
        let live = self.answering()?;
        Some(live.element_at(node).map_or(Press::Nothing, |e| lilyframe_compiler::press::press_of(live.dom(), e)))
    }

    /// What a key of the focused node does.
    pub(crate) fn key_at(&self, node: usize) -> Option<Press> {
        let live = self.answering()?;
        Some(live.element_at(node).map_or(Press::Nothing, |e| lilyframe_compiler::press::key_of(live.dom(), e)))
    }

    /// The left button down (`down`) or up at a point of the view: what it was pressed and released on ticked, if it is
    /// something to tick. Whether the page answers its presses by itself.
    pub(crate) fn tick_pointer(&mut self, down: bool, (x, y): (f32, f32)) -> bool {
        let at = self.deepest_at(x, y);
        let Some(live) = self.answering() else { return false };
        let on = at.and_then(|n| live.element_at(n));
        if down {
            self.ticks.pressed = on;
            return true;
        }
        // (A click is on what holds both the element pressed and the one released: UI Events §3.5.)
        let clicked = self.ticks.pressed.zip(on).and_then(|(from, to)| {
            let around = |e: ElementId| std::iter::successors(Some(e), |&e| live.dom()[e].parent);
            around(from).find(|&e| around(to).any(|o| o == e))
        });
        let press = clicked.map(|e| lilyframe_compiler::press::press_of(live.dom(), e));
        self.ticks.pressed = None;
        if let Some(Press::Tick(control)) = press {
            self.tick(control);
        }
        true
    }

    /// Ticks a checkbox, or chooses a radio button, and shows what that restyles.
    pub(crate) fn tick(&mut self, control: ElementId) {
        let Some(live) = self.page.live_mut() else { return };
        let began = std::time::Instant::now();
        let Some((changed, shown)) = live.tick(control) else { return };
        self.ticks.keep(live.dom(), control, &changed);
        match shown {
            Ok(DomRestructured::InPlace(records)) => {
                let changed = self.page.patch_records(records);
                self.restyled(changed);
            }
            Ok(DomRestructured::Tree(change)) => {
                if let Err(e) = self.rebase(&change) {
                    eprintln!("froglight: what a tick changes cannot be shown in place ({e}); the page is compiled again");
                    self.recompile_wanted = true;
                }
            }
            // (The page compiled again is given its ticks: `Reopen::compile`.)
            Err(why) => {
                if crate::trace::enabled() {
                    eprintln!("trace: a tick compiled again: {why}");
                }
                self.recompile_wanted = true;
            }
        }
        if crate::trace::enabled() {
            eprintln!("trace: ticked by the page itself in {:.1} ms", began.elapsed().as_secs_f64() * 1000.0);
        }
        self.start_declared();
        self.wake_now();
    }
}
