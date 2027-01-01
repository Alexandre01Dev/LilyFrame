/* embed <page.html> <seconds>: the page in an application that embeds LilyFrame, asked for each of its pictures. It prints nothing and
 * ends by itself; grow.py reads what it holds from outside. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#ifdef _WIN32
#include <windows.h>
#define pause_ms(ms) Sleep(ms)
#else
#include <unistd.h>
#define pause_ms(ms) usleep((ms) * 1000)
#endif
#include "lilyframe_embed.h"

enum { WIDTH = 1200, HEIGHT = 720 };
static uint8_t pixels[HEIGHT * WIDTH * 4];

static void must(uint32_t status) {
    char why[1024];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "embed: %s\n", why);
    exit(1);
}

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    lfe_view_options options = { .size = sizeof options, .scale = 1 };
    options.width = WIDTH, options.height = HEIGHT;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_open(view, argv[1]));
    lfe_frame frame = { .size = sizeof frame };
    for (time_t end = time(NULL) + atoi(argv[2]); time(NULL) < end; pause_ms(4)) {
        uint32_t status = lfe_view_update(view, NULL);
        must(status);
        if (status != LFE_OK) continue;
        frame.since = frame.number;
        must(lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels));
    }
    must(lfe_view_destroy(view));
    return 0;
}
