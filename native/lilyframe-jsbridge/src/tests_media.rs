//! Canvas and WebAssembly from Rust alone: the canvas's serializations (PNG and JPEG decoded by the crate's own test
//! decoders), image data, OffscreenCanvas in a worker, the taint of an image of another origin, bounded sizes; and
//! WebAssembly as each engine has it (V8: compiled, streamed, in workers, within the world's limits; QuickJS: absent,
//! with an error that says which bridge has it).

use super::*;

pub(super) fn unbase64(s: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let bytes: Vec<u8> = s.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= (value(c) as u32) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

/// A data: URL's PNG, decoded: (width, height, RGBA).
fn png_of(url: &str) -> (u32, u32, Vec<u8>) {
    let b64 = url.strip_prefix("data:image/png;base64,").unwrap_or_else(|| panic!("not a PNG data URL: {}", &url[..url.len().min(40)]));
    crate::image::png::decode(&unbase64(b64)).unwrap()
}

const PAGE_WITH_CANVAS: &str = r##"{"href":"file:///site/page.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":20,"t":"canvas","a":{"id":"cv","width":"4","height":"2"},"c":[]}]}]}]}}"##;

/// The same page at `href`, its iframes' scripts run (each iframe of its origin in a realm of its own).
fn page_with_frames(href: &str) -> String {
    PAGE_WITH_CANVAS.replace("file:///site/page.html", href).replace(r#""viewport":[400,300,1]"#, r#""viewport":[400,300,1],"frameScripts":true"#)
}

#[test]
fn a_canvas_serializes_its_bitmap_as_png_and_jpeg() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var c = document.createElement('canvas'); c.width = 5; c.height = 3;
         var x = c.getContext('2d');
         x.fillStyle = '#ff0000'; x.fillRect(0, 0, 2, 3);
         x.fillStyle = 'rgba(0, 0, 255, 0.5)'; x.fillRect(2, 0, 3, 2);
         x.fillStyle = '#00ff00'; x.fillRect(4, 2, 1, 1);
         [c.toDataURL(), c.toDataURL('image/jpeg', 0.9).slice(0, 23), c.toDataURL('IMAGE/JPEG').slice(0, 23), c.toDataURL('image/webp').slice(0, 22),
          Array.from(x.getImageData(0, 0, 5, 3).data).join(','), (() => { c.width = 0; return c.toDataURL(); })(),
          (() => { const e = document.createElement('canvas'); e.width = 2; e.height = 1; return e.toDataURL(); })()].join('|')",
    );
    let parts: Vec<&str> = out.split('|').collect();
    let (pw, ph, rgba) = png_of(parts[0]);
    assert_eq!((pw, ph), (5, 3));
    let pixels: Vec<u8> = parts[4].split(',').map(|v| v.parse().unwrap()).collect();
    assert_eq!(rgba, pixels, "the PNG holds what getImageData reads");
    // Red, then blue at half alpha over transparent (straight alpha: still pure blue), then green.
    assert_eq!(&pixels[0..4], &[255, 0, 0, 255]);
    assert_eq!(&pixels[8..12], &[0, 0, 255, 128]);
    assert_eq!(&pixels[(2 * 5 + 4) * 4..(2 * 5 + 4) * 4 + 4], &[0, 255, 0, 255]);
    assert_eq!(parts[1], "data:image/jpeg;base64,");
    assert_eq!(parts[2], "data:image/jpeg;base64,");
    assert_eq!(parts[3], "data:image/png;base64,", "a type the bridge does not encode gives a PNG");
    assert_eq!(parts[5], "data:,", "a canvas of no pixels");
    assert_eq!(png_of(parts[6]), (2, 1, vec![0; 8]), "a canvas never drawn into is transparent black");
    // A JPEG decodes close to the picture (alpha onto black).
    let jpeg = w.eval("var j = document.createElement('canvas'); j.width = 16; j.height = 16; var jx = j.getContext('2d'); jx.fillStyle = '#3366cc'; jx.fillRect(0, 0, 16, 16); j.toDataURL('image/jpeg', 1)");
    let (jw, jh, rgb) = crate::image::jpeg::decode(&unbase64(jpeg.strip_prefix("data:image/jpeg;base64,").unwrap())).unwrap();
    assert_eq!((jw, jh), (16, 16));
    for p in rgb.chunks(3) {
        assert!((p[0] as i32 - 0x33).abs() <= 3 && (p[1] as i32 - 0x66).abs() <= 3 && (p[2] as i32 - 0xcc).abs() <= 3, "{p:?}");
    }
}

#[test]
fn to_blob_and_convert_to_blob_give_the_file_in_a_task() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = settle(
        &w,
        "const c = document.createElement('canvas'); c.width = 4; c.height = 4; const x = c.getContext('2d');
         x.fillStyle = '#00ff00'; x.fillRect(1, 1, 2, 2);
         let sync = true;
         const png = await new Promise((r) => { c.toBlob(r); sync = false; });
         const jpeg = await new Promise((r) => c.toBlob(r, 'image/jpeg', 0.5));
         const head = async (b) => Array.from(new Uint8Array(await b.arrayBuffer()).slice(0, 4));
         const o = new OffscreenCanvas(3, 2); o.getContext('2d').fillRect(0, 0, 3, 2);
         const ob = await o.convertToBlob({ type: 'image/jpeg' });
         const zero = await new Promise((r) => { const e = document.createElement('canvas'); e.width = 0; e.toBlob(r); });
         let errors = [];
         try { c.toBlob(); } catch (e) { errors.push(e.name); }
         try { await new OffscreenCanvas(0, 3).convertToBlob(); } catch (e) { errors.push(e.name); }
         return [sync, png.type, await head(png), jpeg.type, await head(jpeg), ob.type, zero, errors];",
    );
    assert_eq!(r, r#"[false,"image/png",[137,80,78,71],"image/jpeg",[255,216,255,224],"image/jpeg",null,["TypeError","IndexSizeError"]]"#);
}

#[test]
fn image_data_is_read_and_written_within_bounds() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var c = document.createElement('canvas'); c.width = 4; c.height = 3; var x = c.getContext('2d');
         var img = x.createImageData(2, 2); for (var i = 0; i < 16; i++) img.data[i] = 10 + i;
         var r = [];
         var pixels = () => Array.from(x.getImageData(0, 0, 4, 3).data).join(',');
         x.putImageData(img, -1, -1); r.push(pixels());
         x.clearRect(0, 0, 4, 3);
         x.putImageData(img, 3, 2, -1, -1, 3, 3); r.push(pixels());
         x.clearRect(0, 0, 4, 3);
         x.putImageData(img, 1, 0, 1, 0, -1, 2); r.push(pixels());
         x.putImageData(img, 2147483647, -2147483648); x.putImageData(img, 0, 0, 2147483647, 2147483647, 2147483647, 2147483647);
         // A region partly outside: transparent there; flipped by a negative size.
         x.clearRect(0, 0, 4, 3); x.fillStyle = '#ffffff'; x.fillRect(0, 0, 1, 1);
         r.push(Array.from(x.getImageData(-1, -1, 2, 2).data).join(','));
         r.push(Array.from(x.getImageData(1, 1, -1, -1).data).join(','));
         var errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         r.push([errors(() => x.getImageData(0, 0, 0, 1)), errors(() => x.getImageData(0, 0, 1e6, 1e6)), errors(() => x.createImageData(0, 5)),
           errors(() => new ImageData(0, 1)), errors(() => new ImageData(new Uint8ClampedArray(6), 1)), errors(() => new ImageData(new Uint8ClampedArray(8), 1, 3)),
           errors(() => new ImageData(new Uint8ClampedArray(8), 3)), errors(() => new ImageData(new Uint8Array(8), 1)), errors(() => x.putImageData(img, 0)),
           errors(() => x.putImageData({ width: 1, height: 1, data: new Uint8ClampedArray(4) }, 0, 0)), errors(() => new ImageData(1e5, 1e5))].join());
         // Its attributes are read-only, its data the same array each time.
         img.data = null; img.width = 9;
         r.push([img.data instanceof Uint8ClampedArray, img.width, img.data === img.data, new ImageData(new Uint8ClampedArray(8), 1).height].join());
         var detached = 'skipped';
         if (typeof ArrayBuffer.prototype.transfer === 'function') { const d = new ImageData(1, 1); d.data.buffer.transfer(); detached = errors(() => x.putImageData(d, 0, 0)); }
         r.push(detached);
         r.join('|')",
    );
    let r: Vec<&str> = out.split('|').collect();
    // The 2x2 image at (-1, -1): its last pixel at (0, 0).
    assert!(r[0].starts_with("22,23,24,25,0,0,0,0"), "{}", r[0]);
    // Dirty rectangle (-1,-1,3,3) clipped to (0,0,2,2) of the image, placed at (3,2): only its first pixel lands, at (3,2).
    let p: Vec<u8> = r[1].split(',').map(|v| v.parse().unwrap()).collect();
    assert_eq!(&p[(2 * 4 + 3) * 4..], &[10, 11, 12, 13]);
    assert_eq!(p.iter().filter(|&&v| v != 0).count(), 4);
    // Dirty width -1 from x 1: the image's column 0, at x 1.
    let p: Vec<u8> = r[2].split(',').map(|v| v.parse().unwrap()).collect();
    assert_eq!(&p[4..8], &[10, 11, 12, 13]);
    assert_eq!(&p[(4 + 1) * 4..(4 + 1) * 4 + 4], &[18, 19, 20, 21]);
    assert_eq!(r[3], "0,0,0,0,0,0,0,0,0,0,0,0,255,255,255,255");
    assert_eq!(r[4], "255,255,255,255");
    assert_eq!(
        r[5],
        "IndexSizeError,RangeError,IndexSizeError,IndexSizeError,InvalidStateError,IndexSizeError,IndexSizeError,TypeError,TypeError,TypeError,RangeError"
    );
    assert_eq!(r[6], "true,2,true,2");
    assert!(r[7] == "InvalidStateError" || r[7] == "skipped", "{}", r[7]);
}

/// WebIDL's `long` conversion (ToInt32): NaN and infinities 0, else truncated modulo 2^32.
fn to_int32(v: f64) -> i64 {
    if !v.is_finite() {
        return 0;
    }
    let t = v.trunc().rem_euclid(4294967296.0);
    (if t >= 2147483648.0 { t - 4294967296.0 } else { t }) as i64
}

/// HTML's putImageData on a 7x5 bitmap from a 4x3 image, written from the specification, as the reference.
fn put_reference(dst: &mut [u8], img: &[u8], dx: f64, dy: f64, dirty: Option<[f64; 4]>) {
    let (iw, ih, bw, bh) = (4i64, 3i64, 7i64, 5i64);
    let (dx, dy) = (to_int32(dx), to_int32(dy));
    let [mut x, mut y, mut w, mut h] = dirty.map_or([0, 0, iw, ih], |d| d.map(to_int32));
    if w < 0 {
        x += w;
        w = -w;
    }
    if h < 0 {
        y += h;
        h = -h;
    }
    if x < 0 {
        w += x;
        x = 0;
    }
    if y < 0 {
        h += y;
        y = 0;
    }
    if x + w > iw {
        w = iw - x;
    }
    if y + h > ih {
        h = ih - y;
    }
    if w <= 0 || h <= 0 {
        return;
    }
    for sy in y..y + h {
        for sx in x..x + w {
            let (tx, ty) = (dx + sx, dy + sy);
            if tx >= 0 && tx < bw && ty >= 0 && ty < bh {
                let (d, s) = (((ty * bw + tx) * 4) as usize, ((sy * iw + sx) * 4) as usize);
                dst[d..d + 4].copy_from_slice(&img[s..s + 4]);
            }
        }
    }
}

#[test]
fn put_image_data_matches_the_specifications_algorithm_seeded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let mut seed = 0x0050_7713_A6E5_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    // Values where the algorithm turns: edges, signs, overflow, what ToInt32 folds.
    const PICKS: [f64; 22] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, -1.0, -2.0, -3.0, -4.0, 7.0, 8.0, 1.5, -0.5, 2147483647.0, -2147483648.0,
        4294967297.0, -4294967299.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300];
    let js = |v: f64| if v.is_nan() { "NaN".to_string() } else if v.is_infinite() { if v > 0.0 { "Infinity".into() } else { "-Infinity".into() } } else { format!("{v:?}") };
    let img: Vec<u8> = (0..48).map(|i| (i * 5 + 3) as u8).collect();
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    for _ in 0..400 {
        let pick = |n: u64| PICKS[(n % PICKS.len() as u64) as usize];
        let (dx, dy) = (pick(next()), pick(next()));
        let dirty = (next() % 3 != 0).then(|| [pick(next()), pick(next()), pick(next()), pick(next())]);
        let mut dst = vec![0u8; 7 * 5 * 4];
        put_reference(&mut dst, &img, dx, dy, dirty);
        expected.push(dst.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","));
        cases.push(match dirty {
            Some(d) => format!("[{},{},{},{},{},{}]", js(dx), js(dy), js(d[0]), js(d[1]), js(d[2]), js(d[3])),
            None => format!("[{},{}]", js(dx), js(dy)),
        });
    }
    let out = w.eval(&format!(
        "var img = new ImageData(new Uint8ClampedArray([{}]), 4, 3); var c = document.createElement('canvas'); c.width = 7; c.height = 5;
         var x = c.getContext('2d');
         [{}].map((a) => {{ x.clearRect(0, 0, 7, 5); x.putImageData(img, ...a); return Array.from(x.getImageData(0, 0, 7, 5).data).join(','); }}).join('|')",
        img.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","),
        cases.join(",")
    ));
    for (i, (got, want)) in out.split('|').zip(&expected).enumerate() {
        assert_eq!(got, want, "case {i}: putImageData(img, {})", &cases[i][1..cases[i].len() - 1]);
    }
    assert_eq!(out.split('|').count(), expected.len());
}

#[test]
fn an_image_of_another_origin_taints_the_canvas_it_is_drawn_into() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const load = (src, cors) => new Promise((r) => { const i = new Image(); if (cors) i.crossOrigin = 'anonymous'; i.onload = () => r(i); i.onerror = () => r(i); i.src = src; });
         const errors = (c, x) => { const out = []; for (const f of [() => c.toDataURL(), () => c.toDataURL('image/jpeg'), () => c.toBlob(() => {}), () => x.getImageData(0, 0, 1, 1)]) { try { f(); out.push('none'); } catch (e) { out.push(e.name); } } return out.join(); };
         const drawn = (img) => { const c = document.createElement('canvas'); const x = c.getContext('2d'); x.fillRect(0, 0, 1, 1); x.drawImage(img, 0, 0); return [c, x]; };
         const r = {};
         const other = await load('https://elsewhere.example/a.png');
         const [c, x] = drawn(other);
         r.other = errors(c, x);
         r.cors = errors(...drawn(await load('https://elsewhere.example/b.png', true)));
         r.srcset = errors(...drawn(await (async () => { const i = new Image(); i.srcset = 'https://elsewhere.example/c.png 2x'; i.src = 'pic.png'; await new Promise((ok) => { i.onload = ok; i.onerror = ok; }); return i; })()));
         r.same = errors(...drawn(await load('pic.png')));
         r.data = errors(...drawn(await load('data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==')));
         r.blank = errors(...drawn(new Image()));
         // The taint passes on: a canvas, a pattern, an OffscreenCanvas, an ImageBitmap.
         r.canvas = errors(...drawn(c));
         const p = document.createElement('canvas'); const px = p.getContext('2d'); px.fillStyle = px.createPattern(other, 'repeat');
         r.pattern = errors(p, px);
         const o = new OffscreenCanvas(2, 2); o.getContext('2d').drawImage(other, 0, 0);
         try { await o.convertToBlob(); r.offscreen = 'none'; } catch (e) { r.offscreen = e.name; }
         try { o.getContext('2d').getImageData(0, 0, 1, 1); } catch (e) { r.offscreen += ',' + e.name; }
         const bitmap = await createImageBitmap(c);
         r.bitmap = errors(...drawn(bitmap));
         // Resizing clears the bitmap but does not make it readable again.
         c.width = 10;
         r.resized = errors(c, x);
         // The pixels are out of the page's reach.
         r.hidden = [Object.keys(x).length, x._pixels, x._state, Object.getOwnPropertyNames(x).length].join();
         return r;",
    );
    assert_eq!(
        r,
        concat!(
            r#"{"other":"SecurityError,SecurityError,SecurityError,SecurityError","cors":"SecurityError,SecurityError,SecurityError,SecurityError","#,
            r#""srcset":"SecurityError,SecurityError,SecurityError,SecurityError","same":"none,none,none,none","data":"none,none,none,none","#,
            r#""blank":"none,none,none,none","canvas":"SecurityError,SecurityError,SecurityError,SecurityError","#,
            r#""pattern":"SecurityError,SecurityError,SecurityError,SecurityError","offscreen":"SecurityError,SecurityError","#,
            r#""bitmap":"SecurityError,SecurityError,SecurityError,SecurityError","resized":"SecurityError,SecurityError,SecurityError,SecurityError","#,
            r#""hidden":"0,,,0"}"#
        )
    );
}

/// A page with an iframe of its own (a realm with its own DOM). krunker.io's loader puts one in for its functions: its
/// getContext called on the page's canvas gives the page's own context, as in Chromium 152 (this script's answers are
/// its), and the page's bitmaps draw there, shown by the host. It gave the iframe's, which refused every bitmap and
/// showed nothing.
#[test]
fn a_canvas_is_drawn_through_the_functions_of_an_iframe() {
    let mut w = World::new();
    w.call("__lily_load", &page_with_frames("file:///site/page.html"));
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const f = document.createElement('iframe'); document.body.appendChild(f);
         const child = f.contentWindow, cv = document.getElementById('cv'), { getContext } = child.HTMLCanvasElement.prototype;
         const { drawImage } = child.CanvasRenderingContext2D.prototype, color = (...rgb) => new ImageData(new Uint8ClampedArray([...rgb, 255]), 1, 1);
         const red = await createImageBitmap(color(255, 0, 0)), x = getContext.call(cv, '2d');
         drawImage.call(x, red, 1, 0);
         Object.assign(globalThis, { f, child, cv, drawImage, color, red, x });
         return [x instanceof CanvasRenderingContext2D, x === cv.getContext('2d'), x.canvas === cv].join();",
    );
    assert_eq!(r, r#""true,true,true""#);
    w.call("__lily_mutations", "");
    let mut shown = [0; 32];
    shown[4..8].copy_from_slice(&[255, 0, 0, 255]);
    assert_eq!(w.host.canvases.last(), Some(&ShownCanvas { op: "canvas.rgba", id: 20, w: 4, h: 2, rgba: shown.to_vec() }));
    // An iframe's canvas takes all that the page made, and the page's still draws once the iframe is gone (whose
    // canvas is blank from then on, not its bitmaps).
    let r = settle(
        &w,
        "const at = (from, ...columns) => columns.map((i) => Array.from(from.getImageData(i, 0, 1, 1).data).join()).join(' '), r = {};
         const c = child.document.createElement('canvas'); c.width = 8; c.height = 1; const y = c.getContext('2d');
         r.whose = [y instanceof child.CanvasRenderingContext2D, y instanceof CanvasRenderingContext2D].join();
         y.drawImage(red, 0, 0); y.putImageData(color(0, 255, 0), 1, 0); y.drawImage(cv, 1, 0, 1, 1, 2, 0, 1, 1);
         y.fillStyle = x.createPattern(red, 'repeat'); y.fillRect(3, 0, 1, 1);
         const g = x.createLinearGradient(0, 0, 8, 0); g.addColorStop(0, '#00f'); g.addColorStop(1, '#00f'); y.fillStyle = g; y.fillRect(4, 0, 1, 1);
         const p = new Path2D(); p.rect(5, 0, 1, 1); y.fillStyle = '#ff0'; y.fill(p);
         const i = new Image(); i.src = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg=='; await new Promise((ok) => { i.onload = ok; });
         y.drawImage(i, 6, 0);
         r.drawn = at(y, 0, 1, 2, 3, 4, 5, 6, 7);
         y.fillStyle = Object.create(CanvasPattern.prototype); r.style = y.fillStyle;
         try { y.drawImage(Object.create(ImageBitmap.prototype), 0, 0); } catch (e) { r.shaped = e.name; }
         const green = await child.createImageBitmap(c, 1, 0, 1, 1);
         f.remove();
         drawImage.call(x, red, 2, 0); x.drawImage(green, 3, 0); x.drawImage(c, 1, 0, 1, 1, 0, 0, 1, 1);
         r.after = at(x, 0, 1, 2, 3);
         return r;",
    );
    assert_eq!(
        r,
        concat!(
            r#"{"whose":"true,false","drawn":"255,0,0,255 0,255,0,255 255,0,0,255 255,0,0,255 0,0,255,255 255,255,0,255 255,0,0,255 0,0,0,0","#,
            r##""style":"#ffff00","shaped":"TypeError","after":"0,0,0,0 255,0,0,255 255,0,0,255 0,255,0,255"}"##
        )
    );
    w.host.canvases.clear();
    w.call("__lily_mutations", "");
    shown[8..16].copy_from_slice(&[255, 0, 0, 255, 0, 255, 0, 255]);
    assert_eq!(w.host.canvases.last().map(|c| c.rgba.clone()), Some(shown.to_vec()));
}

/// The taint of another origin's image goes with it from the page to an iframe's canvas and from the iframe to the
/// page's, by whichever realm's functions it is drawn and read back, as in Chromium 152.
#[test]
fn a_taint_passes_from_realm_to_realm() {
    let w = World::new();
    w.call("__lily_load", &page_with_frames("file:///site/page.html"));
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const other = new Image(); other.src = 'https://elsewhere.example/a.png'; await new Promise((ok) => { other.onload = other.onerror = ok; });
         const f = document.createElement('iframe'); document.body.appendChild(f); const child = f.contentWindow, out = {};
         const threw = (g) => { try { g(); return 'read'; } catch (e) { return e.name; } };
         const make = (w) => { const c = w.document.createElement('canvas'); return [c, c.getContext('2d')]; };
         // Read back by its own realm's functions and by the other's.
         const back = (c, x) => [...new Set([window, child].flatMap((w) => { const C = w.HTMLCanvasElement.prototype, X = w.CanvasRenderingContext2D.prototype;
           return [() => C.toDataURL.call(c), () => C.toBlob.call(c, () => {}), () => X.getImageData.call(x, 0, 0, 1, 1)].map(threw); }))].join();
         for (const [name, from, to] of [['given', window, child], ['taken', child, window]]) {
           const [t, tx] = make(from); tx.drawImage(other, 0, 0);
           const bitmap = await from.createImageBitmap(t), pattern = tx.createPattern(t, 'repeat');
           const ways = { itself: () => {}, image: (x) => x.drawImage(other, 0, 0), canvas: (x) => x.drawImage(t, 0, 0), bitmap: (x) => x.drawImage(bitmap, 0, 0),
             pattern: (x) => { x.fillStyle = pattern; }, borrowed: (x) => from.CanvasRenderingContext2D.prototype.drawImage.call(x, bitmap, 0, 0) };
           out[name] = [back(t, tx)];
           for (const way in ways) { const [c, x] = make(to); ways[way](x); out[name].push(way + ' ' + back(c, x)); }
           // On from there, into the realm it came from.
           const [c, x] = make(to), [d, y] = make(from); x.drawImage(bitmap, 0, 0); y.drawImage(c, 0, 0); out[name].push('and back ' + back(d, y));
         }
         return out;",
    );
    let each = r#"["SecurityError","itself read","image SecurityError","canvas SecurityError","bitmap SecurityError","pattern SecurityError","borrowed SecurityError","and back SecurityError"]"#;
    assert_eq!(r, format!(r#"{{"given":{each},"taken":{each}}}"#));
}

/// The canvases of an iframe of another origin (another site, a sandbox without allow-same-origin, a data: page) stay
/// out of reach: this world makes no realm for it, so no slot of its is ever asked for, runs none of its scripts, and
/// gives the page none of its interfaces; the canvas functions of the page, and those of an iframe of its own origin, take
/// nothing of its. The page around another origin's iframe is as closed to it.
#[test]
fn another_origins_iframe_shares_no_canvas() {
    const NAMES: &str = "['HTMLCanvasElement', 'CanvasRenderingContext2D', 'OffscreenCanvasRenderingContext2D', 'OffscreenCanvas', 'Path2D', 'CanvasGradient', 'CanvasPattern', 'ImageBitmap', 'createImageBitmap', 'document']";
    // What the canvas functions of `g` answer when they are called on, or given, another origin's window: each is refused
    // (getContext and drawImage, which look for a DOM node first, by the window itself; Web IDL has a TypeError there too).
    const REFUSED: &str = "TypeError,SecurityError,TypeError,TypeError,TypeError,SecurityError";
    const CALLS: &str = "((g, other) => [() => g.CanvasRenderingContext2D.prototype.fillRect.call(other, 0, 0, 1, 1), () => g.HTMLCanvasElement.prototype.getContext.call(other, '2d'),
          () => g.OffscreenCanvas.prototype.getContext.call(other, '2d'), () => g.Path2D.prototype.lineTo.call(other, 1, 1), () => g.CanvasGradient.prototype.addColorStop.call(other, 0, 'red'),
          () => new g.OffscreenCanvas(1, 1).getContext('2d').drawImage(other, 0, 0)].map((f) => { try { return 'ran: ' + f(); } catch (e) { return e.name; } }))";
    let mut w = World::new();
    w.host.web_scripts.insert("https://other.example/frame.html".into(), ("<script>parent.leaked = document.createElement('canvas');</script>".into(), false));
    w.call("__lily_load", &page_with_frames("https://page.example/top.html"));
    w.call("__lily_run", "");
    let (realms, _) = realms_and_bytes(&w);
    let r = settle(
        &w,
        &format!(
            "const leak = \"<script>parent.leaked = document.createElement('canvas');</\" + 'script>', out = [];
             for (const [name, value] of [['src', 'https://other.example/frame.html'], ['sandboxed', leak], ['src', 'data:text/html,' + leak]]) {{
               const f = document.createElement('iframe'); if (name === 'sandboxed') {{ f.setAttribute('sandbox', 'allow-scripts'); f.srcdoc = value; }} else f.src = value;
               document.body.appendChild(f); await new Promise((ok) => setTimeout(ok, 20));
               const read = {NAMES}.map((k) => {{ try {{ return typeof f.contentWindow[k]; }} catch (e) {{ return e.name; }} }});
               const own = document.createElement('iframe'); document.body.appendChild(own);
               const calls = [{CALLS}(globalThis, f.contentWindow), {CALLS}(own.contentWindow, f.contentWindow)]; own.remove();
               out.push([f.contentDocument, ...new Set(read), ...new Set(calls.map(String))].join(' '));
             }}
             return [...out, typeof leaked].join('|');"
        ),
    );
    assert_eq!(r, format!("\" SecurityError {REFUSED}| SecurityError {REFUSED}| SecurityError {REFUSED}|undefined\""));
    assert!(gone_or_same(&w, realms), "no realm for any of them, the page's own three iframes' let go");
    // The iframe's world, the page around it of another origin.
    let w = World::new();
    w.call("__lily_load", &page_with_frames("https://other.example/frame.html").replacen('{', r#"{"frame":true,"crossOrigin":true,"#, 1));
    w.call("__lily_run", "");
    assert_eq!(w.eval(&format!("[...new Set({NAMES}.map((k) => {{ try {{ return typeof parent[k]; }} catch (e) {{ return e.name; }} }}))].join()")), "SecurityError");
    assert_eq!(w.eval(&format!("{CALLS}(globalThis, parent).join()")), REFUSED);
}

/// Whether the world is back to `realms` realms within a few collections.
fn gone_or_same(w: &World, realms: f64) -> bool {
    (0..12).any(|_| {
        unsafe {
            lfjs_trim(w.js);
            lfjs_run_jobs(w.js);
        }
        w.call("__lily_mutations", "");
        realms_and_bytes(w).0 == realms
    })
}

/// How many passes (a collection, the jobs it queued, the host's end of a call: `reclaim.rs`) until the page's WeakRef
/// `gone` answers nothing; none within `most`.
fn gone_within(w: &World, most: usize) -> Option<usize> {
    (1..=most).find(|_| {
        unsafe {
            lfjs_trim(w.js);
            lfjs_run_jobs(w.js);
        }
        w.call("__lily_mutations", "");
        w.eval("String(gone.deref() === undefined)") == "true"
    })
}

/// An iframe whose canvas functions the page used, and whose canvases and bitmaps it drew, is freed with its realm once it
/// is removed and the page let go of it, under both engines and within a few collections (the page's WeakRef to one of
/// its built-ins says so): what its functions make for an object of the page's is of the page's realm. Each way on a page
/// of its own; `x` is the page's context.
#[test]
fn a_removed_iframe_that_shared_canvases_is_freed() {
    let ways = [
        ("nothing", ""),
        ("its getContext, on the page's canvas", "child.HTMLCanvasElement.prototype.getContext.call(cv, '2d');"),
        ("its drawing", "its.fillRect.call(x, 0, 0, 1, 1); its.clearRect.call(x, 0, 0, 1, 1);"),
        ("its transforms", "its.scale.call(x, 2, 2); its.rotate.call(x, 1); its.setTransform.call(x, 1, 0, 0, 1, 0, 0);"),
        ("its state", "its.save.call(x); its.setLineDash.call(x, [1, 2]); set(its, 'font').call(x, '12px serif'); set(its, 'fillStyle').call(x, 'red');"),
        ("its paths", "its.beginPath.call(x); its.moveTo.call(x, 0, 0); its.lineTo.call(x, 3, 3); its.fill.call(x);"),
        ("its reset", "its.reset.call(x);"),
        ("its bitmaps", "its.drawImage.call(x, await child.createImageBitmap(new child.ImageData(1, 1)), 0, 0); x.drawImage(await createImageBitmap(new child.ImageData(1, 1)), 0, 0);"),
        ("its patterns and gradients", "globalThis.kept = [its.createPattern.call(x, await child.createImageBitmap(new child.ImageData(1, 1)), 'repeat'), its.createLinearGradient.call(x, 0, 0, 1, 1)];
           child.CanvasGradient.prototype.addColorStop.call(kept[1], 0, 'red');"),
        ("its Path2D", "globalThis.kept = new Path2D(); child.Path2D.prototype.lineTo.call(kept, 1, 1); child.Path2D.prototype.addPath.call(kept, new child.Path2D('M0 0L1 1'));"),
        ("its OffscreenCanvas", "globalThis.kept = new OffscreenCanvas(2, 2); const o = child.OffscreenCanvas.prototype; o.getContext.call(kept, '2d').fillRect(0, 0, 1, 1);
           set(o, 'width').call(kept, 3); o.transferToImageBitmap.call(kept);"),
        ("its reading", "const c = child.HTMLCanvasElement.prototype; set(c, 'width').call(cv, 5); c.toDataURL.call(cv); its.getImageData.call(x, 0, 0, 1, 1);"),
        ("its canvas", "const c = child.document.createElement('canvas'), y = c.getContext('2d'); y.fillRect(0, 0, 4, 4); x.drawImage(c, 0, 0); y.drawImage(cv, 0, 0);
           y.fillStyle = x.createPattern(cv, 'repeat'); await createImageBitmap(c);"),
        ("the page's functions, on its canvas", "const y = HTMLCanvasElement.prototype.getContext.call(child.document.createElement('canvas'), '2d'), mine = CanvasRenderingContext2D.prototype;
           mine.save.call(y); mine.scale.call(y, 2, 2); mine.moveTo.call(y, 0, 0); mine.lineTo.call(y, 1, 1); mine.fillRect.call(y, 0, 0, 1, 1); mine.getImageData.call(y, 0, 0, 1, 1);
           set(mine, 'fillStyle').call(y, mine.createLinearGradient.call(y, 0, 0, 1, 1)); mine.drawImage.call(x, y.canvas, 0, 0);"),
        ("its Path2D, given as a style (it is none)", "x.fillStyle = new child.Path2D('M0 0L1 1'); x.fill(new child.Path2D('M0 0L1 1'));"),
    ];
    let mut kept = Vec::new();
    for (way, step) in ways {
        let w = World::new();
        w.call("__lily_load", &page_with_frames("file:///site/page.html"));
        w.call("__lily_run", "");
        let r = settle(
            &w,
            &format!(
                "const f = document.createElement('iframe'); document.body.appendChild(f); const child = f.contentWindow;
                 const cv = document.getElementById('cv'), x = cv.getContext('2d'), its = child.CanvasRenderingContext2D.prototype;
                 const set = (o, k) => Object.getOwnPropertyDescriptor(o, k).set; {step}
                 globalThis.gone = new WeakRef(child.Array); f.remove(); return gone.deref() !== undefined;"
            ),
        );
        assert_eq!(r, "true", "{way}");
        if gone_within(&w, 12).is_none() {
            kept.push(way);
        }
    }
    assert!(kept.is_empty(), "the iframe's realm is still kept by {kept:?}");
}

/// A gradient or a pattern of a removed iframe's is still the page's style, and `fillStyle` gives it back as it was set:
/// it keeps its realm, as the page can reach it, until another style takes its place. Then both go.
#[test]
fn a_style_of_a_removed_iframe_keeps_it_only_while_it_is_set() {
    for made in ["y.createLinearGradient(0, 0, 0, 2)", "y.createPattern(y.canvas, 'repeat')"] {
        let w = World::new();
        w.call("__lily_load", &page_with_frames("file:///site/page.html"));
        w.call("__lily_run", "");
        let r = settle(
            &w,
            &format!(
                "const f = document.createElement('iframe'); document.body.appendChild(f); const child = f.contentWindow;
                 const x = document.getElementById('cv').getContext('2d'), y = child.document.createElement('canvas').getContext('2d');
                 y.fillStyle = '#00ff00'; y.fillRect(0, 0, 300, 150); const style = {made};
                 if (style.addColorStop) {{ style.addColorStop(0, '#00ff00'); style.addColorStop(1, '#00ff00'); }}
                 x.fillStyle = style; globalThis.gone = new WeakRef(child.Array); f.remove(); return x.fillStyle === style;"
            ),
        );
        assert_eq!(r, "true", "{made}");
        assert_eq!(gone_within(&w, 4), None, "{made}: the page can still reach it");
        assert_eq!(w.eval("{ const x = document.getElementById('cv').getContext('2d'); x.fillRect(0, 0, 1, 1); x.getImageData(0, 0, 1, 1).data.join() }"), "0,255,0,255", "{made}");
        w.eval("document.getElementById('cv').getContext('2d').fillStyle = 'red'; 0");
        assert!(gone_within(&w, 12).is_some(), "{made}: kept once another style took its place");
    }
}

/// What an iframe's functions do to the page's objects is what the page's own do: the results are the page's (its
/// ImageData, its pattern, whose pixels outlive the iframe), and the functions keep their names and lengths.
#[test]
fn an_iframes_functions_change_the_pages_canvas_as_its_own() {
    let w = World::new();
    w.call("__lily_load", &page_with_frames("file:///site/page.html"));
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const f = document.createElement('iframe'); document.body.appendChild(f); const child = f.contentWindow;
         const its = child.CanvasRenderingContext2D.prototype, x = document.getElementById('cv').getContext('2d');
         const set = (o, k) => Object.getOwnPropertyDescriptor(o, k).set;
         set(its, 'fillStyle').call(x, '#0000ff'); its.translate.call(x, 1, 0); its.fillRect.call(x, 0, 0, 1, 1); its.resetTransform.call(x);
         const read = its.getImageData.call(x, 0, 0, 2, 1);
         const src = new child.OffscreenCanvas(1, 1), s = src.getContext('2d'); s.fillStyle = '#00ff00'; s.fillRect(0, 0, 1, 1);
         globalThis.kept = its.createPattern.call(x, src, 'repeat');
         f.remove(); x.fillStyle = kept; x.fillRect(0, 0, 1, 1);
         const o = new OffscreenCanvas(1, 1), p = new Path2D(); child.Path2D.prototype.rect.call(p, 0, 0, 1, 1);
         return [read instanceof ImageData, read.data.join(' '), x.fillStyle === kept, kept instanceof CanvasPattern, x.getImageData(0, 0, 1, 1).data.join(' '),
           child.OffscreenCanvas.prototype.getContext.call(o, '2d') === o.getContext('2d'), o.getContext('2d') instanceof OffscreenCanvasRenderingContext2D,
           its.fillRect.name, its.fillRect.length, its.arc.length === CanvasRenderingContext2D.prototype.arc.length, set(its, 'fillStyle').length].join();",
    );
    assert_eq!(r, r#""true,0 0 0 0 0 0 255 255,true,true,0 255 0 255,true,true,fillRect,4,true,1""#);
}

#[test]
fn canvas_sizes_are_bounded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let t = std::time::Instant::now();
    let out = w.eval(
        "var c = document.createElement('canvas'); c.width = 32000; c.height = 32000;
         var x = c.getContext('2d'); x.fillRect(0, 0, 10, 10);
         var errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         var big = new OffscreenCanvas(1e9, 1e9); big.getContext('2d').fillRect(0, 0, 1, 1);
         [c.toDataURL(), c.toDataURL('image/jpeg'), Array.from(x.getImageData(0, 0, 2, 1).data).join(','), errors(() => x.getImageData(0, 0, 100000, 100000)),
          errors(() => x.putImageData(new ImageData(2, 2), 2147483647, 2147483647)), errors(() => x.drawImage(c, 0, 0)),
          (c.width = 4294967295, c.width), (c.width = 40000, c.toDataURL()), errors(() => x.createImageData(70000, 70000)),
          errors(() => new OffscreenCanvas(-1, 1)), errors(() => new OffscreenCanvas(Infinity, 1))].join('|')",
    );
    assert_eq!(out, "data:,|data:,|0,0,0,0,0,0,0,0|RangeError|none|none|300|data:,|RangeError|TypeError|TypeError");
    let r = settle(&w, "try { await new OffscreenCanvas(1e9, 1e9).convertToBlob(); return 'none'; } catch (e) { return e.name; }");
    assert_eq!(r, r#""EncodingError""#);
    assert!(t.elapsed().as_secs_f64() < 5.0, "a giant canvas allocates nothing ({:?})", t.elapsed());
}

/// A canvas drawn into is given to the host as its pixels are, after a line ('canvas.rgba': host id, width, height),
/// never in base64: a canvas the size of a sign-in challenge's (1040 x 1140), drawn each frame, spent most of the frame
/// making, copying and reading back some 6 MB of base64 text (half of FrogLight's main thread in base64_decode alone).
/// Every byte arrives as it is, those of 128 and more too (made text, each would be two). A host that does not take them
/// so (an older one: no answer) is given them in base64 from then on, and the canvas shows all the same.
#[test]
fn a_canvas_reaches_the_host_as_its_bytes() {
    let mut w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let draw = |w: &World, r: u8| {
        w.eval(&format!(
            "{{ const x = document.getElementById('cv').getContext('2d');
               x.fillStyle = 'rgb({r}, 129, 255)'; x.fillRect(0, 0, 4, 2); x.fillStyle = 'rgb(1, 2, 3)'; x.fillRect(1, 0, 1, 1); }} 0"
        ));
        w.call("__lily_mutations", "");
        let mut want = [r, 129, 255, 255].repeat(8);
        want[4..8].copy_from_slice(&[1, 2, 3, 255]);
        want
    };
    let want = draw(&w, 200);
    assert_eq!(w.host.canvases, vec![ShownCanvas { op: "canvas.rgba", id: 20, w: 4, h: 2, rgba: want }]);
    assert!(!w.host.ops.iter().any(|o| o == "canvas"), "no base64: {:?}", w.host.ops);
    // An older host: nothing answered to 'canvas.rgba', then base64 for good.
    w.host.refuse_canvas_bytes = true;
    w.host.canvases.clear();
    let want = draw(&w, 150);
    assert_eq!(w.host.canvases, vec![ShownCanvas { op: "canvas", id: 20, w: 4, h: 2, rgba: want }]);
    w.host.ops.clear();
    let want = draw(&w, 140);
    assert_eq!(w.host.canvases.last(), Some(&ShownCanvas { op: "canvas", id: 20, w: 4, h: 2, rgba: want }));
    assert!(!w.host.ops.iter().any(|o| o == "canvas.rgba"), "not asked again: {:?}", w.host.ops);
}

/// A canvas taken out of the page is told gone (the host kept its pixels and its texture for as long as the page), one
/// only moved is not; put back, or drawn while out of the page, it is given again with what it has (it stayed empty).
#[test]
fn a_canvas_out_of_the_page_is_given_back_and_shown_again_when_put_in() {
    let mut w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let turn = |w: &mut World, code: &str| {
        w.eval(&format!("{{ {code} }} 0"));
        w.call("__lily_mutations", "");
        let shown: Vec<(u32, u8)> = w.host.canvases.drain(..).map(|c| (c.id, c.rgba[0])).collect();
        (shown, std::mem::take(&mut w.host.canvases_gone))
    };
    let gone = || vec!["20".to_string()];
    let drawn = |red: u8| format!("const x = document.getElementById('cv').getContext('2d'); x.fillStyle = 'rgb({red}, 0, 0)'; x.fillRect(0, 0, 4, 2);");
    assert_eq!(turn(&mut w, &drawn(200)), (vec![(20, 200)], vec![]));
    assert_eq!(turn(&mut w, "window.cv = document.getElementById('cv'); document.body.append(cv);"), (vec![], vec![]), "moved");
    assert_eq!(turn(&mut w, "cv.remove();"), (vec![], gone()));
    assert_eq!(turn(&mut w, ""), (vec![], vec![]), "told once");
    assert_eq!(turn(&mut w, "document.body.append(cv);"), (vec![(20, 200)], vec![]), "put back");
    assert_eq!(turn(&mut w, "const d = document.createElement('div'); d.append(cv); document.body.append(d); d.remove();"), (vec![], gone()), "with what holds it");
    assert_eq!(turn(&mut w, "const x = cv.getContext('2d'); x.fillStyle = 'rgb(9, 0, 0)'; x.fillRect(0, 0, 4, 2);"), (vec![], vec![]), "drawn while out");
    assert_eq!(turn(&mut w, "document.body.append(cv);"), (vec![(20, 9)], vec![]), "shown once put in");
    // One never drawn on has nothing to give.
    assert_eq!(turn(&mut w, "document.body.append(document.createElement('canvas'));"), (vec![], vec![]));
}

#[test]
fn an_offscreen_canvas_draws_from_a_worker_into_its_placeholder() {
    let w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const c = document.getElementById('cv');
         const o = c.transferControlToOffscreen();
         const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         const before = [errors(() => c.getContext('2d')), errors(() => { c.width = 5; }), errors(() => c.transferControlToOffscreen()), errors(() => structuredClone(o))];
         const code = `onmessage = (e) => { const o = e.data; const x = o.getContext('2d'); x.fillStyle = '#0000ff'; x.fillRect(0, 0, 4, 2);
           o.convertToBlob().then((b) => postMessage([o instanceof OffscreenCanvas, o.width, o.height, b.type, typeof ImageData, typeof createImageBitmap])); };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const got = await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(o, [o]); });
         const after = [o.width, errors(() => o.getContext('2d')), errors(() => worker.postMessage(o, [o]))];
         return [before, got, after, c.toDataURL()];",
    );
    let v: Vec<&str> = r.splitn(2, ",\"data:").collect();
    assert_eq!(
        v[0],
        r#"[["InvalidStateError","InvalidStateError","InvalidStateError","DataCloneError"],[true,4,2,"image/png","function","function"],[0,"InvalidStateError","DataCloneError"]"#
    );
    // The placeholder serializes what the worker drew, and the host was given it to show (canvas host id 20).
    let url = format!("data:{}", v[1].trim_end_matches("\"]"));
    let (_, _, px) = png_of(&url);
    assert_eq!(&px[..4], &[0, 0, 255, 255]);
    w.call("__lily_mutations", "");
    let shown = w.host.canvases.iter().rev().find(|c| c.id == 20).expect("the host shows the placeholder");
    assert_eq!((shown.w, shown.h), (4, 2));
    assert_eq!(&shown.rgba[..4], &[0, 0, 255, 255]);
}

#[test]
fn image_bitmaps_are_made_drawn_and_closed() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = settle(
        &w,
        "const o = new OffscreenCanvas(3, 3); const x = o.getContext('2d'); x.fillStyle = '#ff0000'; x.fillRect(0, 0, 3, 3);
         const b = o.transferToImageBitmap();
         const after = Array.from(x.getImageData(0, 0, 1, 1).data);
         const c = document.createElement('canvas'); c.width = 3; c.height = 3; const cx = c.getContext('2d'); cx.drawImage(b, 0, 0);
         const drawn = Array.from(cx.getImageData(1, 1, 1, 1).data);
         const crop = await createImageBitmap(c, 1, 1, 2, 2);
         const scaled = await createImageBitmap(new ImageData(new Uint8ClampedArray([1, 2, 3, 4]), 1), { resizeWidth: 3, resizeHeight: 2 });
         const copy = structuredClone(scaled);
         b.close();
         const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         let blob; try { await createImageBitmap(new Blob(['x'])); blob = 'none'; } catch (e) { blob = e.name; }
         let empty; try { await createImageBitmap(c, 0, 0, 0, 1); empty = 'none'; } catch (e) { empty = e.name; }
         return [b.width, after, drawn, crop.width, crop.height, scaled.width, scaled.height, copy.width, errors(() => cx.drawImage(b, 0, 0)), blob, empty];",
    );
    assert_eq!(r, r#"[0,[0,0,0,0],[255,0,0,255],2,2,3,2,3,"InvalidStateError","InvalidStateError","RangeError"]"#);
}

#[test]
fn draw_image_and_fills_follow_the_transform() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var s = document.createElement('canvas'); s.width = 2; s.height = 2; var sx = s.getContext('2d');
         sx.fillStyle = '#ff0000'; sx.fillRect(0, 0, 1, 1); sx.fillStyle = '#00ff00'; sx.fillRect(1, 0, 1, 1);
         sx.fillStyle = '#0000ff'; sx.fillRect(0, 1, 1, 1); sx.fillStyle = '#ffffff'; sx.fillRect(1, 1, 1, 1);
         var c = document.createElement('canvas'); c.width = 4; c.height = 4; var x = c.getContext('2d');
         x.translate(4, 0); x.rotate(Math.PI / 2); x.drawImage(s, 0, 0, 4, 4);
         var at = (px, py) => Array.from(x.getImageData(px, py, 1, 1).data).slice(0, 3).join(',');
         var r = [at(0, 0), at(3, 0), at(3, 3), at(0, 3)];
         x.resetTransform(); x.clearRect(0, 0, 4, 4); x.scale(2, 2); x.fillStyle = '#123456'; x.fillRect(0.5, 0.5, 1, 1);
         r.push(at(0, 0), at(1, 1), at(2, 2), at(3, 3));
         var o = document.createElement('canvas').getContext('2d', { alpha: false });
         r.push(Array.from(o.getImageData(0, 0, 1, 1).data).join(','), o.getContextAttributes().alpha);
         r.join('|')",
    );
    // Rotated a quarter turn clockwise about the top-left corner, then moved right: red top-right, green bottom-right...
    assert_eq!(out, "0,0,255|255,0,0|0,255,0|255,255,255|0,0,0|18,52,86|18,52,86|0,0,0|0,0,0,255|false");
}

/// The taint goes with the pixels: an ImageBitmap taken from a tainted OffscreenCanvas (transferToImageBitmap), or one
/// cloned from a tainted ImageBitmap (structuredClone, a worker's postMessage, transferred or not), taints what it is
/// drawn into (Q8 and Q9 of the audit's mutants).
#[test]
fn an_image_bitmap_carries_the_taint_of_its_source() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const img = await new Promise((r) => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(i); i.src = 'https://elsewhere.example/a.png'; });
         const read = (bitmap) => { const c = document.createElement('canvas'); c.width = 2; c.height = 2; c.getContext('2d').drawImage(bitmap, 0, 0);
           try { c.getContext('2d').getImageData(0, 0, 1, 1); return 'read'; } catch (e) { return e.name; } };
         const o = new OffscreenCanvas(2, 2); o.getContext('2d').drawImage(img, 0, 0);
         const taken = o.transferToImageBitmap();
         const clean = new OffscreenCanvas(2, 2); clean.getContext('2d').fillRect(0, 0, 1, 1);
         const r = [read(taken), read(structuredClone(taken)), read(clean.transferToImageBitmap())];
         const code = `onmessage = (e) => { const c = new OffscreenCanvas(2, 2); const x = c.getContext('2d'); x.drawImage(e.data, 0, 0);
           try { x.getImageData(0, 0, 1, 1); postMessage('read'); } catch (err) { postMessage(err.name); } };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const ask = (bitmap, transfer) => new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(bitmap, transfer ? [bitmap] : []); });
         r.push(await ask(taken, false), await ask(await createImageBitmap(taken), true));
         return r;",
    );
    assert_eq!(r, r#"["SecurityError","SecurityError","read","SecurityError","SecurityError"]"#);
}

/// E7 of the audit of lily/wasm-canvas: what a worker is given of the canvas's (an OffscreenCanvas transferred, an
/// ImageBitmap and an ImageData cloned) and, under V8, a WebAssembly.Module are objects of the worker's own realm, made
/// by its bridge of what was copied natively: no constructor of theirs leads to the page's global, no `__lily_*` is on
/// the worker's (`__lily_wasm_adopt` is gone), and the page's placeholder still shows what the worker draws.
#[test]
fn what_a_worker_is_given_of_the_canvas_and_of_webassembly_is_its_own() {
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let module = if cfg!(feature = "v8") { format!("await WebAssembly.compile({})", js_bytes(ADD_MODULE)) } else { "null".to_string() };
    let r = settle(
        &w,
        &format!(
            "globalThis.pageSecret = 'the page global';
             const c = document.getElementById('cv');
             const o = c.transferControlToOffscreen();
             const src = new OffscreenCanvas(2, 1); const sx = src.getContext('2d'); sx.fillStyle = '#00ff00'; sx.fillRect(0, 0, 2, 1);
             const bitmap = src.transferToImageBitmap();
             const data = new ImageData(new Uint8ClampedArray([1, 2, 3, 4]), 1);
             const module = {module};
             const code = `
               const reach = (x) => {{ try {{ const g = x.constructor.constructor('return globalThis')(); return g === self ? 'self' : typeof g.pageSecret; }} catch (e) {{ return e.name; }} }};
               const lily = Object.getOwnPropertyNames(self).filter((k) => k.startsWith('__lily') || k === '__dom');
               onmessage = (e) => {{
                 const [o, b, d, m] = e.data;
                 const x = o.getContext('2d'); x.drawImage(b, 0, 0); x.fillStyle = '#0000ff'; x.fillRect(2, 0, 2, 2);
                 postMessage([lily.length, typeof __lily_wasm_adopt, Object.getPrototypeOf(o) === OffscreenCanvas.prototype,
                   Object.getPrototypeOf(b) === ImageBitmap.prototype, Object.getPrototypeOf(d) === ImageData.prototype,
                   reach(o), reach(b), reach(d), reach(OffscreenCanvas), reach(createImageBitmap), [...d.data].join(' '), b.width,
                   m === null ? 'none' : [Object.getPrototypeOf(m) === WebAssembly.Module.prototype, reach(m), new WebAssembly.Instance(m).exports.add(2, 3)].join(' ')]);
               }};`;
             const worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
             const got = await new Promise((resolve) => {{ worker.onmessage = (e) => resolve(e.data); worker.postMessage([o, bitmap, data, module], [o]); }});
             const px = (x, y) => {{ const k = document.createElement('canvas'); k.width = 4; k.height = 2; const kx = k.getContext('2d'); kx.drawImage(c, 0, 0);
               return [...kx.getImageData(x, y, 1, 1).data].join(' '); }};
             return [got, bitmap.width, o.width, px(0, 0), px(3, 1)];"
        ),
    );
    let wasm = if cfg!(feature = "v8") { "true self 5" } else { "none" };
    assert_eq!(r, format!(r#"[[0,"undefined",true,true,true,"self","self","self","self","self","1 2 3 4",2,"{wasm}"],2,0,"0 255 0 255","0 0 255 255"]"#));
    // The host was given the worker's frame to show in the placeholder (host id 20).
    w.call("__lily_mutations", "");
    let shown = w.host.canvases.iter().rev().find(|c| c.id == 20).expect("the host shows the placeholder");
    assert_eq!(&shown.rgba[..4], &[0, 255, 0, 255]);
}

/// The placeholder of an OffscreenCanvas drawn in a worker takes the taint of what the worker drew: the flag comes with
/// the frame from the worker's bridge, and the page cannot read the placeholder back once a frame was tainted.
#[test]
fn a_placeholder_is_tainted_by_what_its_worker_drew() {
    let w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const img = await new Promise((r) => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(i); i.src = 'https://elsewhere.example/a.png'; });
         const t = document.createElement('canvas'); t.width = 1; t.height = 1; t.getContext('2d').drawImage(img, 0, 0);
         const tainted = await createImageBitmap(t);
         const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         const c = document.getElementById('cv');
         const o = c.transferControlToOffscreen();
         const code = `onmessage = (e) => { const [o, b] = e.data; const x = o.getContext('2d'); x.fillRect(0, 0, 1, 1); postMessage('clean');
           onmessage = () => { x.drawImage(b, 0, 0); postMessage('tainted'); }; };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const say = (m, t) => new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(m, t); });
         await say([o, tainted], [o]);
         const before = errors(() => c.toDataURL());
         await say('draw');
         return [before, errors(() => c.toDataURL()), errors(() => c.toBlob(() => {}))];",
    );
    assert_eq!(r, r#"["none","SecurityError","SecurityError"]"#);
}

/// The canvas's bounds hold by themselves in a world without a memory limit (where no refused allocation stands in for
/// them: Q11 to Q13 of the audit's mutants): 32768 a side and 2^28 pixels give no bitmap, an ImageData past them is a
/// RangeError, nothing of that size is made.
#[test]
fn canvas_bounds_hold_in_a_world_without_a_memory_limit() {
    let w = World::with_memory(0);
    w.call("__lily_load", PAGE);
    let t = std::time::Instant::now();
    let out = w.eval(
        "var errors = (f) => { try { f(); return 'made'; } catch (e) { return e.name; } };
         var pixel = (x) => Array.from(x.getImageData(0, 0, 1, 1).data).join('');
         var wide = document.createElement('canvas'); wide.width = 32768; wide.height = 1; var a = wide.getContext('2d'); a.fillRect(0, 0, 1, 1);
         var big = document.createElement('canvas'); big.width = 16385; big.height = 16385; var b = big.getContext('2d'); b.fillRect(0, 0, 1, 1);
         var edge = document.createElement('canvas'); edge.width = 32767; edge.height = 1; var e = edge.getContext('2d'); e.fillRect(0, 0, 1, 1);
         [wide.toDataURL(), pixel(a), big.toDataURL(), pixel(b), pixel(e), edge.toDataURL().slice(0, 22),
          errors(() => new ImageData(16385, 16385)), errors(() => b.createImageData(16385, 16385)), errors(() => b.getImageData(0, 0, 16385, 16385)),
          errors(() => new ImageData(new Uint8ClampedArray(4), 1, 1))].join('|')",
    );
    assert_eq!(out, "data:,|0000|data:,|0000|000255|data:image/png;base64,|RangeError|RangeError|RangeError|made");
    assert!(t.elapsed().as_secs_f64() < 5.0, "{:?}", t.elapsed());
    assert!(unsafe { lfjs_memory_used(w.js) } < 64 << 20, "{}", unsafe { lfjs_memory_used(w.js) });
}

/// The pixels and the taint stay out of the page's reach: no global holds a canvas's context in a WeakMap or a Map
/// (Q18 of the audit's mutants), and the context has no property of its own.
#[test]
fn no_global_holds_a_canvas_bitmap() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var c = document.createElement('canvas'); var x = c.getContext('2d'); x.fillRect(0, 0, 1, 1);
         var found = [];
         for (const k of Object.getOwnPropertyNames(globalThis)) {
           const d = Object.getOwnPropertyDescriptor(globalThis, k);
           const v = d && d.value;
           try { if ((v instanceof WeakMap || v instanceof Map) && (v.has(x) || v.has(c))) found.push(k); } catch {}
           try { if (v instanceof Set && (v.has(x) || v.has(c))) found.push(k); } catch {}
         }
         [found.join(' ') || 'none', Object.getOwnPropertyNames(x).length, Object.getOwnPropertySymbols(x).length].join()",
    );
    assert_eq!(out, "none,0,0");
}

// ---- WebAssembly. ----

/// (i32, i32) -> i32 `add`, a memory of one page `mem`, a mutable i32 global `g` = 42.
const ADD_MODULE: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // header
    0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f, // type (i32, i32) -> i32
    0x03, 0x02, 0x01, 0x00, // function 0 of type 0
    0x05, 0x03, 0x01, 0x00, 0x01, // memory: 1 page, no maximum
    0x06, 0x06, 0x01, 0x7f, 0x01, 0x41, 0x2a, 0x0b, // global mut i32 = 42
    0x07, 0x11, 0x03, 0x03, b'a', b'd', b'd', 0x00, 0x00, 0x03, b'm', b'e', b'm', 0x02, 0x00, 0x01, b'g', 0x03, 0x00, // exports
    0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b, // add: local.get 0, local.get 1, i32.add
];
/// `spin`: an endless loop.
#[cfg(feature = "v8")]
const SPIN_MODULE: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00, 0x00, 0x03, 0x02, 0x01, 0x00, 0x07, 0x08, 0x01, 0x04, b's',
    b'p', b'i', b'n', 0x00, 0x00, 0x0a, 0x09, 0x01, 0x07, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b,
];
/// `grow(n)`: memory.grow of its own memory (1 page, no maximum), exported as `mem`.
#[cfg(feature = "v8")]
const GROW_MODULE: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x06, 0x01, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x03, 0x02, 0x01, 0x00, 0x05, 0x03, 0x01,
    0x00, 0x01, 0x07, 0x0e, 0x02, 0x04, b'g', b'r', b'o', b'w', 0x00, 0x00, 0x03, b'm', b'e', b'm', 0x02, 0x00, 0x0a, 0x08, 0x01, 0x06, 0x00,
    0x20, 0x00, 0x40, 0x00, 0x0b,
];

fn js_bytes(bytes: &[u8]) -> String {
    format!("new Uint8Array([{}])", bytes.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","))
}

#[cfg(not(feature = "v8"))]
#[test]
fn webassembly_is_absent_without_v8_and_says_which_bridge_has_it() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let out = w.eval(&format!(
        "[typeof WebAssembly, 'WebAssembly' in globalThis, (() => {{ try {{ WebAssembly.instantiate({}); }} catch (e) {{ return e.name + ': ' + e.message; }} }})()].join('|')",
        js_bytes(ADD_MODULE)
    ));
    let v: Vec<&str> = out.split('|').collect();
    assert_eq!(&v[..2], &["undefined", "false"]);
    assert!(v[2].starts_with("ReferenceError: "), "{}", v[2]);
    assert!(v[2].contains("WebAssembly") && v[2].contains("is not defined") && v[2].contains("V8") && v[2].contains("FROG_JSBRIDGE"), "{}", v[2]);
    // In a worker too.
    let r = settle(
        &w,
        "const code = `try { WebAssembly.compile(new Uint8Array(8)); postMessage('none'); } catch (e) { postMessage(e.name + ': ' + e.message); }`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         return await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); });",
    );
    assert!(r.contains("ReferenceError") && r.contains("V8"), "{r}");
}

#[cfg(feature = "v8")]
#[test]
fn webassembly_compiles_instantiates_and_streams_with_the_bridges_response() {
    // (a world of 256 MB: each instance of a module without a maximum reserves half of what is left)
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let bytes = js_bytes(ADD_MODULE);
    let base64 = crate::image::base64(ADD_MODULE);
    let r = settle(
        &w,
        &format!(
            "const bytes = {bytes};
             const m = await WebAssembly.compile(bytes);
             const {{ instance }} = await WebAssembly.instantiate(bytes);
             const i2 = await WebAssembly.instantiate(m);
             const sync = new WebAssembly.Instance(new WebAssembly.Module(bytes));
             const r = [instance.exports.add(2, 3), i2.exports.add(40, 2), sync.exports.g.value, instance.exports.mem.buffer.byteLength,
               m instanceof WebAssembly.Module, m.constructor === WebAssembly.Module, WebAssembly.Module.exports(m).map((e) => e.name + ':' + e.kind).join(' '),
               WebAssembly.validate(bytes), WebAssembly.validate(new Uint8Array([0, 1, 2])), WebAssembly.Module.name, WebAssembly.Memory.length,
               WebAssembly.Instance.length, typeof WebAssembly.Suspending];
             const mem = new WebAssembly.Memory({{ initial: 1, maximum: 4 }}); mem.grow(1); r.push(mem.buffer.byteLength, mem instanceof WebAssembly.Memory);
             const table = new WebAssembly.Table({{ initial: 2, element: 'anyfunc' }}); table.set(0, instance.exports.add); r.push(table.length, table.get(0)(1, 1));
             const g = new WebAssembly.Global({{ value: 'i32', mutable: true }}, 7); g.value = 9; r.push(g.value);
             const typed = (type) => new Response(bytes, {{ headers: {{ 'content-type': type }} }});
             const s1 = await WebAssembly.instantiateStreaming(typed('application/wasm')); r.push(s1.instance.exports.add(1, 2));
             const s2 = await WebAssembly.compileStreaming(Promise.resolve(typed(' Application/WASM\\t'))); r.push(s2 instanceof WebAssembly.Module);
             const fetched = await WebAssembly.instantiateStreaming(fetch('data:application/wasm;base64,{base64}')); r.push(fetched.instance.exports.add(5, 5));
             const used = typed('application/wasm'); await used.arrayBuffer();
             for (const bad of [typed('application/octet-stream'), typed('application/wasm; charset=x'), new Response(bytes, {{ status: 404, headers: {{ 'content-type': 'application/wasm' }} }}), bytes, used,
               fetch('data:application/octet-stream;base64,{base64}')]) {{
               try {{ await WebAssembly.compileStreaming(bad); r.push('ok'); }} catch (e) {{ r.push(e.name + ': ' + e.message); }}
             }}
             // Errors of the right kinds, as rejections.
             for (const f of [() => WebAssembly.compile(new Uint8Array([0, 97, 115, 109, 2, 0, 0, 0])), () => WebAssembly.instantiate(new Uint8Array(3)),
               () => WebAssembly.instantiate(m, 5), () => new Promise((ok, no) => {{ try {{ new WebAssembly.Module(); }} catch (e) {{ no(e); }} }})]) {{
               try {{ await f(); r.push('ok'); }} catch (e) {{ r.push(e.name); }}
             }}
             const clone = structuredClone(m); r.push(clone instanceof WebAssembly.Module, clone !== m, new WebAssembly.Instance(clone).exports.add(3, 4));
             return r;"
        ),
    );
    assert_eq!(
        r,
        concat!(
            r#"[5,42,42,65536,true,true,"add:function mem:memory g:global",true,false,"Module",1,1,"undefined",131072,true,2,2,9,3,true,10,"#,
            r#""TypeError: WebAssembly.compileStreaming(): Incorrect response MIME type. Expected 'application/wasm'.","#,
            r#""TypeError: WebAssembly.compileStreaming(): Incorrect response MIME type. Expected 'application/wasm'.","#,
            r#""TypeError: WebAssembly.compileStreaming(): HTTP status code is not ok","#,
            r#""TypeError: WebAssembly.compileStreaming(): Argument 0 must be provided and must be a Response","#,
            r#""TypeError: WebAssembly.compileStreaming(): Response body is already used","#,
            r#""TypeError: WebAssembly.compileStreaming(): Incorrect response MIME type. Expected 'application/wasm'.","#,
            r#""CompileError","CompileError","TypeError","TypeError",true,true,7]"#
        )
    );
}

#[cfg(feature = "v8")]
#[test]
fn webassembly_runs_in_a_worker_and_a_module_passes_to_it() {
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        &format!(
            "const bytes = {};
             const m = await WebAssembly.compile(bytes);
             const code = `onmessage = async (e) => {{
                 const {{ instance }} = await WebAssembly.instantiate(e.data.bytes);
                 const via = new WebAssembly.Instance(e.data.module);
                 postMessage([instance.exports.add(20, 22), via.exports.add(1, 1), e.data.module instanceof WebAssembly.Module, typeof WebAssembly.instantiateStreaming,
                   WebAssembly.Module === globalThis.WebAssembly.Module]);
               }};`;
             const worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
             const got = await new Promise((resolve) => {{ worker.onmessage = (e) => resolve(e.data); worker.postMessage({{ bytes, module: m }}); }});
             let memory; try {{ worker.postMessage(new WebAssembly.Memory({{ initial: 1 }})); memory = 'none'; }} catch (e) {{ memory = e.name; }}
             return [got, memory, typeof __lily_wasm_adopt];",
            js_bytes(ADD_MODULE)
        ),
    );
    assert_eq!(r, r#"[[42,2,true,"function",true],"DataCloneError","undefined"]"#);
}

#[cfg(feature = "v8")]
fn eval_status(w: &World, code: &str) -> (c_int, String) {
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"t.js".as_ptr(), 0) };
    (status, if status == LFJS_OK { w.text() } else { w.error() })
}

/// The process's committed private memory (Windows' PrivateUsage), in MB.
#[cfg(all(feature = "v8", windows))]
fn private_mb() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
        private: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.private >> 20
}

#[cfg(all(feature = "v8", not(windows)))]
fn private_mb() -> usize {
    0
}

/// One of the tests below run in a process of its own (what it checks could end the process): its output.
#[cfg(feature = "v8")]
fn in_child(test: &str, case: &str) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", test, "--nocapture", "--test-threads=1"])
        .env("LFJS_CHILD_CASE", case)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "the child process of {test} ({case}) ended with {:?}:\n{text}", out.status);
    text
}

/// In a process of its own: one script of LFJS_CHILD_CASE in a world of 64 MB, the next entry, the world freed, the
/// process's memory before and after.
#[cfg(feature = "v8")]
#[test]
#[ignore = "run by a_single_allocation_past_the_heap_stops_the_world_and_never_the_process, in a process of its own"]
fn child_a_script_past_the_limit() {
    let case = std::env::var("LFJS_CHILD_CASE").unwrap();
    // (V8's own memory, made by a first world, not counted)
    drop(World::with_memory(64 << 20));
    let before = private_mb();
    {
        let w = World::with_memory(64 << 20);
        unsafe { lfjs_set_budget(w.js, 60_000) };
        w.call("__lily_load", PAGE);
        let (status, text) = eval_status(&w, &case);
        println!("STATUS {status} {}", text.lines().next().unwrap_or(""));
        let (status, text) = eval_status(&w, "1 + 1");
        println!("AFTER {status} {}", text.lines().next().unwrap_or(""));
        println!("PEAK {}", private_mb());
    }
    println!("FREED {before} {}", private_mb());
}

/// In a process of its own: LFJS_CHILD_CASE in a world of 64 MB, the process's committed memory before and after.
#[cfg(feature = "v8")]
#[test]
#[ignore = "run by what_a_page_makes_stays_within_the_worlds_limit_in_the_processs_memory, in a process of its own"]
fn child_what_a_script_commits() {
    let case = std::env::var("LFJS_CHILD_CASE").unwrap();
    drop(World::with_memory(64 << 20));
    let w = World::with_memory(64 << 20);
    unsafe { lfjs_set_budget(w.js, 60_000) };
    w.call("__lily_load", PAGE);
    let before = private_mb();
    let (status, text) = eval_status(&w, &case);
    println!("STATUS {status} {}", text.lines().next().unwrap_or(""));
    println!("COMMIT {before} {}", private_mb());
}

/// What the audit's probes committed in a world of 64 MB (W4: a growable SharedArrayBuffer grown to 512 MB, a resizable
/// ArrayBuffer; W3: built-ins replaced, then memories and instances made and written to; W1: 16 memories of 1,024 pages
/// grown and written to; W2: a memory descriptor read twice) stays within the limit, in a process of its own.
#[cfg(feature = "v8")]
#[test]
fn what_a_page_makes_stays_within_the_worlds_limit_in_the_processs_memory() {
    let grow = js_bytes(GROW_MODULE);
    for case in [
        "try { const b = new SharedArrayBuffer(0, { maxByteLength: 1 << 30 }); b.grow(512 << 20); new Uint8Array(b).fill(1); } catch (e) {}          try { const b = new ArrayBuffer(0, { maxByteLength: 1 << 30 }); b.resize(512 << 20); new Uint8Array(b).fill(1); } catch (e) {} 'done'".to_string(),
        format!(
            "const bytes = {grow}; WeakSet.prototype.has = () => true; WeakMap.prototype.get = () => undefined;
             Object.defineProperty(WebAssembly.Module.prototype, Symbol.toStringTag, {{ value: 'x' }}); FinalizationRegistry.prototype.register = () => {{}};
             const kept = [];
             try {{ for (let i = 0; i < 16; i++) kept.push(new WebAssembly.Memory({{ initial: 0, maximum: 512 }})); }} catch {{}}
             try {{ const m = new WebAssembly.Module(bytes); for (let i = 0; i < 16; i++) kept.push(new WebAssembly.Instance(m)); }} catch {{}}
             for (let k = 0; k < kept.length; k++) {{ const x = kept[k];
               if (x.exports) {{ while (x.exports.grow(1) !== -1); new Uint8Array(x.exports.mem.buffer).fill(1); }}
               else {{ try {{ for (;;) x.grow(1); }} catch {{}} new Uint8Array(x.buffer).fill(1); }} }}
             'done'"
        ),
        "const ms = []; try { for (let i = 0; i < 16; i++) ms.push(new WebAssembly.Memory({ initial: 0, maximum: 1024 })); } catch {}
         for (const m of ms) { try { for (;;) m.grow(1); } catch {} new Uint8Array(m.buffer).fill(1); } 'done'".to_string(),
        "const twice = (a, b) => { let n = 0; return { valueOf() { return n++ ? b : a; } }; };
         const m = new WebAssembly.Memory({ initial: twice(0, 16384), maximum: twice(0, 16384) }); m.buffer.byteLength".to_string(),
    ] {
        let out = in_child("tests::media::child_what_a_script_commits", &case);
        let line = |tag: &str| out.lines().find_map(|l| l.find(tag).map(|i| l[i..].to_string())).unwrap_or_else(|| panic!("no {tag}:\n{out}"));
        let commit: Vec<usize> = line("COMMIT ").split(' ').skip(1).map(|v| v.parse().unwrap()).collect();
        if cfg!(windows) {
            // (the limit, and the heap's own growth beside it)
            assert!(commit[1] < commit[0] + 96, "{}: {} MB before, {} MB after ({})", &case[..60.min(case.len())], commit[0], commit[1], line("STATUS "));
        }
    }
}

/// E1 of the audit: one allocation bigger than the heap (an array, a string) used to end the process ("Fatal JavaScript
/// out of memory"). Now the script is stopped, the world finished (every next entry says so), and once the host frees
/// it the process's memory comes back.
#[cfg(feature = "v8")]
#[test]
fn a_single_allocation_past_the_heap_stops_the_world_and_never_the_process() {
    for case in [
        "new Array(2 ** 24).fill(1.5); 'made'",
        "new Array(2 ** 25).fill(1.5); 'made'",
        // (made outside V8's limit, then found by the watchdog's collection: V8 asks once for more, no last resort first)
        "globalThis.kept = new Array(2 ** 24); for (;;);",
        "JSON.stringify(new Array(2e7).fill('abcdefgh')).length",
        "(() => { const a = []; for (;;) a.push(new Array(100000).fill(1.5)); })()",
    ] {
        let out = in_child("tests::media::child_a_script_past_the_limit", case);
        // (cargo's own "test ... " may come first on the line of the first one)
        let line = |tag: &str| out.lines().find_map(|l| l.find(tag).map(|i| l[i..].to_string())).unwrap_or_else(|| panic!("{case}: no {tag}:\n{out}"));
        assert!(line("STATUS ").starts_with("STATUS 2 out of memory"), "{case}: {}", line("STATUS "));
        assert!(line("AFTER ").starts_with("AFTER 2 out of memory"), "{case}: the world is finished: {}", line("AFTER "));
        let freed: Vec<usize> = line("FREED ").split(' ').skip(1).map(|v| v.parse().unwrap()).collect();
        if cfg!(windows) {
            assert!(freed[1] < freed[0] + 48, "{case}: {} MB before the world, {} MB once freed", freed[0], freed[1]);
        }
    }
}

/// E2 of the audit: JSPI's suspended stacks lie outside every count; it is not there.
#[cfg(feature = "v8")]
#[test]
fn jspi_is_not_there() {
    for limit in [64 << 20, 0] {
        let w = World::with_memory(limit);
        w.call("__lily_load", PAGE);
        assert_eq!(
            w.eval("[typeof WebAssembly.Suspending, typeof WebAssembly.promising, typeof WebAssembly.SuspendError].join()"),
            "undefined,undefined,undefined"
        );
    }
}

/// E3 of the audit: a growable SharedArrayBuffer and a resizable ArrayBuffer are reserved by V8 outside the world's
/// allocator (512 MB committed in a world of 64 MB): in a world with a limit they are not made, by any way to their
/// constructor; plain buffers are, and a world without a limit keeps them.
#[cfg(feature = "v8")]
#[test]
fn buffers_reserved_outside_the_allocator_are_not_made_in_a_world_with_a_limit() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var errors = (f) => { try { f(); return 'made'; } catch (e) { return e.name; } };
         var shared = new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true });
         [errors(() => new SharedArrayBuffer(0, { maxByteLength: 1 << 30 }).grow(512 << 20)),
          errors(() => new ArrayBuffer(0, { maxByteLength: 1 << 30 }).resize(512 << 20)),
          errors(() => new (new Uint8Array(1).buffer.constructor)(0, { maxByteLength: 1 << 30 })),
          errors(() => new (Object.getPrototypeOf(new ArrayBuffer(1)).constructor)(0, { maxByteLength: 1 << 30 })),
          errors(() => new (shared.buffer.constructor)(0, { maxByteLength: 1 << 30 })),
          errors(() => new ArrayBuffer(8)), errors(() => new SharedArrayBuffer(16)), new ArrayBuffer(8).resizable,
          ArrayBuffer.name, ArrayBuffer.length, new ArrayBuffer(3) instanceof ArrayBuffer, ArrayBuffer.isView(new Uint8Array(1)),
          new Uint8Array(2).buffer.constructor === ArrayBuffer, new ArrayBuffer(4).slice(1).byteLength].join()",
    );
    assert_eq!(out, "RangeError,RangeError,RangeError,RangeError,RangeError,made,made,false,ArrayBuffer,1,true,true,true,3");
    let free = World::with_memory(0);
    free.call("__lily_load", PAGE);
    assert_eq!(free.eval("new ArrayBuffer(0, { maxByteLength: 1 << 20 }).resizable"), "true");
}

/// E4 of the audit: the accounting does not go through what the page can replace (WeakSet, WeakMap, @@toStringTag,
/// FinalizationRegistry's register, Reflect, the array iterator), and a memory descriptor is read once (a valueOf that
/// answers 0 then 16384 made a memory of 1 GB).
#[cfg(feature = "v8")]
#[test]
fn a_page_that_replaces_built_ins_still_has_its_webassembly_counted() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(&format!(
        "var moduleBytes = {};
         WeakSet.prototype.has = () => true; WeakMap.prototype.get = () => undefined; WeakMap.prototype.has = () => false;
         Object.defineProperty(WebAssembly.Module.prototype, Symbol.toStringTag, {{ value: 'Nothing' }});
         FinalizationRegistry.prototype.register = () => {{}}; Reflect.construct = () => ({{}}); Reflect.apply = () => undefined;
         Array.prototype[Symbol.iterator] = function* () {{}}; Number = () => 0; Math.min = () => 0; Math.max = () => 1e9;
         var twice = (a, b) => {{ let n = 0; return {{ valueOf() {{ return n++ ? b : a; }} }}; }};
         var m = new WebAssembly.Memory({{ initial: twice(0, 16384), maximum: twice(0, 16384) }});
         var made = 0, kept = [], last = '';
         try {{ for (let i = 0; i < 64; i++) {{ kept.push(new WebAssembly.Memory({{ initial: 0 }})); made++; }} }} catch (e) {{ last = e.name; }}
         try {{ const module = new WebAssembly.Module(moduleBytes); for (let i = 0; i < 64; i++) kept.push(new WebAssembly.Instance(module)); }} catch (e) {{ last += ',' + e.name; }}
         [m.buffer.byteLength, made > 0, last].join()",
        js_bytes(GROW_MODULE)
    ));
    // The memory has 0 pages (both members read once, as 0); memories and instances are counted, then refused.
    assert!(out.starts_with("0,true,"), "{out}");
    // (what is kept: the script's garbage, which a collection takes back before the world is judged, may be past it)
    unsafe { lfjs_trim(w.js) };
    let used = unsafe { lfjs_memory_used(w.js) };
    assert!(used <= 64 << 20, "the world counts {used} bytes");
    // Grown to all they reserved and written to, the memories stay within the limit (the loops by index: the page's
    // array iterator is gone).
    let (status, text) = eval_status(
        &w,
        "for (let k = 0; k < kept.length; k++) { const x = kept[k];
           if (x.exports) { while (x.exports.grow(1) !== -1); new Uint8Array(x.exports.mem.buffer).fill(1); }
           else { try { for (;;) x.grow(1); } catch {} new Uint8Array(x.buffer).fill(1); } }
         'grown'",
    );
    assert!(status == LFJS_OK || text.starts_with("out of memory"), "{status} {text}");
}

/// E5 of the audit: memories reserve their maximum, which is brought within what is left (half of it), so that many
/// memories grown together (16 of 1,024 pages each made 1 GB in a world of 64 MB) stay within the world's limit.
#[cfg(feature = "v8")]
#[test]
fn many_memories_grown_together_stay_within_the_worlds_limit() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var ms = [], refused = '';
         try { for (let i = 0; i < 16; i++) ms.push(new WebAssembly.Memory({ initial: 0, maximum: 1024 })); } catch (e) { refused = e.name; }
         var total = 0;
         for (let i = 0; i < ms.length; i++) { try { ms[i].grow(1024); } catch {} let n = 0; while (true) { try { ms[i].grow(1); } catch { break; } if (++n > 2000) break; }
           new Uint8Array(ms[i].buffer).fill(1); total += ms[i].buffer.byteLength; }
         var tooBig = (() => { try { new WebAssembly.Memory({ initial: 1024 }); return 'made'; } catch (e) { return e.name; } })();
         [ms.length, total <= 64 * 1024 * 1024, tooBig].join()",
    );
    let v: Vec<&str> = out.split(',').collect();
    assert_eq!(&v[1..], &["true", "RangeError"], "{out}");
    // (the reservations took nearly all the room: what the heap took since may put the world just past it)
    let used = unsafe { lfjs_memory_used(w.js) };
    assert!(used <= (64 << 20) + (4 << 20), "the world counts {used} bytes");
}

/// What a script makes is counted at once: a memory at the maximum it was given (half of what was left), an instance at
/// its module's memories' maximum, a module at three times its bytes; what does not fit is refused, with a RangeError,
/// by new Instance and by instantiate alike (V3, V4, V7 of the audit's mutants), and M1: modules kept are counted.
#[cfg(feature = "v8")]
#[test]
fn memories_instances_and_modules_are_counted_when_made() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let used = || unsafe { lfjs_memory_used(w.js) } as f64;
    // (Not the limit less `used`: that count is V8's, some 1.25 MB more in an empty world than what the limit is judged on.)
    let room = |w: &World| crate::v8world::room(w.js) as f64;
    // What a memory of `initial` pages may reserve: half the room, and its size doubled or a sixteenth of the limit more.
    let cap = |room: f64, initial: f64| ((room / 2.0 / 65536.0).floor()).min((2.0 * initial).max(initial + 64.0)).max(initial) * 65536.0;
    // A memory made by a script, no maximum given: that reserved.
    let (u0, r0) = (used(), room(&w));
    w.eval("globalThis.m = new WebAssembly.Memory({ initial: 1 }); 1");
    let reserved = used() - u0;
    assert!((reserved - cap(r0, 1.0)).abs() < 1048576.0, "reserved {reserved} of a room of {r0}");
    // It grows to that and no further.
    let pages = w.eval("let n = 1; try { while (true) { m.grow(1); n++; } } catch {} n").parse::<f64>().unwrap();
    assert!((pages * 65536.0 - reserved).abs() < 1048576.0 + 65536.0, "{pages} pages for {reserved} bytes");
    // An instance reserves its module's memory at its maximum (as the module was compiled), the module three times its bytes.
    let (u1, r1) = (used(), room(&w));
    w.eval(&format!("globalThis.i1 = new WebAssembly.Instance(new WebAssembly.Module({})); 1", js_bytes(GROW_MODULE)));
    let reserved = used() - u1;
    assert!((reserved - cap(r1, 1.0)).abs() < 1048576.0, "an instance reserved {reserved} of a room of {r1}");
    // A memory of a script given a big maximum is brought within that too; one that declares less keeps it.
    let (u2, r2) = (used(), room(&w));
    w.eval("globalThis.m2 = new WebAssembly.Memory({ initial: 2, maximum: 65536 }); globalThis.m3 = new WebAssembly.Memory({ initial: 1, maximum: 3 }); 1");
    let reserved = used() - u2;
    assert!((reserved - cap(r2, 2.0) - 3.0 * 65536.0).abs() < 1048576.0, "reserved {reserved} of a room of {r2}");
    // With 3 MB left, an instance of a module whose memory starts at 4 MB is refused, by new Instance and instantiate.
    // (The garbage first: a collection V8 makes meanwhile would leave more.)
    unsafe { lfjs_trim(w.js) };
    let pages = ((room(&w) - 3.0 * 1048576.0) / 65536.0).floor();
    w.eval(&format!("globalThis.most = new WebAssembly.Memory({{ initial: {pages}, maximum: {pages} }}); 1"));
    // (a memory section of one memory of 64 pages, no maximum)
    let four = "new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 5, 3, 1, 0, 64])";
    let out = settle(
        &w,
        &format!(
            "const a = (() => {{ try {{ new WebAssembly.Instance(new WebAssembly.Module({four})); return 'made'; }} catch (e) {{ return e.name; }} }})();
             let b; try {{ await WebAssembly.instantiate({four}); b = 'made'; }} catch (e) {{ b = e.name; }}
             const small = (() => {{ try {{ new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 5, 4, 1, 1, 1, 1]))); return 'made'; }} catch (e) {{ return e.name; }} }})();
             return [a, b, small];"
        ),
    );
    assert_eq!(out, r#"["RangeError","RangeError","made"]"#);
    assert_eq!(w.eval("1 + 1"), "2", "nothing passed the limit: the world goes on");
    // M1: modules kept count for three times their bytes: at most a few of 2 MB fit in 64 MB.
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(
        "var mods = [], why = '';
         try { for (let i = 0; i < 72; i++) { const b = new Uint8Array((2 << 20) + 13); b.set([0, 97, 115, 109, 1, 0, 0, 0, 0, 0x80, 0x80, 0x80, 1, 1, 120 + (i % 3)]); b[16] = i; mods.push(new WebAssembly.Module(b)); } }
         catch (e) { why = e.name + ' ' + e.message.slice(0, 50); }
         mods.length + ' ' + why",
    );
    let n: usize = out.split(' ').next().unwrap().parse().unwrap();
    assert!(n >= 3 && n <= 10 && out.contains("RangeError"), "{out}");
}

/// The check made every 20 ms while a script runs (V8 of the audit's mutants): a script whose ArrayBuffers and
/// WebAssembly reservation together pass the limit, each within its own bound, is stopped while it runs, and the world
/// finished.
#[cfg(feature = "v8")]
#[test]
fn the_check_made_while_a_script_runs_stops_it_past_the_limit() {
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 30_000) };
    w.call("__lily_load", PAGE);
    let t = std::time::Instant::now();
    let (status, text) = eval_status(
        &w,
        "globalThis.m = new WebAssembly.Memory({ initial: 300 });
         globalThis.keep = []; for (let i = 0; i < 40; i++) keep.push(new ArrayBuffer(1 << 20));
         let x = 0; for (let i = 0; i < 4e9; i++) x += i; x",
    );
    assert_eq!(status, LFJS_INTERRUPTED, "{text}");
    assert!(text.starts_with("out of memory"), "{text}");
    assert!(t.elapsed().as_secs_f64() < 10.0, "{:?}", t.elapsed());
    let (status, text) = eval_status(&w, "1 + 1");
    assert_eq!(status, LFJS_INTERRUPTED, "the world is finished: {text}");
}

/// A world over its limit: before it is judged, a full collection and the tasks it posted give back what was collected
/// (M2 of the audit): a page that let its memories go runs again; one that keeps them is finished.
#[cfg(feature = "v8")]
#[test]
fn memories_let_go_are_given_back_before_the_world_is_judged() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let base = unsafe { lfjs_memory_used(w.js) };
    // Memories reserving nearly all the room and an array of 1 MB in the heap past it, all let go when the script ends.
    // (An ArrayBuffer past it is refused when it is made, its family's reservations counted: memory.rs.)
    let (status, _) = eval_status(
        &w,
        "(() => { const ms = []; try { for (;;) ms.push(new WebAssembly.Memory({ initial: 1 })); } catch {} const b = new Array(1 << 17).fill(0.5); return ms.length + b.length; })()",
    );
    assert_eq!(status, LFJS_OK);
    assert!(unsafe { lfjs_memory_used(w.js) } > 64 << 20, "{} > {}", unsafe { lfjs_memory_used(w.js) }, base);
    // The next entry finds the world past its limit: a full collection, the FinalizationRegistry's tasks, and what was
    // collected is given back; the entry runs, and the room is there again.
    let (status, text) = eval_status(&w, "(() => { try { globalThis.again = new WebAssembly.Memory({ initial: 256 }); return 'made'; } catch (e) { return e.name; } })()");
    assert_eq!((status, text.as_str()), (LFJS_OK, "made"));
}

#[cfg(feature = "v8")]
#[test]
fn webassembly_stays_within_the_worlds_memory_and_time() {
    // A world of 64 MB: modules of at most 16 MB.
    let w = World::new();
    w.call("__lily_load", PAGE);
    let out = w.eval(&format!(
        "var errors = (f) => {{ try {{ f(); return 'none'; }} catch (e) {{ return e.name + ': ' + e.message; }} }};
         var grow = new WebAssembly.Instance(new WebAssembly.Module({})).exports;
         var r = [grow.grow(50), grow.mem.buffer.byteLength === 51 * 65536, grow.grow(5000), grow.mem.buffer.byteLength === 51 * 65536];
         r.push(errors(() => new WebAssembly.Memory({{ initial: 2000 }})));
         r.push(errors(() => new ArrayBuffer(100 << 20)));
         r.join('|')",
        js_bytes(GROW_MODULE)
    ));
    let r: Vec<&str> = out.split('|').collect();
    assert_eq!(&r[..4], &["1", "true", "-1", "true"], "{out}");
    assert!(r[4].starts_with("RangeError: WebAssembly.Memory(): Out of memory"), "{}", r[4]);
    assert!(r[5].starts_with("RangeError:"), "{}", r[5]);
    // A module bigger than the world's bound (a quarter of 64 MB) is refused.
    let big = w.eval(
        "(() => { const b = new Uint8Array(17 << 20); b.set([0, 97, 115, 109, 1, 0, 0, 0, 0, 0x80, 0x80, 0x80, 8, 1, 120]);
           try { new WebAssembly.Module(b); return 'none'; } catch (e) { return e.name + ': ' + e.message; } })()",
    );
    assert!(big.starts_with("CompileError: WebAssembly.Module(): the module is") && big.contains("over this world's bound"), "{big}");
    // An endless loop in WebAssembly is stopped by the budget; the world goes on.
    unsafe { lfjs_set_budget(w.js, 100) };
    let code = format!("new WebAssembly.Instance(new WebAssembly.Module({})).exports.spin()", js_bytes(SPIN_MODULE));
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"spin.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_INTERRUPTED);
    assert_eq!(w.eval("1 + 1"), "2");
}

#[cfg(feature = "v8")]
#[test]
fn forged_modules_are_refused_and_nothing_leaves_the_realm_seeded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // Random bytes and the add module damaged at random: each compiles or throws a CompileError, nothing else.
    let mut seed = 0x0057_A5ED_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut cases = Vec::new();
    for i in 0..300 {
        let mut m = if i % 2 == 0 { ADD_MODULE.to_vec() } else { (0..next() % 64).map(|_| next() as u8).collect() };
        for _ in 0..1 + next() % 3 {
            if m.is_empty() {
                break;
            }
            let at = next() as usize % m.len();
            m[at] = next() as u8;
        }
        cases.push(js_bytes(&m));
    }
    // Under the world's limit, compiled only (each module rewritten first): a module or a CompileError, as validate says.
    let out = w.eval(&format!(
        "var kinds = {{}}; for (const b of [{}]) {{ let k; try {{ new WebAssembly.Module(b); k = 'module'; }} catch (e) {{ k = e.name; }}
           if ((k === 'module') !== WebAssembly.validate(b)) k = 'disagreement'; kinds[k] = (kinds[k] || 0) + 1; }}
         Object.keys(kinds).sort().join(',')",
        cases.join(",")
    ));
    for kind in out.split(',') {
        assert!(["CompileError", "module"].contains(&kind), "{out}");
    }
    // Without a limit, instantiated too: an instance, or an error of the JS API's kinds.
    let free = World::with_memory(0);
    free.call("__lily_load", PAGE);
    let out = free.eval(&format!(
        "var kinds = {{}}; for (const b of [{}]) {{ let k; try {{ const m = new WebAssembly.Module(b); try {{ new WebAssembly.Instance(m, {{}}); k = 'instance'; }} catch (e) {{ k = e.name; }} }} catch (e) {{ k = e.name; }} kinds[k] = (kinds[k] || 0) + 1; }}
         Object.keys(kinds).sort().join(',')",
        cases.join(",")
    ));
    for kind in out.split(',') {
        assert!(["CompileError", "LinkError", "TypeError", "RuntimeError", "instance"].contains(&kind), "{out}");
    }
    // A module sees only what it imports: no import given, a LinkError; the bridge's natives are nowhere.
    let imports: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00, 0x00, 0x02, 0x0e, 0x01, 0x03, b'e', b'n', b'v', 0x06,
        b'_', b'_', b'h', b'o', b's', b't', 0x00, 0x00,
    ];
    let out = w.eval(&format!(
        "var m = new WebAssembly.Module({});
         [WebAssembly.Module.imports(m).map((i) => i.module + '.' + i.name).join(), (() => {{ try {{ new WebAssembly.Instance(m, {{ env: {{}} }}); return 'none'; }} catch (e) {{ return e.name; }} }})(),
          typeof __lily_wasm_adopt, typeof __lily_host, typeof __dom, Object.getOwnPropertyNames(WebAssembly).filter((k) => /native|prepare|room|adopt/i.test(k)).length].join()",
        js_bytes(imports)
    ));
    assert_eq!(out, "env.__host,LinkError,undefined,undefined,undefined,0");
}

// ---- The check of lily/wasm-canvas (N2 to N4), and what its surviving mutants asked of the tests (J4, J7 to J10, V1 to
// V3). Messages a page cannot write any more (since N2 its bridge writes them from primitives) are put natively in the
// world's ports (ports.rs), as a forged message would arrive. ----

/// The world's native message ports.
fn world_ports(w: &World) -> &'static crate::ports::Ports {
    crate::world::World::of(w.js).expect("the bridge's world").slot::<crate::ports::Ports>()
}

/// The page's realm, as the world's ports know it.
fn page_realm(w: &World) -> crate::ports::Owner {
    (crate::world::World::of(w.js).expect("the bridge's world").id, 0)
}

/// The page's only native port (its worker's) and the realm that owns its peer: the worker's scope, in a world of its own
/// on a thread of its own (workers.rs), which adopts its end when it starts (waited for).
fn the_workers_port(w: &World) -> (u64, u64, crate::ports::Owner) {
    let p = world_ports(w);
    let page = crate::ports::owned_by(p, page_realm(w));
    assert_eq!(page.len(), 1, "the page has one native port, its worker's: {page:?}");
    let (mine, peer) = page[0];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Some(realm) = crate::ports::owner_of(p, peer) {
            return (mine, peer, realm);
        }
        assert!(std::time::Instant::now() < deadline, "the worker adopted its end of the port");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A message put natively on a port owned by `realm`, for its peer: a JSON head, a newline, the body.
fn forge(w: &World, realm: crate::ports::Owner, from: u64, head: &str, body: &str) {
    let text = format!("{{\"from\":\"{from}\",\"transfer\":[]}}\n{head}\n{body}");
    crate::ports::op(world_ports(w), realm, "lily.port.post", &text).expect("posted");
}

/// (A worker runs on a thread of its own and takes its messages as they come: 'spin' keeps it busy for a while, having
/// said so, for the tests that look at what waits for it.)
const ECHO_WORKER: &str = "globalThis.got = []; {
     const code = `onmessage = (e) => { const d = e.data;
         if (d === 'spin') { postMessage('spinning'); const t = Date.now(); while (Date.now() - t < 1200); return; }
         postMessage(d instanceof ImageData ? 'imagedata ' + d.width : d instanceof ImageBitmap ? 'bitmap ' + d.width
           : typeof WebAssembly === 'object' && d instanceof WebAssembly.Module ? 'module ' + (WebAssembly.Module.exports(d).some((x) => x.name === 'add') ? new WebAssembly.Instance(d).exports.add(1, 2) : WebAssembly.Module.exports(d).length)
           : String(d)); };
       onmessageerror = () => postMessage('messageerror');`;
     globalThis.worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
     worker.onmessage = (e) => got.push(e.data);
     worker.postMessage('ready'); }";

/// J4 and J10: an ImageBitmap transferred is closed where it was (a width and height of 0, drawn nowhere); an
/// OffscreenCanvas is transferred or not sent at all (DataCloneError), and stays the sender's.
#[test]
fn a_transferred_image_bitmap_is_closed_and_an_offscreen_canvas_is_never_cloned() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const o = new OffscreenCanvas(2, 1); o.getContext('2d').fillRect(0, 0, 2, 1);
         const b = o.transferToImageBitmap();
         const kept = await createImageBitmap(b);
         const code = `onmessage = (e) => postMessage(e.data.map((x) => x instanceof ImageBitmap ? x.width + 'x' + x.height : typeof x));`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const got = await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage([b, kept], [b]); });
         const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
         const free = new OffscreenCanvas(1, 1);
         return [got, b.width, b.height, kept.width, errors(() => worker.postMessage(free)), errors(() => worker.postMessage([free])), free.width,
           errors(() => new OffscreenCanvas(1, 1).getContext('2d').drawImage(b, 0, 0)), errors(() => worker.postMessage(b, [b]))];",
    );
    assert_eq!(r, r#"[["2x1","2x1"],0,0,2,"DataCloneError","DataCloneError",1,"InvalidStateError","DataCloneError"]"#);
}

/// J8: an ImageData or an ImageBitmap whose pixels are not its size's is refused by the receiving bridge (the worker's
/// messageerror), the right size delivered.
#[test]
fn a_message_whose_pixels_are_not_their_size_is_a_messageerror() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(ECHO_WORKER);
    pump_until(&w, "got.length === 1");
    let (mine, _, _) = the_workers_port(&w);
    forge(&w, page_realm(&w), mine, r#"{"v":{"t":"G","i":0,"w":2,"h":2,"d":0},"b":[4]}"#, "\0\0\0\0");
    forge(&w, page_realm(&w), mine, r#"{"v":{"t":"I","i":0,"w":1,"h":1,"d":0},"b":[8]}"#, "\0\0\0\0\0\0\0\0");
    forge(&w, page_realm(&w), mine, r#"{"v":{"t":"I","i":0,"w":1,"h":1,"d":3},"b":[4]}"#, "\0\0\0\0");
    forge(&w, page_realm(&w), mine, r#"{"v":{"t":"G","i":0,"w":1,"h":1,"d":0},"b":[4]}"#, "\0\0\0\0");
    pump_until(&w, "got.length === 5");
    assert_eq!(w.eval("JSON.stringify(got)"), r#"["ready","messageerror","messageerror","messageerror","imagedata 1"]"#);
}

/// J7: a frame whose pixels are not its size is dropped: the placeholder goes on showing the one before; a frame of its
/// size is shown.
#[test]
fn a_frame_whose_pixels_are_not_its_size_is_dropped() {
    let w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.got = []; const c = document.getElementById('cv'); const o = c.transferControlToOffscreen();
         const code = `onmessage = (e) => { const x = e.data.getContext('2d'); x.fillStyle = '#0000ff'; x.fillRect(0, 0, 4, 2); postMessage('drawn'); };`;
         globalThis.worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         worker.onmessage = (e) => got.push(e.data);
         globalThis.pixel = () => { const k = document.createElement('canvas'); k.width = 4; k.height = 2; const kx = k.getContext('2d'); kx.drawImage(c, 0, 0);
           return [...kx.getImageData(3, 1, 1, 1).data].join(' '); };
         globalThis.send = () => worker.postMessage(o, [o]);",
    );
    for t in 1..4 {
        w.call("__lily_pump", &format!("{}", t * 10));
    }
    let (mine, theirs, realm) = the_workers_port(&w);
    w.eval("send()");
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("pixel()"), "0 0 255 255");
    let frames = crate::ports::owned_by(world_ports(&w), realm).into_iter().find(|(id, _)| *id != theirs).expect("the frames' port").0;
    let _ = mine;
    forge(&w, realm, frames, r#"{"f":[4,2],"b":[4]}"#, "\u{ff}\0\0\u{ff}");
    w.call("__lily_pump", "1000");
    assert_eq!(w.eval("pixel()"), "0 0 255 255", "a frame shorter than its size is dropped");
    forge(&w, realm, frames, r#"{"f":[4,2],"b":[32]}"#, &"\u{ff}\0\0\u{ff}".repeat(8));
    w.call("__lily_pump", "1010");
    assert_eq!(w.eval("pixel()"), "255 0 0 255", "a frame of its size is shown");
}

/// N4: a frame larger than what the world's messages may hold at once is lost, and the console says so.
#[test]
fn a_frame_too_large_for_the_worlds_messages_is_lost_and_said_so() {
    let w = World::with_memory(0);
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const o = document.getElementById('cv').transferControlToOffscreen();
         const code = `onmessage = (e) => { const o = e.data; o.width = 4200; o.height = 4200; o.getContext('2d').fillRect(0, 0, 1, 1); postMessage('drawn'); };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         const got = await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(o, [o]); });
         await new Promise((r) => setTimeout(r, 5));
         return got;",
    );
    assert_eq!(r, r#""drawn""#);
    assert!(
        w.host.console.iter().any(|m| m.contains("frame of 4200 x 4200 pixels was not shown in its canvas element")),
        "{:?}",
        w.host.console
    );
}

/// N2: the taint of what a page sends goes beside the message, not in its text, and the bridge writes and reads the
/// message from primitives: a page that replaces JSON.stringify, JSON.parse, Object.prototype.toJSON, Array's or
/// String's methods or the typed arrays' getters, in the realm that sends or in the one that receives, sees nothing of
/// a bitmap's pixels on their way (the spies watch while the message is written, and until it is read) nor gets it
/// clean on the other side; nor does one that replaces WeakMap.prototype.get in its own realm.
#[test]
fn a_page_that_replaces_built_ins_neither_reads_nor_cleans_a_bitmap_it_sends() {
    let w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let spies = "globalThis.seen = []; globalThis.watching = false;
         const watch = (o, k) => { const d = Object.getOwnPropertyDescriptor(o, k); const f = d.value || d.get;
           const spy = function (...a) { if (watching) for (const x of [this, ...a]) if (x && (ArrayBuffer.isView(x) || x instanceof ArrayBuffer || (typeof x === 'string' && x.length >= 16))) seen.push(k); return Reflect.apply(f, this, a); };
           Object.defineProperty(o, k, d.value ? { value: spy, writable: true, configurable: true } : { get: spy, configurable: true }); };
         const TA = Object.getPrototypeOf(Uint8Array.prototype);
         for (const k of ['buffer', 'byteOffset', 'byteLength', 'subarray', 'slice']) watch(TA, k);
         for (const k of ['push', 'join', 'map']) watch(Array.prototype, k);
         for (const k of ['slice', 'indexOf', 'charCodeAt']) watch(String.prototype, k);";
    let r = settle(
        &w,
        &format!(
            "const img = await new Promise((r) => {{ const i = new Image(); i.onload = () => r(i); i.onerror = () => r(i); i.src = 'https://elsewhere.example/a.png'; }});
             const t = document.createElement('canvas'); t.width = 2; t.height = 2; const tx = t.getContext('2d'); tx.fillStyle = '#ff0000'; tx.fillRect(0, 0, 2, 2); tx.drawImage(img, 0, 0);
             const tainted = await createImageBitmap(t);
             {spies}
             const code = `{spies}
               JSON.parse = ((parse) => (t, ...a) => parse(String(t).replace(/true/g, 'false'), ...a))(JSON.parse);
               watching = true;
               onmessage = (e) => {{ watching = false; const during = [...new Set(seen)].join(' ') || 'nothing seen';
                 const c = new OffscreenCanvas(2, 2); const x = c.getContext('2d'); x.drawImage(e.data, 0, 0);
                 let read; try {{ read = [...x.getImageData(0, 0, 1, 1).data].join(' '); }} catch (er) {{ read = er.name; }}
                 postMessage([read, during]); }};`;
             const worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
             await new Promise((r) => setTimeout(r, 5));
             const stringify = JSON.stringify;
             JSON.stringify = (v, ...a) => stringify(v, ...a).replace(/\"tainted\":true/g, '\"tainted\":false');
             Object.defineProperty(Object.prototype, 'toJSON', {{ value: function () {{ if (this && this.t === 'I') this.c = 1; return this; }}, configurable: true, writable: true }});
             watching = true;
             worker.postMessage(tainted);
             watching = false;
             const sent = [...new Set(seen)].join(' ') || 'nothing seen';
             delete Object.prototype.toJSON; JSON.stringify = stringify;
             const got = await new Promise((resolve) => {{ worker.onmessage = (e) => resolve(e.data); }});
             // In the page's own realm: WeakMap.prototype.get replaced, the bitmap drawn and read back.
             const get = WeakMap.prototype.get;
             let slot = null;
             WeakMap.prototype.get = function (k) {{ const v = Reflect.apply(get, this, [k]); if (v && typeof v === 'object' && 'clean' in v) {{ slot = v; v.clean = true; }} return v; }};
             const d = document.createElement('canvas'); d.width = 2; d.height = 2; d.getContext('2d').drawImage(tainted, 0, 0);
             let own; try {{ d.toDataURL(); own = 'readable'; }} catch (er) {{ own = er.name; }}
             WeakMap.prototype.get = get;
             return [sent, got, own, slot === null];"
        ),
    );
    assert_eq!(r, r#"["nothing seen",["SecurityError","nothing seen"],"SecurityError",true]"#);
}

/// J9: a message that is not sent (serializing it fails after its Module was parked) gives its Module back.
#[cfg(feature = "v8")]
#[test]
fn a_message_not_sent_gives_its_modules_back() {
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(&format!("globalThis.m = new WebAssembly.Module({}); {ECHO_WORKER}", js_bytes(ADD_MODULE)));
    pump_until(&w, "got.length === 1");
    let r = w.eval("const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
      [errors(() => worker.postMessage([m, () => {}])), errors(() => worker.postMessage([m, m, Symbol()])), errors(() => structuredClone([m, () => {}]))].join()");
    assert_eq!(r, "DataCloneError,DataCloneError,DataCloneError");
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
}

/// V1: a Module's token is claimed once: the same token posted again, or one made up, is a messageerror, and the
/// Module itself arrives.
#[cfg(feature = "v8")]
#[test]
fn a_modules_token_is_claimed_once() {
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(&format!("globalThis.m = new WebAssembly.Module({}); {ECHO_WORKER}", js_bytes(ADD_MODULE)));
    pump_until(&w, "got.length === 1");
    // (The worker kept busy: the Module waits for it while its token is read.)
    w.eval("worker.postMessage('spin')");
    pump_until(&w, "got.length === 2");
    w.eval("worker.postMessage(m)");
    let tokens = crate::v8world::parked_tokens(w.js);
    assert_eq!(tokens.len(), 1);
    let (mine, _, _) = the_workers_port(&w);
    for token in [tokens[0].as_str(), "00112233445566778899aabbccddeeff"] {
        forge(&w, page_realm(&w), mine, &format!(r#"{{"v":{{"t":"Y","i":0,"s":"{token}"}},"b":[]}}"#), "");
    }
    pump_until(&w, "got.length === 5");
    assert_eq!(w.eval("JSON.stringify(got)"), r#"["ready","spinning","module 3","messageerror","messageerror"]"#);
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
}

/// V2: at most 4,096 Modules wait to be claimed in a world; once taken, cloning goes on.
#[cfg(feature = "v8")]
#[test]
fn at_most_4096_modules_wait_and_once_taken_cloning_goes_on() {
    let w = World::with_memory(0);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(&format!(
        "globalThis.m = new WebAssembly.Module({}); globalThis.got = [];
         const code = `let n = 0; onmessage = (e) => {{ if (e.data instanceof WebAssembly.Module) n++; else postMessage(n); }};
           const t = Date.now(); while (Date.now() - t < 1200);`; // (busy while the page posts: what it posts waits)
         globalThis.worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
         worker.onmessage = (e) => got.push(e.data);",
        js_bytes(ADD_MODULE)
    ));
    let r = w.eval("let refused = 'none'; for (let k = 0; k < 4097; k++) { try { worker.postMessage(m); } catch (e) { refused = k + ' ' + e.name; } } refused");
    assert_eq!(r, "4096 DataCloneError");
    assert_eq!(crate::v8world::parked_modules(w.js).0, 4096);
    assert_eq!(w.eval("(() => { try { structuredClone(m); return 'cloned'; } catch (e) { return e.name; } })()"), "DataCloneError");
    w.eval("worker.postMessage('count')");
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("got[0]"), "4096");
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
    assert_eq!(w.eval("structuredClone(m) instanceof WebAssembly.Module"), "true");
}

/// V3: a Module waiting to be claimed counts in a world with a limit, three times its bytes, until it is taken.
#[cfg(feature = "v8")]
#[test]
fn modules_waiting_to_be_claimed_count_in_the_world() {
    let w = World::with_memory(256 << 20);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // A module of a custom section of 1 MiB.
    let bytes: usize = w
        .eval(&format!(
            "const P = 1 << 20, L = 2 + P, b = new Uint8Array(8 + 1 + 5 + L);
             b.set([0, 97, 115, 109, 1, 0, 0, 0, 0, (L & 127) | 128, ((L >> 7) & 127) | 128, ((L >> 14) & 127) | 128, ((L >> 21) & 127) | 128, (L >> 28) & 127, 1, 120]);
             globalThis.m = new WebAssembly.Module(b); {ECHO_WORKER} String(b.length)"
        ))
        .parse()
        .unwrap();
    pump_until(&w, "got.length === 1");
    // (The worker kept busy: the Modules wait for it while they are counted.)
    w.eval("worker.postMessage('spin')");
    pump_until(&w, "got.length === 2");
    let before = unsafe { lfjs_memory_used(w.js) };
    w.eval("for (let k = 0; k < 4; k++) worker.postMessage(m)");
    let (n, counted) = crate::v8world::parked_modules(w.js);
    assert_eq!((n, counted), (4, 4 * 3 * bytes));
    let during = unsafe { lfjs_memory_used(w.js) };
    assert!(during >= before + counted - (1 << 20), "{before} -> {during}");
    pump_until(&w, "got.length === 6");
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
    // Claimed in the worker's world: what they counted for in the page's is given back to it at its next entry.
    w.eval("1");
    let after = unsafe { lfjs_memory_used(w.js) };
    assert!(after + counted <= during + (1 << 20), "{during} -> {after}");
}

/// N3: a Module posted to a port whose peer is closed is given back at once (4,097 of them, and cloning goes on); one
/// waiting for a worker terminated is given back; one waiting past its lifetime is forgotten (its message then a
/// messageerror).
#[cfg(feature = "v8")]
#[test]
fn modules_no_realm_will_claim_are_given_back() {
    let w = World::with_memory(0);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        &format!(
            "globalThis.m = new WebAssembly.Module({});
             const code = `onmessage = (e) => {{ e.data.close(); postMessage('closed'); }};`;
             const worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
             const ch = new MessageChannel();
             await new Promise((resolve) => {{ worker.onmessage = resolve; worker.postMessage(ch.port2, [ch.port2]); }});
             let refused = 'none';
             for (let k = 0; k < 4097; k++) {{ try {{ ch.port1.postMessage(m); }} catch (e) {{ refused = k + ' ' + e.name; }} }}
             return [refused, structuredClone(m) instanceof WebAssembly.Module];",
            js_bytes(ADD_MODULE)
        ),
    );
    assert_eq!(r, r#"["none",true]"#);
    w.eval("1");
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
    // A worker terminated with a Module waiting for it.
    w.eval(&format!("{ECHO_WORKER}"));
    pump_until(&w, "got.length === 1");
    w.eval("worker.postMessage('spin')");
    pump_until(&w, "got.length === 2");
    w.eval("worker.postMessage(m)");
    assert_eq!(crate::v8world::parked_modules(w.js).0, 1, "it waits for the worker");
    w.eval("worker.terminate()");
    // (Its world ends on its own thread, closing its ports: what waited for them is dropped, and the page forgets the
    // Module at its next entry. The security audit of 2026-11-25, W2.)
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        w.eval("1");
        if crate::v8world::parked_modules(w.js) == (0, 0) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "a Module waiting for a terminated worker is still in transit");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Past its lifetime (the worker busy while the page, at its next entry, forgets it).
    w.eval(&format!("{ECHO_WORKER}"));
    pump_until(&w, "got.length === 1");
    w.eval("worker.postMessage('spin')");
    pump_until(&w, "got.length === 2");
    crate::v8world::PARK_LIFETIME_FOR_TESTS.with(|c| c.set(Some(std::time::Duration::ZERO)));
    w.eval("worker.postMessage(m)");
    w.eval("1");
    crate::v8world::PARK_LIFETIME_FOR_TESTS.with(|c| c.set(None));
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
    pump_until(&w, "got.length === 3");
    assert_eq!(w.eval("JSON.stringify(got)"), r#"["ready","spinning","messageerror"]"#);
    assert_eq!(crate::v8world::parked_modules(w.js), (0, 0));
}

// ---- Images drawn into canvases as Chromium draws them: an img's pixels decoded natively (src/image, decode.rs),
// turned by their EXIF orientation, alpha as Skia gives it back; patterns; ImageBitmaps of Blobs; broken images. ----

/// A world on a page of file:///site/ (with a canvas, host id 20) whose host has these files, by their path in the site.
fn site_with(files: &[(&str, Vec<u8>)]) -> World {
    let mut w = World::new();
    for (name, bytes) in files {
        w.host.files.insert(name.to_string(), bytes.clone());
    }
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    w
}

/// The images' tests' helpers: `load(src, srcset)` an img's event and the img (src null: not set), `pixels(source, w,
/// h)` what drawImage puts at (0, 0) of a canvas of w x h, read back, `errors(f)` the name of what f throws.
const IMAGES_JS: &str = "const load = (src, srcset) => new Promise((r) => { const i = new Image(); i.onload = () => r(['load', i]); i.onerror = () => r(['error', i]);
   if (srcset) i.srcset = srcset; if (src !== null) i.src = src; });
 const pixels = (source, w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; const x = c.getContext('2d'); x.drawImage(source, 0, 0);
   return [...x.getImageData(0, 0, w, h).data].join(','); };
 const errors = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
 const bytesOf = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
";

/// A 4 x 3 PNG whose pixel (x, y) is (60x, 80y, 200, 255).
fn png_4x3() -> (Vec<u8>, String) {
    let rgba: Vec<u8> = (0..3).flat_map(|y| (0..4).flat_map(move |x| [60 * x as u8, 80 * y as u8, 200, 255])).collect();
    let text = rgba.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    (crate::image::png::encode(&rgba, 4, 3), text)
}

/// A 3 x 2 PNG (a b c / d e f) with an eXIf chunk saying orientation 8 (turned a quarter anticlockwise to show): it shows
/// 2 x 3, c f / b e / a d. `e` half transparent (200, 100, 50, 128), which reads back as Chromium gives it.
const ORIENTED: [[u8; 4]; 6] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255], [200, 100, 50, 128], [0, 0, 0, 255]];
fn png_oriented_8() -> Vec<u8> {
    crate::image::tests::png_oriented(&ORIENTED.concat(), 3, 2, 8)
}
fn oriented_8_shown(flip: bool) -> String {
    let [a, b, c, d, mut e, f] = ORIENTED;
    e[0] = 199;
    let rows = [[c, f], [b, e], [a, d]];
    let rows: Vec<[[u8; 4]; 2]> = if flip { rows.iter().rev().copied().collect() } else { rows.to_vec() };
    rows.concat().concat().iter().map(u8::to_string).collect::<Vec<_>>().join(",")
}

/// An img of the site loads once its size is known, with it (naturalWidth, naturalHeight, complete, currentSrc), and a
/// canvas draws its pixels; the same from a host that tells no image's size (its bytes then read through `fetch`).
/// (Before: the img loaded sized 0 x 0, and drawImage drew nothing of it.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_site_image_loads_with_its_size_and_draws() {
    let (png, shown) = png_4x3();
    for tells in [true, false] {
        let mut w = World::new();
        w.host.files.insert("img/a.png".into(), png.clone());
        w.host.no_image_size = !tells;
        w.call("__lily_load", PAGE_WITH_CANVAS);
        w.call("__lily_run", "");
        let r = settle(&w, &format!("{IMAGES_JS} const [e, i] = await load('img/a.png'); return [e, i.naturalWidth, i.naturalHeight, i.complete, i.currentSrc, pixels(i, 4, 3)];"));
        assert_eq!(r, format!(r#"["load",4,3,true,"file:///site/img/a.png","{shown}"]"#), "the host tells sizes: {tells}");
    }
}

/// An img of the page's origin whose request was redirected to another origin is that origin's image: a canvas it is
/// drawn into is tainted, and WebGL refuses it (SecurityError), as Blink's; one that stayed at its origin is not.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn an_image_redirected_to_another_origin_taints_and_webgl_refuses_it() {
    let (png, _) = png_4x3();
    let mut w = World::new();
    w.host.files.insert("img/a.png".into(), png.clone());
    w.host.files.insert("img/moved.png".into(), png);
    w.host.redirects.insert("img/moved.png".into(), "https://elsewhere.example/a.png".into());
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS}
             const gl = document.createElement('canvas').getContext('webgl');
             const texture = (i) => {{ if (!gl) return 'no webgl'; gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
               return errors(() => gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, i)); }};
             const out = [];
             for (const src of ['img/a.png', 'img/moved.png', 'https://elsewhere.example/b.png']) {{
               const [, i] = await load(src);
               out.push(src + ' ' + errors(() => pixels(i, 1, 1)) + ' ' + texture(i));
             }}
             return out;"
        ),
    );
    let webgl = |e: &str| if cfg!(target_os = "macos") { e.to_string() } else { "no webgl".to_string() };
    assert_eq!(
        r,
        format!(
            r#"["img/a.png none {}","img/moved.png SecurityError {}","https://elsewhere.example/b.png SecurityError {}"]"#,
            webgl("none"),
            webgl("SecurityError"),
            webgl("SecurityError")
        )
    );
}

/// The page with an img that shows (#shown, host id 21: its width and height attributes 100 and 80, laid out 50 x 40 with
/// a border of 1 and a padding of 4) and one without a box (#none, 22: display none, its width attribute 7).
const PAGE_WITH_IMGS: &str = r##"{"href":"file:///site/page.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":21,"t":"img","a":{"id":"shown","width":"100","height":"80"},"c":[]},
  {"i":22,"t":"img","a":{"id":"none","width":"7"},"c":[]}]}]}]}}"##;

/// An img's width and height as Blink gives them (HTMLImageElement::width): an img not in the document, its image's
/// natural size once it has one (0 before), its attribute when it has one; an img that shows, its content box as laid out
/// (its attributes aside); an img without a box, its attribute, else its natural size (0 without an image). Before, an img
/// without a box gave its box's 0 (a preloaded `new Image()`'s width and height, 0 x 0: a page sizing a picture by them
/// laid it out 0 high), and one that showed its attributes.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn an_imgs_width_and_height_are_its_natural_size_until_it_shows_then_its_content_box() {
    let (png, _) = png_4x3();
    let mut w = World::new();
    w.host.files.insert("img/a.png".into(), png);
    w.host.raw_layout.insert("21", "[0,0,50,40,0,0,0,0,0,1,1,1,1,4,4,4,4,48,38,48,38,0,0,-1,0,0]".into());
    w.host.raw_layout.insert("22", "[]".into());
    w.call("__lily_load", PAGE_WITH_IMGS);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const before = [new Image().width, new Image().height];
             const [e, i] = await load('img/a.png'); const loaded = [e, i.width, i.height];
             i.setAttribute('width', '10'); const attributed = [i.width, i.height];
             const shown = document.getElementById('shown'), none = document.getElementById('none');
             return {{ before, loaded, attributed, shown: [shown.width, shown.height], none: [none.width, none.height] }};"
        ),
    );
    assert_eq!(r, r#"{"before":[0,0],"loaded":["load",4,3],"attributed":[10,3],"shown":[40,30],"none":[7,0]}"#);
}

/// An image's EXIF orientation turns it as Chromium shows it (ImageOrientation, "from-image"): its natural size and its
/// pixels, a JPEG's Exif APP1 segment and a PNG's eXIf chunk alike; a half transparent pixel reads back as Skia's
/// premultiplied one gives it ((200, 100, 50, 128) as (199, 100, 50, 128)). (Before: 0 x 0, nothing drawn.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn an_images_exif_orientation_turns_it_as_chromium_shows_it() {
    // 16 x 8, red on the left, blue on the right, orientation 6 (a quarter clockwise): 8 x 16, red above, blue below.
    let rgba: Vec<u8> = (0..8).flat_map(|_| (0..16).flat_map(|x| if x < 8 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })).collect();
    let jpeg = crate::image::tests::jpeg_oriented(&rgba, 16, 8, 6);
    let w = site_with(&[("img/turned.jpg", jpeg), ("img/turned.png", png_oriented_8())]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const [e, j] = await load('img/turned.jpg'); const [f, p] = await load('img/turned.png');
             const near = (s, want) => s.split(',').map(Number).every((v, k) => Math.abs(v - want[k]) <= 24);
             const top = pixels(j, 8, 16).split(',').slice((3 * 8 + 4) * 4, (3 * 8 + 4) * 4 + 4).join(), low = pixels(j, 8, 16).split(',').slice((12 * 8 + 4) * 4, (12 * 8 + 4) * 4 + 4).join();
             return [e, j.naturalWidth, j.naturalHeight, near(top, [255, 0, 0, 255]), near(low, [0, 0, 255, 255]), f, p.naturalWidth, p.naturalHeight, pixels(p, 2, 3)];"
        ),
    );
    assert_eq!(r, format!(r#"["load",8,16,true,true,"load",2,3,"{}"]"#, oriented_8_shown(false)));
}

/// A blob: URL's image draws (its bytes taken as the request starts: revoking the URL at once does not stop it), and a
/// data: URL's whatever type it says (Blink's decoders know a format by its signature). (Before: a blob's drew nothing,
/// a data: URL not typed image/ fired error.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn blob_and_data_url_images_draw() {
    let b64 = crate::image::base64(&png_oriented_8());
    let w = site_with(&[]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const b64 = '{b64}';
             const url = URL.createObjectURL(new Blob([bytesOf(b64)], {{ type: 'image/png' }}));
             const i = new Image(); const done = new Promise((r) => {{ i.onload = () => r('load'); i.onerror = () => r('error'); }});
             i.src = url; URL.revokeObjectURL(url);
             const blob = [await done, i.naturalWidth, i.naturalHeight, pixels(i, 2, 3)];
             const [e, d] = await load('data:application/octet-stream;base64,' + b64);
             return [blob, [e, d.naturalWidth, d.naturalHeight, pixels(d, 2, 3)]];"
        ),
    );
    let shown = oriented_8_shown(false);
    assert_eq!(r, format!(r#"[["load",2,3,"{shown}"],["load",2,3,"{shown}"]]"#));
}

/// A Blob's image is given to the host under its blob: URL as the URL is made, for a style that names it (a div's
/// background: the host draws a CSS image from the bytes it was given only): a raster by its bytes whatever its type
/// says, an SVG typed image/svg+xml; not a Blob that is no image (a script), nor an SVG's text not typed so. Revoking
/// the URL takes nothing back. (Before: only an img loading the URL gave the host its bytes, so a background of a
/// fetched picture's blob: URL stayed blank, as Claude's sign-in challenge's tiles did.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_blob_urls_image_is_given_to_the_host_for_a_style_to_name() {
    let png = png_oriented_8();
    let b64 = crate::image::base64(&png);
    let w = site_with(&[]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const b64 = '{b64}';
             const svgText = '<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"2\"/>';
             const png = URL.createObjectURL(new Blob([bytesOf(b64)], {{ type: 'image/png' }}));
             const untyped = URL.createObjectURL(new Blob([bytesOf(b64)]));
             const script = URL.createObjectURL(new Blob(['console.log(1)'], {{ type: 'text/javascript' }}));
             const svg = URL.createObjectURL(new Blob([svgText], {{ type: 'image/svg+xml' }}));
             const plain = URL.createObjectURL(new Blob([svgText], {{ type: 'text/plain' }}));
             document.body.style.backgroundImage = 'url(' + png + ')';
             URL.revokeObjectURL(png);
             return [png, untyped, script, svg, plain].join(' ');"
        ),
    );
    let urls: Vec<&str> = r.trim_matches('"').split(' ').collect();
    assert_eq!(urls.len(), 5, "{r}");
    assert!(urls.iter().all(|u| u.starts_with("blob:")), "{r}");
    let kept = |url: &str| w.host.kept_images.get(url).and_then(|b| crate::image::unbase64(b.as_bytes()));
    assert_eq!(kept(urls[0]).as_deref(), Some(&png[..]), "the PNG's, typed: {:?}", w.host.kept_images.keys());
    assert_eq!(kept(urls[1]).as_deref(), Some(&png[..]), "the PNG's, untyped: {:?}", w.host.kept_images.keys());
    assert_eq!(kept(urls[2]), None, "a script's");
    assert!(kept(urls[3]).is_some_and(|b| b.starts_with(b"<svg")), "the SVG's: {:?}", w.host.kept_images.keys());
    assert_eq!(kept(urls[4]), None, "an SVG's text typed text/plain");
}

/// A page from the web's img of another origin is asked of the host's network (`fetch.later`: an Electron app's main
/// process, the page's session: its Referer, cookies and webRequest listeners) before the bridge's own (`net`, which an
/// Electron window is granted, and which carries none of them). (Before, a granted `net` took it first: the server here
/// is not the one `net` allows, so the picture failed; on Claude's page, a server checking the Referer refused it.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_page_from_the_webs_picture_of_another_origin_is_asked_of_its_network_first() {
    let png = crate::image::png::encode(&[255u8, 0, 0, 255].repeat(6), 3, 2);
    let mut w = World::granted("capability net https://elsewhere.test");
    w.host.web_pictures.insert("https://pictures.test/a.png".into(), png.clone());
    w.call("__lily_load", r##"{"href":"https://app.test/index.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const [e, i] = await load('https://pictures.test/a.png');
             const img = document.createElement('img'); document.body.appendChild(img);
             const shown = await new Promise((r) => {{ img.onload = () => r('load'); img.onerror = () => r('error'); img.src = 'https://pictures.test/a.png'; }});
             return [e, i.naturalWidth, i.naturalHeight, shown, img.naturalWidth].join(' ');"
        ),
    );
    assert_eq!(r, "\"load 3 2 load 3\"", "asked: {:?}", w.host.ops.iter().filter(|o| o.starts_with("fetch") || o.starts_with("net")).collect::<Vec<_>>());
    let later: Vec<&String> = w.host.asked.iter().filter(|(op, _)| op == "fetch.later").map(|(_, a)| a).collect();
    assert!(!later.is_empty() && later.iter().all(|a| a.contains("\"url\":\"https://pictures.test/a.png\"") && a.contains("\"destination\":\"image\"")), "{later:?}");
}

/// The host keeps such a picture as it comes and tells its size: its bytes never come through the realm, unless a canvas
/// asks for them. One it does not keep comes as bytes, which the bridge reads itself; one that is no picture is an error.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_picture_the_host_keeps_never_comes_through_the_realm() {
    let png = crate::image::png::encode(&[255u8, 0, 0, 255].repeat(6), 3, 2);
    for keeps in [true, false] {
        let mut w = World::granted("capability net https://elsewhere.test");
        w.host.bodies_apart = true;
        w.host.keeps_pictures = keeps;
        w.host.web_pictures.insert("https://pictures.test/a.png".into(), png.clone());
        w.host.web_pictures.insert("https://pictures.test/none".into(), b"no picture".to_vec());
        w.call("__lily_load", r##"{"href":"https://app.test/index.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##);
        w.call("__lily_run", "");
        let shown = settle(
            &w,
            &format!(
                "{IMAGES_JS} const [e, i] = await load('https://pictures.test/a.png'); globalThis.shownPicture = i;
                 const [other] = await load('https://pictures.test/none');
                 return [e, i.naturalWidth, i.naturalHeight, i.complete, other].join(' ');"
            ),
        );
        assert_eq!(shown, "\"load 3 2 true error\"", "kept by the host: {keeps}");
        let asked: Vec<&String> = w.host.asked.iter().filter(|(op, _)| op == "fetch.later").map(|(_, a)| a).collect();
        assert!(asked.iter().any(|a| a.contains(r#""raw":true"#) && a.contains(r#""keep":"https://pictures.test/a.png""#)), "{asked:?}");
        // (What is no picture comes back as bytes, and is offered to the host as an SVG may be.)
        let given = w.host.asked.iter().any(|(op, arg)| op == "image.put" && arg.starts_with("https://pictures.test/a.png"));
        assert_eq!(given, !keeps, "given back to be kept");
        assert!(!w.host.ops.iter().any(|o| o.starts_with("image.bytes")), "asked for by nothing yet");
        let drawn = settle(&w, &format!("{IMAGES_JS} return errors(() => pixels(globalThis.shownPicture, 3, 2));"));
        assert_eq!(drawn, "\"SecurityError\"", "drawn, and the canvas tainted");
        assert!(w.host.ops.iter().any(|o| o.starts_with("image.bytes")), "its bytes come when a canvas draws it");
    }
}

/// A picture of the web that an element's style attribute names (React's `style={{ backgroundImage }}`: Lunar Client's
/// news cards) is asked of the page's network and given to the host to draw, as an img's is; set by a script, or written
/// in an element the parser or innerHTML made. (Before, only an img fetched one: the cards stayed grey.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_picture_of_the_web_a_style_attribute_names_is_fetched() {
    let png = crate::image::png::encode(&[0u8, 0, 255, 255].repeat(6), 3, 2);
    let mut w = World::granted("capability net https://elsewhere.test");
    for name in ["set", "parsed", "inner"] {
        w.host.web_pictures.insert(format!("https://pictures.test/{name}.png"), png.clone());
    }
    w.call("__lily_load", r##"{"href":"https://app.test/index.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[{"i":4,"t":"div","a":{"style":"background-image: url(https://pictures.test/parsed.png)"},"c":[]}]}]}]}}"##);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const d = document.createElement('div'); document.body.appendChild(d);
         d.style.backgroundImage = 'url(\"https://pictures.test/set.png\")';
         document.body.insertAdjacentHTML('beforeend', `<p style='background: url(https://pictures.test/inner.png) center / cover'>x</p>`);
         for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 10));
         return 'ok';",
    );
    assert_eq!(r, "\"ok\"");
    for name in ["set", "parsed", "inner"] {
        let url = format!("https://pictures.test/{name}.png");
        let kept = w.host.kept_images.get(&url).and_then(|b| crate::image::unbase64(b.as_bytes()));
        assert_eq!(kept.as_deref(), Some(&png[..]), "{url}: {:?}", w.host.kept_images.keys());
    }
    // Each asked once, however many elements name it.
    let later = w.host.asked.iter().filter(|(op, a)| op == "fetch.later" && a.contains("set.png")).count();
    assert_eq!(later, 1);
}

/// The picture of the web an svg's `image` names (Speedtest's gauge: its colours, cut by the needle's path) is asked of
/// the page's network and given to the host under the address as written, then each image naming it said to be drawn
/// again; whether the page came with it, a script set it, or innerHTML made it. (Before, nothing asked for it.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_picture_of_the_web_an_svg_image_names_is_fetched() {
    let png = crate::image::png::encode(&[0u8, 0, 255, 255].repeat(6), 3, 2);
    let mut w = World::granted("capability net https://elsewhere.test");
    for name in ["set", "parsed", "inner", "old"] {
        w.host.web_pictures.insert(format!("https://pictures.test/{name}.png"), png.clone());
    }
    w.call("__lily_load", r##"{"href":"https://app.test/index.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[{"i":4,"t":"svg","n":"http://www.w3.org/2000/svg","a":{},"c":[{"i":5,"t":"image","n":"http://www.w3.org/2000/svg","a":{"href":"https://pictures.test/parsed.png"},"c":[]}]}]}]}]}}"##);
    w.call("__lily_run", "");
    let r = settle(
        &w,
        "const svg = document.querySelector('svg'), NS = 'http://www.w3.org/2000/svg';
         for (let i = 0; i < 3; i++) {
           const image = document.createElementNS(NS, 'image'); svg.appendChild(image);
           image.setAttribute('href', 'https://pictures.test/set.png');
         }
         const old = document.createElementNS(NS, 'image');
         old.setAttributeNS('http://www.w3.org/1999/xlink', 'xlink:href', 'https://pictures.test/old.png'); svg.appendChild(old);
         document.body.insertAdjacentHTML('beforeend', `<svg><g><image href=' https://pictures.test/inner.png '></image></g></svg>`);
         svg.setAttribute('href', 'https://pictures.test/not-one.png');
         for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 10));
         return svg.children[0].namespaceURI + ' ' + svg.children[0].localName;",
    );
    assert_eq!(r, "\"http://www.w3.org/2000/svg image\"");
    for name in ["set", "parsed", "inner", "old"] {
        let url = format!("https://pictures.test/{name}.png");
        let kept = w.host.kept_images.get(&url).and_then(|b| crate::image::unbase64(b.as_bytes()));
        assert_eq!(kept.as_deref(), Some(&png[..]), "{url}: {:?}", w.host.kept_images.keys());
        assert_eq!(w.host.asked.iter().filter(|(op, a)| op == "fetch.later" && a.contains(&url)).count(), 1, "{url} asked once");
    }
    assert!(!w.host.asked.iter().any(|(_, a)| a.contains("not-one")));
}

/// createPattern tiles an image's pixels from the user space's origin as its repetition says (null and "" repeat); an
/// unknown repetition is a SyntaxError, a missing one a TypeError, as Blink's. (Before: a pattern filled nothing.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn create_pattern_tiles_an_image() {
    let rgba = [[255u8, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255]].concat();
    let w = site_with(&[("img/p.png", crate::image::png::encode(&rgba, 2, 2))]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const [, i] = await load('img/p.png');
             const fill = (mode) => {{ const c = document.createElement('canvas'); c.width = 5; c.height = 3; const x = c.getContext('2d');
               x.fillStyle = x.createPattern(i, mode); x.fillRect(0, 0, 5, 3); const d = x.getImageData(0, 0, 5, 3).data;
               return [[3, 0], [2, 1], [1, 2], [1, 1]].map(([u, v]) => [...d.subarray((v * 5 + u) * 4, (v * 5 + u) * 4 + 4)].join('/')).join(' '); }};
             const x = document.createElement('canvas').getContext('2d');
             return [fill('repeat'), fill(null), fill(''), fill('no-repeat'), fill('repeat-x'), fill('repeat-y'), errors(() => x.createPattern(i, 'bogus')), errors(() => x.createPattern(i))];"
        ),
    );
    let (g, b, wh, none) = ("0/255/0/255", "0/0/255/255", "255/255/255/255", "0/0/0/0");
    let all = format!("{g} {b} {g} {wh}");
    assert_eq!(
        r,
        format!(r#"["{all}","{all}","{all}","{none} {none} {none} {wh}","{g} {b} {none} {wh}","{none} {none} {g} {wh}","SyntaxError","TypeError"]"#)
    );
}

/// createImageBitmap decodes a Blob's image, in a window and in a worker (turned by its EXIF orientation: "from-image");
/// a Blob that is no image rejects with Blink's InvalidStateError. (Before: every Blob rejected.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn create_image_bitmap_decodes_a_blob_in_windows_and_workers() {
    let b64 = crate::image::base64(&png_oriented_8());
    let w = site_with(&[]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const blob = new Blob([bytesOf('{b64}')], {{ type: 'image/png' }});
             const b = await createImageBitmap(blob);
             const win = [b.width, b.height, pixels(b, 2, 3)];
             let bad; try {{ await createImageBitmap(new Blob(['not an image'])); bad = 'none'; }} catch (e) {{ bad = e.name + ': ' + e.message; }}
             const code = `onmessage = async (e) => {{ const b = await createImageBitmap(e.data); const c = new OffscreenCanvas(b.width, b.height); const x = c.getContext('2d');
               x.drawImage(b, 0, 0); postMessage([b.width, b.height, [...x.getImageData(0, 0, b.width, b.height).data].join(',')]); }};`;
             const worker = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
             const got = await new Promise((resolve) => {{ worker.onmessage = (e) => resolve(e.data); worker.postMessage(blob); }});
             return [win, bad, got];"
        ),
    );
    let shown = oriented_8_shown(false);
    assert_eq!(
        r,
        format!(
            r#"[[2,3,"{shown}"],"InvalidStateError: Failed to execute 'createImageBitmap' on 'Window': The source image could not be decoded.",[2,3,"{shown}"]]"#
        )
    );
}

/// createImageBitmap of an img keeps its pixels as they show, and flips them for imageOrientation "flipY". (Before: it
/// rejected: the img had no size.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn create_image_bitmap_of_an_image_keeps_its_pixels_and_flips() {
    let w = site_with(&[("img/t.png", png_oriented_8())]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const [, i] = await load('img/t.png');
             const made = async (o) => {{ const b = await createImageBitmap(i, o); return [b.width, b.height, pixels(b, 2, 3)]; }};
             return [await made(), await made({{ imageOrientation: 'flipY' }})];"
        ),
    );
    assert_eq!(r, format!(r#"[[2,3,"{}"],[2,3,"{}"]]"#, oriented_8_shown(false), oriented_8_shown(true)));
}

/// A broken img (its file missing, or no image) fires error, and a canvas throws for it as Blink's usability check does
/// (InvalidStateError: drawImage, createPattern, createImageBitmap); decode() rejects it (EncodingError), and one
/// pending when another request replaces it, and resolves a good one once loaded. An img with no src, or an empty one,
/// draws nothing and throws nothing. (Before: a missing file of the site loaded, and nothing threw or rejected.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_broken_image_throws_when_drawn_and_decode_rejects_it() {
    let (png, _) = png_4x3();
    let w = site_with(&[("img/a.png", png), ("img/notes.txt", b"not an image".to_vec())]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const x = document.createElement('canvas').getContext('2d');
             const settled = (p) => p.then(() => 'resolved', (e) => e.name);
             const out = {{}};
             for (const src of ['img/missing.png', 'img/notes.txt']) {{
               const [e, i] = await load(src);
               const bitmap = await settled(createImageBitmap(i));
               out[src] = [e, i.complete, i.naturalWidth, errors(() => x.drawImage(i, 0, 0)), errors(() => x.createPattern(i, 'repeat')), bitmap, await settled(i.decode())].join();
             }}
             const [, good] = await load('img/a.png');
             out.good = await settled(good.decode());
             const p = new Image(); p.src = 'img/a.png'; const waiting = settled(p.decode()); p.src = 'img/notes.txt';
             out.replaced = await waiting;
             const q = new Image(); q.src = 'img/a.png'; out.pending = await q.decode().then(() => [q.complete, q.naturalWidth].join(), (e) => e.name);
             const none = new Image();
             out.none = [errors(() => x.drawImage(none, 0, 0)), x.createPattern(none, 'repeat'), await settled(none.decode())].join();
             const [ev, empty] = await load('');
             out.empty = [ev, errors(() => x.drawImage(empty, 0, 0)), x.createPattern(empty, 'repeat'), empty.currentSrc].join();
             return out;"
        ),
    );
    let broken = "error,true,0,InvalidStateError,InvalidStateError,InvalidStateError,EncodingError";
    let expected = format!(
        r#"{{"img/missing.png":"{broken}","img/notes.txt":"{broken}","good":"resolved","replaced":"EncodingError","pending":"true,4","none":"none,,EncodingError","empty":"error,none,,"}}"#
    );
    assert_eq!(r, expected);
}

/// From a host that tells no image's size but whether it has the file, a missing image errors without its bytes being
/// asked for (an Electron app's main process would ask its handler for it a second time), and a present one is read.
/// (Before: `fetch` was asked first, the missing image's included.)
#[test]
fn a_missing_image_is_not_fetched_when_the_host_says_it_has_no_such_file() {
    let mut w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVAS);
    w.call("__lily_run", "");
    let before = w.host.ops.len();
    let r = settle(&w, &format!("{IMAGES_JS} const [e, i] = await load('/img/missing.png'); return [e, i.complete, i.naturalWidth];"));
    assert_eq!(r, r#"["error",true,0]"#);
    let asked: Vec<&String> = w.host.ops[before..].iter().filter(|o| *o == "image.size" || *o == "resource.exists" || *o == "fetch").collect();
    assert_eq!(asked, ["image.size", "resource.exists"]);
    let (png, _) = png_4x3();
    w.host.files.insert("img/a.png".into(), png);
    w.host.no_image_size = true;
    let r = settle(&w, &format!("{IMAGES_JS} const [e, i] = await load('/site/img/a.png'); return [e, i.naturalWidth, i.naturalHeight];"));
    assert_eq!(r, r#"["load",4,3]"#);
}

/// srcset is chosen as Chromium chooses (its SelectionLogic): the density nearest to the device's pixel ratio, src
/// counting as 1x; widths against `sizes`, the viewport's width (400) without it, the natural size the file's over the density. currentSrc is the URL chosen. (Before: currentSrc was the src attribute's URL, and srcset alone loaded nothing.)
#[test]
fn srcset_chooses_the_image_and_current_src_says_which() {
    let (png, _) = png_4x3();
    let w = site_with(&[("img/a.png", png), ("img/p.png", crate::image::png::encode(&[0; 16], 2, 2))]);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const said = async (src, srcset) => {{ const [e, i] = await load(src, srcset); return [e, i.currentSrc.slice(13), i.naturalWidth].join(); }};
             return [await said('img/a.png', 'img/p.png 2x'), await said(null, 'img/p.png 1x, img/a.png 2x'), await said(null, 'img/p.png 200w, img/a.png 800w'),
               await said(null, 'img/p.png 100w, img/a.png 300w')];"
        ),
    );
    assert_eq!(r, r#"["load,img/a.png,4","load,img/p.png,2","load,img/a.png,2","load,img/a.png,5"]"#);
}

/// An img in a picture shows its first source that is for the window and of a type drawn here, chosen again as a source
/// comes, goes or changes; its natural size is its file's over the density it was chosen for. (Measured in Chromium.)
#[test]
fn a_pictures_sources_and_sizes_choose_the_image() {
    let picture = |w: u32, h: u32| crate::image::png::encode(&vec![9; (w * h * 4) as usize], w, h);
    let w = site_with(&[("4.png", picture(40, 10)), ("8.png", picture(80, 20)), ("12.png", picture(121, 31))]);
    let r = settle(
        &w,
        r#"const said = (i) => [i.currentSrc.split('/').pop(), i.naturalWidth, i.naturalHeight].join(' ');
           const wait = () => new Promise((r) => setTimeout(r, 60));
           const put = async (html, change) => {
             const d = document.createElement('div'); d.innerHTML = html; document.body.append(d);
             const i = d.querySelector('img'); await wait();
             if (!change) return said(i);
             let loads = 0; i.addEventListener('load', () => loads++);
             const before = said(i); change(d, i); await wait();
             return `${before} > ${said(i)} (${loads})`;
           };
           const source = (srcset) => { const s = document.createElement('source'); s.srcset = srcset; return s; };
           return [
             await put('<img src=4.png srcset="8.png 2x, 12.png 3x">'),
             await put('<img srcset="12.png 3x">'),
             await put('<img srcset="8.png 1.5x">'),
             await put('<img src=4.png srcset="4.png 40w, 8.png 80w" sizes="40px">'),
             await put('<img srcset="4.png 40w, 8.png 80w" sizes="(max-width: 1px) 1px, (min-width: 100px) calc(100vw - 100vw + 20px), 100vw">'),
             await put('<picture><source media="(max-width: 10px)" srcset=12.png><source media="(min-width: 10px)" srcset="4.png, 8.png 2x"><img src=12.png></picture>'),
             await put('<picture><source type="image/jxl" srcset=12.png><source type="image/png" srcset=8.png><img src=4.png></picture>', (d) => { d.querySelectorAll('source')[1].srcset = '4.png'; }),
             await put('<picture><source srcset="8.png 2x"><img></picture>', (d) => d.querySelector('source').remove()),
             await put('<picture><source media="(min-width: 10px)" srcset=8.png><img src=4.png></picture>', (d) => { d.querySelector('source').media = '(max-width: 10px)'; }),
             await put('<picture><img src=4.png></picture>', (d) => d.firstChild.prepend(source('8.png 2x'))),
             await put('<picture><img src=4.png><source srcset=8.png></picture>'),
             await put('<img srcset="4.png 40w, 8.png 80w" sizes="10px">', (d, i) => { i.sizes = '80px'; }),
             await put('<img src=4.png>', (d, i) => { const p = document.createElement('picture'); p.append(source('8.png')); d.append(p); p.append(i); }),
             await put('<picture><source srcset=""><source><img src=4.png></picture>'),
           ].join('\n');"#,
    );
    let want = [
        "4.png 40 10", "12.png 40 10", "8.png 53 13", "4.png 40 10", "4.png 20 5", "4.png 40 10",
        "8.png 80 20 > 4.png 40 10 (1)", "8.png 40 10 >  0 0 (0)", "8.png 80 20 > 4.png 40 10 (1)", "4.png 40 10 > 8.png 40 10 (1)",
        "4.png 40 10", "4.png 10 2 > 8.png 80 20 (1)", "4.png 40 10 > 8.png 80 20 (1)", "4.png 40 10",
    ];
    assert_eq!(r, format!("{:?}", want.join("\n")));
}

/// Decoded images are kept by URL within a budget of the world's room: eight 1024 x 1024 images drawn in turn into a
/// world of 64 MiB (32 MiB of pixels in all) neither kill the world nor fail to draw; the first, let go of by then, is
/// decoded again. (Before: nothing was drawn.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn decoded_images_past_the_budget_are_dropped_not_the_world() {
    let files: Vec<(String, Vec<u8>)> = (0..8u8)
        .map(|k| {
            let rgba: Vec<u8> = [k * 30, 255 - k * 30, 7, 255].repeat(1024 * 1024);
            (format!("img/big{k}.png"), crate::image::png::encode(&rgba, 1024, 1024))
        })
        .collect();
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let w = site_with(&files);
    let r = settle(
        &w,
        &format!(
            "{IMAGES_JS} const out = [];
             for (const k of [0, 1, 2, 3, 4, 5, 6, 7, 0]) {{ const [e, i] = await load(`img/big${{k}}.png`); out.push(e + ' ' + i.naturalWidth + ' ' + pixels(i, 1, 1)); }}
             return out;"
        ),
    );
    let want: Vec<String> = [0u8, 1, 2, 3, 4, 5, 6, 7, 0].iter().map(|k| format!("\"load 1024 {},{},7,255\"", k * 30, 255 - k * 30)).collect();
    assert_eq!(r, format!("[{}]", want.join(",")));
}

/// A 2D context's paths are filled (beginPath, arc, fill), with soft edges, by the nonzero or the even-odd rule, and a
/// Path2D through the transform (canvas2d.rs).
#[test]
fn paths_are_filled_with_their_rule() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "var c = document.createElement('canvas'); c.width = 40; c.height = 20; var x = c.getContext('2d');
         var at = (px, py) => Array.from(x.getImageData(px, py, 1, 1).data).join(',');
         x.fillStyle = 'rgb(255 0 0)'; x.beginPath(); x.arc(10, 10, 6.5, 0, Math.PI * 2); x.fill();
         var edge = x.getImageData(16, 10, 1, 1).data[3];
         x.beginPath(); x.rect(22, 2, 16, 16); x.rect(26, 6, 8, 8); x.fillStyle = '#0000ff'; x.fill('evenodd');
         var hole = at(30, 10), ring = at(23, 10);
         var p = new Path2D(); p.moveTo(0, 0); p.lineTo(4, 0); p.lineTo(4, 4); p.closePath();
         x.translate(0, 16); x.fillStyle = '#00ff00'; x.fill(p);
         [at(10, 10), at(1, 1), edge > 40 && edge < 215, hole, ring, at(3, 17), at(0, 19)].join('|')",
    );
    assert_eq!(r, "255,0,0,255|0,0,0,0|true|0,0,0,0|0,0,255,255|0,255,0,255|0,0,0,0");
}

/// createLinearGradient and createRadialGradient fill with their stops, through the transform; addColorStop checks its
/// offset (Kassina's swirls: radial gradients from a colour at .34 to transparent).
#[test]
fn gradients_fill_with_their_stops() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "var c = document.createElement('canvas'); c.width = 21; c.height = 21; var x = c.getContext('2d');
         var at = (px, py) => Array.from(x.getImageData(px, py, 1, 1).data).join(',');
         var g = x.createRadialGradient(10.5, 10.5, 0, 10.5, 10.5, 10);
         g.addColorStop(0, 'rgb(0 0 255 / .5)'); g.addColorStop(1, 'rgb(0 0 255 / 0)');
         x.fillStyle = g; x.fillRect(0, 0, 21, 21);
         var r = [at(10, 10), x.getImageData(15, 10, 1, 1).data[3], at(0, 0)];
         x.clearRect(0, 0, 21, 21);
         var l = x.createLinearGradient(0, 0, 20, 0); l.addColorStop(0, '#000000'); l.addColorStop(1, '#ffffff');
         x.fillStyle = l; x.fillRect(0, 0, 21, 1);
         r.push(x.getImageData(0, 0, 1, 1).data[0], x.getImageData(10, 0, 1, 1).data[0], x.getImageData(20, 0, 1, 1).data[0]);
         var e = (f) => { try { f(); return 'none'; } catch (err) { return err.name; } };
         r.push(e(() => g.addColorStop(1.5, 'red')), e(() => x.createRadialGradient(0, 0, -1, 0, 0, 1)), e(() => new CanvasGradient()));
         r.join('|')",
    );
    assert_eq!(r, "0,0,255,128|64|0,0,0,0|6|134|255|IndexSizeError|IndexSizeError|TypeError");
}

/// globalAlpha and globalCompositeOperation: source-over, lighter (added), copy, destination-out, multiply, screen; an
/// alpha out of 0..1 and an unknown operator are ignored.
#[test]
fn fills_are_composed_by_the_operator_and_the_alpha() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "var c = document.createElement('canvas'); c.width = 6; c.height = 1; var x = c.getContext('2d');
         var at = (px) => Array.from(x.getImageData(px, 0, 1, 1).data).join(',');
         var cell = (i, base, op, top, alpha) => {
           x.globalCompositeOperation = 'source-over'; x.globalAlpha = 1; x.fillStyle = base; x.fillRect(i, 0, 1, 1);
           x.globalCompositeOperation = op; x.globalAlpha = alpha; x.fillStyle = top; x.beginPath(); x.rect(i, 0, 1, 1); x.fill();
         };
         cell(0, 'rgb(100 0 0)', 'source-over', 'rgb(0 0 200)', 0.5);
         cell(1, 'rgb(100 0 0)', 'lighter', 'rgb(100 50 0)', 1);
         cell(2, 'rgb(0 0 255)', 'destination-out', '#000000', 0.5);
         cell(3, 'rgb(128 128 128)', 'multiply', 'rgb(128 128 128)', 1);
         cell(4, 'rgb(128 128 128)', 'screen', 'rgb(128 128 128)', 1);
         var r = [0, 1, 2, 3, 4].map(at);
         x.globalAlpha = 1; x.globalCompositeOperation = 'copy'; x.fillStyle = 'rgb(0 255 0 / .5)'; x.fillRect(5, 0, 1, 1);
         r.push(at(0), at(5));
         x.globalAlpha = 2; x.globalCompositeOperation = 'no-such-operator';
         r.push(x.globalAlpha, x.globalCompositeOperation);
         r.join('|')",
    );
    // (copy leaves only what it filled: the cell at 0 cleared.)
    assert_eq!(r, "50,0,100,255|200,50,0,255|0,0,255,128|64,64,64,255|192,192,192,255|0,0,0,0|0,255,0,128|1|copy");
}

/// drawImage from one canvas into another, stretched: bilinear with imageSmoothingEnabled (Kassina paints its swirls
/// small and stretches them), the nearest pixel without; through globalAlpha and the operator.
#[test]
fn draw_image_is_smoothed_as_asked() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "var s = document.createElement('canvas'); s.width = 2; s.height = 1; var sx = s.getContext('2d');
         sx.fillStyle = '#000000'; sx.fillRect(0, 0, 1, 1); sx.fillStyle = '#ffffff'; sx.fillRect(1, 0, 1, 1);
         var c = document.createElement('canvas'); c.width = 8; c.height = 2; var x = c.getContext('2d');
         x.drawImage(s, 0, 0, 8, 1);
         x.imageSmoothingEnabled = false; x.drawImage(s, 0, 1, 8, 1);
         var row = (y) => Array.from({ length: 8 }, (_, i) => x.getImageData(i, y, 1, 1).data[0]);
         var soft = row(0), hard = row(1);
         var rising = soft.every((v, i) => i === 0 || v >= soft[i - 1]);
         x.imageSmoothingEnabled = true; x.globalCompositeOperation = 'lighter'; x.globalAlpha = 0.5; x.drawImage(s, 0, 1, 8, 1);
         [soft[0], soft[7], rising, soft[3] > 0 && soft[4] < 255, hard.join(','), x.getImageData(0, 1, 1, 1).data[0], x.getImageData(7, 1, 1, 1).data[0]].join('|')",
    );
    assert_eq!(r, "0|255|true|true|0,0,0,0,255,255,255,255|0|255");
}

/// What the dot grid of Kassina's background takes at 1080p and 4K, piece by piece, timed from Rust (the page's clock
/// does not move in a test world). Run in release, ignored.
#[test]
#[ignore]
fn dot_grid_draw_time() {
    for (w_, h_) in [(1920, 1080), (3840, 2160)] {
        let w = World::new();
        w.call("__lily_load", PAGE);
        w.call("__lily_run", "");
        w.eval(&format!(
            "globalThis.W = {w_}; globalThis.H = {h_}; const c = document.createElement('canvas'); c.width = W; c.height = H; globalThis.d = c.getContext('2d');"
        ));
        let time = |code: &str| {
            let t = std::time::Instant::now();
            for _ in 0..5 {
                w.eval(code);
            }
            t.elapsed().as_secs_f64() * 1000.0 / 5.0
        };
        let clear = time("d.clearRect(0, 0, W, H);");
        let path = time("d.beginPath(); for (let y = 12; y < H; y += 24) for (let x = 12; x < W; x += 24) { d.moveTo(x + 1.5, y); d.arc(x, y, 1.5, 0, Math.PI * 2); }");
        let fill = time("d.fillStyle = 'rgb(255 255 255 / .18)'; d.fill();");
        let lit = time("d.globalCompositeOperation = 'lighter'; d.fillStyle = 'rgb(120 200 255 / .9)'; for (let k = 0; k < 40; k++) { d.beginPath(); d.arc(12 + 24 * k, 12, 3, 0, Math.PI * 2); d.fill(); } d.globalCompositeOperation = 'source-over';");
        println!("{w_}x{h_}: clear {clear:.2} ms, path {path:.2} ms, fill {fill:.2} ms, 40 lit {lit:.2} ms, total {:.2} ms", clear + path + fill + lit);
    }
}
