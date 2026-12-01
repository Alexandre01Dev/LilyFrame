// The few Node-API functions unbound-cocoa.m calls, declared as Node's js_native_api.h and node_api.h declare them.
//
// Node-API is a stable C ABI: an addon built against these declarations loads in every Node that has the version it asks
// for (8: Node 12.22 and later), and finds the functions in the process that loads it (`-undefined dynamic_lookup`).
// Declaring them here builds the addon with the system's compiler alone: a Node built for a package has no headers.
#ifndef UNBOUND_NODE_API_H
#define UNBOUND_NODE_API_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define NAPI_AUTO_LENGTH SIZE_MAX
#define UNBOUND_NAPI_EXPORT __attribute__((visibility("default"), used))

typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_callback_info__ *napi_callback_info;
typedef int napi_status; // napi_ok is 0
typedef napi_value (*napi_callback)(napi_env env, napi_callback_info info);

napi_status napi_get_undefined(napi_env env, napi_value *result);
napi_status napi_get_null(napi_env env, napi_value *result);
napi_status napi_get_boolean(napi_env env, bool value, napi_value *result);
napi_status napi_create_object(napi_env env, napi_value *result);
napi_status napi_create_array(napi_env env, napi_value *result);
napi_status napi_create_double(napi_env env, double value, napi_value *result);
napi_status napi_create_string_utf8(napi_env env, const char *str, size_t length, napi_value *result);
napi_status napi_create_function(napi_env env, const char *utf8name, size_t length, napi_callback cb, void *data,
                                 napi_value *result);
napi_status napi_get_value_double(napi_env env, napi_value value, double *result);
napi_status napi_get_value_bool(napi_env env, napi_value value, bool *result);
napi_status napi_get_value_string_utf8(napi_env env, napi_value value, char *buf, size_t bufsize, size_t *result);
napi_status napi_set_named_property(napi_env env, napi_value object, const char *utf8name, napi_value value);
napi_status napi_set_element(napi_env env, napi_value object, uint32_t index, napi_value value);
napi_status napi_get_cb_info(napi_env env, napi_callback_info cbinfo, size_t *argc, napi_value *argv,
                             napi_value *this_arg, void **data);
napi_status napi_throw_error(napi_env env, const char *code, const char *msg);
napi_status napi_create_buffer_copy(napi_env env, size_t length, const void *data, void **result_data,
                                    napi_value *result);
napi_status napi_get_buffer_info(napi_env env, napi_value value, void **data, size_t *length);

// What Node looks for in an addon: the Node-API version it was built for, and the function that fills its exports.
#define UNBOUND_NAPI_MODULE(init)                                                                                     \
  UNBOUND_NAPI_EXPORT int32_t node_api_module_get_api_version_v1(void) { return 8; }                                  \
  UNBOUND_NAPI_EXPORT napi_value napi_register_module_v1(napi_env env, napi_value exports) { return init(env, exports); }

#endif
