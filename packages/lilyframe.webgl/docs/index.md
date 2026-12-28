# lilyframe.webgl

Create a native offscreen context for WebGL work. A successful allocation must have a matching close.

## Open an offscreen context

```froglet
import lilyframe.webgl.{openContext, close};

const context = openContext(256, 256, 2);
if (context != null) {
    close(context);
}
```

Supply the graphic_angle and lilyframe_webgl native files, grant ffi and provide ANGLE for the target. openContext takes width, height, version and an optional depth flag.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
