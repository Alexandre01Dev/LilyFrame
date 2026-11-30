# Chromium's network stack as a package: `lilyframe_cronet`

`lilyframe_cronet` is an optional Frog package. With it installed (`frog add lilyframe_cronet`), LilyFrame's network
requests go through Chromium's own network code (`//net`, packaged as Cronet): BoringSSL for TLS, HTTP/2, HTTP/3 over
QUIC, brotli and zstd, Chromium's connection pools and its error codes. This is the network Electron apps get, because
Electron runs Chromium's code. Without the package, the built-in network stays the default. Nothing changes for a
project that does not list it.

It serves both of LilyFrame's network consumers:

- **LilyFrame's own engine ("legacy")**: the JS bridge's `fetch`, `XMLHttpRequest` and `WebSocket`
  (`native/lilyframe-jsbridge/src/net/`), which FrogLight's plain pages use. Today their transport is the system's:
  WinHTTP on Windows and NSURLSession on macOS. Linux has none.
- **unbound-electron**: the main process answers its windows' requests (`native/unbound-electron/lib/electron/network.cjs`,
  `send()`), through Node's `fetch` (undici, OpenSSL) today.

**The rule this design keeps: the engine never pretends to be something it is not.** Using Chromium's real network
code is allowed: the traffic is then what Chromium's code makes, because it *is* Chromium's code, as in Electron.
Copying Chrome's TLS fingerprint onto another stack (curl-impersonate, utls) is excluded. So is any setting whose only
purpose is to look like Chrome. Concretely, the package never supplies a `User-Agent` value, client hints claiming a
browser brand, or a cipher list of its own. What goes on the wire is the caller's headers plus what Chromium's `//net`
adds by itself.

Contents: [Where the binaries come from](#where-the-binaries-come-from) ·
[The binding](#the-binding) · [Choosing the network at start-up](#choosing-the-network-at-start-up) ·
[What changes](#what-changes) · [The package and how it is found](#the-package-and-how-it-is-found) ·
[Test plan](#test-plan) · [Prototype](#prototype) · [Next steps](#next-steps)

## Where the binaries come from

### What exists (checked 2026-11-30)

**Upstream Chromium no longer has Cronet's C API.** `components/cronet/native` holds `cronet_c.h`, the generated
`cronet.idl_c.h` and its implementation (`engine.cc`, `url_request.cc`…). It was the only way to use Cronet outside
Android and iOS.

- It is still in Chromium 145 (`refs/branch-heads/7632`).
- It is gone from Chromium 146 (`7680`), 150 (`7871`), 154 (`8037`) and `main`.
- What remains in `components/cronet` is the Android library and `cronet_common` (`cronet_context.cc`,
  `cronet_url_request.cc`), the platform-neutral C++ the C API was a thin layer over.
- The build instructions on `main` name Android targets only (`cronet_package`, the sample and test APKs).
- `components/cronet/ios` had already gone before 145.

**Google publishes no desktop Cronet.** The public bucket `gs://chromium-cronet` holds three prefixes: `android/`,
`ios/` and `experimental/` (which itself holds `android/` and `ios/`). There is nothing for macOS, Windows or Linux.

**Community builds** all derive from NaiveProxy's build system. NaiveProxy is a proxy that runs a trimmed copy of
Chromium's source tree (`src/`, about 695 MB) with its own patches.

| Source | Chromium | Platforms | Licence | State | Size |
| --- | --- | --- | --- | --- | --- |
| [sleeyax/cronet-binaries](https://github.com/sleeyax/cronet-binaries) `v119.0.6045.66` | 119 (Nov 2023) | macOS arm64 and x64, Windows x64, x86 and arm64, Linux (many), OpenWrt, Android | BSD-3-Clause | **Archived** (Jan 2024) | Compressed: mac-arm64 21.4 MB, mac-x64 21.7 MB, win-x64 39.1 MB, linux-x64 38.3 MB |
| [SagerNet/cronet-go](https://github.com/SagerNet/cronet-go) `v150.0.7871.63-2` | 150 (Aug 2026) | Linux (8 architectures) and Windows (amd64, arm64) as shared libraries; **no macOS library** | Go bindings: GPL-3.0. The library is built from SagerNet/naiveproxy, BSD-3 | Active | `libcronet-windows-amd64.dll` 9.5 MB, `libcronet-linux-amd64.so` 11.9 MB |
| [klzgrad/naiveproxy](https://github.com/klzgrad/naiveproxy) `v154.0.8037.49-5` | 154 | Ships the `naive` proxy only; it stopped shipping Cronet after v106 (Nov 2022) | BSD-3-Clause | Active | — |
| pub.dev `cronet` (Dart), PyPI `python-cronet` | old | Dart: desktop binaries from 2021; Python: linux-x64 only | — | Unmaintained | — |

Two things rule each of them out for shipping:

- **Security updates.** None follows Chrome stable. A network stack behind by 4 to 35 major versions misses the
  security fixes for BoringSSL, QUIC and `//net` that Chrome ships every week.
- **Patches.** Every one carries NaiveProxy's patches. sleeyax lists them: the built-in certificate verifier instead
  of the system's, forced tunnelling for all sockets, padded `RST_STREAM` frames, higher socket limits, a fixed proxy
  from an experimental option, and more. That is no longer exactly Chromium's network, and a padded `RST_STREAM` is
  visible on the wire.

So **the shippable library has to be built by us, from upstream Chromium release tags.** sleeyax's v119 macOS build is
usable only to prototype the binding on this Mac against local test servers ([Prototype](#prototype)).

### Building it ourselves

What gets built is a shared library with a C ABI over Chromium's `//net`, from the Chrome stable release's tag. There
are two ways to get the C ABI.

1. **Carry Cronet's native layer.** Take `components/cronet/native` from Chromium 145 (BSD-3, about 20 files plus the
   IDL generator's output) into a directory of ours. Its `BUILD.gn` builds a `cronet` shared library over
   `//components/cronet:cronet_common`. Every Chromium release after 145 may break it, because `cronet_common` now
   evolves for Android only. We would fix that on each update.
2. **Write our own small C ABI over `//net`** (`lfnet_*`, a few hundred lines of C++ over `net::URLRequestContext`,
   `net::URLRequest` and `net::WebSocketChannel`). This is **the recommended way**, because it fits LilyFrame's needs
   where Cronet's API does not:
   - the address really connected to (`URLRequest::GetResponseRemoteEndpoint()`), which the bridge checks against the
     local network (audit E3) and Cronet's `UrlResponseInfo` does not carry;
   - WebSockets (`net/websockets`), which Cronet never exposed;
   - a certificate verifier the host can consult (Electron's `setCertificateVerifyProc`, the `certificate-error`
     event);
   - a proxy configuration set per session (Electron's `session.setProxy`);
   - empty header values, which Cronet refuses (`Cronet_RESULT_NULL_POINTER_HEADER_VALUE`) while HTTP allows them.

   It also depends on nothing Android-shaped. The Rust binding below is written against a narrow internal interface
   (`Transport`), so whether the library under it speaks `cronet_c.h` (the prototype) or `lfnet_*` (the product)
   changes one module.

Either way, **no file of Chromium's own tree is patched**: our directory is added beside it, and `//net` is built as
Chrome builds it. If a patch were ever needed, it would be listed in the package's provenance file ([below](#the-package-and-how-it-is-found)).

**Build arguments** are Cronet's own release arguments (`cr_cronet.py gn --release` as a starting point):
`is_official_build=true`, `is_component_build=false`, `use_platform_icu_alternatives=true` (no ICU),
`disable_file_support=true`, `enable_websockets=true` (option 2), `symbol_level=0`, plus `target_cpu`. zstd is behind
the base feature `EnableZstdV2`, off by default in Cronet's context (`cronet_context.cc`). Chrome turns it on, so our
library turns it on at start-up. That is Chromium's own code path, not an imitation.

**Machines and disk.** A full Chromium checkout is about 100 GB with history (`fetch --no-history` is about 35 GB),
far more than this Mac has free (3.5 GiB on 2026-11-30). Two ways around it:

- a build machine (or a large CI runner) per platform: macOS arm64 and x64 on a Mac, Windows on Windows, Linux in a
  container;
- NaiveProxy's approach: a trimmed source tree holding only what `//net` and its dependencies need (`gn desc` of the
  target lists them), made once per release on a large machine, then built on ordinary CI runners (a few GB).

NaiveProxy's CI builds this much of Chromium on ordinary GitHub runners for every release.

**Size.** The stripped shared libraries above are 8.4 to 12.4 MB each: Windows arm64 8.4 MB and amd64 9.5 MB, Linux
amd64 11.9 MB and arm64 12.4 MB. Expect about 10 MB per platform and architecture. A macOS universal library would be
about 20 MB, or 10 MB per architecture if the package ships both separately (the package's `native` lines are per
platform anyway).

**Licence.** Chromium's code is BSD-3-Clause ("The Chromium Authors"). The library also contains third-party code
under its own licences:

- BoringSSL: OpenSSL/ISC-style;
- QUICHE: BSD-3;
- zlib: zlib licence;
- brotli: MIT;
- zstd: BSD-3;
- abseil: Apache-2.0;
- protobuf: BSD-3;
- others, as `gn desc` lists them.

The package ships `LICENSE` (Chromium's) and `THIRD_PARTY_NOTICES`. The notices are generated for exactly the
library's dependencies by Chromium's own tool:
`tools/licenses/licenses.py license_file --gn-target <our target> --gn-out-dir out/Release`. Cronet's Android
packaging does the same (`components/cronet/license/`). Nothing is GPL.

**Updates and security fixes.**

- Chrome stable gets a new major version every 4 weeks and security respins in between, often weekly.
  `https://chromiumdash.appspot.com/fetch_releases?channel=Stable&platform=Mac` (and `Windows`, `Linux`) lists them
  with their tags.
- The package follows Chrome stable. A scheduled job checks that list every day. A new stable tag is built, tested
  ([Test plan](#test-plan)) and published as a new package version: `0.<major>.<build>.<patch>`, the Chromium version
  in the package's.
- A release whose notes name security fixes in `//net`, BoringSSL, QUICHE or a library the package carries is
  published within a few days. Others can wait for the next major.
- `frog add` and `frog install` take the newest version the project's range allows (`^0.154`), so a project gets
  fixes by `frog install` without changing its manifest.
- The package states its Chromium version. A host can warn when it is older than, say, two stable majors.
- Because no fork is involved, there is no merge work: an update is a rebuild of the new tag with our directory beside
  it, plus our C ABI fixed if `//net`'s interface changed.

## The binding

A Rust crate, `native/lilyframe-cronet` (library `lilyframe_cronet`), the way `lilyframe-jsbridge` is one. It has no
crate dependencies, the same rule as the bridge's network ("no crate"). It loads Chromium's library at run time with
`dlopen` / `LoadLibraryW` and resolves the functions it needs. **Nothing links against Chromium at build time**, so
LilyFrame builds and runs without the package.

What it gives:

- `Engine`: one Chromium context per process, started on first use. HTTP/2 and QUIC on, brotli on, zstd on (option 2),
  no HTTP cache in the first version, and **no user agent**: the engine's `user_agent` stays empty, and each request
  carries the caller's own `User-Agent` header or none.
- `Engine::send(request) -> (Head, Body)`: **one hop**, blocking the calling thread until the response's head, its
  body read in chunks after that. A redirect is a head with its 3xx status and its `Location`. The request is then
  cancelled and nothing is followed, because both consumers follow redirects themselves: the bridge checks its policy
  at each hop, and unbound-electron runs `webRequest` and cookies at each hop. Errors carry Chromium's own net error
  number (`-105`, `-202`…), not a translation.
- Cancellation from any thread. A timeout is the caller's.

How the two consumers reach it:

- **The JS bridge** links the crate as an `rlib` (a path dependency, behind the `net-cronet` cargo feature) and gets a
  third transport, `src/net/cronet.rs`. It has the same two functions as `winhttp.rs`, `apple.rs` and `none.rs`
  (`send` and `connect_socket`). Its requests already run on threads of their own and block there, which is what
  `Engine::send` does.
- **unbound-electron** talks to `lilyframe-cronet-service`, an executable of the crate: the network as a process of
  its own, as Chromium's network service is a process of its own beside the browser. The main process starts it once,
  on its first request to the network, and speaks to it over its standard input and output: one JSON line per
  message, then the body's bytes. This was chosen over a Node addon (N-API) for three reasons:
  - a crash in the network stays out of the app's main process, as in Chromium;
  - no N-API glue is needed (the crate takes no crates, and N-API from Rust without one means declaring and resolving
    about 25 `napi_*` functions by hand);
  - the same executable will later serve several FrogLight windows of one app, sharing one connection pool, one QUIC
    session cache and one HTTP cache, as Chromium's single network service does.

  A process costs some memory (Chromium's `//net` and a thread pool, about 10 to 20 MB to measure), and each message
  costs tens of microseconds, against network round trips of milliseconds.
- **The FrogEngine C# host** (later) gets the crate's C ABI (`lfcr_*`, cdylib), as it gets the bridge's (`lfjs_*`).

## Choosing the network at start-up

Each process chooses its network once, at start-up, and keeps it. Requests are never mixed between two stacks within a
process, since connection reuse, QUIC sessions and what a server sees should not change halfway. The order:

1. **The host's explicit word.** `LILYFRAME_NETWORK=system` keeps the built-in network even with the package
   installed (for comparisons, or to go around a bug). `LILYFRAME_NETWORK=cronet` requires the package. Not found
   means an error, never a silent fallback.
2. **The project's package.** The project lists `dependency lilyframe_cronet` and has it installed. FrogLight finds it
   as it finds the bridge (`lilyframe_host::project::load_project(…, &[JSBRIDGE, WEBVIEW, CRONET])`) and gives the
   bridge the library's path in `LILYFRAME_CRONET` before the first world. unbound-electron reads the app's
   `froglet.fletproj` the same way.
3. **`LILYFRAME_CRONET=<path to the library>`** without a project, as `FROG_JSBRIDGE` names the bridge.
4. **Otherwise the built-in network**: WinHTTP, NSURLSession or none for the bridge; Node's `fetch` for
   unbound-electron.

The library is loaded and checked before the first request. It must exist, have every function the binding needs,
report an ABI version the binding knows, and start an engine. A library that fails any of these gives one warning on
stderr naming the path and the reason, and the built-in network is used (except under `LILYFRAME_NETWORK=cronet`). The
choice is printed with `LILYFRAME_TRACE_NET=1` (`net: cronet 119.0.6045.66 (…/libcronet.dylib)` or `net: system`).

In the bridge, the transports stay modules with the same two functions. `sys` is no longer chosen by `cfg` alone:
`net::transport()` answers the one chosen at start-up, the compiled-in system module or Cronet.

## What changes

| | Built-in (today) | With `lilyframe_cronet` |
| --- | --- | --- |
| TLS | Bridge: SChannel (WinHTTP) or Apple's (NSURLSession). unbound-electron: OpenSSL (Node) | BoringSSL, configured as Chromium's `//net` configures it (its ALPN list, GREASE and other extensions) |
| Protocols | Bridge: HTTP/1.1 and HTTP/2 as the system decides. Node's fetch: HTTP/1.1 | HTTP/1.1, HTTP/2, HTTP/3 (QUIC, after an `Alt-Svc`) |
| Content encodings | The system's: gzip, deflate, br on recent macOS. Node: gzip, deflate, br | gzip, deflate, br, zstd: Chromium writes `Accept-Encoding` and decodes |
| Certificate verification | The system's | Chromium's verifier as built for each platform (to confirm in the build: the system's trust store, and on macOS and Windows Chromium's own verifier over it) |
| Error codes | Mapped from the system's or Node's (`netError()`) | Chromium's own, given as they are |

### Cookies

Cronet keeps **no cookies**. Its context is built with `SetCookieStore(nullptr)`, and its network delegate refuses to
send or save any (`cronet_context.cc`, Chromium 145). A `Cookie` header the caller sets goes out unchanged, and every
`Set-Cookie` comes back in the headers' list. Our own C ABI (option 2) keeps it that way: the cookie store stays the
caller's.

- **The bridge** sends and keeps no cookies today (its threat model), and that does not change.
- **unbound-electron**: the session's jar (`cookies.cjs`) stays the only store. `respond` adds the `Cookie` header
  before `send()` and stores the `Set-Cookie` lines after it, at every hop, as now.

### Redirects

Each call to the transport is one hop. A 3xx comes back as a head. The request is then cancelled, its connection
returned to the pool when its body was read, closed otherwise. The caller decides:

- **the bridge** applies its policy (allowed origin, local network, mixed content) at each hop, as it does with
  WinHTTP;
- **unbound-electron** runs `webRequest`'s `onBeforeRedirect`, `will-redirect` and cookies per hop.

Later, Chromium's own redirect rules (which method and headers change at each hop) can be used instead: the transport
calls `FollowRedirect` after a per-hop check rather than cancelling. That gives the same results with one request
instead of several. The redirect rules both consumers implement are fetch's, which are Chromium's, so this is an
optimisation, not a change in behaviour.

### Certificate errors

Chromium's verifier decides. A failure is one of Chromium's `-2xx` certificate errors (`ERR_CERT_COMMON_NAME_INVALID`,
`ERR_CERT_DATE_INVALID`, `ERR_CERT_AUTHORITY_INVALID`…), passed on as it is. unbound-electron's `did-fail-load`
already speaks those codes.

- **Nothing turns validation off.** The bridge has no such option, and the package adds none.
- **Electron's overrides** (`session.setCertificateVerifyProc`, `app.on('certificate-error')` with
  `callback(true)`) cannot be served by Cronet's C API, which has no verifier hook. Our C ABI (option 2) adds one: a
  callback with the chain and Chromium's verdict, whose answer is the app's, as in Electron. Until then these remain
  "accepted, not applied", as they are with Node's fetch.
- **HSTS** comes with `//net`. Chromium's preloaded HSTS list is a build argument
  (`include_transport_security_state_preload_list`): our build keeps it, as Chrome's does.

### Proxies

Cronet on desktop uses the system's proxy settings and PAC scripts: `net::ProxyConfigService::CreateSystemProxyConfigService`
and the system proxy resolver (`cronet_global_state_stubs.cc`, 145). That is better than today's unbound-electron,
where Node's fetch goes direct, and the same as the bridge's WinHTTP and NSURLSession.

- Electron's `session.setProxy({ proxyRules, pacScript, mode })` and `--proxy-server` need a configuration set per
  context. Cronet's C API has none (NaiveProxy patched one in). Our C ABI does: one context per `session` partition
  given a proxy, or `ProxyConfigServiceFixed` on the shared one.
- Proxy authentication prompts (Electron's `login` event) come later, with the same callback mechanism as certificates.

### `webRequest` and protocol handlers

Unchanged. Both run in unbound-electron's main process before and after `send()` (`protocol.cjs` `respond`):

- `protocol.handle('https')` answers instead of the network, so Cronet never sees those requests;
- `onBeforeRequest`, `onBeforeSendHeaders`, `onHeadersReceived` and `onCompleted` see the same request and response.

Chromium's own details can now be filled where they were guessed: `fromCache` from `was_cached`, `ip` from the remote
endpoint (option 2). Custom schemes (`fluxer-app://`) never reach the network.

### Headers Chromium's `//net` does not add

Chromium's `//net` writes the request line, `Host`, `Connection`, `Accept-Encoding` and the body's headers. It does not
write what Chrome's browser and network-service layers add above it:

- `User-Agent` (Cronet's engine-wide default is empty here; whether `//net` then sends an empty header or none is
  what the prototype checks);
- `Accept-Language` (empty here too);
- `Sec-Fetch-*` (Fetch Metadata);
- `Sec-CH-UA*` (client hints);
- `Origin` and `Referer` policy;
- `Upgrade-Insecure-Requests`.

So `lilyframe_cronet` does not fix headers. unbound-electron already writes a browser's `Accept`, `Accept-Language`,
`Referer` and `Origin` (`network.cjs`), and Fetch Metadata is being added by the unbound-app-starts work. Client hints
naming a browser brand are never sent: a brand list may only name what LilyFrame honestly is. The `User-Agent` is the
app's or the user's own (`UNBOUND_ELECTRON_USER_AGENT`, `LILYFRAME_USER_AGENT`), never a value the package supplies.

One identification is Chromium's own: with QUIC on, Cronet sends a QUIC "user agent id" naming the application and
Cronet's version (`EngineParams.enable_quic`'s documentation). That is honest, and kept.

### The local network check (bridge audit E3)

The bridge refuses a page's request that reaches the user's machine or local network unless the host names that
origin. It checks twice: the name's resolution before connecting (`check_resolved`), and the address the transport
really connected to (`check_remote`), which defeats DNS rebinding.

- Cronet's `UrlResponseInfo` has no remote address. With Cronet's C API, only the first check can run. On Windows,
  `check_remote` refuses a transport that cannot say where it connected, so the prototype's Cronet transport is for
  macOS and Linux until option 2.
- Our C ABI gives `GetResponseRemoteEndpoint()` with every head. It is an absolute requirement of the product build,
  not an option.

### WebSocket

Cronet has no WebSocket API. Chromium's WebSockets live in `//net` (`net/websockets`), and Chrome's network service
exposes them. Until option 2 exposes them too:

- the bridge's `WebSocket` stays on the system's transport;
- unbound-electron's pages' `WebSocket` stays on the bridge's network, as documented in `electron-compat.md`.

A WebSocket's TLS is then the system's while HTTP's is Chromium's. This is a known gap, not a disguise.

### HTTP cache, `net.fetch`, others

- **The HTTP cache** stays off in the first version (Cronet's `http_cache_mode` is `DISABLED` by default). Electron
  has one: a disk cache under `userData/Cache`, Cronet's `DISK` mode, comes with the shared network service.
  Persisting HTTP server properties (`storage_path`) also lets HTTP/3 be used from the first request of a later run, as
  in Chrome.
- **The main process's own `net.fetch` and `net.request`** (unbound-electron) can go through the same service. Today
  they are Node's fetch.
- **Timeouts** stay the caller's: the bridge's watchdog, and unbound-electron's 28 s.
- **Electron's command-line switches** that are `//net`'s map to the engine's options when the service starts:
  `--host-resolver-rules` (Cronet's experimental `HostResolverRules`), `--proxy-server`,
  `--ignore-certificate-errors`. The last one is refused: nothing turns validation off.

## The package and how it is found

The package is built like `unbound_electron`'s (`tools/make-package.cjs`), by `native/lilyframe-cronet/tools/make-package.cjs`
(to be written), and installed into a project's `.frog/packages/lilyframe_cronet/`:

```
froglet.fletproj          name lilyframe_cronet
                          version 0.<chromium major>.<build>.<patch>
                          native cronet <rid> native/<rid>/<libcronet.dylib | libcronet.so | cronet.dll>
                          native lilyframe_cronet_service <rid> native/<rid>/lilyframe-cronet-service[.exe]
README.md
LICENSE                   Chromium's BSD-3 licence
THIRD_PARTY_NOTICES       generated for the library's dependencies (licenses.py)
PROVENANCE                the Chromium tag and commit, the GN arguments, our C ABI's commit, the patches (none),
                          each file's SHA-256, the build machine's OS and toolchain
native/<rid>/…            one folder per platform: osx-arm64, osx-x64, win-x64, win-arm64, linux-x64, linux-arm64
```

How each consumer finds it follows `lilyframe_jsbridge` and `lilyframe_webview` (`docs/froglight.md`: "Scripts", "The
web view"; `native/unbound-electron/package/README.md`):

- **FrogLight**: `lilyframe_host::project` gets a `CRONET` constant (`"lilyframe_cronet"`) beside `JSBRIDGE` and
  `WEBVIEW`. FrogLight's `load_project` call lists it. When the project lists the package and has it installed, the
  `native cronet <rid> <path>` line names the library.
  - The same rules apply as for the bridge: only what the project lists and has installed, and a path inside the
    package only (C4: relative, no `..`, no drive, root or share, still inside once links are resolved).
  - FrogLight sets `LILYFRAME_CRONET` to that path before the bridge's first world.
  - Listed but not installed, or no library for this platform: the C# host's warnings, and the built-in network.
- **unbound-electron**: the app's `froglet.fletproj` (beside its `package.json`, the same file that lists
  `unbound_electron`) lists `dependency lilyframe_cronet`.
  - `lib/electron/network.cjs` reads it and the package's manifest with the same rules, and starts
    `native/<rid>/lilyframe-cronet-service`, giving it the library's path.
  - `UNBOUND_ELECTRON_CRONET=<service>` and `LILYFRAME_CRONET=<library>` replace the package's, as
    `UNBOUND_ELECTRON_FROGLIGHT` replaces FrogLight.
  - The service is also given to the app's FrogLight windows, so a page's bridge and its main process use the same
    stack.
- **The FrogEngine C# host** (`LilyModules.LoadProject`) gets `lilyframe_cronet` in its list of known modules, so a
  project listing it is not warned about.

A package never names a library outside itself, and nothing found beside a page's content chooses the network (the
trust model: only the project's manifest and the host's environment do).

## Test plan

**Unit tests, the crate** (no library needed):

- the loader's refusals: missing file, missing function, unknown ABI version, all with the reason in the message;
- the conversion of headers and of a request's body;
- Chromium's error numbers kept as they are;
- the service's framing (a fake library is not needed for this: the protocol is tested on its own).

**Integration tests against local servers**, run when `LILYFRAME_CRONET` names a library (skipped otherwise, and said
so in the output):

- a plain HTTP GET: status, headers in wire order, body;
- what the server saw: no `User-Agent` unless the caller gave one, Chromium's `Accept-Encoding`, the caller's headers
  unchanged, a `Cookie` sent exactly as given;
- a `Set-Cookie` list returned whole, and no cookie sent on the next request (Cronet keeps none);
- one hop: a 302 comes back as a head and is not followed, and its `Location` is given;
- bodies: a POST with a body, a large response read in chunks, brotli and gzip decoded (Node's `zlib` on the server),
  zstd when the build has it;
- failures: a refused port gives `-102`, an unknown name gives `-105`, a self-signed HTTPS server gives `-202`,
  cancellation mid-body, a server that stalls (the caller's timeout);
- concurrency: 50 requests at once, then the service's or engine's shutdown with requests in flight.

**The same tests through both stacks.** The bridge's existing network tests (`src/net/tests.rs`: policy per hop,
local network, mixed content, forbidden headers, sizes) run with the built-in transport and with Cronet. The
differences are the documented ones (the table above), and each one is asserted, not tolerated.

**unbound-electron.** `node --test` over:

- `send()` with the service and without it;
- the `remote-page` fixture (a window loading a page and its files from a local server) through Cronet;
- the cookie, `webRequest` and redirect fixtures through Cronet.

**Live checks, run by a person** (they reach public services, so they are not in CI):

- the TLS and HTTP/2 fingerprint of a request through the package, compared with Chrome's of the same major version
  on a fingerprint echo service. Expected: the same JA4, because it is the same code. The comparison checks the build,
  and nothing is tuned to match;
- HTTP/3 against a server that advertises it;
- Claude desktop on unbound-electron: does claude.ai still answer 403 once TLS and HTTP/2 are Chromium's? The
  challenge is never solved, clicked or scripted.

**Updates.** Every package release runs all of the above on each platform before it is published. A failure blocks
the release, not the security update: in that case the fix ships with the failing test documented.

## Prototype

Phase 2 of the task: one GET through Cronet from FrogLight and from unbound-electron, with tests, on sleeyax's
`v119.0.6045.66` macOS arm64 build. That build is never shipped and only talks to local test servers. The prototype
proves the binding, the provider choice and both consumers' paths, which stay the same when the library under them is
our own build.

Status: see the commits on `lily/lilyframe-cronet` and the section below, kept current.

<!-- prototype-status -->

## Next steps

1. Our C ABI over `//net` (`lfnet_*`, option 2): remote endpoint, WebSocket, verifier and proxy hooks, empty header
   values. Built from the current Chrome stable tag on a machine with the disk for it.
2. The package's build and publication (`make-package.cjs`, `PROVENANCE`, `THIRD_PARTY_NOTICES`) for macOS arm64 and
   x64, Windows x64 and arm64, Linux x64 and arm64. The daily check of Chrome stable.
3. FrogLight: `CRONET` in `load_project`, `LILYFRAME_CRONET` given to the bridge.
4. The shared network service for an app's windows, with the HTTP cache.
5. The live fingerprint check against Chrome of the same version, then Claude desktop.
