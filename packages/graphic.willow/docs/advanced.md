# Pick a mesh and invalidate the previous frame

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Test scene selection without a page or graphics driver. Use a single box at the origin and the default camera. The frame dimensions define the pixel coordinates used for picking.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Attach a mesh, prepare an 800 by 600 frame and cast through its center. Detach the object and recompute the frame before the second pick so stale draw data cannot affect the result.

```froglet
import graphic.willow.{Scene, Mesh, Thing};
import graphic.willow.form.{box};

const scene = Scene();
const block = Mesh(box(1.0, 1.0, 1.0));
scene.root.add(block);
scene.frame(800, 600);
print(scene.under(400.0, 300.0) != null);
block.leave();
scene.frame(800, 600);
print(scene.under(400.0, 300.0) != null);
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect a hit at the center followed by no hit after removal. A null hit can also mean the camera matrix could not be inverted. Confirm that the frame dimensions are positive and the mesh has a nonzero scale.

## Extend the exercise

Move the box under a transformed parent and repeat. Convert pointer coordinates from CSS pixels to the buffer size before calling under in a high-density view.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
