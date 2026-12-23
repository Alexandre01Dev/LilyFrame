//! A view shown before its page's pictures (`electron::show_before_pictures`): the elements built without one built
//! again once it has come, several at a time, as a browser shows a page and then its pictures.

use super::View;
use std::time::{Duration, Instant};

/// The least time between two parts of a page's pictures brought in: those that come meanwhile are brought together.
const PICTURES_EVERY: Duration = Duration::from_millis(50);
/// The most time between two.
const PICTURES_LATEST: Duration = Duration::from_secs(1);
/// How long the first of a page's fonts to come waits for the others: each brought in lays out its texts again.
const FONTS_TOGETHER: Duration = Duration::from_millis(150);
/// How long a text whose font is to come is not seen (CSS Fonts 4, the block period).
const TEXTS_UNSEEN: Duration = Duration::from_secs(3);

impl View {
    /// When pictures that have come since the page was built without them are brought in (`bring_in_pictures`); None when
    /// none has. An answer that comes wakes the host's loop (`plugins::wake`), which looks here.
    pub(crate) fn pictures_at(&self) -> Option<Instant> {
        let come = self.pictures_seen != crate::electron::pictures_come();
        let pictures = (come && (self.media_coming || self.page.live().is_some_and(crate::live::LiveStates::awaits_pictures))).then_some(self.pictures_next);
        // (Or when the texts whose font is late are to be seen without it.)
        let texts = lilyframe_compiler::site::late_fonts().filter(|_| !self.late_texts_shown).map(|(_, since)| since + TEXTS_UNSEEN);
        [pictures, texts].into_iter().flatten().min()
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
        let late = lilyframe_compiler::site::late_fonts();
        let bring = late.as_ref().is_some_and(|(fonts, _)| self.brings_fonts(fonts, started));
        if bring {
            lilyframe_compiler::site::fonts_came(&crate::electron::picture_come);
        }
        let show = !self.late_texts_shown && late.as_ref().is_some_and(|(_, since)| started >= *since + TEXTS_UNSEEN);
        if show {
            self.late_texts_shown = true;
            lilyframe_compiler::site::show_late_texts();
        }
        let come = |address: &str| match &late {
            Some((fonts, _)) if fonts.iter().any(|a| a == address) => show || bring && crate::electron::picture_come(address),
            _ => crate::electron::picture_come(address),
        };
        let Some(live) = self.page.live_mut() else { return };
        let shown = live.bring_in_pictures(&come);
        if self.show_pictures(shown) {
            self.pictures_next = Instant::now() + (started.elapsed() * 4).clamp(PICTURES_EVERY, PICTURES_LATEST);
        }
    }

    /// The page as its live part built it again with pictures that are had now; false when it did not change.
    pub(crate) fn show_pictures(&mut self, shown: Result<Option<crate::live::DomRestructured>, &'static str>) -> bool {
        match shown {
            Ok(None) => return false,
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
        true
    }

    /// Brings in the style sheets scripts added that have come since the page was made without them, before the scripts'
    /// next step (a link's `load` is told once its rules are there). Whether the page changed.
    pub(crate) fn bring_in_sheets(&mut self) -> bool {
        let Some(live) = self.page.live_mut().filter(|l| l.awaits_sheet(None)) else { return false };
        let change = match live.bring_in_sheets(&crate::electron::picture_come) {
            Ok(None) => return false,
            Ok(Some(change)) => self.rebase(&change),
            Err(why) => Err(why.into()),
        };
        if let Err(why) = change {
            if crate::trace::enabled() {
                eprintln!("trace: a style sheet that came not brought in ({why}): compiled again");
            }
            self.recompile_wanted = true;
        }
        true
    }

    /// Whether those of the page's late fonts that have come are brought in now: once all have, or the first has waited long
    /// enough for the others.
    fn brings_fonts(&mut self, late: &[String], now: Instant) -> bool {
        let here = late.iter().filter(|a| crate::electron::picture_come(a)).count();
        if here == 0 {
            return false;
        }
        let bring = here == late.len() || now.duration_since(*self.fonts_since.get_or_insert(now)) >= FONTS_TOGETHER;
        if bring {
            self.fonts_since = None;
        } else {
            // (Looked at again, whether another comes or not.)
            self.pictures_seen = self.pictures_seen.wrapping_sub(1);
        }
        bring
    }
}
