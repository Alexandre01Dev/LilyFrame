# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    dependencies {
        lilyframe.willow { path = "../../packages/lilyframe.willow" }
    }
}
```

From the example directory, run frog install and review the local dependencies and requested capabilities before accepting them. Keep frog.lock with the app. Then type-check the source without starting it.

```sh
frog check --no-fix main.fletx
```

## Application responsibilities

Choose application-owned model sources. Set asset size and resolution budgets before decoding or uploading geometry.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
