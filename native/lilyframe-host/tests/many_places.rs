//! `layouts`, the question a frame's observers ask of all their elements at once, says of each what `layout` says of it.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0 }
#box { width: 200px; height: 90px; border: 3px solid red; padding: 4px; overflow: hidden }
#in { width: 33.3px; height: 300px; transform: scale(0.5) }
#fixed { position: fixed; top: 7px; left: 5px; width: 20px; height: 20px }
#gone { display: none }
#stuck { position: sticky; top: 10px; height: 15px }
#tall { height: 3000px }
</style></head><body><div id="box"><div id="in"><b>b</b></div></div><div id="fixed"><i>i</i></div><div id="gone">x</div><div><div id="stuck">s</div><div id="tall"></div></div><script>void 0</script></body></html>"#;

/// At each new viewport, asks where every element is, one by one and all at once.
#[derive(Default)]
struct Reader {
    read: bool,
    boxes: usize,
    plain: usize,
    far: usize,
}

fn numbers(value: &Json) -> Vec<f64> {
    value.array().iter().map(|v| v.num().unwrap()).collect()
}

impl JsWorld for Reader {
    fn can_defer_resize_layout(&self) -> bool {
        true
    }

    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if self.read && name == "__lily_viewport" {
            let ids: Vec<String> = (0..40).map(|id| id.to_string()).collect();
            let one: Vec<Vec<f64>> = ids.iter().map(|id| numbers(&json::parse(&host_op("layout", id).unwrap()).unwrap())).collect();
            // (Each id twice: as a target, then as what is around one. A name that is no number is no element.)
            let all = json::parse(&host_op("layouts", &format!("{},x;{}", ids.join(","), ids.join(","))).unwrap()).unwrap();
            let all = all.array();
            assert_eq!(all.len(), 81);
            assert!(matches!(all[40], Json::Null));
            for (i, whole) in one.iter().enumerate() {
                let (target, around) = (&all[i], &all[41 + i]);
                if whole.is_empty() {
                    assert!(matches!(target, Json::Null) && matches!(around, Json::Null), "{i}: {target:?} {around:?}");
                    continue;
                }
                self.boxes += 1;
                let place: Vec<f64> = [&whole[..5], &whole[9..13], &whole[17..19], &whole[26..30]].concat();
                assert_eq!(numbers(target), place, "{i}");
                let same = host_op("box", &i.to_string()).unwrap();
                assert_eq!(numbers(&json::parse(&same).unwrap()), whole[26..30], "{i}");
                if whole[4] as u32 & 3 == 0 {
                    self.plain += 1;
                    assert_eq!(around.num(), Some(0.0), "{i}");
                } else {
                    assert_eq!(numbers(around), place, "{i}");
                }
            }
            assert_eq!(host_op("layouts", ";").as_deref(), Some("[]"));
            // With a band, those drawn out of it are only told so.
            let band = [0.0, 20.0, 500.0, 160.0];
            let near = json::parse(&host_op("layouts", &format!("{};{};0,20,500,160", ids.join(","), ids.join(","))).unwrap()).unwrap();
            for (i, whole) in one.iter().enumerate() {
                let (target, around) = (&near.array()[i], &near.array()[40 + i]);
                if whole.is_empty() {
                    assert!(matches!(target, Json::Null), "{i}: {target:?}");
                    continue;
                }
                let [x, y, width, height] = whole[26..30] else { unreachable!() };
                if x > band[2] || x + width < band[0] || y > band[3] || y + height < band[1] {
                    self.far += 1;
                    assert_eq!(target.num(), Some(1.0), "{i}");
                } else {
                    assert_eq!(numbers(target), numbers(&all[i]), "{i}");
                }
                assert_eq!(format!("{around:?}"), format!("{:?}", all[41 + i]), "{i}");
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
fn many_elements_asked_at_once_are_where_each_alone_is() {
    let dir = std::env::temp_dir().join(format!("lf-places-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let mut site = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    let view = &mut site.view;
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    let mut reader = Reader::default();
    let mut scripts = Scripts::start_with(&mut reader, view, &site.dom.take().unwrap(), &[], (400.0, 300.0), site.live.take());
    reader.read = true;
    scripts.viewport(&mut reader, view, 500.0, 300.0);
    view.set_scroll_y(150.0);
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 500.0, 300.0), 1.0).unwrap();
    scripts.viewport(&mut reader, view, 640.0, 300.0);
    assert!(reader.boxes >= 20 && reader.plain >= 8 && reader.plain < reader.boxes, "{} boxes, {} plain", reader.boxes, reader.plain);
    assert!(reader.far >= 2 && reader.far < reader.boxes, "{} far", reader.far);
    let _ = std::fs::remove_dir_all(&dir);
}
