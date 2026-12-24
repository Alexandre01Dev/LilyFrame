//! `hyphens: auto` (CSS Text 3 §6.1): the places a word may be hyphenated, written in the text as soft hyphens, which the
//! core breaks at. They are the platform's, as Chromium's: CoreFoundation's on macOS (`hyphenation_mac`), none elsewhere.

/// The least characters of a word that is hyphenated, and of its parts before and after a hyphen (`hyphenate-limit-chars`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Limits {
    word: usize,
    before: usize,
    after: usize,
}

/// `hyphenate-limit-chars` (CSS Text 4 §6.3.3): one to three numbers or `auto`, which is what Blink takes: five letters,
/// two before and two after. A third not given is the second's. None for anything else.
pub(crate) fn limits(value: &str) -> Option<Limits> {
    let mut given = [None; 3];
    let mut count = 0;
    for token in value.split_ascii_whitespace() {
        *given.get_mut(count)? = if token == "auto" { None } else { Some(token.parse::<usize>().ok().filter(|&n| n > 0)?) };
        count += 1;
    }
    let [word, before, after] = given;
    let after = if count == 2 { before } else { after };
    (count > 0).then(|| Limits { word: word.unwrap_or(5), before: before.unwrap_or(2), after: after.unwrap_or(2) })
}

/// A `hyphenate-character` (CSS Text 4 §6.3.1): its string, or None for `auto`. None for anything else.
pub(crate) fn character(value: &str) -> Option<Option<String>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    let mut text = String::new();
    (value.starts_with(['"', '\'']) && crate::compiler::pseudo::read_string(value, 0, &mut text) >= value.len()).then_some(Some(text))
}

/// `text` with a soft hyphen at each place its words may be hyphenated in `language`; None when it has none.
#[cfg(not(target_os = "macos"))]
pub(crate) fn soft_hyphens(_text: &str, _language: &str, _limits: Limits) -> Option<String> {
    None
}

/// `text` with a soft hyphen at each place its words may be hyphenated in `language`; None when it has none. A word is
/// as Blink takes it (`platform/text/hyphenation.cc`): as long as `limits` says, as are its parts around each hyphen, none
/// with a soft hyphen of its own, and in English none that starts with a capital.
#[cfg(target_os = "macos")]
pub(crate) fn soft_hyphens(text: &str, language: &str, limits: Limits) -> Option<String> {
    if language.is_empty() || text.len() < limits.word {
        return None;
    }
    let english = language.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("en")) && matches!(language.as_bytes().get(2), None | Some(b'-'));
    let mut out: Option<String> = None;
    let mut written = 0;
    let mut start = None;
    let ends = text.char_indices().map(|(at, c)| (at, Some(c))).chain([(text.len(), None)]);
    for (at, character) in ends {
        let letter = character.is_some_and(|c| c.is_alphabetic() || c == '\u{AD}' || ('\u{300}'..='\u{36F}').contains(&c));
        match (letter, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                start = None;
                let word = &text[from..at];
                if word.len() < limits.word || word.contains('\u{AD}') || english && word.starts_with(|c: char| c.is_uppercase()) {
                    continue;
                }
                let long = |part: &str, least: usize| part.len() >= least && (part.is_ascii() || part.encode_utf16().count() >= least);
                if !long(word, limits.word) {
                    continue;
                }
                for &place in mac::places(word, language).iter() {
                    if !long(&word[..place], limits.before) || !long(&word[place..], limits.after) {
                        continue;
                    }
                    let out = out.get_or_insert_with(|| String::with_capacity(text.len() + 16));
                    out.push_str(&text[written..from + place]);
                    out.push('\u{AD}');
                    written = from + place;
                }
            }
            _ => {}
        }
    }
    let mut out = out?;
    out.push_str(&text[written..]);
    Some(out)
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::rc::Rc;

    type Ref = *const c_void;

    #[repr(C)]
    struct Range {
        location: isize,
        length: isize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCharacters(allocator: Ref, characters: *const u16, length: isize) -> Ref;
        fn CFLocaleCreate(allocator: Ref, identifier: Ref) -> Ref;
        fn CFStringIsHyphenationAvailableForLocale(locale: Ref) -> u8;
        fn CFStringGetHyphenationLocationBeforeIndex(string: Ref, location: isize, limits: Range, options: usize, locale: Ref, character: *mut u32) -> isize;
        fn CFRelease(object: Ref);
    }

    /// The words asked about, kept: a page's text repeats them, and a change builds its texts again.
    const KEPT: usize = 4096;

    #[derive(Default)]
    struct Known {
        /// A language's locale, null when macOS has no hyphenation for it (kept for the life of the thread).
        locales: HashMap<String, Ref>,
        words: HashMap<(Ref, String), Rc<[usize]>>,
    }

    thread_local! {
        static KNOWN: RefCell<Known> = RefCell::default();
    }

    fn string(text: &str) -> Ref {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe { CFStringCreateWithCharacters(std::ptr::null(), units.as_ptr(), units.len() as isize) }
    }

    fn locale(language: &str) -> Ref {
        let name = string(language);
        if name.is_null() {
            return std::ptr::null();
        }
        unsafe {
            let locale = CFLocaleCreate(std::ptr::null(), name);
            CFRelease(name);
            if !locale.is_null() && CFStringIsHyphenationAvailableForLocale(locale) == 0 {
                CFRelease(locale);
                return std::ptr::null();
            }
            locale
        }
    }

    /// Where `word` may be hyphenated, in bytes from its start.
    pub(super) fn places(word: &str, language: &str) -> Rc<[usize]> {
        KNOWN.with_borrow_mut(|known| {
            let locale = match known.locales.get(language) {
                Some(&locale) => locale,
                None => *known.locales.entry(language.to_string()).or_insert_with(|| locale(language)),
            };
            if locale.is_null() {
                return Rc::from([]);
            }
            let key = (locale, word.to_string());
            if let Some(places) = known.words.get(&key) {
                return places.clone();
            }
            let places: Rc<[usize]> = ask(word, locale).into();
            if known.words.len() >= KEPT {
                known.words.clear();
            }
            known.words.insert(key, places.clone());
            places
        })
    }

    fn ask(word: &str, locale: Ref) -> Vec<usize> {
        const BEFORE: isize = 1;
        const AFTER: isize = 1;
        let text = string(word);
        if text.is_null() {
            return Vec::new();
        }
        let length = word.encode_utf16().count() as isize;
        let mut found = Vec::new();
        let mut before = length - AFTER + 1;
        while before > BEFORE {
            let range = Range { location: 0, length };
            let place = unsafe { CFStringGetHyphenationLocationBeforeIndex(text, before, range, 0, locale, std::ptr::null_mut()) };
            if place < BEFORE || place >= before {
                break;
            }
            found.push(place as usize);
            before = place;
        }
        unsafe { CFRelease(text) };
        found.reverse();
        // From UTF-16 units to bytes.
        let (mut units, mut next) = (0, found.into_iter().peekable());
        let mut places = Vec::new();
        for (at, character) in word.char_indices() {
            if next.next_if(|&place| place <= units).is_some() {
                places.push(at);
            }
            units += character.len_utf16();
        }
        places
    }
}
