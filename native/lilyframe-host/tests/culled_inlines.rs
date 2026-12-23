//! What a script is told of an inline box that shows nothing of its own: Chromium 152 has no box for it, and gives what
//! surrounds the texts and boxes in it (probed box by box with that browser).

/// The box a script is given for `#a` in `line`, against the core's, of its own font: how much higher it starts, how much
/// taller and how much wider it is.
fn around(name: &str, line: &str) -> (f64, f64, f64) {
    let dir = std::env::temp_dir().join(format!("lf-culled-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!(
        "<!doctype html><html><head><style>body {{ margin: 0; font: 16px/50px Arial }} b, i {{ font-weight: normal }} p {{ margin: 0 }}</style></head>\
         <body><p>{line}</p></body></html>"
    );
    std::fs::write(dir.join("index.html"), page).unwrap();
    let opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None);
    std::fs::remove_dir_all(&dir).ok();
    let mut view = opened.unwrap().view;
    view.lay_out_as_shown(400.0, 300.0).unwrap();
    let a = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).unwrap();
    let own = view.doc.read_box(a).unwrap().0;
    let told = view.read_box(a).unwrap().0;
    // The same in a question about many.
    let mut places = Vec::new();
    view.read_places(&[None, Some(a), None], |b| places.push(b.copied()));
    let place = places[1].unwrap();
    assert!(places[0].is_none() && places[2].is_none());
    assert_eq!((place.x, place.y, place.width, place.height), (told.x, told.y, told.width, told.height), "{line}");
    assert_eq!((place.drawn_x, place.drawn_y, place.drawn_width, place.drawn_height), (told.x, told.y, told.width, told.height), "{line}");
    (own.y - told.y, told.height - own.height, told.width - own.width)
}

#[test]
fn an_inline_box_with_nothing_of_its_own_is_around_what_it_holds() {
    let padded = "<b style='padding: 7px'>x</b>";
    for (name, line, expected) in [
        ("words", "<a id=a>aa</a>".to_string(), (0.0, 0.0, 0.0)),
        ("padded", format!("<a id=a>aa {padded} aa</a>"), (7.0, 14.0, 0.0)),
        ("alone", format!("<a id=a>{padded}</a>"), (7.0, 14.0, 0.0)),
        ("bordered", "<a id=a><b style='border: 3px solid'>x</b></a>".to_string(), (3.0, 6.0, 0.0)),
        ("lowered", "<a id=a>aa <b style='position: relative; top: 9px'>x</b></a>".to_string(), (0.0, 9.0, 0.0)),
        // (Characters its font lacks are drawn in another's, whose lines are higher.)
        ("lacking", "<a id=a style='line-height: normal'>\u{632F}\u{308A}</a>".to_string(), (0.0, 0.0, 0.0)),
        ("lacking-padded", format!("<a id=a style='line-height: normal'>\u{632F}\u{308A} {padded}</a>"), (7.0, 14.0, 0.0)),
        ("deeper", format!("<a id=a>aa <i>{padded}</i></a>"), (7.0, 14.0, 0.0)),
        ("coloured", format!("<a id=a style='color: red; cursor: pointer; border-radius: 4px'>aa {padded}</a>"), (7.0, 14.0, 0.0)),
        // A box of its own: by what it draws, by its place, or by what it holds.
        ("filled", format!("<a id=a style='background: lime'>aa {padded}</a>"), (0.0, 0.0, 0.0)),
        ("outlined", format!("<a id=a style='outline: 1px solid'>aa {padded}</a>"), (0.0, 0.0, 0.0)),
        ("placed", format!("<a id=a style='position: relative'>aa {padded}</a>"), (0.0, 0.0, 0.0)),
        ("faded", format!("<a id=a style='opacity: .5'>aa {padded}</a>"), (0.0, 0.0, 0.0)),
        ("larger", "<a id=a>aa <b style='font-size: 30px; padding: 9px'>x</b></a>".to_string(), (0.0, 0.0, 0.0)),
        ("raised", "<a id=a>aa <b style='vertical-align: 5px; padding: 9px'>x</b></a>".to_string(), (0.0, 0.0, 0.0)),
        ("apart", "<a id=a>aa <b style='margin: 5px; padding: 9px'>x</b></a>".to_string(), (0.0, 0.0, 0.0)),
        ("atomic", format!("<a id=a>{padded}<b style='display: inline-block; height: 40px; width: 9px'></b></a>"), (0.0, 0.0, 0.0)),
    ] {
        let (above, taller, wider) = around(name, &line);
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(near(above, expected.0) && near(taller, expected.1) && near(wider, expected.2), "{name}: {above} {taller} {wider}");
    }
}
