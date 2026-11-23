//! What every LilyFrame host does around the core, once, for every host (LILYFRAME_PLAN.md §2: `desktop-light` and
//! `desktop-managed`): the page bundle and its precomputed CSS states, the core document built from it, Chromium's
//! scrolling, the scrollbar, text selection, form fields, the cursor, and a draw list in CSS's painting order.
//! FrogLight (Rust, no .NET) links it directly; the FrogEngine C# host can call the same logic through the C ABI in
//! `ffi` (`include/lilyframe_host.h`), becoming a thin layer over it.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod bundle;
pub mod bytecode;
pub mod core;
pub mod document;
pub mod draw;
pub mod ffi;
pub mod field;
pub mod images;
pub mod inflate;
mod input;
pub mod json;
pub mod page;
pub mod paint;
pub mod paint_order;
pub mod raster;
pub mod scripts;
pub mod scroll;
pub mod scrollbar;
pub mod selection;
pub mod style;
pub mod truetype;
pub mod view;

pub use input::{Pointer, PointerKind, keys};

use std::collections::HashMap;

/// A page read from its bundle, ready to show: the view and the bundle's images (kept packed until uploaded).
pub struct Opened {
    pub view: view::View,
    pub images: HashMap<String, bundle::BundleImage>,
    pub meta: HashMap<String, String>,
    pub viewport: (f64, f64),
    /// The page's scripts as QuickJS bytecode, for the JS bridge (`lfjs_load_bytecode`).
    pub scripts: Vec<bytecode::Bytecode>,
    /// The page's DOM for its scripts (`DOMS`), if any.
    pub dom: Option<scripts::Dom>,
}

/// Reads a bundle and builds its page and document (not laid out yet: the first frame does).
pub fn open(path: &std::path::Path, options: Option<view::ViewOptions>) -> Result<Opened, String> {
    let mut bundle = bundle::Bundle::read_file(path)?;
    let page = page::Page::from_bundle(&bundle)?;
    let default_file = bundle.faces.iter().find(|f| f.0.is_empty()).map(|f| f.1.clone()).unwrap_or_default();
    let default_file = if default_file.is_empty() { "C:/Windows/Fonts/times.ttf".to_owned() } else { default_file };
    let faces: HashMap<String, String> = bundle.faces.iter().filter(|f| !f.0.is_empty()).cloned().collect();
    let fonts = document::FontFiles::new(default_file, faces);
    let doc = document::Document::new(fonts, page.nodes.len()).map_err(|e| e.0)?;
    let mut options = options.unwrap_or_default();
    if let Some(bar) = bundle.scrollbar.take() {
        options.scrollbar = bar;
    }
    if let Some(bg) = bundle.meta_rgba("selection.background") {
        options.selection.background = bg;
    }
    if let Some(text) = bundle.meta_rgba("selection.text") {
        options.selection.text = text;
    }
    if let Some(t) = bundle.meta.get("selection.trailing-whitespace") {
        options.selection.select_trailing_whitespace = t == "1";
    }
    let viewport = (bundle.meta_f64("viewport.width").unwrap_or(1100.0), bundle.meta_f64("viewport.height").unwrap_or(720.0));
    let mut view = view::View::new(page, doc, options);
    if let Some(y) = bundle.meta_f64("scroll").filter(|&y| y > 0.0) {
        view.set_scroll_y(y as f32);
    }
    Ok(Opened {
        view,
        images: std::mem::take(&mut bundle.images),
        meta: std::mem::take(&mut bundle.meta),
        viewport,
        scripts: std::mem::take(&mut bundle.scripts),
        dom: bundle.dom.take(),
    })
}
