//! Date and time inputs: their text in the platform's short patterns and the interface's language, as Edge 158 shows them
//! (the C# host's DateInputTests).

use lilyframe_compiler::dates::{date_input_parts, DatePart};

fn shown_in(ty: &str, value: &str, step: Option<&str>, language: &str, date: &str, time: &str) -> String {
    date_input_parts(ty, value, step, language, date, time).iter().map(|p| p.text.as_str()).collect()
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
    // A month field is as wide as the longest name; each field knows its widest text.
    let month = date_input_parts("month", "2026-05", None, "fr", "dd-MM-yyyy", "HH:mm");
    assert_eq!(month[0], DatePart { text: "mai".into(), field: true, widest: "septembre".into() });
}
