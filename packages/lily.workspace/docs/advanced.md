# Restore a panel layout after plugin removal

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Simulate a plugin that contributes a panel to a named workspace slot. The stored preference may mention old panels or a panel the current viewer cannot open.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Register a panel with a permission. Check a duplicate registration, then compute visibility once without the grant and once with it. Remove the owner and recompute using the same stored order.

```froglet
import lily.workspace.{Registry, Panel};

const registry = Registry(["left"]);
const files = Panel(id: "files", slot: "left", title: "Files", command: "browse", permission: "read");
print(registry.register("editor", files));
print(registry.register("editor", files));
const saved = "old:preview,editor:files";
print(registry.visible("left", [], saved).length);
print(registry.visible("left", ["read"], saved).length);
registry.remove("editor");
print(registry.visible("left", ["read"], saved).length);
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect true, false, 0, 1 and 0. Registration rejects duplicate owner and panel pairs. Preferences cannot resurrect a removed panel or grant a missing permission.

## Extend the exercise

Add a second owner that uses the same local id. Store owner-qualified ids in preferences. Unloading the first plugin should preserve the second panel.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
