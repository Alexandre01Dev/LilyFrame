//! Kassina's background through the built froglight, its script run by the JS bridge and its canvases drawn natively
//! (lilyframe-jsbridge's canvas2d.rs): swirls of radial gradients composed `lighter` on a canvas an eighth of the
//! window's size, stretched smoothly (drawImage, imageSmoothingEnabled) onto a canvas over the page with
//! `mix-blend-mode: screen`; a grid of dots (beginPath, arc, fill, `lighter`) drawn again at each requestAnimationFrame,
//! some lit. Checked on the window's capture: the page's dark background lightened by the swirls where they are, the
//! dots, lit ones brighter. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and
//! passes. `kassina_background_draw_time` (ignored) measures what a frame's drawing takes, at 1080p and 4K.
use std::path::Path;
use std::process::Command;

/// The page at `w` x `h`: the swirls painted once, the dots at each frame for `frames` frames, each frame's drawing
/// time said on the console (`PROBE ms`), then the average and the longest (`PROBE done`).
fn page(frames: usize) -> String {
    format!(
        "<!DOCTYPE html><html><head><style>
html, body {{ margin: 0; height: 100%; background: rgb(14, 16, 24); overflow: hidden; }}
canvas {{ position: fixed; left: 0; top: 0; width: 100%; height: 100%; }}
#swirls {{ mix-blend-mode: screen; opacity: .42; }}
</style></head><body><canvas id=\"swirls\"></canvas><canvas id=\"dots\"></canvas>
<script>
const FRAMES = {frames};
const W = innerWidth, H = innerHeight;
const swirls = document.getElementById('swirls'), dots = document.getElementById('dots');
swirls.width = W; swirls.height = H; dots.width = W; dots.height = H;
// The swirls: six of three radial gradients each, `lighter`, on an eighth of the size, stretched smoothly.
const small = document.createElement('canvas');
small.width = Math.ceil(W / 8); small.height = Math.ceil(H / 8);
const s = small.getContext('2d');
const colours = [[255, 90, 60], [60, 140, 255], [120, 255, 140]];
s.globalCompositeOperation = 'lighter';
for (let n = 0; n < 6; n++) {{
  const cx = small.width * (0.15 + 0.14 * n), cy = small.height * (n % 2 ? 0.35 : 0.65), rad = small.height * 0.4;
  colours.forEach((c, k) => {{
    const an = k * Math.PI * 2 / 3, x = cx + Math.cos(an) * rad * 0.28, y = cy + Math.sin(an) * rad * 0.28;
    const g = s.createRadialGradient(x, y, 0, x, y, rad * 0.62);
    g.addColorStop(0, 'rgb(' + c.join(' ') + ' / .34)'); g.addColorStop(1, 'rgb(' + c.join(' ') + ' / 0)');
    s.fillStyle = g; s.fillRect(x - rad, y - rad, rad * 2, rad * 2);
  }});
}}
const sx = swirls.getContext('2d');
sx.imageSmoothingEnabled = true;
sx.drawImage(small, 0, 0, W, H);
// The dots: a grid every 24 px, a few lit, drawn again at each frame.
const d = dots.getContext('2d');
let frame = 0, total = 0, longest = 0;
function tick() {{
  const t0 = performance.now();
  d.clearRect(0, 0, W, H);
  d.globalCompositeOperation = 'source-over';
  d.fillStyle = 'rgb(255 255 255 / .18)';
  d.beginPath();
  for (let y = 12; y < H; y += 24) for (let x = 12; x < W; x += 24) {{ d.moveTo(x + 1.5, y); d.arc(x, y, 1.5, 0, Math.PI * 2); }}
  d.fill();
  d.globalCompositeOperation = 'lighter';
  d.fillStyle = 'rgb(120 200 255 / .9)';
  for (let k = 0; k < 40; k++) {{
    const x = 12 + 24 * ((k * 7 + frame) % Math.floor(W / 24)), y = 12 + 24 * ((k * 3) % Math.floor(H / 24));
    d.beginPath(); d.arc(x, y, 3, 0, Math.PI * 2); d.fill();
  }}
  const ms = performance.now() - t0;
  total += ms; longest = Math.max(longest, ms); frame++;
  if (frame < FRAMES) requestAnimationFrame(tick);
  else console.log('PROBE done ' + W + 'x' + H + ' ' + (total / frame).toFixed(2) + ' ' + longest.toFixed(2));
}}
requestAnimationFrame(tick);
</script></body></html>"
    )
}

/// A 24-bit BMP as the engine writes it (rows bottom-up), as (width, height, (r, g, b) rows top-down).
fn pixels(path: &Path) -> (usize, usize, Vec<(u8, u8, u8)>) {
    let b = std::fs::read(path).unwrap();
    let le = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (offset, width, height) = (le(10) as usize, le(18) as usize, le(22).unsigned_abs() as usize);
    let stride = (width * 3 + 3) & !3;
    let bottom_up = le(22) > 0;
    let px = (0..height)
        .flat_map(|y| {
            let row = if bottom_up { height - 1 - y } else { y };
            (0..width).map(move |x| offset + row * stride + x * 3)
        })
        .map(|at| (b[at + 2], b[at + 1], b[at]))
        .collect();
    (width, height, px)
}

/// Runs the page in froglight at `size` for `frames` frames: its capture and what it said.
fn run(size: &str, frames: usize) -> Option<((usize, usize, Vec<(u8, u8, u8)>), String)> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("froglight-kassina-canvas-{size}-{}", std::process::id()));
    let site = dir.join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), page(frames)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", "index.html", "--size", size, "--frames", &(frames * 4 + 40).to_string(), "--exit-after", "120", "--capture"])
        .arg(dir.join("final.bmp"))
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    let shot = pixels(&dir.join("final.bmp"));
    let _ = std::fs::remove_dir_all(&dir);
    Some((shot, text))
}

#[test]
fn kassina_s_background_is_drawn_by_the_canvas() {
    let Some(((w, h, px), text)) = run("800x480", 20) else { return };
    assert!(text.contains("PROBE done 800x480"), "the page did not draw its frames: {text}");
    // (Read in the page's pixels: a capture has the screen's, two a page pixel on a Retina one.)
    let scale = w as f64 / 800.0;
    let (width, h) = (800, (h as f64 / scale) as usize);
    let at = |x: usize, y: usize| px[(y as f64 * scale) as usize * w + (x as f64 * scale) as usize];
    let lum = |(r, g, b): (u8, u8, u8)| u32::from(r) + u32::from(g) + u32::from(b);
    let background = 14 + 16 + 24;
    // Between dots: the swirls lighten the page by screen (somewhere in the middle row, well above its own colour),
    // and nowhere darken it.
    let between: Vec<(u8, u8, u8)> = (0..width / 24).map(|k| at(k * 24 + 24, h / 2)).collect();
    let brightest = between.iter().map(|&p| lum(p)).max().unwrap();
    assert!(brightest > background + 60, "the swirls do not show: {between:?}");
    assert!(px.iter().all(|&p| lum(p) + 6 >= background), "darker than the page somewhere");
    // The dots: a grid point brighter than the points around it.
    let dot = at(12 + 24 * 2, 12 + 24 * 7);
    let beside = at(12 + 24 * 2 + 12, 12 + 24 * 7);
    assert!(lum(dot) > lum(beside) + 20, "no dot: {dot:?} beside {beside:?}");
    // A lit one, brighter still (blue-white, `lighter`).
    let lit = (0..width / 24).flat_map(|i| (0..h / 24).map(move |j| (12 + 24 * i, 12 + 24 * j))).map(|(x, y)| at(x, y)).max_by_key(|&p| lum(p)).unwrap();
    assert!(lit.2 > 200 && lum(lit) > lum(dot) + 100, "no lit dot: {lit:?}");
}

/// What a frame's drawing takes in the page's script (the dots drawn again; the swirls once), at 1080p and 4K, with
/// the bridge in FROG_JSBRIDGE (a release build to measure). Prints the average and the longest, in ms.
#[test]
#[ignore]
fn kassina_background_draw_time() {
    for size in ["1920x1080", "3840x2160"] {
        let Some((_, text)) = run(size, 40) else { return };
        let line = text.lines().find(|l| l.contains("PROBE done")).unwrap_or(text.lines().last().unwrap_or("no output"));
        println!("{size}: {line}");
    }
}
