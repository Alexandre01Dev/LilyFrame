//! A bitmap's pixels are an array of the page's realm, another site's picture among them: a built-in a page replaced is
//! handed what it is called on and given. The rules are 0864-canvas.js's (its comment "Pixels"); this reads the sources for
//! them, so that the line that breaks one is found as it is written, whether or not a test's page goes through it. A name
//! that carries pixels ends in `px` (`px32`: seen as words), and:
//! - nothing is asked of it but its elements (`px[i]`): no property, no method, no `instanceof`, not spread nor iterated;
//! - it is given to the functions of `TAKERS` alone, and put in no array;
//! - what makes pixels gives them such a name, and only 0864-canvas.js's own functions call a typed array's constructor;
//! - an object that holds it begins with `__proto__: null`.
//!
//! A line that must do otherwise says why, in a comment that begins with `(pixels: `.

/// The files that take a canvas's pixels. (media.js, a film's picture: not yet.)
const FILES: &[(&str, &str)] = &[
    ("03-html.js", include_str!("../dom/js/03-html.js")),
    ("07-window.js", include_str!("../dom/js/07-window.js")),
    ("0864-canvas.js", include_str!("../dom/js/0864-canvas.js")),
    ("0865-workers.js", include_str!("../dom/js/0865-workers.js")),
    ("09-host.js", include_str!("../dom/js/09-host.js")),
    ("webgl.js", include_str!("../webgl.js")),
];

/// What may be given pixels: the functions of 0864-canvas.js's block and those whose own parameter is named as pixels are
/// (so that they are read here too), and native ones.
const TAKERS: &[&str] = &[
    "copyPixels", "pixelWords", "fillWords", "copyRows", "protoOf", "sourceOf", "blend", "encodeBitmap", "makeImageBitmap", "showFrame", "show",
    "showCanvas", "postFrame", "canvasPixels", "if", // (`if (px)`)
    "binaryOfView", "nativeBase64", "hostCallBytes", "canvasFill", "canvasImage", "image", "imageDecode", "svgDraw", "native",
];

/// What makes pixels, or gives those there are.
const MAKERS: &[&str] = &["newPixels(", "pixelArray(", "copyPixels(", "pixelWords(", "bitmapOf(", "pixelsOf(", "canvasPixels("];

const fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn carries(name: &str) -> bool {
    name.ends_with("px") || name.ends_with("px32")
}

/// A line's code: its strings' insides and its comment blanked, a template's `${}` kept.
fn code(line: &str) -> String {
    let (mut out, mut quote, mut depth) = (Vec::new(), 0u8, Vec::new());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == b'\\' {
                out.extend(b"  ");
                i += 2;
                continue;
            }
            if quote == b'`' && c == b'$' && bytes.get(i + 1) == Some(&b'{') {
                depth.push(0);
                quote = 0;
                out.extend(b" (");
                i += 2;
                continue;
            }
            if c == quote {
                quote = 0;
            }
            out.push(if c == b'\'' || c == b'"' || c == b'`' { b'"' } else { b' ' });
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        } else if matches!(c, b'\'' | b'"' | b'`') {
            quote = c;
            out.push(b'"');
        } else {
            match (c, depth.last_mut()) {
                (b'{', Some(d)) => *d += 1,
                (b'}', Some(0)) => {
                    depth.pop();
                    quote = b'`';
                    out.push(b')');
                    i += 1;
                    continue;
                }
                (b'}', Some(d)) => *d -= 1,
                _ => {}
            }
            out.push(if c.is_ascii() { c } else { b' ' });
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// The bracket `before` (of the code up to a place) leaves open, and what is before it.
fn open_bracket(before: &str) -> Option<(char, &str)> {
    let mut closed = 0;
    for (i, c) in before.char_indices().rev() {
        match c {
            ')' | ']' | '}' => closed += 1,
            '(' | '[' | '{' if closed > 0 => closed -= 1,
            '(' | '[' | '{' => return Some((c, before[..i].trim_end())),
            _ => {}
        }
    }
    None
}

fn last_name(s: &str) -> &str {
    let from = s.bytes().rposition(|c| !is_name(c)).map_or(0, |i| i + 1);
    &s[from..]
}

/// What a file does with pixels against the rules: a line's number, the rule and the line.
fn faults(text: &str) -> Vec<(usize, String)> {
    let mut faults = Vec::new();
    let mut before_line = String::new(); // (an object or a call may have begun some lines before)
    let mut block = false;
    for (n, line) in text.lines().enumerate() {
        // The functions the rules leave it to: 0864-canvas.js's own.
        if line.starts_with("  const PX = Object.freeze({") {
            block = true;
        } else if line.starts_with("  const drawing = ") {
            block = false;
        }
        let line_code = code(line);
        if block || line.contains("// (pixels: ") || line_code.trim().is_empty() {
            continue;
        }
        let mut fault = |what: &str| faults.push((n + 1, format!("{what}: {}", line.trim())));
        let start = before_line.len();
        before_line.push_str(&line_code);
        before_line.push('\n');
        let all = before_line.clone();
        let mut i = start;
        while i < all.len() {
            if !is_name(all.as_bytes()[i]) {
                i += 1;
                continue;
            }
            let end = all[i..].bytes().position(|c| !is_name(c)).map_or(all.len(), |k| i + k);
            let (name, after) = (&all[i..end], all[end..].trim_start());
            // (What is before the whole of `s.px`.)
            let whole = i - all[..i].bytes().rev().take_while(|&c| is_name(c) || c == b'.').count();
            let whole = whole + all[whole..i].bytes().take_while(|&c| c == b'.').count();
            let before = all[..whole].trim_end();
            i = end;
            if matches!(name, "Uint8ClampedArray" | "Uint32Array") && last_name(before) == "new" && !(name == "Uint32Array" && !after.contains(".buffer")) {
                fault("a typed array's constructor, which the page may replace");
            }
            if !carries(name) || name.bytes().next().is_some_and(|c| c.is_ascii_digit()) {
                continue;
            }
            if after.starts_with('.') || after.starts_with("?.") {
                fault("asked of pixels");
            }
            if all[..whole].ends_with("...") || matches!(last_name(before), "of" | "in") || after.starts_with("instanceof") {
                fault("pixels iterated, or asked for their class");
            }
            // (`px: 1`, a unit's; `s.px = null`, `const px = ...`, a parameter's name: nothing is given.)
            let unit = after.starts_with(':') && after[1..].trim_start().starts_with(|c: char| c.is_ascii_digit());
            match open_bracket(&all[..whole]) {
                // (Not `px[...]`'s own index, nor a list of names, `const [px, py] = `.)
                Some(('[', to)) if !carries(last_name(to)) && !after.starts_with('[') && !matches!(last_name(to), "let" | "const") => {
                    let read = before.ends_with('[') || before.ends_with(',');
                    let ends = after.starts_with(']') || after.starts_with(',');
                    if read && ends {
                        fault("pixels put in an array");
                    }
                }
                Some(('{', to)) if !unit && (after.starts_with(':') || ((before.ends_with('{') || before.ends_with(',')) && (after.starts_with(',') || after.starts_with('}')))) => {
                    let object = all[to.len()..].trim_start().trim_start_matches('{').trim_start();
                    if !object.starts_with("__proto__: null") {
                        fault("an object with pixels and a prototype");
                    }
                }
                Some(('(', to)) if before.ends_with(['(', ',', ':', '?']) && after.starts_with([',', ')', ':']) => {
                    let taker = last_name(to);
                    let declared = all[to.len()..].find("=>").is_some_and(|k| !all[to.len()..to.len() + k].contains(')') || all[to.len()..to.len() + k].trim_end().ends_with(')'));
                    let function = last_name(to[..to.len() - taker.len()].trim_end()) == "function";
                    // (`apply` of a getter taken as the DOM started.)
                    let taken = taker == "apply" && all[to.len()..].trim_start().starts_with("(S.byteLength, ");
                    if !(TAKERS.contains(&taker) || taken || function || (declared && taker.is_empty())) {
                        fault(&format!("pixels given to {taker:?}"));
                    }
                }
                _ => {}
            }
        }
        // What is made is named as what it is.
        for maker in MAKERS {
            for (at, _) in line_code.match_indices(maker) {
                let before = line_code[..at].trim_end();
                if line_code[..at].bytes().next_back().is_some_and(is_name) || !before.ends_with('=') || before.ends_with("=>") {
                    continue;
                }
                let to = last_name(before[..before.len() - 1].trim_end());
                if !carries(to) && !matches!(to, "data" | "bitmapOf") {
                    fault(&format!("pixels named {to:?}"));
                }
            }
        }
        if let Some(at) = line_code.find(".px;").or_else(|| line_code.find(".px,")) {
            let before = line_code[..at].trim_end_matches(|c: char| is_name(c as u8) || c == '.').trim_end();
            if let Some(name) = before.strip_suffix('=').map(|b| last_name(b.trim_end())).filter(|name| !carries(name)) {
                fault(&format!("pixels named {name:?}"));
            }
        }
        if line_code.trim_end().ends_with(';') || line_code.trim_end().ends_with('{') && !line_code.trim_end().ends_with("({") {
            before_line.clear();
        }
    }
    faults
}

#[test]
fn no_pixels_are_handed_to_what_a_page_may_replace() {
    let mut found = String::new();
    for (name, text) in FILES {
        for (n, what) in faults(text) {
            found.push_str(&format!("{name}:{n}: {what}\n"));
        }
    }
    assert!(found.is_empty(), "0864-canvas.js's rules (its comment \"Pixels\"), or say why in a comment `(pixels: ...)`:\n{found}");
}

/// What it is there to find is found, and what the code does is not.
#[test]
fn the_reading_finds_what_would_hand_them() {
    for bad in [
        "const n = px.length;",
        "decodedBytes -= e.px.length;",
        "const b = s.px.buffer;",
        "const copy = spx === px ? spx.slice() : spx;",
        "px.set(spx.subarray(a, b), c);",
        "pixelWords(px).fill(1); px32.fill(1);",
        "out.push(px);",
        "out.push({ element, px: s.px, w: s.w });",
        "out.push({ element, px, w });",
        "bitmapSlots.set(b, { px, w, h, clean });",
        "bitmapSlots.set(b, { w,\n h, px });",
        "const list = [px, 1];",
        "slotApply(set, out, [s.px]);",
        "s.px = new Uint8ClampedArray(n);",
        "const out = new Uint32Array(px.buffer);",
        "const live = !(src.px instanceof Uint8ClampedArray);",
        "const all = [...px];",
        "for (const v of px) sum += v;",
        "const out = pixelArray(w, h, what);",
        "const data32 = s.px;",
        "const copy = Uint8Array.from(px);",
        "Object.assign(target, px);",
        "say(`${px.length} bytes`);",
    ] {
        assert!(!faults(bad).is_empty(), "not found: {bad}");
    }
    for good in [
        "const px = bitmapOf(s);",
        "if (!px || !p.px) return;",
        "px[i] = spx[k]; px[i + 1] = (g * a + px[i + 1] * k) / oa;",
        "blend(px, i, spx[k], spx[k + 1], spx[k + 2], (spx[k + 3] / 255) * galpha);",
        "N.canvasImage(px, s.w, spx === px ? copyPixels(spx, n) : spx, src.w, spec);",
        "patternImages.set(pattern, { __proto__: null, px: some ? copyPixels(src.px, n) : null, w: src.w });",
        "const FONT_UNITS = { px: 1, pt: 4 / 3 };",
        "// px.length would be the page's",
        "throw fail(`px.length`);",
        "const n = px.length; // (pixels: a style's, in CSS pixels)",
        "function encodeBitmap(px, w, h) {",
        "const sourceOf = (px, w) => ({ __proto__: null, px, w });",
        "return makeImageBitmap(transfer ? s.px : copyPixels(s.px, n), s.w, s.h, s.clean);",
    ] {
        assert!(faults(good).is_empty(), "found where there is none: {good}: {:?}", faults(good));
    }
}
