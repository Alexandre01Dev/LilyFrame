/*
 * lilyjs: QuickJS (quickjs-ng) for LilyFrame's iframes, behind a small ABI of UTF-8 strings.
 *
 * One lilyjs is one isolated JavaScript world (a QuickJS runtime and its context): no file, network or process
 * access (quickjs-libc is not built in), a memory limit, a stack limit, and a time budget per entry point. Script
 * reaches its host through one global function, __lily_host(op, arg): the host answers with lilyjs_result (a string)
 * or throws. Nothing but strings crosses this ABI, so a binding needs no QuickJS structure (JSValue, JSContext).
 *
 * The host is called on the thread that called into lilyjs; a lilyjs must be used by one thread at a time.
 */
#ifndef LILYJS_H
#define LILYJS_H

#include <stddef.h>
#include <stdint.h>

#if defined(LILYJS_STATIC)
#  define LILYJS_API
#elif defined(_WIN32)
#  define LILYJS_API __declspec(dllexport)
#else
#  define LILYJS_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* The ABI's version: a binding checks it before anything else. */
#define LILYJS_ABI_VERSION 1

/* Statuses of lilyjs_eval and lilyjs_call. */
#define LILYJS_OK 0
#define LILYJS_EXCEPTION 1   /* the script threw: lilyjs_error has its message and stack */
#define LILYJS_INTERRUPTED 2 /* the time budget ran out */
#define LILYJS_NO_FUNCTION 3 /* lilyjs_call: no such global function */

typedef struct lilyjs lilyjs;

/*
 * Called by __lily_host(op, arg) in script. op and arg are UTF-8 (arg is empty when script passed none). Return 0 and
 * optionally give a result with lilyjs_result (undefined otherwise); return non-zero to throw an Error whose message
 * is the result text.
 */
typedef int (*lilyjs_host)(void *user, lilyjs *js, const char *op, size_t op_length, const char *arg, size_t arg_length);

LILYJS_API int lilyjs_abi_version(void);

/* The QuickJS version, e.g. "0.18.0". */
LILYJS_API const char *lilyjs_engine_version(void);

/* A new world; memory_limit and stack_size in bytes (0: QuickJS's defaults). family: the memory it shares with its
   page's other worlds (src/memory.rs's Family, alive as long as the world: every allocation of its engine counted
   there, refused past its limit), or NULL for none. NULL when QuickJS cannot start. */
LILYJS_API lilyjs *lilyjs_new(lilyjs_host host, void *user, size_t memory_limit, size_t stack_size, const void *family);

/* The world's memory limit, changed after it was made (a site's grant: src/memory.rs). */
LILYJS_API void lilyjs_set_memory_limit(lilyjs *js, size_t memory_limit);

LILYJS_API void lilyjs_free(lilyjs *js);

/* Script that runs longer than this many milliseconds after an entry point (eval, call, jobs) is stopped; 0: never. */
LILYJS_API void lilyjs_set_budget(lilyjs *js, uint32_t milliseconds);
/* The time a script of this thread has just waited for the user: no world entered on the thread is charged for it. */
LILYJS_API void lilyjs_put_off(uint64_t milliseconds);

/* Runs the engine's garbage collector when the world is idle. */
LILYJS_API void lilyjs_trim(lilyjs *js);

/* Runs code as a classic script (module 0) or a module (module 1). lilyjs_text has its value as a string. */
LILYJS_API int lilyjs_eval(lilyjs *js, const char *code, size_t length, const char *filename, int module);

/* Calls the global function name with one string argument; lilyjs_text has what it returned as a string. */
LILYJS_API int lilyjs_call(lilyjs *js, const char *name, const char *arg, size_t length);

/* Runs the pending jobs (promise reactions): how many ran, or -1 when one threw (lilyjs_error). */
LILYJS_API int lilyjs_run_jobs(lilyjs *js);

/* The last value (eval, call) as a string, empty for undefined; valid until the next call into lilyjs. */
LILYJS_API const char *lilyjs_text(lilyjs *js, size_t *length);

/* The last error's message and stack; valid until the next call into lilyjs. */
LILYJS_API const char *lilyjs_error(lilyjs *js, size_t *length);

/* Inside a host call: what __lily_host returns (a string). */
LILYJS_API void lilyjs_result(lilyjs *js, const char *text, size_t length);

/* The same, an ArrayBuffer of these bytes (copied). */
LILYJS_API void lilyjs_result_buffer(lilyjs *js, const uint8_t *bytes, size_t length);
/* The same over the bytes themselves; `keep(runtime, owner, bytes, size)` is told when the buffer goes (size 0) or wants
   another length (the new bytes returned, NULL when it cannot); 0: not taken. */
LILYJS_API int lilyjs_result_lent(lilyjs *js, uint8_t *bytes, size_t length, void *(*keep)(void *, void *, void *, size_t), void *owner);

/* Bytes QuickJS has allocated for this world. */
LILYJS_API size_t lilyjs_memory_used(lilyjs *js);

/*
 * Bytecode, compiled ahead of time (a page's build) so a page starts without parsing or compiling its scripts.
 * An envelope around QuickJS's JS_WriteObject output (little-endian):
 *   0   "LFJSBC\0" and the envelope's version (1)       8 bytes
 *   8   flags: 1 a module, 2 stripped (no source, no debug information)   4
 *   12  the QuickJS version that wrote it, NUL-padded  16
 *   28  the source's hash (lilyjs_source_hash)          8
 *   36  the payload's hash                              8
 *   44  the payload's length                            4
 *   48  the payload
 * QuickJS's bytecode reader is not safe against hostile input: a host gives a world only bytecode it produced itself
 * (its bundle's, its package's), never bytecode that came from the network.
 */
#define LILYJS_BYTECODE_MODULE 1
#define LILYJS_BYTECODE_STRIP 2
#define LILYJS_BAD_BYTECODE 4 /* not an envelope, another QuickJS version, a damaged payload: use the source */

/* FNV-1a, 64 bits, of the source's UTF-8 bytes: what a script is known by. */
LILYJS_API uint64_t lilyjs_source_hash(const char *code, size_t length);

/* Compiles code (nothing runs) into an envelope, in lilyjs_text (binary: use its length). */
LILYJS_API int lilyjs_compile(lilyjs *js, const char *code, size_t length, const char *filename, uint32_t flags);

/*
 * Gives the world one script's bytecode: when a script whose source has its hash is evaluated (lilyjs_eval, or the
 * DOM's __lily_eval), the bytecode runs instead of the source being parsed. LILYJS_BAD_BYTECODE: not kept.
 */
LILYJS_API int lilyjs_add_bytecode(lilyjs *js, const uint8_t *data, size_t length);

/* The same, the envelope mapped from its file (UTF-8 path): its pages are the file's (shared), not the world's own;
   functions not yet called read their bodies from it. */
LILYJS_API int lilyjs_add_bytecode_file(lilyjs *js, const char *path);

/* A host's build of a site's script: compiled from its source by the bridge, kept in the host's sealed code cache. */
LILYJS_API int lilyjs_cache_script(lilyjs *js, const char *code, size_t length, const char *filename, int module);

/* Gives the world what lilyjs_cache_script kept for this very source: 1 given, 0 none, LILYJS_BAD_BYTECODE refused. */
LILYJS_API int lilyjs_give_cached(lilyjs *js, const char *code, size_t length, int module);

/* Runs an envelope's script now (no source needed); lilyjs_text has its value as a string. */
LILYJS_API int lilyjs_run_bytecode(lilyjs *js, const uint8_t *data, size_t length);

/* Gives the world the native DOM (src/dom: lfdom_new) and its __dom glue; the world frees it. */
LILYJS_API void lilyjs_install_dom(lilyjs *js, void *dom);

/* The DOM's bytecode (an envelope that outlives the world), so that iframes get realms of their own. */
LILYJS_API void lilyjs_set_dom_bytecode(lilyjs *js, const uint8_t *data, size_t length);

/* How many evaluations ran bytecode instead of their source. */
LILYJS_API uint32_t lilyjs_bytecode_hits(lilyjs *js);

/* The realm whose script is in the host call in progress: 0 the main one, else its id; *kind 0 main, 1 an iframe's
   window, 2 a worker's scope. 0 outside a host call. */
LILYJS_API int lilyjs_calling_realm(lilyjs *js, int *kind);
/* The user pointer given to lilyjs_new (the bridge's World: what a world is known by, not its address). */
/* From any thread: stops the world's scripts at their next interrupt check, and every one after. */
LILYJS_API void lilyjs_interrupt(lilyjs *js);
/* From any thread: a break for the host ("held.turn") at the world's next interrupt check. */
LILYJS_API void lilyjs_ask_turn(lilyjs *js);
/* The main realm's kind (0 main, 2 a worker's world), set before its scripts run. */
LILYJS_API void lilyjs_set_main_kind(lilyjs *js, int kind);
LILYJS_API void *lilyjs_user(lilyjs *js);
/* The pages of a world: its own (0), and those of its iframes of the same origin (lilyjs.c). */
LILYJS_API int lilyjs_new_page(lilyjs *js, void *user, int realm);
LILYJS_API int lilyjs_enter_page(lilyjs *js, int page);
LILYJS_API void lilyjs_free_page(lilyjs *js, int page);

#ifdef __cplusplus
}
#endif

#endif
