#include "lillyframe_ui.h"

#include <dlfcn.h>
#include <stddef.h>
#include <stdio.h>

_Static_assert(sizeof(lf_ui_node) == 48 && _Alignof(lf_ui_node) == 8, "node size/alignment");
_Static_assert(offsetof(lf_ui_node, parent_index) == 0, "parent_index offset");
_Static_assert(offsetof(lf_ui_node, direction) == 4, "direction offset");
_Static_assert(offsetof(lf_ui_node, width) == 8, "node width offset");
_Static_assert(offsetof(lf_ui_node, height) == 16, "node height offset");
_Static_assert(offsetof(lf_ui_node, padding) == 24, "padding offset");
_Static_assert(offsetof(lf_ui_node, gap) == 32, "gap offset");
_Static_assert(offsetof(lf_ui_node, rgba) == 40, "node rgba offset");
_Static_assert(offsetof(lf_ui_node, reserved) == 44, "reserved offset");
_Static_assert(sizeof(lf_ui_rect) == 40 && _Alignof(lf_ui_rect) == 8, "rect size/alignment");
_Static_assert(offsetof(lf_ui_rect, x) == 0, "x offset");
_Static_assert(offsetof(lf_ui_rect, y) == 8, "y offset");
_Static_assert(offsetof(lf_ui_rect, width) == 16, "rect width offset");
_Static_assert(offsetof(lf_ui_rect, height) == 24, "rect height offset");
_Static_assert(offsetof(lf_ui_rect, rgba) == 32, "rect rgba offset");
_Static_assert(offsetof(lf_ui_rect, node_index) == 36, "node_index offset");

static int same_rect(lf_ui_rect a, lf_ui_rect b)
{
    return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height
        && a.rgba == b.rgba && a.node_index == b.node_index;
}

static int check_batch(void *module)
{
    // POSIX dlsym loads the exact library path supplied by the script. Clang/GCC __typeof__ derives
    // pointer types from the real C header rather than duplicating the function declarations here.
    __typeof__(&lf_ui_abi_version) abi_version =
        (__typeof__(&lf_ui_abi_version))dlsym(module, "lf_ui_abi_version");
    __typeof__(&lf_ui_layout_batch) layout_batch =
        (__typeof__(&lf_ui_layout_batch))dlsym(module, "lf_ui_layout_batch");
    if (abi_version == NULL || layout_batch == NULL || abi_version() != LF_UI_ABI_VERSION) {
        fputs("C11 smoke: missing export or incompatible ABI version\n", stderr);
        return 1;
    }

    const lf_ui_node nodes[] = {
        { .parent_index = LF_UI_ROOT, .direction = LF_UI_ROW, .width = 40, .height = 30,
          .padding = 2, .gap = 3, .rgba = 0x11223344u },
        { .parent_index = 0, .direction = LF_UI_COLUMN, .width = 8, .height = 10,
          .rgba = 0x55667788u },
        { .parent_index = 0, .direction = LF_UI_ROW, .width = 4, .height = 6,
          .rgba = 0x99aabbccu },
    };
    const lf_ui_rect sentinel = { -1, -2, -3, -4, 0xdeadbeefu, UINT32_MAX };
    lf_ui_rect rects[] = { sentinel, sentinel, sentinel, sentinel };
    uint32_t count = 0;
    if (layout_batch(nodes, 3, rects, 2, &count) != LF_UI_BUFFER_TOO_SMALL || count != 3
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: insufficient capacity did not preserve the output or report the required count\n", stderr);
        return 1;
    }
    if (layout_batch(nodes, 3, rects, 4, &count) != LF_UI_OK || count != 3
        || !same_rect(rects[0], (lf_ui_rect){ 0, 0, 40, 30, 0x11223344u, 0 })
        || !same_rect(rects[1], (lf_ui_rect){ 2, 2, 8, 10, 0x55667788u, 1 })
        || !same_rect(rects[2], (lf_ui_rect){ 13, 2, 4, 6, 0x99aabbccu, 2 })
        || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: unexpected rectangle, count or unused tail\n", stderr);
        return 1;
    }
    return 0;
}

static int check_context(void *module)
{
    __typeof__(&lf_ui_context_create) create =
        (__typeof__(&lf_ui_context_create))dlsym(module, "lf_ui_context_create");
    __typeof__(&lf_ui_context_layout_batch) layout =
        (__typeof__(&lf_ui_context_layout_batch))dlsym(module, "lf_ui_context_layout_batch");
    __typeof__(&lf_ui_context_destroy) destroy =
        (__typeof__(&lf_ui_context_destroy))dlsym(module, "lf_ui_context_destroy");
    if (create == NULL || layout == NULL || destroy == NULL) {
        fputs("C11 smoke: missing context export\n", stderr);
        return 1;
    }

    lf_ui_context *context = NULL;
    if (create(LF_UI_MAX_NODES + 1u, &context) != LF_UI_INVALID_COUNT || context != NULL
        || create(1, &context) != LF_UI_OK || context == NULL) {
        fputs("C11 smoke: context creation failed\n", stderr);
        return 1;
    }

    lf_ui_node nodes[] = {
        { .parent_index = LF_UI_ROOT, .direction = LF_UI_ROW, .width = 40, .height = 30,
          .padding = 2, .gap = 3, .rgba = 0x11223344u },
        { .parent_index = 0, .direction = LF_UI_COLUMN, .width = 8, .height = 10,
          .rgba = 0x55667788u },
        { .parent_index = 0, .direction = LF_UI_ROW, .width = 4, .height = 6,
          .rgba = 0x99aabbccu },
    };
    const lf_ui_rect sentinel = { -1, -2, -3, -4, 0xdeadbeefu, UINT32_MAX };
    lf_ui_rect rects[] = { sentinel, sentinel, sentinel, sentinel };
    uint32_t count = 0;
    int result = 1;
    if (layout(context, nodes, 3, rects, 2, &count) != LF_UI_BUFFER_TOO_SMALL || count != 3
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context capacity error modified output or count\n", stderr);
        goto done;
    }
    nodes[2].parent_index = 2;
    if (layout(context, nodes, 3, rects, 4, &count) != LF_UI_INVALID_TREE || count != 0
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context validation error modified output or count\n", stderr);
        goto done;
    }
    nodes[2].parent_index = 0;
    if (layout(context, nodes, 3, rects, 4, &count) != LF_UI_OK || count != 3
        || !same_rect(rects[0], (lf_ui_rect){ 0, 0, 40, 30, 0x11223344u, 0 })
        || !same_rect(rects[1], (lf_ui_rect){ 2, 2, 8, 10, 0x55667788u, 1 })
        || !same_rect(rects[2], (lf_ui_rect){ 13, 2, 4, 6, 0x99aabbccu, 2 })
        || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context failed after errors or modified the unused tail\n", stderr);
        goto done;
    }
    result = 0;
done:
    destroy(context);
    return result;
}

int main(int argc, char **argv)
{
    if (argc != 2 || argv[1][0] != '/') {
        fputs("C11 smoke: supply the absolute path of the compiled host library\n", stderr);
        return 2;
    }
    void *module = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (module == NULL) {
        fprintf(stderr, "C11 smoke: could not load %s: %s\n", argv[1], dlerror());
        return 1;
    }
    int result = check_batch(module);
    if (result == 0) {
        result = check_context(module);
    }
    if (dlclose(module) != 0) {
        fputs("C11 smoke: dlclose failed\n", stderr);
        return 1;
    }
    if (result == 0) {
        printf("C11 ABI smoke passed against %s\n", argv[1]);
    }
    return result;
}
