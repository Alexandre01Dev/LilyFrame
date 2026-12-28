# Generate two related collection contracts

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Build one API description from the same fields used by two repositories. Define a parent project and a task with a reference to that project.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build database
```

## Walkthrough

Register each collection once. Attempt a duplicate registration to exercise the collision check. Keep stable schema names and distinct paths so generated client types remain unambiguous.

```froglet
role server
import lilyframe.database.{field};
import lilyframe.openapi.{Description};

const spec = Description("Planning");
const projects = [field("name", "String")];
const tasks = [field("projectId", "Int", "projects"), field("done", "Bool")];
spec.collection("Project", "/projects", projects);
spec.collection("Task", "/tasks", tasks);
try {
    spec.collection("Task", "/tasks", tasks);
} catch (fault: Error) {
    if (fault.code != "LILY_DUPLICATE") { throw fault; }
    print(fault.code);
}
print(spec.encode());
```

## Run the exercise

```sh
frog run --role server advanced.flet
```

## Expected behavior and recovery

Expect LILY_DUPLICATE followed by a JSON document containing Project, Task and their draft and page schemas. Treat a duplicate as a configuration error in a real build. Regenerate from a fresh Description after editing registrations.

## Extend the exercise

Save the generated document from a clean run as a CI artifact. Compare paths, required fields and response schemas before publishing a client. Relationship authorization stays in the server.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
