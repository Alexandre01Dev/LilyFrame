# lilyframe.deploy

Start a gateway after registering routes. It binds a loopback port by default and forwards to std.http.

## Launch a local service

```froglet
role server
include lilyframe;
import lilyframe.deploy.{serve};

const app = LilyServer("", 4096);
app.get("/health", publicAccess, fun(ctx: Context): Reply {
    return jsonReply("{\"ok\":true}");
});
serve(app, "127.0.0.1:0");
```

Use LILY_ADDR for the listen address. Set LILY_CERT and LILY_KEY for TLS and specify the exact external HTTPS origin via LILY_PUBLIC_ORIGIN. A trusted reverse proxy preserves Host and forwards streaming responses and WebSocket upgrades. The release.sh helper stages a local release, checks health, switches versions and supports rollback.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
