//! A field's text in a box the page draws smaller than it lays it out (`transform: scale`): the clip that holds the text
//! in the field goes where the text is drawn, not where the layout put it. Tadpole's graph at 85 % (Tadpole.Web's blocks):
//! every block's value showed its chip's background and nothing in it — the field's clip stayed at the layout's place,
//! 35 px right and 30 px above the glyphs it held, and the renderer cut every one of them away.
//!
//! Needs Arial (Windows' or macOS's), as the other tests that draw text do.

use std::path::PathBuf;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A page laid out and drawn once: its site (kept for the test's length) and what its frame drew.
fn drawn(name: &str, html: &str) -> (Site, DrawList) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-field-text-scale-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), html).unwrap();
    let site = Site(base.clone());
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default()))
        .expect("the page opens");
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    (site, list)
}

/// The glyphs of the field's value, each where the clip the field put around it holds it: its pen along the line inside
/// the clip across, its baseline inside it down. (A glyph's own box is taller than the line it stands on — the host the
/// tests draw with gives every glyph 11 px from its pen to its baseline, whatever the size — so the top of a glyph at a
/// smaller size may pass the clip's top, as an ascender passing a line box's does in Chromium too.)
fn assert_the_value_shows(list: &DrawList) {
    let glyphs: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Glyph).collect();
    assert!(!glyphs.is_empty(), "the value is drawn at all");
    for g in glyphs {
        let clip = list.clips[g.clip.max(0) as usize];
        let (r, c) = (g.rect, clip);
        assert!(
            r.x >= c.x - 0.51 && r.right() <= c.right() + 0.51 && r.bottom() >= c.y - 0.51 && r.bottom() <= c.bottom() + 0.51,
            "a glyph of the value at {:?} is cut away by its clip {:?}",
            r,
            c
        );
    }
}

#[test]
fn a_value_a_scaled_page_squeezes_is_drawn_inside_the_clip_that_holds_it() {
    let (_site, list) = drawn(
        "scaled",
        "<!doctype html><html><body style=\"margin:0\">\
         <div style=\"transform: scale(0.5); transform-origin: 0 0; width: 200px\"><input value=\"null\"></div></body></html>",
    );
    assert_the_value_shows(&list);
}

#[test]
fn a_value_a_page_draws_as_it_lays_it_out_is_drawn_inside_the_clip_that_holds_it() {
    let (_site, list) = drawn(
        "plain",
        "<!doctype html><html><body style=\"margin:0\"><input value=\"null\"></body></html>",
    );
    assert_the_value_shows(&list);
}

/// Wherever its line begins: the clip is the field's own content box, not one that begins with the text (its first letter
/// was cut away under a `text-indent` below zero, and nothing of a long value at the field's end).
#[test]
fn a_value_aligned_elsewhere_is_clipped_at_its_fields_edges() {
    for align in ["left", "center", "right"] {
        for indent in ["0", "20px", "-8px"] {
            for scale in [1.0, 0.5] {
                let page = format!(
                    "<!doctype html><html><body style=\"margin:0\"><div style=\"transform: scale({scale}); transform-origin: 0 0; width: 200px\">\
                     <input value=\"null\" style=\"display: block; box-sizing: border-box; width: 200px; border: 1px solid; padding: 2px 10px; \
                     text-align: {align}; text-indent: {indent}\"></div></body></html>"
                );
                let (_site, list) = drawn(&format!("aligned-{align}{indent}{scale}"), &page);
                let glyphs: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Glyph).collect();
                assert_eq!(glyphs.len(), 4, "{align} {indent} {scale}: the value is drawn");
                for g in glyphs {
                    let clip = list.clips[g.clip.max(0) as usize];
                    assert!((clip.x - 11.0 * scale as f32).abs() < 0.6, "{align} {indent} {scale}: its clip is {clip:?}");
                    assert!((clip.right() - 189.0 * scale as f32).abs() < 0.6, "{align} {indent} {scale}: its clip is {clip:?}");
                    // (Its pen: the glyphs of this host are 8 px wide whatever their letter.)
                    if align != "left" || indent != "-8px" {
                        assert!(g.rect.x >= clip.x - 0.51 && g.rect.x < clip.right(), "{align} {indent} {scale}: a glyph at {:?}, its clip {clip:?}", g.rect);
                    }
                }
            }
        }
    }
}
