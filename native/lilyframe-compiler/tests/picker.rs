//! The pickers date and time inputs open (`picker::DatePicker`, the C# host's `LilyDatePicker`): Edge 158's keys and
//! clicks, and the page, byte for byte the C# one's (DatePickerTests checks the same hashes).

use lilyframe_compiler::picker::{DatePicker, Outcome};

const TODAY: (i32, i32, i32) = (2026, 11, 24);

fn picker(mode: &str, value: &str) -> DatePicker {
    DatePicker::new(mode, value, TODAY, "fr")
}

// FNV-1a over the page's UTF-8 bytes (the C# test's).
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn they_start_from_the_value() {
    let d = picker("date", "2026-11-24");
    assert_eq!((d.size(), d.value(), d.year, d.month), ((218, 281), "2026-11-24".to_string(), 2026, 11));
    let w = picker("week", "2026-W48");
    assert_eq!((w.size(), w.selected, w.value()), ((266, 281), Some((2026, 11, 23)), "2026-W48".to_string()));
    assert_eq!(picker("month", "2026-11").value(), "2026-11");
    let t = picker("time", "08:30");
    assert_eq!((t.size(), t.hour, t.minute, t.focus), ((116, 260), Some(8), Some(30), 1));
    let l = picker("datetime-local", "2026-11-24T08:30");
    assert_eq!((l.size(), l.value()), ((336, 282), "2026-11-24T08:30".to_string()));
    // No value: today's month, nothing chosen.
    let e = picker("date", "");
    assert_eq!((e.year, e.month, e.selected, e.value()), (2026, 11, None, String::new()));
    assert_eq!(picker("month", "").size(), (232, 182));
}

#[test]
fn keys_move_the_choice_as_in_edge() {
    let mut d = picker("date", "2026-11-24");
    assert_eq!(d.key("ArrowRight"), Outcome::Changed);
    assert_eq!(d.value(), "2026-11-25");
    d.key("ArrowDown");
    assert_eq!((d.value(), d.month), ("2026-12-02".to_string(), 12));
    // Page Up: the month before, the day kept in it.
    d.key("PageUp");
    assert_eq!(d.value(), "2026-11-02");
    // Escape puts the value back, then closes; Enter takes the choice.
    assert_eq!(d.key("Escape"), Outcome::Changed);
    assert_eq!(d.value(), "2026-11-24");
    assert_eq!(d.key("Escape"), Outcome::Close);
    assert_eq!(d.key("Enter"), Outcome::Commit);
    assert_eq!(picker("date", "").key("Enter"), Outcome::Close);
    // January 31st, a month on: February's last day.
    let mut j = picker("date", "2027-01-31");
    j.key("PageDown");
    assert_eq!(j.value(), "2027-02-28");
    // A week a week at a time, whichever arrow.
    let mut w = picker("week", "2026-W48");
    w.key("ArrowRight");
    assert_eq!(w.value(), "2026-W49");
    w.key("ArrowUp");
    w.key("ArrowUp");
    assert_eq!(w.value(), "2026-W47");
    // Months: one, a row of four, a year.
    let mut m = picker("month", "2026-11");
    m.key("ArrowRight");
    assert_eq!(m.value(), "2026-12");
    m.key("ArrowDown");
    assert_eq!((m.value(), m.year), ("2027-04".to_string(), 2027));
    m.key("PageUp");
    assert_eq!(m.value(), "2026-04");
    // Hours, then minutes (Right), wrapping round.
    let mut t = picker("time", "08:30");
    t.key("ArrowDown");
    assert_eq!(t.value(), "09:30");
    assert_eq!(t.key("ArrowRight"), Outcome::Redraw);
    t.key("ArrowUp");
    assert_eq!(t.value(), "09:29");
    let mut z = picker("time", "00:00");
    z.key("ArrowUp");
    assert_eq!((z.value(), z.hour_top), ("23:00".to_string(), 17));
    // A datetime-local's Tab goes from the calendar to the hours and the minutes.
    let mut l = picker("datetime-local", "2026-11-24T08:30");
    assert_eq!(l.key("Tab"), Outcome::Redraw);
    l.key("ArrowDown");
    assert_eq!(l.value(), "2026-11-24T09:30");
    l.key("Tab");
    l.key("Tab");
    l.key("ArrowLeft");
    assert_eq!(l.value(), "2026-11-23T09:30");
}

#[test]
fn clicks_act_on_what_they_hit() {
    let mut d = picker("date", "2026-11-24");
    assert_eq!(d.click("previous"), Outcome::Redraw);
    assert_eq!((d.year, d.month), (2026, 10));
    assert_eq!(d.click("2026-12-05"), Outcome::Commit);
    assert_eq!(d.value(), "2026-12-05");
    assert_eq!(d.click("today"), Outcome::Commit);
    assert_eq!(d.value(), "2026-11-24");
    assert_eq!(d.click("clear"), Outcome::Commit);
    assert_eq!(d.value(), "");
    assert_eq!(d.click("#button-content"), Outcome::None);
    // A week by its number or one of its days.
    let mut w = picker("week", "2026-W48");
    assert_eq!(w.click("2026-W50"), Outcome::Commit);
    assert_eq!(w.value(), "2026-W50");
    w.click("2026-12-02");
    assert_eq!(w.value(), "2026-W49");
    // The Sunday before 2021's first Monday is in 2020's last week (53).
    w.click("2021-01-03");
    assert_eq!(w.value(), "2020-W53");
    assert_eq!(picker("week", "").click("today"), Outcome::Commit);
    let mut m = picker("month", "2026-11");
    assert_eq!(m.click("2027-03"), Outcome::Commit);
    assert_eq!(m.value(), "2027-03");
    let mut t = picker("time", "08:30");
    assert_eq!(t.click("m-45"), Outcome::Changed);
    assert_eq!((t.value(), t.focus), ("08:45".to_string(), 2));
    // A datetime-local's day does not close it.
    let mut l = picker("datetime-local", "2026-11-24T08:30");
    assert_eq!(l.click("2026-11-02"), Outcome::Changed);
    assert_eq!(l.value(), "2026-11-02T08:30");
}

#[test]
fn the_wheel_scrolls_the_columns() {
    let mut t = picker("time", "08:30");
    assert_eq!(t.wheel(Some("h-08"), 1), Outcome::Redraw);
    assert_eq!(t.hour_top, 9);
    t.wheel(Some("m-30"), -1);
    assert_eq!(t.minute_top, 29);
    assert_eq!(t.wheel(None, 1), Outcome::None);
    assert_eq!(picker("date", "2026-11-24").wheel(Some("2026-11-24"), 1), Outcome::None);
}

#[test]
fn the_page_is_the_c_sharp_hosts() {
    let mut l = picker("datetime-local", "2026-11-24T08:30");
    l.key("Tab");
    let pages = [
        picker("date", "2026-11-24").html(),
        picker("week", "2026-W48").html(),
        picker("month", "2026-11").html(),
        picker("time", "08:30").html(),
        l.html(),
        DatePicker::new("date", "", TODAY, "en").html(),
        DatePicker::new("week", "", (2021, 1, 3), "de").html(),
    ];
    let hashes: Vec<String> = pages.iter().map(|p| format!("{:016x}", hash(p))).collect();
    assert_eq!(hashes, PAGE_HASHES);
    // What the page shows: Edge's words and cells.
    let date = &pages[0];
    assert!(date.contains(">novembre 2026<") && date.contains("id=\"2026-11-24\"") && date.contains(">Aujourd'hui</button>"));
    assert!(date.contains("class=\"list-cell day-cell today selected current-month\""));
    assert!(pages[1].contains("week-number-cell selected\" id=\"2026-W48\"") && pages[1].contains("class=\"week-separator\""));
    assert!(pages[5].contains(">Su</div>") && pages[5].contains(">Today</button>"));
}

const PAGE_HASHES: [&str; 7] =
    ["f17c38e134e8c2e9", "b32dd223d94ee396", "db1d619c7e48fdc4", "ed46e919541dc036", "5814f558f4008e61", "2df770da544aaf00", "e271d2e2c4bb71d9"];
