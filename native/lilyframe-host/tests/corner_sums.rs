//! Corners of a percentage less some pixels (`border-radius: calc(100% - 1px)`): below zero until the box is known, which
//! had the core refuse the whole page.
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::{Pointer, PointerKind};

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };

#[test]
fn a_percentage_less_some_pixels_rounds_a_corner_and_refuses_no_page() {
    let dir = std::env::temp_dir().join(format!("lf-corner-sums-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = "<!doctype html><style>body{margin:0}div{width:100px;height:80px;background:green}\
        #round{border-radius:calc(100% - 1px)}#square{border-radius:calc(10% - 40px)}#two{border-radius:calc(30% - 10px)/calc(50% - 20px)}\
        #later:hover{border-radius:calc(50% - 10px)}</style><div id=later></div><div id=round></div><div id=square></div><div id=two></div>";
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    view.frame(&mut host, &mut list, BOUNDS, 1.0).unwrap();
    let corner = |view: &mut lilyframe_host::view::View, id: &str| {
        let node = view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap();
        let b = view.box_shown(node).unwrap();
        let (across, down) = view.page.nodes[node].radii_xy(b[2], b[3]);
        (across[0].round(), down[0].round())
    };
    // (99 and 79 of 100 by 80, scaled down together to fit.)
    assert_eq!(corner(&mut view, "round"), (50.0, 40.0));
    assert_eq!(corner(&mut view, "square"), (0.0, 0.0));
    assert_eq!(corner(&mut view, "two"), (20.0, 20.0));
    assert_eq!(corner(&mut view, "later"), (0.0, 0.0));
    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
    list.clear();
    view.frame(&mut host, &mut list, BOUNDS, 1.0).unwrap();
    assert_eq!(corner(&mut view, "later"), (40.0, 30.0));
}
