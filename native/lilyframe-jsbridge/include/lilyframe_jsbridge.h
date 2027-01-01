/*
 * LilyFrame's JS bridge: QuickJS (quickjs-ng 0.18.0) and an emulated DOM, behind a C ABI of UTF-8 strings.
 * Built by `cargo build --release` in native/lilyframe-jsbridge: lilyframe_jsbridge.dll, liblilyframe_jsbridge.dylib,
 * liblilyframe_jsbridge.so. Any host may use it: FrogEngine's C# host (a thin P/Invoke layer), FrogLight (Rust or C,
 * no .NET), a test program.
 *
 * One lfjs is one isolated world (a QuickJS runtime and context): no file, network or process access, a memory limit,
 * a stack limit, a time budget per entry point. Script reaches the host through one function the DOM keeps to itself,
 * __lily_host(op, arg); the host answers with lfjs_result or throws (non-zero status).
 *
 * With LFJS_DOM the world has the emulated DOM (window, document, elements, events, timers, console, fetch). The DOM
 * holds the page's tree; the host gives it the page and receives what scripts change as mutation records, which it
 * applies to its own document (FrogEngine: its HTML and the core document; FrogLight: the core document). The DOM's
 * functions, called with lfjs_call (one JSON string argument, a JSON or plain string back). They are the host's only:
 * the DOM gives them to the engine (no global of theirs; a page's script can neither call them nor put its own under
 * their names, security audit of 2026-11-25), and lfjs_call takes a __lily_ name from them, never from the global
 * object:
 *
 *   __lily_load({href, name, viewport:[width, height, scale], document: NODE})   the page; NODE below
 *   __lily_run()                     its scripts in document order (each sees the elements before it), the deferred
 *                                    ones and modules, then DOMContentLoaded and load
 *   __lily_event({target, type, class, init, bubbles, cancelable})   target: a node id, "document" or "window";
 *                                    class: "mouse", "keyboard" or "event"; returns "prevented" when cancelled
 *   __lily_pump(now)                 runs the timers due by now (milliseconds since load, the page's clock and
 *                                    performance.now()); returns when the next one is due, "" for none
 *   __lily_next()                    when the next timer is due (milliseconds since load), "" for none; runs nothing
 *   __lily_mutations()               what changed since the last call, a JSON array of records, oldest first:
 *                                    {o:"attr", i, n, v}   attribute n of node i set to v (null: removed)
 *                                    {o:"text", i, t, x}   element i's children replaced by text node t holding x
 *                                                          (no t and an empty x: by nothing)
 *                                    {o:"data", i, x}      text node i's text is x
 *                                    {o:"raw", i, x}       script or style element i's text is x
 *                                    {o:"insert", p, b, n} NODE n put into p before node b (null: last); a node already
 *                                                          in the page keeps its id (it moved)
 *                                    {o:"remove", p, i}    node i taken out of p
 *   __lily_viewport([width, height, scale])
 *
 *   NODE: {i, t, a:{name: value...}, c:[NODE...]} an element (t its tag in lower case), {i, t, a, r} a script or
 *   style element with its raw text r, {i, x} a text node. Ids are the host's; nodes scripts create have negative ids.
 *
 * Host operations (op, arg) the DOM calls:
 *   console      [level, text]
 *   box          id -> [x, y, width, height] in the viewport, or nothing
 *   script.load  src -> the file's text, or nothing (it fails)
 *   fetch        {url, method, headers, body} -> {status, statusText, headers, body}, or nothing (a network error)
 *   focus        id; active -> the focused node's id, or nothing
 *   page.wake    another page of the world left this one changes or a task: its turn is now
 *   frame.open   id: the iframe's page of this origin has no script and its window is wanted now (lfjs_new_page, within)
 *   frame.blank  "id realm mode": the iframe's empty page has something in it: shown from now on, in that realm
 *                (lfjs_new_page, then __lily_attach with what __lily_load takes and "number"; the realm's clock is answered)
 */
#ifndef LILYFRAME_JSBRIDGE_H
#define LILYFRAME_JSBRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFJS_ABI_VERSION 1

/* Statuses of lfjs_eval and lfjs_call. */
#define LFJS_OK 0
#define LFJS_EXCEPTION 1   /* the script threw: lfjs_error has its message and stack */
#define LFJS_INTERRUPTED 2 /* the time budget ran out */
#define LFJS_NO_FUNCTION 3 /* lfjs_call: no such global function */

/* lfjs_new flags. */
#define LFJS_DOM 1u        /* the emulated DOM */

typedef struct lfjs lfjs;

/* Called by __lily_host(op, arg). Return 0 (optionally with lfjs_result), non-zero to throw an Error with the result as message. */
typedef int (*lfjs_host)(void *user, lfjs *js, const char *op, size_t op_length, const char *arg, size_t arg_length);

uint32_t lfjs_abi_version(void);
const char *lfjs_engine_version(void);
/*
 * The build stamp (build.rs, src/stamp.rs): the last commit that touched native/lilyframe-jsbridge when this library was
 * built (40 hex digits), the same followed by "-dirty" when that folder had uncommitted changes, or "unknown". Static.
 * The library also carries it after the bytes "lilyframe-jsbridge-source-stamp:", for a tool that does not load it.
 */
const char *lfjs_source_stamp(void);

/* A new world (memory_limit, stack_size in bytes, 0: QuickJS's defaults); NULL when it cannot start. memory_limit is where its script is
 * stopped, not the most it ever takes: V8's heap is looked at every 20 milliseconds, and a burst between two looks may reach three times
 * the limit, one object that asks for much at once a gigabyte more, before the script ends and it is given back. */
lfjs *lfjs_new(lfjs_host host, void *user, size_t memory_limit, size_t stack_size, uint32_t flags);
void lfjs_free(lfjs *js);

/*
 * Capabilities (src/caps.rs): what the host grants the world's scripts beyond the DOM, declared right after lfjs_new,
 * before the page loads. text: JSON or a project manifest's lines (its "capability" lines are read):
 *   {"net": {"allow": ["https://marketplace.visualstudio.com", "https://*.vsassets.io"], "connectTimeoutMs": 30000,
 *            "idleTimeoutMs": 120000}}         or {"net": "*"} for every origin but the local network; no allow list: no origin; absent, false: not granted
 *   capability net https://marketplace.visualstudio.com https://*.vsassets.io idleTimeoutMs=60000
 * Returns 0 (taken), -1 (malformed: nothing taken) or -2 (too late: the host already ran something in the world, or its
 * scripts read the grants; they never change after). Nothing declared: nothing granted (a page still reaches its own site through the host's fetch).
 * The bridge enforces them itself and answers its own operations (lily.*, net.*) without the host. LFJS_CAPABILITIES
 * in the environment (same text) may only narrow the host's declaration (it never adds; the host's "off" stands).
 * net: fetch, XMLHttpRequest and WebSocket to http(s)/ws(s) origins other than the page's own, over the system's HTTP
 * stack (WinHTTP; NSURLSession behind the net-apple feature, macOS refusing the network meanwhile), its TLS; the allow list stands in for CORS; no cookies.
 * storage: IndexedDB (src/idb). {"storage": {"app": "<the application's name or folder>", "quota": <bytes>}} keeps
 * it in the application's data folder (<LILYFRAME_DATA or %LOCALAPPDATA%\LilyFrame>/<app>-<hash>/IndexedDB);
 * {"dir": "<absolute folder>"} in that folder; {"memory": true, "app": ...} in the process only, shared by that
 * application's worlds; {"memory": true} or "capability storage" alone in the process only, the world's own.
 * Each origin a folder under it (marked with its owner: a folder of another is refused); the quota is per origin
 * (512 MB by default), the origin being the address the host loaded, never chosen by the page. Not granted, or
 * malformed: the page's indexedDB.open throws SecurityError, as a browser's with storage blocked.
 * scripts: "capability scripts memory=384M" ({"scripts": {"memory": <bytes>}}) raises the world's memory limit, which
 * the world and all its workers share (src/memory.rs), up to 512 MB (a larger value is brought down to it and said on
 * stderr); it never lowers the host's limit, and a world created without one keeps none.
 */
int lfjs_set_capabilities(lfjs *js, const char *text, size_t length);
/*
 * During the host callback: the kind of the realm whose script asks: 0 the page's, 1 an iframe's realm, 2 a worker's
 * (0 outside a call). The capabilities are the page's alone: a host serves another realm nothing they grant (a
 * worker's fetch of a file: address in a granted folder, its importScripts there: the page's site only).
 */
int lfjs_calling_realm(lfjs *js);
/*
 * Workers run on threads of their own, each in a world of its own (never a realm of the page's world). A worker's request of the host (script.load, fetch, console...) waits for the thread of the world
 * that made it, which serves it at its next entry (lfjs_call, lfjs_run_jobs): the host callback is only ever called on
 * the world's own thread, lfjs_calling_realm saying a worker asks. lfjs_set_wake: `wake(user)` is called on a worker's
 * thread when the world has news from its workers (a message, a request): it must only bring the host's loop back to
 * the world (a posted message, glfwPostEmptyEvent), never call into it. lfjs_pending: whether the world has such news
 * (messages for its realms, requests to serve).
 */
void lfjs_set_wake(lfjs *js, void (*wake)(void *user), void *user);
int lfjs_pending(lfjs *js);
/*
 * From any thread, `js` a live world: asks the script it runs now for a break. The host callback then gets the operation
 * "held.turn" on the world's own thread, between two steps of the script (FrogLight draws the page scrolled meanwhile);
 * it must not call into the world. When no script runs, nothing comes, or it comes in the next one.
 */
void lfjs_ask_turn(lfjs *js);
/*
 * For a host that draws with ANGLE itself (native/graphic-angle: its owner() table): the bridge's WebGL then uses the
 * host's display, turn and current context instead of a second ANGLE in the process. Called once after the library is
 * loaded, before any page asks for a WebGL context. 1 when taken; 0 when not (NULL, another version of the table, a
 * context made already, a bridge without WebGL). Optional.
 */
int lfjs_use_angle(const void *owner);
/*
 * A page and its iframes' pages, each in a world of its own, pass MessagePorts to each other in their messages (the
 * host carries the text of `frame.post` and `frame.up`) when their worlds share one table of ports, as a page and its
 * workers do: lfjs_port_hub gives the id of the page world's table (0 for no world), and lfjs_new_in_port_hub makes an
 * iframe's world (as lfjs_new does) sharing it; null when that table is gone. Optional: a world made by lfjs_new has
 * a table of its own, and a port posted to it from its page's world is never delivered (a messageerror).
 */
uint64_t lfjs_port_hub(lfjs *js);
lfjs *lfjs_new_in_port_hub(lfjs_host host, void *user, size_t memory_limit, size_t stack_size, uint32_t flags, uint64_t hub);
/*
 * An iframe's page of the origin of the page of world js, in that same world: the two reach each other's objects, as HTML's
 * similar-origin window agent has them. The host alone tells which pages are of one origin. lfjs_new_page makes one (realm 0)
 * or takes the realm a "frame.blank" operation named; host and user are the page's own. Its number is the answer, 0 when none
 * can be made (an engine without realms, too little stack: the page then gets a world of its own).
 * Every other function called with js is for the page last entered by lfjs_enter_page (0 the world's own), which answers the
 * one that was. lfjs_free_page lets one go, outside any entry; lfjs_free frees the world with those left.
 * __lily_load then says "family":true; of an iframe's page, "pages" (the numbers in this world of the pages around it, the
 * nearest first, -1 for one of another world) and "element" (its iframe's id in the nearest).
 */
int lfjs_new_page(lfjs *js, lfjs_host host, void *user, int realm);
int lfjs_enter_page(lfjs *js, int page);
void lfjs_free_page(lfjs *js, int page);
/* How long an entry point's script may run, in milliseconds of a processor given to its thread (0: for ever). What it waits, for
 * the user, for the host or for a processor on a machine at work, is not counted. */
void lfjs_set_budget(lfjs *js, uint32_t milliseconds);
/* This process is its caller's to end, for a script that passed its time or its memory, that the engine was told to stop, and that
 * runs still two seconds of a processor after (V8 leaves its check out of some loops that it unrolls). Said once, before the first
 * world, by a host whose page has a process of its own; never by a library in somebody's program. Said also of a process that V8 is
 * about to end, one object asking for more than is left. end is called from any thread, the script in the middle of what it does: it
 * says what it has to and ends the process. why: 1 the time of a call (amount: its budget, in milliseconds), 2 the memory of a page's
 * scripts (its limit, in bytes; 0 for none), 3 workers that did not end when they were told to (how many). */
void lfjs_set_last_resort(void (*end)(void *user, int why, uint64_t amount), void *user);
int lfjs_eval(lfjs *js, const char *code, size_t length, const char *filename, int module);
int lfjs_call(lfjs *js, const char *name, const char *arg, size_t length);
int lfjs_run_jobs(lfjs *js);
const char *lfjs_text(lfjs *js, size_t *length);
const char *lfjs_error(lfjs *js, size_t *length);
void lfjs_result(lfjs *js, const char *text, size_t length);
/* The same, the result an ArrayBuffer over these bytes themselves (not copied), a fetch's body: the script's until
 * gone(owner), called once, from any thread, when no script has them any more (at once when they are not taken). */
void lfjs_result_buffer(lfjs *js, uint8_t *bytes, size_t length, void (*gone)(void *owner), void *owner);
size_t lfjs_memory_used(lfjs *js);

/* The emulated DOM's source (JavaScript), for a host that wants to read it. */
const char *lfjs_dom_source(size_t *length);

/*
 * Bytecode, compiled ahead of time (a page's build: tools examples/compile, or the host's own build step) so a page
 * starts without parsing or compiling its scripts; the emulated DOM itself is compiled once per process this way.
 * An envelope around QuickJS's JS_WriteObject output, little-endian:
 *   0   "LFJSBC\0" and the envelope's version (1)                          8 bytes
 *   8   flags: LFJS_BYTECODE_MODULE, LFJS_BYTECODE_STRIP                   4
 *   12  the QuickJS version that wrote it, NUL-padded ("0.18.0")          16
 *   28  the source's hash (lfjs_source_hash)                              8
 *   36  the payload's hash (FNV-1a 64)                                    8
 *   44  the payload's length                                              4
 *   48  the payload
 * A site's envelopes are files <site root>/.lily/bytecode/<source hash as 16 lower-case hex digits>.lfjsbc. A host gives
 * a world the envelope of each script source it is about to run (lfjs_load_bytecode): evaluating that very source then
 * runs the bytecode, unparsed; a changed script has another hash and runs from its source; an envelope of another
 * QuickJS version or damaged is refused (LFJS_BAD_BYTECODE: the source runs). A host that gave a script's envelope may
 * answer script.load or module.load with the marker "\0lfjsbc:" and the source's hash in 16 hex digits (24 bytes)
 * instead of the source: the text then never crosses the host, the DOM and QuickJS (VS Code's workbench: 21.7 MB); a
 * marker whose bytecode was not given is an error. The engine field reads "0.18.0+lf2" since functions' bodies are
 * written behind their length and read on their first call (lfjs_load_bytecode_file maps the envelope for that).
 * QuickJS's bytecode reader is not safe
 * against hostile input: give a world only bytecode the host produced itself (its bundle's, its package's), never
 * bytecode that came from the network. The web export keeps the JavaScript sources. Since the audit of 2026-11-25
 * (E1): lfjs_load_bytecode, lfjs_load_bytecode_file and lfjs_run_bytecode refuse (-1) unless the host declared the
 * capability `trusted-bytecode` (lfjs_set_capabilities): a bundle's or a site's envelopes are the content's.
 */
#define LFJS_BAD_BYTECODE 4
#define LFJS_BYTECODE_MODULE 1u /* a module */
#define LFJS_BYTECODE_STRIP 2u  /* no source text, no debug information */

/* FNV-1a, 64 bits, of a script's UTF-8 source: what its bytecode is known by. */
uint64_t lfjs_source_hash(const char *code, size_t length);
/* Compiles a script (nothing runs) into an envelope, in lfjs_text (binary: use its length). */
int lfjs_compile_to_bytecode(lfjs *js, const char *code, size_t length, const char *filename, uint32_t flags);
/* Gives the world a script's envelope, used when a script with that very source is evaluated. */
int lfjs_load_bytecode(lfjs *js, const uint8_t *data, size_t length);
/* The same from the envelope's file (UTF-8 path), mapped: its pages are the file's (shared), not the world's own; the
   functions not yet called read their bodies from it (a site's .lily/bytecode files). */
int lfjs_load_bytecode_file(lfjs *js, const char *path);
/* Runs an envelope's script now. */
int lfjs_run_bytecode(lfjs *js, const uint8_t *data, size_t length);
/* A host's build of a site's script (no capability: nothing of the content is read): the bridge compiles the source
   itself and keeps its bytecode in the host's sealed code cache, bound to that source, this QuickJS and this build.
   LFJS_OK, LFJS_EXCEPTION (no compile, or no cache), -1 (V8: none). */
int lfjs_cache_script(lfjs *js, const char *code, size_t length, const char *filename, int module);
/* Gives the world what lfjs_cache_script kept for this very source (the host's own path: the bytecode bound to the
   source by its keyed digest). 1 given, 0 none (the source is compiled), LFJS_BAD_BYTECODE refused, -1 (V8: none). */
int lfjs_give_cached_script(lfjs *js, const char *code, size_t length, int module);
/* How many of the world's evaluations ran bytecode instead of their source. */
uint32_t lfjs_bytecode_hits(lfjs *js);

#ifdef __cplusplus
}
#endif

#endif
