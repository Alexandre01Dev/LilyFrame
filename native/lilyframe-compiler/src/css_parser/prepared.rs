//! Parsed style sheets for the private cache. Bump the version when either the parser's output or this format
//! changes. The enclosing cache checks the source and the checksum.
//! Each list and UTF-8 string starts with its length as a little-endian u32. Rule tags are independent of Rust's ABI.

use super::{Declaration, MAX_NESTING, Rule, Stylesheet};

const MAGIC: &[u8] = b"LFCSS\x04";
const MAX_BYTES: usize = 32 * 1024 * 1024;
// Across the entire tree. Charge a list before allocating it, including the siblings of each open block.
const MAX_ITEMS: usize = 512 * 1024;

const STYLE: u8 = 0;
const BLOCK: u8 = 1;
const AT: u8 = 2;
const FONT_FACE: u8 = 3;
const COUNTER_STYLE: u8 = 4;
const PROPERTY: u8 = 5;
const POSITION_TRY: u8 = 6;

/// Empty bytes mean the sheet exceeds the cache limits. Even a sheet with no rules has a header.
pub fn encode(sheet: &Stylesheet) -> Vec<u8> {
    let mut writer = Writer {
        bytes: MAGIC.to_vec(),
        left: MAX_ITEMS,
    };
    if writer.rules(&sheet.rules, 0).is_none() {
        return Vec::new();
    }
    writer.bytes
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

    fn string(&mut self, text: &str) -> Option<()> {
        self.put(&u32::try_from(text.len()).ok()?.to_le_bytes())?;
        self.put(text.as_bytes())
    }

    fn declarations(&mut self, list: &[Declaration]) -> Option<()> {
        self.count(list.len())?;
        for d in list {
            self.string(&d.property)?;
            self.string(&d.value)?;
            self.put(&[u8::from(d.important)])?;
        }
        Some(())
    }

    fn rules(&mut self, list: &[Rule], depth: usize) -> Option<()> {
        if depth >= MAX_NESTING {
            return None;
        }
        self.count(list.len())?;
        for rule in list {
            match rule {
                Rule::Style { selectors, declarations } => {
                    self.put(&[STYLE])?;
                    self.string(selectors)?;
                    self.declarations(declarations)?;
                }
                Rule::Block { name, prelude, rules } => {
                    self.put(&[BLOCK])?;
                    self.string(name)?;
                    self.string(prelude)?;
                    self.rules(rules, depth + 1)?;
                }
                Rule::At { name, prelude } => {
                    self.put(&[AT])?;
                    self.string(name)?;
                    self.string(prelude)?;
                }
                Rule::FontFace { declarations } => {
                    self.put(&[FONT_FACE])?;
                    self.declarations(declarations)?;
                }
                Rule::CounterStyle { name, descriptors }
                | Rule::Property { name, descriptors }
                | Rule::PositionTry { name, declarations: descriptors } => {
                    self.put(&[match rule {
                        Rule::CounterStyle { .. } => COUNTER_STYLE,
                        Rule::Property { .. } => PROPERTY,
                        _ => POSITION_TRY,
                    }])?;
                    self.string(name)?;
                    self.declarations(descriptors)?;
                }
            }
        }
        Some(())
    }
}

/// Invalid or unsupported cache data is a miss. Never return a partial sheet.
pub fn decode(data: &[u8]) -> Option<Stylesheet> {
    if data.len() > MAX_BYTES {
        return None;
    }
    let mut reader = Reader {
        bytes: data.strip_prefix(MAGIC)?,
        left: MAX_ITEMS,
    };
    let rules = reader.rules(0)?;
    reader.bytes.is_empty().then_some(Stylesheet { rules })
}

struct Reader<'a> {
    bytes: &'a [u8],
    left: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(b)
    }

    fn length(&mut self) -> Option<usize> {
        let (bytes, rest) = self.bytes.split_first_chunk::<4>()?;
        self.bytes = rest;
        Some(u32::from_le_bytes(*bytes) as usize)
    }

    fn count(&mut self, minimum_bytes: usize) -> Option<usize> {
        let count = self.length()?;
        self.left = self.left.checked_sub(count)?;
        (count <= self.bytes.len() / minimum_bytes).then_some(count)
    }

    fn string(&mut self) -> Option<String> {
        let n = self.length()?;
        let (bytes, rest) = self.bytes.split_at_checked(n)?;
        self.bytes = rest;
        Some(std::str::from_utf8(bytes).ok()?.to_owned())
    }

    fn declarations(&mut self) -> Option<Vec<Declaration>> {
        let count = self.count(9)?; // Two lengths and a flag.
        let mut declarations = Vec::with_capacity(count);
        for _ in 0..count {
            let property = self.string()?;
            let value = self.string()?;
            let important = match self.byte()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            declarations.push(Declaration {
                property,
                value,
                important,
            });
        }
        Some(declarations)
    }

    fn rules(&mut self, depth: usize) -> Option<Vec<Rule>> {
        if depth >= MAX_NESTING {
            return None;
        }
        let count = self.count(5)?; // At least the tag and one count.
        let mut rules = Vec::with_capacity(count);
        for _ in 0..count {
            rules.push(match self.byte()? {
                STYLE => Rule::Style {
                    selectors: self.string()?,
                    declarations: self.declarations()?,
                },
                BLOCK => Rule::Block {
                    name: self.string()?,
                    prelude: self.string()?,
                    rules: self.rules(depth + 1)?,
                },
                AT => Rule::At {
                    name: self.string()?,
                    prelude: self.string()?,
                },
                FONT_FACE => Rule::FontFace {
                    declarations: self.declarations()?,
                },
                COUNTER_STYLE => Rule::CounterStyle {
                    name: self.string()?,
                    descriptors: self.declarations()?,
                },
                POSITION_TRY => Rule::PositionTry {
                    name: self.string()?,
                    declarations: self.declarations()?,
                },
                PROPERTY => Rule::Property {
                    name: self.string()?,
                    descriptors: self.declarations()?,
                },
                _ => return None,
            });
        }
        Some(rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css_parser::parse_stylesheet;

    #[test]
    fn preserves_every_rule_and_declaration_in_order() {
        let css = r#"
            @import url("base.css");
            @font-face { font-family: "Été"; src: url("été.woff2") }
            @counter-style pond { system: cyclic; symbols: "🐸" }
            @property --Ink { syntax: "<color>"; inherits: false; initial-value: black }
            @media screen { @supports (display: grid) {
                .é, #b { --Ink: green; color: red; color: var(--Ink) !important; &:hover { opacity: .8 } }
            } }
            @keyframes pulse { from { opacity: 0 } to { opacity: 1 } }
            @function --Half(--n <length>: 2px, --m) returns <length> { --h: 2; result: 1px; @media print { result: calc(var(--n) / var(--h)) } }
            .empty { width: if(media(print): 1px; else: --Half(3px)) }
        "#;
        for source in ["", css] {
            let sheet = parse_stylesheet(source);
            assert_eq!(decode(&encode(&sheet)), Some(sheet));
        }
    }

    #[test]
    fn rejects_truncation_unknown_versions_and_trailing_bytes() {
        let bytes = encode(&parse_stylesheet(".a { color: red !important }"));
        for i in 0..bytes.len() {
            assert!(decode(&bytes[..i]).is_none());
        }
        let mut unknown = bytes.clone();
        unknown[MAGIC.len() - 1] ^= 1;
        assert!(decode(&unknown).is_none());
        let mut extra = bytes;
        extra.push(0);
        assert!(decode(&extra).is_none());
    }

    #[test]
    fn rejects_bad_lengths_tags_flags_and_utf8() {
        let mut bytes = encode(&parse_stylesheet("a { color: red }"));
        let start = MAGIC.len();
        // The first tag, the first selector byte and the important flag.
        for (index, bad) in [(start + 4, 255), (start + 9, 255), (bytes.len() - 1, 2)] {
            let mut damaged = bytes.clone();
            damaged[index] = bad;
            assert!(decode(&damaged).is_none());
        }
        bytes[start + 5..start + 9].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&bytes).is_none());
        bytes[start..start + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&bytes).is_none());
    }

    #[test]
    fn enforces_the_parsers_nesting_limit_in_both_directions() {
        let mut sheet = Stylesheet::default();
        for _ in 1..MAX_NESTING {
            sheet.rules = vec![Rule::Block {
                name: "media".into(),
                prelude: String::new(),
                rules: sheet.rules,
            }];
        }
        let bytes = encode(&sheet);
        assert_eq!(decode(&bytes).as_ref(), Some(&sheet));
        sheet.rules = vec![Rule::Block {
            name: "media".into(),
            prelude: String::new(),
            rules: sheet.rules,
        }];
        assert!(encode(&sheet).is_empty());
        let mut nested = MAGIC.to_vec();
        nested.extend_from_slice(&[1, 0, 0, 0, BLOCK, 0, 0, 0, 0, 0, 0, 0, 0]);
        nested.extend_from_slice(&bytes[MAGIC.len()..]);
        assert!(decode(&nested).is_none());
    }
}
