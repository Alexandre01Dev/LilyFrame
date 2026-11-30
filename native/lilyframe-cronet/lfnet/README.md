# `lfnet`: Chromium's `//net` behind one C ABI

This directory becomes `src/lilyframe/net` in a checkout of Chrome stable's tag, and builds one shared library,
`liblfnet.dylib` / `liblfnet.so` / `lfnet.dll`, that exports `lfnet.h` and nothing else. Every consumer goes
through it: the `lilyframe_cronet` crate (the JS bridge's transport, and `lilyframe-cronet-service`, which
unbound-electron talks to) and FrogEngine (P/Invoke). Design, sources and limits are in
[docs/cronet.md](../../../docs/cronet.md).

| File | What it is | State |
| --- | --- | --- |
| `lfnet.h` | The ABI, version 1 (HTTP) | Tested: compiled as C and C++ against the Rust mirror, and its contract run against the stand-in |
| `lfnet.cc` | The ABI over `net::URLRequest` | **Draft, never compiled** |
| `BUILD.gn` | `//lilyframe/net:lfnet`, and the version header | **Draft, never run** |
| `lfnet_version.h.in` | `LFNET_CHROMIUM_VERSION`, from `//chrome/VERSION` | Draft |
| `lfnet.exports`, `lfnet.lds` | The macOS and Linux export lists (Windows exports what `LFNET_EXPORT` marks) | Checked against `lfnet.h` by `tests/abi.rs` |

`lfnet.cc` and `BUILD.gn` were written against the files of tag `159.0.8154.34`, read on Gitiles. They are still
drafts because nothing has been downloaded or built yet: the build waits for disk space (6.5 GiB free) and for the
user's approval of each download. Places to confirm with the compiler are marked `UNVERIFIED` in `lfnet.cc`.

## How `lfnet.cc` works

- **Process.** On the first engine, `//base` starts once, the same way Cronet's `cronet_global_state_stubs.cc`
  does it: an `AtExitManager` that is never freed, an empty `FeatureList`, the thread pool, and the
  `NetworkChangeNotifier` on a thread of its own. The library carries its own copy of all of it, with symbols
  hidden.
- **Engine.** Each engine has one network thread (`base::Thread` with an IO pump). That thread owns the
  `URLRequestContext`, built with no user agent, no `Accept-Language`, no cookie store and our network delegate.
  Brotli and zstd are on unless the `NO_` flags turn them off, and the same goes for HTTP/2 and QUIC. The proxy is
  the system's, none, fixed rules, or a PAC script (refused on Linux, where Chromium would need V8 to run it). The
  cache is none, in memory, or on disk under `storage_path`. HSTS entries are kept under `storage_path` too.
- **Request.** Each request has shared state behind one lock and a condition variable. The caller's waits read it,
  and so does the network thread's `Job` (the `URLRequest::Delegate`). Any call that changes a request posts a
  task to the network thread: resume, cancel, a read that frees room, destroy.
  - `OnConnected` records the endpoint, with `via` taken from `net::TransportType`. Under
    `LFNET_REQUEST_PAUSE_ON_CONNECT` it returns `ERR_IO_PENDING` until `lfnet_request_resume` answers.
  - `OnReceivedRedirect` defers the redirect, publishes the 3xx as the head, and ends the request.
  - `OnSSLCertificateError` cancels with Chromium's own error, every time.
  - Authentication challenges and client certificate requests keep the delegate's defaults: the 401 or 407 becomes
    the head, and a certificate request ends with `ERR_SSL_CLIENT_AUTH_CERT_NEEDED`.
  - The body is read in 64 KiB pieces. Reading stops once 1 MiB is waiting for the caller, and picks up again when
    a caller's read frees room.
  - Upload progress is polled every 100 ms, the way Cronet did it. The final poll runs before the head.
- **Headers.** The rules are in `lfnet.h`.
  - Repeated names are joined into one.
  - Headers the transport writes itself are refused.
  - A Referer goes through `URLRequest::SetReferrer`, under the `NEVER_CLEAR` policy, so the caller's referrer
    policy is the one that applies.
  - `URLRequestHttpJob` adds an empty `User-Agent` to every request. `NoAgentNetworkDelegate` removes it again
    unless the caller set its own.

## Building it (once the downloads are approved)

The sources are a sparse, shallow checkout of the tag plus the `DEPS` repositories `//net` needs, with Chromium's
own clang, Rust, gn and ninja (docs/cronet.md, "Sources" and "Toolchain"). `fetch-sources.sh` downloads exactly that
into a new directory outside any repository, and writes `PROVENANCE.txt` there (each commit checked out, each
archive's size and SHA-256). It starts only with 6.5 GiB free and stops under 1.5 GiB; `--plan` prints the steps
without downloading, and `tests/fetch_plan.rs` holds that plan to the approved list.

```sh
lfnet/fetch-sources.sh ~/RiderProjects/lfnet-159        # <root>: a new directory, outside any repository
cd ~/RiderProjects/lfnet-159/src
mkdir -p lilyframe && cp -R <LilyFrame>/native/lilyframe-cronet/lfnet lilyframe/net
../gn/gn gen out/lfnet --root-target=//lilyframe/net --root-pattern=//lilyframe/net:lfnet \
  --args='is_debug=false is_component_build=false is_official_build=false symbol_level=0
  use_platform_icu_alternatives=true disable_file_support=true enable_websockets=true
  use_partition_alloc_as_malloc=false use_allocator_shim=false target_cpu="arm64"'
../ninja/ninja -C out/lfnet lilyframe/net:lfnet
```

The library is loaded into someone else's process: FrogEngine, Electron's Node, the service. So Chromium's
allocator must stay inside it. With `use_partition_alloc_as_malloc` and `use_allocator_shim` left on, loading the
library would replace `malloc` for the whole process (on macOS, the default malloc zone). Both names are to confirm
with `gn args out/lfnet --list` (**UNVERIFIED**).

`--root-target` makes gn start from our `BUILD.gn` instead of Chromium's root one, which names directories a
sparse checkout does not have. `--root-pattern` then defines only `lfnet` and what it depends on: without it, gn
defines every target of every `BUILD.gn` it reads, tests included, and would ask for `//testing`, googletest and
the rest of their dependencies. Both flags are in the pinned gn (`src/gn/switches.cc` at `4df39f48`). gn still reads
each of those `BUILD.gn` files whole, so their `import`s must be in the checkout even where the targets that use
them are not built (docs/cronet.md, "Sources"). Shipped builds add
`is_official_build=true chrome_pgo_phase=0`.

## Checking it

```sh
nm -gU out/lfnet/liblfnet.dylib                # only the 15 _lfnet_* symbols
otool -L out/lfnet/liblfnet.dylib              # only system libraries and frameworks
cd <LilyFrame>/native/lilyframe-cronet
LILYFRAME_CRONET=<src>/out/lfnet/liblfnet.dylib cargo test --test abi --test real --test service
```

`the_contract_over_chromium` and `tests/real.rs` run the same checks against Chromium that run against the stand-in
on every `cargo test`: refusals, timeouts, notify, the headers sent, the upload's progress, cancellation and
`LFNET_BUSY`. They are this file's conformance test. The high-water mark is only checked over the stand-in for now
(`tests/engine.rs`), and should join the contract once it can run against Chromium. After that come the consumers' own tests,
with `LILYFRAME_NETWORK=cronet`: the bridge's `cargo test --lib net::` and unbound-electron's
`node --test test/cronet.test.cjs`.
