//! A page without scripts woken by a press that needs their world (`Reopen::wake`), kept or compiled again: its animations go on
//! where they are, in the very next picture.
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::live::Reopen;
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };

/// Messages that land one after the other: a row of a grid that opens, what is in it that rises and appears.
const MESSAGES: &str = "<!doctype html><style>
body { margin: 0 } label { display: block; height: 30px } label:active { color: red }
.land { display: grid; grid-template-rows: 1fr; animation: land .2s linear both; animation-delay: calc(.1s * var(--b)) }
.land > div { overflow: hidden; height: 40px; animation: rise .2s linear both; animation-delay: inherit }
@keyframes land { from { grid-template-rows: 0fr } }
@keyframes rise { from { opacity: 0; transform: translateY(26px) } }
</style><label id=l><input type=checkbox> press</label>
<div class=land style='--b:0'><div id=a>first</div></div><div class=land style='--b:1'><div id=b>second</div></div>
<div class=land style='--b:4'><div id=c>landing</div></div><div class=land style='--b:30'><div id=d>later</div></div>";

/// What is drawn of a message: its opacity, how far it is from its place, the height of its row.
fn drawn(view: &mut View, id: &str) -> [f64; 3] {
    let n = view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap();
    let row = view.page.nodes[n].parent.unwrap();
    [view.page.nodes[n].group_opacity.unwrap_or(1.0), view.page.nodes[n].style.transform()[5], view.box_shown(row).unwrap()[3]]
}

/// The page stays the one shown.
#[test]
fn animations_go_on_in_the_first_picture_of_a_page_woken_by_a_press() {
    go_on("kept", MESSAGES);
}

/// Its states' DOM is not its file's (its flat tree): it is compiled again to be woken.
#[test]
fn animations_go_on_in_the_first_picture_of_a_page_compiled_again() {
    go_on("again", &format!("{MESSAGES}<div><template shadowrootmode=open><p>shadow</p></template></div>"));
}

fn go_on(name: &str, page: &str) {
    let dir = std::env::temp_dir().join(format!("lf-woken-page-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, None).unwrap();
    let (mut view, mut host, mut list) = (opened.view, FakeHost::default(), DrawList::new());
    let reopen = Reopen::new(&folder, "index.html", opened.dom.as_ref().unwrap());
    view.motion_virtual_clock = true;
    let mut frame = |view: &mut View, host: &mut FakeHost| {
        list.clear();
        view.frame(host, &mut list, BOUNDS, 1.0).unwrap();
        ["a", "b", "c", "d"].map(|id| drawn(view, id))
    };
    let mut before = [[0.0; 3]; 4];
    for _ in 0..30 {
        before = frame(&mut view, &mut host);
    }
    assert_eq!((before[0], before[1]), ([1.0, 0.0, 40.0], [1.0, 0.0, 40.0]), "landed");
    assert!(before[2][0] > 0.0 && before[2][0] < 1.0, "on its way: {before:?}");
    // As the window does it: woken, laid out, then given the press.
    let woken = reopen.wake(&mut view).unwrap();
    view.reflow();
    view.pointer(&mut host, Pointer { kind: PointerKind::Down, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
    let mut last = before;
    for picture in 0..20 {
        let now = frame(&mut view, &mut host);
        assert_eq!((now[0], now[1]), (before[0], before[1]), "the landed ones, picture {picture} after the press: {now:?}");
        assert!(now[2][0] >= last[2][0] && now[2][2] >= last[2][2] - 0.01, "the landing one goes on, picture {picture}: {:?} then {:?}", last[2], now[2]);
        assert!(now[2][0] - last[2][0] < 0.2, "and does not jump, picture {picture}: {:?} then {:?}", last[2], now[2]);
        assert_eq!(now[3][0], 0.0, "the later one waits, picture {picture}");
        last = now;
    }
    drop(woken);
    std::fs::remove_dir_all(&dir).ok();
}
