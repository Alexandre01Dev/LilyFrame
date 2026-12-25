# LilyFrame in C and C++

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a C or C++ program: as pixels in memory,
or as a texture of its own engine. In C++17, two headers and no other dependency; in C, the header of the library.

```cpp
#include "lilyframe.hpp"

struct Item { std::string name; int count; std::string rank; };
void to_json(std::string &to, const Item &item) {
    lilyframe::json::fields(to, "name", item.name, "count", item.count, "rank", item.rank);
}

auto hud = lilyframe::Page::open("ui/hud.fletx", {300, 260, 2});      // its .moss styles come with it; "menu.html" opens too
hud.define("price", [&](std::string item) { return prices.at(item); }); // its `extern "app" fun price(item: String): Int`
hud.define("use", [&](std::string item) { bag.use(item); });
hud.on_change("health", [](int now) { std::cout << now << "\n"; });   // when the page changes it
hud.set("health", 73);                                                // the `store` of the page
hud.set("items", std::vector<Item>{{"Sword", 1, "rare"}});
int now = hud.call<int>("heal", 10);                                  // its `export fun heal(amount: Int): Int`
hud.set_style("color.accent", "#2f9e44");                             // a MOSS token

lilyframe::Picture picture;
while (running) {
    hud.update();                                                     // its turn: your functions are called from here
    if (hud.refresh(picture))                                         // picture.pixels, .width, .height, .stride: B, G, R, A
        for (const lfe_rect &r : picture.changed) upload(picture, r); // what changed since the last refresh
}
```

A wrong name or type is an error at the call, `lilyframe::Error`: `the page has no value helth: health?`. The same page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78; the program is
[`examples/hud.cpp`](examples/hud.cpp). In plain C it is [`example.c`](example.c): `lfe_view_open`, `lfe_view_set_int`,
`lfe_view_define`, `lfe_view_call`, with lists and records as JSON texts.

A structure is described by two functions beside it, `to_json` to give it and `from_json` to take it, both by `json::fields`.
Numbers, texts, `bool`, `std::optional`, `std::vector` and `std::map<std::string, T>` need none. A program that has its own JSON
library uses `set_json`, `get_json`, `call_json` and `define_json`, which are texts.

**Froglet without a page**, for rules, tools and mods: `auto rules = lilyframe::Script::open("mods/rules.flet")`, then `define`,
`set`, `get` and `call` as above ([`examples/rules.cpp`](examples/rules.cpp)).

**Edit and see**: with `options.watch = true`, a page is loaded again when one of its files is saved, with the values it had
and the styles the program gave. A mistake is told on the standard error, with its file, line and column, and the page stays.
Froglet's compiler `frog` builds the pages, from the `PATH`, `$LILYFRAME_FROG` or `lilyframe::init`.

**What ships**: the folder that `frog embed --release ui` makes of the pages, the library `lilyframe_embed`, and
`lilyframe_jsbridge` beside it for pages that have JavaScript, and the folder `web` for pages of the web. No
compiler: `lilyframe::init`, whose `frog` is then `""`, says that there is none to look for.

**An HTML page** is bound the same way: `lilyframe.values`, `lilyframe.provide({heal})` and `await lilyframe.app.price("Sword")`
in its scripts, or `data-value="health"` and `data-call="use"` without a script ([`examples/menu.cpp`](examples/menu.cpp)).

**A page of the web** opens with the same call, by its address ([`examples/site.cpp`](examples/site.cpp)):

```cpp
auto site = lilyframe::Page::open("https://example.com", {900, 600, 2});
lilyframe::Handlers on;
on.address = [&](std::string_view address) { bar.show(address); }; // whose page it is, for the user to see
site.update();
site.dispatch(on);                                                 // its pictures and its input are any page's
```

It has nothing of the program's until the program binds its site ([`examples/bound.cpp`](examples/bound.cpp)):

```cpp
const std::string shop = "https://shop.example.com";
site.define("buy", [&](std::string item) { return sell(item); });  // in its scripts: await lilyframe.app.buy("Potion")
site.allow(shop, {"buy"}, {"gold"});                               // for its pages alone; before it opens: its scripts look for it
site.show(shop);
site.set("gold", 100);                                             // lilyframe.values.gold; after show, which forgets the values
int lower = site.call<int>("discount", 25);                        // its lilyframe.provide({discount})
auto title = site.run<std::string>("document.title", shop);        // a script, in a page that provides nothing
if (site.can_go_back()) site.go(lilyframe::Go::back);
```

In C: `lfe_view_define(view, "buy", buy, &game)`, then `lfe_view_allow(view, "https://shop.example.com", "buy", "gold")`, names with a
space between; `lfe_view_run` and `lfe_view_go` for the rest.

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as the
site wants: what counts stays in the program. What the program says goes to the page whose address it was told last: one that never
calls `poll` or `dispatch` speaks to whatever page is there. `disallow(shop)` takes everything back. What cannot be shown is an `Error` or
`Handlers::load_failed`, with the reason. On a Mac with Apple silicon only: the folder `web` is beside the library there, or where
`Setup::page_host` says.

**A function that answers later** takes an `Answer<T>` last, and may give it to another thread:
`page.define("price", [](std::string item, lilyframe::Answer<int> answer) { shop.ask(item, answer); })`, then `answer(250)` or
`answer.fail("sold out")`. What a function throws is the error a page of your own gets. A site hears only `price failed`, and
`Handlers::console` has the reason.

**Input** goes in by `hud.pointer`, `wheel`, `key`, `text`, `compose`. **Pixels** without a copy: `View::acquire` (an IOSurface, a
Metal texture), and `hud.id()` is the view for the rest of the C interface (`lfe_view_fill`): see [`../engine`](../engine).
`lilyframe::View` is the same without the bindings: `load_file`, `load_folder`, `load_html`, `post` and `Handlers`
([`examples/view.cpp`](examples/view.cpp)).

## Run

`make hud`, `make rules`, `make menu`, `make view` build an example in `build/` and run it on the shared pages, without a window;
their pictures are `build/*.bmp`. `make example` is the hud in C, and `make site ADDRESS=https://example.com` a page
of the web. `make bound` binds one: the shop of [`../site`](../site), served on 127.0.0.1 by Python. With CMake 3.21 or later, in
another project:

```cmake
add_subdirectory(path/to/bindings/c lilyframe)
target_link_libraries(app PRIVATE lilyframe::embed)
lilyframe_copy_libraries(app)                         # the libraries, and web, beside the program, which finds them there
```

The library is linked, not searched for at run time. CMake takes the file named by `-DLILYFRAME_EMBED` or by
`$LILYFRAME_EMBED` (one that is named is that one or none), else the one beside `CMakeLists.txt`, else the one in `../lib`.
`bash check.sh` is the check, without a window.

## What was run

`bash check.sh`, on 2026-12-24, on a Mac (Apple silicon, macOS 27) with Apple clang 21 and CMake 4.2.3, the library's release
build and Froglet's compiler written in Froglet. Every warning is an error, and the programs have the address and undefined
behaviour sanitizers (the library does not):

- `example.c` in C11; the six examples and `check.cpp` in C++17 and C++20: what they print, the colours of their pictures;
- `check.cpp`: 348 checks of a page in HTML, on the program's thread and on its own, of pages of the web from small servers of
  its own on 127.0.0.1, bound to the program and not, and of the hud, the rules, named mistakes and a page that is saved, in Froglet;
- the same examples by CMake, and another project that takes `lilyframe::embed` and is moved elsewhere.

The first listing above was compiled and run on 2026-12-23. Not run: a site of the internet, GCC, MSVC, Windows,
Linux, a page built with `--release`.

## Limits

- A page belongs to the thread of its first `update` or `wait`. A `View` that ends on another leaves its page there: `destroy()`
  says so (`LFE_WRONG_THREAD`), a destructor cannot. With `options.threaded`, your functions are called on the page's thread.
- A script waits for its answers: a function given to a `Script` answers before it returns.
- `call` waits up to ten seconds for the page; `on_change` is told at the next `update`, `wait` or `dispatch`, never inside `call`.
  For a page of the web, a program that uses `poll` or `dispatch` is told there alone.
- The examples have no window: they write a picture in a file. Mapping the events of a toolkit to the input functions is the
  application's part ([`../engine`](../engine) has it for SDL3 and AppKit).
