// A native addon (N-API) for the node runtime's tests (../run.sh builds it, cases/addon.js loads it in node and in
// the runtime, and the two must print the same). It declares the part of node_api.h it uses rather than including it:
// no Node headers are needed to build it. Every function the runtime has (src/node/napi.rs) is called at least once.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_ref__ *napi_ref;
typedef struct napi_callback_info__ *napi_callback_info;
typedef struct napi_handle_scope__ *napi_handle_scope;
typedef struct napi_escapable_handle_scope__ *napi_escapable_handle_scope;
typedef int napi_status;
typedef napi_value (*napi_callback)(napi_env, napi_callback_info);
typedef void (*napi_finalize)(napi_env, void *, void *);
typedef struct {
  const char *utf8name;
  napi_value name;
  napi_callback method, getter, setter;
  napi_value value;
  int attributes;
  void *data;
} napi_property_descriptor;
typedef struct {
  const char *error_message;
  void *engine_reserved;
  uint32_t engine_error_code;
  napi_status error_code;
} napi_extended_error_info;

#define NAPI_AUTO_LENGTH SIZE_MAX
enum { napi_writable = 1, napi_enumerable = 2, napi_configurable = 4, napi_static = 1 << 10 };
enum { napi_ok = 0 };

napi_status napi_get_undefined(napi_env, napi_value *);
napi_status napi_get_null(napi_env, napi_value *);
napi_status napi_get_global(napi_env, napi_value *);
napi_status napi_get_boolean(napi_env, bool, napi_value *);
napi_status napi_create_object(napi_env, napi_value *);
napi_status napi_create_array(napi_env, napi_value *);
napi_status napi_create_array_with_length(napi_env, size_t, napi_value *);
napi_status napi_create_double(napi_env, double, napi_value *);
napi_status napi_create_int32(napi_env, int32_t, napi_value *);
napi_status napi_create_uint32(napi_env, uint32_t, napi_value *);
napi_status napi_create_int64(napi_env, int64_t, napi_value *);
napi_status napi_create_string_utf8(napi_env, const char *, size_t, napi_value *);
napi_status napi_create_external(napi_env, void *, napi_finalize, void *, napi_value *);
napi_status napi_get_value_external(napi_env, napi_value, void **);
napi_status napi_create_function(napi_env, const char *, size_t, napi_callback, void *, napi_value *);
napi_status napi_define_class(napi_env, const char *, size_t, napi_callback, void *, size_t, const napi_property_descriptor *, napi_value *);
napi_status napi_define_properties(napi_env, napi_value, size_t, const napi_property_descriptor *);
napi_status napi_get_cb_info(napi_env, napi_callback_info, size_t *, napi_value *, napi_value *, void **);
napi_status napi_get_new_target(napi_env, napi_callback_info, napi_value *);
napi_status napi_typeof(napi_env, napi_value, int *);
napi_status napi_get_value_double(napi_env, napi_value, double *);
napi_status napi_get_value_int32(napi_env, napi_value, int32_t *);
napi_status napi_get_value_uint32(napi_env, napi_value, uint32_t *);
napi_status napi_get_value_int64(napi_env, napi_value, int64_t *);
napi_status napi_get_value_bool(napi_env, napi_value, bool *);
napi_status napi_get_value_string_utf8(napi_env, napi_value, char *, size_t, size_t *);
napi_status napi_coerce_to_string(napi_env, napi_value, napi_value *);
napi_status napi_is_array(napi_env, napi_value, bool *);
napi_status napi_is_error(napi_env, napi_value, bool *);
napi_status napi_get_array_length(napi_env, napi_value, uint32_t *);
napi_status napi_strict_equals(napi_env, napi_value, napi_value, bool *);
napi_status napi_get_property(napi_env, napi_value, napi_value, napi_value *);
napi_status napi_set_property(napi_env, napi_value, napi_value, napi_value);
napi_status napi_has_property(napi_env, napi_value, napi_value, bool *);
napi_status napi_get_named_property(napi_env, napi_value, const char *, napi_value *);
napi_status napi_set_named_property(napi_env, napi_value, const char *, napi_value);
napi_status napi_get_element(napi_env, napi_value, uint32_t, napi_value *);
napi_status napi_set_element(napi_env, napi_value, uint32_t, napi_value);
napi_status napi_get_prototype(napi_env, napi_value, napi_value *);
napi_status napi_instanceof(napi_env, napi_value, napi_value, bool *);
napi_status napi_open_handle_scope(napi_env, napi_handle_scope *);
napi_status napi_close_handle_scope(napi_env, napi_handle_scope);
napi_status napi_open_escapable_handle_scope(napi_env, napi_escapable_handle_scope *);
napi_status napi_close_escapable_handle_scope(napi_env, napi_escapable_handle_scope);
napi_status napi_escape_handle(napi_env, napi_escapable_handle_scope, napi_value, napi_value *);
napi_status napi_create_reference(napi_env, napi_value, uint32_t, napi_ref *);
napi_status napi_delete_reference(napi_env, napi_ref);
napi_status napi_reference_ref(napi_env, napi_ref, uint32_t *);
napi_status napi_reference_unref(napi_env, napi_ref, uint32_t *);
napi_status napi_get_reference_value(napi_env, napi_ref, napi_value *);
napi_status napi_wrap(napi_env, napi_value, void *, napi_finalize, void *, napi_ref *);
napi_status napi_unwrap(napi_env, napi_value, void **);
napi_status napi_remove_wrap(napi_env, napi_value, void **);
napi_status napi_add_finalizer(napi_env, napi_value, void *, napi_finalize, void *, napi_ref *);
napi_status napi_set_instance_data(napi_env, void *, napi_finalize, void *);
napi_status napi_get_instance_data(napi_env, void **);
napi_status napi_throw(napi_env, napi_value);
napi_status napi_throw_error(napi_env, const char *, const char *);
napi_status napi_throw_type_error(napi_env, const char *, const char *);
napi_status napi_throw_range_error(napi_env, const char *, const char *);
napi_status napi_create_error(napi_env, napi_value, napi_value, napi_value *);
napi_status napi_create_type_error(napi_env, napi_value, napi_value, napi_value *);
napi_status napi_create_range_error(napi_env, napi_value, napi_value, napi_value *);
napi_status napi_is_exception_pending(napi_env, bool *);
napi_status napi_get_and_clear_last_exception(napi_env, napi_value *);
napi_status napi_get_last_error_info(napi_env, const napi_extended_error_info **);
napi_status napi_get_version(napi_env, uint32_t *);

static napi_value undefined(napi_env env) {
  napi_value u;
  napi_get_undefined(env, &u);
  return u;
}

static napi_value str(napi_env env, const char *s) {
  napi_value v;
  napi_create_string_utf8(env, s, NAPI_AUTO_LENGTH, &v);
  return v;
}

static napi_value num(napi_env env, double d) {
  napi_value v;
  napi_create_double(env, d, &v);
  return v;
}

// add(a, b): a + b; a TypeError with a code when either is not a number.
static napi_value add(napi_env env, napi_callback_info info) {
  size_t argc = 2;
  napi_value argv[2];
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  double a, b;
  if (napi_get_value_double(env, argv[0], &a) != napi_ok || napi_get_value_double(env, argv[1], &b) != napi_ok) {
    napi_throw_type_error(env, "ERR_ADDON_ARGS", "add takes two numbers");
    return NULL;
  }
  return num(env, a + b);
}

// args(...): how many it was given, and its fourth argument (undefined when it was given fewer).
static napi_value args(napi_env env, napi_callback_info info) {
  size_t argc = 4;
  napi_value argv[4];
  napi_value self;
  void *data;
  napi_get_cb_info(env, info, &argc, argv, &self, &data);
  napi_value o;
  napi_create_object(env, &o);
  napi_value n;
  napi_create_uint32(env, (uint32_t)argc, &n);
  napi_set_named_property(env, o, "argc", n);
  napi_set_named_property(env, o, "fourth", argv[3]);
  napi_set_named_property(env, o, "data", str(env, (const char *)data));
  napi_set_named_property(env, o, "self", self);
  return o;
}

// utf8(s, size): what napi_get_value_string_utf8 writes into a buffer of `size` bytes, and the length it reports.
static napi_value utf8(napi_env env, napi_callback_info info) {
  size_t argc = 2;
  napi_value argv[2];
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  uint32_t size;
  napi_get_value_uint32(env, argv[1], &size);
  size_t full;
  if (napi_get_value_string_utf8(env, argv[0], NULL, 0, &full) != napi_ok) {
    napi_throw_error(env, NULL, "a string was expected");
    return NULL;
  }
  char buf[64];
  size_t written = 0;
  napi_get_value_string_utf8(env, argv[0], buf, size, &written);
  napi_value o, w, f;
  napi_create_object(env, &o);
  napi_set_named_property(env, o, "text", str(env, size ? buf : ""));
  napi_create_uint32(env, (uint32_t)written, &w);
  napi_set_named_property(env, o, "written", w);
  napi_create_uint32(env, (uint32_t)full, &f);
  napi_set_named_property(env, o, "full", f);
  return o;
}

// kind(v): napi_typeof's answer, by name.
static napi_value kind(napi_env env, napi_callback_info info) {
  static const char *names[] = {"undefined", "null", "boolean", "number", "string", "symbol", "object", "function", "external", "bigint"};
  size_t argc = 1;
  napi_value v;
  napi_get_cb_info(env, info, &argc, &v, NULL, NULL);
  int t;
  napi_typeof(env, v, &t);
  return str(env, t >= 0 && t < 10 ? names[t] : "?");
}

// numbers(v): v as int32, uint32, int64 and boolean (where it is one), and as a string.
static napi_value numbers(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value v;
  napi_get_cb_info(env, info, &argc, &v, NULL, NULL);
  napi_value o, x;
  napi_create_object(env, &o);
  int32_t i;
  uint32_t u;
  int64_t l;
  bool b;
  if (napi_get_value_int32(env, v, &i) == napi_ok) {
    napi_create_int32(env, i, &x);
    napi_set_named_property(env, o, "int32", x);
  }
  if (napi_get_value_uint32(env, v, &u) == napi_ok) {
    napi_create_uint32(env, u, &x);
    napi_set_named_property(env, o, "uint32", x);
  }
  if (napi_get_value_int64(env, v, &l) == napi_ok) {
    napi_create_int64(env, l, &x);
    napi_set_named_property(env, o, "int64", x);
  }
  if (napi_get_value_bool(env, v, &b) == napi_ok) {
    napi_get_boolean(env, b, &x);
    napi_set_named_property(env, o, "bool", x);
  }
  napi_coerce_to_string(env, v, &x);
  napi_set_named_property(env, o, "string", x);
  return o;
}

// lastError(): the status and message of a call that fails (a string read as a number).
static napi_value last_error(napi_env env, napi_callback_info info) {
  (void)info;
  double d;
  napi_status s = napi_get_value_double(env, str(env, "not a number"), &d);
  const napi_extended_error_info *e;
  napi_get_last_error_info(env, &e);
  napi_value o, code;
  napi_create_object(env, &o);
  napi_create_int32(env, s, &code);
  napi_set_named_property(env, o, "status", code);
  napi_create_int32(env, e->error_code, &code);
  napi_set_named_property(env, o, "code", code);
  napi_set_named_property(env, o, "message", str(env, e->error_message ? e->error_message : ""));
  return o;
}

// caught(): an error thrown, then taken back before returning (it is answered, not thrown).
static napi_value caught(napi_env env, napi_callback_info info) {
  (void)info;
  bool before, during, after;
  napi_is_exception_pending(env, &before);
  napi_throw_range_error(env, "ERR_RANGE", "out of range");
  napi_is_exception_pending(env, &during);
  napi_value e;
  napi_get_and_clear_last_exception(env, &e);
  napi_is_exception_pending(env, &after);
  napi_value o, b;
  napi_create_object(env, &o);
  napi_get_boolean(env, before, &b);
  napi_set_named_property(env, o, "before", b);
  napi_get_boolean(env, during, &b);
  napi_set_named_property(env, o, "during", b);
  napi_get_boolean(env, after, &b);
  napi_set_named_property(env, o, "after", b);
  napi_set_named_property(env, o, "error", e);
  return o;
}

// rethrow(e): throws what it was given (napi_throw).
static napi_value rethrow(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value v;
  napi_get_cb_info(env, info, &argc, &v, NULL, NULL);
  napi_throw(env, v);
  return NULL;
}

// errors(): the three kinds napi_create_*error makes, one with a code.
static napi_value errors(napi_env env, napi_callback_info info) {
  (void)info;
  napi_value a, e1, e2, e3;
  napi_create_array_with_length(env, 3, &a);
  napi_create_error(env, str(env, "ERR_ONE"), str(env, "one"), &e1);
  napi_create_type_error(env, NULL, str(env, "two"), &e2);
  napi_create_range_error(env, NULL, str(env, "three"), &e3);
  napi_set_element(env, a, 0, e1);
  napi_set_element(env, a, 1, e2);
  napi_set_element(env, a, 2, e3);
  bool is;
  napi_is_error(env, e2, &is);
  napi_value b;
  napi_get_boolean(env, is, &b);
  napi_set_named_property(env, a, "isError", b);
  return a;
}

// objects(o, key): o[key], key in o, o's prototype, and an array of what it read.
static napi_value objects(napi_env env, napi_callback_info info) {
  size_t argc = 2;
  napi_value argv[2];
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  napi_value got, proto, arr, global, global_this, b;
  bool has, is_array, same;
  napi_get_property(env, argv[0], argv[1], &got);
  napi_has_property(env, argv[0], argv[1], &has);
  napi_get_prototype(env, argv[0], &proto);
  napi_create_array(env, &arr);
  napi_set_element(env, arr, 0, got);
  napi_get_boolean(env, has, &b);
  napi_set_element(env, arr, 1, b);
  napi_set_element(env, arr, 2, proto);
  napi_set_property(env, arr, str(env, "extra"), str(env, "set"));
  napi_get_global(env, &global);
  napi_get_named_property(env, global, "globalThis", &global_this);
  napi_strict_equals(env, global, global_this, &same);
  napi_get_boolean(env, same, &b);
  napi_set_element(env, arr, 3, b);
  napi_is_array(env, arr, &is_array);
  napi_get_boolean(env, is_array, &b);
  napi_set_element(env, arr, 4, b);
  uint32_t length;
  napi_get_array_length(env, arr, &length);
  napi_value l, first;
  napi_create_uint32(env, length, &l);
  napi_set_element(env, arr, 5, l);
  napi_get_element(env, arr, 0, &first);
  napi_value n;
  napi_get_null(env, &n);
  napi_set_element(env, arr, 6, n);
  return arr;
}

// scopes(): a value made in an escapable scope and escaped, inside a handle scope.
static napi_value scopes(napi_env env, napi_callback_info info) {
  (void)info;
  napi_handle_scope outer;
  napi_open_handle_scope(env, &outer);
  napi_escapable_handle_scope inner;
  napi_open_escapable_handle_scope(env, &inner);
  napi_value made = str(env, "escaped"), escaped;
  napi_escape_handle(env, inner, made, &escaped);
  napi_close_escapable_handle_scope(env, inner);
  napi_close_handle_scope(env, outer);
  return escaped;
}

// refs(o): a reference to o counted up and down, its value read back.
static napi_value refs(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value v;
  napi_get_cb_info(env, info, &argc, &v, NULL, NULL);
  napi_ref r;
  napi_create_reference(env, v, 1, &r);
  uint32_t up, down;
  napi_reference_ref(env, r, &up);
  napi_reference_unref(env, r, &down);
  napi_value back;
  napi_get_reference_value(env, r, &back);
  bool same;
  napi_strict_equals(env, v, back, &same);
  napi_delete_reference(env, r);
  char text[64];
  snprintf(text, sizeof text, "%u %u %s", up, down, same ? "same" : "different");
  return str(env, text);
}

// externals(): an external's pointer read back; the module's instance data.
static int instance = 42;
static napi_value externals(napi_env env, napi_callback_info info) {
  (void)info;
  static int cell = 7;
  napi_value e;
  napi_create_external(env, &cell, NULL, NULL, &e);
  void *p;
  napi_get_value_external(env, e, &p);
  void *data;
  napi_get_instance_data(env, &data);
  char text[64];
  snprintf(text, sizeof text, "%d %d", *(int *)p, data ? *(int *)data : -1);
  return str(env, text);
}

// ---- Counter: a class, its native a counter (napi_wrap). ----

static napi_value counter_new(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value argv[1], self, target;
  napi_get_cb_info(env, info, &argc, argv, &self, NULL);
  napi_get_new_target(env, info, &target);
  if (target == NULL) {
    napi_throw_error(env, "ERR_NEW", "Counter needs new");
    return NULL;
  }
  int32_t start = 0;
  if (argc > 0)
    napi_get_value_int32(env, argv[0], &start);
  int32_t *n = malloc(sizeof *n);
  *n = start;
  napi_wrap(env, self, n, NULL, NULL, NULL);
  napi_add_finalizer(env, self, NULL, NULL, NULL, NULL);
  return self;
}

static int32_t *counter_of(napi_env env, napi_callback_info info) {
  napi_value self;
  napi_get_cb_info(env, info, NULL, NULL, &self, NULL);
  void *n = NULL;
  if (napi_unwrap(env, self, &n) != napi_ok || n == NULL) {
    napi_throw_error(env, "ERR_RELEASED", "this counter was released");
    return NULL;
  }
  return n;
}

static napi_value counter_inc(napi_env env, napi_callback_info info) {
  int32_t *n = counter_of(env, info);
  if (!n)
    return NULL;
  napi_value v;
  napi_create_int32(env, ++*n, &v);
  return v;
}

static napi_value counter_value(napi_env env, napi_callback_info info) {
  int32_t *n = counter_of(env, info);
  if (!n)
    return NULL;
  napi_value v;
  napi_create_int32(env, *n, &v);
  return v;
}

static napi_value counter_set_value(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value v;
  napi_get_cb_info(env, info, &argc, &v, NULL, NULL);
  int32_t *n = counter_of(env, info);
  if (!n)
    return NULL;
  napi_get_value_int32(env, v, n);
  return undefined(env);
}

static napi_value counter_release(napi_env env, napi_callback_info info) {
  napi_value self;
  napi_get_cb_info(env, info, NULL, NULL, &self, NULL);
  void *n;
  napi_remove_wrap(env, self, &n);
  int32_t last = *(int32_t *)n;
  free(n);
  napi_value v;
  napi_create_int32(env, last, &v);
  return v;
}

static napi_value counter_describe(napi_env env, napi_callback_info info) {
  (void)info;
  return str(env, "a counter");
}

// isCounter(v, Counter): v instanceof Counter.
static napi_value is_counter(napi_env env, napi_callback_info info) {
  size_t argc = 2;
  napi_value argv[2];
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  bool is;
  napi_instanceof(env, argv[0], argv[1], &is);
  napi_value b;
  napi_get_boolean(env, is, &b);
  return b;
}

napi_value napi_register_module_v1(napi_env env, napi_value exports) {
  napi_set_instance_data(env, &instance, NULL, NULL);
  static char tag[] = "the data";
  napi_property_descriptor methods[] = {
      {"add", NULL, add, NULL, NULL, NULL, napi_enumerable, NULL},
      {"args", NULL, args, NULL, NULL, NULL, napi_enumerable, tag},
      {"utf8", NULL, utf8, NULL, NULL, NULL, napi_enumerable, NULL},
      {"kind", NULL, kind, NULL, NULL, NULL, napi_enumerable, NULL},
      {"numbers", NULL, numbers, NULL, NULL, NULL, napi_enumerable, NULL},
      {"lastError", NULL, last_error, NULL, NULL, NULL, napi_enumerable, NULL},
      {"caught", NULL, caught, NULL, NULL, NULL, napi_enumerable, NULL},
      {"rethrow", NULL, rethrow, NULL, NULL, NULL, napi_enumerable, NULL},
      {"errors", NULL, errors, NULL, NULL, NULL, napi_enumerable, NULL},
      {"objects", NULL, objects, NULL, NULL, NULL, napi_enumerable, NULL},
      {"scopes", NULL, scopes, NULL, NULL, NULL, napi_enumerable, NULL},
      {"refs", NULL, refs, NULL, NULL, NULL, napi_enumerable, NULL},
      {"externals", NULL, externals, NULL, NULL, NULL, napi_enumerable, NULL},
      {"isCounter", NULL, is_counter, NULL, NULL, NULL, napi_enumerable, NULL},
      {"VERSION", NULL, NULL, NULL, NULL, NULL, 0, NULL},
  };
  size_t count = sizeof methods / sizeof methods[0];
  napi_create_int32(env, 3, &methods[count - 1].value);
  napi_define_properties(env, exports, count, methods);

  napi_value limit;
  napi_create_int32(env, 100, &limit);
  napi_property_descriptor members[] = {
      {"inc", NULL, counter_inc, NULL, NULL, NULL, napi_writable | napi_configurable, NULL},
      {"release", NULL, counter_release, NULL, NULL, NULL, napi_writable | napi_configurable, NULL},
      {"value", NULL, NULL, counter_value, counter_set_value, NULL, napi_enumerable | napi_configurable, NULL},
      {"describe", NULL, counter_describe, NULL, NULL, NULL, napi_static | napi_writable, NULL},
      {"LIMIT", NULL, NULL, NULL, NULL, limit, napi_static | napi_enumerable, NULL},
  };
  napi_value counter;
  napi_define_class(env, "Counter", NAPI_AUTO_LENGTH, counter_new, NULL, sizeof members / sizeof members[0], members, &counter);
  napi_set_named_property(env, exports, "Counter", counter);

  napi_value hello;
  napi_create_function(env, "hello", NAPI_AUTO_LENGTH, kind, NULL, &hello);
  napi_set_named_property(env, exports, "hello", hello);
  uint32_t version;
  napi_get_version(env, &version);
  napi_value at_least_8;
  napi_get_boolean(env, version >= 8, &at_least_8);
  napi_set_named_property(env, exports, "napi8", at_least_8);
  return exports;
}
