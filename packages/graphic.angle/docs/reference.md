# graphic.angle function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

## `graphic.angle`

Module `graphic.angle` · `angle.flet`

### `graphic.angle.open`

ANGLE from the usual places: Ok(what it is) or Err(why there is none).

**Signature**

```froglet
fun open(): Result<String, String>
```

**Example**

```froglet
open();
```

**Failure behavior**

Returns Err with the loader description on failure. Native loading requires the graphic_angle mapping.

### `graphic.angle.openAt`

ANGLE from `path` first (an absolute folder or library file), then the usual places.

**Signature**

```froglet
fun openAt(path: String): Result<String, String>
```

**Example**

```froglet
openAt("/opt/graphics/libEGL.dylib");
```

**Failure behavior**

An unusable provider returns Err. Use a configured local provider path and check the returned description.

### `graphic.angle.owner`

The program's ANGLE, to hand to another library that draws with it (lilyframe.webgl does it by itself): one display
and one thread at a time for both, and neither draws into the other's context.

**Signature**

```froglet
fun owner(): Pointer
```

**Example**

```froglet
owner();
```

**Failure behavior**

Call only after a successful open. The returned pointer belongs to the provider.

### `graphic.angle.renderer`

The GPU renderer a context of OpenGL ES `major` (2 or 3) reports ("ANGLE (Apple, ANGLE Metal Renderer: Apple M1
Pro, ...)"); "" when ANGLE is missing or no context could be made.

**Signature**

```froglet
fun renderer(major: Int): String
```

**Example**

```froglet
renderer(3);
```

**Failure behavior**

The fallback for an unavailable renderer description is an empty string.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
