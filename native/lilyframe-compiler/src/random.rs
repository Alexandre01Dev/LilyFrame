//! `random()` (CSS Values 5 §9): a value drawn between two, the same for as long as the page is there, for an element and a place
//! in its style unless a name says otherwise. Written as the calculation that gives it, before any unit is known.

use crate::html::ElementId;
use crate::values::words;
use std::hash::{BuildHasher, Hasher};

/// What its draw is the same for.
#[derive(Debug, PartialEq)]
enum Shared {
    /// A number of the page's (`fixed 0.5`).
    Fixed(f64),
    /// A name, and whether each element has its own.
    Name(String, bool),
}

/// The arguments of the function whose `(` is at `open`, and where its `)` is; None for one that is not closed.
fn arguments(value: &str, open: usize) -> Option<(Vec<&str>, usize)> {
    let (mut depth, mut from, mut out) = (0, open + 1, Vec::new());
    for (i, b) in value.bytes().enumerate().skip(open) {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    out.push(value[from..i].trim());
                    return Some((out, i));
                }
            }
            b',' if depth == 1 => {
                out.push(value[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    None
}

/// The next `random(` of a value from `from`: where it starts, and its `(`.
fn next(value: &str, from: usize) -> Option<(usize, usize)> {
    const NAME: &str = "random(";
    let lower = value.to_ascii_lowercase();
    lower[from..].match_indices(NAME).map(|(at, _)| from + at).find(|&at| !lower[..at].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_'))).map(|at| (at, at + NAME.len() - 1))
}

/// Whether a value has one.
pub fn has_random(value: &str) -> bool {
    value.contains('(') && next(value, 0).is_some()
}

/// What the first argument of the `index`th of a declaration of `property` says its draw is shared by; None when it is an end of
/// what it is drawn between.
fn shared_by(argument: &str, property: &str, index: usize) -> Option<Option<Shared>> {
    let said = words(argument);
    if let [fixed, number] = said[..]
        && fixed.eq_ignore_ascii_case("fixed")
    {
        return Some(number.parse().ok().filter(|n| (0.0..1.0).contains(n)).map(Shared::Fixed));
    }
    let (mut name, mut of_element) = (None, false);
    for word in said {
        let known = match word.to_ascii_lowercase().as_str() {
            "element-scoped" => !std::mem::replace(&mut of_element, true),
            "property-scoped" => name.replace(format!("ua-{property}")).is_none(),
            "property-index-scoped" => name.replace(format!("ua-{property}-{index}")).is_none(),
            _ if word.starts_with("--") || word.starts_with("ua-") => name.replace(word.to_string()).is_none(),
            _ => return None,
        };
        if !known {
            return Some(None);
        }
    }
    Some(Some(Shared::Name(name.unwrap_or_default(), of_element)))
}

/// One read: what shares its draw, its two ends, its step.
struct Read<'a> {
    shared: Shared,
    from: &'a str,
    to: &'a str,
    step: Option<&'a str>,
}

fn read<'a>(arguments: &[&'a str], property: &str, index: usize) -> Option<Read<'a>> {
    let (shared, rest) = match shared_by(arguments.first()?, property, index) {
        Some(shared) => (shared?, &arguments[1..]),
        None => (Shared::Name(format!("ua-{property}-{index}"), true), arguments),
    };
    match *rest {
        [from, to] => Some(Read { shared, from, to, step: None }),
        [from, to, step] => Some(Read { shared, from, to, step: Some(step) }),
        _ => None,
    }
    .filter(|read| ![read.from, read.to].contains(&"") && read.step != Some(""))
}

/// `value` with each of its `random()`s as `written` has it (its place among them, counted from 1, and its arguments); None when one
/// is none.
fn each(value: &str, property: &str, mut written: impl FnMut(Read) -> String) -> Option<String> {
    let (mut out, mut from, mut index) = (String::new(), 0, 0);
    while let Some((at, open)) = next(value, from) {
        index += 1;
        let (arguments, end) = arguments(value, open)?;
        out.push_str(&value[from..at]);
        out.push_str(&written(read(&arguments, property, index)?));
        from = end + 1;
    }
    out.push_str(&value[from..]);
    Some(out)
}

/// A value of `property` on `element` with the calculation of each `random()` in its place.
pub fn settled(value: &str, property: &str, element: Option<ElementId>) -> Option<String> {
    let draw = |shared: &Shared| match shared {
        Shared::Fixed(number) => *number,
        Shared::Name(name, of_element) => {
            // (The page compiled again draws the same: once a process.)
            static SEED: std::sync::LazyLock<std::hash::RandomState> = std::sync::LazyLock::new(Default::default);
            let mut hash = SEED.build_hasher();
            hash.write(name.as_bytes());
            hash.write_usize(if *of_element { element.map_or(0, |e| e + 1) } else { 0 });
            (hash.finish() >> 11) as f64 / (1u64 << 53) as f64
        }
    };
    each(value, property, |read| {
        let (from, to, at) = (settled(read.from, property, element).unwrap_or_default(), settled(read.to, property, element).unwrap_or_default(), draw(&read.shared));
        // (Never below its first end, which it is where the other is below it.)
        let room = format!("max({from}, {to}) - ({from})");
        match read.step {
            None => format!("calc(({from}) + {at} * ({room}))"),
            Some(step) => format!("calc(({from}) + round(down, {at} * (round(down, {room}, {step}) + {step}), {step}))"),
        }
    })
}

/// A value as a style reads it back: what each `random()` is shared by, said in full (Edge 159).
pub fn as_declared(value: &str, property: &str) -> Option<String> {
    each(value, property, |read| {
        let shared = match read.shared {
            Shared::Fixed(number) => format!("fixed {}", crate::motion::css_number(number)),
            Shared::Name(name, of_element) => [if of_element { "element-scoped" } else { "" }, &name].into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "),
        };
        let [from, to] = [read.from, read.to].map(|end| as_declared(end, property).unwrap_or_else(|| end.to_string()));
        format!("random({shared}, {from}, {to}{})", read.step.map(|step| format!(", {step}")).unwrap_or_default())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_is_the_same_for_what_it_is_shared_by() {
        let px = |value: &str, element: usize| -> f64 { crate::values::resolve_math(&settled(value, "width", Some(element)).unwrap()).trim_end_matches("px").parse().unwrap() };
        assert_eq!(px("random(fixed .5, 10px, 50px)", 1), 30.0);
        assert_eq!(px("random(fixed 0.25, 10px, 50px, 7px)", 1), 17.0);
        assert_eq!(px("random(50px, 10px)", 1), 50.0);
        assert_eq!(px("random(10px, 50px)", 1), px("random(10px, 50px)", 1));
        assert_ne!(px("random(10px, 50px)", 1), px("random(10px, 50px)", 2));
        assert_ne!(px("random(--a, 10px, 50px)", 1), px("random(--b, 10px, 50px)", 1));
        for shared in ["--a", "property-scoped", "property-index-scoped"] {
            assert_eq!(px(&format!("random({shared}, 10px, 50px)"), 1), px(&format!("random({shared}, 10px, 50px)"), 2), "{shared}");
        }
        for value in ["random(10px, 50px)", "random(0px, 20px, 5px)"] {
            assert!((1..40).all(|e| (0.0..=50.0).contains(&px(value, e))));
        }
        assert!((1..40).all(|e| px("random(0px, 20px, 5px)", e) % 5.0 == 0.0));
        for none in ["random(1px)", "random(fixed 1, 1px, 2px)", "random(--a --b, 1px, 2px)", "random(1px, 2px, 3px, 4px)", "random(1px, 2px"] {
            assert_eq!(settled(none, "width", None), None, "{none}");
        }
    }

    #[test]
    fn it_is_read_back_with_what_shares_it() {
        let read = |value: &str| as_declared(value, "width").unwrap();
        assert_eq!(read("random(10px, 50px)"), "random(element-scoped ua-width-1, 10px, 50px)");
        assert_eq!(read("random(property-scoped, 10px, 50px, 5px)"), "random(ua-width, 10px, 50px, 5px)");
        assert_eq!(read("random(property-index-scoped, 1px, 2px)"), "random(ua-width-1, 1px, 2px)");
        assert_eq!(read("random(element-scoped, 1px, 2px)"), "random(element-scoped, 1px, 2px)");
        assert_eq!(read("random(fixed .5, 1px, 2px)"), "random(fixed 0.5, 1px, 2px)");
        assert_eq!(read("random(--a, 1px, 2px)"), "random(--a, 1px, 2px)");
    }
}
