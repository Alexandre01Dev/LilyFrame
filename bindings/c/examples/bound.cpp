// A site bound to a C++ program, without a window: the purse and the prices are the program's. make bound
//
//     bound [<address> [<picture.bmp>]]          the shop of ../site, after: python3 ../site/serve.py
#include "lilyframe.hpp"

#include <cmath>
#include <iostream>

#include "bmp.h"

int main(int argc, char **argv) try {
    const std::string address = argc > 1 ? argv[1] : "http://127.0.0.1:8123/shop.html";
    const std::string shop = address.substr(0, address.find('/', address.find("//") + 2));  // "http://127.0.0.1:8123"

    const std::map<std::string, int> prices{{"Potion", 12}, {"Sword", 90}};
    long gold = 100;
    int off = 0;

    lilyframe::Page page({360, 260, 2});
    page.define("buy", [&](std::string item) -> std::string {
        // The site names an item. What it costs is looked up here.
        const long price = std::lround(prices.at(item) * (100 - off) / 100.0);
        if (price > gold) return "Not enough gold";
        page.set("gold", gold -= price);
        std::cout << "bought: " << item << " for " << price << ", " << gold << " gold left\n";
        return "Sold: " + item;
    });
    page.allow(shop, {"buy"}, {"gold"});
    page.show(address);
    page.set("gold", gold);
    page.wait();

    // Clicks on its buttons, as a window would pass them on, and what the site says then.
    const auto click = [&](float y) {
        page.pointer(LFE_POINTER_DOWN, 180, y);
        page.pointer(LFE_POINTER_UP, 180, y);
        page.wait();
        std::cout << "the site: " << page.run<std::string>("document.getElementById('said').textContent", shop) << "\n";
    };
    click(106);  // Potion
    click(158);  // Sword

    off = 25;
    std::cout << page.call<int>("discount", off) << " prices of the site's are lower\n";
    click(158);

    lilyframe::Picture picture;
    page.refresh(picture);
    return !save_bmp(argc > 2 ? argv[2] : "bound.bmp", picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
