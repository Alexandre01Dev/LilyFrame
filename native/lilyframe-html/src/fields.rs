//! What a field's value is refused for (HTML §4.10.21), one answer for style sheets (`:valid`, `:in-range`) and for scripts
//! (`validity`, `validationMessage`): the compiler and the bridge each say what the field is, this what is wrong with it. As
//! Edge 159 answers (`tests/fields.txt`, 350 cases asked of it).

/// What a value may be refused for, a bit each, in the order of `ValidityState`'s members.
pub const VALUE_MISSING: u16 = 1;
pub const TYPE_MISMATCH: u16 = 1 << 1;
pub const PATTERN_MISMATCH: u16 = 1 << 2;
pub const TOO_LONG: u16 = 1 << 3;
pub const TOO_SHORT: u16 = 1 << 4;
pub const RANGE_UNDERFLOW: u16 = 1 << 5;
pub const RANGE_OVERFLOW: u16 = 1 << 6;
pub const STEP_MISMATCH: u16 = 1 << 7;
pub const BAD_INPUT: u16 = 1 << 8;
pub const CUSTOM_ERROR: u16 = 1 << 9;
/// The field is not judged at all (`willValidate` is false), whatever the others say.
pub const BARRED: u16 = 1 << 15;

/// A field as its page has it now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Field<'a> {
    /// `input`, `textarea`, `select`, `button`, or another that is never judged (`fieldset`, `output`, `object`).
    pub tag: &'a str,
    /// An input's or a button's `type`, one of HTML's in lower case.
    pub kind: &'a str,
    pub value: &'a str,
    /// Its `value` attribute: steps are counted from it where there is no `min`.
    pub first: Option<&'a str>,
    pub min: Option<&'a str>,
    pub max: Option<&'a str>,
    pub step: Option<&'a str>,
    pub pattern: Option<&'a str>,
    pub min_length: Option<u32>,
    pub max_length: Option<u32>,
    pub required: bool,
    pub multiple: bool,
    /// Checked; of a list, that one of its options is chosen, and not the one that stands for none (`placeholder`); of a file's,
    /// that it has one.
    pub chosen: bool,
    /// Of a radio button: it has a name, one of its group is required, one is checked.
    pub group: [bool; 3],
    /// Itself or by what it is in (`:disabled`).
    pub disabled: bool,
    pub read_only: bool,
    /// In a `datalist`.
    pub listed: bool,
    /// Its value is what its user wrote: lengths are of those alone.
    pub typed: bool,
    /// What its user wrote is no value of its type.
    pub bad: bool,
    /// A script gave it a message (`setCustomValidity`).
    pub custom: bool,
}

/// Whether an option of a list stands for no choice (HTML's placeholder label option): the list's first and its own child, of no
/// value, where one is chosen of a list that drops down.
pub fn placeholder(first: bool, own_child: bool, value: &str, multiple: bool, size: u32) -> bool {
    first && own_child && value.is_empty() && !multiple && size <= 1
}

fn has_pattern(kind: &str) -> bool {
    matches!(kind, "text" | "search" | "tel" | "url" | "email" | "password")
}

/// What is wrong with a field: the flags above.
pub fn refused(field: &Field) -> u16 {
    let input = field.tag == "input";
    let barred = field.disabled
        || field.listed
        || match field.tag {
            "input" => field.read_only || matches!(field.kind, "hidden" | "button" | "reset" | "image"),
            "textarea" => field.read_only,
            "button" => field.kind != "submit",
            "select" => false,
            _ => true,
        };
    let mut flags = if barred { BARRED } else { 0 };
    if field.custom {
        flags |= CUSTOM_ERROR;
    }
    // (What is written in it alone is of no account where nobody can write.)
    let empty = field.value.is_empty() && !field.disabled && !field.read_only;
    let missing = match (field.tag, field.kind) {
        ("select", _) => field.required && !field.chosen,
        ("textarea", _) => field.required && empty,
        ("input", "checkbox" | "file") => field.required && !field.chosen,
        ("input", "radio") => field.group[0] && (field.required || field.group[1]) && !field.chosen && !field.group[2],
        ("input", "hidden" | "range" | "color" | "submit" | "image" | "reset" | "button") => false,
        ("input", kind) => field.required && (empty || scale(kind).is_some() && !field.disabled && !field.read_only && number_of(kind, field.value).is_none()),
        _ => false,
    };
    if missing {
        flags |= VALUE_MISSING;
    }
    if field.bad && input {
        flags |= BAD_INPUT;
    }
    let long = |flags: &mut u16| {
        let written = field.value.encode_utf16().count();
        if field.typed && written > 0 {
            if field.max_length.is_some_and(|most| written > most as usize) {
                *flags |= TOO_LONG;
            }
            if field.min_length.is_some_and(|least| written < least as usize) {
                *flags |= TOO_SHORT;
            }
        }
    };
    if field.tag == "textarea" {
        long(&mut flags);
    }
    if !input || field.value.is_empty() {
        return flags;
    }
    let several = field.kind == "email" && field.multiple;
    let wrong = match field.kind {
        "email" if several => field.value.split(',').any(|one| wrong_address(trimmed(one)).is_some()),
        "email" => wrong_address(trimmed(field.value)).is_some(),
        "url" => !is_url(trimmed(field.value)),
        _ => false,
    };
    if wrong {
        flags |= TYPE_MISMATCH;
    }
    if has_pattern(field.kind) {
        // (One that is no expression, or that this does not follow, matches all.)
        if let Some(pattern) = field.pattern {
            let matches = |value: &str| crate::pattern::matches(pattern, value) != Some(false);
            if !(if several { field.value.split(',').all(|one| matches(trimmed(one))) } else { matches(field.value) }) {
                flags |= PATTERN_MISMATCH;
            }
        }
        long(&mut flags);
    }
    if let Some(range) = Range::of(field) {
        let (under, over) = (range.min.is_some_and(|min| range.value < min), range.max.is_some_and(|max| range.value > max));
        // (A time's `max` before its `min` goes round midnight.)
        if range.turns() {
            if under && over {
                flags |= RANGE_UNDERFLOW | RANGE_OVERFLOW;
            }
        } else {
            flags |= if under { RANGE_UNDERFLOW } else { 0 } | if over { RANGE_OVERFLOW } else { 0 };
        }
        if range.steps().is_some() {
            flags |= STEP_MISMATCH;
        }
    }
    flags
}

/// Whether a value is between its field's `min` and `max`; None for a field that has neither, or no such values.
pub fn in_range(field: &Field) -> Option<bool> {
    if field.kind == "range" {
        return Some(true);
    }
    let bound = |text: Option<&str>| text.and_then(|text| number_of(field.kind, text)).is_some();
    if field.tag != "input" || !(bound(field.min) || bound(field.max)) {
        return None;
    }
    Some(refused(field) & (RANGE_UNDERFLOW | RANGE_OVERFLOW) == 0)
}

fn trimmed(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\u{c}'])
}

// ---- Numbers, dates and times, all as numbers. ----

/// What a type's numbers are in: how many of them a step of 1 is, and the step it has without a `step`.
fn scale(kind: &str) -> Option<(f64, f64)> {
    Some(match kind {
        "number" => (1.0, 1.0),
        "date" => (86_400_000.0, 1.0),
        "month" => (1.0, 1.0),
        "week" => (604_800_000.0, 1.0),
        "time" | "datetime-local" => (1000.0, 60.0),
        _ => return None,
    })
}

/// A value of a type as a number: a `number`'s own, a month's among all months, the others' milliseconds. None where it is none.
fn number_of(kind: &str, text: &str) -> Option<f64> {
    let text = if kind == "number" { trimmed(text) } else { text };
    match kind {
        "number" => number(text),
        "date" => Some(date(text)? as f64 * 86_400_000.0),
        "month" => {
            let (year, month) = year_and(text, "-")?;
            (1..=12).contains(&month).then(|| ((year - 1970) * 12 + month - 1) as f64)
        }
        "week" => {
            let (year, week) = year_and(text, "-W")?;
            let first = first_week(year);
            (week >= 1 && first + (week - 1) * 7 < first_week(year + 1)).then(|| (first + (week - 1) * 7) as f64 * 86_400_000.0)
        }
        "time" => time(text),
        "datetime-local" => {
            let (day, hour) = text.split_once(['T', ' '])?;
            Some(date(day)? as f64 * 86_400_000.0 + time(hour)?)
        }
        _ => None,
    }
}

/// HTML's floating-point number (§2.4.4.3): no `+`, no dot without a digit after it.
pub fn number(text: &str) -> Option<f64> {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let (mantissa, exponent) = text.split_once(['e', 'E']).map_or((text, None), |(mantissa, exponent)| (mantissa, Some(exponent)));
    let mantissa = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let whole = match mantissa.split_once('.') {
        Some((whole, part)) => (whole.is_empty() || digits(whole)) && digits(part),
        None => digits(mantissa),
    };
    if !whole || exponent.is_some_and(|e| !digits(e.strip_prefix(['+', '-']).unwrap_or(e))) {
        return None;
    }
    text.parse().ok().filter(|n: &f64| n.is_finite())
}

/// Digits, as many as `count` (or that and more), as a number.
fn whole(text: &str, count: usize, more: bool) -> Option<i64> {
    ((text.len() == count || more && text.len() > count && text.len() < 7) && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

fn year_and(text: &str, between: &str) -> Option<(i64, i64)> {
    let (year, rest) = text.split_once(between)?;
    Some((whole(year, 4, true).filter(|year| *year > 0)?, whole(rest, 2, false)?))
}

/// A day of the calendar as those since 1 January 1970, and the other way (Howard Hinnant's `days_from_civil`).
fn day_of(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn calendar(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let (era, of_era) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1)
}

fn date(text: &str) -> Option<i64> {
    let (rest, day) = text.rsplit_once('-')?;
    let ((year, month), day) = (year_and(rest, "-")?, whole(day, 2, false)?);
    let at = day_of(year, month.clamp(1, 12), day.max(1));
    (calendar(at) == (year, month, day)).then_some(at)
}

/// The Monday a year's first week starts on: the one with its 4 January (ISO 8601).
fn first_week(year: i64) -> i64 {
    let fourth = day_of(year, 1, 4);
    fourth - (fourth + 3).rem_euclid(7)
}

fn time(text: &str) -> Option<f64> {
    let mut parts = text.split(':');
    let (hour, minute) = (whole(parts.next()?, 2, false)?, whole(parts.next()?, 2, false)?);
    let (second, thousandths) = match parts.next() {
        None => (0, 0),
        Some(second) => {
            let (second, part) = second.split_once('.').unwrap_or((second, "0"));
            let part = Some(part).filter(|part| (1..=3).contains(&part.len()))?;
            (whole(second, 2, false)?, whole(part, part.len(), false)? * 10i64.pow(3 - part.len() as u32))
        }
    };
    (parts.next().is_none() && hour < 24 && minute < 60 && second < 60).then(|| (((hour * 60 + minute) * 60 + second) * 1000 + thousandths) as f64)
}

/// A value among those its field takes.
struct Range<'a> {
    kind: &'a str,
    value: f64,
    min: Option<f64>,
    max: Option<f64>,
    /// Where its steps start and how long one is; None for `any`.
    step: Option<(f64, f64)>,
}

impl<'a> Range<'a> {
    fn of(field: &Field<'a>) -> Option<Self> {
        let (one, usual) = scale(field.kind)?;
        let read = |text: Option<&str>| text.and_then(|text| number_of(field.kind, text));
        let (value, min, max) = (read(Some(field.value))?, read(field.min), read(field.max));
        let base = min.or_else(|| read(field.first)).unwrap_or(if field.kind == "week" { -259_200_000.0 } else { 0.0 });
        let step = match field.step.map(trimmed) {
            Some(any) if any.eq_ignore_ascii_case("any") => None,
            given => Some((base, given.and_then(number).filter(|step| *step > 0.0).unwrap_or(usual) * one)),
        };
        Some(Self { kind: field.kind, value, min, max, step })
    }

    fn turns(&self) -> bool {
        self.kind == "time" && self.min.zip(self.max).is_some_and(|(min, max)| max < min)
    }

    /// The two steps its value is between, where it is on none (within what a number so far from the start can say).
    fn steps(&self) -> Option<[f64; 2]> {
        let (base, step) = self.step?;
        let turns = (self.value - base) / step;
        let off = (turns - turns.round()).abs();
        let error = f64::from(f32::EPSILON) / 2.0 + turns.abs() * f64::EPSILON * 4.0;
        (off > error).then(|| [base + turns.floor() * step, base + turns.ceil() * step])
    }
}

// ---- Addresses. ----

/// Why an address is none.
enum Wrong<'a> {
    NoAt,
    NothingBefore,
    NothingAfter,
    Before(char),
    After(char),
    /// Two dots, or one at an end, of what is after the `@`.
    Dots(&'a str),
    Other,
}

/// HTML's e-mail address (§4.10.5.1.5), its domain's letters of any language (they are sent as others).
fn wrong_address(address: &str) -> Option<Wrong<'_>> {
    let Some((before, after)) = address.split_once('@') else { return Some(Wrong::NoAt) };
    if before.is_empty() {
        return Some(Wrong::NothingBefore);
    }
    if after.is_empty() {
        return Some(Wrong::NothingAfter);
    }
    if let Some(c) = before.chars().find(|c| !(c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(*c))) {
        return Some(Wrong::Before(c));
    }
    if let Some(c) = after.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-') || c.is_alphanumeric())) {
        return Some(Wrong::After(c));
    }
    if after.starts_with('.') || after.ends_with('.') || after.contains("..") {
        return Some(Wrong::Dots(after));
    }
    let label = |label: &str| label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-');
    (!after.split('.').all(label)).then_some(Wrong::Other)
}

/// Whether a text is a whole address of a page or of anything else (`URL` takes it alone).
fn is_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else { return false };
    if !scheme.starts_with(|c: char| c.is_ascii_alphabetic()) || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)) {
        return false;
    }
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "ws" | "wss" | "ftp") {
        return true;
    }
    let place = rest.trim_start_matches(['/', '\\']).split(['/', '\\', '?', '#']).next().unwrap_or("");
    let host = place.rsplit_once('@').map_or(place, |(_, host)| host);
    let (host, port) = if host.starts_with('[') {
        let Some((inside, after)) = host.split_once(']') else { return false };
        if inside[1..].parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        (inside, after.strip_prefix(':').unwrap_or(after))
    } else {
        host.split_once(':').unwrap_or((host, ""))
    };
    let port = port.is_empty() || port.bytes().all(|b| b.is_ascii_digit()) && port.trim_start_matches('0').len() <= 5 && port.parse::<u32>().is_ok_and(|port| port < 65_536);
    // (A space in it is taken, as Chromium takes it.)
    !host.is_empty() && port && !host.contains(['<', '>', '^', '|', '%'])
}

// ---- What its user is told (`validationMessage`), in French or in English: Edge 159's own words. ----

/// The words of a language, `%` where a value goes.
struct Words {
    fill: &'static str,
    check: &'static str,
    file: &'static str,
    files: &'static str,
    one_of: &'static str,
    item: &'static str,
    address: &'static str,
    addresses: &'static str,
    no_address: &'static str,
    no_at: &'static str,
    nothing_after: &'static str,
    nothing_before: &'static str,
    symbol_after: &'static str,
    symbol_before: &'static str,
    dots: &'static str,
    url: &'static str,
    format: &'static str,
    longer: &'static str,
    shorter: &'static str,
    at_least: &'static str,
    at_most: &'static str,
    not_before: &'static str,
    not_after: &'static str,
    between: &'static str,
    ends: &'static str,
    steps: &'static str,
    step: &'static str,
    number: &'static str,
    incomplete: &'static str,
    week: &'static str,
    months: [&'static str; 12],
}

const FRENCH: Words = Words {
    fill: "Veuillez remplir ce champ.",
    check: "Veuillez cocher cette case si vous souhaitez continuer.",
    file: "Veuillez sélectionner un fichier.",
    files: "Veuillez sélectionner un ou plusieurs fichiers.",
    one_of: "Veuillez sélectionner l’une de ces options.",
    item: "Veuillez sélectionner un élément dans la liste.",
    address: "Veuillez entrer une adresse e-mail.",
    addresses: "Veuillez entrer une liste d’adresses e-mail séparées par des virgules.",
    no_address: "Veuillez entrer une adresse e-mail non vide.",
    no_at: "Insérez un symbole «\u{a0}@\u{a0}» dans l'adresse e-mail. «\u{a0}%\u{a0}» ne contient pas de «\u{a0}@\u{a0}».",
    nothing_after: "Entrer une partie après «\u{a0}@\u{a0}». «\u{a0}%\u{a0}» est incomplet.",
    nothing_before: "Entrer une partie suivie de «\u{a0}@\u{a0}». «\u{a0}%\u{a0}» est incomplet.",
    symbol_after: "Une partie suivant «\u{a0}@\u{a0}» ne doit pas contenir le symbole «\u{a0}%\u{a0}».",
    symbol_before: "Une partie suivie de «\u{a0}@\u{a0}» ne doit pas contenir le symbole «\u{a0}%\u{a0}».",
    dots: "«\u{a0}.\u{a0}» est utilisé à une position incorrecte dans «\u{a0}%\u{a0}».",
    url: "Veuillez entrer un code URL.",
    format: "Veuillez respecter le format demandé.",
    longer: "Veuillez allonger ce texte pour qu'il comporte au moins % caractères. Il en compte actuellement %.",
    shorter: "Veuillez réduire ce texte à % caractères maximum (vous utilisez actuellement % caractères).",
    at_least: "La valeur doit être supérieure ou égale à %.",
    at_most: "La valeur doit être inférieure ou égale à %.",
    not_before: "La valeur doit être % ou ultérieure.",
    not_after: "La valeur doit être % ou antérieure.",
    between: "La valeur doit être comprise entre % et %.",
    ends: "La valeur minimale (%) doit être inférieure à la valeur maximale (%).",
    steps: "Entrez une valeur valide. Les deux valeurs valides les plus proches sont % et %.",
    step: "Entrez une valeur valide. La valeur valide la plus proche est %.",
    number: "Veuillez entrer un nombre.",
    incomplete: "Veuillez entrer une valeur valide. Le champ est incomplet ou contient une date non valide.",
    week: "Semaine",
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
};

const ENGLISH: Words = Words {
    fill: "Please fill out this field.",
    check: "Please check this box if you want to proceed.",
    file: "Please select a file.",
    files: "Please select one or more files.",
    one_of: "Please select one of these options.",
    item: "Please select an item in the list.",
    address: "Please enter an email address.",
    addresses: "Please enter a comma separated list of email addresses.",
    no_address: "Please enter a non-empty email address.",
    no_at: "Please include an '@' in the email address. '%' is missing an '@'.",
    nothing_after: "Please enter a part following '@'. '%' is incomplete.",
    nothing_before: "Please enter a part followed by '@'. '%' is incomplete.",
    symbol_after: "A part following '@' should not contain the symbol '%'.",
    symbol_before: "A part followed by '@' should not contain the symbol '%'.",
    dots: "'.' is used at a wrong position in '%'.",
    url: "Please enter a URL.",
    format: "Please match the requested format.",
    longer: "Please lengthen this text to % characters or more (you are currently using % characters).",
    shorter: "Please shorten this text to % characters or less (you are currently using % characters).",
    at_least: "Value must be greater than or equal to %.",
    at_most: "Value must be less than or equal to %.",
    not_before: "Value must be % or later.",
    not_after: "Value must be % or earlier.",
    between: "Value must be between % and %.",
    ends: "The minimum value (%) must be less than the maximum value (%).",
    steps: "Please enter a valid value. The two nearest valid values are % and %.",
    step: "Please enter a valid value. The nearest valid value is %.",
    number: "Please enter a number.",
    incomplete: "Please enter a valid value. The field is incomplete or has an invalid date.",
    week: "Week",
    months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
};

/// `text` with each `%` one of `values`, in their order (put there once: a `%` of theirs stays).
fn told(text: &str, values: &[&str]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    for (at, part) in text.split('%').enumerate() {
        if at > 0 {
            out.push_str(values.next().unwrap_or(&""));
        }
        out.push_str(part);
    }
    out
}

/// A type's value (`number_of`) as its field shows it.
fn shown(kind: &str, value: f64, french: bool) -> String {
    let words = if french { &FRENCH } else { &ENGLISH };
    let clock = |ms: f64| {
        let seconds = (ms / 1000.0).floor() as i64;
        let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let second = if second == 0 { String::new() } else { format!(":{second:02}") };
        if french { format!("{hour:02}:{minute:02}{second}") } else { format!("{:02}:{minute:02}{second} {}", (hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" }) }
    };
    let day = |day: i64| {
        let (year, month, day) = calendar(day);
        if french { format!("{day:02}/{month:02}/{year:04}") } else { format!("{month:02}/{day:02}/{year:04}") }
    };
    let whole = (value / 86_400_000.0).floor();
    match kind {
        "date" => day(whole as i64),
        "time" => clock(value),
        "datetime-local" => format!("{} {}", day(whole as i64), clock(value - whole * 86_400_000.0)),
        "month" => format!("{} {:04}", words.months[(value as i64).rem_euclid(12) as usize], 1970 + (value as i64).div_euclid(12)),
        "week" => {
            // (The year of a week is its Thursday's.)
            let monday = whole as i64;
            let year = calendar(monday + 3).0;
            format!("{} {:02}, {year:04}", words.week, (monday - first_week(year)) / 7 + 1)
        }
        _ => {
            let text = short(value);
            if french { text.replace('.', ",") } else { text }
        }
    }
}

/// A number as a script writes it, without the digits its steps leave of rounding.
fn short(value: f64) -> String {
    let value = format!("{value:.15e}").parse::<f64>().unwrap_or(value);
    let near = format!("{value:.10e}").parse::<f64>().unwrap_or(value);
    let value = if (near - value).abs() <= value.abs() * 1e-14 { near } else { value };
    if value != 0.0 && !(1e-6..1e20).contains(&value.abs()) {
        let text = format!("{value:e}");
        return if text.contains("e-") { text } else { text.replace('e', "e+") };
    }
    format!("{value}")
}

/// What its user is told is wrong with a field, `flags` what `refused` says of it; nothing for one that is right or not judged.
pub fn message(field: &Field, flags: u16, language: &str) -> String {
    let french = language.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("fr"));
    let words = if french { &FRENCH } else { &ENGLISH };
    if flags & BARRED != 0 {
        return String::new();
    }
    if flags & BAD_INPUT != 0 {
        return (if field.kind == "number" { words.number } else { words.incomplete }).to_string();
    }
    if flags & VALUE_MISSING != 0 {
        return match (field.tag, field.kind) {
            ("select", _) => words.item,
            ("input", "checkbox") => words.check,
            ("input", "radio") => words.one_of,
            ("input", "file") if field.multiple => words.files,
            ("input", "file") => words.file,
            _ => words.fill,
        }
        .to_string();
    }
    if flags & TYPE_MISMATCH != 0 {
        if field.kind == "url" {
            return words.url.to_string();
        }
        let several = field.multiple;
        for one in field.value.split(',').filter(|_| several).chain((!several).then_some(field.value)) {
            let one = trimmed(one);
            if several && one.is_empty() {
                return words.no_address.to_string();
            }
            return match wrong_address(one) {
                None => continue,
                Some(Wrong::NoAt) => told(words.no_at, &[one]),
                Some(Wrong::NothingBefore) => told(words.nothing_before, &[one]),
                Some(Wrong::NothingAfter) => told(words.nothing_after, &[one]),
                Some(Wrong::Before(c)) => told(words.symbol_before, &[&c.to_string()]),
                Some(Wrong::After(c)) => told(words.symbol_after, &[&c.to_string()]),
                Some(Wrong::Dots(domain)) => told(words.dots, &[domain]),
                Some(Wrong::Other) if several => words.addresses.to_string(),
                Some(Wrong::Other) => words.address.to_string(),
            };
        }
    }
    if flags & PATTERN_MISMATCH != 0 {
        return words.format.to_string();
    }
    if flags & (TOO_LONG | TOO_SHORT) != 0 {
        let (text, limit) = if flags & TOO_LONG != 0 { (words.shorter, field.max_length) } else { (words.longer, field.min_length) };
        return told(text, &[&limit.unwrap_or(0).to_string(), &field.value.encode_utf16().count().to_string()]);
    }
    let Some(range) = Range::of(field) else { return String::new() };
    let shown = |value: f64| shown(range.kind, value, french);
    let number = range.kind == "number";
    // (A time that goes round midnight is told of the end it is past, though it is right: Edge's.)
    let (under, over) = (range.min.filter(|min| range.value < *min), range.max.filter(|max| range.value > *max));
    match (under, over) {
        (Some(min), Some(max)) => told(if number { words.ends } else { words.between }, &[&shown(min), &shown(max)]),
        (Some(min), None) => told(if number { words.at_least } else { words.not_before }, &[&shown(min)]),
        (None, Some(max)) => told(if number { words.at_most } else { words.not_after }, &[&shown(max)]),
        (None, None) => match range.steps() {
            None => String::new(),
            Some([down, up]) => match range.max.filter(|max| up > *max) {
                Some(_) => told(words.step, &[&shown(down)]),
                None => told(words.steps, &[&shown(down), &shown(up)]),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(kind: &'a str, value: &'a str) -> Field<'a> {
        Field { tag: "input", kind, value, ..Default::default() }
    }

    /// Days and weeks to numbers and back, at the ends of years and in leap ones.
    #[test]
    fn the_calendar_goes_both_ways() {
        assert_eq!((day_of(1970, 1, 1), day_of(2000, 2, 29), day_of(1969, 12, 31)), (0, 11_016, -1));
        for day in (-800_000..800_000).step_by(311) {
            let (year, month, of) = calendar(day);
            assert_eq!(day_of(year, month, of), day);
        }
        for (text, first) in [("2020-W01", "2019-12-30"), ("2021-W01", "2021-01-04"), ("2020-W53", "2020-12-28")] {
            assert_eq!(number_of("week", text), number_of("date", first), "{text}");
        }
        for wrong in ["2021-W53", "2020-W00", "2020-W54", "2020-W1"] {
            assert_eq!(number_of("week", wrong), None, "{wrong}");
        }
        for (kind, wrong) in [("date", "2020-13-01"), ("date", "2021-02-29"), ("date", "0000-01-01"), ("time", "24:00"), ("time", "10:00:60"), ("time", "10:00:00.1234"), ("month", "2020-00"), ("number", "1."), ("number", "+1"), ("number", "e3")] {
            assert_eq!(number_of(kind, wrong), None, "{wrong}");
        }
        assert_eq!((number_of("number", "-.5e1"), number_of("time", "10:00:01.5"), number_of("datetime-local", "1970-01-02T00:00")), (Some(-5.0), Some(36_001_500.0), Some(86_400_000.0)));
    }

    /// Only what its user wrote is too long or too short, in the units scripts count.
    #[test]
    fn a_length_is_of_what_is_typed() {
        let field = Field { min_length: Some(3), max_length: Some(4), ..input("text", "😀") };
        assert_eq!(refused(&field), 0);
        let typed = |value: &'static str| refused(&Field { typed: true, value, ..field });
        assert_eq!([typed("😀"), typed("abc"), typed("abcde"), typed("")], [TOO_SHORT, 0, TOO_LONG, 0]);
        assert_eq!(message(&Field { typed: true, ..field }, TOO_SHORT, "en"), "Please lengthen this text to 3 characters or more (you are currently using 2 characters).");
    }

    /// A step is counted from `min`, else from the first value; what is told are its two neighbours, or the one that is in range.
    #[test]
    fn steps_have_neighbours() {
        let field = Field { min: Some("1"), step: Some("3"), ..input("number", "5") };
        assert_eq!((refused(&field), message(&field, STEP_MISMATCH, "en").as_str()), (STEP_MISMATCH, "Please enter a valid value. The two nearest valid values are 4 and 7."));
        assert_eq!(message(&Field { max: Some("6"), ..field }, STEP_MISMATCH, "en"), "Please enter a valid value. The nearest valid value is 4.");
        assert_eq!(refused(&Field { min: None, first: Some("2"), ..field }), 0);
        assert_eq!(refused(&Field { min: Some("0.1"), step: Some("0.1"), ..input("number", "0.7") }), 0);
        assert_eq!(shown("number", 0.1 + 0.2, true), "0,3");
        assert_eq!(shown("datetime-local", number_of("datetime-local", "2020-01-02T00:05").unwrap(), false), "01/02/2020 12:05 AM");
    }

    #[test]
    fn a_web_address_has_a_place() {
        let is = |text: &str| is_url(text);
        assert!(["http://a", "a:b", "https://é.fr:80/x", "http://u:p@h/", "http://[::1]:8080", "http:a", "http://a b", "file:///a"].into_iter().all(is));
        assert!(!["http:", "http://", "a", "//a", "1a:b", "https://a:99999", "http://[::1", "http://a:b"].into_iter().any(is));
    }
}
