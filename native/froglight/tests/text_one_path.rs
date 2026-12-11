//! A Froglet page's text is drawn by one path, whichever world runs its logic: the same page as its web build (the
//! logic compiled to JavaScript, run in the JS bridge's world) and as its native page (`<script
//! type="application/froglet">`, the logic's native library run in a FrogletWorld, `--grant froglet-native`) give the
//! same pixels. Both worlds only send the host their DOM's changes (`__lily_mutations` records); the host's document,
//! the compiler (faces, shaping, advances) and the engine's rasterizer and glyph atlas are the same.
//!
//! (natif-repro 1-texte-tardif, 10/12/2026: the native page measured 93.7 % identical to Edge and a JS page 96.4 %;
//! those were two different pages, 16 px and 14 px. The same page through both worlds was 93.65 % for each, and its
//! captures byte for byte equal. The gap to Edge at 16 px is Inter's `opsz` axis, left at its default 14 by
//! `var_instance` where Edge sets it to the font size: the same in both worlds.)
//!
//! Needs a built Froglet case: FROGLIGHT_TEXT_CASE, a folder with `<page>.html` (the web build: froglet-page.js and the
//! logic's .js) and `<page>.native.html` (`.lily/froglet/<logic>.dll`), FROGLIGHT_TEXT_PAGE the page's name
//! (`index` by default), as natif-repro's `natif/dist`; and the bridge in FROG_JSBRIDGE, the engine in FROG_ENGINE.
//! Without them it says so and passes.
#![cfg(windows)]
use std::process::Command;

/// A BMP FrogLight captured: (width, height, rows top-down of (r, g, b)).
fn read_bmp(file: &std::path::Path) -> (usize, usize, Vec<Vec<(u8, u8, u8)>>) {
    let b = std::fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (offset, width, height) = (u32_at(10) as usize, u32_at(18) as i32 as usize, u32_at(22) as i32);
    let bytes = (u16::from_le_bytes([b[28], b[29]]) / 8) as usize;
    let stride = (width * bytes).div_ceil(4) * 4;
    let rows = height.unsigned_abs() as usize;
    let picture = (0..rows)
        .map(|y| {
            let stored = if height > 0 { rows - 1 - y } else { y };
            (0..width)
                .map(|x| {
                    let p = offset + stored * stride + x * bytes;
                    (b[p + 2], b[p + 1], b[p])
                })
                .collect()
        })
        .collect();
    (width, rows, picture)
}

#[test]
fn the_same_froglet_page_draws_the_same_text_from_the_js_world_and_the_native_one() {
    let (Some(bridge), Some(engine), Some(case)) =
        (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE"), std::env::var_os("FROGLIGHT_TEXT_CASE"))
    else {
        eprintln!("FROG_JSBRIDGE, FROG_ENGINE and FROGLIGHT_TEXT_CASE not all set: froglight not run");
        return;
    };
    let case = std::path::PathBuf::from(case);
    let page = std::env::var("FROGLIGHT_TEXT_PAGE").unwrap_or_else(|_| "index".into());
    let out_dir = std::env::temp_dir().join(format!("froglight-text-one-path-{}", std::process::id()));
    std::fs::create_dir_all(&out_dir).unwrap();
    // (The script's late change, 300 ms after the first frame, is in both: 120 frames, as natif-repro waits.)
    let shoot = |file: &str, native: bool| {
        let shot = out_dir.join(format!("{}.bmp", if native { "native" } else { "js" }));
        let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
        command
            .arg("--site")
            .arg(&case)
            .args(["--page", file, "--size", "480x260", "--frames", "120", "--color-scheme", "light", "--capture"])
            .arg(&shot)
            .env("FROG_JSBRIDGE", &bridge)
            .env("FROG_ENGINE", &engine);
        if native {
            command.args(["--grant", "froglet-native"]);
        }
        let out = command.output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{file}: {:?}: {text}", out.status);
        assert!(shot.exists(), "{file}: no capture: {text}");
        (read_bmp(&shot), text)
    };
    let ((js, js_log), (native, native_log)) = (shoot(&format!("{page}.html"), false), shoot(&format!("{page}.native.html"), true));
    let _ = std::fs::remove_dir_all(&out_dir);
    // Each world ran the logic: the JS bridge's for the web build, the native library for the other.
    assert!(js_log.contains("scripts: the JS bridge from"), "the web build ran no JS world: {js_log}");
    assert!(!native_log.contains("scripts: the JS bridge from"), "the native page made a JS world: {native_log}");
    assert_eq!((js.0, js.1), (native.0, native.1), "the captures' sizes");
    let dark = |(r, g, b): (u8, u8, u8)| (r as u32 + g as u32 + b as u32) < 3 * 128;
    let ink = js.2.iter().flatten().filter(|&&p| dark(p)).count();
    assert!(ink >= 500, "the page's text is not drawn ({ink} dark pixels)");
    let differ: Vec<(usize, usize)> = (0..js.1)
        .flat_map(|y| (0..js.0).map(move |x| (x, y)))
        .filter(|&(x, y)| js.2[y][x] != native.2[y][x])
        .collect();
    assert!(
        differ.is_empty(),
        "{} pixels differ between the JS world's and the native world's text (of {ink} inked), the first at {:?}",
        differ.len(),
        &differ[..differ.len().min(8)]
    );
}
