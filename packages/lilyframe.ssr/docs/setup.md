# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe.ssr { path = "../../packages/lilyframe.ssr" }
    }
    role server
}
```

From the example directory, run frog install and review the local dependencies and requested capabilities before accepting them. Keep frog.lock with the app. Then type-check the source without starting it.

```sh
frog check --no-fix --role server main.flet
```

## Application responsibilities

Render callbacks produce trusted HTML. Escape text before interpolation. Only serialize state the current user may see. Do not send private service configuration in the snapshot.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
