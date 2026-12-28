//! An SVG image's sides, and its pixels for a canvas to draw: `__dom.svgInfo(source)` and `__dom.svgDraw(source, spec, out)`,
//! by the engine the hosts draw their pages' SVG with (native/lilyframe-svg), linked in as the host's image decoder is
//! (`decode`). A canvas draws one as Blink does: the shapes themselves at the pixels it covers, not a picture of its size made
//! larger; so what is asked for is an area of it, at the pixels wanted (0864-canvas.js, `drawSvg`).

use std::collections::HashMap;

use super::{bytes_of, decode, unbase64};
use lilyframe_svg::{Picture, Sides};

/// The most pixels one drawing has (each is four bytes here, then as many in the page's array).
const MOST_PIXELS: u64 = 1 << 26;

/// An SVG file's text: UTF-8, with its mark or without, or UTF-16 by its mark.
fn text_of(bytes: &[u8]) -> String {
    let units = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| of([b[0], b[1]])).collect::<Vec<_>>());
    match bytes {
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8_lossy(text).into_owned(),
        [0xFF, 0xFE, ..] => units(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => units(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// What an SVG's root says of its size, in CSS pixels: its width, its height, and its view box's ratio, each -1 where it says
/// none (`lilyframe_svg::Sides`); None for what is no SVG.
pub fn info(source: &[u8], in_base64: bool) -> Option<[f64; 3]> {
    let Sides { width, height, ratio } = lilyframe_svg::sides(&text_of(&bytes_of(source, in_base64)?))?;
    Some([width, height, ratio].map(|side| side.filter(|v| v.is_finite()).unwrap_or(-1.0)))
}

/// The bytes of a `data:` address, and its type.
fn data_of(address: &str) -> Option<(String, Vec<u8>)> {
    let rest = address.get(..5).filter(|scheme| scheme.eq_ignore_ascii_case("data:")).map(|_| &address[5..])?;
    let (head, body) = rest.split_once(',')?;
    let mut bytes = Vec::with_capacity(body.len());
    let mut at = body.as_bytes();
    while let Some((&c, after)) = at.split_first() {
        let hex = |i: usize| after.get(i).and_then(|&h| (h as char).to_digit(16));
        if let (b'%', Some(high), Some(low)) = (c, hex(0), hex(1)) {
            bytes.push((high << 4 | low) as u8);
            at = &after[2..];
        } else {
            bytes.push(c);
            at = after;
        }
    }
    let kind = head.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let in_base64 = head.rsplit(';').next().is_some_and(|last| last.trim().eq_ignore_ascii_case("base64"));
    Some((kind, if in_base64 { unbase64(&bytes)? } else { bytes }))
}

/// The pictures an SVG image's `image`s show: those of its `data:` addresses alone, for an image's file reads no other
/// (Chromium's isolated SVG images).
fn pictures(text: &str) -> HashMap<String, Picture> {
    let mut found = HashMap::new();
    for href in lilyframe_svg::image_hrefs(text) {
        let Some((kind, bytes)) = data_of(&href) else { continue };
        let picture = if kind == "image/svg+xml" {
            Picture::Svg(text_of(&bytes).into())
        } else {
            let Some(decoded) = decode::decode(&bytes) else { continue };
            let (width, height, rgba) = decode::as_shown(decoded, decode::orientation(&bytes));
            Picture::Pixels(width as usize, height as usize, rgba.into())
        };
        found.insert(href, picture);
    }
    found
}

/// How much of the pixel `i` of `count` is in the image, whose `side` CSS pixels lie where `from` to `to` are drawn.
fn covered(i: usize, count: usize, side: f64, from: f64, to: f64) -> f64 {
    let scale = count as f64 / (to - from);
    let (start, end) = ((0.0 - from) * scale, (side - from) * scale);
    let covered = (end.min(i as f64 + 1.0) - start.max(i as f64)).clamp(0.0, 1.0);
    // (A side that falls on a pixel's edge but for the last digits of the numbers.)
    if covered > 0.9999 { 1.0 } else if covered < 0.0001 { 0.0 } else { covered }
}

/// What `__dom.svgDraw` does: an area of the SVG image into `out`, straight RGBA as Chromium gives it back
/// (`decode::canonical`). `spec`: how many pixels wide `out` is; the image's width and height in CSS pixels; the area drawn,
/// its left, top, right and bottom in them (it may reach past the image, which draws nothing there: an edge within a pixel
/// covers its share of it, as Blink's clip does). False, `out` left as it is, when nothing is drawn.
pub fn draw_into(source: &[u8], in_base64: bool, spec: &[f64], out: &mut [u8]) -> bool {
    let &[across, width, height, left, top, right, bottom] = spec else { return false };
    let real = spec.iter().all(|v| v.is_finite()) && across >= 1.0 && width > 0.0 && height > 0.0 && right > left && bottom > top;
    if !real || out.is_empty() || out.len() as u64 > MOST_PIXELS * 4 {
        return false;
    }
    let across = across as usize;
    let down = out.len() / 4 / across;
    if across.checked_mul(down).and_then(|n| n.checked_mul(4)) != Some(out.len()) {
        return false;
    }
    let Some(text) = bytes_of(source, in_base64).map(|bytes| text_of(&bytes)) else { return false };
    let pictures = pictures(&text);
    // (On this thread: the host's has the threads that share a large picture, and a second set of them would only take memory.)
    let drawn = lilyframe_svg::with_images(Box::new(move |href| pictures.get(href).cloned()), || {
        lilyframe_svg::on_this_thread(|| lilyframe_svg::render_area(&text, across as u32, down as u32, width, height, [left, top, right, bottom]))
    });
    let Some(mut rgba) = drawn.filter(|rgba| rgba.len() == out.len()) else { return false };
    let columns: Vec<f64> = (0..across).map(|x| covered(x, across, width, left, right)).collect();
    for (y, row) in rgba.chunks_exact_mut(across * 4).enumerate() {
        let of_row = covered(y, down, height, top, bottom);
        for (pixel, of_column) in row.chunks_exact_mut(4).zip(&columns) {
            let share = of_row * of_column;
            if share < 1.0 {
                pixel[3] = (f64::from(pixel[3]) * share).round() as u8;
            }
        }
    }
    decode::canonical(&mut rgba);
    out.copy_from_slice(&rgba);
    lilyframe_svg::recycle(rgba);
    true
}

/// dombind.c's `svgInfo`: 1 and `info` in `out` (three numbers), else 0.
///
/// # Safety
/// `source` has `length` bytes (or is null with 0); `out` has room for three; neither changes during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_svg_info(source: *const u8, length: usize, in_base64: u32, out: *mut f64) -> u32 {
    let source = if source.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(source, length) } };
    let mut read = None;
    crate::panics::kept("lfimage_svg_info", || read = info(source, in_base64 != 0), || {});
    let Some(found) = read else { return 0 };
    unsafe { std::ptr::copy_nonoverlapping(found.as_ptr(), out, 3) };
    1
}

/// dombind.c's `svgDraw`: 1 and the pixels in `out`, else 0 (`draw_into`).
///
/// # Safety
/// `source` has `length` bytes, `spec` `spec_length` numbers and `out` `out_length` bytes (or each is null with 0), none over
/// another, none changed by anything else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_svg_draw(source: *const u8, length: usize, in_base64: u32, spec: *const f64, spec_length: usize, out: *mut u8, out_length: usize) -> u32 {
    let source = if source.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(source, length) } };
    let spec = if spec.is_null() || spec_length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(spec, spec_length) } };
    let out = if out.is_null() || out_length == 0 { &mut [][..] } else { unsafe { std::slice::from_raw_parts_mut(out, out_length) } };
    crate::panics::kept("lfimage_svg_draw", || draw_into(source, in_base64 != 0, spec, out) as u32, || {})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(svg: &str, spec: [f64; 7], down: usize) -> Vec<[u8; 4]> {
        let mut out = vec![0; spec[0] as usize * down * 4];
        assert!(draw_into(svg.as_bytes(), false, &spec, &mut out), "{svg}");
        out.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect()
    }

    #[test]
    fn an_svgs_sides_are_read_from_any_of_its_encodings() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='40' viewBox='0 0 20 10'/>";
        let said = Some([40.0, -1.0, 2.0]);
        assert_eq!(info(svg.as_bytes(), false), said);
        assert_eq!(info(super::super::base64(svg.as_bytes()).as_bytes(), true), said);
        assert_eq!(info(format!("\u{FEFF}<?xml version='1.0'?><!-- a -->{svg}").as_bytes(), false), said);
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(svg.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(info(&wide, false), said);
        for other in [&b""[..], b"<html/>", b"\x89PNG\r\n\x1a\n", b"<svg"] {
            assert_eq!(info(other, false), None, "{other:?}");
        }
    }

    /// Its edges within a pixel cover their share of it, a shape's and the image's (Edge 159: an image drawn at 2.5, 0x40 on
    /// its left, where its shape begins too, and 0x80 on its right, where the shape goes on).
    #[test]
    fn an_area_past_the_image_is_empty_and_its_edges_are_shared() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='1'><rect width='100' height='100' fill='red'/></svg>";
        let row = drawn(svg, [8.0, 4.0, 1.0, -2.5, 0.0, 5.5, 1.0], 1);
        assert_eq!(row.iter().map(|p| p[3]).collect::<Vec<_>>(), [0, 0, 64, 255, 255, 255, 128, 0]);
        assert_eq!((row[0], row[3]), ([0; 4], [255, 0, 0, 255]));
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn pictures_inside_come_from_their_own_bytes_alone() {
        let png = super::super::base64(&super::super::png::encode(&[0, 255, 0, 255], 1, 1));
        let inner = "%3Csvg xmlns='http://www.w3.org/2000/svg' width='1' height='1'%3E%3Crect width='1' height='1' fill='blue'/%3E%3C/svg%3E";
        for (href, seen) in [
            (format!("data:image/png;base64,{png}"), [0, 255, 0, 255]),
            (format!("data:image/svg+xml,{inner}"), [0, 0, 255, 255]),
            ("https://other.test/a.png".to_string(), [0; 4]),
            ("file:///C:/a.png".to_string(), [0; 4]),
        ] {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><image href=\"{href}\" width='4' height='4'/></svg>");
            assert_eq!(drawn(&svg, [4.0, 4.0, 4.0, 0.0, 0.0, 4.0, 4.0], 4)[5], seen, "{href}");
        }
    }

    #[test]
    fn what_cannot_be_drawn_leaves_the_pixels_as_they_were() {
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><rect width='4' height='4'/></svg>";
        let good = [2.0, 4.0, 4.0, 0.0, 0.0, 4.0, 4.0];
        let with = |i: usize, v: f64| {
            let mut spec = good;
            spec[i] = v;
            spec
        };
        for spec in [with(0, 0.0), with(0, 3.0), with(0, f64::NAN), with(1, 0.0), with(2, -1.0), with(5, 0.0), with(6, f64::INFINITY)] {
            let mut out = [7u8; 16];
            assert!(!draw_into(svg, false, &spec, &mut out) && out == [7; 16], "{spec:?}");
        }
        assert!(!draw_into(svg, false, &good[..6], &mut [7; 16]) && !draw_into(b"<p/>", false, &good, &mut [7; 16]));
        let mut out = [7u8; 16];
        assert!(draw_into(svg, false, &good, &mut out) && out == [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
    }
}
