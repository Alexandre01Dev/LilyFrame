# lilyframe.storage function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.storage`

Module `lilyframe.storage` · `storage.flet` · `role server`

### `lilyframe.storage.attachments`

Mount owner-scoped POST and GET /files/ and GET, HEAD and DELETE /files/{id} before starting the edge.

**Signature**

```froglet
fun attachments(directory: String, maxBytes: Int = 8388608, maxFiles: Int = 1000)
```

**Example**

```froglet
attachments("data/files", 8388608);
```

**Failure behavior**

Invalid bounds or an empty directory raise LILY_INVALID_INPUT. File setup can raise LILY_BACKEND. Uploads can return 401, 408 when they stop before their end, 413 or 415, and 507 to a person who has maxFiles already. Inaccessible files return 404.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
