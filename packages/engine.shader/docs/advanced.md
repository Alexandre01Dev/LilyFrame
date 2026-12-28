# Release a shader on either draw path

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Give a short-lived render pass ownership of a prepared shader. The host must create the shader for the active window and transfer it to this function exactly once.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Bind the shader immediately before issuing geometry commands. If binding or submission throws, release the native resources and propagate the original error. The successful path also releases them before returning.

```froglet
import engine.shader.{EngineShader};

fun onePass(shader: EngineShader, submit: fun(): Void) {
    try {
        shader.bind();
        submit();
    } catch (fault: Error) {
        shader.close();
        throw fault;
    }
    shader.close();
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

A successful pass invokes submit once. An incompatible uniform block or texture binding can raise EngineShader before submit runs. The caller must keep the window alive through cleanup and discard the released shader.

## Extend the exercise

For a repeated animation, move ownership to a window-scoped object. Bind on each draw and close once during teardown. Test the exceptional path with a submit callback that throws a controlled application error.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
