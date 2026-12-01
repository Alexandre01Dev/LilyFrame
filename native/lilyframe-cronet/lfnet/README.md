# `lfnet`: Chromium's `//net` behind one C ABI

This directory becomes `src/lilyframe/net` in a checkout of Chrome stable's tag, and builds one shared library,
`liblfnet.dylib` / `liblfnet.so` / `lfnet.dll`, that exports `lfnet.h` and nothing else. Every consumer goes
through it: the `lilyframe_cronet` crate (the JS bridge's transport, and `lilyframe-cronet-service`, which
unbound-electron talks to) and FrogEngine (P/Invoke). Design, sources and limits are in
[docs/cronet.md](../../../docs/cronet.md).

| File | What it is | State |
| --- | --- | --- |
| `lfnet.h` | The ABI, version 1 (HTTP) | Tested: compiled as C and C++ against the Rust mirror, and its contract run against the stand-in |
| `lfnet.cc` | The ABI over `net::URLRequest` | Built at 159 on macOS arm64; the contract passes against it |
| `BUILD.gn` | `//lilyframe/net:lfnet`, and the version header | Builds `liblfnet.dylib` |
| `lfnet_version.h.in` | `LFNET_CHROMIUM_VERSION`, from `//chrome/VERSION` | Gives `159.0.8154.34` |
| `lfnet.gn`, `args.gn`, `gclient_args.gni` | gn's dotfile, the build's args, and the file gclient would generate | Used by the macOS arm64 build; checked by `tests/fetch_plan.rs` |
| `patches/` | Chromium's tree takes one patch: macOS uses the iOS replacements for ICU, three of whose stubs it fills | Applies to the tag |
| `more.txt` | The files `--more` adds at 159 for macOS, found by running gn and ninja | Fetched and built with |
| `fetch-sources.sh` | Downloads the approved sources and toolchain, and records their provenance; `--more` adds what gn names | Fetched the macOS arm64 build's sources; its plan, `--more` and `--deps` are checked by `tests/fetch_plan.rs` |
| `lfnet.exports`, `lfnet.lds` | The macOS and Linux export lists (Windows exports what `LFNET_EXPORT` marks) | Checked against `lfnet.h` by `tests/abi.rs` |

`lfnet.cc` and `BUILD.gn` were written against the files of tag `159.0.8154.34`, read on Gitiles, and built at that
tag on macOS arm64 on 2026-12-01, from what `fetch-sources.sh` fetched: the 15 downloads and additions A, B and C the
user approved on 2026-11-30, and addition D on 2026-12-01 (docs/cronet.md, "Sources"). The library is 15.2 MB
(`symbol_level = 0`, DCHECKs on, not an official build), exports the 15 `lfnet_*` functions and nothing else, and links
only the system's frameworks and libraries. Its install name is `./liblfnet.dylib` for now; the package will set an
`@rpath` one (docs/cronet.md, "Next steps"). [Checking it](#checking-it) has what passes against it.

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

## Building it

The sources are a sparse, shallow checkout of the tag plus the `DEPS` repositories `//net` needs, with Chromium's
own clang, Rust, gn and ninja (docs/cronet.md, "Sources" and "Toolchain"). `fetch-sources.sh` downloads exactly that
into a new directory outside any repository, and writes `PROVENANCE.txt` there (each commit checked out, each
archive's size and SHA-256). It starts only with 6.5 GiB free and stops under 1.5 GiB; `--plan` prints the steps
without downloading, and `tests/fetch_plan.rs` holds that plan to the approved list.

```sh
lfnet/fetch-sources.sh ~/RiderProjects/lfnet-159        # <root>: a new directory, outside any repository
lfnet/fetch-sources.sh --deps ~/RiderProjects/lfnet-159 # only for a root fetched before addition D: adds what it lacks
cd ~/RiderProjects/lfnet-159/src
mkdir -p lilyframe && cp -R <LilyFrame>/native/lilyframe-cronet/lfnet lilyframe/net
cp lilyframe/net/gclient_args.gni build/config/gclient_args.gni
git apply lilyframe/net/patches/*.patch                 # macOS takes the iOS replacements for ICU
git log -1 --format=%ct > build/util/LASTCHANGE.committime  # the tag's commit time, as gclient's lastchange hook writes it
# The files gn and ninja also read at this tag (addition C), in one call:
<LilyFrame>/native/lilyframe-cronet/lfnet/fetch-sources.sh --more ~/RiderProjects/lfnet-159 $(grep -v '^#' lilyframe/net/more.txt)
# The step after the link reads the library with llvm-otool and llvm-nm, which Chromium ships in a package of its own;
# Xcode's otool and nm are those same LLVM tools (each says so with --version):
ln -s "$(xcrun --find otool)" third_party/llvm-build/Release+Asserts/bin/llvm-otool
ln -s "$(xcrun --find nm)" third_party/llvm-build/Release+Asserts/bin/llvm-nm
../gn/gn gen out/lfnet --root=. --dotfile=lilyframe/net/lfnet.gn --args='import("//lilyframe/net/args.gn")'
../ninja/ninja -C out/lfnet lilyframe/net:lfnet
```

- **`--more`** fetches what `gn gen` or ninja names as missing, from `chromium/src` at the tag or ICU at its pin,
  measured from Gitiles before fetching and recorded in `PROVENANCE.txt`, up to 20 MB in all. A file of another
  repository, or past the allowance, is refused and asked for again. **`more.txt`** lists what it took at 159 on
  macOS (gn's templates read a few `.pydeps` and a plist even for targets lfnet does not build; `//base` generates a
  header from a histograms file; the cxx bridge's code generator is built from vendored crates). After a new tag,
  run gn gen and ninja, fetch what they name with `--more`, and update the list.
- **`--deps`** adds to an existing root the `DEPS` repositories listed since it was fetched (addition D,
  googletest's `gtest_prod.h`, the `FRIEND_TEST` macro most of `//base` and `//net` include). It reads
  `PROVENANCE.txt` and refuses a directory recorded there at another commit.
- **`lfnet.gn`** replaces Chromium's `//.gn`, which imports ANGLE's settings and runs scripts with Chromium's
  bundled Python, neither of which the checkout has. Ours runs them with the `python3` on the `PATH`. gn reads a
  `--dotfile` only together with `--root` (`src/gn/setup.cc` of the pinned gn, `4df39f48`).
- Its `root` makes gn start from our `BUILD.gn` instead of Chromium's root one, which names directories a sparse
  checkout does not have. Its `root_patterns` then defines only `lfnet` and what it depends on: without it, gn defines
  every target of every `BUILD.gn` it reads, tests included, and would ask for `//testing`, googletest and the rest
  of their dependencies. gn still reads each of those `BUILD.gn` files whole, so their `import`s must be in the
  checkout even where the targets that use them are not built (docs/cronet.md, "Sources").
- **`patches/0001`** makes macOS build `//net` and `//url` without ICU the way iOS does (`args.gn` turns ICU off,
  as Cronet does). Chromium has no replacement for ICU on macOS, where Chrome always ships it; the iOS one needs only
  CoreFoundation and `//base`. Hosts must then be ASCII, which the consumers' WHATWG URLs already ensure (Punycode).
  Three of the iOS file's conversions were stubs that abort under DCHECKs (and fail without them); `//net` reaches
  one with every proxy's Basic or Digest challenge, so the patch fills them, through CoreFoundation as the file's
  other conversions are.
- **`LASTCHANGE.committime`** is the other file a gclient sync leaves: `//base` stamps the build with it
  (`build/compute_build_timestamp.py`). gclient's hook runs `build/util/lastchange.py` for it, which writes the
  commit time `git log` gives; we write the same from git, and run no hook.
- **`gclient_args.gni`** is the file gclient writes into `build/config` from `DEPS` at each sync, with `DEPS`'s
  defaults for a Mac checkout. `build/config/chrome_build.gni` imports it.
- **`args.gn`** holds the args, each explained there. Chromium's allocator stays inside the library, because the
  library is loaded into someone else's process (FrogEngine, Electron's Node, the service): with
  `use_partition_alloc_as_malloc` and `use_allocator_shim` left on, loading it would replace `malloc` for the whole
  process (on macOS, the default malloc zone). Four features lfnet does not expose are off, because their macOS
  defaults would bring SQLite, ICU's code and re2 into the build. Every arg is declared in the tag's build files
  (`declare_args` in `BUILDCONFIG.gn`, `compiler.gni`, `partition_alloc.gni`, `url/features.gni`,
  `net/features.gni`), so gn will not reject one as having no effect. Shipped builds add `is_official_build=true
  chrome_pgo_phase=0`.

## Checking it

```sh
nm -gU out/lfnet/liblfnet.dylib                # only the 15 _lfnet_* symbols
otool -L out/lfnet/liblfnet.dylib              # only system libraries and frameworks
cd <LilyFrame>/native/lilyframe-cronet
LILYFRAME_CRONET=<src>/out/lfnet/liblfnet.dylib cargo test
cd ../lilyframe-jsbridge
LILYFRAME_NETWORK=cronet LILYFRAME_CRONET=<src>/out/lfnet/liblfnet.dylib cargo test --lib net::
cd ../unbound-electron
LILYFRAME_CRONET=<src>/out/lfnet/liblfnet.dylib node --test test/cronet.test.cjs
```

All of it passes at 159.0.8154.34 on macOS arm64 (2026-12-01). In the crate, `the_contract_over_chromium` and
`tests/real.rs` run against Chromium the checks that run against the stand-in on every `cargo test`: refusals,
timeouts, notify, the headers sent (no user agent; Chromium's `Accept-Encoding: gzip, deflate, br, zstd`), the
upload's progress, cancellation, `LFNET_BUSY`, the endpoint connected to and a connection refused before anything is
sent. They are this file's conformance test. Beside them, `the_crates_error_names_are_the_librarys` checks the crate's
table of error names against `lfnet_error_name`, and `chromiums_proxy_settings` a fixed proxy's 407 (the head, its
challenge parsed through `patches/0001`) and a PAC script (fetched and run by the system on macOS). A server's 401
comes back as the head too (`an_authentication_challenge_is_the_head`). The high-water mark is only checked over the
stand-in for now (`tests/engine.rs`), and should join the contract.

The bridge's `net::` tests, 33, all pass over Chromium as over the system's transport. Its tests over the crate's
stand-in give way when the process chose Chromium's library (a process loads one), and the DNS-rebinding test,
whose names resolve through the test's hooks, gives way to `tests/real.rs`. unbound-electron's
`test/cronet.test.cjs` runs the crate's service over the library in its last test (14 of 14 with it; that test is
skipped without one).
