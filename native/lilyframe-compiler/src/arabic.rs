//! Arabic letters in their contextual forms (Unicode's Arabic joining, ArabicShaping.txt; the C# `ArabicShaping`,
//! 365e63fc): each letter of a word as it joins its neighbours, isolated, final, initial or medial, as the presentation
//! forms the platform's fonts hold (Arabic Presentation Forms-A and -B, which Arial, Times New Roman, Tahoma and Segoe UI
//! map to the glyphs their GSUB substitutes), and lam with alef as their ligature. A text leaf is laid out and drawn a
//! character at a time; with the forms in it, its letters join as a shaper joins them. Still in logical order: the visual
//! order is the bidi algorithm's.

use std::borrow::Cow;

/// A letter's forms: isolated, final, initial, medial ('\0' where a right-joining letter has none).
fn forms(c: char) -> Option<(char, char, char, char)> {
    Some(match c {
        'ء' => ('ﺀ', '\0', '\0', '\0'),
        'آ' => ('ﺁ', 'ﺂ', '\0', '\0'),
        'أ' => ('ﺃ', 'ﺄ', '\0', '\0'),
        'ؤ' => ('ﺅ', 'ﺆ', '\0', '\0'),
        'إ' => ('ﺇ', 'ﺈ', '\0', '\0'),
        'ئ' => ('ﺉ', 'ﺊ', 'ﺋ', 'ﺌ'),
        'ا' => ('ﺍ', 'ﺎ', '\0', '\0'),
        'ب' => ('ﺏ', 'ﺐ', 'ﺑ', 'ﺒ'),
        'ة' => ('ﺓ', 'ﺔ', '\0', '\0'),
        'ت' => ('ﺕ', 'ﺖ', 'ﺗ', 'ﺘ'),
        'ث' => ('ﺙ', 'ﺚ', 'ﺛ', 'ﺜ'),
        'ج' => ('ﺝ', 'ﺞ', 'ﺟ', 'ﺠ'),
        'ح' => ('ﺡ', 'ﺢ', 'ﺣ', 'ﺤ'),
        'خ' => ('ﺥ', 'ﺦ', 'ﺧ', 'ﺨ'),
        'د' => ('ﺩ', 'ﺪ', '\0', '\0'),
        'ذ' => ('ﺫ', 'ﺬ', '\0', '\0'),
        'ر' => ('ﺭ', 'ﺮ', '\0', '\0'),
        'ز' => ('ﺯ', 'ﺰ', '\0', '\0'),
        'س' => ('ﺱ', 'ﺲ', 'ﺳ', 'ﺴ'),
        'ش' => ('ﺵ', 'ﺶ', 'ﺷ', 'ﺸ'),
        'ص' => ('ﺹ', 'ﺺ', 'ﺻ', 'ﺼ'),
        'ض' => ('ﺽ', 'ﺾ', 'ﺿ', 'ﻀ'),
        'ط' => ('ﻁ', 'ﻂ', 'ﻃ', 'ﻄ'),
        'ظ' => ('ﻅ', 'ﻆ', 'ﻇ', 'ﻈ'),
        'ع' => ('ﻉ', 'ﻊ', 'ﻋ', 'ﻌ'),
        'غ' => ('ﻍ', 'ﻎ', 'ﻏ', 'ﻐ'),
        'ف' => ('ﻑ', 'ﻒ', 'ﻓ', 'ﻔ'),
        'ق' => ('ﻕ', 'ﻖ', 'ﻗ', 'ﻘ'),
        'ك' => ('ﻙ', 'ﻚ', 'ﻛ', 'ﻜ'),
        'ل' => ('ﻝ', 'ﻞ', 'ﻟ', 'ﻠ'),
        'م' => ('ﻡ', 'ﻢ', 'ﻣ', 'ﻤ'),
        'ن' => ('ﻥ', 'ﻦ', 'ﻧ', 'ﻨ'),
        'ه' => ('ﻩ', 'ﻪ', 'ﻫ', 'ﻬ'),
        'و' => ('ﻭ', 'ﻮ', '\0', '\0'),
        'ى' => ('ﻯ', 'ﻰ', '\0', '\0'),
        'ي' => ('ﻱ', 'ﻲ', 'ﻳ', 'ﻴ'),
        // Persian and Urdu letters (Presentation Forms-A).
        'ٱ' => ('ﭐ', 'ﭑ', '\0', '\0'),
        'ٹ' => ('ﭦ', 'ﭧ', 'ﭨ', 'ﭩ'),
        'پ' => ('ﭖ', 'ﭗ', 'ﭘ', 'ﭙ'),
        'چ' => ('ﭺ', 'ﭻ', 'ﭼ', 'ﭽ'),
        'ڈ' => ('ﮈ', 'ﮉ', '\0', '\0'),
        'ڑ' => ('ﮌ', 'ﮍ', '\0', '\0'),
        'ژ' => ('ﮊ', 'ﮋ', '\0', '\0'),
        'ک' => ('ﮎ', 'ﮏ', 'ﮐ', 'ﮑ'),
        'گ' => ('ﮒ', 'ﮓ', 'ﮔ', 'ﮕ'),
        'ں' => ('ﮞ', 'ﮟ', '\0', '\0'),
        'ھ' => ('ﮪ', 'ﮫ', 'ﮬ', 'ﮭ'),
        'ہ' => ('ﮦ', 'ﮧ', 'ﮨ', 'ﮩ'),
        'ی' => ('ﯼ', 'ﯽ', 'ﯾ', 'ﯿ'),
        'ے' => ('ﮮ', 'ﮯ', '\0', '\0'),
        _ => return None,
    })
}

/// Lam followed by an alef: the ligature, isolated and final.
fn lam_alef(alef: char) -> Option<(char, char)> {
    Some(match alef {
        'آ' => ('ﻵ', 'ﻶ'),
        'أ' => ('ﻷ', 'ﻸ'),
        'إ' => ('ﻹ', 'ﻺ'),
        'ا' => ('ﻻ', 'ﻼ'),
        _ => return None,
    })
}

/// Whether a text has Arabic letters to shape (the Arabic block).
pub fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// Marks over or under a letter, which neither join nor break a join (joining type T).
fn transparent(c: char) -> bool {
    matches!(c, '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06DC}' | '\u{06DF}'..='\u{06E4}' | '\u{06E7}' | '\u{06E8}' | '\u{06EA}'..='\u{06ED}')
}

/// A letter that joins the one after it: dual-joining, or join-causing (tatweel, zero width joiner).
fn joins_forward(c: char) -> bool {
    matches!(c, '\u{0640}' | '\u{200D}') || forms(c).is_some_and(|f| f.2 != '\0')
}

/// A letter that joins the one before it: dual- or right-joining, or join-causing.
fn joins_back(c: char) -> bool {
    matches!(c, '\u{0640}' | '\u{200D}') || forms(c).is_some_and(|f| f.1 != '\0')
}

/// A letter's form (of its isolated, final, initial and medial ones) between the letter before, when it joins forward
/// to it, and the letter after.
fn contextual_form((isolated, fin, initial, medial): (char, char, char, char), joins_before: bool, after: char) -> char {
    let joins_after = initial != '\0' && after != '\0' && joins_back(after);
    let back = joins_before && fin != '\0';
    match (back, joins_after) {
        (true, true) => medial,
        (true, false) => fin,
        (false, true) => initial,
        (false, false) => isolated,
    }
}

/// The text with its Arabic letters in their contextual forms (borrowed unchanged when it has none).
pub fn shape(text: &str) -> Cow<'_, str> {
    if !has_arabic(text) {
        return Cow::Borrowed(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut shaped = String::with_capacity(text.len());
    // The letter before, marks skipped: whether it joins forward.
    let mut before = '\0';
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if transparent(c) {
            shaped.push(c);
            i += 1;
            continue;
        }
        // The letter after, marks skipped.
        let mut next = i + 1;
        while next < chars.len() && transparent(chars[next]) {
            next += 1;
        }
        let after = chars.get(next).copied().unwrap_or('\0');
        let joins_before = before != '\0' && joins_forward(before);
        // Lam then alef: one ligature, final when the lam joins the letter before.
        if c == 'ل'
            && let Some((isolated, fin)) = lam_alef(after)
        {
            shaped.push(if joins_before { fin } else { isolated });
            // The marks between them kept, after the ligature.
            shaped.extend(&chars[i + 1..next]);
            // An alef: it does not join forward.
            before = after;
            i = next + 1;
            continue;
        }
        shaped.push(forms(c).map_or(c, |f| contextual_form(f, joins_before, after)));
        before = c;
        i += 1;
    }
    Cow::Owned(shaped)
}

/// The text with its Arabic letters in the forms they have where an override sets them left to right: HarfBuzz shapes a
/// script in its own direction, so each letter joins the ones on its two sides as they stand, the last one read first
/// (Chromium 152: `<bdo dir=ltr>` of alef and lam is the ligature, of lam and alef it is not).
pub fn shape_turned(text: &str) -> Cow<'_, str> {
    if !has_arabic(text) {
        return Cow::Borrowed(text);
    }
    match shape(&turned(text)) {
        Cow::Owned(shaped) => Cow::Owned(turned(&shaped)),
        Cow::Borrowed(_) => Cow::Borrowed(text),
    }
}

/// The text's letters the last one first, each with its marks after it.
fn turned(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut end = text.len();
    for (at, c) in text.char_indices().rev() {
        if !transparent(c) || at == 0 {
            out.push_str(&text[at..end]);
            end = at;
        }
    }
    out
}

/// Of each letter's form, all four of it (isolated, final, initial, medial) and which it is.
fn of_form(form: char) -> Option<([char; 4], usize)> {
    static FORMS: std::sync::OnceLock<std::collections::HashMap<char, ([char; 4], usize)>> = std::sync::OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        let letters = ('\u{0620}'..='\u{06FF}').filter_map(forms).map(|(isolated, fin, initial, medial)| [isolated, fin, initial, medial]);
        let ligatures = ['آ', 'أ', 'إ', 'ا'].into_iter().filter_map(lam_alef).map(|(isolated, fin)| [isolated, fin, '\0', '\0']);
        letters
            .chain(ligatures)
            .flat_map(|all| (0..4).filter(move |&at| all[at] != '\0').map(move |at| (all[at], (all, at))))
            .collect()
    });
    forms.get(&form).copied()
}

/// Two texts one after the other, each in its letters' forms alone, with those at their meeting joined: `None` when they do
/// not join there.
pub fn join(before: &str, after: &str) -> Option<(String, String)> {
    let (at, last) = before.char_indices().rev().find(|&(_, c)| !transparent(c))?;
    let (to, first) = after.char_indices().find(|&(_, c)| !transparent(c))?;
    let causes = |c: char| matches!(c, '\u{0640}' | '\u{200D}');
    // Isolated to initial and final to medial; isolated to final and initial to medial.
    let ahead = of_form(last).and_then(|(all, form)| all.get(form | 2).copied()).filter(|&c| c != '\0');
    let back = of_form(first).and_then(|(all, form)| all.get(form | 1).copied()).filter(|&c| c != '\0');
    if ahead.is_none() && !causes(last) || back.is_none() && !causes(first) {
        return None;
    }
    let with = |text: &str, at: usize, old: char, new: Option<char>| match new {
        Some(new) => format!("{}{new}{}", &text[..at], &text[at + old.len_utf8()..]),
        None => text.to_string(),
    };
    Some((with(before, at, last, ahead), with(after, to, first, back)))
}

#[cfg(test)]
mod tests {
    /// A word parted anywhere has the forms of the whole one, ligatures but those parted.
    #[test]
    fn texts_join_where_they_meet() {
        for word in ["مرحبا", "عليكم", "بَت", "پگی", "بـب"] {
            for at in word.char_indices().map(|(at, _)| at).skip(1) {
                let (before, after) = word.split_at(at);
                let (before, after) = (shape(before).into_owned(), shape(after).into_owned());
                let (before, after) = super::join(&before, &after).unwrap_or((before, after));
                assert_eq!(before + &after, shape(word), "{word} at {at}");
            }
        }
        // A letter in the middle joins on both sides, one after the other.
        let (first, middle) = super::join(&shape("ع"), &shape("ل")).unwrap();
        let (middle, last) = super::join(&middle, &shape("ي")).unwrap();
        assert_eq!(first + &middle + &last, shape("علي"));
        // Over no space, and not after a letter that joins none.
        assert_eq!(super::join("ﺏ ", "ﺏ"), None);
        assert_eq!(super::join(&shape("ا"), &shape("ب")), None);
    }

    use super::{shape, shape_turned};

    /// The C# ArabicShapingTests' cases.
    #[test]
    fn letters_take_the_forms_of_how_they_join() {
        for (text, shaped) in [
            // marhaban: meem initial, reh final, hah initial (reh does not join forward), beh medial, alef final.
            ("مرحبا", "ﻣﺮﺣﺒﺎ"),
            // salam: seen initial, lam-alef final (the lam joins the seen), meem isolated (alef does not join forward).
            ("سلام", "ﺳﻼﻡ"),
            // la alone: the isolated ligature.
            ("لا", "ﻻ"),
            // A hamza joins nothing; a letter alone is isolated.
            ("ء ب", "ﺀ ﺏ"),
            // A mark between two letters keeps them joined: beh (fatha) teh.
            ("بَت", "ﺑَﺖ"),
            // Persian: peh, gaf, farsi yeh.
            ("پگی", "ﭘﮕﯽ"),
        ] {
            assert_eq!(shape(text), shaped, "{text}");
        }
    }

    /// Under a left-to-right override each letter joins the ones on its two sides as they stand (Chromium 152, Times at
    /// 28 px: alef then lam is as wide as the ligature, 15.234, lam then alef is not, 19.984; teh then dal, parted, 29.422).
    #[test]
    fn letters_set_left_to_right_join_the_other_way_round() {
        assert_eq!(shape_turned("ال"), "ﻻ");
        assert_eq!(shape_turned("لا"), "ﻝﺍ");
        assert_eq!(shape_turned("تد"), "ﺕﺩ");
        assert_eq!(shape_turned("بَت"), "ﺐَﺗ");
        assert!(matches!(shape_turned("Hello"), std::borrow::Cow::Borrowed("Hello")));
    }

    #[test]
    fn text_without_arabic_stays_the_same() {
        assert!(matches!(shape("Hello, world"), std::borrow::Cow::Borrowed("Hello, world")));
    }
}
