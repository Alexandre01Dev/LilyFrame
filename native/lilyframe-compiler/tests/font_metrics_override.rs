//! An @font-face rule's own measures (CSS Fonts 5 §4): `size-adjust` and the ascent, descent and line gap overrides make
//! another font of the same glyphs, which the page is measured and drawn in; `src: local()` names a face of the machine.
#![cfg(target_os = "macos")]
use lilyframe_compiler::cascade::FaceMetrics;
use lilyframe_compiler::truetype::TrueType;
use lilyframe_compiler::var_instance::with_metrics;

const ARIAL: &str = "/System/Library/Fonts/Supplemental/Arial.ttf";

#[test]
fn a_face_has_the_size_and_the_lines_its_rule_gives() {
    if !std::path::Path::new(ARIAL).is_file() {
        return;
    }
    let own = TrueType::load(ARIAL).unwrap();
    assert_eq!(with_metrics(ARIAL, FaceMetrics::NORMAL), None);
    // next/font's Arial for Inter.
    let fitted = with_metrics(ARIAL, FaceMetrics { size: 1.0706, ascent: Some(0.9049), descent: Some(0.2256), gap: Some(0.0) }).expect("a font");
    let fitted = TrueType::load(&fitted).expect("its file");
    for c in ['a', 'W', 'é'] {
        let (before, after) = (own.advance(c as u32, 100.0).unwrap(), fitted.advance(c as u32, 100.0).unwrap());
        assert!((after - before * 1.0706).abs() < 0.03, "{c}: {before} {after}");
    }
    // To a fraction of a unit of its em: `<code>` of MDN, `size-adjust: 95%`, is as wide as Chromium 152 has it.
    let code = TrueType::load(&with_metrics(ARIAL, FaceMetrics { size: 0.95, ..FaceMetrics::NORMAL }).unwrap()).unwrap();
    for (font, size) in [(&fitted, 1.0706), (&code, 0.95)] {
        let (before, after) = (own.advance('W' as u32, 1000.0).unwrap(), font.advance('W' as u32, 1000.0).unwrap());
        assert!((after - before * size).abs() < 1e-3, "{size}: {before} {after}");
    }
    let (ascent, descent, gap) = fitted.line_metrics(1000.0);
    assert!((ascent - 968.8).abs() < 1.0 && (descent.abs() - 241.5).abs() < 1.0 && gap == 0.0, "{ascent} {descent} {gap}");
    // Its size alone: its lines too.
    let small = TrueType::load(&with_metrics(ARIAL, FaceMetrics { size: 0.5, ..FaceMetrics::NORMAL }).unwrap()).unwrap();
    assert_eq!(small.line_metrics(1000.0), own.line_metrics(500.0));
}
