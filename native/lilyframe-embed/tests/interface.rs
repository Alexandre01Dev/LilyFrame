//! The C interface by C programs, compiled against the header with every warning an error, linked to the library as an
//! application links it, and run: tests/interface.c, tests/web.c, and the listing of docs/embedding.md ("In your own
//! engine").
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder of a test's own, taken away at its end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let folder = std::env::temp_dir().join(format!("lilyframe-embed-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder to write in");
        Scratch(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn here() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// `source` compiled in `scratch`. The library is where `cargo test` makes it: beside this test (the one a folder higher is
/// `cargo build`'s, of another day maybe).
fn compiled(source: &Path, scratch: &Scratch, more: &[&str]) -> PathBuf {
    let test = std::env::current_exe().expect("this test's file");
    let built = test.parent().expect("the folder of what cargo built");
    let program = scratch.0.join("program");
    let status = Command::new("cc")
        .args(["-std=c11", "-D_GNU_SOURCE", "-D_DARWIN_C_SOURCE", "-Wall", "-Wextra", "-Werror", "-g", "-I"])
        .arg(here().join("include"))
        .arg(source)
        .arg("-L")
        .arg(built)
        .args(["-llilyframe_embed", "-lpthread", "-lm"])
        .args(more)
        .arg(format!("-Wl,-rpath,{}", built.display()))
        .arg("-o")
        .arg(&program)
        .status()
        .expect("a C compiler");
    assert!(status.success(), "{} does not compile", source.display());
    program
}

/// The scripts' library, which `cargo` does not build here: $LILYFRAME_JSBRIDGE, else the newest one built in this repository.
fn scripts() -> PathBuf {
    let name = if cfg!(target_os = "macos") { "liblilyframe_jsbridge.dylib" } else { "liblilyframe_jsbridge.so" };
    let folders =
        ["../lilyframe-jsbridge/target/release", "../lilyframe-jsbridge/target/debug", "target/release", "../../bindings/lib"];
    let built = folders.iter().map(|folder| here().join(folder).join(name)).filter(|file| file.is_file());
    std::env::var_os("LILYFRAME_JSBRIDGE")
        .map(PathBuf::from)
        .or_else(|| built.max_by_key(|file| file.metadata().and_then(|about| about.modified()).ok()))
        .expect("the scripts' library: build ../lilyframe-jsbridge, or name it in $LILYFRAME_JSBRIDGE")
}

/// What the program said, once it ended well.
fn said(command: &mut Command) -> String {
    let run = command.env("LILYFRAME_JSBRIDGE", scripts()).output().expect("the program runs");
    let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    println!("{said}");
    assert!(run.status.success(), "{:?}\n{said}", run.status);
    said
}

#[test]
fn a_c_program_uses_it_and_misuses_it() {
    let scratch = Scratch::new("interface");
    let program = compiled(&here().join("tests/interface.c"), &scratch, &[]);
    said(Command::new(program).arg(here().join("../../bindings/page")).arg(&scratch.0));
}

/// Pages of the web, from a server of the program's own on 127.0.0.1. What shows them is built apart (bindings/web.sh): where it
/// is not, this fails and says so.
#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn a_c_program_shows_pages_of_the_web() {
    let host = std::env::var_os("LILYFRAME_PAGE_HOST").map_or_else(|| here().join("../../bindings/lib/web"), PathBuf::from);
    if !host.join("froglight").is_file() {
        panic!("not tried: no page host in {} (bindings/web.sh makes it, or name one in $LILYFRAME_PAGE_HOST)", host.display());
    }
    let scratch = Scratch::new("web");
    let program = compiled(&here().join("tests/web.c"), &scratch, &["-lobjc", "-framework", "Metal"]);
    said(Command::new(program).arg(&scratch.0).arg(host.canonicalize().expect("the page host's folder")));
}

#[test]
fn the_listing_of_the_documentation_shows_a_page_over_its_scene() {
    let scratch = Scratch::new("listing");
    let text = std::fs::read_to_string(here().join("../../docs/embedding.md")).expect("docs/embedding.md");
    let start = text.find("```c\n/* own_engine.c").expect("the listing") + 5;
    let end = start + text[start..].find("```").expect("the listing's end");
    let source = scratch.0.join("own_engine.c");
    std::fs::write(&source, &text[start..end]).expect("the listing written");
    let program = compiled(&source, &scratch, &[]);
    let picture = scratch.0.join("picture.ppm");
    said(Command::new(program).arg(here().join("../../bindings/page")).arg(&picture));

    let bytes = std::fs::read(&picture).expect("its picture");
    let pixels = bytes.strip_prefix(b"P6 480 400 255\n").expect("a PPM of 480 by 400");
    let at = |x: usize, y: usize| <[u8; 3]>::try_from(&pixels[(y * 480 + x) * 3..][..3]).expect("a pixel");
    // The scene as its last frame drew it, under the end of a shadow; the page's box over it, more than nine parts in ten of
    // white; and the button, opaque.
    let scene = at(2, 200);
    assert!(scene.iter().zip([40u8, 100, 121]).all(|(&got, wanted)| got.abs_diff(wanted) <= 4), "{scene:?}");
    assert!(at(420, 60).iter().all(|&c| c > 230), "{:?}", at(420, 60));
    let button = at(56, 150);
    assert!(button[2] > 150 && button[0] < 60, "{button:?}");
}
