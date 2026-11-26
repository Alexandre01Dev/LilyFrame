//! E1 (the video audit) at the compiler: a <video>'s src and its <source>s are files of the site only (site::resolve);
//! a data: URL (any case, in src or a <source>), a web address, a file: URL and a path out of the site give no
//! address; its poster stays an image (a data: one kept).

use lilyframe_compiler::site::{compile_site, desktop_options};

#[test]
fn a_video_plays_a_file_of_its_site_only() {
    let dir = std::env::temp_dir().join(format!("lilyframe-compiler-video-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><body>\
         <video id=a src='data:/../../../../Windows/x.mp4'></video>\
         <video id=b src='DATA:x/../clip.mp4'></video>\
         <video id=c><source src='data:/../clip.mp4'></video>\
         <video id=d src='https://example.com/clip.mp4'></video>\
         <video id=e src='//example.com/clip.mp4'></video>\
         <video id=f src='file:///C:/Windows/clip.mp4'></video>\
         <video id=g src='../outside/clip.mp4'></video>\
         <video id=h src=clip.mp4 poster='data:image/png;base64,AAAA'></video>\
         <video id=i><source src=clip.mp4></video>\
         </body></html>",
    )
    .unwrap();
    let page = compile_site(&dir.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).expect("compiled");
    let address = |name: &str| {
        let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no #{name}"));
        node.media.as_ref().expect("a video's media").address.clone()
    };
    for refused in ["a", "b", "c", "d", "e", "f", "g"] {
        assert_eq!(address(refused), None, "#{refused}");
    }
    for played in ["h", "i"] {
        let a = address(played).unwrap_or_else(|| panic!("#{played} plays nothing"));
        assert!(a.ends_with("clip.mp4") && !a.contains(".."), "#{played}: {a}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
