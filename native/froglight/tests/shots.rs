//! `--shot <file>`: a step that captures the window's picture as the next frame draws it and lets the run go on, so a
//! scenario's stages are captured in one run (`--capture` its end). A page red until a key turns it blue: the shot
//! before the key is red, the capture after it blue. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE;
//! without them it says so and passes.
use std::process::Command;

const PAGE: &str = "<!DOCTYPE html><html><body style=\"margin:0;background:#ff0000\"><script>
addEventListener('keydown', function () { document.body.style.background = '#0000ff'; console.log('PROBE blue'); });
</script></body></html>";

/// The colour (r, g, b) at the middle of a BMP FrogLight captured (24 or 32 bits a pixel, bottom-up or top-down).
fn middle(file: &std::path::Path) -> (u8, u8, u8) {
    let b = std::fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (offset, width, height) = (u32_at(10) as usize, u32_at(18) as i32, u32_at(22) as i32);
    let bytes = (u16::from_le_bytes([b[28], b[29]]) / 8) as usize;
    let stride = (width as usize * bytes).div_ceil(4) * 4;
    let (x, y) = (width as usize / 2, height.unsigned_abs() as usize / 2);
    let p = offset + y * stride + x * bytes;
    (b[p + 2], b[p + 1], b[p])
}

#[test]
fn a_shot_captures_a_stage_and_the_run_goes_on() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let dir = std::env::temp_dir().join(format!("froglight-shots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let (before, after) = (dir.join("before.bmp"), dir.join("after.bmp"));
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", "200x120", "--exit-after", "20", "--wait", "300", "--shot"])
        .arg(&before)
        .args(["--key", "space", "--wait", "300", "--capture"])
        .arg(&after)
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let colours = (before.exists().then(|| middle(&before)), after.exists().then(|| middle(&after)));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    assert!(text.contains(&format!("shot: {}", before.display())), "the shot is not said: {text}");
    assert!(text.contains("PROBE blue"), "the key after the shot did not reach the page: {text}");
    let (Some(red), Some(blue)) = colours else { panic!("a picture is missing: {colours:?}\n{text}") };
    assert!(red.0 > 200 && red.2 < 60, "the shot, before the key: {red:?}");
    assert!(blue.2 > 200 && blue.0 < 60, "the capture, after it: {blue:?}");
}
