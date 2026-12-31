# lilyframe.storage

Register a local file store with an explicit size limit. Use the same session service as the note routes.

## Mount private files

```froglet
role server
include lilyframe;
import lilyframe.database.{Database};
import lilyframe.auth.{accounts};
import lilyframe.storage.{attachments};

const db = Database();
const app = LilyServer("", 16384);
accounts(app);
attachments("data/files", 8388608);
```

Mount before calling serve from lilyframe.deploy. POST application/octet-stream to /files/ and retain the id and byte count. GET and HEAD support ranges. DELETE removes the file. GET /files/ lists the person's own files, the last one first. The default limit is 8 MiB.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
