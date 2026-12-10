# Chromium's network stack as a package: `lilyframe_cronet`

`lilyframe_cronet` is an optional Frog package. With it installed (`frog add lilyframe_cronet`), LilyFrame's network
requests go through Chromium's own network code (`//net`, built by us behind a small C ABI, as Cronet once
packaged it): BoringSSL for TLS, HTTP/2, HTTP/3 over
QUIC, brotli and zstd, Chromium's connection pools and its error codes. This is the network Electron apps get, because
Electron runs Chromium's code. Without the package, the built-in network stays the default. Nothing changes for a
project that does not list it.

It serves three consumers, through **one C ABI**, the library's own ([The ABI, `lfnet.h`](#the-abi-lfneth)):

- **LilyFrame's own engine ("legacy")**: the JS bridge's `fetch`, `XMLHttpRequest` and `WebSocket`
  (`native/lilyframe-jsbridge/src/net/`), which FrogLight's plain pages use. Today their transport is the system's:
  WinHTTP on Windows and NSURLSession on macOS. Linux has none.
- **unbound-electron**: the main process answers its windows' requests (`native/unbound-electron/lib/electron/network.cjs`,
  `send()`), through Node's own `http`, `https` and `http2` (OpenSSL) today, its headers written as Chromium's network
  service writes them (Fetch Metadata, `Accept-Encoding`, HTTP/2 by ALPN: round 8).
- **FrogEngine** (the C# engine, `FrogEngine-Csharp`): its own HTTP clients (`frog`'s registry and native downloads,
  the LilyFrame host's images) and the pages of its LilyFrame host, which use the same JS bridge
  ([FrogEngine](#frogengine-the-third-consumer)).

**The rule this design keeps: the engine never pretends to be something it is not.** Using Chromium's real network
code is allowed: the traffic is then what Chromium's code makes, because it *is* Chromium's code, as in Electron.
Copying Chrome's TLS fingerprint onto another stack (curl-impersonate, utls) is excluded. So is any setting whose only
purpose is to look like Chrome. Concretely, the package never supplies a `User-Agent` value, client hints claiming a
browser brand, or a cipher list of its own. What goes on the wire is the caller's headers plus what Chromium's `//net`
adds by itself.

Contents: [Which network stack](#which-network-stack) ·
[Where the binaries come from](#where-the-binaries-come-from) ·
[The trusted build path](#the-trusted-build-path) · [The ABI, `lfnet.h`](#the-abi-lfneth) ·
[The binding](#the-binding) · [Choosing the network at start-up](#choosing-the-network-at-start-up) ·
[What changes](#what-changes) · [The package and how it is found](#the-package-and-how-it-is-found) ·
[FrogEngine](#frogengine-the-third-consumer) · [Test plan](#test-plan) · [Prototype](#prototype) ·
[Next steps](#next-steps)

## Which network stack

Three ways to give LilyFrame a network that is honest and modern were compared on 2026-11-30. All three keep the rule
above: none is configured to look like Chrome.

| | 1. Chromium's `//net`, built by us | 2. The operating system's | 3. Rust: hyper, h2, rustls, quinn |
| --- | --- | --- | --- |
| What it is | Chromium's network code from the Chrome stable tag, with a small C ABI of ours over `net::URLRequest` | URLSession / Network.framework on macOS, WinHTTP on Windows | Crates assembled by us: hyper and h2 for HTTP, rustls for TLS (or BoringSSL through `boring`, default configuration), quinn and h3 for HTTP/3 |
| Fidelity to Chromium | Exact for what `//net` does (TLS through BoringSSL, HTTP/2, QUIC, pools, HSTS, error codes), because it is that code. Not Chrome as a whole: what Chrome's browser layers add (user agent, client hints, field trials) stays out | None. The traffic is the system's own: Safari's stack on macOS, Windows' on Windows | None. The traffic is these crates' own (rustls' defaults), never tuned toward Chrome's |
| Binary size | About 10 MB per platform and architecture (others' stripped builds: 8.4 to 12.4 MB) | 0: in the system | A few MB (not measured; tokio, hyper, rustls and quinn together) |
| Security updates | Ours to follow: a rebuild per Chrome stable release (a major every 4 weeks, respins often weekly) | The OS vendor's, with no work from us | Ours to follow: crate updates and RustSec advisories; quinn and h3 are younger than the rest |
| Platforms | macOS, Windows and Linux, the same code on each | macOS and Windows. **Linux has nothing** | All three |
| HTTP/3 | Yes, as Chrome (after `Alt-Svc`) | URLSession on recent macOS; WinHTTP depending on the Windows version | quinn and h3, less mature |
| Work for the JS bridge (FrogLight, the C# host's pages) | The transport is written (`src/net/cronet.rs`) | Already its transport | A new transport, and the end of the bridge's "no crate" rule (tokio, hyper, rustls… several dozen crates) |
| Work for unbound-electron | The service is written (`lib/electron/cronet.cjs`, `lilyframe-cronet-service`) | A native addon or a service per OS (Node has no binding to either) | The same service shape, over the crates |
| Work for FrogEngine | One `HttpMessageHandler` over the C ABI | .NET already runs its own HTTP over the system's TLS; nothing to gain | One `HttpMessageHandler` over a C ABI of ours |
| Licence | BSD-3 and the notices of its third-party code; nothing GPL | The system's | MIT and Apache-2.0 crates |

**Recommendation: 1.** It is the only one that gives LilyFrame the network Electron apps were written against, the
same on every platform, Linux included. Its cost is ours: a build pipeline and a rebuild per Chrome stable release.
2 stays the default without the package. 3 would give a modern honest stack, but one more network that behaves like
nothing the apps were tested with, for about the same maintenance as 1. **The user chose 1** (2026-11-30): Chromium's
`//net` built by us from trusted sources, as `lilyframe_cronet`.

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
Chromium's source tree with its own patches: `src/` at 154.0.8037.49 is 257 MB in 34,748 files (blob sizes summed
from GitHub's tree listing; the repository with its history is 695 MB). It trims file by file, and patches `//base`'s
Rust dependencies out, so it builds without a Rust toolchain.

| Source | Chromium | Platforms | Licence | State | Size |
| --- | --- | --- | --- | --- | --- |
| [sleeyax/cronet-binaries](https://github.com/sleeyax/cronet-binaries) `v119.0.6045.66` | 119 (Nov 2023) | macOS arm64 and x64, Windows x64, x86 and arm64, Linux (many), OpenWrt, Android | BSD-3-Clause | **Archived** (Jan 2024) | Compressed: mac-arm64 21.4 MB, mac-x64 21.7 MB, win-x64 39.1 MB, linux-x64 38.3 MB |
| [SagerNet/cronet-go](https://github.com/SagerNet/cronet-go) `v150.0.7871.63-2` | 150 (Aug 2026) | Linux (8 architectures) and Windows (amd64, arm64) as shared libraries; **no macOS library** in its releases | The Go packaging: GPL-3.0 (GitHub reports no single licence for the repository). The library comes from SagerNet/naiveproxy (branch `cronet-go`), BSD-3 | Active | `libcronet-windows-amd64.dll` 9.5 MB, `libcronet-linux-amd64.so` 11.9 MB |
| [klzgrad/naiveproxy](https://github.com/klzgrad/naiveproxy) `v154.0.8037.49-5` | 154 | Ships the `naive` proxy only; it stopped shipping Cronet after v106 (Nov 2022) | BSD-3-Clause | Active | — |
| pub.dev `cronet` (Dart), PyPI `python-cronet` | old | Dart: desktop binaries from 2021; Python: linux-x64 only | — | Unmaintained | — |

SagerNet keeps Cronet's C API alive as a patch: its tree pinned by cronet-go `v150.0.7871.63-2` (Chromium
150.0.7871.63) has `components/cronet/native` again, added back in March 2026 ("Add Cronet native C API and
grpc_support") and ported to 150 in July 2026. So carrying that API past 145 can be done, at the cost of porting it
each major.

**None of these binaries is downloaded or run, here or in CI.** They are builds by individuals or small projects,
with no provenance anyone can verify, and the rule is never to fetch or execute files from untrusted sources. NaiveProxy's
and SagerNet's trees serve only as a reference for which directories and patches `//net` needs, never as a source we
build from.

Two more things rule each of them out for shipping:

- **Security updates.** None follows Chrome stable. A network stack behind by 4 to 35 major versions misses the
  security fixes for BoringSSL, QUIC and `//net` that Chrome ships every week.
- **Patches.** Every one carries NaiveProxy's patches. sleeyax lists them: the built-in certificate verifier instead
  of the system's, forced tunnelling for all sockets, padded `RST_STREAM` frames, higher socket limits, a fixed proxy
  from an experimental option, and more. That is no longer exactly Chromium's network, and a padded `RST_STREAM` is
  visible on the wire.

So **the library has to be built by us, from Chromium's official sources at a Chrome stable tag**, prototype included
([The trusted build path](#the-trusted-build-path)).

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

   It also depends on nothing Android-shaped. This is the option taken: [`lfnet.h`](#the-abi-lfneth), and the Rust
   binding below speaks it through one module (`api.rs`).

Either way, our directory is added beside Chromium's tree, and `//net` is built as Chrome builds it, with **one
small patch** (`lfnet/patches/0001-macos-takes-the-ios-icu-alternatives.patch`). Without ICU, `//net` and
`//url` need a platform's replacement for it: Chromium has one for Android (Java) and one for iOS (Foundation), and
none for macOS, where Chrome always ships ICU (gn stops with `ICU alternative is not implemented for platform`). The
iOS one needs only CoreFoundation and `//base`, which macOS has too, so the patch makes macOS take it: `IDNToASCII`
accepts ASCII hosts only (the consumers' WHATWG URLs already hold hosts in Punycode), and charsets convert through
CoreFoundation. It also replaces a `strcmp` the macOS build's unsafe-buffers check refuses with the same comparison
through `std::string_view`, and renames the iOS file's `ToUpper` to `ToUpperUsingLocale`, the name
`net_string_util.h` has given it since (no build linked that file with NTLM any more, and NTLM upper-cases the user
name in its hash). Last, it fills three conversions the iOS file left as stubs (`DCHECK(false)`, then false):
`//net` normalizes the realm of every Basic or Digest challenge it parses with one of them, so a proxy's 407
aborted a build with DCHECKs and had its challenge refused without them. They decode as the file's `ConvertToUtf8`
does, through CoreFoundation, the normalizing one then in NFC as ICU's version is. Each patch is listed in the
package's provenance file ([below](#the-package-and-how-it-is-found)).

**Build arguments** start from Cronet's own release arguments (`cr_cronet.py gn --release`):
`is_official_build=true`, `is_component_build=false`, `use_platform_icu_alternatives=true` (no ICU),
`disable_file_support=true`, `enable_websockets=true` (for version 2's WebSocket), `symbol_level=0`, plus `target_cpu`. zstd is behind
the base feature `EnableZstdV2`, off by default in Cronet's context (`cronet_context.cc`). Chrome turns it on, so our
library turns it on at start-up (`set_enable_zstd`, which at 159 is all it takes: no feature gates it any more). That is Chromium's own code path, not an imitation. The exact arguments for each
build are in [The trusted build path](#the-trusted-build-path).

**Machines and disk.** A full Chromium checkout is about 100 GB with history (`fetch --no-history` is about 35 GB),
far more than this Mac has free. `//net` and what it depends on are a small part of it: the measured sizes, and how
to fetch only that part from Chromium's own servers, are in [The trusted build path](#the-trusted-build-path).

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

## The trusted build path

Option 1 of [Which network stack](#which-network-stack), as the user set it on 2026-11-30: Chromium's `//net`, built
by us, from trusted sources only. Nothing on this page has been downloaded or built yet: each download waits for the
user's approval of its exact list ([Next steps](#next-steps)).

### Which Chromium, and which C ABI

**The current Chrome stable: 159.0.8154.34** (released 2026-11-24, `chromiumdash` Stable for Mac), and every stable
after it. With **our own C ABI over `net::URLRequest`** (`lfnet_*`, option 2 of [Building it
ourselves](#building-it-ourselves)), in a directory of ours added beside Chromium's tree. The other two candidates lose:

- **A pre-146 branch** (145, the last with `components/cronet/native`) runs 14 majors behind 159. Its `//net`,
  BoringSSL and QUICHE miss every security fix since, and the gap grows each month. Excluded.
- **Cronet's native API carried as a patch** onto the current tag, as SagerNet does: about 60 files (the API, its
  generated IDL code, `grpc_support`) to port at each major over a `cronet_common` that now evolves for Android only.
  It would still lack what LilyFrame needs (the remote endpoint, WebSocket, the verifier and proxy hooks, empty header
  values). More upkeep for less.

So Chromium's tree takes one small patch for macOS ([Building it ourselves](#building-it-ourselves)), and the library is current. The ABI is
[`lfnet.h`](../native/lilyframe-cronet/lfnet/lfnet.h) ([The ABI, `lfnet.h`](#the-abi-lfneth)). The binding and every
consumer speak it, over a stand-in in their own tests and over the built library when it is named ([Prototype](#prototype)).

### Sources

Only Chromium's official git servers, at the revisions the release tag pins:

- **`chromium/src`** from `https://chromium.googlesource.com/chromium/src.git`, tag `refs/tags/159.0.8154.34`:
  a shallow (`--depth=1`), partial (`--filter=blob:none`) fetch with a sparse checkout, so only the files below are
  downloaded:

  ```sh
  git init src && cd src
  git remote add origin https://chromium.googlesource.com/chromium/src.git
  git sparse-checkout set --no-cone <patterns>       # the directories below, minus tests and test data
  git fetch --depth=1 --filter=blob:none origin refs/tags/159.0.8154.34
  git checkout FETCH_HEAD
  ```
- **The repositories `DEPS` pins** for those directories, each the same way at its pinned commit. A small script of
  ours reads `DEPS`; `gclient sync` is not used, because it fetches every dependency of the whole browser.
- **Not the official source tarball** (`commondatastorage.googleapis.com/chromium-browser-official/`): it is the
  whole tree, several GB compressed (6.5 GB for 135 and 136 as packagers list them), so it suits a large CI machine
  only. It is the fallback there.

What `//net` needs, measured at the 159 tag (blob sizes summed from Gitiles' tree listings, 2026-11-30). "Tests and
data" counts directories named `test`, `data`, `fuzz`… and `*_unittest` files, which the sparse patterns leave out.

| Directory | Repository and revision | Size | Tests and data |
| --- | --- | --- | --- |
| `net` | `chromium/src` | 83.0 MB | 53.4 MB |
| `base` | `chromium/src` | 31.3 MB | 13.0 MB |
| `third_party/protobuf` | `chromium/src` | 48.2 MB | 10.1 MB |
| `third_party/abseil-cpp` | `chromium/src` | 20.8 MB | 4.6 MB |
| `build`, `buildtools`, `url`, `crypto`, `third_party/{zlib,brotli,simdutf,modp_b64}`, `tools/{clang,rust}` scripts | `chromium/src` | 20.0 MB | 3.0 MB |
| `third_party/rust/chromium_crates_io/vendor` (only the crates `//base` uses: `serde_json_lenient`, `cxx` and theirs) | `chromium/src` | 169.4 MB whole; 8.4 MB needed (18 crates, measured) | — |
| `third_party/boringssl/src` | `boringssl.googlesource.com/boringssl` @ `7968531b` | 243.3 MB | 50.5 MB |
| `third_party/perfetto` (`//base`'s tracing) | `chromium.googlesource.com/external/github.com/google/perfetto` @ `b6533c5d` | 132.3 MB | 85.3 MB |
| `third_party/llvm-libc/src` | `…/llvm/llvm-project/libc` @ `885e2a90` | 98.7 MB | 74.5 MB |
| `third_party/libc++/src` | `…/llvm/llvm-project/libcxx` @ `def01bd0` | 62.5 MB | 45.2 MB |
| `net/third_party/quiche/src` | `quiche.googlesource.com/quiche` @ `ac027f30` | 21.2 MB | 10.3 MB |
| `third_party/zstd/src`, `libc++abi/src`, `dragonbox/src`, `libunwind/src`, `fast_float/src` | `…/facebook/zstd` @ `10da6ba6`, `…/llvm/llvm-project/libcxxabi` @ `de3f7328`, `…/jk-jeon/dragonbox` @ `beeeef91`, `…/llvm/llvm-project/libunwind` @ `9e44ea2f`, `…/fastfloat/fast_float` @ `dbeabeeb` | 21.6 MB | 10.5 MB |

That is about **0.8 GB of files with whole directories, about 0.45 GB without tests and data**. NaiveProxy gets the
same set to 257 MB by trimming file by file; we start with directory patterns and trim when `gn` says what is unused.
`components/cronet` (5.3 MB) is not needed with `lfnet_*`. One file joins the sparse patterns: `chrome/VERSION`,
from which `BUILD.gn` takes the version `lfnet_chromium_version()` reports.

**What gn reads besides.** gn executes every `BUILD.gn` it loads in full, `import`s included, even with
`root_patterns` limiting what it defines. Walking the targets and imports that `gn gen` reaches from
`//lilyframe/net:lfnet` at the tag, with each `if` evaluated for macOS arm64 and `args.gn`, adds about 4.4 MB
(**addition A**, more sparse paths of `chromium/src` at the tag):

- the `BUILD.gn` wrapper directories around the `DEPS` repositories (`third_party/boringssl`, `libc++`, `libc++abi`,
  `libunwind`, `llvm-libc`, `zstd`, `dragonbox`, `fast_float`) and the `third_party/rust/<crate>/<version>` build
  directories of the crates built;
- five more crates: `base64` and `log` (`//base`), `sfv`, `ref-cast` and `ref-cast-impl` (`//net`'s structured
  headers), and three only to save a round trip: `anyhow`, `subtle` and `syn` v2 (other Rust targets of `//base`);
- code `//net` builds from outside `net/`: `components/network_time/time_tracker`,
  `components/unexportable_keys`, `mojo/public/cpp/bindings:default_construct_tag`;
- ten `.gni` files the loaded build files import (`testing/test.gni`, `tools/grit/grit_rule.gni`…);
- **addition B**: ICU's `config.gni` alone (2 KB), from `chromium/deps/icu.git` at its `DEPS` pin `d3c612f4`:
  `net/BUILD.gn` imports it whatever the args, and no ICU code is built.

The walk is static (it does not follow `configs`, nor labels built from variables), so `gn gen` may name a few
more small files. **Addition C** covers them: `fetch-sources.sh --more <root> <path>…` fetches each file or directory
`gn gen` names from the sparse repositories above (`chromium/src` at the tag, ICU at its pin), at the commit
`PROVENANCE.txt` records, and records it there, up to 20 MB in all across every run. It measures each one from the
server's listing (Gitiles) before fetching, and refuses a path of a repository fetched whole (items 2 to 11 have no
missing file), one outside the repository (another repository's directory is listed and not fetched), and anything
over the allowance: those are asked for again. The user approved A, B and C on 2026-11-30.

**Addition D** comes from ninja rather than gn: most of `//base` and `//net` include `base/gtest_prod_util.h`, whose
`FRIEND_TEST` macro is defined in googletest's `gtest_prod.h` (through `testing/gtest/include/gtest/gtest_prod.h`).
That one header, 2,502 bytes and no test code, is a sparse checkout of
`chromium.googlesource.com/external/github.com/google/googletest.git` at its `DEPS` pin `6450691f`, under
`third_party/googletest/src`. Nothing else is taken from that repository. The user approved it on 2026-12-01.
`fetch-sources.sh --deps <root>` adds it to a root fetched before it was listed, and refuses a root whose
`PROVENANCE.txt` records that directory at another commit.

### Toolchain

Chromium's own, from Chromium's own storage, at the revisions the tag pins. depot_tools is not needed:

| What | Where it comes from | Download |
| --- | --- | --- |
| clang `llvmorg-24-init-17044-gc3223914-1` (`tools/clang/scripts/update.py`) | `commondatastorage.googleapis.com/chromium-browser-clang/Mac_arm64/clang-llvmorg-24-init-17044-gc3223914-1.tar.xz` | 45.3 MB |
| Rust `96a18bf5…-4` (`tools/rust/update_rust.py`) | `…/chromium-browser-clang/Mac_arm64/rust-toolchain-96a18bf5ffa2b24f9cf3d1c731a9eb121c1acad9-4-llvmorg-24-init-17044-gc3223914.tar.xz` | 259.5 MB |
| gn `git_revision:4df39f48…` | CIPD `gn/gn/mac-arm64` (`chrome-infra-packages.appspot.com`) | a few MB (not measured) |
| ninja `version:3@1.12.1.chromium.4` | CIPD `infra/3pp/tools/ninja/mac-arm64` | under 1 MB (not measured) |
| macOS SDK | Xcode, already installed here (27.2, SDK 27.2). 159's official builds pin SDK 27.0 (`26A425`) | — |

**Rust is needed.** At 159, `//base` depends on Rust unconditionally (`base/BUILD.gn`: `logging/rust_logger`,
`//third_party/rust/serde_json_lenient/v0_2/wrapper`, `base64_rust_shim`). NaiveProxy patches these out; we do not, so
`//base` stays what Chrome runs, at the cost of 260 MB to download.

**Addition E, Linux x64 and Windows x64** (`fetch-sources.sh --platform linux-x64` or `win-x64`). The sources are the
same; the toolchain is the same revisions, from the same places, for the other host:

| What | Linux x64 | Windows x64 |
| --- | --- | --- |
| clang, the same archive | `…/chromium-browser-clang/Linux_x64/`, 58.9 MB | `…/chromium-browser-clang/Win/`, 53.3 MB |
| Rust, the same archive | `…/Linux_x64/`, 287.9 MB | `…/Win/`, 427.8 MB |
| gn, ninja | CIPD `linux-amd64` | CIPD `windows-amd64` |
| System headers and libraries | Chromium's Debian bullseye sysroot, `commondatastorage.googleapis.com/chrome-linux-sysroot/f851add76bdae472fb6c94b4f920bc4a132d85ac607951391297f636af7e934e`, 19.3 MB, checked against that SHA-256 (`build/linux/sysroot_scripts/sysroots.json` at the tag) | Visual Studio 2022 and the Windows SDK 10.0.26100, already installed, as Chromium's Windows build instructions say |

Sizes are the servers' `Content-Length` on 2026-12-06. The script runs on Linux for both: a Windows tree is fetched
from WSL onto a Windows drive, then built from Windows. Asked for on 2026-12-06.

### Building

Our directory is [`native/lilyframe-cronet/lfnet`](../native/lilyframe-cronet/lfnet/README.md), copied to
`src/lilyframe/net`. It holds `lfnet.h`, `lfnet.cc`, `BUILD.gn`, the version template, the export lists, gn's
dotfile `lfnet.gn` (Chromium's `//.gn` imports ANGLE's settings and names Chromium's bundled Python), the args in
`args.gn`, the `gclient_args.gni` gclient would have written, and `fetch-sources.sh`. It defines one target: `//lilyframe/net:lfnet`, the shared library over `//net`, `//base` and `//url`, exporting
`lfnet_*` only. `lfnet.cc` and `BUILD.gn` build on macOS arm64 at 159 (2026-12-01); the README has the commands. No
C++ unit test target is planned: the conformance test is the crate's contract run against the built library
(`LILYFRAME_CRONET=… cargo test --test abi --test real`).

- **On this Mac, first:** `args.gn`: `is_debug=false is_component_build=false is_official_build=false symbol_level=0
  use_platform_icu_alternatives=true disable_file_support=true enable_websockets=true
  use_partition_alloc_as_malloc=false use_allocator_shim=false enable_backup_ref_ptr_support=false
  use_alloc_token=false target_cpu="arm64"`, and
  `enable_device_bound_sessions=false enable_mdns=false enable_disk_cache_sql_backend=false enable_reporting=false`:
  their macOS defaults would bring SQLite, ICU's code and re2 (three more `DEPS` repositories) for features lfnet
  does not expose; `.local` names still resolve through the system's resolver. `enable_js_protobuf=false`, as
  Cronet's own build has it: the `protoc` that compiles `//net`'s protos needs no JavaScript generator (one more
  repository, `protobuf-javascript`). `enable_perfetto_re2=false`: Perfetto, which `//base` traces through, then uses
  `<regex>` for its regex helper instead of re2. Not an official build, so no PGO
  profile to download and no ThinLTO cache, and the installed SDK is accepted. The allocator stays inside the
  library: a library loaded into FrogEngine's or Node's process must not replace that process's `malloc`. Two more
  args follow from that, because Chromium asserts them without PartitionAlloc as `malloc`: no BackupRefPtr (it guards
  only what PartitionAlloc allocates), and no `-fsanitize=alloc-token` (it tags allocations for the allocator shim).
- **Shipped builds, on CI:** the same plus `is_official_build=true`, `chrome_pgo_phase=0` (Chrome's PGO profiles are
  for the browser and are one more download) and, on a Mac without Google's pinned Xcode,
  `mac_allow_system_xcode_for_official_builds_for_testing=true`, as NaiveProxy does.
- `osx-x64` is a second output directory on the same Mac (`target_cpu="x64"`); Windows and Linux build on their own CI
  runners.

### Disk and time

| | Size |
| --- | --- |
| Source files (sparse, without tests and data) | 0.45 to 0.8 GB (measured, above) |
| `.git` (the fetched blobs, compressed, and the tag's tree objects) | about 0.4 GB (estimate) |
| clang, unpacked | about 0.3 GB (estimate from the 45 MB archive) |
| Rust toolchain, unpacked | about 1.2 GB (estimate from the 260 MB archive) |
| gn, ninja | under 0.01 GB |
| Build output, one architecture | 1.5 to 2 GB (estimate: about 6,000 compile units without symbols) |
| **Total** | **about 4 to 4.7 GB** |
| Margin kept free | 1.5 GiB |

**So the build starts only with at least 6.5 GiB free** (3.6 GiB on 2026-11-30 at 21:10, 6.0 GiB later that day). The downloads come to about
0.8 GB in all. Time, estimated: the fetches take minutes; the first build of about 6,000 compile units takes 20 to 40
minutes on this MacBook Pro, and rebuilds of our directory take seconds.

### Signing and provenance

- **macOS:** the library and the service are signed with the Developer ID of whoever ships LilyFrame (`codesign
  --options runtime --timestamp`) and notarised. A hardened-runtime app loads only libraries signed by its own team, so
  a library signed by anyone else would need the app to give up library validation, which it must not.
- **Windows:** Authenticode (`signtool`) on `lfnet.dll` and the service.
- **Every platform:** the package's `PROVENANCE` gives the Chromium tag and commit, each `DEPS` revision used, the
  clang, Rust, gn and ninja revisions, the GN arguments, our directory's commit and each output's SHA-256. Chromium's
  builds are deterministic for a given toolchain and arguments, so a second machine can rebuild and compare.
  `frog install` already checks each native file's SHA-256 (`FrogNativeFetcher`).

**No vendor ships desktop Cronet or `//net`:** `gs://chromium-cronet` holds `android/`, `ios/` and `experimental/`
only ([What exists](#what-exists-checked-2026-11-30)), so there is nothing official to download instead of building.

## The ABI, `lfnet.h`

[`native/lilyframe-cronet/lfnet/lfnet.h`](../native/lilyframe-cronet/lfnet/lfnet.h), version 1 (HTTP), is the one
C ABI every consumer calls. [`lfnet.cc`](../native/lilyframe-cronet/lfnet/lfnet.cc) implements it over
`net::URLRequest` at Chrome 159. It builds on macOS arm64 and passes the contract: its
[README](../native/lilyframe-cronet/lfnet/README.md) explains how it works and how it is built and checked.

- **Shape.** An engine is one `URLRequestContext` on its own network thread, and a request is one hop. Calls are
  pull-style and thread-safe. `lfnet_request_wait_head` and `lfnet_request_read` block for up to a timeout the caller
  gives. An optional `notify` callback lets an asynchronous consumer wait in its own way. Structures passed in start
  with their `size`, so a consumer built against an older header keeps working. Every negative result is one of
  Chromium's net errors, and `lfnet_error_name` gives its name.
- **Connecting.** With `LFNET_REQUEST_PAUSE_ON_CONNECT`, a request stops in `URLRequest::Delegate::OnConnected`,
  before anything is sent, and waits for `lfnet_request_resume`. This can happen once per connection the request
  uses. `lfnet_request_endpoint` gives the address. Its `via` says whose address it is, from `net::TransportType`:
  `DIRECT` (the server's), `PROXY` (the proxy's), `CACHE` or `CACHE_FROM_PROXY`. The binding refuses an endpoint
  with a `via` or a family it does not know.
- **Headers out.** The caller's own, in its order. The library adds no `User-Agent`, `Cookie`, `Accept-Language` or
  `Referer` of its own. Chromium's `URLRequestHttpJob` gives every request an empty `User-Agent`, and `lfnet.cc`'s
  network delegate removes it unless the caller set one; a caller's empty one is kept. The rules:
  - A name given twice goes out once, where it first came, with its values joined by `, ` (`; ` for `Cookie`).
    Chromium keeps one value per name.
  - The headers the transport writes are refused (`-4`): `Host`, `Connection`, `Content-Length`,
    `Transfer-Encoding`, `Keep-Alive`, `Proxy-Connection`, `TE`, `Trailer`, `Upgrade`. Otherwise
    `HttpNetworkTransaction` would let the caller's replace its own framing.
  - `Referer` goes through `URLRequest::SetReferrer`. It must be an absolute http(s) URL without credentials, given
    once; Chromium sends it without its fragment, after the other headers. The library never clears it, because the
    referrer policy belongs to the caller (`NEVER_CLEAR`). Chromium would silently drop a referrer that is not
    http(s) (`GURL::GetAsReferrer`); `lfnet` refuses it instead, so a consumer drops such a referrer itself.
- **Back.** The head as Chromium received it: status, status text, headers in order with repeats, the URL, ALPN
  protocol, `was_cached`, the endpoint and a redirect's `Location`. Then the decoded body. The library holds at most
  about 1 MiB the caller has not read, and stops reading the network beyond that. Upload progress
  (`LFNET_UPLOAD_PROGRESS`) comes before the head, and the last report says how much of the body went out before the
  answer.
- **What it never does:** follow a redirect, keep a cookie, continue past a certificate error, answer an
  authentication challenge (the 401 or 407 is the head), send a client certificate (`-110`), or claim a user agent.

**How it is held to its word.** `src/testing.rs` is a stand-in that exports the same functions over plain HTTP/1.1.
`tests/abi.rs` runs four checks:

- It compiles `lfnet.h` as C and as C++ against the Rust mirror (`src/api.rs`), comparing every size, offset and
  constant.
- It loads the stand-in from a C program, as P/Invoke will.
- It checks that `lfnet.cc` defines, and the export lists name, exactly the functions the header declares.
- It runs **the contract**: refusals, timeouts, notify, the headers that reach the server, the Referer rule, upload
  progress, cancellation from another thread, `LFNET_BUSY`.

The contract runs against the stand-in on every `cargo test`, and against Chromium when `LILYFRAME_CRONET` names the
built library. That second run is `lfnet.cc`'s conformance test.

**Version 1's limits**, said rather than hidden:

- No WebSocket, no certificate verifier hook, no proxy authentication, no streamed upload (the body is copied whole).
  These are for version 2.
- `storage_path` keeps the disk cache and the HSTS entries servers set. It does not keep HTTP server properties or
  `Alt-Svc`, so HTTP/3 is used only once a server advertises it in the same run.
- No Reporting API or Network Error Logging: nothing is reported anywhere.
- Certificate Transparency is not enforced. Chrome gets its CT log list from the component updater, which
  `//net` alone does not have. HSTS preloading is kept
  (`include_transport_security_state_preload_list`).
- PAC scripts are refused on Linux ([Proxies](#proxies)).

## The binding

A Rust crate, `native/lilyframe-cronet` (library `lilyframe_cronet`), the way `lilyframe-jsbridge` is one. It has no
crate dependencies, the same rule as the bridge's network ("no crate"). It loads Chromium's library at run time with
`dlopen` / `LoadLibraryW` and resolves the functions it needs. **Nothing links against Chromium at build time**, so
LilyFrame builds and runs without the package.

What it gives:

- `Engine`: one `lfnet_engine` per process, started on first use, with Chromium's defaults: HTTP/2, QUIC, brotli and
  zstd on, the system's proxy settings, no HTTP cache. It has **no user agent**: `lfnet.h` has no option for one,
  and each request carries the caller's own `User-Agent` header or none.
- `Engine::start(request) -> Call`, then `Call::head` and `Call::read`: **one hop**. The head blocks the calling
  thread, and the body is read in chunks after it. A redirect is a head with its 3xx status and its `Location`, and
  the request ends there. Nothing is followed, because every consumer follows redirects itself: the bridge checks its
  policy at each hop, unbound-electron runs `webRequest` and cookies at each hop, and FrogEngine's handler follows
  them only when its caller asks. Errors carry Chromium's own net error number (`-105`, `-202`…), not a translation.
- `Call::head_checked` stops once the request has connected and before anything is sent
  (`LFNET_REQUEST_PAUSE_ON_CONNECT`). It shows the caller where it connected, as a `Connected { address, via }`
  ([The local network check](#the-local-network-check-bridge-audit-e3)), and continues only if the caller agrees.
- Upload progress, cancellation from any thread (`Canceller`). A timeout is the caller's.

**One C ABI for all three consumers: the library's.** The product library exports `lfnet_*`. The Rust crate binds it
for the bridge and the service, and FrogEngine binds the same functions from C#. No consumer gets an ABI of its own
(there is no `lfcr_*` layer re-exporting the crate), so one header, one ABI version and one set of tests describe what
every consumer calls.

How the three consumers reach it:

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
- **FrogEngine** binds `lfnet_*` with P/Invoke (`NativeLibrary.Load` on the package's library, then the functions it
  needs), as `Core/Native/NativeEngine.cs` reaches the engine's native layer. Its LilyFrame host's pages use the JS
  bridge, so they reach the library through the bridge's transport above
  ([FrogEngine](#frogengine-the-third-consumer)).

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
4. **Otherwise the built-in network**: WinHTTP, NSURLSession or none for the bridge; Node's own http, https and
   http2 for unbound-electron.

The library is loaded and checked before the first request. It must exist, have every function the binding needs,
report an ABI version the binding knows, and start an engine. **A library named (by the project's package or
`LILYFRAME_CRONET`) is required**: one that fails any of these is an error, never a fallback, with or without
`LILYFRAME_NETWORK=cronet`. One message on stderr names the path and the reason, and every request then fails with it
(a `NetworkError` in the bridge, `net::ERR_FAILED` in unbound-electron, which also needs a service to run the library)
rather than go out through another stack. A package listed but not installed, or without a library for this
platform, names none: the host's warning, and the built-in network. The choice is printed with `LILYFRAME_TRACE_NET=1` (`net: cronet <Chromium's version> (<library>)`, `net: system`, or
`net: unavailable: <why>`).

In the bridge, the transports stay modules with the same two functions. `sys` is no longer chosen by `cfg` alone:
`net::transport()` answers the one chosen at start-up, the compiled-in system module or Cronet.

## What changes

| | Built-in (today) | With `lilyframe_cronet` |
| --- | --- | --- |
| TLS | Bridge: SChannel (WinHTTP) or Apple's (NSURLSession). unbound-electron: OpenSSL (Node) | BoringSSL, configured as Chromium's `//net` configures it (its ALPN list, GREASE and other extensions) |
| Protocols | Bridge: HTTP/1.1 and HTTP/2 as the system decides. unbound-electron: HTTP/1.1, HTTP/2 by ALPN | HTTP/1.1, HTTP/2, HTTP/3 (QUIC, after an `Alt-Svc`) |
| Content encodings | The system's: gzip, deflate, br on recent macOS. unbound-electron: gzip, deflate, br, zstd | gzip, deflate, br, zstd: Chromium writes `Accept-Encoding` and decodes |
| Certificate verification | The system's | Chromium's verifier as built for each platform (to confirm in the build: the system's trust store, and on macOS and Windows Chromium's own verifier over it) |
| Error codes | Mapped from the system's or Node's (`netError()`) | Chromium's own, given as they are |

### Cookies

`lfnet` keeps **no cookies**, as Cronet kept none. Its context is built with `SetCookieStore(nullptr)` and every
request disallows credentials. `URLRequestHttpJob` adds a `Cookie` header only from a cookie store
(`ShouldAddCookieHeader()`, Chromium 159), so a `Cookie` header the caller sets goes out unchanged, and every
`Set-Cookie` comes back in the headers' list. The cookie store stays the caller's.

- **The bridge** sends and keeps no cookies today (its threat model), and that does not change.
- **unbound-electron**: the session's jar (`cookies.cjs`) stays the only store. `respond` adds the `Cookie` header
  before `send()` and stores the `Set-Cookie` lines after it, at every hop, as now.

### Redirects

Each call to the transport is one hop. A 3xx comes back as a head: `lfnet.cc` defers the redirect in
`OnReceivedRedirect`, publishes the head with the absolute `Location` and ends the request. The caller decides:

- **the bridge** applies its policy (allowed origin, local network, mixed content) at each hop, as it does with
  WinHTTP;
- **unbound-electron** runs `webRequest`'s `onBeforeRedirect`, `will-redirect` and cookies per hop.

Later, Chromium's own redirect rules (which method and headers change at each hop) can be used instead: the transport
calls `FollowRedirect` after a per-hop check rather than cancelling. That gives the same results with one request
instead of several. The redirect rules the consumers implement are fetch's, which are Chromium's, so this is an
optimisation, not a change in behaviour.

### Certificate errors

Chromium's verifier decides. A failure is one of Chromium's `-2xx` certificate errors (`ERR_CERT_COMMON_NAME_INVALID`,
`ERR_CERT_DATE_INVALID`, `ERR_CERT_AUTHORITY_INVALID`…), passed on as it is. unbound-electron's `did-fail-load`
already speaks those codes.

- **Nothing turns validation off.** The bridge has no such option, and the package adds none.
- **Electron's overrides** (`session.setCertificateVerifyProc`, `app.on('certificate-error')` with
  `callback(true)`) need a verifier hook, which Cronet's C API never had and `lfnet.h` version 1 does not have
  either. Version 2 adds one: a callback with the chain and Chromium's verdict, whose answer is the app's, as in
  Electron. Until then these remain "accepted, not applied", as they are with Node's TLS today. `lfnet.cc` answers every
  certificate error with `CancelWithSSLError`, so the request fails with Chromium's own `-2xx`.
- **HSTS** comes with `//net`. Chromium's preloaded HSTS list is a build argument
  (`include_transport_security_state_preload_list`): our build keeps it, as Chrome's does.

### Proxies

By default an engine uses the system's proxy settings and PAC scripts, as Cronet did on desktop:
`net::ProxyConfigService::CreateSystemProxyConfigService` and the system proxy resolver. That is better than today's
unbound-electron, where Node's requests go direct, and the same as the bridge's WinHTTP and NSURLSession.

- `lfnet_engine_options.proxy_mode` also takes `LFNET_PROXY_DIRECT`, `LFNET_PROXY_FIXED` (`proxy_rules` and
  `proxy_bypass` in Chromium's syntax, which is Electron's `proxyRules`) and `LFNET_PROXY_PAC` (`pac_url`).
  Electron's `session.setProxy({ proxyRules, pacScript, mode })` and `--proxy-server` become one engine per
  `session` partition that has a proxy.
- **A PAC script is refused on Linux** (`ERR_NOT_IMPLEMENTED`, with the reason). There Chromium evaluates PAC with
  V8, which the library does not carry, and going direct instead would be a silent fallback. macOS and Windows use
  the system's evaluator.
- Through a proxy, the endpoint a request reports is the proxy's, and `via` says so (`LFNET_VIA_PROXY`).
- Proxy authentication prompts (Electron's `login` event) come later, with the same callback mechanism as certificates.

### `webRequest` and protocol handlers

Unchanged. Both run in unbound-electron's main process before and after `send()` (`protocol.cjs` `respond`):

- `protocol.handle('https')` answers instead of the network, so Cronet never sees those requests;
- `onBeforeRequest`, `onBeforeSendHeaders`, `onHeadersReceived` and `onCompleted` see the same request and response.

Chromium's own details can now be filled where they were guessed: `fromCache` from `was_cached`, `ip` from the remote
endpoint (`lfnet_head.remote`). Custom schemes (`fluxer-app://`) never reach the network.

### Headers Chromium's `//net` does not add

Chromium's `//net` writes the request line, `Host`, `Connection`, `Accept-Encoding` and the body's headers. It does not
write what Chrome's browser and network-service layers add above it:

- `User-Agent`: none. `URLRequestHttpJob` does write an empty one when the context has no user agent (Chromium 159),
  and `lfnet.cc` takes it back out ([The ABI](#the-abi-lfneth)). The contract checks what reaches the server;
- `Accept-Language` (empty here too);
- `Sec-Fetch-*` (Fetch Metadata);
- `Sec-CH-UA*` (client hints);
- `Origin` and `Referer` policy;
- `Upgrade-Insecure-Requests`.

So `lilyframe_cronet` does not fix headers. unbound-electron already writes a browser's `Accept`, `Accept-Language`,
`Referer` and `Origin` (`network.cjs`), and since round 8 Fetch Metadata (`Sec-Fetch-*`, which Chromium's network
service writes above `//net`, so it reaches `lilyframe_cronet` as the request's own headers). Client hints
naming a browser brand are never sent: a brand list may only name what LilyFrame honestly is. The `User-Agent` is the
app's or the user's own (`UNBOUND_ELECTRON_USER_AGENT`, `LILYFRAME_USER_AGENT`), never a value the package supplies.

QUIC has a "user agent id" of its own. Cronet filled it with the application's name and Cronet's version.
`lfnet.cc` sets none (`QuicParams::user_agent_id` stays empty), and the first build checks what goes out.

### The local network check (bridge audit E3)

The bridge refuses a page's request that reaches the user's machine or local network unless the host names that
origin. It checks twice: the name's resolution before connecting (`check_resolved`), and the address the transport
really connected to (`check_remote`), which defeats DNS rebinding.

- Cronet's `UrlResponseInfo` had no remote address, so with Cronet's C API only the first check could run.
- `lfnet.h` gives the address **before anything is sent**: the bridge's Chromium transport starts every request with
  `LFNET_REQUEST_PAUSE_ON_CONNECT` and runs `check_remote` on the endpoint in `OnConnected`. A refused address
  ends the request with `ERR_BLOCKED_BY_CLIENT` before the request line is written. The head carries the endpoint
  too. So both checks run on every platform, Windows included.
- Through a proxy the address is the proxy's (`via` says so), which is what the bridge's other transports check as
  well (`src/net/mod.rs`, "Known limits").

### WebSocket

Cronet has no WebSocket API, and `lfnet.h` version 1 has none either. Chromium's WebSockets live in `//net`
(`net/websockets`), and Chrome's network service exposes them. Until `lfnet.h` version 2 exposes them too:

- the bridge's `WebSocket` stays on the system's transport;
- unbound-electron's pages' `WebSocket` stays on the bridge's network, as documented in `electron-compat.md`.

A WebSocket's TLS is then the system's while HTTP's is Chromium's. This is a known gap, not a disguise.

### HTTP cache, `net.fetch`, others

- **The HTTP cache**: `lfnet_engine_options.cache_mode` is `NONE`, `MEMORY` or `DISK` (under `storage_path`). The
  binding uses `NONE` for now. Electron's disk cache under `userData/Cache` comes with the shared network service.
  Persisting HTTP server properties, so that HTTP/3 serves a later run's first request as in Chrome, is not in
  version 1.
- **The main process's own `net.fetch` and `net.request`** (unbound-electron) go through `network.send` since round 8,
  so through the service when Chromium's network is chosen. Their body then comes whole before it is handed over as
  a stream (round 8's `stream`), and the request's 300 s timeout covers all of it: the service streaming a body as
  it arrives is version 2. A reload's `cache` becomes the `Cache-Control` and `Pragma` Chromium's HTTP cache reads
  (`http_cache_transaction.cc`), and an `AbortSignal` cancels the request in the service.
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
                          native cronet <rid> native/<rid>/<liblfnet.dylib | liblfnet.so | lfnet.dll>
                          native lilyframe_cronet_service <rid> native/<rid>/lilyframe-cronet-service[.exe]
README.md
LICENSE                   Chromium's BSD-3 licence
THIRD_PARTY_NOTICES       generated for the library's dependencies (licenses.py)
PROVENANCE                the Chromium tag and commit, the GN arguments, our C ABI's commit, the patches,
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
- **FrogEngine** reads the same manifest with the same rules: its LilyFrame host in `LilyModules.LoadProject`, its
  other clients through one shared helper ([below](#frogengine-the-third-consumer)).

A package never names a library outside itself, and nothing found beside a page's content chooses the network (the
trust model: only the project's manifest and the host's environment do).

## FrogEngine, the third consumer

FrogEngine (`~/RiderProjects/FrogEngine-Csharp`) reaches Chromium's network through the same library and the same C
ABI as the others. This section is the design only: nothing in that repository changes with this branch. The code
goes later on a branch cut from that repository's `origin/lilyframe/main`, as a step of its own.

### Where FrogEngine makes HTTP requests today

Found on `origin/lilyframe/main` (`5ba1d883`), 2026-11-30:

| Where | What it requests | Today | With the package |
| --- | --- | --- | --- |
| `Froglet.Packages/FrogHttpRegistry.cs` | The package registry: search, metadata, archives | `HttpClient`, 100 s, `User-Agent: frog/<version>`; takes an `HttpMessageHandler` | The handler below |
| `Froglet.Packages/FrogNativeFetcher.cs`, `FrogNativeInstaller.cs` | Packages' native binaries: HTTPS only, SHA-256 checked, redirects followed by hand (5 at most) | `SocketsHttpHandler` (no automatic redirect, no cookies, system proxy, no decompression, 30 s to connect); both take a handler | The handler below, one hop per call as now |
| `LilyFrame.FrogEngine/LilyImages.cs` | Images of the C# host's LilyFrame pages, cached on disk | A static `HttpClient` over `SocketsHttpHandler` (5 automatic redirects, 20 s, `User-Agent: LilyFrame/0.1`) | The handler below, with its redirect option |
| The C# host's pages (`fetch`, `XMLHttpRequest`, `WebSocket`) | What the page asks | The JS bridge (`lfjs_*`), whose transport is the system's | The bridge's Chromium transport (`src/net/cronet.rs`), chosen when the host starts |
| `Studio/FrogStudio.Collab/CollabSocket.cs` | The collaboration server | `ClientWebSocket` | Unchanged until `lfnet_*` has WebSocket; then the same choice |
| `Studio/FrogStudio/Shell/CollabHost.cs` | A 400 ms probe of a local collaboration server | `HttpClient` | Unchanged: loopback only, nothing for Chromium's network to do |
| `Froglet.Packages.Native/FrogGitFetcher.cs` | Git dependencies | Runs `git`, whose network is its own | Unchanged |
| `Tools/FrogEditor` (`FileDownloadService`, `PythonDownloader`) | Python and files for the old editor | `HttpClient` | Unchanged: Python is being retired |
| Servers: `FrogRegistryServer`, the CLI's dev server, `LspBridge`, `FrogCollabServer`, `LilyFrameConformance` | They answer requests | `HttpListener`, sockets | Nothing to choose: they make none |

`Core` (the engine) makes no HTTP request. Froglet's standard `http` module is server-side only (`HttpRequest` and
`HttpResponse` for handlers, no client), so Froglet programs make no request of their own today. A client added
later uses the handler below.

### The handler

One class, `ChromiumHttpHandler : HttpMessageHandler` (name to settle), in a small assembly both `Froglet.Packages`
and `LilyFrame.FrogEngine` can reference:

- `SendAsync` maps an `HttpRequestMessage` to one `lfnet_*` request: method, URL, the caller's headers exactly as given
  (it adds none, `User-Agent` included), the body. It returns the head and streams the body. A
  `CancellationToken` (and so `HttpClient.Timeout`) cancels the request in Chromium.
- One hop per call by default, as `FrogNativeFetcher` wants. `AllowAutoRedirect` and `MaxAutomaticRedirections`, as
  on `SocketsHttpHandler`, follow redirects in C# with fetch's rules, for `LilyImages`.
- No cookies (Chromium's context keeps none), the system's proxy settings (Chromium's own reading of them), Chromium's
  certificate verifier with no way to turn it off.
- Chromium's error number and name are kept in the `HttpRequestException`'s message and `Data`.

The existing `User-Agent` values (`frog/<version>`, `LilyFrame/0.1`) are those tools naming themselves, set by the
callers. The handler passes them on as given; the package adds nothing.

### How each one chooses

One helper, `ChromiumNetwork.Handler(projectFolder)`, applies the rule of [Choosing the network at
start-up](#choosing-the-network-at-start-up) once per process and returns a `ChromiumHttpHandler` or a
`SocketsHttpHandler`:

1. `LILYFRAME_NETWORK=system` or `cronet`; anything else is an error.
2. The project lists `lilyframe.cronet` (a `froglet.fletproj`: `dependency lilyframe_cronet`) and has it installed: its
   `native` line for this platform names the library (relative, inside the package, links resolved: the same checks
   as the other consumers).
3. `LILYFRAME_CRONET=<library>`.
4. Otherwise `SocketsHttpHandler`, configured as each caller configures it today.

A library named by 2 or 3 that cannot be used is an error, as for the other consumers: the helper returns a handler
whose every request fails with the reason, never `SocketsHttpHandler`.

Per caller:

- **`frog`** (registry, native downloads) passes `ChromiumNetwork.Handler(<the project it runs in>)` to
  `FrogHttpRegistry` and `FrogNativeInstaller`, which already accept a handler. Installing `lilyframe_cronet` itself
  necessarily goes through the system's network: the package is not there yet.
- **`LilyImages`** builds its static client from the same helper, with automatic redirects, when the host loads a
  project.
- **The C# host's pages:** `LilyModules.LoadProject` knows the project's modules; it gets `lilyframe_cronet` in its
  list (so a project listing it is not warned about) and gives the bridge the library before the first world. Not
  through `Environment.SetEnvironmentVariable`: on macOS and Linux .NET keeps its own copy of the environment, which
  the bridge's `getenv` does not see. Either the host sets it natively (`setenv` through P/Invoke) before the bridge
  is loaded, or the bridge's ABI gets one call, made before the first world, that names the library (or says
  Chromium's network is required and none is installed). The second is cleaner and is the proposal; it is a change to
  `lfjs_*`, decided with the bridge.

Every choice is traced with `LILYFRAME_TRACE_NET=1`, in the same words as the other consumers.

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
  unchanged, a `Cookie` sent exactly as given (the contract in `tests/abi.rs` checks most of this already);
- a `Set-Cookie` list returned whole, and no cookie sent on the next request (the library keeps none);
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

**FrogEngine** (with its code, on its own branch):

- the choice: each rule above, the manifest's refusals (absolute path, `..`, a link out of the package), the warning
  when the package is listed but not installed, the error (never `SocketsHttpHandler`) when a library named cannot be
  loaded;
- `ChromiumHttpHandler` against local servers, through a library when `LILYFRAME_CRONET` names one: a GET, a POST,
  one hop, automatic redirects when asked, cancellation and `HttpClient.Timeout`, no header added;
- `FrogNativeFetcher`'s existing tests through both handlers.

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

The binding, the choice and the consumers' paths were written and tested first without Chromium, over stand-ins: the
only builds available were third-party binaries, which are not fetched or run
([What exists](#what-exists-checked-2026-11-30)). Our own build came on 2026-12-01
([The trusted build path](#the-trusted-build-path)): `liblfnet.dylib` at 159.0.8154.34, macOS arm64, and the tests
below pass through Chromium's real network.

What exists on `lily/lilyframe-cronet` (2026-12-01):

- **`lfnet.h`**, the C ABI ([The ABI](#the-abi-lfneth)), with its contract and the export lists, and **`lfnet.cc` and
  `BUILD.gn`**, built at Chromium 159 on macOS arm64 with one small patch to Chromium's tree (the
  [README](../native/lilyframe-cronet/lfnet/README.md) has the steps and what was checked).
- **`native/lilyframe-cronet`**, the crate: the loader (`dlopen`, every `lfnet_*` function resolved before use, the
  ABI version checked, refusals with their reason), one-hop requests with back-pressure, upload progress, the pause on
  connect and cancellation from any thread, the process's choice (`select.rs`), the service's protocol
  (`service.rs`, whose head message carries the endpoint and its `via`) and `lilyframe-cronet-service`. Its tests run
  over `testing.rs`, a stand-in exporting the same C functions with plain HTTP/1.1 over local sockets, so the
  binding's every call is exercised, and over the built library when `LILYFRAME_CRONET` names it. Its table of
  Chromium's error names is generated from `net_error_list.h` at 159 and checked against the library's.
- **The bridge's transport** (`src/net/cronet.rs`, feature `net-cronet`, on by default): chosen once per process;
  a library named that cannot be used, or `LILYFRAME_NETWORK=cronet` without one, refuses every request instead of
  falling back. It checks the connected address before anything is sent, and words Chromium's failures as the system
  transports word theirs ("could not connect (net::ERR_CONNECTION_REFUSED)"). The bridge's `fetch` tests run through
  it over the stand-in (`fetch_through_chromiums_network_when_the_process_chose_it`) and, with the library named, all
  of `src/net/tests.rs` through Chromium. `WebSocket` stays on the system's transport.
- **unbound-electron** (`lib/electron/cronet.cjs`, `network.cjs`): the app's `froglet.fletproj` and the package's
  manifest read with the path checks, the service started on first request and reused, its framing, timeouts,
  cancellation and death handled, round 8's `cache`, `signal` and `stream` carried through it, and Node's own http,
  https and http2 kept when nothing chose Chromium. `test/cronet.test.cjs` runs it against a protocol stand-in
  (`test/fixtures/fake-cronet-service.cjs`), against the real service over the crate's stand-in once built
  (`cargo build --example stand-in-service`), and against the real service over Chromium's library when
  `LILYFRAME_CRONET` names it.

Checked through the real library (2026-12-01): the crate's `cargo test` (the contract, the error names, a proxy's
challenge, a PAC script, a server's challenge), the bridge's `cargo test --lib net::` with `LILYFRAME_NETWORK=cronet`
(33 of 33), and unbound-electron's `test/cronet.test.cjs` (14 of 14). Not checked yet: HTTP/2 and QUIC on the wire,
a TLS connection that succeeds (only Chromium's refusal of a self-signed certificate is), the high-water mark over
Chromium, other platforms, and the live checks of the [Test plan](#test-plan).

## Next steps

1. **Done (2026-11-30 to 2026-12-01):** the downloads, each approved by the user from its exact list (the 15 of
   `fetch-sources.sh`, and additions A, B, C and D, [Sources](#sources)); `lfnet.cc` built at 159 on this Mac; the
   contract, then the bridge's and unbound-electron's tests, passing through it ([Prototype](#prototype)).
2. **The build, still:** the high-water mark joins the contract; the install name becomes `@rpath/liblfnet.dylib`;
   HTTP/2 and HTTP/3 checked on the wire against local servers; CI.
3. `lfnet.h` version 2: WebSocket, the certificate verifier hook, proxy authentication, streamed uploads.
4. The package's build and publication (`make-package.cjs`, `PROVENANCE`, `THIRD_PARTY_NOTICES`, signing) for macOS
   arm64 and x64, Windows x64 and arm64, Linux x64 and arm64. The daily check of Chrome stable.
5. FrogLight: `CRONET` in `load_project`, the library given to the bridge.
6. FrogEngine, on a branch from its `origin/lilyframe/main`: `ChromiumHttpHandler`, `ChromiumNetwork`, the C# host's
   call naming the library to the bridge.
7. The shared network service for an app's windows, with the HTTP cache.
8. The live fingerprint check against Chrome of the same version, then Claude desktop.
