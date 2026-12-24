# The examples, built in build/ and run on the shared pages: make hud, rules, menu or view; make example is the hud in C, and
# make site ADDRESS=https://example.com a page of the web. make bound: a site bound to the program, served by python3.
# They need the library (bash ../build.sh) and, for pages in Froglet, its compiler: frog on the PATH, or $LILYFRAME_FROG.
LIBRARY ?= $(CURDIR)/../lib
PAGES ?= $(CURDIR)/../examples
ADDRESS ?= https://example.com
FLAGS = -O1 -Wall -Wextra -I. -I../../native/lilyframe-embed/include -L"$(LIBRARY)" -llilyframe_embed "-Wl,-rpath,$(LIBRARY)"

hud: build/hud
	build/hud "$(PAGES)/hud.fletx" build/hud.bmp
rules: build/rules
	build/rules "$(PAGES)/rules.flet"
menu: build/menu
	build/menu "$(PAGES)/menu.html" build/menu.bmp
view: build/view
	build/view "$(CURDIR)/../page" build/view.bmp
site: build/site
	build/site $(ADDRESS) build/site.bmp
bound: build/bound
	python3 ../site/serve.py sh -c 'build/bound "$$0" build/bound.bmp'
example: build/example
	build/example "$(PAGES)/hud.fletx" build/example.bmp

build/example: example.c examples/bmp.h | build
	$(CC) -std=c11 $< $(FLAGS) -o $@
build/%: examples/%.cpp examples/bmp.h lilyframe.hpp lilyframe_json.hpp | build
	$(CXX) -std=c++17 $< $(FLAGS) -o $@
build:
	mkdir -p build

.PHONY: hud rules menu view site bound example
