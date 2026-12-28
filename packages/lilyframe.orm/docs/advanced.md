# Resolve an optimistic write conflict

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Simulate two editors saving the same revision. Use the in-memory SQLite setup and the ORM driver. The example uses a fixed owner to keep the race reproducible.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build orm
```

## Walkthrough

Keep the original id and revision for both writes. The first update wins. In the second editor, catch only LILY_CONFLICT and fetch the newest value before offering the user a merge.

```froglet
role server
include std.json as json;
import lilyframe.database.{Database, field};
import lilyframe.orm.{repository};

record Draft { title: String }
record Task { id: Int, revision: Int, title: String }
fun encode(value: Draft): String { return json.encode<Draft>(value); }
fun decode(raw: String): Task { return json.decode<Task>(raw); }

const db = Database();
const tasks = repository<Draft, Task>(db, "tasks", [field("title", "String")], encode, decode, 0, 0);
const first = tasks.create("ada", Draft(title: "Draft"));
tasks.update("ada", first.id, first.revision, Draft(title: "Published"));
try {
    tasks.update("ada", first.id, first.revision, Draft(title: "Stale edit"));
} catch (fault: Error) {
    if (fault.code != "LILY_CONFLICT") { db.close(); throw fault; }
    print(tasks.get("ada", first.id).title);
}
db.close();
```

## Run the exercise

```sh
LILY_DRIVER=sqlite3 LILY_DSN=':memory:' frog run --role server advanced.flet
```

## Expected behavior and recovery

Expect the stored title "Published" to survive the stale edit. A missing row can instead produce LILY_NOT_FOUND. Return to the list if the row has disappeared. Close the pool on exit.

## Extend the exercise

Write a merge screen that displays the stale draft next to the fresh title. Send the latest revision only after the user confirms the merge. Disable local caching when unrelated processes write the same records.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
