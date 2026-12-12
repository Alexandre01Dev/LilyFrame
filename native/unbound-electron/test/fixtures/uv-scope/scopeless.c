// An addon as some of Electron's are (test/uv-scope.test.cjs): it makes a JavaScript string from a libuv callback on
// Node's loop with no HandleScope of its own, as Electron's loop has one open. It imports Node's functions from
// node.exe, as node-gyp's addons do.
typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_callback_info__ *napi_callback_info;
typedef struct uv_loop_s uv_loop_t;
typedef unsigned long long size_t;
typedef napi_value (*napi_callback)(napi_env, napi_callback_info);
__declspec(dllimport) int napi_create_function(napi_env, const char *, size_t, napi_callback, void *, napi_value *);
__declspec(dllimport) int napi_set_named_property(napi_env, napi_value, const char *, napi_value);
__declspec(dllimport) int napi_get_uv_event_loop(napi_env, uv_loop_t **);
__declspec(dllimport) int napi_create_string_utf8(napi_env, const char *, size_t, napi_value *);
__declspec(dllimport) int napi_create_int32(napi_env, int, napi_value *);
__declspec(dllimport) int uv_async_init(uv_loop_t *, void *, void (*)(void *));
__declspec(dllimport) int uv_async_send(void *);
__declspec(dllimport) void uv_close(void *, void (*)(void *));

static napi_env the_env;
static unsigned long long handle[64];  // (room for a uv_async_t)
static int fired;

static void closed(void *h) { (void)h; }
static void on_async(void *h) {
  napi_value s;
  if (napi_create_string_utf8(the_env, "made in a libuv callback", 24, &s) == 0) fired++;
  uv_close(h, closed);
}
static napi_value fire(napi_env env, napi_callback_info info) {
  (void)info;
  uv_loop_t *loop;
  napi_get_uv_event_loop(env, &loop);
  uv_async_init(loop, handle, on_async);
  uv_async_send(handle);
  return 0;
}
static napi_value count(napi_env env, napi_callback_info info) {
  (void)info;
  napi_value v;
  napi_create_int32(env, fired, &v);
  return v;
}
__declspec(dllexport) napi_value napi_register_module_v1(napi_env env, napi_value exports) {
  napi_value f;
  the_env = env;
  napi_create_function(env, "fire", 4, fire, 0, &f);
  napi_set_named_property(env, exports, "fire", f);
  napi_create_function(env, "fired", 5, count, 0, &f);
  napi_set_named_property(env, exports, "fired", f);
  return exports;
}
