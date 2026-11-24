//! Date and time inputs' text (the C# host's `HtmlCssCompiler.DateInputParts`): their value in the platform's short date
//! and short time patterns and the interface's language, as Edge 158 shows them, else their fields' placeholders.

use crate::casing::InvariantCase;

/// The platform's interface language (two letters) and its short date and short time patterns, as .NET's current cultures
/// read them on Windows (the user's settings: `HKCU\Control Panel\International` sShortDate and sShortTime, through
/// `GetLocaleInfoEx`), and its invariant culture's elsewhere ("MM/dd/yyyy", "HH:mm").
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
        ("en".into(), "MM/dd/yyyy".into(), "HH:mm".into())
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
}

/// .NET's string length (UTF-16 units).
fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// A number of ASCII digits only (.NET's `NumberStyles.None`), None when it is not one or does not fit.
fn digits(s: &str) -> Option<i32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i32>().ok()).flatten()
}

fn days_in_month(y: i32, m: i32) -> i32 {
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
        let mut text = String::new();
        while i < chars.len() && !LETTERS.contains(chars[i]) {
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
        runs.push(('\0', text));
    }
    runs
}

/// A date or time input's text in parts: its value in the platform's short date and short time patterns, else the
/// fields' placeholders; a time's seconds when its step or its value has some; a month's name, a week's number; the
/// year field's maximum from `max` (the attribute), else Chromium's last year (275760).
pub fn date_input_parts(ty: &str, value: &str, step: Option<&str>, language: &str, date_pattern: &str, time_pattern: &str, max: &str) -> Vec<DatePart> {
    let words = date_words(language);
    let mut parts: Vec<DatePart> = Vec::new();
    fn text(parts: &mut Vec<DatePart>, t: &str) {
        match parts.last_mut() {
            Some(last) if last.field.is_none() => {
                last.text.push_str(t);
                last.widths = vec![last.text.clone()];
            }
            _ => parts.push(DatePart { text: t.into(), field: None, widths: vec![t.into()] }),
        }
    }
    fn field(parts: &mut Vec<DatePart>, kind: &'static str, t: &str, widths: &[&str]) {
        let mut all: Vec<String> = widths.iter().map(|w| w.to_string()).collect();
        all.push(t.into());
        parts.push(DatePart { text: t.into(), field: Some(kind), widths: all });
    }
    let two = |v: i32| format!("{v:02}");
    let four = |v: i32| format!("{v:04}");
    let max_year = match ty {
        "date" => parse_date(max).map(|d| d.0),
        "datetime-local" => max.find('T').filter(|&at| at > 0).and_then(|at| parse_date(&max[..at])).map(|d| d.0),
        "month" => parse_month(max).map(|m| m.0),
        "week" => parse_week(max).map(|w| w.0),
        _ => None,
    }
    .unwrap_or(275760);
    let year_max = four(max_year);
    let date_fields = |parts: &mut Vec<DatePart>, d: Option<(i32, i32, i32)>| {
        for (letter, run) in runs(date_pattern) {
            match letter {
                'd' => field(parts, "day", &d.map_or(words.day.to_string(), |x| two(x.2)), &[words.day, "31"]),
                'M' => field(parts, "month", &d.map_or(words.month.to_string(), |x| two(x.1)), &[words.month, "12"]),
                'y' => field(parts, "year", &d.map_or(words.year.to_string(), |x| four(x.0)), &[words.year, &year_max]),
                '\0' => text(parts, &run),
                _ => {}
            }
        }
    };
    let time_fields = |parts: &mut Vec<DatePart>, t: Option<(i32, i32, i32)>, seconds: bool| {
        let mut separator = ":".to_string();
        for (letter, run) in runs(time_pattern) {
            match letter {
                'H' => field(parts, "hour", &t.map_or("--".into(), |x| two(x.0)), &["--", "23"]),
                'h' => field(parts, "hour", &t.map_or("--".into(), |x| two((x.0 + 11) % 12 + 1)), &["--", "12"]),
                'm' => {
                    field(parts, "minute", &t.map_or("--".into(), |x| two(x.1)), &["--", "59"]);
                    if seconds {
                        text(parts, &separator);
                        field(parts, "second", &t.map_or("--".into(), |x| two(x.2)), &["--", "59"]);
                    }
                }
                't' => field(parts, "ampm", t.map_or("--", |x| if x.0 < 12 { "AM" } else { "PM" }), &["--", "AM", "PM"]),
                '\0' => {
                    // The separator between the hour and the minutes is the seconds' too.
                    let between = run.trim();
                    if !between.is_empty() && parts.last().is_some_and(|p| p.field.is_some()) {
                        separator = between.to_string();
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
            let at = value.find('T').filter(|&at| at > 0);
            let mut d = at.and_then(|at| parse_date(&value[..at]));
            let mut t = at.and_then(|at| parse_time(&value[at + 1..]));
            if d.is_none() || t.is_none() {
                (d, t) = (None, None);
            }
            date_fields(&mut parts, d);
            text(&mut parts, " ");
            time_fields(&mut parts, t, seconds(t));
        }
        "month" => {
            let ym = parse_month(value);
            // A symbol: as wide as its widest name or its dashes (as many as the longest name has letters).
            let dashes = "-".repeat(words.months.iter().map(|n| len16(n)).max().unwrap_or(0));
            let mut widths: Vec<&str> = vec![&dashes];
            widths.extend(words.months.iter().copied());
            let shown = ym.map_or_else(|| dashes.clone(), |(_, m)| words.months[m as usize - 1].to_string());
            field(&mut parts, "month", &shown, &widths);
            text(&mut parts, " ");
            field(&mut parts, "year", &ym.map_or("----".into(), |(y, _)| four(y)), &["----", &year_max]);
        }
        _ => {
            // A week: 2026-W49.
            let yw = parse_week(value);
            text(&mut parts, &format!("{} ", words.week));
            field(&mut parts, "week", &yw.map_or("--".into(), |(_, w)| two(w)), &["--", "53"]);
            text(&mut parts, ", ");
            field(&mut parts, "year", &yw.map_or("----".into(), |(y, _)| four(y)), &["----", &year_max]);
        }
    }
    parts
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
