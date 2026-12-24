// Uses and misuses lilyframe.hpp: check <bindings/page> [<a copy of bindings/examples, where Froglet's pages are built>].
// $PAGE_HOST: the folder given for pages of the web; else none is given.
// check --site <an example's program> <picture.bmp> [<page.html>]: runs it with the address of a page of this one's own server.
// Compiled and run by check.sh.
#include "lilyframe.hpp"

#include "check_site.h"

#include <atomic>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <thread>

#include <unistd.h>

using namespace std::chrono_literals;
using namespace lilyframe;

static int checks, failures;

static void check(bool right, const char *what, int line) {
    checks++;
    if (right) return;
    failures++;
    std::cout << "  line " << line << ": " << what << "\n";
}
#define CHECK(x) check((x), #x, __LINE__)

template <class Call>
static void refused(std::uint32_t status, Call call, int line) {
    try {
        call();
        check(false, "a call is not refused", line);
    } catch (const Error &error) {
        check(error.status() == status && *error.what() != 0, error.what(), line);
    }
}
#define REFUSED(status, call) refused(status, [&] { call; }, __LINE__)

/// A mistake whose sentence has these words.
template <class Call> static void named(Call call, std::vector<std::string_view> words, int line) {
    try {
        call();
        check(false, "a mistake is not refused", line);
    } catch (const Error &error) {
        for (const std::string_view word : words) check(std::string_view(error.what()).find(word) != word.npos, error.what(), line);
    }
}
#define NAMED(call, ...) named([&] { call; }, {__VA_ARGS__}, __LINE__)

/// Whether the page says this message within a minute (a busy machine is slow, not wrong).
static bool told(View &view, std::string_view json) {
    bool found = false;
    Handlers on;
    on.message = [&](std::string_view said) { found |= said == json; };
    for (int i = 0; i < 1200 && !found; i++) {
        try { view.wait(50ms); } catch (const Error &error) { if (error.status() != LFE_TIMEOUT) throw; }
        view.dispatch(on);
    }
    return found;
}

static void click(View &view, float x, float y) {
    for (std::uint32_t kind : {LFE_POINTER_MOVE, LFE_POINTER_DOWN, LFE_POINTER_UP}) view.pointer(kind, x, y);
}

/// The colour at a point given in CSS pixels, 0xRRGGBB.
static unsigned colour(const Picture &picture, float x, float y) {
    const auto at = [&](float side) { return static_cast<std::size_t>(side * picture.scale); };
    const std::uint8_t *pixel = &picture.pixels.at(at(y) * picture.stride + at(x) * 4);
    return static_cast<unsigned>(pixel[2] << 16 | pixel[1] << 8 | pixel[0]);
}

/// The button's own colour, away from its label.
static bool shows_button(const Picture &picture) { return colour(picture, 56, 140) == 0x2f6fde; }

/// Turns of the page until `right`, a minute at most.
template <class Right> static bool until(Page &page, bool threaded, Right right) {
    for (int i = 0; i < 6000; i++) {
        if (threaded) page.dispatch();
        else page.update();
        if (right()) return true;
        std::this_thread::sleep_for(10ms);
    }
    return false;
}

static void page_used(std::string_view site, bool threaded) {
    std::cout << "the page used" << (threaded ? ", on a thread of the library's\n" : "\n");
    std::atomic<int> wakes{0};
    Options options;
    options.width = 480;
    options.height = 400;
    options.threaded = threaded;
    options.wake = [&] {
        wakes++;
        throw std::runtime_error("a wake that fails");
    };
    View first(options);
    View view(std::move(first));
    REFUSED(LFE_INVALID_VIEW, first.focus(true));
    Picture picture;
    CHECK(!view.refresh(picture) && picture.pixels.empty());
    CHECK(!view.poll());

    view.load_folder(site);
    view.post(R"({"host": "a check"})");
    CHECK(told(view, R"({"kind":"ready"})"));
    CHECK(wakes > 0);
    CHECK(view.refresh(picture) && picture.width == 480 && picture.height == 400);
    CHECK(picture.stride == 480 * 4 && picture.scale == 1);
    CHECK(picture.changed.size() == 1 && picture.changed[0].width == 480 && picture.changed[0].height == 400);
    CHECK(shows_button(picture));
    CHECK(!view.refresh(picture) && picture.changed.empty());

    click(view, 100, 130);
    CHECK(told(view, R"({"kind":"count","count":1})"));
    CHECK(view.refresh(picture) && !picture.changed.empty());
    Picture whole;
    CHECK(view.refresh(whole) && (whole.number != picture.number || whole.pixels == picture.pixels));

    click(view, 200, 180);
    const std::string_view cut = "KeyA, and more than the key's name";
    view.key(LFE_KEY_DOWN, key_from_name(cut.substr(0, 4)), LFE_MOD_SHIFT, "A");
    view.key(LFE_KEY_UP, key_from_name("KeyA"));
    view.text(std::string_view("d\xc3\xa9 and more than the text", 3));
    CHECK(told(view, "{\"kind\":\"name\",\"name\":\"Ad\xc3\xa9\"}"));
    view.compose("\xe3\x81\x82", 0, 3);
    view.text("\xe4\xba\x9c");
    CHECK(told(view, "{\"kind\":\"name\",\"name\":\"Ad\xc3\xa9\xe4\xba\x9c\"}"));
#ifdef __APPLE__
    const std::uint32_t command = LFE_MOD_SUPER;
#else
    const std::uint32_t command = LFE_MOD_CONTROL;
#endif
    view.key(LFE_KEY_DOWN, key_from_name("a"), command, "a");
    view.key(LFE_KEY_DOWN, key_from_name("c"), command, "c");
    std::string copied;
    Handlers on;
    on.clipboard = [&](std::string_view text) { copied = text; };
    for (int i = 0; i < 1200 && copied.empty(); i++) {
        std::this_thread::sleep_for(5ms);
        if (!threaded) view.update();
        view.dispatch(on);
    }
    CHECK(copied == "Ad\xc3\xa9\xe4\xba\x9c");
    view.clipboard("Grace");
    view.key(LFE_KEY_DOWN, key_from_name("v"), command, "v");
    CHECK(told(view, R"({"kind":"name","name":"Grace"})"));

    view.wheel(200, 300, 0, 1);
    view.wheel(200, 300, 0, -20, LFE_WHEEL_PIXELS);
    view.color_scheme(true);
    view.focus(false);
    view.visible(false);
    view.visible(true);
    view.pointer(LFE_POINTER_LEAVE, 0, 0);
    view.resize(500, 420, 2);
    view.wait(60s);
    view.wheel(20, 20, 0, -100);
    view.wait(60s);
    CHECK(view.refresh(picture) && picture.width == 1000 && picture.height == 840 && picture.scale == 2);
    CHECK(picture.changed.size() == 1 && picture.changed[0].width == 1000 && picture.pixels.size() == 1000 * 840 * 4);
    CHECK(shows_button(picture));
    CHECK(view.alpha_at(56, 140) == 255 && view.alpha_at(-5, 0) == 0);

    std::optional<Held> held = view.acquire();
    CHECK(held && held->frame().pixels && held->frame().number == picture.number);
    CHECK(!view.acquire(LFE_SURFACE_PIXELS, picture.number));
    REFUSED(LFE_UNSUPPORTED, view.acquire(77));
    std::vector<Held> all;
    for (int i = 0; i < 3; i++) all.push_back(std::move(*view.acquire()));
    REFUSED(LFE_TOO_MANY, view.acquire());
    all.clear();
    if (threaded) REFUSED(LFE_UNSUPPORTED, view.update());

    const lfe_view number = view.id();
    view.destroy();
    view.destroy();
    CHECK(lfe_view_focus(number, 1) == LFE_INVALID_VIEW);
    REFUSED(LFE_INVALID_VIEW, view.text("a"));
    REFUSED(LFE_INVALID_VIEW, view.refresh(picture));
    REFUSED(LFE_INVALID_VIEW, view.dispatch({}));
    CHECK(held->frame().pixels[(140 * 2 * 1000 + 56 * 2) * 4] == 0xde);
}

struct Item {
    std::string name;
    int count = 1;
    std::string rank = "common";
};
void to_json(std::string &to, const Item &item) {
    json::fields(to, "name", item.name, "count", item.count, "rank", item.rank);
}
void from_json(const json::Value &from, Item &item) {
    json::fields(from, "name", item.name, "count", item.count, "rank", item.rank);
}

enum class Side { left, right };
void to_json(std::string &to, Side side) { json::write(to, side == Side::left ? "left" : "right"); }
void from_json(const json::Value &from, Side &side) { side = from.as_text() == "left" ? Side::left : Side::right; }

struct Hit {
    int damage = 0;
    bool critical = false;
    std::optional<std::string> note;
};
void from_json(const json::Value &from, Hit &hit) {
    json::fields(from, "damage", hit.damage, "critical", hit.critical, "note", hit.note);
}

static void values() {
    std::cout << "values as JSON\n";
    const auto again = [](const auto &value) {
        const json::Value read = json::Value::parse(json::stringify(value));
        return read.template as<std::decay_t<decltype(value)>>();
    };
    CHECK(json::stringify(std::vector<Item>{{"A \"b\"\\", 2, "rare"}, {"c"}}) ==
          R"([{"name":"A \"b\"\\","count":2,"rank":"rare"},{"name":"c","count":1,"rank":"common"}])");
    CHECK(json::list() == "[]" && json::list(1, "a", true, nullptr, 0.5) == R"([1,"a",true,null,0.5])");
    const std::map<std::string, std::vector<bool>> flags{{"a", {true, false}}, {"b", {}}};
    CHECK(json::stringify(flags) == R"({"a":[true,false],"b":[]})" && again(flags) == flags);
    CHECK(json::stringify(std::optional<Side>()) == "null" && again(std::optional(Side::right)) == Side::right);
    CHECK(again(INT64_MIN) == INT64_MIN && again(UINT32_MAX) == UINT32_MAX && again(0.1) == 0.1 && again(1e300) == 1e300);
    CHECK(again(0.1f) == 0.1f && json::Value::parse("3").as<double>() == 3);
    const std::string text("\0\x01\n\xc3\xa9\xf0\x9f\x97\xa1", 9);
    CHECK(again(text) == text);
    CHECK(json::Value::parse(R"("\u00e9\ud83d\udde1\ud83d\n\/")").as_text() == "\xc3\xa9\xf0\x9f\x97\xa1\xef\xbf\xbd\n/");
    const std::string whole = R"({"a":[1,{"b":null}],"c":-0.5,"d":{}})";
    const json::Value value = json::Value::parse(" " + whole + "\n");
    CHECK(json::stringify(value) == whole && value["none"].is_null() && value["a"].items()[1]["b"].is_null());
    for (const char *wrong : {"", "{", "[1,", "[1 2]", R"({"a"})", "{1:2}", "nul", R"("a)", R"("\u12")", "1 2", "-", "1e", "[1]]",
                              R"("a\)"}) {
        REFUSED(LFE_INVALID_ARGUMENT, json::Value::parse(wrong));
    }
    NAMED(json::Value::parse(std::string(200, '[')), "128");
    NAMED(json::stringify(0.0 / std::vector<double>{0}[0]), "finite");
    NAMED(json::Value::parse("300").as<std::uint8_t>(), "300");
    NAMED(json::Value::parse("-1").as<unsigned>(), "-1");
    NAMED(json::Value::parse("[1]").as<int>(), "a whole number", "a list");
    NAMED(json::Value::parse(R"({"name":"a","count":"b"})").as<Item>(), "count", "a whole number", "a text");
}

static const char MENU[] = R"(<!doctype html><style>:root{--accent:#ff0000} body{margin:0;background:var(--accent)}
button{position:absolute;left:0;top:60px;height:40px}</style>
<b data-value="health"></b><button data-call="use" data-with='["Sword"]'>Use</button>
<script>
lilyframe.values.level = 3;
lilyframe.provide({
    heal(amount) { return lilyframe.values.health += amount; },
    async cost(...items) { return (await lilyframe.app.price(...items)).count; },
    first(items) { return items[0]; },
    fail() { throw new Error("no luck"); },
});
</script>)";

static void bound_page(bool threaded) {
    std::cout << "an HTML page bound to the program" << (threaded ? ", on a thread of the library's\n" : "\n");
    Options options{300, 200};
    options.threaded = threaded;
    Page moved = Page::from_sources({{"menu.html", MENU}}, options);
    Page page = std::move(moved);
    REFUSED(LFE_INVALID_VIEW, moved.define("use", [] {}));

    // Values, both ways; a listener that fails is the program's.
    std::vector<int> healths;
    page.on_change("health", [&](int now) {
        healths.push_back(now);
        if (now == 16) throw std::runtime_error("a listener that fails");
    });
    page.set("health", 10);
    CHECK(page.get<int>("health") == 10 && page.get<std::int64_t>("level") == 3);
    CHECK(page.call<int>("heal", 5) == 15 && page.get<int>("health") == 15);
    CHECK(until(page, threaded, [&] { return !healths.empty(); }) && healths == std::vector<int>{15});
    page.send("heal", 1);
    try {
        until(page, threaded, [&] { return healths.size() == 2; });
        CHECK(!"the listener's exception is lost");
    } catch (const std::runtime_error &error) {
        CHECK(std::string_view(error.what()) == "a listener that fails");
    }
    const Item sword = page.call<Item>("first", std::vector<Item>{{"Sword", 2, "epic"}, {"Potion"}});
    CHECK(sword.name == "Sword" && sword.count == 2 && sword.rank == "epic");
    REFUSED(LFE_NOTHING, page.get<int>("nobody"));
    NAMED(page.get<std::string>("health"), "a text", "a whole number");
    CHECK(page.describe().is_null());

    // Functions of the program's: one that answers, that fails, that answers later, or never.
    page.define("price", [](std::string_view item) { return Item{std::string(item), static_cast<int>(item.size())}; });
    CHECK(page.call<int>("cost", "Sword") == 5);
    NAMED(page.call("cost"), "argument 1", "a text", "null");
    NAMED(page.call("cost", "Sword", 2), "price takes 1 arguments, not 2");
    page.define("price", [](const std::string &item) -> Item { throw std::runtime_error("no " + item + " here"); });
    NAMED(page.call("cost", "Sword"), "no Sword here");
    page.define("price", [](const std::string &) -> int { throw 1; });
    NAMED(page.call("cost", "Sword"), "the program failed");
    page.define_json("price", [](std::string_view arguments) { return arguments == R"(["Sword"])" ? "{\"count\":8}" : "{"; });
    CHECK(page.call<int>("cost", "Sword") == 8);
    REFUSED(LFE_CALL_FAILED, page.call("cost", "Bow"));
    std::vector<std::thread> threads;
    page.define("price", [&](std::string item, Answer<Item> answer) {
        if (item == "Bow") throw std::runtime_error("no bow");
        threads.emplace_back([item, answer] {
            std::this_thread::sleep_for(30ms);
            if (item == "Sword") answer(Item{item, 7});
            if (item == "Shield") answer.fail("sold out");
        });
    });
    CHECK(page.call<int>("cost", "Sword") == 7);
    NAMED(page.call("cost", "Shield"), "sold out");
    NAMED(page.call("cost", "Bow"), "no bow");
    NAMED(page.call("cost", "Axe"), "the program gave no answer");
    for (std::thread &thread : threads) thread.join();
    NAMED(page.call("fail"), "no luck");
    NAMED(page.call("nobody"), "nobody");

    // The page calls by an attribute. What a function holds lives until it is taken back, by itself too.
    std::vector<std::string> used;
    auto held = std::make_shared<int>(0);
    page.define("use", [&, held](std::string item) {
        used.push_back(item);
        page.define("use", nullptr);
        ++*held;
    });
    click(page, 10, 70);
    CHECK(until(page, threaded, [&] { return *held == 1; }) && used == std::vector<std::string>{"Sword"});
    CHECK(until(page, threaded, [&] { return held.use_count() == 1; }));
    click(page, 10, 70);
    Handlers on;
    std::string asked;
    on.call = [&](const Event &call) { asked = call.text; };
    for (int i = 0; i < 600 && asked.empty(); i++) {
        page.wait(60s);
        page.dispatch(on);
    }
    CHECK(asked == R"(use=["Sword"])");

    Picture picture;
    page.refresh(picture);
    CHECK(colour(picture, 200, 150) == 0xff0000);
    page.set_style("--accent", "#0000ff");
    page.wait(60s);
    page.refresh(picture);
    CHECK(colour(picture, 200, 150) == 0x0000ff);
    page.set_style("--accent", "");
    page.wait(60s);
    page.refresh(picture);
    CHECK(colour(picture, 200, 150) == 0xff0000);

    // The functions go with the page, and not before.
    page.define("use", [held](std::string) { ++*held; });
    CHECK(held.use_count() == 2);
    page.destroy();
    CHECK(held.use_count() == 1);
    REFUSED(LFE_INVALID_VIEW, page.set("health", 1));
    REFUSED(LFE_INVALID_VIEW, page.define("use", nullptr));
    REFUSED(LFE_INVALID_VIEW, page.dispatch());
}

/// Functions given, called and taken back while the page calls them from its own thread.
static void busy_page() {
    std::cout << "functions that come and go under a busy page\n";
    Options options{100, 100};
    options.threaded = true;
    const char *const busy = "<script>setInterval(() => { for (let i = 0; i < 50; i++) lilyframe.app.tick(i); }, 0)</script>";
    for (int round = 0; round < 5; round++) {
        std::atomic<int> ticks{0};
        Page page = Page::from_sources({{"busy.html", busy}}, options);
        // (On a busy machine 200 may pass before the page's thread has called one.)
        for (int i = 0; i < 200 || (ticks == 0 && i < 20000); i++) {
            auto here = std::make_unique<int>(i);
            page.define("tick", [&ticks, at = here.get()](int) { ticks += *at >= 0; });
            if (i % 8 == 0) std::this_thread::sleep_for(1ms);
            page.define("tick", nullptr);
        }
        CHECK(ticks > 0);
        page.define("tick", [&](int) { ticks++; });
    }
}

static std::string read_file(const std::filesystem::path &path) {
    std::ifstream file(path);
    return {std::istreambuf_iterator<char>(file), {}};
}

static void save_file(const std::filesystem::path &path, std::string_view text) { std::ofstream(path) << text; }

static std::string replaced(std::string text, std::string_view from, std::string_view to) {
    const std::size_t at = text.find(from);
    CHECK(at != text.npos);
    return at == text.npos ? text : text.replace(at, from.size(), to);
}

static void froglet_page(const std::filesystem::path &pages) {
    std::cout << "a page in Froglet\n";
    Page hud = Page::open(pages / "hud.fletx", {300, 260});
    CHECK(hud.get<int>("health") == 100 && hud.get<std::vector<Item>>("items").empty());
    const std::map<std::string, int> prices{{"Sword", 250}, {"Potion", 12}};
    std::vector<std::string> used;
    std::vector<std::int64_t> healths;
    hud.define("price", [&](std::string item) { return prices.at(item); });
    hud.define("use", [&](std::string item) { used.push_back(item); });
    hud.on_change("health", [&](std::int64_t now) { healths.push_back(now); });
    hud.set("health", 25);
    hud.set("items", std::vector<Item>{{"Sword", 1, "epic"}, {"Potion", 5}});
    hud.wait(60s);
    Picture picture;
    hud.refresh(picture);
    CHECK(colour(picture, 20, 49) == 0xf5a524);
    hud.set_style("color.low", "#00ff00");
    hud.wait(60s);
    hud.refresh(picture);
    CHECK(colour(picture, 20, 49) == 0x00ff00);
    CHECK(hud.call<std::int64_t>("heal", 50) == 75 && hud.get<std::int64_t>("health") == 75);
    hud.wait(60s);
    CHECK(healths == std::vector<std::int64_t>{75});
    hud.refresh(picture);
    CHECK(colour(picture, 20, 49) == 0xe5484d);
    click(hud, 40, 80);
    click(hud, 40, 118);
    hud.wait(60s);
    CHECK((used == std::vector<std::string>{"Sword", "Potion"}));
    CHECK(hud.describe()["values"].items().at(1)["type"].as_text() == "List<Item>");

    NAMED(hud.set("helth", 1), "helth", "health?");
    NAMED(hud.set("health", "x"), "health", "Int", "\"x\"");
    NAMED(hud.set("items", std::vector<Item>{{"Sword", 1, "gold"}}), "items[0].rank", "gold");
    NAMED(hud.call("heal"), "heal(amount: Int)");
    NAMED(hud.call("hel", 1), "hel", "heal?");
    NAMED(hud.set_style("color.lo", "red"), "color.lo", "color.low");
}

static void froglet_script(const std::filesystem::path &pages) {
    std::cout << "a script in Froglet\n";
    Script rules = Script::open(pages / "rules.flet");
    rules.define("random", [](int) { return 1; });
    Hit hit = rules.call<Hit>("strike", 10, 3);
    CHECK(hit.damage == 7 && !hit.critical && !hit.note);
    CHECK(rules.call<Hit>("strike", 10).damage == 10);
    rules.define("random", [](int) { return 0; });
    rules.set("level", 2);
    hit = rules.call<Hit>("strike", 10, 3);
    CHECK(hit.damage == 34 && hit.critical);
    CHECK(rules.call<int>("levelUp") == 3 && rules.get<int>("level") == 3);
    std::string said;
    Handlers on;
    on.console = [&](std::string_view line, int) { said = line; };
    rules.dispatch(on);
    CHECK(said == "level 3");
    // A script waits for the answer: it cannot come later.
    rules.define("random", [](int, Answer<int> answer) { answer(1); });
    NAMED(rules.call("strike", 10, 3), "before the function returns");

    const std::filesystem::path broken = pages / "broken.flet";
    save_file(broken, "export fun half(of: Int): Int {\n    return off / 2;\n}\n");
    NAMED(Script::open(broken), "broken.flet:2:12", "off");
    save_file(broken, R"(export fun half(of: Int): Int {
    if (of < 0) { throw Error("Half", "below zero"); }
    return of / 2;
}
)");
    Script half = Script::open(broken);
    NAMED(half.call("half", -1), "below zero");
    CHECK(half.call<int>("half", 4) == 2);
}

static void froglet_saved(const std::filesystem::path &pages) {
    std::cout << "a page in Froglet whose files are saved\n";
    const std::filesystem::path styles = pages / "hud.moss", source = pages / "hud.fletx", said = pages / "said.txt";
    Options options{300, 260};
    options.watch = true;
    Page hud = Page::open(source, options);
    int loaded = 0, mistakes = 0;
    Handlers on;
    on.loaded = [&](std::string_view) { loaded++; };
    on.diagnostic = [&](std::string_view, int) { mistakes++; };
    const auto come = [&](int &count) {
        const int before = count;
        return until(hud, false, [&] {
            hud.dispatch(on);
            return count > before;
        });
    };
    hud.dispatch(on);
    hud.set("health", 25);
    save_file(styles, replaced(read_file(styles), "#f5a524", "#0000ff"));
    CHECK(come(loaded));
    hud.wait(60s);
    Picture picture;
    hud.refresh(picture);
    CHECK(colour(picture, 20, 49) == 0x0000ff && hud.get<int>("health") == 25);

    std::fflush(stderr);
    const int screen = dup(2);
    CHECK(std::freopen(said.c_str(), "w", stderr) != nullptr);
    const std::string good = read_file(source);
    save_file(source, replaced(good, "{health()}", "{helth()}"));
    const bool told = come(mistakes);
    std::fflush(stderr);
    dup2(screen, 2);
    close(screen);
    const std::string mistakes_told = read_file(said);
    CHECK(told && mistakes_told.find("hud.fletx:49:60: error: ") != std::string::npos);
    CHECK(mistakes_told.find("helth") != std::string::npos);
    CHECK(hud.call<int>("heal", 1) == 26);
    save_file(source, good);
    CHECK(come(loaded));
}

static void errors(std::string_view site) {
    std::cout << "errors\n";
    REFUSED(LFE_INVALID_ARGUMENT, View({0, 10}));
    std::optional<View> view(std::in_place, Options{100, 100});
    REFUSED(LFE_INVALID_ARGUMENT, view->load_folder("relative"));
    REFUSED(LFE_INVALID_ARGUMENT, view->load_folder(site, std::string_view("index.html\0.txt", 15)));
    REFUSED(LFE_INVALID_ARGUMENT, view->post("{"));
    view->load_folder("/no/such/folder");
    REFUSED(LFE_LOAD_FAILED, view->wait(60s));
    Handlers on;
    std::string why;
    on.load_failed = [&](std::string_view text) { why = text; };
    view->dispatch(on);
    CHECK(!why.empty());

    // A handler that throws, and one that destroys the view: what was given is taken, and nothing else is touched.
    view->load_html("<script>for (const m of [1, 'x'.repeat(5000), 3]) lilyframe.postMessage(m)</script>");
    view->wait(60s);
    std::vector<std::size_t> lengths;
    on.message = [&](std::string_view json) {
        lengths.push_back(json.size());
        if (lengths.size() == 1) throw std::runtime_error("a handler that fails");
        view.reset();
    };
    try {
        view->dispatch(on);
        CHECK(!"the handler's exception is lost");
    } catch (const std::runtime_error &error) {
        CHECK(std::string_view(error.what()) == "a handler that fails");
    }
    view->dispatch(on);
    CHECK((lengths == std::vector<std::size_t>{1, 5002}) && !view);

    // One picture for two views; a view put in the place of another, which ends.
    Picture picture;
    View one({40, 30}), two({40, 30});
    one.load_html("<style>html{background:#102030}</style>");
    two.load_html("<style>html{background:#405060}</style>");
    one.wait(60s);
    two.wait(60s);
    CHECK(one.refresh(picture) && picture.pixels[0] == 0x30);
    CHECK(two.refresh(picture) && picture.pixels[0] == 0x60 && picture.changed[0].width == 40);
    const lfe_view replaced = one.id();
    one = std::move(two);
    CHECK(lfe_view_focus(replaced, 1) == LFE_INVALID_VIEW);
    CHECK(one.id() == picture.view);

    // A view that ends on another thread than its page's: refused, the page goes on, and so does what it wakes.
    std::atomic<int> wakes{0};
    Options options;
    options.wake = [&] { wakes++; };
    lfe_view left = 0;
    {
        auto lost = std::make_unique<View>(options);
        left = lost->id();
        lost->update();
        std::thread([&] {
            REFUSED(LFE_WRONG_THREAD, lost->destroy());
            lost.reset();
        }).join();
    }
    const int before = wakes;
    CHECK(lfe_view_focus(left, 1) == LFE_OK && wakes == before + 1);
    CHECK(lfe_view_destroy(left) == LFE_OK);
}

/// A page of the web, from this program's own server, then one of the program's in the same view.
static void web(const std::filesystem::path &site) {
    const std::string address = site_open(), shown = "http" + address.substr(4);
    lfe_machine machine{};
    machine.size = sizeof machine;
    CHECK(lfe_machine_info(&machine) == LFE_OK);
    Page page({480, 400});
    try {
        page.show(address);
    } catch (const Error &error) {
        CHECK(machine.web == 0 && *error.what() != 0);
        std::cout << "a page of the web: not checked, " << error.what() << "\n";
        return;
    }
    std::cout << "a page of the web\n";
    CHECK(machine.web == 1);
    std::string at, title, why, said;
    Handlers on;
    on.address = [&](std::string_view text) { at = text; };
    on.loaded = [&](std::string_view text) { title = text; };
    on.load_failed = [&](std::string_view text) { why = text; };
    on.console = [&](std::string_view line, int) { said += line; };
    page.wait(60s, LFE_WAIT_LOADED);
    page.dispatch(on);
    CHECK(at == shown && title == "Shop");
    Picture picture;
    page.refresh(picture);
    CHECK(colour(picture, 150, 100) == 0xc80000);
    click(page, 150, 100);
    CHECK(until(page, false, [&] { return page.refresh(picture) && colour(picture, 150, 100) == 0x00c800; }));

    // Nothing of the program's reaches it.
    CHECK(until(page, false, [] { return site_was_asked("/clicked"); }) && !site_was_asked("/given"));
    page.set("secret", 1);
    CHECK(until(page, false, [&] { page.dispatch(on); return said.find("nothing of the application's") != said.npos; }));
    NAMED(page.call("heal", 1), "a page of the web");

    page.show(site / "index.html");
    page.wait(60s);
    page.refresh(picture);
    CHECK(shows_button(picture));

    page.show("http://127.0.0.1:1/");
    NAMED(page.wait(60s, LFE_WAIT_LOADED), "127.0.0.1:1");
    page.dispatch(on);
    CHECK(why.find("127.0.0.1:1") != why.npos);
}

/// A site that is given something, and another: two servers of this program's own.
static void bound_site(bool threaded) {
    const std::string first = "http" + std::string(site_open()).substr(4), second = "http" + std::string(site_open()).substr(4);
    const std::string site = first.substr(0, first.find("/shop")), other = second.substr(0, second.find("/shop"));
    Options options{300, 200};
    options.threaded = threaded;
    Page page(options);
    try {
        page.allow(site, {"buy", "absent"}, {"gold"});
    } catch (const Error &error) {
        std::cout << "a site bound to the program: not checked, " << error.what() << "\n";
        return;
    }
    std::cout << "a site bound to the program" << (threaded ? ", on a thread of the library's\n" : "\n");
    REFUSED(LFE_INVALID_ARGUMENT, page.allow("docs.example.com"));
    NAMED(page.allow(site, {"buy sell"}), "\"buy sell\" is not a name");
    REFUSED(LFE_INVALID_ARGUMENT, page.allow(site, {}, {""}));

    int bought = 0, gold = 0;
    std::string at = "nothing", said, console;
    Handlers on;
    on.address = [&](std::string_view address) { at = address; };
    on.message = [&](std::string_view json) { said += json; };
    on.console = [&](std::string_view line, int level) { if (level == 2) console += line; };
    on.call = [&](const Event &call) { lfe_view_answer(page.id(), static_cast<std::uint32_t>(call.value), "3", 1, nullptr); };
    page.on_change("gold", [&](int now) { gold = now; });
    page.define("buy", [&](std::string item) {
        if (item != "Potion") throw std::runtime_error("no " + item + " in /secret/stock");
        bought++;
        return "Sold: " + item;
    });
    page.define("sell", [&] { bought--; });
    page.show(first);
    page.set("gold", 100);
    page.wait(60s, LFE_WAIT_LOADED);
    page.dispatch(on);
    CHECK(at == first && !page.can_go_back() && !page.can_go_forward() && !page.go(Go::back));
    // Turns, a minute at most, that give what the page says to `on`.
    const auto comes = [&](auto right) {
        for (int i = 0; i < 6000; i++) {
            if (!threaded) page.update();
            page.dispatch(on);
            if (right()) return true;
            std::this_thread::sleep_for(10ms);
        }
        return false;
    };
    CHECK(comes([] { return site_was_asked("/given"); }));
    const auto now = [&](std::string_view script) { return page.run_json(script, site, 60s); };

    // Functions both ways, a value, a message.
    CHECK(page.run<std::string>("lilyframe.app.buy('Potion')", site) == "Sold: Potion" && bought == 1);
    CHECK(now("lilyframe.app.buy('Sword').catch((e) => e.message)") == "\"buy failed\"");
    CHECK(comes([&] { return console.find("buy: no Sword in /secret/stock") != console.npos; }));
    CHECK(now("lilyframe.app.sell().catch(() => 'refused')") == "\"refused\"" && bought == 1);
    now("lilyframe.app.absent().then(lilyframe.postMessage); 0");
    CHECK(comes([&] { return said == "3"; }));
    CHECK(now("lilyframe.values.gold") == "100");
    now("lilyframe.values.gold = 88");
    CHECK(comes([&] { return gold == 88; }) && page.get<int>("gold") == 88);
    now("lilyframe.onmessage = (m) => lilyframe.postMessage({heard: m}); lilyframe.provide({discount: (n) => n + 1}); 0");
    page.post("[1]");
    CHECK(comes([&] { return said == "3{\"heard\":[1]}"; }));
    CHECK(page.call<int>("discount", 25) == 26);
    page.run("document.title");
    REFUSED(LFE_NOTHING, page.run("1", other));
    REFUSED(LFE_CALL_FAILED, page.run("nothing.there"));

    // It asks for something, and is left before the answer is there.
    std::optional<Answer<int>> late;
    std::atomic<bool> asked{false};
    page.define("ask", [&](Answer<int> answer) { late = answer; asked = true; });
    page.allow(site, {"buy", "absent", "ask"}, {"gold"});
    now("lilyframe.app.ask(); 0");
    CHECK(comes([&] { return asked.load(); }));

    // The user goes to the other site, which has functions too. Until the program takes its address, nothing it says goes there.
    page.allow(other, {"buy"});
    now("document.body.innerHTML = `<a href='" + second + "' style='position:absolute;inset:0'>there</a>`; 0");
    click(page, 50, 50);
    const auto turn = [](Page &page) {
        // (LFE_LOAD_FAILED for as long as the page asked for last is one that did not come.)
        try { page.wait(50ms); } catch (const Error &error) { if (error.status() != LFE_TIMEOUT && error.status() != LFE_LOAD_FAILED) throw; }
    };
    const auto is_there = [&] {
        try { return page.run<int>("1", other) == 1; } catch (const Error &) { return false; }
    };
    for (int i = 0; i < 1200 && !is_there(); i++) turn(page);
    page.wait(60s, LFE_WAIT_LOADED);  // (It takes what the page said, but not the address.)
    NAMED(page.call("discount", 1), "has not taken the event that says by which one");
    CHECK(at == first && !page.can_go_back());
    CHECK(comes([&] { return at == second; }) && page.can_go_back() && !page.can_go_forward());
    CHECK(page.run<std::string>("typeof lilyframe.app.buy", other) == "function");
    (*late)(1);  // To nobody: no error.
    page.disallow(other);
    CHECK(page.go(Go::reload) && comes([&] { return page.run<std::string>("typeof lilyframe") == "undefined"; }));
    NAMED(page.call("discount", 1), "a page of the web");

    // Back.
    CHECK(page.go(Go::back) && comes([&] { return at == first; }) && page.can_go_forward() && !page.can_go_back());
    CHECK(now("lilyframe.app.buy('Potion')") == "\"Sold: Potion\"" && bought == 2);
    // Another address does not come, and this page stays. Until the program is told so, nothing it says goes here.
    now("lilyframe.provide({discount: (n) => n + 1}); 0");
    page.show("http://127.0.0.1:1/");
    REFUSED(LFE_LOAD_FAILED, page.wait(60s, LFE_WAIT_LOADED));
    if (!threaded) page.update();
    REFUSED(LFE_CALL_FAILED, page.call("discount", 1));
    bool failed = false;
    on.load_failed = [&](std::string_view) { failed = true; };
    CHECK(comes([&] { return failed; }) && page.call<int>("discount", 1) == 2);

    // All is taken back, and an own page comes.
    now("lilyframe.postMessage('late'); 0");
    page.disallow(site);
    CHECK(now("lilyframe.app.buy('Potion').catch(() => 'refused')") == "\"refused\"" && bought == 2);
    page.show_sources({{"own.html", "<title>Own</title>"}});
    page.set("gold", 5);
    std::string own;
    on.loaded = [&](std::string_view title) { own = at + std::string(title); };
    CHECK(comes([&] { return !own.empty(); }) && own == "Own" && !page.can_go_forward() && said.find("late") == said.npos);
    REFUSED(LFE_NOTHING, page.run("1"));

    // A program that does not ask for the events speaks to the page that stays at once; when it does, it is told that the other
    // did not come, whenever that one was asked for.
    for (const milliseconds after : {60000ms, 50ms, 200ms, 400ms, 800ms}) {
        Page quiet(options);
        quiet.allow(site);
        quiet.show(first);
        const auto end = std::chrono::steady_clock::now() + after;
        if (after > 1s) quiet.wait(60s, LFE_WAIT_LOADED);
        while (after < 1s && std::chrono::steady_clock::now() < end) turn(quiet);
        if (after > 1s) quiet.run("lilyframe.provide({discount: (n) => n + 1}); 0");
        quiet.show("http://127.0.0.1:1/");
        REFUSED(LFE_LOAD_FAILED, quiet.wait(60s, LFE_WAIT_LOADED));
        if (after > 1s) CHECK(quiet.call<int>("discount", 1) == 2);
        for (int i = 0; i < 4; i++) turn(quiet);
        int failures = 0;
        on = {};
        on.load_failed = [&](std::string_view) { failures++; };
        quiet.dispatch(on);
        CHECK(failures == 1);
    }

    // A program that does not ask for the events yet is told of the values all the same.
    const std::string call = "absent=[1]", message = "\"hello\"";
    const std::map<std::string, std::string> tells{
        {"the user leaves", second}, {"all is taken back", first}, {"one is taken back", first + message},
        {"another's is", first + message + call}, {"an own page", first}, {"no page", first}};
    for (const auto &[then, all] : tells) {
        const bool leaves = then == "the user leaves";
        Page quiet(options);
        quiet.allow(site, {"absent"}, {"gold"});
        gold = 0;
        quiet.on_change("gold", [&](int now) { gold = now; });
        quiet.show(first);
        quiet.wait(60s, LFE_WAIT_LOADED);
        quiet.run("lilyframe.postMessage('hello'); lilyframe.app.absent(1).catch(() => { document.title = 'refused' }); "
                  "lilyframe.values.gold = 7");
        for (int i = 0; i < 1200 && gold != 7; i++) turn(quiet);
        CHECK(gold == 7);
        // Then it does. What it hears is not of a page that is gone, nor of a site that has nothing any more.
        if (leaves) {
            quiet.run("setTimeout(() => { location.href = '" + second + "' }, 0); 0");
            const auto is_gone = [&] {
                try { return quiet.run<std::string>("location.href") == second; } catch (const Error &) { return false; }
            };
            for (int i = 0; i < 1200 && !is_gone(); i++) turn(quiet);
        } else if (then == "an own page") {
            quiet.show_sources({{"own.html", ""}});
        } else if (then == "no page") {
            quiet.show("http://127.0.0.1:1/");
        } else if (then == "one is taken back") {
            quiet.allow(site, {}, {"gold"});
        } else {
            quiet.disallow(then == "another's is" ? other : site);
        }
        std::string heard;
        on = {};
        on.address = [&](std::string_view address) { heard += address; };
        on.message = [&](std::string_view json) { heard += json; };
        on.call = [&](const Event &event) { heard += event.text; };
        quiet.dispatch(on);
        CHECK(heard == all);
        if (then != "all is taken back" && then != "one is taken back") continue;
        const auto title = [&] { return quiet.run<std::string>("document.title"); };
        for (int i = 0; i < 1200 && title() != "refused"; i++) turn(quiet);
        CHECK(title() == "refused");
    }
}

static std::string page_of_file;

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    if (argc >= 4 && std::string_view(argv[1]) == "--site") {
        if (argc > 4) site_page = (page_of_file = read_file(argv[4])).c_str();
        const std::string command = "'" + std::string(argv[2]) + "' '" + site_open() + "' '" + argv[3] + "'";
        return std::system(command.c_str()) != 0;
    }
    Setup setup;
    if (const char *folder = std::getenv("PAGE_HOST")) setup.page_host = folder;
    init(setup);
    page_used(argv[1], false);
    page_used(argv[1], true);
    errors(argv[1]);
    values();
    bound_page(false);
    bound_page(true);
    busy_page();
    web(argv[1]);
    bound_site(false);
    bound_site(true);
    if (argc > 2) {
        froglet_page(argv[2]);
        froglet_script(argv[2]);
        froglet_saved(argv[2]);
    } else {
        std::cout << "the pages and scripts in Froglet: not checked, no frog here ($LILYFRAME_FROG, or on the PATH)\n";
    }
    REFUSED(LFE_ALREADY_SET, init({}));
    std::cout << checks << " checks, " << failures << " failed\n";
    return failures != 0;
}
