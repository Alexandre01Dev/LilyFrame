//! C ABI for text measurement: fonts the host describes once, and a stateless measure over them.
//!
//! A font is immutable once created, so measuring with it from several threads at once is safe; creating and
//! destroying fonts follows the usual rules (destroy each exactly once, after its last use, before unloading).

use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::Arc;

use super::document::{RawMeasureAxis, RawMeasureRequest, RawSize, disjoint, optional_range};
use super::{INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};
use crate::flex::{MeasureAxis, MeasureMode, MeasureRequest};
use crate::text::{self, Font, FontError, FontMetrics, FontTraits, LineHeight, TextError, TextStyle};

/// Version of the text structures and exports, checked by `lf_ui_text_font_create`.
/// Version 2: kerning. `lf_ui_text_font_create_kerned` takes a font's kerning pairs (`lf_ui_kern_pair`) with its
/// glyphs; version 1 is refused.
pub(crate) const TEXT_ABI_VERSION: u32 = 4;

const INVALID_COUNT: u32 = 2;
const ALLOCATION_FAILED: u32 = 9;
const ABI_MISMATCH: u32 = 10;
const INVALID_FONT: u32 = 32;
const INVALID_TEXT: u32 = 33;
const INVALID_TEXT_STYLE: u32 = 34;
const MALFORMED_REQUEST: u32 = 35;

/// Every Unicode scalar value at most.
const MAX_GLYPHS: usize = 0x11_0000;
/// Kerning pairs a font may hold (a font's `kern` table and GPOS pairs expanded to codepoints stay far below).
const MAX_KERN_PAIRS: usize = 1 << 22;
/// 16 MiB of UTF-8 per measure.
const MAX_TEXT_BYTES: usize = 1 << 24;

/// `lf_ui_font_metrics`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawFontMetrics {
    pub pixel_size: f64,
    pub ascent: f64,
    pub descent: f64,
    pub line_gap: f64,
    pub missing_advance: f64,
    /// Text ABI 3: the lowercase x's height, `>= 0`, 0 when unknown.
    pub x_height: f64,
    /// Text ABI 4: the capitals' height, `>= 0`, 0 when unknown.
    pub cap_height: f64,
}

/// `lf_ui_glyph_advance`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawGlyphAdvance {
    pub codepoint: u32,
    pub reserved: u32,
    pub advance: f64,
}

/// `lf_ui_kern_pair`: the advance adjustment after `left` when `right` follows it, at the font's pixel size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawKernPair {
    pub left: u32,
    pub right: u32,
    pub adjustment: f64,
}

/// `lf_ui_font_traits`: the height of its text's emphasis marks and the em's part over the baseline, at the font's pixel
/// size, and `FONT_*` flags.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawFontTraits {
    pub over: f64,
    pub under: f64,
    pub em_ascent: f64,
    pub flags: u32,
    pub reserved: u32,
    pub upright: f64,
}

/// `LF_UI_FONT_SPLIT_KERNING`: its kerning is shared between a pair's two glyphs.
pub(crate) const FONT_SPLIT_KERNING: u32 = 1;

/// `lf_ui_text_style`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawTextStyle {
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
}

const _: () = {
    assert!(size_of::<RawFontMetrics>() == 56);
    assert!(size_of::<RawGlyphAdvance>() == 16);
    assert!(size_of::<RawKernPair>() == 16);
    assert!(size_of::<RawFontTraits>() == 40);
    assert!(size_of::<RawTextStyle>() == 24);
};

/// Opaque `lf_ui_text_font`.
pub struct UiTextFont {
    font: Arc<Font>,
}

impl UiTextFont {
    /// The font, shared: a document holding it keeps it alive after `lf_ui_text_font_destroy`.
    pub(crate) fn shared(&self) -> Arc<Font> {
        Arc::clone(&self.font)
    }
}

/// Text ABI version. This export cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_text_abi_version() -> u32 {
    TEXT_ABI_VERSION
}

/// Create a font from its metrics and its glyph advances, in strictly increasing codepoint order.
///
/// # Safety
/// `metrics` and `out_font` are live, aligned, in one allocation each; `glyphs` holds `glyph_count` initialized
/// records (or is unused when the count is 0); no range is mutated or accessed by anyone else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_text_font_create(
    abi_version: u32,
    metrics: *const RawFontMetrics,
    glyphs: *const RawGlyphAdvance,
    glyph_count: u32,
    out_font: *mut *mut UiTextFont,
) -> u32 {
    // SAFETY: the caller's guarantees, with no kerning pairs.
    unsafe {
        lf_ui_text_font_create_kerned(
            abi_version,
            metrics,
            glyphs,
            glyph_count,
            std::ptr::null(),
            0,
            out_font,
        )
    }
}

/// Create a font from its metrics, its glyph advances (strictly increasing codepoints) and its kerning pairs
/// (strictly increasing by left, then right codepoint): the advance adjustment after `left` when `right` follows it,
/// at the font's pixel size, as the advances are (a host converts its `kern` table's or GPOS pair adjustments' font
/// units: units × pixel size ÷ units per em). Text set in it adds the pair's adjustment, scaled to the font size,
/// between two characters of a word, across a collapsed space (the pairs with a space) and across a break after a
/// hyphen or a slash; never across text runs.
///
/// # Safety
/// As `lf_ui_text_font_create`; `pairs` holds `pair_count` initialized records (or is unused when the count is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_text_font_create_kerned(
    abi_version: u32,
    metrics: *const RawFontMetrics,
    glyphs: *const RawGlyphAdvance,
    glyph_count: u32,
    pairs: *const RawKernPair,
    pair_count: u32,
    out_font: *mut *mut UiTextFont,
) -> u32 {
    let traits = RawFontTraits::default();
    // SAFETY: the caller's guarantees; the traits live through the call.
    unsafe {
        lf_ui_text_font_create_with(
            abi_version,
            metrics,
            glyphs,
            glyph_count,
            pairs,
            pair_count,
            &traits,
            out_font,
        )
    }
}

/// `lf_ui_text_font_create_kerned` with the font's traits (added to text ABI 3): how high its text's emphasis marks are over
/// and under it, how much of an em is over the baseline, whether its kerning is shared between a pair's glyphs
/// (`FONT_SPLIT_KERNING`), and how far a character that stands upright takes a vertical line on. A number not finite or negative, a height over the layout's maximum, an em's part over the pixel
/// size, an unknown flag or a non-zero reserved field: `INVALID_FONT`.
///
/// # Safety
/// As `lf_ui_text_font_create_kerned`; `traits` is live, aligned and in one allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_text_font_create_with(
    abi_version: u32,
    metrics: *const RawFontMetrics,
    glyphs: *const RawGlyphAdvance,
    glyph_count: u32,
    pairs: *const RawKernPair,
    pair_count: u32,
    traits: *const RawFontTraits,
    out_font: *mut *mut UiTextFont,
) -> u32 {
    let count = glyph_count as usize;
    let used = if count <= MAX_GLYPHS { count } else { 0 };
    let kerned = pair_count as usize;
    let kerned_used = if kerned <= MAX_KERN_PAIRS { kerned } else { 0 };
    let (Some(out_range), Some(metrics_range), Some(traits_range), Some(glyph_range), Some(pair_range)) = (
        checked_range(out_font.cast_const(), 1),
        checked_range(metrics, 1),
        checked_range(traits, 1),
        optional_range(glyphs, used),
        optional_range(pairs, kerned_used),
    ) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&out_range, &metrics_range)
        || overlaps(&out_range, &traits_range)
        || [&glyph_range, &pair_range].into_iter().any(|range| {
            range
                .as_ref()
                .is_some_and(|range| overlaps(range, &out_range))
        })
    {
        return INVALID_ARGUMENT;
    }
    if abi_version != TEXT_ABI_VERSION {
        return ABI_MISMATCH;
    }
    if count > MAX_GLYPHS || kerned > MAX_KERN_PAIRS {
        return INVALID_COUNT;
    }
    // SAFETY: checked shapes; the caller guarantees initialized, unmutated input for the call.
    let (metrics, traits, glyphs, pairs) = unsafe {
        (
            *metrics,
            *traits,
            if count == 0 {
                &[][..]
            } else {
                slice::from_raw_parts(glyphs, count)
            },
            if kerned == 0 {
                &[][..]
            } else {
                slice::from_raw_parts(pairs, kerned)
            },
        )
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if traits.reserved != 0
            || traits.flags & !FONT_SPLIT_KERNING != 0
            || glyphs.iter().any(|glyph| glyph.reserved != 0)
        {
            return Err(INVALID_FONT);
        }
        let mut advances = Vec::new();
        advances
            .try_reserve_exact(glyphs.len())
            .map_err(|_| ALLOCATION_FAILED)?;
        advances.extend(glyphs.iter().map(|glyph| (glyph.codepoint, glyph.advance)));
        let mut kerning = Vec::new();
        kerning
            .try_reserve_exact(pairs.len())
            .map_err(|_| ALLOCATION_FAILED)?;
        kerning.extend(
            pairs
                .iter()
                .map(|pair| (pair.left, pair.right, pair.adjustment)),
        );
        let font = Font::kerned(
            FontMetrics {
                pixel_size: metrics.pixel_size,
                ascent: metrics.ascent,
                descent: metrics.descent,
                line_gap: metrics.line_gap,
                missing_advance: metrics.missing_advance,
                x_height: metrics.x_height,
                cap_height: metrics.cap_height,
            },
            &advances,
            &kerning,
        )
        .and_then(|font| {
            font.with(FontTraits {
                over: traits.over,
                under: traits.under,
                em_ascent: traits.em_ascent,
                split_kerning: traits.flags & FONT_SPLIT_KERNING != 0,
                upright: traits.upright,
            })
        })
        .map_err(|error| match error {
            FontError::AllocationFailed => ALLOCATION_FAILED,
            _ => INVALID_FONT,
        })?;
        Ok(Box::into_raw(Box::new(UiTextFont {
            font: Arc::new(font),
        })))
    }));
    match outcome {
        Ok(Ok(font)) => {
            // SAFETY: checked writable slot, disjoint from the inputs.
            unsafe { out_font.write(font) };
            OK
        }
        Ok(Err(status)) => status,
        Err(payload) => {
            forget(payload);
            PANIC
        }
    }
}

/// # Safety
/// Null is permitted. Otherwise pass exactly once a font from `lf_ui_text_font_create`, after its last use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_text_font_destroy(font: *mut UiTextFont) {
    if !font.is_null() {
        // SAFETY: caller guarantees unique ownership and no racing use.
        drop(unsafe { Box::from_raw(font) });
    }
}

/// Measure `length` bytes of UTF-8 set in `font` with `style` for `request`, writing the content box on `OK`.
///
/// # Safety
/// `font` comes from `lf_ui_text_font_create` and is not destroyed during the call; `text` holds `length`
/// readable bytes (or is unused when 0); `style`, `request` and `out_size` are live and aligned; `out_size` overlaps
/// no input and nothing writes the inputs during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_text_measure(
    font: *const UiTextFont,
    text: *const u8,
    length: u32,
    style: *const RawTextStyle,
    request: *const RawMeasureRequest,
    out_size: *mut RawSize,
) -> u32 {
    let bytes = length as usize;
    let used = if bytes <= MAX_TEXT_BYTES { bytes } else { 0 };
    let (
        Some(font_range),
        Some(style_range),
        Some(request_range),
        Some(out_range),
        Some(text_range),
    ) = (
        checked_range(font, 1),
        checked_range(style, 1),
        checked_range(request, 1),
        checked_range(out_size.cast_const(), 1),
        optional_range(text, used),
    )
    else {
        return INVALID_ARGUMENT;
    };
    // The output must not alias any input; inputs may share memory with each other.
    if [&font_range, &style_range, &request_range]
        .iter()
        .any(|range| overlaps(range, &out_range))
        || !disjoint(&[Some(out_range), text_range])
    {
        return INVALID_ARGUMENT;
    }
    if bytes > MAX_TEXT_BYTES {
        return INVALID_COUNT;
    }
    // SAFETY: checked shapes; the caller guarantees live, initialized, unmutated input for the call.
    let (font, style, request, text) = unsafe {
        (
            &(*font).font,
            *style,
            *request,
            if bytes == 0 {
                &[][..]
            } else {
                slice::from_raw_parts(text, bytes)
            },
        )
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let text = std::str::from_utf8(text).map_err(|_| INVALID_TEXT)?;
        let request = decode_request(&request).ok_or(MALFORMED_REQUEST)?;
        // Text ABI 1: a line height of 0 is `normal`; one line of nowrap text is measured as max-content.
        let style = TextStyle {
            font_size: style.font_size,
            line_height: if style.line_height == 0.0 {
                LineHeight::Normal
            } else {
                LineHeight::Number(style.line_height)
            },
            letter_spacing: style.letter_spacing,
            ..TextStyle::default()
        };
        // The text ABI keeps refusing a font size of 0 (text ABI 2; documents take it from document ABI 40).
        if style.font_size == 0.0 {
            return Err(INVALID_TEXT_STYLE);
        }
        text::measure(font, text, &style, request).map_err(|error| match error {
            TextError::InvalidStyle => INVALID_TEXT_STYLE,
            TextError::InvalidRequest => MALFORMED_REQUEST,
        })
    }));
    match outcome {
        Ok(Ok(size)) => {
            // SAFETY: checked writable slot, disjoint from every input.
            unsafe {
                out_size.write(RawSize {
                    width: size.width,
                    height: size.height,
                })
            };
            OK
        }
        Ok(Err(status)) => status,
        Err(payload) => {
            forget(payload);
            PANIC
        }
    }
}

/// Strict: known modes, zero reserved words, finite nonnegative sizes, and no size outside `EXACTLY`/`AT_MOST`.
fn decode_request(raw: &RawMeasureRequest) -> Option<MeasureRequest> {
    let axis = |raw: RawMeasureAxis| -> Option<MeasureAxis> {
        let mode = match raw.mode {
            0 => MeasureMode::Undefined,
            1 => MeasureMode::Exactly,
            2 => MeasureMode::AtMost,
            3 => MeasureMode::MinContent,
            _ => return None,
        };
        let sized = matches!(mode, MeasureMode::Exactly | MeasureMode::AtMost);
        let valid = raw.reserved == 0
            && raw.size.is_finite()
            && raw.size >= 0.0
            && (sized || raw.size.to_bits() == 0);
        valid.then_some(MeasureAxis::new(mode, raw.size))
    };
    Some(MeasureRequest {
        width: axis(raw.width)?,
        height: axis(raw.height)?,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod x_height_tests {
    use super::*;

    /// Text ABI 4 reads a 56-byte metrics record with the font's x-height and its capitals'; the ABIs before it and
    /// after are refused before any record is read; a negative or NaN height is an invalid font.
    #[test]
    fn fonts_take_their_heights_from_text_abi_4_and_the_others_are_refused() {
        let create = |abi: u32, metrics: *const RawFontMetrics| {
            let mut font = std::ptr::null_mut();
            // SAFETY: live records of the size the version reads, no glyphs.
            let status = unsafe { lf_ui_text_font_create(abi, metrics, std::ptr::null(), 0, &mut font) };
            let heights = (status == OK).then(|| {
                // SAFETY: a font just created.
                let font_ref = unsafe { &*font };
                let heights = (font_ref.font.x_height(), font_ref.font.metrics().cap_height);
                // SAFETY: created here, destroyed once.
                unsafe { lf_ui_text_font_destroy(font) };
                heights
            });
            (status, heights)
        };
        let four = RawFontMetrics {
            pixel_size: 16.0,
            ascent: 12.0,
            descent: -4.0,
            line_gap: 0.0,
            missing_advance: 0.0,
            x_height: 8.5,
            cap_height: 11.25,
        };
        assert_eq!(create(4, &four), (OK, Some((Some(8.5), 11.25))));
        assert_eq!(create(4, &RawFontMetrics { x_height: 0.0, cap_height: 0.0, ..four }), (OK, Some((None, 0.0))));
        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(create(4, &RawFontMetrics { x_height: bad, ..four }).0, INVALID_FONT, "{bad}");
            assert_eq!(create(4, &RawFontMetrics { cap_height: bad, ..four }).0, INVALID_FONT, "{bad}");
        }
        for abi in [1, 2, 3, 5] {
            assert_eq!(create(abi, &four).0, ABI_MISMATCH, "{abi}");
        }
    }
}
