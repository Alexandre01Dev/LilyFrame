# The examples, built in build/ and run on the shared pages: make hud, rules, menu or view; make example is the hud in C.
# They need the library (bash ../build.sh) and, for pages in Froglet, its compiler: frog on the PATH, or $LILYFRAME_FROG.
LIBRARY ?= $(abspath ../lib)
PAGES ?= $(abspath ../examples)
FLAGS = -O1 -Wall -Wextra -I. -I../../native/lilyframe-embed/include -L$(LIBRARY) -llilyframe_embed -Wl,-rpath,$(LIBRARY)

hud: build/hud
	build/hud $(PAGES)/hud.fletx build/hud.bmp
rules: build/rules
	build/rules $(PAGES)/rules.flet
menu: build/menu
	build/menu $(PAGES)/menu.html build/menu.bmp
view: build/view
	build/view $(abspath ../page) build/view.bmp
example: build/example
	build/example $(PAGES)/hud.fletx build/example.bmp

build/example: example.c examples/bmp.h | build
	$(CC) -std=c11 $< $(FLAGS) -o $@
build/%: examples/%.cpp examples/bmp.h lilyframe.hpp lilyframe_json.hpp | build
	$(CXX) -std=c++17 $< $(FLAGS) -o $@
build:
	mkdir -p build

.PHONY: hud rules menu view example
