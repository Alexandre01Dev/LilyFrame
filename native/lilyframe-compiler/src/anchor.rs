//! CSS anchor positioning (CSS Anchor Positioning 1): what an element names itself (`anchor-name`), which anchor its
//! functions default to (`position-anchor`), its insets and sizes that read an anchor's box (`anchor()`,
//! `anchor-size()`), and the flips it tries when it overflows (`position-try-fallbacks`).
//!
//! The compiler has no layout: it keeps each such inset or size as a rule (an edge or a size of the anchor, a fraction
//! along it, plus a length), compiles the declaration's fallback (the function's own, else `auto`), and the host
//! resolves the rules once the anchors are laid out (RECORD prop ANCHOR), laying the page out again with them.

/// An inset or a size read from an anchor's box.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchorRule {
    /// The property: 0 left, 1 top, 2 right, 3 bottom, 4 width, 5 height.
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
    /// `position-try-fallbacks`, each a flip: bit 0 flip-block, bit 1 flip-inline (bit 2 flip-start is not kept).
    pub fallbacks: Vec<u8>,
}

impl AnchorSpec {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.rules.is_empty()
    }

    /// Its record's body: lines of text (`n <names>`, `t <name>`, `r <property> <name or -> <along> <offset>`,
    /// `f <flips>`).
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
        if !self.fallbacks.is_empty() {
            s += &format!("f {}\n", self.fallbacks.iter().map(u8::to_string).collect::<Vec<_>>().join(" "));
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
                    if property > 5 || !along.is_finite() || !offset.is_finite() {
                        return None;
                    }
                    spec.rules.push(AnchorRule { property, name: (name != "-").then(|| name.to_string()), along, offset });
                }
                "f" => spec.fallbacks = words.map(|w| w.parse().ok()).collect::<Option<Vec<u8>>>()?,
                _ => return None,
            }
        }
        Some(spec)
    }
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
    Fallbacks(Vec<u8>),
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
        "position-try-fallbacks" | "position-try" => {
            if value == "none" {
                return Some(Anchored::Fallbacks(Vec::new()));
            }
            let mut out = Vec::new();
            for option in value.split(',') {
                let mut flips = 0u8;
                for w in option.split_whitespace() {
                    flips |= match w {
                        "flip-block" => 1,
                        "flip-inline" => 2,
                        "flip-start" => 4,
                        // position-try's order keyword.
                        "normal" | "most-width" | "most-height" | "most-block-size" | "most-inline-size" if property == "position-try" => 0,
                        _ => return None,
                    };
                }
                if flips != 0 {
                    out.push(flips);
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
        assert_eq!(f, vec![1, 3]);
        let spec = AnchorSpec { names: vec!["--a".into()], target: Some("--b".into()), rules: vec![r], fallbacks: f };
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()), Some(spec));
    }
}
