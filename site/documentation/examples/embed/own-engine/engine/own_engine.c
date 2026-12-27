/* own_engine.c <site> [picture.ppm]: a page over a scene, in an engine that draws in its own memory. No window, no
 * graphics interface: `scene`, `input`, `blend` and `show` are the engine's. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "lilyframe_embed.h"

enum { WIDTH = 480, HEIGHT = 400, FRAMES = 120 };
static uint8_t screen[HEIGHT][WIDTH][4], page[HEIGHT][WIDTH][4]; /* B, G, R, A */

static void must(uint32_t status) {
    char why[512];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "lilyframe: %s\n", why);
    exit(1);
}

/* The engine's own picture: something that moves. */
static void scene(int frame) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = screen[y][x];
            p[0] = (uint8_t)(x + frame), p[1] = (uint8_t)(y / 2), p[2] = 40, p[3] = 255;
        }
}

/* The engine's input. The pointer is the page's where the page has something, the scene's elsewhere. */
static void input(lfe_view view, int frame) {
    float x = 100, y = 130;
    uint32_t alpha = 0;
    if (frame != 60) return;
    must(lfe_view_alpha_at(view, x, y, &alpha));
    if (alpha == 0) { must(lfe_view_pointer(view, LFE_POINTER_LEAVE, x, y, 0, 0)); return; }
    must(lfe_view_pointer(view, LFE_POINTER_MOVE, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_DOWN, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_UP, x, y, LFE_BUTTON_LEFT, 0));
}

/* The page over the scene: its colours are multiplied by its alpha already. */
static void blend(void) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++)
            for (int c = 0; c < 3; c++)
                screen[y][x][c] = (uint8_t)(page[y][x][c] + screen[y][x][c] * (255 - page[y][x][3]) / 255);
}

static void show(const char *path) {
    FILE *file = fopen(path, "wb");
    if (!file) return;
    fprintf(file, "P6 %d %d 255\n", WIDTH, HEIGHT);
    for (int i = 0; i < WIDTH * HEIGHT; i++) {
        const uint8_t *p = &screen[0][0][0] + i * 4;
        fputc(p[2], file), fputc(p[1], file), fputc(p[0], file);
    }
    fclose(file);
}

int main(int argc, char **argv) {
    if (argc < 2 || lfe_abi_version() != LFE_ABI_VERSION) return 2;       /* 1. the library is the header's */

    lfe_view_options options = { .size = sizeof options };                        /* 2. a view, transparent */
    options.flags = LFE_VIEW_TRANSPARENT;
    options.width = WIDTH, options.height = HEIGHT, options.scale = 1;
    options.format = LFE_FORMAT_BGRA;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_load_folder(view, argv[1], "index.html"));              /* 3. its page: this folder and nothing above */
    must(lfe_view_focus(view, 1));

    lfe_frame picture = { .size = sizeof picture };
    for (int frame = 0; frame < FRAMES; frame++) {
        scene(frame);
        input(view, frame);                                               /* 4. the mouse, the keys, the text */
        must(lfe_view_update(view, NULL));                                /* 5. the page's turn, on this thread */

        lfe_event event = { .size = sizeof event };                               /* 6. what the page says */
        char text[4096];
        uint32_t status;
        while ((status = lfe_view_poll(view, &event, text, sizeof text)) == LFE_OK) {
            if (event.kind == LFE_EVENT_MESSAGE) printf("message: %s\n", text);
            if (event.kind == LFE_EVENT_CURSOR) printf("cursor: %s\n", text);
            if (event.kind == LFE_EVENT_LOAD_FAILED) printf("not loaded: %s\n", text);
        }
        must(status);
        if (frame == 30) must(lfe_view_post(view, "{\"host\":\"my engine\"}", 20)); /* 7. what the engine says */

        picture.since = picture.number;                                   /* 8. its picture: only what changed is written */
        status = lfe_view_copy_pixels(view, &picture, page[0][0], sizeof page);
        must(status);
        if (status == LFE_OK)
            for (uint32_t i = 0; i < picture.dirty_count; i++) {
                lfe_rect r = picture.dirty[i];                            /* (glTexSubImage2D, UpdateSubresource... of r) */
                printf("frame %d: %ux%u at %u,%u\n", frame, r.width, r.height, r.x, r.y);
            }
        blend();                                                          /* 9. the page over the scene */
    }
    show(argc > 2 ? argv[2] : "own_engine.ppm");
    must(lfe_view_destroy(view));                                         /* 10. on the thread that updated it */
    return 0;
}
