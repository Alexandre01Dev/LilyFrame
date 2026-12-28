# lilyframe.database function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.database`

Module `lilyframe.database` · `database.flet`

### `lilyframe.database.field`

Describe a required column, optionally referring to an earlier table by integer id.

**Signature**

```froglet
fun field(name: String, kind: String, reference: String = ""): Column
```

**Example**

```froglet
field("authorId", "Int", "authors");
```

**Failure behavior**

Construction accepts strings. Registration rejects an invalid name, scalar type or reference with LILY_INVALID_INPUT.

## `lilyframe.database.Database`

Module `lilyframe.database` · `database.flet`

### `lilyframe.database.Database.init`

The process chooses its database once from LILY_DRIVER and LILY_DSN.

**Signature**

```froglet
Database()
```

**Example**

```froglet
Database();
```

**Failure behavior**

A missing native driver stops loading. Driver or connection failures can report LILY_BACKEND. Close the pool when finished.

### `lilyframe.database.Database.close`

Release the process database pool after all users finish.

**Signature**

```froglet
fun close()
```

**Example**

```froglet
db.close();
```

**Failure behavior**

A second close is harmless. A driver close failure surfaces as LILY_BACKEND.

### `lilyframe.database.Database.now`

Read Unix time in milliseconds for expiry calculations.

**Signature**

```froglet
fun now(): Int
```

**Example**

```froglet
db.now();
```

**Failure behavior**

An unavailable clock operation reports LILY_UNSUPPORTED. The value follows wall time and can move backwards.

### `lilyframe.database.Database.query`

Bind string parameters and return a JSON array with one object per row.

**Signature**

```froglet
fun query(statement: Statement): String
```

**Example**

```froglet
db.query(Statement(sql: "SELECT ? AS title", values: ["Sample"]));
```

**Failure behavior**

SQL errors, driver timeouts and scan failures surface as LILY_BACKEND. PostgreSQL uses numbered markers starting at $1.

### `lilyframe.database.Database.transaction`

Execute ordered statements on a single transaction.

**Signature**

```froglet
fun transaction(statements: List<Statement>)
```

**Example**

```froglet
db.transaction([debit, credit]);
```

**Failure behavior**

An empty batch raises LILY_INVALID_INPUT. A failed statement aborts the transaction and reports LILY_BACKEND. MySQL may commit DDL implicitly.

### `lilyframe.database.Database.migrate`

Apply a named migration once and record completion in lily_versions.

**Signature**

```froglet
fun migrate(version: String, statements: List<Statement>)
```

**Example**

```froglet
db.migrate("addStatusV2", [addStatus]);
```

**Failure behavior**

Invalid version names and empty batches raise LILY_INVALID_INPUT. Database errors raise LILY_BACKEND. An already applied version is skipped.

### `lilyframe.database.Database.pageLimit`

Read the maximum page size from LILY_PAGE_LIMIT.

**Signature**

```froglet
fun pageLimit(): Int
```

**Example**

```froglet
db.pageLimit();
```

**Failure behavior**

Missing, malformed or out-of-range settings fall back to 100.

### `lilyframe.database.Database.register`

Register an ORM schema and create its table if needed.

**Signature**

```froglet
fun register(table: String, fields: List<Column>)
```

**Example**

```froglet
db.register("tasks", [field("title", "String")]);
```

**Failure behavior**

LILY_INVALID_INPUT covers duplicate or reserved columns, unknown types and unresolved references. Missing columns on an existing table can cause LILY_BACKEND. Apply a migration first.

### `lilyframe.database.Database.execute`

Send an owner-scoped operation and a JSON member fragment to the mapper.

**Signature**

```froglet
fun execute(op: String, table: String, owner: String, argument: String): String
```

**Example**

```froglet
db.execute("get", "tasks", "ada", "\"id\":1");
```

**Failure behavior**

Expect LILY_INVALID_INPUT for an unknown model or bad argument, LILY_NOT_FOUND for a missing row, LILY_CONFLICT for stale revisions and LILY_BACKEND for driver errors.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
