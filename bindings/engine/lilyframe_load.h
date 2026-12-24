/*
 * lilyframe_load.h: finds the lilyframe_embed library while the program runs, for an engine that does not link it.
 *
 * lfe_load fills `lfe`, the whole interface of lilyframe_embed.h under the same names: lfe.view_update(view, NULL) is
 * lfe_view_update(view, NULL). LFE(view_update(view, NULL)) is the same call, which tells on stderr why it failed.
 * An engine that links the library (-llilyframe_embed) needs nothing of this file.
 *
 * To include in one source file. C11 or C++11; Clang, GCC, or Visual Studio 2022 17.9 and later (for __typeof__).
 */
#ifndef LILYFRAME_LOAD_H
#define LILYFRAME_LOAD_H

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "lilyframe_embed.h"

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#define LFE_LIBRARY "lilyframe_embed.dll"
#else
#include <dlfcn.h>
#ifdef __APPLE__
#define LFE_LIBRARY "liblilyframe_embed.dylib"
#else
#define LFE_LIBRARY "liblilyframe_embed.so"
#endif
#endif

#ifdef __cplusplus
#define LFE_TYPE(function) decltype(function)
#else
#define LFE_TYPE(function) __typeof__(function)
#endif

#define LFE_FUNCTIONS(F) \
    F(abi_version) F(version) F(status_text) F(last_error) F(init) F(machine_info) \
    F(view_create) F(view_destroy) F(view_open) F(view_open_sources) F(view_load_folder) F(view_load_file) F(view_load_html) \
    F(view_update) F(view_resize) F(view_focus) F(view_visible) F(view_color_scheme) \
    F(view_set) F(view_set_int) F(view_set_number) F(view_set_bool) F(view_set_text) \
    F(view_get) F(view_get_int) F(view_get_number) F(view_get_text) F(view_call) F(view_result) \
    F(view_define) F(reply_json) F(reply_error) F(reply_later) F(view_answer) F(view_style) F(view_describe) \
    F(view_copy_pixels) F(view_acquire) F(view_release) F(view_fill) F(view_alpha_at) F(view_poll) F(view_wait) \
    F(view_pointer) F(view_wheel) F(view_key) F(view_text) F(view_compose) F(view_clipboard) F(key_from_name) F(view_post) \
    F(view_allow) F(view_run) F(view_go)

static struct {
#define LFE_FIELD(name) LFE_TYPE(lfe_##name) *name;
    LFE_FUNCTIONS(LFE_FIELD)
#undef LFE_FIELD
} lfe;

static void *lfe_open(const char *path) {
#ifdef _WIN32
    wchar_t wide[4096];
    if (!MultiByteToWideChar(CP_UTF8, 0, path, -1, wide, 4096)) return NULL;
    for (wchar_t *c = wide; *c; c++)
        if (*c == L'/') *c = L'\\';
    return (void *)LoadLibraryW(wide);
#else
    return dlopen(path, RTLD_NOW | RTLD_LOCAL);
#endif
}

static void *lfe_find(void *library, const char *name) {
#ifdef _WIN32
    return (void *)GetProcAddress((HMODULE)library, name);
#else
    return dlsym(library, name);
#endif
}

/* Adds to the text in `why`, cut to its size. */
static void lfe_say(char *why, size_t size, const char *format, ...) {
    size_t at = strlen(why);
    va_list values;
    va_start(values, format);
    vsnprintf(why + at, size - at, format, values);
    va_end(values);
}

/*
 * Looks for the library at `given` (NULL: none), in $LILYFRAME_EMBED, in `folder` (the program's own), then in
 * bindings/lib as seen from bindings/engine/build. 1 when `lfe` is ready; else 0, and why in a sentence (size: 1 at least).
 */
static int lfe_load(const char *given, const char *folder, char *why, size_t size) {
    char beside[4096], built[4096];
    snprintf(beside, sizeof beside, "%s/" LFE_LIBRARY, folder);
    snprintf(built, sizeof built, "%s/../../lib/" LFE_LIBRARY, folder);
    const char *places[] = {given, getenv("LILYFRAME_EMBED"), beside, built};

    why[0] = 0;
    lfe_say(why, size, "the lilyframe_embed library was not found; looked for:");
    void *library = NULL;
    const char *path = NULL;
    for (int i = 0; i < 4; i++) {
        path = places[i];
        if (!path || !*path) continue;
        library = lfe_open(path);
        if (library) break;
        FILE *there = fopen(path, "rb");
        lfe_say(why, size, "\n  %s%s", path, there ? " (this file is there, and cannot be loaded)" : "");
        if (there) fclose(there);
    }
    if (!library) return 0;

    /* The ABI first: nothing else of another version may be called, or even be there. */
    why[0] = 0;
    lfe.abi_version = (LFE_TYPE(lfe.abi_version))lfe_find(library, "lfe_abi_version");
    unsigned abi = lfe.abi_version ? lfe.abi_version() : 0;
    if (abi != LFE_ABI_VERSION) {
        lfe_say(why, size, "%s is of ABI %u, this program is made for %u", path, abi, LFE_ABI_VERSION);
        return 0;
    }
#define LFE_FIND(name)                                                         \
    lfe.name = (LFE_TYPE(lfe.name))lfe_find(library, "lfe_" #name);            \
    if (!lfe.name) {                                                           \
        lfe_say(why, size, "%s has no function lfe_" #name, path);             \
        return 0;                                                              \
    }
    LFE_FUNCTIONS(LFE_FIND)
#undef LFE_FIND
    return 1;
}

/* Tells a failure in the library's own words. LFE_NOTHING is none, and a page that has ended is passed over in silence. */
static inline int lfe_good(uint32_t status, const char *call) {
    if (status == LFE_OK || status == LFE_NOTHING) return 1;
    if (status == LFE_INVALID_VIEW) return 0;
    char why[1024];
    lfe.last_error(why, sizeof why, NULL);
    fprintf(stderr, "lfe_%s: %s\n", call, why);
    return 0;
}
#define LFE(call) lfe_good(lfe.call, #call)

/*
 * Tells a mistake of a page's (LFE_EVENT_DIAGNOSTIC) as a compiler does: file:line:column: message. An editor that knows C
 * makes a link of it. No JSON is read here: these names, with their quotes, are never inside a text of JSON.
 */
static inline void lfe_mistake(const char *json) {
    const char *file = strstr(json, "\"file\":\""), *line = strstr(json, "\"line\":"), *column = strstr(json, "\"column\":");
    const char *message = strstr(json, "\"message\":\"");
    if (!file || !line || !column || !message) {
        fprintf(stderr, "%s\n", json);
        return;
    }
    file += 8;
    const char *end = message += 11;
    while (*end && *end != '"') end += *end == '\\' && end[1] ? 2 : 1;
    /* (Some have no place: that there is no compiler.) */
    if (*file != '"') fprintf(stderr, "%.*s:%d:%d: ", (int)strcspn(file, "\""), file, atoi(line + 7), atoi(column + 9));
    fprintf(stderr, "%.*s\n", (int)(end - message), message);
}

#endif
