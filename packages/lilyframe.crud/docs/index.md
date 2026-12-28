# lilyframe.crud

Bind list, create, read, update and delete operations to a typed repository. The browser can use lilyframe.crud.client with its own transport.

## Publish a collection

```froglet
role server
include std.json as json;
include lilyframe;
import lilyframe.database.{Database, field};
import lilyframe.orm.{repository};
import lilyframe.crud.{collection};
import lilyframe.auth.{accounts, authenticated};

record Draft { title: String }
record Task { id: Int, revision: Int, title: String }
fun read(raw: String): Draft {
    const draft = json.decode<Draft>(raw);
    if (draft.title.trim() == "") { throw Error("LILY_INVALID_INPUT", "Enter a title."); }
    return draft;
}
fun encode(d: Draft): String { return json.encode<Draft>(d); }
fun decode(raw: String): Task { return json.decode<Task>(raw); }
fun write(t: Task): String { return json.encode<Task>(t); }
fun changed(owner: String, verb: String) { print(verb); }

const db = Database();
const app = LilyServer("", 4096);
accounts(app);
const store = repository<Draft, Task>(db, "tasks", [field("title", "String")], encode, decode);
collection(app, "/tasks", store, authenticated, read, write, changed);
```

Register collection after creating the repository and accounts. Read pages with after and limit, and use field and value for a JSON scalar equality filter. PUT and DELETE take a revision query argument. Handle 409 by reading current data. Missing or differently owned records return 404.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
