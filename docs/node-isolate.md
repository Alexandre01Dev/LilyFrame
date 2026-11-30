# Node programs on a bridge isolate

LilyFrame's JS bridge can run a program written for Node (an ES module or CommonJS script that uses `fs`,
`child_process`, `net` and the rest of Node's modules) on a V8 isolate of the host's own process, on a thread of its
own, instead of in a `node` process beside it. The first program it runs is VsCompiled's extension host: VS Code's
`extensionHostProcess.js`, unchanged, with the extensions it loads. This page says what such a program takes from
Node, how the isolate provides each part, what it does not provide yet, and what it saves.

The code: `native/lilyframe-jsbridge/src/node/` (the runtime), `native/lilyframe-host/src/plugins.rs` and
`jsbridge.rs` (lending it to a plugin), and VsCompiled's `lilyframe/plugins/vscode-exthost` (the switch).

## Why

A `node` process at rest costs about 50 MB of footprint before it runs anything of its own: its own V8 (full
pointers, its own code), its own heap, its own malloc arenas, its own page tables. VsCompiled web's extension host was
50 MB at rest and 70 to 78 MB after use (docs/vscompiled-web-memory.md: V8 26, malloc 17, page tables 5). An isolate
of the host's V8 shares the host's: one copy of V8's code and builtins, the bridge's pointer compression (32-bit
fields, so a smaller heap for the same objects), its code cache, its malloc. What it costs is its own heap.

## The shape

- **The runtime** (`src/node/mod.rs`) runs one isolate per program, each on a thread of its own, with an event loop:
  timers, the host's I/O completions (`io.rs`: sockets, servers, child processes, the fs pool), microtasks and
  `process.nextTick`. It gives the script its natives (`__lf`): system calls (`sys.rs`), streams, compilation through
  the code cache, the module hooks. At rest for `trimAfter` ms it gives its heap back (`low_memory_notification`),
  once until it works again. At rest means its scripts ran under 1 % of that time, not that nothing came: VS Code's
  IPC sends a keep-alive every 5 s each way, so a rest counted from the last event never comes.
- **Node's API is JavaScript** (`src/node/js`, one script made once per process and given to V8 as an external
  string): process and the event loop, util, os, path, url, fs, net, child_process, the smaller modules, the module
  loaders. The npm modules Node's own are compatible with are vendored (`vendor.js`: events, buffer, readable-stream,
  string_decoder...; `tools/make-node-vendor.mjs` makes it). The DOM's URL, TextEncoder, base64 and WHATWG streams are
  shared with the page's realm.
- **The C ABI** (`src/lib.rs`): `lfjs_node_start(options, length, on_exit, user)` starts a program and answers its id
  (0: it could not); `on_exit(user, id, code)` is called on the program's thread once it has ended;
  `lfjs_node_stop(id)` ends one (its script stopped where it is, `terminate_execution`). The options are JSON: `main`,
  `args`, `env` (the program's whole environment), `cwd`, `execPath` (the real node its `fork`s run), `execArgv`,
  `stdio` (`inherit`, `ignore` or `pipe`), `ipc`, `trimAfter`, `name`.
- **The channel to its host** (`lfjs_node_start_piped(options, length, on_exit, on_output, user)`,
  `lfjs_node_input(id, kind, bytes, length)`): the host talks to the program as a parent to a child process.
  `on_output(user, id, kind, bytes, length)`, on the program's thread, gives its stdout (1), its stderr (2), what it gave
  `process.send` as JSON (3) and its disconnect (4). `lfjs_node_input` gives it stdin's bytes (0), stdin's end (1), a
  message as JSON (3) and the host's disconnect (4), and answers 1 when taken, 0 for a program that is not running, and
  -1 for a kind it does not know. With `ipc: true` the program has `process.send`, `process.connected`,
  `process.channel` and `process.on('message' | 'disconnect')`. A message or disconnect listener keeps it alive as in
  Node, and `process.channel.unref()` lets it end. With `stdio: "pipe"`, `process.stdin` is a Readable that keeps the
  loop alive only while it is read (libuv's rule: not while paused or merely there).
- **The host lends it to plugins** (`lilyframe-host/src/plugins.rs`). A plugin may export
  `lf_plugin_node(start, stop)`; before its `init`, the host passes it two trampolines over the bridge's
  `lfjs_node_start`/`lfjs_node_stop`, resolved when the bridge is loaded (`jsbridge::node_runtime()`). A bridge without
  them (an older one, the QuickJS builds, Windows) leaves `start` answering 0, and the plugin runs its own `node`. No
  plugin ABI version change: the export is optional both ways.
- **VsCompiled's switch** (`plugins/vscode-exthost/src/lib.rs`): with `VSCOMPILED_EXTHOST=inproc`, `spawnExtHost`
  starts the same `bootstrap-exthost.mjs` with the same environment (`VSCODE_EXTHOST_IPC_HOOK`, `VSCODE_ESM_ENTRYPOINT`,
  `ELECTRON_RUN_AS_NODE`...) on the lent runtime instead of spawning `node`. Its pid is the host's. Ending the session
  stops the program; its exit is reported as a child's was. Its output is the host's when `LF_TRACE_EXTHOST` is set and
  nowhere otherwise. `VSCOMPILED_EXTHOST_TRIM` (ms, default 10000) is its `trimAfter`.

## Pages' back-ends: `lilyframe.node`

The same runtime serves applications made for LilyFrame, the pages that have the `lilyframe` global. Such an
application's back-end, written for Node, runs on an isolate of the window's process. The user needs no `node`
installed, and the back-end costs no process of its own. examples/NodeBackend is one, and native/froglight/tests/node.rs
runs it.

- **The page's API** (the DOM's `09-host.js`):
  - `start({main, args, cwd, env, ipc})` answers `{id}`. `main` and `cwd` are relative to the site's folder, and
    `cwd` defaults to the site's folder. `env` defaults to this process's environment, and `ipc` is true unless false.
  - `write(id, text | bytes)` and `end(id)` give its stdin; `send(id, value)` gives any JSON value to its
    `process.on('message')`.
  - `disconnect(id)` closes the channel and `kill(id)` ends the program.
  - `listen(id, {onStdout, onStderr, onMessage, onDisconnect, onExit})` gets what it gives. Its output is UTF-8 decoded
    across chunks; a chunk is what came since the host's last frame, so it may hold several writes.
  - `lilyframe` is handed once: a page reads it once and keeps what it needs.
- **The host** (`lilyframe-host/src/node.rs`):
  - It serves `node.available`, `node.start`, `node.write`, `node.end`, `node.send`, `node.disconnect` and
    `node.kill` to a page granted `node`.
  - It queues what the programs give, wakes its loop and hands the batch to the page at the next frame
    (`__lily_node`). `LF_TRACE_NODE=1` prints each start and batch.
- **The capability** `node`:
  - It is granted by the host only: `--grant node`, `capability node` in an approved application's manifest, a host's
    declaration (`LFH_GRANT_NODE`).
  - It is checked twice: by the host, and natively by the bridge (`trust.rs`), as `pty`.
  - It is as strong as `pty`: a Node program does whatever its user can (files, programs, the network). The approval
    says so.
- **A program is its page's.**
  - Only the page that started it reaches it. Another view of the process, or the next page in the same view, gets
    `false` from `write`/`send`/`end` for its id, and `kill` does nothing.
  - Only that page hears from it: each page's scripts have their own token (`node::new_owner`), and the host hands a
    page its own programs' events only.
  - The programs end with their page. When its scripts are dropped (`lfh_view_destroy`, a page replaced in its view),
    `node::stop_owned` forgets them and stops them, and what they give afterwards reaches nobody, as a renderer's work
    ends with its tab.
  - FrogLight starts itself again on a navigation or a reload, so its programs end with the old process.
  - lilyframe-host's tests/abi_node.rs checks this through the C ABI with two views. Each program beats into a file;
    destroying a view stops its program's heartbeat, and the other view's goes on.
- **Not yet:** the program's `fs`, `net` and `child_process` are not confined to the page's granted folders. The
  runtime's system calls are one place where that could be done.

## What the extension host takes from Node, and how the isolate gives it

| What | How the isolate provides it |
|---|---|
| **The IPC with the workbench** | Unchanged: VS Code's `PersistentProtocol` over the unix socket named by `VSCODE_EXTHOST_IPC_HOOK`, a `net.Socket` (below); the plugin bridges that socket to the page as before. |
| **Loading extension code** (`require`, `import`) | CommonJS is Node's `Module` written in JS (07-module.js), so what patches it is called as in Node: VS Code's extension host replaces `_load`, `_resolveFilename` and `_resolveLookupPaths` to give extensions their `vscode` module. ES modules are V8's, linked by the runtime's hooks; a builtin or a CommonJS module imported is a synthetic module of its exports; `module.registerHooks` applies to `import`. Every file is read and compiled by the host, through its code cache. |
| **fs** | The host's system calls (`sys.rs`): synchronous ones on the script's thread, asynchronous ones on the host's pool; `fs.promises`, streams, `Dirent`, `Stats`, `stat` with bigint. |
| **Child processes** | Real processes started by the host (`io.rs`, Rust's `Command`), their pipes `net.Socket`s over the host's threads; `spawn`, `exec`, `execFile` and their `Sync` forms. A child gets the program's environment and cwd. Language servers (Jedi, the JDT LS, `pet`) run this way, as with node. |
| **Sockets** | `net`: unix and TCP sockets and servers on the host's threads; `dns.lookup` (the system's resolver). A failed connect is worded as Node's (`connect ECONNREFUSED 127.0.0.1:1` with `errno`, `code`, `syscall`, `address`, `port`; `getaddrinfo ENOTFOUND <host>`). |
| **HTTP** (`http`, `https`) | HTTP/1.1 in JavaScript over `net` and `tls` (042-http.js): a parser of its own with llhttp's callbacks and error codes (lengths, chunked bodies and trailers, bodies to the end, 1xx, upgrade, CONNECT), and Node's `IncomingMessage`, `ServerResponse`, `Server`, `ClientRequest` and `Agent` after `lib/_http_*.js`: keep-alive and its pool, `Expect: 100-continue`, `clientError` and the 400/431 answers, timeouts, `AbortSignal`. Live Preview's server and its live-reload WebSocket (the `ws` package) run on it. |
| **TLS** (`tls`) | The system's engine (SecureTransport, Security.framework) driven in memory on the program's thread (`src/node/tls.rs`), as Node drives OpenSSL, under a `TLSSocket` that wraps any transport (a socket, a proxy's tunnel). Trust is decided in JavaScript after the handshake, as Node does: the chain against the system's roots, the program's `ca`, or `NODE_EXTRA_CA_CERTS`; the name by Node 26's `checkServerIdentity`; failures with OpenSSL's codes (`CERT_HAS_EXPIRED`, `DEPTH_ZERO_SELF_SIGNED_CERT`...). `getPeerCertificate` comes from an X.509 parser of its own. RSA and EC keys, client certificates, ALPN as a client. |
| **fetch** | `fetch`, `Request`, `Response`, `Headers` and `FormData` with undici's behaviour over the runtime's `http` and `https` (065-fetch.js): a kept-alive `Agent` per scheme, undici's default headers, redirects (20 at most, 303 and POST to GET, credentials dropped across origins), bodies as WHATWG streams (multipart as undici writes and parses it), abort and `AbortSignal.timeout`, `data:`, `blob:`, `about:` and `file:`; failures as `TypeError: fetch failed` with the cause. |
| **Timers, process** | The event loop's: `setTimeout`/`setInterval`/`setImmediate`, `process.nextTick`, `queueMicrotask`; `process.env`, `argv`, `exit`, `hrtime`, `memoryUsage`. The microtasks run once the tick queue is empty, as Node's `processTicksAndRejections` runs them (not after every tick: an `Agent` frees a kept-alive socket on a tick that must come before the promise a response's end resolves). `process.exit` ends the program, never the host; so does `process.kill` of its own pid. Signals sent to the host are the host's: the program never sees them. |
| **crypto** | `randomBytes`/`randomFill`/`randomUUID`, `createHash` and `createHmac` (CommonCrypto on macOS), `timingSafeEqual`. |
| **Streams** | readable-stream 3.6 (vendored) with what Node added since; the WHATWG streams as `stream/web` and as globals (undici needs them). |
| **Native addons** | `process.dlopen` and `require` of a `.node` file load an N-API addon (`src/node/napi.rs`): the bridge exports the part of N-API that node-addon-api addons use and makes its own image global first, so that the addon's `napi_*` (linked `-undefined dynamic_lookup`) bind to it. @vscode/spdlog, which writes `exthost.log`, is one. |
| **The proxy agent** (@vscode/proxy-agent) | It patches `http`, `https`, `net`, `tls` and `WebSocket` (the last a class that does not connect yet, below); it reads the system's certificates on the main thread when `worker_threads.Worker` fails, as it is written to. |
| **URL errors** | `new URL` throws Node's `TypeError: Invalid URL` with `code: 'ERR_INVALID_URL'`, `input` and `base` (the URL class is the DOM's, which keeps Chrome's words in a page). |

## What it does not have yet

Each fails when it is called, with `ERR_LILYFRAME_UNSUPPORTED` (or, for an addon, a missing symbol when it loads),
rather than misbehaving. Importing the module works. The exceptions say so: fetch's undici options are ignored, TLS
above 1.2 is not offered (the handshake settles on 1.2, or fails with a server that will not), and a host name outside
ASCII is kept as it is (no punycode).

| What | What it breaks | How the isolate would give it |
|---|---|---|
| **WebSocket** (the global; its class and prototype exist, a connection never opens) | Extensions that are WebSocket clients through the global (the `ws` package's client works, over `http`'s upgrade). | Over `http`'s upgrade, framing as `ws` does it, undici's events. |
| **http2** (`connect` and the servers throw) | Extensions that speak HTTP/2 (gRPC clients). | Frames and HPACK in JS over `tls`, which needs ALPN on the server side (below). |
| **TLS beyond 1.2**, server-side ALPN, `SNICallback`, encrypted keys, `pfx` | A server that must offer `h2`; TLS 1.3-only servers (1.2 is the ceiling: SecureTransport's). | Network.framework, or a TLS library of our own. |
| **fetch's undici options**: a `dispatcher` (proxy agents passed to fetch), the 300 s headers and body timeouts, the HTTP cache | Code that passes undici a dispatcher (the extension host's proxy patch reaches fetch through `http`, not this). | undici's `Agent` and `ProxyAgent` shapes over the runtime's `Agent`. |
| **worker_threads.Worker** | Extensions that run work in a worker. | One more isolate of the runtime per worker, with a `MessagePort` between the two event loops. |
| **fork's IPC channel** (`fork` runs `execPath`, a real node, without it) | Extensions that fork a node child and `send` to it. | A socket pair as fd 3 and `NODE_CHANNEL_FD`, with Node's JSON serialization. |
| **fs.watch** (a watcher that never fires) | Extensions that watch files themselves (VS Code's own watchers are the workbench's). | FSEvents/kqueue on the host's threads. |
| **zlib** (its shape only) | Extensions that compress or decompress. `fetch` sends no `accept-encoding` and decodes nothing for that reason (node sends `gzip, deflate`, over https `br, gzip, deflate, zstd`). `http` never decodes a body, in Node either: what pipes one through `zlib` breaks. | The system's libz, on the host's pool. |
| **inspector** | Debugging the extension host. | V8's inspector over a socket. |
| **N-API**: calls back into JS, promises, buffers and typed arrays, async work, thread-safe functions, finalizers | Addons that use them (they fail to load). | V8's API for each; finalizers as weak globals. |
| Smaller | `vm` contexts are scopes (`with`), not V8 contexts; `v8.serialize` is JSON; `AsyncLocalStorage` carries its store through synchronous calls only; `path.win32` is `path.posix`; `crypto.subtle` and `X509Certificate` are missing; no punycode: `new URL` and `url.domainToASCII` keep a host name outside ASCII as it is (`bücher.de`, where node has `xn--bcher-kva.de`), so a request to one asks the resolver for that name; the system calls are macOS's (CommonCrypto, `O_SYMLINK`). | Each as Node does it. |

## What it changes for the host

- **A crash is the host's.** A native addon that crashes takes FrogLight down with it; in node it took the extension
  host only. JavaScript cannot: an exception, `process.exit`, a fatal N-API error (`napi_fatal_error` parks the
  program's thread) or an infinite loop end or stall the program, not the host (the loop costs a core until the session
  is ended: `lfjs_node_stop` terminates the script wherever it is).
- **Its end is clean.** When a program ends, the runtime shuts its sockets (the workbench sees the end at once), closes
  its servers and the descriptors it left open, and writes its code caches. Its child processes are left running, as
  Node leaves them; the extension host ends its own.
- **One process less** in the host's tree: activity monitors show FrogLight, the language servers, nothing else.

## HTTP, TLS and fetch

They were stubs (a request failed, a server dropped its connections, `fetch` answered only `data:`). They are now
042-http.js, 041-tls.js with `src/node/tls.rs`, and 065-fetch.js (the tables above).

**Checked against node.** `tests/node/run.sh` runs each case of `tests/node/cases` under node and under the runner, and
compares their outputs as text:

```sh
cd native/lilyframe-jsbridge
LFJS_NODE=target/ptrcomp/release/examples/node bash tests/node/run.sh          # all cases
LFJS_NODE=target/ptrcomp/release/examples/node bash tests/node/run.sh fetch tls  # some
```

A case's first line may give both runs an environment (`// run.sh env: NODE_EXTRA_CA_CERTS=../tls/build/ca.pem`).
`tests/node/tls/make-certs.sh` makes the certificates afresh at each run: a CA, localhost's (RSA as PKCS#1 and PKCS#8,
EC), a self-signed one, another name's, an expired one, a client's. The cases for HTTP:

| Case | What |
|---|---|
| `http-server` | the bytes a server answers to requests written by hand: lengths, chunked, keep-alive, malformed requests (`clientError`, and the 400 without a listener) |
| `http-client` | responses written by hand, what the client writes, the `Agent`'s pool, timeout, abort, upgrade |
| `http-flow` | a WebSocket handshake, a CONNECT tunnel, 1 MB both ways with `pipe` and backpressure, `close` with idle connections |
| `tls` | trust (a CA, none, self-signed, another name, expired, `rejectUnauthorized: false`), keys, the peer's certificate, client certificates, TLS over a socket of the program's, ends and errors |
| `https` | `https.Server` and `https.request` against each other: bodies, chunked, a kept-alive TLS socket reused, an upgrade over TLS, trust errors |
| `fetch` | a local http server and an https one: what the server sees, bodies both ways, keep-alive, redirects, abort, failures, `data:`, `Headers`, `Request`, `Response`, `FormData` |

All 12 cases print the same as node v26.5.0. Nothing the two engines settle differently is printed (node speaks
TLS 1.3 to itself, this runtime 1.2; node's own `fetch` may open a second connection where this one reuses the first).
Also tried on real hosts: `https.get` and `fetch` to example.com and api.github.com with the system's roots,
http://github.com redirected to https, expired.badssl.com refused (`CERT_HAS_EXPIRED`), an unknown host (`ENOTFOUND`).

**Live Preview in VsCompiled, in process** (`VSCOMPILED_EXTHOST=inproc`, a trusted folder with an `index.html` and a
stylesheet, the editor's Live Preview button). Live Preview's server listens on 127.0.0.1:3000 and its live-reload
WebSocket server on 3001, both in froglight's own process. `index.html` (with Live Preview's injected script) and
`style.css` come on one kept-alive connection. The WebSocket handshake answers 101 with the preview's `Origin` and 400
without one, as Live Preview's origin check wants; a client then opens and closes. In the capture, VsCompiled's
terminal fetches the page from that server beside the open preview.

The preview pane itself stays white, with the extension host in node too (the two captures are the same): LilyFrame's
frames, not this runtime. The page is an iframe at a web address, which FrogLight gives to the web view module
(`native/lilyframe-webview`), whose macOS backend has never been built nor run. The preview's own script cannot open its
live-reload WebSocket either: an iframe's world is declared no capability (`froglight/src/js.rs`), so `net` is refused.

Two things trip a scripted check. Typing "Live Preview: Show Preview" into the command palette can run a debug variant,
which needs js-debug (VsCompiled has none); the editor's title button runs `livePreview.start.preview.atFile` itself.
And a preview panel left open by the run before is restored before Live Preview's server runs, and Live Preview's
deserializer throws then (`currentAddress` of undefined): delete the folder's state in `~/.vscompiled/state` first.

**What changed along the way:**

- `process.nextTick` ran the microtasks after every tick; Node runs them once the tick queue is empty.
- `net`: `path: null` is TCP (the `Agent` passes it); `setNoDelay` applies once connected; `destroySoon` destroys once
  what was written is; connect errors are worded as Node's (above).
- `net.Socket` and `TLSSocket` call `destroy`'s callback before failing the writes that wait: the waiting write's error
  used to be the one emitted, so a certificate error under an https request was lost to "socket hang up". An engine
  error under a waiting write is libuv's `write EPROTO`, as Node's TLSWrap reports it.
- `NODE_EXTRA_CA_CERTS` is read when the first secure context is made and added to every context not given its own
  `ca`; a file that cannot be read gives Node's warning and is ignored.
- `new URL` errors are Node's in this runtime, Chrome's in the DOM's (one `invalidURL` for both).
- `run.sh` takes a relative `LFJS_NODE`, reads a case's environment line, and compares as text (a NUL in an output made
  `diff` call it binary).

## Measured

docs/vscompiled-web-memory.md's method (its `mem.sh`): `footprint` of froglight and of every process it starts,
VsCompiled's state put back before every run, the measurement folder untrusted (Restricted Mode, as in that page's
tables), samples at 20, 40 and 120 s at rest and at 20, 40, 95 and 125 s in use (three files opened from quick open and
scrolled, typing, the terminal, the Explorer and Extensions views). The same FrogLight, bridge (pointer compression)
and plugin for both configurations; only `VSCOMPILED_EXTHOST` differs. **node** runs the extension host in node, as
before; **inproc** in process. Two series, the configurations interleaved and the order flipped from round to round:
the first (02:02 to 02:19, two rounds) before the trim fix below, the second (02:34 to 03:00, three rounds) after it.
The machine was shared with other sessions' work: swap 2.9 of 4 GB, load average 7 to 9, 3.2 GB of disk free.
froglight alone moves by 20 MB from series to series (243 to 247 MB at rest under node in the second, 265 to 266 in
the first), so each comparison is within a series.

At rest, MB (total; froglight + node), one cell per round:

| At rest | 20 s | 40 s | 120 s |
|---|---|---|---|
| node, series 1 | 342; 341 | 279; 338 | **316 (266 + 50); 315 (265 + 50)** |
| inproc, series 1 | 258; 252 | 269; 263 | **271; 266** |
| node, series 2 | 313; 317; 335 | 315; 317; 312 | **293 (243 + 50); 296 (246 + 50); 297 (247 + 50)** |
| inproc, series 2 | 279; 240; 291 | 278; 258; 260 | **278; 257; 261** |

At rest at 120 s the extension host in process saves 36 MB on average over the five rounds (303 to 267 MB, 12 %): node's
process is 50 MB in every round, and froglight grows by 3 MB (series 1) to 20 MB (series 2) to carry the isolate.
docs/vscompiled-web-memory.md estimated the isolate at about 18 MB.

In use, series 2 (in none of its six runs did the folder get trusted, see below, so the six did the same work):

| In use | 20 s | 40 s | 95 s | 125 s |
|---|---|---|---|---|
| node | 347; 331; 478 | 476; 478; 462 | 512; 492; 485 | **491 (438 + 53); 472 (420 + 52); 463 (411 + 52)** |
| inproc | 309; 300; 274 | 429; 413; 383 | 450; 440; 424 | **451; 442; 434** |

In process saves 64 MB at 40 s, 58 MB at 95 s and 33 MB at 125 s on average (472 to 408, 496 to 438, 475 to 442 MB).
Node's process is 72 to 75 MB while the workbench works and 52 to 53 MB once it is back at rest; the isolate costs
froglight about 19 MB in both states (442 MB against froglight's 423 under node, at 125 s).

The use scenario is not always the same work. The terminal asks to trust the folder (Restricted Mode), and the `ls`
and Enter the scenario types land on "Trust Folder & Continue" only when the dialog has the focus by then. When they
do, the folder is trusted for the run, the shell starts (a 4 MB `zsh`) and the workbench activates the JavaScript
language's extension at about 70 s (its activation fails: its build is not in VsCompiled's site). In series 1 that
happened in three runs out of four (not the first in process), so only its second round compares like with like: 494
under node, 465 in process at 125 s (29 MB less).

Against VS Code desktop (docs/vscompiled-web-memory.md, 711 MB at rest at 120 s as shipped, 539 to 578 with AI off),
VsCompiled web at rest goes from 293 to 316 MB (56 to 59 % less than VS Code as shipped) to 257 to 278 MB (61 to 64 %
less; 48 to 56 % less than with AI off). The 80 % goal (142 MB or less at rest) stays far: froglight alone is 243 to
278 MB. The extension host was the one other process; what is left to take is froglight's own (that page's "What 80 %
would take": Malloc Small, the drawables and Metal textures kept at rest).

### The at-rest trim

The runtime gave its heap back after `trimAfter` (10 s) without an event. The extension host never got there: VS
Code's IPC sends a keep-alive every 5 s each way. It now counts the time its scripts ran: under 1 % of the last
`trimAfter`, it is at rest (bb67e2f9). With the runner, a script that leaves 150 MB of garbage and then gets a socket
keep-alive every 5 s is at 176 MB 10 s later with the trim, 442 to 457 MB without it (node: 891 MB). In the extension
host it does not show: froglight does not shrink from 95 to 125 s in process in either series (450 to 451, 440 to 442,
424 to 434 after the fix), the heap this use leaves the extension host being small (about 19 MB in all, above).

### With the extensions at work

A folder of its own, trusted for the run (`.venv`, `main.py`, `view.hbs`, `index.html`, `pom.xml`, a Java class), the
Python, Handlebars and Java files opened from quick open at 20 s: in every run the six extensions of
`~/.vscompiled/extensions` and VsCompiled's own activated (Python, Python Environments, Python Debugger, Handlebars,
Live Preview, Language Support for Java), and the same language servers ran as children (`pet`, two Python, the JDT
LS's `java`). 03:14 to 03:21, interleaved (node, inproc, inproc, node). MB:

| | 30 s | 60 s | 100 s |
|---|---|---|---|
| node: total | 781; 778 | 811; 804 | **812; 811** |
| node: froglight + node | 373 + 149; 372 + 144 | 370 + 154; 364 + 149 | **371 + 154; 371 + 149** |
| inproc: total | 672; 682 | 676; 692 | **692; 696** |
| inproc: froglight | 413; 417 | 390; 402 | **405; 406** |
| language servers (both) | 259 to 265 | 286 to 291 | 287 to 291 |

The extension host with its extensions at work is 149 to 154 MB in node; in process it costs froglight 34 to 35 MB
(405 against 371 at 100 s). The whole is 115 to 120 MB smaller (15 %), froglight and the extension host 22 % smaller
(525 to 520 MB against 405 to 406). This is where the isolate gives the most: the extensions' code and objects in a
heap of 32-bit fields, and none of a second process's V8, malloc and page tables.

### Latency and captures

docs/vscompiled-web-memory.md's typing and scrolling run (`FROGLIGHT_TRACE_TIMES`; a copy of VS Code's
`textModel.ts`, 40 keys typed 250 ms apart, five undos, two trackpad gestures), eight runs interleaved (03:06 to
03:31). One (in process) did not type into the editor (33 keys, no gesture drawn) and is left out. The main thread's
work per key (all its frames from one key to the next) and the longest frame per key, median per run, ms:

| | work per key | longest frame per key | scrolling: frames drawn per gesture, work per frame |
|---|---|---|---|
| node | 204; 223; 223; 216 | 67; 65; 66; 66 | 26, 16; 20, 22; 20, 22; 27, 24; 1.4 to 5.0 |
| inproc | 221; 260; 204 | 67; 65; 68 | 26, 21; 29, 21; 29, 15; 1.3 to 2.3 |

No difference beyond the runs' spread: the extension host's thread costs the page's nothing measurable here. (The work
per key is large on this machine, loaded by other sessions; docs/vscompiled-web-memory.md compares it across builds.)

Captures (`--capture`) after 22 s at rest, and with `register.cjs` opened from quick open: at rest the two are the same
to the pixel; with the file, 144 pixels differ, the caret at line 1, column 1 (its blink).
