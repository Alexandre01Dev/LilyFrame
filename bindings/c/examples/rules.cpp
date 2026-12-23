// The rules of a fight, written in Froglet and called by a C++ program: make rules
//
//     rules <rules.flet>
#include "lilyframe.hpp"

#include <iostream>
#include <random>

struct Hit {
    int damage;
    bool critical;
};

void from_json(const lilyframe::json::Value &from, Hit &hit) {
    lilyframe::json::fields(from, "damage", hit.damage, "critical", hit.critical);
}

int main(int argc, char **argv) try {
    if (argc != 2) return std::cerr << "usage: " << argv[0] << " <rules.flet>\n", 2;
    std::mt19937 dice(7);
    auto rules = lilyframe::Script::open(argv[1]);
    rules.define("random", [&](unsigned most) { return dice() % most; });
    for (int i = 0; i < 3; i++) {
        std::cout << "level " << rules.get<int>("level") << " strikes:";
        for (int j = 0; j < 8; j++) {
            const Hit hit = rules.call<Hit>("strike", 10, 3);
            std::cout << ' ' << hit.damage << (hit.critical ? "!" : "");
        }
        std::cout << "\n";
        rules.call("levelUp");
    }
    return 0;
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
