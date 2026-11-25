//! Canvas and WebAssembly from Rust alone: the canvas's serializations (PNG and JPEG decoded by the crate's own test
//! decoders), image data, OffscreenCanvas in a worker, the taint of an image of another origin, bounded sizes; and
//! WebAssembly as each engine has it (V8: compiled, streamed, in workers, within the world's limits; QuickJS: absent,
//! with an error that says which bridge has it).

use super::*;

fn unbase64(s: &str) -> Vec<u8> {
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
         r.data = errors(...drawn(await load('data:image/png;base64,iVBORw0KGgo=')));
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
    let shown = w.host.canvases.iter().rev().find(|a| a.starts_with("20 ")).expect("the host shows the placeholder");
    let parts: Vec<&str> = shown.split(' ').collect();
    assert_eq!((parts[1], parts[2]), ("4", "2"));
    assert_eq!(&unbase64(parts[3])[..4], &[0, 0, 255, 255]);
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
    let w = World::new();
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
               WebAssembly.validate(bytes), WebAssembly.validate(new Uint8Array([0, 1, 2])), WebAssembly.Module.name, WebAssembly.Memory.length];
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
            r#"[5,42,42,65536,true,true,"add:function mem:memory g:global",true,false,"Module",1,131072,true,2,2,9,3,true,10,"#,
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
    let w = World::new();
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
#[test]
fn webassembly_stays_within_the_worlds_memory_and_time() {
    // A world of 64 MB: 1024 pages for its memories, modules of at most 16 MB.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let used_before = unsafe { lfjs_memory_used(w.js) };
    let out = w.eval(&format!(
        "var errors = (f) => {{ try {{ f(); return 'none'; }} catch (e) {{ return e.name + ': ' + e.message; }} }};
         var grow = new WebAssembly.Instance(new WebAssembly.Module({})).exports;
         var r = [grow.grow(100), grow.mem.buffer.byteLength === 101 * 65536, grow.grow(5000), grow.mem.buffer.byteLength === 101 * 65536];
         r.push(errors(() => new WebAssembly.Memory({{ initial: 2000 }})));
         var m = new WebAssembly.Memory({{ initial: 1 }});
         r.push(errors(() => m.grow(1100)));
         var big = new WebAssembly.Memory({{ initial: 160 }});
         r.push(errors(() => new ArrayBuffer(100 << 20)));
         r.join('|')",
        js_bytes(GROW_MODULE)
    ));
    let r: Vec<&str> = out.split('|').collect();
    assert_eq!(&r[..4], &["1", "true", "-1", "true"], "{out}");
    assert!(r[4].starts_with("RangeError: WebAssembly.Memory(): Out of memory"), "{}", r[4]);
    assert!(r[5].starts_with("RangeError:"), "{}", r[5]);
    assert!(r[6].starts_with("RangeError:"), "{}", r[6]);
    // The memories count in the world's memory.
    let used_after = unsafe { lfjs_memory_used(w.js) };
    // (the heap's garbage comes and goes: the memories' 17 MB, give or take what a collection took)
    assert!(used_after >= (160 + 100) * 65536 + (1 << 20), "{used_before} -> {used_after}");
    // A module bigger than the world's bound (a quarter of 64 MB) is refused.
    let big = w.eval(
        "var b = new Uint8Array(17 << 20); b.set([0, 97, 115, 109, 1, 0, 0, 0, 0, 0x80, 0x80, 0x80, 8, 1, 120]);
         (() => { try { new WebAssembly.Module(b); return 'none'; } catch (e) { return e.name + ': ' + e.message; } })()",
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
fn a_world_past_its_memory_is_stopped_not_killed() {
    let w = World::with_memory(64 << 20);
    unsafe { lfjs_set_budget(w.js, 20_000) };
    w.call("__lily_load", PAGE);
    // The JS heap: V8's heap limit stops the script instead of ending the process.
    let code = "(() => { const a = []; for (;;) a.push(new Array(100000).fill(1.5)); })()";
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"heap.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_INTERRUPTED);
    assert!(w.error().contains("out of memory"), "{}", w.error());
    assert_eq!(w.eval("1 + 1"), "2");
    // Many ArrayBuffers kept: refused past the limit (a RangeError the script can catch).
    let out = w.eval("(() => { const kept = []; try { for (let i = 0; i < 1000; i++) kept.push(new ArrayBuffer(1 << 20)); return 'none'; } catch (e) { return e.name + ' ' + kept.length; } })()");
    assert!(out.starts_with("RangeError ") && out[11..].parse::<usize>().unwrap() < 64, "{out}");
    assert_eq!(w.eval("1 + 1"), "2");
    // WebAssembly memories grown by modules themselves past the limit: the script is stopped while it runs (checked every
    // 20 ms) or, quicker than that, refused its next instance (no room left); either way it goes no further.
    let code = format!(
        "globalThis.kept = []; for (let i = 0; i < 64; i++) {{ const e = new WebAssembly.Instance(new WebAssembly.Module({})).exports; while (e.grow(64) !== -1); kept.push(e); }}",
        js_bytes(GROW_MODULE)
    );
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"grow.js".as_ptr(), 0) };
    assert!(
        (status == LFJS_INTERRUPTED && w.error().contains("out of memory"))
            || (status == LFJS_EXCEPTION && w.error().starts_with("RangeError: WebAssembly.Instance(): Out of memory")),
        "{status} {}",
        w.error()
    );
    let used = unsafe { lfjs_memory_used(w.js) };
    assert!(used < 3 * (64 << 20), "{used}");
    // Still over (the memories are kept): nothing runs any more (the host frees the world, as a browser closes a tab).
    let status = unsafe { lfjs_eval(w.js, "1".as_ptr().cast(), 1, c"x.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_INTERRUPTED);
    assert!(w.error().contains("out of memory"), "{}", w.error());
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
    let out = w.eval(&format!(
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
