//! What a script reads of a style it writes (`element.style`, a rule's `style`, the `style` attribute after it): each
//! declaration as Chromium 159 keeps it and writes it back (CSSOM §6.7), a shorthand by its longhands, several of these as
//! the shorthand that says them. The page is drawn from what was written; this is asked only when it is read.
//!
//! Checked against Edge's answers for 53,767 values of 715 properties (controle-css/written.js).

use std::rc::Rc;

use super::resolved::{border_image_part, words};
use super::told;
use super::written_values::{is_wide, own, place_parts};
use crate::grammar::takes;
use crate::motion::top_level;

/// Each shorthand and its longhands, in the order Chromium lists them; the ones that say more first. (`@`: what comes before
/// each of the names after it.)
const SHORTHANDS: &str = "\
border @border- top-width right-width bottom-width left-width top-style right-style bottom-style left-style top-color right-color bottom-color left-color image-source image-slice image-width image-outset image-repeat
border-block @border-block- start-width end-width start-style end-style start-color end-color
border-inline @border-inline- start-width end-width start-style end-style start-color end-color
border-width @border- top-width right-width bottom-width left-width
border-style @border- top-style right-style bottom-style left-style
border-color @border- top-color right-color bottom-color left-color
border-image @border-image- source slice width outset repeat
border-top @border-top- width style color
border-right @border-right- width style color
border-bottom @border-bottom- width style color
border-left @border-left- width style color
border-block-start @border-block-start- width style color
border-block-end @border-block-end- width style color
border-inline-start @border-inline-start- width style color
border-inline-end @border-inline-end- width style color
border-block-width @border-block- start-width end-width
border-block-style @border-block- start-style end-style
border-block-color @border-block- start-color end-color
border-inline-width @border-inline- start-width end-width
border-inline-style @border-inline- start-style end-style
border-inline-color @border-inline- start-color end-color
border-radius @border- top-left-radius top-right-radius bottom-right-radius bottom-left-radius
border-spacing @-webkit-border- horizontal-spacing vertical-spacing
margin @margin- top right bottom left
margin-block @margin-block- start end
margin-inline @margin-inline- start end
padding @padding- top right bottom left
padding-block @padding-block- start end
padding-inline @padding-inline- start end
inset top right bottom left
inset-block @inset-block- start end
inset-inline @inset-inline- start end
scroll-margin @scroll-margin- top right bottom left
scroll-margin-block @scroll-margin-block- start end
scroll-margin-inline @scroll-margin-inline- start end
scroll-padding @scroll-padding- top right bottom left
scroll-padding-block @scroll-padding-block- start end
scroll-padding-inline @scroll-padding-inline- start end
background @background- image position-x position-y size repeat attachment origin clip color
background-position @background-position- x y
mask mask-image -webkit-mask-position-x -webkit-mask-position-y mask-size mask-repeat mask-origin mask-clip mask-composite mask-mode
mask-position @-webkit-mask-position- x y
-webkit-mask-box-image @-webkit-mask-box-image- source slice width outset repeat
font font-style font-variant-caps font-variant-ligatures font-variant-numeric font-variant-east-asian font-variant-alternates font-size-adjust font-language-override font-kerning font-optical-sizing font-feature-settings font-variation-settings font-variant-position font-variant-emoji font-weight font-stretch font-size line-height font-family
font-variant @font-variant- ligatures numeric east-asian caps alternates position emoji
font-synthesis @font-synthesis- weight style small-caps
animation @animation- duration timing-function delay iteration-count direction fill-mode play-state name timeline range-start range-end
animation-range @animation-range- start end
transition @transition- behavior duration timing-function delay property
flex @flex- grow shrink basis
flex-flow @flex- direction wrap
grid @grid- template-rows template-columns template-areas auto-flow auto-columns auto-rows
grid-template @grid-template- rows columns areas
grid-area @grid- row-start column-start row-end column-end
grid-row @grid-row- start end
grid-column @grid-column- start end
gap row-gap column-gap
place-content align-content justify-content
place-items align-items justify-items
place-self align-self justify-self
overflow @overflow- x y
overscroll-behavior @overscroll-behavior- x y
outline @outline- width style color
rule column-rule-width column-rule-style column-rule-color row-rule-width row-rule-style row-rule-color
column-rule @column-rule- width style color
row-rule @row-rule- width style color
rule-width column-rule-width row-rule-width
rule-style column-rule-style row-rule-style
rule-color column-rule-color row-rule-color
rule-break column-rule-break row-rule-break
rule-visibility-items column-rule-visibility-items row-rule-visibility-items
rule-inset column-rule-inset-cap-start column-rule-inset-cap-end column-rule-inset-junction-start column-rule-inset-junction-end row-rule-inset-cap-start row-rule-inset-cap-end row-rule-inset-junction-start row-rule-inset-junction-end
rule-inset-cap row-rule-inset-cap-start row-rule-inset-cap-end column-rule-inset-cap-start column-rule-inset-cap-end
rule-inset-junction row-rule-inset-junction-start row-rule-inset-junction-end column-rule-inset-junction-start column-rule-inset-junction-end
rule-inset-start column-rule-inset-cap-start column-rule-inset-junction-start row-rule-inset-cap-start row-rule-inset-junction-start
rule-inset-end column-rule-inset-cap-end column-rule-inset-junction-end row-rule-inset-cap-end row-rule-inset-junction-end
column-rule-inset @column-rule-inset- cap-start cap-end junction-start junction-end
column-rule-inset-cap @column-rule-inset-cap- start end
column-rule-inset-junction @column-rule-inset-junction- start end
column-rule-inset-start @column-rule-inset- cap-start junction-start
column-rule-inset-end @column-rule-inset- cap-end junction-end
row-rule-inset @row-rule-inset- cap-start cap-end junction-start junction-end
row-rule-inset-cap @row-rule-inset-cap- start end
row-rule-inset-junction @row-rule-inset-junction- start end
row-rule-inset-start @row-rule-inset- cap-start junction-start
row-rule-inset-end @row-rule-inset- cap-end junction-end
columns @column- width count height wrap
contain-intrinsic-size @contain-intrinsic- width height
container @container- name type
corner-shape @corner- top-left-shape top-right-shape bottom-right-shape bottom-left-shape
corner-top-shape @corner- top-left-shape top-right-shape
corner-right-shape @corner- top-right-shape bottom-right-shape
corner-bottom-shape @corner- bottom-left-shape bottom-right-shape
corner-left-shape @corner- top-left-shape bottom-left-shape
corner-block-start-shape @corner- start-start-shape start-end-shape
corner-block-end-shape @corner- end-start-shape end-end-shape
corner-inline-start-shape @corner- start-start-shape end-start-shape
corner-inline-end-shape @corner- start-end-shape end-end-shape
interest-delay @interest-delay- start end
list-style @list-style- position image type
marker @marker- start mid end
offset @offset- position path distance rotate anchor
position-try @position-try- order fallbacks
scroll-timeline @scroll-timeline- name axis
view-timeline @view-timeline- name axis inset
timeline-trigger @timeline-trigger- name source activation-range-start activation-range-end active-range-start active-range-end
timeline-trigger-activation-range @timeline-trigger-activation-range- start end
timeline-trigger-active-range @timeline-trigger-active-range- start end
text-box @text-box- trim edge
text-decoration @text-decoration- line thickness style color
text-emphasis @text-emphasis- style color
-webkit-text-stroke @-webkit-text-stroke- width color
white-space white-space-collapse text-wrap-mode
text-wrap @text-wrap- mode style";

type Table = Vec<(&'static str, Vec<&'static str>)>;

/// `SHORTHANDS`, read when a style is first read back.
fn table() -> &'static Table {
    static TABLE: std::sync::OnceLock<Table> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let line = |line: &'static str| {
            let mut all = line.split(' ');
            let name = all.next().unwrap_or("");
            let mut before = "";
            let mut of: Vec<&'static str> = Vec::new();
            for word in all {
                match word.strip_prefix('@') {
                    Some(start) => before = start,
                    None if before.is_empty() => of.push(word),
                    // (Kept as long as the process is: one table.)
                    None => of.push(Box::leak(format!("{before}{word}").into_boxed_str())),
                }
            }
            (name, of)
        };
        SHORTHANDS.lines().map(line).collect()
    })
}

/// The names of the shorthands and of their longhands, a line each: what the bridge asks to know which stand for others.
pub fn shorthands_table() -> String {
    table().iter().map(|(name, of)| format!("{name} {}", of.join(" "))).collect::<Vec<_>>().join("\n")
}

/// The longhands of a shorthand; None for another property.
pub(super) fn longhands(name: &str) -> Option<&'static [&'static str]> {
    table().iter().find(|(short, _)| *short == name).map(|(_, of)| &of[..])
}

/// A longhand of a style, or a custom property.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub name: String,
    /// Nothing for one a shorthand with a `var()` gives (`whole`).
    pub value: String,
    pub important: bool,
    whole: Option<Rc<(String, String)>>,
}

/// A style as it is read back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style(pub Vec<Said>);

/// The old names a browser keeps apart from the new ones, each with its own value.
const OWN_NAMES: [&str; 3] = ["-webkit-box-decoration-break", "-webkit-text-orientation", "-webkit-writing-mode"];

/// Whether a value is known only once something is put in it.
fn is_open(value: &str) -> bool {
    // (An element's place among others, and what it draws at random, are kept as they are written: nothing is put in their place.)
    super::apply::has_substitution(value) && super::apply::siblings_counted(&value.to_ascii_lowercase()).is_none()
}

/// The longhands of a shorthand in the order of one that says the same of all of them (`inherit`, a `var()`).
fn in_one(name: &str, of: &'static [&'static str]) -> Vec<&'static str> {
    let at: &[usize] = match name {
        "border" => &[8, 4, 0, 9, 5, 1, 10, 6, 2, 11, 7, 3, 12, 13, 14, 15, 16],
        "border-block" | "border-inline" => &[4, 2, 0, 5, 3, 1],
        "font" => &[0, 2, 1, 3, 4, 5, 12, 13, 14, 15, 16, 17, 18, 9, 6, 8, 10, 11, 7],
        "font-variant" => &[0, 3, 4, 1, 2, 5, 6],
        "grid" => &[0, 1, 2, 3, 5, 4],
        "transition" => &[4, 1, 2, 3, 0],
        "rule-break" => &[1, 0],
        "rule-inset" => &[4, 5, 6, 7, 0, 1, 2, 3],
        _ => return of.to_vec(),
    };
    at.iter().map(|&k| of[k]).collect()
}

impl Style {
    /// From its declarations in their order: names in lower case (but custom ones), an old one as it was written.
    pub fn read<'a>(declarations: impl IntoIterator<Item = (&'a str, &'a str, bool)>) -> Style {
        let mut out = Style::default();
        for (name, value, important) in declarations {
            match crate::old_names::standard(name).filter(|_| !OWN_NAMES.contains(&name)) {
                Some(property) => out.put_old(name, property, value.trim(), important),
                None => out.put(name, value.trim(), important),
            }
        }
        out
    }

    /// A declaration by an old name of `property`: it is this one's, some of its words the old name's (Edge 159).
    fn put_old(&mut self, name: &str, property: &str, value: &str, important: bool) {
        // (Its words are not the property's, and what a `var()` holds is not known: it says nothing.)
        if property.starts_with("break-") && is_open(value) {
            return self.one(property, String::new(), important, Some(Rc::new((name.to_string(), value.to_string()))));
        }
        if matches!(name, "-webkit-background-origin" | "-webkit-mask-origin" | "-webkit-mask-clip" | "-webkit-mask") {
            return self.put(property, value, important);
        }
        let read = crate::old_names::value(name, value).unwrap_or_default();
        // (Its last layer alone is of both axes: one of the others stays as it was said.)
        if name == "-webkit-background-size" && !is_open(value) && !is_wide(value) {
            let (said, layers) = (top_level(value, ','), top_level(&read, ','));
            let one = |(at, layer): (usize, &&str)| {
                let own = own(property, layer.trim());
                own.strip_suffix(" auto").filter(|_| said.get(at).is_some_and(|said| words(said).len() == 1)).map_or(own.clone(), str::to_string)
            };
            return self.one(property, layers.iter().enumerate().map(one).collect::<Vec<_>>().join(", "), important, None);
        }
        self.put(property, &read, important);
    }

    fn one(&mut self, name: &str, value: String, important: bool, whole: Option<Rc<(String, String)>>) {
        let said = Said { name: name.to_string(), value, important, whole };
        match self.0.iter_mut().find(|other| other.name == name) {
            Some(other) => *other = said,
            None => self.0.push(said),
        }
    }

    fn put(&mut self, name: &str, value: &str, important: bool) {
        if name == "all" {
            self.0.retain(|one| one.name.starts_with("--") || matches!(one.name.as_str(), "direction" | "unicode-bidi"));
            return self.one(name, value.to_ascii_lowercase(), important, None);
        }
        if name.starts_with("--") {
            return self.one(name, value.to_string(), important, None);
        }
        let Some(all) = longhands(name) else {
            return self.one(name, if is_open(value) { value.to_string() } else { own(name, value) }, important, None);
        };
        if is_open(value) || name == "font" && is_system_font(value) {
            let whole = Rc::new((name.to_string(), if is_open(value) { value.to_string() } else { value.to_ascii_lowercase() }));
            in_one(name, all).iter().for_each(|longhand| self.one(longhand, String::new(), important, Some(whole.clone())));
        } else if is_wide(value) {
            in_one(name, all).iter().for_each(|longhand| self.one(longhand, value.to_ascii_lowercase(), important, None));
        } else {
            let mut given = split(name, all, value);
            // (`grid` with an `auto-flow`: its columns first.)
            if name == "grid" && value.to_ascii_lowercase().contains("auto-flow") {
                given.swap(0, 1);
            }
            if name == "font-variant" && (value.eq_ignore_ascii_case("normal") || value.eq_ignore_ascii_case("none")) {
                given[1..4].rotate_right(1);
            }
            given.into_iter().for_each(|(longhand, value)| self.one(longhand, value, important, None));
        }
    }

    fn find(&self, name: &str) -> Option<&Said> {
        self.0.iter().find(|one| one.name == name)
    }

    /// What `getPropertyValue` says of a property: nothing when it is not there, nor said by one value.
    pub fn value(&self, name: &str) -> String {
        // (Shorthands of old, that say less than what they are of.)
        if let Some(of) = crate::old_names::standard(name).filter(|of| of.starts_with("break-")) {
            let Some(one) = self.find(of) else { return String::new() };
            return match (&one.whole, one.value.as_str()) {
                (Some(whole), _) if whole.0 == name => whole.1.clone(),
                (_, "auto" | "avoid") if name.starts_with("page-") => one.value.clone(),
                (_, "page") if name.starts_with("page-") => "always".into(),
                (_, "left" | "right") if name.starts_with("page-") => one.value.clone(),
                (_, value) if is_wide(value) => one.value.clone(),
                _ => String::new(),
            };
        }
        if let Some(one) = self.find(name) {
            return one.value.clone();
        }
        if longhands(name).is_some() {
            return self.together(name).map(|(value, _)| value).unwrap_or_default();
        }
        self.find("all").filter(|_| !name.starts_with("--")).map(|all| all.value.clone()).unwrap_or_default()
    }

    /// Whether it is important (`getPropertyPriority`).
    pub fn is_important(&self, name: &str) -> bool {
        match longhands(name) {
            Some(all) => all.iter().all(|longhand| self.find(longhand).is_some_and(|one| one.important)),
            None => self.find(name).or_else(|| self.find("all")).is_some_and(|one| one.important),
        }
    }

    /// A shorthand's value from its longhands, all there and as important, and whether they are.
    fn together(&self, name: &str) -> Option<(String, bool)> {
        let said = |longhand: &&'static str| self.find(longhand).or_else(|| self.find("all"));
        let all: Vec<&Said> = longhands(name)?.iter().map(said).collect::<Option<_>>()?;
        let first = all.first()?;
        if all.iter().any(|one| one.important != first.important) {
            return None;
        }
        if let Some(whole) = &first.whole {
            let same = whole.0 == name && all.iter().all(|one| one.whole.as_ref().is_some_and(|other| Rc::ptr_eq(other, whole)));
            return same.then(|| (whole.1.clone(), first.important));
        }
        if all.iter().any(|one| one.whole.is_some() || is_open(&one.value)) {
            return None;
        }
        let values: Vec<&str> = all.iter().map(|one| one.value.as_str()).collect();
        if is_wide(values[0]) && values.iter().all(|value| *value == values[0]) {
            return Some((values[0].to_string(), first.important));
        }
        // (`initial` is what a shorthand gives those it does not say.)
        if values.iter().any(|value| *value != "initial" && is_wide(value)) {
            return None;
        }
        Some((join(name, &values), first.important)).filter(|(value, _)| !value.is_empty())
    }

    /// `cssText`: each declaration, those a shorthand says together as it.
    pub fn text(&self) -> String {
        // (`all` with a property that says otherwise: each of the others said.)
        let of_page = |one: &&Said| !one.name.starts_with("--") && one.name != "all";
        if let (Some(all), true) = (self.find("all"), self.0.iter().any(|one| of_page(&one))) {
            let own = Style(self.0.iter().filter(|one| one.name != "all").cloned().collect());
            let important = if all.important { " !important" } else { "" };
            let mut out: Vec<String> = Vec::new();
            for name in EVERY.split_ascii_whitespace() {
                let of = longhands(name).unwrap_or_default();
                let said = |name: &&&str| own.find(name).is_some();
                if of.iter().any(|longhand| said(&longhand)) {
                    out.extend(of.iter().filter(|longhand| !said(longhand)).map(|longhand| format!("{longhand}: {}{important};", all.value)));
                } else if own.find(name).is_none() {
                    out.push(format!("{name}: {}{important};", all.value));
                }
            }
            out.push(own.text());
            return out.join(" ");
        }
        let mut out: Vec<String> = Vec::new();
        let mut done = vec![false; self.0.len()];
        let mut write = |name: &str, value: &str, important: bool| out.push(format!("{name}: {value}{};", if important { " !important" } else { "" }));
        for (at, one) in self.0.iter().enumerate() {
            if done[at] {
                continue;
            }
            let short = table().iter().filter(|(_, of)| of.contains(&one.name.as_str())).find_map(|(short, of)| {
                let places: Vec<usize> = of.iter().map(|longhand| self.0.iter().position(|other| other.name == *longhand)).collect::<Option<_>>()?;
                if places.iter().any(|&place| done[place]) {
                    return None;
                }
                self.together(short).map(|(value, important)| (*short, value, important, places))
            });
            match short {
                Some((short, value, important, places)) => {
                    write(short, &value, important);
                    places.into_iter().for_each(|place| done[place] = true);
                }
                None => write(&one.name, &one.value, one.important),
            }
        }
        out.join(" ")
    }
}

/// What a declaration says when it is read back.
pub fn said(name: &str, value: &str) -> String {
    Style::read([(name, value, false)]).value(name)
}

fn is_system_font(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    matches!(value.as_str(), "caption" | "icon" | "menu" | "message-box" | "small-caption" | "status-bar" | "-webkit-mini-control" | "-webkit-small-control" | "-webkit-control")
}

/// The four sides from one to four words.
fn sides(all: &[String]) -> [String; 4] {
    let get = |i: usize| all.get(i).cloned();
    let top = get(0).unwrap_or_default();
    let right = get(1).unwrap_or_else(|| top.clone());
    let bottom = get(2).unwrap_or_else(|| top.clone());
    let left = get(3).unwrap_or_else(|| right.clone());
    [top, right, bottom, left]
}

/// Four sides, or two of a kind, as few as say them.
fn sides_text(all: &[&str]) -> String {
    let mut all = all.to_vec();
    for (count, alike) in [(4, 1), (3, 0), (2, 0)] {
        if all.len() == count && all[count - 1] == all[alike] {
            all.pop();
        }
    }
    all.join(" ")
}

/// Words, but one of `first` with the one after it (`first baseline`, `safe center`, `auto 10px`).
fn groups(value: &str, first: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for word in words(value) {
        match out.last_mut().filter(|_| open) {
            Some(last) => {
                last.push(' ');
                last.push_str(word);
                open = false;
            }
            None => {
                open = first.contains(&word.to_ascii_lowercase().as_str());
                out.push(word.to_string());
            }
        }
    }
    out
}

/// Longhands with what each is given.
type Given = Vec<(&'static str, String)>;

/// The words of a shorthand in any order, each for the first longhand that takes it; `others`: what those not said are given.
fn any_order(of: &[&'static str], others: &[&str], value: &str) -> Given {
    let mut given: Vec<Vec<String>> = vec![Vec::new(); of.len()];
    for word in words(value) {
        let lower = word.to_ascii_lowercase();
        let free = (0..of.len()).find(|&k| given[k].is_empty() && takes(of[k], &lower) == Some(true));
        // (Several words of one: `underline overline`, `filled circle`.)
        let more = || (0..of.len()).find(|&k| !given[k].is_empty() && takes(of[k], &format!("{} {lower}", given[k].join(" ").to_ascii_lowercase())) == Some(true));
        if let Some(k) = free.or_else(more) {
            given[k].push(word.to_string());
        }
    }
    let one = |((name, words), other): ((&&'static str, Vec<String>), &&str)| (*name, if words.is_empty() { other.to_string() } else { own(name, &words.join(" ")) });
    of.iter().zip(given).zip(others).map(one).collect()
}

/// Whether a grid's line is a name alone: its other side is then that name's too.
fn is_named_line(line: &str) -> bool {
    words(line).len() == 1 && !matches!(line, "auto" | "span" | "initial") && crate::number::parse_double(line).is_none() && !line.contains('(')
}

/// What `border-image`'s longhands are when they are not said.
const NO_IMAGE: [&str; 5] = ["none", "100%", "1", "0", "stretch"];
/// A side's.
const NO_SIDE: [&str; 3] = ["medium", "none", "currentcolor"];

/// What a shorthand gives each of its longhands (`of`), as each says it.
fn split(name: &str, of: &[&'static str], value: &str) -> Given {
    let each = |values: Vec<String>| of.iter().zip(values).map(|(name, value)| (*name, own(name, &value))).collect::<Given>();
    let all: Vec<String> = words(value).into_iter().map(str::to_string).collect();
    let lower = value.to_ascii_lowercase();
    match name {
        "margin" | "padding" | "inset" | "scroll-margin" | "scroll-padding" | "border-width" | "border-style" | "border-color" | "corner-shape" => each(sides(&all).to_vec()),
        "border-radius" => {
            let halves: Vec<[String; 4]> = all.split(|word| word == "/").map(sides).collect();
            let corner = |k: usize| match halves.get(1) {
                Some(down) if own(of[k], &down[k]) != own(of[k], &halves[0][k]) => format!("{} {}", halves[0][k], down[k]),
                _ => halves[0][k].clone(),
            };
            each((0..4).map(corner).collect())
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => any_order(of, &NO_SIDE, value),
        "list-style" => list_style(value),
        "border-block-start" | "border-block-end" | "border-inline-start" | "border-inline-end" | "outline" | "text-emphasis" | "-webkit-text-stroke" | "text-wrap"
        | "text-decoration" => any_order(of, &["initial"; 4], value),
        "border" | "border-block" | "border-inline" => {
            let one = any_order(&["border-top-width", "border-top-style", "border-top-color"], &NO_SIDE, value);
            let times = if name == "border" { 4 } else { 2 };
            let sides = one.into_iter().flat_map(|(_, value)| std::iter::repeat_n(value, times));
            of.iter().copied().zip(sides.chain(NO_IMAGE.map(str::to_string))).collect()
        }
        "border-image" | "-webkit-mask-box-image" => {
            let mask = name.starts_with('-');
            let part = |(longhand, initial): (&&'static str, &str)| {
                let part = border_image_part(&longhand.replace("-webkit-mask-box-image", "border-image"), value);
                let part = part.map(|part| if mask && longhand.ends_with("-slice") && !part.contains("fill") { format!("{part} fill") } else { part });
                (*longhand, part.map_or_else(|| initial.to_string(), |part| own(longhand, &part)))
            };
            of.iter().zip(if mask { ["initial"; 5] } else { NO_IMAGE }).map(part).collect()
        }
        "place-content" | "place-items" | "place-self" => {
            let two = groups(value, &["first", "last", "safe", "unsafe", "legacy"]);
            let baseline = name == "place-content" && two[0].to_ascii_lowercase().contains("baseline");
            let second = two.get(1).cloned().unwrap_or_else(|| if baseline { "start".into() } else { two[0].clone() });
            each(vec![two[0].clone(), second])
        }
        "contain-intrinsic-size" => {
            let two = groups(value, &["auto"]);
            each(vec![two[0].clone(), two.get(1).filter(|side| *side != "auto").unwrap_or(&two[0]).clone()])
        }
        "flex-flow" => any_order(of, &["row", "nowrap"], value),
        "flex" => flex(of, &all, &lower),
        "columns" => {
            let halves: Vec<&str> = top_level(value, '/');
            let said: Vec<&str> = words(halves[0]).into_iter().filter(|word| !word.eq_ignore_ascii_case("auto")).collect();
            let mut out = any_order(&of[..2], &["auto", "auto"], &said.join(" "));
            let more = halves.get(1).map(|half| words(half)).unwrap_or_default();
            let wraps = |word: &&&str| matches!(word.to_ascii_lowercase().as_str(), "wrap" | "nowrap");
            out.push((of[2], more.iter().find(|word| !wraps(word)).map_or_else(|| "auto".into(), |word| own(of[2], word))));
            out.push((of[3], more.iter().find(wraps).map_or_else(|| "auto".into(), |word| word.to_ascii_lowercase())));
            out
        }
        "container" => {
            let halves = top_level(value, '/');
            each(vec![halves[0].trim().to_string(), halves.get(1).map_or_else(|| "normal".into(), |kind| kind.trim().to_string())])
        }
        "grid-area" | "grid-row" | "grid-column" => {
            let mut lines: Vec<String> = top_level(value, '/').into_iter().map(|line| own("grid-row-start", line.trim())).collect();
            while lines.len() < of.len() {
                let from = if lines.len() == 3 { &lines[1] } else { &lines[0] };
                lines.push(if is_named_line(from) { from.clone() } else { "auto".into() });
            }
            of.iter().copied().zip(lines).collect()
        }
        "white-space" => {
            let (collapse, wrap) = match lower.as_str() {
                "normal" => ("collapse", "wrap"),
                "nowrap" => ("collapse", "nowrap"),
                "pre" => ("preserve", "nowrap"),
                "pre-wrap" => ("preserve", "wrap"),
                "pre-line" => ("preserve-breaks", "wrap"),
                "break-spaces" => ("break-spaces", "wrap"),
                _ => return any_order(of, &["initial"; 2], value),
            };
            vec![(of[0], collapse.into()), (of[1], wrap.into())]
        }
        "marker" => each(vec![value.to_string(); 3]),
        "font" => font(of, value),
        "font-variant" => font_variant(of, value),
        "transition" => transition(of, value),
        "animation" => animation(of, value),
        "background-position" | "mask-position" => {
            let two: Vec<[String; 2]> = top_level(value, ',').into_iter().map(place_parts).collect();
            let axis = |k: usize| two.iter().map(|p| p[k].as_str()).collect::<Vec<_>>().join(", ");
            vec![(of[0], axis(0)), (of[1], axis(1))]
        }
        "background" | "mask" => layers(name == "mask", of, value),
        "column-rule" | "row-rule" => rules(of, value),
        "rule" => [rules(&of[..3], value), rules(&of[3..], value)].concat(),
        "timeline-trigger" => triggers(of, value),
        _ if name != "interest-delay" && !name.starts_with("corner-") && told::SHORTHANDS.split(' ').any(|short| short == name) => {
            let tidy = own(name, value);
            let part = |longhand: &&'static str| {
                let part = told::part_of(name, longhand, &tidy).filter(|part| !part.is_empty());
                (*longhand, part.map_or_else(|| initial_of(longhand).into(), |part| own(longhand, &part)))
            };
            of.iter().map(part).collect()
        }
        // (Two of a kind, the second as the first when it is not said.)
        _ => each(vec![all.first().cloned().unwrap_or_default(), all.get(1).or(all.first()).cloned().unwrap_or_default()]),
    }
}

/// A longhand's initial value where a shorthand that leaves it out says it.
fn initial_of(longhand: &str) -> &'static str {
    match longhand {
        "grid-auto-flow" => "row",
        "grid-auto-columns" | "grid-auto-rows" | "text-box-edge" | "timeline-trigger-source" | "offset-rotate" | "offset-anchor" | "view-timeline-inset" => "auto",
        "offset-distance" => "0px",
        "text-box-trim" | "timeline-trigger-name" | "position-try-fallbacks" | "offset-path" | "scroll-timeline-name" | "view-timeline-name" => "none",
        _ if longhand.starts_with("grid-template") || longhand.contains("rule-style") => "none",
        _ if longhand.contains("rule-width") => "medium",
        _ if longhand.contains("rule-color") => "currentcolor",
        _ if longhand.contains("-inset") => "0px",
        _ if longhand.contains("active-range") => "auto",
        _ if longhand.ends_with("-axis") => "block",
        _ => "normal",
    }
}

/// The rules of an axis: each its width, its style and its colour, a `repeat()` of them a `repeat()` of each.
fn rules(of: &[&'static str], value: &str) -> Given {
    let one = |layer: &str| {
        let repeated = layer.trim().strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')).and_then(|r| r.split_once(','));
        let (times, what) = repeated.map_or((None, layer), |(times, what)| (Some(times.trim()), what));
        let parts = top_level(what, ',').into_iter().map(|line| any_order(of, &NO_SIDE, line)).collect::<Vec<_>>();
        (0..of.len())
            .map(|k| {
                let said = parts.iter().map(|part| part[k].1.as_str()).collect::<Vec<_>>().join(", ");
                times.map_or_else(|| said.clone(), |times| format!("repeat({times}, {said})"))
            })
            .collect::<Vec<String>>()
    };
    beside(of, &top_level(value, ',').into_iter().map(one).collect::<Vec<_>>())
}

/// `timeline-trigger`: a name, a timeline, the range it starts in, then after a slash the one it goes on in.
fn triggers(of: &[&'static str], value: &str) -> Given {
    let one = |layer: &str| {
        let halves = top_level(layer, '/');
        let (mut name, mut source, mut range) = (None, None, Vec::new());
        for word in words(halves[0]) {
            let lower = word.to_ascii_lowercase();
            let timeline = lower.starts_with("--") || lower.starts_with("scroll(") || lower.starts_with("view(") || matches!(lower.as_str(), "none" | "auto");
            if name.is_none() && (lower.starts_with("--") || lower == "none") {
                name = Some(word.to_string());
            } else if source.is_none() && timeline {
                source = Some(own(of[1], word));
            } else {
                range.push(word.to_string());
            }
        }
        let two = |name: &str, said: &str, initial: &str| {
            let of = longhands(name).unwrap_or_default();
            if said.is_empty() { [initial.to_string(), initial.to_string()] } else { let given = split(name, of, said); [given[0].1.clone(), given[1].1.clone()] }
        };
        let [start, end] = two("timeline-trigger-activation-range", &range.join(" "), "normal");
        let [on, until] = two("timeline-trigger-active-range", halves.get(1).map_or("", |half| half.trim()), "auto");
        vec![name.unwrap_or_else(|| "none".into()), source.unwrap_or_else(|| "auto".into()), start, end, on, until]
    };
    beside(of, &top_level(value, ',').into_iter().map(one).collect::<Vec<_>>())
}

fn list_style(value: &str) -> Given {
    let (mut place, mut image, mut kind) = (None, None, None);
    let mut none = 0;
    for word in words(value) {
        let lower = word.to_ascii_lowercase();
        if matches!(lower.as_str(), "inside" | "outside") {
            place = Some(lower);
        } else if lower == "none" {
            none += 1;
        } else if takes("list-style-image", &lower) == Some(true) {
            image = Some(own("list-style-image", word));
        } else {
            kind = Some(own("list-style-type", word));
        }
    }
    if none > 0 && kind.is_none() {
        kind = Some("none".into());
        none -= 1;
    }
    if none > 0 && image.is_none() {
        image = Some("none".into());
    }
    let or = |value: Option<String>| value.unwrap_or_else(|| "initial".into());
    vec![("list-style-position", or(place)), ("list-style-image", or(image)), ("list-style-type", or(kind))]
}

fn flex(of: &[&'static str], all: &[String], lower: &str) -> Given {
    if lower == "none" {
        return vec![(of[0], "0".into()), (of[1], "0".into()), (of[2], "auto".into())];
    }
    let [mut grow, mut shrink, mut basis] = [None, None, None];
    for word in all {
        let number = takes("flex-grow", &word.to_ascii_lowercase()) == Some(true);
        if number && grow.is_none() {
            grow = Some(own(of[0], word));
        } else if number && shrink.is_none() {
            shrink = Some(own(of[1], word));
        } else {
            basis = Some(own(of[2], word));
        }
    }
    let rest = if grow.is_some() { "0%" } else { "auto" };
    vec![(of[0], grow.unwrap_or_else(|| "1".into())), (of[1], shrink.unwrap_or_else(|| "1".into())), (of[2], basis.unwrap_or_else(|| rest.into()))]
}

fn font(of: &[&'static str], value: &str) -> Given {
    let all = words(value);
    let mut given: std::collections::HashMap<&str, String> = Default::default();
    let mut at = 0;
    while at < all.len() {
        let lower = all[at].to_ascii_lowercase();
        let is = |name: &str| takes(name, &lower) == Some(true) && takes("font-size", &lower) != Some(true);
        let turned = || all.get(at + 1).is_some_and(|word| *word != "0" && crate::registered::angle(word).is_some());
        match lower.as_str() {
            "normal" => {}
            "oblique" if turned() => {
                given.insert("font-style", own("font-style", &format!("oblique {}", all[at + 1])));
                at += 1;
            }
            "italic" | "oblique" => drop(given.insert("font-style", lower)),
            "small-caps" => drop(given.insert("font-variant-caps", lower)),
            _ if is("font-weight") => drop(given.insert("font-weight", own("font-weight", all[at]))),
            _ if is("font-stretch") => drop(given.insert("font-stretch", lower)),
            _ => break,
        }
        at += 1;
    }
    if let Some(size) = all.get(at) {
        given.insert("font-size", own("font-size", size));
        at += 1;
    }
    if all.get(at) == Some(&"/") {
        given.insert("line-height", all.get(at + 1).map(|line| own("line-height", line)).unwrap_or_default());
        at += 2;
    }
    given.insert("font-family", own("font-family", &all[at.min(all.len())..].join(" ").replace(" ,", ",")));
    let initial = |name: &str| match name {
        "font-size-adjust" => "none",
        "font-kerning" | "font-optical-sizing" => "auto",
        _ => "normal",
    };
    of.iter().map(|name| (*name, given.remove(name).unwrap_or_else(|| initial(name).into()))).collect()
}

fn font_variant(of: &[&'static str], value: &str) -> Given {
    let mut given: Vec<Vec<String>> = vec![Vec::new(); of.len()];
    for word in words(value) {
        let lower = word.to_ascii_lowercase();
        if lower == "none" {
            given[0].push(lower);
        } else if lower != "normal"
            && let Some(k) = (0..of.len()).find(|&k| takes(of[k], &lower) == Some(true))
        {
            given[k].push(if lower.contains('(') { word.to_string() } else { lower });
        }
    }
    of.iter().zip(given).map(|(name, words)| (*name, if words.is_empty() { "normal".into() } else { own(name, &words.join(" ")) })).collect()
}

/// Lists beside one another, a value for each layer.
fn beside(of: &[&'static str], rows: &[Vec<String>]) -> Given {
    of.iter().enumerate().map(|(k, name)| (*name, rows.iter().map(|row| row[k].as_str()).collect::<Vec<_>>().join(", "))).collect()
}

fn is_time(word: &str) -> bool {
    takes("transition-delay", word) == Some(true) && !is_wide(word)
}

fn transition(of: &[&'static str], value: &str) -> Given {
    let one = |layer: &str| {
        let mut row = ["normal", "0s", "ease", "0s", "all"].map(str::to_string);
        let (mut times, mut behaves) = (0, false);
        for word in words(layer) {
            let lower = word.to_ascii_lowercase();
            if times < 2 && is_time(&lower) {
                // (A time below zero is no duration.)
                times = if times == 0 && !lower.starts_with('-') { 1 } else { 2 };
                row[2 * times - 1] = own("transition-delay", word);
            } else if takes("transition-timing-function", &lower) == Some(true) {
                row[2] = own("transition-timing-function", word);
            } else if !behaves && matches!(lower.as_str(), "normal" | "allow-discrete") {
                (behaves, row[0]) = (true, lower);
            } else {
                row[4] = own("transition-property", word);
            }
        }
        row.to_vec()
    };
    beside(of, &top_level(value, ',').into_iter().map(one).collect::<Vec<_>>())
}

fn animation(of: &[&'static str], value: &str) -> Given {
    let one = |layer: &str| {
        let mut row = ["auto", "ease", "0s", "1", "normal", "none", "running", "none"].map(str::to_string);
        let mut set = [false; 8];
        for word in words(layer) {
            let lower = word.to_ascii_lowercase();
            let string = word.starts_with(['"', '\'']);
            // (A time below zero is no duration.)
            let k = if is_time(&lower) && !(set[0] && set[2]) {
                if set[0] || lower.starts_with('-') { 2 } else { 0 }
            } else if lower == "auto" && !set[0] {
                0
            } else {
                [1, 3, 4, 5, 6].into_iter().find(|&k| !string && !set[k] && takes(of[k], &lower) == Some(true)).unwrap_or(7)
            };
            set[k] = true;
            row[k] = if lower == "auto" && k == 0 { lower } else { own(if k == 0 { "animation-delay" } else { of[k] }, word) };
        }
        row.to_vec()
    };
    let mut out = beside(&of[..8], &top_level(value, ',').into_iter().map(one).collect::<Vec<_>>());
    out.extend([(of[8], "auto".to_string()), (of[9], "normal".to_string()), (of[10], "normal".to_string())]);
    out
}

/// The layers of `background` or of `mask`.
fn layers(mask: bool, of: &[&'static str], value: &str) -> Given {
    let mut color = None;
    let mut one = |layer: &str| {
        let (mut image, mut scroll, mut composite, mut mode) = (None, None, None, None);
        let (mut place, mut size, mut repeat, mut boxes): (Vec<String>, Vec<String>, Vec<String>, Vec<String>) = Default::default();
        let mut sized = false;
        for word in words(layer) {
            let lower = word.to_ascii_lowercase();
            let is = |name: &str| takes(name, &lower) == Some(true);
            if word == "/" {
                sized = true;
            } else if sized && size.len() < 2 && is("background-size") {
                size.push(word.to_string());
            } else if is("background-image") {
                image = Some(own("background-image", word));
            } else if is("background-repeat") {
                repeat.push(lower);
            } else if !mask && is("background-attachment") {
                scroll = Some(lower);
            } else if is(if mask { "mask-clip" } else { "background-clip" }) || mask && matches!(lower.as_str(), "border" | "content" | "padding" | "text") {
                // (`-webkit-mask`'s own words too.)
                boxes.push(lower);
            } else if mask && is("mask-composite") {
                composite = Some(lower);
            } else if mask && is("mask-mode") {
                mode = Some(lower);
            } else if is("background-position") {
                place.push(word.to_string());
            } else {
                color = Some(own("background-color", word));
            }
        }
        let [x, y] = if place.is_empty() { ["0%".to_string(), "0%".to_string()] } else { place_parts(&place.join(" ")) };
        let said = |name: &str, given: &[String], initial: &str| if given.is_empty() { initial.to_string() } else { own(name, &given.join(" ")) };
        let (size, repeat) = (said("background-size", &size, "auto"), said("background-repeat", &repeat, "repeat"));
        // (One box alone is both, but one that nothing starts from.)
        let clip = boxes.last().cloned();
        let origin = boxes.iter().find(|one| takes("mask-origin", one) == Some(true) || matches!(one.as_str(), "border" | "content" | "padding")).cloned().or_else(|| clip.clone().filter(|clip| clip == "border-area").map(|_| "border-box".into()));
        let or = |value: Option<String>, initial: &str| value.unwrap_or_else(|| initial.into());
        if mask {
            vec![or(image, "initial"), x, y, size, repeat, or(origin, "border-box"), or(clip, "border-box"), or(composite, "add"), or(mode, "match-source")]
        } else {
            vec![or(image, "none"), x, y, size, repeat, or(scroll, "scroll"), or(origin, "padding-box"), or(clip, "border-box")]
        }
    };
    let rows: Vec<Vec<String>> = top_level(value, ',').into_iter().map(&mut one).collect();
    let mut out = beside(if mask { of } else { &of[..8] }, &rows);
    if !mask {
        out.push((of[8], color.unwrap_or_else(|| "transparent".into())));
    }
    out
}

/// Lists as long as one another, a row for each layer; None when they are not.
fn layers_of<'a>(lists: &[&'a str]) -> Option<Vec<Vec<&'a str>>> {
    let lists: Vec<Vec<&str>> = lists.iter().map(|list| top_level(list, ',').into_iter().map(str::trim).collect()).collect();
    let count = lists.first()?.len();
    lists.iter().all(|list| list.len() == count).then(|| (0..count).map(|i| lists.iter().map(|list| list[i]).collect()).collect())
}

/// The ones of `given` that say something, apart by spaces: not `initial`, nor what they are when they are not said.
fn but(given: &[&str], initial: &[&str]) -> String {
    given.iter().enumerate().filter(|(k, value)| **value != "initial" && initial.get(*k) != Some(value)).map(|(_, value)| *value).collect::<Vec<_>>().join(" ")
}

/// A shorthand's value from its longhands', in their order; nothing where it cannot say them.
fn join(name: &str, given: &[&str]) -> String {
    let of = longhands(name).unwrap_or_default();
    let or = |text: String, other: &str| if text.is_empty() { other.to_string() } else { text };
    let when = |whole: bool, text: String| if whole { text } else { String::new() };
    let alike = |all: &[&str]| all.iter().all(|value| *value == all[0]);
    match name {
        "border-radius" => {
            let part = |k: usize| given.iter().map(|corner| words(corner)).map(|w| w.get(k).or(w.first()).copied().unwrap_or("")).collect::<Vec<_>>();
            let (across, down) = (sides_text(&part(0)), sides_text(&part(1)));
            if across == down { across } else { format!("{across} / {down}") }
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => but(given, &NO_SIDE),
        "border" => {
            let whole = alike(&given[..4]) && alike(&given[4..8]) && alike(&given[8..12]) && but(&given[12..], &NO_IMAGE).is_empty();
            when(whole, but(&[given[0], given[4], given[8]], &NO_SIDE))
        }
        "border-block" | "border-inline" => when(given[0] == given[1] && given[2] == given[3] && given[4] == given[5], but(&[given[0], given[2], given[4]], &NO_SIDE)),
        "border-block-start" | "border-block-end" | "border-inline-start" | "border-inline-end" | "outline" | "list-style" | "text-emphasis" | "-webkit-text-stroke" => but(given, &[]),
        "text-decoration" => or(but(given, &["none", "auto", "solid", "currentcolor"]), "none"),
        "border-image" => {
            let given: Vec<&str> = given.iter().zip(NO_IMAGE).map(|(value, initial)| if *value == "initial" { initial } else { value }).collect();
            if given[1..] == NO_IMAGE[1..] { given[0].to_string() } else { format!("{} {} / {} / {} {}", given[0], given[1], given[2], given[3], given[4]) }
        }
        "-webkit-mask-box-image" => String::new(),
        "flex" => given.join(" "),
        "flex-flow" => or(but(given, &["row", "nowrap"]), "row"),
        "columns" => {
            let (first, more) = (or(but(&given[..2], &["auto", "auto"]), "auto"), but(&given[2..], &["auto", "auto"]));
            if more.is_empty() { first } else { format!("{first} / {more}") }
        }
        "container" => if matches!(given[1], "normal" | "initial") { given[0].to_string() } else { format!("{} / {}", given[0], given[1]) },
        "grid-area" | "grid-row" | "grid-column" => {
            let mut lines: Vec<&str> = given.iter().map(|line| if *line == "initial" { "auto" } else { line }).collect();
            while lines.len() > 1 {
                let from = if lines.len() == 4 { lines[1] } else { lines[0] };
                if lines[lines.len() - 1] != if is_named_line(from) { from } else { "auto" } {
                    break;
                }
                lines.pop();
            }
            lines.join(" / ")
        }
        "white-space" => match (given[0], given[1]) {
            ("collapse" | "initial", "wrap" | "initial") => "normal".into(),
            ("collapse" | "initial", "nowrap") => "nowrap".into(),
            ("preserve", "nowrap") => "pre".into(),
            ("preserve", "wrap" | "initial") => "pre-wrap".into(),
            ("preserve-breaks", "wrap" | "initial") => "pre-line".into(),
            ("break-spaces", "wrap" | "initial") => "break-spaces".into(),
            (collapse, wrap) => format!("{collapse} {wrap}"),
        },
        "text-wrap" => or(but(given, &["wrap", "auto"]), "wrap"),
        "marker" => when(alike(given), given[0].to_string()),
        "font" => {
            let at = |name: &str| given[of.iter().position(|longhand| *longhand == name).unwrap_or(0)];
            let plain = |name: &str, initial: &str| at(name) == initial || at(name) == "initial";
            let normal = ["variant-ligatures", "variant-numeric", "variant-east-asian", "variant-alternates", "variant-position", "variant-emoji", "language-override", "feature-settings", "variation-settings"];
            let whole = normal.iter().all(|name| plain(&format!("font-{name}"), "normal")) && plain("font-size-adjust", "none") && plain("font-kerning", "auto") && plain("font-optical-sizing", "auto");
            let size = if plain("line-height", "normal") { at("font-size").to_string() } else { format!("{} / {}", at("font-size"), at("line-height")) };
            let first = but(&["font-style", "font-variant-caps", "font-weight", "font-stretch"].map(at), &["normal"; 4]);
            let text = [first, size, at("font-family").to_string()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
            when(whole && matches!(at("font-variant-caps"), "normal" | "small-caps" | "initial") && !at("font-stretch").contains(['%', '(']), text)
        }
        "font-variant" if given[0] == "none" => when(but(&given[1..], &["normal"; 6]).is_empty(), "none".into()),
        // (The capitals before the figures.)
        "font-variant" => or(but(&[given[0], given[3], given[1], given[2], given[4], given[5], given[6]], &["normal"; 7]), "normal"),
        "transition" => {
            let one = |v: &Vec<&str>| {
                // (A delay is told from a duration by coming after one, or below zero.)
                let alone = v[3] == "0s" || v[1] == "0s" && v[3].starts_with('-');
                let times = if alone { but(&[v[1], v[2], v[3]], &["0s", "ease", "0s"]) } else { [v[1], v[2], v[3]].into_iter().filter(|part| *part != "ease").collect::<Vec<_>>().join(" ") };
                let parts = [but(&[v[4]], &["all"]), times, but(&[v[0]], &["normal"])];
                or(parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "), "all")
            };
            layers_of(given).map(|rows| rows.iter().map(one).collect::<Vec<_>>().join(", ")).unwrap_or_default()
        }
        "animation" => {
            let rows = layers_of(&given[..8]).map(|rows| rows.iter().map(|row| row.join(" ")).collect::<Vec<_>>().join(", "));
            when(but(&given[8..], &["auto", "normal", "normal"]).is_empty(), rows.unwrap_or_default())
        }
        "background-position" | "mask-position" => layers_of(given).map(|rows| rows.iter().map(|row| row.join(" ")).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
        "background" | "mask" => layers_text(name == "mask", given),
        "grid-template" => grid_template_text(given),
        "grid" => {
            let plain = |k: usize, initial: &str| given[k] == initial || given[k] == "initial";
            if plain(3, "row") && plain(4, "auto") && plain(5, "auto") {
                return grid_template_text(&given[..3]);
            }
            let dense = if given[3].contains("dense") { " dense" } else { "" };
            let size = |k: usize| if plain(k, "auto") { String::new() } else { format!(" {}", given[k]) };
            if given[3].starts_with("column") {
                when(plain(2, "none") && plain(1, "none") && plain(5, "auto"), format!("{} / auto-flow{dense}{}", given[0], size(4)))
            } else {
                when(plain(2, "none") && plain(0, "none") && plain(4, "auto"), format!("auto-flow{dense}{} / {}", size(5), given[1]))
            }
        }
        "offset" => {
            let anchor = if matches!(given[4], "auto" | "initial") { String::new() } else { format!(" / {}", given[4]) };
            or(but(&given[..4], &["normal", "none", "0px", "auto"]), if anchor.is_empty() { "normal" } else { "none" }) + &anchor
        }
        "column-rule" | "row-rule" => rules_text(given),
        "rule" => when(given[..3] == given[3..], rules_text(&given[..3])),
        "timeline-trigger" => trigger_text(given),
        "timeline-trigger-active-range" => layers_of(given).map(|rows| rows.iter().map(|row| active_range(row[0], row[1])).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
        _ if !name.starts_with("corner-") && name != "interest-delay" && told::SHORTHANDS.split(' ').any(|short| short == name) => {
            let value = |longhand: &str, given: &str| if given == "initial" { initial_of(longhand).to_string() } else { given.to_string() };
            told::together(name, &mut |longhand: &str| of.iter().position(|name| *name == longhand).map_or_else(String::new, |k| value(longhand, given[k])))
        }
        _ => sides_text(given),
    }
}

fn layers_text(mask: bool, given: &[&str]) -> String {
    let Some(rows) = layers_of(&given[..if mask { 9 } else { 8 }]) else { return String::new() };
    let last = rows.len();
    let layer = |(i, v): (usize, &Vec<&str>)| {
        let is = |k: usize, initial: &str| v[k] == initial || v[k] == "initial";
        let mut out: Vec<String> = Vec::new();
        out.extend((!is(0, "none")).then(|| v[0].to_string()));
        if !is(1, "0%") || !is(2, "0%") || !is(3, "auto") {
            out.push(if is(3, "auto") { format!("{} {}", v[1], v[2]) } else { format!("{} {} / {}", v[1], v[2], v[3]) });
        }
        out.extend((!is(4, "repeat")).then(|| v[4].to_string()));
        out.extend((!mask && !is(5, "scroll")).then(|| v[5].to_string()));
        let (origin, clip, first) = if mask { (v[5], v[6], "border-box") } else { (v[6], v[7], "padding-box") };
        if mask && clip == "no-clip" && origin == first || clip == "border-area" && origin == "border-box" {
            out.push(clip.into());
        } else if origin != first || clip != "border-box" {
            out.push(origin.into());
            out.extend((clip != origin).then(|| clip.to_string()));
        }
        if mask {
            out.extend((!is(7, "add")).then(|| v[7].to_string()));
            out.extend((!is(8, "match-source")).then(|| v[8].to_string()));
        } else if i + 1 == last && !matches!(given[8], "transparent" | "initial") {
            out.push(given[8].to_string());
        }
        if out.is_empty() { "none".into() } else { out.join(" ") }
    };
    rows.iter().enumerate().map(layer).collect::<Vec<_>>().join(", ")
}

fn grid_template_text(given: &[&str]) -> String {
    let [rows, columns, areas] = [0, 1, 2].map(|k| if given[k] == "initial" { "none" } else { given[k] });
    if areas == "none" {
        return if rows == "none" && columns == "none" { "none".into() } else { format!("{rows} / {columns}") };
    }
    let mut out: Vec<&str> = Vec::new();
    let mut areas = words(areas).into_iter();
    for size in super::tracks::words(rows) {
        if size.starts_with('[') {
            out.push(size);
            continue;
        }
        let Some(area) = areas.next() else { return String::new() };
        out.push(area);
        out.extend((size != "auto").then_some(size));
    }
    if areas.next().is_some() {
        return String::new();
    }
    if columns == "none" { out.join(" ") } else { format!("{} / {columns}", out.join(" ")) }
}

/// The rules of an axis: each one's width, style and colour, repeated together.
fn rules_text(given: &[&str]) -> String {
    let repeated = |value: &str| {
        let (times, what) = value.strip_prefix("repeat(")?.strip_suffix(')')?.split_once(',')?;
        Some((times.trim().to_string(), what.trim().to_string()))
    };
    let one = |row: &Vec<&str>| {
        let times = row.iter().find_map(|value| repeated(value)).map(|(times, _)| times);
        // (All of one `repeat()`, of as many, or they say no list together.)
        let parts = |value: &str| repeated(value).map(|(times, what)| (times, top_level(&what, ',').len()));
        if row.iter().any(|value| parts(value) != parts(row[0])) {
            return None;
        }
        let bare: Vec<String> = row.iter().map(|value| repeated(value).map_or_else(|| value.to_string(), |(_, what)| what)).collect();
        // (A `repeat()` may hold some, each its own line.)
        let lists: Vec<Vec<&str>> = bare.iter().map(|value| top_level(value, ',')).collect();
        let line = |i: usize| {
            let text = but(&lists.iter().map(|list| list[i % list.len()].trim()).collect::<Vec<_>>(), &NO_SIDE);
            if text.is_empty() { "medium".to_string() } else { text }
        };
        let text = (0..lists.iter().map(Vec::len).max().unwrap_or(1)).map(line).collect::<Vec<_>>().join(", ");
        Some(times.map_or_else(|| text.clone(), |times| format!("repeat({times}, {text})")))
    };
    layers_of(given).and_then(|rows| rows.iter().map(one).collect::<Option<Vec<_>>>()).map(|rows| rows.join(", ")).unwrap_or_default()
}

/// The range a trigger goes on in: its end left out where its start says it.
fn active_range(start: &str, end: &str) -> String {
    let said = told::together("timeline-trigger-active-range", &mut |longhand: &str| if longhand.ends_with("start") { start.to_string() } else { end.to_string() });
    if start == "auto" && end != "auto" { format!("{start} {end}") } else { said }
}

/// `timeline-trigger`: of each, what is not its initial value.
fn trigger_text(given: &[&str]) -> String {
    let one = |v: &Vec<&str>| {
        let range = |start: &str, end: &str, name: &str| told::together(name, &mut |longhand: &str| if longhand.ends_with("start") { start.to_string() } else { end.to_string() });
        let mut out: Vec<String> = Vec::new();
        out.extend((v[0] != "none").then(|| v[0].to_string()));
        out.extend((v[1] != "auto" && (v[1] != "none" || v[0] != "none")).then(|| v[1].to_string()));
        out.extend(Some(range(v[2], v[3], "timeline-trigger-activation-range")).filter(|first| first != "normal"));
        out.extend(Some(active_range(v[4], v[5])).filter(|second| second != "auto").map(|second| format!("/ {second}")));
        if out.is_empty() { "none".into() } else { out.join(" ") }
    };
    layers_of(given).map(|rows| rows.iter().map(one).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

/// What `all` stands for, in Chromium's order, the longhands a shorthand says as it.
const EVERY: &str = include_str!("every.txt");

#[cfg(test)]
mod tests {
    use super::*;

    fn style(css: &[(&str, &str)]) -> Style {
        Style::read(css.iter().map(|(name, value)| (*name, *value, false)))
    }

    #[test]
    fn a_value_is_read_back_as_chromium_writes_it() {
        for (name, value, read) in [
            ("color", "RED", "red"),
            ("color", "#ff0000", "rgb(255, 0, 0)"),
            ("color", "color-mix(in srgb, red 30%, blue)", "color-mix(in srgb, red 30%, blue 70%)"),
            ("width", "calc(1px * 2 + 10%)", "calc(10% + 2px)"),
            ("width", "calc(100% - (10px + 1em))", "calc(100% - 1em - 10px)"),
            ("width", "max(1px, 2px)", "calc(2px)"),
            ("width", "calc(12px * sibling-index())", "calc(12px * sibling-index())"),
            ("margin-left", "0", "0px"),
            ("opacity", ".50", "0.5"),
            ("line-height", "0", "0"),
            ("animation-name", "Foo", "Foo"),
            ("font-family", "Arial, 'A B', Foo Bar", "Arial, \"A B\", \"Foo Bar\""),
            ("box-shadow", "1px 2px red", "red 1px 2px"),
            ("transform", "translate(10px,20px)  ROTATE(45deg) scale(50%)", "translate(10px, 20px) rotate(45deg) scale(0.5)"),
            ("transform-origin", "left", "left center"),
            ("clip-path", "polygon(0 0,100% 0,50% 100%)", "polygon(0px 0px, 100% 0px, 50% 100%)"),
            ("transition-timing-function", "steps(2, end)", "steps(2)"),
            ("width", "var(--a)", "var(--a)"),
            ("margin", "1px 1px", "1px"),
            ("flex", "1", "1 1 0%"),
            ("border", "solid", "solid"),
            ("background", "#F00 url(a.png) no-repeat center / 10px 20px", "url(\"a.png\") center center / 10px 20px no-repeat rgb(255, 0, 0)"),
            ("grid-area", "a", "a"),
            ("transition", "opacity .5s ease-in, width 1s", "opacity 0.5s ease-in, width 1s"),
        ] {
            assert_eq!(said(name, value), read, "{name}: {value}");
        }
    }

    #[test]
    fn old_names_are_the_propertys_in_their_own_words() {
        for (name, value, text) in [
            ("-webkit-transform", "scale(2)", "transform: scale(2);"),
            ("grid-gap", "1px 2px", "gap: 1px 2px;"),
            ("-webkit-background-origin", "border", "background-origin: border;"),
            ("-webkit-background-size", "min(10px, 2em)", "background-size: min(10px, 2em) min(10px, 2em);"),
            ("-webkit-background-size", "10px, 20px", "background-size: 10px, 20px 20px;"),
            ("-webkit-perspective", "calc(2 * 3)", "perspective: 6px;"),
            ("-webkit-mask", "border", "mask: border;"),
            ("-webkit-mask", "text", "mask: border-box text;"),
            ("page-break-after", "always", "break-after: page;"),
            ("page-break-after", "var(--a)", "break-after: ;"),
            ("-webkit-writing-mode", "vertical-rl", "-webkit-writing-mode: vertical-rl;"),
            // (And the parts of a list that a `repeat()` holds.)
            ("column-rule", "repeat(2, 1px solid red, 2px dotted blue)", "column-rule: repeat(2, 1px solid red, 2px dotted blue);"),
        ] {
            assert_eq!(style(&[(name, value)]).text(), text, "{name}: {value}");
        }
        for (name, value, read) in [("page-break-after", "always", "always"), ("page-break-after", "var(--a)", "var(--a)"), ("-webkit-column-break-after", "always", ""), ("-webkit-column-break-after", "avoid", ""), ("page-break-after", "avoid", "avoid")] {
            assert_eq!(style(&[(name, value)]).value(name), read, "{name}: {value}");
        }
    }

    #[test]
    fn longhands_and_shorthands_say_one_another() {
        let one = style(&[("margin", "5px"), ("margin-top", "3px")]);
        assert_eq!((one.value("margin").as_str(), one.value("margin-left").as_str(), one.text().as_str()), ("3px 5px 5px", "5px", "margin: 3px 5px 5px;"));
        assert_eq!(one.0.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["margin-top", "margin-right", "margin-bottom", "margin-left"]);
        let three = style(&[("margin-top", "1px"), ("margin-right", "2px")]);
        assert_eq!((three.value("margin").as_str(), three.text().as_str()), ("", "margin-top: 1px; margin-right: 2px;"));
        let open = style(&[("margin", "var(--a)"), ("margin-top", "3px")]);
        assert_eq!(open.text(), "margin-top: 3px; margin-right: ; margin-bottom: ; margin-left: ;");
        assert_eq!(style(&[("border", "1px solid red"), ("border-left-color", "#00f")]).text(), "border-width: 1px; border-style: solid; border-color: red red red rgb(0, 0, 255); border-image: none;");
        let mixed = Style::read([("margin", "5px", false), ("margin-top", "3px", true)]);
        assert!(mixed.value("margin").is_empty() && mixed.is_important("margin-top") && !mixed.is_important("margin"));
        let all = style(&[("color", "red"), ("all", "initial"), ("margin", "1px")]);
        assert_eq!((all.value("color").as_str(), all.value("margin").as_str(), all.0.len()), ("initial", "1px", 5));
        assert!(all.text().starts_with("color-scheme: initial; ") && all.text().ends_with(" z-index: initial; margin: 1px;"));
    }
}
