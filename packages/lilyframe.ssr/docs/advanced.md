# Render a snapshot and handle template drift

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Render a title that includes both HTML syntax and quotation marks. Keep the data serializer and the markup renderer separate so the client can recover the original string.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix --role server advanced.flet
```

## Walkthrough

Encode the value as JSON for the snapshot attribute. Escape only the untrusted text when composing the heading. Try a template without a slot first and catch LILY_TEMPLATE to select a minimal fallback.

```froglet
role server
include std.json as json;
import lilyframe.ssr.{island, escape, renderPage};

fun encode(text: String): String { return json.quote(text); }
fun heading(text: String): String { return "<h1>" + escape(text) + "</h1>"; }
const view = island<String>("heading", "Tea <hot> & \"iced\"", encode, heading);
try {
    print(renderPage("<main></main>", view));
} catch (fault: Error) {
    if (fault.code != "LILY_TEMPLATE") { throw fault; }
    print(renderPage("<main><!--lily-body--></main>", view));
}
```

## Run the exercise

```sh
frog run --role server advanced.flet
```

## Expected behavior and recovery

Expect a section with id "heading", a quoted data-snapshot attribute and an h1 where the angle brackets appear as text. A browser should display the exact original title. Do not apply a second round of escaping to the completed section.

## Extend the exercise

In a client-role Fletx module, call hydrate<String>("heading", decodeTitle) after the element mounts. Decode its JSON once. If a snapshot is absent, render a loading state and request current data.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
