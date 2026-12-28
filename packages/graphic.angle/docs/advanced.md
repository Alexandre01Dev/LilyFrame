# Choose a renderer with a fallback

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Probe the rendering backend during native startup. Keep the installation path under application control. Loading the ANGLE library and creating a context are separate operations.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Use openAt when the app ships a library in a known directory and open for the default search. Check its Result in the host before asking for the preferred renderer. Try OpenGL ES 2 only if the feature set allows it.

```froglet
import graphic.angle.{open, openAt, renderer};

fun loadDriver(directory: String): Result<String, String> {
    if (directory == "") { return open(); }
    return openAt(directory);
}
fun preferredRenderer(allowEs2: Bool): String {
    const current = renderer(3);
    if (current != "" || !allowEs2) { return current; }
    return renderer(2);
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

A successful probe returns the renderer name. An empty string from both versions means that this process cannot create either context. Keep the loader's diagnostic for installation troubleshooting and show a non-GPU view.

## Extend the exercise

Record the chosen version alongside the renderer in local diagnostics. Reuse the same display owner for libraries sharing ANGLE and serialize work on the rendering thread.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
