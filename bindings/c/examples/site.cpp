// A page of the web in a C++ program, without a window: make site
//
//     site [<address> [<picture.bmp>]]
#include "lilyframe.hpp"

#include <iostream>

#include "bmp.h"

int main(int argc, char **argv) try {
    lilyframe::Handlers on;
    on.address = [](std::string_view address) { std::cout << "the page of " << address << "\n"; };  // A window shows it to its user.
    on.loaded = [](std::string_view title) { std::cout << "its title is " << title << "\n"; };

    auto site = lilyframe::Page::open(argc > 1 ? argv[1] : "https://example.com", {900, 600, 2});
    try {
        site.wait();  // Its pictures and its fonts come after it.
    } catch (const lilyframe::Error &error) {
        if (error.status() != LFE_TIMEOUT) throw;  // (A page may never rest.)
    }
    site.dispatch(on);

    lilyframe::Picture picture;
    site.refresh(picture);
    return !save_bmp(argc > 2 ? argv[2] : "site.bmp", picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
