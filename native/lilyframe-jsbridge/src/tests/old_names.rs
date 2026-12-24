//! Properties written by their old names in an element's style: the property's own declaration, read by both names, as
//! Chromium 152 has it (measured 24 December 2026; the table is the compiler's `old_names.txt`).
use super::*;

/// What is written, then the style as it is written back.
const WRITTEN: &[(&str, &str)] = &[
    ("-webkit-background-size: 30px", "background-size: 30px 30px;"),
    ("-webkit-background-size: 30px 40px, 50%", "background-size: 30px 40px, 50% 50%;"),
    ("-webkit-background-size: cover", "background-size: cover;"),
    ("-webkit-border-radius: 10px 20px", "border-radius: 10px / 20px;"),
    ("-webkit-border-radius: 10px 20px 30px", "border-radius: 10px 20px 30px;"),
    ("-webkit-perspective: 33", "perspective: 33px;"),
    ("-webkit-filter: blur(3px)", "filter: blur(3px);"),
    ("-webkit-clip-path: none", "clip-path: none;"),
    ("-webkit-border-end: 5px solid red", "border-inline-end: 5px solid red;"),
    ("-webkit-column-break-after: avoid", "break-after: avoid;"),
    ("-webkit-column-break-after: column", ""),
    ("-webkit-column-gap: normal", "column-gap: normal;"),
    ("page-break-after: always", "break-after: page;"),
    ("page-break-after: left", "break-after: left;"),
    ("page-break-after: recto", ""),
    ("page-break-inside: avoid-column", ""),
    ("grid-gap: 5px 6px", "gap: 5px 6px;"),
    ("-webkit-box-shadow: red 1px 2px; box-shadow: none", "box-shadow: none;"),
    ("box-shadow: none; -webkit-box-shadow: red 1px 2px", "box-shadow: red 1px 2px;"),
    ("-webkit-line-clamp: 3", "-webkit-line-clamp: 3;"),
    ("-webkit-appearance: textfield", "appearance: textfield;"),
];

#[test]
fn an_old_name_writes_the_propertys_own_declaration() {
    let w = World::new();
    w.eval("globalThis.e = document.createElement('div'); globalThis.said = (css) => { e.removeAttribute('style'); e.style.cssText = css; return e.style.cssText; }");
    for (written, kept) in WRITTEN {
        let css = written.replace('\'', "\\'");
        assert_eq!(w.eval(&format!("said('{css}')")), *kept, "{written}");
    }
    for (code, said) in [
        ("said(''); e.style.webkitBoxShadow = 'red 1px 2px'; e.style.cssText + '|' + e.style.boxShadow", "box-shadow: red 1px 2px;|red 1px 2px"),
        ("said(''); e.style.setProperty('-webkit-filter', 'blur(3px)'); [e.style.filter, e.style.webkitFilter, e.style.WebkitFilter, e.style.getPropertyValue('-webkit-filter'), e.style[0], e.getAttribute('style')].join('|')", "blur(3px)|blur(3px)|blur(3px)|blur(3px)|filter|filter: blur(3px);"),
        ("e.style.removeProperty('-webkit-filter') + '|' + e.style.cssText", "blur(3px)|"),
        ("e.style.gridGap = '3px'; e.style.cssText + '|' + e.style.gap", "gap: 3px;|3px"),
        ("said(''); e.style.wordWrap = 'break-word'; e.style.cssText + '|' + e.style.overflowWrap", "overflow-wrap: break-word;|break-word"),
        ("said(''); e.style.setProperty('page-break-before', 'always', 'important'); e.style.cssText + e.style.getPropertyPriority('page-break-before')", "break-before: page !important;important"),
        ("['webkitFilter', 'WebkitFilter', '-webkit-filter', 'webkitLogicalWidth', 'epubWordBreak', 'gridGap', 'wordWrap'].map((n) => n in e.style).join()", "true,true,true,true,true,true,true"),
    ] {
        assert_eq!(w.eval(code), said, "{code}");
    }
}
