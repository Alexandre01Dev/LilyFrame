# Expose readiness through a loopback gateway

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

A desktop host can let the OS allocate a free port, then load the returned origin once the app is ready. This sample defines startup without opening a socket until the host calls it.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build deploy
```

## Walkthrough

Configure a readiness callback that reflects the state of your dependencies. Install the route before serve. In a local test leave LILY_ADDR unset and use the loopback address. The gateway updates the service origin after binding.

```froglet
role server
include lilyframe;
import lilyframe.deploy.{serve};

fun start(ready: fun(): Bool): LilyServer {
    const app = LilyServer("", 4096);
    app.get("/ready", publicAccess, fun(ctx: Context): Reply {
        if (!ready()) { return problem(503, "starting"); }
        return textReply("ready");
    });
    serve(app, "127.0.0.1:0");
    return app;
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

GET /ready yields 503 until the callback returns true, then 200. A bind error prevents startup. Do not mark the host ready until serve succeeds. A non-loopback deployment needs an appropriate TLS and public-origin configuration.

## Extend the exercise

Build a second entry point that calls the same route configuration in a separate process. Keep a single owner of the database and wait for the readiness response before switching the UI to the new service.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
