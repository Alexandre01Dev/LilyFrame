# Check the native contract before startup

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Distinguish a missing optional operation from a broken installation. Build lilykit with the adapters your app uses, then load it using the native mapping in project.pad.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build
```

## Walkthrough

Read the ABI version first. Exercise a deliberately absent operation and catch only the unsupported-operation code. Let unexpected faults stop initialization so an incompatible library cannot silently change behavior.

```froglet
role server
import lilyframe.backend.{adapter};

const version = adapter("version");
print(version);
if (version != "1") { throw Error("ABI_MISMATCH", "Check the native driver version."); }
try {
    print(adapter("optionalProbe"));
} catch (fault: Error) {
    if (fault.code != "LILY_UNSUPPORTED") { throw fault; }
    print("Optional adapter unavailable");
}
```

## Run the exercise

```sh
frog run --role server advanced.flet
```

## Expected behavior and recovery

Expect 1 followed by "Optional adapter unavailable". If the shared library cannot load at all, check the target mapping and ffi grant first. The call cannot report an operation error until the library has loaded.

## Extend the exercise

Replace the probe with a read-only operation from a module you actually ship, such as clock from the database module. Verify both the base build and the build with that module linked.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
