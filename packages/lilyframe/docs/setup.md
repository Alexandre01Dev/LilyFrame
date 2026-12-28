# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe { path = "../../packages/lilyframe" }
    }
    import lilyframe.roles
    capability net "127.0.0.1"
}
```

From the example directory, run frog install and review the local dependencies and requested capabilities before accepting them. Keep frog.lock with the app. Then type-check the source without starting it.

```sh
frog check --no-fix --role server main.flet
```

## Application responsibilities

Use publicAccess only for intended public information. Give data routes a server guard. The server role selects code at compile time. It does not authenticate a caller.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
