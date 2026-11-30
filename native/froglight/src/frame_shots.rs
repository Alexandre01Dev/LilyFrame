//! FROGLIGHT_CAPTURE_EACH=<prefix>: every frame drawn once the scripted steps reach FROGLIGHT_CAPTURE_FROM (a step's
//! index, 0 by default) captured as <prefix>-<frame>.bmp, cropped to FROGLIGHT_CAPTURE_CROP=x,y,w,h (physical pixels,
//! from the top left) when it is given: what a flash lasting a single frame shows, which one capture at the end of a run
//! never catches. A frame is 24-bit BMP as the engine writes it (rows bottom-up); a crop keeps the files small (a whole
//! 2600 x 1640 frame is 12 MB). FROGLIGHT_CAPTURE_EVERY=n captures one frame in n only: a read-back waits for the GPU, so
//! a frame captured has nothing of the frames before it still in flight, and what goes wrong only while they are (a
//! resource reused too soon) needs frames left alone in between.

use std::path::Path;

use crate::engine::{Engine, c};

pub struct FrameShots {
    prefix: String,
    pub from: usize,
    every: u64,
    crop: Option<(i32, i32, i32, i32)>,
}

impl FrameShots {
    pub fn from_env() -> Option<Self> {
        let prefix = std::env::var("FROGLIGHT_CAPTURE_EACH").ok().filter(|p| !p.is_empty())?;
        let from = std::env::var("FROGLIGHT_CAPTURE_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let every = std::env::var("FROGLIGHT_CAPTURE_EVERY").ok().and_then(|v| v.parse().ok()).filter(|&n| n > 0).unwrap_or(1);
        let crop = std::env::var("FROGLIGHT_CAPTURE_CROP").ok().and_then(|v| {
            let n: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            match n[..] {
                [x, y, w, h] if w > 0 && h > 0 => Some((x, y, w, h)),
                _ => None,
            }
        });
        Some(Self { prefix, from, every, crop })
    }

    /// The frame just drawn (framebuffer `fb_w` x `fb_h`), as frame `frame`.
    pub fn take(&mut self, e: &Engine, fb_w: i32, fb_h: i32, frame: u64) {
        if frame % self.every != 0 {
            return;
        }
        let shot = format!("{}-{frame:06}.bmp", self.prefix);
        // SAFETY: the engine is loaded and the frame's framebuffer is bound.
        if unsafe { (e.engine_debug_capture_framebuffer)(c(&shot).as_ptr(), fb_w, fb_h) } != 0 {
            return;
        }
        if let Some(rect) = self.crop
            && let Err(err) = crop_bmp(Path::new(&shot), rect)
        {
            eprintln!("froglight: frame {frame} not cropped: {err}");
        }
    }
}

/// A 24-bit bottom-up BMP cut to `(x, y, w, h)` (from its top left) in place.
fn crop_bmp(path: &Path, (x, y, w, h): (i32, i32, i32, i32)) -> std::io::Result<()> {
    let bytes = std::fs::read(path)?;
    let bad = || std::io::Error::other("not a 24-bit BMP");
    if bytes.len() < 54 || &bytes[..2] != b"BM" {
        return Err(bad());
    }
    let le32 = |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (offset, width, height, bits) = (le32(10) as usize, le32(18), le32(22), u16::from_le_bytes([bytes[28], bytes[29]]));
    if bits != 24 || width <= 0 || height == 0 {
        return Err(bad());
    }
    let (top_down, height) = (height < 0, height.abs());
    let stride = ((width as usize * 3) + 3) & !3;
    let (x0, y0) = (x.clamp(0, width), y.clamp(0, height));
    let (x1, y1) = ((x + w).clamp(0, width), (y + h).clamp(0, height));
    let (cw, ch) = (x1 - x0, y1 - y0);
    if cw <= 0 || ch <= 0 {
        return Err(std::io::Error::other("the crop is outside the frame"));
    }
    let out_stride = ((cw as usize * 3) + 3) & !3;
    let mut out = Vec::with_capacity(54 + out_stride * ch as usize);
    let size = (54 + out_stride * ch as usize) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&cw.to_le_bytes());
    out.extend_from_slice(&ch.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    // Bottom-up: the crop's last row first.
    for row in (y0..y1).rev() {
        let file_row = if top_down { row } else { height - 1 - row } as usize;
        let start = offset + file_row * stride + x0 as usize * 3;
        let line = bytes.get(start..start + cw as usize * 3).ok_or_else(bad)?;
        out.extend_from_slice(line);
        out.resize(out.len() + (out_stride - cw as usize * 3), 0);
    }
    std::fs::write(path, out)
}
