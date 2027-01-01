/*
 * lilyjs: QuickJS (quickjs-ng) behind an ABI of UTF-8 strings, for LilyFrame's iframes. See lilyjs.h.
 * LilyFrame's licence (see LICENSE); QuickJS itself keeps its MIT licence.
 */
#include "lilyjs.h"
#include "quickjs.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/*
 * LILYJS_BELLARD: Fabrice Bellard's QuickJS instead of quickjs-ng (build.rs, feature bellard). Its API is ng's but for
 * a few calls; what ng has and it has not here: LilyFrame's lazy function bodies (a function's body read on its first
 * call; here the whole script is read), a module read under another name (here under the name it was compiled with),
 * the DOMException intrinsic (the DOM's script defines one). Its envelopes say so: an ng envelope is refused.
 */
#ifdef LILYJS_BELLARD
#  define JS_GetVersion() ("bellard " CONFIG_VERSION)
#  define LILYJS_ENGINE_FIELD ("b" CONFIG_VERSION "+lf2")
#  define JS_IsError(value) JS_IsError(ctx, value)
#  define JS_IsPromise(value) (JS_PromiseState(js->ctx, value) >= 0)
#endif

#if defined(_WIN32)
#  define WIN32_LEAN_AND_MEAN
#  include <windows.h>
#else
#  include <fcntl.h>
#  include <sys/mman.h>
#  include <sys/stat.h>
#  include <unistd.h>
#endif
#if !defined(_WIN32)
#  include <pthread.h>
#endif

/* How much of the calling thread's stack is left below here (0: not known). */
static size_t stack_left(void)
{
    char here;
#if defined(_WIN32)
    ULONG_PTR low = 0, high = 0;
    GetCurrentThreadStackLimits(&low, &high);
    return low != 0 && (ULONG_PTR)&here > low ? (size_t)((ULONG_PTR)&here - low) : 0;
#elif defined(__APPLE__)
    pthread_t self = pthread_self();
    char *top = (char *)pthread_get_stackaddr_np(self);
    size_t size = pthread_get_stacksize_np(self);
    return top != NULL && &here > top - size ? (size_t)(&here - (top - size)) : 0;
#elif defined(__linux__)
    pthread_attr_t attr;
    void *low = NULL;
    size_t size = 0;
    if (pthread_getattr_np(pthread_self(), &attr) != 0)
        return 0;
    pthread_attr_getstack(&attr, &low, &size);
    pthread_attr_destroy(&attr);
    return low != NULL && &here > (char *)low ? (size_t)(&here - (char *)low) : 0;
#else
    return 0;
#endif
}

/* The stack scripts may use when the host gives no size: QuickJS's own (JS_DEFAULT_STACK_SIZE), as before N4. */
#define DEFAULT_STACK (1024u * 1024u)

/* What the host keeps of the stack left when scripts are entered, under their frames: the deepest work a script can set
   off runs there (a host call from a script lays a page out, compiles one, serialises one). Half of what is left, and
   4 MiB once that is more than 8. FrogLight's reflow of a page 500 levels deep takes 1 to 2 MiB: with 256 KiB kept and
   its size 0 taken as all but that, a 6 KB page whose script recursed to its limit and asked for a box ended it (the
   audit's counter-check of 2026-11-25, C-1). */
#define HOST_RESERVE (4u * 1024u * 1024u)

struct lilyjs {
    JSRuntime *rt;
    JSContext *ctx;
    lilyjs_host host;
    void *user;
    JSValue result;      /* the current host call's result */
    int in_host;         /* host calls in progress */
    uint32_t budget;     /* milliseconds per entry point, 0 for none */
    uint64_t deadline;   /* when the current entry point runs out, 0 for never */
    uint64_t outer_native_deadline; /* the native operations' deadline when this world was entered (another world's) */
    int interrupted;
    /* Told to stop from another thread (lilyjs_interrupt: a worker terminated): every script it runs ends. */
    volatile int stop_requested;
    /* A break asked from another thread (lilyjs_ask_turn). */
    volatile int turn_requested;
    /* What the main realm is (LILYJS_REALM_MAIN; a worker's world: LILYJS_REALM_WORKER, workers.rs). */
    int main_kind;
    int depth;           /* entry points in progress (a host call may call back in) */
    size_t stack_size;   /* the stack scripts may use, as the host asked (0: QuickJS's own) */
    char *text;
    size_t text_length;
    char *error;
    size_t error_length;
    /* Bytecode the host gave (lilyjs_add_bytecode), by its source's hash. */
    struct bytecode {
        uint64_t hash;
        uint32_t flags;
        struct payload_block *block; /* counted: functions still to read keep it too */
        const uint8_t *payload;
        size_t length;
        /* Given from the host's sealed cache (lilyjs_give_cached): bound to its source, its length and keyed digest
           (an evaluated source with the same hash but another digest is not given it). */
        int bound;
        size_t source_length;
        uint8_t digest[16];
    } *bytecode;
    size_t bytecode_count, bytecode_capacity;
    uint32_t bytecode_hits;
    /* The native DOM (src/dom), when the world has one; freed with the world. */
    void *dom;
    /* The DOM's bytecode (an envelope the Rust side keeps for the process), for the realms of iframes. */
    const uint8_t *dom_bytecode;
    size_t dom_bytecode_length;
    /* Other realms (contexts of this runtime): an iframe's window or a worker's scope each; freed with the world. */
    struct lilyjs_realm *realms;
    size_t realm_count, realm_capacity;
    /* Compiling (lilyjs_compile): a module's imports are placeholders, resolved for real when it runs. */
    int compiling;
    /* The host's entry points the main realm's DOM registered (__lily_entries): what lilyjs_call calls by a __lily_
       name, never the global object's property of that name, which a page's script could have made. */
    JSValue entries;
    /* The realm whose script is in the host call in progress (lilyjs_calling_realm): 0 the main one, else its index + 1,
       and its kind. */
    int calling_realm, calling_kind;
    /* The page the host is in (lilyjs_enter_page), or whose script asks it something: 0 the world's own, else the realm of
       an iframe's page of the same origin that lives here too (lilyjs_new_page). What the host calls runs in it, and
       lilyjs_user is its. */
    int page;
    /* The internal classes value_kind_call tells apart, by the class ids of values made as the world's first realm was
       made (kind_classes set then): a runtime keeps one id per built-in class for all its contexts. */
    JSClassID kind_class[11];
    int kind_classes;
};

/*
 * A realm of the world besides the main one (another context of its runtime): an iframe's window (frameScripts, kind
 * LILYJS_REALM_FRAME), its DOM the world's; or a worker's global scope (LILYJS_REALM_WORKER), with a native DOM of its
 * own (`dom`, freed with the world) and its own copy of the DOM's script, so that it holds no object of the realm that
 * made it (C2, audit 2026-11-25: a worker given the page's functions reached the page's global through their
 * constructor). The host entries its DOM registered (__lily_entries) are kept here.
 */
#define LILYJS_REALM_MAIN 0
#define LILYJS_REALM_FRAME 1
#define LILYJS_REALM_WORKER 2
struct lilyjs_realm {
    JSContext *ctx;
    int kind;
    void *dom;
    JSValue entries;
    /* Let go (release_realm_call): `ctx` is no reference of the bridge's any more, only what its code that runs on is
       known by while it lives (a context freed since, its address taken by a newer realm, is found in that one's slot
       first: realm_of looks from the newest). */
    int released;
    /* The page it is of: itself when it is an iframe's page the host shows (lilyjs_new_page), else the one that made it;
       that page's document (0: the world's own), and what the host's callback is given for it (NULL: the world's). */
    int page;
    uint32_t root;
    void *user;
};

void lfdom_free(void *w);
void *lfdom_new(void);
void dombind_install(JSContext *ctx);

/* The realm a context is, with its id (0 the main one): NULL for the main one. */
static struct lilyjs_realm *realm_of(lilyjs *js, JSContext *ctx, int *id)
{
    if (ctx != js->ctx)
        for (size_t i = js->realm_count; i-- > 0;)
            if (js->realms[i].ctx == ctx) {
                if (id)
                    *id = (int)i + 1;
                return &js->realms[i];
            }
    if (id)
        *id = 0;
    return NULL;
}

/* What the host's callback is given for the page it is in (`page`). */
static void *user_of(lilyjs *js)
{
    if (js->page > 0 && (size_t)js->page <= js->realm_count && js->realms[js->page - 1].user)
        return js->realms[js->page - 1].user;
    return js->user;
}

/* The context of the page the host is in. */
static JSContext *here(lilyjs *js)
{
    if (js->page > 0 && (size_t)js->page <= js->realm_count && !js->realms[js->page - 1].released)
        return js->realms[js->page - 1].ctx;
    return js->ctx;
}

/* The document of the page a context is of (0: the world's own): dombind.c's records and host ids are that page's. */
uint32_t lilyjs_root_of(JSContext *ctx)
{
    struct lilyjs_realm *r = realm_of((lilyjs *)JS_GetContextOpaque(ctx), ctx, NULL);
    return r ? r->root : 0;
}

extern uint32_t lfdom_past_budget(void);

void *lilyjs_dom_of(JSContext *ctx)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    struct lilyjs_realm *r = realm_of(js, ctx, NULL);
    return r && r->dom ? r->dom : js->dom;
}

/* Whether the world ctx runs is past its budget, then interrupted: a long native operation (dombind.c's queries) that
   stopped there throws instead of answering with what it found so far, and the script ends interrupted (the audit's
   counter-check of 2026-11-25, C-2-bis). */
int lilyjs_past_budget(JSContext *ctx)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    /* The clock the native operations stopped on (dom/mod.rs, past_budget), not this one's 16 ms ticks. */
    if (js == NULL || js->deadline == 0 || !lfdom_past_budget())
        return 0;
    js->interrupted = 1;
    return 1;
}

LILYJS_API int lilyjs_calling_realm(lilyjs *js, int *kind)
{
    if (kind)
        *kind = js->in_host ? js->calling_kind : 0;
    return js->in_host ? js->calling_realm : 0;
}

/* From any thread: the world's scripts are stopped at their next interrupt check, and every one after (a worker
   terminated, workers.rs). */
LILYJS_API void lilyjs_interrupt(lilyjs *js)
{
    js->stop_requested = 1;
}

/* From any thread: a break for the host at the world's next interrupt check. */
LILYJS_API void lilyjs_ask_turn(lilyjs *js)
{
    js->turn_requested = 1;
}

/* The main realm's kind (a worker's world is a worker's scope: every check by realm sees it so), set before its
   scripts run. */
LILYJS_API void lilyjs_set_main_kind(lilyjs *js, int kind)
{
    js->main_kind = kind;
}

/* The kind of realm a context is (LILYJS_REALM_MAIN, _FRAME, _WORKER), known by the context a native call comes from:
   IndexedDB is the page's realm's alone (dombind.c's idb). */
int lilyjs_realm_kind_of(JSContext *ctx)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    struct lilyjs_realm *r = realm_of(js, ctx, NULL);
    return r ? r->kind : js->main_kind;
}

/* The world's native DOM (NULL for a world without it): its capabilities are kept there. */
void *lilyjs_dom(lilyjs *js)
{
    return js->dom;
}

LILYJS_API void *lilyjs_user(lilyjs *js)
{
    return js ? user_of(js) : NULL;
}

LILYJS_API void lilyjs_install_dom(lilyjs *js, void *dom)
{
    js->dom = dom;
    dombind_install(js->ctx);
}

LILYJS_API void lilyjs_set_dom_bytecode(lilyjs *js, const uint8_t *data, size_t length)
{
    js->dom_bytecode = data;
    js->dom_bytecode_length = length;
}

LILYJS_API void lilyjs_trim(lilyjs *js)
{
    if (js && js->rt)
        JS_RunGC(js->rt);
}

/* ---- Bytecode envelopes (lilyjs.h). ---- */

#define ENVELOPE_HEADER 48
static const uint8_t ENVELOPE_MAGIC[8] = {'L', 'F', 'J', 'S', 'B', 'C', 0, 1};

static uint64_t fnv1a(const uint8_t *data, size_t length)
{
    uint64_t hash = 0xcbf29ce484222325ull;
    for (size_t i = 0; i < length; i++) {
        hash ^= data[i];
        hash *= 0x100000001b3ull;
    }
    return hash;
}

static void put32(uint8_t *p, uint32_t v)
{
    for (int i = 0; i < 4; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}

static void put64(uint8_t *p, uint64_t v)
{
    for (int i = 0; i < 8; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}

static uint32_t get32(const uint8_t *p)
{
    uint32_t v = 0;
    for (int i = 0; i < 4; i++)
        v |= (uint32_t)p[i] << (8 * i);
    return v;
}

static uint64_t get64(const uint8_t *p)
{
    uint64_t v = 0;
    for (int i = 0; i < 8; i++)
        v |= (uint64_t)p[i] << (8 * i);
    return v;
}

/* This QuickJS's version as an envelope writes it: 16 bytes, NUL-padded; "+lf2": LilyFrame's layout of functions (the
   body behind its length, read on the first call), so an envelope of the old layout is refused (its source runs). */
static void engine_field(uint8_t field[16])
{
    char version[32];
#ifdef LILYJS_ENGINE_FIELD
    snprintf(version, sizeof version, "%s", LILYJS_ENGINE_FIELD);
#else
    snprintf(version, sizeof version, "%s+lf2", JS_GetVersion());
#endif
    size_t n = strlen(version);
    memset(field, 0, 16);
    memcpy(field, version, n < 15 ? n : 15);
}

/* The envelope of what JS_Eval compiled (a script's function or a module) from `code`, malloc'd and NUL-ended, its
   length out; NULL when it cannot be written: `why` 1, JS_WriteObject failed (its exception pending); 2, out of memory. */
static uint8_t *write_envelope(JSContext *ctx, const char *code, size_t length, JSValueConst function, uint32_t flags,
                               size_t *envelope_length, int *why)
{
    int write = JS_WRITE_OBJ_BYTECODE;
#ifndef LILYJS_BELLARD
    /* Stripped: no source text; and no debug information but for a module, which needs its name (import.meta finds
       its module by the name its functions carry). */
    if (flags & LILYJS_BYTECODE_STRIP)
        write |= (flags & LILYJS_BYTECODE_MODULE) ? JS_WRITE_OBJ_STRIP_SOURCE : JS_WRITE_OBJ_STRIP_SOURCE | JS_WRITE_OBJ_STRIP_DEBUG;
#endif
    size_t size = 0;
    uint8_t *bytes = JS_WriteObject(ctx, &size, function, write);
    if (bytes == NULL) {
        *why = 1;
        return NULL;
    }
    uint8_t *envelope = (uint8_t *)malloc(ENVELOPE_HEADER + size + 1);
    if (envelope == NULL) {
        js_free(ctx, bytes);
        *why = 2;
        return NULL;
    }
    memcpy(envelope, ENVELOPE_MAGIC, 8);
    put32(envelope + 8, flags & (LILYJS_BYTECODE_MODULE | LILYJS_BYTECODE_STRIP));
    engine_field(envelope + 12);
    put64(envelope + 28, fnv1a((const uint8_t *)code, length));
    put64(envelope + 36, fnv1a(bytes, size));
    put32(envelope + 44, (uint32_t)size);
    memcpy(envelope + ENVELOPE_HEADER, bytes, size);
    envelope[ENVELOPE_HEADER + size] = 0;
    js_free(ctx, bytes);
    *envelope_length = ENVELOPE_HEADER + size;
    return envelope;
}

/* A site's bytecode as the world keeps it, counted, as functions still to read keep it too (JS_ReadObjectLazy): a copy
   (data), or its file mapped (view: the file's pages, shared and given back by the system, not the world's own). */
typedef struct payload_block {
    int refs;
    void *view;
    size_t view_length;
    /* A code cache file's handle (Windows), kept open without write sharing while its pages are read: no process can
       open it to change it after its seal was checked. NULL otherwise. */
    void *file;
    uint8_t data[];
} payload_block;

static void payload_release(void *opaque)
{
    payload_block *p = (payload_block *)opaque;
    if (--p->refs != 0)
        return;
    if (p->view) {
#if defined(_WIN32)
        UnmapViewOfFile(p->view);
#else
        munmap(p->view, p->view_length);
#endif
    }
#if defined(_WIN32)
    if (p->file)
        CloseHandle((HANDLE)p->file);
#endif
    free(p);
}

/* An envelope this QuickJS can run, its parts out; 0 otherwise (another version, damaged, not an envelope). */
static int open_envelope(const uint8_t *data, size_t length, const uint8_t **payload, size_t *payload_length,
                         uint32_t *flags, uint64_t *source_hash)
{
    uint8_t engine[16];
    if (data == NULL || length < ENVELOPE_HEADER || memcmp(data, ENVELOPE_MAGIC, 8) != 0)
        return 0;
    engine_field(engine);
    if (memcmp(data + 12, engine, 16) != 0)
        return 0;
    uint32_t n = get32(data + 44);
    if ((size_t)n != length - ENVELOPE_HEADER || fnv1a(data + ENVELOPE_HEADER, n) != get64(data + 36))
        return 0;
    *flags = get32(data + 8);
    *source_hash = get64(data + 28);
    *payload = data + ENVELOPE_HEADER;
    *payload_length = n;
    return 1;
}

/* A script's or a module's function read from its bytecode (lazily from `kept`, which the world keeps for its functions
   still to read); JS_EXCEPTION when it does not read. */
static JSValue read_payload(JSContext *ctx, const uint8_t *payload, size_t length, payload_block *kept)
{
    JSValue function;
#ifndef LILYJS_BELLARD
    if (kept) {
        /* the world keeps it: the functions under the script's own are read on their first call */
        kept->refs++;
        function = JS_ReadObjectLazy(ctx, payload, length, JS_READ_OBJ_BYTECODE, JS_ATOM_NULL, payload_release, kept);
    } else
#endif
    {
        (void)kept;
        function = JS_ReadObject(ctx, payload, length, JS_READ_OBJ_BYTECODE);
    }
    return function;
}

/* A function read from bytecode, run (consumed by JS_EvalFunction); a module's imports resolved first. */
static JSValue global_function(JSContext *ctx, const char *name);
/* import.meta.url: the module's address (the DOM's __lily_module_url), its name otherwise. Set on every module before
   it runs: those a module imports (module_loader) and a page's own module script, evaluated by __lily_eval
   (run_function), whose import.meta was otherwise left empty (`new URL('a.webp', import.meta.url)` threw). */
static void set_import_meta(JSContext *ctx, JSModuleDef *m, const char *name)
{
    JSValue meta = JS_GetImportMeta(ctx, m);
    if (!JS_IsException(meta)) {
        JSValue url = JS_UNDEFINED;
        JSValue address = global_function(ctx, "__lily_module_url");
        if (!JS_IsUndefined(address)) {
            JSValue arg = JS_NewString(ctx, name);
            url = JS_Call(ctx, address, JS_UNDEFINED, 1, &arg);
            JS_FreeValue(ctx, arg);
            JS_FreeValue(ctx, address);
            if (JS_IsException(url)) {
                JS_FreeValue(ctx, JS_GetException(ctx));
                url = JS_UNDEFINED;
            }
        }
        if (!JS_IsString(url)) {
            JS_FreeValue(ctx, url);
            url = JS_NewString(ctx, name);
        }
        JS_DefinePropertyValueStr(ctx, meta, "url", url, JS_PROP_C_W_E);
        JS_FreeValue(ctx, meta);
    }
}

static JSValue run_function(JSContext *ctx, JSValue function, uint32_t flags)
{
    if ((flags & LILYJS_BYTECODE_MODULE) && JS_VALUE_GET_TAG(function) == JS_TAG_MODULE) {
        JSModuleDef *m = (JSModuleDef *)JS_VALUE_GET_PTR(function);
        JSAtom atom = JS_GetModuleName(ctx, m);
        const char *name = JS_AtomToCString(ctx, atom);
        JS_FreeAtom(ctx, atom);
        if (name != NULL) {
            set_import_meta(ctx, m, name);
            JS_FreeCString(ctx, name);
        } else
            JS_FreeValue(ctx, JS_GetException(ctx));
    }
    if ((flags & LILYJS_BYTECODE_MODULE) && JS_ResolveModule(ctx, function) < 0) {
        JS_FreeValue(ctx, function);
        return JS_EXCEPTION;
    }
    return JS_EvalFunction(ctx, function);
}

/* A script's bytecode, read and run. */
static JSValue run_payload(JSContext *ctx, const uint8_t *payload, size_t length, uint32_t flags, payload_block *kept)
{
    JSValue function = read_payload(ctx, payload, length, kept);
    if (JS_IsException(function))
        return function;
    return run_function(ctx, function, flags);
}

/* "\0lfjsbc:" and 16 hex digits: what a host answers for a script whose envelope it gave the world (lilyjs.h), instead
   of its source; the hash, or 0 for a source. */
static uint64_t bytecode_marker(const char *code, size_t length)
{
    if (length != 24 || memcmp(code, "\0lfjsbc:", 8) != 0)
        return 0;
    uint64_t hash = 0;
    for (int i = 8; i < 24; i++) {
        char c = code[i];
        int d = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
        if (d < 0)
            return 0;
        hash = hash << 4 | (uint64_t)d;
    }
    return hash;
}

int lilyjs_source_digest(const char *code, size_t length, uint8_t *out);

/* The bytecode the host gave for this source (or this marker), if any. (The code cache's files are not in this table:
   each is run as the block its seal was checked on, never found by a hash another source may share.) An entry given
   from the host's sealed cache is bound to its source: a source (not a marker: the host's) is given it only when its
   length and keyed digest are that source's. */
static const struct bytecode *find_bytecode(lilyjs *js, const char *code, size_t length, int module)
{
    if (js->bytecode_count == 0)
        return NULL;
    uint64_t marked = bytecode_marker(code, length);
    uint64_t hash = marked ? marked : fnv1a((const uint8_t *)code, length);
    uint8_t digest[16];
    int digested = 0;
    for (size_t i = 0; i < js->bytecode_count; i++) {
        const struct bytecode *b = &js->bytecode[i];
        if (b->hash != hash || ((b->flags & LILYJS_BYTECODE_MODULE) != 0) != (module != 0))
            continue;
        if (b->bound && !marked) {
            if (b->source_length != length)
                continue;
            if (!digested) {
                if (!lilyjs_source_digest(code, length, digest))
                    continue;
                digested = 1;
            }
            if (memcmp(b->digest, digest, 16) != 0)
                continue;
        }
        return b;
    }
    return NULL;
}

/* ---- The automatic code cache (src/code_cache.rs, the Rust side: its folder, files and their writing). ---- */

/* A source's cache file: 0 when there is none to use or write (the cache off, a small source, a script `name`d as one
   a page makes up), 1 when the file is there, 2 when it is to be written; its UTF-8 path in `path`. */
int lilyjs_cache_file(const char *code, size_t length, int module, const char *name, char *path, size_t capacity);
/* A mapped cache file's envelope length when its seal holds for this QuickJS, this build, this kind of source and this
   source; 0 otherwise. */
size_t lilyjs_cache_check(const char *path, const char *code, size_t length, int module, const uint8_t *data, size_t size);
/* Writes an envelope to a cache file, sealed for this source and kind. */
void lilyjs_cache_store(const char *path, const uint8_t *data, size_t length, const char *code, size_t code_length,
                        int module);
void lilyjs_cache_forget(const char *path);
static payload_block *map_block(const char *path, int keep_open);

/* What the cache has for a source the host gave no bytecode of: its file mapped and kept open, its seal checked on the
   very pages the world reads, its envelope opened (of this kind, for this source), its parts out, and its block
   returned with one count for the caller, who reads that very payload (functions read on their first call keep the
   block). NULL otherwise, `cache` then saying whether the compile is to be written there (2), at `path`. A file
   refused (its seal, this QuickJS) is forgotten and made again. */
static payload_block *from_cache(const char *code, size_t length, int module, const char *name, int *cache, char *path,
                                 size_t capacity, const uint8_t **payload, size_t *payload_length, uint32_t *flags)
{
    *cache = lilyjs_cache_file(code, length, module, name, path, capacity);
    if (*cache != 1)
        return NULL;
    payload_block *block = map_block(path, 1);
    if (block != NULL) {
        size_t sealed = lilyjs_cache_check(path, code, length, module, (const uint8_t *)block->view, block->view_length);
        uint64_t hash = 0;
        if (sealed != 0 && open_envelope((const uint8_t *)block->view, sealed, payload, payload_length, flags, &hash)
            && ((*flags & LILYJS_BYTECODE_MODULE) != 0) == (module != 0) && hash == fnv1a((const uint8_t *)code, length))
            return block;
        payload_release(block);
    }
    lilyjs_cache_forget(path);
    *cache = 2;
    return NULL;
}

/* What was just compiled from its source, its envelope written to the cache file (nothing when it cannot be). */
static void to_cache(JSContext *ctx, const char *code, size_t length, JSValueConst function, int module, const char *path)
{
    size_t n = 0;
    int why = 0;
    uint8_t *envelope = write_envelope(ctx, code, length, function, module ? LILYJS_BYTECODE_MODULE : 0, &n, &why);
    if (envelope == NULL) {
        if (why == 1)
            JS_FreeValue(ctx, JS_GetException(ctx));
        return;
    }
    lilyjs_cache_store(path, envelope, n, code, length, module);
    free(envelope);
}

/* A script by its source, or by its bytecode when the host gave the bytecode of that very source. */
static JSValue evaluate_in(lilyjs *js, JSContext *ctx, const char *code, size_t length, const char *filename, int module);

static JSValue evaluate(lilyjs *js, const char *code, size_t length, const char *filename, int module)
{
    return evaluate_in(js, here(js), code, length, filename, module);
}

/* A script by its source, or by its bytecode, in a realm. */
static JSValue evaluate_in(lilyjs *js, JSContext *ctx, const char *code, size_t length, const char *filename, int module)
{
    const struct bytecode *b = find_bytecode(js, code, length, module);
    if (b != NULL) {
        js->bytecode_hits++;
        return run_payload(ctx, b->payload, b->length, b->flags, b->block);
    }
    if (bytecode_marker(code, length))
        return JS_ThrowReferenceError(ctx, "the bytecode of '%s' was not given", filename ? filename : "<script>");
    char cache_path[1024];
    int cache = 0;
    const uint8_t *payload = NULL;
    size_t payload_length = 0;
    uint32_t flags = 0;
    payload_block *cached = from_cache(code, length, module, filename, &cache, cache_path, sizeof cache_path, &payload,
                                       &payload_length, &flags);
    if (cached != NULL) {
        JSValue function = read_payload(ctx, payload, payload_length, cached);
        payload_release(cached);
        if (!JS_IsException(function)) {
            js->bytecode_hits++;
            return run_function(ctx, function, flags);
        }
        /* Sealed for this source, yet its bytecode does not read: forgotten, compiled from the source, written again. */
        JS_FreeValue(ctx, JS_GetException(ctx));
        lilyjs_cache_forget(cache_path);
        cache = 2;
    }
    const char *name = filename ? filename : "<script>";
    int type = module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL;
    if (cache != 2) {
        if (!module)
            return JS_Eval(ctx, code, length, name, type);
        /* (Compiled first: its import.meta is set before it runs.) */
        JSValue compiled = JS_Eval(ctx, code, length, name, type | JS_EVAL_FLAG_COMPILE_ONLY);
        if (JS_IsException(compiled))
            return compiled;
        return run_function(ctx, compiled, LILYJS_BYTECODE_MODULE);
    }
    /* Compiled, its bytecode written to the cache, then run as a host's bytecode runs (run_payload). */
    JSValue function = JS_Eval(ctx, code, length, name, type | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(function))
        return function;
    to_cache(ctx, code, length, function, module, cache_path);
    return run_function(ctx, function, module ? LILYJS_BYTECODE_MODULE : 0);
}

static void set_buffer(char **buffer, size_t *length, const char *text, size_t text_length)
{
    free(*buffer);
    *buffer = NULL;
    *length = 0;
    if (text == NULL)
        return;
    *buffer = (char *)malloc(text_length + 1);
    if (*buffer == NULL)
        return;
    memcpy(*buffer, text, text_length);
    (*buffer)[text_length] = 0;
    *length = text_length;
}

/* JS strings as UTF-8 (the audit's M4). QuickJS (quickjs-ng and Bellard's alike) writes a string as UTF-8 except for a
   lone surrogate, an unpaired half of a UTF-16 pair ('x\uD800y', a pair cut at the end, its halves inverted), kept as
   its own three bytes ED A0..BF 80..BF (WTF-8): not UTF-8, which Rust's str and the host are promised. Each becomes
   U+FFFD (EF BF BD, as long), as the web's conversion to a USVString does; a pair written as two halves (CESU-8, which
   JS_ToCStringLen does not write) becomes its character, four bytes for six. Nothing else changes: QuickJS writes no
   other invalid byte (and src/dom/wtf8.rs checks again for the DOM). */

/* The code unit of a surrogate written as three bytes at s[i], else 0. */
static unsigned surrogate_at(const unsigned char *s, size_t n, size_t i)
{
    if (i + 3 > n || s[i] != 0xED || s[i + 1] < 0xA0 || s[i + 1] > 0xBF || (s[i + 2] & 0xC0) != 0x80)
        return 0;
    return 0xD000u | ((s[i + 1] & 0x3Fu) << 6) | (s[i + 2] & 0x3Fu);
}

static int holds_surrogate(const char *text, size_t length)
{
    const unsigned char *s = (const unsigned char *)text;
    const unsigned char *p = s;
    while ((p = (const unsigned char *)memchr(p, 0xED, length - (size_t)(p - s))) != NULL) {
        if (surrogate_at(s, length, (size_t)(p - s)))
            return 1;
        p++;
    }
    return 0;
}

/* Rewrites `text` (its `length` bytes, NUL after them) as UTF-8, in place; returns its length now (never more). */
size_t lilyjs_utf8_in_place(char *text, size_t length)
{
    unsigned char *s = (unsigned char *)text;
    if (text == NULL || !holds_surrogate(text, length))
        return length;
    size_t r = 0, w = 0;
    while (r < length) {
        unsigned unit = surrogate_at(s, length, r);
        if (unit == 0) {
            s[w++] = s[r++];
            continue;
        }
        unsigned low = unit < 0xDC00 ? surrogate_at(s, length, r + 3) : 0;
        if (low >= 0xDC00) {
            unsigned c = 0x10000u + ((unit - 0xD800u) << 10) + (low - 0xDC00u);
            s[w++] = (unsigned char)(0xF0 | (c >> 18));
            s[w++] = (unsigned char)(0x80 | ((c >> 12) & 0x3F));
            s[w++] = (unsigned char)(0x80 | ((c >> 6) & 0x3F));
            s[w++] = (unsigned char)(0x80 | (c & 0x3F));
            r += 6;
        } else {
            s[w++] = 0xEF;
            s[w++] = 0xBF;
            s[w++] = 0xBD;
            r += 3;
        }
    }
    s[w] = 0;
    return w;
}

/* JS_ToCStringLen as UTF-8: the engine's own string when it holds no lone surrogate, else a copy made UTF-8, in *own.
   Freed by lilyjs_free_utf8 with the same *own. NULL with an exception pending, as JS_ToCStringLen. */
const char *lilyjs_to_utf8(JSContext *ctx, size_t *length, JSValueConst value, char **own)
{
    *own = NULL;
    const char *text = JS_ToCStringLen(ctx, length, value);
    if (text == NULL || !holds_surrogate(text, *length))
        return text;
    char *copy = (char *)malloc(*length + 1);
    if (copy == NULL) {
        JS_FreeCString(ctx, text);
        JS_ThrowOutOfMemory(ctx);
        return NULL;
    }
    memcpy(copy, text, *length);
    copy[*length] = 0;
    JS_FreeCString(ctx, text);
    *length = lilyjs_utf8_in_place(copy, *length);
    *own = copy;
    return copy;
}

void lilyjs_free_utf8(JSContext *ctx, const char *text, char *own)
{
    if (own != NULL)
        free(own);
    else if (text != NULL)
        JS_FreeCString(ctx, text);
}

/* The host's break in the script running (lilyjs_ask_turn): it enters no script in it. */
static void give_turn(lilyjs *js)
{
    static const char op[] = "held.turn";
    JSValue result = js->result;
    int realm = js->calling_realm, kind = js->calling_kind;
    if (!js->host)
        return;
    js->result = JS_UNDEFINED;
    js->calling_realm = 0;
    js->calling_kind = js->main_kind;
    js->in_host++;
    js->host(user_of(js), js, op, sizeof op - 1, "", 0);
    js->in_host--;
    JS_FreeValue(js->ctx, js->result);
    js->result = result;
    js->calling_realm = realm;
    js->calling_kind = kind;
}

#if defined(_MSC_VER)
#  define LILYJS_THREAD __declspec(thread)
#else
#  define LILYJS_THREAD _Thread_local
#endif
/* The clock of the scripts' deadlines: this thread's time on a processor, which stands still while a script waits for the user
   (dom/mod.rs, scripts_now). */
extern uint64_t lfdom_scripts_ms(void);

static uint64_t scripts_ms(void) { return lfdom_scripts_ms(); }

static int interrupt_handler(JSContext *ctx, void *opaque)
{
    lilyjs *js = (lilyjs *)opaque;
    (void)ctx;
    if (js->stop_requested) {
        js->interrupted = 1;
        return 1;
    }
    if (js->deadline != 0 && scripts_ms() > js->deadline) {
        js->interrupted = 1;
        return 1;
    }
    if (js->turn_requested) {
        js->turn_requested = 0;
        give_turn(js);
    }
    return 0;
}

/* The native operations' view of the budget (dom/ffi.rs): the milliseconds left, 0 for none. */
extern void lfdom_set_native_budget(uint64_t ms);

/* The deadline the native operations see on this thread: the innermost world's being run (no later than those around
   it), 0 for none. */
static LILYJS_THREAD uint64_t native_deadline;

static void tell_native_deadline(uint64_t deadline)
{
    uint64_t now = scripts_ms();
    native_deadline = deadline;
    lfdom_set_native_budget(deadline == 0 ? 0 : deadline > now ? deadline - now : 1);
}

/* Entering from the host: the stack's top here, and the budget from now (the outermost entry only). */
static void enter(lilyjs *js)
{
    if (js->depth++ == 0) {
        JS_UpdateStackTop(js->rt);
        /* What the host asked (QuickJS's own for 0), but no more than the thread has left less what the host keeps
           (HOST_RESERVE): QuickJS counts from here, so with the host's 1 MiB on a thread of 1 MiB a script recursing
           without end overflowed the thread and ended the host, where it should have been a RangeError (audit of
           2026-11-25, N4). */
        size_t left = stack_left(), limit = js->stack_size ? js->stack_size : DEFAULT_STACK;
        if (left > 0) {
            size_t reserve = left / 2 < HOST_RESERVE ? left / 2 : HOST_RESERVE;
            if (left - reserve < limit)
                limit = left - reserve;
        }
        JS_SetMaxStackSize(js->rt, limit);
        js->interrupted = 0;
        js->deadline = js->budget ? scripts_ms() + js->budget : 0;
        /* No later than the deadline of a world entered around this one on this thread (a host call of its script
           entered this one): the innermost world's budget replaced the outer one's, an outer world of 3 s waited 60 s
           for an inner one, and without an inner budget its query went to its end (the audit's counter-check of
           2026-11-26, a weak point). */
        if (native_deadline != 0 && (js->deadline == 0 || native_deadline < js->deadline))
            js->deadline = native_deadline;
        js->outer_native_deadline = native_deadline;
        tell_native_deadline(js->deadline);
    }
}

static void leave(lilyjs *js)
{
    if (--js->depth == 0) {
        js->deadline = 0;
        tell_native_deadline(js->outer_native_deadline);
    }
}

/* The pending exception as text: its message and, for an Error, its stack. */
static void take_exception(lilyjs *js)
{
    JSContext *ctx = here(js);
    JSValue exception = JS_GetException(ctx);
    size_t message_length = 0, stack_length = 0;
    const char *message = JS_ToCStringLen(ctx, &message_length, exception);
    const char *stack = NULL;
    if (JS_IsError(exception)) {
        JSValue value = JS_GetPropertyStr(ctx, exception, "stack");
        if (!JS_IsUndefined(value) && !JS_IsNull(value))
            stack = JS_ToCStringLen(ctx, &stack_length, value);
        JS_FreeValue(ctx, value);
    }
    if (message == NULL) {
        /* Converting it threw again (or ran out of memory). */
        JS_FreeValue(ctx, JS_GetException(ctx));
        message = NULL;
    }
    size_t total = (message ? message_length : 0) + (stack ? 1 + stack_length : 0);
    char *text = (char *)malloc(total + 1);
    if (text != NULL) {
        size_t at = 0;
        if (message) {
            memcpy(text, message, message_length);
            at = message_length;
        }
        if (stack) {
            text[at++] = '\n';
            memcpy(text + at, stack, stack_length);
            at += stack_length;
        }
        text[at] = 0;
        free(js->error);
        js->error = text;
        js->error_length = lilyjs_utf8_in_place(text, at);
    }
    if (message)
        JS_FreeCString(ctx, message);
    if (stack)
        JS_FreeCString(ctx, stack);
    JS_FreeValue(ctx, exception);
}

/* A value as the call's text (empty for undefined); frees it. */
static int take_value(lilyjs *js, JSValue value)
{
    if (JS_IsException(value)) {
        take_exception(js);
        return js->interrupted ? LILYJS_INTERRUPTED : LILYJS_EXCEPTION;
    }
    if (JS_IsUndefined(value)) {
        set_buffer(&js->text, &js->text_length, "", 0);
    } else {
        size_t length = 0;
        const char *text = JS_ToCStringLen(here(js), &length, value);
        if (text == NULL) {
            JS_FreeValue(here(js), value);
            take_exception(js);
            return LILYJS_EXCEPTION;
        }
        set_buffer(&js->text, &js->text_length, text, length);
        JS_FreeCString(here(js), text);
        js->text_length = lilyjs_utf8_in_place(js->text, js->text_length);
    }
    JS_FreeValue(here(js), value);
    return LILYJS_OK;
}

static JSValue host_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    (void)this_val;
    if (argc < 1)
        return JS_ThrowTypeError(ctx, "__lily_host(op, arg): no operation");
    size_t op_length = 0, arg_length = 0;
    char *op_own = NULL, *arg_own = NULL;
    const char *op = lilyjs_to_utf8(ctx, &op_length, argv[0], &op_own);
    if (op == NULL)
        return JS_EXCEPTION;
    const char *arg = NULL;
    if (argc > 1 && !JS_IsUndefined(argv[1]) && !JS_IsNull(argv[1])) {
        arg = lilyjs_to_utf8(ctx, &arg_length, argv[1], &arg_own);
        if (arg == NULL) {
            lilyjs_free_utf8(ctx, op, op_own);
            return JS_EXCEPTION;
        }
    }
    /* __lily_host(op, head, bytes): a typed array's bytes after the text, as they are, never made text (a canvas's
       pixels: 09-host.js's 'canvas.rgba'). v8world.rs's host_call, the same: anything else there is let be. */
    char *joined = NULL;
    size_t joined_length = 0;
    if (argc > 2 && JS_IsObject(argv[2])) {
        size_t offset = 0, length = 0, element = 0, size = 0;
        JSValue buffer = JS_GetTypedArrayBuffer(ctx, argv[2], &offset, &length, &element);
        const uint8_t *data = NULL;
        if (!JS_IsException(buffer)) {
            data = JS_GetArrayBuffer(ctx, &size, buffer);
            JS_FreeValue(ctx, buffer);
        }
        if (data == NULL || offset > size || length > size - offset) {
            JS_FreeValue(ctx, JS_GetException(ctx));
        } else if (length > 0) {
            joined = (char *)malloc(arg_length + length);
            if (joined == NULL) {
                lilyjs_free_utf8(ctx, op, op_own);
                if (arg)
                    lilyjs_free_utf8(ctx, arg, arg_own);
                return JS_ThrowOutOfMemory(ctx);
            }
            if (arg_length > 0)
                memcpy(joined, arg, arg_length);
            memcpy(joined + arg_length, data + offset, length);
            joined_length = arg_length + length;
        }
    }
    JSValue saved = js->result;
    js->result = JS_UNDEFINED;
    /* Which realm asks (lilyjs_calling_realm): the bridge refuses a worker's or an iframe's realm what the host granted
       the page only. Known by the context the call comes from, not by anything the script says. */
    int saved_realm = js->calling_realm, saved_kind = js->calling_kind, realm_id;
    struct lilyjs_realm *realm = realm_of(js, ctx, &realm_id);
    js->calling_realm = realm_id;
    js->calling_kind = realm ? realm->kind : js->main_kind;
    int saved_page = js->page;
    js->page = realm ? realm->page : 0;
    js->in_host++;
    int status = joined ? js->host(user_of(js), js, op, op_length, joined, joined_length)
                        : js->host(user_of(js), js, op, op_length, arg ? arg : "", arg_length);
    js->in_host--;
    js->page = saved_page;
    js->calling_realm = saved_realm;
    js->calling_kind = saved_kind;
    JSValue result = js->result;
    js->result = saved;
    free(joined);
    lilyjs_free_utf8(ctx, op, op_own);
    if (arg)
        lilyjs_free_utf8(ctx, arg, arg_own);
    if (status != 0) {
        JSValue error = JS_NewError(ctx);
        if (JS_IsString(result))
            JS_SetPropertyStr(ctx, error, "message", result);
        else {
            JS_FreeValue(ctx, result);
            JS_SetPropertyStr(ctx, error, "message", JS_NewString(ctx, "the host refused the operation"));
        }
        return JS_Throw(ctx, error);
    }
    return result;
}

/* __lily_bytes(s): an ArrayBuffer of a binary string's characters (one character per byte, as the bridge's own
   operations carry bytes); a character above 255 is a TypeError. __lily_binary(buffer or view): the binary string of its
   bytes. Native, as a loop over each byte in script costs QuickJS some 200 ns a byte (a 10 MB body: 2 s). */
static JSValue bytes_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    size_t length = 0;
    const char *s = JS_ToCStringLen(ctx, &length, argc > 0 ? argv[0] : JS_UNDEFINED);
    if (s == NULL)
        return JS_EXCEPTION;
    uint8_t *out = (uint8_t *)malloc(length + 1);
    if (out == NULL) {
        JS_FreeCString(ctx, s);
        return JS_ThrowOutOfMemory(ctx);
    }
    size_t n = 0;
    int bad = 0;
    for (size_t i = 0; i < length;) {
        unsigned char c = (unsigned char)s[i];
        if (c < 0x80) {
            out[n++] = c;
            i++;
        } else if ((c & 0xFE) == 0xC2 && i + 1 < length && ((unsigned char)s[i + 1] & 0xC0) == 0x80) {
            /* U+0080 to U+00FF: C2 or C3 and one continuation byte */
            out[n++] = (uint8_t)(((c & 0x1F) << 6) | ((unsigned char)s[i + 1] & 0x3F));
            i += 2;
        } else {
            bad = 1;
            break;
        }
    }
    JS_FreeCString(ctx, s);
    if (bad) {
        free(out);
        return JS_ThrowTypeError(ctx, "__lily_bytes: not a binary string (a character above 255)");
    }
    JSValue buffer = JS_NewArrayBufferCopy(ctx, out, n);
    free(out);
    return buffer;
}

/* (A typed array: the DOM wraps an ArrayBuffer in a Uint8Array first.) */
static JSValue binary_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    JSValueConst value = argc > 0 ? argv[0] : JS_UNDEFINED;
    size_t offset = 0, length = 0, element = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, value, &offset, &length, &element);
    if (JS_IsException(buffer))
        return JS_EXCEPTION;
    const uint8_t *data = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (length == 0)
        return JS_NewStringLen(ctx, "", 0);
    if (data == NULL || offset > size || length > size - offset)
        return JS_ThrowTypeError(ctx, "__lily_binary: a detached or short buffer");
    char *out = (char *)malloc(length * 2 + 1);
    if (out == NULL)
        return JS_ThrowOutOfMemory(ctx);
    size_t n = 0;
    for (size_t i = 0; i < length; i++) {
        uint8_t c = data[offset + i];
        if (c < 0x80) {
            out[n++] = (char)c;
        } else {
            out[n++] = (char)(0xC0 | (c >> 6));
            out[n++] = (char)(0x80 | (c & 0x3F));
        }
    }
    JSValue text = JS_NewStringLen(ctx, out, n);
    free(out);
    return text;
}

static JSValue base64_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    static const char B64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    (void)this_val;
    JSValueConst value = argc > 0 ? argv[0] : JS_UNDEFINED;
    size_t offset = 0, length = 0, element = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, value, &offset, &length, &element);
    if (JS_IsException(buffer))
        return JS_EXCEPTION;
    const uint8_t *data = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (length == 0)
        return JS_NewStringLen(ctx, "", 0);
    if (data == NULL || offset > size || length > size - offset)
        return JS_ThrowTypeError(ctx, "__lily_base64: a detached or short buffer");
    size_t out_len = ((length + 2) / 3) * 4;
    char *out = (char *)malloc(out_len + 1);
    if (out == NULL)
        return JS_ThrowOutOfMemory(ctx);
    const uint8_t *src = data + offset;
    size_t main_len = length - (length % 3);
    size_t o = 0;
    for (size_t i = 0; i < main_len; i += 3) {
        uint32_t v = ((uint32_t)src[i] << 16) | ((uint32_t)src[i + 1] << 8) | (uint32_t)src[i + 2];
        out[o++] = B64[(v >> 18) & 63];
        out[o++] = B64[(v >> 12) & 63];
        out[o++] = B64[(v >> 6) & 63];
        out[o++] = B64[v & 63];
    }
    if (main_len < length) {
        uint32_t a = src[main_len];
        uint32_t b = main_len + 1 < length ? src[main_len + 1] : 0;
        uint32_t v = (a << 16) | (b << 8);
        out[o++] = B64[(v >> 18) & 63];
        out[o++] = B64[(v >> 12) & 63];
        out[o++] = main_len + 1 < length ? B64[(v >> 6) & 63] : '=';
        out[o++] = '=';
    }
    JSValue text = JS_NewStringLen(ctx, out, o);
    free(out);
    return text;
}

static JSValue global_function(JSContext *ctx, const char *name);

/* __lily_microtasks(): a microtask checkpoint from script (the DOM's event loop runs one after each task). Runs the
   pending jobs; undefined once none is left, { error } when one of the calling realm's threw (the caller reports it
   and calls again), true when another realm's threw (the caller calls again).
   The engine keeps one queue of jobs for all the realms of the runtime, and a checkpoint runs them all: an exception is
   the realm's whose job threw it, reported to that realm's own error event (its __lily_report_exception entry, which
   every realm's DOM registers), never handed to the realm that ran the checkpoint (an object of the page given to a
   worker's error event gave the worker the page's global and its powers: the C2-ter audit's "Non vérifié",
   2026-11-25). A realm with no such entry has nothing to report it to: the exception is dropped, and nothing of it
   reaches the caller. */
static JSValue microtasks_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    for (;;) {
        JSContext *job_ctx;
        int ran = JS_ExecutePendingJob(JS_GetRuntime(ctx), &job_ctx);
        if (ran == 0)
            return JS_UNDEFINED;
        if (ran < 0) {
            JSValue exception = JS_GetException(job_ctx);
            if (job_ctx != ctx) {
                JSValue report = global_function(job_ctx, "__lily_report_exception");
                if (!JS_IsUndefined(report)) {
                    JSValue r = JS_Call(job_ctx, report, JS_UNDEFINED, 1, (JSValueConst *)&exception);
                    if (JS_IsException(r))
                        JS_FreeValue(job_ctx, JS_GetException(job_ctx));
                    JS_FreeValue(job_ctx, r);
                    JS_FreeValue(job_ctx, report);
                }
                JS_FreeValue(job_ctx, exception);
                /* Back to the caller's loop, which bounds the reports a checkpoint makes. */
                return JS_TRUE;
            }
            JSValue result = JS_NewObject(ctx);
            JS_SetPropertyStr(ctx, result, "error", exception);
            return result;
        }
    }
}

/*
 * ES modules: the DOM resolves a specifier (its import map, URLs) with the global __lily_resolve(specifier, base) and
 * gives a module's source with __lily_module_source(url); a world without them resolves relative paths itself and asks
 * the host for "module.load". A module whose source the host gave the bytecode of runs from it.
 */
/* Not in quickjs.h, exported by the amalgam: a module's name. */
JSAtom JS_GetModuleName(JSContext *ctx, JSModuleDef *m);
#ifdef LILYJS_BELLARD
#define JS_EVAL_FLAG_LILY_UNRESOLVED 0 /* (Bellard's loads a module's imports as it compiles it.) */
#endif

/* A host entry of the realm (`__lily_resolve`...): from what its DOM registered (__lily_entries), else (a world
   without the DOM) from its global object. */
static JSValue global_function(JSContext *ctx, const char *name)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    struct lilyjs_realm *r = realm_of(js, ctx, NULL);
    JSValue entries = r ? r->entries : js->entries;
    JSValue f;
    if (!JS_IsUndefined(entries) && strncmp(name, "__lily_", 7) == 0) {
        f = JS_GetPropertyStr(ctx, entries, name);
    } else {
        JSValue global = JS_GetGlobalObject(ctx);
        f = JS_GetPropertyStr(ctx, global, name);
        JS_FreeValue(ctx, global);
    }
    if (!JS_IsFunction(ctx, f)) {
        JS_FreeValue(ctx, f);
        return JS_UNDEFINED;
    }
    return f;
}

/* The engine's word of a promise rejected with no handler, or handled after that: told to the DOM of the promise's own
   realm (its __lily_rejection entry, 05-events.js), which makes the page's unhandledrejection and rejectionhandled. */
static void rejection_tracker(JSContext *ctx, JSValueConst promise, JSValueConst reason,
#ifdef LILYJS_BELLARD
                              JS_BOOL
#else
                              bool
#endif
                              handled, void *opaque)
{
    (void)opaque;
    JSValue tell = global_function(ctx, "__lily_rejection");
    if (JS_IsUndefined(tell))
        return;
    JSValueConst given[3] = { promise, reason, handled ? JS_TRUE : JS_FALSE };
    JSValue r = JS_Call(ctx, tell, JS_UNDEFINED, 3, given);
    if (JS_IsException(r))
        JS_FreeValue(ctx, JS_GetException(ctx));
    JS_FreeValue(ctx, r);
    JS_FreeValue(ctx, tell);
}

static char *module_normalize(JSContext *ctx, const char *base, const char *name, void *opaque)
{
    lilyjs *js = (lilyjs *)opaque;
    /* Compiling: the specifier as written (placeholders stand in for the modules; the page resolves them later). */
    if (js->compiling)
        return js_strdup(ctx, name);
    JSValue resolve = global_function(ctx, "__lily_resolve");
    if (!JS_IsUndefined(resolve)) {
        JSValue args[2] = { JS_NewString(ctx, name), JS_NewString(ctx, base ? base : "") };
        JSValue r = JS_Call(ctx, resolve, JS_UNDEFINED, 2, args);
        JS_FreeValue(ctx, args[0]);
        JS_FreeValue(ctx, args[1]);
        JS_FreeValue(ctx, resolve);
        if (JS_IsException(r))
            return NULL;
        const char *s = JS_ToCString(ctx, r);
        JS_FreeValue(ctx, r);
        if (s == NULL)
            return NULL;
        char *out = js_strdup(ctx, s);
        JS_FreeCString(ctx, s);
        return out;
    }
    /* No DOM: a path relative to the base's folder, anything else as it is. */
    if (name[0] != '.' || base == NULL)
        return js_strdup(ctx, name);
    const char *slash = strrchr(base, '/');
    size_t dir = slash ? (size_t)(slash - base) : 0;
    size_t n = strlen(name);
    char *out = js_malloc(ctx, dir + n + 2);
    if (out == NULL)
        return NULL;
    memcpy(out, base, dir);
    size_t at = dir;
    const char *p = name;
    for (;;) {
        if (p[0] == '.' && p[1] == '/')
            p += 2;
        else if (p[0] == '.' && p[1] == '.' && p[2] == '/') {
            while (at > 0 && out[at - 1] != '/')
                at--;
            if (at > 0)
                at--;
            p += 3;
        } else
            break;
    }
    if (at > 0)
        out[at++] = '/';
    strcpy(out + at, p);
    return out;
}

static int placeholder_init(JSContext *ctx, JSModuleDef *m)
{
    (void)ctx;
    (void)m;
    return 0;
}

static JSModuleDef *module_loader(JSContext *ctx, const char *name, void *opaque)
{
    lilyjs *js = (lilyjs *)opaque;
    /* QuickJS resolves a module's imports as it creates it, compiling only included: an empty module stands in (the
       bytecode keeps the specifiers, not the modules). */
    if (js->compiling)
        return JS_NewCModule(ctx, name, placeholder_init);
    JSValue source;
    JSValue give = global_function(ctx, "__lily_module_source");
    if (!JS_IsUndefined(give)) {
        JSValue arg = JS_NewString(ctx, name);
        source = JS_Call(ctx, give, JS_UNDEFINED, 1, &arg);
        JS_FreeValue(ctx, arg);
        JS_FreeValue(ctx, give);
        if (JS_IsException(source))
            return NULL;
    } else {
        JSValue saved = js->result;
        js->result = JS_UNDEFINED;
        /* The name as UTF-8 for the host (a specifier's lone surrogate as U+FFFD). */
        size_t name_length = strlen(name);
        char *clean = NULL;
        if (holds_surrogate(name, name_length)) {
            if ((clean = (char *)malloc(name_length + 1)) == NULL) {
                js->result = saved;
                JS_ThrowOutOfMemory(ctx);
                return NULL;
            }
            memcpy(clean, name, name_length + 1);
            name_length = lilyjs_utf8_in_place(clean, name_length);
        }
        js->in_host++;
        struct lilyjs_realm *asks = realm_of(js, ctx, NULL);
        int saved_page = js->page;
        js->page = asks ? asks->page : 0;
        int status = js->host(user_of(js), js, "module.load", 11, clean ? clean : name, name_length);
        js->page = saved_page;
        js->in_host--;
        free(clean);
        source = status == 0 ? js->result : JS_UNDEFINED;
        if (status != 0)
            JS_FreeValue(ctx, js->result);
        js->result = saved;
    }
    if (!JS_IsString(source)) {
        JS_FreeValue(ctx, source);
        JS_ThrowReferenceError(ctx, "could not load the module '%s'", name);
        return NULL;
    }
    size_t length = 0;
    const char *code = JS_ToCStringLen(ctx, &length, source);
    JS_FreeValue(ctx, source);
    if (code == NULL)
        return NULL;
    JSValue module = JS_UNDEFINED;
    const struct bytecode *b = find_bytecode(js, code, length, 1);
    char cache_path[1024];
    int cache = 0;
    struct bytecode from_file = {0, 0, NULL, NULL, 0};
    if (b == NULL && !bytecode_marker(code, length)) {
        from_file.block = from_cache(code, length, 1, name, &cache, cache_path, sizeof cache_path, &from_file.payload,
                                     &from_file.length, &from_file.flags);
        if (from_file.block != NULL)
            b = &from_file;
    }
    if (b != NULL) {
        /* A module is known by its name (QuickJS's cache): the build names a site's module by its path in the site
           (/lib/x.js), a desktop host loads it under its file's path (/C:/site/lib/x.js). The source is the same (its
           hash found the bytecode), so the module takes the name it is loaded under: imports inside it resolve from
           there, as from its source. */
#ifdef LILYJS_BELLARD
        /* (Bellard's reader keeps the name it was compiled with.) */
        module = JS_ReadObject(ctx, b->payload, b->length, JS_READ_OBJ_BYTECODE);
#else
        JSAtom atom = JS_NewAtom(ctx, name);
        payload_block *kept = b->block;
        kept->refs++;
        module = JS_ReadObjectLazy(ctx, b->payload, b->length, JS_READ_OBJ_BYTECODE, atom, payload_release, kept);
        JS_FreeAtom(ctx, atom);
#endif
        /* (The caller's count of a cache file's block: its functions still to read keep their own.) */
        if (from_file.block != NULL)
            payload_release(from_file.block);
        if (!JS_IsException(module)) {
            js->bytecode_hits++;
        } else {
            JS_FreeValue(ctx, JS_GetException(ctx));
            module = JS_UNDEFINED;
            /* (A cache file whose bytecode does not read: written again from the source.) */
            if (cache == 1) {
                lilyjs_cache_forget(cache_path);
                cache = 2;
            }
        }
    }
    if (JS_IsUndefined(module)) {
        if (bytecode_marker(code, length)) {
            module = JS_ThrowReferenceError(ctx, "the bytecode of the module '%s' was not given", name);
        } else {
            /* (What it imports is loaded by who asked for it, after all of its own imports.) */
            module = JS_Eval(ctx, code, length, name, JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY | JS_EVAL_FLAG_LILY_UNRESOLVED);
            if (cache == 2 && !JS_IsException(module))
                to_cache(ctx, code, length, module, 1, cache_path);
        }
    }
    JS_FreeCString(ctx, code);
    if (JS_IsException(module))
        return NULL;
    JSModuleDef *m = (JSModuleDef *)JS_VALUE_GET_PTR(module);
    JS_FreeValue(ctx, module);
    set_import_meta(ctx, m, name);
    return m;
}

#ifndef LILYJS_BELLARD
/* A module's imports, given to the DOM's __lily_module_ahead (its specifiers and its name) as soon as it is compiled, as
   V8's loader does (v8world.rs, ask_ahead): a page from the web asks its host for all of them at once, before each is
   loaded, one at a time. Before, each was fetched when it was reached: 15 modules four deep, each 400 ms after its
   request, came in 4.4 s. Nothing it throws is kept. */
static void module_compiled(JSContext *ctx, JSModuleDef *m, void *opaque)
{
    lilyjs *js = (lilyjs *)opaque;
    if (js->compiling)
        return;
    JSValue specifiers = JS_GetModuleRequests(ctx, m);
    if (JS_IsUndefined(specifiers))
        return;
    JSValue ahead = JS_IsException(specifiers) ? JS_UNDEFINED : global_function(ctx, "__lily_module_ahead");
    if (!JS_IsUndefined(ahead)) {
        JSAtom name = JS_GetModuleName(ctx, m);
        JSValue args[2] = { specifiers, JS_AtomToString(ctx, name) };
        JS_FreeAtom(ctx, name);
        JSValue r = JS_Call(ctx, ahead, JS_UNDEFINED, 2, args);
        JS_FreeValue(ctx, r);
        JS_FreeValue(ctx, args[1]);
        JS_FreeValue(ctx, ahead);
    }
    JS_FreeValue(ctx, specifiers);
    if (JS_HasException(ctx))
        JS_FreeValue(ctx, JS_GetException(ctx));
}

/* import()'s module, loaded, linked and run in the task the hook below queued (data: the token, the base, the specifier,
   the attributes); the promise settled from there (JS_FinishDynamicImport, a job). */
static JSValue import_task(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv, int magic,
                           JSValueConst *data)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    (void)magic;
    const char *base = JS_ToCString(ctx, data[1]);
    const char *specifier = base ? JS_ToCString(ctx, data[2]) : NULL;
    JSValue promise = specifier ? JS_LoadModule(ctx, base, specifier, data[3]) : JS_EXCEPTION;
    JSValue exception = JS_IsException(promise) ? JS_GetException(ctx) : JS_UNDEFINED;
    JS_FinishDynamicImport(ctx, JS_DupValue(ctx, data[0]), promise, exception);
    if (specifier)
        JS_FreeCString(ctx, specifier);
    if (base)
        JS_FreeCString(ctx, base);
    return JS_UNDEFINED;
}

/* import(specifier) (quickjs-ng's hook, called from the job import() queued): the module asked of the host ahead
   (`__lily_module_ahead`: no round trip later), then loaded, linked and run in a later task of the realm
   (`__lily_later`), as a browser's fetch ends in one, never in the job: dreamnetwork.cloud's planet.js put its canvas in
   the page before Next.js hydrated it, then React's client render took it away (v8world.rs's dynamic_import does the
   same). A world without `__lily_later` (no DOM): at once, as QuickJS does by itself. A specifier that does not resolve
   rejects the promise from the task (JS_LoadModule). (Bellard's QuickJS has no such hook: its import() runs in the job.) */
static void dynamic_import(JSContext *ctx, const char *basename, const char *filename, JSValue token,
                           JSValueConst attributes, void *opaque)
{
    (void)opaque;
    JSValue later = global_function(ctx, "__lily_later");
    JSValue data[4] = { token, JS_NewString(ctx, basename ? basename : ""), JS_NewString(ctx, filename),
                        JS_DupValue(ctx, attributes) };
    int queued = 0;
    if (!JS_IsUndefined(later) && !JS_IsException(data[1]) && !JS_IsException(data[2])) {
        JSValue ahead = global_function(ctx, "__lily_module_ahead");
        if (!JS_IsUndefined(ahead)) {
            JSValue list = JS_NewArray(ctx);
            if (!JS_IsException(list) && JS_SetPropertyUint32(ctx, list, 0, JS_DupValue(ctx, data[2])) == 0) {
                JSValueConst given[2] = { list, data[1] };
                JSValue r = JS_Call(ctx, ahead, JS_UNDEFINED, 2, given);
                if (JS_IsException(r))
                    JS_FreeValue(ctx, JS_GetException(ctx));
                JS_FreeValue(ctx, r);
            }
            JS_FreeValue(ctx, list);
            JS_FreeValue(ctx, ahead);
        }
        JSValue task = JS_NewCFunctionData(ctx, import_task, 0, 0, 4, (JSValueConst *)data);
        if (!JS_IsException(task)) {
            JSValue r = JS_Call(ctx, later, JS_UNDEFINED, 1, (JSValueConst *)&task);
            queued = !JS_IsException(r);
            if (!queued)
                JS_FreeValue(ctx, JS_GetException(ctx));
            JS_FreeValue(ctx, r);
            JS_FreeValue(ctx, task);
        } else {
            JS_FreeValue(ctx, JS_GetException(ctx));
        }
    }
    JS_FreeValue(ctx, later);
    if (!queued) {
        JSValue promise = JS_LoadModule(ctx, basename ? basename : "", filename, attributes);
        JSValue exception = JS_IsException(promise) ? JS_GetException(ctx) : JS_UNDEFINED;
        JS_FinishDynamicImport(ctx, JS_DupValue(ctx, token), promise, exception);
    }
    for (int i = 0; i < 4; i++)
        JS_FreeValue(ctx, data[i]);
}
#endif

/* __lily_eval(code, filename, module): runs a page's script in the global scope (its top-level declarations shared
   with the other scripts, as in a browser); its exception propagates. */
static JSValue eval_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    if (argc < 1)
        return JS_ThrowTypeError(ctx, "__lily_eval(code, filename, module): no code");
    size_t length = 0;
    const char *code = JS_ToCStringLen(ctx, &length, argv[0]);
    if (code == NULL)
        return JS_EXCEPTION;
    const char *name = argc > 1 ? JS_ToCString(ctx, argv[1]) : NULL;
    int module = argc > 2 && JS_ToBool(ctx, argv[2]);
    JSValue value = evaluate_in((lilyjs *)JS_GetContextOpaque(ctx), ctx, code, length, name, module);
    JS_FreeCString(ctx, code);
    if (name)
        JS_FreeCString(ctx, name);
    return value;
}

static void install_globals(lilyjs *js, JSContext *ctx, int kind);

/*
 * __lily_entries(entries): the host's entry points of the realm whose DOM calls it (`__lily_load`, `__lily_pump`...), an
 * object of functions, kept natively the first time (later calls change nothing). lilyjs_call calls them from here,
 * never from the global object: a page's script can neither call them (the DOM deletes this function and defines no
 * global of theirs) nor put its own in their place.
 */
static JSValue entries_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    struct lilyjs_realm *r = realm_of(js, ctx, NULL);
    JSValue *slot = r ? &r->entries : &js->entries;
    if (argc > 0 && JS_IsObject(argv[0]) && JS_IsUndefined(*slot))
        *slot = JS_DupValue(ctx, argv[0]);
    return JS_UNDEFINED;
}

/* A new realm of the world's runtime, of `kind`, made by a script of `by` (its slot kept, its globals installed): NULL when
   out of memory. */
static struct lilyjs_realm *add_realm(lilyjs *js, int kind, JSContext *by)
{
    struct lilyjs_realm *maker = realm_of(js, by, NULL);
    int page = maker ? maker->page : 0;
    uint32_t root = maker ? maker->root : 0;
    if (js->realm_count == js->realm_capacity) {
        size_t capacity = js->realm_capacity ? js->realm_capacity * 2 : 4;
        struct lilyjs_realm *realms = (struct lilyjs_realm *)realloc(js->realms, capacity * sizeof *realms);
        if (realms == NULL)
            return NULL;
        js->realms = realms;
        js->realm_capacity = capacity;
    }
    JSContext *ctx = JS_NewContext(js->rt);
    if (ctx == NULL)
        return NULL;
    struct lilyjs_realm *r = &js->realms[js->realm_count++];
    r->ctx = ctx;
    r->kind = kind;
    r->dom = NULL;
    r->entries = JS_UNDEFINED;
    r->released = 0;
    r->page = page;
    r->root = root;
    r->user = NULL;
    JS_SetContextOpaque(ctx, js);
#ifndef LILYJS_BELLARD
    JS_AddIntrinsicDOMException(ctx);
#endif
    install_globals(js, ctx, kind);
    return r;
}

/*
 * __lily_new_realm(document, parent, shared, secure): an iframe's window. A new context of the world's runtime (its own
 * globals and intrinsics; objects pass between them), with the same native DOM, running the DOM's bytecode with document
 * as its main document, parent as its window's parent, `shared` the DOM's state of the world (given here, never through
 * a global a page could read) and `secure` its secure context as the parent decided it. [its global object, its host
 * entries] is returned.
 */
static JSValue make_realm(JSContext *ctx, int argc, JSValueConst *argv, int shown, void *user, int *id);

static JSValue new_realm_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    return make_realm(ctx, argc, argv, 0, NULL, NULL);
}

extern void lfdom_page(void *w, uint32_t doc, uint32_t on);

/* Realm `id` is an iframe's page the host shows from now on, of document `root`, its host's callback given `user`. */
static void page_shown(lilyjs *js, int id, uint32_t root, void *user)
{
    struct lilyjs_realm *r = &js->realms[id - 1];
    r->kind = LILYJS_REALM_MAIN;
    r->page = id;
    r->root = root;
    r->user = user;
    lfdom_page(js->dom, root, 1);
}

/* new_realm_call's realm (`shown` 0), or that of an iframe's page of the same origin, which the host shows (`user` its
   callback's); `id`, when asked, is given its number. */
static JSValue make_realm(JSContext *ctx, int argc, JSValueConst *argv, int shown, void *user, int *id)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    const uint8_t *payload;
    size_t payload_length;
    uint32_t flags;
    uint64_t hash;
    if (js->dom == NULL || js->dom_bytecode == NULL
        || !open_envelope(js->dom_bytecode, js->dom_bytecode_length, &payload, &payload_length, &flags, &hash))
        return JS_ThrowTypeError(ctx, "this world has no DOM for a realm");
    struct lilyjs_realm *r = add_realm(js, LILYJS_REALM_FRAME, ctx);
    if (r == NULL)
        return JS_ThrowOutOfMemory(ctx);
    int number = (int)js->realm_count;
    if (id)
        *id = number;
    JSContext *realm = r->ctx;
    JSValue global = JS_GetGlobalObject(realm);
    if (shown) {
        uint32_t root = 0;
        JS_ToUint32(ctx, &root, argv[0]);
        page_shown(js, number, root, user);
        JS_SetPropertyStr(realm, global, "__lily_realm_page", JS_NewInt32(realm, number));
    }
    JS_SetPropertyStr(realm, global, "__lily_realm_main", argc > 0 ? JS_DupValue(ctx, argv[0]) : JS_UNDEFINED);
    JS_SetPropertyStr(realm, global, "__lily_realm_parent", argc > 1 ? JS_DupValue(ctx, argv[1]) : JS_UNDEFINED);
    JS_SetPropertyStr(realm, global, "__lily_realm_shared", argc > 2 ? JS_DupValue(ctx, argv[2]) : JS_UNDEFINED);
    /* Its secure context as the parent decided it (Web Crypto reads it as it starts: 076-crypto.js). */
    JS_SetPropertyStr(realm, global, "__lily_realm_secure", JS_NewBool(realm, argc > 3 && JS_ToBool(ctx, argv[3]) > 0));
    dombind_install(realm);
    JSValue done = run_payload(realm, payload, payload_length, flags, NULL);
    if (JS_IsException(done)) {
        JS_FreeValue(realm, global);
        return JS_Throw(ctx, JS_GetException(realm));
    }
    JS_FreeValue(realm, done);
    /* Defined, not set: a setter a page put on Array.prototype is never handed the realm or its entries. */
    JSValue pair = JS_NewArray(ctx);
    JS_DefinePropertyValueUint32(ctx, pair, 0, global, JS_PROP_C_W_E);
    JS_DefinePropertyValueUint32(ctx, pair, 1, JS_DupValue(realm, js->realms[number - 1].entries), JS_PROP_C_W_E);
    JS_DefinePropertyValueUint32(ctx, pair, 2, JS_NewInt32(ctx, number), JS_PROP_C_W_E);
    return pair;
}

/* Realm `id` (not the main one) let go by the bridge: release_realm_call, lilyjs_free_page. */
static void release_realm(lilyjs *js, int id)
{
    JSValue entries = js->realms[id - 1].entries;
    JSContext *ctx = js->realms[id - 1].ctx;
    js->realms[id - 1].entries = JS_UNDEFINED;
    js->realms[id - 1].released = 1;
    JS_FreeValue(ctx, entries);
    JS_FreeContext(ctx);
}

/*
 * __lily_release_realm(entries): an iframe's realm let go once its page is gone (086-frames.js's retire), found by the
 * host entries its DOM registered: the bridge keeps neither its context nor its entries, so that it is freed once
 * nothing of the page holds it (the engine's collector frees a context with its last object). Its code that runs on is
 * still an iframe's realm's (realm_of). Nothing for the main realm or a worker's, nor for what is no realm's entries.
 */
static JSValue release_realm_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    if (argc < 1 || !JS_IsObject(argv[0]))
        return JS_UNDEFINED;
    for (size_t i = 0; i < js->realm_count; i++) {
        struct lilyjs_realm *r = &js->realms[i];
        if (r->released || r->kind != LILYJS_REALM_FRAME || !JS_IsObject(r->entries)
            || JS_VALUE_GET_PTR(r->entries) != JS_VALUE_GET_PTR(argv[0]))
            continue;
        release_realm(js, (int)i + 1);
        break;
    }
    return JS_UNDEFINED;
}

/* (A worker is a world of its own on a thread of its own, made by the bridge: workers.rs. No realm of this world is
   ever a worker's scope.) */

/* __lily_time_zone(): the system's time zone, its IANA name (the Intl of 015-intl.js names the zone and finds its rules
   by it; its offsets are the C library's local time, which Date already has): TZ's when it names one (":Europe/Brussels",
   or a path into a zoneinfo directory), else /etc/localtime's link into one (macOS, most Linux), else /etc/timezone's
   (Debian's). '' when none says it (Windows names its zones its own way): the Intl then names the offset. */
static size_t zone_from_path(const char *path, char *out, size_t size)
{
    const char *at = strstr(path, "zoneinfo/");
    if (at == NULL)
        return 0;
    at += strlen("zoneinfo/");
    if (strncmp(at, "posix/", 6) == 0 || strncmp(at, "right/", 6) == 0)
        at += 6;
    size_t n = strlen(at);
    if (n == 0 || n >= size)
        return 0;
    memcpy(out, at, n + 1);
    return n;
}

static JSValue time_zone_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    char name[256];
    size_t n = 0;
    const char *tz = getenv("TZ");
    if (tz != NULL && *tz != '\0') {
        if (*tz == ':')
            tz++;
        if (*tz == '/')
            n = zone_from_path(tz, name, sizeof name);
        else if (strlen(tz) < sizeof name)
            n = strlen(strcpy(name, tz));
        return JS_NewStringLen(ctx, name, n);
    }
#if !defined(_WIN32)
    char link[1024];
    ssize_t got = readlink("/etc/localtime", link, sizeof link - 1);
    if (got > 0) {
        link[got] = '\0';
        n = zone_from_path(link, name, sizeof name);
    }
    if (n == 0) {
        FILE *f = fopen("/etc/timezone", "r");
        if (f != NULL) {
            if (fgets(name, sizeof name, f) != NULL) {
                n = strcspn(name, " \t\r\n");
                name[n] = '\0';
            }
            fclose(f);
        }
    }
#endif
    return JS_NewStringLen(ctx, name, n);
}

/* The classes of value_kind_call, as made below: a Proxy, a RegExp, the five boxed primitives, the two kinds of
   arguments object (unmapped, mapped), a Date, a DOMException (ng's intrinsic; none under Bellard's QuickJS, whose
   DOM defines its own as an Error: class id 0, which names nothing). */
static const char *const KIND_NAMES[11] = { "proxy", "regexp", "number", "string", "boolean", "symbol", "bigint",
                                            "arguments", "arguments", "date", "domexception" };

/* Takes the class ids of value_kind_call's classes from values made in a realm no script has run in yet (so with the
   intrinsics as the engine made them), once a world. */
static void learn_kind_classes(lilyjs *js, JSContext *ctx)
{
    static const char source[] =
        "[new Proxy({}, {}), /a/, new Number(0), new String(''), new Boolean(false), Object(Symbol()), Object(0n),"
        " (function () { 'use strict'; return arguments; })(), (function (a) { return arguments; })(0), new Date(0),"
        " typeof DOMException === 'function' ? new DOMException('') : 0]";
    if (js->kind_classes)
        return;
    js->kind_classes = 1;
    JSValue list = JS_Eval(ctx, source, sizeof source - 1, "<lily-kinds>", JS_EVAL_TYPE_GLOBAL);
    if (JS_IsException(list)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return;
    }
    for (uint32_t i = 0; i < 11; i++) {
        JSValue v = JS_GetPropertyUint32(ctx, list, i);
        js->kind_class[i] = JS_IsObject(v) ? JS_GetClassID(v) : 0;
        JS_FreeValue(ctx, v);
    }
    JS_FreeValue(ctx, list);
}

/* __lily_value_kind(v): what a value is by its internal class, as the engine tells it (no getter, trap or toString of
   the page's runs), for the console's text and an exception's (01-core.js's textOf, as V8's V8ValueStringBuilder and
   Object::NoSideEffectsToString tell them apart; v8world.rs's value_kind_call, the same names). */
static JSValue value_kind_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    (void)this_val;
    JSValueConst v = argc > 0 ? argv[0] : JS_UNDEFINED;
    if (!JS_IsObject(v))
        return JS_NewString(ctx, "primitive");
    JSClassID id = JS_GetClassID(v);
    const char *kind = "object";
    if (id != 0 && id == js->kind_class[0])
        kind = "proxy";
    else if (id != 0 && id == js->kind_class[10])
        kind = "domexception";
    else if (JS_IsError(v))
        kind = "error";
#ifdef LILYJS_BELLARD
    else if (JS_IsArray(ctx, v) > 0)
#else
    else if (JS_IsArray(v))
#endif
        kind = "array";
    else if (JS_IsFunction(ctx, v))
        kind = "function";
    else {
        for (int i = 1; i < 10; i++) {
            if (id != 0 && id == js->kind_class[i]) {
                kind = KIND_NAMES[i];
                break;
            }
        }
    }
    return JS_NewString(ctx, kind);
}

/* The scripts of the bridge's own whose source the engine keeps (dombind.c's webglSetup and mediaSetup); the DOM's, by
   its name when it is compiled with its debug information (LFJS_DOM_DEBUG). */
static const char *const builtin_scripts[] = { "lily-dom.js", "lilyframe:media.js", "lilyframe:webgl.js" };
/* How the engine ends a function it has no source of (its built-ins, the DOM's stripped bytecode). */
static const char native_suffix[] = "() {\n    [native code]\n}";

/*
 * Function.prototype.toString: the engine's, with the bridge's own functions read as built-ins, in ECMAScript's
 * NativeFunction form and as Chromium's DOM reads: `function querySelector() { [native code] }`. The DOM's bytecode is
 * stripped of its source, and the engine already writes such a function (as its own built-ins) as native, on three
 * lines: put on one. WebGL's and the media elements' scripts keep their source: their functions are known by their
 * script's name. A page's function is unchanged; nothing is kept per function. data[0]: the engine's toString;
 * data[1]: its Function.prototype.fileName getter, as the realm started (undefined without one).
 */
/* Whether a string is short enough to be a function's native form (a name and some 30 characters). */
static int short_text(JSContext *ctx, JSValueConst text)
{
    JSValue length = JS_GetPropertyStr(ctx, text, "length");
    int64_t n = -1;
    if (!JS_IsNumber(length) || JS_ToInt64(ctx, &n, length) < 0)
        n = -1;
    JS_FreeValue(ctx, length);
    return n >= 0 && n < 1024;
}

static JSValue function_to_string(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv, int magic,
                                  JSValueConst *data)
{
    (void)argc;
    (void)argv;
    (void)magic;
    /* (Its TypeError, for a receiver that is no function, is the engine's.) */
    JSValue text = JS_Call(ctx, data[0], this_val, 0, NULL);
    if (JS_IsException(text) || !JS_IsString(text))
        return text;
    /* Its script's name first; then, for a short text only (a page's function's source is never copied here), the
       engine's native form. */
    int ours = 0;
    if (JS_IsFunction(ctx, data[1])) {
        JSValue file = JS_Call(ctx, data[1], this_val, 0, NULL);
        const char *f = JS_IsString(file) ? JS_ToCString(ctx, file) : NULL;
        if (f != NULL) {
            for (size_t i = 0; i < sizeof builtin_scripts / sizeof builtin_scripts[0]; i++)
                ours |= strcmp(f, builtin_scripts[i]) == 0;
            JS_FreeCString(ctx, f);
        }
        if (JS_IsException(file))
            JS_FreeValue(ctx, JS_GetException(ctx));
        JS_FreeValue(ctx, file);
    }
    JSValue result = JS_UNDEFINED;
    if (ours) {
        JSValue name = JS_GetPropertyStr(ctx, this_val, "name");
        const char *m = JS_IsString(name) ? JS_ToCString(ctx, name) : NULL;
        size_t length = m ? strlen(m) : 0;
        char *line = (char *)malloc(length + 32);
        if (line != NULL) {
            int w = snprintf(line, length + 32, "function %s() { [native code] }", m ? m : "");
            result = JS_NewStringLen(ctx, line, w > 0 ? (size_t)w : 0);
            free(line);
        }
        if (m != NULL)
            JS_FreeCString(ctx, m);
        if (JS_IsException(name))
            JS_FreeValue(ctx, JS_GetException(ctx));
        JS_FreeValue(ctx, name);
    } else if (short_text(ctx, text)) {
        size_t n = 0;
        const char *s = JS_ToCStringLen(ctx, &n, text);
        if (s == NULL) {
            JS_FreeValue(ctx, text);
            return JS_EXCEPTION;
        }
        const size_t k = sizeof native_suffix - 1;
        if (n >= k && memcmp(s + n - k, native_suffix, k) == 0) {
            /* (The engine's own beginning kept: `function name`, `async function name`...) */
            char *line = (char *)malloc(n - k + 22);
            if (line != NULL) {
                memcpy(line, s, n - k);
                memcpy(line + n - k, "() { [native code] }", 21);
                result = JS_NewStringLen(ctx, line, n - k + 20);
                free(line);
            }
        }
        JS_FreeCString(ctx, s);
    }
    if (JS_IsUndefined(result))
        return text;
    JS_FreeValue(ctx, text);
    return result;
}

/* The realm's Function.prototype.toString made function_to_string (before any script of its own). */
static void install_function_to_string(JSContext *ctx)
{
    /* (Function.prototype, as the realm started: Bellard's QuickJS has no JS_GetFunctionProto.) */
    JSValue global = JS_GetGlobalObject(ctx);
    JSValue function = JS_GetPropertyStr(ctx, global, "Function");
    JSValue proto = JS_GetPropertyStr(ctx, function, "prototype");
    JS_FreeValue(ctx, function);
    JS_FreeValue(ctx, global);
    JSValue data[2] = { JS_GetPropertyStr(ctx, proto, "toString"), JS_UNDEFINED };
    JSAtom file_name = JS_NewAtom(ctx, "fileName");
    JSPropertyDescriptor desc;
    if (file_name != JS_ATOM_NULL && JS_GetOwnProperty(ctx, &desc, proto, file_name) > 0) {
        data[1] = desc.getter;
        JS_FreeValue(ctx, desc.value);
        JS_FreeValue(ctx, desc.setter);
    }
    if (file_name != JS_ATOM_NULL)
        JS_FreeAtom(ctx, file_name);
    if (JS_IsFunction(ctx, data[0])) {
        JSValue ours = JS_NewCFunctionData(ctx, function_to_string, 0, 0, 2, data);
        if (!JS_IsException(ours)) {
            JS_DefinePropertyValueStr(ctx, ours, "name", JS_NewString(ctx, "toString"), JS_PROP_CONFIGURABLE);
            JS_DefinePropertyValueStr(ctx, proto, "toString", ours, JS_PROP_WRITABLE | JS_PROP_CONFIGURABLE);
        }
    }
    JS_FreeValue(ctx, data[0]);
    JS_FreeValue(ctx, data[1]);
    JS_FreeValue(ctx, proto);
}

/* The globals a realm's DOM takes (and deletes): the host, eval, the microtask checkpoint, its host entries, new realms
   (a worker's: nested workers only), bytes and base64, the time zone. */
static void install_globals(lilyjs *js, JSContext *ctx, int kind)
{
    JSValue global = JS_GetGlobalObject(ctx);
    JS_SetPropertyStr(ctx, global, "__lily_host", JS_NewCFunction(ctx, host_call, "__lily_host", 2));
    JS_SetPropertyStr(ctx, global, "__lily_eval", JS_NewCFunction(ctx, eval_call, "__lily_eval", 3));
    JS_SetPropertyStr(ctx, global, "__lily_microtasks", JS_NewCFunction(ctx, microtasks_call, "__lily_microtasks", 0));
    JS_SetPropertyStr(ctx, global, "__lily_entries", JS_NewCFunction(ctx, entries_call, "__lily_entries", 1));
    if (kind != LILYJS_REALM_WORKER) {
        JS_SetPropertyStr(ctx, global, "__lily_new_realm", JS_NewCFunction(ctx, new_realm_call, "__lily_new_realm", 3));
        JS_SetPropertyStr(ctx, global, "__lily_release_realm", JS_NewCFunction(ctx, release_realm_call, "__lily_release_realm", 1));
    }
    JS_SetPropertyStr(ctx, global, "__lily_bytes", JS_NewCFunction(ctx, bytes_call, "__lily_bytes", 1));
    JS_SetPropertyStr(ctx, global, "__lily_binary", JS_NewCFunction(ctx, binary_call, "__lily_binary", 1));
    JS_SetPropertyStr(ctx, global, "__lily_base64", JS_NewCFunction(ctx, base64_call, "__lily_base64", 1));
    JS_SetPropertyStr(ctx, global, "__lily_time_zone", JS_NewCFunction(ctx, time_zone_call, "__lily_time_zone", 0));
    learn_kind_classes(js, ctx);
    JS_SetPropertyStr(ctx, global, "__lily_value_kind", JS_NewCFunction(ctx, value_kind_call, "__lily_value_kind", 1));
    install_function_to_string(ctx);
    /* LFJS_CONSOLE_DETAIL (set, and not "0"): the console's detailed text, the developer's (07-window.js). */
    const char *detail = getenv("LFJS_CONSOLE_DETAIL");
    if (detail != NULL && detail[0] != '\0' && strcmp(detail, "0") != 0)
        JS_SetPropertyStr(ctx, global, "__lily_console_detail", JS_TRUE);
    JS_FreeValue(ctx, global);
}

LILYJS_API int lilyjs_abi_version(void) { return LILYJS_ABI_VERSION; }

LILYJS_API const char *lilyjs_engine_version(void) { return JS_GetVersion(); }

/* ---- The memory a world shares with its page's other worlds (src/memory.rs's Family: a page's world and its
   workers). Every allocation of the engine is counted there, as the system's allocator sized it, and refused when it
   would pass the family's limit: a page cannot multiply its memory by starting workers. ---- */

extern int lilyjs_family_take(const void *family, size_t n);
extern void lilyjs_family_add(const void *family, size_t n);
extern void lilyjs_family_give(const void *family, size_t n);

#if defined(_WIN32)
#  include <malloc.h>
#  define family_usable(p) _msize((void *)(p))
#elif defined(__APPLE__)
#  include <malloc/malloc.h>
#  define family_usable(p) large_counted(p)
#else
#  include <malloc.h>
#  define family_usable(p) malloc_usable_size((void *)(p))
#endif

#if defined(__APPLE__)
/* macOS keeps the large blocks it was given back, and gives one again for less: 48 MB for an array of 24, or 80 for 48, and malloc_size says what
   the block is. A page that had let a large array go was charged for it again with the next, smaller one, and refused what it had a right to. So a block
   of LARGE or more that is well past what was asked counts for what was asked, and its end goes back to the system meanwhile (MADV_FREE_REUSABLE: no
   longer in this process's memory, its address still the block's). Those blocks alone are listed here, few at any time; one that is made smaller where it
   is goes on counting for what it was, for its end is not known to be unused. */
#  define LARGE ((size_t)1 << 20)
#  define LARGE_PAGE ((size_t)1 << 14)
static struct {
    pthread_mutex_t lock;
    struct { const void *block; size_t counts; } *all;
    size_t length, room;
} large_blocks = { .lock = PTHREAD_MUTEX_INITIALIZER };

/* What block `p` counts for. `gone`: it is listed no more. */
static size_t large_look(const void *p, int gone)
{
    size_t counts = malloc_size(p);
    if (counts < LARGE)
        return counts;
    pthread_mutex_lock(&large_blocks.lock);
    for (size_t i = 0; i < large_blocks.length; i++)
        if (large_blocks.all[i].block == p) {
            counts = large_blocks.all[i].counts;
            if (gone)
                large_blocks.all[i] = large_blocks.all[--large_blocks.length];
            break;
        }
    pthread_mutex_unlock(&large_blocks.lock);
    return counts;
}
static size_t large_counted(const void *p) { return large_look(p, 0); }

/* Block `p` counts for `size` bytes, to the page, when it is well past them. (No block is twice as large as what was asked, or more.) */
static void large_list(const void *p, size_t size)
{
    if (size < LARGE / 2)
        return;
    size_t whole = malloc_size(p), counts = (size + LARGE_PAGE - 1) & ~(LARGE_PAGE - 1);
    if (whole < LARGE || whole <= counts + LARGE / 16)
        return;
    pthread_mutex_lock(&large_blocks.lock);
    if (large_blocks.length == large_blocks.room) {
        size_t room = large_blocks.room ? 2 * large_blocks.room : 16;
        void *all = realloc(large_blocks.all, room * sizeof *large_blocks.all);
        if (all == NULL) {
            pthread_mutex_unlock(&large_blocks.lock);
            return;
        }
        large_blocks.all = all;
        large_blocks.room = room;
    }
    large_blocks.all[large_blocks.length].block = p;
    large_blocks.all[large_blocks.length++].counts = counts;
    pthread_mutex_unlock(&large_blocks.lock);
    madvise((char *)p + counts, whole - counts, MADV_FREE_REUSABLE);
}
#else
#  define large_look(p, gone) family_usable(p)
#  define large_list(p, size) ((void)0)
#endif

/* size bytes (zeroed or not), counted first; what the allocator gave beyond them counted after. */
static void *family_alloc(const void *family, size_t size, int zeroed)
{
    if (!lilyjs_family_take(family, size))
        return NULL;
    void *p = zeroed ? calloc(1, size) : malloc(size);
    if (p != NULL)
        large_list(p, size);
    if (p == NULL) {
        lilyjs_family_give(family, size);
        return NULL;
    }
    size_t usable = family_usable(p);
    if (usable > size)
        lilyjs_family_add(family, usable - size);
    else if (usable < size)
        lilyjs_family_give(family, size - usable);
    return p;
}

static void family_release(const void *family, void *p)
{
    if (p == NULL)
        return;
    lilyjs_family_give(family, large_look(p, 1));
    free(p);
}

/* What a block counts for is its usable size: a growth is counted (and may be refused) before it is made. */
static void *family_resize(const void *family, void *p, size_t size)
{
    if (p == NULL)
        return size ? family_alloc(family, size, 0) : NULL;
    if (size == 0) {
        family_release(family, p);
        return NULL;
    }
    size_t old = family_usable(p);
    if (size > old && !lilyjs_family_take(family, size - old))
        return NULL;
#if defined(__APPLE__)
    /* (Before the block is the allocator's to give to another thread. Its end is the process's again, for what it may grow into.) */
    size_t whole = old < LARGE / 2 ? old : malloc_size(p);
    int listed = old < whole;
    if (listed) {
        large_look(p, 1);
        madvise((char *)p + old, whole - old, MADV_FREE_REUSE);
    }
#endif
    void *q = realloc(p, size);
    size_t counted = size > old ? size : old;
    if (q == NULL) {
#if defined(__APPLE__)
        if (listed)
            large_list(p, old);
#endif
        if (size > old)
            lilyjs_family_give(family, size - old);
        return NULL;
    }
#if defined(__APPLE__)
    /* (Made smaller where it is, it counts as it did; grown, or elsewhere, for what was asked.) */
    large_list(q, q == p && size < old ? old : size);
#endif
    size_t now = family_usable(q);
    if (now > counted)
        lilyjs_family_add(family, now - counted);
    else if (now < counted)
        lilyjs_family_give(family, counted - now);
    return q;
}

static size_t family_usable_size(const void *ptr) { return ptr ? family_usable(ptr) : 0; }

#ifndef LILYJS_BELLARD
static void *family_calloc_ng(void *opaque, size_t count, size_t size)
{
    if (size != 0 && count > SIZE_MAX / size)
        return NULL;
    return family_alloc(opaque, count * size, 1);
}
static void *family_malloc_ng(void *opaque, size_t size) { return family_alloc(opaque, size, 0); }
static void family_free_ng(void *opaque, void *ptr) { family_release(opaque, ptr); }
static void *family_realloc_ng(void *opaque, void *ptr, size_t size) { return family_resize(opaque, ptr, size); }
/* (quickjs-ng counts the runtime's own size and checks its limit around these: js_malloc_rt.) */
static const JSMallocFunctions family_functions = {
    family_calloc_ng, family_malloc_ng, family_free_ng, family_realloc_ng, family_usable_size,
};
#else
/* Bellard's QuickJS leaves the runtime's count and limit to its allocator (its js_def_malloc's, kept here). */
#  define FAMILY_OVERHEAD 8
static void *family_malloc_b(JSMallocState *s, size_t size)
{
    if (s->malloc_size + size > s->malloc_limit)
        return NULL;
    void *p = family_alloc(s->opaque, size, 0);
    if (p == NULL)
        return NULL;
    s->malloc_count++;
    s->malloc_size += family_usable(p) + FAMILY_OVERHEAD;
    return p;
}
static void family_free_b(JSMallocState *s, void *ptr)
{
    if (ptr == NULL)
        return;
    s->malloc_count--;
    s->malloc_size -= family_usable(ptr) + FAMILY_OVERHEAD;
    family_release(s->opaque, ptr);
}
static void *family_realloc_b(JSMallocState *s, void *ptr, size_t size)
{
    if (ptr == NULL)
        return size ? family_malloc_b(s, size) : NULL;
    size_t old = family_usable(ptr);
    if (size == 0) {
        family_free_b(s, ptr);
        return NULL;
    }
    if (s->malloc_size + size - old > s->malloc_limit)
        return NULL;
    void *q = family_resize(s->opaque, ptr, size);
    if (q == NULL)
        return NULL;
    s->malloc_size += family_usable(q) - old;
    return q;
}
static const JSMallocFunctions family_functions = { family_malloc_b, family_free_b, family_realloc_b, family_usable_size };
#endif

LILYJS_API lilyjs *lilyjs_new(lilyjs_host host, void *user, size_t memory_limit, size_t stack_size, const void *family)
{
    if (host == NULL)
        return NULL;
    lilyjs *js = (lilyjs *)calloc(1, sizeof(lilyjs));
    if (js == NULL)
        return NULL;
    js->host = host;
    js->user = user;
    js->result = JS_UNDEFINED;
    js->rt = family ? JS_NewRuntime2(&family_functions, (void *)family) : JS_NewRuntime();
    if (js->rt == NULL) {
        free(js);
        return NULL;
    }
    if (memory_limit)
        JS_SetMemoryLimit(js->rt, memory_limit);
    js->stack_size = stack_size;
    if (stack_size)
        JS_SetMaxStackSize(js->rt, stack_size);
    JS_SetInterruptHandler(js->rt, interrupt_handler, js);
    JS_SetModuleLoaderFunc(js->rt, module_normalize, module_loader, js);
#ifndef LILYJS_BELLARD
    JS_SetModuleCompiledFunc(js->rt, module_compiled, js);
#endif
#ifndef LILYJS_BELLARD
    JS_SetDynamicImportFunc(js->rt, dynamic_import, js);
#endif
    js->ctx = JS_NewContext(js->rt);
    if (js->ctx == NULL) {
        JS_FreeRuntime(js->rt);
        free(js);
        return NULL;
    }
    JS_SetContextOpaque(js->ctx, js);
#ifndef LILYJS_BELLARD
    /* The web's DOMException (QuickJS-ng has it, off by default). */
    JS_AddIntrinsicDOMException(js->ctx);
#endif
    js->entries = JS_UNDEFINED;
    JS_SetHostPromiseRejectionTracker(js->rt, rejection_tracker, js);
    install_globals(js, js->ctx, LILYJS_REALM_MAIN);
    return js;
}

LILYJS_API void lilyjs_set_memory_limit(lilyjs *js, size_t memory_limit)
{
    if (js != NULL)
        JS_SetMemoryLimit(js->rt, memory_limit);
}

LILYJS_API void lilyjs_free(lilyjs *js)
{
    if (js == NULL)
        return;
    JS_UpdateStackTop(js->rt);
    JS_FreeValue(js->ctx, js->result);
    JS_FreeValue(js->ctx, js->entries);
    for (size_t i = 0; i < js->realm_count; i++) {
        if (js->realms[i].released)
            continue;
        JS_FreeValue(js->realms[i].ctx, js->realms[i].entries);
        JS_FreeContext(js->realms[i].ctx);
    }
    JS_FreeContext(js->ctx);
    JS_FreeRuntime(js->rt);
    for (size_t i = 0; i < js->realm_count; i++)
        if (js->realms[i].dom)
            lfdom_free(js->realms[i].dom);
    free(js->realms);
    free(js->text);
    free(js->error);
    for (size_t i = 0; i < js->bytecode_count; i++)
        payload_release(js->bytecode[i].block);
    free(js->bytecode);
    if (js->dom)
        lfdom_free(js->dom);
    free(js);
}

LILYJS_API void lilyjs_set_budget(lilyjs *js, uint32_t milliseconds) { js->budget = milliseconds; }

/* v8world.rs's lilyjs_new_page: an iframe's page of the world's origin made in this world (`realm` 0), or the realm of an
   iframe's window a page's script made (new_realm_call), which the host shows from now on. Its number, 0 when it cannot
   be made. */
LILYJS_API int lilyjs_new_page(lilyjs *js, void *user, int realm)
{
    int made = 0, page = js->page;
    js->page = 0;
    enter(js);
    if (realm > 0) {
        if ((size_t)realm <= js->realm_count && !js->realms[realm - 1].released && js->realms[realm - 1].kind == LILYJS_REALM_FRAME) {
            JSContext *ctx = js->realms[realm - 1].ctx;
            JSValue said = JS_GetPropertyStr(ctx, js->realms[realm - 1].entries, "__lily_document");
            JSValue document = JS_IsFunction(ctx, said) ? JS_Call(ctx, said, JS_UNDEFINED, 0, NULL) : JS_UNDEFINED;
            uint32_t root = 0;
            if (JS_IsException(document))
                JS_FreeValue(ctx, JS_GetException(ctx));
            else
                JS_ToUint32(ctx, &root, document);
            JS_FreeValue(ctx, document);
            JS_FreeValue(ctx, said);
            if (root != 0) {
                page_shown(js, realm, root, user);
                made = realm;
            }
        }
    } else if (JS_IsObject(js->entries)) {
        JSContext *ctx = js->ctx;
        JSValue seed = JS_GetPropertyStr(ctx, js->entries, "__lily_new_page");
        JSValue pair = JS_IsFunction(ctx, seed) ? JS_Call(ctx, seed, JS_UNDEFINED, 0, NULL) : JS_UNDEFINED;
        JS_FreeValue(ctx, seed);
        if (JS_IsObject(pair)) {
            JSValue argv[3] = { JS_GetPropertyUint32(ctx, pair, 0), JS_UNDEFINED, JS_GetPropertyUint32(ctx, pair, 1) };
            JSValue realms = make_realm(ctx, 3, argv, 1, user, &made);
            if (JS_IsException(realms)) {
                take_exception(js);
                made = 0;
            }
            JS_FreeValue(ctx, realms);
            JS_FreeValue(ctx, argv[0]);
            JS_FreeValue(ctx, argv[2]);
        } else if (JS_IsException(pair)) {
            take_exception(js);
        }
        JS_FreeValue(ctx, pair);
    }
    leave(js);
    js->page = page;
    return made;
}

/* The page the host's next calls are for (0 the world's own); the one it was in. */
LILYJS_API int lilyjs_enter_page(lilyjs *js, int page)
{
    int was = js->page;
    js->page = page;
    return was;
}

/* An iframe's page let go (never the world's own): its realm, freed once no script holds it, and its document. Its code
   that runs on asks the world's own page. */
LILYJS_API void lilyjs_free_page(lilyjs *js, int page)
{
    if (page <= 0 || (size_t)page > js->realm_count || js->realms[page - 1].page != page || js->realms[page - 1].released)
        return;
    js->page = 0;
    JS_UpdateStackTop(js->rt);
    uint32_t root = js->realms[page - 1].root;
    release_realm(js, page);
    js->realms[page - 1].kind = LILYJS_REALM_FRAME;
    js->realms[page - 1].page = 0;
    js->realms[page - 1].user = NULL;
    lfdom_page(js->dom, root, 0);
}

static int finish(lilyjs *js, JSValue value, int module);

LILYJS_API int lilyjs_eval(lilyjs *js, const char *code, size_t length, const char *filename, int module)
{
    enter(js);
    /* QuickJS reads its input up to a NUL byte past its length: the code is copied into a terminated buffer. */
    char *source = (char *)malloc(length + 1);
    if (source == NULL) {
        leave(js);
        set_buffer(&js->error, &js->error_length, "out of memory", 13);
        return LILYJS_EXCEPTION;
    }
    memcpy(source, code, length);
    source[length] = 0;
    JSValue value = evaluate(js, source, length, filename, module);
    free(source);
    int status = finish(js, value, module);
    leave(js);
    return status;
}

/* An entry point's value: a module's promise settled (its jobs run now, its rejection the error), else the value. */
static int finish(lilyjs *js, JSValue value, int module)
{
    int status;
    JSContext *ctx = here(js);
    if (module && !JS_IsException(value) && JS_IsPromise(value)) {
        /* A module evaluates to a promise (top-level await): its jobs run now, its rejection is the error. */
        JSContext *ran;
        while (JS_ExecutePendingJob(js->rt, &ran) > 0) { }
        if (JS_PromiseState(ctx, value) == JS_PROMISE_REJECTED) {
            JSValue reason = JS_PromiseResult(ctx, value);
            /* (Given to the host as the error: not a rejection left unhandled too.) */
            rejection_tracker(ctx, value, reason, 1, js);
            JS_Throw(ctx, reason);
            JS_FreeValue(ctx, value);
            take_exception(js);
            status = js->interrupted ? LILYJS_INTERRUPTED : LILYJS_EXCEPTION;
        } else {
            JS_FreeValue(ctx, value);
            set_buffer(&js->text, &js->text_length, "", 0);
            status = LILYJS_OK;
        }
    } else {
        status = take_value(js, value);
    }
    return status;
}

LILYJS_API int lilyjs_call(lilyjs *js, const char *name, const char *arg, size_t length)
{
    enter(js);
    JSContext *ctx = here(js);
    JSValue entries = ctx == js->ctx ? js->entries : js->realms[js->page - 1].entries;
    JSValue global = JS_GetGlobalObject(ctx);
    /* A host entry (`__lily_…`) is the DOM's own, registered natively (__lily_entries): never a global of that name. */
    JSValue function = !JS_IsUndefined(entries) && strncmp(name, "__lily_", 7) == 0
        ? JS_GetPropertyStr(ctx, entries, name)
        : JS_GetPropertyStr(ctx, global, name);
    int status;
    if (!JS_IsFunction(ctx, function)) {
        status = LILYJS_NO_FUNCTION;
        set_buffer(&js->text, &js->text_length, "", 0);
    } else {
        JSValue argument = JS_NewStringLen(ctx, arg ? arg : "", arg ? length : 0);
        JSValue value = JS_Call(ctx, function, global, 1, &argument);
        JS_FreeValue(ctx, argument);
        status = take_value(js, value);
    }
    JS_FreeValue(ctx, function);
    JS_FreeValue(ctx, global);
    leave(js);
    return status;
}

LILYJS_API int lilyjs_run_jobs(lilyjs *js)
{
    enter(js);
    int count = 0;
    for (;;) {
        JSContext *ctx;
        int ran = JS_ExecutePendingJob(js->rt, &ctx);
        if (ran == 0)
            break;
        if (ran < 0) {
            take_exception(js);
            count = -1;
            break;
        }
        count++;
    }
    leave(js);
    return count;
}

LILYJS_API const char *lilyjs_text(lilyjs *js, size_t *length)
{
    if (length)
        *length = js->text_length;
    return js->text ? js->text : "";
}

LILYJS_API const char *lilyjs_error(lilyjs *js, size_t *length)
{
    if (length)
        *length = js->error_length;
    return js->error ? js->error : "";
}

LILYJS_API void lilyjs_result(lilyjs *js, const char *text, size_t length)
{
    if (js->in_host == 0)
        return;
    JS_FreeValue(here(js), js->result);
    js->result = JS_NewStringLen(here(js), text ? text : "", text ? length : 0);
}

LILYJS_API void lilyjs_result_buffer(lilyjs *js, const uint8_t *bytes, size_t length)
{
    if (js->in_host == 0)
        return;
    JS_FreeValue(here(js), js->result);
    /* (Out of memory: the exception stands, and is what __lily_host gives.) */
    js->result = JS_NewArrayBufferCopy(here(js), bytes, length);
}

LILYJS_API int lilyjs_result_lent(lilyjs *js, uint8_t *bytes, size_t length, void *(*keep)(void *, void *, void *, size_t), void *owner)
{
    if (js->in_host == 0)
        return 0;
    JS_FreeValue(here(js), js->result);
    js->result = JS_NewArrayBuffer(here(js), bytes, length, 0, (JSReallocArrayBufferDataFunc *)keep, owner, false);
    return !JS_IsException(js->result);
}

LILYJS_API size_t lilyjs_memory_used(lilyjs *js)
{
    extern size_t JS_LilyMallocSize(JSRuntime *rt);
    /* LFJS_MEMORY_DUMP: where the world's memory is (atoms, strings, objects, functions' bytecode), on stderr. */
    if (getenv("LFJS_MEMORY_DUMP")) {
        JSMemoryUsage usage;
        JS_ComputeMemoryUsage(js->rt, &usage);
        JS_DumpMemoryUsage(stderr, &usage, js->rt);
#ifndef LILYJS_BELLARD
        {
            extern void JS_LilyFunctionStats(JSRuntime *rt, size_t out[4]);
            size_t st[4];
            JS_LilyFunctionStats(js->rt, st);
            fprintf(stderr, "functions: %zu, %zu still to read from bytecode (their first call), %zu bytes of bodies read\n",
                    st[0], st[0] - st[1], st[3]);
            extern void JS_LilyArenaStats(JSRuntime *rt, FILE *f);
            JS_LilyArenaStats(js->rt, stderr);
        }
#endif
    }
    /* (Asked twice a second by a window that has a memory budget: not the walk of every object, which held a large page.) */
    return JS_LilyMallocSize(js->rt);
}

LILYJS_API uint64_t lilyjs_source_hash(const char *code, size_t length)
{
    return fnv1a((const uint8_t *)code, length);
}

LILYJS_API int lilyjs_compile(lilyjs *js, const char *code, size_t length, const char *filename, uint32_t flags)
{
    enter(js);
    char *source = (char *)malloc(length + 1);
    if (source == NULL) {
        leave(js);
        set_buffer(&js->error, &js->error_length, "out of memory", 13);
        return LILYJS_EXCEPTION;
    }
    memcpy(source, code, length);
    source[length] = 0;
    int type = (flags & LILYJS_BYTECODE_MODULE) ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL;
    js->compiling = 1;
#ifdef LILYJS_BELLARD
    /* Bellard's QuickJS strips while it compiles, not while it writes. */
    int strip_before = JS_GetStripInfo(js->rt);
    if (flags & LILYJS_BYTECODE_STRIP)
        JS_SetStripInfo(js->rt, (flags & LILYJS_BYTECODE_MODULE) ? JS_STRIP_SOURCE : JS_STRIP_SOURCE | JS_STRIP_DEBUG);
#endif
    JSValue function = JS_Eval(js->ctx, source, length, filename ? filename : "<script>", type | JS_EVAL_FLAG_COMPILE_ONLY);
#ifdef LILYJS_BELLARD
    JS_SetStripInfo(js->rt, strip_before);
#endif
    js->compiling = 0;
    free(source);
    if (JS_IsException(function)) {
        take_exception(js);
        leave(js);
        return js->interrupted ? LILYJS_INTERRUPTED : LILYJS_EXCEPTION;
    }
    size_t envelope_length = 0;
    int why = 0;
    uint8_t *envelope = write_envelope(js->ctx, code, length, function, flags, &envelope_length, &why);
    JS_FreeValue(js->ctx, function);
    if (envelope == NULL) {
        if (why == 1)
            take_exception(js);
        else
            set_buffer(&js->error, &js->error_length, "out of memory", 13);
        leave(js);
        return LILYJS_EXCEPTION;
    }
    free(js->text);
    js->text = (char *)envelope;
    js->text_length = envelope_length;
    leave(js);
    return LILYJS_OK;
}

/* Keeps an envelope's payload (in block, one count given to the world) under its source's hash; `bound` (with the
   source's length and keyed digest) for one given from the host's sealed cache. */
static int keep_entry(lilyjs *js, payload_block *block, const uint8_t *payload, size_t payload_length, uint32_t flags,
                      uint64_t hash, int bound, size_t source_length, const uint8_t *digest)
{
    for (size_t i = 0; i < js->bytecode_count; i++) {
        if (js->bytecode[i].hash == hash && js->bytecode[i].flags == flags) {
            payload_release(js->bytecode[i].block);
            js->bytecode[i].block = block;
            js->bytecode[i].payload = payload;
            js->bytecode[i].length = payload_length;
            js->bytecode[i].bound = bound;
            js->bytecode[i].source_length = source_length;
            if (bound)
                memcpy(js->bytecode[i].digest, digest, 16);
            return LILYJS_OK;
        }
    }
    if (js->bytecode_count == js->bytecode_capacity) {
        size_t capacity = js->bytecode_capacity ? js->bytecode_capacity * 2 : 8;
        struct bytecode *grown = (struct bytecode *)realloc(js->bytecode, capacity * sizeof(struct bytecode));
        if (grown == NULL) {
            payload_release(block);
            return LILYJS_BAD_BYTECODE;
        }
        js->bytecode = grown;
        js->bytecode_capacity = capacity;
    }
    struct bytecode entry = {hash, flags, block, payload, payload_length, bound, source_length, {0}};
    if (bound)
        memcpy(entry.digest, digest, 16);
    js->bytecode[js->bytecode_count++] = entry;
    return LILYJS_OK;
}

static int keep_bytecode(lilyjs *js, payload_block *block, const uint8_t *payload, size_t payload_length, uint32_t flags,
                         uint64_t hash)
{
    return keep_entry(js, block, payload, payload_length, flags, hash, 0, 0, NULL);
}

LILYJS_API int lilyjs_add_bytecode(lilyjs *js, const uint8_t *data, size_t length)
{
    const uint8_t *payload;
    size_t payload_length;
    uint32_t flags;
    uint64_t hash;
    if (!open_envelope(data, length, &payload, &payload_length, &flags, &hash))
        return LILYJS_BAD_BYTECODE;
    payload_block *block = (payload_block *)malloc(sizeof(payload_block) + payload_length);
    if (block == NULL)
        return LILYJS_BAD_BYTECODE;
    block->refs = 1;
    block->view = NULL;
    block->view_length = 0;
    block->file = NULL;
    memcpy(block->data, payload, payload_length);
    return keep_bytecode(js, block, block->data, payload_length, flags, hash);
}

/* A file mapped (read only, its pages the system's) as a counted block; NULL when it cannot be. `keep_open`: its handle
   kept with the mapping, without write sharing (Windows: no process can open it to change it meanwhile). */
static payload_block *map_block(const char *path, int keep_open)
{
    void *view = NULL;
    size_t length = 0;
    void *kept = NULL;
#if defined(_WIN32)
    int n = MultiByteToWideChar(CP_UTF8, 0, path, -1, NULL, 0);
    if (n <= 0)
        return NULL;
    wchar_t *wide = (wchar_t *)malloc(sizeof(wchar_t) * (size_t)n);
    if (wide == NULL)
        return NULL;
    MultiByteToWideChar(CP_UTF8, 0, path, -1, wide, n);
    HANDLE file = CreateFileW(wide, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE, NULL, OPEN_EXISTING,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    free(wide);
    if (file == INVALID_HANDLE_VALUE)
        return NULL;
    LARGE_INTEGER size;
    if (GetFileSizeEx(file, &size) && size.QuadPart >= ENVELOPE_HEADER && (unsigned long long)size.QuadPart < ((size_t)1 << 31)) {
        HANDLE mapping = CreateFileMappingW(file, NULL, PAGE_READONLY, 0, 0, NULL);
        if (mapping != NULL) {
            view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            length = (size_t)size.QuadPart;
            CloseHandle(mapping); /* the view keeps the mapping */
        }
    }
    if (keep_open && view != NULL)
        kept = (void *)file;
    else
        CloseHandle(file);
#else
    (void)keep_open;
    int fd = open(path, O_RDONLY);
    if (fd < 0)
        return NULL;
    struct stat st;
    if (fstat(fd, &st) == 0 && st.st_size >= ENVELOPE_HEADER && (unsigned long long)st.st_size < ((size_t)1 << 31)) {
        void *p = mmap(NULL, (size_t)st.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
        if (p != MAP_FAILED) {
            view = p;
            length = (size_t)st.st_size;
        }
    }
    close(fd);
#endif
    if (view == NULL)
        return NULL;
    payload_block *block = (payload_block *)malloc(sizeof(payload_block));
    if (block == NULL) {
#if defined(_WIN32)
        UnmapViewOfFile(view);
        if (kept)
            CloseHandle((HANDLE)kept);
#else
        munmap(view, length);
#endif
        return NULL;
    }
    block->refs = 1;
    block->view = view;
    block->view_length = length;
    block->file = kept;
    return block;
}

/* Keeps the envelope at the start of a mapped block (`length` bytes of it) under its source's hash. */
static int keep_mapped(lilyjs *js, payload_block *block, size_t length)
{
    const uint8_t *payload;
    size_t payload_length;
    uint32_t flags;
    uint64_t hash;
    if (!open_envelope((const uint8_t *)block->view, length, &payload, &payload_length, &flags, &hash)) {
        payload_release(block);
        return LILYJS_BAD_BYTECODE;
    }
    return keep_bytecode(js, block, payload, payload_length, flags, hash);
}

LILYJS_API int lilyjs_add_bytecode_file(lilyjs *js, const char *path)
{
    payload_block *block = map_block(path, 0);
    if (block == NULL)
        return LILYJS_BAD_BYTECODE;
    return keep_mapped(js, block, block->view_length);
}

/* ---- A host's build of its site's scripts, kept in the host's own sealed cache (code_cache.rs). ---- */

int lilyjs_host_cache_file(const char *code, size_t length, int module, char *path, size_t capacity);

/* Compiles a site's script from its source (as the host read it from the site) and keeps its envelope in the host's
   sealed code cache, bound to that very source, this QuickJS and this build: the host's ahead-of-time build (C#
   CompileSite), its bytecode the bridge's own compile, never the content's. */
LILYJS_API int lilyjs_cache_script(lilyjs *js, const char *code, size_t length, const char *filename, int module)
{
    char path[1024];
    if (lilyjs_host_cache_file(code, length, module, path, sizeof path) == 0) {
        set_buffer(&js->error, &js->error_length, "no code cache", 13);
        return LILYJS_EXCEPTION;
    }
    enter(js);
    char *source = (char *)malloc(length + 1);
    if (source == NULL) {
        leave(js);
        set_buffer(&js->error, &js->error_length, "out of memory", 13);
        return LILYJS_EXCEPTION;
    }
    memcpy(source, code, length);
    source[length] = 0;
    int type = module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL;
    js->compiling = 1;
    JSValue function = JS_Eval(js->ctx, source, length, filename ? filename : "<script>", type | JS_EVAL_FLAG_COMPILE_ONLY);
    js->compiling = 0;
    free(source);
    if (JS_IsException(function)) {
        take_exception(js);
        leave(js);
        return js->interrupted ? LILYJS_INTERRUPTED : LILYJS_EXCEPTION;
    }
    to_cache(js->ctx, code, length, function, module, path);
    JS_FreeValue(js->ctx, function);
    leave(js);
    return LILYJS_OK;
}

/* Gives the world the envelope the host's build left in its sealed cache for this very source: mapped and kept open,
   its seal checked on the pages the world reads (this QuickJS, this build, this kind, this source by its keyed digest),
   then kept bound to the source. 1 given; 0 none (the source will be compiled); LILYJS_BAD_BYTECODE refused (the file
   forgotten). */
LILYJS_API int lilyjs_give_cached(lilyjs *js, const char *code, size_t length, int module)
{
    char path[1024];
    if (lilyjs_host_cache_file(code, length, module, path, sizeof path) != 1)
        return 0;
    payload_block *block = map_block(path, 1);
    if (block == NULL)
        return 0;
    size_t sealed = lilyjs_cache_check(path, code, length, module, (const uint8_t *)block->view, block->view_length);
    const uint8_t *payload = NULL;
    size_t payload_length = 0;
    uint32_t flags = 0;
    uint64_t hash = 0;
    uint8_t digest[16];
    if (sealed == 0 || !open_envelope((const uint8_t *)block->view, sealed, &payload, &payload_length, &flags, &hash)
        || ((flags & LILYJS_BYTECODE_MODULE) != 0) != (module != 0) || hash != fnv1a((const uint8_t *)code, length)
        || !lilyjs_source_digest(code, length, digest)) {
        payload_release(block);
        lilyjs_cache_forget(path);
        return LILYJS_BAD_BYTECODE;
    }
    int r = keep_entry(js, block, payload, payload_length, flags, hash, 1, length, digest);
    return r == LILYJS_OK ? 1 : r;
}

LILYJS_API int lilyjs_run_bytecode(lilyjs *js, const uint8_t *data, size_t length)
{
    const uint8_t *payload;
    size_t payload_length;
    uint32_t flags;
    uint64_t hash;
    if (!open_envelope(data, length, &payload, &payload_length, &flags, &hash))
        return LILYJS_BAD_BYTECODE;
    enter(js);
    JSValue value = run_payload(js->ctx, payload, payload_length, flags, NULL);
    int status = finish(js, value, (flags & LILYJS_BYTECODE_MODULE) != 0);
    leave(js);
    return status;
}

LILYJS_API uint32_t lilyjs_bytecode_hits(lilyjs *js) { return js->bytecode_hits; }
