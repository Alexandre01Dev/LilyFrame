# Shaders and 3D in Froglet

**Status, 23 December 2026.** DEW is in Froglet's main branch, and the packages are in this one. Nothing is published
on a registry. What each part can and cannot do, with its proof: [shaders-today.md](shaders-today.md).

| Part | State |
|---|---|
| DEW, `graphic.shader`, `frog dew` | written and tested |
| `lilyframe.graphic` | written and tested in a web build and in our browser |
| `graphic.willow`, `lilyframe.willow` | written and tested in a web build; the frog scene also as a `.flet` page of our browser |
| `.flet` pages in our browser | written here and in the browser's repository |
| `graphic.angle`, `lilyframe.webgl`, `engine.shader` | written and tested on macOS; `engine.shader` on OpenGL, Metal and Vulkan |
| Slang | out: written, and compiled by Slang's own compiler. In: a function of a Slang file is called like one of DEW, pictures compared with the engine |
| Direct3D 12 | the HLSL is compiled by Direct3D's own compiler, never drawn: there is no Windows here |
| Native windows, Direct3D 11, `compute` stages, WebAssembly | not started |

Each package has its own guide, in its `README.md`: what it is for, how to add it, and one complete example, which
`scripts/check-packages.mjs` builds and runs.

You write shaders in **DEW** (Declarative Effects Weaver), in `.dew` files. A shader is made of smaller shaders, as a
component is made of components, as many levels deep as you like. The compiler merges them into one program.

One `.dew` file gives the same picture on WebGL2, OpenGL, Vulkan and Metal, and is made to do so on Direct3D 12, where
it was never drawn. You write nothing per backend.
DEW knows no page, no tag and no engine: a site, an app and a game use the same files.

## The parts, from the easiest to the freest

| Part | What it is | Needs |
|---|---|---|
| `lilyframe.willow` | **Willow**: a 3D scene written as tags, for sites and apps | `lilyframe.graphic` |
| `lilyframe.graphic` | WebGL2 with helpers, and the whole raw API under it | `graphic.shader` |
| `engine.shader` | the same shaders in FrogEngine, for games | `graphic.shader` |
| `graphic.shader` | the value `Shader`: the program for each target and its description | nothing |
| DEW | the language, compiled by `frog` as `.moss` is | nothing |

You can leave a part at any point. A scene hands out its `gl`, a mesh takes any `Shader`, and a `Shader` can come from
DEW or from GLSL you wrote yourself.

## DEW by example

### A small piece

```
// noise.dew
/// A soft noise, from 0 to 1.
export shader Noise(p: Vec2, scale: Float = 8.0): Float {
    const q = p * scale
    const i = floor(q)
    const f = fract(q)
    const u = f * f * (3.0 - 2.0 * f)
    const top = mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x)
    const bottom = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x)
    return mix(top, bottom, u.y)
}

fun hash(p: Vec2): Float {
    var q = fract(vec3(p.x, p.y, p.x) * 0.1031)
    q += dot(q, q.yzx + 33.33)
    return fract((q.x + q.y) * q.z)
}
```

A shader with a result type (`: Float`) gives a value, and is used inside an expression. `fun` is the same thing for a
small helper. No `;` is needed. This hash uses no sine: the sine of a large number differs from one card to another.

### Pieces made of pieces, and slots

```
// sea.dew
import noise.{Noise}

export shader Waves(time: Float, strength: Float = 0.1) {
    vary height: Float                                   // from the vertices to the pixels, private to this piece
    vertex {
        height = sin(position.x * 4.0 + time) * strength
        position.y += height
    }
    pixel { color = mix(color, white, clamp(height * 2.0, 0.0, 1.0)) }
}

export shader Foam(time: Float) {
    pixel {
        const n = Noise(uv + vec2(time * 0.02, 0.0), scale: 40.0)
        color = mix(color, white, smoothstep(0.75, 0.9, n))
    }
}

export shader Ocean(time: Float) {
    pixel { color = mix(#3af, #024, uv.y) }              // own code
    Waves(time: time, strength: 0.08)                    // then other pieces, in order
    Foam(time: time)
}

/// Two looks, and how much of the second.
export shader Mask(amount: Float, below: shader, above: shader) {
    vertex { position = mix(below.position, above.position, amount) }
    pixel { color = mix(below.color, above.color, amount) }
}
```

`below: shader` is a **slot**: a piece given as a parameter. It runs on its own copy of the surface.

### One global shader over all of them

```
// world.dew
import noise.{Noise}
import sea.{Ocean, Mask}
import land.{Terrain, Light, Fog}

export shader World(time: Float, level: Float = 0.45, haze: Color = #c8d4e0) {
    const relief = Noise(uv, scale: 5.0)
    Mask(amount: smoothstep(level, level + 0.04, relief)) {
        below { Ocean(time: time) }
        above { Terrain(relief: relief) }
    }
    Light(from: vec3(0.4, 0.8, 0.3))
    Fog(tint: haze, density: 0.35)
}
```

This is the first complete example: World > Terrain, Ocean > Waves, Foam > Noise, then Light and Fog. Its program is
measured against the same picture written by hand in GLSL (see Tests).

A use of a piece may also say `opacity: 0.5`, `blend: multiply` (`normal`, `add`, `multiply`, `screen`) and
`mask: Noise(uv)`: how much of what the piece does to the pixel is kept, and how.

### An effect

A piece colours one point and never sees its neighbours. A blur does: it reads the finished picture. That is another
word, `effect`, and it runs as a pass after.

```
// blur.dew
export effect Blur(radius: Float = 2.0) {
    pixel {
        var sum = picture(uv)
        for i in 1..5 {
            const step = vec2(Float(i) * radius, 0.0) / size
            sum += picture(uv + step) + picture(uv - step)
        }
        color = sum / 9.0
    }
}
```

Effects are made of effects too. Those that read only their own pixel are merged into the pass before them.

## DEW in short

**A file** holds `import file.{Name}`, `shader`, `effect`, `fun`, `struct`, `const NAME = value`, and `glsl { ... }`.
`export` works as in Froglet, between files and packages.

**A shader** holds, in any order: `vary name: Type`, `attribute name: Type`, `texture name = "file.png"`,
`const name = value`, `vertex { }`, `pixel { }`, uses of other pieces, and `if` or `for` around uses.

| Shared value | Vertex | Pixel | Meaning |
|---|---|---|---|
| `position: Vec3` | read, write | | in the object's own space; the camera is applied after every piece |
| `normal: Vec3` | read, write | read, write | |
| `uv: Vec2` | read, write | read, write | (0, 0) at the top left, as in CSS |
| `color: Color`, `alpha: Float` | | read, write | `alpha` is the fourth part of `color` |
| `roughness`, `metalness: Float`, `glow: Color` | | read, write | read by the scene's lights |
| `world`, `view: Vec3` | | read | the point in the world, the direction to the eye |
| `size`, `pixelAt: Vec2` | `size` | read | the picture's size, and this pixel from the top left |
| `front: Bool` | | read | is this the front face? |
| `instance`, `vertexNumber: Int` | read | | which instance, which vertex |
| `pointSize: Float` | write | | for points, in pixels |

There is no hidden time: a piece that moves takes `time: Float`. The scene and moss fill a parameter of that name.

**Types**: `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Vec4`, `Color`, `Mat3`, `Mat4`, `Texture`, a `struct`, a fixed array
(`Float[5]`), and `shader` for a slot. An `Int` becomes a `Float` where one is needed. Vectors have `+ - * /` and parts
(`p.xy`, `c.rgb`).

```
struct Ray { origin: Vec3, direction: Vec3 }
const WEIGHTS: Float[3] = [0.25, 0.5, 0.25]
```

**Statements**: `const`, `var` (or `Float x = ...`), `=`, `+=` and the like, `if`/`else`, `for i in a..b`, `break`,
`continue`, `return`, `discard`, and `on` (below). A `for` needs an end the compiler can see: `0..8`, or `0..min(n, 8)`.
No `while`, no recursion.

**Functions**, without a prefix: `sin cos tan asin acos atan pow exp log sqrt abs sign floor ceil round fract mod min
max clamp mix step smoothstep length distance dot cross normalize reflect transpose inverse determinant`,
`texture textureLod texelFetch textureSize`, `vec2 vec3 vec4 mat3 mat4 rgb rgba`, `dFdx dFdy fwidth` (pixel only),
`picture(uv)` (effect only). Constants: `PI`, `white`, `black`, `transparent`.

**Arguments** are named or in order, with defaults. An argument is computed where the piece is used, so it may read
`uv` or `color`: it does not have to be a value from the program. A default is a constant.

**Words kept for later**: `compute`, `storage`, `workgroup`, `geometry`, `tessellation`, `switch`, `while`. A file cannot
use them as names, so a `compute { }` stage can be added for the native targets without breaking any file.

## Targets

| Target | What it is given | How | Today |
|---|---|---|---|
| WebGL2 | GLSL ES 3.00 | written by DEW | yes |
| OpenGL | GLSL 330 | written by DEW | yes |
| Vulkan | SPIR-V | written by DEW | yes |
| Metal | MSL | the same SPIR-V through the engine's `shader_cross` | yes |
| Direct3D 12 | HLSL | the same SPIR-V through the engine's `shader_cross` | text only: no Windows here |
| Direct3D 11 | HLSL, shader model 5.0 | needs a change in the engine | **not possible today** |

The compiler first merges the pieces into one typed program. The GLSL writer, the SPIR-V writer and the Froglet
version used by tests all start from that one program, so they cannot drift apart.

**SPIR-V.** `frog` writes it itself, so there is nothing to install. `glslc` is used in the tests only, as the
reference.

### What differs between targets, and who takes care of it

| Difference | Who | What happens |
|---|---|---|
| Up direction | compiler | `uv` and `pixelAt` start at the top left everywhere, and `picture(uv)` too |
| Rows of an image file | binding | first row first, as in the file |
| Clip depth, -1..1 or 0..1 | binding | DEW writes -1..1. The engine already converts it on Vulkan, Metal and Direct3D |
| Matrices | compiler | by column, `matrix * vector`, on every target |
| Places in a block, `Vec3` first | compiler | std140 places, written in the program and in the description |
| Texture and sampler numbers, separate samplers | compiler and engine | one number per texture; `shader_cross` splits them |
| Precision | compiler | 32 bits everywhere (`highp` on the web) |
| sRGB | binding | a colour is the number you write; no picture or image is marked sRGB |
| Transparency | compiler | colours leave multiplied by alpha on the web, not in the engine, as each expects |
| `texture` and derivatives under an `if` that depends on the pixel | compiler | `texture` reads the full-size image and warns; `dFdx`, `dFdy`, `fwidth` are an error |
| Direction of `dFdy` | compiler | upward everywhere, as in OpenGL |
| Reading an array outside its ends | compiler | the index is kept inside |
| `pow`, `sqrt`, `log` of a negative number, `normalize` of zero | compiler | a fixed result: 0 (`log`: a very low number) |
| `round` of a half, `%` of a negative `Int` | compiler | up; the sign of the left side, as in Froglet |
| Varyings and textures never set | compiler | zero; a missing texture is white |
| `instance` | binding | counted from 0 |
| `pointSize` | nobody | Direct3D has no such thing: a warning, and `on pointSize` |

### Exceptions

They should be rare, but they must be easy. `on` works inside a stage or a `fun`:

```
pixel {
    on metal { color.rgb *= 0.98 } else { color.rgb *= 1.0 }
}
vertex {
    on pointSize { pointSize = 4.0 }                     // what the target can do, better than its name
}
```

Names: `web`, `opengl`, `vulkan`, `metal`, `d3d11`, `d3d12`. Abilities: `pointSize` now; `halfFloat`, `compute` and
`storage` join when DEW has words that need them. **Every branch is checked on every build**, whatever the machine.

`frog dew --targets world.dew` says which targets are fine, and lists every exception and every `glsl` block with its
file and line, so they stay in sight.

**An exception for one engine** is not written in a piece. It is written once for all shaders, in a `.dew` file of the
engine's binding or of the game:

```
// rules.dew
engine frog {
    attribute normal at 3          // position, normal and uv are at 0, 1 and 2 by default
    parameters at 1                // the binding of the block of parameters, 0 by default
    textures from 4                // the binding of the first texture, 1 by default
    alpha = straight               // colors leave multiplied by their alpha by default
}
```

The project names the file, then the engine: `dew { engine = rules.frog }`. A piece stays free of any engine, and a page
has none. FrogEngine needs no rule today: what DEW does by default is right for it. Reading the engine's own blocks
(its camera, its frame) is left out at first: `EngineShader` is given the camera instead.

### GLSL, when DEW has no word

```
shader Grain(strength: Float) {
    pixel glsl(color) {
        float n = fract(sin(dot(uv, vec2(12.9898, 78.233))) * 43758.5453);
        color.rgb += (n - 0.5) * strength;
    }
}
```

`glsl(color)` says what the block changes, so the piece still merges with others. Its parameters are read by their own
names. On WebGL2 and OpenGL the text is used as it is. Vulkan, Metal and Direct3D need SPIR-V, which DEW cannot make from
GLSL: there it is an error that names the block, its file and line, and the DEW word to use instead when there is one. An ordinary shader should never need it: that is why DEW has its own word for the list below.

## Can DEW do everything GLSL does?

With DEW's own words alone: no. With `glsl` blocks and whole GLSL programs: yes, everything the target has.

| GLSL feature | In DEW 1 |
|---|---|
| Numbers, vectors, 3x3 and 4x4 matrices, operators, swizzles, structs, fixed arrays | own words |
| Vertex and pixel stages, uniforms, attributes, varyings | own words |
| 2D textures, `textureLod`, `texelFetch`, `textureSize`, `dFdx`, `dFdy`, `fwidth`, `inverse` | own words |
| `if`, bounded `for`, functions, `discard`, front face, instance and vertex numbers, point size | own words |
| Reading the finished picture, several passes | own words (`effect`) |
| `switch`, `while`, `out` parameters, macros | `glsl` block |
| Unsigned and integer vectors, bit operations, 2x2 matrices, packing, `gl_FragDepth` | `glsl` block |
| Cube, 3D, layered, shadow and integer textures | whole program; own words later |
| Several outputs, `flat` varyings, uniform blocks, transform feedback | whole program; own words later |
| Compute stage, storage buffers, images | later, native targets only. Impossible in WebGL2 |
| Geometry and tessellation stages | later, native targets only. Impossible in WebGL2 |
| Bindless textures, ray queries, 64-bit numbers | whole program, native only. Impossible in WebGL2 |

"Whole program" is `shaderFromGlsl`: it gives the same `Shader`, but it does not merge with other pieces.

## How pieces merge

1. Each piece is checked once, on its own, with its types.
2. A piece used twice becomes one function per stage, which takes the surface, its arguments and its private varyings.
   A piece used once is written where it is used, in a scope of its own: with one function per piece, World took 11%
   longer to compile and link than with the same code in place. Names cannot clash either way.
3. All vertex stages run in order, then all pixel stages.
4. A piece with slots is written once per use, with its slots inside.
5. Only the parameters of the shader you build from Froglet are uniforms. Everything else is passed down. An argument
   that is a constant stays a constant, and the driver folds it.
6. An `if` whose condition is known at build time is removed. A `for` around pieces is unrolled (64 turns at most).

Changing a value sets a uniform: nothing is compiled again.

**The GLSL is readable.** Names are kept, and each part has a comment with its piece, file and line.
`frog dew world.dew World` prints it, `--target opengl` prints another target's, `-o folder` writes the files. You can
check it, debug it, or leave DEW with it.

## What Froglet sees

`import world.{World};` gives a class. Its parameters are typed, so a wrong name or type is a compile error.

```froglet
const world = World(time: 0.0, level: 0.5);
world.time = 1.5;                        // no allocation, no new program
```

Every such class is a `graphic.shader.Shader`:

| Member | Gives |
|---|---|
| `program()` | the texts and the description, the same object each time: the key of an engine's cache |
| `write(to: UniformWriter)` | the current values, one typed call per uniform, no allocation |

`Program` holds `vertex(target)` and `pixel(target)`, `uniforms` (name, type, default, place), `textures`, `attributes`,
`varyings`, `passes` for an effect, and `spirv` when there is one.

From GLSL: `shaderFromGlsl(vertex: text, pixel: text)` and `shaderFromSpirv(glsl, vertexWords, pixelWords)` give the
same `Shader`; the description is read from the text. An engine cannot tell where a shader came from.

**Outside a graphics card.** An exported `fun`, or a shader that gives a value, is also an ordinary Froglet function
(`Noise(vec2(0.2, 0.4))`), with the same result within float precision. That is how it is tested. One that reads a
texture or holds a `glsl` block is not. Whole pieces do not run on the processor in the first version.

## Errors

They are shown on the `.dew` text, with the chain of uses when the place is inside another piece (`World > Ocean >
Foam`).

| Code | Example |
|---|---|
| FLET1380 | Expected '}' to end pixel. |
| FLET1381 | 'heigth' is not a name here. Did you mean 'height'? |
| FLET1382 | A Vec3 and a Vec2 cannot be added. |
| FLET1383 | Waves has no parameter 'strenght' (time, strength). |
| FLET1384 | 'color' exists in the pixel stage only. |
| FLET1385 | This loop has no end the compiler can see: write 0..min(n, 8). |
| FLET1386 | Ocean uses itself: Ocean > Foam > Ocean. |
| FLET1387 | picture() reads the finished picture: write 'effect', not 'shader'. |
| FLET1388 | Too many textures: 18 of 16. Terrain has 9, Ocean 6, Foam 3. |
| FLET1389 | (warning) Mask does not use above.position: the movement of Waves is lost. |

Budgets, the least every WebGL2 browser has: 16 textures, 15 varyings of 4 numbers, 224 uniforms of 4 numbers. Also
32 levels of pieces, 1,024 uses and 65,536 loop turns.

They are the limits of the targets the project lists: `dew { targets = [vulkan, metal, d3d12] }` in project.pad gives a
game more room. Without that line every target counts, so the web's limits do. `frog dew --targets` always says which
targets a file would fail on.

## Your own renderer: `lilyframe.graphic`

20,000 particles drawn in one call into a texture, then blurred onto the canvas. No scene, no tag.

```froglet
include std.dom;
include lilyframe.graphic;
import std.webgl.{Float32Array};
import spark.{Spark};                    // a .dew shader with 'attribute place: Vec2'
import blur.{Blur};

export fun start() {
    const gl: Graphic? = openGl(document.getElementById("screen"));
    if (gl == null) { return; }          // no WebGL2: the page's own fallback stays
    const places = Float32Array(40000);
    for (i in 0..40000) { places.set(i, random(i)); }
    const quad = gl.geometry();
    quad.floats("position", [-0.01, -0.01, 0.01, -0.01, 0.01, 0.01, -0.01, 0.01], size: 2);
    quad.floats("place", places, size: 2, each: 1);            // one per instance
    quad.indices([0, 1, 2, 0, 2, 3]);
    const target = gl.target(scale: 0.5);                      // a framebuffer that follows the canvas
    const spark = Spark(time: 0.0);
    const blur = Blur(radius: 3.0);
    gl.loop(fun(dt: Float) {
        spark.time += dt;
        gl.into(target);
        gl.clear(0.0, 0.0, 0.0, 1.0);
        gl.draw(quad, spark, instances: 20000, blend: Blend.Add);
        gl.into(null);
        gl.pass(blur, picture: target);
    });
}
```

| | |
|---|---|
| Raw | `std.webgl`, in `frog`: the whole WebGL2 API under its web names, typed, plus typed arrays. `gl.web` is that context |
| Programs | `gl.prepare(shader)`, compiled ahead without stopping a frame where the browser can |
| Geometry | `gl.geometry()`: `floats(name, data, size, each)`, `indices`, `update` |
| Textures | `gl.texture(address)`, `gl.image(element)`, `gl.pixels(...)`, `gl.target(...)` with depth. A texture that was given nothing is white |
| Memory | `free()` on a geometry, a picture or a target. A canvas that left the page is not kept |
| Drawing | `draw`, `pass`, `into`, `clear`, `readPixels` |
| Time and size | `loop` (stops when hidden, off screen, or when less motion is asked), size and pixel density followed |
| Maths | 4x4 matrices computed in place in a `Float32Array` |

One page keeps one WebGL context for all its canvases: each gets its picture copied. `own: true` gives a canvas a
context of its own. When the context is lost, all the canvases of the page come back together.

What a frame costs, copy and graphics card included (canvases of 640 by 480 on a 2x screen, middle of the frames, one
Mac, one browser):

| Canvases | One context, copied | A context each |
|---|---|---|
| 1 | 0.63 ms | 0.36 ms |
| 4 | 1.78 ms | 0.78 ms |
| 12 | 6.05 ms | 2.44 ms |

A context each is cheaper for every frame. One context stays the rule all the same: a browser closes the oldest contexts
of a page that opens too many, and programs, buffers and pictures would be made again for each canvas. A page with one
large canvas that never stops moving should ask for `own: true`.

## A scene: Willow, `lilyframe.willow`

```froglet
const cold = Paint(color: Color(0.78, 0.8, 0.83), metalness: 0.9);
const hot = Paint(color: Color(1.0, 0.48, 0.24), metalness: 0.9);

fun metal(isHot: Bool): Paint {
    return if (isHot) hot else cold;
}

export fun Product(): Node {
    state angle = 0.0;
    state hovered = false;
    return <Scene className="showcase" onFrame={fun(dt: Float) { angle += dt; }}>
        <Camera at={[0.0, 1.5, 4.0]} look={[0.0, 0.0, 0.0]}/>
        <Light kind="sun" at={[3.0, 5.0, 2.0]}/>
        <Box size={1.0} turn={[0.0, angle, 0.0]} material={metal(hovered)} onHover={fun(over: Bool) { hovered = over; }}/>
        <Plane size={8.0} shader={ocean}/>
        <Model src="shoe.glb" at={[2.0, 0.0, 0.0]}/>
    </Scene>;
}
```

A tag whose value follows a state is made again when that state changes: that tag only, and its buffers, textures and
programs are kept. For what moves at every picture there is a way that makes nothing again: `<Group thing={arm}>` takes a
`Thing` of yours, and `onFrame` changes it (`arm.turn.y += dt`).

Tags: `Scene`, `Camera`, `Light`, `Group`, `Box`, `Sphere`, `Plane`, `Mesh` (any geometry), `Model` (.glb), `Points`,
`Effect`. `fallback` is what shows without WebGL.

Events: `onHover={fun(over: Bool) { ... }}`, `onClick={fun(hit: Hit) { ... }}` and
`onDrag={fun(x: Float, y: Float) { ... }}`. `onDraw={fun(gl: Graphic) { ... }}` lets your own drawing join the frame. Write
the types as they are here: a `.flet` page holds a function to its exact type.

**Two packages.** `graphic.willow` is the scene: things, camera, lights, meshes, materials, what is out of view, what is
under the pointer, and the .glb reader. It knows no page, no tag, no WebGL, no engine, no file and no network.
`lilyframe.willow` is the page side: the tags, the canvas, pointer events, fetching a .glb, and drawing. A tag is a
function that gives a page node, so a game cannot use tags, and it can use everything under them.

- The core ends each frame in an ordered list of draws. It is plain data, and its format is the next section, so that a
  game can draw it later without a change in the core.
- Matrix products are plain Froglet. A host may give faster ones (the page runtime does). A test holds both ways to the
  same numbers.
- What a frame costs before the card, measured in the page runtime on this Mac: 0.4 ms for 10 boxes, 0.7 ms for 100,
  6.4 ms for 1,000. With matrices in Froglet alone: 0.9, 4.0 and 34 ms. Use `Points`, or one `Mesh` with instances, for
  large numbers.

**moss stays as it is.** A look with variants is the plain function `metal` above: it gives a `Paint`, and both paints
are made once. Possible later, and only if you want it: `material metal { ... variant hot { ... } }` and
`background: shader(sea.Ocean)` in a `.moss` file. That is the same change in two compilers that are kept in step.

## The list of draws: what `graphic.willow` gives

`scene.frame(width, height)` works out one frame and returns it as plain data. A host reads it and draws it, and needs
nothing else from the scene. `lilyframe.willow` is one host. A game can be another.

**`Frame`**

| Field | Type | Meaning |
|---|---|---|
| `width`, `height` | `Int` | the picture, in pixels, as given |
| `camera` | matrix | from the world to the picture, with depth from -1 to 1 |
| `eye` | `Vec3` | where the camera is, in the world |
| `draws` | `List<Draw>` | in the order they must be drawn |
| `shade` | `Shade` | what to draw first, for the shadows of a sun |

**`Shade`**, for the first sun whose `shadow` is more than 0

| Field | Type | Meaning |
|---|---|---|
| `isOn` | `Bool` | false: nothing to draw, and nothing below means anything |
| `side` | `Int` | how many pixels wide and high its picture is |
| `camera` | matrix | from the world to that picture |
| `draws` | `List<Draw>` | what makes a shadow |
| `sides` | `List<Vec4>` | three: a place of the world gives its x, its y and its depth in the picture, from 0 to 1 |
| `grain` | `Float` | how large one of its pixels is in the world |

The host makes a square picture of 8-bit colors with a depth, gives it to the scene once (`scene.map`), and draws
`shade.draws` into it before the rest, over white, when `isOn`. Without a `map` the scene has no shadow and `isOn` stays
false. The depth is written in the three colors, so every target can read it.

**`Draw`**

| Field | Type | Meaning |
|---|---|---|
| `form` | `Form` | the points; the same object as long as the thing keeps its form |
| `shader` | `Shader` | of `graphic.shader`, its values already set for this frame, lights included |
| `model` | matrix | from the thing to the world |
| `instances` | `Int` | 1, or how many times the form is drawn |
| `mix` | `Mix` | `Solid`, `Over` (transparent) or `Add` |
| `writesDepth` | `Bool` | false for what is transparent. Depth is always tested |
| `twoSided` | `Bool` | false: the back of a triangle is not drawn. Its front turns counterclockwise |

**`Form`**

| Field | Type | Meaning |
|---|---|---|
| `channels` | `List<Channel>` | `name` (`position`, `normal`, `uv` or an attribute of the shader), `numbers`, `size` (1 to 4), `each` (0: one per point, 1: one per instance) |
| `indices` | `List<Int>` | three per triangle; empty: the points in order |
| `isPoints` | `Bool` | true: each point is a square, whose width the shader says, and not a corner of a triangle |
| `version` | `Int` | goes up when the numbers change. A host keeps its buffers until then |
| `center`, `radius` | `Vec3`, `Float` | a ball around it, for what is out of view |

**A matrix** is 16 numbers, column after column. It is a `List<Float>`, or the array of the host when the host gives its
own `Maths`: on a page, a `Float32Array`. So are the `numbers` of a channel read from a .glb file.

**What a host does for each draw, in order:** take the program of `shader.passes()`; put `camera`, `model` and `eye` at
the places the program names `dewCamera`, `dewModel` and `dewEye`; call `shader.write(...)`; bind the channels by name;
set `mix`, depth and `twoSided`; draw.

**The order of the list.** First what is solid: grouped by program, then nearest first. Then what is transparent:
farthest first, by the middle of each thing. What the camera cannot see is not in the list.

**What stays the same between two frames.** The `Frame`, its `Draw`s and their matrices are used again: a host reads
them before it asks for the next frame, and keeps none.

| File of `graphic.willow` | Public names |
|---|---|
| `willow.flet` | `Scene` (`root`, `camera`, `ambient`, `map`, `frame`, `under`), `Thing`, `Mesh`, `Light`, `Camera`, `Hit` |
| `willow/orbit.flet` | `Orbit`: a camera that turns around what it looks at |
| `willow/draws.flet` | `Frame`, `Draw`, `Mix`, `Shade` |
| `willow/form.flet` | `Form`, `Channel`, `box`, `ball`, `plane`, `points` |
| `willow/paint.flet`, `willow/lit.dew` | `Material`, `Paint`, `Lights`; the lit shaders `Painted` and `Shaded`, `Dots` for points, `Cast` and `reaches` for shadows |
| `willow/maths.flet` | `Maths` |
| `willow/glb.flet` | `readGlb`, `Model`, `Image` |
| `willow/bytes.flet`, `willow/json.flet` | `Bytes`; `Json`, `readJson`: 64 levels, a million values and 32 MiB at most |

## A game: `engine.shader`

Checked in the engine: `create_shader_spirv` takes GLSL and SPIR-V. OpenGL reads the GLSL; Vulkan reads the SPIR-V;
Metal and Direct3D 12 translate it with `shader_cross`. Direct3D 11 refuses every shader but the engine's own.

The binding is a small package over the engine's C functions: `EngineShader(world, window)`, then `bind()` before each
draw of the engine, and `close()`. An effect of several passes is refused for now. `examples/shore` is a small game with
no tag and no page. Games written in Froglet today run inside the engine's C# host, whose `core` module has sprites
and keys but no shader: `core` is not touched here, so this package calls the engine's library directly.

The same scenes drawn by a page's WebGL2 and by the engine, 65,536 pixels each: with Vulkan no pixel differs, with Metal 1
pixel in one scene, with OpenGL 4 pixels in the same scene, each by one step of 255. The table, the method and what it
does not say are in [the guide](../packages/engine.shader/README.md#what-is-checked).

**Direct3D 11 is an engine step of its own**: `create_shader_spirv` there, through `shader_cross`'s HLSL at shader
model 5.0, as Direct3D 12 does. It cannot be compiled or tested on this Mac. It waits for a decision.

## Slang, after version 1

It starts only when World works and is measured. Slang is a shader language for large engines. What it has and DEW does
not: every stage, generics, automatic derivatives, CUDA output. What it does not have: a GLSL ES output for WebGL2 (its
documents name none, and list GLSL as a Vulkan output only), a surface that pieces share and merge by themselves, and
types seen from Froglet.

**Out: `frog dew world.dew World --slang`** writes one readable `.slang` module, for a studio already on Slang, with
`vertexMain` and `fragmentMain`. It is the merged program: each piece stands in a scope with its name, and there is no
slot left to fill. `on metal` becomes `__target_switch`. A `glsl` block cannot cross: it is an error that names the
block. Written on 22 December 2026. Slang's own compiler takes it for Vulkan, Metal and Direct3D in our tests, and a compiler
of HLSL reads the text too, because it keeps to the forms the two share.

**In: `import fx.cloud.slang.{density}`** in a `.dew` file calls a function of `fx/cloud.slang`. Written on 23 December
2026; the guide is the section "Slang inside DEW" of `Docs/froglet/shader.md`, in Froglet's repository.
- DEW writes the whole program in Slang, with its own pieces already merged. `slangc` makes SPIR-V 1.0 of it, used as it
  is by Vulkan, Metal and Direct3D, and `spirv-cross` makes the GLSL for WebGL2 and OpenGL from that SPIR-V.
- It needs the user's own `slangc` and `spirv-cross`, at build time only (a Vulkan SDK holds both). The project's own file
  must name itself, and each package it allows: `dew { slang = [game, acme.water] }`. We never ship them, never download
  them, and never run them for a bytecode file, which is what a page from the network is.
- Only functions that take and give numbers, vectors and matrices. A whole entry point of Slang is not read: give its
  SPIR-V to `shaderFromSpirv`.
- What comes back is compared with the program before it is used: the stage, the bindings, the place of each number, and
  no capability of the card that a target may lack. Anything else is a compile error, never a silent loss.

## What runs where

| | Web build | Our browser, `.flet` pages | Native windows | Game |
|---|---|---|---|---|
| DEW, `graphic.shader` | yes | yes | yes | yes |
| `lilyframe.graphic`, `lilyframe.willow` | the browser's WebGL2 | yes, through the host's checked calls | not started | no |
| `engine.shader` | no | no | no | yes |

A web build opened in our browser is an ordinary page, so it uses the WebGL2 pages already have there.

**Safety.** What DEW writes comes from the checked tree, never from a string a page received. A page from the network
(`flet://`) never runs native code or `extern`: its WebGL goes through the host's checked calls. A `.glb` file is read
as a hostile file: every length checked, sizes capped, no outside address followed.

**A `.flet` page in our browser.** Its logic runs in Froglet's own VM, not in a script engine, so `std.webgl` is
answered in two places:

- *In the page runner* (`tools/browser/live/flet-runner/` of the browser's repository). It holds the bytes of the typed
  arrays, computes the matrices, and writes each WebGL call as numbers and bytes. Every place in an array is checked.
- *In the host* (`native/lilyframe-host/src/froglet/dom/webgl.rs`, feature `webgl`). It takes a call apart within its
  bounds and hands it to `native/lilyframe-webgl`: the same checks and the same 512 MB as for a JavaScript page. An
  object of another canvas, of another page or of before a loss names nothing. Without the graphics library `webgl2()`
  gives null, as in a browser that has no WebGL2.

The frog that compiles the page and the runner that runs it have to be of the same time. Each line is one page opened by
our browser's own path on 23 December 2026, until its last line of output:

| frog | page runner | no WebGL | a screen imported | a `.dew` file | WebGL, wrong calls among it |
|---|---|---|---|---|---|
| 21 December | 21 December | yes | no, a blank page (FLET6001) | no, FLET1302 | no, FLET1302 |
| 21 December | 23 December | yes | no | no | no |
| 23 December (7d362419) | 21 December | yes | yes | yes | no, FLETVM02; the page stays alive |
| 23 December (7d362419) | 23 December (Froglet 67f947a3) | yes | yes | yes | yes, 47 lines of 47 |

A page from the network gets nothing more than that: no native code, no `extern`, no process, and `loadBytes` reads
the files of its own site only, those its sources name.

*Not started: native windows.* `packages/lilyframe.webgl` already draws off screen through the same checks, in a program
`frog` builds. It still has to give its picture to a `<canvas>` of a native window.

`lilyframe.graphic` and Willow do not change in either case: both only know `std.webgl`.

## Tests

Checked on 23 December 2026, on one Mac (Apple M1 Pro, 16 GB, macOS 27.0). `<work>` is an empty folder.

| What | Command | Result |
|---|---|---|
| DEW: every example for every target, its text compared, its SPIR-V validated, each error message | in Froglet's repository, `Tools/FletSelfHost/tests/dew.sh <frog> <work>` | 302 of 302 |
| The guides: each example built, started, its picture or its text read back | `BROWSER=<program> node scripts/check-packages.mjs <frog> <work>` | 39 of 39, those of the next three lines among them |
| `graphic.willow`: the scene, its lights and shadows, its order, the `.glb` reader and its refusals | the same script, `graphic.willow/tests` | 45 and 39 checks, all good |
| `lilyframe.graphic`: 15 canvases read back, before and after the context is lost | the same script, `lilyframe.graphic/tests` | 31 checks, all good |
| `lilyframe.willow`: matrices computed two ways; a pointer over a thing, and a click | the same script, `lilyframe.willow/tests/maths` and `/turning` | all good |
| `engine.shader`: the engine's picture against WebGL2's, and a small game | `node packages/engine.shader/tests/check.mjs <frog> <engine> <work> opengl,metal,vulkan` | all good; 5 pixels of 589,824 differ, by one step of 255 |
| `native/graphic-angle`: one ANGLE for the whole process | `cargo test` there | 8 of 8 |
| `native/lilyframe-webgl`: each WebGL call and its checks | `cargo test` there | 27 of 27 |

- SPIR-V is validated by `spirv-val`. MSL is compiled by Metal at run time on this Mac. For Direct3D 12 the SPIR-V is
  turned into HLSL as the engine does it (`spirv-cross`) and compiled by `dxc`, but **never drawn**: there is no Windows
  here. What `--slang` writes is compiled by `slangc` for Vulkan, Metal and Direct3D; no picture is made from it.
- These tools are the ones of a Vulkan SDK (1.4.363.1 here). The suite finds them on `PATH` or in `$VULKAN_SDK/bin`, and
  says which checks it skips without them.
- World is drawn on WebGL2, OpenGL, Metal and Vulkan (through MoltenVK), and the pictures compared.

### Speed

**DEW against GLSL written by hand.** The first picture comes 3.8 ms later (+4.6 %). A frame takes 2.5 % longer on the
card, which is no more than the measure itself moves. DEW does three things that the version by hand does not: without
them there is no difference, so the merge itself costs nothing we can measure. Every pixel is the same. The figures, the
method and the harness are in Froglet's repository, `Docs/benchmarks/dew-2026-12-23.md`.

**The frog scene** (`packages/lilyframe.willow/examples/frog`: a `.glb` model, a sun and its shadow, two materials, a
camera turned by the mouse), as a site:

| | Median [smallest to largest] |
|---|---|
| Pictures a second, no frame limit | 475 [470 to 479] |
| Work of the page for one picture, ms | 2.01 [1.99 to 2.02] |
| Script memory, MiB | 4.8 [4.8 to 6.4] |
| The page's process, MiB | 233 [231 to 235] |
| The process that draws, MiB | 162 [162 to 165] |

Measured on 23 December 2026 at 03:33 with `examples/frog/measure.mjs`, 5 runs, a canvas of 2560 by 1326 pixels, a
browser of Chromium 158 with its frame limit off, on power. The machine had other work (load 6 of 8 cores), so the
figure is a low one. After 20 seconds of turning the page took 218 MiB and the drawing process 149: it does not grow.
What the page draws in a frame fits four times in the 8.3 ms that 120 pictures a second leave.

**The same scene as a `.flet` page** of our browser (`rate.flet`, opened by its address): the page's program is read as
bytecode and never becomes native code, and each WebGL call is checked by the browser.

| | Median [smallest to largest] |
|---|---|
| Pictures a second, on a screen of 120 | 64.5 [61.6 to 64.8] |
| Processor time of the whole browser for one picture, ms | 7.53 [7.41 to 8.06] |
| Longest wait between two pictures, ms | 27.8 [25.5 to 143.4] |
| Memory of the whole browser, MiB | 157 [150 to 168] |

Measured on 23 December 2026 at 09:57: 5 runs of 25 seconds, the same Mac, a window of 1280 by 776 (2560 by 1552
pixels) that is not shown, the machine's load going from 21 to 6 of 8 cores. The runner is that of Froglet 1ae6b747.

It does **not** reach 120 pictures a second. The work fits in the 8.3 ms, but the thread also waits for the card to finish
the picture (about 3 ms) and copies it twice on its way to the window, so it misses every second refresh.

One picture took 462 million instructions before that day's changes and takes 48 now (counted by the system over ten
seconds, so the load of the machine does not change them):

| Change | Million instructions a picture, 1280 by 776 | 320 by 200 |
|---|---|---|
| Before | 462 | 445 |
| The page's garbage is looked for when enough of it waits, not after each call | 69.2 | 51.7 |
| Willow does nothing twice for a picture | 48.4 | 31.2 |

A page that draws nothing takes 0.7 million a picture, and a call as a click makes, in a page that keeps 20,000 rows, 1.4
(37.1 before). At 08:13 the same day, on a loaded machine (from 60 down to 19), five runs had given 26.3 pictures a second
[19.9 to 26.8] and 35.3 ms of processor each.

## A limit of `frog` today that matters here

Checked on 2026-12-22 with the `frog` written in Froglet. Its web build does not write JavaScript from your code: it
ships the bytecode and an interpreter. `compute fun` is accepted but makes **no WebAssembly**; it runs in that
interpreter. A loop of 200,000 turns takes 75 ms, and 1.1 ms in plain JavaScript (Node).

So here: matrices are computed by the page runtime and not in Froglet, and the frame loop does little work. Moving
100,000 points per frame from a `compute fun` needs WebAssembly in this `frog`: that is not in this plan until it is
decided. Until then, move them in the vertex stage.

## Left out at first

Shadows of lamps, of what is transparent and of instances, bone animation in models, reflections of the scene, whole
pieces run on the processor, colours in the editors, and what the GLSL table marks "later". Joining pieces from Froglet
(`a + b`, or tags inside a mesh) may come last, or not at all.

## Order of work

| Step | What | Size |
|---|---|---|
| 1 | DEW in `frog` and `graphic.shader`, tested alone; `frog dew`; World measured, and drawn on four targets | about 5,000 lines |
| 2 | our own SPIR-V writer; `glslc` becomes the reference in tests only | about 1,500 lines |
| 3 | `std.webgl` and `std.math` in the page runtime | about 700 lines |
| 4 | `lilyframe.graphic`, and the particles running in a browser | about 900 lines |
| 5 | `engine.shader`, the rules of an engine, and a small game with no tag | about 500 lines |
| 6 | Willow: `graphic.willow` and `lilyframe.willow` | about 2,300 lines |
| 7 | our browser; native windows, not started | about 4,300 lines, a quarter of them tests |
| 8 | Slang, out then in | about 1,200 lines |
| | Direct3D 11 in the engine; `compute` stages; WebAssembly for `compute fun` | not started: each waits for a decision |

DEW's compiler is in the Froglet repository, `Tools/FletSelfHost/Dew/`. `graphic.shader` ships inside `frog`, because
the two must always match, and there is nothing to install. The other packages are in `packages/` here.
