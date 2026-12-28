//! Strict selector lists in a prepared page. The host checks the original
//! source. Keep tags independent of the Rust ABI and bump the version when
//! the representation or selector semantics change.

use super::{
    AT_REST, AttributeSelector, Complex, Compound, MAX_NESTING, ParseError, PseudoClass,
    PART, SLOTTED, STRUCTURAL, SelectorList, Simple, compound_specificity, has_anchor, intern, joined_specificity,
    pseudo_element_name, pseudo_element_state, uses_has, uses_state,
};

type Parsed = Result<SelectorList, ParseError>;
const MAGIC: &[u8] = b"LFSEL\x02";
const MAX_BYTES: usize = 8 * 1024 * 1024;
// Across all nested lists, including siblings still to be read. This also
// bounds every specificity component well below i32::MAX.
const MAX_ITEMS: usize = 128 * 1024;

const LIST: u8 = 0;
const INVALID: u8 = 1;
const UNSUPPORTED: u8 = 2;
const TYPE: u8 = 0;
const ID: u8 = 1;
const CLASS: u8 = 2;
const ATTRIBUTE: u8 = 3;
const PSEUDO: u8 = 4;
const OPS: &[&str] = &["", "=", "~=", "|=", "^=", "$=", "*="];

pub(super) fn encode(parsed: &Parsed) -> Vec<u8> {
    let mut w = Writer { bytes: MAGIC.to_vec(), left: MAX_ITEMS };
    let done = match parsed {
        Ok(list) => w.put(&[LIST]).and_then(|_| w.list(list, 0, false)),
        Err(ParseError::Invalid(reason)) => w.put(&[INVALID]).and_then(|_| w.text(reason)),
        Err(ParseError::Unsupported(reason)) => w.put(&[UNSUPPORTED]).and_then(|_| w.text(reason)),
    };
    if done.is_some() { w.bytes } else { Vec::new() }
}

struct Writer {
    bytes: Vec<u8>,
    left: usize,
}

impl Writer {
    fn put(&mut self, data: &[u8]) -> Option<()> {
        if data.len() > MAX_BYTES - self.bytes.len() {
            return None;
        }
        self.bytes.extend_from_slice(data);
        Some(())
    }

    fn count(&mut self, n: usize) -> Option<()> {
        self.left = self.left.checked_sub(n)?;
        self.put(&(n as u32).to_le_bytes())
    }

    fn text(&mut self, s: &str) -> Option<()> {
        self.put(&u32::try_from(s.len()).ok()?.to_le_bytes())?;
        self.put(s.as_bytes())
    }

    fn list(&mut self, list: &SelectorList, depth: usize, relative: bool) -> Option<()> {
        if depth >= MAX_NESTING {
            return None;
        }
        self.count(list.selectors.len())?;
        for complex in &list.selectors {
            let n = complex.compounds.len();
            if n <= usize::from(relative) || complex.combinators.len() != n - 1 {
                return None;
            }
            self.count(n)?;
            self.put(&complex.combinators)?;
            // The leading combinator is stored, the synthetic :has anchor
            // is recreated by the reader. It is never a user pseudo-class.
            for compound in complex.compounds.iter().skip(usize::from(relative)) {
                self.count(compound.parts.len())?;
                self.text(compound.pseudo_element.as_deref().unwrap_or(""))?;
                for part in &compound.parts {
                    self.simple(part, depth)?;
                }
            }
        }
        Some(())
    }

    fn simple(&mut self, simple: &Simple, depth: usize) -> Option<()> {
        match simple {
            Simple::Type(name) | Simple::Id(name) | Simple::Class(name) => {
                let tag = match simple {
                    Simple::Type(_) => TYPE,
                    Simple::Id(_) => ID,
                    _ => CLASS,
                };
                self.put(&[tag])?;
                self.text(name)?;
            }
            Simple::Attribute(a) => {
                let op = OPS.iter().position(|&op| op == a.op.as_deref().unwrap_or(""))?;
                self.put(&[ATTRIBUTE, op as u8, u8::from(a.ignore_case)])?;
                self.text(&a.name)?;
                self.text(&a.value)?;
            }
            Simple::Pseudo(p) => {
                self.put(&[PSEUDO])?;
                self.text(&p.name)?;
                self.text(&p.argument)?;
                if let Some((a, b)) = p.nth {
                    self.put(&a.to_le_bytes())?;
                    self.put(&b.to_le_bytes())?;
                }
                self.put(&[u8::from(p.selectors.is_some())])?;
                if let Some(nested) = &p.selectors {
                    self.list(nested, depth + 1, p.name == "has")?;
                }
            }
        }
        Some(())
    }
}

pub(super) fn decode(bytes: &[u8]) -> Option<Parsed> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut r = Reader { bytes: bytes.strip_prefix(MAGIC)?, left: MAX_ITEMS };
    let parsed = match r.byte()? {
        LIST => Ok(r.list(0, "")?),
        INVALID => Err(ParseError::Invalid(r.text()?.to_owned())),
        UNSUPPORTED => Err(ParseError::Unsupported(r.text()?.to_owned())),
        _ => return None,
    };
    r.bytes.is_empty().then_some(parsed)
}

struct Reader<'a> {
    bytes: &'a [u8],
    left: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.bytes.split_at_checked(n)?;
        self.bytes = rest;
        Some(data)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn flag(&mut self) -> Option<bool> {
        match self.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn word(&mut self) -> Option<[u8; 4]> {
        self.take(4)?.try_into().ok()
    }

    fn count(&mut self, minimum_bytes: usize) -> Option<usize> {
        let n = u32::from_le_bytes(self.word()?) as usize;
        self.left = self.left.checked_sub(n)?;
        (n <= self.bytes.len() / minimum_bytes).then_some(n)
    }

    fn text(&mut self) -> Option<&'a str> {
        let n = u32::from_le_bytes(self.word()?) as usize;
        std::str::from_utf8(self.take(n)?).ok()
    }

    fn name(&mut self) -> Option<&'a str> {
        let s = self.text()?;
        (!s.is_empty()).then_some(s)
    }

    fn list(&mut self, depth: usize, owner: &str) -> Option<SelectorList> {
        if depth >= MAX_NESTING {
            return None;
        }
        let count = self.count(12)?;
        // Forgiving lists may be empty. A state-dependent :has also uses
        // the empty list to signal an unknown match.
        if count == 0 && !matches!(owner, "is" | "matches" | "where" | "has") {
            return None;
        }
        let mut selectors = Vec::with_capacity(count);
        for _ in 0..count {
            let relative = owner == "has";
            let n = self.count(if relative { 4 } else { 8 })?;
            if n <= usize::from(relative) {
                return None;
            }
            let combinators = self.take(n - 1)?;
            // (`::slotted()` and `::part()` once, before the subject, in no list inside a pseudo-class.)
            let through_shadow = |&c: &u8| matches!(c, SLOTTED | PART);
            if !combinators.iter().all(|c| matches!(c, b' ' | b'>' | b'+' | b'~') || through_shadow(c)) {
                return None;
            }
            if combinators.iter().rev().skip(1).any(through_shadow) || (!owner.is_empty() && combinators.iter().any(through_shadow)) {
                return None;
            }
            let mut compounds = Vec::with_capacity(n);
            if relative {
                compounds.push(has_anchor());
            }
            let mut specificity = joined_specificity(combinators);
            while compounds.len() < n {
                let compound = self.compound(depth)?;
                if compound.pseudo_element.is_some() && matches!(owner, "not" | "is" | "where" | "matches") {
                    return None;
                }
                // Ignore any external notion of specificity. All nested
                // pseudo-classes have already had their shape checked.
                specificity = specificity + compound_specificity(&compound);
                compounds.push(compound);
            }
            let complex = Complex { compounds: compounds.into_boxed_slice(), combinators: combinators.into(), specificity };
            if relative && (complex.pseudo_element().is_some() || uses_has(&complex) || uses_state(&complex)) {
                return None;
            }
            selectors.push(complex);
        }
        Some(SelectorList { selectors })
    }

    fn compound(&mut self, depth: usize) -> Option<Compound> {
        let count = self.count(6)?;
        let pseudo_element = match self.text()? {
            "" if count == 0 => return None,
            "" => None,
            pe => {
                let mut pieces = pe.split(':');
                if !pseudo_element_name(pieces.next()?) || !pieces.all(pseudo_element_state) {
                    return None;
                }
                Some(intern(pe))
            }
        };
        let mut parts = Vec::with_capacity(count);
        for i in 0..count {
            parts.push(match self.byte()? {
                TYPE if i == 0 => Simple::Type(intern(self.name()?)),
                ID => {
                    let name = self.name()?;
                    if name.as_bytes()[0].is_ascii_digit() {
                        return None;
                    }
                    Simple::Id(intern(name))
                }
                CLASS => Simple::Class(intern(self.name()?)),
                ATTRIBUTE => {
                    let op = *OPS.get(self.byte()? as usize)?;
                    let ignore_case = self.flag()?;
                    let name = self.name()?.to_owned();
                    let value = self.text()?.to_owned();
                    if op.is_empty() && (ignore_case || !value.is_empty()) {
                        return None;
                    }
                    let op = (!op.is_empty()).then(|| op.to_owned());
                    Simple::Attribute(Box::new(AttributeSelector { name, op, value, ignore_case }))
                }
                PSEUDO => Simple::Pseudo(self.pseudo(depth)?.into()),
                _ => return None,
            });
        }
        Some(Compound { parts: parts.into_boxed_slice(), pseudo_element })
    }

    fn pseudo(&mut self, depth: usize) -> Option<PseudoClass> {
        let name = self.name()?;
        let argument = self.text()?;
        let nth = if matches!(name, "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type") {
            Some((i32::from_le_bytes(self.word()?), i32::from_le_bytes(self.word()?)))
        } else {
            None
        };
        let nested = self.flag()?;
        match name {
            "not" | "is" | "matches" | "where" | "has" | "host" | "host-context" if nested => {}
            "part" if !nested && !argument.is_empty() => {}
            "nth-child" | "nth-last-child" => {}
            _ if nested => return None,
            "nth-of-type" | "nth-last-of-type" | "lang" | "active-view-transition-type" => {}
            "dir" if matches!(argument, "ltr" | "rtl") => {}
            _ if AT_REST.contains(&name) || (argument.is_empty() && STRUCTURAL.contains(&name)) => {}
            _ => return None,
        }
        let selectors = if nested { Some(self.list(depth + 1, name)?) } else { None };
        Some(PseudoClass::new(name.to_owned(), selectors, nth, argument.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prepared::{Part, Store, during_open};
    use crate::selector::{Match, Specificity, match_list, nth_matches, parse};

    #[test]
    fn prepared_open_bypasses_the_strict_parser_but_keeps_forgiving_lists_separate() {
        struct Fixture(Vec<u8>);
        impl Store for Fixture {
            fn enabled(&self, part: Part) -> bool {
                part == Part::Selectors
            }
            fn load(&self, part: Part, input: &[u8]) -> Option<Vec<u8>> {
                assert_eq!(part, Part::Selectors);
                assert_eq!(input, b">");
                Some(self.0.clone())
            }
            fn save(&self, _: Part, _: &[u8], _: &[u8]) {
                panic!("unexpected cache miss");
            }
        }
        // A deliberately invalid lookup key makes a call to the ordinary
        // parser observable. The test store substitutes a known record.
        let expected = parse(".row:has(> :not(.hidden))", false);
        assert!(expected.is_ok());
        let store = std::sync::Arc::new(Fixture(encode(&expected)));
        during_open(Some(store), || {
            assert_eq!(parse(">", false), expected);
            assert_eq!(parse(">", true), Ok(SelectorList::default()));
        });
        assert!(parse(">", false).is_err());
    }

    #[test]
    fn prepared_selectors_preserve_complex_lists_and_diagnostics() {
        for css in [
            r#"#app .caf\e9[data-état="Prêt" i] > * + a[href^="/"] ~ .foo\:bar::before, ::selection"#,
            r#"[a][b~="b"][c|="C" s][d$='d'][e*="e"][f=""]::-webkit-scrollbar-thumb:hover:active"#,
            ":where(#x, .y) :is(.x, :not(.y, #z)):nth-child(-2n+5 of .item, #i):lang(fr):dir(rtl)",
            "li:nth-of-type(even):nth-last-of-type(3):nth-last-child(odd of :is(.a, .b))",
            "aside:has(> .child, + b, ~ .item :not(#bad), span), p:has(:hover), :matches(:bogus), :is()",
            "a:focus-visible:hover, :host(.theme), :state(open), :root",
        ] {
            let parsed = parse(css, false);
            assert!(parsed.is_ok(), "{css}: {parsed:?}");
            assert_eq!(decode(&encode(&parsed)), Some(parsed), "{css}");
        }
        for css in ["", "p >", "svg|a", ":has(:has(b))", "&.x", ":not(:unsupported)"] {
            let parsed = parse(css, false);
            assert!(parsed.is_err());
            assert_eq!(decode(&encode(&parsed)), Some(parsed), "{css}");
        }
    }

    #[test]
    fn prepared_relative_and_nth_selectors_match() {
        let dom = crate::html::parse("<ul><li class=x></li><li id=t class=x></li><li id=y></li></ul>", false);
        let css = "ul > li:nth-child(2n of .x):has(+ #y):not(.hidden)";
        let list = decode(&encode(&parse(css, false))).unwrap().unwrap();
        let target = dom.find_by_id(crate::html::DOCUMENT, "t").unwrap();
        assert_eq!(match_list(&dom, &list, target, &mut None), Match::Yes);
        assert_eq!(list.selectors[0].specificity, Specificity::new(1, 3, 2));
        assert!(nth_matches((1, i32::MIN), 1));
    }

    #[test]
    fn prepared_selectors_reject_corruption_and_impossible_shapes() {
        let encoded = encode(&parse("a > b:has(+ c[data-k=v i])", false));
        for end in 0..encoded.len() {
            assert!(decode(&encoded[..end]).is_none());
        }
        let mut bad = encoded.clone();
        bad.push(0);
        assert!(decode(&bad).is_none());
        let prefix = MAGIC.len() + 1;
        for (index, value) in [(0, 0), (MAGIC.len(), 255), (prefix + 8, b'!'), (prefix + 17, 255), (prefix + 22, 255)] {
            let mut bad = encoded.clone();
            bad[index] = value;
            assert!(decode(&bad).is_none());
        }
        for (offset, value) in [(0, 0), (0, u32::MAX), (4, 0), (4, u32::MAX), (9, u32::MAX), (13, u32::MAX)] {
            let mut bad = encoded.clone();
            bad[prefix + offset..prefix + offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(decode(&bad).is_none());
        }
        let mut list = parse(":not(.x)", false).unwrap();
        let Simple::Pseudo(p) = &mut list.selectors[0].compounds[0].parts[0] else { panic!() };
        std::sync::Arc::make_mut(p).selectors = None;
        assert!(decode(&encode(&Ok(list))).is_none());
    }

    #[test]
    fn prepared_selector_depth_is_bounded_even_for_forgiving_lists() {
        // Build nested bytes directly to test the reader independently of the parser limit.
        let leaf = encode(&parse("x", false));
        let wrapped = encode(&parse(":is(x)", false));
        let prefix = MAGIC.len() + 1;
        let layer = wrapped[prefix..].strip_suffix(&leaf[prefix..]).unwrap();
        let nested = |n: usize| {
            let mut bytes = leaf[..prefix].to_vec();
            for _ in 0..n {
                bytes.extend_from_slice(layer);
            }
            bytes.extend_from_slice(&leaf[prefix..]);
            bytes
        };
        assert!(matches!(decode(&nested(MAX_NESTING - 1)), Some(Ok(_))));
        assert!(decode(&nested(MAX_NESTING)).is_none());
    }
}
