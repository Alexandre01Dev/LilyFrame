# Attach validation and change notifications to a collection

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Bind a two-field draft to an owner-scoped collection. Route parsing, persistence and change notifications each have a separate function so a client can distinguish invalid input from an outdated edit.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build orm auth
```

## Walkthrough

Call mount with the application's server and database after account setup. Validate before persistence, encode drafts separately from returned rows and keep the notification callback short. It runs after a successful write.

```froglet
role server
include std.json as json;
include lilyframe;
import lilyframe.database.{Database, field};
import lilyframe.orm.{repository};
import lilyframe.auth.{authenticated};
import lilyframe.crud.{collection};

record Draft { title: String, done: Bool }
record Task { id: Int, revision: Int, title: String, done: Bool }

fun read(raw: String): Draft {
    const d = json.decode<Draft>(raw);
    if (d.title.trim() == "") { throw Error("LILY_INVALID_INPUT", "Enter a title."); }
    return Draft(title: d.title.trim(), done: d.done);
}
fun encode(d: Draft): String { return json.encode<Draft>(d); }
fun decode(raw: String): Task { return json.decode<Task>(raw); }
fun write(task: Task): String { return json.encode<Task>(task); }
fun changed(owner: String, verb: String) { print(verb); }

fun mount(app: LilyServer, db: Database) {
    const columns = [field("title", "String"), field("done", "Bool")];
    const tasks = repository<Draft, Task>(db, "tasks", columns, encode, decode);
    collection(app, "/tasks", tasks, authenticated, read, write, changed);
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

An authenticated POST /tasks with JSON containing title and done returns 201 and a revision. A blank title returns 400. PUT /tasks/1?revision=1 requires JSON. Replay the old revision after a successful edit to observe 409. A failed parse never invokes changed.

## Extend the exercise

Replace the print with an owner-scoped invalidation. If delivery fails, reload the collection before retrying the write. A callback failure can occur after persistence. Add a test with two owners to check row isolation.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
