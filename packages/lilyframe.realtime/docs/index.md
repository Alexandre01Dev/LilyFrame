# lilyframe.realtime

Use server-sent events to invalidate a page after data changes. The first message is ready.

## Subscribe to account changes

```froglet
role server
include lilyframe;
import lilyframe.auth.{authenticated, validSession};
import lilyframe.realtime.{Topic};

const feed = Topic(validSession);
fun watch(app: LilyServer) { feed.listen(app, "/events", authenticated); }
fun updated(owner: String) { feed.publish(owner, "update"); }
```

Keep a Topic per stream. Register it once with a guard. Call publish after the write commits. Load live.js after the browser bridge and call send("lily-watch", "/events"). Listen for lily-change to fetch the latest state.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
