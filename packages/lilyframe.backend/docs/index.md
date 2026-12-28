# lilyframe.backend

Call the native bridge and check the protocol version before using drivers.

## Read the adapter version

```froglet
role server
import lilyframe.backend.{adapter};

const version = adapter("version");
print(version);
```

Build the selected adapters with the package build.sh script. In an app under examples, run bash ../../packages/lilyframe.backend/build.sh build orm http. The app supplies an explicit native lilykit mapping in project.pad and grants ffi. Go compiles the chosen drivers as one C-compatible shared library. Froglet receives UTF-8 data and frees the reply with lily_free.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
