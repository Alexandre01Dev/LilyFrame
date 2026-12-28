# graphic.willow function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.flet) include the imports and declarations for complete examples.

Some constructors and low-level methods accept host-owned resources or internal types. Prefer the public creation helpers when working outside the rendering backend.

## `graphic.willow.Camera`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Camera.init`

It stands at a place and looks at another. It is not a thing of the tree.

**Signature**

```froglet
Camera(at: Vec3? = null, look: Vec3? = null, angle: Float = 0.8, near: Float = 0.1, far: Float = 100.0)
```

**Example**

```froglet
Camera(near: 0.1, far: 100.0);
```

**Failure behavior**

Keep the near plane positive and below the far plane to avoid invalid projection.

## `graphic.willow.Hit`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Hit.init`

What is under a point of the picture.

**Signature**

```froglet
Hit(mesh: Mesh, at: Vec3, far: Float)
```

**Example**

```froglet
Hit(mesh, position, 4.0);
```

**Failure behavior**

This packages an intersection supplied by the caller. It does not test the ray.

## `graphic.willow.Light`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Light.init`

A sun shines on everything the same way, from its place towards (0, 0, 0). A lamp shines around itself up to `reach`.
The first sun with a `shadow` makes some, that far around what the camera looks at: the smaller, the sharper.

**Signature**

```froglet
Light(isSun: Bool = true, color: Vec3? = null, strength: Float = 1.0, reach: Float = 10.0, at: Vec3? = null, shadow: Float = 0.0)
```

**Example**

```froglet
Light(strength: 0.8);
```

**Failure behavior**

Use a positive reach for a local light. A light outside the hierarchy cannot illuminate it.

## `graphic.willow.Mesh`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Mesh.init`

A form drawn with a material.

**Signature**

```froglet
Mesh(form: Form, material: Material? = null, at: Vec3? = null, turn: Vec3? = null, size: Vec3? = null)
```

**Example**

```froglet
Mesh(cube, surface);
```

**Failure behavior**

Check that the geometry supplies the channels needed by the material before drawing.

## `graphic.willow.Scene`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Scene.init`

Collect a hierarchy of objects into a frame for rendering and picking.

**Signature**

```froglet
Scene(maths: Maths? = null)
```

**Example**

```froglet
Scene();
```

**Failure behavior**

Use one maths implementation consistently across all transform buffers.

### `graphic.willow.Scene.frame`

Works out one frame of `width` by `height` pixels. What it gives is used again by the next call.

**Signature**

```froglet
fun frame(width: Int, height: Int): Frame
```

**Example**

```froglet
scene.frame(1280, 720);
```

**Failure behavior**

Use nonzero dimensions for projection and picking. A material or scene callback can propagate errors.

### `graphic.willow.Scene.isSeenAs`

Is the camera as it was when its matrix was worked out?

**Signature**

```froglet
fun isSeenAs(ratio: Float): Bool
```

**Example**

```froglet
scene.isSeenAs(16.0 / 9.0);
```

**Failure behavior**

A changed camera or aspect ratio requires a fresh view calculation.

### `graphic.willow.Scene.see`

The matrix of the camera, its eye, and the sides of what it sees.

**Signature**

```froglet
fun see(ratio: Float)
```

**Example**

```froglet
scene.see(16.0 / 9.0);
```

**Failure behavior**

A noninvertible view prevents picking. Keep camera position and look target distinct.

### `graphic.willow.Scene.sidesOf`

The six sides of what a camera sees, then its eye.

**Signature**

```froglet
fun sidesOf(m: Any, eye: Vec3): Any
```

**Example**

```froglet
scene.sidesOf(viewProjection, camera.at);
```

**Failure behavior**

Supply a matrix from the active maths implementation. Mixed list and native representations can fail to cast.

### `graphic.willow.Scene.walk`

Traverse visible descendants and update their world transforms, meshes and lights.

**Signature**

```froglet
fun walk(thing: Thing, parent: Any?)
```

**Example**

```froglet
scene.walk(scene.root, null);
```

**Failure behavior**

Hidden branches are skipped. The parent transform must belong to this scene's maths implementation.

### `graphic.willow.Scene.shade`

What the first sun that makes shadows sees: a square of the world, seen from far away.

**Signature**

```froglet
fun shade()
```

**Example**

```froglet
scene.shade();
```

**Failure behavior**

A frame with no eligible shadow source has no shadow pass.

### `graphic.willow.Scene.shine`

The camera of a sun at `from`, that looks towards the middle of the world and sees `shadow` around what the
camera looks at.

**Signature**

```froglet
fun shine(shade: Shade, from: Vec3, shadow: Float)
```

**Example**

```froglet
scene.shine(shadowPass, sunPosition, 12.0);
```

**Failure behavior**

Supply a positive shadow extent and a valid light transform. Degenerate projections cannot give usable depth.

### `graphic.willow.Scene.sunWithShadow`

Find the directional light used to prepare a shadow pass.

**Signature**

```froglet
fun sunWithShadow(): Light?
```

**Example**

```froglet
scene.sunWithShadow();
```

**Failure behavior**

Returns null when no eligible sun casts a shadow.

### `graphic.willow.Scene.light`

Hands the lights to every material, suns first, eight at most. The sun that makes shadows is the first.

**Signature**

```froglet
fun light()
```

**Example**

```froglet
scene.light();
```

**Failure behavior**

The frame uses a limited light list. Custom material lighting callbacks may fail.

### `graphic.willow.Scene.give`

Append one transformed light, scaled by its strength, to the current source list.

**Signature**

```froglet
fun give(light: Light)
```

**Example**

```froglet
scene.give(lamp);
```

**Failure behavior**

A ninth source is ignored. Calculate the light's world transform before adding it.

### `graphic.willow.Scene.draw`

Adds the draw of a mesh to the frame, unless the camera cannot see it.

**Signature**

```froglet
fun draw(mesh: Mesh)
```

**Example**

```froglet
scene.draw(mesh);
```

**Failure behavior**

Invisible or culled geometry can produce no draw. Prepare world transforms before collecting draws.

### `graphic.willow.Scene.sort`

Solid things first, grouped by program, nearest first; then the transparent ones, farthest first. Each draw
becomes one whole number that says all of that, and numbers sort without a call for each pair.

**Signature**

```froglet
fun sort(draws: List<Draw>)
```

**Example**

```froglet
scene.sort(frame.draws);
```

**Failure behavior**

The list is reordered in place. Copy it first if insertion order matters.

### `graphic.willow.Scene.programOf`

Find or assign a program index for draw ordering.

**Signature**

```froglet
fun programOf(draw: Draw): Int
```

**Example**

```froglet
scene.programOf(draw);
```

**Failure behavior**

The index belongs to the current program list. Do not persist it as a stable shader identifier.

### `graphic.willow.Scene.under`

The nearest mesh under a point of the last frame, in its pixels from the top left. The points a shader moves and
the places of instances are not known here: the form is taken as it is.

**Signature**

```froglet
fun under(x: Float, y: Float): Hit?
```

**Example**

```froglet
scene.under(320.0, 180.0);
```

**Failure behavior**

Returns null for a miss or unavailable view. Use coordinates relative to the most recent frame.

### `graphic.willow.Scene.through`

Transform a point and divide its projected coordinates by w.

**Signature**

```froglet
fun through(matrix: Any, x: Float, y: Float, z: Float): Vec3
```

**Example**

```froglet
scene.through(matrix, 0.0, 0.0, 1.0);
```

**Failure behavior**

The homogeneous divisor must be nonzero. Supply a valid 4 by 4 transform.

### `graphic.willow.Scene.meet`

Where the line from `a` to `b` first meets the form, from 0 to 1; `best` when it does not, or later.

**Signature**

```froglet
fun meet(form: Form, a: Vec3, b: Vec3, bothSides: Bool, best: Float): Float
```

**Example**

```froglet
scene.meet(form, nearPoint, farPoint, true, 1.0);
```

**Failure behavior**

Returns the previous best distance if no nearer intersection is found.

### `graphic.willow.Scene.pointsOf`

Count complete vertices in a CPU-readable channel.

**Signature**

```froglet
fun pointsOf(form: Form, channel: Channel): Int
```

**Example**

```froglet
scene.pointsOf(form, channel);
```

**Failure behavior**

Returns zero for storage other than a float list. The component count must be positive.

## `graphic.willow.Thing`

Module `graphic.willow` · `willow.flet`

### `graphic.willow.Thing.init`

Something with a place. What it holds moves with it.

**Signature**

```froglet
Thing(at: Vec3? = null, turn: Vec3? = null, size: Vec3? = null)
```

**Example**

```froglet
Thing();
```

**Failure behavior**

A new node is detached. Attach it to the scene and avoid cycles.

### `graphic.willow.Thing.add`

Puts `child` in this one, and takes it out of the one it was in.

**Signature**

```froglet
fun add(child: Thing)
```

**Example**

```froglet
group.add(mesh);
```

**Failure behavior**

A hierarchy cycle raises willow. Adding an already attached child changes its parent.

### `graphic.willow.Thing.isIn`

Is this one `other`, or somewhere in it?

**Signature**

```froglet
fun isIn(other: Thing): Bool
```

**Example**

```froglet
mesh.isIn(group);
```

**Failure behavior**

A node outside the requested ancestry gives false.

### `graphic.willow.Thing.leave`

Takes this one out of the one it is in.

**Signature**

```froglet
fun leave()
```

**Example**

```froglet
mesh.leave();
```

**Failure behavior**

A node without a parent needs no detachment.

## `graphic.willow.bytes`

Module `graphic.willow.bytes` · `willow/bytes.flet`

### `graphic.willow.bytes.floatAt`

The number of 32 bits at a place. What is infinite or no number at all is 0: it may not reach a matrix.

**Signature**

```froglet
fun floatAt(bytes: Bytes, at: Int): Float
```

**Example**

```froglet
floatAt(bytes, 16);
```

**Failure behavior**

Ensure four bytes are available at the requested offset before decoding.

## `graphic.willow.bytes.Bytes`

Module `graphic.willow.bytes` · `willow/bytes.flet`

### `graphic.willow.bytes.Bytes.init`

The bytes of a file. A host that has them in an array of its own extends it, and gives the numbers of a mesh
without a copy in Froglet.

**Signature**

```froglet
Bytes(list: List<Int>)
```

**Example**

```froglet
Bytes([71, 76, 66]);
```

**Failure behavior**

Keep values within byte range. Bounds failures occur when reading.

### `graphic.willow.bytes.Bytes.length`

Count bytes in the backing list.

**Signature**

```froglet
fun length(): Int
```

**Example**

```froglet
bytes.length();
```

**Failure behavior**

An empty buffer reports zero.

### `graphic.willow.bytes.Bytes.at`

Read one byte by zero-based offset.

**Signature**

```froglet
fun at(index: Int): Int
```

**Example**

```froglet
bytes.at(0);
```

**Failure behavior**

An index outside the byte list causes an indexed access error.

### `graphic.willow.bytes.Bytes.text`

Text in UTF-8.

**Signature**

```froglet
fun text(start: Int, length: Int): String
```

**Example**

```froglet
bytes.text(0, 12);
```

**Failure behavior**

Keep the slice inside the buffer. Malformed UTF-8 is handled by the host decoder.

### `graphic.willow.bytes.Bytes.floats`

`count` numbers of 32 bits, one after the other: a List<Float>, or the host's own array.

**Signature**

```froglet
fun floats(start: Int, count: Int): Any
```

**Example**

```froglet
bytes.floats(12, 3);
```

**Failure behavior**

Every float consumes four bytes. A truncated range can cause an indexed access error.

## `graphic.willow.draws.Draw`

Module `graphic.willow.draws` · `willow/draws.flet`

### `graphic.willow.draws.Draw.init`

One form drawn with one shader. It is used again for the next frame: read it, do not keep it.

**Signature**

```froglet
Draw(form: Form, shader: Shader, model: Any)
```

**Example**

```froglet
Draw(form, shader, maths.matrix());
```

**Failure behavior**

Use a model matrix compatible with the renderer and its maths backend.

## `graphic.willow.draws.Frame`

Module `graphic.willow.draws` · `willow/draws.flet`

### `graphic.willow.draws.Frame.init`

Camera, shading and draw submissions for one render pass.

**Signature**

```froglet
Frame(camera: Any, sun: Any)
```

**Example**

```froglet
Frame(maths.matrix(), maths.matrix());
```

**Failure behavior**

Pass separate matrices to avoid overwriting the camera when preparing the sun.

## `graphic.willow.draws.Shade`

Module `graphic.willow.draws` · `willow/draws.flet`

### `graphic.willow.draws.Shade.init`

What the first sun with a `shadow` sees: a host draws it before the rest, into a square picture of `side` pixels that
starts white, and gives that picture to the scene once (`Scene.map`).

**Signature**

```froglet
Shade(camera: Any)
```

**Example**

```froglet
Shade(maths.matrix());
```

**Failure behavior**

Prepare the shadow camera before using its map.

## `graphic.willow.form`

Module `graphic.willow.form` · `willow/form.flet`

### `graphic.willow.form.points`

`positions` holds three numbers for each point.

**Signature**

```froglet
fun points(positions: List<Float>): Form
```

**Example**

```froglet
points([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
```

**Failure behavior**

Supply complete xyz triples. Partial vertices cannot describe a full point.

### `graphic.willow.form.plane`

A flat square of `squares` by `squares`, seen from above. (0, 0) of its uv is the far left.

**Signature**

```froglet
fun plane(width: Float = 1.0, depth: Float = 1.0, squares: Int = 1): Form
```

**Example**

```froglet
plane(4.0, 2.0, 8);
```

**Failure behavior**

Use positive dimensions and at least one subdivision. More squares allocate more vertices.

### `graphic.willow.form.box`

A box with its middle at (0, 0, 0). Each face has the whole of the uv.

**Signature**

```froglet
fun box(width: Float = 1.0, height: Float = 1.0, depth: Float = 1.0): Form
```

**Example**

```froglet
box(1.0, 0.5, 2.0);
```

**Failure behavior**

Zero dimensions collapse faces. Use positive extents for an ordinary solid.

### `graphic.willow.form.ball`

A ball. `rings` is how many bands it has from top to bottom; there are twice as many around.

**Signature**

```froglet
fun ball(radius: Float = 0.5, rings: Int = 16): Form
```

**Example**

```froglet
ball(0.5, 16);
```

**Failure behavior**

Use a positive radius and enough rings for the desired resolution. Dense rings increase geometry allocation.

## `graphic.willow.form.Channel`

Module `graphic.willow.form` · `willow/form.flet`

### `graphic.willow.form.Channel.init`

Numbers for each point, or for each instance.

**Signature**

```froglet
Channel(name: String, numbers: Any, size: Int = 3, each: Int = 0)
```

**Example**

```froglet
Channel("position", positions, 3);
```

**Failure behavior**

A partial vertex or an attribute size incompatible with the shader can fail at upload or draw time.

## `graphic.willow.form.Form`

Module `graphic.willow.form` · `willow/form.flet`

### `graphic.willow.form.Form.init`

Describe vertex channels, optional indices and bounds for one shape.

**Signature**

```froglet
Form(channels: List<Channel>, indices: List<Int>? = null, center: Vec3? = null, radius: Float? = null)
```

**Example**

```froglet
Form([positions], [0, 1, 2]);
```

**Failure behavior**

The element indices must refer to complete vertices. Incorrect bounds can hide visible objects.

### `graphic.willow.form.Form.channel`

Look up the first attribute channel with the given name.

**Signature**

```froglet
fun channel(name: String): Channel?
```

**Example**

```froglet
form.channel("position");
```

**Failure behavior**

An unknown channel returns null.

### `graphic.willow.form.Form.changed`

Says that the numbers are no longer the same.

**Signature**

```froglet
fun changed()
```

**Example**

```froglet
form.changed();
```

**Failure behavior**

The call marks the mutation. It cannot repair inconsistent component sizes or invalid indices.

### `graphic.willow.form.Form.measure`

The ball around the points. The numbers of a host's array are not read: give `center` and `radius` with them.

**Signature**

```froglet
fun measure()
```

**Example**

```froglet
form.measure();
```

**Failure behavior**

Missing, empty or non-list position data cannot supply a measured CPU bound. Provide a radius when needed.

## `graphic.willow.glb`

Module `graphic.willow.glb` · `willow/glb.flet`

### `graphic.willow.glb.readGlb`

Decode a binary glTF asset into a scene hierarchy and its embedded images.

**Signature**

```froglet
fun readGlb(bytes: Bytes): Model
```

**Example**

```froglet
readGlb(bytes);
```

**Failure behavior**

Raises glb for a truncated or unsupported file, invalid geometry references, unsupported required extensions and limits such as the 256 MiB file bound.

## `graphic.willow.glb.Image`

Module `graphic.willow.glb` · `willow/glb.flet`

### `graphic.willow.glb.Image.init`

A picture held in the file, which the host decodes and gives to the paints that show it.

**Signature**

```froglet
Image(start: Int, length: Int, type: String)
```

**Example**

```froglet
Image(offset, byteCount, "image/png");
```

**Failure behavior**

Check the offset and length against the source before reading the image.

### `graphic.willow.glb.Image.show`

Supply the decoded texture to paints that reference this embedded image.

**Signature**

```froglet
fun show(texture: Texture?)
```

**Example**

```froglet
image.show(texture);
```

**Failure behavior**

A null texture can represent an unavailable image. The host owns texture decoding and lifetime.

## `graphic.willow.glb.Model`

Module `graphic.willow.glb` · `willow/glb.flet`

### `graphic.willow.glb.Model.init`

Scene hierarchy and embedded images decoded from a GLB.

**Signature**

```froglet
Model()
```

**Example**

```froglet
Model();
```

**Failure behavior**

A new hierarchy contains no loaded asset. Handle loading failures before attaching it.

## `graphic.willow.json`

Module `graphic.willow.json` · `willow/json.flet`

### `graphic.willow.json.readJson`

The value written in `length` bytes from `start`, or null when they are not one JSON value.

**Signature**

```froglet
fun readJson(bytes: Bytes, start: Int, length: Int): Json?
```

**Example**

```froglet
readJson(bytes, 0, bytes.length());
```

**Failure behavior**

Malformed, oversized or excessively deep input can yield null. Keep the requested byte range in bounds.

## `graphic.willow.json.Json`

Module `graphic.willow.json` · `willow/json.flet`

### `graphic.willow.json.Json.init`

A value of the text. What it is not, it says with nothing: 0, "", false, no items.

**Signature**

```froglet
Json()
```

**Example**

```froglet
Json();
```

**Failure behavior**

An empty value is not a parsed document. Check the value kind before accessing children.

### `graphic.willow.json.Json.get`

The member of an object: the last one of that name.

**Signature**

```froglet
fun get(name: String): Json?
```

**Example**

```froglet
root.get("nodes");
```

**Failure behavior**

A missing property returns null. Check the kind before using the result.

### `graphic.willow.json.Json.has`

Check whether a JSON property is available.

**Signature**

```froglet
fun has(name: String): Bool
```

**Example**

```froglet
root.has("meshes");
```

**Failure behavior**

An absent name yields false.

### `graphic.willow.json.Json.at`

Read a JSON array element by zero-based index.

**Signature**

```froglet
fun at(index: Int): Json?
```

**Example**

```froglet
nodes.at(0);
```

**Failure behavior**

An out-of-range element returns null. Check before accessing its fields.

## `graphic.willow.maths.Maths`

Module `graphic.willow.maths` · `willow/maths.flet`

### `graphic.willow.maths.Maths.init`

What the scene computes with, in plain Froglet. A host that has faster matrices extends it and gives it to the
Scene: the numbers are the same, only who computes them changes. A matrix is an `Any`: a List<Float> here, the
host's own array there.

**Signature**

```froglet
Maths()
```

**Example**

```froglet
Maths();
```

**Failure behavior**

This implementation uses lists. Use page maths when the renderer expects page arrays.

### `graphic.willow.maths.Maths.matrix`

A new matrix, that changes nothing.

**Signature**

```froglet
fun matrix(): Any
```

**Example**

```froglet
maths.matrix();
```

**Failure behavior**

The returned matrix belongs to this backend. Use matching accessors when working with other storage types.

### `graphic.willow.maths.Maths.get`

One number of a matrix, or of the numbers of a Channel.

**Signature**

```froglet
fun get(numbers: Any, index: Int): Float
```

**Example**

```froglet
maths.get(transform, 12);
```

**Failure behavior**

An invalid index or incompatible storage can fail at runtime.

### `graphic.willow.maths.Maths.numbers`

Numbers that do not change, as the host reads them best.

**Signature**

```froglet
fun numbers(values: List<Float>): Any
```

**Example**

```froglet
maths.numbers([1.0, 2.0, 3.0]);
```

**Failure behavior**

The base implementation retains the list. Later mutations can be visible to the caller.

### `graphic.willow.maths.Maths.reach`

How far the ball around (x, y, z) is from the eye once `matrix` has moved it, squared; -1 when it is out of
sight. `sight` is six sides (a x + b y + c z + d, positive inside), then the place of the eye.

**Signature**

```froglet
fun reach(matrix: Any, x: Float, y: Float, z: Float, radius: Float, sight: Any): Float
```

**Example**

```froglet
maths.reach(world, 0.0, 0.0, 0.0, 1.0, sight);
```

**Failure behavior**

A negative result indicates that the bounding sphere is outside the visible region.

### `graphic.willow.maths.Maths.fill`

Copy numeric values into an existing matrix buffer.

**Signature**

```froglet
fun fill(into: Any, values: List<Float>)
```

**Example**

```froglet
maths.fill(matrix, values);
```

**Failure behavior**

Supply a compatible destination and enough space for every value.

### `graphic.willow.maths.Maths.product`

`left` after `right`. `into` may be one of the two.

**Signature**

```froglet
fun product(into: Any, left: Any, right: Any)
```

**Example**

```froglet
maths.product(world, parent, local);
```

**Failure behavior**

Use complete 16-element matrices from the same maths implementation.

### `graphic.willow.maths.Maths.inverse`

The matrix that undoes `of`; false, and `into` as it was, when there is none.

**Signature**

```froglet
fun inverse(into: Any, of: Any): Bool
```

**Example**

```froglet
maths.inverse(back, world);
```

**Failure behavior**

A singular matrix returns false. Use the destination only on success.

### `graphic.willow.maths.Maths.place`

The size, then the turns around x, y and z in radians, then the place.

**Signature**

```froglet
fun place(into: Any, x: Float, y: Float, z: Float, turnX: Float, turnY: Float, turnZ: Float, sizeX: Float, sizeY: Float, sizeZ: Float)
```

**Example**

```froglet
maths.place(local, 1.0, 0.0, 2.0, 0.0, 0.5, 0.0, 1.0, 1.0, 1.0);
```

**Failure behavior**

Zero scale can produce a singular matrix. Check inverse before using it for picking.

## `graphic.willow.orbit.Orbit`

Module `graphic.willow.orbit` · `willow/orbit.flet`

### `graphic.willow.orbit.Orbit.init`

Rotate a camera around its target and constrain the zoom distance.

**Signature**

```froglet
Orbit(camera: Camera, least: Float = 0.0, most: Float = 0.0, lowest: Float = -1.5, highest: Float = 1.5)
```

**Example**

```froglet
Orbit(camera, 1.0, 20.0);
```

**Failure behavior**

Keep the minimum distance below the maximum and avoid the poles when setting angles.

### `graphic.willow.orbit.Orbit.turn`

`x` radians around, `y` up.

**Signature**

```froglet
fun turn(x: Float, y: Float)
```

**Example**

```froglet
orbit.turn(0.1, -0.05);
```

**Failure behavior**

Vertical movement is constrained by the configured angular limits.

### `graphic.willow.orbit.Orbit.nearer`

`by` times as near.

**Signature**

```froglet
fun nearer(by: Float)
```

**Example**

```froglet
orbit.nearer(0.9);
```

**Failure behavior**

Distance is constrained by the configured bounds. Supply a positive zoom factor.

### `graphic.willow.orbit.Orbit.put`

Apply the orbit angles and radius to the attached camera.

**Signature**

```froglet
fun put()
```

**Example**

```froglet
orbit.put();
```

**Failure behavior**

A zero distance puts the eye on its target. Choose a positive viewing distance.

## `graphic.willow.paint.Lights`

Module `graphic.willow.paint` · `willow/paint.flet`

### `graphic.willow.paint.Lights.init`

The lights that reach the frame, as a shader takes them: the first eight, suns first.

**Signature**

```froglet
Lights()
```

**Example**

```froglet
Lights();
```

**Failure behavior**

Configure light sources before expecting direct lighting.

## `graphic.willow.paint.Material`

Module `graphic.willow.paint` · `willow/paint.flet`

### `graphic.willow.paint.Material.init`

Any shader, and how it is put over what is already drawn. A shader of your own that wants the lights of the scene
uses the piece `Lit` and says here where they go:

**Signature**

```froglet
Material(shader: Shader, mix: Mix? = null, twoSided: Bool = false)
```

**Example**

```froglet
Material(shader, twoSided: true);
```

**Failure behavior**

Check the shader and geometry layout before drawing. Back faces remain visible with this option.

### `graphic.willow.paint.Material.lit`

Called once a frame, before the draws are given.

**Signature**

```froglet
fun lit(lights: Lights)
```

**Example**

```froglet
material.lit(lights);
```

**Failure behavior**

The base hook does nothing. Custom material implementations can propagate their own lighting errors.

## `graphic.willow.paint.Paint`

Module `graphic.willow.paint` · `willow/paint.flet`

### `graphic.willow.paint.Paint.init`

The material of a thing that has no shader of its own.

**Signature**

```froglet
Paint(color: Color? = null, roughness: Float = 0.6, metalness: Float = 0.0, glow: Color? = null, picture: Texture? = null, mix: Mix? = null, twoSided: Bool = false)
```

**Example**

```froglet
Paint(roughness: 0.4, metalness: 0.2);
```

**Failure behavior**

Keep material factors within the shader's expected range. Textures must be available to the renderer.

### `graphic.willow.paint.Paint.lit`

Update the paint shader for the current light and shadow state.

**Signature**

```froglet
override fun lit(lights: Lights)
```

**Example**

```froglet
paint.lit(lights);
```

**Failure behavior**

Supply current light data on every frame. Missing shadow data selects the unshadowed case.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
