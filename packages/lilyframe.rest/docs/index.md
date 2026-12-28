# lilyframe.rest

Build relative REST addresses with independently encoded query values. The generated OpenAPI client uses this class.

## Encode request parameters

```froglet
import lilyframe.rest.{RequestPath};

const target = RequestPath("/notes");
target.query("field", "title");
target.query("value", "\"red & blue\"");
print(target.url());
```

Start with a fixed route and add unencoded name and value pairs. Call url once the query is complete. Pass the resulting string to a configured browser or server transport.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
