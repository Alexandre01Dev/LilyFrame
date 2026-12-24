//! Experimental LilyFrame UI core: fixed-box layout and the retained document behind the C ABI, and `flex`, the
//! flexbox engine ported from L5 that they will move onto. The core is safe Rust; raw memory is confined to `ffi`.
#![deny(unsafe_op_in_unsafe_fn)]

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

#[cfg(not(target_pointer_width = "64"))]
compile_error!("The experimental LilyFrame UI ABI requires a 64-bit target");

mod bidi;
pub mod breaks;
mod ffi;
pub mod flex;
pub mod grid;
mod inline;
mod layout;
pub mod retained;
#[cfg(test)]
mod test_alloc;
pub mod text;

pub use ffi::{
    UiContext, UiDocumentHandle, UiTextFont, lf_ui_abi_version, lf_ui_context_create,
    lf_ui_context_destroy, lf_ui_context_layout_batch, lf_ui_document_abi_version,
    lf_ui_document_add_font, lf_ui_document_apply, lf_ui_document_create, lf_ui_document_cursor_at,
    lf_ui_document_destroy, lf_ui_document_focused, lf_ui_document_hit_test,
    lf_ui_document_inline_containing_block, lf_ui_document_sticky_room, lf_ui_hyphen, lf_ui_document_key_events, lf_ui_document_node_states,
    lf_ui_document_pointer_events,
    lf_ui_document_read_accessibility, lf_ui_document_read_boxes, lf_ui_document_read_paint,
    lf_ui_document_is_at, lf_ui_document_read_client_rects, lf_ui_document_read_parts,
    lf_ui_document_read_places,
    lf_ui_document_read_scene, lf_ui_document_read_styles, lf_ui_document_read_tree, lf_ui_document_remove_font,
    lf_ui_document_replace_font, lf_ui_document_scroll_states, lf_ui_document_set_anchors, lf_ui_document_set_paint_scale, lf_ui_document_set_paint_window,
    lf_ui_document_set_scroll,
    lf_svg_abi_version, lf_svg_natural_size, lf_svg_render,
    lf_ui_layout_batch, lf_ui_text_abi_version, lf_ui_text_font_create, lf_ui_text_font_destroy,
    lf_ui_text_measure,
};
pub use layout::{
    COLUMN, LayoutError, MAX_COORDINATE, MAX_DEPTH, MAX_NODES, ROOT, ROW, Scene, UiNode, UiRect,
    layout,
};
