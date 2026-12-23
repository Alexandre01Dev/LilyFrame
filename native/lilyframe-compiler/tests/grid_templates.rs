//! Grid templates taken and dropped as Edge 159 does (probed with `CSS.supports` and the longhands they set).
use lilyframe_compiler::compiler::{CompileOptions, compile};

/// The rows and columns a box has after `css`, over `7px` of each.
fn tracks(css: &str) -> (Option<String>, Option<String>) {
    let html = format!("<!DOCTYPE html><style>#g {{ display: grid; grid-template: 7px / 7px; {css} }}</style><div id=g><i>a</i></div>");
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let grid = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("g")).unwrap().grid.clone();
    grid.map_or((None, None), |grid| (grid.rows.clone(), grid.columns.clone()))
}

#[test]
fn either_half_of_a_template_may_be_none() {
    let some = |v: &str| Some(v.to_string());
    for property in ["grid-template", "grid"] {
        assert_eq!(tracks(&format!("{property}: none / 20% 30%")), (None, some("20% 30%")), "{property}");
        assert_eq!(tracks(&format!("{property}: 20px / none")), (some("20px"), None), "{property}");
        assert_eq!(tracks(&format!("{property}: none / none")), (None, None), "{property}");
        for dropped in ["'a b' 10px / none", "none none / 10px", "auto / none 10px"] {
            assert_eq!(tracks(&format!("{property}: {dropped}")), (some("7px"), some("7px")), "{property}: {dropped}");
        }
    }
}

#[test]
fn a_track_list_has_sizes_and_one_list_of_names_between_two() {
    for dropped in ["[a] [b] 30px", "[a][b] 30px", "[a]", "30px [a] [b]", "repeat(2, [a])", "repeat(2, [a] [b] 10px)", "[a] repeat(2, 10px) [b] [c]", "none [a]"] {
        assert_eq!(tracks(&format!("grid-template-columns: {dropped}")).1.as_deref(), Some("7px"), "{dropped}");
    }
    for kept in ["30px [a]", "repeat(2, [a] 10px [b])", "[a] repeat(2, [b] 10px)", "[a b] 10px", "subgrid [a] [b]"] {
        assert_eq!(tracks(&format!("grid-template-columns: {kept}")).1.as_deref(), Some(kept), "{kept}");
    }
}
