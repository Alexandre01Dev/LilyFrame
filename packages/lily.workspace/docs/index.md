# lily.workspace

Reconcile stored ordering preferences with the panels available in the active workspace.

## Restore a panel order

```froglet
import lily.workspace.{ordered};

const tabs = ordered("preview,files", ["files", "preview", "changes"]);
print(tabs.join(", "));
```

Pass a comma-separated order and an authorized list to ordered. Unknown or repeated entries are skipped. The result also includes new panels. splitPosition and dropZone support interactive docking.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
