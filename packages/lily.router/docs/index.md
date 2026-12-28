# lily.router

Build navigation paths for a browser or another host. The path module can be used without a DOM.

## Build a typed address

```froglet
import lily.router.paths.{percentEncode, normalize};

const path = normalize("/catalog//items/");
print(path + "?q=" + percentEncode("green tea"));
```

Use the paths submodule for encoding and matching. A Fletx application can import route, startRouter, guard, go and back from lily.router. Register routes and a guard before starting navigation.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
