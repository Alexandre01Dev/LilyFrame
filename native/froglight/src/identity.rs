//! The app's identity beyond its window's title: its name, its id and its icon, given to FrogEngine-CPP's
//! `engine_set_app_identity` and `window_set_icon_rgba` (engine_window_identity.cpp) before the window is made. They come
//! from `--app-name`, `--app-id` and `--icon`, else from an app's manifest (`name`, `icons`: `--app`).
//!
//! Each platform does with them as FrogEngine's Docs/window-identity.md and docs/froglight.md ("The app's name, id
//! and icon") say:
//! - **name:** macOS's menu bar;
//! - **id:** Windows' task-bar group (AppUserModelID), X11's `WM_CLASS`, Wayland's `app_id`;
//! - **icon:** the macOS Dock; each window on Windows and X11; nothing on Wayland, which takes it from the `.desktop`
//!   file the id names.
//!
//! An engine without these exports opens the window as before.

use std::ffi::c_char;

use lilyframe_host::app_window::AppManifest;

/// The largest side an icon's image may have (the engine's: the Dock's 512 points at 2x).
pub const MAX_SIDE: u32 = 1024;
/// The most images one icon holds (the engine's).
pub const MAX_IMAGES: usize = 32;
/// The largest icon file read.
pub const MAX_FILE_BYTES: u64 = 4 << 20;
/// The longest id the engine keeps.
pub const MAX_ID_LENGTH: usize = 128;
/// The longest name given (`desktop::set_app_name` keeps as many).
pub const MAX_NAME_CHARS: usize = 64;

/// `engine_set_app_identity(name, id)`: what the platform took (1 the name, 2 the id).
pub type SetIdentityFn = unsafe extern "C" fn(*const c_char, *const c_char) -> i32;
/// `window_set_icon_rgba(window, count, sizes, rgba, bytes)`: where the icon went (-1 refused, 0 nowhere, 1 the
/// window's, 2 the application's).
pub type SetIconFn = unsafe extern "C" fn(i32, i32, *const i32, *const u8, i64) -> i32;

/// One image of an icon: straight RGBA, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// An icon: its images smallest first, one of each size.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    images: Vec<Image>,
}

impl Icon {
    /// The images given, the first of each size kept, smallest first. None when none is left, or when one does not
    /// fit (a side of 0 or past `MAX_SIDE`, pixels that are not width × height × 4 bytes).
    /// More than `MAX_IMAGES` sizes: the largest are dropped.
    pub fn from_images(images: impl IntoIterator<Item = Image>) -> Option<Icon> {
        let mut kept: Vec<Image> = Vec::new();
        for image in images {
            let fits = (1..=MAX_SIDE).contains(&image.width)
                && (1..=MAX_SIDE).contains(&image.height)
                && image.rgba.len() as u64 == u64::from(image.width) * u64::from(image.height) * 4;
            if !fits {
                return None;
            }
            if !kept.iter().any(|k| k.width == image.width && k.height == image.height) {
                kept.push(image);
            }
        }
        kept.sort_by_key(|i| u64::from(i.width) * u64::from(i.height));
        kept.truncate(MAX_IMAGES);
        (!kept.is_empty()).then_some(Icon { images: kept })
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    /// As `window_set_icon_rgba` takes them: the sizes in width, height pairs, and the pixels one image after another.
    pub fn pack(&self) -> (Vec<i32>, Vec<u8>) {
        let sizes = self.images.iter().flat_map(|i| [i.width as i32, i.height as i32]).collect();
        let mut rgba = Vec::with_capacity(self.images.iter().map(|i| i.rgba.len()).sum());
        for image in &self.images {
            rgba.extend_from_slice(&image.rgba);
        }
        (sizes, rgba)
    }
}

/// One icon image from a PNG file.
///
/// Checked before anything is decoded:
/// - a regular file, at most `MAX_FILE_BYTES`;
/// - a PNG signature;
/// - a size, from its header, of at most `MAX_SIDE` a side.
///
/// It is then decoded by lilyframe-host's decoder, the system's (Windows Imaging Component, ImageIO). Linux has none
/// yet, so no icon is read there.
pub fn read_png(path: &str) -> Result<Image, String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{path}: not a file"));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("{path}: larger than {} MB", MAX_FILE_BYTES >> 20));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES).read_to_end(&mut bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    decode_png(&bytes).map_err(|why| format!("{path}: {why}"))
}

/// `read_png`'s checks and decode, on bytes.
pub fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    if lilyframe_host::decode::format(bytes) != Some(lilyframe_host::decode::Format::Png) {
        return Err("not a PNG".into());
    }
    let (width, height) = lilyframe_host::decode::size(bytes).ok_or("not a PNG with a size")?;
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("{width}x{height}: each side must be at most {MAX_SIDE} pixels"));
    }
    let (w, h, rgba) = lilyframe_host::decode::decode(bytes).ok_or(if cfg!(any(windows, target_os = "macos")) {
        "not a PNG that can be decoded"
    } else {
        "FrogLight has no image decoder on this system yet"
    })?;
    if (w, h) != (width, height) || rgba.len() as u64 != u64::from(w) * u64::from(h) * 4 {
        return Err("not a PNG that can be decoded".into());
    }
    Ok(Image { width: w, height: h, rgba })
}

/// Whether the engine keeps `id` as it is: 1 to `MAX_ID_LENGTH` letters, digits, '.', '_' or '-', not starting or
/// ending with '.'.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LENGTH
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The id of an app that names none: "dev.froglight." then its name's ASCII letters and digits, lowercase, each run of
/// anything else one '-' ("VS Compiled" → "dev.froglight.vs-compiled"). Without a name, it is FrogLight's own:
/// "dev.froglight". The name must be one letter or digit at least, or there is no id.
pub fn id_from_name(name: &str) -> Option<String> {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let id = format!("dev.froglight.{}", &slug[..slug.len().min(MAX_ID_LENGTH - "dev.froglight.".len())]);
    (!slug.is_empty()).then(|| id.trim_end_matches('-').to_owned())
}

/// What the app asks for: its name, its id and its icon's files, the options' over its manifest's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub name: Option<String>,
    pub id: Option<String>,
    pub icon_files: Vec<String>,
}

impl Request {
    /// The request for these sources, in this order:
    /// - **name:** `--app-name`, else `fallback_name` (an Electron app's own), else the manifest's `name`;
    /// - **id:** `--app-id`, else derived from the name (`id_from_name`);
    /// - **icon:** the `--icon` files, else the manifest's icons a window may show (`ManifestIcon::for_window`, each
    ///   one the site's file).
    pub fn resolve(
        name: Option<&str>,
        id: Option<&str>,
        icons: &[String],
        fallback_name: Option<&str>,
        manifest: Option<&AppManifest>,
    ) -> Request {
        let name = name
            .or(fallback_name)
            .map(str::to_owned)
            .or_else(|| manifest.and_then(|m| m.name.clone()))
            .map(|n| lilyframe_host::app_window::window_title(&n).chars().take(MAX_NAME_CHARS).collect::<String>())
            .filter(|n| !n.trim().is_empty());
        let id = match id {
            Some(id) => Some(id.to_owned()),
            None => name.as_deref().and_then(id_from_name),
        };
        let icon_files = if !icons.is_empty() {
            icons.to_vec()
        } else {
            manifest
                .map(|m| m.icons.iter().filter(|i| i.for_window()).filter_map(|i| i.file.as_deref()))
                .into_iter()
                .flatten()
                .map(os_path)
                .collect()
        };
        Request { name, id, icon_files }
    }

    /// The icon from `icon_files`, each read by `read_png`: the files that cannot be read are told in `skipped`.
    pub fn icon(&self, skipped: &mut Vec<String>) -> Option<Icon> {
        let images: Vec<Image> = self
            .icon_files
            .iter()
            .filter_map(|f| read_png(f).map_err(|why| skipped.push(why)).ok())
            .collect();
        Icon::from_images(images)
    }
}

/// A site's file as the system names it (the host keeps them with `\\`, as Windows does).
fn os_path(file: &str) -> String {
    if cfg!(windows) { file.to_owned() } else { file.replace('\\', "/") }
}

/// What the engine answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// `engine_set_app_identity`'s bits (1 the name, 2 the id), None without the export or nothing to give.
    pub taken: Option<i32>,
    /// `window_set_icon_rgba`'s answer for the application (window 0), None without the export or an icon.
    pub icon: Option<i32>,
}

/// Gives the engine the app's name, id and icon, before its window is made: the id is a window hint, and Windows wants
/// the AppUserModelID before the first window is shown. The icon goes to window 0, the application: the Dock on macOS,
/// the next window on Windows and X11. A missing export is skipped.
pub fn apply(set_identity: Option<SetIdentityFn>, set_icon: Option<SetIconFn>, request: &Request, icon: Option<&Icon>) -> Applied {
    let mut applied = Applied::default();
    let name = request.name.as_deref().map(crate::engine::c);
    // (An id the engine would not keep as it is is not given: `--app-id` refuses one, a derived one is always kept.)
    let id = request.id.as_deref().filter(|id| is_valid_id(id)).map(crate::engine::c);
    if let Some(set) = set_identity
        && (name.is_some() || id.is_some())
    {
        // SAFETY: the engine's export, given NUL-terminated strings (or null) that outlive the call.
        applied.taken = Some(unsafe {
            set(name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()), id.as_ref().map_or(std::ptr::null(), |i| i.as_ptr()))
        });
    }
    if let (Some(set), Some(icon)) = (set_icon, icon) {
        let (sizes, rgba) = icon.pack();
        // SAFETY: `sizes` holds 2 × count sides and `rgba` exactly their pixels, alive for the call (the engine copies).
        applied.icon = Some(unsafe { set(0, (sizes.len() / 2) as i32, sizes.as_ptr(), rgba.as_ptr(), rgba.len() as i64) });
    }
    applied
}

/// Where the icon went, in words, for the start's line.
pub fn placement(answer: Option<i32>) -> &'static str {
    match answer {
        None => "not set (this engine predates window icons)",
        Some(2) => "the application's (the Dock)",
        Some(1) => "the window's",
        Some(0) => "nowhere (this system takes it from the app's .desktop file)",
        Some(_) => "refused by the engine",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilyframe_host::app_window::ManifestIcon;
    use std::sync::Mutex;

    fn image(side: u32, shade: u8) -> Image {
        Image { width: side, height: side, rgba: vec![shade; (side * side * 4) as usize] }
    }

    #[test]
    fn an_icon_keeps_one_image_a_size_smallest_first() {
        let icon = Icon::from_images([image(32, 1), image(16, 2), image(32, 3), image(256, 4)]).unwrap();
        let sides: Vec<u32> = icon.images().iter().map(|i| i.width).collect();
        assert_eq!(sides, [16, 32, 256]);
        assert_eq!(icon.images()[1].rgba[0], 1, "the first 32 given is kept");
        let (sizes, rgba) = icon.pack();
        assert_eq!(sizes, [16, 16, 32, 32, 256, 256]);
        assert_eq!(rgba.len(), (16 * 16 + 32 * 32 + 256 * 256) * 4);
        assert_eq!((rgba[0], rgba[16 * 16 * 4], rgba[rgba.len() - 1]), (2, 1, 4));
    }

    #[test]
    fn an_icon_refuses_images_that_do_not_fit() {
        assert!(Icon::from_images([]).is_none());
        assert!(Icon::from_images([image(1025, 0)]).is_none(), "past MAX_SIDE");
        assert!(Icon::from_images([Image { width: 0, height: 4, rgba: vec![] }]).is_none());
        assert!(Icon::from_images([Image { width: 4, height: 4, rgba: vec![0; 63] }]).is_none(), "pixels short");
        assert!(Icon::from_images([image(16, 0), Image { width: 2, height: 2, rgba: vec![0; 17] }]).is_none());
        let many = Icon::from_images((1..=40).map(|s| image(s, 0))).unwrap();
        assert_eq!(many.images().len(), MAX_IMAGES);
        assert_eq!(many.images()[MAX_IMAGES - 1].width, MAX_IMAGES as u32, "the largest are dropped");
        assert!(Icon::from_images([image(1024, 0)]).is_some());
    }

    /// A PNG made here (zlib stored blocks, no compression): `side` × `side` RGBA, every pixel `rgba`.
    fn png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for &b in data {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            let mut typed = kind.to_vec();
            typed.extend_from_slice(body);
            out.extend_from_slice(&typed);
            out.extend_from_slice(&crc(&typed).to_be_bytes());
        }
        let mut raw = Vec::new();
        for _ in 0..height {
            raw.push(0);
            for _ in 0..width {
                raw.extend_from_slice(&rgba);
            }
        }
        let mut z = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (i, block) in blocks.iter().enumerate() {
            z.push(u8::from(i + 1 == blocks.len()));
            z.extend_from_slice(&(block.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
            z.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in &raw {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = width.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn a_png_is_checked_before_it_is_decoded() {
        assert_eq!(decode_png(b"GIF89a....").unwrap_err(), "not a PNG");
        assert!(decode_png(&png(2048, 16, [0; 4])).unwrap_err().contains("at most 1024"), "refused by its header");
        assert!(decode_png(&png(16, 1025, [0; 4])).is_err());
        let mut truncated = png(16, 16, [1, 2, 3, 4]);
        truncated.truncate(20);
        assert!(decode_png(&truncated).is_err());
        // Decoded where lilyframe-host has a decoder (Windows, macOS): straight RGBA, as given.
        if cfg!(any(windows, target_os = "macos")) {
            let image = decode_png(&png(16, 8, [10, 20, 30, 128])).unwrap();
            assert_eq!((image.width, image.height), (16, 8));
            assert_eq!(&image.rgba[..4], &[10, 20, 30, 128]);
        } else {
            assert!(decode_png(&png(16, 8, [10, 20, 30, 128])).unwrap_err().contains("no image decoder"));
        }
    }

    #[test]
    fn read_png_refuses_what_is_no_small_png_file() {
        let dir = std::env::temp_dir().join(format!("froglight-identity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.png");
        std::fs::write(&big, vec![0u8; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        assert!(read_png(&big.to_string_lossy()).unwrap_err().contains("larger than"));
        assert!(read_png(&dir.to_string_lossy()).unwrap_err().contains("not a file"));
        assert!(read_png(&dir.join("none.png").to_string_lossy()).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ids_are_kept_as_given_or_derived_from_the_name() {
        for id in ["dev.frog.Sample", "a", "my_app-2", &"x".repeat(MAX_ID_LENGTH)] {
            assert!(is_valid_id(id), "{id}");
        }
        for id in ["", ".a", "a.", "a b", "é", "a/b", &"x".repeat(MAX_ID_LENGTH + 1)] {
            assert!(!is_valid_id(id), "{id}");
        }
        assert_eq!(id_from_name("VsCompiled").as_deref(), Some("dev.froglight.vscompiled"));
        assert_eq!(id_from_name("  VS  Compiled — 2! ").as_deref(), Some("dev.froglight.vs-compiled-2"));
        assert_eq!(id_from_name("Écrire").as_deref(), Some("dev.froglight.crire"));
        assert_eq!(id_from_name("— !").as_deref(), None);
        let long = id_from_name(&"a".repeat(500)).unwrap();
        assert!(long.len() <= MAX_ID_LENGTH && is_valid_id(&long));
    }

    fn manifest() -> AppManifest {
        let icon = |src: &str, purpose: &str, file: Option<&str>| ManifestIcon {
            src: src.into(),
            purpose: purpose.split_whitespace().map(str::to_owned).collect(),
            file: file.map(str::to_owned),
            ..Default::default()
        };
        AppManifest {
            name: Some("VsCompiled".into()),
            icons: vec![
                icon("code-192.png", "", Some("C:\\site\\code-192.png")),
                icon("mask.png", "maskable", Some("C:\\site\\mask.png")),
                icon("outside.png", "", None),
                icon("code-512.png", "any", Some("C:\\site\\code-512.png")),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_options_come_before_the_manifest() {
        let m = manifest();
        let from_manifest = Request::resolve(None, None, &[], None, Some(&m));
        assert_eq!(from_manifest.name.as_deref(), Some("VsCompiled"));
        assert_eq!(from_manifest.id.as_deref(), Some("dev.froglight.vscompiled"));
        assert_eq!(from_manifest.icon_files, [os_path("C:\\site\\code-192.png"), os_path("C:\\site\\code-512.png")], "maskable and outside the site: not");

        let options = Request::resolve(Some("Frog Code"), Some("dev.frog.code"), &["a.png".into()], Some("Electron"), Some(&m));
        assert_eq!(options, Request { name: Some("Frog Code".into()), id: Some("dev.frog.code".into()), icon_files: vec!["a.png".into()] });
        let electron = Request::resolve(None, None, &[], Some("Code - OSS"), Some(&m));
        assert_eq!((electron.name.as_deref(), electron.id.as_deref()), (Some("Code - OSS"), Some("dev.froglight.code-oss")));
        assert_eq!(Request::resolve(None, None, &[], None, None), Request::default(), "nothing asked: nothing given");
        let invisible = Request::resolve(Some("\u{202E}\u{200B}"), None, &[], None, None);
        assert_eq!(invisible.name, None, "a name of invisible characters is none");
    }

    static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "C" fn fake_identity(name: *const c_char, id: *const c_char) -> i32 {
        let text = |p: *const c_char| if p.is_null() { "null".to_owned() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() };
        CALLS.lock().unwrap().push(format!("identity {} {}", text(name), text(id)));
        3
    }

    unsafe extern "C" fn fake_icon(window: i32, count: i32, sizes: *const i32, rgba: *const u8, bytes: i64) -> i32 {
        let sizes = unsafe { std::slice::from_raw_parts(sizes, (count * 2) as usize) };
        let first = unsafe { *rgba };
        CALLS.lock().unwrap().push(format!("icon {window} {count} {sizes:?} {bytes} {first}"));
        2
    }

    #[test]
    fn an_engine_without_the_exports_is_left_as_it_was() {
        let request = Request { name: Some("App".into()), id: Some("dev.frog.app".into()), icon_files: vec![] };
        let icon = Icon::from_images([image(16, 7), image(32, 9)]).unwrap();
        assert_eq!(apply(None, None, &request, Some(&icon)), Applied { taken: None, icon: None });
        assert_eq!(placement(None), "not set (this engine predates window icons)");

        CALLS.lock().unwrap().clear();
        let applied = apply(Some(fake_identity), Some(fake_icon), &request, Some(&icon));
        assert_eq!(applied, Applied { taken: Some(3), icon: Some(2) });
        let invalid = Request { name: None, id: Some("not valid".into()), icon_files: vec![] };
        apply(Some(fake_identity), Some(fake_icon), &invalid, None);
        apply(Some(fake_identity), Some(fake_icon), &Request::default(), None);
        let name_only = Request { name: Some("App".into()), id: Some("not valid".into()), icon_files: vec![] };
        apply(Some(fake_identity), Some(fake_icon), &name_only, None);
        assert_eq!(
            *CALLS.lock().unwrap(),
            ["identity App dev.frog.app", "icon 0 2 [16, 16, 32, 32] 5120 7", "identity App null"],
            "an id the engine would not keep is not given, and with nothing left nothing is called"
        );
    }
}
