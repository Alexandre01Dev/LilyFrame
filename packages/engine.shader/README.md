# engine.shader

It needs FrogEngine's native library, which is not published by itself yet: without it this package can be read and checked, not run.

DEW shaders in FrogEngine, for games. No page, no tag, no LilyFrame.

```froglet
import engine.shader.{EngineShader};
import shore.{Shore};      // shore.dew

const shore = Shore();
const drawn = EngineShader(shore, window);

// In the frame loop:
shore.time = time;
drawn.bind();
// then the engine's own draw calls
```

- OpenGL reads GLSL and Vulkan reads SPIR-V. For Metal the engine translates the SPIR-V. Direct3D 11 refuses every
  shader but the engine's own, so `EngineShader` throws there.
- The numbers of the engine (which binding, which attribute) are the `engine frog { ... }` lines of a `.dew` file,
  named in `project.pad` by `dew { engine = rules.frog }`.
- An effect of several passes is refused for now.

## Install

The package holds no copy of the engine. The game names its own, in its `project.pad`:

```
project shore {
    include std
    startup = "main.flet"
    capabilities ffi
    native engine {
        osx-arm64 = "native/libengine.dylib"
    }
    dependencies {
        engine.shader { path = "../LilyFrame/packages/engine.shader" }
    }
}
```

`native/libengine.dylib` is a copy of the engine built for this machine. A link that leaves the project is refused. Then:

```sh
frog install --allow-capability ffi     # says yes to native code; frog.lock keeps the answer
frog run main.flet
```

## A complete example

`examples/shore`: an island, its sea, and a light you move with the arrows. One file of Froglet, one of DEW.

## What is checked

```sh
node packages/engine.shader/tests/check.mjs <frog> <a FrogEngine library> <work folder> [opengl,metal,vulkan]
```

Three scenes are drawn by the engine and by WebGL2, and their pictures compared. Then the game above is started, hidden,
for 120 pictures.

Pixels that differ from WebGL2's picture, of the 65,536 of each scene, measured on 23 December 2026:

| Scene | Colors in the picture | OpenGL | Metal | Vulkan |
|---|---:|---:|---:|---:|
| `stones`: two lamps, waves, tiles | 22,321 | 4, by 1 of 255 | 1, by 1 of 255 | 0 |
| `near`: the same material from close by, one lamp, smaller tiles | 6,330 | 0 | 0 | 0 |
| `shore`: the material of `examples/shore` | 1,674 | 0 | 0 | 0 |

**Method.** One `.dew` file, one list of 4,225 points and 24,576 indices, and for each scene one camera and one set of values. Each
side draws 256 by 256 pixels, without antialiasing, twice: the two pictures must be equal before anything is compared.
WebGL2 is `lilyframe.webgl` over ANGLE, on Metal, drawing off the screen. The engine draws in a window nobody sees, and
its picture is read from its own target. The red, green and blue of every pixel are compared; alpha is not. The test
passes when at most 1 pixel in 500 is further than one step of 255.

**Machine.** Apple M1 Pro, 16 GB, macOS 27.0 (26A428); FrogEngine ec12802; Vulkan through MoltenVK 1.4.2.

**What this does not say.** One card, one system, three scenes with no texture. Direct3D 12 was never drawn, and
Direct3D 11 takes no such shader.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
