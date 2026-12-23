// A settings menu in HTML, CSS and JavaScript, bound to a C++ program as a Froglet page is: make menu
//
//     menu <menu.html> <picture.bmp>
#include "lilyframe.hpp"

#include <iostream>

#include "bmp.h"

int main(int argc, char **argv) try {
    if (argc != 3) return std::cerr << "usage: " << argv[0] << " <menu.html> <picture.bmp>\n", 2;
    auto menu = lilyframe::Page::open(argv[1], {294, 200, 2});

    // data-call="save" in the page calls this.
    menu.define("save", [&] {
        std::cout << menu.get<std::string>("name") << " saves, volume " << menu.get<int>("volume") << "\n";
    });
    menu.on_change("volume", [](int now) { std::cout << "volume " << now << "\n"; });

    menu.set("name", "Zo\xc3\xa9");
    menu.set("volume", 30);
    std::cout << "change gives " << menu.call<int>("change", 40) << "\n";
    menu.set_style("--accent", "#7048e8");
    menu.wait();

    // A click on Save, as a window would pass it on.
    menu.pointer(LFE_POINTER_DOWN, 250, 160);
    menu.pointer(LFE_POINTER_UP, 250, 160);
    menu.pointer(LFE_POINTER_LEAVE, 0, 0);

    menu.wait();
    lilyframe::Picture picture;
    menu.refresh(picture);
    return !save_bmp(argv[2], picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
