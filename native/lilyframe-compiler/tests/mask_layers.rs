use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::{prop, record};
use std::collections::HashMap;

#[path = "support/nodes.rs"]
mod nodes;
use nodes::prop_of;

const PAGE: &str = "<!doctype html><html><head><style>
  div { width: 100px; height: 50px; padding: 1px; background: red }
  /* YouTube's rim of light, as it writes it. */
  #rim { -webkit-mask: -webkit-linear-gradient(#fff 0 0) content-box, -webkit-linear-gradient(#fff 0 0); -webkit-mask-composite: xor; mask-composite: exclude }
  #beam { mask-image: linear-gradient(transparent, transparent), linear-gradient(#000, #000); mask-clip: padding-box, border-box; mask-composite: intersect }
  #fades { mask: linear-gradient(90deg, transparent, #000), linear-gradient(transparent, #000) no-repeat 0 0 / calc(10px + 10px) 50%; mask-composite: intersect }
  #older { -webkit-mask-image: linear-gradient(#000, transparent); -webkit-mask-composite: source-in }
  #icon { mask: linear-gradient(#000, #000) center / contain no-repeat }
  #reset { mask-composite: exclude; mask-clip: content-box; mask: linear-gradient(#000, transparent) }
  #none { mask: linear-gradient(#000, #000); mask-image: none }
</style></head><body style='margin:0'>
<div id=rim></div><div id=beam></div><div id=fades></div><div id=older></div><div id=icon></div><div id=reset></div><div id=none></div>
</body></html>";

#[test]
fn each_mask_layer_carries_its_boxes_and_its_composite() {
    let page = compile(PAGE, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    let node = |id: &str| *order.iter().find(|&&n| page.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    let layers = |id: &str| prop_of(&record(&page.tree, node(id), &index), prop::MASK_LAYERS);
    assert_eq!(layers("rim"), Some(vec![2, 2, 2, 3, 0, 0, 3]));
    assert_eq!(layers("beam"), Some(vec![2, 0, 1, 2, 0, 0, 2]));
    assert_eq!(layers("fades"), Some(vec![2, 0, 0, 2, 0, 0, 2]));
    assert_eq!(layers("older"), Some(vec![1, 0, 0, 2]));
    // One layer from its border box, added: nothing more to say; and the shorthand puts the longhands back.
    assert_eq!(layers("icon"), None);
    assert_eq!(layers("reset"), None);
    assert!(page.tree[node("none")].mask.is_none());
    let fades = page.tree[node("fades")].mask.as_deref().expect("a mask");
    let under = fades.under.as_deref().expect("a layer under it");
    assert_eq!((under.size.as_str(), under.position.as_str(), under.repeat.as_str()), ("20px 50%", "0 0", "no-repeat"));
    assert_eq!((fades.size.as_str(), fades.repeat.as_str()), ("auto", "repeat"));
    assert_eq!(page.tree[node("icon")].mask.as_deref().map(|m| (m.size.as_str(), m.position.as_str())), Some(("contain", "center")));
}
