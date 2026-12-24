/*
 * Pages of the web by the C interface: a small server of its own on 127.0.0.1, no window, no other address. A site is shown,
 * clicked, typed in, resized; it follows links, posts a form, is sent elsewhere by its server; it comes after a page of the
 * application's own and goes before one; its process is killed; views are closed at every moment; nothing is left running.
 * And what a site has of the application: nothing, then what lfe_view_allow gives its origin. The server has two ports, which
 * are two origins.
 * What the library puts right of the engine's is tried in the application's own pages too.
 *
 * macOS only. In the folder of the built libraries, which has the page host in `web`:
 *   cc -std=c11 -Wall -Wextra -Werror -I<the crate>/include <the crate>/tests/web.c -L. -llilyframe_embed \
 *      -lobjc -framework Metal -Wl,-rpath,$PWD -o /tmp/web
 *   /tmp/web <an empty folder to write pages in> <the page host's folder> [part]
 * Without a part: all of them, one after the other. `missing`, with a folder that has no page host: what is said then.
 */
#include "lilyframe_embed.h"

#include <arpa/inet.h>
#include <dirent.h>
#include <libproc.h>
#include <mach-o/dyld.h>
#include <netinet/in.h>
#include <objc/message.h>
#include <objc/runtime.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/* (A machine that builds something else at the same time is slow: this is patience, not a measure.) */
#ifndef PATIENCE
#define PATIENCE 30.0
#endif

static int failures, checks;

static void check(int ok, const char *what, int line) {
    checks++;
    if (!ok) {
        char why[512];
        lfe_last_error(why, sizeof why, NULL);
        if (failures++ < 40) printf("  line %d: %s (last error: %s)\n", line, what, why);
    }
}
#define CHECK(x) check((x) != 0, #x, __LINE__)

static void is(uint32_t got, uint32_t wanted, const char *what, int line) {
    checks++;
    if (got != wanted) {
        char why[512];
        lfe_last_error(why, sizeof why, NULL);
        if (failures++ < 40)
            printf("  line %d: %s is %u (%s), not %u (%s): %s\n", line, what, got, lfe_status_text(got), wanted, lfe_status_text(wanted), why);
    }
}
#define IS(call, wanted) is((call), (wanted), #call, __LINE__)

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + (double)t.tv_nsec / 1e9;
}

static void rest(int milliseconds) { usleep((useconds_t)milliseconds * 1000); }

/* ---- The server. ---- */

static uint16_t port, port2;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
/* What it was asked, a line each: "GET /typed?a [cookie] body". */
static char asked[1 << 18];
static atomic_int ending;

static int was_asked(const char *line) {
    pthread_mutex_lock(&lock);
    int found = strstr(asked, line) != NULL;
    pthread_mutex_unlock(&lock);
    return found;
}

static void forget_asked(void) {
    pthread_mutex_lock(&lock);
    asked[0] = 0;
    pthread_mutex_unlock(&lock);
}

static const char *FIRST =
    "<!doctype html><title>First</title><style>body{margin:0;background:#fff}*{box-sizing:border-box}"
    "#box{position:absolute;left:0;top:0;width:100px;height:100px;background:rgb(200,0,0);cursor:pointer}"
    "a{position:absolute;left:120px;width:80px;height:20px;background:rgb(0,0,200)}"
    "input,button{position:absolute;left:10px;width:180px;height:30px}</style>"
    "<div id=box></div><a style='top:0' href=/second>second</a><a style='top:25px' href=/moved>moved</a>"
    "<a style='top:50px' href=/file.zip>file</a><a style='top:75px' href=https://example.com/new target=_blank>new</a>"
    "<input id=field style='top:120px'>"
    "<form method=post action=/form><input name=who value='Ada &amp; Bob' style='top:160px'>"
    "<button style='top:200px'>send</button></form>"
    "<script>const $ = (id) => document.getElementById(id);"
    "$('box').onclick = () => { $('box').style.background = 'rgb(0,200,0)'; fetch('/clicked'); };"
    "$('field').oninput = () => fetch('/typed?' + encodeURIComponent($('field').value));"
    "$('field').onkeydown = (e) => { if (e.key == 'x') e.preventDefault(); if (e.key == 'Enter') fetch('/enter'); };"
    "document.onkeydown = (e) => fetch('/key?' + e.key + '&' + e.metaKey);"
    "addEventListener('wheel', (e) => fetch('/wheel?' + e.deltaX + '&' + e.deltaY));"
    "addEventListener('resize', () => fetch('/size?' + innerWidth + 'x' + innerHeight + '@' + devicePixelRatio));"
    "document.cookie = 'mine=1'; fetch('/ran?' + typeof lilyframe);"
    "console.log('the first page ran');</script>";

/* A page that uses all it may be given, and says what it finds by its messages. */
static const char *BOUND =
    "<!doctype html><title>Bound</title><body style='margin:0;background:#fff'>"
    "<div id=box style='width:50px;height:50px;background:rgb(200,0,0)'></div><b data-value=health>none</b>"
    "<button data-call=use style='position:absolute;left:100px;top:0;width:50px;height:50px'></button>"
    "<script>function secret() { return 'secret' }"
    "const L = globalThis.lilyframe;"
    "if (L) { L.provide({ twice: (n) => n * 2, never: () => new Promise(() => {}), fails() { throw new Error('not today') },"
    " slow: async (n) => { await 0; return [n, null] } });"
    " L.onmessage = (m) => L.postMessage({ echo: m });"
    " L.watch('health', (v) => L.postMessage({ health: v })); }"
    "document.getElementById('box').onclick = () =>"
    " L.app.use('Sword', 2).then((v) => L.postMessage({ used: v }), (e) => L.postMessage({ failed: e.message }));"
    "fetch('/has?' + typeof lilyframe);</script>";
/* What wraps: a link before the text that goes on, a text before a link of several lines, a picture's link the text flows
 * around, before the block and in it. In a view of 200 by 240; each says where it is by its colour or its place. */
#define MANY "and more words that make this go on over a second line and a third one, as texts do in any page there is"
static const char *WRAPPED =
    "<!doctype html><title>Wrapped</title><style>body{margin:0;font:16px/20px Helvetica}p{margin:0;height:70px;overflow:hidden}"
    "a.f{float:right;width:40px;height:30px;background:rgb(0,0,200)}</style>"
    "<p><a href=#one>shrubs</a> " MANY "</p>"
    "<p>first <a href=#two>" MANY "</a></p>"
    "<div style='height:70px;overflow:hidden'><a class=f href=#three></a><p style='overflow:visible'>" MANY "</p></div>"
    "<p style='height:20px'>a <input type=checkbox style='margin:0;width:16px;height:16px'> " MANY "</p>"
    "<script>document.querySelector('input').onchange = (e) => console.log('checked ' + e.target.checked);"
    "addEventListener('hashchange', () => console.log('at ' + location.hash));"
    "addEventListener('click', (e) => console.log('on ' + e.target.localName));</script>";
/* Two fields, and what each has. */
static const char *FIELDS =
    "<!doctype html><title>Fields</title><style>body{margin:0}input{display:block;height:30px;width:150px}</style>"
    "<input id=name><input type=hidden><input id=password type=password><textarea id=keeps></textarea>"
    "<script>const all = () => console.log('has ' + ['name', 'password', 'keeps'].map((i) => document.getElementById(i).value).join('&'));"
    "oninput = all; keeps.onkeydown = (e) => { if (e.key === 'Tab') { e.preventDefault(); keeps.value += '+'; all() } }</script>";

struct reply {
    const char *status, *headers, *type, *body;
    /* Of a body that is no text; 0: as long as the text. */
    size_t size;
};

/* A variable font of the system's, as a site has one. */
static const char *VARIABLE = "/System/Library/Fonts/SFNSMono.ttf";
static char *read_file(const char *path, size_t *size) {
    static _Thread_local char *kept;
    free(kept);
    kept = NULL;
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    *size = (size_t)ftell(f);
    rewind(f);
    kept = malloc(*size);
    if (!kept || fread(kept, 1, *size, f) != *size) *size = 0;
    fclose(f);
    return kept;
}

static struct reply answer_to(const char *path) {
    struct reply page = {"200 OK", "", "text/html; charset=utf-8", NULL, 0};
    static const char *colour = "<!doctype html><title>%s</title><body style='margin:0;background:%s'>";
    static _Thread_local char body[2048], headers[2200];
    page.body = body;
    if (strcmp(path, "/") == 0) {
        page.headers = "Set-Cookie: hidden=1; HttpOnly\r\n";
        page.body = FIRST;
    } else if (strncmp(path, "/bound", 6) == 0) {
        page.body = BOUND;
    } else if (strncmp(path, "/plain", 6) == 0) {
        page.type = "text/plain; charset=utf-8";
        page.body = BOUND;
    } else if (strcmp(path, "/xhtml") == 0) {
        page.type = "application/xhtml+xml";
        snprintf(body, sizeof body, "<html xmlns='http://www.w3.org/1999/xhtml'><head><title>X</title></head><body>x</body></html>");
    } else if (strcmp(path, "/shut") == 0) {
        page.headers = "Content-Security-Policy: sandbox allow-scripts\r\n";
        page.body = BOUND;
    } else if (strcmp(path, "/shut-same") == 0) {
        page.headers = "Content-Security-Policy: sandbox allow-scripts allow-same-origin\r\n";
        page.body = BOUND;
    } else if (strcmp(path, "/shut-still") == 0) {
        page.headers = "Content-Security-Policy: sandbox allow-same-origin\r\n";
        page.body = BOUND;
    } else if (strcmp(path, "/frames") == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Frames</title><iframe src='/framed?same'></iframe>"
                 "<iframe src='http://127.0.0.1:%u/framed?other'></iframe>", port2);
    } else if (strncmp(path, "/framed", 7) == 0) {
        snprintf(body, sizeof body, "<!doctype html><script>let above; try { above = typeof parent.lilyframe } catch { above = 'closed' }"
                 "fetch('/framed-has' + location.search + '&' + typeof lilyframe + '&' + above)</script>");
    } else if (strncmp(path, "/to?", 4) == 0) {
        page.status = "302 Found";
        snprintf(headers, sizeof headers, "Location: %s\r\n", path + 4);
        page.headers = headers;
        body[0] = 0;
    } else if (strncmp(path, "/second", 7) == 0) {
        snprintf(body, sizeof body, colour, "Second", "rgb(10,20,200)");
    } else if (strcmp(path, "/form") == 0) {
        snprintf(body, sizeof body, colour, "Sent", "rgb(200,120,10)");
    } else if (strcmp(path, "/moved") == 0) {
        page.status = "302 Found";
        page.headers = "Location: /second?from=moved\r\n";
        body[0] = 0;
    } else if (strcmp(path, "/scheme") == 0) {
        snprintf(body, sizeof body,
                 "<!doctype html><title>Scheme</title><style>body{margin:0}div{height:100px;background:rgb(250,240,230)}"
                 "@media (prefers-color-scheme: dark){div{background:rgb(20,30,40)}}</style><div></div>");
    } else if (strcmp(path, "/clear") == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Clear</title><body style='margin:0'><div style='width:50px;height:50px;background:rgb(0,200,0)'></div>");
    } else if (strcmp(path, "/file.zip") == 0) {
        page.type = "application/zip";
        snprintf(body, sizeof body, "PK no page");
    } else if (strcmp(path, "/late") == 0 || strcmp(path, "/waits") == 0) {
        /* (/waits: the document comes, and what it needs before anything is drawn does not, for seven seconds.) */
        snprintf(body, sizeof body, "<!doctype html><title>Late</title><script src=/never.js></script><body style='background:rgb(0,200,0)'>");
    } else if (strncmp(path, "/tells?", 7) == 0) {
        /* What it is told of a value, it says to its server; it loads itself again after that many milliseconds, unless 0. */
        snprintf(body, sizeof body,
                 "<!doctype html><title>Tells</title><script>const L = globalThis.lilyframe;"
                 "if (L) { L.watch('health', (v) => fetch('/told?' + v));"
                 " L.provide({ later: () => new Promise((then) => setTimeout(() => then('late'), 400)) }) }"
                 "if (%d) setTimeout(() => location.reload(), %d)</script>", atoi(path + 7), atoi(path + 7));
    } else if (strcmp(path, "/moves") == 0) {
        snprintf(body, sizeof body,
                 "<!doctype html><title>Moves</title><body style='margin:0'><div id=d style='width:100px;height:100px'></div>"
                 "<script>let n = 0; const d = document.getElementById('d');"
                 "const step = () => { d.style.background = `rgb(0,${n = (n + 5) %% 200},0)`; requestAnimationFrame(step) }; step()</script>");
    } else if (strcmp(path, "/away") == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Away</title><script>location.href = '/away?' + Math.random()</script>");
    } else if (strncmp(path, "/away?", 6) == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Away</title><script>location.href = '/away?' + Math.random()</script>");
    } else if (strcmp(path, "/wrapped") == 0) {
        page.body = WRAPPED;
    } else if (strcmp(path, "/fields") == 0) {
        page.body = FIELDS;
    } else if (strcmp(path, "/variable.ttf") == 0) {
        page.type = "font/ttf";
        page.body = read_file(VARIABLE, &page.size);
        if (!page.body) page.body = "";
    } else if (strncmp(path, "/weight?", 8) == 0) {
        /* (A letter that is a line from side to side: how thick it is tells the weight.) */
        snprintf(body, sizeof body,
                 "<!doctype html><title>Weight</title><style>@font-face{font-family:V;src:url(/variable.ttf);font-weight:100 900}"
                 "body{margin:0;font:%d 200px/240px %s;overflow:hidden}</style>\xE2\x80\x94<script>document.fonts.ready.then(() => fetch('/drawn'))</script>",
                 atoi(path + 8), strstr(path, "system") ? "system-ui" : "V");
    } else if (strcmp(path, "/weights") == 0) {
        /* A weight of its own at each picture, each a font to make. */
        snprintf(body, sizeof body,
                 "<!doctype html><title>Weights</title><style>@font-face{font-family:V;src:url(/variable.ttf);font-weight:100 900}"
                 "body{margin:0;font:20px V}</style><p id=p>weight</p><script>let n = 0; const step = () => {"
                 "p.style.fontVariationSettings = `'wght' ${100 + (n++ %% 8000) / 10}`; requestAnimationFrame(step) }; step()</script>");
    } else if (strncmp(path, "/hyphens?", 9) == 0) {
        snprintf(body, sizeof body,
                 "<!doctype html><html lang=en><title>Hyphens</title><body style='margin:0;font:20px/60px Helvetica;hyphens:%s'>"
                 "internationalization", path + 9);
    } else if (strncmp(path, "/refresh", 8) == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Refresh</title><meta http-equiv=Refresh content=\"0; URL='/second?refreshed'\">");
    } else if (strcmp(path, "/self") == 0) {
        snprintf(body, sizeof body, "<!doctype html><title>Self</title><script>setTimeout(() => open('/second?self', '_self'), 50)</script>");
    } else if (strcmp(path, "/endless") == 0) {
        snprintf(body, sizeof body,
                 "<!doctype html><title>Endless</title><body style='margin:0'><div id=d style='height:100px;background:rgb(0,0,200)'></div>"
                 "<script>const d = document.getElementById('d');"
                 "d.onclick = () => { d.onclick = () => { d.style.background = 'rgb(0,200,0)' }; for (;;); }</script>");
    } else if (strcmp(path, "/favicon.ico") == 0 || strcmp(path, "/nothing") == 0) {
        page.status = "404 Not Found";
        snprintf(body, sizeof body, "<!doctype html><title>Nothing</title><body style='background:rgb(90,90,90)'>nothing here");
    } else {
        page.type = "text/plain";
        snprintf(body, sizeof body, "ok");
    }
    return page;
}

static void *serve_one(void *given) {
    int fd = (int)(intptr_t)given;
    static _Thread_local char request[1 << 16];
    size_t length = 0;
    char *end = NULL;
    while (length < sizeof request - 1 && !end) {
        ssize_t n = read(fd, request + length, sizeof request - 1 - length);
        if (n <= 0) goto done;
        length += (size_t)n;
        request[length] = 0;
        end = strstr(request, "\r\n\r\n");
    }
    if (!end) goto done;
    size_t body = 0;
    const char *said = strcasestr(request, "\r\nContent-Length:");
    if (said && said < end) body = strtoul(said + 17, NULL, 10);
    while (length < sizeof request - 1 && length < (size_t)(end + 4 - request) + body) {
        ssize_t n = read(fd, request + length, sizeof request - 1 - length);
        if (n <= 0) break;
        length += (size_t)n;
        request[length] = 0;
    }
    char method[16] = "", path[2048] = "", cookie[512] = "";
    sscanf(request, "%15s %2047s", method, path);
    const char *cookies = strcasestr(request, "\r\nCookie:");
    if (cookies && cookies < end) sscanf(cookies + 9, " %511[^\r]", cookie);
    pthread_mutex_lock(&lock);
    size_t used = strlen(asked);
    if (used + strlen(path) + strlen(cookie) + body + 64 < sizeof asked)
        snprintf(asked + used, sizeof asked - used, "%s %s [%s] %s\n", method, path, cookie, end + 4);
    pthread_mutex_unlock(&lock);
    /* (What never comes: seven seconds, or the end of the test.) */
    if (strcmp(path, "/late") == 0 || strcmp(path, "/never.js") == 0)
        for (int i = 0; i < 70 && !ending; i++) rest(100);
    struct reply reply = answer_to(path);
    char head[4096];
    if (reply.size == 0) reply.size = strlen(reply.body);
    int n = snprintf(head, sizeof head, "HTTP/1.1 %s\r\nContent-Type: %s\r\nContent-Length: %zu\r\nConnection: close\r\n%s\r\n", reply.status,
                     reply.type, reply.size, reply.headers);
    if (write(fd, head, (size_t)n) == n)
        for (size_t sent = 0; sent < reply.size;) {
            ssize_t m = write(fd, reply.body + sent, reply.size - sent);
            if (m <= 0) break;
            sent += (size_t)m;
        }
done:
    close(fd);
    return NULL;
}

static void *serve(void *given) {
    int listener = (int)(intptr_t)given;
    for (;;) {
        int fd = accept(listener, NULL, NULL);
        if (fd < 0) return NULL;
        pthread_t thread;
        if (pthread_create(&thread, NULL, serve_one, (void *)(intptr_t)fd) == 0)
            pthread_detach(thread);
        else
            close(fd);
    }
}

static uint16_t start_server(void) {
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in here = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t size = sizeof here;
    if (bind(listener, (struct sockaddr *)&here, size) || listen(listener, 64) || getsockname(listener, (struct sockaddr *)&here, &size)) {
        perror("a server on 127.0.0.1");
        exit(2);
    }
    pthread_t thread;
    pthread_create(&thread, NULL, serve, (void *)(intptr_t)listener);
    pthread_detach(thread);
    return ntohs(here.sin_port);
}

/* The address of a path of this server's; eight may be in use at once. */
static const char *at_port(uint16_t of, const char *path) {
    static char kept[8][2048];
    static int next;
    char *to = kept[next = (next + 1) % 8];
    snprintf(to, sizeof kept[0], "http://127.0.0.1:%u%s", of, path);
    return to;
}
static const char *at(const char *path) { return at_port(port, path); }
/* The other origin's. */
static const char *at2(const char *path) { return at_port(port2, path); }

/* ---- A view, and all it said. ---- */

typedef struct {
    lfe_view view;
    int threaded;
    int addresses, loads, failed, navigations, frames, dead, opens, copies, moving;
    char address[2048], title[256], why[2048], navigate[2048], opened[2048], cursor[64], copied[1024], console[1 << 14];
    int caret, ways;
    /* What it said to the application, a line each: "health=3" is a value, the rest messages. */
    char said[1 << 14];
    /* Its last question to the application, and the number to answer it by. */
    char question[256];
    uint32_t ask;
    /* The order of what came: a letter each. */
    char order[4096];
} site;

static void keep(char *to, size_t size, const char *text) { snprintf(to, size, "%s", text); }

/* The view's turn, when the application runs it, and what it says. */
static void look(site *s) {
    if (!s->threaded) {
        uint32_t updated = lfe_view_update(s->view, NULL);
        if (updated != LFE_OK && updated != LFE_NOTHING) IS(updated, LFE_OK);
    }
    static _Thread_local char text[1 << 20];
    lfe_event e = {.size = sizeof e};
    while (lfe_view_poll(s->view, &e, text, sizeof text) == LFE_OK) {
        char letter = 0;
        switch (e.kind) {
        case LFE_EVENT_FRAME: s->frames++, s->moving = e.value; break;
        case LFE_EVENT_ADDRESS: s->addresses++, letter = 'A', s->ways = e.value, keep(s->address, sizeof s->address, text); break;
        case LFE_EVENT_MESSAGE:
        case LFE_EVENT_VALUE:
            if (strlen(s->said) + strlen(text) + 2 < sizeof s->said) strcat(strcat(s->said, text), "\n");
            break;
        case LFE_EVENT_LOADED: s->loads++, letter = 'L', keep(s->title, sizeof s->title, text); break;
        case LFE_EVENT_TITLE: keep(s->title, sizeof s->title, text); break;
        case LFE_EVENT_LOAD_FAILED: s->failed++, letter = 'F', keep(s->why, sizeof s->why, text); break;
        case LFE_EVENT_NAVIGATE: s->navigations++, letter = 'N', keep(s->navigate, sizeof s->navigate, text); break;
        case LFE_EVENT_OPEN: s->opens++, letter = 'O', keep(s->opened, sizeof s->opened, text); break;
        case LFE_EVENT_CLIPBOARD: s->copies++, keep(s->copied, sizeof s->copied, text); break;
        case LFE_EVENT_CURSOR: keep(s->cursor, sizeof s->cursor, text); break;
        case LFE_EVENT_CARET: s->caret = e.value; break;
        case LFE_EVENT_CALL: keep(s->question, sizeof s->question, text), s->ask = (uint32_t)e.value; break;
        case LFE_EVENT_DEAD: s->dead++, letter = 'D'; break;
        case LFE_EVENT_CONSOLE:
            if (strlen(s->console) + strlen(text) + 2 < sizeof s->console) strcat(strcat(s->console, text), "\n");
            break;
        default: break;
        }
        size_t n = strlen(s->order);
        if (letter && n + 1 < sizeof s->order) s->order[n] = letter, s->order[n + 1] = 0;
    }
}

/* Runs the view until something is so. */
#define UNTIL(s, right)                                                                                                                    \
    do {                                                                                                                                   \
        double end = now() + PATIENCE;                                                                                                     \
        while (look(s), !(right) && now() < end) rest(2);                                                                                  \
        check((right) != 0, #right, __LINE__);                                                                                             \
    } while (0)

/* For some time, whatever comes. */
static void run_for(site *s, double seconds) {
    for (double end = now() + seconds; now() < end; rest(2)) look(s);
}

static site *site_of(uint32_t flags, uint32_t format) {
    site *s = calloc(1, sizeof *s);
    lfe_view_options o = {.size = sizeof o, .flags = flags, .width = 200, .height = 240, .scale = 1, .format = format};
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &s->view), LFE_OK);
    s->threaded = (flags & LFE_VIEW_THREADED) != 0;
    return s;
}

static void end(site *s) {
    IS(lfe_view_destroy(s->view), LFE_OK);
    CHECK(s->dead == 0);
    free(s);
}

/* The colour at a place of the picture there is, 0xRRGGBBAA whatever the format; its size in `width` and `height`. */
static uint32_t colour(site *s, uint32_t x, uint32_t y, uint32_t *width, uint32_t *height) {
    lfe_frame f = {.size = sizeof f};
    if (lfe_view_copy_pixels(s->view, &f, NULL, 0) != LFE_BUFFER_TOO_SMALL) return 0;
    uint64_t size = (uint64_t)f.stride * f.height;
    uint8_t *pixels = malloc(size);
    uint32_t c = 0;
    if (lfe_view_copy_pixels(s->view, &f, pixels, size) == LFE_OK && x < f.width && y < f.height) {
        const uint8_t *p = pixels + (uint64_t)y * f.stride + x * 4;
        c = f.format == LFE_FORMAT_BGRA ? (uint32_t)p[2] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[0] << 8 | p[3]
                                        : (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3];
    }
    if (width) *width = f.width;
    if (height) *height = f.height;
    free(pixels);
    return c;
}

static int near(uint32_t c, int r, int g, int b) {
    return abs((int)(c >> 24) - r) < 6 && abs((int)(c >> 16 & 255) - g) < 6 && abs((int)(c >> 8 & 255) - b) < 6 && (c & 255) == 255;
}
#define SHOWS(s, x, y, r, g, b) near(colour(s, x, y, NULL, NULL), r, g, b)

static void click(site *s, float x, float y) {
    IS(lfe_view_pointer(s->view, LFE_POINTER_DOWN, x, y, LFE_BUTTON_LEFT, 0), LFE_OK);
    IS(lfe_view_pointer(s->view, LFE_POINTER_UP, x, y, LFE_BUTTON_LEFT, 0), LFE_OK);
}

static void type(site *s, const char *key, uint32_t mods, const char *text) {
    IS(lfe_view_key(s->view, LFE_KEY_DOWN, lfe_key_from_name(key), mods, text), LFE_OK);
    IS(lfe_view_key(s->view, LFE_KEY_UP, lfe_key_from_name(key), mods, NULL), LFE_OK);
}

/* ---- The processes there are. ---- */

/* This program's children, zombies too. */
static int children(pid_t *first) {
    pid_t found[64];
    int n = proc_listchildpids(getpid(), found, sizeof found);
    if (first && n > 0) *first = found[0];
    return n;
}

static int no_child_is_left(void) {
    double end = now() + PATIENCE;
    while (children(NULL) > 0 && now() < end) rest(5);
    return children(NULL) == 0;
}

/* The library's folders of this program that are still there. */
static int folders(void) {
    const char *temporary = getenv("TMPDIR");
    DIR *d = opendir(temporary ? temporary : "/tmp");
    char ours[64];
    snprintf(ours, sizeof ours, "lilyframe-embed-%d-", getpid());
    int n = 0;
    for (struct dirent *e; d && (e = readdir(d));) n += strncmp(e->d_name, ours, strlen(ours)) == 0;
    if (d) closedir(d);
    return n;
}

static int no_folder_is_left(void) {
    double end = now() + PATIENCE;
    while (folders() > 0 && now() < end) rest(5);
    return folders() == 0;
}

/* ---- What is refused. ---- */

static uint32_t opened(uint32_t flags, uint32_t grants, const char *address, char *why) {
    lfe_view_options o = {.size = sizeof o, .flags = flags, .width = 10, .height = 10, .grants = grants};
    lfe_view view;
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_OK);
    uint32_t said = lfe_view_open(view, address);
    lfe_last_error(why, 1024, NULL);
    lfe_view_destroy(view);
    return said;
}

static void refused(const char *folder) {
    (void)folder;
    char why[1024];
    lfe_machine m = {.size = sizeof m};
    IS(lfe_machine_info(&m), LFE_OK);
    CHECK(m.web == 1);
    IS(opened(LFE_VIEW_NO_SCRIPTS, 0, at("/"), why), LFE_UNSUPPORTED);
    CHECK(strstr(why, "LFE_VIEW_NO_SCRIPTS"));
    IS(opened(0, LFE_GRANT_NATIVE_LOGIC, at("/"), why), LFE_INVALID_ARGUMENT);
    CHECK(strstr(why, "LFE_GRANT_NATIVE_LOGIC"));
    IS(opened(0, 0, "127.0.0.1/", why), LFE_INVALID_ARGUMENT);
    CHECK(strstr(why, "https://"));
    CHECK(children(NULL) == 0);

    /* An address that is none, a server that is not there, one that has nothing: a load that fails, and why. */
    site *s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, "http://"), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 20000), LFE_LOAD_FAILED);
    UNTIL(s, s->failed == 1);
    IS(lfe_view_open(s->view, "http://127.0.0.1:1/"), LFE_OK);
    UNTIL(s, s->failed == 2);
    CHECK(strlen(s->why) > 0);
    IS(lfe_view_open(s->view, at("/file.zip")), LFE_OK);
    UNTIL(s, s->failed == 3);
    CHECK(strstr(s->why, "/file.zip") && s->opens == 0);
    CHECK(s->loads == 0 && s->addresses == 0 && children(NULL) == 0);
    IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 20000), LFE_LOAD_FAILED);

    /* A page that says 404 is a page. What the application shares with its own is refused, once in words. */
    IS(lfe_view_open(s->view, at("/nothing")), LFE_OK);
    IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
    IS(lfe_view_set_int(s->view, "mana", 4), LFE_OK);
    IS(lfe_view_post(s->view, "{\"secret\":1}", 12), LFE_OK);
    uint32_t call = 0, length = 0;
    IS(lfe_view_call(s->view, "read", "[]", 2, &call), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
    char answer[64];
    IS(lfe_view_result(s->view, call, 2000, answer, sizeof answer, &length), LFE_CALL_FAILED);
    lfe_last_error(why, sizeof why, NULL);
    CHECK(strstr(why, "a page of the web"));
    UNTIL(s, SHOWS(s, 150, 200, 90, 90, 90));
    const char *said = strstr(s->console, "a page of the web has nothing");
    CHECK(said && !strstr(said + 1, "a page of the web has nothing"));
    end(s);

    /* The same before any page was there. */
    s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
    look(s);
    IS(lfe_view_open(s->view, at("/second")), LFE_OK);
    UNTIL(s, s->loads == 1);
    CHECK(strstr(s->console, "a page of the web has nothing"));
    end(s);
}

/* ---- A site shown and used. ---- */

static void metal_fill(site *s) {
    extern id MTLCreateSystemDefaultDevice(void);
    id device = MTLCreateSystemDefaultDevice();
    if (!device) {
        printf("  no Metal device: lfe_view_fill is not tried\n");
        return;
    }
    typedef id (*described)(id, SEL, unsigned long, unsigned long, unsigned long, BOOL);
    typedef id (*made)(id, SEL, id);
    lfe_frame f = {.size = sizeof f};
    lfe_view_copy_pixels(s->view, &f, NULL, 0);
    /* (80 is MTLPixelFormatBGRA8Unorm, 70 RGBA8Unorm.) */
    id description = ((described)objc_msgSend)((id)objc_getClass("MTLTextureDescriptor"),
                                               sel_getUid("texture2DDescriptorWithPixelFormat:width:height:mipmapped:"),
                                               f.format == LFE_FORMAT_BGRA ? 80 : 70, f.width, f.height, 0);
    id texture = ((made)objc_msgSend)(device, sel_getUid("newTextureWithDescriptor:"), description);
    lfe_target t = {.size = sizeof t, .kind = LFE_TARGET_METAL, .width = f.width, .height = f.height, .texture = (uint64_t)(uintptr_t)texture};
    f = (lfe_frame){.size = sizeof f};
    IS(lfe_view_fill(s->view, &t, &f), LFE_OK);
    CHECK(f.dirty_count == 1 && f.dirty[0].width == f.width && f.dirty[0].height == f.height);
    f.since = f.number;
    IS(lfe_view_fill(s->view, &t, &f), LFE_NOTHING);
    ((void (*)(id, SEL))objc_msgSend)(texture, sel_getUid("release"));
}

static void used(uint32_t flags, uint32_t format) {
    forget_asked();
    site *s = site_of(flags, format);
    IS(lfe_view_open(s->view, at("/")), LFE_OK);
    /* Its address, then that it is there, with the picture. */
    UNTIL(s, s->loads == 1);
    CHECK(strcmp(s->order, "AL") == 0 && strcmp(s->address, at("/")) == 0 && strcmp(s->title, "First") == 0);
    UNTIL(s, SHOWS(s, 50, 50, 200, 0, 0));
    UNTIL(s, was_asked("GET /ran?undefined [hidden=1; mine=1]"));
    UNTIL(s, strstr(s->console, "the first page ran"));
    IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);

    /* A click, its colour, and nothing else of the picture. */
    lfe_frame before = {.size = sizeof before, .kind = LFE_SURFACE_PIXELS}, after;
    IS(lfe_view_acquire(s->view, &before), LFE_OK);
    IS(lfe_view_pointer(s->view, LFE_POINTER_MOVE, 50, 50, 0, 0), LFE_OK);
    UNTIL(s, strcmp(s->cursor, "pointer") == 0);
    click(s, 50, 50);
    UNTIL(s, SHOWS(s, 50, 50, 0, 200, 0));
    UNTIL(s, was_asked("GET /clicked"));
    after = (lfe_frame){.size = sizeof after, .kind = LFE_SURFACE_PIXELS, .since = before.number};
    IS(lfe_view_acquire(s->view, &after), LFE_OK);
    CHECK(after.number > before.number && after.dirty_count >= 1 && after.dirty[0].height <= 110);
    /* The picture held is as it was, the other is not. */
    const uint8_t *held = before.pixels + 50 * before.stride + 50 * 4, *newest = after.pixels + 50 * after.stride + 50 * 4;
    CHECK(held[format == LFE_FORMAT_BGRA ? 2 : 0] > 190 && held[1] < 10 && newest[1] > 190);
    IS(lfe_view_release(before.token), LFE_OK);
    IS(lfe_view_release(after.token), LFE_OK);
    lfe_frame surface = {.size = sizeof surface, .kind = LFE_SURFACE_IOSURFACE};
    IS(lfe_view_acquire(s->view, &surface), LFE_OK);
    CHECK(surface.surface != NULL && surface.width == 200 && surface.height == 240);
    IS(lfe_view_release(surface.token), LFE_OK);
    uint32_t alpha = 0;
    IS(lfe_view_alpha_at(s->view, 50, 50, &alpha), LFE_OK);
    CHECK(alpha == 255);
    IS(lfe_view_alpha_at(s->view, 500, 50, &alpha), LFE_OK);
    CHECK(alpha == 0);
    metal_fill(s);

    /* What is typed is read back by the server: letters, one whose character comes apart, a text, a key the page takes. */
    click(s, 100, 135);
    UNTIL(s, s->caret == 1);
    type(s, "KeyA", 0, "a");
    type(s, "KeyX", 0, "x");
    IS(lfe_view_key(s->view, LFE_KEY_DOWN, lfe_key_from_name("KeyD"), 0, NULL), LFE_OK);
    IS(lfe_view_text(s->view, "d", 1), LFE_OK);
    IS(lfe_view_key(s->view, LFE_KEY_UP, lfe_key_from_name("KeyD"), 0, NULL), LFE_OK);
    IS(lfe_view_text(s->view, "\xC3\xA9 !", 4), LFE_OK);
    UNTIL(s, was_asked("GET /typed?ad%C3%A9%20! "));
    CHECK(!was_asked("GET /typed?ax"));
    type(s, "Backspace", 0, NULL);
    IS(lfe_view_compose(s->view, "\xE3\x81\xAB", 3, 0, 3), LFE_OK);
    IS(lfe_view_text(s->view, "\xE6\x97\xA5", 3), LFE_OK);
    UNTIL(s, was_asked("GET /typed?ad%C3%A9%20%E6%97%A5 "));
    type(s, "Enter", 0, "\r");
    UNTIL(s, was_asked("GET /enter"));
    /* All of it, copied then replaced by a paste. */
    type(s, "KeyA", LFE_MOD_SUPER, "a");
    type(s, "KeyC", LFE_MOD_SUPER, "c");
    UNTIL(s, s->copies == 1);
    CHECK(strcmp(s->copied, "ad\xC3\xA9 \xE6\x97\xA5") == 0);
    IS(lfe_view_clipboard(s->view, "pasted", 6), LFE_OK);
    type(s, "KeyV", LFE_MOD_SUPER, "v");
    UNTIL(s, was_asked("GET /typed?pasted "));
    CHECK(!was_asked("pastedpasted") && !was_asked("pastedv"));
    IS(lfe_view_wheel(s->view, 100, 100, 0, 30, LFE_WHEEL_PIXELS, 0), LFE_OK);
    UNTIL(s, was_asked("GET /wheel?0&30 "));
    IS(lfe_view_wheel(s->view, 100, 100, 0, 1, LFE_WHEEL_NOTCHES, 0), LFE_OK);
    UNTIL(s, was_asked("GET /wheel?0&100 "));
    /* (Pushed past its end, the page comes back, as in a browser: its pictures follow one another for a while.) */
    IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);

    /* Another size, at another fineness. */
    IS(lfe_view_resize(s->view, 300, 260, 2), LFE_OK);
    uint32_t width = 0, height = 0;
    UNTIL(s, near(colour(s, 100, 100, &width, &height), 0, 200, 0) && width == 600 && height == 520);
    UNTIL(s, was_asked("GET /size?300x260@2 "));
    CHECK(SHOWS(s, 590, 510, 255, 255, 255) && SHOWS(s, 190, 190, 0, 200, 0));
    IS(lfe_view_resize(s->view, 200, 240, 1), LFE_OK);
    UNTIL(s, (colour(s, 0, 0, &width, &height), width == 200 && height == 240));

    /* A link to a file, one to a new window: the application is told, the page stays. */
    click(s, 150, 60);
    UNTIL(s, s->opens == 1);
    CHECK(strcmp(s->opened, at("/file.zip")) == 0);
    click(s, 150, 85);
    UNTIL(s, s->opens == 2);
    CHECK(strcmp(s->opened, "https://example.com/new") == 0);
    /* (On a busy Mac the first picture of another size may lack a box of the page, for a tenth of a second.) */
    UNTIL(s, SHOWS(s, 50, 50, 0, 200, 0));
    CHECK(s->loads == 1);

    /* A link: where it goes, then its address with its picture. */
    s->order[0] = 0;
    click(s, 150, 10);
    UNTIL(s, s->loads == 2);
    CHECK(strcmp(s->order, "NAL") == 0 && strcmp(s->navigate, at("/second")) == 0 && strcmp(s->address, at("/second")) == 0);
    CHECK(SHOWS(s, 50, 50, 10, 20, 200) && strcmp(s->title, "Second") == 0 && s->caret == 0 && strcmp(s->cursor, "default") == 0);
    CHECK(was_asked("GET /second [hidden=1; mine=1]"));

    /* A form, and a way through another address. */
    IS(lfe_view_open(s->view, at("/")), LFE_OK);
    UNTIL(s, s->loads == 3);
    click(s, 100, 215);
    UNTIL(s, s->loads == 4);
    CHECK(was_asked("POST /form [hidden=1; mine=1] who=Ada+%26+Bob") && strcmp(s->address, at("/form")) == 0);
    CHECK(SHOWS(s, 50, 50, 200, 120, 10));
    IS(lfe_view_open(s->view, at("/moved")), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
    CHECK(SHOWS(s, 50, 50, 10, 20, 200));
    UNTIL(s, strcmp(s->address, at("/second?from=moved")) == 0);
    CHECK(s->failed == 0);
    CHECK(children(NULL) == 1);
    end(s);
    CHECK(no_child_is_left());
}

static void run_by_the_application(const char *folder) {
    (void)folder;
    used(0, LFE_FORMAT_BGRA);
}

static void run_by_the_library(const char *folder) {
    (void)folder;
    used(LFE_VIEW_THREADED, LFE_FORMAT_RGBA);
}

/* ---- Pages of the application's own, before and after. ---- */

static void own(const char *folder) {
    char path[1024];
    snprintf(path, sizeof path, "%s/own.html", folder);
    FILE *f = fopen(path, "w");
    fputs("<!doctype html><title>Own</title><body style='margin:0;background:rgb(120,0,120)'>"
          "<div style='position:absolute;width:50px;height:50px;background:rgb(1,2,3);cursor:pointer'></div>"
          "<script>lilyframe.provide({ twice: (n) => n * 2 }); lilyframe.values.size = 1</script>", f);
    fclose(f);
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_of(threaded ? LFE_VIEW_THREADED : 0, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, path), LFE_OK);
        UNTIL(s, SHOWS(s, 150, 150, 120, 0, 120));
        CHECK(s->addresses == 0);
        IS(lfe_view_pointer(s->view, LFE_POINTER_MOVE, 20, 20, 0, 0), LFE_OK);
        UNTIL(s, strcmp(s->cursor, "pointer") == 0);

        /* The picture stays until the site's first: no other is seen in between. */
        IS(lfe_view_open(s->view, at("/second")), LFE_OK);
        int between = 0;
        for (double end = now() + PATIENCE; s->loads < 2 && now() < end; rest(1)) {
            look(s);
            uint32_t c = colour(s, 150, 150, NULL, NULL);
            between += !near(c, 120, 0, 120) && !near(c, 10, 20, 200);
        }
        CHECK(s->loads == 2 && between == 0 && SHOWS(s, 150, 150, 10, 20, 200) && strcmp(s->address, at("/second")) == 0);
        CHECK(strcmp(s->cursor, "default") == 0 && children(NULL) == 1);

        /* And back: the page has what is shared again, the process of the site is gone. */
        IS(lfe_view_open(s->view, path), LFE_OK);
        uint32_t call = 0, length = 0;
        IS(lfe_view_call(s->view, "twice", "[21]", 4, &call), LFE_OK);
        between = 0;
        for (double end = now() + PATIENCE; s->loads < 3 && now() < end; rest(1)) {
            look(s);
            uint32_t c = colour(s, 150, 150, NULL, NULL);
            between += !near(c, 120, 0, 120) && !near(c, 10, 20, 200);
        }
        CHECK(s->loads == 3 && between == 0 && strcmp(s->title, "Own") == 0);
        /* The address is no more whose page is there: that is told once, before the page. */
        CHECK(s->addresses == 2 && s->address[0] == 0 && s->ways == 0);
        CHECK(strcmp(s->order + strlen(s->order) - 2, "AL") == 0);
        UNTIL(s, SHOWS(s, 150, 150, 120, 0, 120) && SHOWS(s, 20, 20, 1, 2, 3));
        char answer[64] = "";
        IS(lfe_view_result(s->view, call, 20000, answer, sizeof answer, &length), LFE_OK);
        CHECK(strcmp(answer, "42") == 0);
        CHECK(no_child_is_left());

        /* An own page that cannot be opened leaves the site there, alive; an address that cannot, the site too. */
        IS(lfe_view_open(s->view, at("/")), LFE_OK);
        UNTIL(s, s->loads == 4);
        char gone[1100];
        snprintf(gone, sizeof gone, "%s/nowhere", folder);
        IS(lfe_view_load_folder(s->view, gone, "index.html"), LFE_OK);
        UNTIL(s, s->failed == 1);
        IS(lfe_view_load_folder(s->view, folder, "nowhere.html"), LFE_OK);
        UNTIL(s, s->failed == 2);
        CHECK(strstr(s->why, "/nowhere.html is not there") && !strchr(s->why, '\\'));
        IS(lfe_view_open(s->view, "http://127.0.0.1:1/"), LFE_OK);
        UNTIL(s, s->failed == 3);
        IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 20000), LFE_LOAD_FAILED);
        click(s, 50, 50);
        UNTIL(s, SHOWS(s, 50, 50, 0, 200, 0));

        /* Asked one after the other without waiting: the last one is there, and it is the last one's answer that is waited for. */
        IS(lfe_view_open(s->view, at("/second")), LFE_OK);
        IS(lfe_view_open(s->view, path), LFE_OK);
        IS(lfe_view_open(s->view, at("/late")), LFE_OK);
        IS(lfe_view_open(s->view, at("/form")), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
        CHECK(SHOWS(s, 150, 150, 200, 120, 10));
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
        end(s);
        CHECK(no_child_is_left());
    }
}

/* An own page's questions are answered to the page that asked them, and to no other, whatever is loaded in between. */
static void answers(const char *folder) {
    char path[1024], gone[1100];
    snprintf(path, sizeof path, "%s/asks.html", folder);
    snprintf(gone, sizeof gone, "%s/nowhere", folder);
    FILE *f = fopen(path, "w");
    fputs("<!doctype html><title>waits</title><script>const who = location.search || '?first';"
          "const ask = () => lilyframe.app.price(who).then((n) => { document.title = who + ' ' + n }); ask();"
          "lilyframe.onmessage = (m) => { if (m === 'ask') ask(); else location.href = m };</script>", f);
    fclose(f);
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_of(threaded ? LFE_VIEW_THREADED : 0, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, path), LFE_OK);
        UNTIL(s, strcmp(s->question, "price=[\"?first\"]") == 0);
        uint32_t first = s->ask;
        /* The page went to another of its site, which asks its own first question. */
        IS(lfe_view_post(s->view, "\"asks.html?second\"", 18), LFE_OK);
        UNTIL(s, strcmp(s->question, "price=[\"?second\"]") == 0);
        uint32_t second = s->ask;
        IS(lfe_view_answer(s->view, first, "\"for the first\"", 15, NULL), LFE_INVALID_ARGUMENT);
        run_for(s, 0.3);
        CHECK(strcmp(s->title, "waits") == 0);
        IS(lfe_view_answer(s->view, second, "\"for the second\"", 16, NULL), LFE_OK);
        UNTIL(s, strcmp(s->title, "?second for the second") == 0);
        IS(lfe_view_answer(s->view, second, "1", 1, NULL), LFE_INVALID_ARGUMENT);

        /* A load that opens nothing: the page stays, asks and is answered. */
        s->question[0] = 0;
        IS(lfe_view_load_folder(s->view, gone, "index.html"), LFE_OK);
        UNTIL(s, s->failed == 1);
        IS(lfe_view_post(s->view, "\"ask\"", 5), LFE_OK);
        UNTIL(s, s->question[0] != 0);
        IS(lfe_view_answer(s->view, s->ask, "\"after all\"", 11, NULL), LFE_OK);
        UNTIL(s, strcmp(s->title, "?second after all") == 0);

        /* A page of the web has no question, and none of the page's before is answered to it, nor to the one after. */
        s->question[0] = 0;
        IS(lfe_view_post(s->view, "\"ask\"", 5), LFE_OK);
        UNTIL(s, s->question[0] != 0);
        uint32_t last = s->ask;
        IS(lfe_view_open(s->view, at("/second")), LFE_OK);
        UNTIL(s, strcmp(s->title, "Second") == 0);
        IS(lfe_view_answer(s->view, last, "1", 1, NULL), LFE_INVALID_ARGUMENT);
        end(s);
        CHECK(no_child_is_left());
    }
}

/* ---- What a site has of the application. ---- */

static atomic_int uses, prices, running, taken_back;
static char compiler[2048]; /* $LILYFRAME_FROG, when it was named */
static char used_with[256];
static uint32_t left_to_answer;

/* What this process holds, in MB. */
static double held(void) {
    struct rusage_info_v4 r;
    if (proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&r) != 0) return 0;
    return (double)r.ri_phys_footprint / 1048576.0;
}

/* `use` answers "done", and fails when it is given "fail"; `price` is never given to a site here; `moves` opens another page, then answers; `slow` takes its time;
 * `takes` takes `slow` back from another view; `leaves` opens an address nobody is at, and answers later. */
static void application(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)length;
    if (strcmp(name, "use") == 0 && strcmp(arguments, "[\"fail\"]") == 0) {
        IS(lfe_reply_error(reply, "cannot open /a/file"), LFE_OK);
    } else if (strcmp(name, "use") == 0) {
        uses++;
        keep(used_with, sizeof used_with, arguments);
        IS(lfe_reply_json(reply, "\"done\"", 6), LFE_OK);
    } else if (strcmp(name, "moves") == 0) {
        IS(lfe_view_open(*(lfe_view *)context, at2("/bound?moved")), LFE_OK);
        IS(lfe_reply_json(reply, "\"for the page before\"", 21), LFE_OK);
    } else if (strcmp(name, "slow") == 0) {
        running = 1;
        rest(400);
        running = 0;
    } else if (strcmp(name, "leaves") == 0) {
        IS(lfe_view_open(*(lfe_view *)context, "http://127.0.0.1:1/"), LFE_OK);
        IS(lfe_reply_later(reply, &left_to_answer), LFE_OK);
    } else if (strcmp(name, "takes") == 0) {
        taken_back = (int)lfe_view_define(*(lfe_view *)context, "slow", NULL, NULL) + 100 * running;
    } else {
        prices++;
    }
}

/* A view whose application has functions and values for its own pages; `use`, `ask` and `health`, `size` are for a site. */
static site *site_with(uint32_t flags) {
    site *s = site_of(flags, LFE_FORMAT_BGRA);
    IS(lfe_view_define(s->view, "use", application, NULL), LFE_OK);
    IS(lfe_view_define(s->view, "price", application, NULL), LFE_OK);
    IS(lfe_view_define(s->view, "moves", application, &s->view), LFE_OK);
    uses = prices = 0;
    return s;
}

static uint32_t given(site *s, const char *origin) { return lfe_view_allow(s->view, origin, "use ask", "health size"); }

/* What a call or a script answers; what it fails with, after a "!". */
static const char *answered(site *s, uint32_t call) {
    static char answer[4096];
    uint32_t length = 0, status = lfe_view_result(s->view, call, 30000, answer + 1, sizeof answer - 1, &length);
    if (status == LFE_OK) return answer + 1;
    answer[0] = '!';
    lfe_last_error(answer + 1, sizeof answer - 1, NULL);
    return answer;
}

static const char *runs(site *s, const char *script) {
    uint32_t call = 0;
    IS(lfe_view_run(s->view, NULL, script, (uint32_t)strlen(script), &call), LFE_OK);
    return answered(s, call);
}

static const char *calls(site *s, const char *function, const char *arguments) {
    uint32_t call = 0;
    IS(lfe_view_call(s->view, function, arguments, (uint32_t)strlen(arguments), &call), LFE_OK);
    return answered(s, call);
}

static void is_text(const char *got, const char *wanted, int whole, const char *what, int line) {
    checks++;
    if (whole ? strcmp(got, wanted) == 0 : strstr(got, wanted) != NULL) return;
    if (failures++ < 40) printf("  line %d: %s is %.300s, not %s\n", line, what, got, wanted);
}
#define SAYS(what, wanted) is_text((what), (wanted), 1, #what, __LINE__)
#define HAS(what, wanted) is_text((what), (wanted), 0, #what, __LINE__)

static int64_t whole(site *s, const char *name) {
    int64_t value = -1;
    IS(lfe_view_get_int(s->view, name, &value), LFE_OK);
    return value;
}

static int count(const char *in, const char *what) {
    int n = 0;
    for (const char *at = in; (at = strstr(at, what)); at++) n++;
    return n;
}

/* Opens an address and waits for its picture, all it said forgotten before. */
static void show(site *s, const char *address) {
    int loads = s->loads;
    s->said[0] = s->console[0] = 0;
    IS(lfe_view_open(s->view, address), LFE_OK);
    UNTIL(s, s->loads > loads && strcmp(s->address, address) == 0);
}

/* The page goes elsewhere by itself. */
static void leave_for(site *s, const char *address) {
    char script[2200];
    int loads = s->loads;
    s->said[0] = s->console[0] = 0;
    snprintf(script, sizeof script, "location.href = '%s'", address);
    IS(lfe_view_run(s->view, NULL, script, (uint32_t)strlen(script), NULL), LFE_OK);
    UNTIL(s, s->loads > loads && strcmp(s->address, address) == 0);
}

/* A site that is allowed has what it is given, both ways, and nothing else. */
static void allowed(const char *folder) {
    (void)folder;
    for (int threaded = 0; threaded < 2; threaded++) {
        forget_asked();
        site *s = site_with(threaded ? LFE_VIEW_THREADED : 0);
        IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
        IS(lfe_view_set_text(s->view, "token", "secret", 6), LFE_OK);
        IS(given(s, at("")), LFE_OK);
        IS(lfe_view_open(s->view, at("/bound")), LFE_OK);
        /* (Asked before it is there: it is the opened address's.) */
        SAYS(calls(s, "twice", "[21]"), "42");
        UNTIL(s, s->loads == 1 && strstr(s->said, "{\"health\":3}\n"));
        UNTIL(s, was_asked("GET /has?object"));
        CHECK(strstr(s->order, "AL"));

        /* The application's function, then the page's. */
        click(s, 20, 20);
        UNTIL(s, strstr(s->said, "{\"used\":\"done\"}\n"));
        CHECK(uses == 1 && strcmp(used_with, "[\"Sword\",2]") == 0);
        SAYS(calls(s, "slow", "[7]"), "[7,null]");
        HAS(calls(s, "fails", "[]"), "!not today");
        /* What the page does not provide is not called, though it has a function of that name. */
        SAYS(runs(s, "secret()"), "\"secret\"");
        HAS(calls(s, "secret", "[]"), "no function secret");

        /* A function of the application's without a body: an event, answered later. */
        uint32_t call = 0;
        IS(lfe_view_run(s->view, at(""), "lilyframe.app.ask({ a: 1 })", 27, &call), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[{\"a\":1}]") == 0);
        IS(lfe_view_answer(s->view, s->ask, "[4]", 3, NULL), LFE_OK);
        SAYS(answered(s, call), "[4]");
        IS(lfe_view_run(s->view, at(""), "lilyframe.app.ask(2)", 20, &call), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[2]") == 0);
        IS(lfe_view_answer(s->view, s->ask, NULL, 0, "no room in /a/folder"), LFE_OK);
        /* Why a function failed is for the application alone, told at once or later, to a page that waits for it or not. */
        const char *why = answered(s, call);
        CHECK(*why == '!' && strstr(why, "ask failed") && !strstr(why, "folder"));
        why = runs(s, "lilyframe.app.use('fail')");
        CHECK(*why == '!' && strstr(why, "use failed") && !strstr(why, "file"));
        UNTIL(s, strstr(s->console, "ask: no room in /a/folder\n") && strstr(s->console, "use: cannot open /a/file\n"));
        s->console[0] = 0;
        SAYS(runs(s, "lilyframe.app.use('fail'); 0"), "0");
        UNTIL(s, strstr(s->console, "use: cannot open /a/file\n"));
        /* One it is not given is not called, and is no event. */
        HAS(runs(s, "lilyframe.app.price(1)"), "no function price");
        HAS(runs(s, "lilyframe.app.nobody(1)"), "no function nobody");
        UNTIL(s, strstr(s->console, "no function price (") && strstr(s->console, "no function nobody ("));
        CHECK(prices == 0 && strcmp(s->question, "ask=[2]") == 0);

        /* Messages and styles. */
        IS(lfe_view_post(s->view, "{\"a\":[1,\"\xC3\xA9\"]}", 14), LFE_OK);
        UNTIL(s, strstr(s->said, "{\"echo\":{\"a\":[1,\"\xC3\xA9\"]}}\n"));
        IS(lfe_view_style(s->view, "--accent", "rgb(1, 2, 3)"), LFE_OK);
        SAYS(runs(s, "document.documentElement.style.getPropertyValue('--accent')"), "\"rgb(1, 2, 3)\"");

        /* Values: those named, no other; what the page writes is its own, and the application's word is the last. */
        SAYS(runs(s, "[typeof lilyframe.values.token, Object.keys(lilyframe.values)]"), "[\"undefined\",[\"health\"]]");
        IS(lfe_view_set_int(s->view, "health", 4), LFE_OK);
        UNTIL(s, strstr(s->said, "{\"health\":4}\n"));
        SAYS(runs(s, "lilyframe.values.health = 9; lilyframe.values.size = 'big'; lilyframe.values.token = 'mine'; 0"), "0");
        UNTIL(s, strstr(s->said, "\nhealth=9\n") && strstr(s->said, "\nsize=\"big\"\n"));
        CHECK(whole(s, "health") == 9 && !strstr(s->said, "token="));
        UNTIL(s, strstr(s->console, "value token"));
        char text[64];
        uint32_t length = 0;
        IS(lfe_view_get_text(s->view, "token", text, sizeof text, &length), LFE_OK);
        SAYS(text, "secret");
        IS(lfe_view_set_int(s->view, "health", 4), LFE_OK);
        CHECK(whole(s, "health") == 4);
        SAYS(runs(s, "lilyframe.values.health"), "4");
        CHECK(whole(s, "health") == 4);
        /* One it is not given is named, once. */
        s->console[0] = 0;
        IS(lfe_view_set_int(s->view, "mana", 1), LFE_OK);
        IS(lfe_view_set_int(s->view, "mana", 2), LFE_OK);
        SAYS(runs(s, "'mana' in lilyframe.values"), "false");
        UNTIL(s, strstr(s->console, "mana"));
        IS(lfe_view_set_int(s->view, "mana", 3), LFE_OK);
        run_for(s, 0.2);
        CHECK(count(s->console, "value mana") == 1);

        /* The attributes of an own page say nothing here. */
        SAYS(runs(s, "document.querySelector('b').textContent"), "\"none\"");
        click(s, 125, 25);
        run_for(s, 0.3);
        CHECK(uses == 1);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
        end(s);
        CHECK(no_child_is_left());
    }
}

/* Every other site has nothing, and it is said which name was missing. */
static void others(const char *folder) {
    (void)folder;
    forget_asked();
    site *s = site_with(0);
    IS(given(s, at("")), LFE_OK);
    char local[64], shown[64];
    snprintf(local, sizeof local, "http://localhost:%u/bound", port);
    const char *address[] = {at2("/bound"), local};
    for (int i = 0; i < 2; i++) {
        show(s, address[i]);
        snprintf(shown, sizeof shown, "%.*s", (int)(strlen(address[i]) - 6), address[i]);
        SAYS(runs(s, "[typeof lilyframe, 'lilyframe' in globalThis]"), "[\"undefined\",false]");
        IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
        IS(lfe_view_post(s->view, "1", 1), LFE_OK);
        IS(lfe_view_style(s->view, "--accent", "red"), LFE_OK);
        HAS(calls(s, "twice", "[1]"), "the application allows");
        SAYS(runs(s, "document.documentElement.style.getPropertyValue('--accent')"), "\"\"");
        look(s);
        CHECK(count(s->console, "a page of the web has nothing") == 1 && strstr(s->console, "the application allows"));
        HAS(s->console, shown);
        CHECK(uses == 0 && s->said[0] == 0);
    }
    CHECK(!was_asked("GET /has?object"));

    /* What is no origin, no name, too many. */
    static const char *WRONG[] = {"", "*", "https://*", "https://*.com", "https://*.1.2.3", "http://example.com", "http://*.localhost",
                                  "http://app.localhost", "https://example.com/", "https://example.com/docs", "https://a@example.com",
                                  "example.com", "file:///", "https://example.com:0x50", "https://example.com ", NULL};
    for (size_t i = 0; i < sizeof WRONG / sizeof *WRONG; i++) IS(lfe_view_allow(s->view, WRONG[i], "", ""), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(s->view, "https://example.com", "use;", ""), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(s->view, "https://example.com", "use", "a\"b"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(s->view + 100, "https://example.com", "use", NULL), LFE_INVALID_VIEW);
    char origin[64];
    for (int i = 0; i < 255; i++) {
        snprintf(origin, sizeof origin, "https://*.s%d.example.com", i);
        IS(lfe_view_allow(s->view, origin, "", NULL), LFE_OK);
    }
    IS(lfe_view_allow(s->view, "https://one.more", "", NULL), LFE_TOO_MANY);
    IS(lfe_view_allow(s->view, origin, NULL, NULL), LFE_OK);
    IS(lfe_view_allow(s->view, "https://one.more", "", NULL), LFE_OK);
    /* 1024 names, as long as a name may be; one more. */
    static char names[1025 * 257 + 1];
    for (int i = 0; i < 1025; i++) snprintf(names + i * 257, 258, "n%0255d ", i);
    IS(lfe_view_allow(s->view, "https://one.more", names, NULL), LFE_INVALID_ARGUMENT);
    names[1024 * 257 - 1] = 0;
    IS(lfe_view_allow(s->view, "https://one.more", names, names), LFE_OK);
    static char many[1025 * 2 + 1];
    for (int i = 0; i < 1025; i++) memcpy(many + i * 2, "a ", 3);
    IS(lfe_view_allow(s->view, "https://one.more", many, NULL), LFE_OK);
    static char short_names[1025 * 6 + 1];
    for (int i = 0; i < 1025; i++) snprintf(short_names + i * 6, 7, "n%04d ", i);
    IS(lfe_view_allow(s->view, "https://one.more", short_names, NULL), LFE_TOO_MANY);
    end(s);
    s = site_of(LFE_VIEW_NO_SCRIPTS, LFE_FORMAT_BGRA);
    IS(lfe_view_allow(s->view, "https://example.com", "", NULL), LFE_UNSUPPORTED);
    end(s);
    CHECK(no_child_is_left());
}

/* From page to page: made anew each time, by the address the library fetched. */
static void links(const char *folder) {
    (void)folder;
    forget_asked();
    site *s = site_with(LFE_VIEW_THREADED);
    IS(given(s, at("")), LFE_OK);
    IS(lfe_view_open(s->view, at("/bound")), LFE_OK);
    IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
    UNTIL(s, s->loads == 1 && strstr(s->said, "{\"health\":3}\n"));

    /* The same document at another address: all of it goes on. */
    uint32_t call = 0;
    IS(lfe_view_call(s->view, "never", "[]", 2, &call), LFE_OK);
    SAYS(runs(s, "history.pushState(0, '', '/bound?deep'); lilyframe.values.health = 8; 0"), "0");
    UNTIL(s, strcmp(s->address, at("/bound?deep")) == 0 && strstr(s->said, "health=8\n"));
    CHECK(whole(s, "health") == 8 && s->loads == 1);
    SAYS(calls(s, "twice", "[4]"), "8");
    IS(lfe_view_result(s->view, call, 0, NULL, 0, NULL), LFE_TIMEOUT);

    /* A link in the site: another page, with the application's values, and nothing of the one before. */
    leave_for(s, at("/bound?2"));
    HAS(answered(s, call), "the page was replaced");
    UNTIL(s, strstr(s->said, "{\"health\":3}\n"));
    CHECK(whole(s, "health") == 3 && s->navigations == 1);
    SAYS(calls(s, "twice", "[5]"), "10");
    click(s, 20, 20);
    UNTIL(s, strstr(s->said, "{\"used\":\"done\"}\n"));

    /* To a site that has nothing; the values wait for a return. */
    SAYS(runs(s, "lilyframe.values.health = 7; 0"), "0");
    UNTIL(s, strstr(s->said, "health=7\n"));
    IS(lfe_view_call(s->view, "never", "[]", 2, &call), LFE_OK);
    leave_for(s, at2("/bound?3"));
    HAS(answered(s, call), "the page was replaced");
    CHECK(whole(s, "health") == 3 && s->said[0] == 0);
    CHECK(!strstr(s->console, "the application allows"));
    SAYS(runs(s, "typeof lilyframe"), "\"undefined\"");
    HAS(calls(s, "twice", "[1]"), at2(""));
    IS(lfe_view_set_int(s->view, "health", 5), LFE_OK);
    UNTIL(s, count(s->console, "the application allows") == 1);
    s->said[0] = 0;
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/bound?2")) == 0 && strstr(s->said, "{\"health\":5}\n"));
    SAYS(calls(s, "twice", "[6]"), "12");

    /* A server that sends elsewhere: the last address counts. */
    char to[4200];
    snprintf(to, sizeof to, "%s%s", at("/to?"), at2("/bound?4"));
    IS(lfe_view_open(s->view, to), LFE_OK);
    UNTIL(s, strcmp(s->address, at2("/bound?4")) == 0);
    SAYS(runs(s, "typeof lilyframe"), "\"undefined\"");
    snprintf(to, sizeof to, "%s%s", at2("/to?"), at("/bound?5"));
    IS(lfe_view_open(s->view, to), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/bound?5")) == 0);
    SAYS(calls(s, "twice", "[7]"), "14");
    end(s);
    CHECK(no_child_is_left());
}

/* A frame has nothing, even in a page that has; nor has what is no page, or is shut by its server. */
static void documents(const char *folder) {
    (void)folder;
    forget_asked();
    site *s = site_with(0);
    IS(given(s, at("")), LFE_OK);
    show(s, at("/frames"));
    SAYS(runs(s, "typeof lilyframe"), "\"object\"");
    UNTIL(s, was_asked("GET /framed-has?same&undefined&"));
    UNTIL(s, was_asked("GET /framed-has?other&undefined&"));
    CHECK(!was_asked("GET /framed-has?other&undefined&object"));
    static const struct {
        const char *path;
        int bound;
    } PAGES[] = {{"/plain", 0}, {"/shut", 0}, {"/shut-still", 0}, {"/shut-same", 1}, {"/xhtml", 1}, {"/nothing", 1}};
    for (size_t i = 0; i < sizeof PAGES / sizeof *PAGES; i++) {
        show(s, at(PAGES[i].path));
        SAYS(runs(s, "typeof lilyframe"), PAGES[i].bound ? "\"object\"" : "\"undefined\"");
        IS(lfe_view_set_int(s->view, "health", 1), LFE_OK);
        IS(lfe_view_run(s->view, at(""), "1", 1, NULL), PAGES[i].bound ? LFE_OK : LFE_NOTHING);
        if (!PAGES[i].bound) HAS(calls(s, "twice", "[1]"), "whatever its address");
        look(s);
        CHECK(count(s->console, "a page of the web has nothing") == !PAGES[i].bound);
    }
    end(s);
    CHECK(no_child_is_left());
}

/* Given while the page is there, taken back, given again. */
static void taken(const char *folder) {
    (void)folder;
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_with(threaded ? LFE_VIEW_THREADED : 0);
        show(s, at("/bound"));
        SAYS(runs(s, "typeof lilyframe"), "\"undefined\"");
        IS(lfe_view_set_int(s->view, "health", 3), LFE_OK);
        IS(given(s, at("")), LFE_OK);
        SAYS(runs(s, "[typeof lilyframe, lilyframe.values.health]"), "[\"object\",3]");
        SAYS(runs(s, "lilyframe.provide({ never: () => new Promise(() => {}), twice: (n) => n * 2 }); lilyframe.app.use(1)"), "\"done\"");
        SAYS(calls(s, "twice", "[3]"), "6");
        CHECK(uses == 1);
        SAYS(runs(s, "lilyframe.values.size = 5; 0"), "0");
        UNTIL(s, strstr(s->said, "size=5\n"));
        /* Deeper than anything is taken: whoever waits is told. */
        const char *deep = "globalThis.deep = []; for (let i = 0; i < 128; i++) deep = [deep]; lilyframe.provide({ deep: () => deep });"
                           " lilyframe.values.size = deep; lilyframe.app.use(deep)";
        HAS(runs(s, deep), "!the call of use is lost: it is not JSON, or it is nested past 128 levels");
        HAS(calls(s, "deep", "[]"), "!its answer is lost: it is not JSON, or it is nested past 128 levels");
        UNTIL(s, strstr(s->console, "the value size the page wrote is lost"));
        CHECK(uses == 1 && whole(s, "size") == 5);

        /* All of it back: what waits fails, what comes is not run, what it wrote is gone. */
        uint32_t call = 0, script = 0;
        IS(lfe_view_call(s->view, "never", "[]", 2, &call), LFE_OK);
        IS(lfe_view_run(s->view, NULL, "new Promise((f) => { globalThis.free = f })", 43, &script), LFE_OK);
        SAYS(runs(s, "typeof free"), "\"function\"");
        IS(lfe_view_allow(s->view, at(""), NULL, NULL), LFE_OK);
        int64_t size = 0;
        IS(lfe_view_get_int(s->view, "size", &size), LFE_NOTHING);
        HAS(answered(s, call), "nothing any more");
        s->said[0] = s->console[0] = 0;
        HAS(runs(s, "lilyframe.postMessage('late'); lilyframe.values.size = 6; lilyframe.app.use(2)"), "nothing any more");
        HAS(calls(s, "twice", "[3]"), "the application allows");
        IS(lfe_view_set_int(s->view, "health", 4), LFE_OK);
        SAYS(runs(s, "free(11); lilyframe.values.health"), "3");
        SAYS(answered(s, script), "11");
        CHECK(uses == 1 && s->said[0] == 0);

        /* Less than before: messages and one value. */
        IS(lfe_view_allow(s->view, at(""), "", "health"), LFE_OK);
        SAYS(runs(s, "lilyframe.values.health"), "4");
        HAS(runs(s, "lilyframe.app.use(3)"), "no function use");
        IS(lfe_view_run(s->view, NULL, "lilyframe.postMessage('again')", 30, NULL), LFE_OK);
        UNTIL(s, strstr(s->said, "\"again\"\n"));
        CHECK(uses == 1);
        end(s);
        CHECK(no_child_is_left());
    }
}

/* A function that runs as it is taken back has returned once it is; and none is called after. */
static void over(const char *folder) {
    (void)folder;
    const char *slow = "lilyframe.app.slow(); 0";
    site *s = site_with(LFE_VIEW_THREADED);
    for (int how = 0; how < 4; how++) {
        IS(lfe_view_define(s->view, "slow", application, NULL), LFE_OK);
        IS(lfe_view_allow(s->view, at(""), "slow", NULL), LFE_OK);
        show(s, at("/bound"));
        IS(lfe_view_run(s->view, NULL, slow, (uint32_t)strlen(slow), NULL), LFE_OK);
        UNTIL(s, running);
        double start = now();
        IS(how == 0   ? lfe_view_allow(s->view, at(""), NULL, NULL)
           : how == 1 ? lfe_view_define(s->view, "slow", NULL, NULL)
           : how == 2 ? lfe_view_open(s->view, at2("/bound"))
                      : lfe_view_load_html(s->view, "<title>own</title>", 18),
           LFE_OK);
        CHECK(!running && now() - start < 5);
    }

    /* From inside another view's function, it cannot be waited for: this is said, and it is not called again. */
    site *other = site_with(LFE_VIEW_THREADED);
    IS(lfe_view_define(other->view, "takes", application, &s->view), LFE_OK);
    IS(lfe_view_allow(other->view, at2(""), "takes", NULL), LFE_OK);
    show(other, at2("/bound"));
    IS(lfe_view_define(s->view, "slow", application, NULL), LFE_OK);
    show(s, at("/bound"));
    IS(lfe_view_run(s->view, NULL, slow, (uint32_t)strlen(slow), NULL), LFE_OK);
    UNTIL(s, running);
    taken_back = -1;
    HAS(runs(other, "lilyframe.app.takes()"), "null");
    CHECK(taken_back == 100 + LFE_BUSY);
    IS(lfe_view_define(s->view, "slow", NULL, NULL), LFE_OK);
    CHECK(!running);
    HAS(runs(other, "lilyframe.app.takes()"), "null");
    CHECK(taken_back == LFE_OK);
    end(other);

    /* A site that never stops calling and writing, given and taken back: nothing of it after. */
    const char *without_end = "let n = 0; setInterval(() => { for (let i = 0; i < 20; i++) try { lilyframe.values.size = ++n;"
                              " lilyframe.app.use(n).catch(() => {}); lilyframe.postMessage(n) } catch {} }, 0); 0";
    IS(given(s, at("")), LFE_OK);
    show(s, at("/bound?without-end"));
    SAYS(runs(s, without_end), "0");
    int64_t size = 0;
    for (int i = 0; i < 60; i++) {
        IS(given(s, at("")), LFE_OK);
        int before = uses;
        UNTIL(s, uses > before && lfe_view_get_int(s->view, "size", &size) == LFE_OK);
        IS(lfe_view_allow(s->view, at(""), NULL, NULL), LFE_OK);
        before = uses;
        IS(lfe_view_get_int(s->view, "size", &size), LFE_NOTHING);
        s->said[0] = 0;
        run_for(s, 0.005);
        CHECK(uses == before && s->said[0] == 0);
        IS(lfe_view_get_int(s->view, "size", &size), LFE_NOTHING);
    }
    end(s);
    CHECK(no_child_is_left());
}

/* Between pages: a call of the one before, an answer to it, reach no other, own pages and sites alike. */
static void between(const char *folder) {
    char path[1024];
    snprintf(path, sizeof path, "%s/asks-too.html", folder);
    FILE *f = fopen(path, "w");
    fputs("<!doctype html><title>own</title><script>lilyframe.app.ask('own')"
          ".then((v) => { document.title = 'own ' + v }, (e) => { document.title = 'refused: ' + e.message })</script>", f);
    fclose(f);
    char wrong[1024];
    snprintf(wrong, sizeof wrong, "%s/wrong.fletx", folder);
    f = fopen(wrong, "w");
    fputs("this is no page", f);
    fclose(f);
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_with(threaded ? LFE_VIEW_THREADED : 0);
        IS(lfe_view_allow(s->view, at(""), "use ask moves", NULL), LFE_OK);
        IS(lfe_view_allow(s->view, at2(""), "use ask", NULL), LFE_OK);

        /* An own page asks, then a site its own first question. */
        const char *ask = "lilyframe.app.ask('site')";
        IS(lfe_view_open(s->view, path), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[\"own\"]") == 0);
        uint32_t before = s->ask, call = 0;
        show(s, at("/bound"));
        IS(lfe_view_run(s->view, at(""), ask, (uint32_t)strlen(ask), &call), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[\"site\"]") == 0);
        IS(lfe_view_answer(s->view, before, "\"the own page's\"", 16, NULL), LFE_INVALID_ARGUMENT);
        run_for(s, 0.2);
        IS(lfe_view_result(s->view, call, 0, NULL, 0, NULL), LFE_TIMEOUT);
        IS(lfe_view_answer(s->view, s->ask, "1", 1, NULL), LFE_OK);
        SAYS(answered(s, call), "1");

        /* A site, then another: the same number of a question, the same functions. */
        s->question[0] = 0;
        IS(lfe_view_run(s->view, at(""), ask, (uint32_t)strlen(ask), NULL), LFE_OK);
        UNTIL(s, s->question[0]);
        before = s->ask;
        leave_for(s, at2("/bound"));
        s->question[0] = 0;
        IS(lfe_view_run(s->view, at2(""), ask, (uint32_t)strlen(ask), &call), LFE_OK);
        UNTIL(s, s->question[0]);
        IS(lfe_view_answer(s->view, before, "\"the first site's\"", 18, NULL), LFE_INVALID_ARGUMENT);
        run_for(s, 0.2);
        IS(lfe_view_result(s->view, call, 0, NULL, 0, NULL), LFE_TIMEOUT);
        before = s->ask;

        /* A site, then an own page. */
        s->question[0] = 0;
        IS(lfe_view_open(s->view, path), LFE_OK);
        HAS(answered(s, call), "the page was replaced");
        UNTIL(s, strcmp(s->question, "ask=[\"own\"]") == 0);
        IS(lfe_view_answer(s->view, before, "\"the site's\"", 12, NULL), LFE_INVALID_ARGUMENT);
        run_for(s, 0.2);
        SAYS(s->title, "own");
        IS(lfe_view_answer(s->view, s->ask, "2", 1, NULL), LFE_OK);
        UNTIL(s, strcmp(s->title, "own 2") == 0);
        CHECK(no_child_is_left());

        /* What a site said and the application had not taken: it is not told as the own page's. If none comes, it goes on. */
        const char *talk = "lilyframe.postMessage('late'); lilyframe.app.ask('late'); 0";
        for (int i = 0; i < 2; i++) {
            show(s, at("/bound"));
            SAYS(runs(s, talk), "0");
            int loads = s->loads, failed = s->failed;
            s->said[0] = s->question[0] = 0;
            IS(lfe_view_open(s->view, i ? "http://127.0.0.1:1/" : path), LFE_OK);
            UNTIL(s, i ? s->failed > failed : s->loads > loads && strcmp(s->question, "ask=[\"own\"]") == 0);
            CHECK(!strstr(s->said, "late") && !strstr(s->question, "late"));
        }
        SAYS(runs(s, "lilyframe.app.use('again')"), "\"done\"");

        /* A page waits for an answer; another is asked for, and does not come: it is told so, and does not wait for ever. */
        s->question[0] = 0;
        const char *left = "lilyframe.app.ask('left').catch((e) => { document.title = 'refused: ' + e.message }); 0";
        SAYS(runs(s, left), "0");
        UNTIL(s, strcmp(s->question, "ask=[\"left\"]") == 0);
        IS(lfe_view_open(s->view, "http://127.0.0.1:1/"), LFE_OK);
        IS(lfe_view_answer(s->view, s->ask, "1", 1, NULL), LFE_INVALID_ARGUMENT);
        UNTIL(s, strcmp(s->title, "refused: the application asked for another page before it answered") == 0);
        s->question[0] = 0;
        IS(lfe_view_open(s->view, path), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[\"own\"]") == 0);
        IS(lfe_view_open(s->view, wrong), LFE_OK);
        UNTIL(s, strcmp(s->title, "refused: the application asked for another page before it answered") == 0);
        /* Nor if its process ended meanwhile. (No event is taken from here until the own page is asked for.) */
        show(s, at("/bound"));
        s->said[0] = s->question[0] = 0;
        IS(lfe_view_run(s->view, NULL, talk, (uint32_t)strlen(talk), &call), LFE_OK);
        double late_by = now() + PATIENCE;
        for (; lfe_view_result(s->view, call, 0, NULL, 0, NULL) == LFE_TIMEOUT && now() < late_by; rest(2))
            if (!threaded) lfe_view_update(s->view, NULL);
        pid_t host = 0;
        CHECK(children(&host) == 1 && kill(host, SIGKILL) == 0);
        while (lfe_view_wait(s->view, LFE_WAIT_LOADED, 1000) == LFE_OK && now() < late_by) rest(2);
        IS(lfe_view_open(s->view, path), LFE_OK);
        UNTIL(s, strcmp(s->question, "ask=[\"own\"]") == 0);
        CHECK(s->said[0] == 0);

        /* What a site said and the application's turn had not heard: nothing of it once another page is asked for. */
        for (int i = 0; i < 2 && !threaded; i++) {
            const char *late = "setTimeout(() => { lilyframe.app.use('late'); lilyframe.postMessage('late'); }, 200); 0";
            show(s, at("/bound"));
            SAYS(runs(s, late), "0");
            rest(1000);
            uses = 0;
            s->said[0] = 0;
            int loads = s->loads;
            IS(lfe_view_open(s->view, i ? path : at2("/bound?after")), LFE_OK);
            UNTIL(s, s->loads > loads);
            run_for(s, 0.2);
            CHECK(uses == 0 && !strstr(s->said, "late"));
        }

        /* A function that opens another page while it answers: nothing of the answer is the new one's. */
        show(s, at("/bound"));
        const char *moves = "lilyframe.app.moves().then((v) => lilyframe.postMessage(v))";
        s->said[0] = 0;
        IS(lfe_view_run(s->view, NULL, moves, (uint32_t)strlen(moves), NULL), LFE_OK);
        UNTIL(s, strcmp(s->address, at2("/bound?moved")) == 0);
        /* From its word on, the page it replaces is not heard. */
        SAYS(runs(s, "typeof lilyframe"), "\"object\"");
        run_for(s, 0.2);
        CHECK(!strstr(s->said, "for the page before"));
        end(s);
        CHECK(no_child_is_left());
    }
}

/* What the application says is for the page whose address it took. */
static void known(const char *folder) {
    (void)folder;
    site *s = site_with(LFE_VIEW_THREADED);
    IS(given(s, at("")), LFE_OK);
    IS(given(s, at2("")), LFE_OK);
    show(s, at("/bound"));
    /* The user follows a link; the application does not look at what it is told. */
    forget_asked();
    char script[256];
    snprintf(script, sizeof script, "location.href = '%s'", at2("/bound?elsewhere"));
    IS(lfe_view_run(s->view, NULL, script, (uint32_t)strlen(script), NULL), LFE_OK);
    double until = now() + PATIENCE;
    while (!was_asked("GET /has?object") && now() < until) rest(5);
    IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
    HAS(calls(s, "twice", "[1]"), "!the page was replaced");
    HAS(runs(s, "1"), "!the page was replaced");
    IS(lfe_view_post(s->view, "\"for the first\"", 15), LFE_OK);
    IS(lfe_view_style(s->view, "--accent", "red"), LFE_OK);
    /* A site that is named settles it. */
    IS(lfe_view_run(s->view, at(""), "1", 1, NULL), LFE_NOTHING);
    uint32_t call = 0;
    IS(lfe_view_run(s->view, at2(""), "location.search", 15, &call), LFE_OK);
    SAYS(answered(s, call), "\"?elsewhere\"");
    UNTIL(s, strcmp(s->address, at2("/bound?elsewhere")) == 0);
    UNTIL(s, strstr(s->console, "a message of the application's went nowhere") && strstr(s->console, "a style of the"));
    /* It knows it now. */
    SAYS(calls(s, "twice", "[1]"), "2");
    SAYS(runs(s, "document.documentElement.style.getPropertyValue('--accent')"), "\"\"");
    CHECK(!strstr(s->said, "for the first"));

    /* An address opened that leads to another site: not the one the application meant. */
    char to[4200];
    snprintf(to, sizeof to, "%s%s", at("/to?"), at2("/bound?sent"));
    IS(lfe_view_open(s->view, to), LFE_OK);
    IS(lfe_view_run(s->view, at2(""), "1", 1, NULL), LFE_NOTHING);
    HAS(calls(s, "twice", "[1]"), "!the page was replaced");
    UNTIL(s, strcmp(s->address, at2("/bound?sent")) == 0);
    SAYS(calls(s, "twice", "[2]"), "4");

    /* An address that does not come: what was said for it goes nowhere; the page there is spoken to again. */
    IS(lfe_view_open(s->view, "http://127.0.0.1:1/"), LFE_OK);
    IS(lfe_view_set_int(s->view, "health", 6), LFE_OK);
    HAS(calls(s, "twice", "[1]"), "!");
    UNTIL(s, s->failed == 1);
    SAYS(calls(s, "twice", "[3]"), "6");
    SAYS(runs(s, "lilyframe.values.health"), "6");

    /* The user goes elsewhere, and the application asks for another page before it is told: where that was is not told as if it
     * were the page asked for, nor that it had loaded. That one does not come: both are told then. */
    char first[64], asked[64];
    snprintf(first, sizeof first, "%s", at("/bound?quiet"));
    snprintf(asked, sizeof asked, "%s", at2("/bound?asked"));
    const char *next[] = {"http://127.0.0.1:1/", asked, NULL};
    for (int i = 0; i < 3; i++) {
        show(s, at("/bound"));
        forget_asked();
        snprintf(script, sizeof script, "location.href = '%s'", first);
        IS(lfe_view_run(s->view, NULL, script, (uint32_t)strlen(script), NULL), LFE_OK);
        until = now() + PATIENCE;
        while (!was_asked("GET /has?object") && now() < until) rest(5);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
        int before = s->addresses;
        s->order[0] = 0;
        IS(next[i] ? lfe_view_open(s->view, next[i]) : lfe_view_load_html(s->view, "<p>own", 6), LFE_OK);
        if (!next[i]) {
            /* Nor that an own page is there, which another own one follows. */
            IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
            IS(lfe_view_load_html(s->view, "<p>own too", 10), LFE_OK);
        }
        UNTIL(s, strcmp(s->order, i == 0 ? "NFAL" : "NAL") == 0);
        run_for(s, 0.2);
        CHECK(s->addresses == before + 1);
        SAYS(s->address, i == 0 ? first : i == 1 ? asked : "");
        SAYS(s->order, i == 0 ? "NFAL" : "NAL");
        if (i < 2) SAYS(calls(s, "twice", "[4]"), "8");
    }

    /* Its process ends: what is said after goes nowhere, and says why. */
    show(s, at("/bound"));
    pid_t host = 0;
    CHECK(children(&host) == 1 && kill(host, SIGKILL) == 0);
    int fails = s->failed;
    UNTIL(s, s->failed > fails);
    HAS(calls(s, "twice", "[1]"), "!no page is there");

    /* No page, and an own one. */
    end(s);
    s = site_with(0);
    IS(lfe_view_run(s->view, NULL, "1", 1, NULL), LFE_NOTHING);
    IS(lfe_view_load_html(s->view, "<p>own", 6), LFE_OK);
    UNTIL(s, s->loads == 1);
    IS(lfe_view_run(s->view, NULL, "1", 1, NULL), LFE_NOTHING);
    IS(lfe_view_run(s->view, "*", "1", 1, NULL), LFE_INVALID_ARGUMENT);
    end(s);
    CHECK(no_child_is_left());
}

#define NOBODY "http://127.0.0.1:1/"

/* Turns of the view, and no event taken, until the server was asked for something. */
static void turns_until(site *s, const char *line) {
    for (double end = now() + PATIENCE; !was_asked(line) && now() < end; rest(2))
        if (!s->threaded) lfe_view_update(s->view, NULL);
    check(was_asked(line), line, __LINE__);
}

/* A page asked for that does not come: the one there goes on, as it was, and the application is told where it is. */
static void stays(const char *folder) {
    char missing[2048];
    snprintf(missing, sizeof missing, "%s/nobody-wrote-this.html", folder);
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_with(threaded ? LFE_VIEW_THREADED : 0);
        IS(lfe_view_define(s->view, "leaves", application, &s->view), LFE_OK);
        IS(lfe_view_allow(s->view, at(""), "use ask leaves", "health size"), LFE_OK);
        IS(lfe_view_allow(s->view, at2(""), "use ask", "health size"), LFE_OK);

        /* What it was answered in the same turn as another page is asked for, it has. */
        show(s, at("/bound"));
        SAYS(runs(s, "globalThis.kept = lilyframe.app.ask(1); 0"), "0");
        UNTIL(s, strcmp(s->question, "ask=[1]") == 0);
        IS(lfe_view_answer(s->view, s->ask, "[4]", 3, NULL), LFE_OK);
        IS(lfe_view_open(s->view, NOBODY), LFE_OK);
        UNTIL(s, s->failed == 1);
        SAYS(runs(s, "kept"), "[4]");
        SAYS(calls(s, "twice", "[2]"), "4");
        /* One answered later by a function that asks for another page has its answer, one asked before that is refused. */
        SAYS(runs(s, "globalThis.refused = lilyframe.app.ask(2).catch((e) => e.message);"
                     " globalThis.kept = lilyframe.app.leaves(1); 0"), "0");
        UNTIL(s, s->failed == 2);
        IS(lfe_view_answer(s->view, left_to_answer, "5", 1, NULL), LFE_OK);
        SAYS(runs(s, "kept"), "5");
        HAS(runs(s, "refused"), "asked for another page before it answered");
        /* Values: those set meanwhile are for it, those it writes are told. */
        IS(lfe_view_open(s->view, NOBODY), LFE_OK);
        IS(lfe_view_set_int(s->view, "health", 12), LFE_OK);
        UNTIL(s, s->failed == 3);
        SAYS(runs(s, "lilyframe.values.health"), "12");
        SAYS(runs(s, "lilyframe.values.size = 7; 0"), "0");
        UNTIL(s, strstr(s->said, "size=7\n"));
        CHECK(whole(s, "size") == 7);

        /* An own page that is not there, while one of the web is on its way: neither comes, then or later. */
        forget_asked();
        IS(lfe_view_open(s->view, at("/late")), LFE_OK);
        UNTIL(s, was_asked("GET /late"));
        s->order[0] = 0;
        IS(lfe_view_load_file(s->view, missing), LFE_OK);
        UNTIL(s, s->failed == 4);
        IS(lfe_view_go(s->view, LFE_GO_STOP), LFE_NOTHING);
        SAYS(calls(s, "twice", "[3]"), "6");
        SAYS(s->address, at("/bound"));
        SAYS(s->order, "F");

        /* It went elsewhere by itself, and that page is not in the picture yet: where that is is told once it is. */
        forget_asked();
        char script[256];
        snprintf(script, sizeof script, "location.href = '%s'", at("/waits"));
        IS(lfe_view_run(s->view, NULL, script, (uint32_t)strlen(script), NULL), LFE_OK);
        turns_until(s, "GET /never.js");
        IS(lfe_view_open(s->view, NOBODY), LFE_OK);
        UNTIL(s, s->failed == 5 && strcmp(s->address, at("/waits")) == 0);
        SAYS(runs(s, "document.title"), "\"Late\"");

        /* Two own pages in one turn: the site is gone, which is told once, and the first of them not at all. */
        show(s, at("/bound"));
        int before = s->addresses, loads = s->loads;
        s->order[0] = 0;
        IS(lfe_view_load_html(s->view, "<title>one</title>", 18), LFE_OK);
        IS(lfe_view_load_html(s->view, "<title>two</title>", 18), LFE_OK);
        UNTIL(s, s->loads > loads && s->addresses > before);
        run_for(s, 0.2);
        SAYS(s->address, "");
        SAYS(s->title, "two");
        SAYS(s->order, "AL");

        /* The word that one did not come, not taken, is not that of the next one. */
        show(s, at("/bound"));
        int failed = s->failed;
        s->order[0] = 0;
        IS(lfe_view_open(s->view, NOBODY), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_LOAD_FAILED);
        IS(lfe_view_open(s->view, at2("/bound?next")), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
        IS(lfe_view_post(s->view, "\"for the next\"", 14), LFE_OK);
        UNTIL(s, strstr(s->said, "{\"echo\":\"for the next\"}\n"));
        SAYS(s->address, at2("/bound?next"));
        CHECK(s->failed == failed && !strchr(s->order, 'F'));

        /* The one that came ends before its picture: the one still in the picture has its address told, whoever took it. */
        IS(lfe_view_load_html(s->view, "<p>own", 6), LFE_OK);
        UNTIL(s, strcmp(s->address, "") == 0);
        IS(lfe_view_open(s->view, at("/bound?left")), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
        forget_asked();
        failed = s->failed;
        IS(lfe_view_open(s->view, at("/waits")), LFE_OK);
        turns_until(s, "GET /never.js");
        pid_t host = 0;
        CHECK(children(&host) == 1 && kill(host, SIGKILL) == 0);
        UNTIL(s, s->failed == failed + 1 && strcmp(s->address, at("/bound?left")) == 0);
        HAS(calls(s, "twice", "[1]"), "!no page is there");
        end(s);
        CHECK(no_child_is_left());
    }
}

/* An address where somebody is, who never says a word. */
static int nobody_speaks(char *address, size_t size) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in at = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t length = sizeof at;
    CHECK(fd >= 0 && bind(fd, (struct sockaddr *)&at, sizeof at) == 0 && listen(fd, 128) == 0 && getsockname(fd, (struct sockaddr *)&at, &length) == 0);
    snprintf(address, size, "http://127.0.0.1:%u/", ntohs(at.sin_port));
    return fd;
}

/* A site that calls without end what it is not given, while a page of the application's own is built: what is said to that one
 * keeps its place, and so little is kept for the site. (The page is wrong in the end: it has what was said, and answers.) */
static void floods(const char *folder, uint32_t flags) {
    char compiler[2048], page[2048];
    snprintf(compiler, sizeof compiler, "%s/slow.sh", folder);
    snprintf(page, sizeof page, "%s/slow-%u.fletx", folder, flags);
    FILE *f = fopen(compiler, "w");
    CHECK(f && fputs("#!/bin/sh\nsleep 2\necho 'no compiler'\nexit 1\n", f) >= 0 && fclose(f) == 0 && chmod(compiler, 0700) == 0);
    f = fopen(page, "w");
    CHECK(f && fputs("export fun App(): Node { return <main></main>; }\n", f) >= 0 && fclose(f) == 0);
    setenv("LILYFRAME_FROG", compiler, 1);
    site *s = site_with(flags);
    IS(given(s, at("")), LFE_OK);
    show(s, at("/bound"));
    static const char FLOOD[] = "setInterval(() => { for (let i = 0; i < 1000; i++) try { lilyframe.app.nobody(i).catch(() => {}) } catch { break } }, 1); 0";
    SAYS(runs(s, FLOOD), "0");
    run_for(s, 0.2);
    double before = held(), most = before;
    int failed = s->failed, refused = 0, last = 0;
    IS(lfe_view_open(s->view, page), LFE_OK);
    for (double start = now(); s->failed == failed && now() - start < 20; rest(2)) {
        refused += lfe_view_set_int(s->view, "health", ++last) != LFE_OK;
        if (last % 20 == 0) refused += lfe_view_call(s->view, "twice", "[1]", 3, NULL) != LFE_OK;
        if (!flags) lfe_view_update(s->view, NULL);
        look(s);
        if (held() > most) most = held();
    }
    printf("  said %d times to the page that is built, %d refused; %.0f MB, then %.0f\n", last, refused, before, most);
    if (last <= 100) printf("  %s\n", s->why);
    CHECK(s->failed == failed + 1 && last > 100 && refused == 0);
    CHECK(most < before + 60);
    SAYS(calls(s, "twice", "[4]"), "8");
    end(s);

    /* An own page that calls meanwhile, then an address is asked for: the page is gone, and nothing it said is done after it. */
    s = site_with(flags);
    static const char ASKS[] = "<script>setInterval(() => { for (let i = 0; i < 40; i++) lilyframe.app.use('old' + 'x'.repeat(1900)).catch(() => {}) }, 1)</script>";
    IS(lfe_view_load_html(s->view, ASKS, sizeof ASKS - 1), LFE_OK);
    UNTIL(s, uses > 0);
    IS(lfe_view_open(s->view, page), LFE_OK);
    run_for(s, 0.3);
    IS(lfe_view_open(s->view, NOBODY), LFE_OK);
    int used = uses;
    failed = s->failed;
    UNTIL(s, s->failed > failed);
    IS(lfe_view_load_html(s->view, "<title>after</title>", 20), LFE_OK);
    UNTIL(s, strcmp(s->title, "after") == 0);
    run_for(s, 0.3);
    CHECK(uses == used);
    end(s);
    setenv("LILYFRAME_FROG", "", 1);
}

/* The site stays, for the page asked for last is wrong; then that one is mended, and takes its place. What the site was asked,
 * and what was still on its way to it, has an answer all the same; and the page has what was set for it. */
static void replaced(const char *folder) {
    if (!compiler[0]) {
        printf("no $LILYFRAME_FROG: a page that is mended is not tried\n");
        return;
    }
    static const char PAGE[] = "include std.dom;\nstore {\n    count: Int = 3\n}\nexport fun App(): Node { return <main>{%s}</main>; }\n";
    static uint32_t calls[4000];
    setenv("LILYFRAME_FROG", compiler, 1);
    for (int which = 0; which < 4; which++) {
        /* (An address that does not come, in the place of a site.) */
        int threaded = which & 1, nobody = which & 2, count = 0, unanswered = 0;
        char page[2048], missing[2048];
        snprintf(page, sizeof page, "%s/replaced-%d.fletx", folder, which);
        snprintf(missing, sizeof missing, "%s/nobody-wrote-this.html", folder);
        site *s = site_with(LFE_VIEW_WATCH | (threaded ? LFE_VIEW_THREADED : 0));
        IS(given(s, at("")), LFE_OK);
        if (nobody) {
            IS(lfe_view_open(s->view, NOBODY), LFE_OK);
            UNTIL(s, s->failed == 1);
        } else {
            show(s, at("/bound"));
        }
        FILE *f = fopen(page, "w");
        CHECK(f && fprintf(f, PAGE, "nobody") > 0 && fclose(f) == 0);
        int failed = s->failed, loads = s->loads;
        IS(lfe_view_open(s->view, page), LFE_OK);
        UNTIL(s, s->failed == failed + 1);
        IS(lfe_view_set_int(s->view, "count", 7), LFE_OK);
        if (!nobody) {
            IS(lfe_view_run(s->view, NULL, "const end = Date.now() + 1000; while (Date.now() < end);", 56, NULL), LFE_OK);
            for (; count < 1300; count++) IS(lfe_view_call(s->view, "twice", "[1]", 3, &calls[count]), LFE_OK);
        }
        f = fopen(page, "w");
        CHECK(f && fprintf(f, PAGE, "count()") > 0 && fclose(f) == 0);
        for (double start = now(); s->loads == loads && now() - start < 60; rest(4)) {
            if (!nobody && count < 4000 && lfe_view_run(s->view, NULL, "1", 1, &calls[count]) == LFE_OK) count++;
            if (!threaded) lfe_view_update(s->view, NULL);
            look(s);
        }
        CHECK(s->loads == loads + 1);
        run_for(s, 0.5);
        char text[256];
        for (int i = 0; i < count; i++) unanswered += lfe_view_result(s->view, calls[i], 0, text, sizeof text, NULL) == LFE_TIMEOUT;
        printf("  %d calls and scripts, %d without an answer\n", count, unanswered);
        CHECK(unanswered == 0 && (nobody || count > 1300));
        IS(lfe_view_describe(s->view, NULL, 0, NULL), LFE_BUFFER_TOO_SMALL);
        IS(lfe_view_load_file(s->view, missing), LFE_OK);
        UNTIL(s, s->failed == failed + 2);
        end(s);
    }
    setenv("LILYFRAME_FROG", "", 1);
}

/* A site there while another page is asked for, which is long to come: nothing said for that one is told to it. */
static void meanwhile(const char *folder) {
    char missing[2048], silent[64];
    snprintf(missing, sizeof missing, "%s/nobody-wrote-this.html", folder);
    int listener = nobody_speaks(silent, sizeof silent);
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_with(threaded ? LFE_VIEW_THREADED : 0);
        IS(given(s, at("")), LFE_OK);
        for (int again = 0; again < 2; again++) {
            IS(lfe_view_open(s->view, at(again ? "/tells?60" : "/tells?0")), LFE_OK);
            IS(lfe_view_set_int(s->view, "health", 7), LFE_OK);
            UNTIL(s, was_asked("GET /told?7 "));
            uint32_t call = 0;
            if (!again) IS(lfe_view_call(s->view, "later", "[]", 2, &call), LFE_OK);
            run_for(s, 0.1);
            forget_asked();
            IS(lfe_view_open(s->view, silent), LFE_OK);
            IS(lfe_view_set_int(s->view, "health", 4242), LFE_OK);
            run_for(s, 0.7);
            CHECK(!was_asked("GET /told?4242 "));
            /* What the application had asked it before, it answers. */
            if (!again) SAYS(answered(s, call), "\"late\"");
            /* The other does not come: the value is for the one that stays. */
            int failed = s->failed;
            IS(lfe_view_go(s->view, LFE_GO_STOP), LFE_OK);
            UNTIL(s, s->failed == failed + 1);
            UNTIL(s, was_asked("GET /told?4242 "));
            CHECK(whole(s, "health") == 4242);
        }

        /* The way back: none while a page of the application's own is asked for, and there again when it does not come. */
        show(s, at("/second?1"));
        show(s, at("/bound"));
        int failed = s->failed;
        IS(lfe_view_load_file(s->view, missing), LFE_OK);
        if (!threaded) IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_NOTHING);
        UNTIL(s, s->failed == failed + 1);
        IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
        UNTIL(s, strcmp(s->address, at("/second?1")) == 0);

        /* Pages asked for one after the other, each given values, that never come: nothing of them is kept. */
        static char value[100 << 10];
        memset(value, 'x', sizeof value);
        value[0] = value[sizeof value - 1] = '"';
        double before = held();
        for (int i = 0; i < 1000; i++) {
            IS(lfe_view_open(s->view, silent), LFE_OK);
            IS(lfe_view_set(s->view, i % 2 ? "health" : "size", value, sizeof value), LFE_OK);
            look(s);
        }
        run_for(s, 0.5);
        /* (A computer that is very busy gives the memory back a little later. Kept, it would be 100 MB.) */
        for (int i = 0; i < 40 && held() >= before + 30; i++) run_for(s, 0.25);
        printf("  %.1f MB, after 1000 pages that never came %.1f\n", before, held());
        CHECK(held() < before + 30);
        end(s);
        floods(folder, threaded ? LFE_VIEW_THREADED : 0);
    }
    close(listener);
}

/* A script of the application's, in a page that is given nothing. */
static void scripts(const char *folder) {
    (void)folder;
    site *s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, at("/bound?q")), LFE_OK);
    SAYS(runs(s, "document.querySelector('b').innerText"), "\"none\"");
    SAYS(runs(s, "Promise.resolve({ a: [1, 'b'] })"), "{\"a\":[1,\"b\"]}");
    SAYS(runs(s, "undefined"), "null");
    SAYS(runs(s, "const kept = 4; var seen = 5; kept"), "4");
    SAYS(runs(s, "seen"), "5");
    HAS(runs(s, "throw new Error('ah')"), "!ah");
    HAS(runs(s, "no such thing"), "!");
    HAS(runs(s, "Promise.reject('no')"), "!no");
    HAS(runs(s, "const a = []; a.push(a); a"), "!");
    HAS(runs(s, "({ get message() { throw 1 } }).message"), "!1");
    HAS(runs(s, "throw { get message() { throw 1 } }"), "!the script threw what cannot be written");
    uint32_t call = 0;
    IS(lfe_view_run(s->view, at(""), "location.search", 15, &call), LFE_OK);
    SAYS(answered(s, call), "\"?q\"");
    IS(lfe_view_run(s->view, at2(""), "1", 1, &call), LFE_NOTHING);
    IS(lfe_view_run(s->view, "https://*.example.com", "1", 1, &call), LFE_NOTHING);
    /* A large answer, and one too large. */
    IS(lfe_view_run(s->view, NULL, "'x'.repeat(5000000)", 19, &call), LFE_OK);
    char *large = malloc(6000000);
    uint32_t length = 0;
    IS(lfe_view_result(s->view, call, 30000, large, 6000000, &length), LFE_OK);
    CHECK(length == 5000002);
    free(large);
    HAS(runs(s, "'x'.repeat(9000000)"), "!lilyframe: this is more than 8 MB");
    /* One nobody waits for: its failure is told. */
    IS(lfe_view_run(s->view, NULL, "throw new Error('told')", 23, NULL), LFE_OK);
    UNTIL(s, strstr(s->console, "told"));
    end(s);
    CHECK(no_child_is_left());
}

/* Back, forward, again, stop. */
static void ways(const char *folder) {
    site *s = site_with(0);
    IS(given(s, at("")), LFE_OK);
    for (uint32_t way = LFE_GO_BACK; way <= LFE_GO_STOP; way++) IS(lfe_view_go(s->view, way), LFE_NOTHING);
    IS(lfe_view_go(s->view, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_go(s->view, 5), LFE_INVALID_ARGUMENT);
    show(s, at("/second?1"));
    CHECK(s->ways == 0);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_NOTHING);
    show(s, at("/"));
    CHECK(s->ways == 1);
    /* A form's answer, then two pages back and one forward: the form is not sent again. */
    forget_asked();
    click(s, 100, 215);
    UNTIL(s, strcmp(s->address, at("/form")) == 0 && s->loads == 3);
    CHECK(was_asked("POST /form") && s->ways == 1);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/")) == 0 && s->loads == 4);
    CHECK(s->ways == 3);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/second?1")) == 0 && s->loads == 5);
    CHECK(s->ways == 2);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_NOTHING);
    IS(lfe_view_go(s->view, LFE_GO_FORWARD), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/")) == 0 && s->loads == 6);
    forget_asked();
    IS(lfe_view_go(s->view, LFE_GO_FORWARD), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/form")) == 0 && s->loads == 7);
    CHECK(was_asked("GET /form") && !was_asked("POST /form") && s->ways == 1);
    IS(lfe_view_go(s->view, LFE_GO_FORWARD), LFE_NOTHING);
    CHECK(s->navigations == 1);

    /* Again: a call right after is for the page that comes. */
    show(s, at("/bound"));
    forget_asked();
    IS(lfe_view_go(s->view, LFE_GO_RELOAD), LFE_OK);
    SAYS(calls(s, "twice", "[8]"), "16");
    CHECK(was_asked("GET /bound"));
    UNTIL(s, s->loads == 9);
    CHECK(s->ways == 1);

    /* Stopped on its way: the page there stays. */
    IS(lfe_view_go(s->view, LFE_GO_STOP), LFE_NOTHING);
    IS(lfe_view_open(s->view, at("/late")), LFE_OK);
    UNTIL(s, was_asked("GET /late"));
    IS(lfe_view_go(s->view, LFE_GO_STOP), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 5000), LFE_LOAD_FAILED);
    UNTIL(s, s->failed == 1);
    HAS(s->why, "stopped");
    SAYS(calls(s, "twice", "[9]"), "18");

    /* The page's own word: inside its document, then out of it; a form is not sent again by it either. */
    SAYS(runs(s, "history.pushState(0, '', '/bound?inside'); history.back(); 0"), "0");
    UNTIL(s, strcmp(s->address, at("/bound")) == 0);
    run_for(s, 0.3);
    CHECK(s->loads == 9);
    forget_asked();
    IS(lfe_view_run(s->view, NULL, "history.back()", 14, NULL), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/form")) == 0 && s->loads == 10);
    CHECK(was_asked("GET /form") && !was_asked("POST /form") && s->navigations == 2 && s->ways == 3);
    /* The same page again, by its own word: made anew, and no step more. */
    show(s, at("/bound"));
    IS(lfe_view_run(s->view, NULL, "globalThis.before = 1; location.reload()", 40, NULL), LFE_OK);
    UNTIL(s, s->loads == 12);
    SAYS(runs(s, "typeof before"), "\"undefined\"");
    SAYS(calls(s, "twice", "[2]"), "4");
    CHECK(s->ways == 1);

    /* Its process ends: its calls fail, and it is there again with what it was given. */
    show(s, at("/bound"));
    IS(lfe_view_set_int(s->view, "health", 2), LFE_OK);
    UNTIL(s, strstr(s->said, "{\"health\":2}"));
    uint32_t call = 0;
    IS(lfe_view_call(s->view, "never", "[]", 2, &call), LFE_OK);
    SAYS(calls(s, "twice", "[1]"), "2");
    pid_t host = 0;
    CHECK(children(&host) == 1 && kill(host, SIGKILL) == 0);
    UNTIL(s, s->failed == 2);
    HAS(answered(s, call), "ended before it answered");
    HAS(calls(s, "twice", "[1]"), "!");
    CHECK(whole(s, "health") == 2);
    s->said[0] = 0;
    IS(lfe_view_go(s->view, LFE_GO_RELOAD), LFE_OK);
    UNTIL(s, strstr(s->said, "{\"health\":2}"));
    SAYS(calls(s, "twice", "[10]"), "20");

    end(s);
    CHECK(no_child_is_left());

    /* Several at once: each starts where the last one leads. */
    s = site_of(0, LFE_FORMAT_BGRA);
    char second[32];
    for (int i = 1; i <= 4; i++) snprintf(second, sizeof second, "/second?%d", i), show(s, at(second));
    for (int i = 0; i < 3; i++) IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_NOTHING);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/second?1")) == 0);
    CHECK(s->loads == 5 && s->failed == 0 && s->ways == 2);
    for (int i = 0; i < 2; i++) IS(lfe_view_go(s->view, LFE_GO_FORWARD), LFE_OK);
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_OK);
    IS(lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/second?2")) == 0);
    CHECK(s->loads == 6 && s->failed == 0 && s->ways == 3);
    end(s);

    /* An address that did not come is asked for again. */
    s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, "http://127.0.0.1:1/"), LFE_OK);
    UNTIL(s, s->failed == 1);
    IS(lfe_view_go(s->view, LFE_GO_RELOAD), LFE_OK);
    UNTIL(s, s->failed == 2);

    /* Never into a page of the application's own, nor out of one. */
    char path[1024];
    snprintf(path, sizeof path, "%s/apart.html", folder);
    FILE *f = fopen(path, "w");
    fputs("<!doctype html><title>Apart</title>", f);
    fclose(f);
    IS(lfe_view_open(s->view, path), LFE_OK);
    UNTIL(s, s->loads == 1);
    for (uint32_t way = LFE_GO_BACK; way <= LFE_GO_STOP; way++) IS(lfe_view_go(s->view, way), LFE_NOTHING);
    show(s, at("/second"));
    IS(lfe_view_go(s->view, LFE_GO_BACK), LFE_NOTHING);
    IS(lfe_view_run(s->view, NULL, "history.back()", 14, NULL), LFE_OK);
    run_for(s, 0.5);
    CHECK(s->loads == 2 && strcmp(s->address, at("/second")) == 0);
    end(s);
    CHECK(no_child_is_left());
}

/* A site that never stops: the application's turn stays short, and what is over the limits is said to it. */
static void endless(const char *folder) {
    (void)folder;
    site *s = site_with(0);
    IS(given(s, at("")), LFE_OK);
    show(s, at("/bound"));
    /* All at once: what finds no room is thrown in the page, and the rest comes. */
    const char *burst = "let sent = 0; const why = new Set(); for (let i = 0; i < 3000; i++) try { lilyframe.postMessage(i); sent++ }"
                        " catch (e) { why.add(e.name) } [sent, ...why]";
    SAYS(runs(s, burst), "[1024,\"RangeError\"]");
    UNTIL(s, strstr(s->said, "\n1023\n"));
    CHECK(count(s->said, "\n") == 1024 && strstr(s->said, "0\n1\n2\n") && strstr(s->said, "\n1022\n1023\n"));
    const char *large = "lilyframe.postMessage('\xC3\xA9'.repeat(4000000)); let full = 0; try { lilyframe.postMessage('\xC3\xA9'.repeat(400000)) }"
                        " catch { full = 1 } full";
    SAYS(runs(s, large), "1");
    HAS(runs(s, "lilyframe.postMessage('\xC3\xA9'.repeat(4200000))"), "!lilyframe: this is more than 8 MB");

    /* Without end, 10 MB in all, while the application takes its turns: each is there, in its order. */
    const char *flood = "globalThis.n = 0; const x = 'x'.repeat(20000); const more = setInterval(() => { for (let i = 0; i < 20; i++)"
                        " try { lilyframe.postMessage([n, x]); n++ } catch {} if (n >= 500) clearInterval(more) }, 0); 0";
    SAYS(runs(s, flood), "0");
    double longest = 0, until = now() + PATIENCE;
    int turns = 0, messages = 0, astray = 0;
    static char text[1 << 16];
    while (messages < 500 && now() < until) {
        double start = now();
        lfe_view_update(s->view, NULL);
        if (now() - start > longest) longest = now() - start;
        turns++;
        lfe_event e = {.size = sizeof e};
        for (uint32_t status; (status = lfe_view_poll(s->view, &e, text, sizeof text)) != LFE_NOTHING;) {
            /* (The large one of before.) */
            if (status == LFE_BUFFER_TOO_SMALL) IS(lfe_view_poll(s->view, &e, malloc(e.text_length + 1), e.text_length + 1), LFE_OK);
            else if (e.kind == LFE_EVENT_MESSAGE) astray += atoi(text + 1) != messages++;
        }
        rest(1);
    }
    CHECK(messages >= 500 && astray == 0);
    printf("  %d messages of 20 KB in %d turns, the longest %.0f ms\n", messages, turns, longest * 1000);
    CHECK(longest < 1);

    /* One message of 800,000 objects: it is read on another thread, and the turn that takes it is as short as any. */
    const char *members = "lilyframe.postMessage(Array.from({ length: 800000 }, () => ({ a: 1 })))";
    IS(lfe_view_run(s->view, NULL, members, (uint32_t)strlen(members), NULL), LFE_OK);
    double most = 0;
    uint32_t length = 0;
    for (until = now() + PATIENCE; length == 0 && now() < until; rest(1)) {
        struct timespec from, to;
        clock_gettime(CLOCK_THREAD_CPUTIME_ID, &from);
        lfe_view_update(s->view, NULL);
        clock_gettime(CLOCK_THREAD_CPUTIME_ID, &to);
        double took = (double)(to.tv_sec - from.tv_sec) + (double)(to.tv_nsec - from.tv_nsec) / 1e9;
        if (took > most) most = took;
        lfe_event e = {.size = sizeof e};
        for (uint32_t status; (status = lfe_view_poll(s->view, &e, text, sizeof text)) != LFE_NOTHING;) {
            if (status != LFE_BUFFER_TOO_SMALL) continue;
            char *whole_text = malloc(length = e.text_length + 1);
            IS(lfe_view_poll(s->view, &e, whole_text, length), LFE_OK);
            free(whole_text);
        }
    }
    printf("  a message of %u bytes: %.1f ms of the processor for the longest turn\n", length, most * 1000);
    CHECK(length > 6000000 && most < 0.05);

    /* Calls without end, answered at once, then never. */
    SAYS(runs(s, "globalThis.done = 0; globalThis.failed = 0;"
                 "for (let i = 0; i < 5000; i++) lilyframe.app.use(i).then(() => done++, () => failed++); 0"), "0");
    longest = 0;
    until = now() + PATIENCE;
    while (uses < 900 && now() < until) {
        double start = now();
        look(s);
        if (now() - start > longest) longest = now() - start;
        rest(1);
    }
    UNTIL(s, strcmp(runs(s, "done + failed"), "5000") == 0);
    printf("  %d of 5000 calls at once were run, the longest turn %.0f ms\n", (int)uses, longest * 1000);
    CHECK(uses >= 900 && uses <= 1100 && longest < 1);
    SAYS(runs(s, "globalThis.why = ''; for (let i = 0; i < 1000; i++) lilyframe.app.ask(i).catch((e) => { why = e.message }); 0"), "0");
    UNTIL(s, strcmp(s->question, "ask=[999]") == 0);
    SAYS(runs(s, "for (let i = 1000; i < 1100; i++) lilyframe.app.ask(i).catch((e) => { why = e.message }); 0"), "0");
    UNTIL(s, strstr(runs(s, "why"), "1024 calls"));
    CHECK(strcmp(s->question, "ask=[1023]") == 0);

    /* It does not listen any more: values do not pile up, messages do up to the limit, and the view ends as any other. */
    IS(lfe_view_run(s->view, NULL, "for (;;);", 9, NULL), LFE_OK);
    run_for(s, 0.5);
    uint32_t status = LFE_OK;
    for (int i = 0; i < 6000 && status == LFE_OK; i++) {
        status = lfe_view_set_int(s->view, "health", i);
        if (i % 100 == 0) look(s);
    }
    IS(status, LFE_OK);
    int posted = 0;
    for (; posted < 12000 && status == LFE_OK; posted++) {
        status = lfe_view_post(s->view, "1", 1);
        if (posted % 100 == 0) look(s);
    }
    IS(status, LFE_TOO_MANY);
    CHECK(posted > 4000 && posted < 6000);
    /* It holds nobody there: the view does the rest, and another page has its own words. */
    IS(lfe_view_resize(s->view, 210, 240, 1), LFE_OK);
    IS(lfe_view_go(s->view, LFE_GO_RELOAD), LFE_OK);
    IS(lfe_view_open(s->view, at("/bound?left")), LFE_OK);
    IS(lfe_view_post(s->view, "\"for the next\"", 14), LFE_OK);
    UNTIL(s, strstr(s->said, "{\"echo\":\"for the next\"}"));
    IS(lfe_view_run(s->view, NULL, "for (;;);", 9, NULL), LFE_OK);
    run_for(s, 0.5);
    double start = now();
    end(s);
    CHECK(now() - start < 1);
    CHECK(no_child_is_left());
}

/* ---- Its process ends. ---- */

static void killed(const char *folder) {
    (void)folder;
    for (int threaded = 0; threaded < 2; threaded++) {
        site *s = site_of(threaded ? LFE_VIEW_THREADED : 0, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, at("/")), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
        pid_t host = 0;
        CHECK(children(&host) == 1 && host > 0);
        CHECK(kill(host, SIGKILL) == 0);
        UNTIL(s, s->failed == 1);
        CHECK(strlen(s->why) > 0);
        printf("  told: %s\n", s->why);
        /* The last picture stays, and the view is good for another page. */
        CHECK(SHOWS(s, 50, 50, 200, 0, 0) && no_child_is_left());
        click(s, 50, 50);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 5000), LFE_LOAD_FAILED);
        IS(lfe_view_open(s->view, at("/second")), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
        CHECK(SHOWS(s, 50, 50, 10, 20, 200) && s->dead == 0);
        end(s);
        CHECK(no_child_is_left());
    }
}

/* ---- Several at once, hidden, late, and closed too soon. ---- */

static void two(const char *folder) {
    (void)folder;
    forget_asked();
    site *a = site_of(0, LFE_FORMAT_BGRA), *b = site_of(LFE_VIEW_THREADED | LFE_VIEW_TRANSPARENT, LFE_FORMAT_BGRA);
    IS(lfe_view_open(a->view, at("/")), LFE_OK);
    IS(lfe_view_open(b->view, at("/clear")), LFE_OK);
    UNTIL(a, a->loads == 1);
    UNTIL(b, b->loads == 1);
    CHECK(children(NULL) == 2);
    /* What the second does not paint is transparent. */
    uint32_t alpha = 9;
    IS(lfe_view_alpha_at(b->view, 150, 150, &alpha), LFE_OK);
    CHECK(alpha == 0);
    IS(lfe_view_alpha_at(b->view, 20, 20, &alpha), LFE_OK);
    CHECK(alpha == 255 && SHOWS(b, 20, 20, 0, 200, 0));
    click(a, 50, 50);
    UNTIL(a, SHOWS(a, 50, 50, 0, 200, 0));
    /* The cookies of one are not the other's. */
    forget_asked();
    IS(lfe_view_open(b->view, at("/second")), LFE_OK);
    UNTIL(b, b->loads == 2);
    CHECK(was_asked("GET /second [] "));
    /* The end of one is nothing to the other. */
    end(a);
    CHECK(SHOWS(b, 50, 50, 10, 20, 200));
    IS(lfe_view_open(b->view, at("/clear")), LFE_OK);
    UNTIL(b, b->loads == 3);
    end(b);
    CHECK(no_child_is_left());
}

static void pace(const char *folder) {
    (void)folder;
    /* A page that moves: told so, at the pace asked for; hidden, it is still, and it goes on once it is seen again. */
    site *s = site_of(LFE_VIEW_THREADED, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, at("/moves")), LFE_OK);
    UNTIL(s, s->loads == 1 && s->moving == 1);
    lfe_frame f = {.size = sizeof f};
    lfe_view_copy_pixels(s->view, &f, NULL, 0);
    run_for(s, 1);
    uint64_t first = 0;
    f = (lfe_frame){.size = sizeof f, .kind = LFE_SURFACE_PIXELS};
    IS(lfe_view_acquire(s->view, &f), LFE_OK);
    first = f.number;
    IS(lfe_view_release(f.token), LFE_OK);
    run_for(s, 2);
    f = (lfe_frame){.size = sizeof f, .kind = LFE_SURFACE_PIXELS};
    IS(lfe_view_acquire(s->view, &f), LFE_OK);
    IS(lfe_view_release(f.token), LFE_OK);
    printf("  %.0f pictures a second, of 60\n", (double)(f.number - first) / 2);
    CHECK(f.number > first + 10 && f.number < first + 140);
    IS(lfe_view_visible(s->view, 0), LFE_OK);
    UNTIL(s, s->moving == 0);
    run_for(s, 0.5);
    int frames = s->frames;
    run_for(s, 0.5);
    CHECK(s->frames <= frames + 1);
    IS(lfe_view_visible(s->view, 1), LFE_OK);
    UNTIL(s, s->frames > frames + 5 && s->moving == 1);
    /* A page opened while the view is hidden is there all the same. */
    IS(lfe_view_visible(s->view, 0), LFE_OK);
    IS(lfe_view_open(s->view, at("/second")), LFE_OK);
    UNTIL(s, s->loads == 2);
    CHECK(strcmp(s->title, "Second") == 0 && strcmp(s->address, at("/second")) == 0);
    IS(lfe_view_visible(s->view, 1), LFE_OK);
    UNTIL(s, SHOWS(s, 50, 50, 10, 20, 200));
    end(s);

    /* Dark or light. (LFE_VIEW_WATCH has nothing to watch there.) */
    s = site_of(LFE_VIEW_WATCH, LFE_FORMAT_BGRA);
    IS(lfe_view_color_scheme(s->view, 1), LFE_OK);
    IS(lfe_view_open(s->view, at("/scheme")), LFE_OK);
    UNTIL(s, s->loads == 1 && SHOWS(s, 50, 50, 20, 30, 40));
    IS(lfe_view_color_scheme(s->view, 0), LFE_OK);
    UNTIL(s, SHOWS(s, 50, 50, 250, 240, 230));
    end(s);

    /* A page that goes from page to page by itself is stopped. */
    s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, at("/away")), LFE_OK);
    UNTIL(s, strstr(s->console, "without end"));
    CHECK(s->navigations <= 11);
    end(s);
    CHECK(no_child_is_left());
}

static void late(const char *folder) {
    (void)folder;
    /* A script that does not come: the page is drawn without it. */
    site *s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, at("/second")), LFE_OK);
    UNTIL(s, s->loads == 1);
    s->order[0] = 0;
    double start = now();
    IS(lfe_view_open(s->view, at("/waits")), LFE_OK);
    UNTIL(s, s->loads == 2 && SHOWS(s, 50, 50, 0, 200, 0));
    printf("  drawn after %.1f s, its script comes after 7\n", now() - start);
    CHECK(strcmp(s->order, "AL") == 0 && s->failed == 0);

    /* A process that draws nothing for five seconds: the picture before stays, then the view is blank and the address is the
     * new one's; a click in between is for nobody. It is there once it is drawn. */
    s->order[0] = 0;
    pid_t before = 0, host = 0;
    CHECK(children(&before) == 1);
    IS(lfe_view_open(s->view, at("/")), LFE_OK);
    UNTIL(s, children(&host) == 1 && host != before);
    CHECK(kill(host, SIGSTOP) == 0);
    start = now();
    run_for(s, 2);
    CHECK(SHOWS(s, 50, 50, 0, 200, 0) && s->addresses == 2);
    UNTIL(s, s->addresses == 3);
    double blank = now() - start;
    CHECK(blank > 3 && SHOWS(s, 50, 50, 255, 255, 255) && strcmp(s->address, at("/")) == 0 && s->loads == 2);
    CHECK(kill(host, SIGCONT) == 0);
    UNTIL(s, s->loads == 3 && SHOWS(s, 50, 50, 200, 0, 0));
    printf("  blank after %.1f s\n", blank);
    CHECK(strcmp(s->order, "AL") == 0 && s->failed == 0);
    end(s);
    CHECK(no_child_is_left());
}

static void closing(const char *folder) {
    (void)folder;
    for (int threaded = 0; threaded < 2; threaded++) {
        uint32_t flags = threaded ? LFE_VIEW_THREADED : 0;
        /* At once; while the document is waited for; while its process starts; at moments nobody chose. */
        site *s = site_of(flags, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, at("/")), LFE_OK);
        end(s);
        forget_asked();
        s = site_of(flags, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, at("/late")), LFE_OK);
        UNTIL(s, was_asked("GET /late"));
        double start = now();
        end(s);
        CHECK(now() - start < 1);
        s = site_of(flags, LFE_FORMAT_BGRA);
        IS(lfe_view_open(s->view, at("/")), LFE_OK);
        UNTIL(s, children(NULL) == 1);
        start = now();
        end(s);
        CHECK(now() - start < 1);
        for (int i = 0; i < 8; i++) {
            s = site_of(flags, LFE_FORMAT_BGRA);
            IS(lfe_view_open(s->view, at("/moves")), LFE_OK);
            run_for(s, 0.07 * i);
            end(s);
        }
        CHECK(no_child_is_left());
        CHECK(no_folder_is_left());
    }
}

/* A view run by a thread that ended before it was destroyed: its page is kept, the site's process is not. */
static void *opens_and_leaves(void *given) {
    site *s = given;
    IS(lfe_view_open(s->view, at("/")), LFE_OK);
    UNTIL(s, s->loads == 1);
    return NULL;
}

static atomic_int rung;
static void ring(void *context, lfe_view view) {
    (void)context, (void)view;
    rung++;
}

static void threads(const char *folder) {
    (void)folder;
    site *s = site_of(0, LFE_FORMAT_BGRA);
    pthread_t thread;
    pthread_attr_t large;
    pthread_attr_init(&large);
    pthread_attr_setstacksize(&large, 4 << 20);
    pthread_create(&thread, &large, opens_and_leaves, s);
    pthread_join(thread, NULL);
    CHECK(children(NULL) == 1);
    IS(lfe_view_update(s->view, NULL), LFE_WRONG_THREAD);
    end(s);
    CHECK(no_child_is_left() && no_folder_is_left());

    /* An application that sleeps until it is woken sees it all. */
    lfe_view_options o = {.size = sizeof o, .width = 200, .height = 240, .wake = ring};
    s = calloc(1, sizeof *s);
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &s->view), LFE_OK);
    IS(lfe_view_open(s->view, at("/")), LFE_OK);
    int turns = 0;
    double wanted = -1;
    for (double end = now() + PATIENCE, due = 0; s->loads < 1 && now() < end; rest(1)) {
        if (rung == 0 && (wanted < 0 || now() < due)) continue;
        rung = 0;
        turns++;
        uint32_t updated = lfe_view_update(s->view, &wanted);
        CHECK(updated == LFE_OK || updated == LFE_NOTHING);
        due = now() + wanted;
        look(s);
    }
    CHECK(s->loads == 1 && SHOWS(s, 50, 50, 200, 0, 0));
    printf("  %d turns until its first picture\n", turns);
    CHECK(turns < 200);
    end(s);
    CHECK(no_child_is_left());
}

/* ---- The application is killed, or ends without a word. ---- */

static const char *page_host;

/* The application of `alone`: opens the address it is given, says its page host's number, and waits for its end, or ends. */
static int victim(const char *address, int leaves) {
    site *s = site_of(LFE_VIEW_THREADED, LFE_FORMAT_BGRA);
    if (lfe_view_open(s->view, address) != LFE_OK || lfe_view_wait(s->view, LFE_WAIT_LOADED, 30000) != LFE_OK) return 1;
    pid_t host = 0;
    children(&host);
    printf("%d\n", host);
    fflush(stdout);
    if (!leaves) rest(60000);
    return 0;
}

static void left(const char *folder, const char *how) {
    char own_path[4096], number[64] = "";
    uint32_t size = sizeof own_path;
    _NSGetExecutablePath(own_path, &size);
    int out[2];
    CHECK(pipe(out) == 0);
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_adddup2(&actions, out[1], 1);
    posix_spawn_file_actions_addclose(&actions, out[0]);
    char *args[] = {own_path, (char *)folder, (char *)page_host, (char *)how, (char *)at("/"), NULL};
    extern char **environ;
    pid_t application = 0;
    CHECK(posix_spawn(&application, own_path, &actions, NULL, args, environ) == 0);
    posix_spawn_file_actions_destroy(&actions);
    close(out[1]);
    CHECK(read(out[0], number, sizeof number - 1) > 0);
    close(out[0]);
    pid_t host = (pid_t)atoi(number);
    CHECK(host > 0);
    int leaves = strcmp(how, "leaves") == 0, status = 0;
    if (!leaves) {
        CHECK(kill(host, 0) == 0);
        kill(application, SIGKILL);
    }
    waitpid(application, &status, 0);
    CHECK(leaves ? WIFEXITED(status) && WEXITSTATUS(status) == 0 : WIFSIGNALED(status));
    double start = now();
    while (host > 0 && kill(host, 0) == 0 && now() - start < PATIENCE) rest(2);
    printf("  %s: the page host ended %.0f ms after its application\n", how, (now() - start) * 1000);
    CHECK(host > 0 && kill(host, 0) != 0);
    if (host > 0 && kill(host, 0) == 0) kill(host, SIGKILL);
}

static void alone(const char *folder) {
    left(folder, "victim");
    left(folder, "leaves");
}

/* ---- Where there is no page host. ---- */

static void missing(const char *folder) {
    char why[1024];
    lfe_machine m = {.size = sizeof m};
    IS(lfe_machine_info(&m), LFE_OK);
    CHECK(m.web == 0 && m.scripts == 1);
    IS(opened(0, 0, "https://example.com/", why), LFE_UNSUPPORTED);
    printf("  said: %s\n", why);
    CHECK(strstr(why, "pages of the web need") && strstr(why, page_host));
    /* The application's own pages do without. */
    char path[1024];
    snprintf(path, sizeof path, "%s/own.html", folder);
    FILE *f = fopen(path, "w");
    fputs("<body style='background:rgb(120,0,120)'>", f);
    fclose(f);
    site *s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, path), LFE_OK);
    UNTIL(s, SHOWS(s, 50, 50, 120, 0, 120));
    end(s);
}

/* ---- What the engine does wrong and the library puts right, in the pages of the application and the web's. ---- */

/* How much of the picture is dark: how thick its letters are. */
static uint64_t ink(site *s) {
    lfe_frame f = {.size = sizeof f};
    if (lfe_view_copy_pixels(s->view, &f, NULL, 0) != LFE_BUFFER_TOO_SMALL) return 0;
    uint64_t size = (uint64_t)f.stride * f.height, dark = 0;
    uint8_t *pixels = malloc(size);
    if (lfe_view_copy_pixels(s->view, &f, pixels, size) == LFE_OK)
        for (uint64_t i = 1; i < size; i += 4) dark += 255u - pixels[i];
    free(pixels);
    return dark;
}

/* A page of the text given, opened as one of the application's own (`folder` not null) or of the web. */
static site *page_of(const char *folder, const char *path, const char *text) {
    site *s = site_of(0, LFE_FORMAT_BGRA);
    if (folder) {
        char file[1024];
        snprintf(file, sizeof file, "%s%s.html", folder, path);
        FILE *f = fopen(file, "w");
        fputs(text, f);
        fclose(f);
        IS(lfe_view_open(s->view, file), LFE_OK);
    } else {
        IS(lfe_view_open(s->view, at(path)), LFE_OK);
    }
    UNTIL(s, s->loads == 1);
    IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
    return s;
}

/* Clicks, and waits for the last thing the page says of it; `not` is not said. */
static void clicked(site *s, float x, float y, const char *said, const char *not) {
    s->console[0] = 0;
    click(s, x, y);
    double until = now() + PATIENCE;
    while (look(s), !strstr(s->console, said) && now() < until) rest(2);
    run_for(s, 0.1);
    check(strstr(s->console, said) != NULL, said, __LINE__);
    check(!not || !strstr(s->console, not), not, __LINE__);
    if (!strstr(s->console, said)) printf("  at %.0f %.0f: %s", x, y, s->console);
}

static void mended(const char *folder) {
    for (int web = 0; web < 2; web++) {
        /* What the lines of a text pass by is where it is seen: a click there is its own, and nobody else's. */
        site *s = page_of(web ? NULL : folder, "/wrapped", WRAPPED);
        IS(lfe_view_pointer(s->view, LFE_POINTER_MOVE, 25, 10, 0, 0), LFE_OK);
        UNTIL(s, strcmp(s->cursor, "pointer") == 0);
        clicked(s, 25, 10, "at #one", "on p");
        IS(lfe_view_pointer(s->view, LFE_POINTER_MOVE, 100, 30, 0, 0), LFE_OK);
        UNTIL(s, strcmp(s->cursor, "pointer") != 0);
        clicked(s, 100, 30, "on p", "on a");
        clicked(s, 30, 100, "at #two", "on p");
        clicked(s, 10, 80, "on p", "on a");
        clicked(s, 180, 155, "at #three", "on p");
        clicked(s, 21, 219, "checked true", "on p");
        clicked(s, 21, 219, "checked false", "on p");
        CHECK(s->loads == 1 && s->navigations == 0);
        end(s);

        /* Tab goes to the next field: what is typed in the same breath, a password, is not in the one left. */
        s = page_of(web ? NULL : folder, "/fields", FIELDS);
        click(s, 50, 15);
        IS(lfe_view_text(s->view, "ada", 3), LFE_OK);
        type(s, "Tab", 0, "\t");
        IS(lfe_view_text(s->view, "secret", 6), LFE_OK);
        UNTIL(s, strstr(s->console, "has ada&secret&\n"));
        CHECK(!strstr(s->console, "adas"));
        type(s, "Tab", LFE_MOD_SHIFT, NULL);
        IS(lfe_view_text(s->view, "bob", 3), LFE_OK);
        UNTIL(s, strstr(s->console, "has bob&secret&\n"));
        /* But where the page takes the key, it has it. */
        type(s, "Tab", 0, NULL);
        type(s, "Tab", 0, NULL);
        type(s, "Tab", 0, NULL);
        IS(lfe_view_text(s->view, "x", 1), LFE_OK);
        UNTIL(s, strstr(s->console, "has bob&secret&+x\n"));
        end(s);
    }
    CHECK(no_child_is_left());

    /* No hyphen is drawn in the middle of a line, over the letters. */
    uint64_t dark[2];
    for (int i = 0; i < 2; i++) {
        site *s = page_of(NULL, i ? "/hyphens?auto" : "/hyphens?none", NULL);
        dark[i] = ink(s);
        end(s);
    }
    CHECK(dark[0] > 0 && dark[0] == dark[1]);

    /* The other ways from a page to the next. */
    site *s = page_of(NULL, "/refresh", NULL);
    UNTIL(s, strcmp(s->address, at("/second?refreshed")) == 0);
    IS(lfe_view_open(s->view, at("/self")), LFE_OK);
    UNTIL(s, strcmp(s->address, at("/second?self")) == 0);
    CHECK(s->opens == 0);

    /* A script without end is cut, and the page goes on. */
    IS(lfe_view_open(s->view, at("/endless")), LFE_OK);
    UNTIL(s, strcmp(s->title, "Endless") == 0 && SHOWS(s, 50, 50, 0, 0, 200));
    double start = now();
    click(s, 50, 50);
    click(s, 50, 50);
    while (look(s), !SHOWS(s, 50, 50, 0, 200, 0) && now() - start < 30 + PATIENCE) rest(20);
    CHECK(SHOWS(s, 50, 50, 0, 200, 0));
    printf("  a script without end was cut after %.1f s\n", now() - start);
    end(s);
    CHECK(no_child_is_left());
}

/* The weights of a variable font are the engine's to make, on the disk: a site's font, and the system's own. */
static void fonts(const char *folder) {
    (void)folder;
    if (access(VARIABLE, R_OK) != 0) {
        printf("  no %s: variable fonts are not tried\n", VARIABLE);
        return;
    }
    static const char *PAGES[][2] = {{"/weight?100", "/weight?900"}, {"/weight?100&system", "/weight?900&system"}};
    for (int i = 0; i < 2; i++) {
        uint64_t dark[2];
        for (int j = 0; j < 2; j++) {
            forget_asked();
            site *s = page_of(NULL, PAGES[i][j], NULL);
            UNTIL(s, was_asked("GET /drawn"));
            IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 30000), LFE_OK);
            dark[j] = ink(s);
            end(s);
        }
        printf("  %s: %llu, %s: %llu\n", PAGES[i][0], (unsigned long long)dark[0], PAGES[i][1], (unsigned long long)dark[1]);
        CHECK(dark[0] > 0 && dark[1] > dark[0] * 3 / 2);
    }

    /* One that makes them without end is ended, and the reason is told. */
    site *s = site_of(0, LFE_FORMAT_BGRA);
    IS(lfe_view_open(s->view, at("/weights")), LFE_OK);
    UNTIL(s, s->loads == 1);
    double start = now();
    while (look(s), s->failed == 0 && now() - start < 4 * PATIENCE) rest(2);
    printf("  after %.1f s: %s\n", now() - start, s->why);
    CHECK(s->failed == 1 && strstr(s->why, "more fonts than it may have"));
    end(s);
    CHECK(no_child_is_left() && no_folder_is_left());
}

/* The page host has the place its application has with the system's scheduler, and follows it. */
static void role(const char *folder) {
    (void)folder;
    /* (Not in the system's headers: PRIO_DARWIN_ROLE, and its UI_FOCAL, the application in front, and UI, one behind.) */
    enum { ROLE = 6, FOCAL = 1, UI = 2 };
    CHECK(setpriority(ROLE, 0, FOCAL) == 0 && getpriority(ROLE, 0) == FOCAL);
    site *s = page_of(NULL, "/", NULL);
    pid_t host = 0;
    CHECK(children(&host) == 1);
    CHECK(getpriority(ROLE, (id_t)host) == FOCAL);
    CHECK(setpriority(ROLE, 0, UI) == 0);
    IS(lfe_view_focus(s->view, 0), LFE_OK);
    UNTIL(s, getpriority(ROLE, (id_t)host) == UI);
    CHECK(setpriority(ROLE, 0, FOCAL) == 0);
    IS(lfe_view_pointer(s->view, LFE_POINTER_MOVE, 20, 20, 0, 0), LFE_OK);
    UNTIL(s, getpriority(ROLE, (id_t)host) == FOCAL);
    setpriority(ROLE, 0, 0);
    end(s);
    CHECK(no_child_is_left());
}

/* A window whose edge is dragged: a picture of another size at each step. What the pictures held is not kept. */
static void sizes(const char *folder) {
    static char text[1 << 14];
    size_t n = (size_t)snprintf(text, sizeof text, "<!doctype html><title>t</title><style>body{font:16px Helvetica}</style>");
    for (int i = 0; i < 60; i++) n += (size_t)snprintf(text + n, sizeof text - n, "<p>Some words of an article, long enough to wrap.</p>");
    double first = 0;
    for (int web = 0; web < 2; web++) {
        site *s = page_of(web ? NULL : folder, web ? "/" : "/sizes", text);
        IS(lfe_view_resize(s->view, 1000, 700, 2), LFE_OK);
        run_for(s, 0.5);
        double before = held(), most = before;
        /* (Against the first of the two: what one leaves, the other would hide.) */
        if (web == 0) first = before;
        unsigned dice = 3;
        for (int i = 0; i < 400; i++) {
            dice = dice * 1103515245u + 12345u;
            int frames = s->frames;
            IS(lfe_view_resize(s->view, 200 + (dice >> 16) % 1200, 200 + (dice >> 8) % 800, 2), LFE_OK);
            for (double end = now() + 0.1; look(s), s->frames == frames && now() < end;) rest(1);
            if (held() > most) most = held();
        }
        IS(lfe_view_resize(s->view, 1000, 700, 2), LFE_OK);
        run_for(s, 1);
        double after = held();
        int frames = s->frames;
        end(s);
        rest(300);
        printf("  %s: %.0f MB, after 400 sizes %.0f (%.0f at most, %d pictures), closed %.0f\n", web ? "a site" : "a page", before, after,
               most, frames, held());
        CHECK(frames > 200);
        CHECK(after < first + 60);
        CHECK(held() < first + 60);
    }
}

static const struct {
    const char *name;
    void (*run)(const char *folder);
} PARTS[] = {
    {"refused", refused}, {"application", run_by_the_application}, {"library", run_by_the_library}, {"own", own}, {"answers", answers},
    {"killed", killed},   {"two", two},                            {"pace", pace},                  {"late", late},
    {"allowed", allowed}, {"others", others},                      {"links", links},                {"documents", documents},
    {"taken", taken},     {"over", over},                          {"between", between},            {"known", known},
    {"stays", stays},     {"meanwhile", meanwhile}, {"replaced", replaced},                {"scripts", scripts},            {"ways", ways},
    {"endless", endless},
    {"closing", closing}, {"threads", threads},                    {"alone", alone},                {"mended", mended},
    {"fonts", fonts},     {"role", role},                          {"sizes", sizes},
};

int main(int count, char **args) {
    if (count < 3) {
        fprintf(stderr, "web <an empty folder> <the page host's folder> [part]\n");
        return 2;
    }
    const char *part = count > 3 ? args[3] : "";
    page_host = realpath(args[2], NULL);
    if (!page_host) page_host = args[2];
    setvbuf(stdout, NULL, _IOLBF, 0);
    signal(SIGPIPE, SIG_IGN);
    /* (No compiler, but where a page of Froglet's is what is tried.) */
    if (getenv("LILYFRAME_FROG")) snprintf(compiler, sizeof compiler, "%s", getenv("LILYFRAME_FROG"));
    setenv("LILYFRAME_FROG", "", 1);
    lfe_library_options o = {.size = sizeof o, .page_host = page_host};
    IS(lfe_init(LFE_ABI_VERSION, &o), LFE_OK);
    if (strcmp(part, "victim") == 0 || strcmp(part, "leaves") == 0) return count > 4 ? victim(args[4], *part == 'l') : 2;
    port = start_server();
    port2 = start_server();
    /* (The library takes whole paths alone.) */
    char *folder = realpath(args[1], NULL);
    if (!folder) {
        perror(args[1]);
        return 2;
    }
    if (strcmp(part, "missing") == 0) missing(folder);
    for (size_t i = 0; i < sizeof PARTS / sizeof *PARTS && strcmp(part, "missing") != 0; i++) {
        if (*part && strcmp(part, PARTS[i].name) != 0) continue;
        printf("%s\n", PARTS[i].name);
        double start = now();
        PARTS[i].run(folder);
        printf("  %.1f s\n", now() - start);
    }
    free(folder);
    ending = 1;
    CHECK(no_child_is_left() && no_folder_is_left());
    printf("%d checks, %d failed\n", checks, failures);
    return failures != 0;
}
