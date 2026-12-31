// A script made lighter for the library that carries it, before it is embedded (build.rs, and the tests).

/// A script without its comments, its indents and its empty lines: the same program (`tests::a_lighter_script_is_the_same_program`).
/// What is in a string, a template or a regular expression is left as it is, and so is each end of a line of code, which may end
/// a statement. (The DOM's script was a quarter comments and indents: 524 of 2,059 KB, read again by each page.)
pub fn lighter(source: &str) -> String {
    let b = source.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    // The braces open in each template's `${`: at none, a `}` goes back to its text.
    let mut held: Vec<u32> = Vec::new();
    let mut i = 0;
    let text = |out: &mut Vec<u8>, i: &mut usize| {
        // A template's text, up to its end (false) or a `${` (true).
        while *i < b.len() {
            let c = b[*i];
            out.push(c);
            *i += 1;
            match c {
                b'\\' => {
                    out.push(b[*i]);
                    *i += 1;
                }
                b'`' => return false,
                b'$' if b.get(*i) == Some(&b'{') => {
                    out.push(b'{');
                    *i += 1;
                    return true;
                }
                _ => {}
            }
        }
        false
    };
    while i < b.len() {
        let c = b[i];
        let starts = matches!(out.last(), None | Some(b'\n'));
        match c {
            b' ' | b'\t' | b'\r' if starts => i += 1,
            b'\n' => {
                ends_line(&mut out);
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let end = source[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
                // (One that goes over lines ends a line, as the parser has it: read again as that end.)
                if b[i..end].contains(&b'\n') {
                    ends_line(&mut out);
                } else if !starts {
                    out.push(b' ');
                }
                i = end;
            }
            b'/' if starts_regex(&out) => {
                let mut class = false;
                out.push(c);
                i += 1;
                while i < b.len() {
                    let c = b[i];
                    out.push(c);
                    i += 1;
                    match c {
                        b'\\' => {
                            out.push(b[i]);
                            i += 1;
                        }
                        b'[' => class = true,
                        b']' => class = false,
                        b'/' if !class => break,
                        _ => {}
                    }
                }
            }
            b'"' | b'\'' => {
                out.push(c);
                i += 1;
                while i < b.len() {
                    let d = b[i];
                    out.push(d);
                    i += 1;
                    if d == b'\\' {
                        out.push(b[i]);
                        i += 1;
                    } else if d == c {
                        break;
                    }
                }
            }
            b'`' => {
                out.push(c);
                i += 1;
                if text(&mut out, &mut i) {
                    held.push(0);
                }
            }
            b'{' => {
                if let Some(n) = held.last_mut() {
                    *n += 1;
                }
                out.push(c);
                i += 1;
            }
            b'}' => {
                out.push(c);
                i += 1;
                match held.last_mut() {
                    Some(0) => {
                        if !text(&mut out, &mut i) {
                            held.pop();
                        }
                    }
                    Some(n) => *n -= 1,
                    None => {}
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    drop_spaces(&mut out);
    String::from_utf8(out).expect("cut between characters alone")
}

fn drop_spaces(out: &mut Vec<u8>) {
    while matches!(out.last(), Some(b' ' | b'\t' | b'\r')) {
        out.pop();
    }
}

/// The end of a line of code; none after another, nor at the start.
fn ends_line(out: &mut Vec<u8>) {
    drop_spaces(out);
    if !matches!(out.last(), None | Some(b'\n')) {
        out.push(b'\n');
    }
}

/// Whether a `/` after `before` begins a regular expression: not after a value (a name, a number, a closing bracket), which it
/// divides, but after a word that takes a value.
fn starts_regex(before: &[u8]) -> bool {
    let end = before.iter().rposition(|c| !c.is_ascii_whitespace()).map_or(0, |n| n + 1);
    let before = &before[..end];
    let Some(&last) = before.last() else { return true };
    if last.is_ascii_alphanumeric() || matches!(last, b'_' | b'$') || last >= 0x80 {
        let from = before.iter().rposition(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))).map_or(0, |n| n + 1);
        let word = &before[from..];
        let member = from > 0 && before[from - 1] == b'.';
        return !member
            && [&b"return"[..], b"typeof", b"case", b"in", b"of", b"delete", b"void", b"throw", b"new", b"else", b"do", b"instanceof", b"yield", b"await"].contains(&word);
    }
    !matches!(last, b')' | b']' | b'}' | b'"' | b'\'' | b'`')
}
