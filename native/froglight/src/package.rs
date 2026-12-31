//! Deployment is separate from the page's launch modes. A shared application is
//! the standard, portable AOT archive. A modular one additionally carries its
//! desktop host. A standalone one has a small, static layout/paint runtime.
use crate::own_places::{OwnPlaces, warn_of_file};
use crate::parts::{self, Part};
use crate::{Args, aot, engine};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Shared,
    Modular,
    Standalone,
}

pub fn select(slot: &mut Option<Mode>, mode: Mode) -> Result<(), String> {
    if slot.replace(mode).is_some() {
        return Err("select only one of --shared, --modular and --standalone".into());
    }
    Ok(())
}

fn executable(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

fn host() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())
}

/// Only the dedicated modular host auto-opens an adjacent application.
pub fn default_bundle() -> Option<String> {
    let exe = host().ok()?;
    if exe.file_stem()?.to_str()? != "FrogLightApp" {
        return None;
    }
    Some(exe.with_file_name("app.lfb").to_str()?.to_owned())
}

/// What the maker of this application grants its own page (`--grant`'s words), said in the application's Info.plist under
/// `FrogLightGrant`. An archive never adds a capability to itself (aot.rs): this one is said beside the program, in the file
/// macOS seals with it, by who could as well have changed the program. Asked for the application beside this host alone
/// ([`default_bundle`]), never for an archive a user opens.
#[cfg(target_os = "macos")]
pub fn granted_by_its_maker() -> Option<String> {
    // Contents/MacOS/FrogLightApp
    let plist = host().ok()?.parent()?.parent()?.join("Info.plist");
    let text = fs::read_to_string(&plist).ok().filter(|t| t.len() < 1 << 20)?;
    plist_text(&text, "FrogLightGrant")
}
#[cfg(not(target_os = "macos"))]
pub fn granted_by_its_maker() -> Option<String> {
    None
}

/// The text of a key of an XML property list; None when it is not there once, or is no text.
#[cfg(any(target_os = "macos", test))]
fn plist_text(plist: &str, key: &str) -> Option<String> {
    // (What is in a comment is not said.)
    let mut said = String::with_capacity(plist.len());
    let mut rest = plist;
    while let Some((before, comment)) = rest.split_once("<!--") {
        said.push_str(before);
        rest = comment.split_once("-->")?.1;
    }
    said.push_str(rest);
    let name = format!("<key>{key}</key>");
    let mut found = said.split(&name);
    let (_, after, more) = (found.next()?, found.next()?, found.next());
    let text = after.trim_start().strip_prefix("<string>")?.split_once("</string>")?.0;
    (more.is_none() && !text.contains(['<', '&'])).then(|| text.trim().to_owned())
}

fn component(name: &str) -> Result<PathBuf, String> {
    let file = host()?.with_file_name(name);
    if !file.is_file() {
        return Err(format!("missing component {} in the FrogLight SDK", file.display()));
    }
    Ok(file)
}

/// A full SDK may receive either kind of shared page. Resolve only the fixed
/// runtime beside the SDK, never a program supplied by the page or its folder.
pub fn open_lite(args: &[String]) -> Option<Result<i32, String>> {
    let path = match args {
        [option, path] if option == "--check-shared" => path,
        [path, ..] if !path.starts_with('-') => path,
        _ => return None,
    };
    if !path.ends_with(".lfb") || !Path::new(path).is_file() {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let mut magic = [0; 8];
    file.seek(SeekFrom::End(-8)).ok()?;
    file.read_exact(&mut magic).ok()?;
    if &magic != b"FLSTAT01" {
        return None;
    }
    Some(component(&executable("froglight-lite")).and_then(|exe| {
        std::process::Command::new(exe).args(args).status().map(|s| s.code().unwrap_or(1)).map_err(|e| e.to_string())
    }))
}

/// What a node has that Lite does not draw, or does nothing with; None for one it shows as the full host does.
fn beyond_lite(n: &lilyframe_host::page::Node) -> Option<&'static str> {
    use lilyframe_host::page::Control;
    let t = &n.text_style;
    let text = n.text.is_some();
    [
        (n.background.is_some(), "a background picture or gradient"),
        (n.mask.is_some(), "a mask"),
        (n.border_image.is_some(), "a border image"),
        (n.iframe.is_some(), "a frame"),
        (n.media.is_some(), "a video or a sound"),
        (n.field.is_some() || n.date_input.is_some(), "a field to type in"),
        (matches!(n.control, Control::Select | Control::ListBox | Control::ListOption) || n.gauge.is_some(), "a list, a slider or a gauge"),
        (n.tag.as_deref() == Some("summary"), "a part to unfold (details)"),
        (n.href.as_ref().is_some_and(|s| !s.starts_with('#')), "a link to another page"),
        (n.motion.is_some(), "an animation or a transition"),
        (n.filter.is_some() || n.backdrop.is_some(), "a filter"),
        (n.shadows.is_some() || (text && t.shadow.is_some()), "a shadow"),
        (n.group_opacity.is_some_and(|o| o != 1.0), "an opacity"),
        (n.blend != 0, "a blend mode"),
        (n.clip_path.is_some() || n.border_shape.is_some(), "a clipping shape"),
        (n.gap_rules.is_some(), "rules in its gaps"),
        (n.factors.is_some(), "a transformation in depth"),
        (n.text_overflow, "text-overflow: ellipsis"),
        (text && (t.stroke.is_some() || t.emphasis.is_some() || t.inset.is_some()), "a text's stroke, emphasis marks or inset lines"),
        (text && n.style.line_axis().0, "vertical text"),
    ]
    .into_iter()
    .find_map(|(has, what)| has.then_some(what))
}

/// A character no font was chosen for: Lite would draw a box, as the full host would not.
fn without_font(page: &lilyframe_host::page::Page) -> Option<char> {
    page.nodes.iter().find_map(|n| lilyframe_host::font_fallback::without_font(&n.text_style.face, n.text.as_deref()?))
}

/// Cache eligibility allows a live host to restyle on resize. Lite cannot,
/// so also exclude linked styles, conditional rules and viewport dimensions.
fn automatic(args: &Args, archive: &aot::Build, doc: &str, scripts: bool, page: &lilyframe_host::page::Page) -> bool {
    let unsupported = page.nodes.iter().find_map(beyond_lite);
    let reason = if scripts || !args.scripts || args.with_js || args.with_angle {
        "scripts or explicitly requested components"
    } else if let Some(what) = unsupported {
        what
    } else if !archive.static_eligible() {
        "the compiler cannot certify this page as static"
    } else if without_font(page).is_some() {
        "a character no font was found for"
    } else if component(&executable("froglight-lite")).is_err() {
        "the Lite template is absent"
    } else {
        // This is an extra veto, not an HTML parser. A hit in ordinary text can
        // only keep the full runtime. Do not try to evaluate CSS conditions.
        let lower = doc.to_ascii_lowercase();
        let dynamic = [
            "@",
            r#""t":"link""#,
            r#""media":"#,
            "opacity",
            "shadow",
            "text-decoration",
            "transform",
            "filter",
            "gradient(",
            "position",
            "url(",
            "calc(",
            "clip-path",
            "writing-mode",
            "text-overflow",
            "visibility",
            "z-index",
            "transition",
            "animation",
            "/*",
            r"\\",
        ]
        .iter()
        .any(|needle| lower.contains(needle));
        let viewport = lower.split(|c: char| !c.is_ascii_alphabetic()).any(|unit| {
            let unit = unit.strip_prefix(['d', 's', 'l']).unwrap_or(unit);
            matches!(unit, "vw" | "vh" | "vi" | "vb" | "vmin" | "vmax")
        });
        if !dynamic && !viewport {
            eprintln!("froglight: --auto selected froglight-lite (static page)");
            return true;
        }
        "potentially dynamic or advanced CSS"
    };
    eprintln!("froglight: --auto selected full froglight ({reason})");
    false
}

/// The parts a page shown by the full FrogLight takes, its files known (`Build::code`).
fn full_parts(args: &Args, archive: &aot::Build, dom: &lilyframe_host::scripts::Dom, page: &lilyframe_host::Opened, native: bool, scripts: bool) -> Result<Vec<Part>, String> {
    let mut chosen = Vec::new();
    // What opens the inspector in an application is its manifest's to say (docs/inspector.md): nothing, unless it does.
    let said = page.view.app_window.as_ref().and_then(|a| a.manifest.inspector.as_ref());
    let opened = said.is_some_and(|v| v.boolean() == Some(true) || matches!(v.str(), Some("keys" | "program")));
    let app = component(&executable("froglight-app")).ok().map(|path| (parts::compiled(&path), path));
    // (A page's Froglet is compiled: whether it draws with std.webgl cannot be read from it.)
    let small = match &app {
        None => Err("the SDK has no froglight-app, the runtime without it"),
        Some((has, _)) if has.is_empty() => Err("froglight-app does not say what it was compiled with"),
        Some(_) if args.with_inspector => Err("--with-inspector"),
        Some(_) if opened => Err("the application's manifest opens it"),
        Some((has, _)) if args.grant.web_views && !has.iter().any(|p| p == "web-views") => Err("froglight-app shows no pages of the web (--grant web-views)"),
        Some((has, _)) if native && !has.iter().any(|p| p == "webgl") => Err("froglight-app lacks the WebGL of a page written in Froglet"),
        Some(_) => Ok(()),
    };
    let (runtime, linked) = match (&small, app) {
        (Ok(()), Some((has, path))) => (path, has.iter().any(|p| p == "engine")),
        _ => (host()?, cfg!(feature = "static-engine")),
    };
    let named = |path: PathBuf, name: &str| vec![(path, name.to_owned())];
    chosen.push(Part { name: "FrogLight", kept: true, why: "the page needs the full runtime".into(), files: named(runtime, &executable("FrogLightApp")) });
    chosen.push(match small {
        Ok(()) => Part { name: "the inspector", kept: false, why: "nothing opens it in this application (--with-inspector)".into(), files: Vec::new() },
        Err(why) => Part { name: "the inspector", kept: true, why: format!("{why}; in FrogLight"), files: Vec::new() },
    });
    chosen.push(if linked {
        Part { name: "the engine", kept: true, why: "linked into FrogLight".into(), files: Vec::new() }
    } else {
        Part { name: "the engine", kept: true, why: "FrogLight draws with it".into(), files: named(component(engine::LIBRARY)?, engine::LIBRARY) }
    });
    // The bridges: the SDK's own, and the one on V8 beside it where the SDK has both.
    let (prefix, suffix) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let library = format!("{prefix}lilyframe_jsbridge{suffix}");
    let v8 = component(&format!("{prefix}lilyframe_jsbridge_v8{suffix}")).ok();
    let own = component(&library).ok();
    let code = archive.code();
    // The application's other pages, which this one may open.
    let other = code.iter().find(|(name, text)| {
        *name != args.page && !name.ends_with("js") && text.to_ascii_lowercase().contains("<script")
    });
    let code = code.iter().map(|(name, text)| (name.as_str(), text.as_str()));
    let (needed, why) = match args.js {
        Some(engine) => (engine, "--js".to_owned()),
        None if args.with_js && !scripts => (Some(parts::Engine::QuickJs), "--with-js".to_owned()),
        None if native && args.grant.web_views => (Some(parts::Engine::QuickJs), "the pages of the web it shows have scripts (--grant web-views)".to_owned()),
        None if !scripts && other.is_none() && opened => (Some(parts::Engine::QuickJs), "the inspector its manifest opens is a page with scripts".to_owned()),
        // (A page of Froglet runs without a bridge, but not the pages it may show in a frame, which can be any.)
        None if native && archive.froglet_holds("iframe") => (Some(parts::Engine::V8), "the page's Froglet names a frame, whose page may have scripts".to_owned()),
        None => match (parts::engine(scripts || other.is_some(), code, parts::far(&dom.document).as_deref()), other) {
            ((engine, why), Some((name, _))) if !scripts => (engine, format!("{name} holds a script; {why}")),
            (found, _) => found,
        },
    };
    if v8.is_some() {
        for (name, engine, file) in [("QuickJS", parts::Engine::QuickJs, own), ("V8", parts::Engine::V8, v8)] {
            let kept = needed == Some(engine);
            let files = file.map_or(Vec::new(), |f| named(f, &library));
            if kept && files.is_empty() {
                return Err(format!("missing component {library} in the FrogLight SDK"));
            }
            let why = if kept || needed.is_none() { why.clone() } else { format!("the application takes the other engine (--js {})", if engine == parts::Engine::V8 { "v8" } else { "quickjs" }) };
            chosen.push(Part { name, kept, why, files });
        }
    } else if needed.is_none() {
        chosen.push(Part { name: "the JavaScript bridge", kept: false, why, files: own.map_or(Vec::new(), |f| named(f, &library)) });
    } else {
        // (Only one bridge: whichever engine it is on, the page has no other.)
        let why = if needed == Some(parts::Engine::V8) { format!("the SDK's only one, which should be V8's: {why}") } else { "the page's scripts, or a frame's".into() };
        chosen.push(Part { name: "the JavaScript bridge", kept: true, why, files: named(component(&library)?, &library) });
    }
    let names = if cfg!(windows) {
        ["libEGL.dll", "libGLESv2.dll"]
    } else if cfg!(target_os = "macos") {
        ["libEGL.dylib", "libGLESv2.dylib"]
    } else {
        ["libEGL.so", "libGLESv2.so"]
    };
    chosen.push(if args.with_angle {
        let files = names.iter().map(|name| Ok((component(name)?, (*name).to_owned()))).collect::<Result<_, String>>()?;
        Part { name: "ANGLE", kept: true, why: "--with-angle".into(), files }
    } else {
        let why = if cfg!(target_os = "macos") { "macOS has its own, which WebGL uses" } else { "WebGL then needs one of the system's (--with-angle)" };
        Part { name: "ANGLE", kept: false, why: why.into(), files: Vec::new() }
    });
    Ok(chosen)
}

/// `parts`: what goes with the page, asked once the page is written.
fn modular(
    dest: &Path,
    places: &OwnPlaces,
    write: impl FnOnce(&Path) -> Result<(), String>,
    parts: impl FnOnce() -> Result<Vec<Part>, String>,
) -> Result<(), String> {
    // Reserve a new directory. Never replace an unrelated file or follow a
    // pre-existing component symlink. Publish the executable last.
    fs::create_dir(dest).map_err(|e| format!("--modular needs a new directory {}: {e}", dest.display()))?;
    let mut made = Vec::new();
    let result = (|| {
        let app = dest.join("app.lfb");
        write(&app)?;
        made.push(app);
        let parts = parts()?;
        parts::say(&parts);
        for (src, name) in parts.into_iter().filter(|p| p.kept).flat_map(|p| p.files).collect::<Vec<_>>().into_iter().rev() {
            let path = dest.join(name);
            warn_of_file(places, &src);
            let mut input = fs::File::open(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let mut output = fs::File::create_new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            made.push(path);
            io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            output.set_permissions(input.metadata().map_err(|e| e.to_string())?.permissions()).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if result.is_err() {
        for file in made {
            let _ = fs::remove_file(file);
        }
        let _ = fs::remove_dir(dest);
    }
    result
}

/// A node's record without a path of this machine: its picture under the name `pictures` gives its address, and no picture
/// for its pointer, which Lite shows none of.
fn nameless(record: &[u8], pictures: &HashMap<String, String>) -> Option<Vec<u8>> {
    use lilyframe_host::{bundle::Reader, page::{self, prop}};
    let props = page::props(record)?;
    let mut out = u16::try_from(props.len()).ok()?.to_le_bytes().to_vec();
    for (tag, bytes) in props {
        let body = match tag {
            prop::IMAGE => {
                let mut r = Reader::new(bytes);
                let name = pictures.get(&r.str()?)?;
                let mut body = i32::try_from(name.len()).ok()?.to_le_bytes().to_vec();
                body.extend_from_slice(name.as_bytes());
                body.extend_from_slice(&bytes[r.position()..]);
                Cow::Owned(body)
            }
            prop::CURSOR => Cow::Owned([bytes.get(..1)?, &[0; 4]].concat()),
            _ => Cow::Borrowed(bytes),
        };
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&u32::try_from(body.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&body);
    }
    Some(out)
}

fn static_page(archive: &aot::Build, site: &str, page: &lilyframe_host::Opened) -> Result<Vec<u8>, String> {
    use lilyframe_host::{bundle::Bundle, images::prepared};
    let mut bundle = Bundle::parse(&archive.static_page()?)?;
    let images = page.view.page.nodes.iter().filter_map(|n| n.image.as_deref());
    if images.clone().any(|img| img.is_background || img.under.is_some() || img.size != "100% 100%") {
        return Err("it has an image drawn otherwise than whole in its box (object-fit: fill)".into());
    }
    bundle.images.clear();
    let mut names = HashMap::new();
    if images.clone().next().is_some() {
        // Use the host's site confinement, static-image check, size limits and EXIF orientation.
        let mut prepared = prepared::load(site, &prepared::compile(site, &page.view)).ok_or("invalid image cache")?;
        for image in images {
            if names.contains_key(&image.address) {
                continue;
            }
            let item = prepared
                .remove(&image.address)
                .ok_or("it has an image that is no small local still PNG or JPEG file")?;
            let name = format!("picture {}", names.len());
            names.insert(image.address.clone(), name.clone());
            bundle.images.insert(name, item);
        }
    }
    for (_, record) in &mut bundle.nodes {
        *record = nameless(record, &names).ok_or("one of its records does not read")?;
    }
    Ok(bundle.write_page())
}

/// The payload has no executable section. The same bytes can be shared,
/// installed beside a runtime or appended to a Windows or ELF executable.
fn lite_archive(picture: &[u8], (w, h): (i32, i32)) -> Result<Vec<u8>, String> {
    if picture.len() > (128 << 20) || w > 16384 || h > 16384 || i64::from(w) * i64::from(h) > 33_554_432 {
        return Err("static page or surface too large".into());
    }
    let mut packed = crate::page_deflate::zlib(picture);
    if packed.len() > (128 << 20) {
        return Err("static archive too large".into());
    }
    packed.extend_from_slice(&(packed.len() as u64).to_le_bytes());
    packed.extend_from_slice(&w.to_le_bytes());
    packed.extend_from_slice(&h.to_le_bytes());
    packed.extend_from_slice(&lilyframe_host::bytecode::fnv1a64(&packed).to_le_bytes());
    packed.extend_from_slice(b"FLSTAT01");
    Ok(packed)
}

fn emit(dest: &Path, data: &[u8], launch: bool) -> Result<(), String> {
    let mut input = if launch {
        let template = component(&executable("froglight-lite"))?;
        Some(fs::File::open(template).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut output = fs::File::create_new(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let result = (|| -> io::Result<()> {
        if let Some(runtime) = &mut input {
            io::copy(runtime, &mut output)?;
            #[cfg(unix)]
            output.set_permissions(runtime.metadata()?.permissions())?;
        }
        output.write_all(data)?;
        output.sync_all()
    })();
    drop(output);
    if let Err(e) = result {
        let _ = fs::remove_file(dest);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn standalone(dest: &Path, places: &OwnPlaces, data: &[u8]) -> Result<(), String> {
    // Keep resources inside the .app. The Mach-O executable can be signed
    // normally without modifying its load commands or existing signature.
    if !dest.extension().is_some_and(|s| s == "app") {
        return Err("--standalone expects a new .app on macOS".into());
    }
    let template = component(&executable("froglight-lite"))?;
    warn_of_file(places, &template);
    fs::create_dir(dest).map_err(|e| e.to_string())?;
    let contents = dest.join("Contents");
    let exe = contents.join("MacOS/FrogLightApp");
    let page = contents.join("Resources/app.lfb");
    let info = contents.join("Info.plist");
    let result = (|| {
        fs::create_dir_all(contents.join("MacOS")).map_err(|e| e.to_string())?;
        fs::create_dir(contents.join("Resources")).map_err(|e| e.to_string())?;
        emit(
            &info,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>FrogLightApp</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>"#,
            false,
        )?;
        emit(&page, data, false)?;
        fs::copy(template, &exe).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        for file in [info, page, exe] {
            let _ = fs::remove_file(file);
        }
        for dir in [contents.join("Resources"), contents.join("MacOS"), contents, dest.to_owned()] {
            let _ = fs::remove_dir(dir);
        }
    }
    result
}

#[cfg(not(target_os = "macos"))]
fn standalone(dest: &Path, places: &OwnPlaces, data: &[u8]) -> Result<(), String> {
    if cfg!(windows) && !dest.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
        return Err("--standalone expects an .exe on Windows".into());
    }
    warn_of_file(places, &component(&executable("froglight-lite"))?);
    emit(dest, data, true)
}

/// A bare .lfb retains the original format. A shared .exe is a native
/// launcher plus a sibling .lfb, so it can help even on a clean machine.
fn shared(
    output: &Path,
    minimum: Option<&str>,
    lite: bool,
    js: bool,
    write: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if output.extension().is_some_and(|s| s == "lfb") {
        return write(output);
    }
    if !output.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
        return Err("--shared expects a .lfb or a Windows .exe".into());
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = (minimum, lite, js);
        Err("the shared .exe launcher targets Windows x64, use --build app.lfb on this platform".into())
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        let page = output.with_extension("lfb");
        if page.symlink_metadata().is_ok() {
            return Err(format!("shared launcher needs a new page: {}", page.display()));
        }
        let required = minimum.unwrap_or(env!("CARGO_PKG_VERSION"));
        let version = |s: &str| {
            let mut parts = s.split('.');
            let mut v = [0u16; 3];
            for value in &mut v {
                let part = parts.next()?;
                if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                *value = part.parse().ok()?;
            }
            parts.next().is_none().then_some(v)
        };
        let min = version(required).ok_or("expected --min-runtime X.Y.Z with three decimal numbers (0 to 65535)")?;
        if Some(min) < version(env!("CARGO_PKG_VERSION")) {
            return Err("minimum runtime cannot precede this SDK".into());
        }
        let src = component("froglight-launcher.exe")?;
        let template = fs::read(src).map_err(|e| e.to_string())?;
        emit(output, &template, false)?;
        let result = configure(output, required, lite, js).and_then(|_| write(&page));
        if result.is_err() {
            let _ = fs::remove_file(output);
        } else {
            eprintln!(
                "froglight: shared launcher {} ({} >= {required}, win-x64)",
                output.display(),
                if lite { "Lite" } else { "Full" }
            );
        }
        result
    }
}

/// Store requirements as a PE data resource before signing. Neither a URL
/// nor a native library path is read from the application page.
#[cfg(all(windows, target_arch = "x86_64"))]
fn configure(path: &Path, minimum: &str, lite: bool, js: bool) -> Result<(), String> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn BeginUpdateResourceW(file: *const u16, clear: i32) -> *mut c_void;
        fn UpdateResourceW(
            update: *mut c_void,
            kind: *const u16,
            name: *const u16,
            lang: u16,
            data: *mut c_void,
            len: u32,
        ) -> i32;
        fn EndUpdateResourceW(update: *mut c_void, discard: i32) -> i32;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut data = b"FLRQ1".to_vec();
    data.push(u8::from(lite) | (u8::from(js) << 1));
    data.extend_from_slice(minimum.as_bytes());
    data.push(0);
    // Both buffers outlive the update. Win32 uses integer resources for
    // RT_RCDATA (10) and the shared host's requirements (417).
    unsafe {
        let handle = BeginUpdateResourceW(wide.as_ptr(), 0);
        if handle.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        if UpdateResourceW(handle, 10 as *const u16, 417 as *const u16, 0, data.as_mut_ptr().cast(), data.len() as u32) == 0
        {
            let error = io::Error::last_os_error();
            EndUpdateResourceW(handle, 1);
            return Err(error.to_string());
        }
        if EndUpdateResourceW(handle, 0) == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

pub fn publish(
    args: &Args,
    app: bool,
    archive: &aot::Build,
    site: &str,
    size: (i32, i32),
    page: &lilyframe_host::Opened,
    output: &Path,
) -> Result<(), String> {
    let mode = args.package.unwrap_or(Mode::Shared);
    if mode == Mode::Shared && !args.lite && !args.auto_profile && output.extension().is_some_and(|s| s == "lfb") {
        return archive.write(output, site, &args.page, app, size, page);
    }
    let dom = page.dom.as_ref().ok_or("missing page DOM")?;
    let native = lilyframe_host::froglet::script_of(&dom.document)?.is_some();
    let js = !native && (!page.scripts.is_empty() || dom.has_scripts());
    let places = OwnPlaces::of(site);
    let lite = args.lite
        || mode == Mode::Standalone
        || (args.auto_profile && automatic(args, archive, &dom.document, native || js, &page.view.page));
    if !lite {
        let write = |path: &Path| archive.write(path, site, &args.page, app, size, page);
        let frames = page.view.page.nodes.iter().any(|n| n.iframe.is_some());
        if mode == Mode::Shared {
            return shared(output, args.min_runtime.as_deref(), false, js || frames, write);
        }
        return modular(output, &places, write, || full_parts(args, archive, dom, page, native, js || frames));
    }
    if native || js || !args.scripts {
        return Err(
            "the static runtime requires a page without scripts. Use --modular or --shared for JS, Froglet or --scripts off"
                .into(),
        );
    }
    let refused = |why: String| format!("FrogLight Lite cannot show this page: {why}. Use --shared or --modular without --lite, or with --auto, for the full runtime");
    if let Some(what) = page.view.page.nodes.iter().find_map(beyond_lite) {
        return Err(refused(format!("it has {what}")));
    }
    if let Some(c) = without_font(&page.view.page) {
        return Err(refused(format!("no font was found for its character U+{:04X} (is {} beside froglight?)", c as u32, engine::LIBRARY)));
    }
    let picture = static_page(archive, site, page).map_err(refused)?;
    places.warn("the compiled page", &picture);
    let data = lite_archive(&picture, size)?;
    let write = |path: &Path| emit(path, &data, false);
    match mode {
        Mode::Standalone => standalone(output, &places, &data)?,
        Mode::Modular => modular(output, &places, write, || {
            let files = vec![(component(&executable("froglight-lite"))?, executable("FrogLightApp"))];
            Ok(vec![Part { name: "FrogLight Lite", kept: true, why: "it draws all this page has: no script engine, no graphics engine".into(), files }])
        })?,
        Mode::Shared => shared(output, args.min_runtime.as_deref(), true, false, write)?,
    }
    eprintln!("froglight: {} ({} bytes of static UI, no live CSS, JS or external assets)", output.display(), data.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_applications_maker_says_what_its_page_is_granted() {
        let plist = "<dict>\n<key>CFBundleName</key><string>Pond</string>\n<key>FrogLightGrant</key>\n<string> froglet-native </string></dict>";
        assert_eq!(plist_text(plist, "FrogLightGrant").as_deref(), Some("froglet-native"));
        assert_eq!(plist_text(plist, "FrogLight"), None);
        // Another kind of value, a key said twice, one with nothing after it: nothing is granted.
        for wrong in ["<key>FrogLightGrant</key><true/>", "<key>FrogLightGrant</key><string>pty</string><key>FrogLightGrant</key><string>pty</string>", "<key>FrogLightGrant</key>", "<!-- <key>FrogLightGrant</key><string>pty</string> -->", "<!-- <key>FrogLightGrant</key><string>pty</string>"] {
            assert_eq!(plist_text(wrong, "FrogLightGrant"), None, "{wrong}");
        }
    }
}
