# lilyframe.rest function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.rest.RequestPath`

Module `lilyframe.rest` · `rest.flet`

### `lilyframe.rest.RequestPath.init`

Make a relative request path. Query values are encoded once at the transport boundary.

**Signature**

```froglet
RequestPath(path: String)
```

**Example**

```froglet
RequestPath("/notes");
```

**Failure behavior**

Start with a trusted base path. Query encoding does not validate the destination.

### `lilyframe.rest.RequestPath.query`

Append one raw query name and value after percent encoding.

**Signature**

```froglet
fun query(key: String, value: String)
```

**Example**

```froglet
target.query("q", "green tea");
```

**Failure behavior**

Repeated keys are retained in order. Passing a pre-encoded value encodes its percent signs again.

### `lilyframe.rest.RequestPath.url`

Join the base path and accumulated query pairs.

**Signature**

```froglet
fun url(): String
```

**Example**

```froglet
target.url();
```

**Failure behavior**

No parameters returns the original path. This builder does not check the origin or authorize the request.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
