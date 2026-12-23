//! What of a page may stay on the disk once the page is gone, in the caches every page shares: its fonts decoded
//! (woff.rs, var_instance.rs), its scripts' compiled code and text (lilyframe-jsbridge's code_cache.rs). Nothing of a
//! page of a session that keeps nothing (`Page::private`), whose fonts go in a folder that goes with it, and nothing of
//! an answer that says `no-store`: each file by its own answer, as the main process says it (`answered`), one it says
//! nothing of being no page of the web's to keep, and a font a sheet or a document holds in a `data:` URL as that file
//! is (`fonts_of`). A page is known by its site's folder (`CompileOptions::site`'s root):
//! a process may have several, an iframe's among them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::RwLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// Its session keeps nothing: no shared cache is written for it, nor read.
    pub private: bool,
    /// Its own folder, removed with it.
    pub folder: Option<String>,
}

struct State {
    /// By root.
    pages: BTreeMap<String, Page>,
    /// What was said of an answer, by its address (the fragment aside) and by its file.
    answers: BTreeMap<String, bool>,
    /// The `data:` URLs of the fonts in files that may be kept.
    fonts: BTreeSet<AddressId>,
}

static STATE: RwLock<State> = RwLock::new(State { pages: BTreeMap::new(), answers: BTreeMap::new(), fonts: BTreeSet::new() });

fn state() -> std::sync::RwLockReadGuard<'static, State> {
    STATE.read().unwrap_or_else(|e| e.into_inner())
}

fn state_mut() -> std::sync::RwLockWriteGuard<'static, State> {
    STATE.write().unwrap_or_else(|e| e.into_inner())
}

/// What the page whose site's folder is `root` may leave.
pub fn set_page(root: &str, page: Page) {
    state_mut().pages.insert(root.to_owned(), page);
}

pub fn page(root: &str) -> Page {
    state().pages.get(root).cloned().unwrap_or_default()
}

fn key(address: &str) -> &str {
    address.split('#').next().unwrap_or_default().trim()
}

/// Whether the answer to `address`, kept in `file`, may be kept.
pub fn answered(address: &str, file: &str, may: bool) {
    let mut state = state_mut();
    // (Past them, what was said is forgotten: a page of the web then keeps nothing more of those.)
    if state.answers.len() >= 65536 {
        state.answers.clear();
    }
    state.answers.insert(key(address).to_owned(), may);
    state.answers.insert(crate::site::os_path(file).into_owned(), may);
}

/// What was said of the answer to an address; None when nothing was.
pub fn said(address: &str) -> Option<bool> {
    state().answers.get(key(address)).copied()
}

/// What was said of the answer kept in `file`.
pub fn said_of_file(file: &str) -> Option<bool> {
    state().answers.get(&*crate::site::os_path(file)).copied()
}

/// What tells a `data:` URL from another: its length and its hash (an address is the whole font).
pub type AddressId = (usize, u64);

pub fn address_id(address: &str) -> AddressId {
    let address = address.trim();
    (address.len(), crate::woff::fnv1a(address.as_bytes()))
}

/// The `text` of `file`, a sheet or a document, is read: the fonts its @font-face rules hold in `data:` URLs may be kept
/// when it may (`font_said`).
pub fn fonts_of(file: &str, text: &str) {
    if said_of_file(file) != Some(true) {
        return;
    }
    const RULE: &str = "@font-face";
    let mut from = 0;
    while let Some(at) = text[from..].find('@').map(|p| p + from) {
        from = at + 1;
        if !text.as_bytes()[at..].get(..RULE.len()).is_some_and(|name| name.eq_ignore_ascii_case(RULE.as_bytes())) {
            continue;
        }
        let end = text[at..].find('}').map_or(text.len(), |p| p + at);
        let fonts: Vec<_> = crate::site::data_addresses(&text[at..end]).iter().map(|address| address_id(address)).collect();
        let mut state = state_mut();
        if state.fonts.len() < 4096 {
            state.fonts.extend(fonts);
        }
        from = end;
    }
}

/// What was said of the font a `data:` URL holds, by the file that holds it (`fonts_of`); None when nothing was.
pub fn font_said(address: AddressId) -> Option<bool> {
    state().fonts.contains(&address).then_some(true)
}

/// The folder what is made of a font of the page at `root` is written in, `kept` being what was said of the answer that
/// brought it; None when it may be written nowhere. (A host that names no folder for its page and does not say it
/// private has the cache.)
pub fn font_folder(root: &str, kept: Option<bool>) -> Option<String> {
    let page = page(root);
    let kept = !page.private && kept.unwrap_or(!crate::site::is_web_page());
    let own = if kept { None } else { page.folder.as_deref().map(own_fonts) };
    own.or_else(|| if page.private { None } else { crate::woff::cache_folder() })
}

/// The folder for what is made of a font already decoded, or of the machine's: beside the first, else in the cache, but
/// in a process with a private page, whose own folder has it.
pub fn instance_folder(file: &str) -> Option<String> {
    let state = state();
    let own = |page: &Page| page.folder.as_deref().map(own_fonts);
    if let Some(folder) = state.pages.values().filter_map(own).find(|folder| Path::new(file).starts_with(folder)) {
        return Some(folder);
    }
    match state.pages.values().find(|page| page.private) {
        Some(page) => own(page),
        None => crate::woff::cache_folder(),
    }
}

fn own_fonts(folder: &str) -> String {
    Path::new(folder).join(".fonts").to_string_lossy().into_owned()
}
