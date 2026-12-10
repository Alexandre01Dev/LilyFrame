//! Kassina's glass: `backdrop-filter: blur(8px) saturate(2)` drawn by FrogLight's window (the engine's backdrop pass;
//! the CPU renderer draws no backdrop yet, cpu.rs). Two fields of colour under a clear panel: under it, far from their
//! edge, the colour saturated as Filter Effects 1's matrix has it; at their edge, both mixed by the blur; outside the
//! panel, nothing changed. Needs the engine in FROG_ENGINE; without it it says so and passes.
use std::process::Command;

const PAGE: &str = "<!DOCTYPE html><html><body style=\"margin:0;background:white\">\
    <div style=\"position:absolute;left:0;top:0;width:100px;height:120px;background:rgb(150,100,100)\"></div>\
    <div style=\"position:absolute;left:100px;top:0;width:100px;height:120px;background:rgb(0,0,255)\"></div>\
    <div style=\"position:absolute;left:30px;top:30px;width:140px;height:60px;backdrop-filter:blur(8px) saturate(2)\"></div>\
    </body></html>";

/// A BMP FrogLight captured: its pixel (r, g, b) at (x, y) from the top left (24 or 32 bits, bottom-up or top-down).
fn pixel(b: &[u8], x: usize, y: usize) -> (i32, i32, i32) {
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (offset, width, height) = (u32_at(10) as usize, u32_at(18) as i32, u32_at(22) as i32);
    let bytes = (u16::from_le_bytes([b[28], b[29]]) / 8) as usize;
    let stride = (width as usize * bytes).div_ceil(4) * 4;
    let row = if height > 0 { height as usize - 1 - y } else { y };
    let p = offset + row * stride + x * bytes;
    (b[p + 2] as i32, b[p + 1] as i32, b[p] as i32)
}

fn near(a: (i32, i32, i32), b: (i32, i32, i32), by: i32) -> bool {
    (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by && (a.2 - b.2).abs() <= by
}

#[test]
fn a_backdrop_is_blurred_and_saturated_under_its_panel() {
    let Some(engine) = std::env::var_os("FROG_ENGINE") else {
        eprintln!("FROG_ENGINE not set: froglight not run");
        return;
    };
    let dir = std::env::temp_dir().join(format!("froglight-backdrop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let shot = dir.join("shot.bmp");
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", "200x120", "--exit-after", "20", "--wait", "300", "--capture"])
        .arg(&shot)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let b = std::fs::read(&shot).unwrap_or_else(|e| panic!("no capture ({e}): {text}"));
    let _ = std::fs::remove_dir_all(&dir);
    // (A window scaled by the system: the page's pixels times its scale.)
    let scale = u32::from_le_bytes([b[18], b[19], b[20], b[21]]) as f64 / 200.0;
    let at = |x: f64, y: f64| pixel(&b, (x * scale) as usize, (y * scale) as usize);
    // Outside the panel: the fields as they are, their edge sharp.
    assert_eq!(at(10.0, 10.0), (150, 100, 100), "{text}");
    assert_eq!((at(98.0, 10.0), at(102.0, 10.0)), ((150, 100, 100), (0, 0, 255)));
    // Under it, far from the edge: saturated ((150, 100, 100) at 2 is (189, 89, 89)).
    assert!(near(at(50.0, 60.0), (189, 89, 89), 4), "saturated: {:?}", at(50.0, 60.0));
    // At the edge, blurred: the two fields mixed on both sides of it.
    let (left, right) = (at(97.0, 60.0), at(103.0, 60.0));
    assert!(left.2 > 40, "the blue reaches left of the edge: {left:?}");
    // (Its blue saturated past 255 stays 255.)
    assert!(right.0 > 40, "the red reaches right of it: {right:?}");
}
