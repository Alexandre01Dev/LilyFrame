// The page ../examples/hud.fletx by the names it has. Its values, functions and styles are in hud.hpp, which `frog embed`
// wrote: a wrong name or a wrong type is an error of the C++ compiler's.
//
//     use <hud.fletx>
#include "hud.hpp"

#include <iostream>

int main(int argc, char **argv) try {
    if (argc != 2) return std::cerr << "usage: " << argv[0] << " <hud.fletx>\n", 2;
    Hud page = Hud::open(argv[1], {292, 170});
    std::vector<Hud::Item> bag{{"Sword", 1, Hud::Rank::epic}, {"Potion", 5, Hud::Rank::common}};

    page.define_price([](std::string name) { return name == "Sword" ? 250 : 12; });
    page.define_use([&](std::string name) {
        std::cout << "the player uses " << name << "\n";
        for (Hud::Item &item : bag) item.count -= item.name == name;
        page.set_items(bag);
    });
    page.on_health([](std::int64_t now) { std::cout << "the page says health is " << now << "\n"; });
    page.set_health(25);
    page.set_items(bag);
    page.page().wait();

    const auto healed = page.heal(50);
    page.page().wait();  // (In C++ a listener is told at the next update or wait, never inside a call.)
    std::cout << "heal answers " << healed << "\n";
    page.page().pointer(LFE_POINTER_DOWN, 40, 118);  // The second slot of the bag.
    page.page().pointer(LFE_POINTER_UP, 40, 118);
    page.page().wait();
    const char *between = "";
    for (const Hud::Item &item : page.items()) {
        const char *rank = item.rank == Hud::Rank::epic ? "epic" : item.rank == Hud::Rank::rare ? "rare" : "common";
        std::cout << between << item.name << " " << item.count << " " << rank;
        between = ", ";
    }
    std::cout << "\n";
    page.style().color_accent("#2f9e44");
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
