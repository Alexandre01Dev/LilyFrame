# engine.shader

Pass a compiled shader to a rendering helper. It activates the program before issuing a draw.

## Bind an engine shader

```froglet
import engine.shader.{EngineShader};

fun prepareFrame(shader: EngineShader) {
    shader.bind();
}
```

The game supplies the native engine target, an initialized rendering window and a shader compatible with the selected backend. Call close on the owning shader at the end of its lifetime.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
