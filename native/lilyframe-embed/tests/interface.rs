//! The C interface by a C program (tests/interface.c), compiled against the header with every warning an error, linked to
//! the library as an application links it, and run with its own time limit.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// Where cargo put the library: beside this test's own folder.
fn built() -> PathBuf {
    let test = std::env::current_exe().expect("this test's file");
    test.parent().and_then(Path::parent).expect("the target folder").to_owned()
}

#[test]
fn a_c_program_uses_it_and_misuses_it() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let built = built();
    let scratch = std::env::temp_dir().join(format!("lilyframe-embed-interface-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("a folder to write in");
    let program = scratch.join("interface");
    let compiled = Command::new("cc")
        .args(["-std=c11", "-D_GNU_SOURCE", "-D_DARWIN_C_SOURCE", "-Wall", "-Wextra", "-Werror", "-g", "-I"])
        .arg(here.join("include"))
        .arg(here.join("tests/interface.c"))
        .arg("-L")
        .arg(&built)
        .args(["-llilyframe_embed", "-lpthread", "-lm"])
        .arg(format!("-Wl,-rpath,{}", built.display()))
        .arg("-o")
        .arg(&program)
        .status()
        .expect("a C compiler");
    assert!(compiled.success(), "the C program does not compile");
    let run = Command::new(&program).arg(here.join("../../bindings/page")).arg(&scratch).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&scratch);
    let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    println!("{said}");
    assert!(run.status.success(), "{:?}\n{said}", run.status);
}
