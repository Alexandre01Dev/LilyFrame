//! A web font split in unicode-range subsets, the one without Latin declared first (Google Fonts' families: Inter's
//! cyrillic-ext rule comes before its latin one), is drawn from its Latin rule: the same pixels as the Latin file under a
//! family of its own, whether the text was there at the first frame or set by a script after it (new glyphs rasterized
//! then). Before, every text in such a family came out as boxes (LilyFrame Studio and Kassina, 10/12/2026); text set
//! after the first frame in a platform font was drawn right, so the glyph atlas was not the cause. Run on the GPU
//! renderer and on the CPU one. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says
//! so and passes.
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

/// Three bands of 60 px: the split family at load, the Latin file's own family at load, the split family set by a
/// script two frames after the first.
const PAGE: &str = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>
@font-face { font-family: 'Split'; src: url(pua.ttf) format('truetype'); unicode-range: U+E000-F8FF; }
@font-face { font-family: 'Split'; src: url(latin.ttf) format('truetype'); unicode-range: U+0000-00FF, U+2000-206F; }
@font-face { font-family: 'Plain'; src: url(latin.ttf) format('truetype'); }
html, body { margin: 0; background: #fff; }
div { position: absolute; left: 0; width: 360px; height: 60px; font-size: 32px; line-height: 60px; color: #000; white-space: pre; padding-left: 8px; }
.s { font-family: 'Split', serif; } .p { font-family: 'Plain', serif; }
</style></head><body>
<div class=\"s\" style=\"top: 0\">Wide Hello</div><div class=\"p\" style=\"top: 60px\">Wide Hello</div><div class=\"s\" style=\"top: 120px\" id=\"later\">-</div>
<script>requestAnimationFrame(() => requestAnimationFrame(() => { document.getElementById('later').textContent = 'Wide Hello'; }));</script>
</body></html>";

#[test]
fn a_family_in_unicode_range_subsets_draws_its_latin_text_at_load_and_after_the_first_frame() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let fonts = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()) + r"\Fonts";
    let (latin, pua) = (format!(r"{fonts}\arial.ttf"), format!(r"{fonts}\segmdl2.ttf"));
    if !std::path::Path::new(&latin).exists() || !std::path::Path::new(&pua).exists() {
        eprintln!("arial.ttf or segmdl2.ttf missing: froglight not run");
        return;
    }
    for renderer in ["gpu", "cpu"] {
        let dir = std::env::temp_dir().join(format!("froglight-font-subsets-{renderer}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), PAGE).unwrap();
        std::fs::copy(&latin, dir.join("latin.ttf")).unwrap();
        std::fs::copy(&pua, dir.join("pua.ttf")).unwrap();
        let shot = dir.join("subsets.bmp");
        let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
        command
            .arg("--site")
            .arg(&dir)
            .args(["--size", "360x180", "--exit-after", "20", "--wait", "500", "--capture"])
            .arg(&shot)
            .env("FROG_JSBRIDGE", &bridge)
            .env("FROG_ENGINE", &engine);
        if renderer == "cpu" {
            command.env("FROGLIGHT_RENDERER", "cpu");
        }
        let out = command.output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let picture = shot.exists().then(|| read_bmp(&shot));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "{renderer}: {:?}: {text}", out.status);
        let Some((width, height, rows)) = picture else { panic!("{renderer}: no capture: {text}") };
        // The bands by a third of the height (the capture is in physical pixels, at the screen's scale).
        let band = height / 3;
        let dark = |(r, g, b): (u8, u8, u8)| (r as u32 + g as u32 + b as u32) < 3 * 128;
        let mask = |n: usize| -> Vec<bool> { (n * band..(n + 1) * band).flat_map(|y| rows[y].iter().map(|&p| dark(p)).collect::<Vec<_>>()).collect() };
        let (split, plain, later) = (mask(0), mask(1), mask(2));
        let ink = plain.iter().filter(|&&d| d).count();
        assert!(ink >= 200, "{renderer}: the reference text is not drawn ({ink} dark pixels in {width} x {band})");
        let differ = |a: &[bool], b: &[bool]| a.iter().zip(b).filter(|(x, y)| x != y).count();
        assert!(differ(&split, &plain) <= ink / 20, "{renderer}: the split family's text is not its Latin rule's ({} of {ink} differ)", differ(&split, &plain));
        assert!(differ(&later, &plain) <= ink / 20, "{renderer}: the text set after the first frame differs ({} of {ink} differ)", differ(&later, &plain));
    }
}
