# Bind a private response to the session

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Build a viewer endpoint that reads identity from authenticated request state. The client never chooses the owner. Use a configured database and install the account routes exactly once.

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

Open the database before calling configure. In the account guard, a valid session sets the user in request state. Read it only in the guarded handler. Quote user data as JSON and mark the personalized reply as non-cacheable.

```froglet
role server
include std.json as json;
include lilyframe;
import lilyframe.auth.{accounts, authenticated};

fun configure(app: LilyServer) {
    accounts(app);
    app.get("/viewer", authenticated, fun(ctx: Context): Reply {
        const name = ctx.state["user"];
        const body = "{\"viewer\":" + json.quote(name) + "}";
        return jsonReply(body).header("Cache-Control", "no-store");
    });
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

Through a running gateway, GET /viewer without a session should return 401. With a valid session, expect 200, the signed-in name and Cache-Control set to no-store. Preserve backend errors as failures rather than showing the last viewer.

## Extend the exercise

Test the route after logging out through /session/logout. Clear private client data on a 401 and reauthenticate before retrying. Keep database lifetime tied to the service.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
