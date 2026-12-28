//! An `<input>`'s `pattern` (HTML §4.10.5.3.6): whether its whole value matches a regular expression of JavaScript's
//! (the `v` flag's syntax), for `:valid` and `:invalid`. Each state the expression may be in is followed at once
//! (Thompson): the time is the expression's length by the value's, whatever a page writes.

use std::iter::Peekable;
use std::str::Chars;

/// The longest program an expression makes, its counts (`{2,8}`) written out.
const LONGEST: usize = 4096;
/// The deepest groups nest.
const DEEPEST: usize = 32;
/// The most states looked at for one value.
const MOST_WORK: usize = 1 << 20;

#[derive(Clone)]
enum Step {
    /// One character of these, or none of these.
    One(bool, Vec<(char, char)>),
    Either(usize, usize),
    To(usize),
    /// The value's start, its end, a word's edge or anywhere but one.
    Start,
    End,
    Edge(bool),
    /// What follows here matches this program, or does not.
    Ahead(bool, Vec<Step>),
    Done,
}

/// Why an expression is not followed: it is no expression (every value then matches), or it is not known here.
enum Not {
    Valid,
    Known,
}

/// Whether the whole of `value` matches `pattern`; None when this is not known here (a look behind, a reference back).
pub fn matches(pattern: &str, value: &str) -> Option<bool> {
    let mut reading = Reading { rest: pattern.chars().peekable(), program: Vec::new() };
    let program = match reading.alternatives(0).and_then(|()| if reading.rest.peek().is_none() { Ok(()) } else { Err(Not::Valid) }) {
        Ok(()) => reading.program,
        Err(Not::Valid) => return Some(true),
        Err(Not::Known) => return None,
    };
    let value: Vec<char> = value.chars().collect();
    let mut left = MOST_WORK;
    let found = run(&program, &value, 0, true, &mut left);
    (left > 0).then_some(found)
}

/// Whether `program` matches `value` from `at`, to its end (`whole`) or not.
fn run(program: &[Step], value: &[char], at: usize, whole: bool, left: &mut usize) -> bool {
    let mut now = Vec::new();
    follow(program, value, at, 0, &mut now, &mut vec![false; program.len() + 1], left);
    for i in at..=value.len() {
        if now.contains(&program.len()) && (!whole || i == value.len()) {
            return true;
        }
        let Some(&c) = value.get(i) else { break };
        // (What is cleared for each character counts too.)
        *left = left.saturating_sub(1 + program.len() / 16);
        if *left == 0 {
            return false;
        }
        let (mut next, mut seen) = (Vec::new(), vec![false; program.len() + 1]);
        for &state in &now {
            if let Some(Step::One(is, of)) = program.get(state)
                && of.iter().any(|&(a, b)| (a..=b).contains(&c)) == *is
            {
                follow(program, value, i + 1, state + 1, &mut next, &mut seen, left);
            }
        }
        if next.is_empty() {
            return false;
        }
        now = next;
    }
    false
}

/// The states reached from `state` without a character.
fn follow(program: &[Step], value: &[char], at: usize, state: usize, into: &mut Vec<usize>, seen: &mut [bool], left: &mut usize) {
    let word = |i: Option<usize>| i.and_then(|i| value.get(i)).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_');
    let mut stack = vec![state];
    while let Some(state) = stack.pop() {
        if std::mem::replace(&mut seen[state], true) || *left == 0 {
            continue;
        }
        *left -= 1;
        let goes = match program.get(state) {
            None | Some(Step::One(..) | Step::Done) => {
                into.push(if matches!(program.get(state), Some(Step::Done)) { program.len() } else { state });
                false
            }
            Some(&Step::Either(a, b)) => {
                stack.extend([a, b]);
                false
            }
            Some(&Step::To(a)) => {
                stack.push(a);
                false
            }
            Some(Step::Start) => at == 0,
            Some(Step::End) => at == value.len(),
            Some(&Step::Edge(is)) => (word(at.checked_sub(1)) != word(Some(at))) == is,
            Some(Step::Ahead(is, inside)) => run(inside, value, at, false, left) == *is,
        };
        if goes {
            stack.push(state + 1);
        }
    }
}

struct Reading<'a> {
    rest: Peekable<Chars<'a>>,
    program: Vec<Step>,
}

impl Reading<'_> {
    fn push(&mut self, step: Step) -> Result<(), Not> {
        if self.program.len() >= LONGEST {
            return Err(Not::Known);
        }
        self.program.push(step);
        Ok(())
    }

    /// `a|b|c`, up to a `)` or the end.
    fn alternatives(&mut self, depth: usize) -> Result<(), Not> {
        if depth > DEEPEST {
            return Err(Not::Known);
        }
        let mut ends = Vec::new();
        loop {
            let start = self.program.len();
            self.push(Step::Either(start + 1, 0))?;
            while self.rest.peek().is_some_and(|c| !matches!(c, '|' | ')')) {
                self.term(depth)?;
            }
            if self.rest.peek() != Some(&'|') {
                self.program[start] = Step::To(start + 1);
                break;
            }
            self.rest.next();
            ends.push(self.program.len());
            self.push(Step::Done)?;
            self.program[start] = Step::Either(start + 1, self.program.len());
        }
        let end = self.program.len();
        for at in ends {
            self.program[at] = Step::To(end);
        }
        Ok(())
    }

    /// One atom and how many of it.
    fn term(&mut self, depth: usize) -> Result<(), Not> {
        let start = self.program.len();
        let repeats = self.atom(depth)?;
        if !repeats && matches!(self.rest.peek(), Some('*' | '+' | '?' | '{')) {
            return Err(Not::Valid);
        }
        let (least, most) = match self.rest.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                let mut text = String::new();
                self.rest.next();
                while let Some(c) = self.rest.next().filter(|c| *c != '}') {
                    text.push(c);
                }
                let (least, most) = text.split_once(',').unwrap_or((&text, &text));
                let count = |n: &str| if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) { Err(Not::Valid) } else { n.parse::<usize>().map_err(|_| Not::Known) };
                let counts = (count(least)?, if most.is_empty() { None } else { Some(count(most)?) });
                if counts.1.is_some_and(|most| most < counts.0) {
                    return Err(Not::Valid);
                }
                return self.repeated(start, counts);
            }
            _ => return Ok(()),
        };
        self.rest.next();
        self.repeated(start, (least, most))
    }

    /// What was read from `start` on, as many times.
    fn repeated(&mut self, start: usize, (least, most): (usize, Option<usize>)) -> Result<(), Not> {
        // (As few as may be: the same values.)
        self.rest.next_if_eq(&'?');
        let one = self.program.split_off(start);
        let again = |program: &mut Vec<Step>| {
            if program.len() + one.len() >= LONGEST {
                return Err(Not::Known);
            }
            let by = program.len() - start;
            program.extend(one.iter().map(|step| match *step {
                Step::Either(a, b) => Step::Either(a + by, b + by),
                Step::To(a) => Step::To(a + by),
                ref other => other.clone(),
            }));
            Ok(())
        };
        for _ in 0..least {
            again(&mut self.program)?;
        }
        match most {
            None => {
                let choice = self.program.len();
                self.push(Step::Done)?;
                again(&mut self.program)?;
                self.push(Step::To(choice))?;
                self.program[choice] = Step::Either(choice + 1, self.program.len());
            }
            Some(most) => {
                let mut choices = Vec::new();
                for _ in least..most {
                    choices.push(self.program.len());
                    self.push(Step::Done)?;
                    again(&mut self.program)?;
                }
                let end = self.program.len();
                for at in choices {
                    self.program[at] = Step::Either(at + 1, end);
                }
            }
        }
        Ok(())
    }

    /// One atom; whether it may be repeated.
    fn atom(&mut self, depth: usize) -> Result<bool, Not> {
        let Some(c) = self.rest.next() else { return Err(Not::Valid) };
        match c {
            '^' => self.push(Step::Start).map(|()| false),
            '$' => self.push(Step::End).map(|()| false),
            '.' => self.push(Step::One(false, vec![('\n', '\n'), ('\r', '\r'), ('\u{2028}', '\u{2029}')])).map(|()| true),
            '(' => {
                let mut ahead = None;
                if self.rest.next_if_eq(&'?').is_some() {
                    match self.rest.next() {
                        Some(':') => {}
                        Some('=') => ahead = Some(true),
                        Some('!') => ahead = Some(false),
                        Some('<') if !matches!(self.rest.peek(), Some('=' | '!')) => while self.rest.next().ok_or(Not::Valid)? != '>' {},
                        _ => return Err(Not::Known),
                    }
                }
                let before = ahead.map(|_| std::mem::take(&mut self.program));
                self.alternatives(depth + 1)?;
                if self.rest.next() != Some(')') {
                    return Err(Not::Valid);
                }
                if let (Some(is), Some(before)) = (ahead, before) {
                    let mut inside = std::mem::replace(&mut self.program, before);
                    inside.push(Step::Done);
                    self.push(Step::Ahead(is, inside))?;
                }
                Ok(ahead.is_none())
            }
            '[' => {
                let of = self.set(depth)?;
                self.push(Step::One(true, of)).map(|()| true)
            }
            '\\' => {
                if let Some(edge) = self.rest.next_if(|c| matches!(c, 'b' | 'B')) {
                    return self.push(Step::Edge(edge == 'b')).map(|()| false);
                }
                let mut of = Vec::new();
                let c = self.escaped(&mut of, false)?;
                of.extend(c.map(|c| (c, c)));
                self.push(Step::One(true, of)).map(|()| true)
            }
            '*' | '+' | '?' | '{' | '}' | ']' => Err(Not::Valid),
            c => self.push(Step::One(true, vec![(c, c)])).map(|()| true),
        }
    }

    /// What follows a `[`: the characters of the set, in order. One of several (`[a-z_]`), or, of the `v` flag, a set less
    /// others (`[\w--[aeiou]]`) or what sets have in common (`[\w&&[^_]]`).
    fn set(&mut self, depth: usize) -> Result<Vec<(char, char)>, Not> {
        if depth > DEEPEST {
            return Err(Not::Known);
        }
        let is = self.rest.next_if_eq(&'^').is_none();
        // (`first`: only one thing before, which is no range: what others may be taken from.)
        let (mut all, mut by, mut first) = (Vec::new(), None, None);
        loop {
            let mut next = self.rest.next().ok_or(Not::Valid)?;
            if next == ']' {
                break;
            }
            if matches!(next, '-' | '&') && self.rest.next_if_eq(&next).is_some() {
                if first != Some(true) || by.is_some_and(|by| by != next) {
                    return Err(Not::Valid);
                }
                by = Some(next);
                next = self.rest.next().filter(|c| !matches!(c, ']' | '-' | '&')).ok_or(Not::Valid)?;
            } else if by.is_some() {
                return Err(Not::Valid);
            }
            let mut of = Vec::new();
            let from = match next {
                // (Those must be escaped there, and two of a kind are kept for later.)
                '(' | ')' | '{' | '}' | '/' | '-' | '|' => return Err(Not::Valid),
                '[' => {
                    of = self.set(depth + 1)?;
                    None
                }
                '\\' => self.escaped(&mut of, true)?,
                c if c.is_ascii_punctuation() && !matches!(c, '"' | '\'' | '_') && self.rest.peek() == Some(&c) => return Err(Not::Valid),
                c => Some(c),
            };
            let range = self.rest.peek() == Some(&'-') && self.rest.clone().nth(1) != Some('-');
            if range {
                self.rest.next();
                let to = match self.rest.next().ok_or(Not::Valid)? {
                    '\\' => self.escaped(&mut Vec::new(), true)?,
                    ']' | '-' | '[' => return Err(Not::Valid),
                    c => Some(c),
                };
                let (Some(from), Some(to)) = (from, to) else { return Err(Not::Valid) };
                if from > to || by.is_some() {
                    return Err(Not::Valid);
                }
                of.push((from, to));
            } else {
                of.extend(from.map(|c| (c, c)));
            }
            let of = in_order(of);
            match by {
                None => {
                    all.extend(of);
                    first = Some(first.is_none() && !range);
                }
                // (What is in both: all but what is out of one or the other.)
                Some(by) => all = others(&in_order([others(&in_order(all)), if by == '-' { of } else { others(&of) }].concat())),
            }
        }
        let all = in_order(all);
        Ok(if is { all } else { others(&all) })
    }

    /// What follows a `\`: one character, or a class of them added to `of`.
    fn escaped(&mut self, of: &mut Vec<(char, char)>, in_class: bool) -> Result<Option<char>, Not> {
        const DIGITS: &[(char, char)] = &[('0', '9')];
        const WORDS: &[(char, char)] = &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
        const SPACES: &[(char, char)] = &[
            ('\t', '\r'), (' ', ' '), ('\u{a0}', '\u{a0}'), ('\u{1680}', '\u{1680}'), ('\u{2000}', '\u{200a}'),
            ('\u{2028}', '\u{2029}'), ('\u{202f}', '\u{202f}'), ('\u{205f}', '\u{205f}'), ('\u{3000}', '\u{3000}'), ('\u{feff}', '\u{feff}'),
        ];
        Ok(Some(match self.rest.next().ok_or(Not::Valid)? {
            'd' => return { of.extend(DIGITS); Ok(None) },
            'w' => return { of.extend(WORDS); Ok(None) },
            's' => return { of.extend(SPACES); Ok(None) },
            'D' => return { of.extend(others(DIGITS)); Ok(None) },
            'W' => return { of.extend(others(WORDS)); Ok(None) },
            'S' => return { of.extend(others(SPACES)); Ok(None) },
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            'v' => '\u{b}',
            'f' => '\u{c}',
            '0' => '\0',
            kind @ ('x' | 'u') => {
                let mut digits = String::new();
                if kind == 'u' && self.rest.next_if_eq(&'{').is_some() {
                    while let Some(c) = self.rest.next().filter(|c| *c != '}') {
                        digits.push(c);
                    }
                } else {
                    for _ in 0..if kind == 'x' { 2 } else { 4 } {
                        digits.push(self.rest.next().ok_or(Not::Valid)?);
                    }
                }
                u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).ok_or(Not::Known)?
            }
            c if c.is_ascii_alphanumeric() => return Err(if matches!(c, '1'..='9' | 'p' | 'P' | 'k' | 'q' | 'c') { Not::Known } else { Not::Valid }),
            c if c.is_ascii_punctuation() && (in_class || !matches!(c, '-' | '&' | '!' | '#' | '%' | ',' | ':' | ';' | '<' | '=' | '>' | '@' | '`' | '~' | '"' | '\'' | '_')) => c,
            _ => return Err(Not::Valid),
        }))
    }
}

/// Ranges of characters in order, none over another.
fn in_order(mut all: Vec<(char, char)>) -> Vec<(char, char)> {
    all.sort_unstable();
    all.dedup_by(|next, kept| {
        let within = next.0 <= kept.1;
        kept.1 = kept.1.max(if within { next.1 } else { kept.1 });
        within
    });
    all
}

/// Every other character than `all`'s, which are in order.
fn others(all: &[(char, char)]) -> Vec<(char, char)> {
    let mut from = Some('\0');
    let mut out = Vec::new();
    for &(a, b) in all {
        out.extend(from.filter(|&from| from < a).zip(('\0'..a).next_back()));
        from = (b..=char::MAX).nth(1);
    }
    out.extend(from.map(|from| (from, char::MAX)));
    out
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_whole_value_matches_as_in_chromium() {
        for (pattern, value, expected) in [
            ("[0-9]+", "ab", false), ("[0-9]+", "12", true), ("[0-9]+", "12a", false), ("[A-Z]{2,3}", "ABC", true), ("[A-Z]{2,3}", "ABCD", false),
            ("a|bc", "bc", true), ("a|bc", "ac", false), (r"\d{5}(-\d{4})?", "12345-6789", true), (r"\d{5}(-\d{4})?", "12345-67", false),
            (r"(?=.*\d)(?=.*[a-z]).{8,}", "abcdefg1", true), (r"(?=.*\d)(?=.*[a-z]).{8,}", "abcdefgh", false), ("(?!admin).*", "admin1", false),
            (r"\w+\s\S+", "ab é", true), (r"[^\s]+", "a b", false), ("", "", true), ("", "x", false), ("(a*)*", "aaaaaaaaaaaaaaaaaaaaaaaaaaab", false),
            (r"\bab\b", "ab", true), ("a.c", "a\nc", false), (r"[\u0041-\u{43}]", "B", true), ("(ab)+", "ababab", true), ("a?", "", true),
            // (No expression: everything matches. With `v`, a `-` or a `(` of a class is escaped.)
            ("[a", "zz", true), ("a**", "zz", true), (r"[\w.-]+", "é é", true),
            // (Sets less others and what sets have in common, of the `v` flag.)
            (r"[\w--[a]]+", "a", false), (r"[\w--[a]]+", "bcd", true), (r"[[a-z]--[aeiou]--y]+", "why", false), (r"[[a-z]--[aeiou]--y]+", "wh", true),
            (r"[[a-z]&&[^aeiou]]+", "bcd", true), (r"[[a-z]&&[^aeiou]]+", "bad", false), (r"[^\w&&\D]+", "12", true), (r"[^\w&&\D]+", "1a", false),
            ("[[ab]c]+", "abc", true), ("[a-z&&b]", "9 9", true), ("[ab--a]", "9 9", true), (r"[\w--a-c]", "9 9", true), ("[__]", "a", false), ("[&]", "&", true),
        ] {
            assert_eq!(matches(pattern, value), Some(expected), "{pattern} of {value}");
        }
        // (Nested as a page may write them to have it take for ever.)
        let deep = format!("{}a*{}", "(".repeat(30), ")*".repeat(30));
        assert_eq!([matches(&deep, "aab"), matches(&deep, &"a".repeat(5000))], [Some(false), Some(true)]);
        for pattern in ["(?<=a)b", r"(a)\1", r"\p{L}", "(a{1000}){1000}"] {
            assert_eq!(matches(pattern, "a"), None, "{pattern}");
        }
    }
}
