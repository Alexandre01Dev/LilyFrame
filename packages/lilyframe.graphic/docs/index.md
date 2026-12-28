# lilyframe.graphic

Initialize a renderer for an existing canvas. The page owns its lifecycle.

## Find a WebGL context

```froglet
include std.dom;
import lilyframe.graphic.{openGl};

fun ready(): Bool {
    const canvas = document.getElementById("screen");
    return openGl(canvas) != null;
}
```

Use a canvas id from the page template. openGl returns null if WebGL2 is unavailable. Render a fallback in that case. Use the display or resize lifecycle to prepare targets at the correct size.

[Set up the project](setup.md) · [Read the example](examples/main.fletx)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
