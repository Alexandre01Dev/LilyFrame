//! `calc-size()` (CSS Values 5 §10.4) on a box's sizes and their limits: the core's `LF_UI_LENGTH_SIZE` (document ABI 52).
use lilyframe_compiler::ui::UiLength;
use lilyframe_compiler::values::calc_size;

#[test]
fn a_calculation_of_a_keyword_s_size_is_a_sum_or_one_bound() {
    for (value, wanted) in [
        ("calc-size(auto, size)", UiLength::CalcSize(0, 0, 1.0, 0.0, 0.0)),
        ("calc-size(auto, size + 50px)", UiLength::CalcSize(0, 0, 1.0, 50.0, 0.0)),
        ("calc-size(min-content, 2 * (size - 10px) + 5%)", UiLength::CalcSize(1, 0, 2.0, -20.0, 5.0)),
        ("calc-size(max-content, size / 2)", UiLength::CalcSize(2, 0, 0.5, 0.0, 0.0)),
        ("calc-size(fit-content, min(size, 100px))", UiLength::CalcSize(3, 1, 1.0, 0.0, 100.0)),
        ("calc-size(stretch, max(20px, size - 5px))", UiLength::CalcSize(4, 2, 1.0, -5.0, 20.0)),
        ("calc-size(calc-size(auto, size * 2), size + 1px)", UiLength::CalcSize(0, 0, 2.0, 1.0, 0.0)),
        ("calc-size(auto, max(size, 24px, 30px))", UiLength::CalcSize(0, 2, 1.0, 0.0, 30.0)),
        ("calc-size(auto, min(24px, size + 1px, 30px))", UiLength::CalcSize(0, 1, 1.0, 1.0, 24.0)),
        // Of a length, the calculation itself.
        ("calc-size(100px, size / 4 + 5px)", UiLength::Calc(30.0, 0.0)),
        ("calc-size(50%, size + 5px)", UiLength::Calc(5.0, 50.0)),
        ("calc-size(any, 7px)", UiLength::Calc(7.0, 0.0)),
    ] {
        assert_eq!(calc_size(value, true), Some(wanted), "{value}");
    }
}

#[test]
fn what_the_core_cannot_hold_is_not_taken() {
    for value in [
        "calc-size(auto)",
        "calc-size(auto, size, size)",
        "calc-size(none, size)",
        "calc-size(auto, 5)",
        "calc-size(auto, size * size)",
        "calc-size(auto, min(size, 50%))",
        "calc-size(auto, max(size, 9px, size + 1px))",
        "calc-size(auto, clamp(1px, size, 9px))",
        "calc-size(auto, 1px + min(size, 9px))",
        "calc-size(auto, sizes)",
    ] {
        assert_eq!(calc_size(value, true), None, "{value}");
    }
    assert_eq!(calc_size("calc-size(auto, size)", false), None);
    // Nested bases that would write their size out without end.
    let nested = (0..40).fold("auto".to_string(), |basis, _| format!("calc-size({basis}, size + size)"));
    assert_eq!(calc_size(&nested, true), None);
}

/// A long basis written many times (a gigabyte from 200 KB) is not: refused before it is.
#[test]
fn a_calculation_longer_than_its_bound_is_not_written() {
    let long = vec!["1px"; 15_000].join(" + ");
    let sizes = vec!["size"; 14_000].join(" + ");
    let started = std::time::Instant::now();
    for value in [format!("calc-size(calc({long}), {sizes})"), format!("calc-size(calc-size(auto, {long} + size), {sizes})"), format!("calc-size(any, {sizes})")] {
        assert_eq!(calc_size(&value, true), None);
    }
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    let short = vec!["size"; 40].join(" + ");
    assert_eq!(calc_size(&format!("calc-size(calc(1px + 1px), {short})"), true), Some(UiLength::Calc(80.0, 0.0)));
}
