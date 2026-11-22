/*
 * lilyjs: QuickJS (quickjs-ng) behind an ABI of UTF-8 strings, for LilyFrame's iframes. See lilyjs.h.
 * LilyFrame's licence (see LICENSE); QuickJS itself keeps its MIT licence.
 */
#include "lilyjs.h"
#include "quickjs.h"

#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#  define WIN32_LEAN_AND_MEAN
#  include <windows.h>
static uint64_t now_ms(void) { return GetTickCount64(); }
#else
#  include <time.h>
static uint64_t now_ms(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000u + (uint64_t)ts.tv_nsec / 1000000u;
}
#endif

struct lilyjs {
    JSRuntime *rt;
    JSContext *ctx;
    lilyjs_host host;
    void *user;
    JSValue result;      /* the current host call's result */
    int in_host;         /* host calls in progress */
    uint32_t budget;     /* milliseconds per entry point, 0 for none */
    uint64_t deadline;   /* when the current entry point runs out, 0 for never */
    int interrupted;
    int depth;           /* entry points in progress (a host call may call back in) */
    char *text;
    size_t text_length;
    char *error;
    size_t error_length;
};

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

static int interrupt_handler(JSContext *ctx, void *opaque)
{
    lilyjs *js = (lilyjs *)opaque;
    (void)ctx;
    if (js->deadline != 0 && now_ms() > js->deadline) {
        js->interrupted = 1;
        return 1;
    }
    return 0;
}

/* Entering from the host: the stack's top here, and the budget from now (the outermost entry only). */
static void enter(lilyjs *js)
{
    if (js->depth++ == 0) {
        JS_UpdateStackTop(js->rt);
        js->interrupted = 0;
        js->deadline = js->budget ? now_ms() + js->budget : 0;
    }
}

static void leave(lilyjs *js)
{
    if (--js->depth == 0)
        js->deadline = 0;
}

/* The pending exception as text: its message and, for an Error, its stack. */
static void take_exception(lilyjs *js)
{
    JSContext *ctx = js->ctx;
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
        js->error_length = at;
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
        const char *text = JS_ToCStringLen(js->ctx, &length, value);
        if (text == NULL) {
            JS_FreeValue(js->ctx, value);
            take_exception(js);
            return LILYJS_EXCEPTION;
        }
        set_buffer(&js->text, &js->text_length, text, length);
        JS_FreeCString(js->ctx, text);
    }
    JS_FreeValue(js->ctx, value);
    return LILYJS_OK;
}

static JSValue host_call(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)
{
    lilyjs *js = (lilyjs *)JS_GetContextOpaque(ctx);
    (void)this_val;
    if (argc < 1)
        return JS_ThrowTypeError(ctx, "__lily_host(op, arg): no operation");
    size_t op_length = 0, arg_length = 0;
    const char *op = JS_ToCStringLen(ctx, &op_length, argv[0]);
    if (op == NULL)
        return JS_EXCEPTION;
    const char *arg = NULL;
    if (argc > 1 && !JS_IsUndefined(argv[1]) && !JS_IsNull(argv[1])) {
        arg = JS_ToCStringLen(ctx, &arg_length, argv[1]);
        if (arg == NULL) {
            JS_FreeCString(ctx, op);
            return JS_EXCEPTION;
        }
    }
    JSValue saved = js->result;
    js->result = JS_UNDEFINED;
    js->in_host++;
    int status = js->host(js->user, js, op, op_length, arg ? arg : "", arg_length);
    js->in_host--;
    JSValue result = js->result;
    js->result = saved;
    JS_FreeCString(ctx, op);
    if (arg)
        JS_FreeCString(ctx, arg);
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
    JSValue value = JS_Eval(ctx, code, length, name ? name : "<script>", module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL);
    JS_FreeCString(ctx, code);
    if (name)
        JS_FreeCString(ctx, name);
    return value;
}

LILYJS_API int lilyjs_abi_version(void) { return LILYJS_ABI_VERSION; }

LILYJS_API const char *lilyjs_engine_version(void) { return JS_GetVersion(); }

LILYJS_API lilyjs *lilyjs_new(lilyjs_host host, void *user, size_t memory_limit, size_t stack_size)
{
    if (host == NULL)
        return NULL;
    lilyjs *js = (lilyjs *)calloc(1, sizeof(lilyjs));
    if (js == NULL)
        return NULL;
    js->host = host;
    js->user = user;
    js->result = JS_UNDEFINED;
    js->rt = JS_NewRuntime();
    if (js->rt == NULL) {
        free(js);
        return NULL;
    }
    if (memory_limit)
        JS_SetMemoryLimit(js->rt, memory_limit);
    if (stack_size)
        JS_SetMaxStackSize(js->rt, stack_size);
    JS_SetInterruptHandler(js->rt, interrupt_handler, js);
    js->ctx = JS_NewContext(js->rt);
    if (js->ctx == NULL) {
        JS_FreeRuntime(js->rt);
        free(js);
        return NULL;
    }
    JS_SetContextOpaque(js->ctx, js);
    JSValue global = JS_GetGlobalObject(js->ctx);
    JS_SetPropertyStr(js->ctx, global, "__lily_host", JS_NewCFunction(js->ctx, host_call, "__lily_host", 2));
    JS_SetPropertyStr(js->ctx, global, "__lily_eval", JS_NewCFunction(js->ctx, eval_call, "__lily_eval", 3));
    JS_FreeValue(js->ctx, global);
    return js;
}

LILYJS_API void lilyjs_free(lilyjs *js)
{
    if (js == NULL)
        return;
    JS_UpdateStackTop(js->rt);
    JS_FreeValue(js->ctx, js->result);
    JS_FreeContext(js->ctx);
    JS_FreeRuntime(js->rt);
    free(js->text);
    free(js->error);
    free(js);
}

LILYJS_API void lilyjs_set_budget(lilyjs *js, uint32_t milliseconds) { js->budget = milliseconds; }

LILYJS_API int lilyjs_eval(lilyjs *js, const char *code, size_t length, const char *filename, int module)
{
    enter(js);
    int flags = module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL;
    /* QuickJS reads its input up to a NUL byte past its length: the code is copied into a terminated buffer. */
    char *source = (char *)malloc(length + 1);
    if (source == NULL) {
        leave(js);
        set_buffer(&js->error, &js->error_length, "out of memory", 13);
        return LILYJS_EXCEPTION;
    }
    memcpy(source, code, length);
    source[length] = 0;
    JSValue value = JS_Eval(js->ctx, source, length, filename ? filename : "<script>", flags);
    free(source);
    int status;
    if (module && !JS_IsException(value) && JS_IsPromise(value)) {
        /* A module evaluates to a promise (top-level await): its jobs run now, its rejection is the error. */
        JSContext *ctx;
        while (JS_ExecutePendingJob(js->rt, &ctx) > 0) { }
        if (JS_PromiseState(js->ctx, value) == JS_PROMISE_REJECTED) {
            JS_Throw(js->ctx, JS_PromiseResult(js->ctx, value));
            JS_FreeValue(js->ctx, value);
            take_exception(js);
            status = js->interrupted ? LILYJS_INTERRUPTED : LILYJS_EXCEPTION;
        } else {
            JS_FreeValue(js->ctx, value);
            set_buffer(&js->text, &js->text_length, "", 0);
            status = LILYJS_OK;
        }
    } else {
        status = take_value(js, value);
    }
    leave(js);
    return status;
}

LILYJS_API int lilyjs_call(lilyjs *js, const char *name, const char *arg, size_t length)
{
    enter(js);
    JSValue global = JS_GetGlobalObject(js->ctx);
    JSValue function = JS_GetPropertyStr(js->ctx, global, name);
    int status;
    if (!JS_IsFunction(js->ctx, function)) {
        status = LILYJS_NO_FUNCTION;
        set_buffer(&js->text, &js->text_length, "", 0);
    } else {
        JSValue argument = JS_NewStringLen(js->ctx, arg ? arg : "", arg ? length : 0);
        JSValue value = JS_Call(js->ctx, function, global, 1, &argument);
        JS_FreeValue(js->ctx, argument);
        status = take_value(js, value);
    }
    JS_FreeValue(js->ctx, function);
    JS_FreeValue(js->ctx, global);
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
    JS_FreeValue(js->ctx, js->result);
    js->result = JS_NewStringLen(js->ctx, text ? text : "", text ? length : 0);
}

LILYJS_API size_t lilyjs_memory_used(lilyjs *js)
{
    JSMemoryUsage usage;
    JS_ComputeMemoryUsage(js->rt, &usage);
    return (size_t)usage.malloc_size;
}
