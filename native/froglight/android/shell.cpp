// native/froglight/android/shell.cpp: FrogLight as an Android app, a NativeActivity with no Java and no Gradle
// (LILYFRAME_MOBILE_PLAN.md §5).
//
// The activity's process has no command line and no window of its own making: this shell gives FrogLight both.
//   - The site: the APK's assets/site (listed in assets/site.list, since an AAssetManager lists no folders) copied to
//     the app's files folder, which FrogLight reads with --site as it reads a folder on a desktop.
//   - The environment FrogLight looks its libraries up by: FROG_ENGINE (libEngine.so) and FROG_JSBRIDGE
//     (liblilyframe_jsbridge.so) in the app's native library folder; HOME, TMPDIR and the XDG folders in its own.
//   - stdout and stderr, which FrogLight writes its log to, read into logcat (tag "FrogLight").
//   - The window: FrogLight runs on a render thread made here (froglight_android_run, native/froglight/src/android.rs)
//     and asks for its window through `make_window`, which waits for the activity's surface and makes it the engine's
//     (native_window_create, FrogEngine-CPP's engine_native.cpp). FrogLight runs again on the same surface for another
//     page (a link to another site): `window_gone` says when the window it had is gone.
//   - The activity's events, handed to the engine from the UI thread (native_*, which the engine allows from any
//     thread): touches, keys, the surface going and coming back, its size, the system's insets, pause and resume.
//
// Built by build_apk.sh against FrogEngine-CPP's engine.h, linked with libEngine.so; libfroglight.so (the Rust
// crate in this folder) is opened at run time.
#include "engine.h"

#include <android/asset_manager.h>
#include <android/configuration.h>
#include <android/input.h>
#include <android/log.h>
#include <android/looper.h>
#include <android/native_activity.h>
#include <android/native_window.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <jni.h>
#include <pthread.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, "FrogLightShell", __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, "FrogLightShell", __VA_ARGS__)

// What FrogLight is given (android.rs's `Host`, the same layout).
struct FrogLightHost {
    int (*make_window)(const char* title);
    void (*window_gone)(int id);
    int (*surface_size)(int* width, int* height);
    void (*set_bars)(int light_status, int light_navigation);
    void (*set_system_bars)(int mode);
};
using RunFn = int (*)(const FrogLightHost*, int, const char* const*);
using BackFn = int (*)();
using NightFn = void (*)(int);

namespace {

std::atomic<BackFn> g_back{nullptr};  // froglight_android_back, once libfroglight.so is open

std::mutex g_lock;                     // the surface and the window id, between the UI thread and the render thread
NightFn g_setNight = nullptr;          // under g_lock: the UI mode can change while libfroglight.so is loading
bool g_night = false;
std::condition_variable g_wake;
ANativeActivity* g_activity = nullptr;
ANativeWindow* g_surface = nullptr;    // the activity's surface while it has one (our own reference)
std::atomic<int> g_windowId{-1};
std::atomic<bool> g_quit{false};
pthread_t g_renderThread;
bool g_renderStarted = false;
float g_scale = 1.0f;                  // pixels per point (density / 160)
AInputQueue* g_inputQueue = nullptr;
int g_insets[4] = {-1, -1, -1, -1};    // the system's insets (px), under g_lock, for a window made later
std::string g_libDir, g_filesDir, g_page = "index.html";
std::string g_systemBarsArg;           // the launcher's choice (site.list `system-bars`, the intent's frog_system_bars)

// ---------------------------------------------------------------------------------------------------------------
// stdout and stderr into logcat
// ---------------------------------------------------------------------------------------------------------------
void logPipe() {
    int fds[2];
    if (pipe(fds) != 0) return;
    setvbuf(stdout, nullptr, _IOLBF, 0);
    setvbuf(stderr, nullptr, _IONBF, 0);
    dup2(fds[1], 1);
    dup2(fds[1], 2);
    close(fds[1]);
    std::thread([fd = fds[0]] {
        std::string line;
        char buf[4096];
        ssize_t n;
        while ((n = read(fd, buf, sizeof buf)) > 0) {
            for (ssize_t i = 0; i < n; ++i) {
                if (buf[i] == '\n') {
                    __android_log_write(ANDROID_LOG_INFO, "FrogLight", line.c_str());
                    line.clear();
                } else {
                    line += buf[i];
                }
            }
            if (line.size() > 3000) {
                __android_log_write(ANDROID_LOG_INFO, "FrogLight", line.c_str());
                line.clear();
            }
        }
    }).detach();
}

// ---------------------------------------------------------------------------------------------------------------
// The site, from the APK's assets to the files folder
// ---------------------------------------------------------------------------------------------------------------
void makeDirs(const std::string& path) {
    for (size_t i = 1; i < path.size(); ++i)
        if (path[i] == '/') mkdir(path.substr(0, i).c_str(), 0700);
    mkdir(path.c_str(), 0700);
}

bool readAsset(AAssetManager* am, const std::string& name, std::string& out) {
    AAsset* a = AAssetManager_open(am, name.c_str(), AASSET_MODE_STREAMING);
    if (!a) return false;
    out.clear();
    char buf[16384];
    int n;
    while ((n = AAsset_read(a, buf, sizeof buf)) > 0) out.append(buf, n);
    AAsset_close(a);
    return true;
}

// assets/site.list: the site's files, one path a line, relative to assets/site; a first line `page <name>` names the
// page to open, a line `system-bars shown|navigation|all` the system bars the app keeps (FrogLight's --system-bars).
// The copy is made at every start (a new APK's site replaces the old one's).
std::string copySite(AAssetManager* am) {
    std::string list;
    const std::string dest = g_filesDir + "/site";
    if (!readAsset(am, "site.list", list)) {
        LOGE("no assets/site.list: no site to open");
        return dest;
    }
    int copied = 0;
    size_t start = 0;
    while (start < list.size()) {
        size_t end = list.find('\n', start);
        if (end == std::string::npos) end = list.size();
        std::string rel = list.substr(start, end - start);
        start = end + 1;
        while (!rel.empty() && (rel.back() == '\r' || rel.back() == ' ')) rel.pop_back();
        if (rel.empty() || rel.find("..") != std::string::npos) continue;
        if (rel.rfind("page ", 0) == 0) {
            g_page = rel.substr(5);
            continue;
        }
        if (rel.rfind("system-bars ", 0) == 0) {
            g_systemBarsArg = rel.substr(12);
            continue;
        }
        std::string data;
        if (!readAsset(am, "site/" + rel, data)) {
            LOGE("site file missing from the APK: %s", rel.c_str());
            continue;
        }
        const std::string path = dest + "/" + rel;
        makeDirs(path.substr(0, path.rfind('/')));
        FILE* f = fopen(path.c_str(), "wb");
        if (!f) {
            LOGE("cannot write %s", path.c_str());
            continue;
        }
        fwrite(data.data(), 1, data.size(), f);
        fclose(f);
        ++copied;
    }
    LOGI("site: %d files copied to %s, page %s", copied, dest.c_str(), g_page.c_str());
    return dest;
}

// ---------------------------------------------------------------------------------------------------------------
// FrogLight's window (render thread)
// ---------------------------------------------------------------------------------------------------------------
int makeWindow(const char* title) {
    std::unique_lock<std::mutex> lock(g_lock);
    g_wake.wait(lock, [] { return g_quit.load() || g_surface; });
    if (g_quit) return -1;
    const int w = ANativeWindow_getWidth(g_surface), h = ANativeWindow_getHeight(g_surface);
    const int id = native_window_create(FROG_NATIVE_ANDROID_WINDOW, g_surface, w, h, g_scale, title ? title : "FrogLight");
    LOGI("native_window_create(%dx%d px, scale %.2f) = %d", w, h, g_scale, id);
    if (id < 0) return -1;
    if (g_insets[0] >= 0) native_window_set_safe_area(id, g_insets[0], g_insets[1], g_insets[2], g_insets[3]);
    g_windowId = id;
    return id;
}

void windowGone(int id) {
    std::lock_guard<std::mutex> lock(g_lock);
    LOGI("FrogLight's window %d is gone", id);
    if (g_windowId == id) {
        if (g_activity && !g_quit) ANativeActivity_hideSoftInput(g_activity, 0);
        g_windowId = -1;
    }
}

int surfaceSize(int* width, int* height) {
    std::unique_lock<std::mutex> lock(g_lock);
    g_wake.wait(lock, [] { return g_quit.load() || g_surface; });
    if (g_quit) return -1;
    *width = (int)(ANativeWindow_getWidth(g_surface) / g_scale + 0.5f);
    *height = (int)(ANativeWindow_getHeight(g_surface) / g_scale + 0.5f);
    return 0;
}

// The system bars' icons, dark over a light strip (FrogLight's `set_bars`, from its thread): a byte through a pipe
// to the UI thread's looper, where WindowInsetsController is called (Android 11, API 30, and later).
int g_barsPipe[2] = {-1, -1};

void applyBars(ANativeActivity* activity, int flags) {
    if (activity->sdkVersion < 30) return;
    JNIEnv* env = activity->env;
    if (env->PushLocalFrame(8) != 0) return;
    do {
        jobject window = env->CallObjectMethod(activity->clazz,
            env->GetMethodID(env->GetObjectClass(activity->clazz), "getWindow", "()Landroid/view/Window;"));
        if (env->ExceptionCheck() || !window) break;
        jobject controller = env->CallObjectMethod(window,
            env->GetMethodID(env->GetObjectClass(window), "getInsetsController", "()Landroid/view/WindowInsetsController;"));
        if (env->ExceptionCheck() || !controller) break;
        // WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS (8), APPEARANCE_LIGHT_NAVIGATION_BARS (16).
        const jint appearance = (flags & 1 ? 8 : 0) | (flags & 2 ? 16 : 0);
        jclass controllerClass = env->FindClass("android/view/WindowInsetsController");
        env->CallVoidMethod(controller, env->GetMethodID(controllerClass, "setSystemBarsAppearance", "(II)V"), appearance, 8 | 16);
        LOGI("system bars: %s status icons, %s navigation icons", flags & 1 ? "dark" : "light", flags & 2 ? "dark" : "light");
    } while (false);
    if (env->ExceptionCheck()) env->ExceptionClear();
    env->PopLocalFrame(nullptr);
}

// The system bars hidden or shown (FrogLight's `set_system_bars`: 0 both shown, 1 the navigation bar hidden, the
// gesture bar or the three buttons, 2 both hidden), UI thread. A hidden bar comes back over the page for a moment when
// the user swipes from its edge (BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE, an immersive app's as Chrome's full screen),
// without moving the page. Its inset goes to 0 (the cutout's stays), so the page's safe area grows into its place: the
// insets are read again as the system applies it (readInsetsSoon). While a bar is hidden the window lays out into the
// cutout on the short edges (LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES), where the bars were, as the C# FrogEngine's
// activity does; the mode it had comes back with the bars.
int g_systemBars = 0;      // applied (UI thread)
int g_cutoutMode = -1;     // the window's layoutInDisplayCutoutMode before a bar was hidden, -1 before
void readInsets(ANativeActivity* activity, const char* when);
void readInsetsSoon();

void applySystemBars(ANativeActivity* activity, int mode) {
    JNIEnv* env = activity->env;
    if (env->PushLocalFrame(16) != 0) return;
    do {
        jobject window = env->CallObjectMethod(activity->clazz,
            env->GetMethodID(env->GetObjectClass(activity->clazz), "getWindow", "()Landroid/view/Window;"));
        if (env->ExceptionCheck() || !window) break;
        jclass windowClass = env->FindClass("android/view/Window");
        jobject params = env->CallObjectMethod(window,
            env->GetMethodID(windowClass, "getAttributes", "()Landroid/view/WindowManager$LayoutParams;"));
        if (env->ExceptionCheck() || !params) break;
        jclass paramsClass = env->FindClass("android/view/WindowManager$LayoutParams");
        jfieldID cutoutField = env->GetFieldID(paramsClass, "layoutInDisplayCutoutMode", "I");
        if (env->ExceptionCheck()) break;
        const jint cutout = env->GetIntField(params, cutoutField);
        if (g_cutoutMode < 0) g_cutoutMode = cutout;
        const jint wanted = mode > 0 ? 1 /* SHORT_EDGES */ : g_cutoutMode;
        if (cutout != wanted) {
            env->SetIntField(params, cutoutField, wanted);
            env->CallVoidMethod(window, env->GetMethodID(windowClass, "setAttributes", "(Landroid/view/WindowManager$LayoutParams;)V"), params);
            if (env->ExceptionCheck()) break;
        }
        jobject controller = env->CallObjectMethod(window,
            env->GetMethodID(windowClass, "getInsetsController", "()Landroid/view/WindowInsetsController;"));
        if (env->ExceptionCheck() || !controller) break;
        jclass typeClass = env->FindClass("android/view/WindowInsets$Type");
        if (env->ExceptionCheck() || !typeClass) break;
        const jint navigation = env->CallStaticIntMethod(typeClass, env->GetStaticMethodID(typeClass, "navigationBars", "()I"));
        const jint status = env->CallStaticIntMethod(typeClass, env->GetStaticMethodID(typeClass, "statusBars", "()I"));
        const jint hidden = mode >= 2 ? navigation | status : mode == 1 ? navigation : 0;
        const jint shown = (navigation | status) & ~hidden;
        jclass controllerClass = env->FindClass("android/view/WindowInsetsController");
        // BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE (2).
        env->CallVoidMethod(controller, env->GetMethodID(controllerClass, "setSystemBarsBehavior", "(I)V"), 2);
        if (hidden) env->CallVoidMethod(controller, env->GetMethodID(controllerClass, "hide", "(I)V"), hidden);
        if (shown) env->CallVoidMethod(controller, env->GetMethodID(controllerClass, "show", "(I)V"), shown);
        if (env->ExceptionCheck()) break;
        LOGI("system bars: %s (cutout mode %d)", mode >= 2 ? "all hidden" : mode == 1 ? "navigation hidden" : "shown", wanted);
    } while (false);
    if (env->ExceptionCheck()) {
        env->ExceptionDescribe();
        env->ExceptionClear();
    }
    env->PopLocalFrame(nullptr);
    readInsetsSoon();
}

// A byte a request: the icons' flags (0 to 3), or 0x10 plus a system bars mode. The last of each kind wins.
int onBars(int fd, int, void*) {
    int flags = -1, mode = -1;
    char c;
    while (read(fd, &c, 1) == 1) {
        if (c & 0x10) mode = c & 3;
        else flags = c & 3;
    }
    if (!g_activity) return 1;
    if (mode >= 0 && mode != g_systemBars) {
        g_systemBars = mode;
        applySystemBars(g_activity, mode);
    }
    if (flags >= 0) applyBars(g_activity, flags);
    return 1;
}

void setBars(int lightStatus, int lightNavigation) {
    const char flags = (lightStatus ? 1 : 0) | (lightNavigation ? 2 : 0);
    if (g_barsPipe[1] >= 0 && write(g_barsPipe[1], &flags, 1) != 1) LOGE("set_bars: the UI thread's pipe refused it");
}

void setSystemBars(int mode) {
    const char byte = (char)(0x10 | std::clamp(mode, 0, 2));
    if (g_barsPipe[1] >= 0 && write(g_barsPipe[1], &byte, 1) != 1) LOGE("set_system_bars: the UI thread's pipe refused it");
}

// The insets read again every 100 ms for a second (UI thread, a timerfd on its looper): the system gives the decor
// view its new insets a few frames after the bars were hidden or shown, with no NativeActivity callback for it on
// every device (onContentRectChanged, onNativeWindowResized come only when the content's or the surface's size changes).
int g_insetsTimer = -1;
int g_insetsTicks = 0;

int onInsetsTimer(int fd, int, void*) {
    uint64_t expirations = 0;
    if (read(fd, &expirations, sizeof expirations) != (ssize_t)sizeof expirations) return 1;
    if (g_activity) readInsets(g_activity, "system bars");
    if (--g_insetsTicks <= 0) {
        const itimerspec off{};
        timerfd_settime(fd, 0, &off, nullptr);
    }
    return 1;
}

void readInsetsSoon() {
    if (g_insetsTimer < 0) return;
    g_insetsTicks = 10;
    const itimerspec every{{0, 100'000'000}, {0, 100'000'000}};
    timerfd_settime(g_insetsTimer, 0, &every, nullptr);
}

const FrogLightHost g_host = {makeWindow, windowGone, surfaceSize, setBars, setSystemBars};

void* renderMain(void*) {
    const std::string lib = g_libDir + "/libfroglight.so";
    void* handle = dlopen(lib.c_str(), RTLD_NOW);
    RunFn run = handle ? reinterpret_cast<RunFn>(dlsym(handle, "froglight_android_run")) : nullptr;
    if (!run) {
        LOGE("cannot open FrogLight (%s): %s", lib.c_str(), dlerror());
        return nullptr;
    }
    g_back = reinterpret_cast<BackFn>(dlsym(handle, "froglight_android_back"));
    // Publish the current mode before the first page compiles. Keep the host ABI compatible with older libraries.
    {
        std::lock_guard<std::mutex> lock(g_lock);
        g_setNight = reinterpret_cast<NightFn>(dlsym(handle, "froglight_android_night"));
        if (g_setNight) g_setNight(g_night);
    }
    const std::string site = g_filesDir + "/site";
    if (!g_systemBarsArg.empty() && g_systemBarsArg != "shown" && g_systemBarsArg != "navigation" && g_systemBarsArg != "all" &&
        g_systemBarsArg != "hidden") {
        LOGE("system bars \"%s\" unknown (shown, navigation, all): the page's choice is kept", g_systemBarsArg.c_str());
        g_systemBarsArg.clear();
    }
    const char* argv[] = {"froglight", "--site", site.c_str(), "--page", g_page.c_str(), "--system-bars", g_systemBarsArg.c_str()};
    const int argc = g_systemBarsArg.empty() ? 5 : 7;
    LOGI("FrogLight starts: --site %s --page %s%s%s", site.c_str(), g_page.c_str(), argc > 5 ? " --system-bars " : "",
         g_systemBarsArg.c_str());
    const int code = run(&g_host, argc, argv);
    LOGI("FrogLight ended (%d)", code);
    // (The window closed of itself, not for an activity going away: the activity finishes.)
    if (!g_quit && g_activity) ANativeActivity_finish(g_activity);
    return nullptr;
}

// ---------------------------------------------------------------------------------------------------------------
// Input (UI thread, through the UI looper)
// ---------------------------------------------------------------------------------------------------------------
// NativeActivity's content is a plain View. Let it keep focus in touch mode,
// otherwise the Android IME refuses showSoftInput (PHASE_CLIENT_VIEW_SERVED).
void prepareInput(ANativeActivity* activity) {
    auto* env = activity->env;
    if (env->PushLocalFrame(12) != JNI_OK) { env->ExceptionClear(); return; }
    bool ready = false;
    do {
        auto clazz = env->GetObjectClass(activity->clazz);
        if (!clazz) break;
        auto find = env->GetMethodID(clazz, "findViewById", "(I)Landroid/view/View;");
        if (!find) break;
        auto content = env->CallObjectMethod(activity->clazz, find, 0x01020002); // android.R.id.content
        if (!content || env->ExceptionCheck()) break;
        auto group = env->FindClass("android/view/ViewGroup");
        if (!group || !env->IsInstanceOf(content, group)) break;
        auto child = env->GetMethodID(group, "getChildAt", "(I)Landroid/view/View;");
        if (!child) break;
        auto view = env->CallObjectMethod(content, child, 0);
        if (!view || env->ExceptionCheck()) break;
        auto cls = env->FindClass("android/view/View");
        if (!cls) break;
        auto focusable = env->GetMethodID(cls, "setFocusableInTouchMode", "(Z)V");
        if (!focusable) break;
        auto focus = env->GetMethodID(cls, "requestFocus", "()Z");
        if (!focus) break;
        env->CallVoidMethod(view, focusable, JNI_TRUE);
        if (env->ExceptionCheck()) break;
        ready = env->CallBooleanMethod(view, focus) && !env->ExceptionCheck();
    } while (false);
    if (env->ExceptionCheck()) env->ExceptionClear();
    env->PopLocalFrame(nullptr);
    if (!ready) LOGE("NativeActivity content could not take focus for the soft keyboard");
}

// NativeActivity queues these requests onto the UI thread.
void textInput(int window, int active, int, int, int, int) {
    if (!g_activity || g_quit || window != g_windowId) return;
    if (active) ANativeActivity_showSoftInput(g_activity, 0);
    else ANativeActivity_hideSoftInput(g_activity, 0);
}

// NativeActivity's default input connection sends commits made of mappable
// characters back as key events. A key and its text are distinct in GLFW.
void sendKeyText(int id, AInputEvent* event, int key, int meta) {
    if (!g_activity || (meta & (AMETA_CTRL_ON | AMETA_META_ON))) return;
    auto* env = g_activity->env;
    if (env->PushLocalFrame(8) != JNI_OK) { env->ExceptionClear(); return; }
    jint cp = 0;
    auto cls = env->FindClass("android/view/KeyCharacterMap");
    if (cls) {
        auto load = env->GetStaticMethodID(cls, "load", "(I)Landroid/view/KeyCharacterMap;");
        auto map = load ? env->CallStaticObjectMethod(cls, load, AInputEvent_getDeviceId(event)) : nullptr;
        if (map && !env->ExceptionCheck()) {
            auto get = env->GetMethodID(cls, "get", "(II)I");
            if (get) cp = env->CallIntMethod(map, get, key, meta);
        }
    }
    if (env->ExceptionCheck()) {
        env->ExceptionClear();
        cp = 0;
    }
    env->PopLocalFrame(nullptr);
    // Ignore controls, isolated surrogates and dead keys (COMBINING_ACCENT).
    // The engine expects UTF-8 rather than JNI's modified UTF-8.
    if (cp < 32 || (cp >= 127 && cp < 160) || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return;
    char text[5] = {};
    if (cp < 128) text[0] = static_cast<char>(cp);
    else {
        const int length = cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
        for (int i = length - 1; i > 0; --i) {
            text[i] = static_cast<char>(0x80 | (cp & 63));
            cp >>= 6;
        }
        text[0] = static_cast<char>((length == 2 ? 0xc0 : length == 3 ? 0xe0 : 0xf0) | cp);
    }
    native_ime_commit(id, text);
}

int32_t handleInput(AInputEvent* event) {
    const int id = g_windowId;
    if (id < 0) return 0;
    if (AInputEvent_getType(event) == AINPUT_EVENT_TYPE_MOTION) {
        const int32_t action = AMotionEvent_getAction(event);
        const int32_t masked = action & AMOTION_EVENT_ACTION_MASK;
        const size_t index = (action & AMOTION_EVENT_ACTION_POINTER_INDEX_MASK) >> AMOTION_EVENT_ACTION_POINTER_INDEX_SHIFT;
        auto send = [&](size_t i, int phase) {
            native_touch(id, AMotionEvent_getPointerId(event, i), phase, AMotionEvent_getX(event, i),
                         AMotionEvent_getY(event, i), AMotionEvent_getPressure(event, i));
        };
        switch (masked) {
            case AMOTION_EVENT_ACTION_DOWN: send(0, FROG_TOUCH_BEGAN); break;
            case AMOTION_EVENT_ACTION_POINTER_DOWN: send(index, FROG_TOUCH_BEGAN); break;
            case AMOTION_EVENT_ACTION_UP: send(0, FROG_TOUCH_ENDED); break;
            case AMOTION_EVENT_ACTION_POINTER_UP: send(index, FROG_TOUCH_ENDED); break;
            case AMOTION_EVENT_ACTION_CANCEL:
                for (size_t i = 0; i < AMotionEvent_getPointerCount(event); ++i) send(i, FROG_TOUCH_CANCELLED);
                break;
            case AMOTION_EVENT_ACTION_MOVE:
                for (size_t i = 0; i < AMotionEvent_getPointerCount(event); ++i) send(i, FROG_TOUCH_MOVED);
                break;
            case AMOTION_EVENT_ACTION_SCROLL:
                // A mouse wheel or a trackpad on a phone or a Chromebook: notches, positive up as GLFW's.
                native_scroll(id, AMotionEvent_getAxisValue(event, AMOTION_EVENT_AXIS_HSCROLL, 0),
                              AMotionEvent_getAxisValue(event, AMOTION_EVENT_AXIS_VSCROLL, 0));
                break;
            default: return 0;
        }
        return 1;
    }
    if (AInputEvent_getType(event) == AINPUT_EVENT_TYPE_KEY) {
        const int32_t code = AKeyEvent_getKeyCode(event);
        if (code == AKEYCODE_BACK) {
            // FrogLight's history first (the page before this one), then the system's (finishes the activity). The
            // release decides, as Android's own Back; the press goes on to the system, which tracks it.
            if (AKeyEvent_getAction(event) != AKEY_EVENT_ACTION_UP) return 0;
            const BackFn back = g_back.load();
            return back && back() ? 1 : 0;
        }
        const int32_t a = AKeyEvent_getAction(event);
        const int key = native_key_from_android(code);
        int mods = 0;
        const int32_t meta = AKeyEvent_getMetaState(event);
        if (meta & AMETA_SHIFT_ON) mods |= 0x0001;
        if (meta & AMETA_CTRL_ON) mods |= 0x0002;
        if (meta & AMETA_ALT_ON) mods |= 0x0004;
        native_key(id, key, AKeyEvent_getScanCode(event), a == AKEY_EVENT_ACTION_DOWN ? (AKeyEvent_getRepeatCount(event) ? 2 : 1) : 0, mods);
        if (a == AKEY_EVENT_ACTION_DOWN) sendKeyText(id, event, code, meta);
        return 1;
    }
    return 0;
}

int onInputReady(int, int, void*) {
    AInputEvent* event = nullptr;
    while (g_inputQueue && AInputQueue_getEvent(g_inputQueue, &event) >= 0) {
        if (AInputQueue_preDispatchEvent(g_inputQueue, event)) continue;
        AInputQueue_finishEvent(g_inputQueue, event, handleInput(event));
    }
    return 1;
}

// ---------------------------------------------------------------------------------------------------------------
// Activity callbacks (UI thread)
// ---------------------------------------------------------------------------------------------------------------
void onResume(ANativeActivity*) {
    LOGI("onResume");
    const int id = g_windowId;
    if (id >= 0) native_lifecycle(id, FROG_LIFECYCLE_RESUME);
}

void onPause(ANativeActivity*) {
    LOGI("onPause");
    const int id = g_windowId;
    if (id >= 0) native_lifecycle(id, FROG_LIFECYCLE_PAUSE);
}

void onLowMemory(ANativeActivity*) {
    const int id = g_windowId;
    native_lifecycle(id >= 0 ? id : 0, FROG_LIFECYCLE_LOW_MEMORY);
}

void readInsets(ANativeActivity* activity, const char* when);

void onWindowCreated(ANativeActivity* activity, ANativeWindow* window) {
    const int w = ANativeWindow_getWidth(window), h = ANativeWindow_getHeight(window);
    LOGI("onNativeWindowCreated %dx%d", w, h);
    readInsets(activity, "window created");
    std::lock_guard<std::mutex> lock(g_lock);
    ANativeWindow_acquire(window);
    if (g_surface) ANativeWindow_release(g_surface);
    g_surface = window;
    const int id = g_windowId;
    if (id >= 0) LOGI("native_window_surface_ready = %d", native_window_surface_ready(id, window, w, h));
    g_wake.notify_all();
}

void onWindowResized(ANativeActivity* activity, ANativeWindow* window) {
    const int w = ANativeWindow_getWidth(window), h = ANativeWindow_getHeight(window);
    LOGI("onNativeWindowResized %dx%d", w, h);
    readInsets(activity, "window resized");
    const int id = g_windowId;
    if (id >= 0) native_window_resize(id, w, h, 0.0f);
}

// Android shows the window only once a frame drawn after this call reached it (frames presented before, the first
// after a resume among them, may be dropped): have FrogLight draw one and wait for it before returning.
void onWindowRedrawNeeded(ANativeActivity* activity, ANativeWindow*) {
    readInsets(activity, "redraw needed");
    const int id = g_windowId;
    if (id >= 0) LOGI("onNativeWindowRedrawNeeded: presented = %d", native_window_redraw_needed(id, 500));
}

void onWindowDestroyed(ANativeActivity*, ANativeWindow* window) {
    LOGI("onNativeWindowDestroyed");
    std::lock_guard<std::mutex> lock(g_lock);
    const int id = g_windowId;
    if (id >= 0) LOGI("native_window_surface_lost = %d", native_window_surface_lost(id));
    if (g_surface == window) {
        ANativeWindow_release(g_surface);
        g_surface = nullptr;
    }
}

// The system bars' and the display cutout's insets in pixels, through JNI (UI thread): NativeActivity has no C call
// for them (tools/android_test/main.cpp in FrogEngine-CPP, the same). Android 11 (API 30) and later.
bool systemInsets(ANativeActivity* activity, int out[4]) {
    if (activity->sdkVersion < 30) return false;
    JNIEnv* env = activity->env;
    if (env->PushLocalFrame(16) != 0) return false;
    bool ok = false;
    do {
        jobject window = env->CallObjectMethod(activity->clazz,
            env->GetMethodID(env->GetObjectClass(activity->clazz), "getWindow", "()Landroid/view/Window;"));
        if (env->ExceptionCheck() || !window) break;
        jobject decor = env->CallObjectMethod(window,
            env->GetMethodID(env->GetObjectClass(window), "getDecorView", "()Landroid/view/View;"));
        if (env->ExceptionCheck() || !decor) break;
        jclass viewClass = env->FindClass("android/view/View");
        jobject insets = env->CallObjectMethod(decor,
            env->GetMethodID(viewClass, "getRootWindowInsets", "()Landroid/view/WindowInsets;"));
        if (env->ExceptionCheck() || !insets) break;
        jclass typeClass = env->FindClass("android/view/WindowInsets$Type");
        if (env->ExceptionCheck() || !typeClass) break;
        const jint types = env->CallStaticIntMethod(typeClass, env->GetStaticMethodID(typeClass, "ime", "()I")) |
                           env->CallStaticIntMethod(typeClass, env->GetStaticMethodID(typeClass, "systemBars", "()I")) |
                           env->CallStaticIntMethod(typeClass, env->GetStaticMethodID(typeClass, "displayCutout", "()I"));
        jclass insetsClass = env->FindClass("android/view/WindowInsets");
        jobject values = env->CallObjectMethod(insets,
            env->GetMethodID(insetsClass, "getInsets", "(I)Landroid/graphics/Insets;"), types);
        if (env->ExceptionCheck() || !values) break;
        jclass valuesClass = env->FindClass("android/graphics/Insets");
        out[0] = env->GetIntField(values, env->GetFieldID(valuesClass, "left", "I"));
        out[1] = env->GetIntField(values, env->GetFieldID(valuesClass, "top", "I"));
        out[2] = env->GetIntField(values, env->GetFieldID(valuesClass, "right", "I"));
        out[3] = env->GetIntField(values, env->GetFieldID(valuesClass, "bottom", "I"));
        ok = !env->ExceptionCheck();
    } while (false);
    if (env->ExceptionCheck()) env->ExceptionClear();
    env->PopLocalFrame(nullptr);
    return ok;
}

// The system's insets read again and given to the window when they changed. onContentRectChanged alone is not enough:
// some devices never call it for an activity started in portrait (an Honor phone on Android 17: no call, so the page
// was laid out under the status bar), so the window's creation, each resize and redraw request and the focus coming
// back read them too (the decor view has its insets by then; a rotation resizes the window after they changed).
void readInsets(ANativeActivity* activity, const char* when) {
    int insets[4] = {};
    if (!systemInsets(activity, insets)) return;
    std::lock_guard<std::mutex> lock(g_lock);
    if (std::equal(insets, insets + 4, g_insets)) return;
    LOGI("system insets %d %d %d %d px (%s)", insets[0], insets[1], insets[2], insets[3], when);
    for (int i = 0; i < 4; ++i) g_insets[i] = insets[i];
    const int id = g_windowId;
    if (id >= 0) native_window_set_safe_area(id, insets[0], insets[1], insets[2], insets[3]);
}

void onContentRectChanged(ANativeActivity* activity, const ARect* rect) {
    LOGI("onContentRectChanged %d %d %d %d", rect->left, rect->top, rect->right, rect->bottom);
    readInsets(activity, "content rect changed");
}

// (A hidden bar is hidden again as the focus comes back: after a dialog, the notification shade, another app.)
void onWindowFocusChanged(ANativeActivity* activity, int focused) {
    if (!focused) return;
    if (g_systemBars > 0) applySystemBars(activity, g_systemBars);
    readInsets(activity, "focus");
}

void onInputQueueCreated(ANativeActivity*, AInputQueue* queue) {
    g_inputQueue = queue;
    AInputQueue_attachLooper(queue, ALooper_forThread(), 1, onInputReady, nullptr);
}

void onInputQueueDestroyed(ANativeActivity*, AInputQueue* queue) {
    AInputQueue_detachLooper(queue);
    g_inputQueue = nullptr;
}

// The asset manager held by NativeActivity at launch can keep the old UI mode after Android replaces the activity's
// resources. Read its current Resources.Configuration on the UI thread, keeping the previous mode on a failed read.
bool currentNight(ANativeActivity* activity) {
    JNIEnv* env = activity->env;
    if (env->PushLocalFrame(8) != 0) {
        env->ExceptionClear();
        return g_night;
    }
    jint mode = 0;
    do {
        auto resourcesMethod = env->GetMethodID(env->GetObjectClass(activity->clazz), "getResources", "()Landroid/content/res/Resources;");
        if (!resourcesMethod) break;
        jobject resources = env->CallObjectMethod(activity->clazz, resourcesMethod);
        if (env->ExceptionCheck() || !resources) break;
        auto configMethod = env->GetMethodID(env->GetObjectClass(resources), "getConfiguration", "()Landroid/content/res/Configuration;");
        if (!configMethod) break;
        jobject config = env->CallObjectMethod(resources, configMethod);
        if (env->ExceptionCheck() || !config) break;
        auto uiMode = env->GetFieldID(env->GetObjectClass(config), "uiMode", "I");
        if (uiMode) mode = env->GetIntField(config, uiMode);
    } while (false);
    if (env->ExceptionCheck()) env->ExceptionClear();
    env->PopLocalFrame(nullptr);
    // Configuration.UI_MODE_NIGHT_MASK, UI_MODE_NIGHT_NO and UI_MODE_NIGHT_YES.
    switch (mode & 0x30) {
        case 0x10: return false;
        case 0x20: return true;
        default: return g_night;
    }
}

void onConfigurationChanged(ANativeActivity* activity) {
    const bool night = currentNight(activity);
    LOGI("onConfigurationChanged: night %d", night);
    std::lock_guard<std::mutex> lock(g_lock);
    if (g_night == night) return;
    g_night = night;
    if (g_setNight) g_setNight(night);
}

void onDestroy(ANativeActivity*) {
    LOGI("onDestroy");
    g_quit = true;
    native_set_text_input_handler(nullptr);
    g_wake.notify_all();
    const int id = g_windowId;
    if (id >= 0) native_window_request_close(id);
    if (g_renderStarted) pthread_join(g_renderThread, nullptr);
    g_renderStarted = false;
    g_activity = nullptr;
    // (FrogLight's state lives in the process: a NativeActivity made again in it would run FrogLight a second time
    // over statics the first left. The process ends with its activity.)
    _exit(0);
}

// A string extra of the intent that started the activity ("" without it), through JNI (UI thread).
std::string intentExtra(ANativeActivity* activity, const char* name) {
    JNIEnv* env = activity->env;
    std::string out;
    if (env->PushLocalFrame(8) != 0) return out;
    do {
        jobject intent = env->CallObjectMethod(activity->clazz,
            env->GetMethodID(env->GetObjectClass(activity->clazz), "getIntent", "()Landroid/content/Intent;"));
        if (env->ExceptionCheck() || !intent) break;
        auto value = (jstring)env->CallObjectMethod(intent,
            env->GetMethodID(env->GetObjectClass(intent), "getStringExtra", "(Ljava/lang/String;)Ljava/lang/String;"),
            env->NewStringUTF(name));
        if (env->ExceptionCheck() || !value) break;
        const char* chars = env->GetStringUTFChars(value, nullptr);
        if (chars) {
            out = chars;
            env->ReleaseStringUTFChars(value, chars);
        }
    } while (false);
    if (env->ExceptionCheck()) env->ExceptionClear();
    env->PopLocalFrame(nullptr);
    return out;
}

std::string folderOf(const void* address) {
    Dl_info info{};
    if (!dladdr(address, &info) || !info.dli_fname) return ".";
    std::string path = info.dli_fname;
    const size_t slash = path.rfind('/');
    return slash == std::string::npos ? "." : path.substr(0, slash);
}

} // namespace

extern "C" JNIEXPORT void ANativeActivity_onCreate(ANativeActivity* activity, void*, size_t) {
    logPipe();
    LOGI("ANativeActivity_onCreate (sdk %d)", activity->sdkVersion);
    g_activity = activity;
    g_quit = false;

    AConfiguration* config = AConfiguration_new();
    AConfiguration_fromAssetManager(config, activity->assetManager);
    const int density = AConfiguration_getDensity(config);
    // The screen's smaller side in dp: FrogLight tells pages a tablet from 600 (data-form-factor), as sw600dp resources.
    const int smallest = AConfiguration_getSmallestScreenWidthDp(config);
    g_night = AConfiguration_getUiModeNight(config) == ACONFIGURATION_UI_MODE_NIGHT_YES;
    AConfiguration_delete(config);
    g_scale = density > 0 && density != ACONFIGURATION_DENSITY_NONE ? density / 160.0f : 1.0f;
    LOGI("density %d dpi: scale %.2f, smallest width %d dp, night %d", density, g_scale, smallest, g_night);
    if (smallest > 0 && smallest != ACONFIGURATION_SMALLEST_SCREEN_WIDTH_DP_ANY)
        setenv("FROGLIGHT_SMALLEST_WIDTH_DP", std::to_string(smallest).c_str(), 1);

    g_libDir = folderOf(reinterpret_cast<const void*>(&ANativeActivity_onCreate));
    g_filesDir = activity->internalDataPath ? activity->internalDataPath : "/data/local/tmp";
    const std::string tmp = g_filesDir + "/tmp";
    makeDirs(tmp);
    makeDirs(g_filesDir + "/config");
    makeDirs(g_filesDir + "/cache");
    makeDirs(g_filesDir + "/data");
    setenv("FROG_ENGINE", (g_libDir + "/libEngine.so").c_str(), 1);
    setenv("FROG_JSBRIDGE", (g_libDir + "/liblilyframe_jsbridge.so").c_str(), 1);
    setenv("HOME", g_filesDir.c_str(), 1);
    setenv("TMPDIR", tmp.c_str(), 1);
    setenv("XDG_CONFIG_HOME", (g_filesDir + "/config").c_str(), 1);
    setenv("XDG_CACHE_HOME", (g_filesDir + "/cache").c_str(), 1);
    setenv("XDG_DATA_HOME", (g_filesDir + "/data").c_str(), 1);
    setenv("RUST_BACKTRACE", "1", 1);
    LOGI("libraries in %s, files in %s", g_libDir.c_str(), g_filesDir.c_str());

    native_set_asset_manager(activity->assetManager);
    prepareInput(activity);
    native_set_text_input_handler(textInput);
    copySite(activity->assetManager);

    if (g_barsPipe[0] < 0 && pipe(g_barsPipe) == 0) {
        fcntl(g_barsPipe[0], F_SETFL, O_NONBLOCK);
        ALooper_addFd(ALooper_forThread(), g_barsPipe[0], ALOOPER_POLL_CALLBACK, ALOOPER_EVENT_INPUT, onBars, nullptr);
    }
    if (g_insetsTimer < 0 && (g_insetsTimer = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC)) >= 0)
        ALooper_addFd(ALooper_forThread(), g_insetsTimer, ALOOPER_POLL_CALLBACK, ALOOPER_EVENT_INPUT, onInsetsTimer, nullptr);
    // The intent's frog_system_bars (shown, navigation, all), over the APK's own (adb shell am start ... --es
    // frog_system_bars navigation; the C# FrogEngine's activity takes the same extra).
    if (const std::string extra = intentExtra(activity, "frog_system_bars"); !extra.empty()) g_systemBarsArg = extra;

    ANativeActivityCallbacks* cb = activity->callbacks;
    cb->onResume = onResume;
    cb->onPause = onPause;
    cb->onDestroy = onDestroy;
    cb->onLowMemory = onLowMemory;
    cb->onNativeWindowCreated = onWindowCreated;
    cb->onNativeWindowResized = onWindowResized;
    cb->onNativeWindowRedrawNeeded = onWindowRedrawNeeded;
    cb->onNativeWindowDestroyed = onWindowDestroyed;
    cb->onContentRectChanged = onContentRectChanged;
    cb->onWindowFocusChanged = onWindowFocusChanged;
    cb->onInputQueueCreated = onInputQueueCreated;
    cb->onInputQueueDestroyed = onInputQueueDestroyed;
    cb->onConfigurationChanged = onConfigurationChanged;

    // FrogLight's thread, with a stack as big as a desktop's main thread's (its layout recurses deep on deep pages).
    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setstacksize(&attr, 64u << 20);
    g_renderStarted = pthread_create(&g_renderThread, &attr, renderMain, nullptr) == 0;
    pthread_attr_destroy(&attr);
    if (!g_renderStarted) LOGE("cannot start FrogLight's thread");
}
