# lilyframe.cache function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.cache.Cache`

Module `lilyframe.cache` · `cache.flet`

### `lilyframe.cache.Cache.clock`

Read the clock supplied to this cache.

**Signature**

```froglet
var clock: fun(): Int
```

**Example**

```froglet
cache.clock();
```

**Failure behavior**

The supplied clock can throw. Use a consistent millisecond time base.

### `lilyframe.cache.Cache.init`

Bounded, per-instance LRU. The injected clock is in milliseconds. Use a TTL of zero to disable caching.

**Signature**

```froglet
Cache(capacity: Int, ttl: Int, clock: fun(): Int)
```

**Example**

```froglet
Cache(32, 5000, now);
```

**Failure behavior**

Negative capacity or TTL raises LILY_LIMIT. A zero value disables storage. The clock must report milliseconds.

### `lilyframe.cache.Cache.forget`

Remove one entry, its expiry and its place in the recency list.

**Signature**

```froglet
fun forget(key: String)
```

**Example**

```froglet
cache.forget("ada:42");
```

**Failure behavior**

A missing key is a no-op.

### `lilyframe.cache.Cache.clear`

Drop all stored values and expiry metadata.

**Signature**

```froglet
fun clear()
```

**Example**

```froglet
cache.clear();
```

**Failure behavior**

Clearing an empty cache is safe. Hit and miss counters are retained.

### `lilyframe.cache.Cache.put`

Store or replace a value and restart its lifetime.

**Signature**

```froglet
fun put(key: String, value: String)
```

**Example**

```froglet
cache.put("ada:42", "draft");
```

**Failure behavior**

Zero capacity or TTL disables insertion. At capacity the least recently used entry is evicted. The injected clock may fail.

### `lilyframe.cache.Cache.get`

Read a live value and mark it as most recently used.

**Signature**

```froglet
fun get(key: String): String?
```

**Example**

```froglet
cache.get("ada:42");
```

**Failure behavior**

Missing and expired keys return null. An expiry equal to the current time already counts as a miss.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
