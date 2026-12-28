// Une page en Froglet et MOSS, dans un programme C++ sans fenêtre : make hud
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

    // Ce que la page peut demander à ce programme.
    hud.define("price", [&](std::string item) { return prices.at(item); });
    hud.define("use", [&](std::string name) {
        std::cout << "le joueur utilise " << name << "\n";
        for (Item &item : bag) item.count -= item.name == name;
        hud.set("items", bag);
    });
    hud.on_change("health", [](int now) { std::cout << "la santé est à " << now << "\n"; });

    // Ce que ce programme donne à la page.
    hud.set("health", 25);
    hud.set("items", bag);
    hud.wait();  // (Avec une fenêtre : hud.update() à chaque image.)

    // Un clic sur la deuxième case, comme le passerait une fenêtre.
    hud.pointer(LFE_POINTER_DOWN, 40, 118);
    hud.pointer(LFE_POINTER_UP, 40, 118);

    // Une fonction de la page, et un jeton MOSS.
    const int now = hud.call<int>("heal", 50);
    std::cout << "heal rend " << now << "\n";
    hud.set_style("color.accent", "#2f9e44");

    hud.wait();
    lilyframe::Picture picture;
    hud.refresh(picture);
    return !save_bmp(argv[2], picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
