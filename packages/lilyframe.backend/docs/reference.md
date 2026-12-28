# lilyframe.backend function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.backend`

Module `lilyframe.backend` · `backend.flet`

### `lilyframe.backend.adapter`

One UTF-8 reply per call. No database or host pointers cross the boundary.

**Signature**

```froglet
fun adapter(operation: String, key: String = "", payload: String = ""): String
```

**Example**

```froglet
adapter("version");
```

**Failure behavior**

Missing operations raise LILY_UNSUPPORTED. Native faults become LILY_ errors, including LILY_BACKEND for internal failures. Loading the native file requires a matching grant.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
