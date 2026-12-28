# Separate remote HTTP errors from decoding failures

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Connect once at application startup. Pass a transport function into the reader so the same logic works with the native adapter or a local test fixture. The example uses a reserved example domain and sends no network traffic on its own.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

For execution, build the selected native adapter from the example project directory. This uses the Go toolchain and a C compiler. Check that the library path in the manifest matches your target.

```sh
bash ../../packages/lilyframe.backend/build.sh build http
```

## Walkthrough

Call checkedAnswer before decoding. Treat a missing item as a normal empty state, pass through transport faults and report incompatible JSON separately. Keep the service origin in trusted configuration and use a fixed relative path.

```froglet
role server
include std.json as json;
import lilyframe.http.{connect};
import lilyframe.{Answer, checkedAnswer};

record Item { name: String }

async fun item(send: fun(String, String, String): Future<Answer>): Item? {
    const reply = await send("GET", "/items/42", "");
    if (reply.status == 404) { return null; }
    return json.decode<Item>(checkedAnswer(reply));
}
async fun fixture(method: String, path: String, body: String): Answer {
    return Answer(status: 404, body: "");
}
fun catalog(): fun(String, String, String): Future<Answer> {
    return connect("catalog", "https://api.example.org");
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

Calling item(fixture) from an async test returns null for the simulated 404. A 503 raises LILY_HTTP_503. A status of zero raises LILY_NETWORK. A malformed body with a success status reaches the decoder.

## Extend the exercise

Return Answer(status: 200, body: "{\"name\":\"Tea\"}") from the fixture and assert the name. Register connect only once per service name. Replace the example origin with the one your service controls.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
