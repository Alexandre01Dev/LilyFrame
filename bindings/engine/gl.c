/*
 * A home-made engine's loop with a page in Froglet over its scene: SDL3 gives the window and the input, OpenGL 3.3 core draws.
 * The page is ../examples/hud.fletx, a health bar and a bag; the health and the bag are the engine's (game.h), and so is what a
 * click on a slot does. To read first: `open_hud`, then `frame`.
 *
 *     gl                               the window: click a slot, drag the gem
 *     gl --check [--capture a.bmp]     no window: scripted events, the drawing checked; answers 0 or 1
 *     gl --page https://example.com    a page of the web in the hud's place, or any page by its absolute path
 *     gl --pages <folder>              where hud.fletx is; else ../../examples from the program
 *     gl --library <file>              the lilyframe_embed library, when it is not where lilyframe_load.h looks
 *
 * macOS, Linux   cc -std=c11 -O2 gl.c -I<folder of lilyframe_embed.h> $(pkg-config --cflags --libs sdl3) -lm -ldl -o build/gl
 * Windows        cl /std:c11 /O2 gl.c /I<folder of lilyframe_embed.h> /I<SDL3>\include SDL3.lib
 *                /link /SUBSYSTEM:CONSOLE /STACK:4194304
 *                (a program's first thread has 1 MiB of stack there; an HTML page with its scripts wants 2)
 */
#define GL_GLEXT_PROTOTYPES
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>
#include <SDL3/SDL_opengl.h>

#include <stdio.h>

#include "lilyframe_load.h"

#include "game.h"
#include "scene.h"
#include "sdl_page.h"

/* ---- OpenGL's functions, found by their names: nothing is linked, on any system. ---- */

#define GL_FUNCTIONS(F) \
    F(AttachShader) F(BindFramebuffer) F(BindRenderbuffer) F(BindTexture) F(BindVertexArray) F(BlendFunc) \
    F(CheckFramebufferStatus) F(CompileShader) F(CreateProgram) F(CreateShader) F(DeleteShader) F(Disable) F(DrawArrays) \
    F(Enable) F(Finish) F(FramebufferRenderbuffer) F(GenFramebuffers) F(GenRenderbuffers) F(GenTextures) F(GenVertexArrays) \
    F(GetError) F(GetProgramInfoLog) F(GetProgramiv) F(GetUniformLocation) F(LinkProgram) F(ReadPixels) \
    F(RenderbufferStorage) F(ShaderSource) F(TexImage2D) F(TexParameteri) F(Uniform2f) F(Uniform3f) F(UseProgram) F(Viewport)

static struct {
#define GL_FIELD(name) __typeof__(gl##name) *name;
    GL_FUNCTIONS(GL_FIELD)
} gl;

static void *find_gl(const char *name) { return (void *)SDL_GL_GetProcAddress(name); }

static bool find_all_gl(void) {
#define GL_FIND(name) \
    if (!(gl.name = (__typeof__(gl.name))find_gl("gl" #name))) return SDL_SetError("OpenGL has no gl" #name);
    GL_FUNCTIONS(GL_FIND)
    return true;
}

/* ---- The page. ---- */

static const char TITLE[] = "A page in Froglet over an OpenGL scene";
static SDL_Window *window;
static bool running = true;

static struct {
    int width, height; /* pixels */
    GLuint target;     /* the framebuffer drawn in; 0: the window */
} screen;

enum { HUD_WIDTH = 292, HUD_HEIGHT = 300, HUD_MARGIN = 24, OTHER_WIDTH = 640, OTHER_HEIGHT = 520 }; /* CSS pixels */

static sdl_page hud; /* its view, its place in the window, its input */
static struct {
    uint32_t width, height; /* CSS pixels */
} size;

static struct {
    GLuint program, texture;
    int width, height;
    uint64_t number; /* the page's picture the texture holds */
} picture;

/* The page's `extern "app" fun use(item: String);`. It is called inside lfe_view_update, on the engine's own thread. */
static void use(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)context, (void)name, (void)length, (void)reply;
    game_use(hud.view, game_named(arguments));
}

/* A MOSS token of the page's: its bar takes the colour of the scene's gem. */
static void paint_hud(void) { LFE(view_style(hud.view, "color.accent", "#2dd4bf")); }

/* other: a page's absolute path or an address, opened in the hud's place by the same call. The game gives it nothing. NULL: the hud. */
static bool open_hud(const char *pages, const char *other) {
    /* WATCH is for development: the page changes when hud.fletx or hud.moss is saved. A game that ships leaves it out. */
    lfe_view_options options = {.size = sizeof options, .flags = LFE_VIEW_WATCH | (other ? 0 : LFE_VIEW_TRANSPARENT)};
    options.width = size.width = other ? OTHER_WIDTH : HUD_WIDTH;
    options.height = size.height = other ? OTHER_HEIGHT : HUD_HEIGHT;
    char path[4096];
    SDL_snprintf(path, sizeof path, "%s/hud.fletx", pages);
    if (!LFE(view_create(LFE_ABI_VERSION, &options, &hud.view)) || !LFE(view_open(hud.view, other ? other : path))) return false;
    LFE(view_focus(hud.view, 0));
    if (other) return true;
    LFE(view_define(hud.view, "use", use, NULL));
    LFE(view_define(hud.view, "price", game_price, NULL));
    paint_hud();
    game_show(hud.view);
    return true;
}

static void hear(void) {
    static char *text;
    static uint32_t room, mistakes; /* those told since a page came, or did not */
    lfe_event e = {.size = sizeof e};
    for (uint32_t status; hud.view && (status = lfe.view_poll(hud.view, &e, text, room)) != LFE_NOTHING;) {
        if (status == LFE_BUFFER_TOO_SMALL) {
            /* Longer than any before: the event stays, and is asked for again with room for it. */
            SDL_free(text);
            room = (text = SDL_malloc((size_t)e.text_length + 1)) ? e.text_length + 1 : 0;
            if (!text) return;
            continue;
        }
        if (!lfe_good(status, "view_poll")) return;
        if (sdl_page_said(&hud, &e, text)) continue;
        switch (e.kind) {
        case LFE_EVENT_LOADED:
            mistakes = 0;
            break;
        case LFE_EVENT_DIAGNOSTIC:
            lfe_mistake(text);
            mistakes += e.value == 2;
            break;
        case LFE_EVENT_LOAD_FAILED:
            /* Of a build that failed, the mistakes say it all. */
            if (!mistakes) fprintf(stderr, "the page did not load: %s\n", text);
            mistakes = 0;
            break;
        case LFE_EVENT_ADDRESS:
            /* Whose page of the web it is: the player is told, whatever the page says of itself. Empty: one of the game's. */
            SDL_SetWindowTitle(window, e.text_length ? text : TITLE);
            break;
        case LFE_EVENT_CONSOLE:
            if (e.value == 2) fprintf(stderr, "the page's console: %s\n", text);
            break;
        case LFE_EVENT_DEAD:
            /* The game goes on without its page. */
            fprintf(stderr, "the page has ended: %s\n", text);
            LFE(view_destroy(hud.view));
            sdl_page_forget(&hud);
            break;
        }
    }
}

static void size_texture(uint32_t width, uint32_t height) {
    picture.width = (int)width;
    picture.height = (int)height;
    gl.BindTexture(GL_TEXTURE_2D, picture.texture);
    gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, picture.width, picture.height, 0, GL_BGRA, GL_UNSIGNED_BYTE, NULL);
    gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
}

/* What changed of the page since the picture the texture holds goes to the texture. */
static void fill_texture(void) {
    lfe_frame frame = {.size = sizeof frame, .since = picture.number};
    lfe_target target = {.size = sizeof target, .kind = LFE_TARGET_OPENGL, .texture = picture.texture, .gl = find_gl};
    target.width = (uint32_t)picture.width;
    target.height = (uint32_t)picture.height;
    uint32_t status = lfe.view_fill(hud.view, &target, &frame);
    if (status == LFE_BUFFER_TOO_SMALL) {
        /* The picture has another size than the texture: a new one, filled whole. */
        size_texture(frame.width, frame.height);
        target.width = frame.width;
        target.height = frame.height;
        frame.since = 0;
        status = lfe.view_fill(hud.view, &target, &frame);
    }
    if (status == LFE_OK) picture.number = frame.number;
    else lfe_good(status, "view_fill");
}

static void draw_hud(void) {
    /* A pixel of the picture is a pixel of the screen. Its colours are premultiplied: page + scene * (1 - page's alpha).
     * (An engine that has a depth test turns it off here.) */
    gl.Viewport((int)hud.left, screen.height - (int)hud.top - picture.height, picture.width, picture.height);
    gl.Enable(GL_BLEND);
    gl.BlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    gl.UseProgram(picture.program);
    gl.BindTexture(GL_TEXTURE_2D, picture.texture);
    gl.DrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    gl.Disable(GL_BLEND);
}

/* ---- The engine. ---- */

static struct {
    GLuint program;
    GLint screen, turn, game;
    float x, y; /* the gem's angles */
    bool held;  /* dragged by the pointer */
} gem;

/* Both drawings fill the viewport they are given. Their first row is the top one. */
static const char VERTEX[] =
    "#version 330 core\n"
    "out vec2 at;\n"
    "void main() {\n"
    "  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);\n"
    "  at = vec2(corner.x, 1.0 - corner.y);\n"
    "  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);\n"
    "}\n";

static const char PICTURE[] =
    "#version 330 core\n"
    "uniform sampler2D picture;\n"
    "in vec2 at;\n"
    "out vec4 color;\n"
    "void main() { color = texture(picture, at); }\n";

static const char GEM[] =
    "#version 330 core\n"
    "#define OUT(type, name) out type name\n"
    "uniform vec2 screen, turn;\n"
    "uniform vec3 game;\n"
    "in vec2 at;\n"
    "out vec4 color;\n" SCENE
    "void main() { color = vec4(scene(at, screen, turn, game), 1.0); }\n";

static GLuint program(const char *fragment) {
    GLuint made = gl.CreateProgram();
    const char *sources[] = {VERTEX, fragment};
    for (int i = 0; i < 2; i++) {
        GLuint shader = gl.CreateShader(i ? GL_FRAGMENT_SHADER : GL_VERTEX_SHADER);
        gl.ShaderSource(shader, 1, &sources[i], NULL);
        gl.CompileShader(shader);
        gl.AttachShader(made, shader);
        gl.DeleteShader(shader);
    }
    gl.LinkProgram(made);
    GLint linked = 0;
    gl.GetProgramiv(made, GL_LINK_STATUS, &linked);
    if (linked) return made;
    char why[1024] = "";
    gl.GetProgramInfoLog(made, sizeof why, NULL, why);
    SDL_SetError("a program of shaders was refused: %s", why);
    return 0;
}

static bool make_drawing(void) {
    GLuint corners;
    gl.GenVertexArrays(1, &corners); /* the core profile wants one, even empty */
    gl.BindVertexArray(corners);
    gl.GenTextures(1, &picture.texture);
    size_texture(1, 1);
    gem.program = program(GEM);
    picture.program = program(PICTURE);
    if (!gem.program || !picture.program) return false;
    gem.screen = gl.GetUniformLocation(gem.program, "screen");
    gem.turn = gl.GetUniformLocation(gem.program, "turn");
    gem.game = gl.GetUniformLocation(gem.program, "game");
    gem.x = 0.15f;
    return true;
}

static void draw_scene(void) {
    gl.BindFramebuffer(GL_FRAMEBUFFER, screen.target);
    gl.Viewport(0, 0, screen.width, screen.height);
    gl.UseProgram(gem.program);
    gl.Uniform2f(gem.screen, (float)screen.width, (float)screen.height);
    gl.Uniform2f(gem.turn, gem.x, gem.y);
    gl.Uniform3f(gem.game, game.life, game.wave, game.time);
    gl.DrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

/* One frame, once its input was given: the game, the page's turn, what it says, what it shows, the drawing. */
static void frame(float seconds) {
    game_frame(seconds);
    if (!gem.held) gem.y += seconds * 0.5f;
    if (hud.view) {
        LFE(view_update(hud.view, NULL));
        hear();
        fill_texture();
    }
    draw_scene();
    if (hud.view && picture.number) draw_hud();
}

/* The window's size, or its density: both in pixels for one of the window's units, and for one CSS pixel. */
static void resized(int width, int height, float density, float scale) {
    if (width < 1 || height < 1 || !(scale > 0)) return;
    screen.width = width;
    screen.height = height;
    hud.density = density;
    hud.scale = scale;
    hud.left = hud.top = SDL_roundf(HUD_MARGIN * scale);
    LFE(view_resize(hud.view, size.width, size.height, scale));
}

/* What the page did not take. */
static void on_event(const SDL_Event *e) {
    switch (e->type) {
    case SDL_EVENT_QUIT:
        running = false;
        break;
    case SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED:
    case SDL_EVENT_WINDOW_DISPLAY_SCALE_CHANGED: {
        int width = 0, height = 0;
        SDL_GetWindowSizeInPixels(window, &width, &height);
        resized(width, height, SDL_GetWindowPixelDensity(window), SDL_GetWindowDisplayScale(window));
        break;
    }
    case SDL_EVENT_MOUSE_BUTTON_DOWN:
    case SDL_EVENT_MOUSE_BUTTON_UP:
        gem.held = e->button.down;
        break;
    case SDL_EVENT_MOUSE_MOTION:
        if (!gem.held) break;
        gem.x += e->motion.yrel * 0.01f;
        gem.y += e->motion.xrel * 0.01f;
        break;
    }
}

#include "gl_check.h"

/* pages: "", or where they are; then that place. other: as open_hud's. */
static bool start(bool checking, const char *library, char pages[4096], const char *other) {
    /* A check never comes in front of the user's own windows. */
    if (checking) SDL_SetHint(SDL_HINT_MAC_BACKGROUND_APP, "1");
    /* The page shows the text being composed, the system its list of candidates. */
    SDL_SetHint(SDL_HINT_IME_IMPLEMENTED_UI, "composition");
    if (!SDL_Init(SDL_INIT_VIDEO)) return false;
    char why[4 * 4096 + 256];
    const char *base = SDL_GetBasePath();
    if (!base) return false;
    if (!lfe_load(library, base, why, sizeof why)) return SDL_SetError("%s", why);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_CORE);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION, 3);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 3);
    SDL_WindowFlags flags = SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY;
    if (checking) flags |= SDL_WINDOW_HIDDEN;
    hud.window = window = SDL_CreateWindow(TITLE, 960, 600, flags);
    if (!window || !SDL_GL_CreateContext(window) || !find_all_gl() || !make_drawing()) return false;
    if (!*pages) SDL_snprintf(pages, 4096, "%s../../examples", base);
    if (!open_hud(pages, other)) return SDL_SetError("the page could not be opened");
    /* Its size, as when the window changes. */
    SDL_Event changed = {.type = SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED};
    on_event(&changed);
    return true;
}

int main(int argc, char **argv) {
    bool checking = false;
    const char *capture = NULL, *library = NULL, *other = NULL;
    char pages[4096] = "";
    for (int i = 1; i < argc; i++) {
        if (SDL_strcmp(argv[i], "--check") == 0) checking = true;
        else if (SDL_strcmp(argv[i], "--capture") == 0 && i + 1 < argc) capture = argv[++i];
        else if (SDL_strcmp(argv[i], "--library") == 0 && i + 1 < argc) library = argv[++i];
        else if (SDL_strcmp(argv[i], "--page") == 0 && i + 1 < argc) other = argv[++i];
        else if (SDL_strcmp(argv[i], "--pages") == 0 && i + 1 < argc) SDL_strlcpy(pages, argv[++i], sizeof pages);
    }
    int answer = 0;
    if (!start(checking, library, pages, other)) {
        fprintf(stderr, "%s\n", SDL_GetError());
        answer = 1;
    } else if (checking) {
        answer = check(pages, capture);
    } else {
        SDL_GL_SetSwapInterval(1);
        for (Uint64 last = SDL_GetTicksNS(), now; running; last = now) {
            now = SDL_GetTicksNS();
            SDL_Event e;
            while (SDL_PollEvent(&e))
                if (!sdl_page_event(&hud, &e)) on_event(&e);
            frame((float)(now - last) / SDL_NS_PER_SECOND);
            SDL_GL_SwapWindow(window);
        }
    }
    if (hud.view) LFE(view_destroy(hud.view));
    SDL_Quit();
    return answer;
}
