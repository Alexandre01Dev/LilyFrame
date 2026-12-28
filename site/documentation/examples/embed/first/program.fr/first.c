/* first <page> <image.bmp> : dessine une page dans un fichier */
#include <stdio.h>
#include <stdlib.h>
#include "lilyframe_embed.h"

static void must(uint32_t status) {
    char why[1024];
    if (status == LFE_OK) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "%s: %s\n", lfe_status_text(status), why);
    exit(1);
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    lfe_view_options options = {sizeof options};
    options.width = 360, options.height = 180, options.scale = 2;

    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_open(view, argv[1]));
    must(lfe_view_wait(view, LFE_WAIT_IDLE, 60000));

    static uint8_t pixels[720 * 360 * 4];
    lfe_frame frame = {sizeof frame};
    must(lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels));

    /* Un fichier BMP : son en-tête, puis les pixels tels quels. */
    uint32_t bytes = frame.stride * frame.height, head[13] = {
        54 + bytes, 0, 54, 40, frame.width, 0u - frame.height,
        1 | 32 << 16, 0, bytes};
    FILE *file = fopen(argv[2], "wb");
    if (!file) return 1;
    fwrite("BM", 1, 2, file);
    fwrite(head, 4, 13, file);
    fwrite(pixels, 1, bytes, file);
    fclose(file);

    must(lfe_view_destroy(view));
    return 0;
}
