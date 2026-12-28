# lilyframe.http function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.http`

Module `lilyframe.http` · `http.flet`

### `lilyframe.http.connect`

A named origin and its HTTP transport. The host performs a bounded synchronous request.

**Signature**

```froglet
fun connect(name: String, origin: String): fun(String, String, String): Future<Answer>
```

**Example**

```froglet
connect("catalog", "https://api.example.org");
```

**Failure behavior**

LILY_INVALID_INPUT covers malformed names or origins, LILY_DENIED rejects disallowed schemes and LILY_CONFLICT rejects a duplicate name. Requests can fail with LILY_NETWORK or LILY_LIMIT. Non-2xx responses retain their HTTP status.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
