/* A consumer in C, as FrogEngine's P/Invoke will be: loads a library exporting lfnet.h by path (argv[1]), resolves
 * its functions by name, and sends one GET to http://127.0.0.1:<argv[2]>/smoke, pausing after the connection to check
 * the address. Prints what it saw, one fact per line, for tests/abi.rs. Exit status 0 when every call behaved. */
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "lfnet.h"

#define RESOLVE(name) \
  name##_t name = (name##_t)dlsym(library, #name); \
  if (!name) { printf("missing %s\n", #name); return 2; }

typedef uint32_t (*lfnet_abi_version_t)(void);
typedef const char* (*lfnet_chromium_version_t)(void);
typedef const char* (*lfnet_error_name_t)(int);
typedef int (*lfnet_engine_create_t)(const lfnet_engine_options*, lfnet_engine**, char*, size_t);
typedef int (*lfnet_engine_destroy_t)(lfnet_engine*);
typedef int (*lfnet_request_start_t)(lfnet_engine*, const lfnet_request_options*, lfnet_request**, char*, size_t);
typedef int (*lfnet_request_wait_head_t)(lfnet_request*, uint32_t);
typedef int (*lfnet_request_endpoint_t)(lfnet_request*, lfnet_endpoint*);
typedef int (*lfnet_request_resume_t)(lfnet_request*, int);
typedef const lfnet_head* (*lfnet_request_head_t)(lfnet_request*);
typedef int (*lfnet_request_read_t)(lfnet_request*, void*, size_t, size_t*, uint32_t);
typedef void (*lfnet_request_destroy_t)(lfnet_request*);

static volatile int notified = 0;
static void on_news(void* context) { (void)context; notified++; }

int main(int argc, char** argv) {
  if (argc != 3) return 2;
  void* library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!library) { printf("dlopen %s\n", dlerror()); return 2; }
  RESOLVE(lfnet_abi_version);
  RESOLVE(lfnet_chromium_version);
  RESOLVE(lfnet_error_name);
  RESOLVE(lfnet_engine_create);
  RESOLVE(lfnet_engine_destroy);
  RESOLVE(lfnet_request_start);
  RESOLVE(lfnet_request_wait_head);
  RESOLVE(lfnet_request_endpoint);
  RESOLVE(lfnet_request_resume);
  RESOLVE(lfnet_request_head);
  RESOLVE(lfnet_request_read);
  RESOLVE(lfnet_request_destroy);

  printf("abi %u\n", lfnet_abi_version());
  printf("chromium %s\n", lfnet_chromium_version());
  printf("name -102 %s\n", lfnet_error_name(-102));

  char error[256] = {0};
  lfnet_engine* engine = NULL;
  /* A consumer built against an older, shorter options structure: only `size` and `flags` known. */
  lfnet_engine_options options;
  memset(&options, 0, sizeof options);
  options.size = offsetof(lfnet_engine_options, proxy_mode);
  if (lfnet_engine_create(&options, &engine, error, sizeof error) != LFNET_OK) { printf("engine %s\n", error); return 1; }

  char url[64];
  snprintf(url, sizeof url, "http://127.0.0.1:%s/smoke", argv[2]);
  lfnet_header headers[2] = {{"Accept", 6, "text/plain", 10}, {"X-Empty", 7, "", 0}};
  lfnet_request_options request_options;
  memset(&request_options, 0, sizeof request_options);
  request_options.size = sizeof request_options;
  request_options.flags = LFNET_REQUEST_PAUSE_ON_CONNECT;
  request_options.url = url;
  request_options.headers = headers;
  request_options.header_count = 2;
  request_options.notify = on_news;
  lfnet_request* request = NULL;
  if (lfnet_request_start(engine, &request_options, &request, error, sizeof error) != LFNET_OK) { printf("start %s\n", error); return 1; }
  printf("busy %d\n", lfnet_engine_destroy(engine) == LFNET_BUSY);

  int r;
  while ((r = lfnet_request_wait_head(request, LFNET_WAIT_FOREVER)) != LFNET_OK) {
    if (r == LFNET_CONNECTED) {
      lfnet_endpoint at;
      if (lfnet_request_endpoint(request, &at) != LFNET_OK) return 1;
      printf("connected family %u %u.%u.%u.%u port %u\n", at.family, at.address[0], at.address[1], at.address[2], at.address[3], at.port);
      lfnet_request_resume(request, LFNET_OK);
    } else if (r < 0) {
      printf("failed %d %s\n", r, lfnet_error_name(r));
      return 1;
    }
  }
  const lfnet_head* head = lfnet_request_head(request);
  printf("status %d %.*s\n", head->status, (int)head->status_text.len, head->status_text.data);
  for (size_t i = 0; i < head->header_count; i++) {
    printf("header %.*s: %.*s\n", (int)head->headers[i].name_len, head->headers[i].name, (int)head->headers[i].value_len, head->headers[i].value);
  }
  printf("remote port %u\n", head->remote.port);
  char body[256];
  size_t total = 0, got = 0;
  while ((r = lfnet_request_read(request, body + total, sizeof body - total, &got, LFNET_WAIT_FOREVER)) == LFNET_OK && got > 0) total += got;
  if (r != LFNET_OK) { printf("read %d\n", r); return 1; }
  printf("body %.*s\n", (int)total, body);
  lfnet_request_destroy(request);
  int before = notified;
  printf("notified %d\n", before > 0);
  printf("destroyed %d\n", lfnet_engine_destroy(engine) == LFNET_OK);
  printf("quiet %d\n", notified == before);
  return 0;
}
