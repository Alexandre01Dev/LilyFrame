# lilyframe.openapi

Use the same column list for the database and the OpenAPI 3.0.3 description. Register routes separately.

## Describe a collection

```froglet
role server
import lilyframe.database.{field};
import lilyframe.openapi.{Description};

const spec = Description("Tasks");
spec.collection("Task", "/tasks", [field("title", "String"), field("done", "Bool")]);
print(spec.encode());
```

The document describes the guarded collection operations. In a separate build directory put the JSON contract in input.json and copy tools/project.pad and tools/import.flet. Run frog run import.flet to produce client.flet. Supply an HTTP transport when constructing ApiClient.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
