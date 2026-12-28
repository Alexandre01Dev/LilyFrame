# Render on demand and release the canvas

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

A static preview needs a frame at mount and after changes. Keep the returned view with the component so the host can release it on teardown.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.fletx) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.fletx
```

## Walkthrough

Mount a canvas with id preview and call attach once it is in the DOM. Ask for a single frame with still. Use wake when preview state changes and call dispose when the component unmounts.

```froglet
include std.dom;
import lilyframe.graphic.{Graphic, openGl};

fun attach(): Graphic? {
    const view = openGl(document.getElementById("preview"));
    if (view == null) { return null; }
    view.still(fun(dt: Float) { view.clear(0.04, 0.08, 0.16); });
    return view;
}
fun dispose(view: Graphic) {
    view.stop();
    view.close();
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

The preview should clear to dark blue when the canvas is visible and has a nonzero size. A null result selects your fallback. A hidden or zero-sized canvas may delay drawing. Stop using the view after close.

## Extend the exercise

Switch to loop while the user is dragging. Return to still when interaction ends. Keep the same view to reuse its allocated buffers and compare frame counts before and after the change.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
