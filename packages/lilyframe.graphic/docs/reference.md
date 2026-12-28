# lilyframe.graphic function reference

[Package guide](index.md) · [Setup](setup.md) · [Advanced tutorial](advanced.md)

Each call below is a fragment. Import the function or its owning type from the indicated module. Supply the named instances, callbacks and data from your application. Use `await` inside an async function. The [first example](index.md) and [advanced program](examples/advanced.fletx) include the imports and declarations for complete examples.

Some constructors and low-level methods accept host-owned resources or internal types. Prefer the public creation helpers when working outside the rendering backend.

## `lilyframe.graphic`

Module `lilyframe.graphic` · `graphic.flet`

### `lilyframe.graphic.openGl`

The WebGL2 of a canvas, or null when the browser has none.

**Signature**

```froglet
fun openGl(canvas: Element?, own: Bool = false, antialias: Bool = true): Graphic?
```

**Example**

```froglet
openGl(document.getElementById("screen"));
```

**Failure behavior**

Returns null when the canvas or a WebGL2 context is unavailable. Render a fallback view.

## `lilyframe.graphic.DrawTarget`

Module `lilyframe.graphic` · `graphic.flet`

### `lilyframe.graphic.DrawTarget.init`

A picture drawn into instead of the canvas. Its size follows the canvas, times `scale`. An effect reads it as its
picture as it is; a shader that takes it as a Texture reads a copy turned over, because WebGL draws the bottom row
first and an image has the top one first. The copy is made when it is read, once for each time it is drawn into.

**Signature**

```froglet
DrawTarget(card: Card, scale: Float, hasDepth: Bool, side: Int = 0)
```

**Example**

```froglet
DrawTarget(card, 0.5, true);
```

**Failure behavior**

Use a positive scale and dimensions supported by the device. Check framebuffer availability before drawing.

### `lilyframe.graphic.DrawTarget.make`

Allocate the target framebuffer and its optional depth attachment.

**Signature**

```froglet
override fun make()
```

**Example**

```froglet
target.make();
```

**Failure behavior**

Creating attachments requires a live graphics context and valid dimensions.

### `lilyframe.graphic.DrawTarget.free`

Release framebuffer resources owned by this render target.

**Signature**

```froglet
override fun free()
```

**Example**

```froglet
target.free();
```

**Failure behavior**

Detach the target from active drawing before releasing its buffers.

### `lilyframe.graphic.DrawTarget.asImage`

Get the color image for subsequent shader passes.

**Signature**

```froglet
override fun asImage(): Picture
```

**Example**

```froglet
target.asImage();
```

**Failure behavior**

Finish rendering into the target before sampling it in another pass.

### `lilyframe.graphic.DrawTarget.fit`

Size this target from the view dimensions and target settings.

**Signature**

```froglet
fun fit(width: Int, height: Int)
```

**Example**

```froglet
target.fit(1280, 720);
```

**Failure behavior**

Use valid surface dimensions. A resize may replace previous texture contents.

## `lilyframe.graphic.Geometry`

Module `lilyframe.graphic` · `graphic.flet`

### `lilyframe.graphic.Geometry.init`

Points and what each has. `position`, `normal` and `uv` are what every .dew shader knows; any other name is one a
shader declares.

**Signature**

```froglet
Geometry(card: Card)
```

**Example**

```froglet
Geometry(card);
```

**Failure behavior**

Build only with a live device. Fill attributes before drawing.

### `lilyframe.graphic.Geometry.floats`

`size` numbers for each point, or for each instance with `each: 1`. `data` is a List or a Float32Array.

**Signature**

```froglet
fun floats(name: String, data: Any, size: Int = 3, each: Int = 0)
```

**Example**

```froglet
geometry.floats("position", positions, 3);
```

**Failure behavior**

Use a component count matching the shader. Replacing a channel invalidates cached vertex layouts.

### `lilyframe.graphic.Geometry.update`

New numbers in place of some of those of `name`, from the number `start`.

**Signature**

```froglet
fun update(name: String, data: Any, start: Int = 0)
```

**Example**

```froglet
geometry.update("position", positions, 0);
```

**Failure behavior**

A missing attribute raises Graphic. Keep the changed range within the allocated data.

### `lilyframe.graphic.Geometry.indices`

The points to draw, by their numbers. `data` is a List, a Uint16Array or a Uint32Array.

**Signature**

```froglet
fun indices(data: Any)
```

**Example**

```froglet
geometry.indices(triangles);
```

**Failure behavior**

Use indices that refer to existing vertices and a supported index representation.

### `lilyframe.graphic.Geometry.makeOrder`

Create the element buffer for the geometry's current index order.

**Signature**

```froglet
fun makeOrder()
```

**Example**

```froglet
geometry.makeOrder();
```

**Failure behavior**

Prepare the order data before requesting an index upload and ensure the context is active.

### `lilyframe.graphic.Geometry.measure`

Recalculate the available draw count from the geometry buffers.

**Signature**

```froglet
fun measure()
```

**Example**

```froglet
geometry.measure();
```

**Failure behavior**

Inconsistent channel lengths can limit the usable vertex range. Match vertex counts before drawing.

### `lilyframe.graphic.Geometry.make`

Recreate GPU buffers from the retained geometry after a context change.

**Signature**

```froglet
override fun make()
```

**Example**

```froglet
geometry.make();
```

**Failure behavior**

Recreation needs a valid card and retained data. Release unused geometry instead of repeatedly rebuilding it.

### `lilyframe.graphic.Geometry.free`

Gives its memory on the card back. It is not drawn again after that.

**Signature**

```froglet
fun free()
```

**Example**

```froglet
geometry.free();
```

**Failure behavior**

Stop issuing draws that reference the released buffers.

### `lilyframe.graphic.Geometry.give`

Bind a cached vertex layout or assemble one for the compiled program.

**Signature**

```froglet
fun give(built: Built)
```

**Example**

```froglet
geometry.give(built);
```

**Failure behavior**

An attribute missing from the geometry can raise Graphic during binding.

### `lilyframe.graphic.Geometry.connect`

Connect a shader attribute to the corresponding vertex buffer.

**Signature**

```froglet
fun connect(attribute: Attribute, reader: String)
```

**Example**

```froglet
geometry.connect(attribute, "surface");
```

**Failure behavior**

Raises Graphic if the shader reads an unavailable attribute.

## `lilyframe.graphic.Graphic`

Module `lilyframe.graphic` · `graphic.flet`

### `lilyframe.graphic.Graphic.step`

Invoke the current frame callback with a time delta.

**Signature**

```froglet
var step: fun(Float): Void
```

**Example**

```froglet
gl.step(0.016);
```

**Failure behavior**

A user callback can throw. The normal frame loop invokes it on your behalf.

### `lilyframe.graphic.Graphic.init`

What draws in one canvas.

**Signature**

```froglet
Graphic(card: Card, canvas: Element, own: Bool)
```

**Example**

```froglet
Graphic(card, canvas, false);
```

**Failure behavior**

A missing canvas or unusable WebGL context prevents drawing. Keep the shared card alive.

### `lilyframe.graphic.Graphic.geometry`

Create geometry associated with this graphics card.

**Signature**

```froglet
fun geometry(): Geometry
```

**Example**

```froglet
gl.geometry();
```

**Failure behavior**

Create geometry on its owning context. Release it before disposing of the context.

### `lilyframe.graphic.Graphic.texture`

The image at `path`, clear until it has come.

**Signature**

```froglet
fun texture(path: String): Picture
```

**Example**

```froglet
gl.texture("/images/atlas.png");
```

**Failure behavior**

The picture can be returned before image loading completes. Provide an accessible asset URL.

### `lilyframe.graphic.Graphic.image`

What `source` shows now: an image, a canvas or a video of the page, or what `imageOf` gives.

**Signature**

```froglet
fun image(source: Any): Picture
```

**Example**

```froglet
gl.image(canvas);
```

**Failure behavior**

A foreign or incompatible image source can be rejected by the browser.

### `lilyframe.graphic.Graphic.pixels`

`width` x `height` pixels of four numbers from 0 to 255 each, the top row first.

**Signature**

```froglet
fun pixels(width: Int, height: Int, data: Uint8Array): Picture
```

**Example**

```froglet
gl.pixels(1, 1, rgba);
```

**Failure behavior**

Match the supplied dimensions and RGBA byte count.

### `lilyframe.graphic.Graphic.target`

A picture to draw into, whose size follows the canvas. With `side`, a square of that many pixels instead, that a
shader reads as it was drawn: the bottom row first, and no pixel mixed with its neighbour.

**Signature**

```froglet
fun target(scale: Float = 1.0, depth: Bool = true, side: Int = 0): DrawTarget
```

**Example**

```froglet
gl.target(0.5, true);
```

**Failure behavior**

Use positive target sizes within the device's framebuffer limits.

### `lilyframe.graphic.Graphic.prepare`

Compiles the shader ahead, and says whether it can draw already.

**Signature**

```froglet
fun prepare(shader: Shader): Bool
```

**Example**

```froglet
gl.prepare(shader);
```

**Failure behavior**

A false result indicates that a program is not ready. Shader setup can also raise Graphic.

### `lilyframe.graphic.Graphic.together`

Calls `draws`, in which nothing talks to the card but this class: what is set already is then not set again, and
many draws cost less. No call of `web` may stand in it.

**Signature**

```froglet
fun together(draws: fun(): Void)
```

**Example**

```froglet
gl.together(drawScene);
```

**Failure behavior**

An error raised by the callback is rethrown after the grouped draw.

### `lilyframe.graphic.Graphic.into`

The next draws go into `target`, or into the canvas for null.

**Signature**

```froglet
fun into(target: DrawTarget?)
```

**Example**

```froglet
gl.into(null);
```

**Failure behavior**

Use a target from this context. Passing null returns drawing to the canvas.

### `lilyframe.graphic.Graphic.clear`

Clear the selected drawing surface with an RGBA color.

**Signature**

```froglet
fun clear(red: Float, green: Float, blue: Float, alpha: Float = 1.0)
```

**Example**

```froglet
gl.clear(0.1, 0.2, 0.3, 1.0);
```

**Failure behavior**

The current target determines what gets cleared. Bind it before the clear.

### `lilyframe.graphic.Graphic.draw`

Draws the geometry with the shader, `instances` times in one call. False while the shader is compiled aside.
`depth`: what is behind what is already drawn stays hidden. `cull`: the backs are not drawn.

**Signature**

```froglet
fun draw(geometry: Geometry, shader: Shader, instances: Int = 1, blend: Blend? = null, depth: Bool = true, cull: Bool = false): Bool
```

**Example**

```froglet
gl.draw(geometry, shader);
```

**Failure behavior**

A lost context or pending program can return false. A multipass effect or missing attribute can raise Graphic.

### `lilyframe.graphic.Graphic.pass`

Draws an effect over the whole of where the draws go. `picture` is what it reads as the picture drawn before it.

**Signature**

```froglet
fun pass(effect: Shader, picture: Picture? = null, blend: Blend? = null): Bool
```

**Example**

```froglet
gl.pass(effect, target);
```

**Failure behavior**

A pass reading a prior image requires a picture. Missing input can raise Graphic. A program still compiling can return false.

### `lilyframe.graphic.Graphic.drawPass`

Execute a particular shader pass with explicit state and input.

**Signature**

```froglet
fun drawPass(geometry: Geometry, shader: Shader, program: Program, pass: Int, picture: Picture?, instances: Int, blend: Blend, depth: Bool, cull: Bool): Bool
```

**Example**

```froglet
gl.drawPass(geometry, shader, program, 0, null, 1, Blend.None, true, false);
```

**Failure behavior**

Returns false for a lost context or unfinished program. Missing required input or geometry attributes can raise Graphic.

### `lilyframe.graphic.Graphic.system`

The values every shader may read.

**Signature**

```froglet
fun system(built: Built)
```

**Example**

```froglet
gl.system(built);
```

**Failure behavior**

Requires a program compiled for this context. Configure view and model state first.

### `lilyframe.graphic.Graphic.readPixels`

The pixels of where the draws go, four numbers from 0 to 255 each. As WebGL has them: `y` counts from the bottom,
and so do the rows.

**Signature**

```froglet
fun readPixels(x: Int, y: Int, width: Int, height: Int): Uint8Array
```

**Example**

```froglet
gl.readPixels(0, 0, 1, 1);
```

**Failure behavior**

Use a valid rectangle in the current framebuffer. Readback can synchronize CPU and GPU.

### `lilyframe.graphic.Graphic.loop`

Calls `step` before each picture, with the seconds since the last one. It rests while the canvas is out of sight,
and draws one picture, not a movement, for who asks their system for less motion.

**Signature**

```froglet
fun loop(step: fun(Float): Void)
```

**Example**

```froglet
gl.loop(renderFrame);
```

**Failure behavior**

Callback errors propagate from frame execution. Stop the loop before releasing assets.

### `lilyframe.graphic.Graphic.still`

Calls `step` once, and again each time the picture has to be drawn anew: another size, an image that has come, a
shader the browser has compiled.

**Signature**

```froglet
fun still(step: fun(Float): Void)
```

**Example**

```froglet
gl.still(renderFrame);
```

**Failure behavior**

The frame needs a live context. A closed view cannot resume drawing.

### `lilyframe.graphic.Graphic.stop`

Stop continuous frame scheduling.

**Signature**

```froglet
fun stop()
```

**Example**

```froglet
gl.stop();
```

**Failure behavior**

Stopping does not release textures or buffers. Call close at final teardown.

### `lilyframe.graphic.Graphic.close`

Draws nothing any more. What it kept on the card stays there for the other canvases.

**Signature**

```froglet
fun close()
```

**Example**

```froglet
gl.close();
```

**Failure behavior**

Stop using this view's GPU resources after close.

### `lilyframe.graphic.Graphic.leave`

Handle a view leaving the active page and release its drawing state when appropriate.

**Signature**

```froglet
fun leave()
```

**Example**

```froglet
gl.leave();
```

**Failure behavior**

Visibility and closure can delay cleanup. Do not rely on it to present another frame.

### `lilyframe.graphic.Graphic.wake`

Schedule a frame when the renderer is active.

**Signature**

```froglet
fun wake()
```

**Example**

```froglet
gl.wake();
```

**Failure behavior**

A closed or already scheduled view does not need another pending frame.

### `lilyframe.graphic.Graphic.frame`

Advance the renderer from a browser animation timestamp.

**Signature**

```froglet
fun frame(time: Float)
```

**Example**

```froglet
gl.frame(time);
```

**Failure behavior**

Use the animation timestamp supplied by the page. Errors from the registered step can propagate.

## `lilyframe.graphic.Picture`

Module `lilyframe.graphic` · `graphic.flet`

### `lilyframe.graphic.Picture.init`

A picture on the card, that a shader takes as a Texture.

**Signature**

```froglet
Picture(card: Card, path: String)
```

**Example**

```froglet
Picture(card, "/assets/grid.png");
```

**Failure behavior**

The asset can fail to load later. Keep the device alive while preparing textures.

### `lilyframe.graphic.Picture.make`

Recreate the texture and restore its current source.

**Signature**

```froglet
fun make()
```

**Example**

```froglet
picture.make();
```

**Failure behavior**

A live context is required. Image-backed content can still be loading when the texture is created.

### `lilyframe.graphic.Picture.asImage`

This picture with its top row first.

**Signature**

```froglet
fun asImage(): Picture
```

**Example**

```froglet
picture.asImage();
```

**Failure behavior**

This returns the same image object. It does not duplicate its storage.

### `lilyframe.graphic.Picture.free`

Gives its memory on the card back. It is not read again after that.

**Signature**

```froglet
fun free()
```

**Example**

```froglet
picture.free();
```

**Failure behavior**

Do not use the released GPU texture in later passes.

### `lilyframe.graphic.Picture.load`

Start loading the configured image path for this texture.

**Signature**

```froglet
fun load()
```

**Example**

```froglet
picture.load();
```

**Failure behavior**

Image loading is asynchronous. A missing asset cannot supply a ready texture.

### `lilyframe.graphic.Picture.show`

The image, canvas or video `source` is now: call it again when what it shows has changed.

**Signature**

```froglet
fun show(source: Any)
```

**Example**

```froglet
picture.show(image);
```

**Failure behavior**

The source must be a supported image with access allowed by the browser.

### `lilyframe.graphic.Picture.pixels`

`width` x `height` pixels of four numbers from 0 to 255 each, the top row first.

**Signature**

```froglet
fun pixels(width: Int, height: Int, data: Uint8Array)
```

**Example**

```froglet
picture.pixels(1, 1, rgba);
```

**Failure behavior**

Match the dimensions to the byte buffer and use a live WebGL context.

### `lilyframe.graphic.Picture.setUp`

Apply the configured wrap and filtering parameters to the bound texture.

**Signature**

```froglet
fun setUp(small: Bool)
```

**Example**

```froglet
picture.setUp(false);
```

**Failure behavior**

Use filtering and wrapping options supported by the active texture format.

[Advanced tutorial](advanced.md) · [Return to the guide](index.md)
