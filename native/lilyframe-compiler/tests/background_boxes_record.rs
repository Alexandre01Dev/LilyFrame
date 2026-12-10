//! Each background layer's origin and clip box in its bundle record (BACKGROUND_BOXES, 59): a gradient border, a
//! padding-box layer over a border-box one, carries them; a background whose layers all start at the padding box and are
//! clipped as the element's background-clip says does not.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::{prop, record};
use std::collections::HashMap;

#[path = "support/nodes.rs"]
mod nodes;
use nodes::prop_of;

const PAGE: &str = "<!doctype html><html><head><style>
  div { width: 100px; height: 50px; border: 3px solid transparent }
  #ring { background: linear-gradient(#222, #222) padding-box, linear-gradient(45deg, #00d68f, #33ccff) border-box }
  #two { background: linear-gradient(red, blue) content-box padding-box }
  #longhands { background-image: linear-gradient(red, blue), linear-gradient(green, green); background-clip: content-box, border-box; background-origin: border-box }
  #plain { background: linear-gradient(red, blue) }
  #clipped { background: linear-gradient(red, blue); background-clip: padding-box }
</style></head><body style='margin:0'>
<div id=ring></div><div id=two></div><div id=longhands></div><div id=plain></div><div id=clipped></div>
</body></html>";

#[test]
fn each_background_layer_carries_its_own_boxes() {
    let page = compile(PAGE, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    let boxes = |id: &str| {
        let n = *order.iter().find(|&&n| page.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        prop_of(&record(&page.tree, n, &index), prop::BACKGROUND_BOXES)
    };
    // Top layer first: (origin, clip), 0 border box, 1 padding box, 2 content box.
    assert_eq!(boxes("ring"), Some(vec![2, 1, 1, 0, 0]));
    assert_eq!(boxes("two"), Some(vec![1, 2, 1]));
    assert_eq!(boxes("longhands"), Some(vec![2, 0, 2, 0, 0]));
    assert_eq!(boxes("plain"), None);
    assert_eq!(boxes("clipped"), None);
}
