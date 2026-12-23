//! Date and time inputs' text (the C# host's `HtmlCssCompiler.DateInputParts`): their value in the platform's short date
//! and short time patterns and the interface's language, as Edge 158 shows them, else their fields' placeholders.

use crate::casing::InvariantCase;

/// The platform's interface language (two letters) and its short date and short time patterns, as .NET's current cultures
/// read them on Windows (the user's settings: `HKCU\Control Panel\International` sShortDate and sShortTime, through
/// `GetLocaleInfoEx`), and Chromium's en-US ones elsewhere.
pub fn platform_formats() -> &'static (String, String, String) {
    static FORMATS: std::sync::OnceLock<(String, String, String)> = std::sync::OnceLock::new();
    FORMATS.get_or_init(|| {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetLocaleInfoEx(locale: *const u16, kind: u32, data: *mut u16, length: i32) -> i32;
                fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, buffer: *mut u16, length: *mut u32) -> i32;
            }
            const LOCALE_SSHORTDATE: u32 = 0x1F;
            const LOCALE_SSHORTTIME: u32 = 0x79;
            const MUI_LANGUAGE_NAME: u32 = 0x8;
            let info = |kind: u32| -> Option<String> {
                let mut data = [0u16; 128];
                // SAFETY: the user's default locale (null), a buffer and its length in characters.
                let n = unsafe { GetLocaleInfoEx(std::ptr::null(), kind, data.as_mut_ptr(), data.len() as i32) };
                (n > 1).then(|| String::from_utf16_lossy(&data[..n as usize - 1]))
            };
            let language = {
                let (mut count, mut length) = (0u32, 256u32);
                let mut buffer = [0u16; 256];
                // SAFETY: a buffer of `length` characters for the NUL-separated names.
                let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut length) };
                let first: String = if ok != 0 && count > 0 {
                    String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(0)])
                } else {
                    String::new()
                };
                first.split('-').next().unwrap_or("").to_ascii_lowercase()
            };
            (
                if language.is_empty() { "en".into() } else { language },
                info(LOCALE_SSHORTDATE).unwrap_or_else(|| "MM/dd/yyyy".into()),
                info(LOCALE_SSHORTTIME).unwrap_or_else(|| "HH:mm".into()),
            )
        }
        #[cfg(not(windows))]
        ("en".into(), "MM/dd/yyyy".into(), "hh:mm tt".into())
    })
}

/// A date or time input's type (date, time, datetime-local, month, week); None for anything else.
pub fn date_input_type(tag: &str, ty: Option<&str>) -> Option<String> {
    if tag != "input" {
        return None;
    }
    let ty = ty.unwrap_or("").trim().lower_invariant();
    matches!(ty.as_str(), "date" | "time" | "datetime-local" | "month" | "week").then_some(ty)
}

/// The picker indicators' pictures as Edge 158 draws them: Fluent UI System Icons' Calendar LTR 20 and Clock 20 Regular
/// (MIT, Microsoft), their 16 middle units in the square they are drawn in (Edge scales them as 16-unit icons), black,
/// with Direct3D's 4x multisampling (data-lily-msaa: Edge rasterizes them on the GPU with MSAA). As the C# host's.
pub const CALENDAR_ICON: &str = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjIgMiAxNiAxNiIgZGF0YS1saWx5LW1zYWE9IjQiPjxwYXRoIGQ9Ik03IDExQzcuNTUyMjggMTEgOCAxMC41NTIzIDggMTBDOCA5LjQ0NzcxIDcuNTUyMjggOSA3IDlDNi40NDc3MiA5IDYgOS40NDc3MSA2IDEwQzYgMTAuNTUyMyA2LjQ0NzcyIDExIDcgMTFaTTggMTNDOCAxMy41NTIzIDcuNTUyMjggMTQgNyAxNEM2LjQ0NzcyIDE0IDYgMTMuNTUyMyA2IDEzQzYgMTIuNDQ3NyA2LjQ0NzcyIDEyIDcgMTJDNy41NTIyOCAxMiA4IDEyLjQ0NzcgOCAxM1pNMTAgMTFDMTAuNTUyMyAxMSAxMSAxMC41NTIzIDExIDEwQzExIDkuNDQ3NzEgMTAuNTUyMyA5IDEwIDlDOS40NDc3MSA5IDkgOS40NDc3MSA5IDEwQzkgMTAuNTUyMyA5LjQ0NzcxIDExIDEwIDExWk0xMSAxM0MxMSAxMy41NTIzIDEwLjU1MjMgMTQgMTAgMTRDOS40NDc3MSAxNCA5IDEzLjU1MjMgOSAxM0M5IDEyLjQ0NzcgOS40NDc3MSAxMiAxMCAxMkMxMC41NTIzIDEyIDExIDEyLjQ0NzcgMTEgMTNaTTEzIDExQzEzLjU1MjMgMTEgMTQgMTAuNTUyMyAxNCAxMEMxNCA5LjQ0NzcxIDEzLjU1MjMgOSAxMyA5QzEyLjQ0NzcgOSAxMiA5LjQ0NzcxIDEyIDEwQzEyIDEwLjU1MjMgMTIuNDQ3NyAxMSAxMyAxMVpNMTcgNS41QzE3IDQuMTE5MjkgMTUuODgwNyAzIDE0LjUgM0g1LjVDNC4xMTkyOSAzIDMgNC4xMTkyOSAzIDUuNVYxNC41QzMgMTUuODgwNyA0LjExOTI5IDE3IDUuNSAxN0gxNC41QzE1Ljg4MDcgMTcgMTcgMTUuODgwNyAxNyAxNC41VjUuNVpNNCA3SDE2VjE0LjVDMTYgMTUuMzI4NCAxNS4zMjg0IDE2IDE0LjUgMTZINS41QzQuNjcxNTcgMTYgNCAxNS4zMjg0IDQgMTQuNVY3Wk01LjUgNEgxNC41QzE1LjMyODQgNCAxNiA0LjY3MTU3IDE2IDUuNVY2SDRWNS41QzQgNC42NzE1NyA0LjY3MTU3IDQgNS41IDRaIi8+PC9zdmc+";
pub const CLOCK_ICON: &str = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjIgMiAxNiAxNiIgZGF0YS1saWx5LW1zYWE9IjQiPjxwYXRoIGQ9Ik0xMCAyQzE0LjQxODMgMiAxOCA1LjU4MTcyIDE4IDEwQzE4IDE0LjQxODMgMTQuNDE4MyAxOCAxMCAxOEM1LjU4MTcyIDE4IDIgMTQuNDE4MyAyIDEwQzIgNS41ODE3MiA1LjU4MTcyIDIgMTAgMlpNMTAgM0M2LjEzNDAxIDMgMyA2LjEzNDAxIDMgMTBDMyAxMy44NjYgNi4xMzQwMSAxNyAxMCAxN0MxMy44NjYgMTcgMTcgMTMuODY2IDE3IDEwQzE3IDYuMTM0MDEgMTMuODY2IDMgMTAgM1pNOS41IDVDOS43NDU0NiA1IDkuOTQ5NjEgNS4xNzY4OCA5Ljk5MTk0IDUuNDEwMTJMMTAgNS41VjEwSDEyLjVDMTIuNzc2MSAxMCAxMyAxMC4yMjM5IDEzIDEwLjVDMTMgMTAuNzQ1NSAxMi44MjMxIDEwLjk0OTYgMTIuNTg5OSAxMC45OTE5TDEyLjUgMTFIOS41QzkuMjU0NTQgMTEgOS4wNTAzOSAxMC44MjMxIDkuMDA4MDYgMTAuNTg5OUw5IDEwLjVWNS41QzkgNS4yMjM4NiA5LjIyMzg2IDUgOS41IDVaIi8+PC9zdmc+";

/// The words a date or time input shows in the interface's language, as Chromium's strings say them: its date fields'
/// placeholders (day, month, year), the word before a week's number, the months' names.
struct DateWords {
    day: &'static str,
    month: &'static str,
    year: &'static str,
    week: &'static str,
    months: [&'static str; 12],
}

fn date_words(language: &str) -> DateWords {
    match language {
        "fr" => DateWords {
            day: "jj",
            month: "mm",
            year: "aaaa",
            week: "Semaine",
            months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        },
        "de" => DateWords {
            day: "TT",
            month: "MM",
            year: "JJJJ",
            week: "Woche",
            months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        },
        "es" => DateWords {
            day: "dd",
            month: "mm",
            year: "aaaa",
            week: "Semana",
            months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        },
        _ => DateWords {
            day: "dd",
            month: "mm",
            year: "yyyy",
            week: "Week",
            months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        },
    }
}

/// A part of a date or time input: its text; its field (day, month, year, hour, minute, second, ampm, week; None for the
/// text between fields); the texts whose widest is the part's maximum width, as Chromium's
/// DateTimeFieldElement::MaximumWidth takes them (a number's placeholder, its maximum and its value; a symbol's every
/// symbol, its dashes and its value; the text between fields itself). The C# host's `HtmlCssCompiler.DatePart`.
#[derive(Clone, Debug, PartialEq)]
pub struct DatePart {
    pub text: String,
    pub field: Option<&'static str>,
    pub widths: Vec<String>,
    /// A field's editing: what it shows empty, its range and step, its value, a symbol's names.
    pub placeholder: String,
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
    pub step_base: i32,
    pub value: Option<i32>,
    pub symbols: Option<Vec<String>>,
}

/// .NET's string length (UTF-16 units).
fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// A number of ASCII digits only (.NET's `NumberStyles.None`), None when it is not one or does not fit.
fn digits(s: &str) -> Option<i32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i32>().ok()).flatten()
}

/// The days of a month of the proleptic Gregorian calendar (years past 9999 too).
pub fn days_in_month(y: i32, m: i32) -> i32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn parse_date(v: &str) -> Option<(i32, i32, i32)> {
    let p: Vec<&str> = v.split('-').collect();
    if p.len() != 3 || len16(p[0]) < 4 || len16(p[1]) != 2 || len16(p[2]) != 2 {
        return None;
    }
    let (y, m, d) = (digits(p[0])?, digits(p[1])?, digits(p[2])?);
    ((1..=12).contains(&m) && (1..=9999).contains(&y) && d >= 1 && d <= days_in_month(y, m)).then_some((y, m, d))
}

fn parse_time(v: &str) -> Option<(i32, i32, i32)> {
    let p: Vec<&str> = v.split(':').collect();
    if !(2..=3).contains(&p.len()) || len16(p[0]) != 2 || len16(p[1]) != 2 {
        return None;
    }
    let (h, m) = (digits(p[0])?, digits(p[1])?);
    if h > 23 || m > 59 {
        return None;
    }
    let mut s = 0;
    if p.len() == 3 {
        if len16(p[2]) < 2 {
            return None;
        }
        s = digits(p[2].get(..2)?)?;
        if s > 59 {
            return None;
        }
    }
    Some((h, m, s))
}

/// .NET's `double.TryParse` with `NumberStyles.Float` (white around, a sign, a point, an exponent), for a step.
fn parse_step(step: &str) -> Option<f64> {
    let t = step.trim_matches(|c: char| matches!(c, '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' '));
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return match body {
            "Infinity" | "∞" => Some(if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }),
            _ if t == "NaN" => Some(f64::NAN),
            _ => None,
        };
    }
    t.parse::<f64>().ok()
}

/// A .NET date or time pattern in runs: each letter run (d, M, y, H, h, m, s, t) and the literal text between them (quoted
/// text unquoted, an escaped character taken as it is; '\0' as its letter).
fn runs(pattern: &str) -> Vec<(char, String)> {
    const LETTERS: &str = "dMyHhmst";
    let chars: Vec<char> = pattern.chars().collect();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if LETTERS.contains(ch) {
            let mut j = i;
            while j < chars.len() && chars[j] == ch {
                j += 1;
            }
            runs.push((ch, chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        let text;
        (text, i) = literal_run(&chars, i, LETTERS);
        runs.push(('\0', text));
    }
    runs
}

/// The literal text of a pattern from `i` to its next letter (quoted text unquoted, an escaped character taken as it
/// is), and where it ends.
fn literal_run(chars: &[char], mut i: usize, letters: &str) -> (String, usize) {
    let mut text = String::new();
    while i < chars.len() && !letters.contains(chars[i]) {
        if chars[i] == '\'' {
            let end = chars[i + 1..].iter().position(|&c| c == '\'').map(|k| k + i + 1);
            text.extend(&chars[i + 1..end.unwrap_or(chars.len())]);
            i = end.map_or(chars.len(), |e| e + 1);
            continue;
        }
        if chars[i] == '\\' && i + 1 < chars.len() {
            i += 1;
        }
        text.push(chars[i]);
        i += 1;
    }
    (text, i)
}

/// A date or time input's text in parts: its value in the platform's short date and short time patterns, else the
/// fields' placeholders; a time's seconds when its step or its value has some; a month's name, a week's number; the
/// year field's maximum from `max` (the attribute), else Chromium's last year (275760).
#[allow(clippy::too_many_arguments)]
pub fn date_input_parts(ty: &str, value: &str, step: Option<&str>, language: &str, date_pattern: &str, time_pattern: &str, max: &str, min: &str) -> Vec<DatePart> {
    let words = date_words(language);
    let mut parts: Vec<DatePart> = Vec::new();
    fn text(parts: &mut Vec<DatePart>, t: &str) {
        match parts.last_mut() {
            Some(last) if last.field.is_none() => {
                last.text.push_str(t);
                last.widths = vec![last.text.clone()];
            }
            _ => parts.push(DatePart { text: t.into(), field: None, widths: vec![t.into()], placeholder: String::new(), minimum: 0, maximum: 0, step: 1, step_base: 0, value: None, symbols: None }),
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn field(parts: &mut Vec<DatePart>, kind: &'static str, t: &str, widths: &[&str], minimum: i32, maximum: i32, value: Option<i32>, symbols: Option<&[&str]>, step: i32) {
        let mut all: Vec<String> = widths.iter().map(|w| w.to_string()).collect();
        all.push(t.into());
        parts.push(DatePart {
            text: t.into(),
            field: Some(kind),
            widths: all,
            placeholder: widths[0].to_string(),
            minimum,
            maximum,
            step,
            step_base: 0,
            value,
            symbols: symbols.map(|s| s.iter().map(|x| x.to_string()).collect()),
        });
    }
    let two = |v: i32| format!("{v:02}");
    let four = |v: i32| format!("{v:04}");
    let min_year = year_of(ty, min).unwrap_or(1).max(1);
    // A time field's step in its unit, as Chromium's DateTimeEditBuilder::CreateStep: the input's step (60 s by default)
    // when it is a whole number of the unit that divides the field's size (minutes for step="900").
    let step_seconds = step.and_then(parse_step).filter(|&s| s > 0.0).unwrap_or(60.0);
    let field_step = |unit: f64, size: f64| time_field_step(step_seconds, unit, size);
    let max_year = year_of(ty, max).unwrap_or(275760);
    let year_max = four(max_year);
    let date_fields = |parts: &mut Vec<DatePart>, d: Option<(i32, i32, i32)>| {
        for (letter, run) in runs(date_pattern) {
            match letter {
                'd' => field(parts, "day", &d.map_or(words.day.to_string(), |x| two(x.2)), &[words.day, "31"], 1, 31, d.map(|x| x.2), None, 1),
                'M' => field(parts, "month", &d.map_or(words.month.to_string(), |x| two(x.1)), &[words.month, "12"], 1, 12, d.map(|x| x.1), None, 1),
                'y' => field(parts, "year", &d.map_or(words.year.to_string(), |x| four(x.0)), &[words.year, &year_max], min_year, max_year, d.map(|x| x.0), None, 1),
                '\0' => text(parts, &run),
                _ => {}
            }
        }
    };
    let time_fields = |parts: &mut Vec<DatePart>, t: Option<(i32, i32, i32)>, seconds: bool| {
        let mut separator = ":".to_string();
        for (letter, run) in runs(time_pattern) {
            match letter {
                'H' => field(parts, "hour", &t.map_or("--".into(), |x| two(x.0)), &["--", "23"], 0, 23, t.map(|x| x.0), None, field_step(3600.0, 86400.0)),
                'h' => field(parts, "hour", &t.map_or("--".into(), |x| two((x.0 + 11) % 12 + 1)), &["--", "12"], 1, 12, t.map(|x| (x.0 + 11) % 12 + 1), None, field_step(3600.0, 43200.0)),
                'm' => {
                    field(parts, "minute", &t.map_or("--".into(), |x| two(x.1)), &["--", "59"], 0, 59, t.map(|x| x.1), None, field_step(60.0, 3600.0));
                    if seconds {
                        text(parts, &separator);
                        field(parts, "second", &t.map_or("--".into(), |x| two(x.2)), &["--", "59"], 0, 59, t.map(|x| x.2), None, field_step(1.0, 60.0));
                    }
                }
                't' => field(parts, "ampm", t.map_or("--", |x| if x.0 < 12 { "AM" } else { "PM" }), &["--", "AM", "PM"], 0, 1, t.map(|x| if x.0 < 12 { 0 } else { 1 }), Some(&["AM", "PM"]), 1),
                '\0' => {
                    // The separator between the hour and the minutes is the seconds' too.
                    if let Some(between) = separator_after(parts, &run) {
                        separator = between;
                    }
                    text(parts, &run);
                }
                _ => {}
            }
        }
    };
    let seconds = |t: Option<(i32, i32, i32)>| t.is_some_and(|x| x.2 > 0) || step.and_then(parse_step).is_some_and(|s| s > 0.0 && s % 60.0 != 0.0);
    match ty {
        "date" => date_fields(&mut parts, parse_date(value)),
        "time" => {
            let t = parse_time(value);
            time_fields(&mut parts, t, seconds(t));
        }
        "datetime-local" => {
            let (d, t) = parse_date_time(value);
            date_fields(&mut parts, d);
            // (As the platform sets a date beside a time: with a comma in English on macOS, Chromium 152, WPT css-transforms
            // `transform-input-013`; with a space alone in Edge 158 on Windows, in French.)
            text(&mut parts, if language == "en" && !cfg!(windows) { ", " } else { " " });
            time_fields(&mut parts, t, seconds(t));
        }
        "month" => {
            let ym = parse_month(value);
            // A symbol: as wide as its widest name or its dashes (as many as the longest name has letters).
            let dashes = "-".repeat(words.months.iter().map(|n| len16(n)).max().unwrap_or(0));
            let mut widths: Vec<&str> = vec![&dashes];
            widths.extend(words.months.iter().copied());
            let shown = ym.map_or_else(|| dashes.clone(), |(_, m)| words.months[m as usize - 1].to_string());
            field(&mut parts, "month", &shown, &widths, 0, 11, ym.map(|(_, m)| m - 1), Some(&words.months), 1);
            text(&mut parts, " ");
            field(&mut parts, "year", &ym.map_or("----".into(), |(y, _)| four(y)), &["----", &year_max], min_year, max_year, ym.map(|(y, _)| y), None, 1);
        }
        _ => {
            // A week: 2026-W49.
            let yw = parse_week(value);
            text(&mut parts, &format!("{} ", words.week));
            field(&mut parts, "week", &yw.map_or("--".into(), |(_, w)| two(w)), &["--", "53"], 1, 53, yw.map(|(_, w)| w), None, 1);
            text(&mut parts, ", ");
            field(&mut parts, "year", &yw.map_or("----".into(), |(y, _)| four(y)), &["----", &year_max], min_year, max_year, yw.map(|(y, _)| y), None, 1);
        }
    }
    parts
}

/// The year of a `min` or `max` attribute's value for an input of type `ty`; None when it is not one.
fn year_of(ty: &str, v: &str) -> Option<i32> {
    match ty {
        "date" => parse_date(v).map(|d| d.0),
        "datetime-local" => v.find('T').filter(|&at| at > 0).and_then(|at| parse_date(&v[..at])).map(|d| d.0),
        "month" => parse_month(v).map(|m| m.0),
        "week" => parse_week(v).map(|w| w.0),
        _ => None,
    }
}

/// A time field's step in its `unit` (seconds) for a field of `size` seconds, as Chromium's
/// DateTimeEditBuilder::CreateStep: the input's step when it is a whole number of the unit that divides the field's
/// size, else 1.
fn time_field_step(step_seconds: f64, unit: f64, size: f64) -> i32 {
    let (mut ms, unit_ms, size_ms) = ((step_seconds * 1000.0).round() as i64, (unit * 1000.0) as i64, (size * 1000.0) as i64);
    if ms % size_ms == 0 {
        ms = size_ms;
    }
    if size_ms % ms == 0 && ms % unit_ms == 0 { (ms / unit_ms) as i32 } else { 1 }
}

/// A time pattern's literal `run` after a field: the separator the seconds take too (its text trimmed), if it has one.
fn separator_after(parts: &[DatePart], run: &str) -> Option<String> {
    let between = run.trim();
    (!between.is_empty() && parts.last().is_some_and(|p| p.field.is_some())).then(|| between.to_string())
}

/// A datetime-local value's date and time, both None unless both are valid.
#[allow(clippy::type_complexity)]
fn parse_date_time(value: &str) -> (Option<(i32, i32, i32)>, Option<(i32, i32, i32)>) {
    let at = value.find('T').filter(|&at| at > 0);
    let d = at.and_then(|at| parse_date(&value[..at]));
    let t = at.and_then(|at| parse_time(&value[at + 1..]));
    if d.is_none() || t.is_none() {
        return (None, None);
    }
    (d, t)
}

fn parse_month(v: &str) -> Option<(i32, i32)> {
    let p: Vec<&str> = v.split('-').collect();
    (p.len() == 2 && len16(p[0]) >= 4 && len16(p[1]) == 2)
        .then(|| Some((digits(p[0])?, digits(p[1])?)))
        .flatten()
        .filter(|&(_, m)| (1..=12).contains(&m))
}

fn parse_week(v: &str) -> Option<(i32, i32)> {
    v.find("-W")
        .filter(|&at| at >= 4 && v.len() == at + 4)
        .and_then(|at| Some((digits(&v[..at])?, digits(&v[at + 2..])?)))
        .filter(|&(_, w)| (1..=53).contains(&w))
}

/// A date or time input's fields as Chromium edits them (DateTimeEditElement and its fields), measured on Edge 158: a
/// field takes digits (a number's type-ahead: it moves on to the next field once it has as many digits as its maximum or
/// a further digit would pass it) or a symbol's letters and number (a month's name, AM or PM); the arrows step it up and
/// down, wrapping, an empty one starting at its minimum or maximum (a year at this year); Backspace and Delete empty it.
/// The element's value is the fields' when every one has a value and they make a valid date or time, else "". The C#
/// host's `LilyDateInput` (bundle prop DATE_INPUT 44).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DateInput {
    /// date, time, datetime-local, month or week.
    pub ty: String,
    pub read_only: bool,
    /// The element's value as its fields make it ("" until they make a valid one).
    pub value: String,
    pub fields: Vec<DateField>,
}

/// A field of a date or time input: a number (day, month, year, hour, minute, second, week) or a symbol (a month's name,
/// AM or PM).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DateField {
    /// day, month, year, hour, minute, second, ampm or week.
    pub kind: &'static str,
    pub minimum: i32,
    pub maximum: i32,
    /// Its step (a time's minutes in fifteens for step="900") and the value it steps from.
    pub step: i32,
    pub step_base: i32,
    /// What it shows empty (jj, mm, aaaa, --).
    pub placeholder: String,
    /// A symbol's names (a month's, AM and PM); None for a number.
    pub symbols: Option<Vec<String>>,
    /// Its number (a symbol's index), None when it is empty.
    pub value: Option<i32>,
    /// Its box (its text the leaf in it), when known.
    pub node: Option<usize>,
}

/// A field kind's code in bundles.
pub fn date_kind_code(kind: &str) -> u8 {
    match kind {
        "day" => 1,
        "month" => 2,
        "year" => 3,
        "hour" => 4,
        "minute" => 5,
        "second" => 6,
        "ampm" => 7,
        _ => 8,
    }
}

/// A field kind from its code in bundles.
pub fn date_kind_of(code: u8) -> &'static str {
    match code {
        1 => "day",
        2 => "month",
        3 => "year",
        4 => "hour",
        5 => "minute",
        6 => "second",
        7 => "ampm",
        _ => "week",
    }
}

/// A type's code in bundles.
pub fn date_type_code(ty: &str) -> u8 {
    match ty {
        "date" => 1,
        "time" => 2,
        "datetime-local" => 3,
        "month" => 4,
        _ => 5,
    }
}

/// A type from its code in bundles.
pub fn date_type_of(code: u8) -> &'static str {
    match code {
        1 => "date",
        2 => "time",
        3 => "datetime-local",
        4 => "month",
        _ => "week",
    }
}

impl DateField {
    /// The digits a number has at most (its maximum's, two at least; a year's four at least).
    pub fn maximum_digits(&self) -> usize {
        (if self.kind == "year" { 4 } else { 2 }).max(self.maximum.to_string().len())
    }

    /// What it shows: its number in its digits (a year in four at least), its symbol, else its placeholder.
    pub fn text(&self) -> String {
        match (self.value, &self.symbols) {
            (None, _) => self.placeholder.clone(),
            (Some(v), Some(symbols)) => symbols[(v.max(0) as usize).min(symbols.len().saturating_sub(1))].clone(),
            (Some(v), None) if self.kind == "year" => format!("{v:04}"),
            (Some(v), None) => format!("{v:02}"),
        }
    }
}

/// What is being typed into a field (Chromium's type-ahead): the characters, when the last one was typed, the field,
/// the letter typed again to cycle.
#[derive(Clone, Debug, Default)]
pub struct DateTyping {
    buffer: String,
    at: f64,
    field: Option<usize>,
    repeating: Option<char>,
}

impl DateTyping {
    /// Forgets what was typed (the focus moved).
    pub fn forget(&mut self) {
        self.buffer.clear();
    }
}

/// How long a symbol waits for the next key of what is typed into it (Chromium's TypeAhead: one second).
pub const TYPE_AHEAD_SECONDS: f64 = 1.0;

/// `c` typed into a symbol field: Chromium's TypeAhead (prefix, cycling on a first letter typed again, then the number
/// typed: 3 is March), from the chosen one on (from the one after it for a single letter).
fn type_ahead(field: &mut DateField, typing: &mut DateTyping, c: char) {
    let Some(symbols) = &field.symbols else { return };
    typing.buffer.push(c);
    let count = typing.buffer.chars().count();
    let mut offset = 1;
    let prefix: String = if count > 1 && typing.repeating == Some(c) {
        c.to_string()
    } else {
        if count > 1 {
            typing.repeating = None;
            offset = 0;
        } else {
            typing.repeating = Some(c);
        }
        typing.buffer.clone()
    };
    let prefix = prefix.to_lowercase();
    let n = symbols.len();
    let selected = field.value.unwrap_or(-1);
    let mut at = ((if selected < 0 { 0 } else { selected as usize }) + offset) % n.max(1);
    for _ in 0..n {
        if symbols[at].trim_start().to_lowercase().starts_with(&prefix) {
            field.value = Some(at as i32);
            return;
        }
        at = (at + 1) % n;
    }
    if typing.buffer.bytes().all(|b| b.is_ascii_digit())
        && let Ok(number) = typing.buffer.parse::<usize>()
        && number >= 1
        && number <= n
    {
        field.value = Some(number as i32 - 1);
    }
}

/// A field's number in a value: ASCII digits only.
fn whole_number(s: &str) -> Option<i32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

fn round_up(value: i32, step: i32, base: i32) -> i32 {
    let offset = ((value - base) % step + step) % step;
    if offset == 0 { value } else { value + step - offset }
}

fn round_down(value: i32, step: i32, base: i32) -> i32 {
    value - ((value - base) % step + step) % step
}

impl DateInput {
    /// The fields set from an element's value (as a picker sets it: yyyy-mm-dd, yyyy-mm, yyyy-Www, hh:mm, their
    /// datetime-local), all of them empty for "" (the C# `LilyDateInput.SetFromValue`); what was typed is forgotten by
    /// the caller (`DateTyping::forget`).
    pub fn set_from_value(&mut self, value: &str) {
        for f in &mut self.fields {
            f.value = None;
        }
        if value.is_empty() {
            return;
        }
        let local = self.ty == "datetime-local";
        let at = value.find('T').filter(|&at| at > 0 && local);
        let date = at.map_or(value, |at| &value[..at]);
        let time = at.map_or(value, |at| &value[at + 1..]);
        self.set_date_from(date);
        self.set_time_from(time);
    }

    /// Every field of `kind` set to `v`.
    fn set_fields(&mut self, kind: &str, v: Option<i32>) {
        for f in self.fields.iter_mut().filter(|f| f.kind == kind) {
            f.value = v;
        }
    }

    /// The date fields from a value's date (yyyy-mm-dd, yyyy-mm or yyyy-Www, as the input's type has it).
    fn set_date_from(&mut self, date: &str) {
        let parts: Vec<&str> = date.split('-').collect();
        if matches!(self.ty.as_str(), "date" | "datetime-local") && parts.len() == 3 {
            self.set_fields("year", whole_number(parts[0]));
            self.set_fields("month", whole_number(parts[1]));
            self.set_fields("day", whole_number(parts[2]));
        } else if self.ty == "month" && parts.len() == 2 {
            self.set_fields("year", whole_number(parts[0]));
            self.set_fields("month", whole_number(parts[1]).map(|m| m - 1));
        } else if self.ty == "week"
            && let Some(w) = date.find("-W").filter(|&w| w >= 4)
        {
            self.set_fields("year", whole_number(&date[..w]));
            self.set_fields("week", whole_number(&date[w + 2..]));
        }
    }

    /// The time fields from a value's time (hh:mm, hh:mm:ss), the hour on a twelve-hour clock with AM or PM when the
    /// hour field is one.
    fn set_time_from(&mut self, time: &str) {
        let clock: Vec<&str> = time.split(':').collect();
        if matches!(self.ty.as_str(), "time" | "datetime-local")
            && clock.len() >= 2
            && let Some(h) = whole_number(clock[0])
        {
            let twelve = self.fields.iter().find(|f| f.kind == "hour").is_some_and(|f| f.maximum == 12);
            if twelve {
                self.set_fields("hour", Some(if h % 12 == 0 { 12 } else { h % 12 }));
                self.set_fields("ampm", Some(if h < 12 { 0 } else { 1 }));
            } else {
                self.set_fields("hour", Some(h));
            }
            self.set_fields("minute", whole_number(clock[1]));
            self.set_fields("second", if clock.len() > 2 { clock[2].get(..2).map_or(Some(0), whole_number) } else { Some(0) });
        }
    }

    /// `c` typed into field `index` at `now` seconds: Some(whether the focus moves on to the next field) when the field
    /// takes it, None when it does not.
    pub fn type_into(&mut self, typing: &mut DateTyping, index: usize, c: char, now: f64) -> Option<bool> {
        if self.read_only {
            return None;
        }
        let field = &mut self.fields[index];
        if typing.field != Some(index) || field.symbols.is_some() && now - typing.at > TYPE_AHEAD_SECONDS {
            typing.buffer.clear();
        }
        typing.field = Some(index);
        typing.at = now;
        if field.symbols.is_some() {
            type_ahead(field, typing, c);
            return Some(false);
        }
        if !c.is_ascii_digit() {
            return None;
        }
        let digits = field.maximum_digits();
        if typing.buffer.len() >= digits {
            let keep = typing.buffer[typing.buffer.len() - (digits - 1)..].to_string();
            typing.buffer = keep;
        }
        typing.buffer.push(c);
        let mut value: i32 = typing.buffer.parse().unwrap_or(0);
        if value > field.maximum {
            typing.buffer = c.to_string();
            value = c as i32 - '0' as i32;
        }
        field.value = Some(value);
        Some(typing.buffer.len() >= digits || value as i64 * 10 > field.maximum as i64)
    }

    /// Field `index` stepped up (+1) or down (-1), wrapping; an empty one starts at its minimum or maximum (a year at
    /// `current_year`).
    pub fn step(&mut self, typing: &mut DateTyping, index: usize, direction: i32, current_year: i32) {
        if self.read_only {
            return;
        }
        typing.buffer.clear();
        let field = &mut self.fields[index];
        let step = field.step.max(1);
        let mut value = match field.value {
            None if field.kind == "year" => current_year,
            None if direction > 0 => field.minimum,
            None => field.maximum,
            Some(v) => v + direction * step,
        };
        // On the step's grid (its base), else back to the other end.
        value = if direction > 0 { round_up(value, step, field.step_base) } else { round_down(value, step, field.step_base) };
        if value < field.minimum || value > field.maximum {
            value = if direction > 0 { round_up(field.minimum, step, field.step_base) } else { round_down(field.maximum, step, field.step_base) };
        }
        field.value = Some(value);
    }

    /// Field `index` emptied (Backspace, Delete).
    pub fn clear(&mut self, typing: &mut DateTyping, index: usize) {
        if self.read_only {
            return;
        }
        typing.buffer.clear();
        self.fields[index].value = None;
    }

    /// The element's value its fields make: "" unless every one has a value and they make a valid date or time.
    pub fn value_of_fields(&self) -> String {
        if self.fields.iter().any(|f| f.value.is_none()) {
            return String::new();
        }
        let of = |kind: &str| self.value_of(kind);
        let year = |y: i32| format!("{y:04}");
        match self.ty.as_str() {
            "date" => self.date_of_fields().unwrap_or_default(),
            "time" => self.time_of_fields().unwrap_or_default(),
            "datetime-local" => match (self.date_of_fields(), self.time_of_fields()) {
                (Some(d), Some(t)) => format!("{d}T{t}"),
                _ => String::new(),
            },
            "month" => {
                let (y, m) = (of("year").unwrap_or(0), of("month").unwrap_or(-1) + 1);
                if (1..=275760).contains(&y) && (1..=12).contains(&m) { format!("{}-{m:02}", year(y)) } else { String::new() }
            }
            _ => {
                let (y, w) = (of("year").unwrap_or(0), of("week").unwrap_or(0));
                if (1..=275760).contains(&y) && w >= 1 && w <= weeks_in_year(y) { format!("{}-W{w:02}", year(y)) } else { String::new() }
            }
        }
    }
}

impl DateInput {
    /// The value of the field of `kind`, if there is one.
    fn value_of(&self, kind: &str) -> Option<i32> {
        self.fields.iter().find(|f| f.kind == kind).and_then(|f| f.value)
    }

    /// The date (yyyy-mm-dd) the year, month and day fields make; None when it is not a valid one.
    fn date_of_fields(&self) -> Option<String> {
        let month_field = self.fields.iter().find(|f| f.kind == "month")?;
        let (y, d) = (self.value_of("year")?, self.value_of("day")?);
        let m = month_field.value? + if month_field.symbols.is_none() { 0 } else { 1 };
        ((1..=275760).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)).then(|| format!("{y:04}-{m:02}-{d:02}"))
    }

    /// The time (hh:mm, hh:mm:ss) the hour, minute, second and AM/PM fields make; None when it is not a valid one.
    fn time_of_fields(&self) -> Option<String> {
        let (mut h, mi) = (self.value_of("hour")?, self.value_of("minute")?);
        if let Some(pm) = self.value_of("ampm") {
            if !(1..=12).contains(&h) {
                return None;
            }
            h = h % 12 + if pm == 1 { 12 } else { 0 };
        }
        if !(0..=23).contains(&h) || !(0..=59).contains(&mi) {
            return None;
        }
        let mut t = format!("{h:02}:{mi:02}");
        if let Some(s) = self.value_of("second") {
            if !(0..=59).contains(&s) {
                return None;
            }
            t.push_str(&format!(":{s:02}"));
        }
        Some(t)
    }
}

/// The day of the week of a date, 0 for Sunday (Howard Hinnant's days_from_civil; 1970-01-01 was a Thursday).
pub fn day_of_week(year: i32, month: i32, day: i32) -> i32 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era as i64 * 146097 + doe as i64 - 719468;
    (((days + 4) % 7 + 7) % 7) as i32
}

/// An ISO year's weeks: 53 when it begins on a Thursday, or on a Wednesday in a leap year; else 52.
pub fn weeks_in_year(year: i32) -> i32 {
    let first = day_of_week(year, 1, 1);
    let leap = days_in_month(year, 2) == 29;
    if first == 4 || leap && first == 3 { 53 } else { 52 }
}
