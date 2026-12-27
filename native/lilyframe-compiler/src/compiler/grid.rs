//! CSS Grid's values as the core reads them (the C# `HtmlCssCompiler.Grid.cs`): track lists, auto tracks, template
//! areas, the `grid-template` and `grid` shorthands, placements; checked so that one the core would refuse never
//! reaches it.

use crate::node::GridLine;
use crate::ui::{UiGridFlow, UiGridLineKind, UiLength, UiLengthUnit};

/// A grid area's inline size for container queries evaluated before layout.
/// Only resolve lengths and flexible tracks with no content-dependent sizes.
/// An auto-placed item has a known width here only if every column is equal.
pub(super) fn query_area_width(grid: &crate::computed::Computed, item: &crate::computed::Computed, width: f64) -> Option<f64> {
    if !matches!(grid.display.as_str(), "grid" | "inline-grid")
        || matches!(item.position.as_str(), "absolute" | "fixed")
        || grid.writing_mode != "horizontal-tb"
    {
        return None;
    }
    let columns = grid.grid_columns.as_deref()?;
    let gap = grid.style.column_gap;
    let gap = if gap.unit == UiLengthUnit::Auto { 0.0 } else { gap.resolve(width)? };
    // Keep a fixed upper bound even when CSS uses very large repeat counts.
    const LIMIT: usize = 1000;
    let mut tracks = Vec::new();
    for token in tokens(columns)? {
        if token.starts_with('[') {
            continue;
        }
        let (count, parts) = if let Some(inner) = token.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
            let (n, sizes) = inner.split_once(',')?;
            (n.trim().parse::<usize>().ok()?, tokens(sizes)?)
        } else {
            (1, vec![token])
        };
        let mut group = Vec::new();
        for part in parts.iter().filter(|s| !s.starts_with('[')) {
            let size = part.strip_prefix("minmax(0px, ").and_then(|s| s.strip_suffix(')')).unwrap_or(part);
            let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
            let track = if let Some(n) = size.strip_suffix("fr") {
                (0.0, number(n)?)
            } else if let Some(n) = size.strip_suffix("px") {
                (number(n)?, 0.0)
            } else {
                (width * number(size.strip_suffix('%')?)? / 100.0, 0.0)
            };
            group.push(track);
        }
        if group.is_empty() || count > (LIMIT - tracks.len()) / group.len() {
            return None;
        }
        for _ in 0..count {
            tracks.extend_from_slice(&group);
        }
    }
    let n = tracks.len();
    if n == 0 {
        return None;
    }
    let fixed = tracks.iter().map(|t| t.0).sum::<f64>() + gap * (n - 1) as f64;
    let fraction = (width - fixed).max(0.0) / tracks.iter().map(|t| t.1).sum::<f64>().max(1.0);
    let line = |l: &GridLine| {
        if l.kind != UiGridLineKind::Line {
            return Some(None);
        }
        let i = i64::from(l.integer);
        let index = if i < 0 { n as i64 + 1 + i } else { i - 1 };
        (0..=n as i64).contains(&index).then_some(Some(index as usize))
    };
    let (a, b) = (&item.grid_column_start, &item.grid_column_end);
    if a.name.is_some() || b.name.is_some() {
        return None;
    }
    let span = [a, b].iter().find(|l| l.kind == UiGridLineKind::Span).map_or(1, |l| l.integer.max(1) as usize);
    let (start, end) = match (line(a)?, line(b)?) {
        (Some(i), Some(j)) if i != j => (i.min(j), i.max(j)),
        (Some(i), _) => (i, i.checked_add(span)?),
        (_, Some(j)) => (j.checked_sub(span)?, j),
        _ if span == n || tracks.iter().all(|t| t == &tracks[0]) => (0, span),
        _ => return None,
    };
    let sizes = tracks.get(start..end)?;
    Some(sizes.iter().map(|(px, fr)| px + fr * fraction).sum::<f64>() + gap * (sizes.len() - 1) as f64)
}

/// A track list in the core's syntax, None when it is not one.
pub fn tracks(value: &str, auto_tracks: bool) -> Option<String> {
    let tokens = tokens(value)?;
    if tokens.is_empty() {
        return None;
    }
    // A subgrid's (document ABI 31): subgrid, then line name lists and repeat()s of them (a count, or one auto-fill).
    if tokens[0] == "subgrid" {
        return if auto_tracks { None } else { subgrid(&tokens[1..]) };
    }
    track_list(&tokens, auto_tracks)
}

/// Whether a track list (not a subgrid's) has a size or a repeat, and one list of line names at most between two (CSS Grid 2
/// §7.2: `[ <line-names>? <track-size> ]+ <line-names>?`; Edge 159 drops `[a] [b] 30px` and `[a]`).
pub(crate) fn names_part_sizes(tokens: &[String]) -> bool {
    let names = |token: &String| token.starts_with('[');
    tokens.iter().any(|token| !names(token)) && !tokens.windows(2).any(|pair| names(&pair[0]) && names(&pair[1]))
}

/// [`names_part_sizes`] of a declared track list, and of the repeat()s in it; its sizes are not judged here. A subgrid's is
/// line names alone.
pub(crate) fn line_names_valid(value: &str) -> bool {
    let Some(list) = tokens(value).filter(|list| !list.is_empty() && list[0] != "subgrid") else { return true };
    names_part_sizes(&list)
        && list.iter().filter(|token| token.starts_with("repeat(") && token.ends_with(')')).all(|token| {
            let inner = &token["repeat(".len()..token.len() - 1];
            top_level_comma(inner).and_then(|comma| tokens(&inner[comma + 1..])).is_none_or(|list| names_part_sizes(&list))
        })
}

/// A track list's line names, repeat()s and sizes (an auto track list's sizes alone).
fn track_list(tokens: &[String], auto_tracks: bool) -> Option<String> {
    if !names_part_sizes(tokens) {
        return None;
    }
    let mut output = Vec::new();
    let (mut auto_repeat, mut all_fixed) = (false, true);
    for token in tokens {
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

/// A subgrid's line name lists and repeat()s of them, after `subgrid`.
fn subgrid(tokens: &[String]) -> Option<String> {
    let mut lines = vec!["subgrid".to_string()];
    let mut auto_fill = false;
    for token in tokens {
        if token.starts_with('[') {
            lines.push(names(token)?);
            continue;
        }
        if !token.starts_with("repeat(") || !token.ends_with(')') {
            return None;
        }
        lines.push(subgrid_repeat(token, &mut auto_fill)?);
    }
    Some(lines.join(" "))
}

/// A subgrid's repeat() of line name lists: a count, or auto-fill (once in the list: `auto_fill`).
fn subgrid_repeat(token: &str, auto_fill: &mut bool) -> Option<String> {
    let inner = &token["repeat(".len()..token.len() - 1];
    let comma = top_level_comma(inner)?;
    let count = inner[..comma].trim();
    if count == "auto-fill" {
        if *auto_fill {
            return None;
        }
        *auto_fill = true;
    } else if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) || !count.parse::<u32>().is_ok_and(|n| n != 0) {
        return None;
    }
    let repeated = tokens(&inner[comma + 1..])?;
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
    Some(format!("repeat({count}, {})", repeated_names.join(" ")))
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
    if tracks.is_empty() || !names_part_sizes(&tracks) {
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

/// A length the core reads: a decimal without sign or exponent and px, % or fr; a bare 0 is 0px; a math function of a
/// percentage and lengths as the core takes it (document ABI 51).
fn length(token: &str, allow_fr: bool) -> Option<String> {
    if let Some(l) = crate::values::calc_length(token) {
        return math(&l);
    }
    if token == "0" {
        return Some("0px".into());
    }
    // ^(?<number>\d+\.?\d*|\.\d+)(?<unit>px|%|fr)$
    let i = number_end(token.as_bytes())?;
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

/// A `calc()`, `min()`, `max()` or `clamp()` in the core's grid syntax (`lilyframe-ui/src/grid.rs`).
fn math(l: &UiLength) -> Option<String> {
    let number = |v: f32| crate::values::format(f64::from(v));
    let percent = number(l.calc_percent());
    if l.unit == UiLengthUnit::Calc {
        return Some(format!("calc({percent}% + {}px)", number(l.value as f32)));
    }
    let (a, b) = l.bounds()?;
    let (a, b) = (number(a), number(b));
    Some(match l.unit {
        UiLengthUnit::Min => format!("min({percent}% + {a}px, {b}px)"),
        UiLengthUnit::Max => format!("max({percent}% + {a}px, {b}px)"),
        _ => format!("clamp({a}px, {percent}%, {b}px)"),
    })
}

/// Where a length's number ends (`\d+\.?\d*|\.\d+` at its start); None when it does not start with one.
fn number_end(b: &[u8]) -> Option<usize> {
    let digits = |from: usize| from + b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let i = digits(0);
    if i > 0 {
        return Some(if b.get(i) == Some(&b'.') { digits(i + 1) } else { i });
    }
    if b.first() != Some(&b'.') {
        return None;
    }
    let i = digits(1);
    (i > 1).then_some(i)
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
    // (`--name`: any after its dashes.)
    if let Some(rest) = rest.strip_prefix('-').filter(|_| name.starts_with("--")) {
        return rest.chars().all(|c| start(c) || c.is_ascii_digit() || c == '-');
    }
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
        let cells = area_cells(row)?;
        if cells.is_empty() {
            return None;
        }
        grid.push(cells);
    }
    if grid.iter().any(|r| r.len() != grid[0].len()) {
        return None;
    }
    let mut seen: Vec<&str> = Vec::new();
    for c in grid.iter().flatten() {
        if !c.starts_with('.') && !seen.contains(c) {
            seen.push(c);
        }
    }
    if !seen.iter().all(|name| fills_rectangle(&grid, name)) {
        return None;
    }
    // (A name that is no identifier, `1a` or `auto`, is one no `grid-area` asks for: a cell of none to the core.)
    let written = |cell: &&str| if identifier(cell) { cell.to_string() } else { ".".to_string() };
    Some(grid.iter().map(|r| format!("\"{}\"", r.iter().map(written).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join(" "))
}

/// The cells of a template's row: names, and runs of dots for the cells of none, with white space between them or not
/// (`".game game"` is three cells; Blink's `ParseGridTemplateAreasColumnNames`). None where a character is of neither.
fn area_cells(row: &str) -> Option<Vec<&str>> {
    let mut cells = Vec::new();
    let mut rest = row;
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\n', '\r', '\u{c}']);
        let Some(first) = rest.chars().next() else { return Some(cells) };
        let end = if first == '.' {
            rest.find(|c| c != '.')
        } else {
            rest.find(|c: char| !(c == '_' || c == '-' || c.is_ascii_alphanumeric() || c as u32 >= 0x80))
        };
        let (cell, after) = rest.split_at(end.unwrap_or(rest.len()));
        if cell.is_empty() {
            return None;
        }
        cells.push(cell);
        rest = after;
    }
}

/// Whether an area's cells in the template's `grid` fill a rectangle.
fn fills_rectangle(grid: &[Vec<&str>], name: &str) -> bool {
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
    cells.len() == (right - left + 1) * (bottom - top + 1)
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
    let strings = left.contains('"') || left.contains('\'');
    // (Either half may be `none`, but not the columns beside areas.)
    let half = |half: &str| if half == "none" && !strings { Some(None) } else { tracks(half, false).map(Some) };
    let mut columns = None;
    if halves.len() == 2 {
        columns = half(halves[1].trim())?;
    }
    if !strings {
        return if halves.len() == 2 { half(left).map(|rows| (rows, columns, None)) } else { None };
    }
    let (row_list, area_list) = areas_form(left)?;
    Some((Some(row_list), columns, Some(area_list)))
}

/// `grid-template`'s rows with their areas written in them: its row track list and its areas.
fn areas_form(left: &str) -> Option<(String, String)> {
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
    Some((row_list, area_list))
}

/// The `grid` shorthand: a `grid-template`, or rows / auto-flow [dense] [auto columns], or auto-flow [dense] [auto
/// rows] / columns.
#[allow(clippy::type_complexity)]
pub fn shorthand(value: &str) -> Option<(Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, UiGridFlow)> {
    let halves = split_slash(value.trim());
    if halves.len() == 2 {
        let left = halves[0].trim();
        let right = halves[1].trim();
        if let Some(flow) = auto_flow(right) {
            let (dense, rows, auto) = with_auto_flow(flow, left)?;
            let flow = UiGridFlow(UiGridFlow::Column.0 | if dense { UiGridFlow::Dense.0 } else { UiGridFlow::Row.0 });
            return Some((rows, None, None, None, auto, flow));
        }
        if let Some(flow) = auto_flow(left) {
            let (dense, columns, auto) = with_auto_flow(flow, right)?;
            return Some((None, columns, None, auto, None, if dense { UiGridFlow::Dense } else { UiGridFlow::Row }));
        }
    }
    template(value).map(|(rows, columns, areas)| (rows, columns, areas, None, None, UiGridFlow::Row))
}

/// The `grid` shorthand's half that says auto-flow (`flow`, see `auto_flow`) and the other half's explicit tracks:
/// whether dense, those tracks (none: None) and the auto tracks; None when either is not valid.
fn with_auto_flow(flow: (bool, String, Option<String>), other: &str) -> Option<(bool, Option<String>, Option<String>)> {
    let (dense, sizes, auto) = flow;
    let explicit = if other == "none" { None } else { Some(tracks(other, false)?) };
    if auto.is_none() && !sizes.is_empty() {
        return None;
    }
    Some((dense, explicit, auto))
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
            i = size_end(value, i);
        }
        tokens.push(value[start..i].to_string());
    }
    Some(tokens)
}

/// Where a size of the areas form's tokens starting at `i` ends: at a space, a string or a name list outside its
/// parentheses.
fn size_end(value: &str, mut i: usize) -> usize {
    let mut depth = 0;
    while i < value.len() {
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
    i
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
        if part == "span" && !span {
            span = true;
        } else if number.is_none() && is_integer(part) {
            number = Some(css_integer(part));
        } else if name.is_none() && identifier(part) {
            name = Some(part.to_string());
        } else {
            return None;
        }
    }
    // A span of 1 at least; a line's number not 0 but with a name; a name without a number.
    let valid = match number {
        Some(k) if span => k >= 1,
        Some(k) => k != 0 || name.is_some(),
        None => name.is_some(),
    };
    if !valid {
        return None;
    }
    let (kind, unnumbered) = if span { (UiGridLineKind::Span, 1) } else { (UiGridLineKind::Line, 0) };
    Some(GridLine { kind, integer: number.unwrap_or(unnumbered), name })
}

/// Whether a word is an integer: digits after one sign at most.
fn is_integer(part: &str) -> bool {
    let unsigned = part.trim_start_matches(['+', '-']);
    let signs = part.bytes().filter(|&c| c == b'+' || c == b'-').count();
    let leading = matches!(part.as_bytes()[0], b'+' | b'-');
    !unsigned.is_empty() && unsigned.bytes().all(|c| c.is_ascii_digit()) && signs <= leading as usize
}

/// An integer (an optional sign and digits), as CSS reads one: beyond int's range, int's ends.
fn css_integer(part: &str) -> i32 {
    match part.parse::<i64>() {
        Ok(n) => n.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        Err(_) if part.starts_with('-') => i32::MIN,
        Err(_) => i32::MAX,
    }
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

    /// poki.com's game page: a dot touching the name after it (Chromium 152 reads three cells in `.igc igc`).
    #[test]
    fn a_dot_and_a_name_that_touch_are_two_cells() {
        assert_eq!(areas("\".igc igc a16\" \".igc igc a16\"").as_deref(), Some("\". igc igc a16\" \". igc igc a16\""));
        assert_eq!(areas("\"a...b\"").as_deref(), Some("\"a . b\""));
        assert_eq!(areas("\"1a auto b\"").as_deref(), Some("\". . b\""));
        for refused in ["\"a b\" \"a\"", "\"a b a\"", "\"a/b\"", "\"\"", "\"a\" b"] {
            assert_eq!(areas(refused), None, "{refused}");
        }
    }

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
