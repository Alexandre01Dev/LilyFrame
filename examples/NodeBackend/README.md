# NodeBackend: a page and its Node back-end, in one process

An application made for LilyFrame (a page with the `lilyframe` global) whose back-end is a Node program: `backend.js`,
started by the page with `lilyframe.node` and run on an isolate of the JS bridge's V8 **in the window's own process**.
The user needs no `node` installed, and the back-end costs no process of its own (docs/node-isolate.md).

It needs the JS bridge built with V8, from this repository's sources: the one that comes with [FrogLight 0.0.1](https://lilyframe.dev/froglight/) runs no Node program, and the
page then says that it has no Node. The engine is the kit's (`Engine.dylib` on macOS).

```bash
FROG_ENGINE=<the kit's folder>/Engine.dylib \
FROG_JSBRIDGE=native/lilyframe-jsbridge/target/ptrcomp/release/liblilyframe_jsbridge.dylib \
froglight --site examples/NodeBackend/site --app --grant node
```

Without `--grant node` the page has no `lilyframe.node` and says so: a Node program does whatever its user can (files,
programs, the network), so only the host grants it, on the user's decision (an approved application's manifest asks
with `capability node`).

## What it shows

- **Messages both ways.** The back-end sends `{type: 'hello', …}` once started (its Node version, its platform, the
  files of the folder it runs in). The page sends `{type: 'hash', text}`, and `crypto.createHash('sha256')` answers by
  `process.send`.
- **stdout and stderr.** Every `console.log` of the back-end appears on the page's console pane.
- **stdin.** *Write to stdin* sends the text as a line, and the back-end echoes it in upper case.
- **Its end.** *Quit* asks it to stop. It pauses its stdin and disconnects, which leaves nothing to keep it alive. It
  ends with code 0 and the page shows it. *Restart* starts another one.

## The page's side

```js
const powers = globalThis.lilyframe;          // handed once: read it once
const node = powers && powers.node;           // undefined unless granted `node`
const { id } = node.start({ main: 'backend.js' });  // main and cwd: relative to the site's folder
node.listen(id, {
  onStdout: (text) => {}, onStderr: (text) => {},   // UTF-8 decoded; a chunk is what came since the last frame
  onMessage: (value) => {},                         // what the program gave process.send
  onDisconnect: () => {}, onExit: (code) => {},
});
node.send(id, { any: 'JSON value' });         // its process.on('message')
node.write(id, 'text or bytes'); node.end(id); // its stdin
node.disconnect(id); node.kill(id);
```

`start` also takes `args` (strings), `env` (an object of strings; this process's environment when left out) and
`ipc` (true unless `false`: without it, the program has no `process.send`).

## Tested

`native/froglight/tests/node.rs` runs this example in a hidden FrogLight window:

- the hello message arrives;
- the SHA-256 matches `shasum -a 256`;
- the stdin echo comes back;
- Quit ends the back-end with code 0;
- without the grant, the page has no `lilyframe.node`.
