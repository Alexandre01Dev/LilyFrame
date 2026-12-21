use super::*;

/// Records what a parse reports.
#[derive(Default)]
struct Record(Vec<String>);

impl TrackSink for Record {
    fn name(&mut self, name: &str) {
        self.0.push(format!("name {name}"));
    }
    fn end_names(&mut self) {
        self.0.push("]".into());
    }
    fn track(&mut self, size: TrackSize) {
        self.0.push(format!("{:?} {:?}", size.min, size.max));
    }
    fn repeat(&mut self, count: Repeat) {
        self.0.push(format!("repeat {count:?}"));
    }
    fn end_repeat(&mut self) {
        self.0.push(")".into());
    }
    fn subgrid(&mut self) {
        self.0.push("subgrid".into());
    }
}

impl AreaSink for Record {
    fn size(&mut self, rows: u32, columns: u32) {
        self.0.push(format!("{rows} x {columns}"));
    }
    fn area(&mut self, name: &str, rows: (u32, u32), columns: (u32, u32)) {
        self.0.push(format!("{name} {rows:?} {columns:?}"));
    }
}

fn tracks(text: &str) -> Result<Vec<String>, GridError> {
    let mut record = Record::default();
    track_list(text, &mut record).map(|()| record.0)
}

fn area_list(text: &str) -> Result<Vec<String>, GridError> {
    let mut record = Record::default();
    areas(text, &mut record, &mut AreaScratch::default()).map(|()| record.0)
}

#[test]
fn track_lists_parse_into_names_sizes_and_repeats() {
    assert_eq!(tracks(""), Ok(vec![]));
    assert_eq!(tracks("  none "), Ok(vec![]));
    assert_eq!(
        tracks("1fr 4fr 1fr").unwrap(),
        ["Auto Fr(1.0)", "Auto Fr(4.0)", "Auto Fr(1.0)"]
    );
    assert_eq!(
        tracks("[a] 100px [b c] minmax(10px, 1fr) fit-content(50%) auto min-content max-content 0 12.5% .5fr")
            .unwrap(),
        [
            "name a",
            "]",
            "Length(100.0) Length(100.0)",
            "name b",
            "name c",
            "]",
            "Length(10.0) Fr(1.0)",
            "Auto FitContentPercent(50.0)",
            "Auto Auto",
            "MinContent MinContent",
            "MaxContent MaxContent",
            "Length(0.0) Length(0.0)",
            "Percent(12.5) Percent(12.5)",
            "Auto Fr(0.5)",
        ]
    );
    assert_eq!(
        tracks("[full-start] repeat(auto-fill, [col] minmax(100px, 1fr)) 20px [full-end]").unwrap(),
        [
            "name full-start",
            "]",
            "repeat AutoFill",
            "name col",
            "]",
            "Length(100.0) Fr(1.0)",
            ")",
            "Length(20.0) Length(20.0)",
            "name full-end",
            "]",
        ]
    );
    assert_eq!(
        tracks("repeat( 3 , 1fr auto )").unwrap(),
        ["repeat Count(3)", "Auto Fr(1.0)", "Auto Auto", ")"]
    );
    assert!(tracks("repeat(auto-fit, 200px)").is_ok());
    // Any positive count, past `u32::MAX` as `u32::MAX` (the layout stops at `MAX_GRID_LINE` tracks).
    assert_eq!(
        tracks("repeat(10001, 1px)").unwrap()[0],
        "repeat Count(10001)"
    );
    assert_eq!(
        tracks("repeat(99999999999999, 1px)").unwrap()[0],
        format!("repeat Count({})", u32::MAX)
    );
    assert!(tracks("fit-content(120px) minmax(auto, 50%)").is_ok());
}

#[test]
fn track_lists_refuse_what_css_refuses() {
    for text in [
        "10",
        "-1px",
        "1e3px",
        "10px10px",
        "10em",
        "minmax(1fr, 2fr)",
        "minmax(10px 1fr)",
        "fit-content(1fr)",
        "repeat(0, 1px)",
        "repeat(2, )",
        "repeat(2 1px)",
        "[span] 1px",
        "[auto]",
        "[a 1px",
        "[1a] 1px",
        "none 1px",
        "1px none",
        "auto(",
    ] {
        assert_eq!(tracks(text), Err(GridError::Syntax), "{text}");
    }
    for text in [
        "repeat(auto-fill, 1fr)",
        "repeat(auto-fill, 10px) 1fr",
        "repeat(auto-fill, 10px) repeat(auto-fit, 10px)",
        "repeat(auto-fill, minmax(auto, 1fr))",
        "repeat(auto-fit, 10px) repeat(2, auto)",
    ] {
        assert_eq!(tracks(text), Err(GridError::AutoRepeat), "{text}");
    }
    // A subgrid's list: names only, one list a line, repeats of them.
    assert_eq!(tracks("subgrid"), Ok(vec!["subgrid".to_string()]));
    assert_eq!(
        tracks(" subgrid [a] [] repeat(2, [b c])"),
        Ok([
            "subgrid",
            "name a",
            "]",
            "]",
            "repeat Count(2)",
            "name b",
            "name c",
            "]",
            ")"
        ]
        .map(String::from)
        .to_vec())
    );
    assert!(tracks("subgrid repeat(auto-fill, [a] [b]) [c]").is_ok());
    assert!(is_subgrid("  subgrid [a]") && !is_subgrid("subgrids") && !is_subgrid("10px"));
    for text in [
        "subgrid 10px",
        "subgrid repeat(2, 10px)",
        "subgrid repeat(2, )",
        "subgrid repeat(auto-fit, [a])",
        "10px subgrid",
        "subgrid subgrid",
    ] {
        assert_eq!(tracks(text), Err(GridError::Syntax), "{text}");
    }
    assert_eq!(
        tracks("subgrid repeat(auto-fill, [a]) repeat(auto-fill, [b])"),
        Err(GridError::AutoRepeat)
    );
    // A fixed size at either end will do.
    assert!(tracks("repeat(auto-fill, minmax(10px, auto)) minmax(min-content, 50%)").is_ok());
}

#[test]
fn auto_tracks_are_sizes_only() {
    let mut record = Record::default();
    auto_tracks("", &mut record).unwrap();
    assert_eq!(record.0, ["Auto Auto"]);
    let mut record = Record::default();
    auto_tracks("100px minmax(10px, auto)", &mut record).unwrap();
    assert_eq!(
        record.0,
        ["Length(100.0) Length(100.0)", "Length(10.0) Auto"]
    );
    assert_eq!(auto_tracks("[a] 1px", &mut Check), Err(GridError::Syntax));
    assert_eq!(
        auto_tracks("repeat(2, 1px)", &mut Check),
        Err(GridError::Syntax)
    );
}

#[test]
fn template_areas_are_rectangles() {
    assert_eq!(area_list("").unwrap(), ["0 x 0"]);
    assert_eq!(area_list("none").unwrap(), ["0 x 0"]);
    assert_eq!(
        area_list("\"head head side\" \"main main side\" \". . side\"").unwrap(),
        [
            "3 x 3",
            "head (0, 1) (0, 2)",
            "side (0, 3) (2, 3)",
            "main (1, 2) (0, 2)",
        ]
    );
    // Runs of dots are one cell each; a name after dots is another cell.
    assert_eq!(
        area_list("\"a ... b\"\n\"a .. b\"").unwrap(),
        ["2 x 3", "a (0, 2) (0, 1)", "b (0, 2) (2, 3)"]
    );
    for text in [
        "\"a a\" \"a .\"",
        "\"a b\" \"b a\"",
        "\"a a\" \"b\"",
        "\"a . a\"",
        "\"\"",
        "\"a\" b",
        "\"a",
        "\"1a\"",
    ] {
        assert!(area_list(text).is_err(), "{text}");
    }
}

#[test]
fn names_are_identifiers() {
    for name in ["a", "full-start", "_x", "-x", "--x", "é", "a1"] {
        assert!(is_name(name), "{name}");
    }
    for name in ["", "1a", "-1", "span", "auto", "a b", "a.", "-"] {
        assert!(!is_name(name), "{name}");
    }
}

/// A math function of a percentage and lengths (document ABI 51) is a breadth wherever a percentage is: a track, either
/// end of `minmax()`, `fit-content()`'s argument, and a fixed size beside an automatic repeat.
#[test]
fn math_functions_are_breadths() {
    use crate::flex::{Bound, Length};
    let calc = |px, percent| Breadth::Math(Length::Calc { px, percent, nonnegative: true });
    let bounded = |bound, px, percent, limit| Breadth::Math(Length::Bounded { bound, px, percent, limit, nonnegative: true });
    for (text, breadth) in [
        ("calc(50% + -10px)", calc(-10.0, 50.0)),
        ("calc( -.5% + 100px )", calc(100.0, -0.5)),
        ("min(100% + 0px, 250px)", bounded(Bound::Min, 0.0, 100.0, 250.0)),
        ("max(5% + 1.5px , 20px)", bounded(Bound::Max, 1.5, 5.0, 20.0)),
        ("clamp(10px, 5%, 20px)", bounded(Bound::Clamp, 10.0, 5.0, 20.0)),
    ] {
        assert_eq!(tracks(text).unwrap(), [format!("{breadth:?} {breadth:?}")], "{text}");
        let fitted = match breadth {
            Breadth::Math(length) => Breadth::FitContentMath(length),
            other => other,
        };
        assert_eq!(tracks(&format!("fit-content({text})")).unwrap(), [format!("Auto {fitted:?}")], "{text}");
        assert_eq!(tracks(&format!("minmax({text}, 1fr)")).unwrap(), [format!("{breadth:?} Fr(1.0)")], "{text}");
        assert!(tracks(&format!("repeat(auto-fit, minmax({text}, 1fr)) {text}")).is_ok(), "{text}");
    }
    for text in [
        "calc(50%)",
        "calc(10px + 50%)",
        "calc(50% - 10px)",
        "calc(50% + 10)",
        "min(50%, 10px)",
        "min(50% + 0px, 10%)",
        "clamp(10px, 5% + 1px, 20px)",
        "clamp(10px, 5%)",
        "calc(50% + 10px",
        "calc(--5% + 10px)",
        "min-content(1px)",
        "fit-content(1fr)",
        "fit-content(auto)",
    ] {
        assert_eq!(tracks(text), Err(GridError::Syntax), "{text}");
    }
}
