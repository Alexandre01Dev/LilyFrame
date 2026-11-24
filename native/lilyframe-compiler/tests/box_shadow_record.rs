//! An element's box-shadow in its bundle record (BOX_SHADOW, 50), what FrogLight draws (lilyframe-host shadow.rs). The
//! C# writer's test (FrogEngine-Csharp LilyBundleBoxShadowTests) expects the same bytes for the same page.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::{prop, record};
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

fn expected() -> Vec<u8> {
    let mut b = vec![2u8];
    // 2px 3px 4px 1px rgba(255, 0, 0, 0.5): the first, on top.
    for v in [2.0f64, 3.0, 4.0, 1.0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&0xFF00_0080u32.to_le_bytes());
    b.push(0);
    // inset 0 0 5px, its colour the element's (navy).
    for v in [0.0f64, 0.0, 5.0, 0.0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&0x0000_80FFu32.to_le_bytes());
    b.push(1);
    b
}

#[test]
fn a_box_shadow_is_written_with_its_colours_resolved() {
    let page = compile(
        "<!doctype html><html><body style='margin:0'>\
         <div id=s style='color: navy; width: 50px; height: 20px; box-shadow: 2px 3px 4px 1px rgba(255, 0, 0, 0.5), inset 0 0 5px'>x</div>\
         <p id=n>none</p></body></html>",
        CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    let find = |id: &str| *order.iter().find(|&&n| page.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    assert_eq!(prop_of(&record(&page.tree, find("s"), &index), prop::BOX_SHADOW), Some(expected()));
    assert_eq!(prop_of(&record(&page.tree, find("n"), &index), prop::BOX_SHADOW), None);
}
