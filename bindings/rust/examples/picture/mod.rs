//! A picture in a file, for the examples: they have no window to show it in.

use std::path::Path;

use lilyframe_embed::Picture;

/// Writes a BMP file: the page over a scene that says its red, green and blue at each pixel.
pub fn save(file: impl AsRef<Path>, picture: &Picture, scene: impl Fn(u32, u32) -> [u8; 3]) -> std::io::Result<()> {
    let frame = picture.frame();
    let (width, height) = (frame.width, frame.height);
    let size = 54 + width * height * 4;
    let mut bmp = b"BM".to_vec();
    // (A height below zero: the top row first.)
    for word in [size, 0, 54, 40, width, height.wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        bmp.extend(word.to_le_bytes());
    }
    for (y, row) in picture.pixels().chunks_exact(frame.stride as usize).enumerate() {
        for (x, page) in row[..width as usize * 4].as_chunks().0.iter().enumerate() {
            let [b, g, r, alpha] = *page;
            let [red, green, blue] = scene(x as u32, y as u32);
            // The page's colours are multiplied by its alpha already.
            let over = |page: u8, scene: u8| page + (u32::from(scene) * u32::from(255 - alpha) / 255) as u8;
            bmp.extend([over(b, blue), over(g, green), over(r, red), 255]);
        }
    }
    std::fs::write(file, bmp)
}
