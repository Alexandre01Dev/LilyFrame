//! `hyphens: auto` (CSS Text 3 §6.1): the places a word may be hyphenated, written in the text as soft hyphens, which the
//! core breaks at. They are the platform's, as Chromium's: CoreFoundation's on macOS (`hyphenation_mac`), none elsewhere.

/// `text` with a soft hyphen at each place its words may be hyphenated in `language`; None when it has none.
#[cfg(not(target_os = "macos"))]
pub(crate) fn soft_hyphens(_text: &str, _language: &str) -> Option<String> {
    None
}

/// `text` with a soft hyphen at each place its words may be hyphenated in `language`; None when it has none. A word is
/// as Blink takes it (`platform/text/hyphenation.cc`): five letters at least, two before and after each hyphen, none
/// with a soft hyphen of its own, and in English none that starts with a capital.
#[cfg(target_os = "macos")]
pub(crate) fn soft_hyphens(text: &str, language: &str) -> Option<String> {
    const LEAST: usize = 5;
    if language.is_empty() || text.len() < LEAST {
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
                if word.len() < LEAST || word.contains('\u{AD}') || english && word.starts_with(|c: char| c.is_uppercase()) {
                    continue;
                }
                for place in mac::places(word, language).iter() {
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
        const BEFORE: isize = 2;
        const AFTER: isize = 2;
        let text = string(word);
        if text.is_null() {
            return Vec::new();
        }
        let length = word.encode_utf16().count() as isize;
        let mut found = Vec::new();
        let mut before = length - AFTER + 1;
        while length >= 5 && before > BEFORE {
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
