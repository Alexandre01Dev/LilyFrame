# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe.rest { path = "../../packages/lilyframe.rest" }
    }
}
```

From the example directory, run frog install and review the local dependencies and requested capabilities before accepting them. Keep frog.lock with the app. Then type-check the source without starting it.

```sh
frog check --no-fix main.flet
```

## Application responsibilities

Keep service origins separate from relative routes. Use validated path segments. An encoded query does not authorize an operation.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
