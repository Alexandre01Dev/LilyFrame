# lilyframe.webgl function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Some constructors and low-level methods accept host-owned resources or internal types. Prefer the public creation helpers when working outside the rendering backend.

## `lilyframe.webgl`

Module `lilyframe.webgl` · `webgl.flet`

### `lilyframe.webgl.openContext`

A context of `width`×`height` for WebGL `version` (1 or 2) with an alpha channel, a depth buffer when `depth` is
true, no stencil and no antialiasing, or null: no ANGLE on this machine, a size refused, or the budget spent.

**Signature**

```froglet
fun openContext(width: Int, height: Int, version: Int, depth: Bool = false): Gl?
```

**Example**

```froglet
openContext(256, 256, 2, true);
```

**Failure behavior**

Returns null if ANGLE setup or context creation fails. Native library loading requires both host mappings.

### `lilyframe.webgl.call`

One call on `gl` (the request without its context): the answer as JSON, {"ret":...} or {"error":...}.

**Signature**

```froglet
fun call(gl: Gl, request: String): String
```

**Example**

```froglet
call(gl, "createObject 1");
```

**Failure behavior**

Read the JSON error field when there is no return value. A closed context returns an error object.

### `lilyframe.webgl.callWith`

One call with a list for its `@` argument.

**Signature**

```froglet
fun callWith(gl: Gl, request: String, data: List<Float>): String
```

**Example**

```froglet
callWith(gl, "bufferData 0x8892 0 0x88E4 @f32 1 0 0", vertices);
```

**Failure behavior**

Bind an array buffer first. Closed contexts and failed native calls report a JSON error.

### `lilyframe.webgl.readPixels`

The RGBA bytes of a rectangle of the drawing buffer, bottom row first (OpenGL's order); [] when refused.

**Signature**

```froglet
fun readPixels(gl: Gl, x: Int, y: Int, width: Int, height: Int): List<Int>
```

**Example**

```froglet
readPixels(gl, 0, 0, 1, 1);
```

**Failure behavior**

Returns an empty list when the native reply lacks output. Check that the byte count matches the requested rectangle.

### `lilyframe.webgl.close`

The context and its set freed (its GPU memory with them). Closing twice does nothing more.

**Signature**

```froglet
fun close(gl: Gl)
```

**Example**

```froglet
close(gl);
```

**Failure behavior**

A second close is harmless. Later calls return a closed-context error.

## `lilyframe.webgl.Gl`

Module `lilyframe.webgl` · `webgl.flet`

### `lilyframe.webgl.Gl.init`

One context, in a set of its own (freed with it by `close`). Once closed, a call on it answers {"error":...} and the
library is not asked: the set is gone.

**Signature**

```froglet
Gl(pages: Pointer, id: Int)
```

**Example**

```froglet
Gl(pages, contextId);
```

**Failure behavior**

Use a live host pointer and a context from the same host. Stop issuing calls before teardown.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
