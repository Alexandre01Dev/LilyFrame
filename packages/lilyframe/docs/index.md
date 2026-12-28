# lilyframe

Register a handler on a local LilyServer. The route returns a fixed response. The application still controls which role and port to start.

## Register a health route

```froglet
role server
include lilyframe;

const app = LilyServer("", 4096);
app.get("/health", publicAccess, fun(ctx: Context): Reply {
    return jsonReply("{\"ok\":true}");
});
app.listen(0);
print(app.http.url);
```

Declare the server role in project.pad or import lilyframe.roles. An app using the role modifiers enables the package features and adds use lilyframe.server at the top of the file. The optional lilyframe.views Fletx module binds resources and form actions. Close resources when their views unmount.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
