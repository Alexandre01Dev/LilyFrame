// Any page, without the bindings: messages both ways, in JSON, and a user's input. bindings/page in a program without a window:
// make view
//
//     view <folder of the page> <picture.bmp>
#include "lilyframe.hpp"

#include <iostream>

#include "bmp.h"

static void click(lilyframe::View &view, float x, float y) {
    view.pointer(LFE_POINTER_MOVE, x, y);
    view.pointer(LFE_POINTER_DOWN, x, y);
    view.pointer(LFE_POINTER_UP, x, y);
}

int main(int argc, char **argv) try {
    if (argc != 3) return std::cerr << "usage: " << argv[0] << " <folder of the page, absolute> <picture.bmp>\n", 2;
    lilyframe::View view({480, 400});
    lilyframe::Handlers on;
    on.message = [](std::string_view json) { std::cout << "the page says " << json << "\n"; };
    const auto listen = [&] {
        view.wait();
        view.dispatch(on);
    };
    view.load_folder(argv[1]);
    view.post(R"({"host": "C++"})");  // to the page's lilyframe.onmessage
    listen();

    click(view, 100, 130);
    listen();
    click(view, 200, 180);
    view.text("Zo\xc3\xa9");
    listen();

    view.pointer(LFE_POINTER_LEAVE, 0, 0);
    view.resize(480, 400, 2);
    listen();
    lilyframe::Picture picture;
    view.refresh(picture);
    return !save_bmp(argv[2], picture.pixels.data(), picture.width, picture.height);
} catch (const std::exception &error) {
    std::cerr << error.what() << "\n";
    return 1;
}
