# Send refresh signals after committed writes

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Use a WebSocket as a signal channel for clients that already have a durable HTTP data source. Include the websocket adapter in the native build and initialize the database and sessions in the host.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build websocket
```

## Walkthrough

Register sockets once before gateway startup. Pass changed to the collection write callback. Choose the authenticated owner supplied by the collection and translate supported verbs to a bounded set of messages.

```froglet
role server
import lilyframe.websocket.{sockets, notify};

fun mount() { sockets(); }
fun changed(owner: String, verb: String) {
    if (verb == "create" || verb == "update" || verb == "delete") {
        notify(owner, "tasks:refresh");
    }
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

An authenticated connection to /socket receives tasks:refresh for its own writes. A signed-out request returns 401. Slow or disconnected subscribers can miss messages. There is no delivery receipt from notify.

## Extend the exercise

On reconnect, reload the current page before applying new signals. Coalesce bursts into one outstanding refresh. Keep writes on the guarded HTTP routes and test delivery with two separate accounts.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
