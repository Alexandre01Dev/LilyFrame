//! CSS Grid's values as the core reads them (the C# `HtmlCssCompiler.Grid.cs`).
#![allow(unused_variables)]

use crate::node::GridLine;
use crate::ui::UiGridFlow;

pub fn tracks(value: &str, auto_tracks: bool) -> Option<String> {
    todo!("Grid.Tracks")
}

pub fn areas(value: &str) -> Option<String> {
    todo!("Grid.Areas")
}

pub fn template(value: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    todo!("Grid.Template")
}

pub fn line(value: &str) -> Option<GridLine> {
    todo!("Grid.Line")
}

pub fn omitted(start: &GridLine) -> GridLine {
    todo!("Grid.Omitted")
}

#[allow(clippy::type_complexity)]
pub fn shorthand(value: &str) -> Option<(Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, UiGridFlow)> {
    todo!("Grid.Shorthand")
}
