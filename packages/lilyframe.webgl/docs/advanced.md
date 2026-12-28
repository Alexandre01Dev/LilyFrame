# Check an offscreen render with one pixel

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Use a small native context to verify the command bridge and pixel layout without a visible page. Both host libraries and ANGLE must be available to the process.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Open a 4 by 4 drawing buffer, set an opaque red clear color and clear the color buffer. Read exactly one pixel from the lower left. Close the context before inspecting the copied bytes.

```froglet
import lilyframe.webgl.{openContext, call, readPixels, close};

fun redPixel(): Bool {
    const context = openContext(4, 4, 2);
    if (context == null) { return false; }
    call(context, "clearColor 1 0 0 1");
    call(context, "clear 0x4000");
    const rgba = readPixels(context, 0, 0, 1, 1);
    close(context);
    if (rgba.length != 4) { return false; }
    return rgba[0] == 255 && rgba[1] == 0 && rgba[2] == 0 && rgba[3] == 255;
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

Expect four RGBA bytes with red and alpha set to 255. A null context signals setup failure. A refused read produces an empty list. Inspect the result of call for a bridge error if the color differs.

## Extend the exercise

Repeat with a two-row pattern. Rows are returned bottom first, so reverse them when exporting to a top-first format. Reserve readback for diagnostics or snapshots because it can stall rendering.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
