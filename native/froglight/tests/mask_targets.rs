//! A mask layer's target holds its picture only: where its mask and what it shows meet, not all of its mask. Two masks
//! on a green page, each showing one small box: a rounded clip's (`overflow: hidden` with `border-radius`, opened for a
//! turned box in its corner) and a clip-path's (a circle). Their layers' targets are about the boxes' size, not the
//! clips', and the pictures are as before: each box shown, cut by its clip's curve, and green, not the mask's white,
//! wherever the clip shows nothing. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says
//! so and passes.
use std::process::Command;

const PAGE: &str = "<!DOCTYPE html><html><body style=\"margin:0;background:#00ff00\">
<div style=\"position:absolute;left:20px;top:20px;width:200px;height:160px;border-radius:30px;overflow:hidden\">
  <div style=\"position:absolute;left:0;top:0;width:70px;height:50px;background:#ff0000;transform:rotate(1deg)\"></div>
</div>
<div style=\"position:absolute;left:240px;top:20px;width:140px;height:140px;clip-path:circle(50%)\">
  <div style=\"position:absolute;left:55px;top:55px;width:30px;height:30px;background:#0000ff\"></div>
</div>
</body></html>";

/// The window's size in CSS pixels.
const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;

/// A BMP FrogLight captured: its width, height and pixels (24 or 32 bits a pixel, bottom-up or top-down).
struct Picture {
    bytes: Vec<u8>,
    offset: usize,
    width: usize,
    height: usize,
    top_down: bool,
    depth: usize,
    stride: usize,
}

impl Picture {
    fn read(file: &std::path::Path) -> Picture {
        let b = std::fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (offset, width, height) = (u32_at(10) as usize, u32_at(18) as i32, u32_at(22) as i32);
        let depth = (u16::from_le_bytes([b[28], b[29]]) / 8) as usize;
        let stride = (width as usize * depth).div_ceil(4) * 4;
        Picture { offset, width: width as usize, height: height.unsigned_abs() as usize, top_down: height < 0, depth, stride, bytes: b }
    }

    /// The colour (r, g, b) at a point given in CSS pixels from the top left.
    fn at(&self, x: f32, y: f32) -> (u8, u8, u8) {
        let scale = self.width as f32 / WIDTH as f32;
        let (px, py) = ((x * scale) as usize, (y * scale) as usize);
        let row = if self.top_down { py } else { self.height - 1 - py };
        let p = self.offset + row * self.stride + px * self.depth;
        (self.bytes[p + 2], self.bytes[p + 1], self.bytes[p])
    }
}

/// The largest target a layer was drawn into, by area, in physical pixels, from FROG_UI_LAYER_TRACE's lines
/// ("layer 3: items …, Target at 40,40 140x100").
fn largest_target(trace: &str) -> Option<(u32, u32)> {
    trace
        .lines()
        .filter_map(|line| line.split("Target at ").nth(1))
        .filter_map(|rest| {
            let size = rest.split_whitespace().nth(1)?;
            let (w, h) = size.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })
        .max_by_key(|&(w, h)| w * h)
}

fn is(colour: (u8, u8, u8), want: (u8, u8, u8)) -> bool {
    let near = |a: u8, b: u8| a.abs_diff(b) < 40;
    near(colour.0, want.0) && near(colour.1, want.1) && near(colour.2, want.2)
}

/// Rounded clips holding boxes a matrix only moves: one `translate3d(0, 0, 0)` (VS Code's editor under its rounded
/// editor group), one `translate(10px, 5px)`. The renderer cuts their corners as it cuts a plain box's: no mask, no layer.
const MOVED: &str = "<!DOCTYPE html><html><body style=\"margin:0;background:#00ff00\">
<div style=\"position:absolute;left:20px;top:20px;width:200px;height:160px;border-radius:30px;overflow:hidden\">
  <div style=\"width:200px;height:160px;background:#ff0000;transform:translate3d(0,0,0)\"></div>
</div>
<div style=\"position:absolute;left:240px;top:20px;width:140px;height:140px;border-radius:40px;overflow:hidden\">
  <div style=\"width:140px;height:140px;background:#0000ff;transform:translate(10px,5px)\"></div>
</div>
</body></html>";

/// FrogLight run on `page` (its window WIDTH x HEIGHT, its layers traced): what it printed and its picture; None when
/// the bridge and the engine are not both given.
fn run(page: &str, name: &str) -> Option<(String, Picture)> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("froglight-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let shot = dir.join("shot.bmp");
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", &format!("{WIDTH}x{HEIGHT}"), "--exit-after", "20", "--wait", "500", "--capture"])
        .arg(&shot)
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROG_UI_LAYER_TRACE", "1")
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let picture = shot.exists().then(|| Picture::read(&shot));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    let Some(picture) = picture else { panic!("no picture: {text}") };
    Some((text, picture))
}

#[test]
fn a_mask_layers_target_holds_what_it_shows_only() {
    let Some((text, picture)) = run(PAGE, "mask-targets") else { return };
    let (red, green, blue) = ((255, 0, 0), (0, 255, 0), (0, 0, 255));

    // The masks were drawn as masks: layers with targets.
    let Some((w, h)) = largest_target(&text) else { panic!("no layer drawn into a target: {text}") };
    // Their targets: about the boxes' size (the red one turned, 70 x 50 CSS pixels; sizes on the surface, at its
    // scale), never the rounded clip's 200 x 160 nor the circle's 140 x 140.
    let scale = picture.width as f32 / WIDTH as f32;
    let largest = (w * h) as f32 / (scale * scale);
    assert!(largest < 90.0 * 70.0, "a layer's target of {w} x {h} (at scale {scale}), for boxes of 70 x 50 and 30 x 30: {text}");

    // The rounded clip: the red box shown, its corner cut by the clip's curve, and green where it shows nothing.
    assert!(is(picture.at(55.0, 45.0), red), "the red box: {:?}", picture.at(55.0, 45.0));
    assert!(is(picture.at(22.0, 22.0), green), "the red box's corner, outside the clip's curve: {:?}", picture.at(22.0, 22.0));
    assert!(is(picture.at(170.0, 140.0), green), "the rounded clip where it shows nothing: {:?}", picture.at(170.0, 140.0));
    assert!(is(picture.at(120.0, 40.0), green), "the rounded clip beside the red box: {:?}", picture.at(120.0, 40.0));
    // The clip-path: the blue box shown, and green in the circle around it.
    assert!(is(picture.at(310.0, 90.0), blue), "the blue box: {:?}", picture.at(310.0, 90.0));
    assert!(is(picture.at(350.0, 90.0), green), "the circle beside the blue box: {:?}", picture.at(350.0, 90.0));
    assert!(is(picture.at(310.0, 40.0), green), "the circle above the blue box: {:?}", picture.at(310.0, 40.0));
}

#[test]
fn a_rounded_clip_cuts_what_a_matrix_only_moves_with_no_layer() {
    let Some((text, picture)) = run(MOVED, "moved-in-rounded-clip") else { return };
    let (red, green, blue) = ((255, 0, 0), (0, 255, 0), (0, 0, 255));
    // No layer drawn into a target: no mask was opened.
    assert_eq!(largest_target(&text), None, "a layer drawn into a target: {text}");
    // translate3d(0, 0, 0): the red box, its four corners cut by the clip's curves.
    assert!(is(picture.at(120.0, 100.0), red), "the red box: {:?}", picture.at(120.0, 100.0));
    for (x, y) in [(22.0, 22.0), (218.0, 22.0), (218.0, 178.0), (22.0, 178.0)] {
        assert!(is(picture.at(x, y), green), "the red box's corner at {x}, {y}, outside the clip's curve: {:?}", picture.at(x, y));
    }
    assert!(is(picture.at(22.0, 100.0), red), "the red box's left edge: {:?}", picture.at(22.0, 100.0));
    // translate(10px, 5px): the blue box moved (green where it left the clip's top-left), cut by the clip's curves
    // where the clip is, not where the box was laid out.
    assert!(is(picture.at(310.0, 90.0), blue), "the blue box: {:?}", picture.at(310.0, 90.0));
    assert!(is(picture.at(245.0, 90.0), green), "left of the moved blue box: {:?}", picture.at(245.0, 90.0));
    assert!(is(picture.at(377.0, 90.0), blue), "the blue box at the clip's right edge: {:?}", picture.at(377.0, 90.0));
    for (x, y) in [(377.0, 23.0), (377.0, 157.0)] {
        assert!(is(picture.at(x, y), green), "the clip's corner at {x}, {y}, outside its curve: {:?}", picture.at(x, y));
    }
}
