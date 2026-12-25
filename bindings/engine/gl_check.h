/*
 * gl --check: the engine of gl.c, with a framebuffer in place of the window and a script in place of the user. Events go where
 * the loop sends them, and frames through frame(), as the real ones. Included by gl.c. In the environment, NO_FROG=1: the page
 * in Froglet is not checked, only the input of menu.html.
 */
#ifndef _WIN32
#include "../c/check_site.h"
#endif

static int failures;
static bool expect(bool right, const char *what) {
    printf("%s  %s\n", right ? "ok    " : "FAILED", what);
    failures += !right;
    return right;
}

static void screen_of(int width, int height, float scale) {
    static GLuint framebuffer, buffer;
    if (!framebuffer) {
        gl.GenFramebuffers(1, &framebuffer);
        gl.GenRenderbuffers(1, &buffer);
    }
    gl.BindFramebuffer(GL_FRAMEBUFFER, framebuffer);
    gl.BindRenderbuffer(GL_RENDERBUFFER, buffer);
    gl.RenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, width, height);
    gl.FramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, buffer);
    expect(gl.CheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE, "a framebuffer to draw in");
    screen.target = framebuffer;
    resized(width, height, scale, scale);
}

/* Until the page has answered all it was given, and a frame that shows it. */
static void settle(void) {
    LFE(view_wait(hud.view, LFE_WAIT_IDLE, 20000));
    frame(0);
}

static void event(const SDL_Event *e) {
    if (!sdl_page_event(&hud, e)) on_event(e);
}

/* The left button or the pointer (type) at a point given in the page's CSS pixels, as SDL would tell it. */
static void act(Uint32 type, float x, float y) {
    static float last_x, last_y;
    x = (x * hud.scale + hud.left) / hud.density;
    y = (y * hud.scale + hud.top) / hud.density;
    SDL_Event e = {.type = type};
    if (type == SDL_EVENT_MOUSE_MOTION) {
        e.motion.x = x;
        e.motion.y = y;
        e.motion.xrel = x - last_x;
        e.motion.yrel = y - last_y;
    } else {
        e.button.x = x;
        e.button.y = y;
        e.button.button = SDL_BUTTON_LEFT;
        e.button.down = type == SDL_EVENT_MOUSE_BUTTON_DOWN;
    }
    last_x = x;
    last_y = y;
    event(&e);
}

static void click(float x, float y) {
    act(SDL_EVENT_MOUSE_MOTION, x, y);
    act(SDL_EVENT_MOUSE_BUTTON_DOWN, x, y);
    act(SDL_EVENT_MOUSE_BUTTON_UP, x, y);
    settle();
}

/* A key down, its text behind it, and up. */
static void press(SDL_Scancode at, SDL_Keycode name, const char *text) {
    SDL_Event e = {.type = SDL_EVENT_KEY_DOWN}, typed = {.type = SDL_EVENT_TEXT_INPUT};
    e.key.scancode = at;
    e.key.key = name;
    e.key.down = true;
    event(&e);
    typed.text.text = text;
    if (text) event(&typed);
    e.type = SDL_EVENT_KEY_UP;
    e.key.down = false;
    event(&e);
}

static uint8_t *read_back(void) {
    uint8_t *pixels = SDL_malloc((size_t)screen.width * (size_t)screen.height * 4);
    if (pixels) gl.ReadPixels(0, 0, screen.width, screen.height, GL_BGRA, GL_UNSIGNED_BYTE, pixels);
    return pixels;
}

/* A pixel of the last frame, at a point in the page's CSS pixels. */
static bool colour_is(float x, float y, uint32_t rgb) {
    uint8_t p[4] = {0};
    gl.ReadPixels((int)(hud.left + x * hud.scale), screen.height - 1 - (int)(hud.top + y * hud.scale), 1, 1, GL_BGRA, GL_UNSIGNED_BYTE, p);
    return SDL_abs(p[2] - (int)(rgb >> 16)) <= 2 && SDL_abs(p[1] - (int)(rgb >> 8 & 255)) <= 2 && SDL_abs(p[0] - (int)(rgb & 255)) <= 2;
}

/* Every pixel of the frame is page + scene * (1 - alpha), from the page's own picture and the scene drawn alone. */
static void check_drawing(void) {
    uint32_t pitch = (uint32_t)picture.width * 4;
    uint8_t *page = SDL_malloc((size_t)pitch * (size_t)picture.height);
    lfe_frame f = {.size = sizeof f};
    LFE(view_copy_pixels(hud.view, &f, page, (uint64_t)pitch * (uint64_t)picture.height));
    expect(f.number == picture.number && f.width == (uint32_t)picture.width, "the texture holds the page's last picture");
    draw_scene();
    uint8_t *scene = read_back();
    draw_hud();
    uint8_t *both = read_back();
    int worst = 0, left = (int)hud.left, top = (int)hud.top;
    for (int y = 0; y < screen.height; y++) {
        const uint8_t *s = scene + (size_t)(screen.height - 1 - y) * (size_t)screen.width * 4, *b = both + (s - scene);
        for (int x = 0; x < screen.width; x++) {
            const bool inside = x >= left && x < left + picture.width && y >= top && y < top + picture.height;
            const uint8_t none[4] = {0}, *p = inside ? page + (size_t)(y - top) * pitch + (size_t)(x - left) * 4 : none;
            for (int c = 0; c < 3; c++) {
                int wanted = p[c] + (s[x * 4 + c] * (255 - p[3]) + 127) / 255;
                worst = SDL_max(worst, SDL_abs(wanted - b[x * 4 + c]));
            }
        }
    }
    printf("        worst difference %d of 255\n", worst);
    expect(worst <= 1, "every pixel is page + scene * (1 - alpha)");
    SDL_free(page);
    SDL_free(scene);
    SDL_free(both);
}

static void time_calls(void) {
    enum { CALLS = 1000, FILLS = 50 };
    int drawn = 0;
    Uint64 start = SDL_GetPerformanceCounter();
    for (int i = 0; i < CALLS; i++) drawn += lfe.view_update(hud.view, NULL) == LFE_OK;
    double update = (double)(SDL_GetPerformanceCounter() - start);
    fill_texture();
    start = SDL_GetPerformanceCounter();
    for (int i = 0; i < CALLS; i++) fill_texture();
    double nothing = (double)(SDL_GetPerformanceCounter() - start);
    gl.Finish();
    start = SDL_GetPerformanceCounter();
    for (int i = 0; i < FILLS; i++) {
        picture.number = 0;
        fill_texture();
        gl.Finish();
    }
    double whole = (double)(SDL_GetPerformanceCounter() - start), us = 1e6 / (double)SDL_GetPerformanceFrequency();
    printf("        lfe_view_update, nothing changes: %.2f us (%d pictures in %d calls)\n", update * us / CALLS, drawn, CALLS);
    printf("        lfe_view_fill: %.2f us when nothing is new, %.0f us for all of %d by %d pixels, glFinish included\n",
           nothing * us / CALLS, whole * us / FILLS, picture.width, picture.height);
}

static void no_gl_error(const char *when) {
    GLenum e = gl.GetError();
    char what[128];
    SDL_snprintf(what, sizeof what, "no OpenGL error (%#x), %s", e, when);
    expect(e == GL_NO_ERROR, what);
}

static bool save(const char *file) {
    uint8_t *pixels = read_back();
    SDL_Surface *s = SDL_CreateSurfaceFrom(screen.width, screen.height, SDL_PIXELFORMAT_XRGB8888, pixels, screen.width * 4);
    bool saved = s && SDL_FlipSurface(s, SDL_FLIP_VERTICAL) && SDL_SaveBMP(s, file);
    SDL_DestroySurface(s);
    SDL_free(pixels);
    return saved;
}

static int64_t health_shown(void) {
    int64_t health = -1;
    LFE(view_get_int(hud.view, "health", &health));
    return health;
}

/* Frames until the bar has this colour, ten seconds at most: a saved file is seen after a moment. */
static bool bar_becomes(uint32_t rgb) {
    for (int i = 0; i < 1000 && !colour_is(20, 49, rgb); i++) {
        frame(0.001f);
        SDL_Delay(10);
    }
    return colour_is(20, 49, rgb);
}

static bool save_styles(const char *pages, const char *from, const char *to) {
    char path[4096], after[8192];
    SDL_snprintf(path, sizeof path, "%s/hud.moss", pages);
    char *styles = SDL_LoadFile(path, NULL), *at = styles ? SDL_strstr(styles, from) : NULL;
    if (!at) return false;
    int length = SDL_snprintf(after, sizeof after, "%.*s%s%s", (int)(at - styles), styles, to, at + SDL_strlen(from));
    SDL_free(styles);
    return SDL_SaveFile(path, after, (size_t)length);
}

static void check_hud(const char *pages, const char *capture) {
    if (!expect(lfe.view_wait(hud.view, LFE_WAIT_LOADED, 60000) == LFE_OK, "hud.fletx is built and loaded")) {
        frame(0);
        return;
    }
    settle();
    expect(picture.width == HUD_WIDTH && picture.height == HUD_HEIGHT, "a picture of the size asked for");
    expect(health_shown() == 40 && colour_is(20, 49, 0x2dd4bf), "the game's health, and its colour on the bar");
    check_drawing();

    click(40, 80);
    expect(game.health == 60 && game.bag[0].count == 2, "a click on the first slot uses a potion");
    expect(health_shown() == 60, "the page shows it");
    expect(hud.cursor != NULL, "the pointer has another look over a slot");
    float before = game.life;
    for (int i = 0; i < 60; i++) frame(1 / 60.0f);
    expect(game.life > before + 0.1f, "and the scene follows");

    float turned = gem.y;
    act(SDL_EVENT_MOUSE_BUTTON_DOWN, 100, 20);
    act(SDL_EVENT_MOUSE_MOTION, 500, 300);
    act(SDL_EVENT_MOUSE_BUTTON_UP, 500, 300);
    expect(gem.y == turned && !gem.held && !hud.held, "a press on the page keeps the pointer: the gem is not dragged");
    /* Beside the page, then inside its rectangle, below its panel, where it has nothing. */
    const float scene[2][2] = {{500, 130}, {100, 280}};
    for (int i = 0; i < 2; i++) {
        turned = gem.y;
        act(SDL_EVENT_MOUSE_MOTION, scene[i][0], scene[i][1]);
        act(SDL_EVENT_MOUSE_BUTTON_DOWN, scene[i][0], scene[i][1]);
        expect(gem.held && !hud.held && !hud.hovered && !hud.keyboard,
               i ? "a press through the page is the scene's" : "a press beside the page is the scene's");
        act(SDL_EVENT_MOUSE_MOTION, 40, 80);
        act(SDL_EVENT_MOUSE_BUTTON_UP, 40, 80);
        settle();
        expect(gem.y != turned && game.bag[0].count == 2, "the gem is dragged, over a slot too, which hears nothing of it");
    }

    /* The third slot, until there is none: the health is low, and the bar takes hud.moss's colour for it. */
    click(40, 156);
    click(40, 156);
    char items[512];
    LFE(view_get(hud.view, "items", items, sizeof items, NULL));
    expect(game.health == 5 && health_shown() == 5 && !SDL_strstr(items, "Poison"), "the last poison goes from the list");
    expect(colour_is(20, 49, 0xf5a524), "a low health has the page's own colour");

    /* A saved file. */
    expect(save_styles(pages, "#f5a524", "#ff00ff"), "hud.moss is changed");
    expect(bar_becomes(0xff00ff) && health_shown() == 5, "a saved style shows at once, with the game's values");
    expect(save_styles(pages, "#ff00ff", "#f5a524") && bar_becomes(0xf5a524), "and again");
    click(40, 118);
    expect(game.health == 65 && colour_is(20, 49, 0x2dd4bf), "and with the game's colour");
    time_calls();
    no_gl_error("at scale 1");

    game.bag[0].count = 3;
    game.bag[1].count = 1;
    game.bag[2].count = 2;
    game_show(hud.view);
    screen_of(1920, 1200, 2);
    settle();
    for (int i = 0; i < 75; i++) frame(1 / 60.0f);
    gem.x = 0.15f;
    gem.y = 0.35f;
    game.wave = 0.45f;
    frame(0);
    expect(picture.width == 2 * HUD_WIDTH && picture.height == 2 * HUD_HEIGHT, "scale 2: a picture twice as large");
    if (capture) expect(save(capture), capture);
    check_drawing();
    time_calls();
    no_gl_error("at scale 2");
}

static bool name_is(const char *wanted) {
    char name[64] = "";
    settle();
    LFE(view_get_text(hud.view, "name", name, sizeof name, NULL));
    return SDL_strcmp(name, wanted) == 0;
}

/* The keys and the text need a field: the settings of menu.html, in the same view. */
static void check_menu(const char *pages) {
    char path[4096];
    SDL_snprintf(path, sizeof path, "%s/menu.html", pages);
    screen_of(960, 600, 1);
    LFE(view_open(hud.view, path));
    settle();
    check_drawing();
    int64_t volume = 0;
    click(260, 118);
    LFE(view_get_int(hud.view, "volume", &volume));
    expect(volume == 60, "a page in HTML is there, and used");

    click(188, 73);
    expect(hud.keyboard && hud.caret && SDL_TextInputActive(window), "a field is being typed in");
    SDL_Event e = {.type = SDL_EVENT_TEXT_INPUT};
    e.text.text = "Zo\xc3\xa9";
    event(&e);
    expect(name_is("Zo\xc3\xa9"), "text without a key");
    press(SDL_SCANCODE_BACKSPACE, SDLK_BACKSPACE, NULL);
    expect(name_is("Zo"), "a key that types nothing");
    press(SDL_SCANCODE_E, SDLK_E, "e");
    expect(name_is("Zoe"), "a key and its text");
    e = (SDL_Event){.type = SDL_EVENT_TEXT_EDITING};
    e.edit.text = "\xe3\x81\xab\xe3\x81\xbb";
    e.edit.start = 1;
    e.edit.length = 1;
    event(&e);
    e = (SDL_Event){.type = SDL_EVENT_TEXT_INPUT};
    e.text.text = "\xe6\x97\xa5\xe6\x9c\xac";
    event(&e);
    expect(name_is("Zoe\xe6\x97\xa5\xe6\x9c\xac"), "text composed by an input method");
    act(SDL_EVENT_MOUSE_BUTTON_DOWN, 500, 300);
    act(SDL_EVENT_MOUSE_BUTTON_UP, 500, 300);
    expect(!hud.keyboard && !SDL_TextInputActive(window), "a press on the scene takes the keyboard back");

    /* The page higher than its view: only a turn of the wheel towards its end changes what it shows. */
    LFE(view_resize(hud.view, HUD_WIDTH, 100, 1));
    settle();
    expect(picture.height == 100, "another size, another picture");
    uint64_t before = picture.number;
    e = (SDL_Event){.type = SDL_EVENT_MOUSE_WHEEL};
    e.wheel.mouse_x = hud.left + 100;
    e.wheel.mouse_y = hud.top + 50;
    e.wheel.y = -1;
    event(&e);
    settle();
    expect(picture.number > before, "the wheel scrolls the page");
    no_gl_error("with a page in HTML");
}

#ifndef _WIN32
/* A page of the web in the hud's place, as --page opens one: this program's own server has it. Then a page of the program's in
 * the same view. */
static void check_site(const char *pages, const char *capture) {
    const char *address = site_open();
    lfe_machine machine = {.size = sizeof machine};
    LFE(machine_info(&machine));
    picture.number = 0;
    if (!open_hud(pages, address)) {
        char why[1024];
        lfe.last_error(why, sizeof why, NULL);
        expect(!machine.web, "only a library without pages of the web refuses one");
        printf("        a page of the web: not checked, %s\n", why);
        LFE(view_destroy(hud.view));
        sdl_page_forget(&hud);
        return;
    }
    screen_of(960, 600, 1);
    expect(lfe.view_wait(hud.view, LFE_WAIT_LOADED, 60000) == LFE_OK && machine.web, "a page of the web is there");
    settle();
    const char *title = SDL_GetWindowTitle(window);
    expect(SDL_strncmp(title, "http", 4) == 0 && SDL_strcmp(title + 4, address + 4) == 0, "the window has its address");
    expect(colour_is(300, 300, 0xc80000), "its colour");
    check_drawing();
    if (capture) {
        char file[4096];
        SDL_snprintf(file, sizeof file, "%.*s-site.bmp", (int)SDL_strlen(capture) - 4, capture);
        expect(save(file), file);
    }
    click(300, 300);
    expect(colour_is(300, 300, 0x00c800), "it answers a click");
    for (int i = 0; i < 1000 && !site_was_asked("/clicked"); i++) {
        frame(0);
        SDL_Delay(10);
    }
    expect(site_was_asked("/clicked") && !site_was_asked("/given"), "nothing of the program's is there for it");

    char path[4096];
    int64_t volume = 0;
    SDL_snprintf(path, sizeof path, "%s/menu.html", pages);
    LFE(view_open(hud.view, path));
    settle();
    LFE(view_get_int(hud.view, "volume", &volume));
    expect(volume == 50 && !colour_is(300, 300, 0x00c800), "a page of the program's after it");
    expect(SDL_strcmp(SDL_GetWindowTitle(window), TITLE) == 0, "and the window has its own title again");
    LFE(view_open(hud.view, "http://127.0.0.1:1/"));
    expect(lfe.view_wait(hud.view, LFE_WAIT_LOADED, 60000) == LFE_LOAD_FAILED, "an address that cannot be shown is told");
    frame(0);
    LFE(view_destroy(hud.view));
    sdl_page_forget(&hud);
    no_gl_error("with a page of the web");
}
#endif

static int check(const char *pages, const char *capture) {
    screen_of(960, 600, 1);
    if (SDL_getenv("NO_FROG")) printf("        hud.fletx: not checked, no frog here ($LILYFRAME_FROG, or on the PATH)\n");
    else check_hud(pages, capture);
    check_menu(pages);

    LFE(view_load_folder(hud.view, "/no/such/folder", "index.html"));
    expect(lfe.view_wait(hud.view, LFE_WAIT_LOADED, 20000) == LFE_LOAD_FAILED, "a folder that does not exist is told");
    frame(0);
    lfe_view gone = hud.view;
    expect(lfe.view_destroy(gone) == LFE_OK, "the view is destroyed");
    expect(lfe.view_destroy(gone) == LFE_INVALID_VIEW, "to destroy it again is an error");
    expect(lfe.view_update(gone, NULL) == LFE_INVALID_VIEW, "and so is any call after");
    sdl_page_forget(&hud);
    frame(0);
    no_gl_error("without the page");
#ifndef _WIN32
    check_site(pages, capture);
#endif
    printf("%d failed\n", failures);
    return failures != 0;
}
