/* show <page> <picture.bmp>: the lift, shown by a page */
#include <stdio.h>
#include <stdlib.h>
#include "lilyframe_embed.h"

/* The lift. It knows nothing of screens. */
typedef struct { int floor, wanted; } lift_state;

static void lift_step(lift_state *lift) {
    if (lift->floor < lift->wanted) lift->floor++;
    else if (lift->floor > lift->wanted) lift->floor--;
}

/* The page calls "go". Its arguments are a text: [3] */
static void go(void *context, const char *name,
    const char *arguments, uint32_t length, lfe_reply *reply) {
    lift_state *lift = context;
    lift->wanted = atoi(arguments + 1);
}

static void must(uint32_t status) {
    char why[1024];
    if (status == LFE_OK) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "%s: %s\n", lfe_status_text(status), why);
    exit(1);
}

static void save(lfe_view view, const char *path) {
    static uint8_t pixels[640 * 1000 * 4];
    lfe_frame frame = {sizeof frame};
    must(lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels));
    uint32_t bytes = frame.stride * frame.height, head[13] = {
        54 + bytes, 0, 54, 40, frame.width, 0u - frame.height,
        1 | 32 << 16, 0, bytes};
    FILE *file = fopen(path, "wb");
    if (!file) exit(1);
    fwrite("BM", 1, 2, file);
    fwrite(head, 4, 13, file);
    fwrite(pixels, 1, bytes, file);
    fclose(file);
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    lfe_view_options options = {sizeof options};
    options.width = 320, options.height = 500, options.scale = 2;

    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_open(view, argv[1]));

    lift_state lift = {0, 0};
    must(lfe_view_define(view, "go", go, &lift));
    must(lfe_view_set_int(view, "floor", lift.floor));
    must(lfe_view_wait(view, LFE_WAIT_IDLE, 60000));

    /* No window here: the program presses button 3 itself. */
    lfe_view_pointer(view, LFE_POINTER_DOWN, 261, 250, 0, 0);
    lfe_view_pointer(view, LFE_POINTER_UP, 261, 250, 0, 0);
    do {
        must(lfe_view_wait(view, LFE_WAIT_IDLE, 60000));
        lift_step(&lift);
        printf("floor %d\n", lift.floor);
        must(lfe_view_set_int(view, "floor", lift.floor));
    } while (lift.floor != lift.wanted);
    must(lfe_view_wait(view, LFE_WAIT_IDLE, 60000));

    save(view, argv[2]);
    must(lfe_view_destroy(view));
    return 0;
}
