# Mount private binary attachments beside JSON routes

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Configure binary uploads independently of the JSON body limit. Use a private directory reserved for application data. Include storage in the native build and use the same gateway and accounts as the rest of the app.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build storage
```

## Walkthrough

Open the database first. Install account routes, then register attachments once before the gateway starts. The user-facing JSON route exposes the configured byte limit so the UI can reject oversized selections early.

```froglet
role server
include lilyframe;
import lilyframe.auth.{accounts, authenticated};
import lilyframe.storage.{attachments};

fun mount(app: LilyServer, directory: String) {
    const limit = 2097152;
    accounts(app);
    attachments(directory, limit);
    app.get("/upload-policy", authenticated, fun(ctx: Context): Reply {
        return jsonReply("{\"maxBytes\":" + str(limit) + "}");
    });
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

With an active session, POST raw bytes as application/octet-stream to /files/ and expect 201 with id and bytes. Use the id in GET /files/{id}. A different owner receives 404. A wrong media type returns 415 and an oversized upload returns 413. When the answer to an upload is lost, GET /files/ tells the id: a person can always find a file they have, and remove it.

## Extend the exercise

Store the returned file id with the owner's row. Plan cleanup when a row write fails after an upload. Compare stored size with the returned byte count before marking the attachment ready.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
