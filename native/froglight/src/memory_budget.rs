//! FrogLight's stores lent to the memory budget (lilyframe-host's `memory`, on frog-memory): what each kind holds
//! and how it is given back, between two frames, on the loop's thread.
//!
//! - glyphs: the faces the last frames did not draw, given back at once (`EngineHost::release_unused_faces`);
//! - images: the fetched images' cache (`images::release_web_images`), then the textures no frame drew since the last
//!   began (`EngineHost::release_undrawn_images`);
//! - shadows: the shadow textures the last frame did not draw (`View::release_undrawn_shadows`);
//! - styles: nothing yet (the compilation reports no size);
//! - gpu: the layer targets the last frame did not use, and the engine's working set;
//! - js: a full collection of the page's world (`JsBridge::trim`), last. A page seen has it once the pass is over, when the
//!   system's level is known (`Steps::answer`): in steps between its frames at a warning.
//!
//! Past the soft limit only the script heap gives back. The GPU's stores (glyphs, image textures, shadows, targets)
//! wait until the budget itself is passed or the system is pressed (known once the pass is over: `Refused`, which then
//! gives back what is not on screen, and loses no fetched file): Direct3D 11's driver keeps the memory of textures
//! given back, and takes more to make them again. So do the fetched images' bytes: an `<img>` compiled again no longer
//! finds its source once they are gone. A pass that gave a GPU store back says so (`Hold::gpu_given_back`): the loop
//! then asks the engine to hand the driver's memory back (`engine_trim_gpu_memory`, `IDXGIDevice3::Trim` on D3D11).

use std::cell::RefCell;

use lilyframe_host::memory::{Holder, Kind, Pressure};

use crate::engine::Engine;
use crate::host::EngineHost;
use crate::js::JsBridge;
use crate::moving_rest::{Answer, Steps};
use crate::renderer::Renderer;

/// The loop's stores, lent for one update or one pass.
pub struct Hold<'h, 'e> {
    pub e: &'e Engine,
    pub host: &'h mut EngineHost<'e>,
    pub view: &'h mut lilyframe_host::view::View,
    pub renderer: &'h mut Renderer,
    /// (`heap_stats` asks the bridge, which takes it mutably.)
    pub world: RefCell<Option<&'h mut JsBridge>>,
    /// The page is seen: its scripts' steps under way, and whether this pass asked for their memory.
    pub seen: bool,
    pub steps: &'h mut Option<Steps>,
    pub scripts_asked: bool,
    /// The GPU's stores this pass asked in vain, the system's level not known yet.
    pub refused: Refused,
    /// Set by a release that gave back a store living on the GPU (glyphs, images, shadows, targets).
    pub gpu_given_back: bool,
}

impl Holder for Hold<'_, '_> {
    fn usage(&self, kind: Kind) -> u64 {
        match kind {
            Kind::Glyphs => self.host.glyph_bytes(),
            Kind::Images => lilyframe_host::images::web_images_bytes() + self.host.images.texture_bytes as u64,
            Kind::Shadows => self.view.shadow_textures_held().1 * 4,
            Kind::Styles => 0,
            Kind::Gpu => self.renderer.target_stats().1 as u64,
            // The engines' totals (`lfjs_heap_used`); an older bridge's stats, whose V8 code statistics walk the heap.
            Kind::Js => self.world.borrow_mut().as_mut().map_or(0, |w| w.heap_used().or_else(|| w.heap_stats().map(|j| heap_used(&j))).unwrap_or(0)),
        }
    }

    fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64 {
        if self.refused.refuse(kind, max, pressed) {
            return 0;
        }
        let given = self.release_kind(kind, max);
        if gives_gpu_back(kind, given) {
            self.gpu_given_back = true;
        }
        given
    }

    fn finish(&mut self, level: Option<Pressure>) -> Vec<(Kind, u64)> {
        let scripts = match Steps::answer(self.steps, std::mem::take(&mut self.scripts_asked), level, std::time::Instant::now()) {
            Answer::Nothing => 0,
            Answer::Steps(steps) => match self.world.get_mut().as_mut().and_then(|w| w.collect_soon()) {
                Some(under_way) => {
                    if under_way {
                        *self.steps = Some(steps);
                    }
                    0
                }
                None => self.trim_scripts(),
            },
            Answer::Whole => self.trim_scripts(),
        };
        let mut given = std::mem::take(&mut self.refused).again(level, |kind, max| match kind {
            // (The files put out of memory, not let go of: an `<img>` compiled again finds its source.)
            Kind::Images => {
                let _ = std::thread::Builder::new().name("lilyframe-give-back".into()).spawn(|| {
                    lilyframe_host::images::put_web_images_away();
                    crate::sys::trim();
                });
                let given = self.host.release_undrawn_images(max);
                given + self.host.release_undrawn_rasters(max.saturating_sub(given))
            }
            _ => self.release_kind(kind, max),
        });
        self.gpu_given_back |= given.iter().any(|&(kind, bytes)| gives_gpu_back(kind, bytes));
        given.push((Kind::Js, scripts));
        given
    }
}

/// Whether a release of `given` bytes of `kind` gave back something the GPU's driver may keep memory for: textures of
/// glyphs, images, shadows, layer targets (the images' count holds the fetched bytes too: a trim then finds little).
pub fn gives_gpu_back(kind: Kind, given: u64) -> bool {
    given > 0 && kind.on_the_gpu()
}

/// The stores asked in vain during a pass, and how much of each.
#[derive(Default)]
pub struct Refused(Vec<(Kind, u64)>);

impl Refused {
    /// Whether a store is not to give back: one on the GPU, neither the budget passed nor the system known to be pressed.
    fn refuse(&mut self, kind: Kind, max: u64, pressed: bool) -> bool {
        let refuse = !pressed && kind.on_the_gpu();
        if refuse {
            self.0.push((kind, max));
        }
        refuse
    }

    /// Asks them again once the pass is over, if it answered the system (`level`): what each gave back.
    fn again(self, level: Option<Pressure>, mut give: impl FnMut(Kind, u64) -> u64) -> Vec<(Kind, u64)> {
        if level.is_none() {
            return Vec::new();
        }
        self.0.into_iter().map(|(kind, max)| (kind, give(kind, max))).collect()
    }
}

impl Hold<'_, '_> {
    fn release_kind(&mut self, kind: Kind, max: u64) -> u64 {
        // What lives on the GPU is given back only when pressed (past the budget, the system's pressure): under it,
        // Direct3D 11's driver kept what was given back and took more to make it again (scalpel at 160 MB: 42 -> 64 MB of
        // write-combined memory, private bytes as much higher than without a budget).
        match kind {
            // (The fetched images' bytes too: an `<img>` compiled again would not find its source, see
            // `release_web_images`.)
            Kind::Images => {
                let web = lilyframe_host::images::release_web_images(max);
                web + self.host.release_undrawn_images(max.saturating_sub(web))
            }
            Kind::Glyphs => self.host.release_unused_faces(),
            // (Those on screen kept: given back, they were made again at the next frame.)
            Kind::Shadows => self.view.release_undrawn_shadows(&mut *self.host) * 4,
            Kind::Styles => 0,
            Kind::Gpu => {
                let ((gone, gone_bytes), _) = self.renderer.release_unused_targets(self.e);
                // (Only when targets went: trimming the working set at every pass paged the window's memory back in at
                // every frame.)
                if gone > 0
                    && crate::screen_room::may_give_back()
                    && let Some(trim_ws) = self.e.optional.engine_trim_working_set
                {
                    // SAFETY: the engine's export, called between frames on its thread, as the idle trim does.
                    unsafe { trim_ws() };
                }
                gone_bytes as u64
            }
            Kind::Js if self.seen => {
                self.scripts_asked = true;
                0
            }
            Kind::Js => self.trim_scripts(),
        }
    }

    fn trim_scripts(&mut self) -> u64 {
        let before = self.usage(Kind::Js);
        *self.steps = None;
        if let Some(w) = self.world.get_mut().as_mut() {
            w.trim();
        }
        before.saturating_sub(self.usage(Kind::Js))
    }
}

/// The bytes the heaps of `lfjs_heap_stats`'s JSON use: the sum of each `"heap"` object's `"used"` (the page's world
/// and its workers'; not the `"spaces"`' own, which add up to it).
pub fn heap_used(json: &str) -> u64 {
    let mut sum = 0u64;
    let mut rest = json;
    while let Some(at) = rest.find("\"heap\"") {
        rest = &rest[at + 6..];
        let Some(object) = rest.trim_start().strip_prefix(':').map(str::trim_start).and_then(|r| r.strip_prefix('{')) else {
            continue;
        };
        let body = &object[..object.find('}').unwrap_or(object.len())];
        let Some(at) = body.find("\"used\"") else { continue };
        let value = body[at + 6..].trim_start().strip_prefix(':').unwrap_or("").trim_start();
        let digits = value.bytes().take_while(u8::is_ascii_digit).count();
        sum = sum.saturating_add(value[..digits].parse::<u64>().unwrap_or(0));
    }
    sum
}

#[cfg(test)]
mod tests {
    use lilyframe_host::memory::{Budget, Holder, Kind, Pressure};

    const MB: u64 = 1 << 20;

    /// Stores that each hold what the last frame drew and what it did not.
    struct Stores {
        shown: u64,
        unseen: Vec<(Kind, u64)>,
        refused: super::Refused,
    }

    fn let_go(unseen: &mut [(Kind, u64)], kind: Kind) -> u64 {
        unseen.iter_mut().find(|(k, _)| *k == kind).map_or(0, |(_, bytes)| std::mem::take(bytes))
    }

    impl Holder for Stores {
        fn usage(&self, kind: Kind) -> u64 {
            self.unseen.iter().find(|(k, _)| *k == kind).map_or(0, |(_, bytes)| self.shown + bytes)
        }
        fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64 {
            if self.refused.refuse(kind, max, pressed) { 0 } else { let_go(&mut self.unseen, kind) }
        }
        fn finish(&mut self, level: Option<Pressure>) -> Vec<(Kind, u64)> {
            std::mem::take(&mut self.refused).again(level, |kind, _| let_go(&mut self.unseen, kind))
        }
        fn private_bytes(&self) -> u64 {
            400 * MB
        }
    }

    #[test]
    fn at_a_warning_the_stores_give_back_what_is_not_shown() {
        const GPU: [Kind; 4] = [Kind::Glyphs, Kind::Images, Kind::Shadows, Kind::Gpu];
        let mut stores = Stores { shown: 5 * MB, unseen: GPU.map(|k| (k, 20 * MB)).to_vec(), refused: Default::default() };
        let budget = Budget::new(0, || {}).unwrap();
        budget.update(&stores);
        budget.os_pressure(Pressure::Moderate).unwrap();
        budget.govern(&mut stores);
        for (kind, _, gave) in budget.stats().kinds.into_iter().filter(|(kind, ..)| kind.on_the_gpu()) {
            assert_eq!((stores.usage(kind), gave), (5 * MB, 20 * MB), "{kind:?}: what is shown stays, the rest is counted as given back");
        }
        // The budget's own soft limit: they keep what they hold (`release_kind`).
        let mut refused = super::Refused::default();
        assert!(refused.refuse(Kind::Gpu, MB, false) && !refused.refuse(Kind::Js, MB, false) && !refused.refuse(Kind::Gpu, MB, true));
        assert!(refused.again(None, |_, _| panic!("asked again")).is_empty());
    }

    /// A fetched image's file is put out of memory at a warning, not lost: an `<img>` compiled again finds it.
    #[test]
    fn a_fetched_images_file_put_away_is_still_found() {
        use lilyframe_host::images;
        let url = "https://put.away.test/picture.png";
        let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x30\x08\x06\0\0\0\0\0\0\0".to_vec();
        file.resize(1 << 20, 7);
        assert_eq!(images::keep_answered_image(Some(url), url, file.clone(), false, false).as_deref(), Ok("[64,48]"));
        images::put_web_images_away();
        assert_eq!(images::resolve_live_image(url).as_deref(), Some(url));
        assert!(images::web_image_bytes(url).is_some_and(|bytes| **bytes == file[..]));
    }

    #[test]
    fn only_a_gpu_store_given_back_asks_for_a_gpu_trim() {
        for kind in [Kind::Glyphs, Kind::Images, Kind::Shadows, Kind::Gpu] {
            assert!(super::gives_gpu_back(kind, 1), "{kind:?}");
            assert!(!super::gives_gpu_back(kind, 0), "{kind:?} gave nothing");
        }
        assert!(!super::gives_gpu_back(Kind::Js, 1 << 20));
        assert!(!super::gives_gpu_back(Kind::Styles, 1 << 20));
    }

    #[test]
    fn the_heaps_used_are_summed() {
        let json = r#"{"engine":"v8","worlds":[{"world":1,"label":"page","heap":{"total":900,"used":600,"limit":5},"spaces":[{"name":"old","used":500},{"name":"new","used":100}]},{"world":2,"heap" : {"used" : 40,"total":50}}]}"#;
        assert_eq!(super::heap_used(json), 640);
        assert_eq!(super::heap_used("{}"), 0);
        assert_eq!(super::heap_used(r#"{"used":7,"heap":{"used":"x"}}"#), 0);
        assert_eq!(super::heap_used(r#"{"heap":7,"heap":{"total":1}}"#), 0);
    }
}
