# lilyframe.cache

Cache serialized values for a limited time in one application instance. The example uses a deterministic clock in milliseconds.

## Expire an entry

```froglet
import lilyframe.cache.{Cache};

var now = 0;
const recent = Cache(8, 1000, fun(): Int { return now; });
recent.put("ada:42", "draft");
print(recent.get("ada:42") ?? "miss");
now = 1000;
print(recent.get("ada:42") ?? "miss");
```

Call put, get, forget and clear. A miss returns null. A zero capacity or TTL disables storage. The hits and misses counters help observe application behavior.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
