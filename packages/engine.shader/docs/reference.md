# engine.shader function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Some constructors and low-level methods accept host-owned resources or internal types. Prefer the public creation helpers when working outside the rendering backend.

## `engine.shader.EngineShader`

Module `engine.shader` · `shader.flet`

### `engine.shader.EngineShader.init`

A shader with one program, made for one window of the engine.

**Signature**

```froglet
EngineShader(shader: Shader, window: Int32)
```

**Example**

```froglet
EngineShader(groundShader, windowId);
```

**Failure behavior**

EngineShader reports unsupported backends, multiple passes, missing SPIR-V on a backend that needs it and program creation failures. Check the engine log before retrying.

### `engine.shader.EngineShader.bind`

The shader and its values are what the engine's next draw uses. Call it again after a value has changed.

**Signature**

```froglet
fun bind()
```

**Example**

```froglet
ground.bind();
```

**Failure behavior**

EngineShader can report a uniform buffer size mismatch or a missing texture slot. Bind only on a live engine window.

### `engine.shader.EngineShader.close`

Release the native shader resources.

**Signature**

```froglet
fun close()
```

**Example**

```froglet
ground.close();
```

**Failure behavior**

Stop drawing with this instance before releasing the owning window. Do not reuse the released handles.

## `engine.shader.EngineTexture`

Module `engine.shader` · `shader.flet`

### `engine.shader.EngineTexture.init`

A picture the engine holds, given by its number, as `texture_create` returns it.

**Signature**

```froglet
EngineTexture(id: UInt32)
```

**Example**

```froglet
EngineTexture(textureId);
```

**Failure behavior**

The handle must refer to a live texture on the active engine device.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
