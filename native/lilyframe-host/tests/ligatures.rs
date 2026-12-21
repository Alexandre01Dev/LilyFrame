//! Letters a face draws as one glyph: the host is asked for that glyph, the next letter goes after it, and what is selected
//! is the text's own letters. (The engine's shaping stood in for: Times' fi is 0.556 em wide.)
#![cfg(target_os = "macos")]
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};
use std::ffi::{c_char, CStr};

const FI: u16 = 0xE123;
const END: u16 = 0xE124;

unsafe extern "C" fn none(_: *const c_char, _: *const u16, _: i32, _: *mut u16) -> i32 {
    0
}

unsafe extern "C" fn sequence(file: *const c_char, text: *const u16, length: i32, out: *mut u16) -> i32 {
    // SAFETY: the host gives a string, and `length` units both ways.
    let (file, text, out) = unsafe {
        (CStr::from_ptr(file).to_str().unwrap(), std::slice::from_raw_parts(text, length as usize), std::slice::from_raw_parts_mut(out, length as usize))
    };
    if !file.contains("Times") || String::from_utf16_lossy(text) != "fi" {
        return 0;
    }
    out.copy_from_slice(&[FI, END]);
    1
}

unsafe extern "C" fn advance(_: *const c_char, codepoint: u32, em: *mut f32) -> i32 {
    let is = codepoint == u32::from(FI) || codepoint == u32::from(END);
    // SAFETY: the host's own float.
    unsafe { *em = if codepoint == u32::from(FI) { 0.556 } else { 0.0 } };
    i32::from(is)
}

#[derive(Default)]
struct NotingHost {
    asked: Vec<u32>,
}

impl Textures for NotingHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for NotingHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        self.asked.push(codepoint);
        Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

#[test]
fn letters_drawn_as_one_glyph() {
    if !std::path::Path::new("/System/Library/Fonts/Times.ttc").is_file() {
        return;
    }
    assert!(lilyframe_host::clusters::install(Some(none), Some(advance)));
    lilyframe_host::clusters::install_sequence(Some(sequence));
    assert_eq!(lilyframe_host::clusters::joined("/a/Times.ttc", "un fin", &[(3, 2, 7)]), "un \u{E123}\u{E124}n");
    assert_eq!(lilyframe_host::clusters::glyph_of("/a/Times.ttc", 0xE123), Some((7, false)));
    assert_eq!(lilyframe_host::clusters::glyph_of("/a/Times.ttc", 0xE124), Some((7, true)));
    // (Refused by the engine: its letters.)
    assert_eq!(lilyframe_host::clusters::joined("/a/Arial.ttf", "un fin", &[(3, 2, 7)]), "un fin");

    let dir = std::env::temp_dir().join(format!("lilyframe-host-ligatures-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!DOCTYPE html><style>body{margin:0;font:100px/100px Times}div{float:left;clear:both}</style>\
         <div>fin</div><div style='letter-spacing:1px'>fil</div><div style='font-variant-ligatures:none'>fie</div>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 400.0, None).unwrap();
    let (mut host, mut list) = (NotingHost::default(), DrawList::new());
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 400.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    let asked: String = host.asked.iter().filter_map(|&c| char::from_u32(c)).filter(|&c| c != '\u{E124}').collect();
    assert_eq!(asked, "\u{E123}nfilfie");
    // Its box is the ligature and the n (Times' n is half an em); what is selected is the text's.
    let text = (0..opened.view.page.nodes.len()).find(|&n| opened.view.page.nodes[n].text.as_deref() == Some("fin")).unwrap();
    let block = opened.view.page.nodes[text].parent.unwrap();
    let width = opened.view.doc.box_of(block).unwrap().width;
    assert!((width - 105.6).abs() < 0.2, "{width}");
    opened.view.select_all();
    assert_eq!(opened.view.selected_text().split_whitespace().collect::<Vec<_>>(), ["fin", "fil", "fie"]);
}
