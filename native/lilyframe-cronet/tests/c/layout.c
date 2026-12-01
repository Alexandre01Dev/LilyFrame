/* Prints the size of each lfnet.h structure and the offset of each field, for tests/abi.rs to compare with the Rust
 * mirror in src/api.rs. Compiled as C and as C++. */
#include <stddef.h>
#include <stdio.h>

#include "lfnet.h"

#define SIZE(t) printf("size %s %zu\n", #t, sizeof(t))
#define FIELD(t, f) printf("offset %s.%s %zu\n", #t, #f, offsetof(t, f))
/* Every constant the header defines: tests/abi.rs also checks that none is missing here. */
#define CONSTANT(c) printf("constant %s %llu\n", #c, (unsigned long long)(c))

int main(void) {
  SIZE(lfnet_engine_options);
  FIELD(lfnet_engine_options, size);
  FIELD(lfnet_engine_options, flags);
  FIELD(lfnet_engine_options, proxy_mode);
  FIELD(lfnet_engine_options, cache_mode);
  FIELD(lfnet_engine_options, proxy_rules);
  FIELD(lfnet_engine_options, proxy_bypass);
  FIELD(lfnet_engine_options, pac_url);
  FIELD(lfnet_engine_options, storage_path);
  FIELD(lfnet_engine_options, cache_max_bytes);
  SIZE(lfnet_header);
  FIELD(lfnet_header, name);
  FIELD(lfnet_header, name_len);
  FIELD(lfnet_header, value);
  FIELD(lfnet_header, value_len);
  SIZE(lfnet_request_options);
  FIELD(lfnet_request_options, size);
  FIELD(lfnet_request_options, flags);
  FIELD(lfnet_request_options, url);
  FIELD(lfnet_request_options, method);
  FIELD(lfnet_request_options, headers);
  FIELD(lfnet_request_options, header_count);
  FIELD(lfnet_request_options, body);
  FIELD(lfnet_request_options, body_len);
  FIELD(lfnet_request_options, notify);
  FIELD(lfnet_request_options, notify_context);
  SIZE(lfnet_endpoint);
  FIELD(lfnet_endpoint, family);
  FIELD(lfnet_endpoint, via);
  FIELD(lfnet_endpoint, port);
  FIELD(lfnet_endpoint, address);
  SIZE(lfnet_bytes);
  FIELD(lfnet_bytes, data);
  FIELD(lfnet_bytes, len);
  SIZE(lfnet_head);
  FIELD(lfnet_head, status);
  FIELD(lfnet_head, was_cached);
  FIELD(lfnet_head, status_text);
  FIELD(lfnet_head, url);
  FIELD(lfnet_head, protocol);
  FIELD(lfnet_head, location);
  FIELD(lfnet_head, headers);
  FIELD(lfnet_head, header_count);
  FIELD(lfnet_head, remote);
  CONSTANT(LFNET_ABI_VERSION);
  CONSTANT(LFNET_OK);
  CONSTANT(LFNET_PENDING);
  CONSTANT(LFNET_CONNECTED);
  CONSTANT(LFNET_UPLOAD_PROGRESS);
  CONSTANT(LFNET_BUSY);
  CONSTANT(LFNET_WAIT_FOREVER);
  CONSTANT(LFNET_ENGINE_NO_HTTP2);
  CONSTANT(LFNET_ENGINE_NO_QUIC);
  CONSTANT(LFNET_ENGINE_NO_BROTLI);
  CONSTANT(LFNET_ENGINE_NO_ZSTD);
  CONSTANT(LFNET_PROXY_SYSTEM);
  CONSTANT(LFNET_PROXY_DIRECT);
  CONSTANT(LFNET_PROXY_FIXED);
  CONSTANT(LFNET_PROXY_PAC);
  CONSTANT(LFNET_CACHE_NONE);
  CONSTANT(LFNET_CACHE_MEMORY);
  CONSTANT(LFNET_CACHE_DISK);
  CONSTANT(LFNET_REQUEST_PAUSE_ON_CONNECT);
  CONSTANT(LFNET_REQUEST_BYPASS_CACHE);
  CONSTANT(LFNET_VIA_DIRECT);
  CONSTANT(LFNET_VIA_PROXY);
  CONSTANT(LFNET_VIA_CACHE);
  CONSTANT(LFNET_VIA_CACHE_FROM_PROXY);
  return 0;
}
