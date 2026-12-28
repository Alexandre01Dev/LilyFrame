# Build independent filtered page requests

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Build one request per page so old cursors cannot accumulate on a mutable builder. Keep the filter value in its raw form until the URL is assembled.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Pass the raw title as a JSON string literal for the collection filter. Encode the query name and value once through RequestPath. Construct two requests that differ only by cursor.

```froglet
import lilyframe.rest.{RequestPath};

fun page(after: Int): String {
    const target = RequestPath("/notes");
    target.query("field", "title");
    target.query("value", "\"C++ & tea\"");
    target.query("after", str(after));
    target.query("limit", "10");
    return target.url();
}
print(page(0));
print(page(37));
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Each URL should contain a single after parameter, a literal plus encoded as %2B and an ampersand encoded as %26. Seeing %252B for the plus is a sign that the caller encoded the value twice.

## Extend the exercise

Replace the fixed filter with the JSON encoding of a user-provided string. Keep the field name on an allowlist and use the next cursor from the response instead of incrementing it.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
