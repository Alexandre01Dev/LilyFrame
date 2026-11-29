//! A script's source as Latin-1, for V8 to keep it one byte a character.
//!
//! V8 stores a source holding a single character above U+00FF as a two-byte string: VsCompiled's workbench bundle,
//! 29.5 million characters of which 1631 are box-drawing characters in comments, took 59 MB of the page's heap instead of
//! 29.5 MB, for as long as the page lives (V8 keeps a script's source for lazy compilation and `Function.toString`).
//! Written as `\uXXXX` escapes where an escape means the same as the character, those characters leave the source
//! Latin-1, and V8 keeps it one byte a character.
//!
//! Where an escape means the same: in a comment; in a string literal; in a regular expression literal (an escape matches
//! the character, with or without the `u` flag; astral characters as their two surrogates, which is what they are without
//! it and what a pair of escapes is read as with it); in a template literal that has no tag (its cooked text is the same,
//! only the raw text a tag could read differs); in an identifier (`\uXXXX` names the same binding, for a letter or digit
//! of the Basic Multilingual Plane). An identity escape (a backslash before the character in a string, a template or a
//! regular expression) becomes the escape alone. Anywhere else, or for what an escape cannot stand for (a line terminator
//! U+2028/U+2029 outside a string literal: it ends a line comment and counts as a line break for semicolon insertion;
//! Unicode spaces between tokens; a tagged template, whose raw text would change), the source is left as it is.
//!
//! The scan is a JavaScript lexer reduced to what tells those places apart: comments, strings, templates and their
//! substitutions, regular expressions (after a token that cannot end an expression, as engines decide). What it cannot
//! tell (a regular expression after `)` or `}` in rare constructs) errs on the side of escaping where the meaning is still
//! the same (a string, a comment) or of leaving the source as it is. A source that is Latin-1 already, or not UTF-8, is
//! left to V8 as it is (`None`).
//!
//! What a page can tell: `Function.prototype.toString` shows a function's escapes where its source had the characters,
//! and a column in an error's stack counts, before it on its line, each escape's length (6, or 12 for a pair) instead
//! of one. Lines are the same. `LFJS_ESCAPE_SOURCES=0` gives V8 the sources as they are.

/// The source as Latin-1 bytes (one byte a character, U+0000 to U+00FF) with its characters above U+00FF escaped, when it
/// has any and every one of them can be; None otherwise (V8 is given the UTF-8 source as before).
///
/// Two passes: the lexer reads the bytes (a table tells it which matter in each state) and notes only where a character
/// above U+007F is and what becomes of it; the output is the source copied between those places. VsCompiled's workbench
/// bundle (29.5 MB): about 55 ms on this Mac, once per source: the code cache spares V8 the compile, not this pass.
pub fn escaped(src: &[u8]) -> Option<Vec<u8>> {
    // A character above U+00FF starts with a byte from 0xC4 up: without one, V8 makes it a one-byte string already.
    if !src.chunks(4096).any(|c| c.iter().fold(false, |m, &b| m | (b >= 0xC4))) {
        return None;
    }
    let text = std::str::from_utf8(src).ok()?;
    let marks = scan(text.as_bytes())?;
    let mut out = Vec::with_capacity(src.len() + 6 * marks.len());
    let mut from = 0;
    for m in marks {
        out.extend_from_slice(&src[from..m.at]);
        let c = text[m.char_at..].chars().next()?;
        if (c as u32) > 0xFF {
            escape(&mut out, c as u32);
        } else {
            out.push(c as u32 as u8);
        }
        from = m.char_at + c.len_utf8();
    }
    out.extend_from_slice(&src[from..]);
    Some(out)
}

/// A character above U+007F: written from `at` (its own byte, or the backslash before it for an identity escape, which is
/// dropped) as one Latin-1 byte, or as its escape above U+00FF.
struct Mark {
    at: usize,
    char_at: usize,
}

/// What a byte is to the lexer between tokens.
const WORD: u8 = 1; // a letter, a digit, `_`, `$`, `#`, `\` (an identifier's escape)
const SPACE: u8 = 2;
const OPEN: u8 = 3; // a punctuator after which an expression starts: a `/` is a regular expression
const CLOSE: u8 = 4; // `)`, `]`, `.`: after them a `/` divides
const SPECIAL: u8 = 5; // `/`, quotes, backtick, braces, and every byte above 0x7F

const CODE: [u8; 256] = {
    let mut t = [OPEN; 256];
    let mut b = 0;
    while b < 256 {
        let c = b as u8;
        t[b] = if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c == b'#' || c == b'\\' {
            WORD
        } else if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' || c == 0x0B || c == 0x0C {
            SPACE
        } else if c == b')' || c == b']' || c == b'.' {
            CLOSE
        } else if c == b'/' || c == b'\'' || c == b'"' || c == b'`' || c == b'{' || c == b'}' || c >= 0x80 {
            SPECIAL
        } else {
            OPEN
        };
        b += 1;
    }
    t
};

/// The bytes that end a run in a state other than code: a byte above 0x7F always, and these.
const fn stops(list: &[u8]) -> [bool; 256] {
    let mut t = [false; 256];
    let mut b = 0x80;
    while b < 256 {
        t[b] = true;
        b += 1;
    }
    let mut k = 0;
    while k < list.len() {
        t[list[k] as usize] = true;
        k += 1;
    }
    t
}
const LINE_STOPS: [bool; 256] = stops(b"\n\r");
const BLOCK_STOPS: [bool; 256] = stops(b"*");
const SINGLE_STOPS: [bool; 256] = stops(b"'\\\n\r");
const DOUBLE_STOPS: [bool; 256] = stops(b"\"\\\n\r");
const TEMPLATE_STOPS: [bool; 256] = stops(b"`\\$");
const REGEX_STOPS: [bool; 256] = stops(b"/\\[]\n\r");

/// Keywords after which an expression starts (a `/` there is a regular expression, a template has no tag).
fn before_expression(word: &[u8]) -> bool {
    matches!(
        word,
        b"return" | b"typeof" | b"instanceof" | b"in" | b"of" | b"new" | b"delete" | b"void" | b"throw" | b"case" | b"do"
            | b"else" | b"yield" | b"await"
    )
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Code,
    LineComment,
    BlockComment,
    Str(u8),
    /// Inside a template's text; whether it has a tag.
    Template { tagged: bool },
    /// Inside a regular expression's body; whether in a class (`[...]`, where `/` does not end it).
    Regex { class: bool },
}

/// What an opening brace was: a block or an object, or a template's substitution and whether that template has a tag.
#[derive(Clone, Copy)]
enum Brace {
    Block,
    Substitution { tagged: bool },
}

/// The places of the characters above U+007F and what becomes of them; None when one of them cannot be escaped.
fn scan(bytes: &[u8]) -> Option<Vec<Mark>> {
    let n = bytes.len();
    let mut marks = Vec::new();
    let mut braces: Vec<Brace> = Vec::new();
    // Whether a `/` in code starts a regular expression here (no expression ends just before it), and a backtick starts a
    // template without a tag.
    let mut regex_ok = true;
    let mut state = if bytes.starts_with(b"#!") { State::LineComment } else { State::Code };
    let mut i = 0;
    // The character at `i` (above U+007F): its value and length.
    let at = |i: usize| -> (u32, usize) {
        let b = bytes[i];
        let len = if b >= 0xF0 { 4 } else if b >= 0xE0 { 3 } else { 2 };
        let mut c = (b as u32) & (0x7F >> len);
        for k in 1..len {
            c = (c << 6) | (bytes[i + k] as u32 & 0x3F);
        }
        (c, len)
    };
    let terminator = |c: u32| c == 0x2028 || c == 0x2029;
    while i < n {
        match state {
            State::Code => {
                // Tokens that do not matter, quickly.
                while i < n {
                    match CODE[bytes[i] as usize] {
                        WORD => {
                            let start = i;
                            while i < n && CODE[bytes[i] as usize] == WORD {
                                i += 1;
                            }
                            // (A word glued to a letter above U+007F is no keyword.)
                            regex_ok = (start == 0 || bytes[start - 1] < 0x80) && before_expression(&bytes[start..i]);
                        }
                        SPACE => i += 1,
                        OPEN => {
                            regex_ok = true;
                            i += 1;
                        }
                        CLOSE => {
                            regex_ok = false;
                            i += 1;
                        }
                        _ => break,
                    }
                }
                if i >= n {
                    break;
                }
                let b = bytes[i];
                let next = bytes.get(i + 1).copied().unwrap_or(0);
                i += 1;
                match b {
                    b'/' if next == b'/' => {
                        i += 1;
                        state = State::LineComment;
                    }
                    b'/' if next == b'*' => {
                        i += 1;
                        state = State::BlockComment;
                    }
                    b'/' if regex_ok => state = State::Regex { class: false },
                    b'/' => regex_ok = true,
                    b'\'' | b'"' => state = State::Str(b),
                    b'`' => state = State::Template { tagged: !regex_ok },
                    b'{' => {
                        braces.push(Brace::Block);
                        regex_ok = true;
                    }
                    b'}' => match braces.pop() {
                        Some(Brace::Substitution { tagged }) => state = State::Template { tagged },
                        // After a block (a statement starts): a `/` is a regular expression.
                        _ => regex_ok = true,
                    },
                    _ => {
                        // Above U+007F between tokens: Latin-1 copied (a letter of an identifier, or U+00A0, a space);
                        // above U+00FF, a letter or digit of the Basic Multilingual Plane escaped in its identifier;
                        // anything else (a Unicode space, a line terminator, an astral character, which an identifier
                        // cannot hold as surrogate escapes) leaves the source as it is.
                        let (c, len) = at(i - 1);
                        let letter = char::from_u32(c).is_some_and(char::is_alphanumeric) || c == 0x200C || c == 0x200D;
                        if c > 0xFF && (c > 0xFFFF || !letter) {
                            return None;
                        }
                        marks.push(Mark { at: i - 1, char_at: i - 1 });
                        regex_ok = c == 0xA0 && regex_ok;
                        i += len - 1;
                    }
                }
            }
            State::LineComment => {
                while i < n && !LINE_STOPS[bytes[i] as usize] {
                    i += 1;
                }
                if i >= n {
                    break;
                }
                if bytes[i] < 0x80 {
                    state = State::Code;
                    i += 1;
                    continue;
                }
                let (c, len) = at(i);
                // A line terminator ends it: escaped, it would not.
                if terminator(c) {
                    return None;
                }
                marks.push(Mark { at: i, char_at: i });
                i += len;
            }
            State::BlockComment => {
                while i < n && !BLOCK_STOPS[bytes[i] as usize] {
                    i += 1;
                }
                if i >= n {
                    break;
                }
                if bytes[i] == b'*' {
                    i += 1;
                    if bytes.get(i) == Some(&b'/') {
                        i += 1;
                        state = State::Code;
                    }
                    continue;
                }
                let (c, len) = at(i);
                // A comment holding a line terminator is a line break for semicolon insertion.
                if terminator(c) {
                    return None;
                }
                marks.push(Mark { at: i, char_at: i });
                i += len;
            }
            State::Str(quote) => {
                let stops = if quote == b'\'' { &SINGLE_STOPS } else { &DOUBLE_STOPS };
                while i < n && !stops[bytes[i] as usize] {
                    i += 1;
                }
                if i >= n {
                    break;
                }
                let b = bytes[i];
                if b == b'\\' {
                    i = backslash(bytes, i, &mut marks, at)?;
                } else if b == quote {
                    state = State::Code;
                    regex_ok = false;
                    i += 1;
                } else if b == b'\n' || b == b'\r' {
                    // Not in a string after all (a string cannot hold a line break): taken up as code again.
                    state = State::Code;
                    regex_ok = true;
                    i += 1;
                } else {
                    // In a string literal a line terminator is a character like another.
                    let (_, len) = at(i);
                    marks.push(Mark { at: i, char_at: i });
                    i += len;
                }
            }
            State::Template { tagged } => {
                while i < n && !TEMPLATE_STOPS[bytes[i] as usize] {
                    i += 1;
                }
                if i >= n {
                    break;
                }
                let b = bytes[i];
                if b == b'\\' {
                    // A tag reads the raw text: a character above U+00FF there cannot be escaped (one above U+007F is
                    // copied as Latin-1, the same text).
                    if tagged {
                        if bytes.get(i + 1).is_some_and(|&b| b >= 0xC4) {
                            return None;
                        }
                        i += 2;
                        continue;
                    }
                    i = backslash(bytes, i, &mut marks, at)?;
                } else if b == b'`' {
                    state = State::Code;
                    regex_ok = false;
                    i += 1;
                } else if b == b'$' {
                    i += 1;
                    if bytes.get(i) == Some(&b'{') {
                        braces.push(Brace::Substitution { tagged });
                        regex_ok = true;
                        state = State::Code;
                        i += 1;
                    }
                } else {
                    let (c, len) = at(i);
                    if tagged && c > 0xFF {
                        return None;
                    }
                    marks.push(Mark { at: i, char_at: i });
                    i += len;
                }
            }
            State::Regex { class } => {
                while i < n && !REGEX_STOPS[bytes[i] as usize] {
                    i += 1;
                }
                if i >= n {
                    break;
                }
                let b = bytes[i];
                match b {
                    b'\\' => {
                        i = backslash(bytes, i, &mut marks, at)?;
                        continue;
                    }
                    b'[' => state = State::Regex { class: true },
                    b']' => state = State::Regex { class: false },
                    b'/' if !class => {
                        // Its flags, then code where an expression has ended.
                        i += 1;
                        while i < n && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        state = State::Code;
                        regex_ok = false;
                        continue;
                    }
                    b'/' => {}
                    b'\n' | b'\r' => {
                        // Not a regular expression after all (it cannot hold a line break): taken up as code.
                        state = State::Code;
                        regex_ok = true;
                    }
                    _ => {
                        let (c, len) = at(i);
                        if terminator(c) {
                            return None;
                        }
                        marks.push(Mark { at: i, char_at: i });
                        i += len;
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    Some(marks)
}

/// A backslash at `i` in a string, an untagged template or a regular expression, and what it escapes: kept, but an
/// identity escape of a character above U+00FF (`\→`, which means `→`) becomes that character's escape alone; one of a
/// Latin-1 character keeps its backslash. A line continuation by U+2028 or U+2029 leaves the source as it is. Gives the
/// index after them.
fn backslash(bytes: &[u8], i: usize, marks: &mut Vec<Mark>, at: impl Fn(usize) -> (u32, usize)) -> Option<usize> {
    let Some(&b) = bytes.get(i + 1) else { return Some(i + 1) };
    if b < 0x80 {
        return Some(i + 2);
    }
    let (c, len) = at(i + 1);
    if c == 0x2028 || c == 0x2029 {
        return None;
    }
    let from = if c > 0xFF { i } else { i + 1 };
    marks.push(Mark { at: from, char_at: i + 1 });
    Some(i + 1 + len)
}

/// `\uXXXX`, or the two surrogates' escapes for an astral character.
fn escape(out: &mut Vec<u8>, c: u32) {
    let mut unit = |u: u32| {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        out.extend_from_slice(b"\\u");
        for shift in [12, 8, 4, 0] {
            out.push(HEX[((u >> shift) & 0xF) as usize]);
        }
    };
    if c > 0xFFFF {
        let v = c - 0x10000;
        unit(0xD800 + (v >> 10));
        unit(0xDC00 + (v & 0x3FF));
    } else {
        unit(c);
    }
}

#[cfg(test)]
mod tests {
    use super::escaped;

    fn esc(src: &str) -> Option<String> {
        // Latin-1 bytes as the characters they are.
        escaped(src.as_bytes()).map(|b| b.iter().map(|&c| c as char).collect())
    }

    #[test]
    fn latin1_sources_are_left_to_v8() {
        assert_eq!(esc("let a = 'café'; // déjà vu"), None);
        assert_eq!(esc(""), None);
        assert_eq!(escaped(b"\xff\xfe not utf-8 \xc4"), None);
    }

    #[test]
    fn comments_strings_and_identifiers_are_escaped() {
        // VsCompiled's case: box drawing in a comment.
        assert_eq!(esc("/* ┌──┐ */ x = 1;").as_deref(), Some("/* \\u250C\\u2500\\u2500\\u2510 */ x = 1;"));
        assert_eq!(esc("x(); // a → b\ny();").as_deref(), Some("x(); // a \\u2192 b\ny();"));
        assert_eq!(esc("s = \"→é\" + '←';").as_deref(), Some("s = \"\\u2192\u{e9}\" + '\\u2190';"));
        assert_eq!(esc("let π2 = Ω;").as_deref(), Some("let \\u03C02 = \\u03A9;"));
        // An astral character in a string: its two surrogates.
        assert_eq!(esc("e = '😀';").as_deref(), Some("e = '\\uD83D\\uDE00';"));
        // Latin-1 next to it stays one byte, decoded.
        assert_eq!(escaped("'é→'".as_bytes()), Some(b"'\xe9\\u2192'".to_vec()));
    }

    #[test]
    fn an_identity_escape_becomes_the_escape_alone() {
        assert_eq!(esc(r"s = '\→';").as_deref(), Some(r"s = '\u2192';"));
        // An escaped backslash before it is not an identity escape.
        assert_eq!(esc(r"s = '\\→';").as_deref(), Some(r"s = '\\\u2192';"));
        assert_eq!(esc(r"r = /\→/;").as_deref(), Some(r"r = /\u2192/;"));
    }

    #[test]
    fn regular_expressions_are_told_from_division() {
        assert_eq!(esc("r = /[→/]+/g.test(s);").as_deref(), Some("r = /[\\u2192/]+/g.test(s);"));
        assert_eq!(esc("if (x) {} /→/.test(s)").as_deref(), Some("if (x) {} /\\u2192/.test(s)"));
        assert_eq!(esc("return /→/").as_deref(), Some("return /\\u2192/"));
        // A division, then a string: the string's character escaped, the quote in it not taken for code.
        assert_eq!(esc("a = b / c / d; s = '→';").as_deref(), Some("a = b / c / d; s = '\\u2192';"));
        // A comment after a division.
        assert_eq!(esc("a = b /* ─ */ / c;").as_deref(), Some("a = b /* \\u2500 */ / c;"));
    }

    #[test]
    fn templates_without_a_tag_are_escaped_and_tagged_ones_left_alone() {
        assert_eq!(esc("t = `→ ${a + `←`} ─`;").as_deref(), Some("t = `\\u2192 ${a + `\\u2190`} \\u2500`;"));
        assert_eq!(esc("return `→`").as_deref(), Some("return `\\u2192`"));
        // A tag reads the raw text: left as it is.
        assert_eq!(esc("t = String.raw`→`;"), None);
        assert_eq!(esc("t = html`<b>→</b>`;"), None);
        // A tagged template without one, then an untagged one with one: escaped.
        assert_eq!(esc("t = tag`x${y}`; u = `→`;").as_deref(), Some("t = tag`x${y}`; u = `\\u2192`;"));
        // A substitution holding an object: its braces do not end the substitution.
        assert_eq!(esc("t = `${ {a: 1}.a } →`;").as_deref(), Some("t = `${ {a: 1}.a } \\u2192`;"));
        // A tagged template's escape of a character above U+00FF: left alone.
        assert_eq!(esc(r"t = tag`\→`;"), None);
    }

    #[test]
    fn what_an_escape_cannot_stand_for_leaves_the_source_alone() {
        // A line terminator ends a line comment; in a block comment it is a line break for semicolon insertion.
        assert_eq!(esc("x // a\u{2028}y"), None);
        assert_eq!(esc("return /*\u{2028}*/ x"), None);
        // A Unicode space between tokens.
        assert_eq!(esc("let\u{3000}a = 1;"), None);
        assert_eq!(esc("\u{feff}let a = '→';"), None);
        // An astral letter in an identifier (surrogate escapes cannot name it).
        assert_eq!(esc("let 𝑥 = 1;"), None);
        // A line continuation by U+2028.
        assert_eq!(esc("s = 'a\\\u{2028}b';"), None);
        // In a string literal it is a character like another.
        assert_eq!(esc("s = 'a\u{2028}b';").as_deref(), Some("s = 'a\\u2028b';"));
    }

    #[test]
    fn a_hashbang_is_a_comment() {
        assert_eq!(esc("#!/usr/bin/env node →\nx = 1;").as_deref(), Some("#!/usr/bin/env node \\u2192\nx = 1;"));
    }

    /// The output is always Latin-1 bytes with the same text outside the escapes, and an escaped source decodes back to
    /// the original wherever escapes were made (checked by undoing them).
    #[test]
    fn undoing_the_escapes_gives_the_source_back() {
        let sources = [
            "/* ─ */ a = '→' + `${b}←` + /[→]/.source; // ┐\nlet Ω = 1;",
            "x = y / 2 / z; /* — */ s = \"\\\"→\";",
            "f(`a${`b${'→'}`}c`);",
        ];
        for src in sources {
            let out = escaped(src.as_bytes()).expect(src);
            let text: String = out.iter().map(|&c| c as char).collect();
            let mut back = String::new();
            let mut rest = text.as_str();
            while let Some(p) = rest.find("\\u") {
                back.push_str(&rest[..p]);
                let hex = &rest[p + 2..p + 6];
                let unit = u32::from_str_radix(hex, 16).unwrap();
                back.push(char::from_u32(unit).unwrap());
                rest = &rest[p + 6..];
            }
            back.push_str(rest);
            assert_eq!(back, src);
        }
    }

    /// How long a real bundle takes (LATIN1_BENCH=<file.js>, run on demand: `cargo test --release latin1 -- --ignored
    /// --nocapture`). VsCompiled's workbench (29.5 MB): see docs/froglight.md, Memory.
    #[test]
    #[ignore]
    fn bench_a_bundle() {
        let Ok(path) = std::env::var("LATIN1_BENCH") else { return };
        let src = std::fs::read(&path).unwrap();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let out = escaped(&src);
            println!("{path}: {} bytes -> {:?} in {:?}", src.len(), out.as_ref().map(Vec::len), start.elapsed());
        }
    }
}
