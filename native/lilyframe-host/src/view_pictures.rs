//! A view shown before its page's pictures (`electron::show_before_pictures`): the elements built without one built
//! again once it has come, several at a time, as a browser shows a page and then its pictures.

use super::View;
use std::time::{Duration, Instant};

/// The least time between two parts of a page's pictures brought in: those that come meanwhile are brought together.
const PICTURES_EVERY: Duration = Duration::from_millis(50);
/// The most time between two.
const PICTURES_LATEST: Duration = Duration::from_secs(1);

impl View {
    /// When pictures that have come since the page was built without them are brought in (`bring_in_pictures`); None when
    /// none has. An answer that comes wakes the host's loop (`plugins::wake`), which looks here.
    pub(crate) fn pictures_at(&self) -> Option<Instant> {
        let come = self.pictures_seen != crate::electron::pictures_come();
        (come && (self.media_coming || self.page.live().is_some_and(crate::live::LiveStates::awaits_pictures))).then_some(self.pictures_next)
    }

    /// Brings in the pictures that have come, before the frame's layout. The next part waits four times what this one
    /// took: a page of hundreds of pictures goes on answering its user while they come.
    pub(crate) fn bring_in_pictures(&mut self) {
        let started = Instant::now();
        if self.pictures_at().is_none_or(|at| started < at) {
            return;
        }
        // (Read before the answers are looked at: one that comes meanwhile is looked for again.)
        self.pictures_seen = crate::electron::pictures_come();
        // (An audio's or a video's: looked at again by this frame, `update_videos`.)
        self.media_coming = false;
        let Some(live) = self.page.live_mut() else { return };
        match live.bring_in_pictures(&crate::electron::picture_come) {
            Ok(None) => return,
            Ok(Some(crate::live::DomRestructured::InPlace(records))) => {
                let changed = self.page.patch_records(records);
                self.restyled(changed);
            }
            Ok(Some(crate::live::DomRestructured::Tree(change))) => {
                if let Err(e) = self.rebase(&change) {
                    eprintln!("froglight: the page's pictures cannot be shown in place ({e}); the page is compiled again");
                    self.recompile_wanted = true;
                }
            }
            Err(why) => {
                if crate::trace::enabled() {
                    eprintln!("trace: the page's pictures not brought in ({why}): compiled again");
                }
                self.recompile_wanted = true;
            }
        }
        self.pictures_next = Instant::now() + (started.elapsed() * 4).clamp(PICTURES_EVERY, PICTURES_LATEST);
    }
}
