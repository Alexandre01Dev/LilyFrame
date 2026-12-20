//! Native resize callbacks must see the current viewport even when the first DOM operation is a read.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

#[derive(Default)]
struct Reader {
    read: bool,
    widths: Vec<f64>,
}

impl JsWorld for Reader {
    fn can_defer_resize_layout(&self) -> bool {
        true
    }

    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if self.read && name == "__lily_viewport" {
            // Find the 47px high probe without relying on the compiler's element indices.
            for id in 0..16 {
                let raw = host_op("layout", &id.to_string()).unwrap();
                let fields: Vec<_> = raw.trim_matches(['[', ']']).split(',').collect();
                if fields.get(3).and_then(|v| v.parse::<f64>().ok()) == Some(47.0) {
                    self.widths.push(fields[2].parse().unwrap());
                    break;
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
fn resize_read_sees_the_new_width_before_the_next_frame() {
    let dir = std::env::temp_dir().join(format!("lf-resize-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = r#"<!doctype html><html><body style="margin:0"><div style="width:100%;height:47px"></div><script>void 0</script></body></html>"#;
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut site = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    let view = &mut site.view;
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    let mut reader = Reader::default();
    let mut scripts = Scripts::start_with(&mut reader, view, &site.dom.take().unwrap(), &[], (400.0, 300.0), site.live.take());
    scripts.viewport(&mut reader, view, 500.0, 300.0);
    reader.read = true;
    scripts.viewport(&mut reader, view, 640.0, 300.0);
    scripts.viewport(&mut reader, view, 520.0, 300.0);
    assert_eq!(reader.widths, [640.0, 520.0]);
    std::fs::remove_file(dir.join("index.html")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
