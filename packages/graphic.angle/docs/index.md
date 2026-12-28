# graphic.angle

Load the graphics backend once before allocating a WebGL context.

## Initialize the native graphics provider

```froglet
import graphic.angle.{open};

fun initialize(): Result<String, String> {
    return open();
}
```

Provide the target-specific graphic_angle library and the ffi capability in the host project. open reports availability as a Result. A rendering host should present a fallback when initialization fails.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
