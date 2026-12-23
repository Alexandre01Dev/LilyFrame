# What DEW, lilyframe.graphic and Willow can do today

State of 23 December 2026, on one Mac (Apple M1 Pro, 16 GB, macOS 27.0). Each line has the test that proves it, or says
**not tested**. How it is built: [webgl-scene.md](webgl-scene.md). The language: `Docs/froglet/shader.md` in Froglet's repository.

The tests:

- **dew**: `Tools/FletSelfHost/tests/dew.sh <frog> <work>`, in Froglet's repository. The names after it are its lines.
- **slang**: `Tools/FrogCliSelfHost/tests/SlangImport.sh <frog> <work>`, there too.
- **packages**: `BROWSER=<program> node scripts/check-packages.mjs <frog> <work> [<name>]`. Without a name, all of them.
- **engine**: `node packages/engine.shader/tests/check.mjs <frog> <engine> <work> opengl,metal,vulkan`.
- **scene**: `node packages/lilyframe.willow/examples/frog/measure.mjs`, and its pictures looked at.

## DEW, the shader language

| It can | Proof |
|---|---|
| Merge shaders like components: a piece inside a piece, slots, the same piece twice, 24 terms with no clash of names | dew `text-World-*`, `functions`, `nothing-unread-*` |
| Write GLSL for WebGL2 and OpenGL, and SPIR-V for Vulkan, Metal and Direct3D 12, from one file | dew `text-*`, `glslc-*`, `spirv-*` |
| Give the same picture on WebGL2, OpenGL, Metal and Vulkan | engine: three scenes, 5 pixels of 589,824 differ, by one step of 255 |
| Make one exception for a system (`on metal { … }`), and list the exceptions of a file | dew `checker-accepts-*`, `slangc-own-branch` |
| Take a block of GLSL inside a piece, for WebGL2 and OpenGL | dew `glslc-block`, `unit-once`. No picture made from it |
| Take a whole GLSL program (`shaderFromGlsl`), or its SPIR-V (`shaderFromSpirv`) | packages `lilyframe.graphic/tests`; dew `froglet-example`, `spirv-carried` |
| Say each mistake with its code, line and column: wrong types, a loop with no end the compiler sees, `while` | dew `checker-refuses`, `checker-places` (20 mistakes) |
| Give Froglet a typed class: a wrong name or type is a compile error | dew `froglet-wrong-name`, `froglet-example` |
| Give one list of lamps to the shaders of several files: a struct is one class, that of its file | dew `struct-of-two-files`, in a native program, on FletVm and on a page |
| Run its functions as ordinary Froglet code, natively and on a page | dew `froglet-functions`, `page-functions` |
| Become HLSL that Direct3D's own compiler takes (shader model 6.0) | dew `hlsl-*`. **Not run**: there is no Windows here |
| Become a module of Slang, which its compiler takes for Vulkan, Metal and Direct3D | dew `slangc-*`. No picture made from it |
| Call a function of a Slang file, on every target, with the author's own Slang compiler at build time | slang: 53 checks; engine: a sky whose function is in a Slang file, against the same sky in DEW, 0 of 65,536 pixels differ on WebGL2, OpenGL, Metal and Vulkan |

| It cannot | |
|---|---|
| Send a `glsl` block to Vulkan, Metal or Direct3D: DEW makes no SPIR-V from GLSL | a build error that names the piece: dew `glsl-block-targets`. Write it in DEW, or give the SPIR-V |
| Everything GLSL does, with its own words: `switch`, `while`, integer vectors, bit operations need a `glsl` block | the table in [webgl-scene.md](webgl-scene.md) |
| Cube, 3D and shadow textures, several outputs, uniform blocks: a whole GLSL program is needed, which does not merge | same |
| Compute, geometry and tessellation stages, bindless textures, ray queries | not written |
| Direct3D 11 | the engine's Direct3D 11 takes no such shader; not written |
| Read a whole shader of Slang, or a function that is generic, takes a texture or has an `out` | an error that names the function: slang `function-*`. Give the SPIR-V to `shaderFromSpirv` |
| Import a Slang file on Windows, in a bytecode file, or without `slangc` and `spirv-cross` | an error: slang `bytecode`, `no-slangc`. Windows: **not tested** |
| Be as fast as GLSL written by hand in every case | the first picture comes 4.6 % later, a frame takes 2.5 % longer, near the noise: `Docs/benchmarks/dew-2026-12-23.md` in Froglet's repository |
| Take a struct from each other in two files, or use two structs of one name in what a file exports | an error that says what to do: dew `structs-in-a-circle`, `structs-of-one-name` |
| Color its files in an editor | not written |

## lilyframe.graphic, WebGL2 for a page

| It can | Proof |
|---|---|
| Draw shapes, instances, pictures, targets and passes with a DEW shader, in a web build | packages `lilyframe.graphic/tests`: 31 checks |
| Serve every canvas of a page with one WebGL context | same: 15 canvases |
| Come back after the browser takes the context away | same: read before and after a loss |
| Draw many things without setting again what is set already (`gl.together`) | same: the canvases `apart` and `together` |
| Draw one picture, not sixty a second, for who asks for less motion | packages `lilyframe.graphic`: `for who asks for less motion, one picture that stays` |
| Run its guide as it is written | packages `lilyframe.graphic` |
| Run in a `.flet` page of our browser, through the host's checked calls | scene: the frog scene drawn by our browser from `page.flet`, no error in its console, its picture looked at; the browser's own `flet-webgl.test.cjs`: 47 lines, wrong calls among them |

| It cannot | |
|---|---|
| Work without WebGL2: `openGl` gives null and the page shows its fallback | |
| Draw in a native window of LilyFrame | not started |
| Use WebGPU | not written |

## Willow, scenes in 3D

| It can | Proof |
|---|---|
| Boxes, balls, planes, meshes, points, `.glb` models, groups, up to eight lights | packages `graphic.willow/tests`: 45 and 39 checks |
| Shadows of one sun, soft at the edge | packages `lilyframe.willow`: `its shadow on the floor` |
| Turn the camera with the mouse and the wheel | packages `lilyframe.willow`: `a drag turns the camera` |
| Turn it with a finger or the arrows, as far as the mouse does | packages `lilyframe.willow`: `a finger turns it as the mouse does`, `the arrows turn it, one way and back` |
| Stay still for who asks for less motion, and still turn by hand | same: `for who asks for less motion the box stays` |
| Say which thing the pointer is over, and take clicks | packages `lilyframe.willow/tests/turning` |
| Drag a thing (`onDrag`) | packages `lilyframe.willow/tests/turning`: `a drag of the floor tells how far, and ends with the button` |
| Refuse a broken or hostile `.glb` file with an error | `graphic.willow/tests`: cut anywhere in its first 40 bytes, any byte of the header changed |
| Your own DEW shader on a shape, with Willow's lights and shadows | scene: the water of `examples/frog` |
| A real scene at 120 pictures a second | scene: 475 a second with no frame limit, 2 ms of work each, on a canvas of 2560 by 1326 pixels |

| It cannot | |
|---|---|
| Play the animations and skins of a model | it says so in the console |
| Shadows of lamps, of what is transparent, of instances | not written |
| Reflections of the scene, physics, sound | not written |
| Follow an address inside a `.glb` file | refused on purpose |
| Reach 120 pictures a second in a `.flet` page | 64.5 a second in a window of 1280 by 776, 7.5 ms of processor each: scene, with `rate.flet`. The wait for the card and two copies of the picture are left |

## In a game

`engine.shader` gives a DEW shader to FrogEngine: OpenGL, Metal, Vulkan. Proof: engine, and a small game
started for 120 pictures. Direct3D 12 goes through the same call and is **not tested**; Direct3D 11 is not possible today.
