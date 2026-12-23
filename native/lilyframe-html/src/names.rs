//! Element names as numbers: a known name is a constant, so that the tree builder compares numbers and not strings;
//! another one (a custom element's) is numbered when first met. What HTML's rules say of an element by its name (its
//! scopes, whether it is special, whether its end tag is implied) is read once from a table, by that number.

use std::collections::HashMap;
use std::rc::Rc;

/// An element's name, in lower case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Name(pub(crate) u32);

macro_rules! names {
    ($($id:ident $text:literal)*) => {
        // (Not every known name has a rule of its own: the others are here to be numbered without a search.)
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
        #[repr(u32)]
        enum Number { $($id),* }
        $(#[allow(dead_code)] pub const $id: Name = Name(Number::$id as u32);)*
        /// The known names, by number.
        pub(crate) const KNOWN: &[&str] = &[$($text),*];
    };
}

names! {
    A "a" ABBR "abbr" ACRONYM "acronym" ADDRESS "address" APPLET "applet" AREA "area" ARTICLE "article" ASIDE "aside"
    AUDIO "audio" B "b" BASE "base" BASEFONT "basefont" BDI "bdi" BDO "bdo" BGSOUND "bgsound" BIG "big"
    BLOCKQUOTE "blockquote" BODY "body" BR "br" BUTTON "button" CANVAS "canvas" CAPTION "caption" CENTER "center"
    CITE "cite" CODE "code" COL "col" COLGROUP "colgroup" DATA "data" DATALIST "datalist" DD "dd" DEL "del"
    DETAILS "details" DFN "dfn" DIALOG "dialog" DIR "dir" DIV "div" DL "dl" DT "dt" EM "em" EMBED "embed"
    FIELDSET "fieldset" FIGCAPTION "figcaption" FIGURE "figure" FONT "font" FOOTER "footer" FORM "form" FRAME "frame"
    FRAMESET "frameset" H1 "h1" H2 "h2" H3 "h3" H4 "h4" H5 "h5" H6 "h6" HEAD "head" HEADER "header" HGROUP "hgroup"
    HR "hr" HTML "html" I "i" IFRAME "iframe" IMAGE "image" IMG "img" INPUT "input" INS "ins" KBD "kbd" KEYGEN "keygen"
    LABEL "label" LEGEND "legend" LI "li" LINK "link" LISTING "listing" MAIN "main" MAP "map" MARK "mark"
    MARQUEE "marquee" MATH "math" MENU "menu" MENUITEM "menuitem" META "meta" METER "meter" NAV "nav" NOBR "nobr"
    NOEMBED "noembed" NOFRAMES "noframes" NOSCRIPT "noscript" OBJECT "object" OL "ol" OPTGROUP "optgroup"
    OPTION "option" OUTPUT "output" P "p" PARAM "param" PICTURE "picture" PLAINTEXT "plaintext" PRE "pre"
    PROGRESS "progress" Q "q" RB "rb" RP "rp" RT "rt" RTC "rtc" RUBY "ruby" S "s" SAMP "samp" SCRIPT "script"
    SEARCH "search" SECTION "section" SELECT "select" SELECTEDCONTENT "selectedcontent" SLOT "slot" SMALL "small"
    SOURCE "source" SPAN "span" STRIKE "strike" STRONG "strong" STYLE "style" SUB "sub" SUMMARY "summary" SUP "sup"
    SVG "svg" TABLE "table" TBODY "tbody" TD "td" TEMPLATE "template" TEXTAREA "textarea" TFOOT "tfoot" TH "th"
    THEAD "thead" TIME "time" TITLE "title" TR "tr" TRACK "track" TT "tt" U "u" UL "ul" VAR "var" VIDEO "video"
    WBR "wbr" XMP "xmp"
    ANNOTATION_XML "annotation-xml" MALIGNMARK "malignmark" MGLYPH "mglyph" MI "mi" MN "mn" MO "mo" MS "ms" MTEXT "mtext"
    MATH_ANNOTATION "annotation" MFRAC "mfrac" MOVER "mover" MPADDED "mpadded" MPHANTOM "mphantom" MROOT "mroot"
    MROW "mrow" MSPACE "mspace" MSQRT "msqrt" MSTYLE "mstyle" MSUB "msub" MSUBSUP "msubsup" MSUP "msup" MTABLE "mtable"
    MTD "mtd" MTR "mtr" MUNDER "munder" MUNDEROVER "munderover" SEMANTICS "semantics"
    ANIMATE "animate" CIRCLE "circle" CLIPPATH "clippath" DEFS "defs" DESC "desc" ELLIPSE "ellipse" FILTER "filter"
    FOREIGNOBJECT "foreignobject" G "g" LINE "line" LINEARGRADIENT "lineargradient" MASK "mask" PATH "path"
    PATTERN "pattern" POLYGON "polygon" POLYLINE "polyline" RADIALGRADIENT "radialgradient" RECT "rect" STOP "stop"
    SYMBOL "symbol" TEXT "text" TEXTPATH "textpath" TSPAN "tspan" USE "use"
}

/// The namespace of an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Namespace {
    Html,
    Svg,
    MathMl,
}

// What the standard's algorithms ask of an open element. The first bits are the kinds of limits the stack keeps the
// nearest of (`stack::Stack`): "in scope" stops at an element of a scope, and so on.
pub(crate) const LIMITS: usize = 8;
pub(crate) const IN_SCOPE: usize = 0;
pub(crate) const IN_LIST: usize = 1;
pub(crate) const IN_BUTTON: usize = 2;
pub(crate) const IN_TABLE: usize = 3;
/// The special elements: where "any other end tag" stops looking for its element.
pub(crate) const IN_SPECIAL: usize = 4;
/// The special elements but address, div and p: where the search for an open li, dd or dt ends.
pub(crate) const IN_ITEM: usize = 5;
/// The elements that say an insertion mode ("reset the insertion mode appropriately").
pub(crate) const IN_MODE: usize = 6;
/// The HTML elements: where a foreign end tag stops looking for its element.
pub(crate) const IN_HTML: usize = 7;

/// An element whose end tag "generate implied end tags" implies.
pub(crate) const IMPLIED: u32 = 1 << 8;
/// Those and the table's parts ("generate all implied end tags thoroughly").
pub(crate) const IMPLIED_ALL: u32 = 1 << 9;
/// Where a node is foster parented from.
pub(crate) const FOSTERS: u32 = 1 << 10;
pub(crate) const HEADING: u32 = 1 << 11;
pub(crate) const IS_SVG: u32 = 1 << 12;
pub(crate) const IS_MATHML: u32 = 1 << 13;
pub(crate) const HTML_POINT: u32 = 1 << 14;
pub(crate) const MATHML_TEXT_POINT: u32 = 1 << 15;
pub(crate) const FOREIGN: u32 = IS_SVG | IS_MATHML;
pub(crate) const IS_HTML: u32 = 1 << IN_HTML;

/// HTML's special elements. (`search` is none in Chromium 152: `<b><search></b>` closes both.)
const SPECIAL: &[Name] = &[
    ADDRESS, APPLET, AREA, ARTICLE, ASIDE, BASE, BASEFONT, BGSOUND, BLOCKQUOTE, BODY, BR, BUTTON, CAPTION, CENTER, COL, COLGROUP, DD,
    DETAILS, DIR, DIV, DL, DT, EMBED, FIELDSET, FIGCAPTION, FIGURE, FOOTER, FORM, FRAME, FRAMESET, H1, H2, H3, H4, H5, H6, HEAD, HEADER,
    HGROUP, HR, HTML, IFRAME, IMG, INPUT, KEYGEN, LI, LINK, LISTING, MAIN, MARQUEE, MENU, META, NAV, NOEMBED, NOFRAMES, NOSCRIPT,
    OBJECT, OL, P, PARAM, PLAINTEXT, PRE, SCRIPT, SECTION, SELECT, SOURCE, STYLE, SUMMARY, TABLE, TBODY, TD, TEMPLATE, TEXTAREA,
    TFOOT, TH, THEAD, TITLE, TR, TRACK, UL, WBR, XMP,
];

/// The elements that end the default scope. `select` is one in Chromium 152, whose select holds any markup: a `</div>`,
/// a `</p>` or a `</b>` in a select closes nothing outside it.
const SCOPE: &[Name] = &[APPLET, CAPTION, HTML, TABLE, TD, TH, MARQUEE, OBJECT, TEMPLATE, SELECT];
const MODES: &[Name] = &[TD, TH, TR, TBODY, THEAD, TFOOT, CAPTION, COLGROUP, TABLE, TEMPLATE, HEAD, BODY, FRAMESET, HTML];

static HTML_FACTS: [u32; KNOWN.len()] = {
    const fn mark(mut facts: [u32; KNOWN.len()], names: &[Name], bits: u32) -> [u32; KNOWN.len()] {
        let mut i = 0;
        while i < names.len() {
            facts[names[i].0 as usize] |= bits;
            i += 1;
        }
        facts
    }
    let facts = [IS_HTML; KNOWN.len()];
    let facts = mark(facts, SPECIAL, 1 << IN_SPECIAL | 1 << IN_ITEM);
    let facts = mark(facts, SCOPE, 1 << IN_SCOPE | 1 << IN_LIST | 1 << IN_BUTTON);
    let facts = mark(facts, &[OL, UL], 1 << IN_LIST);
    let facts = mark(facts, &[BUTTON], 1 << IN_BUTTON);
    let facts = mark(facts, &[HTML, TABLE, TEMPLATE], 1 << IN_TABLE);
    let facts = mark(facts, MODES, 1 << IN_MODE);
    let facts = mark(facts, &[DD, DT, LI, OPTGROUP, OPTION, P, RB, RP, RT, RTC], IMPLIED | IMPLIED_ALL);
    let facts = mark(facts, &[CAPTION, COLGROUP, TBODY, TD, TFOOT, TH, THEAD, TR], IMPLIED_ALL);
    let facts = mark(facts, &[TABLE, TBODY, TFOOT, THEAD, TR], FOSTERS);
    let mut facts = mark(facts, &[H1, H2, H3, H4, H5, H6], HEADING);
    facts[ADDRESS.0 as usize] &= !(1 << IN_ITEM);
    facts[DIV.0 as usize] &= !(1 << IN_ITEM);
    facts[P.0 as usize] &= !(1 << IN_ITEM);
    facts
};

/// What HTML's rules say of an HTML element of this name.
#[inline]
pub(crate) fn html_facts(name: Name) -> u32 {
    HTML_FACTS.get(name.0 as usize).copied().unwrap_or(IS_HTML)
}

/// The same of a foreign element. `encoded`: an annotation-xml whose `encoding` is HTML's or XHTML's, an HTML
/// integration point.
pub(crate) fn foreign_facts(namespace: Namespace, name: Name, encoded: bool) -> u32 {
    const STOPS: u32 = 1 << IN_SCOPE | 1 << IN_LIST | 1 << IN_BUTTON | 1 << IN_SPECIAL | 1 << IN_ITEM;
    match namespace {
        Namespace::Html => html_facts(name),
        Namespace::Svg => match name {
            FOREIGNOBJECT | DESC | TITLE => IS_SVG | HTML_POINT | STOPS,
            _ => IS_SVG,
        },
        Namespace::MathMl => match name {
            MI | MO | MN | MS | MTEXT => IS_MATHML | MATHML_TEXT_POINT | STOPS,
            ANNOTATION_XML => IS_MATHML | STOPS | if encoded { HTML_POINT } else { 0 },
            _ => IS_MATHML,
        },
    }
}

// The known names by a hash of their bytes: a table twice sparse, made when compiled, a taken place's next one tried.
const PLACES: usize = 1024;
const EMPTY: u16 = u16::MAX;
/// Longer than any known name: looked up nowhere in the table.
const LONGEST_KNOWN: usize = 16;

const fn hash(bytes: &[u8; LONGEST_KNOWN], length: usize) -> usize {
    let (lo, hi) = bytes.split_at(8);
    let (Some(lo), Some(hi)) = (lo.first_chunk::<8>(), hi.first_chunk::<8>()) else { return 0 };
    let word = u64::from_le_bytes(*lo) ^ u64::from_le_bytes(*hi).rotate_left(29) ^ length as u64;
    (word.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as usize
}

static TABLE_OF_NAMES: [u16; PLACES] = {
    let mut table = [EMPTY; PLACES];
    let mut n = 0;
    while n < KNOWN.len() {
        let text = KNOWN[n].as_bytes();
        let mut bytes = [0u8; LONGEST_KNOWN];
        let mut i = 0;
        while i < text.len() {
            bytes[i] = text[i];
            i += 1;
        }
        let mut at = hash(&bytes, text.len());
        while table[at] != EMPTY {
            at = (at + 1) % PLACES;
        }
        table[at] = n as u16;
        n += 1;
    }
    table
};

/// The known name of these bytes (in lower case).
#[inline]
pub(crate) fn known(text: &str) -> Option<Name> {
    if text.len() > LONGEST_KNOWN {
        return None;
    }
    let mut bytes = [0u8; LONGEST_KNOWN];
    // (A loop and not `copy_from_slice`: names are short, and a call to copy two bytes costs more than they do.)
    for (to, from) in bytes.iter_mut().zip(text.as_bytes()) {
        *to = *from;
    }
    let mut at = hash(&bytes, text.len());
    loop {
        let n = TABLE_OF_NAMES[at];
        if n == EMPTY {
            return None;
        }
        if KNOWN[n as usize] == text {
            return Some(Name(n as u32));
        }
        at = (at + 1) % PLACES;
    }
}

/// The names met: the known ones, and those of this input, each kept once.
#[derive(Default)]
pub(crate) struct Names {
    others: HashMap<Rc<str>, Name>,
    texts: Vec<Rc<str>>,
}

impl Names {
    /// The name's number (its text in lower case).
    #[inline]
    pub fn number(&mut self, text: &str) -> Name {
        known(text).unwrap_or_else(|| self.other(text))
    }

    #[cold]
    fn other(&mut self, text: &str) -> Name {
        if let Some(&name) = self.others.get(text) {
            return name;
        }
        let name = Name((KNOWN.len() + self.texts.len()) as u32);
        let text: Rc<str> = text.into();
        self.texts.push(text.clone());
        self.others.insert(text, name);
        name
    }

    #[inline]
    pub fn text(&self, name: Name) -> &str {
        match KNOWN.get(name.0 as usize) {
            Some(text) => text,
            None => &self.texts[name.0 as usize - KNOWN.len()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_name_is_its_constant() {
        for (n, text) in KNOWN.iter().enumerate() {
            assert_eq!(known(text), Some(Name(n as u32)), "{text}");
            assert!(text.len() <= LONGEST_KNOWN && *text == text.to_ascii_lowercase());
        }
        assert_eq!((known("div"), known("annotation-xml"), known("dvi"), known("")), (Some(DIV), Some(ANNOTATION_XML), None, None));
        let mut names = Names::default();
        let mine = names.number("my-element");
        assert_eq!((names.number("my-element"), names.text(mine), names.text(TABLE)), (mine, "my-element", "table"));
        assert_ne!(names.number("another-element-of-a-long-name"), mine);
    }
}
