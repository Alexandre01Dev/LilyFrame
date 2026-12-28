# lilyframe.websocket function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.websocket`

Module `lilyframe.websocket` · `websocket.flet` · `role server`

### `lilyframe.websocket.sockets`

Mount the authenticated notification socket at /socket.

**Signature**

```froglet
fun sockets()
```

**Example**

```froglet
sockets();
```

**Failure behavior**

A connection with no valid session receives 401. Register once before serve. An unavailable adapter raises LILY_UNSUPPORTED.

### `lilyframe.websocket.notify`

Queue a text update for this owner's local WebSocket subscribers.

**Signature**

```froglet
fun notify(owner: String, change: String)
```

**Example**

```froglet
notify("ada", "update");
```

**Failure behavior**

No matching subscriber is a no-op. Slow connections are dropped and disconnected clients need to reload current data.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
