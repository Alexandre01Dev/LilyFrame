//! CSS anchor positioning (CSS Anchor Positioning 1): what an element names itself (`anchor-name`), which anchor its
//! functions default to (`position-anchor`), its insets and sizes that read an anchor's box (`anchor()`,
//! `anchor-size()`), the area of its containing block it is laid out in (`position-area`), and the flips it tries
//! when it overflows (`position-try-fallbacks`).
//!
//! The compiler has no layout: it keeps each such inset or size as a rule (an edge or a size of the anchor, a fraction
//! along it, plus a length), compiles the declaration's fallback (the function's own, else `auto`), and the host
//! resolves the rules once the anchors are laid out (RECORD prop ANCHOR), laying the page out again with them.

/// An inset or a size read from an anchor's box.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchorRule {
    /// The property: 0 left, 1 top, 2 right, 3 bottom, 4 width, 5 height; 6 and 7 the x and y axes in which the box
    /// is centered on that point of the anchor (`anchor-center`: `compiler::finish::anchor_center`).
    pub property: u8,
    /// The anchor it names (`--a`), else the element's position-anchor.
    pub name: Option<String>,
    /// An edge: how far along the anchor's axis, 0 (its left or top) to 1 (its right or bottom). A size: 0 the anchor's
    /// width, 1 its height.
    pub along: f64,
    /// Pixels added (`calc(anchor(bottom) + 4px)`).
    pub offset: f64,
}

/// An element's anchor positioning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorSpec {
    /// The names it is an anchor by (`anchor-name`).
    pub names: Vec<String>,
    /// Its default anchor (`position-anchor`).
    pub target: Option<String>,
    pub rules: Vec<AnchorRule>,
    /// `position-try-fallbacks`, each a flip: bit 0 flip-block, bit 1 flip-inline (bit 2 flip-start is not kept); with
    /// [`TRY`], of the next of `tries`.
    pub fallbacks: Vec<u8>,
    /// The @position-try rules among them, made when the element's node is built (`compiler::finish::position_tries`).
    pub tries: Vec<AnchorTry>,
    /// `position-try-fallbacks` as declared: the @position-try rule each names, its flips. Never in its record.
    pub declared: Vec<(Option<String>, u8)>,
    /// `position-area`, its keywords as written: made rules and self-alignment when the element's node is built
    /// (`compiler::finish::position_area`), never in its record.
    pub area: Option<String>,
    /// That area as the core lays the box out in it.
    pub zone: Option<AnchorZone>,
}

/// A `position-area` as the box's containing block (CSS Anchor Positioning 1 §3.1), and what the page wrote that its rules
/// and self-alignment (for a host that places the box itself) are over.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnchorZone {
    /// The columns, then the rows it spans ([`area`]).
    pub tracks: [u8; 2],
    /// The insets written `auto`, a bit by property (0 left, 1 top, 2 right, 3 bottom).
    pub autos: u8,
    /// Bits 0 and 1: `justify-self` and `align-self` are `normal`. Bits 2 and 3: the rules of the insets in x and in y are the
    /// area's.
    pub ways: u8,
}

impl AnchorZone {
    fn line(&self) -> String {
        format!("a {} {} {} {}\n", self.tracks[0], self.tracks[1], self.autos, self.ways)
    }
}

/// Among a fallback's flips: they are of an @position-try rule.
pub const TRY: u8 = 0x80;

/// What a box is laid out with under an @position-try rule: its whole anchor positioning, and what else differs from its
/// own style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorTry {
    pub target: Option<String>,
    pub rules: Vec<AnchorRule>,
    /// The insets, width and height (a rule's properties 0 to 5) and the margins (6 left, 7 top, 8 right, 9 bottom): None
    /// for auto, else pixels and a percentage.
    pub lengths: Vec<(u8, Option<[f64; 2]>)>,
    /// `justify-self` and `align-self`: 1 start, 2 end, 3 center, 4 stretch, 5 normal; 0 as its style has it.
    pub alignment: [u8; 2],
    /// Its `position-area` ([`AnchorSpec::zone`]).
    pub zone: Option<AnchorZone>,
}

impl AnchorSpec {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.places()
    }

    /// Whether anchors place its box: by its own rules, by those of a fallback, or by a default anchor alone (the scrollable
    /// containing block).
    pub fn places(&self) -> bool {
        !self.rules.is_empty() || !self.tries.is_empty() || self.target.is_some()
    }

    /// Its record's body: lines of text (`n <names>`, `t <name>`, `r <property> <name or -> <along> <offset>`,
    /// `a <columns> <rows> <automatic insets> <ways>`, `f <flips>`; each try after them, `y <name or -> <justify> <align>`, its lengths `l <property> auto` or `l
    /// <property> <pixels> <percentage>`, its rules and its area).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut s = String::new();
        if !self.names.is_empty() {
            s += &format!("n {}\n", self.names.join(" "));
        }
        if let Some(t) = &self.target {
            s += &format!("t {t}\n");
        }
        for r in &self.rules {
            s += &format!("r {} {} {} {}\n", r.property, r.name.as_deref().unwrap_or("-"), r.along, r.offset);
        }
        if let Some(zone) = &self.zone {
            s += &zone.line();
        }
        if !self.fallbacks.is_empty() {
            s += &format!("f {}\n", self.fallbacks.iter().map(u8::to_string).collect::<Vec<_>>().join(" "));
        }
        for t in &self.tries {
            s += &format!("y {} {} {}\n", t.target.as_deref().unwrap_or("-"), t.alignment[0], t.alignment[1]);
            for (property, length) in &t.lengths {
                match length {
                    Some([px, percent]) => s += &format!("l {property} {px} {percent}\n"),
                    None => s += &format!("l {property} auto\n"),
                }
            }
            for r in &t.rules {
                s += &format!("r {} {} {} {}\n", r.property, r.name.as_deref().unwrap_or("-"), r.along, r.offset);
            }
            if let Some(zone) = &t.zone {
                s += &zone.line();
            }
        }
        s.into_bytes()
    }

    /// A record's body read back; None when it is malformed.
    pub fn from_bytes(bytes: &[u8]) -> Option<AnchorSpec> {
        let mut spec = AnchorSpec::default();
        for line in std::str::from_utf8(bytes).ok()?.lines() {
            let mut words = line.split(' ');
            match words.next()? {
                "n" => spec.names = words.map(str::to_string).collect(),
                "t" => spec.target = Some(words.next()?.to_string()),
                "r" => {
                    let property: u8 = words.next()?.parse().ok()?;
                    let name = words.next()?;
                    let along: f64 = words.next()?.parse().ok()?;
                    let offset: f64 = words.next()?.parse().ok()?;
                    if property > 7 || !along.is_finite() || !offset.is_finite() {
                        return None;
                    }
                    let rules = spec.tries.last_mut().map_or(&mut spec.rules, |t| &mut t.rules);
                    rules.push(AnchorRule { property, name: (name != "-").then(|| name.to_string()), along, offset });
                }
                "a" => {
                    let numbers: Vec<u8> = words.map(|w| w.parse().ok()).collect::<Option<_>>()?;
                    let &[x, y, autos, ways] = &numbers[..] else { return None };
                    if !(1..=7).contains(&x) || !(1..=7).contains(&y) || autos > 15 || ways > 15 {
                        return None;
                    }
                    let zone = spec.tries.last_mut().map_or(&mut spec.zone, |t| &mut t.zone);
                    *zone = Some(AnchorZone { tracks: [x, y], autos, ways });
                }
                "y" => {
                    let target = Some(words.next()?).filter(|t| *t != "-").map(str::to_string);
                    let alignment = [words.next()?.parse().ok()?, words.next()?.parse().ok()?];
                    if alignment.iter().any(|a| *a > 5) {
                        return None;
                    }
                    spec.tries.push(AnchorTry { target, alignment, ..AnchorTry::default() });
                }
                "l" => {
                    let property: u8 = words.next()?.parse().ok().filter(|p| *p <= 9)?;
                    let length = match words.next()? {
                        "auto" => None,
                        px => Some([px.parse().ok()?, words.next()?.parse().ok()?]).filter(|l: &[f64; 2]| l.iter().all(|v| v.is_finite())),
                    };
                    spec.tries.last_mut()?.lengths.push((property, length));
                }
                "f" => spec.fallbacks = words.map(|w| w.parse().ok()).collect::<Option<Vec<u8>>>()?,
                _ => return None,
            }
        }
        (spec.fallbacks.iter().filter(|f| **f & TRY != 0).count() == spec.tries.len()).then_some(spec)
    }
}

/// Whether a property names an anchor, or where its element goes around one.
pub fn names_one(property: &str) -> bool {
    matches!(property, "anchor-name" | "position-anchor" | "position-area" | "position-try-fallbacks" | "position-try")
}

/// The properties whose values may read an anchor, as the rule's property number.
pub fn anchored_property(property: &str) -> Option<u8> {
    Some(match property {
        "left" => 0,
        "top" => 1,
        "right" => 2,
        "bottom" => 3,
        "width" => 4,
        "height" => 5,
        _ => return None,
    })
}

/// What a declaration of anchor positioning holds.
pub enum Anchored {
    Names(Vec<String>),
    Target(Option<String>),
    /// Each @position-try rule's name, and its flips.
    Fallbacks(Vec<(Option<String>, u8)>),
    /// `position-area`'s keywords, none for `none`.
    Area(Option<String>),
    /// A rule and the value compiled meanwhile (the function's fallback, else auto).
    Rule(AnchorRule, String),
}

fn dashed(word: &str) -> bool {
    word.len() > 2 && word.starts_with("--") && word[2..].chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// A declaration of anchor positioning, lowercased; None when it is not one or is invalid.
pub fn declaration(property: &str, value: &str) -> Option<Anchored> {
    let value = value.trim();
    match property {
        "anchor-name" => {
            if value == "none" {
                return Some(Anchored::Names(Vec::new()));
            }
            let names: Vec<String> = value.split(',').map(|n| n.trim().to_string()).collect();
            names.iter().all(|n| dashed(n)).then_some(Anchored::Names(names))
        }
        "position-anchor" => match value {
            "auto" | "none" => Some(Anchored::Target(None)),
            v if dashed(v) => Some(Anchored::Target(Some(v.to_string()))),
            _ => None,
        },
        "position-area" => match value {
            "none" => Some(Anchored::Area(None)),
            v => area(v, false).map(|_| Anchored::Area(Some(v.split_whitespace().collect::<Vec<_>>().join(" ")))),
        },
        "position-try-fallbacks" | "position-try" => {
            if value == "none" {
                return Some(Anchored::Fallbacks(Vec::new()));
            }
            let mut out = Vec::new();
            for option in value.split(',') {
                let (mut flips, mut name) = (0u8, None);
                for w in option.split_whitespace() {
                    flips |= match w {
                        "flip-block" => 1,
                        "flip-inline" => 2,
                        "flip-start" => 4,
                        w if dashed(w) && name.is_none() => {
                            name = Some(w.to_string());
                            0
                        }
                        // position-try's order keyword.
                        "normal" | "most-width" | "most-height" | "most-block-size" | "most-inline-size" if property == "position-try" => 0,
                        _ => return None,
                    };
                }
                if flips != 0 || name.is_some() {
                    out.push((name, flips));
                }
            }
            Some(Anchored::Fallbacks(out))
        }
        _ => {
            let p = anchored_property(property)?;
            rule(p, value).map(|(r, fallback)| Anchored::Rule(r, fallback))
        }
    }
}

/// A `position-area`'s tracks in a horizontal-tb containing block (`rtl` its direction): the columns, then the rows it
/// spans, each a mask of 1 (left, top), 2 (center) and 4 (right, bottom). One keyword of one axis spans all of the
/// other, one of either axis (`center`, `start`...) is both; of two such, the first is the block axis's. None when it
/// is not one.
pub fn area(value: &str, rtl: bool) -> Option<[u8; 2]> {
    let (start, end) = if rtl { (4u8, 1u8) } else { (1, 4) };
    // A keyword's axis (0 x, 1 y, 2 either) and its tracks along x and along y.
    let keyword = |word: &str| -> Option<(usize, u8, u8)> {
        let word = word.strip_prefix("self-").unwrap_or(word);
        let (span, word) = match word.strip_prefix("span-") {
            Some(rest) => (true, rest.strip_prefix("self-").unwrap_or(rest)),
            None => (false, word),
        };
        let with = |track: u8| if span { track | 2 } else { track };
        Some(match word {
            "all" if span => (2, 7, 7),
            "center" if !span => (2, 2, 2),
            "left" => (0, with(1), 0),
            "right" => (0, with(4), 0),
            "x-start" | "inline-start" => (0, with(start), 0),
            "x-end" | "inline-end" => (0, with(end), 0),
            "top" | "y-start" | "block-start" => (1, 0, with(1)),
            "bottom" | "y-end" | "block-end" => (1, 0, with(4)),
            "start" => (2, with(start), with(1)),
            "end" => (2, with(end), with(4)),
            _ => return None,
        })
    };
    let words: Vec<&str> = value.split_whitespace().collect();
    match words[..] {
        [one] => Some(match keyword(one)? {
            (0, x, _) => [x, 7],
            (1, _, y) => [7, y],
            (_, x, y) => [x, y],
        }),
        [first, second] => match (keyword(first)?, keyword(second)?) {
            ((0, x, _), (1 | 2, _, y)) | ((1 | 2, _, y), (0, x, _)) => Some([x, y]),
            ((1, _, y), (2, x, _)) | ((2, x, _), (1, _, y)) => Some([x, y]),
            ((2, _, y), (2, x, _)) => Some([x, y]),
            _ => None,
        },
        _ => None,
    }
}

/// `anchor()` or `anchor-size()` in a value, alone or in a calc() sum with lengths.
fn rule(property: u8, value: &str) -> Option<(AnchorRule, String)> {
    let size = property >= 4;
    let function = if size { "anchor-size(" } else { "anchor(" };
    let at = value.find(function)?;
    // Its arguments, to the matching parenthesis.
    let open = at + function.len();
    let mut depth = 1;
    let mut close = None;
    for (i, ch) in value[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let args = &value[open..close];
    let (main, fallback) = match args.split_once(',') {
        Some((m, f)) => (m.trim(), Some(f.trim().to_string())),
        None => (args.trim(), None),
    };
    let mut name = None;
    let mut keyword = None;
    for w in main.split_whitespace() {
        if dashed(w) && name.is_none() {
            name = Some(w.to_string());
        } else if keyword.is_none() {
            keyword = Some(w);
        } else {
            return None;
        }
    }
    let vertical = property == 1 || property == 3 || property == 5;
    let along = if size {
        match keyword {
            None => f64::from(u8::from(vertical)),
            Some("width" | "inline" | "self-inline") => 0.0,
            Some("height" | "block" | "self-block") => 1.0,
            _ => return None,
        }
    } else {
        let start = property < 2;
        match keyword? {
            "left" if !vertical => 0.0,
            "right" if !vertical => 1.0,
            "top" if vertical => 0.0,
            "bottom" if vertical => 1.0,
            "start" | "self-start" => 0.0,
            "end" | "self-end" => 1.0,
            "center" => 0.5,
            "inside" => f64::from(u8::from(!start)),
            "outside" => f64::from(u8::from(start)),
            k => k.strip_suffix('%').and_then(|p| p.parse::<f64>().ok()).map(|p| p / 100.0)?,
        }
    };
    // The rest of the value, the call taken out: lengths added to it (a sum in calc(), or nothing).
    let rest = format!("{}{}", &value[..at], &value[close + 1..]);
    let rest = rest.trim();
    let offset = if rest.is_empty() {
        0.0
    } else {
        let inner = rest.strip_prefix("calc(").and_then(|r| r.strip_suffix(')'))?.trim();
        sum(inner)?
    };
    let fallback = fallback.unwrap_or_else(|| "auto".to_string());
    Some((AnchorRule { property, name, along, offset }, fallback))
}

/// `+ 4px - 2px` (what was around the call in a calc()): its pixels.
fn sum(s: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut sign = 1.0;
    for w in s.split_whitespace() {
        match w {
            "+" => sign = 1.0,
            "-" => sign = -1.0,
            w => {
                total += sign * crate::values::px(w)?;
                sign = 1.0;
            }
        }
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_read_an_edge_or_a_size_and_a_length() {
        let Some(Anchored::Rule(r, f)) = declaration("top", "calc(anchor(--a bottom) + 4px)") else { panic!() };
        assert_eq!((r.property, r.name.as_deref(), r.along, r.offset, f.as_str()), (1, Some("--a"), 1.0, 4.0, "auto"));
        let Some(Anchored::Rule(r, f)) = declaration("left", "anchor(center, 10px)") else { panic!() };
        assert_eq!((r.along, f.as_str()), (0.5, "10px"));
        let Some(Anchored::Rule(r, _)) = declaration("width", "anchor-size(width)") else { panic!() };
        assert_eq!((r.property, r.along), (4, 0.0));
        let Some(Anchored::Rule(r, _)) = declaration("bottom", "anchor(outside)") else { panic!() };
        assert_eq!(r.along, 0.0);
        assert!(declaration("top", "anchor(left)").is_none());
        assert!(declaration("top", "anchor(bottom) + 4px").is_none());
        let Some(Anchored::Fallbacks(f)) = declaration("position-try-fallbacks", "flip-block, flip-block flip-inline") else { panic!() };
        assert_eq!(f, vec![(None, 1), (None, 3)]);
        let Some(Anchored::Fallbacks(f)) = declaration("position-try", "most-width --a flip-block, --b") else { panic!() };
        assert_eq!(f, vec![(Some("--a".into()), 1), (Some("--b".into()), 0)]);
        assert!(declaration("position-try-fallbacks", "--a --b").is_none());
        let tried = AnchorTry { target: None, rules: vec![r.clone()], lengths: vec![(0, None), (6, Some([1.5, 20.0]))], alignment: [2, 0], zone: Some(AnchorZone { tracks: [7, 1], autos: 5, ways: 9 }) };
        let mut spec = AnchorSpec { names: vec!["--a".into()], target: Some("--b".into()), rules: vec![r], fallbacks: vec![1, TRY | 2], tries: vec![tried], ..AnchorSpec::default() };
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()), Some(spec.clone()));
        spec.tries.clear();
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()), None);
    }

    /// `position-area`'s keywords, as Chromium 158 reads them (WPT css-anchor-position `position-area-align-justify`).
    #[test]
    fn an_area_spans_tracks_of_both_axes() {
        assert_eq!(area("top left", false), Some([1, 1]));
        assert_eq!(area("left top", false), Some([1, 1]));
        assert_eq!(area("top center", false), Some([2, 1]));
        assert_eq!(area("top span-left", false), Some([3, 1]));
        assert_eq!(area("span-bottom right", false), Some([4, 6]));
        assert_eq!(area("span-all", false), Some([7, 7]));
        assert_eq!(area("center", false), Some([2, 2]));
        // One keyword of one axis: all of the other.
        assert_eq!(area("bottom", false), Some([7, 4]));
        assert_eq!(area("span-x-start", true), Some([6, 7]));
        // Logical: block axis first, the inline start on the right in rtl.
        assert_eq!(area("start end", false), Some([4, 1]));
        assert_eq!(area("block-end inline-start", true), Some([4, 4]));
        assert_eq!(area("start", true), Some([4, 1]));
        assert_eq!(area("span-self-start span-self-end", false), Some([6, 3]));
        for invalid in ["left right", "top bottom", "span-center", "all", "top left center", "", "middle"] {
            assert_eq!(area(invalid, false), None, "{invalid}");
        }
        let Some(Anchored::Area(Some(kept))) = declaration("position-area", "top   span-left") else { panic!() };
        assert_eq!(kept, "top span-left");
        assert!(matches!(declaration("position-area", "none"), Some(Anchored::Area(None))));
        assert!(declaration("position-area", "left right").is_none());
    }
}
