/*
 * lfnet.h: LilyFrame's C ABI over Chromium's network stack (//net), version 1.
 *
 * One ABI for every consumer: the lilyframe_cronet crate (the JS bridge's transport and lilyframe-cronet-service,
 * which unbound-electron speaks to) and FrogEngine (P/Invoke). The library that exports it is built from Chrome
 * stable's tag with this directory placed at src/lilyframe/net (docs/cronet.md, "The trusted build path"). A stand-in
 * of the same functions, over plain HTTP/1.1, serves the consumers' tests (native/lilyframe-cronet/src/testing.rs).
 *
 * The rules every function follows:
 *
 * - Chromium's own results. A negative return is one of Chromium's net errors, as net/base/net_error_list.h numbers
 *   it (-102 connection refused, -105 name not resolved, -2xx certificate errors...), never a translation.
 * - Strings are UTF-8, NUL-terminated where they are `const char*` alone, counted where a length goes with them.
 *   Header names and values are byte strings: any byte but NUL, CR and LF, counted, possibly empty.
 * - Structures passed in start with `size`, the caller's `sizeof`: the library reads no field past it, so a consumer
 *   built against an older header keeps working. A field left zero means Chromium's default.
 * - Every function may be called from any thread. A request's waits (lfnet_request_wait_head, lfnet_request_read)
 *   are made by one thread at a time; lfnet_request_cancel may come from any thread at any time, also during a wait.
 * - What a function returns by pointer belongs to the library and lives as long as its owner (the request, or the
 *   library for static strings).
 *
 * What the library does not do:
 *
 * - It has no user agent of its own, and no option to set one. A request carries the caller's own User-Agent header,
 *   or none. Nothing in this ABI makes the engine claim to be something it is not.
 * - It keeps no cookies and sends none: the Cookie header is the caller's, every Set-Cookie line comes back.
 * - It follows no redirect: a 3xx is a head with its status and its absolute Location, and the request ends there.
 *   Every consumer follows redirects itself, after its own checks.
 * - It turns no certificate check off. A failed verification is one of Chromium's -2xx errors.
 * - It asks for no credentials: a 401 or 407 is a head like any other, and a client certificate request fails the
 *   request with ERR_SSL_CLIENT_AUTH_CERT_NEEDED (-110).
 *
 * Version 2 (designed in docs/cronet.md, not here yet): WebSocket over net/websockets, a certificate verifier the
 * caller consults (Electron's setCertificateVerifyProc), streamed uploads.
 */

#ifndef LILYFRAME_NET_LFNET_H_
#define LILYFRAME_NET_LFNET_H_

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#if defined(LFNET_IMPLEMENTATION)
#define LFNET_EXPORT __declspec(dllexport)
#else
#define LFNET_EXPORT __declspec(dllimport)
#endif
#else
#define LFNET_EXPORT __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* The version this header describes. A consumer refuses a library whose lfnet_abi_version() differs. */
#define LFNET_ABI_VERSION 1u

/* Results that are not errors. Every negative result is a Chromium net error. */
#define LFNET_OK 0
/* The wait's time passed and nothing changed. */
#define LFNET_PENDING 1
/* The request is connected and waits for lfnet_request_resume (LFNET_REQUEST_PAUSE_ON_CONNECT). */
#define LFNET_CONNECTED 2
/* More of the request's body went out: lfnet_request_upload_progress says how much. */
#define LFNET_UPLOAD_PROGRESS 3
/* lfnet_engine_destroy: requests of this engine are still alive, nothing was destroyed. */
#define LFNET_BUSY 4

/* A wait with no time limit. */
#define LFNET_WAIT_FOREVER 0xFFFFFFFFu

/* ---- The library ---- */

/* LFNET_ABI_VERSION as the library was built. */
LFNET_EXPORT uint32_t lfnet_abi_version(void);

/* Chromium's version the library was built from, for example "159.0.8154.34". */
LFNET_EXPORT const char* lfnet_chromium_version(void);

/* Chromium's name of a net error without its "net::" prefix ("ERR_CONNECTION_REFUSED" for -102), or NULL for a
 * number Chromium does not define. */
LFNET_EXPORT const char* lfnet_error_name(int net_error);

/* ---- Engines ---- */

typedef struct lfnet_engine lfnet_engine;

/* lfnet_engine_options.flags: each one turns off something Chromium has on. */
#define LFNET_ENGINE_NO_HTTP2 0x1u
#define LFNET_ENGINE_NO_QUIC 0x2u
#define LFNET_ENGINE_NO_BROTLI 0x4u
#define LFNET_ENGINE_NO_ZSTD 0x8u

/* lfnet_engine_options.proxy_mode */
#define LFNET_PROXY_SYSTEM 0u /* the system's settings and PAC script, as Chrome does */
#define LFNET_PROXY_DIRECT 1u /* no proxy */
#define LFNET_PROXY_FIXED 2u  /* proxy_rules and proxy_bypass, in Chromium's syntax (Electron's proxyRules) */
#define LFNET_PROXY_PAC 3u    /* the PAC script at pac_url */

/* lfnet_engine_options.cache_mode */
#define LFNET_CACHE_NONE 0u
#define LFNET_CACHE_MEMORY 1u /* up to cache_max_bytes */
#define LFNET_CACHE_DISK 2u   /* under storage_path, up to cache_max_bytes */

typedef struct lfnet_engine_options {
  uint32_t size;        /* sizeof(lfnet_engine_options) */
  uint32_t flags;       /* LFNET_ENGINE_NO_* */
  uint32_t proxy_mode;  /* LFNET_PROXY_* */
  uint32_t cache_mode;  /* LFNET_CACHE_* */
  const char* proxy_rules;  /* LFNET_PROXY_FIXED: "https=proxy:443;http=proxy:80", "socks5://host:1080"... */
  const char* proxy_bypass; /* LFNET_PROXY_FIXED: "localhost;*.example.com", or NULL */
  const char* pac_url;      /* LFNET_PROXY_PAC */
  /* A directory the engine keeps its state in (the disk cache, and the HSTS entries servers set, so that the next run
   * goes straight to https:), or NULL for none. */
  const char* storage_path;
  uint64_t cache_max_bytes; /* 0: Chromium's default size */
} lfnet_engine_options;

/* Starts an engine: one Chromium network context (connection pools, QUIC sessions, the cache), on the library's
 * network thread. `options` NULL means every default. On failure, returns a net error and writes why into `error`
 * (UTF-8, NUL-terminated, cut to `error_capacity`) when it is not NULL. */
LFNET_EXPORT int lfnet_engine_create(const lfnet_engine_options* options,
                                     lfnet_engine** engine,
                                     char* error,
                                     size_t error_capacity);

/* Stops an engine. Every request it started must have been destroyed first: otherwise LFNET_BUSY, and nothing
 * happens. */
LFNET_EXPORT int lfnet_engine_destroy(lfnet_engine* engine);

/* ---- Requests: one hop each ---- */

typedef struct lfnet_request lfnet_request;

/* A header, both ways: a byte string name and value, counted. The value may be empty. */
typedef struct lfnet_header {
  const char* name;
  size_t name_len;
  const char* value;
  size_t value_len;
} lfnet_header;

/* lfnet_request_options.flags */
/* Stop after connecting, before anything is sent: lfnet_request_wait_head returns LFNET_CONNECTED, the caller checks
 * lfnet_request_endpoint (the local network check, DNS rebinding) and calls lfnet_request_resume. Comes again for
 * each connection the request uses (a retry on another one). */
#define LFNET_REQUEST_PAUSE_ON_CONNECT 0x1u
/* Neither read the HTTP cache nor write it. */
#define LFNET_REQUEST_BYPASS_CACHE 0x2u

typedef struct lfnet_request_options {
  uint32_t size;    /* sizeof(lfnet_request_options) */
  uint32_t flags;   /* LFNET_REQUEST_* */
  const char* url;  /* absolute http: or https: */
  const char* method;  /* a token; NULL means GET */
  /* What goes out beside Chromium's own transport headers (Host, Connection, Content-Length, Accept-Encoding), in
   * order. A name given more than once goes out once, where it first came, its values joined by ", " ("; " for
   * Cookie), as HTTP reads them anyway: Chromium keeps one value per name. Referer is the exception: Chromium writes
   * it itself, after the others, from an absolute http: or https: URL without credentials, given once, whose
   * fragment it leaves out (URLRequest::SetReferrer). The referrer policy is the caller's: the library clears no
   * Referer, from an https: page on an http: request included. */
  const lfnet_header* headers;
  size_t header_count;
  const void* body;  /* copied before lfnet_request_start returns */
  size_t body_len;
  /* Called each time the request has news (connected, upload progress, head, data, end, error), so that an
   * asynchronous consumer can wait on its own terms: on the library's network thread, or on the thread that calls
   * lfnet_request_cancel. It must return quickly, take no lock that thread may hold, and call no lfnet_* function.
   * Not called once lfnet_request_destroy has returned, nor while it runs. NULL: none. */
  void (*notify)(void* context);
  void* notify_context;
} lfnet_request_options;

/* Starts a request. Refused before anything goes out, with a net error and why in `error`: ERR_INVALID_URL (-300),
 * ERR_DISALLOWED_URL_SCHEME (-301), ERR_INVALID_ARGUMENT (-4) for a method or a header that is not one, for a header
 * the transport writes itself and would take from the caller (Host, Connection, Content-Length, Transfer-Encoding,
 * Keep-Alive, Proxy-Connection, TE, Trailer, Upgrade): the request's framing is Chromium's, or for a Referer that
 * breaks the rule above. */
LFNET_EXPORT int lfnet_request_start(lfnet_engine* engine,
                                     const lfnet_request_options* options,
                                     lfnet_request** request,
                                     char* error,
                                     size_t error_capacity);

/* Waits up to `timeout_ms` (LFNET_WAIT_FOREVER, or 0 to look without waiting) for the response's head. Returns
 * LFNET_OK once the head is here (lfnet_request_head), LFNET_CONNECTED, LFNET_UPLOAD_PROGRESS, LFNET_PENDING, or the
 * net error that ended the request (ERR_ABORTED, -3, after lfnet_request_cancel). Progress not reported yet comes
 * before the head, so the last LFNET_UPLOAD_PROGRESS says how much of the body went out before the answer (all of
 * it, unless the server answered early). Once it returned LFNET_OK or an error, it returns the same again. */
LFNET_EXPORT int lfnet_request_wait_head(lfnet_request* request, uint32_t timeout_ms);

/* lfnet_endpoint.via: how the bytes come, as Chromium's net::TransportType says. With LFNET_PROXY_SYSTEM or a PAC
 * script, the proxy (or none) is chosen per URL, so only this says whose address the endpoint is. */
#define LFNET_VIA_DIRECT 0u           /* the server's own address */
#define LFNET_VIA_PROXY 1u            /* the proxy's address: the server's is not known to the library */
#define LFNET_VIA_CACHE 2u            /* the HTTP cache answers; the server's address when the entry was stored */
#define LFNET_VIA_CACHE_FROM_PROXY 3u /* the HTTP cache answers; the entry came through a proxy, whose address it is */

/* An address as connected to: IPv4 in the first four bytes of `address`. */
typedef struct lfnet_endpoint {
  uint8_t family;  /* 0 not known, 4 IPv4, 6 IPv6 */
  uint8_t via;     /* LFNET_VIA_* */
  uint16_t port;   /* host byte order */
  uint8_t address[16];
} lfnet_endpoint;

/* The address the request is connected to: LFNET_OK once known (from LFNET_CONNECTED, and with the head), else
 * LFNET_PENDING. Through a proxy, the proxy's address, and `via` says so. */
LFNET_EXPORT int lfnet_request_endpoint(lfnet_request* request, lfnet_endpoint* endpoint);

/* Answers LFNET_CONNECTED: LFNET_OK sends the request; a net error ends it with that error (the caller's choice, for
 * example ERR_BLOCKED_BY_CLIENT, -20). ERR_UNEXPECTED (-9) when the request is not waiting. */
LFNET_EXPORT int lfnet_request_resume(lfnet_request* request, int result);

/* How much of the body went out, of how much. */
LFNET_EXPORT int lfnet_request_upload_progress(lfnet_request* request, uint64_t* sent, uint64_t* total);

/* A counted byte string the library owns. `data` is NULL when there is none. */
typedef struct lfnet_bytes {
  const char* data;
  size_t len;
} lfnet_bytes;

/* The response's head, as Chromium received it (after decoding nothing: names and values as the server sent them). */
typedef struct lfnet_head {
  int32_t status;
  int32_t was_cached;  /* 1 when the HTTP cache answered */
  lfnet_bytes status_text;
  lfnet_bytes url;       /* this hop's URL */
  lfnet_bytes protocol;  /* "http/1.1", "h2", "h3"... (ALPN) */
  lfnet_bytes location;  /* a redirect's absolute target; data NULL when the status is not one */
  const lfnet_header* headers;  /* in order, repeated names repeated, Set-Cookie included */
  size_t header_count;
  lfnet_endpoint remote;  /* where the response came from */
} lfnet_head;

/* The head, once lfnet_request_wait_head returned LFNET_OK; NULL before. Lives as long as the request. */
LFNET_EXPORT const lfnet_head* lfnet_request_head(lfnet_request* request);

/* Reads the body, decoded (gzip, br, zstd as Chromium announced them), waiting up to `timeout_ms` for bytes. Returns
 * LFNET_OK with `*got` bytes, `*got` 0 meaning the end (a redirect's body is never read: its end comes at once);
 * LFNET_PENDING when the time passed; or the net error that ended the request. Before the head: ERR_UNEXPECTED (-9).
 * The library holds at most about 1 MiB the caller has not read: past it, it stops reading from the network. */
LFNET_EXPORT int lfnet_request_read(lfnet_request* request,
                                    void* buffer,
                                    size_t capacity,
                                    size_t* got,
                                    uint32_t timeout_ms);

/* The body's bytes received and not read yet. */
LFNET_EXPORT size_t lfnet_request_buffered(lfnet_request* request);

/* Ends the request with ERR_ABORTED (-3) unless it already ended: waits in progress return. Any thread, any number of
 * times, until lfnet_request_destroy. */
LFNET_EXPORT void lfnet_request_cancel(lfnet_request* request);

/* Cancels the request if it has not ended and frees it. Once, when no other call on it is in progress. */
LFNET_EXPORT void lfnet_request_destroy(lfnet_request* request);

#ifdef __cplusplus
}  // extern "C"
#endif

#endif  // LILYFRAME_NET_LFNET_H_
