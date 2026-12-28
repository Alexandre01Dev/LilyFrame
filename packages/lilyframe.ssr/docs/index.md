# lilyframe.ssr

Render HTML once and include the first typed state snapshot on the server-rendered section.

## Render and hydrate an island

```froglet
role server
include std.json as json;
import lilyframe.ssr.{island, escape, renderPage};

fun encode(text: String): String { return json.quote(text); }
fun heading(text: String): String { return "<h1>" + escape(text) + "</h1>"; }
const title = island<String>("title", "Notes & plans", encode, heading);
print(renderPage("<main><!--lily-body--></main>", title));
```

Place the lily-body comment in the template. The server supplies a serializer and render callback. In a role client Fletx module import lilyframe.ssr.client.{hydrate} and call hydrate<String>("title", readText) with a JSON decoder. Attach events to the existing nodes.

[Set up the project](setup.md) · [Read the example](examples/main.flet)

[Function reference and errors](reference.md) · [Advanced tutorial](advanced.md)
