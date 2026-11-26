//! The selectors' matching budget in the host (the audit of 2026-11-25, N-1 and N-4): a page compiled in the process
//! keeps one window over its compilations and its restyles, and a restyle that goes past the budget refuses the page:
//! nothing of it is drawn after, and the frame says why, as for a core refusal.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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

fn site(name: &str, pages: &[(&str, String)]) -> Option<(std::path::PathBuf, String)> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-match-budget-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (page, html) in pages {
        std::fs::write(dir.join(page), html).unwrap();
    }
    let folder = dir.to_string_lossy().into_owned();
    Some((dir, folder))
}

#[test]
fn a_restyle_past_the_matching_budget_refuses_the_page() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(refused_by_a_resize).unwrap().join().unwrap();
}

fn refused_by_a_resize() {
    // Under 600 px, `x ~ i` walks back from each of 9,000 siblings to the first: 40 million steps, twice a pass's budget.
    let hostile = format!(
        "<!doctype html><style>i {{ display: block }} @media (max-width: 600px) {{ x ~ i {{ color: red }} }}</style><body>{}",
        "<i>a</i>".repeat(9000)
    );
    let plain = "<!doctype html><style>@media (max-width: 600px) { i { color: red } }</style><body><i>a</i>".to_string();
    let Some((dir, folder)) = site("resize", &[("hostile.html", hostile), ("plain.html", plain)]) else { return };
    let frame = |opened: &mut lilyframe_host::Opened, width: f32| {
        let mut list = DrawList::new();
        let drawn = opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width, 600.0), 1.0).map_err(|e| e.0);
        (drawn, list.items.len())
    };
    let mut opened = lilyframe_host::open_site(&folder, "hostile.html", 800.0, 600.0, None).expect("it compiles at 800 px");
    let (drawn, items) = frame(&mut opened, 800.0);
    assert_eq!(drawn, Ok(()));
    assert!(items > 0);
    // Narrower: the restyle goes past the budget. Nothing drawn, and why; the same at the next frame, at any width.
    for width in [500.0, 500.0, 800.0] {
        let (drawn, items) = frame(&mut opened, width);
        let why = drawn.expect_err("refused");
        assert!(why.starts_with("The page is refused: the selectors' matching past its budget ("), "{why}");
        assert_eq!(items, 0, "at {width}");
    }
    // A page whose rule is ordinary restyles and draws.
    let mut opened = lilyframe_host::open_site(&folder, "plain.html", 800.0, 600.0, None).expect("it compiles");
    for width in [800.0, 500.0, 800.0] {
        let (drawn, items) = frame(&mut opened, width);
        assert_eq!(drawn, Ok(()), "at {width}");
        assert!(items > 0);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Neither the host nor FrogLight writes a bundle's state sections, nor names the offline tools' way to give them a
/// larger budget (the audit's decision of 2026-11-26: `state_sections_offline`, `--state-budget`): they restyle a page
/// they compiled live, under the caps of a pass, a second and a minute.
#[test]
fn the_hosts_cannot_raise_the_state_sections_budget() {
    let native = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut read = 0;
    for folder in ["lilyframe-host/src", "froglight/src"] {
        let mut folders = vec![native.join(folder)];
        while let Some(dir) = folders.pop() {
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for name in ["state_sections", "state-budget", "lower_state_budget", "count_passes_together"] {
                        assert!(!text.contains(name), "{} names {name}", path.display());
                    }
                    read += 1;
                }
            }
        }
    }
    assert!(read > 20, "{read} source files read");
}

#[test]
fn a_page_compiled_again_goes_on_in_its_window() {
    let page = format!("<!doctype html><style>i:nth-child(odd) {{ color: red }}</style><body>{}", "<i>a</i>".repeat(50));
    let Some((dir, folder)) = site("again", &[("page.html", page)]) else { return };
    let started = std::time::Instant::now();
    let mut live = lilyframe_host::live::LiveSite::open(&folder, "page.html", 800.0, 600.0).unwrap();
    assert_eq!(live.matching(), (0, None));
    live.compile().unwrap();
    let (once, refused) = live.matching();
    assert!(once > 0 && refused.is_none(), "{once} {refused:?}");
    live.compile().unwrap();
    let (twice, _) = live.matching();
    // Both compilations in the page's second (unless the machine took a second over them: then the second began again).
    if started.elapsed() < std::time::Duration::from_millis(900) {
        assert_eq!(twice, 2 * once, "the second compilation counted in the first one's second");
    } else {
        assert!(twice == once || twice == 2 * once, "{once} {twice}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
