//! A variable font given a weight range (`font-weight: 100 900`, Inter as Google Fonts serves it) is drawn and measured
//! at the weight asked, its `wght` axis set (`var_instance`): 400, 500 and 600 are three different faces, wider and
//! bolder in that order. Before, the range was read as its first number and every weight was the default instance.
//! Inter's latin subset as Google Fonts serves it (the Studio's own, studio/src/polices).
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, text_width};
use lilyframe_compiler::truetype::TrueType;
use lilyframe_compiler::var_instance::{instance, weight_axis};

/// Inter's latin subset (wght 100 to 900, opsz), WOFF 2.0.
const INTER_LATIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/src/polices/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2");

/// A character's advance, in units of a 1000 px size.
fn advance(font: &TrueType, c: char) -> f64 {
    font.advance(c as u32, 1000.0).unwrap()
}

#[test]
fn an_instance_has_the_weights_advances_and_outlines() {
    let sfnt = lilyframe_compiler::woff2::to_sfnt(&std::fs::read(INTER_LATIN).unwrap()).unwrap();
    let (min, default, max) = weight_axis(&sfnt).expect("a wght axis");
    assert!(min <= 100.0 && max >= 900.0 && (min..=max).contains(&default), "{min} {default} {max}");
    let at = |w: f64| TrueType::parse(&instance(&sfnt, w).expect("an instance")).expect("it reads");
    let (light, regular, bold) = (at(300.0), at(400.0), at(700.0));
    let original = TrueType::parse(&sfnt).unwrap();
    // The default instance is the font itself, glyph for glyph.
    let d = at(default);
    for c in ['H', 'a', 'o', 'W', '0'] {
        assert!((advance(&d, c) - advance(&original, c)).abs() < 1.0, "{c}");
    }
    // Wider as it is heavier (Inter's letters widen with their stems).
    for c in ['H', 'o', 'n'] {
        assert!(advance(&light, c) < advance(&regular, c) && advance(&regular, c) < advance(&bold, c), "{c}: {} {} {}", advance(&light, c), advance(&regular, c), advance(&bold, c));
    }
    // Static: no table of variations left.
    let made = instance(&sfnt, 600.0).unwrap();
    assert!(weight_axis(&made).is_none());
}

#[test]
fn a_weight_range_gives_a_face_for_each_weight_asked() {
    let folder = std::env::temp_dir().join(format!("lilyframe-variable-weight-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(INTER_LATIN, folder.join("var.woff2")).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><head><style>\n\
         @font-face { font-family: 'Var'; font-weight: 100 900; src: url(var.woff2) format('woff2'); unicode-range: U+0000-00FF; }\n\
         p { font-family: 'Var', serif; font-size: 20px; font-optical-sizing: none; }\n\
         </style></head><body><p id=\"w4\" style=\"font-weight: 400\">Hamburgefonts</p><p id=\"w5\" style=\"font-weight: 500\">Hamburgefonts</p>\
         <p id=\"w6\" style=\"font-weight: 600\">Hamburgefonts</p></body></html>",
    )
    .unwrap();
    // SAFETY: this test's process alone sets it (its own test binary).
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let face_of = |id: &str| {
        let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face")
    };
    let faces = [face_of("w4"), face_of("w5"), face_of("w6")];
    assert_eq!(faces, ["var".to_string(), "var medium".to_string(), "var semibold".to_string()]);
    let files: Vec<String> = faces.iter().map(|f| face_file(f).unwrap()).collect();
    assert!(files[0] != files[1] && files[1] != files[2], "{files:?}");
    let widths: Vec<f64> = faces.iter().map(|f| text_width(f, 20.0, "Hamburgefonts").unwrap()).collect();
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
    // A block whose text is all in inline boxes has its lines' own font, a made one too: the text's. At 660, between two
    // hundreds, or slanted, it had none, and its lines were as high as their inline boxes alone (GitLab's quote).
    std::fs::write(
        folder.join("struts.html"),
        "<!DOCTYPE html><html><head><style>\n\
         @font-face { font-family: 'Var'; font-weight: 100 900; src: url(var.woff2) format('woff2') }\n\
         p { font-family: 'Var', serif; font-size: 20px }\n\
         </style></head><body><p id=made style=\"font-weight: 600\"><b>Ham</b></p><p id=between style=\"font-weight: 660\"><b>Ham</b></p>\
         <p id=light style=\"font-weight: 450; font-optical-sizing: none\"><b>Ham</b></p><p id=slanted style=\"font-style: italic\"><b>Ham</b></p>\
         <p id=adjusted style=\"font-size-adjust: 0.7\"><b>Ham</b></p><style>b { font-weight: inherit }</style></body></html>",
    )
    .unwrap();
    let page = compile_site(&folder.to_string_lossy(), "struts.html", desktop_options(800.0, 600.0)).unwrap();
    let nodes = &page.tree.nodes;
    let of_text = nodes.iter().filter(|n| n.text.is_some()).map(|n| n.text_style.face.clone().expect("the text's face"));
    let of_block = ["made", "between", "light", "slanted", "adjusted"].map(|id| nodes.iter().find(|n| n.name.as_deref() == Some(id)).and_then(|n| n.strut.as_ref()?.face.clone()).unwrap_or_default());
    let of_text = of_text.collect::<Vec<_>>();
    assert_eq!(of_text.len(), 5, "{of_text:?}");
    assert_eq!(of_text.iter().collect::<std::collections::HashSet<_>>().len(), 5, "{of_text:?}");
    assert_eq!(of_text, of_block);
    // A rule that declares no weight has all its file's (`auto`: nodejs.org's Open Sans); beside one that does, it is
    // its family's normal face.
    let faces_with = |rules: &str| {
        std::fs::write(
            folder.join("auto.html"),
            format!(
                "<!DOCTYPE html><html><head><style>{rules} p {{ font-family: 'Any', serif; font-size: 20px; font-optical-sizing: none }}</style></head>\
                 <body><p id=\"w4\">Hamburgefonts</p><p id=\"w6\" style=\"font-weight: 600\">Hamburgefonts</p></body></html>"
            ),
        )
        .unwrap();
        let page = compile_site(&folder.to_string_lossy(), "auto.html", desktop_options(800.0, 600.0)).unwrap();
        ["w4", "w6"].map(|id| {
            let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
            page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face")
        })
    };
    assert_eq!(faces_with("@font-face { font-family: 'Any'; src: url(var.woff2) }"), ["any", "any semibold"]);
    assert_eq!(
        faces_with("@font-face { font-family: 'Any'; src: url(var.woff2) } @font-face { font-family: 'Any'; font-weight: 700; src: url(var.woff2) }"),
        ["any", "any bold"]
    );
    // A weight between two hundreds is itself, by its longhand and in the shorthand (nextjs.org's title is at 450), and
    // one past the range is at its end.
    std::fs::write(
        folder.join("between.html"),
        "<!DOCTYPE html><html><head><style>@font-face { font-family: 'Mid'; font-weight: 300 650; src: url(var.woff2) }
         p { font: 20px Mid; font-optical-sizing: none }</style></head><body><p id=\"a\">H</p><p id=\"b\" style=\"font-weight: 450\">H</p>\
         <p id=\"c\" style=\"font: 450 20px Mid\">H</p><p id=\"d\" style=\"font-weight: 500\">H</p><p id=\"e\" style=\"font-weight: 900\">H</p></body></html>",
    )
    .unwrap();
    let page = compile_site(&folder.to_string_lossy(), "between.html", desktop_options(800.0, 600.0)).unwrap();
    let faces = ["a", "b", "c", "d", "e"].map(|id| {
        let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face")
    });
    assert_eq!(faces, ["mid", "mid medium =450", "mid medium =450", "mid medium", "mid semibold =650"]);
    let widths = faces.map(|f| text_width(&f, 20.0, "Hamburgefonts").unwrap());
    assert!(widths[0] < widths[1] && widths[1] < widths[3] && widths[3] < widths[4], "{widths:?}");
    unsafe { std::env::remove_var("LILYFRAME_CACHE") };
    let _ = std::fs::remove_dir_all(&folder);
}
