# Project setup

Place the three files from the examples directory in a project folder such as examples/guide beside a sibling packages directory at the repository root. The paths in this example refer to local packages. Adjust them if your workspace uses another layout. The server uses the lilykit C ABI. Supply a compatible native adapter at the manifest path before building. Run the server from its intended private state directory.

[Local manifest](examples/project.pad)

```froglet
project guide {
    include std
    startup = "main.flet"
    dependencies {
        lilyframe.backend { path = "../../packages/lilyframe.backend" }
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

Treat the linked adapters as trusted application code in the same process. Choose operation names in the application and never forward arbitrary user-selected commands to the bridge. Build at the final path.

## Go and the C ABI

The optional Go driver exports lily_call and lily_free. The binding uses an explicit ownership declaration.

```froglet
extern "lilykit" {
    fun lily_call(operation: String, key: String, payload: String): String free "lily_free"
}
```

For another library built with go build -buildmode=c-shared, Froglet can also read a nearby generated header.
With libgreet.h beside the program, the import for two exported functions is

```froglet
using interop.c;
import libgreet.{Greet, Fib}
```

The header import consumes a compiled library. The explicit LilyFrame binding also describes who frees the returned string.

[First example](index.md) · [Function reference](reference.md) · [Advanced tutorial](advanced.md)
