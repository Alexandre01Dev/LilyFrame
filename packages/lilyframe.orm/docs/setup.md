# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout. The server uses the lilykit C ABI. Supply a compatible native adapter at the manifest path before building. Run the server from its intended private state directory.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe.backend { path = "../../packages/lilyframe.backend" }
        lilyframe.database { path = "../../packages/lilyframe.database" }
        lilyframe.orm { path = "../../packages/lilyframe.orm" }
    }
    role server
    capabilities ffi
    native lilykit { osx-arm64 = "build/liblilykit.dylib", linux-x64 = "build/liblilykit.so", linux-arm64 = "build/liblilykit.so" }
}
```

From the example directory, run frog install and review the local dependencies and requested capabilities before accepting them. Keep frog.lock with the app. Then type-check the source without starting it.

```sh
frog check --no-fix --role server main.flet
```

## Application responsibilities

Derive the owner from a server-side identity. Filter every relationship by the same owner. Reuse the most recent revision and handle conflicts before retrying. Set the cache TTL to zero to see external writes immediately.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
