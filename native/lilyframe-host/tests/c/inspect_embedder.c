/* A small embedder of a lilyframe-ui document, in C, inspected through lilyframe_host.h's Part 4 (lfh_inspect_*).
 * Built and driven by tests/inspect_embedder.rs, which connects to its endpoint as an agent.
 *
 *   inspect_embedder <liblilyframe_host> <info folder> [<liblilyframe_ui>]
 *
 * With a third argument the document is made by that library (as the C# host makes its own) and its read functions
 * are handed to the inspector in an lfh_document_reader; without, by the lf_ui_* exports lilyframe_host carries.
 *
 * It prints "url <agent url>", then runs frames (5 ms apart) with the document drawn at (100, 50) and zoom 2: on each
 * change of the overlay, "overlay <count>" and an "item x y w h" line per item; in pick mode, it moves the pointer
 * over the button and presses it, printing "taken <0|1>" for each. Once an agent has come and gone it stops and
 * prints "done <requests answered>"; after 30 s without that, "timeout". */
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "lilyframe_ui.h"
#include "lilyframe_host.h"

#define FIND(module, name) __typeof__(&name) p_##name = (__typeof__(&name))dlsym(module, #name)

static lf_ui_length points(double value)
{
    lf_ui_length length = { .unit = LF_UI_LENGTH_POINTS, .value = value };
    return length;
}

/* A box of width by height, border-box, no margins, its role and its label (bytes of the batch's text). */
static lf_ui_op box(lf_ui_node_ref parent, double width, double height, uint32_t rgba, uint32_t role,
                    uint32_t label_offset, uint32_t label_length)
{
    lf_ui_op op = { .kind = LF_UI_OP_INSERT, .fields = LF_UI_FIELD_ALL, .semantics = LF_UI_SEMANTIC_ALL,
        .parent = parent };
    op.style.align_items = LF_UI_ALIGN_FLEX_START;
    op.style.box_sizing = LF_UI_BOX_SIZING_BORDER_BOX;
    op.style.rgba = rgba;
    op.style.width = points(width);
    op.style.height = points(height);
    op.style.row_gap = points(0);
    op.style.column_gap = points(0);
    op.style.padding.left = op.style.padding.top = op.style.padding.right = op.style.padding.bottom = points(0);
    op.style.margin.left = op.style.margin.top = op.style.margin.right = op.style.margin.bottom = points(0);
    op.style.role = role;
    op.style.label_offset = label_offset;
    op.style.label_length = label_length;
    return op;
}

static void pause_ms(long ms)
{
    struct timespec t = { .tv_sec = 0, .tv_nsec = ms * 1000000L };
    nanosleep(&t, NULL);
}

int main(int argc, char **argv)
{
    if (argc < 3 || argc > 4) {
        fputs("usage: inspect_embedder <liblilyframe_host> <info folder> [<liblilyframe_ui>]\n", stderr);
        return 2;
    }
    void *host = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    void *core = argc == 4 ? dlopen(argv[3], RTLD_NOW | RTLD_LOCAL) : host;
    if (host == NULL || core == NULL) {
        fprintf(stderr, "could not load: %s\n", dlerror());
        return 1;
    }
    /* The core the document is made by. */
    FIND(core, lf_ui_document_abi_version);
    FIND(core, lf_ui_document_create);
    FIND(core, lf_ui_document_apply);
    FIND(core, lf_ui_document_destroy);
    FIND(core, lf_ui_document_read_tree);
    FIND(core, lf_ui_document_read_boxes);
    FIND(core, lf_ui_document_read_styles);
    FIND(core, lf_ui_document_hit_test);
    FIND(core, lf_ui_document_read_paint);
    /* The inspector. */
    FIND(host, lfh_inspect_start);
    FIND(host, lfh_inspect_url);
    FIND(host, lfh_inspect_frame);
    FIND(host, lfh_inspect_pointer);
    FIND(host, lfh_inspect_stop);
    if (!p_lf_ui_document_abi_version || !p_lf_ui_document_create || !p_lf_ui_document_apply
        || !p_lf_ui_document_destroy || !p_lf_ui_document_read_tree || !p_lf_ui_document_read_boxes
        || !p_lf_ui_document_read_styles || !p_lf_ui_document_hit_test || !p_lf_ui_document_read_paint
        || !p_lfh_inspect_start || !p_lfh_inspect_url || !p_lfh_inspect_frame || !p_lfh_inspect_pointer
        || !p_lfh_inspect_stop) {
        fputs("an export is missing\n", stderr);
        return 1;
    }
    if (p_lf_ui_document_abi_version() != LF_UI_DOCUMENT_ABI_VERSION) {
        fputs("another document ABI\n", stderr);
        return 1;
    }

    /* The document: a window (a column, padding 10) holding a button and a panel. */
    lf_ui_document *document = NULL;
    if (p_lf_ui_document_create(LF_UI_DOCUMENT_ABI_VERSION, 0, &document) != LF_UI_OK) {
        fputs("no document\n", stderr);
        return 1;
    }
    static const char text[] = "WindowApplyPanel";
    const lf_ui_node_ref none = { 0 };
    const lf_ui_node_ref window = { .kind = LF_UI_REF_INSERTED, .operation = 0 };
    lf_ui_op ops[3] = {
        box(none, 400, 300, 0x202830ffu, LF_UI_ROLE_GROUP, 0, 6),
        box(window, 80, 24, 0x22aa22ffu, LF_UI_ROLE_BUTTON, 6, 5),
        box(window, 200, 100, 0x8080c0ffu, LF_UI_ROLE_GROUP, 11, 5),
    };
    ops[0].style.direction = LF_UI_DIRECTION_COLUMN;
    ops[0].style.padding.left = ops[0].style.padding.top = ops[0].style.padding.right = ops[0].style.padding.bottom =
        points(10);
    lf_ui_node_id ids[3];
    lf_ui_scene_command commands[16];
    lf_ui_batch_result result;
    if (p_lf_ui_document_apply(document, 0, ops, 3, (const uint8_t *)text, (uint32_t)strlen(text), ids, 3, commands,
                               16, NULL, NULL, &result) != LF_UI_OK) {
        fputs("the document refused its nodes\n", stderr);
        p_lf_ui_document_destroy(document);
        return 1;
    }

    /* The inspector, reading the document through the core that made it. */
    lfh_document_reader reader = {
        .size = sizeof(lfh_document_reader),
        .abi_version = (lfh_core_function)p_lf_ui_document_abi_version,
        .read_tree = (lfh_core_function)p_lf_ui_document_read_tree,
        .read_boxes = (lfh_core_function)p_lf_ui_document_read_boxes,
        .read_styles = (lfh_core_function)p_lf_ui_document_read_styles,
        .hit_test = (lfh_core_function)p_lf_ui_document_hit_test,
        .read_paint = (lfh_core_function)p_lf_ui_document_read_paint,
    };
    lfh_inspect_options options = {
        .size = sizeof(lfh_inspect_options),
        .flags = LFH_INSPECT_STILL,
        .port = 0,
        .host = "C embedder",
        .title = "Settings",
        .info_folder = argv[2],
        .froglight = "/nonexistent/froglight",
        .reader = core == host ? NULL : &reader,
    };
    lfh_inspector *inspector = NULL;
    uint32_t status = p_lfh_inspect_start(LFH_ABI_VERSION, &options, &inspector);
    if (status != LFH_OK) {
        fprintf(stderr, "the inspector did not start: %u\n", status);
        p_lf_ui_document_destroy(document);
        return 1;
    }
    char url[256];
    uint32_t length = 0;
    if (p_lfh_inspect_url(inspector, url, sizeof url, &length) != LFH_OK) {
        fputs("no url\n", stderr);
        return 1;
    }
    printf("url %s\n", url);
    fflush(stdout);

    int code = 1;
    uint32_t seen_agents = 0, answered = 0, last_count = UINT32_MAX;
    int picked = 0;
    for (int frame = 0; frame < 6000; frame++) {
        lfh_inspect_overlay overlay = { .size = sizeof(lfh_inspect_overlay), .x = 100, .y = 50, .width = 800,
                                        .height = 600, .zoom = 2, .scale = 1, .frame_ms = 5 };
        if (p_lfh_inspect_frame(inspector, NULL, (struct lf_ui_document *)document, &overlay) != LFH_OK) {
            fputs("a frame failed\n", stderr);
            break;
        }
        answered += overlay.answered;
        if (overlay.item_count != last_count) {
            last_count = overlay.item_count;
            printf("overlay %u\n", overlay.item_count);
            for (uint32_t i = 0; i < overlay.item_count; i++) {
                const lfh_rect r = overlay.items[i].rect;
                printf("item %g %g %g %g\n", r.x, r.y, r.w, r.h);
            }
            fflush(stdout);
        }
        /* Pick mode: the pointer over the button (its centre: 100 + 2 * (10 + 40), 50 + 2 * (10 + 12)), pressed. */
        if ((overlay.flags & LFH_INSPECT_PICKING) && !picked) {
            uint32_t taken = 0;
            p_lfh_inspect_pointer(inspector, (struct lf_ui_document *)document, 200, 94, 0, &taken);
            printf("taken %u\n", taken);
            p_lfh_inspect_pointer(inspector, (struct lf_ui_document *)document, 200, 94, 1, &taken);
            printf("taken %u\n", taken);
            fflush(stdout);
            picked = 1;
        }
        if (overlay.agents > 0) {
            seen_agents = overlay.agents;
        } else if (seen_agents > 0) {
            printf("done %u\n", answered);
            code = 0;
            break;
        }
        pause_ms(5);
    }
    if (code != 0) {
        puts("timeout");
    }
    fflush(stdout);
    p_lfh_inspect_stop(inspector);
    p_lf_ui_document_destroy(document);
    return code;
}
