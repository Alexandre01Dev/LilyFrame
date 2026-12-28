# graphic.willow

Produce reusable geometry without a page or graphics context.

## Create box geometry

```froglet
import graphic.willow.form.{Form, box};

fun tile(): Form {
    return box(1.0, 0.1, 1.0);
}
```

Use graphic.willow.form for primitives, then pass the Form to a scene or your renderer. Choose the shape and its dimensions independently of the camera.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
