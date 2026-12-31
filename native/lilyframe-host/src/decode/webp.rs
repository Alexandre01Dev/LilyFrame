//! A WebP read without the system, where Windows has no decoder of it. Its own comes with an extension of the Microsoft
//! Store ("WebP Image Extensions"): most PCs have it, Windows Sandbox, the N and LTSC editions and a PC whose Store
//! packages were removed do not, and every WebP of a page was then missing (a browser brings its own decoder). By the
//! `image-webp` crate (safe Rust only), compared with Windows' decoder: the same pixels, but for rounding.

/// The pixels of a still WebP, or of an animated one's first frame, as `platform::decode_here` gives them. A file cut
/// short is no picture here (the system's decoder draws it as far as it goes).
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    // (A file made to break a decoder: its image is not shown, and the page goes on.)
    std::panic::catch_unwind(|| read(bytes)).ok().flatten()
}

fn read(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (most_wide, most_high) = super::declared(bytes)?;
    let mut file = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let (w, h) = file.dimensions();
    if !super::allowed(w, h) || w > most_wide || h > most_high {
        return None;
    }
    let (pixels, length) = (w as usize * h as usize, file.output_buffer_size()?);
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(pixels * 4).ok()?;
    rgba.resize(length, 0);
    file.read_image(&mut rgba).ok()?;
    if length == pixels * 3 {
        // An opaque one, its R, G, B spread in place from the end.
        rgba.resize(pixels * 4, 255);
        for i in (0..pixels).rev() {
            rgba.copy_within(i * 3..i * 3 + 3, i * 4);
            rgba[i * 4 + 3] = 255;
        }
    }
    (rgba.len() == pixels * 4).then_some((w, h, rgba))
}
