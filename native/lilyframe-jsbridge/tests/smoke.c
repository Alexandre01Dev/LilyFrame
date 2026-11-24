/*
 * The JS bridge from a plain C program, as FrogLight or any host without .NET would use it: the library loaded at run
 * time, a page given, its scripts run, a click sent, what changed read back.
 *   Windows: cl /nologo /I include tests\smoke.c /Fe:target\smoke.exe && target\smoke.exe target\release\lilyframe_jsbridge.dll
 *   macOS:   cc -I include tests/smoke.c -o target/smoke && target/smoke target/release/liblilyframe_jsbridge.dylib
 *   Linux:   cc -I include tests/smoke.c -o target/smoke -ldl && target/smoke target/release/liblilyframe_jsbridge.so
 * Exit code 0 when everything is as expected.
 */
#define _CRT_SECURE_NO_WARNINGS
#include "lilyframe_jsbridge.h"
#include <stdio.h>
#include <string.h>

#ifdef _WIN32
#  include <windows.h>
#  define LOAD(path) ((void *)LoadLibraryA(path))
#  define FIND(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#else
#  include <dlfcn.h>
#  define LOAD(path) dlopen(path, RTLD_NOW)
#  define FIND(lib, name) dlsym(lib, name)
#endif

static uint32_t (*abi_version)(void);
static lfjs *(*create)(lfjs_host, void *, size_t, size_t, uint32_t);
static void (*destroy)(lfjs *);
static int (*call)(lfjs *, const char *, const char *, size_t);
static int (*eval)(lfjs *, const char *, size_t, const char *, int);
static int (*run_jobs)(lfjs *);
static const char *(*text)(lfjs *, size_t *);
static const char *(*error)(lfjs *, size_t *);
static void (*result)(lfjs *, const char *, size_t);
static void (*set_budget)(lfjs *, uint32_t);

static char console_log[4096];

static int host(void *user, lfjs *js, const char *op, size_t op_length, const char *arg, size_t arg_length)
{
    (void)user;
    if (op_length == 7 && memcmp(op, "console", 7) == 0) {
        strncat(console_log, arg, arg_length < 1000 ? arg_length : 1000);
        strcat(console_log, "\n");
    } else if (op_length == 3 && memcmp(op, "box", 3) == 0) {
        result(js, "[0,0,120,30]", 12);
    }
    return 0;
}

static const char *page =
    "{\"href\":\"file:///smoke.html\",\"document\":{\"i\":0,\"t\":\"#document\",\"c\":["
    "{\"i\":1,\"t\":\"html\",\"a\":{},\"c\":[{\"i\":2,\"t\":\"body\",\"a\":{},\"c\":["
    "{\"i\":3,\"t\":\"button\",\"a\":{\"id\":\"go\"},\"c\":[{\"i\":4,\"x\":\"0 clicks\"}]},"
    "{\"i\":5,\"t\":\"script\",\"a\":{},\"r\":\"let n = 0; const b = document.getElementById('go');"
    " b.addEventListener('click', () => { b.textContent = ++n + (n === 1 ? ' click' : ' clicks'); b.classList.toggle('on'); });"
    " console.log('width', b.getBoundingClientRect().width);\"}"
    "]}]}]}}";

static int check(int ok, const char *what)
{
    printf("%s %s\n", ok ? "ok  " : "FAIL", what);
    return ok ? 0 : 1;
}

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc < 2) {
        fprintf(stderr, "usage: smoke <path of lilyframe_jsbridge>\n");
        return 2;
    }
    void *lib = LOAD(argv[1]);
    if (lib == NULL) {
        fprintf(stderr, "cannot load %s\n", argv[1]);
        return 2;
    }
    abi_version = (uint32_t (*)(void))FIND(lib, "lfjs_abi_version");
    create = (lfjs *(*)(lfjs_host, void *, size_t, size_t, uint32_t))FIND(lib, "lfjs_new");
    destroy = (void (*)(lfjs *))FIND(lib, "lfjs_free");
    call = (int (*)(lfjs *, const char *, const char *, size_t))FIND(lib, "lfjs_call");
    eval = (int (*)(lfjs *, const char *, size_t, const char *, int))FIND(lib, "lfjs_eval");
    run_jobs = (int (*)(lfjs *))FIND(lib, "lfjs_run_jobs");
    text = (const char *(*)(lfjs *, size_t *))FIND(lib, "lfjs_text");
    error = (const char *(*)(lfjs *, size_t *))FIND(lib, "lfjs_error");
    result = (void (*)(lfjs *, const char *, size_t))FIND(lib, "lfjs_result");
    set_budget = (void (*)(lfjs *, uint32_t))FIND(lib, "lfjs_set_budget");
    int failures = check(abi_version != NULL && abi_version() == LFJS_ABI_VERSION, "ABI version 1");
    lfjs *js = create(host, NULL, 32u << 20, 1u << 20, LFJS_DOM);
    failures += check(js != NULL, "a world with the DOM");
    if (js == NULL)
        return 1;
    /* Nothing a page runs may hold the host for more than a second. */
    set_budget(js, 1000);
    failures += check(call(js, "__lily_load", page, strlen(page)) == LFJS_OK, "the page given");
    failures += check(call(js, "__lily_run", "", 0) == LFJS_OK, "its scripts run");
    call(js, "__lily_mutations", "", 0);
    const char *click = "{\"target\":4,\"type\":\"click\",\"class\":\"mouse\"}";
    failures += check(call(js, "__lily_event", click, strlen(click)) == LFJS_OK, "a click on the button's text");
    run_jobs(js);
    call(js, "__lily_mutations", "", 0);
    size_t length = 0;
    const char *changes = text(js, &length);
    printf("     changes: %.*s\n", (int)length, changes);
    failures += check(strstr(changes, "\"x\":\"1 click\"") != NULL, "the button's text changed, sent back");
    failures += check(strstr(changes, "\"n\":\"class\",\"v\":\"on\"") != NULL, "its class too");
    failures += check(strstr(console_log, "width 120") != NULL, "the host answered the layout query");
    const char *loop = "for (;;) {}";
    failures += check(eval(js, loop, strlen(loop), "loop.js", 0) == LFJS_INTERRUPTED, "an endless loop stopped by the budget");
    (void)error;
    destroy(js);
    printf("%s\n", failures == 0 ? "all good" : "failures");
    return failures == 0 ? 0 : 1;
}
