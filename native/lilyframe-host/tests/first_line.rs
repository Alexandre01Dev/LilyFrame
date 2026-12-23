//! `::first-line`: what its line draws is the text itself for the selection, whose characters are counted once.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct LetterHost;

impl Textures for LetterHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for LetterHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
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

/// An animation of an element's colour, or of its font, reaches what stands for its texts on the first line, but where
/// `::first-line` gives them another.
#[test]
fn an_animation_reaches_the_first_line() {
    let dir = std::env::temp_dir().join(format!("lf-first-line-animated-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>@keyframes c{from{color:#000}to{color:#ff0000}}@keyframes f{from{font-size:20px}to{font-size:80px}}\
         p{margin:0;font:16px/20px Arial;color:#00ff00}#a,#b,i{animation:c 1s linear}#c,#d{animation:f 1s linear}\
         #a::first-line,#d::first-line,#e::first-line{font-size:32px}#b::first-line,#c::first-line{color:#0000ff}</style>\
         <p id=a>one<br>two</p><p id=b>one<br>two</p><p id=c>one<br>two</p><p id=d>one<br>two</p><p id=e><i>one</i><br>two</p>",
    )
    .unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.motion_virtual_clock = true;
    // Each paragraph's first text as it is, and as it is on the first line: its colour, its font's size.
    let looks = |view: &lilyframe_host::view::View| -> Vec<[(u32, f64); 2]> {
        let nodes = &view.page.nodes;
        let at = |n: usize| (nodes[n].text_style.rgba, nodes[n].text_style.font_size);
        let ones = (0..nodes.len()).filter(|&n| nodes[n].text.as_deref() == Some("one"));
        let (there, own): (Vec<usize>, Vec<usize>) = ones.partition(|&n| nodes[n].style.first_line());
        assert_eq!((own.len(), there.len()), (5, 5));
        own.into_iter().zip(there).map(|(a, b)| [at(a), at(b)]).collect()
    };
    let rest = looks(&view);
    assert_eq!(rest[0], [(0x00ff00ff, 16.0), (0x00ff00ff, 32.0)]);
    let mut last = 0;
    for frame in 0..20 {
        let mut list = DrawList::new();
        view.frame(&mut LetterHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        let [a, b, c, d, e] = looks(&view)[..] else { panic!() };
        // Of the colour of the moment, red more and more, in the size of the line.
        assert!(a[0].0 != rest[0][0].0 && a[0].0 >= last, "frame {frame}: {a:x?}");
        assert_eq!((a[1].0, a[1].1), (a[0].0, 32.0), "frame {frame}");
        assert_eq!(e[1], a[1], "frame {frame}: in an inline box");
        assert_eq!((b[0].0, b[1]), (a[0].0, (0x0000ffff, 16.0)), "frame {frame}");
        // Of the size of the moment, in the colour of the line.
        assert!(c[0].1 != 16.0, "frame {frame}");
        assert_eq!(c[1], (0x0000ffff, c[0].1), "frame {frame}");
        assert_eq!((d[0].1, d[1]), (c[0].1, (0x00ff00ff, 32.0)), "frame {frame}");
        last = a[0].0;
    }
    assert!(last > 0x40000000, "{last:x}");
}

/// Two lines, the first twice as large: both are lines of the one text, the second from the character after the first's,
/// and what is copied is the text once.
#[test]
fn the_first_line_s_letters_are_the_text_s_own() {
    let dir = std::env::temp_dir().join(format!("lf-first-line-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>body{margin:0;font:16px/20px Arial}p{margin:0}#p::first-line{font-size:32px;line-height:40px}</style>\
         <p id=p>one two<br>three</p><p id=q>four</p>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut LetterHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    opened.view.select_all();
    let view = &opened.view;
    let leaf = |text: &str| {
        view.page.nodes.iter().position(|n| n.text.as_deref() == Some(text) && !n.style.first_line()).unwrap_or_else(|| panic!("no {text}"))
    };
    let p = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("p")).unwrap();
    assert_eq!(view.doc.box_of(p).unwrap().height, 60.0);
    let first = view.selection.lines_of(leaf("one two"));
    assert_eq!(first.len(), 1, "the first line's words, once");
    assert_eq!((first[0].start, first[0].characters.iter().collect::<String>()), (0, "one two".to_string()));
    let second = view.selection.lines_of(leaf("three"));
    assert!(second[0].top >= 40.0, "{}", second[0].top);
    // As wide as letters of 32 px are: twice those of the same word at 16.
    assert!(first[0].end - first[0].starts[0] > 90.0, "{} to {}", first[0].starts[0], first[0].end);
    let copied = view.selection.text(&view.page);
    assert_eq!(copied.matches("one two").count(), 1, "{copied:?}");
    assert!(copied.contains("three") && copied.contains("four"), "{copied:?}");
}

/// A page opens and is drawn whatever the lines of an initial letter: no larger than the core's coordinates, its place too.
#[test]
fn an_initial_letter_of_vast_lines_is_drawn() {
    let dir = std::env::temp_dir().join(format!("lf-vast-initial-letter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (line, letter) in [("2000000px", "1000"), ("2000000px", "1000 255"), ("1e30px", "1000"), ("2000000px", "2 1000"), ("20px", "1000 1; margin-top: 33000000px")] {
        let style = format!("body{{margin:0;font:16px Arial}}#p{{line-height:{line}}}#p::first-letter{{initial-letter:{letter}}}");
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><p id=p>Hello</p><p>the rest of the page</p>")).unwrap();
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap_or_else(|why| panic!("{line}, {letter}: {why}"));
        let drawn = opened.view.frame(&mut LetterHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 800.0, 600.0), 1.0);
        assert!(drawn.is_ok(), "{line}, {letter}: {}", drawn.err().unwrap().0);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
