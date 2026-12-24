// lilyframe.hpp: a LilyFrame page in a C++17 program. A thin layer over lilyframe_embed.h, which says what each call
// promises, who may call it from which thread, and in what units: pages that end by themselves, C++ values and functions,
// failures as exceptions.
//
//     auto hud = lilyframe::Page::open("ui/hud.fletx", {300, 260, 2});       a Froglet page with its styles, or an .html one
//     hud.define("price", [](std::string item) { return 250; });             a function the page calls
//     hud.on_change("health", [](int now) { ... });                          told when the page changes it
//     hud.set("health", 73);                                                 a value of the page's
//     int now = hud.call<int>("heal", 10);                                   a function of the page's
//     lilyframe::Picture picture;
//     at each frame:
//         hud.update();                                                      the page's turn, on this thread
//         if (hud.refresh(picture)) ... picture.changed                      what changed in picture.pixels
//
// lilyframe_json.hpp says which values cross, and how a struct does. A Page is a View bound to the program; a View alone shows
// any page, and speaks with it by messages.
#ifndef LILYFRAME_HPP
#define LILYFRAME_HPP

#include "lilyframe_embed.h"
#include "lilyframe_json.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <deque>
#include <filesystem>
#include <functional>
#include <initializer_list>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

namespace lilyframe {

using std::chrono::milliseconds;

namespace detail {

[[noreturn]] inline void fail(std::uint32_t status) {
    char sentence[1024] = "";
    lfe_last_error(sentence, sizeof sentence, nullptr);
    throw Error(status, sentence);
}

/// Throws what failed. False for LFE_NOTHING, which is no failure.
inline bool check(std::uint32_t status) {
    if (status != LFE_OK && status != LFE_NOTHING) fail(status);
    return status == LFE_OK;
}

inline std::uint32_t length(std::string_view text) {
    if (text.size() > UINT32_MAX) throw Error(LFE_INVALID_ARGUMENT, "a text of 4 GiB or more");
    return static_cast<std::uint32_t>(text.size());
}

inline std::uint32_t count(milliseconds time) {
    return static_cast<std::uint32_t>(std::clamp<milliseconds::rep>(time.count(), 0, UINT32_MAX));
}

/// A text for a call that reads up to its NUL.
inline std::string terminated(std::string_view text) {
    if (text.find('\0') != text.npos) throw Error(LFE_INVALID_ARGUMENT, "a NUL character inside a text");
    return std::string(text);
}

/// What a page is opened by, in UTF-8: an address of the web as it is, a path made absolute.
inline std::string place(const std::filesystem::path &path) {
    const auto utf8 = [](const std::filesystem::path &given) {
        const auto text = given.u8string();  // (Of another type since C++20.)
        return terminated({reinterpret_cast<const char *>(text.data()), text.size()});
    };
    std::string given = utf8(path), start = given.substr(0, 8);
    for (char &letter : start) {
        if (letter >= 'A' && letter <= 'Z') letter = static_cast<char>(letter - 'A' + 'a');
    }
    return start.rfind("http://", 0) == 0 || start == "https://" ? given : utf8(std::filesystem::absolute(path));
}

/// Puts in `text` what the library writes by call(buffer, capacity, &length); its status, never LFE_BUFFER_TOO_SMALL.
template <class Call> std::uint32_t receive(std::string &text, Call call) {
    text.resize(256);
    std::uint32_t status, length = 0;
    while ((status = call(text.data(), static_cast<std::uint32_t>(text.size()), &length)) == LFE_BUFFER_TOO_SMALL &&
           length >= text.size()) {
        text.resize(std::size_t{length} + 1);
    }
    text.resize(status == LFE_OK ? std::min<std::size_t>(length, text.size() - 1) : 0);
    return status;
}

/// What the library may call. It stays at its place until the view has ended.
struct Callbacks {
    using Function = std::function<void(std::string_view arguments, lfe_reply *reply)>;

    std::function<void()> wake;
    std::mutex mutex;  // of `functions`: a page that is LFE_VIEW_THREADED calls them from its own thread
    std::map<std::string, std::shared_ptr<const Function>, std::less<>> functions;

    // (What calls these two is not C++: an exception may not go there.)

    static void woken(void *context, lfe_view) {
        try { static_cast<Callbacks *>(context)->wake(); } catch (...) {}
    }

    static void called(void *context, const char *name, const char *arguments, std::uint32_t length, lfe_reply *reply) {
        try {
            auto &callbacks = *static_cast<Callbacks *>(context);
            std::shared_ptr<const Function> function;  // held here: it may take itself back while it runs
            {
                const std::lock_guard lock(callbacks.mutex);
                const auto found = callbacks.functions.find(std::string_view(name ? name : ""));
                if (found != callbacks.functions.end()) function = found->second;
            }
            if (!function) throw std::runtime_error("the program took this function back");
            (*function)(arguments ? std::string_view(arguments, length) : "[]", reply);
        } catch (const std::exception &error) {
            // (Refused when it is not UTF-8.)
            if (lfe_reply_error(reply, error.what()) != LFE_OK) lfe_reply_error(reply, "the program failed");
        } catch (...) {
            lfe_reply_error(reply, "the program failed");
        }
    }
};

/// A question of the page's that is answered later, once.
class Ask {
public:
    Ask(lfe_view view, lfe_reply *reply) : view_(view) { check(lfe_reply_later(reply, &number_)); }
    Ask(const Ask &) = delete;
    Ask &operator=(const Ask &) = delete;
    ~Ask() {
        if (!answered_) lfe_view_answer(view_, number_, nullptr, 0, "the program gave no answer");
    }
    void answer(std::string_view json, const char *error = nullptr) {
        const std::uint32_t status = lfe_view_answer(view_, number_, json.data(), length(json), error);
        if (status == LFE_INVALID_ARGUMENT && !answered_.exchange(true)) {
            try {
                fail(status);
            } catch (const Error &wrong) {
                // (The answer is wrong when the page takes this one. Else it has left, and nobody waits any more.)
                if (lfe_view_answer(view_, number_, nullptr, 0, wrong.what()) == LFE_OK) throw;
                return;
            }
        }
        // (The view may have ended meanwhile.)
        if (status != LFE_INVALID_VIEW) check(status);
        answered_ = true;
    }

private:
    lfe_view view_;
    std::uint32_t number_ = 0;
    std::atomic<bool> answered_{false};
};

}  // namespace detail

/// The answer of a function of the program's that takes its time: its last parameter. It is given from any thread, once:
/// answer(value), or answer.fail("why"). The page is told when the last copy goes without an answer.
///
///     page.define("search", [&](std::string text, lilyframe::Answer<std::vector<Item>> answer) {
///         shop.search(text, [answer](const std::vector<Item> &found) { answer(found); });
///     });
template <class T> class Answer {
public:
    Answer() = default;
    explicit Answer(std::shared_ptr<detail::Ask> ask) : ask_(std::move(ask)) {}
    void operator()(const T &value) const { ask_->answer(json::stringify(value)); }
    void fail(std::string_view why) const { ask_->answer({}, detail::terminated(why).c_str()); }

private:
    std::shared_ptr<detail::Ask> ask_;
};

namespace detail {

template <class T> struct is_answer : std::false_type {};
template <class T> struct is_answer<Answer<T>> : std::true_type {};

}  // namespace detail

/// What the library is given once, before the first view; what is left out is found as lilyframe_embed.h says.
struct Setup {
    std::optional<std::string> frog;             // Froglet's compiler; "": none, which is right for a program that is shipped
    std::optional<std::string> scripts_library;  // liblilyframe_jsbridge
    std::optional<std::string> data_folder;      // of the pages granted LFE_GRANT_STORAGE
    std::optional<std::string> page_host;        // the folder of the program that shows pages of the web; else `web`, beside the library
};

inline void init(const Setup &setup) {
    const auto given = [](const std::optional<std::string> &path) { return path ? path->c_str() : nullptr; };
    lfe_library_options options{};
    options.size = sizeof options;
    options.frog = given(setup.frog);
    options.scripts_library = given(setup.scripts_library);
    options.data_folder = given(setup.data_folder);
    options.page_host = given(setup.page_host);
    detail::check(lfe_init(LFE_ABI_VERSION, &options));
}

struct Options {
    std::uint32_t width = 800, height = 600;
    float scale = 1;
    bool transparent = false, scripts = true, dark = false;
    bool threaded = false;                       // a thread of the library's runs the page: no update()
    std::uint32_t format = LFE_FORMAT_BGRA;
    std::uint32_t grants = 0;                    // LFE_GRANT_*
    std::uint32_t max_fps = 0, draw_threads = 0;
    std::function<void()> wake = nullptr;        // from any thread: only tells the program's own loop. What it throws is lost
    bool watch = false;                          // development: a page loads again when its files are saved, mistakes on stderr
};

struct Event {
    std::uint32_t kind = 0;  // LFE_EVENT_*
    std::int32_t value = 0;
    float x = 0, y = 0, width = 0, height = 0;
    std::string text;
};

/// What to call for what the page says. An empty one is passed over.
struct Handlers {
    std::function<void(std::string_view json)> message;
    std::function<void(std::string_view title)> loaded, title;
    std::function<void(std::string_view why)> load_failed, dead;
    std::function<void(std::string_view name)> cursor;
    std::function<void(std::string_view address)> navigate, open;
    std::function<void(std::string_view address)> address;  // of the page of the web in the picture, for the user to see; "": one of
                                                            // the program's own. What the program says now goes to that page
    std::function<void(std::string_view text)> clipboard;
    std::function<void(const Event &place)> caret;
    std::function<void(std::string_view line, int level)> console;
    std::function<void(bool moving)> frame;
    std::function<void(std::string_view name, std::string_view json)> value;
    std::function<void(const Event &call)> call;  // of a function that is not defined: `lfe_view_answer(id(), call.value, ...)`
    std::function<void(std::string_view json, int level)> diagnostic;

    void operator()(const Event &event) const {
        const auto tell = [](const auto &handler, auto &&...what) { if (handler) handler(what...); };
        switch (event.kind) {
            case LFE_EVENT_MESSAGE: return tell(message, event.text);
            case LFE_EVENT_LOADED: return tell(loaded, event.text);
            case LFE_EVENT_TITLE: return tell(title, event.text);
            case LFE_EVENT_LOAD_FAILED: return tell(load_failed, event.text);
            case LFE_EVENT_DEAD: return tell(dead, event.text);
            case LFE_EVENT_CURSOR: return tell(cursor, event.text);
            case LFE_EVENT_NAVIGATE: return tell(navigate, event.text);
            case LFE_EVENT_OPEN: return tell(open, event.text);
            case LFE_EVENT_ADDRESS: return tell(address, event.text);
            case LFE_EVENT_CLIPBOARD: return tell(clipboard, event.text);
            case LFE_EVENT_CARET: return tell(caret, event);
            case LFE_EVENT_CONSOLE: return tell(console, event.text, event.value);
            case LFE_EVENT_FRAME: return tell(frame, event.value != 0);
            case LFE_EVENT_VALUE: {
                const std::string_view text = event.text;
                const std::size_t name = std::min(text.find('='), text.size());
                return tell(value, text.substr(0, name), text.substr(std::min(name + 1, text.size())));
            }
            case LFE_EVENT_CALL: return tell(call, event);
            case LFE_EVENT_DIAGNOSTIC: return tell(diagnostic, event.text, event.value);
            default: return;  // (A later library may say more.)
        }
    }
};

/// A page's picture in the program's memory, which View::refresh keeps up to date.
struct Picture {
    std::vector<std::uint8_t> pixels;  // height rows of stride bytes, four a pixel, in the order of Options::format
    std::uint32_t width = 0, height = 0, stride = 0;
    float scale = 1;
    std::vector<lfe_rect> changed;     // by the last refresh
    lfe_view view = 0;                 // whose picture it is,
    std::uint64_t number = 0;          // and which one
};

/// A picture that is held, not copied: `frame` has its pixels or its surface, and what changed. Given back at its end.
class Held {
public:
    explicit Held(const lfe_frame &frame) noexcept : frame_(frame) {}
    Held(Held &&other) noexcept : frame_(std::exchange(other.frame_, lfe_frame{})) {}
    Held &operator=(Held &&other) noexcept {
        Held taken(std::move(other));
        std::swap(frame_, taken.frame_);
        return *this;
    }
    ~Held() {
        if (frame_.token != 0) lfe_view_release(frame_.token);
    }
    const lfe_frame &frame() const noexcept { return frame_; }

private:
    lfe_frame frame_;
};

/// Where Page::go goes.
enum class Go : std::uint32_t { back = LFE_GO_BACK, forward = LFE_GO_FORWARD, reload = LFE_GO_RELOAD, stop = LFE_GO_STOP };

/// A key's number by its name on the web ("KeyA", "Enter") or by the character on it; 0 for none.
inline std::uint32_t key_from_name(std::string_view name) { return lfe_key_from_name(detail::terminated(name).c_str()); }

/// A page. It ends with its view, on the thread that runs it: that of its first update() or wait(), or any if it is threaded.
class View {
public:
    explicit View(const Options &options = {}) : callbacks_(std::make_unique<detail::Callbacks>()) {
        if (lfe_abi_version() != LFE_ABI_VERSION) {
            throw Error(LFE_ABI_MISMATCH, "the library is of ABI " + std::to_string(lfe_abi_version()) +
                                              ", this program was made for ABI " + std::to_string(LFE_ABI_VERSION));
        }
        lfe_view_options o{};
        o.size = sizeof o;
        o.flags = (options.transparent ? LFE_VIEW_TRANSPARENT : 0) | (options.scripts ? 0 : LFE_VIEW_NO_SCRIPTS) |
                  (options.threaded ? LFE_VIEW_THREADED : 0) | (options.watch ? LFE_VIEW_WATCH : 0);
        o.width = options.width;
        o.height = options.height;
        o.scale = options.scale;
        o.format = options.format;
        o.grants = options.grants;
        o.color_scheme = options.dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT;
        o.max_fps = options.max_fps;
        o.draw_threads = options.draw_threads;
        if (options.wake) {
            callbacks_->wake = options.wake;
            o.context = callbacks_.get();
            o.wake = detail::Callbacks::woken;
        }
        detail::check(lfe_view_create(LFE_ABI_VERSION, &o, &view_));
    }

    View(View &&other) noexcept : view_(std::exchange(other.view_, 0)), callbacks_(std::move(other.callbacks_)) {}
    View &operator=(View &&other) noexcept {
        View taken(std::move(other));
        std::swap(view_, taken.view_);
        std::swap(callbacks_, taken.callbacks_);
        return *this;
    }

    ~View() {
        // Refused from another thread than the page's: it goes on, and so must the functions it calls.
        const std::uint32_t status = view_ == 0 ? LFE_OK : lfe_view_destroy(view_);
        if (status != LFE_OK && status != LFE_INVALID_VIEW) static_cast<void>(callbacks_.release());
    }

    /// Ends the page now, and tells when it cannot (LFE_WRONG_THREAD, LFE_BUSY). Any other call is then LFE_INVALID_VIEW.
    void destroy() {
        if (view_ == 0) return;
        detail::check(lfe_view_destroy(view_));
        view_ = 0;
        callbacks_.reset();
    }

    /// The view for the C interface itself (lfe_view_fill); still this one's.
    lfe_view id() const noexcept { return view_; }

    // The page.

    void load_folder(std::string_view folder, std::string_view page = "index.html") {
        detail::check(lfe_view_load_folder(view_, detail::terminated(folder).c_str(), detail::terminated(page).c_str()));
    }
    void load_file(std::string_view path) { detail::check(lfe_view_load_file(view_, detail::terminated(path).c_str())); }
    void load_html(std::string_view html) { detail::check(lfe_view_load_html(view_, html.data(), detail::length(html))); }

    /// The page's turn. In how many seconds it wants the next one; none when only input or the wake calls for it.
    std::optional<double> update() {
        double seconds = -1;
        detail::check(lfe_view_update(view_, &seconds));
        return seconds < 0 ? std::nullopt : std::optional(seconds);
    }
    /// For scripts and tests. LFE_TIMEOUT is thrown as well.
    void wait(milliseconds time = std::chrono::seconds(10), std::uint32_t what = LFE_WAIT_IDLE) {
        detail::check(lfe_view_wait(view_, what, detail::count(time)));
    }

    void resize(std::uint32_t width, std::uint32_t height, float scale = 1) {
        detail::check(lfe_view_resize(view_, width, height, scale));
    }
    void focus(bool focused) { detail::check(lfe_view_focus(view_, focused)); }
    void visible(bool visible) { detail::check(lfe_view_visible(view_, visible)); }
    void color_scheme(bool dark) { detail::check(lfe_view_color_scheme(view_, dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT)); }
    void post(std::string_view json) { detail::check(lfe_view_post(view_, json.data(), detail::length(json))); }

    /// The oldest event that waits.
    std::optional<Event> poll() {
        Event event;
        return detail::check(take(view_, event)) ? std::optional(std::move(event)) : std::nullopt;
    }
    /// Gives the events that wait to `on`, at most 4096 of them: no page keeps the program here. A handler may throw (the events
    /// after its own wait for the next call), and may destroy the view.
    void dispatch(const Handlers &on) {
        const lfe_view view = view_;
        Event event;
        std::uint32_t status = take(view, event);
        detail::check(status);
        for (int left = 4096; status == LFE_OK; status = take(view, event)) {
            on(event);
            if (--left == 0) return;
        }
    }

    // The picture.

    /// Brings `picture` up to date, writing only what changed. False when nothing did.
    bool refresh(Picture &picture) {
        picture.changed.clear();
        if (picture.view != view_) picture.number = 0;
        lfe_frame frame{};
        frame.size = sizeof frame;
        std::uint32_t status;
        std::size_t size;
        for (;;) {
            frame.since = picture.number;
            frame.stride = 0;
            status = lfe_view_copy_pixels(view_, &frame, picture.pixels.data(), picture.pixels.size());
            size = std::size_t{frame.stride} * frame.height;
            if (status != LFE_BUFFER_TOO_SMALL || size <= picture.pixels.size()) break;
            picture.number = 0;
            picture.pixels.resize(size);
        }
        if (!detail::check(status)) return false;
        picture.pixels.resize(size);
        picture.width = frame.width;
        picture.height = frame.height;
        picture.stride = frame.stride;
        picture.scale = frame.scale;
        picture.view = view_;
        picture.number = frame.number;
        picture.changed.assign(frame.dirty, frame.dirty + std::min<std::uint32_t>(frame.dirty_count, LFE_MAX_DIRTY));
        return true;
    }
    /// The newest picture without a copy (LFE_SURFACE_*); none when it is `since`. `device`: for LFE_SURFACE_METAL_TEXTURE.
    std::optional<Held> acquire(std::uint32_t kind = LFE_SURFACE_PIXELS, std::uint64_t since = 0, void *device = nullptr) {
        lfe_frame frame{};
        frame.size = sizeof frame;
        frame.kind = kind;
        frame.since = since;
        frame.device = device;
        return detail::check(lfe_view_acquire(view_, &frame)) ? std::optional<Held>(frame) : std::nullopt;
    }
    std::uint32_t alpha_at(float x, float y) {
        std::uint32_t alpha = 0;
        detail::check(lfe_view_alpha_at(view_, x, y, &alpha));
        return alpha;
    }

    // Input: LFE_POINTER_*, LFE_BUTTON_*, LFE_WHEEL_*, LFE_KEY_* and LFE_MOD_*.

    void pointer(std::uint32_t kind, float x, float y, std::uint32_t button = LFE_BUTTON_LEFT, std::uint32_t mods = 0) {
        detail::check(lfe_view_pointer(view_, kind, x, y, button, mods));
    }
    void wheel(float x, float y, float dx, float dy, std::uint32_t unit = LFE_WHEEL_NOTCHES, std::uint32_t mods = 0) {
        detail::check(lfe_view_wheel(view_, x, y, dx, dy, unit, mods));
    }
    void key(std::uint32_t action, std::uint32_t key, std::uint32_t mods = 0, std::string_view text = {}) {
        detail::check(lfe_view_key(view_, action, key, mods, detail::terminated(text).c_str()));
    }
    void text(std::string_view text) { detail::check(lfe_view_text(view_, text.data(), detail::length(text))); }
    /// start and end: the selection, in bytes of the text.
    void compose(std::string_view text, std::uint32_t start, std::uint32_t end) {
        detail::check(lfe_view_compose(view_, text.data(), detail::length(text), start, end));
    }
    void clipboard(std::string_view text) { detail::check(lfe_view_clipboard(view_, text.data(), detail::length(text))); }

protected:
    /// stays: the kind of event that is not to be taken; 0: none.
    static std::uint32_t take(lfe_view view, Event &event, std::uint32_t stays = 0) {
        lfe_event e{};
        e.size = sizeof e;
        if (stays != 0) {
            // (Without room for its text an event is seen, and stays. One that has no text is taken.)
            const std::uint32_t seen = lfe_view_poll(view, &e, nullptr, 0);
            if (seen == LFE_OK) event = {e.kind, e.value, e.x, e.y, e.width, e.height, {}};
            if (seen != LFE_BUFFER_TOO_SMALL) return seen;
            if (e.kind == stays) return LFE_NOTHING;
        }
        const std::uint32_t status = detail::receive(event.text, [&](char *text, std::uint32_t capacity, std::uint32_t *length) {
            const std::uint32_t taken = lfe_view_poll(view, &e, text, capacity);
            *length = e.text_length;
            return taken;
        });
        event = {e.kind, e.value, e.x, e.y, e.width, e.height, std::move(event.text)};
        return status;
    }

private:
    friend class Page;

    lfe_view view_ = 0;
    std::unique_ptr<detail::Callbacks> callbacks_;
};

/// A page of the program's own, bound to it by the names of its values, functions and styles, or a page of the web, which has
/// what allow() gives its site. A wrong name or type throws an Error at the call. set, get, send and define may be called from
/// any thread; the others from the one that runs the page (or, when it is threaded, from one).
class Page : public View {
public:
    /// Files given as texts, the page first: {{"hud.fletx", "..."}, {"hud.moss", "..."}}.
    using Sources = std::vector<std::pair<std::string, std::string>>;

    /// A page without anything to show yet.
    explicit Page(const Options &options = {}) : View(options), heard_(std::make_shared<Heard>()) {
        heard_->watch = options.watch;
    }

    /// The page of a file (.fletx, .html) or of a folder, loaded: built first when it is Froglet's and it changed. The Error
    /// of one that has a mistake says its file, its line and its column. Or a page of the web, "https://example.com", which has
    /// nothing of the program's but by allow(): Handlers::address says whose it is, and the Error why it cannot be shown.
    static Page open(const std::filesystem::path &path, const Options &options = {}, milliseconds time = std::chrono::minutes(1)) {
        Page page(options);
        page.show(path);
        page.wait(time, LFE_WAIT_LOADED);
        return page;
    }
    static Page from_sources(const Sources &sources, const Options &options = {}, milliseconds time = std::chrono::minutes(1)) {
        Page page(options);
        page.show_sources(sources);
        page.wait(time, LFE_WAIT_LOADED);
        return page;
    }

    /// Another page in this one's place, at its next turns. Functions and listeners stay.
    void show(const std::filesystem::path &path) {
        detail::check(lfe_view_open(id(), detail::place(path).c_str()));
        forget_site();
    }
    void show_sources(const Sources &sources) {
        std::vector<lfe_source> given;
        for (const auto &[name, text] : sources) given.push_back({name.c_str(), text.data(), detail::length(text), 0});
        detail::check(lfe_view_open_sources(id(), given.data(), static_cast<std::uint32_t>(given.size())));
        forget_site();
    }

    // Values.

    template <class T> void set(std::string_view name, const T &value) { set_json(name, json::stringify(value)); }
    /// The last one, the program's or the page's.
    template <class T> T get(std::string_view name) const { return json::Value::parse(get_json(name)).as<T>(); }
    /// Calls listener(value) when the page changes the value: from update, wait, poll or dispatch. (For a page of the web, a
    /// program that uses poll or dispatch is told from there alone: it calls one of them at each turn.)
    template <class F> void on_change(std::string_view name, F listener) { listen(name, std::function(std::move(listener))); }

    // Functions.

    /// Calls a function of the page's, and waits for its answer. (Not from a function the page is calling: `send`.)
    template <class R = void, class... A> R call(std::string_view function, const A &...arguments) {
        const std::string answer = call_json(function, json::list(arguments...));
        if constexpr (!std::is_void_v<R>) return json::Value::parse(answer).as<R>();
    }
    /// Without waiting: a failure is told on the page's console.
    template <class... A> void send(std::string_view function, const A &...arguments) {
        send_json(function, json::list(arguments...));
    }
    /// Gives the page a function by its name. It runs inside the page's turn, on that thread; what it throws is the page's
    /// error. One whose last parameter is an Answer<T> answers later.
    template <class F> void define(std::string_view name, F function) { bind(name, std::function(std::move(function))); }
    /// Takes it back: once this returns it does not run, nor is it called again.
    void define(std::string_view name, std::nullptr_t) {
        detail::check(lfe_view_define(id(), detail::terminated(name).c_str(), nullptr, nullptr));
        const std::lock_guard lock(callbacks_->mutex);
        callbacks_->functions.erase(std::string(name));
    }

    /// A MOSS token ("color.accent") or a CSS custom property ("--accent"); "" gives it back its own value.
    void set_style(std::string_view name, std::string_view value) {
        detail::check(lfe_view_style(id(), detail::terminated(name).c_str(), detail::terminated(value).c_str()));
    }

    // Pages of the web.

    /// Binds a site, "https://docs.example.com" or "https://*.example.com": its pages have the `lilyframe` object of an own page
    /// for these functions (given by define) and these values (given by set), and for messages and styles; any other site has
    /// nothing. The last call for a site counts. Any script the site loads speaks for it: give it small functions, and check what
    /// they are given. What it writes in a value is read by get while its page is there: what counts stays in the program.
    /// What the program says goes to the page of the address it was told last. One that never asks, by poll or dispatch, speaks to
    /// whatever page is there.
    void allow(std::string_view origin, std::initializer_list<std::string_view> functions = {},
               std::initializer_list<std::string_view> values = {}) {
        const auto names = [](std::initializer_list<std::string_view> given) {
            std::string all;
            for (const std::string_view name : given) {
                // (The library would take "delete all" for two.)
                if (name.empty() || name.find_first_of(" \t\n\f\r") != name.npos) {
                    throw Error(LFE_INVALID_ARGUMENT, "\"" + std::string(name) + "\" is not a name: one text for each");
                }
                all.append(all.empty() ? "" : " ").append(detail::terminated(name));
            }
            return all;
        };
        const std::string site = detail::terminated(origin), called = names(functions), given = names(values);
        detail::check(lfe_view_allow(id(), site.c_str(), called.c_str(), given.c_str()));
        if (kept_of(site)) forget_site(&called, &given);
    }
    /// Takes all of it back: once this returns, no function runs for the site, and nothing of it comes any more. (Hold no lock that
    /// a function of a threaded page wants.)
    void disallow(std::string_view origin) {
        const std::string site = detail::terminated(origin);
        detail::check(lfe_view_allow(id(), site.c_str(), nullptr, nullptr));
        if (kept_of(site)) forget_site();
    }
    /// Runs a script in the page of the web there, and waits for its last value, awaited: run<std::string>("document.title"). It
    /// needs no allow(). With an origin it runs in no other site's page: LFE_NOTHING is thrown. The page can read the script.
    template <class R = void> R run(std::string_view script, std::string_view origin = {}) {
        const std::string answer = run_json(script, origin);
        if constexpr (!std::is_void_v<R>) return json::Value::parse(answer).as<R>();
    }
    /// go(Go::back). False: there is nowhere to go.
    bool go(Go where) { return detail::check(lfe_view_go(id(), static_cast<std::uint32_t>(where))); }
    /// Whether go(Go::back) and go(Go::forward) lead somewhere: they change with the address, before Handlers::address is called.
    bool can_go_back() const { return heard_ && heard_->back; }
    bool can_go_forward() const { return heard_ && heard_->forward; }

    /// What a Froglet page shares: its values, functions and styles, with their types. Null for another page.
    json::Value describe() const {
        std::string text;
        const auto call = [&](char *to, std::uint32_t capacity, std::uint32_t *length) {
            return lfe_view_describe(id(), to, capacity, length);
        };
        return detail::check(detail::receive(text, call)) ? json::Value::parse(text) : json::Value();
    }

    // The same as JSON: for what writes bindings, and for a program that has its own JSON library.

    void set_json(std::string_view name, std::string_view json) {
        detail::check(lfe_view_set(id(), detail::terminated(name).c_str(), json.data(), detail::length(json)));
    }
    std::string get_json(std::string_view name) const {
        std::string json;
        const std::string value = detail::terminated(name);
        const auto call = [&](char *to, std::uint32_t capacity, std::uint32_t *length) {
            return lfe_view_get(id(), value.c_str(), to, capacity, length);
        };
        if (!detail::check(detail::receive(json, call))) {
            throw Error(LFE_NOTHING, value + " has no value yet: the page has not started, or has not given it");
        }
        return json;
    }
    void on_value(std::string_view name, std::function<void(std::string_view json)> listener) {
        heard_->listeners[std::string(name)].push_back(std::move(listener));
    }
    /// arguments: a JSON array.
    std::string call_json(std::string_view function, std::string_view arguments, milliseconds time = std::chrono::seconds(10)) {
        const std::string name = detail::terminated(function);
        std::uint32_t number = 0;
        detail::check(lfe_view_call(id(), name.c_str(), arguments.data(), detail::length(arguments), &number));
        return result(number, time);
    }
    void send_json(std::string_view function, std::string_view arguments) {
        const std::string name = detail::terminated(function);
        detail::check(lfe_view_call(id(), name.c_str(), arguments.data(), detail::length(arguments), nullptr));
    }
    std::string run_json(std::string_view script, std::string_view origin = {}, milliseconds time = std::chrono::seconds(10)) {
        const std::string site = detail::terminated(origin);
        std::uint32_t number = 0;
        const std::uint32_t status =
            lfe_view_run(id(), site.empty() ? nullptr : site.c_str(), script.data(), detail::length(script), &number);
        if (status != LFE_OK) detail::fail(status);
        return result(number, time);
    }
    /// The function gets a JSON array and gives JSON. An empty one takes it back.
    void define_json(std::string_view name, std::function<std::string(std::string_view arguments)> function) {
        if (!function) return define(name, nullptr);
        give(name, [function = std::move(function)](std::string_view arguments, lfe_reply *reply) {
            const std::string answer = function(arguments);
            detail::check(lfe_reply_json(reply, answer.data(), detail::length(answer)));
        });
    }

    // What a View does, the listeners told in passing.

    std::optional<double> update() {
        const std::optional<double> seconds = View::update();
        hear();
        return seconds;
    }
    void wait(milliseconds time = std::chrono::seconds(10), std::uint32_t what = LFE_WAIT_IDLE) {
        try {
            View::wait(time, what);
        } catch (const Error &) {
            hear();  // (The page before stays, and is spoken to again.)
            throw;
        }
        hear();
    }
    std::optional<Event> poll() {
        reads();
        Event event;
        return detail::check(next(id(), heard_, event)) ? std::optional(std::move(event)) : std::nullopt;
    }
    void dispatch(const Handlers &on = {}) {
        reads();
        const lfe_view view = id();
        const std::shared_ptr<Heard> heard = heard_;  // (A handler may destroy the page.)
        Event event;
        std::uint32_t status = next(view, heard, event);
        detail::check(status);
        for (int left = 4096; status == LFE_OK; status = next(view, heard, event)) {
            on(event);
            if (--left == 0) return;
        }
    }

private:
    struct Heard {
        std::deque<Event> events;  // that update and wait took, for poll and dispatch
        std::map<std::string, std::vector<std::function<void(std::string_view)>>, std::less<>> listeners;
        bool reads = false;  // the program uses poll or dispatch
        std::string site;    // "https://example.com", of the address taken last; "": a page of the program's own
        bool back = false, forward = false;
        bool watch = false;
        bool mistaken = false;  // a build failed, and its mistakes were told

        /// kinds: a bit for each.
        void forget(std::uint32_t kinds) {
            const auto gone = [kinds](const Event &event) { return event.kind < 32 && (kinds >> event.kind & 1) != 0; };
            events.erase(std::remove_if(events.begin(), events.end(), gone), events.end());
        }
    };

    void reads() {
        if (heard_) heard_->reads = true;
    }

    /// Whether update and wait took events, of a site that this origin names. (The library knows each spelling of it.)
    bool kept_of(const std::string &origin) const {
        return heard_ && !heard_->events.empty() && !heard_->site.empty() &&
               (origin == heard_->site || lfe_view_run(id(), origin.c_str(), "", 0, nullptr) != LFE_NOTHING);
    }

    /// The library has forgotten what the site there is not given any more, and so do these events. A call among them is refused.
    /// The names it has now, with a space between; null: nothing, and no message either.
    void forget_site(const std::string *functions = nullptr, const std::string *values = nullptr) {
        if (!heard_ || heard_->site.empty()) return;
        const auto gone = [&](const Event &event) {
            if (event.kind == LFE_EVENT_MESSAGE) return functions == nullptr;
            if (event.kind != LFE_EVENT_VALUE && event.kind != LFE_EVENT_CALL) return false;
            const std::string *given = event.kind == LFE_EVENT_CALL ? functions : values;
            const std::string name = " " + event.text.substr(0, event.text.find('=')) + " ";
            if (given != nullptr && (" " + *given + " ").find(name) != name.npos) return false;
            if (event.kind == LFE_EVENT_CALL && event.value != 0) {
                lfe_view_answer(id(), static_cast<std::uint32_t>(event.value), nullptr, 0, "it is not given to this site any more");
            }
            return true;
        };
        std::deque<Event> &events = heard_->events;
        events.erase(std::remove_if(events.begin(), events.end(), gone), events.end());
    }

    std::string result(std::uint32_t call, milliseconds time) {
        std::string answer;
        detail::check(detail::receive(answer, [&](char *to, std::uint32_t capacity, std::uint32_t *length) {
            return lfe_view_result(id(), call, detail::count(time), to, capacity, length);
        }));
        return answer;
    }

    void give(std::string_view name, detail::Callbacks::Function function) {
        const std::string named = detail::terminated(name);
        if (!callbacks_) throw Error(LFE_INVALID_VIEW, "the page has ended");
        auto kept = std::make_shared<const detail::Callbacks::Function>(std::move(function));
        {
            const std::lock_guard lock(callbacks_->mutex);
            callbacks_->functions.insert_or_assign(named, std::move(kept));
        }
        detail::check(lfe_view_define(id(), named.c_str(), detail::Callbacks::called, callbacks_.get()));
    }

    template <class R, class... A> void bind(std::string_view name, std::function<R(A...)> function) {
        constexpr bool later = (detail::is_answer<std::decay_t<A>>::value || ...);
        constexpr std::size_t wanted = sizeof...(A) - (later ? 1 : 0);
        static_assert(!later || std::is_void_v<R>, "a function that has an Answer gives it there, and returns nothing");
        give(name, [view = id(), name = std::string(name), function = std::move(function)](std::string_view text,
                                                                                           lfe_reply *reply) {
            const json::Value arguments = json::Value::parse(text);
            const json::Value::List &given = arguments.items();
            if (given.size() > wanted) {
                throw std::runtime_error(name + " takes " + std::to_string(wanted) + " arguments, not " +
                                         std::to_string(given.size()));
            }
            std::tuple<std::decay_t<A>...> values;
            std::size_t at = 0;
            std::apply([&](auto &...value) { (argument(given, at++, value, view, reply), ...); }, values);
            if constexpr (later) {
                // Kept here, so that what the function throws is its answer.
                const auto answer = std::get<sizeof...(A) - 1>(values);
                try {
                    std::apply(function, std::move(values));
                } catch (const std::exception &error) {
                    answer.fail(error.what());
                }
            } else if constexpr (std::is_void_v<R>) {
                std::apply(function, std::move(values));
            } else {
                const std::string answer = json::stringify(std::apply(function, std::move(values)));
                detail::check(lfe_reply_json(reply, answer.data(), detail::length(answer)));
            }
        });
    }
    template <class T> static void argument(const json::Value::List &given, std::size_t at, T &value, lfe_view, lfe_reply *) {
        static const json::Value none{};
        try {
            json::read(at < given.size() ? given[at] : none, value);  // (No copy: a std::string_view points in it.)
        } catch (const Error &error) {
            throw std::runtime_error("argument " + std::to_string(at + 1) + ": " + error.what());
        }
    }
    template <class T>
    static void argument(const json::Value::List &, std::size_t, Answer<T> &answer, lfe_view view, lfe_reply *reply) {
        answer = Answer<T>(std::make_shared<detail::Ask>(view, reply));
    }

    template <class R, class A> void listen(std::string_view name, std::function<R(A)> listener) {
        on_value(name, [listener = std::move(listener)](std::string_view text) {
            const json::Value given = json::Value::parse(text);
            std::decay_t<A> value{};
            json::read(given, value);
            listener(std::move(value));
        });
    }

    /// The oldest event: one that was kept, else the next that the page said.
    static std::uint32_t next(lfe_view view, const std::shared_ptr<Heard> &heard, Event &event) {
        while (view == 0 || heard->events.empty()) {  // (A listener may take it first.)
            const std::uint32_t status = keep(view, heard, 0);
            if (status != LFE_OK) return status;
        }
        event = std::move(heard->events.front());
        heard->events.pop_front();
        return LFE_OK;
    }

    /// For update and wait: the listeners are told, and the events kept for poll and dispatch. What the program says goes to the
    /// page of the last address taken: so one that reads its events takes itself each address, and all that comes while a site is
    /// there, one at a time.
    void hear() {
        const lfe_view view = id();
        const std::shared_ptr<Heard> heard = heard_;
        for (int taken = 0; taken < 4096; taken++) {  // (No page keeps the program here.)
            if (heard->reads && !heard->site.empty()) return;
            const std::uint32_t status = keep(view, heard, heard->reads ? LFE_EVENT_ADDRESS : 0);
            if (taken == 0) detail::check(status);
            if (status != LFE_OK) return;
        }
    }

    /// Takes one event, keeps it and tells its listeners. One may throw (the rest waits for the next time), or destroy the page.
    /// stays: the kind of event that is not to be taken; 0: none.
    static std::uint32_t keep(lfe_view view, const std::shared_ptr<Heard> &heard, std::uint32_t stays) {
        Event event;
        const std::uint32_t status = take(view, event, stays);
        if (status != LFE_OK) return status;
        std::deque<Event> &events = heard->events;
        if (heard->watch) told(event, *heard);
        if (event.kind == LFE_EVENT_ADDRESS) {
            heard->back = (event.value & 1) != 0;
            heard->forward = (event.value & 2) != 0;
            const std::string site = event.text.substr(0, event.text.find_first_of("/?#", event.text.find("://") + 3));
            if (std::exchange(heard->site, site) != site) {
                // (Nobody has read what was told of the page before it, and an answer would go to this one. That another did not
                // come is not of that page, and stays to be read.)
                heard->forget(1u << LFE_EVENT_ADDRESS | 1u << LFE_EVENT_LOADED | 1u << LFE_EVENT_TITLE | 1u << LFE_EVENT_MESSAGE |
                              1u << LFE_EVENT_VALUE | 1u << LFE_EVENT_CALL);
            }
        }
        if (events.size() >= 4096) events.pop_front();  // (Nobody reads them.)
        events.push_back(event);
        if (event.kind != LFE_EVENT_VALUE) return status;
        const std::string_view said = event.text;
        const std::size_t name = said.find('=');
        const auto found = heard->listeners.find(said.substr(0, name));
        if (name == said.npos || found == heard->listeners.end()) return status;
        const auto listeners = found->second;  // (One may add another.)
        for (const auto &listener : listeners) listener(said.substr(name + 1));
        return status;
    }

    /// A mistake, for the developer: written as a C++ compiler writes its own.
    static void told(const Event &event, Heard &heard) {
        if (event.kind == LFE_EVENT_DIAGNOSTIC) {
            const json::Value said = json::Value::parse(event.text);
            const auto part = [&](const char *name) { return said[name].as<std::optional<std::string>>().value_or(""); };
            const auto place = [&](const char *name) { return std::to_string(said[name].as<std::optional<int>>().value_or(1)); };
            // (Some have no place: that there is no compiler.)
            const std::string file = part("file"), code = part("code");
            const std::string at = file.empty() ? file : file + ":" + place("line") + ":" + place("column") + ": ";
            std::fprintf(stderr, "%s%s: %s%s\n", at.c_str(), part("severity").c_str(), part("message").c_str(),
                         code.empty() ? "" : (" [" + code + "]").c_str());
            heard.mistaken = heard.mistaken || event.value == 2;
        } else if (event.kind == LFE_EVENT_LOADED) {
            heard.mistaken = false;
        } else if (event.kind == LFE_EVENT_LOAD_FAILED ? !std::exchange(heard.mistaken, false)
                                                       : event.kind == LFE_EVENT_CONSOLE && event.value == 2) {
            std::fprintf(stderr, "%s\n", event.text.c_str());
        }
    }

    std::shared_ptr<Heard> heard_;
};

/// A Froglet script without a page (.flet): rules, tools, mods. What a Page has, but no picture.
///
///     auto rules = lilyframe::Script::open("mods/rules.flet");
///     rules.define("random", [&](int most) { return dice() % most; });
///     auto hit = rules.call<Hit>("strike", 10, 3);
class Script : public Page {
public:
    explicit Script(const Options &options = {}) : Page(small(options)) {}

    static Script open(const std::filesystem::path &path, const Options &options = {}, milliseconds time = std::chrono::minutes(1)) {
        Script script(options);
        script.show(path);
        script.wait(time, LFE_WAIT_LOADED);
        return script;
    }

private:
    static Options small(Options options) {
        options.width = options.height = 1;
        return options;
    }
};

}  // namespace lilyframe

#endif
