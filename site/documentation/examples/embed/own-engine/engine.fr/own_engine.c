/* own_engine.c <site> [image.ppm] : une page sur une scène, dans un moteur qui dessine en mémoire. Ni fenêtre,
 * ni interface graphique : `scene`, `input`, `blend` et `show` sont ceux du moteur. */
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

/* L'image du moteur : quelque chose qui bouge. */
static void scene(int frame) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = screen[y][x];
            p[0] = (uint8_t)(x + frame), p[1] = (uint8_t)(y / 2), p[2] = 40, p[3] = 255;
        }
}

/* La saisie du moteur. Le pointeur est à la page là où elle a quelque chose, à la scène ailleurs. */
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

/* La page sur la scène : ses couleurs sont déjà multipliées par son alpha. */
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
    if (argc < 2 || lfe_abi_version() != LFE_ABI_VERSION) return 2;       /* 1. la bibliothèque est celle de l'en-tête */

    lfe_view_options options = { .size = sizeof options };                        /* 2. une vue, transparente */
    options.flags = LFE_VIEW_TRANSPARENT;
    options.width = WIDTH, options.height = HEIGHT, options.scale = 1;
    options.format = LFE_FORMAT_BGRA;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_load_folder(view, argv[1], "index.html"));              /* 3. sa page : ce dossier, rien au-dessus */
    must(lfe_view_focus(view, 1));

    lfe_frame picture = { .size = sizeof picture };
    for (int frame = 0; frame < FRAMES; frame++) {
        scene(frame);
        input(view, frame);                                               /* 4. la souris, les touches, le texte */
        must(lfe_view_update(view, NULL));                                /* 5. le tour de la page, sur ce fil */

        lfe_event event = { .size = sizeof event };                               /* 6. ce que la page dit */
        char text[4096];
        uint32_t status;
        while ((status = lfe_view_poll(view, &event, text, sizeof text)) == LFE_OK) {
            if (event.kind == LFE_EVENT_MESSAGE) printf("message: %s\n", text);
            if (event.kind == LFE_EVENT_CURSOR) printf("cursor: %s\n", text);
            if (event.kind == LFE_EVENT_LOAD_FAILED) printf("not loaded: %s\n", text);
        }
        must(status);
        if (frame == 30) must(lfe_view_post(view, "{\"host\":\"mon moteur\"}", 21)); /* 7. ce que dit le moteur */

        picture.since = picture.number;                                   /* 8. son image : seul le changement est écrit */
        status = lfe_view_copy_pixels(view, &picture, page[0][0], sizeof page);
        must(status);
        if (status == LFE_OK)
            for (uint32_t i = 0; i < picture.dirty_count; i++) {
                lfe_rect r = picture.dirty[i];                            /* (glTexSubImage2D, UpdateSubresource... de r) */
                printf("frame %d: %ux%u at %u,%u\n", frame, r.width, r.height, r.x, r.y);
            }
        blend();                                                          /* 9. la page sur la scène */
    }
    show(argc > 2 ? argv[2] : "own_engine.ppm");
    must(lfe_view_destroy(view));                                         /* 10. sur le fil qui l'a fait tourner */
    return 0;
}
