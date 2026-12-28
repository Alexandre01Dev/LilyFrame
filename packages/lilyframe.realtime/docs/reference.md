# lilyframe.realtime function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lilyframe.realtime.Topic`

Module `lilyframe.realtime` · `realtime.flet` · `role server`

### `lilyframe.realtime.Topic.valid`

Run the validator supplied when the topic was created.

**Signature**

```froglet
var valid: fun(String, String): Bool
```

**Example**

```froglet
feed.valid("ada", cookieHeader);
```

**Failure behavior**

A false result closes the affected stream on delivery. A custom validator can throw.

### `lilyframe.realtime.Topic.init`

Each subscriber has an authenticated principal and is checked again for each delivery.

**Signature**

```froglet
Topic(valid: fun(String, String): Bool)
```

**Example**

```froglet
Topic(isSubscribed);
```

**Failure behavior**

The validity callback runs before each delivery. A false result closes the matching subscription.

### `lilyframe.realtime.Topic.listen`

Register an SSE endpoint. Subscribers receive ready and subsequent events for their owner.

**Signature**

```froglet
fun listen(api: LilyServer, path: String, guard: fun(Context): Reply?)
```

**Example**

```froglet
feed.listen(app, "/events", authenticated);
```

**Failure behavior**

Invalid paths raise LILY_PATH. A rejected subscription returns the guard status or 401 when identity is missing.

### `lilyframe.realtime.Topic.publish`

Revalidate and notify open streams belonging to one owner.

**Signature**

```froglet
fun publish(owner: String, message: String)
```

**Example**

```froglet
feed.publish("ada", "update");
```

**Failure behavior**

Closed streams are pruned. Failed revalidation closes a subscription. Keep event data small and handle errors from custom validators.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
