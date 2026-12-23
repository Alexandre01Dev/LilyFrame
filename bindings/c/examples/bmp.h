/* Keeps a picture (B, G, R, A, its top row first) in a .bmp file: what the examples need to show without a window. C and C++. */
#include <stdint.h>
#include <stdio.h>

static int save_bmp(const char *path, const uint8_t *pixels, uint32_t width, uint32_t height) {
    uint32_t size = width * height * 4;
    /* Its size, where the pixels start, and theirs: a negative height says that the top row is the first. */
    const uint32_t numbers[] = {54 + size, 0, 54, 40, width, 0u - height, 1 | 32u << 16, 0, size, 0, 0, 0, 0};
    uint8_t header[54] = {'B', 'M'};
    for (int i = 0; i < 52; i++) header[2 + i] = (uint8_t)(numbers[i / 4] >> 8 * (i % 4));
    FILE *file = fopen(path, "wb");
    int kept = file && fwrite(header, sizeof header, 1, file) == 1 && fwrite(pixels, size, 1, file) == 1;
    if (file && fclose(file) != 0) kept = 0;
    if (kept) printf("%s: %u by %u pixels\n", path, width, height);
    else perror(path);
    return kept;
}
