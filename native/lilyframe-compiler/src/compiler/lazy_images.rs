//! The pictures of a page's `loading=lazy` images: asked for once the host says they are near the window, as Chromium 152
//! asks for them. Until then an image has the size its attributes and its style give it, or none, and nothing is drawn of
//! it: no broken mark, no alternative text.

use super::structure::DomChanges;
use super::{Compilation, CompiledPage};
use crate::html::ElementId;
use std::cell::RefCell;
use std::collections::HashSet;

/// What a page asked for of its images, over all its compilations (`CompileOptions::lazy_images`).
#[derive(Debug, Default)]
pub struct LazyImages {
    /// The images that came near (`CompiledPage::images_near`): lazy no more, whatever their source becomes, as Chromium
    /// has it (an `src` given to one far down the page since is asked for at once).
    near: RefCell<HashSet<ElementId>>,
    /// The sources that an image of the page asked for: another one of the same shows it wherever it is, at no request.
    sources: RefCell<HashSet<String>>,
}

impl Compilation {
    /// Whether an image waits to be near the window before its picture is asked for: `loading` is `lazy` (to the letter,
    /// whatever its case: " lazy" is not), in a page whose host tells which are near and that runs scripts (HTML: without
    /// them each is eager, that a page may not follow how far its reader went by what it is asked for). One of no address, or
    /// of an empty one, waits for nothing: it is broken at once, wherever it is.
    pub(crate) fn waits_to_be_near(&mut self, image: ElementId) -> bool {
        let Some(lazy) = self.options.lazy_images.clone() else { return false };
        let e = &self.dom[image];
        if e.tag != "img" || !e.attr("loading").is_some_and(|l| l.eq_ignore_ascii_case("lazy")) || lazy.near.borrow().contains(&image) {
            return false;
        }
        self.image_choice_from(image).0.is_some_and(|(source, _)| !source.trim().is_empty() && !lazy.sources.borrow().contains(&source))
    }

    /// Notes that an image's picture is asked for at `source` (`LazyImages::sources`). (Not a data: URL, which asks nothing
    /// of anyone and may be long: one is as far as its image, in Chromium too.)
    pub(super) fn note_asked(&self, source: &str) {
        let Some(lazy) = &self.options.lazy_images else { return };
        if !crate::site::is_data_url(source) && !lazy.sources.borrow().contains(source) {
            lazy.sources.borrow_mut().insert(source.to_owned());
        }
    }

    /// An image built with its picture not asked for (`waits_to_be_near`), or not (`waits` false).
    pub(super) fn note_waiting(&mut self, image: ElementId, waits: bool) {
        if waits {
            if self.waiting_images.insert(image) {
                self.waiting_revision += 1;
            }
        } else {
            self.waiting_images.remove(&image);
        }
    }

    /// Forgets an image whose element is gone (its id is another's next).
    pub(super) fn forget_image(&mut self, image: ElementId) {
        self.waiting_images.remove(&image);
        if let Some(lazy) = &self.options.lazy_images {
            lazy.near.borrow_mut().remove(&image);
        }
    }
}

impl CompiledPage {
    /// Whether its lazy images wait to be near the window (`CompileOptions::lazy_images`).
    pub fn lazy_images_wait(&self) -> bool {
        self.compilation.as_ref().is_some_and(|c| c.options.lazy_images.is_some())
    }

    /// The images built without their picture, which wait to be near the window (`images_near`), and a number that changes
    /// as one joins them.
    pub fn waiting_images(&self) -> Option<(&HashSet<ElementId>, u64)> {
        self.compilation.as_ref().map(|c| (&c.waiting_images, c.waiting_revision)).filter(|(w, _)| !w.is_empty())
    }

    /// Asks for the pictures of images that came near the window, now. Gives those asked for, of which nothing changes
    /// before their picture comes (`pictures_come`), then those whose picture is had already, to be shown (`images_near`):
    /// each looked at once, however many come near together.
    pub fn ask_near_images(&mut self, near: &[ElementId]) -> (Vec<ElementId>, Vec<ElementId>) {
        let (mut asked, mut had) = (Vec::new(), Vec::new());
        let Some(c) = self.compilation.as_deref_mut() else { return (asked, had) };
        let Some(lazy) = c.options.lazy_images.clone() else { return (asked, had) };
        let _late = crate::site::LatePictures::during(true);
        // (The folders on the way to them are asked of the system once, as while a page is compiled.)
        let _checking = crate::site::checking();
        // (The page holds its DOM between two compilations.)
        std::mem::swap(&mut c.dom, &mut self.dom);
        for &image in near {
            if !c.waiting_images.contains(&image) {
                continue;
            }
            // (`image_source` has none to give for an image that still waits.)
            let source = c.image_choice_from(image).0.map(|(source, _)| source);
            let says = c.referrer.of_element(&c.dom, image);
            let known = source.as_deref().is_none_or(|s| c.options.resolve_image.clone().is_some_and(|resolve| crate::site::saying(says, || resolve(s)).is_some()));
            if known || !crate::site::picture_coming() {
                had.push(image);
            } else {
                source.iter().for_each(|s| c.note_asked(s));
                c.waiting_images.remove(&image);
                lazy.near.borrow_mut().insert(image);
                c.note_coming(image);
                asked.push(image);
            }
        }
        std::mem::swap(&mut c.dom, &mut self.dom);
        (asked, had)
    }

    /// Asks for the pictures of images that came near the window: what `restructure` is to build again, those whose picture
    /// is had. One that is to come is among those awaited (`pictures_come`): nothing of it changes before.
    pub fn images_near(&mut self, near: &[ElementId]) -> DomChanges {
        let mut changes = DomChanges::default();
        let Some(c) = self.compilation.as_deref_mut() else { return changes };
        let Some(lazy) = c.options.lazy_images.clone() else { return changes };
        let _late = crate::site::LatePictures::during(true);
        // (The folders on the way to them are asked of the system once, as while a page is compiled.)
        let _checking = crate::site::checking();
        // (The page holds its DOM between two compilations.)
        std::mem::swap(&mut c.dom, &mut self.dom);
        for &image in near {
            if !c.waiting_images.remove(&image) {
                continue;
            }
            lazy.near.borrow_mut().insert(image);
            let Some(source) = c.image_source(image) else { continue };
            let says = c.referrer.of_element(&c.dom, image);
            let known = c.options.resolve_image.clone().is_some_and(|resolve| crate::site::saying(says, || resolve(&source)).is_some());
            if !known && crate::site::picture_coming() {
                c.note_coming(image);
            } else {
                changes.attributes.insert(image);
                changes.note_previous(image, super::structure::PICTURE, None);
            }
        }
        std::mem::swap(&mut c.dom, &mut self.dom);
        changes
    }
}
