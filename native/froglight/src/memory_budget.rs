//! FrogLight's stores lent to the memory budget (lilyframe-host's `memory`, on frog-memory): what each kind holds
//! and how it is given back, between two frames, on the loop's thread.
//!
//! - glyphs: the faces the last frames did not draw, given back at once (`EngineHost::release_unused_faces`);
//! - images: the fetched images' cache (`images::release_web_images`), then the textures no frame drew since the last
//!   began (`EngineHost::release_undrawn_images`);
//! - shadows: the shadow textures the last frame did not draw (`View::release_undrawn_shadows`);
//! - styles: nothing yet (the compilation reports no size);
//! - gpu: the layer targets the last frame did not use, and the engine's working set;
//! - js: a full collection of the page's world (`JsBridge::trim`), last.
//!
//! Past the soft limit only the script heap gives back. The GPU's stores (glyphs, image textures, shadows, targets)
//! wait until the budget itself is passed or the system is pressed: Direct3D 11's driver keeps the memory of textures
//! given back, and takes more to make them again (no `IDXGIDevice3::Trim` in the engine yet). So do the fetched
//! images' bytes: an `<img>` compiled again no longer finds its source once they are gone.

use std::cell::RefCell;

use lilyframe_host::memory::{Holder, Kind};

use crate::engine::Engine;
use crate::host::EngineHost;
use crate::js::JsBridge;
use crate::renderer::Renderer;

/// The loop's stores, lent for one update or one pass.
pub struct Hold<'h, 'e> {
    pub e: &'e Engine,
    pub host: &'h mut EngineHost<'e>,
    pub view: &'h mut lilyframe_host::view::View,
    pub renderer: &'h mut Renderer,
    /// (`heap_stats` asks the bridge, which takes it mutably.)
    pub world: RefCell<Option<&'h mut JsBridge>>,
}

impl Holder for Hold<'_, '_> {
    fn usage(&self, kind: Kind) -> u64 {
        match kind {
            Kind::Glyphs => self.host.glyph_bytes(),
            Kind::Images => lilyframe_host::images::web_images_bytes() + self.host.images.texture_bytes as u64,
            Kind::Shadows => self.view.shadow_textures_held().1 * 4,
            Kind::Styles => 0,
            Kind::Gpu => self.renderer.target_stats().1 as u64,
            Kind::Js => self.world.borrow_mut().as_mut().and_then(|w| w.heap_stats()).map_or(0, |j| heap_used(&j)),
        }
    }

    fn release(&mut self, kind: Kind, max: u64, pressed: bool) -> u64 {
        // What lives on the GPU is given back only when pressed (past the budget, the system's pressure): under it,
        // Direct3D 11's driver kept what was given back and took more to make it again (scalpel at 160 MB: 42 -> 64 MB of
        // write-combined memory, private bytes as much higher than without a budget).
        match kind {
            Kind::Glyphs | Kind::Images | Kind::Shadows | Kind::Gpu if !pressed => 0,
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
                    && let Some(trim_ws) = self.e.optional.engine_trim_working_set
                {
                    // SAFETY: the engine's export, called between frames on its thread, as the idle trim does.
                    unsafe { trim_ws() };
                }
                gone_bytes as u64
            }
            Kind::Js => {
                let before = self.usage(Kind::Js);
                if let Some(w) = self.world.get_mut().as_mut() {
                    w.trim();
                }
                before.saturating_sub(self.usage(Kind::Js))
            }
        }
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
    #[test]
    fn the_heaps_used_are_summed() {
        let json = r#"{"engine":"v8","worlds":[{"world":1,"label":"page","heap":{"total":900,"used":600,"limit":5},"spaces":[{"name":"old","used":500},{"name":"new","used":100}]},{"world":2,"heap" : {"used" : 40,"total":50}}]}"#;
        assert_eq!(super::heap_used(json), 640);
        assert_eq!(super::heap_used("{}"), 0);
        assert_eq!(super::heap_used(r#"{"used":7,"heap":{"used":"x"}}"#), 0);
        assert_eq!(super::heap_used(r#"{"heap":7,"heap":{"total":1}}"#), 0);
    }
}
