# lilyframe.willow function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.fletx) include the imports and declarations for complete examples.

Some constructors and low-level methods accept host-owned resources or internal types. Prefer the public creation helpers when working outside the rendering backend.

## `lilyframe.willow`

Module `lilyframe.willow` · `willow.flet`

### `lilyframe.willow.Camera`

`look` is where it looks, `angle` how much it sees from bottom to top, in radians. With `orbit`, who sees the scene
turns around that place: the mouse or a finger that drags what has no `onDrag`, the wheel for nearer and farther, and
the arrows, + and - once the picture has the keyboard. `lowest` is how far under it may go, in radians.

**Signature**

```froglet
fun Camera(at: List<Float>? = null, look: List<Float>? = null, angle: Float = 0.8, near: Float = 0.1, far: Float = 100.0, orbit: Bool = false, lowest: Float = -1.5): Node
```

**Example**

```froglet
Camera(at: [0.0, 1.5, 4.0]);
```

**Failure behavior**

Position and target vectors need three coordinates. A wrong length raises willow.

### `lilyframe.willow.Light`

`kind`: `sun` shines from its place towards the middle, the same everywhere; `lamp` around itself, up to `reach`.
`shadow`: how far around what the camera looks at a sun makes shadows. The smaller, the sharper; 0 for none. One sun
of a scene makes some.

**Signature**

```froglet
fun Light(kind: String = "sun", at: List<Float>? = null, color: List<Float>? = null, strength: Float = 1.0, reach: Float = 10.0, shadow: Float = 0.0): Node
```

**Example**

```froglet
Light(kind: "sun", at: [3.0, 4.0, 2.0]);
```

**Failure behavior**

Use sun or lamp. Unsupported kinds and malformed three-component vectors raise willow.

### `lilyframe.willow.Group`

What it holds moves with it. A state in `turn` makes the group and what it holds again at each change. For what moves
at every picture, give it a `thing` of yours and change that one in `onFrame`: nothing is made again.

**Signature**

```froglet
fun Group(children: List<Node>, at: List<Float>? = null, turn: List<Float>? = null, size: Float? = null, thing: core.Thing? = null, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Group(children: [Box(), Sphere()]);
```

**Failure behavior**

A malformed transform vector can raise willow. Supply child nodes constructed for this scene.

### `lilyframe.willow.Box`

`shape` is its width, height and depth, before `size`.

**Signature**

```froglet
fun Box(at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, shape: List<Float>? = null, material: Material? = null, shader: Shader? = null, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Box(size: 1.5);
```

**Failure behavior**

Transform and shape vectors must contain three numbers or willow can be raised.

### `lilyframe.willow.Sphere`

`size` is its width. `rings`: how fine it is.

**Signature**

```froglet
fun Sphere(at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, rings: Int = 16, material: Material? = null, shader: Shader? = null, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Sphere(size: 0.5, rings: 16);
```

**Failure behavior**

Supply valid transform triples and a useful ring count. Dense spheres increase memory use.

### `lilyframe.willow.Plane`

It lies flat. `squares`: in how many it is cut on each side, for a shader that moves its points.

**Signature**

```froglet
fun Plane(at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, squares: Int = 1, material: Material? = null, shader: Shader? = null, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Plane(size: 6.0, squares: 8);
```

**Failure behavior**

Use positive subdivisions. A malformed position or rotation vector raises willow.

### `lilyframe.willow.Mesh`

Any form. Make it once and keep it: another Form is other buffers.

**Signature**

```froglet
fun Mesh(form: Form, at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, material: Material? = null, shader: Shader? = null, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Mesh(form: shape, material: surface);
```

**Failure behavior**

Mismatched geometry and shader attributes can fail at draw time. A malformed transform raises willow.

### `lilyframe.willow.Points`

Points that no light reaches: `form` is what `points(...)` gives, made once and kept. `dot` is their width in pixels.

**Signature**

```froglet
fun Points(form: Form, at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, color: List<Float>? = null, dot: Float = 3.0, material: Material? = null, shader: Shader? = null): Node
```

**Example**

```froglet
Points(form: cloud, dot: 2.0);
```

**Failure behavior**

Use a point form with position data. Malformed color or transform triples raise willow.

### `lilyframe.willow.Model`

A .glb file, read once for the scene. It shows nothing until it has come.

**Signature**

```froglet
fun Model(src: String, at: List<Float>? = null, turn: List<Float>? = null, size: Float = 1.0, onHover: Any? = null, onClick: Any? = null, onDrag: Any? = null): Node
```

**Example**

```froglet
Model(src: "/models/desk.glb");
```

**Failure behavior**

Loading is asynchronous. An inaccessible or unsupported GLB cannot supply a scene model.

### `lilyframe.willow.Effect`

A shader over the whole picture. Several are drawn one after the other.

**Signature**

```froglet
fun Effect(shader: Shader): Node
```

**Example**

```froglet
Effect(shader: vignette);
```

**Failure behavior**

Pass a shader compatible with the page renderer. Compilation problems surface during rendering.

### `lilyframe.willow.Scene`

The canvas. `onFrame` is called before each picture with the seconds since the last one; without it a picture is
drawn only when something has changed. `label` says to who does not see it what it shows. `fallback` stands there
when the browser has no WebGL2. `onDraw` draws your own things after the scene's.

**Signature**

```froglet
fun Scene(children: List<Node>, label: String = "", className: String = "", ambient: List<Float>? = null, own: Bool = false, onFrame: Any? = null, onDraw: Any? = null, fallback: Node? = null): Node
```

**Example**

```froglet
Scene(children: [Camera(), Light(), Box()]);
```

**Failure behavior**

Provide fallback content on hosts without WebGL2. Callback and asset errors can surface after node construction.

## `lilyframe.willow.host.PageBytes`

Module `lilyframe.willow.host` · `willow/host.flet`

### `lilyframe.willow.host.PageBytes.init`

Typed array adapter for reading page bytes without copying.

**Signature**

```froglet
PageBytes(array: Uint8Array)
```

**Example**

```froglet
PageBytes(bytes);
```

**Failure behavior**

This retains the supplied Uint8Array. Keep it alive and read only within its length.

### `lilyframe.willow.host.PageBytes.length`

Read the byte count from the page's typed array.

**Signature**

```froglet
override fun length(): Int
```

**Example**

```froglet
pageBytes.length();
```

**Failure behavior**

An empty typed array has length zero.

### `lilyframe.willow.host.PageBytes.at`

Read one byte from page-owned storage.

**Signature**

```froglet
override fun at(index: Int): Int
```

**Example**

```froglet
pageBytes.at(0);
```

**Failure behavior**

Keep the index within the typed array bounds.

## `lilyframe.willow.host.PageMaths`

Module `lilyframe.willow.host` · `willow/host.flet`

### `lilyframe.willow.host.PageMaths.init`

The matrices of the scene, computed by the page runtime in Float32Arrays, which the card takes as they are.

**Signature**

```froglet
PageMaths()
```

**Example**

```froglet
PageMaths();
```

**Failure behavior**

Page operations require typed arrays supplied by a compatible runtime.

### `lilyframe.willow.host.PageMaths.matrix`

Create a page-owned identity matrix.

**Signature**

```froglet
override fun matrix(): Any
```

**Example**

```froglet
pageMaths.matrix();
```

**Failure behavior**

The returned matrix belongs to this backend. Use matching accessors when working with other storage types.

### `lilyframe.willow.host.PageMaths.get`

Read a component from a list or page buffer.

**Signature**

```froglet
override fun get(numbers: Any, index: Int): Float
```

**Example**

```froglet
pageMaths.get(transform, 12);
```

**Failure behavior**

An invalid index or incompatible storage can fail at runtime.

### `lilyframe.willow.host.PageMaths.numbers`

Copy a list of numbers to a page Float32Array.

**Signature**

```froglet
override fun numbers(values: List<Float>): Any
```

**Example**

```froglet
pageMaths.numbers([1.0, 2.0, 3.0]);
```

**Failure behavior**

This copies the list. Later edits to the input do not change the page buffer.

### `lilyframe.willow.host.PageMaths.reach`

Test a transformed bounding sphere against the page frustum.

**Signature**

```froglet
override fun reach(matrix: Any, x: Float, y: Float, z: Float, radius: Float, sight: Any): Float
```

**Example**

```froglet
pageMaths.reach(world, 0.0, 0.0, 0.0, 1.0, sight);
```

**Failure behavior**

A negative result indicates that the bounding sphere is outside the visible region.

### `lilyframe.willow.host.PageMaths.fill`

Write each value into page storage.

**Signature**

```froglet
override fun fill(into: Any, values: List<Float>)
```

**Example**

```froglet
pageMaths.fill(matrix, values);
```

**Failure behavior**

Supply a compatible destination and enough space for every value.

### `lilyframe.willow.host.PageMaths.product`

Multiply two page matrices into the destination.

**Signature**

```froglet
override fun product(into: Any, left: Any, right: Any)
```

**Example**

```froglet
pageMaths.product(world, parent, local);
```

**Failure behavior**

Use complete 16-element matrices from the same maths implementation.

### `lilyframe.willow.host.PageMaths.inverse`

Try to invert a page matrix into the destination.

**Signature**

```froglet
override fun inverse(into: Any, of: Any): Bool
```

**Example**

```froglet
pageMaths.inverse(back, world);
```

**Failure behavior**

A singular matrix returns false. Use the destination only on success.

### `lilyframe.willow.host.PageMaths.place`

Compose translation, rotation and scale in a page matrix.

**Signature**

```froglet
override fun place(into: Any, x: Float, y: Float, z: Float, turnX: Float, turnY: Float, turnZ: Float, sizeX: Float, sizeY: Float, sizeZ: Float)
```

**Example**

```froglet
pageMaths.place(local, 1.0, 0.0, 2.0, 0.0, 0.5, 0.0, 1.0, 1.0, 1.0);
```

**Failure behavior**

Zero scale can produce a singular matrix. Check inverse before using it for picking.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
