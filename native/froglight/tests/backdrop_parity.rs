//! backdrop-filter against Edge (parite-web): a backdrop moved by `transform: translate` blurs what lies under the box it
//! is drawn at, not under its layout box; an elliptical backdrop (`border-radius: 50%`) leaves what lies outside its
//! ellipse sharp. Edge's pixels on this page are the reference. The CPU renderer on Windows (it draws backdrops since
//! parite-web); the engine's window too when FROG_ENGINE names one (an engine whose UI shader clears a mask outside a
//! shape: before it, the blur showed square under the round corners).
use std::process::Command;

const PAGE: &str = "<!DOCTYPE html><html><body style=\"margin:0\">\
    <div style=\"position:absolute;left:0;top:0;width:320px;height:160px;background:repeating-linear-gradient(90deg,rgb(255,0,0) 0 10px,rgb(0,0,255) 10px 20px)\"></div>\
    <div style=\"position:absolute;left:20px;top:20px;width:120px;height:80px;border-radius:50%;backdrop-filter:blur(6px)\"></div>\
    <div style=\"position:absolute;left:180px;top:20px;width:100px;height:60px;transform:translate(20px,40px);backdrop-filter:blur(6px)\"></div>\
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

/// The page captured by FrogLight with this renderer (`None`: the engine's), its pixels read in page units.
fn capture(renderer: Option<&str>, engine: Option<std::ffi::OsString>) -> impl Fn(f64, f64) -> (i32, i32, i32) {
    let tag = renderer.unwrap_or("gpu");
    let dir = std::env::temp_dir().join(format!("froglight-backdrop-parity-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let shot = dir.join("shot.bmp");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_froglight"));
    cmd.arg("--site").arg(&dir).args(["--size", "320x160", "--exit-after", "20", "--wait", "500", "--capture"]).arg(&shot);
    if let Some(r) = renderer {
        cmd.env("FROGLIGHT_RENDERER", r);
    }
    if let Some(e) = engine {
        cmd.env("FROG_ENGINE", e);
    }
    let out = cmd.output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let b = std::fs::read(&shot).unwrap_or_else(|e| panic!("no capture ({e}): {text}"));
    let _ = std::fs::remove_dir_all(&dir);
    let scale = u32::from_le_bytes([b[18], b[19], b[20], b[21]]) as f64 / 320.0;
    move |x: f64, y: f64| pixel(&b, (x * scale) as usize, (y * scale) as usize)
}

/// What both renderers must show: the translated backdrop blurs where it is drawn and leaves its layout box sharp.
fn translated(at: &dyn Fn(f64, f64) -> (i32, i32, i32), who: &str) {
    assert_eq!(at(205.0, 25.0), (255, 0, 0), "{who}: its layout box, left where it was, stays sharp");
    assert_eq!(at(190.0, 30.0), (0, 0, 255), "{who}: its layout box stays sharp");
    assert!(near(at(250.0, 90.0), (123, 0, 132), 12), "{who}: blurred where it is drawn: {:?}", at(250.0, 90.0));
    assert!(near(at(295.0, 115.0), (47, 0, 208), 24), "{who}: blurred to its drawn edge: {:?}", at(295.0, 115.0));
    assert!(near(at(80.0, 60.0), (132, 0, 123), 12), "{who}: the ellipse's middle blurred: {:?}", at(80.0, 60.0));
}

#[test]
#[cfg_attr(not(windows), ignore = "the CPU renderer is Windows' own (cpu.rs)")]
fn the_cpu_renderer_draws_backdrops_as_edge_does() {
    let at = capture(Some("cpu"), None);
    translated(&at, "cpu");
    assert_eq!(at(24.0, 24.0), (255, 0, 0), "outside the ellipse, sharp");
    assert_eq!(at(34.0, 32.0), (0, 0, 255), "outside the ellipse, sharp");
}

#[test]
fn the_engine_draws_a_translated_backdrop_where_it_is() {
    let Some(engine) = std::env::var_os("FROG_ENGINE") else {
        eprintln!("FROG_ENGINE not set: froglight's window not run");
        return;
    };
    let at = capture(None, Some(engine));
    translated(&at, "gpu");
    assert_eq!(at(24.0, 24.0), (255, 0, 0), "outside the ellipse, sharp");
    assert_eq!(at(34.0, 32.0), (0, 0, 255), "outside the ellipse, sharp");
}
