//! Where a line may break in the scripts written without spaces between their words (UAX #14 class SA): Thai, Lao, Khmer
//! and Burmese. Only a dictionary tells: the platform's, as Chromium's comes from ICU: CoreFoundation's on macOS, none
//! elsewhere. The places are written in the text as zero-width spaces, which the core breaks at.

/// `text` with a zero-width space between the words of each run of such a script; None when nothing is to be added.
pub(crate) fn word_breaks(text: &str) -> Option<String> {
    // (The first byte of their characters: most texts stop here.)
    if !text.bytes().any(|byte| matches!(byte, 0xE0 | 0xE1)) {
        return None;
    }
    let mut out: Option<String> = None;
    let (mut written, mut run) = (0, None::<(usize, &'static str)>);
    let ends = text.char_indices().map(|(at, c)| (at, language(c))).chain([(text.len(), None)]);
    for (at, language) in ends {
        match run {
            Some((from, open)) if language != Some(open) => {
                for &place in platform::places(&text[from..at], open).iter() {
                    let out = out.get_or_insert_with(|| String::with_capacity(text.len() + 24));
                    out.push_str(&text[written..from + place]);
                    out.push('\u{200B}');
                    written = from + place;
                }
                run = language.map(|language| (at, language));
            }
            None => run = language.map(|language| (at, language)),
            _ => {}
        }
    }
    let mut out = out?;
    out.push_str(&text[written..]);
    Some(out)
}

/// The language whose dictionary has a character's words.
fn language(c: char) -> Option<&'static str> {
    Some(match c as u32 {
        0xE01..=0xE3A | 0xE40..=0xE4E => "th",
        0xE81..=0xEBD | 0xEC0..=0xECE | 0xEDC..=0xEDF => "lo",
        0x1000..=0x103F | 0x1050..=0x108F | 0x109A..=0x109F => "my",
        0x1780..=0x17D3 | 0x17D7 | 0x17DC..=0x17DD => "km",
        _ => return None,
    })
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub(super) fn places(_run: &str, _language: &str) -> std::rc::Rc<[usize]> {
        std::rc::Rc::from([])
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::rc::Rc;

    type Ref = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Range {
        location: isize,
        length: isize,
    }

    /// `kCFStringTokenizerUnitLineBreak`.
    const LINE_BREAKS: usize = 3;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCharacters(allocator: Ref, characters: *const u16, length: isize) -> Ref;
        fn CFLocaleCreate(allocator: Ref, identifier: Ref) -> Ref;
        fn CFStringTokenizerCreate(allocator: Ref, string: Ref, range: Range, options: usize, locale: Ref) -> Ref;
        fn CFStringTokenizerAdvanceToNextToken(tokenizer: Ref) -> usize;
        fn CFStringTokenizerGetCurrentTokenRange(tokenizer: Ref) -> Range;
        fn CFRelease(object: Ref);
    }

    /// The runs asked about, kept: a change builds its texts again.
    const KEPT: usize = 2048;

    thread_local! {
        static KNOWN: RefCell<HashMap<String, Rc<[usize]>>> = RefCell::default();
    }

    fn string(text: &str) -> Ref {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe { CFStringCreateWithCharacters(std::ptr::null(), units.as_ptr(), units.len() as isize) }
    }

    /// Where the words of `run` meet, in bytes from its start.
    pub(super) fn places(run: &str, language: &str) -> Rc<[usize]> {
        if let Some(places) = KNOWN.with_borrow(|known| known.get(run).cloned()) {
            return places;
        }
        let places: Rc<[usize]> = ask(run, language).into();
        KNOWN.with_borrow_mut(|known| {
            if known.len() >= KEPT {
                known.clear();
            }
            known.insert(run.to_string(), places.clone());
        });
        places
    }

    fn ask(run: &str, language: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let (text, name) = (string(run), string(language));
        if !text.is_null() && !name.is_null() {
            // Every character of these scripts is one unit of UTF-16 and three bytes of UTF-8.
            let length = run.encode_utf16().count() as isize;
            unsafe {
                let locale = CFLocaleCreate(std::ptr::null(), name);
                let whole = Range { location: 0, length };
                let tokenizer = CFStringTokenizerCreate(std::ptr::null(), text, whole, LINE_BREAKS, locale);
                if !tokenizer.is_null() {
                    while CFStringTokenizerAdvanceToNextToken(tokenizer) != 0 {
                        let word = CFStringTokenizerGetCurrentTokenRange(tokenizer);
                        let end = word.location.saturating_add(word.length);
                        if word.length <= 0 || end >= length {
                            break;
                        }
                        let place = end as usize * 3;
                        if run.is_char_boundary(place) && found.last().is_none_or(|&last| place > last) {
                            found.push(place);
                        }
                    }
                    CFRelease(tokenizer);
                }
                if !locale.is_null() {
                    CFRelease(locale);
                }
            }
        }
        for object in [text, name] {
            if !object.is_null() {
                unsafe { CFRelease(object) };
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::word_breaks;

    #[test]
    #[cfg(target_os = "macos")]
    fn words_of_a_script_without_spaces_are_parted() {
        // (As Chromium 152's `Intl.v8BreakIterator` parts them.)
        let parted = |text: &str| word_breaks(text).map(|text| text.replace('\u{200B}', "|"));
        assert_eq!(parted("ภาษาไทยเป็นภาษา").as_deref(), Some("ภาษา|ไทย|เป็น|ภาษา"));
        assert_eq!(parted("a ພາສາລາວ b").as_deref(), Some("a ພາສາ|ລາວ b"));
        assert_eq!(parted("ไทย"), None);
        assert_eq!(parted("漢字 and हिन्दी"), None);
    }
}
