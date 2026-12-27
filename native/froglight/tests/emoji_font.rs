//! FrogLight's process-local font choice, from a launch argument to the faces of the page.
//! No window or downloaded font needed.
use lilyframe_host::{clusters, font_fallback, live::LiveSite};
use std::path::{Path, PathBuf};
use std::process::Command;

fn installed() -> Option<&'static str> {
    ["/System/Library/Fonts/Apple Color Emoji.ttc", "C:/Windows/Fonts/seguiemj.ttf"]
        .into_iter().find(|f| Path::new(f).is_file())
}

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frog-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = "<!doctype html><meta charset=utf-8><body>A😀B<span>❤️</span><p>☀\u{FE0E}</p></body>";
    std::fs::write(dir.join("index.html"), text).unwrap();
    dir
}

#[test]
fn explicit_face_is_selected_before_layout_only_for_covered_emoji() {
    clusters::set_emoji_font("system").unwrap();
    assert!(font_fallback::emoji_file().is_none());
    assert!(font_fallback::emoji_runs("😀").is_none());
    assert!(clusters::set_emoji_font("missing-emoji.ttf").is_err());
    let Some(font) = installed() else { return };
    let dir = fixture("emoji-site");
    let site = dir.to_str().unwrap();
    let mut prebuilt = LiveSite::open(site, "index.html", 400.0, 300.0).unwrap().compile().unwrap();
    prebuilt.live = None;
    clusters::set_emoji_font(font).unwrap();
    let file = font_fallback::emoji_file().unwrap();
    assert!(Path::new(file).is_file());
    assert!(font_fallback::emoji_runs("A☀\u{FE0E}❤1").is_none());
    assert_eq!(font_fallback::emoji_runs("A😀❤️B").unwrap(), vec![1..1 + "😀❤️".len()]);
    assert_eq!(font_fallback::emoji_runs("👩🏽‍💻").unwrap(), vec![0.."👩🏽‍💻".len()]);
    let opened = lilyframe_host::open_site(site, "index.html", 400.0, 300.0, None).unwrap();
    let chosen = |view: &lilyframe_host::view::View| {
        view.page.nodes.iter().filter(|n| n.text_style.face == font_fallback::EMOJI_FACE)
            .filter_map(|n| n.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(chosen(&opened.view), ["😀", "❤️"]);
    assert_eq!(opened.view.doc.fonts.file_of(font_fallback::EMOJI_FACE), file);
    let bundled = lilyframe_host::open_bundle(prebuilt, None).unwrap();
    assert!(chosen(&bundled.view).contains(&"❤️".to_owned()));
    assert_eq!(bundled.view.doc.fonts.file_of(font_fallback::EMOJI_FACE), file);
    // The standard engine still receives the actual sequence; the Android protocol is opt-in.
    assert_eq!(clusters::shaped(file, "❤️"), "❤️");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn incomplete_custom_face_keeps_the_entire_unsupported_sequence_on_system_fallback() {
    // Each launch has one font choice. Use a separate process for this deliberately limited local font.
    const CHILD: &str = "FROGLIGHT_EMOJI_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "incomplete_custom_face_keeps_the_entire_unsupported_sequence_on_system_fallback"])
            .env(CHILD, "1").status().unwrap();
        assert!(status.success());
        return;
    }
    let Some(font) = ["/System/Library/Fonts/Supplemental/Arial.ttf", "C:/Windows/Fonts/arial.ttf"]
        .into_iter().find(|f| Path::new(f).is_file()) else { return };
    clusters::set_emoji_font(font).unwrap();
    assert_eq!(font_fallback::emoji_runs("©️").unwrap(), vec![0.."©️".len()]);
    assert!(font_fallback::emoji_runs("©️\u{200D}😀").is_none());
    assert!(font_fallback::emoji_runs("👩🏽‍💻").is_none());
    assert!(font_fallback::emoji_runs("©︎").is_none());
}

#[test]
fn launch_argument_accepts_system_and_local_face_and_rejects_bad_input() {
    let dir = fixture("emoji-launch");
    let run = |arg: &str| Command::new(env!("CARGO_BIN_EXE_froglight"))
        .current_dir(&dir)
        .args(["--site", ".", "--page", "index.html", "--build", "test.lfb", "--emoji-font", arg])
        .output().unwrap();
    let bad = run("index.html");
    assert_eq!(bad.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("--emoji-font"));
    if let Some(font) = installed() {
        for arg in ["system", font] {
            let output = run(arg);
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            assert!(dir.join("test.lfb").is_file());
            std::fs::remove_file(dir.join("test.lfb")).unwrap();
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
