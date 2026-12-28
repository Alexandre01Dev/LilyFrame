# Typed HTTP contracts

In a project like [LilyServerDemo](../../../examples/LilyServerDemo), put the data and the operations in a
`.lily` file. The build uses a Node 22 script, with no npm dependencies. This grammar belongs to the generator.
The generated modules are ordinary Froglet and can be checked in. The independent `server fun` modifier is a
Froglet syntax extension and works without this generator.

```text
record NoteInput { text: String }
record Note { id: Int, text: String }
class NotesApi {
    http get "/notes/{id}" find(id: Int): Note;
    http post "/actions/notes" create(input: NoteInput): Note;
}
```

```sh
node ../../packages/lilyframe/rest/generate.mjs notes.lily src api
```

The generator writes three files. The module name is the last argument. Choose a dedicated output name per
contract, and regenerate before compilation. Files without the generated header are protected against overwrite.

- `api.flet` contains records and concrete JSON codecs.
- `apiClient.flet` contains a typed client. With `import apiClient.{NotesApi};` and
  `import lilyframe.browser.{browserRest};`, use `const api = NotesApi(browserRest);` and
  `const note = await api.find(42);` inside an async function. Passing a string instead fails type checking.
- `apiServer.flet` defines registration functions. Use `import apiServer.{bindFind};` in server code and call
  `bindFind(service, guard, findNote);`. An example handler signature is
  `server fun findNote(ctx: Context, id: Int): Note?`. The role marker is optional inside a server module.
  Return null for 404. Throw `Error("LILY_INVALID_INPUT", "…")` for invalid input. Unexpected errors become 500.

Guards see the request before decoding. Validate ownership and business rules in the application. No function is
published automatically. Use the lower-level route API for custom status codes, headers or query handling.

## Use an external service

Give the generator an OpenAPI 3 JSON file and a fourth argument for the client class. This mode produces data
and a client, available in any role, with no server registration. An operation's `operationId` becomes its method.

```sh
node ../../packages/lilyframe/rest/generate.mjs tests/catalog.openapi.json src catalog Catalog
```

Register the service in host JavaScript after loading `browser.js` and before starting the application.

```js
globalThis.froglet.lilyActions.connect("stock", "https://api.example.org");
```

```froglet
import catalogClient.{Catalog};
import lilyframe.browser.{remoteRest};

async fun itemTitle(): String {
    const item = await Catalog(remoteRest("stock")).getItem(42);
    return item.title;
}
```

The example host is a placeholder. Browser requests require CORS permission from the service. They omit cookies
and reject redirects. Private API keys belong on a trusted server. An alternative transport takes a method, a
relative path and a JSON body as strings, and returns a `Future<Answer>`. See the [fixture](../../../examples/LilyServerDemo/tests/consumer.flet).
A native HTTP client must supply that transport. The local device example uses direct calls.

## Supported grammar

Use one declaration per line, one class per file, alphanumeric identifiers starting with a letter, and required
flat record fields of type `String`, `Int` or `Bool`. Underscores are allowed inside identifiers. Methods are
GET, POST, PUT, PATCH and DELETE. Paths use whole segments containing ASCII letters, digits, underscores or
hyphens, and may refer to a required Int or String path argument in braces. POST, PUT and PATCH accept at most
one JSON record body. Successful replies contain one JSON record. The example uses explicit guards on every route.

The OpenAPI reader accepts local component references, required scalar properties, one 2xx JSON response and
required operation-level path parameters. It does not derive credentials, server URLs, security rules or validation
constraints from the document. Use a focused schema or manual bindings for optional fields, nested models, query
parameters, headers, arrays, multipart data or other formats. Unsupported shapes can fail generation.
