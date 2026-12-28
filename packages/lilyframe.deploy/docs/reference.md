# lilyframe.deploy function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.deploy`

Module `lilyframe.deploy` · `deploy.flet` · `role server`

### `lilyframe.deploy.serve`

Start after registering the routes. The optional edge handles certificate files and streaming uploads.

**Signature**

```froglet
fun serve(service: LilyServer, address: String = "127.0.0.1:8787")
```

**Example**

```froglet
serve(app, "127.0.0.1:0");
```

**Failure behavior**

LILY_DENIED rejects plaintext on a non-loopback listener. LILY_INVALID_INPUT covers incompatible TLS and development settings. Bind and certificate failures may raise LILY_BACKEND.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
