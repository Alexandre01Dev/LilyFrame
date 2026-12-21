//! Texture and pixel formats (WebGL's constants): which combinations a version takes, their sizes, and the
//! conversion of a DOM source's pixels (RGBA8, straight alpha, rows from the top) into what a texture asks for.

pub const BYTE: u32 = 0x1400;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const SHORT: u32 = 0x1402;
pub const UNSIGNED_SHORT: u32 = 0x1403;
pub const INT: u32 = 0x1404;
pub const UNSIGNED_INT: u32 = 0x1405;
pub const FLOAT: u32 = 0x1406;
pub const HALF_FLOAT: u32 = 0x140B;
pub const HALF_FLOAT_OES: u32 = 0x8D61;
pub const US_4444: u32 = 0x8033;
pub const US_5551: u32 = 0x8034;
pub const US_565: u32 = 0x8363;
pub const UI_2101010: u32 = 0x8368;
pub const UI_10F11F11F: u32 = 0x8C3B;
pub const UI_5999: u32 = 0x8C3E;
pub const UI_24_8: u32 = 0x84FA;
pub const F32_UI_24_8: u32 = 0x8DAD;

pub const DEPTH_COMPONENT: u32 = 0x1902;
pub const RED: u32 = 0x1903;
pub const ALPHA: u32 = 0x1906;
pub const RGB: u32 = 0x1907;
pub const RGBA: u32 = 0x1908;
pub const LUMINANCE: u32 = 0x1909;
pub const LUMINANCE_ALPHA: u32 = 0x190A;
pub const RG: u32 = 0x8227;
pub const RED_INTEGER: u32 = 0x8D94;
pub const RG_INTEGER: u32 = 0x8228;
pub const RGB_INTEGER: u32 = 0x8D98;
pub const RGBA_INTEGER: u32 = 0x8D99;
pub const DEPTH_STENCIL: u32 = 0x84F9;
pub const SRGB_EXT: u32 = 0x8C40;
pub const SRGB_ALPHA_EXT: u32 = 0x8C42;

/// Components of a client format.
pub fn components(format: u32) -> Option<u32> {
    Some(match format {
        RED | RED_INTEGER | ALPHA | LUMINANCE | DEPTH_COMPONENT => 1,
        RG | RG_INTEGER | LUMINANCE_ALPHA | DEPTH_STENCIL => 2,
        RGB | RGB_INTEGER | SRGB_EXT => 3,
        RGBA | RGBA_INTEGER | SRGB_ALPHA_EXT => 4,
        _ => return None,
    })
}

/// Bytes of one pixel of client data of this format and type.
pub fn pixel_bytes(format: u32, ty: u32) -> Option<u32> {
    let c = components(format)?;
    Some(match ty {
        BYTE | UNSIGNED_BYTE => c,
        SHORT | UNSIGNED_SHORT | HALF_FLOAT | HALF_FLOAT_OES => 2 * c,
        INT | UNSIGNED_INT | FLOAT => {
            if format == DEPTH_STENCIL {
                return None;
            }
            4 * c
        }
        US_4444 | US_5551 | US_565 => 2,
        UI_2101010 | UI_10F11F11F | UI_5999 | UI_24_8 => 4,
        F32_UI_24_8 => 8,
        _ => return None,
    })
}

/// The typed array a client buffer of this type must be (WebGL: INVALID_OPERATION otherwise): the view kinds of the
/// bridge (0 Int8, 1 Uint8, 2 Uint8Clamped, 3 Int16, 4 Uint16, 5 Int32, 6 Uint32, 7 Float32, 8 Float64, 9 DataView,
/// 10 BigInt64, 11 BigUint64, 12 Float16).
pub fn view_fits(ty: u32, view: u32) -> bool {
    match ty {
        BYTE => view == 0,
        UNSIGNED_BYTE => view == 1 || view == 2,
        SHORT => view == 3,
        UNSIGNED_SHORT | US_4444 | US_5551 | US_565 | HALF_FLOAT | HALF_FLOAT_OES => view == 4,
        INT => view == 5,
        UNSIGNED_INT | UI_2101010 | UI_10F11F11F | UI_5999 | UI_24_8 => view == 6,
        FLOAT => view == 7,
        F32_UI_24_8 => false,
        _ => false,
    }
}

/// ES 3.0's table 3.2 (sized formats) and its unsized ones: (internal, format, type, bytes per texel).
const ES3: &[(u32, u32, &[u32], u32)] = &[
    (0x8058, RGBA, &[UNSIGNED_BYTE], 4),                           // RGBA8
    (0x8C43, RGBA, &[UNSIGNED_BYTE], 4),                           // SRGB8_ALPHA8
    (0x8F97, RGBA, &[BYTE], 4),                                    // RGBA8_SNORM
    (0x8057, RGBA, &[UNSIGNED_BYTE, US_5551, UI_2101010], 2),      // RGB5_A1
    (0x8056, RGBA, &[UNSIGNED_BYTE, US_4444], 2),                  // RGBA4
    (0x8059, RGBA, &[UI_2101010], 4),                              // RGB10_A2
    (0x881A, RGBA, &[HALF_FLOAT, FLOAT], 8),                       // RGBA16F
    (0x8814, RGBA, &[FLOAT], 16),                                  // RGBA32F
    (0x8D7C, RGBA_INTEGER, &[UNSIGNED_BYTE], 4),                   // RGBA8UI
    (0x8D8E, RGBA_INTEGER, &[BYTE], 4),                            // RGBA8I
    (0x906F, RGBA_INTEGER, &[UI_2101010], 4),                      // RGB10_A2UI
    (0x8D76, RGBA_INTEGER, &[UNSIGNED_SHORT], 8),                  // RGBA16UI
    (0x8D88, RGBA_INTEGER, &[SHORT], 8),                           // RGBA16I
    (0x8D82, RGBA_INTEGER, &[INT], 16),                            // RGBA32I
    (0x8D70, RGBA_INTEGER, &[UNSIGNED_INT], 16),                   // RGBA32UI
    (0x8051, RGB, &[UNSIGNED_BYTE], 4),                            // RGB8
    (0x8C41, RGB, &[UNSIGNED_BYTE], 4),                            // SRGB8
    (0x8D62, RGB, &[UNSIGNED_BYTE, US_565], 2),                    // RGB565
    (0x8F96, RGB, &[BYTE], 4),                                     // RGB8_SNORM
    (0x8C3A, RGB, &[UI_10F11F11F, HALF_FLOAT, FLOAT], 4),          // R11F_G11F_B10F
    (0x8C3D, RGB, &[UI_5999, HALF_FLOAT, FLOAT], 4),               // RGB9_E5
    (0x881B, RGB, &[HALF_FLOAT, FLOAT], 8),                        // RGB16F
    (0x8815, RGB, &[FLOAT], 16),                                   // RGB32F
    (0x8D7D, RGB_INTEGER, &[UNSIGNED_BYTE], 4),                    // RGB8UI
    (0x8D8F, RGB_INTEGER, &[BYTE], 4),                             // RGB8I
    (0x8D77, RGB_INTEGER, &[UNSIGNED_SHORT], 8),                   // RGB16UI
    (0x8D89, RGB_INTEGER, &[SHORT], 8),                            // RGB16I
    (0x8D71, RGB_INTEGER, &[UNSIGNED_INT], 16),                    // RGB32UI
    (0x8D83, RGB_INTEGER, &[INT], 16),                             // RGB32I
    (0x822B, RG, &[UNSIGNED_BYTE], 2),                             // RG8
    (0x8F95, RG, &[BYTE], 2),                                      // RG8_SNORM
    (0x822F, RG, &[HALF_FLOAT, FLOAT], 4),                         // RG16F
    (0x8230, RG, &[FLOAT], 8),                                     // RG32F
    (0x8238, RG_INTEGER, &[UNSIGNED_BYTE], 2),                     // RG8UI
    (0x8237, RG_INTEGER, &[BYTE], 2),                              // RG8I
    (0x823A, RG_INTEGER, &[UNSIGNED_SHORT], 4),                    // RG16UI
    (0x8239, RG_INTEGER, &[SHORT], 4),                             // RG16I
    (0x823C, RG_INTEGER, &[UNSIGNED_INT], 8),                      // RG32UI
    (0x823B, RG_INTEGER, &[INT], 8),                               // RG32I
    (0x8229, RED, &[UNSIGNED_BYTE], 1),                            // R8
    (0x8F94, RED, &[BYTE], 1),                                     // R8_SNORM
    (0x822D, RED, &[HALF_FLOAT, FLOAT], 2),                        // R16F
    (0x822E, RED, &[FLOAT], 4),                                    // R32F
    (0x8232, RED_INTEGER, &[UNSIGNED_BYTE], 1),                    // R8UI
    (0x8231, RED_INTEGER, &[BYTE], 1),                             // R8I
    (0x8234, RED_INTEGER, &[UNSIGNED_SHORT], 2),                   // R16UI
    (0x8233, RED_INTEGER, &[SHORT], 2),                            // R16I
    (0x8236, RED_INTEGER, &[UNSIGNED_INT], 4),                     // R32UI
    (0x8235, RED_INTEGER, &[INT], 4),                              // R32I
    (0x81A5, DEPTH_COMPONENT, &[UNSIGNED_SHORT, UNSIGNED_INT], 2), // DEPTH_COMPONENT16
    (0x81A6, DEPTH_COMPONENT, &[UNSIGNED_INT], 4),                 // DEPTH_COMPONENT24
    (0x8CAC, DEPTH_COMPONENT, &[FLOAT], 4),                        // DEPTH_COMPONENT32F
    (0x88F0, DEPTH_STENCIL, &[UI_24_8], 4),                        // DEPTH24_STENCIL8
    (0x8CAD, DEPTH_STENCIL, &[F32_UI_24_8], 8),                    // DEPTH32F_STENCIL8
    (RGBA, RGBA, &[UNSIGNED_BYTE, US_4444, US_5551], 4),
    (RGB, RGB, &[UNSIGNED_BYTE, US_565], 4),
    (LUMINANCE_ALPHA, LUMINANCE_ALPHA, &[UNSIGNED_BYTE], 2),
    (LUMINANCE, LUMINANCE, &[UNSIGNED_BYTE], 1),
    (ALPHA, ALPHA, &[UNSIGNED_BYTE], 1),
];

/// What the context's version and extensions let a texture be made of.
#[derive(Clone, Copy, Default)]
pub struct Allowed {
    pub webgl2: bool,
    pub float: bool,
    pub half_float: bool,
    pub depth: bool,
    pub srgb: bool,
}

/// Bytes per texel of a texture made with (internal, format, type), or None when the combination is refused.
pub fn texel_bytes(a: Allowed, internal: u32, format: u32, ty: u32) -> Option<u32> {
    if a.webgl2 {
        if let Some(&(_, _, _, b)) = ES3.iter().find(|(i, f, t, _)| *i == internal && *f == format && t.contains(&ty)) {
            return Some(b);
        }
        // WebGL 2 keeps WebGL 1's unsized float formats? No: only what ES 3.0 lists.
        return None;
    }
    // WebGL 1: the internal format is the format.
    if internal != format {
        return None;
    }
    let base = match format {
        RGBA | RGB | LUMINANCE_ALPHA | LUMINANCE | ALPHA => true,
        SRGB_EXT | SRGB_ALPHA_EXT => a.srgb,
        DEPTH_COMPONENT | DEPTH_STENCIL => a.depth,
        _ => false,
    };
    if !base {
        return None;
    }
    let c = components(format)?;
    match (format, ty) {
        (DEPTH_COMPONENT, UNSIGNED_SHORT) => Some(2),
        (DEPTH_COMPONENT, UNSIGNED_INT) => Some(4),
        (DEPTH_STENCIL, UI_24_8) => Some(4),
        (DEPTH_COMPONENT | DEPTH_STENCIL, _) => None,
        (_, UNSIGNED_BYTE) => Some(if c == 3 { 4 } else { c }),
        (RGBA, US_4444 | US_5551) | (RGB, US_565) => Some(2),
        (SRGB_EXT | SRGB_ALPHA_EXT, _) => None,
        (_, FLOAT) if a.float => Some(4 * if c == 3 { 4 } else { c }),
        (_, HALF_FLOAT_OES) if a.half_float => Some(2 * if c == 3 { 4 } else { c }),
        _ => None,
    }
}

/// Bytes per texel of a sized internal format (texStorage, renderbuffers), or None when unknown.
pub fn sized_bytes(internal: u32) -> Option<u32> {
    if let Some(&(_, _, _, b)) = ES3.iter().find(|(i, f, _, _)| *i == internal && *i != *f) {
        return Some(b);
    }
    Some(match internal {
        0x8D48 => 1,          // STENCIL_INDEX8
        0x8D62 => 2,          // RGB565
        0x8056 | 0x8057 => 2, // RGBA4, RGB5_A1
        _ => return None,
    })
}

/// The format and a type of a sized internal format (texStorage: the levels' format, for the uploads after).
pub fn sized_format(internal: u32) -> Option<(u32, u32)> {
    ES3.iter().find(|(i, f, _, _)| *i == internal && *i != *f).map(|&(_, f, t, _)| (f, t[0]))
}

/// Whether a renderbuffer's internal format is renderable (renderbufferStorage).
pub fn renderbuffer_format(a: Allowed, internal: u32, color_float: bool, color_half: bool) -> Option<u32> {
    let webgl1 = match internal {
        0x8056 | 0x8057 | 0x8D62 => Some(2), // RGBA4, RGB5_A1, RGB565
        0x81A5 => Some(2),                   // DEPTH_COMPONENT16
        0x8D48 => Some(1),                   // STENCIL_INDEX8
        0x84F9 => Some(4),                   // DEPTH_STENCIL (WebGL 1's)
        0x8C43 if a.srgb => Some(4),         // SRGB8_ALPHA8_EXT
        0x8814 if color_float => Some(16),   // RGBA32F (WEBGL_color_buffer_float)
        0x881A | 0x881B if color_half => Some(8), // RGBA16F, RGB16F (EXT_color_buffer_half_float)
        _ => None,
    };
    if !a.webgl2 {
        return webgl1;
    }
    match internal {
        0x8058 | 0x8C43 | 0x8059 | 0x8051 | 0x8229 | 0x822B => sized_bytes(internal),
        0x8D7C | 0x8D8E | 0x906F | 0x8D76 | 0x8D88 | 0x8D82 | 0x8D70 => sized_bytes(internal),
        0x8232 | 0x8231 | 0x8234 | 0x8233 | 0x8236 | 0x8235 | 0x8238 | 0x8237 | 0x823A | 0x8239 | 0x823C | 0x823B => sized_bytes(internal),
        0x81A6 | 0x8CAC | 0x88F0 | 0x8CAD => sized_bytes(internal),
        0x822D | 0x822E | 0x822F | 0x8230 | 0x881A | 0x8814 | 0x8C3A if color_float => sized_bytes(internal),
        0x84F9 => Some(4),
        _ => webgl1.filter(|_| internal != 0x8814 && internal != 0x881B),
    }
}

fn half(f: f32) -> u16 {
    let x = f.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xFF) as i32 - 127 + 15;
    let mant = x & 0x7F_FFFF;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (mant | 0x80_0000) >> (1 - exp);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    if exp >= 31 {
        return sign | 0x7C00 | if f.is_nan() { 0x200 } else { 0 };
    }
    let v = sign as u32 | ((exp as u32) << 10) | (mant >> 13);
    // Round to nearest.
    (v + ((mant >> 12) & 1)) as u16
}

fn f11(v: f32) -> u32 {
    // Unsigned 11-bit float (5 exponent, 6 mantissa) of a value in [0, 1].
    let h = half(v.max(0.0)) as u32;
    (h >> 4) & 0x7FF
}

/// A DOM source's pixels (RGBA8, straight alpha, rows from the top) as the client data of (format, type), tightly
/// packed, rows from the bottom when `flip`; None for a combination it does not convert.
pub fn convert(px: &[u8], w: usize, h: usize, format: u32, ty: u32, premultiply: bool, flip: bool) -> Option<Vec<u8>> {
    let bpp = pixel_bytes(format, ty)? as usize;
    if px.len() < w * h * 4 {
        return None;
    }
    if format == RGBA && ty == UNSIGNED_BYTE && !premultiply {
        // As they are: rows copied (in the other order when flipped).
        let line = w * 4;
        let mut out = Vec::with_capacity(line * h);
        for y in 0..h {
            let sy = if flip { h - 1 - y } else { y };
            out.extend_from_slice(&px[sy * line..(sy + 1) * line]);
        }
        return Some(out);
    }
    let mut out = vec![0u8; w * h * bpp];
    for y in 0..h {
        let sy = if flip { h - 1 - y } else { y };
        let src = &px[sy * w * 4..(sy + 1) * w * 4];
        let dst = &mut out[y * w * bpp..(y + 1) * w * bpp];
        for x in 0..w {
            let p = &src[x * 4..x * 4 + 4];
            let (mut r, mut g, mut b, a) = (p[0] as u32, p[1] as u32, p[2] as u32, p[3] as u32);
            if premultiply && a != 255 {
                r = (r * a + 127) / 255;
                g = (g * a + 127) / 255;
                b = (b * a + 127) / 255;
            }
            let lum = r; // (a browser takes the red channel for luminance)
            let ch: [u32; 4] = match format {
                RGBA | RGBA_INTEGER | SRGB_ALPHA_EXT => [r, g, b, a],
                RGB | RGB_INTEGER | SRGB_EXT => [r, g, b, 0],
                RG | RG_INTEGER => [r, g, 0, 0],
                RED | RED_INTEGER => [r, 0, 0, 0],
                LUMINANCE => [lum, 0, 0, 0],
                ALPHA => [a, 0, 0, 0],
                LUMINANCE_ALPHA => [lum, a, 0, 0],
                _ => return None,
            };
            let n = components(format)? as usize;
            let o = &mut dst[x * bpp..x * bpp + bpp];
            match ty {
                UNSIGNED_BYTE => {
                    for i in 0..n {
                        o[i] = ch[i] as u8;
                    }
                }
                US_565 => o.copy_from_slice(&(((ch[0] >> 3) << 11 | (ch[1] >> 2) << 5 | (ch[2] >> 3)) as u16).to_ne_bytes()),
                US_4444 => o.copy_from_slice(&(((ch[0] >> 4) << 12 | (ch[1] >> 4) << 8 | (ch[2] >> 4) << 4 | (ch[3] >> 4)) as u16).to_ne_bytes()),
                US_5551 => o.copy_from_slice(&(((ch[0] >> 3) << 11 | (ch[1] >> 3) << 6 | (ch[2] >> 3) << 1 | (ch[3] >> 7)) as u16).to_ne_bytes()),
                FLOAT => {
                    for i in 0..n {
                        o[i * 4..i * 4 + 4].copy_from_slice(&(ch[i] as f32 / 255.0).to_ne_bytes());
                    }
                }
                HALF_FLOAT | HALF_FLOAT_OES => {
                    for i in 0..n {
                        o[i * 2..i * 2 + 2].copy_from_slice(&half(ch[i] as f32 / 255.0).to_ne_bytes());
                    }
                }
                UI_2101010 => {
                    let c = |v: u32| v * 1023 / 255;
                    o.copy_from_slice(&(c(ch[0]) | c(ch[1]) << 10 | c(ch[2]) << 20 | (ch[3] / 85) << 30).to_ne_bytes());
                }
                UI_10F11F11F => {
                    let f = |v: u32| v as f32 / 255.0;
                    let b10 = (half(f(ch[2])) as u32 >> 5) & 0x3FF;
                    o.copy_from_slice(&(f11(f(ch[0])) | f11(f(ch[1])) << 11 | b10 << 22).to_ne_bytes());
                }
                _ => return None,
            }
        }
    }
    Some(out)
}

/// Client bytes' rows, flipped and/or premultiplied in place of a copy (an ArrayBufferView's upload under
/// UNPACK_FLIP_Y_WEBGL / UNPACK_PREMULTIPLY_ALPHA_WEBGL): `row` bytes a row (with its padding), `h` rows of `images`.
pub fn flip_premultiply(data: &mut [u8], row: usize, h: usize, images: usize, flip: bool, premultiply: Option<(usize, usize)>) {
    if let Some((bpp, alpha)) = premultiply {
        for img in 0..images {
            for y in 0..h {
                let start = (img * h + y) * row;
                let Some(line) = data.get_mut(start..start + row) else { return };
                for p in line.chunks_exact_mut(bpp) {
                    let a = p[alpha] as u32;
                    for (i, c) in p.iter_mut().enumerate() {
                        if i != alpha {
                            *c = ((*c as u32 * a + 127) / 255) as u8;
                        }
                    }
                }
            }
        }
    }
    if flip {
        for img in 0..images {
            for y in 0..h / 2 {
                let (top, bottom) = ((img * h + y) * row, (img * h + h - 1 - y) * row);
                if bottom + row > data.len() {
                    return;
                }
                let (a, b) = data.split_at_mut(bottom);
                a[top..top + row].swap_with_slice(&mut b[..row]);
            }
        }
    }
}
