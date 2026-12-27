// A page in Froglet and MOSS used by a C++ program, without a window: make hud
//
//     hud <hud.fletx> <picture.bmp>
#include "lilyframe.hpp"

#include <iostream>
#include <map>

#include "bmp.h"

struct Item {
    std::string name;
    int count;
    std::string rank;
};

void to_json(std::string &to, const Item &item) {
    lilyframe::json::fields(to, "name", item.name, "count", item.count, "rank", item.rank);
}

int main(int argc, char **argv) try {
    if (argc != 3) return std::cerr << "usage: " << argv[0] << " <hud.fletx> <picture.bmp>\n", 2;
    std::vector<Item> bag{{"Sword", 1, "epic"}, {"Potion", 5, "common"}};
    const std::map<std::string, int> prices{{"Sword", 250}, {"Potion", 12}};
    auto hud = lilyframe::Page::open(argv[1], {292, 170, 2});

    // What the page may ask of this program.
    hud.define("price", [&](std::string item) { return prices.at(item); });
    hud.define("use", [&](std::string name) {
        std::cout << "the player uses " << name << "\n";
        for (Item &item : bag) item.count -= item.name == name;
        hud.set("items", bag);
    });
    hud.on_change("health", [](int now) { std::cout << "health is " << now << "\n"; });

    // What this program gives the page.
    hud.set("health", 25);
    hud.set("items", bag);
    hud.wait();  // (With a window: hud.update() at each frame.)

    // A click on the second slot, as a window would pass it on.
    hud.pointer(LFE_POINTER_DOWN, 40, 118);
    hud.pointer(LFE_POINTER_UP, 40, 118);

    // A function of the page's, and a MOSS token.
    const int now = hud.call<int>("heal", 50);
    std::cout << "heal gives " << now << "\n";
    hud.set_style("color.accent", "#2f9e44");

    hud.wait();
    lilyframe::Picture picture;
    hud.refresh(picture);
    return !save_bmp(argv[2], picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
