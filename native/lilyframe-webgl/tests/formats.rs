//! Pixel formats and conversions of DOM sources.

use lilyframe_webgl::formats::*;

#[test]
fn sources_are_flipped_premultiplied_and_converted() {
    // 2 x 2: red opaque, green half, blue clear, white opaque (straight alpha, rows from the top).
    let px = [255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 255, 255, 255, 255];
    assert_eq!(convert(&px, 2, 2, 0x1908, 0x1401, false, false).unwrap(), px.to_vec());
    let flipped = convert(&px, 2, 2, 0x1908, 0x1401, false, true).unwrap();
    assert_eq!(&flipped[..8], &px[8..]);
    let pre = convert(&px, 2, 2, 0x1908, 0x1401, true, false).unwrap();
    assert_eq!(&pre[4..8], &[0, 128, 0, 128]);
    assert_eq!(&pre[8..12], &[0, 0, 0, 0]);
    // RGB 5-6-5 and LUMINANCE (red) packed tight.
    let rgb565 = convert(&px, 2, 2, 0x1907, 0x8363, false, false).unwrap();
    assert_eq!(rgb565.len(), 8);
    assert_eq!(u16::from_ne_bytes([rgb565[0], rgb565[1]]), 0xF800);
    assert_eq!(convert(&px, 2, 2, 0x1909, 0x1401, false, false).unwrap(), vec![255, 0, 0, 255]);
    // A source shorter than its size: refused, never read past.
    assert!(convert(&px[..15], 2, 2, 0x1908, 0x1401, false, false).is_none());
    assert!(convert(&px, 2, 2, 0x1234, 0x1401, false, false).is_none());
}

#[test]
fn pixel_sizes_and_views() {
    assert_eq!(pixel_bytes(0x1908, 0x1401), Some(4));
    assert_eq!(pixel_bytes(0x1907, 0x1406), Some(12));
    assert_eq!(pixel_bytes(0x1908, 0x8033), Some(2));
    assert_eq!(pixel_bytes(0x1908, 0x1234), None);
    // UNSIGNED_BYTE: Uint8Array or Uint8ClampedArray only; FLOAT: Float32Array; UNSIGNED_SHORT_5_6_5: Uint16Array.
    assert!(view_fits(0x1401, 1) && view_fits(0x1401, 2) && !view_fits(0x1401, 7) && !view_fits(0x1401, 0));
    assert!(view_fits(0x1406, 7) && !view_fits(0x1406, 1));
    assert!(view_fits(0x8363, 4) && !view_fits(0x8363, 1));
}
