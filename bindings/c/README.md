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

**Edit and see**: with `options.watch = true`, a page is loaded again when one of its files is saved, with the values it had. A
mistake is told on the standard error, with its file, line and column, and the page stays. A style given by `set_style` is given
again by the program, in `Handlers::loaded`. Froglet's compiler `frog` builds the pages, from the `PATH`, `$LILYFRAME_FROG` or
`lilyframe::init`.

**What ships**: the folder that `frog embed --release ui` makes of the pages, the library `lilyframe_embed`, and
`lilyframe_jsbridge` beside it for pages that have JavaScript. No compiler: `lilyframe::init`, whose `frog` is then `""`,
says that there is none to look for.

**An HTML page** is bound the same way: `lilyframe.values`, `lilyframe.provide({heal})` and `await lilyframe.app.price("Sword")`
in its scripts, or `data-value="health"` and `data-call="use"` without a script ([`examples/menu.cpp`](examples/menu.cpp)).

**A function that answers later** takes an `Answer<T>` last, and may give it to another thread:
`page.define("price", [](std::string item, lilyframe::Answer<int> answer) { shop.ask(item, answer); })`, then `answer(250)` or
`answer.fail("sold out")`. What a function throws is the error the page gets.

**Input** goes in by `hud.pointer`, `wheel`, `key`, `text`, `compose`. **Pixels** without a copy: `View::acquire` (an IOSurface, a
Metal texture), and `hud.id()` is the view for the rest of the C interface (`lfe_view_fill`): see [`../engine`](../engine).
`lilyframe::View` is the same without the bindings: `load_file`, `load_folder`, `load_html`, `post` and `Handlers`
([`examples/view.cpp`](examples/view.cpp)).

## Run

`make hud`, `make rules`, `make menu`, `make view` build an example in `build/` and run it on the shared pages, without a window;
their pictures are `build/*.bmp`. `make example` is the hud in C. With CMake 3.21 or later, in another project:

```cmake
add_subdirectory(path/to/bindings/c lilyframe)
target_link_libraries(app PRIVATE lilyframe::embed)
lilyframe_copy_libraries(app)                         # the two libraries beside the program, which finds them there
```

The library is linked, not searched for at run time. CMake takes the file named by `-DLILYFRAME_EMBED` or by
`$LILYFRAME_EMBED` (one that is named is that one or none), else the one beside `CMakeLists.txt`, else the one in `../lib`.
`bash check.sh` is the check, without a window.

## What was run

`bash check.sh`, on 2026-12-23, on a Mac (Apple silicon, macOS 27) with Apple clang 21 and CMake 4.2.3, the library's release
build and Froglet's compiler written in Froglet. Every warning is an error, and the programs have the address and undefined
behaviour sanitizers (the library does not):

- `example.c` in C11; the four examples and `check.cpp` in C++17 and C++20: what they print, the colours of their pictures;
- `check.cpp`: 225 checks of a page in HTML, on the program's thread and on its own, and of the hud, the rules, named mistakes and
  a page that is saved, in Froglet;
- the same examples by CMake, and another project that takes `lilyframe::embed` and is moved elsewhere.

The listing above was compiled and run. Not run: GCC, MSVC, Windows, Linux, a page built with `--release`.

## Limits

- A page belongs to the thread of its first `update` or `wait`. A `View` that ends on another leaves its page there: `destroy()`
  says so (`LFE_WRONG_THREAD`), a destructor cannot. With `options.threaded`, your functions are called on the page's thread.
- A script waits for its answers: a function given to a `Script` answers before it returns.
- `call` waits up to ten seconds for the page; `on_change` is told at the next `update`, `wait` or `dispatch`, never inside `call`.
- The examples have no window: they write a picture in a file. Mapping the events of a toolkit to the input functions is the
  application's part ([`../engine`](../engine) has it for SDL3 and AppKit).
