# lilyframe.openapi function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.openapi.Description`

Module `lilyframe.openapi` · `openapi.flet`

### `lilyframe.openapi.Description.init`

The same fields used to register the repository define the public write and read models.

**Signature**

```froglet
Description(title: String)
```

**Example**

```froglet
Description("Notes");
```

**Failure behavior**

An empty description has no operations. Repeated method and path pairs fail when added.

### `lilyframe.openapi.Description.collection`

Append the draft, item, page and five operation definitions for a guarded resource.

**Signature**

```froglet
fun collection(name: String, path: String, fields: List<Column>)
```

**Example**

```froglet
spec.collection("Task", "/tasks", [field("title", "String")]);
```

**Failure behavior**

LILY_DUPLICATE means a path or generated schema name is taken. Use registered scalar column types and restart with a fresh description after a failed registration.

### `lilyframe.openapi.Description.encode`

Serialize the current collection descriptions as OpenAPI 3.0.3 JSON.

**Signature**

```froglet
fun encode(): String
```

**Example**

```froglet
spec.encode();
```

**Failure behavior**

Encoding does not validate the contract or check route registration. Validate the output before handing it to a client generator.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
