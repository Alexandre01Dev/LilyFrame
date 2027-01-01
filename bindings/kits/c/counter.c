/* A page with a button that calls this program. No window here: the program presses the button itself, then keeps the picture. */
#include "lilyframe_embed.h"

#include <stdio.h>
#include <stdlib.h>

#include "bmp.h"

static lfe_view page;
static int count;

static void must(uint32_t status) {
    char why[1024];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "%s\n", why);
    exit(1);
}

/* What <button data-call="add"> calls. */
static void add(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)context, (void)name, (void)arguments, (void)length, (void)reply;
    must(lfe_view_set_int(page, "count", ++count));
    printf("the page called add: %d\n", count);
}

int main(void) {
    char *file = realpath("counter.html", NULL); /* (an absolute path) */
    lfe_view_options options = {.size = sizeof options, .width = 320, .height = 220, .scale = 2};
    if (!file) return perror("counter.html"), 1;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &page));
    must(lfe_view_open(page, file));
    must(lfe_view_define(page, "add", add, NULL));
    must(lfe_view_wait(page, LFE_WAIT_IDLE, 10000)); /* (with a window: lfe_view_update at each of its frames) */

    for (int i = 0; i < 3; i++) { /* what a window passes on when the user presses the button */
        must(lfe_view_pointer(page, LFE_POINTER_DOWN, 160, 150, LFE_BUTTON_LEFT, 0));
        must(lfe_view_pointer(page, LFE_POINTER_UP, 160, 150, LFE_BUTTON_LEFT, 0));
        must(lfe_view_wait(page, LFE_WAIT_IDLE, 10000));
    }

    lfe_frame frame = {.size = sizeof frame};
    lfe_view_copy_pixels(page, &frame, NULL, 0); /* how large the picture is, then its pixels: B, G, R, A */
    uint8_t *pixels = malloc((size_t)frame.stride * frame.height);
    if (!pixels) return 1;
    must(lfe_view_copy_pixels(page, &frame, pixels, (uint64_t)frame.stride * frame.height));
    int kept = save_bmp("counter.bmp", pixels, frame.width, frame.height);
    free(pixels), free(file);
    must(lfe_view_destroy(page));
    return !kept;
}
