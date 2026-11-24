//! C ABI for SVG images: LilyFrame's SVG engine (the `lilyframe_svg` crate, native/lilyframe-svg) for hosts that link
//! only this core, as the C# host does. FrogLight links the crate itself, so a picture is drawn by one code everywhere.
//!
//! Both exports are stateless and safe to call from several threads at once; they read the caller's UTF-8 text and
//! write only the caller's buffers.

use std::panic::catch_unwind;
use std::slice;

use super::{BUFFER_TOO_SMALL, INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};

/// Version of the SVG exports, `lf_svg_abi_version`.
pub(crate) const SVG_ABI_VERSION: u32 = 1;

const INVALID_TEXT: u32 = 33;
/// The text is not an SVG document the engine reads (no `svg` root element, malformed XML).
const NOT_SVG: u32 = 48;
/// An SVG document with neither a width and height nor a view box: no natural size.
const NO_SIZE: u32 = 49;
/// A width or height of 0 or over 8192 pixels, or a viewport that is negative, NaN or infinite.
const INVALID_SIZE: u32 = 50;

/// The engine's largest picture side, in pixels.
const MAX_SIDE: u32 = 8192;

/// SVG ABI version. This export cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn lf_svg_abi_version() -> u32 {
    SVG_ABI_VERSION
}

/// The caller's text as UTF-8, or the status to return.
///
/// # Safety
/// As the exports: `svg` holds `svg_length` initialized bytes, live and unmutated during the call.
unsafe fn text<'a>(svg: *const u8, svg_length: usize) -> Result<&'a str, u32> {
    if svg_length == 0 {
        return Err(NOT_SVG);
    }
    if checked_range(svg, svg_length).is_none() {
        return Err(INVALID_ARGUMENT);
    }
    // SAFETY: range checked; the caller guarantees the bytes are initialized and live.
    let bytes = unsafe { slice::from_raw_parts(svg, svg_length) };
    std::str::from_utf8(bytes).map_err(|_| INVALID_TEXT)
}

/// An SVG image's natural size in CSS pixels: its width and height, or with only a view box its ratio fitted in
/// 300×150 (CSS Images 3 §5.2). `LF_SVG_NO_SIZE` for an SVG document with neither (it still draws, at the size of
/// the box it fills), `LF_SVG_NOT_SVG` for a text that is not SVG the engine reads.
///
/// # Safety
/// `svg` holds `svg_length` initialized bytes; `out_width` and `out_height` are live, aligned, writable; no range is
/// mutated or accessed by anyone else during the call, and the outputs overlap neither the text nor each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_svg_natural_size(svg: *const u8, svg_length: usize, out_width: *mut f64, out_height: *mut f64) -> u32 {
    let (Some(w), Some(h)) = (checked_range(out_width, 1), checked_range(out_height, 1)) else { return INVALID_ARGUMENT };
    if overlaps(&w, &h) || checked_range(svg, svg_length).is_some_and(|t| overlaps(&t, &w) || overlaps(&t, &h)) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: the caller's guarantees.
    let text = match unsafe { text(svg, svg_length) } {
        Ok(t) => t,
        Err(status) => return status,
    };
    let Ok(result) = catch_unwind(|| (lilyframe_svg::natural_size(text), lilyframe_svg::is_svg(text))) else { return PANIC };
    match result {
        (Some((width, height)), _) => {
            // SAFETY: both outputs checked live, aligned and disjoint.
            unsafe {
                out_width.write(width);
                out_height.write(height);
            }
            OK
        }
        (None, true) => NO_SIZE,
        (None, false) => NOT_SVG,
    }
}

/// Draws an SVG image at `width`×`height` pixels into `out_rgba` (`width * height * 4` bytes): straight RGBA, top row
/// first, its fully transparent pixels given their visible neighbours' colour (two pixels deep, so that a GPU filtering
/// the picture draws no dark fringe). A document with no view box nor size takes its user units from
/// `viewport_width`×`viewport_height` (the CSS pixels of the box it fills; 0 for the pixels). The buffer is untouched
/// unless the status is `LF_UI_OK`.
///
/// # Safety
/// `svg` holds `svg_length` initialized bytes; `out_rgba` holds `out_length` writable bytes; neither is mutated or
/// accessed by anyone else during the call, and they do not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_svg_render(
    svg: *const u8,
    svg_length: usize,
    width: u32,
    height: u32,
    viewport_width: f64,
    viewport_height: f64,
    out_rgba: *mut u8,
    out_length: usize,
) -> u32 {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return INVALID_SIZE;
    }
    if !(viewport_width.is_finite() && viewport_height.is_finite() && viewport_width >= 0.0 && viewport_height >= 0.0) {
        return INVALID_SIZE;
    }
    let needed = width as usize * height as usize * 4;
    if out_length < needed {
        return BUFFER_TOO_SMALL;
    }
    let Some(out) = checked_range(out_rgba, out_length) else { return INVALID_ARGUMENT };
    if checked_range(svg, svg_length).is_some_and(|t| overlaps(&t, &out)) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: the caller's guarantees.
    let text = match unsafe { text(svg, svg_length) } {
        Ok(t) => t,
        Err(status) => return status,
    };
    let Ok(drawn) = catch_unwind(|| lilyframe_svg::render_in(text, width, height, viewport_width, viewport_height)) else { return PANIC };
    let Some(rgba) = drawn else { return NOT_SVG };
    // SAFETY: the output range is checked writable for out_length ≥ needed bytes and disjoint from the text.
    unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr(), out_rgba, needed) };
    OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_size_and_render_through_the_abi() {
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'><rect width='2' height='2' fill='#ff0000'/></svg>";
        let (mut w, mut h) = (0.0, 0.0);
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_natural_size(svg.as_ptr(), svg.len(), &mut w, &mut h) }, OK);
        assert_eq!((w, h), (4.0, 2.0));
        let sizeless = b"<svg xmlns='http://www.w3.org/2000/svg'/>";
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_natural_size(sizeless.as_ptr(), sizeless.len(), &mut w, &mut h) }, NO_SIZE);
        let html = b"<html/>";
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_natural_size(html.as_ptr(), html.len(), &mut w, &mut h) }, NOT_SVG);
        let mut rgba = vec![0u8; 4 * 2 * 4];
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_render(svg.as_ptr(), svg.len(), 4, 2, 0.0, 0.0, rgba.as_mut_ptr(), rgba.len()) }, OK);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(rgba, lilyframe_svg::render(std::str::from_utf8(svg).unwrap(), 4, 2).unwrap());
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_render(svg.as_ptr(), svg.len(), 4, 2, 0.0, 0.0, rgba.as_mut_ptr(), 8) }, BUFFER_TOO_SMALL);
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_render(svg.as_ptr(), svg.len(), 0, 2, 0.0, 0.0, rgba.as_mut_ptr(), rgba.len()) }, INVALID_SIZE);
        let bad = [0xFFu8, 0xFE];
        // SAFETY: live locals.
        assert_eq!(unsafe { lf_svg_render(bad.as_ptr(), bad.len(), 4, 2, 0.0, 0.0, rgba.as_mut_ptr(), rgba.len()) }, INVALID_TEXT);
    }
}
