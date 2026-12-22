**This package has never run.** It passes the type check, and nothing more: the `frog` written in Froglet cannot yet
build a program that calls a C library (`CCMEL04`).

# engine.shader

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

- OpenGL reads GLSL and Vulkan reads SPIR-V. For Metal the engine translates the SPIR-V.
- The numbers of the engine (which binding, which attribute) are the `engine frog { ... }` lines of a `.dew` file,
  named in `project.pad` by `dew { engine = rules.frog }`.
- `native/libengine.dylib` is the game's own copy of the engine. This package does not hold one.

What was seen: the same calls to the engine, made from a C++ test and not from this package, draw the shader `World`
identically on OpenGL, Metal and Vulkan. The game in `examples/shore` has never been started.
