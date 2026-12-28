//! A static page host. Only a picture written at build time can be opened.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/glyphs/mod.rs"]
mod glyphs;
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/paint/mod.rs"]
mod paint;
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/picture.rs"]
mod picture;
mod render;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/surface.rs"]
mod surface;
#[cfg_attr(target_os = "linux", path = "x11.rs")]
#[cfg_attr(target_os = "macos", path = "mac.rs")]
mod window;

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

fn embedded(path: &Path) -> io::Result<(Vec<u8>, u32, u32)> {
    let mut file = File::open(path)?;
    let mut footer = [0; 32];
    let end = file.seek(SeekFrom::End(-32))?;
    file.read_exact(&mut footer)?;
    let length = u64::from_le_bytes(footer[..8].try_into().unwrap());
    let w = u32::from_le_bytes(footer[8..12].try_into().unwrap());
    let h = u32::from_le_bytes(footer[12..16].try_into().unwrap());
    let hash = u64::from_le_bytes(footer[16..24].try_into().unwrap());
    if &footer[24..] != b"FLSTAT01"
        || length > end
        || length > 128 << 20
        || w == 0
        || h == 0
        || w > picture::MAX_SIDE
        || h > picture::MAX_SIDE
        || u64::from(w) * u64::from(h) > picture::MAX_PIXELS
    {
        return Err(io::Error::other("invalid or missing FrogLight static page"));
    }
    file.seek(SeekFrom::Start(end - length))?;
    let mut packed = vec![0; length as usize + 16];
    file.read_exact(&mut packed)?;
    if lilyframe_host::bytecode::fnv1a64(&packed) != hash {
        return Err(io::Error::other("corrupt FrogLight static page"));
    }
    packed.truncate(length as usize);
    let bytes =
        lilyframe_compiler::zlib::zlib(&packed, 128 << 20).map_err(|_| io::Error::other("invalid static page data"))?;
    if bytes.get(8..12) != Some(lilyframe_host::bundle::VERSION.to_le_bytes().as_slice()) {
        return Err(io::Error::other("damaged or incompatible FrogLight page"));
    }
    Ok((bytes, w, h))
}

fn capture(path: &Path, w: u32, h: u32, pixels: &[u8]) -> io::Result<()> {
    // Top-down 32-bit BGRA BMP. The painter already uses this byte order.
    let mut file = File::create_new(path)?;
    let mut header = [0; 54];
    header[..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    header[10] = 54;
    header[14] = 40;
    header[18..22].copy_from_slice(&w.to_le_bytes());
    header[22..26].copy_from_slice(&(-(h as i32)).to_le_bytes());
    header[26] = 1;
    header[28] = 32;
    file.write_all(&header)?;
    file.write_all(pixels)
}

fn run() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut args = std::env::args_os().skip(1).peekable();
    let check = args.peek().is_some_and(|s| s == "--check-shared");
    if check {
        args.next();
    }
    let external = if check || args.peek().is_some_and(|s| !s.to_string_lossy().starts_with("--")) {
        Some(std::path::PathBuf::from(args.next().ok_or("missing static page")?))
    } else {
        None
    };
    let title = external
        .as_deref()
        .unwrap_or(&exe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("FrogLight");
    let source = if let Some(path) = &external {
        path.clone()
    } else if cfg!(target_os = "macos") && exe.ends_with("Contents/MacOS/FrogLightApp") {
        exe.with_file_name("../Resources/app.lfb")
    } else if title == "FrogLightApp" && exe.with_file_name("app.lfb").is_file() {
        exe.with_file_name("app.lfb")
    } else {
        exe.clone()
    };
    let (page, mut w, mut h) = embedded(&source).map_err(|e| e.to_string())?;
    if check {
        if args.next().is_some() {
            return Err("expected --check-shared file.lfb".into());
        }
        render::Scene::new(&page)?;
        println!("FrogLight Lite / LFB {} ({w}x{h})", lilyframe_host::bundle::VERSION);
        return Ok(());
    }
    glyphs::install();
    let mut scene = render::Scene::new(&page)?;
    drop(page);
    let mut out = None;
    let mut click = None;
    let mut scale = 1u32;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--capture") => out = Some(args.next().ok_or("--capture file.bmp")?),
            Some("--click") => {
                let arg = args.next().ok_or("--click x,y")?;
                let (x, y) = arg.to_str().and_then(|s| s.split_once(',')).ok_or("--click x,y")?;
                click = Some((
                    x.parse::<u32>().map_err(|_| "--click x,y")?,
                    y.parse::<u32>().map_err(|_| "--click x,y")?,
                ));
            }
            Some("--size") => {
                let arg = args.next().ok_or("--size WxH")?;
                let (x, y) = arg.to_str().and_then(|s| s.split_once('x')).ok_or("--size WxH")?;
                w = x.parse().map_err(|_| "--size WxH")?;
                h = y.parse().map_err(|_| "--size WxH")?;
                if w == 0
                    || h == 0
                    || w > picture::MAX_SIDE
                    || h > picture::MAX_SIDE
                    || u64::from(w) * u64::from(h) > picture::MAX_PIXELS
                {
                    return Err("invalid size".into());
                }
            }
            // As on a screen of so many pixels a CSS pixel (macOS's Retina: 2).
            Some("--scale") => {
                scale = args.next().and_then(|v| v.to_str()?.parse().ok()).filter(|v| (1..=4).contains(v)).ok_or("--scale 1 to 4")?;
            }
            _ => return Err("expected [--size WxH] [--capture file.bmp [--scale N] [--click x,y]]".into()),
        }
    }
    if let Some(path) = out {
        if let Some((x, y)) = click {
            scene.render(w, h, 1.0)?;
            scene.pointer(x as f32, y as f32, true);
            scene.pointer(x as f32, y as f32, false);
        }
        let (w, h) = (w * scale, h * scale);
        return capture(Path::new(&path), w, h, scene.render(w, h, scale as f32)?).map_err(|e| e.to_string());
    }
    if click.is_some() || scale != 1 {
        return Err("--click and --scale require --capture".into());
    }
    window::run(scene, title, w, h)
}

fn main() {
    if let Err(message) = run() {
        eprintln!("FrogLight: {message}");
        std::process::exit(1);
    }
}
