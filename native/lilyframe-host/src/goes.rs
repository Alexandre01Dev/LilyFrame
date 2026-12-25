//! Who may send which page elsewhere: an iframe's page itself, those within it, the pages around it (HTML's "allowed to
//! navigate" and its sandbox flags, as Chromium 152 answers: test/fixtures/frame-goes/chromium.json); what is asked, on its
//! way there; and the history they share.

use crate::frames::Sandboxed;
use lilyframe_compiler::node::Sandbox;

/// The page a page asks to send elsewhere, from where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whom {
    /// Itself, or one within it.
    Within,
    /// The window's page.
    Top,
    /// Another: one around it that is not the window's, or one within such a one.
    Other,
}

/// What a page that asks is, for the page it names.
pub(crate) struct Asks<'a> {
    pub origin: &'a str,
    pub sandboxed: Sandboxed,
    /// The user just clicked or typed in it (HTML's transient activation), or did since it is there (its sticky one).
    pub gesture: bool,
    pub ever: bool,
}

/// Whether `by` may send `whom` to `to` (its origin). `origins`: the origin of the page to send, then those of the pages
/// around that one. "" is an opaque origin, which is no other's.
pub(crate) fn may_go(by: &Asks, whom: Whom, origins: &[&str], to: &str) -> bool {
    match whom {
        Whom::Within => true,
        // (A sandbox keeps its page from every page that is not within it but the window's, which its own words let go.)
        Whom::Top if by.sandboxed.kept != 0 => match by.sandboxed.kept & Sandbox::TOP {
            1 => true,
            2 => by.gesture,
            _ => false,
        },
        Whom::Other if by.sandboxed.kept != 0 => false,
        _ if origins.iter().any(|o| same(by.origin, o)) => true,
        // An iframe of another site sends the window elsewhere once the user has touched it, or to where the window is.
        Whom::Top => by.ever || origins.first().is_some_and(|top| same(to, top)),
        Whom::Other => false,
    }
}

/// Whether two serialized origins are the same: never an opaque one ("" or "null").
pub(crate) fn same(a: &str, b: &str) -> bool {
    a == b && !matches!(a, "" | "null")
}

/// A page asked to go elsewhere: where, and who asks. The page asked keeps its document until the new one is there.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Go {
    /// The address, whole. Unread for what the page around wrote on the iframe itself (`record`).
    pub url: String,
    pub record: bool,
    /// No step of the history is made for it (`location.replace`, a page not loaded yet), or it is one of the history's,
    /// which it is already at (`Joint::go`).
    pub replace: bool,
    pub step: bool,
    pub reload: bool,
    /// A form's body posted: its type, and its bytes in base64.
    pub post: Option<(String, String)>,
    /// Come by a form's body, which the history does not keep: it is not sent again (`Joint::posted`).
    pub posted: bool,
    /// On the user's gesture.
    pub user: bool,
    /// What the document that asks lets say of its address, by the link's or the form's own word or its page's as it asked
    /// (`electron::page_word`); empty: what its answer said. Unread for a `record`, whose iframe says it.
    pub policy: String,
    /// The document that asks: who it asks the main process as, and its origin ("": opaque).
    pub asker: crate::electron::Asker,
    pub origin: String,
    /// Whether that is the page that goes: its own `beforeunload` was told already.
    pub own: bool,
    /// The app let it go already (`electron::may_go`).
    pub told: bool,
    /// The page that goes was still being read as it said so: it never loads.
    pub unread: bool,
}

/// A page asked to go on its way to that one, handed from page to page at their frames' turn, as a message is
/// (`frames::Far`): `up` pages out yet, then in by the iframes of these serials.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Routed {
    pub up: usize,
    pub down: Vec<u64>,
    pub go: Go,
}

/// The steps the pages of a window took, its iframes' among them, in the order they took them: HTML's joint session
/// history, `history.length` and `history.go` of each. Only since the window's page is there: those of the pages before it
/// are the main process's.
#[derive(Default)]
pub(crate) struct Joint {
    /// Who took each step (an iframe's serial, 0 for the window's page), and how many of them are behind.
    steps: Vec<u64>,
    at: usize,
    own: std::collections::HashMap<u64, Own>,
    /// What `go` left for each to do at its next turn.
    pub(crate) moves: Vec<(u64, Move)>,
    documents: u64,
}

/// One page's own part of it: where it was, and at which of those it is.
#[derive(Default)]
struct Own {
    entries: Vec<Entry>,
    at: usize,
}

#[derive(Clone, Default)]
struct Entry {
    /// The document it was shown in: entries of the same are gone through without loading anything.
    document: u64,
    go: Go,
}

/// A page's move through the history: within its document, so many entries further; or to another document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Move {
    Within(i32),
    To(Go),
}

/// The longest address an iframe goes to and the history keeps, as Chromium's (`url::kMaxURLChars`): 2 MB.
pub(crate) const MOST_ADDRESS: usize = 2 << 20;
/// What the addresses of a window's history take at most, together: past it, the steps the furthest behind are let go of.
/// (49 steps of whatever length a page gave `pushState`, or of the `data:` its iframe was sent to, were all held: 100 MB
/// at 2 MB each.)
const MOST_ADDRESSES: usize = 8 << 20;

impl Joint {
    /// The most steps kept, as Chromium's (kMaxSessionHistoryEntries, 50, the first page one of them).
    const MOST: usize = 49;

    pub fn knows(&self, who: u64) -> bool {
        self.own.get(&who).is_some_and(|o| !o.entries.is_empty())
    }

    /// Whether the document page `who` shows came by a form's body: asked for again, by a step back or a reload, that would
    /// be sent once more, a payment perhaps. A browser asks its user first, which nothing here does yet: it is not.
    pub fn posted(&self, who: u64) -> bool {
        self.own.get(&who).and_then(|o| o.entries.get(o.at)).is_some_and(|e| e.go.posted)
    }

    /// `history.length`.
    pub fn length(&self) -> usize {
        self.steps.len() + 1
    }

    /// Page `who` shows another document, `go`: a step of the history, but for its first one, and one that replaces what it
    /// was at or goes to one of its entries.
    pub fn shows(&mut self, who: u64, go: Go) {
        self.documents += 1;
        let entry = Entry { document: self.documents, go: Go { step: true, replace: true, reload: false, own: false, ..go.clone() } };
        let own = self.own.entry(who).or_default();
        if own.entries.is_empty() {
            own.entries.push(entry);
        } else if go.replace || go.step {
            own.entries[own.at] = entry;
        } else {
            self.push(who, entry);
        }
        self.trim(go.url.len());
    }

    /// Page `who` changed its own address without another document (a fragment, `pushState`).
    pub fn wrote(&mut self, who: u64, url: &str, replace: bool) {
        let own = self.own.entry(who).or_default();
        if own.entries.is_empty() {
            own.entries.push(Entry::default());
        }
        // (Loaded again one day, it is asked for at that address, by itself; a fragment's is still the form's page.)
        let was = own.entries[own.at].clone();
        // (One too long is the page's own to read; here it stays at the address it had.)
        let url = if url.len() > MOST_ADDRESS { was.go.url.as_str() } else { url };
        let posted = was.go.posted && url.split('#').next() == was.go.url.split('#').next();
        let entry = Entry { document: was.document, go: Go { url: url.to_owned(), record: false, step: true, replace: true, posted, ..was.go } };
        let long = entry.go.url.len();
        if replace {
            own.entries[own.at] = entry;
        } else {
            self.push(who, entry);
        }
        self.trim(long);
    }

    /// Page `who` is gone, its iframe with it: its steps still count, and go nowhere.
    pub fn forget(&mut self, who: u64) {
        self.own.remove(&who);
    }

    fn push(&mut self, who: u64, entry: Entry) {
        while self.steps.len() > self.at {
            self.drop_last();
        }
        let own = self.own.entry(who).or_default();
        own.entries.truncate(own.at + 1);
        own.entries.push(entry);
        own.at = own.entries.len() - 1;
        self.steps.push(who);
        self.at += 1;
    }

    /// Lets go of the steps past the most of them, and past the most their addresses take together, once one of `long`
    /// bytes came: the furthest behind, then, for a page that wrote on those it went back over, the furthest ahead.
    fn trim(&mut self, long: usize) {
        let heavy = |j: &Self| {
            let of = |o: &Own| o.entries.iter().map(|e| e.go.url.len()).sum::<usize>();
            j.own.values().filter(|o| o.entries.len() > 1).map(of).sum::<usize>() > MOST_ADDRESSES
        };
        // (So many short ones take less in all: nothing is counted for them.)
        while self.steps.len() > Self::MOST || (long > MOST_ADDRESSES / (Self::MOST + 1) && !self.steps.is_empty() && heavy(self)) {
            if self.at == 0 {
                self.drop_last();
                continue;
            }
            let first = self.steps.remove(0);
            self.at -= 1;
            if let Some(own) = self.own.get_mut(&first).filter(|o| o.entries.len() > 1) {
                own.entries.remove(0);
                own.at = own.at.saturating_sub(1);
            }
        }
    }

    /// The last step, ahead of where the window is, let go of with its entry.
    fn drop_last(&mut self) {
        if let Some(own) = self.steps.pop().and_then(|who| self.own.get_mut(&who)).filter(|o| o.entries.len() > o.at + 1) {
            own.entries.pop();
        }
    }

    /// `history.go(delta)`: each page's part of it is its next turn's (`moves`). Nothing past either end, nor, for a page
    /// its sandbox keeps from the window's (`only`), where another page would move.
    pub fn go(&mut self, delta: i32, only: Option<u64>) {
        let to = self.at as i64 + i64::from(delta);
        if delta == 0 || to < 0 || to > self.steps.len() as i64 {
            return;
        }
        let to = to as usize;
        let mut by: Vec<(u64, i32)> = Vec::new();
        for &who in &self.steps[to.min(self.at)..to.max(self.at)] {
            match by.iter_mut().find(|(w, _)| *w == who) {
                Some((_, n)) => *n += delta.signum(),
                None => by.push((who, delta.signum())),
            }
        }
        if only.is_some_and(|own| by.iter().any(|(who, _)| *who != own)) {
            return;
        }
        self.at = to;
        for (who, n) in by {
            let Some(own) = self.own.get_mut(&who) else { continue };
            let now = (own.at as i64 + i64::from(n)).clamp(0, own.entries.len() as i64 - 1) as usize;
            let (was, entry) = (own.entries[own.at].document, own.entries[now].clone());
            own.at = now;
            self.moves.retain(|(w, m)| *w != who || matches!(m, Move::Within(_)));
            self.moves.push((who, if entry.document == was { Move::Within(n) } else { Move::To(entry.go) }));
        }
    }

    /// What page `who` has to do of it, taken.
    pub fn take(&mut self, who: u64, within: bool) -> Vec<Move> {
        let (mine, others) = std::mem::take(&mut self.moves).into_iter().partition(|(w, m)| *w == who && matches!(m, Move::Within(_)) == within);
        self.moves = others;
        let mine: Vec<(u64, Move)> = mine;
        mine.into_iter().map(|(_, m)| m).collect()
    }
}

/// The address a `<meta http-equiv=refresh>`'s `content` sends its page to, and after how many seconds (HTML's shared
/// declarative refresh steps): None for no time at its start; an empty address is the page's own.
pub(crate) fn refresh_of(content: &str) -> Option<(f64, String)> {
    let s = content.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 && !s.starts_with('.') {
        return None;
    }
    let seconds = s[..digits].parse::<f64>().unwrap_or(0.0);
    let rest = s[digits..].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let after = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
    if after.is_empty() {
        return Some((seconds, String::new()));
    }
    if !after.starts_with([';', ',']) && after.len() == rest.len() {
        return None;
    }
    let url = after.strip_prefix([';', ',']).unwrap_or(after).trim_start_matches(|c: char| c.is_ascii_whitespace());
    let blank = |s: &str| s.trim_start_matches(|c: char| c.is_ascii_whitespace()).to_owned();
    let url = match url.get(..3).filter(|u| u.eq_ignore_ascii_case("url")).and_then(|_| blank(&url[3..]).strip_prefix('=').map(blank)) {
        Some(named) => named,
        None => url.to_owned(),
    };
    let url = match url.chars().next() {
        Some(quote @ ('"' | '\'')) => url[1..].split(quote).next().unwrap_or("").to_owned(),
        _ => url,
    };
    Some((seconds, url.trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "https://a.test";
    const B: &str = "https://b.test";

    fn asks(origin: &str, kept: u8) -> Asks<'_> {
        Asks { origin, sandboxed: Sandboxed { kept, ..Default::default() }, gesture: false, ever: false }
    }

    #[test]
    fn a_page_sends_itself_and_those_within_it_wherever_it_is() {
        for (origin, kept) in [(A, 0), (B, 0), ("", Sandbox::TOP | Sandbox::NO_FORMS)] {
            assert!(may_go(&asks(origin, kept), Whom::Within, &[B, A], B));
        }
    }

    #[test]
    fn an_iframe_sends_the_window_only_with_the_right_to() {
        // Of its site: yes. Of another: once the user touched it, or to the window's own site.
        assert!(may_go(&asks(A, 0), Whom::Top, &[A], B));
        assert!(!may_go(&asks(B, 0), Whom::Top, &[A], B));
        assert!(may_go(&asks(B, 0), Whom::Top, &[A], A));
        assert!(may_go(&Asks { ever: true, ..asks(B, 0) }, Whom::Top, &[A], B));
        // No origin is no other's, the window's neither when it has none itself.
        for (own, top) in [("", ""), ("null", "null"), ("", "null")] {
            assert!(!may_go(&asks(own, 0), Whom::Top, &[top], top), "{own:?} {top:?}");
        }
    }

    #[test]
    fn a_sandbox_says_it_whatever_the_origin() {
        let top = |kept: u8, gesture: bool| may_go(&Asks { gesture, ever: gesture, ..asks(A, kept) }, Whom::Top, &[A], A);
        assert_eq!([top(3, false), top(3, true)], [false; 2]);
        assert_eq!([top(2, false), top(2, true)], [false, true]);
        assert_eq!([top(1, false), top(1, true)], [true; 2]);
        // (One of its page's site in a sandbox does not send the pages between it and the window, its neighbours neither.)
        assert!(!may_go(&asks(A, 1), Whom::Other, &[A, A], A));
    }

    #[test]
    fn one_around_or_beside_it_goes_by_its_site_or_that_of_a_page_around_it() {
        assert!(may_go(&asks(A, 0), Whom::Other, &[A, B], B));
        assert!(may_go(&asks(A, 0), Whom::Other, &[B, A], B), "a page around it is of its site");
        assert!(!may_go(&asks(A, 0), Whom::Other, &[B, B], A));
        assert!(!may_go(&Asks { ever: true, gesture: true, ..asks(A, 0) }, Whom::Other, &[B, B], A), "a gesture is for the window's only");
    }

    fn to(url: &str) -> Go {
        Go { url: url.into(), ..Default::default() }
    }

    #[test]
    fn the_steps_of_a_page_and_its_iframes_are_one_history() {
        let mut j = Joint::default();
        for who in [0, 1, 2] {
            j.shows(who, to("first"));
        }
        assert_eq!(j.length(), 1, "a first document is no step");
        j.shows(1, to("b"));
        j.wrote(0, "top#x", false);
        j.shows(1, to("c"));
        j.shows(2, Go { replace: true, ..to("second") });
        assert_eq!(j.length(), 4);
        j.go(-1, None);
        let back = j.take(1, false);
        assert!(matches!(&back[..], [Move::To(go)] if go.url == "b" && go.step && go.replace), "{back:?}");
        j.go(-2, None);
        assert_eq!(j.take(0, true), [Move::Within(-1)]);
        assert!(matches!(&j.take(1, false)[..], [Move::To(go)] if go.url == "first"));
        j.go(-1, None);
        j.go(4, None);
        assert!(j.moves.is_empty(), "nothing past either end");
        j.go(2, Some(1));
        assert!(j.moves.is_empty(), "the window's page would move, which a sandbox keeps from it");
        // A step from there drops those ahead.
        j.shows(2, to("third"));
        assert_eq!(j.length(), 2);
        j.go(1, None);
        assert!(j.moves.is_empty());
    }

    #[test]
    fn a_history_holds_a_few_megabytes_of_addresses_at_most() {
        let held = |j: &Joint| j.own.values().flat_map(|o| &o.entries).map(|e| e.go.url.len()).sum::<usize>();
        let long = |n: usize| "a".repeat(n);
        let mut j = Joint::default();
        j.shows(0, to("page"));
        for _ in 0..Joint::MOST {
            j.wrote(0, &long(MOST_ADDRESS), false);
        }
        assert!(held(&j) <= MOST_ADDRESSES && j.length() == 4, "{} bytes in {}", held(&j), j.length());
        j.go(-3, None);
        assert_eq!(j.take(0, true), [Move::Within(-3)], "the last ones are there");
        // Those gone back over, a long one written on each.
        let mut j = Joint::default();
        j.shows(0, to("page"));
        for _ in 0..10 {
            j.wrote(0, "short", false);
        }
        j.go(-10, None);
        for _ in 0..10 {
            j.go(1, None);
            j.wrote(0, &long(MOST_ADDRESS), true);
        }
        assert!(held(&j) <= MOST_ADDRESSES, "{}", held(&j));
        // Another page's documents, with it: one history.
        j.shows(1, to("first"));
        for _ in 0..9 {
            j.shows(1, to(&long(MOST_ADDRESS)));
        }
        assert!(held(&j) <= MOST_ADDRESSES + MOST_ADDRESS, "{}", held(&j));
        // One too long: a step, at the address it had. Short ones: as many as ever.
        let mut j = Joint::default();
        j.shows(0, to("page"));
        j.wrote(0, &long(MOST_ADDRESS + 1), false);
        assert_eq!((j.length(), held(&j)), (2, 8));
        for _ in 0..60 {
            j.wrote(0, &long(4000), false);
        }
        assert_eq!(j.length(), Joint::MOST + 1);
        // An iframe's go with it, its steps still counted.
        j.shows(1, to("first"));
        j.shows(1, to("second"));
        let (had, length) = (held(&j), j.length());
        j.forget(1);
        assert_eq!((held(&j), j.length()), (had - 11, length));
        j.go(-1, None);
        assert!(j.moves.is_empty());
    }

    #[test]
    fn a_form_posted_is_known_for_one_wherever_its_page_goes() {
        let mut j = Joint::default();
        j.shows(1, to("form"));
        assert!(!j.posted(1));
        j.shows(1, Go { posted: true, ..to("sent") });
        assert!(j.posted(1));
        j.wrote(1, "sent#part", false);
        assert!(j.posted(1), "a fragment of it is the same page");
        j.wrote(1, "receipt", false);
        assert!(!j.posted(1), "an address of its own, which its script gave it");
        j.go(-1, None);
        assert!(j.posted(1));
        j.shows(1, to("after"));
        j.go(-1, None);
        let back = j.take(1, false);
        assert!(matches!(&back[..], [Move::To(go)] if go.posted && go.step && go.url == "sent#part"), "{back:?}");
    }

    #[test]
    fn a_history_keeps_its_last_fifty() {
        let mut j = Joint::default();
        j.shows(0, to("top"));
        j.shows(1, to("0"));
        for i in 1..=80 {
            j.shows(1, to(&i.to_string()));
        }
        assert_eq!(j.length(), 50);
        j.go(-49, None);
        assert!(matches!(&j.take(1, false)[..], [Move::To(go)] if go.url == "31"));
    }

    #[test]
    fn a_refresh_is_read_as_the_standard_says() {
        for (content, wanted) in [
            ("0;url=/end", Some((0.0, "/end"))),
            (" 3 ; URL = '/a b' x", Some((3.0, "/a b"))),
            ("5", Some((5.0, ""))),
            ("1.7, next", Some((1.0, "next"))),
            ("2 url=\"q\"", Some((2.0, "q"))),
            ("x;url=/end", None),
            ("", None),
            ("1x", None),
        ] {
            assert_eq!(refresh_of(content), wanted.map(|(s, u)| (s, u.to_owned())), "{content:?}");
        }
    }
}
