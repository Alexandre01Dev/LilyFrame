/*
 * The native web view from a plain C program, as FrogLight or any host without .NET would use it: the library loaded at
 * run time, its life cycle driven over a made-up clock, then a real view (off screen) showing a page, its picture read,
 * a script run, and the view freed.
 *   Windows: cl /nologo /I include tests\smoke.c /Fe:target\smoke.exe && target\smoke.exe target\release\lilyframe_webview.dll
 *            (WebView2Loader.dll beside lilyframe_webview.dll; tests\smoke.ps1 does it all)
 *   macOS:   cc -I include tests/smoke.c -o target/smoke && target/smoke target/release/liblilyframe_webview.dylib
 *   Linux:   cc -I include tests/smoke.c -o target/smoke -ldl && target/smoke target/release/liblilyframe_webview.so
 * Exit code 0 when everything is as expected (the view's part is skipped where the platform has no web view yet).
 */
#define _CRT_SECURE_NO_WARNINGS
#include "lilyframe_webview.h"
#include <stdio.h>
#include <string.h>

#ifdef _WIN32
#  include <windows.h>
#  define LOAD(path) ((void *)LoadLibraryA(path))
#  define FIND(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#  define NAP(ms) Sleep(ms)
#else
#  include <dlfcn.h>
#  include <unistd.h>
#  define LOAD(path) dlopen(path, RTLD_NOW)
#  define FIND(lib, name) dlsym(lib, name)
#  define NAP(ms) usleep((ms) * 1000)
#endif

static int failures;

static void check(int ok, const char *what)
{
    printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok)
        failures++;
}

/* A function of the library, as a local pointer of the header's name: GET(return type, name, (parameters)). */
#define GET(ret, name, args) ret (*name) args = (ret (*) args)FIND(lib, #name); if (!name) { fprintf(stderr, "missing %s\n", #name); return 2; }

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc < 2) {
        fprintf(stderr, "usage: smoke <path of lilyframe_webview>\n");
        return 2;
    }
    void *lib = LOAD(argv[1]);
    if (lib == NULL) {
        fprintf(stderr, "cannot load %s\n", argv[1]);
        return 2;
    }
    GET(uint32_t, lfwv_abi_version, (void))
    GET(void, lfwv_life_defaults, (lfwv_life_config *))
    GET(lfwv_life *, lfwv_life_new, (const lfwv_life_config *))
    GET(void, lfwv_life_free, (lfwv_life *))
    GET(uint32_t, lfwv_life_step, (lfwv_life *, double, uint32_t))
    GET(void, lfwv_life_note, (lfwv_life *, double, uint32_t))
    GET(uint32_t, lfwv_life_state, (lfwv_life *))
    GET(void, lfwv_life_remember, (lfwv_life *, const char *, size_t, double, double))
    GET(const char *, lfwv_life_address, (lfwv_life *, size_t *))
    GET(const char *, lfwv_unavailable, (size_t *))
    GET(lfwv_view *, lfwv_view_new, (const char *))
    GET(void, lfwv_view_free, (lfwv_view *))
    GET(void, lfwv_view_load, (lfwv_view *, const lfwv_source *))
    GET(void, lfwv_view_resize, (lfwv_view *, int32_t, int32_t, float))
    GET(int32_t, lfwv_view_frame, (lfwv_view *, uint8_t *, size_t, int32_t *, int32_t *))
    GET(void, lfwv_view_execute, (lfwv_view *, uint64_t, const char *))
    GET(uint32_t, lfwv_view_poll, (lfwv_view *, lfwv_event *))
    GET(const char *, lfwv_view_error, (lfwv_view *, size_t *))

    check(lfwv_abi_version() == LFWV_ABI_VERSION, "the ABI is this header's");

    /* The life cycle over a made-up clock: shown at 0, hidden from 10. */
    lfwv_life_config config;
    lfwv_life_defaults(&config);
    lfwv_life *life = lfwv_life_new(&config);
    check(life != NULL, "a life cycle");
    check(lfwv_life_step(life, 0, 0) == LFWV_DO_NOTHING, "nothing starts while it is not shown");
    check(lfwv_life_step(life, 1, 1) == LFWV_DO_CREATE, "shown: created");
    lfwv_life_remember(life, "https://example.com/", 20, 0, 300);
    lfwv_life_step(life, 10, 0);
    check(lfwv_life_step(life, 15, 0) == LFWV_DO_SUSPEND, "hidden 5 s: suspended");
    lfwv_life_note(life, 15, LFWV_LIFE_SUSPENDED);
    check(lfwv_life_state(life) == LFWV_STATE_SUSPENDED, "asleep");
    check(lfwv_life_step(life, 70, 0) == LFWV_DO_UNLOAD, "hidden 60 s: unloaded");
    check(lfwv_life_step(life, 80, 1) == LFWV_DO_RESTORE, "shown again: restored");
    check(strcmp(lfwv_life_address(life, NULL), "https://example.com/") == 0, "at its address");
    lfwv_life_free(life);

    /* A real view, off screen. */
    const char *why = lfwv_unavailable(NULL);
    if (why != NULL) {
        printf("skip the view: %s\n", why);
    } else {
        lfwv_view *view = lfwv_view_new(NULL);
        lfwv_view_resize(view, 64, 48, 1.0f);
        lfwv_source source = {LFWV_ABI_VERSION, 0, 0, 0, NULL, NULL,
                              "<body style='margin:0;background:#2a6bd1'><script>document.title='smoke'</script>", NULL, NULL};
        lfwv_view_load(view, &source);
        static uint8_t rgba[64 * 48 * 4];
        int32_t w = 0, h = 0, drawn = 0, loaded = 0, ran = 0;
        lfwv_event event;
        for (int i = 0; i < 1500 && !(drawn && loaded); i++) {
            if (lfwv_view_frame(view, rgba, sizeof rgba, &w, &h) == 1)
                drawn = 1;
            while (lfwv_view_poll(view, &event))
                if (event.kind == LFWV_EVENT_NAVIGATED && event.flag)
                    loaded = 1;
            const char *error = lfwv_view_error(view, NULL);
            if (error != NULL) {
                printf("view error: %s\n", error);
                break;
            }
            NAP(20);
        }
        check(loaded, "the page loaded");
        check(drawn && w == 64 && h == 48, "its picture came, 64 x 48");
        const uint8_t *middle = rgba + (24 * 64 + 32) * 4;
        check(middle[0] == 0x2a && middle[1] == 0x6b && middle[2] == 0xd1 && middle[3] == 0xff, "its background, exactly");
        lfwv_view_execute(view, 7, "document.title + ' ' + (6 * 7)");
        for (int i = 0; i < 500 && !ran; i++) {
            while (lfwv_view_poll(view, &event))
                if (event.kind == LFWV_EVENT_SCRIPT && event.id == 7)
                    ran = event.flag && strcmp(event.text, "\"smoke 42\"") == 0 ? 1 : -1;
            NAP(20);
        }
        check(ran == 1, "a script's result");
        lfwv_view_free(view);
    }
    printf(failures ? "%d failed\n" : "all good\n", failures);
    return failures ? 1 : 0;
}
