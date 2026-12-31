//! Boxes that lie past the core's coordinates, by one length or by the sum of many: their page is laid out all the same,
//! as a browser stops a length at its longest.

use lilyframe_host::view::ViewOptions;

#[test]
fn a_box_past_the_coordinates_loses_no_page() {
    let times = |one: &str, n: usize| one.repeat(n);
    let cases = [
        // One attribute or one value too far.
        "<canvas width=2147483647 height=2147483647></canvas>".to_owned(),
        "<table cellpadding=2147483647 cellspacing=2147483647 border=2147483647><tr><td>x</table>".into(),
        "<textarea cols=2147483647></textarea>".into(),
        "<textarea rows=2147483647></textarea>".into(),
        "<select size=2147483647><option>a</select>".into(),
        "<input size=2147483647>".into(),
        "<p style='border:1e30px solid'>a</p>".into(),
        "<p style='letter-spacing:1e9px'>abc</p>".into(),
        "<p style='letter-spacing:-1e9px'>abc</p>".into(),
        "<pre style='tab-size:1e30'>a\tb</pre>".into(),
        "<p style='zoom:1e30'>a</p>".into(),
        // Each as long as a length can be, and too many.
        times("<div style='height:99999999px'>a</div>", 40),
        times("<div style='margin-top:99999999px'>a</div>", 40),
        format!("<div style='display:flex'>{}</div>", times("<div style='flex:none;width:99999999px'>a</div>", 40)),
        format!("<div style='display:grid;grid-template-columns:repeat(40,99999999px)'>{}</div>", times("<i>a</i>", 40)),
        format!("{}x{}", times("<div style='padding:99999999px'>", 20), times("</div>", 20)),
        format!("{}x{}", times("<div style='position:relative;left:99999999px'>", 40), times("</div>", 40)),
        format!("<table>{}</table>", times("<tr height=99999999><td>a", 40)),
        format!("<p style='line-height:99999999px'>{}</p>", times("a<br>", 60)),
    ];
    let mut lost = Vec::new();
    for (index, far) in cases.iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-far-boxes-{index}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><style>body {{ margin: 0 }} #first {{ width: 100px; height: 20px }}</style><div id=first></div>{far}<p>end");
        std::fs::write(dir.join("index.html"), page).unwrap();
        let start = &far[..far.len().min(70)];
        match lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(ViewOptions::default())) {
            Ok(mut opened) => {
                let view = &mut opened.view;
                match view.doc.layout(&view.page, 800.0, 600.0) {
                    Ok(_) => {
                        let first = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("first")).unwrap();
                        let first = view.doc.read_box(first).unwrap().0;
                        assert_eq!([first.drawn_x, first.drawn_y, first.drawn_width, first.drawn_height], [0.0, 0.0, 100.0, 20.0], "{start}");
                    }
                    Err(error) => lost.push(format!("{start}: {error:?}")),
                }
            }
            Err(error) => lost.push(format!("{start}: {error:?}")),
        }
        std::fs::remove_dir_all(&dir).ok();
    }
    assert!(lost.is_empty(), "{lost:#?}");
}
