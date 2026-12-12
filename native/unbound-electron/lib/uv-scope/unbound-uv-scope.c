// unbound-uv-scope: libuv's callbacks of the main loop run inside a V8 HandleScope, as Electron runs them.
//
// Electron runs Node's loop itself (shell/common/node_bindings.cc, UvRunOnce) with a HandleScope open, and native addons
// built for it count on that: Discord's discord_utils.node makes a JavaScript string (napi_create_string_utf8) straight
// from a uv_async callback. Node's own loop runs callbacks with no HandleScope (and a SealHandleScope), and V8 aborts
// the process there: "Cannot create a handle without a HandleScope".
//
// This addon (Windows) gives such addons what Electron gives them: `prepare(path)` loads an addon's library before Node
// does (so before its napi_register_module_v1 runs) and points its imports of libuv's functions that take a callback
// (uv_async_init, uv_timer_start, uv_close, uv_read_start, uv_write, ...) at functions of its own; a callback registered
// through them on Node's loop is called inside a HandleScope (napi_open_handle_scope). Callbacks of loops of the addon's
// own (its threads') are left as they are.
//
// No C runtime, no import library: it is built with `clang -shared -nostdlib` (lib/uv-scope.cjs), and finds kernel32's
// and Node's functions itself, through the process's loader list and the export tables.

typedef unsigned long long u64;
typedef long long i64;
typedef unsigned int u32;
typedef unsigned short u16;
typedef unsigned char u8;
typedef u64 size_t;
typedef i64 ssize_t;
#define NULL ((void *)0)

// ---- Node-API, as much as is used ----
typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_callback_info__ *napi_callback_info;
typedef struct napi_handle_scope__ *napi_handle_scope;
typedef int napi_status;
typedef napi_value (*napi_callback)(napi_env, napi_callback_info);
typedef struct uv_loop_s uv_loop_t;

static napi_status (*p_open_scope)(napi_env, napi_handle_scope *);
static napi_status (*p_close_scope)(napi_env, napi_handle_scope);
static napi_status (*p_get_loop)(napi_env, uv_loop_t **);
static napi_status (*p_create_function)(napi_env, const char *, size_t, napi_callback, void *, napi_value *);
static napi_status (*p_set_named)(napi_env, napi_value, const char *, napi_value);
static napi_status (*p_get_cb_info)(napi_env, napi_callback_info, size_t *, napi_value *, napi_value *, void **);
static napi_status (*p_get_string_utf16)(napi_env, napi_value, u16 *, size_t, size_t *);
static napi_status (*p_create_int32)(napi_env, int, napi_value *);

static napi_env main_env;
static uv_loop_t *main_loop;

// ---- The loader's structures (64-bit Windows) ----
typedef struct {
  u16 Length, MaximumLength;
  u32 pad;
  u16 *Buffer;
} UNICODE_STRING;
typedef struct LIST_ENTRY {
  struct LIST_ENTRY *Flink, *Blink;
} LIST_ENTRY;
typedef struct {
  LIST_ENTRY InLoadOrderLinks, InMemoryOrderLinks, InInitializationOrderLinks;
  void *DllBase, *EntryPoint;
  u32 SizeOfImage, pad;
  UNICODE_STRING FullDllName, BaseDllName;
} LDR_ENTRY;
typedef struct {
  u32 Length;
  u8 Initialized, pad[3];
  void *SsHandle;
  LIST_ENTRY InLoadOrderModuleList;
} PEB_LDR;
typedef struct {
  u8 pad0[0x10];
  void *ImageBaseAddress;
  PEB_LDR *Ldr;
} PEB;

static PEB *peb(void) {
  PEB *p;
  __asm__("movq %%gs:0x60, %0" : "=r"(p));
  return p;
}

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int same_ascii(const char *a, const char *b) {
  for (; *a && *b; a++, b++)
    if (lower((u8)*a) != lower((u8)*b)) return 0;
  return *a == *b;
}
static int same_name(const UNICODE_STRING *s, const char *name) {
  size_t n = s->Length / 2, i = 0;
  for (; i < n && name[i]; i++)
    if (lower(s->Buffer[i]) != lower((u8)name[i])) return 0;
  return i == n && !name[i];
}
static int ends_with(const char *s, const char *tail) {
  size_t a = 0, b = 0;
  while (s[a]) a++;
  while (tail[b]) b++;
  return a >= b && same_ascii(s + a - b, tail);
}

// ---- PE images ----
static u8 *directory(u8 *base, int index, u32 *size) {
  u8 *nt = base + *(u32 *)(base + 0x3c);
  // (The optional header of PE32+ starts at +0x18; its data directories at +0x70.)
  u32 *dir = (u32 *)(nt + 0x18 + 0x70 + index * 8);
  if (size) *size = dir[1];
  return dir[0] ? base + dir[0] : NULL;
}

static void *find_export(u8 *base, const char *name) {
  u32 size;
  u8 *ex = directory(base, 0, &size);
  if (!ex) return NULL;
  u32 count = *(u32 *)(ex + 0x18);
  u32 *names = (u32 *)(base + *(u32 *)(ex + 0x20));
  u16 *ordinals = (u16 *)(base + *(u32 *)(ex + 0x24));
  u32 *functions = (u32 *)(base + *(u32 *)(ex + 0x1c));
  for (u32 i = 0; i < count; i++) {
    const char *n = (const char *)(base + names[i]);
    const char *a = n, *b = name;
    while (*a && *a == *b) a++, b++;
    if (*a == *b) {
      u8 *f = base + functions[ordinals[i]];
      if (f >= ex && f < ex + size) return NULL;  // a forwarder: not followed
      return f;
    }
  }
  return NULL;
}

static u8 *module_named(const char *name) {
  LIST_ENTRY *head = &peb()->Ldr->InLoadOrderModuleList;
  for (LIST_ENTRY *e = head->Flink; e != head; e = e->Flink) {
    LDR_ENTRY *m = (LDR_ENTRY *)e;
    if (same_name(&m->BaseDllName, name)) return (u8 *)m->DllBase;
  }
  return NULL;
}

static void *(*p_LoadLibraryExW)(const u16 *, void *, u32);
static int (*p_VirtualProtect)(void *, size_t, u32, u32 *);

static int kernel(void) {
  if (p_LoadLibraryExW) return 1;
  u8 *k = module_named("kernel32.dll");
  if (!k) return 0;
  p_LoadLibraryExW = (void *(*)(const u16 *, void *, u32))find_export(k, "LoadLibraryExW");
  p_VirtualProtect = (int (*)(void *, size_t, u32, u32 *))find_export(k, "VirtualProtect");
  return p_LoadLibraryExW && p_VirtualProtect;
}

// ---- What the wrappers remember: a callback by (pointer, kind) ----
enum { K_ASYNC = 1, K_TIMER, K_CLOSE, K_ALLOC, K_READ, K_WRITE, K_FS_EVENT, K_CONNECT, K_WORK, K_POLL, K_CHECK, K_IDLE, K_PREPARE, K_SIGNAL };
#define SLOTS 16384
static struct {
  void *key;
  u64 kind;  // 0 free, ~0 removed
  void *cb;
} table[SLOTS];

static u64 hash(void *key, u64 kind) {
  u64 h = ((u64)key >> 3) * 0x9E3779B97F4A7C15ull ^ kind * 0xC2B2AE3D27D4EB4Full;
  return (h >> 17) % SLOTS;
}
static void remember(void *key, u64 kind, void *cb) {
  u64 h = hash(key, kind), spot = SLOTS;
  for (u64 i = 0; i < SLOTS; i++, h = (h + 1) % SLOTS) {
    if (table[h].kind == kind && table[h].key == key) {
      table[h].cb = cb;
      return;
    }
    if (table[h].kind == ~0ull && spot == SLOTS) spot = h;
    if (table[h].kind == 0) {
      if (spot == SLOTS) spot = h;
      break;
    }
  }
  if (spot == SLOTS) return;  // (full: the callback stays unknown, and is not called)
  table[spot].key = key;
  table[spot].kind = kind;
  table[spot].cb = cb;
}
static void *recall(void *key, u64 kind, int forget) {
  u64 h = hash(key, kind);
  for (u64 i = 0; i < SLOTS; i++, h = (h + 1) % SLOTS) {
    if (table[h].kind == 0) return NULL;
    if (table[h].kind == kind && table[h].key == key) {
      void *cb = table[h].cb;
      if (forget) table[h].kind = ~0ull, table[h].key = NULL;
      return cb;
    }
  }
  return NULL;
}
static void forget_handle(void *key) {
  for (u64 k = K_ASYNC; k <= K_SIGNAL; k++)
    if (k != K_CLOSE) recall(key, k, 1);
}

// (Every uv handle starts with `void *data; uv_loop_t *loop;`; a uv_write_t's and uv_connect_t's stream is given.)
static int on_main(void *handle) { return handle && main_loop && ((uv_loop_t **)handle)[1] == main_loop; }

#define IN_SCOPE(call)                                         \
  do {                                                         \
    napi_handle_scope scope = NULL;                            \
    int opened = p_open_scope(main_env, &scope) == 0;          \
    call;                                                      \
    if (opened) p_close_scope(main_env, scope);                \
  } while (0)

typedef void (*cb1)(void *);
typedef void (*cb_status)(void *, int);

// ---- The wrappers ----
static int (*r_async_init)(uv_loop_t *, void *, cb1);
static void t_async(void *h) {
  cb1 cb = (cb1)recall(h, K_ASYNC, 0);
  if (cb) IN_SCOPE(cb(h));
}
static int w_async_init(uv_loop_t *loop, void *h, cb1 cb) {
  if (loop != main_loop || !cb) return r_async_init(loop, h, cb);
  remember(h, K_ASYNC, (void *)cb);
  return r_async_init(loop, h, t_async);
}

static int (*r_timer_start)(void *, cb1, u64, u64);
static void t_timer(void *h) {
  cb1 cb = (cb1)recall(h, K_TIMER, 0);
  if (cb) IN_SCOPE(cb(h));
}
static int w_timer_start(void *h, cb1 cb, u64 timeout, u64 repeat) {
  if (!on_main(h) || !cb) return r_timer_start(h, cb, timeout, repeat);
  remember(h, K_TIMER, (void *)cb);
  return r_timer_start(h, t_timer, timeout, repeat);
}

static void (*r_close)(void *, cb1);
static void t_close(void *h) {
  cb1 cb = (cb1)recall(h, K_CLOSE, 1);
  forget_handle(h);
  if (cb) IN_SCOPE(cb(h));
}
static void w_close(void *h, cb1 cb) {
  if (!on_main(h)) {
    r_close(h, cb);
    return;
  }
  remember(h, K_CLOSE, (void *)cb);
  r_close(h, t_close);
}

typedef void (*alloc_cb)(void *, size_t, void *);
typedef void (*read_cb)(void *, ssize_t, const void *);
static int (*r_read_start)(void *, alloc_cb, read_cb);
static void t_alloc(void *h, size_t n, void *buf) {
  alloc_cb cb = (alloc_cb)recall(h, K_ALLOC, 0);
  if (cb) IN_SCOPE(cb(h, n, buf));
}
static void t_read(void *h, ssize_t n, const void *buf) {
  read_cb cb = (read_cb)recall(h, K_READ, 0);
  if (cb) IN_SCOPE(cb(h, n, buf));
}
static int w_read_start(void *h, alloc_cb a, read_cb r) {
  if (!on_main(h) || !a || !r) return r_read_start(h, a, r);
  remember(h, K_ALLOC, (void *)a);
  remember(h, K_READ, (void *)r);
  return r_read_start(h, t_alloc, t_read);
}

static int (*r_write)(void *, void *, const void *, u32, cb_status);
static void t_write(void *req, int status) {
  cb_status cb = (cb_status)recall(req, K_WRITE, 1);
  if (cb) IN_SCOPE(cb(req, status));
}
static int w_write(void *req, void *stream, const void *bufs, u32 n, cb_status cb) {
  if (!on_main(stream) || !cb) return r_write(req, stream, bufs, n, cb);
  remember(req, K_WRITE, (void *)cb);
  int r = r_write(req, stream, bufs, n, t_write);
  if (r != 0) recall(req, K_WRITE, 1);
  return r;
}

typedef void (*fs_event_cb)(void *, const char *, int, int);
static int (*r_fs_event_start)(void *, fs_event_cb, const char *, u32);
static void t_fs_event(void *h, const char *file, int events, int status) {
  fs_event_cb cb = (fs_event_cb)recall(h, K_FS_EVENT, 0);
  if (cb) IN_SCOPE(cb(h, file, events, status));
}
static int w_fs_event_start(void *h, fs_event_cb cb, const char *p, u32 flags) {
  if (!on_main(h) || !cb) return r_fs_event_start(h, cb, p, flags);
  remember(h, K_FS_EVENT, (void *)cb);
  return r_fs_event_start(h, t_fs_event, p, flags);
}

static void (*r_pipe_connect)(void *, void *, const char *, cb_status);
static void t_connect(void *req, int status) {
  cb_status cb = (cb_status)recall(req, K_CONNECT, 1);
  if (cb) IN_SCOPE(cb(req, status));
}
static void w_pipe_connect(void *req, void *pipe, const char *name, cb_status cb) {
  if (!on_main(pipe) || !cb) {
    r_pipe_connect(req, pipe, name, cb);
    return;
  }
  remember(req, K_CONNECT, (void *)cb);
  r_pipe_connect(req, pipe, name, t_connect);
}

static int (*r_queue_work)(uv_loop_t *, void *, cb1, cb_status);
static void t_work(void *req, int status) {
  cb_status cb = (cb_status)recall(req, K_WORK, 1);
  if (cb) IN_SCOPE(cb(req, status));
}
static int w_queue_work(uv_loop_t *loop, void *req, cb1 work, cb_status after) {
  if (loop != main_loop || !after) return r_queue_work(loop, req, work, after);
  remember(req, K_WORK, (void *)after);
  int r = r_queue_work(loop, req, work, t_work);
  if (r != 0) recall(req, K_WORK, 1);
  return r;
}

typedef void (*poll_cb)(void *, int, int);
static int (*r_poll_start)(void *, int, poll_cb);
static void t_poll(void *h, int status, int events) {
  poll_cb cb = (poll_cb)recall(h, K_POLL, 0);
  if (cb) IN_SCOPE(cb(h, status, events));
}
static int w_poll_start(void *h, int events, poll_cb cb) {
  if (!on_main(h) || !cb) return r_poll_start(h, events, cb);
  remember(h, K_POLL, (void *)cb);
  return r_poll_start(h, events, t_poll);
}

#define SIMPLE_START(name, KIND)                                \
  static int (*r_##name)(void *, cb1);                          \
  static void t_##name(void *h) {                               \
    cb1 cb = (cb1)recall(h, KIND, 0);                           \
    if (cb) IN_SCOPE(cb(h));                                    \
  }                                                             \
  static int w_##name(void *h, cb1 cb) {                        \
    if (!on_main(h) || !cb) return r_##name(h, cb);             \
    remember(h, KIND, (void *)cb);                              \
    return r_##name(h, t_##name);                               \
  }
SIMPLE_START(check_start, K_CHECK)
SIMPLE_START(idle_start, K_IDLE)
SIMPLE_START(prepare_start, K_PREPARE)

typedef void (*signal_cb)(void *, int);
static int (*r_signal_start)(void *, signal_cb, int);
static void t_signal(void *h, int signum) {
  signal_cb cb = (signal_cb)recall(h, K_SIGNAL, 0);
  if (cb) IN_SCOPE(cb(h, signum));
}
static int w_signal_start(void *h, signal_cb cb, int signum) {
  if (!on_main(h) || !cb) return r_signal_start(h, cb, signum);
  remember(h, K_SIGNAL, (void *)cb);
  return r_signal_start(h, t_signal, signum);
}

static struct {
  const char *name;
  void **real;
  void *wrapper;
} wrapped[] = {
    {"uv_async_init", (void **)&r_async_init, (void *)w_async_init},
    {"uv_timer_start", (void **)&r_timer_start, (void *)w_timer_start},
    {"uv_close", (void **)&r_close, (void *)w_close},
    {"uv_read_start", (void **)&r_read_start, (void *)w_read_start},
    {"uv_write", (void **)&r_write, (void *)w_write},
    {"uv_fs_event_start", (void **)&r_fs_event_start, (void *)w_fs_event_start},
    {"uv_pipe_connect", (void **)&r_pipe_connect, (void *)w_pipe_connect},
    {"uv_queue_work", (void **)&r_queue_work, (void *)w_queue_work},
    {"uv_poll_start", (void **)&r_poll_start, (void *)w_poll_start},
    {"uv_check_start", (void **)&r_check_start, (void *)w_check_start},
    {"uv_idle_start", (void **)&r_idle_start, (void *)w_idle_start},
    {"uv_prepare_start", (void **)&r_prepare_start, (void *)w_prepare_start},
    {"uv_signal_start", (void **)&r_signal_start, (void *)w_signal_start},
};
#define WRAPPED (sizeof(wrapped) / sizeof(wrapped[0]))

// (The library an addon imports Node from: node.exe as node-gyp's delay-load hook names it, the host's executable,
// Node as a library.)
static int names_node(const char *dll) { return ends_with(dll, ".exe") || same_ascii(dll, "node.dll") || same_ascii(dll, "libnode.dll"); }

/** Points `base`'s imports (`names` the names' table, `slots` the addresses') of the wrapped functions at the wrappers. */
static int point(u8 *base, u64 *names, u64 *slots) {
  int count = 0;
  for (; *names; names++, slots++) {
    if (*names >> 63) continue;  // by ordinal
    const char *name = (const char *)(base + (u32)*names + 2);
    for (u64 i = 0; i < WRAPPED; i++) {
      if (!*wrapped[i].real || !same_ascii(name, wrapped[i].name)) continue;
      u32 old;
      if (p_VirtualProtect(slots, 8, 0x04 /* PAGE_READWRITE */, &old)) {
        *slots = (u64)wrapped[i].wrapper;
        p_VirtualProtect(slots, 8, old, &old);
        count++;
      }
    }
  }
  return count;
}

static int patch(u8 *base) {
  int count = 0;
  u32 size;
  u8 *imports = directory(base, 1, &size);
  for (u32 *d = (u32 *)imports; d && d[3]; d += 5)
    if (names_node((const char *)(base + d[3]))) count += point(base, (u64 *)(base + (d[0] ? d[0] : d[4])), (u64 *)(base + d[4]));
  u8 *delayed = directory(base, 13, &size);
  for (u32 *d = (u32 *)delayed; d && d[1]; d += 8)
    if ((d[0] & 1) && names_node((const char *)(base + d[1]))) count += point(base, (u64 *)(base + d[4]), (u64 *)(base + d[3]));
  return count;
}

/** prepare(path): the addon's library loaded, its imports of libuv pointed at the wrappers; how many were. */
static napi_value prepare(napi_env env, napi_callback_info info) {
  size_t argc = 1, len = 0;
  napi_value arg, result;
  static u16 file[32768];
  p_get_cb_info(env, info, &argc, &arg, NULL, NULL);
  int count = -1;
  if (argc == 1 && p_get_string_utf16(env, arg, file, 32768, &len) == 0 && kernel()) {
    // (LOAD_WITH_ALTERED_SEARCH_PATH, as Node loads an addon: its folder is searched for its own libraries.)
    u8 *base = (u8 *)p_LoadLibraryExW(file, NULL, 0x8);
    count = base ? patch(base) : -1;
  }
  p_create_int32(env, count, &result);
  return result;
}

__declspec(dllexport) napi_value napi_register_module_v1(napi_env env, napi_value exports) {
  u8 *host = (u8 *)peb()->ImageBaseAddress;
  p_open_scope = (napi_status(*)(napi_env, napi_handle_scope *))find_export(host, "napi_open_handle_scope");
  p_close_scope = (napi_status(*)(napi_env, napi_handle_scope))find_export(host, "napi_close_handle_scope");
  p_get_loop = (napi_status(*)(napi_env, uv_loop_t **))find_export(host, "napi_get_uv_event_loop");
  p_create_function = (napi_status(*)(napi_env, const char *, size_t, napi_callback, void *, napi_value *))find_export(host, "napi_create_function");
  p_set_named = (napi_status(*)(napi_env, napi_value, const char *, napi_value))find_export(host, "napi_set_named_property");
  p_get_cb_info = (napi_status(*)(napi_env, napi_callback_info, size_t *, napi_value *, napi_value *, void **))find_export(host, "napi_get_cb_info");
  p_get_string_utf16 = (napi_status(*)(napi_env, napi_value, u16 *, size_t, size_t *))find_export(host, "napi_get_value_string_utf16");
  p_create_int32 = (napi_status(*)(napi_env, int, napi_value *))find_export(host, "napi_create_int32");
  if (!p_open_scope || !p_close_scope || !p_get_loop || !p_create_function || !p_set_named || !p_get_cb_info || !p_get_string_utf16 || !p_create_int32) return exports;
  if (!main_env) {
    main_env = env;
    p_get_loop(env, &main_loop);
    for (u64 i = 0; i < WRAPPED; i++) *wrapped[i].real = find_export(host, wrapped[i].name);
  }
  napi_value fn;
  if (p_create_function(env, "prepare", 7, prepare, NULL, &fn) == 0) p_set_named(env, exports, "prepare", fn);
  return exports;
}

__declspec(dllexport) int node_api_module_get_api_version_v1(void) { return 8; }
