# Recheck subscriptions after a write

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Attach an authenticated event stream to a service that already handles sessions. Send a small change signal after a write so clients can reload the current data with their usual access checks.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build auth
```

## Walkthrough

Use one Topic per process and mount the stream before the server starts. Supply validSession for delivery-time checks. The changed function matches the callback expected by collection and scopes the notification to its owner.

```froglet
role server
include lilyframe;
import lilyframe.auth.{authenticated, validSession};
import lilyframe.realtime.{Topic};

const updates = Topic(validSession);
fun mount(app: LilyServer) {
    updates.listen(app, "/changes", authenticated);
}
fun changed(owner: String, verb: String) {
    if (verb == "create" || verb == "update" || verb == "delete") {
        updates.publish(owner, verb);
    }
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

An authenticated subscriber receives ready, then the verb after its own successful mutation. A missing user prevents subscription. An expired session causes the stream to close on a later delivery to that owner.

## Extend the exercise

Reconnect a client and reload the collection before displaying it. The stream has no durable event history. With multiple service processes, distribute changes to every process hosting subscribers.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
