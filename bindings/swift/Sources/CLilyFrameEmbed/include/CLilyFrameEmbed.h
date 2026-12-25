/*
 * The C interface, and its functions found at run time: the package links no library, an application chooses which to load.
 * (Outside this repository, put lilyframe_embed.h beside this file.)
 */
#ifndef CLILYFRAME_EMBED_H
#define CLILYFRAME_EMBED_H

#if __has_include("lilyframe_embed.h")
#include "lilyframe_embed.h"
#else
#include "../../../../../native/lilyframe-embed/include/lilyframe_embed.h"
#endif

#define LILYFRAME_FUNCTIONS(X)                                                                                             \
    X(last_error) X(init) X(key_from_name)                                                                                 \
    X(view_create) X(view_destroy) X(view_load_folder) X(view_load_file) X(view_load_html) X(view_update) X(view_resize)   \
    X(view_focus) X(view_visible) X(view_color_scheme) X(view_copy_pixels) X(view_acquire) X(view_release)                 \
    X(view_alpha_at) X(view_poll) X(view_wait) X(view_pointer) X(view_wheel) X(view_key) X(view_text) X(view_compose)      \
    X(view_clipboard) X(view_post) X(view_open) X(view_open_sources) X(view_set) X(view_get) X(view_call) X(view_result)   \
    X(view_define) X(view_answer) X(view_style) X(view_describe) X(reply_json) X(reply_error) X(reply_later)               \
    X(view_allow) X(view_run) X(view_go)

/* The library's functions, without their prefix, each of the type the header gives it. */
typedef struct lilyframe_functions {
#define LILYFRAME_FIELD(name) __typeof__(lfe_##name) *_Nonnull name;
    LILYFRAME_FUNCTIONS(LILYFRAME_FIELD)
#undef LILYFRAME_FIELD
} lilyframe_functions;

/* Loads the library at `path`, for the life of the process, and finds its functions. NULL when all is well; else why not,
 * a text that stays until this thread's next call. *abi is the library's own: when it is not LFE_ABI_VERSION, `functions` is
 * left alone. */
const char *_Nullable lilyframe_load(const char *_Nonnull path, lilyframe_functions *_Nonnull functions, uint32_t *_Nonnull abi);

#endif
