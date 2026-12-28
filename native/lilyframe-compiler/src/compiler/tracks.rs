//! A grid's tracks as they are laid out, in `getComputedStyle`'s words (CSS Grid 1 §7.2.6, as Chromium 159 writes them): the
//! size of each, those the items made too, and the names of the lines the template gives.

use crate::motion::css_number;

/// A grid's tracks on an axis: their sizes in order, how many the items made before the template's first, and how many the
/// template has, its repeats done.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaidTracks {
    pub sizes: Vec<f64>,
    pub leading: usize,
    pub explicit: usize,
}

/// A template's words: a function or a list of names whole.
pub(super) fn words(text: &str) -> Vec<&str> {
    let (mut out, mut start, mut depth) = (Vec::new(), None, 0usize);
    for (i, c) in text.char_indices() {
        if depth == 0 && (c.is_whitespace() || c == '[') {
            out.extend(start.take().map(|from| &text[from..i]));
        }
        if !c.is_whitespace() && start.is_none() {
            start = Some(i);
        }
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    out.extend(start.take().map(|from| &text[from..=i]));
                }
            }
            _ => {}
        }
    }
    out.extend(start.map(|from| &text[from..]));
    out
}

/// The names of a line, a word of a template.
fn names(word: &str) -> Option<&str> {
    word.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

/// The names of each line of a template of `explicit` tracks. `subgrid`: its words are its lines' names, one after the other.
fn lines(text: &str, explicit: usize, subgrid: bool) -> Vec<Vec<&str>> {
    let steps = |word: &str| usize::from(names(word).is_some() == subgrid);
    let all: Vec<(Option<usize>, Vec<&str>)> = words(text)
        .into_iter()
        .map(|word| match word.strip_prefix("repeat(").and_then(|w| w.strip_suffix(')')).and_then(|w| w.split_once(',')) {
            Some((times, what)) => (times.trim().parse().ok(), words(what)),
            None => (Some(1), vec![word]),
        })
        .collect();
    let count = |what: &[&str]| what.iter().map(|word| steps(word)).sum::<usize>();
    let given: usize = all.iter().map(|(times, what)| times.unwrap_or(0).min(explicit + 1) * count(what)).sum();
    let mut out = vec![Vec::new(); explicit + 1];
    let mut at = 0;
    for (times, what) in &all {
        // (`auto-fill` and `auto-fit`: as many as the others leave.)
        let times = times.unwrap_or_else(|| (explicit + usize::from(subgrid)).saturating_sub(given) / count(what).max(1));
        for word in (0..times.min(explicit + 1)).flat_map(|_| what) {
            if let (Some(names), Some(line)) = (names(word), out.get_mut(at)) {
                line.extend(names.split_ascii_whitespace());
            }
            at += steps(word);
        }
    }
    out
}

/// The tracks `laid` of a grid whose template is `text`.
pub(super) fn laid_tracks(text: &str, laid: &LaidTracks) -> String {
    let mut out: Vec<String> = Vec::new();
    if let Some(given) = text.strip_prefix("subgrid") {
        out.push("subgrid".into());
        out.extend(lines(given, laid.sizes.len(), true).iter().map(|names| format!("[{}]", names.join(" "))));
        return out.join(" ");
    }
    if laid.sizes.is_empty() {
        return "none".into();
    }
    let named = lines(if text == "none" { "" } else { text }, laid.explicit, false);
    let line = |out: &mut Vec<String>, k: usize| {
        let names = k.checked_sub(laid.leading).and_then(|k| named.get(k)).filter(|names| !names.is_empty());
        out.extend(names.map(|names| format!("[{}]", names.join(" "))));
    };
    for (k, size) in laid.sizes.iter().enumerate() {
        line(&mut out, k);
        // (In the 64ths of a pixel Chromium lays out in.)
        out.push(format!("{}px", css_number((size * 64.0).round() / 64.0)));
    }
    line(&mut out, laid.sizes.len());
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_s_tracks_are_told_with_the_names_of_their_lines() {
        let laid = |sizes: &[f64], leading, explicit| LaidTracks { sizes: sizes.to_vec(), leading, explicit };
        let told = |text: &str, l: LaidTracks| laid_tracks(text, &l);
        assert_eq!(told("[a] 1fr [b c] 50px [d]", laid(&[350.0, 50.0], 0, 2)), "[a] 350px [b c] 50px [d]");
        assert_eq!(told("1fr 2fr", laid(&[400.0 / 3.0, 800.0 / 3.0], 0, 2)), "133.328px 266.672px");
        assert_eq!(told("repeat(2, [x] 50px [y])", laid(&[50.0, 50.0], 0, 2)), "[x] 50px [y x] 50px [y]");
        assert_eq!(told("[s] repeat(auto-fill, [x] 90px [y]) [e]", laid(&[90.0; 3], 0, 3)), "[s x] 90px [y x] 90px [y x] 90px [y e]");
        assert_eq!(told("[a] 50px", laid(&[30.0, 30.0, 50.0], 2, 1)), "30px 30px [a] 50px");
        assert_eq!(told("[a]50px[b]", laid(&[50.0, 7.0], 0, 1)), "[a] 50px [b] 7px");
        assert_eq!(told("none", laid(&[400.0], 0, 0)), "400px");
        assert_eq!(told("none", laid(&[], 0, 0)), "none");
        assert_eq!(told("subgrid", laid(&[1.0, 2.0], 0, 2)), "subgrid [] [] []");
        assert_eq!(told("subgrid [a] repeat(auto-fill, [b]) [c]", laid(&[1.0, 2.0, 3.0], 0, 3)), "subgrid [a] [b] [b] [c]");
    }
}
