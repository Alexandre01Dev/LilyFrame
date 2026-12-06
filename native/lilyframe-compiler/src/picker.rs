//! The picker a date or time input opens, as Edge 158 shows it (the C# host's `LilyDatePicker`, the same page byte for
//! byte): Edge's pickers are pages of HTML and CSS of their own (calendar_picker.js, month_picker.js, time_picker.js,
//! datetimelocal_picker.js in its resources.pak), so this writes the page those scripts build for the picker's state,
//! with Edge's stylesheets (Chromium's, BSD-licensed, and Microsoft's overrides, their light look, Arial as
//! -webkit-control computes), and the host draws it like an iframe's page in a popup 4 px under the input. The calendar
//! (date, week, the date of a datetime-local): arrows move the chosen day (a week by week), Page Up and Down the month,
//! the input taking each choice; a click on a day takes it and closes; the arrow buttons change the month; Aujourd'hui,
//! Effacer. The time columns: a click or the arrows choose, Left and Right go between hours and minutes. Enter takes the
//! choice and closes, Escape puts the value back (closes when it was).

use crate::dates::{day_of_week, days_in_month};

type Day = (i32, i32, i32);

/// What a key or a click did: nothing, a new look, a new choice (the input takes it), the choice taken and the picker
/// closed, or the picker closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Redraw,
    Changed,
    Commit,
    Close,
}

const TIME_ROWS: i32 = 7;

#[derive(Clone, Debug)]
pub struct DatePicker {
    /// date, week, month, time or datetime-local.
    pub mode: String,
    pub language: String,
    /// The month the calendar shows (1-12), the year the month picker shows.
    pub year: i32,
    pub month: i32,
    /// The chosen day (a week's Monday), or month (its first day).
    pub selected: Option<Day>,
    pub today: Day,
    pub hour: Option<i32>,
    pub minute: Option<i32>,
    /// The first hour and the first minute the columns show.
    pub hour_top: i32,
    pub minute_top: i32,
    /// What has the keyboard: 0 the calendar or the months, 1 the hours, 2 the minutes.
    pub focus: i32,
    initial: (Option<Day>, Option<i32>, Option<i32>),
}

fn digits(s: &str) -> Option<i32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

fn parse_day(text: &str) -> Option<Day> {
    let p: Vec<&str> = text.split('-').collect();
    if p.len() != 3 || p[0].len() < 4 || p[1].len() != 2 || p[2].len() != 2 {
        return None;
    }
    let (y, m, d) = (digits(p[0])?, digits(p[1])?, digits(p[2])?);
    ((1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)).then_some((y, m, d))
}

fn add_months(y: i32, m: i32, delta: i32) -> (i32, i32) {
    let total = y * 12 + (m - 1) + delta;
    (total.div_euclid(12), total.rem_euclid(12) + 1)
}

fn add_days(d: Day, delta: i32) -> Day {
    let (mut y, mut m, mut day) = d;
    day += delta;
    while day < 1 {
        (y, m) = add_months(y, m, -1);
        day += days_in_month(y, m);
    }
    while day > days_in_month(y, m) {
        day -= days_in_month(y, m);
        (y, m) = add_months(y, m, 1);
    }
    (y, m, day)
}

fn monday_of(d: Day) -> Day {
    add_days(d, -((day_of_week(d.0, d.1, d.2) + 6) % 7))
}

/// A Monday's ISO week (its Thursday's year).
fn iso_week(monday: Day) -> (i32, i32) {
    let thursday = add_days(monday, 3);
    let first_thursday = add_days((thursday.0, 1, 1), (4 - day_of_week(thursday.0, 1, 1) + 7) % 7);
    let mut weeks = 0;
    let mut d = first_thursday;
    while d != thursday {
        weeks += 1;
        d = add_days(d, 7);
    }
    (thursday.0, weeks + 1)
}

fn monday_of_week(year: i32, week: i32) -> Day {
    // Week 1 holds January 4th.
    add_days(monday_of((year, 1, 4)), (week - 1) * 7)
}

/// The day a month cell's id (2026-12) or a week cell's (2026-W49) chooses: the month's first, the week's Monday.
fn month_or_week_cell(id: &str) -> Option<Day> {
    if !id.is_ascii() {
        return None;
    }
    if id.len() == 7
        && id.as_bytes()[4] == b'-'
        && let (Some(y), Some(m)) = (digits(&id[..4]), digits(&id[5..]))
    {
        return Some((y, m, 1));
    }
    if id.len() == 8
        && &id[4..6] == "-W"
        && let (Some(y), Some(w)) = (digits(&id[..4]), digits(&id[6..]))
    {
        return Some(monday_of_week(y, w));
    }
    None
}

/// A calendar row's week number cell (its ISO week, of its Thursday), chosen when it is `week`.
fn push_week_number(b: &mut String, row_start: Day, week: Option<Day>) {
    let (wy, wn) = iso_week(monday_of(add_days(row_start, 3)));
    let selected_week = week == Some(monday_of(add_days(row_start, 3)));
    b.push_str(&format!(
        "<div class=\"list-cell week-number-cell{}\" id=\"{}-W{}\" style=\"width: 47px; height: 28px; line-height: 26px;\">{wn}</div>",
        if selected_week { " selected" } else { "" },
        year4(wy),
        two(wn)
    ));
}

fn two(v: i32) -> String {
    format!("{v:02}")
}

fn year4(v: i32) -> String {
    format!("{v:04}")
}

impl DatePicker {
    pub fn new(mode: &str, value: &str, today: Day, language: &str) -> DatePicker {
        let mut day = None;
        let (mut hour, mut minute) = (None, None);
        let t = value.find('T').filter(|&t| t > 0 && mode == "datetime-local");
        let date = t.map_or(value, |t| &value[..t]);
        let time = t.map_or(value, |t| &value[t + 1..]);
        if matches!(mode, "date" | "datetime-local") {
            day = parse_day(date);
        } else if mode == "month" {
            let p: Vec<&str> = date.split('-').collect();
            if p.len() == 2
                && let (Some(y), Some(m)) = (digits(p[0]), digits(p[1]))
                && (1..=12).contains(&m)
            {
                day = Some((y, m, 1));
            }
        } else if mode == "week"
            && let Some(at) = date.find("-W").filter(|&at| at >= 4)
            && let (Some(y), Some(w)) = (digits(&date[..at]), digits(&date[at + 2..]))
            && (1..=53).contains(&w)
        {
            day = Some(monday_of_week(y, w));
        }
        if matches!(mode, "time" | "datetime-local") {
            let p: Vec<&str> = time.split(':').collect();
            if p.len() >= 2
                && let (Some(h), Some(n)) = (digits(p[0]), digits(p[1].get(..2).unwrap_or(p[1])))
                && (0..=23).contains(&h)
                && (0..=59).contains(&n)
            {
                (hour, minute) = (Some(h), Some(n));
            }
        }
        let (year, month) = day.map_or((today.0, today.1), |s| (s.0, s.1));
        DatePicker {
            mode: mode.to_string(),
            language: language.to_string(),
            year,
            month,
            selected: day,
            today,
            hour,
            minute,
            hour_top: hour.unwrap_or(0),
            minute_top: minute.unwrap_or(0),
            focus: if mode == "time" { 1 } else { 0 },
            initial: (day, hour, minute),
        }
    }

    /// The popup's size, as Edge's scripts ask for it (setWindowRect).
    pub fn size(&self) -> (i32, i32) {
        match self.mode.as_str() {
            "week" => (266, 281),
            "month" => (232, 182),
            "time" => (116, 260),
            "datetime-local" => (336, 282),
            _ => (218, 281),
        }
    }

    /// The input's value the picker's choice makes ("" for none).
    pub fn value(&self) -> String {
        match self.mode.as_str() {
            "date" => self.selected.map_or(String::new(), |d| format!("{}-{}-{}", year4(d.0), two(d.1), two(d.2))),
            "month" => self.selected.map_or(String::new(), |m| format!("{}-{}", year4(m.0), two(m.1))),
            "week" => self.selected.map_or(String::new(), |w| {
                let (y, n) = iso_week(w);
                format!("{}-W{}", year4(y), two(n))
            }),
            "time" => match (self.hour, self.minute) {
                (Some(h), Some(n)) => format!("{}:{}", two(h), two(n)),
                _ => String::new(),
            },
            _ => match (self.selected, self.hour, self.minute) {
                (Some(d), Some(h), Some(n)) => format!("{}-{}-{}T{}:{}", year4(d.0), two(d.1), two(d.2), two(h), two(n)),
                _ => String::new(),
            },
        }
    }

    /// A key (a DOM key name: ArrowLeft, PageUp, Enter, Escape…).
    pub fn key(&mut self, key: &str) -> Outcome {
        match key {
            "Enter" => return if self.value().is_empty() { Outcome::Close } else { Outcome::Commit },
            "Escape" => return self.escape(),
            "Tab" if self.mode == "datetime-local" => {
                self.focus = (self.focus + 1) % 3;
                return Outcome::Redraw;
            }
            _ => {}
        }
        if self.focus > 0 {
            return self.time_key(key);
        }
        if self.mode == "month" {
            return self.month_key(key);
        }
        let from = self.selected.unwrap_or((self.year, self.month, self.today.2.min(days_in_month(self.year, self.month))));
        let (week, step) = (7, if self.mode == "week" { 7 } else { 1 });
        let to = match key {
            "ArrowLeft" => Some(add_days(from, -step)),
            "ArrowRight" => Some(add_days(from, step)),
            "ArrowUp" => Some(add_days(from, -week)),
            "ArrowDown" => Some(add_days(from, week)),
            _ => None,
        };
        if key == "PageUp" || key == "PageDown" {
            return self.page(if key == "PageUp" { -1 } else { 1 });
        }
        let Some(next) = to else { return Outcome::None };
        self.selected = Some(if self.mode == "week" { monday_of(next) } else { next });
        (self.year, self.month) = (next.0, next.1);
        Outcome::Changed
    }

    /// Escape: back to the state the picker opened with, or closed when it is in it.
    fn escape(&mut self) -> Outcome {
        if (self.selected, self.hour, self.minute) == self.initial {
            return Outcome::Close;
        }
        (self.selected, self.hour, self.minute) = self.initial;
        if let Some(s) = self.selected {
            (self.year, self.month) = (s.0, s.1);
        }
        self.hour_top = self.hour.unwrap_or(self.hour_top);
        self.minute_top = self.minute.unwrap_or(self.minute_top);
        Outcome::Changed
    }

    /// PageUp (-1) or PageDown (1) in the calendar: the month before or after shown, the choice kept in it.
    fn page(&mut self, delta: i32) -> Outcome {
        let (y, m) = add_months(self.year, self.month, delta);
        (self.year, self.month) = (y, m);
        if let Some(s) = self.selected {
            // The choice stays in the month shown (calendar_picker.js ensureSelectionIsWithinCurrentMonth).
            let d = (y, m, s.2.min(days_in_month(y, m)));
            self.selected = Some(if self.mode == "week" { monday_of(d) } else { d });
            return Outcome::Changed;
        }
        Outcome::Redraw
    }

    fn month_key(&mut self, key: &str) -> Outcome {
        let from = self.selected.unwrap_or((self.year, self.today.1, 1));
        let delta = match key {
            "ArrowLeft" => -1,
            "ArrowRight" => 1,
            "ArrowUp" => -4,
            "ArrowDown" => 4,
            "PageUp" => -12,
            "PageDown" => 12,
            _ => 0,
        };
        if delta == 0 {
            return Outcome::None;
        }
        let (y, m) = add_months(from.0, from.1, delta);
        self.selected = Some((y, m, 1));
        self.year = y;
        Outcome::Changed
    }

    fn time_key(&mut self, key: &str) -> Outcome {
        let hours = self.focus == 1;
        match key {
            "ArrowLeft" if !hours => {
                self.focus = 1;
                Outcome::Redraw
            }
            "ArrowRight" if hours => {
                self.focus = 2;
                Outcome::Redraw
            }
            "ArrowUp" | "ArrowDown" => {
                let delta = if key == "ArrowUp" { -1 } else { 1 };
                if hours {
                    let h = (self.hour.unwrap_or(self.hour_top) + delta + 24) % 24;
                    self.hour = Some(h);
                    self.minute = Some(self.minute.unwrap_or(0));
                    self.hour_top = scroll_to(self.hour_top, h, 24);
                } else {
                    let n = (self.minute.unwrap_or(self.minute_top) + delta + 60) % 60;
                    self.minute = Some(n);
                    self.hour = Some(self.hour.unwrap_or(0));
                    self.minute_top = scroll_to(self.minute_top, n, 60);
                }
                Outcome::Changed
            }
            _ => Outcome::None,
        }
    }

    /// A click on the element with this id (a day, a week, a month, an hour or a minute cell, a button).
    pub fn click(&mut self, id: &str) -> Outcome {
        match id {
            "previous" | "next" => {
                (self.year, self.month) = add_months(self.year, self.month, if id == "previous" { -1 } else { 1 });
                return Outcome::Redraw;
            }
            "today" => {
                let t = self.today;
                self.selected = Some(match self.mode.as_str() {
                    "week" => monday_of(t),
                    "month" => (t.0, t.1, 1),
                    _ => t,
                });
                (self.year, self.month) = (t.0, t.1);
                return if self.mode == "datetime-local" { Outcome::Changed } else { Outcome::Commit };
            }
            "clear" => {
                (self.selected, self.hour, self.minute) = (None, None, None);
                return Outcome::Commit;
            }
            _ => {}
        }
        if let Some(h) = id.strip_prefix("h-").and_then(digits) {
            (self.hour, self.minute, self.focus) = (Some(h), Some(self.minute.unwrap_or(0)), 1);
            return Outcome::Changed;
        }
        if let Some(n) = id.strip_prefix("m-").and_then(digits) {
            (self.minute, self.hour, self.focus) = (Some(n), Some(self.hour.unwrap_or(0)), 2);
            return Outcome::Changed;
        }
        if let Some(day) = parse_day(id) {
            self.selected = Some(if self.mode == "week" { monday_of(day) } else { day });
            self.focus = 0;
            return if self.mode == "datetime-local" { Outcome::Changed } else { Outcome::Commit };
        }
        if let Some(day) = month_or_week_cell(id) {
            self.selected = Some(day);
            return Outcome::Commit;
        }
        Outcome::None
    }

    /// The wheel over the time columns or the months: a column scrolls a cell a notch, the months a year.
    pub fn wheel(&mut self, over: Option<&str>, notches: i32) -> Outcome {
        let Some(id) = over else { return Outcome::None };
        if id.starts_with("h-") {
            self.hour_top = (self.hour_top + notches + 24 * 4) % 24;
        } else if id.starts_with("m-") {
            self.minute_top = (self.minute_top + notches + 60 * 4) % 60;
        } else if self.mode == "month" {
            self.year += notches;
        } else {
            return Outcome::None;
        }
        Outcome::Redraw
    }

    /// The page Edge's picker scripts build for this state, with Edge's stylesheets.
    pub fn html(&self) -> String {
        let words = words_of(&self.language);
        let mut b = String::with_capacity(32 * 1024);
        b.push_str("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>\n");
        b.push_str(CSS);
        b.push_str("</style></head><body>");
        match self.mode.as_str() {
            "month" => self.month_html(&mut b, &words),
            "time" => {
                b.push_str("<div id=\"main\">");
                self.time_html(&mut b);
                b.push_str("</div>");
            }
            "datetime-local" => {
                b.push_str("<div id=\"main\" style=\"border: 1px solid transparent; height: 280px; width: 334px;\"><div class=\"datetimelocal-picker\">");
                self.calendar_html(&mut b, &words);
                self.time_html(&mut b);
                b.push_str("</div></div>");
            }
            _ => {
                b.push_str("<div id=\"main\">");
                self.calendar_html(&mut b, &words);
                b.push_str("</div>");
            }
        }
        b.push_str("</body></html>");
        b
    }

    fn calendar_html(&self, b: &mut String, words: &Words) {
        let weeks = self.mode == "week";
        let width = if weeks { 244 } else { 196 };
        b.push_str(&format!("<div class=\"calendar-picker{}\" style=\"border-color: transparent;\">", if weeks { " week-picker" } else { "" }));
        b.push_str(&format!(
            "<div class=\"calendar-header-view\"><div class=\"calendar-title\"><button class=\"month-popup-button\" style=\"max-width: {}px;\"><span class=\"month-popup-button-label\">{} {}</span><span class=\"disclosure-triangle\"><svg width=\"7\" height=\"5\"><polygon points=\"0,1 7,1 3.5,5\" style=\"fill:#000000;\"></polygon></svg></span></button></div>",
            if weeks { 164 } else { 116 },
            words.months[(self.month - 1) as usize],
            self.year
        ));
        b.push_str(&format!("<button class=\"calendar-navigation-button\" id=\"previous\">{}</button>", icon(UP)));
        b.push_str(&format!("<button class=\"calendar-navigation-button\" id=\"next\">{}</button></div>", icon(DOWN)));
        b.push_str(&format!(
            "<div class=\"list-view calendar-table-view{}\" style=\"width: {width}px; height: 225px;\"><div class=\"calendar-table-header-view\">",
            if self.focus == 0 { " focused" } else { "" }
        ));
        if weeks {
            b.push_str(&format!("<div class=\"week-number-label\" style=\"width: 48px;\">{}</div>", words.week));
        }
        for label in words.days {
            b.push_str(&format!("<div class=\"week-day-label\" style=\"width: 28px;\">{label}</div>"));
        }
        b.push_str(&format!(
            "</div><div class=\"scroll-view\" style=\"width: {width}px; height: 168px;\"><div class=\"scroll-view-content\" style=\"position: relative;\">"
        ));
        // The first day shown: the week's first day on or before the 1st (Monday, or Sunday for English).
        let weekday = day_of_week(self.year, self.month, 1);
        let back = if words.monday_first { (weekday + 6) % 7 } else { weekday };
        let start = add_days((self.year, self.month, 1), -back);
        let week = if weeks { self.selected.map(monday_of) } else { None };
        for r in 0..6 {
            b.push_str(&format!("<div class=\"list-cell calendar-row-cell\" style=\"height: 28px; width: {width}px; top: {}px;\">", r * 28));
            let row_start = add_days(start, r * 7);
            if weeks {
                push_week_number(b, row_start, week);
            }
            for c in 0..7 {
                let d = add_days(row_start, c);
                let selected = if weeks { week.is_some_and(|w| monday_of(d) == w) } else { self.selected == Some(d) };
                self.push_day_cell(b, d, selected);
            }
            b.push_str("</div>");
        }
        // The week numbers' separator: Edge's is their cells' box-shadow (1px 0 0 #bfbfbf), a line in their 1 px right margin.
        if weeks {
            b.push_str("<div class=\"week-separator\" style=\"left: 47px; top: 0px; width: 1px; height: 168px;\"></div>");
        }
        b.push_str("</div></div></div>");
        b.push_str(&format!("<button class=\"clear-button\" id=\"clear\">{}</button>", words.clear));
        b.push_str(&format!(
            "<button class=\"calendar-navigation-button today-button\" id=\"today\">{}</button></div>",
            if weeks { words.this_week } else { words.today }
        ));
    }

    /// A calendar day's cell: today, chosen, in the month shown or not.
    fn push_day_cell(&self, b: &mut String, d: Day, selected: bool) {
        b.push_str(&format!(
            "<div class=\"list-cell day-cell{}{}{}\" id=\"{}-{}-{}\" style=\"width: 28px; height: 28px; line-height: 26px;\">{}</div>",
            if d == self.today { " today" } else { "" },
            if selected { " selected" } else { "" },
            if d.1 == self.month { " current-month" } else { "" },
            year4(d.0),
            two(d.1),
            two(d.2),
            d.2
        ));
    }

    fn month_html(&self, b: &mut String, words: &Words) {
        b.push_str("<div id=\"main\" style=\"border: 1px solid transparent; height: 180px; width: 230px;\"><div class=\"month-picker\">");
        b.push_str(&format!(
            "<div class=\"list-view year-list-view{}\" style=\"width: 194px; left: 12px; top: 12px;\">",
            if self.focus == 0 { " focused" } else { "" }
        ));
        b.push_str("<div class=\"scroll-view\" style=\"width: 194px; height: 128px;\"><div class=\"scroll-view-content\" style=\"position: relative;\">");
        b.push_str(&format!(
            "<div class=\"list-cell year-list-cell selected\" style=\"height: 128px; width: 194px; top: 0px;\"><div class=\"label\" style=\"height: 24px; line-height: 24px;\">{}</div><div class=\"month-chooser\">",
            self.year
        ));
        for row in 0..3 {
            b.push_str("<div class=\"month-buttons-row\">");
            for c in 0..4 {
                let m = row * 4 + c + 1;
                let selected = self.selected.is_some_and(|s| s.0 == self.year && s.1 == m);
                let today = self.today.0 == self.year && self.today.1 == m;
                b.push_str(&format!(
                    "<div class=\"month-button{}{}\" id=\"{}-{}\">{}</div>",
                    if selected { " selected" } else { "" },
                    if today { " today" } else { "" },
                    year4(self.year),
                    two(m),
                    words.short_months[(m - 1) as usize]
                ));
            }
            b.push_str("</div>");
        }
        b.push_str("</div></div></div></div><div class=\"scrubby-scroll-bar\" style=\"height: 128px; left: 194px;\"><div class=\"scrubby-scroll-thumb\" style=\"height: 30px; top: 49px;\"></div></div></div>");
        b.push_str(&format!("<button class=\"clear-button\" id=\"clear\">{}</button>", words.clear));
        b.push_str(&format!(
            "<button class=\"calendar-navigation-button today-button\" id=\"today\">{}</button></div></div>",
            words.this_month
        ));
    }

    fn time_html(&self, b: &mut String) {
        b.push_str("<div class=\"time-picker\" style=\"border-color: transparent;\"><div class=\"time-columns\">");
        for (prefix, top, count, chosen, focus) in [('h', self.hour_top, 24, self.hour, 1), ('m', self.minute_top, 60, self.minute, 2)] {
            b.push_str(&format!(
                "<div class=\"time-column{}\" style=\"overflow: hidden;\">",
                if self.focus == focus { " focused" } else { "" }
            ));
            for i in 0..TIME_ROWS {
                let v = (top + i) % count;
                b.push_str(&format!(
                    "<div class=\"time-cell{}\" id=\"{prefix}-{}\">{}</div>",
                    if chosen == Some(v) { " selected" } else { "" },
                    two(v),
                    two(v)
                ));
            }
            b.push_str("</div>");
        }
        b.push_str("</div></div>");
    }
}

// The first cell a column shows so that `value` is in its seven.
fn scroll_to(top: i32, value: i32, count: i32) -> i32 {
    let offset = (value - top + count) % count;
    if offset < TIME_ROWS { top } else { (value - TIME_ROWS + 1 + count) % count }
}

/// Today in the system's time zone (the C# host's DateTime.Now): Windows' local time, UTC elsewhere.
pub fn local_today() -> Day {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut t = SystemTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, milliseconds: 0 };
        // SAFETY: a SYSTEMTIME to fill.
        unsafe { GetLocalTime(&mut t) };
        (t.year as i32, t.month as i32, t.day as i32)
    }
    #[cfg(not(windows))]
    {
        let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i32;
        add_days((1970, 1, 1), days)
    }
}

struct Words {
    months: [&'static str; 12],
    short_months: [&'static str; 12],
    days: [&'static str; 7],
    today: &'static str,
    this_month: &'static str,
    this_week: &'static str,
    clear: &'static str,
    week: &'static str,
    monday_first: bool,
}

fn words_of(language: &str) -> Words {
    match language {
        "fr" => Words {
            months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
            short_months: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
            days: ["lu", "ma", "me", "je", "ve", "sa", "di"],
            today: "Aujourd'hui",
            this_month: "Mois en cours",
            this_week: "Cette semaine",
            clear: "Effacer",
            week: "Semaine",
            monday_first: true,
        },
        "de" => Words {
            months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
            short_months: ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
            days: ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
            today: "Heute",
            this_month: "Dieser Monat",
            this_week: "Diese Woche",
            clear: "Löschen",
            week: "Woche",
            monday_first: true,
        },
        "es" => Words {
            months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
            short_months: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
            days: ["lu", "ma", "mi", "ju", "vi", "sá", "do"],
            today: "Hoy",
            this_month: "Este mes",
            this_week: "Esta semana",
            clear: "Borrar",
            week: "Semana",
            monday_first: true,
        },
        _ => Words {
            months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
            short_months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"],
            days: ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"],
            today: "Today",
            this_month: "This month",
            this_week: "This week",
            clear: "Clear",
            week: "Week",
            monday_first: false,
        },
    }
}

const UP: &str = "M14.6484 8.10156L8.5 1.95312V16H7.5V1.95312L1.35156 8.10156L0.648438 7.39844L8 0.046875L15.3516 7.39844L14.6484 8.10156Z";
const DOWN: &str = "M15.3516 8.60156L8 15.9531L0.648438 8.60156L1.35156 7.89844L7.5 14.0469V0H8.5V14.0469L14.6484 7.89844L15.3516 8.60156Z";

fn icon(path: &str) -> String {
    format!(
        "<svg class=\"navigation-button-icon\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\" fill=\"none\"><path class=\"navigation-button-icon\" d=\"{path}\" fill=\"#101010\"></path></svg>"
    )
}

/// Edge's picker stylesheets (picker_common.css, calendar_picker.css, time_picker.css, Edge's overrides), their light look.
const CSS: &str = r#"body {
user-select: none;
background-color: white;
font-family: Arial;
margin: 0;
overflow: hidden;
}
.rtl {
direction: rtl;
}
body {
user-select: none;
background-color: white;
font-family: Arial;
font-size: 12px;
}
.rtl {
direction: rtl;
}
.scroll-view {
overflow: hidden;
width: 0;
height: 0;
}
.list-cell {
position: absolute;
left: 0;
top: 0;
width: 0;
height: 0;
}
.list-cell.hidden {
display: none;
}
.week-number-cell,
.day-cell {
position: static;
text-align: center;
box-sizing: border-box;
display: inline-block;
cursor: default;
padding: 1px;
}
.week-number-cell {
box-sizing: border-box;
color: black;
padding-right: 0;
box-shadow: 1px 0 0 #bfbfbf;
margin-right: 1px;
border: 1px solid transparent !important;
}
.day-cell {
background-color: #ffffff;
border: 1px solid transparent !important;
border-radius: 2px;
color: #767676;
padding: 1px !important;
}
.day-cell.current-month {
color: #101010;
}
.day-cell.highlighted.today,
.day-cell.today {
border: 1px solid #bfbfbf;
padding: 0;
}
.day-cell.today,
.month-button.today {
border-color: #767676 !important;
}
.week-number-cell.highlighted,
.day-cell.highlighted {
background-color: #e5ecf8;
}
.week-number-cell.highlighted.disabled,
.day-cell.highlighted.disabled {
border: 1px solid #e5ecf8;
padding: 0;
}
.day-cell.selected,
.month-button.selected,
.week-number-cell.selected {
background-color: #0075FF;
color: #FFFFFF;
font-weight: bold;
}
.week-number-cell.disabled,
.day-cell.disabled {
pointer-events: none;
}
.month-button[aria-disabled="true"] {
color: GrayText;
pointer-events: none;
}
.day-cell.disabled,
.day-cell.disabled.today,
.month-button[aria-disabled="true"],
.week-number-cell.disabled {
background-color: #FFFFFF;
color: rgba(16, 16, 16, 0.3);
}
.calendar-table-view {
border: 0;
outline: none;
}
.week-number-label,
.week-day-label {
text-align: center;
display: inline-block;
line-height: 23px;
padding-top: 1px;
box-sizing: padding-box;
}
.week-day-label {
line-height: 28px;
}
.week-number-label {
box-sizing: border-box;
border-right: 1px solid #bfbfbf;
}
.calendar-table-header-view {
background-color: #ffffff;
border: 0;
height: 29px;
}
.calendar-picker {
border: 1px solid #bfbfbf;
border-radius: 2px;
position: absolute;
padding: 10px;
background-color: white;
overflow: hidden;
cursor: default;
}
.calendar-header-view {
margin-bottom: 10px;
display: flex;
flex-flow: row;
}
.calendar-title {
align-self: flex-start;
flex: 1;
text-align: left;
}
.rtl .calendar-title {
text-align: right;
}
.month-popup-button {
font-size: 12px;
display: inline-block;
cursor: default;
height: 24px !important;
border: 0 !important;
font-weight: bold;
padding: 0;
}
.month-popup-button,
.month-popup-button:hover,
.month-popup-button:disabled {
background-color: transparent !important;
background-image: none !important;
box-shadow: none !important;
color: black;
}
.month-popup-button:disabled {
opacity: 0.7;
background-color: #FFFFFF;
color: rgba(16, 16, 16, 0.9);;
}
.month-popup-button:disabled polygon {
fill: rgba(16, 16, 16, 0.9) !important;
}
.month-button:hover {
background-color: rgba(0, 117, 255, 0.3);
border: 1px solid black !important;
}
.month-popup-button:focus {
outline: auto 1px -webkit-focus-ring-color !important;
}
.month-popup-button .disclosure-triangle {
margin: 0;
margin-inline-start: 4px;
margin-inline-end: 1px;
}
.month-popup-button .disclosure-triangle svg {
padding-bottom: 2px;
}
.calendar-navigation-button {
width: 28px;
height: 24px;
min-width: 0 !important;
padding: 0;
padding-left: 0 !important;
padding-right: 0 !important;
margin-inline-start: 4px !important;
background-color: #ffffff;
border: 1px solid transparent;
color: #101010;
text-align: center;
}
.calendar-navigation-button svg {
padding-top: 4px;
}
.calendar-navigation-button:hover {
background-color: rgba(0, 117, 255, 0.3);
border: 1px solid black !important;
}
.calendar-navigation-button:disabled {
background-color: #FFFFFF;
}
.calendar-navigation-button:disabled path {
fill: rgba(16, 16, 16, 0.3);
}
.year-list-view {
border: 0;
background-color: white;
position: absolute;
}
.year-list-cell {
box-sizing: border-box;
border: 0;
background-color: white;
overflow: hidden;
}
.year-list-cell .label {
height: 24px;
line-height: 24px;
padding-inline-start: 8px;
border-bottom: 1px solid #CECECE;
background-color: #EFEFEF;
margin-bottom: 1px;
}
.year-list-cell .month-chooser {
padding: 0;
}
.month-buttons-row {
display: flex;
}
.month-button {
flex: 1;
height: 32px;
line-height: 32px;
padding: 0 !important;
margin: 0 !important;
background-image: none !important;
background-color: #ffffff;
box-shadow: none !important;
text-align: center;
border: 1px solid transparent !important;
border-radius: 2px;
color: #101010;
}
.month-button.highlighted {
background-color: #e5ecf8;
}
.scrubby-scroll-bar {
width: 14px;
height: 60px;
background-color: white;
border: 0;
position: absolute;
top: 0;
}
.scrubby-scroll-thumb {
width: 4px;
margin: 2px;
height: 30px;
background-color: #d8d8d8;
position: absolute;
left: 0;
top: 0;
}
.month-popup-view {
position: absolute;
top: 0;
right: 0;
bottom: 0;
left: 0;
}
.year-list-view .scrubby-scroll-bar {
right: 0;
}
.rtl .year-list-view .scrubby-scroll-bar {
left: 0;
right: auto;
border-left-width: 0;
border-right: 1px solid #bfbfbf;
}
.year-month-button {
width: 24px;
height: 24px;
min-width: 0;
padding: 0;
}
.month-popup-button:focus,
.year-list-view:focus,
.calendar-table-view:focus {
border-color: rgb(77, 144, 254) !important;
outline: none;
}
.preparing button:focus,
.preparing .year-list-view:focus,
.preparing .calendar-table-view:focus {
}
:not(.week-picker) > .calendar-table-view > .scroll-view > .scroll-view-content
> .calendar-row-cell > .day-cell:not(.selected):hover {
background-color: rgba(0, 117, 255, 0.3);
border: 1px solid black !important;
}
.calendar-row-cell:hover .week-number-cell:not(.selected):not(.disabled),
.week-picker .calendar-row-cell:not(.week-starts-on-sunday):hover
.day-cell:not(.selected):not(.disabled),
.week-picker .calendar-row-cell.week-starts-on-sunday:hover
.day-cell:not(.selected):not(.disabled):not(:nth-child(2)),
.week-picker .calendar-row-cell.week-starts-on-sunday:hover + .calendar-row-cell
.day-cell:not(.selected):not(.disabled):nth-child(2) {
background-color: rgba(0, 117, 255, 0.3);
border: 1px solid black !important;
}
.calendar-table-view:focus .day-cell.selected,
.year-list-view:focus .month-button.selected,
.calendar-table-view:focus .week-number-cell.selected {
outline: solid 2px -webkit-focus-ring-color;
outline-offset: -2px;
}
.clear-button, .today-button {
background-color: #ffffff;
border: 1px solid transparent;
bottom: 12px;
color: #0078D4;
font-size: 12px;
height: 20px;
padding: 4px 0 4px 0;
position: absolute;
text-align: center;
width: auto;
}
.clear-button {
left: 20px;
margin-inline-end: 4px !important;
}
.today-button {
right: 20px;
}
.clear-button:hover,
.today-button:hover {
background-color: rgba(0, 117, 255, 0.3);
border: 1px solid black !important;
}
.today-button:disabled {
background-color: #FFFFFF;
color: rgba(16, 16, 16, 0.3);
}
.datetimelocal-picker .calendar-picker {
border: 0;
border-right: 1px solid #CECECE;
}
.datetimelocal-picker .time-picker {
border: 0;
height: 254px;
position: absolute;
right: 3px;
top: 12px;
}
.time-picker {
background: #FFFFFF;
border: 1px solid #bfbfbf;
display: flex;
flex-direction: column;
height: 258px;
}
.time-columns {
display: flex;
flex-direction: row;
height: 252px;
margin: 1px;
}
.time-column {
display: flex;
flex-direction: column;
height: 100%;
list-style-type: none;
margin: 2px;
outline: none;
overflow: scroll;
padding: 0;
position: relative;
width: 52px;
scrollbar-width: none;
}
.time-cell {
border: 2px solid transparent;
border-radius: 2px;
color: #101010;
font-size: 14px;
height: 36px;
line-height: 32px;
position: relative;
text-align: center;
width: 52px;
box-sizing: border-box;
}
.time-cell:hover {
background-color: rgba(0, 117, 255, 0.3);
}
.time-cell.selected {
background-color: #0075FF;
color: #FFFFFF;
font-weight: bold;
}
.time-column:focus .time-cell.selected {
border-color: #101010;
}
.calendar-navigation-button:hover {
background-color: #e5e5e5;
}
.month-button:hover {
background-color: #E5E5E5;
}
:not(.week-picker) > .calendar-table-view > .scroll-view > .scroll-view-content
> .calendar-row-cell > .day-cell:not(.selected):hover {
background-color: #E5E5E5;
}
.calendar-row-cell:hover .week-number-cell:not(.selected):not(.disabled),
.week-picker .calendar-row-cell:not(.week-starts-on-sunday):hover
.day-cell:not(.selected):not(.disabled),
.week-picker .calendar-row-cell.week-starts-on-sunday:hover
.day-cell:not(.selected):not(.disabled):not(:nth-child(2)),
.week-picker .calendar-row-cell.week-starts-on-sunday:hover + .calendar-row-cell
.day-cell:not(.selected):not(.disabled):nth-child(2) {
background-color: #E5E5E5;
}
.day-cell.selected,
.month-button.selected,
.week-number-cell.selected {
background-color: #CECECE;
color: #101010;
}
.day-cell.today,
.month-button.today {
background-color: #6E6E6E;
border-color: transparent !important;
color: #FFFFFF;
font-weight: bold;
}
.clear-button:hover,
.today-button:hover {
background-color: #e5e5e5;
}
.time-cell:hover {
background: #E5E5E5;
}
.time-cell.selected {
background-color: #CECECE;
color: #101010;
font-weight: bold;
}
.time-column:focus .time-cell.selected {
border-color: #101010;
}
.calendar-table-view.focused .day-cell.selected,.calendar-table-view.focused .week-number-cell.selected,.year-list-view.focused .month-button.selected{outline:solid 2px #101010;outline-offset:-2px}
.time-column.focused .time-cell.selected{border-color:#101010}
.week-number-cell{box-shadow:none}
.week-separator{position:absolute;background-color:#bfbfbf}"#;
