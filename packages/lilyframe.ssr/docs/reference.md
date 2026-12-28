# lilyframe.ssr function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Fletx entries are listed here alongside the generated Froglet API. Use a page host for DOM operations.

## `lilyframe.ssr`

Module `lilyframe.ssr` · `ssr.flet`

### `lilyframe.ssr.escape`

Encode text before interpolating it into element content or quoted attributes.

**Signature**

```froglet
fun escape(value: String): String
```

**Example**

```froglet
escape("Tea & toast");
```

**Failure behavior**

Empty text remains empty. This operation is for HTML text and quoted attributes, not script or URL validation.

### `lilyframe.ssr.island`

The initial snapshot travels on the island. Only the supplied render callback produces trusted markup.

**Signature**

```froglet
fun island<T>(name: String, data: T, encode: fun(T): String, render: fun(T): String): String
```

**Example**

```froglet
island<String>("title", title, encode, heading);
```

**Failure behavior**

Serializer and renderer failures propagate. Escape dynamic text in the HTML returned by the renderer.

### `lilyframe.ssr.renderPage`

Insert rendered HTML into the shell at the lily-body comment.

**Signature**

```froglet
fun renderPage(template: String, content: String): String
```

**Example**

```froglet
renderPage("<main><!--lily-body--></main>", content);
```

**Failure behavior**

A missing insertion marker raises LILY_TEMPLATE. Multiple markers repeat the content.

## `lilyframe.ssr.client`

Module `lilyframe.ssr.client` · `ssr/client.fletx` · `role client`

### `lilyframe.ssr.client.hydrate`

Restore typed state without replacing the initial DOM or repeating the initial request.

**Signature**

```froglet
fun hydrate<T>(name: String, read: fun(String): T): T
```

**Example**

```froglet
hydrate<Note>("initial", decodeNote);
```

**Failure behavior**

A missing data-snapshot raises LILY_TEMPLATE. The element must exist and read must accept its contents. Handle DOM and decoding failures separately.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
