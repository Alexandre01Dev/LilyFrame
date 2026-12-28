# Apply request policy before route dispatch

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Create a health route and a write route that share one service. Require JSON for writes, preserve a public read path and observe completed responses from one place.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

## Walkthrough

Set the origin to the address used by the browser. Install a filter before registering the handlers. Return a Reply to stop dispatch or null to let the route guard run. Start the service from your host only after setup.

```froglet
role server
include lilyframe;

fun policy(ctx: Context): Reply? {
    if (ctx.method == "POST" && !jsonType(ctx.header("content-type") ?? "")) {
        return problem(415, "expected_json");
    }
    return null;
}
fun configure(): LilyServer {
    const app = LilyServer("https://notes.example.org", 4096);
    app.before(policy);
    app.after(fun(ctx: Context, reply: Reply) { print(reply.status); });
    app.get("/health", publicAccess, fun(ctx: Context): Reply { return textReply("ready"); });
    app.post("/preview", publicAccess, fun(ctx: Context): Reply {
        return jsonReply("{\"accepted\":true}", 202);
    });
    return app;
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

A GET to /health yields 200. A POST to /preview without a JSON media type yields 415. An oversized body yields 413 before the filter runs. A supplied mismatched origin gives 403. The observer sees the final response when the HTTP service handles the request.

## Extend the exercise

Replace publicAccess on the write path with an authenticated guard before persisting anything. Validate the JSON structure inside the handler. For typed input use exposeChecked and reuse the action contract in the client.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
