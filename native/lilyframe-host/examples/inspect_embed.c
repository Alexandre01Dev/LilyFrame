/* The smallest embedder of a lilyframe-ui document that can be inspected: it makes a document (a settings panel of
 * boxes), starts the inspector's endpoint for it and runs frames until Ctrl-C. Agents (inspector-mcp.py) connect to
 * the address it prints or find it in agent.json; the inspector's window opens with --open, or by hand:
 *
 *   cd native/lilyframe-host && cargo build --lib
 *   cc -std=c11 -I include -I ../lilyframe-ui/include examples/inspect_embed.c \
 *      -L target/debug -llilyframe_host -Wl,-rpath,"$PWD/target/debug" -o /tmp/inspect_embed
 *   /tmp/inspect_embed [--open <froglight>] [--port <n>] [--frames <n>]
 *   LILY_INSPECTOR_REMOTE=<window url it printed> froglight --inspector-window      # without --open
 *   python3 scripts/inspector-mcp.py --url <url it printed>                          # an agent
 *
 * A real host draws its document each frame and then the items lfh_inspect_frame hands back (rectangles and glyph
 * quads, the same lfh_draw_item a view's frame gives) on top; this one draws nothing and only counts them. Its
 * document is made by the lf_ui_* exports liblilyframe_host carries, so no lfh_document_reader is needed: a host
 * that makes its documents with its own liblilyframe_ui passes one (docs/inspector.md, "Embedding"). */
#define _POSIX_C_SOURCE 200809L /* nanosleep */
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "lilyframe_ui.h"
#include "lilyframe_host.h"

static volatile sig_atomic_t stopping = 0;

static void on_interrupt(int signal_number)
{
    (void)signal_number;
    stopping = 1;
}

static lf_ui_length points(double value)
{
    lf_ui_length length = { .unit = LF_UI_LENGTH_POINTS, .value = value };
    return length;
}

/* A flex box of width by height (0: as its content), padding and gap, children in a column or a row. */
static lf_ui_op box(int parent, double width, double height, double padding, int column, uint32_t rgba, uint32_t role,
                    const char *label, char *text, uint32_t *text_length)
{
    lf_ui_op op = { .kind = LF_UI_OP_INSERT, .fields = LF_UI_FIELD_ALL, .semantics = LF_UI_SEMANTIC_ALL };
    if (parent >= 0) {
        op.parent.kind = LF_UI_REF_INSERTED;
        op.parent.operation = (uint32_t)parent;
    }
    lf_ui_length size_width = width > 0 ? points(width) : (lf_ui_length){ .unit = LF_UI_LENGTH_AUTO };
    lf_ui_length size_height = height > 0 ? points(height) : (lf_ui_length){ .unit = LF_UI_LENGTH_AUTO };
    op.style.direction = column ? LF_UI_DIRECTION_COLUMN : LF_UI_DIRECTION_ROW;
    op.style.align_items = LF_UI_ALIGN_FLEX_START;
    op.style.box_sizing = LF_UI_BOX_SIZING_BORDER_BOX;
    op.style.rgba = rgba;
    op.style.width = size_width;
    op.style.height = size_height;
    op.style.row_gap = op.style.column_gap = points(padding);
    op.style.padding.left = op.style.padding.top = op.style.padding.right = op.style.padding.bottom = points(padding);
    op.style.margin.left = op.style.margin.top = op.style.margin.right = op.style.margin.bottom = points(0);
    op.style.role = role;
    /* The label: bytes of the batch's text. */
    op.style.label_offset = *text_length;
    op.style.label_length = (uint32_t)strlen(label);
    memcpy(text + *text_length, label, strlen(label));
    *text_length += (uint32_t)strlen(label);
    return op;
}

int main(int argc, char **argv)
{
    const char *froglight = NULL;
    uint32_t port = 0;
    long frames = -1;
    for (int i = 1; i + 1 < argc; i += 2) {
        if (strcmp(argv[i], "--open") == 0) {
            froglight = argv[i + 1];
        } else if (strcmp(argv[i], "--port") == 0) {
            port = (uint32_t)strtoul(argv[i + 1], NULL, 10);
        } else if (strcmp(argv[i], "--frames") == 0) {
            frames = strtol(argv[i + 1], NULL, 10);
        }
    }

    /* The document. */
    lf_ui_document *document = NULL;
    if (lf_ui_document_create(LF_UI_DOCUMENT_ABI_VERSION, 0, &document) != LF_UI_OK) {
        fputs("no document\n", stderr);
        return 1;
    }
    char text[256];
    uint32_t text_length = 0;
    lf_ui_op ops[] = {
        box(-1, 480, 320, 16, 1, 0x1e2430ffu, LF_UI_ROLE_DIALOG, "Settings", text, &text_length),
        box(0, 448, 36, 8, 0, 0x2c3444ffu, LF_UI_ROLE_HEADING, "General", text, &text_length),
        box(0, 448, 160, 12, 1, 0x262d3affu, LF_UI_ROLE_GROUP, "Options", text, &text_length),
        box(2, 200, 28, 4, 0, 0x3a4458ffu, LF_UI_ROLE_SWITCH, "Dark theme", text, &text_length),
        box(2, 200, 28, 4, 0, 0x3a4458ffu, LF_UI_ROLE_SLIDER, "Volume", text, &text_length),
        box(0, 0, 0, 0, 0, 0x00000000u, LF_UI_ROLE_GROUP, "Actions", text, &text_length),
        box(5, 96, 32, 0, 0, 0x4a5266ffu, LF_UI_ROLE_BUTTON, "Cancel", text, &text_length),
        box(5, 96, 32, 0, 0, 0x2f7d4fffu, LF_UI_ROLE_BUTTON, "Apply", text, &text_length),
    };
    const uint32_t count = sizeof ops / sizeof ops[0];
    ops[5].style.column_gap = points(8);
    lf_ui_node_id ids[sizeof ops / sizeof ops[0]];
    lf_ui_scene_command commands[64];
    lf_ui_batch_result result;
    if (lf_ui_document_apply(document, 0, ops, count, (const uint8_t *)text, text_length, ids, count, commands, 64,
                             NULL, NULL, &result) != LF_UI_OK) {
        fputs("the document refused its nodes\n", stderr);
        lf_ui_document_destroy(document);
        return 1;
    }

    /* The inspector's endpoint for it. */
    lfh_inspect_options options = {
        .size = sizeof(lfh_inspect_options),
        .flags = froglight ? LFH_INSPECT_OPEN_WINDOW : 0,
        .port = port,
        .host = "inspect_embed",
        .title = "Settings",
        .froglight = froglight,
    };
    lfh_inspector *inspector = NULL;
    uint32_t status = lfh_inspect_start(LFH_ABI_VERSION, &options, &inspector);
    if (status != LFH_OK) {
        fprintf(stderr, "the inspector did not start (%u)\n", status);
        lf_ui_document_destroy(document);
        return 1;
    }
    char url[256], window_url[256], info[1024];
    uint32_t length = 0;
    lfh_inspect_url(inspector, url, sizeof url, &length);
    lfh_inspect_window_url(inspector, window_url, sizeof window_url, &length);
    if (lfh_inspect_info_file(inspector, info, sizeof info, &length) != LFH_OK) {
        info[0] = 0;
    }
    printf("url %s\nwindow %s\nagent.json %s\n", url, window_url, info);
    fflush(stdout);

    /* The frames: the document at (40, 40), its own size, one point a pixel. */
    signal(SIGINT, on_interrupt);
    uint32_t drawn = 0;
    for (long frame = 0; !stopping && frame != frames; frame++) {
        lfh_inspect_overlay overlay = { .size = sizeof(lfh_inspect_overlay), .x = 40, .y = 40, .width = 480,
                                        .height = 320, .zoom = 1, .scale = 1, .frame_ms = 16 };
        if (lfh_inspect_frame(inspector, NULL, (struct lf_ui_document *)document, &overlay) != LFH_OK) {
            break;
        }
        /* Here a host draws overlay.items[0 .. item_count) over its document. */
        if (overlay.item_count != drawn) {
            drawn = overlay.item_count;
            printf("overlay: %u items, %u agents%s\n", drawn, overlay.agents,
                   (overlay.flags & LFH_INSPECT_WINDOW) ? ", window open" : "");
            fflush(stdout);
        }
        struct timespec pause = { .tv_sec = 0, .tv_nsec = 16 * 1000000L };
        nanosleep(&pause, NULL);
    }
    lfh_inspect_stop(inspector);
    lf_ui_document_destroy(document);
    return 0;
}
