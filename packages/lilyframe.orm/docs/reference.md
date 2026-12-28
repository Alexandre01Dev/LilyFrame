# lilyframe.orm function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.orm`

Module `lilyframe.orm` · `orm.flet`

### `lilyframe.orm.repository`

Register a typed repository with a per-owner read cache. Capacity counts items and TTL is in milliseconds.

**Signature**

```froglet
fun repository<I, T>(db: Database, table: String, fields: List<Column>, encode: fun(I): String, decode: fun(String): T, capacity: Int = 128, ttl: Int = 5000): Repository<I, T>
```

**Example**

```froglet
repository<Draft, Task>(db, "tasks", fields, encode, decode, 64, 2000);
```

**Failure behavior**

Negative cache settings raise LILY_LIMIT. Invalid schema declarations raise LILY_INVALID_INPUT and incompatible tables can cause LILY_BACKEND.

## `lilyframe.orm.Repository`

Module `lilyframe.orm` · `orm.flet`

### `lilyframe.orm.Repository.create`

Insert an owned draft and decode the persisted row with its id and initial revision.

**Signature**

```froglet
create: fun(String, I): T
```

**Example**

```froglet
tasks.create("ada", Draft(title: "Plan"));
```

**Failure behavior**

Draft encoding can fail before the write. Invalid column values raise LILY_INVALID_INPUT. A foreign key violation raises LILY_BACKEND.

### `lilyframe.orm.Repository.get`

Look up one item in this owner's cache, then the database.

**Signature**

```froglet
get: fun(String, Int): T
```

**Example**

```froglet
tasks.get("ada", 42);
```

**Failure behavior**

A missing row or a different owner gives LILY_NOT_FOUND. A nonexpired local cache hit may predate an external write.

### `lilyframe.orm.Repository.update`

Replace the row at the expected revision and invalidate the cached copy.

**Signature**

```froglet
update: fun(String, Int, Int, I): T
```

**Example**

```froglet
tasks.update("ada", task.id, task.revision, draft);
```

**Failure behavior**

LILY_CONFLICT means the version has changed. Reread before retrying. LILY_NOT_FOUND means no visible row. Invalid draft fields raise LILY_INVALID_INPUT.

### `lilyframe.orm.Repository.remove`

Delete the matching revision and return the previous value.

**Signature**

```froglet
remove: fun(String, Int, Int): T
```

**Example**

```froglet
tasks.remove("ada", task.id, task.revision);
```

**Failure behavior**

A missing row raises LILY_NOT_FOUND. A stale revision raises LILY_CONFLICT. Referencing rows can prevent deletion with LILY_BACKEND.

### `lilyframe.orm.Repository.page`

Read a JSON page in id order. Use an empty field and "null" to omit filtering. A zero next cursor ends the list.

**Signature**

```froglet
page: fun(String, Int, Int, String, String): String
```

**Example**

```froglet
tasks.page("ada", 0, 10, "done", "true");
```

**Failure behavior**

A negative cursor, unknown filter, invalid JSON scalar or limit outside 1 through maxPageSize raises LILY_INVALID_INPUT.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
