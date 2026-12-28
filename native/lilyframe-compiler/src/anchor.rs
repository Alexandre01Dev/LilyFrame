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

/// A step of a formula, in postfix order.
#[derive(Clone, Debug, PartialEq)]
pub enum AnchorTerm {
    /// Pixels and a percentage.
    Length(f64, f64),
    /// An anchor's edge or size, as a rule's; the `fallback` next terms are what stands when it is not found.
    Anchor { size: bool, name: Option<String>, along: f64, fallback: u8 },
    Add,
    Subtract,
    Multiply(f64),
    Min,
    Max,
}

/// A value that reads anchors in a way no rule says: several of them, `min()` and its like, a percentage, or a property that
/// is no rule's (`min-width: anchor-size(width)`). Compiled as the property's initial value: the layout alone reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchorFormula {
    /// [`anchored_property`].
    pub property: u8,
    pub terms: Vec<AnchorTerm>,
}

/// Most terms in a formula (the core's `MAX_ANCHOR_TERMS`).
const MAX_TERMS: usize = 48;

impl AnchorFormula {
    /// [`AnchorRule::resolve`].
    pub fn resolve(&mut self, around: Flow, own: Flow) {
        let axis = usize::from(self.property & 1);
        for term in &mut self.terms {
            if let AnchorTerm::Anchor { size, along, .. } = term {
                *along = physical(*along, if *size { None } else { Some(axis) }, around, own);
            }
        }
    }

    /// The anchors it names.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.terms.iter().filter_map(|term| if let AnchorTerm::Anchor { name, .. } = term { name.as_deref() } else { None })
    }

    fn line(&self) -> String {
        let terms = self.terms.iter().map(|term| match term {
            AnchorTerm::Length(px, percent) => format!(" l {px} {percent}"),
            AnchorTerm::Anchor { size, name, along, fallback } => format!(" {} {} {along} {fallback}", if *size { "s" } else { "e" }, name.as_deref().unwrap_or("-")),
            AnchorTerm::Add => " +".into(),
            AnchorTerm::Subtract => " -".into(),
            AnchorTerm::Multiply(by) => format!(" * {by}"),
            AnchorTerm::Min => " <".into(),
            AnchorTerm::Max => " >".into(),
        });
        format!("m {}{}\n", self.property, terms.collect::<String>())
    }

    fn read<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let property = words.next()?.parse().ok().filter(|p| *p <= 13)?;
        let mut terms = Vec::new();
        while let Some(word) = words.next() {
            let mut number = || words.next()?.parse::<f64>().ok().filter(|n| n.is_finite());
            terms.push(match word {
                "l" => AnchorTerm::Length(number()?, number()?),
                "s" | "e" => {
                    let name = Some(words.next()?).filter(|n| *n != "-").map(str::to_string);
                    let along = words.next()?.parse().ok().filter(|n: &f64| n.is_finite())?;
                    AnchorTerm::Anchor { size: word == "s", name, along, fallback: words.next()?.parse().ok()? }
                }
                "+" => AnchorTerm::Add,
                "-" => AnchorTerm::Subtract,
                "*" => AnchorTerm::Multiply(number()?),
                "<" => AnchorTerm::Min,
                ">" => AnchorTerm::Max,
                _ => return None,
            });
        }
        (1..=MAX_TERMS).contains(&terms.len()).then_some(Self { property, terms })
    }
}

/// An element's anchor positioning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorSpec {
    /// The names it is an anchor by (`anchor-name`).
    pub names: Vec<String>,
    /// Its default anchor (`position-anchor`).
    pub target: Option<String>,
    pub rules: Vec<AnchorRule>,
    /// The properties whose values no rule says, none of them a rule's too.
    pub formulas: Vec<AnchorFormula>,
    /// `position-try-fallbacks`, each a flip: bit 0 flip-block, bit 1 flip-inline (bit 2 flip-start is not kept); with
    /// [`TRY`], of the next of `tries`.
    pub fallbacks: Vec<u8>,
    /// The @position-try rules among them, made when the element's node is built (`compiler::finish::position_tries`).
    pub tries: Vec<AnchorTry>,
    /// `position-try-order`: 0 normal, 1 most-width, 2 most-height; 3 most-inline-size and 4 most-block-size, one of the two others
    /// once the element's node is built.
    pub order: u8,
    /// `position-try-fallbacks` as declared: the @position-try rule each names, or the `position-area` it is (`is_area`), and its
    /// flips ([`FLIP_START`] and its like among them). Never in its record.
    pub declared: Vec<(Option<String>, u8)>,
    /// `position-area`, its keywords as written: made rules and self-alignment when the element's node is built
    /// (`compiler::finish::position_area`), never in its record.
    pub area: Option<String>,
    /// That area as the core lays the box out in it.
    pub zone: Option<AnchorZone>,
    /// `position-visibility` as the core's record has it: 1 without `anchor-visible`, 2 with `no-overflow`, 8 with `anchor-valid`
    /// (0 is the initial `anchor-visible`; 8 only where the box reads its default anchor); 4 on an anchor that is not visible (`visibility`), set when the element's node is built.
    pub visibility: u8,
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

/// Flips the core does not make, made of the others or of the box's own values as its fallbacks are (`position_fallbacks`): across
/// the diagonal from the start corner, and along the axes x and y.
pub const FLIP_START: u8 = 4;
pub const FLIP_X: u8 = 8;
pub const FLIP_Y: u8 = 16;

/// Whether what a fallback names is a `position-area`, not an @position-try rule.
pub fn is_area(name: &str) -> bool {
    !name.starts_with("--")
}

/// A `position-area` across the diagonal of the start corner: of the top left one and the bottom right one (`main`), or of the
/// two others.
pub fn turned_area(value: &str, main: bool) -> String {
    let turned = |word: &str| -> String {
        let (span, word) = word.strip_prefix("span-").map_or(("", word), |rest| ("span-", rest));
        let sides = if main { [("left", "top"), ("right", "bottom")] } else { [("left", "bottom"), ("right", "top")] };
        for (x, y) in sides.into_iter().chain([("x-", "y-"), ("inline-", "block-")]) {
            for (from, to) in [(x, y), (y, x)] {
                if let Some(rest) = word.strip_prefix(from) {
                    return format!("{span}{to}{rest}");
                }
            }
        }
        format!("{span}{word}")
    };
    // (Of two of either axis, the first is the block axis's.)
    value.split_whitespace().rev().map(turned).collect::<Vec<_>>().join(" ")
}

/// A property of [`anchored_property`] across that diagonal: an inset, a margin, a size.
fn turned_property(property: u8, main: bool) -> u8 {
    let side = |at: u8| if main { at ^ 1 } else { 3 - at };
    match property {
        0..=3 => side(property),
        6..=9 => 6 + side(property - 6),
        _ => property ^ 1,
    }
}

/// What a rule or a term reads of an anchor, across it.
fn turned_along(along: f64, size: bool, main: bool) -> f64 {
    match (along < LOGICAL, size) {
        (true, true) => 1.0 - along,
        (true, false) if !main => 1.0 - along,
        // (`block` for `inline`: the edges are of their flow.)
        (false, true) => LOGICAL + f64::from((along - LOGICAL) as u8 ^ 1),
        _ => along,
    }
}

/// What a box is laid out with under an @position-try rule: its whole anchor positioning, and what else differs from its
/// own style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorTry {
    pub target: Option<String>,
    pub rules: Vec<AnchorRule>,
    pub formulas: Vec<AnchorFormula>,
    /// The insets, width and height (a rule's properties 0 to 5), the margins, the minimums and the maximums
    /// ([`anchored_property`]): None for auto and none, else pixels and a percentage.
    pub lengths: Vec<(u8, Option<[f64; 2]>)>,
    /// `justify-self` and `align-self`: 1 start, 2 end, 3 center, 4 stretch, 5 normal; 0 as its style has it.
    pub alignment: [u8; 2],
    /// Its `position-area` ([`AnchorSpec::zone`]).
    pub zone: Option<AnchorZone>,
}

/// An `anchor-scope` around an element, or its own (CSS Anchor Positioning 1 §2.3): the names it keeps in its element, None for
/// `all`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchorScope {
    pub names: Option<Vec<String>>,
    pub of: crate::html::ElementId,
}

/// `anchor-scope`, lowercased: none, `all` or its names; None when it is invalid.
pub fn scope(value: &str) -> Option<Option<Option<Vec<String>>>> {
    Some(match value {
        "none" => None,
        "all" => Some(None),
        _ => {
            let names: Vec<String> = value.split(',').map(|name| name.trim().to_string()).collect();
            if !names.iter().all(|name| dashed(name)) {
                return None;
            }
            Some(Some(names))
        }
    })
}

/// The name an anchor in these scopes, the innermost last, is known by, and those that look for it with it: a scope's names are its
/// own (`--a@12`, which no page can write).
fn scoped(name: &mut String, scopes: &[AnchorScope]) {
    if let Some(scope) = scopes.iter().rev().find(|scope| scope.names.as_ref().is_none_or(|names| names.contains(name))) {
        name.push('@');
        name.push_str(&scope.of.to_string());
    }
}

impl AnchorSpec {
    /// Its names as the scopes it is in have them, its element's own among them (for those it looks for too: Edge 159).
    pub fn in_scopes(&mut self, scopes: &[AnchorScope]) {
        self.names.iter_mut().for_each(|name| scoped(name, scopes));
        let rules = |rules: &mut Vec<AnchorRule>| rules.iter_mut().filter_map(|rule| rule.name.as_mut()).for_each(|name| scoped(name, scopes));
        let formulas = |formulas: &mut Vec<AnchorFormula>| {
            for term in formulas.iter_mut().flat_map(|formula| &mut formula.terms) {
                if let AnchorTerm::Anchor { name: Some(name), .. } = term {
                    scoped(name, scopes);
                }
            }
        };
        self.target.iter_mut().for_each(|name| scoped(name, scopes));
        rules(&mut self.rules);
        formulas(&mut self.formulas);
        for tried in &mut self.tries {
            tried.target.iter_mut().for_each(|name| scoped(name, scopes));
            rules(&mut tried.rules);
            formulas(&mut tried.formulas);
        }
    }

    /// Its values across the diagonal of the start corner (`flip-start`), before they are resolved.
    pub fn turn(&mut self, main: bool) {
        for rule in &mut self.rules {
            // (A rule's 6 and 7 are the axes it is centered in.)
            (rule.along, rule.property) = (turned_along(rule.along, matches!(rule.property, 4 | 5), main), if rule.property > 5 { rule.property ^ 1 } else { turned_property(rule.property, main) });
        }
        for formula in &mut self.formulas {
            formula.property = turned_property(formula.property, main);
            for term in &mut formula.terms {
                if let AnchorTerm::Anchor { size, along, .. } = term {
                    *along = turned_along(*along, *size, main);
                }
            }
        }
        self.area = self.area.as_deref().map(|area| turned_area(area, main));
    }

    /// Whether it reads its default anchor (Edge 159: `anchor-valid` asks for that one alone).
    pub fn reads_default(&self) -> bool {
        let named = |term: &AnchorTerm| matches!(term, AnchorTerm::Anchor { name: None, .. });
        self.area.is_some() || self.zone.is_some() || self.rules.iter().any(|rule| rule.name.is_none()) || self.formulas.iter().any(|formula| formula.terms.iter().any(named))
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.places()
    }

    /// Whether one of `properties` reads an anchor.
    pub fn anchors(&self, properties: &[u8]) -> bool {
        self.rules.iter().any(|r| properties.contains(&r.property)) || self.formulas.iter().any(|m| properties.contains(&m.property))
    }

    /// Forgets what these properties read (a later declaration of theirs).
    pub fn forget(&mut self, properties: &[u8]) {
        self.rules.retain(|r| !properties.contains(&r.property));
        self.formulas.retain(|m| !properties.contains(&m.property));
    }

    /// Whether anchors place its box: by its own rules, by those of a fallback, or by a default anchor alone (the scrollable
    /// containing block).
    pub fn places(&self) -> bool {
        !self.rules.is_empty() || !self.formulas.is_empty() || !self.tries.is_empty() || self.target.is_some() || self.visibility & (2 | 8) != 0
    }

    /// Its record's body: lines of text (`n <names>`, `t <name>`, `r <property> <name or -> <along> <offset>`,
    /// `a <columns> <rows> <automatic insets> <ways>`, `f <flips>`; each try after them, `y <name or -> <justify> <align>`, its lengths `l <property> auto` or `l
    /// <property> <pixels> <percentage>`, its rules, its formulas and its area). A formula: `m <property>` then its terms, `l
    /// <pixels> <percentage>`, `e` (an edge) or `s` (a size) `<name or -> <along> <fallback terms>`, `+`, `-`, `* <number>`, `<`
    /// (minimum), `>` (maximum).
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
        self.formulas.iter().for_each(|m| s += &m.line());
        if let Some(zone) = &self.zone {
            s += &zone.line();
        }
        if self.visibility != 0 {
            s += &format!("v {}\n", self.visibility);
        }
        if !self.fallbacks.is_empty() {
            s += &format!("f {}\n", self.fallbacks.iter().map(u8::to_string).collect::<Vec<_>>().join(" "));
        }
        if self.order != 0 {
            s += &format!("o {}\n", self.order);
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
            t.formulas.iter().for_each(|m| s += &m.line());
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
                "m" => {
                    let formula = AnchorFormula::read(words)?;
                    spec.tries.last_mut().map_or(&mut spec.formulas, |t| &mut t.formulas).push(formula);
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
                    let property: u8 = words.next()?.parse().ok().filter(|p| *p <= 13)?;
                    let length = match words.next()? {
                        "auto" => None,
                        px => Some([px.parse().ok()?, words.next()?.parse().ok()?]).filter(|l: &[f64; 2]| l.iter().all(|v| v.is_finite())),
                    };
                    spec.tries.last_mut()?.lengths.push((property, length));
                }
                "v" => spec.visibility = words.next()?.parse().ok().filter(|v| (1..=15).contains(v))?,
                "o" => spec.order = words.next()?.parse().ok().filter(|o| (1..=2).contains(o))?,
                "f" => spec.fallbacks = words.map(|w| w.parse().ok()).collect::<Option<Vec<u8>>>()?,
                _ => return None,
            }
        }
        (spec.fallbacks.iter().filter(|f| **f & TRY != 0).count() == spec.tries.len()).then_some(spec)
    }
}

/// Whether a property names an anchor, or where its element goes around one.
pub fn names_one(property: &str) -> bool {
    matches!(property, "anchor-name" | "position-anchor" | "position-area" | "position-try-fallbacks" | "position-try-order" | "position-try" | "position-visibility")
}

/// `position-try-order`'s keywords ([`AnchorSpec::order`]).
fn order(word: &str) -> Option<u8> {
    ["normal", "most-width", "most-height", "most-inline-size", "most-block-size"].iter().position(|w| *w == word).map(|at| at as u8)
}

/// Gives `to` what `from` has of one of these properties ([`names_one`]).
pub fn copy(property: &str, from: &AnchorSpec, to: &mut AnchorSpec) {
    match property {
        "anchor-name" => to.names = from.names.clone(),
        "position-anchor" => to.target = from.target.clone(),
        "position-area" => to.area = from.area.clone(),
        "position-visibility" => to.visibility = from.visibility & 11,
        "position-try-order" => to.order = from.order,
        "position-try-fallbacks" => to.declared = from.declared.clone(),
        _ => (to.declared, to.order) = (from.declared.clone(), from.order),
    }
}

/// The properties whose values may read an anchor, by number; a rule's are the first six.
pub fn anchored_property(property: &str) -> Option<u8> {
    Some(match property {
        "left" => 0,
        "top" => 1,
        "right" => 2,
        "bottom" => 3,
        "width" => 4,
        "height" => 5,
        "margin-left" => 6,
        "margin-top" => 7,
        "margin-right" => 8,
        "margin-bottom" => 9,
        "min-width" => 10,
        "min-height" => 11,
        "max-width" => 12,
        "max-height" => 13,
        _ => return None,
    })
}

/// What a declaration of anchor positioning holds.
pub enum Anchored {
    Names(Vec<String>),
    Target(Option<String>),
    /// Each @position-try rule's name, and its flips; with `position-try`'s order.
    Fallbacks(Vec<(Option<String>, u8)>, Option<u8>),
    Order(u8),
    /// `position-area`'s keywords, none for `none`.
    Area(Option<String>),
    /// `position-visibility` ([`AnchorSpec::visibility`]).
    Visibility(u8),
    /// A rule and the value compiled meanwhile (the function's fallback, else auto).
    Rule(AnchorRule, String),
    Formula(AnchorFormula),
    /// Valid, but it reads no anchor there is (`left: anchor(top)`): the property's initial value.
    Invalid,
}

/// The initial value of a property of [`anchored_property`]'s.
pub fn initial(property: &str) -> &'static str {
    if property.starts_with("margin") {
        "0"
    } else if property.starts_with("max-") {
        "none"
    } else {
        "auto"
    }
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
            v => area(v, Flow::default(), Flow::default()).map(|_| Anchored::Area(Some(v.split_whitespace().collect::<Vec<_>>().join(" ")))),
        },
        // (Not `anchors-valid`, which Edge 159 refuses.)
        "position-visibility" if value == "always" => Some(Anchored::Visibility(1)),
        "position-visibility" => {
            let (mut said, mut words) = (0u8, value.split_whitespace().peekable());
            words.peek()?;
            for word in words {
                let bit = match word {
                    "anchor-visible" | "anchors-visible" => 1,
                    "no-overflow" => 2,
                    "anchor-valid" => 8,
                    _ => return None,
                };
                if said & bit != 0 {
                    return None;
                }
                said |= bit;
            }
            // (Kept as what it does without: `ANCHOR_UNSEEN_SHOWS`.)
            Some(Anchored::Visibility(said ^ 1))
        }
        "position-try-order" => order(value).map(Anchored::Order),
        "position-try-fallbacks" | "position-try" => {
            let whole = property == "position-try";
            // (The shorthand's order is before its first place.)
            let first = value.split_ascii_whitespace().next().filter(|_| whole).and_then(order);
            let value = first.map_or(value, |_| value.split_once(char::is_whitespace).map_or("none", |(_, rest)| rest.trim()));
            let first = whole.then_some(first.unwrap_or(0));
            if value == "none" {
                return Some(Anchored::Fallbacks(Vec::new(), first));
            }
            let mut out = Vec::new();
            for option in value.split(',') {
                if area(option, Flow::default(), Flow::default()).is_some() {
                    out.push((Some(option.split_whitespace().collect::<Vec<_>>().join(" ")), 0));
                    continue;
                }
                let (mut flips, mut name) = (0u8, None);
                for w in option.split_whitespace() {
                    // (In their order: one before `flip-start` flips the other axis of what that gives.)
                    if w == "flip-start" {
                        flips = flips >> 1 & (1 | FLIP_X) | (flips & (1 | FLIP_X)) << 1 | flips & FLIP_START;
                    }
                    flips |= match w {
                        "flip-block" => 1,
                        "flip-inline" => 2,
                        "flip-start" => FLIP_START,
                        "flip-x" => FLIP_X,
                        "flip-y" => FLIP_Y,
                        w if dashed(w) && name.is_none() => {
                            name = Some(w.to_string());
                            0
                        }
                        _ => return None,
                    };
                }
                if flips != 0 || name.is_some() {
                    out.push((name, flips));
                }
            }
            Some(Anchored::Fallbacks(out, first))
        }
        _ => {
            let p = anchored_property(property)?;
            // (The whole value is read first: a rule is a formula of one anchor, a length added.)
            let formula = formula(p, value)?;
            match rule(p, value) {
                Some((r, fallback)) if !fallback.contains("anchor") => Some(Anchored::Rule(r, fallback)),
                _ => Some(formula),
            }
        }
    }
}

/// Which way a box's lines and blocks go: its writing mode and its direction (CSS Writing Modes 4 §6.4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    /// Its lines are vertical.
    pub vertical: bool,
    /// They run to the left, or up; its blocks to the left.
    pub inline_reversed: bool,
    pub block_reversed: bool,
}

impl Flow {
    pub fn of(writing_mode: &str, direction: &str) -> Self {
        Self {
            vertical: writing_mode != "horizontal-tb",
            inline_reversed: (writing_mode == "sideways-lr") != (direction == "rtl"),
            block_reversed: matches!(writing_mode, "vertical-rl" | "sideways-rl"),
        }
    }

    /// Whether its start corner is on the diagonal of the top left one.
    pub fn corner_is_main(self) -> bool {
        self.reversed(0) == self.reversed(1)
    }

    /// Whether the axis x (0) or y (1) runs to the left or up.
    fn reversed(self, axis: usize) -> bool {
        if (axis == 1) == self.vertical { self.inline_reversed } else { self.block_reversed }
    }
}

/// A `position-area`'s tracks in a containing block of flow `around`, for a box of flow `own` (what the `self-` keywords are
/// of): the columns, then the rows it spans, each a mask of 1 (left, top), 2 (center) and 4 (right, bottom). One keyword of
/// one axis spans all of the other, one of either axis (`center`, `start`...) is both; of two such, the first is the block
/// axis's. None when it is not one.
pub fn area(value: &str, around: Flow, own: Flow) -> Option<[u8; 2]> {
    // A keyword's axis (0 x, 1 y, 2 either), its tracks along x and along y, and the flow it is of.
    let keyword = |word: &str| -> Option<(usize, u8, u8, Flow)> {
        let (span, word) = word.strip_prefix("span-").map_or((false, word), |rest| (true, rest));
        let (flow, word) = match word.strip_prefix("self-") {
            Some(rest) => (own, rest),
            None => match word {
                "x-self-start" => (own, "x-start"),
                "x-self-end" => (own, "x-end"),
                "y-self-start" => (own, "y-start"),
                "y-self-end" => (own, "y-end"),
                "inline-self-start" => (own, "inline-start"),
                "inline-self-end" => (own, "inline-end"),
                "block-self-start" => (own, "block-start"),
                "block-self-end" => (own, "block-end"),
                word => (around, word),
            },
        };
        let with = |track: u8| if span { track | 2 } else { track };
        // The first or last tracks of an axis in that flow.
        let side = |axis: usize, end: bool| with(if flow.reversed(axis) != end { 4 } else { 1 });
        let (inline, block) = if flow.vertical { (1, 0) } else { (0, 1) };
        let one = |axis: usize, end: bool| if axis == 0 { (0, side(0, end), 0, flow) } else { (1, 0, side(1, end), flow) };
        Some(match word {
            "all" if span => (2, 7, 7, flow),
            "center" if !span => (2, 2, 2, flow),
            "left" => (0, with(1), 0, flow),
            "right" => (0, with(4), 0, flow),
            "top" => (1, 0, with(1), flow),
            "bottom" => (1, 0, with(4), flow),
            "x-start" => one(0, false),
            "x-end" => one(0, true),
            "y-start" => one(1, false),
            "y-end" => one(1, true),
            "inline-start" => one(inline, false),
            "inline-end" => one(inline, true),
            "block-start" => one(block, false),
            "block-end" => one(block, true),
            "start" => (2, side(0, false), side(1, false), flow),
            "end" => (2, side(0, true), side(1, true), flow),
            _ => return None,
        })
    };
    let words: Vec<&str> = value.split_whitespace().collect();
    match words[..] {
        [one] => Some(match keyword(one)? {
            (0, x, _, _) => [x, 7],
            (1, _, y, _) => [7, y],
            (_, x, y, _) => [x, y],
        }),
        [first, second] => match (keyword(first)?, keyword(second)?) {
            ((0, x, ..), (1 | 2, _, y, _)) | ((1 | 2, _, y, _), (0, x, ..)) => Some([x, y]),
            ((1, _, y, _), (2, x, ..)) | ((2, x, ..), (1, _, y, _)) => Some([x, y]),
            // (The block axis's first: the columns, in a vertical flow.)
            ((2, first_x, first_y, flow), (2, x, y, _)) => Some(if flow.vertical { [first_x, y] } else { [x, first_y] }),
            _ => None,
        },
        _ => None,
    }
}

/// What `AnchorRule::along` holds of an edge or a size named by a flow (`start`, `self-block`) until that flow is known
/// (`AnchorRule::resolve`): past any percentage, the place of its name.
const LOGICAL: f64 = 1e6;

/// The same of an edge given as a percentage, which goes from that flow's start (Chromium 152, measured): this, plus the
/// fraction, itself kept to a millionth.
const PERCENTAGE: f64 = 1e9;

fn logical_along(word: &str, words: &[&str; 4]) -> Option<f64> {
    words.iter().position(|w| *w == word).map(|at| LOGICAL + at as f64)
}

impl AnchorRule {
    /// The edge or the size a flow names made physical: `around` its containing block's, `own` the box's (`self-`).
    pub fn resolve(&mut self, around: Flow, own: Flow) {
        self.along = physical(self.along, (self.property < 4).then_some(usize::from(self.property & 1)), around, own);
    }
}

/// An `along` made physical: an edge's on an axis, or a size's (none).
fn physical(along: f64, axis: Option<usize>, around: Flow, own: Flow) -> f64 {
    if along < LOGICAL {
        return along;
    }
    if along > PERCENTAGE / 2.0 {
        let part = ((along - PERCENTAGE) * 1e6).round() / 1e6;
        return if axis.is_some_and(|axis| around.reversed(axis)) { 1.0 - part } else { part };
    }
    let at = (along - LOGICAL) as u8;
    let (flow, second) = (if at & 2 != 0 { own } else { around }, at & 1 != 0);
    f64::from(u8::from(axis.map_or(flow.vertical, |axis| flow.reversed(axis)) != second))
}

/// A whole value as a formula: `anchor()` in an inset, `anchor-size()` in any of the properties, in `calc()`, `min()`, `max()`
/// and `clamp()` with lengths, percentages and numbers. None when it does not parse.
fn formula(property: u8, value: &str) -> Option<Anchored> {
    let mut parser = FormulaParser { property, rest: value.trim(), depth: 0 };
    if !["calc(", "min(", "max(", "clamp(", "anchor(", "anchor-size("].iter().any(|f| parser.rest.starts_with(f)) {
        return None;
    }
    let read = parser.factor()?;
    if !parser.rest.trim().is_empty() {
        return None;
    }
    match read {
        Value::Terms(terms) if terms.len() <= MAX_TERMS => Some(Anchored::Formula(AnchorFormula { property, terms })),
        Value::Invalid => Some(Anchored::Invalid),
        _ => None,
    }
}

/// What a part of a formula is: a number, the terms that leave a length, or a length that is none.
enum Value {
    Number(f64),
    Terms(Vec<AnchorTerm>),
    Invalid,
}

impl Value {
    /// Two lengths then a step; two numbers added, subtracted or compared.
    fn with(self, other: Value, step: AnchorTerm) -> Option<Value> {
        Some(match (self, other) {
            (Value::Number(a), Value::Number(b)) => Value::Number(match step {
                AnchorTerm::Add => a + b,
                AnchorTerm::Subtract => a - b,
                AnchorTerm::Min => a.min(b),
                _ => a.max(b),
            }),
            (Value::Number(_), _) | (_, Value::Number(_)) => return None,
            (Value::Terms(mut terms), Value::Terms(more)) => {
                terms.extend(more);
                terms.push(step);
                Value::Terms(terms)
            }
            _ => Value::Invalid,
        })
    }

    fn times(self, by: f64) -> Value {
        match self {
            Value::Number(n) => Value::Number(n * by),
            Value::Terms(mut terms) => {
                terms.push(AnchorTerm::Multiply(by));
                Value::Terms(terms)
            }
            Value::Invalid => Value::Invalid,
        }
    }
}

struct FormulaParser<'a> {
    property: u8,
    rest: &'a str,
    /// How many functions it is in.
    depth: usize,
}

impl<'a> FormulaParser<'a> {
    fn eat(&mut self, word: char) -> bool {
        let rest = self.rest.trim_start().strip_prefix(word);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn sum(&mut self) -> Option<Value> {
        let mut value = self.product()?;
        loop {
            // (Spaces on both sides, CSS Values 4 §10.8.)
            let next = self.rest.trim_start();
            let step = match next.as_bytes() {
                [b'+', b' ', ..] => AnchorTerm::Add,
                [b'-', b' ', ..] => AnchorTerm::Subtract,
                _ => return Some(value),
            };
            self.rest = &next[1..];
            value = value.with(self.product()?, step)?;
        }
    }

    fn product(&mut self) -> Option<Value> {
        let mut value = self.factor()?;
        loop {
            if self.eat('*') {
                value = match (value, self.factor()?) {
                    (Value::Number(by), other) | (other, Value::Number(by)) => other.times(by),
                    _ => return None,
                };
            } else if self.eat('/') {
                let Value::Number(by) = self.factor()? else { return None };
                if by == 0.0 {
                    return None;
                }
                value = value.times(1.0 / by);
            } else {
                return Some(value);
            }
        }
    }

    fn factor(&mut self) -> Option<Value> {
        self.rest = self.rest.trim_start();
        let Some(open) = self.rest.find(|c: char| c == '(' || c == ',' || c == ')' || c.is_whitespace() || c == '*' || c == '/').filter(|at| self.rest[*at..].starts_with('(')) else {
            return self.leaf();
        };
        let (name, whole) = (&self.rest[..open], self.rest);
        self.depth += 1;
        if self.depth > MAX_TERMS {
            return None;
        }
        self.rest = &self.rest[open + 1..];
        let value = match name {
            "" | "calc" => self.sum()?,
            "min" | "max" => {
                let mut value = self.sum()?;
                while self.eat(',') {
                    value = value.with(self.sum()?, if name == "min" { AnchorTerm::Min } else { AnchorTerm::Max })?;
                }
                value
            }
            "clamp" => {
                let least = self.sum()?;
                let value = self.eat(',').then(|| self.sum())??;
                let most = self.eat(',').then(|| self.sum())??;
                least.with(value.with(most, AnchorTerm::Min)?, AnchorTerm::Max)?
            }
            "anchor" | "anchor-size" => self.anchor(name == "anchor-size")?,
            // Another function, of lengths alone.
            _ => {
                let mut depth = 0;
                let end = whole.char_indices().find_map(|(at, c)| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    (c == ')' && depth == 0).then_some(at)
                })?;
                self.rest = &whole[end..];
                let (px, percent) = crate::values::math_length(&whole[..=end])?;
                Value::Terms(vec![AnchorTerm::Length(px, percent)])
            }
        };
        self.depth -= 1;
        // (The end of the style sheet closes what is open, CSS Syntax 3 §5.4.8.)
        (self.eat(')') || self.rest.trim().is_empty()).then_some(value)
    }

    fn leaf(&mut self) -> Option<Value> {
        let end = self.rest.find(|c: char| matches!(c, ',' | ')' | '*' | '/') || c.is_whitespace()).unwrap_or(self.rest.len());
        let word = &self.rest[..end];
        self.rest = &self.rest[end..];
        if let Ok(number) = word.parse::<f64>() {
            return number.is_finite().then_some(Value::Number(number));
        }
        let (px, percent) = match word.strip_suffix('%') {
            Some(percent) => (0.0, percent.parse().ok()?),
            None => match crate::values::px(word) {
                Some(px) => (px, 0.0),
                // (Of the element's font or of the window: `Compilation::apply` reads the value again with it in pixels.)
                None => (relative(word)?, 0.0),
            },
        };
        Some(Value::Terms(vec![AnchorTerm::Length(px, percent)]))
    }

    /// `anchor()` or `anchor-size()` after its parenthesis, to the one that closes it: its own terms, then its fallback's;
    /// only the fallback's when it reads no edge of this property's axis.
    fn anchor(&mut self, size: bool) -> Option<Value> {
        if !size && self.property >= 4 {
            return None;
        }
        let end = self.rest.find([',', ')']).unwrap_or(self.rest.len());
        let main = &self.rest[..end];
        self.rest = &self.rest[end..];
        let read = anchor_arguments(self.property, size, main)?;
        // (A fallback may be a length or a percentage without calc(), and a 0.)
        let fallback = match self.eat(',').then(|| self.sum()) {
            Some(value) => Some(match value? {
                Value::Number(n) if n == 0.0 => Value::Terms(vec![AnchorTerm::Length(0.0, 0.0)]),
                Value::Number(_) => return None,
                value => value,
            }),
            None => None,
        };
        let Some((name, along)) = read else { return Some(fallback.unwrap_or(Value::Invalid)) };
        let rest = match fallback {
            Some(Value::Terms(terms)) if terms.len() < MAX_TERMS => terms,
            Some(Value::Terms(_)) => return None,
            _ => Vec::new(),
        };
        let mut terms = vec![AnchorTerm::Anchor { size, name, along, fallback: rest.len() as u8 }];
        terms.extend(rest);
        Some(Value::Terms(terms))
    }
}

/// A length in a unit that is not of pixels: its number.
fn relative(word: &str) -> Option<f64> {
    let unit = word.find(|c: char| c.is_ascii_alphabetic())?;
    let known = ["em", "rem", "ex", "rex", "ch", "rch", "cap", "rcap", "ic", "ric", "lh", "rlh", "cm", "mm", "q", "in", "pt", "pc"].contains(&&word[unit..])
        || ["", "s", "l", "d"].iter().any(|size| word[unit..].strip_prefix(size).is_some_and(|rest| matches!(rest, "vw" | "vh" | "vi" | "vb" | "vmin" | "vmax")))
        || matches!(&word[unit..], "cqw" | "cqh" | "cqi" | "cqb" | "cqmin" | "cqmax");
    word[..unit].parse().ok().filter(|_| known)
}

/// The arguments of `anchor()` or `anchor-size()` before its fallback, in a property: the anchor it names and how far along
/// it; `Some(None)` for an edge of the other axis. None when they are not such.
fn anchor_arguments(property: u8, size: bool, main: &str) -> Option<Option<(Option<String>, f64)>> {
    let (mut name, mut keyword) = (None, None);
    for w in main.split_whitespace() {
        if dashed(w) && name.is_none() {
            name = Some(w.to_string());
        } else if keyword.is_none() {
            keyword = Some(w);
        } else {
            return None;
        }
    }
    let vertical = property & 1 == 1;
    let along = if size {
        match keyword {
            None => f64::from(u8::from(vertical)),
            Some("width") => 0.0,
            Some("height") => 1.0,
            Some(logical) => logical_along(logical, &["inline", "block", "self-inline", "self-block"])?,
        }
    } else {
        let start = property < 2;
        match keyword? {
            "left" | "right" if vertical => return Some(None),
            "top" | "bottom" if !vertical => return Some(None),
            "left" | "top" => 0.0,
            "right" | "bottom" => 1.0,
            edge @ ("start" | "end" | "self-start" | "self-end") => logical_along(edge, &["start", "end", "self-start", "self-end"])?,
            "center" => 0.5,
            "inside" => f64::from(u8::from(!start)),
            "outside" => f64::from(u8::from(start)),
            k => k.strip_suffix('%').and_then(|p| p.parse::<f64>().ok()).map(|p| PERCENTAGE + (p / 100.0).clamp(-LOGICAL, LOGICAL))?,
        }
    };
    Some(Some((name, along)))
}

/// `anchor()` or `anchor-size()` in a value, alone or in a calc() sum with lengths.
fn rule(property: u8, value: &str) -> Option<(AnchorRule, String)> {
    if property >= 6 {
        return None;
    }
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
    let (name, along) = anchor_arguments(property, size, main)??;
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
        assert!(matches!(declaration("top", "anchor(left)"), Some(Anchored::Invalid)));
        assert!(declaration("top", "anchor(bottom) + 4px").is_none());
        let Some(Anchored::Fallbacks(f, _)) = declaration("position-try-fallbacks", "flip-block, flip-block flip-inline") else { panic!() };
        assert_eq!(f, vec![(None, 1), (None, 3)]);
        let Some(Anchored::Fallbacks(f, _)) = declaration("position-try", "most-width --a flip-block, --b") else { panic!() };
        assert_eq!(f, vec![(Some("--a".into()), 1), (Some("--b".into()), 0)]);
        assert!(declaration("position-try-fallbacks", "--a --b").is_none());
        for (value, places, order) in [("most-width --a, --b", 2, 1), ("most-block-size flip-block", 1, 4), ("--a", 1, 0), ("most-height none", 0, 2), ("none", 0, 0)] {
            let Some(Anchored::Fallbacks(f, Some(of))) = declaration("position-try", value) else { panic!("{value}") };
            assert_eq!((f.len(), of), (places, order), "{value}");
        }
        assert!(declaration("position-try", "--a most-width").is_none() && declaration("position-try-fallbacks", "most-width --a").is_none());
        let Some(Anchored::Formula(formula)) = declaration("max-width", "max(anchor-size(--a, 10% - 1px), 4px)") else { panic!() };
        let tried = AnchorTry { target: None, rules: vec![r.clone()], formulas: vec![formula.clone()], lengths: vec![(0, None), (6, Some([1.5, 20.0]))], alignment: [2, 0], zone: Some(AnchorZone { tracks: [7, 1], autos: 5, ways: 9 }) };
        let mut spec = AnchorSpec { names: vec!["--a".into()], target: Some("--b".into()), rules: vec![r], formulas: vec![formula], fallbacks: vec![1, TRY | 2], tries: vec![tried], ..AnchorSpec::default() };
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()), Some(spec.clone()));
        spec.tries.clear();
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()), None);
    }

    /// The names an element is an anchor by and looks for are those of the innermost scope that keeps them.
    #[test]
    fn names_are_of_the_scope_they_are_in() {
        assert_eq!(scope("none"), Some(None));
        assert_eq!(scope("all"), Some(Some(None)));
        assert_eq!(scope("--a, --b"), Some(Some(Some(vec!["--a".into(), "--b".into()]))));
        assert!(["--a --b", "all, --a", "a", ""].iter().all(|wrong| scope(wrong).is_none()));
        let of = |names: Option<&[&str]>, of| AnchorScope { names: names.map(|n| n.iter().map(|n| n.to_string()).collect()), of };
        let scopes = [of(None, 3), of(Some(&["--a"]), 7)];
        let Some(Anchored::Formula(formula)) = declaration("width", "max(anchor-size(--b width), 5px)") else { panic!() };
        let Some(Anchored::Rule(rule, _)) = declaration("left", "anchor(--a right)") else { panic!() };
        let mut spec = AnchorSpec { names: vec!["--a".into(), "--b".into()], target: Some("--a".into()), rules: vec![rule], formulas: vec![formula], ..Default::default() };
        spec.in_scopes(&scopes);
        assert_eq!((spec.names[0].as_str(), spec.names[1].as_str(), spec.target.as_deref(), spec.rules[0].name.as_deref()), ("--a@7", "--b@3", Some("--a@7"), Some("--a@7")));
        assert_eq!(spec.formulas[0].names().collect::<Vec<_>>(), ["--b@3"]);
        assert_eq!(AnchorSpec::from_bytes(&spec.to_bytes()).as_ref(), Some(&spec), "in its record");
    }

    /// What no rule says is a formula, in postfix order: `min()` and its like, a percentage, a fallback that reads an anchor.
    #[test]
    fn other_values_that_read_anchors_are_formulas() {
        use AnchorTerm::*;
        let terms = |property: &str, value: &str| match declaration(property, value) {
            Some(Anchored::Formula(formula)) => formula.terms,
            _ => panic!("{property}: {value}"),
        };
        let edge = |name: &str, along: f64, fallback: u8| Anchor { size: false, name: (!name.is_empty()).then(|| name.to_string()), along, fallback };
        let width = Anchor { size: true, name: None, along: 0.0, fallback: 0 };
        assert_eq!(terms("left", "min(anchor(right), anchor(--b left))"), [edge("", 1.0, 0), edge("--b", 0.0, 0), Min]);
        assert_eq!(terms("left", "calc(anchor(left) * 2 + 10%)"), [edge("", 0.0, 0), Multiply(2.0), Length(0.0, 10.0), Add]);
        assert_eq!(terms("top", "clamp(10px, anchor(bottom), 50px)"), [Length(10.0, 0.0), edge("", 1.0, 0), Length(50.0, 0.0), Min, Max]);
        assert_eq!(terms("top", "anchor(--a top, calc((anchor(bottom) - 4px) / 2))"), [edge("--a", 0.0, 4), edge("", 1.0, 0), Length(4.0, 0.0), Subtract, Multiply(0.5)]);
        assert_eq!([terms("left", "anchor-size(width)"), terms("min-width", "anchor-size()"), terms("margin-top", "anchor-size(width)")], [[width.clone()], [width.clone()], [width]]);
        // An edge of the other axis is its fallback.
        assert_eq!(terms("left", "anchor(top, 44px)"), [Length(44.0, 0.0)]);
        for (property, value) in [("width", "anchor(left)"), ("margin-left", "anchor(left)"), ("left", "anchor(left) + 1px"), ("left", "calc(anchor(left) + 1)"), ("left", "calc(anchor(left) + 1px)x"), ("left", "calc(anchor(left) + 1zz)")] {
            assert!(declaration(property, value).is_none(), "{property}: {value}");
        }
    }

    /// `start` and its like are of the containing block's flow, `self-start` and its like of the box's.
    #[test]
    fn a_rule_s_logical_edge_is_of_a_flow() {
        let (ltr, rtl, vertical) = (Flow::default(), Flow::of("horizontal-tb", "rtl"), Flow::of("vertical-rl", "ltr"));
        let along = |property: &str, value: &str, around: Flow, own: Flow| {
            let Some(Anchored::Rule(mut rule, _)) = declaration(property, value) else { panic!("{value}") };
            rule.resolve(around, own);
            rule.along
        };
        assert_eq!([along("left", "anchor(start)", ltr, rtl), along("left", "anchor(start)", rtl, ltr), along("left", "anchor(self-start)", ltr, rtl)], [0.0, 1.0, 1.0]);
        assert_eq!([along("left", "anchor(end)", vertical, ltr), along("top", "anchor(end)", vertical, ltr), along("top", "anchor(20%)", vertical, ltr)], [0.0, 1.0, 0.2]);
        // A percentage goes from the start of the containing block's flow, never of the box's.
        assert_eq!([along("left", "anchor(20%)", ltr, rtl), along("left", "anchor(20%)", rtl, ltr), along("right", "anchor(20%)", vertical, ltr)], [0.2, 0.8, 0.8]);
        assert_eq!([along("left", "anchor(-30%)", rtl, ltr), along("top", "anchor(130%)", Flow::of("vertical-rl", "rtl"), ltr)], [1.3, 1.0 - 1.3]);
        assert_eq!([along("width", "anchor-size(inline)", vertical, ltr), along("width", "anchor-size(self-inline)", vertical, ltr), along("height", "anchor-size(block)", ltr, ltr)], [1.0, 0.0, 1.0]);
    }

    /// `position-area`'s keywords, as Chromium 158 reads them (WPT css-anchor-position `position-area-align-justify`).
    #[test]
    fn an_area_spans_tracks_of_both_axes() {
        let (ltr, rtl) = (Flow::default(), Flow::of("horizontal-tb", "rtl"));
        // In a vertical flow, the block axis's keyword (the first of two of either) is the columns'; `self-` is the box's.
        let vertical = Flow::of("vertical-rl", "ltr");
        assert_eq!(area("start end", vertical, ltr), Some([4, 4]));
        assert_eq!(area("block-start", vertical, ltr), Some([4, 7]));
        assert_eq!(area("inline-end", vertical, ltr), Some([7, 4]));
        assert_eq!(area("self-block-start x-start", vertical, ltr), Some([4, 1]));
        assert_eq!(area("y-end", Flow::of("vertical-lr", "rtl"), ltr), Some([7, 1]));
        assert_eq!(area("top left", ltr, ltr), Some([1, 1]));
        assert_eq!(area("left top", ltr, ltr), Some([1, 1]));
        assert_eq!(area("top center", ltr, ltr), Some([2, 1]));
        assert_eq!(area("top span-left", ltr, ltr), Some([3, 1]));
        assert_eq!(area("span-bottom right", ltr, ltr), Some([4, 6]));
        assert_eq!(area("span-all", ltr, ltr), Some([7, 7]));
        assert_eq!(area("center", ltr, ltr), Some([2, 2]));
        // One keyword of one axis: all of the other.
        assert_eq!(area("bottom", ltr, ltr), Some([7, 4]));
        assert_eq!(area("span-x-start", rtl, rtl), Some([6, 7]));
        // Logical: block axis first, the inline start on the right in rtl.
        assert_eq!(area("start end", ltr, ltr), Some([4, 1]));
        assert_eq!(area("block-end inline-start", rtl, rtl), Some([4, 4]));
        assert_eq!(area("start", rtl, rtl), Some([4, 1]));
        assert_eq!(area("span-self-start span-self-end", ltr, ltr), Some([6, 3]));
        for invalid in ["left right", "top bottom", "span-center", "all", "top left center", "", "middle"] {
            assert_eq!(area(invalid, ltr, ltr), None, "{invalid}");
        }
        let Some(Anchored::Area(Some(kept))) = declaration("position-area", "top   span-left") else { panic!() };
        assert_eq!(kept, "top span-left");
        assert!(matches!(declaration("position-area", "none"), Some(Anchored::Area(None))));
        assert!(declaration("position-area", "left right").is_none());
    }
}
