//! The CSS Font Loading API (dom/js/0899-fonts.js): a script's face fetched by the page, then told to the host as a rule of
//! a sheet of the document's own; the faces of the page's style sheets found and loaded by their font.

use super::*;

const PAGE: &str = r##"{"href":"file:///site/dir/p.html","document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[
  {"i":3,"t":"style","a":{},"c":[{"i":4,"x":"/* @font-face{font-family:no;src:url(no)} */ @font-face { font-family: 'Sheet  One'; src: url(a.ttf) format('truetype'); font-weight: 400 } @font-face{font-family:\"Sheet One\";src:url(\"b.ttf\");font-weight:700;unicode-range:U+41-5A} p{color:red}"}]},
  {"i":5,"t":"link","a":{"rel":"stylesheet","href":"/site/l.css"},"c":[]}]},
  {"i":6,"t":"body","a":{},"c":[]}]}]}}"##;

fn font() -> Vec<u8> {
    [&[0u8, 1, 0, 0][..], &[7u8; 40]].concat()
}

fn page() -> World {
    let mut w = World::new();
    for name in ["dir/a.ttf", "dir/b.ttf", "dir/own.ttf", "f/linked.ttf"] {
        w.host.files.insert(name.into(), font());
    }
    w.host.files.insert("dir/bad.ttf".into(), b"<!doctype html>not a font".to_vec());
    w.host.files.insert("l.css".into(), b"b{}@font-face{font-family:Linked;src:url(none.woff2) format(\"woff2\"),url(\"f/linked.ttf\")}".to_vec());
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w
}

fn fetched(w: &mut World) -> String {
    let names = w.host.asked.iter().filter(|(op, _)| op == "fetch").map(|(_, a)| a.split("file:///site/").nth(1).unwrap_or(a).split('"').next().unwrap().to_owned()).collect::<Vec<_>>().join(" ");
    w.host.asked.clear();
    names
}

#[test]
fn a_scripts_face_is_loaded_then_told_to_the_host() {
    let mut w = page();
    let out = settle(
        &w,
        "const log = []; for (const t of ['loading', 'loadingdone', 'loadingerror']) document.fonts.addEventListener(t, (e) => log.push(t + ':' + e.fontfaces.map((f) => f.family)));
         const f = new FontFace('Own Face', 'url(\"own.ttf\") format(\"truetype\")', { weight: '600', display: 'swap' });
         log.push(f.status, f.weight, f.style, f.display, f.unicodeRange, document.fonts.has(f));
         document.fonts.add(f); log.push(document.fonts.has(f), document.fonts.size);
         const same = (await f.load()) === f && (await f.loaded) === f;
         log.push(same, f.status, document.fonts.check('600 12px \"own face\"'));
         await document.fonts.ready; return log",
    );
    assert_eq!(out, r#"["unloaded","600","normal","swap","U+0-10FFFF",false,true,3,"loading:",true,"loaded",true,"loadingdone:Own Face"]"#);
    assert_eq!(fetched(&mut w), "dir/own.ttf");
    assert_eq!(
        w.call("__lily_mutations", ""),
        r#"[{"o":"sheet","i":1,"x":"@font-face{font-family:\"Own Face\";src:url(\"file:///site/dir/own.ttf\");font-weight:600;font-display:swap}"},{"o":"adopt","l":[1]}]"#
    );
    // Not in what the page adopted, whose own sheets come before it.
    assert_eq!(w.eval("var s = new CSSStyleSheet(); document.adoptedStyleSheets = [s]; document.adoptedStyleSheets.length"), "1");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"sheet","i":2,"x":""},{"o":"adopt","l":[2,1]}]"#);
    assert_eq!(w.eval("document.fonts.clear(); document.fonts.size"), "2");
    assert_eq!(w.call("__lily_mutations", ""), r#"[{"o":"sheet","i":1,"x":""},{"o":"adopt","l":[2]}]"#);
}

#[test]
fn a_face_that_fails_and_one_given_as_bytes() {
    let mut w = page();
    let out = settle(
        &w,
        "const why = (p) => p.then(() => 'loaded', (e) => e.name), log = [];
         document.fonts.onloadingerror = (e) => log.push('error ' + e.fontfaces.length);
         const bad = new FontFace('Bad', 'url(bad.ttf), url(missing.ttf)'); document.fonts.add(bad);
         log.push(await why(bad.load()), bad.status);
         await document.fonts.ready;
         log.push(await why(new FontFace('x', 'nothing').loaded), await why(new FontFace('x', new Uint8Array(20)).load()));
         const bytes = new Uint8Array(20); bytes[1] = 1; const given = new FontFace('Given', bytes.buffer);
         log.push(given.status, await why(given.load())); document.fonts.add(given);
         for (const f of [() => new FontFace('x'), () => new document.fonts.constructor(), () => document.fonts.add({}), () => document.fonts.add([...document.fonts][0]), () => document.fonts.check('12px')]) try { f(); log.push('taken'); } catch (e) { log.push(e.name); }
         return log",
    );
    assert_eq!(
        out,
        r#"["NetworkError","error","error 1","SyntaxError","SyntaxError","loaded","loaded","TypeError","TypeError","TypeError","InvalidModificationError","SyntaxError"]"#
    );
    assert_eq!(fetched(&mut w), "dir/bad.ttf dir/missing.ttf");
    let told = w.call("__lily_mutations", "");
    assert!(told.contains(r#"font-family:\"Given\";src:url(\"data:font/sfnt;base64,AAEAAAAA"#) && !told.contains("Bad"), "{told}");
}

#[test]
fn the_faces_of_the_pages_sheets_are_found_by_their_font() {
    let mut w = page();
    let out = settle(
        &w,
        "const names = (l) => l.map((f) => f.family + ' ' + f.weight + ' ' + f.status), log = [document.fonts.size, names([...document.fonts])];
         log.push(names(await document.fonts.load('italic bold 1.5em/2 \"sheet one\", serif', 'A')), names(await document.fonts.load('bold 12px Sheet One', 'a')), names(await document.fonts.load('12px Linked')), names(await document.fonts.load('12px Nobody')));
         log.push(document.fonts.size, document.fonts.check('12px Nobody'), document.fonts.status);
         return log",
    );
    assert_eq!(
        out,
        r#"[2,["'Sheet  One' 400 loaded","\"Sheet One\" 700 loaded"],["\"Sheet One\" 700 loaded"],[],["Linked normal loaded"],[],3,true,"loaded"]"#
    );
    assert_eq!(fetched(&mut w), "l.css");
    assert_eq!(w.call("__lily_mutations", ""), "[]");
}
