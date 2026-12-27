//! What the JS bridge asks the host of a page's images, for its canvases to draw them (the bridge decodes them itself,
//! with the host's own decode.rs): `image.size`, an img's natural size as it shows (turned by its EXIF orientation,
//! as Chromium's naturalWidth is), `image.bytes`, the bytes `image.put` keeps, and `fetch` of an image of the site
//! typed as Chromium types it (a blob of a fetched JPEG is image/jpeg).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use lilyframe_host::draw::Rect;
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A world that asks the host each (op, arg) during the page's first scripts, as the bridge does, the answers kept.
#[derive(Clone, Default)]
struct Asks {
    asked: Vec<(&'static str, String)>,
    answers: Rc<RefCell<Vec<Option<String>>>>,
}

impl JsWorld for Asks {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_run" {
            for (op, arg) in &self.asked {
                self.answers.borrow_mut().push(host_op(op, arg));
            }
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

/// A JPEG's first segments, declaring `width` by `height`, with an Exif APP1 segment saying an orientation (little
/// endian TIFF, its first directory's only entry).
fn jpeg_oriented(width: u16, height: u16, orientation: u16) -> Vec<u8> {
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let mut body = b"Exif\0\0".to_vec();
    body.extend_from_slice(&tiff);
    let mut d = vec![0xFF, 0xD8, 0xFF, 0xE1];
    d.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    d.extend_from_slice(&body);
    d.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8]);
    d.extend_from_slice(&height.to_be_bytes());
    d.extend_from_slice(&width.to_be_bytes());
    d.extend_from_slice(&[1, 1, 0x11, 0]);
    // (Its scan's header, where its data begin: one cut before is no picture.)
    d.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 0x3F, 0, 0xFF, 0xD9]);
    d
}

/// A PNG's signature, header and the start of its data, declaring a size (what `image.size` reads; nothing is decoded).
fn png_head(width: u32, height: u32) -> Vec<u8> {
    let mut d = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    d.extend_from_slice(&width.to_be_bytes());
    d.extend_from_slice(&height.to_be_bytes());
    d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    d.extend_from_slice(b"\0\0\0\0IDAT");
    d
}

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The answers the host gives a page of a site holding these images, asked during its first scripts.
/// (`asked` is given the site's folder, as the bridge names a file of a `file:` page by its path on the disk.)
fn answers(name: &str, asked: impl Fn(&str) -> Vec<(&'static str, String)>) -> (Site, Vec<Option<String>>) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-canvas-images-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("img")).unwrap();
    let base = PathBuf::from(std::fs::canonicalize(&base).unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
    std::fs::write(base.join("index.html"), "<!doctype html><html><body><p>p</p><script>1</script></body></html>").unwrap();
    std::fs::write(base.join("img").join("turned.jpg"), jpeg_oriented(4, 2, 6)).unwrap();
    std::fs::write(base.join("img").join("upright.jpg"), jpeg_oriented(4, 2, 1)).unwrap();
    std::fs::write(base.join("img").join("wide.png"), png_head(30, 7)).unwrap();
    std::fs::write(base.join("img").join("logo.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'/>").unwrap();
    for (name, root) in [("side.svg", "width='40'"), ("box.svg", "viewBox='0 0 1 1'"), ("em.svg", "width='1.5em' height='20.4'"), ("percent.svg", "width='100%' height='100%'")] {
        std::fs::write(base.join("img").join(name), format!("<svg xmlns='http://www.w3.org/2000/svg' {root}/>")).unwrap();
    }
    std::fs::write(base.join("img").join("notes.txt"), "not an image").unwrap();
    let site = Site(base.clone());
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = lilyframe_host::draw::DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let dom = opened.dom.take().unwrap();
    let asked = asked(&base.to_string_lossy().replace('\\', "/"));
    let mut world = Asks { asked: asked.clone(), ..Asks::default() };
    let _scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let answers = world.answers.borrow().clone();
    assert_eq!(answers.len(), asked.len());
    (site, answers)
}

/// `image.size`: a site image's size as it shows, a JPEG turned by its EXIF orientation 6 (4 by 2 shows 2 by 4), an
/// SVG's marked; "0" for a file that is no image, or none. (Before it, the host answered nothing: the bridge's img
/// loaded with naturalWidth and naturalHeight 0.)
#[test]
fn an_images_size_is_answered_as_it_shows() {
    let (_site, got) = answers("size", |root| {
        ["img/turned.jpg", "img/upright.jpg", "img/wide.png", "img/logo.svg", "img/notes.txt", "img/missing.png", "../outside.png"]
            .into_iter()
            .map(|p| ("image.size", format!("{root}/{p}")))
            .collect()
    });
    let got: Vec<&str> = got.iter().map(|a| a.as_deref().unwrap_or("(none)")).collect();
    assert_eq!(got, ["[2,4]", "[4,2]", "[30,7]", "[40,20,1]", "0", "0", "0"]);
}

/// An SVG's, whose root says one side, its ratio, another unit or nothing: Edge 159's naturalWidth and naturalHeight.
#[test]
fn an_svgs_size_is_what_its_root_says() {
    let (_site, got) = answers("svg-size", |root| ["side", "box", "em", "percent"].into_iter().map(|n| ("image.size", format!("{root}/img/{n}.svg"))).collect());
    let got: Vec<&str> = got.iter().map(|a| a.as_deref().unwrap_or("(none)")).collect();
    assert_eq!(got, ["[40,150,1]", "[150,150,1]", "[24,20,1]", "[300,150,1]"]);
}

/// `image.bytes` gives back what `image.put` keeps (a blob's or the network's image, for a canvas), nothing for an
/// address it does not keep; `fetch` of a site's JPEG is typed image/jpeg (it was application/octet-stream).
#[test]
fn image_bytes_and_image_types() {
    let jpeg = jpeg_oriented(4, 2, 1);
    let b64 = lilyframe_host::files::base64_encode(&jpeg);
    let svg = lilyframe_host::files::base64_encode(b"<svg xmlns='http://www.w3.org/2000/svg' width='7' height='5'/>");
    let (site, got) = answers("bytes", |_| {
        vec![
            ("image.put", format!("blob:file:///canvas-images-test\n{b64}")),
            ("image.bytes", "blob:file:///canvas-images-test".into()),
            ("image.bytes", "blob:file:///not-kept".into()),
            ("image.put", format!("blob:file:///canvas-svg-test\n{svg}")),
            ("image.bytes", "blob:file:///canvas-svg-test".into()),
        ]
    });
    assert_eq!(got[0].as_deref(), Some("[4,2]"));
    assert_eq!(got[1].as_deref(), Some(b64.as_str()));
    assert_eq!(got[2], None);
    // (An SVG's text, for the bridge to draw it: nothing before, and a canvas drew nothing of it.)
    assert_eq!((got[3].as_deref(), got[4].as_deref()), (Some("[7,5]"), Some(svg.as_str())));
    for (file, kind) in [("img/upright.jpg", "image/jpeg"), ("img/wide.png", "image/png"), ("img/logo.svg", "image/svg+xml"), ("img/notes.txt", "application/octet-stream")] {
        let fetched = lilyframe_host::files::fetch_path(&site.0.join(file).to_string_lossy());
        assert!(fetched.contains(&format!("\"content-type\":\"{kind}\"")), "{file}: {}", &fetched[..fetched.len().min(120)]);
    }
    for (name, kind) in [("a.webp", "image/webp"), ("a.gif", "image/gif"), ("a.jpeg", "image/jpeg"), ("a.bmp", "image/bmp"), ("a.ico", "image/x-icon")] {
        std::fs::write(site.0.join(name), b"x").unwrap();
        assert!(lilyframe_host::files::fetch_path(&site.0.join(name).to_string_lossy()).contains(&format!("\"content-type\":\"{kind}\"")), "{name}");
    }
}
