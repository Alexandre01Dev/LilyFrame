//! Query containers in a view: laid out, then what they hold styled for the size they have and laid out again, all in
//! one layout, whoever asks it (a frame, a script).
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::view::View;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A site of one page, its folder removed at the end.
struct Site {
    dir: std::path::PathBuf,
    opened: lilyframe_host::Opened,
}

impl Site {
    fn open(name: &str, css: &str, body: &str) -> Site {
        let dir = std::env::temp_dir().join(format!("lf-containers-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}<script>void 0</script></body></html>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        let opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
        Site { dir, opened }
    }

    fn frame(&mut self, width: f32, height: f32) -> &mut View {
        self.opened.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, width, height), 1.0).unwrap();
        &mut self.opened.view
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The size of a box as laid out.
fn size(view: &View, name: &str) -> (f64, f64) {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"));
    let (b, _) = view.doc.read_box(n).unwrap_or_else(|| panic!("{name} has no box"));
    (b.width, b.height)
}

/// Two halves of the page, the first a container.
const HALVES: &str = "<div style=\"display: flex\"><div id=\"c\"><div id=\"q\"></div><div id=\"x\"></div></div><div style=\"flex: 1\"></div></div>";
const RULES: &str = "#c { flex: 1; container-type: inline-size } #q { height: 10px } #x { height: 47px; width: 50cqw }
    @container (min-width: 500px) { #q { height: 60px } }";

#[test]
fn the_first_frame_has_what_a_container_holds_at_its_size() {
    let mut site = Site::open("first", RULES, HALVES);
    let view = site.frame(800.0, 600.0);
    assert_eq!((size(view, "c").0, size(view, "q").1, size(view, "x").0), (400.0, 10.0, 200.0));
    // Nothing moves: nothing is laid out again.
    let batches = view.doc.batches;
    assert_eq!(site.frame(800.0, 600.0).doc.batches, batches);
    let view = site.frame(1200.0, 600.0);
    assert_eq!((size(view, "c").0, size(view, "q").1, size(view, "x").0), (600.0, 60.0, 300.0));
}

#[test]
fn a_container_whose_styles_give_its_size_is_laid_out_once() {
    let batches = |name: &str, css: &str| {
        let mut site = Site::open(name, css, HALVES);
        site.frame(800.0, 600.0).doc.batches
    };
    let sized = "#c { flex: none; width: 520px } #q { height: 10px } #x { height: 47px; width: 260px }";
    let asked = format!("{RULES} #c {{ flex: none; width: 520px }}");
    assert_eq!(batches("sized", &asked), batches("plain", sized));
}

#[test]
fn a_page_that_never_settles_is_laid_out_a_bounded_number_of_times() {
    // The bar that comes with what is high at 300 px takes the 20 px that make it low.
    let css = "#s { width: 300px; height: 100px; overflow-y: auto } #s::-webkit-scrollbar { width: 20px } #c { container-type: inline-size }
        #q { height: 10px } @container (min-width: 290px) { #q { height: 200px } }";
    let mut site = Site::open("unsettled", css, "<div id=\"s\"><div id=\"c\"><div id=\"q\"></div></div></div>");
    let view = site.frame(800.0, 600.0);
    let (batches, high) = (view.doc.batches, size(view, "q").1);
    assert!(batches > 2 && batches < 16, "{batches} batches");
    for _ in 0..3 {
        let view = site.frame(800.0, 600.0);
        assert_eq!((view.doc.batches, size(view, "q").1), (batches, high));
    }
    // Something else moves: what it went through is not gone through again.
    let view = site.frame(800.0, 640.0);
    assert!(view.doc.batches <= batches + 2, "{} batches after {batches}", view.doc.batches);
    assert_eq!(size(view, "q").1, high);
}

#[test]
fn the_first_measure_starts_no_transition_and_the_next_ones_do() {
    let css = format!("{RULES} #q, #x {{ transition: height 100s linear }} #c.now #q {{ transition: none }}");
    let mut site = Site::open("transition", &css, HALVES);
    // (By its styles alone it is 800 px wide, and 60 px high.)
    assert_eq!(size(site.frame(800.0, 600.0), "q").1, 10.0);
    let high = size(site.frame(1200.0, 600.0), "q").1;
    assert!(high < 20.0, "on its way to 60 px: {high}");
}

#[derive(Default)]
struct Reader {
    read: bool,
    /// The place and the width of the box 47 px high, asked by its element.
    boxes: Vec<(f64, f64)>,
}

impl JsWorld for Reader {
    fn can_defer_resize_layout(&self) -> bool {
        true
    }

    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if self.read && name == "__lily_viewport" {
            for id in 0..24 {
                let raw = host_op("layout", &id.to_string()).unwrap();
                let fields: Vec<f64> = raw.trim_matches(['[', ']']).split(',').filter_map(|v| v.parse().ok()).collect();
                if fields.get(3) == Some(&47.0) {
                    self.boxes.push((fields[1], fields[2]));
                }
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

#[test]
fn a_script_of_the_same_frame_sees_the_boxes_as_they_end() {
    // What the container gains before the box asked moves its element to another node.
    let css = format!("{RULES} @container (max-width: 350px) {{ #q::before {{ content: \"\"; display: block; height: 5px }} #q {{ height: auto }} }}");
    let mut site = Site::open("script", &css, HALVES);
    site.frame(800.0, 600.0);
    let (dom, live) = (site.opened.dom.take().unwrap(), site.opened.live.take());
    let view = &mut site.opened.view;
    let mut reader = Reader::default();
    let mut scripts = Scripts::start_with(&mut reader, view, &dom, &[], (800.0, 600.0), live);
    reader.read = true;
    scripts.viewport(&mut reader, view, 600.0, 600.0);
    scripts.viewport(&mut reader, view, 1200.0, 600.0);
    assert_eq!(reader.boxes, [(5.0, 150.0), (60.0, 300.0)]);
}
