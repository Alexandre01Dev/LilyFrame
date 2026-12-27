//! SVG images on a canvas (src/image/svg.rs; svgPlaced and what is around it, src/dom/js/0864-canvas.js) beside Edge 159's:
//! tests_canvas_svg.js, a script that says a line for each thing it draws, and tests_canvas_svg.txt, what Edge says of it (the
//! same script in a page of a server of this machine, 27 December 2026). Then those a page has from elsewhere than its script.

use super::*;

/// The values of a pixel written `rrggbbaa`, or of an alpha written `aa`; `.` is a clear one of either.
fn values(token: &str) -> Option<Vec<i32>> {
    let hex = matches!(token.len(), 2 | 8) && token.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| (0..token.len() / 2).map(|i| i32::from_str_radix(&token[2 * i..2 * i + 2], 16).unwrap()).collect())
}

/// Whether a word is Edge's: a pixel's, but for `most` in what it covers and in each of its colours, seen through its alpha
/// (its edges are smoothed by another hand); any other, the same.
fn alike(ours: &str, edge: &str, most: i32) -> bool {
    if ours == edge {
        return true;
    }
    let clear = |other: &[i32]| vec![0; other.len()];
    let (a, b) = match (values(ours), values(edge)) {
        (Some(a), Some(b)) if a.len() == b.len() => (a, b),
        (Some(a), None) if edge == "." => (a.clone(), clear(&a)),
        (None, Some(b)) if ours == "." => (clear(&b), b),
        _ => return false,
    };
    let seen = |v: &[i32], i: usize| if i + 1 == v.len() { v[i] } else { v[i] * v[v.len() - 1] / 255 };
    (0..a.len()).all(|i| (seen(&a, i) - seen(&b, i)).abs() <= most)
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_canvas_draws_svg_images_as_edge_does() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let script = include_str!("tests_canvas_svg.js");
    let done = settle(&w, &format!("globalThis.told = await (async () => {{ {script}\n }})(); return 'done';"));
    assert_eq!(done, "\"done\"", "{:?}", w.host.console);
    let (told, edge) = (w.eval("told"), include_str!("tests_canvas_svg.txt"));
    let (ours, edges): (Vec<&str>, Vec<&str>) = (told.lines().collect(), edge.lines().collect());
    let wrong: Vec<String> = ours
        .iter()
        .zip(&edges)
        .filter(|(a, b)| {
            let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
            a.len() != b.len() || !a.iter().zip(&b).all(|(a, b)| alike(a, b, 20))
        })
        .map(|(a, b)| format!("ours {a}\nedge {b}\n"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(ours.len(), edges.len());
}

/// Whether two pixels are told apart as they should be.
#[test]
fn the_comparison_tells_pixels_apart() {
    for (a, b) in [("ff0000ff", "f00000ff"), (".", "ff000010"), ("40", "50"), ("ff", "ff"), (".", "0a"), ("0,0,40,20", "0,0,40,20"), ("00ff0004", "ffffff04")] {
        assert!(alike(a, b, 20) && alike(b, a, 20), "{a} {b}");
    }
    for (a, b) in [("ff0000ff", "00ff00ff"), (".", "ff000080"), ("40", "80"), ("0,0,40,20", "0,0,41,20"), ("40", "ff000040"), (".", "none")] {
        assert!(!alike(a, b, 20) && !alike(b, a, 20), "{a} {b}");
    }
}

const RED: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='100' height='100' fill='red'/></svg>";

/// A file of the site, which the host tells the size of, is read when a canvas draws it, and once for many places.
#[test]
fn a_file_of_the_site_is_drawn_and_read_back() {
    for no_image_size in [false, true] {
        let mut w = World::new();
        w.host.files.insert("logo.svg".into(), RED.to_vec());
        w.host.no_image_size = no_image_size;
        w.call("__lily_load", PAGE);
        w.call("__lily_run", "");
        let r = settle(
            &w,
            "const i = new Image(); i.src = 'logo.svg'; await i.decode(); globalThis.i = i;
             const c = document.createElement('canvas'); c.width = c.height = 32; globalThis.x = c.getContext('2d');
             return i.naturalWidth + 'x' + i.naturalHeight;",
        );
        assert_eq!(r, "\"40x20\"");
        let fetched = |w: &World| w.host.ops.iter().filter(|o| *o == "fetch").count();
        let before = fetched(&w);
        assert_eq!(before, usize::from(no_image_size), "its size is the host's to tell");
        let drawn = w.eval(
            "x.drawImage(i, 0, 0, 32, 32); const p = [...x.getImageData(16, 16, 1, 1).data].join();
             for (let k = 0; k < 9; k++) x.drawImage(i, k, k, 32, 32);
             p + ' ' + x.canvas.toDataURL().slice(0, 14)",
        );
        assert_eq!(drawn, "255,0,0,255 data:image/png");
        assert!(fetched(&w) <= before + 2, "for its sides, and its one drawing: {}", fetched(&w) - before);
    }
}

/// Another origin's (the host keeps it: `image.bytes`) is drawn, and taints the canvas unless CORS let the page read it: a
/// drawing, a pattern, a bitmap.
#[test]
fn another_origins_is_drawn_and_never_read() {
    let (plain, cors) = ("https://other.test/a.svg\nno-cors", "https://other.test/a.svg\ncors");
    let mut w = World::new();
    w.host.coming = Some(Default::default());
    w.host.web_sizes = [(plain.to_string(), "[40,20,1,0,0]".to_string()), (cors.to_string(), "[40,20,1,1,0]".to_string())].into();
    w.host.kept_images.insert("https://other.test/a.svg".into(), crate::image::base64(RED));
    w.call("__lily_load", &PAGE.replace("file:///site/page.html", "https://site.test/page.html"));
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const out = [], cv = () => Object.assign(document.createElement('canvas'), { width: 8, height: 8 }).getContext('2d');
         const read = (x) => { try { return [...x.getImageData(3, 3, 1, 1).data].join(); } catch (e) { return e.name; } };
         for (const mode of [null, 'anonymous']) {
           const i = new Image(); if (mode) i.crossOrigin = mode; i.src = 'https://other.test/a.svg'; await i.decode();
           const a = cv(), b = cv(), c = cv(); a.drawImage(i, 0, 0, 8, 8); b.fillStyle = b.createPattern(i, 'repeat'); b.fillRect(0, 0, 8, 8); c.drawImage(await createImageBitmap(i), 0, 0);
           out.push(i.naturalWidth, read(a), read(b), read(c));
         }
         return out.join(' ');",
    );
    assert_eq!(r, "\"40 SecurityError SecurityError SecurityError 40 255,0,0,255 255,0,0,255 255,0,0,255\"");
    assert!(w.host.ops.iter().any(|o| o == "image.bytes"), "drawn from what the host keeps");
}

/// One that moves and grows, drawn another way each time: past the first ones at a few sizes only, where it should be.
#[test]
fn one_that_moves_is_drawn_where_it_is() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const i = new Image(); i.src = 'data:image/svg+xml,' + encodeURIComponent(\"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><rect width='5' height='10' fill='red'/><rect x='5' width='5' height='10' fill='blue'/></svg>\"); await i.decode();
         const x = Object.assign(document.createElement('canvas'), { width: 200, height: 200 }).getContext('2d'), p = (X, Y) => [...x.getImageData(X, Y, 1, 1).data].join(), wrong = [];
         for (let k = 0; k < 110; k++) {
           const at = 10.37 + k * 0.61, size = 20.3 + k * 0.93; x.clearRect(0, 0, 200, 200); x.drawImage(i, at, at, size, size);
           const end = at + size, middle = at + size / 2, seen = [p(Math.floor(at) - 1, 60), p(Math.ceil(at) + 1, Math.floor(middle)), p(Math.floor(middle) - 2, Math.floor(middle)), p(Math.ceil(middle) + 1, Math.floor(middle)), p(Math.floor(end) - 2, Math.floor(middle)), p(Math.ceil(end) + 1, Math.floor(middle))].join(' ');
           if (seen !== '0,0,0,0 255,0,0,255 255,0,0,255 0,0,255,255 0,0,255,255 0,0,0,0') wrong.push(k + ': ' + seen);
         }
         return wrong.join('; ');",
    );
    assert_eq!(r, "\"\"");
}
