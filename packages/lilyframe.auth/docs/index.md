# lilyframe.auth

Create sessions in the configured database. The guard populates the authenticated principal for a route.

## Guard an account route

```froglet
role server
include lilyframe;
import lilyframe.database.{Database};
import lilyframe.auth.{accounts, authenticated};

const db = Database();
const app = LilyServer("", 4096);
accounts(app);
app.get("/me", authenticated, fun(ctx: Context): Reply {
    return textReply(ctx.state["user"]);
});
```

Register accounts once. POST /session/new, /session/login and /session/logout manage the session. GET /session returns the current identity. The default lifetime is 12 hours. LILY_SESSION_TTL accepts a duration like 2h. Registration is opt-in via LILY_SIGNUP=1.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
