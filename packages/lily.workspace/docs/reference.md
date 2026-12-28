# lily.workspace function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `lily.workspace`

Module `lily.workspace` · `workspace.flet`

### `lily.workspace.ordered`

User preferences are an ordering hint, never permission to add a panel.

**Signature**

```froglet
fun ordered(raw: String, available: List<String>): List<String>
```

**Example**

```froglet
ordered("logs,files", ["files", "logs", "preview"]);
```

**Failure behavior**

Unknown or repeated preferences are ignored. Remaining available ids are appended.

### `lily.workspace.splitPosition`

Keep both panes usable. Below twice the minimum they share the remaining area.

**Signature**

```froglet
fun splitPosition(extent: Int, requested: Int, minimum: Int): Int
```

**Example**

```froglet
splitPosition(900, 20, 160);
```

**Failure behavior**

A nonpositive extent gives zero. Excessive minimum sizes split the available space in half.

### `lily.workspace.dropZone`

Use the nearest outer quarter. The host can reserve a tab strip above it.

**Signature**

```froglet
fun dropZone(x: Float, y: Float, w: Float, h: Float): String
```

**Example**

```froglet
dropZone(10.0, 60.0, 320.0, 180.0);
```

**Failure behavior**

Use positive dimensions. Points outside the edge bands target the center.

## `lily.workspace.Registry`

Module `lily.workspace` · `workspace.flet`

### `lily.workspace.Registry.init`

Only identifiers travel between applications. Hosts bind commands locally.

**Signature**

```froglet
Registry(slots: List<String>)
```

**Example**

```froglet
Registry(["left", "right"]);
```

**Failure behavior**

Only configured slots accept panels. Check the registration result for unknown slots.

### `lily.workspace.Registry.register`

Add a panel under an owner-qualified identifier.

**Signature**

```froglet
fun register(owner: String, item: Panel): Bool
```

**Example**

```froglet
panels.register("editor", inspector);
```

**Failure behavior**

Returns false for invalid ids, unknown slots, blank or oversized titles and duplicate owner and panel pairs.

### `lily.workspace.Registry.remove`

Remove all contributions from the named owner.

**Signature**

```froglet
fun remove(owner: String)
```

**Example**

```froglet
panels.remove("editor");
```

**Failure behavior**

An unknown owner leaves the registry unchanged.

### `lily.workspace.Registry.visible`

Filter a slot by grants and apply the user's preferred order.

**Signature**

```froglet
fun visible(slot: String, grants: List<String>, preference: String): List<Panel>
```

**Example**

```froglet
panels.visible("left", ["project.read"], "editor:files");
```

**Failure behavior**

Missing grants exclude the corresponding panels. Unknown slots yield an empty list.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
