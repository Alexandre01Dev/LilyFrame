//! The CPU renderer draws the characters its page's face lacks with the face the engine falls back to, as Direct3D does:
//! ▾ ▸ (Scalpel's disclosure triangles) and ⏎ (its "open" key) are not in Segoe UI. The CPU renderer does not load the
//! engine itself, so the compiler's fallback opens the Engine.dll FROG_ENGINE names on its own; with a PATH that does not
//! hold the engine's libwinpthread-1.dll (no Git, no MinGW), it once failed to, and each of these came out as the box a
//! face draws for a character it has no glyph for. Run with a PATH of System32 alone: each glyph must differ from the box
//! of a character no face has (U+0378, unassigned). Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE, with
//! libwinpthread-1.dll beside it; without them it says so and passes.
#![cfg(windows)]
use std::process::Command;

/// Four cells of 80 by 80: ▾, ▸, ⏎, then U+0378 (the box).
const PAGE: &str = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>
html, body { margin: 0; background: #fff; }
div { position: absolute; top: 0; width: 80px; height: 80px; font: 32px 'Segoe UI'; line-height: 80px; text-align: center; color: #000; }
</style></head><body>
<div style=\"left: 0\">\u{25BE}</div><div style=\"left: 80px\">\u{25B8}</div><div style=\"left: 160px\">\u{23CE}</div><div style=\"left: 240px\">\u{0378}</div>
</body></html>";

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
fn the_cpu_renderer_draws_the_triangles_and_the_open_key_with_a_path_of_system32_alone() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let beside = std::path::Path::new(&engine).with_file_name("libwinpthread-1.dll");
    if !beside.exists() {
        eprintln!("{} missing: the engine cannot load with a PATH of System32 alone, froglight not run", beside.display());
        return;
    }
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let dir = std::env::temp_dir().join(format!("froglight-cpu-glyphs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let shot = dir.join("glyphs.bmp");
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", "320x80", "--exit-after", "20", "--wait", "500", "--capture"])
        .arg(&shot)
        .env("FROGLIGHT_RENDERER", "cpu")
        .env("PATH", format!(r"{windows}\System32;{windows}"))
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let picture = shot.exists().then(|| read_bmp(&shot));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    assert!(!text.contains("font fallback:"), "the engine did not load for the fallback: {text}");
    let Some((width, height, rows)) = picture else { panic!("no capture: {text}") };
    // The cells by a quarter of the width (the capture is in physical pixels, at the screen's scale).
    let cell = width / 4;
    let dark = |(r, g, b): (u8, u8, u8)| (r as u32 + g as u32 + b as u32) < 3 * 128;
    let ink = |n: usize| rows.iter().map(|row| row[n * cell..(n + 1) * cell].iter().filter(|&&p| dark(p)).count()).sum::<usize>();
    let differs = |n: usize| {
        rows.iter()
            .map(|row| (0..cell).filter(|&x| dark(row[n * cell + x]) != dark(row[3 * cell + x])).count())
            .sum::<usize>()
    };
    let the_box = ink(3);
    assert!(the_box >= 20, "the box of U+0378 is not drawn ({the_box} dark pixels in {cell} x {height}): {text}");
    for (n, name) in ["U+25BE \u{25BE}", "U+25B8 \u{25B8}", "U+23CE \u{23CE}"].iter().enumerate() {
        let (ink, differs) = (ink(n), differs(n));
        assert!(ink >= 20, "{name} is not drawn ({ink} dark pixels)");
        assert!(differs >= ink.min(the_box) / 3, "{name} is drawn as the box ({differs} pixels differ from it, {ink} dark)");
    }
}
