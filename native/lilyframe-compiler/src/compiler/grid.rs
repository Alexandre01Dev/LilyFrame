//! CSS Grid's values as the core reads them (the C# `HtmlCssCompiler.Grid.cs`): track lists, auto tracks, template
//! areas, the `grid-template` and `grid` shorthands, placements; checked so that one the core would refuse never
//! reaches it.

use crate::node::GridLine;
use crate::ui::{UiGridFlow, UiGridLineKind};

/// A track list in the core's syntax, None when it is not one.
pub fn tracks(value: &str, auto_tracks: bool) -> Option<String> {
    let tokens = tokens(value)?;
    if tokens.is_empty() {
        return None;
    }
    // A subgrid's (document ABI 31): subgrid, then line name lists and repeat()s of them (a count, or one auto-fill).
    if tokens[0] == "subgrid" {
        if auto_tracks {
            return None;
        }
        let mut lines = vec!["subgrid".to_string()];
        let mut auto_fill = false;
        for token in &tokens[1..] {
            if token.starts_with('[') {
                lines.push(names(token)?);
                continue;
            }
            if !token.starts_with("repeat(") || !token.ends_with(')') {
                return None;
            }
            let inner = &token["repeat(".len()..token.len() - 1];
            let comma = top_level_comma(inner)?;
            let count = inner[..comma].trim();
            if count == "auto-fill" {
                if auto_fill {
                    return None;
                }
                auto_fill = true;
            } else if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) || !count.parse::<u32>().is_ok_and(|n| n != 0) {
                return None;
            }
            let repeated = self::tokens(&inner[comma + 1..])?;
            if repeated.is_empty() {
                return None;
            }
            let mut repeated_names = Vec::new();
            for part in &repeated {
                if !part.starts_with('[') {
                    return None;
                }
                repeated_names.push(names(part)?);
            }
            lines.push(format!("repeat({count}, {})", repeated_names.join(" ")));
        }
        return Some(lines.join(" "));
    }
    let mut output = Vec::new();
    let (mut auto_repeat, mut all_fixed) = (false, true);
    for token in &tokens {
        if token.starts_with('[') {
            if auto_tracks {
                return None;
            }
            output.push(names(token)?);
            continue;
        }
        if token.starts_with("repeat(") {
            if auto_tracks {
                return None;
            }
            output.push(repeat(token, &mut auto_repeat, &mut all_fixed)?);
            continue;
        }
        let (size, fixed) = size(token)?;
        all_fixed &= fixed;
        output.push(size);
    }
    // With an automatic repeat, every size of the list must be fixed (CSS Grid §7.2.3.2).
    if auto_repeat && !all_fixed {
        return None;
    }
    Some(output.join(" "))
}

fn repeat(token: &str, auto_repeat: &mut bool, all_fixed: &mut bool) -> Option<String> {
    let inner = &token["repeat(".len()..token.len() - 1];
    let comma = top_level_comma(inner)?;
    let count = inner[..comma].trim();
    let auto = count == "auto-fill" || count == "auto-fit";
    if auto {
        if *auto_repeat {
            return None;
        }
        *auto_repeat = true;
    } else if count.is_empty() || !count.bytes().all(|c| c.is_ascii_digit()) || count.bytes().all(|c| c == b'0') {
        return None;
    }
    let tracks = tokens(&inner[comma + 1..])?;
    if tracks.is_empty() {
        return None;
    }
    let mut output = Vec::new();
    let mut sized = false;
    for track in &tracks {
        if track.starts_with('[') {
            output.push(names(track)?);
            continue;
        }
        if track.starts_with("repeat(") {
            return None;
        }
        let (s, fixed) = size(track)?;
        *all_fixed &= fixed;
        sized = true;
        output.push(s);
    }
    sized.then(|| format!("repeat({count}, {})", output.join(" ")))
}

/// A track size: Npx, N%, Nfr, auto, min-content, max-content, minmax(min, max), fit-content(length); and whether
/// it is fixed (a length or a percentage at one end at least).
fn size(token: &str) -> Option<(String, bool)> {
    if matches!(token, "auto" | "min-content" | "max-content") {
        return Some((token.to_string(), false));
    }
    if let Some(l) = length(token, true) {
        let fixed = !l.ends_with("fr");
        return Some((l, fixed));
    }
    if token.starts_with("minmax(") && token.ends_with(')') {
        let inner = &token["minmax(".len()..token.len() - 1];
        let comma = top_level_comma(inner)?;
        let low = inner[..comma].trim();
        let high = inner[comma + 1..].trim();
        let keyword = |v: &str| matches!(v, "auto" | "min-content" | "max-content");
        let min = if keyword(low) { Some(low.to_string()) } else { length(low, false) }?;
        let max = if keyword(high) { Some(high.to_string()) } else { length(high, true) }?;
        let fixed = length(low, false).is_some() || length(high, false).is_some();
        return Some((format!("minmax({min}, {max})"), fixed));
    }
    if token.starts_with("fit-content(") && token.ends_with(')') {
        let limit = length(token["fit-content(".len()..token.len() - 1].trim(), false)?;
        return Some((format!("fit-content({limit})"), false));
    }
    None
}

/// A length the core reads: a decimal without sign or exponent and px, % or fr; a bare 0 is 0px.
fn length(token: &str, allow_fr: bool) -> Option<String> {
    if token == "0" {
        return Some("0px".into());
    }
    // ^(?<number>\d+\.?\d*|\.\d+)(?<unit>px|%|fr)$
    let b = token.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 {
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
    } else {
        if b.first() != Some(&b'.') {
            return None;
        }
        i = 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == 1 {
            return None;
        }
    }
    let unit = &token[i..];
    if !matches!(unit, "px" | "%" | "fr") || (!allow_fr && unit == "fr") {
        return None;
    }
    let mut number = token[..i].to_string();
    if number.starts_with('.') {
        number.insert(0, '0');
    }
    if number.ends_with('.') {
        number.pop();
    }
    Some(number + unit)
}

/// [a b c]: CSS identifiers, not span nor auto.
fn names(token: &str) -> Option<String> {
    let inner = &token[1..token.len() - 1];
    let names: Vec<&str> = inner.split([' ', '\t', '\n']).filter(|n| !n.is_empty()).collect();
    names.iter().all(|n| identifier(n)).then(|| format!("[{}]", names.join(" ")))
}

/// `^-?[_a-z -￿][_a-z0-9\- -￿]*$` (ignoring case), and not span nor auto.
pub fn identifier(name: &str) -> bool {
    if name == "span" || name == "auto" {
        return false;
    }
    let rest = name.strip_prefix('-').unwrap_or(name);
    let mut chars = rest.chars();
    let start = |c: char| c == '_' || c.is_ascii_alphabetic() || c as u32 >= 0xA0;
    let Some(first) = chars.next() else { return false };
    start(first) && chars.all(|c| start(c) || c.is_ascii_digit() || c == '-')
}

/// The `"(?<row>[^"]*)"|'(?<row>[^']*)'` matches: their rows, and what is left outside them.
fn quoted(value: &str) -> (Vec<&str>, String) {
    let b = value.as_bytes();
    let mut rows = Vec::new();
    let mut rest = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            if let Some(end) = b[i + 1..].iter().position(|&c| c == b[i]) {
                rows.push(&value[i + 1..i + 1 + end]);
                i += end + 2;
                continue;
            }
        }
        let ch = value[i..].chars().next().unwrap();
        rest.push(ch);
        i += ch.len_utf8();
    }
    (rows, rest)
}

/// Template areas: quoted rows of equal length, '.' runs empty, each name a filled rectangle; None when not.
pub fn areas(value: &str) -> Option<String> {
    let (rows, rest) = quoted(value);
    if rows.is_empty() || !rest.trim().is_empty() {
        return None;
    }
    let mut grid: Vec<Vec<&str>> = Vec::new();
    for row in rows {
        let cells: Vec<&str> = row.split([' ', '\t', '\n']).filter(|c| !c.is_empty()).collect();
        if cells.is_empty() || cells.iter().any(|c| !(c.bytes().all(|b| b == b'.') || identifier(c))) {
            return None;
        }
        grid.push(cells);
    }
    if grid.iter().any(|r| r.len() != grid[0].len()) {
        return None;
    }
    let mut seen: Vec<&str> = Vec::new();
    for r in &grid {
        for c in r {
            if !c.starts_with('.') && !seen.contains(c) {
                seen.push(c);
            }
        }
    }
    for name in seen {
        let mut cells: Vec<(usize, usize)> = Vec::new();
        for (y, r) in grid.iter().enumerate() {
            for (x, c) in r.iter().enumerate() {
                if *c == name {
                    cells.push((x, y));
                }
            }
        }
        let left = cells.iter().map(|t| t.0).min().unwrap();
        let right = cells.iter().map(|t| t.0).max().unwrap();
        let top = cells.iter().map(|t| t.1).min().unwrap();
        let bottom = cells.iter().map(|t| t.1).max().unwrap();
        if cells.len() != (right - left + 1) * (bottom - top + 1) {
            return None;
        }
    }
    Some(grid.iter().map(|r| format!("\"{}\"", r.join(" "))).collect::<Vec<_>>().join(" "))
}

/// `grid-template`: none; rows / columns; or the form with areas written in it.
#[allow(clippy::type_complexity)]
pub fn template(value: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let value = value.trim();
    if value == "none" {
        return Some((None, None, None));
    }
    let halves = split_slash(value);
    if halves.len() > 2 {
        return None;
    }
    let left = halves[0].trim();
    let mut columns = None;
    if halves.len() == 2 {
        columns = Some(tracks(halves[1].trim(), false)?);
    }
    if !left.contains('"') && !left.contains('\'') {
        return if halves.len() == 2 { tracks(left, false).map(|rows| (Some(rows), columns, None)) } else { None };
    }
    let tokens = template_tokens(left)?;
    let mut row_tracks: Vec<String> = Vec::new();
    let mut area_rows: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        if token.starts_with('[') {
            names.push(token[1..token.len() - 1].trim().to_string());
            i += 1;
            continue;
        }
        if !token.starts_with('"') && !token.starts_with('\'') {
            return None;
        }
        if !names.is_empty() {
            row_tracks.push(format!("[{}]", names.join(" ")));
        }
        names.clear();
        area_rows.push(token.clone());
        if i + 1 < tokens.len() && !matches!(tokens[i + 1].as_bytes()[0], b'"' | b'\'' | b'[') {
            i += 1;
            row_tracks.push(tokens[i].clone());
        } else {
            row_tracks.push("auto".into());
        }
        i += 1;
    }
    if !names.is_empty() {
        row_tracks.push(format!("[{}]", names.join(" ")));
    }
    let row_list = tracks(&row_tracks.join(" "), false)?;
    let area_list = areas(&area_rows.join(" "))?;
    Some((Some(row_list), columns, Some(area_list)))
}

/// The `grid` shorthand: a `grid-template`, or rows / auto-flow [dense] [auto columns], or auto-flow [dense] [auto
/// rows] / columns.
#[allow(clippy::type_complexity)]
pub fn shorthand(value: &str) -> Option<(Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, UiGridFlow)> {
    let halves = split_slash(value.trim());
    if halves.len() == 2 {
        let left = halves[0].trim();
        let right = halves[1].trim();
        if let Some((dense, sizes, auto)) = auto_flow(right) {
            let rows = if left == "none" { None } else { Some(tracks(left, false)?) };
            if auto.is_none() && !sizes.is_empty() {
                return None;
            }
            let flow = UiGridFlow(UiGridFlow::Column.0 | if dense { UiGridFlow::Dense.0 } else { UiGridFlow::Row.0 });
            return Some((rows, None, None, None, auto, flow));
        }
        if let Some((dense, sizes, auto)) = auto_flow(left) {
            let columns = if right == "none" { None } else { Some(tracks(right, false)?) };
            if auto.is_none() && !sizes.is_empty() {
                return None;
            }
            return Some((None, columns, None, auto, None, if dense { UiGridFlow::Dense } else { UiGridFlow::Row }));
        }
    }
    template(value).map(|(rows, columns, areas)| (rows, columns, areas, None, None, UiGridFlow::Row))
}

/// auto-flow and dense in either order, then the auto tracks; None when the half does not say auto-flow.
fn auto_flow(half: &str) -> Option<(bool, String, Option<String>)> {
    let words: Vec<&str> = half.split(' ').filter(|w| !w.is_empty()).collect();
    let mut keywords = 0;
    let (mut flow, mut dense) = (false, false);
    while keywords < words.len() && (words[keywords] == "auto-flow" || words[keywords] == "dense") {
        flow |= words[keywords] == "auto-flow";
        dense |= words[keywords] == "dense";
        keywords += 1;
    }
    if !flow || keywords > 2 || (keywords == 2 && !dense) {
        return None;
    }
    let sizes = words[keywords..].join(" ");
    let auto = if sizes.is_empty() { None } else { tracks(&sizes, true) };
    Some((dense, sizes, auto))
}

/// The value cut at its slashes outside parentheses and strings.
fn split_slash(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut quote = ' ';
    for (i, ch) in value.char_indices() {
        if quote != ' ' {
            if ch == quote {
                quote = ' ';
            }
        } else if ch == '"' || ch == '\'' {
            quote = ch;
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        } else if ch == '/' && depth == 0 {
            parts.push(value[start..i].to_string());
            start = i + 1;
        }
    }
    parts.push(value[start..].to_string());
    parts
}

/// The areas form's tokens: strings, [names], and sizes.
fn template_tokens(value: &str) -> Option<Vec<String>> {
    let b = value.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let ch = value[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        if ch == '"' || ch == '\'' {
            let end = value[i + 1..].find(ch)?;
            i = i + 1 + end + 1;
        } else if ch == '[' {
            let end = value[i..].find(']')?;
            i += end + 1;
        } else {
            let mut depth = 0;
            while i < b.len() {
                let c = value[i..].chars().next().unwrap();
                if depth == 0 && (c.is_whitespace() || c == '"' || c == '\'' || c == '[') {
                    break;
                }
                if c == '(' {
                    depth += 1;
                } else if c == ')' {
                    depth -= 1;
                }
                i += c.len_utf8();
            }
        }
        tokens.push(value[start..i].to_string());
    }
    Some(tokens)
}

/// One end of a placement: auto, n, name, n name, span n, span name, span n name; None when not one.
pub fn line(value: &str) -> Option<GridLine> {
    let parts: Vec<&str> = value.split(' ').filter(|p| !p.is_empty()).collect();
    if parts == ["auto"] {
        return Some(GridLine::default());
    }
    let mut span = false;
    let mut number: Option<i32> = None;
    let mut name: Option<String> = None;
    for part in parts {
        let unsigned = part.trim_start_matches(['+', '-']);
        let signs = part.bytes().filter(|&c| c == b'+' || c == b'-').count();
        let leading = matches!(part.as_bytes()[0], b'+' | b'-');
        if part == "span" && !span {
            span = true;
        } else if number.is_none() && !unsigned.is_empty() && unsigned.bytes().all(|c| c.is_ascii_digit()) && signs <= leading as usize {
            // An integer, as CSS reads one: beyond int's range, int's ends.
            number = Some(match part.parse::<i64>() {
                Ok(n) => n.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                Err(_) => {
                    if part.starts_with('-') {
                        i32::MIN
                    } else {
                        i32::MAX
                    }
                }
            });
        } else if name.is_none() && identifier(part) {
            name = Some(part.to_string());
        } else {
            return None;
        }
    }
    if let Some(k) = number {
        if (span && k < 1) || (!span && k == 0 && name.is_none()) {
            return None;
        }
    }
    if number.is_none() && name.is_none() {
        return None;
    }
    Some(if span {
        GridLine { kind: UiGridLineKind::Span, integer: number.unwrap_or(1), name }
    } else {
        GridLine { kind: UiGridLineKind::Line, integer: number.unwrap_or(0), name }
    })
}

/// The end a shorthand leaves out: the start's name when the start is a name alone, else auto.
pub fn omitted(start: &GridLine) -> GridLine {
    if start.kind == UiGridLineKind::Line && start.integer == 0 && start.name.is_some() { start.clone() } else { GridLine::default() }
}

/// Space-separated tokens at the top level (parentheses and brackets kept whole); None when unbalanced.
fn tokens(value: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut bracket = false;
    for ch in value.chars() {
        if ch == '[' && depth == 0 {
            bracket = true;
        } else if ch == ']' && bracket {
            bracket = false;
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth < 0 {
                return None;
            }
        }
        if ch.is_whitespace() && depth == 0 && !bracket {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(ch);
    }
    if depth != 0 || bracket {
        return None;
    }
    if !current.is_empty() {
        out.push(current);
    }
    Some(out)
}

fn top_level_comma(inner: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_values() {
        assert_eq!(tracks("[a] 1fr repeat(2, minmax(10px, 1fr)) .5px", false).as_deref(), Some("[a] 1fr repeat(2, minmax(10px, 1fr)) 0.5px"));
        assert_eq!(tracks("repeat(auto-fill, 1fr)", false), None);
        assert_eq!(areas("\"a a b\" 'a a c'"), Some("\"a a b\" \"a a c\"".into()));
        assert_eq!(areas("\"a b a\""), None);
        assert_eq!(template("[top] \"a\" 10px [bottom] / 1fr"), Some((Some("[top] 10px [bottom]".into()), Some("1fr".into()), Some("\"a\"".into()))));
        assert_eq!(line("span 2 foo"), Some(GridLine { kind: UiGridLineKind::Span, integer: 2, name: Some("foo".into()) }));
        assert_eq!(line("-1"), Some(GridLine { kind: UiGridLineKind::Line, integer: -1, name: None }));
        assert_eq!(line("0"), None);
    }
}
