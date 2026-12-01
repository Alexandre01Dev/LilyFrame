//! A scrolling box's own bars in its bundle record (SCROLLBAR, 53), what FrogLight draws them with (lilyframe-host
//! `ScrollbarStyle::styled`): `scrollbar-width: none` or a `::-webkit-scrollbar` not drawn hides them, `thin` and
//! `scrollbar-color` restyle them, `::-webkit-scrollbar-thumb` gives the page's own. Only a box that scrolls carries it.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::{prop, record, scrollbar_flag};
use std::collections::HashMap;

fn prop_of(record: &[u8], tag: u16) -> Option<Vec<u8>> {
    let count = u16::from_le_bytes([record[0], record[1]]) as usize;
    let mut at = 2;
    for _ in 0..count {
        let t = u16::from_le_bytes([record[at], record[at + 1]]);
        let length = i32::from_le_bytes(record[at + 2..at + 6].try_into().unwrap()) as usize;
        if t == tag {
            return Some(record[at + 6..at + 6 + length].to_vec());
        }
        at += 6 + length;
    }
    None
}

/// The payload: its flags, its colours, its thumb's radius and inset.
fn payload(flags: u8, colours: &[u32], radius: f32, inset: f32) -> Vec<u8> {
    let mut b = vec![flags];
    for c in colours {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.extend_from_slice(&radius.to_le_bytes());
    b.extend_from_slice(&inset.to_le_bytes());
    b
}

const PAGE: &str = "<!doctype html><html><head><style>
  div { width: 100px; height: 50px; overflow: auto }
  div > p { height: 400px; margin: 0 }
  #none { scrollbar-width: none }
  #thin { scrollbar-width: thin; scrollbar-color: red blue }
  .w::-webkit-scrollbar { width: 8px }
  .w::-webkit-scrollbar-thumb { background: #888888; border-radius: 6px; border: 2px solid transparent; background-clip: padding-box }
  .w::-webkit-scrollbar-thumb:hover { background: #555555 }
  #gone::-webkit-scrollbar { display: none }
  #visible { overflow: visible; scrollbar-width: thin }
</style></head><body style='margin:0'>
<div id=none><p></p></div><div id=thin><p></p></div><div id=webkit class=w><p></p></div>
<div id=gone><p></p></div><div id=plain><p></p></div><div id=visible><p></p></div>
</body></html>";

#[test]
fn a_scrolling_box_carries_its_own_bars() {
    let page = compile(PAGE, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    let bar = |id: &str| {
        let n = *order.iter().find(|&&n| page.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        prop_of(&record(&page.tree, n, &index), prop::SCROLLBAR)
    };
    use scrollbar_flag::*;
    assert_eq!(bar("none"), Some(payload(HIDDEN, &[], 0.0, 0.0)), "scrollbar-width: none");
    assert_eq!(bar("thin"), Some(payload(THIN | THUMB | TRACK, &[0xFF0000FF, 0x0000FFFF], 0.0, 0.0)), "thin, red on blue");
    assert_eq!(bar("webkit"), Some(payload(WEBKIT | THUMB | THUMB_HOVER, &[0x888888FF, 0x555555FF], 6.0, 2.0)), "::-webkit-scrollbar-thumb");
    assert_eq!(bar("gone"), Some(payload(HIDDEN, &[], 0.0, 0.0)), "::-webkit-scrollbar {{ display: none }}");
    assert_eq!(bar("plain"), None, "the window's look");
    assert_eq!(bar("visible"), None, "a box that does not scroll has no bars");
}
