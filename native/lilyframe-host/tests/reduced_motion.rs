//! `prefers-reduced-motion`, the user's setting (`lilyframe_host::reduced_motion`), as a page's style sheets and its
//! scripts hear it: at the load and when it changes while the page is shown. (One test: the choice is the process's.)

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::{Dom, JsWorld, Scripts};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// The page's messages about its window, kept.
#[derive(Default)]
struct Heard {
    load: String,
    window: Vec<String>,
}

impl JsWorld for Heard {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        match name {
            "__lily_load" => self.load = arg.into(),
            "__lily_window" => self.window.push(arg.into()),
            "__lily_mutations" => return Ok("[]".into()),
            _ => {}
        }
        Ok(String::new())
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

const PAGE: &str = "<!doctype html><html><head><style>
    div { height: 10px }
    @media (prefers-reduced-motion: reduce) { #less { height: 20px } }
    @media (prefers-reduced-motion) { #bare { height: 30px } }
    @media (prefers-reduced-motion: no-preference) { #free { height: 40px } }
    @media not all and (prefers-reduced-motion: reduce) { #not { height: 50px } }
    </style></head><body style=\"margin: 0\"><div id=less></div><div id=bare></div><div id=free></div><div id=not></div></body></html>";

fn heights(view: &View) -> Vec<f64> {
    ["less", "bare", "free", "not"]
        .iter()
        .map(|id| {
            let node = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            view.doc.box_of(node).unwrap().height
        })
        .collect()
}

#[test]
fn a_page_follows_the_users_wish_for_less_motion() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-motion-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let draw = |view: &mut View| view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).unwrap();
    let dom = || Dom { href: "file:///index.html".into(), document: r##"{"i":0,"t":"#document","a":{},"c":[]}"##.into(), map: vec![], sources: Default::default() };
    let (reduce, free) = (vec![20.0, 30.0, 10.0, 10.0], vec![10.0, 10.0, 40.0, 50.0]);

    // As the page is opened.
    for (asked, wanted) in [(true, &reduce), (false, &free)] {
        lilyframe_host::set_reduced_motion(Some(asked));
        let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions { states: true, ..ViewOptions::default() })).unwrap();
        draw(&mut opened.view);
        assert_eq!(&heights(&opened.view), wanted, "opened with less motion {asked}");
        let mut world = Heard::default();
        Scripts::start(&mut world, &mut opened.view, &dom(), &[], (800.0, 600.0));
        assert_eq!(world.load.contains(r#""reducedMotion":true"#), asked, "{}", world.load);
    }

    // While it is shown: the style sheets at the next frame, the scripts once a change.
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions { states: true, ..ViewOptions::default() })).unwrap();
    let view = &mut opened.view;
    draw(view);
    let mut world = Heard::default();
    let mut scripts = Scripts::start(&mut world, view, &dom(), &[], (800.0, 600.0));
    let mut watch = lilyframe_host::app_window::ThemeWatch::default();
    for (asked, wanted) in [(true, &reduce), (false, &free)] {
        lilyframe_host::set_reduced_motion(Some(asked));
        assert!(watch.motion_changed() && !watch.motion_changed(), "one more frame is drawn for a change");
        for _ in 0..2 {
            scripts.frame(&mut world, view);
            draw(view);
        }
        assert_eq!(&heights(view), wanted, "changed to less motion {asked}");
        assert_eq!(std::mem::take(&mut world.window), [format!("{{\"reducedMotion\":{asked}}}")]);
    }

    // Left to the system again: what its setting is.
    lilyframe_host::set_reduced_motion(None);
    draw(view);
    assert_eq!(&heights(view), if lilyframe_host::reduced_motion() { &reduce } else { &free });
    std::fs::remove_dir_all(&dir).ok();
}
