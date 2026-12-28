# lilyframe.websocket

Deliver a read-only stream of per-owner change notifications over the /socket endpoint.

## Notify subscribers

```froglet
role server
import lilyframe.websocket.{sockets, notify};

fun registerSocket() { sockets(); }
fun afterSave(owner: String) { notify(owner, "update"); }
```

Register sockets before starting the deployment gateway. Open the connection from a signed-in client on the same origin. Expect a ready message followed by changes. Call notify after a write commits.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
