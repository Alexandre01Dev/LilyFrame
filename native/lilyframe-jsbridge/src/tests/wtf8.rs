//! A JS string's lone surrogates through every way a page hands text to the bridge (the audit's M4): QuickJS keeps them
//! as WTF-8, which is not UTF-8. The DOM, the host and the bridge's own answers get U+FFFD for each, never invalid
//! UTF-8 in a `&str` (undefined behaviour; in a debug build, an abort on `char`'s precondition: these tests run there).

use super::*;
use crate::dom::ffi::*;

/// What the page gives: lone halves, a pair inverted, a pair cut at the end, a lone half before and after a real pair,
/// and a real pair alone (kept). `well` is what each must read back as: `String.prototype.toWellFormed`, written out.
const CHECKS: &str = r#"(() => {
  const cases = ['x\uD800y', '\uDC00', '\uDBFF\uDBFF', 'a\uDC00\uD800b', 'z\uD83D', '\uD800😀\uDFFF', 'ok 😀'];
  const well = s => {
    let o = '';
    for (let i = 0; i < s.length; i++) {
      const c = s.charCodeAt(i);
      if (c >= 0xD800 && c < 0xDC00 && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xFC00) === 0xDC00) { o += s[i] + s[i + 1]; i++; }
      else if ((c & 0xF800) === 0xD800) o += '�';
      else o += s[i];
    }
    return o;
  };
  const bad = [];
  const check = (what, v, got, want) => { if (got !== want) bad.push(what + ' ' + JSON.stringify(v) + ': ' + JSON.stringify(got) + ' != ' + JSON.stringify(want)); };
  // A serialization (styles) holds the text, well formed.
  const holds = (what, v, got) => { if (typeof got !== 'string' || got !== well(got) || !got.includes(well(v))) bad.push(what + ' ' + JSON.stringify(v) + ': ' + JSON.stringify(got)); };
  for (const v of cases) {
    const ok = well(v);
    document.title = v; check('title', v, document.title, ok);
    const el = document.createElement('div');
    document.body.appendChild(el);
    el.setAttribute('data-v', v); check('setAttribute', v, el.getAttribute('data-v'), ok);
    check('attribute selector', v, document.querySelector('[data-v="' + v + '"]'), el);
    el.setAttributeNS('urn:x', 'x:v', v); check('setAttributeNS', v, el.getAttributeNS('urn:x', 'v'), ok);
    el.id = v; check('id', v, el.id, ok);
    el.className = v; check('className', v, el.className, ok);
    el.textContent = v; check('textContent', v, el.textContent, ok);
    el.innerHTML = '<b title="' + v + '">' + v + '</b><!--' + v + '-->';
    check('innerHTML', v, el.innerHTML, '<b title="' + ok + '">' + ok + '</b><!--' + ok + '-->');
    el.insertAdjacentHTML('beforeend', '<i>' + v + '</i>'); check('insertAdjacentHTML', v, el.lastChild.textContent, ok);
    holds('outerHTML', v, el.outerHTML);
    const t = document.createTextNode(v); check('createTextNode', v, t.data, ok);
    t.appendData(v); check('appendData', v, t.data, ok + ok);
    check('createComment', v, document.createComment(v).data, ok);
    el.style.setProperty('--v', '"' + v + '"'); holds('style.setProperty', v, el.style.getPropertyValue('--v'));
    el.style.cssText = 'content: "' + v + '"'; holds('style.cssText', v, el.getAttribute('style'));
    el.setAttribute('style', '--w: "' + v + '"'); holds('style attribute', v, el.style.getPropertyValue('--w'));
    const parsed = new DOMParser().parseFromString('<p title="' + v + '">' + v + '</p>', 'text/html');
    check('DOMParser', v, parsed.body.textContent, ok);
    check('DOMParser attribute', v, parsed.querySelector('p').title, ok);
    // Not a valid element name: refused in script, before the DOM (its message a JS string, never Rust's).
    try { document.createElement('x' + v); bad.push('createElement took ' + JSON.stringify(v)); } catch (e) {}
    // A namespaced one is taken as it is (createElementNS checks only the qualified name's shape).
    try { holds('createElementNS', v, document.createElementNS('urn:x', 'y' + v).localName); } catch (e) {}
  }
  return bad.join('\n');
})()"#;

#[test]
fn lone_surrogates_reach_the_dom_and_the_host_as_replacement_characters() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval(CHECKS), "");
    // The window's title as the host is told it (a string handed as it is; the test's host takes UTF-8 or panics).
    let told: Vec<&str> = w.host.titles.iter().map(String::as_str).collect();
    assert!(
        told.ends_with(&["x\u{FFFD}y", "\u{FFFD}", "\u{FFFD}\u{FFFD}", "a\u{FFFD}\u{FFFD}b", "z\u{FFFD}", "\u{FFFD}😀\u{FFFD}", "ok 😀"]),
        "{told:?}"
    );
    // The value a script ends on and an exception's message, as the host reads them.
    assert_eq!(w.eval("'end\\uD800'"), "end\u{FFFD}");
    let code = "throw new Error('thrown\\uDC00 here')";
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"test.js".as_ptr(), 0) };
    assert_ne!(status, LFJS_OK);
    assert!(w.error().contains("thrown\u{FFFD} here"), "{}", w.error());
}

/// A world without the DOM calls the host directly (`__lily_host`): its operation and argument made UTF-8 too.
#[test]
fn a_direct_host_call_gets_its_lone_surrogates_as_replacement_characters() {
    test_code_cache();
    let mut state = Box::new(HostState::default());
    let user = (&mut *state) as *mut HostState as *mut c_void;
    unsafe {
        let js = lfjs_new(Some(host), user, 16 << 20, 0, 0);
        assert!(!js.is_null());
        let code = "__lily_host('console', 'h\\uDFFF' + '\\uD83D\\uDE00' + '\\uD83D'); 0";
        assert_eq!(lfjs_eval(js, code.as_ptr().cast(), code.len(), c"host.js".as_ptr(), 0), LFJS_OK);
        lfjs_free(js);
    }
    assert_eq!(state.console, ["h\u{FFFD}😀\u{FFFD}"]);
}

/// The DOM's functions given WTF-8 directly, past the C side's conversion (what `s` itself must take).
#[test]
fn the_doms_functions_take_wtf8_as_replacement_characters() {
    let lone = b"a\xED\xA0\x80b"; // 'a\uD800b'
    let inverted = b"\xED\xB0\x80\xED\xA0\x80"; // '\uDC00\uD800'
    let cut = b"z\xED\xA0\xBD"; // 'z\uD83D'
    let read = |p: *const std::ffi::c_char, n: usize| unsafe { std::str::from_utf8(std::slice::from_raw_parts(p.cast::<u8>(), n)).unwrap().to_string() };
    unsafe {
        let w = lfdom_new();
        let doc = lfdom_create_document(w);
        let el = lfdom_create_element_local(w, doc, c"".as_ptr(), 0, lone.as_ptr().cast(), lone.len());
        let mut n = 0usize;
        assert_eq!(read(lfdom_string(w, el, 0, &mut n), n), "a\u{FFFD}b");
        lfdom_insert(w, doc, el, 0);
        for (value, expected) in [(&lone[..], "a\u{FFFD}b"), (inverted, "\u{FFFD}\u{FFFD}"), (cut, "z\u{FFFD}")] {
            lfdom_set_attr(w, el, inverted.as_ptr().cast(), inverted.len(), value.as_ptr().cast(), value.len());
            let mut found = 0u32;
            let p = lfdom_get_attr(w, el, c"\u{FFFD}\u{FFFD}".as_ptr(), "\u{FFFD}\u{FFFD}".len(), &mut found, &mut n);
            assert_eq!((found, read(p, n)), (1, expected.to_string()));
            lfdom_set_text_content(w, el, value.as_ptr().cast(), value.len());
            assert_eq!(read(lfdom_string(w, el, 4, &mut n), n), expected);
        }
        // A selector with a lone half: parsed as U+FFFD, found.
        let selector = b"[\xED\xB0\x80\xED\xA0\x80=\"z\xED\xA0\xBD\"]";
        let mut error = 0u32;
        lfdom_set_attr(w, el, inverted.as_ptr().cast(), inverted.len(), cut.as_ptr().cast(), cut.len());
        let ids = lfdom_query(w, doc, selector.as_ptr().cast(), selector.len(), 0, &mut error, &mut n);
        assert_eq!((error, n), (0, 1));
        assert_eq!(*ids, el);
        lfdom_free(w);
    }
}

/// lilyjs.c's own conversion, in place (QuickJS and Bellard's engine: the V8 build converts through V8 itself).
#[cfg(not(feature = "v8"))]
#[test]
fn the_c_side_rewrites_lone_surrogates_in_place() {
    unsafe extern "C" {
        fn lilyjs_utf8_in_place(text: *mut std::ffi::c_char, length: usize) -> usize;
    }
    let cases: [(&[u8], &str); 6] = [
        (b"plain", "plain"),
        (b"x\xED\xA0\x80y", "x\u{FFFD}y"),
        (b"\xED\xB0\x80\xED\xA0\x80", "\u{FFFD}\u{FFFD}"),
        (b"z\xED\xA0\xBD", "z\u{FFFD}"),
        // A pair as two halves: its character, four bytes for six.
        (b"<\xED\xA0\xBD\xED\xB8\x80>", "<😀>"),
        // U+D7FF and U+E000 are not surrogates (ED 9F BF, EE 80 80).
        (b"\xED\x9F\xBF\xEE\x80\x80", "\u{D7FF}\u{E000}"),
    ];
    for (bytes, expected) in cases {
        let mut buffer = bytes.to_vec();
        buffer.push(0);
        let n = unsafe { lilyjs_utf8_in_place(buffer.as_mut_ptr().cast(), bytes.len()) };
        assert_eq!(std::str::from_utf8(&buffer[..n]), Ok(expected), "{bytes:02x?}");
        assert_eq!(buffer[n], 0, "still NUL-terminated");
    }
}
