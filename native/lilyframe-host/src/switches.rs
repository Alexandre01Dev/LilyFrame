//! Fixes that can be put off and on again while the program runs, to compare a page with and without each, and to put off
//! alone one that does harm: `FROGLIGHT_SWITCHES=<file>`, a line for each (`resize off`), read again when it changes. All are
//! on without it, and one the file does not name is on.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Each by its name in the file, its bit its place here.
const NAMES: [&str; 8] = ["relief", "repos", "onglets-caches", "cadence", "redimensionnement", "polices", "carte-graphique", "limite-images"];

/// A view's page turned in depth where its window draws it (`view_pages`).
pub const RELIEF: u32 = 1;
/// The pages nobody sees give back their memory.
pub const REST: u32 = 1 << 1;
/// The scripts of a page nobody sees are told so.
pub const HIDDEN_TABS: u32 = 1 << 2;
/// The loop waits for the screen when what a view's page moves changes nothing seen.
pub const PACE: u32 = 1 << 3;
/// The views' pages are drawn while their window's edge is dragged.
pub const RESIZE: u32 = 1 << 4;
/// Each page has its own fonts by their names.
pub const FONTS: u32 = 1 << 5;
/// A page nobody sees lets go of its graphics device.
pub const GRAPHICS: u32 = 1 << 6;
/// The frames keep to the screen's: put off, a page that moves makes as many as it can, to measure what one costs.
pub const FRAME_LIMIT: u32 = 1 << 7;

static OFF: AtomicU32 = AtomicU32::new(0);

/// Whether a fix is on.
pub fn on(fix: u32) -> bool {
    OFF.load(Ordering::Relaxed) & fix == 0
}

/// Those a file puts off.
fn read(text: &str) -> u32 {
    let mut off = 0;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let mut words = line.split([' ', '\t', '=', ':']).filter(|w| !w.is_empty());
        let (Some(name), Some(state)) = (words.next(), words.next()) else { continue };
        if let Some(at) = NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)) {
            let bit = 1 << at;
            off = if state.eq_ignore_ascii_case("off") { off | bit } else { off & !bit };
        }
    }
    off
}

/// The file followed, and when it was last looked at and changed.
pub struct Watch {
    file: std::path::PathBuf,
    looked: Option<Instant>,
    changed: Option<SystemTime>,
}

impl Watch {
    pub fn from_env() -> Option<Watch> {
        let file = std::env::var_os("FROGLIGHT_SWITCHES").filter(|f| !f.is_empty())?;
        Some(Watch { file: file.into(), looked: None, changed: None })
    }

    /// Each turn of the loop: the file read again twice a second at most, when it changed. Whether a fix was put off or on.
    pub fn turn(&mut self, now: Instant) -> bool {
        if self.looked.is_some_and(|t| now.duration_since(t) < Duration::from_millis(500)) {
            return false;
        }
        self.looked = Some(now);
        let changed = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        if changed == self.changed {
            return false;
        }
        self.changed = changed;
        let off = std::fs::read_to_string(&self.file).map_or(0, |text| read(&text));
        if OFF.swap(off, Ordering::Relaxed) == off {
            return false;
        }
        let names = |bits: u32| NAMES.iter().enumerate().filter(|(at, _)| bits >> at & 1 == 1).map(|(_, n)| *n).collect::<Vec<_>>().join(", ");
        eprintln!("switches: off: {}", if off == 0 { "none".to_string() } else { names(off) });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_puts_fixes_off_by_name() {
        assert_eq!(read(""), 0, "all on");
        assert_eq!(read("resize off\nredimensionnement off # blinks\nPOLICES = OFF\nrelief on"), RESIZE | FONTS);
        assert_eq!(read("repos off\nrepos on"), 0, "the last word");
    }
}
