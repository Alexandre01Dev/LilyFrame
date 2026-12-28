/*
 * The native DOM's glue to QuickJS: the global __dom object whose functions turn their arguments into ids and UTF-8
 * slices, call the Rust side (src/dom/ffi.rs, lfdom_*), and turn the results back into values. No logic here; the
 * JavaScript surface (src/dom/*.js) is built on these.
 */
#include "quickjs.h"
#include "lilyjs.h"

#include <math.h>
#include <stdint.h>
#include <string.h>

typedef struct DomWorld DomWorld;

DomWorld *lilyjs_dom_of(JSContext *ctx);
uint32_t lilyjs_root_of(JSContext *ctx);
int lilyjs_past_budget(JSContext *ctx);

/* A native query that stopped at the scripts' budget (dom/selectors.rs): the script is interrupted, not answered. */
#define STOPPED_AT_BUDGET() \
    do { \
        if (lilyjs_past_budget(ctx)) \
            return JS_ThrowInternalError(ctx, "interrupted: the script ran past its time budget"); \
    } while (0)

#define LINK(name) uint32_t lfdom_##name(DomWorld *w, uint32_t id);
LINK(parent) LINK(first) LINK(last) LINK(prev) LINK(next) LINK(owner) LINK(kind) LINK(ns) LINK(root) LINK(index)
LINK(child_count) LINK(template_content) LINK(quirks) LINK(inert) LINK(inert_of) LINK(brings) LINK(name_key)
#undef LINK
uint32_t lfdom_main(DomWorld *w);
uint32_t lfdom_contains(DomWorld *w, uint32_t a, uint32_t b);
uint32_t lfdom_compare(DomWorld *w, uint32_t a, uint32_t b);
uint32_t lfdom_child_at(DomWorld *w, uint32_t id, uint32_t index);
const char *lfdom_string(DomWorld *w, uint32_t id, uint32_t which, size_t *length);
void lfdom_set_data(DomWorld *w, uint32_t id, const char *text, size_t n);
uint32_t lfdom_set_text_content(DomWorld *w, uint32_t id, const char *text, size_t n);
uint32_t lfdom_attr_count(DomWorld *w, uint32_t id);
const char *lfdom_attr_at(DomWorld *w, uint32_t id, uint32_t index, uint32_t which, size_t *length);
const char *lfdom_get_attr(DomWorld *w, uint32_t id, const char *name, size_t n, uint32_t *found, size_t *length);
const char *lfdom_get_attr_ns(DomWorld *w, uint32_t id, const char *ns, size_t nn, const char *local, size_t ln, uint32_t *found, size_t *length);
void lfdom_set_attr(DomWorld *w, uint32_t id, const char *name, size_t n, const char *value, size_t vn);
void lfdom_set_attr_ns(DomWorld *w, uint32_t id, const char *ns, size_t nn, const char *q, size_t qn, const char *value, size_t vn);
uint32_t lfdom_remove_attr(DomWorld *w, uint32_t id, const char *name, size_t n);
uint32_t lfdom_remove_attr_ns(DomWorld *w, uint32_t id, const char *ns, size_t nn, const char *local, size_t ln);
uint32_t lfdom_create_element(DomWorld *w, uint32_t doc, const char *ns, size_t nn, const char *q, size_t qn);
uint32_t lfdom_create_element_local(DomWorld *w, uint32_t doc, const char *ns, size_t nn, const char *l, size_t ln);
uint32_t lfdom_create_text(DomWorld *w, uint32_t doc, uint32_t kind, const char *text, size_t n, const char *target, size_t tn);
uint32_t lfdom_create_fragment(DomWorld *w, uint32_t doc);
uint32_t lfdom_create_document(DomWorld *w);
uint32_t lfdom_create_doctype(DomWorld *w, uint32_t doc, const char *name, size_t n, const char *pub, size_t pn, const char *sys, size_t sn);
void lfdom_insert(DomWorld *w, uint32_t parent, uint32_t node, uint32_t before);
void lfdom_remove(DomWorld *w, uint32_t node);
uint32_t lfdom_clone(DomWorld *w, uint32_t id, uint32_t deep, uint32_t owner);
uint32_t lfdom_adopt(DomWorld *w, uint32_t id, uint32_t doc);
uint32_t lfdom_parse_fragment(DomWorld *w, uint32_t context, uint32_t owner, const char *html, size_t n, uint32_t no_scripting);
uint32_t lfdom_parse_document(DomWorld *w, uint32_t doc, const char *html, size_t n, uint32_t no_scripting);
uint32_t lfdom_stream_open(DomWorld *w, uint32_t context, uint32_t parent, uint32_t reference, uint32_t no_scripting, uint32_t run_scripts, uint32_t shadow_roots);
const uint32_t *lfdom_stream_write(DomWorld *w, uint32_t handle, const char *chunk, size_t n, uint32_t last, size_t *length);
void lfdom_stream_free(DomWorld *w, uint32_t handle);
void lfdom_stream_no_shadow_hosts(DomWorld *w, uint32_t handle, const char *names, size_t n);
uint32_t lfdom_template_host(DomWorld *w, uint32_t fragment);
void lfdom_set_quirks(DomWorld *w, uint32_t doc, uint32_t mode);
void lfdom_set_host_id(DomWorld *w, uint32_t page, uint32_t id, double host);
double lfdom_host_id(DomWorld *w, uint32_t page, uint32_t id);
uint32_t lfdom_by_host_id(DomWorld *w, uint32_t page, double host);
void lfdom_set_recording(DomWorld *w, uint32_t on);
const char *lfdom_take_records(DomWorld *w, uint32_t page, size_t *length);
double lfdom_version(DomWorld *w);
uint32_t lfdom_waiting(DomWorld *w, uint32_t page);
double lfdom_moved(DomWorld *w, uint32_t elements);
uint32_t lfdom_field_name(DomWorld *w, const char *name, size_t n);
const char *lfdom_judge(DomWorld *w, const char *field, size_t n, size_t *length);
const char *lfdom_user_agent(DomWorld *w, size_t *length);
uint32_t lfdom_hold(DomWorld *w, uint32_t id);
void lfdom_unhold(DomWorld *w, uint32_t id);
uint32_t lfdom_promote(DomWorld *w, uint32_t id);
const uint32_t *lfdom_promoted(DomWorld *w, size_t *length);
const uint32_t *lfdom_held(DomWorld *w, size_t *length);
void lfdom_weak_wrappers(DomWorld *w, uint32_t on);
uint32_t lfdom_collect_advised(DomWorld *w);
void lfdom_keep(DomWorld *w, uint32_t id);
const uint32_t *lfdom_reclaim(DomWorld *w, size_t *length);
const uint32_t *lfdom_query(DomWorld *w, uint32_t root, const char *sel, size_t n, uint32_t all, uint32_t *error, size_t *length);
uint32_t lfdom_matches(DomWorld *w, uint32_t id, const char *sel, size_t n);
uint32_t lfdom_closest(DomWorld *w, uint32_t id, const char *sel, size_t n, uint32_t *error);
void lfdom_set_state(DomWorld *w, uint32_t id, uint32_t bits, uint32_t on);
void lfdom_set_html_document(DomWorld *w, uint32_t doc, uint32_t html);
void lfdom_set_shadow(DomWorld *w, uint32_t host, uint32_t root);
void lfdom_resend(DomWorld *w, uint32_t id);
void lfdom_adopt_sheets(DomWorld *w, uint32_t root, const uint32_t *sheets, size_t n);
void lfdom_set_sheet_text(DomWorld *w, uint32_t sheet, const char *text, size_t n);
const uint32_t *lfdom_elements(DomWorld *w, uint32_t root, uint32_t how, const char *arg, size_t n, size_t *length);
const uint8_t *lfdom_idb(DomWorld *w, int realm, uint32_t op, const uint8_t *data, size_t n, size_t *length);
int lilyjs_realm_kind_of(JSContext *ctx);
/* Web Crypto (src/crypto/mod.rs): a call for its world, its outputs, their wiping once copied. */
uint32_t lfcrypto_call(void *owner, const uint8_t *const *args, const size_t *lengths, size_t count, size_t *outputs);
const uint8_t *lfcrypto_output(size_t index, size_t *length);
void lfcrypto_done(void);
uint32_t lfcrypto_fill(uint8_t *bytes, size_t length);
/* A canvas's pixels as PNG or JPEG (src/image/mod.rs): 0 and the file in lfimage_output, else 1 and "Name:message". */
uint32_t lfimage_encode(uint32_t kind, const uint8_t *rgba, size_t length, uint32_t width, uint32_t height, double quality, uint32_t base64);
const uint8_t *lfimage_output(size_t *length);
void lfimage_done(void);
/* An image file's pixels for a canvas (src/image/mod.rs): its size as it shows, orientation and format (1, else 0);
 * its pixels as they show into out (1, else 0 and out untouched). */
uint32_t lfimage_info(const uint8_t *source, size_t length, uint32_t base64, uint32_t *out);
uint32_t lfimage_decode(const uint8_t *source, size_t length, uint32_t base64, uint8_t *out, size_t out_length);
/* An SVG image's (src/image/svg.rs): 1 and its width, height and ratio in out (three numbers, -1 for none), else 0; 1 and
 * the pixels of the area spec says in out, else 0. */
uint32_t lfimage_svg_info(const uint8_t *source, size_t length, uint32_t base64, double *out);
uint32_t lfimage_svg_draw(const uint8_t *source, size_t length, uint32_t base64, const double *spec, size_t spec_length, uint8_t *out,
                          size_t out_length);
int64_t lfcanvas_color(const uint8_t *text, size_t len);
uint32_t lfcanvas_fill(uint8_t *px, size_t px_len, uint32_t w, const double *path, size_t path_len, const double *spec, size_t spec_len,
                       const uint8_t *clip, size_t clip_len);
uint32_t lfcanvas_image(uint8_t *px, size_t px_len, uint32_t w, const uint8_t *src, size_t src_len, uint32_t sw, const double *spec, size_t spec_len,
                        const uint8_t *clip, size_t clip_len);
int64_t lfcanvas_text(const uint8_t *spec, size_t spec_len, uint32_t outline, double *out, size_t out_len);
uint32_t lfcrypto_output_kind(size_t index);
/* WebGL (src/webgl.rs over native/lilyframe-webgl): a call's arguments (tag 0 none, 1 the number num, 2 a view's
 * bytes ptr/len of kind `kind`, 3 a string's UTF-8 ptr/len), its answer encoded (webgl.rs: encode) and valid until
 * the world's next call; the Web IDL surface's script, NUL-terminated past its length (0 without the feature). */
typedef struct { int32_t tag, kind; double num; uint8_t *ptr; size_t len; } lfwebgl_arg;
const uint8_t *lfwebgl_call(DomWorld *w, const lfwebgl_arg *args, size_t n, size_t *length);
const uint8_t *lfwebgl_source(size_t *length);
const uint8_t *lfmedia_source(size_t *length); /* src/media.rs, ends with a NUL */

#define W lilyjs_dom_of(ctx)
/* The document of the page this realm is of (0: the world's own). */
#define PAGE lilyjs_root_of(ctx)

/* src/panics.rs: how many of the functions above panicked in this process, and whether one did under this call. */
extern volatile uint32_t lfjs_panics;
uint32_t lfjs_panicked(void);

/* A function's answer, unless one it called panicked (that one's answer is made of nothing): an error then, as V8's. */
static JSValue told(JSContext *ctx, JSValue answer)
{
    if (lfjs_panics == 0 || !lfjs_panicked())
        return answer;
    JS_FreeValue(ctx, answer);
    JSValue error = JS_NewError(ctx);
    JS_SetPropertyStr(ctx, error, "message", JS_NewString(ctx, "internal error"));
    return JS_Throw(ctx, error);
}

#define FN(name) \
    static JSValue in_##name(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv); \
    static JSValue js_##name(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) \
    { \
        return told(ctx, in_##name(ctx, this_val, argc, argv)); \
    } \
    static JSValue in_##name(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv)

static uint32_t u(JSContext *ctx, int argc, JSValueConst *argv, int i)
{
    uint32_t x = 0;
    if (i < argc)
        JS_ToUint32(ctx, &x, argv[i]);
    return x;
}

/* JS strings as UTF-8, a lone surrogate as U+FFFD (lilyjs.c: QuickJS keeps it as WTF-8, which Rust may not take). */
const char *lilyjs_to_utf8(JSContext *ctx, size_t *length, JSValueConst value, char **own);
void lilyjs_free_utf8(JSContext *ctx, const char *text, char *own);

/* A string argument as UTF-8 (an empty one when absent, null or undefined); `own` when it had to be made UTF-8. */
typedef struct { const char *p; size_t n; char *own; } str;
static int sarg(JSContext *ctx, int argc, JSValueConst *argv, int i, str *s)
{
    s->p = NULL;
    s->n = 0;
    s->own = NULL;
    if (i >= argc || JS_IsUndefined(argv[i]) || JS_IsNull(argv[i]))
        return 0;
    s->p = lilyjs_to_utf8(ctx, &s->n, argv[i], &s->own);
    return s->p == NULL ? -1 : 0;
}
static void sfree(JSContext *ctx, str *s)
{
    if (s->p)
        lilyjs_free_utf8(ctx, s->p, s->own);
}

#define LINKFN(name) FN(name) { (void)this_val; return JS_NewUint32(ctx, lfdom_##name(W, u(ctx, argc, argv, 0))); }
LINKFN(parent) LINKFN(first) LINKFN(last) LINKFN(prev) LINKFN(next) LINKFN(owner) LINKFN(kind) LINKFN(ns) LINKFN(root)
LINKFN(index) LINKFN(child_count) LINKFN(template_content) LINKFN(quirks) LINKFN(inert) LINKFN(inert_of) LINKFN(brings)
LINKFN(name_key)

FN(main) { (void)this_val; (void)argc; (void)argv; uint32_t page = PAGE; return JS_NewUint32(ctx, page ? page : lfdom_main(W)); }
FN(contains) { (void)this_val; return JS_NewBool(ctx, lfdom_contains(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1))); }
FN(compare) { (void)this_val; return JS_NewUint32(ctx, lfdom_compare(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1))); }
FN(child_at) { (void)this_val; return JS_NewUint32(ctx, lfdom_child_at(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1))); }

FN(string)
{
    (void)this_val;
    size_t n = 0;
    uint32_t which = u(ctx, argc, argv, 1);
    const char *p = lfdom_string(W, u(ctx, argc, argv, 0), which, &n);
    /* A tree's text and serialisations walk it: stopped at the budget (dom/mod.rs, out_of_budget). */
    if (which >= 4 && which <= 6)
        STOPPED_AT_BUDGET();
    return JS_NewStringLen(ctx, p, n);
}

FN(set_data)
{
    (void)this_val;
    str s;
    if (sarg(ctx, argc, argv, 1, &s))
        return JS_EXCEPTION;
    lfdom_set_data(W, u(ctx, argc, argv, 0), s.p, s.n);
    sfree(ctx, &s);
    return JS_UNDEFINED;
}

FN(sheet_text)
{
    (void)this_val;
    str s;
    if (sarg(ctx, argc, argv, 1, &s))
        return JS_EXCEPTION;
    lfdom_set_sheet_text(W, u(ctx, argc, argv, 0), s.p, s.n);
    sfree(ctx, &s);
    return JS_UNDEFINED;
}

FN(set_text_content)
{
    (void)this_val;
    str s;
    if (sarg(ctx, argc, argv, 1, &s))
        return JS_EXCEPTION;
    uint32_t t = lfdom_set_text_content(W, u(ctx, argc, argv, 0), s.p, s.n);
    sfree(ctx, &s);
    return JS_NewUint32(ctx, t);
}

FN(attr_count) { (void)this_val; return JS_NewUint32(ctx, lfdom_attr_count(W, u(ctx, argc, argv, 0))); }

FN(attr_at)
{
    (void)this_val;
    size_t n = 0;
    const char *p = lfdom_attr_at(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), u(ctx, argc, argv, 2), &n);
    return JS_NewStringLen(ctx, p, n);
}

FN(get_attr)
{
    (void)this_val;
    str name;
    if (sarg(ctx, argc, argv, 1, &name))
        return JS_EXCEPTION;
    uint32_t found = 0;
    size_t n = 0;
    const char *p = lfdom_get_attr(W, u(ctx, argc, argv, 0), name.p, name.n, &found, &n);
    sfree(ctx, &name);
    return found ? JS_NewStringLen(ctx, p, n) : JS_NULL;
}

FN(get_attr_ns)
{
    (void)this_val;
    str ns, local;
    if (sarg(ctx, argc, argv, 1, &ns))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &local)) {
        sfree(ctx, &ns);
        return JS_EXCEPTION;
    }
    uint32_t found = 0;
    size_t n = 0;
    const char *p = lfdom_get_attr_ns(W, u(ctx, argc, argv, 0), ns.p, ns.n, local.p, local.n, &found, &n);
    sfree(ctx, &ns);
    sfree(ctx, &local);
    return found ? JS_NewStringLen(ctx, p, n) : JS_NULL;
}

FN(set_attr)
{
    (void)this_val;
    str name, value;
    if (sarg(ctx, argc, argv, 1, &name))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &value)) {
        sfree(ctx, &name);
        return JS_EXCEPTION;
    }
    lfdom_set_attr(W, u(ctx, argc, argv, 0), name.p, name.n, value.p, value.n);
    sfree(ctx, &name);
    sfree(ctx, &value);
    return JS_UNDEFINED;
}

FN(set_attr_ns)
{
    (void)this_val;
    str ns, q, value;
    if (sarg(ctx, argc, argv, 1, &ns))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &q)) {
        sfree(ctx, &ns);
        return JS_EXCEPTION;
    }
    if (sarg(ctx, argc, argv, 3, &value)) {
        sfree(ctx, &ns);
        sfree(ctx, &q);
        return JS_EXCEPTION;
    }
    lfdom_set_attr_ns(W, u(ctx, argc, argv, 0), ns.p, ns.n, q.p, q.n, value.p, value.n);
    sfree(ctx, &ns);
    sfree(ctx, &q);
    sfree(ctx, &value);
    return JS_UNDEFINED;
}

FN(remove_attr)
{
    (void)this_val;
    str name;
    if (sarg(ctx, argc, argv, 1, &name))
        return JS_EXCEPTION;
    uint32_t r = lfdom_remove_attr(W, u(ctx, argc, argv, 0), name.p, name.n);
    sfree(ctx, &name);
    return JS_NewBool(ctx, r);
}

FN(remove_attr_ns)
{
    (void)this_val;
    str ns, local;
    if (sarg(ctx, argc, argv, 1, &ns))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &local)) {
        sfree(ctx, &ns);
        return JS_EXCEPTION;
    }
    uint32_t r = lfdom_remove_attr_ns(W, u(ctx, argc, argv, 0), ns.p, ns.n, local.p, local.n);
    sfree(ctx, &ns);
    sfree(ctx, &local);
    return JS_NewBool(ctx, r);
}

FN(create_element)
{
    (void)this_val;
    str ns, q;
    if (sarg(ctx, argc, argv, 1, &ns))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &q)) {
        sfree(ctx, &ns);
        return JS_EXCEPTION;
    }
    /* A fourth argument, true: the name is a local name as it is (createElement), not a qualified name. */
    int local = argc > 3 && JS_ToBool(ctx, argv[3]) > 0;
    uint32_t id = local ? lfdom_create_element_local(W, u(ctx, argc, argv, 0), ns.p, ns.n, q.p, q.n)
                        : lfdom_create_element(W, u(ctx, argc, argv, 0), ns.p, ns.n, q.p, q.n);
    sfree(ctx, &ns);
    sfree(ctx, &q);
    return JS_NewUint32(ctx, id);
}

FN(create_text)
{
    (void)this_val;
    str text, target;
    if (sarg(ctx, argc, argv, 2, &text))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 3, &target)) {
        sfree(ctx, &text);
        return JS_EXCEPTION;
    }
    uint32_t id = lfdom_create_text(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), text.p, text.n, target.p, target.n);
    sfree(ctx, &text);
    sfree(ctx, &target);
    return JS_NewUint32(ctx, id);
}

FN(create_fragment) { (void)this_val; return JS_NewUint32(ctx, lfdom_create_fragment(W, u(ctx, argc, argv, 0))); }
FN(create_document) { (void)this_val; (void)argc; (void)argv; return JS_NewUint32(ctx, lfdom_create_document(W)); }

FN(create_doctype)
{
    (void)this_val;
    str name, pub, sys;
    if (sarg(ctx, argc, argv, 1, &name))
        return JS_EXCEPTION;
    if (sarg(ctx, argc, argv, 2, &pub)) {
        sfree(ctx, &name);
        return JS_EXCEPTION;
    }
    if (sarg(ctx, argc, argv, 3, &sys)) {
        sfree(ctx, &name);
        sfree(ctx, &pub);
        return JS_EXCEPTION;
    }
    uint32_t id = lfdom_create_doctype(W, u(ctx, argc, argv, 0), name.p, name.n, pub.p, pub.n, sys.p, sys.n);
    sfree(ctx, &name);
    sfree(ctx, &pub);
    sfree(ctx, &sys);
    return JS_NewUint32(ctx, id);
}

FN(insert) { (void)this_val; lfdom_insert(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), u(ctx, argc, argv, 2)); return JS_UNDEFINED; }
FN(remove) { (void)this_val; lfdom_remove(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }
FN(clone)
{
    (void)this_val;
    uint32_t copy = lfdom_clone(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), u(ctx, argc, argv, 2));
    STOPPED_AT_BUDGET();
    return JS_NewUint32(ctx, copy);
}
FN(adopt) { (void)this_val; return JS_NewUint32(ctx, lfdom_adopt(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1))); }

FN(parse_fragment)
{
    (void)this_val;
    str html;
    if (sarg(ctx, argc, argv, 2, &html))
        return JS_EXCEPTION;
    uint32_t id = lfdom_parse_fragment(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), html.p, html.n, u(ctx, argc, argv, 3));
    sfree(ctx, &html);
    STOPPED_AT_BUDGET();
    return JS_NewUint32(ctx, id);
}

FN(stream_open)
{
    (void)this_val;
    return JS_NewUint32(ctx, lfdom_stream_open(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), u(ctx, argc, argv, 2), u(ctx, argc, argv, 3), u(ctx, argc, argv, 4), u(ctx, argc, argv, 5)));
}

/* A chunk for a streaming parse: [log..., status, script]. */
FN(stream_write)
{
    (void)this_val;
    str chunk;
    if (sarg(ctx, argc, argv, 1, &chunk))
        return JS_EXCEPTION;
    size_t n = 0;
    const uint32_t *out = lfdom_stream_write(W, u(ctx, argc, argv, 0), chunk.p, chunk.n, u(ctx, argc, argv, 2), &n);
    sfree(ctx, &chunk);
    /* A parse the budget stopped (status 4) is not answered as wanting more input: the script is interrupted. */
    STOPPED_AT_BUDGET();
    JSValue array = JS_NewArray(ctx);
    for (size_t i = 0; i < n; i++)
        JS_SetPropertyUint32(ctx, array, (uint32_t)i, JS_NewUint32(ctx, out[i]));
    return array;
}

FN(stream_no_shadow_hosts)
{
    (void)this_val;
    str names;
    if (sarg(ctx, argc, argv, 1, &names))
        return JS_EXCEPTION;
    lfdom_stream_no_shadow_hosts(W, u(ctx, argc, argv, 0), names.p, names.n);
    sfree(ctx, &names);
    return JS_UNDEFINED;
}

FN(stream_free) { (void)this_val; lfdom_stream_free(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }
FN(template_host) { (void)this_val; return JS_NewUint32(ctx, lfdom_template_host(W, u(ctx, argc, argv, 0))); }

FN(parse_document)
{
    (void)this_val;
    str html;
    if (sarg(ctx, argc, argv, 1, &html))
        return JS_EXCEPTION;
    uint32_t q = lfdom_parse_document(W, u(ctx, argc, argv, 0), html.p, html.n, u(ctx, argc, argv, 2));
    sfree(ctx, &html);
    STOPPED_AT_BUDGET();
    return JS_NewUint32(ctx, q);
}

FN(set_quirks) { (void)this_val; lfdom_set_quirks(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1)); return JS_UNDEFINED; }

FN(set_host_id)
{
    (void)this_val;
    double h = 0;
    if (argc > 1)
        JS_ToFloat64(ctx, &h, argv[1]);
    lfdom_set_host_id(W, PAGE, u(ctx, argc, argv, 0), h);
    return JS_UNDEFINED;
}

FN(host_id) { (void)this_val; return JS_NewFloat64(ctx, lfdom_host_id(W, PAGE, u(ctx, argc, argv, 0))); }

FN(by_host_id)
{
    (void)this_val;
    double h = 0;
    if (argc > 0)
        JS_ToFloat64(ctx, &h, argv[0]);
    return JS_NewUint32(ctx, lfdom_by_host_id(W, PAGE, h));
}

FN(set_recording) { (void)this_val; lfdom_set_recording(W, argc > 0 && JS_ToBool(ctx, argv[0])); return JS_UNDEFINED; }

FN(take_records)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const char *p = lfdom_take_records(W, PAGE, &n);
    return JS_NewStringLen(ctx, p, n);
}

FN(waiting) { (void)this_val; (void)argc; (void)argv; return JS_NewBool(ctx, lfdom_waiting(W, PAGE) != 0); }
FN(version) { (void)this_val; (void)argc; (void)argv; return JS_NewFloat64(ctx, lfdom_version(W)); }
FN(field_name)
{
    (void)this_val;
    str name;
    if (sarg(ctx, argc, argv, 0, &name))
        return JS_EXCEPTION;
    uint32_t r = lfdom_field_name(W, name.p, name.n);
    sfree(ctx, &name);
    return JS_NewBool(ctx, r);
}

/* What is wrong with a field, from what 03-html.js says of it (src/fields.rs). */
FN(judge)
{
    (void)this_val;
    str field;
    if (sarg(ctx, argc, argv, 0, &field))
        return JS_EXCEPTION;
    size_t n = 0;
    const char *p = lfdom_judge(W, field.p, field.n, &n);
    sfree(ctx, &field);
    return JS_NewStringLen(ctx, p, n);
}

FN(moved) { (void)this_val; return JS_NewFloat64(ctx, lfdom_moved(W, u(ctx, argc, argv, 0))); }

/* The user's own user agent (LILYFRAME_USER_AGENT), or undefined: lfdom_user_agent. */
FN(user_agent)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const char *p = lfdom_user_agent(W, &n);
    return p ? JS_NewStringLen(ctx, p, n) : JS_UNDEFINED;
}

/* A wrapper was made for the node: the root of its WEAK subtree, or 0 (src/dom/mod.rs, Dom::hold). */
FN(hold) { (void)this_val; return JS_NewUint32(ctx, lfdom_hold(W, u(ctx, argc, argv, 0))); }
/* The node's wrapper was collected (Dom::unhold). */
FN(unhold) { (void)this_val; lfdom_unhold(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }
/* The node's WEAK subtree made strong again: its root, or 0 (Dom::promote). */
FN(promote) { (void)this_val; return JS_NewUint32(ctx, lfdom_promote(W, u(ctx, argc, argv, 0))); }
/* Wrappers of subtrees out of every document held weakly from now on (Dom::weak_wrappers). */
FN(weak_wrappers) { (void)this_val; lfdom_weak_wrappers(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }
/* A collection, when enough nodes wait for their wrappers to be collected (Dom::take_collect_advice): 1 if it ran. The
   wrappers it finds collected are named by the registry's jobs, after this call. */
FN(collect)
{
    (void)this_val; (void)argc; (void)argv;
    if (!lfdom_collect_advised(W))
        return JS_NewUint32(ctx, 0);
    JS_RunGC(JS_GetRuntime(ctx));
    return JS_NewUint32(ctx, 1);
}
/* A node kept by raw id for now: the next reclaim keeps its subtree, that time only. */
FN(keep) { (void)this_val; lfdom_keep(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }

static JSValue id_array(JSContext *ctx, const uint32_t *ids, size_t n)
{
    JSValue array = JS_NewArray(ctx);
    for (size_t i = 0; i < n; i++)
        JS_SetPropertyUint32(ctx, array, (uint32_t)i, JS_NewUint32(ctx, ids[i]));
    return array;
}

/* The nodes nothing reaches any more, freed: their ids (src/dom/mod.rs, Dom::reclaim). */
FN(reclaim)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const uint32_t *ids = lfdom_reclaim(W, &n);
    return id_array(ctx, ids, n);
}

/* What the last reclaim found of the subtrees kept by their held nodes: [root, how, count, ids...]* (Dom::held_report). */
FN(held)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const uint32_t *ids = lfdom_held(W, &n);
    return id_array(ctx, ids, n);
}

/* The roots of the WEAK subtrees made strong again since the last call (Dom::take_promoted). */
FN(promoted)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const uint32_t *ids = lfdom_promoted(W, &n);
    return id_array(ctx, ids, n);
}

FN(elements)
{
    (void)this_val;
    str arg;
    if (sarg(ctx, argc, argv, 2, &arg))
        return JS_EXCEPTION;
    size_t n = 0;
    const uint32_t *ids = lfdom_elements(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), arg.p, arg.n, &n);
    sfree(ctx, &arg);
    STOPPED_AT_BUDGET();
    JSValue array = JS_NewArray(ctx);
    for (size_t i = 0; i < n; i++)
        JS_SetPropertyUint32(ctx, array, (uint32_t)i, JS_NewUint32(ctx, ids[i]));
    return array;
}

/* A selector error: a SyntaxError DOMException is thrown by the surface when this returns null. */
FN(query)
{
    (void)this_val;
    str sel;
    if (sarg(ctx, argc, argv, 1, &sel))
        return JS_EXCEPTION;
    uint32_t error = 0;
    size_t n = 0;
    const uint32_t *ids = lfdom_query(W, u(ctx, argc, argv, 0), sel.p, sel.n, argc > 2 && JS_ToBool(ctx, argv[2]), &error, &n);
    sfree(ctx, &sel);
    STOPPED_AT_BUDGET();
    if (error)
        return JS_NULL;
    JSValue array = JS_NewArray(ctx);
    for (size_t i = 0; i < n; i++)
        JS_SetPropertyUint32(ctx, array, (uint32_t)i, JS_NewUint32(ctx, ids[i]));
    return array;
}

FN(matches)
{
    (void)this_val;
    str sel;
    if (sarg(ctx, argc, argv, 1, &sel))
        return JS_EXCEPTION;
    uint32_t r = lfdom_matches(W, u(ctx, argc, argv, 0), sel.p, sel.n);
    sfree(ctx, &sel);
    STOPPED_AT_BUDGET();
    return r == 2 ? JS_NULL : JS_NewBool(ctx, r);
}

FN(closest)
{
    (void)this_val;
    str sel;
    if (sarg(ctx, argc, argv, 1, &sel))
        return JS_EXCEPTION;
    uint32_t error = 0;
    uint32_t id = lfdom_closest(W, u(ctx, argc, argv, 0), sel.p, sel.n, &error);
    sfree(ctx, &sel);
    STOPPED_AT_BUDGET();
    return error ? JS_NULL : JS_NewUint32(ctx, id);
}

FN(set_state) { (void)this_val; lfdom_set_state(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1), argc > 2 && JS_ToBool(ctx, argv[2])); return JS_UNDEFINED; }
FN(set_html_document) { (void)this_val; lfdom_set_html_document(W, u(ctx, argc, argv, 0), argc > 1 && JS_ToBool(ctx, argv[1])); return JS_UNDEFINED; }
FN(set_shadow) { (void)this_val; lfdom_set_shadow(W, u(ctx, argc, argv, 0), u(ctx, argc, argv, 1)); return JS_UNDEFINED; }
FN(resend) { (void)this_val; lfdom_resend(W, u(ctx, argc, argv, 0)); return JS_UNDEFINED; }
/* adoptSheets(root, ...numbers) */
FN(adopt_sheets)
{
    (void)this_val;
    uint32_t few[16], *sheets = few;
    size_t n = argc > 1 ? (size_t)argc - 1 : 0;
    if (n > sizeof few / sizeof *few) {
        sheets = js_malloc(ctx, n * sizeof *sheets);
        if (!sheets) return JS_EXCEPTION;
    }
    for (size_t i = 0; i < n; i++) sheets[i] = u(ctx, argc, argv, (int)i + 1);
    lfdom_adopt_sheets(W, u(ctx, argc, argv, 0), sheets, n);
    if (sheets != few) js_free(ctx, sheets);
    return JS_UNDEFINED;
}

/* IndexedDB (src/idb): idb(op, ArrayBuffer) -> ArrayBuffer, the request's and the response's bytes. */
FN(idb)
{
    (void)this_val;
    size_t n = 0;
    uint8_t *data = NULL;
    if (argc > 1) {
        data = JS_GetArrayBuffer(ctx, &n, argv[1]);
        if (data == NULL)
            return JS_EXCEPTION;
    }
    size_t length = 0;
    /* (the realm the call comes from: an iframe's or a worker's gets no storage, src/idb) */
    const uint8_t *out = lfdom_idb(W, lilyjs_realm_kind_of(ctx), u(ctx, argc, argv, 0), data, n, &length);
    return JS_NewArrayBufferCopy(ctx, out, length);
}

/*
 * __dom.crypto(op, ...args): Web Crypto's native side for the world (its keys are the world's). An argument is a
 * string (its UTF-8) or a typed array (its bytes, read in place from its internal slots); the result is an array of
 * the outputs (an ArrayBuffer each, or a string for a text: a key's description, a JWK, a UUID), or the string
 * "Name:message" of the DOMException to throw. The array is made
 * with own properties (no setter of Array.prototype runs), and every output is copied before lfcrypto_done wipes
 * them, so nothing of the page runs in between (no call can come back in meanwhile).
 *
 * "fill" (getRandomValues): the typed array's own memory filled by the system's CSPRNG: its type, offset and length as
 * the surface read them with the intrinsic getters (taken at start-up), checked against its internal slots and its
 * buffer as it is now; undefined, or "Name:message".
 */
static JSValue crypto_fill(JSContext *ctx, int argc, JSValueConst *argv)
{
    if (argc < 5 || !JS_IsString(argv[2]) || !JS_IsNumber(argv[3]) || !JS_IsNumber(argv[4]))
        return JS_ThrowTypeError(ctx, "crypto: fill takes a typed array, its type, its offset and its length");
    /* Its type first: the one the surface read with the intrinsic tag getter (checked below against the element size
     * of the internal slots). */
    static const struct { const char *name; size_t size; } types[] = {
        {"Int8Array", 1}, {"Uint8Array", 1}, {"Uint8ClampedArray", 1}, {"Int16Array", 2}, {"Uint16Array", 2},
        {"Int32Array", 4}, {"Uint32Array", 4}, {"BigInt64Array", 8}, {"BigUint64Array", 8},
    };
    size_t want = 0;
    str tag;
    if (sarg(ctx, argc, argv, 2, &tag))
        return JS_EXCEPTION;
    for (size_t i = 0; i < sizeof types / sizeof types[0]; i++)
        if (tag.p && tag.n == strlen(types[i].name) && memcmp(tag.p, types[i].name, tag.n) == 0)
            want = types[i].size;
    sfree(ctx, &tag);
    /* Its byte offset and length as the intrinsic getters read them (a view that tracks a resizable buffer's length:
     * its internal length is not kept up to date by either QuickJS when the buffer is resized). */
    double offset_given = 0, length_given = 0;
    if (JS_ToFloat64(ctx, &offset_given, argv[3]) || JS_ToFloat64(ctx, &length_given, argv[4]))
        return JS_EXCEPTION;
    if (want == 0)
        return JS_NewString(ctx, "TypeMismatchError:The array is not an integer typed array.");
    /* Nothing to fill (empty, or out of bounds after a shrink, which QuickJS-ng's JS_GetTypedArrayBuffer refuses): as a
     * browser, no error. */
    if (length_given == 0)
        return JS_UNDEFINED;
    size_t offset = 0, internal_length = 0, per = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, argv[1], &offset, &internal_length, &per);
    if (JS_IsException(buffer))
        return JS_EXCEPTION;
    uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (p == NULL && JS_HasException(ctx))
        return JS_EXCEPTION; /* detached: its TypeError */
#ifndef LILYJS_BELLARD
    int type = JS_GetTypedArrayType(argv[1]);
    if (type < 0 || type == JS_TYPED_ARRAY_FLOAT16 || type == JS_TYPED_ARRAY_FLOAT32 || type == JS_TYPED_ARRAY_FLOAT64)
        return JS_NewString(ctx, "TypeMismatchError:The array is not an integer typed array.");
#endif
    if (want == 0 || want != per)
        return JS_NewString(ctx, "TypeMismatchError:The array is not an integer typed array.");
    if (!(length_given >= 0) || !(offset_given >= 0) || length_given > (double)SIZE_MAX || offset_given > (double)SIZE_MAX)
        return JS_NewString(ctx, "OperationError:The array's length is not its buffer's.");
    size_t length = (size_t)length_given;
    if ((double)length != length_given)
        return JS_NewString(ctx, "OperationError:The array's length is not its buffer's.");
    /* The given offset is the internal slot's, the length a whole number of elements within the buffer as it is now;
     * the quota then applies to that length. */
    if ((double)offset != offset_given || p == NULL || length % per != 0 || offset > size || length > size - offset)
        return JS_NewString(ctx, "OperationError:The array's length is not its buffer's.");
    if (lfcrypto_fill(p + offset, length) == 0)
        return JS_UNDEFINED;
    size_t n = 0;
    const uint8_t *message = lfcrypto_output(0, &n);
    JSValue failed = JS_NewStringLen(ctx, (const char *)message, n);
    lfcrypto_done();
    return failed;
}

FN(crypto)
{
    (void)this_val;
    enum { MAX_ARGS = 8, MAX_OUTPUTS = 8 };
    const uint8_t *ptrs[MAX_ARGS];
    size_t lengths[MAX_ARGS];
    const char *strings[MAX_ARGS];
    int n = argc < MAX_ARGS ? argc : MAX_ARGS;
    int i;
    if (argc >= 1 && JS_IsString(argv[0])) {
        size_t opn = 0;
        const char *op = JS_ToCStringLen(ctx, &opn, argv[0]);
        if (op == NULL)
            return JS_EXCEPTION;
        int fill = opn == 4 && memcmp(op, "fill", 4) == 0;
        JS_FreeCString(ctx, op);
        if (fill)
            return crypto_fill(ctx, argc, argv);
    }
    for (i = 0; i < n; i++) {
        ptrs[i] = NULL;
        lengths[i] = 0;
        strings[i] = NULL;
    }
    for (i = 0; i < n; i++) {
        JSValueConst v = argv[i];
        if (JS_IsUndefined(v) || JS_IsNull(v))
            continue;
        if (JS_IsObject(v)) {
            size_t offset = 0, length = 0, per = 0, size = 0;
            JSValue buffer = JS_GetTypedArrayBuffer(ctx, v, &offset, &length, &per);
            if (JS_IsException(buffer))
                goto fail;
            uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
            JS_FreeValue(ctx, buffer);
            if (p == NULL || offset > size || length > size - offset) {
                /* detached: no bytes (a pending exception is dropped) */
                JS_FreeValue(ctx, JS_GetException(ctx));
                continue;
            }
            ptrs[i] = p + offset;
            lengths[i] = length;
        } else if (JS_IsString(v) || JS_IsNumber(v) || JS_IsBool(v)) {
            /* (a primitive: converting it runs nothing of the page) */
            strings[i] = JS_ToCStringLen(ctx, &lengths[i], v);
            if (strings[i] == NULL)
                goto fail;
            ptrs[i] = (const uint8_t *)strings[i];
        } else {
            JS_ThrowTypeError(ctx, "crypto: an argument is neither a string nor a typed array");
            goto fail;
        }
    }
    size_t outputs = 0;
    uint32_t status = lfcrypto_call(JS_GetContextOpaque(ctx), ptrs, lengths, (size_t)n, &outputs);
    for (i = 0; i < n; i++)
        if (strings[i])
            JS_FreeCString(ctx, strings[i]);
    if (status != 0) {
        size_t length = 0;
        const uint8_t *p = lfcrypto_output(0, &length);
        JSValue failed = JS_NewStringLen(ctx, (const char *)p, length);
        lfcrypto_done();
        return failed;
    }
    /* Every output copied first, then the outputs wiped: nothing of the page has run yet. */
    JSValue values[MAX_OUTPUTS];
    size_t made = 0;
    int ok = outputs <= MAX_OUTPUTS;
    for (size_t k = 0; ok && k < outputs; k++) {
        size_t length = 0;
        const uint8_t *p = lfcrypto_output(k, &length);
        values[k] = lfcrypto_output_kind(k) ? JS_NewStringLen(ctx, (const char *)p, length) : JS_NewArrayBufferCopy(ctx, p, length);
        if (JS_IsException(values[k]))
            ok = 0;
        else
            made++;
    }
    lfcrypto_done();
    JSValue result = ok ? JS_NewArray(ctx) : JS_EXCEPTION;
    if (JS_IsException(result))
        ok = 0;
    for (size_t k = 0; k < made; k++) {
        if (ok) {
            /* (an own property: JS_DefinePropertyValueUint32 takes the value, even when it fails) */
            if (JS_DefinePropertyValueUint32(ctx, result, (uint32_t)k, values[k], JS_PROP_C_W_E) < 0)
                ok = 0;
        } else {
            JS_FreeValue(ctx, values[k]);
        }
    }
    if (!ok) {
        JS_FreeValue(ctx, result);
        if (outputs > MAX_OUTPUTS)
            return JS_NewString(ctx, "OperationError:Too many outputs.");
        return JS_EXCEPTION;
    }
    return result;
fail:
    for (i = 0; i < n; i++)
        if (strings[i])
            JS_FreeCString(ctx, strings[i]);
    return JS_EXCEPTION;
}

/*
 * __dom.image(kind, pixels, width, height, quality, base64): a canvas's bitmap as an image file (src/image): kind 0 PNG,
 * 1 JPEG; the pixels a typed array, read in place from its internal slots (nothing of the page runs meanwhile). The
 * result is [the file as an ArrayBuffer] or, with base64, [its base64]; or the string "Name:message" of the
 * DOMException to throw. The native side checks that the pixels are width * height * 4 bytes.
 */
FN(image)
{
    (void)this_val;
    if (argc < 6)
        return JS_ThrowTypeError(ctx, "image: kind, pixels, width, height, quality, base64");
    uint32_t kind = u(ctx, argc, argv, 0), width = u(ctx, argc, argv, 2), height = u(ctx, argc, argv, 3);
    double quality = 0;
    if (JS_ToFloat64(ctx, &quality, argv[4]))
        return JS_EXCEPTION;
    int in_base64 = JS_ToBool(ctx, argv[5]);
    size_t offset = 0, length = 0, per = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, argv[1], &offset, &length, &per);
    if (JS_IsException(buffer))
        return JS_EXCEPTION;
    uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (p == NULL && JS_HasException(ctx))
        return JS_EXCEPTION; /* detached: its TypeError */
    if ((p == NULL && length != 0) || offset > size || length > size - offset)
        return JS_NewString(ctx, "InvalidStateError:The pixels' length is not their buffer's.");
    uint32_t status = lfimage_encode(kind, p == NULL ? NULL : p + offset, length, width, height, quality, (uint32_t)in_base64);
    size_t n = 0;
    const uint8_t *out = lfimage_output(&n);
    JSValue result;
    if (status != 0) {
        result = JS_NewStringLen(ctx, (const char *)out, n);
    } else {
        JSValue file = in_base64 ? JS_NewStringLen(ctx, (const char *)out, n) : JS_NewArrayBufferCopy(ctx, out, n);
        if (JS_IsException(file)) {
            lfimage_done();
            return JS_EXCEPTION;
        }
        result = JS_NewArray(ctx);
        if (JS_IsException(result)) {
            JS_FreeValue(ctx, file);
        } else if (JS_DefinePropertyValueUint32(ctx, result, 0, file, JS_PROP_C_W_E) < 0) {
            JS_FreeValue(ctx, result);
            result = JS_EXCEPTION;
        }
    }
    lfimage_done();
    return result;
}

/*
 * An image file as imageInfo and imageDecode take it: a typed array's bytes, read in place, or a string's (its base64;
 * text set, to free). 0 and the bytes, or -1 for neither (nothing to free, no exception left pending).
 */
typedef struct {
    const uint8_t *p;
    size_t n;
    const char *text;
} image_source;

static int image_source_of(JSContext *ctx, JSValueConst v, image_source *s)
{
    s->p = NULL;
    s->n = 0;
    s->text = NULL;
    if (JS_IsString(v)) {
        size_t n = 0;
        const char *t = JS_ToCStringLen(ctx, &n, v);
        if (t == NULL) {
            JS_FreeValue(ctx, JS_GetException(ctx));
            return -1;
        }
        s->text = t;
        s->p = (const uint8_t *)t;
        s->n = n;
        return 0;
    }
    if (!JS_IsObject(v))
        return -1;
    size_t offset = 0, length = 0, per = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, v, &offset, &length, &per);
    if (JS_IsException(buffer)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return -1;
    }
    uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (p == NULL) {
        JS_FreeValue(ctx, JS_GetException(ctx)); /* detached */
        return length == 0 ? 0 : -1;
    }
    if (offset > size || length > size - offset)
        return -1;
    s->p = p + offset;
    s->n = length;
    return 0;
}

/*
 * __dom.imageInfo(source): an image file's [width, height as it shows, orientation, format] (src/image: info), or null
 * for what is no image file of a format the bridge decodes. source: a typed array of its bytes, or a string of base64.
 */
FN(imageInfo)
{
    (void)this_val;
    image_source s;
    if (argc < 1 || image_source_of(ctx, argv[0], &s) != 0)
        return JS_NULL;
    uint32_t found[4] = {0, 0, 0, 0};
    uint32_t ok = lfimage_info(s.p, s.n, s.text != NULL, found);
    if (s.text != NULL)
        JS_FreeCString(ctx, s.text);
    if (!ok)
        return JS_NULL;
    JSValue result = JS_NewArray(ctx);
    if (JS_IsException(result))
        return result;
    for (uint32_t i = 0; i < 4; i++) {
        if (JS_DefinePropertyValueUint32(ctx, result, i, JS_NewUint32(ctx, found[i]), JS_PROP_C_W_E) < 0) {
            JS_FreeValue(ctx, result);
            return JS_EXCEPTION;
        }
    }
    return result;
}

/*
 * __dom.imageDecode(source, out): the image's pixels as they show into out, a Uint8ClampedArray the surface made of
 * their size (src/image: decode_into); true, or false with out as it was (not decoded, or out no array of bytes, or
 * over the source's bytes).
 */
FN(imageDecode)
{
    (void)this_val;
    if (argc < 2 || !JS_IsObject(argv[1]))
        return JS_FALSE;
#ifndef LILYJS_BELLARD
    int type = JS_GetTypedArrayType(argv[1]);
    if (type != JS_TYPED_ARRAY_UINT8C && type != JS_TYPED_ARRAY_UINT8)
        return JS_FALSE;
#endif
    size_t offset = 0, length = 0, per = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, argv[1], &offset, &length, &per);
    if (JS_IsException(buffer)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return JS_FALSE;
    }
    uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (p == NULL) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return JS_FALSE;
    }
    if (per != 1 || offset > size || length > size - offset)
        return JS_FALSE;
    uint8_t *out = p + offset;
    image_source s;
    if (image_source_of(ctx, argv[0], &s) != 0)
        return JS_FALSE;
    uint32_t ok = 0;
    uintptr_t s0 = (uintptr_t)s.p, o0 = (uintptr_t)out;
    if (length == 0 || s.n == 0 || !(s0 < o0 + length && o0 < s0 + s.n))
        ok = lfimage_decode(s.p, s.n, s.text != NULL, out, length);
    if (s.text != NULL)
        JS_FreeCString(ctx, s.text);
    return JS_NewBool(ctx, ok != 0);
}

/* A typed array's own bytes for a canvas's natives (`f64s`: a Float64Array, else a Uint8ClampedArray or Uint8Array):
 * 0 and its data and byte length, else -1 (another kind of value, or detached). */
static int canvas_view(JSContext *ctx, JSValueConst v, int f64s, uint8_t **data, size_t *bytes)
{
    if (!JS_IsObject(v))
        return -1;
#ifndef LILYJS_BELLARD
    int type = JS_GetTypedArrayType(v);
    if (f64s ? type != JS_TYPED_ARRAY_FLOAT64 : (type != JS_TYPED_ARRAY_UINT8C && type != JS_TYPED_ARRAY_UINT8))
        return -1;
#endif
    size_t offset = 0, length = 0, per = 0, size = 0;
    JSValue buffer = JS_GetTypedArrayBuffer(ctx, v, &offset, &length, &per);
    if (JS_IsException(buffer)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return -1;
    }
    uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
    JS_FreeValue(ctx, buffer);
    if (p == NULL) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return -1;
    }
    if (per != (f64s ? 8u : 1u) || offset > size || length > size - offset || ((uintptr_t)(p + offset) % per) != 0)
        return -1;
    *data = p + offset;
    *bytes = length;
    return 0;
}

static int canvas_overlap(const uint8_t *a, size_t an, const uint8_t *b, size_t bn)
{
    uintptr_t a0 = (uintptr_t)a, b0 = (uintptr_t)b;
    return an > 0 && bn > 0 && a0 < b0 + bn && b0 < a0 + an;
}

/* A canvas's clip, `argv[at]` when there is one: 0 and its bytes (none: NULL), else -1 (another kind of value, or the
 * bitmap's own bytes). */
static int canvas_clip(JSContext *ctx, int argc, JSValueConst *argv, int at, const uint8_t *px, size_t pn, uint8_t **clip, size_t *cn)
{
    *clip = NULL;
    *cn = 0;
    if (argc <= at || JS_IsNull(argv[at]) || JS_IsUndefined(argv[at]))
        return 0;
    return canvas_view(ctx, argv[at], 0, clip, cn) || canvas_overlap(px, pn, *clip, *cn) ? -1 : 0;
}

/*
 * __dom.canvasFill(px, width, path, spec, clip): a path filled into a canvas's bitmap, within its clip if any
 * (src/canvas2d.rs: fill); true when drawn, false when not (the arrays of the wrong kinds, overlapping, or nothing to
 * draw).
 */
FN(canvasFill)
{
    (void)this_val;
    uint8_t *px, *path, *spec, *clip;
    size_t pn, an, sn, cn;
    uint32_t w = 0;
    if (argc < 4 || canvas_view(ctx, argv[0], 0, &px, &pn) || JS_ToUint32(ctx, &w, argv[1]) ||
        canvas_view(ctx, argv[2], 1, &path, &an) || canvas_view(ctx, argv[3], 1, &spec, &sn))
        return JS_FALSE;
    if (canvas_overlap(px, pn, path, an) || canvas_overlap(px, pn, spec, sn) || canvas_clip(ctx, argc, argv, 4, px, pn, &clip, &cn))
        return JS_FALSE;
    return JS_NewBool(ctx, lfcanvas_fill(px, pn, w, (const double *)path, an / 8, (const double *)spec, sn / 8, clip, cn) != 0);
}

/*
 * __dom.canvasImage(px, width, src, srcWidth, spec, clip): an image drawn into a canvas's bitmap, within its clip if any
 * (src/canvas2d.rs: image); true when drawn.
 */
FN(canvasImage)
{
    (void)this_val;
    uint8_t *px, *src, *spec, *clip;
    size_t pn, rn, sn, cn;
    uint32_t w = 0, sw = 0;
    if (argc < 5 || canvas_view(ctx, argv[0], 0, &px, &pn) || JS_ToUint32(ctx, &w, argv[1]) ||
        canvas_view(ctx, argv[2], 0, &src, &rn) || JS_ToUint32(ctx, &sw, argv[3]) || canvas_view(ctx, argv[4], 1, &spec, &sn))
        return JS_FALSE;
    if (canvas_overlap(px, pn, src, rn) || canvas_overlap(px, pn, spec, sn) || canvas_clip(ctx, argc, argv, 5, px, pn, &clip, &cn))
        return JS_FALSE;
    return JS_NewBool(ctx, lfcanvas_image(px, pn, w, src, rn, sw, (const double *)spec, sn / 8, clip, cn) != 0);
}

/*
 * __dom.svgInfo(source): an SVG image's [width, height, ratio] as its root says them, -1 where it says none (src/image/svg.rs:
 * info), or null for what is no SVG. source: as imageInfo's.
 */
FN(svgInfo)
{
    (void)this_val;
    image_source s;
    if (argc < 1 || image_source_of(ctx, argv[0], &s) != 0)
        return JS_NULL;
    double found[3] = {0, 0, 0};
    uint32_t ok = lfimage_svg_info(s.p, s.n, s.text != NULL, found);
    if (s.text != NULL)
        JS_FreeCString(ctx, s.text);
    if (!ok)
        return JS_NULL;
    JSValue result = JS_NewArray(ctx);
    if (JS_IsException(result))
        return result;
    for (uint32_t i = 0; i < 3; i++) {
        if (JS_DefinePropertyValueUint32(ctx, result, i, JS_NewFloat64(ctx, found[i]), JS_PROP_C_W_E) < 0) {
            JS_FreeValue(ctx, result);
            return JS_EXCEPTION;
        }
    }
    return result;
}

/*
 * __dom.svgDraw(source, spec, out): the area of an SVG image that spec (a Float64Array) says into out, a Uint8ClampedArray of
 * its pixels (src/image/svg.rs: draw_into); true, or false with out as it was. source: as imageInfo's.
 */
FN(svgDraw)
{
    (void)this_val;
    uint8_t *spec, *out;
    size_t sn, on;
    image_source s;
    if (argc < 3 || canvas_view(ctx, argv[1], 1, &spec, &sn) || canvas_view(ctx, argv[2], 0, &out, &on) || canvas_overlap(out, on, spec, sn) ||
        image_source_of(ctx, argv[0], &s) != 0)
        return JS_FALSE;
    uint32_t ok = 0;
    uintptr_t s0 = (uintptr_t)s.p, o0 = (uintptr_t)out;
    if (on == 0 || s.n == 0 || !(s0 < o0 + on && o0 < s0 + s.n))
        ok = lfimage_svg_draw(s.p, s.n, s.text != NULL, (const double *)spec, sn / 8, out, on);
    if (s.text != NULL)
        JS_FreeCString(ctx, s.text);
    return JS_NewBool(ctx, ok != 0);
}

/*
 * __dom.canvasText(spec, outline, out): a text's metrics, then its outline when `outline`, into the Float64Array `out`
 * (src/canvas_text.rs: lfcanvas_text); how many numbers, -(how many) when `out` is too short, 0 when none (`spec` not a
 * string, or longer than 4 MiB).
 */
FN(canvasText)
{
    (void)this_val;
    uint8_t *out;
    size_t on, sn = 0;
    if (argc < 3 || !JS_IsString(argv[0]) || canvas_view(ctx, argv[2], 1, &out, &on))
        return JS_NewInt32(ctx, 0);
    int outline = JS_ToBool(ctx, argv[1]);
    const char *spec = JS_ToCStringLen(ctx, &sn, argv[0]);
    if (!spec)
        return JS_EXCEPTION;
    int64_t n = sn > ((size_t)1 << 22) ? 0 : lfcanvas_text((const uint8_t *)spec, sn, outline > 0, (double *)out, on / 8);
    JS_FreeCString(ctx, spec);
    return JS_NewFloat64(ctx, (double)n);
}

/* __dom.cssColor(text): a colour as 0xRRGGBBAA, -1 when it is none, -2 for currentcolor (src/canvas2d.rs: color). */
FN(cssColor)
{
    (void)this_val;
    size_t n = 0;
    if (argc < 1 || !JS_IsString(argv[0]))
        return JS_NewInt32(ctx, -1);
    const char *text = JS_ToCStringLen(ctx, &n, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    int64_t c = lfcanvas_color((const uint8_t *)text, n);
    JS_FreeCString(ctx, text);
    return JS_NewFloat64(ctx, (double)c);
}

/* __dom.imageRoom(): the bytes the world may still take, which this engine does not tell: -1 (the canvas's cache of
 * decoded images keeps its fixed budget). */
FN(imageRoom)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    return JS_NewInt32(ctx, -1);
}

/*
 * __dom.webgl(context, op, ...args): WebGL's one call (src/webgl.rs). A number or a boolean is a number, a string its
 * UTF-8, a typed array its bytes where they are (by its internal slots, never its getters) and its kind, an
 * ArrayBuffer its bytes, a DataView a view of no bytes (quickjs-ng tells no DataView's bytes: webgl.js passes the
 * bytes of one as a Uint8Array where WebGL takes any view); anything else no value. Nothing of the page runs
 * between taking the pointers and the call's return.
 */
static uint32_t webgl_u32(const uint8_t *p)
{
    return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}
static JSValue webgl_value(JSContext *ctx, const uint8_t **at, const uint8_t *end, int depth)
{
    const uint8_t *p = *at;
    if (p >= end || depth > 8)
        return JS_UNDEFINED;
    uint8_t tag = *p++;
    JSValue v = JS_UNDEFINED;
    if (tag == 1) {
        v = JS_NULL;
    } else if (tag == 2 && p < end) {
        v = JS_NewBool(ctx, *p++ != 0);
    } else if (tag == 3 && end - p >= 8) {
        uint64_t bits = (uint64_t)webgl_u32(p) | (uint64_t)webgl_u32(p + 4) << 32;
        double d;
        memcpy(&d, &bits, 8);
        p += 8;
        v = JS_NewFloat64(ctx, d);
    } else if (tag == 4 && end - p >= 4) {
        size_t n = webgl_u32(p);
        p += 4;
        if ((size_t)(end - p) < n)
            n = (size_t)(end - p);
        v = JS_NewStringLen(ctx, (const char *)p, n);
        p += n;
    } else if ((tag == 5 || tag == 6) && end - p >= 4) {
        uint32_t n = webgl_u32(p);
        p += 4;
        v = JS_NewArray(ctx);
        for (uint32_t i = 0; i < n && !JS_IsException(v); i++) {
            JSValue item;
            if (tag == 5) {
                if (end - p < 8)
                    break;
                uint64_t bits = (uint64_t)webgl_u32(p) | (uint64_t)webgl_u32(p + 4) << 32;
                double d;
                memcpy(&d, &bits, 8);
                p += 8;
                item = JS_NewFloat64(ctx, d);
            } else {
                item = webgl_value(ctx, &p, end, depth + 1);
            }
            if (JS_IsException(item) || JS_DefinePropertyValueUint32(ctx, v, i, item, JS_PROP_C_W_E) < 0) {
                JS_FreeValue(ctx, v);
                v = JS_EXCEPTION;
            }
        }
    }
    *at = p;
    return v;
}
FN(webgl)
{
    (void)this_val;
    enum { ON_STACK = 24, MAX_ARGS = 4096 };
    lfwebgl_arg stack_args[ON_STACK];
    str stack_strings[ON_STACK];
    int n = argc < MAX_ARGS ? argc : MAX_ARGS;
    lfwebgl_arg *args = stack_args;
    str *strings = stack_strings;
    if (n > ON_STACK) {
        args = js_malloc(ctx, (size_t)n * sizeof *args);
        strings = js_malloc(ctx, (size_t)n * sizeof *strings);
        if (args == NULL || strings == NULL) {
            js_free(ctx, args);
            js_free(ctx, strings);
            return JS_EXCEPTION;
        }
    }
    int i, failed = 0;
    for (i = 0; i < n; i++) {
        strings[i].p = NULL;
        strings[i].own = NULL;
        strings[i].n = 0;
        args[i].tag = 0;
        args[i].kind = 0;
        args[i].num = 0;
        args[i].ptr = NULL;
        args[i].len = 0;
    }
    for (i = 0; i < n && !failed; i++) {
        JSValueConst v = argv[i];
        lfwebgl_arg *a = &args[i];
        if (JS_IsNumber(v)) {
            a->tag = 1;
            JS_ToFloat64(ctx, &a->num, v);
        } else if (JS_IsBool(v)) {
            a->tag = 1;
            a->num = JS_ToBool(ctx, v) ? 1 : 0;
        } else if (JS_IsString(v)) {
            if (sarg(ctx, argc, argv, i, &strings[i]) < 0) {
                failed = 1;
                break;
            }
            a->tag = 3;
            a->ptr = (uint8_t *)strings[i].p;
            a->len = strings[i].n;
        } else if (JS_IsObject(v)) {
#ifndef LILYJS_BELLARD
            /* JSTypedArrayEnum (Uint8C, Int8, Uint8, Int16, Uint16, Int32, Uint32, BigInt64, BigUint64, Float16,
             * Float32, Float64) as formats::view_fits's kinds */
            static const int32_t kinds[] = { 2, 0, 1, 3, 4, 5, 6, 10, 11, 12, 7, 8 };
            int type = JS_GetTypedArrayType(v);
            if (type >= 0 && type < (int)(sizeof kinds / sizeof kinds[0])) {
                size_t offset = 0, length = 0, per = 0, size = 0;
                a->tag = 2;
                a->kind = kinds[type];
                JSValue buffer = JS_GetTypedArrayBuffer(ctx, v, &offset, &length, &per);
                if (JS_IsException(buffer)) {
                    JS_FreeValue(ctx, JS_GetException(ctx)); /* out of its buffer's bounds: no bytes */
                    continue;
                }
                uint8_t *p = JS_GetArrayBuffer(ctx, &size, buffer);
                JS_FreeValue(ctx, buffer);
                if (p == NULL) {
                    JS_FreeValue(ctx, JS_GetException(ctx)); /* detached: no bytes */
                    continue;
                }
                if (length > 0 && offset <= size && length <= size - offset) {
                    a->ptr = p + offset;
                    a->len = length;
                }
                continue;
            }
            if (JS_IsDataView(v)) {
                a->tag = 2;
                a->kind = 9;
                continue;
            }
#endif
            size_t size = 0;
            uint8_t *p = JS_GetArrayBuffer(ctx, &size, v);
            if (p == NULL) {
                JS_FreeValue(ctx, JS_GetException(ctx)); /* not an ArrayBuffer (or detached): no value */
                continue;
            }
            a->tag = 2;
            a->kind = 1;
            if (size > 0) {
                a->ptr = p;
                a->len = size;
            }
        }
    }
    JSValue result = JS_EXCEPTION;
    if (!failed) {
        size_t length = 0;
        const uint8_t *out = lfwebgl_call(W, args, (size_t)n, &length);
        const uint8_t *at = out;
        result = webgl_value(ctx, &at, out + length, 0);
    }
    for (i = 0; i < n; i++)
        sfree(ctx, &strings[i]);
    if (args != stack_args) {
        js_free(ctx, args);
        js_free(ctx, strings);
    }
    return result;
}

/* __dom.mediaSetup(): the media elements' script (src/media.js) evaluated in the calling realm, its setup function. */
FN(mediaSetup)
{
    (void)this_val;
    (void)argc;
    (void)argv;
    size_t n = 0;
    const uint8_t *source = lfmedia_source(&n);
    return JS_Eval(ctx, (const char *)source, n, "lilyframe:media.js", JS_EVAL_TYPE_GLOBAL);
}

/* __dom.webglSetup(): WebGL's Web IDL surface (src/webgl.js) evaluated in the calling realm, its setup function; null
 * without the feature, and with Bellard's QuickJS, whose API tells no typed array's type (getContext then gives null). */
FN(webglSetup)
{
    (void)this_val;
    (void)argc;
    (void)argv;
#ifdef LILYJS_BELLARD
    return JS_NULL;
#else
    size_t n = 0;
    const uint8_t *source = lfwebgl_source(&n);
    if (n == 0)
        return JS_NULL;
    return JS_Eval(ctx, (const char *)source, n, "lilyframe:webgl.js", JS_EVAL_TYPE_GLOBAL);
#endif
}

static const JSCFunctionListEntry dom_functions[] = {
    JS_CFUNC_DEF("query", 3, js_query),
    JS_CFUNC_DEF("matches", 2, js_matches),
    JS_CFUNC_DEF("closest", 2, js_closest),
    JS_CFUNC_DEF("setState", 3, js_set_state),
    JS_CFUNC_DEF("setHtmlDocument", 2, js_set_html_document),
    JS_CFUNC_DEF("setShadow", 2, js_set_shadow),
    JS_CFUNC_DEF("resend", 1, js_resend),
    JS_CFUNC_DEF("adoptSheets", 1, js_adopt_sheets),
    JS_CFUNC_DEF("sheetText", 2, js_sheet_text),
    JS_CFUNC_DEF("parent", 1, js_parent),
    JS_CFUNC_DEF("first", 1, js_first),
    JS_CFUNC_DEF("last", 1, js_last),
    JS_CFUNC_DEF("prev", 1, js_prev),
    JS_CFUNC_DEF("next", 1, js_next),
    JS_CFUNC_DEF("owner", 1, js_owner),
    JS_CFUNC_DEF("kind", 1, js_kind),
    JS_CFUNC_DEF("ns", 1, js_ns),
    JS_CFUNC_DEF("root", 1, js_root),
    JS_CFUNC_DEF("index", 1, js_index),
    JS_CFUNC_DEF("childCount", 1, js_child_count),
    JS_CFUNC_DEF("templateContent", 1, js_template_content),
    JS_CFUNC_DEF("quirks", 1, js_quirks),
    JS_CFUNC_DEF("inert", 1, js_inert),
    JS_CFUNC_DEF("inertOf", 1, js_inert_of),
    JS_CFUNC_DEF("brings", 1, js_brings),
    JS_CFUNC_DEF("nameKey", 1, js_name_key),
    JS_CFUNC_DEF("main", 0, js_main),
    JS_CFUNC_DEF("contains", 2, js_contains),
    JS_CFUNC_DEF("compare", 2, js_compare),
    JS_CFUNC_DEF("childAt", 2, js_child_at),
    JS_CFUNC_DEF("string", 2, js_string),
    JS_CFUNC_DEF("setData", 2, js_set_data),
    JS_CFUNC_DEF("setTextContent", 2, js_set_text_content),
    JS_CFUNC_DEF("attrCount", 1, js_attr_count),
    JS_CFUNC_DEF("attrAt", 3, js_attr_at),
    JS_CFUNC_DEF("getAttr", 2, js_get_attr),
    JS_CFUNC_DEF("getAttrNS", 3, js_get_attr_ns),
    JS_CFUNC_DEF("setAttr", 3, js_set_attr),
    JS_CFUNC_DEF("setAttrNS", 4, js_set_attr_ns),
    JS_CFUNC_DEF("removeAttr", 2, js_remove_attr),
    JS_CFUNC_DEF("removeAttrNS", 3, js_remove_attr_ns),
    JS_CFUNC_DEF("createElement", 3, js_create_element),
    JS_CFUNC_DEF("createText", 4, js_create_text),
    JS_CFUNC_DEF("createFragment", 1, js_create_fragment),
    JS_CFUNC_DEF("createDocument", 0, js_create_document),
    JS_CFUNC_DEF("createDoctype", 4, js_create_doctype),
    JS_CFUNC_DEF("insert", 3, js_insert),
    JS_CFUNC_DEF("remove", 1, js_remove),
    JS_CFUNC_DEF("clone", 3, js_clone),
    JS_CFUNC_DEF("adopt", 2, js_adopt),
    JS_CFUNC_DEF("parseFragment", 3, js_parse_fragment),
    JS_CFUNC_DEF("streamOpen", 6, js_stream_open),
    JS_CFUNC_DEF("streamWrite", 3, js_stream_write),
    JS_CFUNC_DEF("streamFree", 1, js_stream_free),
    JS_CFUNC_DEF("streamNoShadowHosts", 2, js_stream_no_shadow_hosts),
    JS_CFUNC_DEF("templateHost", 1, js_template_host),
    JS_CFUNC_DEF("parseDocument", 2, js_parse_document),
    JS_CFUNC_DEF("setQuirks", 2, js_set_quirks),
    JS_CFUNC_DEF("setHostId", 2, js_set_host_id),
    JS_CFUNC_DEF("hostId", 1, js_host_id),
    JS_CFUNC_DEF("byHostId", 1, js_by_host_id),
    JS_CFUNC_DEF("setRecording", 1, js_set_recording),
    JS_CFUNC_DEF("hold", 1, js_hold),
    JS_CFUNC_DEF("unhold", 1, js_unhold),
    JS_CFUNC_DEF("promote", 1, js_promote),
    JS_CFUNC_DEF("promoted", 0, js_promoted),
    JS_CFUNC_DEF("held", 0, js_held),
    JS_CFUNC_DEF("weakWrappers", 1, js_weak_wrappers),
    JS_CFUNC_DEF("collect", 0, js_collect),
    JS_CFUNC_DEF("keep", 1, js_keep),
    JS_CFUNC_DEF("reclaim", 0, js_reclaim),
    JS_CFUNC_DEF("takeRecords", 0, js_take_records),
    JS_CFUNC_DEF("waiting", 0, js_waiting),
    JS_CFUNC_DEF("version", 0, js_version),
    JS_CFUNC_DEF("moved", 1, js_moved),
    JS_CFUNC_DEF("fieldName", 1, js_field_name),
    JS_CFUNC_DEF("judge", 1, js_judge),
    JS_CFUNC_DEF("userAgent", 0, js_user_agent),
    JS_CFUNC_DEF("elements", 3, js_elements),
    JS_CFUNC_DEF("idb", 2, js_idb),
    JS_CFUNC_DEF("crypto", 1, js_crypto),
    JS_CFUNC_DEF("image", 6, js_image),
    JS_CFUNC_DEF("imageInfo", 1, js_imageInfo),
    JS_CFUNC_DEF("imageDecode", 2, js_imageDecode),
    JS_CFUNC_DEF("svgInfo", 1, js_svgInfo),
    JS_CFUNC_DEF("svgDraw", 3, js_svgDraw),
    JS_CFUNC_DEF("imageRoom", 0, js_imageRoom),
    JS_CFUNC_DEF("canvasFill", 5, js_canvasFill),
    JS_CFUNC_DEF("canvasText", 3, js_canvasText),
    JS_CFUNC_DEF("cssColor", 1, js_cssColor),
    JS_CFUNC_DEF("canvasImage", 6, js_canvasImage),
    JS_CFUNC_DEF("webgl", 2, js_webgl),
    JS_CFUNC_DEF("webglSetup", 0, js_webglSetup),
    JS_CFUNC_DEF("mediaSetup", 0, js_mediaSetup),
};

/* Puts __dom on the global object (the DOM's script takes it and deletes it). */
void dombind_install(JSContext *ctx)
{
    JSValue global = JS_GetGlobalObject(ctx);
    JSValue dom = JS_NewObject(ctx);
    JS_SetPropertyFunctionList(ctx, dom, dom_functions, sizeof dom_functions / sizeof dom_functions[0]);
    JS_SetPropertyStr(ctx, global, "__dom", dom);
    JS_FreeValue(ctx, global);
}
