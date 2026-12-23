//! Date and time inputs: their text in the platform's short patterns and the interface's language, as Edge 158 shows them
//! (the C# host's DateInputTests).

use lilyframe_compiler::dates::{date_input_parts, weeks_in_year, DateField, DateInput, DateTyping};

fn shown_in(ty: &str, value: &str, step: Option<&str>, language: &str, date: &str, time: &str) -> String {
    date_input_parts(ty, value, step, language, date, time, "", "").iter().map(|p| p.text.as_str()).collect()
}

fn shown(ty: &str, value: &str, step: Option<&str>) -> String {
    shown_in(ty, value, step, "fr", "dd-MM-yyyy", "HH:mm")
}

#[test]
fn they_show_their_value_or_their_fields_placeholders_as_edge_does_here() {
    assert_eq!(shown("date", "", None), "jj-mm-aaaa");
    assert_eq!(shown("date", "2021-03-15", None), "15-03-2021");
    // A date that does not exist is no value.
    assert_eq!(shown("date", "2021-02-30", None), "jj-mm-aaaa");
    assert_eq!(shown("time", "", None), "--:--");
    assert_eq!(shown("time", "08:30", Some("900")), "08:30");
    // Seconds when the step has some (or the value).
    assert_eq!(shown("time", "23:59:30", Some("1")), "23:59:30");
    assert_eq!(shown("datetime-local", "", None), "jj-mm-aaaa --:--");
    assert_eq!(shown("datetime-local", "2026-11-30T10:30", None), "30-11-2026 10:30");
    let english = shown_in("datetime-local", "", None, "en", "MM/dd/yyyy", "hh:mm tt");
    assert_eq!(english, if cfg!(windows) { "mm/dd/yyyy --:-- --" } else { "mm/dd/yyyy, --:-- --" });
    assert_eq!(shown("month", "", None), "--------- ----");
    assert_eq!(shown("month", "2026-01", None), "janvier 2026");
    assert_eq!(shown("week", "", None), "Semaine --, ----");
    assert_eq!(shown("week", "2026-W49", None), "Semaine 49, 2026");
}

#[test]
fn other_patterns_and_languages_take_their_own_order() {
    assert_eq!(shown_in("date", "2021-03-15", None, "en", "MM/dd/yyyy", "HH:mm"), "03/15/2021");
    assert_eq!(shown_in("date", "", None, "en", "MM/dd/yyyy", "HH:mm"), "mm/dd/yyyy");
    assert_eq!(shown_in("time", "20:30", None, "en", "dd-MM-yyyy", "hh:mm tt"), "08:30 PM");
    assert_eq!(shown_in("week", "2026-W49", None, "en", "dd-MM-yyyy", "HH:mm"), "Week 49, 2026");
    assert_eq!(shown_in("date", "", None, "de", "dd.MM.yyyy", "HH:mm"), "TT.MM.JJJJ");
    // A month field is as wide as its widest name or its dashes; a year as its maximum (Chromium's 275760, or the max
    // attribute's year), each field knowing the texts it can be as wide as.
    let month = date_input_parts("month", "2026-05", None, "fr", "dd-MM-yyyy", "HH:mm", "", "");
    assert_eq!((month[0].text.as_str(), month[0].field), ("mai", Some("month")));
    assert!(month[0].widths.iter().any(|w| w == "septembre") && month[0].widths.iter().any(|w| w == "---------"));
    assert!(month[2].widths.iter().any(|w| w == "275760"));
    let date = date_input_parts("date", "", None, "fr", "dd-MM-yyyy", "HH:mm", "2026-11-23", "");
    assert_eq!(date[4].widths, ["aaaa", "2026", "aaaa"]);
    assert_eq!(date[1].widths, ["-"]);
}

fn field(kind: &'static str, minimum: i32, maximum: i32, placeholder: &str) -> DateField {
    DateField { kind, minimum, maximum, step: 1, placeholder: placeholder.into(), ..Default::default() }
}

fn date() -> DateInput {
    DateInput { ty: "date".into(), fields: vec![field("day", 1, 31, "jj"), field("month", 1, 12, "mm"), field("year", 1, 275760, "aaaa")], ..Default::default() }
}

fn typed(d: &mut DateInput, t: &mut DateTyping, index: usize, text: &str, now: f64) -> Option<bool> {
    let mut next = None;
    for c in text.chars() {
        next = d.type_into(t, index, c, now);
    }
    next
}

#[test]
fn fields_are_edited_as_in_edge() {
    // 1 then 5: 15, on to the month (a third digit would pass 31); 0 then 3; a year's digits stay in it.
    let (mut d, mut t) = (date(), DateTyping::default());
    assert_eq!(d.type_into(&mut t, 0, '1', 0.0), Some(false));
    assert_eq!(d.type_into(&mut t, 0, '5', 0.0), Some(true));
    assert_eq!(typed(&mut d, &mut t, 1, "0", 0.0), Some(false));
    assert_eq!(typed(&mut d, &mut t, 1, "3", 0.0), Some(true));
    assert_eq!(typed(&mut d, &mut t, 2, "2021", 0.0), Some(false));
    assert_eq!(d.value_of_fields(), "2021-03-15");
    d.step(&mut t, 2, 1, 2026);
    assert_eq!(d.value_of_fields(), "2022-03-15");
    d.clear(&mut t, 2);
    assert_eq!((d.value_of_fields().as_str(), d.fields[2].text().as_str()), ("", "aaaa"));
    // Empty fields step from their minimum or their maximum, a year from this year; they wrap.
    let (mut e, mut t) = (date(), DateTyping::default());
    for i in 0..3 {
        e.step(&mut t, i, 1, 2026);
    }
    assert_eq!(e.value_of_fields(), "2026-01-01");
    e.step(&mut t, 0, -1, 2026);
    assert_eq!(e.fields[0].text(), "31");
    // 29 February only in a leap year: 0020 is one, 0202 is not.
    let (mut g, mut t) = (date(), DateTyping::default());
    typed(&mut g, &mut t, 0, "29", 0.0);
    typed(&mut g, &mut t, 1, "02", 0.0);
    typed(&mut g, &mut t, 2, "20", 0.0);
    assert_eq!(g.value_of_fields(), "0020-02-29");
    typed(&mut g, &mut t, 2, "2", 0.0);
    assert_eq!(g.value_of_fields(), "");
}

#[test]
fn symbols_are_typed_by_their_letters_or_their_number() {
    let months: Vec<String> =
        ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"].iter().map(|m| m.to_string()).collect();
    let mut month = field("month", 0, 11, "---------");
    month.symbols = Some(months);
    let mut m = DateInput { ty: "month".into(), fields: vec![month, field("year", 1, 275760, "----")], ..Default::default() };
    let mut t = DateTyping::default();
    // Edge: j from nothing is juin (from the one after the first); ju and jui stay on it; 3 is mars; s septembre.
    m.type_into(&mut t, 0, 'j', 0.0);
    assert_eq!(m.fields[0].text(), "juin");
    m.type_into(&mut t, 0, 'u', 0.1);
    m.type_into(&mut t, 0, 'i', 0.2);
    assert_eq!(m.fields[0].text(), "juin");
    m.type_into(&mut t, 0, '3', 5.0);
    assert_eq!(m.fields[0].text(), "mars");
    m.type_into(&mut t, 0, 's', 10.0);
    assert_eq!(m.fields[0].text(), "septembre");
    typed(&mut m, &mut t, 1, "2026", 11.0);
    assert_eq!(m.value_of_fields(), "2026-09");
}

#[test]
fn times_and_weeks_take_their_fields() {
    let mut tm = DateInput { ty: "time".into(), fields: vec![field("hour", 0, 23, "--"), field("minute", 0, 59, "--")], ..Default::default() };
    let mut t = DateTyping::default();
    assert_eq!(tm.type_into(&mut t, 0, '0', 0.0), Some(false));
    assert_eq!(tm.type_into(&mut t, 0, '8', 0.0), Some(true));
    typed(&mut tm, &mut t, 1, "30", 0.0);
    assert_eq!(tm.value_of_fields(), "08:30");
    // 23:59, up on the minutes: 00, the hour as it was.
    typed(&mut tm, &mut t, 0, "23", 1.0);
    typed(&mut tm, &mut t, 1, "59", 1.0);
    tm.step(&mut t, 1, 1, 2026);
    assert_eq!(tm.value_of_fields(), "23:00");
    assert_eq!(weeks_in_year(2026), 53);
    assert_eq!(weeks_in_year(2025), 52);
}

#[test]
fn a_pickers_value_fills_the_fields() {
    // What a picker chose, into the fields (the C# SetFromValue): a date, a 12-hour time, nothing.
    let mut d = date();
    d.set_from_value("2021-03-15");
    assert_eq!(d.value_of_fields(), "2021-03-15");
    d.set_from_value("");
    assert_eq!(d.value_of_fields(), "");
    let mut t = DateInput {
        ty: "time".into(),
        fields: vec![field("hour", 1, 12, "--"), field("minute", 0, 59, "--"), field("ampm", 0, 1, "--")],
        ..Default::default()
    };
    t.set_from_value("20:30");
    assert_eq!(t.fields.iter().map(|f| f.value).collect::<Vec<_>>(), [Some(8), Some(30), Some(1)]);
    t.set_from_value("00:05");
    assert_eq!(t.fields.iter().map(|f| f.value).collect::<Vec<_>>(), [Some(12), Some(5), Some(0)]);
    let mut w = DateInput { ty: "week".into(), fields: vec![field("week", 1, 53, "--"), field("year", 1, 275760, "----")], ..Default::default() };
    w.set_from_value("2026-W49");
    assert_eq!(w.fields.iter().map(|f| f.value).collect::<Vec<_>>(), [Some(49), Some(2026)]);
}
