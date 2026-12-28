# lily.app

Derive page visibility from the current user and roles. The application supplies this information to the view model.

## Check a role in a view

```froglet
import lily.app.access.{access, hasRole};

const viewer = access("ada", ["editor"]);
print(hasRole(viewer, "editor"));
```

Declare the workspace and overlays with use lily.app. The lily command generates typed Froglet from the project. Limit its filesystem access to that project and the generated source directory. Use the access module alone for a host-independent rule.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
