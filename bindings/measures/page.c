/* page <page> [items [colour]]: what a page costs an application. Opens it, changes one value 300 times, and prints the time to
 * the first picture, the time of a change (the value given to its pixels in memory), of a turn when nothing changes, and the
 * memory the process holds. The page is measured at 300 by 260, scale 2. With the name of its panel's colour, that changes too:
 * all of the panel is drawn again, where a value alone draws what it changed. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "lilyframe_embed.h"
#include "process.h"

enum { WIDTH = 300, HEIGHT = 260, SCALE = 2, TIMES = 300 };
static uint8_t pixels[HEIGHT * SCALE * WIDTH * SCALE * 4];

static void must(uint32_t status) {
    char why[1024];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "page: %s\n", why);
    exit(1);
}

static void price(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)context, (void)name, (void)arguments, (void)length;
    lfe_reply_json(reply, "250", 3);
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    double start = now(), before = footprint();
    lfe_view_options options = { .size = sizeof options, .flags = LFE_VIEW_TRANSPARENT, .scale = SCALE };
    options.width = WIDTH, options.height = HEIGHT;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_open(view, argv[1]));
    if (argc > 2) {
        must(lfe_view_define(view, "price", price, NULL));
        must(lfe_view_set(view, "items", argv[2], (uint32_t)strlen(argv[2])));
    }
    must(lfe_view_wait(view, LFE_WAIT_IDLE, 20000));
    lfe_frame frame = { .size = sizeof frame };
    must(lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels));
    double opened = now() - start;

    static double change[TIMES], still[TIMES];
    uint32_t pictures = 0;
    for (int i = 0; i < TIMES; i++) {
        double from = now(), wake = 0;
        must(lfe_view_set_int(view, "health", i % 100));
        if (argc > 3) must(lfe_view_style(view, argv[3], i % 2 ? "rgba(17, 17, 20, 0.86)" : "rgba(17, 17, 21, 0.86)"));
        change[i] = 0;
        /* Until the page has nothing more to show: the last picture is the change's, whole. */
        for (uint32_t status = LFE_OK; status == LFE_OK || wake >= 0;) {
            must(status = lfe_view_update(view, &wake));
            if (status != LFE_OK) continue;
            frame.since = frame.number;
            must(lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels));
            change[i] = now() - from;
            pictures++;
        }
        from = now();
        must(lfe_view_update(view, NULL));
        still[i] = now() - from;
    }
    printf("%.1f pictures a change, %u by %u pixels drawn, ", (double)pictures / TIMES, frame.dirty[0].width, frame.dirty[0].height);
    report(opened, change, still, TIMES, footprint() - before, footprint());
    must(lfe_view_destroy(view));
    return 0;
}
