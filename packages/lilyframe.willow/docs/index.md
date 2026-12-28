# lilyframe.willow

Build a small scene from Fletx tags. The page host supplies the canvas and loads assets.

## Compose scene nodes

```froglet
include std.dom;
import lilyframe.willow.{Scene, Camera, Light, Box};

fun preview(): Node {
    return <Scene><Camera at={[0.0, 1.0, 4.0]}/><Light/><Box/></Scene>;
}
```

Use a Scene to group a camera, lights and shapes. For headless geometry import graphic.willow instead. Attach the returned node to your view and size the canvas through its stylesheet.

[Set up the project](setup.md) · [Read the example](examples/main.fletx)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
