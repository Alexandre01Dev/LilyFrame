# lilyframe.orm

Bind typed records to a repository. The create method returns the id and revision that an update needs.

## Map and update a record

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
const tasks = repository<Draft, Task>(db, "tasks", [field("title", "String")], encode, decode);
const first = tasks.create("ada", Draft(title: "Plan"));
const saved = tasks.update("ada", first.id, first.revision, Draft(title: "Ready"));
print(saved.revision);
db.close();
```

Map required String, Int, Bool and Float fields. Register a parent before using field("parentId", "Int", "parents"). The mapper creates missing tables. Apply schema changes with a named database migration. A page returns items and a next cursor. Zero marks the end.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
