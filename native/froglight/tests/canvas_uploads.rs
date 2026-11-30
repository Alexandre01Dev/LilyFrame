//! Canvases drawn again at every frame, as VS Code's minimap is while it scrolls, through the built froglight: every
//! frame shows what the page drew into them. The minimap's two canvases (its picture, put from two ImageData used in
//! turn as Monaco's MinimapBuffers does, and its decorations, cleared and filled) are uploaded again at each frame of a
//! scroll, 2 MB each here, so the run passes the engine's 256 MB of staged uploads, where its Metal backend commits the
//! command buffer in the middle of an upload. It committed it before the new texture was in its residency set: Metal 4
//! wrote nothing into it, and the texture stayed uninitialised for as long as it lived, magenta on an M1 Pro (the
//! minimap flashed pink while it scrolled, FrogEngine-CPP's MetalBackend::uploadLevel). Each frame is captured
//! (FROGLIGHT_CAPTURE_EACH, frame_shots.rs), cut to a square inside the canvases. Needs the bridge in FROG_JSBRIDGE and
//! the engine in FROG_ENGINE; without them it says so and passes.
use std::path::Path;
use std::process::Command;

/// How many times the page draws its canvases (2 MB each, twice): past 256 MB.
const DRAWS: usize = 80;

const PAGE: &str = "<!DOCTYPE html><html><head><style>
html, body { margin: 0; background: rgb(16, 32, 48); height: 3000px; }
canvas { position: fixed; left: 0; top: 0; width: 256px; height: 512px; }
</style></head><body><canvas id=\"minimap\" width=\"512\" height=\"1024\"></canvas><canvas id=\"decorations\" width=\"512\" height=\"1024\"></canvas>
<script>
const W = 512, H = 1024, DRAWS = 80;
const minimap = document.getElementById('minimap').getContext('2d');
const decorations = document.getElementById('decorations').getContext('2d');
const buffers = [minimap.createImageData(W, H), minimap.createImageData(W, H)];
let drawn = 0;
addEventListener('scroll', function () {
  if (drawn >= DRAWS) return;
  const image = buffers[drawn & 1];
  new Uint32Array(image.data.buffer).fill((0xFF << 24 | (100 + drawn) << 8) >>> 0);
  minimap.putImageData(image, 0, 0);
  decorations.clearRect(0, 0, W, H);
  decorations.fillStyle = 'rgba(38, 79, 120, 0.5)';
  decorations.fillRect(0, 700 + drawn, W, 18);
  drawn++;
  if (drawn === DRAWS) console.log('PROBE drawn ' + drawn + ', ' + drawn * W * H * 4 * 2 + ' bytes');
});
function tick() {
  if (drawn >= DRAWS) return;
  scrollTo(0, scrollY + 7);
  requestAnimationFrame(tick);
}
requestAnimationFrame(tick);
</script></body></html>";

/// A 24-bit BMP as the engine writes it (rows bottom-up, padded to four bytes), as (r, g, b) pixels.
fn pixels(path: &Path) -> Vec<(u8, u8, u8)> {
    let b = std::fs::read(path).unwrap();
    let le = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (offset, width, height) = (le(10) as usize, le(18) as usize, le(22).unsigned_abs() as usize);
    let stride = (width * 3 + 3) & !3;
    (0..height)
        .flat_map(|y| (0..width).map(move |x| offset + y * stride + x * 3))
        .map(|at| (b[at + 2], b[at + 1], b[at]))
        .collect()
}

/// What the square may show: the page's background or the window's white before the canvases are first drawn, the
/// minimap's green (rgb(0, 100 + its draw, 0)) once they are and ever after (the decorations' band stays below it).
fn as_drawn(frame: &[(u8, u8, u8)], drawn_before: bool) -> Result<bool, (u8, u8, u8)> {
    let green = |&(r, g, b): &(u8, u8, u8)| r <= 2 && b <= 2 && (98..=182).contains(&g);
    let before = |&(r, g, b): &(u8, u8, u8)| (r, g, b) == (255, 255, 255) || (r.abs_diff(16) <= 1 && g.abs_diff(32) <= 1 && b.abs_diff(48) <= 1);
    if let Some(bad) = frame.iter().find(|p| !green(p) && (drawn_before || !before(p))) {
        return Err(*bad);
    }
    Ok(drawn_before || frame.iter().all(green))
}

#[test]
fn every_frame_shows_what_the_page_drew_into_canvases_drawn_again_at_each_frame() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let dir = std::env::temp_dir().join(format!("froglight-canvas-uploads-{}", std::process::id()));
    let site = dir.join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", "index.html", "--size", "400x300", "--frames", "30", "--exit-after", "90", "--capture"])
        .arg(dir.join("final.bmp"))
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROGLIGHT_CAPTURE_EACH", dir.join("f"))
        .env("FROGLIGHT_CAPTURE_CROP", "40,40,32,32")
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    assert!(text.contains(&format!("PROBE drawn {DRAWS}, 335544320 bytes")), "the page did not draw its canvases {DRAWS} times: {text}");
    let mut shots: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("f-") && n.ends_with(".bmp")))
        .collect();
    shots.sort();
    let (mut drawn, mut wrong) = (false, Vec::new());
    for shot in &shots {
        match as_drawn(&pixels(shot), drawn) {
            Ok(now) => drawn = now,
            Err(pixel) => wrong.push(format!("{}: {pixel:?}", shot.file_name().unwrap().to_string_lossy())),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(shots.len() >= DRAWS, "{} frames captured, fewer than the page's {DRAWS} draws", shots.len());
    assert!(drawn, "the canvases never showed: {text}");
    assert!(wrong.is_empty(), "frames not as the page drew them (a pixel of each): {wrong:?}");
}
