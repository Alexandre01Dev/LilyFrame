# LilyFrame in Rust

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a Rust program: as pixels in memory, for
winit, SDL, a game engine or no window at all. The crate `lilyframe-embed` has no dependency and no build script.

```rust,no_run
use lilyframe_embed::{Page, Picture, ViewOptions, record};

record! {
    struct Item { name: String, count: i64, rank: String }
}

fn main() -> Result<(), lilyframe_embed::Error> {
    // Its .moss styles come with it; "menu.html" opens too.
    let hud = Page::open("ui/hud.fletx", ViewOptions { width: 300, height: 260, scale: 2.0, ..ViewOptions::default() })?;
    hud.define("price", |item: String| if item == "Sword" { 250 } else { 12 })?; // its `extern "app" fun price(item: String): Int`
    hud.define("use", |item: String| println!("{item} is used"))?;
    hud.on_change("health", |health: i64| println!("{health}")); // when the page changes it
    hud.set("health", 73)?; // the `store` of the page
    hud.set("items", vec![Item { name: "Sword".into(), count: 1, rank: "epic".into() }])?;
    let _now: i64 = hud.call("heal", 10)?; // its `export fun heal(amount: Int): Int`
    hud.set_style("color.accent", "#2f9e44")?; // a MOSS token

    let mut picture = Picture::new();
    loop {
        hud.update()?; // its turn: your functions are called from here
        if hud.refresh(&mut picture)? {
            // Upload `picture.frame().dirty` from `picture.pixels()`: BGRA, premultiplied, the top row first.
        }
    }
}
```

A wrong name or type is an error at the call: `the page has no value helth: health?`. The page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78.

- **Values** are Rust's own numbers, `bool`, `String`, `Option`, `Vec`, `HashMap`, `BTreeMap`, the structs and enums written in
  `record!`, and `json::Value` for anything. `set_json`, `get_json`, `call_json` and `define_json` take and give the text, for
  serde or another library.
- **Arguments** are one value, a tuple of them, or `()`: `rules.call::<Hit>("strike", (10, 3))?`.
- **A function given to the page** takes up to six parameters and returns a value, nothing, or a `Result`, whose error is thrown
  in the page where it called (a site hears only `buy failed`, and `Event::Console` has the reason). A panic is caught and told
  too. To answer later, from any thread, take an `Answer` first:

```rust,no_run
# fn ask_the_shop(_: &str) -> i64 { 0 }
# fn give(page: &lilyframe_embed::Page) -> Result<(), lilyframe_embed::Error> {
page.define("price", |answer: lilyframe_embed::Answer, item: String| {
    std::thread::spawn(move || answer.send(ask_the_shop(&item)));
})
# }
```

**Froglet without a page**, for rules, tools and mods: `let rules = Script::open("mods/rules.flet")?`, then `define`, `set`, `get`
and `call` as above ([`examples/rules.rs`](examples/rules.rs)).

**Edit and see**: with `ViewOptions { watch: true, .. }` the page is loaded again when one of its files is saved, with the values
it had. A mistake is told on the standard error, with its file, line and column, and the page stays. A mistake found by `open` is
its error. Froglet's compiler `frog` builds the pages, from the `PATH`, `$LILYFRAME_FROG` or `init(&Library { frog, .. })`.

**An HTML page** is bound the same way: `lilyframe.values`, `lilyframe.provide({heal})` and `await lilyframe.app.price("Sword")`
in its scripts, or `data-value="health"` and `data-call="use"` without a script ([`examples/menu.rs`](examples/menu.rs)).

**A page of the web** opens with the same call, by its address ([`examples/site.rs`](examples/site.rs)):

```rust,no_run
# fn main() -> Result<(), lilyframe_embed::Error> {
# use lilyframe_embed::{Event, Page, ViewOptions};
let site = Page::open("https://example.com", ViewOptions { width: 900, height: 600, ..ViewOptions::default() })?;
while let Some(event) = site.poll()? {
    if let Event::Address { address, .. } = event {
        println!("{address}"); // whose page it is, for the user to see
    }
}
# Ok(())
# }
```

It has nothing of the application's until the application binds its site ([`examples/bound.rs`](examples/bound.rs)):

```rust,no_run
# fn sell(item: &str) -> Result<String, String> { Ok(format!("Sold: {item}")) }
# fn bind(site: &lilyframe_embed::Page) -> Result<(), lilyframe_embed::Error> {
# use lilyframe_embed::Go;
let shop = "https://shop.example.com";
site.define("buy", |item: String| sell(&item))?; // in its scripts: `await lilyframe.app.buy("Potion")`
site.allow(shop, &["buy"], &["gold"])?; // for its pages alone; before it opens: its scripts look for it as they start
site.show(shop)?;
site.set("gold", 100)?; // `lilyframe.values.gold`; after `show`, which forgets the values
let _lower: i64 = site.call("discount", 25)?; // its `lilyframe.provide({discount})`
let _title: String = site.run("document.title", Some(shop))?; // a script, in a page that provides nothing
site.go(Go::Back)?; // `Event::Address` says whether there is a page to go back to
# Ok(())
# }
```

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as the
site wants: what counts stays in the application. What the application says goes to the page of the last `Event::Address` it took: one
that never calls `poll` speaks to whatever page is there. `disallow(shop)` takes everything back. What cannot be shown is an error or
`Event::LoadFailed`, with the reason. On a Mac with Apple silicon only, which `machine()?.web` tells: the folder `web` is beside the
library there, or where `init(&Library { page_host, .. })` says.

**Input** goes in by `pointer_move`, `pointer_down`, `pointer_up`, `wheel`, `key`, `text` and `compose`. Keys go by
`KeyboardEvent.code` names, or by GLFW's numbers. When the user asks to paste, call `clipboard` before passing the key on; write
the system's clipboard on `Event::Clipboard`.

**Pixels**: `refresh` keeps a copy up to date; `acquire` holds the newest picture without a copy until the guard is dropped;
`acquire_surface` (macOS) gives it as an `IOSurfaceRef`, for Metal, wgpu or Core Animation.

**Threads**: the thread that opens a page runs it (the type is not `Send`), in `update` and the waits. `Page::threaded` gives one
that a thread of the library's runs, used from any thread: the functions given to it are called there, so they are `Send`.
`ViewOptions::wake` tells the application's loop that there is something for it: only post there.

`View` is the same without the bindings: `load_file`, `load_folder`, `load_html`, `post` and the events
([`examples/headless.rs`](examples/headless.rs)).

## Run

```sh
cargo run --example hud -- hud.bmp         # Froglet over a game's scene, its bag clicked
cargo run --example rules                  # a Froglet script
cargo run --example menu -- menu.bmp       # HTML
cargo run --example headless -- page.bmp   # a plain view
cargo run --example site -- site.bmp https://example.com
python3 ../site/serve.py cargo run --example bound --   # a site bound to it: the shop of ../site, served on 127.0.0.1
cargo test                                 # the check: 0 or 1
```

None of them opens a window; a name given is the file of the last picture. Without a frog, `cargo test` says what it did not
check.

## What a shipped program holds

- `lilyframe_embed` and `lilyframe_jsbridge` side by side (the second for pages with JavaScript). They are looked for in the file
  given to `init`, then `$LILYFRAME_EMBED`, then the program's folder (on a Mac `../Frameworks` too), then, in a debug build only,
  in `bindings/lib` of this repository, which `bash bindings/build.sh` fills.
- For pages of the web, the folder `web` beside them.
- For Froglet, what `frog embed --release ui` makes beside the pages. No compiler: give `init` an empty path as `frog`.

## What was run

On 2026-12-23, on a Mac (Apple silicon, macOS 27), with the library's release build and Froglet's compiler written in Froglet:
`cargo test` in debug and in release with rustc 1.98.1, with a frog and without, clippy and rustdoc without a warning, and the four
examples, whose pictures were looked at. On 2026-12-24 again, in debug and with a frog: `cargo test`, clippy and rustdoc, and the
examples `site` and `bound` on pages of 127.0.0.1. Not run: a site of the internet; Windows and Linux, whose loading code
(`LoadLibraryExW`, `dlopen`) was not even compiled for Windows; a page built with `--release`.

## Limits

- An answer that comes later needs a page that waits for it: HTML's `await lilyframe.app.price()`. A Froglet
  `extern "app" fun price(item: String): Int` has its answer at once: there, an `Answer` comes too late, and the page is told null.
- `call` waits ten seconds at most. `start` and `result` have the time you give.
- `lfe_view_fill` (the library writes an OpenGL, Metal or D3D11 texture itself) and `LFE_SURFACE_METAL_TEXTURE` are not wrapped:
  upload `dirty` from the pixels, or make the texture over the IOSurface.
- No example with a window: this crate has no dependency, and the standard library has none.
- A page needs a stack of 1 MiB, others with their scripts one of 2 MiB. A Windows program's main thread has 1 MiB in all, and a
  `std::thread` 2 MiB: use `Page::threaded`, or a thread made with a larger `stack_size`.
