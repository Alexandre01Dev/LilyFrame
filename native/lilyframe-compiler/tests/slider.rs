//! A slider's numbers: the values Chromium 152 gives for the same attributes.
use lilyframe_compiler::slider::{Move, Slider, number, text};

fn slider<'a>(attributes: &'a [(&'a str, &'a str)]) -> Slider {
    Slider::of(|name| attributes.iter().find(|(n, _)| *n == name).map(|(_, v)| *v))
}

/// The values its text gives, for each text.
fn values(attributes: &[(&str, &str)], texts: &[&str]) -> Vec<String> {
    let s = slider(attributes);
    texts.iter().map(|t| text(s.value(Some(t)))).collect()
}

#[test]
fn numbers_are_read_as_html_writes_them() {
    for (t, n) in [("5", 5.0), ("-.5", -0.5), ("1e2", 100.0), ("1E-2", 0.01), ("2.50", 2.5), ("007", 7.0), ("1e+1", 10.0)] {
        assert_eq!(number(t), Some(n), "{t}");
    }
    for t in ["", "+5", " 5", "5 ", "5.", ".", "-", "e5", "1e", "1e+", "abc", "Infinity", "NaN", "1e400", "0x10", "--5", "1.2.3"] {
        assert_eq!(number(t), None, "{t}");
    }
    assert!(number("-0").unwrap().is_sign_positive());
}

#[test]
fn a_value_is_in_the_range_and_on_the_steps() {
    assert_eq!(values(&[], &["", "abc", "5.3", "5.5", "-1", "1000"]), ["50", "50", "5", "6", "0", "100"]);
    assert_eq!(values(&[("max", "10"), ("step", "3")], &["", "1.4", "1.5", "8", "10"]), ["6", "0", "3", "9", "9"]);
    assert_eq!(values(&[("min", "0"), ("max", "1"), ("step", "0.1")], &["0.15", "0.31", "0.7", "0.05"]), ["0.2", "0.3", "0.7", "0.1"]);
    assert_eq!(values(&[("min", "5"), ("max", "8"), ("step", "10")], &["7", "100"]), ["5", "5"]);
    // No step falls in the range: the value stays; a range that ends before it starts is its least value alone.
    assert_eq!(values(&[("value", "3"), ("max", "2"), ("step", "10")], &["1.5", "3"]), ["1.5", "2"]);
    assert_eq!(values(&[("min", "10"), ("max", "5")], &["7"]), ["10"]);
    // The steps start from the value it was given when it has no least one.
    assert_eq!(values(&[("value", "3"), ("step", "10")], &["3", "20", "0", "100"]), ["3", "23", "3", "93"]);
    assert_eq!(values(&[("max", "1"), ("step", "ANY")], &["0.12345", "2"]), ["0.12345", "1"]);
    for step in ["0", "-1", "abc"] {
        assert_eq!(slider(&[("step", step)]).step, 1.0, "{step}");
    }
}

#[test]
fn keys_and_places_give_values() {
    let tenths = slider(&[("min", "0"), ("max", "1"), ("step", "0.1")]);
    assert_eq!([Move::More, Move::Less, Move::MuchMore, Move::Most, Move::Least].map(|m| tenths.moved(0.2, m)), [0.3, 0.1, 0.3, 1.0, 0.0]);
    let any = slider(&[("max", "10"), ("step", "any")]);
    assert_eq!([Move::More, Move::MuchLess].map(|m| any.moved(5.0, m)), [5.1, 4.0]);
    assert_eq!([22.0, 39.5, 72.0, 105.0].map(|x| slider(&[("step", "any")]).at(x / 113.0)), [19.4690265486726, 34.9557522123894, 63.716814159292, 92.9203539823009]);
    let short = slider(&[("max", "3")]);
    assert_eq!([Move::MuchMore, Move::MuchLess].map(|m| short.moved(1.0, m)), [2.0, 0.0]);
    assert_eq!([0.0, 0.196, 1.0, 7.0].map(|f| slider(&[]).at(f)), [0.0, 20.0, 100.0, 100.0]);
}

#[test]
fn a_number_is_written_as_a_script_writes_it() {
    for (n, t) in [(0.0, "0"), (0.1 + 0.2, "0.30000000000000004"), (1e-7, "1e-7"), (1.5e-7, "1.5e-7"), (1e21, "1e+21"), (1e20, "100000000000000000000"), (-2.5, "-2.5")] {
        assert_eq!(text(n), t);
    }
}
