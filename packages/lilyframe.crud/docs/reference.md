# lilyframe.crud function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.crud`

Module `lilyframe.crud` · `crud.flet` · `role server`

### `lilyframe.crud.collection`

A route is bound explicitly. The guard sets ctx.state["user"] before any row lookup.

**Signature**

```froglet
fun collection<I, T>(service: LilyServer, path: String, repo: Repository<I, T>, guard: fun(Context): Reply?, read: fun(String): I, write: fun(T): String, changed: fun(String, String): Void)
```

**Example**

```froglet
collection(app, "/tasks", tasks, authenticated, readDraft, writeTask, changed);
```

**Failure behavior**

Registration rejects invalid or duplicate routes. The guard must supply a user or LILY_SCOPE is raised. Input, missing rows, stale writes and media type errors map to HTTP 400, 404, 409 and 415. A notification failure happens after the commit.

## `lilyframe.crud.client`

Module `lilyframe.crud.client` · `crud/client.flet` · `role client`

### `lilyframe.crud.client.client`

Build typed create, read, update, delete and page calls around a supplied REST transport.

**Signature**

```froglet
fun client<I, T, P>(path: String, send: fun(String, String, String): Future<Answer>, encode: fun(I): String, read: fun(String): T, readPage: fun(String): P): Collection<I, T, P>
```

**Example**

```froglet
client<Draft, Task, TaskPage>("/tasks", browserRest, encode, decode, readPage);
```

**Failure behavior**

Invalid roots raise LILY_PATH. Each operation can fail in the transport or response decoder.

## `lilyframe.crud.client.Collection`

Module `lilyframe.crud.client` · `crud/client.flet` · `role client`

### `lilyframe.crud.client.Collection.create`

Post an encoded draft and return the created record.

**Signature**

```froglet
create: fun(I): Future<T>
```

**Example**

```froglet
await api.create(Draft(title: "Plan"));
```

**Failure behavior**

Invalid data may fail locally or produce LILY_HTTP_400. A failed response decoder does not undo the server write.

### `lilyframe.crud.client.Collection.get`

Fetch and decode one item by id.

**Signature**

```froglet
get: fun(Int): Future<T>
```

**Example**

```froglet
await api.get(42);
```

**Failure behavior**

LILY_HTTP_404 means the item is missing or belongs to a different owner. LILY_NETWORK means no response arrived.

### `lilyframe.crud.client.Collection.update`

Send a replacement draft and its expected revision with PUT.

**Signature**

```froglet
update: fun(Int, Int, I): Future<T>
```

**Example**

```froglet
await api.update(task.id, task.revision, draft);
```

**Failure behavior**

On LILY_HTTP_409 refresh the record and review the new version before saving again.

### `lilyframe.crud.client.Collection.remove`

Delete a specific revision and decode the previous record.

**Signature**

```froglet
remove: fun(Int, Int): Future<T>
```

**Example**

```froglet
await api.remove(task.id, task.revision);
```

**Failure behavior**

Expect LILY_HTTP_404 for an absent item or LILY_HTTP_409 for a changed revision.

### `lilyframe.crud.client.Collection.page`

Read a page after a cursor. Start at zero and use the returned next cursor.

**Signature**

```froglet
page: fun(Int, Int): Future<P>
```

**Example**

```froglet
await api.page(0, 10);
```

**Failure behavior**

The server rejects invalid cursors or page sizes with LILY_HTTP_400. A decoder error indicates an incompatible page type.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
