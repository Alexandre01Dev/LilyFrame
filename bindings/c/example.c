/*
 * A page in Froglet and MOSS used by a C program, without a window: make example
 *
 *     example <hud.fletx, an absolute path> <picture.bmp>
 */
#include "lilyframe_embed.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "examples/bmp.h"

/* A program with a window would show the sentence and go on. */
static void must(uint32_t status) {
    if (status == LFE_OK || status == LFE_NOTHING) return;
    char why[1024];
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "%s\n", why);
    exit(1);
}

/* What the page may ask of this program: `extern "app" fun price(item: String): Int;` and `extern "app" fun use(item: String);`.
 * The arguments are a JSON array. */
static void price(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)context, (void)name, (void)length;
    must(strcmp(arguments, "[\"Sword\"]") == 0 ? lfe_reply_json(reply, "250", 3) : lfe_reply_json(reply, "12", 2));
}

static void use(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)name, (void)length, (void)reply;
    printf("the player uses %s\n", arguments);
    ++*(int *)context;
}

int main(int argc, char **argv) {
    if (argc != 3) return fprintf(stderr, "usage: %s <hud.fletx, an absolute path> <picture.bmp>\n", argv[0]), 2;
    lfe_view_options options = {.size = sizeof options, .width = 292, .height = 170, .scale = 2};
    lfe_view hud;
    int used = 0;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &hud));
    must(lfe_view_open(hud, argv[1]));
    must(lfe_view_define(hud, "price", price, NULL));
    must(lfe_view_define(hud, "use", use, &used));

    /* What this program gives the page: a whole number, and a list of records in JSON. */
    const char *items = "[{\"name\": \"Sword\", \"count\": 1, \"rank\": \"epic\"}, {\"name\": \"Potion\", \"count\": 5, \"rank\": \"common\"}]";
    must(lfe_view_set_int(hud, "health", 25));
    must(lfe_view_set(hud, "items", items, (uint32_t)strlen(items)));
    must(lfe_view_wait(hud, LFE_WAIT_IDLE, 60000)); /* (With a window: lfe_view_update at each frame.) */

    /* A click on the first slot, as a window would pass it on. */
    must(lfe_view_pointer(hud, LFE_POINTER_DOWN, 40, 80, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(hud, LFE_POINTER_UP, 40, 80, LFE_BUTTON_LEFT, 0));

    /* A function of the page's, and the value it changed. */
    char answer[32];
    int64_t health;
    uint32_t call;
    must(lfe_view_call(hud, "heal", "[50]", 4, &call));
    must(lfe_view_result(hud, call, 10000, answer, sizeof answer, NULL));
    must(lfe_view_get_int(hud, "health", &health));
    printf("heal gives %s, health is %d, %d item used\n", answer, (int)health, used);

    /* The picture: how large it is, then its pixels. */
    must(lfe_view_style(hud, "color.accent", "#2f9e44"));
    must(lfe_view_wait(hud, LFE_WAIT_IDLE, 60000));
    lfe_frame frame = {.size = sizeof frame};
    lfe_view_copy_pixels(hud, &frame, NULL, 0);
    uint64_t size = (uint64_t)frame.stride * frame.height;
    uint8_t *pixels = malloc(size);
    if (!pixels) return 1;
    must(lfe_view_copy_pixels(hud, &frame, pixels, size));
    int kept = save_bmp(argv[2], pixels, frame.width, frame.height);

    free(pixels);
    must(lfe_view_destroy(hud));
    return !kept;
}
