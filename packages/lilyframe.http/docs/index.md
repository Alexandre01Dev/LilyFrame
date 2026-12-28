# lilyframe.http

Create an HTTP transport once. The sample defines a function for an application to call with an authorized service.

## Connect a named HTTP service

```froglet
role server
import lilyframe.http.{connect};
import lilyframe.{checkedAnswer};

const catalog = connect("catalog", "https://api.example.org");
async fun item(): String {
    const answer = await catalog("GET", "/items/42", "");
    return checkedAnswer(answer);
}
```

Use a trusted HTTPS origin without a path. Numeric loopback addresses can use HTTP for development. GET, POST, PUT, PATCH and DELETE are available. The response cap is 4 MiB and the timeout is 12 seconds. The native operation waits synchronously even though the function returns a Future.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
