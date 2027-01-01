//! The stages ANGLE has Direct3D compile (src/stages.rs): made once and read after, those that come beside the library read
//! first, a damaged one made again, and the same pixels each time. Each case is a process of its own (this one started again),
//! since a process settles its folders once. Needs Windows and ANGLE in the folder GRAPHIC_ANGLE names: without them it says so
//! and passes.
#![cfg(windows)]

use graphic_angle::{Context, Display, Options, keep_stages, stages};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a fragment of this colour paints, drawn by a program made here.
fn paints(c: &Context, colour: &str) -> [u8; 4] {
    let gl = c.gl();
    let mut px = [0u8; 4];
    // SAFETY: the context is current; every object is its own; texts that end with a zero.
    unsafe {
        let program = (gl.CreateProgram)();
        let fragment = format!("#version 300 es\nprecision highp float; out vec4 o; void main() {{ float s = 0.0; for (int i = 0; i < 8; i++) s += sin(float(i) * 0.0); o = {colour} + s; }}");
        let vertex = "#version 300 es\nvoid main() { gl_Position = vec4(gl_VertexID == 1 ? 3 : -1, gl_VertexID == 2 ? 3 : -1, 0, 1); }";
        for (kind, text) in [(0x8B31, vertex), (0x8B30, fragment.as_str())] {
            let (shader, text) = ((gl.CreateShader)(kind), CString::new(text).unwrap());
            (gl.ShaderSource)(shader, 1, &text.as_ptr().cast(), std::ptr::null());
            (gl.CompileShader)(shader);
            (gl.AttachShader)(program, shader);
        }
        (gl.LinkProgram)(program);
        let mut linked = 0;
        (gl.GetProgramiv)(program, 0x8B82, &mut linked);
        assert_eq!(linked, 1);
        let (mut fb, mut rb) = (0, 0);
        (gl.GenFramebuffers)(1, &mut fb);
        (gl.GenRenderbuffers)(1, &mut rb);
        (gl.BindRenderbuffer)(0x8D41, rb);
        (gl.RenderbufferStorage)(0x8D41, 0x8058, 4, 4); // RGBA8
        (gl.BindFramebuffer)(0x8D40, fb);
        (gl.FramebufferRenderbuffer)(0x8D40, 0x8CE0, 0x8D41, rb);
        (gl.Viewport)(0, 0, 4, 4);
        (gl.UseProgram)(program);
        (gl.DrawArrays)(4, 0, 3);
        (gl.ReadPixels)(1, 1, 1, 1, 0x1908, 0x1401, px.as_mut_ptr().cast());
    }
    px
}

/// In a process of its own: two programs made and drawn. « <compiled> <read> <the two colours> ».
fn child() {
    if let Some(folder) = std::env::var_os("STAGES_KEPT") {
        keep_stages(folder.into());
    }
    let angle = std::env::var_os("GRAPHIC_ANGLE").map(PathBuf::from);
    let d = Display::shared(angle.as_deref()).expect("a display");
    let c = Context::new(d, Options::default()).expect("a context");
    assert!(c.make_current());
    let (green, blue) = (paints(&c, "vec4(0, 1, 0, 1)"), paints(&c, "vec4(0, 0, 1, 1)"));
    let (compiled, read) = stages();
    println!("\nSTAGES {compiled} {read} {green:?} {blue:?}");
}

/// (compiled, read), once the pixels are seen to be right.
fn run(angle: &Path, set: Option<&Path>, given: Option<&Path>) -> (u32, u32) {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--nocapture", "--exact", "a_stage_is_compiled_once"]).env("STAGES_CHILD", "1").env("GRAPHIC_ANGLE", angle).env_remove("FROG_SHADER_CACHE").env_remove("STAGES_KEPT");
    if let Some(set) = set {
        c.env("FROG_SHADER_CACHE", set);
    }
    if let Some(given) = given {
        c.env("STAGES_KEPT", given);
    }
    let out = c.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = said.lines().find(|l| l.starts_with("STAGES ")).unwrap_or_else(|| panic!("{said}{}", String::from_utf8_lossy(&out.stderr)));
    assert!(line.ends_with("[0, 255, 0, 255] [0, 0, 255, 255]"), "{line}");
    let mut n = line.split(' ').skip(1).map(|n| n.parse().unwrap_or(0));
    (n.next().unwrap(), n.next().unwrap())
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|f| f.path()).collect()).unwrap_or_default();
    all.sort();
    all
}

#[test]
fn a_stage_is_compiled_once() {
    if std::env::var_os("STAGES_CHILD").is_some() {
        return child();
    }
    let Some(angle) = std::env::var_os("GRAPHIC_ANGLE").map(PathBuf::from).filter(|p| p.join("libGLESv2.dll").is_file()) else {
        println!("no ANGLE: set GRAPHIC_ANGLE to its folder");
        return;
    };
    let top = std::env::temp_dir().join(format!("graphic-angle-stages-{}", std::process::id()));
    let (kept, other, with) = (top.join("kept"), top.join("other"), top.join("angle"));
    std::fs::create_dir_all(&with).unwrap();
    for name in ["libEGL.dll", "libGLESv2.dll"] {
        std::fs::copy(angle.join(name), with.join(name)).unwrap();
    }

    // Made once: each stage a file, and none made at the next start.
    // (Both programs have the same vertex stage: the second reads it.)
    let (compiled, read) = run(&with, Some(&kept), None);
    assert!(compiled >= 3 && read >= 1, "{compiled} compiled, {read} read");
    let all = compiled + read;
    let made = files(&kept);
    assert!(made.len() as u32 == compiled && made.iter().all(|f| f.extension().is_some_and(|e| e == "dxbc")), "{made:?}");
    assert_eq!(run(&with, Some(&kept), None), (0, all));

    // One cut short, one that is another thing, one with a single bit changed, anywhere: made again, and put right.
    for stage in &made {
        let whole = std::fs::read(stage).unwrap();
        let changed = |at: usize| {
            let mut bytes = whole.clone();
            bytes[at] ^= 1;
            bytes
        };
        let middle = whole.len() / 2;
        for damaged in [whole[..whole.len() - 1].to_vec(), b"not a stage".to_vec(), Vec::new(), changed(5), changed(middle), changed(whole.len() - 1)] {
            std::fs::write(stage, damaged).unwrap();
            assert_eq!(run(&with, Some(&kept), None), (1, all - 1));
            assert_eq!(std::fs::read(stage).unwrap(), whole);
        }
    }
    assert_eq!(run(&with, Some(&kept), None), (0, all));

    // Several at once in a folder that is empty: each draws right, and what they leave is whole.
    let crowd = top.join("crowd");
    std::thread::scope(|s| (0..6).for_each(|_| drop(s.spawn(|| run(&with, Some(&crowd), None)))));
    assert!(files(&crowd).len() == made.len() && files(&crowd).iter().all(|f| f.extension().is_some_and(|e| e == "dxbc")));
    assert_eq!(run(&with, Some(&crowd), None), (0, all));

    // Kept where the program says, and nowhere when it says nothing.
    assert_eq!(run(&with, None, Some(&other)), (compiled, read));
    assert_eq!(files(&other).len() as u32, compiled);
    assert_eq!(run(&with, None, Some(&other)), (0, all));
    assert_eq!(run(&with, None, None), (all, 0));
    assert_eq!(files(&with).len(), 2);

    // Those that come beside the library: read, and not written again elsewhere. 0: neither read nor kept.
    std::fs::rename(&other, with.join("ShaderCache")).unwrap();
    assert_eq!(run(&with, None, None), (0, all));
    assert_eq!(run(&with, None, Some(&other)), (0, all));
    assert!(files(&other).is_empty());
    assert_eq!(run(&with, Some(Path::new("0")), None), (0, 0));
    std::fs::remove_dir_all(&top).unwrap();
}
