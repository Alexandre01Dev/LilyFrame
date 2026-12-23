//! A page in Froglet draws with the host's WebGL and a page in JavaScript with the bridge's, two libraries in one
//! process: one ANGLE for both (`lfjs_use_angle`), so that a context of the one made current is not drawn into by the
//! other. Needs a bridge (FROG_JSBRIDGE) and an ANGLE; skipped without either.
#![cfg(feature = "webgl")]

use lilyframe_host::jsbridge::{World, load};
use lilyframe_host::scripts::JsWorld;
use lilyframe_webgl::front::OP_NAMES;
use lilyframe_webgl::{Arg, Pages, Ret};

fn call(pages: &mut Pages, context: f64, op: &str, numbers: &[f64]) -> Ret {
    let op = OP_NAMES.iter().position(|n| *n == op).unwrap() as f64;
    let args: Vec<Arg> = [context, op].iter().chain(numbers).map(|n| Arg::Num(*n)).collect();
    pages.call(&args)
}

#[test]
fn the_hosts_contexts_and_the_bridges_do_not_draw_into_each_other() {
    let Some(path) = std::env::var_os("FROG_JSBRIDGE") else {
        eprintln!("skipped: no FROG_JSBRIDGE");
        return;
    };
    let mut pages = Pages::default();
    let Ret::Nums(made) = call(&mut pages, 0.0, "create", &[2.0, 2.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]) else {
        eprintln!("skipped: no ANGLE");
        return;
    };
    let host = made[0];
    let mut world = World::open(load(path.as_ref()).unwrap(), "", None).expect("a world");
    let page = r##"{"href":"file:///site/index.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##;
    world.call("__lily_load", page).unwrap();
    world.call("__lily_run", "").unwrap();
    let script = "globalThis.gl = document.createElement('canvas').getContext('webgl2');
        globalThis.paint = (r, g) => { gl.clearColor(r, g, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT); };
        globalThis.want = (r, g) => { const p = new Uint8Array(4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, p);
            if (p.join() !== [r, g, 0, 255].join() || gl.getError()) throw new Error('the script\\'s pixel is ' + p); };
        paint(1, 0);";
    world.eval(script, "page.js").unwrap();
    let mut read = |pages: &mut Pages| {
        let mut px = [0u8; 4];
        let op = OP_NAMES.iter().position(|n| *n == "readPixels").unwrap() as f64;
        let mut args: Vec<Arg> = [host, op, 0.0, 0.0, 1.0, 1.0, 0x1908 as f64, 0x1401 as f64].iter().map(|n| Arg::Num(*n)).collect();
        args.extend([Arg::Bytes { ptr: px.as_mut_ptr(), len: 4, kind: 1 }, Arg::Num(0.0)]);
        pages.call(&args);
        px
    };
    // The one's draws between the other's, each seeing its own.
    for (blue, (r, g)) in [(1.0, (0, 1)), (0.0, (1, 1))] {
        call(&mut pages, host, "clearColor", &[0.0, 0.0, blue, 1.0]);
        call(&mut pages, host, "clear", &[16384.0]);
        world.eval(&format!("paint({r}, {g})"), "page.js").unwrap();
        assert_eq!(read(&mut pages), [0, 0, (blue * 255.0) as u8, 255], "the host's pixel");
        world.eval(&format!("want({}, {})", r * 255, g * 255), "page.js").unwrap();
    }
    assert_eq!(call(&mut pages, host, "getError", &[]), Ret::Num(0.0));
}
